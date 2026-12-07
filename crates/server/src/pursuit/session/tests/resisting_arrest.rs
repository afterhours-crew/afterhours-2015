// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

// Executes: PUR-BST-RES-004
// Spec: PUR-BST-RES-004
#[test]
fn executes_pur_bst_res_004() {
    crate::feature_steps::example(
        include_str!("../../../../../../specs/police/resisting-arrest.feature"),
        "PUR-BST-RES-004",
        &[
            "Given the police fill the arrest meter past halfway before the driver pulls away",
            "When the police try again while the meter is draining and the driver pulls away before it reaches halfway again",
            "Then the meter empties without a resisting-arrest fine or notification",
        ],
        || {
            let (mut session, _) =
                start(401, 9, range(0, 4), &[], Some(Activation::IgnoredSurrender));
            let initial_fine = session.pursuit().total_fine();
            let mut walk = 0;
            let mut events = Vec::new();
            let mut offences = Vec::new();
            // At rest next to the cop the meter fills at 25% per second.
            // Pulling away drains it at 50% per second.
            for (walks, distance, expected) in
                [(72, 2., 0.6), (24, 30., 0.2), (12, 2., 0.3), (30, 30., 0.)]
            {
                session.set_walk_inputs(WalkInputs {
                    prompt: None,
                    bust: Some((
                        0.,
                        vec![bust::Cop {
                            id: 9,
                            speed: 0.,
                            distance_squared: distance * distance,
                        }],
                        1000,
                    )),
                });
                for _ in 0..walks {
                    walk += 1;
                    let now = f64::from(walk) / 30.;
                    let frame = session
                        .tick_walks(now, &[now], &[], &[], &mut |_, action| {
                            offences.push(action);
                            true
                        })
                        .unwrap();
                    events.extend(frame.carriers.into_iter().map(|(_, c)| c));
                }
                assert!((session.meter.value() - expected).abs() < 0.00001);
            }
            assert_eq!(
                events
                    .iter()
                    .filter(|c| **c == logic(Ghost::Mode, 1, &[16]))
                    .count(),
                2
            );
            assert!(events.contains(&logic(Ghost::Mode, 1, &[17])));
            assert!(!offences.contains(&Action::ResistedArrest));
            assert_eq!(session.pursuit().total_fine(), initial_fine);
            assert!(!events.contains(&logic(Ghost::Mode, 2, &[36])));
        },
    );
}
