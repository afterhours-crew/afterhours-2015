// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_storage::{AccountId, InventoryRepository, MemoryRepository, Timestamp};

/// Speed-run 001's activity key and speed-wall event (constructed from the
/// installed naming rule: djb2-xor of the lower-cased id and of the event
/// asset name).
const RUN: u32 = 487_166_309;
const RUN_WALL: u32 = 1_516_539_217;
const CORNER: u32 = 2_856_372_102;
const CORNER_WALL: u32 = 1_093_714_994;

fn empty() -> Snapshot {
    Snapshot {
        generation: 4,
        updated_at: Default::default(),
        items: Default::default(),
        garage: None,
        tables: [(key(TABLE), Table::default())].into(),
    }
}

fn speed_run(run: u64, time_ms: u32) -> Completion {
    Completion {
        activity: RUN,
        speedwall: RUN_WALL,
        run,
        record: Record::SpeedRun {
            time_ms,
            rep: 500,
            vehicle: "car_a".into(),
        },
    }
}

fn drift_corner(run: u64, score: i32, vehicle: &str) -> Completion {
    Completion {
        activity: CORNER,
        speedwall: CORNER_WALL,
        run,
        record: Record::DriftCorner {
            score,
            rep: 500,
            vehicle: vehicle.into(),
        },
    }
}

fn applied(snapshot: &Snapshot, batch: &Batch) -> Snapshot {
    let mut next = snapshot.clone();
    for op in &batch.ops {
        let Op::SetTable(table, value) = op else {
            panic!("only table writes");
        };
        next.tables.insert(*table, value.clone());
    }
    next.generation += 1;
    next
}

fn sprint_row(snapshot: &Snapshot, wall: u32) -> (i32, f32) {
    let account = AccountId::from_owned_config([1; 16]).unwrap();
    let current = crate::speedwall::Current::from_snapshot(account, snapshot).unwrap();
    let state = crate::speedwall::State::new(account, vec![])
        .unwrap()
        .with_current(&current)
        .unwrap();
    let row = state
        .rows()
        .iter()
        .find(|r| r.speed_wall_id == wall)
        .unwrap();
    let attempts = row
        .integers
        .iter()
        .find(|(k, _)| k == "Attempts")
        .unwrap()
        .1;
    let time = f32::from_bits(row.floats.iter().find(|(k, _)| k == "Time").unwrap().1);
    (attempts, time)
}

#[test]
fn a_speed_run_writes_its_row_wall_and_marker_once_per_run() {
    let start = empty();
    let batch = complete(&start, &speed_run(1, 41_250)).unwrap().unwrap();
    assert_eq!(batch.id, NAMESPACE | 4);
    assert_eq!(batch.expected_generation, 4);
    let once = applied(&start, &batch);
    assert_eq!(
        collected(once.tables.get(&key(TABLE))).unwrap(),
        BTreeSet::from([RUN])
    );
    assert_eq!(sprint_row(&once, RUN_WALL), (1, 41_250.));
    assert_eq!(last_run(&once, RUN).unwrap(), Some(1));
    // The loaded view's readers see the same values.
    assert_eq!(
        speed_run_best(once.tables.get(&key(SPRINT_WALLS)), RUN_WALL).unwrap(),
        Some(41_250)
    );
    assert_eq!(
        last_run_in(once.tables.get(&key(RUNS)), RUN).unwrap(),
        Some(1)
    );
    assert_eq!(speed_run_best(None, RUN_WALL).unwrap(), None);
    // A retry or replay of the same run changes nothing.
    assert!(complete(&once, &speed_run(1, 41_250)).unwrap().is_none());
    // A slower second run counts an attempt, keeps the best time and
    // leaves the activity row alone.
    let batch = complete(&once, &speed_run(2, 50_000)).unwrap().unwrap();
    assert!(
        !batch
            .ops
            .iter()
            .any(|op| matches!(op, Op::SetTable(t, _) if *t == key(TABLE)))
    );
    let twice = applied(&once, &batch);
    assert_eq!(sprint_row(&twice, RUN_WALL), (2, 41_250.));
    let faster = applied(
        &twice,
        &complete(&twice, &speed_run(3, 39_000)).unwrap().unwrap(),
    );
    assert_eq!(sprint_row(&faster, RUN_WALL), (3, 39_000.));
}

