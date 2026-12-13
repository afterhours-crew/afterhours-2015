// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::event_ai::{Commands, Racers, navigation::Sample};
use nfs_world::replication::{Initial, Update, players::ai::GoalChanges};

#[derive(Clone, Debug)]
pub(super) struct Grid {
    pub racers: Racers,
    participants: Vec<u16>,
    /// Every racer participant of the grid, released or not (the left
    /// event's teardown waits for all of them).
    pub(super) all: Vec<u16>,
    route: Option<nfs_world::race_pacing::Route>,
    next_positions: u64,
    pub(super) positions: BTreeMap<u16, u16>,
    pub outros: BTreeMap<u16, u64>,
    pub deadlines: BTreeMap<u16, f64>,
    /// Racers that left a restarted event: car and actor gone, participant
    /// kept until the game mode's deletion (participant, slot key).
    pub(super) departed: Vec<(u16, u64)>,
    /// Each active racer's remaining route distance in millimetres at the
    /// last measurement (`Navigation::measure`), which a touge's score logic
    /// reads as its road position (`tougescorechannel` property 635200989;
    /// inferred from the grounding, not traced).
    pub(super) remaining: BTreeMap<u16, i32>,
}

/// The game-mode calls of one racer leaving a mode that a Restart or an
/// abandon ends, in production order: Waypoints m1, Positions m0 with its
/// last published position and inactive, DnfState m0/m1, Final m0, root m3;
/// then Final m1, Main m0, root m4 (E994: 5/5 rivals at the Restart, rows
/// 7001-7016, and at the abandon, rows 10008-10026; E1023: 25/25 rivals by
/// target and method). A Restart puts the racer's STARTUP Alive leave and
/// reset-volume leave between the two parts. States the mode does not
/// author are skipped.
pub(super) fn rival_departure_calls(
    content: &event_logic::Content,
    world: &nfs_world::replication::state::World,
    game_mode: u16,
    participant: u16,
    position: u16,
) -> Result<(Vec<HostRpc>, Vec<HostRpc>), replication::Error> {
    let p = Some(participant);
    let part = |calls: &[(Gm, u32, Arguments)]| -> Result<Vec<HostRpc>, replication::Error> {
        let mut out = Vec::with_capacity(calls.len());
        for &(state, method, arguments) in calls {
            out.extend(
                content
                    .optional_state_call(world, game_mode, state, method, p, arguments)?
                    .map(HostRpc::GameMode),
            );
        }
        Ok(out)
    };
    Ok((
        part(&[
            (Gm::Waypoints, 1, Arguments::None),
            (
                Gm::Positions,
                0,
                Arguments::EventPosition {
                    position: position.into(),
                    active: false,
                },
            ),
            (Gm::DnfState, 0, Arguments::None),
            (Gm::DnfState, 1, Arguments::None),
            (Gm::Final, 0, Arguments::None),
            (Gm::Root, 3, Arguments::None),
        ])?,
        part(&[
            (Gm::Final, 1, Arguments::None),
            (Gm::Main, 0, Arguments::None),
            (Gm::Root, 4, Arguments::None),
        ])?,
    ))
}

impl Grid {
    /// The last race position published for `participant` (E994: a
    /// departure carries it, 12/12; E1023: the last value before the
    /// participant's own departure, 30/30). The race start publishes 0
    /// for every racer; a racer with no published value takes that.
    pub(super) fn published_position(&self, participant: u16) -> u16 {
        self.positions.get(&participant).copied().unwrap_or(0)
    }
    /// Whether a racer is still in the game mode: neither its completion
    /// nor its DNF has removed it (root `m3`) yet.
    pub(super) fn racing(&self) -> bool {
        !self.participants.is_empty()
    }
}

/// A human racing without opponents is the group's only member at 0.5
/// (E1288: bits 0x3F000000 in the official 0-opponent time trials 027 and 020,
/// and the human's entry in every official group with opponents checked).
pub(super) const LONE_HUMAN_PACING: f32 = 0.5;
/// The pacing group's refresh cadence (E1280; E1288 TT020: every 2.0-2.1 s).
const PACING_REFRESH_MS: u64 = 2001;

pub(super) fn goals(values: Vec<Initial>) -> Result<Vec<(Initial, Update)>, replication::Error> {
    values
        .into_iter()
        .map(|initial| {
            let update = match &initial {
                Initial::GotoWaypointGoal(g) if !g.progress_updates => {
                    Update::GotoWaypointGoal(replication::goto_waypoint::Update::NoProgress)
                }
                Initial::SpeedLimitGoal(_) => Update::SpeedLimitGoal,
                Initial::WanderGoal(_) => Update::WanderGoal,
                Initial::ScriptedInputGoal(_) => Update::ScriptedInputGoal,
                _ => return Err(replication::Error::TypeMismatch),
            };
            Ok((initial, update))
        })
        .collect()
}

