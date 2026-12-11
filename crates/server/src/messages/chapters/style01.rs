// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! style01 (Manu): the 900 s `FMV01 Delay`, which activates `StyleFMV01`,
//! and its invitation (E1026 flow 9 935.394 s); after the Diner video
//! (#409, gap 5) the thread up to the drift trial's feedback:
//!
//! - `Obj01 Delay` (#95/#57, 360 s), activated by `StyleFMV01`'s
//!   completion; it activates `Obj01 Drift Contest` (#99), whose invitation
//!   `style_01_obj01_pho_invite_shortinto_speed_01` is the NotRecommended
//!   member of `messagefork_recommended` #21 (restrictor #80);
//! - `driftcontest_027_nar`, completing `Obj01 Drift Contest` on any
//!   reported result (reporter #87);
//! - `Obj02 Delay` (#96/#61, 15 s), activated by the contest's completion;
//!   it activates `Obj02 Drift Trial` (#98), whose invitation
//!   `style_01_obj02_pho_invite02_01` is the NotRecommended member of fork
//!   #8 (restrictor #81);
//! - `drifttrial_024_nar`, completing `Obj02 Drift Trial` on any reported
//!   result (reporter #88), which also sets Bool #50, the latch of
//!   `style_01_obj02_pho_feedback_01`;
//! - the gated reminders #9 and #17 of the two events.
//!
//! READ: `gap-grounding/briefs/slim-style01.txt` (installed graph).
//! OBSERVED, official Manu Easy (world time, normal manager, flat):
//! 482.883 s flat 830 (the contest invitation, 360 s after the video),
//! 681.385 s flat 702 (the trial invitation), 860.487 s flat 712 (the
//! feedback, in the trial's result row 43270); telemetry completions
//! `Obj01_Delay`, `Obj01_Drift_Contest`, `Obj02_Delay`, `Obj02_Drift_Trial`
//! and `Rep_lull_Delay` under these stable ids.
//!
//! `Rep lull Delay` (#97/#60, 5 s), activated by the trial's completion,
//! is held: what it starts (`Rep lull`, `repmintimelull`, then the touge
//! and its six-member invitation) is not built, so nothing past the trial
//! is offered in owned play.
//!
//! After the touge (proposal `mro-account-threads-in-the-narrative-windows`
//! section 1, #409 round 35): `FMV02 Delay` (#94/#58, 120 s), activated by
//! `Obj05 Touge`'s completion, activates `StyleFMV02` (#89), whose
//! invitation `style_01_pho_invitefmv02_01` (#116) its `IsActive` sends.
//! OBSERVED mro-easy (world time): 257.250 s `Obj05 Touge` completed and
//! `FMV02 Delay` active in one row; 377.443 s (120.193 s later) the delay
//! completed, `StyleFMV02` active and the invitation in one row. Owned play
//! reaches it only past the held `Rep lull Delay`; the account-matched
//! story case starts with the delay active.
use super::Chapter;

pub const CHAPTER: Chapter = Chapter {
    delays: &[
        2_385_863_765_285_810_382,
        2_879_728_189_746_154_601,
        2_587_389_349_500_688_163,
        2_812_994_564_495_666_177,
    ],
    held_delays: &[2_317_343_010_798_820_556],
    invitations: &[
        "gameplay/progression/messages/style_01_pho_invitefmv01_01",
        "gameplay/progression/messages/style_01_obj01_pho_invite_shortinto_speed_01",
        "gameplay/progression/messages/style_01_obj02_pho_invite02_01",
        "gameplay/progression/messages/style_01_pho_invitefmv02_01",
    ],
    reminders: &[
        "gameplay/progression/messages/style_01_obj01_pho_reminder_01",
        "gameplay/progression/messages/style_01_obj02_pho_reminder_01",
    ],
    result_messages: &["gameplay/progression/messages/style_01_obj02_pho_feedback_01"],
    story_events: &[
        (
            "gameplay/gamemodes/driftcontest_027_nar",
            2_518_890_563_418_756_813,
        ),
        (
            "gameplay/gamemodes/drifttrial_024_nar",
            2_493_080_601_309_776_656,
        ),
    ],
    ..Chapter::named("gameplay/progression/missionchapters/style01")
};
