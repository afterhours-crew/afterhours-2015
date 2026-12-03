// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Narrative-location video missions (issue #409): StyleFMV01/02,
//! OutlawFMV01/02, Crew02FMV, SpeedFMV01 and the rest of the main
//! progression's `fmvmission` instances, as installed content defines them
//! (`nfs_content::narrative`). Official order, Manu Easy StyleFMV01
//! (36.295-125.181 s) and OutlawFMV01 (345.498-461.084 s), with the MRO
//! StyleFMV02/Crew02FMV and Spike speed cycles as transfer cases:
//!
//! 1. Enable: while a mission at the location is `Enabled` (its chapter
//!    SyncedBool: invitation read and objective active) the participant has
//!    the location's trigger logic (`narrativelocationtriggerblueprint`,
//!    sub-ID = the spawner's bus) and the location's map-marker
//!    notification is true (`s18 m0` @narrativelocations, the location's
//!    `BoolPropertyClientNotification`; m0 true, m1 false). Created in the
//!    pass after the read (E1026 973.043 -> 973.196 s, Manu 345.310 ->
//!    345.498 s, MRO +89/+98 ms).
//! 2. Prompt: the trigger's server `CompareBool` on the location's volume
//!    set fires `[4,6]` (prompt Send + debug) on entering and `[5,7]`
//!    (Cancel + debug) otherwise, one pass after the creation (345.690 s)
//!    and again on every membership change (99.389 s, 114.481 s).
//! 3. Accept: the client's EventSync 1793430 on the trigger starts the one
//!    enabled mission there: Alive leave (`s1 m1`), the intro sequence and
//!    IntroState enter (`s54`), handled by `crate::prologue::movies` and the
//!    lifecycle's `narrative_movie_begin`.
//! 4. Video: after the host's intro stop and the client's completion,
//!    IntroState leave, FMV state enter and the movie (`s54 m1`, `s55 m0`,
//!    `s55 m2`); `s55 m2`'s argument is the mission's registry video (all
//!    five official arguments match, `nfs_content::narrative` tests).
//! 5. Skip/finish: the client sends VideoSkipped 11885939 and VideoFinished
//!    3015651 together in every decoded cycle (5 of 5), to every enabled
//!    trigger of the participant (Spike r29720: two ghosts). Only the
//!    trigger whose own accept opened its gates passes them (EventSplitter
//!    -> EventGate #6/#7); on any other they are inert. VideoSkipped fires
//!    the mission's `OnSkipVideo` telemetry row on the main progression root
//!    (style01 ent 2 [38] player 7, 122.981 s); VideoFinished completes the
//!    objective (`MissionComplete`), which drops the mission's `Enabled`:
//!    the trigger is deleted and the marker goes false in that frame.
//! 6. Outro: the client's FMV acknowledgement (`s55 m3`) leaves the FMV
//!    state, enters OutroState and creates the outro sequence; its
//!    completion leaves OutroState and enters Alive (`s56 m1`, `s1 m0`).
//!
//! Not modelled (recorded): the marker's initial false at session load
//! before the true (Manu 38.796/39.591 s) and its 5-bit alignment tail
//! (`01011` at completion, ours zero); the IntroState enter one frame after
//! the accept (official 114.181 s, after the client's sequence `s3 m0`);
//! the delays the completion starts (other chapters' timers).
use crate::prologue::movies;
use nfs_content::narrative::Catalog;
use nfs_protocol::world::BitSpan;
use nfs_world::{
    logic::{EntityRef, Events, Fire},
    participants::{Endpoint, HostRpc},
    replication::{Error, Record, entity::creation, players::Players},
    sequences::{Completed, Owner},
};
use std::collections::{BTreeMap, BTreeSet};

/// Bound on concurrently playing narrative movies.
const MAX_PLAYING: usize = nfs_world::sequences::MAX_INSTANCES;

