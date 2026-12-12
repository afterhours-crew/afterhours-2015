// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::{
    messages::Manager,
    net::items::story::{Action, Request},
    progression::Branch,
};
pub(in crate::net::players) mod counter_fork;
mod guarded;
mod out_driving;
mod reminders;
mod result;
pub(in crate::net::players) mod result_fork;
mod result_latch;
mod won_feedback;

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    /// Out-driving senders whose objective is active in the committed
    /// generation and whose message is not stored.
    out_driving_eligible: BTreeSet<(Manager, u32)>,
    /// Their running spans of this session (`out_driving`).
    out_driving: BTreeMap<(Manager, u32), out_driving::Timer>,
    generation: Option<u64>,
    wanted: BTreeSet<(Manager, u32)>,
    queued: BTreeSet<(Manager, u32)>,
    power: BTreeMap<(Manager, u64), Choice>,
    result: BTreeMap<(Manager, u64), result::Choice>,
    results: BTreeMap<u64, (u64, bool)>,
    /// Threshold forks decided on their objective's activation edge: the
    /// chosen hash and whether its send is queued.
    thresholds: BTreeMap<(Manager, u64), (u32, bool)>,
    /// Count gates whose comparison completes their objective (queued once).
    completing: BTreeSet<u64>,
    /// Running reminder delays of this session (`reminders`).
    reminders: BTreeMap<(Manager, u32), reminders::Timer>,
    /// Reminders whose gate could not be evaluated (warned once).
    reminder_warned: BTreeSet<(Manager, u32)>,
    /// The chapter whose garage composite mission is `Enabled` in the
    /// committed generation, by its synced field (`garage_composite::enabled`).
    composite_enabled: Option<usize>,
    /// Restrictor groups (`chapters.restricted`) whose objective is active
    /// with none of its members held.
    restricted: BTreeMap<(Manager, u64), Restricting>,
    /// Counter forks and the counters they read (`counter_fork`).
    counter_forks: counter_fork::State,
    /// The delays the won feedback restrictors run (`won_feedback`).
    won_feedback: won_feedback::Timers,
    /// The won-or-lost-and-REP forks' branches and delays (`result_fork`).
    result_forks: result_fork::State,
    /// Context-guarded senders eligible in the committed generation (`guarded`).
    guarded: BTreeSet<(Manager, u32)>,
}

/// One restrictor group's selection (crew01 #52, `MessageRestrictor`: at
/// most one member is ever stored).
#[derive(Clone, Copy, Debug, Default)]
struct Restricting {
    /// When this session's committed state first showed the objective
    /// active with no member held (world ms): its in-session activation, or
    /// the session load for an objective restored active.
    since_ms: u64,
    /// The first member, in selection order, whose gate is open in the
    /// committed generation.
    gate: Option<u32>,
    /// The member chosen, and whether its send is queued.
    hash: Option<u32>,
    queued: bool,
}
impl Restricting {
    /// The first member, in selection order, that fires at `world_ms`: an
    /// open gate member, or a delayed member once its span after
    /// [`Self::since_ms`] has passed. `delayedobjectiveisactive` starts its
    /// Delay from a CompareBool on `IsActive` with TriggerOnPropertyChange
    /// and without TriggerOnStart; an objective restored active counts as
    /// that change at session load. Grounding (inferred, not traced in the
    /// client): `reminderswitchgated` feeds its gate into a CompareBool with
    /// the same flags and Delay.In, and official E1026 flow 9 sends
    /// `speed_01_obj01_pho_reminder_highrep_01` (flat 806) at 1,557.994 s,
    /// 1,522.6 s after world start (in its 1,200-1,800 s draw) although no
    /// input of its gate (speed01 Obj01 active and its invitation read)
    /// changed in that session: `speed_01_obj01_pho_invite_lowrep_01` (flat
    /// 153) is restored read at 36.888 s, and every messageRead of the
    /// session (s106 m3, 287.617-1,810.346 s) names a message added in the
    /// session. The 5 s member itself is never seen officially. Counting
    /// from load also means a session that ends
    /// between the objective's activation and the send still sends on the
    /// next load, so the chapter cannot strand.
    fn select(&mut self, plan: &nfs_content::messages::chapters::Restricted, world_ms: u64) {
        use nfs_content::messages::chapters::Trigger;
        if self.hash.is_some() {
            return;
        }
        let since = self.since_ms;
        self.hash = plan.members.iter().find_map(|m| match &m.trigger {
            Trigger::Gate(_) => (self.gate == Some(m.hash)).then_some(m.hash),
            Trigger::DelayedActive(after) => (world_ms
                >= since.saturating_add(u64::try_from(after.as_millis()).unwrap_or(u64::MAX)))
            .then_some(m.hash),
        });
    }
}

