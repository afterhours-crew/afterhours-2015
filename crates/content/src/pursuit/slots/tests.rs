// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::Options;
use std::path::Path;

/// Eight samples at `k * L / 8` along the polyline, consecutive duplicates
/// dropped, each with the direction of the segment it falls on.
// Spec: PUR-DSP-PAT-001 (partly: asserts eight points on a constructed 80 m polyline; the installed route and the 800 m example are not exercised)
#[test]
fn patrol_samples_are_eight_arc_length_steps_along_the_polyline() {
    let line = [[0., 0., 0.], [0., 0., 0.], [40., 0., 0.], [40., 0., 40.]];
    let s = samples(&line).unwrap();
    assert_eq!(s.len(), PATROL_SAMPLES);
    let at: Vec<[f32; 3]> = s.iter().map(|s| s.position).collect();
    assert_eq!(
        at,
        [
            [0., 0., 0.],
            [10., 0., 0.],
            [20., 0., 0.],
            [30., 0., 0.],
            [40., 0., 0.],
            [40., 0., 10.],
            [40., 0., 20.],
            [40., 0., 30.],
        ]
    );
    assert_eq!(s[1].forward, [1., 0., 0.]);
    assert_eq!(s[4].forward, [0., 0., 1.]);
    assert!(samples(&[[1., 2., 3.], [1., 2., 3.]]).is_err());
}

fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.1)
}

/// The installed slots against the police-r12 trace's table
/// (`police-r12-trace/population/out/slots.tsv`, `patrol-samples.json`,
/// read from the EBX dumps): linked points 10/10/9/8 and patrols 7/7/6/6,
/// registered patrols 8/7/6/6 (the route goal's catalog counts: official
/// bundle 135 with 8), D1 patrol 2 and D2 points 20-24 unlinked, 30
/// heat-0 AutoSpawn slots (14 patrols, 16 points), D1 point 3 (official
/// cop 5354's place) at (2015.2, 101, 1947.3), official cop 5354's first client pose. Gated on `AFTERHOURS_GAME_DIR`.
// Spec: PUR-DSP-SLOT-001 (partly: asserts the installed linked counts (points 10, 10, 9, 8; patrols 7, 7, 6, 6) in the content reader, not the dispatch's free list; skipped without an installed game)
// Spec: PUR-DSP-SLOT-002 (partly: asserts the reader leaves D1 patrol 2 out; no update is run; skipped without an installed game)
// Spec: PUR-DSP-SLOT-004 (partly: asserts the heat-0 row (16 points, 14 patrols) and one heat-8 patrol; the heat 7, 8 and 9 counts are not asserted; skipped without an installed game)
#[test]
fn installed_cop_slots_match_the_trace_table() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index = AssetIndex::open(Path::new(&dir), &Options::default()).unwrap();
    let slots = index.cop_slots().unwrap();
    let d = &slots.districts;
    assert_eq!(d.len(), 4);
    let counts: Vec<(usize, usize, u16)> = d
        .iter()
        .map(|d| (d.points.len(), d.patrols.len(), d.patrol_count))
        .collect();
    assert_eq!(counts, [(10, 7, 8), (10, 7, 7), (9, 6, 6), (8, 6, 6)]);
    let open = |heat: i32, auto: bool| heat == 0 && auto;
    let points: usize = d
        .iter()
        .flat_map(|d| &d.points)
        .filter(|p| open(p.required_heat, p.auto_spawn))
        .count();
    let patrols: usize = d
        .iter()
        .flat_map(|d| &d.patrols)
        .filter(|p| open(p.required_heat, p.auto_spawn))
        .count();
    assert_eq!((points, patrols), (16, 14));
    let d1 = &d[0];
    assert_eq!(d1.name, DISTRICTS[0]);
    assert_eq!(d1.scene, crate::assets::scene_key(DISTRICTS[0]));
    assert!(!d1.patrols.iter().any(|p| p.local_index == 2));
    let heat0: Vec<[f32; 3]> = d1
        .points
        .iter()
        .filter(|p| p.required_heat == 0)
        .map(|p| p.position)
        .collect();
    assert!(
        heat0
            .iter()
            .any(|&p| near([p[0], 0., p[2]], [2015.2, 0., 1947.3]) && (p[1] - 101.).abs() < 2.),
        "{heat0:?}"
    );
    let li0 = d1.patrols.iter().find(|p| p.local_index == 0).unwrap();
    assert_eq!(li0.required_heat, 0);
    assert!(near(li0.samples[0].position, [2401.7, 99.4, 1686.2]));
    assert!(near(li0.samples[4].position, [2418.7, 103.1, 1471.0]));
    let li5 = d[3].patrols.iter().find(|p| p.local_index == 5).unwrap();
    assert!(near(li5.samples[4].position, [1324.8, 100.8, 3271.3]));
    let li7 = d1.patrols.iter().find(|p| p.local_index == 7).unwrap();
    assert_eq!(li7.required_heat, 8);
}

/// District links read independently from the installation. Keep the parked
/// and patrol arrays in the dispatch manager's link order, not heat order.
#[test]
fn installed_parked_and_patrolling_cops_use_their_slots_vehicle_and_driver() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index = AssetIndex::open(Path::new(&dir), &Options::default()).unwrap();
    let slots = index.cop_slots().unwrap();
    let empty = u16::MAX;
    let expected: &[(&[u16], &[u16])] = &[
        (&[0, 0, 0, 1, 2, 2, 2, 2, 3, 3], &[0, 0, 0, 0, 1, 3, 2]),
        (&[0, 0, 3, 0, 2, 2, 2, 2, 2, 3], &[0, 0, 2, 2, 2, 2, 3]),
        (&[0, 0, 1, 1, 2, 2, 2, 2, empty], &[0, 0, 1, 1, 2, 2]),
        (&[1, 0, 1, 0, 0, 2, 2, empty], &[0, 0, 0, 1, 1, 2]),
    ];
    let crown = 0xe09d5124_cf5d3ce1_5966c96d_8c7eb661;
    let charger = 0xb080f3bd_30466ce4_375b9148_c681ac4a;
    let names = [
        ("SlowCopCrownVic", crown),
        ("SlowCopDodgeCharger", charger),
        ("FastCopCrownVic", crown),
        ("FastCopDodgeCharger", charger),
    ];
    let verify = |personas: Vec<&CopVehicle>, expected: &[u16]| {
        assert_eq!(personas.len(), expected.len());
        for (persona, &ordinal) in personas.into_iter().zip(expected) {
            if ordinal == empty {
                assert_eq!(persona, &CopVehicle::Unavailable);
                continue;
            }
            let CopVehicle::Assigned(p) = persona else {
                panic!("expected installed driver {ordinal}, found {persona:?}")
            };
            let (name, vehicle) = names[usize::from(ordinal)];
            assert_eq!(p.name, name);
            assert_eq!((p.provider_index, p.personality_index), (ordinal, 1));
            assert_eq!(u128::from_be_bytes(p.preset.vehicle), vehicle);
        }
    };
    assert_eq!(slots.districts.len(), expected.len());
    for (district, &(points, patrols)) in slots.districts.iter().zip(expected) {
        verify(district.points.iter().map(|p| &p.persona).collect(), points);
        verify(
            district.patrols.iter().map(|p| &p.persona).collect(),
            patrols,
        );
    }
}
