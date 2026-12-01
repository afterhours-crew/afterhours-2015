// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Regression tests for the world call sites that use these ports. Each test
//! drives the call site itself, not the port, with an input on which the
//! platform maths library of an Apple-silicon macOS build gives a different
//! result from the client runtime, and expects the bits that the retained
//! MSVCR120.dll (SHA-256 `753ac30c…2632a6`, FMA3 flag set) returns:
//!
//! | input      | DLL        | macOS 27.2.1 arm64 libm |
//! |------------|------------|-----------------------|
//! | acosf(-1)  | 0x40490fdb | 0x40490fda            |
//! | acosf(0x3982c222) | 0x3fc907ae | 0x3fc907af     |
//! | cosf(0x3aa646e2)  | 0x3f7ffff2 | 0x3f7ffff3     |
//! | cosf(0x3f5aef22) (49°) | 0x3f27f37b | 0x3f27f37c |
//! | atanf(0x39b89ba6) | 0x39b89ba5 | 0x39b89ba6     |
//! | powf(0x3ed26fed, 0x4124a73a) | 0x38dec4b7 | 0x38dec4b8 |
//!
//! The DLL column was produced by running the DLL's own code under Rosetta 2
//! (research run batch1b-server-followups, logs/dll-points.txt); the macOS
//! column by the same inputs through `f32` methods at run time
//! (logs/callsite-search.txt). Putting the platform function back at any of
//! these call sites makes its test fail on that host.
use crate::replication::vehicle::orientation::keyframe_step;
use crate::road_distance::{GRID_SIZE, Lane, Network, Spline};
use crate::scoring::math::{FloatOp, Instruction, Operation, Program, Register, Value};
use crate::scoring::vehicle_query::DriftSample;

fn f(bits: u32) -> f32 {
    f32::from_bits(bits)
}

