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
//!   multi-deletion host row in the seven drag timelines does (5,193 rows):
//!   the relative order of the intro goal and the logics is the ids'
//!   allocation order, not host logic (E1285 deletes the human's intro goal
//!   first, outlaw-drag 001 the intro #3875 before the goal #3877).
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
//!   `DragRace_Parameters` 0x7536d678 = DragRaceTuningParameters 20.0;
//!   outlaw 002 19.7 s, robyn, amy-hard, outlaw-medium-long and E1285
//!   20.0-20.1 s; the account's first drag, outlaw-drag 001, 30.0 s, not
//!   modelled, below): both start-countdown states and the human's in-place
//!   RPM minigame (transitions #220 and #218, whose sources include the
//!   burnout and arrived states). From here the opponent's pre-race steps
//!   are over: a goal report, burnout end or arrival still pending changes
//!   nothing, and a burnout goal still running stays until the race start
//!   gives the opponent its route goals (no official drag shows an opponent
//!   short of its arrived state at the start; not traced).
//! - 4.0 s later (StopWatch #215, `DragRace_Parameters` 0x7fbe40f2 = 4.0;
//!   all six drags 4.0 s): the countdown frame, with the lane filters
//!   disabled, `forcemanualgb` and `perfectlaunchlogic`.
//!
//! Not modelled (no host model of the logic that decides it): the human
//! burnout's completion and its `dragracehumanreadylogic` (`waitforburnout`
//! reads the vehicle's burnout query and MaxRpm; without it the human stays
//! in its burnout state, which transition #220 also starts from), the RPM
//! pair and Boolean notifications (s166/s167, s168/s169), the start-area
//! sorter queries (s175/s176), the scene lane notification (district02 s36,
//! mapping not extracted for drags 002-004), the first-drag 30 s start delay
//! (FloatHub #57's second input, selected when the participant's
//! `DragRace_Parameters` 0x68528f59 Boolean is false: 'Player hasn't done the
//! tutorial'; who sets that participant property is not traced), the false
//! start (transition #219 into `dragracefailedstartstate`; a human not in its
//! lane at the start leaves as a timed-out DNF instead; an opponent short of
//! its lane is only logged), the `dragraceinstancegamemode` wrapper, the host
//! logic fires on the check and perfect-launch logics, the host's updates of
//! the mode's two synced remaining times (created at 20.0 and 4.0,
//! `Content::game_mode`), the countdown sequence's manager number (official
//! E1285 6, here 0: no other sequence is live by then), and the property
//! values of the logics created here, all created unset: the perfect-launch
//! logic's Float (official E1285 `Some(0)`), `waitforburnout`'s (E1285 +15,498
//! ms: I32 7440 and 7840, Float 200.0, 7640.0, 6.45 and 1432.5, Bool false)
//! and `inplacerpmminigame`'s (E1285 +30,698 ms: I32 6692 and 8587). Those are
//! synced outputs the host computes from the car (`waitforburnout`: the
//! vehicle physics query's MaxRpm, its burnout query and a RandomFloat), which
//! the server does not model. The lane filter enable's argument is the
//! official one copied bit for bit (a template, [`LANE_ENABLE`]). A won drag
//! pays the start area's first-place rewards; a lost one is refused at its
//! finish (no official loss).
use super::*;

/// `selectstartvolume` Delay #10.
pub(super) const SELECT_DELAY_MS: u64 = 400;
/// The start-countdown stopwatch (#214) from the start-area states.
pub(super) const START_DELAY_MS: u64 = event_logic::DRAG_START_DELAY_S as u64 * 1000;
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
        let race = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .ok_or(replication::Error::Shape)?;
        let game_mode = race.game_mode;
        // The human's and the opponent's intro goals, the intro-frame logics,
        // the restart and leave logics and the intro (outlaw 001 #3877 and
        // #3880 the goals), in ascending ghost id.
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
            .push_back((now_ms + START_DELAY_MS, participant, Step::DragStart));
        tracing::info!(participant, game_mode, deleted = ?gone, "owned drag intro done; start areas entered");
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
                    // Transition #219 would put the human in the false-start
                    // state; that state is not modelled (see the module).
                    tracing::warn!(
                        participant,
                        stage = ?run.human,
                        "owned drag start with the human outside its lane; false start not modelled, timed-out exit"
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
