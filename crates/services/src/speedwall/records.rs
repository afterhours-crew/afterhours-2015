// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Local speed-wall records share the rewards transaction. They use
//! account-owned versioned tables, separate from the optional read-only
//! imported wall document. Each wall's own row carries the stat set the
//! official in-game replies (`2050/20`) carry for its family (E1288, the stat
//! maps of every row of the Amy Hard replies):
//!
//! - sprint, time trial and speed run: floats `REP`, `Time`; integer
//!   `Attempts`; strings `SecondaryVehicle`, `Vehicle` ([`Sprint`]);
//! - drift contest: floats `REP`, `Score`; integers `Attempts`, `Position`;
//!   the same strings ([`DriftContest`]).
//!
//! A wall keeps one layout; both tables together hold at most
//! `MAX_ROWS / 2` walls (each wall is listed for two stat types).
use super::{MAX_ROWS, MAX_VALUE_BYTES, Row};
use crate::{ContentError, persistent::key};
use nfs_storage::{
    AccountId, Error, Op, Snapshot,
    tables::{Table, Value},
};
use std::collections::BTreeMap;

const TABLE: &str = "AfterhoursSprintSpeedwalls";
const COLUMNS: [&str; 7] = [
    "Version",
    "Attempts",
    "REP",
    "Time",
    "Vehicle",
    "SecondaryVehicle",
    "EventId",
];
const DRIFT_TABLE: &str = "AfterhoursDriftContestSpeedwalls";
const DRIFT_COLUMNS: [&str; 8] = [
    "Version",
    "Attempts",
    "Position",
    "REP",
    "Score",
    "Vehicle",
    "SecondaryVehicle",
    "EventId",
];

/// Imported own-row records remain a baseline; owned attempt counts are deltas
/// against that read-only document, so repeated queries do not add them again.
pub(super) fn combine(base: &Row, owned: &Row) -> Result<Row, ContentError> {
    let mut result = owned.clone();
    let get = |row: &Row, name: &str| {
        row.floats
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| f32::from_bits(*v))
    };
    for (stat, vehicle, high) in [
        ("REP", "Vehicle", true),
        ("Time", "SecondaryVehicle", false),
        ("Score", "SecondaryVehicle", true),
    ] {
        let Some(old) = get(base, stat) else {
            continue;
        };
        let new = get(owned, stat).ok_or(ContentError::Invalid)?;
        if !old.is_finite() || old < 0. {
            return Err(ContentError::Invalid);
        }
        if (high && old >= new) || (!high && old <= new) {
            result
                .floats
                .iter_mut()
                .find(|(k, _)| k == stat)
                .ok_or(ContentError::Invalid)?
                .1 = old.to_bits();
            if let Some((_, name)) = base.strings.iter().flatten().find(|(k, _)| k == vehicle) {
                result
                    .strings
                    .as_mut()
                    .and_then(|s| s.iter_mut().find(|(k, _)| k == vehicle))
                    .ok_or(ContentError::Invalid)?
                    .1 = name.clone();
            }
        }
    }
    // A drift contest's best placing keeps the low result.
    if let Some(&(_, old)) = base.integers.iter().find(|(k, _)| k == "Position") {
        let new = result
            .integers
            .iter_mut()
            .find(|(k, _)| k == "Position")
            .ok_or(ContentError::Invalid)?;
        if old < 1 {
            return Err(ContentError::Invalid);
        }
        new.1 = new.1.min(old);
    }
    let old = base
        .integers
        .iter()
        .find(|(k, _)| k == "Attempts")
        .map_or(0, |(_, v)| *v);
    let attempts = result
        .integers
        .iter_mut()
        .find(|(k, _)| k == "Attempts")
        .ok_or(ContentError::Invalid)?;
    if old < 0 {
        return Err(ContentError::Invalid);
    }
    attempts.1 = attempts.1.checked_add(old).ok_or(ContentError::TooLarge)?;
    Ok(result)
}

/// One completion's statistics on a REP and Time wall: a sprint, a time
/// trial (E1288: the official time-trial rows carry the sprint's stat set)
/// or a speed run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Sprint {
    pub time_ms: u32,
    /// Total race REP, including driving credits already banked while racing.
    pub rep: i32,
    pub vehicle: String,
}

/// One completion's statistics on a drift contest's wall.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DriftContest {
    /// The contest's final drift score.
    pub score: i32,
    /// Total event REP, as for a sprint.
    pub rep: i32,
    /// One-based placing, the value the live Speedwall progress carries.
    pub position: u32,
    pub vehicle: String,
}

