// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The four mission-chapter messages after the intro, resolved from the
//! installation exactly as the server selects them. Gated on
//! `AFTERHOURS_GAME_DIR`; without it the test prints "skipped" and passes
//! without asserting anything about the installation.
use super::*;
use nfs_content::{
    Options,
    assets::AssetIndex,
    messages::chapters::{Gate, Property},
};
use std::{path::Path, time::Duration};

const STORAGE: u32 = 357_169_693;
const SPEED_LOW: u32 = 1_071_300_928;
const SPEED_HIGH: u32 = 982_875_836;
const HOT_RODS: u32 = 478_333_702;
const SPEED_LISTS: u32 = 731_330_297;

// Spec: PHO-INV-001 (partly: checks the installed 480-second build01 objective delay; hearing the opening call requires the client)
#[test]
fn installed_chapter_senders_and_their_delay_objectives_resolve() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = AssetIndex::open(Path::new(&dir), &Options::default()).unwrap();
    let chapters = index.chapter_messages(&CHAPTER_SELECTION).unwrap();
    let normal = index.message_managers().unwrap().normal;
    let not = |g| Box::new(Gate::Not(Box::new(g)));
    // carstorage01 #12: And(TravisIntro #9 IsActive, Not(TravisIntro #10 Completed)).
    // hotrods01 #16: And(#14 IsActive, Not(Or(#15 Completed, #13 Completed))).
    let gates: Vec<_> = chapters
        .gated
        .iter()
        .map(|g| (g.hash, g.manager, g.gate.clone()))
        .collect();
    assert_eq!(
        gates,
        [
            (
                STORAGE,
                normal,
                Gate::And(
                    Box::new(Gate::Active(2_394_900_555_201_422_889)),
                    not(Gate::Completed(2_570_839_227_814_797_617)),
                )
            ),
            (
                HOT_RODS,
                normal,
                Gate::And(
                    Box::new(Gate::Active(2_545_510_122_426_016_499)),
                    not(Gate::Or(
                        Box::new(Gate::Completed(2_602_688_019_936_221_187)),
                        Box::new(Gate::Completed(2_576_440_948_758_495_633)),
                    )),
                )
            ),
        ]
    );
    // speed01 Obj1 behind MessageFork_AboveOrBelow: TotalScore < Int #128.
    let [fork] = chapters.thresholds.as_slice() else {
        panic!("one threshold fork")
    };
    assert_eq!(
        (fork.objective, fork.manager, fork.input, fork.threshold),
        (
            2_740_464_867_844_456_122,
            normal,
            Property::TotalRep,
            10_000
        )
    );
    assert_eq!(fork.hashes(), [SPEED_LOW, SPEED_HIGH]);
    // speedlists01 RobynIntro: NumberOfSpeedlistsCompleted compared with 0.
    let [count] = chapters.counts.as_slice() else {
        panic!("one count gate")
    };
    assert_eq!(
        (
            count.objective,
            count.manager,
            count.input,
            count.compare,
            count.hash
        ),
        (
            2_443_951_860_416_183_305,
            normal,
            Property::SpeedlistsCompleted,
            0,
            SPEED_LISTS
        )
    );
    // The server's message content accepts them (durable, unique).
    let content = Content::prepare(&mut index)
        .unwrap()
        .with_chapters(chapters)
        .unwrap();
    for (hash, flat) in [
        (STORAGE, 593),
        (SPEED_LOW, 153),
        (HOT_RODS, 553),
        (SPEED_LISTS, 465),
    ] {
        let message = content.catalog.by_hash(hash).unwrap();
        assert_eq!((message.flat, message.persisted), (flat, true));
    }
    // The chapter delay objectives: 60/120/180/240 s, started with build01's
    // 480 s delay when the intro completes (E1026: 1,307.8/1,367.9/1,427.7/
    // 1,487.7 s against the invitation at 1,727.8 s).
    let mut delays = Vec::new();
    for (chapter, ids) in STORY_DELAYS {
        delays.extend(
            index
                .objective_delays(chapter, &ids.iter().copied().collect())
                .unwrap(),
        );
    }
    let duration = |objective: u64| {
        delays
            .iter()
            .find(|d| d.objective == objective)
            .unwrap()
            .duration
    };
    for (objective, seconds) in [
        (2_448_038_077_392_274_584, 480),
        (2_709_483_386_695_924_130, 60),
        (2_394_195_610_499_054_896, 120),
        (2_488_982_683_883_503_312, 180),
        (2_711_353_648_853_654_481, 240),
        // build01 Obj05 Delay and FMV Delay; style01 FMV01 Delay.
        (2_568_861_491_098_690_481, 120),
        (2_324_603_844_621_695_953, 120),
        (2_385_863_765_285_810_382, 900),
        // outlaw01 Obj01/Obj02/Obj03 Delay; outlaw02 Obj01/Obj02/Obj05/FMV Delay
        // (#409, research note "Pursuit specification" section 5).
        (2_820_477_066_109_024_165, 5),
        (2_748_999_098_179_995_301, 60),
        (2_795_448_027_163_298_105, 60),
        (2_838_802_512_618_236_442, 120),
        (2_478_344_332_022_739_250, 60),
        (2_698_846_870_108_984_457, 60),
        (2_637_919_909_798_882_945, 30),
    ] {
        assert_eq!(duration(objective), Duration::from_secs(seconds));
    }
    // The direct invitations and the objectives whose activation sends
    // them: build01 Obj01 Delay's successor, Obj05 Sprint and style01
    // StyleFMV01; outlaw01's two chases and OutlawFMV01, outlaw02's
    // roadblock escape, drift trial and OutlawFMV02 (installed senders read
    // 2026-12-04).
    let invitations = index
        .active_objective_messages(
            &ACTIVE_INVITATIONS
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        )
        .unwrap();
    let mut sent: Vec<_> = invitations
        .iter()
        .map(|i| (i.hash, i.objective, i.manager))
        .collect();
    sent.sort_unstable();
    let normal = index.message_managers().unwrap().normal;
    assert!(sent.contains(&(25_623_918, 2_727_428_630_761_356_406, normal)));
    assert!(sent.contains(&(1_467_366_508, 2_805_556_753_615_123_311, normal)));
    let objectives: std::collections::BTreeSet<u64> =
        invitations.iter().map(|i| i.objective).collect();
    for objective in [
        2_320_941_771_764_199_010,
        2_816_389_300_434_692_546,
        2_338_785_489_129_819_202,
        2_566_646_229_725_851_176,
        2_866_680_567_972_885_865,
        2_808_749_161_719_485_658,
    ] {
        assert!(objectives.contains(&objective), "{objective}");
    }
    // style01's contest and trial invitations (#409, gap 5) make 12; crew01's
    // touge invitation and video message (gap 6) make 14; speed01's sprint
    // invitation (#409, gap 3) makes 15; style01's StyleFMV02 invitation and
    // eddie01's TravisIntro invitation (round 35, proposal mro-account-threads-
    // in-the-narrative-windows sections 1 and 2) make 17; build02's
    // `Obj02 Time Trial + target speed` invitation (flat 396, lane lull,
    // DRAFT STY-B02-006) makes 18; `Obj03 Time Trial`'s invitation (flat
    // 907, lane trials, DRAFT STY-B02-010) makes 19; build03's `Obj01_Gymkhana`
    // (flat 444) and combined objective (flat 309) invitations (DRAFT
    // STY-B03-001 and STY-B03-003) make 21; build04's first invitation
    // (flat 681, lane dualrace, DRAFT STY-B3D-006) makes 22.
    assert!(sent.iter().any(
        |&(_, objective, manager)| objective == 2_790_938_272_479_611_464 && manager == normal
    ));
    assert!(sent.contains(&(731_083_822, 2_872_098_137_033_055_154, normal)));
    for (hash, objective) in [
        (
            1_432_086_447,
            crate::messages::chapters::build03::OBJ01_GYMKHANA,
        ),
        (20_158_078, crate::messages::chapters::build03::OBJ03),
        (284_735_212, crate::messages::chapters::build04::OBJ01),
    ] {
        assert!(sent.contains(&(hash, objective, normal)), "{objective}");
    }
    assert_eq!(sent.len(), 22);
    // The gated reminders: unconnected overrides, RandomFloat(1200, 1800),
    // gate = objective active and one of its invitations read.
    let reminders = index
        .reminder_messages(&REMINDERS.iter().map(|name| (*name).to_owned()).collect())
        .unwrap();
    let mut hashes: Vec<_> = reminders.iter().map(|r| r.hash).collect();
    hashes.sort_unstable();
    // style01's two reminders (#409, gap 5): 1_075_863_980 (Obj02) and
    // 2_013_647_341 (Obj01), the installed HashIds; outlaw02's two
    // (#409, Outlaw 02 tail): 441_182_600 (Obj05) and 597_229_227 (Obj02).
    assert_eq!(
        hashes,
        [
            441_182_600,
            597_229_227,
            1_075_863_980,
            1_554_746_319,
            1_646_830_351,
            2_013_647_341,
            2_103_489_534
        ]
    );
    use nfs_content::progression::conditions::Fact;
    for reminder in &reminders {
        assert_eq!((reminder.min, reminder.max), (1200., 1800.));
        let facts: Vec<_> = reminder.gate.facts().collect();
        let active: Vec<_> = facts
            .iter()
            .filter_map(|f| match f {
                Fact::Active(id) => Some(*id),
                _ => None,
            })
            .collect();
        let read = facts
            .iter()
            .filter(|f| matches!(f, Fact::MessageRead { .. }))
            .count();
        let (objective, invitations) = match reminder.hash {
            // build01 Obj04 reminder: the three Obj04 invitations.
            1_646_830_351 => (2_838_912_880_632_049_317, 3),
            // build01 Obj05 reminder: build_05_obj04_pho_invite_01.
            1_554_746_319 => (2_727_428_630_761_356_406, 1),
            // style01 Obj01 reminder #9: Obj01 Drift Contest, fork #21's
            // two invitations.
            2_013_647_341 => (2_518_890_563_418_756_813, 2),
            // style01 Obj02 reminder #17: Obj02 Drift Trial, fork #8's two
            // invitations.
            1_075_863_980 => (2_493_080_601_309_776_656, 2),
            // outlaw02 Obj05 reminder (#86): outlaw_02_obj05_msg_invite_01.
            441_182_600 => (2_866_680_567_972_885_865, 1),
            // outlaw02 Obj02 reminder (#89): the two time-trial invitations.
            597_229_227 => (2_357_013_514_779_745_870, 2),
            // speed01 Obj1 high-REP reminder: the two Obj1 invitations.
            _ => (2_740_464_867_844_456_122, 2),
        };
        assert_eq!(active, [objective], "{}", reminder.hash);
        assert_eq!(read, invitations, "{}", reminder.hash);
        // Open only with the objective active and an invitation read.
        let open = |active: bool, read: bool| {
            reminder
                .gate
                .evaluate(|f| {
                    Some(match f {
                        Fact::Active(_) => active,
                        Fact::MessageRead { .. } => read,
                        _ => false,
                    })
                })
                .unwrap()
        };
        assert!(open(true, true) && !open(true, false) && !open(false, true));
        // E1288 story-save 3.3: the context reporter's referer is the
        // objective's own; the categories are its result rule's single
        // chapter category (build_01_obj04, build_01_obj05, speed_01_obj01).
        assert_eq!(reminder.objective, objective, "{}", reminder.hash);
        let rules = index
            .objective_results(&std::collections::BTreeSet::from([objective]))
            .unwrap();
        let [rule] = rules.as_slice() else {
            panic!("one result rule")
        };
        assert_eq!(reminder.categories, rule.categories, "{}", reminder.hash);
        assert_eq!(reminder.categories.len(), 1, "{}", reminder.hash);
    }
    let categories: std::collections::BTreeSet<_> =
        reminders.iter().map(|r| r.categories.clone()).collect();
    assert_eq!(
        categories.len(),
        7,
        "each reminder has its own chapter category"
    );
    let content = Content::prepare(&mut index)
        .unwrap()
        .with_reminders(reminders)
        .unwrap();
    assert_eq!(content.reminders.len(), 7);
}

