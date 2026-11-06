// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! One race-event row per standard event for the story and normal variants,
//! and the correction of rows an earlier build kept under the narrative ID.
use super::*;
use std::collections::BTreeMap;

const NARRATIVE: u32 = 3_196_290_035;
const STANDARD: u32 = 1_761_118_161;
const NARRATIVE_2: u32 = 3_239_042_131;
const STANDARD_2: u32 = 1_761_118_193;

type Wall = (u32, Vec<(String, i32)>, Vec<u32>);

fn standard() -> BTreeMap<u32, u32> {
    BTreeMap::from([(NARRATIVE, STANDARD), (NARRATIVE_2, STANDARD_2)])
}
fn sprint(time_ms: u32, rep: i32, vehicle: &str) -> Option<crate::speedwall::Sprint> {
    Some(crate::speedwall::Sprint {
        time_ms,
        rep,
        vehicle: vehicle.into(),
    })
}
fn rows(snapshot: &Snapshot) -> Vec<(u32, u32, u32, u64, String)> {
    awards::State::load(snapshot)
        .unwrap()
        .events
        .iter()
        .map(|(id, e)| {
            (
                *id,
                e.attempts,
                e.position,
                e.record.screenshot,
                e.record.name.clone(),
            )
        })
        .collect()
}
fn walls(who: AccountId, snapshot: &Snapshot) -> Vec<Wall> {
    let current = crate::speedwall::Current::from_snapshot(who, snapshot).unwrap();
    crate::speedwall::State::new(who, vec![])
        .unwrap()
        .with_current(&current)
        .unwrap()
        .rows()
        .iter()
        .filter(|r| r.stat_type == 0)
        .map(|r| {
            (
                r.speed_wall_id,
                r.integers.clone(),
                r.floats.iter().map(|(_, v)| *v).collect(),
            )
        })
        .collect()
}
fn wall(id: u32, attempts: i32, rep: f32, time: f32) -> Wall {
    (
        id,
        vec![("Attempts".into(), attempts)],
        vec![rep.to_bits(), time.to_bits()],
    )
}
/// Commit one completion under `event`, as an earlier build did for a story
/// finish when `event` is the narrative record ID.
fn record(
    fixture: &Fixture,
    repo: &dyn InventoryRepository,
    who: AccountId,
    event: u32,
    batch: u64,
    position: u32,
    wall: Option<crate::speedwall::Sprint>,
) {
    let mut finish = completion(batch, position);
    finish.event_id = event;
    finish.speedwall = wall.map(Into::into);
    commit(
        repo,
        who,
        &fixture.policy(),
        &finish,
        None,
        Timestamp(batch),
    )
    .unwrap();
}

#[test]
fn story_and_normal_completions_share_one_standard_row() {
    let fixture = Fixture::new();
    let repo = MemoryRepository::default();
    let who = account(40);
    fixture.initialize(&repo, who);
    // The story variant finishes second, the normal variant first: one row.
    record(
        &fixture,
        &repo,
        who,
        STANDARD,
        201,
        1,
        sprint(150_000, 8000, "A"),
    );
    record(
        &fixture,
        &repo,
        who,
        STANDARD,
        202,
        0,
        sprint(140_000, 9000, "B"),
    );
    let after = repo.snapshot(who).unwrap();
    assert_eq!(
        rows(&after),
        [(STANDARD, 2, 0, 0, STANDARD.to_string())],
        "ACTI 2, minimum COMP, TIME 0"
    );
    assert_eq!(walls(who, &after), [wall(STANDARD, 2, 9000., 140_000.)]);
    assert_eq!(fold_narrative(&after, &standard()).unwrap(), None);
}

