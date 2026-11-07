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
    let Some(dir) = std::env::var_os("AFTERHOURS_GAME_DIR") else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR is not set");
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
