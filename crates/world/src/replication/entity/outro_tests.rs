// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Event outro player provider: client reader `0x1443e0340` and the owned
//! state rule that the empty form changes nothing (E1288). Constructed values.
use super::*;
use crate::replication::{
    self, Record,
    section::{Bindings, Section, Setup},
    state::World,
};
use creation::{Asset, Catalog, Content, Creation, Prefix};
use std::sync::Arc;

fn rpc(selector: u16) -> Rpc {
    Rpc {
        selector,
        serial: Serial::new(1).unwrap(),
    }
}

fn profile() -> Profile {
    Profile::new(&[Kind::GameModeRoot, Kind::RpcEventOutroPlayers]).unwrap()
}

fn sample() -> OutroPlayers {
    OutroPlayers {
        a: 3,
        b: 1,
        ranked_humans: vec![(17, 1)],
        ranked_ai: vec![(201, 2), (202, -5)],
        unranked_humans: vec![33],
        unranked_ai: vec![44, 45],
    }
}

/// An update record body: the root unchanged, the outro field as given.
fn update(value: Option<Option<OutroPlayers>>) -> Body {
    Body {
        initial: None,
        updates: vec![None, Some(Update::EventOutroPlayers(value))],
    }
}

fn bits(wire: &BitWriter) -> Vec<u32> {
    (0..wire.len())
        .map(|i| wire.span().read_u32(i, 1).unwrap())
        .collect()
}

/// Gate, flag, a and b, then the four lists in reader order; the reference
/// precedes the signed value in the ranked lists.
#[test]
fn outro_players_round_trip_with_all_four_lists() {
    let body = update(Some(Some(sample())));
    let wire = body.encode(&profile()).unwrap();
    // Two presence bits, then 2 + 16 + (8+45) + (8+90) + (8+13) + (8+26) = 224.
    assert_eq!(wire.len(), 2 + 224);
    let mut expected = BitWriter::new();
    expected.put(0, 1).put(1, 1).put(1, 1).put(1, 1);
    expected.put(3, 8).put(1, 8);
    expected.put(1, 8).put(17, 13).put(1, 32);
    expected
        .put(2, 8)
        .put(201, 13)
        .put(2, 32)
        .put(202, 13)
        .put(u64::from(-5i32 as u32), 32);
    expected.put(1, 8).put(33, 13);
    expected.put(2, 8).put(44, 13).put(45, 13);
    assert_eq!(wire, expected);
    let decoded = Body::decode(wire.span(), &profile(), false).unwrap();
    assert_eq!(decoded.body, body);
    assert_eq!(decoded.bits, wire.len());
    // The set layout the field was decoded with before reads a different length.
    let set = Profile::new(&[Kind::GameModeRoot, Kind::RpcSet64]).unwrap();
    assert!(!Body::decode(wire.span(), &set, false).is_ok_and(|d| d.bits == wire.len()));
}

/// The regression for the multi-human results frame: a full outro update must
/// end exactly where the next record of the same section starts.
#[test]
fn outro_players_update_is_followed_by_a_second_record() {
    let asset = |local_index| Asset {
        bundle: 9,
        type_id: 4,
        local_index,
    };
    let content = |outro: Kind| {
        Content::new(
            vec![Catalog::new(9, &[(4, 2)]).unwrap()],
            vec![
                (
                    asset(0),
                    Profile::new(&[Kind::GameModeRoot, outro]).unwrap(),
                ),
                (
                    asset(1),
                    Profile::new(&[Kind::Root, Kind::BoolProperty]).unwrap(),
                ),
            ],
        )
        .unwrap()
    };
    let current = content(Kind::RpcEventOutroPlayers);
    let record = |id, local_index, fields| Record {
        id,
        initial: None,
        update: replication::Update::Entity {
            binding: Arc::new(current.binding(asset(local_index)).unwrap()),
            fields,
        },
    };
    let section = Section {
        float_bits: None,
        flag: false,
        deleted: vec![],
        setup: Some(Setup::Packed {
            tag: None,
            width: None,
            axes: [None; 3],
        }),
        records: vec![
            record(
                300,
                0,
                vec![None, Some(Update::EventOutroPlayers(Some(Some(sample()))))],
            ),
            record(301, 1, vec![None, Some(Update::BoolProperty(Some(true)))]),
        ],
    };
    let wire = section.encode().unwrap();
    let bind = |content: Content| {
        let mut bindings = Bindings::default().with_entities(content);
        bindings.bind_entity(300, asset(0)).unwrap();
        bindings.bind_entity(301, asset(1)).unwrap();
        bindings
    };
    let decoded = bind(current.clone()).decode(wire.span()).unwrap();
    assert_eq!(decoded.section, section);
    let [first, second] = decoded.boundaries.as_slice() else {
        panic!("two records")
    };
    // 13-bit id and create bit, two presence bits, then the 224-bit form.
    assert_eq!(first.end - first.start, 14 + 2 + 224);
    assert_eq!(second.start, first.end);
    assert_eq!(second.end - second.start, 14 + 2 + 2);
    assert_eq!(decoded.bits, second.end);
    // Read with the set layout, the same section does not survive.
    assert!(
        !bind(content(Kind::RpcSet64))
            .decode(wire.span())
            .is_ok_and(|d| d.section.records[1] == section.records[1])
    );
}

