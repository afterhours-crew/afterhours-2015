// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Transition tests: the official client visibility reports of six
//! episodes (research `tools/conformance/fixtures/pursuit-order-*.json`,
//! times from creation, cop ids of the decode) drive the host in 100 ms
//! frames; the cooldowns and re-spots it decides are compared with the same
//! episodes' official `[47, 48, 50]` and `[54, 56, 57]` rows. Activation is
//! the official one (not decided by the host). Offence tests are
//! constructed from the rule the fixtures measure.
use super::*;
use crate::pursuit::tests::rules;
use nfs_content::pursuit::{Activation, HeatRange};

fn timings() -> EscapeTimings {
    EscapeTimings {
        time_hidden_until_cooldown: 4.0,
        time_before_cooldown_allowed: 5.0,
        min_spotted_time: 0.5,
        max_spotted_time: 3.0,
        surrender_request_min_time: 5.0,
        surrender_request_max_time: 7.0,
        min_surrender_prompt_time: 4.0,
        bust_time: 4.0,
        bust_escape_time: 2.0,
        loudhailer_busting_threshold: 0.6,
        busting_enabled: false,
        target_spot: nfs_content::pursuit::TargetSpot::INSTALLED,
        lost_sight: nfs_content::pursuit::LostSight::INSTALLED,
    }
}

fn host(range: HeatRange, remembered: &[(Action, i32)]) -> Host {
    let (pursuit, _) = Pursuit::create(rules(), 0.0, range, remembered, None).unwrap();
    Host::new(pursuit, timings()).unwrap()
}

#[derive(Clone, Copy)]
enum In {
    Vis(bool, u16),
    Activate(Activation),
}

/// Drive the host in 100 ms frames from creation, as the session must
/// (module docs): the reports that arrived since the last frame go in at
/// their arrival time, before the clock runs to the frame. An activation
/// (the host's own decision) comes at its official time between them.
/// Returns every output with the time it was decided.
fn run(host: &mut Host, end: f64, inputs: &[(f64, In)]) -> Vec<(f64, Output)> {
    let mut out = Vec::new();
    let mut next = 0;
    let mut ms = 0_i64;
    while ms <= (end * 1000.0).round() as i64 {
        let now = ms as f64 / 1000.0;
        let mut reports = Vec::new();
        while next < inputs.len() && inputs[next].0 <= now + 1e-9 {
            let (t, input) = inputs[next];
            if let In::Vis(_, cop) = input {
                // CONSTRUCTED: every reporting cop is on the CopMap and in
                // the TargetVisibility map from its first report, 10 m from
                // the racer (no poses: the reports alone decide).
                host.list(cop).unwrap();
            }
            match input {
                In::Vis(true, cop) => reports.push((t, Report::CopSees(cop))),
                In::Vis(false, cop) => reports.push((t, Report::CopLost(cop))),
                In::Activate(cause) => {
                    out.extend(applied(host.frame(t, &std::mem::take(&mut reports))));
                    let produced = host.pursuit_mut().activate(t, cause).unwrap();
                    out.extend(produced.into_iter().map(|o| (t, o)));
                }
            }
            next += 1;
        }
        near(host);
        out.extend(applied(host.frame(now, &reports)));
        ms += 100;
    }
    out
}

/// The listed cops chase the racer from 10 m (CONSTRUCTED, `run`).
fn near(host: &mut Host) {
    let cops: BTreeSet<u16> = host.listed().keys().copied().collect();
    host.set_chasing(&cops);
    host.set_geometry(0.0, cops.iter().map(|&c| (c, 10.0)).collect());
}

/// A frame's outputs, every report applied.
fn applied(frame: Result<Frame, Refused>) -> Vec<(f64, Output)> {
    let frame = frame.unwrap();
    assert_eq!(frame.refused().count(), 0, "{frame:?}");
    frame.outputs
}

fn at(out: &[(f64, Output)], wanted: impl Fn(&Output) -> bool) -> Vec<f64> {
    out.iter()
        .filter(|(_, o)| wanted(o))
        .map(|(t, _)| *t)
        .collect()
}

fn vis(list: &[(f64, bool, u16)]) -> Vec<(f64, In)> {
    list.iter()
        .map(|&(t, seen, cop)| (t, In::Vis(seen, cop)))
        .collect()
}

fn close(ours: &[f64], official: &[f64], tolerance: f64) {
    assert_eq!(
        ours.len(),
        official.len(),
        "ours {ours:?}, official {official:?}"
    );
    for (a, b) in ours.iter().zip(official) {
        assert!((a - b).abs() <= tolerance, "ours {a}, official {b}");
    }
}

fn free_roam() -> HeatRange {
    HeatRange {
        minimum: 0,
        maximum: 4,
    }
}
fn tt020() -> HeatRange {
    HeatRange {
        minimum: 5,
        maximum: 7,
    }
}

/// Drag ep2 (mode 2381): cooldown 4.2 s after cop 2257's last report at
/// 46.482, re-spot after 51.485, second cooldown after 150.224.
// Spec: PUR-COOL-004 (partly: only the first test asserts the host's frame; the others allow 0.3 s around the capture's row times, which are not the host's times.)
// Spec: PUR-SPOT-015 (partly: the spotted time is not read; only the re-spot time that follows from it is asserted.)
#[test]
fn drag_ep2_visibility_decides_both_cooldowns_and_the_respot() {
    let mut h = host(free_roam(), &[(Action::ExcessiveSpeeding, 195)]);
    let mut inputs = vis(&[
        (0.055, true, 2257),
        (46.315, false, 2257),
        (46.348, true, 2257),
        (46.482, false, 2257),
        (51.485, true, 2257),
        (51.919, false, 2257),
        (51.985, true, 2257),
        (52.485, false, 2257),
        (52.718, true, 2257),
        (52.986, false, 2257),
        (53.113, true, 2257),
        (133.755, false, 2257),
        (133.821, true, 2257),
        (147.885, false, 2257),
        (148.957, true, 2257),
        (149.324, false, 2257),
        (149.49, true, 2257),
        (150.224, false, 2257),
    ]);
    inputs.push((8.902, In::Activate(Activation::IgnoredSurrender)));
    inputs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let out = run(&mut h, 160.0, &inputs);
    let cooldowns = at(&out, |o| matches!(o, Output::CooldownStarted { .. }));
    close(&cooldowns, &[50.7, 154.399], 0.3);
    // The re-spot's timing needs the poses (`respot_fixtures`, drag ep2
    // 52.202 among them); here the constructed 10 m only checks there is one.
    let respots = at(&out, |o| *o == Output::CooldownAborted);
    assert_eq!(respots.len(), 1, "{respots:?}");
    // The official re-spot (52.202) comes before the second seeing stretch
    // alone reaches MinSpottedTime (51.985 + 0.5): the spotted time of the
    // first stretch shrinks over the 51.919-51.985 loss but is not reset.
    assert!(respots[0] < 51.985 + 0.5, "{respots:?}");
}

