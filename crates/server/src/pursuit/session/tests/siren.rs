// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The CopAudioInterface's persistent siren switches (proposal
//! `specs/proposals/police-siren-switch.md`), on the official drag ep2
//! timeline: cop 2257 creates the mode at 0, the activation at +8.902 is
//! world 832.583 (row 41887).

use super::*;

fn drag_ep2() -> Session {
    let (mut s, _) = start(
        401,
        2257,
        range(0, 4),
        &[(Action::ExcessiveSpeeding, 195)],
        None,
    );
    s.audio_tick();
    run(
        &mut s,
        0.1,
        8.9,
        &[
            (
                0.055,
                ClientInput::Visibility {
                    method: 2,
                    participant: 2257,
                },
            ),
            (3.081, ClientInput::IllegalActivity { selector: 1 }),
        ],
    );
    s.audio_tick();
    s
}

/// Before the activation no switch goes out (rows 41422 to 41882 carry
/// pulses only); the activation's send switches the initiating cop's siren
/// on, once (row 41887 `[Some(true), None]`, no later flag-0 record on car
/// 2259 to its deletion).
// Proposal police-siren-switch (a proposal, no spec ID yet): proposed rule, first point.
#[test]
fn the_activation_switches_the_initiating_cops_siren_on_in_its_send() {
    let mut s = drag_ep2();
    assert_eq!(s.take_siren_switches(), vec![]);
    let frame = s
        .decide(8.902, |p, now| {
            p.activate(now, Activation::IgnoredSurrender)
        })
        .unwrap();
    assert!(
        frame
            .carriers
            .contains(&(8.902, logic(Ghost::Mode, 2, &[36])))
    );
    s.audio_tick();
    assert_eq!(s.take_siren_switches(), vec![(2257, true)]);
    run(&mut s, 9.0, 12.0, &[]);
    s.audio_tick();
    assert_eq!(s.take_siren_switches(), vec![]);
}

/// A cop added to an active pursuit gets its siren at the add (car 3576
/// at 995.184, the row of its chase goal); a cop added before the
/// activation waits for it, then switches on with the others.
// Proposal police-siren-switch (a proposal, no spec ID yet): proposed rule, second point.
#[test]
fn a_cop_added_after_the_activation_switches_on_at_its_add() {
    let (mut s, _) = start(401, 4046, range(0, 4), &[(Action::CopSmash, 150)], None);
    s.audio_tick();
    run(&mut s, 0.1, 8.2, &vis(&[(0.043, true, 4046)]));
    s.audio_tick();
    s.decide(8.3, |p, now| p.activate(now, Activation::IgnoredSurrender))
        .unwrap();
    s.audio_tick();
    assert_eq!(s.take_siren_switches(), vec![(4046, true)]);
    run(&mut s, 8.4, 18.8, &[]);
    s.join_cop(18.9, 4355).unwrap();
    assert_eq!(s.take_siren_switches(), vec![(4355, true)]);
    s.audio_tick();
    assert_eq!(s.take_siren_switches(), vec![]);
}

/// The add and the activation in one send are one switch per cop.
// Proposal police-siren-switch (a proposal, no spec ID yet): proposed rule, first and second points.
#[test]
fn an_add_in_the_activations_send_is_switched_on_once() {
    let (mut s, _) = start(401, 4046, range(0, 4), &[(Action::CopSmash, 150)], None);
    s.audio_tick();
    run(&mut s, 0.1, 8.2, &vis(&[(0.043, true, 4046)]));
    s.audio_tick();
    s.decide(8.3, |p, now| p.activate(now, Activation::IgnoredSurrender))
        .unwrap();
    run(&mut s, 8.4, 18.8, &[]);
    // The add's switch is queued first; the tick's switch of the same cop
    // is the same dirty value.
    s.join_cop(18.9, 4355).unwrap();
    s.audio_tick();
    assert_eq!(s.take_siren_switches(), vec![(4355, true), (4046, true)]);
}

/// The ChaseInterface's drop takes the cop off the mode's participants and
/// its siren off (car 2064 `[Some(false), None]` at 793.784, the row of
/// its pursuit's drop); the remaining cop keeps its siren.
// Proposal police-siren-switch (a proposal, no spec ID yet): proposed rule, third point.
#[test]
fn a_dropped_cop_is_switched_off() {
    let (mut s, _) = start(
        401,
        2257,
        range(0, 4),
        &[(Action::ExcessiveSpeeding, 195)],
        None,
    );
    let inputs = two_cop_inputs(2257);
    run(&mut s, 0.1, 8.9, &inputs[..1]);
    s.decide(8.902, |p, now| {
        p.activate(now, Activation::IgnoredSurrender)
    })
    .unwrap();
    s.audio_tick();
    run(&mut s, 9.0, 9.9, &[]);
    s.join_cop(10.0, 3000).unwrap();
    assert_eq!(s.take_siren_switches(), vec![(2257, true), (3000, true)]);
    run(&mut s, 10.1, 51.0, &inputs[1..4]);
    let frame = s
        .chase_frame(51.05, &BTreeMap::from([(2257, 50.0), (3000, 900.0)]))
        .unwrap();
    assert_eq!(frame.left, [3000]);
    s.audio_tick();
    assert_eq!(s.take_siren_switches(), vec![(3000, false)]);
}

/// A pursuit that never activates switches nothing on (drag mode 2091 and
/// car 2064: pulses and one off at its drop, never flag 0 true).
// Proposal police-siren-switch (a proposal, no spec ID yet): proposed rule, fourth point.
#[test]
fn a_pursuit_that_never_activates_switches_nothing_on() {
    let mut s = drag_ep2();
    run(&mut s, 9.0, 12.0, &[]);
    s.audio_tick();
    assert!(s.take_siren_switches().iter().all(|&(_, on)| !on));
    assert_eq!(s.pursuit().activated(), None);
}
