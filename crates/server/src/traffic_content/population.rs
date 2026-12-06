// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Session-owned ambient traffic with installed roads and native population rules.
use nfs_content::traffic::Content;
use nfs_world::{
    content::bindings::{Bindings, Level, name_key},
    participants::HostRpc,
    replication::{
        Error, Record,
        entity::creation::{Asset, Catalog, Content as EntityContent, Parent, Prefix},
        players::{Players, ai},
        traffic, vehicle,
    },
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

mod policy;
pub use policy::{Focus, INNER, OUTER};

#[cfg(test)]
pub(crate) mod tests;

/// Traffic shares the world's AI budget but leaves room for every rival car
/// a player can choose, even at the largest traffic amount.
pub const MAX_CARS: usize = ai::MAX_AI - crate::ai_settings::RIVAL_CAR_RESERVE;
/// Disjoint host identity ranges for ambient traffic and roaming rivals.
/// These are server bookkeeping keys, never client object IDs.
pub(crate) const RIVAL_KEY_START: u64 = 1 << 40;

/// Police (#409). The official host creates every cop with its car: a
/// Participant named after a cop persona, an Actor with flags `true, true`,
/// words `[persona, 1]` and mode 1, a police car and its police goals
/// (outlaw-drag 808.280 row 40637, cop 2257: one LookForLawbreakersGoal
/// `{target 0, flag true}`; the cop signature holds for every cop of the
/// six captures, police-r4 trace `cop-rows`), then binds it like traffic
/// plus the Cops sub-level's selector 12 method 0 `[Cops, cop]` (row
/// 40648), method 1 at its removal. The persona names are the installed
/// `layer14_ai_cop_personas_schematic` ones; that word_a 0 names
/// `SlowCopCrownVic` (15 bytes, as 2257's name) is INFERRED from their
/// order.
///
/// The cop pool (police-r8 trace 0, `population`; research note "Pursuit
/// specification" §11.30). TRACED in the client's host code: the
/// CopDispatchManager's spawn loop 0x144618160 walks a free-slot list
/// (`dm+0x218`) and fills a slot only when a spawn point passes its checks;
/// a placed cop leaves its slot off the list until its despawn 0x144618920
/// pushes it back, so the live cops never exceed the slot count, every
/// removal is refilled by a later update (411 of 412 official adds refill an
/// earlier removal, 244 within 0.5 s) and a slot whose every candidate fails
/// stays empty and is retried (refills up to 324 s late; long pursuits
/// drain the pool to 0). A candidate inside any human's 400 m view is
/// skipped (0x144618273-0x1446182b9). Pursuits spawn no extra cops: the
/// cops of a pursuit come from the pool (police-r8 trace 0, inferred 4).
///
/// CONSTRUCTED: the slot count [`COP_POOL`] (who fills `dm+0x218` is not
/// traced; the captures show 4 (outlaw-drag, Manu), 3 (E1026) and 2
/// (outlaw-medium-long, MRO)); the candidates, which are the traffic roads
/// near the first focus point (the official ones are the `D?_Cops` patrol
/// splines and points with their AutoSpawn, RequiredHeat and random start
/// index, which the server content does not load: NOT MODELLED); the view
/// position, which is the human's car (the client's camera is not known to
/// the host). A cop leaves only by the dispatch manager's despawn rule
/// ([`crate::pursuit::dispatch`] S6, [`Population::set_despawnable`]), or
/// with every car when the player leaves the world.
///
/// A cop S6 despawns while a live pursuit's ghost names it
/// ([`Population::hold_cops`]) departs as officially: its goals, actor and
/// car are deleted with its Cops selector 12 method 1, its slot is free,
/// and its participant stays until no pursuit names it
/// (`Players::depart_ai_vehicle`). Official rows: drag ep4's creation cop
/// 4046, dropped at +36.993 s (row 76509), loses its LookForLawbreakersGoal
/// 6536, its Cops bind (`s12 m1 [Cops, 4046]`) and its actor and vehicle at
/// +61.597-61.697 s (rows 77792-77796) and its participant with the mode
/// (row 146013); 4355, 5391, 5386, 5426, 4047, 5698, 6586, 33, 5354 and
/// 8146 take the same `s12 m1` in their vehicle's row
/// (`police-r4-trace/cop-rows/pursuit-tl/pursuit-tl-outlaw-drag.tsv`). So
/// the cops bound to the Cops sub-level (`s12 m0` less `m1`) never exceed
/// the slots, as in every capture (police-r8 trace 0). INFERRED: the
/// participant's live-state, reset-volume and manager leaves at the
/// departure (the rows above are filtered to cop objects; the departed
/// racer's path, E994, is taken); the participant's deletion at the first
/// traffic advance after the last ghost naming it is gone (officially in
/// the mode's deletion row). Before (police-r11 fix0) such a cop kept its
/// car and its slot was refilled, so the bound cops grew past the slots
/// (run-fix0 drag ep4: six live with three slots; review police-r11-1).
///
/// DIVERGENCE (a stand-in, not the official cop): the pool's cops are cars
/// of the traffic Crown Victoria bundle below, which the server already
/// registers and delegates, with the cop signature. Officially every cop
/// rides the player Crown Victoria bundle 340685177 or the player Charger
/// SRT8 bundle on a sub-level the host creates for it (MRO row 152678,
/// TT020 ep4: SubLevel content key 340685177, then the cop's vehicle on
/// it). The traffic loop's own Crown Victorias are plain traffic, as
/// officially (Actor word_b 65535, 7-9 byte names in MRO, Manu and E1026;
/// police-r4 trace `cop-authority/summary-vehicle-bundles.txt`). NOT
/// MODELLED: the player-bundle cops, the patrol route goals and the
/// drivingdataacquisition (4) and drivingstylescoring (10) binds.
pub const POLICE_BUNDLE: u32 = 1_665_430_855;
pub const COPS_SCENE: u32 = 1_909_634_446;
pub const COP_PERSONA: &str = "SlowCopCrownVic";
pub const COP_PERSONA_INDEX: u16 = 0;
/// The cop slots of a session (CONSTRUCTED inside the evidenced 2-4; see
/// the docs above).
pub const COP_POOL: usize = 3;
/// A spawn candidate inside this many metres of any human is skipped
/// (TRACED, police-r7 dispatch trace: the 400 m view of 0x144618273).
/// Measured in 3D, as the traced squared distance.
pub const COP_VIEW_RADIUS: f32 = 400.;
pub const COPS_BIND_SELECTOR: u16 = 12;

pub struct Input<'a> {
    pub now: u64,
    pub focus: &'a [Focus],
    pub random: [u32; 2],
}

