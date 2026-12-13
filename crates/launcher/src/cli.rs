// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Command-line surface. Parsing only; behavior lives in the commands.

use crate::exit::Exit;
use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

const LONG_ABOUT: &str = "\
Prepare, start and supervise the Afterhours 2015 local server, and on Windows
also start and route the installed game.

Everything the launcher writes goes into one dedicated data directory. It
reads the existing client registration but changes no registry value, service,
firewall, DNS or hosts setting, never asks for elevation and never modifies
game files. Run it as an ordinary user.

Typical first run on Windows:
  nfs-afterhours check --game-dir \"F:\\EA Games\\Need for Speed\"
  nfs-afterhours start --game-dir \"F:\\EA Games\\Need for Speed\"

Server only, any platform:
  nfs-afterhours serve --game-dir /mnt/games/nfs2015";

/// `nfs-afterhours`: launcher for the Afterhours 2015 local server and game.
#[derive(Debug, Parser)]
#[command(
    name = "nfs-afterhours",
    version,
    about = "Launcher for the Afterhours 2015 local server and game",
    long_about = LONG_ABOUT,
    after_help = Exit::TABLE,
    after_long_help = Exit::TABLE,
    propagate_version = true,
    disable_help_subcommand = true
)]
pub struct Cli {
    #[command(flatten)]
    pub global: Global,
    #[command(subcommand)]
    pub command: Command,
}

/// Options accepted by every subcommand.
#[derive(Debug, Clone, Args)]
pub struct Global {
    /// Dedicated local directory for accounts, content, logs and sessions.
    ///
    /// Defaults to %LOCALAPPDATA%\Afterhours2015 on Windows,
    /// ~/Library/Application Support/Afterhours2015 on macOS and
    /// $XDG_DATA_HOME/afterhours2015 elsewhere. Keep it outside the game
    /// installation; drive roots, network shares and linked paths are refused.
    #[arg(long, global = true, value_name = "DIR")]
    pub data_dir: Option<PathBuf>,

    /// Print results as one JSON object instead of text.
    ///
    /// Each object has a `version`; `schema <record>` prints its JSON Schema.
    #[arg(long, global = true)]
    pub json: bool,
}

/// Arguments shared by the commands that need the installation.
#[derive(Debug, Clone, Args)]
pub struct GameArgs {
    /// Installed Need for Speed (2015) directory containing NFS16.exe.
    #[arg(long, value_name = "DIR")]
    pub game_dir: PathBuf,

    /// Built nfs-server executable.
    ///
    /// Defaults to nfs-server next to this executable, which is where
    /// `cargo build --release` puts both.
    #[arg(long, value_name = "PATH")]
    pub server: Option<PathBuf>,
}

/// Arguments for commands that create or run a session.
#[derive(Debug, Clone, Args)]
pub struct SessionArgs {
    #[command(flatten)]
    pub game: GameArgs,

    /// Display name for the first account. Does not rename an existing one.
    #[arg(long, value_name = "NAME", default_value = "Driver")]
    pub player_name: String,
    /// Storage account assigned by the desktop launcher's profile service.
    #[arg(long)]
    pub account_id: Option<String>,
    /// Provision the assigned ID on its first local launch.
    #[arg(long, requires = "account_id")]
    pub initialize_account: bool,

    /// Record raw protocol payloads for diagnosis.
    ///
    /// Recordings can contain identities and local authentication inputs.
    /// Review them before sharing. Off by default.
    #[arg(long)]
    pub record_protocol: bool,

    /// Amount of ambient traffic, as a percentage of the original (0-300).
    ///
    /// 0 turns traffic off. Saved in settings.json in the data directory and
    /// used by later sessions until changed. Default: 100.
    #[arg(long, value_name = "PERCENT", value_parser = clap::value_parser!(u16).range(0..=i64::from(crate::settings::MAX_TRAFFIC_PERCENT)))]
    pub traffic: Option<u16>,

    /// Number of roaming rivals to keep active (0-15), or `original`.
    ///
    /// 0 turns rivals off; `original` restores the original number. The
    /// game's own rivals are capped at the number and, where the installed
    /// racers allow, more are added up to it. Saved in settings.json in the
    /// data directory like --traffic.
    #[arg(long, value_name = "COUNT", value_parser = crate::settings::parse_rivals)]
    pub rivals: Option<crate::settings::Rivals>,

