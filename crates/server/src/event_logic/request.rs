// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The owned event selection: which installed event is offered and which of its
//! logics and sequences the host creates, in the order the official host creates
//! them (E994/E995: Sprint_Race_007, "In The Driver's Seat", normal variant, solo).
//! Every layout, binding and value source is resolved from the installation.
use nfs_content::events::Request;

pub const SPRINT_MODE: &str = "gameplay/gamemodes/racegamemode";

/// Amy's first two narrative sprints and their installed opening objectives.
pub const AMY_OPENING_SPRINTS: [(&str, u64); 2] = [
    (
        "gameplay/gamemodes/sprint_race_007_nar",
        2_320_741_721_389_474_841,
    ),
    (
        "gameplay/gamemodes/sprint_race_034_nar",
        2_879_990_053_341_782_397,
    ),
];
/// Narrative events reachable through the opening Build and Speed objectives,
/// and crew01's Obj01 drift trial (reporter #59 completes `Obj01 Drift trial`
/// on any reported result; its ScoreResultFilter #70 also counts wins into
/// the chapter's Int #47, which the Obj02 invitation fork reads), and
/// outlaw02's `EVENT: Obj02 Time trial` (TT020_nar, reporter #61 completes it
/// on any reported result; official MRO: started 2,899.198 s, completed
/// 3,040 s, telemetry `coml=64 obid=$20b5cb4dbf3dde4e`).
/// Preparation makes each start available to the session's normal eligibility
/// check. Its objective's installed result reporter decides when it completes.
///
/// Each chapter's events are in its file under `messages::chapters`; this is
/// their join.
pub const OPENING_STORY_EVENTS: [(&str, u64); crate::messages::chapters::count!(story_events)] =
    crate::messages::chapters::join!(story_events, ("", 0));

/// Narrative events whose result saves one leg of a two-result rule
/// (`messages::DUAL_RESULTS`: Build 03's narrative Sprint 037 and Touge 010)
/// instead of completing an objective of its own, so no direct result rule
/// (`objective_results`) is read for them. Startup prepares them together
/// with [`OPENING_STORY_EVENTS`] ([`prepared_story_events`]).
pub const DUAL_STORY_EVENTS: [&str; 2] = crate::messages::chapters::build03::DUAL_EVENTS;

/// Every narrative event startup prepares (`cli`'s roster): the opening
/// story events, then the two-result legs.
pub fn prepared_story_events() -> impl Iterator<Item = &'static str> {
    OPENING_STORY_EVENTS
        .into_iter()
        .map(|(event, _)| event)
        .chain(DUAL_STORY_EVENTS)
}

/// Whether an installed event ID names a story variant (`_nar`) or a
/// presentation variant (`_pres`). Preparation admits such an event only
/// from the server's story list (`catalog::prepare::sprints_gated_cached`);
/// every other prepared event is ordinary.
pub fn story_variant(id: &str) -> bool {
    id.ends_with("_nar") || id.ends_with("_pres")
}

/// Select a normal sprint by installed mode identity, including sprints whose
/// event IDs use a different naming convention. Discovery owns their ungated
/// map notifications; playable starts also need the area's eligibility outputs.
/// event_request resolves their own composition and bundle.
pub fn sprint(entry: &nfs_content::events::discovery::Entry) -> Option<Request> {
    if entry.game_mode != SPRINT_MODE {
        return None;
    }
    template(entry)
}

