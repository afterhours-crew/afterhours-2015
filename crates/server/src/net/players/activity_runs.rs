// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Free-roam activities for this connection (`crate::activities`). The
//! launch and gate volumes' crossings arrive through `activities` (the
//! reports on published memberships); a speed run's checkpoint crossings
//! through `activity_checkpoint` once its route is enabled; the motion is
//! the participant's ready car. A reported result becomes durable through
//! the account worker (`story::Action::Activity`), and only the committed
//! tables drive the "collected" notifications and the family counters.
//! While a participant runs an activity, the participant-in-game-mode
//! notifications whose categories the activity's details satisfy are set
//! (the Activities gate among them), and cleared at its final state.
//!
//! Each run is replicated by `activity_modes` from the host model's events:
//! its game mode, state logics and calls, the instance's set-controlled
//! logics, their synchronized values and the networked events.
use super::*;
use crate::net::items::story::{Action, Request};
use nfs_content::events::{activities::Family, discovery::Endpoint as Site};

/// Bound on queued checkpoint crossings and on completions awaiting the
/// worker queue.
const MAX_QUEUED: usize = 64;

/// One participant's tick inputs: the activity volumes it is inside, its
/// car's motion, whether it is blocked, its speed-wall vehicle token and its
/// car for the drift core.
type Inputs = (
    BTreeSet<Site>,
    Option<crate::activities::Sample>,
    bool,
    Option<String>,
    Option<nfs_world::scoring::interpreter::Vehicle>,
);

/// Test replacements for the inputs the fixtures cannot produce (a ready
/// car's physics reports, free-roam stages, published memberships).
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Overrides {
    pub samples: BTreeMap<u16, crate::activities::Sample>,
    pub drift: BTreeMap<u16, crate::activities::Drift>,
    pub free_roam: BTreeSet<u16>,
    pub members: BTreeSet<(u16, Site)>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    runs: crate::activities::Runs,
    drift: crate::activities::DriftScorer,
    /// Drift values of the sessions registered in the world's scoring walk
    /// (`scoring::Hosted`), by participant.
    hosted_drift: BTreeMap<u16, crate::activities::Drift>,
    /// The runs' replicated objects (`activity_modes`).
    replication: super::activity_modes::State,
    /// The last inside value seen per (participant, activity volume).
    seen: BTreeMap<(u16, Site), bool>,
    /// Checkpoint crossings from the receive loop: (car, checkpoint, seconds).
    checkpoints: VecDeque<(u16, Site, f64)>,
    /// Completions waiting for room in the worker queue.
    completions: VecDeque<Request>,
    /// Completions sent to the worker and not yet committed: key -> run.
    requested: BTreeMap<u32, u64>,
    sent: crate::activities::Sent,
    /// Mode-notification values sent for activity runs, by participant and
    /// prologue notification index.
    modes: BTreeMap<(u16, usize), bool>,
    ordinal: u64,
    /// Accepted cinematic collectible prompts awaiting their due time.
    prompts: VecDeque<(u16, u32)>,
    /// Cinematic collectible results by (participant, spot), due at a time.
    cinematics: BTreeMap<(u16, u32), f64>,
    #[cfg(test)]
    pub(super) overrides: Option<Overrides>,
}
impl State {
    pub(super) fn replication(&self) -> &super::activity_modes::State {
        &self.replication
    }
    pub(super) fn queue_mode_input(&mut self, input: super::activity_modes::Input) {
        self.replication.queue(input);
    }
    pub(super) fn failed(&mut self, key: u32) {
        self.requested.remove(&key);
    }
    pub(super) fn queue_prompt(&mut self, participant: u16, key: u32) {
        if self.prompts.len() >= MAX_QUEUED {
            tracing::warn!(
                participant,
                key,
                "collectible prompt queue full; accept dropped"
            );
            return;
        }
        self.prompts.push_back((participant, key));
    }
    pub(super) fn queue_checkpoint(&mut self, car: u16, checkpoint: Site, seconds: f64) {
        if self.checkpoints.len() >= MAX_QUEUED {
            tracing::warn!(car, "activity checkpoint queue full; crossing dropped");
            return;
        }
        self.checkpoints.push_back((car, checkpoint, seconds));
    }
    #[cfg(test)]
    pub(super) fn requested(&self) -> &BTreeMap<u32, u64> {
        &self.requested
    }
    #[cfg(test)]
    pub(super) fn running(&self, participant: u16) -> Option<u32> {
        self.runs.running(participant)
    }
}

