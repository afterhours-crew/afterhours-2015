// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_storage::{DefinitionGuid, ItemRecord, MemoryRepository};
use nfs_world_core::items::{Definition, DefinitionFlags, Derived, Layout, OwnershipLevel};

const CAR: [u8; 16] = [1; 16];
const PART: [u8; 16] = [7; 16];

fn catalog() -> InventoryCatalog {
    let part = Definition {
        class: DefinitionClass::CategoryUnlockControllerItemData,
        buy_price: 5,
        sell_price: 2,
        quantity: 1,
        ownership_level: OwnershipLevel::Claimable,
        flags: DefinitionFlags::default(),
        sub_items: vec![],
        additional_items: vec![],
        default_derived: Some(Derived::CategoryUnlockController { unlock_mask: 1 }),
    };
    let car = Definition {
        class: DefinitionClass::RaceVehicleItemData,
        buy_price: 100,
        sell_price: 50,
        quantity: 1,
        ownership_level: OwnershipLevel::Owned,
        flags: DefinitionFlags::default(),
        sub_items: vec![],
        additional_items: vec![],
        default_derived: Some(Derived::decode(Layout::RaceVehicle, &[0; 68]).unwrap()),
    };
    InventoryCatalog::new([(CAR, car), (PART, part)], vec![CAR]).unwrap()
}
fn account(n: u8) -> AccountId {
    AccountId::from_owned_config([n; 16]).unwrap()
}
fn part(id: u64, owner: Option<u64>, state: u8, sub_items: Vec<u64>) -> ItemRecord {
    let d = catalog().definition(&PART).unwrap().clone();
    ItemRecord {
        id: ItemId::new(id).unwrap(),
        definition: DefinitionGuid(PART),
        owner: owner.and_then(ItemId::new),
        state,
        buy_price: d.buy_price,
        sell_price: d.sell_price,
        default_items: vec![],
        sub_items: sub_items.into_iter().filter_map(ItemId::new).collect(),
        derived: d.default_derived.unwrap().encode().unwrap(),
    }
}
/// The initial car (id 1), a claimable part (95), an owned spare (96) and a
/// claimable part with a nested claimable record (97 → 98).
fn prepared(repo: &dyn InventoryRepository, who: AccountId) -> Snapshot {
    let snapshot = inventory::load(repo, who, &catalog(), 1, Timestamp(1)).unwrap();
    repo.apply(
        who,
        &Batch {
            id: 5,
            expected_generation: snapshot.generation,
            ops: vec![
                Op::Insert(part(95, None, items::CLAIMABLE, vec![])),
                Op::Insert(part(96, None, items::OWNED, vec![])),
                Op::Insert(part(97, None, items::CLAIMABLE, vec![98])),
                Op::Insert(part(98, Some(97), items::CLAIMABLE, vec![])),
            ],
        },
        Timestamp(2),
    )
    .unwrap();
    repo.snapshot(who).unwrap()
}
fn request(items: Vec<u64>, owner: u64) -> ClaimRequest {
    ClaimRequest {
        sequence: 3,
        items,
        owner,
    }
}

#[test]
fn a_claim_owns_the_parts_on_the_vehicle_once_and_replies_with_them_alone() {
    let repo = MemoryRepository::default();
    let who = account(1);
    let before = prepared(&repo, who);
    let car = 1;
    assert_eq!(before.items[&ItemId::new(car).unwrap()].definition.0, CAR);
    let claimed = claim(
        &repo,
        who,
        &catalog(),
        &request(vec![97, 95], car),
        Timestamp(3),
    )
    .unwrap();
    assert_eq!(claimed.items.roots, [97, 95], "request order");
    assert!(!claimed.items.items.contains_key(&car), "no vehicle record");
    for (id, owner) in [(95, car), (97, car), (98, 97)] {
        let record = &claimed.items.items[&id];
        assert_eq!((record.state, record.owner), (items::OWNED, owner), "{id}");
    }
    let after = repo.snapshot(who).unwrap();
    assert_eq!(after.generation, before.generation + 1);
    assert_eq!(
        after.items[&ItemId::new(96).unwrap()],
        before.items[&ItemId::new(96).unwrap()]
    );
    // A repeat after the commit is refused and changes nothing.
    assert_eq!(
        claim(
            &repo,
            who,
            &catalog(),
            &request(vec![95], car),
            Timestamp(4)
        )
        .unwrap_err(),
        Error::Rejected(Reason::NotClaimable)
    );
    assert_eq!(repo.snapshot(who).unwrap(), after);
}

#[test]
fn unknown_owned_duplicate_or_misowned_claims_change_nothing() {
    let repo = MemoryRepository::default();
    let who = account(2);
    let before = prepared(&repo, who);
    let catalog = catalog();
    for (request, reason) in [
        (request(vec![], 1), Reason::Shape),
        (request(vec![95, 95], 1), Reason::Shape),
        (request(vec![0], 1), Reason::Shape),
        (request(vec![95], 0), Reason::Owner),
        (request(vec![95], 96), Reason::Owner),
        (request(vec![95], 999), Reason::Owner),
        (request(vec![999], 1), Reason::Unknown),
        (request(vec![96], 1), Reason::NotClaimable),
        (request(vec![98], 1), Reason::NotClaimable),
        (request(vec![95, 96], 1), Reason::NotClaimable),
    ] {
        assert_eq!(
            claim(&repo, who, &catalog, &request, Timestamp(3)).unwrap_err(),
            Error::Rejected(reason),
            "{request:?}"
        );
    }
    let too_many = request((1..=MAX_CLAIMED as u64 + 1).collect(), 1);
    assert!(claim(&repo, who, &catalog, &too_many, Timestamp(3)).is_err());
    assert_eq!(repo.snapshot(who).unwrap(), before);
    // Another account's ids are unknown here.
    let other = account(3);
    inventory::load(&repo, other, &catalog, 1, Timestamp(1)).unwrap();
    assert_eq!(
        claim(&repo, other, &catalog, &request(vec![95], 1), Timestamp(3)).unwrap_err(),
        Error::Rejected(Reason::Unknown)
    );
}

/// The claim survives a restart of a SQLite save.
#[test]
fn a_committed_claim_is_durable_on_sqlite() {
    let root = std::env::temp_dir().join(format!(
        "afterhours-claim-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let who = account(4);
    {
        let repo = nfs_storage::SqliteRepository::open_owned_directory(&root).unwrap();
        prepared(&repo, who);
        claim(&repo, who, &catalog(), &request(vec![95], 1), Timestamp(3)).unwrap();
    }
    let reopened = nfs_storage::SqliteRepository::open_owned_directory(&root).unwrap();
    let record = &reopened.snapshot(who).unwrap().items[&ItemId::new(95).unwrap()];
    assert_eq!((record.state, record.owner), (items::OWNED, ItemId::new(1)));
    drop(reopened);
    let _ = std::fs::remove_dir_all(root);
}
