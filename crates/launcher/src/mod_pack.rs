// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Frosty mod packs: the game started with a pack Frosty Mod Manager built.
//!
//! Frosty Mod Manager builds a pack into `<game>\ModData\<pack>`: `Data`
//! links to the installation's own `Data`, and `Update\Patch\Data` holds the
//! rebuilt containers. It writes the pack's `Update\Patch\Data\mods.json`
//! last and deletes it first whenever it rebuilds the pack (keeping
//! `layout.toc`), so a pack without it is unfinished or being rebuilt. It
//! rebuilds a pack whose `layout.toc` "head" differs from the game's own
//! `Update\Patch\Data\layout.toc`: the game was updated since
//! (FrostyModExecutor.cs, 1.0.6.3: Run and IsSamePatch). It then starts
//! `NFS16.exe` from the game folder with `-dataPath "<game>\ModData\<pack>"`.
//! A session started with `--mod-pack` does the same with a pack that is
//! finished and current. The pack is only read here; building and changing
//! packs stays with Frosty Mod Manager.

use crate::exit::{Failure, Result};
use std::path::{Path, PathBuf};

/// The folder in the game directory that holds the packs.
pub const MOD_DATA: &str = "ModData";
/// The client option naming the data root.
pub const DATA_PATH_ARGUMENT: &str = "-dataPath";
/// Where a pack's rebuilt containers are, as the game's own patch is.
const PATCH: [&str; 3] = ["Update", "Patch", "Data"];
/// The patch's layout, whose "head" names the game version it is for.
const LAYOUT: &str = "layout.toc";
/// The mods a pack was built from: Frosty Mod Manager writes it last.
const BUILT: &str = "mods.json";

fn patch(root: &Path) -> PathBuf {
    PATCH
        .iter()
        .fold(root.to_path_buf(), |path, part| path.join(part))
}

/// The "head" of the patch layout in `root`: the game version a patch is
/// for. `None` when the layout is missing or cannot be read.
fn patch_head(root: &Path) -> Option<i64> {
    let limits = nfs_frostbite::Limits::default();
    let path = patch(root).join(LAYOUT);
    let size = std::fs::metadata(&path).ok()?.len();
    if size > limits.max_container_bytes as u64 {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    nfs_frostbite::dbobject::load(&bytes, &limits)
        .ok()?
        .get("head")?
        .as_i64()
}

/// Whether `name` is one folder name, never a path: no separators, no
/// drive, not `.` or `..`, no control characters, not padded, not too long.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name.trim() == name
        && name != "."
        && name != ".."
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
}

/// The pack's folder, after checking that Frosty Mod Manager finished
/// building it from this installation. Only reads.
pub fn check(game: &Path, name: &str) -> Result<PathBuf> {
    if !valid_name(name) {
        return Err(Failure::refused(
            "A mod pack is named by its folder in the game's ModData folder, not by a path.",
        ));
    }
    let pack = game.join(MOD_DATA).join(name);
    if !pack.is_dir() {
        return Err(Failure::refused(format!(
            "No mod pack named \"{name}\" in {}. Launch it once from Frosty Mod Manager to build it.",
            game.join(MOD_DATA).display()
        )));
    }
    let ours = std::fs::canonicalize(game.join("Data"))?;
    match std::fs::canonicalize(pack.join("Data")) {
        Ok(theirs) if theirs == ours => {}
        _ => {
            return Err(Failure::refused(format!(
                "The mod pack \"{name}\" was built for another copy of the game. Launch it from Frosty Mod Manager with this game folder to build it here."
            )));
        }
    }
    // Frosty Mod Manager's own record that it finished: written last, and
    // deleted first whenever it rebuilds the pack.
    if !patch(&pack).join(BUILT).is_file() || !patch(&pack).join(LAYOUT).is_file() {
        return Err(Failure::refused(format!(
            "Frosty Mod Manager did not finish building the mod pack \"{name}\". Launch it once from Frosty Mod Manager to build it again."
        )));
    }
    // Built for the game version installed now, as Frosty Mod Manager
    // checks before it starts a pack.
    match (patch_head(game), patch_head(&pack)) {
        (Some(installed), Some(built)) if installed == built => {}
        (Some(_), Some(_)) => {
            return Err(Failure::refused(format!(
                "The mod pack \"{name}\" was built for an earlier version of the game, which has been updated since. Launch it once from Frosty Mod Manager to build it again."
            )));
        }
        _ => {
            return Err(Failure::refused(format!(
                "Whether the mod pack \"{name}\" was built for this version of the game cannot be told. Launch it once from Frosty Mod Manager to build it again."
            )));
        }
    }
    // The game reads the pack by its full path, as Frosty starts it.
    Ok(std::path::absolute(&pack)?)
}

