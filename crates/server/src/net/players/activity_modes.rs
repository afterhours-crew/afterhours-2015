// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The replicated side of free-roam activities (`activity_runs` runs the
//! host model): each run's game mode, its state logics and calls, the
//! activity instance's set-controlled logics, the synchronized values and
//! the networked events, built by `crate::activities::replication` on the
//! path owned events use. The host model stays authoritative: replication
//! follows its events, and a refused creation or a full queue leaves the
//! run on the host without its client presentation (logged).
//!
//! Order per run (the event path's, E994–E997, where the classes match):
//! - launch: the game mode with the participant in its initial state, the
//!   launcher's method 4 with the game mode and the root's `OnStarted` rows,
//!   then the initial state's logics and the mode's leave and restart logics;
//! - each state change: method 1 on the state left, method 0 on the state
//!   entered, the left state's logics deleted and the entered state's
//!   created (set-controlled spawners follow their set);
//! - speed runs: Waypoints method 3 (the car ID) at the main state's start
//!   and method 2 (progress) at each checkpoint;
//! - the end: Final method 0 and the root's release (method 1); after the
//!   client's leave request (or `RELEASE_FALLBACK_S` without one), the
//!   root's method 4, the root state's method 0, Final method 1 and the
//!   deletion of the game mode with its remaining logics.
use super::*;
use crate::activities::{
    Event, Record, View,
    replication::{Facts, Modes, Role},
};
use nfs_content::events::activities::{
    DRIFT_CORNER_LAUNCH, DRIFT_CORNER_TIMEOUT, LogicOwner, SPEED_RUN_LAUNCH,
};
use nfs_world::{
    game_mode::{Arguments, Leave},
    participants::HostRpc,
    scoring::reports::{Binding as ReportBinding, Kind as ReportKind, Report},
};

/// Local policy: the game mode is removed this long after the root's
/// release when the client sends no leave request (no capture holds an
/// activity's departure).
const RELEASE_FALLBACK_S: f64 = 10.;
/// Minimum interval between the drift chain's property updates (the
/// scoring flush interval).
const CHAIN_INTERVAL_S: f64 = 0.1;
/// Bound on queued client inputs.
const MAX_INPUTS: usize = 16;
const ADD_TO_SET: &str = "gameplay/activities/addparticipanttosetlogic";
const REMOVE_ON_EXIT: &str = "gameplay/activities/removeparticipantwhenexitingvolumelogic";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Countdown,
    Main,
    Outro,
    Disqualified,
    Reporting,
    Final,
}

/// One participant's replicated run.
#[derive(Clone, Debug)]
struct Live {
    key: u32,
    game_mode: u16,
    phase: Phase,
    /// Live logic ghosts by `ActivityMode::logics` index.
    logics: BTreeMap<usize, u16>,
    /// The main logic's collision query.
    collision: Option<ReportBinding>,
    /// When the root released the participant.
    released: Option<f64>,
    /// The drift chain last sent, and when.
    chain: Option<(i32, f64)>,
}

#[derive(Clone, Debug)]
pub(super) enum Input {
    Leave { participant: u16, game_mode: u16 },
    Collision { participant: u16 },
}

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    live: BTreeMap<u16, Live>,
    /// The activity instances' logics outside a game mode, by (participant,
    /// activity, logic index).
    scene: BTreeMap<(u16, u32, usize), u16>,
    inputs: VecDeque<Input>,
}
impl State {
    pub(super) fn queue(&mut self, input: Input) {
        if self.inputs.len() >= MAX_INPUTS {
            tracing::warn!(?input, "activity mode input queue full; dropped");
            return;
        }
        self.inputs.push_back(input);
    }
    /// The live game mode of `participant`, if any.
    #[cfg(test)]
    pub(super) fn game_mode(&self, participant: u16) -> Option<u16> {
        self.live.get(&participant).map(|l| l.game_mode)
    }
    #[cfg(test)]
    pub(super) fn logic(&self, participant: u16, index: usize) -> Option<u16> {
        self.live.get(&participant)?.logics.get(&index).copied()
    }
}

fn section(records: Vec<replication::Record>, deleted: Vec<u16>) -> Section {
    Section {
        float_bits: None,
        flag: false,
        deleted,
        setup: (!records.is_empty()).then_some(Setup::Packed {
            tag: None,
            width: None,
            axes: [None; 3],
        }),
        records,
    }
}

