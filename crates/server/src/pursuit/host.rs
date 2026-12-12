// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The host decisions that follow a client report (#409, police round 2):
//! a [`Host`] wraps one [`Pursuit`] and turns the pursued client's reports
//! into the machine's inputs, with the installed escape and cooldown
//! timings ([`EscapeTimings`]). Sans-IO like the machine: the caller passes
//! the time and the decoded reports and gets the outputs in order.
//!
//! Frame convention: a report carries its arrival time. The caller applies
//! every report received since the last frame, in arrival order and at its
//! arrival time, and only then advances the clock to the frame;
//! [`Host::frame`] does both. The clock never runs backwards (the machine
//! refuses it), so a report held until after `advance(frame)` could only be
//! applied at the frame time, later than it arrived. That moves decisions:
//! in Manu mode 4920 cop 3516 sees the racer again 0.042 s before the
//! creation bound, and the official host started no cooldown; applied at
//! the next 100 ms frame instead, the report lets the bound start one.
//!
//! Grounding (research note "Pursuit specification — 2026-12-03", section
//! 11; `tools/conformance/pursuit_rules.py` over the nine official
//! fixtures and the grounding timelines of all decoded episodes). Native
//! functions and capture observations are identified with each rule below.
//!
//! - Offences: every CopSmash, VehicleCollision, ObjectSmash and
//!   VehicleNearMiss fine of the nine fixtures follows a client report on
//!   the pursuit's `illegalactivityplb` (selectors 4, 8, 1 and the
//!   near-miss call) 0.08-0.54 s later (141 reports fined, no fine without
//!   a report). A report is fined at the descriptor amount unless the
//!   action's FineLimit applies (7 reports) or the pursuit is in cooldown
//!   or has ended (7 reports, none fined). The FineLimit is not applied
//!   here: it is the racer's one limiter 0x14462ca20 (TRACED, shared by
//!   the plb stage, the pursuit and after it), which lives in the racer's
//!   [`super::tracker::Tracker`]; the caller passes every
//!   [`Report::Offence`] through it first and reports only a passed one
//!   (`net::players::pursuits`). The plb's events reach onActionDetected
//!   through the IllegalActivityInterface's event map (TRACED, 0x14462d090
//!   -> 0x14462d1d6; the docs of `Pursuit::charge_and_publish`); which
//!   client call carries which event is the fixtures' correlation. Over
//!   the nine fixtures the tracker's limiter on report times refuses
//!   exactly the 7 limited reports and passes the 141 fined ones (research
//!   spec §11.15; test `the_fixtures_limited_reports_never_reach_the_host`
//!   on the three fixtures with limited reports). The
//!   offence limiter runs before fineAdd (0x1446301ec–0x144630248).
//!   fineAdd requires the fine tracker to be enabled and to have a target
//!   (0x144600e94–0x144600ebd). A report can spend the driver's allowance
//!   even when this second check prevents a charge.
//!   [`Pursuit::set_cop_distances`] uses the current chasing cars to
//!   calculate the surcharge. One additional car within 30 m can raise a
//!   $150 collision fine to $165, or to $190 within 15 m. The amount
//!   therefore depends on which cars are still chasing and where they are.
//! - Lost sight (TRACED, lane-sight: the escape state's update 0x14466c3e0,
//!   run every host frame from 0x14466af70 once the pursued racer entered
//!   the escape state, `+0x338` set at 0x144667694; the racer is on the
//!   CopMap from the creation). The client reports each cop that starts
//!   (TargetVisibility selector 46 method 2, 0x144634230) or stops
//!   (method 3, 0x144630e30) seeing the racer; both handlers only change
//!   the state of a cop already in the ServerTargetVisibilityEntity's map
//!   (`+0x1e0`, states 0 added, 1 lost, 2 sees, reader 0x14462e320), so a
//!   report on any other cop is ignored ([`Effect::NotListed`]). The map
//!   takes a cop when it joins (the host's method 0, drag ep4 4355 at row
//!   75591) and the creation cop with the mode (field 53), and loses it at
//!   the host's method 1 (a ChaseInterface drop, [`Report::CopRemoved`]);
//!   a cooldown keeps it. Method 4 (0x144634140) sets or clears the
//!   entity's `+0x1c8` participant, the spotter ([`Report::Spotter`]).
//!   Per frame, with the frame time `dt`, the hidden time `+0x348` (from
//!   `TimeHiddenUntilCooldown`, ctor 0x14465fd3d) is put back to
//!   `TimeHiddenUntilCooldown` when any of these holds, and otherwise
//!   falls by `dt`, not below 0:
//!   1. the allowed time `+0x34c` (from `TimeBeforeCooldownAllowed`) is
//!      still above 0; it falls by `dt` in that frame;
//!   2. the racer is within `CooldownVisibleRadiusToRoadblocks` of a
//!      deployed Static, SuperStatic or Staggered roadblock (the entity's
//!      `+0x214`, 0x144637724 from the RoadblockManager's 0x14474b800);
//!   3. a spotter is set and has not crashed;
//!   4. the nearest chasing cop that has not crashed is nearer than
//!      `CooldownDistThreshold` (0x144663f10 over the escape state's
//!      participants, the CopMap), while no cop has reported yet or a cop
//!      that has not crashed sees the racer.
//!
//!   The cooldown starts when the hidden time is 0 after the frame
//!   (0x14466afe9 -> 0x14466b00f). The frame is the host's update walk
//!   in the server's PreSim pass ([`Host::walk`]); the
//!   world loop drives the session's frames on its walks
//!   ([`super::session::Session::tick_walks`]),
//!   before on its 50 ms ticks with the tick's time as `dt`. "Crashed" is the CopCrashDetector's
//!   flag (map `+0x68`, byte `+0x2c`, set at 0x144607f1b): its update
//!   0x1446161a0 counts the time a cop's up axis points below
//!   `cosf(160 degrees)` (0x4032b8c3) and sets the flag once that reaches
//!   `CrashDetectTime`; it resets the count otherwise and never clears the
//!   flag. The roadblock collision handler's call 0x144633f60 also sets it
//!   (NOT MODELLED: the handler has no traced caller, §11.38). Before
//!   (police-r13) the cooldown came `TimeHiddenUntilCooldown` after the
//!   last seeing cop's method 3 and not before creation + 9 s, every cop's
//!   report counting except a dropped one's.
//!   The cooldown decision precedes the mode's activation test in the
//!   same update (0x14466b00f, then 0x14466b014), so a racer can go into
//!   cooldown while still spotted. Once the caller gives the geometry, a
//!   chasing cop without a distance has no car and is skipped by the
//!   nearest-cop search (TRACED, lambda 0x14465dae0 at 0x14465db4f: a null
//!   vehicle `+0x220` takes the next participant); CONSTRUCTED, for a
//!   caller that never gives any pose: every chasing cop counts as near. The spotter (`+0x1c8`) is written only by the
//!   constructor, method 4 and the destructor (TRACED, every `+0x1c8`
//!   access of the entity's functions); the host's method 1 (a cop's
//!   removal) leaves it, so a spotter the client never clears keeps the
//!   hidden time full while its participant lives and has not crashed,
//!   car or no car. The token is weak: once the participant object is
//!   deleted the update reads it null (0x14462d6f0) and step 3 does not
//!   hold; the caller reports that deletion
//!   ([`Host::participant_deleted`], PUR-ESC-023 proposal). The flag is
//!   kept for every cop the caller gives a pose for (INFERRED: which cops
//!   the detector's map holds is not traced).
//! - Re-spot (TRACED, police-r13 review and lane-sight: the cooldown
//!   state's update 0x14466cfa0 (frame time in xmm1) to 0x14466d40a, per
//!   cop 0x14466d640 tail-calling 0x14466d530; content `TargetSpot`). Each
//!   host update during cooldown takes the racer's speed `v` (its vehicle's
//!   velocity length) and `k = clamp((v - TargetSpotLowSpeed) /
//!   (TargetSpotHighSpeed - TargetSpotLowSpeed), 0, 1)`; the spot
//!   distances are `MinD = lerp(MinDistanceAtLowSpeed,
//!   MinDistanceAtHighSpeed, k)` and `MaxD = lerp(MaxDistanceAtLowSpeed,
//!   MaxDistanceAtHighSpeed, k)` (the EngineOff pair below LowSpeed with
//!   the engine off). Per cop record: `d` = the 3D distance from the cop's
//!   car to the racer's car, `c = 1 - clamp((d - MinD) / (MaxD - MinD), 0,
//!   1)`; the cop sees when it has not crashed (0x14466d6ad), is in the
//!   TargetVisibility's visible list (its last client report is method 2)
//!   and `d <= MaxD`; its spotted time grows by the frame time while it
//!   sees and shrinks by it while not, kept in `[0, MaxSpottedTime]`; it
//!   has spotted once `time / (MinSpottedTime * c + MaxSpottedTime * (1 -
//!   c)) >= 1`, and the first cop that has spotted re-spots the pursuit
//!   (0x14466d363: `[rbx+0x343]`, then 0x14466d40a). Two more records come
//!   first (lane-sight): a spotter with a car re-spots the pursuit at once
//!   (0x14466d1d3-0x14466d304: `[rbx+0x343] = 1` when `+0x1c8` names a
//!   participant with a vehicle, the immediate path), and the roadblock
//!   record (0x14466d860 at 0x14466d2ca) sees while the racer is within
//!   `VisibleRadiusToRoadblocks` of a blocking roadblock at that
//!   roadblock's distance and re-spots once its own spotted time is full
//!   (`[rbx+0x2c0]`, its flag). On the official poses and reports
//!   (research `police-r13f/respot/respot.py`) the per-cop records put all
//!   ten official re-spots 0.03-0.45 s early (drag ep2 52.202, drag ep3
//!   32.9, 44.002, 65.793, 90.402, drag ep4 392.796, 591.701, 824.102,
//!   939.303 and 957.801) and none in the five cooldowns that end in an
//!   outcome. INFERRED: the engine flag (0x1441c86f0) reads as engine on
//!   for a driven racer (the client does not report it; taken as on); the
//!   records start at zero at each cooldown (no difference in the fit).
//!   TRACED (lane escape): once the caller gives the geometry, a cop it
//!   gives no distance for has no car and does not see, at closeness 0
//!   (0x14466d6d7: a null vehicle `+0x220` skips to the record with nothing
//!   seen). CONSTRUCTED, for a caller that never gives any pose: such a cop
//!   counts as close (`c = 1`, seeing by its report alone).
//! - Frames: the escape and cooldown updates run once per host frame, on
//!   the reports applied since the last one ([`Host::advance`] at a later
//!   time than the last frame); [`Host::report`] only changes the reported
//!   state (and runs the machine's own timed outputs).
//! - Surrender: the client's request (LOGIC entity 2 event 3762967).
//!
//! The world listener supplies road offences, pursuit triggers, cop joins
//! and roadblock reports. [`super::session::Session`] advances the chase,
//! arrest meter and results for the pursued driver.
use super::{Output, Pursuit, Refused, State};
use nfs_content::pursuit::{Action, EscapeTimings};
use std::collections::{BTreeMap, BTreeSet};

