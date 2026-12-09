// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! dragrace01 (Travis, #409 gap 22; installed `missionchapters/dragrace01`,
//! official spike-easy, world time):
//!
//! - `ThreadStartDelay` (#18) completes 1 s after it is active with the REP
//!   level at 10 or more ([`LEVEL_GATED_DELAYS`]; official: level
//!   calculation call 1,581.581 s, completion call 1,582.541 s, telemetry
//!   1601);
//! - `TravisIntroDelay` (#16) completes 120 s after it activates (official
//!   activation 1,582.438 s, completion 1,702.338 s, telemetry 1721);
//! - `TravisIntro` (#17), activated by that completion, sends
//!   `dragracing_01_pho_advice_3` (flat 431, normal manager) in the same row
//!   while the participant is not in a drag-race event
//!   ([`GUARDED_INVITATIONS`]; official 1,702.338 s, inside the ordinary
//!   `time_trial_032`). Nothing completes `TravisIntro`: it stays active.
//!
//! Not built: the sender's other branch (the participant bool #5 of
//! BoolParticipantPropertyAccessor #5, not identified). While the
//! participant is held by a drag-race event the server sends nothing; the
//! message follows once the event releases the participant.
use super::Chapter;

/// `ThreadStartDelay`: the REP-level-gated 1 s timer.
pub const THREAD_START_DELAY: u64 = 2_767_197_630_557_661_152;
/// `TravisIntroDelay`: the 120 s timer.
pub const TRAVIS_INTRO_DELAY: u64 = 2_324_061_522_921_597_822;
/// `TravisIntro`: the objective the advice message waits on.
pub const TRAVIS_INTRO: u64 = 2_320_648_432_269_353_934;

pub const CHAPTER: Chapter = Chapter {
    delays: &[TRAVIS_INTRO_DELAY],
    ..Chapter::named("gameplay/progression/missionchapters/dragrace01")
};

/// Objective timers behind the participant's REP level
/// (`nfs_content::progression::delays::level`).
pub const LEVEL_GATED_DELAYS: &[u64] = &[THREAD_START_DELAY];
/// Unique senders behind their objective's `IsActive` and a participant
/// context guard (`nfs_content::messages::context_guarded`).
pub const GUARDED_INVITATIONS: &[&str] =
    &["gameplay/progression/messages/dragracing_01_pho_advice_3"];
