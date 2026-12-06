// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The host's illegal-activity tracker for one racer (#409, police-r7),
//! sans-IO: the two-stage trigger that comes before a [`super::Pursuit`].
//! TRACED in the client executable's host code (police-r5 trigger trace,
//! research note "Pursuit specification - 2026-12-03" §11.12):
//!
//! - Sighting callback 0x14462c2e0 `(cop, racer)`: while the racer is in a
//!   pursuit (PursuitManager isInPursuit 0x14462f580) the report goes to the
//!   join path 0x144636a80 and never touches the seen list ([`Event::Join`]);
//!   otherwise a known cop's time is refreshed and a new cop is appended to
//!   the seen list (16-byte `{cop, time}` entries at `rec+0x08`), and the
//!   first entry of an empty list creates the racer's illegalactivityplb
//!   (0x144055cf0 with `r8b = 1`, [`Event::PlbCreated`]).
//! - Update 0x144636fa0: entries whose cop handle is null (a deleted cop,
//!   0x144637022-0x14463702b) or older than `ServerVisDecayTime` (1.0 s,
//!   strict `>`, 0x14463703e) are dropped by swap-with-last in one pass
//!   (0x14463701f-0x14463709e), which reorders the list (E1026 ep3 names
//!   cop 1115 because 1214 decayed and was re-appended behind it). A
//!   deleted cop's entry stays in the list with its null handle until that
//!   pass ([`Tracker::forget`] nulls it, [`Tracker::update`] removes it); an empty list with no pursuit deletes the plb
//!   (0x1446370a4-0x1446370dc, [`Event::PlbDeleted`]) and keeps the
//!   remembered fines; those leave only by `FineRememberTime` (3.0 s, strict
//!   `>`, swap-with-last too: the loop from 0x144637175).
//! - onActionDetected 0x144630170 `(racer, other, action, value)`: the
//!   limiter 0x14462ca20 (one per racer and action: a float slot at
//!   `rec+0x70+4*action`) runs on both paths, so one limiter state spans
//!   the plb stage, the pursuit and after it (in a pursuit
//!   0x14463020c-0x144630216, before it 0x1446302a6-0x1446302b0). In a
//!   pursuit a passed offence goes to the pursuit's fineAdd
//!   ([`Event::Fine`], passed amount 0 except ExcessiveSpeeding). Not in a
//!   pursuit the cop is `seen[0]` (0x14462e020); with the list empty or
//!   `seen[0]`'s handle null (a deleted cop not yet removed by the update,
//!   0x14463027a-0x14463028b), the offence skips the limiter, nothing is
//!   remembered and nothing triggers. Otherwise a passed offence
//!   is remembered as `{action, value, now}` (`rec+0x48`) and tryStart
//!   0x144636b30 starts a pursuit if the action's descriptor is an
//!   IsPursuitTrigger (CopSmash, Speeding, ExcessiveSpeeding, Racing,
//!   Hooning), naming `seen[0]` ([`Event::Start`], method 9's reason = the
//!   trigger action); onPursuitCreated 0x144634d70 replays the list in
//!   list order and clears it.
//! - The plb's offences reach onActionDetected as its
//!   IllegalActivityInterface's events: the illegalactivityplb blueprint
//!   connects its queries' output events to the interface's input events
//!   (EBX), and the server entity with vtable 0x1422be590 maps an event id
//!   to an action (`this+0x40`, built at 0x1446313e0: 1200299389 CopSmash,
//!   1223397999 CopGrind, 1712874787 VehicleCollision, 328387521
//!   VehicleNearMiss, -489209502 Speeding, -155080573 ExcessiveSpeeding,
//!   217938054 ObeyingSpeedLimit, -848996320 WrongWayDriving, 1119205172
//!   ObjectSmash, 1932898115 Hooning, -996389099 Racing) and calls
//!   onActionDetected from its event handler 0x14462d090 (at 0x14462d1d6,
//!   value from an IntParameterEvent, the other entity from an
//!   EntityParameterEvent). TRACED from the event on; the client call that
//!   fires each event is NOT TRACED (fixture correlation).
//! - The plb's road query (`RaceVehicleRoadDrivingQuery` #34, host update
//!   0x1446a0b10, with Float #20 = 70 mph as its speed-limit override)
//!   raises Speeding, ExcessiveSpeeding (`k = trunc((mph - (limit + 30)) *
//!   0.1)`) and ObeyingSpeedLimit from the racer's velocity, and
//!   WrongWayDriving from the road network's direction ([`Tracker::drive`]
//!   on a [`World`] sample); the query lives with the plb. The override is
//!   authored (Float #20 = 70 mph into SPEED_LIMIT_OVERRIDE 0x6fb04a23), so
//!   the segment's own limit never sets the threshold; the on-road test
//!   (`|distance_to_segment| < MaxDistToSegment` 10 m) and the wrong
//!   direction come from the segment (police-r8 trace). WRONG_WAY_BEGIN
//!   fires WrongWayDriving and starts StopWatch #35 (TriggerOnTime 2.0,
//!   PreSim), whose trigger fires it again and resets the watch until
//!   WRONG_WAY_END stops it (EBX, `illegalactivityplb`); the descriptor's
//!   FL_Timer 3 s then passes every other tick (4 s cadence, INFERRED fit:
//!   E1026 ep3 458.694, 462.092, 466.094).
//! - Racing (EBX, police-r8 trace): Or #23 over ParticipantContextReporters
//!   #25 (`authoredevent`) and #24 (`spontaneousevent`) drives CompareBool
//!   #6 (AlwaysSend), whose In is the plb's OnEnabled and Delay #11 (0.5 s,
//!   World time, its Out re-arming it on either result): Racing on every
//!   0.5 s poll from the plb's enable while the racer counts as racing
//!   ([`World::racing`]). INFERRED from two fits: the enable's own
//!   evaluation does not fire, the first Racing comes on the first re-poll.
//!   Fit 1: 6 of 6 plb-to-first-Racing gaps at +0.5 s, none at +0. Fit 2
//!   (police-r11 fix0): E1026 ep3's creation at 447.294 is the tenth poll of
//!   plb 2352 (row 442.294), where plb 2314's refused first-re-poll Racing
//!   (436.693 + 0.5, cop 1115 in a soft chase facing away) holds the 10 s
//!   limiter; with a Racing at the enable the creation would come at the
//!   ninth poll, 0.5 s early (test
//!   `e1026_ep3_starts_on_racing_once_the_refused_first_plbs_limiter_slot_runs_out`).
//!   The rule still contradicts the plain reading of the graph (OnEnabled
//!   drives CompareBool #6's In directly, so the enable's evaluation would
//!   fire); why the client's graph does not fire there is not traced. The
//!   limiter's tie at exactly 10.000 s is decided by the f32 rounding of
//!   the tracker clock, whose official origin and frame times are not
//!   reproduced ([`Tracker::offence`]'s limiter; 10.0 and 10.5 s top-ups
//!   both occur officially).
//! - Hooning (EBX): the donut query's TimeInDonut over CompareFloat #7
//!   (6.0) and the burnout query's time over #8 (2.5) fire Hooning on the
//!   crossing and every 2 s while above (Delays #9 and #10, self
//!   re-arming, reset by the LESS_EQUAL side). INFERRED, not shown by the
//!   EBX: #7 and #8 have `TriggerOnPropertyChange: true`, so they evaluate
//!   on every change of TimeInDonut or the burnout time, not only on the
//!   crossing; whether their OnGreater fires Hooning on each such change is
//!   not traced (no live effect: the world loop supplies no donut or
//!   burnout values, the #409 refplay's zero controls keep both queries
//!   off). One fine per impulse (INFERRED: the donut's four and the
//!   burnout's two splitter paths never gave duplicate same-time fines in
//!   65 official Hooning fines).
//! - Hooning by drift ([`Tracker::drift_walk`], police-r13 hooning trace
//!   and verifier): the plb's SimpleDriftScoringLogic #2 IsDrifting
//!   (`|v| >= 10 && |atan(lat/|fwd|)| > 0.15`, EBX; the same computation
//!   as the racer's acquisition session, whose instance feeds NosBuildup
//!   #10 DRIFTING) drives CompareBool #5 (edge only, AlwaysSend false):
//!   OnTrue starts Delay #12 (2.0 s, World time), whose Out fires Hooning
//!   and starts Delay #13, whose Out fires Hooning and restarts itself;
//!   OnFalse resets both. The chain runs on the host's 1/30 s update
//!   walks, never on the 50 ms world loop (verifier: a 50 ms chain
//!   reproduces the 49 official drift fines at 14 of 125 alignments). In
//!   one walk the query pass (IsDrifting, CompareBool, Delay In/Reset)
//!   runs before the delay pass (registry order: queries priority 1, the
//!   delay manager priority 11, registry sorted insert 037ab9a0; the
//!   E1285 drift chains reproduce with it, research appendix 41 §3.2), so
//!   a falling edge on the walk a delay would come due resets it first,
//!   and an entry started by the edge is decremented in the edge's own
//!   walk. The delay counts down in f32 (`remaining -= f32(1/30)`, fires
//!   at `<= 0`, `delay.rs`): 2.0 takes 61 decrements, so the first
//!   Hooning comes on the 61st walk of a drift (edge + 2.000 s) and only
//!   when IsDrifting is still true on that walk. TRACED (order and
//!   arithmetic). Delay #13, started from #12's Out inside the delay
//!   pass, is visited in the same walk when an entry follows it in the
//!   realm's list: INFERRED, the racer's own acquisition drift loops
//!   (0.1 s, re-appended every 2 walks while it drifts) are pending then,
//!   so the repeats come every 60 walks (2.000 s).
//!
//! startPursuit's facing check (`dot(racer - cop, cop forward) > 1e-6`
//! for actions other than 4 and 6) runs only for a cop in the
//! CopDispatchManager's NonPursuitParticipants set at `pm+0x318` (link
//! 0x546d019b): the cops in a soft chase ([`super::dispatch`] S2/S3, which
//! the world loop passes as [`Tracker::set_refusing`]). INFERRED, not
//! checked per creation: the six official Speeding creations with the cop
//! behind (manu ep1/3/4/5/8, mro ep1) had cops outside that set.
//!
//! NOT MODELLED (untraced or without inputs): the host-run cop vision that
//! also feeds the sighting callback for cops the client does not drive
//! (E1026 r8760, plb 1686); tryStart's exclusion vector `[this+0x1c8]`
//! (member hash 0x9e1c6488, a ParticipantSet published on
//! escapegamemodechannel: who adds to it is not traced); the join path's effect
//! (CopJoin); the siren blip after a refused trigger. INFERRED: the once-per-chase
//! slots reset when a pursuit ends (the reset is not traced; the slot
//! passes while it is `<= 0`, 0x14462ca87); the handle turns null when the
//! host's traffic retires the cop, which the world loop applies at the
//! start of its tick, before the client's reports of that tick (the
//! client's own frame order between a cop's deletion and the reports is
//! not traced).
use super::{Action, Limit, Rules, excessive_speeding_amount};
use nfs_world::scoring::{road, vehicle_query::DriftSample};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Bound on the seen list (the official lists hold a few cops).
pub const MAX_SEEN: usize = 64;
/// Bound on the remembered fines (3 s of offences).
pub const MAX_REMEMBERED: usize = 64;
/// Delay #11: the Racing re-poll (EBX, TimeDeltaType_World).
pub const RACING_POLL: f64 = 0.5;
/// CompareFloat #7's B: TimeInDonut above it is hooning (EBX).
pub const DONUT_TIME: f32 = 6.0;
/// CompareFloat #8's B: burnout time above it is hooning (EBX).
pub const BURNOUT_TIME: f32 = 2.5;
/// Delays #9, #10, #12 and #13 (EBX, 2.0 s each).
pub const HOONING_REPEAT: f64 = 2.0;
/// The host's update walk: one query pass and one delay pass every 1/30 s
/// (f32, as the delay manager subtracts it; `net::players::scoring`).
pub const WALK_SECONDS: f32 = 1.0 / 30.0;
/// StopWatch #35's TriggerOnTime (EBX).
pub const WRONG_WAY_REPEAT: f64 = 2.0;

