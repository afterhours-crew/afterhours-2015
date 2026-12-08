// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The drag pre-race: from the intro's end to the countdown frame, in the
//! official host's order (outlaw-drag 001 1057.282-1091.287 s; E1285
//! 4105.438-4129.439 s). The selectors and the order of the states agree in
//! both and in outlaw-drag 002, robyn 003, amy-hard 004 and
//! outlaw-medium-long 005 (amy-hard and outlaw-drag 002 decode with ghost
//! failures around the opponent's burnout end); timings that differ between
//! the captures are named where they are used.
//!
//! - Intro done: the human goes through the intro-done and first pre-game
//!   states to its start-area state, the opponent through the intro-done
//!   state to its own; the intro-frame logics go, a new restart and leave
//!   logic, the human's `selectstartvolume` and its three check logics come.
//!   The frame's deletions go out in ascending ghost id, as every official
//!   multi-deletion host row in the drag timelines does (5,193 rows counted
//!   over seven timelines, two of which overlap others; every one
//!   ascending). The logics and the intro are allocated in the official
//!   order with the mode (`event_start`: check, view, false start, manual
//!   gearbox, perfect launch, telemetry, intro participant, restart, leave,
//!   intro), so their deletions keep both captures' order; the intro goals'
//!   ids differ between the captures (E1285 #1789 below the mode, deleted
//!   first; outlaw-drag 001 #3877 after the intro #3875). The events-scene logics
//!   are allocated around the mode (`eventstartinglogic` and
//!   `eventlogictelemetrylogic` below it, `participantingamemodelogic`
//!   right after it) and created in the frame after the mode's, as both
//!   captures do.
//! - 0.4 s later (`selectstartvolume` Delay #10, 0.4 s): the human goes to the
//!   zone whose start box is nearer its car (`selectclosestzone`; a tie
//!   takes zone 1), the opponent to the other; each zone's lane filter is
//!   enabled for its participant, the opponent gets a go-to-waypoint goal to
//!   its start box (`aigotozone`: command #2, precision #7 150 m and
//!   StopAtWaypoint, official E1285 #1820 flags `[true, false]`) and the human
//!   its `waitparticipanttostartarea`.
//! - The opponent's goal reached (client `s0 m0` on the goal; outlaw 001
//!   1063.029 -> 1063.182): its burnout state with a scripted throttle and
//!   brake goal (`aidoburnoutplb` command #13), which its stopwatch #14 ends
//!   5.0 s later, and its arrived state in the goal's deletion frame (E1285
//!   4115.937 and outlaw-medium-long 1534.504; outlaw-drag 001 sends the
//!   arrived calls 200 ms after the deletion, 1068.184 -> 1068.384).
//! - The human inside its zone's lane set (client `m2` on the zone's filter)
//!   and slower than 2.5 m/s (`dragracespeedcheck`, the vehicle's linear
//!   velocity): its burnout state and `waitforburnout` (outlaw 001 c127
//!   1063.462 -> 1064.084). The check logics go with the start-area logic
//!   unless the burnout state holds them (zone 1's does, zone 2's not:
//!   `event_logic::DragLanes::check_states`).
//! - Its burnout done (below): the ready state, `waitforburnout` deleted,
//!   `dragracehumanreadylogic` and, in zone 2, the check logics again.
//! - 20.0 s after the start-area states (the mode's StopWatch #214 started
//!   when every participant is in a start-area state, TriggerOnTime from
//!   FloatHub #57: input 0, `DragRace_Parameters` 0x7536d678 =
//!   DragRaceTuningParameters 20.0; outlaw 002 19.7 s, robyn, amy-hard,
//!   outlaw-medium-long and E1285 20.0-20.1 s), or 30.0 s (input 1,
//!   FloatEntity #56) while the human has not done the drag tutorial: when
//!   StateReporter #210 (state #72) reports the human, CompareBool #40 reads
//!   its `DragRace_Parameters` 0x68528f59 Boolean (accessor #29) and OnFalse
//!   selects input 1. That Boolean is the gameplay scene's layer34 #220,
//!   linked through `levels/genesis01/events` and `dragraces`: the seen value
//!   of `tutoriallogic_dragracevoice`, whose result reporter sets it when a
//!   drag's result is reported and which persists with the account's
//!   tutorials (`tutorials::Session::reported`; official outlaw-drag 001,
//!   the account's first drag: 30,001 ms, the voice logic deleted in its
//!   outro-end frame 1118.884 with an s164 m0 on sub-level #205, inferred to
//!   be its seen notification from E1026's tutorial flush s164; outlaw-drag
//!   002 later that session 19.7 s). When the reporter's Reported event
//!   fires is inferred from that deletion frame only: the server reports a
//!   result at the outro's end (`event_outro_done`), the finish or the outro
//!   end being equally possible from the evidence. A drag that ends without
//!   an outro reports nothing: a timed-out DNF (the false start below
//!   included), a Restart and an abandon leave the tutorial unseen, so every
//!   later drag keeps the 30 s start until one is finished normally. Whether
//!   the official reporter (a `ServerParticipantResultReporterEntity`, class
//!   name at 0x1422c4ea8) fires for a DNF, a restart or an abandon is not
//!   traced: no official drag ended that way, and its result handler was not
//!   followed in the client. Then both start-countdown
//!   states and the human's in-place RPM minigame (transitions #220 and #218, whose sources include
//!   the burnout and arrived states). From here the opponent's pre-race
//!   steps are over: a goal report, burnout end or arrival still pending
//!   changes nothing, and a burnout goal still running stays until the race
//!   start gives the opponent its route goals (no official drag shows an
//!   opponent short of its arrived state at the start; not traced).
//! - A human not in its burnout state when the stopwatch fires false-starts:
//!   splitter #52 fires #219 with #218 and #220, and #219 takes a
//!   participant in a start-area, approach or pre-game state into
//!   `dragracefailedstartstate` (its updateable state, c158 officially). The
//!   state completes into the DNF state; when its update set completes is
//!   not traced (no official false start), so the human leaves at once as a
//!   timed-out DNF from that state. An opponent short of its lane is only
//!   logged: the server drives its approach itself.
//! - 4.0 s later (StopWatch #215, `DragRace_Parameters` 0x7fbe40f2 = 4.0;
//!   all six drags 4.0 s): the countdown frame, with the lane filters
//!   disabled, `forcemanualgb` and `perfectlaunchlogic`.
//! - The finish pays the placement tiers of the reward prefabs the start
//!   area scopes (`cashrewarddragrace`, `reprewarddragrace`; content
//!   `events::rewards::drag_extract`): a lost one-opponent drag is last
//!   place, the "other" tier (drag_race_001: cash 500, REP 1,500). No
//!   official drag was lost.
//! - The outro's end deletes the race and results logics and
//!   `participantingamemodelogic` with the outro and its goals, the row in
//!   ascending ghost id, and keeps the mode until the departure (E1285
//!   4150.747, mode 4151.038; outlaw-drag 001 1118.884, mode 1119.086).
//!
//! The human burnout's completion: `waitforburnout` (created on the burnout
//! state) runs the host's `RaceVehicleBurnoutQuery` #78 on the human's car
//! (traced: `ServerRaceVehicleBurnoutQueryEntity`, update native
//! 0x144736170, the rule of `nfs_world::scoring::burnout`). Every host tick
//! (1/30 s) it reads the newest chassis report the host holds: active while
//! the linear speed is under 20 mph, the angular speed under 1, the throttle
//! (control value 8) above 0.7 and either axle's two tire slips (the wheel
//! pairs' first values x 5) above 1; brake and RPM are not read. Active
//! ticks add to its time; the tick that ends a burnout longer than 0.5 s
//! adds one to its count and the time restarts at 0. The client sends no
//! call for it: the burnout is the vehicle state alone (E1285 re-decode with
//! client ghosts and movement on: at rest with full throttle and brake,
//! control values 8 and 9 at 7, from 4111.053 to 4116.969, the rear pairs
//! at 127 (the first sample 98), control value 2 (meaning not traced)
//! rising from 120 to 666 by 4111.652 and then between 645 and 776; released
//! by 4117.032). Transition #73 to the ready state fires on whichever comes
//! first:
//! - the count reaching 1 (CompareInt #33): E1285's burnout ended at the
//!   4117.000 tick after 5.93 s, under its target 6.45 (the logic's Float),
//!   and the ready row followed at 4117.137; outlaw-drag 001's human car
//!   (#1994; the opponent is #3878) burned on its rear pairs from 1065.596
//!   (the host's RPM pair and window fields move from 1065.68) and
//!   released (throttle 5 of 7 at 1071.711, 0 at 1071.775); its burnout
//!   ended at the 1071.8 tick after 6.20 s, under its target 6.584, and the
//!   ready row followed at 1071.885, 85 ms later;
//! - 0.5 s (Delay #34) after the time passed the target, BurnoutTime_Base
//!   5.0 plus RandomFloat #80 up to RandomAddition 2.0 (drawn here from the
//!   session's AI stream: its native seed is not reproduced):
//!   outlaw-medium-long's query ran from about 1532.0 (its RPM pair and
//!   window fields start moving), passed its target 6.348 near 1538.37,
//!   and the ready row came at 1538.906 while the client still burned;
//! - the car leaving its lane set or reaching 2.5 m/s (And #24 falling)
//!   while the burnout has run 0.5 s (CompareBool #31). Leaving before that
//!   takes #74 back to the approach state, which is not modelled (logged).
//!
//! The server samples the reports as it receives them. Not sent: the RPM pair
//! s166/s167 (host IntParticipantPropertyClientNotification #87/#86, about
//! 30 Hz while the query's time changes), the Booleans s168/s169 (m1 at the
//! burnout entry; meaning not traced), the ready logic's FullBrake modifier
//! and its own way back to the approach (its transition to
//! `waitparticipanttostartarea` 2/3 when the car leaves its lane), and the
//! host logic fire on the new check logic (E1285 4117.239).
//!
//! A human that reaches the start from a burnout state that does not hold
//! the check logics (zone 2's) gets them with the start-countdown state:
//! their adapter (`dragracegamemode` #201) lists `StartCountDownState` #63
//! among its states (EBX; `event_logic::DragLanes::check_states`). No
//! capture shows a human starting from its burnout state, so the frame's
//! order (the in-place RPM minigame, then the check logics, as the ready
//! row creates its state's logic before them) is inferred.
//!
//! Also not modelled: the start-area sorter queries (s175/s176), the scene
//! lane notification (district02 s36, mapping not extracted for drags
//! 002-004), the `dragraceinstancegamemode` wrapper, the host logic fires on
//! the check and perfect-launch logics, the host's updates of the mode's two
//! synced remaining times (created at 20.0 and 4.0, `Content::game_mode`;
//! the first drag's switch to 30.0 is not sent either), the countdown
//! sequence's manager number (official E1285 6, here 0: no other sequence is
//! live by then), and the property values of the logics created here, all
//! created unset: the perfect-launch logic's Float (official E1285
//! `Some(0)`), `waitforburnout`'s (E1285 +15,498 ms: I32 7440 and 7840, Float
//! 200.0, 7640.0, its target 6.45 and 1432.5, Bool false; the RPM window and
//! the 200.0 then follow the query's time, the Bool turns true 0.5 s into
//! the burnout), the ready logic's four fields and `inplacerpmminigame`'s
//! (E1285 +30,698 ms: I32 6692 and 8587), which the host computes from the
//! car. The lane filter enable's argument is the official one copied bit for
//! bit (a template, [`LANE_ENABLE`]).
//!
//! The events-scene pair `eventstartinglogic` and `eventlogictelemetrylogic`
//! leaves with the other start-area objects when the human leaves free roam
//! (`event_part`; won-drag-001 at its garage entry). The official host keeps
//! it there: outlaw-drag 001's pair (#3862/#3863, created 1046.583) is not
//! deleted to the end of the decodable capture, and E1026's pairs are
//! deleted only when the next event's pair replaces them (1528.303) or at
//! 1827.497, while its garage entry (1951.706) keeps every pair to the
//! capture's end (E1026 rows extract: #644/#645 created 100.088, deleted
//! 1827.497; #5317/#5318 deleted at 1528.303 when #6909/#6910 come; the
//! other five pairs live to its last row, 1977.395). That is common to
//! every family and is recorded here, not changed.
use super::*;
use nfs_world::scoring::burnout;

