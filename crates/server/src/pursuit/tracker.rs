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
//!   the watching period and the pursuit (in a pursuit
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
//!   list order and clears it. When tryStart returns false, a warning
//!   looks up the first officer's car's ServerSirenComponent and sets its
//!   one-shot update bit (0x1446303b9–3dc, 0x1447329f0), unless the
//!   descriptor suppresses the warning.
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
//!   the scene's [`FineClock`]. The recordings do not establish its age
//!   when capture began; both 10.0 and 10.5 s top-ups occur officially.
//! - Hooning by donut and burnout ([`Tracker::hooning_walk`], lane-tt020,
//!   research note "Pursuit specification" §11.44): the plb's own donut
//!   query #30 and burnout query #29 (fresh with the plb, the authored
//!   thresholds of `nfs_content::pursuit::PlbHooning`) step once per host
//!   update walk (the query manager's interval-one update, `walk / 30` s,
//!   `nfs_world::scoring::donut`) on the racer's walk measurement. Their
//!   TimeInDonut and burnout time are CompareFloat #7 (B 6.0) and #8 (B
//!   2.5) A, `TriggerOnPropertyChange`; an equal write is no change
//!   (the query publishes only a changed value). TRACED 0x1437a74e0, the
//!   compare's property-change handler: it computes the relation (1 A > B,
//!   2 equal, 3 A < B) against the stored one at `+0x50`, stores it, and
//!   fires only the predicates newly true (`A>B` when the old one was not
//!   1, `A>=B` when not 1 or 2, `A<=B` when not 2 or 3, `A<B` when not 3),
//!   so `A>B` fires once at the crossing, not on every change above B. Its
//!   `A>B` starts Delay #9 / #10 (2.0 s) and impulses the chain's
//!   EventSplitters (four for the donut, two for the burnout, EBX); the
//!   Delay's Out restarts it and impulses the same splitters; `A<=B`
//!   resets it. TRACED 0x143962090, the splitter's impulse handler (vtable
//!   slot 0x142028dc0): one OnImpulse (0xf7ce107f) per Impulse unless
//!   RunOnce and already fired (`+0x30`), and every splitter here has
//!   RunOnce false; each OnImpulse is one Hooning event, a separate
//!   onActionDetected (spec §11.17) through the limiter, which FL_None
//!   never refuses. So one crossing or Delay Out is four Hooning fines for
//!   the donut and two for the burnout. The Delay runs in the walk's delay
//!   pass after the query pass, as the drift chain's (the same registry
//!   order and the same INFERRED same-walk restart). No official capture
//!   shows a donut or burnout fine; the #409 refplay's zero controls keep
//!   both queries off.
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
//! TRACED: the check stands before the function's creation branch
//! (0x144635c5d) and its join branch (0x144635dcd) alike, and a sighting
//! enters with action 20 (0x14463576d-0x144635787), so a refusing cop's
//! sighting joins no pursuit either ([`Tracker::sighting`]). OBSERVED,
//! drag ep4: cop 5147, after its soft-chase requests for roaming rival car
//! 6799 at +1291.534 and +1296.711, reports racer 401 eleven times from
//! +1298.002 to +1306.006 with the racer behind it (dot -2.19 to -57.81)
//! and never joins; cops 1947 (+678.640, dot +53.08) and 2859 (+1241.507,
//! dot +11.53), after theirs for rival cars 2825 and 6343, face the racer
//! and join 0.10-0.16 s later. INFERRED: the official host granted those
//! three requests (S2); its goal rows for 5147 are not in the decode.
//!
//! NOT MODELLED (untraced or without inputs): the host-run cop vision that
//! also feeds the sighting callback for cops the client does not drive
//! (E1026 r8760, plb 1686); tryStart's exclusion vector `[this+0x1c8]`
//! (member hash 0x9e1c6488, a ParticipantSet published on
//! escapegamemodechannel: who adds to it is not traced); the join path's effect
//! (CopJoin). INFERRED: the handle turns null when the
//! host's traffic retires the cop, which the world loop applies at the
//! start of its tick, before the client's reports of that tick (the
//! client's own frame order between a cop's deletion and the reports is
//! not traced).
use super::{Action, Limit, Rules, UpdatePass, excessive_speeding_amount};
use nfs_content::pursuit::{HoonChain, PlbHooning};
use nfs_world::scoring::{burnout, donut, road, vehicle_query::DriftSample};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Bound on the seen list (the official lists hold a few cops).
pub const MAX_SEEN: usize = 64;
/// Bound on the remembered fines (3 s of offences).
pub const MAX_REMEMBERED: usize = 64;
/// Delay #11: the Racing re-poll (EBX, TimeDeltaType_World).
pub const RACING_POLL: f64 = 0.5;
/// Delays #12 and #13 (EBX, 2.0 s each; #9 and #10 come with
/// [`PlbHooning`]).
pub const HOONING_REPEAT: f64 = 2.0;
/// The host's update walk: one query pass and one delay pass every 1/30 s
/// (f32, as the delay manager subtracts it; `net::players::scoring`).
pub const WALK_SECONDS: f32 = 1.0 / 30.0;
/// StopWatch #35's TriggerOnTime (EBX).
pub const WRONG_WAY_REPEAT: f64 = 2.0;

