// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Objectives completed by two separately saved race results
//! (`nfs_content::progression::results::DualCompletion`; installed Build 03
//! combined Sprint 037 / Touge 010 objective, DRAFT
//! `specs/story/build-03-dual-race.feature`).
//!
//! The rule, READ from `missionprefabs/persisterdualevent`: a reported result
//! of an event holding every category of one leg, while the objective's gate
//! holds, saves that leg's integer as 1; once both legs' integers are
//! positive the objective completes after the authored delay (1 s), in
//! either order. An event holding neither leg's categories (the ordinary and
//! Prestige variants) saves nothing; a repeated leg saves only its own
//! integer again.
use super::*;
use nfs_content::progression::{conditions::Fact, results::DualCompletion};

/// The value a leg's persister saves (installed `missionprefabs/persister`
/// IntEntityData #3 DefaultValue 1, selected by its `Set` input).
pub const SAVED_LEG: i32 = 1;

/// One leg a finished event saves: the objective and the leg's integer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SavedLeg {
    pub objective: u64,
    pub integer: u64,
}

impl Content {
    /// Attach the two-result completions, refused when one names an objective
    /// outside the main branch, an integer no branch restores, overlapping
    /// legs, or a gate reading state outside the catalog.
    pub fn with_dual_results(mut self, rules: Vec<DualCompletion>) -> Result<Self, Failure> {
        let main = self.catalog.objective_ids(Branch::Main);
        let all: BTreeSet<_> = main
            .iter()
            .copied()
            .chain(self.catalog.objective_ids(Branch::Intro))
            .collect();
        let integers: BTreeSet<u64> = self
            .catalog
            .definition
            .branches()
            .values()
            .flat_map(|b| b.ints().iter().copied())
            .collect();
        let mut objectives = BTreeSet::new();
        let mut legs = BTreeSet::new();
        if rules.len() > 16
            || rules.iter().any(|r| {
                !main.contains(&r.objective)
                    || !objectives.insert(r.objective)
                    || r.delay.is_zero()
                    || r.delay > std::time::Duration::from_secs(10)
                    || r.legs.iter().any(|leg| {
                        leg.categories.is_empty()
                            || leg.categories.len() > 128
                            || !integers.contains(&leg.integer)
                            || !legs.insert(leg.integer)
                    })
                    || r.legs[0].categories.is_subset(&r.legs[1].categories)
                    || r.legs[1].categories.is_subset(&r.legs[0].categories)
                    || !r.enabled.facts().any(|f| f == Fact::Active(r.objective))
                    || r.enabled.facts().any(|f| self.unknown_fact(&all, f))
            })
        {
            return Err(Failure::ProfileConfig);
        }
        self.dual_results = rules;
        Ok(self)
    }

    /// The leg a finished event saves, if any: the event holds every category
    /// of exactly one leg and the objective's gate holds. A story variant
    /// whose gate is closed is refused, as for a direct result rule; an
    /// ordinary event that matches is an ordinary attempt.
    pub fn saved_leg(
        &self,
        played: results::Played,
        categories: &BTreeSet<u32>,
        loaded: &Loaded,
    ) -> Result<Option<SavedLeg>, Failure> {
        let matched: Vec<_> = self
            .dual_results
            .iter()
            .flat_map(|rule| {
                rule.legs
                    .iter()
                    .filter(|leg| leg.categories.is_subset(categories))
                    .map(move |leg| (rule, leg.integer))
            })
            .collect();
        let [(rule, integer)] = matched.as_slice() else {
            return if matched.is_empty() {
                Ok(None)
            } else {
                Err(Failure::ProfileConfig)
            };
        };
        let facts = self.condition_facts(
            &rule.enabled.facts().collect(),
            &nfs_content::progression::conditions::owners::StateOwners::default(),
            loaded,
        )?;
        if !rule
            .enabled
            .evaluate(|fact| facts.get(&fact).copied())
            .map_err(|_| Failure::ProfileConfig)?
        {
            return match played {
                results::Played::Story => Err(Failure::ProfileConfig),
                results::Played::Ordinary => Ok(None),
            };
        }
        Ok(Some(SavedLeg {
            objective: rule.objective,
            integer: *integer,
        }))
    }

    /// How many of `objective`'s two legs the saved state holds (positive
    /// integers); refused for an objective without a two-result rule.
    pub fn saved_legs(&self, objective: u64, loaded: &Loaded) -> Result<usize, Failure> {
        let rule = self
            .dual_results
            .iter()
            .find(|r| r.objective == objective)
            .ok_or(Failure::ProfileConfig)?;
        let restored = self.catalog.restore(loaded, self.settings)?;
        Ok(rule
            .legs
            .iter()
            .filter(|leg| {
                [Branch::Main, Branch::Intro]
                    .into_iter()
                    .find_map(|b| restored.branch(b).ints().get(&leg.integer))
                    .is_some_and(|&v| v > 0)
            })
            .count())
    }

    /// The two-result objectives whose completion is due from the saved
    /// state, with their delay: active, not completed, and both legs'
    /// integers positive.
    pub fn dual_completions_due(
        &self,
        loaded: &Loaded,
    ) -> Result<Vec<(u64, std::time::Duration)>, Failure> {
        let restored = self.catalog.restore(loaded, self.settings)?;
        let main = restored.branch(Branch::Main);
        Ok(self
            .dual_results
            .iter()
            .filter(|rule| {
                main.objectives()
                    .get(&rule.objective)
                    .is_some_and(|o| o.active && !o.completed)
                    && rule.legs.iter().all(|leg| {
                        [Branch::Main, Branch::Intro]
                            .into_iter()
                            .find_map(|b| restored.branch(b).ints().get(&leg.integer))
                            .is_some_and(|&v| v > 0)
                    })
            })
            .map(|rule| (rule.objective, rule.delay))
            .collect())
    }
}

#[cfg(test)]
pub(crate) mod tests;
