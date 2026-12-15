// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Owned race event lifecycle for this connection's participants (E994–E996), in
//! the official host's order for a solo participant:
//! - free roam: eligibility and mission notifications set, the start volume
//!   subscribed (removed again when the participant leaves free roam);
//! - start volume entered: the start-area logics and the external-set filters of
//!   this area and the linked variant area; left: deleted (the filters also during
//!   a race, the logics only outside one);
//! - PageDown (client event on the start prompt): the game mode, its first logics
//!   and the intro sequence, and the in-event flags (E997); free-roam scoring is
//!   suspended; the scene and Events logics, the launcher's game-mode call, the
//!   checkpoint enables and the intro's AI goals on the participant's Actor follow;
//!   two frames later the game mode's start fire on its telemetry logic (E1288);
//! - intro played: Stop, completion; the countdown frame (E1288): the Actor's
//!   release from its goals, the countdown sequence created stopping, the race
//!   logics, the route goal and pacing group, the countdown state with the
//!   start time; one frame later, without waiting for the client's countdown
//!   completion (which only deletes the countdown): the waypoints state,
//!   positions, the DNF deadline and the car;
//! - each checkpoint in route order: progress and a new DNF deadline; the last one
//!   finishes the race: results logics, the outro sequence and the durable rewards;
//! - outro played, or its authored 30 s server delay passed (E1288): Stop,
//!   completion; the committed speed-wall progress, free-roam scoring
//!   resumes, the cooldown logic; then the final states with the in-event flags cleared; the
//!   client's leave then deletes the game mode and disables the checkpoints;
//! - restart, leave or a passed DNF deadline: the DNF-triggered exit, the same leave.
//!
//! Calls on a newly created object follow one host frame later; calls on objects
//! about to be deleted precede their deletion in one frame. Times are f64 seconds
//! on the host replication clock, which the client's own reports share here.
use super::*;
use crate::event_logic::catalog::Catalog;
use crate::event_logic::{self, Finish, Owner, State as Gm, request as names};
use nfs_protocol::world::{
    BitSpan,
    rpc::{Envelope, Limits, RouteProfile, Serial},
};
use nfs_services::speedwall::Layout as WallLayout;
use nfs_world::{
    game_mode::{Arguments, Crossing, Leave},
    logic::Message,
    participants::{Endpoint, HostRpc},
    sequences::{Completed, Stop},
    world_activation,
};

mod ai;
mod diagnostics;
pub(super) mod discovery;
mod drag_race;
use nfs_diagnostics::Diagnostic as _;
mod drift;
mod finish;
mod instance_mode;
mod packing;
mod reporting;
mod restart;
mod speedwall;
mod teardown;
mod time_attack;
pub(super) mod touge;

/// Client logic events on entity 1 of the named object (E995).
const START: u32 = 12_645_288;
const INTRO_READY: u32 = event_logic::RACE_INTRO_READY;
const DRIFT_INTRO_READY: u32 = event_logic::DRIFT_INTRO_READY;
const DRAG_INTRO_READY: u32 = event_logic::DRAG_INTRO_READY;
const OUTRO_READY: u32 = 5_775_918;
pub(super) const RESTART: u32 = 2_481_527;
pub(super) const LEAVE: u32 = 17_642_391;
/// One host frame between a creation and the calls on its objects (E994: 100 ms).
const FOLLOW_MS: u64 = 100;
/// Finish calls follow the results creations by two frames (E994: 206 ms).
const FINISH_FOLLOW_MS: u64 = 200;
/// The countdown's start lies this far after its call (E994: 0.265 s; inferred as
/// the official host's lead, not traced to a content value).
const COUNTDOWN_LEAD_S: f64 = 0.265;
/// When a timed event (`Family::ends_on_timer`) ends, from its race start
/// and authored EventTime (world seconds). A drift contest's Waypoints state
/// lasts the EventTime from the start (official 029). A time attack's timer
/// runs from its countdown frame, where its result tracking is created: the
/// official result analysis follows that creation by 180.006 s (flow 9 rows
/// 75383 -> 85283, EventTime 180 s), not 180 s plus the countdown lead.
fn timer_due(family: event_logic::Family, start: f64, event_time: f32) -> f64 {
    let from = if family == event_logic::Family::TimeAttack {
        start - COUNTDOWN_LEAD_S
    } else {
        start
    };
    from + f64::from(event_time)
}
/// The game mode's start fire on its telemetry logic follows the launcher's
/// call and the opponents' joins by two host frames (E1288: +0.2 s after the
/// later of the two in the median official start, and +0.199/+0.200 s after
/// the launcher in both 0-opponent time trials).
const TELEMETRY_START_MS: u64 = 2 * FOLLOW_MS;
/// Delete the countdown without the client's completion after this long
/// (local policy; E1288: every official completion of a stopping countdown
/// came 19-60 ms after its creation, 219 ms with a host Stop).
const COUNTDOWN_COMPLETE_FALLBACK_MS: u64 = 2_000;
/// The cooldown logic's lifetime (E994: deleted 9,999 ms and 9,993 ms after creation).
const COOLDOWN_MS: u64 = 10_000;
/// Stop the intro without the client's ready event after this long (local policy;
/// E994's intros played for about 13 s).
const INTRO_FALLBACK_MS: u64 = 30_000;
/// Stop the outro without the client's ready event after this long: the
/// installed `gameplay/sequences/wanderoutro` server Delay #49 (30.0 s,
/// Realm_Server, started by the sequence's start event 216863469) drives the
/// same sequence input (2089401213) as the client EventSync #53 that sends the
/// ready event (E1288). Official humans reported ready 9.2-20.1 s after the
/// outro's creation; the AI outros, which have no client, ended 30.0-30.1 s
/// after theirs.
const OUTRO_FALLBACK_MS: u64 = 30_000;
/// End the outro without the client's completion this long after its Stop
/// (local policy; E1288: every official completion followed the Stop by
/// 15-28 ms, 7 of 7 finishes).
const OUTRO_COMPLETION_MS: u64 = 2_000;
/// Delays of the in-event flags after the call that sets or clears the first ones,
/// in request order (E997: Collectibles 0.6 s and Activities 0.9 s after Events and
/// UI in every official attempt; observed host timing, not traced to content).
const FLAG_DELAYS_MS: [u64; 5] = [0, 0, 0, 600, 900];
pub(super) const MAX_INPUTS: usize = 64;
const MAX_STEPS: usize = 64;
const MAX_ENTRIES: usize = 16;
const START_VOLUME_TOKEN: u32 = 0;

#[derive(Clone, Debug)]
pub(in crate::net) enum Input {
    Logic(Message),
    Rpc(Vec<u8>, usize),
    MapTravel {
        participant: u16,
        car: u16,
        site: nfs_content::events::discovery::Endpoint,
        destination: nfs_content::events::restart::Destination,
    },
    /// The participant's busted pursuit has ended and its mode is deleted
    /// (`net::players::pursuits`): the event it races in ends through the
    /// leave path with no result ([`PlayerListener::event_busted`]).
    Busted {
        participant: u16,
    },
}

/// A racer whose event's result came while a pursuit of it was live: its
/// cooldown logic and the event's `participantingamemodelogic` wait for the
/// pursuit's end row.
///
/// Proposal: `specs/proposals/event-pursuit-instance-game-mode.md`
/// PUR-REL-001 (not approved). OBSERVED, two official recordings, seven
/// rows (mro-easy 158855; outlaw-medium-long 11200, 25508, 43117, 100311,
/// 130656, 147551): with a pursuit of the racer still live at the event's
/// result, one later host row creates the racer's
/// `participantincooldownlogic` and deletes both the event's
/// `participantingamemodelogic` and the pursuit's `illegalactivityplb`;
/// 11 pursuits that ended mid-event deleted only their plb. INFERRED (the
/// client's trigger is not traced): ours releases in the frame of our end
/// row's plb deletion, the official "same row" form (4 of 7 rows). Drags
/// are left as they are (no official pursued drag finish); a bust inside
/// an event is its own path (`event_busted`).
#[derive(Clone, Debug)]
struct Held {
    /// The event whose content creates the cooldown logic.
    event_id: u32,
    /// The event's `participantingamemodelogic` (`Race::scene`).
    presence: Vec<u16>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Intro,
    /// A drag's lane choice, approaches and start states (`drag_race`).
    PreRace,
    Countdown,
    Racing,
    Outro,
}
/// Which part of the event step a pass runs: all of it, or only the busts
/// the pursuit pass queued after it (`advance_event_busts`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Pass {
    Full,
    Busts,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum Exit {
    Completed,
    Restart,
    Abandon,
    TimedOut,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Logic {
    Sound,
    Intro,
    Telemetry,
    Restart,
    Leave,
    ResultTracking,
    OngoingScore,
    AddSet(usize),
    DrivingStyle,
    Awards,
    Outro,
    /// The drift families' score logic.
    Score,
    /// The touge's holding state logic, from the human's line crossing to
    /// the holding timer's end.
    Holding,
    /// The drag mode's own logics (`drag_race`).
    CheckLocal,
    Fpp,
    FailedStart,
    ForceManual,
    PerfectLaunch,
    SelectStart,
    WaitArea,
    WaitBurnout,
    HumanReady,
    InPlaceRpm,
}
/// A drag-only logic's blueprint.
fn drag(family: event_logic::Family, name: &'static str) -> Option<&'static str> {
    (family == event_logic::Family::Drag).then_some(name)
}
impl Logic {
    /// The blueprint this family creates for the logic, or None when the
    /// family authors no such logic (E1284 per-family creations).
    fn name(self, family: event_logic::Family) -> Option<(&'static str, usize)> {
        Some(match self {
            Self::Sound => (family.sound()?, 0),
            Self::Intro => (names::INTRO, 0),
            Self::Telemetry => (names::TELEMETRY, 0),
            Self::Restart => (names::RESTART, 0),
            Self::Leave => (names::LEAVE, 0),
            Self::ResultTracking => (family.result_tracking()?, 0),
            Self::OngoingScore => (family.ongoing_score().then_some(names::ONGOING_SCORE)?, 0),
            Self::AddSet(n) => (names::ADD_SET, n),
            Self::DrivingStyle => (names::DRIVING_STYLE, 0),
            Self::Awards => (names::AWARDS, 0),
            Self::Outro => (family.results_logic(), 0),
            Self::Score => (family.score_logic()?, 0),
            Self::Holding => (family.holds_at_line().then_some(names::TOUGE_HOLDING)?, 0),
            Self::CheckLocal => (drag(family, "gameplay/dragracechecklocalplayerplb")?, 0),
            Self::Fpp => (drag(family, "gameplay/fpptoippconverterlogic")?, 0),
            Self::FailedStart => (
                drag(family, "gameplay/gamemodes/dragracefailedstartmessages")?,
                0,
            ),
            Self::ForceManual => (drag(family, "forcemanualgb")?, 0),
            Self::PerfectLaunch => (drag(family, "perfectlaunchlogic")?, 0),
            Self::SelectStart => (drag(family, "gameplay/selectstartvolume")?, 0),
            Self::WaitArea => (
                drag(family, "levels/genesis01/waitparticipanttostartarea")?,
                0,
            ),
            Self::WaitBurnout => (drag(family, "gameplay/waitforburnout")?, 0),
            Self::HumanReady => (drag(family, "dragracehumanreadylogic")?, 0),
            Self::InPlaceRpm => (drag(family, "levels/genesis01/inplacerpmminigame")?, 0),
        })
    }
    /// The listed logics this family creates, in order.
    fn present(family: event_logic::Family, logics: &[Logic]) -> Vec<Logic> {
        logics
            .iter()
            .copied()
            .filter(|l| l.name(family).is_some())
            .collect()
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Sequence {
    Intro,
    Countdown,
    Outro,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Step {
    /// Scene, Events and game-mode logics after the game mode; the launcher's
    /// game-mode call and the checkpoint enables.
    Started,
    /// The game mode's start fire on its telemetry logic, once per game mode.
    TelemetryStart,
    /// The race begins one host frame after the countdown frame, whether or
    /// not the client completed the countdown: the waypoints state, the
    /// positions, the DNF deadline and the car.
    Racing,
    /// A countdown created running (an authored `CountdownTime` above 0; no
    /// installed event) is stopped at its deadline.
    CountdownStop {
        ghost: u16,
    },
    /// The countdown is deleted without the client's completion after this long.
    CountdownFallback {
        ghost: u16,
    },
    /// Finish calls after the results creations.
    Finished,
    /// Final-state calls after the outro.
    Ending,
    /// Exit calls after a restart or leave choice.
    Exiting,
    /// The intro's Stop when the client never reported it played.
    IntroFallback,
    /// The outro's Stop at the end of its authored server delay when the
    /// client never reported the results screen done.
    OutroFallback {
        sequence: u16,
    },
    /// The outro ends as if completed when the client's completion does not
    /// follow its Stop.
    OutroCompletionDeadline {
        sequence: u16,
    },
    /// The intro's timeline moves the driver to the second scripted input
    /// state.
    IntroSwitch,
    /// The opponents' spawn calls and intro goals, one host frame after the
    /// driver's (`ai::event_ai_intro`). `start` is the race's start token
    /// (`Race::start_token`): a step of an earlier start of the participant
    /// (before a Restart) never touches a later race's grid.
    OpponentIntro {
        start: u64,
    },
    /// The opponents' own switch to the second scripted input state, from
    /// their own first goal (`ai::event_ai_intro_switch`), for the race of
    /// the same start token.
    OpponentIntroSwitch {
        start: u64,
    },
    /// The drag pre-race's host steps (`drag_race`).
    DragLane,
    DragApproach,
    DragAiBurnoutEnd,
    /// The human burnout query's ticks and its Delay #34 (`drag_race`).
    DragBurnout,
    DragStart,
    DragCountdown,
    /// A delayed in-event flag call (method 0 sets, 1 clears).
    Flag {
        event: u32,
        method: u32,
        index: usize,
    },
}

#[derive(Clone, Debug)]
struct Race {
    event_id: u32,
    game_mode: u16,
    car: u16,
    phase: Phase,
    logics: BTreeMap<Logic, u16>,
    /// Events-scene logics owned by the held game mode.
    scene: Vec<u16>,
    /// The Started step ran (a drag's events-scene logics exist from the
    /// mode's allocation on, `event_start`).
    started: bool,
    sequence: Option<(Sequence, u16, bool)>,
    start: Option<f64>,
    next: usize,
    lap: u8,
    progress: Option<nfs_world::race_progress::Race>,
    deadline: Option<f64>,
    finish: Option<Finish>,
    /// Finish values are frozen at the crossing even if recovery still owns
    /// the participant's camera. Publication waits for that owner to release it.
    pending_outro: Option<finish::Presentation>,
    speedwall: Option<nfs_world::speedwall::Progress>,
    credit_batch: Option<u64>,
    credit_committed: bool,
    /// Attributed at finish and completed by the durable result request.
    story: Option<super::scoring::StoryResult>,
    /// The world tick on which an opening sprint's paid winning result was
    /// handed to the story worker: its outro's Stop when the credit had
    /// committed by then, else the outro's end (`submit_opening_result`).
    result_submitted_ms: Option<u64>,
    /// The world tick on which an opening sprint's paid winning outro ended
    /// (the cooldown's creation). Its result is announced from then on and
    /// the successor's authored delay is timed from it.
    outro_story_ms: Option<u64>,
    reporting_started: bool,
    exit: Option<Exit>,
    /// The exit was a bust inside the event (`event_busted`).
    busted: bool,
    awaiting_leave: bool,
    /// The intro's or outro's AI goals on the participant's Actor, while it
    /// holds them.
    goals: Vec<u16>,
    /// Whether the in-event flags are set.
    flags: bool,
    ai: Option<ai::Grid>,
    /// A drift contest's top-three standings, from the score logic's creation.
    standings: Option<drift::Standings>,
    /// A touge's holding state, from the first line crossing on.
    holding: Option<touge::Holding>,
    /// A time attack's lap clocks (`time_attack`).
    laps: time_attack::Laps,
    /// A time attack's live best-lap board on its result tracking, from the
    /// tracking's creation (`time_attack::LapBoard`).
    board: Option<time_attack::LapBoard>,
    /// A time attack's split clock for the local player's HUD on its result
    /// tracking, from the tracking's creation (`time_attack::Splits`).
    splits: Option<time_attack::Splits>,
    /// Whether the game mode's start fire went to its telemetry logic.
    telemetry_started: bool,
    /// The human's route goal and the pacing group, with the opponents'
    /// routes when the event has a grid; from the countdown frame on.
    route: Option<crate::event_ai::Commands>,
    /// When the pacing group is refreshed next (world ms).
    next_pacing: u64,
    /// A drag's pre-race, from the intro's end.
    drag: Option<drag_race::Run>,
    /// The result objective's completion fires, held from the story commit
    /// to the Ending pass that releases the root (`hold_completion_fires`).
    held_fires: Vec<HostRpc>,
    /// This start's token, unique in the session (`State::starts`); steps
    /// scheduled for this race carry it.
    start_token: u64,
    /// The highest speed (m/s, the length of the decoded chassis velocity
    /// of the newest report received by each world tick) while racing: past
    /// the countdown, before the finish. A story objective's speed gate
    /// reads it at the finish (installed build02 #103, `STY-B02-008`).
    top_speed: Option<f32>,
}
#[derive(Clone, Debug, Default)]
struct Entry {
    areas: BTreeMap<u32, Area>,
    race: Option<Race>,
    /// Starting and telemetry children of each event's selected participant
    /// set. Selection replaces that event's set; leaving its mode does not.
    /// Keys come from the bounded event catalog, independently per participant.
    selected_children: BTreeMap<u32, [u16; 2]>,
    /// Retain the selection for delayed flag calls after race deletion.
    selected: Option<u32>,
    /// Whether a map-trip departure kept start areas here. Only such an
    /// entry is reconciled again while its participant is out of free roam.
    retained: bool,
}
#[derive(Clone, Debug, Default)]
struct Area {
    inside: bool,
    area: Vec<u16>,
    filters: Vec<u16>,
}

#[derive(Clone, Debug, Default)]
pub(in crate::net) struct State {
    active: BTreeSet<u16>,
    /// Eligibility belongs to each start area, even when several events share
    /// a scene. Map visibility alone does not initialize all its UI outputs.
    eligible: BTreeSet<(u16, u32)>,
    entries: BTreeMap<u16, Entry>,
    /// Each participant's event pursuit instance game modes (`instance_mode`).
    instances: instance_mode::Instances,
    /// Participants a test holds as pursued for the instance modes' pursuit
    /// state (a live pursuit session needs the whole pursuit lane).
    #[cfg(test)]
    instance_pursued: BTreeSet<u16>,
    pub(in crate::net) inputs: VecDeque<Input>,
    steps: VecDeque<(u64, u16, Step)>,
    /// Event starts of this session, the last start token given
    /// (`Race::start_token`).
    starts: u64,
    cooldowns: VecDeque<(u64, u16)>,
    /// Releases held for a live pursuit ([`Held`]), by participant.
    held: BTreeMap<u16, Held>,
    /// Participants a test holds as pursued for the held release (a live
    /// pursuit session needs the whole pursuit lane).
    #[cfg(test)]
    pursued: BTreeSet<u16>,
    /// Completions of this session, the event half of the credit batch IDs.
    completed: u64,
    pub(in crate::net::players) ai_cursor: crate::event_ai::Cursor,
    pub(super) failed: bool,
    pub(super) intro_fallbacks: usize,
    restarts: BTreeMap<u16, restart::Instance>,
    /// Participants back in free roam from a restart's relocation whose
    /// free-roam presentation has not gone out yet. They stay subscribed, and
    /// keep the launch's selected set, until it has. Only participants in
    /// free roam stay listed, so the session's participant bound holds.
    resumed: BTreeSet<u16>,
    /// Next authored location in this session's event restart grid.
    restart_cursor: BTreeMap<u32, usize>,
    /// Left events whose AI racers are still in the world (`teardown`).
    teardowns: Vec<teardown::Teardown>,
}

impl State {
    /// The next completion ordinal of this session. Free-roam activity
    /// credits take theirs from the same count, so an activity's credit
    /// batch never repeats an event's (`batch_base | 1 << 19 | ordinal`).
    pub(super) fn next_completion(&mut self) -> Result<u64, replication::Error> {
        self.completed = self
            .completed
            .checked_add(1)
            .filter(|n| *n < 1 << 19)
            .ok_or(replication::Error::Bound)?;
        Ok(self.completed)
    }
    /// Mode-category properties end with the host release, not deletion after
    /// the client's leave acknowledgement. Unknown content is not an empty set.
    pub(super) fn matches_held_mode(
        &self,
        participant: u16,
        catalog: Option<&Catalog>,
        categories: &BTreeSet<u32>,
        all: bool,
    ) -> Option<bool> {
        let Some(race) = self.entries.get(&participant).and_then(|e| e.race.as_ref()) else {
            return Some(false);
        };
        if !race.flags {
            return Some(false);
        }
        let held = &catalog?.get(race.event_id)?.event().categories;
        Some(if all {
            categories.is_subset(held)
        } else {
            !categories.is_disjoint(held)
        })
    }
    /// The event whose game mode holds the participant, from the mode's
    /// creation until its teardown (the pursuit instance's range and
    /// patrols, `net::players::pursuits`).
    pub(super) fn game_mode_event(&self, participant: u16) -> Option<(u16, u32)> {
        let race = self.entries.get(&participant)?.race.as_ref()?;
        Some((race.game_mode, race.event_id))
    }

    /// A participant admitted to a running mode keeps its course clear until
    /// the mode has ended, through its results sequence and the root's
    /// release: until the client's leave deletes the mode, and at a Restart
    /// until the relocation has left free roam (`restart::Instance::course`).
    ///
    /// OBSERVED, official E994 run 02, three ends of one course (roadblock
    /// states on the district's Cops scene 296, value 1, selectors 26, 29,
    /// 32, 41, 72, 106, 145, 155): no state between the root's release and
    /// the mode's deletion in any of them. Restart: root's release row 7021,
    /// deletion row 7025, the eight states in rows 7066 and 7070 after the
    /// free-roam Leave (STARTUP selector 1 method 1, Gameplay selector 45
    /// method 4) and before Gameplay selector 18 method 1. Abandon: release
    /// row 10026, deletion row 10031, the states in rows 10085 and 10091.
    /// Finish: release row 23617, deletion row 23623, the states in row
    /// 27031 with the route's checkpoint disables. Ours: at a Restart the
    /// release follows the STARTUP Leave and precedes the Gameplay call
    /// (the world activation pass runs after the pursuit pass); a finished
    /// or abandoned course is released at the leave. Both differences are
    /// open in proposal `restart-mode-deletion-follows-the-leave.md`. The
    /// Leave anchor is INFERRED from the Restart's rows alone: the abandon's
    /// rows have no Leave and fit only a release with the mode's deferred
    /// teardown (the proposal's two readings; the second is not built).
    /// Hold an event result's completion fires until the race's Ending pass
    /// has queued its last call (the root's release); returns the fires that
    /// go now: all of them when no race of `participant` still has that pass
    /// to run. Queued ahead of the Ending pass, the fires pushed the mode's
    /// `s0 m1` out of the time trial's result row (round 33 regression:
    /// won-time-trial-020-nar 227.850 against the result row 227.800).
    /// OBSERVED, official mro-easy: `s0 m1` closes the result row
    /// (3,041.280 s; 801.651 s) and the fires `[6]`, `[39]` on bus 141 go one
    /// row later (3,041.381 s).
    pub(in crate::net::players) fn hold_completion_fires(
        &mut self,
        participant: u16,
        fires: Vec<HostRpc>,
    ) -> Vec<HostRpc> {
        match self
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
        {
            Some(race) if !race.awaiting_leave && !fires.is_empty() => {
                race.held_fires.extend(fires);
                Vec::new()
            }
            _ => fires,
        }
    }
    pub(super) fn roadblock_course(&self, participant: u16) -> Option<(u16, u32)> {
        if let Some(race) = self.entries.get(&participant).and_then(|e| e.race.as_ref()) {
            return race.started.then_some((race.game_mode, race.event_id));
        }
        let restart = self.restarts.get(&participant)?;
        Some((restart.course?, restart.event_id?))
    }
    /// The live cooldown logics' ghosts.
    #[cfg(test)]
    pub(super) fn cooldown_ghosts(&self) -> impl Iterator<Item = u16> + '_ {
        self.cooldowns.iter().map(|(_, ghost)| *ghost)
    }
    /// Whether the participant's release waits for its pursuit's end row
    /// ([`Held`]; `net::players::pursuits` releases it, [`State::release_held`]).
    pub(super) fn holds_release(&self, participant: u16) -> bool {
        self.held.contains_key(&participant)
    }
    /// Racing in its event: past the countdown and before its own finish
    /// (the pursuit plb's Racing input, `net::players::pursuits`).
    pub(super) fn racing_in_event(&self, participant: u16) -> bool {
        self.entries
            .get(&participant)
            .and_then(|e| e.race.as_ref())
            .is_some_and(|race| {
                race.phase == Phase::Racing && race.finish.is_none() && race.exit.is_none()
            })
    }
    /// The race commands that still belong to this driver when police take control.
    pub(super) fn race_driving_orders(
        &mut self,
        participant: u16,
    ) -> Option<&mut crate::event_ai::Commands> {
        let race = self.entries.get_mut(&participant)?.race.as_mut()?;
        if race.phase != Phase::Racing || race.finish.is_some() || race.exit.is_some() {
            return None;
        }
        race.route.as_mut()
    }

    /// The native crash transition excludes participants with an active
    /// sequence. Keep event presentation and relocation protected through their
    /// handoffs too, until this participant is driving again.
    pub(super) fn crash_allowed(&self, participant: u16) -> bool {
        !self.restarts.contains_key(&participant)
            && self
                .entries
                .get(&participant)
                .and_then(|e| e.race.as_ref())
                .is_none_or(|race| {
                    !self.failed
                        && race.phase == Phase::Racing
                        && race.sequence.is_none()
                        && race.finish.is_none()
                        && race.exit.is_none()
                })
    }

    /// From the Restart choice until the participant is back in free roam.
    pub(super) fn restarting(&self, participant: u16) -> bool {
        self.restarts
            .get(&participant)
            .is_some_and(|r| r.event_id.is_some())
            || self
                .entries
                .get(&participant)
                .and_then(|e| e.race.as_ref())
                .is_some_and(|race| race.exit == Some(Exit::Restart))
    }

    pub(super) fn event_id(&self, participant: u16) -> Option<u32> {
        if let Some(relocation) = self.restarts.get(&participant) {
            return relocation.event_id;
        }
        self.entries
            .get(&participant)
            .and_then(|e| e.race.as_ref().map(|r| r.event_id).or(e.selected))
    }

    pub(super) fn discard_relocation_choices(&mut self, participant: u16) {
        let restart = self.restart_logic(participant);
        self.inputs.retain(|input| match input {
            Input::MapTravel {
                participant: owner, ..
            } => *owner != participant,
            Input::Logic(Message::Reached {
                event: RESTART,
                target,
                ..
            }) => Some(target.ghost) != restart || target.entity != 1,
            _ => true,
        });
    }

    pub(super) fn restart_logic(&self, participant: u16) -> Option<u16> {
        self.entries
            .get(&participant)?
            .race
            .as_ref()?
            .logics
            .get(&Logic::Restart)
            .copied()
    }

    pub(super) fn map_travel_allowed(&self, participant: u16) -> bool {
        !self.failed
            && !self.restarts.contains_key(&participant)
            && self
                .entries
                .get(&participant)
                .is_none_or(|e| e.race.is_none())
    }
    fn content<'a>(
        &self,
        catalog: &'a Catalog,
        participant: u16,
    ) -> Result<&'a event_logic::Content, replication::Error> {
        catalog
            .get(
                self.event_id(participant)
                    .ok_or(replication::Error::UnknownObject)?,
            )
            .ok_or(replication::Error::UnknownObject)
    }
    pub(super) fn recovery_key(
        &self,
        participant: u16,
        vehicle: u16,
    ) -> Option<nfs_world::crash::route::Key> {
        if self.failed {
            return None;
        }
        let race = self.entries.get(&participant)?.race.as_ref()?;
        if race.phase != Phase::Racing
            || race.exit.is_some()
            || race.finish.is_some()
            || race.car != vehicle
        {
            return None;
        }
        let (next, lap) = if let Some(progress) = &race.progress {
            let p = progress.participant(participant)?;
            if p.finished.is_some() || p.withdrawn {
                return None;
            }
            (p.next, p.lap)
        } else {
            (race.next, race.lap)
        };
        Some(nfs_world::crash::route::Key {
            game_mode: race.game_mode,
            next: next.try_into().ok()?,
            lap,
        })
    }
}

/// One frame's event output.
#[derive(Default)]
struct Out {
    checkpoints: Vec<diagnostics::Checkpoint>,
    rival_timeouts: Vec<diagnostics::RivalTimedOut>,
    finished: Vec<diagnostics::Finished>,
    retired: Vec<diagnostics::Retired>,
    records: Vec<replication::Record>,
    deleted: Vec<u16>,
    /// Deleted one host frame after the pass's section, ahead of the pass's
    /// calls (a Restart choice's cars and AI participants, `restart`).
    next_frame: Vec<u16>,
    /// Created in that frame (a drag's events-scene logics, allocated with
    /// its mode, `event_start`).
    next_frame_records: Vec<replication::Record>,
    /// Score logics retired by an outro in this event pass.
    finished_scores: Vec<u16>,
    rpcs: Vec<HostRpc>,
    /// The first of `rpcs` that follows the pass's sections, with every call
    /// after it: it leaves in the frame of the pass's last section or later,
    /// never ahead of it, even when it names none of their objects (the
    /// countdown frame's calls, `event_intro_done`).
    follow_from: Option<usize>,
    entries: Vec<(Section, Vec<HostRpc>)>,
    messages: Vec<nfs_world::content::Message>,
    registrations: Option<crate::vehicle_content::registrations::Registry>,
    rivals: Option<crate::rival_content::population::Population>,
    /// Ambient traffic staged by this pass (a Restart choice clears it).
    traffic: Option<crate::traffic_content::population::Population>,
    teleports: Vec<nfs_world::teleport::Command>,
    /// Participants whose unsent teleports are withdrawn (a relocation
    /// that ended without its client).
    withdrawn_teleports: Vec<u16>,
    /// Calls that follow a teleport of this pass (`TeleportCalls`).
    teleport_calls: Vec<super::TeleportCalls>,
    speedwalls: Vec<nfs_world::speedwall::Progress>,
    /// Outro-end sections that carry a Speedwall progress, the progress
    /// handed over with the section (`flush_owned`).
    result_sections: Vec<(Section, nfs_world::speedwall::Progress)>,
    story: Vec<crate::net::items::story::Request>,
    /// Participants whose Restart was chosen in this pass.
    restarted: Vec<u16>,
    /// Participants whose race logics this pass created (the countdown
    /// frame): a previous event's retired driving-style totals are dropped
    /// with the commit, so they can never be presented for this race.
    raced: Vec<u16>,
    /// Map notification changes this pass sent itself, beside their events'
    /// start-volume calls (`event_reconcile_areas`); the map takes them as
    /// published with the commit.
    discovery: Vec<(nfs_content::events::discovery::Endpoint, bool)>,
    /// Results reported in this pass: the participant and its mode's
    /// categories (tutorials a reported result completes, `tutorials`).
    reported: Vec<(u16, BTreeSet<u32>)>,
    /// Chapter counters the results reported in this pass increment
    /// (`active_invitations::counter_fork`).
    counted: Vec<super::active_invitations::counter_fork::Step>,
    /// Fork branches the results reported in this pass record
    /// (`active_invitations::result_fork`).
    forked: Vec<super::active_invitations::result_fork::Step>,
    // Clone only when a presentation lifecycle changes; commit with the world
    // and output queues so a rejected batch cannot lose or duplicate roles.
    logic_ghosts: Option<BTreeMap<u16, BTreeMap<u16, u16>>>,
}

/// The selector of an event's map notification on its scene: the
/// notification of its roster entry that is not one of the event's own
/// (its eligibility notifications, `area_notifications` and
/// `scene_notifications`). READ, the installed content: every one of the 77
/// prepared narrative pairs has exactly one for each variant, the ordinary
/// variant's K and the narrative variant's K+1.
fn map_notification(
    catalog: &Catalog,
    world: &replication::state::World,
    content: &event_logic::Content,
) -> Option<u16> {
    let event = content.event();
    catalog
        .notifications(content.record_id())
        .iter()
        .filter(|site| {
            site.scene_key == event.scene_content_key
                && !event.area_notifications.contains(&site.serializer)
                && !event.scene_notifications.contains(&site.serializer)
        })
        .filter_map(|site| world.scene_endpoint(site.scene_key, site.serializer))
        .map(|(_, selector)| selector)
        .min()
}

/// Changed start areas in the order their calls go out
/// (`event_reconcile_areas`): catalog order, except that the events of one
/// scene take that scene's places in the order of their map notifications on
/// it (`map_notification`, the lower selector first; an event without one
/// keeps its place after those that have one).
fn start_area_order<'a>(
    catalog: &Catalog,
    world: &replication::state::World,
    changed: Vec<&'a event_logic::Content>,
) -> Vec<&'a event_logic::Content> {
    let notification = |content: &event_logic::Content| {
        map_notification(catalog, world, content).map_or(u32::MAX, u32::from)
    };
    let mut scenes: BTreeMap<u32, Vec<(u32, usize)>> = BTreeMap::new();
    for (place, content) in changed.iter().enumerate() {
        scenes
            .entry(content.event().scene_content_key)
            .or_default()
            .push((notification(content), place));
    }
    for places in scenes.values_mut() {
        places.sort_unstable();
        places.reverse();
    }
    changed
        .iter()
        .filter_map(|content| {
            let (_, place) = scenes.get_mut(&content.event().scene_content_key)?.pop()?;
            changed.get(place).copied()
        })
        .collect()
}

