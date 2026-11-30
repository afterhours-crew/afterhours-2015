// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The Rich Presence lane on the synthetic event: the listener creates one
//! logic per participant and follows the owned event's held categories.
//! Layout, asset and categories are local test values.
use super::*;
use crate::presence;
use nfs_content::participant_logic::{Field as LayoutField, Layout, Owner};
use nfs_world::replication::{Initial, Update as RecordUpdate, entity};

const RACE_CATEGORY: u32 = 41;
const DRIFT_CATEGORY: u32 = 42;
/// Serializers of the race and drift bools in the test layout.
const RACE_FIELD: usize = 1;
const DRIFT_FIELD: usize = 2;

fn presence_content() -> Arc<presence::Content> {
    let mut fields = vec![LayoutField {
        kind: entity::Kind::Root,
        channel: None,
    }];
    fields.extend((0..2).map(|_| LayoutField {
        kind: entity::Kind::BoolProperty,
        channel: None,
    }));
    let layout = Layout {
        asset: entity::creation::Asset {
            bundle: 33,
            type_id: 10,
            local_index: 5,
        },
        catalog: vec![(10, 6)],
        scene_content_key: fixture::RACE,
        owner: Owner::Scene,
        bus_count: 1,
        fields,
    };
    Arc::new(
        presence::Content::new(
            layout,
            vec![
                presence::Field {
                    serializer: RACE_FIELD,
                    categories: [RACE_CATEGORY].into(),
                },
                presence::Field {
                    serializer: DRIFT_FIELD,
                    categories: [DRIFT_CATEGORY].into(),
                },
            ],
        )
        .unwrap(),
    )
}

/// The synthetic sprint carries the race category; presence is installed.
fn harness() -> Harness {
    let mut h = Harness::new();
    let mut event = h.content.event().clone();
    event.categories = BTreeSet::from([RACE_CATEGORY]);
    h.content = Arc::new(
        event_logic::Content::new(
            event,
            h.content.category().into(),
            nfs_services::speedwall::Layout::TimeRep,
        )
        .unwrap(),
    );
    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
    h.listener.presence.content = Some(presence_content());
    h
}

/// One world tick: the event step, then presence. Returns presence's records.
fn tick(h: &mut Harness, now: u64, inputs: Vec<Input>) -> Vec<replication::Record> {
    h.run(now, inputs);
    h.listener.advance_presence(now).unwrap();
    h.listener
        .outbound
        .sections
        .drain(..)
        .flat_map(|s| s.records)
        .collect()
}

fn presence_ghosts(h: &Harness, asset: entity::creation::Asset) -> Vec<u16> {
    h.world()
        .iter()
        .filter(
            |(_, o)| matches!(&o.initial, Initial::Entity { prefix, .. } if prefix.asset == asset),
        )
        .map(|(id, _)| id)
        .collect()
}

