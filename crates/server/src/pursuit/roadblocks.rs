// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The host's RoadblockManager (#409, police-r13 roadblocks trace and its
//! verification; research note "Pursuit specification" §11.37), as a
//! sans-IO state machine: the caller passes the frame time, the players'
//! vehicle poses and the pursued racers' heat, and gets back the roadblocks'
//! state changes (the D?_Cops SubLevel RPCs) and the fines the manager
//! charges, in order. Content: [`nfs_content::pursuit::roadblocks`].
//!
//! TRACED in the client's host code (ServerRoadblockManagerEntity, update
//! 0x144753340):
//! - Per frame, each racer record (mgr+0x100, 0x1447538d0) moves its
//!   current position to the previous one and takes the vehicle's; a move of
//!   more than [`TELEPORT_DISTANCE`] in one frame sets the
//!   [`TELEPORT_TIMER`], otherwise the timer counts down by the frame time.
//!   Then the smash check (0x144746240) runs over every entry: a Smashable
//!   in state 2 or 3 whose plane the record's previous-to-current segment
//!   crosses (signs differ, either way) within the smash radius of its
//!   centre (0x14470ea30) charges RoadblockSmash (14) once per record and
//!   roadblock: the record's smashed set (rec+0x78) takes the entry after
//!   the fine call whatever the fine tracker decides.
//! - Per frame, the queued removals (0x144753780): an entry goes when no
//!   player is within MinDistanceToPlayer of its centre or its deadline has
//!   passed, sending state 1 (4 when its list is not empty).
//! - Every `UpdatePeriod * 0.1` s of accumulated frame time (one scan per
//!   frame at most): a deployed entry (state 2 or 3) stays while a record
//!   whose teleport timer has run out is within MaxDistanceToPlayer
//!   (0x14474d2c0), otherwise its removal is queued with no deadline
//!   (0x14474a520); an entry not deployed is skipped while the vehicle of
//!   any participant of the manager's set is within MinDistanceToPlayer
//!   (0x14474d5f0: its walk 0x144746480 of the set `[mgr+0x90]` tests only
//!   the participant's vehicle `+0x220`, so an AI driver's car counts; the
//!   removal's walk 0x14474a6d0 and the RPC send's 0x144031e10 of the same
//!   set do test the participant's player `+0x218`), and otherwise each
//!   record in
//!   turn is checked (0x144752540: the facing test when the roadblock uses
//!   it, `dot(centre - racer, forward) < 0` with `forward` the roadblock
//!   entity's world transform row 2 (0x14470ec30 on 0x1437a3730 of the
//!   entity, data byte +0x64); `distance^2 <= Max^2`; the racer's forward
//!   within the cone `dot >= cosf(4.18879)`, the racer read from its
//!   vehicle's transform, row 3 the position and row 2 the forward, at the
//!   scan's frame), then rolled
//!   (0x144752450): one draw of the manager's generator (seeded
//!   [`SEED`] by the constructor), against `1 - powf(1 - p, 0.1)` for
//!   Smashable, Static and Spikestrip and `p` for SuperStatic and
//!   Staggered, `p` the content's probability at the record's heat. The
//!   first successful roll deploys the entry (state 2) and ends the record
//!   loop for it; a record that has not yet deployed that entry (rec+0x40)
//!   is charged RoadblockDeploy (13).
//! - The fines go through the racer's fine tracker (0x1446305c0, the
//!   shared limiter); the caller runs it.
//! - The collision handler (0x144750ce0) sets state 3 and queues the
//!   removal after DespawnTimeout ([`Manager::collision`]).
//!
//! FITTED (lane-rblock, `own_deploys`): all 49 of the racer's own official
//! deploys (drag ep4 38, MRO ep3 11) pass that check at the host's view of
//! the car in the deploy's row, with the selector map of `scene_endpoint`.
//!
//! FITTED (lane-rblk, research note §11.63): none of those 49 deploys has a
//! vehicle the capture shows (traffic, cop or racer, whoever drives it)
//! within 100 m of the roadblock at its row (the nearest are 100.2 m and
//! 102.8 m away); of the 909 times the check offers a roadblock with a
//! chance in MRO ep3, 353 have such a vehicle and none of them deployed (D2
//! 133 deployed in the scan a traffic car left its 100 m, drag's D3 54 one
//! second after the nearest car's deletion).
//!
//! TRACED: entering the escape list creates or reactivates the chased racer's
//! record (0x1446676b1 calls 0x144749c20) and updates its heat (0x1446676ef).
//! Entering the cooldown list suspends its deploy rolls (0x14466740a), until
//! a re-spot reactivates the same record (0x144749d4d). The cooldown's
//! field 0x8e67b649 links to the EscapeChaseTargetProvider. The scan skips
//! inactive records (0x144753510) and draws once per eligible active record,
//! even at zero probability (0x144752450). The pursuit's outcome removes the
//! record (0x144752a30 at 0x14466393f, 0x14466aedb, 0x14466be39).
//!
//! INFERRED: the update runs while the session has a player with a
//! vehicle (link `0x4012c55a`, shared with the dispatch manager: the
//! official removals in MRO ep3's outcome row 143220 need the update to run
//! once the record is gone); a racer's record lives from its pursuit's
//! creation to its outcome
//! with the pursuit's heat (field 16) as its heat index; the entries keep
//! the content's link order, districts D1 to D4.
//!
//! A race reserves roadblocks on its course and approach (0x14474e1a0),
//! until the last race using each roadblock ends (0x14474e4c0).
//! NOT MODELLED: the external-control path (entity byte +0x1d8:
//! 0x144746570, 0x14474d450); which physics contact calls the collision
//! handler (no state 3 is on the wire in any capture); the per-player send
//! filter 0x144031e10 (every RPC goes to the world). OPEN (lane-rblock,
//! research note §11.49): the official draws are not reproduced. The
//! generator's state at a pursuit is the session's history: other humans'
//! records drew from it (MRO: 32 of the capture's 43 deploy RPCs before ep3
//! fall in other racers' pursuits; drag ep4: 64 of the window's 102), and
//! no draw index over the whole period fits MRO ep3's 11 deploys with this
//! model; on MRO ep3's eligible candidates the model expects about 16
//! Smashable deploys before heat 6 where the official host made 5 (the
//! Static count fits).
//!
//! RECORDED INPUT ([`recorded`]): a replay of a recorded drive may give the
//! world loop the official host's own deployment decisions for the pursued
//! racer (the capture's state-2 rows), taken in place of the roll and of
//! this server's own AI cars near a site. Only an embedding program can
//! supply them; the server's own starts never do.
use nfs_content::pursuit::{
    Action,
    roadblocks::{Kind, Roadblock, Roadblocks},
};
use nfs_world::crt_math::{cosf, powf};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub mod recorded;

