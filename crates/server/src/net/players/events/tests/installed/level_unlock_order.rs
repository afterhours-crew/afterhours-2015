// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The in-row order of a REP level's part message (`unlockmessage`) and its
//! category message, on the installed catalog (#409, lane lvrows). A level
//! crossing is planned as the server's earned-REP policy plans it: the REP
//! table, the category grants, the item grants in their authored order, then
//! the unlock notification intents; the intents' event order is the order the
//! two messages leave in one row 6.5 s later.
//!
//! OBSERVED official rows (`mgr-calls-*.txt`, `s107 m2`, the 77-bit
//! `unlockmessage` and the 37-bit category message in one row):
//! - level 3, E1026 266.791 s: `bumpers`-front category first, then the part
//!   message naming `tire7` (`00236bb051`);
//! - level 5, E1026 1,028.096 s: category first, then `nos_3_time`
//!   (`0041d61bb8`);
//! - level 8, spike-easy 862.532 s: `hanebrakeslider_0'5` (`0016b965c9`)
//!   first, then `frontfenders`;
//! - level 10, spike-easy 1,588.040 s (row 78736): the part message naming
//!   `specialcase_forcedinduction_item2_turbo_a` (`00f7575111`) first, then
//!   `rearfenders`.
//!
//! READ (installed `items/specialcase_forcedinduction_item2_turbo_a`, guid
//! `53498416`, Id `f7575111`; `unlocksparticipantlogic` CompareIntRange #66,
//! event connections #145-#152 then the category #153): the attachment names
//! the LAST of level 10's eight grants in authored order, a part object 26's
//! exclusion filter removes, as do the three parts before it.
use crate::event_logic::installed_tests::installed;
use nfs_services::messages::unlocks::{self, Pending};
use nfs_storage::{
    AccountId, Batch, InventoryRepository, MemoryRepository, Op, Snapshot, Timestamp,
    tables::{Table, Value},
};

/// The intents one level crossing adds, in the server's planning order.
fn crossing(level: u32) -> Vec<Pending> {
    let Some(mut installed) = installed() else {
        return vec![];
    };
    let thresholds: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&installed.generated.reputation_thresholds).unwrap())
            .unwrap();
    let thresholds = nfs_services::reputation::Thresholds::new(
        thresholds["thresholds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| i32::try_from(v.as_i64().unwrap()).unwrap())
            .collect(),
    )
    .unwrap();
    let notifications = crate::messages::installed(&mut installed.index)
        .unwrap()
        .unlock_policy()
        .unwrap()
        .unwrap();
    let catalog = installed.items.inventory().unwrap();
    let categories = installed.items.category_unlocks().unwrap();
    let items = installed
        .items
        .purchase_offers()
        .unwrap()
        .item_unlocks()
        .unwrap();
    let repository = MemoryRepository::default();
    let account = AccountId::from_owned_config([71; 16]).unwrap();
    nfs_services::inventory::load(&repository, account, catalog, 1, Timestamp(1)).unwrap();
    // Plan one REP change as reputation::earned::Policy::prepare does.
    let plan = |snapshot: &Snapshot, score: i32, id: u64| -> Batch {
        let rep = Op::SetTable(
            nfs_services::persistent::key("RepValuesTable"),
            Table {
                rows: [(
                    0,
                    [(nfs_services::persistent::key("RepScore"), Value::Int(score))].into(),
                )]
                .into(),
            },
        );
        let mut proposed = snapshot.clone();
        if let Op::SetTable(key, table) = &rep {
            proposed.tables.insert(*key, table.clone());
        }
        let mut ops = vec![rep];
        ops.extend(categories.operations(&proposed, catalog).unwrap());
        ops.extend(items.operations(&proposed, catalog).unwrap());
        let mut batch = Batch {
            id,
            expected_generation: snapshot.generation,
            ops,
        };
        let intents = notifications.operations(snapshot, catalog, &batch).unwrap();
        batch.ops.extend(intents);
        batch
    };
    let below = thresholds.score_for_level(level).unwrap() - 1;
    let snapshot = repository.snapshot(account).unwrap();
    let batch = plan(&snapshot, below, 801);
    repository.apply(account, &batch, Timestamp(2)).unwrap();
    let before = repository.snapshot(account).unwrap();
    let batch = plan(&before, below + 1, 802);
    repository.apply(account, &batch, Timestamp(3)).unwrap();
    let after = repository.snapshot(account).unwrap();
    let mut rows: Vec<_> = unlocks::pending(
        after
            .tables
            .get(&nfs_services::persistent::key(unlocks::TABLE)),
    )
    .unwrap()
    .into_iter()
    .filter(|p| p.signal == after.generation)
    .collect();
    rows.sort_by_key(|p| p.order);
    rows
}

/// `(part attachment, part message first)` of one crossing.
fn row(level: u32) -> Option<(u32, bool)> {
    let rows = crossing(level);
    if rows.is_empty() {
        return None;
    }
    assert_eq!(
        rows.len(),
        2,
        "level {level}: one part and one category intent"
    );
    let part = rows.iter().find_map(|p| p.part).unwrap();
    Some((part, rows[0].part.is_some()))
}

#[test]
fn level_three_sends_the_category_message_before_the_second_tire() {
    let Some(row) = row(3) else { return };
    assert_eq!(row, (0x236b_b051, false));
}

#[test]
fn level_five_sends_the_category_message_before_the_second_nitrous() {
    let Some(row) = row(5) else { return };
    assert_eq!(row, (0x41d6_1bb8, false));
}

#[test]
fn level_eight_sends_its_one_part_before_the_front_fenders() {
    let Some(row) = row(8) else { return };
    assert_eq!(row, (0x16b9_65c9, true));
}

#[test]
fn level_ten_sends_the_last_forced_induction_part_before_the_rear_fenders() {
    let Some(row) = row(10) else { return };
    assert_eq!(row, (0xf757_5111, true));
}