/// Bound on the cops one pursuit tracks (the official episodes name at most
/// a few dozen; drag ep4 has 53 patrol goals).
pub const MAX_COPS: usize = 64;

/// The crash detector's angle: 160 degrees (0x4032b8c3 at 0x1422b9fd8,
/// passed to the `cosf` thunk 0x144854088).
pub const CRASH_ANGLE: u32 = 0x4032_b8c3;

/// A client offence report on the pursuit's `illegalactivityplb`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Offence {
    /// Client selector 4 (RpcBool, method 0).
    CopSmash,
    /// Client selector 8 (RpcBool, method 0).
    VehicleCollision,
    /// Client selector 1 (method 0).
    ObjectSmash,
    /// The near-miss call (its selector is not read by the decoder).
    NearMiss,
}
impl Offence {
    pub fn action(self) -> Action {
        match self {
            Self::CopSmash => Action::CopSmash,
            Self::VehicleCollision => Action::VehicleCollision,
            Self::ObjectSmash => Action::ObjectSmash,
            Self::NearMiss => Action::VehicleNearMiss,
        }
    }
}

/// What the pursued client reported, or a cop the host removed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Report {
    /// TargetVisibility method 2 naming this cop participant.
    CopSees(u16),
    /// TargetVisibility method 3 naming this cop participant.
    CopLost(u16),
    /// The host removed this cop from the TargetVisibility map (its method
    /// 1: a ChaseInterface drop, a despawn; its own decision).
    CopRemoved(u16),
    /// TargetVisibility method 4: the participant it names, or `None` for
    /// the null reference (the entity's `+0x1c8`, module docs).
    Spotter(Option<u16>),
    /// An offence the racer's limiter already passed (module docs: the
    /// host applies no FineLimit of its own).
    Offence(Offence),
    /// The client's surrender request (LOGIC entity 2 event 3762967).
    SurrenderRequest,
}

