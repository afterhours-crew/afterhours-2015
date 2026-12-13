// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! One pursuit on the wire (#409, police round 4): a [`Session`] couples the
//! report rules of [`Host`] with the official carriers of every transition,
//! sans-IO. The caller decodes the pursued client's calls into
//! [`ClientInput`]s (the official wire coordinates below), passes them with
//! their arrival times once per host frame, and sends the [`Carrier`]s it
//! gets back on the pursuit's ghosts ([`Ghost`]) in order. The finished
//! pursuit comes back once as a [`PursuitResult`] for the progression
//! (`Content::pursuit_objectives`) and the busted withdrawal for the bank.
//!
//! Carriers per transition (official decodes; research note "Pursuit
//! specification — 2026-12-03" §1, grounding `index/episodes-*.txt`):
//!
//! - creation: the illegalactivityplb, then the mode with field 14 `Chase
//!   {1, pursued, flag}`, field 16 `CopFineTracker` (the FineSnapshot and the
//!   heat), field 32 `true`, field 50 `CopMap` naming the cop and the
//!   pursued and field 53 `TargetVisibility {pursued, [cop]}`, and the
//!   roadblockcollision, pursuitstats and pursuitvfx plbs (drag ep2 row
//!   41422, MRO ep2 row 29293). The CopMap order varies: the pursued comes
//!   first in 7 of the 9 fixture creations (E1026 ep3/ep4, drag ep4, MRO
//!   ep3, TT020 ep4-ep6) and the cop first in drag ep2 and MRO ep2; later
//!   maps put the pursued first, between or last (Manu 235.095 `[24, 40,
//!   355]`, 940.789 `[468, 355, 3504]`). The order rule is NOT MODELLED:
//!   [`ModeCreation`] carries both and the re-spot map lists its chasing
//!   cops, then the pursued. In every fixture creation the last client
//!   Cops sublevel selector 4 method 0 report `[cop, pursued]` comes
//!   0.05-0.24 s before the plb (or the mode, when the plb already
//!   existed: E1026 ep3, plb created 5.0 s before the mode; drag ep4, plb
//!   6315 created 1463.285 row 74512, 0.08 s after an earlier report
//!   naming the same cop and 1.8 s before the mode, read from a full
//!   redecode because the grounding timeline loses that row), and the
//!   creation names a cop those reports named: the last report's in 8 of
//!   9; E1026 ep3 names 1115
//!   (reported at 446.851) while two cops alternate and the last report
//!   (447.052) names 1214, so the choice is untraced. A creation therefore
//!   needs a host police participant the client can report (the world
//!   loop's stand-in cops, `traffic_content::population::POLICE_BUNDLE`).
//!   Officially the plb comes before the mode or in its row: 0.20-0.30 s
//!   before in seven of Manu's eight creations and 0.503 s in the eighth
//!   (977.787 -> 978.290), 5.000 s before in E1026 ep3 (442.294 ->
//!   447.294), and in the same row at E1026 175.690 (row 8746, plb 983
//!   and mode 985); the host also creates plbs that no mode follows (see
//!   `net::players::pursuits`). Here both go in the creation frame; the
//!   plb-only stage and the gap are NOT MODELLED. The Chase flag is false in free roam
//!   (drag 41422) and true in MRO ep2 (29293); its meaning is untraced, the
//!   caller supplies it;
//! - activation: entity 2 `[36]`, fields 10 false and 12 true, entity 1
//!   `[60, 61, 63, 64]`, then field 16 (drag 832.583 row 41887; MRO ep1
//!   536.149 row 26965; Manu 230.284 row 11317). Field 9 goes false there
//!   only after it went true (the surrender prompt, drag 825.383: field 9
//!   true, police-r10). A mode created active sends no field change,
//!   only the two LOGIC events (MRO ep2 579.550 row 29299, TT020 2941.179
//!   row 152852, E1026 ep3), here in its creation frame, officially one
//!   frame (0.1 s) later (NOT MODELLED);
//! - heat: field 16; fine: escapegamemode selector 12 (action, amount, tail
//!   `00000`);
//! - cooldown: pursuitstatsplb entity 1 `[8]`, mode entity 1 `[47, 48, 50]`
//!   and field 50 `CopMap []` (drag 978.080 row 49550; at 874.284 the map
//!   went one frame earlier);
//! - re-spot: pursuitstatsplb `[10]`, mode entity 1 `[54, 56, 57]`, entity
//!   4 `[8]`, field 50 `CopMap` with the cooldown state's participants
//!   (TRACED 0x14465d370: the cops the cooldown took in and those that
//!   joined during it, less any that left; [`Output::CooldownAborted`])
//!   and the pursued (drag 875.883 row 44145 `[2257, 401]`; Manu 282.384
//!   `[355, 30]` puts the pursued first; order NOT MODELLED, see the
//!   creation), then mode entity 1 `[3]` once per CopMap member (the
//!   escape state taking each participant back, OBSERVED in the 20
//!   official re-spots of the six timelines, in the re-spot's row or the
//!   next; the count equals the escape-list adds in the 14 whose list
//!   calls the decode has, police-r14 fix1 `threecount.py`);
//! - outcome: entity 5 with the code and the roadblockcollisionplb deleted
//!   in the same row (34 episodes); surrender adds field 10 false (E1026
//!   301.793 row 15443, 582.695 row 30173); busted adds entity 2 `[22]`, `CopMap
//!   []` and the `gameplay/tests/bustedtestsequence` created with
//!   `PursuitResult {words, 1}` (MRO 608.949 row 30927), its tag updated to
//!   2 and 4 ([`Pursuit::busted`] timings); the host stops the sequence at
//!   tag 4 ([`Carrier::StopSequence`], police-r10);
//! - end: when the machine's ending sequence is over (evaded 3.6 s,
//!   surrendered 1.0 s; busted: the client's sequence selector 0 method 1
//!   completion after the stop, [`ClientInput::SequenceCompleted`], or
//!   [`COMPLETION_WAIT`] after the stop when none comes), field 14 `Chase {0, 0,
//!   false}`, field 53 `TargetVisibility {0, absent}` and the
//!   illegalactivityplb (and the busted sequence) deleted (drag 996.687,
//!   MRO 621.147); the mode and its two remaining plbs are deleted after
//!   the client's GameModeRoot selector 0 method 0 on the mode, which comes
//!   in every official episode 0.02-0.25 s after that row and 0.16-0.18 s
//!   before the deletion (9 of 9 fixtures). INFERRED: the deletion answers
//!   the client's call.
//!
//! Modelled since police-r8: a cop joining (field 50 with the cop added,
//! entity 1 `[3]` and the CopJoin fine below the CopLimit,
//! [`Session::join_cop`]; since police-r14 fix1 also during a cooldown:
//! the empty field 50 again and the `[3]`), the ChaseInterface dropping a
//! cop (field 50 without it, [`Session::chase_frame`]) and the busting
//! meter `[16]/[17]` ([`Session::bust_frame`]). Entity 1 `[3]` is the
//! escape state taking a participant into its list (RpcReferences
//! selector 1 method 0 in the official rows): one per join (all 36 host
//! joins, GameModeRoot method 2, of the six timelines have a `[3]` within
//! 0.21 s, six of them, in five rows, in a cooldown), one per CopMap member at a
//! re-spot, two at the creation. Drag ep4's `[3]`s at +1283.508 (5981)
//! and +1329.108 (6709) are joins, with the join's GameModeRoot method 2,
//! RpcReferences method 0 and TargetVisibility method 0 (rows 141407,
//! 143867, as 2859's at row 139165); the CopMap change is not in the
//! decode (field 50 is lost after the Unsupported(25) host frame at
//! 2719.902 s, +1254.8), so they are not `[3]`s without a CopMap change,
//! as police-r8 read them.
//!
//! Modelled since lane-wire (research note §11.51): the mode's participant
//! lists on the wire ([`List`]: the escape, final, busted, cooldown,
//! evaded and surrendered states' `RpcReferences` fields 1, 18, 19, 22, 27
//! and 35, official selectors 1, 14, 15, 18, 21 and 29; the field
//! identities read from the installed composition), GameModeRoot methods
//! 2 and 3 (a cop joining and leaving the mode), 1 (the end row) and 7
//! (the answer to the client's call before the deletion), the host's
//! TargetVisibility methods 0 and 1, the cooldown's SyncedTimer (field 26,
//! selector 20: method 0 with the host clock's seconds and the cooldown's
//! length, method 1 at its end), field 14's count of the cops in the
//! mode's states (the Chase value 2, 1 and the busted 0), and at a
//! surrender field 9 false and `CopMap []` with field 10. Transitions:
//! a join `0 m2`, `1 m0`, `46 m0` (in a cooldown also `1 m1`, `18 m0`); a
//! ChaseInterface drop `1 m1`, `14 m0`, `0 m3`, `46 m1`; a cop that goes
//! the same from its list and then `14 m1` (a dropped cop only `14 m1`);
//! the cooldown, re-spot and outcome walks one removal and one add per
//! participant, the timer next to the pursued's own calls; the busted
//! cops leave with the Stop; the end row takes every participant out of
//! its outcome list (cops also out of the final list), then `0 m1`. The
//! walk order is the host's heap order (an rb-tree keyed by the
//! participant pointer, TRACED 0x14402a550), so the official order is
//! INPUT-LIMITED (named per fixture in the story cases, police-r15 fix0:
//! every official episode's walks fit one pointer order); here ascending
//! IDs (CONSTRUCTED), or the order given as RECORDED INPUT
//! ([`Session::set_walk_order`]: with each episode's fitted order the walk
//! reproduces all 37 official milestone walks, police-r15 fix1 fixture
//! test). The calls of one transition spread over up to three
//! host frames officially, also below the frame's cap of 15 calls (the
//! host RPC queue's pacing: NOT TRACED, host code that can be traced);
//! here all in its frame, the rest after a full frame in the next.
//!
//! NOT MODELLED (no rule; the carriers are not sent), research note
//! §11.51's table: the cooldown state's Spottedness (field 25) and field 32's
//! changes, the creation's two entity 1 `[3]`s (0.1-1.4 s after it; the
//! trigger is not traced), the other loudhailer RPCs (fields 4-6, 8, 11, 13, 24
//! and 52, selectors 3-5, 7-9, 19 and 45: `LoudhailerEventEntityData`), field
//! 14's flag-only updates, GameModeRoot method 3 for the pursued in the
//! end rows that lack it officially (5 of 18), the illegalactivityplb
//! fields 11-18 (the simpledriftscoringlogic SyncedFloats) and its
//! selector 9/10 host calls, the PursuitInfo ghosts and the Cops
//! sub-level PursuitMaps, the CopMap order, the plb-only stage before a
//! mode, a created-active mode's one-frame delay and the CopMap drops that
//! are not the ChaseInterface's (four of the 21 official drops fit no
//! rule, [`super::chase`]). Field 49 (the CopFineTracker's int) never
//! changes in the six official timelines, and field 10 only goes false (at
//! the activation and the surrender): neither needs a carrier. The police
//! vehicles and their goals are the caller's (`net::players::pursuits`).
//! The selector 46 method 4 calls set the TargetVisibility's spotter
//! ([`Report::Spotter`], TRACED 0x144634140, lane-sight); a null reference
//! clears it.
use super::bust::{self, Meter};
use super::chase::{self, Chase};
use super::host::{Effect, Host, Offence, Report};
use super::{Outcome, Output, Pursuit, PursuitResult, Refused, State, UpdatePass};
use nfs_content::pursuit::{Action, Activation, EscapeTimings, HeatRange, Rules};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The client LOGIC event on the mode's entity 2 that requests surrender
/// (§1.2: 0.14-0.28 s before each code 2).
pub const SURRENDER_ENTITY: u32 = 2;
pub const SURRENDER_EVENT: u32 = 3_762_967;
/// The escapegamemode selector of the client's visibility calls (field 53,
/// `RpcTargetVisibilityUpdate`).
pub const VISIBILITY_SELECTOR: u8 = 46;
/// The escapegamemode selector of the fine RPC (field 16).
pub const FINE_SELECTOR: u8 = 12;
/// How long the busted end row waits for the client's completion of the
/// stopped sequence (CONSTRUCTED, [`Session::frame`]).
pub const COMPLETION_WAIT: f64 = 10.0;

