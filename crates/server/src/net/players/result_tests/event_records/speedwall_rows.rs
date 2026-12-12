// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The durable speed-wall row of an owned finish in every wall layout,
//! through the production completion path (E1288 durable rows): narrative
//! variants, failed trial targets, repeats and a retried credit.
use super::*;
use nfs_services::speedwall::Layout;
use std::collections::BTreeMap;

/// An own row's integer and float maps.
type Own = (Vec<(String, i32)>, Vec<(String, f32)>);

/// Constructed event IDs: the djb2-xor record IDs of the installed names
/// (E1288 §2.4: spike-easy `circuitrace_005_nar` reports under 1147539069,
/// mro-easy `drifttrial_023_nar` under 1534265008).
const CIRCUIT: u32 = 1_147_539_069;
const CIRCUIT_NAR: u32 = 229_180_895;
const TRIAL: u32 = 1_534_265_008;
const TRIAL_NAR: u32 = 1_444_455_122;
const CONTEST: u32 = 1_379_704_652;

/// A constructed event under `id` with its wall's layout. The family's
/// placing rules are the fixture's (or the circuit's), so a Score layout
/// takes its placing from the finish.
fn wall_content(id: &str, layout: Layout) -> crate::event_logic::Content {
    let mut event = crate::event_logic::tests::event();
    if layout == Layout::TimeRepPosition {
        event.game_mode.layout.blueprint = crate::event_logic::request::CIRCUIT_MODE.into();
    }
    event.game_mode_id = id.into();
    event.rewards = nfs_content::events::Rewards {
        cash: 2000,
        rep: 9000,
    };
    event.placement_rewards = Some([event.rewards; 4]);
    let map = NarrativeEventMap::from_pairs([(CIRCUIT_NAR, CIRCUIT), (TRIAL_NAR, TRIAL)]).unwrap();
    crate::event_logic::Content::new(event, format!("constructed {layout:?} wall"), layout)
        .unwrap()
        .with_speedwall_event(&map)
}

/// The finish's Speedwall progress as `event_speedwall` builds it: the
/// ranked stat of the layout, 0 in the other field.
fn progress_of(
    content: &crate::event_logic::Content,
    finish: crate::event_logic::Finish,
    rep: f32,
) -> nfs_world::speedwall::Progress {
    let timed = content.wall_layout().timed();
    nfs_world::speedwall::Progress {
        score_bits: if timed {
            0
        } else {
            (finish.score.unwrap_or(0) as f32).to_bits()
        },
        time_ms_bits: if timed {
            (finish.race_ms as f32).to_bits()
        } else {
            0
        },
        rep_bits: rep.to_bits(),
        position: content.speedwall_position(finish).unwrap(),
        event_id: content.speedwall_event(),
        vehicle: b"constructed_car".to_vec(),
    }
}

fn run(position: i32, race_ms: i32, score: Option<i32>) -> crate::event_logic::Finish {
    crate::event_logic::Finish {
        score,
        race_ms,
        position,
        participants: 4,
    }
}

impl Case {
    /// One owned finish committed with its progress; `None` progress is a
    /// finish that reported nothing to the wall.
    async fn commit(
        &self,
        content: &crate::event_logic::Content,
        ordinal: u64,
        finish: crate::event_logic::Finish,
        rep: Option<f32>,
    ) -> AwardRequest {
        let progress = rep.map(|rep| progress_of(content, finish, rep));
        let award = self
            .listener
            .event_completion(
                content,
                self.participant,
                ordinal,
                finish,
                0,
                progress.as_ref(),
            )
            .unwrap()
            .unwrap();
        self.profile
            .credit_for_test(&award, Timestamp(100 + ordinal))
            .await
            .unwrap();
        award
    }
    /// The own rows by wall (stat type 1): integer and float maps.
    fn walls(&self) -> BTreeMap<u32, Own> {
        let snapshot = self.repository.snapshot(self.account).unwrap();
        let current =
            nfs_services::speedwall::Current::from_snapshot(self.account, &snapshot).unwrap();
        nfs_services::speedwall::State::new(self.account, vec![])
            .unwrap()
            .with_current(&current)
            .unwrap()
            .rows()
            .iter()
            .filter(|r| r.stat_type == 1)
            .map(|r| {
                (
                    r.speed_wall_id,
                    (
                        r.integers.clone(),
                        r.floats
                            .iter()
                            .map(|(k, v)| (k.clone(), f32::from_bits(*v)))
                            .collect(),
                    ),
                )
            })
            .collect()
    }
}

