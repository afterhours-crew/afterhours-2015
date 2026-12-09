// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! crew01: the 840 s `Obj01 Delay` after `StyleFMV01` (official Manu Easy:
//! flat 223 at 963.094 s), restrictor #52's invitation pair, the Obj02
//! counter fork #9 and the Obj01 drift trial. The three 10 s delays after
//! it (`Obj02 Delay`, `Obj03 Delay`, `FMV Delay`) are held: see
//! `messages::HELD_STORY_DELAYS`.
use super::Chapter;

pub const CHAPTER: Chapter = Chapter {
    delays: &[2_695_293_771_330_722_334],
    held_delays: &[
        2_312_280_903_485_256_741,
        2_709_211_797_915_522_864,
        2_854_810_215_125_104_838,
    ],
    restricted: &[[
        "gameplay/progression/messages/crew_01_obj01_pho_invite_highrep_01",
        "gameplay/progression/messages/crew_01_obj01_pho_invite01_01",
    ]],
    counters: &[[
        "gameplay/progression/messages/crew_01_obj02_pho_invite_badresult_01",
        "gameplay/progression/messages/crew_01_obj02_pho_invite_goodresult_01",
    ]],
    story_events: &[(
        "gameplay/gamemodes/drifttrial_023_nar",
        2_690_550_489_176_281_482,
    )],
    ..Chapter::named("gameplay/progression/missionchapters/crew01")
};
