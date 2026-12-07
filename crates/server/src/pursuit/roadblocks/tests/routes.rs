// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::event_ai::navigation::Navigation;
use nfs_content::events::GameMode;
use nfs_world::road_distance::{GRID_SIZE, Lane, Network, Spline};

/// One road, east to the first checkpoint and then north around a bend.
fn course() -> (Manager, Navigation, GameMode) {
    let points = [[0.; 3], [200., 0., 0.], [200., 0., 200.]];
    let splines = points
        .windows(2)
        .map(|p| Spline {
            controls: [p[0], p[0], p[1], p[1]],
            coefficients: [p[0], sub(p[1], p[0]), [0.; 3], [0.; 3]],
            points: p.to_vec(),
            end_distances: vec![200.],
            end_times: vec![1.],
        })
        .collect();
    let mut grid = vec![vec![vec![]; GRID_SIZE]; GRID_SIZE];
    for column in &mut grid[99..103] {
        for cell in &mut column[99..103] {
            *cell = vec![0, 1];
        }
    }
    let road = Network::new(
        2,
        vec![Lane {
            start: 0,
            end: 1,
            segments: vec![0, 1],
            layer: 1,
        }],
        splines,
        grid,
    )
    .unwrap();
    let mut course = crate::event_logic::tests::event().game_mode;
    course.checkpoint_points = vec![[100., 0., 0.], [200., 0., 200.]];
    course.laps = 1;
    let nav =
        Navigation::new(Arc::new(road), &course.checkpoint_points, course.laps, None).unwrap();
    let manager = Manager::new(content(vec![
        block(7, Kind::Static, [50., 0., 0.], [1., 0., 0.]),
        block(8, Kind::Static, [200., 0., 100.], AHEAD),
        block(9, Kind::Static, [150., 0., 100.], AHEAD),
    ]));
    (manager, nav, course)
}

// Spec: PUR-RBL-ROUTE-001
#[test]
fn executes_pur_rbl_route_001() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-RBL-ROUTE-001",
        &[
            "Given a race follows the road around a bend",
            "When the driver enters the race",
            "Then police reserve the roadblocks on the approach and along the course",
            "Then a roadblock off the course stays available for deployment",
        ],
        || {
            let (mut manager, nav, course) = course();
            let pursued = racer(1, [-150., 0., 0.], [1., 0., 0.]);
            manager.record(1, 10, pursued.position);
            assert_eq!(
                states(
                    &manager
                        .reserve_route(1, &nav, &course, [0.; 3], 0.)
                        .unwrap()
                ),
                [(8, RESERVED), (7, RESERVED)]
            );
            assert!(
                manager
                    .reserve_route(1, &nav, &course, [0.; 3], 0.)
                    .unwrap()
                    .is_empty()
            );
            manager.frame(0., &[pursued]);
            let deploy = manager.frame_with(0.5, &[pursued], |_, c| {
                assert_eq!(c.serializer, 9);
                true
            });
            assert_eq!(states(&deploy), [(9, DEPLOYED)]);
            assert_eq!(fines(&deploy, Action::RoadblockDeploy), 1);
        },
    );
}

// Spec: PUR-RBL-ROUTE-002
#[test]
fn executes_pur_rbl_route_002() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-RBL-ROUTE-002",
        &[
            "Given two races use the same roadblock site",
            "When the first race ends",
            "Then police still cannot deploy a roadblock there",
            "Then the site becomes available again when the second race ends",
        ],
        || {
            let (mut manager, nav, course) = course();
            let pursued = racer(1, [-150., 0., 0.], [1., 0., 0.]);
            manager.record(1, 10, pursued.position);
            manager
                .reserve_route(1, &nav, &course, [0.; 3], 0.)
                .unwrap();
            // The second racer starts at the first checkpoint and shares site 8 only.
            let start = course.checkpoint_points[0];
            assert_eq!(
                states(&manager.reserve_route(2, &nav, &course, start, 0.).unwrap()),
                [(8, RESERVED)]
            );
            assert_eq!(states(&manager.release_route(1)), [(7, REMOVED)]);
            assert_eq!(manager.state(0, 8), Some(RESERVED));
            manager.frame(0., &[pursued]);
            manager.frame_with(0.5, &[pursued], |_, c| {
                assert_ne!(c.serializer, 8);
                false
            });
            assert_eq!(states(&manager.release_route(2)), [(8, REMOVED)]);
            assert_eq!(
                states(&manager.frame_with(1., &[pursued], |_, c| c.serializer == 8)),
                [(8, DEPLOYED)]
            );
        },
    );
}

// Spec: PUR-RBL-ROUTE-003
#[test]
fn executes_pur_rbl_route_003() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-RBL-ROUTE-003",
        &[
            "Given a roadblock is deployed and a car is waiting beside it",
            "When a race starts on that road",
            "Then the roadblock stays until the 15-second clearance period has passed",
            "Then police keep the site clear for the rest of the race",
        ],
        || {
            let (mut manager, nav, course) = course();
            let pursued = racer(1, [-150., 0., 0.], [1., 0., 0.]);
            manager.record(1, 10, pursued.position);
            manager.frame(0., &[pursued]);
            assert_eq!(
                states(&manager.frame_with(0.5, &[pursued], |_, c| c.serializer == 8)),
                [(8, DEPLOYED)]
            );
            let players = [pursued, racer(2, [200., 0., 75.], AHEAD)];
            assert_eq!(
                states(
                    &manager
                        .reserve_route(1, &nav, &course, [0.; 3], 1.)
                        .unwrap()
                ),
                [(7, RESERVED)]
            );
            for t in quarters(1., 16.) {
                assert!(manager.frame_with(t, &players, |_, _| false).is_empty());
                assert_eq!(manager.state(0, 8), Some(DEPLOYED));
            }
            assert_eq!(
                states(&manager.frame_with(16.25, &players, |_, _| false)),
                [(8, RESERVED)]
            );
            manager.frame_with(17., &[pursued], |_, c| {
                assert_ne!(c.serializer, 8);
                false
            });
            assert_eq!(manager.state(0, 8), Some(RESERVED));
        },
    );
}

#[test]
fn installed_time_trial_027_reserves_the_eight_recorded_sites() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let entry = index
        .event_roster()
        .unwrap()
        .into_iter()
        .find(|e| e.id == "gameplay/gamemodes/time_trial_027")
        .unwrap();
    let mut request = crate::event_logic::request::sprint_race_007();
    request.scene = entry.scene;
    request.game_mode = entry.game_mode;
    request.game_mode_id = entry.id;
    let resolved = index.event_request(&request).unwrap();
    let course = index.event(&resolved).unwrap().game_mode;
    let nav = Navigation::new(
        Arc::new(index.road_distance().unwrap()),
        &course.checkpoint_points,
        course.laps,
        None,
    )
    .unwrap();
    let mut manager = Manager::new(Arc::new(index.roadblocks().unwrap()));
    let changes = manager
        .reserve_route(7, &nav, &course, course.checkpoint_points[0], 0.)
        .unwrap();
    let mut selectors = Vec::new();
    for change in changes {
        let Event::State {
            district: 2,
            serializer,
            state: RESERVED,
        } = change
        else {
            panic!("{change:?}")
        };
        selectors.push(serializer - 1);
    }
    assert_eq!(selectors, [112, 27, 75, 86, 9, 55, 53, 84]);
}