    /// Start the game with this Frosty mod pack: the folder of that name in
    /// the game's ModData folder, as Frosty Mod Manager built it.
    ///
    /// The game is started with `-dataPath` and the pack's folder, as Frosty
    /// Mod Manager starts it; nothing is changed in the game or the pack. A
    /// pack that is missing, unfinished or built for another copy of the
    /// game is refused before anything starts. Every game the session
    /// starts uses it. Needs a session that starts the game (Windows).
    #[arg(long, value_name = "NAME")]
    pub mod_pack: Option<String>,

    /// Report the session as JSON lines on stdout instead of console text.
    ///
    /// One object per line: `session` when the session directory exists,
    /// `status` for every state change, `diagnostic` for each line the
    /// server, game or preparation writes to stderr, and `final` last with
    /// the exit code. Schema: `nfs-afterhours schema event`. Human output
    /// is silenced; the session keeps running if the reader goes away.
    #[arg(long)]
    pub events: bool,

    /// Serve the session over HTTP on this computer for a desktop front end.
    ///
    /// The supervisor listens on 127.0.0.1 at a port the system picks and
    /// answers `/v1/info`, `/v1/status`, `/v1/events` (the event records as
    /// server-sent events, map positions included), `/v1/stop`, `/v1/play`,
    /// `/v1/settings` (read and change the saved traffic and rivals) and
    /// `/v1/profile`. The address and a token every request must carry are
    /// written to api.json in the session directory and printed by
    /// `nfs-afterhours api`. The session does not depend on any client.
    /// Console text is silenced; standard output holds only the `session`
    /// and `final` event lines (every event with --events).
    #[arg(long)]
    pub api: bool,
    /// Serve the session API on this port instead of one the system picks,
    /// so a launcher finds it again after the server restarts or knows it in
    /// advance. Needs --api.
    #[arg(long, value_name = "PORT", requires = "api", value_parser = clap::value_parser!(u16).range(1..))]
    pub api_port: Option<u16>,
}

/// Arguments for `serve`.
#[derive(Debug, Clone, Args)]
pub struct ServeArgs {
    #[command(flatten)]
    pub session: SessionArgs,

    /// Serve without game support, so `play` is unavailable (Windows).
    ///
    /// By default a Windows serve session is ready to host the game: it runs
    /// the same checks as `start` (activation helper, registration, no EA
    /// app or game running, port 3216 free) and starts the server as `start`
    /// does. With this flag none of that applies, as on other platforms.
    #[arg(long)]
    pub server_only: bool,

    /// Listen on this IPv4 address of this computer instead of 127.0.0.1,
    /// so a launcher on another PC on your network reaches this server.
    ///
    /// The server and, with --api, its API bind this one address and give
    /// it to the game. Needs --server-only.
    #[arg(long, value_name = "ADDRESS", requires = "server_only", value_parser = parse_listen)]
    pub listen: Option<std::net::Ipv4Addr>,
}

/// A `--listen` address: one IPv4 address that can be given to the game.
fn parse_listen(value: &str) -> std::result::Result<std::net::Ipv4Addr, String> {
    match value.parse::<std::net::Ipv4Addr>() {
        Ok(ip) if !ip.is_unspecified() && !ip.is_multicast() && !ip.is_broadcast() => Ok(ip),
        _ => Err("expected one IPv4 address of this computer, such as 192.168.1.20".into()),
    }
}

/// Arguments for `sessions`.
#[derive(Debug, Clone, Args)]
pub struct SessionsArgs {
    /// Most sessions to list, newest first (1-200).
    #[arg(long, value_name = "N", default_value_t = 20, value_parser = clap::value_parser!(u16).range(1..=200))]
    pub limit: u16,

    /// Show only the session with this 32-character ID.
    #[arg(long, value_name = "ID")]
    pub id: Option<String>,
}

/// Arguments for `car-images`.
#[derive(Debug, Clone, Args)]
pub struct CarImagesArgs {
    /// Installed game to read the images from, read-only. Defaults to the
    /// one the current session started, then the registered one.
    #[arg(long, value_name = "DIR")]
    pub game_dir: Option<PathBuf>,
}

