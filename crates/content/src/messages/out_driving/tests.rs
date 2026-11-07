// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

const BUILD_FMV02: u64 = 2_487_719_897_360_022_866;

/// Installed content (gated on `AFTERHOURS_GAME_DIR`; skipped without it),
/// E1288 story-save 3.5 / 6.1-m: build01's FMV invitation is sent 30 s after
/// `BuildFMV02` is active while the participant is in the Alive State; the
/// build01 composite video mission is located (it completes `BuildFMV02`,
/// with a sequence that has a fallback timer and a stop signal), but its
/// completion EventSync cannot be resolved: the main participant logic's
/// scoring composition exceeds the 4096 event-node bound. That is the
/// "cannot be prepared" case in which the invitation stays withheld (5.7.5).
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
    let error = composite::extract_in(&mut index, BUILD01, composite::Root::Main).unwrap_err();
    assert!(
        format!("{error:?}").contains("event node bound"),
        "{error:?}"
    );
    // The prologue's composite still resolves as before.
    let intro =
        composite::extract(&mut index, "gameplay/progression/intro/introreturntogarage").unwrap();
    assert_ne!(intro.objective, BUILD_FMV02);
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