/// A record's move in one frame that starts its teleport timer (0x141f26bf8).
pub const TELEPORT_DISTANCE: f32 = 100.;
/// The teleport timer (rec+0x30).
pub const TELEPORT_TIMER: f32 = 3.;
/// The generator's seed (0x1433f5330 in mode 0 with offset 0).
pub const SEED: u32 = 0x759d_c150;
/// The deploy cone's angle, radians (0x142300cd8).
const CONE_ANGLE: u32 = 0x4086_0a92;
/// UpdatePeriod's unit and the roll's exponent (0x141f26ba4).
const TENTH: u32 = 0x3dcc_cccd;
/// The crossing test's bound on the segment's normal component (0x141f5a0c0).
const CROSSING_EPSILON: u32 = 0x3586_37bd;
/// The draw's scale (0x141f5c738).
const UNIT: u32 = 0x3380_0000;
/// Bound on racer records.
const MAX_RECORDS: usize = 64;

/// Entry states on the wire (`D?_Cops` RPC argument).
pub const REMOVED: u32 = 1;
pub const DEPLOYED: u32 = 2;
pub const SMASHED: u32 = 3;
pub const RESERVED: u32 = 4;

/// The manager's generator (0x143400140): `s = s * 630360016 mod (2^31 -
/// 1)` in two steps (multipliers 24112 and 26143), each by the routine's
/// 16-bit split; the draw is `(((s | 0x80) >> 7) + 1) * 2^-24`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Random(i32);
impl Default for Random {
    fn default() -> Self {
        Self::seeded(SEED)
    }
}
impl Random {
    /// The seeding routine's tail (0x1433f5475): zero becomes one and bit
    /// 31 is cleared.
    pub fn seeded(seed: u32) -> Self {
        let s = seed as i32;
        Self((if s == 0 { 1 } else { s }) & 0x7fff_ffff)
    }
    pub fn state(&self) -> u32 {
        self.0 as u32
    }
    fn step(x: i32, a: i32) -> i32 {
        let lo = x & 0xffff;
        let hi = x >> 16;
        let low = lo.wrapping_mul(a);
        let high = hi.wrapping_mul(a).wrapping_add(low >> 16);
        let r = ((high & 0x7fff) << 16)
            .wrapping_add(high >> 15)
            .wrapping_add(0x8000_0001u32 as i32)
            .wrapping_add(low & 0xffff);
        r.wrapping_add(if r < 0 { 0x7fff_ffff } else { 0 })
    }
    /// The next draw in `(0, 1]`.
    pub fn draw(&mut self) -> f32 {
        let x = if self.0 == 0 { 1 } else { self.0 };
        let s = Self::step(Self::step(x, 0x5e30), 0x661f);
        self.0 = s;
        (((s | 0x80) >> 7) + 1) as f32 * f32::from_bits(UNIT)
    }
}

