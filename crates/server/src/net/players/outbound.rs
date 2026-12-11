// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The listener's owned output in one production order (E1282).
//!
//! Sections, notifications and entries wait here until the world session
//! takes them. Every item carries the stamp of its production; the flush
//! (`crate::net::flush_owned`) moves an item as soon as no earlier-produced
//! item it depends on is still waiting:
//!
//! - a notification waits for every earlier entry, for every earlier
//!   non-snapshot section that touches an object it names, and for a
//!   waiting section that creates such an object (the session refuses a
//!   notification naming an object it was never given);
//! - sections and entries keep one FIFO; a non-snapshot section waits for
//!   every earlier notification naming an object it changes or deletes, and
//!   an entry waits for every earlier notification;
//! - snapshot sections (plain motion and maps) never block and never wait
//!   for notifications;
//! - a following notification ([`Outbound::extend_rpcs_after_sections`])
//!   also waits for every earlier section and entry, and the session sends
//!   it in the frame of the last section queued before it or later
//!   (`Host::queue_rpc_after_replication`): it depends on what those
//!   sections change without naming it (the countdown frame's calls, E1288
//!   R3, R8).
//!
//! Production order is counted in flush epochs: everything produced between
//! two flushes is ordered as the flush has always taken it, sections, then
//! notifications, then entries (producers rely on that order within a step,
//! for example a call naming an object its own step creates, or a departure
//! call before the entry deleting the object). Output of a later epoch
//! follows all of it.
//!
//! The official host sends a tick's calls in that tick's frame, up to fifteen
//! (E1026: every one of 8,011 call-bearing host frames also carried a
//! section; the longest host call gap in the session was 1,301 ms), and the
//! client applies messages on receipt while stamped sections apply later
//! (E922), so a call need not wait for unrelated sections. Waiting for the
//! whole section queue instead, which later inflow keeps non-empty, held
//! race progress for about 20 s twice (E1282).
//!
//! The queues are per listener, so one player's backlog never delays
//! another's calls; the stamp counter is never shared.
use super::Section;
use nfs_world::participants::HostRpc;
use std::collections::VecDeque;

/// Snapshot sections are no ordering barrier (see the module comment).
fn snapshot(section: &Section) -> bool {
    nfs_world::session::snapshots_only(section)
}

/// Whether `section` creates an object in `objects`.
fn creates(section: &Section, objects: &[u16]) -> bool {
    section
        .records
        .iter()
        .any(|record| record.initial.is_some() && objects.contains(&record.id))
}

/// Whether `section` changes or deletes an object in `objects` without
/// creating it.
fn changes(section: &Section, objects: &[u16]) -> bool {
    section.deleted.iter().any(|id| objects.contains(id))
        || section
            .records
            .iter()
            .any(|record| record.initial.is_none() && objects.contains(&record.id))
}

/// The ids a section touches among `objects`, for the diagnostics.
fn touched(section: &Section, objects: &[u16]) -> Vec<u16> {
    let mut ids: Vec<u16> = section
        .records
        .iter()
        .map(|record| record.id)
        .chain(section.deleted.iter().copied())
        .filter(|id| objects.contains(id))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Where an item stands in the listener's production order: its flush
/// epoch, then sections before notifications before entries within the
/// epoch, then the order of production.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(in crate::net) struct Stamp {
    epoch: u64,
    rank: u8,
    seq: u64,
}
impl Stamp {
    /// The item's place in the listener's production order, whatever its
    /// epoch and kind.
    #[cfg(test)]
    pub(in crate::net) fn produced(self) -> u64 {
        self.seq
    }
}
const SECTION: u8 = 0;
const RPC: u8 = 1;
const ENTRY: u8 = 2;
/// After every item of its epoch.
const BARRIER: u8 = u8::MAX;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::net) struct Stamped<T> {
    stamp: Stamp,
    /// The listener clock when the item was produced.
    at_ms: u64,
    /// The objects a call names (`HostRpc::objects`), worked out once when
    /// it is queued; empty for sections and entries. Items are never changed
    /// in place except sections (`Lane::back_mut`), so it stays current.
    objects: Box<[u16]>,
    /// A call that follows every earlier section and entry (see the module
    /// comment); false for sections and entries.
    follows: bool,
    item: T,
}

