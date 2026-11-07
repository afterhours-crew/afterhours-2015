// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use clap::Parser;

fn spec(dir: &Path, name: &str, script: &str) -> SpawnSpec {
    let path = dir.join(if cfg!(windows) {
        format!("{name}.cmd")
    } else {
        format!("{name}.sh")
    });
    let script = if cfg!(windows) {
        format!("@echo off\n{script}")
    } else {
        script.to_owned()
    };
    std::fs::write(&path, script).unwrap();
    let (executable, mut arguments) = if cfg!(windows) {
        ("cmd", vec!["/C".into()])
    } else {
        ("sh", vec![])
    };
    arguments.push(path.to_str().unwrap().into());
    SpawnSpec {
        executable: executable.into(),
        arguments,
        working_directory: dir.into(),
        stdout_log: dir.join(format!("{name}.json")),
        stdout_keeps: Keep::Start,
        stderr_log: dir.join(format!("{name}.stderr.log")),
        environment: vec![],
        capture_first_line: false,
        map_feed: false,
    }
}
#[test]
fn helper_accepts_only_complete_successful_json_and_has_a_bounded_deadline() {
    let dir = crate::testing::scratch("story-tool");
    let good = if cfg!(windows) {
        "echo {\"version\":1}"
    } else {
        "echo '{\"version\":1}'"
    };
    assert_eq!(
        execute(&spec(&dir, "ok", good), Duration::from_secs(5)).unwrap()["version"],
        1
    );
    let failed = if cfg!(windows) {
        "@echo off\necho {\"version\":1}\nexit /b 7"
    } else {
        "echo '{\"version\":1}'\nexit 7"
    };
    assert!(execute(&spec(&dir, "failed", failed), Duration::from_secs(5)).is_err());
    assert!(
        execute(
            &spec(&dir, "invalid", "echo invalid-json"),
            Duration::from_secs(5)
        )
        .is_err()
    );
    let hanging = if cfg!(windows) {
        "@echo off\n:again\ngoto again"
    } else {
        "while :; do :; done"
    };
    let started = Instant::now();
    assert!(execute(&spec(&dir, "deadline", hanging), Duration::from_millis(50)).is_err());
    assert!(started.elapsed() < Duration::from_secs(3));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn apply_requires_the_exact_preview_and_preview_cannot_also_apply() {
    use crate::cli::{Cli, Command};
    let parse = |options: Vec<&str>| {
        Cli::try_parse_from(["afterhours", "story"].into_iter().chain(options))
    };
    assert!(parse(vec!["--preview", "9007199254740993"]).is_ok());
    for options in [
        vec!["--apply", "7"],
        vec!["--apply", "7", "--expected-generation", "1"],
        vec![
            "--preview",
            "7",
            "--apply",
            "21",
            "--expected-generation",
            "1",
            "--plan-id",
            "hash",
        ],
        vec!["--expected-generation", "1"],
        vec!["--plan-id", "hash"],
    ] {
        assert!(parse(options).is_err());
    }
    let Command::Story(args) = parse(vec![
        "--apply",
        "21",
        "--expected-generation",
        "9007199254740993",
        "--plan-id",
        "hash",
    ])
    .unwrap()
    .command
    else {
        panic!()
    };
    assert_eq!(
        args.expected_generation.as_deref(),
        Some("9007199254740993")
    );
}

/// A stand-in server that answers one story command with `record`.
fn fake_server(dir: &Path, name: &str, record: &serde_json::Value) -> std::path::PathBuf {
    let line = serde_json::to_string(record).unwrap();
    let path = dir.join(if cfg!(windows) {
        format!("{name}.cmd")
    } else {
        format!("{name}.sh")
    });
    if cfg!(windows) {
        std::fs::write(&path, format!("@echo off\r\necho {line}\r\n")).unwrap();
    } else {
        std::fs::write(&path, format!("#!/bin/sh\nprintf '%s\n' '{line}'\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    path
}

/// The launcher's own part of `story --preview`, `--apply` and `--apply
/// --restart` is read-only: a schema-5 save passes its inspection with its
/// file unchanged and the command reaches the server, which owns migration.
/// Schema 4 is refused with the version message before any server starts.
#[test]
fn edits_pass_a_version_5_save_to_the_server_unchanged_and_refuse_version_4_first() {
    use nfs_storage::{InventoryRepository, SqliteRepository};
    let data = crate::testing::scratch("story-edit-v5");
    let repo =
        SqliteRepository::open_owned_directory(&data.join("artifacts").join("account")).unwrap();
    let account = nfs_storage::AccountId::from_owned_config([23; 16]).unwrap();
    let id = account.hex();
    repo.open(account).unwrap();
    crate::records::write_new_json(
        &data.join("account.json"),
        &crate::records::AccountRecord::post_intro(id.clone()),
    )
    .unwrap();
    let content = data.join("content");
    std::fs::create_dir(&content).unwrap();
    let path = repo.path(account);
    crate::testing::downgrade(&path, crate::testing::V5);
    let bytes = std::fs::read(&path).unwrap();
    let tools = crate::testing::scratch("story-edit-v5-tools");
    let hash = "ab".repeat(32);
    let preview = |restart: bool| {
        let mut record = serde_json::json!({"version":1,"account_id":id,"generation":"0",
            "source_checkpoint":"after-intro","target_checkpoint":"after-intro","operation_id":"1",
            "plan_id":hash,"completes":[],"reopens":[],"can_apply":true,"reasons":[],
            "starters":[],"starter":null});
        if restart {
            record["restart"] = true.into();
        }
        record
    };
    let applied = |restart: bool| {
        let mut record = serde_json::json!({"version":1,"account_id":id,"previous_generation":"0",
            "generation":"1","target_checkpoint":"after-intro","replayed":false,
            "backup":{"id":hash,"generation":"0","database_sha256":hash},"starter":null});
        if restart {
            record["restart"] = true.into();
        }
        record
    };
    let args = |server: std::path::PathBuf, apply: bool, restart: bool| StoryArgs {
        restart,
        starter: None,
        account_id: None,
        content_dir: Some(content.clone()),
        preview: (!apply).then(|| "after-intro".to_owned()),
        apply: apply.then(|| "after-intro".to_owned()),
        expected_generation: apply.then(|| "0".to_owned()),
        plan_id: apply.then(|| hash.clone()),
        server: Some(server),
    };
    let context = super::super::Context {
        data_dir: data.clone(),
        json: true,
        bundled_server: None,
    };
    let commands = [
        (
            fake_server(&tools, "preview", &preview(false)),
            false,
            false,
        ),
        (fake_server(&tools, "apply", &applied(false)), true, false),
        (
            fake_server(&tools, "restart-preview", &preview(true)),
            false,
            true,
        ),
        (fake_server(&tools, "restart", &applied(true)), true, true),
    ];
    for (server, apply, restart) in &commands {
        story(&context, &args(server.clone(), *apply, *restart)).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
    assert_eq!(
        std::fs::read_dir(data.join("story-commands"))
            .unwrap()
            .count(),
        commands.len()
    );

    crate::testing::downgrade(&path, crate::testing::V5_TO_V4);
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_dir_all(data.join("story-commands")).unwrap();
    for (server, apply, restart) in &commands {
        assert_eq!(
            story(&context, &args(server.clone(), *apply, *restart)).unwrap_err(),
            crate::profile::storage_failure(nfs_storage::Error::Version)
        );
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
    assert!(!data.join("story-commands").exists(), "no server started");
    drop(repo);
    std::fs::remove_dir_all(data).unwrap();
    std::fs::remove_dir_all(tools).unwrap();
}
