// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Durable REP unlocks create offers and explicitly authored owned wrap/decal
//! rewards. Neither path equips a car or invents a reward from catalog presence.
//! Story unlocks (item content format 11) create the same offers when an
//! authored objective completes (E1026 flow 9: one ownerless PURCHASABLE record
//! per chapter grant, prices and derived bytes from the definition).
use crate::{inventory, persistent::key, purchase};
use nfs_storage::{
    AccountId, Batch, DefinitionGuid, InventoryRepository, ItemId, ItemRecord, Op, Snapshot,
    Timestamp, tables::Value,
};
use nfs_world_core::items::{self, Guid, InventoryCatalog};
use std::collections::{BTreeMap, BTreeSet};

/// Story definitions one objective may grant.
pub const MAX_STORY_PER_OBJECTIVE: usize = 16;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Policy {
    pub(crate) requirements: BTreeMap<Guid, i32>,
    /// The requirements in authored order, the order grants are planned in.
    order: Vec<Guid>,
    rewards: Option<BTreeMap<Guid, i32>>,
    /// `(objective, definition)` in authored order; `None` before format 11.
    story: Option<Vec<(u64, Guid)>>,
    story_definitions: BTreeSet<Guid>,
}
impl Policy {
    /// Only explicit, supported leaf unlocks from the installed REP graph.
    pub fn new(
        catalog: &InventoryCatalog,
        requirements: impl IntoIterator<Item = (Guid, i32)>,
    ) -> Result<Self, nfs_storage::Error> {
        let mut rows = BTreeMap::new();
        let mut order = Vec::new();
        for (guid, score) in requirements {
            let d = catalog
                .definition(&guid)
                .map_err(|_| nfs_storage::Error::Config)?;
            if rows.len() >= items::MAX_COLLECTION
                || score <= 0
                || !purchase::part_class(d.class)
                || d.quantity != 1
                || d.flags.purchasable
                || d.flags.deprecated
                || !d.flags.requires_owner
                || d.flags.uses_scope
                || !d.sub_items.is_empty()
                || !d.additional_items.is_empty()
                || d.default_derived.is_none()
                || catalog.initial_definitions().contains(&guid)
                || rows.insert(guid, score).is_some()
            {
                return Err(nfs_storage::Error::Config);
            }
            order.push(guid);
        }
        Ok(Self {
            requirements: rows,
            order,
            rewards: None,
            story: None,
            story_definitions: BTreeSet::new(),
        })
    }
    /// Authored chapter grants: the same offer contract as a REP unlock,
    /// disjoint from the REP requirements and rewards.
    pub fn with_story(
        mut self,
        catalog: &InventoryCatalog,
        rows: impl IntoIterator<Item = (u64, Guid)>,
    ) -> Result<Self, nfs_storage::Error> {
        let mut story = Vec::new();
        let mut definitions = BTreeSet::new();
        let mut per_objective = BTreeMap::<u64, usize>::new();
        for (objective, guid) in rows {
            let d = catalog
                .definition(&guid)
                .map_err(|_| nfs_storage::Error::Config)?;
            let count = per_objective.entry(objective).or_default();
            *count += 1;
            if story.len() >= items::MAX_COLLECTION
                || objective == 0
                || *count > MAX_STORY_PER_OBJECTIVE
                || !purchase::part_class(d.class)
                || d.quantity != 1
                || d.flags.purchasable
                || d.flags.deprecated
                || !d.flags.requires_owner
                || d.flags.uses_scope
                || !d.sub_items.is_empty()
                || !d.additional_items.is_empty()
                || d.default_derived.is_none()
                || catalog.initial_definitions().contains(&guid)
                || self.requirements.contains_key(&guid)
                || self.rewards.as_ref().is_some_and(|r| r.contains_key(&guid))
                || story.contains(&(objective, guid))
            {
                return Err(nfs_storage::Error::Config);
            }
            definitions.insert(guid);
            story.push((objective, guid));
        }
        self.story = Some(story);
        self.story_definitions = definitions;
        Ok(self)
    }
    /// `(objective, definition)` rows in authored order, from format 11.
    pub fn story(&self) -> Option<&[(u64, Guid)]> {
        self.story.as_deref()
    }
    pub fn is_story(&self, guid: &Guid) -> bool {
        self.story_definitions.contains(guid)
    }
    /// The definitions `objective` grants, in authored order.
    pub fn story_grants(&self, objective: u64) -> impl Iterator<Item = &Guid> {
        self.story
            .iter()
            .flatten()
            .filter(move |(o, _)| *o == objective)
            .map(|(_, g)| g)
    }
    /// The offers `objective`'s completion adds: one ownerless PURCHASABLE
    /// record per authored definition not already offered, with the shared
    /// purchase ID allocation, for the completion's own transaction.
    pub fn story_operations(
        &self,
        snapshot: &Snapshot,
        catalog: &InventoryCatalog,
        objective: u64,
    ) -> Result<Vec<Op>, inventory::Error> {
        let missing: Vec<_> = self
            .story_grants(objective)
            .filter(|guid| !Self::granted(snapshot, guid))
            .map(|guid| (*guid, items::PURCHASABLE))
            .collect();
        if missing.is_empty() {
            return Ok(Vec::new());
        }
        inventory::collection(snapshot, catalog.bindings())?;
        Self::insert(snapshot, catalog, missing)
    }
    pub fn requirements(&self) -> &BTreeMap<Guid, i32> {
        &self.requirements
    }
    /// The requirements in their authored (document) order.
    pub fn ordered_requirements(&self) -> impl Iterator<Item = (&Guid, &i32)> {
        self.order.iter().map(|g| (g, &self.requirements[g]))
    }
    pub fn rewards(&self) -> Option<&BTreeMap<Guid, i32>> {
        self.rewards.as_ref()
    }
    /// Only installed award transactions may opt in ownerless, immutable
    /// reward definitions. Owned instances are retained as the grant identity.
    pub fn with_rewards(
        mut self,
        catalog: &InventoryCatalog,
        requirements: impl IntoIterator<Item = (Guid, i32)>,
    ) -> Result<Self, nfs_storage::Error> {
        let mut rewards = BTreeMap::new();
        for (guid, score) in requirements {
            let d = catalog
                .definition(&guid)
                .map_err(|_| nfs_storage::Error::Config)?;
            if self.requirements.len() + rewards.len() >= items::MAX_COLLECTION
                || score <= 0
                || !matches!(
                    d.class,
                    items::DefinitionClass::LiveryCustomizationItemData
                        | items::DefinitionClass::LiveryDecalSwatchPackItemData
                )
                || d.ownership_level != items::OwnershipLevel::Claimable
                || d.quantity != 1
                || d.flags.requires_owner
                || d.flags.uses_scope
                || d.flags.deprecated
                || !d.flags.purchasable
                || !d.sub_items.is_empty()
                || !d.additional_items.is_empty()
                || d.default_derived.is_none()
                || catalog.initial_definitions().contains(&guid)
                || self.requirements.contains_key(&guid)
                || rewards.insert(guid, score).is_some()
            {
                return Err(nfs_storage::Error::Config);
            }
        }
        self.rewards = Some(rewards);
        Ok(self)
    }
    fn empty(&self) -> bool {
        self.requirements.is_empty() && self.rewards.as_ref().is_none_or(BTreeMap::is_empty)
    }