/// The committed completed keys of the loaded account.
pub(super) fn stored(
    loaded: &crate::persistent::Loaded,
) -> Result<BTreeSet<u32>, replication::Error> {
    nfs_services::activities::collected(
        loaded
            .tables()
            .get(&crate::persistent::key(nfs_services::activities::TABLE)),
    )
    .map_err(|_| replication::Error::Shape)
}

impl PlayerListener {
    /// A client prompt accept on a vista, donor-car or urbex spot: method 0
    /// on `[scene, participant]` from its owner (the class's wire form, the
    /// garage request's; no capture holds a spot prompt). Its server event
    /// launches the spot's cinematic game mode, whose result
    /// (`CinematicRules`) completes the spot. `Ok(None)` for any other call;
    /// `collectible_prompt` logs the unexpected forms.
    pub(super) fn cinematic_prompt(
        &self,
        players: &Players,
        body: nfs_protocol::world::BitSpan<'_>,
    ) -> Result<Option<(u16, u32)>, replication::Error> {
        let Some(progression) = self.progression.as_ref() else {
            return Ok(None);
        };
        let (Some(collectibles), Some(activities)) =
            (&progression.collectibles, &progression.activities)
        else {
            return Ok(None);
        };
        if activities.cinematic().is_none() {
            return Ok(None);
        }
        let Some((site, references, method)) = Self::client_site(players, body) else {
            return Ok(None);
        };
        let Some(spot) = collectibles.spot_at_prompt(site) else {
            return Ok(None);
        };
        let &[_, participant] = references.as_slice() else {
            return Ok(None);
        };
        if method != 0 || !players.owns_participant(HOST_SELECTOR as u8, self.persona, participant)
        {
            return Ok(None);
        }
        Ok(Some((participant, spot.key)))
    }

    /// Accepted prompts become due results; due results complete their spot
    /// through `collect` (idempotent; the worker refuses unknown keys).
    fn advance_cinematics(
        &mut self,
        content: &crate::activities::Content,
        loaded: &crate::persistent::Loaded,
        now: f64,
    ) -> Result<(), replication::Error> {
        use nfs_content::collectibles::Family as Spot;
        let (Some(rules), Some(collectibles)) = (
            content.cinematic(),
            self.progression
                .as_ref()
                .and_then(|p| p.collectibles.clone()),
        ) else {
            return Ok(());
        };
        while let Some((participant, key)) = self.activity_runs.prompts.pop_front() {
            let Some(spot) = collectibles.spot(key) else {
                continue;
            };
            let due = match spot.family {
                Spot::Vista | Spot::Urbex => now + f64::from(rules.result_seconds),
                Spot::DonorCar => now,
                Spot::Donut => continue,
            };
            if self.activity_runs.cinematics.len() >= MAX_QUEUED {
                tracing::warn!(
                    participant,
                    spot = spot.id,
                    "cinematic results full; accept dropped"
                );
                continue;
            }
            tracing::info!(
                participant,
                spot = spot.id,
                due,
                "collectible cinematic launched"
            );
            self.activity_runs
                .cinematics
                .entry((participant, key))
                .or_insert(due);
        }
        let collected = super::collectibles::stored(loaded)?;
        let due: Vec<(u16, u32)> = self
            .activity_runs
            .cinematics
            .iter()
            .filter(|&(_, &at)| at <= now)
            .map(|(&k, _)| k)
            .collect();
        for (participant, key) in due {
            if !collected.contains(&key) && self.story_pending.len() >= MAX_PENDING {
                continue;
            }
            self.activity_runs.cinematics.remove(&(participant, key));
            if self.collect(participant, key, &collected)? {
                tracing::info!(
                    participant,
                    key,
                    "collectible cinematic reported its result; collecting"
                );
            }
        }
        Ok(())
    }