/// What a report did besides its outputs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    Applied,
    /// An offence during cooldown or after the end: no fine (official: 7
    /// reports, none fined).
    Inactive,
    /// A visibility report on a cop the TargetVisibility map does not hold:
    /// the handler finds no entry and changes nothing (module docs).
    NotListed,
}

/// A cop's state in the TargetVisibility map (`+0x28` of its entry).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sight {
    /// 0: added, nothing reported yet.
    Added,
    /// 1: method 3.
    Lost,
    /// 2: method 2.
    Sees,
}

/// Conditions that hold the hidden-time countdown at its full value.
#[derive(Clone, Copy, serde::Serialize)]
pub(crate) struct EscapeHolds {
    pub initial_delay: bool,
    pub roadblock: bool,
    pub spotter: bool,
    pub close_pursuer: bool,
}

impl EscapeHolds {
    fn any(self) -> bool {
        self.initial_delay || self.roadblock || self.spotter || self.close_pursuer
    }
}

/// The crash detector's record of one cop (map `+0x68` entry: `+0x28` the
/// time upside down, `+0x2c` the flag).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Crash {
    upside_down: f32,
    crashed: bool,
}

/// The scene's crash record for each police participant (CopCrashDetector).
#[derive(Clone, Debug, Default)]
pub(crate) struct CrashDetector(BTreeMap<u16, Crash>);

impl CrashDetector {
    pub(crate) fn crashed(&self, cop: u16) -> bool {
        self.0.get(&cop).is_some_and(|c| c.crashed)
    }

    pub(crate) fn retain(&mut self, cops: &[u16]) {
        self.0.retain(|cop, _| cops.contains(cop));
    }

    /// The detector adds one simulation delta while the up axis points
    /// below cos(160 degrees). A crashed participant stays flagged.
    pub(crate) fn walk(&mut self, cops: impl Iterator<Item = (u16, bool)>, dt: f32, limit: f32) {
        for (cop, upside_down) in cops {
            if !self.0.contains_key(&cop) && self.0.len() >= MAX_COPS * 4 {
                continue;
            }
            let record = self.0.entry(cop).or_default();
            if record.crashed {
                continue;
            }
            if upside_down {
                record.upside_down += dt;
                record.crashed = record.upside_down >= limit;
            } else {
                record.upside_down = 0.0;
            }
        }
    }
}

