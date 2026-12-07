// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::traffic_content::population::tests::fill;
use nfs_world::replication::{Kind, Record, Update, vehicle};

const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/police/police-siren-warnings.feature"
));

// Executes: PUR-TRG-SIR-001
// Spec: PUR-TRG-SIR-001
#[test]
fn executes_pur_trg_sir_001() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-TRG-SIR-001",
        &[
            "Given two officers see the driver and neither is in pursuit",
            "When the driver collides with another vehicle",
            "Then the first officer sounds one short siren warning",
            "Then the second officer stays quiet and no pursuit starts",
        ],
        || {
            let (mut driver, mut content, racer, _) = hosted(0);
            let definition = content.vehicles.values_mut().next().unwrap();
            let mut kinds = definition.profile.kinds().to_vec();
            kinds.push(vehicle::Kind::Siren);
            definition.profile = vehicle::Profile::new(kinds).unwrap();
            let officers = fill(
                driver.traffic_population.as_mut().unwrap(),
                &mut driver.players,
                &content,
                HOST_SELECTOR as u8,
                100,
                2,
            );
            // The officer who sees the driver first has the higher participant number.
            for car in officers.iter().rev() {
                sighting(&mut driver, 1000, car.participant, racer);
            }
            // The collision and a near miss both qualify in one update. The
            // repeat collision in the next update is still inside its limit.
            for (at, selectors) in [(1050, &[8, 2][..]), (1100, &[8][..])] {
                for &selector in selectors {
                    driver.pursuit.inputs.push((
                        at,
                        Claim::Plb {
                            pursued: racer,
                            selector,
                        },
                    ));
                }
                driver.advance_pursuit(at).unwrap();
            }
            let mut warnings = Vec::new();
            for record in driver.outbound.entries.iter().flat_map(|(s, _)| &s.records) {
                let Update::Vehicle { binding, .. } = &record.update else {
                    continue;
                };
                let encoded = record.encode().unwrap();
                let read = Record::decode_context(
                    encoded.span(),
                    Some(Kind::Entity),
                    None,
                    None,
                    None,
                    Some(binding),
                )
                .unwrap();
                let Update::Vehicle { fields, .. } = read.record.update else {
                    unreachable!()
                };
                for field in fields.into_iter().flatten() {
                    if let vehicle::Update::Siren {
                        flags,
                        trigger: true,
                    } = field
                    {
                        assert_eq!(flags, [None; 2]);
                        warnings.push(record.id);
                    }
                }
            }
            assert_eq!(warnings, [officers[1].vehicle]);
            assert!(driver.pursuit.session.is_none());
            let Update::Vehicle { fields, .. } = &driver
                .players
                .objects()
                .get(officers[1].vehicle)
                .unwrap()
                .current
            else {
                unreachable!()
            };
            assert!(
                !fields
                    .iter()
                    .flatten()
                    .any(|f| matches!(f, vehicle::Update::Siren { trigger: true, .. }))
            );
        },
    );
}

// Executes: PUR-TRG-SIR-002
// Spec: PUR-TRG-SIR-002
#[test]
fn executes_pur_trg_sir_002() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-TRG-SIR-002",
        &[
            "Given an officer is watching the driver",
            "When the police record the driver obeying the speed limit",
            "Then the officer stays quiet and no pursuit starts",
        ],
        || {
            let (mut driver, _, racer, cops) = hosted(1);
            sighting(&mut driver, 1000, cops[0], racer);
            driver.advance_pursuit(1050).unwrap();
            let tracker = &mut driver.pursuit.racers.get_mut(&racer).unwrap().tracker;
            assert!(
                tracker
                    .offence(1.1, Action::ObeyingSpeedLimit, 0)
                    .is_empty()
            );
            assert!(!tracker.in_pursuit());
            // The fine was accepted and remembered even though the officer stayed quiet.
            let events = tracker.offence(1.2, Action::CopSmash, 0);
            assert!(matches!(&events[..], [Tracked::Start { remembered, .. }]
            if remembered == &[(Action::ObeyingSpeedLimit, 0), (Action::CopSmash, 0)]));
        },
    );
}