/// The own row of a wall as the replies list it: Attempts, REP, the
/// secondary stat, Vehicle and SecondaryVehicle.
fn wall_row(snapshot: &Snapshot, wall: u32) -> (i32, f32, f32, String, String) {
    let account = AccountId::from_owned_config([1; 16]).unwrap();
    let current = crate::speedwall::Current::from_snapshot(account, snapshot).unwrap();
    let state = crate::speedwall::State::new(account, vec![])
        .unwrap()
        .with_current(&current)
        .unwrap();
    let row = state
        .rows()
        .iter()
        .find(|r| r.speed_wall_id == wall)
        .unwrap();
    let strings = row.strings.as_ref().unwrap();
    assert_eq!(row.integers.len(), 1, "no Position on a Score-and-REP wall");
    assert_eq!(
        strings.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(),
        ["SecondaryVehicle", "Vehicle"]
    );
    (
        row.integers[0].1,
        f32::from_bits(row.floats[0].1),
        f32::from_bits(row.floats[1].1),
        strings[1].1.clone(),
        strings[0].1.clone(),
    )
}

/// E1288: an official drift corner's wall carries REP, Score, Attempts,
/// Vehicle and SecondaryVehicle with REP 500 (the outro's event REP) on all
/// 1,447 rows; on wall 1093714997 a Score gain in another car changed only
/// `SecondaryVehicle` (REP 500 = 500 kept `Vehicle`), and lower scores
/// (1093714998, 1093714999) left the best and both cars.
#[test]
fn drift_corner_completion_writes_score_trial_row() {
    let start = empty();
    let first = applied(
        &start,
        &complete(&start, &drift_corner(1, 3400, "car_a"))
            .unwrap()
            .unwrap(),
    );
    assert_eq!(
        wall_row(&first, CORNER_WALL),
        (1, 500., 3400., "car_a".into(), "car_a".into())
    );
    assert_eq!(
        drift_corner_wall(&first, CORNER_WALL).unwrap(),
        Some((1, 3400, "car_a".into()))
    );
    let lower = applied(
        &first,
        &complete(&first, &drift_corner(2, 1200, "car_b"))
            .unwrap()
            .unwrap(),
    );
    assert_eq!(
        wall_row(&lower, CORNER_WALL),
        (2, 500., 3400., "car_a".into(), "car_a".into())
    );
    let higher = applied(
        &lower,
        &complete(&lower, &drift_corner(3, 5000, "car_b"))
            .unwrap()
            .unwrap(),
    );
    assert_eq!(
        wall_row(&higher, CORNER_WALL),
        (3, 500., 5000., "car_a".into(), "car_b".into()),
        "the REP tie keeps Vehicle, the Score gain sets SecondaryVehicle"
    );
    assert_eq!(
        drift_corner_wall(&higher, CORNER_WALL).unwrap(),
        Some((3, 5000, "car_b".into()))
    );
    assert_eq!(
        drift_corner_best(higher.tables.get(&key(SCORE_TRIAL_WALLS)), CORNER_WALL).unwrap(),
        Some(5000)
    );
    assert!(
        !higher
            .tables
            .contains_key(&key(crate::speedwall::records::LEGACY_CORNER_TABLE)),
        "nothing writes the legacy corner table"
    );
    assert_eq!(
        collected(higher.tables.get(&key(TABLE))).unwrap(),
        BTreeSet::from([CORNER])
    );
    // A run that banks nothing is still a run.
    let zero = applied(
        &higher,
        &complete(&higher, &drift_corner(4, 0, "car_c"))
            .unwrap()
            .unwrap(),
    );
    assert_eq!(
        wall_row(&zero, CORNER_WALL),
        (4, 500., 5000., "car_a".into(), "car_b".into())
    );
}

