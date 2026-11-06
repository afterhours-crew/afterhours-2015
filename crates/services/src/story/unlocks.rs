// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Login repair of story offers (E1288 story rewards). Story objectives that
//! completed before their grant was modelled carry `CLAIMED = 0` in the
//! ledger (or `EXISTING = 1`, completed before the ledger). At inventory load
//! such an objective receives its missing offers, one unread `unlockmessage`
//! row per newly offered part and `CLAIMED = 1`, in one batch. No pending
//! intent and no Items notification: officially story offers arrive in the
//! login inventory and their rows in the phone restore (E1026 flow 9 has no
//! small Items file before 218 s; E1285 restores story rows like REP rows).
use super::*;
use crate::{inventory, item_unlocks, messages};
use nfs_storage::{AccountId, InventoryRepository, Timestamp};
use nfs_world_core::items::InventoryCatalog;

const LEDGER: &str = "AfterhoursStory";
const NAMESPACE: u64 = crate::batch_ids::STORY_UNLOCK_RECONCILE;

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

/// The repair as the inventory load runs it; `dropped` collects the part
/// messages a full inbox could not take, for the caller to report.
pub struct AtLoad<'a> {
    pub story: &'a Policy<'a>,
    pub unlocks: Unlocks<'a>,
    pub dropped: &'a mut Vec<Dropped>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reconciled {
    pub batch: Batch,
    pub dropped: Vec<Dropped>,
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

impl Policy<'_> {
    /// Plan the repair against one snapshot; `None` when nothing is missing.
    /// Without a ledger there is no claim to record; such an account has never
    /// completed a story objective through this server and is left alone.
    pub fn reconcile_unlocks(
        &self,
        snapshot: &Snapshot,
        catalog: &InventoryCatalog,
        unlocks: Unlocks<'_>,
    ) -> Result<Option<Reconciled>, inventory::Error> {
        let Some(story) = unlocks.items.story() else {
            return Ok(None);
        };
        if !snapshot.tables.contains_key(&key(LEDGER)) {
            return Ok(None);
        }
        let mut ledger = self.ledger(snapshot)?;
        let objectives = self.objectives(snapshot)?;
        let mut proposed = snapshot.clone();
        let mut inserts = Vec::new();
        let mut dropped = Vec::new();
        let mut claimed = false;
        let mut seen = BTreeSet::new();
        for &(objective, _) in story {
            if !seen.insert(objective) || !objectives.get(&objective).is_some_and(|s| s.1) {
                continue;
            }
            let state = self.objective(snapshot, objective)?;
            if state.reward_claimed {
                continue;
            }
            let ops = unlocks
                .items
                .story_operations(&proposed, catalog, objective)?;
            let mut added = Vec::new();
            apply(&mut proposed, ops, &mut added)?;
            for record in &added {
                let Op::Insert(record) = record else {
                    continue;
                };
                let Some((id, hashes)) = unlocks
                    .messages
                    .and_then(|m| m.part_messages(&record.definition.0))
                else {
                    continue;
                };
                // nfs_world::messages::CarPartAttachment: 0, then the
                // ItemData id big-endian.
                let id_bytes = id.to_be_bytes();
                let attachment = [0, id_bytes[0], id_bytes[1], id_bytes[2], id_bytes[3]];
                for hash in hashes {
                    let rows = messages::dynamic::rows(
                        proposed.tables.get(&key(messages::dynamic::TABLE)),
                        unlocks.capacity,
                    )?;
                    if rows.iter().any(|r| r.hash == hash && r.data == attachment) {
                        continue;
                    }
                    // A full ring would evict an older message: keep it.
                    if rows.len() + 1 >= usize::from(unlocks.capacity) {
                        dropped.push((hash, id));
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
            ledger
                .rows
                .get_mut(&objective)
                .ok_or(Error::Config)?
                .insert(CLAIMED, Value::Int(1));
            claimed = true;
        }
        if !claimed {
            return Ok(None);
        }
        if snapshot.generation >= crate::batch_ids::GENERATION_LIMIT {
            return Err(Error::Bounds.into());
        }
        let mut ops = inserts;
        for (table, value) in &proposed.tables {
            if snapshot.tables.get(table) != Some(value) {
                ops.push(Op::SetTable(*table, value.clone()));
            }
        }
        ops.push(Op::SetTable(key(LEDGER), ledger));
        let batch = Batch {
            id: NAMESPACE | snapshot.generation,
            expected_generation: snapshot.generation,
            ops,
        };
        batch.validate()?;
        Ok(Some(Reconciled { batch, dropped }))
    }

    /// Apply the repair, retried on a concurrent change like the REP grants.
    /// Returns the final snapshot and the part messages the ring dropped.
    #[allow(clippy::too_many_arguments)]
    pub fn ensure_unlocks(
        &self,
        repository: &dyn InventoryRepository,
        account: AccountId,
        catalog: &InventoryCatalog,
        unlocks: Unlocks<'_>,
        mut snapshot: Snapshot,
        now: Timestamp,
    ) -> Result<(Snapshot, Vec<Dropped>), inventory::Error> {
        let mut dropped = Vec::new();
        for _ in 0..4 {
            let Some(plan) = self.reconcile_unlocks(&snapshot, catalog, unlocks)? else {
                return Ok((snapshot, dropped));
            };
            match repository.apply(account, &plan.batch, now) {
                Ok(_) => dropped = plan.dropped,
                Err(Error::Conflict) => {}
                Err(e) => return Err(e.into()),
            }
            snapshot = repository.snapshot(account)?;
        }
        Err(Error::Conflict.into())
    }
}

#[cfg(test)]
mod tests;
