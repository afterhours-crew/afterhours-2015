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
//! Not built here: the combined objective's completion (narrative Sprint 037
//! and Touge 010 results through `persisterdualevent`; the installed reader
//! refuses its result reporter policy), the 120 s FMV delay after it and the
//! garage invitation 200 (`r37/build03-lane/INTEGRATOR-NOTES.md`, next lane).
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
/// activation sends [`OBJ03_INVITATION`]; its completion is not built.
pub const OBJ03: u64 = 0x210e_26a2_a291_ba6b;
/// `Obj01_Gymkhana`'s invitation (official flat 444, flow 21 row 73949).
pub const OBJ01_INVITATION: &str = "gameplay/progression/messages/build_03_obj01_pho_invite_01";
/// The combined objective's invitation (official flat 309, flow 21 row 88902).
pub const OBJ03_INVITATION: &str = "gameplay/progression/messages/build_03_obj03_pho_invite01_01";
/// `Obj01_Gymkhana`'s story event: the narrative Gymkhana 022 (official
/// event 0xe5fa8f82; the ordinary `gymkhana_022`, 0xca928f60, carries no
/// story category and leaves the objective active).
pub const OBJ01_EVENT: &str = "gameplay/gamemodes/gymkhana_022_nar";

pub const CHAPTER: Chapter = Chapter {
    delays: &[OBJ01_DELAY, OBJ03_DELAY],
    invitations: &[OBJ01_INVITATION, OBJ03_INVITATION],
    story_events: &[(OBJ01_EVENT, OBJ01_GYMKHANA)],
    ..Chapter::named(NAME)
};
