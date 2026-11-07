// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! One completed event's rewards as a single retry-safe account change: the REP
//! credit with its derived level and unlocks, the bank cash, the earned-cash
//! statistic and the account's race-event record. The caller establishes the
//! completion from owned event state and its rewards from installed content; this
//! module reads no wire request. A repeated batch ID is answered by the repository
//! from history, so a retried completion pays once.
use crate::{awards, bank::Balance, inventory, persistent, reputation};
use nfs_storage::{Batch, Op, Snapshot, tables::Value};

/// An objective already attributed to this owned result by authored conditions.
/// This service does not decide which race or finishing position completes it.
pub struct Story<'a> {
    pub policy: crate::story::Policy<'a>,
    pub objective: u64,
}

/// Commit an owned result and its optional story handoff together. Consult the
/// durable retry receipt before preparing against changed objective/balance
/// state, including after another objective has completed. Unknown/evicted
/// receipts do not bypass the story policy's active and unclaimed checks.
/// Initialization belongs to the caller; this never manufactures an account.
pub fn commit(
    repository: &dyn nfs_storage::InventoryRepository,
    account: nfs_storage::AccountId,
    policy: &reputation::earned::Policy,
    completion: &Completion,
    story: Option<Story<'_>>,
    now: nfs_storage::Timestamp,
) -> Result<nfs_storage::Applied, inventory::Error> {
    if let Some(receipt) = repository.receipt(account, completion.batch_id)? {
        return Ok(receipt);
    }
    let snapshot = repository.snapshot(account)?;
    let mut batch = prepare(policy, &snapshot, completion)?;
    if let Some(story) = story {
        let operation = story.policy.next_operation(&snapshot)?;
        let crate::story::Prepared::Mutation(mut combined) = story.policy.complete(
            &snapshot,
            snapshot.generation,
            operation,
            story.objective,
            batch.ops,
        )?
        else {
            return Err(nfs_storage::Error::Conflict.into());
        };
        // The result owner retains the identity of this occurrence. The story
        // ledger's monotonic operation still records completion provenance.
        combined.id = completion.batch_id;
        combined.validate()?;
        batch = combined;
    }
    // A replay (the receipt above, or `apply` racing another worker) answers
    // with the Total this completion's own commit recorded.
    reputation::earned::apply_recording_total(
        repository,
        account,
        policy.tables,
        &snapshot,
        &batch,
        now,
    )
}

/// The earned-cash statistic (GameplayStatsTable store `CashEarned`, the 2050/71
/// `CEAR` value; E995 shows it rise by the event's cash).
const STATS_TABLE: &str = "GameplayStatsTable";
const CASH_EARNED: &str = "CashEarned";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Completion {
    /// The standard race-event ID: the djb2-xor hash of the game-mode ID asset
    /// name, after the installed NarrativeToStandardEventMap for a story variant.
    /// Story and normal variants share this row (E1283).
    pub event_id: u32,
    /// The SpeedWall category of the event, the record's type string.
    pub kind: String,
    /// The row layout of the event's wall, decided by the category's
    /// authored stat set. A speed-wall record must be of this layout.
    pub layout: crate::speedwall::Layout,
    /// Zero-based finishing position (E995: a win is recorded as 0).
    pub position: u32,
    pub cash: u32,
    pub rep: reputation::Scores,
    /// The completion's retry key, stable across retries of this completion.
    pub batch_id: u64,
    /// Optional completed speed-wall statistics in the layout of the event's
    /// wall, committed with its rewards and record.
    pub speedwall: Option<crate::speedwall::Record>,
}

