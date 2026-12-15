// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Owned race event (E994–E996): one installed event's start-area logics, game mode,
//! game-mode and scene logics and sequences as replicated creations for one
//! participant, and the host calls on them. Pure: the listener owns the lifecycle,
//! timing and delivery. Layouts, bindings and reward values come from the
//! installation; synchronized values come from the participant's own event state,
//! and a value without an owned source is sent absent, never invented.
use nfs_content::{
    events::{Binding, Event, Field, Layout, Rewards, SceneLogic, Sequence},
    scoring::participant_properties::Property,
};
use nfs_protocol::world::rpc::Serial;
use nfs_world::{
    game_mode::{Arguments, Call},
    replication::{
        Error, Initial as RecordInitial,
        entity::{
            Body, Initial, Kind, Rpc, Update,
            creation::{Asset, Catalog, Content as CreationContent, Creation, Prefix},
        },
        goto_waypoint, speed_limit,
        state::World,
        sublevel, wander,
    },
};
use std::collections::{BTreeMap, BTreeSet};

/// The race intro's played event (`gotowaypointraceintrosequence`, E995).
pub const RACE_INTRO_READY: u32 = 14_506_768;
/// The drift intro's played event (`driftintrosequence`, E1026/E1284).
pub const DRIFT_INTRO_READY: u32 = 26_372_973;
/// The drag intro's played event: the client reports it on the
/// `dragraceintrosequence`'s entity 1 (its EventSync #76, driven by the last
/// camera mode, stops the sequence), and the host's Stop follows (official
/// outlaw-drag 001: first report 1056.904, Stop 1057.083; E1285 4105.1-4105.5).
pub const DRAG_INTRO_READY: u32 = 15_887_474;
/// The drag start countdown's delay from the start-area states and the
/// countdown's from the start-countdown states (`DragRace_Parameters`
/// 0x7536d678 and 0x7fbe40f2 from DragRaceTuningParameters, 20.0 and 4.0;
/// the mode's synced remaining times at creation, E1285 c132 20.0 and c131
/// 4.0; observed 19.7-20.1 s and 4.0 s in the official drags).
pub const DRAG_START_DELAY_S: f32 = 20.;
pub const DRAG_COUNTDOWN_DELAY_S: f32 = 4.;
/// The start countdown's delay while the human has not done the drag
/// tutorial: the mode's FloatHub #57 takes its second input, FloatEntity #56
/// 30.0, when StateReporter #210 (on state #72) finds the participant's
/// `DragRace_Parameters` 0x68528f59 Boolean false (BoolParticipantProperty
/// accessor #29, CompareBool #40 OnFalse). Official outlaw-drag 001, the
/// account's first drag: 30,001 ms; outlaw-drag 002 later in that session
/// 19.7 s.
pub const DRAG_FIRST_START_DELAY_S: f32 = 30.;
/// The host's event-start fire on `gameplay/eventtelemetrylogic` (E1288): the
/// logic's only networked connection is its third `EventConnections` row
/// (index 2, NetworkedClient, server CompareBool `OnTrue` to the client
/// CompareBool's `In`), driven by the game mode's `OnStart`. As for remote
/// scoring fires (E914), the event is the authored row index and the entity
/// the networked bus ordinal; every official start of the five families fires
/// `[2]` on entity 1 once per game mode (20 of 20).
pub const TELEMETRY_START_EVENT: u32 = 2;
pub const TELEMETRY_START_ENTITY: u32 = 1;

pub mod availability;
pub mod catalog;
mod instance_mode;
pub use instance_mode::InstanceState;
pub mod lifecycle;
pub mod request;

/// Native waypoint-channel command, shared by races and solo story drives.
/// The second flag is the authored DoDrift (E1284: drift contest and drift
/// trial goals carry `[false, true]`, races `[false, false]`); the word is
/// the authored lap count (circuit 2, drift contest 7).
pub(crate) fn route_goal(
    mode: &nfs_content::events::GameMode,
) -> Result<goto_waypoint::Initial, Error> {
    let drift = mode.drift.ok_or(Error::Unsupported)?;
    if mode.points.is_empty()
        || mode.points.len() > goto_waypoint::MAX_WAYPOINTS
        || mode.points.len() != mode.checkpoints.len()
        || mode.points.iter().flatten().any(|v| !v.is_finite())
    {
        return Err(Error::Shape);
    }
    Ok(goto_waypoint::Initial {
        selector: 0,
        serial: 1,
        allocation_serial: 0,
        waypoint: 0,
        word: mode.laps,
        points: mode.points.iter().map(|p| p.map(f32::to_bits)).collect(),
        flags: [false, drift],
        radius: 150f32.to_bits(),
        progress_updates: true,
    })
}

/// The waypoints state's method-3 car ID: the client name hash (djb2 with XOR) of the
/// car's lower-case blueprint path (E996: 762201586 is
/// `vehicles/player/car_subaru_brzpremium_2014/car_subaru_brzpremium_2014`, the car
/// raced in E994 and the account's favourite-car ID).
pub fn car_id(blueprint: &str) -> u32 {
    nfs_content::events::record_id(blueprint)
}

/// Game-mode serializers the lifecycle calls, by declaring asset and class.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum State {
    /// Root (selector 0): participant join/leave notifications and the end call.
    Root,
    WaitForAi,
    Main,
    Final,
    Countdown,
    Waypoints,
    Dnf,
    DnfTriggered,
    ResultReporting,
    Finish,
    /// EventInfoPresentationDataCollector: a participant's race position.
    Positions,
    /// IntParticipantPropertyClientNotification: the local participant's position.
    LocalPosition,
    DnfState,
    /// Spawn-AI prefab state after its wait; distinct from the root main state.
    AiSpawned,
    /// The touge's holding state between the first line crossing and the
    /// outro (`tougeholdinggamemodestateprefab`).
    Holding,
}
/// The installed game-mode families this server models, by the launched
/// mode's root asset. Event ids do not name their family reliably
/// (`drifttrial_029` launches the time-trial mode), the mode asset does.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Family {
    Sprint,
    Circuit,
    TimeTrial,
    DriftTrial,
    DriftContest,
    /// `tougegamemode`: a one-lap drift race placed by drift score when the
    /// holding timer that the first line crossing starts runs out (official
    /// outlaw-medium, MRO and drift-prestige touge runs, grounding
    /// 2026-12-03).
    Touge,
    /// `dragracegamemode`, drag_race_001..005 (E1285, outlaw-drag, robyn,
    /// amy-hard and outlaw-medium-long official decodes).
    Drag,
    /// `timeattackgamemode`: laps of a circuit until the authored event timer
    /// runs out, then everyone is placed (DRAFT `specs/events/time-attack.feature`;
    /// OBSERVED official Amy Medium flow 9: story root 6413, tracking at row
    /// 75383, result analysis and awards at row 85283, 180.006 s later, the
    /// installed 180 s EventTime of `timeattack_014_nar`).
    TimeAttack,
    /// `gymkhanagamemode`: a one-lap route scored by the gymkhana score logic
    /// and finished at the last checkpoint (DRAFT `specs/events/gymkhana.feature`;
    /// OBSERVED official Amy Medium flow 21: the ordinary `gymkhana_022`, root
    /// 6938, and the narrative `gymkhana_022_nar`, root 8013, each 43
    /// checkpoint crossings of owner 253 with the finish at checkpoint 42).
    Gymkhana,
}
impl Family {
    pub fn of(game_mode: &str) -> Option<Self> {
        Some(match game_mode {
            "gameplay/gamemodes/racegamemode" => Self::Sprint,
            "gameplay/gamemodes/circuitracegamemode" => Self::Circuit,
            "gameplay/gamemodes/timetrialgamemode" => Self::TimeTrial,
            "gameplay/gamemodes/drifttrialgamemode" => Self::DriftTrial,
            "gameplay/gamemodes/driftcontestgamemode" => Self::DriftContest,
            "gameplay/gamemodes/tougegamemode" => Self::Touge,
            "gameplay/gamemodes/dragracegamemode" => Self::Drag,
            request::TIME_ATTACK_MODE => Self::TimeAttack,
            request::GYMKHANA_MODE => Self::Gymkhana,
            _ => return None,
        })
    }
    /// The mode's sound logic, created with the game mode (E1284: races
    /// `gamemodesoundplb`, drift contests the unruly variant, trials none;
    /// official touge_002 at 80.498 s: the touge creates none).
    pub fn sound(self) -> Option<&'static str> {
        match self {
            // OBSERVED: the story Time Attack creates `gamemodesoundplb` 6415
            // with its root 6413 (flow 9 row 74661).
            Self::Sprint | Self::Circuit | Self::TimeAttack => Some(request::SOUND),
            Self::DriftContest => Some("gameplay/gamemodes/gamemodesoundunrulyplb"),
            // No sound logic among the official drag creations (outlaw-drag
            // 001 1046.503-1046.683 s, E1285 4094.739-4096.038 s).
            // OBSERVED: neither official gymkhana start creates a sound logic
            // (flow 21 rows 71172 and 81132: the mode, the drift intro, the
            // leave, restart, intro, telemetry, in-mode, logic-telemetry and
            // starting logics).
            Self::TimeTrial | Self::DriftTrial | Self::Touge | Self::Drag | Self::Gymkhana => None,
        }
    }
    /// The drift families' score logic, created with the driving style
    /// (official drift trial 023 ghost 1774, contest 029 ghost 8134, touge
    /// 002 ghost 772).
    pub fn score_logic(self) -> Option<&'static str> {
        match self {
            Self::DriftTrial => Some("gameplay/scoring/drifttrialscorelogic"),
            Self::DriftContest => Some("gameplay/scoring/driftcontestscorelogic"),
            Self::Touge => Some("gameplay/scoring/tougescorelogic"),
            // OBSERVED: one per owner, created with the driving style in the
            // countdown frame (flow 21 rows 71742 and 81670, ghosts 6959 and
            // 8039, participant 253).
            Self::Gymkhana => Some(GYMKHANA_SCORE),
            Self::Sprint | Self::Circuit | Self::TimeTrial | Self::Drag | Self::TimeAttack => None,
        }
    }
    /// The score logic's synchronized running chain (official ghost field 6):
    /// the trial's object 5, the contest's object 6, the touge's object 8
    /// (the SyncedInt the drift core's chain output feeds; official touge
    /// 002: field 6 climbs 23 -> 5807, then the bank, field 5, is 5807 at
    /// 120.701 s). A finish adds the unbanked chain to the bank (official
    /// trial 023_nar: bank 30440 plus chain 2230 = result 32670).
    pub fn score_chain(self) -> Option<usize> {
        match self {
            Self::DriftTrial => Some(5),
            Self::DriftContest => Some(6),
            Self::Touge => Some(8),
            Self::Gymkhana => Some(GYMKHANA_SCORE_CHAIN),
            Self::Sprint | Self::Circuit | Self::TimeTrial | Self::Drag | Self::TimeAttack => None,
        }
    }
    /// The intro sequence (drift modes and touges play the drift intro,
    /// E1284; official touge 002 at 80.699 s).
    pub fn intro_sequence(self) -> &'static str {
        match self {
            Self::Sprint | Self::Circuit | Self::TimeTrial | Self::TimeAttack => {
                request::INTRO_SEQUENCE
            }
            // OBSERVED: both official gymkhana starts create the drift intro,
            // then the countdown sequence (flow 21 rows 71172/71735 and
            // 81132/81670).
            Self::DriftTrial | Self::DriftContest | Self::Touge | Self::Gymkhana => {
                "gameplay/sequences/driftintrosequence"
            }
            Self::Drag => "gameplay/sequences/dragraceintrosequence",
        }
    }
    /// The client logic event on the intro sequence's entity 1 that reports
    /// the intro played, after which the host stops it. The drift intro has
    /// its own: every official drift intro (E1026 drift contest D1, E1284
    /// drift trial 023 twice and drift contest 027) reports 26372973 10.35-10.39 s
    /// after the creation and the host's Stop follows 0.1-0.4 s later.
    pub fn intro_ready(self) -> u32 {
        match self {
            Self::Sprint | Self::Circuit | Self::TimeTrial | Self::TimeAttack => RACE_INTRO_READY,
            // INFERRED for the gymkhana: the same drift intro sequence.
            Self::DriftTrial | Self::DriftContest | Self::Touge | Self::Gymkhana => {
                DRIFT_INTRO_READY
            }
            Self::Drag => DRAG_INTRO_READY,
        }
    }
    /// The result-tracking logic created with the race logics, if any.
    pub fn result_tracking(self) -> Option<&'static str> {
        match self {
            // Official drags create it in the countdown frame (outlaw-drag
            // 001 #4062 at 1091.287 s).
            Self::Sprint | Self::Circuit | Self::Drag => Some(request::RESULT_TRACKING),
            Self::TimeTrial => Some("gameplay/scoring/timetrialeventresulttrackinglogic"),
            // OBSERVED: 6478 at flow 9 row 75383, with the driving style.
            Self::TimeAttack => Some(TIME_ATTACK_TRACKING),
            // OBSERVED: no tracking logic among either official gymkhana's
            // creations (flow 21 rows 71172-79546 and 81132-88394), none
            // among the installed mode's logics.
            Self::DriftTrial | Self::DriftContest | Self::Touge | Self::Gymkhana => None,
        }
    }
    /// Whether the race's ongoing position score runs (races only).
    pub fn ongoing_score(self) -> bool {
        // Drags too (outlaw-drag 001 #4061 raceeventongoingscore, with the
        // ongoing collector's s69/s70 calls from the countdown frame on).
        matches!(self, Self::Sprint | Self::Circuit | Self::Drag)
    }
    /// The results logic the finish creates; it presents the shared result,
    /// reward and group-play values. A touge presents the drift contest's
    /// analysis (official touge 002 at 270.001 s).
    pub fn results_logic(self) -> &'static str {
        match self {
            // Official drags create the race outro logic at the finish
            // (outlaw-drag 001 #4149 at 1109.493 s).
            Self::Sprint | Self::Circuit | Self::Drag => request::OUTRO,
            Self::TimeTrial => "gameplay/scoring/timetrialeventresultanalysislogic",
            // OBSERVED: 7484 at flow 9 row 85283, beside the awards 7483.
            Self::TimeAttack => TIME_ATTACK_ANALYSIS,
            Self::DriftTrial => "gameplay/scoring/drifttrialeventresultanalysislogic",
            Self::DriftContest | Self::Touge => {
                "gameplay/scoring/driftcontesteventresultanalysislogic"
            }
            // OBSERVED: 7737 at flow 21 row 79091 and 784 at row 87913, with
            // the awards and the wander outro.
            Self::Gymkhana => GYMKHANA_ANALYSIS,
        }
    }
    /// Whether a finish ranks the participants by crossing order. A time
    /// trial is judged against its target instead (E1284: target-93
    /// position 1 beaten, 0 not); drift contests and touges by score.
    pub fn ranked(self) -> bool {
        // A drag is ranked against its one opponent (every official drag:
        // target-93 position 1 of 2, telemetry ENDS plce=1).
        matches!(self, Self::Sprint | Self::Circuit | Self::Drag)
    }
    /// Whether a line crossing enters a holding state whose timer ends the
    /// event for everyone, placed by score (`tougeholdinggamemodestateprefab`;
    /// official touge runs: the first entry starts the timer, the human need
    /// not cross).
    pub fn holds_at_line(self) -> bool {
        self == Self::Touge
    }
    /// Whether the participant set is created in the mode's start frame and
    /// goes with the intro in the countdown frame, which creates none:
    /// touges (official touge 002) and time attacks (OBSERVED flow 9: set
    /// 6417 created with root 6413 at row 74661, deleted with the intro
    /// participant logic 6418 at row 75383, where only the tracking 6478 and
    /// the driving style 6472 are created).
    pub fn set_with_intro(self) -> bool {
        matches!(self, Self::Touge | Self::TimeAttack)
    }
    /// Whether the event ends for everyone when its authored EventTime runs
    /// out after the start, not at the route's end: drift contests (official
    /// 029: the Waypoints state lasts the 120 s EventTime) and time attacks
    /// (official flow 9: tracking 1,493.224 s, result analysis 1,673.230 s =
    /// 180.006 s, the installed 180 s EventTime; the mode authors no
    /// FinishLine transition, Waypoints leaves to the outro on its timer).
    pub fn ends_on_timer(self) -> bool {
        matches!(self, Self::DriftContest | Self::TimeAttack)
    }
    /// Whether the family's opponents run their own copy of the score logic
    /// on the host (drift contests, E1026 029; touges, official touge 002:
    /// AI scores beside the player's in the standings slots).
    pub fn scores_opponents(self) -> bool {
        matches!(self, Self::DriftContest | Self::Touge)
    }
    /// The account's 2050/71 `COMP` value this family records (E1288 census
    /// of the final official Amy Hard 2050/71 reply, 282 rows, and E1026): a
    /// constant per speed-wall kind, circuit and drift contest 1, time and
    /// drift trials and touge (4 of 4) 0. Sprints record their 0-based best
    /// position: every observed official sprint row is 0 (14 of 14) and no
    /// second place recorded as 1 was ever seen, so this is the current
    /// rule, not an observation (E1288 O6). A time-attack family would
    /// record 1.
    pub fn record_completion(self) -> RecordCompletion {
        match self {
            Self::Sprint => RecordCompletion::Position,
            // INFERRED from the per-kind constant above: the ordinary
            // `timeattack_014` shares the time-attack wall kind (no official
            // 2050/71 row of it was censused).
            // INFERRED likewise for the gymkhana: its wall kind
            // (ScoreRepPosition) is the drift contest's (no official 2050/71
            // gymkhana row was censused).
            Self::Circuit | Self::DriftContest | Self::TimeAttack | Self::Gymkhana => {
                RecordCompletion::Constant(1)
            }
            // DragRace COMP 0 in all 5 rows of the same census.
            Self::TimeTrial | Self::DriftTrial | Self::Touge | Self::Drag => {
                RecordCompletion::Constant(0)
            }
        }
    }
}