/// A player's vehicle this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Racer {
    pub id: u16,
    pub position: [f32; 3],
    /// The vehicle's forward (transform row 2).
    pub forward: [f32; 3],
}

/// What the manager publishes, in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The entry's state RPC on its district's `D?_Cops` SubLevel ghost, at
    /// the roadblock's serializer.
    State {
        district: usize,
        serializer: usize,
        state: u32,
    },
    /// A fine for the racer's tracker: [`Action::RoadblockDeploy`] or
    /// [`Action::RoadblockSmash`].
    Fine {
        racer: u16,
        action: Action,
        entry: usize,
    },
}

/// A deploy candidate the roll decides (an eligible entry and record).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub now: f64,
    pub entry: usize,
    pub district: usize,
    pub serializer: usize,
    pub kind: Kind,
    pub racer: u16,
    pub heat: usize,
    /// The probability the draw is compared with.
    pub p: f32,
}

#[derive(Clone, Debug)]
struct Entry {
    district: usize,
    index: usize,
    state: u32,
    reservations: usize,
    /// RECORDED INPUT of a replay ([`recorded::Standing`]): the official
    /// host held this entry deployed for a racer this session does not
    /// have. Never set without recorded input.
    held: bool,
}

#[derive(Clone, Debug)]
struct Record {
    racer: u16,
    heat: usize,
    inactive: bool,
    current: [f32; 3],
    previous: [f32; 3],
    timer: f32,
    /// rec+0x40: the entries deployed for this record (each fined once).
    deployed: BTreeSet<usize>,
    /// rec+0x60.
    deploys: u32,
    /// rec+0x78: the entries this record has smashed.
    smashed: BTreeSet<usize>,
}

