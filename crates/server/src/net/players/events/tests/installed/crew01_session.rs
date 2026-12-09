// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Crew 01 (#409, gap 6) through the session on the INSTALLED story
//! (`story_session`): crew01's own story events (`chapters::crew01`
//! `story_events`), the installed catalog's objectives and the installed
//! result rules, delays and counter fork. No rule is re-homed.
//!
//! READ, installed (`missionchapters/crew01`): the drift trial's reporter
//! #59 completes `Obj01 Drift trial`; filter #70 (`position == 1`) on the
//! same result increments Int #47; `Obj02 Delay` follows the completion and
//! activates `Obj02 Time trial`, whose invitation is fork #9 on Int #47
//! against 1 (`crew_01_obj02_pho_invite_badresult_01` below,
//! `..._goodresult_01` at or above). `time_trial_027_nar` completes
//! `Obj02 Time trial` on any reported result (reporter #60).
//! OBSERVED, official mro-easy: the drift trial ended `rslt=1&plce=1`
//! (telemetry 480 s); the good-result invitation (flat 394) arrived with
//! the delay's completion at 487.849 s (row 24478); the time trial's win
//! completed `Obj02_Time_trial` (result row 41208 at 801.651 s); the touge's
//! win completed `Obj05_Touge`.
//! CONSTRUCTED: the save (`story_session::Save`), the drift scores and the
//! synthetic crossings.
use super::story_session::{Save, completions, enabling, installed_story, objective_states};
use super::*;
use crate::messages::Manager;
use crate::net::items::story::Invitation;

const DRIFT_TRIAL: u64 = 2_690_550_489_176_281_482;
const TIME_TRIAL: u64 = 2_654_792_359_488_378_079;
const TOUGE: u64 = 2_675_938_798_991_808_773;
/// `crew_01_obj02_pho_invite_goodresult_01` (flat 394).
const GOOD: u32 = 1_249_044_559;
/// `crew_01_obj02_pho_invite_badresult_01` (flat 556).
const BAD: u32 = 1_605_950_781;

/// crew01's own prepared story event ending in `suffix`, with its objective.
fn event(suffix: &str) -> (&'static str, u64) {
    let crew01 = crate::messages::chapters::crew01::CHAPTER;
    let Some(&pair) = crew01
        .story_events
        .iter()
        .find(|(event, _)| event.ends_with(suffix))
    else {
        panic!("crew01 prepares no {suffix}")
    };
    pair
}

/// The crew01 delay the completion of `objective` directly activates.
fn delay_after(story: &crate::progression::Content, objective: u64) -> u64 {
    let delays: Vec<u64> = crate::messages::chapters::crew01::CHAPTER
        .delays
        .iter()
        .copied()
        .filter(|&d| story.catalog.directly_activated_by(d, objective))
        .collect();
    let [delay] = delays[..] else {
        panic!("one crew01 delay after {objective}: {delays:?}")
    };
    delay
}

