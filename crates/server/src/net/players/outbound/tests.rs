// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Production order of the listener's owned output (E1282): the queue model
//! on constructed values, then the world flush on a real session.
use super::*;
use crate::net::players::{PlayerListener, returning, test_wire};
use nfs_world::{
    application::OUTBOUND_FRAME_BITS,
    logic::{EntityRef, Fire},
    replication::{
        Initial, Record, Update, location_map, players::Players, section::split_timed_records,
    },
    session::{Event, Host, testing::sending_host},
};
use std::collections::BTreeMap;

fn fire(ghost: u16, event: u32) -> HostRpc {
    HostRpc::Event(Fire {
        events: nfs_world::logic::Events::one(event),
        player: None,
        target: EntityRef { ghost, entity: 1 },
    })
}

fn section(records: Vec<Record>, deleted: Vec<u16>) -> Section {
    let mut section = returning::empty_section();
    section.records = records;
    section.deleted = deleted;
    section
}

/// Constructed records for the queue model (never encoded).
fn created(id: u16) -> Record {
    Record {
        id,
        initial: Some(Initial::ParticipantLocationMap),
        update: Update::ParticipantLocationMap(location_map::Update { groups: None }),
    }
}
fn changed(id: u16) -> Record {
    Record {
        id,
        initial: None,
        update: Update::ParticipantLocationMap(location_map::Update { groups: None }),
    }
}
fn snapshot(id: u16) -> Record {
    Record {
        id,
        initial: None,
        update: Update::ParticipantLocationMap(location_map::Update {
            groups: Some(Vec::new()),
        }),
    }
}

#[test]
fn snapshot_sections_neither_block_nor_wait() {
    // An earlier snapshot of the named object does not hold a notification.
    let mut outbound = Outbound::default();
    outbound.push_section(section(vec![snapshot(5)], vec![]));
    outbound.seal();
    outbound.push_rpc(fire(5, 1));
    assert!(nfs_world::session::snapshots_only(&outbound.sections[0]));
    assert_eq!(outbound.rpc_blocker(), None);
    assert_eq!(outbound.ready(false, true), Some(Ready::Rpc));
    // A later snapshot does not wait for an earlier notification naming it.
    let mut outbound = Outbound::default();
    outbound.push_rpc(fire(5, 1));
    outbound.seal();
    outbound.push_section(section(vec![snapshot(5)], vec![]));
    assert_eq!(outbound.lane_blocker(), None);
    assert_eq!(outbound.ready(true, false), Some(Ready::Lane));
    // A later state change of the named object does wait.
    let mut outbound = Outbound::default();
    outbound.push_rpc(fire(5, 1));
    outbound.seal();
    outbound.push_section(section(vec![changed(5)], vec![]));
    let blocker = outbound.lane_blocker().unwrap();
    assert_eq!((blocker.kind, blocker.touched), ("notification", vec![5]));
    assert_eq!(outbound.ready(true, false), None);
    assert_eq!(outbound.ready(true, true), Some(Ready::Rpc));
    // Snapshots do not count against a barrier either.
    let mut outbound = Outbound::default();
    outbound.push_section(section(vec![snapshot(5)], vec![]));
    let barrier = outbound.barrier();
    assert!(outbound.passed(barrier));
}

