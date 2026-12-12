// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::{Host, MAX_REPLICATION_QUEUE_BITS, QueuedReplication, replication_frame};
use crate::{
    game_mode::{Arguments, Call},
    participants::HostRpc,
    replication::{Initial, Record, Update, entity, section::Section},
};
use std::collections::{BTreeSet, VecDeque};

const FINE_TRACKER: usize = 16;

/// How long after its creation was queued a pursuit's opening still takes
/// charges and chase state: one official host packet. OBSERVED (ref-mro
/// rows 154829, 157051; research fixtures `pursuit-order-mro-tt020-ep{4,5,6}`):
/// the official host sends about every 100 ms, every pending ghost in each
/// packet, so a new mode leaves in the next packet with the state of that
/// moment: ep4/ep6 hold the activation charge made right after the
/// creation, and ep6 does not hold the Racing fine of +0.398 s, a call of
/// its own. Our queue can hold the creation longer (one section a send, a
/// section waiting for a level the client has not reported); a charge made
/// after the official packet would have left goes as its own call
/// (proposal `pursuit-opening-sampled-by-the-next-official-packet`).
pub(super) const OPENING_WINDOW_MS: u64 = 100;

fn mode_creation(record: &Record) -> bool {
    let Some(Initial::Entity { fields, .. }) = &record.initial else {
        return false;
    };
    matches!(fields.first(), Some(entity::Initial::GameModeRoot(_)))
        && matches!(
            fields.get(FINE_TRACKER),
            Some(entity::Initial::RpcCopFineTracker { .. })
        )
}

fn fine(reply: &HostRpc) -> Option<(&Call, u32, u32)> {
    match reply {
        HostRpc::GameMode(call) if let Arguments::Fine { action, amount } = call.arguments => {
            Some((call, action, amount))
        }
        _ => None,
    }
}

fn opening_change(record: &Record) -> bool {
    let Update::Entity { binding, fields } = &record.update else {
        return false;
    };
    let Ok(profile) = binding.profile() else {
        return false;
    };
    record.initial.is_none()
        && profile.kinds().first() == Some(&entity::Kind::GameModeRoot)
        && profile.kinds().get(FINE_TRACKER) == Some(&entity::Kind::RpcCopFineTracker)
        && fields.iter().enumerate().any(|(i, change)| {
            matches!(
                (i, change),
                (9 | 10 | 12, Some(entity::Update::BoolProperty(Some(_))))
                    | (FINE_TRACKER, Some(entity::Update::CopFineTracker(Some(_))))
            )
        })
}

// An earlier update that could not be folded (a paired content frame, for
// example) must still take effect after the opening. Never cross it or an
// object's deletion and re-use.
fn unpublished(queue: &VecDeque<QueuedReplication>, target: u16) -> Option<(usize, usize)> {
    for (i, (section, _, calls, chunks)) in queue.iter().enumerate().rev().skip(1) {
        if calls
            .iter()
            .filter_map(fine)
            .any(|(call, ..)| call.target == target)
            || section
                .records
                .iter()
                .any(|r| r.id == target && opening_change(r))
        {
            return None;
        }
        if let Some(record) = section
            .records
            .iter()
            .position(|r| r.id == target && r.initial.is_some())
        {
            return (*chunks == 0).then_some((i, record));
        }
        if section.deleted.contains(&target) {
            return None;
        }
    }
    None
}

impl Host {
    /// Remember when each pursuit mode creation in `section` was queued.
    pub(super) fn note_openings(&mut self, section: &Section) {
        for record in section.records.iter().filter(|r| mode_creation(r)) {
            self.openings.insert(record.id, self.polled_ms);
        }
    }

    /// The opening of `mode` takes nothing more: a poll one official packet
    /// ([`OPENING_WINDOW_MS`]) after its creation was queued has passed.
    fn opening_sealed(&self, mode: u16) -> bool {
        matches!(
            (self.openings.get(&mode), self.polled_ms),
            (Some(Some(queued)), Some(now)) if now >= queued.saturating_add(OPENING_WINDOW_MS)
        )
    }

