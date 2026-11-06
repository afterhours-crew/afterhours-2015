// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Local speed-wall records share the rewards transaction. They use
//! account-owned versioned tables, separate from the optional read-only
//! imported wall document. Each wall's own row carries the stat set the
//! official in-game replies (`2050/20`) carry for its category, which is the
//! category's authored `Stats` ([`Layout`]; E1288, 23 captures):
//!
//! - Time and REP ([`Sprint`]): sprint, time trial, drag race, speed run;
//! - Time, REP and Position ([`Circuit`]): circuit, time attack;
//! - Score and REP ([`ScoreTrial`]): drift trial, touge, drift train, drift
//!   corner;
//! - Score, REP and Position ([`DriftContest`]): drift contest, gymkhana.
//!
//! Every layout also carries Attempts, Vehicle and SecondaryVehicle. One
//! table owns each layout. A wall keeps one layout across all four tables,
//! and all four together hold at most [`MAX_WALLS`] walls (each wall is
//! listed for two stat types).
//!
//! A row applies the authored update methods to the run (E1288: every
//! official own-row history follows them with no violation): Attempts +1,
//! REP and Score keep the high result, Time and Position the low result.
//! `Vehicle` is replaced only by a strict REP improvement and
//! `SecondaryVehicle` only by a strict improvement of the secondary ranked
//! stat (observed: wall 1093714997 kept `Vehicle` on REP 500 = 500 while
//! `SecondaryVehicle` followed the Score gain). No capture shows a row being
//! created; the first row takes the run's values (the authored defaults,
//! Attempts 0, Time and Position 99999999, Score 0, REP and vehicles empty,
//! are improved by any realistic run; inferred from content).
use super::{MAX_ROWS, MAX_VALUE_BYTES, Row};
use crate::{ContentError, persistent::key};
use nfs_storage::{
    AccountId, Error, Op, Snapshot,
    tables::{Table, Value},
};
use std::collections::BTreeMap;

pub mod layout;
pub use layout::{Layout, MAX_STAT_NAME_BYTES, MAX_STATS, StatKind, StatSpec, UpdateMethod};

/// The Time-and-REP walls' table.
pub const SPRINT_TABLE: &str = "AfterhoursSprintSpeedwalls";
/// The Time-REP-Position walls' table.
pub const CIRCUIT_TABLE: &str = "AfterhoursCircuitSpeedwalls";
/// The Score-and-REP walls' table, drift corners included.
pub const SCORE_TRIAL_TABLE: &str = "AfterhoursScoreTrialSpeedwalls";
/// The Score-REP-Position walls' table.
pub const DRIFT_CONTEST_TABLE: &str = "AfterhoursDriftContestSpeedwalls";
/// The walls one account can hold: each is listed for two stat types.
pub const MAX_WALLS: usize = MAX_ROWS / 2;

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
    // A placing keeps the low result (circuits and drift contests).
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
/// trial (E1288: the official time-trial rows carry the sprint's stat set),
/// a drag race or a speed run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Sprint {
    pub time_ms: u32,
    /// Total race REP, including driving credits already banked while racing.
    pub rep: i32,
    pub vehicle: String,
}

/// One completion's statistics on a circuit's (or time attack's) wall.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Circuit {
    /// The total race time (E1288: registry-93 circuit times of 114-138 s
    /// against a stored 92,888 ms on a two-lap circuit; not a lap).
    pub time_ms: u32,
    /// Total event REP, as for a sprint.
    pub rep: i32,
    /// One-based placing, the value the live Speedwall progress carries.
    pub position: u32,
    pub vehicle: String,
}

