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