#[test]
fn malformed_rows_bounds_and_values_are_refused() {
    let mut odd = empty();
    odd.tables
        .get_mut(&key(TABLE))
        .unwrap()
        .rows
        .insert(1, [(key(COLUMN), Value::Int(2))].into());
    assert!(collected(odd.tables.get(&key(TABLE))).is_err());
    assert!(complete(&odd, &speed_run(1, 10)).is_err());
    let mut marker = empty();
    marker.tables.insert(
        key(RUNS),
        Table {
            rows: [(
                u64::from(RUN),
                [(key("LastRun"), Value::String("x".into()))].into(),
            )]
            .into(),
        },
    );
    assert!(complete(&marker, &speed_run(1, 10)).is_err());
    assert!(complete(&empty(), &speed_run(1, 0)).is_err());
    assert!(complete(&empty(), &drift_corner(1, -1, "car")).is_err());
    // A generation at the registry's bound would reach into the claims'
    // namespace (`NAMESPACE | 2^47` = `1 << 49`): refused.
    for generation in [1 << 47, NAMESPACE] {
        let late = Snapshot {
            generation,
            ..empty()
        };
        assert!(complete(&late, &speed_run(1, 10)).is_err());
    }
    let last = Snapshot {
        generation: (1 << 47) - 1,
        ..empty()
    };
    let batch = complete(&last, &speed_run(1, 10)).unwrap().unwrap();
    assert_eq!(batch.id, (1 << 49) - 1);
}

/// Two accounts stay separate, and a write prepared from a stale snapshot
/// replays the earlier commit instead of overwriting it.
#[test]
fn completions_are_isolated_per_account_and_never_overwrite_a_concurrent_commit() {
    let repo = MemoryRepository::default();
    let a = AccountId::from_owned_config([1; 16]).unwrap();
    let b = AccountId::from_owned_config([2; 16]).unwrap();
    for account in [a, b] {
        repo.open(account).unwrap();
    }
    let stale = repo.snapshot(a).unwrap();
    repo.apply(
        a,
        &complete(&stale, &speed_run(1, 40_000)).unwrap().unwrap(),
        Timestamp(1),
    )
    .unwrap();
    let replayed = repo
        .apply(
            a,
            &complete(&stale, &drift_corner(2, 3000, "car"))
                .unwrap()
                .unwrap(),
            Timestamp(2),
        )
        .unwrap();
    assert!(replayed.replayed);
    let fresh = repo.snapshot(a).unwrap();
    assert_eq!(
        collected(fresh.tables.get(&key(TABLE))).unwrap(),
        BTreeSet::from([RUN])
    );
    repo.apply(
        a,
        &complete(&fresh, &drift_corner(2, 3000, "car"))
            .unwrap()
            .unwrap(),
        Timestamp(3),
    )
    .unwrap();
    let done = repo.snapshot(a).unwrap();
    assert_eq!(
        collected(done.tables.get(&key(TABLE))).unwrap(),
        BTreeSet::from([RUN, CORNER])
    );
    assert!(
        collected(repo.snapshot(b).unwrap().tables.get(&key(TABLE)))
            .unwrap()
            .is_empty()
    );
}

