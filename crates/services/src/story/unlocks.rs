// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Login repair of story offers (E1288 story rewards). The official grant is
//! one ownerless PURCHASABLE record per authored definition, kept forever (a
//! purchase re-offers it atomically, E1285 470.123/471.123 s), so the offer
//! itself is the durable record that the grant happened. At inventory load
//! every completed story objective whose authored part is not offered gains
//! that offer and one unread `unlockmessage` row, in one batch. The ledger's
//! `CLAIMED` flag is bookkeeping only: saves written by older builds hold
//! `CLAIMED = 1` without any offer (E1288 story-save census: 3 of 343 states).
//! No pending intent and no Items notification: officially story offers
//! arrive in the login inventory and their rows in the phone restore (E1026
//! flow 9 has no small Items file before 218 s; E1285 restores story rows like
//! REP rows). An offer and its row are one unit: without the unlock-message
//! policy, an inbox ring or a part message the repair plans nothing.
use super::*;
use crate::{inventory, item_unlocks, messages};
use nfs_storage::{AccountId, InventoryRepository, Timestamp};
use nfs_world_core::items::InventoryCatalog;

const LEDGER: &str = "AfterhoursStory";
const NAMESPACE: u64 = crate::batch_ids::STORY_UNLOCK_RECONCILE;
/// Concurrent-change retries of one load's repair.
const ATTEMPTS: usize = 4;
type Guid = [u8; 16];

/// What a story offer needs besides the story ledger: the offer policy, the
/// unlock-message rules and the dynamic inbox ring's installed capacity.
#[derive(Clone, Copy)]
pub struct Unlocks<'a> {
    pub items: &'a item_unlocks::Policy,
    pub messages: Option<&'a messages::unlocks::Policy>,
    pub capacity: u16,
}

/// A part message the ring had no free slot for: `(hash, item data id)`.
pub type Dropped = (u32, u32);

/// The repair as the inventory load runs it; `outcome` receives what it did,
/// for the caller to report.
pub struct AtLoad<'a> {
    pub story: &'a Policy<'a>,
    pub unlocks: Unlocks<'a>,
    pub outcome: &'a mut Outcome,
}

/// Why a repair planned nothing although a completed objective lacks its
/// offer. The load proceeds unchanged.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SkipReason {
    /// No unlock-message policy: the offer would come without its message.
    NoMessagePolicy,
    /// No dynamic inbox ring (capacity below the installed minimum of 2).
    NoCapacity,
    /// A definition to offer has no part message (unknown part or no
    /// Part-trigger rule naming it).
    NoPartMessage { definition: Guid },
    /// The saved story ledger does not validate against the running catalog.
    LedgerMismatch,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reconciled {
    pub batch: Batch,
    pub dropped: Vec<Dropped>,
    /// Each `(objective, definition)` the batch offers, in authored order.
    pub repaired: Vec<(u64, Guid)>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Reconcile {
    Nothing,
    Planned(Reconciled),
    Skipped(SkipReason),
}

/// What one load's repair did. Planning errors and exhausted conflicts are
/// reported here, not returned: the load never fails because of the repair.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Outcome {
    pub dropped: Vec<Dropped>,
    pub skipped: Option<SkipReason>,
    pub failed: Option<inventory::Error>,
    pub repaired: Vec<(u64, Guid)>,
}

fn apply(snapshot: &mut Snapshot, ops: Vec<Op>, out: &mut Vec<Op>) -> Result<(), Error> {
    for op in ops {
        match &op {
            Op::SetTable(table, value) => {
                snapshot.tables.insert(*table, value.clone());
            }
            Op::Insert(record) => {
                if snapshot.items.insert(record.id, record.clone()).is_some() {
                    return Err(Error::Invalid);
                }
                out.push(op);
            }
            _ => return Err(Error::Invalid),
        }
    }
    Ok(())
}

