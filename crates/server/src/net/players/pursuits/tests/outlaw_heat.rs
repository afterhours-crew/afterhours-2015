// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_world::replication::{Initial, entity};

const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/police/heat-after-outlaw-chapters.feature"
));

// The persisted objectives at the five chapters' Completed outputs, in
// order. Chapter three ends in a sprint, before chapter four's third FMV.
const SAVED_FINALES: [u64; 5] = [
    2_338_785_489_129_819_202,
    2_808_749_161_719_485_658,
    2_832_379_639_473_297_432,
    2_817_542_071_030_565_708,
    2_428_399_460_969_697_708,
];

fn check_heat_range(id: &str) {
    let mut installed = crate::event_logic::installed_tests::installed()
        .expect("installed Outlaw chapters are required to run the heat scenarios");
    let mut hosting = pursuit::Hosting::prepare(&mut installed.index).unwrap();
    // The test world registers its own scene serializers for the manager.
    hosting.wire = wire::Content::new(crate::pursuit::wire::tests::ghosts()).unwrap();
    let story = std::sync::Arc::new(
        crate::progression::Content::load(&installed.generated.progression_content)
            .unwrap()
            .with_pursuit(hosting),
    );
    crate::feature_steps::run(
        FEATURE,
        id,
        || (0, None),
        |(chapters, range), kind, text| {
            if let ("Given", Some(n)) = (
                kind,
                text.strip_prefix("the driver has completed ")
                    .and_then(|s| s.strip_suffix(" Outlaw chapters")),
            ) {
                *chapters = n.parse::<usize>().unwrap();
            } else if (kind, text) == ("When", "the police start a new pursuit in free roam") {
                let (mut listener, _, pursued, cops) = hosted(1);
                listener.progression = Some(story.clone());
                listener.persistent = Some(std::sync::Arc::new(
                    crate::progression::tests::completed_view(&SAVED_FINALES[..*chapters]),
                ));
                trigger_after_smashes(&mut listener, 1000, cops[0], pursued, 1);
                listener.advance_pursuit(1050).unwrap();
                let mode = listener.pursuit.session.as_ref().expect("pursuit").1.ids[&Ghost::Mode];
                *range = listener
                    .outbound
                    .entries
                    .iter()
                    .flat_map(|(section, _)| &section.records)
                    .filter(|record| record.id == mode)
                    .find_map(|record| {
                        let Initial::Entity { fields, .. } = record.initial.as_ref()? else {
                            return None;
                        };
                        let entity::Initial::RpcCopFineTracker { snapshot, .. } = &fields[16]
                        else {
                            return None;
                        };
                        Some((snapshot.values[1], snapshot.values[2]))
                    });
            } else if let ("Then", Some(n)) = (
                kind,
                text.strip_prefix("police heat can range from zero to "),
            ) {
                assert_eq!(*range, Some((0, n.parse().unwrap())));
            } else {
                return false;
            }
            true
        },
    );
}

// Executes: PUR-HEAT-CAP-001
// Spec: PUR-HEAT-CAP-001
#[test]
#[ignore = "requires installed Outlaw chapters"]
fn executes_pur_heat_cap_001() {
    check_heat_range("PUR-HEAT-CAP-001");
}

// Executes: PUR-HEAT-CAP-002
// Spec: PUR-HEAT-CAP-002
#[test]
#[ignore = "requires installed Outlaw chapters"]
fn executes_pur_heat_cap_002() {
    check_heat_range("PUR-HEAT-CAP-002");
}
