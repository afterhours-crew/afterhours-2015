// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::net::items::story::Action;
use nfs_storage::{InventoryRepository, Timestamp};

fn story_finish(
    mode: &str,
) -> (
    Harness,
    nfs_storage::MemoryRepository,
    nfs_storage::AccountId,
) {
    let mut event = fixture::event();
    event.categories = BTreeSet::from([91]);
    event.game_mode_id = mode.into();
    let mut h = started_with(Harness::with(
        event_logic::Content::new(
            event,
            "SpeedWall_SprintRace".into(),
            nfs_services::speedwall::Layout::TimeRep,
        )
        .unwrap(),
    ));
    let progression = Arc::new(
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_objective_results(vec![nfs_content::progression::results::Completion {
                objective: 30,
                categories: BTreeSet::from([91]),
                details: ("constructed".into(), 0),
                enabled: nfs_content::progression::conditions::Condition::all(&[
                    nfs_content::progression::conditions::Fact::Active(30),
                ])
                .unwrap(),
                requirement: Some(nfs_content::progression::results::Requirement {
                    tag: crate::progression::results::POSITION_TAG.into(),
                    any: vec![(nfs_content::progression::results::Compare::Equal, 1)],
                }),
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
    h.listener.persistent = Some(Arc::new(
        crate::progression::tests::tables()
            .view(&repository.snapshot(account).unwrap())
            .unwrap(),
    ));
    h.listener.progression = Some(progression);
    h.run(6000, vec![h.checkpoint(6, 30.)]);
    h.run(7000, vec![h.checkpoint(7, 60.)]);
    (h, repository, account)
}

#[test]
fn story_reporting_waits_for_outro_and_paid_finish_then_blocks_departure_until_commit() {
    let (mut h, repository, account) = story_finish(names::AMY_OPENING_SPRINTS[0].0);
    let award = h
        .listener
        .scoring_state
        .pending_awards
        .back()
        .unwrap()
        .clone();
    assert_eq!(award.story.as_ref().unwrap().objective, 30);
    assert!(h.listener.story_pending.is_empty());
    assert!(!h.race().reporting_started);
    let outro = h.race().sequence.unwrap().1;
    h.run(50000, vec![]);
    assert!(
        h.listener.story_pending.is_empty(),
        "elapsed time cannot invent outro completion"
    );
    h.run(50100, vec![logic(OUTRO_READY, outro)]);
    h.run(50200, vec![h.completed(outro)]);
    h.run(50400, vec![]);
    assert!(
        !h.race().reporting_started,
        "unpaid result cannot start the story handoff"
    );
    h.listener
        .event_credit_committed(h.participant, award.batch_id);
    let reporting = h.run(50600, vec![]);
    let gm = h.race().game_mode;
    assert!(h.race().reporting_started);
    assert!(reporting.calls().contains(&(
        gm,
        h.content.state(Gm::ResultReporting) as u16,
        0,
        Some(h.participant)
    )));
    assert!(!h.race().awaiting_leave);
    let request = h.listener.story_pending.pop_front().unwrap();
    assert_eq!(request.action, Action::Complete { objective: 30 });
    for now in [50800, 51000, 52000] {
        h.run(now, vec![h.leave()]);
        assert!(!h.race().awaiting_leave);
        assert!(
            h.listener.story_pending.is_empty(),
            "result request is emitted once"
        );
    }
    let loaded = h.listener.persistent.as_ref().unwrap();
    assert!(h.listener.event_story_reported(&request, loaded).is_err());
    let completed = commit_result(&request, &repository, account);
    assert!(
        h.listener
            .event_story_reported(&request, &completed)
            .unwrap()
    );
    assert_eq!(
        h.listener.release_event_story(h.participant),
        None,
        "a late credit has no early physical submission to backdate the timer"
    );
    let ending = h.run(52200, vec![]);
    assert!(ending.calls().contains(&(gm, 0, 1, None)));
    assert!(h.race().awaiting_leave);
    h.run(52400, vec![h.leave()]);
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none()
    );
    assert_eq!(h.listener.scoring_state.pending_awards.len(), 1);
    assert!(h.listener.story_pending.is_empty());
}

#[test]
fn full_story_queue_rolls_back_reporting_entry_and_retries_without_duplicate_credit() {
    let (mut h, _, _) = story_finish("gameplay/gamemodes/sprint_race_007");
    let award = h
        .listener
        .scoring_state
        .pending_awards
        .back()
        .unwrap()
        .clone();
    h.listener
        .event_credit_committed(h.participant, award.batch_id);
    let outro = h.race().sequence.unwrap().1;
    h.run(8000, vec![logic(OUTRO_READY, outro)]);
    h.run(8100, vec![h.completed(outro)]);
    let filler = crate::net::items::story::Request {
        participant: h.participant,
        player_index: 0,
        progression: award.story.as_ref().unwrap().progression.clone(),
        action: Action::Complete { objective: 30 },
    };
    h.listener.story_pending = std::iter::repeat_n(filler, MAX_PENDING).collect();
    let blocked = h.run(8300, vec![]);
    assert!(blocked.calls().is_empty());
    assert!(!h.race().reporting_started);
    assert!(!h.race().awaiting_leave);
    h.listener.story_pending.clear();
    h.run(8500, vec![]);
    assert!(h.race().reporting_started);
    assert_eq!(h.listener.story_pending.len(), 1);
    assert_eq!(h.listener.scoring_state.pending_awards.len(), 1);
}

fn commit_result(
    request: &crate::net::items::story::Request,
    repository: &nfs_storage::MemoryRepository,
    account: nfs_storage::AccountId,
) -> crate::persistent::Loaded {
    let policy = request
        .progression
        .catalog
        .story_policy(request.progression.settings);
    let before = repository.snapshot(account).unwrap();
    let nfs_services::story::Prepared::Mutation(batch) = policy
        .complete(
            &before,
            before.generation,
            policy.next_operation(&before).unwrap(),
            30,
            vec![],
        )
        .unwrap()
    else {
        panic!("new report");
    };
    repository.apply(account, &batch, Timestamp(4)).unwrap();
    crate::progression::tests::tables()
        .view(&repository.snapshot(account).unwrap())
        .unwrap()
}

#[test]
fn opening_story_is_submitted_with_the_cooldown_once_and_preserves_the_timer_origin() {
    for (mode, _) in names::AMY_OPENING_SPRINTS {
        let (mut h, repository, account) = story_finish(mode);
        let award = h
            .listener
            .scoring_state
            .pending_awards
            .back()
            .unwrap()
            .clone();
        h.listener
            .event_credit_committed(h.participant, award.batch_id);
        let outro = h.race().sequence.unwrap().1;
        h.run(8000, vec![logic(OUTRO_READY, outro)]);
        assert!(h.listener.story_pending.is_empty());
        let filler = crate::net::items::story::Request {
            participant: h.participant,
            player_index: 0,
            progression: award.story.unwrap().progression,
            action: Action::Complete { objective: 30 },
        };
        h.listener.story_pending = std::iter::repeat_n(filler, MAX_PENDING).collect();
        let blocked = h.run(8100, vec![h.completed(outro)]);
        assert!(blocked.created().is_empty());
        assert!(h.race().outro_story_ms.is_none());
        assert!(h.race().sequence.is_some());
        h.listener.story_pending.clear();
        let ended = h.run(8150, vec![]);
        let &(cooldown_due, cooldown) = h.listener.event_state.cooldowns.back().unwrap();
        assert!(ended.created().contains(&cooldown));
        assert_eq!(cooldown_due, 8150 + COOLDOWN_MS);
        assert_eq!(h.race().outro_story_ms, Some(8150));
        assert!(!h.race().reporting_started && !h.race().awaiting_leave);
        let request = h.listener.story_pending.pop_front().unwrap();
        let completed = commit_result(&request, &repository, account);
        h.listener.world_ms = 8200;
        assert!(
            h.listener
                .event_story_reported(&request, &completed)
                .unwrap()
        );
        let mut foreign = request.clone();
        foreign.participant += 1;
        assert!(
            !h.listener
                .event_story_reported(&foreign, &completed)
                .unwrap()
        );
        h.run(8200, vec![h.leave()]);
        assert!(!h.race().awaiting_leave);
        assert_eq!(h.listener.release_event_story(h.participant), Some(8150));
        h.run(8400, vec![]);
        assert!(h.race().reporting_started && h.race().awaiting_leave);
        assert!(h.listener.story_pending.is_empty());
        assert_eq!(h.listener.scoring_state.pending_awards.len(), 1);
    }
}

#[test]
fn an_opening_result_outside_the_authored_requirement_does_not_queue_an_objective() {
    let (mut h, _, _) = story_finish(names::AMY_OPENING_SPRINTS[0].0);
    let finish = Finish {
        position: 2,
        participants: 2,
        ..h.race().finish.unwrap()
    };
    let loss = h
        .listener
        .event_completion(&h.content, h.participant, 1, finish, 0, None)
        .unwrap()
        .unwrap();
    assert!(
        loss.story.is_none(),
        "the installed placement condition did not pass"
    );
    let race = h
        .listener
        .event_state
        .entries
        .get_mut(&h.participant)
        .unwrap()
        .race
        .as_mut()
        .unwrap();
    race.story = loss.story;
    race.finish = Some(finish);
    let batch = race.credit_batch.unwrap();
    let outro = race.sequence.unwrap().1;
    h.listener.event_credit_committed(h.participant, batch);
    h.run(8000, vec![logic(OUTRO_READY, outro)]);
    h.run(8100, vec![h.completed(outro)]);
    assert!(h.race().outro_story_ms.is_none() && h.listener.story_pending.is_empty());
    h.run(8400, vec![]);
    assert!(h.race().reporting_started && h.race().awaiting_leave);
    assert!(h.listener.story_pending.is_empty());
}