fn ints(attempts: i32, position: Option<i32>) -> Vec<(String, i32)> {
    let mut ints = vec![("Attempts".to_owned(), attempts)];
    ints.extend(position.map(|p| ("Position".to_owned(), p)));
    ints
}
fn floats(rep: f32, name: &str, value: f32) -> Vec<(String, f32)> {
    vec![("REP".to_owned(), rep), (name.to_owned(), value)]
}

/// E1288 §2.4: the narrative variants of a circuit and a drift trial report
/// under their standard event and count on its wall (spike-easy
/// `circuitrace_005_nar` then `circuitrace_005`: Attempts 0 -> 1 -> 2; mro-easy
/// `drifttrial_023_nar`: 0 -> 1). No row exists under a narrative ID.
#[tokio::test]
async fn narrative_finishes_commit_the_standard_wall() {
    let c = case();
    let story = wall_content(
        "gameplay/gamemodes/circuitrace_005_nar",
        Layout::TimeRepPosition,
    );
    assert_eq!(story.record_id(), CIRCUIT_NAR);
    let normal = wall_content(
        "gameplay/gamemodes/circuitrace_005",
        Layout::TimeRepPosition,
    );
    assert_eq!(normal.record_id(), CIRCUIT);
    let award = c
        .commit(&story, 1, run(2, 138_494, None), Some(20_000.))
        .await;
    assert_eq!(award.event.unwrap().event_id, CIRCUIT);
    c.commit(&normal, 2, run(1, 130_597, None), Some(25_000.))
        .await;
    let trial = wall_content("gameplay/gamemodes/drifttrial_023_nar", Layout::ScoreRep);
    assert_eq!(trial.record_id(), TRIAL_NAR);
    let award = c
        .commit(&trial, 3, run(1, 120_000, Some(32_670)), Some(21_227.))
        .await;
    assert_eq!(award.event.unwrap().event_id, TRIAL);
    let walls = c.walls();
    assert_eq!(
        walls,
        [
            (
                CIRCUIT,
                (ints(2, Some(1)), floats(25_000., "Time", 130_597.))
            ),
            (TRIAL, (ints(1, None), floats(21_227., "Score", 32_670.))),
        ]
        .into()
    );
    assert!(!walls.contains_key(&CIRCUIT_NAR) && !walls.contains_key(&TRIAL_NAR));
}

/// E1288 §2.3: a missed time-trial target still counts (spike-easy
/// `time_trial_032` 0 -> 1 -> 2 -> 3 over a beaten, a missed and a beaten
/// run); a first-ever missed run creates the row with its time. A finish
/// that reported no progress commits no row and no attempt.
#[tokio::test]
async fn a_failed_trial_counts_and_a_finish_without_progress_does_not() {
    let c = case();
    let trial = family_content(crate::event_logic::Family::TimeTrial);
    let wall = trial.standard_event();
    // Target 100 s: 127.293 s misses it (position 0).
    let missed = run(1, 127_293, None);
    assert_eq!(trial.speedwall_position(missed).unwrap(), 0);
    let award = c.commit(&trial, 1, missed, Some(0.)).await;
    assert_eq!(award.event.as_ref().unwrap().layout, Layout::TimeRep);
    // The missed run is paid its failed REP (E1288 O5).
    assert_eq!(award.credit.total, 1_500);
    assert_eq!(
        c.walls()[&wall],
        (ints(1, None), floats(0., "Time", 127_293.))
    );
    c.commit(&trial, 2, run(1, 88_528, None), Some(21_843.))
        .await;
    c.commit(&trial, 3, run(1, 88_862, None), Some(21_000.))
        .await;
    assert_eq!(
        c.walls()[&wall],
        (ints(3, None), floats(21_843., "Time", 88_528.))
    );
    // A bust or quit reports no progress: the credit commits without a row.
    let bare = c.commit(&trial, 4, run(1, 70_000, None), None).await;
    assert_eq!(bare.event.unwrap().speedwall, None);
    assert_eq!(
        c.walls()[&wall],
        (ints(3, None), floats(21_843., "Time", 88_528.))
    );
}