fn route(body: BitSpan<'_>) -> Option<(Vec<u16>, u16, u32, usize)> {
    let e = Envelope::decode(
        body,
        Limits {
            max_input_bits: 4096,
            max_references: 32,
            max_payload_bytes: 256,
        },
    )
    .ok()?;
    let r = e.route(RouteProfile::ClientSend).ok()?;
    Some((
        e.references().to_vec(),
        r.selector(),
        r.method_index(),
        r.arguments().len(),
    ))
}
fn owned(body: BitSpan<'_>) -> (Vec<u8>, usize) {
    let mut w = nfs_world::bits::BitWriter::new();
    w.put_span(body);
    let bits = w.len();
    (w.into_bytes(), bits)
}

/// Bind each input to the exact start endpoint or live instance that owns it.
/// A blueprint/selector alone is shared by many events and cannot identify one.
fn input_content<'a>(
    catalog: &'a Catalog,
    state: &State,
    players: &Players,
    input: &Input,
) -> Option<&'a event_logic::Content> {
    let id = match input {
        Input::Logic(Message::Reached { target, .. }) if target.entity == 1 => {
            state.entries.values().find_map(|entry| {
                entry
                    .areas
                    .iter()
                    .find_map(|(&id, a)| a.area.contains(&target.ghost).then_some(id))
                    .or_else(|| {
                        entry
                            .race
                            .as_ref()
                            .filter(|r| {
                                r.sequence.is_some_and(|(_, g, _)| g == target.ghost)
                                    || r.logics.values().any(|&g| g == target.ghost)
                            })
                            .map(|r| r.event_id)
                    })
            })?
        }
        Input::Rpc(bytes, bits) => {
            let (refs, selector, method, _) = route(BitSpan::new(bytes, 0, *bits).ok()?)?;
            let &first = refs.first()?;
            if restart::claims(state, &refs, selector, method) {
                return match state.restarts.get(refs.get(1)?)?.event_id {
                    Some(event) => catalog.get(event),
                    None => catalog
                        .destination_sequence()
                        .ok()
                        .flatten()
                        .map(|(c, _)| c),
                };
            }
            // A drag pre-race's lane report on its game mode, or its
            // opponent's zone goal reached.
            if let Some(race) = state
                .entries
                .values()
                .filter_map(|e| e.race.as_ref())
                .find(|r| {
                    r.phase == Phase::PreRace
                        && r.drag.is_some()
                        && ((r.game_mode == first && matches!(method, 2 | 3))
                            || (selector == 0
                                && method == 0
                                && PlayerListener::drag_goal_owner(state, first).is_some()))
                })
            {
                return catalog.get(race.event_id);
            }
            let world = players.objects();
            if matches!(method, 2 | 3) {
                if let Some(content) = catalog.iter().find(|c| {
                    world.scene_endpoint(c.event().scene_content_key, c.event().start_volume)
                        == Some((first, selector))
                }) {
                    return Some(content);
                }
                let &vehicle = refs.get(1)?;
                state
                    .entries
                    .values()
                    .filter_map(|e| e.race.as_ref())
                    .find(|r| {
                        (r.car == vehicle
                            || r.ai.as_ref().is_some_and(|g| {
                                g.racers.members.iter().any(|m| m.ids.vehicle == vehicle)
                            }))
                            && catalog.get(r.event_id).is_some_and(|c| {
                                c.event().game_mode.checkpoints.iter().any(|&(key, slot)| {
                                    world.scene_endpoint(key, slot) == Some((first, selector))
                                })
                            })
                    })?
                    .event_id
            } else {
                state
                    .entries
                    .values()
                    .filter_map(|e| e.race.as_ref())
                    .find(|r| {
                        selector == 0
                            && ((method == 0 && r.game_mode == first)
                                || (method == 1 && r.sequence.is_some_and(|(_, g, _)| g == first)))
                    })?
                    .event_id
            }
        }
        _ => return None,
    };
    catalog.get(id)
}
/// Set (method 0) or clear (method 1) the in-event flags: the first in this frame,
/// the others after their official delays. A clear drops pending sets first.
fn event_flags(
    content: &event_logic::Content,
    players: &Players,
    state: &mut State,
    participant: u16,
    method: u32,
    now_ms: u64,
    out: &mut Out,
) -> Result<(), replication::Error> {
    if method == 1 {
        state
            .steps
            .retain(|(_, p, s)| *p != participant || !matches!(s, Step::Flag { method: 0, .. }));
    }
    for index in 0..content.event().game_mode_notifications.len() {
        match FLAG_DELAYS_MS.get(index).copied().unwrap_or(0) {
            0 => out.rpcs.push(HostRpc::GameMode(content.flag_call(
                players.objects(),
                index,
                method,
            )?)),
            delay => state.steps.push_back((
                now_ms + delay,
                participant,
                Step::Flag {
                    event: content.record_id(),
                    method,
                    index,
                },
            )),
        }
    }
    Ok(())
}
/// Release the Actor from the intro's or outro's goals and delete them in this
/// frame (E997: with the intro's deletion; E1280: with the outro's). A refused
/// release is logged; the goals then stay.
fn release_goals(
    players: &mut Players,
    persona: u64,
    participant: u16,
    goals: Vec<u16>,
    out: &mut Out,
) {
    if goals.is_empty() {
        return;
    }
    match players.release_controlled_goals(HOST_SELECTOR as u8, persona, participant, &goals) {
        Ok(cleared) => {
            tracing::info!(participant, ?goals, "owned event goals released");
            out.records.push(cleared);
            out.deleted.extend(goals);
        }
        Err(error) => {
            tracing::warn!(
                participant,
                ?error,
                ?goals,
                "owned event goals not released"
            )
        }
    }
}
/// The human's race-start calls in the official order (E1288 R9, 20 of 20
/// starts): Countdown `m1`, Waypoints `m0`, the positions, the DNF deadline,
/// then the car ID (Waypoints `m3`). A lone human then takes first place.
/// The caller skips the states its mode does not author.
fn race_start_calls(
    participant: u16,
    deadline: f64,
    car: Option<u32>,
    alone: bool,
) -> Vec<(Gm, u32, Option<u16>, Arguments)> {
    let p = Some(participant);
    let position = |position| Arguments::EventPosition {
        position,
        active: true,
    };
    let mut calls = vec![
        (Gm::Countdown, 1, p, Arguments::None),
        (Gm::Waypoints, 0, p, Arguments::None),
        (Gm::Positions, 0, p, position(0)),
        (Gm::LocalPosition, 0, None, Arguments::Word(0)),
        (Gm::Positions, 0, p, position(0)),
        (Gm::Dnf, 0, p, Arguments::time(deadline)),
    ];
    calls.extend(car.map(|car| (Gm::Waypoints, 3, p, Arguments::Word(car))));
    if alone {
        calls.extend([
            (Gm::LocalPosition, 0, None, Arguments::Word(1)),
            (Gm::Positions, 0, p, position(1)),
        ]);
    }
    calls
}

/// Whether a racer's release waits for its live pursuit ([`Held`]): every
/// family but the drag, which keeps its outro-end frame (no official pursued
/// drag finish or quit).
fn release_waits(family: event_logic::Family, pursued: bool) -> bool {
    pursued && family != event_logic::Family::Drag
}

/// Hold a racer's release for its pursuit ([`Held`]). An earlier hold of
/// the same racer still waiting loses its presence logic now (CONSTRUCTED,
/// local policy: one held release per racer, none observed twice).
fn hold_release(
    players: &mut Players,
    held: &mut BTreeMap<u16, Held>,
    participant: u16,
    release: Held,
    out: &mut Out,
) -> Result<(), replication::Error> {
    if let Some(earlier) = held.insert(participant, release) {
        let gone: Vec<u16> = earlier
            .presence
            .into_iter()
            .filter(|&ghost| players.objects().get(ghost).is_some())
            .collect();
        players.remove_entities(&gone)?;
        out.deleted.extend(gone);
    }
    Ok(())
}

impl State {
    /// Release a racer held for its pursuit ([`Held`]) in `players`: create
    /// its cooldown logic and delete the event's `participantingamemodelogic`.
    /// Returns the cooldown's creation record and the deleted ids, which
    /// the caller sends in its own frame: the pursuit pass puts them in the
    /// end row that deletes the plb (`net::players::pursuits`), so the three
    /// leave in one host frame as officially (mro-easy row 158855). Nothing
    /// without a held release; on an error the release stays held.
    pub(super) fn release_held(
        &mut self,
        catalog: &Catalog,
        players: &mut Players,
        participant: u16,
        now_ms: u64,
    ) -> Result<Option<(replication::Record, Vec<u16>)>, replication::Error> {
        let Some(held) = self.held.get(&participant) else {
            return Ok(None);
        };
        let content = catalog
            .get(held.event_id)
            .ok_or(replication::Error::UnknownObject)?;
        let cooldown =
            content.scene_logic_creation(names::COOLDOWN, players.objects(), participant)?;
        let gone: Vec<u16> = held
            .presence
            .iter()
            .copied()
            .filter(|&ghost| players.objects().get(ghost).is_some())
            .collect();
        let mut next = players.clone();
        let record = next
            .spawn_entities(vec![cooldown], content.creation_content())?
            .remove(0);
        next.remove_entities(&gone)?;
        *players = next;
        self.held.remove(&participant);
        self.cooldowns.push_back((now_ms + COOLDOWN_MS, record.id));
        tracing::info!(participant, "owned event release held for the pursuit sent");
        Ok(Some((record, gone)))
    }
}

/// Release a racer held for its pursuit ([`State::release_held`]) in this
/// pass's section: the fallback for a pursuit gone without its end row.
fn event_release_held(
    catalog: &Catalog,
    players: &mut Players,
    state: &mut State,
    participant: u16,
    now_ms: u64,
    out: &mut Out,
) -> Result<(), replication::Error> {
    if let Some((record, gone)) = state.release_held(catalog, players, participant, now_ms)? {
        out.records.push(record);
        out.deleted.extend(gone);
    }
    Ok(())
}

fn packed(records: Vec<replication::Record>, deleted: Vec<u16>) -> Section {
    Section {
        float_bits: None,
        flag: false,
        deleted,
        setup: (!records.is_empty()).then_some(Setup::Packed {
            tag: None,
            width: None,
            axes: [None; 3],
        }),
        records,
    }
}

