// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use nfs_storage::{Batch, InventoryRepository, MemoryRepository, SqliteRepository, Timestamp};

fn account(n: u8) -> AccountId {
    AccountId::from_owned_config([n; 16]).unwrap()
}
fn result(time_ms: u32, rep: i32, vehicle: &str) -> Sprint {
    Sprint {
        time_ms,
        rep,
        vehicle: vehicle.into(),
    }
}
fn commit(repo: &dyn InventoryRepository, who: AccountId, id: u64, event: u32, result: &Sprint) {
    let snapshot = repo.snapshot(who).unwrap();
    let batch = Batch {
        id,
        expected_generation: snapshot.generation,
        ops: vec![result.prepare(&snapshot, event).unwrap()],
    };
    repo.apply(who, &batch, Timestamp(id)).unwrap();
    // The exact retry must not increment attempts or change either best.
    assert!(
        repo.apply(who, &batch, Timestamp(id + 100))
            .unwrap()
            .replayed
    );
}
fn verify(repo: &dyn InventoryRepository) {
    let a = account(1);
    let b = account(2);
    repo.open(a).unwrap();
    repo.open(b).unwrap();
    commit(repo, a, 1, 10, &result(100_000, 12_000, "CAR_A"));
    commit(repo, a, 2, 10, &result(90_000, 10_000, "CAR_B"));
    commit(repo, a, 3, 10, &result(120_000, 13_000, "CAR_C"));
    commit(repo, a, 4, 11, &result(60_000, 5_000, "CAR_D"));
    let current = Current::from_snapshot(a, &repo.snapshot(a).unwrap()).unwrap();
    assert_eq!(current.rows.len(), 4);
    let row = &current.rows[0];
    assert_eq!(row.speed_wall_id, 10);
    assert_eq!(row.integers, vec![("Attempts".into(), 3)]);
    assert_eq!(
        row.floats,
        vec![
            ("REP".into(), 13_000f32.to_bits()),
            ("Time".into(), 90_000f32.to_bits())
        ]
    );
    assert_eq!(
        row.strings,
        Some(vec![
            ("SecondaryVehicle".into(), "CAR_B".into()),
            ("Vehicle".into(), "CAR_C".into())
        ])
    );
    assert!(
        Current::from_snapshot(b, &repo.snapshot(b).unwrap())
            .unwrap()
            .rows
            .is_empty()
    );
}
fn drift(score: i32, rep: i32, position: u32, vehicle: &str) -> DriftContest {
    DriftContest {
        score,
        rep,
        position,
        vehicle: vehicle.into(),
    }
}
fn commit_record(
    repo: &dyn InventoryRepository,
    who: AccountId,
    id: u64,
    event: u32,
    record: &Record,
) {
    let snapshot = repo.snapshot(who).unwrap();
    let batch = Batch {
        id,
        expected_generation: snapshot.generation,
        ops: vec![record.prepare(&snapshot, event).unwrap()],
    };
    repo.apply(who, &batch, Timestamp(id)).unwrap();
    assert!(
        repo.apply(who, &batch, Timestamp(id + 100))
            .unwrap()
            .replayed,
        "the exact retry is answered from history"
    );
}

