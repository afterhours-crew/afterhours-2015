// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The mod-pack scenarios of specs/launcher/mod-packs.feature that the
//! command line decides: refusals before anything starts, and the version
//! report. The game's start settings (LCH-MOD-001, 002, 007) are tested
//! through the supervisor (src/supervisor/live/tests.rs).

use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A folder of this test's own, given as a plain path, as a player would.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "afterhours-mod-packs-{name}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        let canonical = dir.canonicalize().unwrap();
        let text = canonical.to_string_lossy();
        Self(match text.strip_prefix(r"\\?\") {
            Some(stripped) => PathBuf::from(stripped),
            None => canonical,
        })
    }

    fn game(&self) -> PathBuf {
        self.0.join("game")
    }

    fn data(&self) -> PathBuf {
        self.0.join("data")
    }

    /// `serve` with this game folder, its own data folder and `pack`.
    fn serve(&self, pack: &str, server_only: bool) -> Output {
        let game = self.game();
        let mut args = vec![
            "serve",
            "--game-dir",
            game.to_str().unwrap(),
            "--mod-pack",
            pack,
        ];
        if server_only {
            args.push("--server-only");
        }
        Command::new(env!("CARGO_BIN_EXE_nfs-afterhours"))
            .arg("--data-dir")
            .arg(self.data())
            .args(&args)
            .output()
            .unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A directory link as Frosty Mod Manager makes one (`mklink /D`); a
/// junction resolves the same way on Windows and needs no privilege.
/// `mklink` takes only backslashes; the tests join "ModData/Pack/Data".
fn link_dir(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    let windows = |path: &Path| path.to_string_lossy().replace('/', "\\");
    #[cfg(windows)]
    assert!(
        Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(windows(link))
            .arg(windows(target))
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
    );
}

/// A patch layout for game version `head`, as the game and Frosty Mod
/// Manager write `Update\Patch\Data\layout.toc`.
fn layout(head: i32) -> Vec<u8> {
    use nfs_frostbite::synthetic::{Db, clear_header};
    clear_header(&Db::Object(vec![("head", Db::Int(head))]).record(None))
}

/// A pack in `game`'s ModData whose Data leads to `data`, finished when
/// `finished`: its layout for the game's version and, written last, its
/// list of mods. The game's own patch is at that version.
fn pack(game: &Path, name: &str, data: &Path, finished: bool) {
    fs::create_dir_all(game.join("Update/Patch/Data")).unwrap();
    fs::write(game.join("Update/Patch/Data/layout.toc"), layout(1234)).unwrap();
    let root = game.join("ModData").join(name);
    fs::create_dir_all(root.join("Update/Patch/Data")).unwrap();
    if finished {
        fs::write(root.join("Update/Patch/Data/layout.toc"), layout(1234)).unwrap();
        fs::write(root.join("Update/Patch/Data/mods.json"), b"[]").unwrap();
    }
    link_dir(data, &root.join("Data"));
}

/// Refused with exit code 1 before anything started: the session's data
/// folder, its request and every child process come after the data folder
/// is created, and it never was.
fn refused(world: &Scratch, output: &Output, message: Option<&str>) {
    assert_eq!(output.status.code(), Some(1), "{}", text(&output.stderr));
    if let Some(message) = message {
        assert!(
            text(&output.stderr).contains(message),
            "{}",
            text(&output.stderr)
        );
    }
    assert!(!world.data().exists(), "nothing was started");
}

// Spec: LCH-MOD-003
#[test]
fn a_pack_name_that_is_not_a_plain_folder_name_is_refused() {
    for name in [r"..\Other", "Packs/Night", r"C:\Mods\Night", ".."] {
        let world = Scratch::new("name");
        fs::create_dir_all(world.game().join("Data")).unwrap();
        refused(&world, &world.serve(name, false), None);
    }
}

// Spec: LCH-MOD-004
#[test]
fn a_pack_that_does_not_exist_is_refused() {
    let world = Scratch::new("missing");
    let game = world.game();
    fs::create_dir_all(game.join("Data")).unwrap();
    pack(&game, "Night Drive", &game.join("Data"), true);
    assert!(!game.join("ModData/Missing").exists());
    refused(&world, &world.serve("Missing", false), Some("\"Missing\""));
}

// Spec: LCH-MOD-005
#[test]
fn a_pack_built_from_another_copy_of_the_game_is_refused() {
    let world = Scratch::new("other");
    let game = world.game();
    fs::create_dir_all(game.join("Data")).unwrap();
    let other = world.0.join("other copy/Data");
    fs::create_dir_all(&other).unwrap();
    pack(&game, "Editor", &other, true);
    refused(
        &world,
        &world.serve("Editor", false),
        Some("built for another copy of the game"),
    );
}

// Spec: LCH-MOD-006
#[test]
fn an_unfinished_pack_is_refused() {
    let world = Scratch::new("half");
    let game = world.game();
    fs::create_dir_all(game.join("Data")).unwrap();
    pack(&game, "Half", &game.join("Data"), false);
    refused(
        &world,
        &world.serve("Half", false),
        Some("Frosty Mod Manager did not finish building"),
    );
}

// Spec: LCH-MOD-008
#[test]
fn a_server_only_session_refuses_a_mod_pack() {
    let world = Scratch::new("server-only");
    let game = world.game();
    fs::create_dir_all(game.join("Data")).unwrap();
    pack(&game, "Night Drive", &game.join("Data"), true);
    refused(
        &world,
        &world.serve("Night Drive", true),
        Some("needs a session that starts the game"),
    );
}

// Spec: LCH-MOD-009
#[test]
fn the_version_report_names_mod_pack_support() {
    let output = Command::new(env!("CARGO_BIN_EXE_nfs-afterhours"))
        .args(["version", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    let version: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        version["capabilities"]
            .as_array()
            .unwrap()
            .contains(&Value::from("mod-packs"))
    );
}