/// One pursuit and the client reports that drive it.
#[derive(Clone, Debug)]
pub struct Host {
    pursuit: Pursuit,
    timings: EscapeTimings,
    /// The TargetVisibility map (module docs).
    listed: BTreeMap<u16, Sight>,
    /// Its cops in state 2 (the visible list, 0x14462e320).
    seeing: BTreeSet<u16>,
    /// The entity's `+0x1c8` (method 4).
    spotter: Option<u16>,
    /// The escape state's participants besides the racer (the CopMap), as
    /// the caller last gave them ([`Self::set_chasing`]).
    chasing: BTreeSet<u16>,
    /// The escape state's hidden time `+0x348` and allowed time `+0x34c`.
    hidden: f32,
    allowed: f32,
    /// Whether the pursuit was in cooldown at the last clock step: the
    /// spotted times restart on every change.
    cooling: bool,
    /// The racer's speed (m/s), each cop's distance from the racer (m), the
    /// cops upside down and the racer's distance to the nearest blocking
    /// roadblock, as the caller last gave them ([`Self::set_geometry`],
    /// [`Self::set_upside_down`], [`Self::set_roadblock_distance`]).
    racer_speed: f32,
    distances: BTreeMap<u16, f32>,
    /// Whether the caller has given the geometry ([`Self::set_geometry`]):
    /// from then on a cop without a distance has no car. Before it, no
    /// cop has a pose (CONSTRUCTED: the reports alone decide).
    posed: bool,
    upside_down: Option<BTreeSet<u16>>,
    roadblock: Option<f32>,
    /// The crash detector's records.
    crashes: CrashDetector,
    /// Each cop's spotted time in the current cooldown (0x14466d530's
    /// record `+0xc`), and the roadblock record's.
    spotted: BTreeMap<u16, f32>,
    roadblock_spotted: f32,
    /// The last host frame.
    frame_clock: Option<f64>,
    /// Current racer vehicle IsCrashed and the cooldown state's previous
    /// sample (+0x342), checked even before the racer enters cooldown.
    racer_crashed: bool,
    racer_crashed_last_walk: bool,
    /// The first host frame whose HeatEscalation pass may activate the
    /// mode ([`Self::start_late`]); `None`: from the creation.
    escalates_from: Option<f64>,
}

impl Host {
    pub fn new(pursuit: Pursuit, timings: EscapeTimings) -> Result<Self, Refused> {
        let l = timings.lost_sight;
        let floats = [
            timings.time_hidden_until_cooldown,
            timings.time_before_cooldown_allowed,
            timings.min_spotted_time,
            l.cooldown_dist_threshold,
            l.cooldown_visible_radius_to_roadblocks,
            l.visible_radius_to_roadblocks,
            l.crash_detect_time,
        ];
        if floats.iter().any(|v| !v.is_finite() || *v < 0.0) {
            return Err(Refused::Range);
        }
        let cooling = pursuit.state() == State::Cooldown;
        Ok(Self {
            hidden: timings.time_hidden_until_cooldown,
            allowed: timings.time_before_cooldown_allowed,
            pursuit,
            timings,
            listed: BTreeMap::new(),
            seeing: BTreeSet::new(),
            spotter: None,
            chasing: BTreeSet::new(),
            cooling,
            racer_speed: 0.0,
            distances: BTreeMap::new(),
            posed: false,
            upside_down: Some(BTreeSet::new()),
            roadblock: None,
            crashes: CrashDetector::default(),
            spotted: BTreeMap::new(),
            roadblock_spotted: 0.0,
            frame_clock: None,
            racer_crashed: false,
            racer_crashed_last_walk: false,
            escalates_from: None,
        })
    }

    /// The mode's entities start at `at`, after its creation: no
    /// HeatEscalation pass activates it on an earlier frame. TRACED: the
    /// activation's charge comes from the HeatEscalation PreSim update
    /// 0x1446344a0, which takes a new mode's entity only once it is
    /// registered (0x14375e1f0 at 0x1446344ac; registration at the init
    /// 0x144631350) and writes BustingEnabled on its first pass
    /// (0x14463451b..0x1446345a1); `activate` 0x14466a8d0 has no other gate
    /// than the escape state's state. When the start is late is the
    /// caller's (proposal `pursuit-chase-starts-late-after-a-recent-pursuit`).
    pub fn start_late(&mut self, at: f64) {
        self.escalates_from = Some(at);
    }

    pub(super) fn loudhailer_busting_threshold(&self) -> f32 {
        self.timings.loudhailer_busting_threshold
    }

