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
//!    and again on every membership change (114.481 s). Inferred timing:
//!    ours fires on the first pass after the client's entry report;
//!    officially `[4,6]` follows that report by 0.97-1.59 s (Manu s20 m2
//!    97.815 -> 99.389 s and 377.509 -> 379.100 s, MRO s16 m2 1832.790 ->
//!    1833.758 s) while `[5,7]` follows the exit report at once (MRO
//!    1838.990 -> 1839.159 s). The server's membership rule behind the
//!    CompareBool's ParticipantSetAccessor is not traced.
//! 3. Accept: the client's EventSync 1793430 on the trigger starts the one
//!    enabled mission there: the intro's ScriptedSplineGoal (its
//!    `ScriptedSplineCommand`'s spline, the Diner's (21, 5371, 4)) assigned
//!    to the participant's actor, Alive leave (`s1 m1`) and the intro
//!    sequence, handled by `crate::prologue::movies` and the lifecycle's
//!    `narrative_movie_begin`. IntroState enter (`s54 m0`) is held until
//!    the client reports the intro started (`s3 m0` on the sequence):
//!    officially it follows the sequence's creation, that report and the
//!    participant's world deactivation calls in both cycles (Manu 113.982 ->
//!    114.014 -> 114.181 s; 380.800 -> 380.846 -> 381.885 s, behind the
//!    deactivation burst). Matched, not traced: the host's own trigger is
//!    unknown; an intro completed without the report releases it first,
//!    with a warning. The actor's first flag follows two host frames after
//!    the accept ([`ARRIVING_AFTER`], matched). The host stops the intro on
//!    its own clock, the authored length plus one host update
//!    (`movies::HOST_FINISH_UPDATE_MS`; `Sequence` OnFinished -> Stop,
//!    120.182 s), never on the client's goal completion: Manu OutlawFMV01's
//!    stop frame acks client sequence 257 while the completion is 258, MRO
//!    StyleFMV02 sends no completion and still stops, MRO Crew02FMV and
//!    Spike SpeedFMV complete 2.3-2.6 s before their stops (police-r8 trace
//!    `intro-stop`). The completion (`s0 m0`, Manu 120.047 s) is accepted
//!    before or after the stop and starts nothing. The goal ghost gets no
//!    update between its creation and its deletion (12 of 12 official
//!    cycles); the deletion follows the client's intro completion `s0 m1`,
//!    the sequence's Stopping -> Stopped ack (the outros, which send no
//!    `s4 m0`, end on `s0 m1` alone). The accept's output leaves as one
//!    section in one frame (`net::players::narrative::accept_sections`):
//!    the goal, the actor's goal list, the intro sequence and the retired
//!    presentation logic, with the input frame's scene membership output
//!    (suppressvoip) joined in, and the accept's calls follow it in that
//!    frame (4 of 4 decoded official accept rows: Manu r5578 and r18892,
//!    MRO r34199 and r96921).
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
//!    completion leaves OutroState and enters Alive (`s56 m1`, `s1 m0`) and
//!    recreates the free-roam presentation logic the accept retired (the
//!    same captures; Manu 113.982 s seven deleted, 125.181 s seven created).
//!
//! Host order: no call of the cycle leads the records it follows. Manu's
//! OutlawFMV01 cycle shows it across frames (goal and intro sequence at
//! 380.800 s, the narrative-locations leaves at 380.898 s; outro created at
//! 458.784 s, FMV leave and OutroState enter at 458.982 s; outro deleted at
//! 461.084 s, OutroState leave and Alive at 461.183 s), StyleFMV01 within
//! one frame each. The listener therefore queues the calls of a narrative
//! input after the sections that input produced (`extend_rpcs_after_sections`),
//! and later producers' calls, such as the world deactivation's leaves,
//! queue behind them.
//!
//! Not modelled (recorded): the markers' false at session load, sent for
//! several locations whether or not one of them is enabled (Manu 38.796 s:
//! s18, s14, s10 and s6 m1 @171; E1026 36.888 s: s18 and s14 m1 @195; the
//! rule choosing them is unknown), and the marker's 5-bit alignment tail
//! (`01011` at completion, ours zero); `suppressvoip` and the fades of the
//! accept frame as the narrative's own output (`suppressvoip` comes from
//! the scene membership, which the accept's frame joins into the accept's
//! section; the fades are not sent); the gates' closing by
//! the trigger's ParticipantProviderStateReporter (treated as open from
//! the accept until the trigger's deletion); the delays the completion
//! starts (other chapters' timers).
use crate::prologue::movies;
use nfs_content::narrative::Catalog;
use nfs_protocol::world::BitSpan;
use nfs_world::{
    logic::{EntityRef, Events, Fire},
    participants::{Endpoint, HostRpc},
    replication::{Error, Record, entity::creation, players::Players, spline},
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
    /// The intro's scripted spline goal of each location (same order).
    splines: Vec<Option<spline::Definition>>,
}

