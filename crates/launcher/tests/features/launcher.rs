// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::{bin, finished_serving_session, json, save_driver, scratch, text};
use serde_json::Value;
use std::{fs, path::PathBuf, process::Output};

#[path = "../../../../tools/specs/steps.rs"]
pub(super) mod steps;

const CLI: &str = include_str!("../../../../specs/launcher/commands-and-exit-codes.feature");
const PROFILE: &str =
    include_str!("../../../../specs/launcher/profile-story-view-sessions.feature");
const SUPERVISION: &str = include_str!("../../../../specs/launcher/session-supervision.feature");
const PREFLIGHT: &str = include_str!("../../../../specs/launcher/preflight-and-setup.feature");

struct World {
    root: PathBuf,
    saved: PathBuf,
    before: Vec<u8>,
    outputs: Vec<Output>,
}

impl World {
    fn new() -> Self {
        Self {
            root: scratch("steps"),
            saved: PathBuf::new(),
            before: Vec::new(),
            outputs: Vec::new(),
        }
    }

    fn call(&self, args: &[&str]) -> Output {
        bin()
            .arg("--data-dir")
            .arg(self.root.join("data"))
            .args(args)
            .output()
            .unwrap()
    }

    fn execute(&mut self, args: &[&str]) {
        self.outputs.push(self.call(args));
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn run(feature: &str, id: &str) {
    steps::run(feature, id, World::new, |w, keyword, step| {
        let data = w.root.join("data");
        let game = w.root.join("game");
        let pointer = data.join("account.json");
        match (keyword, step) {
            ("Given", "no session has ever used the selected data folder") => {
                fs::create_dir(&data).unwrap();
                assert!(fs::read_dir(&data).unwrap().next().is_none());
            }
            ("When", "the player asks the terminal for status") => w.execute(&["status"]),
            ("When", "the player asks the terminal to play with JSON output") => {
                w.execute(&["play", "--json"])
            }
            (
                "Then",
                "the command exits with code 0 and reports that there is no Afterhours session",
            ) => {
                let out = &w.outputs[0];
                assert_eq!(out.status.code(), Some(0));
                assert!(text(&out.stdout).contains("No Afterhours session"));
            }
            (
                "Then",
                "the command exits with code 4 and tells the player to start a serving session",
            ) => {
                let out = &w.outputs[0];
                assert_eq!(out.status.code(), Some(4));
                assert!(text(&out.stderr).contains("nfs-afterhours serve"));
                assert!(out.stdout.is_empty());
            }
            ("When", "the caller requests the terminal launcher's version in JSON") => {
                w.execute(&["version", "--json"])
            }
            (
                "Then",
                "the result names the program version and lists profile and sessions among its capabilities",
            ) => {
                let version = json(&w.outputs[0]);
                assert_eq!(version["program_version"], env!("CARGO_PKG_VERSION"));
                let caps = version["capabilities"].as_array().unwrap();
                assert!(
                    caps.contains(&Value::from("profile"))
                        && caps.contains(&Value::from("sessions"))
                );
            }
            ("Given", "a saved driver is selected in the data folder") => {
                save_driver(&data, 0x01, "Other Driver", 450);
                w.saved = save_driver(&data, 0x5a, "Selected Driver", 19_970);
                w.before = fs::read(&w.saved).unwrap();
                fs::create_dir(&game).unwrap();
            }
            ("When", "the player requests the selected driver's profile") => {
                w.execute(&["profile", "--json", "--game-dir", game.to_str().unwrap()]);
            }
            ("Then", "the profile shows that driver's saved name and bank balance") => {
                let profile = json(&w.outputs[0]);
                assert_eq!(profile["identity"]["display_name"], "Selected Driver");
                assert_eq!(profile["bank"]["balance"], 19_970);
                assert_eq!(profile["active"], true);
            }
            ("Then", "the saved driver data is unchanged") => {
                assert_eq!(fs::read(&w.saved).unwrap(), w.before)
            }
            ("Given", "a finished serving session has recorded warnings") => {
                let (_, dir) = finished_serving_session(&data);
                use std::io::Write;
                writeln!(
                    fs::OpenOptions::new()
                        .append(true)
                        .open(dir.join("server.stderr.log"))
                        .unwrap(),
                    "2026-10-18T08:20:00Z  WARN nfs_server: Server warning"
                )
                .unwrap();
            }
            ("When", "the player asks the terminal for session history") => {
                w.execute(&["sessions", "--json"])
            }
            (
                "Then",
                "the entry shows the action, final state, end time and recorded warning count",
            ) => {
                let list = json(&w.outputs[0]);
                let entries = list["sessions"].as_array().unwrap();
                assert_eq!(entries.len(), 1);
                let entry = &entries[0];
                assert_eq!(entry["action"], "serve");
                assert_eq!(entry["state"], "finished");
                assert_eq!(entry["ended_utc"], "2026-10-18T09:00:00Z");
                assert_eq!(entry["server_log"]["levels"]["warn"], 2);
            }
            (
                "Given",
                "the game and server have stopped and the selected driver record is missing",
            ) => {
                fs::create_dir(&data).unwrap();
                finished_serving_session(&data);
                fs::write(data.join("launcher.lock"), "").unwrap();
                assert!(!pointer.exists());
            }
            ("Given", "the player's saved driver still exists") => {
                w.saved = save_driver(&data, 0xcc, "Recovered Driver", 35_200);
                fs::remove_file(&pointer).unwrap();
                w.before = fs::read(&w.saved).unwrap();
            }
            ("When", "the player recovers that driver and repeats the same recovery") => {
                for _ in 0..2 {
                    w.execute(&["recover", "--json", "--account-id", &"cc".repeat(16)]);
                }
            }
            ("Then", "each request selects the same driver and preserves the saved data") => {
                for (i, out) in w.outputs.iter().enumerate() {
                    let recovered = json(out);
                    assert_eq!(recovered["account"]["local_account"], "cc".repeat(16));
                    assert_eq!(recovered["written"], i == 0);
                }
                let selected: Value = serde_json::from_slice(&fs::read(pointer).unwrap()).unwrap();
                assert_eq!(selected["local_account"], "cc".repeat(16));
                assert_eq!(fs::read(&w.saved).unwrap(), w.before);
            }
            (
                "Given",
                "an ordinary user selected a folder containing a different build of NFS16.exe",
            ) => {
                fs::create_dir(&game).unwrap();
                fs::write(game.join("NFS16.exe"), b"unsupported game build").unwrap();
            }
            ("Given", "the selected data folder does not yet exist") => assert!(!data.exists()),
            ("When", "the player runs the installation check") => {
                w.execute(&[
                    "check",
                    "--game-dir",
                    game.to_str().unwrap(),
                    "--server",
                    env!("CARGO_BIN_EXE_nfs-afterhours"),
                ]);
            }
            ("Then", "the check reports an unsupported installed file and exits with code 1") => {
                let out = &w.outputs[0];
                assert_eq!(out.status.code(), Some(1));
                assert!(
                    text(&out.stderr).contains("Unsupported installed file"),
                    "{}",
                    text(&out.stderr)
                );
            }
            ("Then", "the data folder still does not exist") => assert!(!data.exists()),
            _ => return false,
        }
        true
    });
}

// Executes: LCH-CLI-002
// Spec: LCH-CLI-002
#[test]
fn executes_lch_cli_002() {
    run(CLI, "LCH-CLI-002");
}

// Executes: LCH-CLI-003
// Spec: LCH-CLI-003
#[test]
fn executes_lch_cli_003() {
    run(CLI, "LCH-CLI-003");
}

// Executes: LCH-CLI-004
// Spec: LCH-CLI-004
#[test]
fn executes_lch_cli_004() {
    run(CLI, "LCH-CLI-004");
}

// Executes: LCH-PRF-001
// Spec: LCH-PRF-001
#[test]
fn executes_lch_prf_001() {
    run(PROFILE, "LCH-PRF-001");
}

// Executes: LCH-PRF-003
// Spec: LCH-PRF-003
#[test]
fn executes_lch_prf_003() {
    run(PROFILE, "LCH-PRF-003");
}

// Executes: LCH-SES-004
// Spec: LCH-SES-004
#[test]
fn executes_lch_ses_004() {
    run(SUPERVISION, "LCH-SES-004");
}

// Executes: LCH-PRE-001
// Spec: LCH-PRE-001
#[test]
#[ignore = "requires running as an ordinary user for installation checks"]
fn executes_lch_pre_001() {
    run(PREFLIGHT, "LCH-PRE-001");
}
