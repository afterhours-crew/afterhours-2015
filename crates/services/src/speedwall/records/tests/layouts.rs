// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The four authored row layouts (E1288 durable rows): stat-set selection,
//! the circuit and Score-and-REP rows, the shared wall bound, the legacy
//! drift-corner fold and persistence across a reopen. Constructed values.
use super::*;

fn stat(
    name: &str,
    kind: StatKind,
    update: UpdateMethod,
    ranked: bool,
    secondary: bool,
) -> StatSpec {
    StatSpec {
        name: name.into(),
        kind,
        update,
        default: String::new(),
        ranked,
        secondary,
    }
}
/// An authored stat list in the installed order (Time or Score first,
/// Vehicle, Attempts, optional Position, REP, SecondaryVehicle).
fn authored(score: bool, position: bool) -> Vec<StatSpec> {
    use StatKind::{Float, Integer, String};
    use UpdateMethod::{High, Increment, Low, Set};
    let mut stats = vec![if score {
        stat("Score", Float, High, false, true)
    } else {
        stat("Time", Float, Low, false, true)
    }];
    stats.push(stat("Vehicle", String, Set, false, false));
    stats.push(stat("Attempts", Integer, Increment, false, false));
    if position {
        stats.push(stat("Position", Integer, Low, false, false));
    }
    stats.push(stat("REP", Float, High, true, false));
    stats.push(stat("SecondaryVehicle", String, Set, false, false));
    stats
}

/// E1288 (`swassets.txt`): the twelve installed SpeedWallAssets fall into
/// four stat sets; the layout follows the set, not the category name.
#[test]
fn layout_from_stats_maps_the_four_authored_sets() {
    assert_eq!(
        Layout::from_stats(&authored(false, false)),
        Some(Layout::TimeRep)
    );
    assert_eq!(
        Layout::from_stats(&authored(false, true)),
        Some(Layout::TimeRepPosition)
    );
    assert_eq!(
        Layout::from_stats(&authored(true, false)),
        Some(Layout::ScoreRep)
    );
    assert_eq!(
        Layout::from_stats(&authored(true, true)),
        Some(Layout::ScoreRepPosition)
    );
    // Order and defaults do not matter (Gymkhana's Position default 9999).
    let mut reordered = authored(true, true);
    reordered.reverse();
    reordered[2].default = "9999".into();
    assert_eq!(
        Layout::from_stats(&reordered),
        Some(Layout::ScoreRepPosition)
    );
    // Position typed Float, a missing SecondaryVehicle, another method or
    // flag, an extra or repeated stat, or both secondary stats: no layout.
    let mut float_position = authored(false, true);
    float_position[3].kind = StatKind::Float;
    assert_eq!(Layout::from_stats(&float_position), None);
    let mut missing = authored(false, true);
    missing.pop();
    assert_eq!(Layout::from_stats(&missing), None);
    let mut low_score = authored(true, false);
    low_score[0].update = UpdateMethod::Low;
    assert_eq!(Layout::from_stats(&low_score), None);
    let mut unranked = authored(false, false);
    unranked[3].ranked = false;
    assert_eq!(Layout::from_stats(&unranked), None);
    let mut extra = authored(false, false);
    extra.push(stat(
        "Laps",
        StatKind::Integer,
        UpdateMethod::Set,
        false,
        false,
    ));
    assert_eq!(Layout::from_stats(&extra), None);
    let mut repeated = authored(false, false);
    repeated.push(repeated[1].clone());
    assert_eq!(Layout::from_stats(&repeated), None);
    let mut both = authored(false, false);
    both.push(authored(true, false)[0].clone());
    assert_eq!(Layout::from_stats(&both), None);
    assert_eq!(Layout::from_stats(&[]), None);
    // Each layout has its own table and record.
    let tables: std::collections::BTreeSet<_> = Layout::ALL.iter().map(|l| l.table()).collect();
    assert_eq!(tables.len(), 4);
    assert_eq!(
        Record::from(circuit(1, 1, 1, "CAR")).layout(),
        Layout::TimeRepPosition
    );
    assert_eq!(Record::from(trial(1, 1, "CAR")).layout(), Layout::ScoreRep);
}

