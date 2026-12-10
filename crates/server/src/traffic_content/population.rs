// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Session-owned ambient traffic with installed roads and native population rules.
use nfs_content::pursuit::slots::{CopSlots, CopVehicle, PATROL_CLASS};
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
    collections::{BTreeMap, BTreeSet, VecDeque},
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
/// 40648), method 1 at its removal. The slot's linked provider selects a
/// driver and car from the installed police PersonaSet. The first actor word
/// is that driver's set ordinal and the second is its personality ordinal.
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
/// The candidates (police-r12 trace item 2; [`Population::set_cop_slots`],
/// `nfs_content::pursuit::slots`): the CopSpawnPoints and CopSpawnPatrols
/// the four `D?_Cops` sub-levels link, a free list walked in order. A point
/// needs AutoSpawn and to lie outside every human's view; a patrol takes,
/// from a random start among its 8 arc-length samples, the first sample
/// [`COP_VIEW_RADIUS`] or more from every human horizontally, and its cop
/// gets the patrol's TrafficGoal `(D?_Cops, 5373, local index)` with a
/// LookForLawbreakersGoal `{0, true}` (official E1210/E1211: bundle 135,
/// catalog count 8, local indexes 1 and 6), a point's cop the
/// LookForLawbreakersGoal alone (official cop 2257). A slot with a
/// RequiredHeat above 0 waits for a live pursuit of at least that heat
/// within [`HEAT_RADIUS`]. A cop's slot goes to the end of the free list
/// when the cop goes. Without the slots (no pursuit hosting) the traffic
/// roads near the first focus point stand in (CONSTRUCTED, as before).
///
/// There is no slot count (police-r13 spawn trace, TRACED 0x144618160): the
/// spawn loop walks the whole free list on every update with no count
/// compare and no early exit, places a cop at every entry that passes and
/// erases it; a failing entry stays for the next update. The free list
/// starts with every linked point and patrol of D1-D4 (63 slots, 30 at
/// heat 0; init 0x14460aed0), so with no heat-gated slot open the session
/// holds about 30 cops (FITTED: drag 29, E1026 27 and MRO 25 created in one
/// burst at 22.8-23.6 s). A point's view test is 2D (0x144607d20 reads x
/// and z only); a patrol draws a fresh random start for each entry on each
/// pass (0x1433ff940, TRACED per entry; the draw itself is CONSTRUCTED:
/// [`draw`]). Before (police-r12 fix1) a CONSTRUCTED pool of 3 slots was
/// filled one cop per advance, which was a lower bound of the churn, not a
/// count.
///
/// CONSTRUCTED: the free list's first order (points before patrols,
/// districts 1-4: the order the client builds it in is untraced); the view
/// position, which is the human's car (the client's camera is not known to
/// the host); a patrol needs its district's sub-level in the client's world
/// (its route goal names it; the client's loop has no such check). A cop
/// leaves only by the dispatch manager's despawn rule
/// ([`crate::pursuit::dispatch`] S6, [`Population::set_despawnable`]), or
/// with every car when the player leaves the world.
///
/// The client's participant view (police-r13 scoping). The official host
/// ghosts a car only to the clients whose ParticipantView holds its
/// participant: the view keeps at most `ParticipantCount` 12 participants
/// within `MaxDistance` 800 m (EBX `levels/genesis01/gameplay/
/// layer5_worldinstancing_schematic` object 3). TRACED in the view update
/// 0x1445f1000-0x1445f17ff and its scoring functor 0x1445e2ff0: the centre
/// is the human's car; a candidate at 3D distance `d >= MaxDistance` is
/// skipped; its score is `d`, plus `HysteresisBias` 200 when it is not yet
/// in the view, less `PlayerDistanceBias` 100 for a player and less
/// `CohesionDistanceBias` 300 for a cohesive one; the sorted list is walked
/// while fewer than `ParticipantCount` are taken (`cmp r8d, [r13+0xf0]`).
/// FITTED: the recording client's live vehicle ghosts sit at 12 in steady
/// state (one human and 11 AI cars; peaks of 14 with unnamed ones), and the
/// AI cars an AI participant names never exceed 11 in drag, E1026 and MRO;
/// drag 5354 (bound at 1301.284) had no car until 1887.690, 474.7 m from
/// the racer (`police-r13/scoping/out-*.txt`, `carscope.py`). Read in part
/// and NOT MODELLED: the overlap and minimum-inclusion sets of the walk
/// (OverlapDistance and the speed-scaled MinInclusion distances), the
/// cohesion test, and the other AI (roaming rivals, event opponents) in the
/// view: only this population's cars and the humans are scored.
/// [`Population::advance`] applies the view to every car it owns: a cop out
/// of every view is stowed ([`Stowed`]) and a traffic car out of every view
/// retires; a traffic car that the view could not take is not spawned
/// (CONSTRUCTED gate).
///
/// DIVERGENCE, several humans (police-r13 review): the official host
/// scopes each car to the clients whose own view holds it, but this host
/// ghosts every car of the shared world to every client, so each client
/// receives the union of the humans' views. The union is therefore capped
/// at [`CLIENT_VIEW_CARS`] AI cars (CONSTRUCTED): the humans' ranked views
/// are walked rank by rank, round robin, until the cap is reached, so with
/// one human the result is exactly that human's view and with several each
/// human gets a share of the places nearest it. Without the cap a client
/// could hold up to 11 cars per human plus the rivals and the event AI,
/// past the client's fixed pool of about 45-50 AI cars (memory note
/// ai-amounts-client-car-limit). A held cop counts against the cap wherever
/// it is (every client holds its car), but it takes a place in a human's
/// own ranked view only within [`VIEW_MAX_DISTANCE`] of that human
/// (CONSTRUCTED, like its first place there: officially a held cop is
/// scored by distance like any participant and simply leaves the views it
/// is too far for, while this host keeps its car on every client).
///
/// DIVERGENCE: the official host keeps every
/// cop's participant and actor ghosted and simulates the car out of view;
/// this host cannot simulate a car, so a stowed cop has no participant,
/// actor or car on the client and stands at its last pose (CONSTRUCTED)
/// until a view takes it (a patrol cop takes its route goal again), and a
/// traffic car out of view retires. A cop a pursuit holds keeps its car
/// (the pursuit's ghosts name it). One stowed cop enters per advance, the
/// nearest first (CONSTRUCTED pacing, keeping the advance inside the
/// outbound budget); placing a cop at a slot sends nothing.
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
/// Traffic-model Crown Victoria used for constructed placements and older
/// prepared slots. Installed patrols use the provider's player-model car
/// and its registered sub-level (MRO row 152678). The traffic population's
/// own Crown Victorias remain ordinary traffic.
pub const POLICE_BUNDLE: u32 = 1_665_430_855;
pub const COPS_SCENE: u32 = 1_909_634_446;
pub const COP_PERSONA: &str = "SlowCopCrownVic";
pub const COP_PERSONA_INDEX: u16 = 0;
/// Without spawn slots (no pursuit hosting) the cops stand on traffic road
/// candidates, one placed per advance up to this many (CONSTRUCTED stand-in,
/// as before police-r13; with slots there is no count: module docs).
pub const ROAD_STAND_IN_COPS: usize = 3;
/// A spawn candidate inside this many metres of any human is skipped
/// (TRACED, police-r7 dispatch trace: the 400 m view of 0x144618273).
/// Measured in 2D (x, z), as 0x144607d20 and the patrol test
/// (0x14461829a-0x1446182b9) do (police-r13).
pub const COP_VIEW_RADIUS: f32 = 400.;
/// The participant view (module docs): `ParticipantCount`, `MaxDistance`,
/// `HysteresisBias` and `PlayerDistanceBias` of the installed
/// ParticipantViewEntityData (EBX values; their use TRACED in 0x1445e2ff0
/// and 0x1445f12d0).
pub const VIEW_PARTICIPANTS: usize = 12;
pub const VIEW_MAX_DISTANCE: f32 = 800.;
pub const VIEW_HYSTERESIS: f32 = 200.;
pub const VIEW_PLAYER_BIAS: f32 = 100.;
/// The most AI cars of this population every client holds at once, held
/// cops included: one official view's AI places (`ParticipantCount` less
/// the human's own; FITTED: 11 in drag, E1026 and MRO). CONSTRUCTED as a
/// cap on the union of several humans' views (module docs).
pub const CLIENT_VIEW_CARS: usize = VIEW_PARTICIPANTS - 1;
/// The RequiredHeat gate's radius: a slot is open to the highest heat of a
/// pursuit within this many metres (3D; police-r12 trace item 2).
pub const HEAT_RADIUS: f32 = 500.;
pub const COPS_BIND_SELECTOR: u16 = 12;