#[derive(Clone, Debug)]
pub struct Content {
    pub catalog: Catalog,
    /// One prepared movie per catalog mission (same order).
    movies: Vec<movies::Content>,
    /// The trigger creation codec of each location (same order).
    codecs: Vec<creation::Content>,
}
impl Content {
    pub fn prepare(
        index: &mut nfs_content::assets::AssetIndex,
        parent: creation::Asset,
    ) -> Result<Self, nfs_content::Error> {
        let catalog = index.narrative_catalog()?;
        let mut prepared = Vec::with_capacity(catalog.missions.len());
        for mission in &catalog.missions {
            let location = &catalog.locations[mission.location];
            prepared.push(movies::Content::from_movie(
                index,
                parent,
                nfs_content::prologue::movies::Movie {
                    objective: mission.objective,
                    blueprint: mission.blueprint.clone(),
                    video: mission.video,
                    state: mission.state,
                    before: location.intro.clone(),
                    after: location.outro.clone(),
                },
                // The intros' camera and vehicle tracks are the client's; the
                // host keeps their authored clock (official stops +6.08/+6.20 s
                // for the 6.0 s Diner intro, Manu; +8.2 s to the video for the
                // 8.0 s crew and speed intros, MRO and Spike).
                nfs_content::prologue::sequences::timing::Tracks::ClockOnly,
            )?);
        }
        Self::new(catalog, prepared)
            .map_err(|e| nfs_content::Error::Content(format!("narrative content: {e:?}")))
    }
    pub fn new(catalog: Catalog, prepared: Vec<movies::Content>) -> Result<Self, Error> {
        catalog.validate().map_err(|_| Error::Shape)?;
        if prepared.len() != catalog.missions.len()
            || prepared
                .iter()
                .zip(&catalog.missions)
                .any(|(p, m)| p.data.objective != m.objective || p.data.video != m.video)
        {
            return Err(Error::Shape);
        }
        let codecs = catalog
            .locations
            .iter()
            .map(|l| crate::collectibles::codec(&l.trigger))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            catalog,
            movies: prepared,
            codecs,
        })
    }
    pub fn movie(&self, mission: usize) -> Option<&movies::Content> {
        self.movies.get(mission)
    }
    fn mission_by_objective(&self, objective: u64) -> Option<usize> {
        self.catalog
            .missions
            .iter()
            .position(|m| m.objective == objective)
    }
    /// The participant state endpoint of `state` in the live world.
    pub fn endpoint(players: &Players, state: (u32, usize)) -> Option<(u16, u16)> {
        players.objects().scene_endpoint(state.0, state.1)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Trigger {
    ghost: u16,
    /// The volume membership the prompt rows last reported; `None` until
    /// the pass after the creation evaluates it.
    inside: Option<bool>,
}

#[derive(Clone, Debug)]
struct Playing {
    mission: usize,
    location: usize,
    trigger: u16,
    movie: movies::Active,
    /// VideoFinished passed: the completion is queued.
    finished: bool,
}

/// What one narrative step produced, in official order: records (creations
/// or updates), then deletions, then calls.
#[derive(Clone, Debug, Default)]
pub struct Output {
    pub records: Vec<Record>,
    pub deleted: Vec<u16>,
    pub calls: Vec<HostRpc>,
    pub state_operations: Vec<nfs_world::participants::membership::Operation>,
    /// Objectives whose `MissionComplete` fired.
    pub complete: Vec<u64>,
    /// The intro state of a movie the accept started (lifecycle begin).
    pub begun: Option<Endpoint>,
    /// The outro state of a movie whose outro completed (lifecycle release).
    pub released: Option<Endpoint>,
    /// The FMV phase moved from Before to Playing (the drive's actor retires).
    pub playing: bool,
}

/// Every participant's narrative triggers, markers and running movies.
#[derive(Clone, Debug, Default)]
pub struct Session {
    triggers: BTreeMap<(u16, usize), Trigger>,
    markers: BTreeMap<(u16, usize), bool>,
    playing: BTreeMap<u16, Playing>,
    /// Missions whose `MissionComplete` fired: their gate stays closed while
    /// the completion commit is pending.
    completed: BTreeSet<(u16, u64)>,
}

impl Session {
    pub fn trigger(&self, participant: u16, location: usize) -> Option<u16> {
        self.triggers.get(&(participant, location)).map(|t| t.ghost)
    }
    pub fn playing(&self, participant: u16) -> Option<u64> {
        self.playing.get(&participant).map(|p| p.movie.objective())
    }
    pub fn is_empty(&self) -> bool {
        self.triggers.is_empty() && self.playing.is_empty() && self.markers.is_empty()
    }
    /// Forget a participant that is no longer owned (its ghosts are gone).
    pub fn retain(&mut self, mut owned: impl FnMut(u16) -> bool) {
        self.triggers.retain(|&(p, _), _| owned(p));
        self.markers.retain(|&(p, _), _| owned(p));
        self.playing.retain(|&p, _| owned(p));
        self.completed.retain(|&(p, _)| owned(p));
    }
    /// The sequence ghost a running narrative movie of `participant` owns.
    pub fn sequence(&self, participant: u16) -> Option<u16> {
        self.playing.get(&participant)?.movie.sequence()
    }
    /// Whether `ghost` is a narrative movie's sequence.
    pub fn owns_sequence(&self, ghost: u16) -> Option<u16> {
        self.playing
            .iter()
            .find(|(_, p)| p.movie.sequence() == Some(ghost))
            .map(|(&participant, _)| participant)
    }
    /// The FMV state endpoint of `participant`'s running movie.
    pub fn fmv_state(&self, participant: u16) -> Option<Endpoint> {
        Some(
            self.playing
                .get(&participant)?
                .movie
                .state_bindings()
                .playing,
        )
    }
    pub fn any_due(&self, seconds: f64) -> bool {
        self.playing.values().any(|p| p.movie.due(seconds))
    }

    fn enabled_here(
        &self,
        content: &Content,
        participant: u16,
        location: usize,
        enabled: &BTreeSet<u64>,
    ) -> Vec<usize> {
        content
            .catalog
            .missions
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                m.location == location
                    && enabled.contains(&m.objective)
                    && !self.completed.contains(&(participant, m.objective))
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn marker(
        &mut self,
        players: &Players,
        content: &Content,
        participant: u16,
        location: usize,
        value: bool,
        out: &mut Output,
    ) -> Result<(), Error> {
        let previous = self.markers.get(&(participant, location)).copied();
        // Without a previous value only a true marker is news.
        if previous == Some(value) || (previous.is_none() && !value) {
            return Ok(());
        }
        let (key, serializer) = content.catalog.locations[location].notification;
        let world = players.objects();
        let scene = world.scene(key).ok_or(Error::UnknownObject)?;
        let Some(nfs_world::replication::Initial::SubLevel { fields, .. }) =
            world.get(scene).map(|o| &o.initial)
        else {
            return Err(Error::TypeMismatch);
        };
        let rpc = fields
            .get(serializer)
            .and_then(nfs_world::replication::sublevel::Initial::rpc)
            .ok_or(Error::TypeMismatch)?;
        out.calls.push(HostRpc::ModeNotification(
            nfs_world::garage::presence::Notification {
                endpoint: Endpoint {
                    scene,
                    selector: rpc.selector,
                    serial: rpc.serial,
                },
                enabled: value,
            },
        ));
        self.markers.insert((participant, location), value);
        Ok(())
    }

    fn fire(ghost: u16, rows: &[(u32, u32)], player: Option<i32>) -> Result<Vec<HostRpc>, Error> {
        let mut buses: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for &(bus, ordinal) in rows {
            buses.entry(bus).or_default().push(ordinal);
        }
        buses
            .into_iter()
            .map(|(bus, ordinals)| {
                Ok(HostRpc::Event(Fire {
                    target: EntityRef { ghost, entity: bus },
                    events: Events::new(&ordinals).map_err(|_| Error::Bound)?,
                    player,
                }))
            })
            .collect()
    }

    /// One location's trigger and marker for `participant`: wanted while a
    /// mission there is enabled or its movie is still before completion.
    #[allow(clippy::too_many_arguments)]
    fn reconcile_location(
        &mut self,
        content: &Content,
        players: &mut Players,
        participant: u16,
        location: usize,
        enabled: &BTreeSet<u64>,
        inside: &impl Fn((u32, usize)) -> bool,
        out: &mut Output,
    ) -> Result<(), Error> {
        let playing_here = self
            .playing
            .get(&participant)
            .is_some_and(|p| p.location == location && !p.finished);
        let want = playing_here
            || !self
                .enabled_here(content, participant, location, enabled)
                .is_empty();
        let place = &content.catalog.locations[location];
        match (want, self.triggers.get(&(participant, location)).copied()) {
            (true, None) => {
                let record = crate::collectibles::spawn_logic(
                    players,
                    &place.trigger,
                    &content.codecs[location],
                    place.sub_id,
                    participant,
                    |_| None,
                )?
                .ok_or(Error::UnknownObject)?;
                self.triggers.insert(
                    (participant, location),
                    Trigger {
                        ghost: record.id,
                        inside: None,
                    },
                );
                out.records.push(record);
                self.marker(players, content, participant, location, true, out)?;
            }
            (false, Some(trigger)) => {
                players.remove_entities(&[trigger.ghost])?;
                out.deleted.push(trigger.ghost);
                self.triggers.remove(&(participant, location));
                self.marker(players, content, participant, location, false, out)?;
            }
            (true, Some(mut trigger)) => {
                // From the pass after the creation (Manu 345.498 -> 345.690 s).
                let now = inside(place.volume);
                if trigger.inside != Some(now) {
                    let rows = if now { &place.prompt } else { &place.cancel };
                    out.calls.extend(Self::fire(trigger.ghost, rows, None)?);
                    trigger.inside = Some(now);
                }
                self.triggers.insert((participant, location), trigger);
            }
            (false, None) => {
                self.marker(players, content, participant, location, false, out)?;
            }
        }
        Ok(())
    }

    /// Bring `participant`'s triggers, markers and prompts in line with the
    /// committed `enabled` missions (objective IDs) and its volume
    /// memberships. Also used at session load: an enabled mission's trigger
    /// exists from the first pass (Manu 36.295 s, with the progression).
    pub fn reconcile(
        &mut self,
        content: &Content,
        players: &mut Players,
        participant: u16,
        enabled: &BTreeSet<u64>,
        inside: impl Fn((u32, usize)) -> bool,
    ) -> Result<Output, Error> {
        let mut staged = self.clone();
        let mut world = players.clone();
        let mut out = Output::default();
        for location in 0..content.catalog.locations.len() {
            staged.reconcile_location(
                content,
                &mut world,
                participant,
                location,
                enabled,
                &inside,
                &mut out,
            )?;
        }
        // A completion the commit has applied no longer needs its hold.
        staged
            .completed
            .retain(|&(p, objective)| p != participant || enabled.contains(&objective));
        *self = staged;
        *players = world;
        Ok(out)
    }

    /// A client EventSync on one of `owner`'s triggers. `Ok(None)` when the
    /// ghost is no narrative trigger of this participant.
    #[allow(clippy::too_many_arguments)]
    pub fn signal(
        &mut self,
        content: &Content,
        players: &mut Players,
        owner: Owner,
        target: EntityRef,
        event: u32,
        enabled: &BTreeSet<u64>,
        progression: Option<(u16, i32)>,
        seconds: f64,
    ) -> Result<Option<Output>, Error> {
        let participant = owner.participant;
        let Some((&(_, location), trigger)) = self
            .triggers
            .iter()
            .find(|((p, _), t)| *p == participant && t.ghost == target.ghost)
        else {
            return Ok(None);
        };
        let trigger = *trigger;
        let place = &content.catalog.locations[location];
        if target.entity != 1 || ![place.accept, place.skipped, place.finished].contains(&event) {
            return Ok(None);
        }
        if !players.owns_participant(owner.connection, owner.persona, participant) {
            return Err(Error::UnknownObject);
        }
        let mut staged = self.clone();
        let mut world = players.clone();
        let mut out = Output::default();
        if event == place.accept {
            let candidates = staged.enabled_here(content, participant, location, enabled);
            if staged.playing.contains_key(&participant)
                || trigger.inside != Some(true)
                || candidates.len() != 1
            {
                tracing::warn!(
                    producer = "narrative location",
                    reason = "accept without one prompted, enabled mission",
                    participant,
                    location,
                    inside = ?trigger.inside,
                    candidates = candidates.len(),
                    "narrative accept refused"
                );
                return Ok(Some(out));
            }
            if staged.playing.len() >= MAX_PLAYING {
                return Err(Error::Bound);
            }
            let mission = candidates[0];
            let movie_content = content.movie(mission).ok_or(Error::Shape)?;
            let (movie, started) =
                movies::Active::start_at(movie_content, &mut world, owner, seconds)?;
            out.begun = Some(movie.state_bindings().before);
            out.records.extend(started.records);
            out.calls.extend(started.calls);
            staged.playing.insert(
                participant,
                Playing {
                    mission,
                    location,
                    trigger: trigger.ghost,
                    movie,
                    finished: false,
                },
            );
        } else {
            // The gates pass only on the trigger whose accept opened them.
            let Some(playing) = staged
                .playing
                .get_mut(&participant)
                .filter(|p| p.trigger == trigger.ghost)
            else {
                tracing::debug!(
                    participant,
                    location,
                    event,
                    "narrative video event on a closed trigger is inert"
                );
                return Ok(Some(out));
            };
            let mission = &content.catalog.missions[playing.mission];
            if event == place.skipped {
                if let Some((root, player)) = progression {
                    out.calls
                        .extend(Self::fire(root, &mission.skip_rows, Some(player))?);
                } else {
                    tracing::warn!(
                        producer = "narrative location",
                        reason = "no main progression root",
                        participant,
                        "narrative skip telemetry not fired"
                    );
                }
            } else if !playing.finished {
                playing.finished = true;
                out.complete.push(mission.objective);
                staged.completed.insert((participant, mission.objective));
                staged.reconcile_location(
                    content,
                    &mut world,
                    participant,
                    location,
                    enabled,
                    &|_| trigger.inside == Some(true),
                    &mut out,
                )?;
            }
        }
        *self = staged;
        *players = world;
        Ok(Some(out))
    }

    /// Host stops of due intro and outro sequences.
    pub fn advance(
        &mut self,
        content: &Content,
        players: &Players,
        seconds: f64,
    ) -> Result<Vec<HostRpc>, Error> {
        let mut staged = self.playing.clone();
        let mut calls = Vec::new();
        for playing in staged.values_mut() {
            let movie = content.movie(playing.mission).ok_or(Error::Shape)?;
            calls.extend(playing.movie.advance(movie, players, seconds)?.calls);
        }
        self.playing = staged;
        Ok(calls)
    }

    /// A client sequence completion (`s0 m1`) of a narrative movie's intro
    /// or outro. `Ok(None)` when the sequence is no narrative movie's.
    pub fn completed(
        &mut self,
        players: &mut Players,
        owner: Owner,
        call: Completed,
    ) -> Result<Option<Output>, Error> {
        let Some(playing) = self.playing.get(&call.participant) else {
            return Ok(None);
        };
        if playing.movie.sequence() != Some(call.sequence) {
            return Ok(None);
        }
        let mut staged = playing.clone();
        let before = staged.movie.phase();
        let done = staged.movie.completed(players, owner, call)?;
        let mut out = Output {
            records: done.records,
            deleted: done.deleted,
            calls: done.calls,
            state_operations: done.state_operations,
            playing: before == nfs_world::fmv::Phase::Before
                && staged.movie.phase() == nfs_world::fmv::Phase::Playing,
            ..Output::default()
        };
        if done.finished {
            out.released = Some(staged.movie.state_bindings().after);
            self.playing.remove(&call.participant);
        } else {
            self.playing.insert(call.participant, staged);
        }
        Ok(Some(out))
    }

    /// The client's FMV acknowledgement (`s55 m3`) for `participant`'s
    /// running movie: FMV leave, OutroState enter and the outro sequence,
    /// after `restore` recreates the participant's resources.
    pub fn receive(
        &mut self,
        content: &Content,
        players: &mut Players,
        owner: Owner,
        body: BitSpan<'_>,
        restore: impl FnOnce(&mut Players) -> Result<Vec<Record>, Error>,
    ) -> Result<Option<Output>, Error> {
        let Some(playing) = self.playing.get(&owner.participant) else {
            return Ok(None);
        };
        let mut staged = playing.clone();
        let movie = content.movie(staged.mission).ok_or(Error::Shape)?;
        let Some(done) = staged
            .movie
            .receive_with(movie, players, owner, body, restore)?
        else {
            return Ok(None);
        };
        self.playing.insert(owner.participant, staged);
        Ok(Some(Output {
            records: done.records,
            deleted: done.deleted,
            calls: done.calls,
            state_operations: done.state_operations,
            ..Output::default()
        }))
    }

    /// Whether `objective` is a narrative mission (its completion belongs to
    /// this module's VideoFinished).
    pub fn is_mission(content: &Content, objective: u64) -> bool {
        content.mission_by_objective(objective).is_some()
    }
    /// Inject the session clock into a running movie before its input.
    pub fn clock(&mut self, participant: u16, seconds: f64) -> Result<(), Error> {
        match self.playing.get_mut(&participant) {
            Some(p) => p.movie.clock(seconds),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests;
