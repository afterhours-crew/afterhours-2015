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

#[test]
fn installed_chapter_senders_and_their_delay_objectives_resolve() {
    let Some(dir) = std::env::var_os("AFTERHOURS_GAME_DIR") else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR is not set");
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
    ] {
        assert_eq!(duration(objective), Duration::from_secs(seconds));
    }
    // The three direct invitations and the objectives whose activation
    // sends them: build01 Obj01 Delay's successor, Obj05 Sprint and
    // style01 StyleFMV01.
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
    assert_eq!(sent.len(), 3);
    // The gated reminders: unconnected overrides, RandomFloat(1200, 1800),
    // gate = objective active and one of its invitations read.
    let reminders = index
        .reminder_messages(&REMINDERS.iter().map(|name| (*name).to_owned()).collect())
        .unwrap();
    let mut hashes: Vec<_> = reminders.iter().map(|r| r.hash).collect();
    hashes.sort_unstable();
    assert_eq!(hashes, [1_554_746_319, 1_646_830_351, 2_103_489_534]);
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
        3,
        "each reminder has its own chapter category"
    );
    let content = Content::prepare(&mut index)
        .unwrap()
        .with_reminders(reminders)
        .unwrap();
    assert_eq!(content.reminders.len(), 3);
}
