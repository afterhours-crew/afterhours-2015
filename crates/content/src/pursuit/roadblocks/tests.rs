// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::Options;
use std::path::Path;

fn object(class: &str, fields: Vec<(&str, Value)>) -> Object {
    Object {
        class: class.into(),
        guid: None,
        fields: Fields(fields.into_iter().map(|(k, v)| (k.into(), v)).collect()),
    }
}
fn floats(v: &[f32]) -> Value {
    Value::Array(v.iter().map(|&f| Value::Float32(f)).collect())
}
fn vec3(v: [f32; 3]) -> Value {
    Value::Struct(Fields(vec![
        ("x".into(), Value::Float32(v[0])),
        ("y".into(), Value::Float32(v[1])),
        ("z".into(), Value::Float32(v[2])),
    ]))
}
fn linear(m: Matrix) -> Value {
    Value::Struct(Fields(vec![
        ("right".into(), vec3(m[0])),
        ("up".into(), vec3(m[1])),
        ("forward".into(), vec3(m[2])),
        ("trans".into(), vec3(m[3])),
    ]))
}

const STATIC: [f32; HEATS] = [0., 0., 0., 0., 0., 0.2, 0.4, 0.6, 0.8, 1., 1.];
const SMASHABLE: [f32; HEATS] = [0., 0., 0., 0., 0.4, 0.5, 0.6, 0.8, 1., 1., 1.];
const SPIKESTRIP: [f32; HEATS] = [0., 0., 0., 0., 0., 0., 0., 0.3, 0.6, 1., 1.];
const STAGGERED: [f32; HEATS] = [0., 0., 0., 0., 0., 0., 0., 0., 0.9, 1., 1.];
const SUPER_STATIC: [f32; HEATS] = [0., 0., 0., 0., 0., 0., 0., 0., 1., 1., 1.];

fn manager() -> Object {
    object(
        MANAGER_CLASS,
        vec![
            ("UpdatePeriod", Value::Float32(5.)),
            ("MinDistanceToPlayer", Value::Float32(100.)),
            ("MaxDistanceToPlayer", Value::Float32(600.)),
            ("StaticRoadblockSpawnProbability", floats(&STATIC)),
            ("SmashableRoadblockSpawnProbability", floats(&SMASHABLE)),
            ("SpikestripRoadblockSpawnProbability", floats(&SPIKESTRIP)),
            ("StaggeredRoadblockSpawnProbability", floats(&STAGGERED)),
            (
                "SuperStaticRoadblockSpawnProbability",
                floats(&SUPER_STATIC),
            ),
            ("DespawnTimeout", Value::Float32(15.)),
        ],
    )
}

/// The manager's arrays are read by kind (the constructor's cache order is
/// the data's, not the enum's) and each must hold one value per heat.
// Spec: PUR-RBL-CFG-003 (partly: asserts seven of the 55 values, read from an object the test builds; the installed table is asserted only by the gated installed test.)
#[test]
fn the_manager_settings_read_each_kinds_array() {
    let s = settings(&manager()).unwrap();
    assert_eq!(
        (
            s.update_period,
            s.min_distance,
            s.max_distance,
            s.despawn_timeout
        ),
        (5., 100., 600., 15.)
    );
    assert_eq!(s.probability(Kind::Smashable, 4), 0.4);
    assert_eq!(s.probability(Kind::Static, 4), 0.);
    assert_eq!(s.probability(Kind::Static, 5), 0.2);
    assert_eq!(s.probability(Kind::Spikestrip, 7), 0.3);
    assert_eq!(s.probability(Kind::Staggered, 8), 0.9);
    assert_eq!(s.probability(Kind::SuperStatic, 8), 1.);
    // Heat above the arrays reads the last value.
    assert_eq!(s.probability(Kind::Static, 12), 1.);
    let mut short = manager();
    short.fields.0[3].1 = floats(&STATIC[..10]);
    assert!(settings(&short).is_err());
    let mut wide = manager();
    wide.fields.0[4].1 = floats(&[2.; HEATS]);
    assert!(settings(&wide).is_err());
}

/// The geometry of 0x14453d630: the OBB's centre placed in its layer, the
/// entity's world forward as the plane normal, and the squared radius
/// `max(hx, hz)`, ten times for a Spikestrip.
// Spec: PUR-RBL-CFG-004
#[test]
fn a_roadblocks_geometry_is_its_obb_and_its_forward() {
    let entity = |kind: i32| {
        object(
            ROADBLOCK_CLASS,
            vec![
                (
                    "RoadBlockType",
                    Value::Enum {
                        value: kind,
                        name: None,
                    },
                ),
                ("UseFacingAngle", Value::Bool(true)),
            ],
        )
    };
    let obb = object(
        OBB_CLASS,
        vec![
            (
                "Transform",
                linear([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [10., 1., -5.]]),
            ),
            ("HalfExtents", vec3([3., 9., 4.])),
        ],
    );
    let world = [[0., 0., -1.], [0., 1., 0.], [1., 0., 0.], [11., 0., -5.]];
    let layer = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [100., 0., 0.]];
    let rb = roadblock(7, &entity(1), &world, &obb, &layer).unwrap();
    assert_eq!(rb.kind, Kind::Smashable);
    assert!(rb.use_facing);
    assert_eq!(rb.centre, [110., 1., -5.]);
    assert_eq!(rb.forward, [1., 0., 0.]);
    assert_eq!(rb.radius_squared, 16.);
    assert_eq!(rb.plane_d(), -110.);
    let spike = roadblock(7, &entity(5), &world, &obb, &layer).unwrap();
    assert_eq!(spike.radius_squared, 1600.);
    assert!(roadblock(7, &entity(6), &world, &obb, &layer).is_err());
}