/// What a run's synchronized values present, from the host model.
pub(super) fn facts(
    runs: &crate::activities::Runs,
    content: &crate::activities::Content,
    participant: u16,
    key: u32,
    chain: i32,
) -> Facts {
    let mut facts = Facts {
        wrong_direction: runs.wrong_direction(participant, key),
        event_rep: content.activity(key).map_or(0, |a| a.event_rep),
        chain,
        ..Facts::default()
    };
    let Some(activity) = content.activity(key) else {
        return facts;
    };
    match runs.view(content, participant) {
        Some(View::Main { standing, .. }) if activity.key == key => {
            facts.collected = standing.collected;
            facts.target = Some(crate::activities::target(activity, standing));
        }
        Some(View::Outro {
            record,
            standing,
            passed,
            ..
        }) => {
            facts.collected = standing.collected;
            facts.target = Some(crate::activities::target(activity, standing));
            facts.record = Some(record);
            facts.passed = Some(passed);
            // The best compare runs only after the passing compare.
            facts.new_best = if passed {
                standing.best.map(|best| match record {
                    Record::SpeedRun { time_ms } => i64::from(time_ms) < best,
                    Record::DriftCorner { score } => i64::from(score) > best,
                })
            } else {
                Some(false)
            };
        }
        _ => {}
    }
    facts
}

impl PlayerListener {
    /// A client call on a replicated activity: the leave request on its game
    /// mode, or a collision report on its main logic's query. `Ok(None)`
    /// for any other call.
    pub(super) fn activity_mode_input(
        &self,
        players: &Players,
        body: nfs_protocol::world::BitSpan<'_>,
    ) -> Result<Option<Input>, replication::Error> {
        let live = &self.activity_runs.replication().live;
        if live.is_empty() {
            return Ok(None);
        }
        for (&participant, run) in live {
            if let Some(binding) = &run.collision {
                match binding.receive(players, HOST_SELECTOR as u8, self.persona, body, |_| true)? {
                    Some(Report::Collision { .. }) => {
                        return Ok(Some(Input::Collision { participant }));
                    }
                    Some(_) => return Ok(None),
                    None => {}
                }
            }
        }
        let Ok(Some(leave)) = Leave::decode(body) else {
            return Ok(None);
        };
        Ok(live
            .iter()
            .find(|(p, run)| **p == leave.participant && run.game_mode == leave.game_mode)
            .map(|(&participant, run)| Input::Leave {
                participant,
                game_mode: run.game_mode,
            }))
    }

    /// Queue `entries` when they fit; false (logged) when they do not.
    fn queue_activity_entries(&mut self, entries: Vec<(Section, Vec<HostRpc>)>) -> bool {
        if entries.len() > MAX_PENDING.saturating_sub(self.pending_entries.len()) {
            tracing::warn!(
                entries = entries.len(),
                "activity replication dropped; entry queue full"
            );
            return false;
        }
        self.queue_entries(entries);
        true
    }

    /// Create `indices` of `key` for `participant` in one entry each.
    fn spawn_activity_logics(
        &mut self,
        modes: &Modes,
        key: u32,
        indices: &[usize],
        participant: u16,
        game_mode: Option<u16>,
        facts: &Facts,
    ) -> Result<Vec<(usize, replication::Record)>, replication::Error> {
        let mut out = Vec::with_capacity(indices.len());
        for &index in indices {
            let creation = modes.logic(
                key,
                index,
                self.players.objects(),
                participant,
                game_mode,
                facts,
            )?;
            let record = self
                .players
                .spawn_entities(vec![creation], modes.creation_content())?
                .remove(0);
            out.push((index, record));
        }
        Ok(out)
    }