#[test]
fn empty_form_is_two_bits_and_gate_zero_is_one_bit() {
    for (value, expected) in [(Some(None), vec![0, 1, 1, 0]), (None, vec![0, 1, 0])] {
        let body = update(value);
        let wire = body.encode(&profile()).unwrap();
        assert_eq!(bits(&wire), expected);
        let decoded = Body::decode(wire.span(), &profile(), false).unwrap();
        assert_eq!(decoded.body, body);
        assert_eq!(decoded.bits, wire.len());
    }
}

#[test]
fn i32_extremes_round_trip() {
    let values = [i32::MIN, -1, 0, 0x7fff_ffff];
    let value = OutroPlayers {
        ranked_humans: values.iter().map(|&v| (8191, v)).collect(),
        ranked_ai: values.iter().map(|&v| (1, v)).collect(),
        ..OutroPlayers::default()
    };
    let body = update(Some(Some(value)));
    let wire = body.encode(&profile()).unwrap();
    assert_eq!(wire.len(), 2 + 2 + 16 + 2 * (8 + 4 * 45) + 2 * 8);
    assert_eq!(
        Body::decode(wire.span(), &profile(), false).unwrap().body,
        body
    );
}

#[test]
fn counts_of_255_round_trip_and_256_is_rejected_on_encode() {
    for list in 0..4 {
        for (count, accepted) in [(MAX_OUTRO_LIST, true), (MAX_OUTRO_LIST + 1, false)] {
            let ids = (1..=count as u16).collect::<Vec<_>>();
            let mut value = OutroPlayers::default();
            match list {
                0 => value.ranked_humans = ids.iter().map(|&id| (id, -1)).collect(),
                1 => value.ranked_ai = ids.iter().map(|&id| (id, 7)).collect(),
                2 => value.unranked_humans = ids,
                _ => value.unranked_ai = ids,
            }
            let body = update(Some(Some(value)));
            if !accepted {
                assert_eq!(body.encode(&profile()), Err(Error::Bound), "list {list}");
                continue;
            }
            let wire = body.encode(&profile()).unwrap();
            let element = if list < 2 { 45 } else { 13 };
            assert_eq!(wire.len(), 2 + 2 + 16 + 4 * 8 + count * element);
            assert_eq!(
                Body::decode(wire.span(), &profile(), false).unwrap().body,
                body
            );
        }
    }
    // All four at their limit still fit one record.
    let ids = (1..=255).collect::<Vec<u16>>();
    let full = update(Some(Some(OutroPlayers {
        a: 255,
        b: 255,
        ranked_humans: ids.iter().map(|&id| (id, i32::MAX)).collect(),
        ranked_ai: ids.iter().map(|&id| (id, i32::MIN)).collect(),
        unranked_humans: ids.clone(),
        unranked_ai: ids,
    })));
    let wire = full.encode(&profile()).unwrap();
    assert_eq!(
        Body::decode(wire.span(), &profile(), false).unwrap().body,
        full
    );
}

