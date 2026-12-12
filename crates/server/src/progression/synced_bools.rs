// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The main progression ghost's synced bools, evaluated from one committed
//! account generation (E1288 research round 4, synced bools).
//!
//! - Every Bool role of the main progression ghost is a server SyncedBool.
//!   The modelled ones are the `gameplay/syncedand` gates: And of an
//!   invitation's read (one UniqueMessageSender, or an Or of several) and an
//!   objective's IsActive, both committed state (observed content, 108 of
//!   129 roles). Since builder revision 50 also the 18 race-leg roles (nine
//!   pairs): a pair's gate AND NOT that leg's saved positive integer, an
//!   integer the restoration owns (r37 build03-map-official.json: Build 03's
//!   fields 177/179/180 after invitation 309). Other persisters, inverters
//!   and the root's own And read state this server does not own; they stay
//!   false.
//! - The official host sends every Bool at creation as a present initial
//!   value (164 of 164 visible, E1023 129 of 129) and a later change as an
//!   entity update of Bool fields only (41 updates, 49 values, none mixed
//!   with other kinds; no unchanged value re-sent).
use super::*;
use nfs_content::progression::conditions::Fact;

/// The modelled Bool fields of the main progression ghost in one committed
/// generation, by field index.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SyncedBools {
    pub values: BTreeMap<usize, bool>,
    /// Modelled fields whose inputs are not in the committed state (an
    /// unknown message or manager); their value above is false.
    pub unavailable: Vec<usize>,
}

impl Content {
    /// Evaluate every modelled Bool field of the main progression ghost from
    /// `loaded`. An input the state cannot answer is never read as false
    /// silently: its field is listed as unavailable.
    pub fn synced_bools(&self, loaded: &Loaded) -> Result<SyncedBools, Failure> {
        let blueprint = self
            .construction
            .blueprint(Branch::Main)
            .ok_or(Failure::ProfileConfig)?;
        let conditions = blueprint.bool_conditions();
        let mut out = SyncedBools::default();
        if conditions.is_empty() {
            return Ok(out);
        }
        let restored = self.catalog.restore(loaded, self.settings)?;
        let mut rows = BTreeMap::new();
        for (&field, condition) in conditions {
            let value = condition.evaluate(|fact| self.fact(&restored, loaded, &mut rows, fact));
            match value {
                Ok(value) => {
                    out.values.insert(field, value);
                }
                Err(_) => {
                    out.values.insert(field, false);
                    out.unavailable.push(field);
                }
            }
        }
        Ok(out)
    }

    fn fact(
        &self,
        restored: &Restored,
        loaded: &Loaded,
        rows: &mut BTreeMap<usize, Vec<nfs_services::messages::Row>>,
        fact: Fact,
    ) -> Option<bool> {
        match fact {
            Fact::Active(id) | Fact::Completed(id) => {
                let state = [Branch::Main, Branch::Intro]
                    .into_iter()
                    .find_map(|b| restored.branch(b).objectives().get(&id))?;
                Some(match fact {
                    Fact::Active(_) => state.active && !state.completed,
                    _ => state.completed,
                })
            }
            Fact::MessageRead { hash, manager } => {
                let messages = self.messages.as_ref()?;
                if !messages.catalog.by_hash(hash).is_some_and(|m| m.persisted) {
                    return None;
                }
                let owner = messages.manager(manager)?;
                if let std::collections::btree_map::Entry::Vacant(entry) = rows.entry(manager) {
                    entry
                        .insert(nfs_services::messages::rows(loaded.tables(), owner.table()).ok()?);
                }
                Some(
                    rows[&manager]
                        .iter()
                        .rev()
                        .find(|row| row.hash == hash)
                        .is_some_and(|row| row.read),
                )
            }
            Fact::PositiveInt(id) => [Branch::Main, Branch::Intro]
                .into_iter()
                .find_map(|branch| restored.branch(branch).ints().get(&id))
                .map(|&value| value > 0),
        }
    }
}

#[cfg(test)]
mod installed_tests;
#[cfg(test)]
pub(crate) mod tests;
