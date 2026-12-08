// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Installed-game checks use the shipped single-file bundle in a fresh data folder.
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

#[path = "../../../tools/specs/steps.rs"]
mod steps;

const CLI: &str = include_str!("../../../specs/launcher/commands-and-exit-codes.feature");
const SETUP: &str = include_str!("../../../specs/launcher/preflight-and-setup.feature");

fn record(output: &Output) -> Value {
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("one complete JSON result on stdout")
}

struct World {
    executable: PathBuf,
    game: PathBuf,
    data: PathBuf,
    output: Option<Output>,
    account: String,
    saved: Vec<u8>,
    server: Option<std::process::Child>,
    endpoint: String,
    token: String,
    response: Value,
}

impl World {
    fn new(id: &str) -> Self {
        let game = PathBuf::from(
            std::env::var_os("AFTERHOURS_GAME_DIR")
                .expect("set AFTERHOURS_GAME_DIR to the supported installed game"),
        );
        assert!(
            game.join("NFS16.exe").is_file(),
            "missing supported installation at {}",
            game.display()
        );
        let root =
            std::env::temp_dir().join(format!("afterhours-spec-{id}-{}", std::process::id()));
        fs::create_dir(&root).expect("a fresh fixture directory");
        let data = root.join("data");
        fs::create_dir(&data).unwrap();
        // Cargo can replace the build artifact while another suite runs.
        // A release installation uses one immutable binary for every child.
        let built = std::path::Path::new(env!("CARGO_BIN_EXE_Afterhours"));
        let executable = root.join(built.file_name().unwrap());
        fs::copy(built, &executable).unwrap();
        Self {
            executable,
            game,
            data,
            output: None,
            account: String::new(),
            saved: Vec::new(),
            server: None,
            endpoint: String::new(),
            token: String::new(),
            response: Value::Null,
        }
    }

    fn call(&self, command: &str) -> Output {
        let mut cmd = Command::new(&self.executable);
        cmd.args([command, "--json", "--data-dir"]).arg(&self.data);
        if command == "setup" {
            cmd.arg("--game-dir").arg(&self.game);
        }
        cmd.output().unwrap()
    }

    /// Reuse only extracted game files and compiled policy. Private setup still
    /// fingerprints the game and validates its copies before serving.
    fn seed_content(&self) -> PathBuf {
        use nfs_afterhours::digest::{is_sha256_hex, sha256_file};

        let _cache = cache_lock();

        // A changed binary can change extraction semantics even for the same
        // game. Cargo owns this disposable cache and removes it on cargo clean.
        let cache = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("installed-bundle-spec-content")
            .join(sha256_file(&self.executable).unwrap());
        let prepared = record(
            &Command::new(&self.executable)
                .args(["--afterhours-server", "prepare-local", "--root"])
                .arg(&cache)
                .arg("--game-dir")
                .arg(&self.game)
                .output()
                .unwrap(),
        );
        let fingerprint = prepared["install_content"]["fingerprint"].as_str().unwrap();
        assert!(is_sha256_hex(fingerprint));
        let content = Path::new("artifacts/content").join(fingerprint);
        let private = self.data.join(&content);
        fs::create_dir_all(&private).unwrap();
        for entry in fs::read_dir(cache.join(content)).unwrap() {
            let entry = entry.unwrap();
            assert!(entry.file_type().unwrap().is_file());
            fs::copy(entry.path(), private.join(entry.file_name())).unwrap();
        }
        let policy = Path::new("artifacts/prepared-content");
        copy_prepared_bins(&cache.join(policy), &self.data.join(policy));
        cache
    }

    fn start_api_server(&mut self) {
        let runtime = Path::new("artifacts/prepared-runtime");
        let shared = self.seed_content().join(runtime);
        let private = self.data.join(runtime);
        {
            let _cache = cache_lock();
            copy_prepared_bins(&shared, &private);
        }
        self.start_server(true);
        // Only a real server that reached Ready can supply the next host's
        // static compiler products. Each private server validates its copies.
        let _cache = cache_lock();
        copy_prepared_bins(&private, &shared);
    }