    /// The collision query's begin call on a new main logic, and its report
    /// binding.
    fn activity_collision(
        &self,
        modes: &Modes,
        key: u32,
        index: usize,
        ghost: u16,
    ) -> Result<Option<(ReportBinding, HostRpc)>, replication::Error> {
        let Some(serializer) = modes.collision_query(key, index) else {
            return Ok(None);
        };
        let binding = ReportBinding::new(&self.players, ghost, serializer, ReportKind::Collision)?;
        let Some(replication::Initial::Entity { fields, .. }) =
            self.players.objects().get(ghost).map(|o| &o.initial)
        else {
            return Err(replication::Error::UnknownObject);
        };
        let Some(replication::entity::Initial::RpcBool { rpc, .. }) = fields.get(serializer) else {
            return Err(replication::Error::TypeMismatch);
        };
        let call = HostRpc::Query(nfs_world::participants::EntityCall {
            entity: ghost,
            selector: rpc.selector,
            serial: rpc.serial,
            method: nfs_world::scoring::collision::Command::Begin.method(),
        });
        call.encode().map_err(|_| replication::Error::Shape)?;
        Ok(Some((binding, call)))
    }

    /// Replicate one host-model event of a participant's run.
    pub(super) fn replicate_activity(
        &mut self,
        runs: &crate::activities::Runs,
        replicated: &mut State,
        content: &crate::activities::Content,
        participant: u16,
        event: Event,
        now: f64,
    ) -> Result<(), replication::Error> {
        let Some(modes) = content.modes() else {
            return Ok(());
        };
        match event {
            Event::WrongDirection { key, .. } => {
                let Some(index) = modes.scene_logic(key, SPEED_RUN_LAUNCH) else {
                    return Ok(());
                };
                if let Some(&ghost) = replicated.scene.get(&(participant, key, index)) {
                    let facts = facts(runs, content, participant, key, 0);
                    self.update_activity_logic(modes, key, index, ghost, &facts)?;
                }
            }
            Event::Launched { key } => {
                let Some(roles) = modes.roles(key) else {
                    return Ok(());
                };
                if replicated.live.contains_key(&participant) {
                    return Err(replication::Error::Shape);
                }
                let world = self.players.objects();
                let creation = modes.game_mode(key, world, participant, now)?;
                let record = self
                    .players
                    .spawn_entities(vec![creation], modes.creation_content())?
                    .remove(0);
                let game_mode = record.id;
                let mut calls = vec![HostRpc::GameMode(modes.launcher_call(
                    key,
                    self.players.objects(),
                    game_mode,
                )?)];
                calls.extend(
                    modes
                        .started(key, game_mode)
                        .into_iter()
                        .map(HostRpc::Event),
                );
                let mut entries = vec![(section(vec![record], vec![]), calls)];
                let initial = roles.countdown.unwrap_or(roles.main);
                let mut indices = modes.owned(key, LogicOwner::State(initial));
                indices.extend(modes.owned(key, LogicOwner::GameMode));
                let facts = facts(runs, content, participant, key, 0);
                let created = self.spawn_activity_logics(
                    modes,
                    key,
                    &indices,
                    participant,
                    Some(game_mode),
                    &facts,
                )?;
                let mut live = Live {
                    key,
                    game_mode,
                    phase: if roles.countdown.is_some() {
                        Phase::Countdown
                    } else {
                        Phase::Main
                    },
                    logics: BTreeMap::new(),
                    collision: None,
                    released: None,
                    // A drift main logic is created with the chain at zero.
                    chain: (roles.countdown.is_none()).then_some((0, now)),
                };
                for (index, record) in created {
                    let mut calls = vec![];
                    if let Some((binding, call)) =
                        self.activity_collision(modes, key, index, record.id)?
                    {
                        live.collision = Some(binding);
                        calls.push(call);
                    }
                    live.logics.insert(index, record.id);
                    entries.push((section(vec![record], vec![]), calls));
                }
                tracing::info!(
                    participant,
                    key,
                    game_mode,
                    logics = ?live.logics,
                    "activity game mode created"
                );
                replicated.live.insert(participant, live);
                self.queue_activity_entries(entries);
            }
            Event::Started { key } => {
                let car = self
                    .world_cars
                    .iter()
                    .find(|(_, (p, ready))| *p == participant && *ready)
                    .map(|(&car, _)| car)
                    .and_then(|car| self.event_car_id(car));
                let Some(live) = replicated.live.get_mut(&participant) else {
                    return Ok(());
                };
                if live.key != key || live.phase != Phase::Countdown {
                    return Ok(());
                }
                let mut extra = vec![];
                match car {
                    Some(car) => extra.push((Role::Main, 3, Arguments::Word(car))),
                    None => tracing::warn!(
                        participant,
                        key,
                        "speed-run car without a blueprint; car ID not sent"
                    ),
                }
                self.activity_state_change(
                    modes,
                    runs,
                    content,
                    replicated,
                    participant,
                    (Role::Countdown, Phase::Countdown),
                    (Role::Main, Phase::Main),
                    extra,
                )?;
            }
            Event::Checkpoint {
                key,
                passed,
                time_ms,
            } => {
                let Some(live) = replicated.live.get(&participant) else {
                    return Ok(());
                };
                let checkpoints = content.activity(key).map_or(0, |a| a.checkpoints.len());
                if live.key != key || checkpoints == 0 || passed == 0 {
                    return Ok(());
                }
                // The race form (`race_progress`): the checkpoint crossed,
                // the next one (wrapping), the seconds since the main
                // state's start and the lap the next one belongs to.
                let next = passed % checkpoints;
                let call = modes.state_call(
                    key,
                    self.players.objects(),
                    live.game_mode,
                    Role::Main,
                    2,
                    Some(participant),
                    Arguments::Progress {
                        passed: (passed - 1) as u32,
                        next: next as u32,
                        seconds: (time_ms as f32 / 1000.).to_bits(),
                        lap: 1 + u32::from(next == 0),
                    },
                )?;
                self.queue_activity_entries(vec![(
                    section(vec![], vec![]),
                    vec![HostRpc::GameMode(call)],
                )]);
            }
            Event::Finished { key, .. } => {
                let Some(live) = replicated.live.get(&participant) else {
                    return Ok(());
                };
                if live.key != key || live.phase != Phase::Main {
                    return Ok(());
                }
                self.activity_state_change(
                    modes,
                    runs,
                    content,
                    replicated,
                    participant,
                    (Role::Main, Phase::Main),
                    (Role::Outro, Phase::Outro),
                    vec![],
                )?;
                // A first completion's outro takes the screenshot (Math 47:
                // passed and not collected before, CompareBool 21 OnTrue).
                let facts = facts(runs, content, participant, key, 0);
                if facts.passed == Some(true) && !facts.collected {
                    let live = &replicated.live[&participant];
                    let mut fires = vec![];
                    for (&index, &ghost) in &live.logics {
                        fires.extend(modes.screenshot(key, index, ghost));
                    }
                    if !fires.is_empty() {
                        self.queue_activity_entries(vec![(
                            section(vec![], vec![]),
                            fires.into_iter().map(HostRpc::Event).collect(),
                        )]);
                    }
                }
            }
            Event::Disqualified { key, .. } => {
                let Some(live) = replicated.live.get(&participant) else {
                    return Ok(());
                };
                if live.key != key {
                    return Ok(());
                }
                let from = match live.phase {
                    Phase::Countdown => (Role::Countdown, Phase::Countdown),
                    Phase::Main => (Role::Main, Phase::Main),
                    _ => return Ok(()),
                };
                self.activity_state_change(
                    modes,
                    runs,
                    content,
                    replicated,
                    participant,
                    from,
                    (Role::Disqualified, Phase::Disqualified),
                    vec![],
                )?;
            }
            Event::Completed { key, .. } => {
                let Some(live) = replicated.live.get(&participant) else {
                    return Ok(());
                };
                if live.key != key || live.phase != Phase::Outro {
                    return Ok(());
                }
                self.activity_state_change(
                    modes,
                    runs,
                    content,
                    replicated,
                    participant,
                    (Role::Outro, Phase::Outro),
                    (Role::Reporting, Phase::Reporting),
                    vec![],
                )?;
            }
            Event::Missed { .. } => {}
            Event::Ended { key } => {
                let Some(live) = replicated.live.get(&participant) else {
                    return Ok(());
                };
                if live.key != key {
                    return Ok(());
                }
                let from = match live.phase {
                    Phase::Countdown => (Role::Countdown, Phase::Countdown),
                    Phase::Main => (Role::Main, Phase::Main),
                    Phase::Outro => (Role::Outro, Phase::Outro),
                    Phase::Disqualified => (Role::Disqualified, Phase::Disqualified),
                    Phase::Reporting => (Role::Reporting, Phase::Reporting),
                    Phase::Final => return Ok(()),
                };
                self.activity_state_change(
                    modes,
                    runs,
                    content,
                    replicated,
                    participant,
                    from,
                    (Role::Final, Phase::Final),
                    vec![],
                )?;
                // The root releases the participant; its leave follows.
                let live = replicated
                    .live
                    .get_mut(&participant)
                    .ok_or(replication::Error::Shape)?;
                let call = modes.state_call(
                    key,
                    self.players.objects(),
                    live.game_mode,
                    Role::Root,
                    1,
                    None,
                    Arguments::None,
                )?;
                live.released = Some(now);
                self.queue_activity_entries(vec![(
                    section(vec![], vec![]),
                    vec![HostRpc::GameMode(call)],
                )]);
            }
        }
        Ok(())
    }