pub(super) fn append(out: &mut Out, changes: GoalChanges) {
    out.records.extend(changes.records);
    out.deleted.extend(changes.deleted);
}

/// The opponents' intro goals and spawn calls as entries the session
/// admits: the goals of as many opponents as one frame holds per section,
/// the calls with the last section (split over call-only entries after it
/// when they do not fit, `admitted_entries`).
pub(super) fn intro_entries(
    changes: Vec<GoalChanges>,
    calls: Vec<HostRpc>,
) -> Result<Vec<(Section, Vec<HostRpc>)>, replication::Error> {
    let mut full = Vec::new();
    let (mut records, mut deleted) = (Vec::new(), Vec::new());
    for change in changes {
        let mut more = records.clone();
        more.extend(change.records.iter().cloned());
        let mut gone = deleted.clone();
        gone.extend(change.deleted.iter().copied());
        if !records.is_empty()
            && !crate::net::players::entry_admitted(&packed(more.clone(), gone.clone()), &[])
        {
            full.push((
                packed(std::mem::take(&mut records), std::mem::take(&mut deleted)),
                Vec::new(),
            ));
            records = change.records;
            deleted = change.deleted;
        } else {
            records = more;
            deleted = gone;
        }
    }
    if records.is_empty() && deleted.is_empty() && calls.is_empty() {
        return Ok(full);
    }
    full.extend(crate::net::players::admitted_entries(
        packed(records, deleted),
        calls,
    )?);
    Ok(full)
}

impl State {
    /// The racers of the events still running (their grids' members; a
    /// left event's outro racers are in `teardowns`, not here).
    pub(in crate::net::players) fn running_racers(
        &self,
    ) -> impl Iterator<Item = &crate::event_ai::Member> + '_ {
        self.entries
            .values()
            .filter_map(|e| e.race.as_ref()?.ai.as_ref())
            .flat_map(|grid| &grid.racers.members)
    }

    /// Event cars remain racers in the location service throughout the intro,
    /// race and outro. Adoption removes a member here as it enters the roaming
    /// population, so the two sources never publish the same participant twice.
    pub(in crate::net::players) fn locations(
        &self,
        players: &Players,
        persona: u64,
    ) -> Result<Vec<crate::rival_content::population::Location>, replication::Error> {
        self.entries
            .values()
            .filter_map(|e| e.race.as_ref()?.ai.as_ref())
            .flat_map(|grid| &grid.racers.members)
            .chain(self.teardown_members())
            .map(|member| {
                let key = member.selection.car_key;
                if players.ai_ids(HOST_SELECTOR as u8, persona, key) != Some(member.ids) {
                    return Err(replication::Error::UnknownObject);
                }
                Ok((
                    member.ids.participant,
                    players
                        .ai_vehicle_physics(HOST_SELECTOR as u8, persona, key)?
                        .decode([0.; 3])?
                        .position,
                ))
            })
            .collect()
    }

    pub(in crate::net::players) fn preserved(&self, players: &Players, persona: u64) -> Vec<u16> {
        self.entries
            .values()
            .filter_map(|e| e.race.as_ref()?.ai.as_ref())
            .flat_map(|g| g.participants.iter().copied())
            .filter(|&p| players.owns_ai_participant(HOST_SELECTOR as u8, persona, p))
            .collect()
    }
    pub(in crate::net::players) fn delegated(
        &self,
        players: &Players,
        persona: u64,
    ) -> BTreeMap<u16, u64> {
        self.entries
            .values()
            .filter_map(|e| e.race.as_ref()?.ai.as_ref())
            .flat_map(|grid| &grid.racers.members)
            .chain(self.teardown_members())
            .filter_map(|member| {
                let key = member.selection.car_key;
                (players.ai_ids(HOST_SELECTOR as u8, persona, key) == Some(member.ids))
                    .then_some((member.ids.vehicle, key))
            })
            .collect()
    }
}