/// E1026 ep3 (2386): the 2.7 s gap at 10.823-13.552 stays under 4 s; the
/// cooldown follows the last report at 15.452 (cop 1214's later method 3
/// names a cop that never reported seeing).
// Spec: PUR-COOL-004 (partly: only the first test asserts the host's frame; the others allow 0.3 s around the capture's row times, which are not the host's times.)
// Spec: PUR-COOL-005
#[test]
fn e1026_ep3_short_gaps_do_not_start_a_cooldown() {
    let mut h = host(free_roam(), &[]);
    let mut inputs = vis(&[
        (0.063, true, 1115),
        (4.389, false, 1115),
        (5.723, true, 1115),
        (6.823, false, 1115),
        (6.99, true, 1115),
        (7.156, false, 1115),
        (8.19, true, 1115),
        (8.323, false, 1115),
        (8.356, true, 1115),
        (10.823, false, 1115),
        (13.552, true, 1115),
        (14.819, false, 1115),
        (15.119, true, 1115),
        (15.286, false, 1115),
        (15.319, true, 1115),
        (15.452, false, 1115),
        (15.519, false, 1214),
    ]);
    inputs.push((0.201, In::Activate(Activation::NoSurrender)));
    inputs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let out = run(&mut h, 25.0, &inputs);
    close(
        &at(&out, |o| matches!(o, Output::CooldownStarted { .. })),
        &[19.599],
        0.3,
    );
    assert!(at(&out, |o| *o == Output::CooldownAborted).is_empty());
}

/// MRO ep2 (2926, busted): two hidden stretches of 0.9 and 0.5 s, no
/// cooldown.
// Spec: PUR-COOL-005
#[test]
fn mro_ep2_has_no_cooldown() {
    let mut h = host(
        HeatRange {
            minimum: 0,
            maximum: 8,
        },
        &[],
    );
    let mut inputs = vis(&[
        (0.042, true, 1694),
        (1.841, false, 1694),
        (2.074, true, 1694),
        (2.208, false, 1694),
        (2.241, true, 1694),
        (20.076, false, 1694),
        (20.976, true, 1694),
        (22.476, false, 1694),
        (22.943, true, 1694),
    ]);
    inputs.push((0.099, In::Activate(Activation::NoSurrender)));
    inputs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let out = run(&mut h, 29.4, &inputs);
    assert!(at(&out, |o| matches!(o, Output::CooldownStarted { .. })).is_empty());
}

/// TT020_nar instances: ep4 (6892) hidden from 4.075 s, so the creation
/// bound (9.0 s) decides; ep5 (7108) and ep6 (7315) are decided by the
/// hidden time (6.869 + 4, 6.104 + 4). Each then evades at visual heat 3
/// (20 s).
// Spec: PUR-COOL-003 (partly: compares TT020 ep4's cooldown to its capture time without reading either timer)
// Spec: PUR-COOL-004 (partly: only the first test asserts the host's frame; the others allow 0.3 s around the capture's row times, which are not the host's times.)
#[test]
fn tt020_cooldowns_follow_the_creation_bound_or_the_hidden_time() {
    for (reports, official, end) in [
        (
            vec![
                (0.012, false, 6866),
                (0.11, true, 6866),
                (4.075, false, 6866),
            ],
            9.002,
            29.004,
        ),
        (
            vec![
                (0.068, true, 7067),
                (3.335, false, 7067),
                (5.335, true, 7067),
                (6.869, false, 7067),
            ],
            10.998,
            30.998,
        ),
        (
            vec![
                (0.038, true, 7287),
                (1.671, false, 7287),
                (2.405, true, 7287),
                (2.904, false, 7287),
                (6.004, true, 7287),
                (6.104, false, 7287),
            ],
            10.199,
            30.198,
        ),
    ] {
        let (pursuit, _) = Pursuit::create(
            rules(),
            0.0,
            tt020(),
            &[(Action::Speeding, 50)],
            Some(Activation::Instance),
        )
        .unwrap();
        let mut h = Host::new(pursuit, timings()).unwrap();
        let out = run(&mut h, end + 0.5, &vis(&reports));
        close(
            &at(&out, |o| matches!(o, Output::CooldownStarted { .. })),
            &[official],
            0.3,
        );
        close(
            &at(&out, |o| {
                *o == Output::Ended(crate::pursuit::Outcome::Evaded)
            }),
            &[end],
            0.3,
        );
    }
}

