// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Collected world spots in the game's `CollectiblesTable` (E1129): one row
//! per collected spot, row key = `CollectibleID`, the lower-cased djb2-xor of
//! the spot id, and the single `Collected` column = 1, the shape of every
//! official collectible record. A collected spot is never written twice and a
//! row is never removed; the menu projection (`awards`) reads the same rows.
use crate::persistent::key;
use nfs_storage::{
    Batch, Error, Op, Snapshot,
    tables::{Table, Value},
};
use std::collections::BTreeSet;

pub const TABLE: &str = "CollectiblesTable";
const COLUMN: &str = "Collected";
const NAMESPACE: u64 = crate::batch_ids::COLLECTIBLES;
/// The installed roster lists 145 collectibles; leave room, stay bounded.
pub const MAX_ROWS: usize = 512;

/// The collected keys. A row with `Collected` 0 is an authored default and
/// not collected; any other shape is refused.
pub fn collected(table: Option<&Table>) -> Result<BTreeSet<u32>, Error> {
    let Some(table) = table else {
        return Ok(BTreeSet::new());
    };
    if table.rows.len() > MAX_ROWS {
        return Err(Error::Bounds);
    }
    let mut out = BTreeSet::new();
    for (&row, cells) in &table.rows {
        let id = u32::try_from(row).map_err(|_| Error::Invalid)?;
        match (cells.len(), cells.get(&key(COLUMN))) {
            (1, Some(Value::Int(1))) => {
                out.insert(id);
            }
            (1, Some(Value::Int(0))) => {}
            _ => return Err(Error::Invalid),
        }
    }
    Ok(out)
}

/// Prepare the write that marks `spot` collected, or `None` when it already
/// is (a repeated visit or a replayed request). The caller applies it with
/// the snapshot's generation and reloads before reporting the result, so a
/// concurrent session's commit is never overwritten.
pub fn mark(snapshot: &Snapshot, spot: u32) -> Result<Option<Batch>, Error> {
    let table = snapshot.tables.get(&key(TABLE));
    let existing = collected(table)?;
    if existing.contains(&spot) {
        return Ok(None);
    }
    let mut next = table.cloned().unwrap_or_default();
    if next.rows.len() >= MAX_ROWS && !next.rows.contains_key(&u64::from(spot)) {
        return Err(Error::Bounds);
    }
    if snapshot.generation >= NAMESPACE {
        return Err(Error::Conflict);
    }
    next.rows
        .insert(u64::from(spot), [(key(COLUMN), Value::Int(1))].into());
    let batch = Batch {
        id: NAMESPACE | snapshot.generation,
        expected_generation: snapshot.generation,
        ops: vec![Op::SetTable(key(TABLE), next)],
    };
    batch.validate()?;
    Ok(Some(batch))
}

/// What a completed spot gives besides its row: a donor car's part and
/// phone message.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Reward {
    /// Definition of the part the donor's award creates.
    pub item: Option<[u8; 16]>,
    /// HashId of the message appended to the underground manager's table.
    pub message: Option<u32>,
}

