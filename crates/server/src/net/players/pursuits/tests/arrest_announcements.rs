// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::traffic_content::population::tests::place_cop;
use nfs_protocol::world::rpc::{Envelope, Limits, RouteProfile};
use nfs_world::participants::HostRpc;

const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/police/arrest-announcements.feature"
));

fn arrest() -> (PlayerListener, Vec<u16>, u16) {
    // The third officer from this fixture stays off the pursuit at one metre.
    let (mut listener, racer, cops, mode) = distance::chase();
    sighting(&mut listener, 1050, cops[1], racer);
    listener.advance_pursuit(1050).unwrap();
    let population = listener.traffic_population.as_mut().unwrap();
    place_cop(population, cops[0], [3., 4., 12.]);
    place_cop(population, cops[1], [6., 0., 0.]);
    (listener, cops, mode)
}

fn speakers(listener: &PlayerListener, mode: u16, selector: u16) -> Vec<u16> {
    let mut speakers = Vec::new();
    for call in listener
        .outbound
        .entries
        .iter()
        .flat_map(|(_, calls)| calls)
    {
        let HostRpc::GameMode(call) = call else {
            continue;
        };
        if call.target != mode || call.selector != selector {
            continue;
        }
        let bits = call.encode().unwrap();
        let envelope = Envelope::decode(
            bits.span(),
            Limits {
                max_input_bits: 4096,
                max_references: 8,
                max_payload_bytes: 64,
            },
        )
        .unwrap();
        let route = envelope.route(RouteProfile::ClientReceive).unwrap();
        assert_eq!((route.selector(), route.method_index()), (selector, 0));
        assert_eq!(route.arguments().len(), 5);
        assert_eq!(route.arguments().read_u32(0, 5).unwrap(), 0);
        let [target, speaker] = envelope.references() else {
            panic!("expected the pursuit and one officer")
        };
        assert_eq!(*target, mode);
        speakers.push(*speaker);
    }
    speakers
}

// Executes: PUR-HUD-LHE-004
// Spec: PUR-HUD-LHE-004
#[test]
fn executes_pur_hud_lhe_004() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-LHE-004",
        &[
            "Given two officers are pursuing a stationary racer and an idle patrol is closer than either",
            "When the arrest meter rises past 60 percent",
            "Then the racer hears one warning from the closer pursuing officer",
            "Then the warning can sound again if the meter falls below 60 percent and rises past it again",
        ],
        || {
            let (mut listener, cops, mode) = arrest();
            let mut previous = 0.;
            let mut warnings = Vec::new();
            for walk in 33..=165 {
                // Let the meter drain past the warning point before the officers return.
                if walk == 105 || walk == 120 {
                    let population = listener.traffic_population.as_mut().unwrap();
                    let (first, second) = if walk == 105 { (35., 36.) } else { (4., 9.) };
                    place_cop(population, cops[0], [first, 0., 0.]);
                    place_cop(population, cops[1], [second, 0., 0.]);
                }
                publish_walk(&mut listener, walk);
                let value = listener
                    .outbound
                    .entries
                    .iter()
                    .flat_map(|(section, _)| gauge_readings(section, mode, 2))
                    .last()
                    .unwrap_or(previous);
                let heard = speakers(&listener, mode, 6);
                if previous <= 0.6 && value > 0.6 {
                    let expected = if warnings.is_empty() {
                        cops[1]
                    } else {
                        cops[0]
                    };
                    assert_eq!(heard, [expected], "warning at {value}");
                    warnings.push(expected);
                } else {
                    assert!(heard.is_empty(), "unexpected warning at {value}");
                }
                previous = value;
            }
            assert_eq!(warnings, [cops[1], cops[0]]);
        },
    );
}

// Executes: PUR-HUD-LHE-005
// Spec: PUR-HUD-LHE-005
#[test]
fn executes_pur_hud_lhe_005() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-LHE-005",
        &[
            "Given two officers are arresting the racer",
            "When the arrest meter fills",
            "Then the racer hears the closest pursuing officer announce the bust as the arrest completes",
            "Then the announcement plays once",
        ],
        || {
            let (mut listener, cops, mode) = arrest();
            let mut busts = 0;
            for walk in 33..=165 {
                publish_walk(&mut listener, walk);
                let outcome = listener
                    .outbound
                    .entries
                    .iter()
                    .flat_map(|(_, calls)| calls)
                    .any(|call| {
                        matches!(call, HostRpc::Event(f) if f.target.ghost == mode
                        && f.target.entity == 5 && f.events.as_slice() == [1])
                    });
                let heard = speakers(&listener, mode, 2);
                if outcome {
                    assert_eq!(heard, [cops[1]], "announcement on the bust update");
                    busts += 1;
                } else {
                    assert!(heard.is_empty());
                }
            }
            assert_eq!(busts, 1);
        },
    );
}

#[test]
fn the_nearest_officer_wins_before_membership_order_breaks_an_exact_tie() {
    for height in [0., 0.0014] {
        let (mut listener, cops, mode) = arrest();
        let population = listener.traffic_population.as_mut().unwrap();
        let input: Vec<_> = population
            .cop_motions()
            .into_iter()
            .map(|(cop, ..)| cop)
            .filter(|cop| cops[..2].contains(cop))
            .collect();
        let [first, second] = input.as_slice() else {
            panic!("two pursuing cars")
        };
        // Both distances round to 5 m as f32. Only zero height is an exact tie.
        place_cop(population, *first, [5., 0., 0.]);
        place_cop(population, *second, [3., 4., height]);
        assert_eq!((25.0_f32 + height * height).sqrt(), 5.);
        listener
            .pursuit
            .session
            .as_mut()
            .unwrap()
            .0
            .set_walk_order(&[*second, *first]);
        let mut heard = Vec::new();
        for walk in 33..=165 {
            publish_walk(&mut listener, walk);
            heard.extend(speakers(&listener, mode, 2));
        }
        let expected = if height == 0. { *second } else { *first };
        assert_eq!(heard, [expected]);
    }
}
