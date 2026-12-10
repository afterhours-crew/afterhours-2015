// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! speed01 fork #9 in the phone content the server's start assembles
//! (`installed`, called by `cli.rs`), and the conditional group the account
//! worker accepts its members through (`delay_invitation_hashes`). Gated on
//! `AFTERHOURS_GAME_DIR`; without it each test returns early.
use super::*;
use nfs_content::{Options, assets::AssetIndex};
use std::{collections::BTreeSet, path::Path};

const OBJ2: u64 = 2_710_825_135_862_089_248;
const OBJ04_DELAY: u64 = 2_671_219_301_344_951_271;
const OBJ4: u64 = 2_591_004_273_022_961_589;

fn open() -> Option<AssetIndex> {
    let dir = nfs_content::installed_fixture::game_dir()?;
    Some(AssetIndex::open(Path::new(&dir), &Options::default()).unwrap())
}

/// The start's assembly carries exactly the forks of [`RESULT_FORKS`], each
/// read again on its own: removing `.with_result_forks(..)` leaves the
/// content's list empty and fails here.
#[test]
fn the_start_assembly_carries_speed01_fork_9() {
    let Some(mut index) = open() else {
        return;
    };
    let content = installed(&mut index).unwrap();
    let expected: Vec<_> = RESULT_FORKS
        .iter()
        .map(|(chapter, members, delay)| {
            let [delay] = index
                .objective_delays(chapter, &BTreeSet::from([*delay]))
                .unwrap()[..]
            else {
                panic!("one result fork delay in {chapter}")
            };
            index.result_fork_messages(*members, delay).unwrap()
        })
        .collect();
    assert_eq!(expected.len(), 1);
    assert_eq!(
        (expected[0].objective, expected[0].delay.objective),
        (OBJ4, OBJ04_DELAY)
    );
    assert_eq!(content.result_forks, expected);
}

/// The worker accepts each of the fork's four members for `Obj4` as one
/// conditional group (at most one stored), and nothing for another
/// objective: removing the fork's chain from `conditional_hashes` fails
/// here.
#[test]
fn the_fork_members_are_one_conditional_group_of_obj4() {
    let Some(mut index) = open() else {
        return;
    };
    let content = installed(&mut index).unwrap();
    let members = content.result_forks[0].members;
    assert_eq!(
        content.conditional_hashes(OBJ4, Manager::Normal),
        Some(members.to_vec())
    );
    assert_eq!(content.conditional_hashes(OBJ4, Manager::Underground), None);
    assert!(
        content
            .conditional_hashes(OBJ2, Manager::Normal)
            .is_none_or(|hashes| members.iter().all(|m| !hashes.contains(m)))
    );
}

/// `with_result_forks` accepts the installed fork and refuses each
/// CONSTRUCTED variant of it that breaks one of its checks: an unknown
/// manager, a lost filter on another manager, no reporter category, an
/// unknown or repeated member, a zero objective or delay objective, a
/// delay on the fork's own objective, a zero or longer
/// than 600 s delay, and more than 16 forks (its own error). Removing any
/// one of these checks fails here.
#[test]
fn with_result_forks_refuses_each_invalid_variant_of_the_installed_fork() {
    let Some(mut index) = open() else {
        return;
    };
    let content = installed(&mut index).unwrap();
    let [fork] = &content.result_forks[..] else {
        panic!("one result fork")
    };
    let check = |forks: Vec<nfs_content::messages::result_fork::ResultFork>| {
        content
            .clone()
            .with_result_forks(forks)
            .map(|c| c.result_forks.len())
            .map_err(|e| e.to_string())
    };
    assert_eq!(check(vec![fork.clone()]), Ok(1));
    let variant = |change: &dyn Fn(&mut nfs_content::messages::result_fork::ResultFork)| {
        let mut changed = fork.clone();
        change(&mut changed);
        vec![changed]
    };
    let unknown = (0..64)
        .find(|&m| content.manager(m).is_none())
        .expect("an unknown manager serializer");
    let cases: Vec<(&str, Vec<_>)> = vec![
        (
            "unknown manager",
            variant(&|f| {
                f.manager = unknown;
                f.lost.manager = unknown;
            }),
        ),
        (
            "lost on another manager",
            variant(&|f| f.lost.manager = unknown),
        ),
        ("no category", variant(&|f| f.lost.categories.clear())),
        ("unknown member", variant(&|f| f.members[0] = 1)),
        ("repeated member", variant(&|f| f.members[1] = f.members[0])),
        ("zero objective", variant(&|f| f.objective = 0)),
        ("zero delay objective", variant(&|f| f.delay.objective = 0)),
        (
            "delay on its own objective",
            variant(&|f| f.delay.objective = f.objective),
        ),
        (
            "zero delay",
            variant(&|f| f.delay.duration = std::time::Duration::ZERO),
        ),
        (
            "delay over 600 s",
            variant(&|f| f.delay.duration = std::time::Duration::from_secs(601)),
        ),
    ];
    for (name, forks) in cases {
        let got = check(forks);
        assert!(
            got.as_ref()
                .is_err_and(|e| e.contains("invalid result fork")),
            "{name}: {got:?}"
        );
    }
    let got = check(vec![fork.clone(); 17]);
    assert!(
        got.as_ref().is_err_and(|e| e.contains("result fork bound")),
        "{got:?}"
    );
}

/// `with_result_forks` refuses a member the catalog knows but does not
/// persist (the `persisted` part of its member check, apart from the
/// unknown member above). No installed message is unpersisted (RAN, round
/// 27: a scan of every flat index of the installed catalog found none,
/// `lane-fix26/kit-logs/test-132215.log`), so the catalog is CONSTRUCTED:
/// the installed catalog rebuilt message by message, with the fork's first
/// member marked not persisted. The same rebuild without that mark accepts
/// the fork, so the refusal is the mark's. Replacing `m.persisted` by
/// `true` in the check fails here.
#[test]
fn with_result_forks_refuses_a_known_member_that_is_not_persisted() {
    let Some(mut index) = open() else {
        return;
    };
    let content = installed(&mut index).unwrap();
    let [fork] = &content.result_forks[..] else {
        panic!("one result fork")
    };
    let rebuilt = |transient: Option<u32>| {
        let mut c = content.clone();
        c.catalog = nfs_content::messages::Catalog::new(
            content.catalog.bundle,
            (0..1u16 << nfs_content::messages::FLAT_BITS)
                .filter_map(|flat| content.catalog.by_flat(flat))
                .map(|m| {
                    let mut m = m.clone();
                    m.persisted &= Some(m.hash) != transient;
                    ((m.name.clone(), usize::from(m.flat)), m)
                })
                .collect(),
        )
        .unwrap();
        assert_eq!(c.catalog.len(), content.catalog.len());
        c.with_result_forks(vec![fork.clone()])
            .map(|c| c.result_forks.len())
            .map_err(|e| e.to_string())
    };
    assert_eq!(rebuilt(None), Ok(1));
    let member = fork.members[0];
    assert!(content.catalog.by_hash(member).is_some_and(|m| m.persisted));
    let got = rebuilt(Some(member));
    assert!(
        got.as_ref()
            .is_err_and(|e| e.contains("invalid result fork")),
        "{got:?}"
    );
}