/// `selectstartvolume` Delay #10.
pub(super) const SELECT_DELAY_MS: u64 = 400;
/// The start-countdown stopwatch (#214) from the start-area states.
pub(super) const START_DELAY_MS: u64 = event_logic::DRAG_START_DELAY_S as u64 * 1000;
/// Its trigger time while the human has not done the drag tutorial.
pub(super) const FIRST_START_DELAY_MS: u64 = event_logic::DRAG_FIRST_START_DELAY_S as u64 * 1000;
/// The start countdown's delay: FloatHub #57's first input (20 s) once the
/// drag tutorial is done, its second (30 s) before.
pub(super) fn start_delay_ms(tutorial_done: bool) -> u64 {
    if tutorial_done {
        START_DELAY_MS
    } else {
        FIRST_START_DELAY_MS
    }
}
/// The countdown stopwatch (#215) from the start-countdown states.
pub(super) const COUNTDOWN_DELAY_MS: u64 = event_logic::DRAG_COUNTDOWN_DELAY_S as u64 * 1000;
/// `aidoburnoutplb` StopWatch #14.
pub(super) const AI_BURNOUT_MS: u64 = 5_000;
/// The lane filter enable's argument (`m0 a37` on the filter with the
/// participant), a template: every official enable carries value 0, flag
/// false and the four further bits `0011` before the call's byte alignment
/// (E1285 4105.939 s127 and s126, outlaw-drag 001 1057.684 s127 and s126,
/// outlaw-drag 002 2946.700 s127; 2,831 of the 2,858 value-0 volume entries
/// with a participant in the outlaw-drag capture). What the four bits mean,
/// and whether the client reads them, is not traced.
pub(super) const LANE_ENABLE: Arguments = Arguments::VolumeEntryTail {
    value: 0,
    flag: false,
    tail: [false, false, true, true],
};
/// `dragracespeedcheck` Math #2: the linear speed below 2.5
/// (`MathOpCode_ConstF` 0x40200000, `LessF`).
const STOP_SPEED: f32 = 2.5;
/// `aigotozone` GotoWaypointCommandPrecision #7 `LocationReachedRadius`.
const ZONE_RADIUS: f32 = 150.;
/// `waitforburnout` RaceVehicleBurnoutQuery #78: MaxLinearVelocityMph 20,
/// MaxAngularVelocity 1, MinimumThrottle 0.7, MinimumBurnoutTime 0.5,
/// MinTireSlipFront 1, MinTireSlipRear 1 (the query's rule is native
/// 0x144736170, `nfs_world::scoring::burnout`).
const BURNOUT: burnout::Configuration = burnout::Configuration {
    max_linear_mph: 20.,
    max_angular: 1.,
    min_throttle: 0.7,
    min_time: 0.5,
    min_slip_front: 1.,
    min_slip_rear: 1.,
};
/// The burnout target: DragRaceTuningParameters BurnoutTime_Base 5.0
/// (FloatEntity #27, channel 0xe9458e9f) plus RandomFloat #80 between Min 0
/// and RandomAddition 2.0 (#29, 0x6249f3e5), MathOp #70.
const BURNOUT_BASE_S: f32 = 5.;
const BURNOUT_RANDOM_S: f32 = 2.;
/// Delay #34 (0.5 s, RemoveDuplicateEvents) from CompareBool #30's OnTrue.
const BURNOUT_DELAY_MS: u64 = 500;
/// FloatEntity #37: CompareFloat #32's `A>=B` time into Bool #25.
const BURNOUT_HELD_S: f32 = 0.5;
/// The host's world tick: the query's update runs every frame with dt =
/// interval x 1/30 s (`0x3d088889`, native 0x144736170).
const TICK_MS: f64 = 1000. / 30.;
/// `aidoburnoutplb` ScriptedInputCommand #13: throttle 1, brake 1.
const AI_BURNOUT: nfs_content::events::Controls = nfs_content::events::Controls {
    throttle: 1.,
    brake: 1.,
    handbrake: 0.,
    steering: 0.,
    use_nos: false,
};