/// The pursuit's ghosts, in official creation order.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Ghost {
    /// `gameplay/cops/illegalactivityplb`.
    IllegalActivity,
    /// `gameplay/cops/gamemodes/escapegamemode`.
    Mode,
    /// `gameplay/cops/roadblockcollisionplb`.
    RoadblockCollision,
    /// `gameplay/cops/pursuitstatsplb`.
    Stats,
    /// `gameplay/cops/pursuitvfxplb`.
    Vfx,
    /// `gameplay/tests/bustedtestsequence`.
    BustedSequence,
    /// `gameplay/lockvehicleinputparticipantlogic` (the busted state's).
    Lock,
}

/// The escape game mode's participant lists: the `RpcReferences` field of
/// each game-mode state in the mode's composition (installed layout,
/// police lane-wire: field 1 `EscapeGameModeStateEntityData` of
/// `escapegamemodestateprefab`, 18 the `SimpleGameModeStateEntityData` of
/// `gamemodefinalstateprefab`, 19 the busted prefab's
/// `ParticipantSequenceSpawnerGameModeStateEntityData`, 22
/// `CooldownGameModeStateEntityData`, 27 the evaded and 35 the
/// surrendered prefab's `SimpleGameModeStateEntityData`). The host adds a
/// participant with method 0 and removes it with method 1, naming it
/// (official selectors 1, 14, 15, 18, 21 and 29).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum List {
    Escape,
    Final,
    Busted,
    Cooldown,
    Evaded,
    Surrendered,
}
impl List {
    /// The mode field that replicates the list.
    pub const fn field(self) -> usize {
        match self {
            Self::Escape => 1,
            Self::Final => 18,
            Self::Busted => 19,
            Self::Cooldown => 22,
            Self::Evaded => 27,
            Self::Surrendered => 35,
        }
    }
}
/// The mode's GameModeRoot (selector 0) host methods.
pub const ROOT_END: u8 = 1;
pub const ROOT_ADD: u8 = 2;
pub const ROOT_REMOVE: u8 = 3;
pub const ROOT_RELEASE: u8 = 7;
/// The cooldown state's `SyncedTimerEntityData` (cooldown prefab #15),
/// field 26 of the mode.
pub const TIMER_FIELD: usize = 26;

/// The values the official mode creation sets.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModeCreation {
    pub far_cops: u32,
    pub pursued: u16,
    pub cop: u16,
    pub chase_flag: bool,
    pub prompt_shown: bool,
    pub surrender_available: bool,
    pub chase_active: bool,
    /// Field 16: `values [heat, minimum, maximum]`, then `(action, 1,
    /// amount)` entries.
    pub snapshot: super::Snapshot,
}

pub use nfs_world::game_mode::pursuit::Gauge;

/// The two loudhailer events raised by the active arrest meter.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArrestLine {
    Warning,
    Busted,
}

/// One host carrier on the pursuit's ghosts, in send order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Carrier {
    Create(Ghost),
    /// The mode with its creation fields; the three plbs follow as
    /// [`Carrier::Create`].
    CreateMode(ModeCreation),
    /// Announce the created mode, its first officer and the triggering offence.
    Started {
        officer: u16,
        reason: Action,
    },
    ArrestAnnouncement {
        line: ArrestLine,
        officer: u16,
    },
    /// A changing pursuit HUD property and its 32-bit wire value.
    Gauge(Gauge, u32),
    /// Mode fields 9, 10 and 12 (`BoolProperty`).
    Bool {
        field: u8,
        value: bool,
    },
    /// Mode field 14 (`RpcChaseUpdate`).
    Chase {
        value: u8,
        participant: u16,
        flag: bool,
    },
    /// Mode field 16 (`RpcCopFineTracker` byte update).
    Heat(u8),
    /// Mode field 50 (`RpcCopMapUpdate`).
    CopMap(Vec<u16>),
    /// Mode field 53 (`RpcTargetVisibilityUpdate`).
    TargetVisibility {
        participant: u16,
        references: Option<Vec<u16>>,
    },
    /// Mode selector 12 method 0: the 69-bit (action, amount, tail 00000).
    Fine {
        action: u8,
        amount: u32,
    },
    Logic {
        ghost: Ghost,
        entity: u8,
        events: Vec<u32>,
    },
    /// The busted sequence's creation with its `PursuitResult` (tag 1).
    CreateSequence {
        words: [u32; 2],
        tag: u8,
    },
    /// The busted sequence's `PursuitResult` tag update (words absent, as
    /// the official tag 2 and 4 rows).
    ResultTag {
        words: [u32; 2],
        tag: u8,
    },
    /// The host's Stop (SequenceRoot selector 0 method 0) on the busted
    /// sequence.
    StopSequence,
    Delete(Ghost),
    /// A participant list's add (method 0) or removal (method 1) naming
    /// `participant` ([`List`]).
    List {
        list: List,
        add: bool,
        participant: u16,
    },
    /// GameModeRoot (selector 0): [`ROOT_ADD`] and [`ROOT_REMOVE`] name a
    /// participant, [`ROOT_END`] and [`ROOT_RELEASE`] none.
    Root {
        method: u8,
        participant: Option<u16>,
    },
    /// The host's TargetVisibility call (selector 46): method 0 lists a
    /// cop (`add`), method 1 unlists it.
    Listed {
        add: bool,
        participant: u16,
    },
    /// The cooldown's SyncedTimer ([`TIMER_FIELD`]): `Some(length)` starts
    /// it (method 0 with the host clock's seconds and the length, both
    /// f32; the length as its bits), `None` stops it (method 1).
    Timer(Option<u32>),
    /// Field 14 with its value alone: the number of cops in the mode's
    /// states (the final state's left out).
    ChaseCount(u8),
}

/// A decoded call of the pursued client on the pursuit's ghosts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClientInput {
    /// Mode selector 46 with its method and named participant.
    Visibility { method: u8, participant: u16 },
    /// illegalactivityplb RpcBool selectors 1, 4 and 8, method 0.
    IllegalActivity { selector: u8 },
    /// The illegalactivityplb near-miss call (its selector is not read by
    /// the decoder).
    NearMiss,
    /// A client LOGIC event on the mode.
    Logic { entity: u32, event: u32 },
    /// GameModeRoot (selector 0) on the mode, with its method.
    ModeRoot { method: u8 },
    /// The client's completion (SequenceRoot selector 0 method 1) of the
    /// busted sequence.
    SequenceCompleted,
}

/// What one client input did.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Taken {
    /// A host report ([`Report`]) applied with this effect.
    Report(Effect),
    /// The client's mode call after the end: the mode was deleted.
    Deleted,
    /// A mode call before the end: nothing follows from it.
    Ignored,
    /// The client completed the stopped busted sequence: the end row went out.
    Completed,
}

/// What one [`Session::frame`] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub carriers: Vec<(f64, Carrier)>,
    /// Per input, in input order.
    pub inputs: Vec<Result<Taken, Refused>>,
    /// The busted fine to take from the bank.
    pub withdrawal: Option<i64>,
    /// The finished pursuit, once, in the frame of its outcome.
    pub result: Option<PursuitResult>,
    /// The cops the ChaseInterface dropped in this frame ([`Session::chase_frame`]).
    pub left: Vec<u16>,
    /// A join's CopJoin fine is due ([`Session::join_cop`]): the caller
    /// passes it through the racer's limiter and charges it.
    pub cop_join: bool,
    /// The busting meter emptied after passing 0.5 ([`Session::bust_frame`]):
    /// the caller passes ResistedArrest through the racer's limiter and
    /// calls [`Session::resisted_arrest`].
    pub resisted: bool,
    /// Per host fine handed to [`Session::tick_walks`], in order: whether
    /// the machine took it (a fine while fines are disabled is taken and
    /// charges nothing, [`Pursuit::fine`]).
    pub fines: Vec<Result<(), Refused>>,
    /// The fines of the mode's own walk update the machine refused (the
    /// re-spot's Spotted, the emptied meter's ResistedArrest), with their
    /// walk: the tick goes on without them, as the world loop's per-tick
    /// path only logged them before police-r15 fix0 (police-r15 fix1).
    pub refused: Vec<(f64, Action, Refused)>,
}

impl Frame {
    fn gauge(&mut self, at: f64, gauge: Gauge, previous: f32, current: f32) {
        if current != previous {
            self.carriers
                .push((at, Carrier::Gauge(gauge, current.to_bits())));
        }
    }
}

/// The creation inputs, all host decisions.
#[derive(Clone, Debug)]
pub struct Start<'a> {
    pub rules: Arc<Rules>,
    pub timings: EscapeTimings,
    pub now: f64,
    pub pursued: u16,
    /// The cop whose sighting the client reported (Cops s4 m0).
    pub cop: u16,
    pub chase_flag: bool,
    pub range: HeatRange,
    pub remembered: &'a [(Action, i32)],
    pub active: Option<Activation>,
    /// The racer's illegalactivityplb already exists (created at the
    /// start of its sighting series, `tracker`): the creation sends the mode
    /// and its three plbs only.
    pub plb: bool,
}

/// One pursuit and its ghosts' carriers.
#[derive(Clone, Debug)]
pub struct Session {
    host: Host,
    pursued: u16,
    /// The end row went out; the mode waits for the client's call.
    ending_sent: bool,
    mode_deleted: bool,
    result_sent: bool,
    /// The world loop drives the host frames on its walks
    /// ([`Self::frame_walks`], police-r15): the join, chase and bust frames
    /// then run the machine's clock only, not another host frame.
    on_walks: bool,
    /// The busted sequence exists.
    sequence: bool,
    /// While surrender is available (field 10), whether the prompt is shown (field 9).
    surrender_prompt: Option<bool>,
    /// When the busted sequence's Stop went out (the end row then waits
    /// for the client's completion).
    stopped: Option<f64>,
    /// The cops on the mode's CopMap (field 50), the pursued left out.
    chasing: BTreeSet<u16>,
    /// The CopMap a cooldown hid, which its re-spot restores (TRACED,
    /// [`Output::CooldownAborted`] in [`Self::mapped`]): the cooldown
    /// state's participants. A cop joining during the cooldown enters it
    /// ([`Self::join_cop`]); a cop the session retires meanwhile leaves it
    /// ([`Self::remove_cop`]).
    hidden_map: BTreeSet<u16>,
    /// The ChaseInterface drop-off over [`Self::chasing`].
    chase: Chase,
    closest_cop_distance: f32,
    far_cops: u32,
    /// The cops the ChaseInterface dropped in this pursuit: their later
    /// visibility reports are ignored and their sightings join nothing.
    left: BTreeSet<u16>,
    /// Most recent cooldown reading from the state manager.
    cooldown_progress: f32,
    /// The busting meter over the chasing cops.
    meter: Meter,
    /// Every participant in one of the mode's state lists ([`List`]) and
    /// the list it is in: the pursued and the cops the mode took.
    lists: BTreeMap<u16, List>,
    /// Field 14's value as last sent ([`Carrier::ChaseCount`]).
    chase_count: u8,
    /// What the mode's update reads on each walk of a walk-driven tick
    /// beyond the escape and cooldown inputs ([`Self::set_walk_inputs`]).
    walk_inputs: WalkInputs,
    /// The state sets' key order of the participants, when given
    /// ([`Self::set_walk_order`]): the place of each participant's object
    /// pointer among the others'.
    walk_order: BTreeMap<u16, usize>,
    /// The CopAudioInterface's previous siren input (constructor 0x1445f9200
    /// starts `+0x1b0` at 1); the input is Not(mode field 12), field 12
    /// being [`ModeCreation::chase_active`] ([`Self::audio_tick`]).
    audio_input: bool,
    /// Persistent siren switches owed to the cops' cars, in order: `(cop,
    /// on)` ([`Self::take_siren_switches`]).
    siren_switches: Vec<(u16, bool)>,
}

/// The tick's inputs of the mode's per-walk updates other than the escape
/// update's (police-r15 fix0): the surrender prompt's (`updatePrompt`
/// 0x14466cb40, called with the walk's dt at 0x14466b03b while the mode
/// is not active) and the busting meter's (0x14466be90 and 0x14466bb10,
/// called at 0x14466b143/0x14466b151 while it is active). Both come from
/// the world loop's tick (the racer's focus and the stand-in cops' poses),
/// the same on every walk of the tick.
#[derive(Clone, Debug, Default)]
pub struct WalkInputs {
    /// The racer's speed in mph (None: no motion known) and the prompt's
    /// content.
    pub prompt: Option<(Option<f32>, nfs_content::pursuit::Prompt)>,
    /// The racer's speed (m/s), the cops as the meter sees them and the
    /// racer's bank balance for a bust.
    pub bust: Option<(f32, Vec<bust::Cop>, i64)>,
}