/// TT020 ep6 (mode 7315) on the host's walks (police-r15, `Host::walk`):
/// the escape update runs once per 1/30 s walk with f32(1/30) s, each
/// report read on the first walk at or after its arrival. Cop 7287's
/// method 3 at +6.104 is read on walk 184 (+6.133); from there the hidden
/// time falls from 4.0 by f32(1/30) a walk, and the cooldown starts on the
/// walk it reaches 0, +10.1, not on a 50 or 100 ms tick (the run-integ
/// story's +10.35 after its creation with the fine of a later walk first).
/// Official: `[47, 48, 50]` at +10.199 (row 54227), the timer's start
/// +10.293 after the root's.
// Spec: PUR-ESC-001 (partly: asserts the initial hidden time, without reading the initial allowed time)
// Spec: PUR-ESC-002 (partly: asserts the cooldown frame and idle clock, but does not inspect every intermediate decrement)
// Spec: PUR-ESC-016 (partly: "stops at zero" is not asserted. The expected walk is worked out in the test with the same clamp as the code, and no assertion reads the hidden time: a hidden time that went below zero would pass.)
// Spec: PUR-COOL-001
// Spec: PUR-COOL-004 (partly: only the first test asserts the host's frame; the others allow 0.3 s around the capture's row times, which are not the host's times.)
#[test]
fn tt020_ep6_cools_down_on_the_walk_the_hidden_time_runs_out() {
    let (pursuit, _) = Pursuit::create(
        rules(),
        0.0,
        tt020(),
        &[(Action::Speeding, 50)],
        Some(Activation::Instance),
    )
    .unwrap();
    let mut h = Host::new(pursuit, timings()).unwrap();
    let reports = [
        (0.038, true),
        (1.671, false),
        (2.405, true),
        (2.904, false),
        (6.004, true),
        (6.104, false),
    ];
    let mut out = Vec::new();
    let mut next = 0;
    for k in 1..=400_u32 {
        let walk = f64::from(k) / 30.0;
        while next < reports.len() && reports[next].0 <= walk {
            let (t, seen) = reports[next];
            h.list(7287).unwrap();
            let report = if seen {
                Report::CopSees(7287)
            } else {
                Report::CopLost(7287)
            };
            let (produced, _) = h.report(t, report).unwrap();
            out.extend(produced.into_iter().map(|o| (t, o)));
            next += 1;
        }
        near(&mut h);
        out.extend(h.walk(walk).unwrap().into_iter().map(|o| (walk, o)));
    }
    // The walks the hidden time takes from 4.0 to 0 in f32.
    let mut hidden = 4.0_f32;
    let mut n = 0;
    while hidden > 0.0 {
        let left = hidden - crate::pursuit::tracker::WALK_SECONDS;
        hidden = if left > 0.0 { left } else { 0.0 };
        n += 1;
    }
    let cooled = at(&out, |o| matches!(o, Output::CooldownStarted { .. }));
    assert_eq!(cooled, [f64::from(183 + n) / 30.0], "{n} walks");
    // Official: the row of the host's send at +10.199; the decision came
    // on one of the walks since its previous send 100 ms before (three
    // walks per send, research note §11.48), so in (+10.099, +10.199].
    assert!(
        cooled[0] > 10.199 - 0.1 && cooled[0] <= 10.199,
        "{cooled:?}: not a walk of the send at +10.199"
    );
    // The machine's clock alone runs no frame.
    let mut h = host(tt020(), &[(Action::Speeding, 50)]);
    h.clock(20.0).unwrap();
    assert_eq!(h.hidden(), 4.0);
}

/// Manu mode 4920 (grounding `pursuit-tl-ref-manu.tsv`, created 978.290,
/// `[36]` 978.488): cop 3516 loses the racer at +2.089 and sees it again at
/// +8.958, 0.042 s before the creation bound (+9.0). The official host
/// started no cooldown there; its first cooldown is at +14.709. The
/// reports of a frame are applied before its update, which keeps the
/// allowed and hidden times from firing there. The host then cools down
/// about 4 s after the method 3 at +13.524 (+17.6): the method 2 and 3 at
/// +15.257 and +15.291 fall in one 100 ms frame, so that frame sees no cop
/// (frame-discrete, module docs; before, at their arrival times, they
/// restarted the hidden time and the cooldown came at +19.291). The
/// official cooldown is still 2.8 s earlier than the method 3 at +13.524
/// allows with the cop near (research section 11.2): with these reports
/// alone the reset conditions cannot explain it; whether the cop was over
/// `CooldownDistThreshold` needs its pose (no Manu cop pose is in this
/// test).
// Spec: PUR-COOL-012 (partly: the cop's distance is constructed; see the end of this file for the official +14.709.)
#[test]
fn manu_4920_sees_the_racer_again_just_before_the_creation_bound() {
    let mut h = host(
        HeatRange {
            minimum: 0,
            maximum: 8,
        },
        &[],
    );
    let mut inputs = vis(&[
        (0.022, true, 3516),
        (1.322, false, 3516),
        (1.390, true, 3516),
        (2.089, false, 3516),
        (8.958, true, 3516),
        (9.292, false, 3516),
        (9.524, true, 3516),
        (9.657, false, 3516),
        (9.690, true, 3516),
        (10.158, false, 3516),
        (10.192, true, 3516),
        (10.525, false, 3516),
        (11.425, true, 3516),
        (11.790, false, 3516),
        (11.824, true, 3516),
        (11.957, false, 3516),
        (11.991, true, 3516),
        (12.624, false, 3516),
        (12.658, true, 3516),
        (12.691, false, 3516),
        (12.791, true, 3516),
        (12.858, false, 3516),
        (13.058, true, 3516),
        (13.124, false, 3516),
        (13.491, true, 3516),
        (13.524, false, 3516),
        (15.257, true, 3516),
        (15.291, false, 3516),
    ]);
    inputs.push((0.198, In::Activate(Activation::NoSurrender)));
    inputs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let out = run(&mut h, 22.0, &inputs);
    let cooldowns = at(&out, |o| matches!(o, Output::CooldownStarted { .. }));
    assert!(
        cooldowns.first().is_none_or(|t| *t >= 14.709),
        "no cooldown before the official one: {cooldowns:?}"
    );
    close(&cooldowns, &[17.6], 0.05);
}

/// The creation bound alone: never seen, activated at once, the cooldown
/// 9.2 s after creation (official e1026 985, manu 1457/1897, mro 2517:
/// 9.0-9.1 s at the official host's frames). In f32 the allowed time 5.0
/// less fifty 0.1 s frames, and the hidden time 4.0 less forty, each stay a
/// hair above 0, so each takes one frame more (the traced arithmetic,
/// `subss`; module docs).
// Spec: PUR-ESC-003 (partly: no assertion reads the allowed time ("falls by dt"); the 9.2 s is the server's own arithmetic on a constructed 0.1 s grid.)
// Spec: PUR-COOL-003 (partly: checks when the cooldown starts on a constructed 0.1 s grid without reading either timer)
#[test]
fn an_unseen_pursuit_cools_down_nine_seconds_after_creation() {
    let mut h = host(free_roam(), &[]);
    let out = run(
        &mut h,
        12.0,
        &[(0.5, In::Activate(Activation::NoSurrender))],
    );
    assert_eq!(
        at(&out, |o| matches!(o, Output::CooldownStarted { .. })),
        vec![9.2]
    );
}