/// The illegal-activity scene's timer, shared by every racer's fine slots.
#[derive(Clone, Copy, Debug, Default)]
pub struct FineClock(f32);
impl FineClock {
    /// The updater accumulates the delivered f32 delta once (0x144636fc3–fcf).
    pub fn advance(&mut self, dt: f32) {
        self.0 += dt;
    }
    pub fn reading(self) -> f32 {
        self.0
    }
}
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
}
impl World {
    /// A supplied, aligned road segment for a racer travelling at `speed_mps`.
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

/// The racer's measurement on one update walk for the plb's donut and
/// burnout queries ([`Tracker::hooning_walk`]); a query without one keeps
/// its state and publishes nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HoonSample {
    pub donut: Option<donut::Sample>,
    pub burnout: Option<BurnoutSample>,
}
/// What the burnout query reads (native 04736170): the linear and angular
/// velocity, the throttle and the four tire slips.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BurnoutSample {
    pub velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
    pub controls: burnout::Controls,
}

/// CompareFloat's stored relation of A to B (`+0x50`: 1, 2, 3; TRACED
/// 0x1437a74e0).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Relation {
    Greater,
    Equal,
    Less,
}

/// One query's compare and delay (module docs; [`PlbHooning`]).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Chain {
    /// The query output as last written (the constructor's zero).
    value: f32,
    /// The compare's stored relation (none before its first change).
    relation: Option<Relation>,
    /// The delay's remaining time (None: idle).
    delay: Option<f32>,
}
impl Chain {
    fn new() -> Self {
        Self {
            value: 0.0,
            relation: None,
            delay: None,
        }
    }
    /// The query pass: a changed output is the compare's property change;
    /// a newly true `A>B` starts the delay and impulses the splitters, a
    /// newly true `A<=B` resets the delay. The impulses fired.
    fn publish<C>(&mut self, value: f32, chain: &HoonChain<C>) -> u32 {
        if !value.is_finite() || value == self.value {
            return 0;
        }
        self.value = value;
        let relation = if value > chain.threshold {
            Relation::Greater
        } else if value == chain.threshold {
            Relation::Equal
        } else {
            Relation::Less
        };
        let old = self.relation.replace(relation);
        let mut impulses = 0;
        if relation == Relation::Greater && old != Some(Relation::Greater) {
            self.delay = Some(chain.delay);
            impulses = chain.impulses;
        }
        if relation != Relation::Greater && !matches!(old, Some(Relation::Equal | Relation::Less)) {
            self.delay = None;
        }
        impulses
    }
    /// The delay pass: one walk off the delay; its Out restarts it (visited
    /// again in this walk, as the drift chain's) and impulses the
    /// splitters. The impulses fired.
    fn walk<C>(&mut self, chain: &HoonChain<C>) -> u32 {
        let Some(remaining) = self.delay.as_mut() else {
            return 0;
        };
        *remaining -= WALK_SECONDS;
        if *remaining > 0.0 {
            return 0;
        }
        *remaining = chain.delay - WALK_SECONDS;
        chain.impulses
    }
}