impl PlayerListener {
    pub(super) fn event_grid(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        out: &mut Out,
    ) -> Result<Option<Grid>, replication::Error> {
        let Some(ai) = content.ai() else {
            return Ok(None);
        };
        // Missing prepared navigation cannot silently degrade an authored grid.
        content
            .navigation()
            .ok_or(replication::Error::Unsupported)?;
        self.rival_population
            .as_ref()
            .ok_or(replication::Error::Unsupported)?;
        let registry = match out.registrations.as_mut() {
            Some(registry) => registry,
            None => out.registrations.insert(
                self.population
                    .as_ref()
                    .ok_or(replication::Error::Unsupported)?
                    .registrations()
                    .clone(),
            ),
        };
        let selection = state.ai_cursor.select(ai)?;
        let created = ai.create(
            players,
            registry,
            HOST_SELECTOR as u8,
            self.persona,
            &selection,
        )?;
        out.records.extend(created.records);
        out.messages.extend(created.messages);
        // These calls must follow every creation section, including the cars.
        out.rpcs.extend(created.calls);
        let participants: Vec<u16> = created
            .racers
            .members
            .iter()
            .map(|m| m.ids.participant)
            .collect();
        Ok(Some(Grid {
            all: participants.clone(),
            participants,
            racers: created.racers,
            route: None,
            next_positions: u64::MAX,
            positions: BTreeMap::new(),
            outros: BTreeMap::new(),
            deadlines: BTreeMap::new(),
            departed: Vec::new(),
            remaining: BTreeMap::new(),
        }))
    }

    /// The opponents' intro: their spawn calls on the game mode and their
    /// intro goals, as entries that leave together after the driver's start
    /// output (proposal `opponent-intro-goals-follow-their-cars`, OBSERVED in
    /// 15 official intros with AI opponents, mro-easy and E1026: the
    /// opponents' goals in one row after the driver's goal and after the
    /// last opponent car, with the spawn calls, e.g. mro-easy drift trial
    /// 023 goal 1756 and `s0 m2` .. `s61 m0` at 363.443, E1026 race 649 ten
    /// goals and `s0 m2`/`s51 m0` at 102.189). Each entry waits for every
    /// earlier call (`outbound`), so the goals never lead their calls. The
    /// goals are assigned only while the intro runs; a race already past it
    /// keeps its route goals.
    pub(super) fn event_ai_intro(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        race: &mut Race,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let Some(grid) = &race.ai else {
            return Ok(());
        };
        // A race intro drives to its waypoint; the drift intro holds every
        // participant with its first scripted input (official drift trial 023:
        // the opponent's Actor 1747 gets goal 1756, later 1758).
        let intro = goals(match content.intro_goals()? {
            Some(goto) => goto,
            None => vec![event_logic::Content::scripted_goal(
                &content
                    .intro_scripted()?
                    .ok_or(replication::Error::Unsupported)?
                    .first,
            )?],
        })?;
        let assign = race.phase == Phase::Intro;
        let spawner = content.spawner(content.intro_sequence())?;
        let mut calls = Vec::new();
        let mut changes = Vec::new();
        for member in &grid.racers.members {
            let p = Some(member.ids.participant);
            for (state, method) in [
                (Gm::Root, 2),
                (Gm::WaitForAi, 0),
                (Gm::WaitForAi, 1),
                (Gm::AiSpawned, 0),
                (Gm::AiSpawned, 1),
            ] {
                calls.push(HostRpc::GameMode(content.state_call(
                    players.objects(),
                    race.game_mode,
                    state,
                    method,
                    p,
                    Arguments::None,
                )?));
            }
            calls.push(HostRpc::GameMode(content.field_call(
                players.objects(),
                race.game_mode,
                spawner,
                0,
                p,
            )?));
            if assign {
                changes.push(players.replace_ai_goals(
                    HOST_SELECTOR as u8,
                    self.persona,
                    member.selection.car_key,
                    intro.clone(),
                    None,
                )?);
            }
        }
        out.entries.extend(intro_entries(changes, calls)?);
        Ok(())
    }

    /// The opponents switch their scripted input on their own clock, from
    /// their own first goal (official drift trial 023: the opponent's goal
    /// 1758 replaces 1756 at 369.541, 6.10 s after its creation, 1.30 s
    /// after the driver's switch).
    pub(super) fn event_ai_intro_switch(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        race: &Race,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let Some(grid) = &race.ai else {
            return Ok(());
        };
        if race.phase != Phase::Intro {
            return Ok(());
        }
        let Some(switch) = content.intro_scripted()?.and_then(|s| s.switch.as_ref()) else {
            return Ok(());
        };
        let goal = event_logic::Content::scripted_goal(&switch.controls)?;
        for member in &grid.racers.members {
            append(
                out,
                players.replace_ai_goals(
                    HOST_SELECTOR as u8,
                    self.persona,
                    member.selection.car_key,
                    goals(vec![goal.clone()])?,
                    None,
                )?,
            );
        }
        Ok(())
    }