fn circuit(time_ms: u32, rep: i32, position: u32, vehicle: &str) -> Circuit {
    Circuit {
        time_ms,
        rep,
        position,
        vehicle: vehicle.into(),
    }
}
fn trial(score: i32, rep: i32, vehicle: &str) -> ScoreTrial {
    ScoreTrial {
        score,
        rep,
        vehicle: vehicle.into(),
    }
}
/// (Attempts, Position, REP, secondary stat, Vehicle, SecondaryVehicle) of a
/// wall's own row; stat type 1 must list the same row as stat type 0.
type Own = (i32, Option<i32>, f32, f32, String, String);
fn own(snapshot: &Snapshot, who: AccountId, wall: u32) -> Option<Own> {
    let current = Current::from_snapshot(who, snapshot).unwrap();
    let rows: Vec<_> = current
        .rows
        .iter()
        .filter(|r| r.speed_wall_id == wall)
        .collect();
    let [zero, one] = rows.as_slice() else {
        assert!(rows.is_empty());
        return None;
    };
    assert_eq!((zero.stat_type, one.stat_type), (0, 1));
    assert_eq!(
        (&zero.integers, &zero.floats, &zero.strings),
        (&one.integers, &one.floats, &one.strings)
    );
    let strings = zero.strings.as_ref().unwrap();
    assert_eq!(strings[0].0, "SecondaryVehicle");
    assert_eq!(strings[1].0, "Vehicle");
    assert_eq!(zero.integers[0].0, "Attempts");
    assert_eq!(zero.floats[0].0, "REP");
    Some((
        zero.integers[0].1,
        zero.integers.get(1).map(|(k, v)| {
            assert_eq!(k, "Position");
            *v
        }),
        f32::from_bits(zero.floats[0].1),
        f32::from_bits(zero.floats[1].1),
        strings[1].1.clone(),
        strings[0].1.clone(),
    ))
}

/// The authored circuit stats (E1288 §3.1): REP High (with Vehicle), Time
/// Low (with SecondaryVehicle), Position Low, Attempts Increment. Equal
/// values keep the stored car (wall 1093714997: REP 500 = 500 kept
/// `Vehicle`).
#[test]
fn circuit_row_keeps_low_time_low_position_high_rep() {
    let repo = MemoryRepository::default();
    let (a, b) = (account(21), account(22));
    repo.open(a).unwrap();
    repo.open(b).unwrap();
    let wall = 1_147_539_069;
    let steps = [
        (
            circuit(100_000, 20_000, 3, "A"),
            (1, 3, 20_000., 100_000., "A", "A"),
        ),
        (
            circuit(110_000, 25_000, 1, "B"),
            (2, 1, 25_000., 100_000., "B", "A"),
        ),
        (
            circuit(90_000, 10_000, 2, "C"),
            (3, 1, 25_000., 90_000., "B", "C"),
        ),
        (
            circuit(95_000, 25_000, 4, "D"),
            (4, 1, 25_000., 90_000., "B", "C"),
        ),
        (
            circuit(90_000, 1_000, 2, "D"),
            (5, 1, 25_000., 90_000., "B", "C"),
        ),
    ];
    for (n, (run, (attempts, position, rep, time, vehicle, secondary))) in
        steps.into_iter().enumerate()
    {
        commit_record(&repo, a, n as u64 + 1, wall, &run.into());
        assert_eq!(
            own(&repo.snapshot(a).unwrap(), a, wall),
            Some((
                attempts,
                Some(position),
                rep,
                time,
                vehicle.into(),
                secondary.into()
            )),
            "step {n}"
        );
    }
    // The other account has no row; its own first run is independent.
    assert_eq!(own(&repo.snapshot(b).unwrap(), b, wall), None);
    commit_record(&repo, b, 9, wall, &circuit(130_000, 5_000, 6, "E").into());
    assert_eq!(
        own(&repo.snapshot(b).unwrap(), b, wall),
        Some((1, Some(6), 5_000., 130_000., "E".into(), "E".into()))
    );
    assert_eq!(own(&repo.snapshot(a).unwrap(), a, wall).unwrap().0, 5);
    // A placing of 0 or a time of 0 is not a circuit finish.
    let snapshot = repo.snapshot(a).unwrap();
    assert!(circuit(1, 1, 0, "CAR").prepare(&snapshot, wall).is_err());
    assert!(circuit(0, 1, 1, "CAR").prepare(&snapshot, wall).is_err());
    assert!(circuit(1, -1, 1, "CAR").prepare(&snapshot, wall).is_err());
    assert_eq!(repo.snapshot(a).unwrap(), snapshot);
}