/// The session's roadblock manager.
#[derive(Clone, Debug)]
pub struct Manager {
    content: Arc<Roadblocks>,
    entries: Vec<Entry>,
    records: Vec<Record>,
    /// Roadblocks held by each live game mode, in content order for release.
    routes: BTreeMap<u16, Vec<usize>>,
    /// Queued removals with their deadlines (0x14474a520).
    pending: Vec<(usize, f64)>,
    accumulator: f32,
    random: Random,
    now: Option<f64>,
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn length_squared(a: [f32; 3]) -> f32 {
    dot(a, a)
}

/// The sign 0x14470ea30 takes: zero, else one with the value's sign.
fn sign(x: f32) -> f32 {
    if -x.abs() >= 0. {
        0.
    } else if x >= 0. {
        1.
    } else {
        -1.
    }
}

/// The crossing test 0x14470ea30: the segment `previous -> current` changes
/// side of the roadblock's plane and meets it within the smash radius.
pub fn crosses(roadblock: &Roadblock, current: [f32; 3], previous: [f32; 3]) -> bool {
    let n = roadblock.forward;
    let d = roadblock.plane_d();
    // `(x, y, z, 1) . (n, d)` summed as the routine's pair shuffles do.
    let side = |p: [f32; 3]| (p[0] * n[0] + p[1] * n[1]) + (p[2] * n[2] + d);
    if sign(side(current)) == sign(side(previous)) {
        return false;
    }
    let along = sub(previous, current);
    let denominator = dot(n, along);
    if denominator.abs() <= f32::from_bits(CROSSING_EPSILON) {
        return false;
    }
    let t = -((dot(n, current) + d) / denominator);
    let at = [
        t * along[0] + current[0],
        t * along[1] + current[1],
        t * along[2] + current[2],
    ];
    length_squared(sub(at, roadblock.centre)) <= roadblock.radius_squared
}

/// The deploy check 0x144752540 for one racer.
pub fn deployable(roadblock: &Roadblock, racer: &Racer, max_distance: f32) -> bool {
    let to = sub(roadblock.centre, racer.position);
    if roadblock.use_facing && dot(to, roadblock.forward) >= 0. {
        return false;
    }
    let distance_squared = length_squared(to);
    if distance_squared > max_distance * max_distance {
        return false;
    }
    let distance = distance_squared.sqrt();
    if distance <= 0. {
        return false;
    }
    let unit = [to[0] / distance, to[1] / distance, to[2] / distance];
    dot(racer.forward, unit) >= cosf(f32::from_bits(CONE_ANGLE))
}

/// The probability the roll compares a draw with (0x144752450).
pub fn deploy_probability(kind: Kind, p: f32) -> f32 {
    match kind {
        Kind::SuperStatic | Kind::Staggered => p,
        Kind::Smashable | Kind::Static | Kind::Spikestrip => {
            1. - powf(1. - p, f32::from_bits(TENTH))
        }
    }
}

impl Manager {
    pub fn new(content: Arc<Roadblocks>) -> Self {
        let entries = content
            .districts
            .iter()
            .enumerate()
            .flat_map(|(district, d)| {
                (0..d.roadblocks.len()).map(move |index| Entry {
                    district,
                    index,
                    state: 0,
                    reservations: 0,
                    held: false,
                })
            })
            .collect();
        Self {
            content,
            entries,
            records: Vec::new(),
            routes: BTreeMap::new(),
            pending: Vec::new(),
            accumulator: 0.,
            random: Random::default(),
            now: None,
        }
    }
    fn roadblock(&self, entry: usize) -> &Roadblock {
        let e = &self.entries[entry];
        &self.content.districts[e.district].roadblocks[e.index]
    }
    /// The deployed state of each entry, by (district, serializer).
    pub fn state(&self, district: usize, serializer: usize) -> Option<u32> {
        self.entries
            .iter()
            .position(|e| {
                e.district == district
                    && self.content.districts[district].roadblocks[e.index].serializer == serializer
            })
            .map(|n| self.entries[n].state)
    }
    /// An entry's district and serializer (the indexes [`Event::Fine`]
    /// names).
    pub fn entry(&self, entry: usize) -> Option<(usize, usize)> {
        let e = self.entries.get(entry)?;
        Some((
            e.district,
            self.content.districts[e.district].roadblocks[e.index].serializer,
        ))
    }
    pub fn records(&self) -> impl Iterator<Item = u16> + '_ {
        self.records.iter().map(|r| r.racer)
    }
    pub fn routes(&self) -> impl Iterator<Item = u16> + '_ {
        self.routes.keys().copied()
    }
    /// Reserve each roadblock the course crosses, including the driver's road
    /// to the first checkpoint. Checkpoint legs test nearby entries only
    /// (0x144751550); the approach has no endpoint bound (0x144751010).
    pub fn reserve_route(
        &mut self,
        mode: u16,
        navigation: &crate::event_ai::navigation::Navigation,
        course: &nfs_content::events::GameMode,
        car: [f32; 3],
        now: f64,
    ) -> Result<Vec<Event>, nfs_world::replication::Error> {
        let points = &course.checkpoint_points;
        if self.routes.contains_key(&mode) || points.is_empty() {
            return Ok(Vec::new());
        }
        let mut entries = Vec::new();
        let mut leg = |from: [f32; 3], next: usize, checkpoint: bool| {
            let Some(path) = navigation.path_to_checkpoint(from, next, 5.)? else {
                return Ok(());
            };
            let to = points[next];
            let bound = 2. * length_squared(sub(to, from));
            for entry in 0..self.entries.len() {
                let rb = self.roadblock(entry);
                if checkpoint
                    && (length_squared(sub(rb.centre, from)) >= bound
                        || length_squared(sub(rb.centre, to)) >= bound)
                {
                    continue;
                }
                if !entries.contains(&entry) && path.windows(2).any(|p| crosses(rb, p[0], p[1])) {
                    entries.push(entry);
                }
            }
            Ok::<_, nfs_world::replication::Error>(())
        };
        if course.laps > 1 && points.len() > 1 {
            leg(points[points.len() - 1], 0, true)?;
        }
        for next in 1..points.len() {
            leg(points[next - 1], next, true)?;
        }
        leg(car, 0, false)?;
        let mut out = Vec::new();
        for &entry in &entries {
            self.entries[entry].reservations += 1;
            if matches!(self.entries[entry].state, DEPLOYED | SMASHED) {
                self.queue_removal(
                    entry,
                    now + f64::from(self.content.settings.despawn_timeout),
                );
            } else {
                self.set_state(entry, RESERVED, &mut out);
            }
        }
        entries.sort_unstable();
        self.routes.insert(mode, entries);
        Ok(out)
    }

    pub fn release_route(&mut self, mode: u16) -> Vec<Event> {
        let mut out = Vec::new();
        for entry in self.routes.remove(&mode).unwrap_or_default() {
            self.entries[entry].reservations -= 1;
            if self.entries[entry].reservations == 0 {
                self.set_state(entry, REMOVED, &mut out);
            }
        }
        out
    }
    /// The distance from `position` to the nearest deployed (state 2 or 3)
    /// Static, SuperStatic or Staggered roadblock's centre (0x14474b800,
    /// TRACED: Smashable and Spikestrip entries are skipped), or `None`
    /// for none (FLT_MAX). The TargetVisibility's `+0x214`
    /// (`pursuit::host`).
    pub fn target_distance(&self, position: [f32; 3]) -> Option<f32> {
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| matches!(e.state, 2 | 3))
            .map(|(n, _)| self.roadblock(n))
            .filter(|rb| !matches!(rb.kind, Kind::Smashable | Kind::Spikestrip))
            .map(|rb| length_squared(sub(position, rb.centre)))
            .reduce(f32::min)
            .map(f32::sqrt)
    }
    /// The racer's record count of first deploys (rec+0x60).
    pub fn deploys(&self, racer: u16) -> Option<u32> {
        self.records
            .iter()
            .find(|r| r.racer == racer)
            .map(|r| r.deploys)
    }

    /// Escape entry creates or reactivates the racer's record (0x144749c20).
    /// Its heat follows the pursuit (0x144752e70).
    pub fn record(&mut self, racer: u16, heat: usize, position: [f32; 3]) {
        if let Some(r) = self.records.iter_mut().find(|r| r.racer == racer) {
            r.heat = heat;
            r.inactive = false;
            return;
        }
        if self.records.len() >= MAX_RECORDS {
            return;
        }
        self.records.push(Record {
            racer,
            heat,
            inactive: false,
            current: position,
            previous: position,
            timer: 0.,
            deployed: BTreeSet::new(),
            deploys: 0,
            smashed: BTreeSet::new(),
        });
    }
    /// Pause new deployments for a racer who has entered cooldown.
    pub fn cooldown(&mut self, racer: u16) {
        if let Some(record) = self.records.iter_mut().find(|r| r.racer == racer) {
            record.inactive = true;
        }
    }

    /// The racer's record goes (0x144752a30).
    pub fn remove_record(&mut self, racer: u16) {
        self.records.retain(|r| r.racer != racer);
    }

    fn set_state(&mut self, entry: usize, state: u32, out: &mut Vec<Event>) {
        self.entries[entry].state = state;
        let e = &self.entries[entry];
        out.push(Event::State {
            district: e.district,
            serializer: self.content.districts[e.district].roadblocks[e.index].serializer,
            state,
        });
    }
    fn queue_removal(&mut self, entry: usize, deadline: f64) {
        // The first request owns the deadline (0x14474a53b).
        if !self.pending.iter().any(|(e, _)| *e == entry) {
            self.pending.push((entry, deadline));
        }
    }
    /// A player's vehicle within MinDistanceToPlayer of the entry
    /// (0x14474a6d0: participants with a player and a vehicle).
    fn near_player(&self, entry: usize, players: &[Racer]) -> bool {
        let rb = self.roadblock(entry);
        let min = self.content.settings.min_distance;
        players
            .iter()
            .any(|p| length_squared(sub(p.position, rb.centre)) < min * min)
    }
    /// Any participant's vehicle within MinDistanceToPlayer of the entry
    /// (0x14474d5f0 -> 0x144746480: every participant of the set with a
    /// vehicle, with or without a player).
    fn near_vehicle(&self, entry: usize, players: &[Racer], others: &[[f32; 3]]) -> bool {
        let rb = self.roadblock(entry);
        let min = self.content.settings.min_distance;
        self.near_player(entry, players)
            || others
                .iter()
                .any(|&at| length_squared(sub(at, rb.centre)) < min * min)
    }

    fn find(&self, district: usize, serializer: usize) -> Option<usize> {
        self.entries.iter().position(|e| {
            e.district == district
                && self.content.districts[district].roadblocks[e.index].serializer == serializer
        })
    }
    /// RECORDED INPUT of a replay ([`recorded::Standing`]): the official
    /// host's rows show this roadblock deployed with no fine on the pursued
    /// racer (for whom is not known, see [`recorded`]). The
    /// entry goes to state 2 with no record fined, is not rolled, and stays
    /// until [`Self::release`] whatever this session's records do; the
    /// smash check sees it as any deployed entry. No caller without
    /// recorded input.
    pub fn hold(&mut self, district: usize, serializer: usize) -> Vec<Event> {
        let mut out = Vec::new();
        if let Some(entry) = self.find(district, serializer) {
            self.entries[entry].held = true;
            self.pending.retain(|(e, _)| *e != entry);
            if self.entries[entry].state != DEPLOYED {
                self.set_state(entry, DEPLOYED, &mut out);
            }
        }
        out
    }
    /// The official host's removal of a roadblock held by [`Self::hold`]:
    /// state 1, or 4 while a course of this session reserves it.
    pub fn release(&mut self, district: usize, serializer: usize) -> Vec<Event> {
        let mut out = Vec::new();
        if let Some(entry) = self.find(district, serializer)
            && std::mem::take(&mut self.entries[entry].held)
        {
            self.pending.retain(|(e, _)| *e != entry);
            let state = if self.entries[entry].reservations == 0 {
                REMOVED
            } else {
                RESERVED
            };
            self.set_state(entry, state, &mut out);
        }
        out
    }

    /// RECORDED INPUT of a replay: one [`recorded::Change`].
    pub fn apply(&mut self, change: recorded::Change) -> Vec<Event> {
        use recorded::Change;
        match change {
            Change::Hold {
                district,
                serializer,
            } => self.hold(district, serializer),
            Change::Release {
                district,
                serializer,
            } => self.release(district, serializer),
            Change::Free {
                district,
                serializer,
            } => {
                self.free(district, serializer);
                Vec::new()
            }
        }
    }
    /// RECORDED INPUT of a replay: the pursuit whose recorded rows held this
    /// roadblock has ended; the manager's own removal takes it from here.
    pub fn free(&mut self, district: usize, serializer: usize) {
        if let Some(entry) = self.find(district, serializer) {
            self.entries[entry].held = false;
        }
    }

    /// The collision handler (0x144750ce0) for a player's vehicle: state 3
    /// and the removal after DespawnTimeout. Which contact calls it is NOT
    /// MODELLED (no caller in the world loop).
    pub fn collision(&mut self, entry: usize, now: f64) -> Vec<Event> {
        let mut out = Vec::new();
        if entry < self.entries.len() {
            self.set_state(entry, SMASHED, &mut out);
            let timeout = f64::from(self.content.settings.despawn_timeout);
            self.queue_removal(entry, now + timeout);
        }
        out
    }

    /// One host frame at `now` with the traced roll, in a set whose only
    /// vehicles are the players'.
    pub fn frame(&mut self, now: f64, players: &[Racer]) -> Vec<Event> {
        self.frame_among(now, players, &[])
    }

    /// One host frame at `now` with the traced roll. `others` are the
    /// vehicles of the set's participants without a player (AI drivers:
    /// traffic, cops, racers): they keep a nearby entry from being rolled,
    /// as the players' do, and nothing else.
    pub fn frame_among(&mut self, now: f64, players: &[Racer], others: &[[f32; 3]]) -> Vec<Event> {
        self.frame_among_with(now, players, others, |random, c| c.p > random.draw())
    }

    /// One host frame at `now`; `roll` decides each candidate from the
    /// manager's generator (the traced roll is [`Self::frame`]).
    pub fn frame_with(
        &mut self,
        now: f64,
        players: &[Racer],
        roll: impl FnMut(&mut Random, &Candidate) -> bool,
    ) -> Vec<Event> {
        self.frame_among_with(now, players, &[], roll)
    }

    /// [`Self::frame_among`] with `roll` deciding each candidate.
    pub fn frame_among_with(
        &mut self,
        now: f64,
        players: &[Racer],
        others: &[[f32; 3]],
        mut roll: impl FnMut(&mut Random, &Candidate) -> bool,
    ) -> Vec<Event> {
        let mut out = Vec::new();
        // The manager receives this frame's time even after an empty frame.
        let dt = self.now.replace(now).map_or(0., |t| (now - t).max(0.)) as f32;
        // INFERRED: the update returns while the session has no player.
        if players.is_empty() {
            return out;
        }
        // The records (0x1447538d0) and each one's smash check.
        for n in 0..self.records.len() {
            let Some(racer) = players.iter().find(|p| p.id == self.records[n].racer) else {
                continue;
            };
            let r = &mut self.records[n];
            r.previous = r.current;
            r.current = racer.position;
            if length_squared(sub(r.current, r.previous)) > TELEPORT_DISTANCE * TELEPORT_DISTANCE {
                r.timer = TELEPORT_TIMER;
            } else {
                r.timer -= dt;
            }
            let (current, previous, id) = (r.current, r.previous, r.racer);
            for entry in 0..self.entries.len() {
                let e = &self.entries[entry];
                if !matches!(e.state, DEPLOYED | SMASHED) {
                    continue;
                }
                let rb = self.roadblock(entry);
                if rb.kind != Kind::Smashable || !crosses(rb, current, previous) {
                    continue;
                }
                let r = &mut self.records[n];
                if r.smashed.insert(entry) {
                    out.push(Event::Fine {
                        racer: id,
                        action: Action::RoadblockSmash,
                        entry,
                    });
                }
            }
        }
        // The queued removals (0x144753780).
        let pending = std::mem::take(&mut self.pending);
        for (entry, deadline) in pending {
            if !self.near_player(entry, players) || now > deadline {
                let state = if self.entries[entry].reservations == 0 {
                    REMOVED
                } else {
                    RESERVED
                };
                self.set_state(entry, state, &mut out);
            } else {
                self.pending.push((entry, deadline));
            }
        }
        // The scan every UpdatePeriod tenths.
        self.accumulator += dt;
        let period = self.content.settings.update_period * f32::from_bits(TENTH);
        if self.accumulator < period {
            return out;
        }
        self.accumulator -= period;
        let max = self.content.settings.max_distance;
        for entry in 0..self.entries.len() {
            if self.entries[entry].reservations != 0 {
                continue;
            }
            let rb = self.roadblock(entry).clone();
            if matches!(self.entries[entry].state, DEPLOYED | SMASHED) {
                if self.entries[entry].held {
                    continue;
                }
                let kept = self.records.iter().any(|r| {
                    r.timer <= 0. && length_squared(sub(r.current, rb.centre)) < max * max
                });
                if !kept {
                    self.queue_removal(entry, f64::INFINITY);
                }
                continue;
            }
            if self.near_vehicle(entry, players, others) {
                continue;
            }
            for n in 0..self.records.len() {
                let record = &self.records[n];
                if record.inactive {
                    continue;
                }
                let Some(racer) = players.iter().find(|p| p.id == record.racer) else {
                    continue;
                };
                if !deployable(&rb, racer, max) {
                    continue;
                }
                let e = &self.entries[entry];
                let p = self.content.settings.probability(rb.kind, record.heat);
                let candidate = Candidate {
                    now,
                    entry,
                    district: e.district,
                    serializer: rb.serializer,
                    kind: rb.kind,
                    racer: record.racer,
                    heat: record.heat,
                    p: deploy_probability(rb.kind, p),
                };
                if !roll(&mut self.random, &candidate) {
                    continue;
                }
                self.set_state(entry, DEPLOYED, &mut out);
                let r = &mut self.records[n];
                if r.deployed.insert(entry) {
                    r.deploys += 1;
                    out.push(Event::Fine {
                        racer: r.racer,
                        action: Action::RoadblockDeploy,
                        entry,
                    });
                }
                break;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