    /// The countdown frame's route commands (E1288 R6): the human's route goal
    /// and the pacing group, for every event. With opponents the group holds
    /// the human and the grid with measured pacing values and the opponents
    /// get their route goals; without, the human alone at 0.5 (official
    /// 0-opponent time trials 027 and 020). The human's Actor was released
    /// from the intro's goals before, so it keeps manual control.
    pub(super) fn event_route_start(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        participant: u16,
        race: &mut Race,
        now_ms: u64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let (Initial::GotoWaypointGoal(goal), _) = content.race_goal()? else {
            return Err(replication::Error::TypeMismatch);
        };
        let Some(grid) = &mut race.ai else {
            // The lone human's route has no traced client effect (E1288 §8
            // L1: no AI behaviour reads a human Actor's goals while its
            // control flag is clear). A refusal keeps the event and is logged.
            match Commands::start_player(
                players,
                HOST_SELECTOR as u8,
                self.persona,
                participant,
                goal,
                LONE_HUMAN_PACING,
            ) {
                Ok((commands, changes)) => {
                    append(out, changes);
                    tracing::info!(
                        target: "nfs_server::event_ai::pacing",
                        event_id = race.event_id,
                        human = participant,
                        tick_ms = now_ms,
                        group = ?commands.pacing(),
                        members = ?commands.members(),
                        values = ?[LONE_HUMAN_PACING],
                        "ai pacing group created"
                    );
                    race.route = Some(commands);
                    race.next_pacing = now_ms.saturating_add(PACING_REFRESH_MS);
                }
                Err(error) => tracing::warn!(
                    participant,
                    ?error,
                    producer = "event route",
                    reason = "the human's route goal and pacing group were refused",
                    "owned event route not started; the race runs without it"
                ),
            }
            return Ok(());
        };
        let navigation = content.navigation().ok_or(replication::Error::Shape)?;
        let position = players
            .vehicle_physics(HOST_SELECTOR as u8, self.persona, race.car)?
            .decode([0.; 3])?
            .position;
        let route = navigation.start(position)?;
        let samples = samples(
            content,
            players,
            participant,
            race.car,
            &grid.racers,
            None,
            self.persona,
        )?;
        let measured = navigation.measure(
            &route,
            race.progress.as_ref().ok_or(replication::Error::Shape)?,
            &samples,
            Some(participant),
        )?;
        let (commands, changes) = Commands::start(
            players,
            HOST_SELECTOR as u8,
            self.persona,
            participant,
            &grid.racers,
            goal,
            &measured.skills,
        )?;
        append(out, changes);
        // One bounded line per group creation (at most 12 members): the next
        // recorded live run can be judged from the log (E1280).
        tracing::info!(
            target: "nfs_server::event_ai::pacing",
            event_id = race.event_id,
            human = participant,
            tick_ms = now_ms,
            group = ?commands.pacing(),
            members = ?commands.members(),
            values = ?measured.skills,
            target_differences_m = ?measured.differences,
            location_misses = ?measured.misses,
            "ai pacing group created"
        );
        race.route = Some(commands);
        grid.route = Some(route);
        race.next_pacing = now_ms.saturating_add(PACING_REFRESH_MS);
        Ok(())
    }

    /// The race begins: the opponents' racing deadlines and position cadence.
    pub(super) fn event_ai_start(
        &self,
        content: &event_logic::Content,
        race: &mut Race,
        now_ms: u64,
    ) -> Result<(), replication::Error> {
        let Some(grid) = &mut race.ai else {
            return Ok(());
        };
        // Score- and time-based modes have no race-position collector.
        grid.next_positions = if content.has_state(Gm::Positions) {
            now_ms
        } else {
            u64::MAX
        };
        let deadline = race.deadline.ok_or(replication::Error::Shape)?;
        grid.deadlines = grid
            .racers
            .members
            .iter()
            .map(|m| (m.ids.participant, deadline))
            .collect();
        Ok(())
    }

