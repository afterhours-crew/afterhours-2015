// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

const BUILD_FMV02: u64 = 2_487_719_897_360_022_866;

/// Installed content (gated on `AFTERHOURS_GAME_DIR`; skipped without it),
/// E1288 story-save 3.5 / 6.1-m: build01's FMV invitation is sent 30 s after
/// `BuildFMV02` is active while the participant is in the Alive State; the
/// build01 composite video mission is located (it completes `BuildFMV02`,
/// with a sequence that has a fallback timer and a stop signal) and its
/// completion EventSync resolves on the main participant logic, read as a
/// topology above the executable node bound (E1288 research round 4,
/// build01 composite: entity 64 is the composite bus's 1-based networked
/// ordinal in the main root, inferred; the rule is observed on 29 chapter
/// entities, pinned below). The prologue composite keeps entity 9 (E1170).
/// The rebuilt progression catalog keeps the 258 objectives the two-win
/// save's ledger was written for.
#[test]
fn installed_fmv_invitation_build01_composite_and_catalog_resolve() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index =
        crate::assets::AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default())
            .unwrap();
    let normal = index.message_managers().unwrap().normal;
    let senders = index
        .out_driving_messages(&BTreeSet::from([
            "gameplay/progression/messages/build_01_pho_invitefmv_01".to_owned(),
        ]))
        .unwrap();
    assert_eq!(
        senders,
        [OutDriving {
            objective: BUILD_FMV02,
            seconds: 30.,
            hash: 1_646_500_844,
            manager: normal,
        }]
    );
    use crate::prologue::{composite, sequences};
    const BUILD01: &str = "gameplay/progression/missionchapters/build01";
    let located = composite::locate(&mut index, BUILD01, composite::Root::Main).unwrap();
    assert_eq!(located.objective, BUILD_FMV02);
    let fallback = sequences::timing::extract(&mut index, &located.sequence.blueprint).unwrap();
    assert!(fallback.is_some_and(|s| s.is_finite() && s > 0. && s <= 600.));
    assert!(
        !sequences::direct_stop_signals(&mut index, &located.sequence.blueprint)
            .unwrap()
            .is_empty()
    );
    let build01 = composite::extract_in(&mut index, BUILD01, composite::Root::Main).unwrap();
    assert_eq!(build01.objective, BUILD_FMV02);
    assert_eq!(
        (build01.completion.entity, build01.completion.event),
        (64, 21_758_796)
    );
    assert_eq!(build01.sequence, located.sequence);
    // The prologue's composite still resolves as before (E1170: entity 9).
    let intro =
        composite::extract(&mut index, "gameplay/progression/intro/introreturntogarage").unwrap();
    assert_ne!(intro.objective, BUILD_FMV02);
    assert_eq!(
        (intro.completion.entity, intro.completion.event),
        (9, 21_758_796)
    );
    // Both missions watch the same garage channel: the same Composite State.
    assert_eq!(build01.sequence.state, intro.sequence.state);
    // The main root's 29 chapter entities as the client addresses them on
    // the progression ghost (official E1285, MRO, E1026 and career decodes,
    // 112 of 112 entity/row pairs each): the networked-bus ordinal rule
    // that gives the composite entity 64.
    let main = index.identity.progression.main.clone();
    let topology = index.scoring_topology(&main).unwrap();
    for (entity, chapter) in [
        (2, "style01"),
        (9, "speed01"),
        (18, "style02"),
        (23, "style03"),
        (28, "style04"),
        (34, "style05"),
        (39, "speed02"),
        (44, "speed03"),
        (50, "speed04"),
        (54, "speed05"),
        (60, "speed06"),
        (63, "build01"),
        (70, "build02"),
        (78, "build03"),
        (84, "build04"),
        (89, "build05"),
        (96, "build06"),
        (103, "build07"),
        (107, "crew01"),
        (112, "crew02"),
        (119, "crew03"),
        (123, "crew04"),
        (132, "crew05"),
        (137, "outlaw01"),
        (141, "outlaw02"),
        (146, "outlaw03"),
        (149, "outlaw04"),
        (155, "outlaw05"),
        (161, "outro"),
    ] {
        let asset = format!("gameplay/progression/missionchapters/{chapter}");
        let buses: Vec<_> = topology
            .buses
            .iter()
            .zip(&topology.bus_entities)
            .filter(|(bus, _)| bus.asset == asset && bus.instances.len() == 1)
            .map(|(_, entity)| *entity)
            .collect();
        assert_eq!(buses, [Some(entity)], "{chapter}");
    }
    let catalog: serde_json::Value =
        serde_json::from_slice(&crate::progression::build(&mut index, &"00".repeat(32)).unwrap())
            .unwrap();
    let objectives: usize = catalog["restoration"]["branches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["objectives"].as_array().unwrap().len())
        .sum();
    assert_eq!(objectives, 258);
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`), E1288 research round
/// 4, synced bools: every Bool role of the main progression ghost carries
/// its node identity (format 2), and the field index of a node is its
/// position in the composition order. The pinned fields are the official
/// wire indices: TRUE after an input READ (career 1,890,726 -> 1,890,830 ms
/// field 32 and 1,893,858 -> 1,894,031 field 146; E1026 287,617 -> 287,790
/// field 147, 541,246 -> 541,394 field 286, 834,819 -> 834,992 field 148,
/// 973,043 -> 973,196 field 13, 1,810,346 -> 1,810,496 field 149; spike
/// 556,957 -> 557,128 field 33, 673,221 -> 673,329 field 34, 1,007,218 ->
/// 1,007,330 field 35; MRO 436,655 -> 436,744 field 17, 492,523 field 234,
/// 854,157 field 46, 860,490 field 235, 1,818,660 field 236, 2,025,890 field
/// 244, 2,138,622 field 47 with 49 and 50 in the same update, 2,661,024
/// field 245, 2,853,525 field 299, 3,105,324 -> 3,105,480 field 300; E994
/// 462,234 -> 462,301 field 286), restored values (MRO field 16 in the
/// creation, 233 and 298 inferred; E1285 creation update part field 38;
/// E1023 inverters 268 and 269; field 354 in E1026, E912, spike), and the
/// 394-role, 129-Bool profile of all eight official creations. build01's
/// composite `Enabled` is `#6 syncedand`: field 150, predicted (no capture
/// reached BuildFMV02; 150 is the one build01 slot no sibling sample took).
/// The modelled Bools are exactly the 108 `gameplay/syncedand` gates and
/// the 18 roles that read a saved race-leg integer (builder revision 50);
/// the other persisters, inverters and the root's own And stay unmodelled.
#[test]
fn installed_main_synced_bools_pin_the_wire_fields_and_the_build01_gate() {
    use crate::progression::{Branch, Content, conditions::Fact, entities::Identity};
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index =
        crate::assets::AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default())
            .unwrap();
    let normal = index.message_managers().unwrap().normal;
    let bytes = crate::progression::build(&mut index, &"00".repeat(32)).unwrap();
    let content = Content::from_json(&serde_json::from_slice(&bytes).unwrap()).unwrap();
    let main = content.construction.blueprint(Branch::Main).unwrap();
    assert_eq!(main.roles().len(), 394);
    assert_eq!(main.bool_fields().len(), 129);
    let chapter = |root: usize, name: &str, instance: usize| {
        vec![
            ("gameplay/progression/progression".to_owned(), root),
            (
                format!("gameplay/progression/missionchapters/{name}"),
                instance,
            ),
        ]
    };
    let node = |asset: &str, index: usize, instances| Identity {
        asset: asset.into(),
        index,
        instances,
    };
    const AND: &str = "gameplay/syncedand";
    const MUST_WIN: &str = "gameplay/progression/missionprefabs/persisterdualmustwinevent";
    const INVERTER: &str = "gameplay/progression/missionprefabs/inverter";
    let mut pinned = vec![
        (node(MUST_WIN, 1, chapter(32, "style02", 4)), 49),
        (node(MUST_WIN, 2, chapter(32, "style02", 4)), 50),
        (node(INVERTER, 1, chapter(19, "crew04", 4)), 268),
        (node(INVERTER, 1, chapter(19, "crew04", 3)), 269),
        (node("gameplay/progression/progression", 23, vec![]), 354),
    ];
    for (root, name, instance, field) in [
        (14, "style01", 6, 13),
        (14, "style01", 5, 16),
        (14, "style01", 2, 17),
        (31, "speed01", 8, 32),
        (31, "speed01", 4, 33),
        (31, "speed01", 6, 34),
        (31, "speed01", 2, 35),
        (31, "speed01", 3, 38),
        (32, "style02", 2, 46),
        (32, "style02", 1, 47),
        (17, "build01", 3, 146),
        (17, "build01", 5, 147),
        (17, "build01", 2, 148),
        (17, "build01", 4, 149),
        (22, "crew01", 1, 233),
        (22, "crew01", 2, 234),
        (22, "crew01", 3, 235),
        (22, "crew01", 4, 236),
        (6, "crew02", 5, 244),
        (6, "crew02", 6, 245),
        (2, "outlaw01", 2, 286),
        (21, "outlaw02", 3, 298),
        (21, "outlaw02", 1, 299),
        (21, "outlaw02", 2, 300),
    ] {
        pinned.push((node(AND, 1, chapter(root, name, instance)), field));
    }
    for (identity, field) in &pinned {
        assert_eq!(main.bool_field(identity), Some(*field), "{identity:?}");
    }
    // The modelled Bools are the `gameplay/syncedand` gates, all of them.
    let modelled: BTreeSet<usize> = main.bool_conditions().keys().copied().collect();
    let gates: BTreeSet<usize> = main
        .bool_fields()
        .iter()
        .filter(|(identity, _)| identity.asset == AND)
        .map(|(_, field)| *field)
        .collect();
    assert_eq!(gates.len(), 108);
    // Builder revision 50: the 18 roles that read a saved race-leg integer
    // (nine pairs, the shared gate AND NOT the leg's positive integer; r37
    // build03-compiler.json) are modelled too; every other modelled Bool is
    // a `gameplay/syncedand` gate, all of them.
    let integer_legs: BTreeSet<usize> = main
        .bool_conditions()
        .iter()
        .filter(|(_, c)| c.facts().any(|f| matches!(f, Fact::PositiveInt(_))))
        .map(|(&field, _)| field)
        .collect();
    assert_eq!(
        integer_legs,
        BTreeSet::from([
            49, 50, 60, 61, 74, 75, 85, 86, 95, 96, 109, 110, 179, 180, 217, 218, 279, 280
        ])
    );
    assert!(integer_legs.is_disjoint(&gates));
    assert_eq!(
        modelled
            .difference(&integer_legs)
            .copied()
            .collect::<BTreeSet<_>>(),
        gates
    );
    // build01 #6: the FMV invitation's read and BuildFMV02 active.
    let build01 = crate::prologue::composite::extract_in(
        &mut index,
        "gameplay/progression/missionchapters/build01",
        crate::prologue::composite::Root::Main,
    )
    .unwrap();
    let enabled = build01.enabled.unwrap();
    assert_eq!(enabled, node(AND, 1, chapter(17, "build01", 6)));
    assert_eq!(main.bool_field(&enabled), Some(150));
    let facts: BTreeSet<Fact> = main.bool_conditions()[&150].facts().collect();
    assert_eq!(
        facts,
        BTreeSet::from([
            Fact::MessageRead {
                hash: 1_646_500_844,
                manager: normal,
            },
            Fact::Active(BUILD_FMV02),
        ])
    );
    // An And of the two, exactly the out-driving sender's read (the server
    // attaches the composite only with this field; asserted above for the
    // sender: hash 1646500844 on the normal manager, objective BuildFMV02).
    for (read, active) in [(false, false), (false, true), (true, false), (true, true)] {
        let value = main.bool_conditions()[&150]
            .evaluate(|f| match f {
                Fact::MessageRead { .. } => Some(read),
                Fact::Active(_) => Some(active),
                _ => None,
            })
            .unwrap();
        assert_eq!(value, read && active);
    }
    // The prologue's composite has no synced `Enabled`.
    let intro = crate::prologue::composite::extract(
        &mut index,
        "gameplay/progression/intro/introreturntogarage",
    )
    .unwrap();
    assert!(intro.enabled.is_none());
}