/// E1288 §2.3: replaying an event from its results counts every finish
/// (E1026 `driftcontest_029`: 4th, 1st, 1st -> Attempts 0 -> 1 -> 2 -> 3), and
/// a credit retried after the session dropped before the reply (the same
/// completion batch, on a new account binding) counts once.
#[tokio::test]
async fn replays_count_every_finish_and_a_retried_credit_counts_once() {
    let c = case();
    let contest = wall_content(
        "gameplay/gamemodes/driftcontest_029",
        Layout::ScoreRepPosition,
    );
    assert_eq!(contest.standard_event(), CONTEST);
    c.commit(&contest, 1, run(4, 120_000, Some(107)), Some(1_666.))
        .await;
    c.commit(&contest, 2, run(1, 120_000, Some(49_383)), Some(18_069.))
        .await;
    let last = c
        .commit(&contest, 3, run(1, 120_000, Some(52_970)), Some(10_939.))
        .await;
    let expected = (ints(3, Some(1)), floats(18_069., "Score", 52_970.));
    assert_eq!(c.walls()[&CONTEST], expected);
    // The same batch again, on this binding and on a fresh one.
    c.profile
        .credit_for_test(&last, Timestamp(200))
        .await
        .unwrap();
    let inventory = Arc::new(nfs_world::items::InventoryCatalog::new([], vec![]).unwrap());
    let rebound = Service::new(c.repository.clone(), inventory)
        .with_persistent(tables())
        .bind(c.account);
    rebound
        .credit_for_test(&last, Timestamp(201))
        .await
        .unwrap();
    assert_eq!(c.walls()[&CONTEST], expected);
    assert_eq!(c.events(), [(CONTEST, 3, 0)]);
}

/// Earlier builds kept drift corners in a three-column table no reply read.
/// The account read folds them into the Score-and-REP walls once, with each
/// installed corner's event REP (E1288: REP 500 on every official corner
/// row), so the client's 2050/20 for a corner wall finds the own row.
#[tokio::test]
async fn an_account_read_folds_legacy_corner_rows_into_the_score_walls() {
    use nfs_services::{persistent::key, speedwall::records::LEGACY_CORNER_TABLE};
    use nfs_storage::tables::{Table, Value};
    let c = case();
    let corner = 1_093_714_997;
    let snapshot = c.repository.snapshot(c.account).unwrap();
    let legacy = Table {
        rows: [(
            u64::from(corner),
            [
                (key("Attempts"), Value::Int(2)),
                (key("Score"), Value::Int(15_678)),
                (key("Vehicle"), Value::String("constructed_car".into())),
            ]
            .into(),
        )]
        .into(),
    };
    c.repository
        .apply(
            c.account,
            &nfs_storage::Batch {
                id: 7,
                expected_generation: snapshot.generation,
                ops: vec![nfs_storage::Op::SetTable(key(LEGACY_CORNER_TABLE), legacy)],
            },
            Timestamp(5),
        )
        .unwrap();
    // Without the installed corners nothing moves and no row is served.
    c.profile.current_speedwall(Timestamp(6)).await.unwrap();
    assert!(c.walls().is_empty());
    let profile = c.profile.clone().with_corner_walls([(corner, 500)].into());
    profile.current_speedwall(Timestamp(7)).await.unwrap();
    assert_eq!(
        c.walls(),
        [(corner, (ints(2, None), floats(500., "Score", 15_678.)))].into()
    );
    let after = c.repository.snapshot(c.account).unwrap();
    assert!(after.tables[&key(LEGACY_CORNER_TABLE)].rows.is_empty());
    // A second read changes nothing.
    profile.current_speedwall(Timestamp(8)).await.unwrap();
    assert_eq!(c.repository.snapshot(c.account).unwrap(), after);
}

