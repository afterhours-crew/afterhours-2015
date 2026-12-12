// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Installed content (gated on `AFTERHOURS_GAME_DIR`): the main
//! progression ghost's Bool roles that read a saved race-leg integer
//! (research r37 build03-compiler.json, build03-map-graph.json; issue #409).
//! The installed main branch has 18 such roles in nine pairs. Each is the
//! pair's shared gate (an objective's IsActive and an invitation's read)
//! AND NOT that leg's saved positive integer, and every integer is owned by
//! the main branch's restoration.
use super::{Branch, Content, conditions::Fact, entities::Construction};
use std::collections::{BTreeMap, BTreeSet};

/// Build 03's combined Sprint 037 / Touge 010 objective, Amy's invitation
/// 309 (`build_03_obj03_pho_invite01_01`), and the two narrative legs'
/// saved integers (build03-map-graph.json: touge_010_nar and
/// sprint_race_037_nar).
const BUILD03_RACES: u64 = 2_381_883_732_879_587_947;
const INVITE_309: u32 = 20_158_078;
const TOUGE_010: u64 = 2_746_631_829_308_092_467;
const SPRINT_037: u64 = 2_666_297_009_429_021_494;
/// Fields: 177 the Build 03 map gate, 179 Touge 010, 180 Sprint 037.
const MAP: usize = 177;
const TOUGE: usize = 179;
const SPRINT: usize = 180;
const PAIRS: [(usize, usize); 9] = [
    (49, 50),
    (60, 61),
    (74, 75),
    (85, 86),
    (95, 96),
    (109, 110),
    (179, 180),
    (217, 218),
    (279, 280),
];

fn installed() -> Option<(serde_json::Value, usize)> {
    let dir = crate::installed_fixture::game_dir()?;
    let mut index =
        crate::assets::AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default())
            .unwrap();
    let normal = index.message_managers().unwrap().normal;
    let bytes = super::build(&mut index, &"00".repeat(32)).unwrap();
    Some((serde_json::from_slice(&bytes).unwrap(), normal))
}

/// The installed condition's value with the given committed state; `None`
/// when the state cannot answer one of its facts.
fn value(content: &Content, field: usize, state: impl FnMut(Fact) -> Option<bool>) -> Option<bool> {
    let main = content.construction.blueprint(Branch::Main).unwrap();
    main.bool_conditions()[&field].evaluate(state).ok()
}

