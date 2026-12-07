// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::messages::{dynamic, unlocks::Trigger};
use nfs_storage::{DefinitionGuid, ItemId, ItemRecord, MemoryRepository};
use nfs_world_core::items::{
    self, Definition, DefinitionClass, DefinitionFlags, Derived, OwnershipLevel,
};
use serde_json::json;

const X: [u8; 16] = [4; 16];
const Y: [u8; 16] = [5; 16];
const CAR: [u8; 16] = [6; 16];
const PART_MESSAGE: u32 = 226_242_923;
const X_ROW: [u8; 5] = [0, 0x40, 0x1c, 0x0c, 0x8e];
const Y_ROW: [u8; 5] = [0, 0x24, 0xe3, 0x02, 0x74];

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
    let car = Definition {
        class: DefinitionClass::RaceVehicleItemData,
        buy_price: 10,
        sell_price: 5,
        quantity: 1,
        ownership_level: OwnershipLevel::Owned,
        flags: DefinitionFlags::default(),
        sub_items: vec![],
        additional_items: vec![],
        default_derived: Some(Derived::decode(items::Layout::RaceVehicle, &[0; 68]).unwrap()),
    };
    InventoryCatalog::new(
        [
            (X, part(DefinitionClass::ExhaustManifoldItemData)),
            (Y, part(DefinitionClass::IntakeManifoldItemData)),
            (CAR, car),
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
fn messages_with(include: bool, ids: &[u32]) -> messages::unlocks::Policy {
    messages::unlocks::Policy::new(
        None,
        BTreeMap::from([(X, 0x401c_0c8e), (Y, 0x24e3_0274)]),
        BTreeMap::from([(
            PART_MESSAGE,
            Trigger::Part {
                include,
                ids: ids.iter().copied().collect(),
            },
        )]),
    )
    .unwrap()
}
fn messages() -> messages::unlocks::Policy {
    messages_with(false, &[])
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
/// Objective rows only: `completed` objectives completed, the rest inactive.
fn objective_table(completed: &[u64]) -> Table {
    let mut table = Table::default();
    for id in [21, 30, 40, 50] {
        let done = completed.contains(&id);
        table.rows.insert(
            id,
            BTreeMap::from([
                (key("Active"), Value::Int(done.into())),
                (key("Completed"), Value::Int(done.into())),
            ]),
        );
    }
    table
}
/// A save written before story ledger version 2: intro rows only, header
/// receipt of the last intro operation, and objective 30 completed.
fn version_one_save(repo: &dyn InventoryRepository, who: AccountId) -> Snapshot {
    repo.open(who).unwrap();
    commit(
        repo,
        who,
        vec![Op::SetTable(key("ProgressionStats"), Table::default())],
    );
    let mut ledger = Table::default();
    ledger.rows.insert(
        HEADER,
        BTreeMap::from([
            (FORMAT, Value::Int(INTRO_VERSION)),
            (OPERATION, Value::String("7".into())),
            (BEFORE, Value::String("1".into())),
            (TARGET, Value::String("21".into())),
            (ACTION, Value::Int(1)),
        ]),
    );
    ledger.rows.insert(
        21,
        BTreeMap::from([
            (PLAYED, Value::Int(1)),
            (EDITED, Value::Int(0)),
            (CLAIMED, Value::Int(0)),
            (EXISTING, Value::Int(0)),
        ]),
    );
    commit(
        repo,
        who,
        vec![
            Op::SetTable(key("ProgressionObjective"), objective_table(&[21, 30])),
            Op::SetTable(key(LEDGER), ledger),
        ],
    )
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
fn plan(
    p: &Policy<'_>,
    snapshot: &Snapshot,
    items_policy: &item_unlocks::Policy,
    messages: &messages::unlocks::Policy,
) -> Reconcile {
    p.reconcile_unlocks(snapshot, &items(), unlocks(items_policy, messages, 40))
        .unwrap()
}
fn planned(reconcile: Reconcile) -> Reconciled {
    match reconcile {
        Reconcile::Planned(plan) => plan,
        other => panic!("{other:?}"),
    }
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
    let (after, outcome) = p
        .ensure_unlocks(
            &repo,
            account(1),
            &items(),
            unlocks(&items_policy, &messages, 40),
            before.clone(),
            Timestamp(4),
        )
        .unwrap();
    assert_eq!(
        outcome,
        Outcome {
            repaired: vec![(30, X), (40, Y)],
            ..Outcome::default()
        }
    );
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
            (PART_MESSAGE, X_ROW.to_vec(), false),
            (PART_MESSAGE, Y_ROW.to_vec(), false),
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
        plan(&p, &after, &items_policy, &messages),
        Reconcile::Nothing
    );
    assert_eq!(repo.snapshot(account(2)).unwrap(), other);
}

#[test]
fn an_offer_already_present_is_kept_and_a_full_inbox_drops_only_the_row() {
    let c = catalog();
    let p = policy(&c);
    let (items_policy, messages) = (offers(), messages());
    let repo = MemoryRepository::default();
    let before = save(&repo, account(1), &p);
    // Objective 40 completed before the ledger (EXISTING = 1), and X is
    // already offered (here: granted and its offer kept, CLAIMED still 0).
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
    let plan = planned(
        p.reconcile_unlocks(&before, &items(), unlocks(&items_policy, &messages, 3))
            .unwrap(),
    );
    assert_eq!(plan.dropped, [(PART_MESSAGE, 0x24e3_0274)]);
    assert_eq!(plan.repaired, [(40, Y)]);
    repo.apply(account(1), &plan.batch, Timestamp(5)).unwrap();
    let after = repo.snapshot(account(1)).unwrap();
    // X keeps its one offer; Y is offered; only the repaired objective is
    // marked claimed (the inventory, not the flag, decides).
    assert_eq!(offered(&after), [X, Y]);
    assert_eq!(inbox(&after), inbox(&before));
    assert!(!p.objective(&after, 30).unwrap().reward_claimed);
    assert!(p.objective(&after, 40).unwrap().reward_claimed);
}

#[test]
fn a_version_one_ledger_is_migrated_in_the_repair_batch() {
    let c = catalog();
    let p = policy(&c);
    let (items_policy, messages) = (offers(), messages());
    let repo = MemoryRepository::default();
    let before = version_one_save(&repo, account(1));
    let header = before.tables[&key(LEDGER)].rows[&HEADER].clone();
    let (after, outcome) = p
        .ensure_unlocks(
            &repo,
            account(1),
            &items(),
            unlocks(&items_policy, &messages, 40),
            before.clone(),
            Timestamp(4),
        )
        .unwrap();
    // Before this change the version-1 ledger had no row for objective 30
    // and the load failed with a configuration error.
    assert_eq!(outcome.failed, None);
    assert_eq!(outcome.repaired, [(30, X)]);
    assert_eq!(after.generation, before.generation + 1);
    assert_eq!(offered(&after), [X]);
    assert_eq!(inbox(&after), [(PART_MESSAGE, X_ROW.to_vec(), false)]);
    let ledger = &after.tables[&key(LEDGER)];
    // A row for every catalog objective; the receipt keeps its meaning.
    assert_eq!(
        ledger.rows.keys().copied().collect::<Vec<_>>(),
        [0, 21, 30, 40, 50]
    );
    let mut migrated = header.clone();
    migrated.insert(FORMAT, Value::Int(VERSION));
    assert_eq!(ledger.rows[&HEADER], migrated);
    assert!(p.ledger_matches(&after));
    let state = p.objective(&after, 30).unwrap();
    assert!(state.existing && state.reward_claimed && !state.played);
    assert_eq!(ledger.rows[&21][&PLAYED], Value::Int(1));
    assert_eq!(
        plan(&p, &after, &items_policy, &messages),
        Reconcile::Nothing
    );
}

#[test]
fn a_save_without_a_ledger_gains_its_offer_and_keeps_no_ledger() {
    let c = catalog();
    let p = policy(&c);
    let (items_policy, messages) = (offers(), messages());
    let repo = MemoryRepository::default();
    repo.open(account(3)).unwrap();
    let empty = commit(
        &repo,
        account(3),
        vec![Op::SetTable(
            key("ProgressionObjective"),
            objective_table(&[]),
        )],
    );
    // Nothing completed: nothing to repair.
    assert_eq!(
        plan(&p, &empty, &items_policy, &messages),
        Reconcile::Nothing
    );
    let before = commit(
        &repo,
        account(3),
        vec![Op::SetTable(
            key("ProgressionObjective"),
            objective_table(&[21, 30]),
        )],
    );
    let plan_ = planned(plan(&p, &before, &items_policy, &messages));
    assert!(plan_.batch.ops.iter().all(|op| !matches!(
        op,
        Op::SetTable(table, _) if *table == key(LEDGER)
    )));
    repo.apply(account(3), &plan_.batch, Timestamp(5)).unwrap();
    let after = repo.snapshot(account(3)).unwrap();
    assert_eq!(offered(&after), [X]);
    assert_eq!(inbox(&after), [(PART_MESSAGE, X_ROW.to_vec(), false)]);
    assert!(!after.tables.contains_key(&key(LEDGER)));
    assert_eq!(
        plan(&p, &after, &items_policy, &messages),
        Reconcile::Nothing
    );
}

#[test]
fn a_claimed_flag_without_an_offer_is_repaired_and_an_offer_is_not_doubled() {
    let c = catalog();
    let p = policy(&c);
    let (items_policy, messages) = (offers(), messages());
    let repo = MemoryRepository::default();
    let before = save(&repo, account(1), &p);
    // Older builds wrote CLAIMED = 1 without any offer.
    let mut ledger = before.tables[&key(LEDGER)].clone();
    for id in [30, 40] {
        ledger
            .rows
            .get_mut(&id)
            .unwrap()
            .insert(CLAIMED, Value::Int(1));
    }
    let before = commit(&repo, account(1), vec![Op::SetTable(key(LEDGER), ledger)]);
    assert!(p.objective(&before, 30).unwrap().reward_claimed);
    let plan_ = planned(plan(&p, &before, &items_policy, &messages));
    assert_eq!(plan_.repaired, [(30, X), (40, Y)]);
    repo.apply(account(1), &plan_.batch, Timestamp(5)).unwrap();
    let after = repo.snapshot(account(1)).unwrap();
    assert_eq!(offered(&after), [X, Y]);
    assert_eq!(inbox(&after).len(), 4);
    assert_eq!(
        plan(&p, &after, &items_policy, &messages),
        Reconcile::Nothing
    );
}

#[test]
fn an_installed_part_of_the_same_definition_does_not_count_as_offered() {
    let c = catalog();
    let p = policy(&c);
    let (items_policy, messages) = (offers(), messages());
    let repo = MemoryRepository::default();
    save(&repo, account(1), &p);
    let id = |n| ItemId::new(n).unwrap();
    let record = |n, definition, owner: Option<ItemId>, derived: Vec<u8>| ItemRecord {
        id: id(n),
        definition: DefinitionGuid(definition),
        owner,
        state: items::OWNED,
        buy_price: 10,
        sell_price: 5,
        default_items: vec![],
        sub_items: vec![],
        derived,
    };
    // The starter car owns an installed exhaust manifold of definition X.
    let car_bytes = Derived::decode(items::Layout::RaceVehicle, &[0; 68])
        .unwrap()
        .encode()
        .unwrap();
    let mut car = record(7, CAR, None, car_bytes);
    car.sub_items.push(id(8));
    let before = commit(
        &repo,
        account(1),
        vec![
            Op::Insert(car),
            Op::Insert(record(8, X, Some(id(7)), vec![])),
        ],
    );
    let plan_ = planned(plan(&p, &before, &items_policy, &messages));
    assert_eq!(plan_.repaired, [(30, X), (40, Y)]);
    repo.apply(account(1), &plan_.batch, Timestamp(5)).unwrap();
    assert_eq!(offered(&repo.snapshot(account(1)).unwrap()), [X, Y]);
}

#[test]
fn without_a_message_policy_or_an_inbox_nothing_is_committed() {
    let c = catalog();
    let p = policy(&c);
    let (items_policy, messages) = (offers(), messages());
    let repo = MemoryRepository::default();
    let before = save(&repo, account(1), &p);
    let none = Unlocks {
        items: &items_policy,
        messages: None,
        capacity: 40,
    };
    // Before this change the offers were committed without their rows.
    assert_eq!(
        p.reconcile_unlocks(&before, &items(), none).unwrap(),
        Reconcile::Skipped(SkipReason::NoMessagePolicy)
    );
    let (unchanged, outcome) = p
        .ensure_unlocks(
            &repo,
            account(1),
            &items(),
            none,
            before.clone(),
            Timestamp(4),
        )
        .unwrap();
    assert_eq!(outcome.skipped, Some(SkipReason::NoMessagePolicy));
    assert_eq!(unchanged, before);
    assert_eq!(repo.snapshot(account(1)).unwrap(), before);
    for capacity in [0, 1] {
        assert_eq!(
            p.reconcile_unlocks(
                &before,
                &items(),
                unlocks(&items_policy, &messages, capacity)
            )
            .unwrap(),
            Reconcile::Skipped(SkipReason::NoCapacity)
        );
    }
    // With the policy configured the next load repairs once.
    let (after, outcome) = p
        .ensure_unlocks(
            &repo,
            account(1),
            &items(),
            unlocks(&items_policy, &messages, 40),
            before,
            Timestamp(5),
        )
        .unwrap();
    assert_eq!(outcome.repaired.len(), 2);
    assert_eq!(offered(&after), [X, Y]);
    assert_eq!(inbox(&after).len(), 4);
}

#[test]
fn a_part_without_a_message_or_a_foreign_ledger_refuses_the_whole_plan() {
    let c = catalog();
    let p = policy(&c);
    let items_policy = offers();
    let repo = MemoryRepository::default();
    let before = save(&repo, account(1), &p);
    // The Part rule names only Y: X would be offered without a message.
    let only_y = messages_with(true, &[0x24e3_0274]);
    assert_eq!(
        plan(&p, &before, &items_policy, &only_y),
        Reconcile::Skipped(SkipReason::NoPartMessage { definition: X })
    );
    // A ledger with a row the running catalog does not know.
    let mut ledger = before.tables[&key(LEDGER)].clone();
    ledger.rows.insert(99, ledger.rows[&30].clone());
    let foreign = commit(&repo, account(1), vec![Op::SetTable(key(LEDGER), ledger)]);
    assert!(!p.ledger_matches(&foreign));
    assert_eq!(
        plan(&p, &foreign, &items_policy, &messages()),
        Reconcile::Skipped(SkipReason::LedgerMismatch)
    );
    assert_eq!(repo.snapshot(account(1)).unwrap(), foreign);
}

#[test]
fn a_concurrent_change_is_retried_and_planning_errors_never_fail_the_load() {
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
    let (after, outcome) = p
        .ensure_unlocks(
            &repo,
            account(1),
            &items(),
            unlocks(&items_policy, &messages, 40),
            stale.clone(),
            Timestamp(6),
        )
        .unwrap();
    assert_eq!(outcome.failed, None);
    assert_eq!(after.generation, stale.generation + 2);
    assert_eq!(offered(&after), [X, Y]);
    assert!(after.tables.contains_key(&key("Unrelated")));
    // A malformed objective row is a planning error: reported, and the
    // inventory load still answers with the committed snapshot.
    let fresh = MemoryRepository::default();
    fresh.open(account(3)).unwrap();
    let mut broken = objective_table(&[21, 30]);
    broken.rows.get_mut(&30).unwrap().remove(&key("Completed"));
    commit(
        &fresh,
        account(3),
        vec![Op::SetTable(key("ProgressionObjective"), broken)],
    );
    let mut outcome = Outcome::default();
    let reply = inventory::answer_load_with_unlocks(
        &items::Request {
            sequence: 3,
            operation: items::LOAD_INVENTORY,
        }
        .encode(),
        &fresh,
        account(3),
        &items(),
        1,
        Timestamp(7),
        None,
        None,
        None,
        Some(AtLoad {
            story: &p,
            unlocks: unlocks(&items_policy, &messages, 40),
            outcome: &mut outcome,
        }),
    )
    .unwrap()
    .unwrap();
    assert_eq!(outcome.failed, Some(inventory::Error::Store(Error::Config)));
    assert_eq!(
        reply.generation,
        fresh.snapshot(account(3)).unwrap().generation
    );
}

#[test]
fn a_two_win_load_reply_carries_each_part_offer_exactly_once() {
    let c = catalog();
    let p = policy(&c);
    let (items_policy, messages) = (offers(), messages());
    let repo = MemoryRepository::default();
    save(&repo, account(1), &p);
    let load = |sequence: u32| {
        let mut outcome = Outcome::default();
        let reply = inventory::answer_load_with_unlocks(
            &items::Request {
                sequence,
                operation: items::LOAD_INVENTORY,
            }
            .encode(),
            &repo,
            account(1),
            &items(),
            1,
            Timestamp(8),
            None,
            None,
            None,
            Some(AtLoad {
                story: &p,
                unlocks: unlocks(&items_policy, &messages, 40),
                outcome: &mut outcome,
            }),
        )
        .unwrap()
        .unwrap();
        let collection = items::Envelope::decode(&reply.bytes)
            .unwrap()
            .collection(items().bindings())
            .unwrap();
        let offers: Vec<_> = collection
            .items
            .values()
            .filter(|i| i.owner == 0 && i.state == items::PURCHASABLE)
            .map(|i| i.definition)
            .collect();
        (reply.generation, offers, outcome)
    };
    let (generation, offers, outcome) = load(1);
    assert_eq!(offers, [X, Y]);
    assert_eq!(outcome.repaired, [(30, X), (40, Y)]);
    let (again, offers, outcome) = load(2);
    assert_eq!(again, generation);
    assert_eq!(offers, [X, Y]);
    assert_eq!(outcome, Outcome::default());
}

// Spec: STY-RWD-001
#[test]
fn executes_sty_rwd_001() {
    crate::feature_steps::example(
        include_str!("../../../../../specs/story/reward-parts.feature"),
        "STY-RWD-001",
        &[
            "Given the driver has completed two objectives that unlock shop parts but both offers are missing from the save",
            "When the server restores the career",
            "Then each earned part is available in the shop with one saved unread notification",
            "Then restoring the career again adds no offer or notification and the other driver’s account stays unchanged",
        ],
        a_two_win_save_gains_its_offers_and_rows_once,
    );
}
