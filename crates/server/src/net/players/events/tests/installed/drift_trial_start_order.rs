// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Who leaves a drift trial's countdown first, on the installed catalog
//! (#409, round 32): the opponent, then the driver.
//!
//! OBSERVED (mro-easy, world seconds): DriftTrial_023_NAR (game mode 1737,
//! driver 377, opponent 1734) 373.141 to 373.242: `s58 m1`, `s5 m0`, `s6 m0
//! a69`, `s5 m3 a37` on the opponent, then the same four on the driver;
//! DriftTrial_025_NAR (game mode 2718, opponents 2715 and 2714) 1999.365 to
//! 1999.467: opponent 2715's four, opponent 2714's four, then the driver's.
//! 3 of 3 opponents in the 2 official drift trials with opponents (the two
//! of manu-easy, game modes 3604 and 5586, have none). What orders the
//! racers in the official host is not settled (39 official starts of every
//! family: the driver last in 21, in the middle in 15, first in 3). Proposal
//! `specs/proposals/drift-trial-calls-against-the-official-narrative-run.md`,
//! point 5; no approved scenario states the order.
use super::*;

#[test]
fn a_drift_trials_opponent_leaves_the_countdown_before_the_driver() {
    let Some(mut installed) = installed() else {
        return;
    };
    let id = "gameplay/gamemodes/drifttrial_023_nar";
    let prepared = installed.prepare(&[id]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let content = Arc::new(prepared.contents().next().unwrap().clone());
    assert_eq!(content.family(), event_logic::Family::DriftTrial);
    let mut h = harness(&world, content);
    let mut run = Run::default();
    let mut now = 1_000;
    let input = start_crossing(&h);
    step(&mut h, vec![input], &mut run, &mut now);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    step(&mut h, vec![logic(START, area[1])], &mut run, &mut now);
    assert!(h.race().phase == Phase::Intro, "{id}: started");
    let opponents: Vec<u16> = h
        .race()
        .ai
        .iter()
        .flat_map(|g| g.racers.members.iter().map(|m| m.ids.participant))
        .collect();
    assert_eq!(
        opponents.len(),
        1,
        "{id}: the installed trial's one opponent"
    );
    step(&mut h, vec![], &mut run, &mut now);
    let intro = h.race().sequence.unwrap().1;
    now += 6_000;
    step(&mut h, vec![], &mut run, &mut now);
    now += 4_400;
    step(
        &mut h,
        vec![logic(DRIFT_INTRO_READY, intro)],
        &mut run,
        &mut now,
    );
    let input = h.completed(intro);
    step(&mut h, vec![input], &mut run, &mut now);
    assert_eq!(h.race().phase, Phase::Countdown, "{id}: countdown");
    let game_mode = h.race().game_mode;
    let mode_calls = |delivered: &Delivered| -> Vec<(u16, u32, Option<u16>)> {
        delivered
            .rpcs
            .iter()
            .chain(delivered.entries.iter().flat_map(|(_, before)| before))
            .filter_map(|rpc| match rpc {
                HostRpc::GameMode(call) if call.target == game_mode => {
                    Some((call.selector, call.method, call.reference))
                }
                _ => None,
            })
            .collect()
    };
    let mut calls = mode_calls(&step(&mut h, vec![], &mut run, &mut now));
    let countdown = h.race().sequence.unwrap().1;
    let input = h.completed(countdown);
    calls.extend(mode_calls(&step(&mut h, vec![input], &mut run, &mut now)));
    calls.extend(mode_calls(&step(&mut h, vec![], &mut run, &mut now)));
    assert_eq!(h.race().phase, Phase::Racing, "{id}: racing");
    // The installed selectors are the official rows' (s58 Countdown, s5
    // Waypoints, s6 Dnf).
    let (countdown, waypoints, dnf) = (
        selector(&h, Gm::Countdown),
        selector(&h, Gm::Waypoints),
        selector(&h, Gm::Dnf),
    );
    assert_eq!((countdown, waypoints, dnf), (58, 5, 6));
    let block = [(countdown, 1), (waypoints, 0), (dnf, 0), (waypoints, 3)];
    let start: Vec<_> = calls
        .iter()
        .copied()
        .filter(|&(selector, method, _)| block.contains(&(selector, method)))
        .collect();
    let of = |racer: u16| block.map(|(selector, method)| (selector, method, Some(racer)));
    // The harness's car has no vehicle item, so the driver's car ID call
    // (the fourth, `s5 m3`) is not sent here; the opponent's is.
    let expected: Vec<_> = of(opponents[0])
        .into_iter()
        .chain(of(h.participant).into_iter().take(3))
        .collect();
    assert_eq!(start, expected, "{calls:?}");
}
