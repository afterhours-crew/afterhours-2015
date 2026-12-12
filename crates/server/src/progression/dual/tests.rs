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
pub(crate) const SPRINT_LEG: u64 = 42;
pub(crate) const TOUGE_LEG: u64 = u64::MAX;
/// Flat 116 (`build_03_obj03_pho_feedback01_01`).
pub(crate) const FEEDBACK_116: u32 = 869_875_406;

pub(crate) fn rule() -> DualCompletion {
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
        // Flat 116 on the phone manager (installed chapter #66).
        saved_message: (FEEDBACK_116, 113),
    }
}

fn content() -> Content {
    Content::from_json(&combined())
        .unwrap()
        .with_dual_results(vec![rule()])
        .unwrap()
}

/// Objective 30 active (or completed) and the given legs saved.
pub(crate) fn loaded(active: bool, completed: bool, legs: &[(u64, i32)]) -> Loaded {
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

/// The timer's view of `loaded` at `generation`, advanced to `now_ms`: the
/// session's own call (`net/players/objective_timers.rs`) on the two-result
/// definitions.
fn advance(
    content: &Content,
    state: &mut timers::State,
    loaded: &Loaded,
    generation: u64,
    now_ms: u64,
) -> Vec<u64> {
    let restored = content.catalog.restore(loaded, content.settings).unwrap();
    state
        .advance_from(
            &content.timer_definitions(),
            generation,
            None,
            now_ms,
            |id| {
                content.timer_objective_with(
                    id,
                    None,
                    None,
                    |id| restored.branch(Branch::Main).objectives().get(&id).copied(),
                    |id| {
                        [Branch::Main, Branch::Intro]
                            .into_iter()
                            .find_map(|b| restored.branch(b).ints().get(&id).copied())
                    },
                )
            },
            8,
        )
        .unwrap()
}

// Spec: STY-B3D-002
// Spec: STY-B3D-008
#[test]
pub(crate) fn the_session_timer_completes_one_second_after_the_second_leg_in_either_order() {
    let content = content();
    assert!(
        content
            .timer_definitions()
            .iter()
            .any(|d| d.objective == 30 && d.duration == Duration::from_secs(1))
    );
    for (first, second) in [(SPRINT_LEG, TOUGE_LEG), (TOUGE_LEG, SPRINT_LEG)] {
        let mut state = timers::State::default();
        // Nothing saved, then the first leg (generation 2 at 1 s): no timer
        // runs however long the session waits.
        assert!(advance(&content, &mut state, &loaded(true, false, &[]), 1, 0).is_empty());
        let one = loaded(true, false, &[(first, 1)]);
        assert!(advance(&content, &mut state, &one, 2, 1_000).is_empty());
        assert!(advance(&content, &mut state, &one, 2, 60_000).is_empty());
        // The second leg's commit is seen at 61 s: due at 62 s, not before.
        let both = loaded(true, false, &[(first, 1), (second, 1)]);
        assert!(advance(&content, &mut state, &both, 3, 61_000).is_empty());
        assert!(advance(&content, &mut state, &both, 3, 61_999).is_empty());
        assert_eq!(advance(&content, &mut state, &both, 3, 62_000), [30]);
        // Queued once.
        assert!(advance(&content, &mut state, &both, 3, 63_000).is_empty());
    }
    // A single leg saved twice, or a non-positive second value: never due.
    for legs in [
        vec![(SPRINT_LEG, 2)],
        vec![(TOUGE_LEG, 1), (SPRINT_LEG, 0)],
        vec![(TOUGE_LEG, 1), (SPRINT_LEG, -1)],
    ] {
        let mut state = timers::State::default();
        let saved = loaded(true, false, &legs);
        assert!(advance(&content, &mut state, &saved, 1, 0).is_empty());
        assert!(
            advance(&content, &mut state, &saved, 1, 120_000).is_empty(),
            "{legs:?}"
        );
    }
    // Both saved but the objective completed (or inactive): no timer.
    for (active, completed) in [(true, true), (false, false)] {
        let mut state = timers::State::default();
        let both = loaded(active, completed, &[(SPRINT_LEG, 1), (TOUGE_LEG, 1)]);
        assert!(advance(&content, &mut state, &both, 1, 0).is_empty());
        assert!(advance(&content, &mut state, &both, 1, 5_000).is_empty());
    }
}

// Executes: STY-B3D-008
// Spec: STY-B3D-008 (partly: the session's timer state on committed saves; not a connected replay)
#[test]
fn executes_sty_b3d_008() {
    crate::feature_steps::example(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/story/build-03-dual-race.feature"
        )),
        "STY-B3D-008",
        &[
            "Given the driver's session has the combined objective active",
            "When the second leg's save is committed, in either order",
            "Then the server completes the combined objective one second of world time later",
            "Then with only one leg saved the combined objective is never completed",
        ],
        the_session_timer_completes_one_second_after_the_second_leg_in_either_order,
    );
}
