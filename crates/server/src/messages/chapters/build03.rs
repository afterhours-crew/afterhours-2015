// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! build03 (Amy, Build 03): the chapter start after the Build 02 garage
//! movie, to the narrative Gymkhana and invitation 309 (#409; DRAFT feature
//! `specs/story/build-03-gymkhana.feature`).
//!
//! READ, installed `gameplay/progression/missionchapters/build03` (probe
//! `r37/build02-next/build03_opening.rs`, production readers):
//!
//! - `Obj01_Delay` ([`OBJ01_DELAY`]) is a 120 s timer; its completion
//!   activates `Obj01_Gymkhana` ([`OBJ01_GYMKHANA`]), whose `IsActive` sends
//!   [`OBJ01_INVITATION`] (manager 113, hash 1432086447);
//! - `Obj01_Gymkhana`'s result rule: categories {4048558491} (only
//!   `gymkhana_022_nar` carries it), enabled while the objective is active
//!   and the invitation is read, requirement `positionscoretag == 1`;
//! - `Obj03_Delay` ([`OBJ03_DELAY`]) is a 10 s timer after the Gymkhana; its
//!   completion activates the combined objective [`OBJ03`], whose `IsActive`
//!   sends [`OBJ03_INVITATION`] (manager 113, hash 20158078; probe
//!   `r37/build03-lane/after_gymkhana.rs`).
//!
//! OBSERVED, official `Career - Amy - Medium` (telemetry seconds, flow 21
//! phone rows; `r37/build02-next/check_build03_opening.py`): `BuildFMV03`
//! 3655 s, `Obj01_Delay` 3775 s, flat 444 added at row 73949 (3775 s) and
//! read at 74594; the ordinary `gymkhana_022` (0xca928f60) finished first
//! at 3884 s with the objective still active; the narrative
//! `gymkhana_022_nar` (0xe5fa8f82) finished first at 4058 s, `Obj01_Gymkhana`
//! at 4057 s, `Obj03_Delay` at 4067 s, flat 309 added at row 88902 (4067 s).
//!
//! After the combined objective (#409 lane dualrace, DRAFT
//! `specs/story/build-03-dual-race.feature`): its completion activates the
//! 120 s `FMV Delay` ([`FMV_DELAY`]; official telemetry 4433 s -> 4553 s),
//! whose completion activates BuildFMV04, the garage-movie objective of the
//! out-driving invitation [`FMV_INVITATION`] (flat 200, 30 s out driving).
//! Reading it enables Build 03's garage composite video mission (sequence
//! `build04statedemogaragecompositestatesequence`, `Enabled` field 178,
//! native end entity 1 event 562631, completion entity 79 event 21758796;
//! `messages::OUT_DRIVING_COMPOSITES`). OBSERVED official Amy Medium flow
//! 21: 200 added at row 115534 and read at 117020; Composite Enter at
//! 2,612,002 ms, the client's native end from Enter +74.277 s, host stop
//! 125 ms later, owner ACK 42 ms later, entity 79's completion 14 ms after
//! leave (`r37/build03-lane/third-capture.json`).
//!
//! The two legs ([`DUAL_EVENTS`]) are prepared at startup with the story
//! roster; each narrative result saves its leg, and the session completes
//! the combined objective 1 s after both are saved (`persisterdualevent`,
//! `progression::dual`; DRAFT spec STY-B3D-007, STY-B3D-008).
use super::Chapter;

const NAME: &str = "gameplay/progression/missionchapters/build03";