    pub fn pursuit(&self) -> &Pursuit {
        &self.pursuit
    }
    /// The host's own decisions (activation, behaviour fines, busts). A
    /// cooldown or re-spot decided here is picked up at the next clock step.
    /// A fine given through [`Pursuit::fine`] must have passed the racer's
    /// limiter ([`super::tracker::Tracker::offence`]) already; nothing here
    /// enforces it (the fines that pass it officially and are NOT MODELLED:
    /// [`Pursuit::fine`]).
    pub fn pursuit_mut(&mut self) -> &mut Pursuit {
        &mut self.pursuit
    }
    /// The cops whose last report is method 2 (the visible list).
    pub fn seeing(&self) -> &BTreeSet<u16> {
        &self.seeing
    }
    /// The TargetVisibility map's cops and their states.
    pub fn listed(&self) -> &BTreeMap<u16, Sight> {
        &self.listed
    }
    /// The hidden time left (module docs).
    pub fn hidden(&self) -> f32 {
        self.hidden
    }
    /// World time in seconds of the most recent committed host simulation frame.
    pub(crate) fn last_frame(&self) -> Option<f64> {
        self.frame_clock
    }
    /// Whether the crash detector flagged this cop.
    pub fn crashed(&self, cop: u16) -> bool {
        self.crashes.crashed(cop)
    }
    /// The TargetVisibility map takes a cop (the host's method 0 when it
    /// joins, or the creation cop with the mode): state 0 (module docs). A
    /// cop it already holds keeps its state.
    pub fn list(&mut self, cop: u16) -> Result<(), Refused> {
        if !self.listed.contains_key(&cop) && self.listed.len() >= MAX_COPS {
            return Err(Refused::Bound);
        }
        self.listed.entry(cop).or_insert(Sight::Added);
        Ok(())
    }
    /// The escape state's participants besides the racer (the CopMap), for
    /// the frames that follow.
    pub fn set_chasing(&mut self, chasing: &BTreeSet<u16>) {
        self.chasing = chasing.iter().copied().take(MAX_COPS).collect();
    }
    /// The target-spot geometry for the clock steps that follow (module
    /// docs): the racer's speed in m/s and each cop's 3D distance from the
    /// racer in metres. The caller gives it before each frame.
    pub fn set_geometry(&mut self, racer_speed: f32, distances: BTreeMap<u16, f32>) {
        self.racer_speed = if racer_speed.is_finite() {
            racer_speed.max(0.0)
        } else {
            0.0
        };
        self.distances = distances;
        self.posed = true;
    }
    /// The cops whose up axis points below `cosf(160 degrees)` in this
    /// frame (the crash detector's test, module docs).
    pub fn set_upside_down(&mut self, cops: BTreeSet<u16>) {
        self.upside_down = Some(cops);
    }
    /// The racer's distance to the nearest deployed Static, SuperStatic or
    /// Staggered roadblock (0x14474b800; `None` for none).
    pub fn set_roadblock_distance(&mut self, distance: Option<f32>) {
        self.roadblock = distance.filter(|d| d.is_finite());
    }

    /// The spot distances of the racer's speed (0x14466d0d2-0x14466d174).
    fn spot_distances(&self) -> (f32, f32, f32, f32) {
        let s = self.timings.target_spot;
        // INFERRED: the racer's engine runs (module docs).
        let engine_on = true;
        let v = self.racer_speed;
        let (min_d, max_d) = if v < s.low_speed && !engine_on {
            (s.min_distance_engine_off, s.max_distance_engine_off)
        } else {
            let k = ((v - s.low_speed) / (s.high_speed - s.low_speed)).clamp(0.0, 1.0);
            (
                (1.0 - k) * s.min_distance_at_low_speed + k * s.min_distance_at_high_speed,
                (1.0 - k) * s.max_distance_at_low_speed + k * s.max_distance_at_high_speed,
            )
        };
        let (min_t, max_t) = if engine_on {
            (self.timings.min_spotted_time, self.timings.max_spotted_time)
        } else {
            (s.min_spotted_time_engine_off, s.max_spotted_time_engine_off)
        };
        (min_d, max_d, min_t, max_t)
    }

    /// One spotted-time record (0x14466d530): its new time and whether it
    /// has spotted.
    fn record(time: f32, dt: f32, seen: bool, close: f32, min_t: f32, max_t: f32) -> (f32, bool) {
        let required = min_t * close + (1.0 - close) * max_t;
        let time = if seen { time + dt } else { time - dt }.clamp(0.0, max_t);
        // A ratio that is not a number reads as 0 (0x14466d5dc).
        let ratio = time / required;
        (time, ratio > 0.0 && ratio.min(1.0) >= 1.0)
    }
    /// Closeness `1 - clamp((d - MinD) / (MaxD - MinD), 0, 1)`.
    fn closeness(d: f32, min_d: f32, max_d: f32) -> f32 {
        let f = (d - min_d) / (max_d - min_d);
        let f = if f > 0.0 { f.min(1.0) } else { 0.0 };
        1.0 - f
    }

