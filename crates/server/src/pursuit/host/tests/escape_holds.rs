// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Lane escape (#409, owner Windows session cd24f46c: a Speeding pursuit
//! stayed Active 256 s and never cooled down). Constructed reports, one
//! test for each escape-update condition that could keep the hidden time
//! full for a racer who got away: a spotter whose cop left the chase, a
//! chasing cop with no car (no distance), and reports naming a cop the host
//! does not list. 100 ms host frames (`step_frames`), installed timings.
use super::*;
use crate::pursuit::Outcome;

/// The chase from the given distances: the CopMap is exactly the
/// given cops; a cop listed without a distance has no car.
fn chase(h: &mut Host, cops: &[u16], distances: &[(u16, f32)]) {
    h.set_chasing(&cops.iter().copied().collect());
    h.set_geometry(0.0, distances.iter().copied().collect());
}

fn evaded(out: &[(f64, Output)]) -> Vec<f64> {
    at(out, |o| *o == Output::Ended(Outcome::Evaded))
}

/// Cops 1 and 2 chase from 20 m and 30 m and see the racer; cop 1 names
/// itself the spotter at 3.0 s. At 6.0 s the ChaseInterface drops cop 1
/// (CopRemoved, off the CopMap, its car gone) and cop 2, 300 m back, loses
/// the racer.
fn owner_shape() -> Host {
    let mut h = host(free_roam(), &[]);
    for cop in [1, 2] {
        h.list(cop).unwrap();
    }
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    h.report(0.3, Report::CopSees(1)).unwrap();
    h.report(0.3, Report::CopSees(2)).unwrap();
    chase(&mut h, &[1, 2], &[(1, 20.0), (2, 30.0)]);
    step_frames(&mut h, 2.9, false);
    h.report(3.0, Report::Spotter(Some(1))).unwrap();
    assert!(cooling(&step_frames(&mut h, 5.9, false)).is_empty());
    h.report(6.0, Report::CopRemoved(1)).unwrap();
    h.report(6.0, Report::CopLost(2)).unwrap();
    chase(&mut h, &[2], &[(2, 300.0)]);
    h
}

/// The owner's shape with the client's clear: the cop it named spotter
/// leaves the chase and the client names nobody (method 4, null), as every
/// official spotter is cleared 0.07-0.37 s after it is named (drag ep4 cop
/// 33 at +425.604/+425.971 and +426.004/+426.070, E1026 mode 985 cop 9 at
/// 175.748/176.081). Out of sight of the remaining cop, the hidden time
/// reaches 0, the cooldown starts and the racer escapes when it runs out.
// Spec: PUR-VIS-009
// Spec: PUR-ESC-016
// Spec: PUR-COOL-001
#[test]
fn a_spotter_cleared_after_its_cop_left_lets_the_racer_escape() {
    let mut h = owner_shape();
    step_frames(&mut h, 6.2, false);
    h.report(6.3, Report::Spotter(None)).unwrap();
    let out = step_frames(&mut h, 120.0, false);
    // Hidden from the frame at 6.3: 41 frames of f32 0.1 s run the 4 s out.
    assert_eq!(cooling(&out), vec![10.3]);
    let Some(Output::CooldownStarted { seconds }) = out
        .iter()
        .map(|(_, o)| o)
        .find(|o| matches!(o, Output::CooldownStarted { .. }))
    else {
        unreachable!()
    };
    let escaped = evaded(&out);
    assert_eq!(escaped.len(), 1, "{out:?}");
    assert!((escaped[0] - (10.3 + f64::from(*seconds))).abs() <= 0.15);
    assert_eq!(h.pursuit().state(), State::Ended);
}

/// TRACED (lane escape): the host's removal of a cop (method 1) does not
/// clear the spotter; only method 4 and the entity's destructor write
/// `+0x1c8`, and the escape update holds on a spotter whose participant
/// lives and has not crashed, with or without a car. A spotter the client
/// never clears holds the chase on the official host as here; the client's
/// clear ends the hold.
// Spec: PUR-ESC-008
// Spec: PUR-VIS-005
// Spec: PUR-VIS-006
#[test]
fn a_spotter_never_cleared_holds_the_chase_after_its_cop_left() {
    let mut h = owner_shape();
    assert!(cooling(&step_frames(&mut h, 60.0, false)).is_empty());
    assert_eq!(h.hidden(), 4.0);
    assert_eq!(h.pursuit().state(), State::Active);
    h.report(60.05, Report::Spotter(None)).unwrap();
    assert_eq!(cooling(&step_frames(&mut h, 70.0, false)), vec![64.1]);
}

