// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! build04 (Amy, Build 04): the chapter start after the Build 03 garage
//! movie, to Amy's first Build 04 invitation (#409 lane dualrace; DRAFT
//! feature `specs/story/build-03-dual-race.feature`, STY-B3D-006).
//!
//! READ, installed `gameplay/progression/missionchapters/build04`
//! (production readers, lane dualrace probe): BuildFMV04's completion
//! activates [`OBJ01_DELAY`], a 10 s world-time timer, whose completion
//! activates [`OBJ01`], whose `IsActive` sends [`OBJ01_INVITATION`]
//! (manager 113, hash 284735212).
//!
//! OBSERVED, official `Career - Amy - Medium` flow 21
//! (`r37/build03-lane/third-capture.json`, `check_third_capture.py`): the
//! client's Build 03 movie completion (entity 79, event 21758796) at
//! 2,686,616 ms, then flat 681 added at row 138631, 10,088 ms later.
use super::Chapter;

const NAME: &str = "gameplay/progression/missionchapters/build04";

/// `Obj01` delay (0x270a5704593396bd): the 10 s timer after Build 03's
/// garage movie.
pub const OBJ01_DELAY: u64 = 0x270a_5704_5933_96bd;
/// The objective (0x228dbcc9dd2ddd6c) whose activation sends
/// [`OBJ01_INVITATION`].
pub const OBJ01: u64 = 0x228d_bcc9_dd2d_dd6c;
/// Official flat 681 (`build_04_obj01_pho_invite_01`, hash 284735212).
pub const OBJ01_INVITATION: &str = "gameplay/progression/messages/build_04_obj01_pho_invite_01";

pub const CHAPTER: Chapter = Chapter {
    delays: &[OBJ01_DELAY],
    invitations: &[OBJ01_INVITATION],
    ..Chapter::named(NAME)
};