/// A completion's durable speed-wall statistics, by wall layout.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Record {
    Sprint(Sprint),
    DriftContest(DriftContest),
}
impl From<Sprint> for Record {
    fn from(value: Sprint) -> Self {
        Self::Sprint(value)
    }
}
impl From<DriftContest> for Record {
    fn from(value: DriftContest) -> Self {
        Self::DriftContest(value)
    }
}
impl Record {
    /// The race-event record types whose walls use this layout.
    pub fn kinds(&self) -> &'static [&'static str] {
        match self {
            Self::Sprint(_) => &["SpeedWall_SprintRace", "SpeedWall_TimeTrial"],
            Self::DriftContest(_) => &["SpeedWall_DriftContest"],
        }
    }
    pub fn prepare(&self, snapshot: &Snapshot, event: u32) -> Result<Op, Error> {
        match self {
            Self::Sprint(record) => record.prepare(snapshot, event),
            Self::DriftContest(record) => record.prepare(snapshot, event),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Current {
    pub account: AccountId,
    pub generation: u64,
    pub(super) rows: Vec<Row>,
}

fn valid_name(value: &str) -> bool {
    value.len() <= MAX_VALUE_BYTES && !value.contains('\0')
}
fn integer(row: &BTreeMap<u32, Value>, name: &str) -> Result<i32, Error> {
    match row.get(&key(name)) {
        Some(Value::Int(v)) => Ok(*v),
        _ => Err(Error::Config),
    }
}
fn float(row: &BTreeMap<u32, Value>, name: &str) -> Result<f32, Error> {
    match row.get(&key(name)) {
        Some(Value::Float(bits))
            if f32::from_bits(*bits).is_finite() && f32::from_bits(*bits) >= 0. =>
        {
            Ok(f32::from_bits(*bits))
        }
        _ => Err(Error::Config),
    }
}
fn text<'a>(row: &'a BTreeMap<u32, Value>, name: &str) -> Result<&'a str, Error> {
    match row.get(&key(name)) {
        Some(Value::String(v)) if valid_name(v) => Ok(v),
        _ => Err(Error::Config),
    }
}
fn validate_drift(id: u64, row: &BTreeMap<u32, Value>) -> Result<(), Error> {
    if u32::try_from(id).is_err()
        || row.len() != DRIFT_COLUMNS.len()
        || DRIFT_COLUMNS.iter().any(|c| !row.contains_key(&key(c)))
        || integer(row, "Version")? != 1
        || integer(row, "Attempts")? < 1
        || integer(row, "Position")? < 1
        || integer(row, "EventId")? as u32 != id as u32
    {
        return Err(Error::Config);
    }
    float(row, "REP")?;
    float(row, "Score")?;
    text(row, "Vehicle")?;
    text(row, "SecondaryVehicle")?;
    Ok(())
}
fn validate(id: u64, row: &BTreeMap<u32, Value>) -> Result<(), Error> {
    if u32::try_from(id).is_err()
        || row.len() != COLUMNS.len()
        || COLUMNS.iter().any(|c| !row.contains_key(&key(c)))
        || integer(row, "Version")? != 1
        || integer(row, "Attempts")? < 1
        || integer(row, "EventId")? as u32 != id as u32
    {
        return Err(Error::Config);
    }
    float(row, "REP")?;
    float(row, "Time")?;
    text(row, "Vehicle")?;
    text(row, "SecondaryVehicle")?;
    Ok(())
}
fn load(
    snapshot: &Snapshot,
    name: &str,
    check: fn(u64, &BTreeMap<u32, Value>) -> Result<(), Error>,
) -> Result<Table, Error> {
    let table = snapshot.tables.get(&key(name)).cloned().unwrap_or_default();
    table.validate()?;
    if table.rows.len() > MAX_ROWS / 2 {
        return Err(Error::Bounds);
    }
    for (&id, row) in &table.rows {
        check(id, row)?;
    }
    Ok(table)
}
fn table(snapshot: &Snapshot) -> Result<Table, Error> {
    load(snapshot, TABLE, validate)
}
fn drift_table(snapshot: &Snapshot) -> Result<Table, Error> {
    load(snapshot, DRIFT_TABLE, validate_drift)
}
/// A wall keeps one layout, and both tables together stay within the bound.
fn check_walls(this: &Table, other: &Table, event: u32) -> Result<(), Error> {
    if other.rows.contains_key(&u64::from(event)) {
        return Err(Error::Config);
    }
    if this.rows.len() + other.rows.len() > MAX_ROWS / 2 {
        return Err(Error::Bounds);
    }
    Ok(())
}