/// Offence reports that reach the host: fined at the descriptor amount,
/// none during cooldown or after the end (the fixtures' 7 inactive
/// reports). The host applies no FineLimit: that is the racer's tracker's
/// (one limiter per racer, TRACED 0x14462ca20), run by the caller before
/// the report, so the CopSmash 1.5 s after the last one here stands for a
/// report that limiter passed, and is charged. The fixtures' 7
/// FineLimit-refused reports are checked through the tracker first in
/// `the_fixtures_limited_reports_never_reach_the_host`.
// Spec: PUR-FIN-AMT-001 (partly: only the CopSmash, VehicleCollision, ObjectSmash and VehicleNearMiss rows)
// Spec: PUR-FIN-LIM-008
// Spec: PUR-FIN-TOP-003 (partly: only the IgnoredSurrender row at 625)
// Spec: PUR-OFF-RPT-001 (partly: asserts fines for four already-decoded offence kinds; the client calls are not decoded by this test)
#[test]
fn offence_reports_are_fined_unless_inactive() {
    let mut h = host(free_roam(), &[(Action::Speeding, 50)]);
    let mut fines = Vec::new();
    let mut push = |out: Vec<Output>| {
        fines.extend(out.into_iter().filter_map(|o| match o {
            Output::Fine { action, amount } => Some((action, amount)),
            _ => None,
        }))
    };
    for (t, offence) in [
        (0.5, Offence::CopSmash),
        (0.5, Offence::VehicleCollision),
        (1.0, Offence::ObjectSmash),
        (1.2, Offence::ObjectSmash),
        (2.0, Offence::CopSmash),
        (3.0, Offence::NearMiss),
    ] {
        let (out, effect) = h.report(t, Report::Offence(offence)).unwrap();
        assert_eq!(effect, Effect::Applied);
        push(out);
    }
    assert_eq!(
        fines,
        vec![
            (Action::CopSmash, 150),
            (Action::VehicleCollision, 75),
            (Action::ObjectSmash, 100),
            (Action::ObjectSmash, 100),
            (Action::CopSmash, 150),
            // 625 is heat 2, above SurrenderHeatLevelThreshold: BustingEnabled
            // activates the mode (0x14466b42c), whose IgnoredSurrender report
            // tops nothing up.
            (Action::IgnoredSurrender, 0),
            (Action::VehicleNearMiss, 25),
        ]
    );
    // Active (BustingEnabled at 500), then unseen into cooldown: an
    // offence there is not fined.
    assert_eq!(h.pursuit().state(), State::Active);
    let out = frames(&mut h, 9.4);
    assert!(
        out.iter()
            .any(|(_, o)| matches!(o, Output::CooldownStarted { .. }))
    );
    let (out, effect) = h.report(9.5, Report::Offence(Offence::CopSmash)).unwrap();
    assert_eq!(effect, Effect::Inactive);
    assert!(!out.iter().any(|o| matches!(o, Output::Fine { .. })));
}

/// How `tools/conformance/pursuit_rules.py` classes an official offence
/// report: fined (F), refused by the FineLimit (L), in cooldown or after
/// the end (I), unexplained while spotted (U).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Class {
    F,
    L,
    I,
    U,
}
use Class::{F, I, L, U};

/// `pursuit-order-drag-ep4-escape.json`: 93 fined, 3 limited, 1 inactive.
const DRAG_EP4: &[(f64, u8, Class)] = &[
    (3.876, 1, F),
    (25.311, 8, F),
    (64.106, 4, F),
    (64.106, 8, F),
    (88.176, 4, F),
    (88.176, 8, F),
    (106.074, 4, F),
    (106.074, 8, F),
    (109.935, 1, F),
    (122.17, 4, F),
    (122.17, 8, F),
    (126.203, 4, L),
    (126.203, 8, L),
    (137.111, 1, F),
    (139.4, 1, F),
    (155.967, 1, F),
    (159.234, 0, F),
    (162.67, 1, F),
    (173.339, 4, F),
    (173.339, 8, F),
    (177.974, 1, F),
    (192.643, 1, F),
    (196.303, 4, F),
    (196.303, 8, F),
    (221.372, 1, F),
    (257.739, 1, F),
    (258.674, 4, F),
    (258.674, 8, F),
    (276.034, 1, F),
    (324.773, 1, F),
    (330.473, 1, F),
    (349.542, 4, F),
    (349.542, 8, F),
    (351.869, 1, F),
    (370.209, 4, F),
    (370.209, 8, F),
    (398.071, 4, F),
    (398.071, 8, F),
    (438.067, 0, F),
    (439.434, 4, F),
    (439.434, 8, F),
    (485.21, 1, F),
    (512.24, 1, F),
    (524.242, 1, F),
    (525.108, 4, F),
    (525.108, 8, F),
    (535.241, 1, F),
    (573.101, 0, F),
    (581.51, 8, F),
    (677.776, 4, F),
    (680.608, 4, L),
    (704.237, 1, F),
    (706.707, 1, F),
    (708.974, 1, F),
    (732.405, 1, F),
    (732.539, 4, F),
    (732.539, 8, F),
    (742.675, 4, F),
    (742.675, 8, F),
    (763.406, 1, F),
    (780.834, 4, F),
    (780.834, 8, F),
    (781.402, 1, F),
    (807.64, 1, F),
    (816.769, 1, F),
    (834.975, 1, F),
    (862.009, 1, F),
    (877.438, 1, F),
    (925.904, 1, F),
    (978.934, 1, F),
    (985.34, 4, F),
    (985.34, 8, F),
    (994.907, 1, F),
    (1036.707, 0, F),
    (1058.309, 4, F),
    (1058.309, 8, F),
    (1105.274, 0, F),
    (1115.972, 1, F),
    (1117.639, 1, F),
    (1133.47, 4, F),
    (1133.47, 8, F),
    (1149.044, 4, F),
    (1149.044, 8, F),
    (1167.34, 1, F),
    (1216.57, 1, F),
    (1237.173, 1, F),
    (1247.645, 4, F),
    (1247.645, 8, F),
    (1276.277, 1, F),
    (1282.109, 1, F),
    (1285.642, 4, F),
    (1285.642, 8, F),
    (1293.272, 1, F),
    (1304.502, 4, F),
    (1304.502, 8, F),
    (1322.938, 1, F),
    (1362.534, 1, I),
];
/// `pursuit-order-mro-ep2-busted.json`: 4 fined, 1 limited.
const MRO_EP2: &[(f64, u8, Class)] = &[
    (17.543, 4, F),
    (18.443, 8, F),
    (21.943, 8, L),
    (24.376, 4, F),
    (24.376, 8, F),
];
/// `pursuit-order-mro-ep3-roadblocks.json`: 35 fined, 3 limited, 2 inactive, 2 unexplained.
const MRO_EP3: &[(f64, u8, Class)] = &[
    (5.783, 4, U),
    (6.05, 8, U),
    (17.42, 1, F),
    (39.387, 8, F),
    (39.387, 4, F),
    (46.222, 4, F),
    (62.992, 4, F),
    (80.286, 8, F),
    (80.286, 4, F),
    (91.124, 4, F),
    (103.418, 8, F),
    (103.418, 4, F),
    (131.022, 8, F),
    (131.022, 4, F),
    (146.39, 8, F),
    (146.39, 4, F),
    (148.689, 8, L),
    (148.689, 4, L),
    (149.691, 1, F),
    (158.854, 1, F),
    (160.721, 1, F),
    (167.889, 1, F),
    (170.055, 1, F),
    (182.518, 8, F),
    (182.518, 4, F),
    (193.058, 8, F),
    (193.058, 4, F),
    (206.39, 4, F),
    (215.889, 1, F),
    (244.285, 4, F),
    (246.852, 4, L),
    (250.42, 1, F),
    (251.488, 8, F),
    (254.887, 4, F),
    (256.157, 1, F),
    (259.286, 1, F),
    (261.121, 1, F),
    (263.256, 1, F),
    (268.062, 1, F),
    (278.255, 1, F),
    (288.089, 1, I),
    (299.592, 1, I),
];