#[derive(Clone, Debug, PartialEq)]
struct Timer {
    elapsed: f32,
    interval: f32,
}

#[derive(Clone, Debug)]
struct Car {
    /// A cop: its participant (bound to the Cops sub-level).
    cop: Option<u16>,
    anchor: [f32; 3],
    velocity: [f32; 3],
    forward: [f32; 3],
    road: usize,
    born: u64,
}

#[derive(Clone, Debug)]
pub struct Population {
    bindings: Bindings,
    catalogs: BTreeMap<u32, Level>,
    authority: vehicle::authority::Registry,
    policy: Arc<policy::Policy>,
    cars: BTreeMap<u64, Car>,
    road_counts: BTreeMap<usize, u32>,
    timers: BTreeMap<u16, Timer>,
    persona_cursor: usize,
    next: u64,
    clock: u64,
    owner: Option<(u8, u64)>,
    /// Player-chosen amount, percent of the original traffic (100 default).
    traffic_percent: u16,
    /// The vehicle bundle whose cars are cops ([`POLICE_BUNDLE`]).
    police: u32,
    /// Cops a live pursuit names: a despawn takes only their car and actor
    /// ([`Self::hold_cops`]).
    held: BTreeSet<u16>,
    /// Cops the dispatch manager's S6 rule despawns at the next advance
    /// ([`Self::set_despawnable`]).
    despawn: BTreeSet<u16>,
    /// Departed cops (spawn key to participant): car and actor gone, the
    /// participant kept while a pursuit names it (module docs).
    departed: BTreeMap<u64, u16>,
}

