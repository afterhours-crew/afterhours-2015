// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Installed content (gated on `AFTERHOURS_GAME_DIR`): the 18 race-leg
//! Bools of the prepared main progression table (builder revision 50), nine
//! pairs, each evaluated by the server from a committed and reopened SQLite
//! account in eight states (72 commits; the research matrix r37
//! build03-saved-fields.json, check_build03_saved_fields.rs). Every other
//! modelled Bool keeps the value the table without the integer conditions
//! (revision 49) gives.
use super::*;
use nfs_storage::{
    AccountId, Batch, GarageSlots, InventoryRepository, Op, SqliteRepository, Timestamp,
    tables::{Row, Value},
};
use std::collections::BTreeSet;

/// The prepared tables' main Bools that read a saved integer, by their
/// shared gate (objective, invitation hash): `[(field, integer)]`.
pub(crate) fn integer_pairs(content: &Content) -> BTreeMap<(u64, u32), Vec<(usize, u64)>> {
    let main = content.construction.blueprint(Branch::Main).unwrap();
    let mut pairs = BTreeMap::<(u64, u32), Vec<(usize, u64)>>::new();
    for (&field, condition) in main.bool_conditions() {
        let facts: Vec<Fact> = condition.facts().collect();
        if !facts.iter().any(|f| matches!(f, Fact::PositiveInt(_))) {
            continue;
        }
        let [
            Fact::Active(objective),
            Fact::MessageRead { hash, .. },
            Fact::PositiveInt(int),
        ] = facts[..]
        else {
            panic!("field {field}: {facts:?}");
        };
        pairs
            .entry((objective, hash))
            .or_default()
            .push((field, int));
    }
    pairs
}

// Spec: STY-B3M-004 (partly: the installed pairs from a reopened SQLite save; the game's view is in the constructed session tests)
// Spec: STY-B3M-007
#[test]
pub(crate) fn installed_race_leg_bools_follow_their_saved_integers_after_a_reopen() {
    let Some(mut installed) = crate::event_logic::installed_tests::installed() else {
        return;
    };
    let generated = installed.generated.clone();
    let messages = crate::messages::Content::prepare(&mut installed.index).unwrap();
    drop(installed);
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&generated.progression_content).unwrap()).unwrap();
    let new = Content::from_json(&json)
        .unwrap()
        .with_messages(messages.clone());
    let pairs = integer_pairs(&new);
    assert_eq!(pairs.len(), 9);
    let fields: BTreeSet<usize> = pairs.values().flatten().map(|&(f, _)| f).collect();
    assert_eq!(
        fields,
        BTreeSet::from([
            49, 50, 60, 61, 74, 75, 85, 86, 95, 96, 109, 110, 179, 180, 217, 218, 279, 280
        ])
    );
    let owned: BTreeSet<u64> = new
        .catalog
        .owned_condition_facts()
        .into_iter()
        .filter_map(|f| match f {
            Fact::PositiveInt(id) => Some(id),
            _ => None,
        })
        .collect();
    // The table without the integer conditions (builder revision 49).
    let mut stripped = json.clone();
    for &field in &fields {
        stripped["entities"]["branches"][0]["roles"][field]
            .as_object_mut()
            .unwrap()
            .remove("condition")
            .unwrap();
    }
    let old = Content::from_json(&stripped)
        .unwrap()
        .with_messages(messages);
    let schema = crate::persistent::Catalog::from_json(
        &serde_json::from_slice(&std::fs::read(&generated.persistent_content).unwrap()).unwrap(),
    )
    .unwrap();
    let root = std::env::temp_dir().join(format!(
        "afterhours-race-leg-matrix-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let repo = SqliteRepository::open_owned_directory(&root).unwrap();
    let who = AccountId::from_owned_config([0x5a; 16]).unwrap();
    repo.open(who).unwrap();
    repo.apply(
        who,
        &Batch {
            id: 1,
            expected_generation: 0,
            ops: vec![Op::SetGarage(GarageSlots::default())],
        },
        Timestamp(1),
    )
    .unwrap();
    schema
        .ensure_loaded(&repo, who, repo.snapshot(who).unwrap(), Timestamp(2))
        .unwrap();
    let messages_table = crate::persistent::key("StaticMessage");
    let (asset, read_column) = (
        crate::persistent::key("Asset"),
        crate::persistent::key("Read"),
    );
    let mut commits = 0u64;
    for ((objective, hash), legs) in pairs {
        let [(a, ia), (b, ib)] = legs[..] else {
            panic!("not a pair: {legs:?}");
        };
        assert_ne!(ia, ib);
        assert!(owned.contains(&ia) && owned.contains(&ib), "{a}/{b}");
        for (active, read, va, vb) in [
            (true, false, None, None),
            (false, true, None, None),
            (true, true, None, None),
            (true, true, Some(1), None),
            (true, true, Some(1), Some(1)),
            (true, true, None, Some(1)),
            (true, true, Some(-1), Some(0)),
            (false, true, Some(1), Some(1)),
        ] {
            let current = repo.snapshot(who).unwrap();
            let mut objectives = current.tables[&OBJECTIVES].clone();
            let mut values = current.tables[&VALUES].clone();
            let mut stored = current.tables[&messages_table].clone();
            objectives.rows.insert(
                objective,
                Row::from([
                    (ACTIVE, Value::Int(i32::from(active))),
                    (COMPLETED, Value::Int(0)),
                ]),
            );
            for (id, value) in [(ia, va), (ib, vb)] {
                match value {
                    Some(value) => {
                        values
                            .rows
                            .insert(id, Row::from([(INTS, Value::Int(value))]));
                    }
                    None => {
                        values.rows.remove(&id);
                    }
                }
            }
            let row = stored
                .rows
                .iter()
                .find(|(_, r)| r.get(&asset) == Some(&Value::Int(hash as i32)))
                .map(|(&n, _)| n)
                .unwrap_or_else(|| stored.rows.keys().last().copied().unwrap_or(0) + 1);
            stored.rows.insert(
                row,
                Row::from([
                    (asset, Value::Int(hash as i32)),
                    (read_column, Value::Int(i32::from(read))),
                ]),
            );
            commits += 1;
            repo.apply(
                who,
                &Batch {
                    id: 100 + commits,
                    expected_generation: current.generation,
                    ops: vec![
                        Op::SetTable(OBJECTIVES, objectives),
                        Op::SetTable(messages_table, stored),
                        Op::SetTable(VALUES, values),
                    ],
                },
                Timestamp(100 + commits),
            )
            .unwrap();
            let reopened = SqliteRepository::open_existing_directory(&root)
                .unwrap()
                .snapshot(who)
                .unwrap();
            let loaded = schema.view(&reopened).unwrap();
            let actual = new.synced_bools(&loaded).unwrap();
            let prior = old.synced_bools(&loaded).unwrap();
            assert_eq!(prior.unavailable, actual.unavailable);
            for (field, value) in &prior.values {
                assert_eq!(actual.values.get(field), Some(value), "field {field}");
            }
            assert_eq!(actual.values.len(), prior.values.len() + 18);
            assert!(!actual.unavailable.contains(&a) && !actual.unavailable.contains(&b));
            let state = (active, read, va, vb);
            assert_eq!(
                actual.values[&a],
                active && read && va.unwrap_or(0) <= 0,
                "{a} {state:?}"
            );
            assert_eq!(
                actual.values[&b],
                active && read && vb.unwrap_or(0) <= 0,
                "{b} {state:?}"
            );
        }
    }
    assert_eq!(commits, 72);
    let _ = std::fs::remove_dir_all(&root);
}
