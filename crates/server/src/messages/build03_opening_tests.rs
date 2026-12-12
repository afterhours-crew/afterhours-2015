// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Build 03's opening (#409 round 37): after the Build 02 garage movie the
//! installed 120 s `Obj01_Delay` activates `Obj01_Gymkhana` (invitation 444),
//! whose first place in the narrative Gymkhana 022 activates the 10 s
//! `Obj03_Delay`, then the combined objective (invitation 309). Gated on
//! `AFTERHOURS_GAME_DIR` after the runtime-list checks.
//!
//! READ: the installed chapter graph (`missionchapters/build03`).
//! OBSERVED, official Amy Medium (`r37/build02-next/check_build03_opening.py`):
//! BuildFMV03 3655 s, `Obj01_Delay` 3775 s with flat 444 (flow 21 row 73949),
//! the ordinary gymkhana_022 first place at 3884 s with the objective still
//! active, the narrative first place at 4058 s with `Obj01_Gymkhana` 4057 s,
//! `Obj03_Delay` 4067 s with flat 309 (row 88902).
//!
//! Spec: DRAFT specs/story/build-03-gymkhana.feature (STY-B03-001..003).
use super::*;
use chapters::build03::{
    FMV_DELAY, OBJ01_DELAY, OBJ01_EVENT, OBJ01_GYMKHANA, OBJ01_INVITATION, OBJ03, OBJ03_DELAY,
    OBJ03_INVITATION,
};
use nfs_content::{Options, assets::AssetIndex};
use std::{collections::BTreeSet, path::Path, time::Duration};

const CHAPTER: &str = "gameplay/progression/missionchapters/build03";
/// BuildFMV03, build02's garage-movie objective (official telemetry 3655 s).
const BUILD_FMV03: u64 = 2_382_584_366_262_562_478;
/// The narrative Gymkhana's story category (only `gymkhana_022_nar`).
const GYMKHANA_CATEGORY: u32 = 4_048_558_491;

fn open() -> Option<AssetIndex> {
    let dir = nfs_content::installed_fixture::game_dir()?;
    Some(AssetIndex::open(Path::new(&dir), &Options::default()).unwrap())
}

// Spec: STY-B03-001
// Spec: STY-B03-003
#[test]
pub(crate) fn installed_build03_runs_its_opening_and_follow_up_timers() {
    // The runtime story timers run both delays (they were missing: Build 03
    // never sent 444 after the garage movie), and since lane dualrace the
    // 120 s `FMV Delay` after the combined objective (STY-B3D-005).
    let run: BTreeSet<u64> = runtime_story_delays()
        .filter(|(chapter, _)| *chapter == CHAPTER)
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect();
    assert_eq!(run, BTreeSet::from([OBJ01_DELAY, OBJ03_DELAY, FMV_DELAY]));
    assert!(ACTIVE_INVITATIONS.contains(&OBJ01_INVITATION));
    assert!(ACTIVE_INVITATIONS.contains(&OBJ03_INVITATION));
    let Some(mut index) = open() else {
        return;
    };
    let delays = index
        .objective_delays(
            CHAPTER,
            &BTreeSet::from([OBJ01_DELAY, OBJ03_DELAY, FMV_DELAY]),
        )
        .unwrap();
    let mut durations: Vec<_> = delays.iter().map(|d| (d.objective, d.duration)).collect();
    durations.sort_unstable();
    let mut expected = vec![
        (OBJ01_DELAY, Duration::from_secs(120)),
        (OBJ03_DELAY, Duration::from_secs(10)),
        (FMV_DELAY, Duration::from_secs(120)),
    ];
    expected.sort_unstable();
    assert_eq!(durations, expected);
    // Each invitation is sent by its objective's activation (manager 113).
    for (name, objective, hash) in [
        (OBJ01_INVITATION, OBJ01_GYMKHANA, 1_432_086_447),
        (OBJ03_INVITATION, OBJ03, 20_158_078),
    ] {
        let invitations = index
            .active_objective_messages(&BTreeSet::from([name.to_owned()]))
            .unwrap();
        let [invite] = invitations.as_slice() else {
            panic!("{name}: {invitations:?}");
        };
        assert_eq!(
            (invite.objective, invite.manager, invite.hash),
            (objective, 113, hash),
            "{name}"
        );
    }
    let catalog: serde_json::Value = serde_json::from_slice(
        &nfs_content::progression::build(&mut index, &"00".repeat(32)).unwrap(),
    )
    .unwrap();
    let activation = |id: u64| {
        catalog["restoration"]["branches"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|b| b["objectives"].as_array().unwrap())
            .find(|o| o["id"] == id)
            .map(|o| o["active"].clone())
            .unwrap()
    };
    // The chain: BuildFMV03 (build02's garage movie) -> Obj01_Delay ->
    // Obj01_Gymkhana -> Obj03_Delay -> Obj03. The first link crosses from
    // build02 into build03 (official telemetry BuildFMV03 3655 s ->
    // Obj01_Delay 3775 s).
    assert_eq!(
        activation(OBJ01_DELAY),
        serde_json::json!({ "completed": BUILD_FMV03 })
    );
    assert_eq!(
        activation(OBJ01_GYMKHANA),
        serde_json::json!({ "completed": OBJ01_DELAY })
    );
    assert_eq!(
        activation(OBJ03_DELAY),
        serde_json::json!({ "completed": OBJ01_GYMKHANA })
    );
    assert_eq!(
        activation(OBJ03),
        serde_json::json!({ "completed": OBJ03_DELAY })
    );
}

// Spec: STY-B03-002
#[test]
pub(crate) fn installed_build03_gymkhana_completes_only_on_the_narrative_first_place() {
    use crate::event_logic::request::OPENING_STORY_EVENTS;
    // The narrative Gymkhana is offered as Obj01_Gymkhana's story event.
    assert!(OPENING_STORY_EVENTS.contains(&(OBJ01_EVENT, OBJ01_GYMKHANA)));
    assert!(
        !OPENING_STORY_EVENTS
            .iter()
            .any(|(event, _)| *event == "gameplay/gamemodes/gymkhana_022")
    );
    let Some(mut index) = open() else {
        return;
    };
    let rules = index
        .objective_results(&BTreeSet::from([OBJ01_GYMKHANA]))
        .unwrap();
    let [rule] = rules.as_slice() else {
        panic!("{rules:?}");
    };
    // Only the narrative event's category reports to it.
    assert_eq!(rule.categories, BTreeSet::from([GYMKHANA_CATEGORY]));
    let requirement = rule.requirement.as_ref().unwrap();
    assert_eq!(
        requirement.tag,
        "gameplay/scoring/scoretags/positionscoretag"
    );
    assert_eq!(
        requirement.any,
        [(nfs_content::progression::results::Compare::Equal, 1)]
    );
    assert!(requirement.accepts(1));
    assert!(!requirement.accepts(2));
    // Enabled only while the objective is active and its invitation (flat
    // 444, hash 1432086447) has been read.
    use nfs_content::progression::conditions::Fact;
    let facts: Vec<Fact> = rule.enabled.facts().collect();
    assert!(facts.contains(&Fact::Active(OBJ01_GYMKHANA)), "{facts:?}");
    assert!(
        facts.iter().any(|f| matches!(
            f,
            Fact::MessageRead {
                hash: 1_432_086_447,
                ..
            }
        )),
        "{facts:?}"
    );
}