/// One FIFO of stamped items. Items are added through [`Outbound`], which
/// owns the stamp counter; reading and removing work as on a `VecDeque`.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::net) struct Lane<T> {
    items: VecDeque<Stamped<T>>,
}
impl<T> Default for Lane<T> {
    fn default() -> Self {
        Self {
            items: VecDeque::new(),
        }
    }
}
impl<T> Lane<T> {
    pub(in crate::net) fn len(&self) -> usize {
        self.items.len()
    }
    pub(in crate::net) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    #[cfg(test)]
    pub(in crate::net) fn clear(&mut self) {
        self.items.clear();
    }
    pub(in crate::net) fn iter(
        &self,
    ) -> impl DoubleEndedIterator<Item = &T> + ExactSizeIterator + Clone {
        self.items.iter().map(|stamped| &stamped.item)
    }
    pub(in crate::net) fn front(&self) -> Option<&T> {
        self.items.front().map(|stamped| &stamped.item)
    }
    pub(in crate::net) fn back(&self) -> Option<&T> {
        self.items.back().map(|stamped| &stamped.item)
    }
    #[cfg(test)]
    pub(in crate::net) fn get(&self, index: usize) -> Option<&T> {
        self.items.get(index).map(|stamped| &stamped.item)
    }
    pub(in crate::net) fn pop_front(&mut self) -> Option<T> {
        self.items.pop_front().map(|stamped| stamped.item)
    }
    pub(in crate::net) fn pop_back(&mut self) -> Option<T> {
        self.items.pop_back().map(|stamped| stamped.item)
    }
    #[cfg(test)]
    pub(in crate::net) fn drain(
        &mut self,
        range: impl std::ops::RangeBounds<usize>,
    ) -> impl DoubleEndedIterator<Item = T> + '_ {
        self.items.drain(range).map(|stamped| stamped.item)
    }
    pub(in crate::net) fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        self.items.retain(|stamped| keep(&stamped.item));
    }
    #[cfg(test)]
    pub(in crate::net) fn contains(&self, item: &T) -> bool
    where
        T: PartialEq,
    {
        self.items.iter().any(|stamped| stamped.item == *item)
    }
    pub(in crate::net) fn front_stamp(&self) -> Option<Stamp> {
        self.items.front().map(|stamped| stamped.stamp)
    }
    /// Every item's stamp, front first.
    #[cfg(test)]
    pub(in crate::net) fn stamps(&self) -> Vec<Stamp> {
        self.items.iter().map(|stamped| stamped.stamp).collect()
    }
    pub(in crate::net) fn back_stamp(&self) -> Option<Stamp> {
        self.items.back().map(|stamped| stamped.stamp)
    }
    fn stamped(&self) -> impl Iterator<Item = (Stamp, &T)> {
        self.items
            .iter()
            .map(|stamped| (stamped.stamp, &stamped.item))
    }
}
impl Lane<Section> {
    /// The last section, changed in place; it keeps its stamp.
    pub(in crate::net) fn back_mut(&mut self) -> Option<&mut Section> {
        self.items.back_mut().map(|stamped| &mut stamped.item)
    }
}
impl Lane<HostRpc> {
    /// Each call's stamp and the objects it names.
    fn calls(&self) -> impl Iterator<Item = (Stamp, &[u16])> {
        self.items
            .iter()
            .map(|stamped| (stamped.stamp, &*stamped.objects))
    }
    /// Whether the front call follows the sections produced before it
    /// ([`Outbound::extend_rpcs_after_sections`]).
    pub(in crate::net) fn front_follows(&self) -> bool {
        self.items.front().is_some_and(|stamped| stamped.follows)
    }
}
impl<T> std::ops::Index<usize> for Lane<T> {
    type Output = T;
    fn index(&self, index: usize) -> &T {
        &self.items[index].item
    }
}
impl<'a, T> IntoIterator for &'a Lane<T> {
    type Item = &'a T;
    type IntoIter = std::iter::Map<
        std::collections::vec_deque::Iter<'a, Stamped<T>>,
        fn(&'a Stamped<T>) -> &'a T,
    >;
    fn into_iter(self) -> Self::IntoIter {
        fn item<T>(stamped: &Stamped<T>) -> &T {
            &stamped.item
        }
        self.items.iter().map(item as fn(&'a Stamped<T>) -> &'a T)
    }
}

/// The front of the section/entry FIFO.
#[derive(Clone, Copy, Debug)]
pub(in crate::net) enum LaneHead<'a> {
    Section(&'a Section),
    Entry(&'a (Section, Vec<HostRpc>)),
}

/// What holds a notification or a lane item back, for the diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::net) struct Blocker {
    pub stamp: Stamp,
    pub kind: &'static str,
    /// Ids the blocking item touches among the waiting item's objects.
    pub touched: Vec<u16>,
}

/// The kind of item the flush may hand to the session next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::net) enum Ready {
    Lane,
    Rpc,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::net) struct Outbound {
    /// The current flush epoch.
    epoch: u64,
    /// Items produced on this listener so far.
    seq: u64,
    /// The listener clock at which new items are produced.
    clock_ms: u64,
    pub(in crate::net) sections: Lane<Section>,
    pub(in crate::net) rpcs: Lane<HostRpc>,
    pub(in crate::net) entries: Lane<(Section, Vec<HostRpc>)>,
}

impl Outbound {
    fn wrap<T>(&mut self, rank: u8, item: T) -> Stamped<T> {
        debug_assert!(self.seq < u64::MAX, "outbound stamp overflow");
        let stamp = Stamp {
            epoch: self.epoch,
            rank,
            seq: self.seq,
        };
        self.seq = self.seq.saturating_add(1);
        Stamped {
            stamp,
            at_ms: self.clock_ms,
            objects: Box::default(),
            follows: false,
            item,
        }
    }
    /// End the current epoch: output produced from now on follows all
    /// output produced so far. The flush calls this on every pass.
    pub(in crate::net) fn seal(&mut self) {
        debug_assert!(self.epoch < u64::MAX, "outbound epoch overflow");
        self.epoch = self.epoch.saturating_add(1);
    }
    /// Make output produced from now on follow every waiting entry. Within
    /// one epoch a section sorts before an entry produced earlier and a call
    /// does not wait for it, so an entry of the current epoch ends it.
    pub(in crate::net) fn follow_entries(&mut self) {
        if self
            .entries
            .back_stamp()
            .is_some_and(|stamp| stamp.epoch == self.epoch)
        {
            self.seal();
        }
    }
    /// The clock recorded with items produced from now on.
    pub(in crate::net) fn set_clock(&mut self, now_ms: u64) {
        self.clock_ms = now_ms;
    }
    /// A barrier after everything produced so far (and anything else the
    /// current epoch still receives before the next flush).
    pub(in crate::net) fn barrier(&self) -> Stamp {
        Stamp {
            epoch: self.epoch,
            rank: BARRIER,
            seq: 0,
        }
    }
    /// Whether no notification, entry or non-snapshot section produced
    /// before `barrier` still waits. Snapshot sections do not count.
    pub(in crate::net) fn passed(&self, barrier: Stamp) -> bool {
        self.rpcs.front_stamp().is_none_or(|stamp| stamp >= barrier) && self.lane_passed(barrier)
    }
    /// Whether no entry or non-snapshot section produced before `barrier`
    /// still waits. Notifications do not count: a notification queued now
    /// leaves after every earlier one anyway (one FIFO).
    pub(in crate::net) fn lane_passed(&self, barrier: Stamp) -> bool {
        self.entries
            .front_stamp()
            .is_none_or(|stamp| stamp >= barrier)
            && self
                .sections
                .stamped()
                .all(|(stamp, section)| stamp >= barrier || snapshot(section))
    }
    /// Waiting sections, entries and notifications.
    pub(in crate::net) fn len(&self) -> (usize, usize, usize) {
        (self.sections.len(), self.entries.len(), self.rpcs.len())
    }
    /// How long the oldest notification and the oldest entry have waited.
    pub(in crate::net) fn oldest_age_ms(&self, now_ms: u64) -> (Option<u64>, Option<u64>) {
        let age = |at: u64| now_ms.saturating_sub(at);
        (
            self.rpcs.items.front().map(|s| age(s.at_ms)),
            self.entries.items.front().map(|s| age(s.at_ms)),
        )
    }

