// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Launcher for the Afterhours 2015 local server and the installed game.
//!
//! The binary `nfs-afterhours` prepares content and an account, starts the
//! server, and on Windows also starts and routes the game. Everything the
//! launcher writes lives in one dedicated data directory, and every file it
//! writes is small, versioned JSON or a verified copy of our own server.
//!
//! The crate is split so that the parts which make decisions can be tested
//! on any platform without a game, a server or an operating-system process:
//!
//! - [`marker`], [`compat`], [`paths`], [`records`], [`digest`], [`install`]
//!   and [`session`] are portable and have no process or platform dependency.
//! - [`profile`] reads account saves read-only through `nfs-storage` and
//!   decodes them with `nfs-services`; it never locks or writes.
//! - [`contract`] names every JSON record and generates its schema;
//!   [`sessions`] summarizes session folders and [`events`] writes the
//!   JSON-lines session stream.
//! - [`platform`] defines the operations the supervisor needs from the
//!   operating system. Implementations live behind `cfg` and are the only
//!   code that spawns processes or reads the registry.
//!
//! See `crates/launcher/README.md` for how the pieces fit together and
//! `docs/LOCAL-LAUNCHER.md` for how to run the game.

#[cfg(test)]
#[path = "../../../tools/specs/steps.rs"]
mod feature_steps;

pub mod api;
pub mod cli;
pub mod clock;
pub mod commands;
pub mod compat;
pub mod contract;
pub mod digest;
pub mod endpoint;
pub mod events;
pub mod exit;
pub mod install;
pub mod map;
pub mod map_feed;
pub mod marker;
pub mod paths;
pub mod platform;
pub mod preflight;
pub mod profile;
pub mod records;
pub mod relay;
pub mod retention;
pub mod session;
pub mod sessions;
pub mod settings;
pub mod story;
pub mod supervisor;
pub mod terminal;

/// Test support shared by the unit tests: unique scratch directories and
/// older-schema saves.
#[cfg(test)]
pub(crate) mod testing {
    use std::{
        path::{Path, PathBuf},
        sync::atomic::{AtomicUsize, Ordering},
    };

    /// A current save rewritten to schema 5, as the previous server wrote it.
    pub(crate) const V5: &str = "ALTER TABLE batch DROP COLUMN note; PRAGMA user_version=5;";
    /// A schema-5 save rewritten to schema 4 (no record domain).
    pub(crate) const V5_TO_V4: &str = "DROP TABLE livery_record; PRAGMA user_version=4;";

    /// Rewrite a save's schema with `sql`, then leave it in rollback-journal
    /// mode so its main file holds every committed page and its bytes can be
    /// compared before and after a command.
    pub(crate) fn downgrade(path: &Path, sql: &str) {
        let conn = rusqlite::Connection::open(path).unwrap();
        conn.execute_batch(sql).unwrap();
        let mode: String = conn
            .query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "delete");
    }

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    /// A fresh, empty directory under the system temporary directory, as a
    /// real path. The temporary directory may sit under a symlink (`/var`
    /// on macOS) and the path rules refuse links, so tests use the
    /// canonical form. The name carries the process id and a counter so
    /// tests running in parallel never share a directory. A directory of
    /// that name left by a failed run of an earlier process with the same
    /// id (the temporary directory outlives processes) is removed first.
    pub(crate) fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "afterhours-{name}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        if let Err(e) = std::fs::remove_dir_all(&dir)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            panic!("{dir:?}: {e}");
        }
        std::fs::create_dir_all(&dir).unwrap();
        plain(dir.canonicalize().unwrap())
    }

    /// `canonicalize` on Windows returns a `\\?\` verbatim path, which
    /// `cmd.exe` and most tools cannot open. Tests pass paths to such tools,
    /// so strip the prefix; the launcher itself never canonicalizes.
    pub(crate) fn plain(path: PathBuf) -> PathBuf {
        let text = path.to_string_lossy();
        match text.strip_prefix(r"\\?\") {
            Some(stripped) => PathBuf::from(stripped),
            None => path,
        }
    }
}

mod startup_diagnostics;
