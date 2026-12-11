// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::Options;
use std::path::Path;

/// build02 `Obj01 Delay` (#132), `Obj01 Msg 1` (#142), `Obj01a Upgrade car
/// HP` (#136) and `Obj01b Circuit Race` (#141).
const OBJ01_DELAY: u64 = 2_630_848_869_652_559_346;
const OBJ01_MSG_1: u64 = 2_496_260_803_692_612_195;
const OBJ01A_UPGRADE: u64 = 2_587_509_134_257_251_117;
const OBJ01B_RACE: u64 = 2_646_352_708_348_953_195;

/// Installed build02: `Obj01 Msg 1` and `Obj01a Upgrade car HP` each
/// complete on a CompareInt (B = 350) of the car's maximum power (#86,
/// #88); the 120 s timer and the race objective have no power comparison.
// Spec: STY-B02-001
#[test]
fn installed_build02_power_objectives_compare_max_hp_with_350() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index = AssetIndex::open(Path::new(&dir), &Options::default()).unwrap();
    assert_eq!(
        index
            .objective_power_gates(&BTreeSet::from([OBJ01_MSG_1, OBJ01A_UPGRADE]))
            .unwrap(),
        [
            PowerGate {
                objective: OBJ01_MSG_1,
                power: 350,
            },
            PowerGate {
                objective: OBJ01A_UPGRADE,
                power: 350,
            },
        ]
    );
    for other in [OBJ01_DELAY, OBJ01B_RACE] {
        assert!(
            index
                .objective_power_gates(&BTreeSet::from([other]))
                .is_err(),
            "{other}"
        );
    }
}
