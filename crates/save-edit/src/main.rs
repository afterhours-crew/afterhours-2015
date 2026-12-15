// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Offline local-save editor for Afterhours 2015.
//!
//! Uses the same operator bank/REP writes the server already owns. Stop the
//! game and server first; a live writer lease is refused. Race unlocks on the
//! map are the launcher's open-events setting, not a save cell.

use clap::{Parser, Subcommand};
use nfs_services::{
    bank::{self, Balance},
    persistent,
    reputation::{self, Scores, Thresholds},
};
use nfs_storage::{AccountId, InventoryRepository, Snapshot, SqliteRepository, Timestamp};
use serde::Deserialize;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Parser)]
#[command(
    name = "nfs-save-edit",
    about = "Edit an Afterhours 2015 local save (cash, REP). Stop the game/server first."
)]
struct Cli {
    /// Data directory. Defaults to %LOCALAPPDATA%\\Afterhours2015 on Windows.
    #[arg(long, value_name = "DIR", global = true)]
    data_dir: Option<PathBuf>,

    /// Account id (32 lowercase hex). Defaults to account.json.
    #[arg(long, value_name = "ID", global = true)]
    account: Option<String>,

    /// Prepared content directory (fingerprint cache). Auto-detected when omitted.
    #[arg(long, value_name = "DIR", global = true)]
    content_dir: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Show cash and REP for the selected save.
    Show,
    /// Set bank cash.
    SetCash {
        #[arg(value_name = "AMOUNT")]
        amount: u32,
    },
    /// Set REP level from installed thresholds (1 = lowest playable level).
    SetRep {
        #[arg(value_name = "level")]
        level: u32,
    },
    /// Max cash, max REP level. Pair with open-events in start.bat for races.
    UnlockAll,
    /// Interactive menu.
    Menu,
}

#[derive(Deserialize)]
struct AccountPointer {
    local_account: String,
}

fn main() {
    let cli = Cli::parse();
    if let Err(error) = run(cli) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<(), String> {
    let data = resolve_data_dir(cli.data_dir.as_deref())?;
    let command = cli.command.unwrap_or(Command::Menu);
    match command {
        Command::Show => {
            let session = Session::open(&data, cli.account.as_deref(), cli.content_dir.as_deref())?;
            session.print_status()?;
        }
        Command::SetCash { amount } => {
            let mut session =
                Session::open(&data, cli.account.as_deref(), cli.content_dir.as_deref())?;
            session.set_cash(amount)?;
            println!("Cash set to ${amount}.");
            session.print_status()?;
        }
        Command::SetRep { level } => {
            let mut session =
                Session::open(&data, cli.account.as_deref(), cli.content_dir.as_deref())?;
            session.set_rep(level)?;
            println!("REP level set to {level}.");
            session.print_status()?;
        }
        Command::UnlockAll => {
            let mut session =
                Session::open(&data, cli.account.as_deref(), cli.content_dir.as_deref())?;
            let max = session.max_rep_level()?;
            session.set_cash(9_999_999)?;
            session.set_rep(max)?;
            println!("Applied unlock-all preset: $9999999 cash, REP level {max}.");
            println!("For every ordinary race on the map, also run start.bat (open-events on).");
            session.print_status()?;
        }
        Command::Menu => menu(&data, cli.account.as_deref(), cli.content_dir.as_deref())?,
    }
    Ok(())
}

fn menu(data: &Path, account: Option<&str>, content: Option<&Path>) -> Result<(), String> {
    loop {
        let mut session = Session::open(data, account, content)?;
        println!();
        println!("=== Afterhours save editor ===");
        println!("Data: {}", data.display());
        session.print_status()?;
        println!();
        println!("1) Set cash");
        println!("2) Set REP level");
        println!("3) Unlock-all preset (max cash + max REP)");
        println!("4) Refresh");
        println!("0) Quit");
        print!("Choice: ");
        io::stdout().flush().map_err(|e| e.to_string())?;
        let mut line = String::new();
        io::stdin()
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        match line.trim() {
            "0" | "q" | "Q" => return Ok(()),
            "1" => {
                print!("Cash amount (0-99999999): ");
                io::stdout().flush().map_err(|e| e.to_string())?;
                let amount = read_u32()?;
                session.set_cash(amount)?;
                println!("Cash set to ${amount}.");
            }
            "2" => {
                let max = session.max_rep_level()?;
                print!("REP level (1-{max}): ");
                io::stdout().flush().map_err(|e| e.to_string())?;
                let level = read_u32()?;
                session.set_rep(level)?;
                println!("REP level set to {level}.");
            }
            "3" => {
                let max = session.max_rep_level()?;
                session.set_cash(9_999_999)?;
                session.set_rep(max)?;
                println!("Applied unlock-all preset: $9999999 cash, REP level {max}.");
                println!("Use start.bat so open-events keeps every ordinary race on the map.");
            }
            "4" => continue,
            _ => println!("Unknown choice."),
        }
    }
}

fn read_u32() -> Result<u32, String> {
    let mut line = String::new();
    io::stdin()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    line.trim()
        .parse::<u32>()
        .map_err(|_| "Enter a whole number.".into())
}

fn resolve_data_dir(explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = explicit {
        return Ok(path.to_path_buf());
    }
    #[cfg(windows)]
    {
        let base = std::env::var_os("LOCALAPPDATA")
            .ok_or("LOCALAPPDATA is not set; pass --data-dir.")?;
        return Ok(PathBuf::from(base).join("Afterhours2015"));
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME").ok_or("HOME is not set; pass --data-dir.")?;
        return Ok(PathBuf::from(home).join("Library/Application Support/Afterhours2015"));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            return Ok(PathBuf::from(xdg).join("afterhours2015"));
        }
        let home = std::env::var_os("HOME").ok_or("HOME is not set; pass --data-dir.")?;
        return Ok(PathBuf::from(home).join(".local/share/afterhours2015"));
    }
}