#[test]
fn notification_rules_follow_production_order() {
    let mut outbound = Outbound::default();
    // An unrelated earlier lifecycle section does not hold a notification.
    outbound.push_section(section(vec![created(40)], vec![]));
    outbound.push_section(section(vec![changed(41)], vec![42]));
    outbound.seal();
    outbound.push_rpc(fire(5, 1));
    assert_eq!(outbound.rpc_blocker(), None);
    assert_eq!(outbound.ready(false, true), Some(Ready::Rpc));
    outbound.rpcs.clear();
    // One that changes, deletes or creates a named object does.
    for touching in [
        section(vec![changed(5)], vec![]),
        section(vec![], vec![5]),
        section(vec![created(5)], vec![]),
    ] {
        let mut outbound = Outbound::default();
        outbound.push_section(touching);
        outbound.seal();
        outbound.push_rpc(fire(5, 1));
        let blocker = outbound.rpc_blocker().unwrap();
        assert_eq!((blocker.kind, blocker.touched), ("section", vec![5]));
        assert_eq!(outbound.ready(true, true), Some(Ready::Lane));
    }
    // Within one flush epoch sections come first, as the flush always took
    // them: a call may name an object its own step creates.
    let mut outbound = Outbound::default();
    outbound.push_rpc(fire(6, 1));
    outbound.push_section(section(vec![created(6)], vec![]));
    assert_eq!(outbound.rpc_blocker().unwrap().kind, "section");
    assert_eq!(outbound.lane_blocker(), None);
    // Any earlier entry holds a notification; later output does not.
    let mut outbound = Outbound::default();
    outbound.push_entry((section(vec![changed(40)], vec![]), vec![]));
    outbound.seal();
    outbound.push_rpc(fire(5, 1));
    assert_eq!(outbound.rpc_blocker().unwrap().kind, "entry");
    let mut outbound = Outbound::default();
    outbound.push_rpc(fire(5, 1));
    outbound.seal();
    outbound.push_entry((section(vec![changed(40)], vec![]), vec![]));
    outbound.push_section(section(vec![changed(5)], vec![]));
    assert_eq!(outbound.rpc_blocker(), None);
    assert_eq!(outbound.lane_blocker().unwrap().kind, "notification");
}

#[test]
fn a_notification_produced_before_the_creation_it_names_waits_without_deadlock() {
    let mut outbound = Outbound::default();
    // The call names 7 and 8; a later section changes 8, a still later one
    // creates 7. The call waits for the creation, so neither lane item may
    // wait for the call.
    outbound.push_rpc(HostRpc::Participant(
        nfs_world::participants::Notification {
            endpoint: nfs_world::participants::Endpoint {
                scene: 7,
                selector: 1,
                serial: nfs_protocol::world::rpc::Serial::new(0).unwrap(),
            },
            participant: 8,
            call: nfs_world::participants::Call::Enter,
        },
    ));
    outbound.seal();
    outbound.push_section(section(vec![changed(8)], vec![]));
    outbound.seal();
    outbound.push_section(section(vec![created(7)], vec![]));
    assert_eq!(outbound.rpc_blocker().unwrap().kind, "later creation");
    let mut order = Vec::new();
    while let Some(ready) = outbound.ready(true, true) {
        match ready {
            Ready::Lane => {
                order.push("lane");
                outbound.pop_lane();
            }
            Ready::Rpc => {
                order.push("rpc");
                outbound.rpcs.pop_front();
            }
        }
    }
    assert_eq!(order, ["lane", "lane", "rpc"]);
}

#[test]
fn barriers_ignore_output_produced_after_them() {
    let mut outbound = Outbound::default();
    outbound.push_entry((section(vec![changed(1)], vec![]), vec![]));
    outbound.push_rpc(fire(2, 1));
    outbound.push_section(section(vec![changed(3)], vec![]));
    let barrier = outbound.barrier();
    assert!(!outbound.passed(barrier));
    outbound.seal();
    // Later inflow of every kind.
    outbound.push_entry((section(vec![changed(1)], vec![]), vec![]));
    outbound.push_rpc(fire(2, 2));
    outbound.push_section(section(vec![changed(3)], vec![]));
    outbound.entries.pop_front();
    assert!(!outbound.passed(barrier));
    outbound.rpcs.pop_front();
    assert!(!outbound.passed(barrier));
    outbound.sections.pop_front();
    assert!(outbound.passed(barrier), "only later output remains");
    assert_eq!(outbound.len(), (1, 1, 1));
}

#[test]
fn a_lane_barrier_ignores_notifications_and_snapshots() {
    let mut outbound = Outbound::default();
    outbound.push_rpc(fire(2, 1));
    outbound.append_sections([section(vec![snapshot(4)], vec![])]);
    let barrier = outbound.barrier();
    assert!(outbound.lane_passed(barrier));
    assert!(!outbound.passed(barrier), "the notification still waits");
    outbound.push_entry((section(vec![changed(1)], vec![]), vec![]));
    assert!(!outbound.lane_passed(outbound.barrier()));
    outbound.seal();
    // Later inflow does not hold the earlier barrier.
    let barrier = outbound.barrier();
    outbound.entries.pop_front();
    outbound.seal();
    outbound.push_entry((section(vec![changed(1)], vec![]), vec![]));
    outbound.push_section(section(vec![changed(3)], vec![]));
    assert!(outbound.lane_passed(barrier));
}

