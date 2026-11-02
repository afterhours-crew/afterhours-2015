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
const NAMESPACE: u64 = 1 << 50;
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