/// The plb's own timers (they live and die with the plb).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Timers {
    /// The plb's OnEnabled and the Racing polls done since.
    enabled: f64,
    polls: u64,
    /// The plb's donut (#30, #7, #9) and burnout (#29, #8, #10) queries
    /// and chains.
    donut_query: donut::Node,
    burnout_query: burnout::State,
    donut: Chain,
    burnout: Chain,
    /// CompareBool #5's last IsDrifting (false at the plb's creation).
    drifting: bool,
    /// The pending drift delay's remaining time (#12, then #13; None:
    /// idle).
    drift: Option<f32>,
    /// StopWatch #35's elapsed time (f32, None: stopped).
    wrong_way: Option<f32>,
}
impl Timers {
    fn new(enabled: f64) -> Self {
        Self {
            enabled,
            polls: 0,
            donut_query: donut::Node::default(),
            burnout_query: burnout::State::default(),
            donut: Chain::new(),
            burnout: Chain::new(),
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
    /// The first watching officer warns the driver without starting a chase.
    SirenBlip(u16),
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

/// What a new road query finds in the four fields its constructor leaves
/// unwritten (TRACED 0x144699ab0: it writes `+0x198`, `+0x1a0`, `+0x1b5`
/// and `+0x1b8..0x1c0`, never the durations `+0x1a8`, `+0x1ac`, `+0x1b0`
/// or the immediate-check byte `+0x1b4`; the factory 0x144698c30 passes the
/// allocation of 0x1437a4b20 straight to it, and that wrapper tail-jumps
/// into the heap's allocate without clearing). The host therefore starts
/// each plb's query on whatever its heap held there. This server starts
/// every query on zeros ([`Default`]), the state of untouched memory; a
/// fixture test hands in other bytes to reproduce an official opening.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct QueryMemory {
    /// `+0x1a8`, seconds above the limit.
    pub speeding_duration: f32,
    /// `+0x1ac`, seconds above the excessive limit.
    pub excessive_duration: f32,
    /// `+0x1b0`, seconds at or under the limit.
    pub not_speeding_duration: f32,
    /// `+0x1b4`, read at 0x1446a0ec1 and cleared at 0x1446a10cd.
    pub immediate_speeding_check: bool,
}

/// The illegal-activity record of one racer.
#[derive(Clone, Debug)]
pub struct Tracker {
    rules: Arc<Rules>,
    road: Road,
    /// The unwritten fields the next plb's query starts on.
    query_memory: QueryMemory,
    /// The plb's donut and burnout chains (None: the queries do not run).
    hooning: Option<PlbHooning>,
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
    fine_clock: Option<FineClock>,
    /// The cops whose startPursuit refuses this racer now: the dispatch
    /// manager's soft-chasing cops that do not face it ([`Self::set_refusing`]).
    refusing: BTreeSet<u16>,
    /// The cops another racer's pursuit holds now
    /// ([`Self::set_held_elsewhere`]); empty unless a replay supplies them.
    elsewhere: BTreeSet<u16>,
    now: f64,
}

impl Tracker {
    pub fn new(rules: Arc<Rules>, road: Road) -> Self {
        Self {
            rules,
            road,
            query_memory: QueryMemory::default(),
            hooning: None,
            query: None,
            timers: None,
            seen: Vec::new(),
            plb: false,
            pursuit: false,
            remembered: Vec::new(),
            last: BTreeMap::new(),
            fine_clock: None,
            refusing: BTreeSet::new(),
            elsewhere: BTreeSet::new(),
            now: f64::NEG_INFINITY,
        }
    }
    /// The bytes the next plb's road query starts on ([`QueryMemory`]).
    #[cfg(test)]
    pub(crate) fn with_query_memory(mut self, memory: QueryMemory) -> Self {
        self.query_memory = memory;
        self
    }
    /// With the plb's donut and burnout Hooning chains
    /// ([`Self::hooning_walk`]).
    pub fn with_hooning(mut self, hooning: PlbHooning) -> Self {
        self.hooning = Some(hooning);
        self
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
    /// The cops another racer's pursuit holds until the next call
    /// ([`super::others`], RECORDED INPUT of a replay; this server's own
    /// starts never call it, so the set stays empty).
    pub fn set_held_elsewhere(&mut self, cops: BTreeSet<u16>) {
        self.elsewhere = cops;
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
            // speeding times, wrong-way state and distance zeroed by the
            // constructor (traced); the rest is [`QueryMemory`].
            let memory = self.query_memory;
            self.query = road::Node::from_state(
                self.road.configuration,
                road::Snapshot {
                    last_speeding_time: 0.0,
                    last_not_speeding_time: 0.0,
                    speeding_duration: memory.speeding_duration,
                    excessive_duration: memory.excessive_duration,
                    not_speeding_duration: memory.not_speeding_duration,
                    wrong_way_distance: 0.0,
                    speed_limit: 0.0,
                    wrong_way: false,
                    immediate_speeding_check: memory.immediate_speeding_check,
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
            // The join is a branch of startPursuit (0x1446357d0, entered
            // from 0x144635710 with action 20), behind its facing check
            // (0x1446358c1-0x1446359c3): a soft-chasing cop that does not
            // face the racer returns before the join at 0x144635dcd.
            if self.refusing.contains(&cop) {
                return Vec::new();
            }
            // After the facing check startPursuit looks up the mode holding
            // the racer (0x144635a1a) and the mode holding the cop
            // (0x144635b9c): with both present it returns without joining
            // (0x144635bb2-0x144635bb5; OBSERVED drag ep4 row 117445, the
            // report [7564, 401] while racer 108's pursuit holds 7564).
            if self.elsewhere.contains(&cop) {
                return Vec::new();
            }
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

    /// Sample the scene clock. A standalone caller may supply the clock
    /// reading directly as the offence timestamp when it has no separate
    /// receive clock.
    pub fn sample_fine_clock(&mut self, clock: FineClock) {
        self.fine_clock = Some(clock);
    }

    /// Replacing the illegal-activity manager starts a new set of racer
    /// records. Offences of the prior scene cannot occupy its slots.
    pub fn reset_fine_clock(&mut self) {
        self.last.clear();
        self.sample_fine_clock(FineClock::default());
    }

    /// The per-racer slots start at zero (0x14462df70 / 0x144636030).
    /// The timer subtracts two f32 clock readings; once-per-chase accepts
    /// while the slot is nonpositive (0x14462ca8a / 0x14462cab9). Both
    /// store the reading only on a pass.
    fn limited(&mut self, now: f64, action: Action) -> bool {
        let fine = self.rules.fine(action);
        let clock = self.fine_clock.map_or(now as f32, FineClock::reading);
        let slot = self.last.get(&action).copied().unwrap_or(0.0);
        let refused = match fine.limit {
            Limit::None => return false,
            Limit::OncePerChase => slot > 0.0,
            Limit::Timer => clock - slot < fine.limit_time,
        };
        if !refused {
            self.last.insert(action, clock);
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
        let fine = self.rules.fine(action);
        // startPursuit's facing check (TRACED, police-r7 dispatch): a
        // soft-chasing cop that does not face the racer refuses every
        // trigger but CopSmash and CopTakedown; the limiter slot stays set,
        // the remembered fines stay, and nothing starts (E1026 cop 1115:
        // refused from 436.579 s until 447.294 s).
        let refused = self.refusing.contains(&cop)
            && !matches!(action, Action::CopSmash | Action::CopTakedown);
        if !fine.pursuit_trigger || refused {
            return if fine.no_siren_blip {
                Vec::new()
            } else {
                vec![Event::SirenBlip(cop)]
            };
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

    /// One host update walk of the plb's queries at `now` (`elapsed`: the
    /// walk's f32 delta, [`WALK_SECONDS`] on the host's walks) on the
    /// walk's `world` sample: StopWatch #35 in PreSim, then the road query
    /// (Speeding, ExcessiveSpeeding, ObeyingSpeedLimit, WrongWayDriving)
    /// and Racing poll in PostSim. The stopwatch
    /// adds `elapsed` in f32 and triggers when it passes 2.0 (strict, the
    /// stopwatch manager's `advance`); its trigger fires WrongWayDriving
    /// and resets it. A Start in a walk takes effect at the next update
    /// (the manager's pending membership), so the walk that begins wrong-way
    /// driving does not advance it: sixty f32(1/30) deltas sum to no more
    /// than 2.0, so the repeat comes 61 walks after the
    /// begin. Nothing without a plb.
    pub fn drive(&mut self, now: f64, elapsed: f32, world: &World) -> Vec<Event> {
        let mut events = Vec::new();
        self.drive_in_passes(now, elapsed, world, |_, event| events.push(event));
        events
    }

    pub(crate) fn drive_in_passes(
        &mut self,
        now: f64,
        elapsed: f32,
        world: &World,
        mut emit: impl FnMut(UpdatePass, Event),
    ) {
        if !self.plb
            || !world.speed_mps.is_finite()
            || !elapsed.is_finite()
            || elapsed < 0.0
            || !now.is_finite()
            || now < self.now
        {
            return;
        }
        // The installed wrong-way stopwatch runs in PreSim at priority
        // 10, before the escape state (200000) and the PostSim road query.
        if let Some(watch) = self
            .timers
            .as_mut()
            .and_then(|timers| timers.wrong_way.as_mut())
        {
            *watch += elapsed;
            if *watch > WRONG_WAY_REPEAT as f32 {
                *watch = 0.0;
                for event in self.offence(now, Action::WrongWayDriving, 0) {
                    emit(UpdatePass::PreSim, event);
                }
            }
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
                            t.wrong_way = Some(0.0);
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
            // Delay #11: every due poll evaluates CompareBool #6 (the
            // enable's own evaluation does not fire, module docs).
            while t.enabled + RACING_POLL * (t.polls + 1) as f64 <= now + 1e-9 {
                t.polls += 1;
                if world.racing {
                    offences.push((Action::Racing, 0));
                }
            }
        }
        for (action, passed) in offences {
            for event in self.offence(now, action, passed) {
                emit(UpdatePass::PostSim, event);
            }
        }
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

    /// One host update walk of the plb's donut and burnout queries at walk
    /// time `at` (s) on the racer's walk measurement (module docs): the
    /// query pass (each query steps one walk and writes its output; a
    /// change is its compare's property change), then the delay pass. Every
    /// splitter impulse is one Hooning offence. Nothing without a plb, its
    /// chains, or before the plb's creation; a walk stamped before the last
    /// accepted call is taken at that call's time, as [`Self::drift_walk`].
    pub fn hooning_walk(&mut self, at: f64, sample: HoonSample) -> Vec<Event> {
        if !self.plb || !at.is_finite() {
            return Vec::new();
        }
        let (Some(h), Some(t)) = (self.hooning, self.timers.as_mut()) else {
            return Vec::new();
        };
        if at < t.enabled {
            return Vec::new();
        }
        let mut impulses = 0;
        if let Some(s) = sample.donut
            && let Ok(step) = t.donut_query.step(h.donut.configuration, s, WALK_SECONDS)
        {
            impulses += t.donut.publish(step.time_in_donut, &h.donut);
        }
        if let Some(s) = sample.burnout
            && t.burnout_query
                .sample(
                    h.burnout.configuration,
                    s.velocity,
                    s.angular_velocity,
                    s.controls,
                    WALK_SECONDS,
                )
                .is_ok()
        {
            impulses += t.burnout.publish(t.burnout_query.time(), &h.burnout);
        }
        impulses += t.donut.walk(&h.donut) + t.burnout.walk(&h.burnout);
        let at = at.max(self.now);
        let mut out = Vec::new();
        for _ in 0..impulses {
            out.extend(self.offence(at, Action::Hooning, 0));
        }
        out
    }

    /// The hosted mode releases its chased participant at the end row.
    /// The fine tracker releases the target through 0x1446101a0; the
    /// manager resets this racer's record, including seen cops and all
    /// action timers (0x144636d15 -> 0x144636030).
    pub fn pursuit_ended(&mut self, now: f64) {
        self.cancel_start(now);
        self.seen.clear();
        self.last.clear();
    }

    /// The host declined to create a mode. No fine tracker acquired or
    /// released this racer, so the existing offence timers still apply.
    pub fn cancel_start(&mut self, now: f64) {
        self.clock(now);
        self.pursuit = false;
        self.delete_plb();
        self.remembered.clear();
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
mod frame_fixtures;
#[cfg(test)]
mod official_fixtures;
#[cfg(test)]
pub(crate) mod tests;
