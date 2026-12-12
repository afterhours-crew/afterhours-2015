// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::Context;
use crate::{
    contract::Record,
    exit::{Failure, Result},
    paths,
    profile::{Saves, parse_account, storage_failure},
    records::{self, AccountRecord},
    session::Lock,
};
use nfs_storage::SqliteRepository;
use schemars::JsonSchema;
use serde::Serialize;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

const POINTER: &str = "account.json";
const PENDING: &str = "pending-save-deletion.json";

#[derive(Serialize, JsonSchema)]
pub(crate) struct Report {
    version: u32,
    account_id: String,
    /// The standalone copy, or null after deletion.
    copy: Option<PathBuf>,
}

impl Record for Report {
    const NAME: &'static str = "save-data";
    const VERSION: u32 = 1;
}

pub(super) fn run(context: &Context, id: &str, copy_to: Option<&Path>) -> Result<()> {
    let report = manage(&context.data_dir, id, copy_to)?;
    context.emit(&report, || match &report.copy {
        Some(file) => format!("Saved a copy at {}.", file.display()),
        None => "Career deleted.".into(),
    })
}

fn manage(data: &Path, id: &str, copy_to: Option<&Path>) -> Result<Report> {
    let account = parse_account(id)?;
    let data = paths::checked_data_tree(data, None)?;
    let _lock = Lock::acquire(&data)?;
    let pending = data.join(PENDING);
    if pending.try_exists()? {
        let deleted: AccountRecord = records::read_json(&pending)?;
        finish_pending(&data)?;
        if copy_to.is_none() && deleted.local_account == id {
            return Ok(Report {
                version: 1,
                account_id: id.into(),
                copy: None,
            });
        }
    }
    let saves = Saves::open(&data)?;
    if saves.active() != Some(id) {
        return Err(Failure::refused(
            "The active driver changed. Open the profile again.",
        ));
    }
    let directory = data.join("artifacts/account");
    let source = SqliteRepository::open_existing_directory(&directory).map_err(storage_failure)?;
    let lease = source.writer_lease(account).map_err(storage_failure)?;
    let current = source.inspect(account).map_err(storage_failure)?;

    let copy = if let Some(folder) = copy_to {
        let folder = paths::checked_data_path(folder, None)?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| Failure::refused("The system clock is unavailable."))?
            .as_nanos();
        let name = format!("NFS-2015-{stamp}");
        let staging = folder.join(format!(".{name}.partial"));
        let target = folder.join(name);
        if folder
            .canonicalize()?
            .starts_with(directory.canonicalize()?)
        {
            return Err(Failure::refused(
                "Choose a backup folder outside the active account folder.",
            ));
        }
        fs::create_dir(&staging)?;
        let result = (|| -> Result<()> {
            let destination =
                SqliteRepository::open_owned_directory(&staging.join("artifacts/account"))
                    .map_err(storage_failure)?;
            source
                .backup_into(&lease, current.snapshot.generation, &destination)
                .map_err(storage_failure)?;
            let record: AccountRecord = records::read_json(&data.join(POINTER))?;
            records::write_new_json(&staging.join(POINTER), &record)?;
            if target.try_exists()? {
                return Err(Failure::refused("This backup already exists."));
            }
            fs::rename(&staging, &target)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&staging);
        }
        result?;
        Some(target)
    } else {
        // The atomic rename commits the confirmed deletion. If the process exits
        // halfway through, setup or the next maintenance call finishes the same ID.
        fs::rename(data.join(POINTER), &pending)?;
        drop(lease);
        finish_pending(&data)?;
        None
    };
    Ok(Report {
        version: 1,
        account_id: id.into(),
        copy,
    })
}

fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Caller holds the session lock. Only files of the explicitly retired account
/// may be removed. Other drivers, settings, backups and content stay on disk.
pub(crate) fn finish_pending(data: &Path) -> Result<()> {
    let pending = data.join(PENDING);
    if !pending.try_exists()? {
        return Ok(());
    }
    let data = paths::checked_data_tree(data, None)?;
    let retired: AccountRecord = records::read_json(&pending)?;
    retired.validate()?;
    let account = parse_account(&retired.local_account)?;
    let pointer = data.join(POINTER);
    if pointer.try_exists()? {
        let active: AccountRecord = records::read_json(&pointer)?;
        active.validate()?;
        if active.local_account == retired.local_account {
            return Err(Failure::refused(
                "The selected driver conflicts with a pending deletion.",
            ));
        }
        // An earlier attempt selected the next save and only its marker remains.
        return remove_file(&pending);
    }
    let directory = data.join("artifacts/account");
    if directory.try_exists()? {
        let repo =
            SqliteRepository::open_existing_directory(&directory).map_err(storage_failure)?;
        let lease = repo.writer_lease(account).map_err(storage_failure)?;
        let database = repo.path(account);
        for ext in ["sqlite-wal", "sqlite-shm", "sqlite-journal", "sqlite"] {
            remove_file(&database.with_extension(ext))?;
        }
        drop(lease);
        remove_file(&database.with_extension("writer.lock"))?;
        let mut remaining = Vec::new();
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            if let Some(id) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.strip_suffix(".sqlite"))
                && records::is_id(id)
                && entry.file_type()?.is_file()
            {
                remaining.push(id.to_owned());
            }
        }
        remaining.sort();
        if let Some(id) = remaining.first() {
            records::replace_json(&pointer, &AccountRecord::post_intro(id.clone()))?;
        } else if fs::read_dir(&directory)?.next().is_none() {
            fs::remove_dir(&directory)?;
        } else {
            // Keep unrelated files intact and leave the normal fresh-setup path free.
            let keep =
                directory.with_file_name(format!("account-before-{}", retired.local_account));
            if keep.try_exists()? {
                return Err(Failure::refused(
                    "A preserved account folder already exists.",
                ));
            }
            fs::rename(directory, keep)?;
        }
    }
    remove_file(&pending)
}