/// The racer's one limiter (0x1446305c0) as the walk-driven tick asks it:
/// whether a fine the mode's own update reports at a walk's time passes
/// (the re-spot's Spotted, 0x14466d4b6; the emptied meter's
/// ResistedArrest, 0x14466bd8a).
pub type Limiter<'a> = &'a mut dyn FnMut(f64, Action) -> bool;
/// The host fines of a walk-driven tick still to decide (time, action and
/// the limiter's amount), in time order.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WalkFine {
    pub at: f64,
    pub action: Action,
    pub passed: i32,
    pub pass: UpdatePass,
}

type Fines<'a> = &'a [WalkFine];

/// The mode raises an offence through the same racer tracker as reports
/// from the road or the client. Remembered fines bypass this path.
fn mode_fines<'a>(
    at: f64,
    limiter: &'a mut Option<Limiter<'_>>,
) -> impl FnMut(&mut Pursuit, Action, &mut Vec<Output>) -> Result<(), Refused> + 'a {
    move |pursuit, action, outputs| {
        if let Some(admit) = limiter {
            if admit(at, action) {
                pursuit.charge_and_publish(action, 0, outputs)?;
            }
            Ok(())
        } else {
            super::standalone_mode_fine(pursuit, action, outputs)
        }
    }
}

impl Session {
    /// Create the pursuit: the creation carriers (and, for a mode created
    /// active, the activation's).
    pub fn start(start: Start<'_>) -> Result<(Self, Vec<(f64, Carrier)>), Refused> {
        let heat = match start.active {
            Some(cause) => super::CreationHeat::AfterUpdate(Some(cause)),
            None => super::CreationHeat::BeforeUpdate,
        };
        let (pursuit, outputs) =
            Pursuit::create_with_heat(start.rules, start.now, start.range, start.remembered, heat)?;
        let mut host = Host::new(pursuit, start.timings)?;
        // The creation cop is in the TargetVisibility map from the mode's
        // creation (field 53, module docs).
        host.list(start.cop)?;
        let mut session = Self {
            host,
            pursued: start.pursued,
            ending_sent: false,
            mode_deleted: false,
            result_sent: false,
            on_walks: false,
            sequence: false,
            surrender_prompt: Some(false),
            stopped: None,
            chasing: BTreeSet::from([start.cop]),
            hidden_map: BTreeSet::new(),
            chase: Chase::default(),
            closest_cop_distance: 0.,
            far_cops: 0,
            left: BTreeSet::new(),
            cooldown_progress: 0.0,
            meter: Meter::default(),
            // The creation's field 1 names the cop and the pursued in the
            // escape state (drag ep2 row 41422 `[2257, 401]`).
            lists: BTreeMap::from([(start.cop, List::Escape), (start.pursued, List::Escape)]),
            chase_count: 1,
            walk_inputs: WalkInputs::default(),
            walk_order: BTreeMap::new(),
            audio_input: true,
            siren_switches: Vec::new(),
        };
        let mut carriers = Vec::new();
        for output in outputs {
            match output {
                Output::Created(snapshot) => {
                    if !start.plb {
                        carriers.push(Carrier::Create(Ghost::IllegalActivity));
                    }
                    let chase_active = session.pursuit().activated().is_some();
                    carriers.push(Carrier::CreateMode(ModeCreation {
                        far_cops: 0,
                        pursued: start.pursued,
                        cop: start.cop,
                        chase_flag: start.chase_flag,
                        prompt_shown: false,
                        surrender_available: !chase_active,
                        chase_active,
                        snapshot,
                    }));
                    carriers.extend(
                        [Ghost::RoadblockCollision, Ghost::Stats, Ghost::Vfx].map(Carrier::Create),
                    );
                    // Entity 1 `[3]` twice, before the activation's events.
                    // That this is the escape state taking the pursued and
                    // the creation cop into its list, one `[3]` each, is
                    // INFERRED from the module docs (one `[3]` per join);
                    // the client's receiver of entity 1 event 3 is NOT
                    // TRACED (`specs/proposals/escape-state-events-at-a-pursuits-creation.md`).
                    // OBSERVED, 11 of 11 official creations of mro-easy,
                    // E1026 and E994 run 02 (`r33/cops/modefires-*.txt`;
                    // 24 of 24 with manu, e1285 and spike-circuit in the
                    // round 33 review): two `[3]` and no
                    // other event on the mode before them, 0.096 to 1.099 s
                    // after the creation (mro-easy 2517 +0.296, 2926 +0.099,
                    // 5418 +0.800, 6892 +0.101, 7108 +0.197, 7315 +0.098;
                    // E1026 985 +0.200, 1692 +1.099, 2386 +0.201, 3059
                    // +0.998; E994 2149 +0.096); where the mode is created
                    // active they lead the activation's row (`[3]`, `[3]`,
                    // entity 2 `[36]`, `[60, 61, 63, 64]`: 6 of 6). Here in
                    // the creation's frame (officially a later row,
                    // DIVERGENCE; what times the row is not traced). The
                    // activation's events are not always in that frame:
                    // where ours come later (story case
                    // won-time-trial-020-nar, modes 427 and 474: 0.15 to
                    // 0.2 s later, another row), ours splits the two `[3]`
                    // from the activation's row they officially share
                    // (DIVERGENCE, open).
                    carriers.extend((0..2).map(|_| Carrier::Logic {
                        ghost: Ghost::Mode,
                        entity: 1,
                        events: vec![3],
                    }));
                }
                other => session.map(start.now, other, &mut carriers, &mut Frame::default(), true),
            }
        }
        Ok((
            session,
            carriers.into_iter().map(|c| (start.now, c)).collect(),
        ))
    }

    pub fn host(&self) -> &Host {
        &self.host
    }
    /// The server deleted `participant`'s object: a spotter naming it reads
    /// null from now on ([`Host::participant_deleted`]). Whether it was
    /// the spotter.
    pub fn participant_deleted(&mut self, participant: u16) -> bool {
        self.host.participant_deleted(participant)
    }
    /// The mode's entities start at `at` ([`Host::start_late`]).
    pub fn start_late(&mut self, at: f64) {
        self.host.start_late(at);
    }
    /// The re-spot's geometry for the next frames ([`Host::set_geometry`]).
    pub fn set_spot_geometry(&mut self, racer_speed: f32, distances: BTreeMap<u16, f32>) {
        self.host.set_geometry(racer_speed, distances);
    }
    /// The cops upside down in this frame ([`Host::set_upside_down`]) and
    /// the racer's distance to the nearest blocking roadblock
    /// ([`Host::set_roadblock_distance`]).
    pub fn set_lost_sight_inputs(&mut self, upside_down: BTreeSet<u16>, roadblock: Option<f32>) {
        self.host.set_upside_down(upside_down);
        self.host.set_roadblock_distance(roadblock);
    }
    pub(crate) fn set_racer_crashed(&mut self, crashed: bool) {
        self.host.set_racer_crashed(crashed);
    }
    pub(crate) fn set_scene_lost_sight_inputs(
        &mut self,
        crashes: &super::host::CrashDetector,
        roadblock: Option<f32>,
    ) {
        self.host.set_scene_crashes(crashes);
        self.host.set_roadblock_distance(roadblock);
    }

    pub fn pursuit(&self) -> &Pursuit {
        self.host.pursuit()
    }
    /// The root releases the racer in the end row, before the client acknowledges deletion.
    pub fn holds_racer(&self) -> bool {
        !self.ending_sent && !self.mode_deleted
    }

    /// The mode is deleted: the session has nothing more to send.
    pub fn finished(&self) -> bool {
        self.mode_deleted
    }

    fn close_surrender_prompt(&mut self, out: &mut Vec<Carrier>) {
        if let Some(shown) = self.surrender_prompt.take() {
            if shown {
                out.push(Carrier::Bool {
                    field: 9,
                    value: false,
                });
            }
            out.push(Carrier::Bool {
                field: 10,
                value: false,
            });
        }
    }

