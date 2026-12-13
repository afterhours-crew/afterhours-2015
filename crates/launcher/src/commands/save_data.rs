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
    if copy_to.is_some() {
        check_pending(&data, id)?;
    } else if pending.try_exists()? {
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
    if copy_to.is_none() && Saves::open(&data)?.active() != Some(id) {
        return Err(Failure::refused(
            "The active driver changed. Open the profile again.",
        ));
    }
    let directory = data.join("artifacts/account");
    let source = SqliteRepository::open_existing_directory(&directory).map_err(storage_failure)?;
    let lease = source.writer_lease(account).map_err(storage_failure)?;
    let current = source.inspect(account).map_err(storage_failure)?;

    let copy = if let Some(folder) = copy_to {
        Some(copy_career(
            &source,
            &lease,
            current.snapshot.generation,
            id,
            &directory,
            folder,
        )?)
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

fn copy_career(
    source: &SqliteRepository,
    lease: &nfs_storage::sqlite::WriterLease,
    generation: u64,
    id: &str,
    directory: &Path,
    folder: &Path,
) -> Result<PathBuf> {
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
            .backup_into(lease, generation, &destination)
            .map_err(storage_failure)?;
        let record = AccountRecord::fresh(id.to_owned());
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
    Ok(target)
}

/// Managed operations never complete another career's legacy deletion.
pub(crate) fn check_pending(data: &Path, id: &str) -> Result<()> {
    let path = data.join(PENDING);
    if path.try_exists()? {
        let retired: AccountRecord = records::read_json(&path)?;
        retired.validate()?;
        if retired.local_account == id {
            return Err(Failure::refused(
                "A legacy deletion was interrupted for this career. Finish its recovery before continuing.",
            ));
        }
    }
    Ok(())
}

pub(super) fn stop_idle(data: &Path, id: &str, owner: u32, expected: Option<u64>) -> Result<()> {
    use crate::{
        records::{Action, Request, State},
        session,
    };
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
    let Some(status) = session::current_status(data)? else {
        return Ok(());
    };
    if !status.state.is_live() {
        return Ok(());
    }
    let run = paths::session_dir(data, &status.id);
    let request: Request = records::read_json(&run.join("request.json"))?;
    if request.controller_pid != Some(owner)
        || request.id != status.id
        || request.account_id.as_deref() != Some(id)
        || request.action != Action::Serve
        || request.listen.is_some()
        || request.remote.is_some()
        || status.state != State::Ready
        || status.game_pid.is_some()
        || status.game_running
        || run.join(session::PLAY_FILE).try_exists()?
    {
        return Err(Failure::refused(
            "This career has an active game, a shared host, or a host owned by another launcher.",
        ));
    }
    if let Some(expected) = expected {
        let saves = Saves::for_account(data, Some(id))?;
        let (_, _, shown) = saves.inspect(id)?;
        if shown.snapshot.generation != expected {
            return Err(Failure::refused(
                "The career changed. Refresh it before confirming.",
            ));
        }
    }
    let admission = run.join("players.lock");
    let meta = fs::symlink_metadata(&admission).map_err(|_| {
        Failure::refused(
            "This host cannot confirm player activity. Stop it before changing progress.",
        )
    })?;
    if paths::is_link(&meta) || !meta.is_file() {
        return Err(Failure::refused("Invalid player activity record."));
    }
    let admission = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(admission)?;
    admission.try_lock().map_err(|_| {
        Failure::refused("A player is connected to this host. Close the game and retry.")
    })?;
    let signal = run.join("stop-if-idle");
    let expiry = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        + 12;
    records::replace_json(&signal, &expiry)?;
    let deadline = Instant::now() + Duration::from_secs(12);
    let result = loop {
        if session::lock_is_held(data)? != Some(true) {
            break Ok(());
        }
        if Instant::now() >= deadline {
            break Err(Failure::refused(
                "The idle server did not release this career. Try again.",
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let _ = fs::remove_file(signal);
    result
}

/// Caller supplies the exact local career and generation shown in the UI.
pub(super) fn replace(
    context: &Context,
    id: &str,
    generation: u64,
    from: Option<&Path>,
) -> Result<()> {
    use nfs_storage::Timestamp;
    let account = parse_account(id)?;
    let data = paths::checked_data_tree(&context.data_dir, None)?;
    let _lock = Lock::acquire(&data)?;
    let dir = data.join("artifacts/account");
    let repo = SqliteRepository::open_existing_directory(&dir).map_err(storage_failure)?;
    check_pending(&data, id)?;
    let lease = repo.writer_lease(account).map_err(storage_failure)?;
    let current = repo.inspect(account).map_err(storage_failure)?;
    if current.snapshot.generation != generation {
        return Err(Failure::refused(
            "The career changed. Refresh it before confirming.",
        ));
    }
    let source = if let Some(copy) = from {
        let copy = paths::checked_data_tree(copy, None)?;
        let record: AccountRecord = records::read_json(&copy.join(POINTER))?;
        record.validate()?;
        if record.local_account != id || copy.canonicalize()? == data.canonicalize()? {
            return Err(Failure::refused("Choose a copy of this driver's career."));
        }
        let source = SqliteRepository::open_existing_directory(&copy.join("artifacts/account"))
            .map_err(storage_failure)?;
        source.inspect(account).map_err(storage_failure)?;
        Some(source)
    } else {
        None
    };
    let recovery = data.join("backups").join("careers");
    fs::create_dir_all(&recovery)?;
    let backup = copy_career(&repo, &lease, generation, id, &dir, &recovery)?;
    let now = Timestamp(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| Failure::session("Clock unavailable."))?
            .as_millis() as u64,
    );
    let fresh = backup.join(".reset-stage");
    let result = (|| {
        let source = match source {
            Some(source) => source,
            None => fresh_source(&data, &fresh, account, &current, now)?,
        };
        repo.replace_progress_from(&lease, generation, &source, now)
            .map_err(storage_failure)
    })();
    if from.is_none() && fresh.exists() {
        let _ = fs::remove_dir_all(&fresh);
    }
    result?;
    context.emit(
        &Report {
            version: 1,
            account_id: id.to_owned(),
            copy: Some(backup.clone()),
        },
        || format!("Career updated. Recovery copy in {}.", backup.display()),
    )
}

/// Keep the prepared inputs for a managed career independently of session-log retention.
#[derive(serde::Deserialize, Serialize)]
struct ContentKeys {
    content: String,
    policy: String,
}
impl ContentKeys {
    fn from_report(report: &serde_json::Value) -> Option<Self> {
        let content = report["install_content"]["fingerprint"]
            .as_str()?
            .to_owned();
        let policy = Path::new(report["files"]["account-policy"].as_str()?)
            .parent()?
            .file_name()?
            .to_str()?
            .to_owned();
        Some(Self { content, policy })
    }
    fn paths(&self, data: &Path) -> Option<(PathBuf, PathBuf)> {
        if ![&self.content, &self.policy]
            .iter()
            .all(|key| key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return None;
        }
        let artifacts = data.join("artifacts");
        Some((
            artifacts.join("content").join(&self.content),
            artifacts
                .join("local-config")
                .join(&self.policy)
                .join("account-policy.json"),
        ))
    }
}

pub(crate) fn remember_content(data: &Path, id: &str, report: &serde_json::Value) -> Result<()> {
    let keys = ContentKeys::from_report(report)
        .filter(|keys| keys.paths(data).is_some())
        .ok_or_else(|| Failure::session("Missing prepared career inputs."))?;
    records::replace_json(
        &data
            .join("artifacts/account")
            .join(format!("{id}.content.json")),
        &keys,
    )
}

fn fresh_source(
    data: &Path,
    destination: &Path,
    account: nfs_storage::AccountId,
    current: &nfs_storage::Inspection,
    now: nfs_storage::Timestamp,
) -> Result<SqliteRepository> {
    use nfs_services::{
        authentication::Identity,
        fresh_account::{Policy, Prepared, SEED_BYTES, prologue_inventory},
        item_content::ItemContent,
        persistent,
    };
    let unavailable = || {
        Failure::refused(
            "Open this career with its installed game once to prepare the fresh-career content.",
        )
    };
    let receipt = data
        .join("artifacts/account")
        .join(format!("{}.content.json", account.hex()));
    let (content, policy_file) = if receipt.try_exists()? {
        let keys: ContentKeys = records::read_json(&receipt)?;
        keys.paths(data).ok_or_else(unavailable)?
    } else {
        // Migrate the selected 0.6.3 installation's prepared content on demand.
        let pointer: records::SessionPointer =
            records::read_json(&data.join(crate::session::POINTER_FILE))?;
        if !records::is_id(&pointer.id) {
            return Err(unavailable());
        }
        let report: serde_json::Value =
            records::read_json(&paths::session_dir(data, &pointer.id).join("prepare.stdout.json"))?;
        ContentKeys::from_report(&report)
            .and_then(|keys| keys.paths(data))
            .ok_or_else(unavailable)?
    };
    let policy = Policy::load(&policy_file).map_err(|_| unavailable())?;
    let items = ItemContent::load(&content.join("item-content.json")).map_err(|_| unavailable())?;
    let items = prologue_inventory(items.inventory().ok_or_else(unavailable)?)
        .map_err(|_| unavailable())?;
    let tables = persistent::Catalog::load(&content.join("persistent-content.json"))
        .map_err(|_| unavailable())?;
    let identity = current
        .documents
        .get(&nfs_storage::account::Kind::Identity)
        .ok_or_else(unavailable)?;
    let identity = Identity::from_json(&serde_json::from_slice(&identity.bytes)?)
        .map_err(|_| unavailable())?;
    let mut seed = [0; SEED_BYTES];
    nfs_afterhours_sys::random_bytes(&mut seed)?;
    seed[..16].copy_from_slice(&account.bytes());
    let fresh = Prepared::new(identity.name(), seed, now, &policy, &items, &tables, &[])
        .map_err(|_| unavailable())?;
    fresh
        .publish(destination)
        .map_err(|e| Failure::session(e.to_string()))?;
    SqliteRepository::open_existing_directory(destination).map_err(storage_failure)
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
        if fs::read_dir(&directory)?.next().is_none() {
            fs::remove_dir(&directory)?;
        }
    }
    remove_file(&pending)
}
