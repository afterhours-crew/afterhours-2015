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
    story_finish_with(mode, None)
}

/// As `story_finish`; with `delay`, the result objective (30) has a main
/// successor that its completion activates and that is a 10 s timer Delay
/// (the installed Obj02 / Obj04 "Delay" after an opening sprint).
fn story_finish_with(
    mode: &str,
    delay: Option<u64>,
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
    let mut json = crate::progression::tests::combined();
    if let Some(successor) = delay {
        json["restoration"]["branches"][0]["objectives"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"id": successor, "active": {"completed": 30}}));
        json["entities"]["branches"][0]["roles"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"kind": "objective", "id": successor}));
        json["entities"]["content"]["profiles"][0]["serializers"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!("rpc_flags"));
    }
    let delays = delay
        .map(|objective| nfs_content::progression::delays::Delay {
            objective,
            duration: std::time::Duration::from_secs(10),
        })
        .into_iter()
        .collect();
    let progression = Arc::new(
        crate::progression::Content::from_json(&json)
            .unwrap()
            .with_objective_delays(delays)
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
                speed: None,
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

/// Spec: none (proposal `progression-fires-at-an-objective-completion.md`,
/// point 3). A race result's completion fires, attached to the objective the
/// race reports, are held by the story worker's commit
/// (`story_committed`, the reported branch) and leave with the race's
/// Ending pass, after the root's release; the completion call itself is
/// announced at the commit. OBSERVED, official mro-easy: the result row
/// 3,041.280 s closes with `s0 m1` and the fires `[6]`, `[39]` on bus 141
/// go one row later (3,041.381 s). CONSTRUCTED: the progression (objective
/// 30 with those two rows attached) and the race (`story_finish`).
#[test]
fn a_reported_results_completion_fires_wait_for_the_ending_pass() {
    let (mut h, repository, account) = story_finish(names::AMY_OPENING_SPRINTS[0].0);
    let award = h
        .listener
        .scoring_state
        .pending_awards
        .back()
        .unwrap()
        .clone();
    let outro = h.race().sequence.unwrap().1;
    h.run(50100, vec![logic(OUTRO_READY, outro)]);
    h.run(50200, vec![h.completed(outro)]);
    h.listener
        .event_credit_committed(h.participant, award.batch_id);
    h.run(50600, vec![]);
    assert!(h.race().reporting_started);
    let mut request = h.listener.story_pending.pop_front().unwrap();
    assert_eq!(request.action, Action::Complete { objective: 30 });
    let row = |ordinal| nfs_content::logic_events::CompletionFire {
        bus: 141,
        ordinal,
        telemetry: false,
    };
    let progression = Arc::new(
        (*request.progression)
            .clone()
            .with_completion_fires(std::collections::BTreeMap::from([(
                30,
                vec![row(6), row(39)],
            )]))
            .unwrap(),
    );
    request.progression = progression.clone();
    // The participant's progression roots, as the session creates them.
    let before = h.listener.persistent.clone().unwrap();
    let restored = progression
        .catalog
        .restore(&before, progression.settings)
        .unwrap();
    let scene = h.scene();
    for branch in [
        crate::progression::Branch::Intro,
        crate::progression::Branch::Main,
    ] {
        let creation = progression
            .construction
            .build(
                branch,
                restored.branch(branch),
                h.participant,
                scene,
                |_, _| {
                    Some(crate::progression::entities::SceneEndpoint {
                        ghost: scene,
                        selector: 1,
                    })
                },
            )
            .unwrap();
        h.listener
            .players
            .spawn_entities(vec![creation], progression.construction.content())
            .unwrap();
    }
    let completed = commit_result(&request, &repository, account);
    assert!(
        h.listener
            .event_story_reported(&request, &completed)
            .unwrap()
    );
    h.listener.outbound.rpcs.clear();
    h.listener
        .story_committed(
            &request,
            crate::net::items::story::Committed {
                loaded: Arc::new(completed),
                items: Arc::new(nfs_world::items::Collection::default()),
                notifications: vec![],
                reward: None,
            },
        )
        .unwrap();
    let committed: Vec<HostRpc> = h.listener.outbound.rpcs.drain(..).collect();
    let completion = committed
        .iter()
        .find_map(|c| match c {
            HostRpc::Query(q) if q.method == 2 => Some(q.entity),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no completion call in {committed:?}"));
    let fires: Vec<HostRpc> = [6, 39]
        .into_iter()
        .map(|ordinal| {
            HostRpc::Event(nfs_world::logic::Fire {
                events: nfs_world::logic::Events::one(ordinal),
                player: None,
                target: EntityRef {
                    ghost: completion,
                    entity: 141,
                },
            })
        })
        .collect();
    assert!(
        !committed.iter().any(|c| matches!(c, HostRpc::Event(_))),
        "held at the commit: {committed:?}"
    );
    assert!(!h.race().awaiting_leave);
    let gm = h.race().game_mode;
    let ending = h.run(52200, vec![]);
    assert!(h.race().awaiting_leave, "the Ending pass released the root");
    let release = ending
        .rpcs
        .iter()
        .position(
            |c| matches!(c, HostRpc::GameMode(g) if (g.target, g.selector, g.method) == (gm, 0, 1)),
        )
        .unwrap_or_else(|| panic!("no root release in {:?}", ending.rpcs));
    // Sent once, as the pass's last calls, after the root's release.
    assert_eq!(
        &ending.rpcs[ending.rpcs.len() - 2..],
        &fires[..],
        "{:?}",
        ending.rpcs
    );
    assert!(release < ending.rpcs.len() - 2, "{:?}", ending.rpcs);
    assert_eq!(
        ending
            .rpcs
            .iter()
            .filter(|c| matches!(c, HostRpc::Event(_)))
            .count(),
        2
    );
    assert!(!h.run(52400, vec![]).rpcs.contains(&fires[0]));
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

/// E1026 flow 9, both opening sprints: the result's completion calls leave
/// in the frame that ends the outro and creates the cooldown (269,798 and
/// 809,698 ms). The result is handed to the worker at the outro's Stop, once,
/// and its committed announcement waits for the outro's end.
#[test]
fn opening_story_is_submitted_at_the_stop_once_and_announced_from_the_outros_end() {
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
        // A full story queue holds the Stop back together with its
        // submission; the same input is retried once the queue drains.
        let filler = crate::net::items::story::Request {
            participant: h.participant,
            player_index: 0,
            progression: award.story.unwrap().progression,
            action: Action::Complete { objective: 30 },
        };
        h.listener.story_pending = std::iter::repeat_n(filler, MAX_PENDING).collect();
        let blocked = h.run(7950, vec![logic(OUTRO_READY, outro)]);
        assert!(blocked.rpcs.is_empty());
        assert_eq!(h.race().sequence, Some((Sequence::Outro, outro, false)));
        assert!(h.race().result_submitted_ms.is_none());
        h.listener.story_pending.clear();
        let stopped = h.run(8000, vec![]);
        assert!(
            stopped
                .rpcs
                .iter()
                .any(|r| matches!(r, HostRpc::SequenceStop(stop) if stop.sequence == outro))
        );
        assert_eq!(h.race().sequence, Some((Sequence::Outro, outro, true)));
        assert_eq!(h.race().result_submitted_ms, Some(8000));
        assert!(h.race().outro_story_ms.is_none());
        assert_eq!(h.listener.story_pending.len(), 1);
        let request = h.listener.story_pending.pop_front().unwrap();
        assert_eq!(request.action, Action::Complete { objective: 30 });
        // The worker commits within the tick. The commit stays unannounced
        // while the stopped outro runs, for this participant's result only
        // and no longer than the outro's own completion deadline.
        let completed = commit_result(&request, &repository, account);
        h.listener.world_ms = 8050;
        assert!(h.listener.story_announcement_held(&request));
        let mut foreign = request.clone();
        foreign.participant += 1;
        assert!(!h.listener.story_announcement_held(&foreign));
        let mut other = request.clone();
        other.action = Action::Complete { objective: 20 };
        assert!(!h.listener.story_announcement_held(&other));
        h.listener.world_ms = 8000 + OUTRO_COMPLETION_MS;
        assert!(h.listener.story_announcement_held(&request));
        h.listener.world_ms = 8000 + OUTRO_COMPLETION_MS + 50;
        assert!(!h.listener.story_announcement_held(&request));
        // Announced then without the outro's end, it is a plain completion:
        // no result is reported and the race keeps no timer origin.
        assert!(
            !h.listener
                .event_story_reported(&request, &completed)
                .unwrap()
        );
        // The client's completion ends the outro: the cooldown is created
        // and the held announcement is released on that same tick.
        h.listener.world_ms = 8100;
        let ended = h.run(8100, vec![h.completed(outro)]);
        let &(cooldown_due, cooldown) = h.listener.event_state.cooldowns.back().unwrap();
        assert!(ended.created().contains(&cooldown));
        assert_eq!(cooldown_due, 8100 + COOLDOWN_MS);
        assert_eq!(h.race().outro_story_ms, Some(8100));
        assert_eq!(h.race().result_submitted_ms, Some(8000));
        assert!(
            h.listener.story_pending.is_empty(),
            "the result is submitted once"
        );
        assert!(!h.listener.story_announcement_held(&request));
        assert!(!h.race().reporting_started && !h.race().awaiting_leave);
        assert!(
            h.listener
                .event_story_reported(&request, &completed)
                .unwrap()
        );
        assert!(
            !h.listener
                .event_story_reported(&foreign, &completed)
                .unwrap()
        );
        h.run(8200, vec![h.leave()]);
        assert!(!h.race().awaiting_leave);
        assert_eq!(h.listener.release_event_story(h.participant), Some(8100));
        h.run(8400, vec![]);
        assert!(h.race().reporting_started && h.race().awaiting_leave);
        assert!(h.listener.story_pending.is_empty());
        assert_eq!(h.listener.scoring_state.pending_awards.len(), 1);
    }
}

/// A credit that commits between the Stop and the outro's end is submitted at
/// that end, as before the Stop submission existed; nothing is held.
#[test]
fn an_opening_result_paid_after_the_stop_is_submitted_at_the_outros_end() {
    for (mode, _) in names::AMY_OPENING_SPRINTS {
        let (mut h, _, _) = story_finish(mode);
        let award = h
            .listener
            .scoring_state
            .pending_awards
            .back()
            .unwrap()
            .clone();
        let outro = h.race().sequence.unwrap().1;
        h.run(8000, vec![logic(OUTRO_READY, outro)]);
        assert_eq!(h.race().sequence, Some((Sequence::Outro, outro, true)));
        assert!(h.race().result_submitted_ms.is_none());
        assert!(h.listener.story_pending.is_empty());
        h.listener
            .event_credit_committed(h.participant, award.batch_id);
        h.listener.world_ms = 8100;
        let ended = h.run(8100, vec![h.completed(outro)]);
        let &(cooldown_due, cooldown) = h.listener.event_state.cooldowns.back().unwrap();
        assert!(ended.created().contains(&cooldown));
        assert_eq!(cooldown_due, 8100 + COOLDOWN_MS);
        assert_eq!(h.race().result_submitted_ms, Some(8100));
        assert_eq!(h.race().outro_story_ms, Some(8100));
        let request = h.listener.story_pending.pop_front().unwrap();
        assert_eq!(request.action, Action::Complete { objective: 30 });
        assert!(h.listener.story_pending.is_empty());
        assert!(!h.listener.story_announcement_held(&request));
    }
}

/// E1026 flow 9, Obj02 after the first opening sprint and Obj04 after the
/// second: the Delay's expiry (progression s84 m0, s88 m2 and the phone
/// invitation s106 m2) left one host frame before the cooldown's deletion
/// (279,692 vs 279,793 ms; 819,593 vs 819,693 ms) and 9,894 / 9,895 ms after
/// the completion calls, which shared the cooldown's creation frame (269,798
/// and 809,698 ms). On the world tick: the expiry's transaction is handed
/// over at the outro's end + 9,900 ms, announced on + 9,950 ms and the
/// cooldown is deleted on + 10,000 ms.
#[test]
fn an_opening_results_delay_expires_one_tick_before_its_cooldown_is_deleted() {
    const SUCCESSOR: u64 = 40;
    const STOP: u64 = 8_000;
    const END: u64 = 8_100;
    for (mode, _) in names::AMY_OPENING_SPRINTS {
        let (mut h, repository, account) = story_finish_with(mode, Some(SUCCESSOR));
        // The objective timers run for a participant that has entered the
        // world (`entered`).
        enter_free_roam(&mut h.listener, h.participant);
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
        // One world tick in the loop's order: the objective timers
        // (`advance_sequences`), then the events.
        fn tick(h: &mut Harness, now: u64, inputs: Vec<Input>) -> Delivered {
            h.listener.advance_objective_timers(now).unwrap();
            h.listener.world_ms = now;
            h.run(now, inputs)
        }
        tick(&mut h, STOP - 50, vec![]);
        tick(&mut h, STOP, vec![logic(OUTRO_READY, outro)]);
        let request = h.listener.story_pending.pop_front().unwrap();
        assert_eq!(request.action, Action::Complete { objective: 30 });
        let completed = commit_result(&request, &repository, account);
        tick(&mut h, STOP + 50, vec![]);
        assert!(h.listener.story_announcement_held(&request));
        // The outro's end: the cooldown's creation and the result's
        // announcement share this tick.
        let completion = h.completed(outro);
        let ended = tick(&mut h, END, vec![completion]);
        let &(cooldown_due, cooldown) = h.listener.event_state.cooldowns.back().unwrap();
        assert!(ended.created().contains(&cooldown));
        assert_eq!(cooldown_due, END + COOLDOWN_MS);
        assert!(!h.listener.story_announcement_held(&request));
        // `story_committed` for an accepted event result.
        assert!(
            h.listener
                .event_story_reported(&request, &completed)
                .unwrap()
        );
        let generation = completed.generation();
        let ended_ms = h.listener.release_event_story(h.participant).unwrap();
        assert_eq!(ended_ms, END);
        h.listener
            .objective_timers
            .get_mut(&h.participant)
            .expect("the participant's timers ran before the result")
            .confirm_result(generation, PlayerListener::result_delay_origin(ended_ms));
        h.listener.story_commit_ms = Some((generation, END));
        h.listener.persistent = Some(Arc::new(completed));

        let expiry = Action::Complete {
            objective: SUCCESSOR,
        };
        let (mut handed, mut announced, mut deleted) = (None, None, None);
        for now in (END + 50..=END + COOLDOWN_MS + 100).step_by(50) {
            let delivered = tick(&mut h, now, vec![]);
            if let Some(job) = h.listener.story_pending.pop_front() {
                assert_eq!(job.action, expiry, "at {now}");
                assert_eq!(job.participant, h.participant);
                assert!(handed.replace((now, job)).is_none(), "handed over once");
            }
            // The Items worker announces a delivered commit on the first
            // pass that does not hold it.
            if let Some((_, job)) = &handed
                && announced.is_none()
                && !h.listener.story_announcement_held(job)
            {
                announced = Some(now);
            }
            if delivered.deleted().contains(&cooldown) {
                assert!(deleted.replace(now).is_none(), "deleted once");
            }
        }
        let (handed, _) = handed.expect("the Delay's expiry was handed to the worker");
        let (announced, deleted) = (announced.unwrap(), deleted.unwrap());
        assert_eq!(deleted, END + COOLDOWN_MS);
        assert_eq!(
            handed,
            END + 9_900,
            "one worker round trip before the deadline"
        );
        assert_eq!(announced, END + 9_950);
        assert_eq!(announced + 50, deleted, "one tick before the cooldown goes");
        assert!(announced < deleted);
        // From the completion calls (the outro's end tick): inside the
        // official 9,894..=10,000 ms with 50 ms to either bound.
        assert_eq!(announced - END, 9_950);
        assert!((9_894 + 50..=10_000 - 50).contains(&(announced - END)));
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
