// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The call order of a drift trial's checkpoint row for the AI OPPONENT on
//! the installed catalog (#409, round 32): the DNF refresh, then the
//! progress call, as for the driver.
//!
//! OBSERVED (mro-easy, world seconds): in DriftTrial_023_NAR (game mode
//! 1737, 362.151 to 478.047) the AI opponent's `s6 m0 a69` precedes its
//! `s5 m2 a133` in the same row from 377.042 s on, as the driver's does
//! from 377.841 s (37 of 37 rows together); DriftTrial_025_NAR, two
//! opponents: 49 of 49. Proposal
//! `specs/proposals/drift-trial-calls-against-the-official-narrative-run.md`,
//! point 1; no approved scenario states the order.
//!
//! `drift_trial_order` drives the driver's crossings only. Here the
//! opponent's car crosses the first checkpoint while the driver has crossed
//! none, so the row is the opponent's own (`event_checkpoint` in
//! `events.rs`, `racer != participant`).
use super::*;

#[test]
fn a_drift_trial_refreshes_an_opponents_dnf_deadline_before_it_announces_its_crossing() {
    let Some(mut installed) = installed() else {
        return;
    };
    let id = "gameplay/gamemodes/drifttrial_023_nar";
    let prepared = installed.prepare(&[id]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = scoring_for(&installed, &prepared);
    let content = Arc::new(prepared.contents().next().unwrap().clone());
    assert_eq!(content.family(), event_logic::Family::DriftTrial);

    // To the race, as `drive_drift_to_report` goes there.
    let mut h = harness(&world, content);
    h.listener.scoring = Some(scoring.clone());
    let mut run = Run::default();
    let mut now = 1_000;
    let input = start_crossing(&h);
    step(&mut h, vec![input], &mut run, &mut now);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    step(&mut h, vec![logic(START, area[1])], &mut run, &mut now);
    assert!(h.race().phase == Phase::Intro, "{id}: started");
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
    step(&mut h, vec![], &mut run, &mut now);
    let countdown = h.race().sequence.unwrap().1;
    let input = h.completed(countdown);
    step(&mut h, vec![input], &mut run, &mut now);
    step(&mut h, vec![], &mut run, &mut now);
    assert_eq!(h.race().phase, Phase::Racing, "{id}: racing");

    // The installed trial has one AI opponent (the official run's too).
    let members: Vec<(u16, u16)> = h
        .race()
        .ai
        .iter()
        .flat_map(|g| {
            g.racers
                .members
                .iter()
                .map(|m| (m.ids.participant, m.ids.vehicle))
        })
        .collect();
    assert_eq!(members.len(), 1, "{id}: one opponent");
    let (ai, vehicle) = members[0];
    let (waypoints, dnf) = (selector(&h, Gm::Waypoints), selector(&h, Gm::Dnf));
    assert_eq!((waypoints, dnf), (5, 6));

    // The opponent's car crosses the first checkpoint; the driver has not.
    let start = h.race().start.unwrap();
    let (key, serializer) = h.content.event().game_mode.checkpoints[0];
    let (scene, checkpoint) = endpoint(&h, key, serializer);
    let seconds = (start + 5.).to_bits();
    now = ((start + 5.) * 1000.) as u64;
    let delivered = step(
        &mut h,
        vec![rpc(
            &[scene, vehicle],
            checkpoint,
            2,
            &[(seconds >> 32, 32), (seconds & 0xffff_ffff, 32), (0, 7)],
        )],
        &mut run,
        &mut now,
    );
    let row: Vec<(u16, u32)> = opponent_calls(&h, &delivered, ai)
        .into_iter()
        .filter(|c| [(dnf, 0), (waypoints, 2)].contains(c))
        .collect();
    assert_eq!(
        row,
        [(dnf, 0), (waypoints, 2)],
        "{id}: the opponent's crossing row: {:?}",
        opponent_calls(&h, &delivered, ai)
    );
    // The row is the opponent's alone: the driver's route has not moved.
    assert!(
        own_calls(&h, &delivered)
            .iter()
            .all(|c| ![(dnf, 0), (waypoints, 2)].contains(c)),
        "{id}: no crossing of the driver's in the row"
    );
}