/// Arguments for `map-images`.
#[derive(Debug, Clone, Args)]
pub struct MapImagesArgs {
    /// Installed game to read the map from, read-only. Defaults to the one
    /// the current session started, then the registered one.
    #[arg(long, value_name = "DIR")]
    pub game_dir: Option<PathBuf>,
}

/// Arguments for `start`.
#[derive(Debug, Clone, Args)]
pub struct StartArgs {
    #[command(flatten)]
    pub session: SessionArgs,

    /// Play against your server at this address instead of starting one
    /// here: `http://<address>:<port>`, as that server's `api --json`
    /// prints it. Needs --token.
    ///
    /// The game runs on this computer and is routed to a relay here, which
    /// forwards it to that server; start the server there with `serve
    /// --server-only --api --listen <address>`.
    #[arg(long, value_name = "URL", requires = "token")]
    pub remote: Option<String>,

    /// That server's API token, as its `api --json` prints it.
    #[arg(long, value_name = "TOKEN", requires = "remote")]
    pub token: Option<String>,
}

/// Arguments for the internal `relay` command.
#[derive(Debug, Clone, Args)]
pub struct RelayArgs {
    /// The server's redirector.
    #[arg(long, value_name = "ADDRESS")]
    pub redirector: std::net::SocketAddrV4,
    /// The server's launcher services.
    #[arg(long, value_name = "ADDRESS")]
    pub launcher_services: std::net::SocketAddrV4,
    /// Port on 127.0.0.1 for the game's launcher services.
    #[arg(long, value_name = "PORT", default_value_t = crate::platform::LSX_PORT)]
    pub lsx_port: u16,
    /// Stop when this file appears, as the server does.
    #[arg(long, value_name = "FILE")]
    pub stop_file: PathBuf,
}

/// Arguments for `profile`. The default is the selected save, as the
/// session API's `GET /v1/profile` reads it.
#[derive(Debug, Clone, Default, Args)]
pub struct ProfileArgs {
    /// List every saved driver: name, REP level, bank and last save.
    #[arg(long, conflicts_with = "account_id")]
    pub list: bool,

    /// The 32-character account ID to show. Defaults to the account in
    /// account.json.
    #[arg(long, value_name = "ID")]
    pub account_id: Option<String>,

    /// Use one externally assigned career for both detailed and list views.
    #[arg(long, conflicts_with = "account_id")]
    pub assigned_account: Option<String>,

    /// Prepared content directory for REP thresholds, table schemas and car
    /// blueprints. Defaults to the one the current session prepared.
    #[arg(long, value_name = "DIR")]
    pub content_dir: Option<PathBuf>,

    /// Installed game to read localized car names from, read-only. Defaults
    /// to the one the current session started, then the registered one.
    #[arg(long, value_name = "DIR", conflicts_with = "list")]
    pub game_dir: Option<PathBuf>,

    /// Locale of the car names, such as en_US or de_DE. Defaults to the
    /// game's registered locale, then en_US.
    #[arg(long, value_name = "LOCALE", conflicts_with = "list")]
    pub language: Option<String>,
}

/// Arguments for the story view and server-owned checkpoint commands.
#[derive(Debug, Clone, Default, Args)]
pub struct StoryArgs {
    /// Start the entire career over at the opening, with a verified backup.
    /// Pass with both preview and apply; ordinary checkpoint edits keep rewards.
    #[arg(long)]
    pub restart: bool,
    /// First-car definition returned by this checkpoint's preview.
    #[arg(long, value_name = "GUID")]
    pub starter: Option<String>,
    /// Account ID; defaults to the selected driver.
    #[arg(long, value_name = "ID")]
    pub account_id: Option<String>,
    /// Prepared installation content; defaults to the current session's cache.
    #[arg(long, value_name = "DIR")]
    pub content_dir: Option<PathBuf>,
    /// Preview a checkpoint using the server's current save and rules.
    #[arg(long, value_name = "CHECKPOINT", conflicts_with = "apply")]
    pub preview: Option<String>,
    /// Apply a supported checkpoint from an exact preview. Stop the game/server first.
    #[arg(long, value_name = "CHECKPOINT", requires_all = ["expected_generation", "plan_id"])]
    pub apply: Option<String>,
    /// Save generation returned by the preview, as an exact decimal string.
    #[arg(long, value_name = "GENERATION", requires = "apply")]
    pub expected_generation: Option<String>,
    /// Preview hash; rejects changes to the save, checkpoint or prepared rules.
    #[arg(long, value_name = "HASH", requires = "apply")]
    pub plan_id: Option<String>,
    /// Standalone server executable; defaults to the bundled server.
    #[arg(long, value_name = "PATH")]
    pub server: Option<PathBuf>,
}