/// The order of an event finish's two Total-keeper calls: the event REP and
/// the awards logic's 1,000 (E1288: separate ScoreAward calls, adjacent
/// among keeper calls). Sprint, circuit and the one drag sample send REP then
/// award (14 of 14); drift contest, touge, drift trial, drift train and time
/// trial send award then REP (12 of 12). The split follows the family on 26
/// of 26 finishes and the outro or result-analysis logic on the 20 where the
/// decode names it; which attribute the client keys on is untraced, so the
/// order is resolved from the finish logic by an explicit list.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScoreOrder {
    RepFirst,
    AwardFirst,
}
/// The SpeedWall category of drag events.
pub const DRAG_WALL: &str = "SpeedWall_DragRace";
/// The time attack's result-tracking logic (official 6478, flow 9 row 75383).
pub const TIME_ATTACK_TRACKING: &str = "gameplay/scoring/timeattackresulttrackinglogic";
/// The time attack's result analysis (official 7484, flow 9 row 85283).
pub const TIME_ATTACK_ANALYSIS: &str = "gameplay/scoring/timeattackresultanalysislogic";
/// The gymkhana's per-owner score logic (official 6959 and 8039, flow 21).
pub const GYMKHANA_SCORE: &str = "gameplay/scoring/gymkhanascorelogic";
/// The gymkhana score logic's synchronized running chain: object 7, its ghost
/// field 6 beside the bank in field 5 (object 2), the touge's arrangement
/// (fields 5 and 6: objects 1 and 8). READ, installed layout; OBSERVED
/// official gymkhanas: field 5 already holds the wall score with field 6 at 0
/// in the last update (30,947 at flow 21 row 78726; 38,802 at row 87669).
pub const GYMKHANA_SCORE_CHAIN: usize = 7;
/// The gymkhana's result analysis (official 7737 and 784, flow 21).
pub const GYMKHANA_ANALYSIS: &str = "gameplay/scoring/gymkhanaeventresultanalysislogic";
impl ScoreOrder {
    /// The order for an event whose finish creates `finish_logic`, in the
    /// SpeedWall `category`. No suffix match: `raceeventresultanalysislogic`
    /// holds no score and is unsupported like any other unlisted logic.
    /// Drag events resolve to REP first through an explicit override: the
    /// one official drag finish (E1285 4145.738 s) sent REP first with an
    /// unnamed outro logic, while canonical prepares drag events in the
    /// time-trial mode (`score_order=drag-sample-1/1 (hypothesis)`).
    pub fn resolve(finish_logic: &str, category: &str) -> Result<Self, Error> {
        let order = match finish_logic {
            "gameplay/scoring/raceeventoutrologic" => Self::RepFirst,
            "gameplay/scoring/driftcontesteventresultanalysislogic"
            | "gameplay/scoring/drifttrialeventresultanalysislogic"
            | "gameplay/scoring/timetrialeventresultanalysislogic" => Self::AwardFirst,
            // INFERRED: every result-analysis finish logic of the census sends
            // the award first (20 of 20 named); no official time-attack
            // keeper pair was censused.
            TIME_ATTACK_ANALYSIS => Self::AwardFirst,
            // INFERRED likewise: no official gymkhana keeper pair was
            // censused.
            GYMKHANA_ANALYSIS => Self::AwardFirst,
            _ => return Err(Error::Unsupported),
        };
        Ok(if category == DRAG_WALL {
            Self::RepFirst
        } else {
            order
        })
    }
}

/// How an event record's `COMP` field is written (for the records owner).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecordCompletion {
    /// The best 0-based finishing position.
    Position,
    /// The same value for every attempt of the family.
    Constant(u32),
}

/// The lifecycle states the host calls, resolved from the installed mode's
/// authored state graph rather than from fixed prefab names. Every family
/// shares the mechanism (E1284: selectors from the prepared layouts match
/// the official host calls in each family); the prefabs differ
/// (`waypointgamemodestateprefab`, `drifttrialwaypointgamemodestateprefab`,
/// `timedeventgamemodestateprefab`), and finish, result reporting, the
/// root's secondary state, the DNF state and the race-position collector are
/// optional.
fn resolve_states(event: &Event) -> Result<BTreeMap<State, usize>, Error> {
    use nfs_content::events::lifecycle::{StateKind, TransitionKind};
    let lifecycle = &event.game_mode.lifecycle;
    let fields = &event.game_mode.layout.fields;
    let kind = |serializer: usize| {
        lifecycle
            .states
            .iter()
            .find(|s| s.serializer == serializer)
            .map(|s| s.kind)
    };
    let unique_state = |wanted: StateKind| -> Result<usize, Error> {
        let mut found = lifecycle.states.iter().filter(|s| s.kind == wanted);
        let state = found.next().ok_or(Error::Unsupported)?;
        if found.next().is_some() {
            return Err(Error::DuplicateObject);
        }
        Ok(state.serializer)
    };
    let unique_transition = |wanted: TransitionKind| -> Result<&_, Error> {
        let mut found = lifecycle.transitions.iter().filter(|t| t.kind == wanted);
        let transition = found.next().ok_or(Error::Unsupported)?;
        if found.next().is_some() {
            return Err(Error::DuplicateObject);
        }
        Ok(transition)
    };
    // The single target of the transitions of `wanted` kind leaving `source`.
    let next = |source: usize, wanted: TransitionKind| -> Result<Option<usize>, Error> {
        let targets: BTreeSet<_> = lifecycle
            .transitions
            .iter()
            .filter(|t| {
                t.kind == wanted
                    && t.sources
                        .iter()
                        .any(|s| s.port == 0 && s.serializer == source)
            })
            .filter_map(|t| t.target.filter(|e| e.port == 0).map(|e| e.serializer))
            .collect();
        match targets.len() {
            0 => Ok(None),
            1 => Ok(targets.into_iter().next()),
            _ => Err(Error::DuplicateObject),
        }
    };
    let spawner = |name: &str| -> Result<usize, Error> {
        event
            .sequences
            .iter()
            .find(|s| s.layout.blueprint == name)
            .and_then(|s| s.spawner)
            .ok_or(Error::Unsupported)
    };
    let mut states = BTreeMap::from([(State::Root, 0)]);
    let countdown = unique_state(StateKind::Countdown)?;
    let waypoints = unique_state(StateKind::Waypoints)?;
    let waiting = unique_state(StateKind::WaitForAi)?;
    states.insert(State::Countdown, countdown);
    states.insert(State::Waypoints, waypoints);
    states.insert(State::WaitForAi, waiting);
    let final_state = lifecycle.final_state;
    if kind(final_state) != Some(StateKind::Simple) {
        return Err(Error::Unsupported);
    }
    states.insert(State::Final, final_state);
    let dnf = unique_transition(TransitionKind::Dnf)?;
    if !dnf
        .sources
        .iter()
        .any(|s| s.port == 0 && s.serializer == waypoints)
    {
        return Err(Error::Unsupported);
    }
    states.insert(State::Dnf, dnf.serializer);
    states.insert(
        State::DnfTriggered,
        unique_transition(TransitionKind::DnfTriggered)?.serializer,
    );
    let spawned = next(waiting, TransitionKind::Completed)?.ok_or(Error::Unsupported)?;
    if kind(spawned) != Some(StateKind::GameMode) {
        return Err(Error::Unsupported);
    }
    states.insert(State::AiSpawned, spawned);
    // The root's secondary state, entered at departure (none in time trials).
    if let Some(main) = lifecycle.root_state {
        if kind(main) != Some(StateKind::GameMode) {
            return Err(Error::Unsupported);
        }
        states.insert(State::Main, main);
    }
    let outro = spawner(request::OUTRO_SEQUENCE)?;
    // Result reporting follows the outro when a state sits between it and
    // the final state (absent in the drift trial: its root state does).
    if let Some(reporting) = next(outro, TransitionKind::Completed)?
        && reporting != final_state
    {
        if kind(reporting) != Some(StateKind::GameMode)
            || next(reporting, TransitionKind::Completed)? != Some(final_state)
        {
            return Err(Error::Unsupported);
        }
        states.insert(State::ResultReporting, reporting);
    }
    // A finish state between the finish line and the outro (races), or the
    // touge's holding state, which the outro's Triggered transition leaves
    // together with Waypoints (`tougeholdinggamemodestateprefab`: its shared
    // timer runs 5.0 s; official touge 002 holding 265.002 s, outro
    // 270.001 s).
    if let Some(finish) = next(waypoints, TransitionKind::FinishLine)?
        && finish != outro
    {
        if kind(finish) != Some(StateKind::GameMode) {
            return Err(Error::Unsupported);
        }
        if next(finish, TransitionKind::Completed)? == Some(outro) {
            states.insert(State::Finish, finish);
        } else if next(finish, TransitionKind::Completed)?.is_none()
            && next(finish, TransitionKind::Triggered)? == Some(outro)
            && next(waypoints, TransitionKind::Triggered)? == Some(outro)
        {
            states.insert(State::Holding, finish);
        } else {
            return Err(Error::Unsupported);
        }
    }
    if let Some(target) = dnf.target.filter(|e| e.port == 0).map(|e| e.serializer)
        && target != final_state
    {
        if kind(target) != Some(StateKind::GameMode) {
            return Err(Error::Unsupported);
        }
        states.insert(State::DnfState, target);
    }
    // The ongoing race-position collector and its local notification.
    let collector = |class: &str| {
        let mut found = fields
            .iter()
            .enumerate()
            .filter(|(_, f)| f.asset == STANDINGS && f.class == class);
        match (found.next(), found.next()) {
            (None, _) => Ok(None),
            (Some((index, _)), None) => Ok(Some(index)),
            _ => Err(Error::DuplicateObject),
        }
    };
    match (
        collector("EventInfoPresentationDataCollectorEntityData")?,
        collector("IntParticipantPropertyClientNotificationEntityData")?,
    ) {
        (Some(positions), Some(local)) => {
            states.insert(State::Positions, positions);
            states.insert(State::LocalPosition, local);
        }
        (None, None) => {}
        _ => return Err(Error::Unsupported),
    }
    Ok(states)
}
const STANDINGS: &str = "gameplay/gamemodes/ongoingscoringprefab";