    pub(in crate::net) fn push_rpc(&mut self, rpc: HostRpc) {
        let mut stamped = self.wrap(RPC, rpc);
        stamped.objects = rpc.objects().into_boxed_slice();
        self.rpcs.items.push_back(stamped);
    }
    pub(in crate::net) fn extend_rpcs(&mut self, rpcs: impl IntoIterator<Item = HostRpc>) {
        for rpc in rpcs {
            self.push_rpc(rpc);
        }
    }
    /// Queue calls that depend on the sections produced before them without
    /// naming what those sections change: each waits for every earlier
    /// section and entry here, and the session sends it in the frame of the
    /// last section queued before it or later, never ahead of one
    /// (`Host::queue_rpc_after_replication`).
    pub(in crate::net) fn extend_rpcs_after_sections(
        &mut self,
        rpcs: impl IntoIterator<Item = HostRpc>,
    ) {
        for rpc in rpcs {
            self.push_rpc(rpc);
            if let Some(stamped) = self.rpcs.items.back_mut() {
                stamped.follows = true;
            }
        }
    }
    pub(in crate::net) fn push_entry(&mut self, entry: (Section, Vec<HostRpc>)) {
        let stamped = self.wrap(ENTRY, entry);
        self.entries.items.push_back(stamped);
    }
    /// Queue a section in its own slot.
    pub(in crate::net) fn push_section(&mut self, section: Section) {
        let stamped = self.wrap(SECTION, section);
        self.sections.items.push_back(stamped);
    }
    /// Queue a section in its own slot and return its stamp, by which a
    /// later pass finds it (a section keeps its stamp, `Lane::back_mut`).
    pub(in crate::net) fn push_marked_section(&mut self, section: Section) -> Stamp {
        let stamped = self.wrap(SECTION, section);
        let stamp = stamped.stamp;
        self.sections.items.push_back(stamped);
        stamp
    }
    /// Queue sections, each in its own slot.
    pub(in crate::net) fn extend_sections(&mut self, sections: impl IntoIterator<Item = Section>) {
        for section in sections {
            self.push_section(section);
        }
    }
    /// The section tail a new snapshot section may join: the last section,
    /// unless an entry stands between it and a section produced now (joining
    /// would move the new section ahead of that entry). Snapshots never wait
    /// for calls, so calls in between do not matter.
    fn snapshot_tail(&self) -> Option<&Section> {
        self.joinable_tail(&[])
    }
    /// The section tail that records touching `objects`, produced now, may
    /// join while it keeps its stamp: the last section, unless an entry or a
    /// call naming one of `objects` stands between it and a section produced
    /// now (joining would move the records ahead of that item).
    pub(in crate::net) fn joinable_tail(&self, objects: &[u16]) -> Option<&Section> {
        let tail = self.sections.back_stamp()?;
        let next = Stamp {
            epoch: self.epoch,
            rank: SECTION,
            seq: self.seq,
        };
        let between = |at: Stamp| at > tail && at < next;
        let entry_between = self.entries.stamped().any(|(at, _)| between(at));
        let call_between = !objects.is_empty()
            && self
                .rpcs
                .calls()
                .any(|(at, named)| between(at) && named.iter().any(|id| objects.contains(id)));
        (!entry_between && !call_between)
            .then(|| self.sections.back())
            .flatten()
    }
    /// Queue a frame's sections. A snapshot section joins a snapshot tail
    /// instead of taking its own slot and keeps the tail's stamp: while the
    /// session's queue is full, plain motion must not fill this queue and
    /// refuse whole client frames (E1282: 16 refusals at the section bound).
    pub(in crate::net) fn append_sections(&mut self, sections: impl IntoIterator<Item = Section>) {
        for section in sections {
            match super::coalesced(self.snapshot_tail(), &section) {
                Some(combined) => {
                    *self.sections.back_mut().expect("coalesced into the tail") = combined
                }
                None => self.push_section(section),
            }
        }
    }
    /// The slots [`Self::append_sections`] takes for these sections.
    pub(in crate::net) fn section_slots<'a>(
        &self,
        sections: impl IntoIterator<Item = &'a Section>,
    ) -> usize {
        let mut tail = self.snapshot_tail().cloned();
        let mut slots = 0;
        for section in sections {
            tail = Some(match super::coalesced(tail.as_ref(), section) {
                Some(combined) => combined,
                None => {
                    slots += 1;
                    section.clone()
                }
            });
        }
        slots
    }
    /// Fill the section queue up to `len` (tests simulate backpressure).
    #[cfg(test)]
    pub(in crate::net) fn resize_sections(&mut self, len: usize, section: Section) {
        self.sections.items.truncate(len);
        while self.sections.len() < len {
            self.push_section(section.clone());
        }
    }
    #[cfg(test)]
    pub(in crate::net) fn resize_rpcs(&mut self, len: usize, rpc: HostRpc) {
        self.rpcs.items.truncate(len);
        while self.rpcs.len() < len {
            self.push_rpc(rpc);
        }
    }
    #[cfg(test)]
    pub(in crate::net) fn resize_entries(&mut self, len: usize, entry: (Section, Vec<HostRpc>)) {
        self.entries.items.truncate(len);
        while self.entries.len() < len {
            self.push_entry(entry.clone());
        }
    }