struct Session {
    account: AccountId,
    account_hex: String,
    repository: SqliteRepository,
    catalog: persistent::Catalog,
    thresholds: Thresholds,
    snapshot: Snapshot,
}

impl Session {
    fn open(data: &Path, account: Option<&str>, content_dir: Option<&Path>) -> Result<Self, String> {
        if !data.is_dir() {
            return Err(format!(
                "Data directory not found: {}\nRun setup/start once first.",
                data.display()
            ));
        }
        let account_hex = match account {
            Some(id) => id.to_owned(),
            None => {
                let pointer = data.join("account.json");
                let text = fs::read_to_string(&pointer).map_err(|_| {
                    format!(
                        "No account.json in {}. Run Afterhours setup first, or pass --account.",
                        data.display()
                    )
                })?;
                let record: AccountPointer = serde_json::from_str(&text)
                    .map_err(|_| "account.json is invalid.".to_owned())?;
                record.local_account
            }
        };
        let account = parse_account(&account_hex)?;
        let root = data.join("artifacts").join("account");
        let repository = SqliteRepository::open_existing_directory(&root).map_err(|e| {
            format!("Cannot open account store at {}: {e:?}", root.display())
        })?;
        if repository
            .writer_is_leased(account)
            .map_err(|e| format!("Cannot check save lock: {e:?}"))?
        {
            return Err(
                "The save is locked by a running server. Stop Afterhours/the game, then retry."
                    .into(),
            );
        }
        let content = locate_content(data, content_dir)?;
        let catalog = persistent::Catalog::load(&content.join("persistent-content.json"))
            .map_err(|e| format!("persistent-content.json: {e}"))?;
        let thresholds = Thresholds::load(&content.join("reputation-thresholds.json"))
            .map_err(|e| format!("reputation-thresholds.json: {e}"))?;
        let snapshot = repository
            .snapshot(account)
            .map_err(|e| format!("Cannot read save: {e:?}"))?;
        Ok(Self {
            account,
            account_hex,
            repository,
            catalog,
            thresholds,
            snapshot,
        })
    }

    fn print_status(&self) -> Result<(), String> {
        let cash = Balance::from_snapshot(&self.snapshot)
            .map_err(|_| "Saved bank record is invalid.".to_owned())?;
        let loaded = self
            .catalog
            .view(&self.snapshot)
            .map_err(|_| {
                "Saved tables are not initialized. Start the server once, then retry.".to_owned()
            })?;
        let scores =
            Scores::load(&loaded).map_err(|_| "Saved REP values are invalid.".to_owned())?;
        let level = self.thresholds.evaluate(scores).get(reputation::Field::Level);
        println!("Account : {}", self.account_hex);
        println!("Cash    : ${}", cash.0);
        println!("REP     : level {level} (score {})", scores.total);
        println!("Generation: {}", self.snapshot.generation);
        Ok(())
    }

    fn max_rep_level(&self) -> Result<u32, String> {
        let max = self.thresholds.maximum_level();
        if max < 1 {
            return Err("Installed REP thresholds are empty.".into());
        }
        Ok(max)
    }

    fn set_cash(&mut self, amount: u32) -> Result<(), String> {
        if amount > 99_999_999 {
            return Err("Cash amount is too large (max 99999999).".into());
        }
        self.snapshot = bank::set_for_operator(
            &self.repository,
            self.account,
            self.snapshot.generation,
            Balance(amount),
            now(),
        )
        .map_err(map_write_error)?;
        Ok(())
    }