/// Crew 01 stage wiring (#409), resolved from the installation as the server
/// selects it: crew01's four timers, restrictor #52, the Obj02 counter fork
/// and outlaw01's gated `FMVGate` timer. Installed `missionchapters/crew01`
/// rows are cited by node; official timings are Manu Easy (StyleFMV01
/// completion 122.981 s; flat 223 at 963.094 s, flat 808 at 303.001 s).
#[test]
fn installed_crew01_stage_wiring_resolves() {
    use nfs_content::messages::chapters::{Member, Trigger};
    use nfs_content::progression::results::Compare;
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = AssetIndex::open(Path::new(&dir), &Options::default()).unwrap();
    const STYLE_FMV01: u64 = 2_805_556_753_615_123_311;
    const STYLE_DRIFT_CONTEST: u64 = 2_518_890_563_418_756_813;
    const CREW_OBJ01_DELAY: u64 = 2_695_293_771_330_722_334;
    const CREW_DRIFT_TRIAL: u64 = 2_690_550_489_176_281_482;
    const CREW_TIME_TRIAL: u64 = 2_654_792_359_488_378_079;
    const FMV_GATE: u64 = 2_703_073_839_509_526_730;
    const OUTLAW_OBJ03: u64 = 2_816_389_300_434_692_546;
    // (a) crew01 #66/#35 840 s, #67/#33, #61/#34 and #65/#36 10 s each,
    // all run since the thread after the drift trial is built (#409, gap 6;
    // they were held before).
    assert!(
        !HELD_STORY_DELAYS
            .iter()
            .any(|(chapter, _)| chapter.ends_with("/crew01"))
    );
    let (_, crew) = STORY_DELAYS
        .iter()
        .find(|(chapter, _)| chapter.ends_with("/crew01"))
        .unwrap();
    assert_eq!(
        *crew,
        [
            CREW_OBJ01_DELAY,
            2_312_280_903_485_256_741,
            2_709_211_797_915_522_864,
            2_854_810_215_125_104_838,
        ]
    );
    let delays = index
        .objective_delays(
            "gameplay/progression/missionchapters/crew01",
            &crew.iter().copied().collect(),
        )
        .unwrap();
    let seconds: Vec<_> = delays
        .iter()
        .map(|d| (d.objective, d.duration.as_secs_f64()))
        .collect();
    assert_eq!(
        seconds,
        [
            (2_312_280_903_485_256_741, 10.),
            (CREW_OBJ01_DELAY, 840.),
            (2_709_211_797_915_522_864, 10.),
            (2_854_810_215_125_104_838, 10.),
        ]
    );
    // The 840 s timer's activation is StyleFMV01's completion, across the
    // progression interface (style01 -42575915 -> crew01 -69246615); FMVGate
    // activates on outlaw01 Obj03's completion.
    let catalog: serde_json::Value = serde_json::from_slice(
        &nfs_content::progression::build(&mut index, &"00".repeat(32)).unwrap(),
    )
    .unwrap();
    let activation = |id: u64| {
        catalog["restoration"]["branches"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|b| b["objectives"].as_array().unwrap())
            .find(|o| o["id"] == id)
            .map(|o| o["active"].clone())
            .unwrap()
    };
    assert_eq!(
        activation(CREW_OBJ01_DELAY),
        serde_json::json!({ "completed": STYLE_FMV01 })
    );
    assert_eq!(
        activation(CREW_DRIFT_TRIAL),
        serde_json::json!({ "completed": CREW_OBJ01_DELAY })
    );
    assert_eq!(
        activation(FMV_GATE),
        serde_json::json!({ "completed": OUTLAW_OBJ03 })
    );
    // (b) restrictor #52: highrep #92 on And #31 (In1 = interface 1839700569
    // = style01 #99 Obj01 Drift Contest Completed, In2 = Obj01 Drift trial
    // IsActive); invite01_01 #91 through delayedobjectiveisactive #11 (5 s).
    let chapters = index.chapter_messages(&CHAPTER_SELECTION).unwrap();
    let normal = index.message_managers().unwrap().normal;
    let [group] = chapters.restricted.as_slice() else {
        panic!("one restrictor group")
    };
    assert_eq!((group.objective, group.manager), (CREW_DRIFT_TRIAL, normal));
    let [highrep, invite] = group.members.as_slice() else {
        panic!("two members")
    };
    assert_eq!(
        highrep.trigger,
        Trigger::Gate(Gate::And(
            Box::new(Gate::Completed(STYLE_DRIFT_CONTEST)),
            Box::new(Gate::Active(CREW_DRIFT_TRIAL)),
        ))
    );
    assert_eq!(
        invite.trigger,
        Trigger::DelayedActive(Duration::from_secs(5))
    );
    // (c) Obj02 fork #9: Int #47 (0, +1) on ScoreResultFilter #70 (position
    // == 1) of reporter #59, which completes Obj01; Target = interface
    // field -141474860, unbound, `Int32 1`.
    // Two counter forks: this one and build03's completion-edge fork #9
    // (`build03_dual_race_tests`).
    assert_eq!(chapters.counters.len(), 2);
    let fork = chapters
        .counters
        .iter()
        .find(|f| f.objective == CREW_TIME_TRIAL)
        .expect("crew01 counter fork");
    assert_eq!(
        (fork.edge, fork.counter.counted),
        (
            nfs_content::messages::chapters::Edge::Activated,
            nfs_content::messages::chapters::Counted::Completing
        )
    );
    assert_eq!(
        (fork.objective, fork.manager, fork.threshold),
        (CREW_TIME_TRIAL, normal, 1)
    );
    assert_eq!(fork.counter.objective, CREW_DRIFT_TRIAL);
    assert_eq!((fork.counter.initial, fork.counter.step), (0, 1), "Int #47");
    assert_eq!(
        fork.counter.requirement.tag,
        "gameplay/scoring/scoretags/positionscoretag"
    );
    assert_eq!(fork.counter.requirement.any, [(Compare::Equal, 1)]);
    assert_eq!(
        (fork.choose(0), fork.choose(1)),
        (fork.below, fork.at_or_above)
    );
    // The flats of the official catalogue: 223 highrep (Manu Easy 963.094 s),
    // 600 invite01_01 (never observed), 556 badresult and 394 goodresult
    // (joined on the PC).
    let content = Content::prepare(&mut index)
        .unwrap()
        .with_chapters(chapters.clone())
        .unwrap();
    let flat = |hash: u32| {
        let m = content.catalog.by_hash(hash).unwrap();
        assert!(m.persisted);
        m.flat
    };
    let Member { hash: high, .. } = highrep;
    assert_eq!((flat(*high), flat(invite.hash)), (223, 600));
    assert_eq!((flat(fork.below), flat(fork.at_or_above)), (556, 394));
    // One member of each group may be stored, never two.
    assert_eq!(
        content.conditional_hashes(CREW_DRIFT_TRIAL, Manager::Normal),
        Some(vec![*high, invite.hash])
    );
    assert_eq!(
        content.conditional_hashes(CREW_TIME_TRIAL, Manager::Normal),
        Some(fork.hashes().to_vec())
    );
    // (c) drifttrial_023_nar's objective: reporter #59 completes Obj01 on
    // any reported result; the extra #70 link is the counter's.
    let rules = index
        .objective_results(&std::collections::BTreeSet::from([CREW_DRIFT_TRIAL]))
        .unwrap();
    let [rule] = rules.as_slice() else {
        panic!("one result rule")
    };
    assert!(rule.requirement.is_none() && rule.feedback.is_empty());
    assert!(
        crate::event_logic::request::OPENING_STORY_EVENTS
            .contains(&("gameplay/gamemodes/drifttrial_023_nar", CREW_DRIFT_TRIAL))
    );
    // (d) outlaw01 FMVGate: PropertyGate #19 opened by progression
    // CompareBool #75 on StyleFMV01 Completed, Delay #37 180 s.
    let gated = index
        .objective_gated_delays(&GATED_DELAYS.into_iter().collect())
        .unwrap();
    assert_eq!(
        gated,
        [nfs_content::progression::delays::GatedDelay {
            objective: FMV_GATE,
            opener: STYLE_FMV01,
            duration: Duration::from_secs(180),
        }]
    );
}