#[derive(Clone, Debug, Default)]
pub struct Changes {
    pub leave: Vec<HostRpc>,
    pub records: Vec<Record>,
    pub calls: Vec<HostRpc>,
    pub deleted: Vec<u16>,
    pub spawned: Option<ai::Ids>,
}

#[derive(Clone, Debug)]
struct Placement {
    spline: usize,
    persona: usize,
    born: u64,
    pose: vehicle::initialize::Pose,
    /// A pool cop (the cop signature and the Cops bind) rather than traffic.
    cop: bool,
}

impl Population {
    pub fn new(bindings: Bindings, content: &Content) -> Result<Self, Error> {
        let gameplay = bindings
            .root_child(content.managers.scene)
            .map_err(|_| Error::Shape)?;
        if gameplay.id >= 2048 {
            return Err(Error::Bound);
        }
        for definition in content.vehicles.values() {
            let key = name_key(definition.bundle.as_bytes()).map_err(|_| Error::Shape)?;
            let bundle = bindings
                .root_child(key)
                .map_err(|_| Error::Shape)?
                .bundle_id;
            asset_bundle(bundle)?;
        }
        let levels = bindings.hierarchy();
        let mut catalogs = BTreeMap::new();
        for road in &content.splines {
            let mut matches = levels
                .iter()
                .filter(|level| level.content_key == road.scene);
            let level = *matches.next().ok_or(Error::UnknownObject)?;
            if matches.next().is_some() || level.id >= 2048 {
                return Err(Error::Shape);
            }
            catalogs.insert(road.scene, level);
        }
        Ok(Self {
            bindings,
            catalogs,
            authority: vehicle::authority::Registry::default(),
            policy: Arc::new(policy::Policy::new(content)?),
            cars: BTreeMap::new(),
            road_counts: BTreeMap::new(),
            timers: BTreeMap::new(),
            persona_cursor: 0,
            next: 1,
            clock: 0,
            owner: None,
            traffic_percent: 100,
            police: POLICE_BUNDLE,
            held: BTreeSet::new(),
            despawn: BTreeSet::new(),
            departed: BTreeMap::new(),
        })
    }

    /// Scale the original traffic by `percent` (0 turns traffic off).
    pub fn with_traffic_percent(mut self, percent: u16) -> Self {
        self.set_traffic_percent(percent);
        self
    }

    /// Change the amount while the session runs; the next spawn decision
    /// uses it. Cars above a lower amount retire as they leave the retain
    /// range, never in view.
    pub fn set_traffic_percent(&mut self, percent: u16) {
        self.traffic_percent = percent;
    }

    pub fn traffic_percent(&self) -> u16 {
        self.traffic_percent
    }

    /// The cops a pursuit names (its ghosts reference their participants):
    /// a held cop [`Self::set_despawnable`] lists departs (its car and actor
    /// go, its participant stays) instead of leaving whole, and a departed
    /// cop's participant is deleted once it is no longer held. An advance
    /// without a focus still retires them all.
    pub fn hold_cops(&mut self, cops: BTreeSet<u16>) {
        self.held = cops;
    }
    /// The cops the dispatch manager despawns at the next advance (S6,
    /// [`crate::pursuit::dispatch::Dispatch::despawnable`]: released, no
    /// holds, 400 m or more from every human). A cop leaves the pool only
    /// this way (whole, or departing when held: [`Self::hold_cops`]), or
    /// with every car when the advance has no focus; the traffic's distance
    /// retirement never takes a cop. Its slot is filled again by a later
    /// advance ([`COP_POOL`]).
    pub fn set_despawnable(&mut self, cops: BTreeSet<u16>) {
        self.despawn = cops;
    }
    /// The departed cops' participants: no car, kept while held.
    pub fn departed_cops(&self) -> Vec<u16> {
        self.departed.values().copied().collect()
    }
    /// The live cops' participants.
    pub fn cops(&self) -> Vec<u16> {
        self.cars.values().filter_map(|car| car.cop).collect()
    }
    /// The live cops' participants with their position and velocity (m/s)
    /// as the host kept them at its last advance (the client's latest
    /// report then), for the pursuit's chase list and busting meter.
    pub fn cop_motions(&self) -> Vec<(u16, [f32; 3], [f32; 3])> {
        self.cars
            .values()
            .filter_map(|car| Some((car.cop?, car.anchor, car.velocity)))
            .collect()
    }
    /// The live cops' participants with their position and forward axis at
    /// the last advance (the dispatch manager's facing check).
    pub fn cop_poses(&self) -> Vec<(u16, [f32; 3], [f32; 3])> {
        self.cars
            .values()
            .filter_map(|car| Some((car.cop?, car.anchor, car.forward)))
            .collect()
    }
    /// A car of this population (traffic or cop), by spawn key.
    pub fn owns(&self, key: u64) -> bool {
        self.cars.contains_key(&key)
    }
    /// The spawn key of a live cop, for its goals.
    pub fn cop_key(&self, cop: u16) -> Option<u64> {
        self.cars
            .iter()
            .find_map(|(&key, car)| (car.cop == Some(cop)).then_some(key))
    }

