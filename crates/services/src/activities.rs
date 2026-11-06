// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Completed free-roam activities (speed runs, drift corners).
//!
//! - `ActivitiesTable` (the game's table, `HasSecondaryKey`): one row per
//!   activity whose result passed `activitypersistence`'s filter, row key
//!   `ActivityID` = the lower-cased djb2-xor of the activity id (official
//!   E306 ACTI `PKEY` 2856372102 = `DriftCorner_006`), the single `Collected`
//!   column = 1. A row is never removed; the awards projection reads it.
//! - Speed walls: a speed run's result is a Time-and-REP wall row
//!   (`speedwall::Sprint`) and a drift corner's a Score-and-REP wall row
//!   (`speedwall::ScoreTrial`), under the run's speed-wall event, in the
//!   tables the speed-wall replies read, with the activity's authored event
//!   REP (the outro's selected REP). E1288: the official free-roam walls use
//!   these layouts (captured speed runs 1516539217-25 REP and Time, drift
//!   corners 1093714992-1093715005 REP and Score), REP 500 on all 2,349 rows
//!   of every persona. Earlier builds kept drift corners in a table no reply
//!   read (`speedwall::records::LEGACY_CORNER_TABLE`); the account read folds
//!   it (`speedwall::records::fold_corner_walls`).
//! - `AfterhoursActivityRuns`: the last run recorded per activity, so a
//!   retried or replayed completion of the same run changes nothing.
//!
//! Batch IDs are `NAMESPACE | generation`.
use crate::persistent::key;
use nfs_storage::{
    Batch, Error, Op, Snapshot,
    tables::{Table, Value},
};
use std::collections::BTreeSet;

pub const TABLE: &str = "ActivitiesTable";
const COLUMN: &str = "Collected";
pub const RUNS: &str = "AfterhoursActivityRuns";
/// The Time-and-REP speed-wall table (`speedwall::records`) a speed run's
/// row joins; the loaded view carries it so the host can read the run's best.
pub const SPRINT_WALLS: &str = crate::speedwall::records::SPRINT_TABLE;
/// The Score-and-REP speed-wall table a drift corner's row joins; the loaded
/// view carries it so the host can read the corner's best.
pub const SCORE_TRIAL_WALLS: &str = crate::speedwall::records::SCORE_TRIAL_TABLE;
/// The activities' batch namespace. `nfs_services::batch_ids` (records lane)
/// is not on this branch; `3 << 47` covers `[3·2^47, 2^49)`, which no
/// registered generation-keyed namespace, story operation or session credit
/// uses. Register it there at integration.
pub const NAMESPACE: u64 = crate::batch_ids::ACTIVITIES;
/// The registry's generation bound (`batch_ids::GENERATION_LIMIT`): an ID
/// carries the generation in the bits below the namespace.
const GENERATION_LIMIT: u64 = 1 << 47;
/// The installed content has 20 activities; leave room, stay bounded.
pub const MAX_ROWS: usize = 64;

/// The completed keys. A row with `Collected` 0 is an authored default and
/// not completed; any other shape is refused.
pub fn collected(table: Option<&Table>) -> Result<BTreeSet<u32>, Error> {
    let Some(table) = table else {
        return Ok(BTreeSet::new());
    };
    if table.rows.len() > MAX_ROWS {
        return Err(Error::Bounds);
    }
    let mut out = BTreeSet::new();
    for (&row, cells) in &table.rows {
        let id = u32::try_from(row).map_err(|_| Error::Invalid)?;
        match (cells.len(), cells.get(&key(COLUMN))) {
            (1, Some(Value::Int(1))) => {
                out.insert(id);
            }
            (1, Some(Value::Int(0))) => {}
            _ => return Err(Error::Invalid),
        }
    }
    Ok(out)
}

/// One finished run's speed-wall result.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Record {
    /// The main state's duration in milliseconds (the authored timer) and
    /// the event REP the passing outro presents.
    SpeedRun {
        time_ms: u32,
        rep: i32,
        vehicle: String,
    },
    /// The banked drift score and the event REP the passing outro presents.
    DriftCorner {
        score: i32,
        rep: i32,
        vehicle: String,
    },
}

/// One completion: which activity, its speed-wall event, the run's unique
/// identity (exactly once per run) and its record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Completion {
    pub activity: u32,
    pub speedwall: u32,
    pub run: u64,
    pub record: Record,
}

fn runs(snapshot: &Snapshot) -> Result<Table, Error> {
    let table = snapshot.tables.get(&key(RUNS)).cloned().unwrap_or_default();
    check_runs(&table)?;
    Ok(table)
}
fn check_runs(table: &Table) -> Result<(), Error> {
    table.validate()?;
    if table.rows.len() > MAX_ROWS {
        return Err(Error::Bounds);
    }
    for (&id, row) in &table.rows {
        if u32::try_from(id).is_err()
            || row.len() != 1
            || !matches!(row.get(&key("LastRun")), Some(Value::String(s)) if s.parse::<u64>().is_ok())
        {
            return Err(Error::Invalid);
        }
    }
    Ok(())
}