/// The human's pre-race stage.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Human {
    /// In its start-area state, before the lane choice.
    Select,
    /// Going to its zone.
    Approach,
    /// In its zone, in the burnout state.
    Burnout,
    /// Its burnout done: the ready state (`HumansReady1/2`).
    Ready,
    /// Not in its burnout state at the start: transition #219 put it in
    /// `dragracefailedstartstate`.
    FalseStart,
}
/// The opponent's pre-race stage.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Opponent {
    Select,
    Approach {
        goal: u16,
    },
    Burnout,
    Arrived,
    /// In its start-countdown state: its pre-race steps are over.
    Started,
}

#[derive(Clone, Debug)]
pub(super) struct Run {
    /// The human's zone (0 = zone 1), from the lane choice on.
    pub zone: Option<usize>,
    pub human: Human,
    /// Whether the client reported the human inside each zone's lane set.
    pub inside: [bool; 2],
    /// The opponent's participant, car key and stage.
    pub opponent: Option<(u16, u64, Opponent)>,
    /// The human's `waitforburnout` while it runs.
    pub burnout: Option<Burnout>,
}

/// `waitforburnout` on the host: its burnout query on the human's car and
/// the three ways its graph reaches the ready transition #73.
#[derive(Clone, Debug)]
pub(super) struct Burnout {
    query: burnout::State,
    /// The query's control state (wheel slips kept when a report omits them).
    controls: Option<burnout::Controls>,
    /// The next host tick, world ms.
    tick_ms: f64,
    /// MathOp #70: the time Math #52 compares against.
    target: f32,
    /// Math #52 (`time > target`) on the last sampled tick.
    above: bool,
    /// And #24 (`dragracespeedcheck` and the lane gate) on the last tick.
    gate: bool,
    /// Delay #34's firing time, once started.
    due: Option<u64>,
}
impl Burnout {
    fn new(target: f32, now_ms: u64) -> Self {
        Self {
            query: burnout::State::default(),
            controls: None,
            tick_ms: now_ms as f64 + TICK_MS,
            target,
            above: false,
            gate: true,
            due: None,
        }
    }
    /// Sample every host tick up to `now_ms` from the reports `players`
    /// held at each (`Players::physics_at`; a tick before the first report
    /// is skipped). Returns why #73 fired and the query's time on the tick
    /// before (on the count path the ending tick has already reset it), if
    /// it did; a Delay #34 started on the way is left in `due`.
    fn advance(
        &mut self,
        players: &Players,
        car: u16,
        inside: bool,
        now_ms: u64,
    ) -> Result<Option<(&'static str, f32)>, replication::Error> {
        while self.tick_ms <= now_ms as f64 {
            let at = self.tick_ms;
            self.tick_ms += TICK_MS;
            let Some(physics) = players.physics_at(car, at) else {
                continue;
            };
            let motion = physics
                .decode([0.; 3])
                .map_err(|_| replication::Error::Shape)?;
            let Some(controls) = burnout::Controls::from_wire(&physics.controls, self.controls)
                .map_err(|_| replication::Error::Shape)?
            else {
                continue;
            };
            self.controls = Some(controls);
            let (count, before) = (self.query.count(), self.query.time());
            self.query
                .sample(
                    BURNOUT,
                    motion.velocity,
                    motion.angular_velocity,
                    controls,
                    (TICK_MS / 1000.) as f32,
                )
                .map_err(|_| replication::Error::Shape)?;
            // CompareInt #33 (TriggerOnPropertyChange): count >= 1.
            if self.query.count() != count && self.query.count() >= 1 {
                return Ok(Some(("burnout ended (count)", before)));
            }
            // Math #52 into CompareBool #30 (TriggerOnPropertyChange): its
            // OnTrue starts Delay #34, which drops a second In while running.
            let above = self.query.time() > self.target;
            if above && !self.above && self.due.is_none() {
                self.due = Some(at.ceil() as u64 + BURNOUT_DELAY_MS);
            }
            self.above = above;
            // And #24 falling (the car at 2.5 m/s or more, or out of its
            // lane set): CompareBool #31 on And #23 (time >= 0.5 and active).
            let speed = motion.velocity.iter().map(|v| v * v).sum::<f32>().sqrt();
            let gate = speed < STOP_SPEED && inside;
            if self.gate && !gate {
                if self.query.active() && self.query.time() >= BURNOUT_HELD_S {
                    return Ok(Some(("lane or speed left mid-burnout", self.query.time())));
                }
                tracing::warn!(
                    car,
                    speed,
                    inside,
                    "owned drag human left its lane before burning: the way back to the approach (#74) is not modelled"
                );
            }
            self.gate = gate;
        }
        Ok(None)
    }
}
impl Run {
    /// The human's current pre-race state.
    pub fn human_state(
        &self,
        lanes: &event_logic::DragLanes,
        states: &event_logic::DragStates,
    ) -> usize {
        match (self.human, self.zone) {
            (Human::FalseStart, _) => states.false_start,
            (Human::Select, _) | (_, None) => states.human_select,
            (Human::Approach, Some(z)) => lanes.human_goto[z],
            (Human::Burnout, Some(z)) => lanes.human_burnout[z],
            (Human::Ready, Some(z)) => lanes.human_ready[z],
        }
    }
    fn opponent_state(
        &self,
        lanes: &event_logic::DragLanes,
        states: &event_logic::DragStates,
    ) -> Option<usize> {
        let (_, _, stage) = self.opponent?;
        Some(match (stage, self.zone) {
            (Opponent::Select, _) | (_, None) => states.ai_select,
            (Opponent::Approach { .. }, Some(z)) => lanes.ai_goto[1 - z],
            (Opponent::Burnout, _) => lanes.ai_burnout,
            (Opponent::Arrived, _) => lanes.ai_arrived,
            (Opponent::Started, _) => lanes.ai_start,
        })
    }
}

