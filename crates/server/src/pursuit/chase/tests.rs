// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

// Executes: PUR-COP-EXC-007
// Spec: PUR-COP-EXC-007
#[test]
fn executes_pur_cop_exc_007() {
    let feature = include_str!("../../../../../specs/police/extra-police-cars.feature");
    let dt = 1.0 / 30.0;
    crate::feature_steps::run(
        feature,
        "PUR-COP-EXC-007",
        || (Chase::default(), BTreeMap::new()),
        |(chase, cars), keyword, sentence| {
            match (keyword, sentence) {
                (
                    "Given",
                    "one police car is chasing the driver at heat 2 from 310 metres away",
                ) => {
                    cars.insert(1, Some(310.));
                    assert!(chase.frame(0., 2, 1, cars).is_empty());
                }
                ("When", "a second police car joins 80 metres from the driver") => {
                    cars.insert(2, Some(80.));
                }
                ("Then", "both cars keep chasing until police mark the distant car as surplus") => {
                    for walk in 1..=60 {
                        assert!(chase.frame(f64::from(walk) * dt, 2, 1, cars).is_empty());
                        assert!(chase.excess().is_empty());
                    }
                }
                ("Then", "both cars are still chasing on the update that marks it") => {
                    assert!(chase.frame(61. * dt, 2, 1, cars).is_empty());
                    assert_eq!(chase.excess(), &BTreeSet::from([1]));
                    assert_eq!(chase.cops(), &BTreeSet::from([1, 2]));
                }
                ("Then", "only the closer car is chasing after the next update") => {
                    assert_eq!(chase.frame(62. * dt, 2, 1, cars), [1]);
                    assert_eq!(chase.cops(), &BTreeSet::from([2]));
                }
                _ => return false,
            }
            true
        },
    );
}

#[test]
fn removing_a_cop_ranks_the_remaining_cars_without_restarting_the_countdown() {
    let mut chase = Chase::default();
    let mut cars = BTreeMap::from([(1, Some(10.)), (2, Some(280.)), (3, Some(30.))]);
    let dt = crate::pursuit::tracker::WALK_SECONDS;
    for _ in 0..30 {
        assert!(chase.walk(dt, 2, 1, &cars).is_empty());
    }
    assert!(chase.excess().is_empty());
    cars.remove(&3);
    assert!(chase.walk(dt, 2, 1, &cars).is_empty());
    assert_eq!(chase.excess(), &BTreeSet::from([2]));
    cars.insert(1, Some(280.));
    cars.insert(2, Some(10.));
    for _ in 32..=60 {
        assert!(chase.walk(dt, 2, 1, &cars).is_empty());
        assert_eq!(chase.excess(), &BTreeSet::from([2]));
    }
    assert!(chase.walk(dt, 2, 1, &cars).is_empty());
    assert_eq!(chase.excess(), &BTreeSet::from([1]));
}

fn rules() -> Rules {
    (*crate::pursuit::tests::rules()).clone()
}

/// Frames every 0.1 s from `from` to `to`; returns each drop with its
/// frame time (rounded to 0.1 s).
fn run(
    chase: &mut Chase,
    from: f64,
    to: f64,
    heat: usize,
    cops: impl Fn(f64) -> BTreeMap<u16, Option<f32>>,
) -> Vec<(f64, u16)> {
    let limit = cop_limit(&rules(), heat);
    let mut out = Vec::new();
    let mut k = 0;
    loop {
        let now = from + 0.1 * f64::from(k);
        if now > to + 1e-9 {
            return out;
        }
        let present: BTreeMap<u16, Option<f32>> = cops(now)
            .into_iter()
            .filter(|(c, _)| out.iter().all(|&(_, d)| d != *c))
            .collect();
        for cop in chase.walk(0.1, heat, limit, &present) {
            out.push(((now * 10.0).round() / 10.0, cop));
        }
        k += 1;
    }
}

// Spec: PUR-COP-DROP-001 (partly: asserts the excess distance at heat 0, 2, 4 and 12 and the inner radius at heat 2, 4 and 10; the rows for heat 1, 3 and 5 and the excess distance at heat 10 are not asserted.)
// Spec: PUR-HEAT-COP-001 (partly: checks the numerical cop limits at every heat, without exercising the excess-cop decision)
// Spec: PUR-HEAT-COP-002 (partly: checks the numerical cop limits at every heat, without exercising the excess-cop decision)
#[test]
fn the_radii_and_cop_limits_follow_the_heat() {
    let r = rules();
    let limits: Vec<usize> = (0..=11).map(|h| cop_limit(&r, h)).collect();
    assert_eq!(limits, [1, 1, 1, 2, 2, 2, 3, 3, 4, 4, 4, 4]);
    assert_eq!(excess_distance(0), 300.0);
    assert_eq!(excess_distance(2), 300.0);
    // Drag ep4 and Manu at heat 4: the 425 m threshold of the fits.
    assert_eq!(excess_distance(4), 425.0);
    assert_eq!(excess_distance(12), 800.0);
    assert_eq!(inner_distance(2), 200.0);
    assert_eq!(inner_distance(4), 250.0);
    assert_eq!(inner_distance(10), 400.0);
}