    pub fn count(&self) -> usize {
        self.cars.len()
    }

    pub fn delegated(&self, world: &Players, connection: u8, persona: u64) -> BTreeMap<u16, u64> {
        if self.owner != Some((connection, persona)) {
            return BTreeMap::new();
        }
        self.cars
            .keys()
            .filter_map(|&key| {
                world
                    .ai_ids(connection, persona, key)
                    .map(|ids| (ids.vehicle, key))
            })
            .collect()
    }

    /// Every car's spawn key, world position and forward axis, for the
    /// launcher's map: the client's latest report, or the pose the host kept
    /// at its last advance when the report does not decode.
    pub fn poses(
        &self,
        world: &Players,
        connection: u8,
        persona: u64,
    ) -> Vec<(u64, [[f32; 3]; 2])> {
        if self.owner != Some((connection, persona)) {
            return Vec::new();
        }
        self.cars
            .iter()
            .map(|(&key, car)| {
                let reported = world
                    .ai_vehicle_physics(connection, persona, key)
                    .and_then(|physics| physics.decode([0.; 3]))
                    .and_then(|motion| {
                        let basis = vehicle::orientation::basis_from_quaternion(motion.quaternion)?;
                        Ok([motion.position, basis[2]])
                    });
                (key, reported.unwrap_or([car.anchor, car.forward]))
            })
            .collect()
    }