/// A time attack's speed wall records the driver's best lap, the lap its
/// results present as field 24, not the 180 s EventTime the race lasted.
/// OBSERVED (official Amy Medium after the narrative `timeattack_014`):
/// registry 93 at row 85850 names the standard event 3837778086 with time
/// 24934 ms and position 1, which is result field 24 at row 85283; the
/// official E1288 amy-medium wall then shows 25,203 -> 24,934 -> 24,823, the
/// best laps. Both installed variants report under the standard wall, on the
/// wire (the Speedwall progress) and in the stored best row; a slower later
/// lap keeps the best. A lapless finish keeps the race time (open: no
/// official lapless sample). Installed content (`AFTERHOURS_GAME_DIR`).
// Proposal: specs/proposals/time-attack-wall-time-and-lap-board.md, TAK-WALL-001.
#[tokio::test]
async fn a_time_attack_s_speed_wall_records_the_best_lap_on_the_wire_and_in_the_stored_row() {
    let Some(mut installed) = crate::event_logic::installed_tests::installed() else {
        return;
    };
    const STORY: &str = "gameplay/gamemodes/timeattack_014_nar";
    const ORDINARY: &str = "gameplay/gamemodes/timeattack_014";
    const STANDARD: u32 = 3_837_778_086;
    let prepared = installed.prepare(&[STORY, ORDINARY]);
    let content = |id: &str| {
        prepared
            .contents()
            .find(|c| c.event().game_mode_id == id)
            .unwrap_or_else(|| panic!("{id} prepared"))
            .clone()
    };
    let c = case();
    let (raced, car) = crate::net::players::events::tests::speedwall::raced_listener();
    // (variant, opponents + 1, best lap, stored best time afterwards)
    for (ordinal, (id, joined, lap, best)) in [
        (STORY, 4, 25_203, 25_203.),
        (ORDINARY, 3, 24_934, 24_934.),
        (STORY, 4, 26_000, 24_934.),
    ]
    .into_iter()
    .enumerate()
    {
        let content = content(id);
        let finish = run(1, 180_000, None);
        let finish = crate::event_logic::Finish {
            participants: joined,
            ..finish
        };
        let property = content
            .presented_lap()
            .expect("a time attack presents its lap");
        let properties: BTreeMap<_, _> = [(property.clone(), lap)].into();
        let results = crate::event_logic::Results {
            finish,
            properties: &properties,
            awards: None,
        };
        assert_eq!(content.wall_time_ms(results), lap, "{id}");
        let progress = raced
            .event_speedwall(&content, &raced.players, car, results)
            .unwrap()
            .expect("a raced car reports progress");
        assert_eq!(
            f32::from_bits(progress.time_ms_bits),
            lap as f32,
            "{id}: wire time"
        );
        assert_eq!(progress.score_bits, 0, "{id}");
        assert_eq!(
            (progress.event_id, progress.position),
            (STANDARD, 1),
            "{id}"
        );
        let award = c
            .listener
            .event_completion(
                &content,
                c.participant,
                ordinal as u64 + 1,
                finish,
                0,
                Some(&progress),
            )
            .unwrap()
            .unwrap();
        let event = award.event.as_ref().unwrap();
        assert_eq!(event.event_id, STANDARD, "{id}");
        assert_eq!(
            event.speedwall,
            Some(
                nfs_services::speedwall::Circuit {
                    time_ms: lap as u32,
                    rep: f32::from_bits(progress.rep_bits) as i32,
                    position: 1,
                    vehicle: "ID_CAR_CONSTRUCTED_SHORT_NAME".into(),
                }
                .into()
            ),
            "{id}: the completion's row"
        );
        c.profile
            .credit_for_test(&award, Timestamp(100 + ordinal as u64))
            .await
            .unwrap();
        let (ints, floats) = &c.walls()[&STANDARD];
        assert_eq!(
            ints,
            &[
                ("Attempts".to_owned(), ordinal as i32 + 1),
                ("Position".to_owned(), 1)
            ],
            "{id}"
        );
        assert_eq!(
            floats.iter().find(|(k, _)| k == "Time").map(|(_, v)| *v),
            Some(best),
            "{id}: the stored best time"
        );
        // Without a completed lap the race time stays (open).
        let empty = BTreeMap::new();
        let lapless = crate::event_logic::Results {
            properties: &empty,
            ..results
        };
        assert_eq!(content.wall_time_ms(lapless), 180_000, "{id}");
    }
    assert_eq!(c.walls().len(), 1, "one standard wall for both variants");
}