/// `selectclosestzone`: the zone whose start box is nearer `position`
/// (CompareFloat #6 on the two distances: `A<=B` (0x7c7f6a47) leads to
/// 'To Zone 1', `A>B` (0x0b87bdd8) to zone 2, so a tie takes zone 1).
pub(super) fn closest_zone(position: [f32; 3], points: &[[f32; 3]; 2]) -> usize {
    let distance = |z: usize| {
        (0..3)
            .map(|k| (position[k] - points[z][k]).powi(2))
            .sum::<f32>()
    };
    if distance(0) <= distance(1) { 0 } else { 1 }
}

/// The opponent's go-to-zone goal (`aigotozone`): the zone's start box,
/// precision #7's 150 m radius and its StopAtWaypoint, the go-to-waypoint
/// goal's first flag (official E1285 #1820: the same point and radius, flags
/// `[true, false]`; that flag 0 is StopAtWaypoint is inferred from that goal
/// and its authored command).
pub(super) fn zone_goal(
    point: [f32; 3],
) -> Result<nfs_world::replication::Initial, replication::Error> {
    let mut goal = event_logic::goto_goals(nfs_content::events::Goto {
        point,
        radius: ZONE_RADIUS,
        speed_limit: 1.,
    })?
    .remove(0);
    let nfs_world::replication::Initial::GotoWaypointGoal(initial) = &mut goal else {
        return Err(replication::Error::Shape);
    };
    initial.flags[0] = true;
    Ok(goal)
}