#[test]
fn narrative_rows_fold_into_the_standard_row_once() {
    let fixture = Fixture::new();
    let repo = MemoryRepository::default();
    let who = account(41);
    let other = account(42);
    fixture.initialize(&repo, who);
    let untouched = fixture.initialize(&repo, other);
    // E1282's save shape: a story finish under the narrative ID, the normal
    // one under the standard ID, and a second narrative race on its own.
    record(
        &fixture,
        &repo,
        who,
        NARRATIVE,
        301,
        0,
        sprint(147_062, 9500, "S"),
    );
    record(
        &fixture,
        &repo,
        who,
        STANDARD,
        302,
        2,
        sprint(139_000, 7000, "N"),
    );
    record(
        &fixture,
        &repo,
        who,
        NARRATIVE_2,
        303,
        1,
        sprint(160_000, 6000, "C"),
    );
    let legacy = repo.snapshot(who).unwrap();
    let batch = fold_narrative(&legacy, &standard()).unwrap().unwrap();
    assert_eq!(batch.id, NARRATIVE_FOLD_NAMESPACE | legacy.generation);
    assert!(!repo.apply(who, &batch, Timestamp(400)).unwrap().replayed);
    // A retry of the same correction is answered from history.
    assert!(repo.apply(who, &batch, Timestamp(401)).unwrap().replayed);
    let folded = repo.snapshot(who).unwrap();
    assert_eq!(
        rows(&folded),
        [
            (STANDARD, 2, 0, 0, STANDARD.to_string()),
            (STANDARD_2, 1, 1, 0, STANDARD_2.to_string()),
        ],
        "no narrative ID remains; attempts add and the best position is kept"
    );
    assert_eq!(
        walls(who, &folded),
        [
            wall(STANDARD, 2, 9500., 139_000.),
            wall(STANDARD_2, 1, 6000., 160_000.),
        ],
        "REP keeps the high result and Time the low one"
    );
    // Folding again finds nothing; another account is untouched.
    assert_eq!(fold_narrative(&folded, &standard()).unwrap(), None);
    let again = normalize_narrative(&repo, who, &standard(), folded.clone(), Timestamp(402));
    assert_eq!(again.unwrap(), folded);
    assert_eq!(repo.snapshot(other).unwrap(), untouched);
    // A later finish adds to the folded row.
    record(&fixture, &repo, who, STANDARD, 304, 1, None);
    assert_eq!(
        rows(&repo.snapshot(who).unwrap())[0],
        (STANDARD, 3, 0, 0, STANDARD.to_string())
    );
}

#[test]
fn narrative_fold_keeps_the_screenshot_and_refuses_mixed_kinds() {
    let fixture = Fixture::new();
    let repo = MemoryRepository::default();
    let who = account(43);
    fixture.initialize(&repo, who);
    record(&fixture, &repo, who, NARRATIVE, 501, 1, None);
    let snapshot = repo.snapshot(who).unwrap();
    let mut state = awards::State::load(&snapshot).unwrap();
    state.events[0].1.record.screenshot = 77;
    let batch = Batch {
        id: 502,
        expected_generation: snapshot.generation,
        ops: state.operations().unwrap(),
    };
    repo.apply(who, &batch, Timestamp(502)).unwrap();
    let snapshot = repo.snapshot(who).unwrap();
    // Only the narrative row: it moves to the standard ID and record name.
    let folded = normalize_narrative(&repo, who, &standard(), snapshot, Timestamp(503)).unwrap();
    assert_eq!(rows(&folded), [(STANDARD, 1, 1, 77, STANDARD.to_string())]);
    // A narrative row of another kind than its standard row is not merged.
    let mut state = awards::State::load(&folded).unwrap();
    let kept = state.events[0].1.clone();
    state.events.push((
        NARRATIVE,
        awards::Event {
            kind: "SpeedWall_TimeTrial".into(),
            ..kept
        },
    ));
    let mixed = Batch {
        id: 504,
        expected_generation: folded.generation,
        ops: state.operations().unwrap(),
    };
    repo.apply(who, &mixed, Timestamp(504)).unwrap();
    let mixed = repo.snapshot(who).unwrap();
    assert!(fold_narrative(&mixed, &standard()).is_err());
    assert_eq!(repo.snapshot(who).unwrap(), mixed);
}

#[test]
fn uninitialized_accounts_are_not_initialized_by_the_fold() {
    let fixture = Fixture::new();
    let repo = MemoryRepository::default();
    let who = account(44);
    let snapshot = inventory::load(&repo, who, &fixture.inventory, 1, Timestamp(1)).unwrap();
    assert_eq!(fold_narrative(&snapshot, &standard()).unwrap(), None);
    let read = normalize_narrative(&repo, who, &standard(), snapshot.clone(), Timestamp(2));
    assert_eq!(read.unwrap(), snapshot);
}

#[test]
fn folded_rows_survive_a_restart() {
    let fixture = Fixture::new();
    let path = std::env::temp_dir().join(format!(
        "nfs-event-fold-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let who = account(45);
    let expected;
    {
        let repo = SqliteRepository::open_owned_directory(&path).unwrap();
        fixture.initialize(&repo, who);
        record(
            &fixture,
            &repo,
            who,
            NARRATIVE,
            601,
            0,
            sprint(147_062, 9500, "S"),
        );
        let legacy = repo.snapshot(who).unwrap();
        expected = normalize_narrative(&repo, who, &standard(), legacy, Timestamp(602)).unwrap();
    }
    {
        let repo = SqliteRepository::open_owned_directory(&path).unwrap();
        repo.open(who).unwrap();
        let reopened = repo.snapshot(who).unwrap();
        assert_eq!(reopened, expected);
        assert_eq!(rows(&reopened), [(STANDARD, 1, 0, 0, STANDARD.to_string())]);
        assert_eq!(walls(who, &reopened), [wall(STANDARD, 1, 9500., 147_062.)]);
        assert_eq!(fold_narrative(&reopened, &standard()).unwrap(), None);
    }
    std::fs::remove_dir_all(path).unwrap();
}
