// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! outlaw01 (#409): `Obj01 Delay` (5 s), `Obj02 Delay` and `Obj03 Delay`
//! (60 s each; official 537.192 s and 1,053.083 s), the gated `FMVGate`
//! (180 s behind `StyleFMV01`'s completion; official Manu Easy 303.001 s)
//! and the invitations of the two chase objectives and `OutlawFMV01`.
use super::Chapter;

pub const CHAPTER: Chapter = Chapter {
    delays: &[
        2_820_477_066_109_024_165,
        2_748_999_098_179_995_301,
        2_795_448_027_163_298_105,
    ],
    gated_delays: &[2_703_073_839_509_526_730],
    invitations: &[
        "gameplay/progression/messages/outlaw_01_obj02_msg_invite_01",
        "gameplay/progression/messages/outlaw_01_obj03_msg_invite_01",
        "gameplay/progression/messages/outlaw_01_pho_invitefmv_01",
    ],
    ..Chapter::named("gameplay/progression/missionchapters/outlaw01")
};
