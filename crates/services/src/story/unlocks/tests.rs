// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::messages::{dynamic, unlocks::Trigger};
use nfs_storage::MemoryRepository;
use nfs_world_core::items::{
    self, Definition, DefinitionClass, DefinitionFlags, Derived, OwnershipLevel,
};
use serde_json::json;

const X: [u8; 16] = [4; 16];
const Y: [u8; 16] = [5; 16];
const PART_MESSAGE: u32 = 226_242_923;

fn catalog() -> Catalog {
    Catalog::from_json(
        &json!({"version":1,"build_sha256":crate::SUPPORTED_BUILD_SHA256,
        "source":{"path":"constructed","sha256":"00".repeat(32)},"branches":[
        {"name":"intro","objectives":[{"id":21,"active":{"constant":true}}],"ints":[]},
        {"name":"main","objectives":[
            {"id":30,"active":{"completed":21}},
            {"id":40,"active":{"completed":30}},
            {"id":50,"active":{"completed":40}}
        ],"ints":[]}]}),
    )
    .unwrap()
}
fn policy(catalog: &Catalog) -> Policy<'_> {
    Policy {
        catalog,
        settings: Settings {
            consumer_beta: false,
        },
    }
}
fn items() -> InventoryCatalog {
    let part = |class| Definition {
        class,
        buy_price: 960,
        sell_price: 624,
        quantity: 1,
        ownership_level: OwnershipLevel::Claimable,
        flags: DefinitionFlags {
            requires_owner: true,
            ..Default::default()
        },
        sub_items: vec![],
        additional_items: vec![],
        default_derived: Some(Derived::Empty),
    };
    InventoryCatalog::new(
        [
            (X, part(DefinitionClass::ExhaustManifoldItemData)),
            (Y, part(DefinitionClass::IntakeManifoldItemData)),
        ],
        vec![],
    )
    .unwrap()
}
fn offers() -> item_unlocks::Policy {
    item_unlocks::Policy::new(&items(), [])
        .unwrap()
        .with_story(&items(), [(30, X), (40, Y), (50, X)])
        .unwrap()
}
fn messages() -> messages::unlocks::Policy {
    messages::unlocks::Policy::new(
        None,
        BTreeMap::from([(X, 0x401c_0c8e), (Y, 0x24e3_0274)]),
        BTreeMap::from([(
            PART_MESSAGE,
            Trigger::Part {
                include: false,
                ids: BTreeSet::new(),
            },
        )]),
    )
    .unwrap()
}
fn account(byte: u8) -> AccountId {
    AccountId::from_owned_config([byte; 16]).unwrap()
}
fn commit(repo: &dyn InventoryRepository, who: AccountId, ops: Vec<Op>) -> Snapshot {
    let before = repo.snapshot(who).unwrap();
    repo.apply(
        who,
        &Batch {
            id: 9000 + before.generation,
            expected_generation: before.generation,
            ops,
        },
        Timestamp(3),
    )
    .unwrap();
    repo.snapshot(who).unwrap()
}
/// A save that completed objectives 30 and 40 before their grants existed
/// (`CLAIMED = 0`), with two older inbox rows.
fn save(repo: &dyn InventoryRepository, who: AccountId, p: &Policy<'_>) -> Snapshot {
    repo.open(who).unwrap();
    commit(
        repo,
        who,
        vec![
            Op::SetTable(key("ProgressionObjective"), Table::default()),
            Op::SetTable(key("ProgressionStats"), Table::default()),
        ],
    );
    for (operation, objective) in [(2, 21), (3, 30), (4, 40)] {
        let before = repo.snapshot(who).unwrap();
        let Prepared::Mutation(batch) = p
            .complete(&before, before.generation, operation, objective, vec![])
            .unwrap()
        else {
            panic!()
        };
        repo.apply(who, &batch, Timestamp(2)).unwrap();
    }
    let snapshot = repo.snapshot(who).unwrap();
    let mut ops = vec![];
    let mut proposed = snapshot.clone();
    for (hash, data) in [(11, [0, 0, 0, 0, 1]), (12, [0, 0, 0, 0, 2])] {
        let (next, _) = dynamic::append_owned(&proposed, 40, hash, &data).unwrap();
        for op in &next {
            if let Op::SetTable(t, v) = op {
                proposed.tables.insert(*t, v.clone());
            }
        }
        ops = next;
    }
    commit(repo, who, ops)
}
fn unlocks<'a>(
    items: &'a item_unlocks::Policy,
    messages: &'a messages::unlocks::Policy,
    capacity: u16,
) -> Unlocks<'a> {
    Unlocks {
        items,
        messages: Some(messages),
        capacity,
    }
}
fn inbox(snapshot: &Snapshot) -> Vec<(u32, Vec<u8>, bool)> {
    dynamic::rows(snapshot.tables.get(&key(dynamic::TABLE)), 40)
        .unwrap()
        .into_iter()
        .map(|r| (r.hash, r.data, r.read))
        .collect()
}
fn offered(snapshot: &Snapshot) -> Vec<[u8; 16]> {
    snapshot
        .items
        .values()
        .filter(|i| i.owner.is_none() && i.state == items::PURCHASABLE)
        .map(|i| i.definition.0)
        .collect()
}

