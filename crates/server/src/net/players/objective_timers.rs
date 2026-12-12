// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::{
    net::items::story::{Action, Request},
    progression::Branch,
};

/// How long before the frame of an event result's completion calls the
/// delay it activates starts: one host frame. Official E1026 flow 9, 2 of 2
/// opening sprints: the delay ran from the host frame before the one that
/// carried the completion calls and the cooldown's creation (269,691 ms for
/// 269,798 ms; 809,593 ms for 809,698 ms), so the expiry left 9,894 /
/// 9,895 ms after those calls and one frame before the cooldown's deletion.
/// A host frame here is one world tick; with the official 100 ms frame the
/// expiry would leave 9,900 ms after the calls, 6 ms inside the observed
/// minimum.
const RESULT_DELAY_ORIGIN_LAG_MS: u64 = super::traffic::WORLD_TICK_MS;
/// How long before its deadline a result delay's expiry is handed to the
/// account worker: one world tick, the worker's round trip (a job taken on
/// one pass is delivered on the next). The session holds the committed
/// announcement until the deadline's tick (`story_announcement_held`), so
/// the expiry's calls are produced on that tick like any other output of
/// it, not one pass later. Officially the expiry left in the frame the
/// delay ended in (279,692 = 269,691 + 10,001 ms). Independent of
/// `RESULT_DELAY_ORIGIN_LAG_MS`: this moves the transaction, not the
/// deadline.
const RESULT_DELAY_COMMIT_LEAD_MS: u64 = super::traffic::WORLD_TICK_MS;

