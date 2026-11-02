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
    h.content = Arc::new(event_logic::Content::new(event, h.content.category().into()).unwrap());
    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
    h.listener.presence.content = Some(presence_content());
    h
}

/// One world tick: the event step, then presence. Returns presence's records.
fn tick(h: &mut Harness, now: u64, inputs: Vec<Input>) -> Vec<replication::Record> {
    h.run(now, inputs);
    h.listener.advance_presence(now).unwrap();
    h.listener
        .pending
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
