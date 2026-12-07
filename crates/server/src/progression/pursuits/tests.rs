// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::progression::tests::{combined, local, tables};
use crate::pursuit::Outcome;
use nfs_content::progression::conditions::Condition;
use nfs_content::progression::pursuits::ScoreFilter;
use nfs_content::progression::results::Compare;

fn filter(tag: ScoreTag, op: Compare, value: i32) -> ScoreFilter {
    ScoreFilter { tag, op, value }
}
/// Constructed contracts in the installed shapes, on the constructed
/// catalog's main objective 30: the 2-minute chase (escaped, time >= 120)
/// and the roadblock objective (escaped, at least two roadblocks).
fn chase(gates: Vec<Condition>, roadblocks: Option<i32>) -> PursuitCompletion {
    PursuitCompletion {
        objective: 30,
        categories: BTreeSet::from([71]),
        enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
        filters: vec![
            filter(ScoreTag::PursuitResult, Compare::GreaterOrEqual, 3),
            filter(ScoreTag::Time, Compare::GreaterOrEqual, 120),
        ],
        gates,
        roadblocks,
        feedback: Vec::new(),
    }
}
fn result(outcome: Outcome, seconds: f64, roadblocks: u32) -> PursuitResult {
    PursuitResult {
        outcome,
        total_fine: 2340,
        created: 823.681,
        activated: Some(832.583),
        ended: 823.681 + seconds,
        roadblocks,
        heat: 3,
        rep: 1840,
    }
}
/// A save where objective 30 is active (or not) after 10 and 20 completed.
fn loaded_with(active: bool) -> Loaded {
    let (_, _, mut snapshot) = local();
    for id in [10, 20, 30] {
        snapshot.tables.get_mut(&OBJECTIVES).unwrap().rows.insert(
            id,
            BTreeMap::from([
                (ACTIVE, Value::Int(i32::from(id == 30 && active))),
                (COMPLETED, Value::Int(i32::from(id != 30))),
            ]),
        );
    }
    tables().view(&snapshot).unwrap()
}

/// drag ep2: an escape after 169.4 s completes the 2-minute chase; a 119 s
/// escape, a bust, or the same escape while the objective is inactive do
/// not (outlaw01 Obj02: escaped and time >= 120, reporter enabled while
/// active).
// Spec: PUR-OBJ-GATE-001 (partly: only a constructed contract of the 2-minute shape is tried with its objective inactive; the fines, 2,500 and roadblock objectives are not.)
// Spec: PUR-OBJ-TIME-001 (partly: the contract is built in the test (objective 30, no invitation condition), not the installed 2-minute objective; asserts the objective is returned for completion, not that the story completes it.)
// Spec: PUR-OBJ-TIME-002 (partly: a constructed contract, tried with 119.9 s; 'stays active' is not asserted.)
// Spec: PUR-OBJ-TIME-003 (partly: a constructed contract, not the installed 2-minute objective; 'stays active' is not asserted.)
// Spec: PUR-OBJ-TIME-004 (partly: a constructed contract, not the installed 2-minute objective; the surrendered result is tried at 169.4 s and 'stays active' is not asserted.)
#[test]
fn an_escape_completes_the_chase_only_when_every_filter_passes() {
    let content = Content::from_json(&combined())
        .unwrap()
        .with_pursuit_completions(vec![chase(Vec::new(), None)])
        .unwrap();
    let loaded = loaded_with(true);
    let objectives = |r: PursuitResult| content.pursuit_objectives(&r, &loaded).unwrap();
    assert_eq!(objectives(result(Outcome::Evaded, 169.4, 0)), [30]);
    assert!(objectives(result(Outcome::Evaded, 119.9, 0)).is_empty());
    assert!(objectives(result(Outcome::Busted, 169.4, 0)).is_empty());
    assert!(objectives(result(Outcome::Surrendered, 169.4, 0)).is_empty());
    let inactive = loaded_with(false);
    assert!(
        content
            .pursuit_objectives(&result(Outcome::Evaded, 169.4, 0), &inactive)
            .unwrap()
            .is_empty()
    );
}

/// MRO ep3: outlaw02's roadblock gate opens at two smashed roadblocks; a
/// gate condition that does not hold blocks the completion.
// Spec: PUR-OBJ-RBL-001 (partly: the contract is built in the test (objective 30, minimum 2, no invitation condition), not the installed roadblock objective; asserts the objective is returned for completion, not that the story completes it.)
// Spec: PUR-OBJ-RBL-002 (partly: a constructed contract; 'stays active' is not asserted.)
// Spec: PUR-OBJ-RBL-003 (partly: a constructed contract, not the installed roadblock objective.)
#[test]
fn roadblocks_and_gates_hold_back_a_passing_result() {
    let loaded = loaded_with(true);
    let roadblocks = Content::from_json(&combined())
        .unwrap()
        .with_pursuit_completions(vec![chase(Vec::new(), Some(2))])
        .unwrap();
    for (smashed, expected) in [(0, false), (1, false), (2, true), (3, true)] {
        let done = roadblocks
            .pursuit_objectives(&result(Outcome::Evaded, 298.0, smashed), &loaded)
            .unwrap();
        assert_eq!(done == [30], expected, "{smashed}");
    }
    let closed = Content::from_json(&combined())
        .unwrap()
        .with_pursuit_completions(vec![chase(
            vec![Condition::all(&[Fact::Active(30), Fact::Completed(30)]).unwrap()],
            None,
        )])
        .unwrap();
    assert!(
        closed
            .pursuit_objectives(&result(Outcome::Evaded, 169.4, 0), &loaded)
            .unwrap()
            .is_empty()
    );
}