fn spline_definition(
    s: &nfs_content::prologue::sequences::Spline,
) -> Result<spline::Definition, Error> {
    let entries = s
        .catalog
        .iter()
        .map(|&(kind, count)| {
            Ok((
                u16::try_from(kind).map_err(|_| Error::Bound)?,
                u16::try_from(count).map_err(|_| Error::Bound)?,
            ))
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let definition = spline::Definition {
        asset: s.asset,
        catalog: creation::Catalog::new(s.asset.bundle, &entries)?,
        flag: s.flag,
    };
    definition.validate()?;
    Ok(definition)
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
                // host keeps their authored clock: the intro's `Sequence`
                // (Realm_ClientAndServer) OnFinished -> Stop one host update
                // after the length (`movies::HOST_FINISH_UPDATE_MS`; official
                // creation->stop 61/62 frames for the 6.0 s intros, Manu and
                // MRO; 80 for the 8.0 s crew and speed intros, MRO and Spike).
                // The outro has client UI alpha tracks only and keeps the
                // stricter policy.
                (
                    nfs_content::prologue::sequences::timing::Tracks::ClockOnly,
                    nfs_content::prologue::sequences::timing::Tracks::ClientUiOnly,
                ),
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
        let splines = catalog
            .locations
            .iter()
            .map(|l| l.spline.as_ref().map(spline_definition).transpose())
            .collect::<Result<_, _>>()?;
        Ok(Self {
            catalog,
            movies: prepared,
            codecs,
            splines,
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
    /// The intro's scripted spline goal, assigned to the participant's
    /// actor in the accept frame; released with the actor's retirement.
    goal: Option<u16>,
    /// When the actor's first flag is set (accept + [`ARRIVING_AFTER`]),
    /// until it is.
    arriving_at: Option<f64>,
    /// The free-roam presentation captures the accept retired; the outro's
    /// completion recreates them.
    retired: Vec<u16>,
    /// IntroState enter, held from the accept until the client's intro
    /// start report.
    intro_enter: Option<HostRpc>,
}

/// The actor's first flag follows the spline goal's assignment by two host
/// frames in both official cycles (Manu 113.982 -> 114.181 s and 380.800
/// -> 380.999 s). Matched, not traced: the client-side condition is unknown.
const ARRIVING_AFTER: f64 = 0.2;
/// The intro sequence's start and end report selectors (its `Rpc`
/// serializers 3 and 4; Manu 114.014 s s3 m0, 120.214 s s4 m0).
const INTRO_STARTED: u16 = 3;
const INTRO_ENDED: u16 = 4;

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
    /// With `released`: the presentation captures the accept retired.
    pub retired: Vec<u16>,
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
    /// A client call that is the intro sequence's start or end report:
    /// `s3 m0` 32 ms after its creation and `s4 m0` with the completion
    /// after the host's stop, `[sequence, participant]`, seven zero bits
    /// (Manu 114.014 s and 120.214 s on 692; the outro gets none). Returns
    /// the calls it releases (`None`: no such report): the start report
    /// releases the held IntroState enter, once; the end report nothing.
    pub fn intro_report(
        &mut self,
        ghost: u16,
        participant: u16,
        selector: u16,
        method: u32,
    ) -> Option<Vec<HostRpc>> {
        if method != 0 || !matches!(selector, INTRO_STARTED | INTRO_ENDED) {
            return None;
        }
        let playing = self.playing.get_mut(&participant).filter(|p| {
            p.movie.sequence() == Some(ghost) && p.movie.phase() == nfs_world::fmv::Phase::Before
        })?;
        Some(if selector == INTRO_STARTED {
            playing.intro_enter.take().into_iter().collect()
        } else {
            Vec::new()
        })
    }
    /// Record the free-roam presentation captures `participant`'s accept
    /// retired (the listener's `InWorldTeleport` deletions).
    pub fn retire_captures(&mut self, participant: u16, captures: Vec<u16>) {
        if let Some(playing) = self.playing.get_mut(&participant) {
            playing.retired = captures;
        }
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
            // The intro's spline goal and its assignment lead the accept
            // frame (Manu r5578: ScriptedSplineGoal 693, then actor 394's
            // goal list [693], before the sequence).
            let goal = match &content.splines[location] {
                Some(definition) => {
                    let (goal, assigned) = world.start_spline(
                        owner.connection,
                        owner.persona,
                        participant,
                        definition,
                    )?;
                    let id = goal.id;
                    out.records.extend([goal, assigned]);
                    Some(id)
                }
                None => None,
            };
            let (movie, started) =
                movies::Active::start_at(movie_content, &mut world, owner, seconds)?;
            out.begun = Some(movie.state_bindings().before);
            out.records.extend(started.records);
            // The movie's only start call is IntroState enter: held for the
            // client's intro start report (module doc, step 3).
            let [intro_enter] =
                <[HostRpc; 1]>::try_from(started.calls).map_err(|_| Error::Shape)?;
            staged.playing.insert(
                participant,
                Playing {
                    mission,
                    location,
                    trigger: trigger.ghost,
                    movie,
                    finished: false,
                    goal,
                    arriving_at: goal.map(|_| seconds + ARRIVING_AFTER),
                    retired: Vec::new(),
                    intro_enter: Some(intro_enter),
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

    /// Host stops of due intro and outro sequences, and the actor's first
    /// flag once due after the spline goal's assignment.
    pub fn advance(
        &mut self,
        content: &Content,
        players: &mut Players,
        seconds: f64,
    ) -> Result<(Vec<Record>, Vec<HostRpc>), Error> {
        let mut staged = self.playing.clone();
        let mut world = players.clone();
        let mut records = Vec::new();
        let mut calls = Vec::new();
        for playing in staged.values_mut() {
            if playing.arriving_at.is_some_and(|due| seconds + 1e-6 >= due) {
                let owner = playing.movie.owner();
                records.extend(world.actor_arriving(
                    owner.connection,
                    owner.persona,
                    owner.participant,
                )?);
                playing.arriving_at = None;
            }
            let movie = content.movie(playing.mission).ok_or(Error::Shape)?;
            calls.extend(playing.movie.advance(movie, &world, seconds)?.calls);
        }
        self.playing = staged;
        *players = world;
        Ok((records, calls))
    }

    /// Release `participant`'s intro spline goal before its actor retires
    /// (the video frame): the goal is deleted with the actor and the intro
    /// sequence (Manu 120.381 s: 692, 693 and actor 394; 387.088 s: 2269
    /// and actor 710), without an actor update of its own. Returns the
    /// goal to delete.
    pub fn release_goal(
        &mut self,
        players: &mut Players,
        owner: Owner,
    ) -> Result<Option<u16>, Error> {
        let Some(playing) = self.playing.get_mut(&owner.participant) else {
            return Ok(None);
        };
        let Some(goal) = playing.goal else {
            return Ok(None);
        };
        // The cleared actor record is not sent: the actor is deleted in the
        // same section.
        players.finish_spline(owner.connection, owner.persona, owner.participant, goal)?;
        playing.goal = None;
        playing.arriving_at = None;
        Ok(Some(goal))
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
        // An intro completed without the client's start report still enters
        // IntroState before leaving it.
        let mut calls = Vec::new();
        if let Some(enter) = staged.intro_enter.take() {
            tracing::warn!(
                producer = "narrative location",
                reason = "intro completed without its start report",
                participant = call.participant,
                "IntroState enter released at the intro's completion"
            );
            calls.push(enter);
        }
        calls.extend(done.calls);
        let mut out = Output {
            records: done.records,
            deleted: done.deleted,
            calls,
            state_operations: done.state_operations,
            playing: before == nfs_world::fmv::Phase::Before
                && staged.movie.phase() == nfs_world::fmv::Phase::Playing,
            ..Output::default()
        };
        if done.finished {
            out.released = Some(staged.movie.state_bindings().after);
            out.retired = staged.retired.clone();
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
pub(crate) mod tests;