/// `Obj01_Delay` (0x2551a816af458c85): the 120 s timer after the Build 02
/// garage movie (official telemetry BuildFMV03 3655 s -> 3775 s).
pub const OBJ01_DELAY: u64 = 0x2551_a816_af45_8c85;
/// `Obj01_Gymkhana` (0x269a78e112936974): completed by the narrative
/// Gymkhana's first place.
pub const OBJ01_GYMKHANA: u64 = 0x269a_78e1_1293_6974;
/// `Obj03_Delay` (0x20367405ec8c8aa6): the 10 s timer after the Gymkhana
/// (official telemetry 4057 s -> 4067 s).
pub const OBJ03_DELAY: u64 = 0x2036_7405_ec8c_8aa6;
/// The combined Sprint 037 / Touge 010 objective (0x210e26a2a291ba6b) whose
/// activation sends [`OBJ03_INVITATION`]; completed through [`DUAL_RESULTS`].
pub const OBJ03: u64 = 0x210e_26a2_a291_ba6b;
/// `Obj01_Gymkhana`'s invitation (official flat 444, flow 21 row 73949).
pub const OBJ01_INVITATION: &str = "gameplay/progression/messages/build_03_obj01_pho_invite_01";
/// The combined objective's invitation (official flat 309, flow 21 row 88902).
pub const OBJ03_INVITATION: &str = "gameplay/progression/messages/build_03_obj03_pho_invite01_01";
/// `Obj01_Gymkhana`'s story event: the narrative Gymkhana 022 (official
/// event 0xe5fa8f82; the ordinary `gymkhana_022`, 0xca928f60, carries no
/// story category and leaves the objective active).
pub const OBJ01_EVENT: &str = "gameplay/gamemodes/gymkhana_022_nar";
/// `FMV Delay` (0x24b50da3d5f617ac): the installed 120 s timer the combined
/// objective's completion activates; its completion activates BuildFMV04
/// (official telemetry: combined objective 4433 s, FMV Delay 4553 s).
pub const FMV_DELAY: u64 = 0x24b5_0da3_d5f6_17ac;
/// BuildFMV04 (0x27feee8e500b3981): Build 03's garage-movie objective,
/// completed by the composite video mission the out-driving invitation
/// enables (installed field 178, completion entity 79).
pub const BUILD_FMV04: u64 = 0x27fe_ee8e_500b_3981;
/// The out-driving garage invitation (official flat 200, hash 663126669;
/// flow 21 row 115534, read at 117020).
pub const FMV_INVITATION: &str = "gameplay/progression/messages/build_03_pho_invitefmv_01";

/// The combined objective's first leg: the narrative Sprint 037 (official
/// event 0xc120f490, flow 21; start volume scene key 983249241, serializer
/// 215). Its result saves a leg of [`OBJ03`]'s two-result rule and
/// completes no objective by itself, so it is in [`DUAL_EVENTS`], not
/// `story_events`.
pub const OBJ03_SPRINT_EVENT: &str = "gameplay/gamemodes/sprint_race_037_nar";
/// The combined objective's second leg: the narrative Touge 010 (official
/// event 0xeaa7edb1; start volume scene key 393745777, serializer 7).
pub const OBJ03_TOUGE_EVENT: &str = "gameplay/gamemodes/touge_010_nar";
/// The story events startup prepares for [`DUAL_RESULTS`], in leg order
/// (`event_logic::request::DUAL_STORY_EVENTS`).
pub const DUAL_EVENTS: [&str; 2] = [OBJ03_SPRINT_EVENT, OBJ03_TOUGE_EVENT];

/// The objectives completed by two separately saved race results
/// (`nfs_content::progression::results::DualCompletion`, read at startup and
/// attached with `progression::Content::with_dual_results`): the combined
/// objective, narrative Sprint 037 (leg 1) and narrative Touge 010 (leg 2).
pub const DUAL_RESULTS: &[u64] = &[OBJ03];

/// The combined objective's completion-edge counter fork #9 (below, at or
/// above): Int #41 counts first places of the two race legs (reset 1 s
/// after the first leg is saved) against the chapter interface -141474860
/// (default 1). Below: `build_01_obj03_pho_feedback02_badresult_01` (#61,
/// a Build 01 message asset reused here); at or above: flat 936
/// (`build_03_obj03_pho_feedback02_01`, #67, hash 869824799; official flow
/// 21 1,301 ms after the Touge 010 result frame, before the 830 offer).
pub const OBJ03_FEEDBACK: [&str; 2] = [
    "gameplay/progression/messages/build_01_obj03_pho_feedback02_badresult_01",
    "gameplay/progression/messages/build_03_obj03_pho_feedback02_01",
];

pub const CHAPTER: Chapter = Chapter {
    delays: &[OBJ01_DELAY, OBJ03_DELAY, FMV_DELAY],
    invitations: &[OBJ01_INVITATION, OBJ03_INVITATION],
    // The garage FMV invitation, registered only with build03's composite
    // video mission (`messages::OUT_DRIVING_COMPOSITES`).
    out_driving: &[FMV_INVITATION],
    counters: &[OBJ03_FEEDBACK],
    story_events: &[(OBJ01_EVENT, OBJ01_GYMKHANA)],
    ..Chapter::named(NAME)
};
