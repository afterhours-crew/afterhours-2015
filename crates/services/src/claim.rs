// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Parts-inbox claims. The client sends operation 0x20 with the claimable
//! item ids and the vehicle it claims them into (E1130). A claimable record
//! (state 8, no parent) becomes owned (state 2) under that vehicle, once; a
//! repeated claim of an owned record is rejected without a change. The reply
//! carries the changed records, as purchase and sell replies do.
use crate::inventory;
use nfs_storage::{AccountId, Batch, InventoryRepository, ItemId, Op, Snapshot, Timestamp};
use nfs_world_core::items::{self, ClaimRequest, Collection, InventoryCatalog};
use std::collections::BTreeSet;

const BATCH_NAMESPACE: u64 = 1 << 54;
/// A claim names the items of one inbox selection, never a bulk transfer.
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
    Storage(nfs_storage::Error),
    Inventory(inventory::Error),
}
impl From<nfs_storage::Error> for Error {
    fn from(value: nfs_storage::Error) -> Self {
        Self::Storage(value)
    }
}
impl From<inventory::Error> for Error {
    fn from(value: inventory::Error) -> Self {
        Self::Inventory(value)
    }
}

#[derive(Clone, Debug)]
pub struct Changed {
    pub snapshot: Snapshot,
    /// The claimed records with their nested references, after the change.
    pub items: Collection,
}

fn id(value: u64) -> Result<ItemId, Error> {
    ItemId::new(value).ok_or(Error::Rejected(Reason::Shape))
}