/// The drift trial reported through the session with its target met
/// (position 1) counts on Int #47, and at `Obj02 Delay`'s expiry the
/// session chooses the good-result invitation (flat 394); with the target
/// missed (position 0) nothing counts and it chooses the bad-result one
/// (flat 556). The count reaches the fork only through the event pass's
/// commit of its increments (`events.rs`: `count_results(out.counted)`).
/// Proposal scenario CRW-THR-001 (draft, `specs/proposals/crew-01-after-the-drift-trial.md`).
#[test]
fn a_drift_trial_reported_in_the_session_chooses_the_obj02_invitation_at_the_delay_expiry() {
    let Some(mut installed) = installed() else {
        return;
    };
    let (id, objective) = event("/drifttrial_023_nar");
    assert_eq!(objective, DRIFT_TRIAL);
    let story = installed_story(&mut installed);
    let messages = story.messages.clone().unwrap();
    let flat = |hash: u32| messages.catalog.by_hash(hash).unwrap().flat;
    assert_eq!((flat(GOOD), flat(BAD)), (394, 556));
    let delay = delay_after(&story, DRIFT_TRIAL);
    assert!(story.catalog.directly_activated_by(TIME_TRIAL, delay));
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = scoring_for(&installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    let target = content.event().game_mode.target_score.unwrap() as i32;
    for (human, member) in [(target - 1, BAD), (target, GOOD)] {
        let save = Save::new(&story, &enabling(&story, DRIFT_TRIAL), &[], 0);
        let (mut h, run, now) = drive_drift_to_report(
            &world,
            Arc::new(content.clone()),
            scoring.clone(),
            &DriftScores {
                human,
                opponents: Vec::new(),
            },
            Some(story.clone()),
            Some(save.loaded()),
        );
        assert_eq!(run.score, Some(human), "{id}");
        assert_eq!(
            completions(&run.story),
            [DRIFT_TRIAL],
            "{id}: {:?}",
            run.story
        );
        let request = h
            .listener
            .story_pending
            .iter()
            .find(|r| r.action.completed_objective() == Some(DRIFT_TRIAL))
            .unwrap()
            .clone();
        let loaded = save.commit(&request);
        assert_eq!(
            objective_states(&story, &loaded, &[DRIFT_TRIAL, delay, TIME_TRIAL]),
            [
                (DRIFT_TRIAL, false, true),
                (delay, true, false),
                (TIME_TRIAL, false, false)
            ],
            "{id}: the installed chain after the trial's commit"
        );
        h.listener.persistent = Some(loaded);
        let invitations = h
            .listener
            .delay_invitations(h.participant, now + 10_000, delay)
            .unwrap();
        assert_eq!(
            invitations,
            [Invitation {
                objective: TIME_TRIAL,
                hash: member,
                manager: Manager::Normal,
            }],
            "{id}: score {human} against {target}"
        );
    }
}

/// `time_trial_027_nar`, crew01's own entry, completes the installed
/// `Obj02 Time trial` on any reported result: under and over its target
/// time. The completion's commit activates the next crew01 delay.
/// Proposal scenario CRW-THR-002, its Given (draft).
#[test]
fn the_crew01_time_trial_completes_the_installed_obj02_time_trial_in_the_session() {
    let Some(mut installed) = installed() else {
        return;
    };
    let (id, objective) = event("/time_trial_027_nar");
    assert_eq!(objective, TIME_TRIAL);
    let story = installed_story(&mut installed);
    let next = delay_after(&story, TIME_TRIAL);
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let content = prepared.contents().next().unwrap().clone();
    let target = f64::from(content.event().game_mode.target_time.unwrap()) * 1000.;
    let mut times = Vec::new();
    for speed in [20., 60.] {
        let save = Save::new(&story, &enabling(&story, TIME_TRIAL), &[], 0);
        let (mut h, run, now, frame, _) = drive_to_intro_end(&world, Arc::new(content.clone()));
        h.listener.progression = Some(story.clone());
        h.listener.persistent = Some(save.loaded());
        let (h, run, _) =
            drive_to_report(h, run, now, frame, &mut |_: &mut Harness, _: u64| {}, speed);
        let race_ms = f64::from(run.race_ms.unwrap());
        times.push(race_ms);
        assert!(h.race().reporting_started, "{id}: result reporting");
        assert_eq!(
            completions(&run.story),
            [TIME_TRIAL],
            "{id}: {race_ms} ms against {target}: {:?}",
            run.story
        );
        let loaded = save.commit(&h.listener.story_pending[0]);
        assert_eq!(
            objective_states(&story, &loaded, &[TIME_TRIAL, next]),
            [(TIME_TRIAL, false, true), (next, true, false)],
            "{id}"
        );
    }
    // One drive misses the target time and one meets it.
    assert!(
        times[0] > target && times[1] <= target,
        "{times:?} against {target}"
    );
}

/// `touge_014_nar`, crew01's own entry, won on score (first place) through
/// the session completes the installed `Obj05 Touge` (filter #69,
/// `position <= 3`); the completion's commit activates the next crew01
/// delay (`FMV Delay`).
/// Proposal scenario CRW-THR-003 (draft; partly: the first place only).
#[test]
fn the_crew01_touge_won_in_the_session_completes_the_installed_obj05_touge() {
    let Some(mut installed) = installed() else {
        return;
    };
    let (id, objective) = event("/touge_014_nar");
    assert_eq!(objective, TOUGE);
    let story = installed_story(&mut installed);
    let next = delay_after(&story, TOUGE);
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = scoring_for(&installed, &prepared);
    let save = Save::new(&story, &enabling(&story, TOUGE), &[], 0);
    let mut t = super::super::touge::race_touge(
        &world,
        super::super::touge::touge_content(&prepared, id),
        scoring,
        &DriftScores {
            human: 733_617,
            opponents: vec![1_000; 16],
        },
    );
    t.h.listener.progression = Some(story.clone());
    t.h.listener.persistent = Some(save.loaded());
    let car = t.h.car;
    t.cross_all(car);
    t.run_out_timer();
    let finish = t.h.race().finish.unwrap();
    assert_eq!(finish.position, 1, "{id}");
    let (h, run, now) = (&mut t.h, &mut t.run, &mut t.now);
    step(h, vec![], run, now);
    *now += 200;
    step(h, vec![], run, now);
    let outro = h.race().sequence.unwrap().1;
    step(h, vec![logic(OUTRO_READY, outro)], run, now);
    let input = h.completed(outro);
    step(h, vec![input], run, now);
    *now += 200;
    let batch = h.race().credit_batch.unwrap();
    h.listener.event_credit_committed(h.participant, batch);
    step(h, vec![], run, now);
    assert!(h.race().reporting_started, "{id}: result reporting");
    let actions: Vec<_> = h
        .listener
        .story_pending
        .iter()
        .map(|r| r.action.clone())
        .collect();
    assert_eq!(completions(&actions), [TOUGE], "{id}: {actions:?}");
    let request = h
        .listener
        .story_pending
        .iter()
        .find(|r| r.action.completed_objective() == Some(TOUGE))
        .unwrap()
        .clone();
    let loaded = save.commit(&request);
    assert_eq!(
        objective_states(&story, &loaded, &[TOUGE, next]),
        [(TOUGE, false, true), (next, true, false)],
        "{id}"
    );
}
