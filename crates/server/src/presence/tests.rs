// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The presence logic on a synthetic layout (Root, a scene channel and three
//! bools); categories and assets are local test values, not game content.
use super::*;
use nfs_content::participant_logic::{Channel, Field as LayoutField};
use nfs_protocol::world::rpc::Serial;
use nfs_world::replication::{
    Initial,
    entity::{self, Kind as EntityKind},
    players::Request,
    sublevel::{self, Kind as SceneKind, Profile},
};

const SCENE_KEY: u32 = 909;
const HOST: u8 = 4;
const PERSONA: u64 = 0x1_0000_0002;
const RACE: u32 = 11;
const DRIFT: u32 = 22;
const OTHER: u32 = 33;

fn layout() -> Layout {
    let mut fields = vec![
        LayoutField {
            kind: EntityKind::Root,
            channel: None,
        },
        LayoutField {
            kind: EntityKind::RpcReference,
            channel: Some(Channel::Scene {
                content_key: SCENE_KEY,
                serializer: 3,
            }),
        },
    ];
    fields.extend((0..3).map(|_| LayoutField {
        kind: EntityKind::BoolProperty,
        channel: None,
    }));
    Layout {
        asset: Asset {
            bundle: 32,
            type_id: 10,
            local_index: 7,
        },
        catalog: vec![(10, 8)],
        scene_content_key: SCENE_KEY,
        owner: Owner::Scene,
        bus_count: 1,
        fields,
    }
}

/// Serializer 2: race, 3: drift, 4: another group.
fn content() -> Content {
    let fields = [(2, RACE), (3, DRIFT), (4, OTHER)]
        .into_iter()
        .map(|(serializer, category)| Field {
            serializer,
            categories: [category].into(),
        })
        .collect();
    Content::new(layout(), fields).unwrap()
}

fn join(players: &mut Players, persona: u64, slot: u8) -> u16 {
    let player = players
        .create(
            HOST,
            persona,
            Request {
                name: b"Presence".to_vec(),
                flag: false,
                slot,
            },
        )
        .unwrap()
        .unwrap()
        .id;
    players.join(HOST, persona, player).unwrap().unwrap().id
}

fn scene(players: &mut Players) {
    let mut startup = vec![SceneKind::RpcReferences; 12];
    startup[0] = SceneKind::Noop;
    let scenes =
        sublevel::Content::new(vec![(SCENE_KEY, Profile::new(false, &startup).unwrap())]).unwrap();
    players
        .create_scenes(
            &[77],
            vec![
                sublevel::ordinary::creation(
                    77,
                    SCENE_KEY,
                    None,
                    Serial::new(0).unwrap(),
                    &sublevel::ordinary::unpopulated(scenes.profile(SCENE_KEY).unwrap()).unwrap(),
                    &scenes,
                )
                .unwrap(),
            ],
            &scenes,
        )
        .unwrap();
}

fn world() -> (Players, u16) {
    let mut players = Players::default();
    let participant = join(&mut players, PERSONA, 0);
    scene(&mut players);
    (players, participant)
}

/// The bools a record sets, as (serializer, value).
fn bools(record: &Record) -> Vec<(usize, bool)> {
    let RecordUpdate::Entity { fields, .. } = &record.update else {
        panic!("an entity update");
    };
    fields
        .iter()
        .enumerate()
        .filter_map(|(i, f)| match f {
            Some(Update::BoolProperty(Some(v))) => Some((i, *v)),
            _ => None,
        })
        .collect()
}

/// Held by a mode with exactly `held` categories.
fn holding(held: &[u32]) -> impl FnMut(u16, &BTreeSet<u32>) -> Option<bool> + '_ {
    move |_, categories| Some(held.iter().any(|c| categories.contains(c)))
}

#[test]
fn join_creates_one_logic_with_every_bool_unset() {
    let content = content();
    let (mut players, participant) = world();
    let mut state = State::default();
    let records = state
        .advance(&content, &mut players, &[participant], 0, holding(&[]))
        .unwrap();
    assert_eq!(records.len(), 1);
    let ghost = records[0].id;
    assert_eq!(state.ghost(participant), Some(ghost));
    let Some(Initial::Entity { prefix, fields }) = players.objects().get(ghost).map(|o| &o.initial)
    else {
        panic!("presence logic is an entity");
    };
    assert_eq!(prefix.asset, content.asset());
    assert_eq!(fields.len(), 5);
    assert!(matches!(fields[0], entity::Initial::Root { .. }));
    assert!(
        fields[2..]
            .iter()
            .all(|f| *f == entity::Initial::BoolProperty(None)),
        "{fields:?}"
    );
    // Later advances neither recreate nor update it.
    for now in [50, 100, 5_000] {
        assert!(
            state
                .advance(&content, &mut players, &[participant], now, holding(&[]))
                .unwrap()
                .is_empty()
        );
    }
    assert_eq!(state.ghost(participant), Some(ghost));
}

