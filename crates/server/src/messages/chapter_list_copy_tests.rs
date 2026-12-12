// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A second copy of the chapter files, written chapter by chapter: the story
//! lists the startup reads (`cli.rs`) must equal it element for element and
//! in order. It is not a pin of one server commit: it catches a chapter
//! file changed without this copy (and the reverse), a changed join order
//! and an entry that moved between chapters or lists.
//!
//! History: the expected values were first the flat lists of server
//! `780c3828`, copied before the lists were split into one file per chapter
//! (`messages/chapters/`); the joined lists equalled them at `27ba21f9`.
//! They are written here chapter by chapter, in the order the lists keep,
//! so that an entry added to one chapter changes that chapter's block only:
//! a lane that adds an entry to `chapters/<chapter>.rs` adds the same entry
//! to the block of that chapter below.
use super::chapters::Chapter;
use super::*;

/// Every chapter's expected entries, in the order of the joined lists.
const EXPECTED: &[Chapter] = &[
    // build01
    Chapter {
        delays: &[
            2_448_038_077_392_274_584,
            2_782_020_775_968_532_496,
            2_568_254_148_653_413_499,
            2_568_861_491_098_690_481,
            2_324_603_844_621_695_953,
        ],
        invitations: &[
            "gameplay/progression/messages/build_01_obj01_pho_invite_01",
            "gameplay/progression/messages/build_05_obj04_pho_invite_01",
        ],
        reminders: &[
            "gameplay/progression/messages/build_01_obj04_pho_reminder_01",
            "gameplay/progression/messages/build_01_obj05_pho_reminder_01",
        ],
        out_driving: &["gameplay/progression/messages/build_01_pho_invitefmv_01"],
        story_events: &[
            (
                "gameplay/gamemodes/sprint_race_007_nar",
                2_320_741_721_389_474_841,
            ),
            (
                "gameplay/gamemodes/sprint_race_034_nar",
                2_879_990_053_341_782_397,
            ),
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
    },
    // carstorage01
    Chapter {
        delays: &[2_709_483_386_695_924_130],
        gated_messages: &["gameplay/progression/messages/storage_01_pho_invite_1"],
        ..Chapter::named("gameplay/progression/missionchapters/carstorage01")
    },
    // speed01
    Chapter {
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
            "gameplay/progression/missionchapters/speed01",
            [
                "gameplay/progression/messages/speed_01_obj01_pho_feedback_won_lowrep_01",
                "gameplay/progression/messages/speed_01_obj01_pho_feedback_won_highrep_01",
                "gameplay/progression/messages/speed_01_obj01_pho_feedback_lost_highrep_01",
                "gameplay/progression/messages/speed_01_obj01_pho_feedback_lost_lowrep_01",
            ],
            2_484_506_579_056_881_212,
        )],
        ..Chapter::named("gameplay/progression/missionchapters/speed01")
    },
    // hotrods01
    Chapter {
        delays: &[2_488_982_683_883_503_312],
        gated_messages: &["gameplay/progression/messages/hotrods_01_pho_advice_2"],
        ..Chapter::named("gameplay/progression/missionchapters/hotrods01")
    },
    // speedlists01
    Chapter {
        delays: &[2_711_353_648_853_654_481],
        counts: &["gameplay/progression/messages/speedlist_01_pho_advice_1"],
        ..Chapter::named("gameplay/progression/missionchapters/speedlists01")
    },
    // style01 (round 35, lane seed: FMV02 Delay and StyleFMV02's invitation appended, proposal
    // mro-account-threads-in-the-narrative-windows section 1)
    Chapter {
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
    },
    // crew01
    Chapter {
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
    },
    // outlaw01
    Chapter {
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
    },
    // outlaw02
    Chapter {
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
    },
    // build02 (#409 round 37, lane build02; DRAFT STY-B02-001/002): `Obj01
    // Delay` (120 s) and `Obj01b Delay` (10 s). Official Amy Medium: 746 s
    // BuildFMV02, 866 s completions, 876.246 s flat 906 (flow 9 row 41291).
    // Its story event (lane timeattack, DRAFT EVT-TAK-001): `Obj01b Circuit
    // Race`'s TimeAttack_014_NAR (official flow 9 root 6413, row 74674).
    // The REP lull (lane lull, DRAFT STY-B02-004..006): `Rep lull Delay`
    // and `Obj02 Delay` (10 s each; official telemetry 1727 s and 2674 s)
    // and `Obj02 Time Trial + target speed`'s invitation (flat 396, flow 21
    // row 17269). `FMV Delay` (30 s; official telemetry 3293 s -> 3323 s,
    // flat 804 at +30,001 ms, flow 21 row 53974) before BuildFMV03.
    // The time trial (lane trials, DRAFT STY-B02-008..010):
    // `Obj02 Time Trial + target speed`'s time_trial_041_nar (official flow
    // 21 root 1815), `Obj03 Delay` (10 s, Delay #96) and `Obj03 Time
    // Trial`'s invitation (flat 907, flow 21 row 28505) and its story event
    // time_trial_042_nar (official root 4197).
    Chapter {
        delays: &[
            2_630_848_869_652_559_346,
            2_789_926_376_615_505_061,
            2_749_273_244_013_949_143,
            2_391_498_941_278_400_520,
            2_555_981_524_632_919_904,
            2_877_808_324_770_427_796,
        ],
        invitations: &[
            "gameplay/progression/messages/build_02_obj02_pho_invite_01",
            "gameplay/progression/messages/build_02_obj03_pho_invite_01",
        ],
        // Its garage FMV invitation (#409 round 37, lane garage: official
        // Amy Medium flow 21 flat 804, row 53974), with its composite.
        out_driving: &["gameplay/progression/messages/build_02_pho_invitefmv_01"],
        story_events: &[
            (
                "gameplay/gamemodes/timeattack_014_nar",
                2_646_352_708_348_953_195,
            ),
            (
                "gameplay/gamemodes/time_trial_041_nar",
                2_790_938_272_479_611_464,
            ),
            (
                "gameplay/gamemodes/time_trial_042_nar",
                2_872_098_137_033_055_154,
            ),
        ],
        ..Chapter::named("gameplay/progression/missionchapters/build02")
    },
    // dragrace01 (#409 gap 22, lane travis): `TravisIntroDelay` (120 s).
    Chapter {
        delays: &[2_324_061_522_921_597_822],
        ..Chapter::named("gameplay/progression/missionchapters/dragrace01")
    },
    // eddie01 (round 35, lane seed, proposal mro-account-threads-in-the-narrative-windows
    // section 2): TravisIntro's invitation.
    Chapter {
        invitations: &["gameplay/progression/messages/eddie_01_pho_invitefmv_01_x"],
        ..Chapter::named("gameplay/progression/missionchapters/eddie01")
    },
    // build03 (#409 round 37, lane build03; DRAFT STY-B03-001..003):
    // `Obj01_Delay` (120 s; official telemetry BuildFMV03 3655 s -> 3775 s,
    // flat 444 flow 21 row 73949) and `Obj03_Delay` (10 s; 4057 s -> 4067 s,
    // flat 309 row 88902); the narrative Gymkhana 022 (official 0xe5fa8f82)
    // is `Obj01_Gymkhana`'s story event.
    Chapter {
        // Lane dualrace: `FMV Delay` (120 s, 0x24b50da3d5f617ac; official
        // telemetry 4433 s -> 4553 s) and the out-driving garage invitation
        // (flat 200, flow 21 row 115534).
        delays: &[
            2_689_115_267_900_214_405,
            2_321_170_226_748_361_382,
            0x24b5_0da3_d5f6_17ac,
        ],
        invitations: &[
            "gameplay/progression/messages/build_03_obj01_pho_invite_01",
            "gameplay/progression/messages/build_03_obj03_pho_invite01_01",
        ],
        out_driving: &["gameplay/progression/messages/build_03_pho_invitefmv_01"],
        // Lane post309conn (DRAFT STY-B3D-009): fork #9 on the combined
        // objective's completion edge (below: Build 01 badresult asset #61;
        // at or above: flat 936, #67).
        counters: &[[
            "gameplay/progression/messages/build_01_obj03_pho_feedback02_badresult_01",
            "gameplay/progression/messages/build_03_obj03_pho_feedback02_01",
        ]],
        story_events: &[(
            "gameplay/gamemodes/gymkhana_022_nar",
            2_781_668_627_929_327_988,
        )],
        ..Chapter::named("gameplay/progression/missionchapters/build03")
    },
    // build04 (lane dualrace; DRAFT STY-B3D-006): the 10 s `Obj01` delay
    // after Build 03's garage movie (0x270a5704593396bd) and invitation 681
    // (official flow 21 row 138631, 10,088 ms after the movie's completion).
    Chapter {
        delays: &[0x270a_5704_5933_96bd],
        invitations: &["gameplay/progression/messages/build_04_obj01_pho_invite_01"],
        ..Chapter::named("gameplay/progression/missionchapters/build04")
    },
];