    fn start_server(&mut self, serve_api: bool) {
        use std::{
            process::Stdio,
            time::{Duration, Instant},
        };
        let mut cmd = Command::new(&self.executable);
        cmd.args([
            "serve",
            "--server-only",
            "--player-name",
            "API Driver",
            "--game-dir",
        ])
        .arg(&self.game)
        .arg("--data-dir")
        .arg(&self.data)
        .stdin(Stdio::null())
        .stdout(fs::File::create(self.data.join("serve.stdout")).unwrap())
        .stderr(fs::File::create(self.data.join("serve.stderr")).unwrap());
        if serve_api {
            cmd.arg("--api");
        } else {
            cmd.arg("--json");
        }
        self.server = Some(cmd.spawn().unwrap());
        let deadline = Instant::now() + Duration::from_secs(360);
        loop {
            let child = self.server.as_mut().unwrap();
            if let Some(status) = child.try_wait().unwrap() {
                let stderr = fs::read_to_string(self.data.join("serve.stderr")).unwrap();
                // In API mode failures are emitted as events on stdout. Only
                // print the final message; the startup event carries a token.
                let events = fs::read_to_string(self.data.join("serve.stdout")).unwrap();
                let message = events
                    .lines()
                    .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                    .find(|event| event["event"] == "final")
                    .and_then(|event| event["message"].as_str().map(str::to_owned));
                let report = self.call("status");
                let report = String::from_utf8_lossy(&report.stdout);
                panic!("server stopped during setup ({status}): {message:?} {stderr}\n{report}");
            }
            let status = record(&self.call("status"));
            if status["session"]["state"] == "ready" {
                assert!(status["session"]["server_pid"].as_u64().unwrap() > 0);
                assert_eq!(status["session"]["game_running"], false);
                if serve_api {
                    let api = record(&self.call("api"));
                    self.endpoint = api["url"]
                        .as_str()
                        .unwrap()
                        .strip_prefix("http://")
                        .unwrap()
                        .to_owned();
                    self.token = api["token"].as_str().unwrap().to_owned();
                }
                break;
            }
            assert!(Instant::now() < deadline, "server did not become ready");
            std::thread::sleep(Duration::from_millis(150));
        }
    }

    fn request(&self, method: &str, path: &str, body: &str) -> Value {
        use std::io::{Read, Write};
        let mut connection = std::net::TcpStream::connect(&self.endpoint).unwrap();
        connection
            .set_read_timeout(Some(std::time::Duration::from_secs(15)))
            .unwrap();
        write!(connection, "{method} {path} HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", self.endpoint, self.token, body.len()).unwrap();
        let mut response = String::new();
        connection.read_to_string(&mut response).unwrap();
        let (header, body) = response.split_once("\r\n\r\n").unwrap();
        assert_eq!(
            header.split_whitespace().nth(1),
            Some("200"),
            "{header}: {body}"
        );
        serde_json::from_str(body).unwrap()
    }

    fn selected(&self) -> String {
        let account: Value =
            serde_json::from_slice(&fs::read(self.data.join("account.json")).unwrap()).unwrap();
        account["local_account"].as_str().unwrap().to_owned()
    }

    fn database(&self) -> PathBuf {
        self.data
            .join("artifacts/account")
            .join(format!("{}.sqlite", self.selected()))
    }

    fn bank(&self) -> Command {
        let mut cmd = Command::new(&self.executable);
        cmd.args(["--afterhours-server", "bank", "--state-directory"])
            .arg(self.data.join("artifacts/account"))
            .arg("--local-account")
            .arg(self.selected());
        cmd
    }
}

/// The scenarios of this process, and other test processes, run side by side:
/// each has its own fresh data folder, its own copy of the executable and,
/// serving without a game, ports the system picks. The one thing they share is
/// the prepared cache. Whoever prepares it, copies from it or copies into it
/// holds this lock, one at a time across threads and processes.
fn cache_lock() -> fs::File {
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(std::env::temp_dir().join("afterhours-installed-bundle-tests.lock"))
        .unwrap();
    lock.lock().unwrap();
    lock
}

