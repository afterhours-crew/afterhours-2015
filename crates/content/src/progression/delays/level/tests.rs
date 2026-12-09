// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::Options;
use std::path::Path;

/// dragrace01 `ThreadStartDelay` (#18) and `TravisIntroDelay` (#16).
const THREAD_START_DELAY: u64 = 2_767_197_630_557_661_152;
const TRAVIS_INTRO_DELAY: u64 = 2_324_061_522_921_597_822;
const CHAPTER: &str = "gameplay/progression/missionchapters/dragrace01";

/// Installed dragrace01: `ThreadStartDelay` completes 1 s after it is active
/// with the REP level at 10 or more (CompareInt #7, B = Int #10); the
/// 120 s `TravisIntroDelay` is a plain activation timer.
#[test]
fn installed_dragrace01_thread_start_delay_waits_for_rep_level_ten() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index = AssetIndex::open(Path::new(&dir), &Options::default()).unwrap();
    assert_eq!(
        index
            .objective_level_gated_delays(&BTreeSet::from([THREAD_START_DELAY]))
            .unwrap(),
        [LevelGatedDelay {
            objective: THREAD_START_DELAY,
            level: 10,
            duration: Duration::from_secs(1),
        }]
    );
    assert_eq!(
        index
            .objective_delays(CHAPTER, &BTreeSet::from([TRAVIS_INTRO_DELAY]))
            .unwrap(),
        [Delay {
            objective: TRAVIS_INTRO_DELAY,
            duration: Duration::from_secs(120),
        }]
    );
    // The plain timer reader refuses the level-gated one, and the gated
    // reader refuses the plain one.
    assert!(
        index
            .objective_delays(CHAPTER, &BTreeSet::from([THREAD_START_DELAY]))
            .is_err()
    );
    assert!(
        index
            .objective_level_gated_delays(&BTreeSet::from([TRAVIS_INTRO_DELAY]))
            .is_err()
    );
}