    /// The front of the section/entry FIFO: the one produced first.
    pub(in crate::net) fn lane_head(&self) -> Option<LaneHead<'_>> {
        match (self.sections.front_stamp(), self.entries.front_stamp()) {
            (Some(section), Some(entry)) if entry < section => {
                self.entries.front().map(LaneHead::Entry)
            }
            (Some(_), _) => self.sections.front().map(LaneHead::Section),
            (None, Some(_)) => self.entries.front().map(LaneHead::Entry),
            (None, None) => None,
        }
    }
    fn lane_head_stamp(&self) -> Option<Stamp> {
        match (self.sections.front_stamp(), self.entries.front_stamp()) {
            (Some(section), Some(entry)) => Some(section.min(entry)),
            (section, entry) => section.or(entry),
        }
    }
    /// Remove the lane head after the session took it.
    pub(in crate::net) fn pop_lane(&mut self) {
        match self.lane_head() {
            Some(LaneHead::Section(_)) => {
                self.sections.items.pop_front();
            }
            Some(LaneHead::Entry(_)) => {
                self.entries.items.pop_front();
            }
            None => {}
        }
    }

    /// What holds the head notification back, if anything (`None` also when
    /// there is no notification).
    pub(in crate::net) fn rpc_blocker(&self) -> Option<Blocker> {
        let (stamp, objects) = self.rpcs.calls().next()?;
        if let Some(entry) = self.entries.front_stamp().filter(|&entry| entry < stamp) {
            return Some(Blocker {
                stamp: entry,
                kind: "entry",
                touched: Vec::new(),
            });
        }
        if self.rpcs.front_follows()
            && let Some(section) = self.sections.front_stamp().filter(|&at| at < stamp)
        {
            return Some(Blocker {
                stamp: section,
                kind: "followed section",
                touched: touched(&self.sections[0], objects),
            });
        }
        self.sections.stamped().find_map(|(at, section)| {
            let earlier = at < stamp;
            let blocks = if earlier {
                !snapshot(section) && (changes(section, objects) || creates(section, objects))
            } else {
                creates(section, objects)
            };
            blocks.then(|| Blocker {
                stamp: at,
                kind: if earlier { "section" } else { "later creation" },
                touched: touched(section, objects),
            })
        })
    }
    /// What holds the lane head back, if anything.
    ///
    /// A notification naming an object that a later waiting section creates
    /// counts as produced just after that creation (it waits for it, see
    /// [`Self::rpc_blocker`]), and so does every notification after it: the
    /// creation and the lane items before it never wait for them.
    pub(in crate::net) fn lane_blocker(&self) -> Option<Blocker> {
        let head = self.lane_head()?;
        let stamp = self.lane_head_stamp()?;
        if matches!(head, LaneHead::Section(section) if snapshot(section)) {
            return None;
        }
        // (stamp, 1) sorts just after the item stamped `stamp`.
        let head_order = (stamp, 0u8);
        // The waiting sections that create objects, gathered once per check:
        // few, and the only ones that can hold a call after its stamp.
        let creations: Vec<(Stamp, &Section)> = self
            .sections
            .stamped()
            .filter(|(_, section)| section.records.iter().any(|r| r.initial.is_some()))
            .collect();
        let mut order = None;
        for (at, objects) in self.rpcs.calls().take_while(|(at, _)| *at < stamp) {
            let creation = creations
                .iter()
                .filter(|(created, section)| *created > at && creates(section, objects))
                .map(|(created, _)| (*created, 1u8))
                .max();
            order = order.max(Some((at, 0u8))).max(creation);
            if order >= Some(head_order) {
                return None;
            }
            match head {
                LaneHead::Entry(_) => {
                    return Some(Blocker {
                        stamp: at,
                        kind: "notification",
                        touched: Vec::new(),
                    });
                }
                LaneHead::Section(section) if changes(section, objects) => {
                    return Some(Blocker {
                        stamp: at,
                        kind: "notification",
                        touched: touched(section, objects),
                    });
                }
                LaneHead::Section(_) => {}
            }
        }
        None
    }
    /// The queue whose head may move next, earliest produced first; `lane`
    /// and `rpcs` say whether the session still takes that kind this pass.
    pub(in crate::net) fn ready(&self, lane: bool, rpcs: bool) -> Option<Ready> {
        let lane = lane
            .then(|| self.lane_head_stamp())
            .flatten()
            .filter(|_| self.lane_blocker().is_none());
        let rpc = rpcs
            .then(|| self.rpcs.front_stamp())
            .flatten()
            .filter(|_| self.rpc_blocker().is_none());
        match (lane, rpc) {
            (Some(lane), Some(rpc)) if rpc < lane => Some(Ready::Rpc),
            (Some(_), _) => Some(Ready::Lane),
            (None, Some(_)) => Some(Ready::Rpc),
            (None, None) => None,
        }
    }
}

