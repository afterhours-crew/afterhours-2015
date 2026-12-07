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
    pursuits::{FeedbackWhen, PursuitCompletion, ScoreFilter, ScoreTag},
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

/// The completion and phone messages triggered by one objective's result reporter.
#[derive(Debug)]
pub(crate) struct ObjectiveReport {
    pub objective: u64,
    pub completed: bool,
    pub feedback: Vec<(u32, usize)>,
}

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
        let valid_filters = |filters: &[ScoreFilter]| {
            !filters.is_empty()
                && filters.len() <= 8
                && filters.iter().all(|f| f.tag != ScoreTag::Position)
        };
        let mut ids = BTreeSet::new();
        if rules.len() > MAX_PURSUIT_COMPLETIONS
            || rules.windows(2).any(|w| w[0].categories != w[1].categories)
            || rules.iter().any(|r| {
                !main.contains(&r.objective)
                    || !ids.insert(r.objective)
                    || r.categories.is_empty()
                    || !valid_filters(&r.filters)
                    || r.gates.len() > 8
                    || r.feedback.len() > 8
                    || r.feedback.iter().any(|m| match &m.when {
                        FeedbackWhen::Completed => false,
                        FeedbackWhen::Scores(filters) => !valid_filters(filters),
                    })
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
        Ok(self
            .pursuit_reports(result, loaded)?
            .into_iter()
            .filter(|r| r.completed)
            .map(|r| r.objective)
            .collect())
    }

    /// The enabled reporter can send a retry message even if its completion fails.
    pub(crate) fn pursuit_reports(
        &self,
        result: &PursuitResult,
        loaded: &Loaded,
    ) -> Result<Vec<ObjectiveReport>, Failure> {
        let mut reports = Vec::new();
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
            if !holds(&rule.enabled)? {
                continue;
            }
            let mut gates = true;
            for gate in &rule.gates {
                gates &= holds(gate)?;
            }
            let roadblocks = rule
                .roadblocks
                .is_none_or(|n| i64::from(result.roadblocks) >= i64::from(n));
            let completed = gates && roadblocks && rule.passes(|tag| result.score(tag));
            let feedback: Vec<_> = rule
                .feedback
                .iter()
                .filter(|m| match &m.when {
                    FeedbackWhen::Completed => completed,
                    FeedbackWhen::Scores(filters) => filters
                        .iter()
                        .all(|f| result.score(f.tag).is_some_and(|score| f.holds(score))),
                })
                .map(|m| (m.hash, m.manager))
                .collect();
            if completed || !feedback.is_empty() {
                reports.push(ObjectiveReport {
                    objective: rule.objective,
                    completed,
                    feedback,
                });
            }
        }
        reports.sort_by_key(|r| r.objective);
        Ok(reports)
    }
}

#[cfg(test)]
mod tests;
