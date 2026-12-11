// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A time trial's result row on the installed catalog (#409, round 32):
//! the frame that starts the result reporting creates the mode's third
//! `addsetparticipantnoevent` and deletes the results frame's set logic,
//! result analysis logic and awards logic; the new set logic goes with the
//! game mode (OBSERVED for the solo mode 6766 only; after mode 3640, which
//! had an opponent, the official set logic stays 27.3 s longer: open,
//! proposal point 1). The emitted frame itself is asserted in
//! `time_trial_result_frame`.
//!
//! OBSERVED (mro-easy, world seconds): time_trial_020_nar, mode 6766: 7421
//! created at 3041.280 in the row of s64 m1, s24 m0, s24 m1, s5 m0 and s0
//! m1, with 7392, 7393 and 7394 deleted there; 7421 deleted with the mode
//! at 3041.482. time_trial_027_nar, mode 3640: 4445 created at 801.651 in
//! the row of the same calls, with 4331, 4332 and 4333 deleted there.
//! Proposal `specs/proposals/time-trial-end-rows-against-the-official-runs.md`,
//! point 1; no approved scenario states these creations.
use super::*;

const RESULTS: [Logic; 3] = [Logic::AddSet(1), Logic::Outro, Logic::Awards];

/// One prepared event driven to its result report: the harness, the run,
/// the time, and the race logics and the reporting flag as they were when
/// the outro ended (one step before the report).
fn to_report(
    world: &World,
    content: &event_logic::Content,
) -> (Harness, Run, u64, BTreeMap<Logic, u16>, bool) {
    let (h, run, now, frame, _) = drive_to_intro_end(world, Arc::new(content.clone()));
    let mut before = None;
    let (h, run, now) = drive_to_report(
        h,
        run,
        now,
        frame,
        &mut |h: &mut Harness, _: u64| {
            before = Some((h.race().logics.clone(), h.race().reporting_started));
        },
        SPEED,
    );
    let (logics, reporting) = before.expect("the outro ended");
    (h, run, now, logics, reporting)
}

#[test]
fn a_time_trials_result_row_replaces_its_results_set_logic() {
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = [
        "gameplay/gamemodes/time_trial_020_nar",
        "gameplay/gamemodes/time_trial_020",
        "gameplay/gamemodes/time_trial_027_nar",
    ];
    let prepared = installed.prepare(&ids);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let mut checked = 0;
    for content in prepared.contents() {
        let id = content.event().game_mode_id.clone();
        assert_eq!(content.family(), event_logic::Family::TimeTrial, "{id}");
        let (mut h, mut run, mut now, before, reporting) = to_report(&world, content);
        // Up to the outro's end the results frame's logics are held and
        // the result reporting has not begun.
        assert!(!reporting, "{id}: reporting before the outro's end");
        assert!(!before.contains_key(&Logic::AddSet(2)), "{id}");
        let old: Vec<u16> = RESULTS
            .iter()
            .map(|l| *before.get(l).unwrap_or_else(|| panic!("{id}: no {l:?}")))
            .collect();
        // The step that starts the result reporting (outro m1, result
        // reporting m0) creates the third set logic and deletes the three.
        let race = h.race();
        assert!(race.reporting_started, "{id}: result reporting");
        let outro = (spawner(&h, names::OUTRO_SEQUENCE), 1);
        assert!(run.calls.contains(&outro), "{id}: {:?}", run.calls);
        let set = *race
            .logics
            .get(&Logic::AddSet(2))
            .unwrap_or_else(|| panic!("{id}: no third set logic in {:?}", race.logics));
        assert!(!before.values().any(|g| *g == set), "{id}: a new ghost");
        for logic in RESULTS {
            assert!(!race.logics.contains_key(&logic), "{id}: {logic:?} held");
        }
        let objects = h.listener.players.objects();
        assert!(objects.get(set).is_some(), "{id}: set logic #{set} live");
        for ghost in &old {
            assert!(objects.get(*ghost).is_none(), "{id}: #{ghost} not deleted");
        }
        // The set logic goes with the game mode at the departure. A story
        // result's completion needs the storage worker, which is not
        // configured here: such a run ends at its report.
        if h.race().story.is_none() {
            assert!(h.race().awaiting_leave, "{id}: departure requested");
            let leave = h.leave();
            let gm = h.race().game_mode;
            let left = step(&mut h, vec![leave], &mut run, &mut now);
            let deleted = left.deleted();
            assert!(
                deleted.contains(&gm) && deleted.contains(&set),
                "{id}: mode #{gm} and set logic #{set} in {deleted:?}"
            );
        }
        checked += 1;
    }
    assert_eq!(checked, ids.len());
}

/// The third set logic is the time trial's: a sprint's result row creates
/// none. OBSERVED, official E1026: the four completed sprints (modes 649,
/// 2115, 3349, 4301) create no set logic in their `s0 m1` rows (269.798,
/// 564.895, 809.698, 1041.996). Those rows delete the results set logic,
/// the outro logic and the awards logic, which this server still keeps to
/// the departure (open, proposal point 7): nothing is asserted on them.
#[test]
fn a_sprints_result_row_keeps_its_results_set_logic() {
    let Some(mut installed) = installed() else {
        return;
    };
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let content = sprint.contents().next().unwrap().clone();
    let (h, _, _, _, _) = to_report(&world, &content);
    let race = h.race();
    assert!(race.reporting_started);
    assert!(!race.logics.contains_key(&Logic::AddSet(2)));
}