/// The installed game modes this server prepares and offers. Every other
/// family stays visible on the map without a start prompt. A drag runs its
/// pre-race (lane choice, approaches, start states) before the shared race
/// lifecycle's countdown (`net::players::events::drag_race`).
pub const PLAYABLE_MODES: [&str; 9] = [
    SPRINT_MODE,
    CIRCUIT_MODE,
    TIME_TRIAL_MODE,
    DRIFT_TRIAL_MODE,
    DRIFT_CONTEST_MODE,
    TOUGE_MODE,
    DRAG_MODE,
    TIME_ATTACK_MODE,
    GYMKHANA_MODE,
];
pub const CIRCUIT_MODE: &str = "gameplay/gamemodes/circuitracegamemode";
pub const TIME_TRIAL_MODE: &str = "gameplay/gamemodes/timetrialgamemode";
pub const DRIFT_TRIAL_MODE: &str = "gameplay/gamemodes/drifttrialgamemode";
pub const DRIFT_CONTEST_MODE: &str = "gameplay/gamemodes/driftcontestgamemode";
pub const TOUGE_MODE: &str = "gameplay/gamemodes/tougegamemode";
/// The touge's holding state logic, created when a participant first crosses
/// the line (official touge 002 ghost 1903, MRO runs 1/3/6).
pub const TOUGE_HOLDING: &str = "gameplay/gamemodes/states/tougeholdingstatelogic";
pub const DRAG_MODE: &str = "gameplay/gamemodes/dragracegamemode";
/// Time attacks: `timeattack_014_nar` (Amy's Build 02 `Obj01b Circuit Race`)
/// and the ordinary `timeattack_014`, each its own root and record (official
/// flow 9: root 6413 record 2089716292, root 8111 record 3837778086).
pub const TIME_ATTACK_MODE: &str = "gameplay/gamemodes/timeattackgamemode";
/// Gymkhanas: `gymkhana_022_nar` (Amy's Build 03 `Obj01_Gymkhana`) and the
/// ordinary `gymkhana_022`, each its own root and record (official flow 21:
/// root 8013, event 0xe5fa8f82, and root 6938, event 0xca928f60).
pub const GYMKHANA_MODE: &str = "gameplay/gamemodes/gymkhanagamemode";

/// Select any event of a playable family. The template's start-area,
/// game-mode and sequence lists are replaced by the installed composition
/// (`event_request`); only the shared scene services and notifications stay.
pub fn event(entry: &nfs_content::events::discovery::Entry) -> Option<Request> {
    if !PLAYABLE_MODES.contains(&entry.game_mode.as_str()) || unprepared_gymkhana(entry) {
        return None;
    }
    template(entry)
}

/// The presentation gymkhanas (`gymkhana_018_pres`, `gymkhana_022_pres`)
/// stay on the map without a start prompt: READ, their schematics feed the
/// event a `ConfigEntityData` property (018 object 39, 022 object 13), a
/// source the installed event reader does not evaluate ("unsupported
/// property source"). The ordinary and narrative gymkhanas read none.
fn unprepared_gymkhana(entry: &nfs_content::events::discovery::Entry) -> bool {
    entry.game_mode == GYMKHANA_MODE && entry.id.ends_with("_pres")
}

fn template(entry: &nfs_content::events::discovery::Entry) -> Option<Request> {
    let mut context = sprint_race_007();
    context.scene.clone_from(&entry.scene);
    context.game_mode_id.clone_from(&entry.id);
    context.game_mode.clone_from(&entry.game_mode);
    context.scene_notifications.clear();
    Some(context)
}

pub const START_AREA: &str = "startareavehiclecheckfacingandspeed_set";
pub const SHOW_START: &str = "gameplay/gamemodes/startevent/showstartraceandinviteset";
pub const SHOW_PARTICIPANTS: &str =
    "gameplay/gamemodes/startevent/showparticipantstostartwithlogic";
