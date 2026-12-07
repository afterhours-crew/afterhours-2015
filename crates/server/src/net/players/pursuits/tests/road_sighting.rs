// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_world::scoring::road_network::{Direction, Network, Segment};
use nfs_world::sequences::Owner;
use std::sync::Arc;

const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/police/watching-for-a-driving-offence.feature"
));

fn straight_lane() -> Network {
    use nfs_world::road_distance::{self, GRID_SIZE, Lane, Spline};
    let controls = [0.0, 30.0, 60.0, 90.0].map(|z| [0.0, 0.0, z]);
    let points = vec![controls[0], controls[3]];
    let mut grid = vec![vec![Vec::new(); GRID_SIZE]; GRID_SIZE];
    grid[100][100].push(0);
    let locator = road_distance::Network::new(
        2,
        vec![Lane {
            start: 0,
            end: 1,
            segments: vec![0],
            layer: 1,
        }],
        vec![Spline {
            controls,
            coefficients: [controls[0], controls[3], [0.0; 3], [0.0; 3]],
            points: points.clone(),
            end_times: vec![1.0],
            end_distances: vec![90.0],
        }],
        grid,
    )
    .unwrap();
    Network::new(vec![Segment {
        speed_limit_mph: 70,
        width: 10.0,
        direction: Direction::Forward,
        points,
    }])
    .unwrap()
    .with_locator(Arc::new(locator))
    .unwrap()
}

fn pose(listener: &mut PlayerListener, car: u16, at: u64, x: f32, mph: f32) {
    use nfs_world::replication::vehicle::{SparseVector, Vector};
    let mut sample = listener
        .players
        .vehicle_physics(HOST_SELECTOR as u8, 100, car)
        .unwrap();
    sample.position = Vector::from_position([x, 0.0, 0.0], [0.0; 3], 7).unwrap();
    sample.velocity = SparseVector::from_vector(
        [
            0.0,
            0.0,
            mph / nfs_world::scoring::road::METRES_PER_SECOND_TO_MPH,
        ],
        5,
    )
    .unwrap();
    listener
        .players
        .set_vehicle_physics(HOST_SELECTOR as u8, 100, car, sample)
        .unwrap();
    listener.players.record_pose(car, at).unwrap();
}

pub(super) fn driver_on_lane(
    listener: &mut PlayerListener,
    participant: u16,
    mph: f32,
) -> (u16, Arc<Network>) {
    let owner = Owner {
        connection: HOST_SELECTOR as u8,
        persona: 100,
        participant,
    };
    let car = crate::net::players::crashing::tests::car(listener, owner);
    listener.world_cars.insert(car, (participant, true));
    crate::net::players::events::tests::enter_free_roam(listener, participant);
    let road = Arc::new(straight_lane());
    listener.scoring = Some(Arc::new(
        crate::scoring::tests::content().with_road(road.clone()),
    ));
    pose(listener, car, 19000, 0.0, mph);
    (car, road)
}

// Executes: PUR-OFF-ROAD-005
// Spec: PUR-OFF-ROAD-005
#[test]
fn executes_pur_off_road_005() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-OFF-ROAD-005",
        &[
            "Given an officer is watching a driver travelling at 100 mph",
            "When the road map is unavailable",
            "Then speed alone never starts a pursuit",
        ],
        || {
            let (mut listener, _, pursued, cops) = hosted(1);
            driver_on_lane(&mut listener, pursued, 100.0);
            listener.scoring = None;
            assert!(
                listener
                    .ai_focus()
                    .unwrap()
                    .iter()
                    .any(|f| f.id == pursued && f.velocity[2] > 40.0)
            );
            sighting(&mut listener, 20_000, cops[0], pursued);
            for ms in (20_000..=20_400).step_by(50) {
                listener.advance_pursuit(ms).unwrap();
            }
            assert!(listener.pursuit.session.is_none());
            assert!(plb(&listener, pursued).is_some());
        },
    );
}

// Executes: PUR-OFF-ROAD-004
// Spec: PUR-OFF-ROAD-004
#[test]
fn executes_pur_off_road_004() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-OFF-ROAD-004",
        &[
            "Given police have watched a driver travel at 80 mph on a known road for seven speed checks",
            "When one check finds no lane near the driver",
            "When the next check finds the driver back on the road at the same speed",
            "Then the unrecognised stretch adds no speeding fine",
            "Then police count the earlier speeding and start a pursuit when the driver returns",
        ],
        || {
            let (mut listener, _, pursued, cops) = hosted(1);
            let (car, road) = driver_on_lane(&mut listener, pursued, 80.0);
            sighting(&mut listener, 20_000, cops[0], pursued);
            for ms in (20_000..=20_200).step_by(50) {
                listener.advance_pursuit(ms).unwrap();
                assert!(listener.pursuit.session.is_none());
            }
            // The road query reads the keyframed position one walk behind.
            pose(&mut listener, car, 20_200, 900.0, 80.0);
            pose(&mut listener, car, 20_232, 0.0, 80.0);
            let sampled = |l: &PlayerListener, walk| {
                crate::net::players::scoring::walk_road(&l.players, car, walk, &road)
                    .unwrap()
                    .1
            };
            assert!(sampled(&listener, 607).is_none());
            listener.advance_pursuit(20_250).unwrap();
            assert!(listener.pursuit.session.is_none());
            assert!(sampled(&listener, 608).is_some());
            listener.advance_pursuit(20_267).unwrap();
            let pursuit = session(&listener).pursuit();
            assert_eq!(
                pursuit.created(),
                crate::net::players::scoring::walk_ms(608) / 1000.0
            );
            assert_eq!(pursuit.total_fine(), 50);
        },
    );
}