/// E1288: the official time-trial walls carry the sprint's stat set (REP,
/// Time, Attempts, Vehicle, SecondaryVehicle) and the drift-contest walls
/// REP, Score, Attempts, Position and the same vehicles (the Amy Hard
/// 2050/20 row maps). Each best is replaced only by a better result.
#[test]
fn time_trial_and_drift_contest_rows_keep_independent_bests() {
    let repo = MemoryRepository::default();
    let (a, b) = (account(5), account(6));
    repo.open(a).unwrap();
    repo.open(b).unwrap();
    let (trial, contest) = (1_156_712_148, 1_379_704_676);
    // Time trial: a better REP replaces, a worse time does not.
    commit_record(&repo, a, 1, trial, &result(100_000, 8_000, "CAR_A").into());
    commit_record(&repo, a, 2, trial, &result(110_000, 9_000, "CAR_B").into());
    // Drift contest: REP and Score keep the high result, Position the low.
    commit_record(
        &repo,
        a,
        3,
        contest,
        &drift(40_000, 12_000, 2, "CAR_C").into(),
    );
    commit_record(
        &repo,
        a,
        4,
        contest,
        &drift(35_000, 13_000, 1, "CAR_D").into(),
    );
    commit_record(
        &repo,
        a,
        5,
        contest,
        &drift(50_000, 11_000, 3, "CAR_E").into(),
    );
    // Another account's contest stays its own.
    commit_record(&repo, b, 6, contest, &drift(1_000, 500, 4, "CAR_F").into());
    let current = Current::from_snapshot(a, &repo.snapshot(a).unwrap()).unwrap();
    assert_eq!(current.rows.len(), 4, "two walls, two stat types each");
    let trial_rows: Vec<_> = current
        .rows
        .iter()
        .filter(|r| r.speed_wall_id == trial)
        .collect();
    assert_eq!(
        trial_rows.iter().map(|r| r.stat_type).collect::<Vec<_>>(),
        [0, 1]
    );
    let row = trial_rows[0];
    assert_eq!(row.integers, vec![("Attempts".into(), 2)]);
    assert_eq!(
        row.floats,
        vec![
            ("REP".into(), 9_000f32.to_bits()),
            ("Time".into(), 100_000f32.to_bits())
        ]
    );
    assert_eq!(
        row.strings,
        Some(vec![
            ("SecondaryVehicle".into(), "CAR_A".into()),
            ("Vehicle".into(), "CAR_B".into())
        ])
    );
    let contest_rows: Vec<_> = current
        .rows
        .iter()
        .filter(|r| r.speed_wall_id == contest)
        .collect();
    assert_eq!(
        contest_rows.iter().map(|r| r.stat_type).collect::<Vec<_>>(),
        [0, 1]
    );
    let row = contest_rows[0];
    assert_eq!(
        row.integers,
        vec![("Attempts".into(), 3), ("Position".into(), 1)]
    );
    assert_eq!(
        row.floats,
        vec![
            ("REP".into(), 13_000f32.to_bits()),
            ("Score".into(), 50_000f32.to_bits())
        ]
    );
    assert_eq!(
        row.strings,
        Some(vec![
            ("SecondaryVehicle".into(), "CAR_E".into()),
            ("Vehicle".into(), "CAR_D".into())
        ])
    );
    let other = Current::from_snapshot(b, &repo.snapshot(b).unwrap()).unwrap();
    assert_eq!(other.rows.len(), 2);
    assert_eq!(
        other.rows[0].integers,
        vec![("Attempts".into(), 1), ("Position".into(), 4)]
    );
    // A wall keeps its layout; invalid results change nothing.
    let snapshot = repo.snapshot(a).unwrap();
    assert!(drift(1, 1, 1, "CAR").prepare(&snapshot, trial).is_err());
    assert!(result(1, 1, "CAR").prepare(&snapshot, contest).is_err());
    assert!(drift(1, 1, 0, "CAR").prepare(&snapshot, 7).is_err());
    assert!(drift(-1, 1, 1, "CAR").prepare(&snapshot, 7).is_err());
    assert!(drift(1, -1, 1, "CAR").prepare(&snapshot, 7).is_err());
    assert!(drift(1, 1, 1, "BAD\0CAR").prepare(&snapshot, 7).is_err());
    assert_eq!(repo.snapshot(a).unwrap(), snapshot);
    // The record kinds each layout belongs to.
    assert_eq!(
        Record::from(result(1, 1, "CAR")).kinds(),
        ["SpeedWall_SprintRace", "SpeedWall_TimeTrial"]
    );
    assert_eq!(
        Record::from(drift(1, 1, 1, "CAR")).kinds(),
        ["SpeedWall_DriftContest"]
    );
    // An imported baseline row: its better Score and Position remain.
    let mut base = contest_rows[0].clone();
    base.integers = vec![("Attempts".into(), 5), ("Position".into(), 1)];
    base.floats[1].1 = 60_000f32.to_bits();
    base.strings.as_mut().unwrap()[0].1 = "OLD".into();
    let mut owned = contest_rows[0].clone();
    owned.integers[1].1 = 2;
    let combined = combine(&base, &owned).unwrap();
    assert_eq!(
        combined.integers,
        vec![("Attempts".into(), 8), ("Position".into(), 1)]
    );
    assert_eq!(combined.floats[1].1, 60_000f32.to_bits());
    assert_eq!(combined.strings.unwrap()[0].1, "OLD");
}