/// The last run recorded for `activity`.
pub fn last_run(snapshot: &Snapshot, activity: u32) -> Result<Option<u64>, Error> {
    last_run_in(snapshot.tables.get(&key(RUNS)), activity)
}
/// The last run recorded for `activity` in a loaded `RUNS` table.
pub fn last_run_in(table: Option<&Table>, activity: u32) -> Result<Option<u64>, Error> {
    let Some(table) = table else {
        return Ok(None);
    };
    check_runs(table)?;
    Ok(table
        .rows
        .get(&u64::from(activity))
        .and_then(|row| match row.get(&key("LastRun")) {
            Some(Value::String(s)) => s.parse().ok(),
            _ => None,
        }))
}

/// A speed run's best time in ms on its wall row (`SPRINT_WALLS`).
pub fn speed_run_best(walls: Option<&Table>, speedwall: u32) -> Result<Option<i64>, Error> {
    let Some(row) = walls.and_then(|t| t.rows.get(&u64::from(speedwall))) else {
        return Ok(None);
    };
    match row.get(&key("Time")) {
        Some(Value::Float(bits))
            if f32::from_bits(*bits).is_finite() && f32::from_bits(*bits) >= 0. =>
        {
            Ok(Some(f32::from_bits(*bits) as i64))
        }
        _ => Err(Error::Invalid),
    }
}

/// A drift corner's best score on its wall row (`SCORE_TRIAL_WALLS`).
pub fn drift_corner_best(walls: Option<&Table>, speedwall: u32) -> Result<Option<i64>, Error> {
    let Some(row) = walls.and_then(|t| t.rows.get(&u64::from(speedwall))) else {
        return Ok(None);
    };
    match row.get(&key("Score")) {
        Some(Value::Float(bits))
            if f32::from_bits(*bits).is_finite() && f32::from_bits(*bits) >= 0. =>
        {
            Ok(Some(f32::from_bits(*bits) as i64))
        }
        _ => Err(Error::Invalid),
    }
}

/// A drift corner's attempts, best score and the best score's vehicle
/// (`SecondaryVehicle`) on its wall row.
pub fn drift_corner_wall(
    snapshot: &Snapshot,
    speedwall: u32,
) -> Result<Option<(i32, i32, String)>, Error> {
    let walls = snapshot.tables.get(&key(SCORE_TRIAL_WALLS));
    let Some(score) = drift_corner_best(walls, speedwall)? else {
        return Ok(None);
    };
    let row = walls
        .and_then(|t| t.rows.get(&u64::from(speedwall)))
        .ok_or(Error::Invalid)?;
    match (row.get(&key("Attempts")), row.get(&key("SecondaryVehicle"))) {
        (Some(Value::Int(attempts)), Some(Value::String(vehicle))) => Ok(Some((
            *attempts,
            i32::try_from(score).map_err(|_| Error::Invalid)?,
            vehicle.clone(),
        ))),
        _ => Err(Error::Invalid),
    }
}

/// Prepare the one transaction that records `completion`: the activity's
/// `ActivitiesTable` row if it has none, the run's speed-wall row and the
/// run marker. `None` when this run is already recorded (a retry or a
/// replayed request). The caller applies it with the snapshot's generation
/// and reloads before reporting, so a concurrent commit is never
/// overwritten.
pub fn complete(snapshot: &Snapshot, completion: &Completion) -> Result<Option<Batch>, Error> {
    if last_run(snapshot, completion.activity)? == Some(completion.run) {
        return Ok(None);
    }
    if snapshot.generation >= GENERATION_LIMIT {
        return Err(Error::Conflict);
    }
    let mut ops = vec![];
    let table = snapshot.tables.get(&key(TABLE));
    if !collected(table)?.contains(&completion.activity) {
        let mut next = table.cloned().unwrap_or_default();
        if next.rows.len() >= MAX_ROWS && !next.rows.contains_key(&u64::from(completion.activity)) {
            return Err(Error::Bounds);
        }
        next.rows.insert(
            u64::from(completion.activity),
            [(key(COLUMN), Value::Int(1))].into(),
        );
        ops.push(Op::SetTable(key(TABLE), next));
    }
    match &completion.record {
        Record::SpeedRun {
            time_ms,
            rep,
            vehicle,
        } => {
            ops.push(
                crate::speedwall::Sprint {
                    time_ms: *time_ms,
                    rep: *rep,
                    vehicle: vehicle.clone(),
                }
                .prepare(snapshot, completion.speedwall)?,
            );
        }
        Record::DriftCorner {
            score,
            rep,
            vehicle,
        } => {
            ops.push(
                crate::speedwall::ScoreTrial {
                    score: *score,
                    rep: *rep,
                    vehicle: vehicle.clone(),
                }
                .prepare(snapshot, completion.speedwall)?,
            );
        }
    }
    let mut marks = runs(snapshot)?;
    marks.rows.insert(
        u64::from(completion.activity),
        [(key("LastRun"), Value::String(completion.run.to_string()))].into(),
    );
    if marks.rows.len() > MAX_ROWS {
        return Err(Error::Bounds);
    }
    ops.push(Op::SetTable(key(RUNS), marks));
    let batch = Batch {
        id: NAMESPACE | snapshot.generation,
        expected_generation: snapshot.generation,
        ops,
    };
    batch.validate()?;
    Ok(Some(batch))
}

#[cfg(test)]
mod tests;