// Executes: PUR-TRG-SEE-006
// Spec: PUR-TRG-SEE-006
#[test]
fn executes_pur_trg_see_006() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-TRG-SEE-006",
        &[
            "Given nobody is watching the driver and one police car has crashed",
            "When the crashed officer reports seeing the driver",
            "Then the driver remains unwatched",
            "When another officer spots the same driver",
            "Then that officer starts watching the driver",
        ],
        || {
            use crate::traffic_content::population::{Input, tests::focus};
            let (mut listener, traffic, pursued, cops) = hosted(2);
            // Roll the actual police car onto its roof and let the scene's
            // detector reach the installed crash time before either cop reports.
            let population = listener.traffic_population.as_mut().unwrap();
            let key = population.cop_key(cops[0]).unwrap();
            let mut car = listener
                .players
                .ai_vehicle_physics(HOST_SELECTOR as u8, 100, key)
                .unwrap();
            car.rotation = nfs_world::replication::vehicle::Quaternion14::from_quaternion([
                0.0, 0.0, 1.0, 0.0,
            ])
            .unwrap();
            listener
                .players
                .set_ai_vehicle_physics(HOST_SELECTOR as u8, 100, key, car)
                .unwrap();
            population
                .advance(
                    &mut listener.players,
                    HOST_SELECTOR as u8,
                    100,
                    &traffic,
                    Input {
                        now: 0,
                        focus: &[focus()],
                        random: [0; 2],
                    },
                )
                .unwrap();
            assert!(
                population
                    .cop_ups()
                    .iter()
                    .any(|(cop, up)| *cop == cops[0] && up[1] < -0.99)
            );
            for ms in (0..=1_000).step_by(50) {
                listener.advance_pursuit(ms).unwrap();
            }
            sighting(&mut listener, 1_025, cops[0], pursued);
            listener.advance_pursuit(1_050).unwrap();
            assert!(plb(&listener, pursued).is_none());
            assert!(
                listener.pursuit.racers.get(&pursued).is_none_or(|r| r
                    .tracker
                    .seen()
                    .next()
                    .is_none())
            );
            sighting(&mut listener, 1_061, cops[1], pursued);
            listener.advance_pursuit(1_100).unwrap();
            assert!(plb(&listener, pursued).is_some());
            assert_eq!(
                listener.pursuit.racers[&pursued]
                    .tracker
                    .seen()
                    .collect::<Vec<_>>(),
                [Some(cops[1])]
            );
        },
    );
}

// Executes: PUR-TRG-TRG-010
// Spec: PUR-TRG-TRG-010
#[test]
fn executes_pur_trg_trg_010() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-TRG-TRG-010",
        &[
            "Given two officers have spotted the same driver",
            "When the driver commits an offence that starts a pursuit",
            "Then the pursuit announcement names the driver, the first officer who spotted them and the offence",
            "Then further sightings and offences in that pursuit leave it as the only start announcement",
        ],
        || {
            for offence in [Action::CopSmash, Action::Speeding] {
                let (mut listener, _, pursued, cops) = hosted(2);
                let scene = listener.players.objects().scene(COPS_SCENE).unwrap();
                if offence == Action::Speeding {
                    driver_on_lane(&mut listener, pursued, 80.0);
                }
                sighting(&mut listener, 20_000, cops[1], pursued);
                sighting(&mut listener, 20_000, cops[0], pursued);
                listener.advance_pursuit(20_000).unwrap();
                if offence == Action::CopSmash {
                    trigger(&mut listener, 20_050, cops[1], pursued);
                }
                for ms in (20_050..=20_400).step_by(50) {
                    listener.advance_pursuit(ms).unwrap();
                }
                let mode = listener.pursuit.session.as_ref().unwrap().1.ids[&Ghost::Mode];
                // A later offence and sighting never reannounce the pursuit.
                trigger(&mut listener, 20_450, cops[0], pursued);
                listener.advance_pursuit(20_450).unwrap();

                let mut created = false;
                let mut notifications = Vec::new();
                for (section, calls) in &listener.outbound.entries {
                    created |= section
                        .records
                        .iter()
                        .any(|r| r.id == mode && r.initial.is_some());
                    for call in calls.iter().filter(|c| c.scene() == scene) {
                        let wire = call.encode().unwrap();
                        let e = Envelope::decode(
                            wire.span(),
                            Limits {
                                max_input_bits: 4096,
                                max_references: 32,
                                max_payload_bytes: 256,
                            },
                        )
                        .unwrap();
                        let route = e.route(RouteProfile::ClientReceive).unwrap();
                        if route.selector() != 0 || !matches!(route.method_index(), 4 | 9) {
                            continue;
                        }
                        assert!(created);
                        assert_eq!(call.objects(), e.references());
                        let args = route.arguments();
                        let offence = match route.method_index() {
                            4 => {
                                assert_eq!(args.len(), 5);
                                None
                            }
                            _ => {
                                assert_eq!(args.len(), 37);
                                Some(args.read_u32(0, 32).unwrap())
                            }
                        };
                        assert_eq!(args.read_u32(args.len() - 5, 5).unwrap(), 0);
                        notifications.push((
                            route.method_index(),
                            e.references().to_vec(),
                            offence,
                        ));
                    }
                }
                assert_eq!(
                    notifications,
                    [
                        (4, vec![scene, mode], None),
                        (9, vec![scene, pursued, cops[1]], Some(offence as u32)),
                    ]
                );
            }
        },
    );
}