/// E1288 own-row histories on Score-and-REP walls: mro-easy
/// `drifttrial_023` kept both bests on a worse run (32,670 / 21,227 against
/// 93,221 / 21,233); `drifttrial_025` took the better REP with its car while
/// keeping the better Score (67,456 / 25,369 after 123,326 / 24,417); drift
/// corner 1093714997 took the Score gain with `SecondaryVehicle` and kept
/// `Vehicle` on the REP tie (500 = 500).
#[test]
fn score_trial_row_keeps_high_score_and_high_rep_independently() {
    let repo = MemoryRepository::default();
    let a = account(23);
    repo.open(a).unwrap();
    let (t023, t025, corner, zero) = (1_534_265_008, 1_534_265_014, 1_093_714_997, 77);
    commit_record(&repo, a, 1, t023, &trial(93_221, 21_233, "M4").into());
    commit_record(&repo, a, 2, t023, &trial(32_670, 21_227, "M2").into());
    commit_record(&repo, a, 3, t025, &trial(123_326, 24_417, "X").into());
    commit_record(&repo, a, 4, t025, &trial(67_456, 25_369, "M").into());
    commit_record(&repo, a, 5, corner, &trial(12_859, 500, "G").into());
    commit_record(&repo, a, 6, corner, &trial(15_678, 500, "P").into());
    let snapshot = repo.snapshot(a).unwrap();
    assert_eq!(
        own(&snapshot, a, t023),
        Some((2, None, 21_233., 93_221., "M4".into(), "M4".into()))
    );
    assert_eq!(
        own(&snapshot, a, t025),
        Some((2, None, 25_369., 123_326., "M".into(), "X".into()))
    );
    assert_eq!(
        own(&snapshot, a, corner),
        Some((2, None, 500., 15_678., "G".into(), "P".into()))
    );
    // A first run that banks 0 is accepted and read back. Its cars follow
    // the first-row rule (both fields); whether the official server leaves
    // SecondaryVehicle empty here is open (E1288 O8, a hypothesis, not
    // implemented).
    commit_record(&repo, a, 7, zero, &trial(0, 300, "Z").into());
    assert_eq!(
        own(&repo.snapshot(a).unwrap(), a, zero),
        Some((1, None, 300., 0., "Z".into(), "Z".into()))
    );
    let snapshot = repo.snapshot(a).unwrap();
    assert!(trial(-1, 1, "CAR").prepare(&snapshot, 5).is_err());
    assert!(trial(1, -1, "CAR").prepare(&snapshot, 5).is_err());
    assert!(trial(1, 1, "BAD\0CAR").prepare(&snapshot, 5).is_err());
}

/// One record of each layout per wall, cycling through the four layouts.
fn any_layout(n: usize) -> Record {
    match n % 4 {
        0 => result(1, 1, "CAR").into(),
        1 => circuit(1, 1, 1, "CAR").into(),
        2 => trial(1, 1, "CAR").into(),
        _ => drift(1, 1, 1, "CAR").into(),
    }
}
fn filled(walls: usize) -> Snapshot {
    let mut snapshot = Snapshot::default();
    for event in 0..walls {
        let Op::SetTable(key, value) = any_layout(event).prepare(&snapshot, event as u32).unwrap()
        else {
            panic!("table")
        };
        snapshot.tables.insert(key, value);
    }
    snapshot
}

#[test]
fn a_wall_keeps_one_layout_across_all_four_tables() {
    let snapshot = filled(4);
    let before = snapshot.clone();
    for wall in 0..4u32 {
        for other in 0..4usize {
            let result = any_layout(other).prepare(&snapshot, wall);
            if other == wall as usize {
                assert!(result.is_ok(), "the wall's own layout takes a result");
            } else {
                assert_eq!(result, Err(Error::Config), "wall {wall} layout {other}");
            }
        }
    }
    assert_eq!(snapshot, before);
    // Two tables sharing a wall make the account unreadable rather than
    // ambiguous, and refuse further results on that wall.
    let mut shared = snapshot.clone();
    let Op::SetTable(key, value) = trial(1, 1, "CAR").prepare(&Snapshot::default(), 0).unwrap()
    else {
        panic!("table")
    };
    let mut merged = shared.tables[&key].clone();
    merged.rows.extend(value.rows);
    shared.tables.insert(key, merged);
    assert!(Current::from_snapshot(account(1), &shared).is_err());
    assert_eq!(any_layout(0).prepare(&shared, 0), Err(Error::Config));
}