/// outlaw02's `Obj02 Delay` (#409) runs, and the session sends the
/// invitation of the objective it activates, `EVENT: Obj02 Time trial`
/// (TT020_nar): `outlaw_02_obj02_msg_invite_01`, flat 611, the
/// NotRecommended member of its `messagefork_recommended` restrictor pair,
/// on the normal manager. Official MRO: the delay completes and the
/// invitation arrives in the activation row (2,822.779 s, row 146519).
#[test]
fn installed_outlaw02_obj02_delay_runs_with_its_time_trial_invitation() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = AssetIndex::open(Path::new(&dir), &Options::default()).unwrap();
    const OBJ02_DELAY: u64 = 2_478_344_332_022_739_250;
    let run: Vec<(&str, u64)> = runtime_story_delays()
        .flat_map(|(chapter, ids)| ids.iter().map(move |id| (chapter, *id)))
        .collect();
    assert!(
        run.contains(&("gameplay/progression/missionchapters/outlaw02", OBJ02_DELAY)),
        "outlaw02 Obj02 Delay is not run"
    );
    let delays = index
        .objective_delays(
            "gameplay/progression/missionchapters/outlaw02",
            &[OBJ02_DELAY].into_iter().collect(),
        )
        .unwrap();
    assert_eq!(delays.len(), 1);
    assert_eq!(delays[0].duration, Duration::from_secs(60));
    let invitations = index
        .active_objective_messages(
            &ACTIVE_INVITATIONS
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        )
        .unwrap();
    let content = Content::prepare(&mut index).unwrap();
    let flat611: Vec<_> = invitations
        .iter()
        .filter(|i| content.catalog.by_hash(i.hash).map(|m| m.flat) == Some(611))
        .collect();
    let normal = index.message_managers().unwrap().normal;
    let [time_trial] = flat611.as_slice() else {
        panic!("one flat 611 invitation: {flat611:?}")
    };
    assert_eq!(time_trial.manager, normal);
    // `EVENT: Obj02 Time trial` (outlaw02 #71, StableUniqueId #27).
    assert_eq!(time_trial.objective, 2_357_013_514_779_745_870);
    assert_eq!(time_trial.hash, 510_938_056);
}