    /// Leave one state and enter another: the calls, then the left state's
    /// logics deleted and the entered state's created.
    #[allow(clippy::too_many_arguments)]
    fn activity_state_change(
        &mut self,
        modes: &Modes,
        runs: &crate::activities::Runs,
        content: &crate::activities::Content,
        replicated: &mut State,
        participant: u16,
        (from, _): (Role, Phase),
        (to, phase): (Role, Phase),
        extra: Vec<(Role, u32, Arguments)>,
    ) -> Result<(), replication::Error> {
        let live = replicated
            .live
            .get_mut(&participant)
            .ok_or(replication::Error::Shape)?;
        let (key, game_mode) = (live.key, live.game_mode);
        let roles = modes.roles(key).ok_or(replication::Error::Unsupported)?;
        let world = self.players.objects();
        let p = Some(participant);
        let mut calls = vec![
            HostRpc::GameMode(modes.state_call(
                key,
                world,
                game_mode,
                from,
                1,
                p,
                Arguments::None,
            )?),
            HostRpc::GameMode(modes.state_call(
                key,
                world,
                game_mode,
                to,
                0,
                p,
                Arguments::None,
            )?),
        ];
        for (role, method, arguments) in extra {
            calls.push(HostRpc::GameMode(
                modes.state_call(key, world, game_mode, role, method, p, arguments)?,
            ));
        }
        let state_of = |role: Role| match role {
            Role::Countdown => roles.countdown,
            Role::Main => Some(roles.main),
            Role::Outro => Some(roles.outro),
            Role::Disqualified => Some(roles.disqualified),
            Role::Reporting => Some(roles.reporting),
            Role::Final => Some(roles.final_state),
            Role::Root | Role::RootState => None,
        };
        let leaving: Vec<usize> = state_of(from)
            .map(|s| modes.owned(key, LogicOwner::State(s)))
            .unwrap_or_default();
        let gone: Vec<u16> = leaving
            .iter()
            .filter_map(|i| live.logics.remove(i))
            .collect();
        if leaving
            .iter()
            .any(|&i| modes.collision_query(key, i).is_some())
        {
            live.collision = None;
        }
        live.phase = phase;
        let entering: Vec<usize> = state_of(to)
            .map(|s| modes.owned(key, LogicOwner::State(s)))
            .unwrap_or_default();
        let mut entries = vec![(section(vec![], vec![]), calls)];
        if !gone.is_empty() {
            self.players.remove_entities(&gone)?;
            entries.push((section(vec![], gone), vec![]));
        }
        let facts = facts(runs, content, participant, key, 0);
        let created = self.spawn_activity_logics(
            modes,
            key,
            &entering,
            participant,
            Some(game_mode),
            &facts,
        )?;
        let live = replicated
            .live
            .get_mut(&participant)
            .ok_or(replication::Error::Shape)?;
        for (index, record) in created {
            let mut calls = vec![];
            if let Some((binding, call)) = self.activity_collision(modes, key, index, record.id)? {
                live.collision = Some(binding);
                calls.push(call);
            }
            live.logics.insert(index, record.id);
            entries.push((section(vec![record], vec![]), calls));
        }
        tracing::info!(participant, key, ?from, ?to, "activity state changed");
        self.queue_activity_entries(entries);
        Ok(())
    }