/// E1288 C6: 99 standard and 41 prestige event walls, 10 speed runs and 10
/// drift corners make 160 walls across the four tables; the bound is the
/// 256 installed speed-wall game modes (2 x 256 rows).
#[test]
fn wall_bound_counts_every_table() {
    assert_eq!(MAX_WALLS, 256);
    let snapshot = filled(160);
    assert_eq!(
        Current::from_snapshot(account(1), &snapshot)
            .unwrap()
            .rows
            .len(),
        320
    );
    let full = filled(MAX_WALLS);
    let before = full.clone();
    for layout in 0..4 {
        assert_eq!(
            any_layout(layout).prepare(&full, 999),
            Err(Error::Bounds),
            "a 257th wall is refused in any table"
        );
    }
    assert!(any_layout(5).prepare(&full, 5).is_ok(), "an existing wall");
    assert_eq!(full, before);
}

/// The reply path reads every table: 160 walls are served; tables above the
/// bound refuse the account (E1288 C6: the former 128-wall bound in this
/// path made every 2050/20 reply fail).
#[test]
fn from_snapshot_serves_160_walls_and_refuses_shared_ids() {
    let snapshot = filled(160);
    let current = Current::from_snapshot(account(1), &snapshot).unwrap();
    let walls: std::collections::BTreeSet<_> =
        current.rows.iter().map(|r| r.speed_wall_id).collect();
    assert_eq!(walls.len(), 160);
    let state = crate::speedwall::State::new(account(1), vec![])
        .unwrap()
        .with_current(&current)
        .unwrap();
    assert_eq!(state.rows().len(), 320);
    // A table grown past the bound outside this service refuses the reply.
    let mut over = filled(MAX_WALLS);
    let Op::SetTable(key, value) = trial(1, 1, "CAR")
        .prepare(&Snapshot::default(), 100_000)
        .unwrap()
    else {
        panic!("table")
    };
    let mut grown = over.tables[&key].clone();
    grown.rows.extend(value.rows);
    over.tables.insert(key, grown);
    assert!(Current::from_snapshot(account(1), &over).is_err());
    // A wall in two tables refuses it as well.
    let mut shared = filled(8);
    let Op::SetTable(key, value) = circuit(1, 1, 1, "CAR")
        .prepare(&Snapshot::default(), 2)
        .unwrap()
    else {
        panic!("table")
    };
    let mut merged = shared.tables[&key].clone();
    merged.rows.extend(value.rows);
    shared.tables.insert(key, merged);
    assert!(Current::from_snapshot(account(1), &shared).is_err());
}

fn legacy_corner(rows: &[(u32, i32, i32, &str)]) -> Table {
    Table {
        rows: rows
            .iter()
            .map(|&(wall, attempts, score, vehicle)| {
                (
                    u64::from(wall),
                    BTreeMap::from([
                        (key("Attempts"), Value::Int(attempts)),
                        (key("Score"), Value::Int(score)),
                        (key("Vehicle"), Value::String(vehicle.into())),
                    ]),
                )
            })
            .collect(),
    }
}