/// Arguments for `settings`.
#[derive(Debug, Clone, Args)]
pub struct SettingsArgs {
    /// Save the amount of ambient traffic, as a percentage of the original
    /// (0-300); 0 turns traffic off.
    #[arg(long, value_name = "PERCENT", value_parser = clap::value_parser!(u16).range(0..=i64::from(crate::settings::MAX_TRAFFIC_PERCENT)))]
    pub traffic: Option<u16>,

    /// Save the number of roaming rivals to keep active (0-15), or
    /// `original`.
    #[arg(long, value_name = "COUNT", value_parser = crate::settings::parse_rivals)]
    pub rivals: Option<crate::settings::Rivals>,
}

#[derive(Debug, Clone, Subcommand)]
pub enum Command {
    /// Verify the installation, paths, registration and conflicts; change nothing.
    ///
    /// Read-only. Hashes the installed game and activation helper, validates
    /// the data directory, reads the client registration and checks for
    /// running game or launcher processes and an occupied port 3216.
    Check(GameArgs),

    /// Prepare content and the local account without starting anything.
    ///
    /// Generates local policy from the installation and creates a separate
    /// local account on first use. Existing accounts are reused, never reset.
    Setup(SessionArgs),

    /// Run the server; on Windows the game can join later with `play`.
    ///
    /// Prepares like `setup`, then starts the server on loopback and
    /// supervises it until it exits, a stop is requested or Ctrl+C. Works on
    /// every platform. On Windows `play` starts the game inside this session;
    /// when the game exits, the server keeps running.
    Serve(ServeArgs),

    /// Run the server, then start and route the installed game. Windows only.
    ///
    /// Prepares like `setup`, starts the server, starts the game with the
    /// date marker the client expects, waits for any activation dialog you
    /// complete yourself, applies loopback routing, and supervises both until
    /// the game exits. Quitting the game stops the server.
    ///
    /// With --remote and --token the game plays against your server on
    /// another computer instead: no server starts here and that server
    /// keeps the saves.
    Start(StartArgs),

    /// Relay a game on this computer to a server elsewhere. Internal: the
    /// supervisor of `start --remote` runs it under the compatibility name.
    #[command(hide = true)]
    Relay(RelayArgs),

    /// Report the current session's state.
    ///
    /// Prints the latest status record. A live state whose supervisor no
    /// longer holds the data-directory lock is reported as `interrupted`.
    Status,

    /// Ask the live session to close the game, then the server.
    ///
    /// Writes a stop request the supervisor consumes. Never kills a process
    /// by identifier. Exits with code 4 when there is no live session.
    Stop,

    /// Ask the running `serve` session to start the game. Windows only.
    ///
    /// Writes a play request the serving supervisor consumes. It then starts,
    /// routes and supervises the game exactly as `start` does, in the same
    /// session; follow it with `status` or the session's event stream. When
    /// the game exits the session goes back to serving. Exits with code 4
    /// when no session runs and 1 when the session cannot start the game:
    /// not a serve session, served with --server-only, stopping, or a game
    /// already running or requested.
    Play {
        /// Require the live host to own this launcher-assigned career.
        #[arg(long)]
        account_id: Option<String>,
    },

    /// Show how to reach the running session's API; change nothing.
    ///
    /// Prints the address and token of a session started with --api, from
    /// api.json in its session directory. Exits with code 4 when no live
    /// session serves the API.
    Api,

    /// Show a saved driver's profile, or list every saved driver; change nothing.
    ///
    /// Read-only. Opens the account's SQLite save without the data-directory
    /// lock, so it also works while the server runs, and reads REP
    /// thresholds, table schemas and car names from the prepared content.
    /// Stored integers are printed as stored: the game's units for
    /// distances, times and speeds are not confirmed. Exits with code 4
    /// when there is no saved account to show.
    Profile(ProfileArgs),

