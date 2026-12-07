// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::feature_steps as steps;
use nfs_services::bank::Balance;

const STORY: &str = include_str!("../../../../../../specs/story/save-tools.feature");

fn assert_progressed(f: &Fixture) {
    let save = f.repo.snapshot(account(1)).unwrap();
    assert!(!save.items.is_empty() && Balance::from_snapshot(&save).unwrap().0 > 0);
    assert_eq!(
        save.tables[&key("ProgressionObjective")].rows[&30][&key("Completed")],
        Value::Int(1)
    );
}

// Executes: STY-EDIT-002
// Spec: STY-EDIT-002
#[test]
fn executes_sty_edit_002() {
    let f = fixture();
    let before = f.repo.inspect(account(1)).unwrap();
    steps::run(
        STORY,
        "STY-EDIT-002",
        || (),
        |_, kind, step| {
            match (kind, step) {
                (
                    "Given",
                    "the stopped account already owns a car and has earned cash and career progress",
                ) => assert_progressed(&f),
                ("When", "the player confirms a full-career Restart at the opening") => {
                    editor(&f)
                        .apply(&proof(&f), "restart", Timestamp(3))
                        .unwrap();
                }
                (
                    "Then",
                    "the new career is at the opening with no owned car, no cash and no completed story milestones",
                ) => {
                    let saved = f.repo.snapshot(account(1)).unwrap();
                    assert!(saved.items.is_empty());
                    assert_eq!(saved.garage, Some(GarageSlots::default()));
                    assert_eq!(Balance::from_snapshot(&saved), Ok(Balance(0)));
                    let state = f.rules.policy().inspect(&saved).unwrap();
                    assert_eq!(state.position, 0);
                    assert!(state.milestones.iter().all(|m| !m.completed));
                }
                ("Then", "the driver's identity, entitlements and settings are preserved") => {
                    let after = f.repo.inspect(account(1)).unwrap();
                    for kind in [Kind::Identity, Kind::Entitlements, Kind::Settings] {
                        assert_eq!(after.documents[&kind], before.documents[&kind]);
                    }
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: STY-EDIT-003
// Spec: STY-EDIT-003
#[test]
fn executes_sty_edit_003() {
    let f = fixture();
    let p = proof(&f);
    let mut restarted = None;
    steps::run(
        STORY,
        "STY-EDIT-003",
        || (),
        |_, kind, step| {
            match (kind, step) {
                ("Given", "the full-career Restart has already been applied") => {
                    editor(&f).apply(&p, "restart", Timestamp(3)).unwrap();
                    restarted = Some(f.repo.inspect(account(1)).unwrap());
                }
                ("When", "the same confirmed operation is retried") => {
                    assert!(
                        editor(&f)
                            .apply(&p, "restart", Timestamp(4))
                            .unwrap()
                            .replayed
                    );
                }
                (
                    "Then",
                    "the saved career is unchanged and there is still only one backup for that operation",
                ) => {
                    assert_eq!(Some(f.repo.inspect(account(1)).unwrap()), restarted);
                    assert_eq!(f.backups(), 1);
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: SAV-MNT-002
// Spec: SAV-MNT-002
#[test]
fn executes_sav_mnt_002() {
    let f = fixture();
    let before = f.repo.inspect(account(1)).unwrap();
    let mut backup = None;
    steps::run(
        include_str!("../../../../../../specs/saves/save-safety.feature"),
        "SAV-MNT-002",
        || (),
        |_, kind, step| {
            match (kind, step) {
                ("Given", "a stopped account has a car, cash and story progress") => {
                    assert_progressed(&f)
                }
                (
                    "When",
                    "a full-career restart creates a backup and the backup is opened separately",
                ) => {
                    let report = editor(&f)
                        .apply(&proof(&f), "restart", Timestamp(3))
                        .unwrap();
                    let path = f
                        .root
                        .join("artifacts/story-backups")
                        .join(report.backup.id);
                    backup = Some(SqliteRepository::open_existing_directory(&path).unwrap());
                }
                (
                    "Then",
                    "the backed-up account contains the car, cash and progress it had before the restart",
                ) => {
                    assert_eq!(
                        backup.as_ref().unwrap().inspect(account(1)).unwrap(),
                        before
                    );
                    assert_ne!(f.repo.inspect(account(1)).unwrap(), before);
                }
                _ => return false,
            }
            true
        },
    );
}