    /// Map one machine output; `creating` for the outputs of the creation.
    fn map(
        &mut self,
        at: f64,
        output: Output,
        out: &mut Vec<Carrier>,
        frame: &mut Frame,
        creating: bool,
    ) {
        let logic = |ghost, entity, events: &[u32]| Carrier::Logic {
            ghost,
            entity,
            events: events.to_vec(),
        };
        match output {
            // Only Session::start creates.
            Output::Created(_) => {}
            // updatePrompt's `+0x318 = 1` (TRACED 0x14466cb40): field 9
            // true (drag ep2 825.383 row 41518).
            Output::PromptShown => {
                self.surrender_prompt = Some(true);
                out.push(Carrier::Bool {
                    field: 9,
                    value: true,
                });
            }
            Output::Activated => {
                out.push(logic(Ghost::Mode, 2, &[36]));
                if creating {
                    self.surrender_prompt = None;
                } else {
                    self.close_surrender_prompt(out);
                    out.push(Carrier::Bool {
                        field: 12,
                        value: true,
                    });
                }
                out.push(logic(Ghost::Mode, 1, &[60, 61, 63, 64]));
            }
            Output::Heat(heat) => out.push(Carrier::Heat(u8::try_from(heat).unwrap_or(u8::MAX))),
            Output::Fine { action, amount } => out.push(Carrier::Fine {
                action: action as u8,
                amount: u32::try_from(amount).unwrap_or(0),
            }),
            Output::CooldownStarted { seconds } => {
                // The cooldown hides the CopMap (field 50 empty) and the
                // re-spot shows it again ([`Output::CooldownAborted`]).
                // TRACED: the escape state's update starts the cooldown
                // with 0x14466b00f -> 0x14465d440, which walks the escape
                // state's participant list `+0x1d0` (the CopMap) and
                // sends each participant out on event 0xe9a0568e (the
                // escape prefab's output event -375368050), the racer
                // with the extra event 0xfe73a620; list changes during
                // the walk are queued (`+0x280`) and applied after it
                // (0x14402c090).
                self.hidden_map = std::mem::take(&mut self.chasing);
                out.extend([
                    logic(Ghost::Stats, 1, &[8]),
                    logic(Ghost::Mode, 1, &[47, 48, 50]),
                    Carrier::CopMap(Vec::new()),
                ]);
                // The walk's list calls (module docs): every escape
                // participant leaves the escape list for the cooldown's;
                // the pursued's entry starts the cooldown timer with the
                // cooldown's length (drag ep2 row 44062: `1 m1`, `18 m0`,
                // selector 20 method 0 `(12371.866, 10.0)`).
                self.walk(List::Escape, List::Cooldown, seconds, out);
            }
            Output::CooldownTimerRestarted { remaining } => {
                out.push(Carrier::Timer(Some(remaining.to_bits())));
            }
            Output::CooldownAborted => {
                // TRACED (police-r14 fix0): the cooldown update's re-spot
                // (`[state+0x343]` set, 0x14466d3fd) fires the Spotted
                // fine (0x1446305c0, action 2) and calls 0x14465d370 at
                // 0x14466d4c1, which walks the cooldown state's own
                // participant list `+0x1d0` and sends every participant
                // on event 0xeafec20f (the cooldown prefab's output event
                // -352402929): the re-spot's CopMap is the cooldown state's
                // participants, never a cop merely seeing the racer then.
                // How that list is filled, OBSERVED in the replicated list
                // calls (RpcReferences selector 1 = the escape state's
                // list, 18 = the cooldown state's; police-r14 fix1): at the
                // cooldown start every escape participant moves (`1 m1`,
                // `18 m0`, drag ep4 row 116853); a cop that joins during the
                // cooldown goes into the escape list and on into the
                // cooldown's in its row (`1 m0`, `1 m1`, `18 m0`: Manu row
                // 40983 cop 671, medium-long rows 22060, 114776, 139095,
                // 140386) and is on the re-spot's map (Manu row 41024
                // `[355, 671]`); a cop dropped during it leaves (`18 m1`,
                // Manu row 40983 cop 15, not on that map). At the re-spot
                // every member moves back (`18 m1`, `1 m0`) and the escape
                // state's `[3]` follows once per member (20 official
                // re-spots; in the 14 whose list calls the decode has, the
                // count equals the adds; in the re-spot's row or the next:
                // here in its row). Every official
                // re-spot's CopMap is the one its cooldown hid, 10 of 10 in
                // the sight fixtures (no join or drop in those cooldowns);
                // drag ep4 +824.102 has 1632 on it ([401, 1947, 1632])
                // though last reported lost (method 3 at +818.469).
                self.chasing = std::mem::take(&mut self.hidden_map);
                let map = self.cop_map();
                let members = map.len();
                out.extend([
                    logic(Ghost::Stats, 1, &[10]),
                    logic(Ghost::Mode, 1, &[54, 56, 57]),
                    logic(Ghost::Mode, 4, &[8]),
                    Carrier::CopMap(map),
                ]);
                // Every cooldown participant back to the escape list, the
                // timer stopped at the pursued's exit (drag ep2 row 44156:
                // `18 m1`, selector 20 method 1, `1 m0`).
                self.walk(List::Cooldown, List::Escape, 0.0, out);
                out.extend((0..members).map(|_| logic(Ghost::Mode, 1, &[3])));
            }
            Output::Ended(outcome) => {
                out.push(logic(Ghost::Mode, 5, &[outcome as u32]));
                // The outcome state takes every participant of the state
                // it ends: evaded from the cooldown (drag ep2 row 50340:
                // `18 m1`, selector 20 method 1, `21 m0`), busted and
                // surrendered from the escape state (MRO row 30927 `1 m1`,
                // `15 m0`; E1026 row 15443 `1 m1`, `29 m0`).
                match outcome {
                    Outcome::Evaded => self.walk(List::Cooldown, List::Evaded, 0.0, out),
                    Outcome::Busted => self.walk(List::Escape, List::Busted, 0.0, out),
                    Outcome::Surrendered => self.walk(List::Escape, List::Surrendered, 0.0, out),
                }
                if outcome == Outcome::Surrendered {
                    // The surrender closes the prompt (field 9 false, as
                    // at an activation after it) and hides the CopMap with
                    // field 10 false (E1026 row 15443 and drag row 39829:
                    // `CopMap []`, 9 false, 10 false; lane-wire).
                    self.close_surrender_prompt(out);
                    out.push(Carrier::CopMap(Vec::new()));
                }
                if outcome == Outcome::Busted {
                    out.push(logic(Ghost::Mode, 2, &[22]));
                    out.push(Carrier::CopMap(Vec::new()));
                    // The busted state's input lock (EBX
                    // bustedgamemodestateprefab #7 ParticipantLogicSpawner;
                    // MRO row 30927 ghost 3091, drag ep3 row 65648 ghost
                    // 5257, both in the code-1 row), deleted with the
                    // sequence at the end row (MRO 31569, drag 66269).
                    out.push(Carrier::Create(Ghost::Lock));
                }
                self.chasing.clear();
                self.hidden_map.clear();
                out.push(Carrier::Delete(Ghost::RoadblockCollision));
                if !self.result_sent {
                    self.result_sent = true;
                    frame.result = self.host.pursuit().result();
                }
            }
            Output::ResultTag { words, tag } => {
                if self.sequence {
                    out.push(Carrier::ResultTag { words, tag });
                } else {
                    self.sequence = true;
                    out.push(Carrier::CreateSequence { words, tag });
                }
            }
            Output::Withdrawal(amount) => frame.withdrawal = Some(amount),
            // The busted end (police-r10 decision 6): the result controller
            // stops the sequence at the end of the fine phase (EBX
            // bustedtestsequence #20 PursuitResultController TimeInSummary
            // 6.0, TimeInFine 6.0; its event 2088749093 -> #1
            // ParticipantStateSequence.Stop, server-targeted): the Stop goes
            // with tag 4 (MRO +11.999 row 31558; drag ep3 +0.202 s later,
            // host frame timing untraced). The end row waits for the
            // client's completion (MRO +12.041, drag +12.214; deletion of
            // the sequence and the plb +12.198 / +12.302): the manager reaps
            // a sequence at its end state (0x1445db890, TRACED); that the
            // client's completion moves it there is INFERRED (2/2).
            Output::Deleted if self.sequence => {
                if self.stopped.is_none() {
                    self.stopped = Some(at);
                    out.push(Carrier::StopSequence);
                    // The busted cops leave with the Stop, the pursued at
                    // the end row (MRO row 31558: field 14 `0`, `15 m1`,
                    // `14 m0`, `0 m3`, `46 m1` for 1694; drag ep3 rows
                    // 66264/66279).
                    let cops: Vec<u16> = self
                        .lists
                        .iter()
                        .filter(|&(&p, &l)| p != self.pursued && l == List::Busted)
                        .map(|(&p, _)| p)
                        .collect();
                    for cop in cops {
                        self.leave(cop, false, out);
                    }
                    self.count_cops(out);
                }
            }
            Output::Deleted => self.end_row(out),
        }
    }
    /// The end row: Chase 0, TargetVisibility absent, the plb deleted (and
    /// the busted sequence); the mode then waits for the client's call.
    fn end_row(&mut self, out: &mut Vec<Carrier>) {
        self.ending_sent = true;
        out.extend([
            Carrier::Chase {
                value: 0,
                participant: 0,
                flag: false,
            },
            Carrier::TargetVisibility {
                participant: 0,
                references: None,
            },
            Carrier::Delete(Ghost::IllegalActivity),
        ]);
        // Official deletion order: the plb, the racer's halt goal (the
        // caller's), the lock, the sequence (MRO row 31569 `[2921, 3090,
        // 3091, 3092]`; drag ep3 row 66269 `[4594, 4603, 5257, 5258,
        // 5259]`).
        if self.busted() {
            out.push(Carrier::Delete(Ghost::Lock));
        }
        if self.sequence {
            out.push(Carrier::Delete(Ghost::BustedSequence));
        }
        // Every participant leaves the outcome state for the final one and
        // the mode: each cop also leaves the TargetVisibility map and the
        // final list; the pursued stays in the final list; then
        // GameModeRoot method 1 (medium-long row 25508: `21 m1`, `14 m0`,
        // `0 m3`, `46 m1` per cop, `21 m1`, `14 m0` for the pursued, `0
        // m1`; MRO rows 28206/28212, the cop's `14 m1` one frame later).
        let cops: Vec<u16> = self
            .lists
            .iter()
            .filter(|&(&p, &l)| p != self.pursued && l != List::Final)
            .map(|(&p, _)| p)
            .collect();
        for cop in cops {
            self.leave(cop, true, out);
        }
        if let Some(list) = self.lists.get(&self.pursued).copied()
            && list != List::Final
        {
            out.extend([
                Carrier::List {
                    list,
                    add: false,
                    participant: self.pursued,
                },
                Carrier::List {
                    list: List::Final,
                    add: true,
                    participant: self.pursued,
                },
                Carrier::Root {
                    method: ROOT_REMOVE,
                    participant: Some(self.pursued),
                },
            ]);
            self.lists.insert(self.pursued, List::Final);
        }
        // The root first announces shutdown, then end when its participant
        // set is empty. The driver was its final member above. The native
        // ShuttingDown callback sends GameModeEntity::end (0x144061140).
        for method in [ROOT_END, ROOT_RELEASE] {
            out.push(Carrier::Root {
                method,
                participant: None,
            });
        }
        // The end row's Chase `{0, 0, false}` carries the count.
        self.chase_count = 0;
        if self.set_far_cops(0).is_some() {
            out.push(Carrier::Gauge(Gauge::FarCops, 0));
        }
    }

    /// Move every participant of the `from` list to `to`: one removal and
    /// one add per participant, as the state's walk over its participant
    /// set sends them (TRACED: 0x14465d440 and 0x14465d370 walk an rb-tree
    /// set whose key is the participant object's pointer, `cmp [node +
    /// 0x20], r8; jb` in its find 0x14402a550, so the official order is the
    /// host's heap order, which no capture holds). The walk goes in the
    /// set's key order: the given pointer order ([`Self::set_walk_order`],
    /// RECORDED INPUT fitted from an official episode's walks, in the
    /// fixture test), else CONSTRUCTED ascending participant ID; a
    /// participant the given order lacks goes after those it has. The
    /// pursued entering the cooldown list
    /// starts the cooldown timer (`length`) and leaving it stops it, each
    /// right after the pursued's own call (OBSERVED in every walk of the
    /// six official timelines; the cooldown prefab's SyncedTimer #15).
    fn walk(&mut self, from: List, to: List, length: f32, out: &mut Vec<Carrier>) {
        let mut members: Vec<u16> = self
            .lists
            .iter()
            .filter(|&(_, &l)| l == from)
            .map(|(&p, _)| p)
            .collect();
        members.sort_by_key(|p| self.state_order(*p));
        for participant in members {
            out.push(Carrier::List {
                list: from,
                add: false,
                participant,
            });
            if participant == self.pursued && from == List::Escape && to == List::Cooldown {
                // Removing the pursued car closes an outstanding pull-over request
                // (escape participant removal, 0x144669614..0x14466966d).
                self.close_surrender_prompt(out);
            }
            if participant == self.pursued && from == List::Cooldown {
                out.push(Carrier::Timer(None));
            }
            out.push(Carrier::List {
                list: to,
                add: true,
                participant,
            });
            if participant == self.pursued && to == List::Cooldown {
                out.push(Carrier::Timer(Some(length.to_bits())));
            }
            self.lists.insert(participant, to);
        }
    }

    /// A cop leaves its state for the final state's list, the mode's
    /// participants and the TargetVisibility map (a ChaseInterface drop,
    /// drag ep4 row 76509: `1 m1`, `14 m0`, `0 m3`, `46 m1`); `gone` when
    /// the participant itself goes, which also takes it out of the final
    /// list (`14 m1`: drag ep4 rows 77792, 144429; Manu rows 13939/13945
    /// for a cop in the cooldown list). A cop already in the final list
    /// only leaves it when gone.
    fn leave(&mut self, cop: u16, gone: bool, out: &mut Vec<Carrier>) {
        match self.lists.get(&cop).copied() {
            None => return,
            Some(List::Final) => {}
            Some(list) => {
                out.extend([
                    Carrier::List {
                        list,
                        add: false,
                        participant: cop,
                    },
                    Carrier::List {
                        list: List::Final,
                        add: true,
                        participant: cop,
                    },
                    Carrier::Root {
                        method: ROOT_REMOVE,
                        participant: Some(cop),
                    },
                    Carrier::Listed {
                        add: false,
                        participant: cop,
                    },
                ]);
                self.lists.insert(cop, List::Final);
                // The mode's removal takes it off the audio interface's
                // list, which switches its siren off (0x144609cd0); the
                // setter sends flag 0 even when it was already off (drag
                // car 2064, 793.784, the row of its pursuit's drop). A
                // participant that is itself going takes its car away and
                // gets no switch (car 2259 deleted at 992.083 without one).
                if !gone {
                    self.siren_switches.push((cop, false));
                }
            }
        }
        if gone {
            out.push(Carrier::List {
                list: List::Final,
                add: false,
                participant: cop,
            });
            self.lists.remove(&cop);
        }
    }

    /// Field 14's value when the number of cops in the mode's states (the
    /// final state's left out) changed: OBSERVED in every value-only Chase
    /// update of the six official timelines (Manu 235.095 `2` with the join
    /// of 40, 239.389 `1` with the drop of 24; MRO 620.948 `0` as the busted
    /// cop leaves; E1026 462.793 `2`), the creation's `1` naming one cop.
    fn count_cops(&mut self, out: &mut Vec<Carrier>) {
        let n = self
            .lists
            .iter()
            .filter(|&(&p, &l)| p != self.pursued && l != List::Final)
            .count();
        let n = u8::try_from(n).unwrap_or(u8::MAX);
        if n != self.chase_count && !self.ending_sent {
            self.chase_count = n;
            out.push(Carrier::ChaseCount(n));
        }
    }

    /// The cops in the mode's state lists, the final state's included.
    pub fn listed_cops(&self) -> BTreeSet<u16> {
        self.lists
            .keys()
            .copied()
            .filter(|&p| p != self.pursued)
            .collect()
    }
    /// The pursuit ended busted (its lock lives until the end row).
    fn busted(&self) -> bool {
        self.host.pursuit().result().map(|r| r.outcome) == Some(Outcome::Busted)
    }
    fn mapped(&mut self, at: f64, outputs: Vec<Output>, frame: &mut Frame) {
        // The pursued participant resets both elapsed and its connected
        // progress property on entry and exit (0x144667349, 0x1446693b7).
        let progress = self.host.pursuit().cooldown_progress();
        frame.gauge(at, Gauge::Cooldown, self.cooldown_progress, progress);
        self.cooldown_progress = progress;
        let mut carriers = Vec::new();
        for output in outputs {
            self.map(at, output, &mut carriers, frame, false);
        }
        frame.carriers.extend(carriers.into_iter().map(|c| (at, c)));
    }

