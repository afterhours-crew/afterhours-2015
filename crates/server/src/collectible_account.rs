// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Explicit offline collectible inspection and completion for a test profile.
//! No network or admin access. Completing a collectible here is an operator
//! action for validating persistence and presentation, not earned gameplay.
use nfs_content::collectibles::Content;
use nfs_services::{
    awards,
    collectibles::{self, Outcome, Reward, Roster},
    item_content::ItemContent,
    persistent::Catalog,
};
use nfs_storage::{AccountId, InventoryRepository, SqliteRepository, Timestamp};
use nfs_world::items::CLAIMABLE;
use std::{collections::BTreeMap, ffi::OsString, path::PathBuf, process::ExitCode};
const HELP: &str = "Usage: nfs-server collectibles --state-directory <account-directory> --local-account <32 lowercase hex digits> --persistent-content <tables.json> --item-content <items.json> --collectible-content <collectible-content.json> [--collect <collectible id or key> --expected-generation <generation> [--screenshot <screenshot id>]]\nInspect the account's collected collectibles and parts inbox as JSON. Stop the game/server and back up the test account before completing one. --collect writes the collectible's row, its menu record and, for a donor car, its claimable part and phone message exactly once; a collected row is left unchanged. This is not earned gameplay progression. Existing accounts only; no administrator access is needed.";
struct Args {
    directory: PathBuf,
    account: AccountId,
    tables: PathBuf,
    items: PathBuf,
    content: PathBuf,
    /// Collectible ID or decimal key, expected generation and screenshot ID.
    collect: Option<(String, u64, u64)>,
}
fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Args, String> {
    let mut fields = BTreeMap::new();
    while let Some(flag) = args.next() {
        let name = flag.to_str().ok_or("bad option")?;
        if ![
            "--state-directory",
            "--local-account",
            "--persistent-content",
            "--item-content",
            "--collectible-content",
            "--collect",
            "--expected-generation",
            "--screenshot",
        ]
        .contains(&name)
        {
            return Err("unknown collectibles option".into());
        }
        let value = args.next().ok_or("missing option value")?;
        if fields.insert(name.to_owned(), value).is_some() {
            return Err("repeated collectibles option".into());
        }
    }
    let mut take = |name: &str| {
        fields
            .remove(name)
            .ok_or_else(|| format!("{name} is required"))
    };
    let directory = PathBuf::from(take("--state-directory")?);
    let tables = PathBuf::from(take("--persistent-content")?);
    let items = PathBuf::from(take("--item-content")?);
    let content = PathBuf::from(take("--collectible-content")?);
    let account = take("--local-account")?;
    let account = account.to_str().ok_or("bad account id")?;
    if account.len() != 32
        || !account
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("bad account id".into());
    }
    let mut bytes = [0; 16];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&account[i * 2..i * 2 + 2], 16).map_err(|_| "bad account id")?;
    }
    let account = AccountId::from_owned_config(bytes).map_err(|_| "bad account id")?;
    let number = |value: &OsString, what: &str| -> Result<u64, String> {
        value
            .to_str()
            .ok_or(format!("bad {what}"))?
            .parse::<u64>()
            .map_err(|_| format!("bad {what}"))
    };
    let collect = match (
        fields.remove("--collect"),
        fields.remove("--expected-generation"),
        fields.remove("--screenshot"),
    ) {
        (None, None, None) => None,
        (Some(id), Some(generation), screenshot) => {
            let id = id.to_str().ok_or("bad collectible")?;
            if id.is_empty() || id.len() > 256 {
                return Err("bad collectible".into());
            }
            let screenshot = screenshot
                .as_ref()
                .map(|s| number(s, "screenshot"))
                .transpose()?
                .unwrap_or(0);
            Some((
                id.to_owned(),
                number(&generation, "generation")?,
                screenshot,
            ))
        }
        _ => {
            return Err("--collect with --expected-generation is required for a change".into());
        }
    };
    Ok(Args {
        directory,
        account,
        tables,
        items,
        content,
        collect,
    })
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn run(args: &Args, now: Timestamp) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    if !args.directory.is_dir() {
        return Err("account directory does not exist".into());
    }
    let catalog = Catalog::load(&args.tables)?;
    let items = ItemContent::load(&args.items)?;
    let inventory = items
        .inventory()
        .ok_or("item content has no inventory catalog")?;
    let content = Content::load(&args.content)?;
    let roster = Roster::new(
        inventory,
        content.entries.iter().map(|e| {
            (
                e.key,
                Reward {
                    item: e.awarded_item,
                    message: content
                        .spot(e.key)
                        .and_then(|s| s.message.as_ref())
                        .filter(|m| m.persisted)
                        .map(|m| m.hash),
                },
            )
        }),
    )
    .map_err(|e| format!("collectible roster: {e:?}"))?;
    let repository = SqliteRepository::open_owned_directory(&args.directory)?;
    let opened = repository.snapshot(args.account)?;
    let before = opened.generation;
    // The same initialization the server applies when it selects the account.
    let (snapshot, _) = catalog.ensure_loaded(&repository, args.account, opened, now)?;
    let snapshot = awards::ensure_empty(&repository, args.account, snapshot, now)
        .map_err(|e| format!("awards state: {e:?}"))?;
    let completed = match &args.collect {
        Some((id, generation, screenshot)) => {
            let entry = content
                .entries
                .iter()
                .find(|e| e.id.eq_ignore_ascii_case(id) || e.key.to_string() == *id)
                .ok_or("unknown collectible")?;
            if snapshot.generation != *generation {
                return Err(format!(
                    "account generation is {}, expected {generation}",
                    snapshot.generation
                )
                .into());
            }
            let outcome = collectibles::collect(
                &repository,
                args.account,
                inventory,
                &roster,
                entry.key,
                *screenshot,
                now,
            )
            .map_err(|e| format!("collect: {e:?}"))?;
            Some(match outcome {
                Outcome::AlreadyCollected => {
                    serde_json::json!({"id":entry.id,"key":entry.key,"changed":false})
                }
                Outcome::Collected { item, message } => serde_json::json!({
                    "id":entry.id,"key":entry.key,"changed":true,
                    "part":item.map(|i|i.get()),"message_index":message,
                }),
            })
        }
        None => None,
    };
    let saved = repository.snapshot(args.account)?;
    let collected: Vec<_> = collectibles::collected_keys(&saved)
        .map_err(|e| format!("collected rows: {e:?}"))?
        .into_iter()
        .map(|key| {
            let entry = content.entry(key);
            serde_json::json!({
                "key":key,
                "id":entry.map(|e|e.id.as_str()),
                "family":entry.map(|e|e.family.name()),
                "record":awards::State::load(&saved).ok().and_then(|s|s.collectibles.get(&key).map(|r|serde_json::json!({"name":r.name,"screenshot":r.screenshot,"modified":r.modified}))),
            })
        })
        .collect();
    let inbox: Vec<_> = saved
        .items
        .values()
        .filter(|i| i.state == CLAIMABLE)
        .map(|i| serde_json::json!({"item":i.id.get(),"definition":hex(&i.definition.0)}))
        .collect();
    Ok(serde_json::json!({
        "account":args.account.hex(),"generation":saved.generation,"previous_generation":before,
        "roster":content.entries.len(),"spots":content.spots.len(),
        "collected":collected,"parts_inbox":inbox,"completed":completed,
    }))
}
pub fn main(args: impl Iterator<Item = OsString>) -> ExitCode {
    let mut args = args.peekable();
    if args.peek().is_some_and(|a| a == "--help" || a == "-h") {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let args = match parse(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n{HELP}");
            return ExitCode::from(2);
        }
    };
    let result = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(Box::<dyn std::error::Error>::from)
        .and_then(|t| run(&args, Timestamp(t.as_secs())));
    match result {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("collectibles operation failed: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn completion_requires_a_collectible_and_the_expected_generation() {
        let base = [
            "--state-directory",
            "existing",
            "--local-account",
            "01010101010101010101010101010101",
            "--persistent-content",
            "tables.json",
            "--item-content",
            "items.json",
            "--collectible-content",
            "collectibles.json",
        ];
        assert!(
            parse(base.into_iter().map(Into::into))
                .unwrap()
                .collect
                .is_none()
        );
        for extra in [
            vec!["--collect", "Donut_002"],
            vec!["--expected-generation", "1"],
            vec!["--screenshot", "5"],
            vec!["--collect", "", "--expected-generation", "1"],
            vec!["--collect", "Donut_002", "--expected-generation", "x"],
            vec![
                "--collect",
                "Donut_002",
                "--expected-generation",
                "1",
                "--screenshot",
                "-1",
            ],
            vec![
                "--collect",
                "a",
                "--collect",
                "b",
                "--expected-generation",
                "1",
            ],
            vec!["--unknown", "1"],
        ] {
            assert!(parse(base.into_iter().chain(extra).map(Into::into)).is_err());
        }
        assert_eq!(
            parse(
                base.into_iter()
                    .chain(["--collect", "Donut_002", "--expected-generation", "7"])
                    .map(Into::into)
            )
            .unwrap()
            .collect,
            Some(("Donut_002".into(), 7, 0))
        );
        assert_eq!(
            parse(
                base.into_iter()
                    .chain([
                        "--collect",
                        "3037363980",
                        "--expected-generation",
                        "7",
                        "--screenshot",
                        "174926430"
                    ])
                    .map(Into::into)
            )
            .unwrap()
            .collect,
            Some(("3037363980".into(), 7, 174_926_430))
        );
        assert!(parse(["--local-account", "zz"].into_iter().map(Into::into)).is_err());
    }
}
