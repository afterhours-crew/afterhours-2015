// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Durable collectible completion (E1129). One account transaction writes the
//! `CollectiblesTable` row (`Collected` = 1 under the lower-cased djb2-xor key
//! the client's server persistence entity derives), the local record behind
//! the menu's collectible list, a donor car's part as a claimable parts-inbox
//! item and the persisted phone message. Trigger detection, the game mode and
//! presentation stay in the world; a key the roster does not know is refused
//! and a collected row is never written twice.
use crate::{awards, inventory, persistent::key, purchase};
use nfs_storage::{
    AccountId, Batch, DefinitionGuid, InventoryRepository, ItemId, ItemRecord, Op, Snapshot,
    Timestamp,
    tables::{Row, Table, Value},
};
use nfs_world_core::items::{self, Guid, InventoryCatalog};
use std::collections::BTreeMap;

pub const TABLE: &str = "CollectiblesTable";
pub const COLUMN: &str = "Collected";
/// Table of the phone messages without attachment data. The client's
/// message persistence writes a message whose asset has no attachments as a
/// row of this two-column table (`Asset`, `Read`), keyed by the message
/// manager's running message number; only messages carrying attachment data
/// go to the `DynamicMessage` ring (`Data`, bounded by `DynamicMessageLimit`).
/// Donor-car messages have no attachments.
pub const MESSAGES: &str = "StaticMessage";
pub const MAX_ROSTER: usize = 512;
const NAMESPACE: u64 = 1 << 56;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// The key names no collectible of the roster.
    Unknown,
    /// The roster or a reward definition is malformed.
    Config,
    /// The account's persistent tables or awards state are not initialized.
    Uninitialized,
    Store(nfs_storage::Error),
    Inventory(inventory::Error),
}
impl From<nfs_storage::Error> for Error {
    fn from(e: nfs_storage::Error) -> Self {
        Self::Store(e)
    }
}
impl From<inventory::Error> for Error {
    fn from(e: inventory::Error) -> Self {
        Self::Inventory(e)
    }
}

/// What completing one collectible grants besides its row and record.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Reward {
    /// Definition of the awarded part (donor cars).
    pub item: Option<Guid>,
    /// `MessageAsset.HashId` of the persisted phone message (donor cars).
    pub message: Option<u32>,
}

/// The collectibles this server knows, by persistence key.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Roster(BTreeMap<u32, Reward>);
impl Roster {
    /// Every awarded item must be a catalog definition with a default body.
    pub fn new(
        catalog: &InventoryCatalog,
        entries: impl IntoIterator<Item = (u32, Reward)>,
    ) -> Result<Self, Error> {
        let mut rows = BTreeMap::new();
        for (key, reward) in entries {
            if let Some(guid) = reward.item {
                let d = catalog.definition(&guid).map_err(|_| Error::Config)?;
                if d.default_derived.is_none() || d.flags.deprecated {
                    return Err(Error::Config);
                }
            }
            if rows.len() >= MAX_ROSTER || rows.insert(key, reward).is_some() {
                return Err(Error::Config);
            }
        }
        Ok(Self(rows))
    }
    pub fn reward(&self, key: u32) -> Option<Reward> {
        self.0.get(&key).copied()
    }
    pub fn keys(&self) -> impl Iterator<Item = u32> + '_ {
        self.0.keys().copied()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    AlreadyCollected,
    Collected {
        /// The claimable part placed in the parts inbox.
        item: Option<ItemId>,
        /// The index of the persisted message row.
        message: Option<u64>,
    },
}

/// Whether this account's row marks the collectible collected.
pub fn collected(snapshot: &Snapshot, collectible: u32) -> Result<bool, Error> {
    let table = snapshot
        .tables
        .get(&key(TABLE))
        .ok_or(Error::Uninitialized)?;
    match table
        .rows
        .get(&u64::from(collectible))
        .and_then(|row| row.get(&key(COLUMN)))
    {
        None | Some(Value::Int(0)) => Ok(false),
        Some(Value::Int(1)) => Ok(true),
        Some(_) => Err(Error::Store(nfs_storage::Error::Config)),
    }
}

/// The keys this account has collected.
pub fn collected_keys(snapshot: &Snapshot) -> Result<Vec<u32>, Error> {
    let table = snapshot
        .tables
        .get(&key(TABLE))
        .ok_or(Error::Uninitialized)?;
    let mut keys = Vec::new();
    for &row_key in table.rows.keys() {
        let id = u32::try_from(row_key).map_err(|_| Error::Store(nfs_storage::Error::Config))?;
        if collected(snapshot, id)? {
            keys.push(id);
        }
    }
    Ok(keys)
}

fn bound(table: &Table) -> Result<(), Error> {
    table
        .validate()
        .map_err(|_| Error::Store(nfs_storage::Error::Bounds))
}