    fn take(
        &mut self,
        at: f64,
        input: ClientInput,
        frame: &mut Frame,
        limiter: &mut Option<Limiter<'_>>,
    ) -> Result<Taken, Refused> {
        if input == ClientInput::SequenceCompleted {
            // The client's completion of the stopped busted sequence: the
            // end row (decision 6). Before the Stop, or a second time,
            // nothing follows. The clock runs to the completion's time
            // first, as for a report (`Host::report`), so a Stop that fell
            // due since the last frame is sent before it is judged
            // (police-r10 fix0 review). DEFENSIVE, not observed: under the
            // INFERRED trigger (the client's completion answers the
            // server's Stop; MRO 42 ms, drag ep3 13 ms) a completion
            // cannot reach the server before the frame that sends the Stop
            // it answers, so no capture shows this case. It covers an
            // input timed past a Stop that no frame has yet sent.
            if !self.mode_deleted {
                let outputs = self.host.advance(at)?;
                self.mapped(at, outputs, frame);
            }
            if self.stopped.is_none() || self.ending_sent {
                return Ok(Taken::Ignored);
            }
            let mut carriers = Vec::new();
            self.end_row(&mut carriers);
            frame.carriers.extend(carriers.into_iter().map(|c| (at, c)));
            return Ok(Taken::Completed);
        }
        let report = match input {
            // A cop the ChaseInterface dropped is out of the TargetVisibility
            // map (the host's method 1), so its later reports change nothing
            // (TRACED, `Effect::NotListed`; drag ep4: 4046 dropped at +36.993
            // reports method 2 at +37.044 and the pursuit still cools down
            // at +390.796).
            ClientInput::Visibility {
                method: 2,
                participant,
            } => Report::CopSees(participant),
            ClientInput::Visibility {
                method: 3,
                participant,
            } => Report::CopLost(participant),
            // The spotter (TRACED 0x144634140): the participant, or the
            // null reference (0) that clears it.
            ClientInput::Visibility {
                method: 4,
                participant,
            } => Report::Spotter((participant != 0).then_some(participant)),
            ClientInput::IllegalActivity { selector: 1 } => Report::Offence(Offence::ObjectSmash),
            ClientInput::IllegalActivity { selector: 4 } => Report::Offence(Offence::CopSmash),
            ClientInput::IllegalActivity { selector: 8 } => {
                Report::Offence(Offence::VehicleCollision)
            }
            // Selector 2 (`Rpc2`) is the near-miss (police-r10 decision 7).
            ClientInput::NearMiss | ClientInput::IllegalActivity { selector: 2 } => {
                Report::Offence(Offence::NearMiss)
            }
            ClientInput::Logic {
                entity: SURRENDER_ENTITY,
                event: SURRENDER_EVENT,
            } => Report::SurrenderRequest,
            ClientInput::ModeRoot { method: 0 } => {
                if !self.ending_sent || self.mode_deleted {
                    return Ok(Taken::Ignored);
                }
                self.mode_deleted = true;
                frame.carriers.extend(
                    [Ghost::Mode, Ghost::Vfx, Ghost::Stats].map(|g| (at, Carrier::Delete(g))),
                );
                return Ok(Taken::Deleted);
            }
            _ => return Err(Refused::Range),
        };
        if self.mode_deleted {
            return Err(Refused::Ended);
        }
        let (outputs, effect) = self
            .host
            .report_now(at, report, &mut mode_fines(at, limiter))?;
        self.mapped(at, outputs, frame);
        Ok(Taken::Report(effect))
    }

    /// One host frame: every client input received since the last frame at
    /// its arrival time, in order, then the clock to `now` (the frame
    /// convention of [`Host`]). Each input is taken on its own; a refused
    /// one (out of order, after `now`, unknown, or a report the rules
    /// refuse) changes nothing. Only a frame before the clock refuses all.
    pub fn frame(&mut self, now: f64, inputs: &[(f64, ClientInput)]) -> Result<Frame, Refused> {
        self.frame_on(now, None, inputs, &[], None)
    }

    /// The tick's inputs of the mode's per-walk prompt and busting-meter
    /// updates ([`WalkInputs`]); kept until replaced.
    pub fn set_walk_inputs(&mut self, inputs: WalkInputs) {
        self.walk_inputs = inputs;
    }

    fn state_order(&self, participant: u16) -> (usize, u16) {
        (
            self.walk_order
                .get(&participant)
                .copied()
                .unwrap_or(usize::MAX),
            participant,
        )
    }

    /// The order of the participants' object pointers, lowest first, that
    /// keys the state sets the mode's walks go over ([`Self::walk`]): data
    /// only the official host's heap held. Fed from a capture (the order
    /// every official milestone walk of an episode fits, research
    /// `pursuit-walks.json`) as RECORDED INPUT; the world loop has none
    /// and walks in ascending ID (CONSTRUCTED).
    pub fn set_walk_order(&mut self, order: &[u16]) {
        self.walk_order = order.iter().enumerate().map(|(n, &p)| (p, n)).collect();
    }

    /// One tick of the world loop on the host's update walks with the host
    /// fines raised on them (police-r15 fix0): as [`Self::frame_walks`],
    /// and each fine in `fines` (its time, action and the limiter's
    /// `passed` amount, [`Pursuit::fine`]) is decided at its time, after
    /// the client inputs up to it; so a
    /// fine raised on a walk before the one the cooldown starts on is
    /// charged, and one raised in the cooldown before the walk that
    /// re-spots is not. On the same walk the escape and cooldown modes run
    /// in PreSim, before the PostSim road and hooning queries and delays
    /// (the two passes of 0x14391dd40, see [`Host::walk`]). On each walk, after
    /// the escape and cooldown updates ([`Host::walk`]): a re-spot's
    /// Spotted fine through `limiter`, then, while not active, the
    /// surrender prompt and, while active, the busting meter with its
    /// ResistedArrest through `limiter` ([`WalkInputs`]; TRACED, the order
    /// of 0x14466af70: escape 0x14466afe4, cooldown start 0x14466b00f, then
    /// `updatePrompt` 0x14466b03b or the meter 0x14466b151). The cooldown
    /// manager precedes the escape manager in PreSim ([`Self::walk_mode`]).
    pub fn tick_walks(
        &mut self,
        now: f64,
        walks: &[f64],
        inputs: &[(f64, ClientInput)],
        fines: &[(f64, Action, i32)],
        limiter: Limiter<'_>,
    ) -> Result<Frame, Refused> {
        let fines: Vec<_> = fines
            .iter()
            .map(|&(at, action, passed)| WalkFine {
                at,
                action,
                passed,
                pass: match action {
                    Action::Speeding
                    | Action::ExcessiveSpeeding
                    | Action::ObeyingSpeedLimit
                    | Action::Hooning
                    | Action::Racing => UpdatePass::PostSim,
                    _ => UpdatePass::PreSim,
                },
            })
            .collect();
        self.tick_walks_in_passes(now, walks, inputs, &fines, limiter)
    }

    /// The world loop supplies the producing update's pass. Wrong-way driving
    /// can originate in the PostSim road query or the PreSim repeat stopwatch.
    pub(crate) fn tick_walks_in_passes(
        &mut self,
        now: f64,
        walks: &[f64],
        inputs: &[(f64, ClientInput)],
        fines: Fines<'_>,
        limiter: Limiter<'_>,
    ) -> Result<Frame, Refused> {
        if walks.iter().any(|w| !w.is_finite() || *w > now)
            || !walks.is_sorted()
            || fines.iter().any(|f| !f.at.is_finite() || f.at > now)
            || !fines.is_sorted_by(|a, b| a.at <= b.at)
        {
            return Err(Refused::Time);
        }
        self.on_walks = true;
        self.frame_on(now, Some(walks), inputs, fines, Some(limiter))
    }

    /// One tick of the world loop on the host's update walks (police-r15,
    /// [`Host::walk`]): each input at its arrival time, and before it every
    /// walk earlier than it (an input arriving by a walk is read on that
    /// walk, as the tracker's, lane-frame); then the walks left up to
    /// `now`, then the machine's clock to `now` ([`Host::clock`]). `walks`
    /// ascending, none after `now`.
    pub fn frame_walks(
        &mut self,
        now: f64,
        walks: &[f64],
        inputs: &[(f64, ClientInput)],
    ) -> Result<Frame, Refused> {
        if walks.iter().any(|w| !w.is_finite() || *w > now) || !walks.is_sorted() {
            return Err(Refused::Time);
        }
        self.on_walks = true;
        self.frame_on(now, Some(walks), inputs, &[], None)
    }

    /// The world loop drives this session's host frames on its walks
    /// ([`Self::frame_walks`]) from now on.
    pub fn drive_on_walks(&mut self) {
        self.on_walks = true;
    }

    /// The frame the join, chase and bust frames run first: the clock
    /// alone on the walks ([`Self::on_walks`]), else a host frame.
    fn own_frame(&mut self, now: f64) -> Result<Frame, Refused> {
        if self.on_walks {
            self.frame_on(now, Some(&[]), &[], &[], None)
        } else {
            self.frame(now, &[])
        }
    }

    /// The host's walks before `until` not yet run, each a host frame:
    /// the escape and cooldown updates ([`Host::walk`]), then the rest of
    /// the mode's update ([`Self::walk_mode`]): with a `limiter` (the
    /// walk-driven tick, [`Self::tick_walks`]) a re-spot's Spotted fine,
    /// and the prompt or the busting meter on their [`WalkInputs`].
    fn run_walks(
        &mut self,
        walks: &mut std::iter::Peekable<std::slice::Iter<'_, f64>>,
        until: f64,
        inclusive: bool,
        frame: &mut Frame,
        limiter: &mut Option<Limiter<'_>>,
    ) -> Result<(), Refused> {
        while let Some(&&w) = walks.peek() {
            if w > until || (!inclusive && w >= until) {
                break;
            }
            walks.next();
            if self.mode_deleted || w < self.host.pursuit().now {
                continue;
            }
            self.host.set_chasing(&self.chasing);
            let outputs = {
                let mut charge = mode_fines(w, limiter);
                self.host
                    .walk_with_mode_fines(w, &mut |pursuit, action, outputs| match charge(
                        pursuit, action, outputs,
                    ) {
                        Err(refused) if action == Action::Spotted => {
                            frame.refused.push((w, action, refused));
                            Ok(())
                        }
                        result => result,
                    })?
            };
            self.mapped(w, outputs, frame);
            self.walk_mode(w, frame, limiter)?;
        }
        Ok(())
    }

    /// The rest of the mode's update on the walk at `at` (police-r15
    /// fix0), after [`Host::walk`] and the re-spot's Spotted fine (the
    /// cooldown update enables the tracker at 0x14466d40a and reports
    /// Spotted, 2, at 0x14466d4b6 through the racer's one limiter
    /// 0x1446305c0; every official re-spot carries one, 6 of 6, police-r10),
    /// then the mode's state branch of 0x14466af70 (`+0x37c`, 0x14466b014):
    /// not active, `updatePrompt` with the walk's dt (0x14466b03b; the
    /// prompt clock accumulates the walk's delta in single precision);
    /// active, the busting membership and meter with the walk's dt
    /// (0x14466b143, 0x14466b151, [`Meter::walk`]), its `[16]`/`[17]`, the
    /// ResistedArrest of an emptied meter through the limiter and the bust.
    /// Outside active the meter resets ([`Self::bust_frame`]).
    ///
    /// Both mode managers register in PreSim at priority 200000. At equal
    /// priority the dispatcher sorts by unsigned name hash (0x1437ae498,
    /// 0x1437ab9f1..0x1437aba03) and calls each updater in ascending
    /// order (0x1437b249d..0x1437b24c6). HeatEscalation (0x066da7e6)
    /// precedes cooldown (0x785921dc), then escape (0x8127afa0).
    /// Thus a re-spot and its fine precede the escape state's prompt or
    /// busting meter. The escape update checks for cooldown before the
    /// prompt or meter (0x14466afe4, 0x14466b00f, 0x14466b014).
    ///
    /// Not modelled here, also in 0x14466af70 (police-r15 fix1, review
    /// ungrounded 2; r2 on the e1280 image): in state 2 the walk over the
    /// `+0x1d0` set firing 0x3837d22b and 0xac531004 per participant, and
    /// last on every walk 0x14466ca60 with the dt: a countdown at `+0x350`
    /// that, at or below 0 and while the int behind the `+0x328` property
    /// (key 0x142f696a8) is at most the data's `+0x84`, fires 0x6FA4E2D3 in
    /// states 0-1 or 0x88E136DF in state 4 (0x144664050) and reloads from
    /// the mode's random stream at `+0x36c` (0x1434000f0, uniform in the
    /// data's `[+0x74, +0x78]`, or `[+0x7c, +0x80]` in state 4; the same
    /// reload where `+0x338` is set, 0x144667694-0x144667726). INFERRED (the
    /// two events are not resolved): the loudhailer timer, NOT MODELLED with
    /// the loudhailer RPCs (module docs).
    fn walk_mode(
        &mut self,
        at: f64,
        frame: &mut Frame,
        limiter: &mut Option<Limiter<'_>>,
    ) -> Result<(), Refused> {
        if self.mode_deleted || self.finished() {
            return Ok(());
        }
        if self.state() != State::Active {
            self.meter = Meter::default();
            if let Some((mph, prompt)) = self.walk_inputs.prompt
                && self.state() == State::Spotted
            {
                let shown = self.decide(at, |p, now| {
                    p.prompt_now(
                        now,
                        p.prompt_clock + super::tracker::WALK_SECONDS,
                        mph,
                        &prompt,
                        &mut mode_fines(now, limiter),
                    )
                })?;
                merge(frame, shown);
            }
            return Ok(());
        }
        let Some((speed, cops, balance)) = self.walk_inputs.bust.clone() else {
            return Ok(());
        };
        self.advance_arrest(at, speed, &cops, balance, frame, limiter)
    }

