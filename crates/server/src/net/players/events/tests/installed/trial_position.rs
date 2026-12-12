// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The position a trial reports to the story's result filters (#409): 1 when
//! its target is met, 0 when it is missed, the value of the Speedwall
//! progress (`event_logic::Content::speedwall_position`).
//!
//! The two citations below were not opened by the lane that wrote this file.
//! They come from the round 21 results-and-levels trace and were opened and
//! verified by the lane's second review (9 December 2026, server 065c0aab);
//! its receipts are the `confirmed` entries "READ, installed grounding" and
//! "OBSERVED, official grounding" of the groundwork-addendum review in the
//! round 21 report `r21/results-b.txt`, with its evidence folder
//! `r21/review2-ground/` (project scratch, not in this repository).
//!
//! READ (verified by that review in the trace's dumps `c-dtanalysis.txt`,
//! `c-dtgm.txt`, `c-ttanalysis.txt`, `c-ttgm.txt` and the prefab's EBX
//! dump), installed: the drift trial's result analysis writes 1 or 0 (score
//! against target) to the participant property its game mode's Result links
//! as the position score, and the time trial does the same through its
//! Gold/Failed switch; the prefab `messagefork_wonornot` reads that score
//! with filter #4 `== 1` (won) and #5 `!= 1`.
//!
//! OBSERVED (verified by that review in `failed-trial-rep/skeptic/
//! spike-2040-2062.txt:12`, `gap-grounding/review/msgs.out:18` and the
//! client telemetry), official: the spike-easy Speedwall row at 2059.946 s
//! holds position 0 for a missed time trial and Speed 01's retry invitation
//! arrives at that time; two narrative objectives stay open on a miss and
//! complete on the later pass (manu-medium DriftTrial_026_NAR, spike-medium
//! Time_Trial_033_NAR).
//!
//! Two filters are read from the installation (outlaw02 #75 `== 1`, crew01
//! #69 `<= 3`) and the third is the comparison of `messagefork_wonornot` #5
//! (`!= 1`); each is re-homed, as the contest tests above do, on the test
//! catalog's objective 30 and the driven trial's categories. No story event
//! prepared today pairs a trial with a position filter.
//!
//! Not asserted: a missed trial against `<= 3`. The filter is a plain
//! comparison, which 0 passes. READ: the six chapter briefs that were read
//! (build02, crew01, dragrace01, outlaw02, speed01, style01) hold three
//! `<= 3` position filters: crew01 #69, speed01 #194, and style01 #20
//! through the prefab `messagefork_top3ornot` #7 on Obj05 Touge. None of
//! the three is on a trial; the other chapters were not read, and no
//! recording shows a trial behind such a filter, so neither outcome is
//! grounded. A decision was made (round 22, d4) that this stays unasserted.
use super::*;
use nfs_content::messages::result_latch::Latched;
use nfs_content::progression::{
    conditions::{Condition, Fact},
    results::{Compare, Completion, Feedback, Requirement},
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
    story_with(categories, Some(requirement), Vec::new(), None)
}

/// The same story with the result messages of objective 30 (`feedback`) and
/// the phone content that holds them and the latched result messages.
fn story_with(
    categories: &BTreeSet<u32>,
    requirement: Option<Requirement>,
    feedback: Vec<Feedback>,
    messages: Option<crate::messages::Content>,
) -> (
    Arc<crate::progression::Content>,
    Arc<crate::persistent::Loaded>,
) {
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
                feedback,
            }])
            .unwrap();
    progression.messages = messages.map(Arc::new);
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

/// The result messages of a trial read the same 1 or 0 as its objective
/// (`events/reporting.rs`, `queue_result_story`): a drift trial one point
/// under its target sends neither a `position == 1` feedback message nor a
/// `position == 1` latched message, and sends the `position != 1` feedback;
/// at its target it sends both `== 1` messages and not the `!= 1` one. The
/// objective completes on any reported result here, so only the messages
/// read the position.
///
/// READ: the latched message and its `== 1` filter are the installed
/// outlaw02 good-result message (asserted below), and the two feedback
/// messages are the installed pair of build01's Obj04.
/// CONSTRUCTED: both are re-homed on the test catalog's objective 30 and the
/// driven trial's categories, and the feedback pair is given the two
/// comparisons of `messagefork_wonornot` (#4 `== 1`, #5 `!= 1`) in place of
/// its own. No story event prepared today pairs a trial with a result
/// message.
#[test]
fn a_missed_drift_trial_sends_no_first_place_result_message_and_a_met_one_does() {
    use crate::net::items::story::Action;
    let Some(mut installed) = installed() else {
        return;
    };
    let id = "gameplay/gamemodes/drifttrial_023_nar";
    let prepared = installed.prepare(&[id]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = scoring_for(&installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    let categories = content.event().categories.clone();
    let target = content.event().game_mode.target_score.unwrap() as i32;
    let position = |compare| Requirement {
        tag: crate::progression::results::POSITION_TAG.into(),
        any: vec![(compare, 1)],
    };
    let latches: Vec<Latched> = installed
        .index
        .result_latch_messages(&std::collections::BTreeSet::from([
            "gameplay/progression/messages/outlaw_02_obj05_msg_feedback_goodresult_highrep_01"
                .to_owned(),
        ]))
        .unwrap()
        .into_iter()
        .map(|latch| Latched {
            categories: categories.clone(),
            enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
            ..latch
        })
        .collect();
    let [latched] = latches.as_slice() else {
        panic!("one latched message: {latches:?}");
    };
    assert_eq!(
        latched.requirement.as_ref().unwrap().any,
        [(Compare::Equal, 1)]
    );
    let latched = latched.hash;
    let obj04 = installed
        .index
        .objective_results(&std::collections::BTreeSet::from([
            2_838_912_880_632_049_317,
        ]))
        .unwrap()
        .remove(0);
    let [first, not_first] = obj04.feedback.as_slice() else {
        panic!("two result messages: {:?}", obj04.feedback);
    };
    let (first, not_first) = (
        Feedback {
            requirement: position(Compare::Equal),
            ..first.clone()
        },
        Feedback {
            requirement: position(Compare::NotEqual),
            ..not_first.clone()
        },
    );
    let mut hashes = [latched, first.hash, not_first.hash];
    hashes.sort_unstable();
    assert!(hashes.windows(2).all(|w| w[0] != w[1]), "{hashes:?}");
    let messages = crate::messages::Content::prepare(&mut installed.index)
        .unwrap()
        .with_result_latches(latches)
        .unwrap();
    let feedback = vec![first.clone(), not_first.clone()];
    let (first, not_first) = (first.hash, not_first.hash);
    let (progression, loaded) = story_with(&categories, None, feedback, Some(messages));
    let mut met = vec![first, latched];
    met.sort_unstable();
    for (human, expected) in [(target - 1, vec![not_first]), (target, met)] {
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
        let mut sent: Vec<u32> = run
            .story
            .iter()
            .filter_map(|a| match a {
                Action::Message { hash, .. } | Action::CompleteWithFeedback { hash, .. } => {
                    Some(*hash)
                }
                _ => None,
            })
            .collect();
        sent.sort_unstable();
        assert_eq!(
            sent, expected,
            "{id}: score {human} against {target} (first {first}, not first {not_first}, \
             latched {latched}): {:?}",
            run.story
        );
        assert_eq!(completed(&run.story), [30], "{id}: {:?}", run.story);
    }
}
