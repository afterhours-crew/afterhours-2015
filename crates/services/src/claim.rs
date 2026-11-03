// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Parts-inbox claims (Items operation 0x20). The host Items manager checks
//! that every claimed id is in the user's cache (`0x14407dca0`), and on the
//! backend's success (`0x144082cf0`) sets each claimed record's state to 2,
//! recursively into its defaults and children (`0x144071080`), and its owner
//! to the request's vehicle (`0x1440713f0`; sub-records keep their parent).
//! The changed records, without the vehicle, are the reply's collection.
//! Here every claimed id must exist in this account, be claimable (state 8,
//! no owner), and the owner must be one of the account's own vehicles (a
//! root `RaceVehicleItemData` in state 2); otherwise nothing changes.
//! Whether EA's backend also matched car-specific parts to the vehicle is not
//! visible; the installed content defines no such restriction to read (its
//! fitment restrictions are conflicts between installed parts, and a claimed
//! part is not installed).
use crate::inventory;
use nfs_storage::{AccountId, Batch, InventoryRepository, ItemId, Op, Snapshot, Timestamp};
use nfs_world_core::items::{self, ClaimRequest, Collection, DefinitionClass, InventoryCatalog};
use std::collections::{BTreeMap, BTreeSet};

const BATCH_NAMESPACE: u64 = crate::batch_ids::CLAIM;
/// A claim names one inbox selection, never a bulk transfer.
pub const MAX_CLAIMED: usize = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reason {
    Shape,
    Unknown,
    NotClaimable,
    Owner,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Rejected(Reason),
    Inventory(inventory::Error),
}
impl From<nfs_storage::Error> for Error {
    fn from(value: nfs_storage::Error) -> Self {
        Self::Inventory(value.into())
    }
}
impl From<inventory::Error> for Error {
    fn from(value: inventory::Error) -> Self {
        Self::Inventory(value)
    }
}

#[derive(Clone, Debug)]
pub struct Claimed {
    pub snapshot: Snapshot,
    /// The claimed records in request order, each with its nested records.
    pub items: Collection,
}

fn id(value: u64) -> Result<ItemId, Error> {
    ItemId::new(value).ok_or(Error::Rejected(Reason::Shape))
}

/// The updates that claim `ids` into `owner`, or the reason the claim is
/// refused. Pure: the caller commits them with the snapshot's generation.
pub fn prepare(
    snapshot: &Snapshot,
    catalog: &InventoryCatalog,
    request: &ClaimRequest,
) -> Result<Vec<Op>, Error> {
    if request.items.is_empty() || request.items.len() > MAX_CLAIMED {
        return Err(Error::Rejected(Reason::Shape));
    }
    let ids = request
        .items
        .iter()
        .map(|&v| id(v))
        .collect::<Result<Vec<_>, _>>()?;
    if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
        return Err(Error::Rejected(Reason::Shape));
    }
    let owner = id(request.owner).map_err(|_| Error::Rejected(Reason::Owner))?;
    let vehicle = snapshot
        .items
        .get(&owner)
        .ok_or(Error::Rejected(Reason::Owner))?;
    let class = catalog
        .definition(&vehicle.definition.0)
        .map(|d| d.class)
        .map_err(|_| Error::Rejected(Reason::Owner))?;
    if vehicle.owner.is_some()
        || vehicle.state != items::OWNED
        || class != DefinitionClass::RaceVehicleItemData
    {
        return Err(Error::Rejected(Reason::Owner));
    }
    let mut updated = BTreeMap::new();
    for item in &ids {
        let record = snapshot
            .items
            .get(item)
            .ok_or(Error::Rejected(Reason::Unknown))?;
        if record.state != items::CLAIMABLE || record.owner.is_some() {
            return Err(Error::Rejected(Reason::NotClaimable));
        }
        let mut root = record.clone();
        root.state = items::OWNED;
        root.owner = Some(owner);
        updated.insert(root.id, root);
        // Nested records become owned too and keep their parent.
        let mut pending: Vec<(ItemId, usize)> = record
            .default_items
            .iter()
            .chain(&record.sub_items)
            .map(|&child| (child, 1))
            .collect();
        while let Some((child, depth)) = pending.pop() {
            if depth > items::MAX_DEPTH || updated.len() > items::MAX_COLLECTION {
                return Err(Error::Rejected(Reason::Shape));
            }
            if updated.contains_key(&child) {
                continue;
            }
            let nested = snapshot
                .items
                .get(&child)
                .ok_or(Error::Rejected(Reason::Unknown))?;
            let mut next = nested.clone();
            next.state = items::OWNED;
            pending.extend(
                nested
                    .default_items
                    .iter()
                    .chain(&nested.sub_items)
                    .map(|&c| (c, depth + 1)),
            );
            updated.insert(next.id, next);
        }
    }
    Ok(updated.into_values().map(Op::Update).collect())
}

/// Claim with one expected-generation batch, reloading when another writer
/// moved the account first. Nothing is written when the claim is refused; a
/// repeat after the commit is refused (the records are no longer claimable).
pub fn claim(
    repository: &dyn InventoryRepository,
    account: AccountId,
    catalog: &InventoryCatalog,
    request: &ClaimRequest,
    now: Timestamp,
) -> Result<Claimed, Error> {
    let mut snapshot = repository.snapshot(account)?;
    for _ in 0..4 {
        inventory::collection(&snapshot, catalog.bindings())?;
        let ops = prepare(&snapshot, catalog, request)?;
        if snapshot.generation >= BATCH_NAMESPACE {
            return Err(nfs_storage::Error::Bounds.into());
        }
        match repository.apply(
            account,
            &Batch {
                id: BATCH_NAMESPACE | snapshot.generation,
                expected_generation: snapshot.generation,
                ops,
            },
            now,
        ) {
            Ok(applied) if !applied.replayed => {
                let snapshot = repository.snapshot(account)?;
                let all = inventory::collection(&snapshot, catalog.bindings())?;
                let items = all
                    .for_roots(request.items.clone())
                    .map_err(inventory::Error::from)?;
                return Ok(Claimed { snapshot, items });
            }
            // A replayed retry key means another commit took this
            // generation; re-check against the current state.
            Ok(_) | Err(nfs_storage::Error::Conflict) => {
                snapshot = repository.snapshot(account)?;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Err(nfs_storage::Error::Conflict.into())
}

#[cfg(test)]
mod tests;
