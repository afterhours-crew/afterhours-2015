// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! outlaw02 (#409): `Obj01 Delay` (120 s after `OutlawFMV01`), `Obj02
//! Delay` (60 s after the roadblock escape; MRO 2,822.779 s), `Obj05 Delay`
//! (60 s after the time trial; MRO 3,101.280 s) and `FMV Delay` (30 s; long
//! 503.393 s), the invitations their objectives send and the TT020_nar time
//! trial (official MRO: started 2,899.198 s, completed 3,040 s).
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
    story_events: &[(
        "gameplay/gamemodes/time_trial_020_nar",
        2_357_013_514_779_745_870,
    )],
    ..Chapter::named("gameplay/progression/missionchapters/outlaw02")
};