    fn advance_arrest(
        &mut self,
        at: f64,
        speed: f32,
        cops: &[bust::Cop],
        balance: i64,
        frame: &mut Frame,
        limiter: &mut Option<Limiter<'_>>,
    ) -> Result<(), Refused> {
        let chasing: Vec<bust::Cop> = cops
            .iter()
            .filter(|c| self.chasing.contains(&c.id))
            .copied()
            .collect();
        let logic = |events: &[u32]| Carrier::Logic {
            ghost: Ghost::Mode,
            entity: 1,
            events: events.to_vec(),
        };
        let previous = self.meter.value();
        let events = if self.on_walks {
            self.meter
                .walk(at, super::tracker::WALK_SECONDS, speed, &chasing)
        } else {
            self.meter.frame(at, speed, &chasing)
        };
        frame.gauge(at, Gauge::Arrest, previous, self.meter.value());
        // The membership update signals the first officer before the meter advances.
        if events.contains(&bust::Event::Started) {
            frame.carriers.push((at, logic(&[16])));
        }
        self.arrest_announcements(
            at,
            previous,
            &chasing,
            events.contains(&bust::Event::Busted),
            frame,
        );
        for event in events {
            match event {
                bust::Event::Started => (),
                bust::Event::Ended { resisted } => {
                    frame.carriers.push((at, logic(&[17])));
                    // Without a limiter ([`Self::frame_walks`]) the caller
                    // takes it from [`Frame::resisted`].
                    match limiter.as_mut() {
                        Some(limiter) if resisted => {
                            let passed = limiter(at, Action::ResistedArrest);
                            match self.resisted_arrest(at, passed) {
                                Ok(fine) => merge(frame, fine),
                                Err(refused) => {
                                    frame.refused.push((at, Action::ResistedArrest, refused));
                                }
                            }
                        }
                        _ => frame.resisted |= resisted,
                    }
                }
                bust::Event::Busted => {
                    let outputs = self.host.pursuit_mut().busted(at, balance.max(0))?;
                    self.mapped(at, outputs, frame);
                }
            }
        }
        Ok(())
    }

    /// Both arrest events select the closest car on the escape-state list.
    /// The native handler preserves the first member on equal squared distance
    /// and includes crashed cars (0x144664050, 0x14465dae0).
    fn arrest_announcements(
        &self,
        at: f64,
        previous: f32,
        cops: &[bust::Cop],
        busted: bool,
        frame: &mut Frame,
    ) {
        let threshold = self.host.loudhailer_busting_threshold();
        let warning = previous <= threshold && self.meter.value() > threshold;
        if !warning && !busted {
            return;
        }
        let Some(officer) = cops
            .iter()
            .filter(|c| c.distance_squared < f32::MAX)
            .min_by(|a, b| {
                a.distance_squared
                    .total_cmp(&b.distance_squared)
                    .then_with(|| self.state_order(a.id).cmp(&self.state_order(b.id)))
            })
            .map(|c| c.id)
        else {
            return;
        };
        // 0x14466bcf0 precedes the full-meter event (0x14466bdc3), even
        // when a single frame crosses both thresholds.
        for (send, line) in [(warning, ArrestLine::Warning), (busted, ArrestLine::Busted)] {
            if send {
                frame
                    .carriers
                    .push((at, Carrier::ArrestAnnouncement { line, officer }));
            }
        }
    }

    /// The host fines of a walk-driven tick up to `until` (all with
    /// `None`), each after the walks before it ([`Self::tick_walks`]).
    fn decide_fines(
        &mut self,
        until: Option<f64>,
        fines: &mut Fines<'_>,
        walks: &mut Option<std::iter::Peekable<std::slice::Iter<'_, f64>>>,
        frame: &mut Frame,
        limiter: &mut Option<Limiter<'_>>,
    ) -> Result<(), Refused> {
        while let Some(fine) = fines.first().filter(|f| until.is_none_or(|u| f.at < u)) {
            let t = fine.at;
            let (same_time, later) = fines.split_at(fines.partition_point(|f| f.at == t));
            *fines = later;
            let start = frame.fines.len();
            frame.fines.resize(start + same_time.len(), Ok(()));
            for pass in [UpdatePass::PreSim, UpdatePass::PostSim] {
                if let Some(walks) = walks.as_mut() {
                    self.run_walks(walks, t, pass == UpdatePass::PostSim, frame, limiter)?;
                }
                for (i, fine) in same_time.iter().enumerate() {
                    if fine.pass == pass {
                        frame.fines[start + i] = if t < self.host.pursuit().now {
                            Err(Refused::Time)
                        } else {
                            self.decide(t, |q, now| {
                                q.fine_now(
                                    now,
                                    fine.action,
                                    fine.passed,
                                    &mut mode_fines(now, limiter),
                                )
                            })
                            .map(|fine| merge(frame, fine))
                        };
                    }
                }
            }
        }
        Ok(())
    }

    fn frame_on(
        &mut self,
        now: f64,
        walks: Option<&[f64]>,
        inputs: &[(f64, ClientInput)],
        fines: Fines<'_>,
        mut limiter: Option<Limiter<'_>>,
    ) -> Result<Frame, Refused> {
        if !now.is_finite() || now < self.host.pursuit().now {
            return Err(Refused::Time);
        }
        let mut frame = Frame::default();
        let mut walks = walks.map(|w| w.iter().peekable());
        let mut fines = fines;
        for &(at, input) in inputs {
            // A host fine at an input's time goes after it (the host reads
            // the network before the walk that raised the fine).
            if at.is_finite() && at <= now {
                self.decide_fines(Some(at), &mut fines, &mut walks, &mut frame, &mut limiter)?;
            }
            if let Some(walks) = walks.as_mut()
                && at.is_finite()
                && at <= now
            {
                self.run_walks(walks, at, false, &mut frame, &mut limiter)?;
            }
            let taken = if at > now || !at.is_finite() {
                Err(Refused::Time)
            } else {
                let mut next = self.clone();
                let mut partial = Frame::default();
                let taken = next.take(at, input, &mut partial, &mut limiter);
                if taken.is_ok() {
                    *self = next;
                    frame.carriers.append(&mut partial.carriers);
                    frame.withdrawal = frame.withdrawal.or(partial.withdrawal);
                    frame.result = frame.result.or(partial.result);
                }
                taken
            };
            frame.inputs.push(taken);
        }
        self.decide_fines(None, &mut fines, &mut walks, &mut frame, &mut limiter)?;
        if let Some(walks) = walks.as_mut() {
            self.run_walks(walks, now, true, &mut frame, &mut limiter)?;
            if !self.mode_deleted {
                let outputs = self.host.clock(now)?;
                self.mapped(now, outputs, &mut frame);
            }
        } else if !self.mode_deleted {
            self.host.set_chasing(&self.chasing);
            let outputs = self.host.advance(now)?;
            self.mapped(now, outputs, &mut frame);
        }
        // CONSTRUCTED bound: with no client completion `COMPLETION_WAIT`
        // after the Stop the end row goes anyway (officially the completion
        // came 42 ms and 13 ms after the Stop; a client that never answers
        // would otherwise hold the mode for good).
        if let Some(stopped) = self.stopped
            && !self.ending_sent
            && now - stopped >= COMPLETION_WAIT
        {
            let mut carriers = Vec::new();
            self.end_row(&mut carriers);
            frame
                .carriers
                .extend(carriers.into_iter().map(|c| (now, c)));
        }
        Ok(frame)
    }

    /// A fine which has already passed the racer's limiter. If it starts
    /// the chase, the newly raised IgnoredSurrender has its own check.
    pub(crate) fn passed_fine(
        &mut self,
        now: f64,
        action: Action,
        amount: i32,
        limiter: Limiter<'_>,
    ) -> Result<Frame, Refused> {
        self.decide(now, |p, at| {
            p.fine_now(at, action, amount, &mut mode_fines(at, &mut Some(limiter)))
        })
    }

    /// A host decision taken through the machine (activation, a behaviour
    /// fine, a bust) at `now`, mapped to its carriers.
    pub fn decide(
        &mut self,
        now: f64,
        decision: impl FnOnce(&mut Pursuit, f64) -> Result<Vec<Output>, Refused>,
    ) -> Result<Frame, Refused> {
        if self.mode_deleted {
            return Err(Refused::Ended);
        }
        let mut next = self.clone();
        let outputs = decision(next.host.pursuit_mut(), now)?;
        let mut frame = Frame::default();
        next.mapped(now, outputs, &mut frame);
        *self = next;
        Ok(frame)
    }

    /// The host lost a cop that the host counts as seeing the racer, or
    /// one a cooldown hid (the traffic retired it): [`Report::CopRemoved`]
    /// at `now`, so that the hidden time can start, and the cop leaves the
    /// hidden CopMap, so the re-spot does not show it again. OBSERVED in the
    /// replicated list calls: a participant that goes is taken out of the
    /// state's list it is in (RpcReferences selector 1 method 1 in the
    /// escape state, drag ep4 rows 140708, 142330, 144429; selector 18
    /// method 1 in the cooldown, Manu row 40983, cop 15, with GameModeRoot
    /// method 3 and TargetVisibility method 1), and Manu's re-spot at row
    /// 41024 leaves 15 out (`[355, 671]`); the client's removal code is not
    /// read. Call it after the frame at `now` (the clock
    /// never runs backwards). A cop neither seeing nor hidden changes
    /// nothing.
    ///
    /// A cop in one of the mode's state lists that goes also leaves them
    /// ([`Self::leave`]): its list, the mode's participants and the
    /// TargetVisibility map, then the final list (drag ep4 row 144429 for
    /// 5981, Manu rows 13939/13945 for 37 in the cooldown, and a cop the
    /// ChaseInterface dropped, already in the final list, leaves that list
    /// alone: drag ep4 row 77792 for 4046), with field 14's count.
    pub fn remove_cop(&mut self, now: f64, cop: u16) -> Result<Frame, Refused> {
        if self.mode_deleted {
            return Err(Refused::Ended);
        }
        let mut next = self.clone();
        let mut frame = Frame::default();
        next.hidden_map.remove(&cop);
        let (outputs, _) = next.host.report(now, Report::CopRemoved(cop))?;
        next.mapped(now, outputs, &mut frame);
        let mut carriers = Vec::new();
        next.leave(cop, true, &mut carriers);
        next.count_cops(&mut carriers);
        frame
            .carriers
            .extend(carriers.into_iter().map(|c| (now, c)));
        *self = next;
        Ok(frame)
    }

    /// The cops on the mode's CopMap, the pursued left out.
    pub fn chasing(&self) -> &BTreeSet<u16> {
        &self.chasing
    }
    /// The CopMap the running cooldown hid (empty outside a cooldown).
    pub fn hidden_map(&self) -> &BTreeSet<u16> {
        &self.hidden_map
    }
    /// Field 50: the chasing cops, then the pursued (the order rule is NOT
    /// MODELLED, module docs).
    fn cop_map(&self) -> Vec<u16> {
        self.chasing.iter().copied().chain([self.pursued]).collect()
    }