    /// A client crossing on a speed run's checkpoint: `[scene, car]`, method
    /// 2 inside, with its replication-clock time (the race checkpoint form,
    /// E994). `Ok(None)` when the call is not one.
    pub(super) fn activity_checkpoint(
        &self,
        players: &Players,
        body: nfs_protocol::world::BitSpan<'_>,
    ) -> Result<Option<(u16, Site, f64)>, replication::Error> {
        let Some(content) = self.progression.as_ref().and_then(|p| p.activities.clone()) else {
            return Ok(None);
        };
        let Some((site, references, _)) = Self::client_site(players, body) else {
            return Ok(None);
        };
        if content.checkpoint_at(site).is_none() || references.len() != 2 {
            return Ok(None);
        }
        let Ok(Some(crossing)) = nfs_world::game_mode::Crossing::decode(body) else {
            tracing::warn!(
                scene_key = site.scene_key,
                serializer = site.serializer,
                "unexpected activity checkpoint call; dropped"
            );
            return Ok(Some((0, site, -1.)));
        };
        Ok(Some((
            crossing.vehicle,
            site,
            if crossing.inside {
                crossing.seconds
            } else {
                -1.
            },
        )))
    }

    /// Whether the participant's membership of an activity volume is
    /// published (crossings on others are late and ignored).
    fn activity_member(&self, participant: u16, volume: Site) -> bool {
        #[cfg(test)]
        if let Some(overrides) = &self.activity_runs.overrides {
            return overrides.members.contains(&(participant, volume));
        }
        self.world_volumes.member(participant, volume)
    }

    /// The motion sample of the participant's ready car, if any.
    fn activity_sample(&self, participant: u16) -> Option<crate::activities::Sample> {
        #[cfg(test)]
        if let Some(overrides) = &self.activity_runs.overrides {
            return overrides.samples.get(&participant).copied();
        }
        self.activity_car(participant)
            .map(|vehicle| crate::activities::Sample::from_vehicle(&vehicle))
    }

    /// The participant's ready car as the scoring interpreter reads it.
    fn activity_car(&self, participant: u16) -> Option<nfs_world::scoring::interpreter::Vehicle> {
        let (&car, _) = self
            .world_cars
            .iter()
            .find(|(_, (owner, ready))| *owner == participant && *ready)?;
        let physics = self
            .players
            .vehicle_physics(HOST_SELECTOR as u8, self.persona, car)
            .ok()?;
        nfs_world::scoring::interpreter::Vehicle::from_physics(u32::from(car), &physics).ok()
    }

    /// The speed-wall vehicle token of the participant's ready car (the
    /// installed short name, as an owned race records it).
    fn activity_vehicle(&self, participant: u16) -> Option<String> {
        let (&car, _) = self
            .world_cars
            .iter()
            .find(|(_, (owner, _))| *owner == participant)?;
        let inventory = self.inventory.as_ref()?;
        let item = self
            .players
            .vehicle_item_of(HOST_SELECTOR as u8, self.persona, car)
            .and_then(|id| inventory.items.items.get(&id))?;
        let info = self
            .vehicles
            .as_ref()
            .and_then(|c| c.vehicles.definition(&item.definition))
            .and_then(|d| d.info.as_ref())?;
        Some(info.short_name.as_str().to_owned())
    }

    /// Whether the participant is in the Activities gate's blocked set: in
    /// an owned event (isblockingauthoredevents), in the intro (isinintro),
    /// or outside free roam (no published activity memberships).
    fn activity_blocked(&self, participant: u16) -> bool {
        #[cfg(test)]
        if let Some(overrides) = &self.activity_runs.overrides {
            return self.event_suspended.contains(&participant)
                || !overrides.free_roam.contains(&participant);
        }
        self.event_suspended.contains(&participant)
            || self.participants.intro_chapter(participant).is_some()
            || !matches!(
                self.participants.stage(participant),
                Some(
                    nfs_world::participants::Stage::FreeRoam
                        | nfs_world::participants::Stage::ReturnPrompted
                )
            )
    }