/// Plan the completion against one snapshot, or `None` when the row is
/// already collected. The record name is the decimal key and its time is
/// zero, as the official collectible records carry them.
pub fn operations(
    snapshot: &Snapshot,
    catalog: &InventoryCatalog,
    roster: &Roster,
    collectible: u32,
    screenshot: u64,
) -> Result<Option<(Vec<Op>, Outcome)>, Error> {
    let reward = roster.reward(collectible).ok_or(Error::Unknown)?;
    if collected(snapshot, collectible)? {
        return Ok(None);
    }
    inventory::collection(snapshot, catalog.bindings())?;
    let mut ops = Vec::new();
    let mut table = snapshot
        .tables
        .get(&key(TABLE))
        .cloned()
        .ok_or(Error::Uninitialized)?;
    table.rows.insert(
        u64::from(collectible),
        Row::from([(key(COLUMN), Value::Int(1))]),
    );
    bound(&table)?;
    ops.push(Op::SetTable(key(TABLE), table));
    let mut state = awards::State::load(snapshot).map_err(|_| Error::Uninitialized)?;
    state.collectibles.insert(
        collectible,
        awards::Record {
            name: collectible.to_string(),
            screenshot,
            modified: 0,
        },
    );
    ops.extend(state.operations().map_err(|_| Error::Uninitialized)?);
    let mut item = None;
    if let Some(guid) = reward.item {
        let d = catalog.definition(&guid).map_err(|_| Error::Config)?;
        let (first, allocation) = purchase::reserve_ids(snapshot, 1)?;
        let id = ItemId::new(first).ok_or(nfs_storage::Error::Bounds)?;
        ops.push(allocation);
        ops.push(Op::Insert(ItemRecord {
            id,
            definition: DefinitionGuid(guid),
            owner: None,
            state: items::CLAIMABLE,
            buy_price: d.buy_price,
            sell_price: d.sell_price,
            default_items: vec![],
            sub_items: vec![],
            derived: d
                .default_derived
                .as_ref()
                .ok_or(Error::Config)?
                .encode()
                .map_err(|e| Error::Inventory(e.into()))?,
        }));
        item = Some(id);
    }
    let mut message = None;
    if let Some(hash) = reward.message {
        let mut table = snapshot
            .tables
            .get(&key(MESSAGES))
            .cloned()
            .ok_or(Error::Uninitialized)?;
        let index = table
            .rows
            .keys()
            .next_back()
            .map_or(Some(0), |i| i.checked_add(1))
            .ok_or(nfs_storage::Error::Bounds)?;
        table.rows.insert(
            index,
            Row::from([
                (key("Asset"), Value::Int(hash as i32)),
                (key("Read"), Value::Int(0)),
            ]),
        );
        bound(&table)?;
        ops.push(Op::SetTable(key(MESSAGES), table));
        message = Some(index);
    }
    Ok(Some((ops, Outcome::Collected { item, message })))
}