#[test]
fn a_two_win_save_gains_its_offers_and_rows_once() {
    let c = catalog();
    let p = policy(&c);
    let (items_policy, messages) = (offers(), messages());
    let repo = MemoryRepository::default();
    let other = save(&repo, account(2), &p);
    let before = save(&repo, account(1), &p);
    for id in [30, 40] {
        let state = p.objective(&before, id).unwrap();
        assert!(state.completed && !state.reward_claimed);
    }
    let (after, dropped) = p
        .ensure_unlocks(
            &repo,
            account(1),
            &items(),
            unlocks(&items_policy, &messages, 40),
            before.clone(),
            Timestamp(4),
        )
        .unwrap();
    assert!(dropped.is_empty());
    // Offers in objective order, official record shape.
    assert_eq!(offered(&after), [X, Y]);
    for record in after.items.values() {
        assert_eq!((record.buy_price, record.sell_price), (960, 624));
        assert!(record.derived.is_empty());
    }
    // Existing rows first, then one unread part row per new offer.
    assert_eq!(
        inbox(&after),
        [
            (11, vec![0, 0, 0, 0, 1], false),
            (12, vec![0, 0, 0, 0, 2], false),
            (PART_MESSAGE, vec![0, 0x40, 0x1c, 0x0c, 0x8e], false),
            (PART_MESSAGE, vec![0, 0x24, 0xe3, 0x02, 0x74], false),
        ]
    );
    for id in [30, 40] {
        assert!(p.objective(&after, id).unwrap().reward_claimed);
    }
    // Objective 50 is not completed: it grants when it completes.
    assert!(!p.objective(&after, 50).unwrap().reward_claimed);
    // No pending intent: login carries the offers and the rows itself.
    assert!(!after.tables.contains_key(&key(messages::unlocks::TABLE)));
    // A second login changes nothing.
    assert_eq!(
        p.reconcile_unlocks(&after, &items(), unlocks(&items_policy, &messages, 40))
            .unwrap(),
        None
    );
    assert_eq!(repo.snapshot(account(2)).unwrap(), other);
}

#[test]
fn existing_rows_reconcile_and_present_offers_or_a_full_inbox_add_nothing() {
    let c = catalog();
    let p = policy(&c);
    let (items_policy, messages) = (offers(), messages());
    let repo = MemoryRepository::default();
    let before = save(&repo, account(1), &p);
    // Objective 40 completed before the ledger (EXISTING = 1), and X is
    // already offered (here: granted and its offer kept).
    let mut ledger = before.tables[&key(LEDGER)].clone();
    let row = ledger.rows.get_mut(&40).unwrap();
    row.insert(EXISTING, Value::Int(1));
    row.insert(PLAYED, Value::Int(0));
    let mut ops = vec![Op::SetTable(key(LEDGER), ledger)];
    ops.extend(
        items_policy
            .story_operations(&before, &items(), 30)
            .unwrap(),
    );
    let before = commit(&repo, account(1), ops);
    assert!(p.objective(&before, 40).unwrap().existing);
    // A two-slot ring (capacity 3) is full: the row is dropped, not evicted.
    let plan = p
        .reconcile_unlocks(&before, &items(), unlocks(&items_policy, &messages, 3))
        .unwrap()
        .unwrap();
    assert_eq!(plan.dropped, [(PART_MESSAGE, 0x24e3_0274)]);
    repo.apply(account(1), &plan.batch, Timestamp(5)).unwrap();
    let after = repo.snapshot(account(1)).unwrap();
    // X keeps its one offer; Y is offered; both objectives are claimed.
    assert_eq!(offered(&after), [X, Y]);
    assert_eq!(inbox(&after), inbox(&before));
    for id in [30, 40] {
        assert!(p.objective(&after, id).unwrap().reward_claimed);
    }
}

#[test]
fn a_concurrent_change_is_retried_and_a_save_without_a_ledger_is_left_alone() {
    let c = catalog();
    let p = policy(&c);
    let (items_policy, messages) = (offers(), messages());
    let repo = MemoryRepository::default();
    let stale = save(&repo, account(1), &p);
    // Another writer commits first: the planned batch conflicts once.
    commit(
        &repo,
        account(1),
        vec![Op::SetTable(key("Unrelated"), Table::default())],
    );
    let (after, _) = p
        .ensure_unlocks(
            &repo,
            account(1),
            &items(),
            unlocks(&items_policy, &messages, 40),
            stale.clone(),
            Timestamp(6),
        )
        .unwrap();
    assert_eq!(after.generation, stale.generation + 2);
    assert_eq!(offered(&after), [X, Y]);
    assert!(after.tables.contains_key(&key("Unrelated")));
    let fresh = MemoryRepository::default();
    fresh.open(account(3)).unwrap();
    let empty = commit(
        &fresh,
        account(3),
        vec![Op::SetTable(key("ProgressionObjective"), Table::default())],
    );
    assert_eq!(
        p.reconcile_unlocks(&empty, &items(), unlocks(&items_policy, &messages, 40))
            .unwrap(),
        None
    );
}