    /// A cop joins the chase: the client's sighting report `[Cops, cop,
    /// pursued]` while the racer is in a pursuit goes to the host's join
    /// path (TRACED 0x14462c2e0 -> 0x144636a80 -> 0x144635710, the join
    /// 0x1446357d0 with the racer's pursuit found). TRACED in 0x1446357d0:
    /// the pursuit's record (`[CopManager+0x2a8]` entry whose `+0xb0` is the
    /// racer) refuses the join at heat 1 or less (`cmp [r8+0x1d8], 1; jbe`
    /// at 0x144635e6a; `+0x1d8` is the mode's `Heat` property, copied by
    /// 0x144617686 -> 0x144636220, the getter 0x14557af80 reads member
    /// hash 0x7c8601dd = fb-hash "Heat") and when bit 1 of `[r8+0x1b8]` is
    /// set (0x144635e78; the flag's writer is NOT TRACED); the CopJoin fine
    /// (action 3, 0x144635f95 -> 0x1446305c0 at 0x144635fa6, the shared
    /// limiter, no FineLimit) is due when the record's cop count before
    /// the add is below `[r8+0x1dc]` (0x144635e5b `cmovae`), the mode's
    /// `CopLimit` property (0x1446176e3 -> 0x144636200, getter 0x14557ac30,
    /// hash 0x48786a2c = fb-hash "CopLimit"). Which getter reads which
    /// hash is INFERRED: the hashes, the getters feeding `+0x350/+0x354`
    /// and the copies are traced, but no read disassembly ties the hash
    /// registrations 0x1445f9a0a/0x144627c84 to these getters. The record's list
    /// (`[r8+0xb8..0xc0]`, 16-byte entries) is INFERRED to hold the
    /// CopMap's cops (its membership writer is not traced; 0x1446377e0
    /// only flags the entries on the ChaseInterface list): on that reading
    /// all 15 joins of drag ep4 fit, the three fined ones (5698 at +171.193
    /// row 83387, 5354 at +435.797 row 96975 and 6275 at +1131.212 row
    /// 133161, each at heat 4, CopLimit 2, with one cop chasing) and the
    /// twelve unfined (heat 2 with one or more cops, or two or more at
    /// heat 4), as do MRO ep3 (+155.601, heat 4, one cop: fined) and
    /// medium-long 1005 (+3.9, heat 5, one cop: fined at +4.101). The
    /// frame's `cop_join` tells the caller to pass CopJoin through the
    /// racer's limiter and charge it ([`Pursuit::fine`]). The client's gate
    /// checks only the heat (0x144635e6a) and the bit-1 flag (0x144635e78),
    /// not the state, so a spotted pursuit above heat 1 takes a join (E1026
    /// ep3 was created at heat 2 and spotted until +0.201). Here a join is
    /// refused at heat 1 or below and outside the spotted and active
    /// states: a spotted pursuit above heat 1 takes one, a cooldown does
    /// not (below).
    ///
    /// The join's carriers (drag ep4, every join row): field 50 with the cop
    /// added and mode entity 1 `[3]` in the same row (row 139165 +1241.610
    /// sends the `[3]` 0.096 s later), 0.09-0.16 s after the client's first
    /// report (the next host frame). A cop already chasing changes
    /// nothing, and a cop the ChaseInterface dropped never rejoins
    /// (INFERRED from drag ep4: 5391, dropped at +70.494, is reported
    /// seeing the racer 38 more times from +88.576 and 5386, dropped at
    /// +74.495, 29 times from +80.608; neither is on a later CopMap).
    ///
    /// A join during a cooldown (police-r14 fix1; before, refused here on
    /// an INFERRED state gate the client's join path does not have): the
    /// cop joins the cooldown state's list, so the re-spot shows it, and
    /// the TargetVisibility map, so its reports count; field 50 goes out
    /// empty again and the `[3]` follows. OBSERVED: Manu row 40983
    /// (816.989, cop 671 0.4 s into the cooldown: GameModeRoot method 2,
    /// RpcReferences selector 1 method 0, TargetVisibility method 0, then
    /// selector 1 method 1 and selector 18 method 0, field 50 `[]`, field
    /// 14 Chase value 1, `[3]`; the re-spot at 817.687 shows `[355, 671]`),
    /// and the same list calls and `[3]` at medium-long rows 22060, 114776,
    /// 139095 (two cops) and 140386. None of the six owes CopJoin (no
    /// action-3 fine in the join's frame or the next, OBSERVED; the
    /// cooldown takes no fine, `host` docs). The join's list calls and field
    /// 14's count go first (lane-wire, module docs).
    pub fn join_cop(&mut self, now: f64, cop: u16) -> Result<Frame, Refused> {
        if self.mode_deleted {
            return Err(Refused::Ended);
        }
        let mut frame = self.own_frame(now)?;
        let cooling = self.state() == State::Cooldown;
        if !matches!(
            self.state(),
            State::Spotted | State::Active | State::Cooldown
        ) || self.pursuit().heat() <= 1
            || cop == self.pursued
            || self.chasing.contains(&cop)
            || self.hidden_map.contains(&cop)
            || self.left.contains(&cop)
        {
            return Ok(frame);
        }
        if self.chasing.len().max(self.hidden_map.len()) >= chase::MAX_CHASERS {
            return Err(Refused::Bound);
        }
        // The host's TargetVisibility method 0 at the join (drag ep4 4355,
        // row 75591): the map takes the cop (module docs of `host`).
        self.host.list(cop)?;
        // The join's list calls (every one of the 36 official host joins):
        // GameModeRoot method 2, the escape list's add and the host's
        // TargetVisibility method 0 (drag ep4 row 75591); in a cooldown
        // the escape list hands it on to the cooldown's at once (Manu row
        // 40983, medium-long rows 22060, 114776, 139095, 140386).
        let mut calls = vec![
            Carrier::Root {
                method: ROOT_ADD,
                participant: Some(cop),
            },
            Carrier::List {
                list: List::Escape,
                add: true,
                participant: cop,
            },
            Carrier::Listed {
                add: true,
                participant: cop,
            },
        ];
        self.lists.insert(cop, List::Escape);
        // The audio interface's add (0x1446018c0) switches a new
        // participant's siren on when its input (Not field 12) is false
        // already: drag ep2 car 3576 in the row of its chase goal (995.184).
        if self.chase_active() {
            self.siren_switches.push((cop, true));
        }
        if cooling {
            calls.extend([
                Carrier::List {
                    list: List::Escape,
                    add: false,
                    participant: cop,
                },
                Carrier::List {
                    list: List::Cooldown,
                    add: true,
                    participant: cop,
                },
            ]);
            self.lists.insert(cop, List::Cooldown);
        }
        self.count_cops(&mut calls);
        frame.carriers.extend(calls.into_iter().map(|c| (now, c)));
        if cooling {
            self.hidden_map.insert(cop);
            frame.carriers.push((now, Carrier::CopMap(Vec::new())));
            frame.carriers.push((
                now,
                Carrier::Logic {
                    ghost: Ghost::Mode,
                    entity: 1,
                    events: vec![3],
                },
            ));
            return Ok(frame);
        }
        let pursuit = self.host.pursuit();
        frame.cop_join = self.chasing.len() < chase::cop_limit(&pursuit.rules, pursuit.heat());
        self.chasing.insert(cop);
        frame.carriers.push((now, Carrier::CopMap(self.cop_map())));
        frame.carriers.push((
            now,
            Carrier::Logic {
                ghost: Ghost::Mode,
                entity: 1,
                events: vec![3],
            },
        ));
        Ok(frame)
    }

    /// The TargetVisibility map takes `cop` without a join (the host's
    /// method 0, [`Host::list`]), for tests that stand a reporting cop in.
    #[cfg(test)]
    pub(crate) fn list_cop(&mut self, cop: u16) -> Result<(), Refused> {
        self.host.list(cop)
    }

    /// The audio interface counts police on the mode's participant list whose
    /// cars are strictly outside its installed inner radius (0x144615f50).
    pub(crate) fn far_cops(
        &mut self,
        squared_distances: impl Iterator<Item = (u16, f32)>,
    ) -> Option<u32> {
        let radius = self.host.pursuit().rules.cop_ambience_inner_radius;
        let count = squared_distances
            .filter(|(cop, squared)| {
                self.lists.get(cop).is_some_and(|&list| list != List::Final)
                    && *cop != self.pursued
                    && *squared > radius * radius
            })
            .count() as u32;
        self.set_far_cops(count)
    }

    /// Field 12, the chase's activation as the mode replicates it.
    fn chase_active(&self) -> bool {
        self.host.pursuit().activated().is_some()
    }

    /// The CopAudioInterface's tick (0x144615d20): its input is the escape
    /// state's field 12 through the mode graph's `Not` (input hash
    /// -1273271771). When the input is false and was true on the previous
    /// tick, every cop on the mode's participant list (the final state's
    /// left out, as [`Self::far_cops`] counts them) gets its siren switched
    /// on. A true input switches nothing off. OBSERVED drag ep2 row 41887
    /// (832.583): car 2259 of the initiating cop 2257 `flags [Some(true),
    /// None]`, no pulse, in the activation's datagram.
    pub fn audio_tick(&mut self) {
        let input = !self.chase_active();
        if self.audio_input && !input {
            let listed: Vec<u16> = self
                .lists
                .iter()
                .filter(|&(&p, &l)| p != self.pursued && l != List::Final)
                .map(|(&p, _)| p)
                .collect();
            self.siren_switches
                .extend(listed.into_iter().map(|cop| (cop, true)));
        }
        self.audio_input = input;
    }

    /// The siren switches owed since the last call, in order, a repeat of
    /// the same switch on the same cop left out (one dirty value per send).
    pub fn take_siren_switches(&mut self) -> Vec<(u16, bool)> {
        let mut out: Vec<(u16, bool)> = Vec::new();
        for (cop, on) in std::mem::take(&mut self.siren_switches) {
            if let Some(last) = out.iter_mut().find(|(c, _)| *c == cop) {
                last.1 = on;
            } else {
                out.push((cop, on));
            }
        }
        out
    }

    fn set_far_cops(&mut self, count: u32) -> Option<u32> {
        (std::mem::replace(&mut self.far_cops, count) != count).then_some(count)
    }

    /// The nearest listed police car's distance from the racer at the last
    /// chase frame (m), as published in `ClosestCopDistance`.
    #[cfg(test)]
    pub(crate) fn closest_cop_distance(&self) -> f32 {
        self.closest_cop_distance
    }

    /// The cops the ChaseInterface dropped in this pursuit.
    pub fn left(&self) -> &BTreeSet<u16> {
        &self.left
    }

    /// The host's ChaseInterface frame ([`super::chase`]) on the chasing
    /// cops' `distances` from the racer (a chasing cop missing from the map
    /// has no vehicle): every cop it drops is reported removed
    /// ([`Report::CopRemoved`], so the hidden time can start) and field 50
    /// goes out without it. The remaining cops' distances set the next
    /// fines' near/far uplift ([`Pursuit::set_cop_distances`], TRACED
    /// 0x144605cf0 on the pursuit's own cop list, INFERRED to be the
    /// CopMap's cops).
    ///
    /// The drop-off runs in a cooldown too, on the cops the cooldown hid
    /// (lane-wire): its caller, the ChaseInterface update 0x14460e500,
    /// runs 0x144617a50 for every chase entity with a target (`[rbx +
    /// 0x328]`, 0x14460e651) and reads no game-mode state; the cooldown's
    /// walk moves the mode's state lists, not the ChaseInterface's cops.
    /// OBSERVED: drops in a cooldown with the drop's list calls from the
    /// cooldown list (`18 m1`, `14 m0`, `0 m3`, `46 m1`, no `14 m1`) and
    /// field 14's count: E1026 ep3 1214 at +22.498, MRO ep3 1106 at
    /// +286.908, Manu 19 at 796.786, medium-long 941 at 219.287, 7883 at
    /// 2493.415 and 14 at 2498.916; such a cop is not on the re-spot's map.
    /// Before lane-wire the drop-off restarted at every cooldown. Outside
    /// spotted, active and the cooldown nothing is chased.
    pub fn chase_frame(
        &mut self,
        now: f64,
        distances: &BTreeMap<u16, f32>,
    ) -> Result<Frame, Refused> {
        if self.mode_deleted {
            return Err(Refused::Ended);
        }
        let mut frame = self.own_frame(now)?;
        let cooling = self.state() == State::Cooldown;
        let ended = self.state() == State::Ended;
        let members = if ended {
            // The outcome state still owns these participants until they
            // leave the mode. Its hidden CopMap no longer lists them.
            self.lists
                .iter()
                .filter(|&(&p, &l)| p != self.pursued && l != List::Final)
                .map(|(&p, _)| p)
                .collect()
        } else if cooling {
            self.hidden_map.clone()
        } else {
            self.chasing.clone()
        };
        if members.is_empty() {
            self.chase = Chase::default();
            return Ok(frame);
        }
        let cops: BTreeMap<u16, Option<f32>> = members
            .iter()
            .map(|&c| (c, distances.get(&c).copied().filter(|d| d.is_finite())))
            .collect();
        // ChaseInterface takes the nearest vehicle before it drops anyone.
        // A nonempty list without a vehicle leaves its squared minimum at FLT_MAX.
        let nearest = cops
            .values()
            .flatten()
            .copied()
            .reduce(f32::min)
            .unwrap_or_else(|| f32::MAX.sqrt());
        frame.gauge(
            now,
            Gauge::ClosestCopDistance,
            self.closest_cop_distance,
            nearest,
        );
        if ended {
            self.closest_cop_distance = nearest;
            return Ok(frame);
        }
        let pursuit = self.host.pursuit();
        let heat = pursuit.heat();
        let limit = chase::cop_limit(&pursuit.rules, heat);
        let mut next = self.clone();
        next.closest_cop_distance = nearest;
        let dropped = if self.on_walks {
            next.chase
                .walk(super::tracker::WALK_SECONDS, heat, limit, &cops)
        } else {
            next.chase.frame(now, heat, limit, &cops)
        };
        next.drop_out(now, &dropped, cooling, &mut frame)?;
        let kept: Vec<f32> = next
            .chasing
            .iter()
            .filter_map(|c| cops.get(c).copied().flatten())
            .collect();
        next.host.pursuit_mut().set_cop_distances(&kept);
        *self = next;
        Ok(frame)
    }