/// The completion survives a restart of a SQLite save.
#[test]
fn a_completion_is_durable_on_sqlite() {
    let root = std::env::temp_dir().join(format!(
        "afterhours-activities-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let who = AccountId::from_owned_config([3; 16]).unwrap();
    {
        let repo = nfs_storage::SqliteRepository::open_owned_directory(&root).unwrap();
        repo.open(who).unwrap();
        let snapshot = repo.snapshot(who).unwrap();
        repo.apply(
            who,
            &complete(&snapshot, &speed_run(7, 38_500)).unwrap().unwrap(),
            Timestamp(1),
        )
        .unwrap();
    }
    let reopened = nfs_storage::SqliteRepository::open_owned_directory(&root).unwrap();
    let snapshot = reopened.snapshot(who).unwrap();
    assert_eq!(
        collected(snapshot.tables.get(&key(TABLE))).unwrap(),
        BTreeSet::from([RUN])
    );
    assert_eq!(sprint_row(&snapshot, RUN_WALL), (1, 38_500.));
    assert!(
        complete(&snapshot, &speed_run(7, 38_500))
            .unwrap()
            .is_none()
    );
    drop(reopened);
    let _ = std::fs::remove_dir_all(root);
}

/// The client's speed-wall query after a speed run's `OnStarted`
/// (`getInGameSpeedWalls`, `2050/20`; `ClientSpeedWallOutputEntity`'s
/// `Update` asks the speed-wall manager for the activity's wall, inferred
/// from the client trace) reads a speed run's wall row through the
/// Time-and-REP table it shares and a drift corner's through the
/// Score-and-REP table (E1288: the official reply for 1093714997 at its
/// start lists the own row with REP and Score).
#[test]
fn the_in_game_speed_wall_query_answers_a_speed_runs_own_row() {
    use nfs_fire2::{Fields, Frame};
    use nfs_protocol::autolog::{InGameSpeedWallResponse, InGameSpeedWallsRequest, SpeedWallIds};
    let account = AccountId::from_owned_config([1; 16]).unwrap();
    let batch = complete(&empty(), &speed_run(1, 22_600)).unwrap().unwrap();
    let mut snapshot = applied(&empty(), &batch);
    let batch = complete(&snapshot, &drift_corner(2, 3_400, "car_b"))
        .unwrap()
        .unwrap();
    snapshot = applied(&snapshot, &batch);
    let current = crate::speedwall::Current::from_snapshot(account, &snapshot).unwrap();
    let state = crate::speedwall::State::new(account, vec![])
        .unwrap()
        .with_current(&current)
        .unwrap();
    let body = InGameSpeedWallsRequest {
        blaze_id: Some(42),
        speed_wall_ids: Some(SpeedWallIds(vec![RUN_WALL, CORNER_WALL])),
        usge: Some(0),
        uspg: Some(0),
        ..Default::default()
    }
    .encode(crate::speedwall::walls_limits())
    .unwrap();
    let request = nfs_fire2::encode(
        Frame {
            fields: Fields {
                routing_a: 2050,
                routing_b: 20,
                correlation: 9,
                ..Default::default()
            },
            metadata: &[],
            body: &body,
        },
        crate::speedwall::frame_limits(),
    )
    .unwrap();
    let reply = state
        .reply_walls(&request, account, 42, b"Local Driver")
        .unwrap();
    let frame = nfs_fire2::decode(&reply, crate::speedwall::walls_frame_limits())
        .unwrap()
        .unwrap()
        .frame;
    let reply =
        InGameSpeedWallResponse::decode(frame.body, crate::speedwall::walls_limits()).unwrap();
    for (_, walls) in reply.speed_walls.unwrap().0 {
        let [run, corner] = walls.as_slice() else {
            panic!("both walls")
        };
        assert_eq!(run.speed_wall_id, Some(RUN_WALL));
        let rows = &run.rows.as_ref().unwrap().0;
        let time = rows[0]
            .stats_flt
            .as_ref()
            .unwrap()
            .0
            .iter()
            .find(|(k, _)| *k == b"Time".as_slice())
            .unwrap()
            .1;
        assert_eq!(f32::from_bits(time), 22_600.);
        assert_eq!(corner.speed_wall_id, Some(CORNER_WALL));
        let rows = &corner.rows.as_ref().unwrap().0;
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].stats_flt.as_ref().unwrap().0,
            vec![
                (b"REP".as_slice(), 500f32.to_bits()),
                (b"Score".as_slice(), 3_400f32.to_bits())
            ]
        );
        assert_eq!(
            rows[0].stats_int.as_ref().unwrap().0,
            vec![(b"Attempts".as_slice(), 1)]
        );
        assert_eq!(
            rows[0].stats_str.as_ref().unwrap().0,
            vec![
                (b"SecondaryVehicle".as_slice(), b"car_b".as_slice()),
                (b"Vehicle".as_slice(), b"car_b".as_slice())
            ]
        );
    }
}