    /// The caller commits this transaction only after reserving its outbound
    /// sections. Regressing time, incomplete content and late manager errors
    /// preserve both the world namespace and population counters.
    pub fn advance(
        &mut self,
        players: &mut Players,
        connection: u8,
        persona: u64,
        content: &Content,
        input: Input<'_>,
    ) -> Result<Changes, Error> {
        let Input { now, focus, random } = input;
        if now < self.clock || focus.len() > 128 {
            return Err(Error::Bound);
        }
        let mut ids = BTreeSet::new();
        for point in focus {
            point.validate()?;
            if !ids.insert(point.id) {
                return Err(Error::DuplicateObject);
            }
        }
        if self
            .owner
            .is_some_and(|owner| owner != (connection, persona))
        {
            return Err(Error::UnknownObject);
        }
        let mut next = self.clone();
        let mut world = players.clone();
        let mut changes = Changes::default();
        for (&key, car) in &mut next.cars {
            let motion = world
                .ai_vehicle_physics(connection, persona, key)?
                .decode([0.; 3])?;
            car.anchor = motion.position;
            car.velocity = motion.velocity;
            car.forward = vehicle::orientation::basis_from_quaternion(motion.quaternion)?[2];
        }
        let retire: Vec<_> = next
            .cars
            .iter()
            .filter(|(_, car)| {
                focus.is_empty()
                    || match car.cop {
                        // A cop leaves by the dispatch manager's despawn
                        // rule only (S6).
                        Some(cop) => self.despawn.contains(&cop),
                        None => {
                            now - car.born > 2000 && !focus.iter().any(|p| p.retains(car.anchor))
                        }
                    }
            })
            .map(|(&key, _)| key)
            .collect();
        for key in retire {
            match next.cars.get(&key).and_then(|car| car.cop) {
                // A cop a pursuit names departs: its participant stays.
                Some(cop) if !focus.is_empty() && self.held.contains(&cop) => {
                    tracing::info!(cop, "cop departed: car and actor deleted, participant held");
                    next.depart(&mut world, connection, persona, key, &mut changes)?;
                }
                Some(cop) => {
                    tracing::info!(cop, despawn = self.despawn.contains(&cop), "cop retired");
                    next.remove(&mut world, connection, persona, key, &mut changes)?;
                }
                None => next.remove(&mut world, connection, persona, key, &mut changes)?,
            }
        }
        // A departed cop's participant goes once no pursuit names it.
        let released: Vec<_> = next
            .departed
            .iter()
            .filter(|(_, cop)| focus.is_empty() || !self.held.contains(cop))
            .map(|(&key, &cop)| (key, cop))
            .collect();
        for (key, cop) in released {
            tracing::info!(cop, "departed cop's participant deleted");
            next.release(&mut world, connection, persona, key, &mut changes)?;
        }
        next.timers.retain(|id, _| ids.contains(id));
        for point in focus {
            let timer = next
                .timers
                .entry(point.id)
                .and_modify(|t| t.elapsed += (now - self.clock) as f32 * 0.001)
                .or_insert(Timer {
                    elapsed: 0.,
                    interval: 1.,
                });
            if changes.spawned.is_some()
                || next.cars.len() >= MAX_CARS
                || world.ai_count() >= ai::MAX_AI
                || timer.elapsed <= timer.interval
            {
                continue;
            }
            timer.elapsed -= timer.interval;
            let query = next.policy.query(point, next.traffic_percent);
            if query.target == 0 {
                // Traffic turned off by the player.
                continue;
            }
            let nearby = next.policy.nearby(point, &next.cars);
            timer.interval = policy::interval(nearby, query.target, next.traffic_percent);
            if nearby >= query.target {
                continue;
            }
            if let Some(candidate) =
                next.policy
                    .select(&query, point, focus, &next.cars, &next.road_counts, random)
                && let Some((selected, cursor)) =
                    next.policy.persona(candidate.road, next.persona_cursor)
            {
                let placement = Placement {
                    spline: candidate.road,
                    persona: selected,
                    born: now,
                    pose: vehicle::initialize::Pose {
                        position: candidate.position,
                        basis: candidate.basis,
                        origin: [0.; 3],
                    },
                    // The traffic's Crown Victorias are traffic (module docs).
                    cop: false,
                };
                next.spawn(
                    &mut world,
                    connection,
                    persona,
                    content,
                    placement,
                    &mut changes,
                )?;
                next.persona_cursor = cursor;
            }
        }
        // The cop pool (module docs): a free slot is filled by one cop per
        // advance, at the first candidate from a random start that lies
        // outside every human's 400 m view; with none, the slot stays empty
        // until a later advance. A departed cop has left its slot.
        let live_cops = next.cars.values().filter(|car| car.cop.is_some()).count();
        if live_cops < COP_POOL
            && changes.spawned.is_none()
            && next.cars.len() < MAX_CARS
            && world.ai_count() < ai::MAX_AI
            && world.objects().scene(COPS_SCENE).is_some()
            && let Some(point) = focus.first()
            && let Some(police) = police_persona(content, next.police)
        {
            let query = next.policy.query(point, 100);
            if let Some(candidate) = next.policy.outside_views(&query, focus, random[0]) {
                let placement = Placement {
                    spline: candidate.road,
                    persona: police,
                    born: now,
                    pose: vehicle::initialize::Pose {
                        position: candidate.position,
                        basis: candidate.basis,
                        origin: [0.; 3],
                    },
                    cop: true,
                };
                tracing::info!(live_cops, at = ?candidate.position, "cop pool slot filled");
                next.spawn(
                    &mut world,
                    connection,
                    persona,
                    content,
                    placement,
                    &mut changes,
                )?;
            }
        }
        next.clock = now;
        next.owner = Some((connection, persona));
        *self = next;
        *players = world;
        Ok(changes)
    }