#[test]
fn a_snapshot_never_joins_a_tail_across_a_later_entry() {
    let snapshot_section = |id| {
        let mut s = section(vec![snapshot(id)], vec![]);
        s.setup = Some(nfs_world::replication::section::Setup::RawEscape([0; 3]));
        s
    };
    let mut outbound = Outbound::default();
    outbound.append_sections([snapshot_section(1)]);
    outbound.append_sections([snapshot_section(1)]);
    assert_eq!(outbound.sections.len(), 1, "snapshots coalesce");
    outbound.seal();
    outbound.push_entry((section(vec![changed(9)], vec![]), vec![]));
    outbound.seal();
    assert_eq!(outbound.section_slots([&snapshot_section(1)]), 1);
    outbound.append_sections([snapshot_section(1)]);
    assert_eq!(outbound.sections.len(), 2, "kept behind the entry");
    let order: Vec<_> = std::iter::from_fn(|| {
        let head = match outbound.lane_head()? {
            LaneHead::Section(_) => "section",
            LaneHead::Entry(_) => "entry",
        };
        outbound.pop_lane();
        Some(head)
    })
    .collect();
    assert_eq!(order, ["section", "entry", "section"]);
}

#[test]
fn output_produced_after_following_entries_waits_for_an_entry_of_the_same_epoch() {
    let mut outbound = Outbound::default();
    outbound.push_entry((section(vec![created(9)], vec![]), vec![]));
    // Within the entry's epoch a section produced now would sort before it,
    // and a call would not wait for it.
    let mut same_epoch = outbound.clone();
    same_epoch.push_section(section(vec![changed(9)], vec![]));
    same_epoch.push_rpc(fire(9, 1));
    assert!(matches!(same_epoch.lane_head(), Some(LaneHead::Section(_))));
    assert_ne!(
        same_epoch.rpc_blocker().map(|blocker| blocker.kind),
        Some("entry")
    );
    // A client frame's output follows it.
    outbound.follow_entries();
    outbound.push_section(section(vec![changed(9)], vec![]));
    outbound.push_rpc(fire(9, 1));
    assert!(matches!(outbound.lane_head(), Some(LaneHead::Entry(_))));
    assert_eq!(outbound.rpc_blocker().unwrap().kind, "entry");
    let order: Vec<_> = std::iter::from_fn(|| {
        let ready = outbound.ready(true, true)?;
        match ready {
            Ready::Lane => {
                let kind = match outbound.lane_head()? {
                    LaneHead::Section(_) => "section",
                    LaneHead::Entry(_) => "entry",
                };
                outbound.pop_lane();
                Some(kind)
            }
            Ready::Rpc => {
                outbound.rpcs.pop_front();
                Some("rpc")
            }
        }
    })
    .collect();
    assert_eq!(order, ["entry", "section", "rpc"]);
    // Entries of earlier epochs already precede it: no new epoch.
    let mut outbound = Outbound::default();
    outbound.push_entry((section(vec![changed(9)], vec![]), vec![]));
    outbound.seal();
    let barrier = outbound.barrier();
    outbound.follow_entries();
    assert_eq!(outbound.barrier(), barrier);
    // Without waiting entries nothing changes either.
    let mut outbound = Outbound::default();
    let barrier = outbound.barrier();
    outbound.follow_entries();
    assert_eq!(outbound.barrier(), barrier);
}