/// Copy only digest-named compiler products, excluding locks and staging files.
fn copy_prepared_bins(from: &Path, to: &Path) {
    if !from.exists() {
        return;
    }
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "bin")
            || !path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(nfs_afterhours::digest::is_sha256_hex)
        {
            continue;
        }
        assert!(entry.file_type().unwrap().is_file());
        let target = to.join(entry.file_name());
        // A concurrent test invocation or an interruption cannot expose a
        // partly written product. Sources and destinations have separate files.
        let staged = target.with_extension(format!("pending-{}", std::process::id()));
        fs::copy(path, &staged).unwrap();
        fs::rename(staged, target).unwrap();
    }
}

impl Drop for World {
    fn drop(&mut self) {
        if let Some(mut child) = self.server.take() {
            let _ = self.call("stop");
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
            while matches!(child.try_wait(), Ok(None)) && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = fs::remove_dir_all(self.executable.parent().unwrap());
    }
}

fn run(feature: &str, id: &str) {
    steps::run(
        feature,
        id,
        || World::new(id),
        |w, keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "the player has chosen a supported installation and a fresh data folder",
                )
                | (
                    "Given",
                    "the player selected a fresh data folder and the supported installed game",
                ) => {
                    assert!(fs::read_dir(&w.data).unwrap().next().is_none());
                }
                (
                    "Given",
                    "the player already has a local driver and a saved game in this data folder",
                )
                | ("Given", "an existing local driver has a saved bank balance") => {
                    if id == "SAV-ACC-001" {
                        w.seed_content();
                    }
                    record(&w.call("setup"));
                    w.account = w.selected();
                    let bank = record(&w.bank().output().unwrap());
                    let grant = record(
                        &w.bank()
                            .args([
                                "--set",
                                "7621",
                                "--expected-generation",
                                &bank["generation"].as_u64().unwrap().to_string(),
                            ])
                            .output()
                            .unwrap(),
                    );
                    assert_eq!(grant["balance"], 7621);
                    w.saved = fs::read(w.database()).unwrap();
                }
                ("When", "setup completes successfully with JSON output requested")
                | ("When", "that same data folder is prepared again")
                | ("When", "standalone setup completes")
                | ("When", "setup runs again against the same folder") => {
                    w.output = Some(w.call("setup"));
                }
                (
                    "Then",
                    "the command exits with code 0 and its standard output is one final status object",
                ) => {
                    let status = record(w.output.as_ref().unwrap());
                    assert_eq!(status["action"], "setup");
                    assert_eq!(status["state"], "finished");
                    assert_eq!(status["version"], 1);
                }
                ("Then", "progress is written to standard error") => {
                    let stderr = String::from_utf8_lossy(&w.output.as_ref().unwrap().stderr);
                    assert!(
                        stderr.contains("Checking your game")
                            && stderr.contains("Preparing your game data"),
                        "{stderr}"
                    );
                }
                ("Then", "a separate local driver save exists") => {
                    record(w.output.as_ref().unwrap());
                    assert!(w.database().is_file());
                    let bank = record(&w.bank().output().unwrap());
                    assert_eq!(bank["account"], w.selected());
                    assert!(bank["generation"].as_u64().unwrap() > 0);
                }
                ("Then", "neither the game nor the server is running") => {
                    let status = &record(&w.call("status"))["session"];
                    assert_eq!(status["state"], "finished");
                    assert_eq!(status["action"], "setup");
                    assert_eq!(status["game_running"], false);
                    assert_eq!(status["server_pid"], Value::Null);
                    assert_eq!(status["game_pid"], Value::Null);
                }
                (
                    "Then",
                    "the same driver stays selected and the existing saved progress is preserved",
                )
                | ("Then", "the original driver keeps the saved balance without a top-up") => {
                    record(w.output.as_ref().unwrap());
                    assert_eq!(w.selected(), w.account);
                    assert_eq!(fs::read(w.database()).unwrap(), w.saved);
                    assert_eq!(record(&w.bank().output().unwrap())["balance"], 7621);
                }
                ("Given", "a server is serving and no game is running on it")
                | ("Given", "the server is running in the selected data folder")
                | ("Given", "the running server has a selected saved driver") => {
                    w.start_api_server()
                }
                ("When", "a connected front end asks for session status") => {
                    w.response = w.request("GET", "/v1/status", "");
                }
                ("Then", "the server reports ready") => {
                    assert_eq!(w.response["session"]["state"], "ready")
                }
                (
                    "When",
                    "a connected front end saves a traffic percentage and a roaming rival limit",
                ) => {
                    let result = w.request(
                        "PUT",
                        "/v1/settings",
                        r#"{"traffic_percent":150,"rival_limit":2}"#,
                    );
                    assert_eq!(result["saved"], true);
                }
                (
                    "Then",
                    "a terminal reading the world settings from that folder reports both saved values",
                ) => {
                    let settings = record(&w.call("settings"));
                    assert_eq!(settings["traffic_percent"], 150);
                    assert_eq!(settings["rival_limit"], 2);
                }
                (
                    "When",
                    "the front end and the terminal each request the selected driver's profile",
                ) => {
                    w.response = w.request("GET", "/v1/profile", "");
                    w.output = Some(w.call("profile"));
                }
                ("Then", "they receive the same driver profile") => {
                    assert_eq!(w.response["identity"]["display_name"], "API Driver");
                    assert_eq!(w.response["account_id"], w.selected());
                    assert_eq!(w.response, record(w.output.as_ref().unwrap()));
                }
                ("Given", "content from this game installation was prepared on a previous run") => {
                    record(&w.call("setup"));
                }
                (
                    "When",
                    "a later terminal launch verifies that the prepared content can be reused",
                ) => {
                    w.start_server(false);
                    record(&w.call("stop"));
                    w.output = Some(w.server.take().unwrap().wait_with_output().unwrap());
                }
                ("Then", "it reports that extraction was skipped") => {
                    let output = w.output.as_ref().unwrap();
                    assert!(output.status.success());
                    let progress = fs::read_to_string(w.data.join("serve.stderr")).unwrap();
                    assert!(progress.contains("extraction skipped"), "{progress}");
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: LCH-CLI-001
// Spec: LCH-CLI-001
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR and a supported installation under an ordinary user"]
fn executes_lch_cli_001() {
    run(CLI, "LCH-CLI-001");
}

// Executes: LCH-PRE-002
// Spec: LCH-PRE-002
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR and a supported installation under an ordinary user"]
fn executes_lch_pre_002() {
    run(SETUP, "LCH-PRE-002");
}

// Executes: LCH-PRE-003
// Spec: LCH-PRE-003
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR and a supported installation under an ordinary user"]
fn executes_lch_pre_003() {
    run(SETUP, "LCH-PRE-003");
}

// Executes: SAV-ACC-001
// Spec: SAV-ACC-001
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR and a supported installation under an ordinary user"]
fn executes_sav_acc_001() {
    run(
        include_str!("../../../specs/saves/local-account.feature"),
        "SAV-ACC-001",
    );
}

const API: &str = include_str!("../../../specs/launcher/session-api.feature");

// Executes: LCH-API-001
// Spec: LCH-API-001
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR, an ordinary user and loopback sockets"]
fn executes_lch_api_001() {
    run(API, "LCH-API-001");
}

// Executes: LCH-API-002
// Spec: LCH-API-002
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR, an ordinary user and loopback sockets"]
fn executes_lch_api_002() {
    run(API, "LCH-API-002");
}

// Executes: LCH-API-003
// Spec: LCH-API-003
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR, an ordinary user and loopback sockets"]
fn executes_lch_api_003() {
    run(API, "LCH-API-003");
}

// Executes: LCH-PRE-004
// Spec: LCH-PRE-004
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR, an ordinary user and loopback sockets"]
fn executes_lch_pre_004() {
    run(SETUP, "LCH-PRE-004");
}
