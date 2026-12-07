// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::road_distance::{GRID_SIZE, Lane, Spline};

/// A car facing +Z: transform rows 0 and 2 of the identity quaternion.
const AHEAD: Heading = Heading {
    side: [1.0, 0.0, 0.0],
    forward: [0.0, 0.0, 1.0],
};
/// The same car turned round (facing -Z).
const BEHIND: Heading = Heading {
    side: [-1.0, 0.0, 0.0],
    forward: [0.0, 0.0, -1.0],
};

fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

/// A straight Bézier lane piece from `a` to `b`, sampled at its ends and
/// middle.
fn line(a: [f32; 3], b: [f32; 3]) -> Spline {
    let d: [f32; 3] = std::array::from_fn(|k| b[k] - a[k]);
    let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    Spline {
        controls: [a, lerp(a, b, 1. / 3.), lerp(a, b, 2. / 3.), b],
        coefficients: [a, d, [0.; 3], [0.; 3]],
        points: vec![a, lerp(a, b, 0.5), b],
        end_times: vec![0.5, 1.0],
        end_distances: vec![length / 2., length],
    }
}

fn table(limit: u16, direction: Direction, spline: &Spline) -> Segment {
    Segment {
        speed_limit_mph: limit,
        width: 10.0,
        direction,
        points: spline.points.clone(),
    }
}

/// The native grid cell of a coordinate (0x14410d2e7).
fn cell(v: f32) -> usize {
    ((v as i32 + 10_000) / 100).clamp(0, 199) as usize
}

/// One lane per segment, each listed in the grid cells of its sample
/// points, with the native lane query attached.
fn network(lanes: Vec<(u16, Direction, Spline)>) -> Network {
    let mut grid = vec![vec![Vec::new(); GRID_SIZE]; GRID_SIZE];
    let mut segments = Vec::new();
    let mut splines = Vec::new();
    let mut roads = Vec::new();
    for (i, (limit, direction, spline)) in lanes.into_iter().enumerate() {
        for p in &spline.points {
            let slot: &mut Vec<usize> = &mut grid[cell(p[0])][cell(p[2])];
            if !slot.contains(&i) {
                slot.push(i);
            }
        }
        segments.push(table(limit, direction, &spline));
        splines.push(spline);
        roads.push(Lane {
            start: 2 * i,
            end: 2 * i + 1,
            segments: vec![i],
            layer: 1,
        });
    }
    let locator =
        crate::road_distance::Network::new(2 * roads.len(), roads, splines, grid).unwrap();
    Network::new(segments)
        .unwrap()
        .with_locator(Arc::new(locator))
        .unwrap()
}

fn straight(
    direction: Direction,
    limit: u16,
    z0: f32,
    z1: f32,
    x: f32,
) -> (u16, Direction, Spline) {
    (limit, direction, line([x, 100.0, z0], [x, 100.0, z1]))
}

// Spec: PUR-OFF-ROAD-002 (partly: asserts only the distance the lane search gives (unsigned, three-dimensional, 12 m past a lane's end); what the road query does at 10 m is not run.)
#[test]
fn the_lane_distance_is_unsigned_and_three_dimensional_with_the_lanes_limit() {
    // A forward lane along +Z at x = 0 and an Any lane along +Z at x = 50.
    let network = network(vec![
        straight(Direction::Forward, 55, 0.0, 100.0, 0.0),
        straight(Direction::Any, 35, 0.0, 100.0, 50.0),
    ]);
    let sample = network
        .sample([2.0, 100.0, 40.0], [0.0, 0.0, 20.0], AHEAD)
        .unwrap()
        .unwrap();
    assert_eq!(sample.speed_limit, 55.0);
    assert!((sample.distance_to_segment - 2.0).abs() < 1e-4);
    assert!((sample.speed_metres_per_second - 20.0).abs() < 1e-5);
    assert!(!sample.wrong_direction);
    // Left of the lane: the same unsigned distance (0x144111810).
    let left = network
        .sample([-3.0, 100.0, 40.0], [0.0, 0.0, 20.0], AHEAD)
        .unwrap()
        .unwrap();
    assert!((left.distance_to_segment - 3.0).abs() < 1e-4);
    // Nearer to the second lane: its limit, never wrong way here.
    let any = network
        .sample([47.0, 100.0, 10.0], [0.0, 0.0, -20.0], AHEAD)
        .unwrap()
        .unwrap();
    assert_eq!(any.speed_limit, 35.0);
    assert!(!any.wrong_direction);
    // Past a lane's end the lane point is its end: 12 m away, off the
    // road for MaxDistToSegment 10, where the lateral offset is 0.
    let past = network
        .sample([0.0, 100.0, 112.0], [0.0, 0.0, 20.0], AHEAD)
        .unwrap()
        .unwrap();
    assert!((past.distance_to_segment - 12.0).abs() < 1e-4);
    assert!(
        network
            .sample([f32::NAN, 0.0, 0.0], [0.0; 3], AHEAD)
            .is_err()
    );
}