#[test]
fn records_join_a_tail_only_when_nothing_they_follow_stands_between() {
    let tail = || section(vec![changed(1)], vec![]);
    // Nothing in between, or only output of the current epoch (a section
    // produced now sorts before it anyway).
    let mut outbound = Outbound::default();
    outbound.push_section(tail());
    outbound.push_entry((section(vec![changed(9)], vec![]), vec![]));
    outbound.push_rpc(fire(5, 1));
    assert_eq!(outbound.joinable_tail(&[5]), Some(&tail()));
    // An entry of an earlier epoch than now, after the tail.
    let mut outbound = Outbound::default();
    outbound.push_section(tail());
    outbound.seal();
    outbound.push_entry((section(vec![changed(9)], vec![]), vec![]));
    outbound.seal();
    assert_eq!(outbound.joinable_tail(&[5]), None);
    assert_eq!(outbound.joinable_tail(&[]), None);
    // A call of an earlier epoch naming one of the objects; one naming
    // others does not matter, and neither does any call for a snapshot.
    let mut outbound = Outbound::default();
    outbound.push_section(tail());
    outbound.seal();
    outbound.push_rpc(fire(5, 1));
    outbound.seal();
    assert_eq!(outbound.joinable_tail(&[5]), None);
    assert_eq!(outbound.joinable_tail(&[6]), Some(&tail()));
    assert_eq!(outbound.joinable_tail(&[]), Some(&tail()));
}

#[test]
fn queued_calls_keep_the_objects_they_name() {
    let mut outbound = Outbound::default();
    let calls = [fire(5, 1), fire(6, 2), fire(7, 3), fire(6, 4)];
    outbound.extend_rpcs(calls);
    outbound.push_section(section(vec![changed(6)], vec![]));
    outbound.rpcs.retain(|call| *call != fire(6, 2));
    outbound.rpcs.pop_front();
    let named: Vec<Vec<u16>> = outbound
        .rpcs
        .calls()
        .map(|(_, objects)| objects.to_vec())
        .collect();
    let expected: Vec<Vec<u16>> = outbound.rpcs.iter().map(|call| call.objects()).collect();
    assert_eq!(named, expected);
    assert_eq!(named, [vec![7], vec![6]]);
    // Sections and entries name none.
    assert!(
        outbound
            .sections
            .items
            .iter()
            .all(|stamped| stamped.objects.is_empty())
    );
}

/// A deterministic generator for the seeded cases (no new dependency).
struct Seeded(u64);
impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

#[derive(Clone, Debug)]
enum Made {
    Section(Section),
    Entry,
    Rpc(u16),
    /// A call queued with `extend_rpcs_after_sections`.
    Following(u16),
}

