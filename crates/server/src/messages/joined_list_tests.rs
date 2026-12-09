// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The story lists the startup reads (`cli.rs`), pinned element for element
//! and in order. The expected values are the lists of server `780c3828`,
//! copied before the lists were split into one file per chapter
//! (`messages/chapters/`): joining the chapter files must give exactly these.
use super::*;

const BUILD01: &str = "gameplay/progression/missionchapters/build01";
const CARSTORAGE01: &str = "gameplay/progression/missionchapters/carstorage01";
const SPEED01: &str = "gameplay/progression/missionchapters/speed01";
const HOTRODS01: &str = "gameplay/progression/missionchapters/hotrods01";
const SPEEDLISTS01: &str = "gameplay/progression/missionchapters/speedlists01";
const STYLE01: &str = "gameplay/progression/missionchapters/style01";
const CREW01: &str = "gameplay/progression/missionchapters/crew01";
const OUTLAW01: &str = "gameplay/progression/missionchapters/outlaw01";
const OUTLAW02: &str = "gameplay/progression/missionchapters/outlaw02";

#[test]
fn joined_story_delays_equal_the_lists_before_the_chapter_split() {
    let expected: Vec<(&str, &[u64])> = vec![
        (
            BUILD01,
            &[
                2_448_038_077_392_274_584,
                2_782_020_775_968_532_496,
                2_568_254_148_653_413_499,
                2_568_861_491_098_690_481,
                2_324_603_844_621_695_953,
            ],
        ),
        (CARSTORAGE01, &[2_709_483_386_695_924_130]),
        (SPEED01, &[2_394_195_610_499_054_896]),
        (HOTRODS01, &[2_488_982_683_883_503_312]),
        (SPEEDLISTS01, &[2_711_353_648_853_654_481]),
        (STYLE01, &[2_385_863_765_285_810_382]),
        (CREW01, &[2_695_293_771_330_722_334]),
        (
            OUTLAW01,
            &[
                2_820_477_066_109_024_165,
                2_748_999_098_179_995_301,
                2_795_448_027_163_298_105,
            ],
        ),
        (
            OUTLAW02,
            &[
                2_838_802_512_618_236_442,
                2_478_344_332_022_739_250,
                2_698_846_870_108_984_457,
                2_637_919_909_798_882_945,
            ],
        ),
    ];
    assert_eq!(STORY_DELAYS.to_vec(), expected);
    assert_eq!(runtime_story_delays().collect::<Vec<_>>(), expected);
    let held: Vec<(&str, &[u64])> = vec![(
        CREW01,
        &[
            2_312_280_903_485_256_741,
            2_709_211_797_915_522_864,
            2_854_810_215_125_104_838,
        ],
    )];
    assert_eq!(HELD_STORY_DELAYS.to_vec(), held);
    assert_eq!(GATED_DELAYS.to_vec(), [2_703_073_839_509_526_730u64]);
}

#[test]
fn joined_message_lists_equal_the_lists_before_the_chapter_split() {
    assert_eq!(
        REMINDERS.to_vec(),
        [
            "gameplay/progression/messages/build_01_obj04_pho_reminder_01",
            "gameplay/progression/messages/build_01_obj05_pho_reminder_01",
            "gameplay/progression/messages/speed_01_obj01_pho_reminder_highrep_01",
        ]
    );
    assert_eq!(
        ACTIVE_INVITATIONS.to_vec(),
        [
            "gameplay/progression/messages/build_01_obj01_pho_invite_01",
            "gameplay/progression/messages/build_05_obj04_pho_invite_01",
            "gameplay/progression/messages/style_01_pho_invitefmv01_01",
            "gameplay/progression/messages/outlaw_01_obj02_msg_invite_01",
            "gameplay/progression/messages/outlaw_01_obj03_msg_invite_01",
            "gameplay/progression/messages/outlaw_01_pho_invitefmv_01",
            "gameplay/progression/messages/outlaw_02_obj01_msg_invite_01",
            "gameplay/progression/messages/outlaw_02_obj02_msg_invite_01",
            "gameplay/progression/messages/outlaw_02_obj05_msg_invite_01",
            "gameplay/progression/messages/outlaw_02_pho_invitefmv_01",
        ]
    );
    assert_eq!(
        OUT_DRIVING.to_vec(),
        ["gameplay/progression/messages/build_01_pho_invitefmv_01"]
    );
    assert_eq!(OUT_DRIVING_COMPOSITE, BUILD01);
    // No chapter selects a latched result message yet.
    assert_eq!(RESULT_MESSAGES.to_vec(), Vec::<&str>::new());
    let selection = CHAPTER_SELECTION;
    assert_eq!(
        selection.gated.to_vec(),
        [
            "gameplay/progression/messages/storage_01_pho_invite_1",
            "gameplay/progression/messages/hotrods_01_pho_advice_2",
        ]
    );
    assert_eq!(
        selection.thresholds.to_vec(),
        [[
            "gameplay/progression/messages/speed_01_obj01_pho_invite_lowrep_01",
            "gameplay/progression/messages/speed_01_obj01_pho_invite_highrep_02",
        ]]
    );
    assert_eq!(
        selection.counts.to_vec(),
        ["gameplay/progression/messages/speedlist_01_pho_advice_1"]
    );
    assert_eq!(
        selection.restricted.to_vec(),
        [[
            "gameplay/progression/messages/crew_01_obj01_pho_invite_highrep_01",
            "gameplay/progression/messages/crew_01_obj01_pho_invite01_01",
        ]]
    );
    assert_eq!(
        selection.counters.to_vec(),
        [[
            "gameplay/progression/messages/crew_01_obj02_pho_invite_badresult_01",
            "gameplay/progression/messages/crew_01_obj02_pho_invite_goodresult_01",
        ]]
    );
}

#[test]
fn joined_story_events_equal_the_list_before_the_chapter_split() {
    use crate::event_logic::request::{AMY_OPENING_SPRINTS, OPENING_STORY_EVENTS};
    assert_eq!(
        AMY_OPENING_SPRINTS.to_vec(),
        [
            (
                "gameplay/gamemodes/sprint_race_007_nar",
                2_320_741_721_389_474_841u64
            ),
            (
                "gameplay/gamemodes/sprint_race_034_nar",
                2_879_990_053_341_782_397
            ),
        ]
    );
    assert_eq!(
        OPENING_STORY_EVENTS.to_vec(),
        [
            (
                "gameplay/gamemodes/sprint_race_007_nar",
                2_320_741_721_389_474_841u64
            ),
            (
                "gameplay/gamemodes/sprint_race_034_nar",
                2_879_990_053_341_782_397
            ),
            (
                "gameplay/gamemodes/driftcontest_029_nar",
                2_838_912_880_632_049_317
            ),
            (
                "gameplay/gamemodes/sprint_race_035_nar",
                2_727_428_630_761_356_406
            ),
            (
                "gameplay/gamemodes/circuitrace_005_nar",
                2_740_464_867_844_456_122
            ),
            (
                "gameplay/gamemodes/drifttrial_023_nar",
                2_690_550_489_176_281_482
            ),
            (
                "gameplay/gamemodes/time_trial_020_nar",
                2_357_013_514_779_745_870
            ),
        ]
    );
}
