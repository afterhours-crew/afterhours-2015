// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! build01 (Amy): the 480 s `Obj01 Delay` to her first invitation, the two
//! 10 s timers, the 120 s `Obj05 Delay` after the drift contest and the
//! 120 s `FMV Delay` after the Obj05 sprint (E1026 flow 9).
use super::Chapter;
use crate::event_logic::request::AMY_OPENING_SPRINTS;

pub const CHAPTER: Chapter = Chapter {
    delays: &[
        2_448_038_077_392_274_584,
        2_782_020_775_968_532_496,
        2_568_254_148_653_413_499,
        2_568_861_491_098_690_481,
        2_324_603_844_621_695_953,
    ],
    // Obj01's invitation and the Obj05 invitation (sent when the sprint
    // becomes active; E1026 flow 9 1,797.795 s).
    invitations: &[
        "gameplay/progression/messages/build_01_obj01_pho_invite_01",
        "gameplay/progression/messages/build_05_obj04_pho_invite_01",
    ],
    // The drift-contest reminder and the Obj05 reminder.
    reminders: &[
        "gameplay/progression/messages/build_01_obj04_pho_reminder_01",
        "gameplay/progression/messages/build_01_obj05_pho_reminder_01",
    ],
    // The FMV invitation, registered only with the composite video mission
    // (`messages::OUT_DRIVING_COMPOSITE`).
    out_driving: &["gameplay/progression/messages/build_01_pho_invitefmv_01"],
    story_events: &[
        AMY_OPENING_SPRINTS[0],
        AMY_OPENING_SPRINTS[1],
        (
            "gameplay/gamemodes/driftcontest_029_nar",
            2_838_912_880_632_049_317,
        ),
        (
            "gameplay/gamemodes/sprint_race_035_nar",
            2_727_428_630_761_356_406,
        ),
    ],
    ..Chapter::named("gameplay/progression/missionchapters/build01")
};