/// What the plb's queries read from the world in one frame
/// ([`Tracker::drive`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct World {
    /// The racer's speed (m/s), for the road query when there is no road
    /// sample.
    pub speed_mps: f32,
    /// The road network's sample at the racer's car
    /// (`road_network::Network::sample`): lateral distance, the segment's
    /// limit and the wrong direction. None: off the network, the road query
    /// keeps its state and raises nothing.
    pub road: Option<road::Sample>,
    /// The racer counts as racing for the plb's Or #23: held by a mode
    /// with one of the plb's context-reporter categories (the world loop's
    /// choice of phase is documented there).
    pub racing: bool,
    pub hooning: Hooning,
}
impl World {
    /// A racer on a road segment going its way at `speed_mps` (for tests
    /// and callers without a network).
    pub fn on_road(speed_mps: f32) -> Self {
        Self {
            speed_mps,
            road: Some(road::Sample {
                speed_limit: 0.0,
                speed_limit_override: None,
                distance_to_segment: 0.0,
                speed_metres_per_second: speed_mps.abs(),
                wrong_direction: false,
            }),
            ..Self::default()
        }
    }
}

/// SimpleDriftScoringLogic's IsDrifting in closed form (police-r13 hooning
/// trace, EBX `simpledriftscoringlogic`): And #26 of Bool #28 (CompareFloat
/// #34: `|LinearVelocity| >= 10`) and Bool #29 (CompareFloat #35: `Curve
/// #9(|v|) * Curve #6(DriftAngle) * |v| / 20 > 0`); both curves are Linear
/// (row0.z above 0x3a83126f, NATIVE-SCORING.md) and zero exactly for
/// `|angle| <= 0.15` rad and `|v| <= 2` m/s, so IsDrifting is `|v| >= 10
/// && |angle| > 0.15` (f32 rounding at the 0.15 knot aside). The angle is
/// the drift query's ([`DriftSample::angle`], native 04735e30) on the
/// transform and velocity the caller reads for the walk. None: a
/// non-finite measurement (the query keeps its value).
pub fn is_drifting(transform: [[f32; 3]; 4], velocity: [f32; 3]) -> Option<bool> {
    let [x, y, z] = velocity;
    let speed = (x * x + y * y + z * z).sqrt();
    let angle = DriftSample {
        transform,
        velocity,
    }
    .angle()
    .ok()?;
    Some(speed >= 10.0 && angle.abs() > 0.15)
}

