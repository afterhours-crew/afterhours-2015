// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::official::*;
use super::*;
use crate::bits::BitWriter;
use crate::replication::entity::creation::{Catalog, Content};
use nfs_protocol::world::BitSpan;

/// The Cops sub-level's catalog in both captures (bundle 48: 3392 x5, 3399
/// x1, 3404 x4, 3424 x1) and the events scene's (bundle 11: 3404 x3).
fn content(record: &Record, asset: Asset) -> Content {
    let catalog = if asset.bundle == 48 {
        Catalog::new(48, &[(3392, 5), (3399, 1), (3404, 4), (3424, 1)]).unwrap()
    } else {
        Catalog::new(11, &[(3404, 3)]).unwrap()
    };
    Content::new(
        vec![catalog],
        vec![(asset, Profile::new(record.kinds).unwrap())],
    )
    .unwrap()
}
fn bytes(record: &Record) -> Vec<u8> {
    (0..record.hex.len() / 2)
        .map(|i| u8::from_str_radix(&record.hex[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}
/// The record's 13-bit ghost ID, then (creation) the creation, or (update)
/// one clear bit and the field changes. A creation is the set bit and the
/// 5-bit record kind (6, an entity) before its prefix (`Record::decode`).
fn split(record: &Record) -> (u16, Vec<u8>) {
    let bytes = bytes(record);
    let span = BitSpan::new(&bytes, 0, record.nbits).unwrap();
    let bit = |i: usize| u16::from(bytes[i / 8] >> (7 - i % 8) & 1);
    let id = (0..13).fold(0, |id, i| id << 1 | bit(i));
    assert_eq!(id, record.id);
    let skip = if record.create { 19 } else { 14 };
    if record.create {
        assert_eq!(
            (13..19).fold(0, |k, i| k << 1 | bit(i)),
            0b10_0110,
            "entity creation"
        );
    }
    let mut w = BitWriter::new();
    w.put_span(span.after(skip).unwrap());
    (id, w.bytes().to_vec())
}
fn body_bits(record: &Record) -> (Vec<u8>, usize) {
    let (_, body) = split(record);
    let skip = if record.create { 19 } else { 14 };
    (body, record.nbits - skip)
}
fn official_creation(record: &Record, asset: Asset) -> (Creation, BitWriter) {
    let (body, bits) = body_bits(record);
    let decoded = Creation::decode(
        BitSpan::new(&body, 0, bits).unwrap(),
        &content(record, asset),
    )
    .unwrap();
    assert_eq!(decoded.bits, bits, "row {} decodes whole", record.row);
    let mut w = BitWriter::new();
    w.put_span(BitSpan::new(&body, 0, bits).unwrap());
    (decoded.creation, w)
}
fn layout(record: &Record, asset: Asset, sub_id: u32, bus_count: u16) -> Layout {
    Layout {
        asset,
        sub_id,
        bus_count,
        profile: Profile::new(record.kinds).unwrap(),
    }
}
fn asset(type_id: u16, local_index: u16) -> Asset {
    Asset {
        bundle: 48,
        type_id,
        local_index,
    }
}
const COPS: u16 = 252;
const GAMEPLAY: u16 = 205;
const RACER: u16 = 401;
const COP: u16 = 2257;
const MODE: u16 = 2381;

fn initial(creation: &Creation) -> &[Initial] {
    creation.body.initial.as_deref().unwrap()
}

// Spec: PUR-WIRE-NEW-002 (partly: the values are handed in by the test and shown to encode to the official creation; that the server's creation carries them is not asserted)
// Spec: PUR-WIRE-NEW-003 (partly: only the row heat 1, range 0 to 4, handed in by the test)
// Spec: PUR-WIRE-NEW-004 (partly: the chase list's first value is handed in by the test; that the server sends no list message at the creation is not asserted)
#[test]
fn the_escape_mode_creation_is_the_official_one_bit_for_bit() {
    let asset = asset(3399, 0);
    let (official, wire) = official_creation(&DRAG_EP2_MODE, asset);
    let Initial::GameModeRoot(root) = &initial(&official)[0] else {
        panic!("root")
    };
    let mut values = Values::default();
    // Channels: the Cops sub-level's serializers and the Gameplay scene's
    // bank channel (selector 60), as the official creation binds them.
    for (field, target) in [
        (15, (COPS, 9)),
        (17, (COPS, 1)),
        (28, (GAMEPLAY, 60)),
        (39, (COPS, 2)),
        (41, (COPS, 3)),
        (43, (COPS, 5)),
        (48, (COPS, 7)),
        (55, (COPS, 8)),
    ] {
        values.channels.insert(field, target);
    }
    values.references.insert(1, vec![COP, RACER]);
    for (field, value) in [
        (2, Property::Float(0)),
        (9, Property::Bool(false)),
        (10, Property::Bool(true)),
        (12, Property::Bool(false)),
        (23, Property::Float(0)),
        (25, Property::Float(0)),
        (49, Property::I32(0)),
        (54, Property::Float(1_112_038_978)),
        (56, Property::I32(1)),
    ] {
        values.properties.insert(field, value);
    }
    values.fine_snapshot = Some(FineSnapshot {
        values: [1, 0, 4],
        entries: vec![(10, 1, 195)],
    });
    values.changes.insert(
        14,
        Update::Chase(ChaseUpdate {
            value: Some(1),
            participant: Some(RACER),
            flag: Some(false),
        }),
    );
    values.changes.insert(16, Update::CopFineTracker(Some(1)));
    values.changes.insert(32, Update::BoolProperty(Some(true)));
    values
        .changes
        .insert(50, Update::CopMap(Some(vec![COP, RACER])));
    values.changes.insert(
        53,
        Update::TargetVisibility(TargetVisibilityUpdate {
            participant: Some(RACER),
            references: Some(vec![COP]),
        }),
    );
    let built = creation(
        &layout(&DRAG_EP2_MODE, asset, 2, 5),
        GAMEPLAY,
        &Root::GameMode {
            start_seconds: f64::from_bits(root.start),
            age_seconds: f32::from_bits(root.age),
            bindings: [(GAMEPLAY, 5), (GAMEPLAY, 4), (GAMEPLAY, 0)],
            participants: vec![COP, RACER],
        },
        &values,
    )
    .unwrap();
    assert_eq!(built, official);
    let content = content(&DRAG_EP2_MODE, asset);
    assert_eq!(built.encode(&content).unwrap(), wire);
    // The carriers' fields by kind.
    let profile = Profile::new(DRAG_EP2_MODE.kinds).unwrap();
    assert_eq!(field_of(&profile, Kind::RpcChaseUpdate), Ok(14));
    assert_eq!(field_of(&profile, Kind::RpcCopFineTracker), Ok(16));
    assert_eq!(field_of(&profile, Kind::RpcCopMapUpdate), Ok(50));
    assert_eq!(field_of(&profile, Kind::RpcTargetVisibilityUpdate), Ok(53));
    assert_eq!(field_of(&profile, Kind::Rpc), Err(Error::Shape));
}

#[test]
fn the_illegal_activity_and_plb_creations_are_the_official_ones_bit_for_bit() {
    // illegalactivityplb: root value 2, its two Booleans true and the Cops
    // channel; its participant lists and float values are the caller's
    // (official: every cop participant, then every other participant).
    let plb_asset = asset(3404, 2);
    let (official, wire) = official_creation(&DRAG_EP2_PLB, plb_asset);
    let mut values = Values::default();
    values.channels.insert(7, (COPS, 6));
    values.bools.extend([(4, true), (8, true)]);
    for (field, value) in initial(&official).iter().enumerate() {
        match value {
            Initial::RpcReferences { references, .. } => {
                values.references.insert(field, references.clone());
            }
            Initial::FloatProperty(Some(bits)) => {
                values.properties.insert(field, Property::Float(*bits));
            }
            _ => {}
        }
    }
    assert!(values.references[&5].contains(&COP) && values.references[&9].contains(&RACER));
    let built = creation(
        &layout(&DRAG_EP2_PLB, plb_asset, 2, 2),
        COPS,
        &Root::Logic { participant: RACER },
        &values,
    )
    .unwrap();
    assert_eq!(built, official);
    assert_eq!(
        built.encode(&content(&DRAG_EP2_PLB, plb_asset)).unwrap(),
        wire
    );

    // The roadblock-collision plb (scene-owned) and the two plbs the mode
    // owns (bus 5, channels into the mode).
    for (record, local, owner, sub_id, channels) in [
        (&DRAG_EP2_ROADBLOCK, 3, COPS, 2, vec![]),
        (
            &DRAG_EP2_STATS,
            0,
            MODE,
            5,
            vec![(1, 36), (2, 41), (3, 38), (4, 39)],
        ),
        (&DRAG_EP2_VFX, 1, MODE, 5, vec![(1, 36), (2, 40)]),
    ] {
        let asset = asset(3404, local);
        let (official, wire) = official_creation(record, asset);
        let mut values = Values::default();
        for (field, selector) in channels {
            values.channels.insert(field, (MODE, selector));
        }
        let built = creation(
            &layout(record, asset, sub_id, 1),
            owner,
            &Root::Logic { participant: RACER },
            &values,
        )
        .unwrap();
        assert_eq!(built, official, "row {} ghost {}", record.row, record.id);
        assert_eq!(built.encode(&content(record, asset)).unwrap(), wire);
    }
}

#[test]
fn the_busted_sequence_creation_is_the_official_one_bit_for_bit() {
    // ref-mro ep2: the result sequence on the Gameplay scene (186), its
    // manager endpoint (186, 2) and sequence 7, the racer 377, PursuitResult
    // words [104732, 1200] tag 1, both channels into the mode 2926.
    let asset = asset(3424, 0);
    let (official, wire) = official_creation(&MRO_EP2_BUSTED, asset);
    let mut values = Values::default();
    values.references.insert(1, vec![377]);
    values.channels.extend([(3, (2926, 16)), (4, (2926, 17))]);
    values.result = Some(PursuitResultSnapshot {
        words: [104_732, 1200],
        tag: 1,
    });
    let built = creation(
        &layout(&MRO_EP2_BUSTED, asset, 2, 1),
        186,
        &Root::Sequence {
            manager: (186, 2),
            sequence: 7,
            participants: vec![377],
        },
        &values,
    )
    .unwrap();
    assert_eq!(built, official);
    assert_eq!(
        built.encode(&content(&MRO_EP2_BUSTED, asset)).unwrap(),
        wire
    );
}

fn official_change(record: &Record) -> (Body, BitWriter) {
    let profile = Profile::new(record.kinds).unwrap();
    let (body, bits) = body_bits(record);
    let decoded = Body::decode(BitSpan::new(&body, 0, bits).unwrap(), &profile, false).unwrap();
    assert_eq!(decoded.bits, bits, "row {} decodes whole", record.row);
    let mut w = BitWriter::new();
    w.put_span(BitSpan::new(&body, 0, bits).unwrap());
    (decoded.body, w)
}

#[test]
fn the_mode_field_changes_are_the_official_ones_bit_for_bit() {
    let profile = Profile::new(DRAG_EP2_MODE.kinds).unwrap();
    let floats = |body: &Body| -> BTreeMap<usize, Update> {
        // The per-frame floats and toggles (fields 2, 23, 25, 54, 56) are not
        // modelled; they ride along in the official rows.
        [2, 23, 25, 54, 56]
            .into_iter()
            .filter_map(|i| body.updates[i].clone().map(|u| (i, u)))
            .collect()
    };
    let cases: [(&Record, Vec<(usize, Update)>); 5] = [
        // Activation after the surrender prompt went true: 9 false, 10
        // false, 12 true and the heat 2 (row 41887).
        (
            &DRAG_EP2_ACTIVATION,
            vec![
                (9, Update::BoolProperty(Some(false))),
                (10, Update::BoolProperty(Some(false))),
                (12, Update::BoolProperty(Some(true))),
                (16, Update::CopFineTracker(Some(2))),
            ],
        ),
        (
            &DRAG_EP2_HEAT_3,
            vec![(16, Update::CopFineTracker(Some(3)))],
        ),
        (
            &DRAG_EP2_COOLDOWN_MAP,
            vec![(50, Update::CopMap(Some(vec![])))],
        ),
        (
            &DRAG_EP2_RESPOT_MAP,
            vec![(50, Update::CopMap(Some(vec![COP, RACER])))],
        ),
        // The end: Chase {0, 0, false} and TargetVisibility {0, absent}.
        (
            &DRAG_EP2_END,
            vec![
                (
                    14,
                    Update::Chase(ChaseUpdate {
                        value: Some(0),
                        participant: Some(0),
                        flag: Some(false),
                    }),
                ),
                (
                    53,
                    Update::TargetVisibility(TargetVisibilityUpdate {
                        participant: Some(0),
                        references: None,
                    }),
                ),
            ],
        ),
    ];
    for (record, host) in cases {
        let (official, wire) = official_change(record);
        let mut changes = floats(&official);
        changes.extend(host);
        let built = change(&profile, &changes).unwrap();
        assert_eq!(built, official, "row {}", record.row);
        assert_eq!(built.encode(&profile).unwrap(), wire, "row {}", record.row);
    }
    assert_eq!(
        change(&profile, &BTreeMap::from([(57, Update::Noop)])),
        Err(Error::Bound)
    );
}

#[test]
fn creations_refuse_missing_channels_snapshots_and_bad_references() {
    let asset = asset(3404, 0);
    let layout = layout(&DRAG_EP2_STATS, asset, 5, 1);
    let root = Root::Logic { participant: RACER };
    assert_eq!(
        creation(&layout, MODE, &root, &Values::default()),
        Err(Error::Unsupported)
    );
    let mut values = Values::default();
    for field in 1..=4 {
        values.channels.insert(field, (MODE, 36));
    }
    assert!(creation(&layout, MODE, &root, &values).is_ok());
    assert_eq!(creation(&layout, 0, &root, &values), Err(Error::Bound));
    assert_eq!(
        creation(&layout, MODE, &Root::Logic { participant: 0 }, &values),
        Err(Error::Shape)
    );
    values.channels.insert(1, (MODE, 512));
    assert_eq!(creation(&layout, MODE, &root, &values), Err(Error::Bound));
    values.channels.insert(1, (MODE, 36));
    values.references.insert(9, vec![1]);
    assert_eq!(creation(&layout, MODE, &root, &values), Err(Error::Bound));
    let mode = layout_of_mode();
    let root = Root::GameMode {
        start_seconds: 1.,
        age_seconds: 0.,
        bindings: [(GAMEPLAY, 5), (GAMEPLAY, 4), (GAMEPLAY, 0)],
        participants: vec![RACER],
    };
    let mut values = Values::default();
    for field in [15, 17, 28, 39, 41, 43, 48, 55] {
        values.channels.insert(field, (COPS, 1));
    }
    // The fine tracker needs its snapshot.
    assert_eq!(
        creation(&mode, GAMEPLAY, &root, &values),
        Err(Error::Unsupported)
    );
    values.fine_snapshot = Some(FineSnapshot::default());
    assert!(creation(&mode, GAMEPLAY, &root, &values).is_ok());
    let Root::GameMode { .. } = root else {
        unreachable!()
    };
    let bad = Root::GameMode {
        start_seconds: f64::NAN,
        age_seconds: 0.,
        bindings: [(GAMEPLAY, 5), (GAMEPLAY, 4), (GAMEPLAY, 0)],
        participants: vec![RACER],
    };
    assert_eq!(creation(&mode, GAMEPLAY, &bad, &values), Err(Error::Bound));
    values.properties.insert(2, Property::Bool(true));
    assert_eq!(
        creation(&mode, GAMEPLAY, &root, &values),
        Err(Error::TypeMismatch)
    );
}

fn layout_of_mode() -> Layout {
    layout(&DRAG_EP2_MODE, asset(3399, 0), 2, 5)
}

#[test]
fn the_in_mode_logic_of_the_pursuit_is_the_official_one_bit_for_bit() {
    // The events scene's participant-in-game-mode logic (bundle 11), on the
    // events scene ghost 215 with its channel selector 11.
    let asset = Asset {
        bundle: 11,
        type_id: 3404,
        local_index: 1,
    };
    let (official, wire) = official_creation(&DRAG_EP2_IN_MODE, asset);
    let mut values = Values::default();
    values.channels.insert(1, (215, 11));
    let built = creation(
        &layout(&DRAG_EP2_IN_MODE, asset, 1, 1),
        215,
        &Root::Logic { participant: RACER },
        &values,
    )
    .unwrap();
    assert_eq!(built, official);
    assert_eq!(
        built.encode(&content(&DRAG_EP2_IN_MODE, asset)).unwrap(),
        wire
    );
}