#[test]
fn ordering_property_holds_for_seeded_interleavings() {
    for seed in 1..=2_000u64 {
        let mut random = Seeded(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let total = 1 + random.below(64) as usize;
        let mut outbound = Outbound::default();
        // Base objects 1-4 exist; creations use fresh ids, and calls name
        // only objects whose creation was produced before them.
        let mut known: Vec<u16> = (1..=4).collect();
        let mut fresh = 100u16;
        let mut made: Vec<(Stamp, Made)> = Vec::new();
        let mut left: Vec<u32> = Vec::new();
        let mut rounds_after = 0usize;
        let mut produced = 0usize;
        let tag = |index: usize| index as u32;
        loop {
            // Produce up to three items, with flush boundaries in between.
            for _ in 0..random.below(4) {
                if produced == total {
                    break;
                }
                let id = known[random.below(known.len() as u64) as usize];
                let t = tag(made.len());
                let item = match random.below(7) {
                    0 => {
                        let mut s = section(vec![snapshot(id)], vec![]);
                        s.float_bits = Some(t);
                        outbound.push_section(s.clone());
                        Made::Section(s)
                    }
                    1 => {
                        let mut s = section(vec![changed(id)], vec![]);
                        s.float_bits = Some(t);
                        outbound.push_section(s.clone());
                        Made::Section(s)
                    }
                    2 => {
                        fresh += 1;
                        known.push(fresh);
                        let mut s = section(vec![created(fresh)], vec![]);
                        s.float_bits = Some(t);
                        outbound.push_section(s.clone());
                        Made::Section(s)
                    }
                    3 => {
                        let mut s = section(vec![], vec![id]);
                        s.float_bits = Some(t);
                        outbound.push_section(s.clone());
                        Made::Section(s)
                    }
                    4 => {
                        let mut s = section(vec![changed(id)], vec![]);
                        s.float_bits = Some(t);
                        outbound.push_entry((s, vec![fire(id, t)]));
                        Made::Entry
                    }
                    5 => {
                        outbound.extend_rpcs_after_sections([fire(id, t)]);
                        Made::Following(id)
                    }
                    _ => {
                        outbound.push_rpc(fire(id, t));
                        Made::Rpc(id)
                    }
                };
                let stamp = match &item {
                    Made::Section(_) => outbound.sections.back_stamp(),
                    Made::Entry => outbound.entries.back_stamp(),
                    Made::Rpc(_) | Made::Following(_) => outbound.rpcs.back_stamp(),
                }
                .unwrap();
                made.push((stamp, item));
                produced += 1;
                if random.below(3) == 0 {
                    outbound.seal();
                }
            }
            // One session tick: one lane item and up to fifteen calls.
            let (mut lane, mut rpcs) = (1, 15);
            while let Some(ready) = outbound.ready(lane > 0, rpcs > 0) {
                match ready {
                    Ready::Lane => {
                        let t = match outbound.lane_head().unwrap() {
                            LaneHead::Section(s) => s.float_bits.unwrap(),
                            LaneHead::Entry((s, _)) => s.float_bits.unwrap(),
                        };
                        left.push(t);
                        outbound.pop_lane();
                        lane -= 1;
                    }
                    Ready::Rpc => {
                        let HostRpc::Event(f) = outbound.rpcs.pop_front().unwrap() else {
                            unreachable!()
                        };
                        left.push(f.event());
                        rpcs -= 1;
                    }
                }
            }
            outbound.seal();
            if produced == total {
                rounds_after += 1;
                if outbound.len() == (0, 0, 0) {
                    break;
                }
                assert!(
                    rounds_after <= total + 1,
                    "seed {seed}: not drained after {rounds_after} ticks"
                );
            }
        }
        // Every item leaves exactly once.
        let mut sorted = left.clone();
        sorted.sort_unstable();
        assert_eq!(
            sorted,
            (0..made.len() as u32).collect::<Vec<_>>(),
            "seed {seed}"
        );
        let position: BTreeMap<u32, usize> =
            left.iter().enumerate().map(|(i, t)| (*t, i)).collect();
        let before = |a: usize, b: usize| position[&tag(a)] < position[&tag(b)];
        for (b, (sb, item_b)) in made.iter().enumerate() {
            for (a, (sa, item_a)) in made.iter().enumerate() {
                if sa >= sb {
                    continue;
                }
                let required = match (item_a, item_b) {
                    // A call follows every earlier entry and every earlier
                    // non-snapshot section touching it; a following call
                    // every earlier section and entry.
                    (Made::Entry, Made::Rpc(_) | Made::Following(_)) => true,
                    (Made::Section(_), Made::Following(_)) => true,
                    (Made::Section(s), Made::Rpc(id)) => {
                        !snapshot_only(s) && touched(s, &[*id]) == vec![*id]
                    }
                    // An entry follows every earlier call; a non-snapshot
                    // section every earlier call naming what it changes.
                    (Made::Rpc(_) | Made::Following(_), Made::Entry) => true,
                    (Made::Rpc(id) | Made::Following(id), Made::Section(s)) => {
                        !snapshot_only(s) && changes(s, &[*id])
                    }
                    // Sections and entries keep one FIFO; calls theirs.
                    (Made::Rpc(_) | Made::Following(_), Made::Rpc(_) | Made::Following(_)) => true,
                    (Made::Section(_) | Made::Entry, Made::Section(_) | Made::Entry) => true,
                };
                if required {
                    assert!(
                        before(a, b),
                        "seed {seed}: {item_a:?} ({sa:?}) must leave before {item_b:?} ({sb:?})"
                    );
                }
            }
        }
    }
}

fn snapshot_only(section: &Section) -> bool {
    nfs_world::session::snapshots_only(section)
}

/// A real session that holds the scenes of a small world, and a listener.
struct Bench {
    players: Players,
    host: Host,
    now: u64,
    listener: PlayerListener,
    scenes: Vec<u16>,
    next_level: u16,
}
impl Bench {
    fn new() -> Self {
        let mut players = Players::default();
        let mut records = crate::event_logic::tests::add_scenes(&mut players, 1);
        records.extend(crate::event_logic::tests::add_scenes(&mut players, 4));
        let scenes = records.iter().map(|r| r.id).collect();
        let (mut host, mut now) = sending_host(1..=60);
        for section in split_timed_records(records, OUTBOUND_FRAME_BITS - 104).unwrap() {
            host.queue_replication(section).unwrap();
        }
        while host.replication_progress().1 > 0 {
            now += 50;
            host.poll(now);
            assert!(now < 10_000, "the scenes drain");
        }
        Self {
            players,
            host,
            now,
            listener: PlayerListener::new(fixture_persona()),
            scenes,
            next_level: 7,
        }
    }
    /// Three new scenes; the creation section and the first new id.
    fn creation(&mut self) -> (u16, Section) {
        let records = crate::event_logic::tests::add_scenes(&mut self.players, self.next_level);
        self.next_level += 3;
        let id = records[0].id;
        let mut sections = split_timed_records(records, OUTBOUND_FRAME_BITS - 104).unwrap();
        assert_eq!(sections.len(), 1);
        (id, sections.remove(0))
    }
    /// A state change of an existing scene (its current state again).
    fn change(&self, id: u16) -> Section {
        let mut record = self
            .players
            .objects()
            .snapshot()
            .into_iter()
            .find(|r| r.id == id)
            .unwrap();
        record.initial = None;
        let mut sections = split_timed_records(vec![record], OUTBOUND_FRAME_BITS - 104).unwrap();
        sections.remove(0)
    }
    /// Fill the session's replication queue with unrelated state changes.
    fn fill_session(&mut self) {
        let filler = self.change(self.scenes[5]);
        while self.host.queue_replication(filler.clone()).is_ok() {}
        assert_eq!(
            self.host.replication_progress().1,
            nfs_world::session::MAX_REPLICATION_QUEUE
        );
    }
    fn flush(&mut self) {
        test_wire::flush(&mut self.listener, &mut self.host)
            .unwrap_or_else(|refused| panic!("flush refused: {refused:?}"));
    }
    fn poll(&mut self) -> Vec<Event> {
        self.now += nfs_world::session::REPLICATION_INTERVAL_MS;
        self.host.poll(self.now).events
    }
}
fn fixture_persona() -> u64 {
    crate::event_logic::tests::PERSONA
}
fn notifications(events: &[Event]) -> usize {
    events
        .iter()
        .map(|e| match e {
            Event::RpcNotifications { count, .. } => *count,
            _ => 0,
        })
        .sum()
}

#[test]
fn rpc_overtakes_an_earlier_unrelated_lifecycle_section_while_the_session_is_full() {
    let mut b = Bench::new();
    b.fill_session();
    let (_, creation) = b.creation();
    b.listener.outbound.push_section(creation);
    b.flush();
    assert_eq!(b.listener.outbound.sections.len(), 1, "the session is full");
    // A race answer produced later names a long-lived object only.
    b.listener.outbound.push_rpc(fire(b.scenes[0], 7));
    b.flush();
    assert!(b.listener.outbound.rpcs.is_empty());
    assert_eq!(b.host.rpc_progress().1, 1);
    assert_eq!(b.listener.outbound.sections.len(), 1);
    // The next replication frame carries it ahead of its records.
    let events = b.poll();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Replication { .. })),
        "{events:?}"
    );
    assert_eq!(notifications(&events), 1);
}