    /// Unconsumed grants survive later REP resets. Selecting an instance for
    /// purchase promotes it to owned and atomically creates a fresh offer.
    pub fn granted(snapshot: &Snapshot, guid: &Guid) -> bool {
        snapshot
            .items
            .values()
            .any(|i| i.definition.0 == *guid && i.state == items::PURCHASABLE && i.owner.is_none())
    }
    /// Plan grants and their shared ID allocation against one proposed account
    /// state, so an earned REP update can commit them in the same transaction.
    pub fn operations(
        &self,
        snapshot: &Snapshot,
        catalog: &InventoryCatalog,
    ) -> Result<Vec<Op>, inventory::Error> {
        if self.empty() {
            return Ok(Vec::new());
        }
        let score = match snapshot
            .tables
            .get(&key("RepValuesTable"))
            .and_then(|t| t.rows.get(&0))
            .and_then(|r| r.get(&key("RepScore")))
        {
            Some(Value::Int(score)) => *score,
            _ => return Err(nfs_storage::Error::Config.into()),
        };
        inventory::collection(snapshot, catalog.bindings())?;
        // Authored order: a two-item level's first item is announced before
        // the category controller, its second after it (E1026 level 3).
        let missing: Vec<_> = self
            .ordered_requirements()
            .filter(|(guid, minimum)| score >= **minimum && !Self::granted(snapshot, guid))
            .map(|(guid, _)| (*guid, items::PURCHASABLE))
            .chain(
                self.rewards
                    .iter()
                    .flat_map(|r| r.iter())
                    .filter(|(guid, minimum)| {
                        score >= **minimum
                            && !snapshot.items.values().any(|i| {
                                i.definition.0 == **guid
                                    && i.owner.is_none()
                                    && i.state == items::OWNED
                            })
                    })
                    .map(|(guid, _)| (*guid, items::OWNED)),
            )
            .collect();
        if missing.is_empty() {
            return Ok(Vec::new());
        }
        Self::insert(snapshot, catalog, missing)
    }
    fn insert(
        snapshot: &Snapshot,
        catalog: &InventoryCatalog,
        missing: Vec<(Guid, u8)>,
    ) -> Result<Vec<Op>, inventory::Error> {
        let (first, allocation) = purchase::reserve_ids(snapshot, missing.len())?;
        let mut ops = vec![allocation];
        for (offset, (guid, state)) in missing.into_iter().enumerate() {
            let d = catalog.definition(&guid)?;
            ops.push(Op::Insert(ItemRecord {
                id: ItemId::new(first + offset as u64).ok_or(nfs_storage::Error::Bounds)?,
                definition: DefinitionGuid(guid),
                owner: None,
                state,
                buy_price: d.buy_price,
                sell_price: d.sell_price,
                default_items: vec![],
                sub_items: vec![],
                derived: d
                    .default_derived
                    .as_ref()
                    .ok_or(nfs_storage::Error::Config)?
                    .encode()?,
            }));
        }
        Ok(ops)
    }

    pub fn ensure(
        &self,
        repository: &dyn InventoryRepository,
        account: AccountId,
        catalog: &InventoryCatalog,
        mut snapshot: Snapshot,
        now: Timestamp,
    ) -> Result<Snapshot, inventory::Error> {
        const NAMESPACE: u64 = crate::batch_ids::ITEM_UNLOCKS;
        if self.empty() {
            return Ok(snapshot);
        }
        for _ in 0..4 {
            let ops = self.operations(&snapshot, catalog)?;
            if ops.is_empty() {
                return Ok(snapshot);
            }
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
                Ok(_) | Err(nfs_storage::Error::Conflict) => {
                    snapshot = repository.snapshot(account)?
                }
                Err(e) => return Err(e.into()),
            }
        }
        Err(nfs_storage::Error::Conflict.into())
    }
}

#[cfg(test)]
mod tests;