    /// The cooldown update's records for one frame of `dt` (module docs,
    /// TRACED 0x14466cfa0): whether the pursuit re-spots.
    fn spot(&mut self, dt: f32) -> bool {
        let (min_d, max_d, min_t, max_t) = self.spot_distances();
        // The immediate path: a spotter with a car (0x14466d1d3).
        let immediate = self
            .spotter
            .is_some_and(|s| self.distances.get(&s).is_some_and(|d| d.is_finite()));
        // The roadblock record (0x14466d860): seeing within the radius, at
        // the roadblock's distance.
        let radius = self.timings.lost_sight.visible_radius_to_roadblocks;
        let (seen, close) = match self.roadblock {
            Some(d) => (radius >= d, Self::closeness(d, min_d, max_d)),
            // FLT_MAX: never within the radius, not close.
            None => (false, 0.0),
        };
        let (time, by_roadblock) =
            Self::record(self.roadblock_spotted, dt, seen, close, min_t, max_t);
        self.roadblock_spotted = time;
        let cops: BTreeSet<u16> = self
            .seeing
            .iter()
            .chain(self.spotted.keys())
            .copied()
            .collect();
        let mut due = immediate || by_roadblock;
        for cop in cops {
            let reported = self.seeing.contains(&cop) && !self.crashed(cop);
            // TRACED (lane escape): a cop without a vehicle (`+0x220` null,
            // 0x14466d6d7 -> 0x14466d802) does not see, at closeness 0; once
            // the caller gives the geometry, a cop it gives no distance for
            // has no car. CONSTRUCTED, kept for a caller with no poses at
            // all (`posed` false): the report alone decides, as close.
            let (seen, close) = match self.distances.get(&cop).copied() {
                Some(d) if d.is_finite() => {
                    (reported && d <= max_d, Self::closeness(d, min_d, max_d))
                }
                Some(_) => (false, 0.0),
                None if self.posed => (false, 0.0),
                None => (reported, 1.0),
            };
            let before = self.spotted.get(&cop).copied().unwrap_or(0.0);
            let (time, spotted) = Self::record(before, dt, seen, close, min_t, max_t);
            if time > 0.0 || seen {
                self.spotted.insert(cop, time);
            } else {
                self.spotted.remove(&cop);
            }
            due |= spotted;
        }
        due
    }

    pub(super) fn set_racer_crashed(&mut self, crashed: bool) {
        self.racer_crashed = crashed;
    }

    pub(super) fn set_scene_crashes(&mut self, crashes: &CrashDetector) {
        self.crashes.clone_from(crashes);
        self.upside_down = None;
    }

    /// Standalone hosts run the same detector on their supplied poses.
    /// The world loop supplies the scene-wide result once per walk.
    fn detect_crashes(&mut self, dt: f32) {
        if let Some(upside_down) = &self.upside_down {
            self.crashes.walk(
                self.distances
                    .keys()
                    .map(|&cop| (cop, upside_down.contains(&cop))),
                dt,
                self.timings.lost_sight.crash_detect_time,
            );
        }
    }

    pub(crate) fn escape_holds(&self) -> EscapeHolds {
        let l = self.timings.lost_sight;
        // 4. A near chasing cop (`dl`) while a cop sees or none reported
        //    (`r15b`).
        // TRACED (lane escape, proposal `pursuit-lost-sight-cops-without-a-car`):
        // the nearest-cop lambda 0x14465dae0 skips a participant whose
        // vehicle (`+0x220`) is null (0x14465db4f..0x14465db6f), so once
        // the caller gives the geometry a chasing cop it gives no distance
        // for (no car) is never the near cop. Before, CONSTRUCTED: it
        // counted as near; that is kept only for a caller with no poses at
        // all (`posed` false).
        let threshold = l.cooldown_dist_threshold;
        let near = self.chasing.iter().filter(|c| !self.crashed(**c)).any(|c| {
            match self.distances.get(c) {
                Some(&d) => threshold * threshold > d * d,
                None => !self.posed,
            }
        });
        let reported = self.listed.values().any(|s| *s != Sight::Added);
        let visible = self.seeing.iter().any(|c| !self.crashed(*c));
        EscapeHolds {
            initial_delay: self.allowed > 0.0,
            roadblock: self
                .roadblock
                .is_some_and(|d| l.cooldown_visible_radius_to_roadblocks >= d),
            spotter: self.spotter.is_some_and(|s| !self.crashed(s)),
            close_pursuer: near && (!reported || visible),
        }
    }

    pub(crate) fn spotter(&self) -> Option<u16> {
        self.spotter
    }

    /// The server deleted `participant`'s object (proposal
    /// `pursuit-spotter-whose-participant-is-gone`, PUR-ESC-023). TRACED:
    /// method 4 (0x144634140) keeps the spotter in `+0x1c8` as a weak
    /// token, which the escape update reads through 0x14462d6f0 as null
    /// once the participant object is gone, so step 3 no longer holds; the
    /// client sends no null for it (0x1442707c0). A participant that lives
    /// on without its car is not this: it stays named until the client's
    /// method 4 clears it. Whether the spotter was cleared.
    pub(crate) fn participant_deleted(&mut self, participant: u16) -> bool {
        let named = self.spotter == Some(participant);
        if named {
            self.spotter = None;
        }
        named
    }

    pub(crate) fn cop_distance(&self, cop: u16) -> Option<f32> {
        self.distances.get(&cop).copied()
    }

