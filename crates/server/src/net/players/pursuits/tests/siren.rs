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

/// The siren updates of the outbound sends from entry `from` on, decoded
/// from the wire: `(entry, car, flags, trigger)`.
fn siren_updates(
    driver: &PlayerListener,
    from: usize,
) -> Vec<(usize, u16, [Option<bool>; 2], bool)> {
    let mut out = Vec::new();
    for (n, (section, _)) in driver.outbound.entries.iter().enumerate().skip(from) {
        for record in &section.records {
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
                if let vehicle::Update::Siren { flags, trigger } = field {
                    out.push((n, record.id, flags, trigger));
                }
            }
        }
    }
    out
}

/// Drag ep2 row 41887: the activation's tick sends the mode's `[36]` and,
/// on the initiating cop's car, `Siren { flags: [Some(true), None],
/// trigger: false }`; the spotted sends before it carry no flag 0, the car
/// keeps the flag and the next tick sends no other switch. A road sighting
/// at 100 mph starts the pursuit in the 20,250 ms tick and activates it in
/// the 20,300 ms tick (`the_plbs_road_query_runs_on_the_update_walks`).
// Proposal police-siren-switch (a proposal, no spec ID yet): proposed rule, first point.
#[test]
fn the_activation_switches_the_initiating_cops_siren_on_in_its_send() {
    use nfs_world::participants::HostRpc;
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
        1,
    );
    let (_car, _network) = super::road_sighting::driver_on_lane(&mut driver, racer, 100.0);
    sighting(&mut driver, 20_000, officers[0].participant, racer);
    for _ in 0..5 {
        driver.pursuit.inputs.push((
            20_000,
            Claim::Plb {
                pursued: racer,
                selector: 1,
            },
        ));
    }
    for t in (20_000..=20_250).step_by(50) {
        driver.advance_pursuit(t).unwrap();
    }
    assert_eq!(session(&driver).state(), crate::pursuit::State::Spotted);
    assert!(
        siren_updates(&driver, 0)
            .iter()
            .all(|&(_, _, flags, _)| flags[0] != Some(true))
    );
    let mode = *driver
        .pursuit
        .session
        .as_ref()
        .unwrap()
        .1
        .ids
        .get(&Ghost::Mode)
        .unwrap();
    let before = driver.outbound.entries.len();
    driver.advance_pursuit(20_300).unwrap();
    assert_eq!(session(&driver).state(), crate::pursuit::State::Active);
    let switched = siren_updates(&driver, before);
    assert_eq!(
        switched
            .iter()
            .map(|&(_, car, flags, trigger)| (car, flags, trigger))
            .collect::<Vec<_>>(),
        [(officers[0].vehicle, [Some(true), None], false)]
    );
    let activation: Vec<usize> = driver
        .outbound
        .entries
        .iter()
        .enumerate()
        .skip(before)
        .filter(|(_, (_, calls))| {
            calls.iter().any(|c| {
                matches!(c, HostRpc::Event(f) if f.target.ghost == mode
                    && f.target.entity == 2 && f.events.as_slice() == [36])
            })
        })
        .map(|(n, _)| n)
        .collect();
    assert_eq!(activation.len(), 1);
    let Update::Vehicle { fields, .. } = &driver
        .players
        .objects()
        .get(officers[0].vehicle)
        .unwrap()
        .current
    else {
        unreachable!()
    };
    assert!(fields.iter().flatten().any(|f| matches!(
        f,
        vehicle::Update::Siren {
            flags: [Some(true), Some(false)],
            trigger: false
        }
    )));
    driver.advance_pursuit(20_350).unwrap();
    assert_eq!(siren_updates(&driver, before).len(), 1);
}
