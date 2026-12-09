// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The won feedback's choice and the delay it gates, on constructed plans.
use super::*;
use nfs_content::{
    messages::result_latch::Latched,
    progression::{
        conditions::Condition,
        delays::Delay,
        results::{Compare, Requirement},
    },
};
use std::time::Duration;

const LOW: u32 = 11;
const HIGH: u32 = 12;
const OBJ1: u64 = 7;
const DELAY: u64 = 8;

fn plan() -> WonFeedback {
    let won = |hash| Latched {
        hash,
        manager: 3,
        categories: BTreeSet::from([91]),
        details: ("constructed".into(), 0),
        enabled: Condition::all(&[Fact::Active(OBJ1)]).unwrap(),
        requirement: Some(Requirement {
            tag: crate::progression::results::POSITION_TAG.into(),
            any: vec![(Compare::Equal, 1)],
        }),
    };
    WonFeedback {
        manager: 3,
        objective: 9,
        threshold: 100_000,
        won: [won(LOW), won(HIGH)],
        others: [13, 14],
        delay: Delay {
            objective: DELAY,
            duration: Duration::from_secs(10),
        },
    }
}

fn choose(position: i32, rep: i32, active: bool, held: bool) -> Vec<u32> {
    let plans = [plan()];
    chosen(
        &plans,
        &BTreeSet::from([91, 500]),
        position,
        |fact| matches!(fact, Fact::Active(OBJ1)).then_some(active),
        |_| held,
        || Ok(rep),
    )
    .unwrap()
    .into_iter()
    .map(|(hash, _)| hash)
    .collect()
}

/// Installed speed01 #149: a win sends the low-REP member below 100,000
/// total REP and the high-REP member at or above it; nothing else does.
#[test]
fn a_win_sends_the_member_its_rep_selects_and_nothing_else_sends() {
    assert_eq!(choose(1, 99_999, true, false), [LOW]);
    assert_eq!(choose(1, 100_000, true, false), [HIGH]);
    assert_eq!(choose(1, 640_000, true, false), [HIGH]);
    // Not a win (the lost members are not built), a disabled reporter, a
    // member already stored.
    for position in [0, 2, 3, 6] {
        assert!(
            choose(position, 99_999, true, false).is_empty(),
            "{position}"
        );
    }
    assert!(choose(1, 99_999, false, false).is_empty());
    assert!(choose(1, 99_999, true, true).is_empty());
    // Another event's result.
    let plans = [plan()];
    assert!(
        chosen(
            &plans,
            &BTreeSet::from([500]),
            1,
            |_| None,
            |_| false,
            || Ok(0)
        )
        .unwrap()
        .is_empty()
    );
    // Unknown state or REP is an error, not a choice.
    assert!(
        chosen(
            &plans,
            &BTreeSet::from([91]),
            1,
            |_| None,
            |_| false,
            || Ok(0)
        )
        .is_err()
    );
    assert!(
        chosen(
            &plans,
            &BTreeSet::from([91]),
            1,
            |_| Some(true),
            |_| false,
            || Err(replication::Error::Shape)
        )
        .is_err()
    );
}

/// The delay runs its full duration from the first generation that shows
/// it active with a member stored, completes once, and never runs without
/// a member (a lost circuit) or once complete.
#[test]
fn the_delay_runs_only_with_a_member_stored_from_its_first_sight() {
    let plans = [plan()];
    let mut timers = Timers::default();
    // Active, no member stored: held.
    timers
        .reconcile(&plans, 1, 1_000, |_| Some((true, false)), |_| false)
        .unwrap();
    assert!(timers.due(&plans, 100_000, 4).is_empty());
    // The result's commit stores the member at 5,000 ms.
    timers
        .reconcile(&plans, 2, 5_000, |_| Some((true, false)), |_| true)
        .unwrap();
    // A later generation (a message read) keeps the first sight.
    timers
        .reconcile(&plans, 3, 8_000, |_| Some((true, false)), |_| true)
        .unwrap();
    assert!(timers.due(&plans, 14_999, 4).is_empty());
    assert_eq!(timers.due(&plans, 15_000, 4), [DELAY]);
    assert!(timers.due(&plans, 20_000, 4).is_empty(), "queued once");
    // Completed: disarmed.
    timers
        .reconcile(&plans, 4, 15_100, |_| Some((false, true)), |_| true)
        .unwrap();
    assert!(timers.armed.is_empty());
    // No capacity: not queued, due on a later pass.
    let mut timers = Timers::default();
    timers
        .reconcile(&plans, 1, 0, |_| Some((true, false)), |_| true)
        .unwrap();
    assert!(timers.due(&plans, 10_000, 0).is_empty());
    assert_eq!(timers.due(&plans, 10_050, 1), [DELAY]);
    // An unknown objective is an error.
    let mut timers = Timers::default();
    assert!(timers.reconcile(&plans, 1, 0, |_| None, |_| true).is_err());
}