    /// The escape update for one frame of `dt` (0x14466c3e0).
    fn escape(&mut self, dt: f32) {
        let holds = self.escape_holds();
        if holds.initial_delay {
            self.allowed -= dt;
        }
        self.hidden = if holds.any() {
            self.timings.time_hidden_until_cooldown
        } else {
            let left = self.hidden - dt;
            if left > 0.0 { left } else { 0.0 }
        };
    }

    /// Follow a change into or out of cooldown, whoever decided it: the
    /// spotted times restart (INFERRED, module docs).
    fn sync(&mut self) {
        let cooling = self.pursuit.state() == State::Cooldown;
        if cooling != self.cooling {
            self.cooling = cooling;
            self.spotted.clear();
            self.roadblock_spotted = 0.0;
        }
    }

    /// Run the clock: the machine's timed outputs, then, once per frame
    /// (a time past the last frame), the crash detector, the escape update
    /// and its cooldown, and the cooldown update and its re-spot.
    pub fn advance(&mut self, now: f64) -> Result<Vec<Output>, Refused> {
        let mut next = self.clone();
        let out = next.advance_now(now)?;
        *self = next;
        Ok(out)
    }
    fn advance_now(&mut self, now: f64) -> Result<Vec<Output>, Refused> {
        let mut out = self.pursuit.advance(now)?;
        self.sync();
        let previous = self.frame_clock.unwrap_or(self.pursuit.created());
        if now <= previous {
            return Ok(out);
        }
        let dt = (now - previous) as f32;
        self.host_frame(now, dt, &mut out, &mut super::standalone_mode_fine)?;
        Ok(out)
    }

    /// One host update walk at `at` (police-r15): the machine's clock to
    /// `at`, then the frame with the walk's fixed `dt` of f32(1/30) s
    /// ([`super::tracker::WALK_SECONDS`]). The escape update 0x14466c3e0
    /// takes `dt` from the UpdateInfo the game mode's update 0x14466af70 is
    /// called with (`movss xmm1, [r12]`, 0x14466afdb), as do, in the same
    /// update, `updatePrompt` 0x14466cb40 (0x14466b032, while not active)
    /// and the busting meter 0x14466bb10 (0x14466b148, while active;
    /// [`super::session::Session::tick_walks`]). The cooldown update
    /// 0x14466cfa0 (the re-spot) is not called from 0x14466af70 but from
    /// 0x14466ae20 (0x14466aead). The escape and cooldown constructors
    /// register their updaters in PreSim, side 1, pass 0, priority 200000
    /// (0x14465feaf, 0x14465f889). Their vtables start at 0x1422c81c0 and
    /// 0x1422c75c0. The road query constructor registers in PostSim, pass
    /// 1, priority 1 (0x14469cefa, vtable 0x1422d2bf0). The server calls
    /// PreSim then PostSim with the same delta (0x14391ddb3, 0x14391ddf0),
    /// through slot +0x10 in both passes (0x1437b24ac).
    ///
    /// The fixed-step branch (0x143975545..0x1439755f0) takes the timing
    /// controller's frame duration, normally 1/rate (0x143929bf0), for
    /// each due step. GameTimeSettings defaults to 30 Hz and disables
    /// VariableSimTickTimeEnable (0x145434492, 0x1454344be). A walk at
    /// or before the last frame runs the machine's clock only.
    pub fn walk(&mut self, at: f64) -> Result<Vec<Output>, Refused> {
        self.walk_with_mode_fines(at, &mut super::standalone_mode_fine)
    }

    pub(super) fn walk_with_mode_fines(
        &mut self,
        at: f64,
        mode_fine: &mut super::ModeFine<'_>,
    ) -> Result<Vec<Output>, Refused> {
        let mut next = self.clone();
        let mut out = next.pursuit.advance(at)?;
        next.sync();
        if next.frame_clock.is_none_or(|last| at > last) {
            next.host_frame(at, super::tracker::WALK_SECONDS, &mut out, mode_fine)?;
        }
        *self = next;
        Ok(out)
    }

    /// The machine's clock to `now` with no host frame (the reports'
    /// convention, [`Self::report`]): what the walk-driven caller runs
    /// after the last walk of its tick.
    pub fn clock(&mut self, now: f64) -> Result<Vec<Output>, Refused> {
        let mut next = self.clone();
        let out = next.pursuit.advance(now)?;
        next.sync();
        *self = next;
        Ok(out)
    }