    pub(super) fn advance_activities(&mut self, world_ms: u64) -> Result<(), replication::Error> {
        let (Some(progression), Some(loaded)) = (self.progression.clone(), self.persistent.clone())
        else {
            return Ok(());
        };
        let Some(content) = progression.activities.clone() else {
            return Ok(());
        };
        let Some(now) = self.event_seconds(world_ms) else {
            return Ok(());
        };
        let completed = stored(&loaded)?;
        let runs_table = loaded.owned(nfs_services::activities::RUNS);
        self.activity_runs.requested.retain(|&key, &mut run| {
            nfs_services::activities::last_run_in(runs_table, key).ok() != Some(Some(run))
        });
        // Inputs first, from the listener's own state.
        let participants: Vec<u16> = self
            .players
            .player_participants()
            .filter(|&p| {
                self.players
                    .owns_participant(HOST_SELECTOR as u8, self.persona, p)
            })
            .collect();
        let volumes: Vec<Site> = content
            .activities()
            .iter()
            .flat_map(|a| std::iter::once(a.volume).chain(a.gates.iter().map(|g| g.volume)))
            .collect();
        let mut inputs = BTreeMap::new();
        for &participant in &participants {
            let inside: BTreeSet<Site> = volumes
                .iter()
                .copied()
                .filter(|&v| {
                    self.activity_inside.get(&(participant, v)) == Some(&true)
                        && self.activity_member(participant, v)
                })
                .collect();
            inputs.insert(
                participant,
                (
                    inside,
                    self.activity_sample(participant),
                    self.activity_blocked(participant),
                    self.activity_vehicle(participant),
                    self.activity_car(participant),
                ),
            );
        }
        let cars: BTreeMap<u16, u16> = self
            .world_cars
            .iter()
            .map(|(&car, &(participant, _))| (car, participant))
            .collect();
        let mut state = std::mem::take(&mut self.activity_runs);
        state.runs.retain(|p| inputs.contains_key(&p));
        state.drift.retain(|p| inputs.contains_key(&p));
        state.hosted_drift.retain(|p, _| inputs.contains_key(p));
        self.scoring_state
            .hosted
            .retain(|p, _| inputs.contains_key(p));
        state.seen.retain(|(p, _), _| inputs.contains_key(p));
        state.cinematics.retain(|(p, _), _| inputs.contains_key(p));
        let result = self.advance_activity_runs(
            &mut state,
            &content,
            &progression,
            &loaded,
            &completed,
            &inputs,
            &cars,
            &volumes,
            now,
        );
        self.activity_runs = state;
        result?;
        self.advance_cinematics(&content, &loaded, now)?;
        self.advance_activity_modes(&content)?;
        self.advance_activity_notifications(&content, &completed)
    }