    /// Retire every car now, whatever its age or distance: the cars an
    /// advance without a focus would retire, in one transaction. A race
    /// Restart clears the world this way at its choice (E994 row 7001: the
    /// non-race vehicles deleted in the choice frame, 0.105 s after the
    /// request and 3.78 s before the teleport at row 7197; appendix 48 R7:
    /// every non-local vehicle within one host frame of the choice, 5/5
    /// official Restarts). The next advance with a focus repopulates.
    pub fn retire_all(
        &mut self,
        players: &mut Players,
        connection: u8,
        persona: u64,
    ) -> Result<Changes, Error> {
        if self
            .owner
            .is_some_and(|owner| owner != (connection, persona))
        {
            return Err(Error::UnknownObject);
        }
        let mut next = self.clone();
        let mut world = players.clone();
        let mut changes = Changes::default();
        let keys: Vec<u64> = next.cars.keys().copied().collect();
        for key in keys {
            next.remove(&mut world, connection, persona, key, &mut changes)?;
        }
        let departed: Vec<u64> = next.departed.keys().copied().collect();
        for key in departed {
            next.release(&mut world, connection, persona, key, &mut changes)?;
        }
        *self = next;
        *players = world;
        Ok(changes)
    }

    /// Remove one car with its participant: the leaves go before the
    /// deletion (`changes.leave`).
    fn remove(
        &mut self,
        world: &mut Players,
        connection: u8,
        persona: u64,
        key: u64,
        changes: &mut Changes,
    ) -> Result<(), Error> {
        if let Some(cop) = self.cars.get(&key).and_then(|car| car.cop)
            && let Some(scene) = world.objects().scene(COPS_SCENE)
        {
            changes.leave.push(HostRpc::GameMode(
                crate::event_logic::call(
                    world.objects(),
                    scene,
                    COPS_BIND_SELECTOR,
                    1,
                    Some(cop),
                    nfs_world::game_mode::Arguments::None,
                )
                .map_err(|_| Error::Shape)?,
            ));
        }
        let removed = world.remove_ai_vehicle(connection, persona, key)?;
        changes.records.extend(removed.records);
        changes
            .leave
            .extend(removed.leave.into_iter().map(HostRpc::Participant));
        changes
            .leave
            .extend(removed.untracked.into_iter().map(HostRpc::WorldActivation));
        changes.deleted.extend(removed.deleted);
        let car = self.cars.remove(&key).ok_or(Error::UnknownObject)?;
        let count = self
            .road_counts
            .get_mut(&car.road)
            .ok_or(Error::UnknownObject)?;
        *count = count.checked_sub(1).ok_or(Error::Shape)?;
        self.authority.remove_group(key);
        Ok(())
    }

    /// A held cop departs (module docs): its Cops release goes first, then
    /// the live-state and reset-volume leaves, and its goals, actor and car
    /// are deleted; the participant stays ([`Self::release`]).
    fn depart(
        &mut self,
        world: &mut Players,
        connection: u8,
        persona: u64,
        key: u64,
        changes: &mut Changes,
    ) -> Result<(), Error> {
        let cop = self
            .cars
            .get(&key)
            .and_then(|car| car.cop)
            .ok_or(Error::UnknownObject)?;
        let scene = world
            .objects()
            .scene(COPS_SCENE)
            .ok_or(Error::UnknownObject)?;
        changes.leave.push(HostRpc::GameMode(
            crate::event_logic::call(
                world.objects(),
                scene,
                COPS_BIND_SELECTOR,
                1,
                Some(cop),
                nfs_world::game_mode::Arguments::None,
            )
            .map_err(|_| Error::Shape)?,
        ));
        let removed = world.depart_ai_vehicle(connection, persona, key)?;
        changes.records.extend(removed.records);
        changes
            .leave
            .extend(removed.leave.into_iter().map(HostRpc::Participant));
        changes
            .leave
            .extend(removed.untracked.into_iter().map(HostRpc::WorldActivation));
        changes.deleted.extend(removed.deleted);
        let car = self.cars.remove(&key).ok_or(Error::UnknownObject)?;
        let count = self
            .road_counts
            .get_mut(&car.road)
            .ok_or(Error::UnknownObject)?;
        *count = count.checked_sub(1).ok_or(Error::Shape)?;
        self.authority.remove_group(key);
        self.departed.insert(key, cop);
        Ok(())
    }