/// The world loop's composition (`net::players::pursuits`): every
/// official `illegalactivityplb` report of the three fixtures with
/// FineLimit-refused reports (research `tools/conformance/fixtures/
/// pursuit-order-{drag-ep4-escape,mro-ep2-busted,mro-ep3-roadblocks}.json`,
/// times from creation, selector 0 = the near-miss call) goes through the
/// racer's tracker in a pursuit, and only a passed one reaches the host.
/// The tracker refuses exactly the 7 reports the fixtures class as limited
/// (3 + 1 + 3; the slot is the last passed report's time, so the inactive
/// and unexplained reports move it too, as the limiter runs before fineAdd,
/// 0x144630216 then 0x144630248), and the host fines each of the 132 fined
/// ones at the descriptor amount. The inactive and unexplained reports are
/// not given to this host (no cooldown is driven here; their host rule is
/// `offence_reports_are_fined_unless_inactive`).
// Spec: PUR-FIN-AMT-001 (partly: only the CopSmash, VehicleCollision, ObjectSmash and VehicleNearMiss rows)
// Spec: PUR-FIN-LIM-001 (partly: only the offences of the official reports (CopSmash, VehicleCollision, near miss), asserted as limiter refusals)
#[test]
fn the_fixtures_limited_reports_never_reach_the_host() {
    use crate::pursuit::tracker::{Event, Tracker, tests::road};
    for (name, reports, limited, fined) in [
        ("drag ep4", DRAG_EP4, 3, 93),
        ("mro ep2", MRO_EP2, 1, 4),
        ("mro ep3", MRO_EP3, 3, 35),
    ] {
        let mut tracker = Tracker::new(rules(), road());
        tracker.sighting(-1.0, 1);
        let start = tracker.offence(-1.0, Action::Speeding, 0);
        assert!(
            matches!(start[..], [Event::Start { .. }]),
            "{name}: {start:?}"
        );
        assert!(tracker.in_pursuit());
        let mut h = host(free_roam(), &[]);
        h.report(0.0, Report::CopSees(1)).unwrap();
        let (mut refused, mut charged) = (Vec::new(), 0);
        for &(t, selector, class) in reports {
            let offence = match selector {
                0 => Offence::NearMiss,
                1 => Offence::ObjectSmash,
                4 => Offence::CopSmash,
                8 => Offence::VehicleCollision,
                _ => unreachable!(),
            };
            let action = offence.action();
            let passed = tracker
                .offence(t, action, 0)
                .contains(&Event::Fine { action, passed: 0 });
            if !passed {
                refused.push((t, selector));
                assert_eq!(class, L, "{name}: report at {t} refused");
                continue;
            }
            assert_ne!(class, L, "{name}: limited report at {t} passed");
            if class != F {
                continue;
            }
            let (out, effect) = h.report(t, Report::Offence(offence)).unwrap();
            assert_eq!(effect, Effect::Applied, "{name}: {t}");
            let amount = rules().fine(action).amount;
            assert!(
                out.contains(&Output::Fine { action, amount }),
                "{name}: {t} {out:?}"
            );
            charged += 1;
        }
        assert_eq!(refused.len(), limited, "{name}: {refused:?}");
        assert_eq!(charged, fined, "{name}");
    }
}

/// Host frames every 100 ms from the host's last frame to `end`, the
/// listed cops near (`near`): every output with its frame time.
fn frames(h: &mut Host, end: f64) -> Vec<(f64, Output)> {
    step_frames(h, end, true)
}
/// Host frames every 100 ms after the host's last frame and clock to
/// `end`, with the listed cops near (`near`) or the geometry as it is.
fn step_frames(h: &mut Host, end: f64, set_near: bool) -> Vec<(f64, Output)> {
    let mut out = Vec::new();
    let mut ms =
        ((h.frame_clock.unwrap_or(h.pursuit().created()) * 1000.0).round() as i64 / 100 + 1) * 100;
    while ms < (h.pursuit.now * 1000.0).round() as i64 {
        ms += 100;
    }
    while ms <= (end * 1000.0).round() as i64 {
        if set_near {
            near(h);
        }
        out.extend(applied(h.frame(ms as f64 / 1000.0, &[])));
        ms += 100;
    }
    out
}
fn cooling(out: &[(f64, Output)]) -> Vec<f64> {
    at(out, |o| matches!(o, Output::CooldownStarted { .. }))
}