/// The drag mode's pre-race states that its own authored transitions reach,
/// resolved from the installed lifecycle (`dragracegamemode`; official
/// selectors of E1285 #1792 and outlaw-drag #3864 in brackets, both decodes
/// publish selector = component below c131 and component - 2 from c133).
///
/// The states between the start-area choice and the start countdown (lane
/// approach `GoToZone1/2`, `HumanWaitForBurnoutState1/2`, `HumansReady1/2`,
/// `AIGoToZone1/2`, `AIWaitForBurnoutEnd`, `AIArrived`) are entered by
/// `ParticipantLogicParticipantTransition`s inside the logics those states
/// spawn (`selectstartvolume`, `waitparticipanttostartarea`,
/// `waitforburnout`, `dragracehumanreadylogic`, `aigotozone`,
/// `aidoburnoutplb`), which run on the host and read the participant's
/// vehicle (burnout and physics queries) and its lane-volume sets. The ones
/// the host model drives (the lane choice, the approaches, the human
/// burnout's completion, the opponent's burnout and arrival) are resolved
/// through the channels their spawners bind ([`DragLanes`]); the ready
/// logic's own way back to the approach is not modelled
/// (`net::players::events::drag_race`).
#[derive(Clone, Debug, PartialEq)]
pub struct DragStates {
    /// Entered from the intro spawner's completion [s165 = c168]; its AI
    /// filter sends AI to `ai_select` and humans to `human_pregame`.
    pub intro_done: usize,
    /// `FirstHumanPreGameState` [s153 = c155].
    pub human_pregame: usize,
    /// `AISelectStartAreaState` [s99 = c99].
    pub ai_select: usize,
    /// `HumanSelectStartAreaState` [s100 = c100], the human pre-game state's
    /// completion.
    pub human_select: usize,
    /// The start countdown's two sources, entered and left together
    /// (`StartCountDownState` [s112 = c112] and `AIStartCountDownState`
    /// [s131 = c133]; E1285 both m0 at 4125.437 and m1 at 4129.439 s); their
    /// triggered transition enters the countdown state.
    pub start: [usize; 2],
    /// `dragracefailedstartstate`'s updateable state [c158]: the content's
    /// false-start rule. A triggered transition reaches it from every lane
    /// approach and start-area state (`false_start_sources`), and it
    /// completes into the DNF state. No official decode has a false start.
    pub false_start: usize,
    pub false_start_sources: Vec<usize>,
    /// The lanes, their approach states and their logics.
    pub lanes: DragLanes,
}

/// The two lanes of a drag and the states and logics the host model drives,
/// read from the spawners' bound channels (`nfs_content::events::drag`).
/// Index 0 is zone 1, 1 is zone 2 (official selectors in brackets; E1285,
/// outlaw-drag 001).
#[derive(Clone, Debug, PartialEq)]
pub struct DragLanes {
    /// Each zone's start-box locator (world position).
    pub points: [[f32; 3]; 2],
    /// Each zone's `VolumeParticipantSetFilter` [s126, s127].
    pub filters: [usize; 2],
    /// The human's `selectstartvolume` occurrence (spawned in the human
    /// start-area state) and its zone targets `HumanGoToZone1/2` [s102, s103].
    pub human_select_logic: usize,
    pub human_goto: [usize; 2],
    /// Each human approach's `waitparticipanttostartarea` occurrence and its
    /// target `HumanWaitForBurnoutState1/2` [s95, s143].
    pub human_wait_logic: [usize; 2],
    pub human_burnout: [usize; 2],
    /// Each burnout state's `waitforburnout` occurrence.
    pub burnout_logic: [usize; 2],
    /// Each burnout's completion target `HumansReady1/2` [s95's ready
    /// state, s134]: the `waitforburnout` target link that is not its way
    /// back to the approach (#73 and #74 in `waitforburnout`), and the
    /// `dragracehumanreadylogic` occurrence it spawns.
    pub human_ready: [usize; 2],
    pub ready_logic: [usize; 2],
    /// The states that hold the human's check logics
    /// (`dragracechecklocalplayerplb` and `fpptoippconverterlogic`, one
    /// adapter, `dragracegamemode` #201; `dragracefailedstartmessages`
    /// follows them in every official row): zone 1's burnout state is one
    /// of them, zone 2's is not (official
    /// robyn 003 keeps them through its zone-1 burnout; E1285, outlaw-drag
    /// 001 and outlaw-medium-long delete them at the zone-2 burnout entry and
    /// create them again at the ready state). The human start-countdown
    /// state is one too (`StartCountDownState` #63; no capture shows a human
    /// entering it from its zone-2 burnout state).
    pub check_states: Vec<usize>,
    /// The AI's zone targets `AIGoToZone1/2` [s96, s101], their shared
    /// target `AIWaitForBurnoutEnd` [s94] and its target `AIArrived` [s106].
    pub ai_goto: [usize; 2],
    pub ai_burnout: usize,
    pub ai_arrived: usize,
    /// The `inplacerpmminigame` occurrence spawned in the human start
    /// countdown state.
    /// `StartCountDownState` [s112] and `AIStartCountDownState` [s131].
    pub human_start: usize,
    pub ai_start: usize,
    pub rpm_logic: usize,
}

fn resolve_drag_states(
    event: &Event,
    states: &BTreeMap<State, usize>,
) -> Result<DragStates, Error> {
    use nfs_content::events::lifecycle::{StateKind, TransitionConfiguration, TransitionKind};
    let lifecycle = &event.game_mode.lifecycle;
    let kind = |serializer: usize| {
        lifecycle
            .states
            .iter()
            .find(|s| s.serializer == serializer)
            .map(|s| s.kind)
    };
    let from = |t: &nfs_content::events::lifecycle::Transition, source: usize| {
        t.sources
            .iter()
            .any(|e| e.port == 0 && e.serializer == source)
    };
    let target = |t: &nfs_content::events::lifecycle::Transition| {
        t.target.filter(|e| e.port == 0).map(|e| e.serializer)
    };
    fn only(
        found: Vec<&nfs_content::events::lifecycle::Transition>,
    ) -> Result<&nfs_content::events::lifecycle::Transition, Error> {
        match found.as_slice() {
            [one] => Ok(*one),
            [] => Err(Error::Unsupported),
            _ => Err(Error::DuplicateObject),
        }
    }
    let completed = |source: usize| {
        only(
            lifecycle
                .transitions
                .iter()
                .filter(|t| t.kind == TransitionKind::Completed && from(t, source))
                .collect(),
        )
        .and_then(|t| target(t).ok_or(Error::Unsupported))
    };
    let intro = event
        .sequences
        .iter()
        .find(|s| s.layout.blueprint == Family::Drag.intro_sequence())
        .and_then(|s| s.spawner)
        .ok_or(Error::Unsupported)?;
    let intro_done = completed(intro)?;
    let filter = only(
        lifecycle
            .transitions
            .iter()
            .filter(|t| t.kind == TransitionKind::AiFilter && from(t, intro_done))
            .collect(),
    )?;
    let ai_select = target(filter).ok_or(Error::Unsupported)?;
    let TransitionConfiguration::AiFilter {
        human_target: Some(human),
        ..
    } = filter.configuration
    else {
        return Err(Error::Unsupported);
    };
    if human.port != 0 {
        return Err(Error::Unsupported);
    }
    let human_pregame = human.serializer;
    let human_select = completed(human_pregame)?;
    let countdown = states[&State::Countdown];
    let start = only(
        lifecycle
            .transitions
            .iter()
            .filter(|t| t.kind == TransitionKind::Triggered && target(t) == Some(countdown))
            .collect(),
    )?;
    let [a, b] = start.sources.as_slice() else {
        return Err(Error::Unsupported);
    };
    if a.port != 0 || b.port != 0 || a.serializer == b.serializer {
        return Err(Error::Unsupported);
    }
    let start = [a.serializer, b.serializer];
    let dnf_state = *states.get(&State::DnfState).ok_or(Error::Unsupported)?;
    let failed: Vec<_> = lifecycle
        .states
        .iter()
        .filter(|s| s.kind == StateKind::Updateable)
        .map(|s| s.serializer)
        .filter(|&s| completed(s).ok() == Some(dnf_state))
        .collect();
    let [false_start] = failed.as_slice() else {
        return Err(Error::Unsupported);
    };
    let entry = only(
        lifecycle
            .transitions
            .iter()
            .filter(|t| t.kind == TransitionKind::Triggered && target(t) == Some(*false_start))
            .collect(),
    )?;
    if entry.sources.iter().any(|e| e.port != 0) || !from(entry, human_select) {
        return Err(Error::Unsupported);
    }
    let false_start_sources = entry.sources.iter().map(|e| e.serializer).collect();
    for state in [
        intro_done,
        human_pregame,
        ai_select,
        human_select,
        start[0],
        start[1],
    ] {
        if kind(state) != Some(StateKind::GameMode) {
            return Err(Error::Unsupported);
        }
    }
    let lanes = resolve_drag_lanes(event, human_select, ai_select, start)?;
    Ok(DragStates {
        intro_done,
        human_pregame,
        ai_select,
        human_select,
        start,
        false_start: *false_start,
        false_start_sources,
        lanes,
    })
}

fn resolve_drag_lanes(
    event: &Event,
    human_select: usize,
    ai_select: usize,
    start: [usize; 2],
) -> Result<DragLanes, Error> {
    use nfs_content::events::drag::{SOURCE_STATE, TARGET_STATE, ZONE_TARGETS};
    const SELECT: &str = "gameplay/selectstartvolume";
    const WAIT_AREA: &str = "levels/genesis01/waitparticipanttostartarea";
    const WAIT_BURNOUT: &str = "gameplay/waitforburnout";
    const READY: &str = "dragracehumanreadylogic";
    const CHECKS: [&str; 2] = [
        "gameplay/dragracechecklocalplayerplb",
        "gameplay/fpptoippconverterlogic",
    ];
    const AI_GOTO: &str = "gameplay/aigotozone";
    const AI_BURNOUT: &str = "gameplay/gamemodes/aidoburnoutplb";
    const RPM: &str = "levels/genesis01/inplacerpmminigame";
    let drag = event.drag.as_ref().ok_or(Error::Unsupported)?;
    let spawned =
        |blueprint: &str, state: usize| drag.spawned_in(blueprint, state).ok_or(Error::Unsupported);
    let link = |blueprint: &str, state: usize, port: u32| {
        drag.link(blueprint, state, port).ok_or(Error::Unsupported)
    };
    // Every hosted transition leaves the state that spawned its logic.
    let from = |blueprint: &str, state: usize| -> Result<(), Error> {
        if link(blueprint, state, SOURCE_STATE)? != state {
            return Err(Error::Unsupported);
        }
        Ok(())
    };
    let human_select_logic = spawned(SELECT, human_select)?.occurrence;
    from(SELECT, human_select)?;
    from(SELECT, ai_select)?;
    let mut human_goto = [0; 2];
    let mut ai_goto = [0; 2];
    let mut human_wait_logic = [0; 2];
    let mut human_burnout = [0; 2];
    let mut burnout_logic = [0; 2];
    let mut human_ready = [0; 2];
    let mut ready_logic = [0; 2];
    for zone in 0..2 {
        human_goto[zone] = link(SELECT, human_select, ZONE_TARGETS[zone])?;
        ai_goto[zone] = link(SELECT, ai_select, ZONE_TARGETS[zone])?;
        human_wait_logic[zone] = spawned(WAIT_AREA, human_goto[zone])?.occurrence;
        from(WAIT_AREA, human_goto[zone])?;
        human_burnout[zone] = link(WAIT_AREA, human_goto[zone], TARGET_STATE)?;
        let burnout = spawned(WAIT_BURNOUT, human_burnout[zone])?;
        burnout_logic[zone] = burnout.occurrence;
        // Its two targets: back to the approach (#74) and the ready state
        // (#73, the completion).
        let targets: Vec<usize> = burnout
            .links
            .iter()
            .filter(|(port, _)| *port == TARGET_STATE)
            .map(|&(_, state)| state)
            .collect();
        let ready: Vec<usize> = targets
            .iter()
            .copied()
            .filter(|&s| s != human_goto[zone])
            .collect();
        let ([ready], 2) = (ready.as_slice(), targets.len()) else {
            return Err(Error::Unsupported);
        };
        human_ready[zone] = *ready;
        ready_logic[zone] = spawned(READY, *ready)?.occurrence;
        from(AI_GOTO, ai_goto[zone])?;
    }
    // The check and view logics share one adapter: the same holding states.
    // The false-start messages logic is not spawned by a state-controlled
    // spawner; every official row creates and deletes it with these two
    // (E1285, outlaw-drag 001, outlaw-medium-long, robyn 003), so it follows
    // them.
    let mut held = CHECKS.iter().map(|name| drag.held_in(name));
    let check_states = held.next().flatten().ok_or(Error::Unsupported)?.to_vec();
    if held.any(|states| states != Some(check_states.as_slice())) {
        return Err(Error::Unsupported);
    }
    let ai_burnout = link(AI_GOTO, ai_goto[0], TARGET_STATE)?;
    if link(AI_GOTO, ai_goto[1], TARGET_STATE)? != ai_burnout {
        return Err(Error::Unsupported);
    }
    from(AI_BURNOUT, ai_burnout)?;
    let ai_arrived = link(AI_BURNOUT, ai_burnout, TARGET_STATE)?;
    // The human start-countdown state spawns the in-place RPM minigame (the
    // opponent's spawns `aiinplacerpmminigame`).
    let rpm: Vec<_> = start
        .iter()
        .filter_map(|&s| drag.spawned_in(RPM, s).map(|l| (s, l.occurrence)))
        .collect();
    let [(human_start, rpm_logic)] = rpm.as_slice() else {
        return Err(Error::Unsupported);
    };
    let (human_start, rpm_logic) = (*human_start, *rpm_logic);
    let ai_start = if start[0] == human_start {
        start[1]
    } else {
        start[0]
    };
    Ok(DragLanes {
        points: [drag.zones[0].point, drag.zones[1].point],
        filters: [drag.zones[0].filter, drag.zones[1].filter],
        human_select_logic,
        human_goto,
        human_wait_logic,
        human_burnout,
        burnout_logic,
        human_ready,
        ready_logic,
        check_states,
        ai_goto,
        ai_burnout,
        ai_arrived,
        human_start,
        ai_start,
        rpm_logic,
    })
}