#[test]
fn rpc_waits_for_the_pending_creation_of_an_object_it_names() {
    let mut b = Bench::new();
    b.fill_session();
    let (created, creation) = b.creation();
    b.listener.outbound.push_section(creation);
    b.flush();
    b.listener.outbound.push_rpc(fire(created, 8));
    b.flush();
    assert_eq!(
        b.listener.outbound.rpcs.len(),
        1,
        "held behind its creation"
    );
    assert_eq!(b.host.rpc_progress().1, 0);
    let mut creation_frame = None;
    let mut sent_in = None;
    for _ in 0..80 {
        let before = b.host.replication_progress().0;
        let events = b.poll();
        if notifications(&events) > 0 {
            sent_in = Some(before);
            break;
        }
        let queued = b.listener.outbound.sections.len();
        b.flush();
        if queued == 1 && b.listener.outbound.sections.is_empty() {
            // Its position among frames sent by this session.
            let (sent, waiting) = b.host.replication_progress();
            creation_frame = Some(sent + waiting);
        }
    }
    let (creation_frame, sent_in) = (creation_frame.unwrap(), sent_in.unwrap());
    assert!(
        sent_in >= creation_frame,
        "the call went out after frame {sent_in}, its creation is frame {creation_frame}"
    );
}

#[test]
fn rpc_produced_before_the_creation_it_names_waits_for_that_creation() {
    let mut b = Bench::new();
    let (created, creation) = b.creation();
    // The call's step ran before the step that creates its object.
    b.listener.outbound.push_rpc(fire(created, 8));
    b.listener.outbound.seal();
    b.listener.outbound.push_section(creation);
    b.flush();
    assert_eq!(b.listener.outbound.len(), (0, 0, 0));
    assert_eq!(b.host.replication_progress().1, 1);
    assert_eq!(b.host.rpc_progress().1, 1);
}