#[derive(Clone, Copy)]
pub(crate) struct PoliceVehicles<'a> {
    pub vehicles: &'a crate::vehicle_content::Content,
    pub catalog: &'a nfs_world::items::InventoryCatalog,
    pub offers: &'a nfs_services::purchase::Offers,
    pub registrations: &'a crate::vehicle_content::registrations::Registry,
}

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
    /// The report (`identity`, `revision`) the pose was last taken from
    /// ([`Population::refresh_motions`] takes each report once).
    seen: Option<(u64, u32)>,
    velocity: [f32; 3],
    forward: [f32; 3],
    /// Its up axis (the basis' row 1), for the cop crash detector.
    up: [f32; 3],
    /// The traffic road it was placed on (none for a cop from a spawn slot).
    road: Option<usize>,
    /// A cop's spawn slot, back on the free list when the cop goes.
    slot: Option<Slot>,
    /// The route goal an event instance's patrol cop was created with
    /// ([`Population::instance_route`]); the cop takes it again after an
    /// escape ([`Population::resume_instance_patrol`]), also once the
    /// event's game mode and with it the instance's pool are gone.
    instance_route: Option<traffic::Initial>,
    born: u64,
}

/// One entry of the dispatch manager's free list (police-r12): a linked
/// CopSpawnPoint or CopSpawnPatrol, by district and its index there
/// (`CopSlots`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Slot {
    Point {
        district: usize,
        index: usize,
    },
    Patrol {
        district: usize,
        index: usize,
    },
    /// A patrol of the event instance's own dispatch manager
    /// ([`InstancePool`]), by its position there.
    Instance {
        mode: u16,
        index: usize,
    },
}

/// An event instance's own CopDispatchManager (lane-tt020b, research note
/// "Pursuit specification" §11.50): the instance game mode's
/// `copsinstanceprefab` takes the instance launcher's CopSpawnPatrols
/// (`nfs_content::pursuit::instance`), each a free-list entry `{index, type
/// 1}`. TT020's three have AutoSpawn false, so the spawn loop never places
/// them by itself; a client's patrol request forces one (TRACED: the
/// patrol's handler 0x14460dc60 calls 0x1446056e0 per `{dispatch manager,
/// index}`, which sets the force byte `+8` of the free-list entry
/// `{index, 1}` (0x1446057a1-0x1446057c5) when the requester is in one of
/// the manager's WorldInstancing instances; the spawn loop 0x144618160
/// skips the AutoSpawn, view and RequiredHeat tests for a forced entry
/// (0x14461826a, 0x144618332, 0x144618351), places it at the patrol's
/// start sample unless EnableRandomPatrolPositions (0x14461821e) and clears
/// the byte (0x14461839d)). An entry whose cop lives is off the free list,
/// so its request forces nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct InstancePool {
    /// World-unique game mode that owns these patrol slots.
    mode: u16,
    /// The event scene's content key.
    pub scene: u32,
    pub instance: Arc<nfs_content::pursuit::instance::EventInstance>,
    level: Option<Level>,
    /// Patrol positions on the free list, in list order.
    free: VecDeque<usize>,
    /// Forced free-list entries.
    forced: BTreeSet<usize>,
}

/// The cop pool's spawn slots (module docs): the installed slots, each
/// district's sub-level in the client's world (a patrol's route goal names
/// it), and the free list.
#[derive(Clone, Debug)]
struct CopPool {
    slots: Arc<CopSlots>,
    levels: Vec<Option<Level>>,
    free: VecDeque<Slot>,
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
    /// Traffic-bundle stand-in for a placement with no authored slot data.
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
    /// A new world's free-roam patrols can take up their posts before a driver arrives.
    awaiting_first_view: bool,
    /// The cop pool's spawn slots ([`Self::set_cop_slots`]); without them
    /// the CONSTRUCTED road candidates stand in.
    pool: Option<CopPool>,
    /// The live pursuits' racers' positions with their heat, for the
    /// slots' RequiredHeat gate ([`Self::set_heats`]).
    heats: Vec<([f32; 3], usize)>,
    /// Cops placed at a slot whose car is outside every human's view
    /// (module docs), in placement order.
    stowed: Vec<Stowed>,
    /// The event instance's own dispatch manager ([`Self::set_instance`]).
    instance: Option<InstancePool>,
    /// RECORDED INPUT of a replay ([`crate::pursuit::host_motion`]): the
    /// sample standing for each named cop's car, by cop. Empty on every
    /// start of the server itself ([`Self::set_recorded_motions`]).
    recorded_motion: BTreeMap<u16, crate::pursuit::host_motion::Sample>,
    /// The last sample of each named cop that was not taken (its row), so
    /// it is counted once.
    recorded_missed: BTreeMap<u16, u32>,
    recorded_tally: crate::pursuit::host_motion::Tally,
}

/// A placed cop outside every human's participant view (module docs): its
/// slot stays taken; it has nothing on the client.
#[derive(Clone, Copy, Debug)]
struct Stowed {
    /// None for a cop on a CONSTRUCTED road candidate (no slots).
    slot: Option<Slot>,
    pose: vehicle::initialize::Pose,
}

/// One candidate of a human's participant view (module docs).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Member {
    Human(usize),
    Car(u64),
    Stowed(usize),
}

#[derive(Clone, Debug, Default)]
pub struct Changes {
    pub messages: Vec<nfs_world::content::Message>,
    pub(crate) registrations: Option<(
        crate::vehicle_content::registrations::Registry,
        crate::vehicle_content::registrations::Registry,
    )>,
    pub leave: Vec<HostRpc>,
    pub records: Vec<Record>,
    pub calls: Vec<HostRpc>,
    pub deleted: Vec<u16>,
    pub spawned: Option<ai::Ids>,
}

