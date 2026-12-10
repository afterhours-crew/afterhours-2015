// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! speed01's `messagefork_wonorlostandrep` #9 read from the installation
//! (gated on `AFTERHOURS_GAME_DIR`; without it each test returns early).
//! READ and OBSERVED rows as cited in the module documentation.
use super::*;
use crate::{Options, assets::AssetIndex, installed_fixture};
use std::collections::BTreeSet;

const CHAPTER: &str = "gameplay/progression/missionchapters/speed01";
const OBJ2: u64 = 2_710_825_135_862_089_248;
const OBJ04_DELAY: u64 = 2_671_219_301_344_951_271;
const OBJ4: u64 = 2_591_004_273_022_961_589;
const MESSAGES: &str = "gameplay/progression/messages/";
const MEMBERS: [&str; 4] = [
    "gameplay/progression/messages/speed_01_obj04_pho_invite_won_lowrep_01",
    "gameplay/progression/messages/speed_01_obj04_pho_invite_won_highrep_01",
    "gameplay/progression/messages/speed_01_obj04_pho_invite_lost_lowrep_01",
    "gameplay/progression/messages/speed_01_obj04_pho_invite_lost_highrep_01",
];

fn open() -> Option<AssetIndex> {
    let dir = installed_fixture::game_dir()?;
    Some(AssetIndex::open(&dir, &Options::default()).unwrap())
}

fn fork(index: &mut AssetIndex) -> ResultFork {
    let [delay] = index
        .objective_delays(CHAPTER, &BTreeSet::from([OBJ04_DELAY]))
        .unwrap()[..]
    else {
        panic!("one delay")
    };
    index.result_fork_messages(MEMBERS, delay).unwrap()
}

/// Fork #9: the four Obj4 invitations, threshold Int #125 = 100,000 on the
/// total REP, won == 1 and lost != 1 on sprint reporter #173 (the reporter
/// that completes Obj2), `Obj04 Delay` (#98, 5 s) before `Obj4` (#181).
#[test]
fn installed_speed01_fork_9_reads_both_branches_and_the_threshold() {
    let Some(mut index) = open() else {
        return;
    };
    let plan = fork(&mut index);
    let catalog = index.message_catalog().unwrap();
    let name = |hash: u32| {
        let m = catalog.by_hash(hash).unwrap();
        (m.name.trim_start_matches(MESSAGES).to_owned(), m.flat)
    };
    assert_eq!(
        plan.members.map(|h| name(h).0),
        MEMBERS.map(|m| m.trim_start_matches(MESSAGES).to_owned())
    );
    // OBSERVED spike-easy 984132: the lost at-or-above member is flat 395.
    // INFERRED (the add's bits hold 395, not traced): spike-easy 984132's
    // add is the lost at-or-above member, flat 395.
    assert_eq!(name(plan.members[3]).1, 395);
    assert_eq!(plan.threshold, 100_000);
    assert_eq!(plan.objective, OBJ4);
    // The delay is the caller's input (`fork` above): its duration is read
    // by `objective_delays`, its objective is checked by the reader to
    // activate `Obj4` (a wrong one is refused, the test below).
    assert_eq!(
        (plan.delay.objective, plan.delay.duration),
        (OBJ04_DELAY, Duration::from_secs(5))
    );
    assert_eq!(plan.manager, index.message_managers().unwrap().normal);
    assert_eq!(plan.lost.hash, plan.members[3]);
    assert_eq!(
        plan.lost.requirement.as_ref().unwrap().any,
        [(Compare::NotEqual, 1)]
    );
    assert_eq!(plan.won.any, [(Compare::Equal, 1)]);
    assert_eq!(plan.won.tag, plan.lost.requirement.as_ref().unwrap().tag);
    // The same reporter as Obj2's completion: same categories and enable.
    let rule = index
        .objective_results(&BTreeSet::from([OBJ2]))
        .unwrap()
        .remove(0);
    assert_eq!(plan.lost.categories, rule.categories);
    assert_eq!(plan.lost.enabled, rule.enabled);
    assert!(plan.fallback > Duration::ZERO);
}

/// The installed choice for every branch and REP side, and the one member
/// the server builds: lost at or above 100,000 (official third place, flat
/// 395). Won and lost below are held (no official row).
#[test]
fn installed_speed01_fork_9_builds_only_the_observed_member() {
    let Some(mut index) = open() else {
        return;
    };
    let plan = fork(&mut index);
    assert_eq!(plan.branch(1), Some(Branch::Won));
    for place in [2, 3, 7] {
        assert_eq!(plan.branch(place), Some(Branch::Lost), "{place}");
    }
    let [won_low, won_high, lost_low, lost_high] = plan.members;
    assert_eq!(plan.installed(Branch::Won, 99_999), won_low);
    assert_eq!(plan.installed(Branch::Won, 100_000), won_high);
    assert_eq!(plan.installed(Branch::Lost, 99_999), lost_low);
    assert_eq!(plan.installed(Branch::Lost, 100_000), lost_high);
    assert_eq!(plan.built(Branch::Lost, 100_000), Some(lost_high));
    assert_eq!(plan.built(Branch::Lost, 250_000), Some(lost_high));
    assert_eq!(plan.built(Branch::Lost, 99_999), None);
    assert_eq!(plan.built(Branch::Won, 100_000), None);
    assert_eq!(plan.built(Branch::Won, 99_999), None);
}

/// A selection in another order is refused: the reader checks each member's
/// place in the fork, not only the group.
#[test]
fn installed_speed01_fork_9_refuses_swapped_branches() {
    let Some(mut index) = open() else {
        return;
    };
    let [delay] = index
        .objective_delays(CHAPTER, &BTreeSet::from([OBJ04_DELAY]))
        .unwrap()[..]
    else {
        panic!("one delay")
    };
    let [a, b, c, d] = MEMBERS;
    for swapped in [[c, b, a, d], [a, b, d, c], [b, a, c, d]] {
        assert!(
            index.result_fork_messages(swapped, delay).is_err(),
            "{swapped:?}"
        );
    }
}

/// A delay whose completion does not activate `Obj4` is refused: `Obj2`
/// (whose completion activates `Obj04 Delay`, not `Obj4`) and `Obj4`
/// itself. The installed `Obj04 Delay` is accepted (the tests above).
#[test]
fn installed_speed01_fork_9_refuses_a_delay_that_does_not_activate_obj4() {
    let Some(mut index) = open() else {
        return;
    };
    for objective in [OBJ2, OBJ4] {
        let wrong = Delay {
            objective,
            duration: Duration::from_secs(7),
        };
        assert!(
            index.result_fork_messages(MEMBERS, wrong).is_err(),
            "{objective}"
        );
    }
}