/// Control: a spotter that stays in the chase with its car keeps the
/// pursuit Active however far the seeing cops are, and in a cooldown it
/// re-spots at once.
// Spec: PUR-ESC-008
// Spec: PUR-SPOT-005
#[test]
fn a_legitimate_spotter_keeps_the_chase_active() {
    let mut h = host(free_roam(), &[]);
    for cop in [1, 2] {
        h.list(cop).unwrap();
    }
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    h.report(0.3, Report::CopSees(1)).unwrap();
    h.report(0.3, Report::CopLost(2)).unwrap();
    chase(&mut h, &[1, 2], &[(1, 280.0), (2, 300.0)]);
    h.report(0.5, Report::Spotter(Some(1))).unwrap();
    assert!(cooling(&step_frames(&mut h, 60.0, false)).is_empty());
    assert_eq!(h.pursuit().state(), State::Active);
    // A cooldown decided elsewhere: the spotter with its car re-spots.
    h.pursuit_mut().lost_sight(60.05).unwrap();
    let out = step_frames(&mut h, 61.0, false);
    assert_eq!(at(&out, |o| *o == Output::CooldownAborted), vec![60.1]);
    assert_eq!(h.pursuit().state(), State::Active);
}

/// TRACED (lane escape, 0x14465dae0 at 0x14465db4f): the nearest-cop search
/// skips a participant without a vehicle, so a chasing cop the caller gives
/// no distance for is not near. With nothing reported yet the hidden time
/// runs out once the allowed time has. Before: CONSTRUCTED "no distance
/// counts as near" held this pursuit for good.
// Proposal: specs/proposals/pursuit-lost-sight-cops-without-a-car.md PUR-ESC-022
// Spec: PUR-ESC-014
#[test]
fn a_chasing_cop_without_a_car_is_not_near() {
    let mut h = host(free_roam(), &[]);
    h.list(1).unwrap();
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    chase(&mut h, &[1], &[]);
    assert_eq!(cooling(&step_frames(&mut h, 20.0, false)), vec![9.2]);
    // The same cop with its car 10 m off holds (PUR-ESC-014).
    let mut h = host(free_roam(), &[]);
    h.list(1).unwrap();
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    chase(&mut h, &[1], &[(1, 10.0)]);
    assert!(cooling(&step_frames(&mut h, 20.0, false)).is_empty());
}

/// As above while another cop, far off, still reports seeing the racer:
/// the car-less chaser is not the near cop, so nothing holds.
// Proposal: specs/proposals/pursuit-lost-sight-cops-without-a-car.md PUR-ESC-022
// Spec: PUR-ESC-012
// Spec: PUR-ESC-019
#[test]
fn a_car_less_chaser_and_a_far_seeing_cop_do_not_hold_the_chase() {
    let mut h = host(free_roam(), &[]);
    for cop in [1, 2] {
        h.list(cop).unwrap();
    }
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    h.report(0.3, Report::CopSees(2)).unwrap();
    chase(&mut h, &[1, 2], &[(2, 300.0)]);
    assert_eq!(cooling(&step_frames(&mut h, 20.0, false)), vec![9.2]);
}

/// TRACED (lane escape, 0x14466d6d7 -> 0x14466d802): in a cooldown a cop
/// without a vehicle does not see the racer, whatever it reports, so it
/// never re-spots and the racer escapes. Before: CONSTRUCTED "no pose counts
/// as close, seeing by its report" re-spotted after MinSpottedTime.
// Proposal: specs/proposals/pursuit-lost-sight-cops-without-a-car.md PUR-SPOT-018
// Spec: PUR-SPOT-006
#[test]
fn a_car_less_cop_reporting_sight_does_not_respot() {
    let mut h = host(free_roam(), &[]);
    h.list(1).unwrap();
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    h.pursuit_mut().lost_sight(1.0).unwrap();
    chase(&mut h, &[], &[]);
    step_frames(&mut h, 1.5, false);
    h.report(1.55, Report::CopSees(1)).unwrap();
    let out = step_frames(&mut h, 120.0, false);
    assert!(at(&out, |o| *o == Output::CooldownAborted).is_empty());
    assert_eq!(evaded(&out).len(), 1);
    // The same cop 10 m off with its car re-spots (PUR-SPOT-004).
    let mut h = host(free_roam(), &[]);
    h.list(1).unwrap();
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    h.pursuit_mut().lost_sight(1.0).unwrap();
    chase(&mut h, &[], &[(1, 10.0)]);
    step_frames(&mut h, 1.5, false);
    h.report(1.55, Report::CopSees(1)).unwrap();
    let out = step_frames(&mut h, 5.0, false);
    assert_eq!(at(&out, |o| *o == Output::CooldownAborted), vec![2.0]);
}