// Spec: STY-B3M-004 (partly: the extracted conditions; the account evaluator is in the server crate)
#[test]
fn installed_race_leg_conditions_are_nine_owned_pairs() {
    let Some((generated, normal)) = installed() else {
        return;
    };
    let content = Content::from_json(&generated).unwrap();
    let main = content.construction.blueprint(Branch::Main).unwrap();
    let owned: BTreeSet<u64> = content.catalog.branches()[&Branch::Main]
        .ints()
        .iter()
        .copied()
        .collect();
    let mut by_gate = BTreeMap::<(u64, u32), Vec<(usize, u64)>>::new();
    for (&field, condition) in main.bool_conditions() {
        let facts: Vec<Fact> = condition.facts().collect();
        let ints: Vec<u64> = facts
            .iter()
            .filter_map(|f| match f {
                Fact::PositiveInt(id) => Some(*id),
                _ => None,
            })
            .collect();
        if ints.is_empty() {
            continue;
        }
        let [
            Fact::Active(objective),
            Fact::MessageRead { hash, manager },
            Fact::PositiveInt(int),
        ] = facts[..]
        else {
            panic!("field {field}: unexpected facts {facts:?}");
        };
        assert_eq!(manager, normal, "field {field}");
        assert!(
            owned.contains(&int),
            "field {field}: integer {int} has no main owner"
        );
        // The authored rule, evaluated over every input combination: the
        // shared gate AND NOT the leg's positive integer.
        for bits in 0..8u8 {
            let (active, read, positive) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
            let got = condition
                .evaluate(|f| match f {
                    Fact::Active(id) if id == objective => Some(active),
                    Fact::MessageRead { hash: h, .. } if h == hash => Some(read),
                    Fact::PositiveInt(id) if id == int => Some(positive),
                    _ => None,
                })
                .unwrap();
            assert_eq!(
                got,
                active && read && !positive,
                "field {field} bits {bits}"
            );
        }
        by_gate
            .entry((objective, hash))
            .or_default()
            .push((field, int));
    }
    let pairs: Vec<(usize, usize)> = by_gate
        .values()
        .map(|legs| {
            let [(a, ia), (b, ib)] = legs[..] else {
                panic!("not a pair: {legs:?}");
            };
            assert_ne!(ia, ib, "fields {a}/{b} share one integer");
            (a.min(b), a.max(b))
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(pairs, PAIRS);
    assert_eq!(by_gate.values().map(Vec::len).sum::<usize>(), 18);
    // Build 03: 177 is the shared gate itself; 179 reads Touge 010's leg and
    // 180 Sprint 037's.
    let facts = |field: usize| main.bool_conditions()[&field].facts().collect::<Vec<_>>();
    let gate = vec![
        Fact::Active(BUILD03_RACES),
        Fact::MessageRead {
            hash: INVITE_309,
            manager: normal,
        },
    ];
    assert_eq!(facts(MAP), gate);
    assert_eq!(
        facts(TOUGE),
        [&gate[..], &[Fact::PositiveInt(TOUGE_010)]].concat()
    );
    assert_eq!(
        facts(SPRINT),
        [&gate[..], &[Fact::PositiveInt(SPRINT_037)]].concat()
    );
}

/// The official main progression ghost (r37 build03-map-official.json, 149,055
/// rows, entity 274): 164 ms after the 309 read fields 177, 179 and 180 turn
/// on; Sprint 037's win result packet turns off only 180; Touge 010's turns
/// off only 179; 904 ms later 177 turns off with the combined objective.
// Spec: STY-B3M-001
// Spec: STY-B3M-002
// Spec: STY-B3M-003
#[test]
fn installed_race_leg_flags_reproduce_the_official_map_changes() {
    let Some((generated, _)) = installed() else {
        return;
    };
    let content = Content::from_json(&generated).unwrap();
    let states = |active: bool, read: bool, won: &[u64]| -> [bool; 3] {
        [MAP, TOUGE, SPRINT].map(|field| {
            value(&content, field, |fact| match fact {
                Fact::Active(BUILD03_RACES) => Some(active),
                Fact::MessageRead {
                    hash: INVITE_309, ..
                } => Some(read),
                Fact::PositiveInt(id) if id == TOUGE_010 || id == SPRINT_037 => {
                    Some(won.contains(&id))
                }
                _ => None,
            })
            .unwrap()
        })
    };
    // The official order: Sprint 037 then Touge 010.
    let official = [
        (states(true, false, &[]), [false; 3]),
        (states(true, true, &[]), [true; 3]),
        (states(true, true, &[SPRINT_037]), [true, true, false]),
        (
            states(true, true, &[SPRINT_037, TOUGE_010]),
            [true, false, false],
        ),
        (states(false, true, &[SPRINT_037, TOUGE_010]), [false; 3]),
    ];
    for (i, (got, expected)) in official.iter().enumerate() {
        assert_eq!(got, expected, "official step {i}");
    }
    // The reverse order (authored control): Touge 010 first.
    assert_eq!(states(true, true, &[TOUGE_010]), [true, false, true]);
    assert_eq!(
        states(true, true, &[TOUGE_010, SPRINT_037]),
        [true, false, false]
    );
    // An inactive objective or an unread invitation closes all three.
    assert_eq!(states(false, true, &[]), [false; 3]);
    assert_eq!(states(true, false, &[TOUGE_010]), [false; 3]);
    // A state that cannot answer the leg's integer is no value, never false.
    for (field, owner) in [(TOUGE, TOUGE_010), (SPRINT, SPRINT_037)] {
        assert_eq!(
            value(&content, field, |fact| (fact != Fact::PositiveInt(owner))
                .then_some(true)),
            None
        );
    }
}

// Spec: STY-B3M-004 (partly: refusal of integers without a restoration owner)
#[test]
fn installed_race_leg_conditions_need_their_restoration_owner() {
    let Some((generated, _)) = installed() else {
        return;
    };
    let path = |field: usize| {
        format!("/entities/branches/0/roles/{field}/condition/ops/3/Fact/PositiveInt")
    };
    assert_eq!(generated["entities"]["branches"][0]["name"], "main");
    assert_eq!(
        generated.pointer(&path(TOUGE)),
        Some(&serde_json::json!(TOUGE_010))
    );
    // An unknown integer and an objective's ID (owned, but not as an
    // integer) are refused with the content.
    for id in [u64::MAX, BUILD03_RACES] {
        let mut wrong = generated.clone();
        *wrong.pointer_mut(&path(TOUGE)).unwrap() = serde_json::json!(id);
        assert!(Content::from_json(&wrong).is_err(), "{id}");
    }
    // The reader without the restoration owners refuses every integer.
    assert!(Construction::from_json(&generated["entities"]).is_err());
    // A table without integer conditions (builder revision 49) still loads.
    let mut old = generated.clone();
    for (a, b) in PAIRS {
        for field in [a, b] {
            old["entities"]["branches"][0]["roles"][field]
                .as_object_mut()
                .unwrap()
                .remove("condition")
                .unwrap();
        }
    }
    let old_content = Content::from_json(&old).unwrap();
    Construction::from_json(&old["entities"]).unwrap();
    let new_content = Content::from_json(&generated).unwrap();
    let conditions = |c: &Content| {
        c.construction
            .blueprint(Branch::Main)
            .unwrap()
            .bool_conditions()
            .clone()
    };
    let (before, after) = (conditions(&old_content), conditions(&new_content));
    assert_eq!(after.len(), before.len() + 18);
    for (field, condition) in &before {
        assert_eq!(after.get(field), Some(condition), "field {field} changed");
    }
}