/// Prepare the completion from one initialized account snapshot (persistent tables
/// and the awards document present). The record keeps the best position and counts
/// completions in `attempts` (E995: one completion recorded attempts 1); its name is
/// the event ID in decimal, its screenshot ID 0 (E995's nonzero value is not
/// derived) and its modification time 0, as observed.
pub fn prepare(
    policy: &reputation::earned::Policy,
    snapshot: &Snapshot,
    completion: &Completion,
) -> Result<Batch, inventory::Error> {
    let r = completion.rep;
    let rep = [r.total, r.build, r.crew, r.outlaw, r.speed, r.style];
    if rep.iter().any(|v| *v < 0) || completion.kind.is_empty() || completion.kind.len() > 128 {
        return Err(nfs_storage::Error::Invalid.into());
    }
    let mut ops: Vec<Op> = if rep.iter().any(|v| *v != 0) {
        policy.prepare(snapshot, r, completion.batch_id)?.ops
    } else {
        Vec::new()
    };
    let balance = Balance::from_snapshot(snapshot)?;
    let cash = balance
        .0
        .checked_add(completion.cash)
        .ok_or(nfs_storage::Error::Bounds)?;
    ops.push(Balance(cash).store());
    let loaded = policy.tables.view(snapshot)?;
    let table_key = persistent::key(STATS_TABLE);
    let column = persistent::key(CASH_EARNED);
    let earned = *loaded
        .stores()
        .get(&(table_key, column))
        .ok_or(nfs_storage::Error::Config)?;
    let added = i32::try_from(completion.cash).map_err(|_| nfs_storage::Error::Bounds)?;
    let mut table = snapshot
        .tables
        .get(&table_key)
        .ok_or(nfs_storage::Error::Config)?
        .clone();
    table.rows.entry(0).or_default().insert(
        column,
        Value::Int(
            earned
                .checked_add(added)
                .ok_or(nfs_storage::Error::Bounds)?,
        ),
    );
    let mut proposed = snapshot.clone();
    proposed.tables.insert(table_key, table.clone());
    policy.tables.view(&proposed)?;
    ops.push(Op::SetTable(table_key, table));
    let mut state = awards::State::load(snapshot).map_err(|_| nfs_storage::Error::Config)?;
    match state
        .events
        .iter_mut()
        .find(|(id, _)| *id == completion.event_id)
    {
        Some((_, event)) => {
            if event.kind != completion.kind {
                return Err(nfs_storage::Error::Config.into());
            }
            event.attempts = event
                .attempts
                .checked_add(1)
                .ok_or(nfs_storage::Error::Bounds)?;
            event.position = event.position.min(completion.position);
        }
        None => state.events.push((
            completion.event_id,
            awards::Event {
                attempts: 1,
                position: completion.position,
                record: awards::Record {
                    name: completion.event_id.to_string(),
                    screenshot: 0,
                    modified: 0,
                },
                kind: completion.kind.clone(),
            },
        )),
    }
    ops.extend(state.operations().map_err(|_| nfs_storage::Error::Bounds)?);
    if let Some(record) = &completion.speedwall {
        if record.layout() != completion.layout {
            return Err(nfs_storage::Error::Config.into());
        }
        ops.push(record.prepare(snapshot, completion.event_id)?);
    }
    let batch = Batch {
        id: completion.batch_id,
        expected_generation: snapshot.generation,
        ops,
    };
    batch.validate()?;
    Ok(batch)
}

/// Retry keys of the narrative-record correction: this namespace with the
/// snapshot generation it was prepared against. A retry at that generation is
/// answered from history; once applied, no narrative row remains to fold.
pub const NARRATIVE_FOLD_NAMESPACE: u64 = crate::batch_ids::NARRATIVE_FOLD;