/// Commit the completion with an expected-generation batch, retrying a bounded
/// number of times when another writer moved the account first.
pub fn collect(
    repository: &dyn InventoryRepository,
    account: AccountId,
    catalog: &InventoryCatalog,
    roster: &Roster,
    collectible: u32,
    screenshot: u64,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let mut snapshot = repository.snapshot(account)?;
    for _ in 0..4 {
        let Some((ops, outcome)) = operations(&snapshot, catalog, roster, collectible, screenshot)?
        else {
            return Ok(Outcome::AlreadyCollected);
        };
        if snapshot.generation >= NAMESPACE {
            return Err(nfs_storage::Error::Bounds.into());
        }
        match repository.apply(
            account,
            &Batch {
                id: NAMESPACE | snapshot.generation,
                expected_generation: snapshot.generation,
                ops,
            },
            now,
        ) {
            Ok(_) => return Ok(outcome),
            Err(nfs_storage::Error::Conflict) => snapshot = repository.snapshot(account)?,
            Err(e) => return Err(e.into()),
        }
    }
    Err(nfs_storage::Error::Conflict.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfs_storage::MemoryRepository;
    use nfs_world_core::items::{
        Definition, DefinitionClass, DefinitionFlags, Derived, OwnershipLevel,
    };
    /// Official E306 keys of `Donut_002` and `DonorCar_001`.
    const DONUT: u32 = 3_037_363_980;
    const DONOR: u32 = 3_212_196_643;
    const PART: Guid = [7; 16];
    const MESSAGE: u32 = 586_581_457;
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
    fn roster() -> Roster {
        Roster::new(
            &catalog(),
            [
                (DONUT, Reward::default()),
                (
                    DONOR,
                    Reward {
                        item: Some(PART),
                        message: Some(MESSAGE),
                    },
                ),
            ],
        )
        .unwrap()
    }
    fn account(n: u8) -> AccountId {
        AccountId::from_owned_config([n; 16]).unwrap()
    }
    /// An opened account with empty collectible and message tables and
    /// initialized awards state, as the server prepares one.
    fn prepared(repo: &dyn InventoryRepository, who: AccountId) -> Snapshot {
        let snapshot = inventory::load(repo, who, &catalog(), 1, Timestamp(1)).unwrap();
        repo.apply(
            who,
            &Batch {
                id: 99,
                expected_generation: snapshot.generation,
                ops: vec![
                    Op::SetTable(key(TABLE), Table::default()),
                    Op::SetTable(key(MESSAGES), Table::default()),
                ],
            },
            Timestamp(1),
        )
        .unwrap();
        let snapshot = repo.snapshot(who).unwrap();
        awards::ensure_empty(repo, who, snapshot, Timestamp(1)).unwrap()
    }

    #[test]
    fn collecting_writes_row_record_part_and_message_exactly_once() {
        let repo = MemoryRepository::default();
        let who = account(1);
        let before = prepared(&repo, who);
        assert_eq!(collected(&before, DONUT), Ok(false));
        assert_eq!(collected_keys(&before), Ok(vec![]));
        let outcome = collect(&repo, who, &catalog(), &roster(), DONUT, 0, Timestamp(5)).unwrap();
        assert_eq!(
            outcome,
            Outcome::Collected {
                item: None,
                message: None
            }
        );
        let after = repo.snapshot(who).unwrap();
        assert_eq!(after.generation, before.generation + 1);
        assert_eq!(collected(&after, DONUT), Ok(true));
        assert_eq!(collected_keys(&after), Ok(vec![DONUT]));
        let record = &awards::State::load(&after).unwrap().collectibles[&DONUT];
        assert_eq!(
            record,
            &awards::Record {
                name: DONUT.to_string(),
                screenshot: 0,
                modified: 0
            }
        );
        assert_eq!(after.items.len(), before.items.len());
        assert!(after.tables[&key(MESSAGES)].rows.is_empty());
        // Repeats change nothing.
        assert_eq!(
            collect(&repo, who, &catalog(), &roster(), DONUT, 9, Timestamp(6)),
            Ok(Outcome::AlreadyCollected)
        );
        assert_eq!(repo.snapshot(who).unwrap(), after);

        // A donor car adds a claimable part and a persisted message.
        let outcome = collect(
            &repo,
            who,
            &catalog(),
            &roster(),
            DONOR,
            174_926_430,
            Timestamp(7),
        )
        .unwrap();
        let Outcome::Collected {
            item: Some(part),
            message: Some(0),
        } = outcome
        else {
            panic!("{outcome:?}");
        };
        let after = repo.snapshot(who).unwrap();
        let record = &after.items[&part];
        assert_eq!(
            (
                record.definition,
                record.owner,
                record.state,
                record.buy_price
            ),
            (DefinitionGuid(PART), None, items::CLAIMABLE, 5)
        );
        assert!(inventory::collection(&after, catalog().bindings()).is_ok());
        let message = &after.tables[&key(MESSAGES)].rows[&0];
        assert_eq!(message[&key("Asset")], Value::Int(MESSAGE as i32));
        assert_eq!(message[&key("Read")], Value::Int(0));
        assert_eq!(
            message.len(),
            2,
            "no Data column outside the DynamicMessage ring"
        );
        assert_eq!(
            awards::State::load(&after).unwrap().collectibles[&DONOR].screenshot,
            174_926_430
        );
        assert_eq!(collected_keys(&after), Ok(vec![DONUT, DONOR]));
        assert_eq!(
            collect(&repo, who, &catalog(), &roster(), DONOR, 1, Timestamp(8)),
            Ok(Outcome::AlreadyCollected)
        );
        assert_eq!(repo.snapshot(who).unwrap().items.len(), after.items.len());
    }

    #[test]
    fn unknown_keys_uninitialized_state_and_other_accounts_are_refused_or_isolated() {
        let repo = MemoryRepository::default();
        let who = account(2);
        let other = account(3);
        prepared(&repo, who);
        assert_eq!(
            collect(&repo, who, &catalog(), &roster(), 12345, 0, Timestamp(1)),
            Err(Error::Unknown)
        );
        // Without persistent tables nothing is written.
        let bare = inventory::load(&repo, other, &catalog(), 1, Timestamp(1)).unwrap();
        assert_eq!(
            collect(&repo, other, &catalog(), &roster(), DONUT, 0, Timestamp(1)),
            Err(Error::Uninitialized)
        );
        assert_eq!(repo.snapshot(other).unwrap(), bare);
        // One account's completion never reaches another.
        collect(&repo, who, &catalog(), &roster(), DONOR, 0, Timestamp(2)).unwrap();
        prepared(&repo, other);
        let theirs = repo.snapshot(other).unwrap();
        assert_eq!(collected_keys(&theirs), Ok(vec![]));
        assert!(theirs.items.values().all(|i| i.state != items::CLAIMABLE));
        // A roster must know its reward definitions.
        assert_eq!(
            Roster::new(
                &catalog(),
                [(
                    1,
                    Reward {
                        item: Some([9; 16]),
                        message: None
                    }
                )]
            ),
            Err(Error::Config)
        );
        assert_eq!(
            Roster::new(&catalog(), [(1, Reward::default()), (1, Reward::default())]),
            Err(Error::Config)
        );
    }
}