/// The plb's donut and burnout query outputs (None: not supplied, nothing
/// fires). The drift path runs on the update walks
/// ([`Tracker::drift_walk`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hooning {
    /// RaceVehicleDonutQuery #30 TimeInDonut (s).
    pub time_in_donut: Option<f32>,
    /// RaceVehicleBurnoutQuery #29 TIME (s).
    pub burnout_time: Option<f32>,
}

/// The plb's own timers (they live and die with the plb).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Timers {
    /// The plb's OnEnabled and the Racing polls done since.
    enabled: f64,
    polls: u64,
    /// When each hooning repeat falls due (None: its condition is off).
    donut: Option<f64>,
    burnout: Option<f64>,
    /// CompareBool #5's last IsDrifting (false at the plb's creation).
    drifting: bool,
    /// The pending drift delay's remaining time (#12, then #13; None:
    /// idle).
    drift: Option<f32>,
    /// StopWatch #35's next trigger (None: stopped).
    wrong_way: Option<f64>,
}
impl Timers {
    fn new(enabled: f64) -> Self {
        Self {
            enabled,
            polls: 0,
            donut: None,
            burnout: None,
            drifting: false,
            drift: None,
            wrong_way: None,
        }
    }
}

/// What the tracker asks the host to do, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Create the racer's illegalactivityplb (the seen list became
    /// non-empty while no pursuit lives).
    PlbCreated,
    /// Delete it (the seen list emptied while no pursuit lives).
    PlbDeleted,
    /// tryStart succeeded: create the escape game mode naming `cop`, with
    /// the remembered fines (passed amounts, report order) for its snapshot
    /// and `reason` for method 9.
    Start {
        cop: u16,
        reason: Action,
        remembered: Vec<(Action, i32)>,
    },
    /// An offence during the pursuit, for its fine tracker (passed amount).
    Fine { action: Action, passed: i32 },
    /// A cop seen during the pursuit (the join path; its effect untraced).
    Join(u16),
}