/// One completion's statistics on a Score-and-REP wall: a drift trial (and
/// the touge and drift-train walls of the same stat set) or a drift corner.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScoreTrial {
    /// The final score; a run may bank 0.
    pub score: i32,
    /// Total event REP (a drift corner's authored event REP).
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
    Circuit(Circuit),
    ScoreTrial(ScoreTrial),
    DriftContest(DriftContest),
}
impl From<Sprint> for Record {
    fn from(value: Sprint) -> Self {
        Self::Sprint(value)
    }
}
impl From<Circuit> for Record {
    fn from(value: Circuit) -> Self {
        Self::Circuit(value)
    }
}
impl From<ScoreTrial> for Record {
    fn from(value: ScoreTrial) -> Self {
        Self::ScoreTrial(value)
    }
}
impl From<DriftContest> for Record {
    fn from(value: DriftContest) -> Self {
        Self::DriftContest(value)
    }
}
impl Record {
    /// The wall layout this record belongs to.
    pub fn layout(&self) -> Layout {
        match self {
            Self::Sprint(_) => Layout::TimeRep,
            Self::Circuit(_) => Layout::TimeRepPosition,
            Self::ScoreTrial(_) => Layout::ScoreRep,
            Self::DriftContest(_) => Layout::ScoreRepPosition,
        }
    }
    pub fn prepare(&self, snapshot: &Snapshot, event: u32) -> Result<Op, Error> {
        match self {
            Self::Sprint(record) => record.prepare(snapshot, event),
            Self::Circuit(record) => record.prepare(snapshot, event),
            Self::ScoreTrial(record) => record.prepare(snapshot, event),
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
/// One stored row of `layout`: exactly its columns, version 1, at least one
/// attempt, a positive Position where the layout has one, and the row's own
/// event ID.
fn validate(layout: Layout, id: u64, row: &BTreeMap<u32, Value>) -> Result<(), Error> {
    let columns = layout.columns();
    if u32::try_from(id).is_err()
        || row.len() != columns.len()
        || columns.iter().any(|c| !row.contains_key(&key(c)))
        || integer(row, "Version")? != 1
        || integer(row, "Attempts")? < 1
        || (layout.positioned() && integer(row, "Position")? < 1)
        || integer(row, "EventId")? as u32 != id as u32
    {
        return Err(Error::Config);
    }
    float(row, "REP")?;
    float(row, layout.secondary())?;
    text(row, "Vehicle")?;
    text(row, "SecondaryVehicle")?;
    Ok(())
}
fn load(snapshot: &Snapshot, layout: Layout) -> Result<Table, Error> {
    let table = snapshot
        .tables
        .get(&key(layout.table()))
        .cloned()
        .unwrap_or_default();
    table.validate()?;
    if table.rows.len() > MAX_WALLS {
        return Err(Error::Bounds);
    }
    for (&id, row) in &table.rows {
        validate(layout, id, row)?;
    }
    Ok(table)
}
/// Every layout's table, validated.
fn load_all(snapshot: &Snapshot) -> Result<BTreeMap<Layout, Table>, Error> {
    Layout::ALL
        .iter()
        .map(|&layout| Ok((layout, load(snapshot, layout)?)))
        .collect()
}
/// A wall keeps one layout across all four tables (`layout`'s table may
/// hold `event`, no other may), and all four together stay within
/// [`MAX_WALLS`].
fn check_walls(tables: &BTreeMap<Layout, Table>, layout: Layout, event: u32) -> Result<(), Error> {
    if tables
        .iter()
        .any(|(&other, table)| other != layout && table.rows.contains_key(&u64::from(event)))
    {
        return Err(Error::Config);
    }
    if tables.values().map(|t| t.rows.len()).sum::<usize>() > MAX_WALLS {
        return Err(Error::Bounds);
    }
    Ok(())
}

/// One run's values in a layout's terms.
struct Run<'a> {
    rep: f32,
    /// Time in ms or Score: the layout's secondary ranked stat.
    stat: f32,
    /// One-based placing, for positioned layouts only.
    position: Option<i32>,
    vehicle: &'a str,
}

/// The completion batch's operation for one run of `layout` on `event`'s
/// wall. Repository retry keys of the caller's batch provide exactly-once
/// attempt increments.
fn record(layout: Layout, snapshot: &Snapshot, event: u32, run: Run<'_>) -> Result<Op, Error> {
    if run.position.is_some() != layout.positioned() {
        return Err(Error::Invalid);
    }
    let mut tables = load_all(snapshot)?;
    let table = tables.get_mut(&layout).ok_or(Error::Config)?;
    let timed = layout.timed();
    let (attempts, rep, stat, position, vehicle, secondary) =
        match table.rows.get(&u64::from(event)) {
            None => (1, run.rep, run.stat, run.position, run.vehicle, run.vehicle),
            Some(old) => {
                let old_rep = float(old, "REP")?;
                let old_stat = float(old, layout.secondary())?;
                let improved = if timed {
                    run.stat < old_stat
                } else {
                    run.stat > old_stat
                };
                (
                    integer(old, "Attempts")?
                        .checked_add(1)
                        .ok_or(Error::Bounds)?,
                    run.rep.max(old_rep),
                    if timed {
                        run.stat.min(old_stat)
                    } else {
                        run.stat.max(old_stat)
                    },
                    match run.position {
                        Some(position) => Some(position.min(integer(old, "Position")?)),
                        None => None,
                    },
                    if run.rep > old_rep {
                        run.vehicle
                    } else {
                        text(old, "Vehicle")?
                    },
                    if improved {
                        run.vehicle
                    } else {
                        text(old, "SecondaryVehicle")?
                    },
                )
            }
        };
    let mut row = BTreeMap::from([
        (key("Version"), Value::Int(1)),
        (key("EventId"), Value::Int(event as i32)),
        (key("Attempts"), Value::Int(attempts)),
        (key("REP"), Value::Float(rep.to_bits())),
        (key(layout.secondary()), Value::Float(stat.to_bits())),
        (key("Vehicle"), Value::String(vehicle.to_owned())),
        (key("SecondaryVehicle"), Value::String(secondary.to_owned())),
    ]);
    if let Some(position) = position {
        row.insert(key("Position"), Value::Int(position));
    }
    validate(layout, u64::from(event), &row)?;
    table.rows.insert(u64::from(event), row);
    table.validate()?;
    let table = table.clone();
    check_walls(&tables, layout, event)?;
    Ok(Op::SetTable(key(layout.table()), table))
}

impl Sprint {
    /// REP keeps the high result and Time the low result, with their respective
    /// vehicle tokens. The caller puts this operation in the completion batch;
    /// repository retry keys provide exactly-once attempt increments.
    pub fn prepare(&self, snapshot: &Snapshot, event: u32) -> Result<Op, Error> {
        if self.time_ms == 0 || self.rep < 0 || !valid_name(&self.vehicle) {
            return Err(Error::Invalid);
        }
        record(
            Layout::TimeRep,
            snapshot,
            event,
            Run {
                rep: self.rep as f32,
                stat: self.time_ms as f32,
                position: None,
                vehicle: &self.vehicle,
            },
        )
    }
}

impl Circuit {
    /// REP keeps the high result, Time and Position the low result; `Vehicle`
    /// follows REP and `SecondaryVehicle` Time (E1288: `timeattack_014`, a
    /// Time gain changed `SecondaryVehicle` only).
    pub fn prepare(&self, snapshot: &Snapshot, event: u32) -> Result<Op, Error> {
        let position = i32::try_from(self.position).map_err(|_| Error::Invalid)?;
        if self.time_ms == 0 || self.rep < 0 || position < 1 || !valid_name(&self.vehicle) {
            return Err(Error::Invalid);
        }
        record(
            Layout::TimeRepPosition,
            snapshot,
            event,
            Run {
                rep: self.rep as f32,
                stat: self.time_ms as f32,
                position: Some(position),
                vehicle: &self.vehicle,
            },
        )
    }
}

impl ScoreTrial {
    /// REP and Score keep the high result, independently; `Vehicle` follows
    /// REP and `SecondaryVehicle` Score (E1288: `drifttrain_015`/`_018` and
    /// drift corner 1093714997, a Score gain changed `SecondaryVehicle`
    /// only). A score of 0 is a valid run.
    pub fn prepare(&self, snapshot: &Snapshot, event: u32) -> Result<Op, Error> {
        if self.score < 0 || self.rep < 0 || !valid_name(&self.vehicle) {
            return Err(Error::Invalid);
        }
        record(
            Layout::ScoreRep,
            snapshot,
            event,
            Run {
                rep: self.rep as f32,
                stat: self.score as f32,
                position: None,
                vehicle: &self.vehicle,
            },
        )
    }
}

impl DriftContest {
    /// REP and Score keep the high result, with `Vehicle` and
    /// `SecondaryVehicle` respectively, and Position the low result. The
    /// Score pairing is the authored one of the Score-REP walls (inferred: no
    /// own drift-contest Score gain was captured). Attempts count
    /// completions; the caller's completion batch makes the increment
    /// retry-safe, as for sprints.
    pub fn prepare(&self, snapshot: &Snapshot, event: u32) -> Result<Op, Error> {
        let position = i32::try_from(self.position).map_err(|_| Error::Invalid)?;
        if self.score < 0 || self.rep < 0 || position < 1 || !valid_name(&self.vehicle) {
            return Err(Error::Invalid);
        }
        record(
            Layout::ScoreRepPosition,
            snapshot,
            event,
            Run {
                rep: self.rep as f32,
                stat: self.score as f32,
                position: Some(position),
                vehicle: &self.vehicle,
            },
        )
    }
}

/// Fold sprint rows recorded under a narrative event ID into the standard
/// event row: attempts add, REP keeps the high result and Time the low result
/// with their vehicle tokens, and the narrative row is removed. Earlier local
/// builds keyed narrative finishes by their own record ID (E1282); the client
/// and the official server use the standard event only (E1280, E1283). `None`
/// when no mapped narrative row exists. Only sprint rows were ever written
/// under a narrative ID; the other layouts are keyed by the standard event
/// from their first row.
pub fn fold_narrative(
    snapshot: &Snapshot,
    standard: &BTreeMap<u32, u32>,
) -> Result<Option<Op>, Error> {
    let layout = Layout::TimeRep;
    let mut table = load(snapshot, layout)?;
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
        validate(layout, u64::from(event), &row)?;
        table.rows.insert(u64::from(event), row);
    }
    if !changed {
        return Ok(None);
    }
    table.validate()?;
    Ok(Some(Op::SetTable(key(layout.table()), table)))
}

/// The drift-corner table earlier builds wrote: per wall exactly Attempts
/// (Int), Score (Int, the best) and Vehicle (the best score's car), with no
/// REP and no SecondaryVehicle. No reply ever read it.
pub const LEGACY_CORNER_TABLE: &str = "AfterhoursDriftCornerSpeedwalls";

/// Move the legacy drift-corner rows ([`LEGACY_CORNER_TABLE`]) into the
/// Score-and-REP table, the layout of the official drift-corner walls
/// (E1288: the captured walls 1093714992-1093715005 carry REP, Score,
/// Attempts, Vehicle and SecondaryVehicle; REP 500 on all 1,447 rows of
/// every persona).
///
/// `corner_rep` maps each installed drift corner's wall to its authored
/// event REP. A mapped row (Attempts a, Score s, Vehicle v) becomes {Attempts
/// a, REP = the wall's event REP, Score s, Vehicle v, SecondaryVehicle v}.
/// `v` was the best score's car, so `SecondaryVehicle` is exact; the car of
/// the first run, which `Vehicle` holds under a constant REP, was never
/// stored, so `v` is the only known value there (an approximation). A wall
/// the map does not name stays in the legacy table untouched. A wall that
/// already has a row in any speed-wall table is a `Config` error.
///
/// Returns the two table operations (the Score-and-REP table, then the
/// legacy table without the folded rows), or `None` when no mapped legacy
/// row remains: the change is idempotent.
pub fn fold_corner_walls(
    snapshot: &Snapshot,
    corner_rep: &BTreeMap<u32, i32>,
) -> Result<Option<Vec<Op>>, Error> {
    let Some(legacy) = snapshot.tables.get(&key(LEGACY_CORNER_TABLE)) else {
        return Ok(None);
    };
    legacy.validate()?;
    if legacy.rows.len() > MAX_WALLS {
        return Err(Error::Bounds);
    }
    let layout = Layout::ScoreRep;
    let mut tables = load_all(snapshot)?;
    let mut remaining = Table::default();
    let mut changed = false;
    for (&id, row) in &legacy.rows {
        let wall = u32::try_from(id).map_err(|_| Error::Invalid)?;
        let (attempts, score, vehicle) = match (
            row.len(),
            row.get(&key("Attempts")),
            row.get(&key("Score")),
            row.get(&key("Vehicle")),
        ) {
            (3, Some(Value::Int(a)), Some(Value::Int(s)), Some(Value::String(v)))
                if *a >= 1 && *s >= 0 && valid_name(v) =>
            {
                (*a, *s, v.as_str())
            }
            _ => return Err(Error::Invalid),
        };
        let Some(&rep) = corner_rep.get(&wall) else {
            remaining.rows.insert(id, row.clone());
            continue;
        };
        if rep < 0 {
            return Err(Error::Invalid);
        }
        if tables.values().any(|t| t.rows.contains_key(&id)) {
            return Err(Error::Config);
        }
        let row = BTreeMap::from([
            (key("Version"), Value::Int(1)),
            (key("EventId"), Value::Int(wall as i32)),
            (key("Attempts"), Value::Int(attempts)),
            (key("REP"), Value::Float((rep as f32).to_bits())),
            (key("Score"), Value::Float((score as f32).to_bits())),
            (key("Vehicle"), Value::String(vehicle.to_owned())),
            (key("SecondaryVehicle"), Value::String(vehicle.to_owned())),
        ]);
        validate(layout, id, &row)?;
        tables
            .get_mut(&layout)
            .ok_or(Error::Config)?
            .rows
            .insert(id, row);
        changed = true;
    }
    if !changed {
        return Ok(None);
    }
    if tables.values().map(|t| t.rows.len()).sum::<usize>() > MAX_WALLS {
        return Err(Error::Bounds);
    }
    let trial = tables.remove(&layout).ok_or(Error::Config)?;
    trial.validate()?;
    remaining.validate()?;
    Ok(Some(vec![
        Op::SetTable(key(layout.table()), trial),
        Op::SetTable(key(LEGACY_CORNER_TABLE), remaining),
    ]))
}

impl Current {
    /// The owned rows of every layout, two per wall (stat types 0 and 1),
    /// with the maps in the official key order: integers `Attempts` then
    /// `Position`, floats `REP` then `Score`/`Time`, strings
    /// `SecondaryVehicle` then `Vehicle`. An account whose tables exceed the
    /// wall bound or share a wall is refused.
    pub fn from_snapshot(account: AccountId, snapshot: &Snapshot) -> Result<Self, ContentError> {
        let invalid = |_| ContentError::Invalid;
        let tables = load_all(snapshot).map_err(invalid)?;
        if tables.values().map(|t| t.rows.len()).sum::<usize>() > MAX_WALLS {
            return Err(ContentError::Invalid);
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut rows = Vec::new();
        for layout in Layout::ALL {
            for (&event, row) in &tables[&layout].rows {
                if !seen.insert(event) {
                    return Err(ContentError::Invalid);
                }
                let mut integers = vec![(
                    "Attempts".to_owned(),
                    integer(row, "Attempts").map_err(invalid)?,
                )];
                if layout.positioned() {
                    integers.push((
                        "Position".to_owned(),
                        integer(row, "Position").map_err(invalid)?,
                    ));
                }
                let floats = vec![
                    (
                        "REP".to_owned(),
                        float(row, "REP").map_err(invalid)?.to_bits(),
                    ),
                    (
                        layout.secondary().to_owned(),
                        float(row, layout.secondary()).map_err(invalid)?.to_bits(),
                    ),
                ];
                let strings = vec![
                    (
                        "SecondaryVehicle".to_owned(),
                        text(row, "SecondaryVehicle").map_err(invalid)?.to_owned(),
                    ),
                    (
                        "Vehicle".to_owned(),
                        text(row, "Vehicle").map_err(invalid)?.to_owned(),
                    ),
                ];
                for stat_type in [0, 1] {
                    rows.push(Row {
                        speed_wall_id: event as u32,
                        stat_type,
                        rank: 1,
                        rating_bits: 0,
                        total_count: 1,
                        integers: integers.clone(),
                        floats: floats.clone(),
                        strings: Some(strings.clone()),
                    });
                }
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