/// A loss reply has its own filters. The completion reply remains behind
/// the objective's roadblock gate even when all of the score filters pass.
#[test]
fn the_completion_gate_does_not_decide_whether_to_send_a_retry() {
    use nfs_content::progression::pursuits::{FeedbackWhen, PursuitFeedback};
    let mut rule = chase(vec![], Some(2));
    rule.feedback = vec![
        PursuitFeedback {
            when: FeedbackWhen::Completed,
            hash: 11,
            manager: 4,
        },
        PursuitFeedback {
            when: FeedbackWhen::Scores(vec![filter(
                ScoreTag::PursuitResult,
                Compare::LessOrEqual,
                2,
            )]),
            hash: 12,
            manager: 3,
        },
    ];
    let content = Content::from_json(&combined())
        .unwrap()
        .with_pursuit_completions(vec![rule])
        .unwrap();
    let loaded = loaded_with(true);
    for (outcome, roadblocks, completed, feedback) in [
        (Outcome::Busted, 2, false, vec![(12, 3)]),
        (Outcome::Surrendered, 0, false, vec![(12, 3)]),
        (Outcome::Evaded, 2, true, vec![(11, 4)]),
    ] {
        let reports = content
            .pursuit_reports(&result(outcome, 130.0, roadblocks), &loaded)
            .unwrap();
        assert_eq!(reports.len(), 1);
        assert_eq!(
            (reports[0].completed, &reports[0].feedback),
            (completed, &feedback)
        );
    }
    assert!(
        content
            .pursuit_reports(&result(Outcome::Evaded, 130.0, 1), &loaded)
            .unwrap()
            .is_empty()
    );
    assert!(
        content
            .pursuit_reports(&result(Outcome::Busted, 130.0, 2), &loaded_with(false))
            .unwrap()
            .is_empty()
    );
}

/// Contracts the session cannot evaluate, or that are not pursuit
/// contracts, refuse at start.
#[test]
fn malformed_pursuit_contracts_refuse() {
    let attach = |rules: Vec<PursuitCompletion>| {
        Content::from_json(&combined())
            .unwrap()
            .with_pursuit_completions(rules)
    };
    let mut position = chase(Vec::new(), None);
    position.filters = vec![filter(ScoreTag::Position, Compare::Equal, 1)];
    let mut unknown = chase(Vec::new(), None);
    unknown.objective = 31;
    let mut not_own = chase(Vec::new(), None);
    not_own.enabled = Condition::all(&[Fact::Completed(20)]).unwrap();
    let mut unknown_gate = chase(Vec::new(), None);
    unknown_gate.gates = vec![Condition::all(&[Fact::Active(99)]).unwrap()];
    let mut other_details = chase(Vec::new(), None);
    other_details.categories = BTreeSet::from([72]);
    for (i, rules) in [
        vec![position],
        vec![unknown],
        vec![not_own],
        vec![unknown_gate],
        vec![chase(Vec::new(), Some(0))],
        vec![chase(Vec::new(), None), chase(Vec::new(), None)],
        vec![chase(Vec::new(), None), other_details],
    ]
    .into_iter()
    .enumerate()
    {
        assert!(attach(rules).is_err(), "case {i}");
    }
    assert!(attach(Vec::new()).is_ok());
}

/// The startup path (`cli.rs`): the installed contracts of
/// [`PURSUIT_OBJECTIVES`] compile and attach to the installed progression
/// content, one per objective.
#[test]
fn installed_pursuit_contracts_attach_to_the_installed_progression() {
    let Some(mut installed) = crate::event_logic::installed_tests::installed() else {
        return;
    };
    let rules = installed
        .index
        .pursuit_completions(&PURSUIT_OBJECTIVES.into_iter().collect())
        .unwrap();
    let content = Content::load(&installed.generated.progression_content)
        .unwrap()
        .with_pursuit_completions(rules)
        .unwrap();
    let objectives: BTreeSet<u64> = content
        .pursuit_completions
        .iter()
        .map(|r| r.objective)
        .collect();
    assert_eq!(objectives, PURSUIT_OBJECTIVES.into_iter().collect());
    // The outlaw timers the session runs, and FMVGate behind StyleFMV01's
    // completion, attach to the same installed progression.
    let mut delays = Vec::new();
    for (chapter, ids) in crate::messages::runtime_story_delays() {
        delays.extend(
            installed
                .index
                .objective_delays(chapter, &ids.iter().copied().collect())
                .unwrap(),
        );
    }
    let gated = installed
        .index
        .objective_gated_delays(&crate::messages::GATED_DELAYS.into_iter().collect())
        .unwrap();
    let content = content
        .with_objective_delays(delays)
        .unwrap()
        .with_gated_delays(gated)
        .unwrap();
    assert_eq!(
        content
            .gated_delays
            .iter()
            .map(|g| (g.objective, g.opener, g.duration.as_secs()))
            .collect::<Vec<_>>(),
        [(2_703_073_839_509_526_730, 2_805_556_753_615_123_311, 180)]
    );
}
