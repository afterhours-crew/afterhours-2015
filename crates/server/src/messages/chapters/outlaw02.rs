// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! outlaw02 (#409): `Obj01 Delay` (120 s after `OutlawFMV01`), `Obj02
//! Delay` (60 s after the roadblock escape; MRO 2,822.779 s), `Obj05 Delay`
//! (60 s after the time trial; MRO 3,101.280 s) and `FMV Delay` (30 s; long
//! 503.393 s), the invitations their objectives send, the TT020_nar time
//! trial (official MRO: started 2,899.198 s, completed 3,040 s) and the
//! DriftTrial_007_NAR drift trial (`EVENT: Obj05 Drift trial`, installed
//! filter #75 `position == 1`; official outlaw-medium-long: completed with
//! its result at 473.395 s, row 24536).
//!
//! The two latched result messages (lane outlaw2, round 22): sender #95
//! `outlaw_02_obj02_msg_feedback_won_01`, set by the time trial's reporter
//! #61 on any reported result (official mro-easy 3,041.280 s), and sender
//! #97 `outlaw_02_obj05_msg_feedback_goodresult_highrep_01`, set by filter
//! #75's pass (official outlaw-medium-long 473.395 s, row 24536). The
//! chapter's last step is `OutlawFMV02` (official outlaw-medium-long: read
//! 564.631 s, outro 663.694 s); its completion enables outlaw03, whose
//! timers are not in any list here, so the next invitation (official
//! `outlaw_03_obj01_msg_invite_01` at 783.597 s) is not sent: the hold.
use super::Chapter;

pub const CHAPTER: Chapter = Chapter {
    delays: &[
        2_838_802_512_618_236_442,
        2_478_344_332_022_739_250,
        2_698_846_870_108_984_457,
        2_637_919_909_798_882_945,
    ],
    invitations: &[
        "gameplay/progression/messages/outlaw_02_obj01_msg_invite_01",
        "gameplay/progression/messages/outlaw_02_obj02_msg_invite_01",
        "gameplay/progression/messages/outlaw_02_obj05_msg_invite_01",
        "gameplay/progression/messages/outlaw_02_pho_invitefmv_01",
    ],
    reminders: &[
        "gameplay/progression/messages/outlaw_02_obj02_msg_reminder_01",
        "gameplay/progression/messages/outlaw_02_obj05_msg_reminder_01",
    ],
    result_messages: &[
        "gameplay/progression/messages/outlaw_02_obj02_msg_feedback_won_01",
        "gameplay/progression/messages/outlaw_02_obj05_msg_feedback_goodresult_highrep_01",
    ],
    story_events: &[
        (
            "gameplay/gamemodes/time_trial_020_nar",
            2_357_013_514_779_745_870,
        ),
        (
            "gameplay/gamemodes/drifttrial_007_nar",
            2_866_680_567_972_885_865,
        ),
    ],
    ..Chapter::named("gameplay/progression/missionchapters/outlaw02")
};
