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
        busting_enabled: false,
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
        out.extend(applied(host.frame(now, &reports)));
        ms += 100;
    }
    out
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
    let respots = at(&out, |o| *o == Output::CooldownAborted);
    close(&respots, &[52.202], 0.3);
    // The official re-spot (52.202) comes before the second seeing stretch
    // alone reaches MinSpottedTime (51.985 + 0.5): seeing time accumulates
    // across the 51.919-51.985 loss.
    assert!(respots[0] < 51.985 + 0.5, "{respots:?}");
}

/// E1026 ep3 (2386): the 2.7 s gap at 10.823-13.552 stays under 4 s; the
/// cooldown follows the last report at 15.452 (cop 1214's later method 3
/// names a cop that never reported seeing).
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

/// Manu mode 4920 (grounding `pursuit-tl-ref-manu.tsv`, created 978.290,
/// `[36]` 978.488): cop 3516 loses the racer at +2.089 and sees it again at
/// +8.958, 0.042 s before the creation bound (+9.0). The official host
/// started no cooldown there; its first cooldown is at +14.709. Reports
/// applied at their arrival time before the frame keep the bound from
/// firing; the host then cools down 4 s after the last method 3 (+15.291,
/// a report the official host received after its own cooldown), 4.6 s
/// after the official one: the official cooldown is 2.8 s earlier than the
/// method 3 at +13.524 allows, an early cooldown the reports cannot explain
/// (research section 11.2; a host removal, not modelled).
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
    close(&cooldowns, &[19.291], 0.1);
}

/// The creation bound alone: never seen, activated at once, the cooldown
/// at 9.0 s (official e1026 985, manu 1457/1897, mro 2517: 9.0-9.1 s).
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
        vec![9.0]
    );
}

/// Offence reports: fined at the descriptor amount, none during cooldown or
/// after the end (the fixtures' 141/7/7 split). The FineLimit is the
/// racer's tracker's (one limiter per racer, TRACED 0x14462ca20), applied
/// by the caller before the report: a CopSmash 1.5 s after the last one
/// reaches the host only if that limiter passed it, and is then charged.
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
    let out = h.advance(9.0).unwrap();
    assert!(
        out.iter()
            .any(|o| matches!(o, Output::CooldownStarted { .. }))
    );
    let (out, effect) = h.report(9.5, Report::Offence(Offence::CopSmash)).unwrap();
    assert_eq!(effect, Effect::Inactive);
    assert!(!out.iter().any(|o| matches!(o, Output::Fine { .. })));
}

/// The host's own removal of a cop empties the set as a method 3 does
/// (drag ep4: cops stop reporting without a method 3); re-spot seeing time
/// accumulates across short losses.
#[test]
fn removed_cops_stop_seeing_and_spotting_time_accumulates() {
    let mut h = host(free_roam(), &[]);
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    h.report(0.3, Report::CopSees(7)).unwrap();
    h.report(0.3, Report::CopSees(8)).unwrap();
    h.report(5.0, Report::CopLost(7)).unwrap();
    h.report(5.0, Report::CopRemoved(8)).unwrap();
    assert!(h.seeing().is_empty());
    assert!(
        h.advance(9.1)
            .unwrap()
            .iter()
            .any(|o| matches!(o, Output::CooldownStarted { .. }))
    );
    // 0.3 s seen, lost, 0.3 s seen again: the re-spot at 0.5 s in all.
    h.report(10.0, Report::CopSees(9)).unwrap();
    h.report(10.3, Report::CopLost(9)).unwrap();
    h.report(10.5, Report::CopSees(9)).unwrap();
    assert!(h.advance(10.6).unwrap().is_empty());
    assert_eq!(h.advance(10.7).unwrap(), vec![Output::CooldownAborted]);
}

/// Seeing time counts only inside a cooldown: a re-spot while a cop still
/// sees, then a cooldown the caller decides, starts it at zero (the old
/// stale stretch start re-spotted at once).
#[test]
fn a_caller_cooldown_after_a_respot_counts_seeing_time_afresh() {
    let mut h = host(free_roam(), &[]);
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    h.report(0.3, Report::CopSees(1)).unwrap();
    h.report(1.0, Report::CopLost(1)).unwrap();
    assert!(
        h.advance(9.0)
            .unwrap()
            .iter()
            .any(|o| matches!(o, Output::CooldownStarted { .. }))
    );
    h.report(10.0, Report::CopSees(1)).unwrap();
    assert_eq!(h.advance(10.5).unwrap(), vec![Output::CooldownAborted]);
    // Cop 1 still sees; the caller starts a cooldown of its own.
    assert!(
        h.pursuit_mut()
            .lost_sight(12.1)
            .unwrap()
            .iter()
            .any(|o| matches!(o, Output::CooldownStarted { .. }))
    );
    assert!(h.advance(12.2).unwrap().is_empty());
    assert!(h.advance(12.6).unwrap().is_empty());
    assert_eq!(h.advance(12.7).unwrap(), vec![Output::CooldownAborted]);
}