/// Correct records kept under a narrative event ID by earlier local builds
/// (E1282: rows 3196290035 and 3239042131). The official server records the
/// story and normal variants of an event in one row under the standard event
/// of the installed NarrativeToStandardEventMap and lists no narrative ID
/// (E1283), so each mapped narrative race-event row folds into its standard
/// row (attempts add, the best position is kept, the standard row keeps its
/// screenshot unless it has none) and each narrative sprint row folds the same
/// way. `standard` maps narrative record IDs to standard event IDs. `None`
/// when the account holds no such row; no account is initialized here.
pub fn fold_narrative(
    snapshot: &Snapshot,
    standard: &std::collections::BTreeMap<u32, u32>,
) -> Result<Option<Batch>, inventory::Error> {
    let mut ops = Vec::new();
    if awards::present(snapshot) {
        let mut state = awards::State::load(snapshot).map_err(|_| nfs_storage::Error::Config)?;
        let mut changed = false;
        for (&narrative, &event) in standard {
            if narrative == event {
                continue;
            }
            let Some(at) = state.events.iter().position(|(id, _)| *id == narrative) else {
                continue;
            };
            changed = true;
            let (_, old) = state.events.remove(at);
            match state.events.iter_mut().find(|(id, _)| *id == event) {
                Some((_, kept)) => {
                    if kept.kind != old.kind {
                        return Err(nfs_storage::Error::Config.into());
                    }
                    kept.attempts = kept
                        .attempts
                        .checked_add(old.attempts)
                        .ok_or(nfs_storage::Error::Bounds)?;
                    kept.position = kept.position.min(old.position);
                    if kept.record.screenshot == 0 {
                        kept.record.screenshot = old.record.screenshot;
                    }
                }
                None => state.events.insert(
                    at,
                    (
                        event,
                        awards::Event {
                            record: awards::Record {
                                name: event.to_string(),
                                ..old.record
                            },
                            ..old
                        },
                    ),
                ),
            }
        }
        if changed {
            ops.extend(state.operations().map_err(|_| nfs_storage::Error::Bounds)?);
        }
    }
    if let Some(op) = crate::speedwall::records::fold_narrative(snapshot, standard)? {
        ops.push(op);
    }
    if ops.is_empty() {
        return Ok(None);
    }
    let batch = Batch {
        id: crate::batch_ids::keyed(NARRATIVE_FOLD_NAMESPACE, snapshot.generation)
            .ok_or(nfs_storage::Error::Bounds)?,
        expected_generation: snapshot.generation,
        ops,
    };
    batch.validate()?;
    Ok(Some(batch))
}

/// Apply [`fold_narrative`] to the current account and return the snapshot to
/// read from. A concurrent writer's conflict leaves the rows for the next read.
pub fn normalize_narrative(
    repository: &dyn nfs_storage::InventoryRepository,
    account: nfs_storage::AccountId,
    standard: &std::collections::BTreeMap<u32, u32>,
    snapshot: Snapshot,
    now: nfs_storage::Timestamp,
) -> Result<Snapshot, inventory::Error> {
    let Some(batch) = fold_narrative(&snapshot, standard)? else {
        return Ok(snapshot);
    };
    match repository.apply(account, &batch, now) {
        Ok(_) | Err(nfs_storage::Error::Conflict) => Ok(repository.snapshot(account)?),
        Err(error) => Err(error.into()),
    }
}

/// Retry keys of the drift-corner wall migration: this namespace with the
/// snapshot generation it was prepared against.
pub const CORNER_FOLD_NAMESPACE: u64 = crate::batch_ids::SPEEDWALL_CORNER_FOLD;

/// The drift-corner wall migration as one batch
/// ([`crate::speedwall::records::fold_corner_walls`]); `None` when no mapped
/// legacy row remains.
pub fn fold_corner_walls(
    snapshot: &Snapshot,
    corner_rep: &std::collections::BTreeMap<u32, i32>,
) -> Result<Option<Batch>, inventory::Error> {
    let Some(ops) = crate::speedwall::records::fold_corner_walls(snapshot, corner_rep)? else {
        return Ok(None);
    };
    let batch = Batch {
        id: crate::batch_ids::keyed(CORNER_FOLD_NAMESPACE, snapshot.generation)
            .ok_or(nfs_storage::Error::Bounds)?,
        expected_generation: snapshot.generation,
        ops,
    };
    batch.validate()?;
    Ok(Some(batch))
}

/// Apply [`fold_corner_walls`] to the current account and return the snapshot
/// to read from, as [`normalize_narrative`] does for narrative rows. A
/// concurrent writer's conflict leaves the rows for the next read.
pub fn normalize_walls(
    repository: &dyn nfs_storage::InventoryRepository,
    account: nfs_storage::AccountId,
    corner_rep: &std::collections::BTreeMap<u32, i32>,
    snapshot: Snapshot,
    now: nfs_storage::Timestamp,
) -> Result<Snapshot, inventory::Error> {
    let Some(batch) = fold_corner_walls(&snapshot, corner_rep)? else {
        return Ok(snapshot);
    };
    match repository.apply(account, &batch, now) {
        Ok(_) | Err(nfs_storage::Error::Conflict) => Ok(repository.snapshot(account)?),
        Err(error) => Err(error.into()),
    }
}

