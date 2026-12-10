// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! speed01 (Spike): the 120 s chapter delay after the intro, the Obj1
//! invitation chosen by total REP (E1026: low REP at 1,367.9 s), its
//! high-REP reminder (E1026 flow 9 1,557.994 s) and Spike's circuit.
//!
//! After the circuit (#409, gap 3; installed `missionchapters/speed01`,
//! official spike-easy, world time): on a won circuit the won feedback of
//! restrictor #149 chosen by total REP (flat 278, the high-REP member, at
//! 541.929 s in the result row), which also runs `FMV01 Delay` (10 s; the
//! session runs it only once a member is stored: nothing follows a lost
//! circuit); the Speed video `SpeedFMV01`; `Obj02 Delay` (20 s) with the
//! sprint invitation (flat 355 at 625.426 s, the NotRecommended member of
//! fork #28); the sprint `sprint_race_001_nar`, which completes Obj2 on any
//! reported result (reporter #173, official 3rd of 7 with one racer
//! unfinished, at 979.138 s). `Obj04 Delay` (5 s) stays out of the generic
//! story timers (`held_delays`): fork #9 (`messagefork_wonorlostandrep`,
//! [`RESULT_FORKS`]) runs it, only after a reported sprint result of the
//! same session recorded its branch, and sends the member the branch and
//! the total REP select with its completion
//! (`net::players::active_invitations::result_fork`; official 984.132 s).
use super::Chapter;

const NAME: &str = "gameplay/progression/missionchapters/speed01";

/// Fork #9 and the delay whose completion activates its objective `Obj4`
/// (`messages::RESULT_FORKS`): won below, won at or above, lost below, lost
/// at or above 100,000 total REP; `Obj04 Delay` (#98, 5 s).
pub const RESULT_FORKS: &[(&str, [&str; 4], u64)] = &[(
    NAME,
    [
        "gameplay/progression/messages/speed_01_obj04_pho_invite_won_lowrep_01",
        "gameplay/progression/messages/speed_01_obj04_pho_invite_won_highrep_01",
        "gameplay/progression/messages/speed_01_obj04_pho_invite_lost_lowrep_01",
        "gameplay/progression/messages/speed_01_obj04_pho_invite_lost_highrep_01",
    ],
    2_671_219_301_344_951_271,
)];

pub const CHAPTER: Chapter = Chapter {
    delays: &[2_394_195_610_499_054_896, 2_710_627_402_555_676_037],
    held_delays: &[2_671_219_301_344_951_271],
    invitations: &["gameplay/progression/messages/speed_01_obj02_pho_invite_won_highrep_01"],
    reminders: &["gameplay/progression/messages/speed_01_obj01_pho_reminder_highrep_01"],
    thresholds: &[[
        "gameplay/progression/messages/speed_01_obj01_pho_invite_lowrep_01",
        "gameplay/progression/messages/speed_01_obj01_pho_invite_highrep_02",
    ]],
    story_events: &[
        (
            "gameplay/gamemodes/circuitrace_005_nar",
            2_740_464_867_844_456_122,
        ),
        (
            "gameplay/gamemodes/sprint_race_001_nar",
            2_710_825_135_862_089_248,
        ),
    ],
    won_feedback: &[(
        NAME,
        [
            "gameplay/progression/messages/speed_01_obj01_pho_feedback_won_lowrep_01",
            "gameplay/progression/messages/speed_01_obj01_pho_feedback_won_highrep_01",
            "gameplay/progression/messages/speed_01_obj01_pho_feedback_lost_highrep_01",
            "gameplay/progression/messages/speed_01_obj01_pho_feedback_lost_lowrep_01",
        ],
        2_484_506_579_056_881_212,
    )],
    ..Chapter::named(NAME)
};