impl PlayerListener {
    /// The participant's owned, ready car's current maximum power, as a
    /// power-gated objective reads it; none without a readable car.
    pub(super) fn timer_car_power(&self, participant: u16) -> Option<u32> {
        #[cfg(test)]
        if let Some(power) = self.test_car_power {
            return Some(power);
        }
        self.participant_power(participant)
            .ok()
            .flatten()
            .map(|(current, _)| current)
    }
    /// The clock of the delays an event result activates, from the world
    /// tick on which the result's outro ended (the cooldown's creation).
    pub(super) fn result_delay_origin(
        outro_ended_ms: u64,
    ) -> crate::progression::timers::ResultOrigin {
        crate::progression::timers::ResultOrigin {
            origin_ms: outro_ended_ms.saturating_sub(RESULT_DELAY_ORIGIN_LAG_MS),
            commit_lead_ms: RESULT_DELAY_COMMIT_LEAD_MS,
        }
    }
    /// Whether the committed story step of `request` waits for its world
    /// moment before the connection announces it. The commit is durable
    /// either way; the Items worker keeps the delivery and starts no other
    /// job meanwhile. Two bounded cases:
    ///
    /// - a result delay's expiry handed over ahead of its deadline: until
    ///   that deadline's tick (at most `RESULT_DELAY_COMMIT_LEAD_MS`);
    /// - an opening sprint's result submitted at its outro's Stop: until
    ///   the outro ends (`event_result_held`; the client's completion, or
    ///   the completion deadline after the Stop).
    pub(in crate::net) fn story_announcement_held(&self, request: &Request) -> bool {
        let Some(objective) = request.action.completed_objective() else {
            return false;
        };
        self.objective_timers
            .get(&request.participant)
            .is_some_and(|timers| timers.announcement_held(objective, self.world_ms))
            || self.event_result_held(request.participant, objective)
    }
    pub(super) fn advance_objective_timers(
        &mut self,
        world_ms: u64,
    ) -> Result<(), replication::Error> {
        let (Some(progression), Some(loaded)) = (&self.progression, &self.persistent) else {
            return Ok(());
        };
        if progression.objective_delays.is_empty()
            && progression.gated_delays.is_empty()
            && progression.level_gated_delays.is_empty()
            && progression.power_gates.is_empty()
            && progression.rep_lulls.is_empty()
            && progression.dual_results.is_empty()
        {
            return Ok(());
        }
        let definitions = progression.timer_definitions();
        // The participant's REP level, which a level-gated delay's gate reads
        // (`Content::timer_objective_with`): projected from the committed
        // score through the installed thresholds, as `stats::Current` does
        // (READ services/src/stats.rs: "RepLevel is projected from its score
        // ... never copied from a stale stored level"), never the stored
        // `RepValuesTable.RepLevel` cell. No thresholds or no score: unknown.
        let level = self
            .logic
            .as_deref()
            .and_then(|logic| logic.reputation_thresholds())
            .zip(nfs_services::reputation::Scores::load(loaded).ok())
            .map(|(thresholds, scores)| {
                thresholds
                    .evaluate(scores)
                    .get(nfs_services::reputation::Field::Level)
            });
        // The participant's committed total REP, which a REP lull caches
        // when it arms and compares on every tick (installed
        // `repmintimelull`: CompareInt #4 on the REP score); unreadable:
        // only the timeout completes it.
        let rep = (!progression.rep_lulls.is_empty())
            .then(|| nfs_services::reputation::Scores::load(loaded).ok())
            .flatten()
            .map(|scores| scores.total);
        let owners: Vec<_> = self
            .players
            .player_participants()
            .filter(|&p| {
                self.players
                    .owns_participant(HOST_SELECTOR as u8, self.persona, p)
            })
            .filter(|&p| self.entered(p))
            .collect();
        let needs_snapshot = owners.iter().any(|p| {
            self.objective_timers
                .get(p)
                .is_none_or(|state| state.generation() != Some(loaded.generation()))
        });
        let restored = needs_snapshot
            .then(|| progression.catalog.restore(loaded, progression.settings))
            .transpose()
            .map_err(|_| replication::Error::Shape)?;
        // A delay activated by this connection's story commit runs from the
        // commit's own world tick, not from this later tick.
        let committed_ms = self
            .story_commit_ms
            .filter(|&(generation, _)| generation == loaded.generation())
            .map(|(_, ms)| ms);
        let mut timers = self.objective_timers.clone();
        timers.retain(|p, _| owners.contains(p));
        let mut jobs = Vec::new();
        for participant in owners {
            let player_index = self
                .players
                .runtime_index(HOST_SELECTOR as u8, self.persona, participant)
                .ok_or(replication::Error::UnknownObject)?;
            let capacity = MAX_PENDING
                .saturating_sub(self.story_pending.len())
                .saturating_sub(jobs.len());
            // The car's current maximum power, which a power-gated
            // objective's comparison reads (installed build02 #86/#88 on
            // `VehicleStatsProvider`): the participant's owned, ready car's
            // persisted dyno figure; none without a readable car.
            let power = if progression.power_gates.is_empty() {
                None
            } else {
                self.timer_car_power(participant)
            };
            let state = timers.entry(participant).or_default();
            let mut due = state.advance_from(
                &definitions,
                loaded.generation(),
                committed_ms,
                world_ms,
                |id| {
                    progression.timer_objective_with(
                        id,
                        level,
                        power,
                        |id| {
                            restored
                                .as_ref()?
                                .branch(Branch::Main)
                                .objectives()
                                .get(&id)
                                .copied()
                        },
                        // A two-result objective's legs: the Ints the
                        // restoration owns (main, else intro).
                        |id| {
                            let restored = restored.as_ref()?;
                            [Branch::Main, Branch::Intro]
                                .into_iter()
                                .find_map(|b| restored.branch(b).ints().get(&id).copied())
                        },
                    )
                },
                capacity,
            )?;
            // A REP lull completes before its timeout once the REP is
            // strictly above the REP at its activation plus the margin and
            // the minimum has passed (`RepLull::early`).
            for lull in &progression.rep_lulls {
                let room = due.len() < capacity;
                if state.advance_early(
                    lull.objective,
                    lull.timeout,
                    rep,
                    world_ms,
                    room,
                    |a, b, c| lull.early(a, b, c),
                ) {
                    tracing::info!(
                        participant,
                        objective = lull.objective,
                        rep = ?rep,
                        margin = lull.margin,
                        "REP lull completed by REP earned after its minimum"
                    );
                    due.push(lull.objective);
                }
            }
            if due.is_empty() {
                continue;
            }
            // Officially a Delay's expiry sends the next objective's
            // activation calls and its phone invitation in one world frame
            // (E1026 flow 9, 279,692 and 819,593 ms). The invitation is
            // chosen here, when the expiry's transaction is handed over
            // (the deadline, or a result delay's commit lead before it),
            // and rides the completion's own worker job, so one commit
            // announces both. Every path:
            // - invitation follows: the worker commits the completion,
            //   then the invitation (its objective now active), and returns
            //   that snapshot; `story_committed` announces activation,
            //   invitation and completion calls together. The next tick's
            //   `advance_active_invitations` finds the tier held and queues
            //   nothing more.
            // - no invitation (no plan pending, or no hash yet: no car, no
            //   answer or result): a plain `Complete`, exactly as before;
            //   its calls leave at the same time, and a plan without a hash
            //   starts its choice on the activation edge as before.
            // - two sessions: the worker writes each invitation with the
            //   plan's restrictor (`append_exclusive` on its latest
            //   snapshot), so a second session's job writes no second tier
            //   and its announcement names the winner it newly sees.
            // - worker rejection: a malformed invitation writes nothing; a
            //   failed completion is a failed `Complete`; an invitation
            //   whose write fails after the completion leaves the completion
            //   durable and announced alone, and the next generation's
            //   `ConditionalMessage` path sends the invitation as before.
            // A choice that fails to evaluate (unreadable message tables or
            // plans) falls back to the plain completion; the invitation path
            // then reports it on the next tick as before.
            for objective in due {
                if let Some(gate) = progression
                    .power_gates
                    .iter()
                    .find(|g| g.objective == objective)
                {
                    tracing::info!(
                        participant,
                        objective,
                        power = ?power,
                        gate = gate.power,
                        "power-gated objective completed at or above its power"
                    );
                }
                let invitations = self
                    .delay_invitations(participant, world_ms, objective)
                    .unwrap_or_else(|error| {
                        tracing::warn!(
                            participant,
                            ?error,
                            "delay invitation not chosen at expiry; completion sent alone"
                        );
                        vec![]
                    });
                // A fork decided on this objective's `Completed` edge commits
                // its member with the completion (`counter_fork::at_completion`;
                // Build 03 flat 936, officially 1,301 ms after the second
                // leg's result frame, before the completion's 830 offer).
                let feedback = self.completion_feedback(objective).unwrap_or_else(|error| {
                    tracing::warn!(
                        participant,
                        objective,
                        ?error,
                        "completion-edge message not chosen; completion sent alone"
                    );
                    None
                });
                let (action, after) = match (invitations.is_empty(), feedback) {
                    (true, None) => (Action::Complete { objective }, None),
                    (true, Some((hash, manager))) => (
                        Action::CompleteWithFeedback {
                            objective,
                            hash,
                            manager,
                        },
                        None,
                    ),
                    (false, feedback) => (
                        Action::CompleteAndInvite {
                            objective,
                            invitations,
                        },
                        // No installed objective has both; the member then
                        // follows as its own message job.
                        feedback.map(|(hash, manager)| Action::Message { hash, manager }),
                    ),
                };
                for action in std::iter::once(action).chain(after) {
                    jobs.push(Request {
                        participant,
                        player_index: u32::from(player_index),
                        progression: progression.clone(),
                        action,
                    });
                }
            }
        }
        self.objective_timers = timers;
        self.story_pending.extend(jobs);
        Ok(())
    }
}

