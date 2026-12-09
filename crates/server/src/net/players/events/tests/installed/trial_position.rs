// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The position a trial reports to the story's result filters (#409): 1 when
//! its target is met, 0 when it is missed, the value of the Speedwall
//! progress (`event_logic::Content::speedwall_position`).
//!
//! Installed: the drift trial's result analysis writes 1 or 0 (score against
//! target) to the participant property its game mode's Result links as the
//! position score, and the time trial does the same through its Gold/Failed
//! switch; the prefab `messagefork_wonornot` reads that score with filter #4
//! `== 1` (won) and #5 `!= 1`. Official: the spike-easy Speedwall row at
//! 2059.946 s holds position 0 for a missed time trial and Speed 01's retry
//! invitation arrives at that time; two narrative objectives stay open on a
//! miss and complete on the later pass (manu-medium DriftTrial_026_NAR,
//! spike-medium Time_Trial_033_NAR).
//!
//! Two filters are read from the installation (outlaw02 #75 `== 1`, crew01
//! #69 `<= 3`) and the third is the comparison of `messagefork_wonornot` #5
//! (`!= 1`); each is re-homed, as the contest tests above do, on the test
//! catalog's objective 30 and the driven trial's categories. No story event
//! prepared today pairs a trial with a position filter.
//!
//! Not asserted: a missed trial against `<= 3`. The filter is a plain
//! comparison, which 0 passes; no installed trial has such a filter and no
//! recording shows one, so neither outcome is grounded.
use super::*;
use nfs_content::progression::{
    conditions::{Condition, Fact},
    results::{Compare, Completion, Requirement},
};
use nfs_storage::{InventoryRepository, Timestamp};

const OUTLAW02_DRIFT_TRIAL: u64 = 2_866_680_567_972_885_865;
const CREW01_TOUGE: u64 = 2_675_938_798_991_808_773;

/// The filters with what a missed and a met trial must do against each
/// (None: not asserted): the installed `position == 1` and `position <= 3`
/// completion filters and the "not first" comparison `!= 1`.
fn filters(installed: &mut Installed) -> [(Requirement, Option<bool>, bool); 3] {
    let rules = installed
        .index
        .objective_results(&std::collections::BTreeSet::from([
            OUTLAW02_DRIFT_TRIAL,
            CREW01_TOUGE,
        ]))
        .unwrap();
    let filter = |objective: u64| {
        rules
            .iter()
            .find(|r| r.objective == objective)
            .and_then(|r| r.requirement.clone())
            .expect("a filtered completion")
    };
    let (first, top_three) = (filter(OUTLAW02_DRIFT_TRIAL), filter(CREW01_TOUGE));
    assert_eq!(first.any, [(Compare::Equal, 1)]);
    assert_eq!(top_three.any, [(Compare::LessOrEqual, 3)]);
    let not_first = Requirement {
        tag: crate::progression::results::POSITION_TAG.into(),
        any: vec![(Compare::NotEqual, 1)],
    };
    [
        (first, Some(false), true),
        (top_three, None, true),
        (not_first, Some(true), false),
    ]
}

/// The test catalog with objective 30 active and completing on a reported
/// result of `categories` whose position passes `requirement`.
fn story(
    categories: &BTreeSet<u32>,
    requirement: Requirement,
) -> (
    Arc<crate::progression::Content>,
    Arc<crate::persistent::Loaded>,
) {
    let progression = Arc::new(
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_objective_results(vec![Completion {
                objective: 30,
                categories: categories.clone(),
                details: ("constructed".into(), 0),
                enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
                requirement: Some(requirement),
                feedback: Vec::new(),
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

fn completed(story: &[crate::net::items::story::Action]) -> Vec<u64> {
    story
        .iter()
        .filter_map(|a| a.completed_objective())
        .collect()
}

/// A drift trial one point under its target does not complete a
/// `position == 1` objective and passes `!= 1`; at its target it completes
/// the `position == 1` and the `position <= 3` objective and does not pass
/// `!= 1`.
#[test]
fn a_missed_drift_trial_reports_no_place_to_the_position_filters_and_a_met_one_first_place() {
    let Some(mut installed) = installed() else {
        return;
    };
    let filters = filters(&mut installed);
    let id = "gameplay/gamemodes/drifttrial_023_nar";
    let prepared = installed.prepare(&[id]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = scoring_for(&installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    let target = content.event().game_mode.target_score.unwrap() as i32;
    for (requirement, missed, met) in filters {
        let (progression, loaded) = story(&content.event().categories, requirement.clone());
        for (human, passes) in [(target - 1, missed), (target, Some(met))] {
            let Some(passes) = passes else {
                continue;
            };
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
            assert_eq!(
                completed(&run.story),
                if passes { vec![30] } else { Vec::new() },
                "{id}: score {human} against {target}, filter {:?}: {:?}",
                requirement.any,
                run.story
            );
        }
    }
}

/// A time trial slower than its target does not complete a `position == 1`
/// objective and passes `!= 1`; within its target it completes the
/// `position == 1` and the `position <= 3` objective and does not pass
/// `!= 1`.
#[test]
fn a_missed_time_trial_reports_no_place_to_the_position_filters_and_a_met_one_first_place() {
    let Some(mut installed) = installed() else {
        return;
    };
    let filters = filters(&mut installed);
    let id = "gameplay/gamemodes/time_trial_020_nar";
    let prepared = installed.prepare(&[id]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let content = prepared.contents().next().unwrap().clone();
    let target = f64::from(content.event().game_mode.target_time.unwrap()) * 1000.;
    for (requirement, missed, met) in filters {
        let (progression, loaded) = story(&content.event().categories, requirement.clone());
        // The synthetic 30 m/s run is within the 162 s target (160.1 s); at
        // 25 m/s it is slower.
        for (speed, passes) in [(25., missed), (SPEED, Some(met))] {
            let Some(passes) = passes else {
                continue;
            };
            let (mut h, run, now, frame, _) = drive_to_intro_end(&world, Arc::new(content.clone()));
            h.listener.progression = Some(progression.clone());
            h.listener.persistent = Some(loaded.clone());
            let run = drive_from_countdown_at(
                h,
                run,
                now,
                frame,
                &mut |_: &mut Harness, _: u64| {},
                speed,
            );
            let race_ms = f64::from(run.race_ms.unwrap());
            assert_eq!(
                race_ms <= target,
                speed == SPEED,
                "{id}: {race_ms} ms against {target}"
            );
            assert_eq!(
                completed(&run.story),
                if passes { vec![30] } else { Vec::new() },
                "{id}: {race_ms} ms against {target}, filter {:?}: {:?}",
                requirement.any,
                run.story
            );
        }
    }
}