/// A server-owned participant integer read from committed account state.
fn chapter_property(
    loaded: &crate::persistent::Loaded,
    property: nfs_content::messages::chapters::Property,
) -> Result<i32, replication::Error> {
    use nfs_content::messages::chapters::Property;
    let (table, column) = match property {
        Property::TotalRep => ("RepValuesTable", "RepScore"),
        Property::SpeedlistsCompleted => ("SpeedListStatsTable", "Finished"),
    };
    loaded
        .stores()
        .get(&(
            crate::persistent::key(table),
            crate::persistent::key(column),
        ))
        .copied()
        .ok_or(replication::Error::Shape)
}

/// Whether `participant` is held by a game mode carrying all of the
/// reminder's objective categories (the prefab's `ParticipantContextReporter`;
/// native `0x4782cb0` gives its linked referer's categories precedence). A
/// reminder without categories has no context and is never reset.
fn reminder_context(
    events: &super::events::State,
    catalog: Option<&crate::event_logic::catalog::Catalog>,
    participant: u16,
    reminder: &nfs_content::messages::reminders::Reminder,
) -> Option<bool> {
    if reminder.categories.is_empty() {
        return None;
    }
    events.matches_held_mode(participant, catalog, &reminder.categories, true)
}

#[derive(Clone, Debug)]
struct Choice {
    started_ms: u64,
    hash: Option<u32>,
    queued: bool,
}
impl Choice {
    fn select(
        &mut self,
        plan: &nfs_content::messages::power::Invitation,
        world_ms: u64,
        power: Option<(u32, u32)>,
    ) -> Result<(), replication::Error> {
        if world_ms < self.started_ms {
            return Err(replication::Error::Shape);
        }
        if self.hash.is_none() {
            self.hash = match power {
                Some((current, stock)) => Some(
                    plan.choose(current, stock)
                        .map_err(|_| replication::Error::Shape)?,
                ),
                None if u128::from(world_ms - self.started_ms)
                    >= plan.default_after().as_nanos().div_ceil(1_000_000) =>
                {
                    Some(plan.hashes()[0])
                }
                None => None,
            };
        }
        Ok(())
    }
}