impl PlayerListener {
    /// The member a counter fork on `objective`'s `Completed` edge sends
    /// with that completion, unless a member is already stored.
    fn completion_feedback(
        &self,
        objective: u64,
    ) -> Result<Option<(u32, crate::messages::Manager)>, replication::Error> {
        let (Some(progression), Some(loaded)) = (&self.progression, &self.persistent) else {
            return Ok(None);
        };
        let Some(content) = &progression.messages else {
            return Ok(None);
        };
        super::active_invitations::counter_fork::at_completion(
            self.active_invitations.counter_forks(),
            content,
            objective,
            |manager, hashes| {
                Ok(
                    nfs_services::messages::rows(loaded.tables(), manager.table())
                        .map_err(|_| replication::Error::Shape)?
                        .iter()
                        .any(|r| hashes.contains(&r.hash)),
                )
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfs_storage::{InventoryRepository, Timestamp};
    use std::{sync::Arc, time::Duration};

    #[tokio::test]
    async fn elapsed_timer_commits_through_the_account_worker_before_world_publication() {
        let (mut listener, participant, _) = super::super::prologue::tests::setup();
        let (repository, account, snapshot) = crate::progression::tests::local();
        let repository = Arc::new(repository);
        let progression = Arc::new(
            crate::progression::Content::from_json(&crate::progression::tests::combined())
                .unwrap()
                .with_objective_delays(vec![nfs_content::progression::delays::Delay {
                    objective: 30,
                    duration: Duration::from_millis(1500),
                }])
                .unwrap(),
        );
        let tables = Arc::new(crate::progression::tests::tables());
        let service = crate::net::items::Service::new(
            repository.clone(),
            Arc::new(nfs_world::items::InventoryCatalog::new([], vec![]).unwrap()),
        )
        .with_persistent(tables.clone());
        let profile = service.bind(account);
        let mut request = Request {
            participant,
            player_index: 0,
            progression: progression.clone(),
            action: Action::Complete { objective: 10 },
        };
        let mut loaded = Arc::new(tables.view(&snapshot).unwrap());
        for objective in [10, 20] {
            request.action = Action::Complete { objective };
            loaded = profile
                .story_for_test(&request, Timestamp(10))
                .await
                .unwrap()
                .loaded;
        }
        listener.progression = Some(progression.clone());
        listener.persistent = Some(loaded.clone());
        assert!(listener.entered(participant));
        let restored = progression
            .catalog
            .restore(&loaded, progression.settings)
            .unwrap();
        let scene = listener.players.objects().scene(909).unwrap();
        for branch in [Branch::Intro, Branch::Main] {
            let creation = progression
                .construction
                .build(
                    branch,
                    restored.branch(branch),
                    participant,
                    scene,
                    |_, _| {
                        Some(crate::progression::entities::SceneEndpoint {
                            ghost: scene,
                            selector: 1,
                        })
                    },
                )
                .unwrap();
            listener
                .players
                .spawn_entities(vec![creation], progression.construction.content())
                .unwrap();
        }
        let before = repository.snapshot(account).unwrap();
        let calls = listener.outbound.rpcs.len();
        listener.advance_objective_timers(100).unwrap();
        listener.advance_objective_timers(1599).unwrap();
        assert!(listener.story_pending.is_empty());
        listener.story_pending = VecDeque::from(vec![request; MAX_PENDING]);
        listener.advance_objective_timers(1600).unwrap();
        assert_eq!(listener.story_pending.len(), MAX_PENDING);
        listener.story_pending.clear();
        listener.advance_objective_timers(1601).unwrap();
        let request = listener.take_story().unwrap();
        assert_eq!(request.action, Action::Complete { objective: 30 });
        assert_eq!(request.participant, participant);
        assert_eq!(repository.snapshot(account).unwrap(), before);
        assert_eq!(listener.outbound.rpcs.len(), calls);
        listener.advance_objective_timers(2000).unwrap();
        assert!(listener.take_story().is_none());
        let committed = profile
            .story_for_test(&request, Timestamp(20))
            .await
            .unwrap();
        assert!(
            progression
                .catalog
                .restore(&committed.loaded, progression.settings)
                .unwrap()
                .branch(Branch::Main)
                .objectives()[&30]
                .completed
        );
        // Durable state is committed, but this connection has not published it.
        assert_eq!(
            listener.persistent.as_ref().unwrap().generation(),
            loaded.generation()
        );
        listener
            .story_committed(&request, committed.clone())
            .unwrap();
        assert!(
            listener.outbound.rpcs.iter().skip(calls).any(
                |call| matches!(call,nfs_world::participants::HostRpc::Query(q) if q.method==2)
            )
        );
        let published = listener.outbound.rpcs.len();
        listener.story_committed(&request, committed).unwrap();
        assert_eq!(listener.outbound.rpcs.len(), published);
        listener.advance_objective_timers(2001).unwrap();
        assert!(listener.take_story().is_none());
        let saved = repository.snapshot(account).unwrap();
        profile
            .story_for_test(&request, Timestamp(21))
            .await
            .unwrap();
        assert_eq!(repository.snapshot(account).unwrap(), saved);
    }

    /// E1026 flow 9: the next invitation leaves 10,001 and 10,000 ms after
    /// the host tick before the completion calls (269,691 -> 279,692 ms,
    /// 809,593 -> 819,593 ms). A delay this connection's own commit
    /// activates runs from the commit's world tick: due exactly 10 s later,
    /// not one tick after the next tick saw the new generation.
    #[tokio::test]
    async fn a_delay_activated_by_a_commit_is_due_ten_seconds_after_the_commits_tick() {
        let (mut listener, participant, _) = super::super::prologue::tests::setup();
        let (repository, account, snapshot) = crate::progression::tests::local();
        let repository = Arc::new(repository);
        let progression = Arc::new(
            crate::progression::Content::from_json(&crate::progression::tests::combined())
                .unwrap()
                .with_objective_delays(vec![nfs_content::progression::delays::Delay {
                    objective: 30,
                    duration: Duration::from_secs(10),
                }])
                .unwrap(),
        );
        let tables = Arc::new(crate::progression::tests::tables());
        let profile = crate::net::items::Service::new(
            repository.clone(),
            Arc::new(nfs_world::items::InventoryCatalog::new([], vec![]).unwrap()),
        )
        .with_persistent(tables.clone())
        .bind(account);
        let mut request = Request {
            participant,
            player_index: 0,
            progression: progression.clone(),
            action: Action::Complete { objective: 10 },
        };
        let loaded = profile
            .story_for_test(&request, Timestamp(10))
            .await
            .unwrap()
            .loaded;
        assert!(loaded.generation() > snapshot.generation);
        listener.progression = Some(progression.clone());
        listener.persistent = Some(loaded.clone());
        let restored = progression
            .catalog
            .restore(&loaded, progression.settings)
            .unwrap();
        let scene = listener.players.objects().scene(909).unwrap();
        for branch in [Branch::Intro, Branch::Main] {
            let creation = progression
                .construction
                .build(
                    branch,
                    restored.branch(branch),
                    participant,
                    scene,
                    |_, _| {
                        Some(crate::progression::entities::SceneEndpoint {
                            ghost: scene,
                            selector: 1,
                        })
                    },
                )
                .unwrap();
            listener
                .players
                .spawn_entities(vec![creation], progression.construction.content())
                .unwrap();
        }
        // The world tick before the commit: objective 30 is not active yet.
        let commit_ms = listener.world_ms;
        listener.advance_objective_timers(commit_ms).unwrap();
        assert!(listener.story_pending.is_empty());
        // Completing 20 activates 30; the commit is announced on that tick.
        request.action = Action::Complete { objective: 20 };
        let committed = profile
            .story_for_test(&request, Timestamp(11))
            .await
            .unwrap();
        listener.story_committed(&request, committed).unwrap();
        let due = |listener: &PlayerListener| {
            listener
                .story_pending
                .iter()
                .any(|r| r.action == Action::Complete { objective: 30 })
        };
        for tick in (commit_ms + 50..commit_ms + 10_000).step_by(50) {
            listener.advance_objective_timers(tick).unwrap();
            listener.world_ms = tick;
            assert!(!due(&listener), "due early at {tick}");
        }
        listener
            .advance_objective_timers(commit_ms + 10_000)
            .unwrap();
        assert!(due(&listener));
        // A connection that did not see the commit's tick (a restored
        // session) runs the full delay from its first tick instead.
        let mut other = crate::progression::timers::State::default();
        let definitions = &progression.objective_delays;
        let active = |_| {
            Some(crate::progression::Objective {
                active: true,
                completed: false,
            })
        };
        let generation = listener.persistent.as_ref().unwrap().generation();
        let start = commit_ms + 50;
        assert!(
            other
                .advance_from(definitions, generation, Some(commit_ms), start, active, 1)
                .unwrap()
                .is_empty()
        );
        assert!(
            other
                .advance_from(
                    definitions,
                    generation,
                    Some(commit_ms),
                    commit_ms + 10_000,
                    active,
                    1
                )
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            other
                .advance_from(definitions, generation, None, start + 10_000, active, 1)
                .unwrap(),
            [30]
        );
    }

    /// E1026 flow 9, 2 of 2 opening sprints: a delay that the participant's
    /// own event result activates ran from one host frame before the frame
    /// of the completion calls (269,691 for 269,798 ms; 809,593 for
    /// 809,698 ms) and its expiry left in the frame it ended in. With the
    /// result's outro ended on tick `end`: the expiry's transaction is
    /// handed to the worker on 'end + 9,900' (one round trip ahead), its
    /// committed announcement is held until 'end + 9,950', and a delay
    /// armed by any other commit keeps the full 10 s and is never held.
    #[tokio::test]
    async fn a_result_delays_expiry_is_committed_a_tick_early_and_announced_on_its_deadline() {
        let (mut listener, participant, _) = super::super::prologue::tests::setup();
        let (repository, account, _) = crate::progression::tests::local();
        let repository = Arc::new(repository);
        let progression = Arc::new(
            crate::progression::Content::from_json(&crate::progression::tests::combined())
                .unwrap()
                .with_objective_delays(vec![nfs_content::progression::delays::Delay {
                    objective: 30,
                    duration: Duration::from_secs(10),
                }])
                .unwrap(),
        );
        let tables = Arc::new(crate::progression::tests::tables());
        let profile = crate::net::items::Service::new(
            repository.clone(),
            Arc::new(nfs_world::items::InventoryCatalog::new([], vec![]).unwrap()),
        )
        .with_persistent(tables.clone())
        .bind(account);
        let mut request = Request {
            participant,
            player_index: 0,
            progression: progression.clone(),
            action: Action::Complete { objective: 10 },
        };
        let loaded = profile
            .story_for_test(&request, Timestamp(10))
            .await
            .unwrap()
            .loaded;
        listener.progression = Some(progression.clone());
        listener.persistent = Some(loaded.clone());
        let restored = progression
            .catalog
            .restore(&loaded, progression.settings)
            .unwrap();
        let scene = listener.players.objects().scene(909).unwrap();
        for branch in [Branch::Intro, Branch::Main] {
            let creation = progression
                .construction
                .build(
                    branch,
                    restored.branch(branch),
                    participant,
                    scene,
                    |_, _| {
                        Some(crate::progression::entities::SceneEndpoint {
                            ghost: scene,
                            selector: 1,
                        })
                    },
                )
                .unwrap();
            listener
                .players
                .spawn_entities(vec![creation], progression.construction.content())
                .unwrap();
        }
        // The tick on which the result's outro ends and its commit is
        // announced; the timers saw the earlier generation on it.
        let end = listener.world_ms;
        listener.advance_objective_timers(end).unwrap();
        request.action = Action::Complete { objective: 20 };
        let committed = profile
            .story_for_test(&request, Timestamp(11))
            .await
            .unwrap();
        let generation = committed.loaded.generation();
        listener.story_committed(&request, committed).unwrap();
        // What `story_committed` does for an accepted event result.
        listener
            .objective_timers
            .get_mut(&participant)
            .unwrap()
            .confirm_result(generation, PlayerListener::result_delay_origin(end));
        let expiry = Request {
            participant,
            player_index: 0,
            progression: progression.clone(),
            action: Action::Complete { objective: 30 },
        };
        let handed = |listener: &PlayerListener| {
            listener
                .story_pending
                .iter()
                .any(|r| r.action == expiry.action)
        };
        for tick in (end + 50..end + 9_900).step_by(50) {
            listener.advance_objective_timers(tick).unwrap();
            listener.world_ms = tick;
            assert!(!handed(&listener), "handed over early at {tick}");
            assert!(!listener.story_announcement_held(&expiry));
        }
        listener.advance_objective_timers(end + 9_900).unwrap();
        listener.world_ms = end + 9_900;
        assert!(handed(&listener));
        assert!(
            listener.story_announcement_held(&expiry),
            "committed, not announced"
        );
        // Only this participant's expiry of this objective waits.
        let mut other = expiry.clone();
        other.action = Action::Complete { objective: 20 };
        assert!(!listener.story_announcement_held(&other));
        other = expiry.clone();
        other.participant += 1;
        assert!(!listener.story_announcement_held(&other));
        other = expiry.clone();
        other.action = Action::Message {
            hash: 1,
            manager: crate::messages::Manager::Normal,
        };
        assert!(!listener.story_announcement_held(&other));
        // The deadline's tick, one tick before a cooldown created on `end`
        // is deleted ('end + 10,000'): announced, and not handed over again.
        listener.advance_objective_timers(end + 9_950).unwrap();
        listener.world_ms = end + 9_950;
        assert!(!listener.story_announcement_held(&expiry));
        assert_eq!(
            listener
                .story_pending
                .iter()
                .filter(|r| r.action == expiry.action)
                .count(),
            1
        );
    }
}