/// One list over every chapter, in order.
fn all<T: Copy + 'static>(list: impl Fn(&Chapter) -> &'static [T]) -> Vec<T> {
    EXPECTED
        .iter()
        .flat_map(|c| list(c).iter().copied())
        .collect()
}
/// One delay list as (chapter, ids) rows, without the chapters that have none.
fn rows(list: impl Fn(&Chapter) -> &'static [u64]) -> Vec<(&'static str, &'static [u64])> {
    EXPECTED
        .iter()
        .map(|c| (c.name, list(c)))
        .filter(|(_, ids)| !ids.is_empty())
        .collect()
}

#[test]
fn joined_story_delays_equal_the_lists_before_the_chapter_split() {
    let expected = rows(|c| c.delays);
    assert_eq!(STORY_DELAYS.to_vec(), expected);
    assert_eq!(runtime_story_delays().collect::<Vec<_>>(), expected);
    assert_eq!(HELD_STORY_DELAYS.to_vec(), rows(|c| c.held_delays));
    assert_eq!(GATED_DELAYS.to_vec(), all(|c| c.gated_delays));
}

#[test]
fn joined_message_lists_equal_the_lists_before_the_chapter_split() {
    assert_eq!(REMINDERS.to_vec(), all(|c| c.reminders));
    assert_eq!(ACTIVE_INVITATIONS.to_vec(), all(|c| c.invitations));
    assert_eq!(OUT_DRIVING.to_vec(), all(|c| c.out_driving));
    assert_eq!(OUT_DRIVING_COMPOSITE, EXPECTED[0].name);
    // Each chapter with an out-driving invitation has its garage composite.
    assert_eq!(
        OUT_DRIVING_COMPOSITES.to_vec(),
        EXPECTED
            .iter()
            .filter(|c| !c.out_driving.is_empty())
            .map(|c| c.name)
            .collect::<Vec<_>>()
    );
    // style01 (the drift trial's feedback) and outlaw02 (the time trial's
    // and the drift trial's results) select latched result messages.
    assert_eq!(RESULT_MESSAGES.to_vec(), all(|c| c.result_messages));
    // speed01 (Spike's circuit) selects a won feedback restrictor.
    assert_eq!(WON_FEEDBACK.to_vec(), all(|c| c.won_feedback));
    let selection = CHAPTER_SELECTION;
    assert_eq!(selection.gated.to_vec(), all(|c| c.gated_messages));
    assert_eq!(selection.thresholds.to_vec(), all(|c| c.thresholds));
    assert_eq!(selection.counts.to_vec(), all(|c| c.counts));
    assert_eq!(selection.restricted.to_vec(), all(|c| c.restricted));
    assert_eq!(selection.counters.to_vec(), all(|c| c.counters));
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
    assert_eq!(OPENING_STORY_EVENTS.to_vec(), all(|c| c.story_events));
}
