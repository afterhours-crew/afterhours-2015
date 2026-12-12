// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Style 01's drift trial (#409, gap 5) through the session's result
//! report: `drifttrial_024_nar` completes `Obj02 Drift Trial` and sends
//! `style_01_obj02_pho_feedback_01` with that completion, from the server's
//! own lists (`chapters::style01`: its story event pair and its latched
//! result message).
//!
//! READ, installed (`missionchapters/style01`): reporter #88's result goes
//! straight to `Obj02 Drift Trial`'s Complete and to Bool #50, the
//! message's SendMessage; no filter reads the position on either path, so
//! both follow any reported result, a missed target as well as a met one.
//! OBSERVED, official Manu Easy: the feedback (flat 712) arrives at
//! 860.487 s in the trial's result row 43270 after a met target (telemetry
//! `rslt=1&plce=1`). No official drift trial of this objective with a
//! missed target is recorded.
//! CONSTRUCTED: the test catalog holds objective 30, not the installed one,
//! so the installed completion rule and latch are re-homed on objective 30
//! with their own categories, as the trial position tests do.
use super::*;
use crate::net::items::story::Action;
use nfs_content::progression::{
    conditions::{Condition, Fact},
    results::Completion,
};
use nfs_storage::{InventoryRepository, Timestamp};

const DRIFT_TRIAL: u64 = 2_493_080_601_309_776_656;

/// The test catalog with objective 30 active, completing as `rule` does,
/// and `messages` as its phone content.
pub(super) fn story(
    rule: Completion,
    messages: crate::messages::Content,
) -> (
    Arc<crate::progression::Content>,
    Arc<crate::persistent::Loaded>,
) {
    let mut progression =
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_objective_results(vec![Completion {
                objective: 30,
                enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
                ..rule
            }])
            .unwrap();
    progression.messages = Some(Arc::new(messages));
    let progression = Arc::new(progression);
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

/// A met and a missed target alike: one completion of the trial's objective
/// carrying the feedback, nothing else.
#[test]
fn the_style01_drift_trial_completes_with_its_feedback_on_any_reported_result() {
    let Some(mut installed) = installed() else {
        return;
    };
    let style01 = crate::messages::chapters::style01::CHAPTER;
    let Some(&(id, objective)) = style01
        .story_events
        .iter()
        .find(|(event, _)| event.ends_with("/drifttrial_024_nar"))
    else {
        panic!("style01 prepares no drifttrial_024_nar")
    };
    assert_eq!(objective, DRIFT_TRIAL);
    let [feedback] = style01.result_messages else {
        panic!("one style01 latched message: {:?}", style01.result_messages)
    };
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
    assert!(rule.categories.is_subset(&content.event().categories));
    let latches: Vec<_> = installed
        .index
        .result_latch_messages(&BTreeSet::from([(*feedback).to_owned()]))
        .unwrap()
        .into_iter()
        .map(|latch| nfs_content::messages::result_latch::Latched {
            enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
            ..latch
        })
        .collect();
    let [latch] = latches.as_slice() else {
        panic!("one latched message: {latches:?}")
    };
    assert!(latch.requirement.is_none());
    let hash = latch.hash;
    let messages = crate::messages::Content::prepare(&mut installed.index)
        .unwrap()
        .with_result_latches(latches)
        .unwrap();
    let (progression, loaded) = story(rule, messages);
    for human in [target - 1, target] {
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
        let story: Vec<_> = run
            .story
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    Action::Complete { .. }
                        | Action::CompleteWithFeedback { .. }
                        | Action::Message { .. }
                )
            })
            .collect();
        assert!(
            matches!(
                story.as_slice(),
                [Action::CompleteWithFeedback { objective: 30, hash: h, manager: crate::messages::Manager::Normal }] if *h == hash
            ),
            "{id}: score {human} against {target}: {:?}",
            run.story
        );
    }
}