/// The game's arguments: none without a pack, else `-dataPath` and the
/// checked pack's folder.
pub fn game_arguments(game: &Path, pack: Option<&str>) -> Result<Vec<String>> {
    let Some(name) = pack else {
        return Ok(Vec::new());
    };
    let folder = check(game, name)?
        .into_os_string()
        .into_string()
        .map_err(|_| Failure::refused("The mod pack's folder path cannot be given to the game."))?;
    Ok(vec![DATA_PATH_ARGUMENT.into(), folder])
}

#[cfg(test)]
pub(crate) mod fixture {
    use super::MOD_DATA;
    use std::path::{Path, PathBuf};

    pub(crate) struct Dir(pub(crate) PathBuf);

    impl Dir {
        /// A fresh folder for one test, removed when the test ends.
        pub(crate) fn new(name: &str) -> Self {
            Self(crate::testing::scratch(&format!("mod-pack-{name}")))
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A patch layout for game version `head`, as the game and Frosty
    /// Mod Manager write `Update\Patch\Data\layout.toc`.
    pub(crate) fn layout(head: i32) -> Vec<u8> {
        use nfs_frostbite::synthetic::{Db, clear_header};
        clear_header(
            &Db::Object(vec![
                ("head", Db::Int(head)),
                ("superBundles", Db::List(vec![])),
            ])
            .record(None),
        )
    }

    /// A game folder at version 1234, and a pack built from it as Frosty
    /// Mod Manager does: its layout and, last, its list of mods.
    pub(crate) fn game_with_pack(dir: &Path, pack: &str) -> PathBuf {
        let game = dir.join("game");
        std::fs::create_dir_all(game.join("Data")).unwrap();
        std::fs::write(game.join("Data/layout.toc"), b"toc").unwrap();
        std::fs::create_dir_all(game.join("Update/Patch/Data")).unwrap();
        std::fs::write(game.join("Update/Patch/Data/layout.toc"), layout(1234)).unwrap();
        let root = game.join(MOD_DATA).join(pack);
        std::fs::create_dir_all(root.join("Update/Patch/Data")).unwrap();
        std::fs::write(root.join("Update/Patch/Data/layout.toc"), layout(1234)).unwrap();
        std::fs::write(root.join("Update/Patch/Data/mods.json"), b"[]").unwrap();
        link_dir(&game.join("Data"), &root.join("Data"));
        game
    }

    #[cfg(unix)]
    pub(crate) fn link_dir(target: &Path, link: &Path) {
        std::os::unix::fs::symlink(target, link).unwrap();
    }

    /// Frosty Mod Manager uses `mklink /D`; a junction resolves the same
    /// way and needs no privilege, so tests run as an ordinary user.
    /// `mklink` takes only backslashes; the tests join "ModData/Pack/Data".
    #[cfg(windows)]
    pub(crate) fn link_dir(target: &Path, link: &Path) {
        let windows = |path: &Path| path.to_string_lossy().replace('/', "\\");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(windows(link))
            .arg(windows(target))
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
    }

    /// Every regular file under `root` with its bytes, in path order.
    pub(crate) fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut out = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let kind = entry.file_type().unwrap();
                if kind.is_dir() {
                    stack.push(entry.path());
                } else if kind.is_file() {
                    out.push((entry.path(), std::fs::read(entry.path()).unwrap()));
                }
            }
        }
        out.sort();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::{Dir, game_with_pack, link_dir, snapshot};
    use super::*;
    use crate::exit::Exit;

    // Spec: LCH-MOD-001 (partly: the arguments the game is started with; the spawn itself is Windows-only)
    #[test]
    fn a_built_pack_gives_the_game_its_full_folder() {
        let dir = Dir::new("built");
        let game = game_with_pack(&dir.0, "Night Drive");
        let before = snapshot(&dir.0);
        let arguments = game_arguments(&game, Some("Night Drive")).unwrap();
        assert_eq!(arguments.len(), 2);
        assert_eq!(arguments[0], "-dataPath");
        let path = PathBuf::from(&arguments[1]);
        assert!(path.is_absolute());
        assert_eq!(
            std::fs::canonicalize(&path).unwrap(),
            std::fs::canonicalize(game.join("ModData/Night Drive")).unwrap()
        );
        // Only read: every file of the game and the pack is as it was.
        assert_eq!(snapshot(&dir.0), before);
    }

    // Spec: LCH-MOD-002 (partly: the arguments the game is started with; the spawn itself is Windows-only)
    #[test]
    fn no_pack_starts_the_game_without_arguments() {
        let dir = Dir::new("none");
        let game = game_with_pack(&dir.0, "Night Drive");
        assert!(game_arguments(&game, None).unwrap().is_empty());
    }

    // Spec: LCH-MOD-003 (partly: the refusal and its exit code; that nothing starts is LCH-MOD-003's launch test)
    #[test]
    fn a_path_is_not_a_pack_name() {
        let dir = Dir::new("paths");
        let game = game_with_pack(&dir.0, "Night");
        for name in [
            "..\\Other",
            "Packs/Night",
            "C:\\Mods\\Night",
            "..",
            ".",
            "",
            " Night",
            "a\0b",
        ] {
            assert!(!valid_name(name), "{name:?}");
            let failure = check(&game, name).unwrap_err();
            assert_eq!(failure.exit, Exit::Refused, "{name:?}");
        }
        assert!(valid_name("Night Drive"));
        assert!(valid_name("Revival 2.0"));
    }

