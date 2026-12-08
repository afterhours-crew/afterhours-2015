// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Session-owned roaming rivals, simulated by the host like the official
//! server (E986/E987). An active racer keeps one participant and actor (a
//! slot) while the host moves it along the road graph with the native wander
//! rules. Within [`HANDOVER_IN`] of a focus the host creates a car for it and
//! the client drives it; beyond [`HANDOVER_OUT`] the car is removed and the
//! host continues from the car's last reported pose.
//!
//! A player-chosen count replaces the native number. The game's own,
//! region-driven racers are capped at it. Below it the host also activates
//! other installed racers, nearest authored spawn first within [`FILL_IN`],
//! and keeps every active racer until it is beyond [`FILL_OUT`]. Each racer
//! (one persona and spawn) is active at most once; to the client an added
//! racer is an ordinary roaming racer with its own slot and spawn keys.
use super::{Content, recorded};
use crate::{
    traffic_content::population::RIVAL_KEY_START,
    vehicle_content::{self, registrations},
};
use nfs_world::{
    content::{Message, bindings::Bindings},
    participants::HostRpc,
    replication::{
        Error, Record,
        players::{Players, ai},
        vehicle,
    },
    road_graph::Graph,
    road_wander::{Flags, NativeRandom, Wander},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

pub use nfs_world::road_wander::WANDER_SPEED;

/// A rival participant and its world position for the rival map.
pub type Location = (u16, [f32; 3]);

/// Native roaming-manager retention: a Genesis view's outer radius, measured
/// horizontally (E986).
const VIEW: f32 = 400.;
/// Farthest observed first appearance of an official rival car (E986). Like
/// the removal, measured in 3D so a car never qualifies for both at once.
pub const HANDOVER_IN: f32 = 790.;
/// The native AI director removes a delegated car whose 3D distance from its
/// player exceeds this (`04616330`: x, y and z differences squared and summed
/// against 640,000; E987, E990).
pub const HANDOVER_OUT: f32 = 800.;
/// The world tick that selects the membership-query cohort: the host's 50 ms
/// loop tick, on which the world loop advances roaming rivals.
pub const COHORT_TICK_MS: u64 = 50;
/// Official rival cars carry the WanderGoal flags (random offset only).
const GOAL: [bool; 3] = [false, false, true];
/// Official AI cars are created a quarter of the road width from the road's
/// centre line, on the side opposite to up x forward: the driving lane
/// (E990: 168 of 186 official traffic creations; rivals at the same distance).
const LANE_OFFSET: f32 = -0.25;
/// A stalled tick never moves the host simulation farther than this.
const MAX_STEP_MS: u64 = 10_000;
/// With a chosen count, an installed racer whose authored spawn lies within
/// this horizontal distance of a player can be added. Host policy, not a
/// native rule: from most of the city it reaches the nearest fifteen of the
/// installed spawns.
pub const FILL_IN: f32 = 3500.;
/// With a chosen count, an active racer is kept until it is farther than
/// this horizontally from every player; the margin over [`FILL_IN`] keeps a
/// racer added at the edge from being retired at once.
pub const FILL_OUT: f32 = 4500.;

#[derive(Clone, Copy, Debug)]
pub struct Focus {
    pub id: u16,
    pub position: [f32; 3],
}
pub struct Input<'a> {
    pub now: u64,
    pub focus: &'a [Focus],
    /// Fresh host randomness; seeds the wander of racers activated this tick.
    pub random: u32,
    /// Participants still owned by an active game mode's preserve property.
    pub preserved: &'a [u16],
}

