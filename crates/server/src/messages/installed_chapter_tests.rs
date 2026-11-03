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
    ] {
        assert_eq!(duration(objective), Duration::from_secs(seconds));
    }
}
