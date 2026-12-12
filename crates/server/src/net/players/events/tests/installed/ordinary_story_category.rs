// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! An ordinary event whose authored categories hold a story rule's
//! categories (#409, round 22; proposal
//! `specs/proposals/ordinary-event-sharing-a-story-category.md`).
//!
//! RAN (round 22 receipt, story cases `won-drift-contest-027-top2` and
//! three more): once style01 lists `driftcontest_027_nar`, its installed
//! result rule (`Obj01 Drift Contest`, reporter #87) is loaded, and the
//! ordinary `driftcontest_027`, finished at the amy-won save where that
//! objective is not active, was refused (`owned event rejected ...
//! error=Shape`) and torn down.
//! READ, installed (asserted below): the ordinary contest's categories hold
//! the rule's categories, as the story variant's do.
//! CONSTRUCTED: the test catalog holds objective 30, not the installed one,
//! so the installed rule is re-homed on objective 30 with its own
//! categories, as the style01 and trial position tests do. Objective 30 is
//! inactive in both saves used: before it is reached (no objective
//! completed, the amy-won case) and after it is completed (EVT-NAR-001).
use super::*;
use nfs_content::progression::{
    conditions::{Condition, Fact},
    results::Completion,
};

const DRIFT_CONTEST: u64 = 2_518_890_563_418_756_813;
const ORDINARY: &str = "gameplay/gamemodes/driftcontest_027";

/// The installed `Obj01 Drift Contest` rule re-homed on objective 30, the
/// ordinary contest and its story variant, prepared.
struct Contest {
    world: World,
    scoring: Arc<crate::scoring::Content>,
    ordinary: event_logic::Content,
    story: event_logic::Content,
    progression: Arc<crate::progression::Content>,
}