    /// Property updates for a live logic's synchronized values.
    fn update_activity_logic(
        &mut self,
        modes: &Modes,
        key: u32,
        index: usize,
        ghost: u16,
        facts: &Facts,
    ) -> Result<(), replication::Error> {
        use crate::event_logic::Value;
        use replication::entity::Update as EntityUpdate;
        let values = modes.values(key, index, facts);
        if values.is_empty() {
            return Ok(());
        }
        let Some(replication::Update::Entity { binding, .. }) =
            self.players.objects().get(ghost).map(|o| &o.current)
        else {
            return Err(replication::Error::TypeMismatch);
        };
        let binding = binding.clone();
        let count = modes.layout(key, index).map_or(0, |l| l.fields.len());
        let mut fields = vec![None; count];
        for (serializer, value) in values {
            *fields
                .get_mut(serializer)
                .ok_or(replication::Error::Bound)? = Some(match value {
                Value::Bool(v) => EntityUpdate::BoolProperty(Some(v)),
                Value::Int(v) => EntityUpdate::I32Property(Some(v)),
                Value::Float(v) => EntityUpdate::FloatProperty(Some(v.to_bits())),
            });
        }
        if let Some(record) = self
            .players
            .change(ghost, replication::Update::Entity { binding, fields })?
        {
            // A value change rides the replication queue like the scoring
            // flush's, so it never holds the scoring and event advances
            // that wait for the entry queue; behind a pending entry (its
            // creation, perhaps) it keeps the entry order instead.
            if self.pending_entries.is_empty() && self.pending.len() < MAX_PENDING {
                self.pending.push_back(section(vec![record], vec![]));
            } else {
                self.queue_activity_entries(vec![(section(vec![record], vec![]), vec![])]);
            }
        }
        Ok(())
    }