    /// Delete a departed cop's participant ([`Self::depart`]).
    fn release(
        &mut self,
        world: &mut Players,
        connection: u8,
        persona: u64,
        key: u64,
        changes: &mut Changes,
    ) -> Result<(), Error> {
        self.departed.remove(&key).ok_or(Error::UnknownObject)?;
        let removed = world.remove_ai_slot(connection, persona, key)?;
        changes.records.extend(removed.records);
        changes
            .leave
            .extend(removed.leave.into_iter().map(HostRpc::Participant));
        changes
            .leave
            .extend(removed.untracked.into_iter().map(HostRpc::WorldActivation));
        changes.deleted.extend(removed.deleted);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn(
        &mut self,
        world: &mut Players,
        connection: u8,
        persona: u64,
        content: &Content,
        placement: Placement,
        changes: &mut Changes,
    ) -> Result<(), Error> {
        let selected = content
            .personas
            .get(placement.persona)
            .ok_or(Error::Shape)?;
        let definition = content
            .vehicles
            .get(&selected.vehicle)
            .ok_or(Error::Shape)?;
        let content_key = name_key(definition.bundle.as_bytes()).map_err(|_| Error::Shape)?;
        let cops = if placement.cop {
            if content_key != self.police {
                return Err(Error::Shape);
            }
            Some(
                world
                    .objects()
                    .scene(COPS_SCENE)
                    .ok_or(Error::UnknownObject)?,
            )
        } else {
            None
        };
        let registration = self
            .bindings
            .root_child(content_key)
            .map_err(|_| Error::Shape)?;
        let parent = world
            .objects()
            .scene(content_key)
            .ok_or(Error::UnknownObject)?;
        let blueprint = world
            .objects()
            .scene(content.managers.scene)
            .ok_or(Error::UnknownObject)?;
        let key = self.next;
        if key >= RIVAL_KEY_START {
            return Err(Error::Bound);
        }
        let components = definition
            .profile
            .kinds()
            .iter()
            .enumerate()
            .filter(|(_, kind)| matches!(kind, vehicle::Kind::FourBit))
            .map(|(i, _)| {
                key.checked_mul(512)
                    .and_then(|v| v.checked_add(i as u64 + 1))
                    .ok_or(Error::Bound)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let body = super::construct(
            definition,
            super::Request {
                pose: placement.pose,
                speed: 0.,
                authority_group: key,
                authority_components: &components,
            },
            &mut self.authority,
        )?;
        let asset = Asset {
            bundle: asset_bundle(registration.bundle_id)?,
            type_id: definition.asset_type,
            local_index: definition.asset_index,
        };
        let entity_content = EntityContent::new(
            vec![Catalog::new(asset.bundle, &definition.catalog)?],
            vec![],
        )?
        .with_vehicles(vec![(asset, definition.profile.clone())])?;
        let spawned = world
            .spawn_ai_vehicle(
                connection,
                persona,
                match cops {
                    Some(_) => ai::Request {
                        key,
                        name: COP_PERSONA.as_bytes().to_vec(),
                        flags: [true, true],
                        words: [COP_PERSONA_INDEX, 1],
                        mode: 1,
                    },
                    None => ai::Request {
                        key,
                        name: selected.name.as_bytes().to_vec(),
                        flags: [true, true],
                        words: [selected.index, u16::MAX],
                        mode: 0,
                    },
                },
                vehicle::EntityCreation {
                    prefix: Prefix {
                        parent: Some(Parent {
                            reference: Some(parent),
                        }),
                        blueprint,
                        sub_id: 2,
                        owner: None,
                        asset,
                    },
                    body,
                },
                &entity_content,
            )?
            .ok_or(Error::DuplicateObject)?;
        changes.records.extend(spawned.records);
        let bound = world.bind_ai_managers(connection, persona, key, content.managers)?;
        changes.calls.extend(bound.add.map(HostRpc::Participant));
        changes.calls.extend(bound.bind.map(HostRpc::Actor));
        if let Some(scene) = cops {
            changes.calls.push(HostRpc::GameMode(
                crate::event_logic::call(
                    world.objects(),
                    scene,
                    COPS_BIND_SELECTOR,
                    0,
                    Some(spawned.ids.participant),
                    nfs_world::game_mode::Arguments::None,
                )
                .map_err(|_| Error::Shape)?,
            ));
        }
        changes.calls.extend(bound.enter.map(HostRpc::Participant));
        changes
            .calls
            .extend(bound.tracked.map(HostRpc::WorldActivation));
        let spline = content.splines.get(placement.spline).ok_or(Error::Shape)?;
        let level = self
            .catalogs
            .get(&spline.scene)
            .ok_or(Error::UnknownObject)?;
        world
            .objects()
            .scene(spline.scene)
            .ok_or(Error::UnknownObject)?;
        // A cop takes the targetless LookForLawbreakersGoal alone, without
        // the traffic route goal (cop 2257's shape). INFERRED choice: other
        // official cops also carry a TrafficGoal on a `D*_Cops` level (MRO
        // 6866, outlaw-drag row 39386); which shape applies, and whether a
        // cop without a route goal drives, is untraced.
        let (goal, assigned) = if cops.is_some() {
            world.start_ai_police_goal(connection, persona, key)?
        } else {
            world.start_ai_traffic_goal(
                connection,
                persona,
                key,
                traffic::Initial {
                    asset: Asset {
                        bundle: level.id,
                        type_id: content.spline_class,
                        local_index: spline.index,
                    },
                    catalog: Catalog::new(
                        level.id,
                        &[(content.spline_class, spline.catalog_count)],
                    )?,
                    allocation_serial: 0,
                    asset_mode: 2,
                },
            )?
        };
        changes.records.extend([goal, assigned]);
        changes.spawned = Some(spawned.ids);
        self.next = key.checked_add(1).ok_or(Error::Bound)?;
        self.cars.insert(
            key,
            Car {
                cop: cops.map(|_| spawned.ids.participant),
                anchor: placement.pose.position,
                velocity: [0.; 3],
                forward: placement.pose.basis[2],
                road: placement.spline,
                born: placement.born,
            },
        );
        *self.road_counts.entry(placement.spline).or_default() += 1;
        Ok(())
    }
}

/// The first traffic persona whose vehicle sits in the police bundle.
fn police_persona(content: &Content, police: u32) -> Option<usize> {
    content.personas.iter().position(|persona| {
        content
            .vehicles
            .get(&persona.vehicle)
            .and_then(|definition| name_key(definition.bundle.as_bytes()).ok())
            == Some(police)
    })
}

fn asset_bundle(stream: u16) -> Result<u16, Error> {
    let asset = stream.checked_sub(3).ok_or(Error::Shape)?;
    if asset >= 2048 || asset == 2003 {
        return Err(Error::Bound);
    }
    Ok(asset)
}
pub(super) fn distance_squared(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.into_iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum()
}
fn horizontal_distance_squared(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)
}
pub(super) fn road_basis(a: [f32; 3], b: [f32; 3]) -> Option<[[f32; 3]; 3]> {
    let mut forward = std::array::from_fn::<_, 3, _>(|i| b[i] - a[i]);
    forward[1] = 0.;
    let length = forward.iter().map(|v| v * v).sum::<f32>().sqrt();
    if !length.is_finite() || length < 0.01 {
        return None;
    }
    forward = forward.map(|v| v / length);
    Some([[forward[2], 0., -forward[0]], [0., 1., 0.], forward])
}