/// Deletions this pass added from `mark` on, in ascending ghost id (the
/// official host's order in every multi-deletion row, module doc).
fn sort_deleted(out: &mut Out, mark: usize) {
    out.deleted[mark..].sort_unstable();
}

fn drag(content: &event_logic::Content) -> Result<&event_logic::DragStates, replication::Error> {
    content.drag_states().ok_or(replication::Error::Shape)
}

impl PlayerListener {
    /// Create drag-only game-mode logics for `participant` and record them.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn drag_logics(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        race: &mut Race,
        participant: u16,
        logics: &[(Logic, usize)],
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let mut creations = Vec::with_capacity(logics.len());
        for &(logic, occurrence) in logics {
            let (name, _) = logic
                .name(content.family())
                .ok_or(replication::Error::Shape)?;
            let layout = content.logic(Owner::GameMode, name, occurrence)?;
            creations.push(content.game_mode_logic(
                layout,
                players.objects(),
                participant,
                race.game_mode,
                None,
            )?);
        }
        let records = players.spawn_entities(creations, content.creation_content())?;
        for (&(logic, _), record) in logics.iter().zip(&records) {
            race.logics.insert(logic, record.id);
        }
        out.records.extend(records);
        Ok(())
    }

    /// The intro is over: the pre-game frame (outlaw-drag 001 1057.282).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn event_drag_pregame(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        intro: u16,
        now_ms: u64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let states = drag(content)?;
        let lanes = &states.lanes;
        let start_delay = start_delay_ms(self.drag_tutorial_done(participant));
        let race = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .ok_or(replication::Error::Shape)?;
        let game_mode = race.game_mode;
        // The human's and the opponent's intro goals, the intro-frame logics,
        // the intro participant, the restart and leave logics and the intro
        // (outlaw 001 #3877 and #3880 the goals), in ascending ghost id: the
        // logics' official allocation order (`event_start`).
        let mark = out.deleted.len();
        let mut gone = Vec::new();
        for logic in [
            Logic::CheckLocal,
            Logic::Fpp,
            Logic::FailedStart,
            Logic::ForceManual,
            Logic::PerfectLaunch,
            Logic::Intro,
            Logic::Restart,
            Logic::Leave,
        ] {
            gone.extend(race.logics.remove(&logic));
        }
        gone.push(intro);
        gone.retain(|g| players.objects().get(*g).is_some());
        players.remove_entities(&gone)?;
        let goals = std::mem::take(&mut race.goals);
        release_goals(players, self.persona, participant, goals, out);
        out.deleted.extend(gone.iter().copied());
        let opponent = race
            .ai
            .as_ref()
            .and_then(|g| g.racers.members.first())
            .map(|m| (m.ids.participant, m.selection.car_key, Opponent::Select));
        if let Some((_, key, _)) = opponent {
            ai::append(
                out,
                players.replace_ai_goals(
                    HOST_SELECTOR as u8,
                    self.persona,
                    key,
                    Vec::new(),
                    None,
                )?,
            );
        }
        sort_deleted(out, mark);
        race.sequence = None;
        race.phase = Phase::PreRace;
        self.drag_logics(
            content,
            players,
            race,
            participant,
            &[
                (Logic::Restart, 0),
                (Logic::Leave, 0),
                (Logic::SelectStart, lanes.human_select_logic),
                (Logic::CheckLocal, 0),
                (Logic::Fpp, 0),
                (Logic::FailedStart, 0),
            ],
            out,
        )?;
        let world = players.objects();
        let intro_state = content.spawner(content.intro_sequence())?;
        let p = Some(participant);
        for (field, method) in [
            (intro_state, 1),
            (states.intro_done, 0),
            (states.intro_done, 1),
            (states.human_pregame, 0),
            (states.human_pregame, 1),
            (states.human_select, 0),
        ] {
            out.rpcs.push(HostRpc::GameMode(
                content.field_call(world, game_mode, field, method, p)?,
            ));
        }
        if let Some((ai, _, _)) = opponent {
            for (field, method) in [
                (intro_state, 1),
                (states.intro_done, 0),
                (states.intro_done, 1),
                (states.ai_select, 0),
            ] {
                out.rpcs.push(HostRpc::GameMode(content.field_call(
                    world,
                    game_mode,
                    field,
                    method,
                    Some(ai),
                )?));
            }
        }
        race.drag = Some(Run {
            zone: None,
            human: Human::Select,
            inside: [false; 2],
            opponent,
            burnout: None,
        });
        state
            .steps
            .push_back((now_ms + SELECT_DELAY_MS, participant, Step::DragLane));
        state
            .steps
            .push_back((now_ms + start_delay, participant, Step::DragStart));
        tracing::info!(participant, game_mode, start_delay, deleted = ?gone, "owned drag intro done; start areas entered");
        Ok(())
    }

    /// One of the drag pre-race's host steps.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn event_drag_step(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        suspended: &mut BTreeSet<u16>,
        participant: u16,
        step: Step,
        now_ms: u64,
        now: f64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let states = drag(content)?;
        let lanes = &states.lanes;
        let Some(race) = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
        else {
            return Ok(());
        };
        if race.phase != Phase::PreRace || race.exit.is_some() {
            return Ok(());
        }
        let game_mode = race.game_mode;
        let car = race.car;
        let Some(run) = race.drag.as_mut() else {
            return Ok(());
        };
        let p = Some(participant);
        let mut follow = None;
        let mark = out.deleted.len();
        match step {
            Step::DragLane => {
                if run.zone.is_some() {
                    return Ok(());
                }
                // The human to the zone nearer its car, the opponent the other.
                let zone = closest_zone(self.drag_position(players, car)?, &lanes.points);
                run.zone = Some(zone);
                run.human = Human::Approach;
                let world = players.objects();
                out.rpcs.push(HostRpc::GameMode(content.field_call_with(
                    world,
                    game_mode,
                    lanes.filters[zone],
                    0,
                    p,
                    LANE_ENABLE,
                )?));
                for (field, method) in [(states.human_select, 1), (lanes.human_goto[zone], 0)] {
                    out.rpcs.push(HostRpc::GameMode(
                        content.field_call(world, game_mode, field, method, p)?,
                    ));
                }
                let mut ai_goal = None;
                if let Some((ai, key, _)) = run.opponent {
                    let other = 1 - zone;
                    out.rpcs.push(HostRpc::GameMode(content.field_call_with(
                        world,
                        game_mode,
                        lanes.filters[other],
                        0,
                        Some(ai),
                        LANE_ENABLE,
                    )?));
                    for (field, method) in [(states.ai_select, 1), (lanes.ai_goto[other], 0)] {
                        out.rpcs.push(HostRpc::GameMode(content.field_call(
                            world,
                            game_mode,
                            field,
                            method,
                            Some(ai),
                        )?));
                    }
                    let goal = zone_goal(lanes.points[other])?;
                    let changes = players.replace_ai_goals(
                        HOST_SELECTOR as u8,
                        self.persona,
                        key,
                        ai::goals(vec![goal])?,
                        None,
                    )?;
                    ai_goal = changes.goals.first().copied();
                    ai::append(out, changes);
                }
                if let (Some(goal), Some((_, _, stage))) = (ai_goal, run.opponent.as_mut()) {
                    *stage = Opponent::Approach { goal };
                }
                let select = race
                    .logics
                    .remove(&Logic::SelectStart)
                    .into_iter()
                    .collect::<Vec<_>>();
                players.remove_entities(&select)?;
                out.deleted.extend(select);
                let lanes_wait = lanes.human_wait_logic[zone];
                self.drag_logics(
                    content,
                    players,
                    race,
                    participant,
                    &[(Logic::WaitArea, lanes_wait)],
                    out,
                )?;
                tracing::info!(participant, zone, ?ai_goal, "owned drag lanes chosen");
                follow = Some((now_ms + FOLLOW_MS, Step::DragApproach));
            }
            Step::DragApproach => {
                let Some(zone) = run.zone else {
                    return Ok(());
                };
                if run.human != Human::Approach || !run.inside[zone] {
                    return Ok(());
                }
                if self.drag_speed(players, car)? >= STOP_SPEED {
                    follow = Some((now_ms + FOLLOW_MS, Step::DragApproach));
                } else {
                    run.human = Human::Burnout;
                    let world = players.objects();
                    for (field, method) in
                        [(lanes.human_goto[zone], 1), (lanes.human_burnout[zone], 0)]
                    {
                        out.rpcs.push(HostRpc::GameMode(
                            content.field_call(world, game_mode, field, method, p)?,
                        ));
                    }
                    // The check logics go unless the burnout state is one
                    // of their adapter's states (zone 1's is, zone 2's not).
                    let mut leaving = vec![Logic::WaitArea];
                    if !lanes.check_states.contains(&lanes.human_burnout[zone]) {
                        leaving.extend([Logic::CheckLocal, Logic::Fpp, Logic::FailedStart]);
                    }
                    let mut gone = Vec::new();
                    for logic in leaving {
                        gone.extend(race.logics.remove(&logic));
                    }
                    players.remove_entities(&gone)?;
                    out.deleted.extend(gone);
                    // `waitforburnout`'s start event: RandomFloat #80's draw
                    // (TrueRandom false; its native seed is not reproduced,
                    // only the authored range) and the query's reset.
                    let seed = self.ai_random.word(
                        now_ms,
                        crate::seeds::AiStream::DragBurnout,
                        u64::from(participant),
                    );
                    let target = BURNOUT_BASE_S
                        + nfs_world::scoring::random_float::draw(seed, 0., BURNOUT_RANDOM_S)
                            .map_err(|_| replication::Error::Shape)?;
                    run.burnout = Some(Burnout::new(target, now_ms));
                    follow = Some((now_ms + FOLLOW_MS, Step::DragBurnout));
                    let logic = lanes.burnout_logic[zone];
                    self.drag_logics(
                        content,
                        players,
                        race,
                        participant,
                        &[(Logic::WaitBurnout, logic)],
                        out,
                    )?;
                    tracing::info!(
                        participant,
                        zone,
                        target,
                        "owned drag human in its lane; burnout state"
                    );
                }
            }
            Step::DragBurnout => {
                let Some(zone) = run.zone else {
                    return Ok(());
                };
                if run.human != Human::Burnout {
                    return Ok(());
                }
                let inside = run.inside[zone];
                let Some(burnout) = run.burnout.as_mut() else {
                    return Ok(());
                };
                let mut fired = burnout.advance(players, car, inside, now_ms)?;
                if fired.is_none() && burnout.due.is_some_and(|due| due <= now_ms) {
                    fired = Some((
                        "burnout time above its target (Delay #34)",
                        burnout.query.time(),
                    ));
                }
                let Some((why, time)) = fired else {
                    // The next tick batch, or Delay #34 if it fires first.
                    let next = burnout
                        .due
                        .map_or(now_ms + FOLLOW_MS, |due| due.min(now_ms + FOLLOW_MS));
                    state
                        .steps
                        .push_back((next, participant, Step::DragBurnout));
                    return Ok(());
                };
                let (count, target) = (burnout.query.count(), burnout.target);
                run.burnout = None;
                run.human = Human::Ready;
                self.drag_human_ready(content, players, race, participant, zone, lanes, out)?;
                tracing::info!(
                    participant,
                    zone,
                    why,
                    time,
                    count,
                    target,
                    "owned drag human burnout done; ready state"
                );
            }
            Step::DragAiBurnoutEnd => {
                // The burnout goal goes and the arrived state comes in one
                // frame (E1285 4115.937, outlaw-medium-long 1534.504).
                let Some((ai, key, stage @ Opponent::Burnout)) = run.opponent.as_mut() else {
                    return Ok(());
                };
                *stage = Opponent::Arrived;
                let (ai, key) = (*ai, *key);
                ai::append(
                    out,
                    players.replace_ai_goals(
                        HOST_SELECTOR as u8,
                        self.persona,
                        key,
                        Vec::new(),
                        None,
                    )?,
                );
                let world = players.objects();
                for (field, method) in [(lanes.ai_burnout, 1), (lanes.ai_arrived, 0)] {
                    out.rpcs.push(HostRpc::GameMode(content.field_call(
                        world,
                        game_mode,
                        field,
                        method,
                        Some(ai),
                    )?));
                }
                tracing::info!(participant, ai, "owned drag opponent arrived");
            }
            Step::DragStart => {
                // `waitforburnout` and its query end with the state.
                run.burnout = None;
                if !matches!(run.human, Human::Burnout | Human::Ready) {
                    // The false start: the start stopwatch's splitter #52
                    // fires transitions #218-#220 at once, and #219 takes a
                    // participant still in a start-area, lane-approach or
                    // pre-game state into `dragracefailedstartstate` (its
                    // updateable state). That state completes into the DNF
                    // state; when its update set completes is not traced,
                    // so the human leaves at once as a timed-out DNF from
                    // the failed-start state (no official false start).
                    let from = run.human_state(lanes, states);
                    if !states.false_start_sources.contains(&from) {
                        return Err(replication::Error::Shape);
                    }
                    run.human = Human::FalseStart;
                    let world = players.objects();
                    for (field, method) in [(from, 1), (states.false_start, 0)] {
                        out.rpcs.push(HostRpc::GameMode(
                            content.field_call(world, game_mode, field, method, p)?,
                        ));
                    }
                    tracing::warn!(
                        participant,
                        "owned drag false start: the human was not in its lane at the start; timed-out exit"
                    );
                    return self.event_exit(
                        content,
                        players,
                        state,
                        suspended,
                        participant,
                        Exit::TimedOut,
                        now_ms,
                        out,
                    );
                }
                let human = run.human_state(lanes, states);
                let opponent = run.opponent_state(lanes, states);
                if let Some((_, _, stage)) = run.opponent
                    && !matches!(stage, Opponent::Burnout | Opponent::Arrived)
                {
                    tracing::warn!(
                        participant,
                        ?stage,
                        "owned drag start with the opponent not at its lane; its false start is not modelled"
                    );
                }
                let world = players.objects();
                for (field, method) in [(human, 1), (lanes.human_start, 0)] {
                    out.rpcs.push(HostRpc::GameMode(
                        content.field_call(world, game_mode, field, method, p)?,
                    ));
                }
                // The opponent's pre-race steps end here: a late goal report,
                // burnout end or arrival changes nothing from now on.
                if let Some((_, _, stage)) = run.opponent.as_mut() {
                    *stage = Opponent::Started;
                }
                if let (Some((ai, _, _)), Some(from)) = (run.opponent, opponent) {
                    for (field, method) in [(from, 1), (lanes.ai_start, 0)] {
                        out.rpcs.push(HostRpc::GameMode(content.field_call(
                            world,
                            game_mode,
                            field,
                            method,
                            Some(ai),
                        )?));
                    }
                }
                // The burnout or ready state's own logic goes (E1285
                // 4125.437 and outlaw-drag 001 1087.283: the ready logic
                // only). The calls above go in this frame, as in those two;
                // outlaw-medium-long and robyn 003 send them one frame later
                // (not traced, `drag_human_ready`).
                let mut gone = Vec::new();
                for logic in [Logic::WaitBurnout, Logic::HumanReady] {
                    gone.extend(race.logics.remove(&logic));
                }
                players.remove_entities(&gone)?;
                out.deleted.extend(gone);
                // The check logics come with the start-countdown state when
                // the human starts from a burnout state that had deleted
                // them (zone 2's): their adapter lists it (#63). The order
                // after the minigame is inferred from the ready row's.
                let mut logics = vec![(Logic::InPlaceRpm, lanes.rpm_logic)];
                if lanes.check_states.contains(&lanes.human_start)
                    && !race.logics.contains_key(&Logic::CheckLocal)
                {
                    logics.extend([
                        (Logic::CheckLocal, 0),
                        (Logic::Fpp, 0),
                        (Logic::FailedStart, 0),
                    ]);
                }
                self.drag_logics(content, players, race, participant, &logics, out)?;
                tracing::info!(participant, "owned drag start countdown states entered");
                follow = Some((now_ms + COUNTDOWN_DELAY_MS, Step::DragCountdown));
            }
            Step::DragCountdown => {
                let gone: Vec<u16> = race.logics.remove(&Logic::InPlaceRpm).into_iter().collect();
                self.drag_logics(
                    content,
                    players,
                    race,
                    participant,
                    &[(Logic::ForceManual, 0), (Logic::PerfectLaunch, 0)],
                    out,
                )?;
                return self.event_countdown_frame(
                    content,
                    players,
                    state,
                    participant,
                    gone,
                    now_ms,
                    now,
                    out,
                );
            }
            _ => return Ok(()),
        }
        sort_deleted(out, mark);
        if let Some((at, step)) = follow {
            state.steps.push_back((at, participant, step));
        }
        Ok(())
    }

    /// `waitforburnout`'s transition #73: the human's burnout and ready
    /// calls, the burnout logic deleted and the ready logic created, with the
    /// check logics again when the burnout state had deleted them (E1285
    /// 4117.137: #1836 ready, #1837-#1839 check, view and false-start
    /// logics, #1829 deleted, s143 m1 and s134 m0 in that frame; robyn 003
    /// zone 1 2550.528: the ready logic only, s95 m1 and s114 m0 in that
    /// frame). outlaw-drag 001 (1071.885) and outlaw-medium-long (1538.906)
    /// create and delete the same in their ready row but send s143 m1 and
    /// s134 m0 later: two frames later in outlaw-drag 001 (1072.084, with the
    /// host logic fire on the new check logic), one in outlaw-medium-long
    /// (1539.005). The start row splits too, in a different pair of
    /// captures: outlaw-medium-long (1544.203 -> 1544.304) and robyn 003
    /// (2557.029 -> 2557.129) send its calls one frame after its creations,
    /// E1285 (4125.437) and outlaw-drag 001 (1087.283) in that frame. Per
    /// capture: outlaw-medium-long trails in both rows, E1285 in neither,
    /// outlaw-drag 001 in the ready row only and robyn 003 in the start row
    /// only. So the trailing is not a property of one row, and the captures
    /// do not split into a trailing and a non-trailing set; why the calls
    /// trail is not traced. The server sends each row's calls in its
    /// creation frame.
    #[allow(clippy::too_many_arguments)]
    fn drag_human_ready(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        race: &mut Race,
        participant: u16,
        zone: usize,
        lanes: &event_logic::DragLanes,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let world = players.objects();
        for (field, method) in [(lanes.human_burnout[zone], 1), (lanes.human_ready[zone], 0)] {
            out.rpcs.push(HostRpc::GameMode(content.field_call(
                world,
                race.game_mode,
                field,
                method,
                Some(participant),
            )?));
        }
        let gone: Vec<u16> = race
            .logics
            .remove(&Logic::WaitBurnout)
            .into_iter()
            .collect();
        players.remove_entities(&gone)?;
        out.deleted.extend(gone);
        let mut logics = vec![(Logic::HumanReady, lanes.ready_logic[zone])];
        if lanes.check_states.contains(&lanes.human_ready[zone])
            && !race.logics.contains_key(&Logic::CheckLocal)
        {
            logics.extend([
                (Logic::CheckLocal, 0),
                (Logic::Fpp, 0),
                (Logic::FailedStart, 0),
            ]);
        }
        self.drag_logics(content, players, race, participant, &logics, out)
    }

    /// A client report on a drag lane filter (`m2` inside, `m3` outside;
    /// official `s126`/`s127` `m2 a103`).
    pub(super) fn event_drag_lane(
        &self,
        content: &event_logic::Content,
        state: &mut State,
        participant: u16,
        filter: usize,
        inside: bool,
        now_ms: u64,
    ) -> Result<(), replication::Error> {
        let lanes = &drag(content)?.lanes;
        let Some(zone) = lanes.filters.iter().position(|&f| f == filter) else {
            return Ok(());
        };
        let Some(run) = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .filter(|r| r.phase == Phase::PreRace)
            .and_then(|r| r.drag.as_mut())
        else {
            return Ok(());
        };
        run.inside[zone] = inside;
        tracing::info!(participant, zone, inside, "owned drag lane report");
        if inside && run.zone == Some(zone) && run.human == Human::Approach {
            state
                .steps
                .push_back((now_ms, participant, Step::DragApproach));
        }
        Ok(())
    }

    /// The client reported the opponent's zone goal reached.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn event_drag_goal(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        goal: u16,
        now_ms: u64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let states = drag(content)?;
        let lanes = &states.lanes;
        let Some(race) = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .filter(|r| r.phase == Phase::PreRace && r.exit.is_none())
        else {
            return Ok(());
        };
        let game_mode = race.game_mode;
        let Some(run) = race.drag.as_mut() else {
            return Ok(());
        };
        let (Some(zone), Some((ai, key, stage))) = (run.zone, run.opponent.as_mut()) else {
            return Ok(());
        };
        if *stage != (Opponent::Approach { goal }) {
            return Ok(());
        }
        *stage = Opponent::Burnout;
        let (ai, key) = (*ai, *key);
        let goal = event_logic::Content::scripted_goal(&AI_BURNOUT)?;
        ai::append(
            out,
            players.replace_ai_goals(
                HOST_SELECTOR as u8,
                self.persona,
                key,
                ai::goals(vec![goal])?,
                None,
            )?,
        );
        let world = players.objects();
        for (field, method) in [(lanes.ai_goto[1 - zone], 1), (lanes.ai_burnout, 0)] {
            out.rpcs.push(HostRpc::GameMode(content.field_call(
                world,
                game_mode,
                field,
                method,
                Some(ai),
            )?));
        }
        state
            .steps
            .push_back((now_ms + AI_BURNOUT_MS, participant, Step::DragAiBurnoutEnd));
        tracing::info!(participant, ai, "owned drag opponent at its lane; burnout");
        Ok(())
    }

    /// The opponent's zone goal of a running drag pre-race, if `ghost` is it.
    pub(super) fn drag_goal_owner(state: &State, ghost: u16) -> Option<u16> {
        state.entries.iter().find_map(|(&p, e)| {
            let run = e.race.as_ref()?.drag.as_ref()?;
            matches!(run.opponent, Some((_, _, Opponent::Approach { goal })) if goal == ghost)
                .then_some(p)
        })
    }

    fn drag_motion(
        &self,
        players: &Players,
        car: u16,
    ) -> Result<Option<nfs_world::replication::vehicle::chassis::Motion>, replication::Error> {
        if !players.has_reported_pose(car) {
            return Ok(None);
        }
        let physics = players.vehicle_physics(HOST_SELECTOR as u8, self.persona, car)?;
        physics
            .decode([0.; 3])
            .map(Some)
            .map_err(|_| replication::Error::Shape)
    }
    fn drag_position(&self, players: &Players, car: u16) -> Result<[f32; 3], replication::Error> {
        self.drag_motion(players, car)?
            .map(|m| m.position)
            .ok_or(replication::Error::Shape)
    }
    fn drag_speed(&self, players: &Players, car: u16) -> Result<f32, replication::Error> {
        Ok(self.drag_motion(players, car)?.map_or(f32::INFINITY, |m| {
            m.velocity.iter().map(|v| v * v).sum::<f32>().sqrt()
        }))
    }
}