fn contest() -> Option<Contest> {
    let mut installed = installed()?;
    let style01 = crate::messages::chapters::style01::CHAPTER;
    let &(story_id, objective) = style01
        .story_events
        .iter()
        .find(|(event, _)| event.ends_with("/driftcontest_027_nar"))
        .expect("style01 prepares driftcontest_027_nar");
    assert_eq!(objective, DRIFT_CONTEST);
    let prepared = installed.prepare(&[ORDINARY, story_id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let find = |id: &str| {
        prepared
            .contents()
            .find(|c| c.event().game_mode_id == id)
            .unwrap_or_else(|| panic!("{id} prepared"))
            .clone()
    };
    let (ordinary, story) = (find(ORDINARY), find(story_id));
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = scoring_for(&installed, &prepared);
    let rule = installed
        .index
        .objective_results(&BTreeSet::from([objective]))
        .unwrap()
        .remove(0);
    // The overlap: both versions carry every category of the rule, and
    // both record under one standard event.
    assert!(rule.categories.is_subset(&ordinary.event().categories));
    assert!(rule.categories.is_subset(&story.event().categories));
    assert_eq!(ordinary.standard_event(), story.standard_event());
    let mut progression =
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_objective_results(vec![Completion {
                objective: 30,
                enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
                ..rule
            }])
            .unwrap();
    progression.messages = Some(Arc::new(
        crate::messages::Content::prepare(&mut installed.index).unwrap(),
    ));
    Some(Contest {
        world,
        scoring,
        ordinary,
        story,
        progression: Arc::new(progression),
    })
}

/// The saves in which objective 30 is inactive: not yet reached, and
/// completed.
fn inactive() -> [Arc<crate::persistent::Loaded>; 2] {
    [&[][..], &[10, 20, 30][..]]
        .map(|completed| Arc::new(crate::progression::tests::completed_view(completed)))
}

/// A save in which objective 30 is active: its intro objectives 10 and 20
/// completed through the story policy, as the style01 tests do.
fn active(progression: &crate::progression::Content) -> Arc<crate::persistent::Loaded> {
    use nfs_storage::{InventoryRepository, Timestamp};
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
    Arc::new(
        crate::progression::tests::tables()
            .view(&repository.snapshot(account).unwrap())
            .unwrap(),
    )
}

/// The ordinary contest, driven to its timer's end and won, finishes, pays
/// its durable credit and completes no story objective.
// Spec: EVT-NAR-001 (partly: the ordinary finish of a drift contest whose story objective is inactive is recorded as an attempt; the story invitations are not read)
#[test]
fn the_ordinary_027_contest_with_its_story_rule_inactive_is_an_ordinary_attempt() {
    let Some(contest) = contest() else {
        return;
    };
    for loaded in inactive() {
        let run = drive_drift(
            &contest.world,
            Arc::new(contest.ordinary.clone()),
            contest.scoring.clone(),
            &DriftScores {
                human: 5_000,
                opponents: vec![10, 20, 30],
            },
            Some(contest.progression.clone()),
            Some(loaded),
        );
        assert_eq!(run.position, Some(1), "{ORDINARY}");
        assert!(run.cash.is_some(), "{ORDINARY}: durable credit");
        assert!(
            !run.story.iter().any(|a| matches!(
                a,
                crate::net::items::story::Action::Complete { .. }
                    | crate::net::items::story::Action::CompleteWithFeedback { .. }
            )),
            "{ORDINARY}: {:?}",
            run.story
        );
    }
}

/// At the completion itself: the ordinary finish is a completion under the
/// shared standard event with no story objective, while the story variant
/// finished with the same inactive objective is still refused. With the
/// objective active the story variant completes it, so the refusal is the
/// inactive objective's.
// Spec: EVT-NAR-001 (partly: the completion is recorded under the shared standard event; the story invitations are not read)
#[test]
fn the_027_story_variant_with_its_objective_inactive_is_still_refused() {
    let Some(contest) = contest() else {
        return;
    };
    let finish = event_logic::Finish {
        race_ms: 180_000,
        position: 1,
        participants: 4,
        score: Some(5_000),
    };
    let complete = |content: &event_logic::Content, loaded: Arc<crate::persistent::Loaded>| {
        let mut h = harness(&contest.world, Arc::new(content.clone()));
        h.listener.progression = Some(contest.progression.clone());
        h.listener.persistent = Some(loaded);
        h.listener
            .event_completion(content, h.participant, 1, finish, 0, None)
    };
    for loaded in inactive() {
        let ordinary = complete(&contest.ordinary, loaded.clone())
            .expect("the ordinary finish is accepted")
            .expect("thresholds present");
        assert!(ordinary.story.is_none());
        assert_eq!(
            ordinary.event.as_ref().map(|c| c.event_id),
            Some(contest.ordinary.standard_event())
        );
        assert!(matches!(
            complete(&contest.story, loaded),
            Err(replication::Error::Shape)
        ));
    }
    let story = complete(&contest.story, active(&contest.progression))
        .expect("the active story variant is accepted")
        .expect("thresholds present");
    assert_eq!(story.story.map(|s| s.objective), Some(30));
}

/// The guard on `event_logic::Content::played` (review of the round 22
/// fix): every event the server lists as a story event is named as a story
/// variant, so a listed story event is never classed as ordinary and its
/// inactive rule never paid as an ordinary attempt.
#[test]
fn every_listed_story_event_is_named_as_a_story_variant() {
    use crate::event_logic::request::{AMY_OPENING_SPRINTS, OPENING_STORY_EVENTS, story_variant};
    for (id, _) in OPENING_STORY_EVENTS
        .iter()
        .chain(AMY_OPENING_SPRINTS.iter())
    {
        assert!(story_variant(id), "{id}");
    }
}

/// An inactive rule that carries authored result messages sends none of
/// them for an ordinary finish and refuses a story variant's; once its
/// objective is active the ordinary finish sends them (CONSTRUCTED rule on
/// the test catalog's objective 30, categories 71, one message for every
/// position).
#[test]
fn an_ordinary_finish_sends_no_message_of_an_inactive_story_rule() {
    use crate::progression::results::{POSITION_TAG, Played};
    use nfs_content::progression::results::{Compare, Feedback, Requirement};
    let content = crate::progression::Content::from_json(&crate::progression::tests::combined())
        .unwrap()
        .with_objective_results(vec![Completion {
            objective: 30,
            categories: BTreeSet::from([71]),
            details: ("constructed".into(), 0),
            enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
            requirement: None,
            speed: None,
            feedback: vec![Feedback {
                hash: 0x135,
                manager: 4,
                requirement: Requirement {
                    tag: POSITION_TAG.into(),
                    any: vec![(Compare::GreaterOrEqual, 1)],
                },
            }],
        }])
        .unwrap();
    let categories = BTreeSet::from([71]);
    for loaded in inactive() {
        for position in 1..=4 {
            assert_eq!(
                content
                    .played_result_feedback(Played::Ordinary, &categories, position, &loaded)
                    .unwrap(),
                vec![]
            );
            assert_eq!(
                content
                    .played_result_objective(Played::Ordinary, &categories, position, &loaded)
                    .unwrap(),
                None
            );
            assert!(
                content
                    .played_result_feedback(Played::Story, &categories, position, &loaded)
                    .is_err()
            );
        }
    }
    let active = active(&content);
    assert_eq!(
        content
            .played_result_feedback(Played::Ordinary, &categories, 1, &active)
            .unwrap(),
        vec![(0x135, 4)]
    );
}
