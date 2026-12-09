// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! crew01: the 840 s `Obj01 Delay` after `StyleFMV01` (official Manu Easy:
//! flat 223 at 963.094 s), restrictor #52's invitation pair and the Obj01
//! drift trial; after it (#409, gap 6) the thread to the Crew video:
//!
//! - `Obj02 Delay` (#67/#33, 10 s), activated by the drift trial's
//!   completion; it activates `Obj02 Time trial`, whose invitation is the
//!   Obj02 counter fork #9 (Int #47, the drift trial's wins at position 1,
//!   against 1: `..._badresult_01` flat 556 or `..._goodresult_01` flat 394),
//!   sent by the session (`net::players::active_invitations::counter_fork`);
//! - `time_trial_027_nar`, completing `Obj02 Time trial` on any reported
//!   result (reporter #60);
//! - `Obj03 Delay` (#61/#34, 10 s); it activates `Obj05 Touge`, whose
//!   invitation `crew_01_obj05_pho_invite_01` (flat 473) is the
//!   NotRecommended member of `messagefork_recommended` #16;
//! - `touge_014_nar`, completing `Obj05 Touge` through filter #69
//!   (`position <= 3`), and the latch of `crew_01_obj05_pho_invite_retry_01`
//!   (flat 98), set by filter #71 (`position >= 4`);
//! - `FMV Delay` (#65/#36, 10 s); it activates `Crew02FMV`, whose message
//!   `crew_01_obj06_pho_feedback_goodresult_01` (flat 643, sender #83) is
//!   sent on its activation; the video mission at the Crew place completes
//!   it and the chapter.
//!
//! READ: `gap-grounding/briefs/slim-crew01.txt` (installed graph).
//! OBSERVED, official mro-easy (world time, normal manager, flat): 487.849 s
//! flat 394 (row 24478), 811.549 s flat 473 (row 41755), 1,334.855 s flat 98
//! after a 5th place (row 69113), 1,815.258 s flat 643 (row 93735); each
//! invitation in the row that completes its delay, about 10 s after the
//! result row before it.
//!
//! The chapter's completion enables crew02, whose timers are in no list
//! here: nothing after the video is sent (the hold).
use super::Chapter;

pub const CHAPTER: Chapter = Chapter {
    delays: &[
        2_695_293_771_330_722_334,
        2_312_280_903_485_256_741,
        2_709_211_797_915_522_864,
        2_854_810_215_125_104_838,
    ],
    invitations: &[
        "gameplay/progression/messages/crew_01_obj05_pho_invite_01",
        "gameplay/progression/messages/crew_01_obj06_pho_feedback_goodresult_01",
    ],
    restricted: &[[
        "gameplay/progression/messages/crew_01_obj01_pho_invite_highrep_01",
        "gameplay/progression/messages/crew_01_obj01_pho_invite01_01",
    ]],
    counters: &[[
        "gameplay/progression/messages/crew_01_obj02_pho_invite_badresult_01",
        "gameplay/progression/messages/crew_01_obj02_pho_invite_goodresult_01",
    ]],
    result_messages: &["gameplay/progression/messages/crew_01_obj05_pho_invite_retry_01"],
    story_events: &[
        (
            "gameplay/gamemodes/drifttrial_023_nar",
            2_690_550_489_176_281_482,
        ),
        (
            "gameplay/gamemodes/time_trial_027_nar",
            2_654_792_359_488_378_079,
        ),
        (
            "gameplay/gamemodes/touge_014_nar",
            2_675_938_798_991_808_773,
        ),
    ],
    ..Chapter::named("gameplay/progression/missionchapters/crew01")
};
