// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Outlaw 02's drift trial, `drifttrial_007_nar` (#409, lane outlaw2): the
//! event `EVENT: Obj05 Drift trial` completes on, prepared with its own
//! pursuit instance, and its result against the installed filter #75
//! (`position == 1`) and the latched good-result message #97.
//!
//! READ, installed (`levels/genesis01/district02_drifttrials/
//! layer2_drift_trial_007_content_schematic`, dumped with the research
//! content reader): two PursuitHeatInstanceEntityData (MinHeatLevel 5,
//! MaxHeatLevel 6), three CopSpawnPatrolEntityData (RequiredHeat 0,
//! AutoSpawn false), the same shape as `time_trial_020_nar`'s instance
//! (`nfs_content::pursuit::instance`). The event's police are the
//! instance's own patrols, which only a client's patrol request places;
//! the server serves that request for any prepared event with an instance
//! (`net::players::pursuits`, `instance_patrol`), so the event needs no
//! dispatch of its own.
//!
//! OBSERVED, official (outlaw-medium-long re-decode): pursuits ran inside
//! both story runs of the event (episodes 1 and 2, created at 169.0 s and
//! 421.7 s, each at heat 5, the instance minimum); the met run's result row
//! 24536 (473.395 s) carries a gameplay selector-81 call (method 0, 29
//! bits; the research vault names it an `AchievementManagerEntityData`
//! call, not traced here) before the message call (selector 106 method 2) of
//! `outlaw_02_obj05_msg_feedback_goodresult_highrep_01`.
use super::*;
use crate::net::items::story::Action;
use nfs_content::progression::{
    conditions::{Condition, Fact},
    results::Compare,
};

const DRIFT_TRIAL: &str = "gameplay/gamemodes/drifttrial_007_nar";
/// outlaw02 `EVENT: Obj05 Drift trial`.
const OBJ05_DRIFT_TRIAL: u64 = 2_866_680_567_972_885_865;
const GOOD_RESULT: &str =
    "gameplay/progression/messages/outlaw_02_obj05_msg_feedback_goodresult_highrep_01";

/// The test catalog with objective 30 active and completing on a reported
/// result of `categories` that passes `requirement` (the pattern of
/// `trial_position.rs`), with the phone content that holds the latched
/// result messages.
fn story_with(
    categories: &BTreeSet<u32>,
    requirement: Option<nfs_content::progression::results::Requirement>,
    messages: crate::messages::Content,
) -> (
    Arc<crate::progression::Content>,
    Arc<crate::persistent::Loaded>,
) {
    use nfs_content::progression::results::Completion;
    use nfs_services::story::Prepared;
    use nfs_storage::{InventoryRepository, Timestamp};
    let mut progression =
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_objective_results(vec![Completion {
                objective: 30,
                categories: categories.clone(),
                details: ("constructed".into(), 0),
                enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
                requirement,
                speed: None,
                feedback: Vec::new(),
            }])
            .unwrap();
    progression.messages = Some(Arc::new(messages));
    let progression = Arc::new(progression);
    let (repository, account, _) = crate::progression::tests::local();
    let policy = progression.catalog.story_policy(progression.settings);
    for objective in [10, 20] {
        let before = repository.snapshot(account).unwrap();
        let Prepared::Mutation(batch) = policy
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

#[test]
fn the_outlaw_02_drift_trial_prepares_with_its_own_pursuit_instance() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&[DRIFT_TRIAL]);
    let content = prepared.contents().next().unwrap().clone();
    let instance = content
        .event()
        .pursuit_instance
        .as_ref()
        .expect("the drift trial's pursuit instance");
    assert_eq!(
        instance.range,
        Some(nfs_content::pursuit::HeatRange {
            minimum: 5,
            maximum: 6
        })
    );
    assert_eq!(instance.patrols.len(), 3);
    assert!(
        instance
            .patrols
            .iter()
            .all(|p| !p.patrol.auto_spawn && p.patrol.required_heat == 0),
        "{:?}",
        instance.patrols
    );
}

/// One point under its target the drift trial completes nothing and sends
/// no good-result message; at its target it completes the objective and the
/// message rides the completion.
///
/// READ: the objective's rule (filter #75 `== 1` wired straight to
/// Complete) and the latched message (#97 behind Bool #32, set by filter
/// #75's pass) as the installation gives them for this event's categories.
/// CONSTRUCTED: both are re-homed on the test catalog's objective 30 (its
/// enable condition is that objective's activity).
#[test]
fn the_outlaw_02_drift_trial_completes_and_sends_its_good_result_only_at_its_target() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&[DRIFT_TRIAL]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = scoring_for(&installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    let categories = content.event().categories.clone();
    let target = content.event().game_mode.target_score.unwrap() as i32;
    let rules = installed
        .index
        .objective_results(&BTreeSet::from([OBJ05_DRIFT_TRIAL]))
        .unwrap();
    let [rule] = rules.as_slice() else {
        panic!("one result rule: {rules:?}")
    };
    // The rule names the chapter category the event carries.
    assert!(rule.categories.is_subset(&categories), "{rule:?}");
    let categories = rule.categories.clone();
    let requirement = rule.requirement.clone().expect("a filtered completion");
    assert_eq!(requirement.any, [(Compare::Equal, 1)]);
    let latches: Vec<_> = installed
        .index
        .result_latch_messages(&BTreeSet::from([GOOD_RESULT.to_owned()]))
        .unwrap();
    let [latch] = latches.as_slice() else {
        panic!("one latched message: {latches:?}")
    };
    assert_eq!(latch.categories, categories);
    assert_eq!(
        latch.requirement.as_ref().unwrap().any,
        [(Compare::Equal, 1)]
    );
    let good = latch.hash;
    let latch = nfs_content::messages::result_latch::Latched {
        enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
        ..latch.clone()
    };
    let messages = crate::messages::Content::prepare(&mut installed.index)
        .unwrap()
        .with_result_latches(vec![latch])
        .unwrap();
    let (progression, loaded) = story_with(&categories, Some(requirement), messages);
    for (human, met) in [(target - 1, false), (target, true)] {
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
        assert_eq!(run.score, Some(human), "{DRIFT_TRIAL}");
        let completed: Vec<u64> = run
            .story
            .iter()
            .filter_map(|a| a.completed_objective())
            .collect();
        let sent: Vec<u32> = run
            .story
            .iter()
            .filter_map(|a| match a {
                Action::Message { hash, .. } | Action::CompleteWithFeedback { hash, .. } => {
                    Some(*hash)
                }
                _ => None,
            })
            .collect();
        if met {
            assert_eq!(completed, [30], "{:?}", run.story);
            assert_eq!(sent, [good], "{:?}", run.story);
        } else {
            assert!(completed.is_empty(), "{:?}", run.story);
            assert!(sent.is_empty(), "{:?}", run.story);
        }
    }
}