/// The client stops its walk at the first null participant; the decoder stays
/// lossless so official streams decode as sent.
#[test]
fn null_reference_is_rejected_on_encode_but_decodes() {
    let mut wire = BitWriter::new();
    wire.put(0, 1)
        .put(1, 1)
        .put(1, 1)
        .put(1, 1)
        .put(2, 8)
        .put(0, 8);
    wire.put(1, 8).put(0, 13).put(1, 32);
    wire.put(0, 8).put(1, 8).put(9, 13).put(0, 8);
    let decoded = Body::decode(wire.span(), &profile(), false).unwrap();
    let expected = OutroPlayers {
        a: 2,
        b: 0,
        ranked_humans: vec![(0, 1)],
        ranked_ai: vec![],
        unranked_humans: vec![9],
        unranked_ai: vec![],
    };
    assert_eq!(decoded.body, update(Some(Some(expected.clone()))));
    assert_eq!(decoded.bits, wire.len());
    assert_eq!(decoded.body.encode(&profile()), Err(Error::Shape));
    for list in 0..4 {
        let mut value = sample();
        match list {
            0 => value.ranked_humans[0].0 = 0,
            1 => value.ranked_ai[1].0 = 0,
            2 => value.unranked_humans[0] = 0,
            _ => value.unranked_ai[1] = 0,
        }
        assert_eq!(
            update(Some(Some(value))).encode(&profile()),
            Err(Error::Shape),
            "list {list}"
        );
    }
    let mut wide = sample();
    wide.unranked_ai[0] = 8192;
    assert_eq!(
        update(Some(Some(wide))).encode(&profile()),
        Err(Error::Shape)
    );
}

/// Cutting the stream inside a, b, any count, reference or value fails without
/// a panic; arbitrary bit strings decode or fail within the 8-bit list bounds.
#[test]
fn truncated_inputs_fail_cleanly() {
    let wire = update(Some(Some(sample()))).encode(&profile()).unwrap();
    for end in 0..wire.len() {
        assert_eq!(
            Body::decode(wire.span().slice(0, end).unwrap(), &profile(), false),
            Err(Error::Truncated),
            "end {end}"
        );
    }
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..2000 {
        let len = (next() % 600) as usize;
        let mut input = BitWriter::new();
        // Mostly present gate and flag, so the list readers are exercised.
        input.put(0, 1).put(1, 1).put(1, 1).put(1, 1);
        for _ in 0..len {
            input.put(next() & 1, 1);
        }
        if let Ok(decoded) = Body::decode(input.span(), &profile(), false) {
            assert!(decoded.bits <= input.len());
            let Some(Update::EventOutroPlayers(Some(Some(value)))) = &decoded.body.updates[1]
            else {
                panic!("full form")
            };
            assert!(value.references().count() <= 4 * MAX_OUTRO_LIST);
        }
    }
}

fn fixture() -> (Creation, Content) {
    let asset = Asset {
        bundle: 5,
        type_id: 2,
        local_index: 0,
    };
    let content = Content::new(
        vec![Catalog::new(5, &[(2, 1)]).unwrap()],
        vec![(asset, profile())],
    )
    .unwrap();
    let creation = Creation {
        prefix: Prefix {
            parent: None,
            blueprint: 0,
            sub_id: 1,
            owner: None,
            asset,
        },
        body: Body {
            initial: Some(vec![
                Initial::GameModeRoot(Box::new(GameModeRoot {
                    value: 1,
                    rpc: rpc(0),
                    start: 2.5f64.to_bits(),
                    age: 0,
                    bindings: [(0, 0); 3],
                    participants: vec![],
                    others: vec![],
                    flag: false,
                })),
                Initial::RpcEventOutroPlayers(rpc(1)),
            ]),
            updates: vec![
                Some(Update::Noop),
                Some(Update::EventOutroPlayers(Some(None))),
            ],
        },
    };
    (creation, content)
}

fn outro(state: &state::State) -> Option<Update> {
    state.snapshot().body.updates[1].clone()
}

