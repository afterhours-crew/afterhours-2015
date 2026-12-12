// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_content::progression::{conditions::Fact, results::Completion};

/// The only score a filtered story completion may compare: the one-based
/// finishing position the owned event computed (installed build01 filters
/// `messagefork_top2ornot` and `messagefork_wonornot`).
pub const POSITION_TAG: &str = "gameplay/scoring/scoretags/positionscoretag";

/// Which version of an event finished, as preparation knows it
/// (`event_logic::Content::played`, from `event_logic::request::story_variant`).
/// A story rule selects by
/// categories alone, and an ordinary event can carry every category of a
/// story rule (installed: `driftcontest_027` holds those of
/// `driftcontest_027_nar`'s `Obj01 Drift Contest`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Played {
    /// A prepared story variant: its rule must be enabled, or the result is
    /// refused.
    Story,
    /// An ordinary event: a matching rule that is not enabled leaves it an
    /// ordinary attempt (EVT-NAR-001; proposal
    /// `ordinary-event-sharing-a-story-category`).
    Ordinary,
}

impl Content {
    pub fn with_objective_results(mut self, rules: Vec<Completion>) -> Result<Self, Failure> {
        let main = self.catalog.objective_ids(Branch::Main);
        let all: BTreeSet<_> = main
            .iter()
            .copied()
            .chain(self.catalog.objective_ids(Branch::Intro))
            .collect();
        let mut ids = BTreeSet::new();
        if rules.len() > 64
            || rules.iter().any(|r| {
                !main.contains(&r.objective)
                    || !ids.insert(r.objective)
                    || r.categories.is_empty()
                    || r.categories.len() > 128
                    || r.requirement
                        .iter()
                        .chain(r.feedback.iter().map(|f| &f.requirement))
                        .any(|q| q.tag != POSITION_TAG || q.any.is_empty() || q.any.len() > 8)
                    || r.feedback.len() > 8
                    || r.speed.as_ref().is_some_and(|gate| {
                        gate.context.is_empty()
                            || gate.context.len() > 128
                            || !gate.threshold().is_finite()
                            || gate.threshold() <= 0.
                    })
                    || !r.enabled.facts().any(|f| f == Fact::Active(r.objective))
                    || r.enabled.facts().any(|f| self.unknown_fact(&all, f))
            })
        {
            return Err(Failure::ProfileConfig);
        }
        self.objective_results = rules;
        Ok(self)
    }

    /// Whether a reporter condition reads an objective or a chapter Int this
    /// catalog does not hold.
    pub(super) fn unknown_fact(&self, objectives: &BTreeSet<u64>, fact: Fact) -> bool {
        match fact {
            Fact::Active(id) | Fact::Completed(id) => !objectives.contains(&id),
            Fact::PositiveInt(id) => !self
                .catalog
                .definition
                .branches()
                .values()
                .any(|b| b.ints().contains(&id)),
            Fact::MessageRead { .. } => false,
        }
    }

    /// Refuse, at load, latched result messages whose reporter condition
    /// reads an objective or a chapter Int outside this catalog, as
    /// `with_objective_results` does for its rules. The session reads the
    /// facts of every latch before it chooses (`result_latch`), so one
    /// unreadable fact would silence all of them with a warning only.
    pub fn check_result_latches(
        &self,
        latches: &[nfs_content::messages::result_latch::Latched],
    ) -> Result<(), Failure> {
        let objectives: BTreeSet<_> = self
            .catalog
            .objective_ids(Branch::Main)
            .into_iter()
            .chain(self.catalog.objective_ids(Branch::Intro))
            .collect();
        if latches
            .iter()
            .flat_map(|latch| latch.enabled.facts())
            .any(|fact| self.unknown_fact(&objectives, fact))
        {
            return Err(Failure::ProfileConfig);
        }
        Ok(())
    }

    /// Attribute an owned completed event using its exact authored categories
    /// and the account's committed conditions. Unknown condition inputs fail;
    /// an inactive story variant is not silently paid as an ordinary attempt.
    /// A filtered objective completes only when the one-based finishing
    /// `position` passes its authored filters; otherwise the attempt is an
    /// ordinary result and the objective stays active (E1026: the drift contest
    /// lost 4th of 4 stayed available; 034_nar's direct reporter completed on
    /// a 2nd place).
    pub fn result_objective(
        &self,
        categories: &BTreeSet<u32>,
        position: i32,
        loaded: &Loaded,
    ) -> Result<Option<u64>, Failure> {
        // The story-variant form: production calls `played_result_objective`
        // with the version that finished.
        self.played_result_objective(Played::Story, categories, position, loaded)
    }