fn bools(records: &[replication::Record], ghost: u16) -> Vec<(usize, bool)> {
    records
        .iter()
        .filter(|r| r.id == ghost && r.initial.is_none())
        .flat_map(|r| match &r.update {
            RecordUpdate::Entity { fields, .. } => fields
                .iter()
                .enumerate()
                .filter_map(|(i, f)| match f {
                    Some(entity::Update::BoolProperty(Some(v))) => Some((i, *v)),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            _ => vec![],
        })
        .collect()
}

#[test]
fn join_creates_one_presence_logic_for_the_participant() {
    let mut h = harness();
    let asset = presence_content().asset();
    assert!(presence_ghosts(&h, asset).is_empty());
    let created = tick(&mut h, 0, vec![]);
    let ghosts = presence_ghosts(&h, asset);
    assert_eq!(ghosts.len(), 1, "one Rich Presence logic after the join");
    assert!(
        created
            .iter()
            .any(|r| r.id == ghosts[0] && r.initial.is_some())
    );
    assert_eq!(
        h.listener.presence.state.ghost(h.participant),
        Some(ghosts[0])
    );
    for now in [50, 100, 1_000] {
        tick(&mut h, now, vec![]);
    }
    assert_eq!(presence_ghosts(&h, asset), ghosts);
}

#[test]
fn a_sprint_start_sets_the_race_bool_once_and_the_leave_clears_it() {
    let mut h = harness();
    let asset = presence_content().asset();
    tick(&mut h, 0, vec![]);
    let ghost = presence_ghosts(&h, asset)[0];
    let crossing = h.start_crossing(2);
    assert!(bools(&tick(&mut h, 1_000, vec![crossing]), ghost).is_empty());
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    // PageDown: the game mode is created in this tick and holds the participant.
    assert!(bools(&tick(&mut h, 2_000, vec![logic(START, area[1])]), ghost).is_empty());
    assert_eq!(h.race().phase, Phase::Intro);
    assert!(bools(&tick(&mut h, 2_050, vec![]), ghost).is_empty());
    // One host frame after the game mode (official E1026: +92 ms).
    assert_eq!(
        bools(&tick(&mut h, 2_100, vec![]), ghost),
        [(RACE_FIELD, true)]
    );
    let mut later = Vec::new();
    for now in [2_200, 2_300, 3_000] {
        later.extend(bools(&tick(&mut h, now, vec![]), ghost));
    }
    assert!(later.is_empty(), "exactly once: {later:?}");
    // Leave: the exit clears the in-event flags (the host release).
    let target = h.race().logics[&Logic::Leave];
    let mut sent = bools(&tick(&mut h, 5_000, vec![logic(LEAVE, target)]), ghost);
    for now in [5_100, 5_200, 5_300] {
        sent.extend(bools(&tick(&mut h, now, vec![]), ghost));
    }
    assert_eq!(sent, [(RACE_FIELD, false)]);
    assert!(!h.race().flags);
    let ack = h.leave();
    let mut sent = bools(&tick(&mut h, 5_400, vec![ack]), ghost);
    for now in [5_500, 6_000, 20_000] {
        sent.extend(bools(&tick(&mut h, now, vec![]), ghost));
    }
    assert!(sent.is_empty(), "{sent:?}");
    // The game mode went; the presence logic stays the participant's one.
    assert_eq!(presence_ghosts(&h, asset), [ghost]);
    assert_eq!(
        h.listener.presence.state.value(
            h.listener.presence.content.as_ref().unwrap(),
            h.participant,
            DRIFT_FIELD
        ),
        Some(false),
        "a sprint never holds the drift group"
    );
}

#[test]
fn a_repeated_start_keeps_one_logic_and_sets_the_bool_again() {
    let mut h = harness();
    let asset = presence_content().asset();
    tick(&mut h, 0, vec![]);
    let ghost = presence_ghosts(&h, asset)[0];
    let mut now = 1_000;
    for attempt in 0..2 {
        let crossing = h.start_crossing(2);
        tick(&mut h, now, vec![crossing]);
        let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
            .area
            .clone();
        assert_eq!(area.len(), 3, "attempt {attempt}: start area");
        tick(&mut h, now + 1_000, vec![logic(START, area[1])]);
        assert_eq!(
            bools(&tick(&mut h, now + 1_100, vec![]), ghost),
            [(RACE_FIELD, true)],
            "attempt {attempt}"
        );
        let target = h.race().logics[&Logic::Leave];
        tick(&mut h, now + 2_000, vec![logic(LEAVE, target)]);
        let mut sent = Vec::new();
        for step in 1..=3 {
            sent.extend(bools(
                &tick(&mut h, now + 2_000 + step * 100, vec![]),
                ghost,
            ));
        }
        assert_eq!(sent, [(RACE_FIELD, false)], "attempt {attempt}");
        let ack = h.leave();
        tick(&mut h, now + 2_400, vec![ack]);
        // Back to free roam: the cooldown and the start volume's exit.
        now += 2_500;
        for _ in 0..120 {
            tick(&mut h, now, vec![]);
            now += 100;
        }
        let crossing = h.start_crossing(2);
        tick(&mut h, now, vec![crossing]);
        now += 1_000;
        assert_eq!(presence_ghosts(&h, asset), [ghost], "attempt {attempt}");
    }
}

/// F1 (findings lane, 2026-11-03): official E1026 sends the race bool in the
/// frame that creates the event's starting logics (100,088 ms: ghost 369's
/// update with eventstartinglogic and its telemetry), one ghost frame after
/// the game mode. The event step's follow-up and the bool fall due in the
/// same tick (one host frame later); the bool joins that step's last section
/// instead of queueing a section of its own behind it (story-base-r3: 50 ms
/// later on the wire).
#[test]
fn the_race_bool_leaves_with_the_event_step_of_its_tick() {
    let mut h = harness();
    let asset = presence_content().asset();
    tick(&mut h, 0, vec![]);
    let ghost = presence_ghosts(&h, asset)[0];
    let crossing = h.start_crossing(2);
    tick(&mut h, 1_000, vec![crossing]);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    assert!(bools(&tick(&mut h, 2_000, vec![logic(START, area[1])]), ghost).is_empty());
    assert!(bools(&tick(&mut h, 2_050, vec![]), ghost).is_empty());
    h.listener.advance_events(2_100).unwrap();
    let sections = h.listener.outbound.sections.len();
    assert!(sections > 0, "the event step's follow-up at +100 ms");
    let followed: Vec<u16> = h
        .listener
        .outbound
        .sections
        .back()
        .unwrap()
        .records
        .iter()
        .map(|r| r.id)
        .collect();
    h.listener.advance_presence(2_100).unwrap();
    assert_eq!(
        h.listener.outbound.sections.len(),
        sections,
        "no section of its own"
    );
    let last = h.listener.outbound.sections.back().unwrap();
    assert_eq!(bools(&last.records, ghost), [(RACE_FIELD, true)]);
    assert_eq!(
        &last.records.iter().map(|r| r.id).collect::<Vec<_>>()[..followed.len()],
        &followed[..],
        "behind the step's records, in order"
    );
    for section in &h.listener.outbound.sections {
        assert!(
            nfs_world::session::queued_replication_bits(section, &[]).unwrap()
                <= nfs_world::session::MAX_REPLICATION_FRAME_BITS
        );
    }
    // With nothing queued in its tick (the release after a leave) the bool
    // still goes, in a section of its own.
    h.listener.outbound.sections.clear();
    let target = h.race().logics[&Logic::Leave];
    let mut inputs = vec![logic(LEAVE, target)];
    let mut sent = Vec::new();
    for now in [5_000, 5_100, 5_200, 5_300] {
        // The event step's own output leaves first (drained here).
        h.run(now, std::mem::take(&mut inputs));
        h.listener.advance_presence(now).unwrap();
        for section in h.listener.outbound.sections.drain(..) {
            let values = bools(&section.records, ghost);
            if !values.is_empty() {
                assert_eq!(section.records.len(), 1, "a section of its own");
            }
            sent.extend(values);
        }
    }
    assert_eq!(sent, [(RACE_FIELD, false)]);
}

/// The bool joins the event step's section only while nothing produced after
/// that section waits: the merged section keeps the step's production stamp,
/// so joining across a later entry would send the bool ahead of the entry.
#[test]
fn the_race_bool_does_not_join_a_section_across_a_later_entry() {
    let mut h = harness();
    let asset = presence_content().asset();
    tick(&mut h, 0, vec![]);
    let ghost = presence_ghosts(&h, asset)[0];
    let crossing = h.start_crossing(2);
    tick(&mut h, 1_000, vec![crossing]);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    tick(&mut h, 2_000, vec![logic(START, area[1])]);
    tick(&mut h, 2_050, vec![]);
    h.listener.advance_events(2_100).unwrap();
    let step = h.listener.outbound.sections.clone();
    assert!(!step.is_empty(), "the event step's follow-up at +100 ms");
    // A flush pass that could not take them, an unrelated entry, another
    // pass; then presence falls due.
    h.listener.outbound.seal();
    h.listener
        .queue_entries([(packed(Vec::new(), Vec::new()), Vec::new())]);
    h.listener.outbound.seal();
    h.listener.advance_presence(2_100).unwrap();
    assert_eq!(
        h.listener
            .outbound
            .sections
            .iter()
            .take(step.len())
            .collect::<Vec<_>>(),
        step.iter().collect::<Vec<_>>(),
        "the step's sections are unchanged"
    );
    use crate::net::players::outbound::LaneHead;
    let mut lane = Vec::new();
    while let Some(head) = h.listener.outbound.lane_head() {
        lane.push(match head {
            LaneHead::Entry(_) => "entry",
            LaneHead::Section(section) if bools(&section.records, ghost).is_empty() => "step",
            LaneHead::Section(section) => {
                assert_eq!(bools(&section.records, ghost), [(RACE_FIELD, true)]);
                "bool"
            }
        });
        h.listener.outbound.pop_lane();
    }
    let mut expected = vec!["step"; step.len()];
    expected.extend(["entry", "bool"]);
    assert_eq!(lane, expected);
}

#[test]
fn a_presence_record_joins_only_an_ordinary_section_with_room() {
    use crate::net::players::presence::join_section;
    let mut h = harness();
    let asset = presence_content().asset();
    let created = tick(&mut h, 0, vec![]);
    let ghost = presence_ghosts(&h, asset)[0];
    let logic_record = created.iter().find(|r| r.id == ghost).unwrap().clone();
    let other = created.iter().find(|r| r.id != ghost).cloned();
    let ordinary = |records: Vec<replication::Record>, deleted: Vec<u16>| Section {
        float_bits: Some(0),
        flag: true,
        deleted,
        setup: (!records.is_empty()).then_some(Setup::Packed {
            tag: None,
            width: None,
            axes: [None; 3],
        }),
        records,
    };
    // Deletions only: the records join behind them.
    let merged = join_section(
        &ordinary(vec![], vec![999]),
        std::slice::from_ref(&logic_record),
    )
    .unwrap();
    assert_eq!(merged.deleted, [999]);
    assert_eq!(merged.records, std::slice::from_ref(&logic_record));
    // Never next to a deletion or another record of the same object.
    assert!(
        join_section(
            &ordinary(vec![], vec![ghost]),
            std::slice::from_ref(&logic_record)
        )
        .is_none()
    );
    assert!(
        join_section(
            &ordinary(vec![logic_record.clone()], vec![]),
            std::slice::from_ref(&logic_record)
        )
        .is_none()
    );
    // Not into a raw-escape (registration) section, and nothing to add.
    let mut raw = ordinary(vec![logic_record.clone()], vec![]);
    raw.setup = Some(Setup::RawEscape([0; 3]));
    assert!(join_section(&raw, std::slice::from_ref(&logic_record)).is_none());
    assert!(join_section(&ordinary(vec![], vec![999]), &[]).is_none());
    // Not past one stamped frame.
    if let Some(other) = other {
        let mut full = ordinary(vec![], vec![]);
        loop {
            full.deleted.push(1_000 + full.deleted.len() as u16);
            let fits = nfs_world::session::queued_replication_bits(&full, &[])
                .is_ok_and(|bits| bits <= nfs_world::session::MAX_REPLICATION_FRAME_BITS);
            if !fits {
                full.deleted.pop();
                break;
            }
        }
        assert!(!full.deleted.is_empty());
        assert!(join_section(&full, &[other]).is_none());
    }
}

/// F1 (findings lane, 2026-11-03): official E1026 creates participant 362
/// and its presence logic 369 in one frame (31,935 ms); story-base-r3 sent
/// the logic 100 ms after the participant (the next world tick, then the
/// next pass). The join now creates it in the participant's own section.
#[test]
fn the_join_creates_the_presence_logic_in_the_participants_section() {
    let world = crate::net::players::deployment_tests::content();
    let gameplay = world.roles.as_ref().unwrap().gameplay;
    let mut layout_content = presence_content().as_ref().clone();
    // The same synthetic layout, in the constructed world's gameplay scene.
    let mut fields = vec![LayoutField {
        kind: entity::Kind::Root,
        channel: None,
    }];
    fields.extend((0..2).map(|_| LayoutField {
        kind: entity::Kind::BoolProperty,
        channel: None,
    }));
    let layout = Layout {
        asset: layout_content.asset(),
        catalog: vec![(10, 6)],
        scene_content_key: gameplay,
        owner: Owner::Scene,
        bus_count: 1,
        fields,
    };
    layout_content = presence::Content::new(layout, layout_content.fields().to_vec()).unwrap();
    let asset = layout_content.asset();
    let mut listener = PlayerListener::new(101);
    listener.initialize_world(&world).unwrap();
    listener.presence.content = Some(Arc::new(layout_content));
    listener.outbound.sections.clear();
    let wire = frame::Builder::new()
        .messages(
            None,
            vec![frame::Group {
                channel: 0,
                sequence: Some(0),
                messages: vec![frame::Message::CreatePlayer {
                    name: b"Driver".to_vec(),
                    flag: false,
                    slot: 0,
                }],
            }],
        )
        .build()
        .unwrap();
    let deliver = |listener: &mut PlayerListener| {
        listener.frame(Queued {
            advertised: None,
            frame: 0,
            data: wire.span(),
        })
    };
    assert!(deliver(&mut listener));
    let first = listener.outbound.sections.front().unwrap();
    let participant = first
        .records
        .iter()
        .find(|r| matches!(r.initial, Some(Initial::Participant(_))))
        .expect("the participant in the join section")
        .id;
    let logic: Vec<u16> = first
        .records
        .iter()
        .filter(
            |r| matches!(&r.initial, Some(Initial::Entity { prefix, .. }) if prefix.asset == asset),
        )
        .map(|r| r.id)
        .collect();
    assert_eq!(logic.len(), 1, "one logic, in the participant's section");
    assert_eq!(listener.presence.state.ghost(participant), Some(logic[0]));
    for section in &listener.outbound.sections {
        assert!(
            nfs_world::session::queued_replication_bits(section, &[]).unwrap()
                <= nfs_world::session::MAX_REPLICATION_FRAME_BITS
        );
    }
    // The world tick and a repeated join create no second logic.
    listener.outbound.sections.clear();
    listener.advance_presence(50).unwrap();
    assert!(deliver(&mut listener));
    let again: Vec<_> = listener
        .outbound
        .sections
        .iter()
        .flat_map(|s| &s.records)
        .filter(|r| r.initial.is_some())
        .map(|r| r.id)
        .collect();
    assert!(again.is_empty(), "{again:?}");
    assert_eq!(listener.presence.state.ghost(participant), Some(logic[0]));
}

/// Requalification K, R6/S5 (observed, official E1026: the host frame at
/// 99,996 ms creates `racegamemode` and deletes twelve objects, among them
/// `donutsoundlogic` 609; the next host frame with a replication section, at
/// 100,088 ms, creates `eventstartinglogic` and carries the race bool. Ours,
/// matrix amy-base: mode at 525,500 ms, the driving-style and donut sound
/// deletions alone at 525,550 and 525,600 ms, the starting logics and the
/// bool only at 525,650 ms). Every queued section or entry is one host
/// frame: the start's own frame retires the free-roam donut sound, and the
/// frame directly behind it creates the starting logics with the bool.
#[test]
fn the_race_bool_leaves_in_the_frame_directly_after_the_mode_frame() {
    use super::restart::{Sent, flush};
    let mut h = harness();
    let asset = presence_content().asset();
    tick(&mut h, 0, vec![]);
    let ghost = presence_ghosts(&h, asset)[0];
    let p = h.participant;
    let crossing = h.start_crossing(2);
    tick(&mut h, 1_000, vec![crossing]);
    // A scene-owned participant logic stands in for the donut sound.
    let creation = h
        .content
        .scene_logic_creation(names::IN_GAME_MODE, h.world(), p)
        .unwrap();
    let sound = h
        .listener
        .players
        .spawn_entities(vec![creation], h.content.creation_content())
        .unwrap()
        .remove(0)
        .id;
    h.listener.set_collectible_sound(p, sound);
    let area = h.listener.event_state.entries[&p].areas[&h.content.record_id()]
        .area
        .clone();
    // The world loop: the event step, presence, then the flush, per tick.
    let mut lane = Vec::new();
    for (now, inputs) in [
        (2_000, vec![logic(START, area[1])]),
        (2_050, vec![]),
        (2_100, vec![]),
    ] {
        h.listener.event_state.inputs.extend(inputs);
        h.listener.advance_events(now).unwrap();
        h.listener.advance_presence(now).unwrap();
        for sent in flush(&mut h) {
            match sent {
                Sent::Section(section) => lane.push(Some(section)),
                Sent::Entry(_) => lane.push(None),
                Sent::Rpc(_) => {}
            }
        }
    }
    let gm = h.race().game_mode;
    let mode = lane
        .iter()
        .position(|frame| {
            frame
                .as_ref()
                .is_some_and(|s| s.records.iter().any(|r| r.id == gm && r.initial.is_some()))
        })
        .expect("the game mode's frame");
    let frame = lane[mode].as_ref().unwrap();
    assert!(frame.deleted.contains(&sound), "{:?}", frame.deleted);
    for logic in &area {
        assert!(frame.deleted.contains(logic), "start-area logic {logic}");
    }
    assert_eq!(h.listener.collectible_sound(p), None);
    assert!(h.world().get(sound).is_none());
    assert_eq!(
        lane.iter()
            .flatten()
            .filter(|s| s.deleted.contains(&sound))
            .count(),
        1
    );
    let next = lane
        .get(mode + 1)
        .and_then(Option::as_ref)
        .expect("a section directly after the mode frame");
    assert_eq!(bools(&next.records, ghost), [(RACE_FIELD, true)]);
    let starting = h.race().scene.clone();
    assert!(!starting.is_empty());
    for id in &starting {
        assert!(
            next.records
                .iter()
                .any(|r| r.id == *id && r.initial.is_some()),
            "starting logic {id} is created with the bool"
        );
    }
    assert_eq!(lane.len(), mode + 2, "no further frame in these ticks");
}