impl Sprint {
    /// REP keeps the high result and Time the low result, with their respective
    /// vehicle tokens. The caller puts this operation in the completion batch;
    /// repository retry keys provide exactly-once attempt increments.
    pub fn prepare(&self, snapshot: &Snapshot, event: u32) -> Result<Op, Error> {
        if self.time_ms == 0 || self.rep < 0 || !valid_name(&self.vehicle) {
            return Err(Error::Invalid);
        }
        let mut table = table(snapshot)?;
        let other = drift_table(snapshot)?;
        let prior = table.rows.get(&u64::from(event));
        let rep = self.rep as f32;
        let time = self.time_ms as f32;
        let (attempts, best_rep, best_time, vehicle, secondary) = match prior {
            None => (1, rep, time, self.vehicle.as_str(), self.vehicle.as_str()),
            Some(old) => {
                let old_rep = float(old, "REP")?;
                let old_time = float(old, "Time")?;
                (
                    integer(old, "Attempts")?
                        .checked_add(1)
                        .ok_or(Error::Bounds)?,
                    rep.max(old_rep),
                    time.min(old_time),
                    if rep > old_rep {
                        self.vehicle.as_str()
                    } else {
                        text(old, "Vehicle")?
                    },
                    if time < old_time {
                        self.vehicle.as_str()
                    } else {
                        text(old, "SecondaryVehicle")?
                    },
                )
            }
        };
        let row = BTreeMap::from([
            (key("Version"), Value::Int(1)),
            (key("EventId"), Value::Int(event as i32)),
            (key("Attempts"), Value::Int(attempts)),
            (key("REP"), Value::Float(best_rep.to_bits())),
            (key("Time"), Value::Float(best_time.to_bits())),
            (key("Vehicle"), Value::String(vehicle.to_owned())),
            (key("SecondaryVehicle"), Value::String(secondary.to_owned())),
        ]);
        table.rows.insert(u64::from(event), row);
        check_walls(&table, &other, event)?;
        table.validate()?;
        Ok(Op::SetTable(key(TABLE), table))
    }
}

impl DriftContest {
    /// REP and Score keep the high result, with `Vehicle` and
    /// `SecondaryVehicle` respectively (the sprint's pairing: REP with
    /// `Vehicle`, the family's own stat with `SecondaryVehicle`; inferred),
    /// and Position the low result. Attempts count completions; the caller's
    /// completion batch makes the increment retry-safe, as for sprints.
    pub fn prepare(&self, snapshot: &Snapshot, event: u32) -> Result<Op, Error> {
        let position = i32::try_from(self.position).map_err(|_| Error::Invalid)?;
        if self.score < 0 || self.rep < 0 || position < 1 || !valid_name(&self.vehicle) {
            return Err(Error::Invalid);
        }
        let other = table(snapshot)?;
        let mut table = drift_table(snapshot)?;
        let rep = self.rep as f32;
        let score = self.score as f32;
        let (attempts, best_rep, best_score, best_position, vehicle, secondary) =
            match table.rows.get(&u64::from(event)) {
                None => (
                    1,
                    rep,
                    score,
                    position,
                    self.vehicle.as_str(),
                    self.vehicle.as_str(),
                ),
                Some(old) => {
                    let old_rep = float(old, "REP")?;
                    let old_score = float(old, "Score")?;
                    (
                        integer(old, "Attempts")?
                            .checked_add(1)
                            .ok_or(Error::Bounds)?,
                        rep.max(old_rep),
                        score.max(old_score),
                        position.min(integer(old, "Position")?),
                        if rep > old_rep {
                            self.vehicle.as_str()
                        } else {
                            text(old, "Vehicle")?
                        },
                        if score > old_score {
                            self.vehicle.as_str()
                        } else {
                            text(old, "SecondaryVehicle")?
                        },
                    )
                }
            };
        let row = BTreeMap::from([
            (key("Version"), Value::Int(1)),
            (key("EventId"), Value::Int(event as i32)),
            (key("Attempts"), Value::Int(attempts)),
            (key("Position"), Value::Int(best_position)),
            (key("REP"), Value::Float(best_rep.to_bits())),
            (key("Score"), Value::Float(best_score.to_bits())),
            (key("Vehicle"), Value::String(vehicle.to_owned())),
            (key("SecondaryVehicle"), Value::String(secondary.to_owned())),
        ]);
        validate_drift(u64::from(event), &row)?;
        table.rows.insert(u64::from(event), row);
        check_walls(&table, &other, event)?;
        table.validate()?;
        Ok(Op::SetTable(key(DRIFT_TABLE), table))
    }
}