    /// [`Self::result_objective`] for the version that finished: an
    /// ordinary event whose matching rule is not enabled is an ordinary
    /// attempt (`Ok(None)`), not a refusal.
    pub fn played_result_objective(
        &self,
        played: Played,
        categories: &BTreeSet<u32>,
        position: i32,
        loaded: &Loaded,
    ) -> Result<Option<u64>, Failure> {
        self.played_result_objective_at_speed(played, categories, position, None, loaded)
    }

    /// [`Self::played_result_objective`] with the race's highest sampled
    /// speed. A speed-gated rule (installed build02 EventAndGate #103,
    /// `STY-B02-008`) completes only when the finished event holds the
    /// gate's context categories (the narrative event, not the ordinary
    /// one) and that speed passes the gate's `A>=B`; otherwise the result
    /// is an ordinary attempt and the objective stays active.
    pub fn played_result_objective_at_speed(
        &self,
        played: Played,
        categories: &BTreeSet<u32>,
        position: i32,
        top_speed: Option<f32>,
        loaded: &Loaded,
    ) -> Result<Option<u64>, Failure> {
        let Some(rule) = self.active_result_rule(played, categories, loaded)? else {
            return Ok(None);
        };
        if rule
            .requirement
            .as_ref()
            .is_some_and(|requirement| !requirement.accepts(position))
        {
            return Ok(None);
        }
        if let Some(gate) = &rule.speed
            && !(gate.context.is_subset(categories) && top_speed.is_some_and(|s| gate.reached(s)))
        {
            return Ok(None);
        }
        Ok(Some(rule.objective))
    }

    /// The result messages an owned completed event sends for its active
    /// objective, won or lost: each authored feedback whose filters the
    /// one-based `position` passes, as (message hash, manager serializer).
    pub fn result_feedback(
        &self,
        categories: &BTreeSet<u32>,
        position: i32,
        loaded: &Loaded,
    ) -> Result<Vec<(u32, usize)>, Failure> {
        // The story-variant form: production calls `played_result_feedback`
        // with the version that finished.
        self.played_result_feedback(Played::Story, categories, position, loaded)
    }

    /// [`Self::result_feedback`] for the version that finished: an ordinary
    /// event whose matching rule is not enabled sends none of its feedback.
    pub fn played_result_feedback(
        &self,
        played: Played,
        categories: &BTreeSet<u32>,
        position: i32,
        loaded: &Loaded,
    ) -> Result<Vec<(u32, usize)>, Failure> {
        let Some(rule) = self.active_result_rule(played, categories, loaded)? else {
            return Ok(Vec::new());
        };
        Ok(rule
            .feedback
            .iter()
            .filter(|f| f.requirement.accepts(position))
            .map(|f| (f.hash, f.manager))
            .collect())
    }

