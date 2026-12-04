// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Pursuit objectives (#409): which story objectives one finished pursuit
//! completes, through the installed contracts of
//! `nfs_content::progression::pursuits` (outlaw01 `1000 fines`, `Obj02 2 min
//! chase and escape`, `Obj03 2500 fine chase and escape`; outlaw02 `Obj01 2
//! Roadblocks escape`).
//!
//! A contract completes when its reporter is enabled, every filter passes
//! the result's scores ([`crate::pursuit::PursuitResult::score`], whose
//! values are inferred, not traced), every `gatebyproperty` gate holds and,
//! for the roadblock objective, the pursuit smashed at least the authored
//! number of roadblocks. Official completions: E1026 ep3 (row 24599), drag
//! ep2 (row 50340), drag ep4 (row 145830), MRO ep3 (row 143214).
use super::*;
use crate::pursuit::PursuitResult;
use nfs_content::progression::{
    conditions::{Fact, owners::StateOwners},
    pursuits::{PursuitCompletion, ScoreTag},
};

/// The story objectives a finished pursuit can complete, compiled at start
/// (`cli.rs`): outlaw01 `1000 fines`, `Obj02 2 min chase and escape`,
/// `Obj03 2500 fine chase and escape` and outlaw02 `Obj01 2 Roadblocks
/// escape` (research §5).
pub const PURSUIT_OBJECTIVES: [u64; 4] = [
    2_374_737_825_278_157_855,
    2_320_941_771_764_199_010,
    2_816_389_300_434_692_546,
    2_566_646_229_725_851_176,
];
/// Bound on pursuit contracts (the installed story has four).
pub const MAX_PURSUIT_COMPLETIONS: usize = 16;

impl Content {
    /// Attach the compiled pursuit contracts. Every contract must name a
    /// distinct main objective, compare only pursuit scores, depend on its
    /// own objective being active, and all must share one details category
    /// set (the `/Pursuits` details); conditions may only read known state.
    pub fn with_pursuit_completions(
        mut self,
        rules: Vec<PursuitCompletion>,
    ) -> Result<Self, Failure> {
        let main = self.catalog.objective_ids(Branch::Main);
        let all: BTreeSet<_> = main
            .iter()
            .copied()
            .chain(self.catalog.objective_ids(Branch::Intro))
            .collect();
        let known = |condition: &nfs_content::progression::conditions::Condition| {
            condition.facts().all(|f| match f {
                Fact::Active(id) | Fact::Completed(id) => all.contains(&id),
                Fact::PositiveInt(id) => self
                    .catalog
                    .definition
                    .branches()
                    .values()
                    .any(|b| b.ints().contains(&id)),
                Fact::MessageRead { .. } => true,
            })
        };
        let mut ids = BTreeSet::new();
        if rules.len() > MAX_PURSUIT_COMPLETIONS
            || rules.windows(2).any(|w| w[0].categories != w[1].categories)
            || rules.iter().any(|r| {
                !main.contains(&r.objective)
                    || !ids.insert(r.objective)
                    || r.categories.is_empty()
                    || r.filters.is_empty()
                    || r.filters.len() > 8
                    || r.gates.len() > 8
                    || r.filters.iter().any(|f| f.tag == ScoreTag::Position)
                    || r.roadblocks.is_some_and(|n| n < 1)
                    || !r.enabled.facts().any(|f| f == Fact::Active(r.objective))
                    || !known(&r.enabled)
                    || !r.gates.iter().all(&known)
            })
        {
            return Err(Failure::ProfileConfig);
        }
        self.pursuit_completions = rules;
        Ok(self)
    }

    /// The objectives one finished pursuit completes, in objective order.
    /// Reporters that are not enabled report nothing; an unknown condition
    /// input fails.
    pub fn pursuit_objectives(
        &self,
        result: &PursuitResult,
        loaded: &Loaded,
    ) -> Result<Vec<u64>, Failure> {
        let mut done = Vec::new();
        for rule in &self.pursuit_completions {
            let requested: BTreeSet<Fact> = rule
                .enabled
                .facts()
                .chain(rule.gates.iter().flat_map(|g| g.facts()))
                .collect();
            let facts = self.condition_facts(&requested, &StateOwners::default(), loaded)?;
            let holds = |c: &nfs_content::progression::conditions::Condition| {
                c.evaluate(|fact| facts.get(&fact).copied())
                    .map_err(|_| Failure::ProfileConfig)
            };
            if !holds(&rule.enabled)? || !rule.passes(|tag| result.score(tag)) {
                continue;
            }
            let mut gates = true;
            for gate in &rule.gates {
                gates &= holds(gate)?;
            }
            let roadblocks = rule
                .roadblocks
                .is_none_or(|n| i64::from(result.roadblocks) >= i64::from(n));
            if gates && roadblocks {
                done.push(rule.objective);
            }
        }
        done.sort_unstable();
        Ok(done)
    }
}

#[cfg(test)]
mod tests;