/// A notification held back by the listener longer than this is reported
/// (official answers: at most 451 ms over four races, E1026).
pub(in crate::net) const LONG_WAIT_MS: u64 = 1_000;

impl super::PlayerListener {
    /// Warn once per head notification that an ordering rule has held for
    /// more than [`LONG_WAIT_MS`], naming what holds it; rate-limited like
    /// refusals. A notification waiting in the session is not reported here.
    pub(in crate::net) fn report_long_wait(&mut self, connection: u32) {
        let Some(stamp) = self.outbound.rpcs.front_stamp() else {
            return;
        };
        let Some(age) = self.outbound.oldest_age_ms(self.world_ms).0 else {
            return;
        };
        if age <= LONG_WAIT_MS || self.long_wait.0 == Some(stamp) {
            return;
        }
        let Some(blocker) = self.outbound.rpc_blocker() else {
            return;
        };
        self.long_wait = (Some(stamp), self.long_wait.1.saturating_add(1));
        if super::refusal::logged(self.long_wait.1) {
            tracing::warn!(
                connection,
                waited_ms = age,
                ?stamp,
                call = ?self.outbound.rpcs.front().map(super::describe_host_rpc),
                blocking_stamp = ?blocker.stamp,
                blocking_kind = blocker.kind,
                touched = ?blocker.touched,
                reported = self.long_wait.1,
                "owned notification held behind earlier output"
            );
        }
    }
}

#[cfg(test)]
mod tests;