/// The plb's road query: its installed thresholds and override.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Road {
    pub configuration: road::Configuration,
    pub speed_limit_override: f32,
}

/// The illegal-activity record of one racer.
#[derive(Clone, Debug)]
pub struct Tracker {
    rules: Arc<Rules>,
    road: Road,
    query: Option<road::Node>,
    /// The plb's Racing poll, hooning delays and wrong-way stopwatch.
    timers: Option<Timers>,
    /// `{cop, time}`; `None` is a null handle (a deleted cop, removed at
    /// the next update).
    seen: Vec<(Option<u16>, f64)>,
    plb: bool,
    pursuit: bool,
    remembered: Vec<(Action, i32, f64)>,
    /// The limiter's slots: the f32 clock of each action's last pass.
    last: BTreeMap<Action, f32>,
    once: BTreeSet<Action>,
    /// The cops whose startPursuit refuses this racer now: the dispatch
    /// manager's soft-chasing cops that do not face it ([`Self::set_refusing`]).
    refusing: BTreeSet<u16>,
    now: f64,
}

impl Tracker {
    pub fn new(rules: Arc<Rules>, road: Road) -> Self {
        Self {
            rules,
            road,
            query: None,
            timers: None,
            seen: Vec::new(),
            plb: false,
            pursuit: false,
            remembered: Vec::new(),
            last: BTreeMap::new(),
            once: BTreeSet::new(),
            refusing: BTreeSet::new(),
            now: f64::NEG_INFINITY,
        }
    }

