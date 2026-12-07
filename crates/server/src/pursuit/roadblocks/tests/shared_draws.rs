// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

// Executes: PUR-RBL-ROLL-004
// Spec: PUR-RBL-ROLL-004
#[test]
fn executes_pur_rbl_roll_004() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-RBL-ROLL-004",
        &[
            "Given police leave the first roadblock site clear during an earlier pursuit",
            "Given police later block a second site in that pursuit",
            "When the next driver approaches the first site at heat 6",
            "Then police can deploy there sooner if the earlier driver was facing that site",
        ],
        || {
            let sites = content(vec![
                block(7, Kind::Static, [0., 0., 120.], AHEAD),
                block(8, Kind::Smashable, [0., 0., 620.], AHEAD),
            ]);
            let next = racer(2, [0., 0., -180.], AHEAD);
            let at_second = racer(1, [0., 0., 30.], AHEAD);
            let facing = racer(1, [0.; 3], AHEAD);
            let facing_away = racer(1, [0.; 3], [0., 0., -1.]);
            let first_deploy = |earlier: Racer| {
                let mut manager = Manager::new(sites.clone());
                assert_eq!(manager.random.state(), 0x759d_c150);
                manager.record(earlier.id, 8, earlier.position);
                assert!(manager.frame(0., &[earlier, next]).is_empty());
                assert!(manager.frame(0.5, &[earlier, next]).is_empty());
                // The first location leaves no public trace. At the second
                // location both histories publish the same deployment and fine.
                manager.record(at_second.id, 8, at_second.position);
                assert_eq!(
                    manager.frame(1., &[at_second, next]),
                    [
                        Event::State {
                            district: 0,
                            serializer: 8,
                            state: DEPLOYED
                        },
                        Event::Fine {
                            racer: 1,
                            action: Action::RoadblockDeploy,
                            entry: 1
                        },
                    ]
                );
                manager.remove_record(earlier.id);
                manager.record(next.id, 6, next.position);
                // Both drivers remain in the world. Only the second is pursued.
                for scan in 1..=30 {
                    let events = manager.frame(1. + f64::from(scan) * 0.5, &[facing, next]);
                    if events.contains(&Event::Fine {
                        racer: 2,
                        action: Action::RoadblockDeploy,
                        entry: 0,
                    }) {
                        assert!(states(&events).contains(&(7, DEPLOYED)));
                        return scan;
                    }
                }
                panic!("the second driver's roadblock never deployed")
            };
            // At heat 6 the installed Static chance is 1 − 0.6^0.1.
            // The fixed generator's 26th draw is the first below that chance.
            assert_eq!(first_deploy(facing), 24);
            assert_eq!(first_deploy(facing_away), 25);
        },
    );
}

// Executes: PUR-RBL-ROLL-005
// Spec: PUR-RBL-ROLL-005
#[test]
fn executes_pur_rbl_roll_005() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-RBL-ROLL-005",
        &[
            "Given a solo driver passes a possible roadblock at heat 4, before police can deploy that type",
            "Then the road stays clear and the driver receives no roadblock fine",
            "When the same driver enters another pursuit at heat 6 and approaches that site",
            "Then police can block the road sooner than if the driver had missed the site during the earlier chase",
        ],
        || {
            let sites = content(vec![block(7, Kind::Static, [0., 0., 300.], AHEAD)]);
            let driver = racer(1, [0.; 3], AHEAD);
            let first_deployment = |earlier: Racer| {
                let mut manager = Manager::new(sites.clone());
                manager.record(driver.id, 4, earlier.position);
                assert!(manager.frame(0., &[earlier]).is_empty());
                assert!(manager.frame(0.5, &[earlier]).is_empty());
                assert_eq!(manager.deploys(driver.id), Some(0));

                manager.remove_record(driver.id);
                assert!(manager.frame(1., &[driver]).is_empty());
                manager.record(driver.id, 6, driver.position);
                for scan in 1..=26 {
                    let events = manager.frame(1. + f64::from(scan) * 0.5, &[driver]);
                    if events.is_empty() {
                        continue;
                    }
                    assert_eq!(states(&events), [(7, DEPLOYED)]);
                    assert_eq!(fines(&events, Action::RoadblockDeploy), 1);
                    assert_eq!(manager.deploys(driver.id), Some(1));
                    return scan;
                }
                panic!("the road stayed clear for the entire second chase")
            };
            // Draw 26 is the first below the installed heat-6 Static chance.
            assert_eq!(first_deployment(driver), 25);
            assert_eq!(first_deployment(racer(1, [0., 0., -400.], AHEAD)), 26);
        },
    );
}