/// The host's own removal of a cop takes it out of the TargetVisibility
/// map (drag ep4: cops stop reporting without a method 3); a cop's spotted
/// time grows while it sees and shrinks while it does not (TRACED
/// 0x14466d530, module docs; before, police-r13 integ, it only grew).
// Spec: PUR-VIS-003 (partly: the test cannot tell "lost" (state 1) from "added" (state 0) or from off the map, and that difference decides PUR-ESC-014.)
// Spec: PUR-VIS-005 (partly: asserts map removal and ignored reports without checking the outgoing notification)
// Spec: PUR-VIS-007
// Spec: PUR-SPOT-003 (partly: the spotted time is not read; only the re-spot time that follows from it is asserted.)
// Spec: PUR-SPOT-015 (partly: the spotted time is not read; only the re-spot time that follows from it is asserted.)
// Spec: PUR-SPOT-004 (partly: exercises the near case without comparing re-spot times at multiple distances)
#[test]
fn removed_cops_stop_seeing_and_spotting_time_accumulates() {
    let mut h = host(free_roam(), &[]);
    for cop in [7, 8, 9] {
        h.list(cop).unwrap();
    }
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    h.report(0.3, Report::CopSees(7)).unwrap();
    h.report(0.3, Report::CopSees(8)).unwrap();
    assert!(cooling(&frames(&mut h, 5.0)).is_empty());
    h.report(5.0, Report::CopLost(7)).unwrap();
    h.report(5.0, Report::CopRemoved(8)).unwrap();
    assert!(h.seeing().is_empty());
    assert!(!h.listed().contains_key(&8));
    // The removed cop's report changes nothing.
    assert_eq!(
        h.report(5.05, Report::CopSees(8)).unwrap().1,
        Effect::NotListed
    );
    // The allowed time keeps it full to the frame at 5.1 and 41 frames of
    // 0.1 s run the 4 s out (f32, `an_unseen_pursuit_cools_down_...`).
    assert_eq!(cooling(&frames(&mut h, 9.5)), vec![9.2]);
    // 0.3 s seen, 0.2 s lost (down to 0.1 s), seen again: the re-spot once
    // it is back at MinSpottedTime 0.5 s (near: close), five frames later.
    frames(&mut h, 10.0);
    h.report(10.0, Report::CopSees(9)).unwrap();
    frames(&mut h, 10.3);
    h.report(10.3, Report::CopLost(9)).unwrap();
    frames(&mut h, 10.5);
    h.report(10.5, Report::CopSees(9)).unwrap();
    let out = frames(&mut h, 11.5);
    assert_eq!(at(&out, |o| *o == Output::CooldownAborted), vec![10.9]);
}

/// Seeing time counts only inside a cooldown: a re-spot while a cop still
/// sees, then a cooldown the caller decides, starts it at zero.
// Spec: PUR-ESC-003 (partly: no assertion reads the allowed time ("falls by dt"); the 9.2 s is the server's own arithmetic on a constructed 0.1 s grid.)
// Spec: PUR-SPOT-009 (partly: asserts the next re-spot time rather than reading the accumulator at entry)
#[test]
fn a_caller_cooldown_after_a_respot_counts_seeing_time_afresh() {
    let mut h = host(free_roam(), &[]);
    h.list(1).unwrap();
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    h.report(0.3, Report::CopSees(1)).unwrap();
    frames(&mut h, 1.0);
    h.report(1.0, Report::CopLost(1)).unwrap();
    // The allowed time keeps the hidden time full to 5.1 s.
    assert_eq!(cooling(&frames(&mut h, 10.0)), vec![9.2]);
    h.report(10.0, Report::CopSees(1)).unwrap();
    assert_eq!(
        at(&frames(&mut h, 10.5), |o| *o == Output::CooldownAborted),
        vec![10.5]
    );
    // Cop 1 still sees; the caller starts a cooldown of its own.
    frames(&mut h, 12.1);
    assert!(
        h.pursuit_mut()
            .lost_sight(12.1)
            .unwrap()
            .iter()
            .any(|o| matches!(o, Output::CooldownStarted { .. }))
    );
    let out = frames(&mut h, 13.0);
    assert_eq!(at(&out, |o| *o == Output::CooldownAborted), vec![12.6]);
}

// Spec: PUR-COOL-002
#[test]
fn losing_the_racer_starts_cooldown_before_activation() {
    let mut h = host(free_roam(), &[]);
    h.list(9).unwrap();
    near(&mut h);
    h.report(0.0, Report::CopLost(9)).unwrap();
    // At 30 Hz, the f32 five-second allowance takes 151 walks, the
    // four-second hidden time another 121. The prompt has not activated.
    for walk in 1..272 {
        assert!(h.walk(f64::from(walk) / 30.0).unwrap().is_empty());
    }
    assert!(h.hidden() > 0.0);
    assert_eq!(h.pursuit().state(), State::Spotted);
    let start = h.walk(272.0 / 30.0).unwrap();
    assert_eq!(h.hidden(), 0.0);
    assert!(matches!(start.as_slice(), [Output::CooldownStarted { .. }]));
    assert_eq!(h.pursuit().state(), State::Cooldown);
    assert_eq!(h.pursuit().activated(), None);
    assert!(!h.pursuit().fines_enabled());

    // Removing the racer from escape while waiting sets activation state
    // 3. Re-entering escape in that state activates on the same walk.
    h.report(9.1, Report::Spotter(Some(9))).unwrap();
    let output = h.walk(9.1).unwrap();
    assert_eq!(output[0], Output::CooldownAborted);
    assert_eq!(output[1], Output::Activated);
    assert!(output.iter().any(|o| matches!(
        o,
        Output::Fine {
            action: Action::IgnoredSurrender,
            ..
        }
    )));
    assert_eq!(h.pursuit().state(), State::Active);
    assert_eq!(h.pursuit().activated(), Some(9.1));
    assert!(h.pursuit().fines_enabled());
}