/// A late activation with nobody seeing does not cool down in its own
/// frame: the hidden time counts from the activation (an untraced choice,
/// module docs).
#[test]
fn a_late_unseen_activation_cools_down_four_seconds_later() {
    let mut h = host(free_roam(), &[]);
    let out = run(
        &mut h,
        25.0,
        &[(20.0, In::Activate(Activation::NoSurrender))],
    );
    assert_eq!(
        at(&out, |o| matches!(o, Output::CooldownStarted { .. })),
        vec![24.0]
    );
}

/// A frame applies its reports at their arrival time, each on its own: a
/// refused report (out of order, after the frame, a surrender once active)
/// is named by its index and the rest still apply, with their effects.
#[test]
fn frames_apply_reports_at_arrival_and_refuse_bad_ones_singly() {
    let mut h = host(free_roam(), &[]);
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    let frame = h
        .frame(
            9.0,
            &[
                (0.3, Report::CopSees(1)),
                (0.4, Report::SurrenderRequest),
                (0.5, Report::Offence(Offence::ObjectSmash)),
                (5.1, Report::CopLost(1)),
            ],
        )
        .unwrap();
    assert_eq!(
        frame.reports,
        vec![
            Ok(Effect::Applied),
            Err(Refused::Phase),
            Ok(Effect::Applied),
            Ok(Effect::Applied)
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
    let cooling = |out: &[(f64, Output)]| at(out, |o| matches!(o, Output::CooldownStarted { .. }));
    assert!(cooling(&frame.outputs).is_empty(), "{frame:?}");
    assert!(cooling(&applied(h.frame(9.0, &[]))).is_empty());
    assert_eq!(cooling(&applied(h.frame(9.1, &[]))), vec![9.1]);
    // Out of order and after the frame: refused singly, the others apply.
    let frame = h
        .frame(
            10.0,
            &[
                (9.5, Report::CopSees(2)),
                (9.2, Report::CopSees(3)),
                (10.5, Report::CopSees(4)),
                (9.6, Report::Offence(Offence::CopSmash)),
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

/// A caller's re-spot with nobody seeing restarts the hidden time: the next
/// cooldown falls due 4 s after the first clock step that sees the re-spot,
/// not at that step (an untraced
/// choice, `Host::sync`).
#[test]
fn a_caller_respot_with_nobody_seeing_restarts_the_hidden_time() {
    let mut h = host(free_roam(), &[]);
    h.pursuit_mut()
        .activate(0.2, Activation::NoSurrender)
        .unwrap();
    h.report(0.3, Report::CopSees(1)).unwrap();
    h.report(1.0, Report::CopLost(1)).unwrap();
    let cooling = |out: &[Output]| {
        out.iter()
            .any(|o| matches!(o, Output::CooldownStarted { .. }))
    };
    assert!(cooling(&h.advance(9.0).unwrap()));
    assert_eq!(
        h.pursuit_mut().respotted(10.0).unwrap(),
        vec![Output::CooldownAborted]
    );
    assert!(!cooling(&h.advance(10.1).unwrap()));
    assert!(!cooling(&h.advance(14.0).unwrap()));
    assert!(cooling(&h.advance(14.1).unwrap()));
}

/// A refused report leaves the host unchanged (the machine's own
/// all-or-nothing rule extends to the visibility state).
#[test]
fn refused_reports_change_nothing() {
    let mut h = host(free_roam(), &[]);
    h.report(1.0, Report::CopSees(1)).unwrap();
    assert_eq!(
        h.report(0.5, Report::CopLost(1)).unwrap_err(),
        Refused::Time
    );
    assert!(h.seeing().contains(&1));
    for cop in 2..=MAX_COPS as u16 {
        h.report(1.0, Report::CopSees(cop)).unwrap();
    }
    assert_eq!(
        h.report(1.0, Report::CopSees(1000)).unwrap_err(),
        Refused::Bound
    );
    assert_eq!(h.seeing().len(), MAX_COPS);
    let mut bad = timings();
    bad.time_hidden_until_cooldown = f32::NAN;
    let (pursuit, _) = Pursuit::create(rules(), 0.0, free_roam(), &[], None).unwrap();
    assert_eq!(Host::new(pursuit, bad).unwrap_err(), Refused::Range);
}
