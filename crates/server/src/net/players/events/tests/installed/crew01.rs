// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Crew 01 after the drift trial (#409, gap 6) through the session's
//! result report, from the server's own lists (`chapters::crew01`):
//!
//! - `drifttrial_023_nar` reports the trial's 1 or 0 (target met or missed,
//!   `event_logic::Content::result_position`); crew01's Obj02 counter fork
//!   (#9 on Int #47, incremented by filter #70 `position == 1` on the
//!   reporter that completes `Obj01 Drift trial`) then chooses the
//!   good-result invitation (flat 394) for a met target and the bad-result
//!   one (flat 556) for a missed one;
//! - `time_trial_027_nar` completes `Obj02 Time trial` on any reported
//!   result (reporter #60, no filter).
//!
//! OBSERVED, official mro-easy: the drift trial ended `rslt=1&plce=1`
//! (telemetry 480 s) and the good-result invitation arrived at 487.849 s
//! (row 24478); the time trial's win completed `Obj02_Time_trial`
//! (telemetry 804 s, result row 41208 at 801.651 s). The bad-result member
//! is installed only.
//! CONSTRUCTED: the test catalog holds objective 30, not the installed one,
//! so the installed completion rules are re-homed on objective 30 with their
//! own categories, as the trial position tests do. The counter fork is the
//! installed one, read through the server's selection; it is evaluated on
//! the position the driven event reports.
use super::*;
use crate::net::items::story::Action;
use crate::net::players::active_invitations::counter_fork;
use nfs_content::progression::{
    conditions::{Condition, Fact},
    results::Completion,
};
use nfs_storage::{InventoryRepository, Timestamp};

const DRIFT_TRIAL: u64 = 2_690_550_489_176_281_482;
const TIME_TRIAL: u64 = 2_654_792_359_488_378_079;

/// The test catalog with objective 30 active, completing as `rule` does.
fn story(
    rule: Completion,
) -> (
    Arc<crate::progression::Content>,
    Arc<crate::persistent::Loaded>,
) {
    let progression = Arc::new(
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_objective_results(vec![Completion {
                objective: 30,
                enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
                ..rule
            }])
            .unwrap(),
    );
    let (repository, account, _) = crate::progression::tests::local();
    let policy = progression.catalog.story_policy(progression.settings);
    for objective in [10, 20] {
        let before = repository.snapshot(account).unwrap();
        let nfs_services::story::Prepared::Mutation(batch) = policy
            .complete(
                &before,
                before.generation,
                policy.next_operation(&before).unwrap(),
                objective,
                vec![],
            )
            .unwrap()
        else {
            panic!("new completion");
        };
        repository.apply(account, &batch, Timestamp(3)).unwrap();
    }
    let loaded = Arc::new(
        crate::progression::tests::tables()
            .view(&repository.snapshot(account).unwrap())
            .unwrap(),
    );
    (progression, loaded)
}

fn completed(story: &[Action]) -> Vec<u64> {
    story
        .iter()
        .filter_map(|a| a.completed_objective())
        .collect()
}

/// A met drift trial counts one win on Int #47 and the fork chooses the
/// good-result invitation; a missed one counts nothing and the fork chooses
/// the bad-result invitation. Both complete the trial's objective.
#[test]
fn the_crew01_drift_trial_counts_a_met_target_for_the_good_result_invitation() {
    let Some(mut installed) = installed() else {
        return;
    };
    let crew01 = crate::messages::chapters::crew01::CHAPTER;
    let Some(&(id, objective)) = crew01
        .story_events
        .iter()
        .find(|(event, _)| event.ends_with("/drifttrial_023_nar"))
    else {
        panic!("crew01 prepares no drifttrial_023_nar")
    };
    assert_eq!(objective, DRIFT_TRIAL);
    let chapters = installed
        .index
        .chapter_messages(&crate::messages::CHAPTER_SELECTION)
        .unwrap();
    let forks: Vec<_> = chapters
        .counters
        .iter()
        .filter(|f| f.counter.objective == DRIFT_TRIAL)
        .cloned()
        .collect();
    let [fork] = forks.as_slice() else {
        panic!("one counter fork on the drift trial: {forks:?}")
    };
    assert_eq!(fork.objective, TIME_TRIAL);
    let messages = crate::messages::Content::prepare(&mut installed.index)
        .unwrap()
        .with_chapters(chapters.clone())
        .unwrap();
    let flat = |hash: u32| messages.catalog.by_hash(hash).unwrap().flat;
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = scoring_for(&installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    let target = content.event().game_mode.target_score.unwrap() as i32;
    let rule = installed
        .index
        .objective_results(&BTreeSet::from([objective]))
        .unwrap()
        .remove(0);
    assert!(rule.requirement.is_none() && rule.feedback.is_empty());
    let (progression, loaded) = story(rule);
    for (human, flat_sent) in [(target - 1, 556), (target, 394)] {
        let run = drive_drift(
            &world,
            Arc::new(content.clone()),
            scoring.clone(),
            &DriftScores {
                human,
                opponents: Vec::new(),
            },
            Some(progression.clone()),
            Some(loaded.clone()),
        );
        assert_eq!(run.score, Some(human), "{id}");
        assert_eq!(completed(&run.story), [30], "{id}: {:?}", run.story);
        let position = content
            .result_position(event_logic::Finish {
                race_ms: 0,
                position: run.position.unwrap(),
                participants: 1,
                score: run.score,
            })
            .unwrap();
        let steps = counter_fork::steps(&chapters.counters, Some(DRIFT_TRIAL), Some(position));
        let mut counted = counter_fork::State::default();
        counted.count(steps);
        let hash = fork.choose(counted.value(fork));
        assert_eq!(
            flat(hash),
            flat_sent,
            "{id}: score {human} against {target}, position {position}"
        );
    }
}

/// `time_trial_027_nar` completes `Obj02 Time trial` on any reported result.
#[test]
fn the_crew01_time_trial_completes_its_objective_on_any_reported_result() {
    let Some(mut installed) = installed() else {
        return;
    };
    let crew01 = crate::messages::chapters::crew01::CHAPTER;
    let Some(&(id, objective)) = crew01
        .story_events
        .iter()
        .find(|(event, _)| event.ends_with("/time_trial_027_nar"))
    else {
        panic!("crew01 prepares no time_trial_027_nar")
    };
    assert_eq!(objective, TIME_TRIAL);
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let content = prepared.contents().next().unwrap().clone();
    let target = f64::from(content.event().game_mode.target_time.unwrap()) * 1000.;
    let rule = installed
        .index
        .objective_results(&BTreeSet::from([objective]))
        .unwrap()
        .remove(0);
    assert!(rule.requirement.is_none() && rule.feedback.is_empty());
    assert!(rule.categories.is_subset(&content.event().categories));
    let (progression, loaded) = story(rule);
    for speed in [20., SPEED] {
        let (mut h, run, now, frame, _) = drive_to_intro_end(&world, Arc::new(content.clone()));
        h.listener.progression = Some(progression.clone());
        h.listener.persistent = Some(loaded.clone());
        let run =
            drive_from_countdown_at(h, run, now, frame, &mut |_: &mut Harness, _: u64| {}, speed);
        let race_ms = f64::from(run.race_ms.unwrap());
        assert_eq!(
            completed(&run.story),
            [30],
            "{id}: {race_ms} ms against {target}: {:?}",
            run.story
        );
    }
}