/// A frame applies its reports at their arrival time, each on its own: a
/// refused report (out of order, after the frame, a surrender once active)
/// is named by its index and the rest still apply, with their effects; a
/// report on a cop the map does not hold changes nothing.
// Spec: PUR-SUR-REQ-002 (partly: the request's refusal on a live pursuit is asserted; that the pursuit is still live and that nothing is sent for the request is not asserted directly.)
// Spec: PUR-VIS-002 (partly: that cop 1 is then seeing is not asserted; the test reads the seeing cops only later, for cop 2 after a different sequence of reports.)
// Spec: PUR-VIS-004 (partly: that no cop's state changed and that cop 77 is still off the map is not asserted.)
#[test]
fn frames_apply_reports_at_arrival_and_refuse_bad_ones_singly() {
    let mut h = host(free_roam(), &[]);
    for cop in [1, 2, 3, 4] {
        h.list(cop).unwrap();
    }
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    near(&mut h);
    let frame = h
        .frame(
            0.6,
            &[
                (0.3, Report::CopSees(1)),
                (0.4, Report::SurrenderRequest),
                (0.5, Report::Offence(Offence::ObjectSmash)),
                (0.55, Report::CopSees(77)),
            ],
        )
        .unwrap();
    assert_eq!(
        frame.reports,
        vec![
            Ok(Effect::Applied),
            Err(Refused::Phase),
            Ok(Effect::Applied),
            Ok(Effect::NotListed)
        ]
    );
    assert_eq!(
        frame.refused().collect::<Vec<_>>(),
        vec![(1, Refused::Phase)]
    );
    assert!(frame.outputs.contains(&(
        0.5,
        Output::Fine {
            action: Action::ObjectSmash,
            amount: 100
        }
    )));
    frames(&mut h, 5.1);
    h.report(5.1, Report::CopLost(1)).unwrap();
    // A frame at the host's clock runs no update; the hidden time falls
    // from the next one.
    assert!(cooling(&applied(h.frame(5.1, &[]))).is_empty());
    assert_eq!(cooling(&frames(&mut h, 9.5)), vec![9.2]);
    // Out of order and after the frame: refused singly, the others apply.
    let frame = h
        .frame(
            10.0,
            &[
                (9.7, Report::CopSees(2)),
                (9.6, Report::CopSees(3)),
                (10.5, Report::CopSees(4)),
                (9.8, Report::Offence(Offence::CopSmash)),
            ],
        )
        .unwrap();
    assert_eq!(
        frame.reports,
        vec![
            Ok(Effect::Applied),
            Err(Refused::Time),
            Err(Refused::Time),
            Ok(Effect::Inactive)
        ]
    );
    assert_eq!(h.seeing().iter().copied().collect::<Vec<_>>(), vec![2]);
    // A frame before the host's clock applies nothing.
    let before = h.clone();
    assert_eq!(
        h.frame(9.9, &[(9.9, Report::CopLost(2))]).unwrap_err(),
        Refused::Time
    );
    assert_eq!(h.seeing(), before.seeing());
}

#[test]
fn a_crash_already_in_progress_when_cooldown_starts_does_not_extend_it() {
    let mut h = host(free_roam(), &[]);
    h.set_racer_crashed(true);
    h.walk(0.1).unwrap();
    h.pursuit_mut()
        .lost_sight_now(0.2, super::super::CooldownClock::Elapsed(0.0))
        .unwrap();
    assert!(h.walk(0.3).unwrap().is_empty());
    assert!(
        (h.pursuit().cooldown_progress() - crate::pursuit::tracker::WALK_SECONDS / 10.0).abs()
            < f32::EPSILON
    );
    h.set_racer_crashed(false);
    assert!(h.walk(0.4).unwrap().is_empty());
    h.set_racer_crashed(true);
    let remaining = 25.0 - 2.0 * crate::pursuit::tracker::WALK_SECONDS;
    assert_eq!(
        h.walk(0.5).unwrap(),
        [Output::CooldownTimerRestarted { remaining }]
    );
}

/// The hidden time is not restarted by a re-spot (TRACED: only the escape
/// update writes it, module docs): a caller's re-spot with no cop near and
/// seeing finds it run out and cools down again at the next frame. Before
/// (an untraced choice) it restarted at the re-spot.
// Spec: PUR-ESC-018 (partly: asserts the next cooldown frame without reading the hidden timer)
#[test]
fn a_respot_with_no_cop_near_cools_down_again_at_the_next_frame() {
    let mut h = host(free_roam(), &[]);
    h.list(1).unwrap();
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    h.report(0.3, Report::CopSees(1)).unwrap();
    frames(&mut h, 1.0);
    h.report(1.0, Report::CopLost(1)).unwrap();
    assert_eq!(cooling(&frames(&mut h, 9.5)), vec![9.2]);
    assert_eq!(
        h.pursuit_mut().respotted(9.6).unwrap(),
        vec![Output::CooldownAborted]
    );
    assert_eq!(cooling(&frames(&mut h, 10.0)), vec![9.6]);
}