fn unary(x: f32, op: Operation) -> u32 {
    let program = Program::new(vec![
        Instruction {
            result: 0,
            operation: Operation::Float(x),
        },
        Instruction {
            result: 0,
            operation: op,
        },
        Instruction {
            result: 0,
            operation: Operation::Return(Register::Float(0)),
        },
    ])
    .unwrap();
    match program.evaluate(|_, _| None) {
        Ok(Some(Value::Float(v))) => v.to_bits(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn scoring_math_arc_cos_returns_the_client_runtime_bits() {
    // acos(-1): macOS libm gives 0x40490fda, one unit below π.
    assert_eq!(unary(-1.0, Operation::ArcCos(0)), 0x4049_0fdb);
    // macOS libm gives 0x3fc907af.
    assert_eq!(unary(f(0x3982_c222), Operation::ArcCos(0)), 0x3fc9_07ae);
    // Related: inputs on which both agree still give the same result.
    assert_eq!(unary(1.0, Operation::ArcCos(0)), 0);
    assert_eq!(unary(0.0, Operation::ArcCos(0)), 0x3fc9_0fdb);
}

#[test]
fn scoring_math_cosine_returns_the_client_runtime_bits() {
    // macOS libm gives 0x3f7ffff3 and 0x3f27f37c.
    assert_eq!(unary(f(0x3aa6_46e2), Operation::Cosine(0)), 0x3f7f_fff2);
    assert_eq!(unary(f(0x3f5a_ef22), Operation::Cosine(0)), 0x3f27_f37b);
    // Related: cos(0) is exact everywhere.
    assert_eq!(unary(0.0, Operation::Cosine(0)), 0x3f80_0000);
}

#[test]
fn scoring_math_power_returns_the_client_runtime_bits() {
    let power = |a: f32, b: f32| {
        let program = Program::new(vec![
            Instruction {
                result: 0,
                operation: Operation::Float(a),
            },
            Instruction {
                result: 1,
                operation: Operation::Float(b),
            },
            Instruction {
                result: 0,
                operation: Operation::BinaryFloat(FloatOp::Power, 0, 1),
            },
            Instruction {
                result: 0,
                operation: Operation::Return(Register::Float(0)),
            },
        ])
        .unwrap();
        match program.evaluate(|_, _| None) {
            Ok(Some(Value::Float(v))) => v.to_bits(),
            other => panic!("{other:?}"),
        }
    };
    // macOS libm gives 0x38dec4b8.
    assert_eq!(power(f(0x3ed2_6fed), f(0x4124_a73a)), 0x38de_c4b7);
    // Related: an exact power.
    assert_eq!(power(2.0, 10.0), 1024f32.to_bits());
}

#[test]
fn drift_angle_returns_the_client_runtime_bits() {
    // Forward axis +z, lateral axis +x: the ratio is the velocity's x.
    let sample = |lateral: f32| DriftSample {
        transform: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0., 0., 0.]],
        velocity: [lateral, 0., 1.],
    };
    // atanf(0x39b89ba6): macOS libm gives 0x39b89ba6.
    assert_eq!(
        sample(f(0x39b8_9ba6)).angle().unwrap().to_bits(),
        0x39b8_9ba5
    );
    // The angle is odd in the lateral speed.
    assert_eq!(
        sample(-f(0x39b8_9ba6)).angle().unwrap().to_bits(),
        0xb9b8_9ba5
    );
    // Related: no lateral speed, no angle.
    assert_eq!(sample(0.).angle().unwrap(), 0.);
}

#[test]
fn keyframe_step_uses_the_host_independent_arctangent() {
    // From rest towards a small yaw whose half-angle sine is 0x39b89ba6:
    // atan2(sine, 1) = atanf(sine), 0x39b89ba5 in the client runtime and
    // 0x39b89ba6 in macOS libm. The step is server-only geometry, so the
    // expected bits are the host-independent result.
    let to = [0., f(0x39b8_9ba6), 0., 1.];
    let step = keyframe_step([0., 0., 0., 1.], to);
    assert_eq!(step.map(f32::to_bits), [0, 0x39b8_9ba5, 0, 0x3f80_0000]);
    // Related: the same yaw the other way round is the mirror image.
    let back = keyframe_step([0., 0., 0., 1.], [0., -f(0x39b8_9ba6), 0., 1.]);
    assert_eq!(back.map(f32::to_bits), [0, 0xb9b8_9ba5, 0, 0x3f80_0000]);
}

fn grid(count: usize) -> Vec<Vec<Vec<usize>>> {
    let mut grid = vec![vec![Vec::new(); GRID_SIZE]; GRID_SIZE];
    grid[100][100] = (0..count).collect();
    grid
}
fn straight(a: [f32; 3], b: [f32; 3], length: f32) -> Spline {
    Spline {
        controls: [a, a, b, b],
        coefficients: [a, [b[0] - a[0], b[1] - a[1], b[2] - a[2]], [0.; 3], [0.; 3]],
        points: vec![a, b],
        end_times: vec![1.],
        end_distances: vec![length],
    }
}
fn lane(start: usize, end: usize, segment: usize) -> Lane {
    Lane {
        start,
        end,
        segments: vec![segment],
        layer: 1,
    }
}

#[test]
fn road_lower_bound_reads_a_half_turn_with_the_deterministic_arc_cos() {
    // Segment 0 runs 5 m from the origin. Segment 1 runs through the origin,
    // but its control points sit 100 m above it: one at +x, one at -x (a
    // horizontal half turn, cosine exactly -1), two more at +x. The
    // broad-phase bound is 0 only if acos(-1) reaches π; with macOS libm
    // (0x40490fda) it is the 100 m edge distance, larger than segment 0's
    // upper bound, so segment 1 would be skipped and segment 0 returned.
    let mut through = straight([-1., 0., 0.], [1., 0., 0.], 2.);
    through.controls = [
        [1., 100., 0.],
        [-1., 100., 0.],
        [1., 100., 0.],
        [1., 100., 0.],
    ];
    let beside = straight([-10., 0., 5.], [10., 0., 5.], 20.);
    let network = Network::new(
        4,
        vec![lane(0, 1, 0), lane(2, 3, 1)],
        vec![beside.clone(), through],
        grid(2),
    )
    .unwrap();
    let found = network.locate([0., 0., 0.]).unwrap().unwrap();
    assert_eq!(found.segment(), 1);
    assert_eq!(found.point(), [0., 0., 0.]);

    // Related: controls spread less than a half turn give the edge bound on
    // every host, so the far segment is skipped.
    let mut short = straight([-1., 0., 0.], [1., 0., 0.], 2.);
    short.controls = [
        [1., 100., 0.],
        [0., 100., 1.],
        [1., 100., 0.],
        [1., 100., 0.],
    ];
    let network = Network::new(
        4,
        vec![lane(0, 1, 0), lane(2, 3, 1)],
        vec![beside, short],
        grid(2),
    )
    .unwrap();
    assert_eq!(network.locate([0., 0., 0.]).unwrap().unwrap().segment(), 0);
}

#[test]
fn recovery_corner_threshold_uses_the_client_runtime_cosine() {
    // Segment 0 runs along +x; segment 1 turns by an angle whose unit
    // tangent has x = 0x3f27f37b, the DLL's cos(49°) (argument 0x3f5aef22).
    // macOS libm gives 0x3f27f37c, which would make the turn sharper than the
    // threshold and report a corner.
    let dz = f(0x4293_3f47);
    let network = Network::new(
        3,
        vec![lane(0, 1, 0), lane(1, 2, 1)],
        vec![
            straight([0.; 3], [64., 0., 0.], 64.),
            straight([64., 0., 0.], [128., 0., dz], 100.),
        ],
        grid(2),
    )
    .unwrap();
    let from = network.locate([16., 0., 0.]).unwrap().unwrap();
    let to = network.locate([96., 0., dz / 2.]).unwrap().unwrap();
    assert_eq!((from.segment(), to.segment()), (0, 1));
    let target = network.prepare_target(to).unwrap();
    let corner = |degrees: f32| {
        network
            .recovery(from, &target, degrees)
            .unwrap()
            .unwrap()
            .corner
    };
    assert_eq!(corner(49.), None);
    // Related: a slightly smaller threshold angle makes the same turn sharp,
    // a slightly larger one does not. The value returned is the 48 m travelled
    // from x = 16 to the corner, not an angle.
    assert_eq!(corner(48.), Some(48.));
    assert_eq!(corner(50.), None);
}