    pub(super) fn event_ai_countdown(
        &self,
        content: &event_logic::Content,
        players: &Players,
        race: &Race,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let Some(grid) = &race.ai else {
            return Ok(());
        };
        // A drag's opponent leaves its start-countdown state and its lane
        // filter goes (outlaw-drag 001 1091.287: s131 m1, s3 m0, s126 m1).
        let drag = content
            .drag_states()
            .zip(race.drag.as_ref().and_then(|r| r.zone));
        let intro = match drag {
            Some((states, _)) => states.lanes.ai_start,
            None => content.spawner(content.intro_sequence())?,
        };
        for member in &grid.racers.members {
            let p = Some(member.ids.participant);
            out.rpcs.push(HostRpc::GameMode(content.field_call(
                players.objects(),
                race.game_mode,
                intro,
                1,
                p,
            )?));
            out.rpcs.push(HostRpc::GameMode(content.state_call(
                players.objects(),
                race.game_mode,
                Gm::Countdown,
                0,
                p,
                Arguments::None,
            )?));
            if let Some((states, zone)) = drag {
                out.rpcs.push(HostRpc::GameMode(content.field_call(
                    players.objects(),
                    race.game_mode,
                    states.lanes.filters[1 - zone],
                    1,
                    p,
                )?));
            }
        }
        Ok(())
    }

    pub(super) fn event_ai_racing_calls(
        &self,
        content: &event_logic::Content,
        players: &Players,
        race: &Race,
        deadline: f64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let Some(grid) = &race.ai else {
            return Ok(());
        };
        for member in &grid.racers.members {
            let p = Some(member.ids.participant);
            for (state, method, arguments) in [
                (Gm::Countdown, 1, Arguments::None),
                (Gm::Waypoints, 0, Arguments::None),
                (
                    Gm::Positions,
                    0,
                    Arguments::EventPosition {
                        position: 0,
                        active: true,
                    },
                ),
                (Gm::Dnf, 0, Arguments::time(deadline)),
            ] {
                out.rpcs.extend(
                    content
                        .optional_state_call(
                            players.objects(),
                            race.game_mode,
                            state,
                            method,
                            p,
                            arguments,
                        )?
                        .map(HostRpc::GameMode),
                );
            }
            out.rpcs.push(HostRpc::GameMode(
                content.state_call(
                    players.objects(),
                    race.game_mode,
                    Gm::Waypoints,
                    3,
                    p,
                    Arguments::Word(
                        content
                            .ai()
                            .ok_or(replication::Error::Shape)?
                            .car_id(member.selection.persona)?,
                    ),
                )?,
            ));
        }
        Ok(())
    }