/// Drag ep4 (mode 6328): 4355 joins at +18.892 next to 4046; heat 2,
/// CopLimit 1. The excess list is computed 2.0 s after the add, so 4046
/// (the farther, past 300 m) leaves on the following simulation walk;
/// 4355 is the last non-excess cop and stays however far it gets.
// Spec: PUR-COP-DROP-003
// Spec: PUR-COP-DROP-011 (partly: the last kept cop stays at 900 m for 20 s; the scenario's 5000 m for 30 s is in another test.)
// Spec: PUR-COP-EXC-001 (partly: one case outside the listed rows (heat 2, two cops, the farther one excess), seen through its drop; no listed row is asserted.)
// Spec: PUR-COP-EXC-002 (partly: the working-out is seen only through the drop 2.0 s after the join on a 0.1 s grid; the excess list is not read before it.)
// Spec: PUR-COP-EXC-006 (partly: asserts the drop at two seconds and which cop stays; membership of the excess list at the drop is not read)
// Spec: PUR-HEAT-COP-001 (partly: checks the heat-2 decision on an excess cop; the heat-4 limit is not exercised)
#[test]
fn an_excess_cop_leaves_after_the_recompute_two_seconds_after_an_add() {
    let mut chase = Chase::default();
    let drops = run(&mut chase, 0.0, 60.0, 2, |now| {
        let mut cops = BTreeMap::from([(4046, Some(if now < 19.0 { 60.0 } else { 309.5 }))]);
        if now >= 18.9 {
            cops.insert(4355, Some(if now < 40.0 { 83.9 } else { 900.0 }));
        }
        cops
    });
    assert_eq!(drops, [(20.9, 4046)]);
    assert_eq!(chase.cops(), &BTreeSet::from([4355]));
    assert!(chase.excess().is_empty());
}

/// Within the excess threshold an excess cop stays; past it, at the next
/// 2.0 s recompute or frame, it leaves.
// Spec: PUR-COP-DROP-002
// Spec: PUR-COP-DROP-004 (partly: asserts that an excess cop at 290 m stays; the boundary at exactly 300.0 m is not asserted.)
#[test]
fn an_excess_cop_inside_the_threshold_stays_until_it_passes_it() {
    let mut chase = Chase::default();
    let drops = run(&mut chase, 0.0, 20.0, 2, |now| {
        BTreeMap::from([
            (10, Some(50.0)),
            (11, Some(if now < 12.05 { 290.0 } else { 301.0 })),
        ])
    });
    assert_eq!(drops, [(12.1, 11)]);
}

/// Two non-excess cops (heat 3, CopLimit 2) both past Inner (225 m): the
/// keep radius shrinks from 800 m over 5 s and the first cop past it
/// leaves (lower id first in one frame); the last one never does.
// Spec: PUR-COP-DROP-006 (partly: one point only: a cop at 500 m stays at a far time of 2.6 s and is dropped at 2.7 s; no listed keep radius is asserted.)
// Spec: PUR-COP-DROP-009 (partly: the drop at 2.7 s fits a far time counted after each frame; the first frame's keep radius and the far time itself are not read.)
// Spec: PUR-COP-DROP-010 (partly: the kept cop is dropped at a shrunk keep radius near 490 m with no near cop, not at 800 m beside a near cop; which of two equally far cops goes is the server's own order.)
// Spec: PUR-COP-DROP-011
// Spec: PUR-COP-DROP-012 (partly: two kept cops, not three: one is dropped and the last stays.)
#[test]
fn the_keep_radius_shrinks_and_never_drops_the_last_cop() {
    let mut chase = Chase::default();
    let drops = run(&mut chase, 0.0, 30.0, 3, |_| {
        BTreeMap::from([(7, Some(500.0)), (8, Some(500.0))])
    });
    // 800 - 575 * T / 5 < 500 from T = 2.7 (frames 0.1 s apart).
    assert_eq!(drops, [(2.7, 7)]);
    let mut lone = Chase::default();
    assert!(
        run(&mut lone, 0.0, 30.0, 2, |_| BTreeMap::from([(
            9,
            Some(5000.0)
        )]))
        .is_empty()
    );
}

/// A cop within Inner keeps the far time at 0: the other cop at 500 m stays.
// Spec: PUR-COP-DROP-007
#[test]
fn a_cop_within_inner_keeps_the_others() {
    let mut chase = Chase::default();
    let drops = run(&mut chase, 0.0, 30.0, 3, |_| {
        BTreeMap::from([(7, Some(100.0)), (8, Some(500.0))])
    });
    assert!(drops.is_empty());
}

// Spec: PUR-COP-DROP-014
#[test]
fn a_cop_without_a_vehicle_leaves_at_once() {
    let mut chase = Chase::default();
    let drops = run(&mut chase, 0.0, 3.0, 2, |now| {
        BTreeMap::from([(1, Some(20.0)), (2, (now < 1.0).then_some(30.0))])
    });
    assert_eq!(drops, [(1.0, 2)]);
    // An empty chase forgets everything.
    assert!(chase.frame(5.0, 2, 1, &BTreeMap::new()).is_empty());
    assert_eq!(chase, Chase::default());
}