    /// The seen list in order; a deleted cop's entry is `None` until the
    /// update removes it.
    pub fn seen(&self) -> impl Iterator<Item = Option<u16>> + '_ {
        self.seen.iter().map(|(cop, _)| *cop)
    }
    /// The cops whose startPursuit refuses this racer until the next call:
    /// the dispatch manager's soft-chasing cops that do not face it
    /// ([`super::dispatch`] S3).
    pub fn set_refusing(&mut self, cops: BTreeSet<u16>) {
        self.refusing = cops;
    }
    /// The plb lives (before or during a pursuit).
    pub fn plb(&self) -> bool {
        self.plb
    }
    pub fn in_pursuit(&self) -> bool {
        self.pursuit
    }
    /// The time of the last accepted call (a report stamped earlier is
    /// taken at this time by the caller).
    pub fn now(&self) -> f64 {
        self.now
    }

    /// The cops the host no longer has: their seen entries keep their
    /// place with a null handle (the entry holds a weak handle to the cop),
    /// and the next [`Self::update`] removes them in its one swap-with-last
    /// pass with the decayed ones (TRACED 0x144637022-0x14463702b).
    pub fn forget(&mut self, present: &[u16]) {
        for (cop, _) in &mut self.seen {
            if cop.is_some_and(|c| !present.contains(&c)) {
                *cop = None;
            }
        }
    }

    fn clock(&mut self, now: f64) -> bool {
        if !now.is_finite() || now < self.now {
            return false;
        }
        self.now = now;
        true
    }

    fn create_plb(&mut self, out: &mut Vec<Event>) {
        if !self.plb {
            self.plb = true;
            // The query is part of the plb: a fresh one per plb, its last
            // speeding times zeroed by the constructor (traced).
            self.query = road::Node::from_state(
                self.road.configuration,
                road::Snapshot {
                    last_speeding_time: 0.0,
                    last_not_speeding_time: 0.0,
                    speeding_duration: 0.0,
                    excessive_duration: 0.0,
                    not_speeding_duration: 0.0,
                    wrong_way_distance: 0.0,
                    speed_limit: 0.0,
                    wrong_way: false,
                    immediate_speeding_check: false,
                },
                false,
            )
            .ok();
            // Its OnEnabled anchors the Racing poll (Delay #11).
            self.timers = Some(Timers::new(self.now));
            out.push(Event::PlbCreated);
        }
    }
    fn delete_plb(&mut self) {
        self.plb = false;
        self.query = None;
        self.timers = None;
    }

    /// A client sighting report (Cops sub-level selector 4 method 0 `[cop,
    /// racer]`) received at `now`.
    pub fn sighting(&mut self, now: f64, cop: u16) -> Vec<Event> {
        if !self.clock(now) {
            return Vec::new();
        }
        if self.pursuit {
            return vec![Event::Join(cop)];
        }
        let mut out = Vec::new();
        if let Some(entry) = self.seen.iter_mut().find(|(c, _)| *c == Some(cop)) {
            entry.1 = now;
        } else if self.seen.len() < MAX_SEEN {
            let first = self.seen.is_empty();
            self.seen.push((Some(cop), now));
            if first {
                self.create_plb(&mut out);
            }
        }
        out
    }

    /// The tracker's update at `now`: one removal pass over the seen list
    /// (null handles and decayed entries, swap-with-last,
    /// 0x14463701f-0x14463709e), plb deletion, remembered fines.
    pub fn update(&mut self, now: f64) -> Vec<Event> {
        if !self.clock(now) {
            return Vec::new();
        }
        let decay = f64::from(self.rules.tracker.server_vis_decay_time);
        swap_remove_where(&mut self.seen, |(cop, t)| cop.is_none() || now - t > decay);
        let mut out = Vec::new();
        // The plb's deletion keeps the remembered fines (TRACED: the
        // deletion at 0x1446370dc touches only the plb).
        if self.seen.is_empty() && !self.pursuit && self.plb {
            self.delete_plb();
            out.push(Event::PlbDeleted);
        }
        let remember = f64::from(self.rules.tracker.fine_remember_time);
        swap_remove_where(&mut self.remembered, |(_, _, t)| now - t > remember);
        out
    }

    /// The limiter 0x14462ca20, per racer and action and shared by the plb
    /// stage and the pursuit (TRACED): a Timer action passes `LimitTime`
    /// after its last pass, a once-per-chase action once; a refused offence
    /// does not move the slot. The arithmetic is the client's float32 one:
    /// the elapsed time is the f32 difference of the clock and the slot
    /// (`movss xmm1,[rsi+0x1e8]` 0x14462caa8, `subss` 0x14462cab3), it
    /// passes at `>= LimitTime` (`comiss` 0x14462cab9, `jae`) and a pass
    /// stores the f32 clock in the slot (`movss [rdx+rbp*4+0x70],xmm1`,
    /// 0x14462cac5). A once-per-chase action (limit type 2) passes while
    /// its slot is at or below 0 (`comiss 0,[slot]; jae` 0x14462ca8a/
    /// 0x14462ca8f) and stores the clock the same way (`mov eax,[rsi+0x1e8];
    /// mov [rdx+rbp*4+0x70],eax`, 0x14462ca99). Our clock is the world clock
    /// in seconds converted to f32 at each call; the client's `[rsi+0x1e8]`
    /// is an f32 sum of frame times from the tracker manager's construction
    /// (zeroed at 0x144627da8, `addss` in the update 0x144636fc7). That
    /// origin and the official frame times are NOT MODELLED, so a tie at
    /// exactly `LimitTime` (the Racing poll's 10.000 s) is decided by our
    /// clock's f32 rounding, not the client's (officially both outcomes
    /// occur, module docs).
    ///
    /// Also NOT MODELLED, with the clock origin: the client zeroes a
    /// racer's slots when it creates the racer's entry (0x14462df70 ->
    /// 0x144634bc0 -> 0x144636030 writes 0 to `+0x68..+0xbf`), so a Timer
    /// action's first offence passes only once the clock reaches
    /// `LimitTime`, and a once-per-chase one passes while the slot is still
    /// 0 (its first pass stores the clock, which is positive unless the
    /// pass comes at clock 0). Here a missing slot always passes
    /// (`is_some_and` on `None`, `once` empty). A zero slot against our world clock would refuse a first
    /// offence in our clock's first `LimitTime` seconds, a reason the
    /// client's clock (counting from the manager's construction) almost
    /// never has.
    fn limited(&mut self, now: f64, action: Action) -> bool {
        let fine = *self.rules.fine(action);
        let clock = now as f32;
        let refused = match fine.limit {
            Limit::None => false,
            Limit::OncePerChase => self.once.contains(&action),
            Limit::Timer => self
                .last
                .get(&action)
                .is_some_and(|&slot| clock - slot < fine.limit_time),
        };
        if !refused {
            self.last.insert(action, clock);
            if fine.limit == Limit::OncePerChase {
                self.once.insert(action);
            }
        }
        refused
    }

    /// An offence detected at `now` with its passed amount (0: the
    /// descriptor's).
    pub fn offence(&mut self, now: f64, action: Action, passed: i32) -> Vec<Event> {
        if !self.clock(now) {
            return Vec::new();
        }
        if self.pursuit {
            if self.limited(now, action) {
                return Vec::new();
            }
            return vec![Event::Fine { action, passed }];
        }
        // seen[0] (0x14462e020): an empty list or a null handle skips the
        // limiter and the rest (0x14463027a-0x14463028b).
        let Some(&(Some(cop), _)) = self.seen.first() else {
            return Vec::new();
        };
        if self.limited(now, action) || self.remembered.len() >= MAX_REMEMBERED {
            return Vec::new();
        }
        self.remembered.push((action, passed, now));
        if !self.rules.fine(action).pursuit_trigger {
            return Vec::new();
        }
        // startPursuit's facing check (TRACED, police-r7 dispatch): a
        // soft-chasing cop that does not face the racer refuses every
        // trigger but CopSmash and CopTakedown; the limiter slot stays set,
        // the remembered fines stay, and nothing starts (E1026 cop 1115:
        // refused from 436.579 s until 447.294 s).
        if self.refusing.contains(&cop) && !matches!(action, Action::CopSmash | Action::CopTakedown)
        {
            return Vec::new();
        }
        self.pursuit = true;
        let remembered = std::mem::take(&mut self.remembered)
            .into_iter()
            .map(|(a, p, _)| (a, p))
            .collect();
        vec![Event::Start {
            cop,
            reason: action,
            remembered,
        }]
    }

    /// One frame of the plb's queries at `now` (`elapsed` since the last
    /// call) on the world's `world` sample: the road query (Speeding,
    /// ExcessiveSpeeding, ObeyingSpeedLimit, WrongWayDriving and its
    /// stopwatch), the Racing poll and the hooning delays, each an offence
    /// in that order (module docs). Nothing without a plb.
    pub fn drive(&mut self, now: f64, elapsed: f32, world: &World) -> Vec<Event> {
        if !self.plb
            || !world.speed_mps.is_finite()
            || !elapsed.is_finite()
            || elapsed < 0.0
            || !now.is_finite()
            || now < self.now
        {
            return Vec::new();
        }
        let mut offences: Vec<(Action, i32)> = Vec::new();
        if let Some(query) = self.query.as_mut() {
            // The plb's authored override replaces the segment's limit
            // (road.rs applies any strictly positive override).
            let sample = world.road.map(|s| road::Sample {
                speed_limit_override: Some(self.road.speed_limit_override),
                ..s
            });
            let events = query
                .tick(road::Frame { now, elapsed }, sample)
                .unwrap_or_default();
            for (id, integer) in events {
                match id {
                    road::SPEEDING => offences.push((Action::Speeding, 0)),
                    road::EXCESSIVE_SPEEDING => offences.push((
                        Action::ExcessiveSpeeding,
                        excessive_speeding_amount(&self.rules, integer.unwrap_or(0)),
                    )),
                    road::NOT_SPEEDING => offences.push((Action::ObeyingSpeedLimit, 0)),
                    road::WRONG_WAY_BEGIN => {
                        offences.push((Action::WrongWayDriving, 0));
                        if let Some(t) = self.timers.as_mut() {
                            t.wrong_way = Some(now + WRONG_WAY_REPEAT);
                        }
                    }
                    road::WRONG_WAY_END => {
                        if let Some(t) = self.timers.as_mut() {
                            t.wrong_way = None;
                        }
                    }
                    _ => {}
                }
            }
        }
        if let Some(t) = self.timers.as_mut() {
            // StopWatch #35: its trigger fires and resets it (it keeps
            // running until WRONG_WAY_END).
            if t.wrong_way.is_some_and(|due| now >= due) {
                offences.push((Action::WrongWayDriving, 0));
                t.wrong_way = Some(now + WRONG_WAY_REPEAT);
            }
            // Delay #11: every due poll evaluates CompareBool #6 (the
            // enable's own evaluation does not fire, module docs).
            while t.enabled + RACING_POLL * (t.polls + 1) as f64 <= now + 1e-9 {
                t.polls += 1;
                if world.racing {
                    offences.push((Action::Racing, 0));
                }
            }
            let h = world.hooning;
            // Donut and burnout: the crossing fires, then every 2 s.
            for (above, due) in [
                (
                    h.time_in_donut.is_some_and(|v| v > DONUT_TIME),
                    &mut t.donut,
                ),
                (
                    h.burnout_time.is_some_and(|v| v > BURNOUT_TIME),
                    &mut t.burnout,
                ),
            ] {
                match (above, *due) {
                    (false, _) => *due = None,
                    (true, None) => {
                        offences.push((Action::Hooning, 0));
                        *due = Some(now + HOONING_REPEAT);
                    }
                    (true, Some(at)) if now >= at => {
                        offences.push((Action::Hooning, 0));
                        *due = Some(now + HOONING_REPEAT);
                    }
                    (true, Some(_)) => {}
                }
            }
        }
        let mut out = Vec::new();
        for (action, passed) in offences {
            out.extend(self.offence(now, action, passed));
        }
        out
    }

    /// One host update walk of the plb's drift chain at walk time `at` (s)
    /// with the racer's IsDrifting on that walk (None: no measurement, the
    /// query keeps its value) (module docs): the query
    /// pass first (CompareBool #5's edge starts Delay #12 or resets the
    /// pending delay), then the delay pass (decrement by one walk, fire at
    /// `<= 0`; a fire is a Hooning offence and restarts the delay as #13,
    /// decremented in the same walk). Walks before the plb's creation and
    /// without a plb change nothing; a walk stamped before the last
    /// accepted call is taken at that call's time, like a late report.
    pub fn drift_walk(&mut self, at: f64, drifting: Option<bool>) -> Vec<Event> {
        if !self.plb || !at.is_finite() {
            return Vec::new();
        }
        let Some(t) = self.timers.as_mut() else {
            return Vec::new();
        };
        // The plb's instance starts with IsDrifting false at its creation;
        // a walk before it belongs to no plb.
        if at < t.enabled {
            return Vec::new();
        }
        if let Some(drifting) = drifting.filter(|&d| d != t.drifting) {
            t.drifting = drifting;
            t.drift = drifting.then_some(HOONING_REPEAT as f32);
        }
        let mut fired = false;
        if let Some(remaining) = t.drift.as_mut() {
            *remaining -= WALK_SECONDS;
            if *remaining <= 0.0 {
                fired = true;
                *remaining = HOONING_REPEAT as f32 - WALK_SECONDS;
            }
        }
        if !fired {
            return Vec::new();
        }
        let at = at.max(self.now);
        self.offence(at, Action::Hooning, 0)
    }

    /// The racer's pursuit ended (its end row: the plb is deleted with the
    /// mode's ending, in the frame the pursuit leaves the manager's list).
    /// The Timer slots stay (one limiter per racer); the once-per-chase
    /// slots reset (INFERRED, module docs).
    pub fn pursuit_ended(&mut self, now: f64) {
        self.clock(now);
        self.pursuit = false;
        self.delete_plb();
        self.remembered.clear();
        self.once.clear();
    }
}

/// The client's removal loop (update 0x144636fa0): an entry that goes is
/// replaced by the last one, which is then tested in its place.
fn swap_remove_where<T>(list: &mut Vec<T>, gone: impl Fn(&T) -> bool) {
    let mut i = 0;
    while i < list.len() {
        if gone(&list[i]) {
            list.swap_remove(i);
        } else {
            i += 1;
        }
    }
}

#[cfg(test)]
mod chase_fixtures;
#[cfg(test)]
mod drift_fixtures;
#[cfg(test)]
mod official_fixtures;
#[cfg(test)]
pub(crate) mod tests;
