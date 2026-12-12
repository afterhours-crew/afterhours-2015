// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::graph::tests::{Memory, edge, local, ptr};
use nfs_frostbite::ebx::Fields;

const STABLE: u32 = 77;
const CHAPTER: &str = "c";

fn structure(rows: &[(&str, Value)]) -> Value {
    Value::Struct(Fields(
        rows.iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect(),
    ))
}
fn event(source: usize, output: u32, target: usize, input: u32) -> Value {
    structure(&[
        ("Source", local(source)),
        ("Target", local(target)),
        ("SourceEvent", structure(&[("Id", Value::UInt32(output))])),
        ("TargetEvent", structure(&[("Id", Value::UInt32(input))])),
    ])
}
fn item(m: &mut Memory, index: usize, guid: u8) {
    m.put(
        "i",
        index,
        "IntakeManifoldItemData",
        &[
            ("Quantity", Value::UInt32(1)),
            ("Purchasable", Value::Bool(false)),
            ("RequiresOwner", Value::Bool(true)),
            ("UsesScope", Value::Bool(false)),
            ("Deprecated", Value::Bool(false)),
            ("UnlocksAtRepLevel", Value::UInt32(0)),
            (
                "UnlockCriteriaDescriptionID",
                Value::String("ID_UNLOCKED_THROUGH_BUILD".into()),
            ),
            ("SubItems", Value::Array(vec![])),
            ("AdditionalItems", Value::Array(vec![])),
        ],
    );
    m.0.get_mut(&("i".into(), index)).unwrap().guid = Some([guid; 16]);
}
/// Two grants, authored in reverse composition order: objective 500 (node
/// 3) offers item 0 through edge 1; objective 600 (node 7) offers item 1
/// through edge 0.
fn fixture() -> Memory {
    let mut m = Memory::default();
    m.put(
        CHAPTER,
        0,
        "LogicPrefabBlueprint",
        &[
            ("Objects", Value::Array((1..=8).map(local).collect())),
            (
                "LinkConnections",
                Value::Array(vec![
                    edge(local(3), STABLE, local(4), 0),
                    edge(local(7), STABLE, local(8), 0),
                ]),
            ),
            (
                "PropertyConnections",
                Value::Array(vec![
                    edge(local(3), COMPLETED, local(2), BOOL),
                    edge(local(7), COMPLETED, local(6), BOOL),
                ]),
            ),
            (
                "EventConnections",
                Value::Array(vec![
                    event(6, ON_TRUE, 5, PERFORM),
                    event(2, ON_TRUE, 1, PERFORM),
                ]),
            ),
        ],
    );
    for (transaction, compare, objective, stable, target, id) in
        [(1, 2, 3, 4, 0, 500), (5, 6, 7, 8, 1, 600)]
    {
        m.put(
            CHAPTER,
            transaction,
            TRANSACTION,
            &[("UnlockedItem", ptr("i", target))],
        );
        m.put(
            CHAPTER,
            compare,
            "CompareBoolEntityData",
            &[
                ("TriggerOnPropertyChange", Value::Bool(true)),
                ("TriggerOnStart", Value::Bool(false)),
            ],
        );
        m.put(CHAPTER, objective, "RaceObjectiveEntityData", &[]);
        m.put(
            CHAPTER,
            stable,
            "StableUniqueIdEntityData",
            &[("StableUniqueId64", Value::UInt64(id))],
        );
    }
    item(&mut m, 0, 0x10);
    item(&mut m, 1, 0x11);
    m
}
fn fields<'a>(m: &'a mut Memory, asset: &str, node: usize) -> &'a mut Vec<(String, Value)> {
    &mut m.0.get_mut(&(asset.into(), node)).unwrap().fields.0
}
fn set(m: &mut Memory, asset: &str, node: usize, key: &str, value: Value) {
    let row = fields(m, asset, node);
    match row.iter_mut().find(|(k, _)| k == key) {
        Some(entry) => entry.1 = value,
        None => row.push((key.into(), value)),
    }
}
fn table<'a>(m: &'a mut Memory, name: &str) -> &'a mut Vec<Value> {
    let Value::Array(rows) = &mut fields(m, CHAPTER, 0)
        .iter_mut()
        .find(|(k, _)| k == name)
        .unwrap()
        .1
    else {
        panic!()
    };
    rows
}
fn read(m: &mut Memory) -> Result<Vec<StoryUnlock>, Error> {
    story_unlocks(m, &[CHAPTER], STABLE)
}

#[test]
fn objective_completions_grant_their_parts_in_authored_edge_order() {
    let rows = read(&mut fixture()).unwrap();
    assert_eq!(
        rows,
        vec![
            StoryUnlock {
                chapter: CHAPTER.into(),
                objective: 600,
                definition: [0x11; 16],
                order: 0,
            },
            StoryUnlock {
                chapter: CHAPTER.into(),
                objective: 500,
                definition: [0x10; 16],
                order: 1,
            },
        ]
    );
}