    /// The mode's removal of `dropped` cops that still live: each is
    /// reported removed ([`Report::CopRemoved`]), leaves the CopMap (or
    /// the cooldown's hidden one) and field 50, and takes the drop's list
    /// calls.
    fn drop_out(
        &mut self,
        now: f64,
        dropped: &[u16],
        cooling: bool,
        frame: &mut Frame,
    ) -> Result<(), Refused> {
        for &cop in dropped {
            let (outputs, _) = self.host.report(now, Report::CopRemoved(cop))?;
            if cooling {
                self.hidden_map.remove(&cop);
            } else {
                self.chasing.remove(&cop);
            }
            self.left.insert(cop);
            frame.left.push(cop);
            self.mapped(now, outputs, frame);
        }
        if !dropped.is_empty() && matches!(self.state(), State::Spotted | State::Active) {
            frame.carriers.push((now, Carrier::CopMap(self.cop_map())));
        }
        // The drop's list calls: out of the escape list into the final
        // state's, out of the mode and the TargetVisibility map (drag ep4
        // rows 76509, 78254, 87847 two cops; Manu 239.389 with field 14's
        // count).
        let mut calls = Vec::new();
        for &cop in dropped {
            self.leave(cop, false, &mut calls);
        }
        self.count_cops(&mut calls);
        frame.carriers.extend(calls.into_iter().map(|c| (now, c)));
        Ok(())
    }

    /// Another racer's pursuit takes `cop` from this one (TRACED: client
    /// startPursuit 0x1446357d0 finds the mode holding the cop at
    /// 0x144635b9c and, for a racer with no pursuit, moves the cop to the
    /// new one, 0x144635bbb-0x144635c4a). The cop leaves this mode as a
    /// cop the ChaseInterface drops does. OBSERVED, drag ep4 row 96415:
    /// the row that starts racer 103's pursuit with officer 33 holds
    /// RpcReferences selector 1 method 1 and selector 14 method 0,
    /// GameModeRoot method 3 and TargetVisibility selector 46 method 1
    /// naming officer 33 on racer 401's mode, the list calls of a drop
    /// (rows 76509, 78254). INFERRED: that the move runs the same removal
    /// as the drop (the function behind 0x14462e190 was not read further).
    /// A cop this pursuit does not chase (or hide in a cooldown) changes
    /// nothing. Only a replay's RECORDED INPUT calls it
    /// ([`super::others`]): this server hosts one racer per world.
    pub fn release_cop(&mut self, now: f64, cop: u16) -> Result<Frame, Refused> {
        if self.mode_deleted {
            return Err(Refused::Ended);
        }
        let member = |session: &Self| match session.state() {
            State::Ended => false,
            State::Cooldown => session.hidden_map.contains(&cop),
            _ => session.chasing.contains(&cop),
        };
        if !member(self) {
            return Ok(Frame::default());
        }
        let mut frame = self.own_frame(now)?;
        if !member(self) {
            return Ok(frame);
        }
        let cooling = self.state() == State::Cooldown;
        let mut next = self.clone();
        next.drop_out(now, &[cop], cooling, &mut frame)?;
        *self = next;
        Ok(frame)
    }

    /// The busting meter's frame ([`super::bust`], TRACED) on the racer's
    /// speed (m/s) and the chasing cops (cops off the CopMap are left out):
    /// mode entity 1 `[16]` when busting starts, `[17]` when the meter is
    /// empty again, and at a full meter the bust ([`Pursuit::busted`] with
    /// the racer's bank `balance`, code 1, the result sequence and the
    /// withdrawal). The meter runs only while active (a cooldown or the
    /// spotted phase resets it: INFERRED, every official `[16]` came while
    /// active). A meter that empties after passing 0.5 sets
    /// [`Frame::resisted`] after its `[17]` (police-r13 fix, TRACED
    /// 0x14466bd5a-0x14466bda0, [`Session::resisted_arrest`]).
    pub fn bust_frame(
        &mut self,
        now: f64,
        racer_speed: f32,
        cops: &[bust::Cop],
        balance: i64,
    ) -> Result<Frame, Refused> {
        if self.mode_deleted {
            return Err(Refused::Ended);
        }
        let mut frame = self.own_frame(now)?;
        if self.on_walks {
            // The meter runs on the walks with the walk's dt (police-r15
            // fix0, [`Self::walk_mode`]): these inputs are the next walks'.
            self.walk_inputs.bust = Some((racer_speed, cops.to_vec(), balance));
            return Ok(frame);
        }
        if self.state() != State::Active {
            self.meter = Meter::default();
            return Ok(frame);
        }
        let mut next = self.clone();
        next.advance_arrest(now, racer_speed, cops, balance, &mut frame, &mut None)?;
        *self = next;
        Ok(frame)
    }

    /// ResistedArrest after a [`Frame::resisted`] bust frame, TRACED in the
    /// meter update 0x14466bb10: when the meter falls from above 0 to 0 and
    /// the flag `+0x301` is set (set at 0x14466bd0d while busting with the
    /// meter above `+0x58`, 0.5; cleared only when busting starts again,
    /// the `word [+0x300] = 1` at 0x14466c251), the host reports
    /// ResistedArrest (1) through the racer's limiter (0x1446305c0 at
    /// 0x14466bd8a, the Spotted path) and then fires event 0x606620cc
    /// unconditionally (0x14466bda0). `passed` is the limiter's verdict;
    /// the fine is charged only then. The event's wire form, mode entity 2
    /// `[36]` (the activation's), is OBSERVED: MRO ep3 row 138555 (+210.599)
    /// carries the meter's 0, `[17]`, the fine (1, 550) and entity 2 `[36]`,
    /// the conformance's former `activation_repeat`.
    pub fn resisted_arrest(&mut self, now: f64, passed: bool) -> Result<Frame, Refused> {
        let mut frame = if passed {
            self.decide(now, |q, now| q.fine(now, Action::ResistedArrest, 0))?
        } else if self.mode_deleted {
            return Err(Refused::Ended);
        } else {
            Frame::default()
        };
        if !self.finished() {
            frame.carriers.push((
                now,
                Carrier::Logic {
                    ghost: Ghost::Mode,
                    entity: 2,
                    events: vec![36],
                },
            ));
        }
        Ok(frame)
    }

    /// The surrender prompt at the racer's speed (`speed_mph`, None when no
    /// motion is known): [`Pursuit::prompt`], TRACED `updatePrompt`
    /// 0x14466cb40, mapped to its carriers. It replaces police-r4's inferred
    /// activation at creation + `SurrenderRequestMaxTime` (7.0 s). Official
    /// fits on the racer's motion: drag ep3 activates at the 25.000 s cap,
    /// drag ep2 and ep4 0.118 s and 0.287 s after the rule's prediction.
    pub fn prompt(
        &mut self,
        now: f64,
        speed_mph: Option<f32>,
        prompt: &nfs_content::pursuit::Prompt,
    ) -> Result<Frame, Refused> {
        if self.mode_deleted || self.state() != State::Spotted {
            return Ok(Frame::default());
        }
        self.decide(now, |p, now| p.prompt(now, speed_mph, prompt))
    }

    /// The pursuit's state for the caller's own decisions.
    pub fn state(&self) -> State {
        self.host.pursuit().state()
    }
}

/// `other`'s carriers after `frame`'s, and its flags and results.
fn merge(frame: &mut Frame, other: Frame) {
    frame.carriers.extend(other.carriers);
    frame.withdrawal = frame.withdrawal.or(other.withdrawal);
    frame.result = frame.result.or(other.result);
    frame.left.extend(other.left);
    frame.cop_join |= other.cop_join;
    frame.resisted |= other.resisted;
    frame.refused.extend(other.refused);
}

/// The creation snapshot is the CopFineTracker's fine map when the new
/// mode's ghost is first serialised (police-r10 decision 3), so every fine
/// charged between the creation and the tick's outgoing pass travels in
/// the snapshot, not as a fine call. TRACED pieces: the plb handler
/// 0x14462d090 calls onActionDetected per event in message order; while the
/// tracker record has no CopFineTracker (`rec+0x68` null) the report is
/// remembered and startPursuit 0x1446357d0 spawns the mode; `rec+0x68` is
/// written only by onPursuitCreated 0x144634d70, which replays the
/// remembered list through fineAdd (0x144634e10-0x144634e62). Observed: in
/// all 27 official creations no fine call is in the creation row (the
/// earliest is 0.197 s later), and drag ep4's CopSmash and VehicleCollision
/// in one client packet (row 74594) give the snapshot `[(4, 1, 150), (7, 1,
/// 75), (11, 1, 50)]` (row 74601). INFERRED: the rule as a whole (whether
/// the second report takes the pursuit or the remembered path is untraced;
/// both put it in the snapshot). A fine of an action already in the
/// snapshot adds to its amount (never observed; the entry's middle value,
/// 1 in every official snapshot, is kept). The field 16 heat changes before
/// the send set the snapshot's heat. Carriers before the creation, and the
/// carriers of a tick with no creation, are left as they are. Returns, per
/// carrier before the fold, its index after it (None for a folded one), so
/// the caller can remap what it keyed by carrier index.
pub fn fold_into_creation(carriers: &mut Vec<(f64, Carrier)>) -> Vec<Option<usize>> {
    let Some(at) = carriers
        .iter()
        .position(|(_, c)| matches!(c, Carrier::CreateMode(_)))
    else {
        return (0..carriers.len()).map(Some).collect();
    };
    // A client joining an already active chase receives the current flags
    // in the initial record. Later changes are ordinary property updates.
    let (created, following) = carriers.split_at_mut(at + 1);
    let Carrier::CreateMode(mode) = &mut created[at].1 else {
        unreachable!();
    };
    let mut index: Vec<_> = (0..=at).map(Some).collect();
    let mut next = index.len();
    for (_, carrier) in following {
        match *carrier {
            Carrier::Bool { field: 9, value } => mode.prompt_shown = value,
            Carrier::Bool { field: 10, value } => mode.surrender_available = value,
            Carrier::Bool { field: 12, value } => mode.chase_active = value,
            Carrier::Heat(h) => {
                if let Ok(heat) = i8::try_from(h) {
                    mode.snapshot.values[0] = heat;
                }
            }
            Carrier::Fine { action, amount }
                if let Some(&action) = Action::ALL.get(usize::from(action))
                    && let Ok(amount) = i32::try_from(amount) =>
            {
                match mode.snapshot.entries.iter_mut().find(|(a, _)| *a == action) {
                    Some(entry) => entry.1 = entry.1.saturating_add(amount),
                    None => mode.snapshot.entries.push((action, amount)),
                }
            }
            _ => {
                index.push(Some(next));
                next += 1;
                continue;
            }
        }
        index.push(None);
    }
    mode.snapshot.entries.sort_by_key(|(action, _)| *action);
    let mut positions = index.iter();
    carriers.retain(|_| positions.next().unwrap().is_some());
    index
}

#[cfg(test)]
mod tests;
