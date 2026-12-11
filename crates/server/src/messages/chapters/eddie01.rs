// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! eddie01 (proposal `mro-account-threads-in-the-narrative-windows`
//! section 2, #409 round 35): the thread start of the Eddie chapter.
//!
//! READ, installed `gameplay/progression/missionchapters/eddie01` (dumped
//! read-only, round 35 lane seed scratch `eddie/g2-eddie01.txt`):
//!
//! - `ThreadStartDelay` (#125) is active from the chapter enable; the same
//!   shape as dragrace01's: CompareBool #46 (on change, not on start) reads
//!   #125 IsActive and its OnTrue fires CompareInt #54's `In`; CompareInt
//!   #54 (on change, not on start): A = the chapter interface's `RepLevel`,
//!   B = Int #111 (DefaultValue **20**); its `A>=B` starts Delay #58 (1 s,
//!   world time), whose `Out` completes #125;
//! - `TravisIntro` (#117), active once #125 completes, sends
//!   `eddie_01_pho_invitefmv_01_x` (UniqueMessageSender #190) on its
//!   `IsActive`.
//!
//! OBSERVED, official mro-easy (world time): the REP level call taking the
//! account from 19 to 20 (s5 m0 on `replevelcalculationlogic`) at
//! 464.115 s; `ThreadStartDelay`'s completion (s243 m2), `TravisIntro`'s
//! activation (s240 m0) and the message (flat 835) in one row at 464.647 s.
//!
//! Not built: what follows `TravisIntro` (its 600 s Delay #55 and the read
//! of the invitation, CompareBool #51, which complete it: official
//! 750.950 s), `TravisIntroDelay` (#129, 120 s) and `REPgate` (#130), the
//! challenges and the Melissa objectives.
use super::Chapter;

/// `ThreadStartDelay`: the REP-level-gated (level 20) 1 s timer.
pub const THREAD_START_DELAY: u64 = 2_708_603_151_901_074_521;
/// `TravisIntro`: the objective whose `IsActive` sends the invitation.
pub const TRAVIS_INTRO: u64 = 2_363_356_411_691_213_432;

pub const CHAPTER: Chapter = Chapter {
    invitations: &["gameplay/progression/messages/eddie_01_pho_invitefmv_01_x"],
    ..Chapter::named("gameplay/progression/missionchapters/eddie01")
};

/// Objective timers behind the participant's REP level
/// (`nfs_content::progression::delays::level`).
pub const LEVEL_GATED_DELAYS: &[u64] = &[THREAD_START_DELAY];
