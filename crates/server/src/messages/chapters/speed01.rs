// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! speed01 (Spike): the 120 s chapter delay after the intro, the Obj1
//! invitation chosen by total REP (E1026: low REP at 1,367.9 s), its
//! high-REP reminder (E1026 flow 9 1,557.994 s) and Spike's circuit.
use super::Chapter;

pub const CHAPTER: Chapter = Chapter {
    delays: &[2_394_195_610_499_054_896],
    reminders: &["gameplay/progression/messages/speed_01_obj01_pho_reminder_highrep_01"],
    thresholds: &[[
        "gameplay/progression/messages/speed_01_obj01_pho_invite_lowrep_01",
        "gameplay/progression/messages/speed_01_obj01_pho_invite_highrep_02",
    ]],
    story_events: &[(
        "gameplay/gamemodes/circuitrace_005_nar",
        2_740_464_867_844_456_122,
    )],
    ..Chapter::named("gameplay/progression/missionchapters/speed01")
};
