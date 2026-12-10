// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The call order of a drift trial's checkpoint row on the installed
//! catalog (#409, round 31): the DNF refresh, then the progress call.
//!
//! OBSERVED (mro-easy, world seconds): in DriftTrial_023_NAR (game mode
//! 1737, 362.151 to 478.047) 37 of 37 `s5 m2 a133` calls follow an `s6 m0
//! a69` of the same racer in the same row, the driver's (first 377.841) and
//! the AI opponent's (first 377.042) alike; in DriftTrial_025_NAR (game mode
//! 2718, 1988.280 to 2126.668, two opponents) 49 of 49. Proposal
//! `specs/proposals/drift-trial-calls-against-the-official-narrative-run.md`,
//! point 1; no approved scenario states the order.
//!
//! The harness drives the driver's crossings only; the opponent's row is
//! built by the same branch (`event_checkpoint` in `events.rs`), which the drift
//! trial takes for every racer.
use super::*;

#[test]
fn a_drift_trial_refreshes_the_dnf_deadline_before_it_announces_a_crossing() {
    let Some(mut installed) = installed() else {
        return;
    };
    let id = "gameplay/gamemodes/drifttrial_023_nar";
    let prepared = installed.prepare(&[id]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = scoring_for(&installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    assert_eq!(content.family(), event_logic::Family::DriftTrial);
    let target = content.event().game_mode.target_score.unwrap() as i32;
    let (h, run, _) = drive_drift_to_report(
        &world,
        Arc::new(content),
        scoring,
        &DriftScores {
            human: target,
            opponents: Vec::new(),
        },
        None,
        None,
    );
    // The installed selectors are the official rows' (s5 Waypoints, s6 Dnf).
    let (waypoints, dnf) = (selector(&h, Gm::Waypoints), selector(&h, Gm::Dnf));
    assert_eq!((waypoints, dnf), (5, 6));
    // The start row: Waypoints m0, then the first DNF deadline.
    let start = run
        .calls
        .iter()
        .position(|&c| c == (waypoints, 0))
        .unwrap_or_else(|| panic!("no start call in {:?}", run.calls));
    assert_eq!(run.calls[start + 1], (dnf, 0), "{:?}", run.calls);
    // Every crossing after it: the DNF refresh, then the progress call.
    let rows: Vec<(u16, u32)> = run.calls[start + 2..]
        .iter()
        .copied()
        .filter(|c| [(dnf, 0), (waypoints, 2)].contains(c))
        .collect();
    assert!(
        rows.len() >= 4 && rows.len().is_multiple_of(2),
        "{:?}",
        run.calls
    );
    for (row, pair) in rows.chunks(2).enumerate() {
        assert_eq!(
            pair,
            [(dnf, 0), (waypoints, 2)],
            "crossing {row}: {:?}",
            run.calls
        );
    }
}
