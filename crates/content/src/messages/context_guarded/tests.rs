// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::Options;
use std::path::Path;

/// dragrace01 `TravisIntro` (#17).
const TRAVIS_INTRO: u64 = 2_320_648_432_269_353_934;
const ADVICE: &str = "gameplay/progression/messages/dragracing_01_pho_advice_3";

/// Installed dragrace01 sender #19: `dragracing_01_pho_advice_3` on
/// `TravisIntro` IsActive and the drag-race context guard, normal manager.
#[test]
fn installed_dragrace01_advice_is_guarded_by_the_drag_race_context() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index = AssetIndex::open(Path::new(&dir), &Options::default()).unwrap();
    let normal = index.message_managers().unwrap().normal;
    let guarded = index
        .context_guarded_messages(&BTreeSet::from([ADVICE.to_owned()]))
        .unwrap();
    let [advice] = guarded.as_slice() else {
        panic!("one guarded sender: {guarded:?}")
    };
    assert_eq!(advice.objective, TRAVIS_INTRO);
    assert_eq!(advice.manager, normal);
    assert_eq!(advice.categories.len(), 1, "{advice:?}");
    // Flat 431 in the official catalog (spike-easy 1,702.338 s).
    let catalog = index.message_catalog().unwrap();
    assert_eq!(catalog.by_flat(431).map(|m| m.hash), Some(advice.hash));
    // An ordinary active invitation reader refuses the guarded sender.
    assert!(
        index
            .active_objective_messages(&BTreeSet::from([ADVICE.to_owned()]))
            .is_err()
    );
}