#[test]
fn transforms_compose_child_in_parent() {
    let turn = [[0., 0., -1.], [0., 1., 0.], [1., 0., 0.], [5., 0., 0.]];
    let local = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0., 0., 2.]];
    // Local +z of 2 is the parent's +x of 2, then moved by 5.
    assert_eq!(compose(&local, &turn)[3], [7., 0., 0.]);
    assert_eq!(compose(&local, &IDENTITY), local);
}

fn near(a: [f32; 3], b: [f32; 3], eps: f32) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < eps)
}

/// The installed roadblocks against the police-r13 trace's table
/// (`roadblocks-verify/roadblocks-sel-ent-minus-1.tsv`, read from the EBX
/// dumps): D1 52, D2 67, D3 50, D4 41; 51 Smashable, 69 Static, 9
/// SuperStatic, 13 Staggered, 68 Spikestrip; 146 with UseFacingAngle; and
/// the rows of the official smashes and deploys (wire selector = serializer
/// - 1). Gated on `AFTERHOURS_GAME_DIR`.
// Spec: PUR-RBL-CFG-001 (partly: gated: returns without asserting unless the installed game (AFTERHOURS_GAME_DIR) is present.)
// Spec: PUR-RBL-CFG-002 (partly: gated: returns without asserting unless the installed game (AFTERHOURS_GAME_DIR) is present.)
// Spec: PUR-RBL-CFG-003 (partly: gated: returns without asserting unless the installed game (AFTERHOURS_GAME_DIR) is present.)
#[test]
fn installed_roadblocks_match_the_trace_table() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index = AssetIndex::open(Path::new(&dir), &Options::default()).unwrap();
    let r = index.roadblocks().unwrap();
    assert_eq!(r.settings, settings(&manager()).unwrap());
    let counts: Vec<usize> = r.districts.iter().map(|d| d.roadblocks.len()).collect();
    assert_eq!(counts, [52, 67, 50, 41]);
    let all: Vec<&Roadblock> = r.districts.iter().flat_map(|d| &d.roadblocks).collect();
    let kinds: Vec<usize> = [
        Kind::Smashable,
        Kind::Static,
        Kind::SuperStatic,
        Kind::Staggered,
        Kind::Spikestrip,
    ]
    .iter()
    .map(|k| all.iter().filter(|r| r.kind == *k).count())
    .collect();
    assert_eq!(kinds, [51, 69, 9, 13, 68]);
    assert_eq!(all.iter().filter(|r| r.use_facing).count(), 146);
    // (district, link order, serializer, kind, facing, centre, forward, radius)
    let rows = [
        (
            0,
            0,
            1,
            Kind::Spikestrip,
            true,
            [2716.92, 102.91, 2191.42],
            [0.1361, 0., -0.9907],
            66.779,
        ),
        (
            1,
            0,
            1,
            Kind::Static,
            true,
            [1063.05, 103.02, -484.02],
            [0., 0., 1.],
            12.545,
        ),
        (
            1,
            29,
            85,
            Kind::Smashable,
            false,
            [71.07, 102.03, -968.23],
            [0., 0., 1.],
            12.306,
        ),
        (
            1,
            28,
            87,
            Kind::Smashable,
            false,
            [70.56, 102.23, -735.93],
            [0., 0., 1.],
            11.126,
        ),
        (
            1,
            27,
            89,
            Kind::Smashable,
            false,
            [-113.82, 100.86, -364.65],
            [0.9095, 0., 0.4157],
            16.723,
        ),
        (
            1,
            49,
            119,
            Kind::Static,
            true,
            [226.16, 95.79, -455.47],
            [0.4626, 0., -0.8866],
            20.309,
        ),
        (
            1,
            56,
            133,
            Kind::Static,
            true,
            [275.78, 103.16, -764.10],
            [-0.5128, 0., 0.8585],
            15.549,
        ),
        (
            2,
            28,
            72,
            Kind::Smashable,
            false,
            [-2514.97, 147.25, 3221.56],
            [0.4147, 0., 0.91],
            9.837,
        ),
        (
            3,
            40,
            98,
            Kind::Staggered,
            false,
            [1686.34, 102.66, 3247.73],
            [0.9928, 0., -0.1196],
            13.145,
        ),
    ];
    for (d, n, ser, kind, facing, centre, forward, radius) in rows {
        let rb = &r.districts[d].roadblocks[n];
        assert_eq!(
            (rb.serializer, rb.kind, rb.use_facing),
            (ser, kind, facing),
            "{d} {n}"
        );
        assert!(near(rb.centre, centre, 0.01), "{d} {n} {:?}", rb.centre);
        assert!(
            near(rb.forward, forward, 0.0001),
            "{d} {n} {:?}",
            rb.forward
        );
        assert!((rb.radius_squared.sqrt() - radius).abs() < 0.001, "{d} {n}");
    }
    assert_eq!(r.districts[1].scene, crate::assets::scene_key(DISTRICTS[1]));
}