/// Retry keys of screenshot updates: this namespace with the snapshot
/// generation they were prepared against.
pub const SCREENSHOT_NAMESPACE: u64 = crate::batch_ids::EVENT_SCREENSHOT;

/// Set the race-event row's screenshot (`SCID`) to a committed Kickback
/// screenshot: E1283, the official row carries the ID of the latest
/// committed screenshot of that event, replaced on each repeat (E1026:
/// 249017895, 249017955 and 249018089 were the last commits of their events).
/// `name` is the `2053/8` NAME: the standard event ID, or a collected spot's
/// or completed activity's key (E1285). A separate change from
/// the completion: `None` when the account has no row for that event (an
/// unknown record name leaves every row alone) or already holds this ID.
pub fn record_screenshot(
    snapshot: &Snapshot,
    name: u64,
    screenshot_id: u64,
) -> Result<Option<Batch>, inventory::Error> {
    if screenshot_id == 0 || !awards::present(snapshot) {
        return Ok(None);
    }
    let Ok(event) = u32::try_from(name) else {
        return Ok(None);
    };
    let mut state = awards::State::load(snapshot).map_err(|_| nfs_storage::Error::Config)?;
    // A race event by its standard ID; else a collected spot's or a
    // completed activity's record by its key (E1285: every COLE and ACTI
    // record carries the ID of the snapshot committed under its key).
    let record = match state.events.iter_mut().find(|(id, _)| *id == event) {
        Some((_, row)) => &mut row.record,
        None => match state.collectibles.get_mut(&event) {
            Some(record) => record,
            None => match state.activities.get_mut(&event) {
                Some(record) => record,
                None => return Ok(None),
            },
        },
    };
    if record.screenshot == screenshot_id {
        return Ok(None);
    }
    record.screenshot = screenshot_id;
    let batch = Batch {
        id: crate::batch_ids::keyed(SCREENSHOT_NAMESPACE, snapshot.generation)
            .ok_or(nfs_storage::Error::Bounds)?,
        expected_generation: snapshot.generation,
        ops: state.operations().map_err(|_| nfs_storage::Error::Bounds)?,
    };
    batch.validate()?;
    Ok(Some(batch))
}

/// Apply [`record_screenshot`] to the current account. Returns whether a row
/// now carries the screenshot. A concurrent writer's conflict is retried once
/// against the newer snapshot; a replayed ID is verified against the rows.
pub fn commit_screenshot(
    repository: &dyn nfs_storage::InventoryRepository,
    account: nfs_storage::AccountId,
    name: u64,
    screenshot_id: u64,
    now: nfs_storage::Timestamp,
) -> Result<bool, inventory::Error> {
    for _ in 0..2 {
        let snapshot = repository.snapshot(account)?;
        let Some(batch) = record_screenshot(&snapshot, name, screenshot_id)? else {
            return Ok(u32::try_from(name).is_ok_and(|event| {
                awards::present(&snapshot)
                    && awards::State::load(&snapshot).is_ok_and(|s| {
                        s.events
                            .iter()
                            .any(|(id, e)| *id == event && e.record.screenshot == screenshot_id)
                            || [&s.collectibles, &s.activities].iter().any(|records| {
                                records
                                    .get(&event)
                                    .is_some_and(|r| r.screenshot == screenshot_id)
                            })
                    })
            }));
        };
        match repository.apply(account, &batch, now) {
            // A replayed ID is checked against the rows on the next pass.
            Ok(applied) if applied.replayed => continue,
            Ok(_) => return Ok(true),
            Err(nfs_storage::Error::Conflict) => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err(nfs_storage::Error::Conflict.into())
}

#[cfg(test)]
mod tests;