/// The race family's former fixed table, kept as the installed regression
/// oracle for the structural resolution above.
#[cfg(test)]
pub(crate) const RACE_STATES: [(State, &str, &str); 12] = [
    (
        State::Main,
        "gameplay/gamemodes/racegamemode",
        "GameModeStateEntityData",
    ),
    (
        State::Final,
        "gameplay/gamemodes/gamemodefinalstateprefab",
        "SimpleGameModeStateEntityData",
    ),
    (
        State::Countdown,
        "gameplay/gamemodes/countdowngamemodestateprefab",
        "CountdownGameModeStateEntityData",
    ),
    (
        State::Waypoints,
        "gameplay/gamemodes/waypointgamemodestateprefab",
        "WaypointsGameModeStateEntityData",
    ),
    (
        State::Dnf,
        "gameplay/gamemodes/waypointgamemodestateprefab",
        "DNFGameModeStateTransitionEntityData",
    ),
    (
        State::DnfTriggered,
        "gameplay/gamemodes/controlgamemodeleavingallowedstates",
        "DNFTriggeredGameModeStateTransitionEntityData",
    ),
    (
        State::ResultReporting,
        "gameplay/gamemodes/states/resultreportingstate",
        "GameModeStateEntityData",
    ),
    (
        State::Finish,
        "gameplay/gamemodes/raceeventfinishstateprefab",
        "GameModeStateEntityData",
    ),
    (
        State::Positions,
        "gameplay/gamemodes/ongoingscoringprefab",
        "EventInfoPresentationDataCollectorEntityData",
    ),
    (
        State::LocalPosition,
        "gameplay/gamemodes/ongoingscoringprefab",
        "IntParticipantPropertyClientNotificationEntityData",
    ),
    (
        State::DnfState,
        "gameplay/gamemodes/states/dnfstateprefab",
        "GameModeStateEntityData",
    ),
    (
        State::AiSpawned,
        "gameplay/gamemodes/states/spawnaistate",
        "GameModeStateEntityData",
    ),
];

/// What the results logic's synchronized values present (E996: each source traced
/// in the installed result and reward prefabs; the E994 win's values in brackets).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Presented {
    /// A driving-style category's event REP [1284, 3749, 1200, 0, 4557]: the
    /// participant property the field mirrors, as the event's driving-style
    /// session wrote it (#138, E1000).
    Category,
    /// Event REP plus category REP plus awards [20,790].
    TotalRep,
    /// The event REP for the position [9,000].
    EventRep,
    /// The event cash for the position [2,000].
    Cash,
    /// The race time in milliseconds [148,129].
    RaceTimeMs,
    /// The finishing position, one-based [1].
    Position,
    /// The group-play participant count [1].
    GroupSize,
    /// A drift family's banked drift score (official contest 027: 79769,
    /// trial 023_nar: 32670).
    Score,
    /// Whether a drift trial's score reached its target (trial 023_nar: 1).
    Passed,
    /// A drift trial's target score (trial 023_nar: 15000).
    TargetScore,
    /// A bonus or multiplier this host does not offer [0].
    Zero,
    /// A time attack's best completed lap in milliseconds: the participant
    /// property the field mirrors, written at the timer (official flow 9 row
    /// 85283: result analysis 7484 field 24 = 24934, the human's last
    /// first-slot sorter value on tracking 6478).
    Lap,
}
const RESULTS: [(&str, usize, Presented); 43] = [
    // The time attack's own result analysis fields (OBSERVED official Amy
    // Medium flow 9, `timeattack_014_nar` human win, analysis 7484 at row
    // 85283: field 3 (object 1) = 1, field 4 (object 8) = 7000, the first
    // tier's cash, field 24 (object 4) = 24934 the best lap, fields 25
    // (object 6) and 32 (object 3) = 0). Its score, REP and group-play
    // fields come from the shared prefabs below.
    (TIME_ATTACK_ANALYSIS, 1, Presented::Position),
    (TIME_ATTACK_ANALYSIS, 8, Presented::Cash),
    (TIME_ATTACK_ANALYSIS, 4, Presented::Lap),
    (TIME_ATTACK_ANALYSIS, 6, Presented::Zero),
    (TIME_ATTACK_ANALYSIS, 3, Presented::Zero),
    // Drift result analyses, from full decodes of the official creations
    // (contest 027 E1026 manu and 029_nar lost/won, trial 023_nar mro).
    (
        "gameplay/scoring/driftcontesteventresultanalysislogic",
        1,
        Presented::Position,
    ),
    (
        "gameplay/scoring/driftcontesteventresultanalysislogic",
        5,
        Presented::Score,
    ),
    (
        "gameplay/scoring/driftcontesteventresultanalysislogic",
        3,
        Presented::Cash,
    ),
    (
        "gameplay/scoring/driftcontesteventresultanalysislogic",
        8,
        Presented::Zero,
    ),
    (
        "gameplay/scoring/driftcontesteventresultanalysislogic",
        6,
        Presented::Zero,
    ),
    (
        "gameplay/scoring/drifttrialeventresultanalysislogic",
        4,
        Presented::Passed,
    ),
    (
        "gameplay/scoring/drifttrialeventresultanalysislogic",
        5,
        Presented::Score,
    ),
    (
        "gameplay/scoring/drifttrialeventresultanalysislogic",
        9,
        Presented::Cash,
    ),
    (
        "gameplay/scoring/drifttrialeventresultanalysislogic",
        8,
        Presented::TargetScore,
    ),
    (
        "gameplay/scoring/drifttrialeventresultanalysislogic",
        6,
        Presented::Zero,
    ),
    (
        "gameplay/scoring/drifttrialeventresultanalysislogic",
        1,
        Presented::Zero,
    ),
    (
        "gameplay/scoring/eventresultscorelogic",
        7,
        Presented::Category,
    ),
    (
        "gameplay/scoring/eventresultscorelogic",
        5,
        Presented::Category,
    ),
    (
        "gameplay/scoring/eventresultscorelogic",
        11,
        Presented::Category,
    ),
    (
        "gameplay/scoring/eventresultscorelogic",
        1,
        Presented::Category,
    ),
    (
        "gameplay/scoring/eventresultscorelogic",
        10,
        Presented::Category,
    ),
    (
        "gameplay/scoring/eventresultscorelogic",
        4,
        Presented::TotalRep,
    ),
    (
        "gameplay/scoring/eventresultscorelogic",
        13,
        Presented::EventRep,
    ),
    ("gameplay/scoring/eventresultscorelogic", 2, Presented::Zero),
    ("gameplay/scoring/eventresultscorelogic", 9, Presented::Zero),
    (
        "gameplay/scoring/eventresultscorelogic",
        12,
        Presented::Zero,
    ),
    ("gameplay/scoring/eventresultscorelogic", 8, Presented::Zero),
    (
        "gameplay/scoring/eventresultscorelogic",
        3,
        Presented::EventRep,
    ),
    (
        "gameplay/scoring/eventresultscorelogic",
        6,
        Presented::EventRep,
    ),
    (
        "gameplay/scoring/raceeventoutrologic",
        6,
        Presented::Position,
    ),
    ("gameplay/scoring/raceeventoutrologic", 2, Presented::Cash),
    (
        "gameplay/scoring/raceeventoutrologic",
        9,
        Presented::RaceTimeMs,
    ),
    ("gameplay/scoring/raceeventoutrologic", 3, Presented::Zero),
    ("gameplay/scoring/raceeventoutrologic", 4, Presented::Zero),
    (
        "gameplay/progression/groupplaybonuslogic",
        2,
        Presented::Cash,
    ),
    (
        "gameplay/progression/groupplaybonuslogic",
        1,
        Presented::Zero,
    ),
    (
        "gameplay/progression/groupplaybonuslogic",
        3,
        Presented::GroupSize,
    ),
    (
        "gameplay/scoring/speedlistcashrewardsprefab",
        1,
        Presented::Zero,
    ),
    (
        "gameplay/scoring/speedlistcashrewardsprefab",
        2,
        Presented::Cash,
    ),
    (
        "gameplay/scoring/speedlistcashrewardsprefab",
        3,
        Presented::Zero,
    ),
    (
        "gameplay/scoring/speedlistcashrewardsprefab",
        4,
        Presented::Cash,
    ),
    (
        "gameplay/scoring/speedlistcashrewardsprefab",
        5,
        Presented::Zero,
    ),
    (
        "gameplay/scoring/speedlistcashrewardsprefab",
        6,
        Presented::Zero,
    ),
];

/// One participant's finished race, the results logic's inputs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Finish {
    pub race_ms: i32,
    /// One-based finishing position.
    pub position: i32,
    /// Largest membership reached during this race, retained after departures.
    pub participants: usize,
    /// A drift family's banked drift score; None for other families.
    pub score: Option<i32>,
}

/// The results logic's inputs: the finish and the participant properties the
/// race wrote (absent ones present zero).
#[derive(Clone, Copy, Debug)]
pub struct Results<'a> {
    pub finish: Finish,
    pub properties: &'a BTreeMap<Property, i32>,
    pub awards: Option<&'a nfs_content::events::awards::ResultValues>,
}

fn presented(field: &Field) -> Option<Presented> {
    RESULTS
        .iter()
        .find(|(asset, object, _)| field.asset == *asset && field.object == *object)
        .map(|(_, _, role)| *role)
}

/// Typed synchronized value of a creation field.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Bool(bool),
    Int(i32),
    Float(f32),
}

/// Where a logic is spawned: the event scene's start area, the game mode, or another
/// startup scene.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Owner {
    Scene,
    GameMode,
    Linked,
}

#[derive(Clone, Debug)]
pub struct Content {
    event: Event,
    family: Family,
    category: String,
    /// The row layout of the event's speed wall, decided at preparation by
    /// the category's authored stat set.
    wall_layout: nfs_services::speedwall::Layout,
    record_id: u32,
    speedwall_event: u32,
    creation: CreationContent,
    states: BTreeMap<State, usize>,
    /// The finish's REP and award call order, resolved at preparation.
    score_order: ScoreOrder,
    /// The drag mode's pre-race anchors; None for the other families.
    drag: Option<DragStates>,
    ai: Option<std::sync::Arc<crate::event_ai::Content>>,
    navigation: Option<std::sync::Arc<crate::event_ai::navigation::Navigation>>,
    awards: Option<std::sync::Arc<nfs_content::events::awards::Content>>,
    discovery: BTreeSet<nfs_content::events::discovery::Endpoint>,
}

fn bad<T>(_: T) -> Error {
    Error::Shape
}
fn rpc(selector: u16) -> Result<Rpc, Error> {
    Ok(Rpc {
        selector,
        serial: Serial::new(0).ok_or(Error::Shape)?.next_initialization(),
    })
}