    /// Per tick: the activity instances' set-controlled logics follow their
    /// sets, the drift chain's value, queued client inputs and the release
    /// fallback.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn advance_activity_replication(
        &mut self,
        runs: &mut crate::activities::Runs,
        replicated: &mut State,
        content: &crate::activities::Content,
        inside: &dyn Fn(u16, nfs_content::events::discovery::Endpoint) -> bool,
        blocked: &dyn Fn(u16) -> bool,
        drift: &BTreeMap<u16, crate::activities::Drift>,
        now: f64,
    ) -> Result<Vec<(u16, Event)>, replication::Error> {
        let Some(modes) = content.modes() else {
            return Ok(vec![]);
        };
        let mut events = vec![];
        // Client inputs: collisions disqualify the running main state; a
        // leave ends a released game mode.
        while let Some(input) = replicated.inputs.pop_front() {
            match input {
                Input::Collision { participant } => {
                    events.extend(
                        runs.collision(content, participant)
                            .into_iter()
                            .map(|e| (participant, e)),
                    );
                }
                Input::Leave {
                    participant,
                    game_mode,
                } => {
                    if replicated
                        .live
                        .get(&participant)
                        .is_some_and(|l| l.game_mode == game_mode && l.released.is_some())
                    {
                        self.activity_left(modes, replicated, participant)?;
                    }
                }
            }
        }
        let fallback: Vec<u16> = replicated
            .live
            .iter()
            .filter(|(_, l)| l.released.is_some_and(|at| now - at >= RELEASE_FALLBACK_S))
            .map(|(&p, _)| p)
            .collect();
        for participant in fallback {
            tracing::warn!(
                participant,
                "activity game mode without a leave request; removed"
            );
            self.activity_left(modes, replicated, participant)?;
        }
        // The drift main logic's chain.
        let chains: Vec<(u16, u32, usize, u16, i32)> = replicated
            .live
            .iter()
            .filter(|(_, l)| l.phase == Phase::Main)
            .filter_map(|(&p, l)| {
                let value = drift.get(&p)?.chain;
                let changed = l
                    .chain
                    .is_none_or(|(sent, at)| sent != value && now - at >= CHAIN_INTERVAL_S);
                let main = modes.roles(l.key)?.main;
                let index = *modes.owned(l.key, LogicOwner::State(main)).first()?;
                let ghost = *l.logics.get(&index)?;
                changed.then_some((p, l.key, index, ghost, value))
            })
            .collect();
        for (participant, key, index, ghost, value) in chains {
            let facts = facts(runs, content, participant, key, value);
            self.update_activity_logic(modes, key, index, ghost, &facts)?;
            if let Some(live) = replicated.live.get_mut(&participant) {
                live.chain = Some((value, now));
            }
        }
        // The instances' set-controlled logics.
        let participants: BTreeSet<u16> = self
            .players
            .player_participants()
            .filter(|&p| {
                self.players
                    .owns_participant(HOST_SELECTOR as u8, self.persona, p)
            })
            .collect();
        // A participant gone with its world: its objects go with it.
        let departed: Vec<u16> = replicated
            .live
            .keys()
            .copied()
            .filter(|p| !participants.contains(p))
            .collect();
        for participant in departed {
            if let Some(live) = replicated.live.remove(&participant) {
                let mut gone: Vec<u16> = live.logics.values().copied().collect();
                gone.push(live.game_mode);
                gone.retain(|g| self.players.objects().get(*g).is_some());
                if !gone.is_empty() {
                    self.players.remove_entities(&gone)?;
                    self.queue_activity_entries(vec![(section(vec![], gone), vec![])]);
                }
            }
        }
        let mut wanted: BTreeSet<(u16, u32, usize)> = BTreeSet::new();
        for &participant in &participants {
            for activity in content.activities() {
                let key = activity.key;
                let sets = runs.sets(content, participant, key, now);
                let launch = inside(participant, activity.volume)
                    && !blocked(participant)
                    && !sets.done
                    && (activity.family == nfs_content::events::activities::Family::SpeedRun
                        || sets.armed);
                for (blueprint, member) in [
                    (SPEED_RUN_LAUNCH, launch),
                    (DRIFT_CORNER_LAUNCH, launch),
                    (REMOVE_ON_EXIT, sets.done),
                    (ADD_TO_SET, sets.gated),
                    (DRIFT_CORNER_TIMEOUT, sets.armed),
                ] {
                    if member && let Some(index) = modes.scene_logic(key, blueprint) {
                        wanted.insert((participant, key, index));
                    }
                }
            }
        }
        let gone: Vec<(u16, u32, usize)> = replicated
            .scene
            .keys()
            .filter(|k| !wanted.contains(k))
            .copied()
            .collect();
        let mut deleted = vec![];
        for k in gone {
            if let Some(ghost) = replicated.scene.remove(&k)
                && self.players.objects().get(ghost).is_some()
            {
                deleted.push(ghost);
            }
        }
        if !deleted.is_empty() {
            self.players.remove_entities(&deleted)?;
            self.queue_activity_entries(vec![(section(vec![], deleted), vec![])]);
        }
        for (participant, key, index) in wanted {
            if replicated.scene.contains_key(&(participant, key, index)) {
                continue;
            }
            let facts = facts(runs, content, participant, key, 0);
            let created =
                self.spawn_activity_logics(modes, key, &[index], participant, None, &facts)?;
            for (index, record) in created {
                replicated
                    .scene
                    .insert((participant, key, index), record.id);
                self.queue_activity_entries(vec![(section(vec![record], vec![]), vec![])]);
            }
        }
        Ok(events)
    }

    /// The client left the released game mode: the departure calls, then
    /// the game mode and its remaining logics deleted.
    fn activity_left(
        &mut self,
        modes: &Modes,
        replicated: &mut State,
        participant: u16,
    ) -> Result<(), replication::Error> {
        let Some(live) = replicated.live.remove(&participant) else {
            return Ok(());
        };
        let world = self.players.objects();
        let p = Some(participant);
        let (key, gm) = (live.key, live.game_mode);
        let calls = vec![
            HostRpc::GameMode(modes.state_call(
                key,
                world,
                gm,
                Role::Root,
                4,
                p,
                Arguments::None,
            )?),
            HostRpc::GameMode(modes.state_call(
                key,
                world,
                gm,
                Role::RootState,
                0,
                p,
                Arguments::None,
            )?),
            HostRpc::GameMode(modes.state_call(
                key,
                world,
                gm,
                Role::Final,
                1,
                p,
                Arguments::None,
            )?),
        ];
        let mut gone: Vec<u16> = live.logics.values().copied().collect();
        gone.push(gm);
        gone.retain(|g| self.players.objects().get(*g).is_some());
        self.players.remove_entities(&gone)?;
        tracing::info!(participant, key, game_mode = gm, deleted = ?gone, "activity game mode left");
        self.queue_activity_entries(vec![
            (section(vec![], vec![]), calls),
            (section(vec![], gone), vec![]),
        ]);
        Ok(())
    }
}
