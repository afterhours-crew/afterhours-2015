// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Saved story integers: the `PersistentDataTable` cells the progression
//! restores into its branches' Ints (installed `missionprefabs/persister`:
//! an IntEntityData whose stable ID keys the row). The owning game service
//! decides that the value is due (a race leg's reported result while its
//! objective's gate is open, #409 Build 03); this module only writes it.
//!
//! A cell that already holds the value writes nothing, so an exact retry or a
//! second session's write of the same leg is inert. Each write is its own
//! batch, keyed by [`crate::batch_ids::STORY_VALUES`] and the snapshot
//! generation it was prepared against.
use crate::persistent::key;
use nfs_storage::{
    Batch, Error, Op, Snapshot,
    tables::{Row, Value},
};

/// The table the progression restores its Ints from.
pub const TABLE: &str = "PersistentDataTable";
/// The integer cell's column (the progression's restoration reads this
/// column of the row keyed by the Int's stable ID).
pub const INT_COLUMN: u32 = 2_087_826_853;

/// The saved integer `id`, if its row holds one.
pub fn saved(snapshot: &Snapshot, id: u64) -> Result<Option<i32>, Error> {
    match snapshot
        .tables
        .get(&key(TABLE))
        .ok_or(Error::Config)?
        .rows
        .get(&id)
        .and_then(|row| row.get(&INT_COLUMN))
    {
        None => Ok(None),
        Some(Value::Int(value)) => Ok(Some(*value)),
        Some(_) => Err(Error::Config),
    }
}

/// Save `value` under the integer `id`, or `None` when it already holds it.
/// Other rows and the row's other cells are kept.
pub fn save(snapshot: &Snapshot, id: u64, value: i32) -> Result<Option<Batch>, Error> {
    if id == 0 {
        return Err(Error::Invalid);
    }
    if saved(snapshot, id)? == Some(value) {
        return Ok(None);
    }
    let batch_id = crate::batch_ids::keyed(crate::batch_ids::STORY_VALUES, snapshot.generation)
        .ok_or(Error::Bounds)?;
    let mut table = snapshot
        .tables
        .get(&key(TABLE))
        .ok_or(Error::Config)?
        .clone();
    table
        .rows
        .entry(id)
        .or_insert_with(Row::new)
        .insert(INT_COLUMN, Value::Int(value));
    let batch = Batch {
        id: batch_id,
        expected_generation: snapshot.generation,
        ops: vec![Op::SetTable(key(TABLE), table)],
    };
    batch.validate()?;
    Ok(Some(batch))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfs_storage::{AccountId, InventoryRepository, MemoryRepository, Timestamp};

    const LEG: u64 = 2_666_297_009_429_021_494;
    const OTHER: u64 = 2_746_631_829_308_092_467;

    fn account() -> (MemoryRepository, AccountId, Snapshot) {
        let repo = MemoryRepository::new();
        let owner = AccountId::from_owned_config([7; 16]).unwrap();
        let mut snapshot = repo.open(owner).unwrap();
        let table = nfs_storage::tables::Table::default();
        let batch = Batch {
            id: 9,
            expected_generation: snapshot.generation,
            ops: vec![Op::SetTable(key(TABLE), table)],
        };
        repo.apply(owner, &batch, Timestamp(1)).unwrap();
        snapshot = repo.snapshot(owner).unwrap();
        (repo, owner, snapshot)
    }

    #[test]
    fn a_saved_integer_commits_once_under_its_own_namespace_and_keeps_other_rows() {
        let (repo, owner, initial) = account();
        assert_eq!(saved(&initial, LEG).unwrap(), None);
        let first = save(&initial, LEG, 1).unwrap().unwrap();
        assert_eq!(
            first.id,
            crate::batch_ids::STORY_VALUES | initial.generation
        );
        repo.apply(owner, &first, Timestamp(2)).unwrap();
        let after = repo.snapshot(owner).unwrap();
        assert_eq!(saved(&after, LEG).unwrap(), Some(1));
        // The same value again writes nothing.
        assert_eq!(save(&after, LEG, 1).unwrap(), None);
        // The other leg joins without touching the first.
        let second = save(&after, OTHER, 1).unwrap().unwrap();
        assert_ne!(second.id, first.id);
        repo.apply(owner, &second, Timestamp(3)).unwrap();
        let both = repo.snapshot(owner).unwrap();
        assert_eq!(saved(&both, LEG).unwrap(), Some(1));
        assert_eq!(saved(&both, OTHER).unwrap(), Some(1));
        // A stale retry of the first batch is answered from history, not
        // applied over the newer state.
        repo.apply(owner, &first, Timestamp(4)).ok();
        let last = repo.snapshot(owner).unwrap();
        assert_eq!(saved(&last, OTHER).unwrap(), Some(1));
        assert!(save(&last, 0, 1).is_err());
    }
}