#[test]
fn any_other_trigger_or_comparison_policy_is_refused() {
    // Started comparisons would re-grant a completed objective at load.
    let mut m = fixture();
    set(&mut m, CHAPTER, 2, "TriggerOnStart", Value::Bool(true));
    assert!(read(&mut m).is_err());
    let mut m = fixture();
    set(
        &mut m,
        CHAPTER,
        2,
        "TriggerOnPropertyChange",
        Value::Bool(false),
    );
    assert!(read(&mut m).is_err());
    // Wrong output or input event.
    let mut m = fixture();
    table(&mut m, "EventConnections")[1] = event(2, 42, 1, PERFORM);
    assert!(read(&mut m).is_err());
    let mut m = fixture();
    table(&mut m, "EventConnections")[1] = event(2, ON_TRUE, 1, 42);
    assert!(read(&mut m).is_err());
    // A second event input (any port) is more state than the model has.
    let mut m = fixture();
    table(&mut m, "EventConnections").push(event(6, ON_TRUE, 1, PERFORM));
    assert!(read(&mut m).is_err());
    // No event input at all.
    let mut m = fixture();
    table(&mut m, "EventConnections").remove(1);
    assert!(read(&mut m).is_err());
}

#[test]
fn only_an_objective_completed_property_may_feed_the_comparison() {
    let mut m = fixture();
    m.0.get_mut(&(CHAPTER.into(), 3)).unwrap().class = "BoolEntityData".into();
    assert!(read(&mut m).is_err());
    // The objective's Active property is not its completion.
    let mut m = fixture();
    table(&mut m, "PropertyConnections")[0] = edge(local(3), 1_010_522_579, local(2), BOOL);
    assert!(read(&mut m).is_err());
    // Two sources of one Bool.
    let mut m = fixture();
    table(&mut m, "PropertyConnections").push(edge(local(7), COMPLETED, local(2), BOOL));
    assert!(read(&mut m).is_err());
}

#[test]
fn the_offered_definition_must_be_a_story_only_part() {
    for (key, value) in [
        ("UnlocksAtRepLevel", Value::UInt32(2)),
        (
            "UnlockCriteriaDescriptionID",
            Value::String("ID_UNLOCKED_AT_REP_LEVEL".into()),
        ),
        ("Purchasable", Value::Bool(true)),
        ("RequiresOwner", Value::Bool(false)),
        ("UsesScope", Value::Bool(true)),
        ("Deprecated", Value::Bool(true)),
        ("Quantity", Value::UInt32(2)),
        ("SubItems", Value::Array(vec![local(1)])),
    ] {
        let mut m = fixture();
        set(&mut m, "i", 0, key, value);
        assert!(read(&mut m).is_err(), "accepted {key}");
    }
    let mut m = fixture();
    m.0.get_mut(&("i".into(), 0)).unwrap().class = "CurrencyItemData".into();
    assert!(read(&mut m).is_err());
    // A local (unexported) item reference is not an installed definition.
    let mut m = fixture();
    set(&mut m, CHAPTER, 1, "UnlockedItem", local(4));
    assert!(read(&mut m).is_err());
}