    fn active_result_rule(
        &self,
        played: Played,
        categories: &BTreeSet<u32>,
        loaded: &Loaded,
    ) -> Result<Option<&Completion>, Failure> {
        let selected: Vec<_> = self
            .objective_results
            .iter()
            .filter(|r| r.categories.is_subset(categories))
            .collect();
        let [rule] = selected.as_slice() else {
            return if selected.is_empty() {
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
                Played::Story => Err(Failure::ProfileConfig),
                Played::Ordinary => Ok(None),
            };
        }
        Ok(Some(rule))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progression::tests::{combined, local, tables};
    use nfs_content::progression::conditions::Condition;
    /// A latched result message is refused at load when its reporter
    /// condition reads an objective or a chapter Int the catalog does not
    /// hold (#409; the test catalog holds objectives 10, 20, 30 and Int 42).
    #[test]
    fn a_result_latch_reading_state_outside_the_catalog_is_refused_at_load() {
        use nfs_content::messages::result_latch::Latched;
        let content = Content::from_json(&combined()).unwrap();
        let latch = |facts: &[Fact]| Latched {
            hash: 1,
            manager: 3,
            categories: BTreeSet::from([91]),
            details: ("constructed".into(), 0),
            enabled: Condition::all(facts).unwrap(),
            requirement: None,
        };
        assert!(content.check_result_latches(&[]).is_ok());
        assert!(
            content
                .check_result_latches(&[
                    latch(&[Fact::Active(30)]),
                    latch(&[Fact::Completed(10), Fact::PositiveInt(42)]),
                ])
                .is_ok()
        );
        for unknown in [Fact::Active(31), Fact::Completed(31), Fact::PositiveInt(99)] {
            assert!(
                matches!(
                    content.check_result_latches(&[
                        latch(&[Fact::Active(30)]),
                        latch(&[Fact::Active(30), unknown]),
                    ]),
                    Err(Failure::ProfileConfig)
                ),
                "{unknown:?}"
            );
        }
    }
    #[test]
    fn integer_condition_reads_only_known_saved_values_and_preserves_sign() {
        let make = |id| {
            Content::from_json(&combined())
                .unwrap()
                .with_objective_results(vec![Completion {
                    objective: 30,
                    categories: BTreeSet::from([71]),
                    details: ("constructed".into(), 0),
                    enabled: Condition::all(&[Fact::Active(30), Fact::PositiveInt(id)]).unwrap(),
                    requirement: None,
                    speed: None,
                    feedback: Vec::new(),
                }])
        };
        assert!(make(99).is_err());
        let content = make(42).unwrap();
        for value in [None, Some(-1), Some(0), Some(1), Some(i32::MAX)] {
            let (_, _, mut snapshot) = local();
            for id in [10, 20, 30] {
                snapshot.tables.get_mut(&OBJECTIVES).unwrap().rows.insert(
                    id,
                    BTreeMap::from([
                        (ACTIVE, Value::Int(i32::from(id == 30))),
                        (COMPLETED, Value::Int(i32::from(id != 30))),
                    ]),
                );
            }
            if let Some(value) = value {
                snapshot
                    .tables
                    .get_mut(&VALUES)
                    .unwrap()
                    .rows
                    .insert(42, BTreeMap::from([(INTS, Value::Int(value))]));
            }
            let loaded = tables().view(&snapshot).unwrap();
            let result = content.result_objective(&BTreeSet::from([71]), 1, &loaded);
            if value.is_some_and(|v| v > 0) {
                assert_eq!(result.unwrap(), Some(30));
            } else {
                assert!(result.is_err());
            }
        }
    }
    /// CONSTRUCTED categories (the installed reader's shape, build02 #103):
    /// a speed-gated rule completes only when the finished event holds the
    /// gate's context categories AND the sampled speed passes `A>=B`. An
    /// event carrying the result reporter's category but not the context's
    /// (the narrative context reporter #127) is an ordinary attempt even
    /// at speed; no speed sample is never enough.
    // Spec: STY-B02-009
    #[test]
    fn a_speed_gated_result_needs_the_context_category_and_the_speed() {
        use nfs_content::progression::results::SpeedGate;
        let content = Content::from_json(&combined())
            .unwrap()
            .with_objective_results(vec![Completion {
                objective: 30,
                categories: BTreeSet::from([71]),
                details: ("constructed".into(), 0),
                enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
                requirement: None,
                speed: Some(SpeedGate {
                    threshold_bits: 67.056_f32.to_bits(),
                    context: BTreeSet::from([72]),
                    leave_reset: std::time::Duration::from_secs(5),
                }),
                feedback: Vec::new(),
            }])
            .unwrap();
        let (_, _, mut snapshot) = local();
        for id in [10, 20, 30] {
            snapshot.tables.get_mut(&OBJECTIVES).unwrap().rows.insert(
                id,
                BTreeMap::from([
                    (ACTIVE, Value::Int(i32::from(id == 30))),
                    (COMPLETED, Value::Int(i32::from(id != 30))),
                ]),
            );
        }
        let loaded = tables().view(&snapshot).unwrap();
        let outcome = |categories: &[u32], speed: Option<f32>| {
            content
                .played_result_objective_at_speed(
                    Played::Story,
                    &categories.iter().copied().collect(),
                    1,
                    speed,
                    &loaded,
                )
                .unwrap()
        };
        assert_eq!(outcome(&[71, 72], Some(67.0625)), Some(30));
        assert_eq!(outcome(&[71], Some(67.0625)), None, "outside the context");
        assert_eq!(
            outcome(&[71, 72], Some(67.031_25)),
            None,
            "codec-rounded 67.056"
        );
        assert_eq!(outcome(&[71, 72], None), None, "no speed sampled");
        assert_eq!(
            content
                .result_objective(&BTreeSet::from([71, 72]), 1, &loaded)
                .unwrap(),
            None,
            "the speedless form never completes a speed gate"
        );
    }
    /// Story attribution per authored result path (installed build01): the
    /// direct sprint reporters complete on any finish (E1026: 034_nar
    /// advanced from a 2nd place), the drift contest's `messagefork_top2ornot`
    /// completes on position 1 or 2 only (E1026: a 4th of 4 left 029_nar
    /// available, the win completed it) and `messagefork_wonornot` on a win.
    #[test]
    fn story_attribution_follows_each_authored_result_path() {
        use nfs_content::progression::results::{Compare, Feedback, Requirement};
        let rule = |requirement: Option<Vec<(Compare, i32)>>| {
            Content::from_json(&combined())
                .unwrap()
                .with_objective_results(vec![Completion {
                    objective: 30,
                    categories: BTreeSet::from([71]),
                    details: ("constructed".into(), 0),
                    enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
                    requirement: requirement.map(|any| Requirement {
                        tag: POSITION_TAG.into(),
                        any,
                    }),
                    // Obj04's two result messages: good for 1st or 2nd.
                    speed: None,
                    feedback: vec![
                        Feedback {
                            hash: 0x135,
                            manager: 4,
                            requirement: Requirement {
                                tag: POSITION_TAG.into(),
                                any: vec![(Compare::Equal, 1), (Compare::Equal, 2)],
                            },
                        },
                        Feedback {
                            hash: 0x126,
                            manager: 4,
                            requirement: Requirement {
                                tag: POSITION_TAG.into(),
                                any: vec![(Compare::GreaterOrEqual, 3)],
                            },
                        },
                    ],
                }])
                .unwrap()
        };
        let (_, _, mut snapshot) = local();
        for id in [10, 20, 30] {
            snapshot.tables.get_mut(&OBJECTIVES).unwrap().rows.insert(
                id,
                BTreeMap::from([
                    (ACTIVE, Value::Int(i32::from(id == 30))),
                    (COMPLETED, Value::Int(i32::from(id != 30))),
                ]),
            );
        }
        let loaded = tables().view(&snapshot).unwrap();
        let outcomes = |content: &Content| -> Vec<Option<u64>> {
            (1..=4)
                .map(|position| {
                    content
                        .result_objective(&BTreeSet::from([71]), position, &loaded)
                        .unwrap()
                })
                .collect()
        };
        // Sprint story (direct reporter): lost and won both complete.
        assert_eq!(outcomes(&rule(None)), [Some(30); 4]);
        // Drift contest story (top 2): the win and 2nd complete; 3rd/4th do not.
        assert_eq!(
            outcomes(&rule(Some(vec![(Compare::Equal, 1), (Compare::Equal, 2)]))),
            [Some(30), Some(30), None, None]
        );
        // Result messages follow the position on either path.
        let messages: Vec<_> = (1..=4)
            .map(|position| {
                rule(None)
                    .result_feedback(&BTreeSet::from([71]), position, &loaded)
                    .unwrap()
            })
            .collect();
        assert_eq!(
            messages,
            [
                vec![(0x135, 4)],
                vec![(0x135, 4)],
                vec![(0x126, 4)],
                vec![(0x126, 4)]
            ]
        );
        assert!(
            rule(None)
                .result_feedback(&BTreeSet::from([72]), 1, &loaded)
                .unwrap()
                .is_empty()
        );
        // Won-or-not: only the win.
        assert_eq!(
            outcomes(&rule(Some(vec![(Compare::Equal, 1)]))),
            [Some(30), None, None, None]
        );
        // Another score tag has no owned source: refused at preparation.
        assert!(
            Content::from_json(&combined())
                .unwrap()
                .with_objective_results(vec![Completion {
                    objective: 30,
                    categories: BTreeSet::from([71]),
                    details: ("constructed".into(), 0),
                    enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
                    requirement: Some(Requirement {
                        tag: "gameplay/scoring/scoretags/driftscoretag".into(),
                        any: vec![(Compare::Greater, 1)],
                    }),
                    speed: None,
                    feedback: Vec::new(),
                }])
                .is_err()
        );
    }
}
