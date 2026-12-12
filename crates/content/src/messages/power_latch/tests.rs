// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::Options;
use std::path::Path;

const OBJ01_MSG_1: u64 = 2_496_260_803_692_612_195;
const OBJ01A_UPGRADE: u64 = 2_587_509_134_257_251_117;
const OBJ01B_RACE: u64 = 2_646_352_708_348_953_195;
/// Restrictor #122: the low-power member, then the already-powerful one.
const PAIR: [&str; 2] = [
    "gameplay/progression/messages/build_02_obj01b_pho_invite_01",
    "gameplay/progression/messages/build_02_obj01b_pho_invite_caralreadypowerful_01",
];

/// Installed build02: the already-powerful member of restrictor #122 is
/// sent on `Obj01b Circuit Race`'s activation through Bool #59, which
/// exactly the two power comparisons set (official Amy Medium flow 9 row
/// 41291, flat 906). The low-power member is not latched, and a latch read
/// with only one of the comparisons is refused.
// Spec: STY-B02-002
#[test]
fn installed_build02_already_powerful_invitation_is_latched_by_both_power_comparisons() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index = AssetIndex::open(Path::new(&dir), &Options::default()).unwrap();
    let gates = BTreeSet::from([OBJ01_MSG_1, OBJ01A_UPGRADE]);
    let latched = index.power_latched_message(PAIR, 1, &gates).unwrap();
    assert_eq!((latched.objective, latched.power), (OBJ01B_RACE, 350));
    assert_ne!(latched.hash, latched.other);
    assert!(index.power_latched_message(PAIR, 0, &gates).is_err());
    for one in [OBJ01_MSG_1, OBJ01A_UPGRADE] {
        assert!(
            index
                .power_latched_message(PAIR, 1, &BTreeSet::from([one]))
                .is_err(),
            "{one}"
        );
    }
}