fn rpc_bearing(kind: Kind) -> bool {
    !matches!(
        kind,
        Kind::BoolProperty | Kind::FloatProperty | Kind::I32Property | Kind::StringProperty
    )
}
/// The RPC selector of `layout`'s serializer: its ordinal among RPC-bearing
/// serializers, as the client numbers them.
pub fn selector(layout: &Layout, field: usize) -> Result<u16, Error> {
    let kind = layout.fields.get(field).ok_or(Error::Bound)?.kind;
    if !rpc_bearing(kind) {
        return Err(Error::TypeMismatch);
    }
    let n = layout.fields[..field]
        .iter()
        .filter(|f| rpc_bearing(f.kind))
        .count();
    u16::try_from(n)
        .ok()
        .filter(|n| *n <= 511)
        .ok_or(Error::Bound)
}

impl Content {
    /// `wall_layout` is the row layout of the `category`'s authored stat set
    /// (`nfs_services::speedwall::Layout::from_stats`); a category without
    /// one cannot be prepared.
    pub fn new(
        event: Event,
        category: String,
        wall_layout: nfs_services::speedwall::Layout,
    ) -> Result<Self, Error> {
        if category.is_empty() || category.len() > 128 || event.categories.len() > 128 {
            return Err(Error::Shape);
        }
        if event
            .game_mode
            .standings_interval
            .is_some_and(|interval| !interval.is_finite() || !(0.01..=60.).contains(&interval))
        {
            return Err(Error::Bound);
        }
        if event.rewards.cash < 0
            || event.rewards.rep < 0
            || event.placement_rewards.is_some_and(|tiers| {
                // The start area's map-POI pair may show the first tier's
                // cash and REP swapped (driftcontest_028_pres); the payout is
                // the tiers'.
                let swapped = Rewards {
                    cash: event.rewards.rep,
                    rep: event.rewards.cash,
                };
                (tiers[0] != event.rewards && tiers[0] != swapped)
                    || tiers.iter().any(|r| r.cash < 0 || r.rep < 0)
            })
        {
            return Err(Error::Shape);
        }
        let record_id = nfs_content::events::record_id(&event.game_mode_id);
        if let Some(destinations) = &event.restart {
            if destinations.is_empty()
                || destinations.len() > nfs_content::events::restart::MAX_LOCATIONS
            {
                return Err(Error::Shape);
            }
            for destination in destinations {
                if destination
                    .position
                    .iter()
                    .any(|v| !v.is_finite() || v.abs() > 1_000_000.)
                {
                    return Err(Error::Shape);
                }
                nfs_world::replication::vehicle::orientation::quaternion_from_basis(
                    destination.basis,
                )?;
            }
            let arrivals: Vec<_> = event
                .sequences
                .iter()
                .filter(|s| s.layout.blueprint == request::RESTART_ARRIVAL)
                .collect();
            if arrivals.len() != 1
                || arrivals[0].layout.fields.len() != 1
                || arrivals[0].layout.fields[0].kind != Kind::SequenceRoot
            {
                return Err(Error::Unsupported);
            }
        }
        let mut layouts: Vec<&Layout> = vec![&event.game_mode.layout];
        layouts.extend(&event.start_logics);
        layouts.extend(&event.game_mode_logics);
        layouts.extend(event.sequences.iter().map(|s| &s.layout));
        layouts.extend(event.scene_logics.iter().map(|s| &s.layout));
        layouts.extend(&event.linked_logics);
        layouts.extend(event.instance_mode.as_ref().map(|m| &m.layout));
        let mut catalogs: BTreeMap<u16, &Vec<(u32, u32)>> = BTreeMap::new();
        let mut profiles = BTreeMap::new();
        for layout in &layouts {
            if let Some(old) = catalogs.insert(layout.asset.bundle, &layout.catalog)
                && old != &layout.catalog
            {
                return Err(Error::Shape);
            }
            let profile = layout.profile().map_err(bad)?;
            if let Some(old) = profiles.insert(layout.asset, profile.clone())
                && old != profile
            {
                return Err(Error::Shape);
            }
        }
        let catalogs = catalogs
            .into_iter()
            .map(|(bundle, entries)| {
                let entries = entries
                    .iter()
                    .map(|&(kind, count)| Ok((u16::try_from(kind)?, u16::try_from(count)?)))
                    .collect::<std::result::Result<Vec<_>, std::num::TryFromIntError>>()
                    .map_err(|_| Error::Bound)?;
                Catalog::new(bundle, &entries)
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let creation = CreationContent::new(catalogs, profiles.into_iter().collect())?;
        let fields = &event.game_mode.layout.fields;
        let family = Family::of(&event.game_mode.layout.blueprint).ok_or(Error::Unsupported)?;
        let score_order = ScoreOrder::resolve(family.results_logic(), &category)?;
        if category == DRAG_WALL {
            tracing::info!(
                event = event.game_mode_id.as_str(),
                ?family,
                ?score_order,
                "score_order=drag-sample-1/1 (hypothesis): drag event sends REP before the award"
            );
        }
        let states = resolve_states(&event)?;
        for &index in states.values() {
            selector(&event.game_mode.layout, index)?;
        }
        let drag = match family {
            Family::Drag => {
                let drag = resolve_drag_states(&event, &states)?;
                for &index in [
                    drag.intro_done,
                    drag.human_pregame,
                    drag.ai_select,
                    drag.human_select,
                    drag.start[0],
                    drag.start[1],
                ]
                .iter()
                .chain(&drag.false_start_sources)
                {
                    selector(&event.game_mode.layout, index)?;
                }
                Some(drag)
            }
            _ => None,
        };
        // The ongoing race-position collector and its repeating timer exist
        // together: race families have both, score/time families neither.
        if states.contains_key(&State::Positions) != event.game_mode.standings_interval.is_some() {
            return Err(Error::Bound);
        }
        if fields.first().map(|f| f.kind) != Some(Kind::GameModeRoot)
            || event.game_mode.checkpoints.is_empty()
            || event.start_logics.is_empty()
            || !(1..=15).contains(&event.game_mode.laps)
            || !event.dnf_timeout.is_finite()
            || event.dnf_timeout <= 0.
        {
            return Err(Error::Shape);
        }
        // Every category the results present mirrors a participant property.
        if event
            .game_mode_logics
            .iter()
            .flat_map(|l| &l.fields)
            .any(|f| {
                matches!(presented(f), Some(Presented::Category | Presented::Lap))
                    && f.mirrors.is_none()
            })
        {
            return Err(Error::Shape);
        }
        let content = Self {
            event,
            family,
            category,
            wall_layout,
            record_id,
            speedwall_event: record_id,
            creation,
            states,
            score_order,
            drag,
            ai: None,
            navigation: None,
            awards: None,
            discovery: BTreeSet::new(),
        };
        content.sequence(family.intro_sequence())?;
        // Every family plays the countdown sequence, the time trial too
        // (E1288: 20 of 20 official starts, four time trials among them).
        content.sequence(request::COUNTDOWN_SEQUENCE)?;
        content.countdown_seconds()?;
        content.sequence(request::OUTRO_SEQUENCE)?;
        // A time trial is judged against its authored target.
        if family == Family::TimeTrial && content.event.game_mode.target_time.is_none() {
            return Err(Error::Unsupported);
        }
        content.spawner(family.intro_sequence())?;
        content.spawner(request::OUTRO_SEQUENCE)?;
        for name in [request::IN_GAME_MODE, request::COOLDOWN] {
            content.scene_logic(name)?;
        }
        Ok(content)
    }
    pub fn event(&self) -> &Event {
        &self.event
    }
    /// Enable the normal installed roster on the map independently of playable
    /// mode support. Keep the active event's notifications under its lifecycle.
    pub fn with_roster(
        mut self,
        roster: &[nfs_content::events::discovery::Entry],
    ) -> Result<Self, Error> {
        use nfs_content::events::discovery::{Endpoint, MAX_EVENTS};
        if roster.len() > MAX_EVENTS {
            return Err(Error::Bound);
        }
        let mut identities = BTreeSet::new();
        let mut notifications = BTreeSet::new();
        for entry in roster {
            if entry.id.is_empty()
                || entry.id.len() > 512
                || !identities.insert(&entry.id)
                || entry.notifications.len() > 16
            {
                return Err(Error::Shape);
            }
            for endpoint in &entry.notifications {
                if endpoint.scene_key == 0 {
                    return Err(Error::Shape);
                }
                notifications.insert(*endpoint);
            }
        }
        for serializer in self
            .event
            .area_notifications
            .iter()
            .chain(&self.event.scene_notifications)
        {
            notifications.remove(&Endpoint {
                scene_key: self.event.scene_content_key,
                serializer: *serializer,
            });
        }
        self.discovery = notifications;
        Ok(self)
    }
    pub(crate) fn discovery_notifications(
        &self,
    ) -> &BTreeSet<nfs_content::events::discovery::Endpoint> {
        &self.discovery
    }
    pub fn with_awards(
        mut self,
        awards: nfs_content::events::awards::Content,
    ) -> Result<Self, Error> {
        let layout = self.logic(Owner::GameMode, request::AWARDS, 0)?;
        if awards.fields.len() != layout.fields.len()
            || awards
                .fields
                .iter()
                .zip(&layout.fields)
                .enumerate()
                .any(|(i, (a, b))| a.serializer != i || a.kind != b.kind)
        {
            return Err(Error::Shape);
        }
        awards.program.validate().map_err(bad)?;
        self.awards = Some(std::sync::Arc::new(awards));
        Ok(self)
    }
    pub fn evaluate_awards(
        &self,
        participant: u16,
        properties: &[(u64, BTreeMap<Property, i32>)],
    ) -> Result<Option<nfs_content::events::awards::ResultValues>, Error> {
        self.awards
            .as_ref()
            .map(|a| a.evaluate(u64::from(participant), properties).map_err(bad))
            .transpose()
    }
    /// Race-outro compares the one-based position against the running maximum
    /// participant count. Last place selects "other"; remaining positions clamp
    /// to the fourth tier. Departures must not reduce `participants`.
    pub fn rewards_for_finish(&self, finish: Finish) -> Result<Rewards, Error> {
        // A missed trial target pays the cash channel's failed amount: both
        // trial result analyses pick the passed or failed cash with the pass
        // Bool (content). Its event REP is the REP reward prefab's "other"
        // output: both analyses set the EventResultScoreLogic prefab's
        // `Position` to 0 on a miss, which selects `eventreprewards`
        // property 261720921 on hub #28 input 0, and the event's
        // `reprewardtimetrial` / `reprewarddrifttrial` placement writes it
        // from its RepLevel tier (1,500 / 2,500 / 3,500), never scaled by
        // `IsNarrative` (content, E1288 O5 answered). The one official
        // failed time trial (time_trial_032, RepLevel 9) sent REP 1,500. A
        // trial prepared without that amount is refused, never paid 0.
        if self.target_beaten(finish) == Some(false) {
            let Some(rep) = self.event.failed_rep else {
                tracing::warn!(
                    event = %self.event.game_mode_id,
                    producer = "event rewards",
                    reason = "the trial has no failed REP from its eventreprewards channel",
                    "failed trial finish refused"
                );
                return Err(Error::Unsupported);
            };
            return Ok(Rewards {
                cash: self.event.failed_cash.unwrap_or(0),
                rep,
            });
        }
        let position = usize::try_from(finish.position).map_err(|_| Error::Bound)?;
        if !(1..=nfs_world::race_progress::MAX_PARTICIPANTS).contains(&finish.participants)
            || position == 0
            || position > finish.participants
        {
            return Err(Error::Bound);
        }
        match self.event.placement_rewards {
            Some(tiers) => Ok(tiers[if position == finish.participants {
                3
            } else {
                position.min(4) - 1
            }]),
            None if position == 1 => Ok(self.event.rewards),
            None => Err(Error::Unsupported),
        }
    }
    /// Whether a trial's finish beat its authored target; None for the other
    /// families. A time equal to the target beats it: the time-trial result
    /// analysis compares the race time LessOrEqual the target x 1000
    /// (content).
    pub fn target_beaten(&self, finish: Finish) -> Option<bool> {
        match self.family {
            Family::TimeTrial => {
                let target = self.event.game_mode.target_time?;
                Some(f64::from(finish.race_ms) <= f64::from(target) * 1000.)
            }
            // A drift trial passes when its score reaches the target: the
            // result analysis compares the score GreaterOrEqual the target
            // (content; official 023_nar: 32670 against 15000, field 4 = 1).
            Family::DriftTrial => {
                let target = self.event.game_mode.target_score?;
                Some(finish.score.unwrap_or(0) as f32 >= target)
            }
            _ => None,
        }
    }
    /// The Speedwall progress position (E1284 target 93): races send the
    /// one-based placing, a time trial 1 when its target was beaten and 0
    /// when not.
    pub fn speedwall_position(&self, finish: Finish) -> Result<u32, Error> {
        match self.target_beaten(finish) {
            Some(beaten) => Ok(u32::from(beaten)),
            None => u32::try_from(finish.position).map_err(|_| Error::Bound),
        }
    }
    /// The position a finished event reports to the story's result filters:
    /// the Speedwall progress position. A race reports its one-based placing;
    /// a drift trial or a time trial 1 when its target is met and 0 when it
    /// is missed (#409).
    ///
    /// Both citations come from the round 21 results-and-levels trace; they
    /// were opened and verified by the second review of lane `ground`
    /// (9 December 2026, server 065c0aab), whose receipts are the entries
    /// "READ, installed grounding" and "OBSERVED, official grounding" of the
    /// groundwork-addendum review in `r21/results-b.txt` and its evidence
    /// folder `r21/review2-ground/` (project scratch, not in this
    /// repository).
    ///
    /// READ (verified by that review), installed: the trial's result
    /// analysis writes 1 or 0 to the participant property its game mode's
    /// Result links as the position score (drift trial ConditionalInt #15,
    /// time trial switch #46 Gold 1 / Failed 0), and `messagefork_wonornot`
    /// reads that score with `== 1` (#4) and `!= 1` (#5).
    ///
    /// OBSERVED (verified by that review), official: the spike-easy
    /// Speedwall row at 2059.946 s holds position 0 for a missed time trial,
    /// with Speed 01's retry invitation at that time; manu-medium
    /// DriftTrial_026_NAR and spike-medium Time_Trial_033_NAR leave their
    /// objectives open on a miss.
    pub fn result_position(&self, finish: Finish) -> Result<i32, Error> {
        i32::try_from(self.speedwall_position(finish)?).map_err(|_| Error::Bound)
    }
    /// Prepare every authored opponent preset off the socket worker. The same
    /// immutable vehicle definitions serve garages, roaming rivals and events.
    pub fn with_ai(
        mut self,
        vehicles: crate::vehicle_content::Content,
        items: &nfs_services::item_content::ItemContent,
    ) -> Result<Self, Error> {
        if !self.event.ai.spawns.is_empty() {
            self.race_goal()?;
            self.outro_goals()?;
            // Ranked families pay opponents' placings; a time trial does not.
            // A drag's tiers come from the `cashrewarddragrace` and
            // `reprewarddragrace` prefabs beside its start area (content
            // `rewards::drag_extract`), so a lost drag pays the "other" tier
            // like a lost sprint (no official drag loss was captured).
            if self.event.game_mode.pacing.is_none()
                || (self.family.ranked() && self.event.placement_rewards.is_none())
            {
                return Err(Error::Unsupported);
            }
            self.ai = Some(std::sync::Arc::new(crate::event_ai::Content::new(
                self.event.ai.clone(),
                vehicles,
                items,
            )?));
        }
        Ok(self)
    }

    pub fn ai(&self) -> Option<&crate::event_ai::Content> {
        self.ai.as_deref()
    }

    pub fn with_navigation(
        mut self,
        network: std::sync::Arc<nfs_world::road_distance::Network>,
    ) -> Result<Self, Error> {
        self.navigation = Some(std::sync::Arc::new(
            crate::event_ai::navigation::Navigation::new(
                network,
                &self.event.game_mode.checkpoint_points,
                self.event.game_mode.laps,
                self.event.game_mode.pacing.clone(),
            )?,
        ));
        Ok(self)
    }

    pub fn navigation(&self) -> Option<&crate::event_ai::navigation::Navigation> {
        self.navigation.as_deref()
    }

    /// The authored simultaneous wander/speed commands during the results
    /// sequence. These differ from the director's subsequent free-roam wander.
    pub fn outro_goals(&self) -> Result<Vec<RecordInitial>, Error> {
        let data = self
            .sequence(request::OUTRO_SEQUENCE)?
            .wander
            .ok_or(Error::Unsupported)?;
        if !data.speed_limit.is_finite()
            || data.speed_limit <= 0.
            || !data.timeout.is_finite()
            || data.timeout <= 0.
        {
            return Err(Error::Shape);
        }
        // The observed normal-event interpreter enables the random-offset flag.
        // Other authored flag combinations require their own native comparison.
        if data.urgent || !data.prefer_straight {
            return Err(Error::Unsupported);
        }
        Ok(vec![
            RecordInitial::WanderGoal(wander::Initial {
                allocation_serial: 0,
                flags: [data.urgent, data.prefer_straight, true],
            }),
            RecordInitial::SpeedLimitGoal(speed_limit::Initial {
                selector: 0,
                serial: 1,
                allocation_serial: 0,
                limit: data.speed_limit.to_bits(),
            }),
        ])
    }

    /// Native waypoint-channel command: all authored destinations, lap count,
    /// DoDrift, 150 m reach radius (0x463dae3), and replicated [index, counter].
    /// Goal allocation serial is assigned by the world's shared allocator.
    pub fn race_goal(&self) -> Result<(RecordInitial, nfs_world::replication::Update), Error> {
        let mode = &self.event.game_mode;
        let route = route_goal(mode)?;
        Ok((
            RecordInitial::GotoWaypointGoal(route),
            nfs_world::replication::Update::GotoWaypointGoal(goto_waypoint::Update::Progress(
                Some([0, 0]),
            )),
        ))
    }
    /// The participant properties the results present as category REP.
    pub fn presented_properties(&self) -> Vec<&Property> {
        self.event
            .game_mode_logics
            .iter()
            .flat_map(|l| &l.fields)
            .filter(|f| presented(f) == Some(Presented::Category))
            .filter_map(|f| f.mirrors.as_ref())
            .collect()
    }
    /// The participant property a time attack's results present as the best
    /// lap (`Presented::Lap`); None for other families.
    pub fn presented_lap(&self) -> Option<&Property> {
        self.logic(Owner::GameMode, self.family.results_logic(), 0)
            .ok()?
            .fields
            .iter()
            .find(|f| presented(f) == Some(Presented::Lap))
            .and_then(|f| f.mirrors.as_ref())
    }
    /// The time a finish's speed wall records, in ms: the best lap the
    /// results present ([`Self::presented_lap`]) where the event presents
    /// one and the driver completed a lap, else the race time. OBSERVED
    /// (official Amy Medium after the narrative `timeattack_014`): registry
    /// 93 at row 85850 names the standard event 3837778086 with time 24934
    /// ms and position 1, the winner's own best lap, which the result
    /// analysis presents as field 24 at row 85283; the 180 s EventTime is
    /// never a wall time. A time attack without a completed lap keeps the
    /// race time (no official lapless sample; open).
    pub fn wall_time_ms(&self, results: Results<'_>) -> i32 {
        self.presented_lap()
            .and_then(|lap| results.properties.get(lap))
            .copied()
            .unwrap_or(results.finish.race_ms)
    }
    pub fn category(&self) -> &str {
        &self.category
    }
    /// The row layout of the event's speed wall (E1288: one of the four
    /// authored stat sets; the durable row and the Speedwall progress follow
    /// it).
    pub fn wall_layout(&self) -> nfs_services::speedwall::Layout {
        self.wall_layout
    }
    pub fn record_id(&self) -> u32 {
        self.record_id
    }
    /// Which version of the event this is for its story rules: a prepared
    /// story variant (`request::story_variant`) or an ordinary event.
    pub fn played(&self) -> crate::progression::results::Played {
        if request::story_variant(&self.event.game_mode_id) {
            crate::progression::results::Played::Story
        } else {
            crate::progression::results::Played::Ordinary
        }
    }
    /// The event ID the client applies this event's Speedwall progress to: the
    /// standard event of the installed NarrativeToStandardEventMap, which the
    /// client also uses to request and cache its speed walls. E1280: after the
    /// narrative `sprint_race_007_nar` (record 3196290035) the official host
    /// sends 1761118161; the client holds no wall under the narrative ID and
    /// dereferences a null entry.
    pub fn speedwall_event(&self) -> u32 {
        self.speedwall_event
    }
    /// The event ID the account records this event's completion under: the
    /// same standard event as [`Self::speedwall_event`]. The official server
    /// keeps the story and normal variants in one race-event row under it and
    /// never lists a narrative ID (E1283: E1026 and two later recordings); the
    /// client names it in its own `2053/8` after a narrative finish (E1282).
    pub fn standard_event(&self) -> u32 {
        self.speedwall_event
    }
    /// Resolve the Speedwall key through the installed map at preparation time.
    /// Unmapped events keep their record ID, as the native lookup does.
    pub fn with_speedwall_event(
        mut self,
        map: &nfs_content::events::recommendations::NarrativeEventMap,
    ) -> Self {
        self.speedwall_event = map.standard_event(self.record_id);
        self
    }
    pub fn creation_content(&self) -> &CreationContent {
        &self.creation
    }
    pub fn game_mode_layout(&self) -> &Layout {
        &self.event.game_mode.layout
    }
    /// The game-mode serializer index of a lifecycle state. Panics for a state
    /// this family does not author; use [`Self::has_state`] for optional ones.
    pub fn state(&self, state: State) -> usize {
        self.states[&state]
    }
    /// Whether this event's mode authors `state` (finish, result reporting,
    /// the root's secondary state, the DNF state and the standings are
    /// family-specific).
    pub fn has_state(&self, state: State) -> bool {
        self.states.contains_key(&state)
    }
    pub fn family(&self) -> Family {
        self.family
    }
    /// The drag mode's pre-race anchors ([`DragStates`]); None for the other
    /// families.
    pub fn drag_states(&self) -> Option<&DragStates> {
        self.drag.as_ref()
    }
    /// The order of the finish's REP and award calls ([`ScoreOrder`]).
    pub fn score_order(&self) -> ScoreOrder {
        self.score_order
    }
    /// The authored configuration of the mode's unique countdown state; any
    /// other configuration, or a non-finite `CountdownTime`, is unsupported.
    fn countdown_configuration(
        &self,
    ) -> Result<&nfs_content::events::lifecycle::StateConfiguration, Error> {
        let serializer = self.state(State::Countdown);
        let configuration = &self
            .event
            .game_mode
            .lifecycle
            .states
            .iter()
            .find(|s| s.serializer == serializer)
            .ok_or(Error::Unsupported)?
            .configuration;
        match configuration {
            nfs_content::events::lifecycle::StateConfiguration::Countdown { seconds, .. }
                if seconds.is_finite() =>
            {
                Ok(configuration)
            }
            _ => Err(Error::Unsupported),
        }
    }
    /// The authored `CountdownTime` of the mode's countdown state (seconds).
    pub fn countdown_seconds(&self) -> Result<f32, Error> {
        match self.countdown_configuration()? {
            nfs_content::events::lifecycle::StateConfiguration::Countdown { seconds, .. } => {
                Ok(*seconds)
            }
            _ => Err(Error::Unsupported),
        }
    }
    /// Whether the countdown is over as it starts, so the host creates its
    /// sequence already stopping (E1288; the prologue's rule, shared through
    /// [`lifecycle::countdown_over_at_start`]). True for every installed event.
    pub fn countdown_over_at_start(&self) -> Result<bool, Error> {
        Ok(lifecycle::countdown_over_at_start(
            self.countdown_configuration()?,
        ))
    }
    /// The host's event-start fire on the telemetry logic: logic event
    /// [`TELEMETRY_START_EVENT`] on entity [`TELEMETRY_START_ENTITY`] of the
    /// game mode's `gameplay/eventtelemetrylogic` (E1288). The prepared
    /// game-mode logic layouts carry no event connections, so the authored row
    /// and bus are constants; this checks only that the logic is authored.
    pub fn telemetry_start_fire(&self) -> Result<(u32, u32), Error> {
        self.logic(Owner::GameMode, request::TELEMETRY, 0)?;
        Ok((TELEMETRY_START_EVENT, TELEMETRY_START_ENTITY))
    }
    /// This family's intro sequence blueprint.
    pub fn intro_sequence(&self) -> &'static str {
        self.family.intro_sequence()
    }
    /// The client event that reports this event's intro played.
    pub fn intro_ready(&self) -> u32 {
        self.family.intro_ready()
    }
    /// The account record's `COMP` rule for this event's family (E1284).
    pub fn record_completion(&self) -> RecordCompletion {
        self.family.record_completion()
    }
    pub fn logic(&self, owner: Owner, name: &str, occurrence: usize) -> Result<&Layout, Error> {
        let list = match owner {
            Owner::Scene => &self.event.start_logics,
            Owner::GameMode => &self.event.game_mode_logics,
            Owner::Linked => &self.event.linked_logics,
        };
        list.iter()
            .filter(|l| l.blueprint == name)
            .nth(occurrence)
            .ok_or(Error::Unsupported)
    }
    pub fn linked(&self) -> &[Layout] {
        &self.event.linked_logics
    }
    pub fn scene_logic(&self, name: &str) -> Result<&SceneLogic, Error> {
        self.event
            .scene_logics
            .iter()
            .find(|s| s.layout.blueprint == name)
            .ok_or(Error::Unsupported)
    }
    pub fn sequence(&self, name: &str) -> Result<&Sequence, Error> {
        self.event
            .sequences
            .iter()
            .find(|s| s.layout.blueprint == name)
            .ok_or(Error::Unsupported)
    }
    /// The game-mode state that spawns a sequence.
    pub fn spawner(&self, name: &str) -> Result<usize, Error> {
        let index = self.sequence(name)?.spawner.ok_or(Error::Unsupported)?;
        let field = self
            .event
            .game_mode
            .layout
            .fields
            .get(index)
            .ok_or(Error::Bound)?;
        if field.class != "ParticipantSequenceSpawnerGameModeStateEntityData"
            || field.kind != Kind::RpcReferences
        {
            return Err(Error::TypeMismatch);
        }
        selector(&self.event.game_mode.layout, index)?;
        Ok(index)
    }

    fn bound(
        &self,
        world: &World,
        binding: Binding,
        game_mode: Option<u16>,
    ) -> Result<(u16, u16), Error> {
        match binding {
            Binding::Scene {
                content_key,
                serializer,
            } => world
                .scene_endpoint(content_key, serializer)
                .ok_or(Error::UnknownObject),
            Binding::GameMode { serializer } => Ok((
                game_mode.ok_or(Error::Shape)?,
                selector(&self.event.game_mode.layout, serializer)?,
            )),
            Binding::Participant { .. } => Err(Error::Unsupported),
        }
    }

    /// A participant logic's creation. RPC references follow the layout's bindings,
    /// a reference list starts empty and a synchronized value comes from `value`.
    fn logic_creation(
        &self,
        layout: &Layout,
        blueprint: u16,
        world: &World,
        participant: u16,
        game_mode: Option<u16>,
        value: &dyn Fn(usize, &Field) -> Option<Value>,
    ) -> Result<Creation, Error> {
        let creation = logic_creation(
            layout,
            blueprint,
            participant,
            |binding| self.bound(world, binding, game_mode),
            value,
        )?;
        creation.encode(&self.creation)?;
        Ok(creation)
    }

    /// A start-area or linked-area logic, owned by the event scene.
    pub fn area_logic(
        &self,
        layout: &Layout,
        world: &World,
        participant: u16,
    ) -> Result<Creation, Error> {
        let scene = world
            .scene(self.event.scene_content_key)
            .ok_or(Error::UnknownObject)?;
        let starting = layout.blueprint == request::SHOW_PARTICIPANTS;
        self.logic_creation(layout, scene, world, participant, None, &|_, field| {
            // The participants the start area starts with: this participant alone
            // (E994 solo start: 1).
            (starting && field.kind == Kind::I32Property).then_some(Value::Int(1))
        })
    }

    /// A game-mode logic, owned by the game mode. The results logic presents
    /// the finish, the event's rewards and the race's category totals; the
    /// driving-style logic's Boolean RPCs take the E994 creation's initial values
    /// (false, false, true) pending their source.
    pub fn game_mode_logic(
        &self,
        layout: &Layout,
        world: &World,
        participant: u16,
        game_mode: u16,
        results: Option<Results<'_>>,
    ) -> Result<Creation, Error> {
        let rewards = results
            .map(|r| self.rewards_for_finish(r.finish))
            .transpose()?;
        let total_rep = results.map(|r| self.result_rep(r)).transpose()?;
        let driving = layout.blueprint == request::DRIVING_STYLE;
        let outro = layout.blueprint == self.family.results_logic();
        let awards = layout.blueprint == request::AWARDS;
        if results.and_then(|r| r.awards).is_some_and(|a| {
            a.rep < 0
                || a.fields.keys().any(|i| {
                    self.logic(Owner::GameMode, request::AWARDS, 0)
                        .ok()
                        .and_then(|l| l.fields.get(*i))
                        .is_none_or(|f| f.kind != Kind::I32Property)
                })
        }) {
            return Err(Error::Shape);
        }
        let bools: Vec<usize> = layout
            .fields
            .iter()
            .enumerate()
            .filter(|(_, f)| f.kind == Kind::RpcBool)
            .map(|(i, _)| i)
            .collect();
        let value = |index: usize, field: &Field| -> Option<Value> {
            if driving && field.kind == Kind::RpcBool {
                return Some(Value::Bool(
                    bools.iter().position(|&i| i == index) == Some(2),
                ));
            }
            if !outro {
                return awards
                    .then_some(())
                    .and_then(|_| results?.awards?.fields.get(&index).copied())
                    .map(Value::Int);
            }
            let Results {
                finish,
                properties,
                awards: _,
            } = results?;
            let rewards = rewards?;
            let category = |field: &Field| {
                field
                    .mirrors
                    .as_ref()
                    .and_then(|p| properties.get(p))
                    .copied()
                    .unwrap_or(0)
            };
            let number = match presented(field)? {
                Presented::Category | Presented::Lap => category(field),
                // Driving categories were banked during the event; the final
                // credit contains placement REP plus the selected award bonus.
                Presented::TotalRep => total_rep?,
                Presented::Zero => 0,
                Presented::EventRep => rewards.rep,
                Presented::Cash => rewards.cash,
                Presented::RaceTimeMs => finish.race_ms,
                Presented::Position => finish.position,
                Presented::GroupSize => 1,
                Presented::Score => finish.score.unwrap_or(0),
                Presented::Passed => i32::from(self.target_beaten(finish) == Some(true)),
                Presented::TargetScore => self.event.game_mode.target_score.map_or(0, |t| t as i32),
            };
            Some(match field.kind {
                Kind::FloatProperty => Value::Float(number as f32),
                _ => Value::Int(number),
            })
        };
        self.logic_creation(
            layout,
            game_mode,
            world,
            participant,
            Some(game_mode),
            &value,
        )
    }

    /// The same frozen total is presented in the outro and sent to Speedwall.
    /// Driving REP was already credited while racing; this includes it once.
    pub fn result_rep(&self, results: Results<'_>) -> Result<i32, Error> {
        let rewards = self.rewards_for_finish(results.finish)?;
        Ok(self
            .logic(Owner::GameMode, self.family.results_logic(), 0)?
            .fields
            .iter()
            .filter(|f| presented(f) == Some(Presented::Category))
            .map(|f| {
                f.mirrors
                    .as_ref()
                    .and_then(|p| results.properties.get(p))
                    .copied()
                    .unwrap_or(0)
            })
            .fold(
                rewards
                    .rep
                    .saturating_add(results.awards.map_or(0, |a| a.rep)),
                i32::saturating_add,
            ))
    }

    /// A logic spawned in another startup scene (the Events scene's participant
    /// sets), owned by that scene.
    pub fn scene_logic_creation(
        &self,
        name: &str,
        world: &World,
        participant: u16,
    ) -> Result<Creation, Error> {
        let logic = self.scene_logic(name)?;
        let scene = world
            .scene(logic.scene_content_key)
            .ok_or(Error::UnknownObject)?;
        self.logic_creation(&logic.layout, scene, world, participant, None, &|_, _| None)
    }

    /// The game mode, owned by the game-mode manager's scene. The root holds the
    /// start time on the host replication clock, an age of zero, the three Gameplay
    /// bindings and the participant; the intro spawner state starts with the
    /// participant; every other state and the outro provider start empty.
    pub fn game_mode(
        &self,
        world: &World,
        participant: u16,
        start_seconds: f64,
    ) -> Result<Creation, Error> {
        if !start_seconds.is_finite() || start_seconds < 0. {
            return Err(Error::Shape);
        }
        let layout = &self.event.game_mode.layout;
        let (manager_key, _) = self.event.game_mode.root_bindings[1];
        world.scene(manager_key).ok_or(Error::UnknownObject)?;
        let mut bindings = [(0, 0); 3];
        for (slot, &(key, serializer)) in self.event.game_mode.root_bindings.iter().enumerate() {
            bindings[slot] = world
                .scene_endpoint(key, serializer)
                .ok_or(Error::UnknownObject)?;
        }
        let mut waypoints = Vec::with_capacity(self.event.game_mode.checkpoints.len());
        for &(key, serializer) in &self.event.game_mode.checkpoints {
            waypoints.push(
                world
                    .scene_endpoint(key, serializer)
                    .ok_or(Error::UnknownObject)?,
            );
        }
        let shape = nfs_world::game_mode::authored::Blueprint::new(
            layout.asset,
            layout.sub_id,
            layout.bus_count,
            &layout.fields.iter().map(|f| f.kind).collect::<Vec<_>>(),
        )?;
        let creation = shape.creation(
            nfs_world::game_mode::authored::Instance {
                bindings,
                participant,
                start_seconds,
                age_seconds: 0.,
                members: BTreeSet::from([self.spawner(self.intro_sequence())?]),
                laps: self.event.game_mode.laps,
                waypoints,
                values: self.game_mode_values(participant),
            },
            |index| {
                let binding = layout.fields[index].binding.ok_or(Error::Unsupported)?;
                self.bound(world, binding, None)
            },
        )?;
        creation.encode(&self.creation)?;
        Ok(creation)
    }

    /// Authored values of the game mode's property and query fields at
    /// creation. A drag publishes its two remaining-time floats at their
    /// full length (SyncedFloat #2 = FloatHub #57 minus StopWatch #214's time,
    /// #3 = the countdown time minus StopWatch #215's; official E1285 #1792:
    /// c132 20.0, c131 4.0) and its first sorter query (#100, c173) naming
    /// the human with 0 (E1285: `Some((348, 0))`). The host's later updates
    /// of the remaining times are not modelled.
    fn game_mode_values(
        &self,
        participant: u16,
    ) -> BTreeMap<usize, nfs_world::replication::entity::Initial> {
        let mut values = BTreeMap::new();
        if self.family != Family::Drag {
            return values;
        }
        for (index, field) in self.event.game_mode.layout.fields.iter().enumerate() {
            if field.asset != nfs_content::events::drag::MODE {
                continue;
            }
            let value = match (field.class.as_str(), field.object) {
                ("SyncedFloatEntityData", 2) => {
                    nfs_world::replication::entity::Initial::FloatProperty(Some(
                        DRAG_START_DELAY_S.to_bits(),
                    ))
                }
                ("SyncedFloatEntityData", 3) => {
                    nfs_world::replication::entity::Initial::FloatProperty(Some(
                        DRAG_COUNTDOWN_DELAY_S.to_bits(),
                    ))
                }
                ("IntParticipantPropertySorterQueryByIndexEntityData", 100) => {
                    nfs_world::replication::entity::Initial::RpcOptionalReferenceI32 {
                        rpc: nfs_world::replication::entity::Rpc {
                            selector: 0,
                            serial: Serial::new(1).expect("fresh lifetime"),
                        },
                        value: Some((participant, 0)),
                    }
                }
                _ => continue,
            };
            values.insert(index, value);
        }
        values
    }

    /// The sequence manager's endpoint in the live world.
    pub fn manager(&self, world: &World, name: &str) -> Result<(u16, u16), Error> {
        let sequence = self.sequence(name)?;
        world
            .scene_endpoint(sequence.manager.0, sequence.manager.1)
            .ok_or(Error::UnknownObject)
    }

    /// A participant sequence, owned by its manager's scene. Its number is the
    /// manager's live sequence count (E662: the manager vector ordinal).
    pub fn sequence_creation(
        &self,
        name: &str,
        world: &World,
        participant: u16,
        game_mode: u16,
    ) -> Result<Creation, Error> {
        self.sequence_creation_with_stop(name, world, participant, game_mode, false)
    }

    /// [`Self::sequence_creation`] with the replicated stopping bit: set when
    /// the host stopped the sequence before its first replication (a
    /// zero-second countdown, E1288). Its number is the manager's live count
    /// when this is called; the caller decides what is still registered.
    pub fn sequence_creation_with_stop(
        &self,
        name: &str,
        world: &World,
        participant: u16,
        game_mode: u16,
        stopping: bool,
    ) -> Result<Creation, Error> {
        let sequence = self.sequence(name)?;
        let layout = &sequence.layout;
        let (manager, manager_selector) = self.manager(world, name)?;
        let number = live_sequences(world, (manager, manager_selector));
        let blueprint = nfs_world::sequences::authored::Blueprint::new(
            layout.asset,
            layout.sub_id,
            layout.bus_count,
            &layout
                .fields
                .iter()
                .map(|field| field.kind)
                .collect::<Vec<_>>(),
        )?;
        let creation = blueprint.creation_with_stop(
            nfs_world::sequences::authored::Instance {
                manager: (manager, manager_selector),
                number,
                participant,
            },
            stopping,
            |index| {
                let binding = layout.fields[index].binding.ok_or(Error::Unsupported)?;
                self.bound(world, binding, Some(game_mode))
            },
        )?;
        creation.encode(&self.creation)?;
        Ok(creation)
    }

    /// A call on the live game mode's lifecycle state.
    pub fn state_call(
        &self,
        world: &World,
        game_mode: u16,
        state: State,
        method: u32,
        reference: Option<u16>,
        arguments: Arguments,
    ) -> Result<Call, Error> {
        let index = *self.states.get(&state).ok_or(Error::Unsupported)?;
        let selector = selector(&self.event.game_mode.layout, index)?;
        call(world, game_mode, selector, method, reference, arguments)
    }
    /// A call on a lifecycle state this mode may not author (finish, result
    /// reporting, the root's secondary state, the DNF state, standings): None
    /// when the family has no such state, as the official host sends nothing.
    pub fn optional_state_call(
        &self,
        world: &World,
        game_mode: u16,
        state: State,
        method: u32,
        reference: Option<u16>,
        arguments: Arguments,
    ) -> Result<Option<Call>, Error> {
        if !self.has_state(state) {
            return Ok(None);
        }
        self.state_call(world, game_mode, state, method, reference, arguments)
            .map(Some)
    }
    /// A call with arguments on a game-mode serializer by index.
    pub fn field_call_with(
        &self,
        world: &World,
        game_mode: u16,
        field: usize,
        method: u32,
        reference: Option<u16>,
        arguments: Arguments,
    ) -> Result<Call, Error> {
        let selector = selector(&self.event.game_mode.layout, field)?;
        call(world, game_mode, selector, method, reference, arguments)
    }
    /// A call on a game-mode serializer by index (sequence spawner states).
    pub fn field_call(
        &self,
        world: &World,
        game_mode: u16,
        field: usize,
        method: u32,
        reference: Option<u16>,
    ) -> Result<Call, Error> {
        let selector = selector(&self.event.game_mode.layout, field)?;
        call(
            world,
            game_mode,
            selector,
            method,
            reference,
            Arguments::None,
        )
    }
    /// Publish the authored invitation condition for the supported normal-event
    /// participant set. A missing synchronized value does not initialize the
    /// client's visibility property; publish false explicitly even in solo play.
    pub fn invitation_update(
        &self,
        players: &mut nfs_world::replication::players::Players,
        eligible_humans: usize,
    ) -> Result<Option<nfs_world::replication::Record>, Error> {
        let binding = self.event.invitations;
        let Some(scene) = players.objects().scene(binding.scene_content_key) else {
            return Ok(None);
        };
        let object = players.objects().get(scene).ok_or(Error::UnknownObject)?;
        let RecordInitial::SubLevel {
            fields: initial, ..
        } = &object.initial
        else {
            return Err(Error::TypeMismatch);
        };
        let value = eligible_humans > binding.count_above;
        match initial.get(binding.serializer) {
            Some(sublevel::Initial::BoolProperty(Some(old))) if *old == value => return Ok(None),
            Some(sublevel::Initial::BoolProperty(_)) => {}
            _ => return Err(Error::TypeMismatch),
        }
        let nfs_world::replication::Update::SubLevel { profile, .. } = &object.current else {
            return Err(Error::TypeMismatch);
        };
        let profile = profile.clone();
        let mut fields = vec![None; profile.kinds().len()];
        fields[binding.serializer] = Some(sublevel::Update::BoolProperty(Some(value)));
        players.change(
            scene,
            nfs_world::replication::Update::SubLevel { profile, fields },
        )
    }

    /// A call on one of the in-event flags (E997): method 0 sets it, 1 clears it.
    pub fn flag_call(&self, world: &World, index: usize, method: u32) -> Result<Call, Error> {
        let &(key, serializer) = self
            .event
            .game_mode_notifications
            .get(index)
            .ok_or(Error::Bound)?;
        let (scene, selector) = world
            .scene_endpoint(key, serializer)
            .ok_or(Error::UnknownObject)?;
        call(world, scene, selector, method, None, Arguments::None)
    }
    /// The intro's AI goals for `participant`'s Actor (E997): a go-to-waypoint goal
    /// with the intro's waypoint and reach radius, and a speed-limit goal. The
    /// first value 0, second value 1, unset Booleans and selector 0 are the
    /// official intro goal's; the RPC serial is a new component's first one.
    pub fn intro_goals(&self) -> Result<Option<Vec<RecordInitial>>, Error> {
        let Some(goto) = self.sequence(self.intro_sequence())?.goto else {
            return Ok(None);
        };
        Ok(Some(goto_goals(goto)?))
    }
    /// The intro's authored scripted inputs, when it has them (the drift
    /// intro: handbrake on, then off at the timeline's switch).
    pub fn intro_scripted(&self) -> Result<Option<&nfs_content::events::Scripted>, Error> {
        Ok(self.sequence(self.intro_sequence())?.scripted.as_ref())
    }
    /// One ScriptedInputGoal for authored controls (official drift trial 023:
    /// selector 0, serial 1, the controls' f32 bits).
    pub fn scripted_goal(controls: &nfs_content::events::Controls) -> Result<RecordInitial, Error> {
        let serial = Serial::new(0)
            .ok_or(Error::Shape)?
            .next_initialization()
            .value();
        Ok(RecordInitial::ScriptedInputGoal(
            nfs_world::replication::scripted_input::Initial {
                selector: 0,
                serial,
                allocation_serial: 0,
                throttle: controls.throttle.to_bits(),
                steering: controls.steering.to_bits(),
                brake: controls.brake.to_bits(),
                handbrake: controls.handbrake.to_bits(),
                use_nos: controls.use_nos,
            },
        ))
    }
    /// A participant-state call on a live sequence: `state` is the authored
    /// object of one of its ParticipantState serializers.
    pub fn sequence_state_call(
        &self,
        world: &World,
        name: &str,
        sequence: u16,
        state: &(String, usize),
        method: u32,
        reference: Option<u16>,
    ) -> Result<Call, Error> {
        let layout = &self.sequence(name)?.layout;
        let index = layout
            .fields
            .iter()
            .position(|f| f.asset.eq_ignore_ascii_case(&state.0) && f.object == state.1)
            .ok_or(Error::Unsupported)?;
        let selector = selector(layout, index)?;
        call(
            world,
            sequence,
            selector,
            method,
            reference,
            Arguments::None,
        )
    }
    /// A call on an event-scene serializer.
    pub fn scene_call(
        &self,
        world: &World,
        serializer: usize,
        method: u32,
        reference: Option<u16>,
    ) -> Result<Call, Error> {
        let (scene, selector) = world
            .scene_endpoint(self.event.scene_content_key, serializer)
            .ok_or(Error::UnknownObject)?;
        call(world, scene, selector, method, reference, Arguments::None)
    }
}

/// Native arrival goals shared by event and story sequences.
pub(crate) fn goto_goals(goto: nfs_content::events::Goto) -> Result<Vec<RecordInitial>, Error> {
    let serial = Serial::new(0)
        .ok_or(Error::Shape)?
        .next_initialization()
        .value();
    Ok(vec![
        RecordInitial::GotoWaypointGoal(goto_waypoint::Initial {
            selector: 0,
            serial,
            allocation_serial: 0,
            waypoint: 0,
            word: 1,
            points: vec![goto.point.map(f32::to_bits)],
            flags: [false, false],
            radius: goto.radius.to_bits(),
            progress_updates: false,
        }),
        RecordInitial::SpeedLimitGoal(speed_limit::Initial {
            selector: 0,
            serial,
            allocation_serial: 0,
            limit: goto.speed_limit.to_bits(),
        }),
    ])
}

/// Shared typed participant-logic constructor. The caller resolves live bindings
/// and validates the result with its own catalog before publishing it.
pub(crate) fn logic_creation(
    layout: &Layout,
    blueprint: u16,
    participant: u16,
    resolve: impl FnMut(Binding) -> Result<(u16, u16), Error>,
    value: &dyn Fn(usize, &Field) -> Option<Value>,
) -> Result<Creation, Error> {
    logic_creation_fields(
        layout.asset,
        (layout.sub_id, layout.bus_count),
        blueprint,
        participant,
        layout
            .fields
            .iter()
            .enumerate()
            .map(|(i, f)| (f.kind, f.binding, value(i, f))),
        resolve,
    )
}

/// Shared serializer construction for installed event and scene participant logic.
pub(crate) fn logic_creation_fields(
    asset: Asset,
    buses: (u32, u16),
    blueprint: u16,
    participant: u16,
    fields: impl ExactSizeIterator<Item = (Kind, Option<Binding>, Option<Value>)>,
    mut resolve: impl FnMut(Binding) -> Result<(u16, u16), Error>,
) -> Result<Creation, Error> {
    let mut initial = Vec::with_capacity(fields.len());
    let mut updates = Vec::with_capacity(fields.len());
    let mut next = 0u16;
    for (index, (kind, binding, value)) in fields.enumerate() {
        let mut take = || -> Result<Rpc, Error> {
            let current = rpc(next)?;
            next = next.checked_add(1).ok_or(Error::Bound)?;
            Ok(current)
        };
        let (first, update) = match kind {
            Kind::Root if index == 0 => (
                Initial::Root {
                    value: buses.1,
                    rpc: take()?,
                    reference: participant,
                },
                Update::Noop,
            ),
            Kind::RpcReference => {
                let binding = binding.ok_or(Error::Unsupported)?;
                let (reference, target_selector) = resolve(binding)?;
                (
                    Initial::RpcReference {
                        rpc: take()?,
                        reference,
                        target_selector,
                    },
                    Update::Noop,
                )
            }
            Kind::Rpc => (Initial::Rpc(take()?), Update::Noop),
            Kind::RpcBool => {
                let initial = match value {
                    Some(Value::Bool(v)) => v,
                    None => false,
                    Some(_) => return Err(Error::TypeMismatch),
                };
                (
                    Initial::RpcBool {
                        rpc: take()?,
                        value: initial,
                    },
                    Update::Noop,
                )
            }
            Kind::RpcReferences => (
                Initial::RpcReferences {
                    rpc: take()?,
                    references: Vec::new(),
                },
                Update::Noop,
            ),
            Kind::BoolProperty => match value {
                Some(Value::Bool(v)) => {
                    (Initial::BoolProperty(Some(v)), Update::BoolProperty(None))
                }
                None => (Initial::BoolProperty(None), Update::BoolProperty(None)),
                Some(_) => return Err(Error::TypeMismatch),
            },
            Kind::I32Property => match value {
                Some(Value::Int(v)) => (Initial::I32Property(Some(v)), Update::I32Property(None)),
                None => (Initial::I32Property(None), Update::I32Property(None)),
                Some(_) => return Err(Error::TypeMismatch),
            },
            Kind::FloatProperty => match value {
                Some(Value::Float(v)) if v.is_finite() => (
                    Initial::FloatProperty(Some(v.to_bits())),
                    Update::FloatProperty(None),
                ),
                None => (Initial::FloatProperty(None), Update::FloatProperty(None)),
                Some(_) => return Err(Error::TypeMismatch),
            },
            // A ranked slot (the contest's top-three sorter queries) starts
            // empty; the official creation names its current holders.
            Kind::RpcOptionalReferenceI32 => (
                Initial::RpcOptionalReferenceI32 {
                    rpc: take()?,
                    value: None,
                },
                Update::Noop,
            ),
            // An optional reference starts unset (official E1285: the drag
            // false-start messages' field 2, `reference: None`).
            Kind::RpcOptionalReference => (
                Initial::RpcOptionalReference {
                    rpc: take()?,
                    reference: None,
                },
                Update::Noop,
            ),
            Kind::StringProperty => (Initial::StringProperty(None), Update::StringProperty(None)),
            _ => return Err(Error::Unsupported),
        };
        initial.push(first);
        updates.push(Some(update));
    }
    let creation = Creation {
        prefix: Prefix {
            parent: None,
            blueprint,
            sub_id: buses.0,
            owner: None,
            asset,
        },
        body: Body {
            initial: Some(initial),
            updates,
        },
    };
    Ok(creation)
}

pub use nfs_world::sequences::authored::live_sequences;

/// A call on a live object's serializer with the serial it was created with.
pub fn call(
    world: &World,
    target: u16,
    selector: u16,
    method: u32,
    reference: Option<u16>,
    arguments: Arguments,
) -> Result<Call, Error> {
    let object = world.get(target).ok_or(Error::UnknownObject)?;
    let serial = match &object.initial {
        RecordInitial::Entity { fields, .. } => fields
            .iter()
            .filter_map(Initial::rpc)
            .find(|r| r.selector == selector)
            .map(|r| r.serial),
        RecordInitial::SubLevel { fields, .. } => fields
            .iter()
            .filter_map(sublevel::Initial::rpc)
            .find(|r| r.selector == selector)
            .map(|r| r.serial),
        _ => None,
    }
    .ok_or(Error::TypeMismatch)?;
    let call = Call {
        target,
        selector,
        serial,
        method,
        reference,
        arguments,
    };
    if call.references().skip(1).any(|id| world.get(id).is_none()) {
        return Err(Error::UnknownObject);
    }
    call.encode().map_err(|_| Error::Bound)?;
    Ok(call)
}

/// Whether a record is a live entity created from `asset`.
pub fn is_asset(world: &World, ghost: u16, asset: Asset) -> bool {
    matches!(world.get(ghost).map(|o| &o.initial),
        Some(RecordInitial::Entity { prefix, .. }) if prefix.asset == asset)
}

/// Fixed controls authored by the AI controllers of the held states. Used
/// by activity countdowns and collectible cinematics through the same Actor
/// goal path; native control order is throttle, steering, brake, handbrake.
pub(crate) fn scripted_goals(
    bindings: &nfs_content::events::lifecycle::bindings::Bindings,
    states: &std::collections::BTreeSet<usize>,
) -> Result<Vec<RecordInitial>, Error> {
    use nfs_content::events::lifecycle::bindings::ai::Command;
    let serial = nfs_protocol::world::rpc::Serial::new(0)
        .ok_or(Error::Shape)?
        .next_initialization()
        .value();
    let mut goals = vec![];
    for control in bindings.ai_controls.iter().filter(|control| {
        control
            .states
            .iter()
            .any(|state| state.port == 0 && states.contains(&state.serializer))
    }) {
        for identity in &control.commands {
            if let Some(Command::ScriptedInput { controls, use_nos }) =
                bindings.ai_commands.get(identity)
            {
                let [throttle, brake, handbrake, steering] = *controls;
                goals.push(RecordInitial::ScriptedInputGoal(
                    nfs_world::replication::scripted_input::Initial {
                        selector: 0,
                        serial,
                        allocation_serial: 0,
                        throttle,
                        steering,
                        brake,
                        handbrake,
                        use_nos: *use_nos,
                    },
                ));
            }
        }
    }
    Ok(goals)
}

#[cfg(test)]
pub(crate) mod installed_tests;
// TEMPORARY LOCAL PROBE HOOK: remove before committing.
#[cfg(test)]
mod probe;
#[cfg(test)]
pub(crate) mod tests;