/// Fold sprint rows recorded under a narrative event ID into the standard
/// event row: attempts add, REP keeps the high result and Time the low result
/// with their vehicle tokens, and the narrative row is removed. Earlier local
/// builds keyed narrative finishes by their own record ID (E1282); the client
/// and the official server use the standard event only (E1280, E1283). `None`
/// when no mapped narrative row exists.
pub fn fold_narrative(
    snapshot: &Snapshot,
    standard: &BTreeMap<u32, u32>,
) -> Result<Option<Op>, Error> {
    let mut table = table(snapshot)?;
    let mut changed = false;
    for (&narrative, &event) in standard {
        if narrative == event {
            continue;
        }
        let Some(old) = table.rows.remove(&u64::from(narrative)) else {
            continue;
        };
        changed = true;
        let row = match table.rows.get(&u64::from(event)) {
            None => old,
            Some(kept) => {
                let (old_rep, kept_rep) = (float(&old, "REP")?, float(kept, "REP")?);
                let (old_time, kept_time) = (float(&old, "Time")?, float(kept, "Time")?);
                let attempts = integer(kept, "Attempts")?
                    .checked_add(integer(&old, "Attempts")?)
                    .ok_or(Error::Bounds)?;
                let (rep, vehicle) = if old_rep > kept_rep {
                    (old_rep, text(&old, "Vehicle")?)
                } else {
                    (kept_rep, text(kept, "Vehicle")?)
                };
                let (time, secondary) = if old_time < kept_time {
                    (old_time, text(&old, "SecondaryVehicle")?)
                } else {
                    (kept_time, text(kept, "SecondaryVehicle")?)
                };
                BTreeMap::from([
                    (key("Version"), Value::Int(1)),
                    (key("Attempts"), Value::Int(attempts)),
                    (key("REP"), Value::Float(rep.to_bits())),
                    (key("Time"), Value::Float(time.to_bits())),
                    (key("Vehicle"), Value::String(vehicle.to_owned())),
                    (key("SecondaryVehicle"), Value::String(secondary.to_owned())),
                ])
            }
        };
        let mut row = row;
        row.insert(key("EventId"), Value::Int(event as i32));
        validate(u64::from(event), &row)?;
        table.rows.insert(u64::from(event), row);
    }
    if !changed {
        return Ok(None);
    }
    table.validate()?;
    Ok(Some(Op::SetTable(key(TABLE), table)))
}

impl Current {
    pub fn from_snapshot(account: AccountId, snapshot: &Snapshot) -> Result<Self, ContentError> {
        let table = table(snapshot).map_err(|_| ContentError::Invalid)?;
        let drift = drift_table(snapshot).map_err(|_| ContentError::Invalid)?;
        if table.rows.len() + drift.rows.len() > MAX_ROWS / 2
            || drift.rows.keys().any(|id| table.rows.contains_key(id))
        {
            return Err(ContentError::Invalid);
        }
        let mut rows = Vec::new();
        for (event, row) in table.rows {
            let event = event as u32;
            for stat_type in [0, 1] {
                rows.push(Row {
                    speed_wall_id: event,
                    stat_type,
                    rank: 1,
                    rating_bits: 0,
                    total_count: 1,
                    integers: vec![(
                        "Attempts".into(),
                        integer(&row, "Attempts").map_err(|_| ContentError::Invalid)?,
                    )],
                    floats: vec![
                        (
                            "REP".into(),
                            float(&row, "REP")
                                .map_err(|_| ContentError::Invalid)?
                                .to_bits(),
                        ),
                        (
                            "Time".into(),
                            float(&row, "Time")
                                .map_err(|_| ContentError::Invalid)?
                                .to_bits(),
                        ),
                    ],
                    strings: Some(vec![
                        (
                            "SecondaryVehicle".into(),
                            text(&row, "SecondaryVehicle")
                                .map_err(|_| ContentError::Invalid)?
                                .to_owned(),
                        ),
                        (
                            "Vehicle".into(),
                            text(&row, "Vehicle")
                                .map_err(|_| ContentError::Invalid)?
                                .to_owned(),
                        ),
                    ]),
                });
            }
        }
        let invalid = |_| ContentError::Invalid;
        for (event, row) in drift.rows {
            for stat_type in [0, 1] {
                rows.push(Row {
                    speed_wall_id: event as u32,
                    stat_type,
                    rank: 1,
                    rating_bits: 0,
                    total_count: 1,
                    integers: vec![
                        (
                            "Attempts".into(),
                            integer(&row, "Attempts").map_err(invalid)?,
                        ),
                        (
                            "Position".into(),
                            integer(&row, "Position").map_err(invalid)?,
                        ),
                    ],
                    floats: vec![
                        ("REP".into(), float(&row, "REP").map_err(invalid)?.to_bits()),
                        (
                            "Score".into(),
                            float(&row, "Score").map_err(invalid)?.to_bits(),
                        ),
                    ],
                    strings: Some(vec![
                        (
                            "SecondaryVehicle".into(),
                            text(&row, "SecondaryVehicle").map_err(invalid)?.to_owned(),
                        ),
                        (
                            "Vehicle".into(),
                            text(&row, "Vehicle").map_err(invalid)?.to_owned(),
                        ),
                    ]),
                });
            }
        }
        Ok(Self {
            account,
            generation: snapshot.generation,
            rows,
        })
    }
}

#[cfg(test)]
mod tests;