pub const EXTERNAL_FILTER: &str = "gameplay/gamemodes/externalsetfilter";
pub const STARTING: &str = "gameplay/eventstartinglogic";
pub const LOGIC_TELEMETRY: &str = "gameplay/eventlogictelemetrylogic";
pub const SOUND: &str = "gameplay/gamemodes/gamemodesoundplb";
pub const INTRO: &str = "gameplay/gamemodes/genericintroparticipantlogic";
pub const TELEMETRY: &str = "gameplay/eventtelemetrylogic";
pub const RESTART: &str = "gameplay/gamemodes/restarteventlogic";
pub const LEAVE: &str = "gameplay/gamemodes/leaveeventlogic";
pub const RESULT_TRACKING: &str = "gameplay/scoring/raceeventresulttrackinglogic";
pub const ONGOING_SCORE: &str = "gameplay/scoring/raceeventongoingscore";
pub const ADD_SET: &str = "gameplay/addsetparticipantnoevent";
pub const DRIVING_STYLE: &str = "gameplay/scoring/eventdrivingstylescoringparticipantlogic";
pub const AWARDS: &str = "gameplay/raceeventawardsselectionparticipantlogic";
pub const OUTRO: &str = "gameplay/scoring/raceeventoutrologic";
pub const INTRO_SEQUENCE: &str = "gameplay/sequences/gotowaypointraceintrosequence";
pub const COUNTDOWN_SEQUENCE: &str = "gameplay/sequences/countdownsequence";
pub const OUTRO_SEQUENCE: &str = "gameplay/sequences/wanderoutro";
pub const RESTART_ARRIVAL: &str = "gameplay/progression/intro/fadein";
pub const EVENTS_SCENE: &str = "levels/genesis01/events";
/// Boolean client notifications the host sets while the participant is in the
/// game mode and clears when it leaves (E997: calls on Events selectors 1 and 9,
/// UI selector 1, Collectibles selector 1 and Activities selector 0 in every
/// official attempt), in the official order.
pub const GAME_MODE_FLAGS: [(&str, &str, usize); 5] = [
    (
        EVENTS_SCENE,
        "levels/genesis01/events/layer0_events_schematic",
        20,
    ),
    (
        EVENTS_SCENE,
        "levels/genesis01/events/layer0_events_schematic",
        19,
    ),
    (
        "levels/genesis01/ui",
        "levels/genesis01/ui/layer0_notifications_schematic",
        6,
    ),
    (
        "levels/genesis01/collectibles",
        "levels/genesis01/collectibles/layer0_collectibles_schematic",
        4,
    ),
    (
        "levels/genesis01/activities",
        "levels/genesis01/activities/layer0_activities_schematic",
        8,
    ),
];
pub const IN_GAME_MODE: &str = "gameplay/gamemodes/participantingamemodelogic";
pub const COOLDOWN: &str = "gameplay/gamemodes/participantincooldownlogic";

/// Sprint_Race_007's normal variant. Its start-area eligibility notifications are
/// objects 70 and 72 of the area's event-logic prefab (participant set: REP level in
/// the event's range or the override set; E996), and its free-roam notification is
/// object 25 of the event schematic's mission-switching prefab (set while the
/// participant is in free roam and not on its prestige path; E996).
pub fn sprint_race_007() -> Request {
    let names = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    Request {
        bundle: "levels/genesis01/district02_sprintraces".into(),
        scene: "levels/genesis01/district02_sprintraces_sublevel2".into(),
        game_mode_id: "gameplay/gamemodes/sprint_race_007".into(),
        game_mode: "gameplay/gamemodes/racegamemode".into(),
        manager_scene: "levels/genesis01/gameplay".into(),
        external_sequences: vec![(
            "levels/genesis01/participantstatemachine".into(),
            RESTART_ARRIVAL.into(),
        )],
        start_logics: names(&[
            START_AREA,
            SHOW_START,
            SHOW_PARTICIPANTS,
            EXTERNAL_FILTER,
            STARTING,
            LOGIC_TELEMETRY,
        ]),
        game_mode_logics: names(&[
            SOUND,
            INTRO,
            TELEMETRY,
            RESTART,
            LEAVE,
            RESULT_TRACKING,
            ONGOING_SCORE,
            ADD_SET,
            DRIVING_STYLE,
            AWARDS,
            OUTRO,
        ]),
        sequences: names(&[INTRO_SEQUENCE, COUNTDOWN_SEQUENCE, OUTRO_SEQUENCE]),
        scene_logics: vec![
            (EVENTS_SCENE.into(), IN_GAME_MODE.into()),
            (EVENTS_SCENE.into(), COOLDOWN.into()),
        ],
        linked_logic: Some(EXTERNAL_FILTER.into()),
        area_notifications: vec![
            ("eventlogic(set)".into(), 70),
            ("eventlogic(set)".into(), 72),
        ],
        scene_notifications: vec![(
            "gameplay/gamemodes/missionswitchingprefabprestige".into(),
            25,
        )],
        game_mode_notifications: GAME_MODE_FLAGS
            .iter()
            .map(|(scene, asset, object)| ((*scene).to_owned(), (*asset).to_owned(), *object))
            .collect(),
    }
}