/// Earlier builds kept drift corners in a three-column table no reply read;
/// the fold moves each mapped row into the Score-and-REP table once, with
/// the corner's event REP and the best score's car in both vehicle fields.
#[test]
fn fold_corner_walls_moves_legacy_rows_once() {
    let repo = MemoryRepository::default();
    let who = account(24);
    repo.open(who).unwrap();
    let snapshot = repo.snapshot(who).unwrap();
    let rep = BTreeMap::from([(1_093_714_997, 500), (1_093_714_998, 500)]);
    assert_eq!(fold_corner_walls(&snapshot, &rep).unwrap(), None);
    repo.apply(
        who,
        &nfs_storage::Batch {
            id: 1,
            expected_generation: snapshot.generation,
            ops: vec![
                Op::SetTable(
                    key(LEGACY_CORNER_TABLE),
                    legacy_corner(&[
                        (1_093_714_997, 3, 15_678, "P"),
                        (1_093_714_998, 1, 9_707, "G"),
                        (42, 2, 100, "U"),
                    ]),
                ),
                result(90_000, 10_000, "S").prepare(&snapshot, 7).unwrap(),
            ],
        },
        Timestamp(1),
    )
    .unwrap();
    let legacy = repo.snapshot(who).unwrap();
    let ops = fold_corner_walls(&legacy, &rep).unwrap().unwrap();
    repo.apply(
        who,
        &nfs_storage::Batch {
            id: 2,
            expected_generation: legacy.generation,
            ops,
        },
        Timestamp(2),
    )
    .unwrap();
    let folded = repo.snapshot(who).unwrap();
    assert_eq!(
        own(&folded, who, 1_093_714_997),
        Some((3, None, 500., 15_678., "P".into(), "P".into()))
    );
    assert_eq!(
        own(&folded, who, 1_093_714_998),
        Some((1, None, 500., 9_707., "G".into(), "G".into()))
    );
    assert_eq!(own(&folded, who, 42), None, "an unmapped wall stays");
    assert_eq!(
        folded.tables[&key(LEGACY_CORNER_TABLE)],
        legacy_corner(&[(42, 2, 100, "U")])
    );
    assert!(own(&folded, who, 7).is_some(), "other walls are untouched");
    // A second run finds nothing to fold.
    assert_eq!(fold_corner_walls(&folded, &rep).unwrap(), None);
    // The next pass adds to the folded row.
    commit_record(&repo, who, 3, 1_093_714_997, &trial(1_000, 500, "Q").into());
    assert_eq!(
        own(&repo.snapshot(who).unwrap(), who, 1_093_714_997),
        Some((4, None, 500., 15_678., "P".into(), "P".into()))
    );
    // A wall already in a speed-wall table is refused, as is a malformed
    // legacy row.
    let mut shared = folded.clone();
    shared.tables.insert(
        key(LEGACY_CORNER_TABLE),
        legacy_corner(&[(1_093_714_998, 1, 1, "X")]),
    );
    assert_eq!(fold_corner_walls(&shared, &rep), Err(Error::Config));
    let mut bad = folded.clone();
    bad.tables.insert(
        key(LEGACY_CORNER_TABLE),
        legacy_corner(&[(1_093_714_999, 0, 1, "X")]),
    );
    assert_eq!(
        fold_corner_walls(&bad, &BTreeMap::from([(1_093_714_999, 500)])),
        Err(Error::Invalid)
    );
}

/// E1288 §6 13: bests and attempts of a circuit, a drift-trial and a
/// drift-corner row survive a SQLite reopen, and a worse repeat afterwards
/// counts once without changing a best or a car.
#[test]
fn layout_rows_survive_reopen_and_a_worse_repeat_keeps_the_bests() {
    let folder = std::env::temp_dir().join(format!(
        "nfs-speedwall-layouts-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&folder).unwrap();
    let who = account(25);
    let (c, t, corner) = (1_147_539_069, 1_534_265_008, 1_093_714_997);
    {
        let repo = SqliteRepository::open_owned_directory(&folder).unwrap();
        repo.open(who).unwrap();
        commit_record(&repo, who, 1, c, &circuit(92_888, 30_000, 1, "A").into());
        commit_record(&repo, who, 2, t, &trial(93_221, 21_233, "B").into());
        commit_record(&repo, who, 3, corner, &trial(12_859, 500, "C").into());
    }
    let repo = SqliteRepository::open_owned_directory(&folder).unwrap();
    commit_record(&repo, who, 4, c, &circuit(138_494, 20_000, 3, "D").into());
    commit_record(&repo, who, 5, t, &trial(32_670, 21_227, "D").into());
    commit_record(&repo, who, 6, corner, &trial(7_942, 500, "D").into());
    let snapshot = repo.snapshot(who).unwrap();
    assert_eq!(
        own(&snapshot, who, c),
        Some((2, Some(1), 30_000., 92_888., "A".into(), "A".into()))
    );
    assert_eq!(
        own(&snapshot, who, t),
        Some((2, None, 21_233., 93_221., "B".into(), "B".into()))
    );
    assert_eq!(
        own(&snapshot, who, corner),
        Some((2, None, 500., 12_859., "C".into(), "C".into()))
    );
    drop(repo);
    std::fs::remove_dir_all(folder).unwrap();
}