/// Prepare the one transaction that completes `spot`: its row, and for a
/// donor car the awarded part and the message. `None` when the spot is
/// already collected (its reward came with that commit).
///
/// The part is created as the award transaction creates it: state 8
/// (claimable, the parts inbox), no owner, the definition's prices and
/// default derived data. The award's item state is `RequiresOwner ? 8 : 2`
/// (award region `0x1446be360`) and every donor part requires an owner. The
/// message joins `UgStaticMessages` at the next underground number: the
/// donor senders use the underground manager.
pub fn collect(
    snapshot: &Snapshot,
    catalog: &nfs_world_core::items::InventoryCatalog,
    spot: u32,
    reward: Reward,
) -> Result<Option<Batch>, crate::inventory::Error> {
    let Some(mut batch) = mark(snapshot, spot)? else {
        return Ok(None);
    };
    if let Some(definition) = reward.item {
        let d = catalog.definition(&definition)?;
        let (first, allocation) = crate::purchase::reserve_ids(snapshot, 1)?;
        batch.ops.push(allocation);
        batch.ops.push(Op::Insert(nfs_storage::ItemRecord {
            id: nfs_storage::ItemId::new(first).ok_or(Error::Bounds)?,
            definition: nfs_storage::DefinitionGuid(definition),
            owner: None,
            state: nfs_world_core::items::CLAIMABLE,
            buy_price: d.buy_price,
            sell_price: d.sell_price,
            default_items: vec![],
            sub_items: vec![],
            derived: d.default_derived.as_ref().ok_or(Error::Config)?.encode()?,
        }));
    }
    if let Some(hash) = reward.message
        && let Some(message) =
            crate::messages::append(snapshot, crate::messages::UNDERGROUND, hash)?
    {
        batch.ops.extend(message.ops);
    }
    batch.ops.extend(record(snapshot, spot)?);
    batch.validate()?;
    Ok(Some(batch))
}