#[test]
fn walls_of_both_layouts_share_the_row_bound() {
    let mut snapshot = Snapshot::default();
    for event in 0..MAX_ROWS / 2 {
        let record: Record = if event % 2 == 0 {
            result(1, 1, "CAR").into()
        } else {
            drift(1, 1, 1, "CAR").into()
        };
        let Op::SetTable(key, value) = record.prepare(&snapshot, event as u32).unwrap() else {
            panic!("table")
        };
        snapshot.tables.insert(key, value);
    }
    assert_eq!(
        Current::from_snapshot(account(1), &snapshot)
            .unwrap()
            .rows
            .len(),
        MAX_ROWS
    );
    let before = snapshot.clone();
    assert!(result(1, 1, "CAR").prepare(&snapshot, 999).is_err());
    assert!(drift(1, 1, 1, "CAR").prepare(&snapshot, 999).is_err());
    // An existing wall still takes a new result.
    assert!(drift(2, 2, 1, "CAR").prepare(&snapshot, 1).is_ok());
    assert_eq!(snapshot, before);
}

#[test]
fn independent_bests_and_retry_safe_attempts_are_account_and_event_owned() {
    verify(&MemoryRepository::default());
}
#[test]
fn sqlite_records_survive_repository_reopen() {
    let folder = std::env::temp_dir().join(format!(
        "nfs-speedwall-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&folder).unwrap();
    let repo = SqliteRepository::open_owned_directory(&folder).unwrap();
    verify(&repo);
    drop(repo);
    let repo = SqliteRepository::open_owned_directory(&folder).unwrap();
    let current = Current::from_snapshot(account(1), &repo.snapshot(account(1)).unwrap()).unwrap();
    assert_eq!(current.rows[0].integers[0].1, 3);
    drop(repo);
    std::fs::remove_dir_all(folder).unwrap();
}
#[test]
fn imported_bests_remain_and_repeated_refresh_does_not_recount() {
    let repo = MemoryRepository::default();
    let who = account(3);
    repo.open(who).unwrap();
    commit(&repo, who, 1, 10, &result(90_000, 10_000, "NEW"));
    let current = Current::from_snapshot(who, &repo.snapshot(who).unwrap()).unwrap();
    let mut base = current.rows[0].clone();
    base.integers[0].1 = 7;
    base.floats[0].1 = 20_000f32.to_bits();
    base.floats[1].1 = 100_000f32.to_bits();
    base.strings.as_mut().unwrap()[1].1 = "OLD".into();
    let state = super::super::State::new(who, vec![base]).unwrap();
    let first = state.with_current(&current).unwrap();
    let second = state.with_current(&current).unwrap();
    assert_eq!(first.rows(), second.rows());
    assert_eq!(first.rows()[0].integers[0].1, 8);
    assert_eq!(first.rows()[0].floats[0].1, 20_000f32.to_bits());
    assert_eq!(first.rows()[0].floats[1].1, 90_000f32.to_bits());
    assert_eq!(first.rows()[0].strings.as_ref().unwrap()[1].1, "OLD");
    let other = super::super::State::new(account(4), vec![]).unwrap();
    assert!(other.with_current(&current).is_err());
}
#[test]
fn corrupt_records_invalid_values_and_table_bound_fail_without_mutation() {
    let mut snapshot = Snapshot::default();
    assert!(result(0, 1, "CAR").prepare(&snapshot, 1).is_err());
    assert!(result(1, -1, "CAR").prepare(&snapshot, 1).is_err());
    assert!(result(1, 1, "BAD\0CAR").prepare(&snapshot, 1).is_err());
    snapshot.tables.insert(
        key(TABLE),
        Table {
            rows: BTreeMap::from([(1, BTreeMap::new())]),
        },
    );
    assert!(result(1, 1, "CAR").prepare(&snapshot, 1).is_err());
    assert!(Current::from_snapshot(account(1), &snapshot).is_err());
    snapshot.tables.clear();
    for event in 0..MAX_ROWS / 2 {
        let Op::SetTable(key, value) = result(1, 1, "CAR")
            .prepare(&snapshot, event as u32)
            .unwrap()
        else {
            panic!("table")
        };
        snapshot.tables.insert(key, value);
    }
    let before = snapshot.clone();
    assert!(result(1, 1, "CAR").prepare(&snapshot, 999).is_err());
    assert_eq!(snapshot, before);
}