#[test]
fn rpc_produced_before_a_deletion_of_its_object_leaves_first() {
    let mut b = Bench::new();
    let victim = b.scenes[2];
    b.listener.outbound.push_rpc(fire(victim, 9));
    b.listener.outbound.seal();
    b.listener
        .outbound
        .push_section(section(vec![], vec![victim]));
    // Before: the deletion reached the session first and the call was
    // refused as naming an unknown object, which closed the world.
    b.flush();
    assert_eq!(b.listener.outbound.len(), (0, 0, 0));
    assert_eq!(b.host.rpc_progress().1, 1);
    assert_eq!(b.host.replication_progress().1, 1);
    let events = b.poll();
    assert_eq!(
        notifications(&events),
        1,
        "ahead of the deletion: {events:?}"
    );
    assert_eq!(b.host.replication_progress().1, 0);
}

#[test]
fn later_rpcs_do_not_overtake_an_earlier_entry_and_the_entry_waits_for_earlier_rpcs() {
    let mut b = Bench::new();
    let (a, c) = (b.scenes[0], b.scenes[1]);
    b.listener.outbound.push_rpc(fire(a, 1));
    b.listener.outbound.seal();
    let change = b.change(c);
    b.listener.outbound.push_entry((change, vec![fire(c, 2)]));
    b.listener.outbound.seal();
    b.listener.outbound.push_rpc(fire(a, 3));
    b.flush();
    // The first call left; the entry waits for the session to send it; the
    // later call waits for the entry.
    assert_eq!(b.host.rpc_progress().1, 1);
    assert_eq!(b.listener.outbound.len(), (0, 1, 1));
    assert_eq!(notifications(&b.poll()), 1);
    b.flush();
    assert_eq!(b.listener.outbound.len(), (0, 0, 0));
    assert_eq!(b.host.replication_progress().1, 1);
    assert_eq!(b.host.rpc_progress().1, 1);
    // The entry's frame carries its own call only; the later call follows.
    let entry_frame = b.poll();
    assert!(
        entry_frame
            .iter()
            .any(|e| matches!(e, Event::Replication { .. }))
    );
    assert_eq!(notifications(&entry_frame), 1);
    assert_eq!(b.host.rpc_progress().1, 1);
    assert_eq!(notifications(&b.poll()), 1);
    // Published calls count the eager and call-only ones, not entry calls.
    assert_eq!(b.host.rpc_progress(), (2, 0));
}