    #[allow(clippy::too_many_arguments)]
    fn advance_activity_runs(
        &mut self,
        state: &mut State,
        content: &crate::activities::Content,
        progression: &std::sync::Arc<crate::progression::Content>,
        loaded: &crate::persistent::Loaded,
        completed: &BTreeSet<u32>,
        inputs: &BTreeMap<u16, Inputs>,
        cars: &BTreeMap<u16, u16>,
        volumes: &[Site],
        now: f64,
    ) -> Result<(), replication::Error> {
        let mut events = vec![];
        // Volume transitions from the crossing reports on published
        // memberships (a revoked membership counts as leaving).
        for (&participant, (inside_now, sample, _, _, _)) in inputs {
            for &volume in volumes {
                let inside = inside_now.contains(&volume);
                let previous = state
                    .seen
                    .get(&(participant, volume))
                    .copied()
                    .unwrap_or(false);
                if inside == previous {
                    continue;
                }
                state.seen.insert((participant, volume), inside);
                for event in
                    state
                        .runs
                        .crossing(content, participant, volume, inside, now, *sample)?
                {
                    events.push((participant, event));
                }
            }
        }
        // Checkpoint crossings, by the car's participant.
        while let Some((car, checkpoint, seconds)) = state.checkpoints.pop_front() {
            if seconds < 0. {
                continue;
            }
            let Some(&participant) = cars.get(&car) else {
                continue;
            };
            for event in state
                .runs
                .checkpoint(content, participant, checkpoint, seconds)?
            {
                events.push((participant, event));
            }
        }
        let sprint_walls = loaded.owned(nfs_services::activities::SPRINT_WALLS);
        let corner_walls = loaded.owned(nfs_services::activities::CORNER_WALLS);
        let standing = |key: u32| -> crate::activities::Standing {
            let Some(activity) = content.activity(key) else {
                return crate::activities::Standing::default();
            };
            let wall = nfs_content::events::record_id(&activity.event);
            let best = match activity.family {
                Family::SpeedRun => nfs_services::activities::speed_run_best(sprint_walls, wall),
                Family::DriftCorner => {
                    nfs_services::activities::drift_corner_best(corner_walls, wall)
                }
            };
            crate::activities::Standing {
                collected: completed.contains(&key),
                best: best.ok().flatten(),
            }
        };
        let mut drifts = BTreeMap::new();
        for (&participant, (inside_now, sample, blocked, _, car)) in inputs {
            let inside = |volume: Site| inside_now.contains(&volume);
            // The drift core runs only in a drift corner's main state.
            let drift = if state.runs.drifting(participant) {
                self.activity_drift(state, content, participant, *car, now)
            } else {
                state.drift.stop(participant);
                state.hosted_drift.remove(&participant);
                self.scoring_state.hosted.remove(&participant);
                None
            };
            if let Some(drift) = drift {
                drifts.insert(participant, drift);
            }
            let tick = crate::activities::Tick {
                now,
                sample: *sample,
                blocked: *blocked,
                inside: &inside,
                standing: &standing,
                drift,
            };
            let output = state.runs.tick(content, participant, tick)?;
            events.extend(output.into_iter().map(|e| (participant, e)));
        }
        for (participant, event) in events {
            let vehicle = inputs.get(&participant).and_then(|i| i.3.clone());
            self.activity_event(
                state,
                content,
                progression,
                participant,
                vehicle,
                event,
                now,
            )?;
        }
        // The replicated side: the instances' set-controlled logics, the
        // drift chain, the client's leave and collision reports.
        let inside = |participant: u16, volume: Site| {
            inputs
                .get(&participant)
                .is_some_and(|i| i.0.contains(&volume))
        };
        let blocked = |participant: u16| inputs.get(&participant).is_none_or(|i| i.2);
        let reported = match self.advance_activity_replication(
            &mut state.runs,
            &mut state.replication,
            content,
            &inside,
            &blocked,
            &drifts,
            completed,
            now,
        ) {
            Ok(events) => events,
            Err(error) => {
                tracing::warn!(?error, "activity replication step failed");
                vec![]
            }
        };
        for (participant, event) in reported {
            let vehicle = inputs.get(&participant).and_then(|i| i.3.clone());
            self.activity_event(
                state,
                content,
                progression,
                participant,
                vehicle,
                event,
                now,
            )?;
        }
        // Completions wait for room in the worker queue.
        while self.story_pending.len() < MAX_PENDING {
            let Some(request) = state.completions.pop_front() else {
                break;
            };
            if let Action::Activity { key, run, .. } = request.action {
                state.requested.insert(key, run);
            }
            self.story_pending.push_back(request);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn activity_event(
        &mut self,
        state: &mut State,
        content: &crate::activities::Content,
        progression: &std::sync::Arc<crate::progression::Content>,
        participant: u16,
        vehicle: Option<String>,
        event: crate::activities::Event,
        now: f64,
    ) -> Result<(), replication::Error> {
        use crate::activities::Event;
        if let Err(error) = self.replicate_activity(
            &state.runs,
            &mut state.replication,
            content,
            participant,
            event,
            now,
        ) {
            tracing::warn!(?error, participant, ?event, "activity replication refused");
        }
        let id = |key: u32| content.activity(key).map_or("", |a| a.id.as_str());
        match event {
            Event::WrongDirection { key, on } => {
                tracing::debug!(
                    participant,
                    activity = id(key),
                    on,
                    "speed-run wrong direction"
                );
            }
            Event::Launched { key } => {
                tracing::info!(participant, activity = id(key), "activity launched");
            }
            Event::Started { key } => {
                let calls = content.checkpoint_calls(self.players.objects(), key, 0)?;
                tracing::info!(
                    participant,
                    activity = id(key),
                    checkpoints = calls.len(),
                    "speed run started; route enabled"
                );
                self.queue_activity_calls(calls);
            }
            Event::Checkpoint { key, passed, .. } => {
                tracing::info!(
                    participant,
                    activity = id(key),
                    passed,
                    "activity checkpoint passed"
                );
            }
            Event::Finished { key, record } => {
                tracing::info!(
                    participant,
                    activity = id(key),
                    ?record,
                    "activity finished; outro"
                );
                if content
                    .activity(key)
                    .is_some_and(|a| a.family == Family::SpeedRun)
                {
                    let calls = content.checkpoint_calls(self.players.objects(), key, 1)?;
                    self.queue_activity_calls(calls);
                }
                self.activity_event_rep(state, content, participant, key)?;
            }
            Event::Disqualified { key, reason } => {
                tracing::info!(
                    participant,
                    activity = id(key),
                    ?reason,
                    "activity disqualified"
                );
                if content
                    .activity(key)
                    .is_some_and(|a| a.family == Family::SpeedRun)
                {
                    let calls = content.checkpoint_calls(self.players.objects(), key, 1)?;
                    self.queue_activity_calls(calls);
                }
            }
            Event::Missed { key } => {
                tracing::info!(
                    participant,
                    activity = id(key),
                    "activity outro below its target; no result"
                );
            }
            Event::Completed { key, record } => {
                // A car without installed vehicle info leaves the wall's
                // vehicle token empty; the result still counts.
                let vehicle = vehicle.unwrap_or_else(|| {
                    tracing::warn!(
                        participant,
                        activity = id(key),
                        "activity result without a vehicle token"
                    );
                    String::new()
                });
                if state.completions.len() >= MAX_QUEUED || state.requested.contains_key(&key) {
                    tracing::warn!(
                        participant,
                        activity = id(key),
                        "activity result not queued"
                    );
                    return Ok(());
                }
                let player_index = self
                    .players
                    .runtime_index(HOST_SELECTOR as u8, self.persona, participant)
                    .ok_or(replication::Error::UnknownObject)?;
                state.ordinal += 1;
                let run = self.scoring_state.batch_base | state.ordinal;
                tracing::info!(
                    participant,
                    activity = id(key),
                    ?record,
                    run,
                    "activity result reported; recording"
                );
                state.completions.push_back(Request {
                    participant,
                    player_index: u32::from(player_index),
                    progression: progression.clone(),
                    action: Action::Activity {
                        key,
                        run,
                        record,
                        vehicle,
                    },
                });
            }
            Event::Ended { key } => {
                tracing::info!(participant, activity = id(key), "activity ended");
            }
        }
        Ok(())
    }

    /// The outro's event REP: when the result passes at the outro's init,
    /// its `IntHub` selects the instance's event REP and its `Score` awards
    /// it through the `ScoreContext` keeper link, `drivingscoringlinkchannel`
    /// port 2081069347, which the Gameplay keepers credit to Total
    /// (`nfs_content::events::activities::EVENT_REP_KEEPER`). The credit
    /// goes the way an owned event's does: one transaction keyed by the
    /// session's credit base, bit 19 and the shared completion ordinal.
    fn activity_event_rep(
        &mut self,
        state: &State,
        content: &crate::activities::Content,
        participant: u16,
        key: u32,
    ) -> Result<(), replication::Error> {
        let Some(crate::activities::View::Outro { passed: true, .. }) =
            state.runs.view(content, participant)
        else {
            return Ok(());
        };
        let Some(activity) = content.activity(key) else {
            return Ok(());
        };
        if activity.event_rep <= 0 {
            return Ok(());
        }
        let Some(thresholds) = self
            .logic
            .as_deref()
            .and_then(|l| l.reputation_thresholds())
            .cloned()
        else {
            tracing::warn!(
                participant,
                activity = activity.id,
                "activity event REP without reputation thresholds; not credited"
            );
            return Ok(());
        };
        if self.scoring_state.pending_awards.len() >= MAX_QUEUED {
            tracing::warn!(
                participant,
                activity = activity.id,
                "activity event REP not queued; awards full"
            );
            return Ok(());
        }
        let batch_id =
            self.scoring_state.batch_base | (1 << 19) | self.event_state.next_completion()?;
        tracing::info!(
            participant,
            activity = activity.id,
            rep = activity.event_rep,
            batch_id,
            "activity event REP credited to Total"
        );
        self.scoring_state
            .pending_awards
            .push_back(super::AwardRequest {
                participant,
                credit: nfs_services::reputation::Scores {
                    total: activity.event_rep,
                    build: 0,
                    crew: 0,
                    outlaw: 0,
                    speed: 0,
                    style: 0,
                },
                batch_id,
                thresholds,
                player_index: self
                    .players
                    .runtime_index(HOST_SELECTOR as u8, self.persona, participant)
                    .map(u32::from),
                event: None,
                story: None,
            });
        Ok(())
    }

    /// The drift core's values for a participant in a drift corner's main
    /// state: its session on the participant's car, or none without the
    /// compiled score logic or a car.
    fn activity_drift(
        &mut self,
        state: &mut State,
        content: &crate::activities::Content,
        participant: u16,
        car: Option<nfs_world::scoring::interpreter::Vehicle>,
        now: f64,
    ) -> Option<crate::activities::Drift> {
        // The listener's state is taken during the pass: its test
        // replacements travel with it.
        #[cfg(test)]
        if let Some(overrides) = &state.overrides {
            return overrides.drift.get(&participant).copied();
        }
        let score = content.drift_score()?;
        car?;
        if self.scoring.is_some() && !self.scoring_failed {
            return self.hosted_drift(state, score, participant, car, now);
        }
        match state.drift.step(score, participant, car, now) {
            Ok(drift) => Some(drift),
            Err(error) => {
                tracing::warn!(
                    ?error,
                    participant,
                    "drift core step failed; session restarted"
                );
                state.drift.stop(participant);
                None
            }
        }
    }

    /// The drift core registered in the world's scoring walk: started on
    /// the world's delay order, its inputs refreshed from the car and its
    /// outputs drained here (`scoring::Hosted`).
    fn hosted_drift(
        &mut self,
        state: &mut State,
        score: &nfs_content::events::activities::DriftScore,
        participant: u16,
        car: Option<nfs_world::scoring::interpreter::Vehicle>,
        now: f64,
    ) -> Option<crate::activities::Drift> {
        use nfs_world::scoring::interpreter::{Inputs, Session};
        let inputs = Inputs {
            participant: u64::from(participant),
            vehicle: car,
            others: vec![],
            participants: vec![],
            road: None,
            stats: None,
            now,
            time_scale: crate::scoring::TIME_SCALE,
        };
        if !self.scoring_state.hosted.contains_key(&participant) {
            if self.scoring_state.hosted.len() >= crate::activities::MAX_DRIFT_SESSIONS {
                tracing::warn!(participant, "drift core sessions full; not started");
                return None;
            }
            let started = Session::new(std::sync::Arc::clone(&score.program)).and_then(|mut s| {
                s.share_delay_sequence(&self.scoring_state.delays)?;
                let output = s.start(&inputs)?;
                Ok((s, output))
            });
            let (session, output) = match started {
                Ok(started) => started,
                Err(error) => {
                    tracing::warn!(?error, participant, "drift core session not started");
                    return None;
                }
            };
            let mut hosted = super::scoring::Hosted {
                session,
                inputs: inputs.clone(),
                outputs: VecDeque::new(),
            };
            hosted.push(now * 1000., output);
            self.scoring_state.hosted.insert(participant, hosted);
            state
                .hosted_drift
                .insert(participant, crate::activities::Drift::default());
        }
        let hosted = self.scoring_state.hosted.get_mut(&participant)?;
        hosted.inputs = inputs;
        let drift = state.hosted_drift.entry(participant).or_default();
        let outputs: Vec<(f64, _)> = hosted.outputs.drain(..).collect();
        for tick in outputs.chunk_by(|a, b| a.0 == b.0) {
            let outputs = tick.iter().map(|(_, o)| o);
            if let Some(chain) = crate::activities::DriftScorer::chain(score, outputs) {
                crate::activities::DriftScorer::observe(drift, chain);
            }
        }
        Some(*drift)
    }

    fn queue_activity_calls(&mut self, calls: Vec<nfs_world::participants::HostRpc>) {
        if calls.len() > nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.pending_rpcs.len()) {
            tracing::warn!(calls = calls.len(), "activity calls dropped; queue full");
            return;
        }
        self.pending_rpcs.extend(calls);
    }

    /// The participant-in-game-mode notifications of a running activity:
    /// each prologue scene notification whose categories the activity's
    /// details satisfy is set while it runs, and cleared at its final state.
    fn advance_activity_modes(
        &mut self,
        content: &crate::activities::Content,
    ) -> Result<(), replication::Error> {
        let Some(prologue) = self.prologue.clone() else {
            return Ok(());
        };
        let world = self.players.objects();
        let mut next = self.activity_runs.modes.clone();
        let participants: BTreeSet<u16> = self
            .players
            .player_participants()
            .filter(|&p| {
                self.players
                    .owns_participant(HOST_SELECTOR as u8, self.persona, p)
            })
            .chain(next.iter().filter(|(_, on)| **on).map(|(&(p, _), _)| p))
            .collect();
        let mut calls = vec![];
        for participant in participants {
            let categories = self
                .activity_runs
                .runs
                .running(participant)
                .and_then(|key| content.activity(key))
                .map(|a| &a.categories);
            for (index, (key, notification)) in prologue.mode_notifications.iter().enumerate() {
                let wanted = categories.is_some_and(|c| notification.matches(c));
                let sent = next.get(&(participant, index)).copied().unwrap_or(false);
                if wanted == sent {
                    continue;
                }
                let Some(scene) = world.scene(*key) else {
                    continue;
                };
                let Some(replication::Initial::SubLevel { fields, .. }) =
                    world.get(scene).map(|o| &o.initial)
                else {
                    return Err(replication::Error::TypeMismatch);
                };
                let rpc = fields
                    .get(notification.serializer)
                    .and_then(replication::sublevel::Initial::rpc)
                    .ok_or(replication::Error::TypeMismatch)?;
                let call = nfs_world::participants::HostRpc::ModeNotification(
                    nfs_world::garage::presence::Notification {
                        endpoint: nfs_world::participants::Endpoint {
                            scene,
                            selector: rpc.selector,
                            serial: rpc.serial,
                        },
                        enabled: wanted,
                    },
                );
                call.encode().map_err(|_| replication::Error::Shape)?;
                calls.push(call);
                next.insert((participant, index), wanted);
            }
        }
        next.retain(|_, on| *on);
        if calls.len() > nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.pending_rpcs.len()) {
            return Ok(());
        }
        self.pending_rpcs.extend(calls);
        self.activity_runs.modes = next;
        Ok(())
    }

    /// The committed "collected" notifications and family counters, once a
    /// participant entered and every ordered creation went out.
    fn advance_activity_notifications(
        &mut self,
        content: &crate::activities::Content,
        completed: &BTreeSet<u32>,
    ) -> Result<(), replication::Error> {
        let entered = self.players.player_participants().any(|p| {
            self.players
                .owns_participant(HOST_SELECTOR as u8, self.persona, p)
                && self.entered(p)
        });
        if !entered
            || !self.pending_entries.is_empty()
            || !self.pending.is_empty()
            || self.session_backlog >= MAX_PENDING
        {
            return Ok(());
        }
        let mut sent = self.activity_runs.sent.clone();
        let calls = content.update(self.players.objects(), completed, &mut sent)?;
        if calls.len() > nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.pending_rpcs.len()) {
            return Ok(());
        }
        for call in &calls {
            call.encode()?;
        }
        self.pending_rpcs.extend(calls);
        self.activity_runs.sent = sent;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