impl PlayerListener {
    pub(in crate::net) fn with_events(mut self, events: Option<std::sync::Arc<Catalog>>) -> Self {
        self.events = events;
        self
    }
    /// Whether an in-progress race or restart still needs section headroom for
    /// its own leave and checkpoint frames.
    fn event_reserves_section_headroom(&self) -> bool {
        self.event_state.entries.values().any(|e| e.race.is_some())
            || !self.event_state.restarts.is_empty()
    }
    /// Section queue depth ambient producers may fill to. The event step itself
    /// still uses [`MAX_PENDING`] so it can spend the reserved slots.
    pub(in crate::net::players) fn section_admit_limit(&self) -> usize {
        if self.event_reserves_section_headroom() {
            MAX_PENDING.saturating_sub(EVENT_SECTION_HEADROOM)
        } else {
            MAX_PENDING
        }
    }
    /// Schedule transactional teardown after a fault. Keep command ownership and
    /// delegation until its release can be published. A second fault in teardown
    /// requires closing the session instead of abandoning owned objects.
    pub(in crate::net) fn disable_events(&mut self) -> bool {
        if self.event_state.failed {
            return false;
        }
        self.event_state.failed = true;
        self.event_state.inputs.clear();
        self.event_state.steps.clear();
        true
    }
    /// The participant's race driving-style logic, from the race start until
    /// the finish; scoring runs the event participant on it. The finish banks
    /// and retires that session (`bank_event_scoring`) even while crash
    /// recovery still holds the results presentation, so a finished race
    /// never starts it again.
    pub(super) fn event_driving_style(&self, participant: u16) -> Option<u16> {
        let race = self.event_state.entries.get(&participant)?.race.as_ref()?;
        if race.finish.is_some() {
            return None;
        }
        race.logics.get(&Logic::DrivingStyle).copied()
    }
    /// A drift family's score for the human at this moment (bank plus running
    /// chain); 0 without a score session; None for the other families.
    pub(super) fn event_drift_score(
        &self,
        content: &event_logic::Content,
        participant: u16,
    ) -> Option<i32> {
        let family = content.family();
        family.score_logic()?;
        let total = (|| {
            let live = self.scoring_state.live.get(&participant)?;
            let entity = live
                .entities
                .iter()
                .find(|e| matches!(e.which, crate::scoring::Which::EventLogic(_)))?;
            drift_total(
                self.scoring.as_deref()?,
                family,
                entity.which,
                &entity.session,
                // The human's session writes under its inputs' participant,
                // the persona (`scoring_inputs`), not the event participant.
                self.persona,
            )
        })();
        Some(total.unwrap_or(0))
    }
    /// A timed event's remaining time at world time `now` (seconds): the full
    /// duration until the race starts, then counting down to 0 (official
    /// contest 029: the Waypoints state lasts exactly the 120 s EventTime).
    pub(super) fn event_time_left(&self, participant: u16, now: f64) -> Option<f32> {
        let race = self.event_state.entries.get(&participant)?.race.as_ref()?;
        let total = self
            .events
            .as_deref()?
            .get(race.event_id)?
            .event()
            .game_mode
            .event_time?;
        let elapsed = race.start.map_or(0., |start| (now - start).max(0.)) as f32;
        Some((total - elapsed).max(0.))
    }
    /// A drift family event's score logic entity and the event's record id.
    pub(super) fn event_score_logic(&self, participant: u16) -> Option<(u32, u16)> {
        let race = self.event_state.entries.get(&participant)?.race.as_ref()?;
        Some((race.event_id, *race.logics.get(&Logic::Score)?))
    }
    /// A crash changes driving presentation, not membership in an existing event.
    pub(super) fn crashing_event_participants(&self) -> impl Iterator<Item = u16> + '_ {
        self.event_state.active.iter().copied().filter(|p| {
            self.participants.stage(*p) == Some(nfs_world::participants::Stage::Crashing)
        })
    }
    /// Racers back in free roam after a crash recovery whose free-roam
    /// presentation has not gone out again: the previous full pass kept them
    /// (as [`Self::crashing_event_participants`] while crashing), they hold
    /// a race, and the world activation pass re-presents them only once the
    /// session passed its barrier. A full event pass in between must not
    /// read them as departed: that tore the race down after the recovery
    /// (EVT-QUIT-002; #409 round 37, amy-won-approach at 594.1 s, where one
    /// tick moved the recovery's completion into that window).
    fn recovered_racers<'a>(
        &'a self,
        state: &'a State,
        free_roam: &'a [u16],
    ) -> impl Iterator<Item = u16> + 'a {
        state.active.iter().copied().filter(move |p| {
            free_roam.contains(p)
                && !self.free_roam_presented.contains(p)
                && state.entries.get(p).is_some_and(|e| e.race.is_some())
        })
    }
    pub(super) fn event_seconds(&self, now_ms: u64) -> Option<f64> {
        let origin = self.replication_origin_ms?;
        Some(now_ms.saturating_sub(origin) as f64 / 1000.0)
    }

    /// Whether a client logic event belongs to an owned event object.
    pub(super) fn event_claims_logic(&self, message: &Message) -> bool {
        let Message::Reached { event, target, .. } = message else {
            return false;
        };
        if self.events.is_none() || target.entity != 1 {
            return false;
        }
        self.event_state.entries.values().any(|entry| {
            (*event == START && entry.areas.values().any(|a| a.area.contains(&target.ghost)))
                || entry.race.as_ref().is_some_and(|race| {
                    matches!(
                        *event,
                        INTRO_READY | DRIFT_INTRO_READY | DRAG_INTRO_READY | OUTRO_READY
                    ) && race
                        .sequence
                        .is_some_and(|(_, ghost, _)| ghost == target.ghost)
                        || matches!(*event, RESTART | LEAVE)
                            && race.logics.values().any(|g| *g == target.ghost)
                })
        })
    }
    /// Whether a bust inside an event waits for the event pass
    /// ([`Input::Busted`]); the world loop takes it in the tick the pursuit
    /// pass queued it (`advance_event_busts`, `net::world_ticks`).
    pub(in crate::net) fn event_bust_pending(&self) -> bool {
        self.event_state
            .inputs
            .iter()
            .any(|input| matches!(input, Input::Busted { .. }))
    }
    /// Whether a pursuit of `participant` is live for its event's release
    /// ([`Held`]).
    fn event_pursued(&self, state: &State, participant: u16) -> bool {
        #[cfg(test)]
        if state.pursued.contains(&participant) {
            return true;
        }
        #[cfg(not(test))]
        let _ = state;
        self.pursuit.pursuing(participant)
    }
    pub(super) fn map_travel_allowed(
        &self,
        state: &State,
        participants: &nfs_world::participants::Lifecycle,
        police: &super::pursuits::Lane,
        participant: u16,
    ) -> bool {
        state.map_travel_allowed(participant)
            && !police.holds_racer(participant)
            && self.activity_runs.running(participant).is_none()
            && matches!(
                participants.stage(participant),
                Some(
                    nfs_world::participants::Stage::FreeRoam
                        | nfs_world::participants::Stage::ReturnPrompted
                )
            )
    }

    pub(super) fn restart_blocked(&self, message: &Message) -> bool {
        let Message::Reached {
            event: RESTART,
            target,
            ..
        } = message
        else {
            return false;
        };
        self.event_state.entries.keys().any(|&p| {
            self.pursuit.holds_racer(p) && self.event_state.restart_logic(p) == Some(target.ghost)
        })
    }

    /// A voluntary relocation and a new chase can arrive in one client batch.
    /// Resolve police ownership first on those ticks.
    pub(in crate::net) fn relocation_choice_pending(&self) -> bool {
        self.event_state.inputs.iter().any(|input| {
            matches!(
                input,
                Input::MapTravel { .. } | Input::Logic(Message::Reached { event: RESTART, .. })
            )
        })
    }

    /// Whether a client call belongs to an owned event: a start-volume or checkpoint
    /// crossing, an event sequence's completion or the game mode's leave.
    pub(super) fn event_claims_rpc(&self, body: BitSpan<'_>) -> bool {
        if self.event_state.instance_leave(body).is_some() {
            return true;
        }
        self.events
            .as_deref()
            .and_then(|catalog| {
                input_content(
                    catalog,
                    &self.event_state,
                    &self.players,
                    &Self::event_input_rpc(body),
                )
            })
            .is_some()
    }
    pub(super) fn event_input_logic(message: &Message) -> Input {
        Input::Logic(message.clone())
    }
    pub(super) fn event_input_rpc(body: BitSpan<'_>) -> Input {
        let (bytes, bits) = owned(body);
        Input::Rpc(bytes, bits)
    }

    /// Advance owned events: free-roam membership, queued client inputs, due host
    /// steps, cooldowns and DNF deadlines. Runs between frames on the committed world.
    pub(in crate::net) fn advance_events(&mut self, now_ms: u64) -> Result<(), replication::Error> {
        self.sample_event_speeds(now_ms);
        self.event_pass(now_ms, Pass::Full)
    }

    /// Note each racing car's speed this tick: the host's rule for a vehicle
    /// query (E914 host scan rows: velocity from the newest report received
    /// by the tick), read on the decoded wire value, so the chassis codec's
    /// rounding applies (an input of 67.056 m/s reads back 67.03125).
    /// INFERRED window: the build02 speed gate opens when the participant
    /// enters the event's context and the official first crossing was 8.516
    /// s after tracking began; the server counts the racing phase only.
    fn sample_event_speeds(&mut self, now_ms: u64) {
        for entry in self.event_state.entries.values_mut() {
            let Some(race) = entry.race.as_mut() else {
                continue;
            };
            if race.phase != Phase::Racing || race.finish.is_some() || race.exit.is_some() {
                continue;
            }
            let Some(motion) = self
                .players
                .physics_at(race.car, now_ms as f64)
                .and_then(|physics| physics.decode([0.; 3]).ok())
            else {
                continue;
            };
            let speed = motion.velocity.iter().map(|v| v * v).sum::<f32>().sqrt();
            if speed.is_finite() {
                race.top_speed = Some(race.top_speed.map_or(speed, |top| top.max(speed)));
            }
        }
    }

    /// The world loop's second event pass in a tick, after the pursuit pass
    /// (`net::world_ticks`): only the busts that pass queued
    /// ([`Input::Busted`]). Every other part of the event step (discovery,
    /// world volumes, mode notifications, invitations, membership, other
    /// inputs, due steps, deadlines, AI, restarts, scene membership, held
    /// Alive) ran in the tick's first pass and runs again in the next tick's,
    /// not twice in one tick. Nothing to do without a pending bust.
    pub(in crate::net) fn advance_event_busts(
        &mut self,
        now_ms: u64,
    ) -> Result<(), replication::Error> {
        if !self.event_bust_pending() {
            return Ok(());
        }
        self.event_pass(now_ms, Pass::Busts)
    }

    /// Whether the event step waits for its own last entries or a Speedwall
    /// handoff (`event_pass`).
    fn event_step_waits(&self) -> bool {
        self.event_barrier
            .is_some_and(|barrier| !self.outbound.passed(barrier))
            || !self.pending_speedwalls.is_empty()
            || !self.speedwall_sections.is_empty()
            || self.speedwall_unsent.is_some()
    }

    /// The resumed participants that stay listed and the participants whose
    /// start areas a full pass keeps (`event_pass`).
    fn event_active(&self, state: &State) -> (BTreeSet<u16>, BTreeSet<u16>) {
        // Free-roam membership.
        let free_roam = self.participants.in_free_roam();
        // A participant resumed from a restart stays until its presentation
        // went out, and no longer once it left free roam again.
        let resumed: BTreeSet<u16> = state
            .resumed
            .iter()
            .copied()
            .filter(|p| free_roam.contains(p) && !self.free_roam_presented.contains(p))
            .collect();
        let active = free_roam
            .iter()
            .copied()
            .filter(|p| {
                !state.failed
                    && (self.free_roam_presented.contains(p) || self.held_alive.contains_key(p))
            })
            .chain(self.crashing_event_participants().filter(|_| !state.failed))
            .chain(
                self.recovered_racers(state, &free_roam)
                    .filter(|_| !state.failed),
            )
            // A restarting participant keeps its start areas until STARTUP
            // c85 m0 is queued and has them again once c79 m1 is (E994:
            // events exits after c85 m0, Enters after c79 m1 and before the
            // final FreeRoam entry), not with the stage. The part keeps the
            // launch's eventstartinglogic, which E994 keeps until the
            // restarted accept (+16.295 s, row 7843).
            .chain(state.restart_in_areas().filter(|_| !state.failed))
            .chain(resumed.iter().copied().filter(|_| !state.failed))
            .collect();
        (resumed, active)
    }

    fn event_pass(&mut self, now_ms: u64, pass: Pass) -> Result<(), replication::Error> {
        let full = pass == Pass::Full;
        if full {
            #[cfg(test)]
            {
                self.full_event_passes += 1;
            }
            self.advance_event_discovery()?;
            self.advance_world_volumes(now_ms)?;
            self.advance_mode_notifications()?;
        }
        let Some(catalog) = self.events.clone() else {
            return Ok(());
        };
        // A failed event state is torn down by the next full pass, which
        // drops its inputs.
        if !full && self.event_state.failed {
            return Ok(());
        }
        // A full section queue alone does not stop the event step: its commit
        // reserves room for its own sections and retries otherwise, while a
        // step that only answers with notifications (checkpoint progress,
        // positions, deadlines) still goes out under sustained motion (E1282).
        // The step waits only for its own last entries or Speedwall handoff:
        // traffic, rival and crash entries queued since never freeze a race,
        // as waiting for every entry did under sustained backlog (E1282).
        // A Speedwall progress also holds the step until the session has
        // sent it: in the session it waits for every notification queued
        // before it, which a later game-mode deletion would not (E1288:
        // ours reached the client 250 ms after the mode deletion).
        if self.event_step_waits() {
            return Ok(());
        }
        self.event_barrier = None;
        let Some(now) = self.event_seconds(now_ms) else {
            return Ok(());
        };
        let mut state = self.event_state.clone();
        let mut players = self.players.clone();
        let mut suspended = self.event_suspended.clone();
        let mut participants = self.participants.clone();
        let mut out = Out::default();
        let mut completions = Vec::new();
        // This event path implements normal-mode humans; AI
        // racers and roaming rivals are outside the authored invitation set.
        // Hold catalog invitation writes while a race still owns the driver:
        // open-events can owe many invitation sections at once, and bundling
        // them into the same transactional pass as checkpoints or DNF exit
        // rolls the whole pass back when the section queue is tight (Spike
        // circuitrace_005_nar 2026-12-15).
        let hold_invitations = state.entries.values().any(|e| e.race.is_some())
            || !state.restarts.is_empty();
        // Open-events can flip many invitation flags at once. Publish a few
        // per pass so free-roam unlocks drain without filling the section
        // queue ahead of a later race.
        const INVITATION_BATCH: usize = 8;
        let mut invitation_budget = INVITATION_BATCH;
        for content in catalog.iter().filter(|_| full && !hold_invitations) {
            if invitation_budget == 0 {
                break;
            }
            let eligible_humans = players
                .player_participants()
                .filter(|&p| self.event_available(content, p))
                .count();
            if let Some(record) = content.invitation_update(&mut players, eligible_humans)? {
                out.records.push(record);
                invitation_budget -= 1;
            }
        }
        let (resumed, active) = self.event_active(&state);
        state.resumed = resumed;
        if state.failed {
            let participants: Vec<_> = state.entries.keys().copied().collect();
            for participant in participants {
                self.event_part(
                    &catalog,
                    &mut players,
                    &mut state,
                    &mut suspended,
                    participant,
                    &mut out,
                )?;
            }
            let gone: Vec<_> = state
                .cooldowns
                .drain(..)
                .map(|(_, ghost)| ghost)
                .filter(|&ghost| players.objects().get(ghost).is_some())
                .collect();
            players.remove_entities(&gone)?;
            out.deleted.extend(gone);
            // A held release goes with the event state (CONSTRUCTED, local
            // policy: no presence logic outlives the event state).
            let held: Vec<u16> = std::mem::take(&mut state.held)
                .into_values()
                .flat_map(|held| held.presence)
                .filter(|&ghost| players.objects().get(ghost).is_some())
                .collect();
            players.remove_entities(&held)?;
            out.deleted.extend(held);
            instance_mode::clear(&mut players, &mut state.instances, &mut out)?;
            state.inputs.clear();
            for mut teardown in std::mem::take(&mut state.teardowns) {
                self.event_teardown_end(&mut players, &mut teardown, &mut out)?;
            }
        } else if !full {
            // Only the busts; any other input waits for the next full pass.
            let (busts, rest): (VecDeque<_>, VecDeque<_>) = std::mem::take(&mut state.inputs)
                .into_iter()
                .partition(|input| matches!(input, Input::Busted { .. }));
            state.inputs = rest;
            for input in busts {
                if let Input::Busted { participant } = input {
                    self.event_busted(
                        &catalog,
                        &mut players,
                        &mut state,
                        &mut suspended,
                        participant,
                        now_ms,
                        &mut out,
                    )?;
                }
            }
        } else {
            let mut left: BTreeSet<_> = state.active.difference(&active).copied().collect();
            // A retained filter can lose its input (or its journey) on a
            // later pass, while the participant is still out of free roam.
            // Any other entry leaves only on the transition above.
            left.extend(state.entries.iter().filter_map(|(&p, entry)| {
                (!active.contains(&p)
                    && entry.retained
                    && entry.areas.keys().any(|id| {
                        state.map_travel_car(p).is_none()
                            || !catalog
                                .get(*id)
                                .is_some_and(|c| self.holds_start_volume(c, p))
                    }))
                .then_some(p)
            }));
            for &participant in &active {
                if !state.entries.contains_key(&participant) && state.entries.len() >= MAX_ENTRIES {
                    return Err(replication::Error::Bound);
                }
                // Back in free roam, the next departure is a transition again.
                if let Some(entry) = state.entries.get_mut(&participant) {
                    entry.retained = false;
                }
                self.event_reconcile_areas(
                    &catalog,
                    &mut players,
                    &mut state,
                    participant,
                    |content| self.event_area_open(content, participant),
                    &self.event_discovery.reserved,
                    &mut out,
                )?;
            }
            for participant in left {
                self.event_part(
                    &catalog,
                    &mut players,
                    &mut state,
                    &mut suspended,
                    participant,
                    &mut out,
                )?;
            }
            // Client inputs.
            let inputs = std::mem::take(&mut state.inputs);
            for input in inputs {
                if let Input::MapTravel {
                    participant,
                    car,
                    site,
                    destination,
                } = input
                {
                    restart::map_travel(
                        self,
                        &catalog,
                        &mut players,
                        &mut participants,
                        &mut state,
                        participant,
                        car,
                        site,
                        destination,
                        &mut out,
                    )?;
                    continue;
                }
                if let Input::Busted { participant } = input {
                    self.event_busted(
                        &catalog,
                        &mut players,
                        &mut state,
                        &mut suspended,
                        participant,
                        now_ms,
                        &mut out,
                    )?;
                    continue;
                }
                // The client's leave of an ended instance mode.
                if let Input::Rpc(bytes, bits) = &input
                    && let Some((participant, mode)) = BitSpan::new(bytes, 0, *bits)
                        .ok()
                        .and_then(|body| state.instance_leave(body))
                {
                    instance_mode::left(
                        &mut players,
                        &mut state.instances,
                        participant,
                        mode,
                        &mut out,
                    )?;
                    continue;
                }
                let Some(content) = input_content(&catalog, &state, &players, &input) else {
                    continue;
                };
                if let Input::Rpc(bytes, bits) = &input
                    && restart::input(
                        self,
                        content,
                        &mut players,
                        &mut participants,
                        &mut state,
                        BitSpan::new(bytes, 0, *bits).map_err(|_| replication::Error::Shape)?,
                        now_ms,
                        &mut out,
                    )?
                {
                    continue;
                }
                self.event_input(
                    content,
                    &mut players,
                    &mut state,
                    &mut suspended,
                    input,
                    now_ms,
                    now,
                    &mut out,
                    &mut completions,
                )?;
            }
            // Due steps, in queue order; steps fall due out of queue order (a fallback
            // waits longer than the frames that follow it).
            let (due, later): (VecDeque<_>, VecDeque<_>) = std::mem::take(&mut state.steps)
                .into_iter()
                .partition(|(due, _, _)| *due <= now_ms);
            state.steps = later;
            for (_, participant, step) in due {
                let content = match step {
                    Step::Flag { event, .. } => catalog.get(event),
                    _ => state.content(&catalog, participant).ok(),
                };
                let Some(content) = content else {
                    continue;
                };
                self.event_step(
                    content,
                    &mut players,
                    &mut state,
                    &mut suspended,
                    participant,
                    step,
                    now_ms,
                    now,
                    &mut out,
                )?;
            }
            // The instance modes' block states, after the tick's leaves and
            // steps.
            #[cfg(test)]
            let held = state.instance_pursued.clone();
            #[cfg(not(test))]
            let held = BTreeSet::new();
            self.advance_instances(
                &catalog,
                &mut players,
                &mut state.instances,
                &held,
                now_ms,
                &mut out,
            )?;
            // A chosen restart whose client never left the game mode: the
            // input lock and the loading screen exist from the choice, so the
            // host leaves the mode itself and the relocation proceeds
            // (local policy, `restart::CHOSEN_MS`). Only after the exits
            // went out (root c0 m1 asks the client to leave).
            for (participant, deadline) in state.chosen_expired(now_ms) {
                let Some(race) = state
                    .entries
                    .get(&participant)
                    .and_then(|e| e.race.as_ref())
                else {
                    continue;
                };
                if !race.awaiting_leave {
                    continue;
                }
                let content = state.content(&catalog, participant)?;
                tracing::warn!(
                    participant,
                    producer = "event restart",
                    reason = "the client never left the restarted game mode",
                    waited_ms = now_ms.saturating_sub(deadline) + restart::CHOSEN_MS,
                    "owned event restart left the game mode at its bound"
                );
                self.event_left(
                    content,
                    &mut players,
                    &mut state,
                    participant,
                    now_ms,
                    &mut out,
                )?;
            }
            self.advance_teardowns(&mut players, &mut state, now_ms, &mut out)?;
            while let Some(&(due, ghost)) = state.cooldowns.front() {
                if due > now_ms {
                    break;
                }
                state.cooldowns.pop_front();
                if players.objects().get(ghost).is_some() {
                    players.remove_entities(&[ghost])?;
                    out.deleted.push(ghost);
                }
            }
            // A held release whose pursuit is gone without passing its end
            // on (the lane disabled, the mode deleted before the result's
            // hold, a full input queue) goes now. CONSTRUCTED, local policy:
            // the presence logic is never kept past its pursuit.
            let orphaned: Vec<u16> = state
                .held
                .keys()
                .copied()
                .filter(|&p| !self.event_pursued(&state, p))
                .collect();
            for participant in orphaned {
                tracing::warn!(
                    participant,
                    producer = "event release",
                    reason = "the pursuit ended without its end row's plb deletion",
                    "owned event release held for a pursuit released without it"
                );
                event_release_held(
                    &catalog,
                    &mut players,
                    &mut state,
                    participant,
                    now_ms,
                    &mut out,
                )?;
            }
            // Running drift contests: the standings slots follow every racer's
            // banked score.
            let contests: Vec<u16> = state
                .entries
                .iter()
                .filter(|(_, e)| {
                    e.race.as_ref().is_some_and(|r| {
                        r.phase == Phase::Racing
                            && r.finish.is_none()
                            && r.standings.is_some()
                            && r.logics.contains_key(&Logic::Score)
                    })
                })
                .map(|(p, _)| *p)
                .collect();
            for participant in contests {
                self.event_contest_standings(&players, &mut state, participant, &mut out)?;
            }
            // A touge ends when its holding timer runs out: everyone is placed
            // by score (`touge::event_touge_end`).
            let held: Vec<u16> = state
                .entries
                .iter()
                .filter(|(_, e)| {
                    e.race.as_ref().is_some_and(|r| {
                        r.phase == Phase::Racing
                            && r.exit.is_none()
                            && r.finish.is_none()
                            && r.holding.as_ref().is_some_and(|h| now_ms >= h.due_ms)
                    })
                })
                .map(|(p, _)| *p)
                .collect();
            for participant in held {
                let content = state.content(&catalog, participant)?;
                self.event_touge_end(
                    content,
                    &mut players,
                    &mut state,
                    participant,
                    now_ms,
                    &mut out,
                    &mut completions,
                )?;
            }
            // A drift contest or a time attack ends when its timer runs out:
            // everyone is placed (official 029: Waypoints m1 for all at
            // EventTime; official time attack flow 9: result analysis
            // 180.006 s after the tracking, the 180 s EventTime).
            let timed: Vec<u16> = state
                .entries
                .iter()
                .filter(|(_, e)| {
                    e.race.as_ref().is_some_and(|r| {
                        r.phase == Phase::Racing
                            && r.exit.is_none()
                            && r.finish.is_none()
                            && catalog.get(r.event_id).is_some_and(|c| {
                                c.family().ends_on_timer()
                                    && c.event().game_mode.event_time.is_some_and(|t| {
                                        r.start.is_some_and(|s| now >= timer_due(c.family(), s, t))
                                    })
                            })
                    })
                })
                .map(|(p, _)| *p)
                .collect();
            for participant in timed {
                let content = state.content(&catalog, participant)?;
                let end = if content.family() == event_logic::Family::TimeAttack {
                    Self::event_time_attack_end
                } else {
                    Self::event_contest_end
                };
                end(
                    self,
                    content,
                    &mut players,
                    &mut state,
                    participant,
                    now_ms,
                    &mut out,
                    &mut completions,
                )?;
            }
            // A passed DNF deadline leaves the race as a leave choice does. A
            // drift contest runs to its timer instead.
            let late: Vec<u16> = state
                .entries
                .iter()
                .filter(|(_, e)| {
                    e.race.as_ref().is_some_and(|r| {
                        r.phase == Phase::Racing
                            && r.exit.is_none()
                            && r.deadline.is_some_and(|d| now >= d)
                            && catalog
                                .get(r.event_id)
                                .is_some_and(|c| c.family() != event_logic::Family::DriftContest)
                    })
                })
                .map(|(p, _)| *p)
                .collect();
            for participant in late {
                let content = state.content(&catalog, participant)?;
                tracing::info!(
                    participant,
                    "owned event DNF deadline passed; leaving the race"
                );
                self.event_exit(
                    content,
                    &mut players,
                    &mut state,
                    &mut suspended,
                    participant,
                    Exit::TimedOut,
                    now_ms,
                    &mut out,
                )?;
            }
            self.event_ai_tick(&catalog, &mut players, &mut state, now_ms, &mut out)?;
            let ready: Vec<_> = state
                .entries
                .iter()
                .filter_map(|(&p, e)| {
                    (e.race.as_ref().is_some_and(|r| r.pending_outro.is_some())
                        && self.participants.stage(p)
                            != Some(nfs_world::participants::Stage::Crashing))
                    .then_some(p)
                })
                .collect();
            for participant in ready {
                self.event_finish_presentation(
                    state.content(&catalog, participant)?,
                    &mut players,
                    &mut state,
                    participant,
                    now_ms,
                    &mut out,
                )?;
            }
            // A race can finish inside another subscribed start area. Restore
            // its prompt without requiring an artificial leave/re-enter report.
            let refresh: Vec<_> = state
                .entries
                .iter()
                .filter(|(p, e)| e.race.is_none() && !state.restarts.contains_key(p))
                .flat_map(|(&p, e)| {
                    e.areas
                        .iter()
                        .filter(|(_, a)| a.inside && a.area.is_empty())
                        .map(move |(&id, _)| (p, id))
                })
                .collect();
            for (participant, id) in refresh {
                let area = state
                    .entries
                    .get_mut(&participant)
                    .and_then(|e| e.areas.get_mut(&id))
                    .ok_or(replication::Error::Shape)?;
                let gone = std::mem::take(&mut area.filters);
                players.remove_entities(&gone)?;
                out.deleted.extend(gone);
                area.inside = false;
                self.event_area(
                    catalog.get(id).ok_or(replication::Error::UnknownObject)?,
                    &mut players,
                    &mut state,
                    participant,
                    true,
                    &mut out,
                )?;
            }
        }
        // The restarts, scene membership, world volumes and held Alive: the
        // full pass only.
        let mut world = None;
        if full {
            for participant in restart::advance(
                self,
                &mut players,
                &mut participants,
                &mut state,
                now_ms,
                &mut out,
            )? {
                suspended.remove(&participant);
                state.resumed.insert(participant);
            }
            let scene_membership = self.stage_scene_membership(&mut players, &mut participants)?;
            out.records.extend(scene_membership.records);
            out.deleted.extend(scene_membership.deleted);
            let mut world_volumes = self.world_volumes.clone();
            world_volumes.forget(
                |p| players.objects().get(p).is_none(),
                |s| {
                    players
                        .objects()
                        .scene_endpoint(s.scene_key, s.serializer)
                        .is_some()
                },
            );
            // The published view as queued before this pass: STARTUP calls this
            // pass produces are entries that rank after its calls, so the
            // volumes they release follow them in the next pass (E994: the
            // Alive families' Enters after c2 m0, 3/3).
            self.project_world_spots(
                &mut world_volumes,
                &players,
                self.published_membership.as_ref(),
                &state,
            )?;
            if let Some(content) = self.prologue.as_deref() {
                // These calls follow the mode transition in this transaction and
                // precede later mode joins. Capacity failure below rolls back both.
                out.rpcs
                    .extend(world_volumes.reserve_normal(&content.volumes, &players)?);
            }
            world = Some((
                scene_membership.session,
                scene_membership.published,
                world_volumes,
            ));
        }
        // A held Alive follows the participant's event subscriptions.
        let released: Vec<u16> = self
            .held_alive
            .keys()
            .copied()
            .filter(|p| full && active.contains(p))
            .collect();
        out.rpcs
            .extend(released.iter().map(|p| self.held_alive[p].0));
        finish::order_final_standings(&mut out)?;
        // Participants whose event started in this step.
        let started: BTreeSet<u16> = suspended
            .difference(&self.event_suspended)
            .copied()
            .collect();
        // Their free-roam donut sounds go with the step's deletions, the
        // start-area logics among them (official: 38 of 38 starts, see the
        // callee).
        let start_sounds = self.stage_event_start_sounds(&mut players, &started)?;
        out.deleted
            .extend(start_sounds.iter().map(|(_, ghost)| *ghost));
        let sections = if out.registrations.is_some() {
            split_scenes(
                out.records,
                nfs_world::application::OUTBOUND_FRAME_BITS - 104,
            )?
            .into_iter()
            .map(|mut section| {
                section.setup = Some(Setup::RawEscape([0; 3]));
                section
            })
            .collect::<Vec<_>>()
        } else if out.records.is_empty() {
            Vec::new()
        } else {
            split_scenes(
                out.records,
                nfs_world::application::OUTBOUND_FRAME_BITS - 104,
            )?
        };
        // The step's deletions share its last frame when they fit (`packing`).
        let sections = packing::pack_deletions(sections, out.deleted);
        // Its own frame, the one after the step's last (queued below, after
        // the choice frame's joins).
        let next_frame = (!out.next_frame.is_empty() || !out.next_frame_records.is_empty())
            .then(|| packed(out.next_frame_records, out.next_frame));
        if state.steps.len() > MAX_STEPS {
            return Err(replication::Error::Bound);
        }
        // Tutorials a reported result completes join the story output ahead
        // of the capacity check and commit with the pass (`tutorial_results`).
        let tutorials = if out.reported.is_empty() {
            None
        } else {
            let mut sessions = self.tutorials.clone();
            let requests =
                self.tutorial_results(&players, &mut sessions, std::mem::take(&mut out.reported))?;
            Some((sessions, requests))
        };
        let tutorial_requests = tutorials.as_ref().map_or(0, |(_, r)| r.len());
        let sections_needed =
            sections.len() + usize::from(next_frame.is_some()) + out.result_sections.len();
        let exit_chosen = state.entries.iter().any(|(participant, entry)| {
            entry.race.as_ref().is_some_and(|race| {
                race.exit.is_some()
                    && self
                        .event_state
                        .entries
                        .get(participant)
                        .and_then(|live| live.race.as_ref())
                        .is_none_or(|live| live.exit != race.exit)
            })
        });
        let capacity_exceeded = out.rpcs.len()
            > nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.outbound.rpcs.len())
            || out.entries.len() > MAX_PENDING.saturating_sub(self.outbound.entries.len())
            || sections_needed > MAX_PENDING.saturating_sub(self.outbound.sections.len())
            || out.messages.len() > MAX_PENDING.saturating_sub(self.pending_content.len())
            || out.teleports.len() > MAX_PENDING.saturating_sub(self.pending_teleports.len())
            || out.speedwalls.len() + out.result_sections.len()
                > MAX_PENDING
                    .saturating_sub(self.pending_speedwalls.len() + self.speedwall_sections.len())
            || out.story.len() + tutorial_requests
                > MAX_PENDING.saturating_sub(self.story_pending.len());
        if capacity_exceeded {
            // A leave/DNF choice that needs more than one free section otherwise
            // retries forever while ambient producers keep the queue at
            // MAX_PENDING-1 (Spike circuitrace_005_nar: TimedOut every tick,
            // driver stuck in the race). Drop the oldest queued sections until
            // this exit fits; other deferred passes still wait for a drain.
            if exit_chosen {
                while sections_needed > MAX_PENDING.saturating_sub(self.outbound.sections.len()) {
                    if self.outbound.sections.pop_front().is_none() {
                        break;
                    }
                }
            }
            if out.rpcs.len()
                > nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.outbound.rpcs.len())
                || out.entries.len() > MAX_PENDING.saturating_sub(self.outbound.entries.len())
                || sections_needed > MAX_PENDING.saturating_sub(self.outbound.sections.len())
                || out.messages.len() > MAX_PENDING.saturating_sub(self.pending_content.len())
                || out.teleports.len() > MAX_PENDING.saturating_sub(self.pending_teleports.len())
                || out.speedwalls.len() + out.result_sections.len()
                    > MAX_PENDING.saturating_sub(
                        self.pending_speedwalls.len() + self.speedwall_sections.len(),
                    )
                || out.story.len() + tutorial_requests
                    > MAX_PENDING.saturating_sub(self.story_pending.len())
            {
                // Retry the same inputs and allocations after the queues drain.
                return Ok(());
            }
            if exit_chosen {
                tracing::warn!(
                    pending = self.outbound.sections.len(),
                    sections_needed,
                    "owned event exit made room in a full section queue"
                );
            }
        }
        let mut population = self.population.clone();
        if let Some(registrations) = out.registrations {
            let population = population.as_mut().ok_or(replication::Error::Shape)?;
            let before = population.registrations().clone();
            population.update_registrations(&before, registrations)?;
        }
        if full {
            state.active = active;
        }
        self.players = players;
        if let Some(ghosts) = out.logic_ghosts {
            self.logic_ghosts = ghosts;
        }
        self.participants = participants;
        let world_volumes = match world {
            Some((session, published, world_volumes)) => {
                self.scene_membership = session;
                self.published_membership = published;
                Some(world_volumes)
            }
            None => None,
        };
        self.event_state = state;
        for record in out.checkpoints {
            record.emit();
        }
        for record in out.rival_timeouts {
            record.emit();
        }
        for record in out.finished {
            record.emit();
        }
        for record in out.retired {
            record.emit();
        }
        // A new race's driving-style logic may reuse the ghost of the last
        // event's retired one; its banked totals must not stand in for the
        // new session's (`event_banked_properties`) when that session has not
        // started by the finish.
        for participant in &out.raced {
            self.scoring_state.retired_event.remove(participant);
        }
        if let Some(world_volumes) = world_volumes {
            self.world_volumes = world_volumes;
            self.activity_inside
                .retain(|(p, s), _| self.world_volumes.member(*p, *s));
        }
        if self.event_state.failed {
            self.events = None;
        }
        self.commit_event_start_sounds(&start_sounds);
        self.event_suspended = suspended;
        self.population = population;
        if let Some(rivals) = out.rivals {
            self.rival_population = Some(rivals);
        }
        if let Some(traffic) = out.traffic {
            self.traffic_population = Some(traffic);
        }
        if !out.entries.is_empty() || !out.speedwalls.is_empty() || !out.result_sections.is_empty()
        {
            self.event_barrier = Some(self.outbound.barrier());
        }
        self.pending_content.extend(out.messages);
        self.pending_speedwalls.extend(out.speedwalls);
        self.story_pending.extend(out.story);
        self.active_invitations.count_results(out.counted);
        self.active_invitations.fork_results(out.forked);
        if let Some((sessions, requests)) = tutorials {
            self.tutorials = sessions;
            for request in requests {
                if let crate::net::items::story::Action::Tutorial { key } = &request.action {
                    tracing::info!(
                        participant = request.participant,
                        key,
                        "tutorial completed by a reported result"
                    );
                }
                self.story_pending.push_back(request);
            }
        }
        // A scoring credit can commit before the next scoring tick retires
        // the drift score session. Its buffered updates must not follow the
        // event's committed deletion of that ghost into the world session.
        for section in sections
            .iter()
            .chain(&next_frame)
            .chain(out.entries.iter().map(|(s, _)| s))
        {
            for ghost in &section.deleted {
                if self
                    .scoring_state
                    .dirty
                    .get(ghost)
                    .is_some_and(|record| record.initial.is_none())
                {
                    self.scoring_state.dirty.remove(ghost);
                }
            }
        }
        // Whether the section queue ends with this step's own last frame.
        let step_tail = !sections.is_empty() && out.result_sections.is_empty();
        self.outbound.extend_sections(sections);
        let step_end = self.outbound.sections.len();
        for (section, progress) in out.result_sections {
            let stamp = self.outbound.push_marked_section(section);
            self.speedwall_sections.insert(stamp, progress);
        }
        let mut rpcs = out.rpcs;
        let following = rpcs.split_off(out.follow_from.unwrap_or(rpcs.len()).min(rpcs.len()));
        self.outbound.extend_rpcs(rpcs);
        self.event_discovery.commit_level(&out.discovery, false);
        self.outbound.extend_rpcs_after_sections(following);
        self.queue_entries(out.entries);
        let barrier = self.outbound.barrier();
        // A restart's relocation follows this pass's output (`restart`).
        for instance in self.event_state.restarts.values_mut() {
            instance.pass_committed(barrier);
        }
        self.pending_teleports
            .retain(|(_, c, _)| !out.withdrawn_teleports.contains(&c.participant));
        // Calls held for a withdrawn teleport left with this pass's calls
        // (`restart::advance`): the teleport never leaves.
        self.pending_teleport_calls.retain(|calls| {
            calls.sent_through.is_some() || !out.withdrawn_teleports.contains(&calls.participant)
        });
        self.pending_teleports
            .extend(out.teleports.into_iter().map(|c| (now_ms, c, barrier)));
        self.pending_teleport_calls.extend(out.teleport_calls);
        for request in completions {
            // The finished race's driving-style session banks first, so its
            // group leaves ahead of the completion's calls (E1288 R5). A
            // scoring fault disables scoring, never the completion.
            if request.event.is_some()
                && let Err(error) = self.bank_event_scoring(request.participant, now_ms)
            {
                tracing::warn!(
                    participant = request.participant,
                    ?error,
                    producer = "event driving-style bank",
                    reason = "retire before the completion refused",
                    "owned scoring rejected; scoring disabled for this session"
                );
                self.disable_scoring();
            }
            self.scoring_state.pending_awards.push_back(request);
        }
        for participant in released {
            self.held_alive.remove(&participant);
            self.alive_released_ms.insert(participant, now_ms);
        }
        // A started game mode retires the free-roam scoring participant in
        // its own frame (official amy-full-r2: 99,996 ms). Scoring stays best
        // effort: a fault disables scoring, never the event.
        let slots = self.outbound.sections.len();
        if let Err(error) = self.retire_event_free_roam_scoring(&started, now_ms) {
            tracing::warn!(
                ?error,
                "owned scoring rejected; scoring disabled for this session"
            );
            self.disable_scoring();
        } else if step_tail && slots == step_end {
            self.join_start_section(slots);
        }
        // A Restart retires the participant's data acquisition in the choice
        // pass (official E994 row 7001, one sample: deleted in the choice
        // frame). The scoring pass would retire it too (`desired_scoring`),
        // but only after the choice's entry left the listener.
        if let Err(error) = self.retire_restart_acquisition(&out.restarted, now_ms) {
            tracing::warn!(
                ?error,
                producer = "event restart",
                reason = "data acquisition retire at the choice refused",
                "owned scoring rejected; scoring disabled for this session"
            );
            self.disable_scoring();
        }
        // After the joins into the choice frame, still ahead of this pass's
        // calls and entries (one epoch: sections first, `outbound`).
        if let Some(section) = next_frame {
            self.outbound.push_section(section);
        }
        Ok(())
    }

    /// Move the deletions that the event start's scoring retire just queued
    /// as a section of their own into the section before it, the start
    /// step's last one, which creates the game mode. Every queued section
    /// is one host frame, and the official host deletes
    /// `drivingstylescoringparticipantlogic` in the frame that deletes the
    /// start-area logics, as this section does (observed, 38 of 38 starts in
    /// six official decodes, see `stage_event_start_sounds`; that frame
    /// creates the mode in 29 of them, E1026 at 99,996, 396,304, 663,296,
    /// 918,094, 1,098,694 and 1,528,303 ms, E994 run 02 at 95,893 and
    /// 275,790 ms); ours sent it one frame later (matrix amy-base: mode at
    /// 525,500 ms, deletion alone at 525,550 ms), which delayed the event's
    /// starting logics and the Rich Presence bool behind it.
    ///
    /// `slots` is the section count before the retire. The retire's section
    /// stays on its own when it carries records, when an entry or a call
    /// naming a deleted object stands between the two (`joinable_tail`), or
    /// when the step's frame cannot take the deletions (`packing::joined`).
    fn join_start_section(&mut self, slots: usize) {
        if slots == 0 || self.outbound.sections.len() != slots + 1 {
            return;
        }
        if !self
            .outbound
            .sections
            .back()
            .is_some_and(|own| own.records.is_empty() && !own.deleted.is_empty())
        {
            return;
        }
        let Some(own) = self.outbound.sections.pop_back() else {
            return;
        };
        let merged = self
            .outbound
            .joinable_tail(&own.deleted)
            .and_then(|tail| packing::joined(tail, &own.deleted));
        match (merged, self.outbound.sections.back_mut()) {
            (Some(merged), Some(tail)) => *tail = merged,
            _ => self.outbound.push_section(own),
        }
    }

    fn event_join(
        &self,
        content: &event_logic::Content,
        players: &Players,
        state: &mut State,
        participant: u16,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let world = players.objects();
        let event = content.event();
        if state.eligible.insert((participant, content.record_id())) {
            // Eligibility (E994: set at the participant's start, before free roam).
            for &serializer in &event.area_notifications {
                if self.map_owns_notification(content, serializer) {
                    continue;
                }
                out.rpcs.push(HostRpc::GameMode(
                    content.scene_call(world, serializer, 0, None)?,
                ));
            }
        }
        let (scene, selector) = world
            .scene_endpoint(event.scene_content_key, event.start_volume)
            .ok_or(replication::Error::UnknownObject)?;
        let serial = event_logic::call(world, scene, selector, 0, None, Arguments::None)?.serial;
        out.rpcs
            .push(HostRpc::WorldActivation(world_activation::Notification {
                endpoint: Endpoint {
                    scene,
                    selector,
                    serial,
                },
                participant: Some(participant),
                call: world_activation::Call::Subscribe {
                    token: START_VOLUME_TOKEN,
                    inside: false,
                },
            }));
        for &serializer in &event.scene_notifications {
            if self.map_owns_notification(content, serializer) {
                continue;
            }
            out.rpcs.push(HostRpc::GameMode(
                content.scene_call(world, serializer, 0, None)?,
            ));
        }
        state
            .entries
            .entry(participant)
            .or_default()
            .areas
            .entry(content.record_id())
            .or_default();
        tracing::info!(participant, "owned event start volume subscribed");
        Ok(())
    }

    fn event_part(
        &self,
        catalog: &Catalog,
        players: &mut Players,
        state: &mut State,
        suspended: &mut BTreeSet<u16>,
        participant: u16,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let map = !state.failed
            && state.map_travel_car(participant).is_some()
            && players.owns_participant(HOST_SELECTOR as u8, self.persona, participant);
        let mut kept = Entry::default();
        for content in catalog.iter().filter(|c| {
            state
                .entries
                .get(&participant)
                .is_some_and(|e| e.areas.contains_key(&c.record_id()))
        }) {
            if map && self.holds_start_volume(content, participant) {
                continue;
            }
            let event = content.event();
            if players.owns_participant(HOST_SELECTOR as u8, self.persona, participant) {
                let world = players.objects();
                let (scene, selector) = world
                    .scene_endpoint(event.scene_content_key, event.start_volume)
                    .ok_or(replication::Error::UnknownObject)?;
                let serial =
                    event_logic::call(world, scene, selector, 1, None, Arguments::None)?.serial;
                out.rpcs
                    .push(HostRpc::WorldActivation(world_activation::Notification {
                        endpoint: Endpoint {
                            scene,
                            selector,
                            serial,
                        },
                        participant: Some(participant),
                        call: world_activation::Call::Unsubscribe,
                    }));
                for &serializer in &event.scene_notifications {
                    if self.map_owns_notification(content, serializer) {
                        continue;
                    }
                    out.rpcs.push(HostRpc::GameMode(
                        content.scene_call(world, serializer, 1, None)?,
                    ));
                }
            }
        }
        // A restart's relocation leaves free roam without leaving the event:
        // the selected participant set (starting and telemetry children) of
        // the first launch stays until the accept replaces it (E994:
        // eventstartinglogic 695 and its telemetry child live from the launch
        // to the restarted accept at +16.295 s, row 7843).
        let relocating = !state.failed
            && state
                .restarts
                .get(&participant)
                .is_some_and(|r| r.event_id.is_some());
        if let Some(entry) = state.entries.get_mut(&participant) {
            let mut gone = Vec::new();
            for (id, mut area) in std::mem::take(&mut entry.areas) {
                if map
                    && catalog
                        .get(id)
                        .is_some_and(|c| self.holds_start_volume(c, participant))
                {
                    kept.areas.insert(id, area);
                } else {
                    gone.append(&mut area.area);
                    gone.append(&mut area.filters);
                }
            }
            if relocating {
                kept.selected_children = std::mem::take(&mut entry.selected_children);
                kept.selected = entry.selected;
            } else {
                gone.extend(
                    std::mem::take(&mut entry.selected_children)
                        .into_values()
                        .flatten(),
                );
            }
            if let Some(mut race) = entry.race.take() {
                let reason = if state.failed {
                    diagnostics::Retirement::StateFailed
                } else if relocating {
                    diagnostics::Retirement::RestartRelocation
                } else {
                    diagnostics::Retirement::ParticipantInactive
                };
                out.retired
                    .push(diagnostics::Retired::capture(participant, &race, reason));
                let content = catalog
                    .get(race.event_id)
                    .ok_or(replication::Error::UnknownObject)?;
                let event = content.event();
                self.event_ai_stop(content, players, &mut race, None, out)?;
                // Racers of a chosen restart whose mode never left.
                out.deleted
                    .extend(self.event_ai_departed(players, &mut race)?);
                gone.extend(race.logics.values());
                gone.extend(race.scene);
                gone.extend(race.sequence.map(|(_, g, _)| g));
                gone.push(race.game_mode);
                suspended.remove(&participant);
                if players.owns_participant(HOST_SELECTOR as u8, self.persona, participant) {
                    release_goals(players, self.persona, participant, race.goals, out);
                    // Leaving free roam mid-race clears the flags at once (local
                    // policy; no official departure was observed).
                    if race.flags {
                        for index in 0..event.game_mode_notifications.len() {
                            out.rpcs.push(HostRpc::GameMode(content.flag_call(
                                players.objects(),
                                index,
                                1,
                            )?));
                        }
                    }
                }
            }
            gone.retain(|g| players.objects().get(*g).is_some());
            players.remove_entities(&gone)?;
            out.deleted.extend(gone);
        }
        // A release held for a pursuit leaves with free roam (CONSTRUCTED,
        // local policy: no official departure while held).
        if let Some(held) = state.held.remove(&participant) {
            let gone: Vec<u16> = held
                .presence
                .into_iter()
                .filter(|g| players.objects().get(*g).is_some())
                .collect();
            players.remove_entities(&gone)?;
            out.deleted.extend(gone);
        }
        // A late crossing for a released volume finds no area. Kept filters
        // still belong to this participant and keep their actual inside state.
        let retained = kept.areas.len();
        kept.retained = retained > 0;
        state.entries.remove(&participant);
        if !kept.areas.is_empty() || !kept.selected_children.is_empty() {
            state.entries.insert(participant, kept);
        }
        // A map trip drops the old selection, but an already released mode
        // still owes its delayed flag clears to the original scene.
        state.steps.retain(|(_, p, step)| {
            *p != participant || map && matches!(step, Step::Flag { method: 1, .. })
        });
        tracing::info!(
            participant,
            retained,
            "owned event start volumes reconciled after departure"
        );
        Ok(())
    }

    /// One participant's start areas against what is available now.
    ///
    /// Each changed event sends its own pending map notification
    /// (`notifications`, the changes the map left to this pass: only in a pass
    /// that swaps start areas, `event_area_notifications`) and then its
    /// start-volume call. Events on one scene go in the order of their map
    /// notifications on that scene (the lower selector first), in the places
    /// the catalog gives that scene's events; whether the event is joined or
    /// released does not decide the order.
    ///
    /// OBSERVED, 38 of 38 official swaps of one start area for another on
    /// one scene for the driver, in 37 host rows (mro-easy 2138.865 s holds
    /// two scenes' swaps; mro-easy 16, manu-easy 6, spike-circuit 8, E1026 6,
    /// E1285 2; 21 release an ordinary event for its narrative variant, 17
    /// the reverse): each swap is `N(K) V(a) N(K+1) V(b)`, the ordinary variant's notification (selector K) and volume,
    /// then the narrative variant's (K+1), in both directions. mro-easy
    /// 477.848 s (DriftTrial_023_NAR won): s11 m0, s59 m0 a37, s12 m1, s32
    /// m1; manu-easy 1033.090 s (the same pair offered): s11 m1, s59 m1, s12
    /// m0, s32 m0 a37; mro-easy 2853.678 s and 3041.280 s (Time_Trial_020):
    /// s14 m1, s79 m1, s15 m0, s47 m0 a37 and s14 m0, s79 m0 a37, s15 m1, s47
    /// m1. What orders the two in the host is untraced; the rule is read from
    /// the rows. Proposal
    /// `specs/proposals/start-areas-swap-in-notification-order.md`.
    #[allow(clippy::too_many_arguments)]
    fn event_reconcile_areas(
        &self,
        catalog: &Catalog,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        available: impl Fn(&event_logic::Content) -> bool,
        notifications: &BTreeMap<nfs_content::events::discovery::Endpoint, bool>,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let subscribed = |state: &State, content: &event_logic::Content| {
            state
                .entries
                .get(&participant)
                .is_some_and(|e| e.areas.contains_key(&content.record_id()))
        };
        let changed: Vec<_> = catalog
            .iter()
            .filter(|c| available(c) != subscribed(state, c))
            .collect();
        for content in start_area_order(catalog, players.objects(), changed) {
            for &site in catalog.notifications(content.record_id()) {
                let Some(&enabled) = notifications.get(&site) else {
                    continue;
                };
                if out.discovery.iter().any(|(sent, _)| *sent == site) {
                    continue;
                }
                out.rpcs
                    .extend(Self::discovery_call(players.objects(), site, enabled)?);
                out.discovery.push((site, enabled));
            }
            if available(content) {
                self.event_join(content, players, state, participant, out)?;
            } else {
                self.event_unsubscribe(content, players, state, participant, out)?;
            }
        }
        Ok(())
    }

    /// An unlock change releases only this start area's subscriptions and
    /// prompts. A running race keeps its independent lifecycle and cleanup.
    fn event_unsubscribe(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let Some(area) = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.areas.remove(&content.record_id()))
        else {
            return Ok(());
        };
        let event = content.event();
        if players.owns_participant(HOST_SELECTOR as u8, self.persona, participant) {
            let world = players.objects();
            let (scene, selector) = world
                .scene_endpoint(event.scene_content_key, event.start_volume)
                .ok_or(replication::Error::UnknownObject)?;
            let serial =
                event_logic::call(world, scene, selector, 1, None, Arguments::None)?.serial;
            out.rpcs
                .push(HostRpc::WorldActivation(world_activation::Notification {
                    endpoint: Endpoint {
                        scene,
                        selector,
                        serial,
                    },
                    participant: Some(participant),
                    call: world_activation::Call::Unsubscribe,
                }));
            for &serializer in event
                .scene_notifications
                .iter()
                .chain(&event.area_notifications)
            {
                if !self.map_owns_notification(content, serializer) {
                    out.rpcs.push(HostRpc::GameMode(
                        content.scene_call(world, serializer, 1, None)?,
                    ));
                }
            }
        }
        let gone: Vec<_> = area
            .area
            .into_iter()
            .chain(area.filters)
            .filter(|&g| players.objects().get(g).is_some())
            .collect();
        players.remove_entities(&gone)?;
        out.deleted.extend(gone);
        state.eligible.remove(&(participant, content.record_id()));
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn event_input(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        suspended: &mut BTreeSet<u16>,
        input: Input,
        now_ms: u64,
        now: f64,
        out: &mut Out,
        completions: &mut Vec<AwardRequest>,
    ) -> Result<(), replication::Error> {
        match input {
            Input::Logic(Message::Reached { event, target, .. }) => {
                let Some((&participant, entry)) = state.entries.iter().find(|(_, e)| {
                    e.areas
                        .get(&content.record_id())
                        .is_some_and(|a| a.area.contains(&target.ghost))
                        || e.race.as_ref().is_some_and(|r| {
                            r.sequence.is_some_and(|(_, g, _)| g == target.ghost)
                                || r.logics.values().any(|g| *g == target.ghost)
                        })
                }) else {
                    return Ok(());
                };
                let showing = entry
                    .areas
                    .get(&content.record_id())
                    .and_then(|a| a.area.get(1))
                    == Some(&target.ghost);
                let idle = entry.race.is_none() && !state.restarts.contains_key(&participant);
                let choice = entry.race.as_ref().map(|r| {
                    (
                        r.logics.get(&Logic::Restart).copied(),
                        r.logics.get(&Logic::Leave).copied(),
                        r.exit.is_some(),
                    )
                });
                match event {
                    START if showing && idle => self.event_start(
                        content,
                        players,
                        state,
                        suspended,
                        participant,
                        now_ms,
                        now,
                        out,
                    ),
                    INTRO_READY | DRIFT_INTRO_READY | DRAG_INTRO_READY | OUTRO_READY => {
                        let entry = state
                            .entries
                            .get_mut(&participant)
                            .ok_or(replication::Error::Shape)?;
                        let Some(race) = entry.race.as_mut() else {
                            return Ok(());
                        };
                        // The client repeats the ready event every frame until
                        // the sequence goes (E1288: 11 copies); repeats after the
                        // Stop, including after the outro fallback's, are silent.
                        let mut stopped_outro = None;
                        if let Some((which, ghost, stopping)) = race.sequence.as_mut()
                            && *ghost == target.ghost
                            && !*stopping
                            && match *which {
                                Sequence::Intro => event == content.intro_ready(),
                                Sequence::Outro => event == OUTRO_READY,
                                Sequence::Countdown => false,
                            }
                        {
                            *stopping = true;
                            out.rpcs.push(HostRpc::SequenceStop(Stop {
                                sequence: *ghost,
                                serial: Serial::new(1).ok_or(replication::Error::Shape)?,
                            }));
                            tracing::info!(
                                participant,
                                sequence = *ghost,
                                "owned event sequence played; stopping it"
                            );
                            if *which == Sequence::Outro {
                                stopped_outro = Some(*ghost);
                            }
                        }
                        if stopped_outro.is_some() {
                            self.submit_opening_result(
                                content,
                                players,
                                race,
                                participant,
                                now_ms,
                                out,
                            )?;
                        }
                        if let Some(sequence) = stopped_outro {
                            state.steps.push_back((
                                now_ms + OUTRO_COMPLETION_MS,
                                participant,
                                Step::OutroCompletionDeadline { sequence },
                            ));
                        }
                        Ok(())
                    }
                    RESTART | LEAVE => {
                        let Some((restart, leave, exiting)) = choice else {
                            return Ok(());
                        };
                        let (exit, wanted) = if event == RESTART {
                            (Exit::Restart, restart)
                        } else {
                            (Exit::Abandon, leave)
                        };
                        if wanted != Some(target.ghost) || exiting {
                            return Ok(());
                        }
                        if exit == Exit::Restart && self.pursuit.holds_racer(participant) {
                            tracing::info!(
                                participant,
                                event_id = content.record_id(),
                                reason = "active pursuit",
                                "owned event restart refused"
                            );
                            return Ok(());
                        }
                        // One relocation per participant at a time, within the
                        // session bound: a further request changes nothing.
                        if exit == Exit::Restart
                            && (state.restarts.contains_key(&participant)
                                || state.restarts.len() >= MAX_ENTRIES)
                        {
                            tracing::warn!(
                                participant,
                                producer = "event restart",
                                reason = "a relocation is already running or the bound is reached",
                                running = state.restarts.len(),
                                "owned event restart refused"
                            );
                            return Ok(());
                        }
                        self.event_exit(
                            content,
                            players,
                            state,
                            suspended,
                            participant,
                            exit,
                            now_ms,
                            out,
                        )
                    }
                    _ => Ok(()),
                }
            }
            Input::Logic(_) | Input::MapTravel { .. } | Input::Busted { .. } => Ok(()),
            Input::Rpc(bytes, bits) => {
                let body = BitSpan::new(&bytes, 0, bits).map_err(|_| replication::Error::Shape)?;
                self.event_rpc(
                    content,
                    players,
                    state,
                    suspended,
                    body,
                    now_ms,
                    now,
                    out,
                    completions,
                )
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn event_rpc(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        suspended: &mut BTreeSet<u16>,
        body: BitSpan<'_>,
        now_ms: u64,
        now: f64,
        out: &mut Out,
        completions: &mut Vec<AwardRequest>,
    ) -> Result<(), replication::Error> {
        let event = content.event();
        // A malformed or foreign client call is logged and ignored: it never
        // advances the event and never ends it.
        let ignore = |what: &str| {
            tracing::info!(what, "owned event ignored a client call");
            Ok(())
        };
        let Some((refs, selector, method, bits)) = route(body) else {
            return ignore("undecodable envelope");
        };
        let world = players.objects();
        let scene = world.scene(event.scene_content_key);
        let start_selector = world
            .scene_endpoint(event.scene_content_key, event.start_volume)
            .map(|(_, s)| s);
        // Start-volume crossing: [scene, participant], f64 time, token, padding.
        if refs.first().copied() == scene
            && Some(selector) == start_selector
            && matches!(method, 2 | 3)
        {
            let &[_, participant] = refs.as_slice() else {
                return ignore("start crossing references");
            };
            if bits != 103
                || !players.owns_participant(HOST_SELECTOR as u8, self.persona, participant)
            {
                return ignore("start crossing shape or owner");
            }
            if method == 2
                && let Some(trip) = state.restarts.get(&participant)
                && let Some((location, ready)) = trip.map_crossing()
            {
                let Ok(Some(crossing)) = world_activation::Crossing::decode(body) else {
                    return ignore("map arrival crossing shape");
                };
                let selected = self
                    .events
                    .as_ref()
                    .and_then(|c| c.availability())
                    .and_then(|availability| {
                        availability.start_location(nfs_content::events::discovery::Endpoint {
                            scene_key: event.scene_content_key,
                            serializer: event.start_volume,
                        })
                    });
                if !ready
                    || crossing.token != START_VOLUME_TOKEN
                    || selected != Some(location)
                    || self.world_cars.get(&trip.car) != Some(&(participant, true))
                    || self
                        .pending_teleports
                        .iter()
                        .any(|(_, t, _)| t.participant == participant)
                {
                    return ignore("unmatched map arrival crossing");
                }
            }
            return self.event_area(content, players, state, participant, method == 2, out);
        }
        // Checkpoint crossing: [scene, car], f64 time.
        if matches!(method, 2 | 3)
            && event.game_mode.checkpoints.iter().any(|&(key, slot)| {
                world.scene_endpoint(key, slot) == refs.first().map(|&scene| (scene, selector))
            })
        {
            let Ok(Some(crossing)) = Crossing::decode(body) else {
                return ignore("checkpoint crossing shape");
            };
            if !crossing.inside {
                return Ok(());
            }
            let Some((&participant, _)) = state.entries.iter().find(|(_, e)| {
                e.race.as_ref().is_some_and(|r| {
                    matches!(r.phase, Phase::Racing | Phase::Outro)
                        && !matches!(r.exit, Some(Exit::Restart | Exit::Abandon | Exit::TimedOut))
                        && (r.car == crossing.vehicle
                            || r.ai.as_ref().is_some_and(|grid| {
                                grid.racers.members.iter().any(|m| {
                                    m.ids.vehicle == crossing.vehicle
                                        && players.ai_ids(
                                            HOST_SELECTOR as u8,
                                            self.persona,
                                            m.selection.car_key,
                                        ) == Some(m.ids)
                                })
                            }))
                })
            }) else {
                return Ok(());
            };
            return self.event_checkpoint(
                content,
                players,
                state,
                suspended,
                participant,
                crossing,
                now_ms,
                now,
                out,
                completions,
            );
        }
        let Some(&first) = refs.first() else {
            return Ok(());
        };
        if let Some(owner) = Self::drag_goal_owner(state, first)
            && selector == 0
            && method == 0
        {
            return self.event_drag_goal(content, players, state, owner, first, now_ms, out);
        }
        let Some((participant, game_mode, awaiting, sequence)) =
            state.entries.iter().find_map(|(&p, e)| {
                e.race
                    .as_ref()
                    .filter(|r| {
                        r.game_mode == first || r.sequence.is_some_and(|(_, g, _)| g == first)
                    })
                    .map(|r| (p, r.game_mode, r.awaiting_leave, r.sequence))
            })
        else {
            return Ok(());
        };
        if first == game_mode
            && matches!(method, 2 | 3)
            && let Some(states) = content.drag_states()
        {
            let layout = &event.game_mode.layout;
            let filter = states
                .lanes
                .filters
                .iter()
                .copied()
                .find(|&f| event_logic::selector(layout, f).ok() == Some(selector));
            let (Some(filter), &[_, reporter]) = (filter, refs.as_slice()) else {
                return ignore("drag lane report");
            };
            if bits != 103 || reporter != participant {
                return ignore("drag lane report shape or owner");
            }
            return self.event_drag_lane(content, state, participant, filter, method == 2, now_ms);
        }
        if first == game_mode {
            let Ok(Some(leave)) = Leave::decode(body) else {
                return ignore("game-mode call");
            };
            if leave.participant != participant || !awaiting {
                return Ok(());
            }
            return self.event_left(content, players, state, participant, now_ms, out);
        }
        let Ok(completed) = Completed::decode(body) else {
            return ignore("sequence call");
        };
        if completed.participant != participant {
            return ignore("sequence completion by another participant");
        }
        let Some((which, ghost, stopping)) = sequence else {
            return Ok(());
        };
        // A completion counts once the sequence is stopping: from its creation
        // for a countdown that is over as it starts, after the host's Stop
        // otherwise. A repeated or late completion finds no sequence.
        if ghost != completed.sequence || !stopping {
            return Ok(());
        }
        match which {
            Sequence::Intro => self.event_intro_done(
                content,
                players,
                state,
                participant,
                ghost,
                now_ms,
                now,
                out,
            ),
            Sequence::Countdown => {
                self.event_countdown_done(players, state, participant, ghost, out)
            }
            Sequence::Outro => self.event_outro_done(
                content,
                players,
                state,
                suspended,
                participant,
                ghost,
                now_ms,
                out,
            ),
        }
    }

    fn event_area(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        inside: bool,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let Some(entry) = state.entries.get_mut(&participant) else {
            return Ok(());
        };
        let racing = entry.race.is_some();
        let Some(area) = entry.areas.get_mut(&content.record_id()) else {
            return Ok(());
        };
        if area.inside == inside {
            return Ok(());
        }
        area.inside = inside;
        if inside && !racing && !self.event_available(content, participant) {
            // A start area held only by the start-volume program (the event
            // is not visible to this driver) offers no start in free roam:
            // nothing is created, as before such areas were held. Not
            // observed officially either way; the race-time answer below is.
            return Ok(());
        }
        if inside {
            let mut creations = Vec::new();
            if !racing {
                for name in [
                    names::START_AREA,
                    names::SHOW_START,
                    names::SHOW_PARTICIPANTS,
                ] {
                    let layout = content.logic(Owner::Scene, name, 0)?;
                    creations.push(content.area_logic(layout, players.objects(), participant)?);
                }
            }
            let mut filters = vec![content.logic(Owner::Scene, names::EXTERNAL_FILTER, 0)?];
            filters.extend(content.linked());
            for layout in filters {
                creations.push(content.area_logic(layout, players.objects(), participant)?);
            }
            let records = players.spawn_entities(creations, content.creation_content())?;
            let split = if racing { 0 } else { 3 };
            area.area = records[..split].iter().map(|r| r.id).collect();
            area.filters = records[split..].iter().map(|r| r.id).collect();
            tracing::info!(participant,event=content.event().game_mode_id, area = ?area.area, filters = ?area.filters, "owned event start area entered");
            out.records.extend(records);
        } else {
            let mut gone = std::mem::take(&mut area.filters);
            if !racing {
                gone.append(&mut area.area);
            }
            players.remove_entities(&gone)?;
            tracing::info!(participant, deleted = ?gone, "owned event start area left");
            out.deleted.extend(gone);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn event_start(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        suspended: &mut BTreeSet<u16>,
        participant: u16,
        now_ms: u64,
        now: f64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        if !self.event_available(content, participant) {
            return Ok(());
        }
        if self.participants.stage(participant) == Some(nfs_world::participants::Stage::Crashing) {
            return Ok(());
        }
        let car = self
            .world_cars
            .iter()
            .find(|(_, (p, ready))| *p == participant && *ready)
            .map(|(car, _)| *car)
            .ok_or(replication::Error::Unsupported)?;
        let ai = self.event_grid(content, players, state, out)?;
        let drag = content.family() == event_logic::Family::Drag;
        if drag
            && state.entries.get(&participant).is_some_and(|e| {
                !e.selected_children.contains_key(&content.record_id())
                    && e.selected_children.len() >= nfs_content::events::discovery::MAX_EVENTS
            })
        {
            return Err(replication::Error::Bound);
        }
        // A drag allocates its events-scene logics around its mode, as both
        // official drags do: `eventstartinglogic` and
        // `eventlogictelemetrylogic` below the mode, `participantingamemodelogic`
        // right after it (E1285 #1790, #1791, mode #1792, #1793; outlaw-drag
        // 001 #3862, #3863, #3864, #3865). Both create them in the frame after
        // the mode's, as the Started step does for the other families: they
        // leave in the pass's next frame (`Out::next_frame_records`).
        let mut scene = Vec::new();
        if drag {
            let mut creations = Vec::new();
            for name in [names::STARTING, names::LOGIC_TELEMETRY] {
                let layout = content.logic(Owner::Scene, name, 0)?;
                creations.push(content.area_logic(layout, players.objects(), participant)?);
            }
            scene = players.spawn_entities(creations, content.creation_content())?;
        }
        let gm = content.game_mode(players.objects(), participant, now)?;
        let gm_record = players
            .spawn_entities(vec![gm], content.creation_content())?
            .remove(0);
        let game_mode = gm_record.id;
        if drag {
            let in_game = content.scene_logic_creation(
                names::IN_GAME_MODE,
                players.objects(),
                participant,
            )?;
            scene.extend(players.spawn_entities(vec![in_game], content.creation_content())?);
        }
        let mut creations = Vec::new();
        // A touge's participant set is created with the intro and goes at
        // its end (official MRO runs 1-6, outlaw touge 002 and Amy touge 010:
        // addsetparticipantnoevent beside genericintroparticipantlogic in
        // the mode's frame, deleted with it in the countdown frame); the
        // other families create theirs in the countdown frame (E1288 R5).
        // Their order inside the frame is not grounded: MRO (88.639 s) and
        // outlaw (80.498 s) send the set first, Amy touge 010 (1932.399 s)
        // the intro's participant logic first; this host sends the set first.
        // A drag allocates its own logics, the telemetry, the intro
        // participant, the restart and the leave logic with its mode, ahead
        // of the intro, as both official drags do (E1285 check #1794 ..
        // perfect-launch #1798, telemetry #1799, intro participant #1800,
        // restart #1801, leave #1802, intro #1803; outlaw-drag 001 #3866 ..
        // #3870, #3871, #3872, #3873, #3874, intro #3875). Their deletions go
        // out in ascending ghost id (`drag_race`), so this allocation is the
        // pre-game frame's official order. The captures split these
        // creations differently over the join frame and the next (E1285
        // leave and forcemanualgb in the join frame, outlaw-drag 001 restart
        // and leave); here all go in the join frame.
        let first = if content.family().set_with_intro() {
            Logic::present(
                content.family(),
                &[Logic::Sound, Logic::AddSet(0), Logic::Intro],
            )
        } else if content.family() == event_logic::Family::Drag {
            Logic::present(
                content.family(),
                &[
                    Logic::Sound,
                    Logic::CheckLocal,
                    Logic::Fpp,
                    Logic::FailedStart,
                    Logic::ForceManual,
                    Logic::PerfectLaunch,
                    Logic::Telemetry,
                    Logic::Intro,
                    Logic::Restart,
                    Logic::Leave,
                ],
            )
        } else {
            Logic::present(content.family(), &[Logic::Sound, Logic::Intro])
        };
        for &logic in &first {
            let (name, occurrence) = logic
                .name(content.family())
                .ok_or(replication::Error::Shape)?;
            let layout = content.logic(Owner::GameMode, name, occurrence)?;
            creations.push(content.game_mode_logic(
                layout,
                players.objects(),
                participant,
                game_mode,
                None,
            )?);
        }
        let mut records = vec![gm_record];
        records.extend(players.spawn_entities(creations, content.creation_content())?);
        let intro = content.sequence_creation(
            content.intro_sequence(),
            players.objects(),
            participant,
            game_mode,
        )?;
        let intro = players
            .spawn_entities(vec![intro], content.creation_content())?
            .remove(0);
        // The start area's pursuit instance game mode, one frame after the
        // event's own (official TT020: 2899.198 and 2899.277).
        instance_mode::create(
            content,
            players,
            &mut state.instances,
            participant,
            game_mode,
            now,
            out,
        )?;
        let entry = state
            .entries
            .get_mut(&participant)
            .ok_or(replication::Error::Shape)?;
        let mut gone: Vec<_> = entry
            .areas
            .values_mut()
            .flat_map(|a| a.area.drain(..))
            .collect();
        // GetParticipantsForEvent clears its previous selection before adding
        // the selected participants again. Other events keep their own sets.
        gone.extend(
            entry
                .selected_children
                .remove(&content.record_id())
                .into_iter()
                .flatten(),
        );
        players.remove_entities(&gone)?;
        let logics: BTreeMap<_, _> = first
            .iter()
            .copied()
            .zip(records[1..].iter().map(|r| r.id))
            .collect();
        entry.selected = Some(content.record_id());
        let race_scene = match scene.as_slice() {
            [starting, telemetry, in_game] => {
                entry
                    .selected_children
                    .insert(content.record_id(), [starting.id, telemetry.id]);
                vec![in_game.id]
            }
            _ => Vec::new(),
        };
        out.next_frame_records.extend(scene);
        state.steps.retain(|(_, p, _)| *p != participant);
        state.starts = state.starts.wrapping_add(1);
        let start_token = state.starts;
        entry.race = Some(Race {
            event_id: content.record_id(),
            game_mode,
            car,
            phase: Phase::Intro,
            logics,
            scene: race_scene,
            started: false,
            sequence: Some((Sequence::Intro, intro.id, false)),
            start: None,
            next: 0,
            lap: 1,
            progress: None,
            deadline: None,
            finish: None,
            pending_outro: None,
            speedwall: None,
            credit_batch: None,
            credit_committed: false,
            story: None,
            reporting_started: false,
            result_submitted_ms: None,
            outro_story_ms: None,
            exit: None,
            awaiting_leave: false,
            busted: false,
            goals: Vec::new(),
            flags: true,
            ai,
            standings: None,
            holding: None,
            laps: time_attack::Laps::default(),
            board: None,
            splits: None,
            telemetry_started: false,
            route: None,
            next_pacing: 0,
            drag: None,
            held_fires: Vec::new(),
            start_token,
            top_speed: None,
        });
        records.push(intro);
        event_flags(content, players, state, participant, 0, now_ms, out)?;
        suspended.insert(participant);
        state
            .steps
            .push_back((now_ms + FOLLOW_MS, participant, Step::Started));
        state
            .steps
            .push_back((now_ms + INTRO_FALLBACK_MS, participant, Step::IntroFallback));
        if let Some(switch) = content.intro_scripted()?.and_then(|s| s.switch.as_ref()) {
            state.steps.push_back((
                now_ms + u64::from(switch.at_ms),
                participant,
                Step::IntroSwitch,
            ));
        }
        tracing::info!(participant, game_mode, car, deleted = ?gone, "owned event started; intro sequence created");
        out.records.extend(records);
        out.deleted.extend(gone);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn event_step(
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
        let event = content.event();
        if let Step::Flag { method, index, .. } = step {
            out.rpcs.push(HostRpc::GameMode(content.flag_call(
                players.objects(),
                index,
                method,
            )?));
            return Ok(());
        }
        if matches!(
            step,
            Step::DragLane
                | Step::DragApproach
                | Step::DragAiBurnoutEnd
                | Step::DragBurnout
                | Step::DragStart
                | Step::DragCountdown
        ) {
            return self.event_drag_step(
                content,
                players,
                state,
                suspended,
                participant,
                step,
                now_ms,
                now,
                out,
            );
        }
        // The race enables its route's checkpoints in this step. A left
        // event's pending disables on the same route go first, so every
        // enable has one disable before the next (`teardown`).
        if step == Step::Started {
            state.flush_teardown_disables(&event.game_mode.checkpoints, out);
        }
        let Some(entry) = state.entries.get_mut(&participant) else {
            return Ok(());
        };
        let Some(race) = entry.race.as_mut() else {
            return Ok(());
        };
        let game_mode = race.game_mode;
        if players.objects().get(game_mode).is_none() {
            return Ok(());
        }
        let world_call = |players: &Players,
                          state: Gm,
                          method: u32,
                          reference: Option<u16>,
                          arguments: Arguments| {
            content.state_call(
                players.objects(),
                game_mode,
                state,
                method,
                reference,
                arguments,
            )
        };
        let mut follow = None;
        let mut later = Vec::new();
        match step {
            Step::Started => {
                if race.started {
                    return Ok(());
                }
                race.started = true;
                // A drag allocated these with its mode (`event_start`).
                if race.scene.is_empty() {
                    if entry.selected_children.len() >= nfs_content::events::discovery::MAX_EVENTS {
                        return Err(replication::Error::Bound);
                    }
                    let mut creations = Vec::new();
                    for name in [names::STARTING, names::LOGIC_TELEMETRY] {
                        let layout = content.logic(Owner::Scene, name, 0)?;
                        creations.push(content.area_logic(
                            layout,
                            players.objects(),
                            participant,
                        )?);
                    }
                    creations.push(content.scene_logic_creation(
                        names::IN_GAME_MODE,
                        players.objects(),
                        participant,
                    )?);
                    let scene = players.spawn_entities(creations, content.creation_content())?;
                    entry
                        .selected_children
                        .insert(content.record_id(), [scene[0].id, scene[1].id]);
                    race.scene = vec![scene[2].id];
                    out.records.extend(scene);
                }
                // A drag created these with its mode (`event_start`).
                let first: Vec<Logic> = [Logic::Telemetry, Logic::Restart, Logic::Leave]
                    .into_iter()
                    .filter(|l| !race.logics.contains_key(l))
                    .collect();
                let mut gm_creations = Vec::new();
                for &logic in &first {
                    let (name, occurrence) = logic
                        .name(content.family())
                        .ok_or(replication::Error::Shape)?;
                    let layout = content.logic(Owner::GameMode, name, occurrence)?;
                    gm_creations.push(content.game_mode_logic(
                        layout,
                        players.objects(),
                        participant,
                        game_mode,
                        None,
                    )?);
                }
                let gm_logics = players.spawn_entities(gm_creations, content.creation_content())?;
                for (logic, record) in first.into_iter().zip(&gm_logics) {
                    race.logics.insert(logic, record.id);
                }
                out.records.extend(gm_logics);
                // The instance launcher learns its mode first (official
                // TT020 2900.077: `s3 m4` then `s60 m4`).
                if let Some(call) = instance_mode::launcher_call(
                    content,
                    players.objects(),
                    &state.instances,
                    participant,
                    game_mode,
                )? {
                    out.rpcs.push(HostRpc::GameMode(call));
                }
                // The launcher learns its game mode; the route's checkpoints enable.
                out.rpcs.push(HostRpc::GameMode(event_logic::call(
                    players.objects(),
                    players
                        .objects()
                        .scene(event.scene_content_key)
                        .ok_or(replication::Error::UnknownObject)?,
                    players
                        .objects()
                        .scene_endpoint(event.scene_content_key, event.launcher)
                        .ok_or(replication::Error::UnknownObject)?
                        .1,
                    4,
                    Some(game_mode),
                    Arguments::None,
                )?));
                for &(key, serializer) in &event.game_mode.checkpoints {
                    let (scene, selector) = players
                        .objects()
                        .scene_endpoint(key, serializer)
                        .ok_or(replication::Error::UnknownObject)?;
                    out.rpcs.push(HostRpc::GameMode(event_logic::call(
                        players.objects(),
                        scene,
                        selector,
                        0,
                        None,
                        Arguments::None,
                    )?));
                }
                // The intro drives the car to its waypoint under AI control (E997).
                if race.phase == Phase::Intro
                    && let Some(goals) = content.intro_goals()?
                {
                    match players.start_controlled_goals(
                        HOST_SELECTOR as u8,
                        self.persona,
                        participant,
                        goals,
                    ) {
                        Ok(records) => {
                            race.goals =
                                records[..records.len() - 1].iter().map(|r| r.id).collect();
                            tracing::info!(participant, goals = ?race.goals, "owned event intro goals assigned; the Actor drives to the waypoint");
                            out.records.extend(records);
                        }
                        Err(error) => {
                            tracing::warn!(
                                participant,
                                ?error,
                                "owned event intro goals not assigned"
                            )
                        }
                    }
                }
                // A cinematic intro holds the car with scripted inputs instead
                // (official drift trial 023 and contest 029).
                if race.phase == Phase::Intro
                    && race.goals.is_empty()
                    && let Some(scripted) = content.intro_scripted()?
                {
                    let goal = event_logic::Content::scripted_goal(&scripted.first)?;
                    match players.start_controlled_goals(
                        HOST_SELECTOR as u8,
                        self.persona,
                        participant,
                        vec![goal],
                    ) {
                        Ok(records) => {
                            race.goals =
                                records[..records.len() - 1].iter().map(|r| r.id).collect();
                            tracing::info!(participant, goals = ?race.goals, "owned event intro scripted inputs assigned");
                            out.records.extend(records);
                        }
                        Err(error) => tracing::warn!(
                            participant,
                            ?error,
                            "owned event intro scripted inputs not assigned"
                        ),
                    }
                }
                // The opponents get their intro goals after the driver's
                // (proposal `opponent-intro-goals-follow-their-cars`).
                if race.ai.is_some() {
                    later.push((
                        now_ms + FOLLOW_MS,
                        Step::OpponentIntro {
                            start: race.start_token,
                        },
                    ));
                }
                // The game mode starts after the launcher's call and the
                // opponents' joins (E1288 R11).
                follow = Some((now_ms + TELEMETRY_START_MS, Step::TelemetryStart));
            }
            Step::TelemetryStart => {
                // Once per game mode, on its own live telemetry logic. A left
                // or exited race has no telemetry logic and fires nothing.
                let Some(&telemetry) = race.logics.get(&Logic::Telemetry) else {
                    return Ok(());
                };
                if race.telemetry_started || players.objects().get(telemetry).is_none() {
                    return Ok(());
                }
                let (event, entity) = content.telemetry_start_fire()?;
                out.rpcs.push(HostRpc::Event(nfs_world::logic::Fire {
                    events: nfs_world::logic::Events::one(event),
                    player: None,
                    target: nfs_world::logic::EntityRef {
                        ghost: telemetry,
                        entity,
                    },
                }));
                race.telemetry_started = true;
                tracing::info!(
                    participant,
                    game_mode,
                    telemetry,
                    "owned event game mode started; telemetry fired"
                );
            }
            Step::CountdownStop { ghost } => {
                if let Some((Sequence::Countdown, live, stopping)) = race.sequence.as_mut()
                    && *live == ghost
                    && !*stopping
                {
                    *stopping = true;
                    out.rpcs.push(HostRpc::SequenceStop(Stop {
                        sequence: ghost,
                        serial: Serial::new(1).ok_or(replication::Error::Shape)?,
                    }));
                    tracing::info!(
                        participant,
                        sequence = ghost,
                        "owned event countdown deadline passed; stopping it"
                    );
                }
            }
            Step::CountdownFallback { ghost } => {
                if matches!(race.sequence, Some((Sequence::Countdown, live, _)) if live == ghost) {
                    race.sequence = None;
                    if players.objects().get(ghost).is_some() {
                        players.remove_entities(&[ghost])?;
                        out.deleted.push(ghost);
                    }
                    tracing::warn!(
                        participant,
                        sequence = ghost,
                        producer = "event countdown",
                        reason = "the client never reported the countdown completed",
                        waited_ms = COUNTDOWN_COMPLETE_FALLBACK_MS,
                        "owned event countdown completion fallback; deleting the countdown"
                    );
                }
            }
            Step::Racing => {
                if race.phase != Phase::Countdown {
                    return Ok(());
                }
                let deadline = now + f64::from(event.dnf_timeout);
                race.deadline = Some(deadline);
                race.phase = Phase::Racing;
                self.event_ai_start(content, race, now_ms)?;
                let car = self.event_car_id(race.car);
                if car.is_none() {
                    tracing::warn!(
                        participant,
                        car = race.car,
                        "owned event car without a blueprint; car ID not sent"
                    );
                }
                // A drift trial's opponents leave the countdown before the
                // driver. OBSERVED mro-easy: DriftTrial_023_NAR 373.141 to
                // 373.242 s (opponent 1734: s58 m1, s5 m0, s6 m0, s5 m3, then
                // the driver's four) and DriftTrial_025_NAR 1999.365 to
                // 1999.467 s (opponents 2715, 2714, then the driver): 3 of 3
                // opponents in 2 of 2 runs with opponents. What orders the
                // racers in the official host is not settled: of 39 official
                // starts with opponents the driver is last in 21, in the
                // middle in 15 and first in 3, in every family, and no key
                // read from the rows fits them all. The driver-first order
                // of the other families is this server's own, not observed.
                // Proposal
                // `specs/proposals/drift-trial-calls-against-the-official-narrative-run.md`,
                // point 5.
                let opponents_first = content.family() == event_logic::Family::DriftTrial;
                if opponents_first {
                    self.event_ai_racing_calls(content, players, race, deadline, out)?;
                }
                let calls = race_start_calls(participant, deadline, car, race.ai.is_none());
                for (state, method, reference, arguments) in calls {
                    // Score- and time-based modes author no standings.
                    if !content.has_state(state) {
                        continue;
                    }
                    out.rpcs.push(HostRpc::GameMode(world_call(
                        players, state, method, reference, arguments,
                    )?));
                }
                if !opponents_first {
                    self.event_ai_racing_calls(content, players, race, deadline, out)?;
                }
                tracing::info!(participant, game_mode, deadline, "owned event race running");
            }
            // A touge's outro calls went in the results' frame (`touge`).
            Step::Finished if content.family().holds_at_line() => {}
            Step::Finished => {
                let outro = content.spawner(names::OUTRO_SEQUENCE)?;
                let p = Some(participant);
                let position = race.finish.map_or(1, |f| f.position) as u32;
                let mut standings = content
                    .optional_state_call(
                        players.objects(),
                        game_mode,
                        Gm::Positions,
                        0,
                        p,
                        Arguments::EventPosition {
                            position,
                            active: false,
                        },
                    )?
                    .map(HostRpc::GameMode);
                for (state, method) in [(Gm::Waypoints, 1), (Gm::Finish, 0), (Gm::Finish, 1)] {
                    // Only races author a finish state between the line and the outro.
                    if !content.has_state(state) {
                        continue;
                    }
                    out.rpcs.push(HostRpc::GameMode(world_call(
                        players,
                        state,
                        method,
                        p,
                        Arguments::None,
                    )?));
                    // In a sprint the human adopts its final placing as it leaves
                    // Waypoints, before the Finish state presents the result.
                    if state == Gm::Waypoints && content.family() == event_logic::Family::Sprint {
                        out.rpcs.extend(standings.take());
                    }
                }
                out.rpcs.push(HostRpc::GameMode(content.field_call(
                    players.objects(),
                    game_mode,
                    outro,
                    0,
                    p,
                )?));
                out.rpcs.extend(standings);
            }
            Step::Ending => {
                if race.awaiting_leave {
                    return Ok(());
                }
                // The panel must read committed results. Storage has its own
                // bounded worker/deadline; a delayed credit cannot publish an
                // uncommitted Speedwall attempt or let the leave overtake it.
                if (race.speedwall.is_some() || race.story.is_some())
                    && race.credit_batch.is_some()
                    && !race.credit_committed
                {
                    state
                        .steps
                        .push_back((now_ms + FOLLOW_MS, participant, Step::Ending));
                    return Ok(());
                }
                let outro = content.spawner(names::OUTRO_SEQUENCE)?;
                let p = Some(participant);
                // Publish the authored state path before asking the human to
                // depart. Primary removal belongs to AI final-state adoption;
                // the human remains a member until its leave request.
                if !race.reporting_started {
                    // A time trial's result row replaces its results set
                    // logic (`finish::result_set`); the row's calls go in
                    // that frame or later, never ahead of it.
                    if finish::result_set(content, players, race, participant, out)? {
                        out.follow_from.get_or_insert(out.rpcs.len());
                    }
                    out.rpcs.push(HostRpc::GameMode(content.field_call(
                        players.objects(),
                        game_mode,
                        outro,
                        1,
                        p,
                    )?));
                    out.rpcs.extend(
                        content
                            .optional_state_call(
                                players.objects(),
                                game_mode,
                                Gm::ResultReporting,
                                0,
                                p,
                                Arguments::None,
                            )?
                            .map(HostRpc::GameMode),
                    );
                    race.reporting_started = true;
                    if race.outro_story_ms.is_none() && race.result_submitted_ms.is_none() {
                        self.queue_result_story(content, players, race, participant, out)?;
                    }
                }
                if race.story.is_some() {
                    state
                        .steps
                        .push_back((now_ms + FOLLOW_MS, participant, Step::Ending));
                    return Ok(());
                }
                // A progress whose credit committed after the outro's end
                // (normally it left with that end, `event_outro_done`).
                if let Some(progress) = race.speedwall.take() {
                    out.speedwalls.push(progress);
                }
                out.rpcs.extend(
                    content
                        .optional_state_call(
                            players.objects(),
                            game_mode,
                            Gm::ResultReporting,
                            1,
                            p,
                            Arguments::None,
                        )?
                        .map(HostRpc::GameMode),
                );
                out.rpcs.push(HostRpc::GameMode(world_call(
                    players,
                    Gm::Final,
                    0,
                    p,
                    Arguments::None,
                )?));
                out.rpcs.push(HostRpc::GameMode(world_call(
                    players,
                    Gm::Root,
                    1,
                    None,
                    Arguments::None,
                )?));
                // The mode's end releases the racer from its instance mode.
                out.rpcs.extend(
                    instance_mode::event_ended(
                        content,
                        players.objects(),
                        &mut state.instances,
                        participant,
                        race,
                        now_ms,
                    )?
                    .into_iter()
                    .map(HostRpc::GameMode),
                );
                race.awaiting_leave = true;
            }
            Step::Flag { .. }
            | Step::DragLane
            | Step::DragApproach
            | Step::DragAiBurnoutEnd
            | Step::DragBurnout
            | Step::DragStart
            | Step::DragCountdown => {}
            Step::IntroSwitch => {
                let Some((Sequence::Intro, ghost, _)) = race.sequence else {
                    return Ok(());
                };
                let Some(scripted) = content.intro_scripted()? else {
                    return Ok(());
                };
                let Some(switch) = &scripted.switch else {
                    return Ok(());
                };
                if race.phase != Phase::Intro || race.goals.is_empty() {
                    return Ok(());
                }
                let goal = event_logic::Content::scripted_goal(&switch.controls)?;
                // The opponents switch on their own clock
                // (`Step::OpponentIntroSwitch`).
                let old = std::mem::take(&mut race.goals);
                match players.replace_controlled_goals(
                    HOST_SELECTOR as u8,
                    self.persona,
                    participant,
                    &old,
                    vec![goal],
                ) {
                    Ok(records) => {
                        race.goals = records[..records.len() - 1].iter().map(|r| r.id).collect();
                        out.records.extend(records);
                        out.deleted.extend(old);
                        let name = content.intro_sequence();
                        for (state, method) in [(&scripted.first_state, 1), (&switch.state, 0)] {
                            out.rpcs.push(HostRpc::GameMode(content.sequence_state_call(
                                players.objects(),
                                name,
                                ghost,
                                state,
                                method,
                                Some(participant),
                            )?));
                        }
                        tracing::info!(participant, goals = ?race.goals, "owned event intro scripted inputs switched");
                    }
                    Err(error) => {
                        race.goals = old;
                        tracing::warn!(
                            participant,
                            ?error,
                            "owned event intro scripted inputs not switched"
                        );
                    }
                }
            }
            Step::OpponentIntro { start } => {
                // A step of an earlier start leaves this race alone.
                if start != race.start_token {
                    return Ok(());
                }
                self.event_ai_intro(content, players, race, out)?;
                // Each opponent's timeline runs from its own first goal
                // (official drift trial 023: 6.10 s, goal 1756 at 363.443,
                // switch 369.541; the driver 6.09 s, 362.151 and 368.241).
                if let Some(switch) = content.intro_scripted()?.and_then(|s| s.switch.as_ref()) {
                    later.push((
                        now_ms + u64::from(switch.at_ms),
                        Step::OpponentIntroSwitch { start },
                    ));
                }
            }
            Step::OpponentIntroSwitch { start } => {
                if start != race.start_token {
                    return Ok(());
                }
                self.event_ai_intro_switch(content, players, race, out)?;
            }
            Step::IntroFallback => {
                if let Some((Sequence::Intro, ghost, stopping)) = race.sequence.as_mut()
                    && !*stopping
                {
                    *stopping = true;
                    out.rpcs.push(HostRpc::SequenceStop(Stop {
                        sequence: *ghost,
                        serial: Serial::new(1).ok_or(replication::Error::Shape)?,
                    }));
                    state.intro_fallbacks = state.intro_fallbacks.saturating_add(1);
                    tracing::warn!(
                        participant,
                        sequence = *ghost,
                        "owned event intro not reported; Stop after the fallback"
                    );
                }
            }
            Step::OutroFallback { sequence } => {
                // Only this race's outro, still running: a Reached already
                // stopped it, or a later race owns another sequence.
                if let Some((Sequence::Outro, live, stopping)) = race.sequence.as_mut()
                    && *live == sequence
                    && !*stopping
                {
                    *stopping = true;
                    out.rpcs.push(HostRpc::SequenceStop(Stop {
                        sequence,
                        serial: Serial::new(1).ok_or(replication::Error::Shape)?,
                    }));
                    tracing::warn!(
                        participant,
                        sequence,
                        producer = "event outro",
                        reason = "the client never reported the results screen done",
                        waited_ms = OUTRO_FALLBACK_MS,
                        "owned event outro fallback; stopping it"
                    );
                    follow = Some((
                        now_ms + OUTRO_COMPLETION_MS,
                        Step::OutroCompletionDeadline { sequence },
                    ));
                    self.submit_opening_result(content, players, race, participant, now_ms, out)?;
                }
            }
            Step::OutroCompletionDeadline { sequence } => {
                if race.sequence == Some((Sequence::Outro, sequence, true)) {
                    tracing::warn!(
                        participant,
                        sequence,
                        producer = "event outro",
                        reason = "the client never completed the stopped outro",
                        waited_ms = OUTRO_COMPLETION_MS,
                        "owned event outro completion fallback; ending the outro"
                    );
                    return self.event_outro_done(
                        content,
                        players,
                        state,
                        suspended,
                        participant,
                        sequence,
                        now_ms,
                        out,
                    );
                }
            }
            Step::Exiting => {
                let p = Some(participant);
                let exit = race.exit.ok_or(replication::Error::Shape)?;
                out.rpcs.push(HostRpc::GameMode(world_call(
                    players,
                    if exit == Exit::TimedOut {
                        Gm::Dnf
                    } else {
                        Gm::DnfTriggered
                    },
                    u32::from(exit == Exit::TimedOut),
                    p,
                    Arguments::None,
                )?));
                match race.phase {
                    Phase::Racing => out.rpcs.push(HostRpc::GameMode(world_call(
                        players,
                        Gm::Waypoints,
                        1,
                        p,
                        Arguments::None,
                    )?)),
                    Phase::Countdown => out.rpcs.push(HostRpc::GameMode(world_call(
                        players,
                        Gm::Countdown,
                        1,
                        p,
                        Arguments::None,
                    )?)),
                    Phase::Intro => {
                        let intro = content.spawner(content.intro_sequence())?;
                        out.rpcs.push(HostRpc::GameMode(content.field_call(
                            players.objects(),
                            game_mode,
                            intro,
                            1,
                            p,
                        )?));
                    }
                    // A drag before its countdown leaves its current pre-race
                    // state (the DNF-triggered transition lists them).
                    Phase::PreRace => {
                        if let (Some(states), Some(run)) =
                            (content.drag_states(), race.drag.as_ref())
                        {
                            let field = run.human_state(&states.lanes, states);
                            out.rpcs.push(HostRpc::GameMode(content.field_call(
                                players.objects(),
                                game_mode,
                                field,
                                1,
                                p,
                            )?));
                        }
                    }
                    Phase::Outro => {}
                }
                // A Restart or an abandon carries the participant's last
                // published race position (E994 12/12; E1023 the last value
                // before its own Waypoints m1, 30/30), 1 if none was
                // published. A DNF deadline keeps 1 (not observed).
                let position = if matches!(exit, Exit::Restart | Exit::Abandon) {
                    race.ai
                        .as_ref()
                        .and_then(|grid| grid.positions.get(&participant).copied())
                        .unwrap_or(match (race.phase, race.ai.is_some()) {
                            // The race start publishes 0 for a grid, 1 alone.
                            (Phase::Racing, true) => 0,
                            _ => 1,
                        })
                } else {
                    1
                };
                out.rpcs.extend(
                    content
                        .optional_state_call(
                            players.objects(),
                            game_mode,
                            Gm::Positions,
                            0,
                            p,
                            Arguments::EventPosition {
                                position: position.into(),
                                active: false,
                            },
                        )?
                        .map(HostRpc::GameMode),
                );
                for (state, method) in [(Gm::DnfState, 0), (Gm::DnfState, 1), (Gm::Final, 0)] {
                    if !content.has_state(state) {
                        continue;
                    }
                    out.rpcs.push(HostRpc::GameMode(world_call(
                        players,
                        state,
                        method,
                        p,
                        Arguments::None,
                    )?));
                }
                // A lone time-trial driver abandons through the mode release
                // directly. Rival departures are published by the grid. A
                // bust's leave has no participant release either: a server
                // rule (`Race::busted`). Its one official row (mro-easy
                // 621.551 s: s49 m0, s7 m1, s5 m0 on the racer, then s0 m1, in
                // time_trial_027_nar, whose one AI racer, 2243, had finished
                // at 594.947 s) fits three rules alike: a bust drops the m3;
                // no m3 once every AI has finished; no m3 in a time trial
                // (proposal bust-inside-an-event.md). INFERRED for other
                // families and for a racer still running.
                let participant_exit = match exit {
                    Exit::Abandon => {
                        !race.busted
                            && (content.family() != event_logic::Family::TimeTrial
                                || race.ai.is_some())
                    }
                    Exit::TimedOut => true,
                    Exit::Restart | Exit::Completed => false,
                };
                if participant_exit {
                    out.rpcs.push(HostRpc::GameMode(world_call(
                        players,
                        Gm::Root,
                        3,
                        p,
                        Arguments::None,
                    )?));
                }
                out.rpcs.push(HostRpc::GameMode(world_call(
                    players,
                    Gm::Root,
                    1,
                    None,
                    Arguments::None,
                )?));
                // The mode's end releases the racer from its instance mode.
                out.rpcs.extend(
                    instance_mode::event_ended(
                        content,
                        players.objects(),
                        &mut state.instances,
                        participant,
                        race,
                        now_ms,
                    )?
                    .into_iter()
                    .map(HostRpc::GameMode),
                );
                race.awaiting_leave = true;
            }
        }
        // The result's completion fires follow the root's release and its
        // flags (`State::hold_completion_fires`).
        let held = if race.awaiting_leave {
            std::mem::take(&mut race.held_fires)
        } else {
            Vec::new()
        };
        // The in-event flags clear in the frame of the root's release (E997).
        if matches!(step, Step::Ending | Step::Exiting) && race.flags {
            race.flags = false;
            event_flags(content, players, state, participant, 1, now_ms, out)?;
        }
        out.rpcs.extend(held);
        if let Some((due, step)) = follow {
            state.steps.push_back((due, participant, step));
        }
        for (due, step) in later {
            state.steps.push_back((due, participant, step));
        }
        Ok(())
    }

    /// The participant's car ID: the hash of its equipped vehicle's blueprint path.
    pub(super) fn event_car_id(&self, car: u16) -> Option<u32> {
        let item = self
            .players
            .vehicle_item_of(HOST_SELECTOR as u8, self.persona, car)?;
        let guid = self.inventory.as_ref()?.items.items.get(&item)?.definition;
        let definition = self.vehicles.as_ref()?.vehicles.definition(&guid)?;
        Some(event_logic::car_id(&definition.blueprint))
    }

    #[allow(clippy::too_many_arguments)]
    fn event_intro_done(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        intro: u16,
        now_ms: u64,
        now: f64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        // A drag runs its pre-race first; its countdown frame follows the
        // start-countdown states (`drag_race`).
        if content.drag_states().is_some() {
            return self.event_drag_pregame(
                content,
                players,
                state,
                participant,
                intro,
                now_ms,
                out,
            );
        }
        let mut gone = vec![intro];
        if let Some(logic) = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .and_then(|r| r.logics.remove(&Logic::Intro))
        {
            gone.push(logic);
        }
        self.event_countdown_frame(content, players, state, participant, gone, now_ms, now, out)
    }

    /// The countdown frame. `gone` (the intro and its logic, or a drag's
    /// in-place RPM minigame) is deleted in it, after the countdown's
    /// creation is built.
    #[allow(clippy::too_many_arguments)]
    fn event_countdown_frame(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        gone: Vec<u16>,
        now_ms: u64,
        now: f64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let event = content.event();
        let race = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .ok_or(replication::Error::Shape)?;
        let game_mode = race.game_mode;
        // The countdown frame (E1288 R1-R3, R5, R6, R8, R12), one transaction.
        // Every family plays the countdown sequence, created stopping with the
        // human alone when the authored countdown is over as it starts (every
        // installed event). It is built while the intro is still registered
        // with the manager, so its number counts the intro (official TT020:
        // intro 0, countdown 1); the client keeps the highest-numbered live
        // sequence active.
        let stopping = content.countdown_over_at_start()?;
        let seconds = content.countdown_seconds()?;
        let countdown = content.sequence_creation_with_stop(
            names::COUNTDOWN_SEQUENCE,
            players.objects(),
            participant,
            game_mode,
            stopping,
        )?;
        // A touge's or a time attack's participant set goes with its intro
        // and the intro's logic (`gone`).
        let mut gone = gone;
        let touge = content.family().set_with_intro();
        if touge {
            gone.extend(race.logics.remove(&Logic::AddSet(0)));
        }
        players.remove_entities(&gone)?;
        let goals = std::mem::take(&mut race.goals);
        release_goals(players, self.persona, participant, goals, out);
        let record = players
            .spawn_entities(vec![countdown], content.creation_content())?
            .remove(0);
        let countdown = record.id;
        race.sequence = Some((Sequence::Countdown, countdown, stopping));
        race.phase = Phase::Countdown;
        out.records.push(record);
        // The race logics exist in the countdown frame (E1288 R5); a touge's
        // or a time attack's participant set went with its intro.
        let logics: Vec<Logic> = Logic::present(
            content.family(),
            &[
                Logic::AddSet(0),
                Logic::Score,
                Logic::OngoingScore,
                Logic::ResultTracking,
                Logic::DrivingStyle,
            ],
        )
        .into_iter()
        .filter(|l| !(touge && *l == Logic::AddSet(0)))
        .collect();
        let mut creations = Vec::with_capacity(logics.len());
        for &logic in &logics {
            let (name, occurrence) = logic
                .name(content.family())
                .ok_or(replication::Error::Shape)?;
            let layout = content.logic(Owner::GameMode, name, occurrence)?;
            let mut creation =
                content.game_mode_logic(layout, players.objects(), participant, game_mode, None)?;
            // A contest's or a touge's standings slots name the opponents
            // at 0.
            if logic == Logic::Score && content.family().scores_opponents() {
                let opponents: Vec<u16> = race
                    .ai
                    .iter()
                    .flat_map(|g| g.racers.members.iter().map(|m| m.ids.participant))
                    .collect();
                let standings = if content.family().holds_at_line() {
                    drift::Standings::touge(participant, &opponents)?
                } else {
                    drift::Standings::new(&opponents)?
                };
                drift::seed_slots(&mut creation, standings.holders())?;
                race.standings = Some(standings);
            }
            // A time attack's tracking carries the best-lap board.
            if logic == Logic::ResultTracking && content.family() == event_logic::Family::TimeAttack
            {
                time_attack::seed_tracking(&mut creation, layout)?;
                race.board = Some(time_attack::LapBoard::default());
                race.splits = Some(time_attack::Splits::default());
            }
            creations.push(creation);
        }
        let records = players.spawn_entities(creations, content.creation_content())?;
        for (logic, record) in logics.into_iter().zip(&records) {
            race.logics.insert(logic, record.id);
        }
        out.records.extend(records);
        out.raced.push(participant);
        let start = now + COUNTDOWN_LEAD_S;
        race.start = Some(start);
        race.progress = Some(nfs_world::race_progress::Race::new(
            event.game_mode.checkpoints.len(),
            event.game_mode.laps,
            &std::iter::once(participant)
                .chain(
                    race.ai
                        .iter()
                        .flat_map(|grid| grid.racers.members.iter().map(|m| m.ids.participant)),
                )
                .collect::<Vec<_>>(),
            start,
        )?);
        // The human's route goal and the pacing group, with or without
        // opponents (E1288 R6), after the Actor's release above.
        self.event_route_start(content, players, participant, race, now_ms, out)?;
        // The human's calls come before the opponents' (E1288 R8). They go
        // in the countdown frame or later, never ahead of it (E1288 R3, R8;
        // official MRO time trial: frame 2847.279, calls 2847.478): the race
        // clock must not reach the client while the Actor still lists the
        // intro goals this frame releases. They name only the game mode and
        // participant, which the client already holds, so only an explicit
        // dependency keeps them behind the frame when earlier output still
        // waits (a departure one tick before, the third race of a session).
        out.follow_from.get_or_insert(out.rpcs.len());
        // A drag leaves its start-countdown state instead of the intro's, and
        // its lane filter goes after the countdown's entry (outlaw-drag 001
        // 1091.287: s112 m1, s3 m0, s127 m1, s3 m2).
        let drag = content
            .drag_states()
            .zip(race.drag.as_ref().and_then(|r| r.zone));
        let left = match drag {
            Some((states, _)) => states.lanes.human_start,
            None => content.spawner(content.intro_sequence())?,
        };
        let world = players.objects();
        let p = Some(participant);
        out.rpcs.push(HostRpc::GameMode(
            content.field_call(world, game_mode, left, 1, p)?,
        ));
        out.rpcs.push(HostRpc::GameMode(content.state_call(
            world,
            game_mode,
            Gm::Countdown,
            0,
            p,
            Arguments::None,
        )?));
        if let Some((states, zone)) = drag {
            out.rpcs.push(HostRpc::GameMode(content.field_call(
                world,
                game_mode,
                states.lanes.filters[zone],
                1,
                p,
            )?));
        }
        out.rpcs.push(HostRpc::GameMode(content.state_call(
            world,
            game_mode,
            Gm::Countdown,
            2,
            None,
            Arguments::time(start),
        )?));
        self.event_ai_countdown(content, players, race, out)?;
        // The race starts on the host's timer, not on the client's completion
        // (E1288 R10).
        let mut stop_ms = 0;
        if !stopping {
            stop_ms = (f64::from(seconds) * 1000.).ceil() as u64;
            state.steps.push_back((
                now_ms.saturating_add(stop_ms),
                participant,
                Step::CountdownStop { ghost: countdown },
            ));
        }
        state
            .steps
            .push_back((now_ms + FOLLOW_MS, participant, Step::Racing));
        state.steps.push_back((
            now_ms
                .saturating_add(stop_ms)
                .saturating_add(COUNTDOWN_COMPLETE_FALLBACK_MS),
            participant,
            Step::CountdownFallback { ghost: countdown },
        ));
        tracing::info!(
            participant,
            start,
            countdown,
            stopping,
            "owned event intro completed; countdown started"
        );
        // The calls name only the game mode and participant; the deletions ride
        // a later section than the calls on the deleted objects (none here).
        out.deleted.extend(gone);
        Ok(())
    }

    /// The client completed the countdown: it is deleted. The race already
    /// runs on the host's timer, so nothing else follows (E1288 R4, R10).
    fn event_countdown_done(
        &self,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        countdown: u16,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let race = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .ok_or(replication::Error::Shape)?;
        race.sequence = None;
        players.remove_entities(&[countdown])?;
        out.deleted.push(countdown);
        tracing::info!(participant, "owned event countdown completed");
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn event_checkpoint(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        _suspended: &mut BTreeSet<u16>,
        participant: u16,
        crossing: Crossing,
        now_ms: u64,
        now: f64,
        out: &mut Out,
        completions: &mut Vec<AwardRequest>,
    ) -> Result<(), replication::Error> {
        let event = content.event();
        let route = &event.game_mode.checkpoints;
        let race = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .ok_or(replication::Error::Shape)?;
        // A timer finish enters the outro without crossing the final route
        // checkpoint. It must not accept later human progress or restart a
        // DNF deadline. Unfinished rivals in ordinary races keep racing
        // during the human's outro; a contest timer finishes everyone.
        if race.phase == Phase::Outro
            && (crossing.vehicle == race.car
                || content.family().ends_on_timer()
                || content.family().holds_at_line())
        {
            return Ok(());
        }
        let racer = if crossing.vehicle == race.car {
            participant
        } else {
            race.ai
                .as_ref()
                .and_then(|grid| {
                    grid.racers
                        .members
                        .iter()
                        .find(|m| m.ids.vehicle == crossing.vehicle)
                })
                .map(|m| m.ids.participant)
                .ok_or(replication::Error::UnknownObject)?
        };
        let next = race
            .progress
            .as_ref()
            .and_then(|progress| progress.participant(racer))
            .ok_or(replication::Error::UnknownObject)?
            .next;
        let expected = route
            .get(next)
            .and_then(|&(k, s)| players.objects().scene_endpoint(k, s));
        if expected != Some((crossing.scene, crossing.selector)) {
            return Ok(());
        }
        let Some(progress) = race
            .progress
            .as_mut()
            .ok_or(replication::Error::Shape)?
            .cross(racer, next, crossing.seconds)?
        else {
            return Ok(());
        };
        // The route goal follows every accepted crossing, the human's too when
        // it races alone (official TT020: `[n, n]` per checkpoint).
        let goal = race
            .route
            .as_ref()
            .and_then(|route| route.waypoint_goal(racer));
        if let Some(route) = race.route.as_mut() {
            ai::append(out, route.crossed(players, racer, progress)?);
        }
        let seconds = progress.seconds;
        let passed = progress.passed as u32;
        let next = progress.next;
        let lap = progress.lap;
        let deadline = now + f64::from(event.dnf_timeout);
        let world = players.objects();
        let game_mode = race.game_mode;
        let p = Some(racer);
        let waypoint = HostRpc::GameMode(content.state_call(
            world,
            game_mode,
            Gm::Waypoints,
            2,
            p,
            Arguments::Progress {
                passed,
                next: next as u32,
                seconds: seconds.to_bits(),
                lap: u32::from(lap),
            },
        )?);
        let dnf = HostRpc::GameMode(content.state_call(
            world,
            game_mode,
            Gm::Dnf,
            0,
            p,
            Arguments::time(deadline),
        )?);
        // The human's sprint, time-trial and drag checkpoint refresh the DNF
        // deadline before announcing that crossing (including the finish;
        // official drag: outlaw-drag 001 gates s8 m0 then s7 m2 at 1098.582,
        // 1100.885, 1104.586 and 1108.985 s).
        if content.family().holds_at_line() {
            // A touge announces no crossing (official: no Waypoints m2 in
            // MRO runs 1-6, the outlaw touge 002, Amy touge 010 and
            // drift-prestige runs 1-3, against a DNF refresh per crossing);
            // its DNF refresh goes alone.
            out.rpcs.push(dnf);
        } else if content.family() == event_logic::Family::DriftTrial
            || (racer == participant
                && matches!(
                    content.family(),
                    event_logic::Family::Sprint
                        | event_logic::Family::TimeTrial
                        | event_logic::Family::Drag
                ))
        {
            // The human's sprint and time-trial checkpoint refresh the DNF
            // deadline before announcing that crossing (including the finish).
            // A drift trial does so for every racer (official mro-easy
            // DriftTrial_023_NAR: s6 m0 then s5 m2 in 37 of 37 rows, the
            // driver's from 377.841 s and the AI opponent's from 377.042 s;
            // DriftTrial_025_NAR, two opponents: 49 of 49).
            out.rpcs.extend([dnf, waypoint]);
        } else {
            out.rpcs.extend([waypoint, dnf]);
        }
        // A lap ends when the route wraps to its first checkpoint.
        race.laps.crossed(racer, next == 0, seconds);
        // A time attack's completed lap updates its best-lap board.
        if next == 0
            && let (Some(board), Some(best)) = (race.board.as_mut(), race.laps.best_ms(racer))
        {
            let tracking = *race
                .logics
                .get(&Logic::ResultTracking)
                .ok_or(replication::Error::Shape)?;
            for (slot, holder, lap_ms) in board.notify(racer, best)? {
                out.rpcs.push(HostRpc::GameMode(
                    event_logic::call(
                        world,
                        tracking,
                        time_attack::FIRST_SLOT_SELECTOR + slot as u16,
                        0,
                        Some(holder),
                        Arguments::Word(lap_ms as u32),
                    )
                    .map_err(|_| replication::Error::Shape)?,
                ));
            }
        }
        // A time attack's tracking publishes the player's split, best lap and
        // first-lap flags with each of the player's crossings (official flow
        // 9 and 18; `time_attack::Splits`).
        if racer == participant
            && let Some(splits) = race.splits.as_mut()
        {
            let fields = splits.crossed(passed, next == 0, seconds);
            let tracking = *race
                .logics
                .get(&Logic::ResultTracking)
                .ok_or(replication::Error::Shape)?;
            if let Some(record) = time_attack::tracking_update(players, tracking, &fields)? {
                out.records.push(record);
            }
        }
        if racer == participant {
            race.next = next;
            race.lap = lap;
            race.deadline = Some(deadline);
        } else if let Some(grid) = &mut race.ai {
            grid.deadlines.insert(racer, deadline);
        }
        out.checkpoints.push(diagnostics::Checkpoint {
            participant,
            event_id: race.event_id,
            racer,
            car: crossing.vehicle,
            goal,
            deadline,
            passed,
            next,
            lap,
            seconds,
        });
        // A drift contest or a time attack ends on its timer, not on the
        // route (official 029: the Waypoints state lasts the 120 s
        // EventTime; the time attack authors no FinishLine transition).
        if content.family().ends_on_timer() {
            return Ok(());
        }
        let Some(position) = progress.finish else {
            return Ok(());
        };
        // A touge's line crossing enters the holding state; its timer ends
        // the event (`touge`).
        if content.family().holds_at_line() {
            return self.event_touge_hold(content, players, state, participant, racer, now_ms, out);
        }
        if racer != participant {
            return self.event_ai_finish(content, players, race, racer, position, now_ms, out);
        }
        // Finish: the results logics and the outro sequence replace the race logics.
        let finish = Finish {
            race_ms: progress.milliseconds()?,
            // A time trial is judged against its target, not crossing order.
            position: if content.family().ranked() {
                i32::from(position)
            } else {
                1
            },
            // The progress roster retains finished and withdrawn members.
            participants: race
                .progress
                .as_ref()
                .ok_or(replication::Error::Shape)?
                .participants()
                .len(),
            score: self.event_drift_score(content, participant),
        };
        self.event_human_finished(
            content,
            players,
            state,
            participant,
            finish,
            now_ms,
            out,
            completions,
        )
    }

    /// The human's finish: the results logics and the outro sequence replace
    /// the race logics, and the completion's rewards are queued.
    #[allow(clippy::too_many_arguments)]
    fn event_human_finished(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        finish: Finish,
        now_ms: u64,
        out: &mut Out,
        completions: &mut Vec<AwardRequest>,
    ) -> Result<(), replication::Error> {
        let race = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .ok_or(replication::Error::Shape)?;
        let prior_phase = race.phase;
        race.finish = Some(finish);
        race.phase = Phase::Outro;
        race.deadline = None;
        // The results present the category totals the race's driving-style
        // session banks when its root disable retires it, the chain still
        // open at the finish included. Every family's finish retires it in
        // this step (`bank_event_scoring`) and an unheld touge human's after
        // these results, so a copy of the live session is retired now; a
        // held touge human's retired after its holding entry (`touge`).
        // Official (drift-prestige, fixed-decoder decode with rows): all
        // five drift contests and three touges present at least the human's
        // last replicated categories, and more where a chain was open
        // (pres-run1: style logic 459 last replicates field 120 18,854.359
        // at 1,802.437 s, its chain ends at 1,803.238 s with field 11 at
        // 254.281 and no category update, and the results at 1,803.444 s
        // present [12] 19,108 = 18,854.359 + 254.281; drift contest results
        // 4613 at 751.534 s: [12] 25,721 against 20,660.865 with the human
        // still drifting and field 11 at 5,060.198; module `touge`). Not
        // modelled: contest results 1428 present 634.2 more than field 11,
        // an unexplained exception (contest 7679 had the same drift building
        // at its finish and matched; module `touge`).
        // Inferred, not compared: sprints, circuits, time trials and drift
        // trials present the banked categories the same way. No official
        // finish of theirs with a chain open at the finish has been compared
        // with its results; their finish banks the open chain like every
        // family's (E1288), and the presentation follows that bank. Story
        // cases drive a finish with the chain open only for touges
        // (won-touge-014-behind); a drift contest's is checked by unit test
        // alone (no contest slide variant reaching the timer, and the
        // results check reads touge results only).
        let style = race
            .holding
            .as_ref()
            .and_then(|h| h.style)
            .or_else(|| race.logics.get(&Logic::DrivingStyle).copied());
        let properties = style
            .and_then(|style| self.event_banked_properties(participant, style, now_ms))
            .unwrap_or_else(|| self.event_scoring_properties(participant));
        let snapshots: Vec<_> = race
            .progress
            .as_ref()
            .ok_or(replication::Error::Shape)?
            .participants()
            .iter()
            .map(|p| {
                let values = if p.id == participant {
                    properties.clone()
                } else {
                    self.event_scoring_properties(p.id)
                };
                (u64::from(p.id), values)
            })
            .collect();
        let awards = content.evaluate_awards(participant, &snapshots)?;
        tracing::info!(
            participant,
            ?properties,
            ?awards,
            "owned event participant properties"
        );
        let award_rep = awards.as_ref().map_or(0, |a| a.rep);
        // A time attack's results present the human's best completed lap on
        // the analysis channel's lap property (official flow 9 row 85283:
        // field 24 = 24934, the final first-slot sorter value), and its
        // speed wall records that lap (row 85850: registry 93 time 24934).
        // A human without a completed lap presents zero like every absent
        // property (no official lapless finish; open).
        let mut properties = properties;
        if let (Some(lap), Some(best)) = (content.presented_lap(), race.laps.best_ms(participant)) {
            properties.insert(lap.clone(), best);
        }
        race.speedwall = self.event_speedwall(
            content,
            players,
            race.car,
            event_logic::Results {
                finish,
                properties: &properties,
                awards: awards.as_ref(),
            },
        )?;
        race.pending_outro = Some(finish::Presentation { properties, awards });
        state.completed = state
            .completed
            .checked_add(1)
            .filter(|n| *n < 1 << 19)
            .ok_or(replication::Error::Bound)?;
        match self.event_completion_at_speed(
            content,
            participant,
            state.completed,
            finish,
            award_rep,
            race.speedwall.as_ref(),
            race.top_speed,
        )? {
            Some(request) => {
                race.credit_batch = Some(request.batch_id);
                race.story = request.story.clone();
                completions.push(request);
            }
            None => tracing::warn!(
                participant,
                "owned event completion without reputation thresholds; rewards dropped"
            ),
        }
        out.finished.push(diagnostics::Finished {
            participant,
            event_id: race.event_id,
            standard_event_id: content.standard_event(),
            prior_phase,
            position: finish.position,
            race_ms: finish.race_ms,
            score: finish.score,
            reward_batch: race.credit_batch,
        });
        tracing::info!(
            participant,
            race_ms = finish.race_ms,
            "owned event finished; results and rewards queued"
        );
        if self.participants.stage(participant) != Some(nfs_world::participants::Stage::Crashing) {
            self.event_finish_presentation(content, players, state, participant, now_ms, out)?;
        }
        Ok(())
    }

    /// The completion's durable rewards as one credit. Its batch ID takes the
    /// session's credit base with bit 19 set and the session's completion ordinal,
    /// apart from the driving credits' sequence.
    #[cfg(test)]
    pub(super) fn event_completion(
        &self,
        content: &event_logic::Content,
        participant: u16,
        ordinal: u64,
        finish: Finish,
        award_rep: i32,
        progress: Option<&nfs_world::speedwall::Progress>,
    ) -> Result<Option<AwardRequest>, replication::Error> {
        self.event_completion_at_speed(
            content,
            participant,
            ordinal,
            finish,
            award_rep,
            progress,
            None,
        )
    }

    /// [`Self::event_completion`] with the race's highest sampled speed
    /// (`Race::top_speed`), which a speed-gated story objective requires.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn event_completion_at_speed(
        &self,
        content: &event_logic::Content,
        participant: u16,
        ordinal: u64,
        finish: Finish,
        award_rep: i32,
        progress: Option<&nfs_world::speedwall::Progress>,
        top_speed: Option<f32>,
    ) -> Result<Option<AwardRequest>, replication::Error> {
        let rewards = content.rewards_for_finish(finish)?;
        let rep = rewards
            .rep
            .checked_add(award_rep)
            .filter(|_| award_rep >= 0)
            .ok_or(replication::Error::Bound)?;
        let Some(thresholds) = self
            .logic
            .as_deref()
            .and_then(|l| l.reputation_thresholds())
            .cloned()
        else {
            return if progress.is_some() {
                Err(replication::Error::Shape)
            } else {
                Ok(None)
            };
        };
        let batch_id =
            nfs_services::batch_ids::event_completion(self.scoring_state.batch_base, ordinal)
                .ok_or(replication::Error::Bound)?;
        let story = if let Some(progression) = &self.progression {
            if progression.objective_results.is_empty() {
                None
            } else {
                let loaded = self
                    .persistent
                    .as_deref()
                    .ok_or(replication::Error::Shape)?;
                progression
                    .played_result_objective_at_speed(
                        content.played(),
                        &content.event().categories,
                        content.result_position(finish)?,
                        top_speed,
                        loaded,
                    )
                    .map_err(|_| replication::Error::Shape)?
                    .map(|objective| super::scoring::StoryResult {
                        progression: progression.clone(),
                        objective,
                    })
            }
        } else {
            None
        };
        if story.is_some()
            && !self
                .players
                .owns_participant(HOST_SELECTOR as u8, self.persona, participant)
        {
            return Err(replication::Error::Shape);
        }
        // The record's COMP follows the family (E1288 census of the final
        // official Amy Hard 2050/71 reply, 282 rows, and E1026): a constant
        // per family, circuits and drift contests 1, time and drift trials 0.
        // Every official sprint row holds 0 (14 of 14), so a sprint's
        // "0-based best placing" is the current rule only: no official sprint
        // row other than 0 was observed, nor a second place recorded as 1
        // (E1288 O6). The placing is the finish's Speedwall position, the
        // value the live progress carries.
        let speedwall_position = content.speedwall_position(finish)?;
        let position = match content.record_completion() {
            event_logic::RecordCompletion::Position => speedwall_position
                .checked_sub(1)
                .ok_or(replication::Error::Bound)?,
            event_logic::RecordCompletion::Constant(value) => value,
        };
        // The durable speed-wall row in the layout of the event's wall, the
        // layout of its category's authored stat set (E1288: every official
        // 2050/20 row carries its category's set). Every value is the one the
        // client gets in this finish's Speedwall progress (registry 93):
        // stored REP and Score equal it (mro-easy drifttrial_025 REP 25,369;
        // drift corner 1093714997 Score 15,678). Every finish with a progress
        // counts an attempt, losses, failed trial targets and narrative
        // variants included (mro-easy 8/8, spike-easy 9/9, manu-easy 5/5,
        // E1026 7/7, E1285); a finish without one (a bust, a quit) commits
        // no row and counts nothing (mro-easy time_trial_027 counted one of
        // two runs, the arrest sent no registry 93). Narrative variants
        // record under the standard event.
        let speedwall = match progress {
            Some(p) => {
                if p.position != speedwall_position {
                    return Err(replication::Error::Shape);
                }
                let rep = f32::from_bits(p.rep_bits) as i32;
                let vehicle =
                    String::from_utf8(p.vehicle.clone()).map_err(|_| replication::Error::Shape)?;
                // The time the progress carries: the race time, or a time
                // attack's best lap (`Content::wall_time_ms`), never the
                // finish's 180 s EventTime.
                let time_ms = || {
                    let time = f32::from_bits(p.time_ms_bits);
                    if time.is_finite() && time >= 0. && time.fract() == 0. && time <= 1e9 {
                        Ok(time as u32)
                    } else {
                        Err(replication::Error::Bound)
                    }
                };
                let score = f32::from_bits(p.score_bits) as i32;
                Some(match content.wall_layout() {
                    WallLayout::TimeRep => nfs_services::speedwall::Sprint {
                        time_ms: time_ms()?,
                        rep,
                        vehicle,
                    }
                    .into(),
                    WallLayout::TimeRepPosition => nfs_services::speedwall::Circuit {
                        time_ms: time_ms()?,
                        rep,
                        position: p.position,
                        vehicle,
                    }
                    .into(),
                    WallLayout::ScoreRep => nfs_services::speedwall::ScoreTrial {
                        score,
                        rep,
                        vehicle,
                    }
                    .into(),
                    WallLayout::ScoreRepPosition => nfs_services::speedwall::DriftContest {
                        score,
                        rep,
                        position: p.position,
                        vehicle,
                    }
                    .into(),
                })
            }
            None => None,
        };
        // The event REP and the awards logic's 1,000 are two ScoreAward
        // calls on the Total keeper inside this one credit, never their sum
        // (E1288: 26 of 28 official finishes send both, 2 the REP alone, none
        // a lone award), in the order resolved at preparation.
        let mut grants = vec![super::scoring::Grant::rep(rewards.rep)];
        if award_rep > 0 {
            let award = super::scoring::Grant::award(award_rep);
            match content.score_order() {
                event_logic::ScoreOrder::RepFirst => grants.push(award),
                event_logic::ScoreOrder::AwardFirst => grants.insert(0, award),
            }
        }
        if content.target_beaten(finish) == Some(false) {
            tracing::info!(
                participant,
                event = content.standard_event(),
                rep = rewards.rep,
                cash = rewards.cash,
                source = "eventreprewards 261720921 (REP reward prefab other output, Position 0)",
                "failed trial pays its failed REP"
            );
            // No content gate on the trial result was found for the awards
            // logic, so its award is not suppressed; the one official failed
            // trial sent none (1 of 1), so an award here is the recorded
            // divergence (E1288 C10).
            if award_rep > 0 {
                tracing::warn!(
                    participant,
                    event = content.standard_event(),
                    rep = rewards.rep,
                    award = award_rep,
                    producer = "event completion",
                    reason = "the one official failed trial sent no award (E1288 C10)",
                    "failed_trial_award=divergent"
                );
            }
        }
        if rewards.rep == 0 {
            tracing::warn!(
                participant,
                event = content.standard_event(),
                award = award_rep,
                producer = "event completion",
                reason = "no official finish sent an event REP of 0",
                "event_rep=0 untraced"
            );
        }
        Ok(Some(AwardRequest {
            grants,
            withdrawal: None,
            participant,
            credit: nfs_services::reputation::Scores {
                total: rep,
                build: 0,
                crew: 0,
                outlaw: 0,
                speed: 0,
                style: 0,
            },
            batch_id,
            story,
            thresholds,
            player_index: self
                .players
                .runtime_index(HOST_SELECTOR as u8, self.persona, participant)
                .map(u32::from),
            event: Some(nfs_services::event_rewards::Completion {
                event_id: content.standard_event(),
                kind: content.category().to_owned(),
                layout: content.wall_layout(),
                position,
                cash: u32::try_from(rewards.cash).map_err(|_| replication::Error::Bound)?,
                rep: nfs_services::reputation::Scores {
                    total: rep,
                    build: 0,
                    crew: 0,
                    outlaw: 0,
                    speed: 0,
                    style: 0,
                },
                batch_id,
                speedwall,
            }),
        }))
    }

    #[allow(clippy::too_many_arguments)]
    fn event_outro_done(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        suspended: &mut BTreeSet<u16>,
        participant: u16,
        outro: u16,
        now_ms: u64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        // With a pursuit of the racer live, the cooldown and the event's
        // `participantingamemodelogic` wait for the pursuit's end row
        // ([`Held`], proposal PUR-REL-001); the result and the Speedwall do
        // not (PUR-REL-004). A drag keeps its own frame (no official pursued
        // drag finish).
        let hold = release_waits(content.family(), self.event_pursued(state, participant));
        let race = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .ok_or(replication::Error::Shape)?;
        race.sequence = None;
        race.exit = Some(Exit::Completed);
        let first_record = out.records.len();
        let first_deletion = out.deleted.len();
        // Normally submitted at the Stop already; a credit that committed
        // between the Stop and this end is submitted here.
        self.submit_opening_result(content, players, race, participant, now_ms, out)?;
        if race.result_submitted_ms.is_some() {
            race.outro_story_ms = Some(now_ms);
        }
        players.remove_entities(&[outro])?;
        out.deleted.push(outro);
        // The result is reported with the outro's end (official outlaw-drag
        // 001 1118.884: the drag tutorial's result reporter completes it in
        // the outro-end frame, with the cooldown's creation when no pursuit
        // of the racer is live, [`Held`]).
        out.reported
            .push((participant, content.event().categories.clone()));
        // The outro's goals go with it and the Actor returns to the player (E1280).
        let goals = std::mem::take(&mut race.goals);
        release_goals(players, self.persona, participant, goals, out);
        // A drag's race and results logics and its `participantingamemodelogic`
        // go in the outro-end frame too, the row in ascending ghost id, and
        // the mode stays for the departure (E1285 4150.747: #1793
        // participantingamemodelogic, #1799 telemetry, the check logics
        // #1837-#1839 its ready state created, forcemanualgb,
        // perfectlaunchlogic, the outro goals, addset, outro and awards
        // logics and the outro, ascending; the mode at 4151.038;
        // outlaw-drag 001 1118.884 the same, the mode at 1119.086). The
        // logics deleted are the ones held here: a zone-2 human that never
        // reached its ready state has no check logics left to delete.
        // Other families keep them for the departure (not compared here).
        if content.family() == event_logic::Family::Drag {
            let mut gone: Vec<u16> = race.logics.values().copied().collect();
            race.logics.clear();
            gone.append(&mut race.scene);
            gone.retain(|g| players.objects().get(*g).is_some());
            players.remove_entities(&gone)?;
            out.deleted.extend(gone);
            out.deleted[first_deletion..].sort_unstable();
        }
        if hold {
            let presence = std::mem::take(&mut race.scene);
            hold_release(
                players,
                &mut state.held,
                participant,
                Held {
                    event_id: content.record_id(),
                    presence,
                },
                out,
            )?;
            tracing::info!(participant, "owned event release held for the live pursuit");
        } else {
            let cooldown =
                content.scene_logic_creation(names::COOLDOWN, players.objects(), participant)?;
            let record = players
                .spawn_entities(vec![cooldown], content.creation_content())?
                .remove(0);
            state.cooldowns.push_back((now_ms + COOLDOWN_MS, record.id));
            out.records.push(record);
        }
        // The speed-wall progress (registry 93) leaves with the outro's end:
        // every official human finish sent it in the outro-end frame, 0.17-0.20 s
        // before the game mode's deletion (E1288, E1026 7 of 7), with the
        // cooldown's creation when no pursuit is live; with one, the result
        // row keeps it and the cooldown comes later (official mro-easy:
        // registry 93 at 3041.280, the cooldown at 3053.381). The section is
        // marked as the outro end's, not found by the cooldown. The panel
        // reads committed results only; an uncommitted credit leaves it to
        // `Step::Ending`, which waits for the commit.
        if (race.credit_batch.is_none() || race.credit_committed)
            && let Some(progress) = race.speedwall.take()
        {
            // Keep this participant's release records and deletions with its
            // result even if another participant finishes in the same step.
            let section = packed(
                out.records.split_off(first_record),
                out.deleted.split_off(first_deletion),
            );
            out.result_sections.push((section, progress));
        }
        suspended.remove(&participant);
        state
            .steps
            .push_back((now_ms + FINISH_FOLLOW_MS, participant, Step::Ending));
        tracing::info!(
            participant,
            "owned event outro completed; free roam resumes"
        );
        Ok(())
    }

    /// A bust inside an event ends the event through the leave path, with no
    /// result: the participant's event logics go and its cooldown starts in
    /// the world tick of the pursuit mode's deletion (the world loop's
    /// second event pass takes the bust after the pursuit pass that queued it,
    /// `advance_event_busts`,
    /// `net::world_ticks`; one tick later only when this tick's earlier
    /// event output still waits, `event_barrier`), then the DNF-triggered
    /// leave follows 100 ms later (`Step::Exiting`, officially 203 ms);
    /// nothing is reported, so the story objective of the event stays
    /// active.
    ///
    /// OBSERVED, official mro-easy (`ph-mro-easy-tt027-fail.txt`; Crew 01's
    /// time_trial_027_nar, mode 2246 created at world 498.438 s): the
    /// escape mode busted the racer at 608.949 s; at 621.348 s, in the row
    /// that deletes the escape mode after the client's leave call
    /// (621.195 s), the host deletes participantingamemodelogic,
    /// restarteventlogic and leaveeventlogic and creates
    /// participantincooldownlogic; at 621.551 s it sends s49 m0
    /// (DNFTriggeredGameModeStateTransition), s7 m1 (Waypoints), s5 m0
    /// (final) and s0 m1, the client its s0 m0 at 621.584 s, and the mode
    /// is deleted at 621.747 s. No event result follows and `Obj02 Time
    /// trial` stays active until the win (telemetry 804 s). The leave
    /// choice's exit (`Exit::Abandon`) without the participant's root `m3`
    /// (`Race::busted`), a server rule: the event had one AI racer (2243),
    /// which finished at 594.947 s, before the bust, so the official row
    /// fits "a bust drops the m3", "no m3 once every AI has finished" and
    /// "no m3 in a time trial" alike; the first is built.
    /// INFERRED: the same for every family and for opponents still racing
    /// (one official bust inside an event). NOT BUILT, and named in
    /// `specs/proposals/bust-inside-an-event.md` with the other row
    /// differences: the garage return the official host starts in the
    /// 621.348 s row (waitingforgaragesequence, loading screen).
    #[allow(clippy::too_many_arguments)]
    fn event_busted(
        &self,
        catalog: &Catalog,
        players: &mut Players,
        state: &mut State,
        suspended: &mut BTreeSet<u16>,
        participant: u16,
        now_ms: u64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        if !state.racing_in_event(participant) {
            return Ok(());
        }
        let content = state.content(catalog, participant)?;
        tracing::info!(participant, "owned event left on a bust; no result");
        if let Some(race) = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
        {
            race.busted = true;
        }
        self.event_exit(
            content,
            players,
            state,
            suspended,
            participant,
            Exit::Abandon,
            now_ms,
            out,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn event_exit(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        suspended: &mut BTreeSet<u16>,
        participant: u16,
        exit: Exit,
        now_ms: u64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        // A previously available story variant may have completed since its
        // restart prompt was created. Finish cleanup without launching it again.
        let exit = if exit == Exit::Restart && !self.event_available(content, participant) {
            Exit::Abandon
        } else {
            exit
        };
        if exit == Exit::Restart {
            let car = state
                .entries
                .get(&participant)
                .and_then(|e| e.race.as_ref())
                .ok_or(replication::Error::Shape)?
                .car;
            if self.world_cars.get(&car) != Some(&(participant, true)) {
                return Err(replication::Error::UnknownObject);
            }
            restart::choose(
                players,
                &self.participants,
                content,
                state,
                participant,
                car,
                now_ms,
            )?;
        }
        // A quit (the Leave choice) while pursued holds the cooldown and the
        // event's `participantingamemodelogic` for the pursuit's end row as
        // a finish does ([`Held`], proposal PUR-REL-001: official
        // outlaw-medium-long 11200 and 130656). A Restart and a time-out
        // keep their frames (no official pursued sample); a drag keeps its
        // own (none either). A bust's abandon comes after its pursuit's mode
        // is deleted (`advance_event_busts`), so no pursuit is live for it.
        let hold = exit == Exit::Abandon
            && release_waits(content.family(), self.event_pursued(state, participant));
        let race = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .ok_or(replication::Error::Shape)?;
        race.exit = Some(exit);
        race.pending_outro = None;
        race.deadline = None;
        let first_record = out.records.len();
        let first_deleted = out.deleted.len();
        let presentation = if exit == Exit::Restart {
            // Queue the authored relocation presentation before releasing race
            // HUD state. The relocation owns it until the arrival sequence.
            Some(restart::presentation(
                self,
                crate::garage_logic::Which::InWorldTeleport,
                players,
                participant,
                out,
            )?)
        } else {
            None
        };
        // The racers' live cars, which a Restart deletes one frame after its
        // choice frame (`restart::Choice`).
        let cars: BTreeSet<u16> = race
            .ai
            .iter()
            .flat_map(|grid| grid.racers.members.iter().map(|m| m.ids.vehicle))
            .filter(|&car| {
                players
                    .objects()
                    .get(car)
                    .is_some_and(|o| matches!(o.current, replication::Update::Vehicle { .. }))
            })
            .collect();
        self.event_ai_stop(content, players, race, Some(exit), out)?;
        // A Restart's racer and route changes are placed by
        // `restart::Choice`; every other exit keeps them in the pass's
        // section as before.
        let mut behind = presentation.is_some().then(|| {
            (
                out.records.split_off(first_record),
                out.deleted.split_off(first_deleted),
            )
        });
        // The participant's event logics go at once; the game mode stays until the
        // client leaves it (E994: Events, sound, telemetry, restart, leave and
        // racing logics deleted at the choice).
        let mut gone: Vec<u16> = race.logics.values().copied().collect();
        race.logics.clear();
        if hold {
            hold_release(
                players,
                &mut state.held,
                participant,
                Held {
                    event_id: content.record_id(),
                    presence: std::mem::take(&mut race.scene),
                },
                out,
            )?;
        } else {
            gone.append(&mut race.scene);
        }
        if let Some((_, ghost, _)) = race.sequence.take() {
            gone.push(ghost);
        }
        gone.retain(|g| players.objects().get(*g).is_some());
        players.remove_entities(&gone)?;
        out.deleted.extend(gone);
        let goals = std::mem::take(&mut race.goals);
        match &mut behind {
            // The Actor's goal release follows its route release: one
            // object's records keep their order.
            Some((records, deleted)) => {
                let (record, deletion) = (out.records.len(), out.deleted.len());
                release_goals(players, self.persona, participant, goals, out);
                records.extend(out.records.drain(record..));
                deleted.extend(out.deleted.drain(deletion..));
            }
            None => release_goals(players, self.persona, participant, goals, out),
        }
        if !hold {
            let cooldown =
                content.scene_logic_creation(names::COOLDOWN, players.objects(), participant)?;
            let record = players
                .spawn_entities(vec![cooldown], content.creation_content())?
                .remove(0);
            state.cooldowns.push_back((now_ms + COOLDOWN_MS, record.id));
            out.records.push(record);
        }
        // Restart must not create a transient free-roam scoring session while
        // the old game mode is still leaving. Release it when relocation ends.
        if exit != Exit::Restart {
            suspended.remove(&participant);
        }
        // Pending steps go, except delayed flag calls (they keep their order).
        state
            .steps
            .retain(|(_, p, s)| *p != participant || matches!(s, Step::Flag { .. }));
        state
            .steps
            .push_back((now_ms + FOLLOW_MS, participant, Step::Exiting));
        tracing::info!(participant, ?exit, "owned event exit chosen");
        if let (Some(presentation), Some((records, deleted))) = (presentation, behind) {
            let choice = restart::Choice::split(
                presentation,
                restart::Changes {
                    records: out.records.split_off(first_record),
                    deleted: out.deleted.split_off(first_deleted),
                },
                restart::Changes { records, deleted },
                &cars,
                // Every call that leaves after this pass's section: the
                // pass's own (also those of earlier steps) and the ones
                // other producers left waiting, this tick's included.
                out.rpcs.iter().chain(self.outbound.rpcs.iter()),
            );
            // The choice frame's changes join the pass's section, with the
            // input lock, the loading screen and the voice suppression that
            // the committed membership creates in this pass (`advance`).
            out.records.extend(choice.frame.records);
            out.deleted.extend(choice.frame.deleted);
            out.next_frame.extend(choice.next);
            let (section, events) = choice.behind;
            if !section.deleted.is_empty() || !events.is_empty() {
                out.entries.push((section, events));
            }
            // The world's other AI cars go in the same frames, their
            // participants' Leaves after the teleport
            // (`restart::clear_world_ai`).
            restart::clear_world_ai(self, players, state, participant, out)?;
            out.restarted.push(participant);
        }
        Ok(())
    }

    /// The client left the game mode: delete the game mode with its remaining
    /// owned objects in one frame. Event selected sets keep their children. The
    /// checkpoint disables go with it when no AI racer is left; otherwise
    /// they wait for the racers (`teardown`).
    fn event_left(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        now_ms: u64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let event = content.event();
        let entry = state
            .entries
            .get_mut(&participant)
            .ok_or(replication::Error::Shape)?;
        let mut race = entry.race.take().ok_or(replication::Error::Shape)?;
        let retired = diagnostics::Retired::capture(
            participant,
            &race,
            diagnostics::Retirement::LeaveProcessed,
        );
        if race.exit == Some(Exit::Restart) {
            // The relocation was recorded at the choice; it starts now, and
            // keeps the old mode's course until it has left free roam
            // (`State::roadblock_course`).
            let course = race.started.then_some(race.game_mode);
            if !state
                .restarts
                .get_mut(&participant)
                .is_some_and(|restart| restart.promote(course))
            {
                return Err(replication::Error::Shape);
            }
        }
        // A restart's racers left at the choice; their participants go with
        // the game mode (E1023: in the mode's frame, 4/4; never before it).
        let departed = self.event_ai_departed(players, &mut race)?;
        let racers = self.event_ai_depart(content, players, &mut race, now_ms, out)?;
        release_goals(
            players,
            self.persona,
            participant,
            std::mem::take(&mut race.goals),
            out,
        );
        let world = players.objects();
        let game_mode = race.game_mode;
        let p = Some(participant);
        let call = |state: Gm, method: u32, reference: Option<u16>| {
            content.state_call(world, game_mode, state, method, reference, Arguments::None)
        };
        // The racer left the instance mode's external block state with the
        // mode's end (root `m1`, `instance_mode::event_ended`), not here.
        let mut calls = Vec::new();
        // A mode without the root's secondary state (time trial) sends no
        // departure calls: the official host only deletes its game mode.
        match race.exit {
            _ if !content.has_state(Gm::Main) => {}
            // Completed modes are deleted on the client's acknowledgement.
            // Late state exits seen after a deletion must not be moved before
            // it, where they would act on a still-live game mode.
            Some(Exit::Completed) => {}
            // The same holds for a restart and an abandon (E994: mode deleted
            // 84 ms and 87 ms after the client's leave, rows 7025 and 10031;
            // Final m1, Main m0 and root m4 follow 0.80 s later to the deleted
            // object, rows 7066 and 10078, with root m7 in 7066). The client drops a
            // call whose target is gone without effect (E1288 client trace:
            // the apply step 0x14411c9a0 returns on a null object at
            // 0x14411cb07), so the official calls never act; sent before the
            // deletion they would. None is sent.
            Some(Exit::Restart | Exit::Abandon) => {}
            None => {
                calls.push(call(Gm::Root, 4, p)?);
                calls.push(call(Gm::Main, 0, p)?);
                calls.push(call(Gm::Final, 1, p)?);
            }
            Some(Exit::TimedOut) => {
                calls.push(call(Gm::Root, 7, None)?);
                calls.push(call(Gm::Final, 1, p)?);
                calls.push(call(Gm::Main, 0, p)?);
                calls.push(call(Gm::Root, 4, p)?);
            }
        }
        let mut disables = Vec::new();
        for &(key, serializer) in &event.game_mode.checkpoints {
            let (scene, selector) = world
                .scene_endpoint(key, serializer)
                .ok_or(replication::Error::UnknownObject)?;
            disables.push(event_logic::call(
                world,
                scene,
                selector,
                1,
                None,
                Arguments::None,
            )?);
        }
        let disables = match racers {
            // Racers still in the world keep the route enabled (`teardown`).
            Some((racers, outros, participants))
                if !racers.members.is_empty()
                    || participants
                        .iter()
                        .any(|&p| players.objects().get(p).is_some()) =>
            {
                let teardown = teardown::Teardown {
                    event_id: content.record_id(),
                    racers,
                    outros,
                    participants,
                    checkpoints: event.game_mode.checkpoints.clone(),
                    disables: disables.into_iter().map(HostRpc::GameMode).collect(),
                };
                self.event_teardown_begin(players, state, teardown, out)?;
                Vec::new()
            }
            _ => disables,
        };
        calls.extend(disables);
        let mut gone: Vec<u16> = race.logics.values().copied().collect();
        gone.extend(race.scene);
        gone.extend(race.sequence.map(|(_, g, _)| g));
        gone.push(game_mode);
        gone.retain(|g| players.objects().get(*g).is_some());
        players.remove_entities(&gone)?;
        if matches!(race.exit, Some(Exit::Restart | Exit::Abandon)) {
            // The deletion goes in the next frame (E994: 84 ms and 87 ms after
            // the leave), as a section. It waits only for earlier calls that
            // name the deleted objects (the exit's mode states), not for the
            // unrelated volume calls still queued from the exit, which held
            // the deletion as an entry for 850 ms. The checkpoint disables
            // name only their scenes.
            out.rpcs.extend(calls.into_iter().map(HostRpc::GameMode));
            out.deleted.extend(gone.iter().copied());
            out.deleted.extend(departed.iter().copied());
            tracing::info!(participant, game_mode, deleted = ?gone, ?departed, exit = ?race.exit, "owned event game mode left");
            return Ok(());
        }
        // Calls on the deleted objects precede the deletion in the same frame,
        // fifteen notifications per frame at most.
        let mut calls: Vec<HostRpc> = calls.into_iter().map(HostRpc::GameMode).collect();
        let tail = calls.split_off(
            calls
                .len()
                .saturating_sub(nfs_world::session::MAX_EAGER_NOTIFICATIONS),
        );
        out.rpcs.extend(calls);
        // Departed racers exist only after a Restart (above); kept complete.
        let deleted = gone.iter().chain(&departed).copied().collect();
        out.entries.push((packed(Vec::new(), deleted), tail));
        out.retired.push(retired);
        tracing::info!(participant, game_mode, deleted = ?gone, exit = ?race.exit, "owned event game mode left");
        Ok(())
    }
}

#[cfg(test)]
pub(super) mod tests;

/// The banked score (`driftscoreresult`) a drift score logic holds for a
/// participant, without the running chain. `scoring_owner` is the key the
/// session writes that participant's properties under, its inputs'
/// participant: the human's persona (`scoring_inputs`), an opponent's own
/// participant id (its host session, `scoring::drift`).
pub(super) fn drift_bank(
    content: &crate::scoring::Content,
    which: crate::scoring::Which,
    session: &nfs_world::scoring::interpreter::Session,
    scoring_owner: u64,
) -> Option<i32> {
    let result = content.drift_result(which)?;
    Some(
        session
            .participant_property(scoring_owner, result)
            .unwrap_or(0),
    )
}

/// A drift score session's total: its banked `driftscoreresult` plus the
/// running chain it has not banked yet (`scoring_owner` as `drift_bank`).
pub(super) fn drift_total(
    content: &crate::scoring::Content,
    family: event_logic::Family,
    which: crate::scoring::Which,
    session: &nfs_world::scoring::interpreter::Session,
    scoring_owner: u64,
) -> Option<i32> {
    let result = content.drift_result(which)?;
    let bank = session
        .participant_property(scoring_owner, result)
        .unwrap_or(0);
    let (asset, index) = (family.score_logic()?, family.score_chain()?);
    let chain = session
        .program()
        .nodes
        .iter()
        .position(|n| {
            n.identity.asset == asset
                && n.identity.index == index as u32
                && matches!(n.behavior, nfs_world::scoring::program::Behavior::Synced(_))
        })
        .and_then(|node| {
            session
                .read(nfs_world::scoring::properties::Port {
                    node: node as u16,
                    field: nfs_world::scoring::nodes::OUT,
                })
                .ok()
                .flatten()
        })
        .and_then(|v| match v {
            nfs_world::scoring::value::Value::Integer(v) => Some(v),
            _ => None,
        })
        .unwrap_or(0);
    bank.checked_add(chain)
}
