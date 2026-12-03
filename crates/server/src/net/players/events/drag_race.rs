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
//!   1063.462 -> 1064.084).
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
//!   the official reporter fires for a DNF, a restart or an abandon is not
//!   traced (no official drag ended that way). Then both start-countdown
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
//! The human burnout's completion is not modelled: `waitforburnout`
//! (created on the burnout state) ends when the host's
//! `RaceVehicleBurnoutQuery` on the human's vehicle has accumulated the
//! burnout time, DragRaceTuningParameters BurnoutTime_Base 5.0 plus
//! RandomFloat #80 up to RandomAddition 2.0 (E1285 Float 6.45), with its RPM
//! window from the vehicle physics query's MaxRpm (E1285 I32 7440 and 7840
//! about 7640.0 +- 200.0). Between E1285's `waitforburnout` creation
//! (4110.237) and its completion (4117.137, s143 m1, HumansReady s134,
//! `dragracehumanreadylogic` and the check logics again) the client sent no
//! call for it (only its periodic s49 m1 and the opponent's goal report),
//! but its own vehicle's replicated state carries the burnout (observed,
//! E1285 re-decode with client ghosts and movement on): standing still with
//! full throttle and full brake (control values 8 and 9 = 7, the chassis
//! writer's 4-bit signed throttle and brake, `scoring::donut::Controls`)
//! from 4111.053 to 4116.969, the rear wheel-pair values at 127 and control
//! value 2 (meaning not traced) at 645-768 meanwhile; released by 4117.032,
//! 105 ms before the host's completion row. Whether the host's query reads
//! this replicated state, or the client ends the burnout itself, is not
//! traced, and the query's RPM input is not decoded, so the server does not
//! complete the burnout from the client's reports (official completions
//! 6.9, 7.0, 7.8 and 8.2 s after the creation in E1285, robyn, outlaw-drag
//! 001 and outlaw-medium-long). The human stays in its burnout state until
//! the start, which transition #220 also starts from, and the ready state,
//! its logic, the RPM pair s166/s167 (host
//! IntParticipantPropertyClientNotification #87/#86, about 25 Hz from the
//! burnout state on) and the Booleans s168/s169 (m1 at the burnout entry;
//! meaning not traced) are not sent.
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
//! 200.0, 7640.0, 6.45 and 1432.5, Bool false) and `inplacerpmminigame`'s
//! (E1285 +30,698 ms: I32 6692 and 8587), which the host computes from the
//! car. The lane filter enable's argument is the official one copied bit for
//! bit (a template, [`LANE_ENABLE`]).
use super::*;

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
                    let mut gone = Vec::new();
                    for logic in [
                        Logic::CheckLocal,
                        Logic::Fpp,
                        Logic::FailedStart,
                        Logic::WaitArea,
                    ] {
                        gone.extend(race.logics.remove(&logic));
                    }
                    players.remove_entities(&gone)?;
                    out.deleted.extend(gone);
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
                        "owned drag human in its lane; burnout state"
                    );
                }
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
                if run.human != Human::Burnout {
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
                let gone: Vec<u16> = race
                    .logics
                    .remove(&Logic::WaitBurnout)
                    .into_iter()
                    .collect();
                players.remove_entities(&gone)?;
                out.deleted.extend(gone);
                self.drag_logics(
                    content,
                    players,
                    race,
                    participant,
                    &[(Logic::InPlaceRpm, lanes.rpm_logic)],
                    out,
                )?;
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