/// The traced reset conditions one by one (module docs): the allowed time,
/// a blocking roadblock within 40 m, a spotter that has not crashed, and a
/// chasing cop nearer than 250 m while a cop that has not crashed sees; a
/// cop far off, or near but not seeing, lets the hidden time run out.
// Spec: PUR-ESC-004 (partly: supplies the roadblock distance directly and checks cooldown, without reading the hidden timer)
// Spec: PUR-ESC-005 (partly: supplies 40.5 m directly and checks the eventual cooldown, without reading the frame decrement)
// Spec: PUR-ESC-008 (partly: checks whether and when cooldown starts, without checking the hidden time after the specified frame)
// Spec: PUR-ESC-010 (partly: checks whether and when cooldown starts, without checking the hidden time after the specified frame)
// Spec: PUR-ESC-011 (partly: checks whether and when cooldown starts, without checking the hidden time after the specified frame)
// Spec: PUR-ESC-013 (partly: checks whether and when cooldown starts, without checking the hidden time after the specified frame)
// Spec: PUR-ESC-014 (partly: checks whether and when cooldown starts, without checking the hidden time after the specified frame)
// Spec: PUR-ESC-015 (partly: checks whether and when cooldown starts, without checking the hidden time after the specified frame)
// Spec: PUR-VIS-006 (partly: observes that the spotter keeps the pursuit live, without reading its identity)
// Spec: PUR-VIS-009 (partly: checks the cooldown after a null report, without reading the cleared spotter)
// Spec: PUR-CRASH-001 (partly: injects an upside-down flag and checks the later crash, without measuring the angle or the exact threshold frame)
// Spec: PUR-CRASH-002 (partly: checks that the cop stays uncrashed across interrupted intervals, without reading its crash timer)
#[test]
fn each_traced_condition_keeps_the_hidden_time_full() {
    let fresh = || {
        let mut h = host(free_roam(), &[]);
        h.list(1).unwrap();
        h.pursuit_mut()
            .activate(0.2, Activation::NoSurrender)
            .unwrap();
        h.report(0.3, Report::CopSees(1)).unwrap();
        h
    };
    let chase = |h: &mut Host, d: f32| {
        h.set_chasing(&BTreeSet::from([1]));
        h.set_geometry(0.0, BTreeMap::from([(1, d)]));
    };
    let step = |h: &mut Host, end: f64| {
        let out = step_frames(h, end, false);
        cooling(&out)
    };
    // Seeing and near: kept.
    let mut h = fresh();
    chase(&mut h, 249.0);
    assert!(step(&mut h, 20.0).is_empty());
    // Seeing at 250 m (not nearer): runs out after the allowed time.
    let mut h = fresh();
    chase(&mut h, 250.0);
    assert_eq!(step(&mut h, 20.0), vec![9.2]);
    // Near, the cop reported lost: runs out.
    let mut h = fresh();
    chase(&mut h, 10.0);
    h.report(0.4, Report::CopLost(1)).unwrap();
    assert_eq!(step(&mut h, 20.0), vec![9.2]);
    // Near and nothing reported yet (no cop left state 0): kept.
    let mut h = host(free_roam(), &[]);
    h.list(1).unwrap();
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    chase(&mut h, 10.0);
    assert!(step(&mut h, 20.0).is_empty());
    // Far, but a blocking roadblock within 40 m: kept; at 40.5 m: runs out.
    let mut h = fresh();
    chase(&mut h, 300.0);
    h.set_roadblock_distance(Some(40.0));
    assert!(step(&mut h, 20.0).is_empty());
    let mut h = fresh();
    chase(&mut h, 300.0);
    h.set_roadblock_distance(Some(40.5));
    assert_eq!(step(&mut h, 20.0), vec![9.2]);
    // Far, but a method 4 spotter: kept until the null reference clears it.
    let mut h = fresh();
    chase(&mut h, 300.0);
    h.report(0.5, Report::Spotter(Some(33))).unwrap();
    assert!(step(&mut h, 12.0).is_empty());
    h.report(12.0, Report::Spotter(None)).unwrap();
    assert_eq!(step(&mut h, 20.0), vec![16.1]);
    // Near and seeing, but upside down for the crash time: the crashed
    // cop counts for nothing, so the time runs out.
    let mut h = fresh();
    chase(&mut h, 10.0);
    h.set_upside_down(BTreeSet::from([1]));
    assert_eq!(step(&mut h, 20.0), vec![9.2]);
    assert!(h.crashed(1));
    // Upside down for less than 0.75 s at a time: never crashed.
    let mut h = fresh();
    chase(&mut h, 10.0);
    for n in 0..200 {
        h.set_upside_down(if n % 8 < 7 {
            BTreeSet::from([1])
        } else {
            BTreeSet::new()
        });
        assert!(step(&mut h, 0.1 * f64::from(n + 1)).is_empty());
    }
    assert!(!h.crashed(1));
}

/// In cooldown a spotter with a car re-spots at once (TRACED immediate
/// path, 0x14466d1d3), and the roadblock record re-spots once the racer
/// has stayed within 40 m of a blocking roadblock its spotted time.
// Spec: PUR-SPOT-005
// Spec: PUR-SPOT-006
// Spec: PUR-SPOT-007 (partly: supplies the 20 m distance directly without checking the roadblock type or state)
#[test]
fn a_spotter_respots_at_once_and_a_roadblock_after_its_spotted_time() {
    let cooled = || {
        let mut h = host(free_roam(), &[]);
        h.pursuit_mut()
            .activate(0.2, Activation::NoSurrender)
            .unwrap();
        h.pursuit_mut().lost_sight(1.0).unwrap();
        h
    };
    let step = |h: &mut Host, end: f64| {
        let out = step_frames(h, end, false);
        at(&out, |o| *o == Output::CooldownAborted)
    };
    let mut h = cooled();
    h.set_geometry(0.0, BTreeMap::from([(33, 500.0)]));
    step(&mut h, 2.0);
    h.report(2.05, Report::Spotter(Some(33))).unwrap();
    assert_eq!(step(&mut h, 3.0), vec![2.1]);
    // A spotter without a car does not.
    let mut h = cooled();
    h.set_geometry(0.0, BTreeMap::new());
    h.report(1.5, Report::Spotter(Some(33))).unwrap();
    assert!(step(&mut h, 3.0).is_empty());
    // The roadblock at 20 m, racer stopped (MinD 30): close, so
    // MinSpottedTime 0.5 s, five frames.
    let mut h = cooled();
    step(&mut h, 2.0);
    h.set_roadblock_distance(Some(20.0));
    assert_eq!(step(&mut h, 3.0), vec![2.5]);
}

/// A refused report leaves the host unchanged (the machine's own
/// all-or-nothing rule extends to the visibility state); the map holds at
/// most `MAX_COPS` cops.
#[test]
fn refused_reports_change_nothing() {
    let mut h = host(free_roam(), &[]);
    h.list(1).unwrap();
    h.report(1.0, Report::CopSees(1)).unwrap();
    assert_eq!(
        h.report(0.5, Report::CopLost(1)).unwrap_err(),
        Refused::Time
    );
    assert!(h.seeing().contains(&1));
    for cop in 2..=MAX_COPS as u16 {
        h.list(cop).unwrap();
    }
    assert_eq!(h.list(1000).unwrap_err(), Refused::Bound);
    assert_eq!(h.listed().len(), MAX_COPS);
    let mut bad = timings();
    bad.time_hidden_until_cooldown = f32::NAN;
    let (pursuit, _) = Pursuit::create(rules(), 0.0, free_roam(), &[], None).unwrap();
    assert_eq!(Host::new(pursuit, bad).unwrap_err(), Refused::Range);
    let mut bad = timings();
    bad.lost_sight.cooldown_dist_threshold = -1.0;
    let (pursuit, _) = Pursuit::create(rules(), 0.0, free_roam(), &[], None).unwrap();
    assert_eq!(Host::new(pursuit, bad).unwrap_err(), Refused::Range);
}

mod escape_holds;
mod respot_fixtures;
mod sight_fixtures;
