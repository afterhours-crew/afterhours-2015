// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Installed-content checks of the Rich Presence logic. Gated on
//! `AFTERHOURS_GAME_DIR` through the shared event installation; without it
//! each test prints "skipped" and passes without asserting anything.
use super::*;
use crate::event_logic::installed_tests::installed;
use nfs_content::rich_presence::{BLUEPRINT, SCENE};

/// SyncedBool object index of each bool serializer 2..=16, in serializer
/// order (the logic's Components order).
const BOOLS: [usize; 15] = [13, 4, 7, 5, 2, 10, 9, 8, 6, 15, 16, 11, 1, 3, 12];
/// The race-group bool the official host set at the sprint's start
/// (E1026 100,088 ms) and its reporter.
const RACE_FIELD: usize = 10;
const RACE_REPORTER: usize = 18;
/// The drift-group bool set with the drift contest (E1026 1,098,694 ms).
const DRIFT_FIELD: usize = 7;
const DRIFT_REPORTER: usize = 28;

#[test]
fn the_logic_compiles_to_the_17_field_profile_in_installed_bool_order() {
    let Some(mut installed) = installed() else {
        return;
    };
    let index = &mut installed.index;
    let layout = index
        .participant_layout(SCENE, BLUEPRINT, Owner::Scene)
        .unwrap();
    let mut kinds = vec![Kind::Root, Kind::RpcReference];
    kinds.extend([Kind::BoolProperty; 15]);
    assert_eq!(
        layout.fields.iter().map(|f| f.kind).collect::<Vec<_>>(),
        kinds
    );
    // The supported build's asset; the official host created the same one
    // (E1026 ghost 369).
    assert_eq!(
        (
            layout.asset.bundle,
            layout.asset.type_id,
            layout.asset.local_index
        ),
        (1, 3404, 71)
    );
    // The channel is the gameplay scene's layer35 channel instance.
    assert!(matches!(
        layout.fields[1].channel,
        Some(nfs_content::participant_logic::Channel::Scene { content_key, .. })
            if content_key == nfs_content::assets::scene_key(SCENE)
    ));
    let reporters = index.rich_presence_reporters().unwrap();
    assert_eq!(
        reporters.iter().map(|r| r.serializer).collect::<Vec<_>>(),
        (2..=16).collect::<Vec<_>>()
    );
    assert_eq!(
        reporters.iter().map(|r| r.synced.index).collect::<Vec<_>>(),
        BOOLS
    );
    assert!(
        reporters
            .iter()
            .all(|r| r.synced.asset == BLUEPRINT && r.reporter.asset == BLUEPRINT)
    );
    let reporter = |field: usize| &reporters[field - 2];
    assert_eq!(reporter(RACE_FIELD).reporter.index, RACE_REPORTER);
    assert_eq!(reporter(DRIFT_FIELD).reporter.index, DRIFT_REPORTER);
    assert!(
        reporter(RACE_FIELD)
            .categories
            .is_disjoint(&reporter(DRIFT_FIELD).categories)
    );
    let content = Content::prepare(index).unwrap();
    assert_eq!(content.asset(), layout.asset);
    assert_eq!(content.fields().len(), 15);
}

#[test]
fn the_sprint_holds_the_race_bool_and_not_the_drift_bool() {
    let Some(mut installed) = installed() else {
        return;
    };
    let content = Content::prepare(&mut installed.index).unwrap();
    let ids = [
        "gameplay/gamemodes/sprint_race_007",
        "gameplay/gamemodes/sprint_race_007_nar",
    ];
    let prepared = installed.prepare(&ids);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    assert_eq!(prepared.contents().count(), ids.len());
    for event in prepared.contents() {
        let held = &event.event().categories;
        let set: Vec<usize> = content
            .fields()
            .iter()
            .filter(|f| !f.categories.is_disjoint(held))
            .map(|f| f.serializer)
            .collect();
        eprintln!("{}: presence fields {set:?}", event.event().game_mode_id);
        assert_eq!(set, [RACE_FIELD], "{}", event.event().game_mode_id);
    }
}

/// The prologue's intro modes hold their EventDetails categories: only the
/// first intro race reaches a presence bool (serializer 16, a race-group
/// bool of the logic); the canceller, the drives and the second race none.
/// Installed content only; no official prologue presence update is decoded.
#[test]
fn intro_modes_hold_only_their_own_presence_groups() {
    let Some(mut installed) = installed() else {
        return;
    };
    let index = &mut installed.index;
    let content = Content::prepare(index).unwrap();
    let modes: [(_, _, &[usize]); 5] = [
        (
            "gameplay/progression/intro/introracegamemode",
            Some("gameplay/progression/intro/introracespikeandamy"),
            &[16],
        ),
        (
            "gameplay/progression/intro/introracegamemode",
            Some("gameplay/progression/intro/intromeetandracemanu"),
            &[],
        ),
        (
            "gameplay/progression/intro/introdrivetoclubgamemode",
            None,
            &[],
        ),
        (
            "gameplay/progression/intro/evencancellergamemode",
            None,
            &[],
        ),
        (
            "gameplay/progression/intro/introreturntogaragegamemode",
            None,
            &[],
        ),
    ];
    for (name, launcher, expected) in modes {
        let mode = nfs_content::events::intro::extract(index, name, launcher).unwrap();
        let set: Vec<usize> = content
            .fields()
            .iter()
            .filter(|f| !f.categories.is_disjoint(&mode.categories))
            .map(|f| f.serializer)
            .collect();
        assert_eq!(set, expected, "{name} {launcher:?}");
    }
}