/// A store answer that refuses this batch itself rather than reporting
/// unavailable storage; the load keeps its snapshot and reports it.
fn refused(error: Error) -> bool {
    matches!(
        error,
        Error::Config
            | Error::Bounds
            | Error::Invalid
            | Error::UnknownItem
            | Error::DuplicateItem
            | Error::DanglingReference
    )
}

impl Policy<'_> {
    /// Plan the repair against one snapshot. The decision per authored
    /// `(objective, definition)` is "objective completed and definition not
    /// offered"; the ledger's `CLAIMED`/`EXISTING` flags are not consulted.
    /// A version-1 ledger is migrated in the same batch; a save without a
    /// ledger keeps none (the inventory is the key).
    pub fn reconcile_unlocks(
        &self,
        snapshot: &Snapshot,
        catalog: &InventoryCatalog,
        unlocks: Unlocks<'_>,
    ) -> Result<Reconcile, inventory::Error> {
        let Some(story) = unlocks.items.story() else {
            return Ok(Reconcile::Nothing);
        };
        // No objective table: nothing has completed yet.
        if !snapshot.tables.contains_key(&key("ProgressionObjective")) {
            return Ok(Reconcile::Nothing);
        }
        let ledger = if snapshot.tables.contains_key(&key(LEDGER)) {
            match self.ledger(snapshot) {
                Ok(ledger) => Some(ledger),
                Err(_) => return Ok(Reconcile::Skipped(SkipReason::LedgerMismatch)),
            }
        } else {
            None
        };
        let objectives = self.objectives(snapshot)?;
        let wanted: Vec<(u64, Guid)> = story
            .iter()
            .copied()
            .filter(|(objective, definition)| {
                objectives.get(objective).is_some_and(|s| s.1)
                    && !item_unlocks::Policy::granted(snapshot, definition)
            })
            .collect();
        if wanted.is_empty() {
            return Ok(Reconcile::Nothing);
        }
        let Some(messages) = unlocks.messages else {
            return Ok(Reconcile::Skipped(SkipReason::NoMessagePolicy));
        };
        if unlocks.capacity < 2 {
            return Ok(Reconcile::Skipped(SkipReason::NoCapacity));
        }
        let mut parts = BTreeMap::new();
        for &(_, definition) in &wanted {
            match messages.part_messages(&definition) {
                Some((id, hashes)) if !hashes.is_empty() => {
                    parts.insert(definition, (id, hashes));
                }
                _ => return Ok(Reconcile::Skipped(SkipReason::NoPartMessage { definition })),
            }
        }
        if snapshot.generation >= crate::batch_ids::GENERATION_LIMIT {
            return Err(Error::Bounds.into());
        }
        let mut proposed = snapshot.clone();
        let mut inserts = Vec::new();
        let mut dropped = Vec::new();
        let mut repaired = Vec::new();
        let mut claimed = Vec::new();
        for &(objective, _) in &wanted {
            if claimed.contains(&objective) {
                continue;
            }
            claimed.push(objective);
            let ops = unlocks
                .items
                .story_operations(&proposed, catalog, objective)?;
            let mut added = Vec::new();
            apply(&mut proposed, ops, &mut added)?;
            for record in &added {
                let Op::Insert(record) = record else {
                    continue;
                };
                let definition = record.definition.0;
                let (id, hashes) = parts.get(&definition).ok_or(Error::Config)?;
                repaired.push((objective, definition));
                // nfs_world::messages::CarPartAttachment: 0, then the
                // ItemData id big-endian.
                let id_bytes = id.to_be_bytes();
                let attachment = [0, id_bytes[0], id_bytes[1], id_bytes[2], id_bytes[3]];
                for &hash in hashes {
                    let rows = messages::dynamic::rows(
                        proposed.tables.get(&key(messages::dynamic::TABLE)),
                        unlocks.capacity,
                    )?;
                    if rows.iter().any(|r| r.hash == hash && r.data == attachment) {
                        continue;
                    }
                    // A full ring would evict an older message: keep it.
                    if rows.len() + 1 >= usize::from(unlocks.capacity) {
                        dropped.push((hash, *id));
                        continue;
                    }
                    let (ops, _) = messages::dynamic::append_owned(
                        &proposed,
                        unlocks.capacity,
                        hash,
                        &attachment,
                    )?;
                    apply(&mut proposed, ops, &mut Vec::new())?;
                }
            }
            inserts.extend(added);
        }
        if let Some(mut ledger) = ledger {
            let header = ledger.rows.get_mut(&HEADER).ok_or(Error::Config)?;
            if header.get(&FORMAT) == Some(&Value::Int(INTRO_VERSION)) {
                // Operation, before, target and action keep the receipt of the
                // last story operation, so its exact retry stays a replay.
                header.insert(FORMAT, Value::Int(VERSION));
                migrate_to_v2(&mut ledger, &objectives);
            }
            for objective in &claimed {
                ledger
                    .rows
                    .get_mut(objective)
                    .ok_or(Error::Config)?
                    .insert(CLAIMED, Value::Int(1));
            }
            proposed.tables.insert(key(LEDGER), ledger);
            // The repaired ledger must read back under the running catalog.
            self.ledger(&proposed)?;
        }
        let mut ops = inserts;
        for (table, value) in &proposed.tables {
            if snapshot.tables.get(table) != Some(value) {
                ops.push(Op::SetTable(*table, value.clone()));
            }
        }
        let batch = Batch {
            id: NAMESPACE | snapshot.generation,
            expected_generation: snapshot.generation,
            ops,
        };
        batch.validate()?;
        Ok(Reconcile::Planned(Reconciled {
            batch,
            dropped,
            repaired,
        }))
    }

    /// Apply the repair, retried on a concurrent change like the REP grants.
    /// Returns the last committed snapshot and what the repair did. Planning
    /// errors, a batch the store refuses and conflicts after four attempts are
    /// reported in the outcome; only unavailable storage is an error.
    pub fn ensure_unlocks(
        &self,
        repository: &dyn InventoryRepository,
        account: AccountId,
        catalog: &InventoryCatalog,
        unlocks: Unlocks<'_>,
        mut snapshot: Snapshot,
        now: Timestamp,
    ) -> Result<(Snapshot, Outcome), inventory::Error> {
        let mut outcome = Outcome::default();
        let mut conflicts = 0;
        // Each committed plan is followed by one more plan, which finds
        // every part offered; the bound covers a store that keeps changing.
        for _ in 0..2 * ATTEMPTS {
            let plan = match self.reconcile_unlocks(&snapshot, catalog, unlocks) {
                Ok(Reconcile::Nothing) => return Ok((snapshot, outcome)),
                Ok(Reconcile::Skipped(reason)) => {
                    outcome.skipped = Some(reason);
                    return Ok((snapshot, outcome));
                }
                Ok(Reconcile::Planned(plan)) => plan,
                Err(error) => {
                    outcome.failed = Some(error);
                    return Ok((snapshot, outcome));
                }
            };
            match repository.apply(account, &plan.batch, now) {
                Ok(_) => {
                    outcome.dropped.extend(plan.dropped);
                    outcome.repaired.extend(plan.repaired);
                }
                Err(Error::Conflict) => {
                    conflicts += 1;
                    if conflicts >= ATTEMPTS {
                        outcome.failed = Some(Error::Conflict.into());
                        return Ok((snapshot, outcome));
                    }
                }
                Err(error) if refused(error) => {
                    outcome.failed = Some(error.into());
                    return Ok((snapshot, outcome));
                }
                Err(error) => return Err(error.into()),
            }
            snapshot = repository.snapshot(account)?;
        }
        outcome.failed = Some(Error::Conflict.into());
        Ok((snapshot, outcome))
    }
}

#[cfg(test)]
mod tests;