/// The grid search has no radius (0x144111760 starts at FLT_MAX): a lane
/// in the 3x3 cells around the car is its lane however far; with none
/// there, there is no sample (the query returns before changing state).
// Spec: PUR-OFF-ROAD-004 (partly: asserts only that a racer two cells from every lane has no lane; what the road query keeps then is not run.)
#[test]
fn the_lane_is_searched_in_the_neighbouring_cells_without_a_radius() {
    let network = network(vec![
        straight(Direction::Forward, 55, 0.0, 100.0, 0.0),
        straight(Direction::Any, 35, 0.0, 100.0, 50.0),
    ]);
    // Cell x 101 neighbours the lanes' cell 100: the Any lane, 80 m off.
    let far = network
        .sample([130.0, 100.0, 50.0], [0.0, 0.0, 20.0], AHEAD)
        .unwrap()
        .unwrap();
    assert_eq!(far.speed_limit, 35.0);
    assert!((far.distance_to_segment - 80.0).abs() < 1e-3);
    // Two cells away: no candidate.
    assert!(
        network
            .sample([400.0, 100.0, 400.0], [0.0; 3], AHEAD)
            .unwrap()
            .is_none()
    );
    // Without the lane query nothing is on a road.
    let bare = Network::new(vec![table(
        55,
        Direction::Forward,
        &line([0.0; 3], [0., 0., 10.]),
    )])
    .unwrap();
    assert!(!bare.located());
    assert!(bare.sample([0.0; 3], [0.0; 3], AHEAD).unwrap().is_none());
}

/// The lane choice weights the height difference by 5 (closure
/// 0x14410f750, 5.0 at 0x141f28a9c): a lane 2 m below and 1 m aside
/// loses to one 3 m aside on the car's level.
// Spec: PUR-OFF-ROAD-001 (partly: its lanes are 3 m beside and 2 m below: a height weight of 2 would pass too, so the factor five is not pinned.)
#[test]
fn a_lane_below_loses_to_a_level_lane_by_the_fivefold_height_weight() {
    let network = network(vec![
        (
            55,
            Direction::Forward,
            line([3.0, 100.0, 0.0], [3.0, 100.0, 100.0]),
        ),
        (
            35,
            Direction::Forward,
            line([1.0, 98.0, 0.0], [1.0, 98.0, 100.0]),
        ),
    ]);
    let sample = network
        .sample([0.0, 100.0, 50.0], [0.0, 0.0, 20.0], AHEAD)
        .unwrap()
        .unwrap();
    assert_eq!(sample.speed_limit, 55.0);
    assert!((sample.distance_to_segment - 3.0).abs() < 1e-4);
}

// Spec: PUR-OFF-WW-001 (partly: cosines -1.0, 1.0, 0, -0.5 and -0.92 only: the boundary at exactly -0.8, the -0.81 row and the Backward 0.8 row are not asserted.)
#[test]
fn wrong_direction_follows_the_lane_direction_and_the_native_cosine() {
    let forward = network(vec![straight(Direction::Forward, 55, 0.0, 100.0, 0.0)]);
    let backward = network(vec![straight(Direction::Backward, 55, 0.0, 100.0, 0.0)]);
    let wrong = |network: &Network, velocity: [f32; 3]| {
        network
            .sample([0.0, 100.0, 50.0], velocity, AHEAD)
            .unwrap()
            .unwrap()
            .wrong_direction
    };
    let against = [0.0, 0.0, -20.0];
    let with = [0.0, 0.0, 20.0];
    assert!(wrong(&forward, against));
    assert!(!wrong(&forward, with));
    assert!(wrong(&backward, with));
    assert!(!wrong(&backward, against));
    // Native directional threshold -0.8 (NFS16 0x1446a1202, 0x1446a11b9):
    // a crossing at 90 degrees (cosine 0) and cosine -0.5 are not wrong
    // way; cosine -0.92 is.
    assert!(!wrong(&forward, [20.0, 0.0, 0.0]));
    assert!(!wrong(&forward, [17.3, 0.0, -10.0]));
    assert!(wrong(&forward, [8.0, 0.0, -18.33]));
    // Standing still is never wrong way.
    assert!(!wrong(&forward, [0.0; 3]));
}