#[test]
fn snapshot_of_a_never_set_outro_field_is_the_empty_form() {
    let (creation, content) = fixture();
    let state = state::State::new(creation.clone(), &content, |_| true).unwrap();
    assert_eq!(outro(&state), Some(Update::EventOutroPlayers(Some(None))));
    assert_eq!(state.snapshot(), creation);
    let wire = state.snapshot().encode(&content).unwrap();
    assert_eq!(wire, creation.encode(&content).unwrap());
    // A creation without the field's update also snapshots as the empty form.
    let mut absent = creation;
    absent.body.updates[1] = Some(Update::EventOutroPlayers(None));
    let state = state::State::new(absent, &content, |_| true).unwrap();
    assert_eq!(outro(&state), Some(Update::EventOutroPlayers(Some(None))));
}

#[test]
fn a_later_empty_outro_update_keeps_the_previous_lists() {
    let (creation, content) = fixture();
    let mut state = state::State::new(creation, &content, |_| true).unwrap();
    state
        .apply(vec![
            None,
            Some(Update::EventOutroPlayers(Some(Some(sample())))),
        ])
        .unwrap();
    let full = state.clone();
    for later in [
        vec![None, Some(Update::EventOutroPlayers(Some(None)))],
        vec![None, Some(Update::EventOutroPlayers(None))],
        vec![Some(Update::Noop), None],
    ] {
        state.apply(later).unwrap();
        assert_eq!(state, full);
        assert_eq!(
            outro(&state),
            Some(Update::EventOutroPlayers(Some(Some(sample()))))
        );
    }
    // The owner publishes nothing for an empty form after a full one, and the
    // stored lists survive the rebuild from its current record.
    let (creation, content) = fixture();
    let mut world = World::default();
    let spawned = world.spawn_entity(creation.clone(), &content).unwrap();
    let other = world.spawn_entity(creation, &content).unwrap();
    let replication::Update::Entity { binding, .. } = spawned.update else {
        panic!("entity")
    };
    let change = |value| replication::Update::Entity {
        binding: binding.clone(),
        fields: vec![None, Some(Update::EventOutroPlayers(value))],
    };
    let sent = world
        .change(spawned.id, change(Some(Some(sample()))))
        .unwrap()
        .unwrap();
    assert_eq!(sent.update, change(Some(Some(sample()))));
    assert_eq!(world.change(spawned.id, change(Some(None))), Ok(None));
    assert_eq!(world.change(spawned.id, change(None)), Ok(None));
    let current = |world: &World, id| match &world.get(id).unwrap().current {
        replication::Update::Entity { fields, .. } => fields[1].clone(),
        _ => panic!("entity"),
    };
    assert_eq!(
        current(&world, spawned.id),
        Some(Update::EventOutroPlayers(Some(Some(sample()))))
    );
    // Another game mode of the same world is untouched.
    assert_eq!(
        current(&world, other.id),
        Some(Update::EventOutroPlayers(Some(None)))
    );
    // Recreation (a Restart builds a new game mode) starts from the empty form.
    world.remove(spawned.id).unwrap();
    let (creation, _) = fixture();
    let again = world.spawn_entity(creation, &content).unwrap();
    assert_eq!(
        current(&world, again.id),
        Some(Update::EventOutroPlayers(Some(None)))
    );
}

#[test]
fn a_new_full_outro_update_replaces_all_four_lists() {
    let (creation, content) = fixture();
    let mut state = state::State::new(creation, &content, |_| true).unwrap();
    state
        .apply(vec![
            None,
            Some(Update::EventOutroPlayers(Some(Some(sample())))),
        ])
        .unwrap();
    let second = OutroPlayers {
        a: 1,
        b: 0,
        ranked_humans: vec![],
        ranked_ai: vec![],
        unranked_humans: vec![],
        unranked_ai: vec![77],
    };
    state
        .apply(vec![
            None,
            Some(Update::EventOutroPlayers(Some(Some(second.clone())))),
        ])
        .unwrap();
    assert_eq!(
        outro(&state),
        Some(Update::EventOutroPlayers(Some(Some(second))))
    );
    // A refused full form commits nothing.
    let before = state.clone();
    let mut bad = sample();
    bad.unranked_humans.push(0);
    assert_eq!(
        state.apply(vec![None, Some(Update::EventOutroPlayers(Some(Some(bad))))]),
        Err(Error::Shape)
    );
    assert_eq!(state, before);
    assert_eq!(
        state.apply(vec![None, Some(Update::Set64(None))]),
        Err(Error::TypeMismatch)
    );
    assert_eq!(state, before);
}