/// Claim the request's records into its vehicle with one expected-generation
/// batch, retrying a bounded number of times when another writer moved the
/// account first. Nothing is written when any record is not claimable.
pub fn claim(
    repository: &dyn InventoryRepository,
    account: AccountId,
    catalog: &InventoryCatalog,
    request: &ClaimRequest,
    now: Timestamp,
) -> Result<Changed, Error> {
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
    let owner = (request.owner != 0)
        .then(|| id(request.owner))
        .transpose()?;
    let mut snapshot = repository.snapshot(account)?;
    for _ in 0..4 {
        inventory::collection(&snapshot, catalog.bindings())?;
        if let Some(vehicle) = owner {
            let record = snapshot
                .items
                .get(&vehicle)
                .ok_or(Error::Rejected(Reason::Owner))?;
            if record.owner.is_some() || record.state != items::OWNED {
                return Err(Error::Rejected(Reason::Owner));
            }
        }
        let mut ops = Vec::with_capacity(ids.len());
        for item in &ids {
            let record = snapshot
                .items
                .get(item)
                .ok_or(Error::Rejected(Reason::Unknown))?;
            if record.state != items::CLAIMABLE || record.owner.is_some() {
                return Err(Error::Rejected(Reason::NotClaimable));
            }
            let mut updated = record.clone();
            updated.state = items::OWNED;
            updated.owner = owner;
            ops.push(Op::Update(updated));
        }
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
            Ok(_) => {
                let snapshot = repository.snapshot(account)?;
                let all = inventory::collection(&snapshot, catalog.bindings())?;
                let items = all
                    .for_roots(ids.iter().map(|i| i.get()).collect())
                    .map_err(inventory::Error::from)?;
                return Ok(Changed { snapshot, items });
            }
            Err(nfs_storage::Error::Conflict) => snapshot = repository.snapshot(account)?,
            Err(e) => return Err(e.into()),
        }
    }
    Err(nfs_storage::Error::Conflict.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfs_storage::{DefinitionGuid, ItemRecord, MemoryRepository};
    use nfs_world_core::items::{
        Definition, DefinitionClass, DefinitionFlags, Derived, OwnershipLevel,
    };

    const PART: [u8; 16] = [7; 16];
    fn catalog() -> InventoryCatalog {
        let definition = |ownership_level| Definition {
            class: DefinitionClass::CategoryUnlockControllerItemData,
            buy_price: 5,
            sell_price: 2,
            quantity: 1,
            ownership_level,
            flags: DefinitionFlags::default(),
            sub_items: vec![],
            additional_items: vec![],
            default_derived: Some(Derived::CategoryUnlockController {
                unlock_mask: 0x8000_0001,
            }),
        };
        InventoryCatalog::new(
            [
                ([1; 16], definition(OwnershipLevel::Owned)),
                (PART, definition(OwnershipLevel::Claimable)),
            ],
            vec![[1; 16]],
        )
        .unwrap()
    }
    fn account(n: u8) -> AccountId {
        AccountId::from_owned_config([n; 16]).unwrap()
    }
    /// An opened account whose initial record (id 1) is owned, plus one
    /// claimable part record (id 95) as a collectible award leaves it.
    fn prepared(repo: &dyn InventoryRepository, who: AccountId) -> Snapshot {
        let snapshot = inventory::load(repo, who, &catalog(), 1, Timestamp(1)).unwrap();
        let catalog = catalog();
        let d = catalog.definition(&PART).unwrap();
        repo.apply(
            who,
            &Batch {
                id: 5,
                expected_generation: snapshot.generation,
                ops: vec![Op::Insert(ItemRecord {
                    id: ItemId::new(95).unwrap(),
                    definition: DefinitionGuid(PART),
                    owner: None,
                    state: items::CLAIMABLE,
                    buy_price: d.buy_price,
                    sell_price: d.sell_price,
                    default_items: vec![],
                    sub_items: vec![],
                    derived: d.default_derived.as_ref().unwrap().encode().unwrap(),
                })],
            },
            Timestamp(1),
        )
        .unwrap();
        repo.snapshot(who).unwrap()
    }
    fn vehicle(snapshot: &Snapshot) -> u64 {
        snapshot
            .items
            .values()
            .find(|r| r.state == items::OWNED && r.owner.is_none())
            .unwrap()
            .id
            .get()
    }

    #[test]
    fn claims_once_into_the_vehicle_and_reports_the_changed_record() {
        let repo = MemoryRepository::default();
        let who = account(1);
        let before = prepared(&repo, who);
        let car = vehicle(&before);
        let request = ClaimRequest {
            sequence: 3,
            items: vec![95],
            owner: car,
        };
        let changed = claim(&repo, who, &catalog(), &request, Timestamp(2)).unwrap();
        assert_eq!(changed.items.roots, vec![95]);
        assert_eq!(changed.items.items[&95].state, items::OWNED);
        assert_eq!(changed.items.items[&95].owner, car);
        assert_eq!(changed.snapshot.generation, before.generation + 1);
        let record = &changed.snapshot.items[&ItemId::new(95).unwrap()];
        assert_eq!(
            (record.state, record.owner),
            (items::OWNED, ItemId::new(car))
        );
        assert_eq!(
            claim(&repo, who, &catalog(), &request, Timestamp(3)).unwrap_err(),
            Error::Rejected(Reason::NotClaimable)
        );
        assert_eq!(
            repo.snapshot(who).unwrap().generation,
            before.generation + 1,
            "a repeated claim changes nothing"
        );
    }

    #[test]
    fn rejects_unknown_records_non_vehicles_empty_duplicate_and_zero_ids() {
        let repo = MemoryRepository::default();
        let who = account(2);
        let before = prepared(&repo, who);
        let car = vehicle(&before);
        let reject = |items: Vec<u64>, owner: u64| {
            claim(
                &repo,
                who,
                &catalog(),
                &ClaimRequest {
                    sequence: 1,
                    items,
                    owner,
                },
                Timestamp(2),
            )
            .unwrap_err()
        };
        assert_eq!(reject(vec![96], car), Error::Rejected(Reason::Unknown));
        assert_eq!(
            reject(vec![car], car),
            Error::Rejected(Reason::NotClaimable)
        );
        assert_eq!(reject(vec![95], 95), Error::Rejected(Reason::Owner));
        assert_eq!(reject(vec![95], 777), Error::Rejected(Reason::Owner));
        assert_eq!(reject(vec![], car), Error::Rejected(Reason::Shape));
        assert_eq!(reject(vec![95, 95], car), Error::Rejected(Reason::Shape));
        assert_eq!(reject(vec![0], car), Error::Rejected(Reason::Shape));
        assert_eq!(repo.snapshot(who).unwrap().generation, before.generation);
    }

    #[test]
    fn a_claim_without_a_vehicle_keeps_the_record_at_the_root() {
        let repo = MemoryRepository::default();
        let who = account(3);
        prepared(&repo, who);
        let changed = claim(
            &repo,
            who,
            &catalog(),
            &ClaimRequest {
                sequence: 1,
                items: vec![95],
                owner: 0,
            },
            Timestamp(2),
        )
        .unwrap();
        assert_eq!(changed.items.items[&95].owner, 0);
        assert_eq!(changed.items.items[&95].state, items::OWNED);
    }

    #[test]
    fn accounts_are_isolated() {
        let repo = MemoryRepository::default();
        let (a, b) = (account(4), account(5));
        let before_a = prepared(&repo, a);
        let before_b = prepared(&repo, b);
        claim(
            &repo,
            a,
            &catalog(),
            &ClaimRequest {
                sequence: 1,
                items: vec![95],
                owner: vehicle(&before_a),
            },
            Timestamp(2),
        )
        .unwrap();
        let after_b = repo.snapshot(b).unwrap();
        assert_eq!(after_b.generation, before_b.generation);
        assert_eq!(
            after_b.items[&ItemId::new(95).unwrap()].state,
            items::CLAIMABLE
        );
    }
}
