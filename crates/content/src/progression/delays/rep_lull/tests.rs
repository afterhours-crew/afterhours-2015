// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::Options;
use std::path::Path;

/// build02 `Rep lull` (#143), `Rep lull Delay` (#138) and `Obj02 Delay`
/// (#134) (research `gap-grounding/briefs/ids.out`).
const REP_LULL: u64 = 2_732_402_989_230_609_061;
const REP_LULL_DELAY: u64 = 2_749_273_244_013_949_143;
const OBJ02_DELAY: u64 = 2_391_498_941_278_400_520;

/// Installed build02: `Rep lull` completes through `repmintimelull` with
/// Int #114 (25,000) as the margin, the prefab's 180 s minimum and 1,200 s
/// timeout; its neighbouring timers are not REP lulls.
// Spec: STY-B02-004
#[test]
fn installed_build02_rep_lull_needs_more_than_25000_rep_after_180_s_or_1200_s() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index = AssetIndex::open(Path::new(&dir), &Options::default()).unwrap();
    assert_eq!(
        index
            .objective_rep_lulls(&BTreeSet::from([REP_LULL]))
            .unwrap(),
        [RepLull {
            objective: REP_LULL,
            margin: 25_000,
            minimum: Duration::from_secs(180),
            timeout: Duration::from_secs(1200),
        }]
    );
    for other in [REP_LULL_DELAY, OBJ02_DELAY] {
        assert!(
            index.objective_rep_lulls(&BTreeSet::from([other])).is_err(),
            "{other}"
        );
    }
}

/// The early rule of CompareInt #4 (`A>B`) and EventAndGate #7: strictly
/// more than the margin, and the minimum passed; the timeout is not part of
/// it (the timer completes the objective then).
// Spec: STY-B02-004
#[test]
fn a_rep_lull_completes_early_only_above_the_margin_after_the_minimum() {
    let lull = RepLull {
        objective: 1,
        margin: 25_000,
        minimum: Duration::from_secs(180),
        timeout: Duration::from_secs(1200),
    };
    let start = 208_371;
    let at = Duration::from_secs(180);
    let before = Duration::from_millis(179_999);
    assert!(!lull.early(start, start + 25_000, at));
    assert!(!lull.early(start, start + 25_000, Duration::from_secs(1199)));
    assert!(!lull.early(start, start + 25_001, before));
    assert!(lull.early(start, start + 25_001, at));
    assert!(!lull.early(start, start, at));
    assert!(!lull.early(i32::MAX, i32::MAX, at), "no overflow");
}
