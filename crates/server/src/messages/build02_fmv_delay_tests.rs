// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Build 02 after TT042 (#409 round 37): the installed `FMV Delay` runs as a
//! story timer between the TT042 objective and BuildFMV03 (the garage-movie
//! objective whose out-driving sender sends flat 804). Gated on
//! `AFTERHOURS_GAME_DIR`; without it the test returns without asserting.
//!
//! READ: the installed chapter graph (`missionchapters/build02`).
//! OBSERVED, official Amy Medium: the TT042 objective completes at 3293 s and
//! `FMV Delay` at 3323 s (telemetry); world row 52468 creates owner 253's Alive
//! state at 1,018,586 ms and row 53974 sends flat 804 at 1,048,587 ms
//! (+30,001 ms). Reviewer probe r37/build02-next/check_movie_delay.rs: with the
//! delay registered, +29,999 ms is empty, +30,000 ms due, +30,001 ms no duplicate.
//!
//! Spec: none approved; DRAFT specs/story/build-02-already-powerful-car.feature
//! and specs/story/garage-videos-of-both-chapters.feature describe the chain.
use super::*;
use nfs_content::{Options, assets::AssetIndex};
use std::{collections::BTreeSet, path::Path, time::Duration};

const CHAPTER: &str = "gameplay/progression/missionchapters/build02";
/// `Obj03 Time Trial` (TT042 narrative's objective).
const TT042_OBJECTIVE: u64 = 0x27db_be09_e1ea_9bb2;
/// BuildFMV03, the garage-movie objective (out-driving invitation flat 804).
const BUILD_FMV03: u64 = 2_382_584_366_262_562_478;

fn open() -> Option<AssetIndex> {
    let dir = nfs_content::installed_fixture::game_dir()?;
    Some(AssetIndex::open(Path::new(&dir), &Options::default()).unwrap())
}

#[test]
fn installed_build02_runs_its_fmv_delay_between_tt042_and_the_garage_movie() {
    use chapters::build02::FMV_DELAY;
    // The runtime story timers include the delay (it was missing: the active
    // objective was never dispatched).
    let run: BTreeSet<u64> = runtime_story_delays()
        .filter(|(chapter, _)| *chapter == CHAPTER)
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect();
    assert!(run.contains(&FMV_DELAY), "{run:?}");
    let Some(mut index) = open() else {
        return;
    };
    let delays = index
        .objective_delays(CHAPTER, &BTreeSet::from([FMV_DELAY]))
        .unwrap();
    assert_eq!(
        delays
            .iter()
            .map(|d| (d.objective, d.duration))
            .collect::<Vec<_>>(),
        [(FMV_DELAY, Duration::from_secs(30))]
    );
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
    // TT042's completion activates FMV Delay; FMV Delay's completion activates
    // BuildFMV03.
    assert_eq!(
        activation(FMV_DELAY),
        serde_json::json!({ "completed": TT042_OBJECTIVE })
    );
    assert_eq!(
        activation(BUILD_FMV03),
        serde_json::json!({ "completed": FMV_DELAY })
    );
}