#[derive(Clone, Debug, PartialEq)]
struct Active {
    /// Spawn key of the persistent participant and actor.
    slot: u64,
    /// One car model per participant for its whole activation.
    persona: usize,
    /// Host simulation; frozen while a client drives the car.
    wander: Wander,
    car: Option<u64>,
    /// Added for a chosen count, not by the native rules. Its car stays
    /// until it is handed back, even when the count is lowered or set back
    /// to the original, so no car is removed close to a player.
    added: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Racer {
    /// Retained between the native ten membership-query cohorts.
    region_active: bool,
    persona_cursor: usize,
    active: Option<Active>,
    /// No road near the authored spawn (the graph is fixed for the session):
    /// never added for a chosen count.
    stranded: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Adopted {
    slot: u64,
    car: u64,
    ids: ai::Ids,
}

#[derive(Clone, Debug)]
pub struct Population {
    content: Arc<Content>,
    graph: Arc<Graph>,
    racers: Vec<Racer>,
    /// Event imports have no authored regions and never respawn.
    adopted: BTreeMap<u64, Adopted>,
    authority: vehicle::authority::Registry,
    /// Next car spawn key.
    next: u64,
    /// Next slot key, from [`RIVAL_KEY_START`]. Slots and cars are separate
    /// world namespaces, but a departing traffic cop keeps its participant as
    /// a slot under its car key (`Players::depart_ai_vehicle`), so the slot
    /// keys stay clear of the traffic car keys `[1, RIVAL_KEY_START)`. A
    /// rival slot at key 1 made cop 253's departure fail `DuplicateObject`
    /// and turned traffic off for the session (police-r12 fix0,
    /// won-outlaw-01-surrender). A new rival slot on a departed cop's key
    /// fails the same check in `Players::create_ai_slot`.
    slots: u64,
    /// The membership-query cohort evaluated by the last advance.
    cohort: usize,
    clock: Option<u64>,
    owner: Option<(u8, u64)>,
    /// Player-chosen number of racers kept active; `None` keeps the original
    /// region-driven number.
    limit: Option<usize>,
    /// RECORDED INPUT, replay only ([`recorded`]): the cars the recording's
    /// host holds now, by racer ordinal. Empty in a live session.
    recorded: BTreeMap<usize, recorded::Held>,
    /// Racers this population activated (true) or moved (false) for a
    /// recorded car. When the recording stops holding the car it is
    /// removed, and a racer activated for it is retired.
    placed: BTreeMap<usize, bool>,
    /// RECORDED INPUT, replay only: per racer a recording holds, the world
    /// ticks (runs of the rival stage) in which a recorded sample was
    /// written to its car and those in which one was given and not written
    /// ([`Self::feed_recorded`]).
    fed: BTreeMap<usize, [u64; 2]>,
}

#[derive(Clone, Debug, Default)]
pub struct Changes {
    /// Alive and reset-volume leaves of retired slots, before their deletion.
    pub leave: Vec<HostRpc>,
    pub messages: Vec<Message>,
    pub records: Vec<Record>,
    /// Manager bindings and reset-volume changes, after the records.
    pub calls: Vec<HostRpc>,
    pub deleted: Vec<u16>,
    /// The slot activated this tick.
    pub activated: Option<ai::SlotIds>,
    /// The car handed to the client this tick.
    pub spawned: Option<ai::Ids>,
}

impl Population {
    pub fn new(bindings: &Bindings, content: Arc<Content>) -> Result<Self, Error> {
        if bindings
            .root_child(content.data.managers.scene)
            .map_err(|_| Error::Shape)?
            .id
            >= 2048
        {
            return Err(Error::Bound);
        }
        let graph = content.graph.clone().ok_or(Error::Unsupported)?;
        Ok(Self {
            racers: vec![Racer::default(); content.data.racers.len()],
            adopted: BTreeMap::new(),
            content,
            graph,
            authority: vehicle::authority::Registry::default(),
            next: RIVAL_KEY_START,
            slots: RIVAL_KEY_START,
            cohort: 0,
            clock: None,
            owner: None,
            limit: None,
            recorded: BTreeMap::new(),
            placed: BTreeMap::new(),
            fed: BTreeMap::new(),
        })
    }

    /// RECORDED INPUT, replay only ([`recorded`]): the roster racers' cars
    /// the recording's host holds now. While a car is listed its racer is
    /// active with that persona and has a car, created at the recorded
    /// position by this population's own hand-over (a car the racer had
    /// before is handed back first), outside the chosen count, and is
    /// neither retired nor handed back. Once it is no longer
    /// listed, a car created for it is removed; a racer activated for it
    /// is retired (after a cop's chase on it ends), and a racer this
    /// population had already activated returns to the rules above.
    /// Returns the cars that name no single installed racer; they hold
    /// nothing.
    pub fn set_recorded(&mut self, cars: &[recorded::Car]) -> Vec<recorded::Car> {
        if cars.is_empty() && self.recorded.is_empty() {
            self.fed.clear();
            return Vec::new();
        }
        let mut held = BTreeMap::new();
        let mut unknown = Vec::new();
        for car in cars {
            match self.named(car.words) {
                Some((ordinal, persona)) if !held.contains_key(&ordinal) => {
                    held.insert(
                        ordinal,
                        recorded::Held {
                            persona,
                            position: car.position,
                        },
                    );
                }
                _ => unknown.push(*car),
            }
        }
        self.fed.retain(|ordinal, _| held.contains_key(ordinal));
        self.recorded = held;
        unknown
    }

    /// The one installed racer with a persona of these actor words, and
    /// that persona; `None` when no racer or more than one has them.
    fn named(&self, words: [u16; 2]) -> Option<(usize, usize)> {
        let mut racers =
            self.content
                .data
                .racers
                .iter()
                .enumerate()
                .filter_map(|(ordinal, racer)| {
                    let persona = racer.personas.iter().copied().find(|&p| {
                        let persona = &self.content.data.personas[p];
                        [persona.provider_index, persona.personality_index] == words
                    })?;
                    Some((ordinal, persona))
                });
        match (racers.next(), racers.next()) {
            (Some(found), None) => Some(found),
            _ => None,
        }
    }

    /// RECORDED INPUT, replay only ([`recorded`]): make each held car's
    /// state the recorded sample `cars` carries for it now
    /// ([`recorded::Car::sample`]). Only a car this population created for
    /// the recording takes one (after the advance that took the car); a
    /// sample given before that is counted as not written. The client's own
    /// reports of the car are still accepted between two world ticks; every
    /// tick writes the recorded sample over them here, after the
    /// population's advance and before the scoring, event and pursuit
    /// stages read the car (the traffic stage, which runs before, and a
    /// client frame handled between two ticks read the client's own
    /// report). Nothing is sent: the write is the state the official host had
    /// from the recording client's report, like a report between two
    /// echoes. The count is in [`Self::recorded_holdings`]. Without a
    /// sample (every live session) nothing happens.
    pub fn feed_recorded(
        &mut self,
        world: &mut Players,
        connection: u8,
        persona: u64,
        cars: &[recorded::Car],
        now: u64,
    ) -> Result<(), Error> {
        if self.owner != Some((connection, persona)) {
            return Ok(());
        }
        // Every fallible read first, then the writes.
        let mut writes = Vec::new();
        let mut unwritten = Vec::new();
        for car in cars {
            let Some(sample) = car.sample else {
                continue;
            };
            let Some((ordinal, _)) = self.named(car.words) else {
                continue;
            };
            let key = (self.recorded.contains_key(&ordinal) && self.placed.contains_key(&ordinal))
                .then(|| self.racers[ordinal].active.as_ref()?.car)
                .flatten();
            let Some(key) = key else {
                unwritten.push(ordinal);
                continue;
            };
            let vehicle = world
                .ai_ids(connection, persona, key)
                .ok_or(Error::UnknownObject)?
                .vehicle;
            // Identity, revision and controls stay the client's.
            let mut physics = world.ai_vehicle_physics(connection, persona, key)?;
            physics.position = vehicle::Vector::from_position(sample.position, [0.; 3], 7)?;
            physics.rotation = vehicle::Quaternion14::from_quaternion(sample.quaternion)?;
            physics.velocity = vehicle::SparseVector::from_vector(sample.velocity, 5)?;
            physics.angular_velocity =
                vehicle::SparseVector::from_vector(sample.angular_velocity, 8)?;
            writes.push((ordinal, key, vehicle, physics));
        }
        for (ordinal, key, vehicle, physics) in writes {
            world.set_ai_vehicle_physics(connection, persona, key, physics)?;
            world.record_pose(vehicle, now)?;
            self.fed.entry(ordinal).or_default()[0] += 1;
        }
        for ordinal in unwritten {
            self.fed.entry(ordinal).or_default()[1] += 1;
        }
        Ok(())
    }

    /// RECORDED INPUT, replay only ([`recorded`]): what this population has
    /// now for each racer a recording holds ([`Self::set_recorded`]), for
    /// the replay's report. Empty in a live session.
    pub fn recorded_holdings(&self, world: &Players) -> Vec<recorded::Holding> {
        self.recorded
            .iter()
            .map(|(&ordinal, held)| {
                let persona = &self.content.data.personas[held.persona];
                let active = self.racers[ordinal].active.as_ref();
                let ids = |key: Option<u64>| {
                    let (connection, persona) = self.owner?;
                    world.ai_ids(connection, persona, key?)
                };
                recorded::Holding {
                    words: [persona.provider_index, persona.personality_index],
                    racer: ordinal,
                    placed: self.placed.get(&ordinal).copied(),
                    participant: active.and_then(|active| {
                        let (connection, persona) = self.owner?;
                        Some(world.ai_slot(connection, persona, active.slot)?.participant)
                    }),
                    vehicle: ids(active.and_then(|active| active.car)).map(|ids| ids.vehicle),
                    samples: self.fed.get(&ordinal).map_or(0, |fed| fed[0]),
                    samples_unwritten: self.fed.get(&ordinal).map_or(0, |fed| fed[1]),
                }
            })
            .collect()
    }

    /// Active racers this population's own rules count: every one but those
    /// a recording holds ([`Self::set_recorded`]).
    fn own_count(&self) -> usize {
        self.count()
            - self
                .recorded
                .keys()
                .filter(|&&ordinal| self.racers[ordinal].active.is_some())
                .count()
    }

    /// Keep this many racers active where the installed racers allow it (0
    /// turns roaming rivals off; `None` keeps the native number).
    pub fn with_limit(mut self, limit: Option<u16>) -> Self {
        self.set_limit(limit);
        self
    }

    /// Change the count while the session runs. Above the active number,
    /// racers are added on the next ticks; below it, racers without a car
    /// and outside view are retired, farthest first, and racers with a car
    /// follow once it is handed back.
    pub fn set_limit(&mut self, limit: Option<u16>) {
        self.limit = limit.map(usize::from);
    }

    /// The chosen count; `None` is the native number.
    pub fn limit(&self) -> Option<usize> {
        self.limit
    }

    /// Active racers, with or without a car.
    pub fn count(&self) -> usize {
        self.racers.iter().filter(|r| r.active.is_some()).count() + self.adopted.len()
    }

    /// Cars currently driven by the client, by vehicle ghost.
    pub fn delegated(&self, world: &Players, connection: u8, persona: u64) -> BTreeMap<u16, u64> {
        if self.owner != Some((connection, persona)) {
            return BTreeMap::new();
        }
        self.racers
            .iter()
            .filter_map(|r| {
                let key = r.active.as_ref()?.car?;
                world
                    .ai_ids(connection, persona, key)
                    .map(|ids| (ids.vehicle, key))
            })
            .chain(self.adopted.values().filter_map(|r| {
                (world.ai_ids(connection, persona, r.car) == Some(r.ids))
                    .then_some((r.ids.vehicle, r.car))
            }))
            .collect()
    }

    /// Every active racer's participant and world position for the rival map:
    /// its car's while the client drives it, otherwise the host simulation's.
    pub fn locations(
        &self,
        world: &Players,
        connection: u8,
        persona: u64,
    ) -> Result<Vec<Location>, Error> {
        if self.owner != Some((connection, persona)) {
            return Ok(Vec::new());
        }
        self.racers
            .iter()
            .filter_map(|r| r.active.as_ref())
            .map(|active| {
                let slot = world
                    .ai_slot(connection, persona, active.slot)
                    .ok_or(Error::UnknownObject)?;
                Ok((
                    slot.participant,
                    self.position(world, connection, persona, active)?,
                ))
            })
            .chain(self.adopted.values().map(|r| {
                Ok((
                    r.ids.participant,
                    world
                        .ai_vehicle_physics(connection, persona, r.car)?
                        .decode([0.; 3])?
                        .position,
                ))
            }))
            .collect()
    }

    /// Every active racer's slot key with its world position and forward
    /// axis, for the launcher's map: its car's while the client drives it,
    /// otherwise the host simulation's (the road's direction of travel).
    /// `None` when that state does not decode.
    pub fn poses(
        &self,
        world: &Players,
        connection: u8,
        persona: u64,
    ) -> Vec<(u64, Option<[[f32; 3]; 2]>)> {
        if self.owner != Some((connection, persona)) {
            return Vec::new();
        }
        let pose = |active: &Active| -> Result<[[f32; 3]; 2], Error> {
            Ok(match active.car {
                Some(car) => {
                    let motion = world
                        .ai_vehicle_physics(connection, persona, car)?
                        .decode([0.; 3])?;
                    let basis = vehicle::orientation::basis_from_quaternion(motion.quaternion)?;
                    [motion.position, basis[2]]
                }
                None => {
                    let pose = active.wander.pose(&self.graph).map_err(|_| Error::Shape)?;
                    [pose.position, pose.tangent]
                }
            })
        };
        self.racers
            .iter()
            .filter_map(|r| r.active.as_ref())
            .map(|active| (active.slot, pose(active).ok()))
            .collect()
    }
    /// Adopt an event's existing participant, actor and car. Imported racers
    /// have view retention, not an authored spawn region. The caller stages the
    /// event and this population together before publishing their output.
    pub fn adopt(
        &mut self,
        world: &mut Players,
        connection: u8,
        persona: u64,
        member: crate::event_ai::Member,
        source: &mut vehicle::authority::Registry,
    ) -> Result<ai::GoalChanges, Error> {
        let key = member.selection.car_key;
        let slot = member.selection.slot_key;
        if self
            .owner
            .is_some_and(|owner| owner != (connection, persona))
            || world.ai_ids(connection, persona, key) != Some(member.ids)
            || !world.ai_slot(connection, persona, slot).is_some_and(|s| {
                s.participant == member.ids.participant
                    && s.actor == member.ids.actor
                    && s.car == Some(key)
            })
        {
            return Err(Error::UnknownObject);
        }
        let adopted = Adopted {
            slot,
            car: key,
            ids: member.ids,
        };
        if let Some(existing) = self.adopted.get(&key) {
            return if *existing == adopted {
                Ok(ai::GoalChanges::default())
            } else {
                Err(Error::DuplicateObject)
            };
        }
        if self.adopted.len() >= ai::MAX_AI
            || self
                .racers
                .iter()
                .filter_map(|r| r.active.as_ref())
                .any(|r| r.slot == slot || r.car == Some(key))
        {
            return Err(Error::Bound);
        }
        let mut next = self.clone();
        let mut players = world.clone();
        let mut authority = source.clone();
        authority.transfer_group(&mut next.authority, key)?;
        let changes = players.replace_ai_goals(
            connection,
            persona,
            key,
            vec![(
                nfs_world::replication::Initial::WanderGoal(
                    nfs_world::replication::wander::Initial {
                        allocation_serial: 0,
                        flags: GOAL,
                    },
                ),
                nfs_world::replication::Update::WanderGoal,
            )],
            None,
        )?;
        next.adopted.insert(key, adopted);
        next.owner = Some((connection, persona));
        *self = next;
        *world = players;
        *source = authority;
        Ok(changes)
    }

    fn position(
        &self,
        world: &Players,
        connection: u8,
        persona: u64,
        active: &Active,
    ) -> Result<[f32; 3], Error> {
        Ok(match active.car {
            Some(car) => {
                world
                    .ai_vehicle_physics(connection, persona, car)?
                    .decode([0.; 3])?
                    .position
            }
            None => {
                active
                    .wander
                    .pose(&self.graph)
                    .map_err(|_| Error::Shape)?
                    .position
            }
        })
    }

    /// Stage the world, mesh namespace and population together. The caller must
    /// also reserve all content/replication queues before committing this result.
    pub fn advance(
        &mut self,
        players: &mut Players,
        registrations: &mut registrations::Registry,
        connection: u8,
        persona: u64,
        input: Input<'_>,
    ) -> Result<Changes, Error> {
        let Input {
            now,
            focus,
            random,
            preserved,
        } = input;
        if self.clock.is_some_and(|clock| now < clock)
            || focus.len() > 128
            || preserved.len() > ai::MAX_AI
        {
            return Err(Error::Bound);
        }
        let mut ids = BTreeSet::new();
        for point in focus {
            if point
                .position
                .iter()
                .any(|n| !n.is_finite() || n.abs() > 1_000_000.)
            {
                return Err(Error::Bound);
            }
            if !ids.insert(point.id) {
                return Err(Error::DuplicateObject);
            }
        }
        if self.owner.is_some_and(|old| old != (connection, persona)) {
            return Err(Error::UnknownObject);
        }
        let mut preserve = BTreeSet::new();
        for &id in preserved {
            if !preserve.insert(id) || !players.owns_ai_participant(connection, persona, id) {
                return Err(Error::UnknownObject);
            }
        }
        if self.clock == Some(now) {
            return Ok(Changes::default());
        }
        let seconds = self.clock.map_or(0, |clock| (now - clock).min(MAX_STEP_MS)) as f32 * 0.001;
        let mut next = self.clone();
        let mut world = players.clone();
        let mut meshes = registrations.clone();
        let mut changes = Changes::default();
        let nearest = |position: [f32; 3], measure: fn([f32; 3], [f32; 3]) -> f32| {
            focus
                .iter()
                .map(|f| measure(f.position, position))
                .fold(f32::INFINITY, f32::min)
        };
        let fill = next.limit.is_some_and(|limit| limit > 0);
        // A count lowered while the session runs: retire racers no car
        // shows, farthest first. Racers with a car follow after hand-back.
        if let Some(limit) = next.limit {
            while next.own_count() > limit {
                let Some(ordinal) = next.farthest_unseen(focus, |_| true)? else {
                    break;
                };
                next.retire(&mut world, connection, persona, ordinal, &mut changes)?;
            }
        }
        // The native director queries one of ten cohorts per update. The
        // cohort follows the world tick, not the number of advances, so the
        // same world times query the same cohorts however often the host
        // loop happens to run (a recorded session replays its activations).
        next.cohort = (now / COHORT_TICK_MS % 10) as usize;
        for ordinal in 0..next.racers.len() {
            if let Some(active) = &mut next.racers[ordinal].active
                && active.car.is_none()
            {
                active
                    .wander
                    .advance(&next.graph, seconds)
                    .map_err(|_| Error::Shape)?;
            }
            // RECORDED INPUT, replay only: a racer the recording's host
            // holds is outside the rules below.
            if let Some(&held) = next.recorded.get(&ordinal) {
                next.hold(
                    &mut world,
                    &mut meshes,
                    (connection, persona),
                    ordinal,
                    held,
                    random,
                    &mut changes,
                )?;
                continue;
            }
            // The recording's host deleted the car: it goes. A racer that
            // was activated for it goes too, once no chase preserves it;
            // one this population already had is under the rules below
            // from the next tick. The deletion's own tick creates nothing,
            // so this pass's pursuit stage finds the racer without a car
            // and S4 (`pursuit::dispatch`) ends a tail on it.
            if let Some(&activated) = next.placed.get(&ordinal) {
                let dropped = next.racers[ordinal].active.as_ref().and_then(|a| a.car);
                if let Some(car) = dropped {
                    next.hand_back(&mut world, connection, persona, ordinal, car, &mut changes)?;
                }
                let chased = next.racers[ordinal].active.as_ref().is_some_and(|active| {
                    world
                        .ai_slot(connection, persona, active.slot)
                        .is_some_and(|slot| preserve.contains(&slot.participant))
                });
                if activated && chased {
                    continue;
                }
                next.placed.remove(&ordinal);
                if activated {
                    next.retire(&mut world, connection, persona, ordinal, &mut changes)?;
                    continue;
                }
                if dropped.is_some() {
                    continue;
                }
            }
            let position = match &next.racers[ordinal].active {
                Some(active) => Some(next.position(&world, connection, persona, active)?),
                None => None,
            };
            let retained = position.is_some_and(|p| nearest(p, horizontal_squared) < VIEW * VIEW)
                || next.racers[ordinal].active.as_ref().is_some_and(|active| {
                    world
                        .ai_slot(connection, persona, active.slot)
                        .is_some_and(|slot| preserve.contains(&slot.participant))
                });
            // A chosen count also keeps a racer the native rules would drop,
            // and an added racer's car stays until it is handed back (with
            // no player at all, everything is retired as natively).
            let kept = (fill
                && position.is_some_and(|p| nearest(p, horizontal_squared) <= FILL_OUT * FILL_OUT))
                || (!focus.is_empty()
                    && next.racers[ordinal]
                        .active
                        .as_ref()
                        .is_some_and(|a| a.added && a.car.is_some()));
            let racer = &mut next.racers[ordinal];
            if focus.is_empty() {
                racer.region_active = false;
            } else if !retained && ordinal % 10 == next.cohort {
                racer.region_active = next.content.data.racers[ordinal]
                    .regions
                    .iter()
                    .any(|region| focus.iter().any(|f| region.contains(f.position)));
            }
            if !retained && !kept && !racer.region_active {
                next.retire(&mut world, connection, persona, ordinal, &mut changes)?;
                continue;
            }
            if next.racers[ordinal].active.is_none() {
                // Bounded publication activates at most one racer per tick.
                if changes.activated.is_some()
                    || world.ai_slot_count() >= ai::MAX_AI
                    || next.limit.is_some_and(|limit| next.own_count() >= limit)
                {
                    continue;
                }
                let seed = random.wrapping_add((ordinal as u32).wrapping_mul(0x9e37_79b9));
                if !next.activate(
                    &mut world,
                    connection,
                    persona,
                    ordinal,
                    seed,
                    false,
                    None,
                    &mut changes,
                )? {
                    continue;
                }
            }
            let Some(active) = next.racers[ordinal].active.clone() else {
                continue;
            };
            let distance = nearest(
                next.position(&world, connection, persona, &active)?,
                squared,
            );
            match active.car {
                Some(car) if distance > HANDOVER_OUT * HANDOVER_OUT => {
                    next.hand_back(&mut world, connection, persona, ordinal, car, &mut changes)?;
                }
                None if distance <= HANDOVER_IN * HANDOVER_IN
                    && changes.spawned.is_none()
                    && world.ai_count() < ai::MAX_AI =>
                {
                    next.hand_over(
                        &mut world,
                        &mut meshes,
                        connection,
                        persona,
                        ordinal,
                        &mut changes,
                    )?;
                }
                _ => {}
            }
        }
        // Imported map (+0x98), separate from authored racers (+0x60).
        // No primary region, activation cohort or host-side respawn applies.
        for (&key, adopted) in &self.adopted {
            let position = world
                .ai_vehicle_physics(connection, persona, adopted.car)?
                .decode([0.; 3])?
                .position;
            if preserve.contains(&adopted.ids.participant)
                || nearest(position, horizontal_squared) < VIEW * VIEW
            {
                continue;
            }
            next.remove_adopted(&mut world, connection, persona, key, *adopted, &mut changes)?;
        }
        if fill && !focus.is_empty() && changes.activated.is_none() {
            next.fill(&mut world, connection, persona, focus, random, &mut changes)?;
        }
        next.clock = Some(now);
        next.owner = Some((connection, persona));
        *self = next;
        *players = world;
        *registrations = meshes;
        Ok(changes)
    }

    /// Retire now what an advance without any focus retires: every active
    /// racer with its car, and every adopted racer, except the participants
    /// `preserved` by an active game mode. One transaction; the clock and
    /// cohort stay. A race Restart clears the world this way at its choice
    /// (E994 row 7001: the non-race vehicles deleted in the choice frame,
    /// 3.78 s before the teleport at row 7197; appendix 48 R7: every
    /// non-local vehicle within one host frame of the choice, 5/5 official
    /// Restarts). Which official cars were roaming racers is not decoded
    /// (no vehicle to racer binding); the rule covers every non-local car.
    pub fn retire_all(
        &mut self,
        players: &mut Players,
        connection: u8,
        persona: u64,
        preserved: &[u16],
    ) -> Result<Changes, Error> {
        if self.owner.is_some_and(|old| old != (connection, persona))
            || preserved.len() > ai::MAX_AI
        {
            return Err(Error::UnknownObject);
        }
        let mut preserve = BTreeSet::new();
        for &id in preserved {
            if !preserve.insert(id) || !players.owns_ai_participant(connection, persona, id) {
                return Err(Error::UnknownObject);
            }
        }
        let mut next = self.clone();
        let mut world = players.clone();
        let mut changes = Changes::default();
        for ordinal in 0..next.racers.len() {
            next.racers[ordinal].region_active = false;
            let kept = next.racers[ordinal].active.as_ref().is_some_and(|active| {
                world
                    .ai_slot(connection, persona, active.slot)
                    .is_some_and(|slot| preserve.contains(&slot.participant))
            });
            if !kept {
                next.retire(&mut world, connection, persona, ordinal, &mut changes)?;
            }
        }
        let adopted: Vec<(u64, Adopted)> = next
            .adopted
            .iter()
            .filter(|(_, a)| !preserve.contains(&a.ids.participant))
            .map(|(&key, &a)| (key, a))
            .collect();
        for (key, adopted) in adopted {
            next.remove_adopted(&mut world, connection, persona, key, adopted, &mut changes)?;
        }
        *self = next;
        *players = world;
        Ok(changes)
    }

    /// Remove an adopted racer's participant, actor and car.
    fn remove_adopted(
        &mut self,
        world: &mut Players,
        connection: u8,
        persona: u64,
        key: u64,
        adopted: Adopted,
        changes: &mut Changes,
    ) -> Result<(), Error> {
        let removed = world.remove_ai_slot(connection, persona, adopted.slot)?;
        changes.records.extend(removed.records);
        changes
            .leave
            .extend(removed.leave.into_iter().map(HostRpc::Participant));
        changes
            .leave
            .extend(removed.untracked.into_iter().map(HostRpc::WorldActivation));
        changes.deleted.extend(removed.deleted);
        self.authority.remove_group(key);
        self.adopted.remove(&key);
        Ok(())
    }

    fn key(&mut self) -> Result<u64, Error> {
        let key = self.next;
        if key >= crate::event_ai::KEY_START {
            return Err(Error::Bound);
        }
        self.next = key.checked_add(1).ok_or(Error::Bound)?;
        Ok(key)
    }

    /// Remove an active racer's participant, actor and car (native removal
    /// `04684040`). Nothing to do for an inactive racer.
    fn retire(
        &mut self,
        world: &mut Players,
        connection: u8,
        persona: u64,
        ordinal: usize,
        changes: &mut Changes,
    ) -> Result<(), Error> {
        let Some(active) = self.racers[ordinal].active.take() else {
            return Ok(());
        };
        let removed = world.remove_ai_slot(connection, persona, active.slot)?;
        changes.records.extend(removed.records);
        changes
            .leave
            .extend(removed.leave.into_iter().map(HostRpc::Participant));
        changes
            .leave
            .extend(removed.untracked.into_iter().map(HostRpc::WorldActivation));
        changes.deleted.extend(removed.deleted);
        if let Some(car) = active.car {
            self.authority.remove_group(car);
        }
        Ok(())
    }

    /// Below a chosen count, activate the inactive racer whose authored spawn
    /// is nearest a player, within [`FILL_IN`]. At the count, a racer of the
    /// game's own that the count holds back takes the place of the farthest
    /// racer kept only by the count (outside view and its region, without a
    /// car). Still at most one activation per tick.
    fn fill(
        &mut self,
        world: &mut Players,
        connection: u8,
        persona: u64,
        focus: &[Focus],
        random: u32,
        changes: &mut Changes,
    ) -> Result<(), Error> {
        let Some(limit) = self.limit else {
            return Ok(());
        };
        let nearest = |position: [f32; 3]| {
            focus
                .iter()
                .map(|f| horizontal_squared(f.position, position))
                .fold(f32::INFINITY, f32::min)
        };
        let (ordinal, added) = if self.own_count() < limit {
            let content = self.content.clone();
            let candidate = self
                .racers
                .iter()
                .zip(&content.data.racers)
                .enumerate()
                .filter(|(ordinal, (racer, _))| {
                    racer.active.is_none()
                        && !racer.stranded
                        && !self.recorded.contains_key(ordinal)
                })
                .map(|(ordinal, (_, authored))| (nearest(authored.position), ordinal))
                .filter(|&(distance, _)| distance <= FILL_IN * FILL_IN)
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let Some((_, ordinal)) = candidate else {
                return Ok(());
            };
            (ordinal, true)
        } else {
            let Some(waiting) = self
                .racers
                .iter()
                .position(|r| r.region_active && r.active.is_none() && !r.stranded)
            else {
                return Ok(());
            };
            let Some(retired) = self.farthest_unseen(focus, |r| !r.region_active)? else {
                return Ok(());
            };
            self.retire(world, connection, persona, retired, changes)?;
            (waiting, false)
        };
        if world.ai_slot_count() >= ai::MAX_AI {
            return Ok(());
        }
        let seed = random.wrapping_add((ordinal as u32).wrapping_mul(0x9e37_79b9));
        self.activate(
            world, connection, persona, ordinal, seed, added, None, changes,
        )?;
        Ok(())
    }

    /// RECORDED INPUT, replay only ([`recorded`]): keep `ordinal`'s racer
    /// active with the recorded persona and with a car. A racer this
    /// population had not activated, or had without a car, continues from
    /// the recorded creation position and gets its car there by the
    /// ordinary hand-over. A car the racer has by this population's own
    /// rules is handed back first (the recording's row creates the car;
    /// the new one follows on the next tick), unless no road is near the
    /// recorded position: then it stays. One activation and one hand-over
    /// per tick, as for every racer.
    #[allow(clippy::too_many_arguments)]
    fn hold(
        &mut self,
        world: &mut Players,
        registrations: &mut registrations::Registry,
        (connection, persona): (u8, u64),
        ordinal: usize,
        held: recorded::Held,
        random: u32,
        changes: &mut Changes,
    ) -> Result<(), Error> {
        if self.racers[ordinal]
            .active
            .as_ref()
            .is_some_and(|active| active.persona != held.persona)
        {
            self.retire(world, connection, persona, ordinal, changes)?;
            self.placed.remove(&ordinal);
        }
        if self.placed.get(&ordinal) == Some(&true) && self.racers[ordinal].active.is_none() {
            self.placed.remove(&ordinal);
        }
        if self.racers[ordinal].active.is_none() {
            if changes.activated.is_some() || world.ai_slot_count() >= ai::MAX_AI {
                return Ok(());
            }
            let seed = random.wrapping_add((ordinal as u32).wrapping_mul(0x9e37_79b9));
            if !self.activate(
                world,
                connection,
                persona,
                ordinal,
                seed,
                false,
                Some(held),
                changes,
            )? {
                return Ok(());
            }
            self.placed.insert(ordinal, true);
        }
        let graph = self.graph.clone();
        // The racer's own car from before the recording's creation row.
        if !self.placed.contains_key(&ordinal)
            && let Some(active) = &self.racers[ordinal].active
            && let Some(car) = active.car
        {
            let heading = active
                .wander
                .pose(&graph)
                .map_err(|_| Error::Shape)?
                .tangent;
            if active
                .wander
                .relocate(&graph, held.position, heading)
                .map_err(|_| Error::Shape)?
                .is_some()
            {
                self.hand_back(world, connection, persona, ordinal, car, changes)?;
            }
            return Ok(());
        }
        let active = self.racers[ordinal]
            .active
            .as_mut()
            .ok_or(Error::UnknownObject)?;
        if active.car.is_some() {
            return Ok(());
        }
        if let std::collections::btree_map::Entry::Vacant(placed) = self.placed.entry(ordinal) {
            let heading = active
                .wander
                .pose(&graph)
                .map_err(|_| Error::Shape)?
                .tangent;
            let Some(wander) = active
                .wander
                .relocate(&graph, held.position, heading)
                .map_err(|_| Error::Shape)?
            else {
                return Ok(());
            };
            active.wander = wander;
            placed.insert(false);
        }
        if changes.spawned.is_none() && world.ai_count() < ai::MAX_AI {
            self.hand_over(world, registrations, connection, persona, ordinal, changes)?;
        }
        Ok(())
    }

    /// The active racer farthest (horizontally) from every player among
    /// those `eligible`, without a car and outside view: one whose removal
    /// shows nothing.
    fn farthest_unseen(
        &self,
        focus: &[Focus],
        eligible: impl Fn(&Racer) -> bool,
    ) -> Result<Option<usize>, Error> {
        let mut farthest: Option<(f32, usize)> = None;
        for (ordinal, racer) in self.racers.iter().enumerate() {
            let Some(active) = &racer.active else {
                continue;
            };
            if active.car.is_some() || !eligible(racer) || self.recorded.contains_key(&ordinal) {
                continue;
            }
            let position = active
                .wander
                .pose(&self.graph)
                .map_err(|_| Error::Shape)?
                .position;
            let distance = focus
                .iter()
                .map(|f| horizontal_squared(f.position, position))
                .fold(f32::INFINITY, f32::min);
            if distance >= VIEW * VIEW && farthest.is_none_or(|(most, _)| distance > most) {
                farthest = Some((distance, ordinal));
            }
        }
        Ok(farthest.map(|(_, ordinal)| ordinal))
    }

    /// Create the racer's participant and actor at its authored spawn and start
    /// the host simulation there (native spawn `04683c70`). False when no road
    /// is near the spawn. `added`: activated for a chosen count. `held`
    /// (RECORDED INPUT, replay only): the recorded persona, at the recorded
    /// creation position in place of the authored spawn; the racer's own
    /// persona order and its stranded mark are left as they were.
    #[allow(clippy::too_many_arguments)]
    fn activate(
        &mut self,
        world: &mut Players,
        connection: u8,
        persona: u64,
        ordinal: usize,
        seed: u32,
        added: bool,
        held: Option<recorded::Held>,
        changes: &mut Changes,
    ) -> Result<bool, Error> {
        let content = self.content.clone();
        let racer = &content.data.racers[ordinal];
        let Some(wander) = Wander::start(
            &self.graph,
            held.map_or(racer.position, |held| held.position),
            racer.basis[2],
            Flags::from_goal(GOAL),
            NativeRandom::new(seed),
        )
        .map_err(|_| Error::Shape)?
        else {
            if held.is_none() {
                self.racers[ordinal].stranded = true;
            }
            return Ok(false);
        };
        let cursor = self.racers[ordinal].persona_cursor;
        let selected = match held {
            Some(held) => held.persona,
            None => racer.personas[cursor % racer.personas.len()],
        };
        let provider = &content.data.personas[selected];
        let personas = racer.personas.len();
        let slot = self.slots;
        if slot >= crate::event_ai::KEY_START {
            return Err(Error::Bound);
        }
        self.slots = slot.checked_add(1).ok_or(Error::Bound)?;
        let created = world
            .create_ai_slot(
                connection,
                persona,
                ai::Request {
                    key: slot,
                    name: provider.name.as_bytes().to_vec(),
                    flags: [true, true],
                    words: [provider.provider_index, provider.personality_index],
                    // Roaming racers use the full vehicle driving mode.
                    // The ambient-traffic mode selects different physics.
                    mode: 2,
                },
                content.data.managers,
            )?
            .ok_or(Error::DuplicateObject)?;
        changes.records.extend(created.records);
        changes
            .calls
            .extend(created.bound.add.map(HostRpc::Participant));
        changes.calls.extend(created.bound.bind.map(HostRpc::Actor));
        changes
            .calls
            .extend(created.bound.enter.map(HostRpc::Participant));
        changes.activated = Some(created.ids);
        if held.is_none() {
            self.racers[ordinal].persona_cursor = (cursor + 1) % personas;
        }
        self.racers[ordinal].active = Some(Active {
            slot,
            persona: selected,
            wander,
            car: None,
            added,
        });
        Ok(true)
    }

    /// Remove the client's car and continue the host simulation from its last
    /// reported pose. The participant and actor stay (E986).
    fn hand_back(
        &mut self,
        world: &mut Players,
        connection: u8,
        persona: u64,
        ordinal: usize,
        car: u64,
        changes: &mut Changes,
    ) -> Result<(), Error> {
        let motion = world
            .ai_vehicle_physics(connection, persona, car)?
            .decode([0.; 3])?;
        let removed = world.remove_ai_vehicle(connection, persona, car)?;
        changes.records.extend(removed.records);
        changes.deleted.extend(removed.deleted);
        // Official order: binding and goal cleared, then the reset-volume leave.
        changes
            .calls
            .extend(removed.untracked.into_iter().map(HostRpc::WorldActivation));
        self.authority.remove_group(car);
        let heading = if horizontal_squared(motion.velocity, [0.; 3]) > 1. {
            motion.velocity
        } else {
            vehicle::orientation::basis_from_quaternion(motion.quaternion)?[2]
        };
        let active = self.racers[ordinal]
            .active
            .as_mut()
            .ok_or(Error::UnknownObject)?;
        // A car left far from every road resumes where the host last had it.
        if let Some(wander) = active
            .wander
            .relocate(&self.graph, motion.position, heading)
            .map_err(|_| Error::Shape)?
        {
            active.wander = wander;
        }
        active.car = None;
        Ok(())
    }

    /// Create a car for an active racer at its simulated pose, already moving
    /// at the wander speed along the road, and hand it to the client.
    fn hand_over(
        &mut self,
        world: &mut Players,
        registrations: &mut registrations::Registry,
        connection: u8,
        persona: u64,
        ordinal: usize,
        changes: &mut Changes,
    ) -> Result<(), Error> {
        let active = self.racers[ordinal]
            .active
            .clone()
            .ok_or(Error::UnknownObject)?;
        let pose = active.wander.pose(&self.graph).map_err(|_| Error::Shape)?;
        let basis = road_basis(pose.tangent).ok_or(Error::Shape)?;
        let locator =
            std::array::from_fn(|i| pose.position[i] + basis[0][i] * LANE_OFFSET * pose.width);
        let content = self.content.clone();
        let provider = &content.data.personas[active.persona];
        let key = self.key()?;
        let attached = vehicle_content::ai::attach(
            &content.vehicles,
            world,
            registrations,
            &mut self.authority,
            (connection, persona),
            active.slot,
            vehicle_content::ai::Spawn {
                key,
                manager_scene: content.data.managers.scene,
                provider,
                preset: &content.presets[active.persona],
                locator,
                basis,
                speed: WANDER_SPEED,
                placement: vehicle_content::Placement::Rival,
            },
        )?;
        changes.messages.extend(attached.messages);
        changes.records.extend(attached.records);
        changes
            .calls
            .push(HostRpc::WorldActivation(attached.tracked));
        let (goal, assigned) = world.start_ai_wander_goal(connection, persona, key, GOAL)?;
        changes.records.extend([goal, assigned]);
        changes.spawned = Some(attached.ids);
        if let Some(active) = &mut self.racers[ordinal].active {
            active.car = Some(key);
        }
        Ok(())
    }
}

/// Right, up and forward axes of a car on a road with tangent `forward`: up is
/// world up made perpendicular to the road, so the car follows its slope.
fn road_basis(forward: [f32; 3]) -> Option<[[f32; 3]; 3]> {
    let forward = normalized(forward)?;
    let up = normalized([
        -forward[1] * forward[0],
        1. - forward[1] * forward[1],
        -forward[1] * forward[2],
    ])?;
    let right = [
        up[1] * forward[2] - up[2] * forward[1],
        up[2] * forward[0] - up[0] * forward[2],
        up[0] * forward[1] - up[1] * forward[0],
    ];
    Some([right, up, forward])
}

fn normalized(v: [f32; 3]) -> Option<[f32; 3]> {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (length.is_finite() && length > 1e-3).then(|| v.map(|c| c / length))
}

fn horizontal_squared(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)
}

fn squared(a: [f32; 3], b: [f32; 3]) -> f32 {
    horizontal_squared(a, b) + (a[1] - b[1]).powi(2)
}

#[cfg(test)]
pub(crate) mod tests;