#[test]
fn one_listeners_backlog_does_not_delay_anothers_rpcs() {
    let mut a = Bench::new();
    let mut b = Bench::new();
    a.fill_session();
    // Listener A at its section bound behind an entry, with a waiting call.
    let change = a.change(a.scenes[1]);
    a.listener
        .outbound
        .resize_sections(super::super::MAX_PENDING, change.clone());
    a.listener.outbound.push_entry((change, vec![]));
    a.listener.outbound.seal();
    a.listener.outbound.push_rpc(fire(a.scenes[0], 1));
    a.flush();
    assert_eq!(
        a.listener.outbound.rpcs.len(),
        1,
        "A's call waits for its entry"
    );
    // B's call is answered in its next frame.
    b.listener.outbound.push_rpc(fire(b.scenes[0], 1));
    b.flush();
    let mut waited = 0;
    while b.host.rpc_progress().0 == 0 {
        b.poll();
        waited += nfs_world::session::REPLICATION_INTERVAL_MS;
        assert!(waited <= 100, "B's call waited {waited} ms");
    }
    assert_eq!(a.listener.outbound.rpcs.len(), 1);
    assert_eq!(
        a.listener.outbound.sections.len(),
        super::super::MAX_PENDING
    );
}

#[test]
fn a_held_notification_is_reported_once_with_its_age_and_blocker() {
    let mut listener = PlayerListener::new(fixture_persona());
    listener.world_ms = 1_000;
    listener.outbound.set_clock(1_000);
    listener
        .outbound
        .push_entry((section(vec![changed(4)], vec![]), vec![]));
    listener.outbound.seal();
    listener.outbound.push_rpc(fire(5, 1));
    listener.world_ms = 1_900;
    listener.report_long_wait(1);
    assert_eq!(listener.long_wait.1, 0, "not yet over the limit");
    let load = listener.loop_load();
    assert_eq!(
        (load.oldest_rpc_ms, load.oldest_entry_ms),
        (Some(900), Some(900))
    );
    listener.world_ms = 1_000 + LONG_WAIT_MS + 1;
    listener.report_long_wait(1);
    listener.report_long_wait(1);
    assert_eq!(listener.long_wait.1, 1, "once per held notification");
    // A notification waiting only in the session is not reported here.
    listener.outbound.entries.clear();
    listener.outbound.rpcs.clear();
    listener.outbound.push_rpc(fire(5, 2));
    listener.world_ms = 10_000;
    listener.report_long_wait(1);
    assert_eq!(listener.long_wait.1, 1);
    assert_eq!(listener.loop_load().oldest_entry_ms, None);
}

#[test]
fn a_following_call_waits_for_earlier_unrelated_sections_here_and_in_the_session() {
    // The ordinary call of `rpc_overtakes_an_earlier_unrelated_lifecycle_
    // section_while_the_session_is_full`, queued as following: it names a
    // long-lived object only, yet waits for the section produced before it.
    let mut b = Bench::new();
    b.fill_session();
    let (_, creation) = b.creation();
    b.listener.outbound.push_section(creation);
    b.listener
        .outbound
        .extend_rpcs_after_sections([fire(b.scenes[0], 7)]);
    assert_eq!(
        b.listener.outbound.rpc_blocker().unwrap().kind,
        "followed section"
    );
    b.flush();
    assert_eq!(b.listener.outbound.len(), (1, 0, 1), "both wait here");
    assert_eq!(b.host.rpc_progress().1, 0);
    let mut creation_frame = None;
    let mut sent_in = None;
    for _ in 0..80 {
        let events = b.poll();
        if notifications(&events) > 0 {
            sent_in = Some(b.host.replication_progress().0);
            break;
        }
        let queued = b.listener.outbound.sections.len();
        b.flush();
        if creation_frame.is_none() && queued == 1 && b.listener.outbound.sections.is_empty() {
            // Its position among frames sent by this session.
            let (sent, waiting) = b.host.replication_progress();
            creation_frame = Some(sent + waiting);
            // A later unrelated section does not hold the call.
            let filler = b.change(b.scenes[5]);
            b.listener.outbound.push_section(filler);
        }
    }
    let (creation_frame, sent_in) = (creation_frame.unwrap(), sent_in.unwrap());
    assert_eq!(
        sent_in, creation_frame,
        "the call rides with the section it follows, not ahead of it nor after the later one"
    );
    assert_eq!(b.listener.outbound.rpcs.len(), 0);
}