/// Two-way (`LaneDirection_Any`) lanes, traced in the server road query
/// (NFS16 0x1446a113c): wrong way when the lane's point lies against the
/// car's first transform row beyond cosine -0.4 and the velocity has a
/// non-negative forward component; the lane direction itself is not read.
// Spec: PUR-OFF-WW-002 (partly: its positions give side cosines near -1, 1 and -0.32: the boundary at exactly -0.4 and a forward cosine of exactly 0 are not asserted.)
#[test]
fn two_way_lanes_are_wrong_way_on_the_far_side_of_the_lane_moving_forward() {
    let network = network(vec![straight(Direction::Any, 35, 0.0, 100.0, 50.0)]);
    let wrong = |position: [f32; 3], velocity: [f32; 3], heading: Heading| {
        network
            .sample(position, velocity, heading)
            .unwrap()
            .unwrap()
            .wrong_direction
    };
    // The lane is 3 m along -side: wrong way driving forward, either way.
    assert!(wrong([53.0, 100.0, 40.0], [0.0, 0.0, 20.0], AHEAD));
    // Reversing on that side is not (forward component negative).
    assert!(!wrong([53.0, 100.0, 40.0], [0.0, 0.0, -20.0], AHEAD));
    // The other side of the lane, or turned round on this side: not.
    assert!(!wrong([47.0, 100.0, 40.0], [0.0, 0.0, 20.0], AHEAD));
    assert!(!wrong([53.0, 100.0, 40.0], [0.0, 0.0, -20.0], BEHIND));
    // Turned round on the other side: wrong way again.
    assert!(wrong([47.0, 100.0, 40.0], [0.0, 0.0, -20.0], BEHIND));
    // Past the lane end the lane point is mostly behind (cosine -0.32
    // against side): not.
    assert!(!wrong([51.0, 100.0, 103.0], [0.0, 0.0, 20.0], AHEAD));
    // On the lane itself (no direction to it) and standing still: not.
    assert!(!wrong([50.0, 100.0, 40.0], [0.0, 0.0, 20.0], AHEAD));
    assert!(!wrong([53.0, 100.0, 40.0], [0.0; 3], AHEAD));
}

/// The lane point is the Bézier's at the projected distance (0x14401feb0
/// after 0x144021cd0), not the sampled chord's: on a lane bowed 6 m to +x
/// between two sample points, a car 3 m right of the chord has the lane on
/// its right, so a two-way lane is not wrong way (the chord point, 3 m to
/// its left, would be; drag ep2's two-way lane 628 at +97.0 s), and the
/// distance is to the curve.
#[test]
fn the_lane_point_and_tangent_are_the_beziers() {
    let bowed = Spline {
        controls: [
            [0.0, 0.0, 0.0],
            [8.0, 0.0, 100.0 / 3.0],
            [8.0, 0.0, 200.0 / 3.0],
            [0.0, 0.0, 100.0],
        ],
        // x = 24 t - 24 t², z = 100 t.
        coefficients: [
            [0.0, 0.0, 0.0],
            [24.0, 0.0, 100.0],
            [-24.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
        ],
        points: vec![[0.0, 0.0, 0.0], [0.0, 0.0, 100.0]],
        end_times: vec![1.0],
        end_distances: vec![100.0],
    };
    let any = network(vec![(35, Direction::Any, bowed.clone())]);
    let sample = any
        .sample([3.0, 0.0, 50.0], [0.0, 0.0, 20.0], AHEAD)
        .unwrap()
        .unwrap();
    assert!(!sample.wrong_direction);
    assert!((sample.distance_to_segment - 3.0).abs() < 1e-4);
    // At a quarter the Bézier tangent is (12, 0, 100) normalized: a car
    // going (-12, 0, -100) is exactly against it (wrong way), where the
    // chord's (0, 0, 1) gives cosine -0.99 too; going (-12.5, 0, -15.6) gives
    // the tangent cosine -0.85 (wrong) and the chord's -0.78 (not).
    let forward = network(vec![(55, Direction::Forward, bowed)]);
    let wrong = |velocity: [f32; 3]| {
        forward
            .sample([4.5, 0.0, 25.0], velocity, AHEAD)
            .unwrap()
            .unwrap()
            .wrong_direction
    };
    assert!(wrong([-12.0, 0.0, -100.0]));
    assert!(wrong([-12.5, 0.0, -15.6]));
    assert!(!wrong([12.5, 0.0, -15.6]));
}

#[test]
fn bounds_and_invalid_geometry_are_rejected() {
    assert!(Network::new(vec![]).is_err());
    let line = line([0.0; 3], [0.0, 0.0, 10.0]);
    let mut single = table(35, Direction::Any, &line);
    single.points.truncate(1);
    assert!(Network::new(vec![single]).is_err());
    let mut nan = table(35, Direction::Any, &line);
    nan.points[1][1] = f32::NAN;
    assert!(Network::new(vec![nan]).is_err());
    let mut flat = table(35, Direction::Any, &line);
    flat.width = 0.0;
    assert!(Network::new(vec![flat]).is_err());
    let mut long = table(35, Direction::Any, &line);
    long.points = vec![[0.0; 3]; MAX_POINTS + 1];
    assert!(Network::new(vec![long]).is_err());
    let mut huge = table(35, Direction::Any, &line);
    huge.points[0][0] = -f32::MAX;
    huge.points[1][0] = f32::MAX;
    assert!(Network::new(vec![huge]).is_err());
    // The lane query must cover the same segments.
    let two = network(vec![
        straight(Direction::Any, 35, 0.0, 100.0, 0.0),
        straight(Direction::Any, 35, 0.0, 100.0, 50.0),
    ]);
    let one = Network::new(vec![table(35, Direction::Any, &line)]).unwrap();
    assert!(one.with_locator(two.locator.clone().unwrap()).is_err());
}