    /// Show saved story checkpoints, or preview a server-owned checkpoint edit.
    ///
    /// Reads the account and its prepared progression content without changing
    /// the save. Reports each intro objective, the current checkpoint and whether
    /// completion was played, edited or inherited from an existing save.
    /// --preview returns the exact save generation and plan hash; --apply needs
    /// both. Unsupported restart points remain unavailable.
    Story(StoryArgs),

    /// Decode each car's in-game images from the installation for `profile`.
    ///
    /// Reads the installed game read-only and writes PNG files and an index
    /// to artifacts/content/car-images/<content fingerprint>/ in the data
    /// directory; `profile` then reports them per car. A complete set is
    /// reused, never rewritten. Needs the content a session prepared; exits
    /// with code 4 before the first setup.
    CarImages(CarImagesArgs),

    /// Decode the game's world map from the installation for a map view.
    ///
    /// Reads the installed game read-only and writes the map's tiles at every
    /// shipped detail level as PNG files, `<level>-<column>-<row>.png`, with
    /// an index to artifacts/content/map-images/<content fingerprint>/ in the
    /// data directory. Reports the world box the map covers, so positions can
    /// be placed on it. A complete set is reused, never rewritten. Needs the
    /// content a session prepared; exits with code 4 before the first setup.
    MapImages(MapImagesArgs),

    /// List the session folders and summarize their logs; change nothing.
    ///
    /// Read-only, newest first. For each session: action, start and end,
    /// final state and message, every file with its size and line count,
    /// server log levels and unsupported-operation warnings grouped by
    /// service and route, the protocol recording folder and, on Windows,
    /// game crash dumps written during the session. Every read is bounded.
    Sessions(SessionsArgs),

    /// Show or change the saved traffic and rival amounts.
    ///
    /// Without options, prints the values in settings.json in the data
    /// directory, or the original ones when there is no file yet, and
    /// changes nothing. --traffic and --rivals save new values, as they do on
    /// `start` and `serve`; a running session applies them within about a
    /// second and later sessions start with them. The record also gives the
    /// largest values this build accepts.
    Settings(SettingsArgs),

    /// Show the version, the JSON record versions and the capabilities.
    ///
    /// With --json, the record a desktop front end checks before using any
    /// other command: program and release, source revision, the version of
    /// every JSON record and the optional features this build provides.
    Version,

    /// Print the JSON Schema of one --json record or event line.
    ///
    /// The schemas are generated from the types that print the records and
    /// ship with each release. Record names are listed by `version --json`.
    Schema {
        /// Record name, such as status, sessions or event.
        #[arg(value_name = "RECORD", value_parser = clap::builder::PossibleValuesParser::new(crate::contract::record_names()))]
        name: String,
    },

    /// Save a standalone copy of the active career, or delete that career.
    ///
    /// Select the account shown by profile while the local session is stopped.
    /// A saved copy can be opened as its own data directory.
    #[command(group(clap::ArgGroup::new("operation").required(true).args(["copy_to", "delete", "restore_from", "reset"])))]
    SaveData {
        /// Active storage account shown to the player.
        #[arg(long)]
        account_id: String,
        /// Existing folder for a new, independently readable SQLite save.
        #[arg(long, value_name = "FOLDER")]
        copy_to: Option<PathBuf>,
        /// Restore the selected standalone copy into its original account.
        #[arg(long, requires = "expected_generation")]
        restore_from: Option<PathBuf>,
        /// Start this account at fresh game defaults, retaining its identity.
        #[arg(long, requires = "expected_generation")]
        reset: bool,
        /// Generation displayed when the player confirmed the replacement.
        #[arg(long)]
        expected_generation: Option<u64>,
        /// Stop only this caller's idle private host before acquiring its save lock.
        #[arg(long)]
        idle_owner: Option<u32>,
        /// Permanently delete this account's save.
        #[arg(long)]
        delete: bool,
    },

    /// Restore the account pointer for an existing saved database.
    ///
    /// Use after an interrupted setup that committed the database but not
    /// `account.json`. Never creates, imports or resets a database.
    Recover {
        /// The 32-character account ID from the creation output or the
        /// saved `<id>.sqlite` file name.
        #[arg(long, value_name = "ID")]
        account_id: String,
    },