    // Spec: LCH-MOD-004 (partly: the refusal, exit code and message; that nothing starts is the launch test)
    #[test]
    fn a_missing_pack_is_refused_by_name() {
        let dir = Dir::new("missing");
        let game = game_with_pack(&dir.0, "Night");
        let failure = check(&game, "Missing").unwrap_err();
        assert_eq!(failure.exit, Exit::Refused);
        assert!(
            failure.message.contains("\"Missing\""),
            "{}",
            failure.message
        );
    }

    // Spec: LCH-MOD-005 (partly: the refusal, exit code and message; that nothing starts is the launch test)
    #[test]
    fn a_pack_built_from_another_copy_is_refused() {
        let dir = Dir::new("foreign");
        let game = game_with_pack(&dir.0, "Night");
        // Built from another copy of the game.
        let other = dir.0.join("other-copy/Data");
        std::fs::create_dir_all(&other).unwrap();
        let editor = game.join("ModData/Editor");
        std::fs::create_dir_all(editor.join("Update/Patch/Data")).unwrap();
        std::fs::write(editor.join("Update/Patch/Data/layout.toc"), b"x").unwrap();
        link_dir(&other, &editor.join("Data"));
        // That copy is gone.
        let gone = dir.0.join("gone/Data");
        std::fs::create_dir_all(&gone).unwrap();
        let stale = game.join("ModData/Stale");
        std::fs::create_dir_all(stale.join("Update/Patch/Data")).unwrap();
        std::fs::write(stale.join("Update/Patch/Data/layout.toc"), b"x").unwrap();
        link_dir(&gone, &stale.join("Data"));
        std::fs::remove_dir_all(dir.0.join("gone")).unwrap();
        // No link at all.
        let bare = game.join("ModData/Bare");
        std::fs::create_dir_all(bare.join("Update/Patch/Data")).unwrap();
        std::fs::write(bare.join("Update/Patch/Data/layout.toc"), b"x").unwrap();
        for name in ["Editor", "Stale", "Bare"] {
            let failure = check(&game, name).unwrap_err();
            assert_eq!(failure.exit, Exit::Refused, "{name}");
            assert!(
                failure.message.contains("another copy of the game"),
                "{name}: {}",
                failure.message
            );
        }
    }

    // Spec: LCH-MOD-006 (partly: the refusal, exit code and message; that nothing starts is the launch test)
    // Spec: LCH-MOD-010 (proposed, specs/proposals/2026-12-11-mod-packs-as-frosty-runs-them.md)
    #[test]
    fn an_unfinished_pack_is_refused() {
        // Without its layout, and without the list of mods Frosty Mod
        // Manager writes last: interrupted, or being rebuilt.
        for missing in ["layout.toc", "mods.json"] {
            let dir = Dir::new(&format!("half-{missing}"));
            let game = game_with_pack(&dir.0, "Half");
            std::fs::remove_file(game.join("ModData/Half/Update/Patch/Data").join(missing))
                .unwrap();
            let failure = check(&game, "Half").unwrap_err();
            assert_eq!(failure.exit, Exit::Refused, "{missing}");
            assert!(
                failure.message.contains("did not finish"),
                "{missing}: {}",
                failure.message
            );
        }
    }

    // Spec: LCH-MOD-011 (proposed, specs/proposals/2026-12-11-mod-packs-as-frosty-runs-them.md)
    #[test]
    fn a_pack_built_for_an_earlier_game_version_is_refused() {
        let dir = Dir::new("outdated");
        let game = game_with_pack(&dir.0, "Night");
        assert!(check(&game, "Night").is_ok());
        // The game was updated since the pack was built.
        std::fs::write(
            game.join("Update/Patch/Data/layout.toc"),
            fixture::layout(1300),
        )
        .unwrap();
        let failure = check(&game, "Night").unwrap_err();
        assert_eq!(failure.exit, Exit::Refused);
        assert!(
            failure.message.contains("earlier version"),
            "{}",
            failure.message
        );
        // A layout that cannot be read, the game's or the pack's, tells
        // nothing: refused as well.
        for broken in [
            "Update/Patch/Data/layout.toc",
            "ModData/Night/Update/Patch/Data/layout.toc",
        ] {
            let dir = Dir::new("unreadable");
            let game = game_with_pack(&dir.0, "Night");
            std::fs::write(game.join(broken), b"not a layout").unwrap();
            let failure = check(&game, "Night").unwrap_err();
            assert_eq!(failure.exit, Exit::Refused, "{broken}");
            assert!(
                failure.message.contains("cannot be told"),
                "{broken}: {}",
                failure.message
            );
        }
    }
}