    // Charges and opening chase state are sampled at the first serialization
    // of this mode for this observer, but no later than one official packet
    // after its creation was queued. Already-sent frames are immutable.
    pub(super) fn update_unpublished_pursuits(&mut self) {
        if self.replication_queue.len() < 2 {
            return;
        }
        let tail = self.replication_queue.len() - 1;
        let (section, _, calls, chunks) = &self.replication_queue[tail];
        if *chunks != 0 {
            return;
        }
        let targets: BTreeSet<_> = calls
            .iter()
            .filter_map(fine)
            .map(|(call, ..)| call.target)
            .chain(
                section
                    .records
                    .iter()
                    .filter(|r| opening_change(r))
                    .map(|r| r.id),
            )
            .collect();
        for target in targets {
            if self.opening_sealed(target) {
                continue;
            }
            if self
                .rpc_queue
                .iter()
                .any(|(reply, _)| fine(reply).is_some_and(|(call, ..)| call.target == target))
            {
                continue;
            }
            let Some((index, record)) = unpublished(&self.replication_queue, target) else {
                continue;
            };
            let (mut opening, old_first, opening_calls, _) = self.replication_queue[index].clone();
            let (mut later, old_last, mut later_calls, _) = self.replication_queue[tail].clone();
            if !fold(&mut opening.records[record], &mut later, &mut later_calls) {
                continue;
            }
            let (Ok(first), Ok(last)) = (
                replication_frame(&opening, &opening_calls, 0),
                replication_frame(&later, &later_calls, 0),
            ) else {
                continue;
            };
            let total = self.replication_bits - old_first - old_last + first.len() + last.len();
            if first.len() <= self.max_replication_frame_bits
                && last.len() <= self.max_replication_frame_bits
                && total <= MAX_REPLICATION_QUEUE_BITS
            {
                self.replication_queue[index] = (opening, first.len(), opening_calls, 0);
                self.replication_queue[tail] = (later, last.len(), later_calls, 0);
                self.replication_bits = total;
            }
        }
    }
}

fn fold(opening: &mut Record, later: &mut Section, calls: &mut Vec<HostRpc>) -> bool {
    let target = opening.id;
    let Some(Initial::Entity {
        fields: initial, ..
    }) = &mut opening.initial
    else {
        return false;
    };
    let Update::Entity {
        fields: first_update,
        binding,
    } = &mut opening.update
    else {
        return false;
    };
    if !matches!(initial.first(), Some(entity::Initial::GameModeRoot(_)))
        || later.deleted.contains(&target)
        || later
            .records
            .iter()
            .any(|r| r.id == target && r.initial.is_some())
    {
        return false;
    }
    let Some(entity::Initial::RpcCopFineTracker { rpc, snapshot }) = initial.get_mut(FINE_TRACKER)
    else {
        return false;
    };
    let endpoint = (target, rpc.selector, rpc.serial);
    let this_fine = |reply: &HostRpc| {
        let (call, action, amount) = fine(reply)?;
        ((call.target, call.selector, call.serial) == endpoint).then_some((action, amount))
    };
    let mut changed = false;
    for (action, amount) in calls.iter().filter_map(this_fine) {
        let (Ok(action), Ok(amount)) = (i8::try_from(action), i16::try_from(amount)) else {
            return false;
        };
        if let Some((_, _, sum)) = snapshot.entries.iter_mut().find(|e| e.0 == action) {
            let Some(total) = sum.checked_add(amount) else {
                return false;
            };
            *sum = total;
        } else {
            snapshot.entries.push((action, 1, amount));
        }
        changed = true;
    }
    if changed {
        snapshot.entries.sort_by_key(|e| e.0);
        calls.retain(|call| this_fine(call).is_none());
    }
    later.records.retain_mut(|record| {
        if record.id != target {
            return true;
        }
        let Update::Entity {
            fields,
            binding: next,
        } = &mut record.update
        else {
            return true;
        };
        if binding != next {
            return true;
        }
        let mut folded = false;
        for (i, ((original, first), change)) in initial
            .iter_mut()
            .zip(first_update.iter_mut())
            .zip(fields.iter_mut())
            .enumerate()
        {
            match (i, original, &*change) {
                (
                    9 | 10 | 12,
                    entity::Initial::BoolProperty(property),
                    Some(entity::Update::BoolProperty(Some(value))),
                ) => *property = Some(*value),
                (
                    FINE_TRACKER,
                    entity::Initial::RpcCopFineTracker { snapshot, .. },
                    Some(entity::Update::CopFineTracker(Some(heat))),
                ) => {
                    snapshot.values[0] = *heat;
                    first.clone_from(change);
                }
                _ => continue,
            }
            *change = None;
            folded = true;
        }
        changed |= folded;
        !folded || fields.iter().any(Option::is_some)
    });
    if later.records.is_empty() {
        later.setup = None;
    }
    changed
}

// ServerGameModeEntity saves the manager wall time at construction and reads
// it again for the initial record (0x144063277, 0x14406499d). Both calls use
// the world clock; the ghost section has its own replication clock origin.
pub(super) fn sample_ages(section: &mut Section, now_ms: u64) {
    for record in &mut section.records {
        if let Some(Initial::Entity { fields, .. }) = &mut record.initial
            && matches!(
                fields.get(FINE_TRACKER),
                Some(entity::Initial::RpcCopFineTracker { .. })
            )
            && let Some(entity::Initial::GameModeRoot(root)) = fields.first_mut()
        {
            root.age =
                ((now_ms as f64 / 1000. - f64::from_bits(root.start)).max(0.) as f32).to_bits();
        }
    }
}