#[derive(Clone, Debug)]
struct Placement {
    spline: usize,
    /// Traffic persona for ordinary traffic and constructed slots without a provider.
    persona: Option<usize>,
    born: u64,
    pose: vehicle::initialize::Pose,
    /// A pool cop (the cop signature and the Cops bind) rather than traffic.
    cop: bool,
    /// A cop's spawn slot (police-r12): its place and goals come from the
    /// slot, not from the traffic road `spline`.
    slot: Option<Slot>,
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
            awaiting_first_view: true,
            pool: None,
            heats: Vec::new(),
            stowed: Vec::new(),
            instance: None,
            recorded_motion: BTreeMap::new(),
            recorded_missed: BTreeMap::new(),
            recorded_tally: Default::default(),
        })
    }

    /// Take the dispatch manager's spawn slots (police-r12 trace item 2,
    /// [`nfs_content::pursuit::slots`]): the free list holds every linked
    /// point, then every linked patrol, districts in content order
    /// (module docs). Each district's sub-level is looked up in the
    /// bindings; a district whose sub-level is missing keeps its points but
    /// cannot place a patrol (its route goal names the sub-level). Slots
    /// already set are kept.
    pub fn set_cop_slots(&mut self, slots: Arc<CopSlots>) {
        if self.pool.is_some() {
            return;
        }
        let levels = self.bindings.hierarchy();
        let levels = slots
            .districts
            .iter()
            .map(|d| {
                let mut found = levels.iter().filter(|l| l.content_key == d.scene);
                match (found.next(), found.next()) {
                    (Some(level), None) if level.id < 2048 => Some(*level),
                    _ => None,
                }
            })
            .collect();
        let mut free = VecDeque::new();
        for (district, d) in slots.districts.iter().enumerate() {
            free.extend((0..d.points.len()).map(|index| Slot::Point { district, index }));
        }
        for (district, d) in slots.districts.iter().enumerate() {
            free.extend((0..d.patrols.len()).map(|index| Slot::Patrol { district, index }));
        }
        self.pool = Some(CopPool {
            slots,
            levels,
            free,
        });
    }
    /// Whether the spawn slots are set ([`Self::set_cop_slots`]).
    pub fn has_cop_slots(&self) -> bool {
        self.pool.is_some()
    }

    pub(crate) fn require_driver_for_dispatch(&mut self) {
        self.awaiting_first_view = false;
    }
    /// The event instance a human is in (`(game mode, scene key, instance)`, the
    /// event's game mode holding it), or None. A new instance's manager
    /// starts with every patrol on its free list (its init, as 0x14460aed0
    /// for the `D?_Cops` slots); the same instance keeps its list; None
    /// drops the manager (a live instance cop keeps its car, and its slot
    /// is not returned).
    pub fn set_instance(
        &mut self,
        instance: Option<(u16, u32, Arc<nfs_content::pursuit::instance::EventInstance>)>,
    ) {
        if self.instance.as_ref().map(|pool| pool.mode)
            == instance.as_ref().map(|(mode, _, _)| *mode)
        {
            return;
        }
        self.stowed
            .retain(|cop| !matches!(cop.slot, Some(Slot::Instance { .. })));
        let Some((mode, scene, instance)) = instance else {
            self.instance = None;
            return;
        };
        let levels = self.bindings.hierarchy();
        let mut found = levels.iter().filter(|l| l.content_key == scene);
        let level = match (found.next(), found.next()) {
            (Some(level), None) if level.id < 2048 => Some(*level),
            _ => None,
        };
        self.instance = Some(InstancePool {
            mode,
            scene,
            free: (0..instance.patrols.len()).collect(),
            instance,
            level,
            forced: BTreeSet::new(),
        });
    }
    /// A client's patrol request on the instance patrol at `serializer` of
    /// the instance's scene, from a participant in the instance
    /// ([`InstancePool`]): forces its free-list entry. False when no
    /// instance has that patrol or its entry is not on the free list (its
    /// cop lives).
    pub fn force_patrol(&mut self, mode: u16, scene: u32, serializer: usize) -> bool {
        let Some(pool) = self
            .instance
            .as_mut()
            .filter(|i| i.mode == mode && i.scene == scene)
        else {
            return false;
        };
        let Some(index) = pool
            .instance
            .patrols
            .iter()
            .position(|p| p.serializer == serializer)
        else {
            return false;
        };
        if !pool.free.contains(&index) {
            return false;
        }
        pool.forced.insert(index);
        true
    }
    /// The instance entries this advance places, in free-list order (the
    /// instance manager runs the same spawn loop 0x144618160 over its own
    /// list): a forced entry at its patrol's start sample, with no view,
    /// AutoSpawn or RequiredHeat test (TRACED, [`InstancePool`]); an
    /// unforced AutoSpawn patrol as a `D?_Cops` patrol is placed
    /// ([`Self::slot_candidates`]): from its start, the first sample
    /// [`COP_VIEW_RADIUS`] or more from every human in 2D, then its
    /// RequiredHeat gate. The start is sample 0 with
    /// EnableRandomPatrolPositions off, else drawn as the `D?_Cops` patrols
    /// draw theirs ([`draw`], CONSTRUCTED draw). The instance's sub-level
    /// must be in the client's world (its route goal names it).
    fn instance_candidates(
        &self,
        world: &Players,
        humans: &[Focus],
        random: u32,
    ) -> Vec<(usize, vehicle::initialize::Pose)> {
        let Some(pool) = self.instance.as_ref() else {
            return Vec::new();
        };
        if pool.level.is_none() || world.objects().scene(pool.scene).is_none() {
            return Vec::new();
        }
        let radius2 = COP_VIEW_RADIUS * COP_VIEW_RADIUS;
        let outside = |at: [f32; 3]| {
            humans
                .iter()
                .all(|h| horizontal_distance_squared(h.position, at) >= radius2)
        };
        pool.free
            .iter()
            .enumerate()
            .filter_map(|(n, &index)| {
                let patrol = &pool.instance.patrols.get(index)?.patrol;
                let forced = pool.forced.contains(&index);
                if !forced && !patrol.auto_spawn {
                    return None;
                }
                let count = patrol.samples.len();
                let start = if pool.instance.random_positions {
                    draw(random, n) as usize % count.max(1)
                } else {
                    0
                };
                let sample = if forced {
                    *patrol.samples.get(start)?
                } else {
                    let sample = (0..count)
                        .map(|i| patrol.samples[(start + i) % count])
                        .find(|s| outside(s.position))?;
                    let required = patrol.required_heat;
                    if required > 0
                        && usize::try_from(required)
                            .is_ok_and(|r| r > self.heat_near(sample.position))
                    {
                        return None;
                    }
                    sample
                };
                Some((
                    index,
                    vehicle::initialize::Pose {
                        position: sample.position,
                        basis: road_basis([0.; 3], sample.forward)?,
                        origin: [0.; 3],
                    },
                ))
            })
            .collect()
    }
    /// The live pursuits' racers' positions and heats, for the RequiredHeat
    /// gate of the next advance.
    pub fn set_heats(&mut self, heats: Vec<([f32; 3], usize)>) {
        self.heats = heats;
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

    fn cop_vehicle(&self, slot: Slot) -> Option<&CopVehicle> {
        match slot {
            Slot::Point { district, index } => Some(
                &self
                    .pool
                    .as_ref()?
                    .slots
                    .districts
                    .get(district)?
                    .points
                    .get(index)?
                    .persona,
            ),
            Slot::Patrol { district, index } => Some(
                &self
                    .pool
                    .as_ref()?
                    .slots
                    .districts
                    .get(district)?
                    .patrols
                    .get(index)?
                    .persona,
            ),
            Slot::Instance { mode, index } => Some(
                &self
                    .instance
                    .as_ref()
                    .filter(|pool| pool.mode == mode)?
                    .instance
                    .patrols
                    .get(index)?
                    .patrol
                    .persona,
            ),
        }
    }

    fn cop_persona(&self, slot: Option<Slot>) -> Option<&nfs_content::rivals::Persona> {
        match self.cop_vehicle(slot?)? {
            CopVehicle::Assigned(driver) => Some(driver),
            _ => None,
        }
    }

    fn has_cop_vehicle(&self, slot: Slot, stand_in: Option<usize>) -> bool {
        match self.cop_vehicle(slot) {
            Some(CopVehicle::Assigned(_)) => true,
            Some(CopVehicle::Unspecified) => stand_in.is_some(),
            _ => false, // The native spawn loop skips a null slot vehicle (0x1446183a8).
        }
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
    /// retirement never takes a cop. Its slot goes to the end of the free
    /// list and a later advance fills it.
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
    /// Take each car's pose from its client's latest report, as
    /// [`Self::advance`] does first. The pursuit reads the police cars
    /// through this population on every walk, and the traffic advance is
    /// held back while the outbound queue is busy: without this a police
    /// car stood still for the pursuit until the next advance, while the
    /// racer moved (Outlaw Drag ep4 at +515.5: three racer reports measured
    /// against one police pose 0.3 s old, research note 11.63 item 6). Each
    /// report is taken once; one that does not decode leaves the car where
    /// it was.
    pub fn refresh_motions(&mut self, world: &Players, connection: u8, persona: u64) {
        if self.owner != Some((connection, persona)) {
            return;
        }
        for (&key, car) in &mut self.cars {
            let Ok(motion) = world
                .ai_vehicle_physics(connection, persona, key)
                .and_then(|physics| physics.decode([0.; 3]))
            else {
                continue;
            };
            // A report already taken, or the state the car was created
            // with (its pose then is the creation's), changes nothing.
            let report = Some((motion.identity, motion.revision));
            if std::mem::replace(&mut car.seen, report).is_none_or(|seen| Some(seen) == report) {
                continue;
            }
            let Ok(basis) = vehicle::orientation::basis_from_quaternion(motion.quaternion) else {
                continue;
            };
            car.anchor = motion.position;
            car.velocity = motion.velocity;
            car.forward = basis[2];
            car.up = basis[1];
        }
        self.stand_recorded();
    }
    /// RECORDED INPUT of a replay ([`crate::pursuit::host_motion`]): the
    /// police cars a recording's host simulates itself now, each with where
    /// its simulation has the car. A sample is the car's pose from here on,
    /// in place of its client's report (the recording's client sent none
    /// for the car then), until the input no longer names the cop; the
    /// car then takes its client's next report again. Each sample is taken
    /// once, when it is first given for a cop that has a car here, and
    /// counted ([`Self::recorded_motion_tally`]). Reached only through
    /// `net::WorldIo::recorded_host_motion`, which the live socket never
    /// answers: without it nothing here runs.
    pub fn set_recorded_motions(&mut self, samples: &[crate::pursuit::host_motion::Sample]) {
        if crate::pursuit::host_motion::validate(samples).is_err() {
            self.recorded_tally.refused += 1;
            return;
        }
        self.stand_recorded();
        let named: BTreeSet<u16> = samples.iter().map(|s| s.cop).collect();
        let standing = self.recorded_motion.len();
        self.recorded_motion.retain(|cop, _| named.contains(cop));
        self.recorded_tally.ended += standing - self.recorded_motion.len();
        self.recorded_missed.retain(|cop, _| named.contains(cop));
        for sample in samples {
            let cop = sample.cop;
            if self
                .recorded_motion
                .get(&cop)
                .is_some_and(|s| s.row == sample.row)
            {
                continue;
            }
            let car = self.cars.values_mut().find(|car| car.cop == Some(cop));
            let basis = vehicle::orientation::basis_from_quaternion(sample.quaternion);
            if let (Some(car), Ok(basis)) = (car, basis) {
                car.anchor = sample.position;
                car.velocity = sample.velocity;
                car.forward = basis[2];
                car.up = basis[1];
                self.recorded_motion.insert(cop, *sample);
                self.recorded_missed.remove(&cop);
                self.recorded_tally.taken += 1;
            } else {
                if self.recorded_missed.insert(cop, sample.row) != Some(sample.row) {
                    self.recorded_tally.not_taken += 1;
                }
                if self.recorded_motion.remove(&cop).is_some() {
                    self.recorded_tally.ended += 1;
                }
            }
        }
        self.recorded_tally.standing = self.recorded_motion.len();
    }
    /// The cops whose cars a recorded sample stands for now.
    pub fn recorded_motion_cops(&self) -> BTreeSet<u16> {
        self.recorded_motion.keys().copied().collect()
    }
    /// The population's own count of what it did with
    /// [`Self::set_recorded_motions`].
    pub fn recorded_motion_tally(&self) -> crate::pursuit::host_motion::Tally {
        self.recorded_tally
    }
    /// Each standing recorded sample is its car's pose, after the client's
    /// reports were read ([`Self::set_recorded_motions`]); a named car that
    /// has left the population ends its stretch.
    fn stand_recorded(&mut self) {
        if self.recorded_motion.is_empty() {
            return;
        }
        let mut gone = Vec::new();
        for (&cop, sample) in &self.recorded_motion {
            let Some(car) = self.cars.values_mut().find(|car| car.cop == Some(cop)) else {
                gone.push(cop);
                continue;
            };
            // Taken samples have a valid orientation.
            if let Ok(basis) = vehicle::orientation::basis_from_quaternion(sample.quaternion) {
                car.anchor = sample.position;
                car.velocity = sample.velocity;
                car.forward = basis[2];
                car.up = basis[1];
            }
        }
        for cop in gone {
            // Its sample was taken before: given again it is not counted
            // as a sample not taken.
            if let Some(sample) = self.recorded_motion.remove(&cop) {
                self.recorded_missed.insert(cop, sample.row);
            }
            self.recorded_tally.ended += 1;
            self.recorded_tally.gone_while_named += 1;
        }
        self.recorded_tally.standing = self.recorded_motion.len();
    }
    /// The live cops' participants with their position and velocity (m/s)
    /// as the host kept them at its last advance or
    /// [`Self::refresh_motions`] (the client's latest report then), for the
    /// pursuit's chase list and busting meter.
    pub fn cop_motions(&self) -> Vec<(u16, [f32; 3], [f32; 3])> {
        self.cars
            .values()
            .filter_map(|car| Some((car.cop?, car.anchor, car.velocity)))
            .collect()
    }
    /// The live cops' participants with their up axis at the last advance
    /// (the cop crash detector's test, `pursuit::host`).
    pub fn cop_ups(&self) -> Vec<(u16, [f32; 3])> {
        self.cars
            .values()
            .filter_map(|car| Some((car.cop?, car.up)))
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
        self.advance_with_models(players, connection, persona, content, input, None)
    }

    pub(crate) fn advance_with_models(
        &mut self,
        players: &mut Players,
        connection: u8,
        persona: u64,
        content: &Content,
        input: Input<'_>,
        models: Option<PoliceVehicles<'_>>,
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
            car.seen = Some((motion.identity, motion.revision));
            car.anchor = motion.position;
            car.velocity = motion.velocity;
            let basis = vehicle::orientation::basis_from_quaternion(motion.quaternion)?;
            car.forward = basis[2];
            car.up = basis[1];
        }
        // RECORDED INPUT of a replay: a standing sample is the car's pose
        // in place of its client's report (none without the input).
        next.stand_recorded();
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
                None => {
                    // Which car left, where and by which test (the replay's
                    // stand-in for a recorded traffic car leaves this way).
                    let from = changes.deleted.len();
                    let at = next.cars.get(&key).map(|car| car.anchor);
                    next.remove(&mut world, connection, persona, key, &mut changes)?;
                    tracing::info!(
                        now,
                        ?at,
                        deleted = ?&changes.deleted[from..],
                        no_focus = focus.is_empty(),
                        "traffic car retired: outside every focus's retention"
                    );
                }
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
            // A car the human's participant view could not take would only
            // retire again (module docs).
            if nearby >= query.target || !next.view_has_room(focus, point.position) {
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
                    persona: Some(selected),
                    born: now,
                    pose: vehicle::initialize::Pose {
                        position: candidate.position,
                        basis: candidate.basis,
                        origin: [0.; 3],
                    },
                    // The traffic's Crown Victorias are traffic (module docs).
                    cop: false,
                    slot: None,
                };
                next.spawn(
                    &mut world,
                    connection,
                    persona,
                    content,
                    placement,
                    models,
                    &mut changes,
                )?;
                next.persona_cursor = cursor;
            }
        }
        if !focus.is_empty() {
            next.require_driver_for_dispatch();
        }
        let place_free_roam_patrols = next.awaiting_first_view || !focus.is_empty();
        if !place_free_roam_patrols {
            for stowed in std::mem::take(&mut next.stowed) {
                next.free_slot(stowed.slot);
            }
        }
        let cops_ready = world.objects().scene(COPS_SCENE).is_some();
        let police = police_persona(content, next.police);
        // The cop pool with its spawn slots (module docs): every free-list
        // entry that passes takes a cop in this advance, in list order; a
        // failing entry stays. The placed cop enters the client's world
        // only when a human's participant view takes it (below).
        if cops_ready && place_free_roam_patrols && next.pool.is_some() {
            // Dispatch scans the opening free list before it retires officers.
            // Any slots appended to `next` by those retirements wait one update.
            let mut placed = self.slot_candidates(&world, focus, random[0]);
            placed.retain(|(_, slot, _)| next.has_cop_vehicle(*slot, police));
            let room = MAX_CARS.saturating_sub(next.cars.len() + next.stowed.len());
            let taken: BTreeSet<usize> = placed.iter().take(room).map(|p| p.0).collect();
            if let Some(pool) = next.pool.as_mut() {
                let mut n = 0;
                pool.free.retain(|_| {
                    n += 1;
                    !taken.contains(&(n - 1))
                });
            }
            for (_, slot, pose) in placed.into_iter().take(room) {
                tracing::info!(?slot, at = ?pose.position, "cop pool slot filled");
                next.stowed.push(Stowed {
                    slot: Some(slot),
                    pose,
                });
            }
        }
        // The event instance's own entries ([`InstancePool`]): a forced patrol
        // and an AutoSpawn one that passes place their cops here too.
        if cops_ready
            && !focus.is_empty()
            && let Some(mode) = next.instance.as_ref().map(|pool| pool.mode)
        {
            let mut forced = self.instance_candidates(&world, focus, random[0]);
            forced.retain(|(index, _)| {
                next.has_cop_vehicle(
                    Slot::Instance {
                        mode,
                        index: *index,
                    },
                    police,
                )
            });
            let room = MAX_CARS.saturating_sub(next.cars.len() + next.stowed.len());
            for (index, pose) in forced.into_iter().take(room) {
                if let Some(pool) = next.instance.as_mut() {
                    pool.free.retain(|&i| i != index);
                    pool.forced.remove(&index);
                }
                tracing::info!(index, at = ?pose.position, "instance patrol placed");
                next.stowed.push(Stowed {
                    slot: Some(Slot::Instance { mode, index }),
                    pose,
                });
            }
        }
        // The participant view (module docs): a cop no view takes is
        // stowed, a traffic car no view takes retires, and one stowed cop a
        // view takes enters per advance.
        if !focus.is_empty() {
            let view = next.view(focus);
            let out: Vec<u64> = next
                .cars
                .iter()
                .filter(|&(key, car)| {
                    !view.contains(&Member::Car(*key))
                        && !car.cop.is_some_and(|cop| self.held.contains(&cop))
                })
                .map(|(&key, _)| key)
                .collect();
            for key in out {
                let Some(car) = next.cars.get(&key).cloned() else {
                    continue;
                };
                match car.cop {
                    Some(cop) => {
                        tracing::info!(cop, "cop stowed: outside every participant view");
                        next.remove_car(&mut world, connection, persona, key, &mut changes, false)?;
                        if let Some(Slot::Instance { mode, .. }) = car.slot
                            && next.instance.as_ref().is_none_or(|pool| pool.mode != mode)
                        {
                            continue;
                        }
                        let pose = vehicle::initialize::Pose {
                            position: car.anchor,
                            basis: road_basis([0.; 3], car.forward).unwrap_or([
                                [1., 0., 0.],
                                [0., 1., 0.],
                                [0., 0., 1.],
                            ]),
                            origin: [0.; 3],
                        };
                        next.stowed.push(Stowed {
                            slot: car.slot,
                            pose,
                        });
                    }
                    None => {
                        let from = changes.deleted.len();
                        next.remove(&mut world, connection, persona, key, &mut changes)?;
                        tracing::info!(
                            now,
                            at = ?car.anchor,
                            deleted = ?&changes.deleted[from..],
                            "traffic car retired: outside every participant view"
                        );
                    }
                }
            }
            let entering = view
                .iter()
                .filter_map(|m| match m {
                    Member::Stowed(i) => Some(*i),
                    _ => None,
                })
                .min_by(|&a, &b| {
                    let d = |i: usize| nearest(focus, next.stowed[i].pose.position);
                    d(a).total_cmp(&d(b))
                });
            if let Some(i) = entering
                && next.stowed[i]
                    .slot
                    .map_or(police.is_some(), |slot| next.has_cop_vehicle(slot, police))
                && cops_ready
                && changes.spawned.is_none()
                && world.ai_count() < ai::MAX_AI
            {
                let stowed = next.stowed.remove(i);
                let placement = Placement {
                    spline: 0,
                    persona: police.filter(|_| next.cop_persona(stowed.slot).is_none()),
                    born: now,
                    pose: stowed.pose,
                    cop: true,
                    slot: stowed.slot,
                };
                tracing::info!(slot = ?stowed.slot, at = ?stowed.pose.position, "cop entered a participant view");
                next.spawn(
                    &mut world,
                    connection,
                    persona,
                    content,
                    placement,
                    models,
                    &mut changes,
                )?;
            }
        }
        let live_cops =
            next.cars.values().filter(|car| car.cop.is_some()).count() + next.stowed.len();
        if next.pool.is_none()
            && live_cops < ROAD_STAND_IN_COPS
            && changes.spawned.is_none()
            && next.cars.len() < MAX_CARS
            && world.ai_count() < ai::MAX_AI
            && cops_ready
            && let Some(point) = focus.first()
            && let Some(police) = police
            && next.view_has_room(focus, point.position)
        {
            {
                let query = next.policy.query(point, 100);
                if let Some(candidate) = next.policy.outside_views(&query, focus, random[0]) {
                    let placement = Placement {
                        spline: candidate.road,
                        persona: Some(police),
                        born: now,
                        pose: vehicle::initialize::Pose {
                            position: candidate.position,
                            basis: candidate.basis,
                            origin: [0.; 3],
                        },
                        cop: true,
                        slot: None,
                    };
                    tracing::info!(live_cops, at = ?candidate.position, "cop pool slot filled");
                    next.spawn(
                        &mut world,
                        connection,
                        persona,
                        content,
                        placement,
                        models,
                        &mut changes,
                    )?;
                }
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
        for stowed in std::mem::take(&mut next.stowed) {
            next.free_slot(stowed.slot);
        }
        next.require_driver_for_dispatch();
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
        self.remove_car(world, connection, persona, key, changes, true)
    }

    /// [`Self::remove`]; a stowed cop (`free_slot` false) keeps its slot
    /// off the free list.
    fn remove_car(
        &mut self,
        world: &mut Players,
        connection: u8,
        persona: u64,
        key: u64,
        changes: &mut Changes,
        free_slot: bool,
    ) -> Result<(), Error> {
        if let Some(cop) = self
            .cars
            .get(&key)
            .filter(|car| !matches!(car.slot, Some(Slot::Instance { .. })))
            .and_then(|car| car.cop)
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
        let car = self.take_car(key)?;
        if free_slot {
            self.free_slot(car.slot);
        }
        Ok(())
    }

    /// A gone cop's spawn slot goes to the end of the free list (TRACED:
    /// the despawn 0x144618920 pushes it back at 0x144618c79-0x144618cbf,
    /// police-r13 spawn trace).
    fn free_slot(&mut self, slot: Option<Slot>) {
        match (slot, self.pool.as_mut(), self.instance.as_mut()) {
            (Some(Slot::Instance { mode, index }), _, Some(instance)) if instance.mode == mode => {
                if !instance.free.contains(&index) {
                    instance.free.push_back(index);
                }
            }
            (Some(Slot::Instance { .. }), _, _) => {}
            (Some(slot), Some(pool), _) => pool.free.push_back(slot),
            _ => {}
        }
    }

    /// Drop a removed or departed car's bookkeeping and free its slot
    /// ([`Self::take_car`], [`Self::free_slot`]).
    fn forget_car(&mut self, key: u64) -> Result<Car, Error> {
        let car = self.take_car(key)?;
        self.free_slot(car.slot);
        Ok(car)
    }

    /// Drop a car's bookkeeping: its road count and its authority group.
    fn take_car(&mut self, key: u64) -> Result<Car, Error> {
        let car = self.cars.remove(&key).ok_or(Error::UnknownObject)?;
        if let Some(road) = car.road {
            let count = self
                .road_counts
                .get_mut(&road)
                .ok_or(Error::UnknownObject)?;
            *count = count.checked_sub(1).ok_or(Error::Shape)?;
        }
        self.authority.remove_group(key);
        Ok(car)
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
        let bound = !matches!(
            self.cars.get(&key).and_then(|car| car.slot),
            Some(Slot::Instance { .. })
        );
        if bound {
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
        }
        let removed = world.depart_ai_vehicle(connection, persona, key)?;
        changes.records.extend(removed.records);
        changes
            .leave
            .extend(removed.leave.into_iter().map(HostRpc::Participant));
        changes
            .leave
            .extend(removed.untracked.into_iter().map(HostRpc::WorldActivation));
        changes.deleted.extend(removed.deleted);
        self.forget_car(key)?;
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

    fn traffic_vehicle(
        &mut self,
        world: &Players,
        content: &Content,
        placement: &Placement,
        key: u64,
    ) -> Result<(ai::Request, vehicle::EntityCreation, EntityContent), Error> {
        let selected = content
            .personas
            .get(placement.persona.ok_or(Error::Shape)?)
            .ok_or(Error::Shape)?;
        let definition = content
            .vehicles
            .get(&selected.vehicle)
            .ok_or(Error::Shape)?;
        let content_key = name_key(definition.bundle.as_bytes()).map_err(|_| Error::Shape)?;
        if placement.cop && content_key != self.police {
            return Err(Error::Shape);
        }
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
        let (name, index, personality, mode) = if placement.cop {
            (COP_PERSONA, COP_PERSONA_INDEX, 1, 1)
        } else {
            (selected.name.as_str(), selected.index, u16::MAX, 0)
        };
        Ok((
            ai::Request {
                key,
                name: name.as_bytes().to_vec(),
                flags: [true, true],
                words: [index, personality],
                mode,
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
            entity_content,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn(
        &mut self,
        world: &mut Players,
        connection: u8,
        persona: u64,
        content: &Content,
        placement: Placement,
        models: Option<PoliceVehicles<'_>>,
        changes: &mut Changes,
    ) -> Result<(), Error> {
        let key = self.next;
        if key >= RIVAL_KEY_START {
            return Err(Error::Bound);
        }
        let cops = placement
            .cop
            .then(|| {
                world
                    .objects()
                    .scene(COPS_SCENE)
                    .ok_or(Error::UnknownObject)
            })
            .transpose()?;
        let mut scenes = Vec::new();
        let (driver, car, entity_content) =
            if let Some(provider) = self.cop_persona(placement.slot).cloned() {
                let models = models.ok_or(Error::Unsupported)?;
                let preset = models
                    .vehicles
                    .rival_preset(&provider.preset, models.catalog, models.offers)
                    .map_err(|_| Error::Shape)?;
                let mut registrations = models.registrations.clone();
                let prepared = crate::vehicle_content::ai::prepare(
                    models.vehicles,
                    world,
                    &mut registrations,
                    &mut self.authority,
                    crate::vehicle_content::ai::Spawn {
                        key,
                        manager_scene: content.managers.scene,
                        provider: &provider,
                        preset: &preset,
                        locator: placement.pose.position,
                        basis: placement.pose.basis,
                        speed: 0.,
                        placement: crate::vehicle_content::Placement::Police,
                    },
                )?;
                if !prepared.messages.is_empty() {
                    changes.registrations = Some((models.registrations.clone(), registrations));
                    changes.messages.extend(prepared.messages);
                }
                scenes = prepared.records;
                (
                    ai::Request {
                        key,
                        name: provider.name.into_bytes(),
                        flags: [true, true],
                        words: [provider.provider_index, provider.personality_index],
                        mode: 1,
                    },
                    prepared.creation,
                    prepared.content,
                )
            } else {
                self.traffic_vehicle(world, content, &placement, key)?
            };
        let mut spawned = world
            .spawn_ai_vehicle(connection, persona, driver, car, &entity_content)?
            .ok_or(Error::DuplicateObject)?;
        if !scenes.is_empty() {
            let index = spawned
                .records
                .iter()
                .position(|r| r.id == spawned.ids.vehicle)
                .ok_or(Error::Shape)?;
            spawned.records.splice(index..index, scenes);
        }
        changes.records.extend(spawned.records);
        let bound = world.bind_ai_managers(connection, persona, key, content.managers)?;
        changes.calls.extend(bound.add.map(HostRpc::Participant));
        changes.calls.extend(bound.bind.map(HostRpc::Actor));
        // An instance patrol cop is its instance manager's: no Cops bind
        // (official TT020 cops 6866, 7067 and 7287: no `s12 m0` on Cops
        // ghost 233, MRO 2937-3020 s; their sightings still go there).
        let cops_bind = cops.filter(|_| !matches!(placement.slot, Some(Slot::Instance { .. })));
        if let Some(scene) = cops_bind {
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
        // A cop from a spawn slot (police-r12 trace item 2): a patrol cop
        // takes its route's TrafficGoal `(D?_Cops, 5373, local index)` and a
        // LookForLawbreakersGoal `{0, true}`, a parked cop the
        // LookForLawbreakersGoal alone (official cop 2257, outlaw-drag row
        // 40637). A cop placed on a CONSTRUCTED road candidate (no slots)
        // takes the LookForLawbreakersGoal alone, as before.
        let route = match (cops, placement.slot) {
            (Some(_), Some(Slot::Instance { index, .. })) => {
                Some(self.instance_route(world, index)?)
            }
            (Some(_), Some(Slot::Patrol { district, index })) => {
                Some(self.patrol_route(world, district, index)?)
            }
            _ => None,
        };
        let instance_route = route
            .clone()
            .filter(|_| matches!(placement.slot, Some(Slot::Instance { .. })));
        let records = if let Some(route) = route {
            world
                .start_ai_patrol_goals(connection, persona, key, route)?
                .records
        } else if cops.is_some() {
            let (goal, assigned) = world.start_ai_police_goal(connection, persona, key)?;
            vec![goal, assigned]
        } else {
            let spline = content.splines.get(placement.spline).ok_or(Error::Shape)?;
            let level = self
                .catalogs
                .get(&spline.scene)
                .ok_or(Error::UnknownObject)?;
            world
                .objects()
                .scene(spline.scene)
                .ok_or(Error::UnknownObject)?;
            let (goal, assigned) = world.start_ai_traffic_goal(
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
            )?;
            vec![goal, assigned]
        };
        changes.records.extend(records);
        changes.spawned = Some(spawned.ids);
        self.next = key.checked_add(1).ok_or(Error::Bound)?;
        let road = placement.slot.is_none().then_some(placement.spline);
        self.cars.insert(
            key,
            Car {
                cop: cops.map(|_| spawned.ids.participant),
                anchor: placement.pose.position,
                seen: None,
                velocity: [0.; 3],
                forward: placement.pose.basis[2],
                up: placement.pose.basis[1],
                road,
                slot: placement.slot,
                instance_route,
                born: placement.born,
            },
        );
        if let Some(road) = road {
            *self.road_counts.entry(road).or_default() += 1;
        }
        Ok(())
    }

    /// A patrol's route goal: `TrafficGoal(D?_Cops, 5373, local index)` in
    /// the district sub-level's catalog of its registered patrols (official
    /// E1210/E1211: bundle 135, catalog count 8, local indexes 1 and 6).
    fn patrol_route(
        &self,
        world: &Players,
        district: usize,
        index: usize,
    ) -> Result<traffic::Initial, Error> {
        let pool = self.pool.as_ref().ok_or(Error::UnknownObject)?;
        let d = pool
            .slots
            .districts
            .get(district)
            .ok_or(Error::UnknownObject)?;
        let patrol = d.patrols.get(index).ok_or(Error::UnknownObject)?;
        let level = pool
            .levels
            .get(district)
            .copied()
            .flatten()
            .ok_or(Error::UnknownObject)?;
        world.objects().scene(d.scene).ok_or(Error::UnknownObject)?;
        Ok(traffic::Initial {
            asset: Asset {
                bundle: level.id,
                type_id: PATROL_CLASS,
                local_index: patrol.local_index,
            },
            catalog: Catalog::new(level.id, &[(PATROL_CLASS, d.patrol_count)])?,
            allocation_serial: 0,
            asset_mode: 2,
        })
    }

    /// Give a live cop of an event instance's own patrols its patrol pair
    /// again ([`Players::resume_ai_patrol_goals`] with the route of its
    /// creation): None, with nothing changed, for any other cop (a D?_Cops
    /// slot's, a road candidate's). The route is the cop's own, not the
    /// pool's: the official instance outlives the event's game mode
    /// (mro-easy: time trial mode 6766 deleted 3041.482, instance mode 6773
    /// 3054.580) and its cop 7287 takes `TrafficGoal(68, 5373, 0)` again at
    /// 3049.781, after the event's end, while this population's pool goes
    /// with the event's game mode ([`Self::set_instance`]).
    pub fn resume_instance_patrol(
        &self,
        world: &mut Players,
        connection: u8,
        persona: u64,
        cop: u16,
    ) -> Result<Option<nfs_world::replication::players::ai::GoalChanges>, Error> {
        let Some((&key, route)) = self.cars.iter().find_map(|(key, car)| {
            (car.cop == Some(cop))
                .then(|| car.instance_route.clone().map(|route| (key, route)))
                .flatten()
        }) else {
            return Ok(None);
        };
        world
            .resume_ai_patrol_goals(connection, persona, key, route)
            .map(Some)
    }

    /// An instance patrol's route goal: `TrafficGoal(event scene, 5373,
    /// local index)` in the scene's catalog of its registered patrols
    /// (official TT020 cop 6866: `TrafficGoal(68, 5373, 2)`, catalog count
    /// 3, MRO row 152657).
    fn instance_route(&self, world: &Players, index: usize) -> Result<traffic::Initial, Error> {
        let pool = self.instance.as_ref().ok_or(Error::UnknownObject)?;
        let patrol = &pool
            .instance
            .patrols
            .get(index)
            .ok_or(Error::UnknownObject)?
            .patrol;
        let level = pool.level.ok_or(Error::UnknownObject)?;
        world
            .objects()
            .scene(pool.scene)
            .ok_or(Error::UnknownObject)?;
        Ok(traffic::Initial {
            asset: Asset {
                bundle: level.id,
                type_id: PATROL_CLASS,
                local_index: patrol.local_index,
            },
            catalog: Catalog::new(level.id, &[(PATROL_CLASS, pool.instance.patrol_count)])?,
            allocation_serial: 0,
            asset_mode: 2,
        })
    }

    /// The highest heat of a live pursuit whose racer is within 500 m (3D)
    /// of `at` (0 with none): the slots' RequiredHeat gate (police-r12 trace
    /// item 2).
    fn heat_near(&self, at: [f32; 3]) -> usize {
        self.heats
            .iter()
            .filter(|(racer, _)| distance_squared(*racer, at) <= HEAT_RADIUS * HEAT_RADIUS)
            .map(|&(_, heat)| heat)
            .max()
            .unwrap_or(0)
    }

    /// Every free-list entry that can take a cop now, in list order (TRACED
    /// spawn loop 0x144618160, police-r13: no count compare, no early exit;
    /// a failing entry stays on the list):
    ///
    /// - a point needs AutoSpawn and to lie [`COP_VIEW_RADIUS`] or more
    ///   from every human in 2D (0x144607d20 reads x and z only);
    /// - a patrol draws its own start among its samples ([`draw`]; TRACED
    ///   per entry and pass, 0x1433ff940) and takes the first sample,
    ///   rotating, that lies [`COP_VIEW_RADIUS`] or more from every human
    ///   in 2D; with none after a full turn the entry stays. Its district's
    ///   sub-level must be in the client's world (CONSTRUCTED: its route
    ///   goal names it; the client's loop has no such check);
    /// - then RequiredHeat: a slot above 0 waits for a live pursuit within
    ///   [`HEAT_RADIUS`] of the place with at least that heat; a failure
    ///   keeps the entry without rotating (0x1446182f1-0x14461830e).
    ///
    /// Returns each entry's position on the free list, the slot and the
    /// pose.
    fn slot_candidates(
        &self,
        world: &Players,
        humans: &[Focus],
        random: u32,
    ) -> Vec<(usize, Slot, vehicle::initialize::Pose)> {
        let Some(pool) = self.pool.as_ref() else {
            return Vec::new();
        };
        let radius2 = COP_VIEW_RADIUS * COP_VIEW_RADIUS;
        let outside = |at: [f32; 3]| {
            humans
                .iter()
                .all(|h| horizontal_distance_squared(h.position, at) >= radius2)
        };
        let gate = |required: i32, at: [f32; 3]| {
            required <= 0 || usize::try_from(required).is_ok_and(|r| r <= self.heat_near(at))
        };
        pool.free
            .iter()
            .enumerate()
            .filter_map(|(n, &slot)| {
                let pose = match slot {
                    Slot::Point { district, index } => {
                        let p = pool.slots.districts.get(district)?.points.get(index)?;
                        if !p.auto_spawn
                            || !outside(p.position)
                            || !gate(p.required_heat, p.position)
                        {
                            return None;
                        }
                        vehicle::initialize::Pose {
                            position: p.position,
                            basis: p.basis,
                            origin: [0.; 3],
                        }
                    }
                    // The instance's entries are on its own manager's list.
                    Slot::Instance { .. } => return None,
                    Slot::Patrol { district, index } => {
                        let d = pool.slots.districts.get(district)?;
                        let patrol = d.patrols.get(index)?;
                        pool.levels.get(district).copied().flatten()?;
                        world.objects().scene(d.scene)?;
                        if !patrol.auto_spawn {
                            return None;
                        }
                        let count = patrol.samples.len();
                        let start = draw(random, n) as usize % count.max(1);
                        let sample = (0..count)
                            .map(|i| patrol.samples[(start + i) % count])
                            .find(|s| outside(s.position))?;
                        if !gate(patrol.required_heat, sample.position) {
                            return None;
                        }
                        vehicle::initialize::Pose {
                            position: sample.position,
                            basis: road_basis([0.; 3], sample.forward)?,
                            origin: [0.; 3],
                        }
                    }
                };
                Some((n, slot, pose))
            })
            .collect()
    }

    /// The cars and stowed cops the humans' participant views take (module
    /// docs; TRACED 0x1445f1000-0x1445f17ff and 0x1445e2ff0): every cop a
    /// pursuit holds (CONSTRUCTED: the pursuit's ghosts name it), then the
    /// humans' ranked views ([`Self::view_of`]) walked rank by rank, round
    /// robin over the humans, while fewer than [`CLIENT_VIEW_CARS`] cars
    /// are taken (CONSTRUCTED cap on the union: every client holds every
    /// car this host ghosts). With one human this is exactly its view.
    fn view(&self, humans: &[Focus]) -> BTreeSet<Member> {
        let mut taken: BTreeSet<Member> = self
            .cars
            .iter()
            .filter(|(_, car)| self.is_held(car))
            .map(|(&key, _)| Member::Car(key))
            .collect();
        let mut cars = taken.len();
        let views: Vec<Vec<Member>> = humans
            .iter()
            .map(|h| self.view_of(humans, h.position))
            .collect();
        let ranks = views.iter().map(Vec::len).max().unwrap_or(0);
        for rank in 0..ranks {
            for &member in views.iter().filter_map(|v| v.get(rank)) {
                if taken.contains(&member) {
                    continue;
                }
                if !matches!(member, Member::Human(_)) {
                    if cars >= CLIENT_VIEW_CARS {
                        continue;
                    }
                    cars += 1;
                }
                taken.insert(member);
            }
        }
        taken
    }

    /// Whether `car` is a cop a live pursuit holds ([`Self::hold_cops`]).
    fn is_held(&self, car: &Car) -> bool {
        car.cop.is_some_and(|cop| self.held.contains(&cop))
    }

    /// One human's ranked view at `centre` ([`Self::view`]): every human
    /// and car within [`VIEW_MAX_DISTANCE`] (3D), scored by distance, less
    /// [`VIEW_PLAYER_BIAS`] for a human, plus [`VIEW_HYSTERESIS`] for a cop
    /// not on the client (stowed), lowest first, up to
    /// [`VIEW_PARTICIPANTS`]. A held cop within the distance comes first
    /// (CONSTRUCTED); one beyond it takes no place here.
    fn view_of(&self, humans: &[Focus], centre: [f32; 3]) -> Vec<Member> {
        let within = |at: [f32; 3]| {
            let d = distance_squared(centre, at).sqrt();
            (d < VIEW_MAX_DISTANCE).then_some(d)
        };
        let mut scored: Vec<(f32, Member)> = Vec::new();
        for (i, h) in humans.iter().enumerate() {
            if let Some(d) = within(h.position) {
                scored.push((d - VIEW_PLAYER_BIAS, Member::Human(i)));
            }
        }
        for (&key, car) in &self.cars {
            if let Some(d) = within(car.anchor) {
                let score = if self.is_held(car) {
                    f32::NEG_INFINITY
                } else {
                    d
                };
                scored.push((score, Member::Car(key)));
            }
        }
        for (i, stowed) in self.stowed.iter().enumerate() {
            if let Some(d) = within(stowed.pose.position) {
                scored.push((d + VIEW_HYSTERESIS, Member::Stowed(i)));
            }
        }
        scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        scored
            .into_iter()
            .take(VIEW_PARTICIPANTS)
            .map(|(_, member)| member)
            .collect()
    }

    /// Whether the view at `centre` takes fewer than [`VIEW_PARTICIPANTS`]
    /// humans and cars (live and stowed) and the union of the views fewer
    /// than [`CLIENT_VIEW_CARS`] cars: a new car could enter it
    /// (CONSTRUCTED spawn gate, keeping a car out that would retire again).
    fn view_has_room(&self, humans: &[Focus], centre: [f32; 3]) -> bool {
        self.view_of(humans, centre).len() < VIEW_PARTICIPANTS
            && self
                .view(humans)
                .iter()
                .filter(|m| !matches!(m, Member::Human(_)))
                .count()
                < CLIENT_VIEW_CARS
    }
}

/// A patrol entry's random start (CONSTRUCTED: the client's generator at
/// `dm+0x3d0` is not modelled; a fresh draw per entry and pass is TRACED,
/// 0x1433ff940): the advance's random word mixed with the entry's position
/// on the free list.
fn draw(random: u32, entry: usize) -> u32 {
    let mut x = random ^ (entry as u32).wrapping_mul(0x9e37_79b9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// The 3D distance from `at` to the nearest human.
fn nearest(humans: &[Focus], at: [f32; 3]) -> f32 {
    humans
        .iter()
        .map(|h| distance_squared(h.position, at).sqrt())
        .fold(f32::INFINITY, f32::min)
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
pub(crate) fn distance_squared(a: [f32; 3], b: [f32; 3]) -> f32 {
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