    /// Internal: run a session from a request file. Started by `start`,
    /// `serve` and `setup`; not for direct use.
    #[command(hide = true)]
    Supervise {
        /// Path to the session's request.json.
        #[arg(long, value_name = "FILE")]
        request: PathBuf,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn the_command_tree_is_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn every_public_subcommand_has_help_text_and_the_exit_table_is_attached() {
        let command = Cli::command();
        for sub in command.get_subcommands() {
            if sub.is_hide_set() {
                continue;
            }
            assert!(sub.get_about().is_some(), "{} lacks about", sub.get_name());
            assert!(
                sub.get_long_about().is_some(),
                "{} lacks long about",
                sub.get_name()
            );
        }
        let help = command.clone().render_long_help().to_string();
        assert!(help.contains("Exit codes:"));
        assert!(help.contains("4  no live session"));
    }

    #[test]
    fn global_options_parse_before_or_after_the_subcommand() {
        let a = Cli::try_parse_from(["nfs-afterhours", "--json", "status"]).unwrap();
        let b =
            Cli::try_parse_from(["nfs-afterhours", "status", "--json", "--data-dir", "d"]).unwrap();
        assert!(a.global.json && b.global.json);
        assert_eq!(b.global.data_dir, Some(PathBuf::from("d")));
        let start = Cli::try_parse_from([
            "nfs-afterhours",
            "start",
            "--game-dir",
            "G",
            "--record-protocol",
        ])
        .unwrap();
        match start.command {
            Command::Start(args) => {
                assert_eq!(args.session.game.game_dir, PathBuf::from("G"));
                assert_eq!(args.session.player_name, "Driver");
                assert!(args.session.record_protocol);
                assert_eq!(args.remote, None);
            }
            other => panic!("{other:?}"),
        }
        assert!(
            Cli::try_parse_from(["nfs-afterhours", "start"]).is_err(),
            "game-dir is required"
        );
        assert!(
            Cli::try_parse_from(["nfs-afterhours", "recover"]).is_err(),
            "account-id is required"
        );
        let profile = Cli::try_parse_from([
            "nfs-afterhours",
            "profile",
            "--json",
            "--content-dir",
            "C",
            "--data-dir",
            "d",
        ])
        .unwrap();
        match profile.command {
            Command::Profile(args) => {
                assert!(!args.list && args.account_id.is_none());
                assert_eq!(args.content_dir, Some(PathBuf::from("C")));
            }
            other => panic!("{other:?}"),
        }
        assert!(
            Cli::try_parse_from(["nfs-afterhours", "profile", "--list", "--account-id", "a"])
                .is_err(),
            "a listing shows every account"
        );
    }

    #[test]
    fn contract_commands_parse_and_bound_their_arguments() {
        let serve = Cli::try_parse_from(["nfs-afterhours", "serve", "--game-dir", "G", "--events"])
            .unwrap();
        assert!(
            matches!(serve.command, Command::Serve(args) if args.session.events && !args.server_only)
        );
        let serve = Cli::try_parse_from([
            "nfs-afterhours",
            "serve",
            "--game-dir",
            "G",
            "--server-only",
        ])
        .unwrap();
        assert!(matches!(serve.command, Command::Serve(args) if args.server_only));
        let token = "a".repeat(64);
        let remote = Cli::try_parse_from([
            "nfs-afterhours",
            "start",
            "--game-dir",
            "G",
            "--remote",
            "http://192.168.1.20:61000",
            "--token",
            &token,
        ])
        .unwrap();
        assert!(matches!(
            remote.command,
            Command::Start(args) if args.remote.as_deref() == Some("http://192.168.1.20:61000")
                && args.token.as_deref() == Some(token.as_str())
        ));
        for half in [
            ["--remote", "http://192.168.1.20:61000"],
            ["--token", token.as_str()],
        ] {
            let mut words = vec!["nfs-afterhours", "start", "--game-dir", "G"];
            words.extend(half);
            assert!(Cli::try_parse_from(words).is_err(), "{half:?}");
        }
        let relay = Cli::try_parse_from([
            "nfs-afterhours",
            "relay",
            "--redirector",
            "192.168.1.20:42230",
            "--launcher-services",
            "192.168.1.20:51234",
            "--stop-file",
            "stop",
        ])
        .unwrap();
        assert!(matches!(
            relay.command,
            Command::Relay(args) if args.lsx_port == crate::platform::LSX_PORT
        ));
        let serve = |extra: &[&str]| {
            let mut words = vec!["nfs-afterhours", "serve", "--game-dir", "G"];
            words.extend_from_slice(extra);
            Cli::try_parse_from(words)
        };
        let network = serve(&[
            "--server-only",
            "--api",
            "--listen",
            "192.168.1.20",
            "--api-port",
            "61000",
        ])
        .unwrap();
        assert!(matches!(
            network.command,
            Command::Serve(args) if args.listen == Some([192, 168, 1, 20].into()) && args.session.api_port == Some(61000)
        ));
        for bad in [
            &["--listen", "192.168.1.20"][..],
            &["--server-only", "--listen", "0.0.0.0"],
            &["--server-only", "--listen", "localhost"],
            &["--server-only", "--listen", "::1"],
            &["--api-port", "61000"],
            &["--api", "--api-port", "0"],
        ] {
            assert!(serve(bad).is_err(), "{bad:?}");
        }
        assert!(
            Cli::try_parse_from([
                "nfs-afterhours",
                "start",
                "--game-dir",
                "G",
                "--server-only"
            ])
            .is_err(),
            "--server-only is a serve option"
        );
        assert!(matches!(
            Cli::try_parse_from(["nfs-afterhours", "play", "--json"])
                .unwrap()
                .command,
            Command::Play { account_id: None }
        ));
        assert!(matches!(
            Cli::try_parse_from(["nfs-afterhours", "api", "--json"])
                .unwrap()
                .command,
            Command::Api
        ));
        for action in ["setup", "serve", "start"] {
            match Cli::try_parse_from(["nfs-afterhours", action, "--game-dir", "G", "--api"])
                .unwrap()
                .command
            {
                Command::Setup(args) => assert!(args.api && !args.events),
                Command::Start(args) => assert!(args.session.api && !args.session.events),
                Command::Serve(args) => assert!(args.session.api && !args.session.events),
                other => panic!("{other:?}"),
            }
        }
        match Cli::try_parse_from(["nfs-afterhours", "sessions"])
            .unwrap()
            .command
        {
            Command::Sessions(args) => assert_eq!((args.limit, args.id), (20, None)),
            other => panic!("{other:?}"),
        }
        assert!(Cli::try_parse_from(["nfs-afterhours", "sessions", "--limit", "0"]).is_err());
        assert!(Cli::try_parse_from(["nfs-afterhours", "sessions", "--limit", "201"]).is_err());
        match Cli::try_parse_from(["nfs-afterhours", "settings"])
            .unwrap()
            .command
        {
            Command::Settings(args) => assert_eq!((args.traffic, args.rivals), (None, None)),
            other => panic!("{other:?}"),
        }
        match Cli::try_parse_from([
            "nfs-afterhours",
            "settings",
            "--traffic",
            "300",
            "--rivals",
            "original",
        ])
        .unwrap()
        .command
        {
            Command::Settings(args) => assert_eq!(
                (args.traffic, args.rivals),
                (Some(300), Some(crate::settings::Rivals::Original))
            ),
            other => panic!("{other:?}"),
        }
        for bad in [
            ["--traffic", "301"],
            ["--rivals", "16"],
            ["--rivals", "lots"],
        ] {
            let mut line = vec!["nfs-afterhours", "settings"];
            line.extend(bad);
            assert!(Cli::try_parse_from(line).is_err(), "{bad:?}");
        }
        assert!(Cli::try_parse_from(["nfs-afterhours", "--json", "version"]).is_ok());
        assert!(Cli::try_parse_from(["nfs-afterhours", "schema", "event"]).is_ok());
        assert!(Cli::try_parse_from(["nfs-afterhours", "schema", "nothing"]).is_err());
        assert!(Cli::try_parse_from(["nfs-afterhours", "schema"]).is_err());
    }

    #[test]
    fn a_mod_pack_is_a_session_option() {
        for command in ["start", "serve", "setup"] {
            let cli = Cli::try_parse_from([
                "nfs-afterhours",
                command,
                "--game-dir",
                "G",
                "--mod-pack",
                "Night Drive",
            ])
            .unwrap();
            let session = match cli.command {
                Command::Start(args) => args.session,
                Command::Serve(args) => args.session,
                Command::Setup(args) => args,
                other => panic!("{other:?}"),
            };
            assert_eq!(session.mod_pack.as_deref(), Some("Night Drive"));
        }
    }
}
