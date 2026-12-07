// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::{Driver, InventoryRepository, feature_steps};

// Executes: LCH-RLY-002
// Spec: LCH-RLY-002
#[test]
#[ignore = "requires installed game content to run the real driving and REP rules"]
fn executes_lch_rly_002() {
    let feature =
        include_str!("../../../../../../../../specs/launcher/server-on-another-pc.feature");
    feature_steps::run(
        feature,
        "LCH-RLY-002",
        || None,
        |world, keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "the selected server's career and the local career are stored separately",
                ) => {
                    let selected = Driver::new(9_000);
                    let local = Driver::new(700);
                    assert_ne!(selected.dir, local.dir);
                    let scores = selected.scores();
                    let untouched = local.open().snapshot(local.id).unwrap();
                    *world = Some((selected, local, scores, untouched));
                }
                ("When", "the selected server processes free-roam driving that earns REP") => {
                    let (selected, _, _, _) = world.as_mut().unwrap();
                    selected.drive_to_level(2);
                }
                (
                    "Then",
                    "the server's saved REP increases and the local driver's save stays unchanged",
                ) => {
                    let (selected, local, before, untouched) = world.as_ref().unwrap();
                    assert!(selected.scores().total > before.total);
                    assert_eq!(local.open().snapshot(local.id).unwrap(), *untouched);
                }
                _ => return false,
            }
            true
        },
    );
}