#[test]
fn the_logic_waits_for_its_scene() {
    let content = content();
    let mut players = Players::default();
    let participant = join(&mut players, PERSONA, 0);
    let mut state = State::default();
    assert!(
        state
            .advance(&content, &mut players, &[participant], 0, holding(&[]))
            .unwrap()
            .is_empty()
    );
    assert_eq!(state.ghost(participant), None);
    scene(&mut players);
    assert_eq!(
        state
            .advance(&content, &mut players, &[participant], 50, holding(&[]))
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn a_held_race_sets_its_bool_once_one_frame_later_and_the_release_clears_it() {
    let content = content();
    let (mut players, participant) = world();
    let mut state = State::default();
    state
        .advance(&content, &mut players, &[participant], 0, holding(&[]))
        .unwrap();
    // The sprint's game mode holds the participant from 10,000 ms.
    let mut run = |state: &mut State, now, held: &[u32]| {
        state
            .advance(&content, &mut players, &[participant], now, holding(held))
            .unwrap()
    };
    assert!(run(&mut state, 10_000, &[RACE]).is_empty());
    assert!(run(&mut state, 10_050, &[RACE]).is_empty());
    let set = run(&mut state, 10_100, &[RACE]);
    assert_eq!(set.len(), 1);
    assert_eq!(bools(&set[0]), [(2, true)]);
    assert_eq!(state.value(&content, participant, 2), Some(true));
    for now in [10_150, 20_000, 60_000] {
        assert!(run(&mut state, now, &[RACE]).is_empty(), "exactly once");
    }
    // Leave: the host releases the mode.
    assert!(run(&mut state, 70_000, &[]).is_empty());
    let clear = run(&mut state, 70_100, &[]);
    assert_eq!(clear.len(), 1);
    assert_eq!(bools(&clear[0]), [(2, false)]);
    assert!(run(&mut state, 70_200, &[]).is_empty());
}

#[test]
fn drift_categories_drive_the_drift_bool_only() {
    let content = content();
    let (mut players, participant) = world();
    let mut state = State::default();
    let mut run = |state: &mut State, now, held: &[u32]| {
        state
            .advance(&content, &mut players, &[participant], now, holding(held))
            .unwrap()
    };
    run(&mut state, 0, &[]);
    run(&mut state, 1_000, &[DRIFT]);
    let set = run(&mut state, 1_100, &[DRIFT]);
    assert_eq!(bools(&set[0]), [(3, true)]);
    run(&mut state, 2_000, &[]);
    let clear = run(&mut state, 2_100, &[]);
    assert_eq!(bools(&clear[0]), [(3, false)]);
}

#[test]
fn a_change_reverted_within_the_frame_sends_nothing_and_unknown_keeps_the_value() {
    let content = content();
    let (mut players, participant) = world();
    let mut state = State::default();
    state
        .advance(&content, &mut players, &[participant], 0, holding(&[]))
        .unwrap();
    let mut run = |state: &mut State, now, held: &[u32]| {
        state
            .advance(&content, &mut players, &[participant], now, holding(held))
            .unwrap()
    };
    run(&mut state, 1_000, &[RACE]);
    assert!(run(&mut state, 1_050, &[]).is_empty());
    assert!(run(&mut state, 1_200, &[]).is_empty());
    // A restart re-holds the mode: the new hold has its own frame lead.
    run(&mut state, 2_000, &[RACE]);
    assert_eq!(bools(&run(&mut state, 2_100, &[RACE])[0]), [(2, true)]);
    // Unknown content (None) neither sets nor clears.
    let unknown = state
        .advance(&content, &mut players, &[participant], 3_000, |_, _| None)
        .unwrap();
    assert!(unknown.is_empty());
    let unknown = state
        .advance(&content, &mut players, &[participant], 3_200, |_, _| None)
        .unwrap();
    assert!(unknown.is_empty());
    assert_eq!(state.value(&content, participant, 2), Some(true));
}

#[test]
fn restart_and_repeat_keep_the_one_logic() {
    let content = content();
    let (mut players, participant) = world();
    let mut state = State::default();
    let ghost = state
        .advance(&content, &mut players, &[participant], 0, holding(&[]))
        .unwrap()[0]
        .id;
    let mut now = 1_000;
    // Three holds (start, restart, repeat) with releases between them.
    for _ in 0..3 {
        for (held, steps) in [(&[RACE][..], 3), (&[][..], 3)] {
            for _ in 0..steps {
                for record in state
                    .advance(&content, &mut players, &[participant], now, holding(held))
                    .unwrap()
                {
                    assert_eq!(record.id, ghost, "only updates of the one logic");
                    assert!(record.initial.is_none(), "never a second creation");
                }
                now += 50;
            }
        }
    }
    assert_eq!(state.ghost(participant), Some(ghost));
    let presence = players
        .objects()
        .iter()
        .filter(|(_, o)| {
            matches!(&o.initial, Initial::Entity { prefix, .. } if prefix.asset == content.asset())
        })
        .count();
    assert_eq!(presence, 1);
}

#[test]
fn two_players_are_isolated() {
    let content = content();
    let (mut players, first) = world();
    let second = join(&mut players, PERSONA + 1, 1);
    let mut state = State::default();
    let created = state
        .advance(&content, &mut players, &[first, second], 0, holding(&[]))
        .unwrap();
    assert_eq!(created.len(), 2);
    let (a, b) = (state.ghost(first).unwrap(), state.ghost(second).unwrap());
    assert_ne!(a, b);
    // Only the first player races; the second drifts later.
    let held = |p: u16, c: &BTreeSet<u32>| Some(p == first && c.contains(&RACE));
    state
        .advance(&content, &mut players, &[first, second], 1_000, held)
        .unwrap();
    let out = state
        .advance(&content, &mut players, &[first, second], 1_100, held)
        .unwrap();
    assert_eq!(out.len(), 1);
    assert_eq!((out[0].id, bools(&out[0])), (a, vec![(2, true)]));
    assert_eq!(state.value(&content, second, 2), Some(false));
    let held = |p: u16, c: &BTreeSet<u32>| {
        Some((p == first && c.contains(&RACE)) || (p == second && c.contains(&DRIFT)))
    };
    state
        .advance(&content, &mut players, &[first, second], 2_000, held)
        .unwrap();
    let out = state
        .advance(&content, &mut players, &[first, second], 2_100, held)
        .unwrap();
    assert_eq!(out.len(), 1);
    assert_eq!((out[0].id, bools(&out[0])), (b, vec![(3, true)]));
    // A participant that leaves is forgotten; the other keeps its logic.
    state
        .advance(&content, &mut players, &[first], 3_000, holding(&[]))
        .unwrap();
    assert_eq!(state.ghost(second), None);
    assert_eq!(state.ghost(first), Some(a));
}

#[test]
fn a_disabled_session_reports_nothing() {
    let content = content();
    let (mut players, participant) = world();
    let mut state = State::default();
    state.disable();
    assert!(
        state
            .advance(&content, &mut players, &[participant], 0, holding(&[RACE]))
            .unwrap()
            .is_empty()
    );
    assert!(state.failed());
}

#[test]
fn content_must_report_every_bool_once() {
    let one = |serializer| Field {
        serializer,
        categories: [RACE].into(),
    };
    assert!(
        Content::new(layout(), vec![one(2), one(3)]).is_err(),
        "missing bool"
    );
    assert!(Content::new(layout(), vec![one(2), one(3), one(4), one(4)]).is_err());
    assert!(
        Content::new(layout(), vec![one(1), one(3), one(4)]).is_err(),
        "a channel"
    );
    assert!(Content::new(layout(), vec![]).is_err());
    let mut empty = vec![one(2), one(3), one(4)];
    empty[1].categories.clear();
    assert!(Content::new(layout(), empty).is_err(), "no category");
    assert!(Content::new(layout(), vec![one(2), one(3), one(4)]).is_ok());
}

#[test]
fn create_at_the_join_once_and_advance_keeps_that_logic() {
    let content = content();
    let mut players = Players::default();
    let participant = join(&mut players, PERSONA, 0);
    let mut state = State::default();
    // Before its scene exists the join cannot create it; the tick does later.
    assert_eq!(state.create(&content, &mut players, participant), Ok(None));
    assert_eq!(state.ghost(participant), None);
    scene(&mut players);
    let record = state
        .create(&content, &mut players, participant)
        .unwrap()
        .expect("created with the join");
    assert!(record.initial.is_some());
    assert_eq!(state.ghost(participant), Some(record.id));
    // A repeated join and the next tick create nothing more.
    assert_eq!(state.create(&content, &mut players, participant), Ok(None));
    let records = state
        .advance(&content, &mut players, &[participant], 0, holding(&[]))
        .unwrap();
    assert!(records.is_empty(), "{records:?}");
    assert_eq!(state.ghost(participant), Some(record.id));
    // Disabled reporting creates nothing for a later participant.
    let other = join(&mut players, PERSONA + 1, 1);
    state.disable();
    assert_eq!(state.create(&content, &mut players, other), Ok(None));
}
