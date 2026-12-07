// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::feature_steps as steps;

fn setup(id: &str) -> (Args, SqliteRepository) {
    let directory = std::env::temp_dir().join(format!("spec-{id}-{}", std::process::id()));
    std::fs::create_dir(&directory).unwrap();
    let repo = SqliteRepository::open_owned_directory(&directory).unwrap();
    let account = AccountId::from_owned_config([1; 16]).unwrap();
    let initial = repo.open(account).unwrap();
    bank::set_for_operator(
        &repo,
        account,
        initial.generation,
        Balance(82),
        Timestamp(1),
    )
    .unwrap();
    (
        Args {
            directory,
            account,
            set: None,
        },
        repo,
    )
}

// Executes: ECO-OPS-001
// Spec: ECO-OPS-001
#[test]
fn executes_eco_ops_001() {
    let (mut args, repo) = setup("eco-ops-001");
    let mut generation = None;
    let mut second = None;
    steps::run(
        include_str!("../../../../../specs/economy/operator-cash-and-rep.feature"),
        "ECO-OPS-001",
        || (),
        |_, kind, step| {
            match (kind, step) {
                (
                    "Given",
                    "an operator reads the current save generation of a stopped test driver",
                ) => {
                    generation = run(&args, Timestamp(2)).unwrap()["generation"].as_u64();
                }
                ("When", "the operator changes the balance using that generation") => {
                    args.set = Some((2500, generation.unwrap()));
                    assert_eq!(run(&args, Timestamp(3)).unwrap()["balance"], 2500);
                }
                ("When", "requests a different balance using the now stale generation") => {
                    args.set = Some((9000, generation.unwrap()));
                    second = Some(run(&args, Timestamp(4)));
                }
                ("Then", "the second change is refused and the first balance remains saved") => {
                    assert_eq!(second.take().unwrap(), Err(nfs_storage::Error::Conflict));
                    assert_eq!(
                        Balance::from_snapshot(&repo.snapshot(args.account).unwrap()).unwrap(),
                        Balance(2500)
                    );
                }
                _ => return false,
            }
            true
        },
    );
    drop(repo);
    std::fs::remove_dir_all(args.directory).unwrap();
}

// Executes: SAV-MNT-001
// Spec: SAV-MNT-001
#[test]
fn executes_sav_mnt_001() {
    let (mut args, repo) = setup("sav-mnt-001");
    let before = repo.snapshot(args.account).unwrap();
    let mut lease = None;
    let mut balance = None;
    let mut adjustment = None;
    steps::run(
        include_str!("../../../../../specs/saves/save-safety.feature"),
        "SAV-MNT-001",
        || (),
        |_, kind, step| {
            match (kind, step) {
                ("Given", "the running server holds the local driver's save for writing") => {
                    lease = Some(repo.writer_lease(args.account).unwrap());
                }
                ("When", "an operator reads the balance and then tries to change it") => {
                    balance = run(&args, Timestamp(2)).unwrap()["balance"].as_u64();
                    args.set = Some((9000, before.generation));
                    adjustment = Some(run(&args, Timestamp(3)));
                }
                ("Then", "the read returns the current balance and the change is refused") => {
                    assert_eq!(balance, Some(82));
                    assert_eq!(adjustment.take().unwrap(), Err(nfs_storage::Error::Busy));
                }
                ("Then", "the saved account is unchanged") => {
                    assert_eq!(repo.snapshot(args.account).unwrap(), before)
                }
                _ => return false,
            }
            true
        },
    );
    drop(lease);
    drop(repo);
    std::fs::remove_dir_all(args.directory).unwrap();
}