impl PlayerListener {
    /// Whether `participant` is "out driving" (the prefab's Alive State): a
    /// presented free-roam participant, including one held by an event, and
    /// not one in a loading screen, the garage, a crash or a relocation
    /// (E1288 story-save 3.5: official `alivestateplb` lifetimes).
    pub(super) fn out_driving(&self, participant: u16) -> bool {
        self.free_roam_presented.contains(&participant)
            && self.participants.in_free_roam().contains(&participant)
    }
    /// Evaluate committed objective state only when its generation changes.
    /// Queue pressure defers a send; only the worker's commit announces it.
    pub(super) fn advance_active_invitations(
        &mut self,
        world_ms: u64,
    ) -> Result<(), replication::Error> {
        if world_ms < self.world_ms {
            return Err(replication::Error::Shape);
        }
        let (Some(progression), Some(loaded)) = (&self.progression, &self.persistent) else {
            return Ok(());
        };
        let Some(content) = &progression.messages else {
            return Ok(());
        };
        let chapters = &content.chapters;
        if content.active.is_empty()
            && content.power.is_empty()
            && content.result.is_empty()
            && chapters.gated.is_empty()
            && chapters.thresholds.is_empty()
            && chapters.counts.is_empty()
            && chapters.restricted.is_empty()
            && content.reminders.is_empty()
            && content.out_driving.is_empty()
            && chapters.counters.is_empty()
            && content.result_forks.is_empty()
        {
            return Ok(());
        }
        if content.active.len() > 64 || content.power.len() > 16 || content.result.len() > 16 {
            return Err(replication::Error::Bound);
        }
        let Some(participant) = self
            .players
            .player_participants()
            .filter(|&p| {
                self.players
                    .owns_participant(HOST_SELECTOR as u8, self.persona, p)
            })
            .find(|&p| self.entered(p))
        else {
            // No owned participant (removed or disconnected): its
            // out-driving spans end with it.
            self.active_invitations.out_driving.clear();
            return Ok(());
        };
        let player_index = self
            .players
            .runtime_index(HOST_SELECTOR as u8, self.persona, participant)
            .ok_or(replication::Error::UnknownObject)?;
        let mut next = self.active_invitations.clone();
        if next.generation.is_some_and(|g| g > loaded.generation()) {
            return Err(replication::Error::Shape);
        }
        if next.generation != Some(loaded.generation()) {
            let restored = progression
                .catalog
                .restore(loaded, progression.settings)
                .map_err(|_| replication::Error::Shape)?;
            let normal = nfs_services::messages::rows(loaded.tables(), Manager::Normal.table())
                .map_err(|_| replication::Error::Shape)?;
            let underground =
                nfs_services::messages::rows(loaded.tables(), Manager::Underground.table())
                    .map_err(|_| replication::Error::Shape)?;
            let held: BTreeSet<_> = normal
                .iter()
                .map(|r| (Manager::Normal, r.hash))
                .chain(underground.iter().map(|r| (Manager::Underground, r.hash)))
                .collect();
            let mut wanted = BTreeSet::new();
            for invitation in &content.active {
                let manager = content
                    .manager(invitation.manager)
                    .ok_or(replication::Error::Shape)?;
                let objective = restored
                    .branch(Branch::Main)
                    .objectives()
                    .get(&invitation.objective)
                    .ok_or(replication::Error::UnknownObject)?;
                if objective.active && !held.contains(&(manager, invitation.hash)) {
                    wanted.insert((manager, invitation.hash));
                }
            }
            let main = restored.branch(Branch::Main).objectives();
            let state = |id: u64| main.get(&id).map(|o| (o.active, o.completed));
            next.guarded = guarded::eligible(progression, content, state, &held)?;
            for sender in &chapters.gated {
                let manager = content
                    .manager(sender.manager)
                    .ok_or(replication::Error::Shape)?;
                let open = sender
                    .gate
                    .eval(&state)
                    .ok_or(replication::Error::UnknownObject)?;
                if open && !held.contains(&(manager, sender.hash)) {
                    wanted.insert((manager, sender.hash));
                }
            }
            for plan in &chapters.thresholds {
                let manager = content
                    .manager(plan.manager)
                    .ok_or(replication::Error::Shape)?;
                let (active, _) = state(plan.objective).ok_or(replication::Error::UnknownObject)?;
                let held_count = plan
                    .hashes()
                    .iter()
                    .filter(|h| held.contains(&(manager, **h)))
                    .count();
                if held_count > 1 {
                    return Err(replication::Error::Shape);
                }
                let key = (manager, plan.objective);
                if active && held_count == 0 {
                    // Decided once, on the first committed generation that
                    // shows the objective active (the authored activation edge).
                    if let std::collections::btree_map::Entry::Vacant(entry) =
                        next.thresholds.entry(key)
                    {
                        let value = chapter_property(loaded, plan.input)?;
                        let hash = plan.choose(value);
                        tracing::info!(
                            objective = plan.objective,
                            value,
                            threshold = plan.threshold,
                            hash,
                            "chapter threshold message chosen"
                        );
                        entry.insert((hash, false));
                    }
                } else {
                    next.thresholds.remove(&key);
                }
            }
            for gate in &chapters.counts {
                let manager = content
                    .manager(gate.manager)
                    .ok_or(replication::Error::Shape)?;
                let (active, completed) =
                    state(gate.objective).ok_or(replication::Error::UnknownObject)?;
                if !active || completed {
                    next.completing.remove(&gate.objective);
                    continue;
                }
                if held.contains(&(manager, gate.hash)) {
                    continue;
                }
                match gate.outcome(chapter_property(loaded, gate.input)?) {
                    nfs_content::messages::chapters::CountOutcome::Send => {
                        wanted.insert((manager, gate.hash));
                    }
                    nfs_content::messages::chapters::CountOutcome::Complete => {
                        next.completing.insert(gate.objective);
                    }
                    nfs_content::messages::chapters::CountOutcome::Nothing => {}
                }
            }
            for plan in &chapters.restricted {
                use nfs_content::messages::chapters::Trigger;
                let manager = content
                    .manager(plan.manager)
                    .ok_or(replication::Error::Shape)?;
                let (active, completed) =
                    state(plan.objective).ok_or(replication::Error::UnknownObject)?;
                let held_count = plan
                    .hashes()
                    .filter(|h| held.contains(&(manager, *h)))
                    .count();
                if held_count > 1 {
                    return Err(replication::Error::Shape);
                }
                let key = (manager, plan.objective);
                if active && !completed && held_count == 0 {
                    let gate = plan
                        .members
                        .iter()
                        .map(|m| match &m.trigger {
                            Trigger::Gate(g) => g
                                .eval(&state)
                                .map(|open| open.then_some(m.hash))
                                .ok_or(replication::Error::UnknownObject),
                            Trigger::DelayedActive(_) => Ok(None),
                        })
                        .collect::<Result<Vec<_>, _>>()?
                        .into_iter()
                        .flatten()
                        .next();
                    let entry = next.restricted.entry(key).or_insert(Restricting {
                        since_ms: world_ms,
                        ..Restricting::default()
                    });
                    entry.gate = gate;
                } else {
                    next.restricted.remove(&key);
                }
            }
            next.wanted = wanted;
            next.queued.retain(|key| !held.contains(key));
            next.generation = Some(loaded.generation());
            let objectives = restored.branch(Branch::Main).objectives();
            let read = |manager: Manager, hash: u32| match manager {
                Manager::Normal => normal.iter().any(|r| r.hash == hash && r.read),
                Manager::Underground => underground.iter().any(|r| r.hash == hash && r.read),
            };
            let ai_random = &self.ai_random;
            let event_state = &self.event_state;
            let events = self.events.as_deref();
            reminders::reconcile(
                &mut next.reminders,
                &mut next.reminder_warned,
                content,
                &held,
                |fact| {
                    use nfs_content::progression::conditions::Fact;
                    match fact {
                        Fact::Active(id) => objectives.get(&id).map(|o| o.active && !o.completed),
                        Fact::Completed(id) => objectives.get(&id).map(|o| o.completed),
                        Fact::MessageRead { hash, manager } => {
                            content.manager(manager).map(|m| read(m, hash))
                        }
                        Fact::PositiveInt(_) => None,
                    }
                },
                world_ms,
                // The session's injected randomness at this world tick. The
                // native TrueRandom=false draw seeds with mode 2, `D + (E << 16)
                // + entity` (`0x14375f7c0` -> `0x1433f536c`, E1288 story-save
                // 3.4); D and E are runtime-initialised settings whose values
                // are not known, so only the authored range is reproduced.
                |reminder| {
                    let seed = ai_random.word(
                        world_ms,
                        crate::seeds::AiStream::Reminder,
                        u64::from(reminder.hash),
                    );
                    nfs_world::scoring::random_float::draw(seed, reminder.min, reminder.max).ok()
                },
                |reminder| reminder_context(event_state, events, participant, reminder),
            )?;
            next.composite_enabled = super::garage_composite::enabled(progression, loaded);
            next.out_driving_eligible.clear();
            for sender in &content.out_driving {
                let manager = content
                    .manager(sender.manager)
                    .ok_or(replication::Error::Shape)?;
                let objective = objectives
                    .get(&sender.objective)
                    .ok_or(replication::Error::UnknownObject)?;
                if objective.active
                    && !objective.completed
                    && !held.contains(&(manager, sender.hash))
                {
                    next.out_driving_eligible.insert((manager, sender.hash));
                }
            }
            for plan in &content.power {
                let manager = content
                    .manager(plan.manager())
                    .ok_or(replication::Error::Shape)?;
                let state = restored
                    .branch(Branch::Main)
                    .objectives()
                    .get(&plan.objective())
                    .ok_or(replication::Error::UnknownObject)?;
                let held_count = plan
                    .hashes()
                    .iter()
                    .filter(|h| held.contains(&(manager, **h)))
                    .count();
                if held_count > 1 {
                    return Err(replication::Error::Shape);
                }
                let key = (manager, plan.objective());
                if state.active && held_count == 0 {
                    next.power.entry(key).or_insert(Choice {
                        started_ms: world_ms,
                        hash: None,
                        queued: false,
                    });
                } else {
                    next.power.remove(&key);
                }
            }
            for plan in &content.result {
                let manager = content
                    .manager(plan.manager())
                    .ok_or(replication::Error::Shape)?;
                let state = restored
                    .branch(Branch::Main)
                    .objectives()
                    .get(&plan.objective())
                    .ok_or(replication::Error::UnknownObject)?;
                let held_count = plan
                    .hashes()
                    .iter()
                    .filter(|h| held.contains(&(manager, **h)))
                    .count();
                if held_count > 1 {
                    return Err(replication::Error::Shape);
                }
                let key = (manager, plan.objective());
                if state.active && held_count == 0 {
                    next.result
                        .entry(key)
                        .or_insert_with(|| result::Choice::new(world_ms));
                } else {
                    next.result.remove(&key);
                }
            }
        }
        // Every evaluation also follows the participant's held event: an
        // armed reminder is reset once its objective's game mode holds it.
        reminders::reset_by_context(&mut next.reminders, content, |reminder| {
            reminder_context(
                &self.event_state,
                self.events.as_deref(),
                participant,
                reminder,
            )
        });
        let capacity = MAX_PENDING.saturating_sub(self.story_pending.len());
        let selected: Vec<_> = next
            .wanted
            .difference(&next.queued)
            .take(capacity)
            .copied()
            .collect();
        let mut jobs = selected
            .iter()
            .map(|&(manager, hash)| Request {
                participant,
                player_index: u32::from(player_index),
                progression: progression.clone(),
                action: Action::Message { hash, manager },
            })
            .collect::<Vec<_>>();
        next.queued.extend(selected);
        for (manager, hash) in guarded::advance(
            self,
            progression,
            content,
            &next.guarded,
            &mut next.queued,
            participant,
            capacity.saturating_sub(jobs.len()),
        )? {
            jobs.push(Request {
                participant,
                player_index: u32::from(player_index),
                progression: progression.clone(),
                action: Action::Message { hash, manager },
            });
        }
        for (manager, hash) in reminders::due(
            &mut next.reminders,
            world_ms,
            capacity.saturating_sub(jobs.len()),
        ) {
            jobs.push(Request {
                participant,
                player_index: u32::from(player_index),
                progression: progression.clone(),
                action: Action::Message { hash, manager },
            });
        }
        let driving = self.out_driving(participant);
        for (manager, hash) in out_driving::advance(
            &mut next.out_driving,
            content,
            &content.out_driving,
            &next.out_driving_eligible,
            participant,
            driving,
            world_ms,
            capacity.saturating_sub(jobs.len()),
        )? {
            tracing::info!(
                participant,
                hash,
                "out-driving invitation span elapsed; message queued"
            );
            jobs.push(Request {
                participant,
                player_index: u32::from(player_index),
                progression: progression.clone(),
                action: Action::Message { hash, manager },
            });
        }
        for (&(manager, objective), (hash, queued)) in &mut next.thresholds {
            if !*queued && jobs.len() < capacity {
                jobs.push(Request {
                    participant,
                    player_index: u32::from(player_index),
                    progression: progression.clone(),
                    action: Action::ConditionalMessage {
                        objective,
                        hash: *hash,
                        manager,
                    },
                });
                *queued = true;
            }
        }
        for plan in &chapters.restricted {
            let manager = content
                .manager(plan.manager)
                .ok_or(replication::Error::Shape)?;
            let Some(choice) = next.restricted.get_mut(&(manager, plan.objective)) else {
                continue;
            };
            let before = choice.hash;
            choice.select(plan, world_ms);
            if before.is_none()
                && let Some(hash) = choice.hash
            {
                tracing::info!(
                    objective = plan.objective,
                    hash,
                    gate = choice.gate.is_some(),
                    "chapter restrictor message chosen"
                );
            }
            if let Some(hash) = choice.hash
                && !choice.queued
                && jobs.len() < capacity
            {
                jobs.push(Request {
                    participant,
                    player_index: u32::from(player_index),
                    progression: progression.clone(),
                    action: Action::ConditionalMessage {
                        objective: plan.objective,
                        hash,
                        manager,
                    },
                });
                choice.queued = true;
            }
        }
        let completing: Vec<u64> = next.completing.iter().copied().collect();
        for objective in completing {
            if jobs.len() >= capacity {
                break;
            }
            jobs.push(Request {
                participant,
                player_index: u32::from(player_index),
                progression: progression.clone(),
                action: Action::Complete { objective },
            });
            // Queued once; the completed objective leaves the set on the
            // next generation, a failed commit re-queues on reconnect.
            next.completing.remove(&objective);
        }
        jobs.extend(won_feedback::advance(
            &mut next.won_feedback,
            progression,
            loaded,
            content,
            participant,
            u32::from(player_index),
            world_ms,
            capacity.saturating_sub(jobs.len()),
        )?);
        // The won-or-lost-and-REP forks (speed01 fork #9): the delay after a
        // recorded branch, its completion carrying the selected member.
        jobs.extend(result_fork::advance(
            &mut next.result_forks,
            progression,
            loaded,
            content,
            participant,
            u32::from(player_index),
            self.story_commit_ms
                .filter(|&(generation, _)| generation == loaded.generation())
                .map_or(world_ms, |(_, ms)| ms),
            world_ms,
            capacity.saturating_sub(jobs.len()),
        )?);
        // Resolve the participant's current owned vehicle, not an arbitrary
        // account car. No vehicle yet is an authored delayed-default case;
        // a present vehicle with invalid/missing statistics remains an error.
        let power = if next.power.values().any(|p| p.hash.is_none()) {
            self.participant_power(participant)?
        } else {
            None
        };
        for plan in &content.power {
            let manager = content
                .manager(plan.manager())
                .ok_or(replication::Error::Shape)?;
            let Some(choice) = next.power.get_mut(&(manager, plan.objective())) else {
                continue;
            };
            choice.select(plan, world_ms, power)?;
            if let Some(hash) = choice.hash
                && !choice.queued
                && jobs.len() < MAX_PENDING.saturating_sub(self.story_pending.len())
            {
                jobs.push(Request {
                    participant,
                    player_index: u32::from(player_index),
                    progression: progression.clone(),
                    action: Action::ConditionalMessage {
                        objective: plan.objective(),
                        hash,
                        manager,
                    },
                });
                choice.queued = true;
            }
        }
        for plan in &content.result {
            let manager = content
                .manager(plan.manager())
                .ok_or(replication::Error::Shape)?;
            let won = next.result_won(plan.result_objective());
            let Some(choice) = next.result.get_mut(&(manager, plan.objective())) else {
                continue;
            };
            // The authenticated, entered participant above supplies the checker
            // context. Empty or not-yet-synchronized caches answer false now.
            choice.select(
                plan,
                world_ms,
                Some(self.recommendations.contains(plan.recommendation_key())),
                won,
            )?;
            if let Some(hash) = choice.hash
                && !choice.queued
                && jobs.len() < capacity
            {
                jobs.push(Request {
                    participant,
                    player_index: u32::from(player_index),
                    progression: progression.clone(),
                    action: Action::ConditionalMessage {
                        objective: plan.objective(),
                        hash,
                        manager,
                    },
                });
                choice.queued = true;
            }
        }
        // The counter forks (crew01 Obj02 fork #9): decided on their
        // objective's activation edge from this session's counter.
        jobs.extend(counter_fork::advance(
            &mut next.counter_forks,
            progression,
            content,
            loaded,
            participant,
            u32::from(player_index),
            capacity.saturating_sub(jobs.len()),
        )?);
        // The garage composite gate, read at the participant's next
        // BeginGarageState Enter.
        self.participants
            .set_composite_chapter(participant, next.composite_enabled);
        self.active_invitations = next;
        for job in &jobs {
            job.trace_phone(crate::net::items::story::PhoneStage::Eligible, None, None);
        }
        self.story_pending.extend(jobs);
        Ok(())
    }
    /// The participant's current owned, ready vehicle's power and stock
    /// power; `None` without a vehicle (an authored delayed-default case).
    pub(super) fn participant_power(
        &self,
        participant: u16,
    ) -> Result<Option<(u32, u32)>, replication::Error> {
        self.world_cars
            .iter()
            .find(|(_, (owner, ready))| *owner == participant && *ready)
            .map(|(&car, _)| {
                let scoring = self
                    .scoring
                    .as_ref()
                    .ok_or(replication::Error::Unsupported)?;
                let stats = self
                    .vehicle_stats(scoring, &self.players, car)
                    .ok_or(replication::Error::Shape)?;
                Ok::<_, replication::Error>((stats.max_hp, stats.stock_max_hp))
            })
            .transpose()
    }
    /// The conditional invitations a Delay objective's completion carries
    /// (`advance_objective_timers`). For every power and result plan whose
    /// objective is neither active nor completed in the committed generation
    /// and none of whose tiers is held: the hash its activation-edge choice
    /// makes from the same session inputs (the participant's car power, the
    /// recommendation cache, the recorded result) with the same rules
    /// (`Choice::select`, `result::Choice::select`, no time elapsed). A plan
    /// without a hash yet (no car, no answer or result) is not carried: its
    /// choice starts on the activation edge as before; so does a power plan
    /// while the car's figures cannot be read. A restrictor group the
    /// completion activates carries its first open gate member (below).
    /// Choosing for a plan
    /// the completion does not activate is harmless: the worker writes only
    /// an invitation whose objective is active after the completion.
    pub(super) fn delay_invitations(
        &self,
        participant: u16,
        world_ms: u64,
        predecessor: u64,
    ) -> Result<Vec<crate::net::items::story::Invitation>, replication::Error> {
        let (Some(progression), Some(loaded)) = (&self.progression, &self.persistent) else {
            return Ok(vec![]);
        };
        let Some(content) = &progression.messages else {
            return Ok(vec![]);
        };
        if content.active.is_empty()
            && content.power.is_empty()
            && content.result.is_empty()
            && content.chapters.restricted.is_empty()
            && content.chapters.counters.is_empty()
            && progression.guarded_invitations.is_empty()
        {
            return Ok(vec![]);
        }
        if content.active.len() > 64 || content.power.len() > 16 || content.result.len() > 16 {
            return Err(replication::Error::Bound);
        }
        let restored = progression
            .catalog
            .restore(loaded, progression.settings)
            .map_err(|_| replication::Error::Shape)?;
        let main = restored.branch(Branch::Main).objectives();
        let mut tables = BTreeMap::new();
        let mut pending = |objective: u64, manager: Manager, hashes: &[u32]| {
            let state = main
                .get(&objective)
                .ok_or(replication::Error::UnknownObject)?;
            if state.active || state.completed {
                return Ok(false);
            }
            let held = match tables.entry(manager) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => entry.insert(
                    nfs_services::messages::rows(loaded.tables(), manager.table())
                        .map_err(|_| replication::Error::Shape)?
                        .into_iter()
                        .map(|r| r.hash)
                        .collect::<BTreeSet<_>>(),
                ),
            };
            Ok::<_, replication::Error>(!hashes.iter().any(|h| held.contains(h)))
        };
        let mut chosen = Vec::new();
        for plan in &content.active {
            if !progression
                .catalog
                .directly_activated_by(plan.objective, predecessor)
            {
                continue;
            }
            let manager = content
                .manager(plan.manager)
                .ok_or(replication::Error::Shape)?;
            if pending(plan.objective, manager, &[plan.hash])? {
                chosen.push(crate::net::items::story::Invitation {
                    objective: plan.objective,
                    hash: plan.hash,
                    manager,
                });
            }
        }
        chosen.extend(guarded::for_expiry(
            self,
            progression,
            content,
            participant,
            predecessor,
            &mut pending,
        )?);
        let mut power = None;
        for plan in &content.power {
            let manager = content
                .manager(plan.manager())
                .ok_or(replication::Error::Shape)?;
            if !pending(plan.objective(), manager, &plan.hashes())? {
                continue;
            }
            // A car whose figures cannot be read carries no power choice;
            // the plan's own path reports that on its activation edge, and
            // the result plans below are still chosen here.
            let current = *power.get_or_insert_with(|| {
                self.participant_power(participant)
                    .inspect_err(|error| {
                        tracing::warn!(
                            participant,
                            ?error,
                            "delay power invitation not chosen at expiry"
                        );
                    })
                    .ok()
            });
            let Some(current) = current else {
                continue;
            };
            let mut choice = Choice {
                started_ms: world_ms,
                hash: None,
                queued: false,
            };
            choice.select(plan, world_ms, current)?;
            if let Some(hash) = choice.hash {
                chosen.push(crate::net::items::story::Invitation {
                    objective: plan.objective(),
                    hash,
                    manager,
                });
            }
        }
        for plan in &content.result {
            let manager = content
                .manager(plan.manager())
                .ok_or(replication::Error::Shape)?;
            if !pending(plan.objective(), manager, &plan.hashes())? {
                continue;
            }
            let mut choice = result::Choice::new(world_ms);
            choice.select(
                plan,
                world_ms,
                Some(self.recommendations.contains(plan.recommendation_key())),
                self.active_invitations.result_won(plan.result_objective()),
            )?;
            if let Some(hash) = choice.hash {
                chosen.push(crate::net::items::story::Invitation {
                    objective: plan.objective(),
                    hash,
                    manager,
                });
            }
        }
        // A restrictor group whose objective this completion activates: its
        // first gate member that is open once the completion is applied
        // (the predecessor completed, the objective active) rides the
        // expiry, as `Restricting::select` would choose it on the next
        // generation. Official Manu r48531 (963.094 s): crew01 Obj01 Drift
        // trial Active (s140 m0), `crew_01_obj01_pho_invite_highrep_01`
        // (flat 223, s106 m2) and Obj01 Delay Completed (s143 m2) in one
        // host frame. A delayed member never fires at the expiry; it counts
        // from the activation on the next generation.
        for plan in &content.chapters.restricted {
            use nfs_content::messages::chapters::Trigger;
            if !progression
                .catalog
                .directly_activated_by(plan.objective, predecessor)
            {
                continue;
            }
            let manager = content
                .manager(plan.manager)
                .ok_or(replication::Error::Shape)?;
            let hashes: Vec<u32> = plan.hashes().collect();
            if !pending(plan.objective, manager, &hashes)? {
                continue;
            }
            let after = |id: u64| {
                if id == plan.objective {
                    Some((true, false))
                } else if id == predecessor {
                    Some((false, true))
                } else {
                    main.get(&id).map(|o| (o.active, o.completed))
                }
            };
            for member in &plan.members {
                let Trigger::Gate(gate) = &member.trigger else {
                    continue;
                };
                if gate.eval(&after).ok_or(replication::Error::UnknownObject)? {
                    chosen.push(crate::net::items::story::Invitation {
                        objective: plan.objective,
                        hash: member.hash,
                        manager,
                    });
                    break;
                }
            }
        }
        chosen.extend(counter_fork::at_expiry(
            &self.active_invitations.counter_forks,
            content,
            &progression.catalog,
            predecessor,
            &mut pending,
        )?);
        Ok(chosen)
    }
}

#[cfg(test)]
mod chapter_tests;
#[cfg(test)]
mod delay_tests;
#[cfg(test)]
mod tests;