/// TRACED (lane escape, 0x14466d6d7 -> 0x14466d802 with closeness 0): a cop
/// that saw the racer from far off (111 m, closeness 0.1: 2.75 s needed)
/// for 1.5 s and then loses its car keeps reporting sight. Its record now
/// needs the full MaxSpottedTime (closeness 0) while its time falls, so the
/// time it already has never re-spots and the racer escapes. Read as close
/// (closeness 1: MinSpottedTime 0.5 s), the same time would re-spot at once.
// Proposal: specs/proposals/pursuit-lost-sight-cops-without-a-car.md PUR-SPOT-018
// Spec: PUR-SPOT-003
// Spec: PUR-SPOT-004
#[test]
fn a_cop_losing_its_car_mid_sighting_does_not_respot_on_its_time() {
    let mut h = host(free_roam(), &[]);
    h.list(1).unwrap();
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    h.pursuit_mut().lost_sight(1.0).unwrap();
    chase(&mut h, &[], &[(1, 111.0)]);
    step_frames(&mut h, 1.5, false);
    h.report(1.55, Report::CopSees(1)).unwrap();
    let out = step_frames(&mut h, 3.0, false);
    assert!(at(&out, |o| *o == Output::CooldownAborted).is_empty());
    chase(&mut h, &[], &[]);
    let out = step_frames(&mut h, 120.0, false);
    assert!(
        at(&out, |o| *o == Output::CooldownAborted).is_empty(),
        "{out:?}"
    );
    assert_eq!(evaded(&out).len(), 1);
}

/// TRACED (methods 2 and 3 change only a listed cop, 0x144634230 and
/// 0x144630e30): a report naming a cop the host does not list changes
/// nothing. A racer whose listed cop lost him cools down although the
/// client says an unlisted cop sees him; if the client only ever reports
/// unlisted cops, nothing counts as reported and a near chasing cop holds
/// (PUR-ESC-014), a far one does not.
// Spec: PUR-VIS-004
// Spec: PUR-ESC-013
// Spec: PUR-ESC-014
#[test]
fn reports_on_unlisted_cops_neither_hold_nor_release_the_chase() {
    let fresh = || {
        let mut h = host(free_roam(), &[]);
        h.list(1).unwrap();
        h.pursuit_mut()
            .activate(0.2, Activation::NoSurrender)
            .unwrap();
        h
    };
    let mut h = fresh();
    h.report(0.3, Report::CopSees(1)).unwrap();
    chase(&mut h, &[1], &[(1, 10.0)]);
    h.report(1.0, Report::CopLost(1)).unwrap();
    assert_eq!(
        h.report(1.0, Report::CopSees(50)).unwrap().1,
        Effect::NotListed
    );
    assert!(h.seeing().is_empty());
    assert_eq!(cooling(&step_frames(&mut h, 20.0, false)), vec![9.2]);
    // Only unlisted reports, cop 1 near: held.
    let mut h = fresh();
    chase(&mut h, &[1], &[(1, 10.0)]);
    for (t, report) in [(0.3, Report::CopSees(50)), (1.0, Report::CopLost(50))] {
        assert_eq!(h.report(t, report).unwrap().1, Effect::NotListed);
    }
    assert!(cooling(&step_frames(&mut h, 20.0, false)).is_empty());
    // Cop 1 at 300 m: not held.
    let mut h = fresh();
    chase(&mut h, &[1], &[(1, 300.0)]);
    h.report(0.3, Report::CopSees(50)).unwrap();
    assert_eq!(cooling(&step_frames(&mut h, 20.0, false)), vec![9.2]);
}
