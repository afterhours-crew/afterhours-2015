// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Pre-session failures cannot use a session folder. Store a single atomic
//! receipt in a per-user sibling of the default save, even for custom saves.
use crate::platform::Platform;
use crate::{
    clock,
    contract::Build,
    exit::{Failure, Result},
    paths, platform,
    records::{self, Action},
};
use nfs_diagnostics::{Diagnostic, Severity};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Check {
    Privileges,
    GameDirectory,
    SaveDirectory,
    ServerExecutable,
    GameExecutable,
    ActivationHelper,
    Registration,
    RunningProcesses,
    LocalPort,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Reason {
    Unavailable,
    Refused,
    Missing,
    Unsupported,
    InUse,
    ReadFailed,
}

#[derive(Debug)]
pub(crate) struct Refusal {
    pub check: Check,
    pub reason: Reason,
    pub failure: Failure,
}

impl Check {
    pub fn failed(self, reason: Reason) -> impl FnOnce(Failure) -> Refusal {
        move |failure| Refusal {
            check: self,
            reason,
            failure,
        }
    }
}

#[derive(Serialize)]
struct StartupFailure {
    utc: String,
    release: &'static str,
    revision: Option<&'static str>,
    action: Action,
    check: Check,
    reason: Reason,
    exit_code: u8,
}

impl Diagnostic for StartupFailure {
    const NAME: &'static str = "startup.preflight_failed";
    const SEVERITY: Severity = Severity::Error;
}

fn save(root: &Path, game: &Path, data: &Path, record: &StartupFailure) -> Result<PathBuf> {
    let dir = paths::checked_data_path(root, Some(game))?;
    paths::checked_data_path(&dir, Some(data))?;
    let path = dir.join("last-startup-failure.json");
    // Reserve the entire receipt directory for diagnostics, even if a selected
    // path names the future temporary file or the receipt itself.
    if paths::same_or_inside(&paths::normalize(game)?, &dir)
        || paths::same_or_inside(&paths::normalize(data)?, &dir)
    {
        return Err(Failure::refused(
            "Diagnostic directory overlaps the selected paths.",
        ));
    }
    std::fs::create_dir_all(&dir)?;
    records::replace_json(&path, &record.record())?;
    Ok(path)
}

pub(crate) fn report(
    refusal: Refusal,
    action: Action,
    build: Build,
    game: &Path,
    data: &Path,
) -> Failure {
    if !matches!(refusal.check, Check::Privileges)
        && platform::native().refuse_privileged().is_ok()
        && let Some(root) =
            platform::default_data_dir().map(|p| p.with_file_name("Afterhours2015-Diagnostics"))
    {
        let record = StartupFailure {
            utc: clock::now_iso(),
            release: build.release,
            revision: build.revision,
            action,
            check: refusal.check,
            reason: refusal.reason,
            exit_code: refusal.failure.exit as u8,
        };
        if let Ok(path) = save(&root, game, data, &record) {
            crate::terminal::detail("Startup diagnostic", path.display());
        }
    }
    refusal.failure
}

#[cfg(test)]
mod tests {
    use super::*;
    // Spec: LCH-DIA-001
    #[test]
    fn executes_lch_dia_001() {
        let base = crate::testing::scratch("startup-receipt");
        let game = base.join("game");
        std::fs::create_dir(&game).unwrap();
        let data = base.join("save");
        let root = base.join("diag");
        let mut receipt = StartupFailure {
            utc: clock::now_iso(),
            release: "tester",
            revision: Some("example"),
            action: Action::Serve,
            check: Check::GameExecutable,
            reason: Reason::Missing,
            exit_code: 1,
        };
        let path = save(&root, &game, &data, &receipt).unwrap();
        receipt.action = Action::Start;
        assert_eq!(save(&root, &game, &data, &receipt).unwrap(), path);
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            saved["fields"],
            serde_json::json!({"utc": receipt.utc, "release":"tester", "revision":"example",
            "action":"start","check":"game_executable","reason":"missing","exit_code":1})
        );
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        assert!(save(&data, &game, &data, &receipt).is_err());
        assert!(save(&game, &game, &data, &receipt).is_err());
        assert!(save(&root, &game, &path, &receipt).is_err());
        assert!(!data.exists());
        assert_eq!(std::fs::read_dir(game).unwrap().count(), 0);
        std::fs::remove_dir_all(base).unwrap();
    }
}