#[test]
fn a_duplicate_grant_and_an_unnamed_vehicle_are_refused() {
    let mut m = fixture();
    set(&mut m, CHAPTER, 5, "UnlockedItem", ptr("i", 0));
    table(&mut m, "LinkConnections")[1] = edge(local(7), STABLE, local(4), 0);
    assert!(read(&mut m).is_err());
    // A vehicle grant is excluded by name only in build04.
    let mut m = fixture();
    m.0.get_mut(&("i".into(), 1)).unwrap().class = "RaceVehicleItemData".into();
    table(&mut m, "PropertyConnections").remove(1);
    assert!(read(&mut m).is_err());
    let mut renamed = Memory::default();
    for ((asset, index), object) in m.0 {
        let asset = if asset == CHAPTER {
            VEHICLE_EXCLUSION.to_owned()
        } else {
            asset
        };
        renamed.0.insert((asset, index), object);
    }
    let rows = story_unlocks(&mut renamed, &[VEHICLE_EXCLUSION], STABLE).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].objective, 500);
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`; skipped without it):
/// the sixteen authored part grants of build01–build07 (E1288 story
/// rewards), build01's four in its objective order, and the item document
/// that offers every one of them.
#[test]
fn installed_story_parts_are_the_sixteen_chapter_grants() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index =
        crate::assets::AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default())
            .unwrap();
    let stable = index.identity.progression.ports["stable_id"];
    let rows = story_unlocks(&mut index.assets, &super::super::STORY_CHAPTERS, stable).unwrap();
    assert_eq!(rows.len(), 16);
    let build01: Vec<_> = rows
        .iter()
        .filter(|r| r.chapter.ends_with("/build01"))
        .map(|r| r.objective)
        .collect();
    // Obj05 (#43 -> #141), Obj04 (#44 -> #138), Obj01 (#45 -> #140),
    // Obj02 (#48 -> #139), in event-table order.
    let mut sorted = build01.clone();
    sorted.sort_unstable();
    assert_eq!(
        sorted,
        [
            2_320_741_721_389_474_841,
            2_727_428_630_761_356_406,
            2_838_912_880_632_049_317,
            2_879_990_053_341_782_397,
        ]
    );
    let document: serde_json::Value =
        serde_json::from_slice(&super::super::build(&mut index.assets, stable).unwrap()).unwrap();
    assert_eq!(
        document["version"],
        nfs_services::item_content::STORY_UNLOCK_VERSION
    );
    let offers = document["purchase_offers"].as_array().unwrap();
    let story = document["story_unlocks"].as_array().unwrap();
    assert_eq!(story.len(), 16);
    for row in story {
        assert!(offers.contains(&row["definition"]), "{row}");
    }
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`): every one of the
/// sixteen story parts resolves to an ItemData id of the installed unlock
/// delivery and at least one Part-trigger message, so neither a completion
/// nor the login repair can offer a part without its message (E1288
/// story-save 5.3.1 / 6.1-m); the build01 manifolds name 0x401c0c8e and
/// 0x24e30274.
#[test]
fn installed_story_parts_each_have_a_part_message() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index =
        crate::assets::AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default())
            .unwrap();
    let stable = index.identity.progression.ports["stable_id"];
    let rows = story_unlocks(&mut index.assets, &super::super::STORY_CHAPTERS, stable).unwrap();
    assert_eq!(rows.len(), 16);
    // The server's unlock-delivery selection (cli.rs).
    let selected = std::iter::once("gameplay/progression/messages/unlockmessage".to_owned())
        .chain(
            [
                "bodykits",
                "brakediscs",
                "calipers",
                "frontbumpers",
                "frontcanards",
                "frontfenders",
                "headlights",
                "rearbumpers",
                "rearcanards",
                "rearfenders",
                "sideskirts",
                "taillights",
                "tirebombing",
                "trunklid",
                "wingmirror",
            ]
            .map(|name| format!("gameplay/progression/messages/unlockmessages/{name}")),
        )
        .collect();
    let delivery = index.unlock_delivery(&selected).unwrap();
    let id = |definition: &[u8; 16]| {
        delivery
            .parts
            .iter()
            .find(|p| p.definition == *definition)
            .map(|p| p.id)
    };
    for row in &rows {
        let part = id(&row.definition).unwrap_or_else(|| panic!("{row:?}"));
        let hashes: Vec<_> = delivery
            .notifications
            .iter()
            .filter(|n| {
                matches!(&n.trigger, crate::messages::unlocks::Trigger::Part { include, ids }
                    if ids.contains(&part) == *include)
            })
            .map(|n| n.hash)
            .collect();
        assert!(!hashes.is_empty(), "{row:?}");
    }
    // Obj01 (exhaust manifold) and Obj02 (intake manifold) of build01.
    let part = |objective| {
        rows.iter()
            .find(|r| r.objective == objective)
            .and_then(|r| id(&r.definition))
    };
    assert_eq!(part(2_320_741_721_389_474_841), Some(0x401c_0c8e));
    assert_eq!(part(2_879_990_053_341_782_397), Some(0x24e3_0274));
}

// Spec: STY-B02-012
/// Installed content (gated on `AFTERHOURS_GAME_DIR`): build02's `Obj03 Time
/// Trial` (Tanel's Leap) grants the intake manifold 918f58f9..., which the
/// item document offers for 1,520 (sell 988): the official flow 21 offer of
/// row 49656.
#[test]
fn installed_tanels_leap_grants_the_intake_manifold_for_1520() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index =
        crate::assets::AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default())
            .unwrap();
    let stable = index.identity.progression.ports["stable_id"];
    let rows = story_unlocks(&mut index.assets, &super::super::STORY_CHAPTERS, stable).unwrap();
    let tt042: Vec<_> = rows
        .iter()
        .filter(|r| r.objective == 2_872_098_137_033_055_154)
        .collect();
    assert_eq!(tt042.len(), 1, "{rows:?}");
    assert!(
        tt042[0].chapter.ends_with("/build02"),
        "{}",
        tt042[0].chapter
    );
    let guid = "918f58f9a6b08c585faf8041195743ed";
    assert_eq!(nfs_frostbite::hex(&tt042[0].definition), guid);
    let document: serde_json::Value =
        serde_json::from_slice(&super::super::build(&mut index.assets, stable).unwrap()).unwrap();
    let definition = document["definitions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["guid"] == guid)
        .unwrap();
    assert_eq!(definition["class"], "IntakeManifoldItemData");
    assert_eq!(definition["buy_price"], 1520);
    assert_eq!(definition["sell_price"], 988);
    assert!(
        document["purchase_offers"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!(guid))
    );
}