    /// The host frame at `now` of `dt`: the crash detector, the escape
    /// update and its cooldown, and the cooldown update and its re-spot.
    fn host_frame(
        &mut self,
        now: f64,
        dt: f32,
        out: &mut Vec<Output>,
        mode_fine: &mut super::ModeFine<'_>,
    ) -> Result<(), Refused> {
        self.frame_clock = Some(now);
        // HeatEscalation reads the fine tracker's published heat during
        // PreSim and writes BustingEnabled (0x144634519–0x1446345a1).
        // A trigger raised by a PostSim road query waits for this pass.
        if self.pursuit.state() == State::Spotted
            && self.pursuit.heat() > self.pursuit.threshold()
            && self.escalates_from.is_none_or(|from| now >= from)
        {
            out.extend(self.pursuit.activate_now(
                now,
                super::Activation::IgnoredSurrender,
                mode_fine,
            )?);
        }

        self.detect_crashes(dt);
        // The cooldown manager runs before escape in PreSim. Its elapsed
        // time and sight records are eligible only if it owned the racer
        // at the start of this walk (0x14466ae74..0x14466aead).
        // 0x14466ae6f checks IsCrashed (0x1441c86d0) before advancing
        // elapsed time. Only a false-to-true change starts the timer again.
        if self.racer_crashed && !self.racer_crashed_last_walk {
            out.extend(self.pursuit.cooldown_crash(now));
        }
        self.racer_crashed_last_walk = self.racer_crashed;
        let already_cooling = self.cooling;
        if let Some(escaped) = self.pursuit.cooldown_walk(now, dt) {
            out.push(escaped);
            self.sync();
        }
        self.escape(dt);
        if self.hidden <= 0.0 && matches!(self.pursuit.state(), State::Spotted | State::Active) {
            out.extend(
                self.pursuit
                    .lost_sight_now(now, super::CooldownClock::Elapsed(0.0))?,
            );
            self.sync();
        }
        if already_cooling && self.cooling && self.spot(dt) {
            out.extend(self.pursuit.respotted_now(now, mode_fine)?);
            self.sync();
        }
        Ok(())
    }

    /// Apply one report at its arrival time `now` (the machine's clock runs
    /// first; the escape and cooldown updates wait for the frame). Apply
    /// every report that arrived before a frame ahead of `advance(frame)`,
    /// or use [`Self::frame`] (module docs).
    pub fn report(&mut self, now: f64, report: Report) -> Result<(Vec<Output>, Effect), Refused> {
        let mut next = self.clone();
        let result = next.report_now(now, report, &mut super::standalone_mode_fine)?;
        *self = next;
        Ok(result)
    }
    pub(super) fn report_now(
        &mut self,
        now: f64,
        report: Report,
        mode_fine: &mut super::ModeFine<'_>,
    ) -> Result<(Vec<Output>, Effect), Refused> {
        let mut out = self.pursuit.advance(now)?;
        self.sync();
        let effect = match report {
            Report::CopSees(cop) => self.set_sight(cop, Sight::Sees),
            Report::CopLost(cop) => self.set_sight(cop, Sight::Lost),
            Report::CopRemoved(cop) => {
                self.listed.remove(&cop);
                self.seeing.remove(&cop);
                Effect::Applied
            }
            Report::Spotter(spotter) => {
                self.spotter = spotter.filter(|&p| p != 0);
                Effect::Applied
            }
            Report::Offence(offence) => {
                if self.cooling || self.pursuit.state() == State::Ended {
                    return Ok((out, Effect::Inactive));
                }
                let action = offence.action();
                let amount = self.pursuit.rules.fine(action).amount;
                out.extend(self.pursuit.fine_now(now, action, amount, mode_fine)?);
                Effect::Applied
            }
            Report::SurrenderRequest => {
                out.extend(self.pursuit.surrender(now)?);
                Effect::Applied
            }
        };
        self.sync();
        Ok((out, effect))
    }

    /// A method 2 or 3 handler: only a listed cop's state changes.
    fn set_sight(&mut self, cop: u16, sight: Sight) -> Effect {
        let Some(state) = self.listed.get_mut(&cop) else {
            return Effect::NotListed;
        };
        *state = sight;
        if sight == Sight::Sees {
            self.seeing.insert(cop);
        } else {
            self.seeing.remove(&cop);
        }
        Effect::Applied
    }

    /// One host frame: every report received since the last frame at its
    /// arrival time, in order, then the clock to `now`. Each report is
    /// applied on its own and all-or-nothing ([`Self::report`]): a refused
    /// one (out of order, after `now`, a surrender once active) changes
    /// nothing and the rest still apply. The result has every output with
    /// the time it was decided and, per report in input order, its
    /// [`Effect`] or why it was refused. Only a frame time before the
    /// host's clock refuses the whole frame (nothing applied).
    pub fn frame(&mut self, now: f64, reports: &[(f64, Report)]) -> Result<Frame, Refused> {
        if !now.is_finite() || now < self.pursuit.now {
            return Err(Refused::Time);
        }
        let mut frame = Frame::default();
        for &(at, report) in reports {
            let result = if at > now {
                Err(Refused::Time)
            } else {
                self.report(at, report)
            };
            frame.reports.push(result.map(|(produced, effect)| {
                frame.outputs.extend(produced.into_iter().map(|o| (at, o)));
                effect
            }));
        }
        let produced = self.advance(now)?;
        frame.outputs.extend(produced.into_iter().map(|o| (now, o)));
        Ok(frame)
    }
}

/// What one [`Host::frame`] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// Every output with the time it was decided, in order.
    pub outputs: Vec<(f64, Output)>,
    /// Per report, in input order: its effect, or why it was refused.
    pub reports: Vec<Result<Effect, Refused>>,
}
impl Frame {
    /// The input indexes of the refused reports.
    pub fn refused(&self) -> impl Iterator<Item = (usize, Refused)> + '_ {
        self.reports
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.err().map(|e| (i, e)))
    }
}

#[cfg(test)]
mod tests;
