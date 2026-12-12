// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! CONSTRUCTED: the installed shape (`persisterdualevent`, two legs, a 1 s
//! delay) on the test catalog (main objective 30, Ints 42 and u64::MAX).
use super::*;
use crate::progression::tests::{combined, local, tables};
use nfs_content::progression::{
    conditions::Condition,
    results::{DualCompletion, DualLeg},
};
use std::time::Duration;

const SPRINT: u32 = 71;
const TOUGE: u32 = 72;
const SPRINT_LEG: u64 = 42;
const TOUGE_LEG: u64 = u64::MAX;

fn rule() -> DualCompletion {
    DualCompletion {
        objective: 30,
        enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
        legs: [
            DualLeg {
                categories: BTreeSet::from([SPRINT]),
                details: ("constructed".into(), 34),
                integer: SPRINT_LEG,
            },
            DualLeg {
                categories: BTreeSet::from([TOUGE]),
                details: ("constructed".into(), 32),
                integer: TOUGE_LEG,
            },
        ],
        delay: Duration::from_secs(1),
    }
}

fn content() -> Content {
    Content::from_json(&combined())
        .unwrap()
        .with_dual_results(vec![rule()])
        .unwrap()
}

/// Objective 30 active (or completed) and the given legs saved.
fn loaded(active: bool, completed: bool, legs: &[(u64, i32)]) -> Loaded {
    let (_, _, mut snapshot) = local();
    for id in [10, 20, 30] {
        let (a, c) = if id == 30 {
            (active, completed)
        } else {
            (false, true)
        };
        snapshot.tables.get_mut(&OBJECTIVES).unwrap().rows.insert(
            id,
            BTreeMap::from([
                (ACTIVE, Value::Int(i32::from(a))),
                (COMPLETED, Value::Int(i32::from(c))),
            ]),
        );
    }
    for &(id, value) in legs {
        snapshot
            .tables
            .get_mut(&VALUES)
            .unwrap()
            .rows
            .insert(id, BTreeMap::from([(INTS, Value::Int(value))]));
    }
    tables().view(&snapshot).unwrap()
}

// Spec: STY-B3D-001
#[test]
pub(crate) fn each_narrative_leg_saves_its_own_integer_while_the_objective_is_open() {
    let content = content();
    let open = loaded(true, false, &[]);
    for (category, integer) in [(SPRINT, SPRINT_LEG), (TOUGE, TOUGE_LEG)] {
        assert_eq!(
            content
                .saved_leg(
                    results::Played::Story,
                    &BTreeSet::from([category, 5]),
                    &open
                )
                .unwrap(),
            Some(SavedLeg {
                objective: 30,
                integer
            })
        );
    }
    assert_eq!(SAVED_LEG, 1);
}

// Spec: STY-B3D-002
#[test]
pub(crate) fn completion_is_due_only_once_both_legs_are_saved_in_either_order() {
    let content = content();
    // Neither, one leg, a repeated first leg: nothing due.
    for legs in [
        vec![],
        vec![(SPRINT_LEG, 1)],
        vec![(TOUGE_LEG, 1)],
        vec![(SPRINT_LEG, 2)],
        vec![(SPRINT_LEG, 1), (TOUGE_LEG, 0)],
        vec![(SPRINT_LEG, 1), (TOUGE_LEG, -1)],
    ] {
        assert_eq!(
            content
                .dual_completions_due(&loaded(true, false, &legs))
                .unwrap(),
            [],
            "{legs:?}"
        );
    }
    // Both, in either order of saving: due after the authored 1 s.
    for legs in [
        vec![(SPRINT_LEG, 1), (TOUGE_LEG, 1)],
        vec![(TOUGE_LEG, 1), (SPRINT_LEG, 1)],
    ] {
        assert_eq!(
            content
                .dual_completions_due(&loaded(true, false, &legs))
                .unwrap(),
            [(30, Duration::from_secs(1))],
            "{legs:?}"
        );
    }
    // Already completed, or not active: never due again.
    let both = [(SPRINT_LEG, 1), (TOUGE_LEG, 1)];
    assert_eq!(
        content
            .dual_completions_due(&loaded(true, true, &both))
            .unwrap(),
        []
    );
    assert_eq!(
        content
            .dual_completions_due(&loaded(false, false, &both))
            .unwrap(),
        []
    );
}

// Spec: STY-B3D-003
#[test]
pub(crate) fn ordinary_and_prestige_variants_save_no_leg() {
    let content = content();
    let open = loaded(true, false, &[]);
    // The ordinary and Prestige events hold neither leg's category.
    for categories in [BTreeSet::new(), BTreeSet::from([5, 6])] {
        for played in [results::Played::Story, results::Played::Ordinary] {
            assert_eq!(content.saved_leg(played, &categories, &open).unwrap(), None);
        }
    }
    // An ordinary event that matches a leg while the gate is closed is an
    // ordinary attempt; a story variant with a closed gate is refused.
    let closed = loaded(false, false, &[]);
    let sprint = BTreeSet::from([SPRINT]);
    assert_eq!(
        content
            .saved_leg(results::Played::Ordinary, &sprint, &closed)
            .unwrap(),
        None
    );
    assert!(
        content
            .saved_leg(results::Played::Story, &sprint, &closed)
            .is_err()
    );
    // One event holding both legs' categories is ambiguous: refused.
    assert!(
        content
            .saved_leg(
                results::Played::Story,
                &BTreeSet::from([SPRINT, TOUGE]),
                &open
            )
            .is_err()
    );
}

// Spec: STY-B3D-004
#[test]
pub(crate) fn dual_rules_outside_the_catalog_or_with_shared_legs_are_refused() {
    let refuse = |change: &dyn Fn(&mut DualCompletion)| {
        let mut r = rule();
        change(&mut r);
        assert!(
            Content::from_json(&combined())
                .unwrap()
                .with_dual_results(vec![r.clone()])
                .is_err(),
            "{r:?}"
        );
    };
    refuse(&|r| r.legs[0].integer = 99);
    refuse(&|r| r.legs[1].integer = SPRINT_LEG);
    refuse(&|r| r.legs[1].categories = BTreeSet::from([SPRINT, TOUGE]));
    refuse(&|r| r.legs[0].categories = BTreeSet::new());
    refuse(&|r| r.objective = 10);
    // A non-main (intro) objective whose gate reads its own activation: only
    // the main-branch rule refuses it.
    refuse(&|r| {
        r.objective = 10;
        r.enabled = Condition::all(&[Fact::Active(10)]).unwrap();
    });
    refuse(&|r| r.enabled = Condition::all(&[Fact::Active(20)]).unwrap());
    refuse(&|r| r.enabled = Condition::all(&[Fact::Active(30), Fact::Active(31)]).unwrap());
    refuse(&|r| r.delay = Duration::ZERO);
    // Two rules for one objective.
    assert!(
        Content::from_json(&combined())
            .unwrap()
            .with_dual_results(vec![rule(), rule()])
            .is_err()
    );
    assert!(
        Content::from_json(&combined())
            .unwrap()
            .with_dual_results(vec![rule()])
            .is_ok()
    );
}