    pub(super) fn event_ai_tick(
        &self,
        catalog: &Catalog,
        players: &mut Players,
        state: &mut State,
        now_ms: u64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        for (&human, entry) in &mut state.entries {
            let Some(race) = entry.race.as_mut() else {
                continue;
            };
            let content = catalog
                .get(race.event_id)
                .ok_or(replication::Error::UnknownObject)?;
            let Some(grid) = &mut race.ai else {
                // A lone human's group is refreshed with its unchanged entry
                // while it races (E1288 TT020: until the finish).
                if let Some(route) = &race.route
                    && race.phase == Phase::Racing
                    && race.exit.is_none()
                    && race.finish.is_none()
                    && !route.members().is_empty()
                    && now_ms >= race.next_pacing
                {
                    out.records.push(route.refresh(players)?);
                    race.next_pacing = now_ms.saturating_add(PACING_REFRESH_MS);
                }
                continue;
            };
            if !matches!(
                race.exit,
                Some(Exit::Restart | Exit::Abandon | Exit::TimedOut)
            ) {
                let now = self
                    .event_seconds(now_ms)
                    .ok_or(replication::Error::Shape)?;
                let expired: Vec<_> = grid
                    .deadlines
                    .iter()
                    .filter(|(_, deadline)| now >= **deadline)
                    .map(|(&participant, _)| participant)
                    .collect();
                for participant in expired {
                    let progress = race.progress.as_mut().ok_or(replication::Error::Shape)?;
                    let last = progress
                        .participant(participant)
                        .ok_or(replication::Error::Shape)?;
                    let (next_gate, lap, crossings) = (last.next, last.lap, last.passed);
                    let last_gate = crossings.checked_sub(1).map(|count| {
                        usize::from(count) % content.event().game_mode.checkpoints.len()
                    });
                    let last_crossing_seconds = progress
                        .crossing_seconds(participant)
                        .filter(|_| crossings > 0);
                    let goal = race
                        .route
                        .as_ref()
                        .and_then(|r| r.waypoint_goal(participant));
                    if !progress.withdraw(participant) {
                        return Err(replication::Error::Shape);
                    }
                    append(
                        out,
                        race.route
                            .as_mut()
                            .ok_or(replication::Error::Shape)?
                            .withdraw(players, participant)?,
                    );
                    out.rpcs.extend(
                        content
                            .optional_state_call(
                                players.objects(),
                                race.game_mode,
                                Gm::Positions,
                                0,
                                Some(participant),
                                Arguments::EventPosition {
                                    position: 0,
                                    active: false,
                                },
                            )?
                            .map(HostRpc::GameMode),
                    );
                    for (state, method) in [
                        (Gm::Dnf, 1),
                        (Gm::Waypoints, 1),
                        (Gm::DnfState, 0),
                        (Gm::DnfState, 1),
                        (Gm::Final, 0),
                        (Gm::Root, 3),
                    ] {
                        out.rpcs.extend(
                            content
                                .optional_state_call(
                                    players.objects(),
                                    race.game_mode,
                                    state,
                                    method,
                                    Some(participant),
                                    Arguments::None,
                                )?
                                .map(HostRpc::GameMode),
                        );
                    }
                    let index = grid
                        .racers
                        .members
                        .iter()
                        .position(|m| m.ids.participant == participant)
                        .ok_or(replication::Error::Shape)?;
                    out.rival_timeouts.push(diagnostics::RivalTimedOut {
                        event_id: race.event_id,
                        participant: human,
                        racer: participant,
                        car: grid.racers.members[index].ids.vehicle,
                        goal,
                        next_gate,
                        lap,
                        crossings,
                        last_gate,
                        last_crossing_seconds,
                        deadline: grid.deadlines[&participant],
                        host_seconds: now,
                    });
                    self.event_ai_adopt(players, &mut grid.racers, index, out)?;
                    grid.participants.retain(|&p| p != participant);
                    grid.deadlines.remove(&participant);
                }
                let completed: Vec<_> = grid
                    .outros
                    .iter()
                    .filter(|(_, due)| **due <= now_ms)
                    .map(|(&participant, _)| participant)
                    .collect();
                for participant in completed {
                    // Final-state entry releases this participant, which invokes
                    // the authored individual-completion handoff. The human's
                    // race and the other opponents continue independently.
                    out.rpcs.push(HostRpc::GameMode(content.field_call(
                        players.objects(),
                        race.game_mode,
                        content.spawner(names::OUTRO_SEQUENCE)?,
                        1,
                        Some(participant),
                    )?));
                    for (state, method) in [
                        (Gm::ResultReporting, 0),
                        (Gm::ResultReporting, 1),
                        (Gm::Final, 0),
                        (Gm::Root, 3),
                    ] {
                        out.rpcs.extend(
                            content
                                .optional_state_call(
                                    players.objects(),
                                    race.game_mode,
                                    state,
                                    method,
                                    Some(participant),
                                    Arguments::None,
                                )?
                                .map(HostRpc::GameMode),
                        );
                    }
                    let index = grid
                        .racers
                        .members
                        .iter()
                        .position(|m| m.ids.participant == participant)
                        .ok_or(replication::Error::Shape)?;
                    self.event_ai_adopt(players, &mut grid.racers, index, out)?;
                    grid.participants.retain(|&p| p != participant);
                    grid.outros.remove(&participant);
                }
            }
            let Some(commands) = &race.route else {
                continue;
            };
            if commands.members().is_empty()
                || matches!(race.phase, Phase::Intro | Phase::Countdown)
                || (now_ms < race.next_pacing
                    && now_ms < grid.next_positions
                    && !content.family().holds_at_line())
                || matches!(
                    race.exit,
                    Some(Exit::Restart | Exit::Abandon | Exit::TimedOut)
                )
            {
                continue;
            }
            let progress = race.progress.as_ref().ok_or(replication::Error::Shape)?;
            // The held driver retains their race progress. Until their route
            // returns, only the remaining pacing members can be ranked together.
            let mut available;
            let progress = if commands.driver_is_arrested() {
                available = progress.clone();
                available.withdraw(human);
                &available
            } else {
                progress
            };
            let samples = samples(
                content,
                players,
                human,
                race.car,
                &grid.racers,
                Some(commands.members()),
                self.persona,
            )?;
            let reference = commands.members().contains(&human).then_some(human);
            let measured = content
                .navigation()
                .ok_or(replication::Error::Shape)?
                .measure(
                    grid.route.as_ref().ok_or(replication::Error::Shape)?,
                    progress,
                    &samples,
                    reference,
                )?;
            // A touge's score logics read the road order every tick.
            grid.remaining = measured.remaining.iter().copied().collect();
            if now_ms >= race.next_pacing {
                out.records
                    .extend(commands.pace(players, &measured.skills)?);
                // Rate-limited to the refresh cadence (2001 ms) per race.
                tracing::info!(
                    target: "nfs_server::event_ai::pacing",
                    event_id = race.event_id,
                    human,
                    tick_ms = now_ms,
                    group = ?commands.pacing(),
                    members = ?commands.members(),
                    values = ?measured.skills,
                    target_differences_m = ?measured.differences,
                    location_misses = ?measured.misses,
                    "ai pacing group refreshed"
                );
                race.next_pacing = now_ms.saturating_add(PACING_REFRESH_MS);
            }
            if now_ms >= grid.next_positions && content.has_state(Gm::Positions) {
                for (participant, position) in progress.positions(&measured.remaining)? {
                    // Results retain finish order, but the presentation collector
                    // contains only racers still participating. A later tick must
                    // never undo the removal sent by the finish transition.
                    if progress
                        .participant(participant)
                        .is_none_or(|p| p.finished.is_some())
                    {
                        continue;
                    }
                    if grid.positions.insert(participant, position) == Some(position) {
                        continue;
                    }
                    out.rpcs.extend(
                        content
                            .optional_state_call(
                                players.objects(),
                                race.game_mode,
                                Gm::Positions,
                                0,
                                Some(participant),
                                Arguments::EventPosition {
                                    position: position.into(),
                                    active: true,
                                },
                            )?
                            .map(HostRpc::GameMode),
                    );
                    if participant == human {
                        out.rpcs.extend(
                            content
                                .optional_state_call(
                                    players.objects(),
                                    race.game_mode,
                                    Gm::LocalPosition,
                                    0,
                                    None,
                                    Arguments::Word(position.into()),
                                )?
                                .map(HostRpc::GameMode),
                        );
                    }
                }
                grid.next_positions = now_ms.saturating_add(
                    (content
                        .event()
                        .game_mode
                        .standings_interval
                        .ok_or(replication::Error::Shape)?
                        * 1000.)
                        .round() as u64,
                );
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn event_ai_finish(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        race: &mut Race,
        participant: u16,
        position: u16,
        now_ms: u64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        // A touge racer waiting in the holding state leaves it instead of
        // Waypoints (official MRO and drift-prestige touge ends: s84 m1 then
        // the outro's s14 m0).
        let held = race.holding.as_ref().is_some_and(|h| h.held(participant));
        let grid = race.ai.as_mut().ok_or(replication::Error::Shape)?;
        grid.deadlines.remove(&participant);
        let member = grid
            .racers
            .members
            .iter()
            .find(|m| m.ids.participant == participant)
            .ok_or(replication::Error::UnknownObject)?;
        let p = Some(participant);
        for (state, method, arguments) in [
            (
                if held { Gm::Holding } else { Gm::Waypoints },
                1,
                Arguments::None,
            ),
            (
                Gm::Positions,
                0,
                Arguments::EventPosition {
                    position: position.into(),
                    active: false,
                },
            ),
            (Gm::Finish, 0, Arguments::None),
            (Gm::Finish, 1, Arguments::None),
        ] {
            out.rpcs.extend(
                content
                    .optional_state_call(
                        players.objects(),
                        race.game_mode,
                        state,
                        method,
                        p,
                        arguments,
                    )?
                    .map(HostRpc::GameMode),
            );
        }
        out.rpcs.push(HostRpc::GameMode(content.field_call(
            players.objects(),
            race.game_mode,
            content.spawner(names::OUTRO_SEQUENCE)?,
            0,
            p,
        )?));
        append(
            out,
            players.replace_ai_goals(
                HOST_SELECTOR as u8,
                self.persona,
                member.selection.car_key,
                goals(content.outro_goals()?)?,
                None,
            )?,
        );
        let timeout = content
            .sequence(names::OUTRO_SEQUENCE)?
            .wander
            .ok_or(replication::Error::Shape)?
            .timeout;
        grid.outros.insert(
            participant,
            now_ms.saturating_add((f64::from(timeout) * 1000.) as u64),
        );
        Ok(())
    }

    pub(super) fn event_ai_adopt(
        &self,
        players: &mut Players,
        racers: &mut Racers,
        index: usize,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let member = *racers.members.get(index).ok_or(replication::Error::Bound)?;
        let rivals = match out.rivals.as_mut() {
            Some(rivals) => rivals,
            None => out.rivals.insert(
                self.rival_population
                    .clone()
                    .ok_or(replication::Error::Unsupported)?,
            ),
        };
        let changes = rivals.adopt(
            players,
            HOST_SELECTOR as u8,
            self.persona,
            member,
            &mut racers.authority,
        )?;
        append(out, changes);
        racers.members.remove(index);
        Ok(())
    }

    /// The racers when the human's mode ends early. A Restart and an abandon
    /// first send each racer's departure calls (`rival_departure_calls`).
    /// A Restart then removes the racers: each leaves the live state and
    /// the reset volumes between its two parts of calls, and its car and
    /// actor go in this pass, while its participant stays until the game
    /// mode's deletion (E994: actors in the choice frame 7001, cars one host
    /// frame later 7005, participants after the mode's deletion 7030; E1023:
    /// in the mode's frame, 4/4). An abandon keeps them: they join the
    /// roaming population as before (E994 abandon: participants alive until
    /// culled, 208.987-216.189 s). Other exits (leaving free roam, the DNF
    /// deadline) only adopt them: no departure calls were observed there.
    pub(super) fn event_ai_stop(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        race: &mut Race,
        exit: Option<Exit>,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        // The route goes first: the human's goal and the group are released
        // whether or not the event has opponents.
        if let Some(mut route) = race.route.take() {
            append(out, route.clear(players)?);
        }
        let game_mode = race.game_mode;
        let Some(grid) = &mut race.ai else {
            return Ok(());
        };
        if matches!(exit, Some(Exit::Restart | Exit::Abandon)) {
            for member in grid.racers.members.clone() {
                let participant = member.ids.participant;
                let (first, second) = rival_departure_calls(
                    content,
                    players.objects(),
                    game_mode,
                    participant,
                    grid.published_position(participant),
                )?;
                out.rpcs.extend(first);
                if exit == Some(Exit::Restart) {
                    let removed = players.retire_ai_vehicle(
                        HOST_SELECTOR as u8,
                        self.persona,
                        member.selection.slot_key,
                    )?;
                    out.rpcs
                        .extend(removed.leave.into_iter().map(HostRpc::Participant));
                    out.rpcs
                        .extend(removed.untracked.into_iter().map(HostRpc::WorldActivation));
                    out.records.extend(removed.records);
                    out.deleted.extend(removed.deleted);
                    grid.racers.authority.remove_group(member.selection.car_key);
                    if grid.departed.len() >= nfs_world::race_pacing::MAX_OPPONENTS {
                        return Err(replication::Error::Bound);
                    }
                    grid.departed.push((participant, member.selection.slot_key));
                }
                out.rpcs.extend(second);
            }
            if exit == Some(Exit::Restart) {
                grid.racers.members.clear();
            }
        }
        while !grid.racers.members.is_empty() {
            self.event_ai_adopt(players, &mut grid.racers, 0, out)?;
        }
        grid.outros.clear();
        grid.deadlines.clear();
        Ok(())
    }

    /// Delete the participants of racers that left a restarted event
    /// (`event_ai_stop`), in the game mode's deletion.
    pub(super) fn event_ai_departed(
        &self,
        players: &mut Players,
        race: &mut Race,
    ) -> Result<Vec<u16>, replication::Error> {
        let Some(grid) = &mut race.ai else {
            return Ok(Vec::new());
        };
        let mut deleted = Vec::new();
        for (_, slot) in std::mem::take(&mut grid.departed) {
            let removed = players.remove_ai_slot(HOST_SELECTOR as u8, self.persona, slot)?;
            deleted.extend(removed.deleted);
        }
        Ok(deleted)
    }
}

fn samples(
    content: &event_logic::Content,
    players: &Players,
    human: u16,
    car: u16,
    racers: &Racers,
    active: Option<&[u16]>,
    persona: u64,
) -> Result<Vec<Sample>, replication::Error> {
    let include = |p| active.is_none_or(|ids| ids.contains(&p));
    let mut samples = Vec::new();
    if include(human) {
        samples.push(Sample {
            participant: human,
            position: players
                .vehicle_physics(HOST_SELECTOR as u8, persona, car)?
                .decode([0.; 3])?
                .position,
            base_skill: 0.5,
        });
    }
    for member in &racers.members {
        if include(member.ids.participant) {
            samples.push(Sample {
                participant: member.ids.participant,
                position: players
                    .ai_vehicle_physics(HOST_SELECTOR as u8, persona, member.selection.car_key)?
                    .decode([0.; 3])?
                    .position,
                base_skill: content
                    .ai()
                    .ok_or(replication::Error::Shape)?
                    .roster()
                    .pacing_skills[member.selection.persona]
                    .ok_or(replication::Error::Shape)?,
            });
        }
    }
    Ok(samples)
}