/// The menu record of a collected spot (E1285: every official `COLE` row has
/// `RECN` = the decimal key and `TIME` 0; its `SCID` is the spot's committed
/// snapshot). An account without the owned awards document has no records to
/// add; a partial or malformed one is refused.
fn record(snapshot: &Snapshot, spot: u32) -> Result<Vec<Op>, crate::inventory::Error> {
    if !snapshot.tables.contains_key(&key("AfterhoursAwardsMeta")) {
        return Ok(vec![]);
    }
    let mut state = crate::awards::State::load(snapshot).map_err(|_| nfs_storage::Error::Config)?;
    if state.collectibles.contains_key(&spot) {
        return Ok(vec![]);
    }
    state.collectibles.insert(
        spot,
        crate::awards::Record {
            name: spot.to_string(),
            screenshot: 0,
            modified: 0,
        },
    );
    Ok(state.operations().map_err(|_| nfs_storage::Error::Bounds)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfs_storage::{AccountId, InventoryRepository, MemoryRepository, Timestamp};

    fn snapshot(rows: &[(u64, i32)]) -> Snapshot {
        let mut table = Table::default();
        for &(row, value) in rows {
            table
                .rows
                .insert(row, [(key(COLUMN), Value::Int(value))].into());
        }
        Snapshot {
            generation: 4,
            updated_at: Default::default(),
            items: Default::default(),
            garage: None,
            tables: [(key(TABLE), table)].into(),
        }
    }

    #[test]
    fn marking_writes_one_collected_row_once_and_keeps_other_rows() {
        let batch = mark(&snapshot(&[(9, 0)]), 3_037_363_980).unwrap().unwrap();
        assert_eq!(batch.id, NAMESPACE | 4);
        assert_eq!(batch.expected_generation, 4);
        let [Op::SetTable(table, next)] = batch.ops.as_slice() else {
            panic!("one table write");
        };
        assert_eq!(*table, key(TABLE));
        assert_eq!(next.rows.len(), 2);
        assert_eq!(
            collected(Some(next)).unwrap(),
            BTreeSet::from([3_037_363_980])
        );
        // A default row becomes collected; a collected one is left alone.
        assert!(mark(&snapshot(&[(9, 0)]), 9).unwrap().is_some());
        assert!(mark(&snapshot(&[(9, 1)]), 9).unwrap().is_none());
    }

    #[test]
    fn malformed_rows_and_bounds_are_refused() {
        for rows in [vec![(1, 2)], vec![(u64::from(u32::MAX) + 1, 1)]] {
            assert!(collected(snapshot(&rows).tables.get(&key(TABLE))).is_err());
        }
        let mut wide = snapshot(&[]);
        wide.tables.get_mut(&key(TABLE)).unwrap().rows.insert(
            1,
            [(key(COLUMN), Value::Int(1)), (key("Other"), Value::Int(1))].into(),
        );
        assert!(collected(wide.tables.get(&key(TABLE))).is_err());
        let full: Vec<_> = (0..MAX_ROWS as u64).map(|r| (r, 1)).collect();
        assert!(mark(&snapshot(&full), 99_999).is_err());
        let late = Snapshot {
            generation: NAMESPACE,
            ..snapshot(&[])
        };
        assert!(mark(&late, 1).is_err());
    }

    fn part_catalog() -> nfs_world_core::items::InventoryCatalog {
        use nfs_world_core::items::{
            Definition, DefinitionClass, DefinitionFlags, Derived, OwnershipLevel,
        };
        nfs_world_core::items::InventoryCatalog::new(
            [(
                [7; 16],
                Definition {
                    class: DefinitionClass::CategoryUnlockControllerItemData,
                    buy_price: 5,
                    sell_price: 2,
                    quantity: 1,
                    ownership_level: OwnershipLevel::Claimable,
                    flags: DefinitionFlags::default(),
                    sub_items: vec![],
                    additional_items: vec![],
                    default_derived: Some(Derived::CategoryUnlockController { unlock_mask: 1 }),
                },
            )],
            vec![],
        )
        .unwrap()
    }

    /// A donor car's row, claimable part and underground message commit in
    /// one batch; a collected spot gives nothing again.
    // Spec: ITM-CLM-001 (partly: the donor reward enters claimable inventory without rendering the clutch in the game)
    #[test]
    fn a_donor_completion_writes_row_part_and_message_together_once() {
        let catalog = part_catalog();
        let reward = Reward {
            item: Some([7; 16]),
            message: Some(586_581_457),
        };
        let empty = snapshot(&[]);
        let batch = collect(&empty, &catalog, 99, reward).unwrap().unwrap();
        assert_eq!(batch.id, NAMESPACE | empty.generation);
        let inserted: Vec<_> = batch
            .ops
            .iter()
            .filter_map(|op| match op {
                Op::Insert(r) => Some(r),
                _ => None,
            })
            .collect();
        let [part] = inserted.as_slice() else {
            panic!("one part")
        };
        assert_eq!(part.definition.0, [7; 16]);
        assert_eq!(part.state, nfs_world_core::items::CLAIMABLE);
        assert_eq!(part.owner, None);
        assert_eq!((part.buy_price, part.sell_price), (5, 2));
        let messages = batch
            .ops
            .iter()
            .find_map(|op| match op {
                Op::SetTable(t, table) if *t == key(crate::messages::UNDERGROUND) => Some(table),
                _ => None,
            })
            .unwrap();
        let mut tables = empty.tables.clone();
        tables.insert(key(crate::messages::UNDERGROUND), messages.clone());
        let rows = crate::messages::rows(&tables, crate::messages::UNDERGROUND).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].index, rows[0].hash, rows[0].read),
            (0, 586_581_457, false)
        );
        assert!(batch.ops.iter().any(
            |op| matches!(op, Op::SetTable(t, next) if *t == key(TABLE) && collected(Some(next)).unwrap().contains(&99))
        ));
        assert!(
            collect(&snapshot(&[(99, 1)]), &catalog, 99, reward)
                .unwrap()
                .is_none()
        );
        // An unknown definition fails the whole completion.
        let unknown = Reward {
            item: Some([9; 16]),
            message: None,
        };
        assert!(collect(&empty, &catalog, 99, unknown).is_err());
        // Without a reward only the row is written.
        let plain = collect(&empty, &catalog, 99, Reward::default())
            .unwrap()
            .unwrap();
        assert_eq!(plain.ops.len(), 1);
    }

    /// With the owned awards document, a completion also records the spot's
    /// menu record (E1285 `COLE`: `RECN` = decimal key, no screenshot yet,
    /// `TIME` 0) in the same batch; other records are kept and a partial
    /// document is refused.
    // Spec: COL-REC-001 (partly: a collectible gets a menu record without checking the two entries on screen)
    #[test]
    fn a_completion_records_its_menu_record_under_the_decimal_key() {
        let mut empty = snapshot(&[]);
        let mut state = crate::awards::State::default();
        state.collectibles.insert(
            5,
            crate::awards::Record {
                name: "5".into(),
                screenshot: 77,
                modified: 0,
            },
        );
        for op in state.operations().unwrap() {
            let Op::SetTable(id, table) = op else {
                panic!("table writes")
            };
            empty.tables.insert(id, table);
        }
        let batch = collect(&empty, &part_catalog(), 3_037_363_975, Reward::default())
            .unwrap()
            .unwrap();
        let mut after = empty.clone();
        for op in &batch.ops {
            if let Op::SetTable(id, table) = op {
                after.tables.insert(*id, table.clone());
            }
        }
        let records = crate::awards::State::load(&after).unwrap().collectibles;
        assert_eq!(
            records[&3_037_363_975],
            crate::awards::Record {
                name: "3037363975".into(),
                screenshot: 0,
                modified: 0
            }
        );
        assert_eq!(records[&5].screenshot, 77, "other records are kept");
        assert!(
            collected(after.tables.get(&key(TABLE)))
                .unwrap()
                .contains(&3_037_363_975)
        );
        // Without the document only the row is written.
        let plain = collect(&snapshot(&[]), &part_catalog(), 1, Reward::default())
            .unwrap()
            .unwrap();
        assert_eq!(plain.ops.len(), 1);
        // A partial document fails the completion.
        let mut partial = empty.clone();
        partial.tables.remove(&key("AfterhoursCollectibleRecords"));
        assert!(collect(&partial, &part_catalog(), 2, Reward::default()).is_err());
    }

    /// Two accounts are separate. A write prepared from a stale snapshot never
    /// overwrites the other session's row: its retry key replays the earlier
    /// commit, and the caller's reload then writes at the new generation.
    #[test]
    fn concurrent_marks_keep_both_rows_and_accounts_stay_isolated() {
        let repo = MemoryRepository::default();
        let a = AccountId::from_owned_config([1; 16]).unwrap();
        let b = AccountId::from_owned_config([2; 16]).unwrap();
        for account in [a, b] {
            let opened = repo.open(account).unwrap();
            repo.apply(
                account,
                &Batch {
                    id: 1,
                    expected_generation: opened.generation,
                    ops: vec![Op::SetTable(key(TABLE), Table::default())],
                },
                Timestamp(0),
            )
            .unwrap();
        }
        let stale = repo.snapshot(a).unwrap();
        repo.apply(a, &mark(&stale, 10).unwrap().unwrap(), Timestamp(1))
            .unwrap();
        let replayed = repo
            .apply(a, &mark(&stale, 20).unwrap().unwrap(), Timestamp(2))
            .unwrap();
        assert!(replayed.replayed);
        assert_eq!(
            collected(repo.snapshot(a).unwrap().tables.get(&key(TABLE))).unwrap(),
            BTreeSet::from([10])
        );
        let mut conflicting = mark(&stale, 20).unwrap().unwrap();
        conflicting.id ^= 1 << 40;
        assert_eq!(
            repo.apply(a, &conflicting, Timestamp(2)),
            Err(Error::Conflict)
        );
        let fresh = repo.snapshot(a).unwrap();
        repo.apply(a, &mark(&fresh, 20).unwrap().unwrap(), Timestamp(3))
            .unwrap();
        let done = repo.snapshot(a).unwrap();
        assert_eq!(
            collected(done.tables.get(&key(TABLE))).unwrap(),
            BTreeSet::from([10, 20])
        );
        assert!(mark(&done, 10).unwrap().is_none());
        let other = repo.snapshot(b).unwrap();
        assert!(collected(other.tables.get(&key(TABLE))).unwrap().is_empty());
    }
}