    fn set_rep(&mut self, level: u32) -> Result<(), String> {
        let max = self.max_rep_level()?;
        if !(1..=max).contains(&level) {
            return Err(format!("REP level must be between 1 and {max}."));
        }
        self.snapshot = reputation::set_for_operator(
            &self.repository,
            self.account,
            &self.catalog,
            &self.thresholds,
            self.snapshot.generation,
            level,
            now(),
        )
        .map_err(map_write_error)?;
        Ok(())
    }
}

fn map_write_error(error: nfs_storage::Error) -> String {
    match error {
        nfs_storage::Error::Conflict => {
            "Save changed while editing (or another tool wrote). Re-open and retry.".into()
        }
        nfs_storage::Error::Config => {
            "Save content does not match the prepared thresholds/tables. Run setup once.".into()
        }
        other => format!("Write failed: {other:?}"),
    }
}

fn now() -> Timestamp {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1);
    Timestamp(ms.max(1))
}

fn parse_account(id: &str) -> Result<AccountId, String> {
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) {
        return Err("An account ID is 32 lowercase hexadecimal characters.".into());
    }
    let mut bytes = [0u8; 16];
    for (i, chunk) in id.as_bytes().chunks(2).enumerate() {
        bytes[i] = u8::from_str_radix(std::str::from_utf8(chunk).unwrap(), 16)
            .map_err(|_| "Invalid account ID.".to_owned())?;
    }
    AccountId::from_owned_config(bytes).map_err(|_| "Invalid account ID.".into())
}

fn locate_content(data: &Path, explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = explicit {
        if path.is_dir() {
            return Ok(path.to_path_buf());
        }
        return Err(format!("--content-dir is not a directory: {}", path.display()));
    }
    if let Some(from_session) = content_from_current_session(data) {
        return Ok(from_session);
    }
    let root = data.join("artifacts").join("content");
    let mut caches = Vec::new();
    let entries = fs::read_dir(&root).map_err(|_| {
        format!(
            "No prepared content under {}. Run Afterhours setup/start once first.",
            root.display()
        )
    })?;
    for entry in entries.take(64) {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.len() != 64 || !name.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok();
        caches.push((modified, path));
    }
    match caches.len() {
        0 => Err(format!(
            "No prepared content under {}. Run Afterhours setup/start once first.",
            root.display()
        )),
        1 => Ok(caches.pop().unwrap().1),
        _ => {
            // Prefer the newest cache when several fingerprints exist.
            caches.sort_by(|a, b| b.0.cmp(&a.0));
            let chosen = caches.into_iter().next().unwrap().1;
            eprintln!(
                "note: several content caches found; using newest {}",
                chosen.display()
            );
            Ok(chosen)
        }
    }
}

/// `<data>/artifacts/content/<fingerprint>` from the current session's prepare report.
fn content_from_current_session(data: &Path) -> Option<PathBuf> {
    #[derive(Deserialize)]
    struct SessionPointer {
        version: u32,
        id: String,
    }
    let pointer: SessionPointer =
        serde_json::from_str(&fs::read_to_string(data.join("current-session.json")).ok()?).ok()?;
    if pointer.version != 1
        || pointer.id.len() != 32
        || !pointer
            .id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return None;
    }
    let report = data
        .join("artifacts")
        .join("launcher")
        .join(&pointer.id)
        .join("prepare.stdout.json");
    let value: serde_json::Value = serde_json::from_slice(&fs::read(&report).ok()?).ok()?;
    let fingerprint = value
        .get("install_content")?
        .get("fingerprint")?
        .as_str()?;
    if fingerprint.len() != 64 || !fingerprint.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let directory = data
        .join("artifacts")
        .join("content")
        .join(fingerprint);
    directory.is_dir().then_some(directory)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfs_storage::{Batch, GarageSlots, MemoryRepository, Op};

    #[test]
    fn parse_account_rejects_bad_ids() {
        assert!(parse_account("").is_err());
        assert!(parse_account(&"0".repeat(32)).is_err());
        assert!(parse_account(&"A".repeat(32)).is_err());
    }

    #[test]
    fn operator_cash_round_trip_on_memory() {
        let repo = MemoryRepository::default();
        let account = AccountId::from_owned_config([1; 16]).unwrap();
        repo.open(account).unwrap();
        repo.apply(
            account,
            &Batch {
                id: 1,
                expected_generation: 0,
                ops: vec![Op::SetGarage(GarageSlots::default()), Balance(10).store()],
            },
            Timestamp(1),
        )
        .unwrap();
        let saved = bank::set_for_operator(&repo, account, 1, Balance(1234), Timestamp(2)).unwrap();
        assert_eq!(Balance::from_snapshot(&saved).unwrap(), Balance(1234));
    }
}
