// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Game settings the player chooses, kept in `settings.json` in the data
//! directory and applied to every session. Edit the file, or pass
//! `--traffic`, `--rivals` and `--open-events` to `start`, `serve` or
//! `setup`; those save their values for later sessions. The defaults are
//! the original game.

use crate::{
    exit::{Failure, Result},
    records,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const FILE: &str = "settings.json";
/// Same bounds as the server's `--traffic-percent` and `--rival-limit`:
/// traffic up to 3x the original (the game crashes with about 45-50 AI cars
/// around a player) and up to 15 roaming rivals.
pub const MAX_TRAFFIC_PERCENT: u16 = 300;
/// Test builds accepted traffic up to this; such a saved value reads as
/// [`MAX_TRAFFIC_PERCENT`].
const OLDER_MAX_TRAFFIC_PERCENT: u16 = 500;
pub const MAX_RIVALS: u16 = 15;
/// A `rival_limit` above the game's own number adds rivals (the server
/// activates other installed racers), rather than only capping them.
pub const RIVALS_ABOVE_ORIGINAL: bool = true;
/// Builds before the rival count accepted a cap up to this; such a saved
/// value reads as [`MAX_RIVALS`].
const OLDER_MAX_RIVALS: u16 = 128;
const ORIGINAL_TRAFFIC: u16 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Ambient traffic as a percentage of the original amount; 0 turns it off.
    #[serde(default = "original_traffic")]
    pub traffic_percent: u16,
    /// Roaming rivals kept active; 0 turns them off. Null keeps the original
    /// number. The game's own rivals are capped at it and, where the
    /// installed racers allow, more are added up to it.
    #[serde(default)]
    pub rival_limit: Option<u16>,
    /// Open events: every race on the map is open whatever the driver's REP
    /// level or story progress (the server treats each event's REP-level
    /// gate as met). A story mission still shows its own version of a race
    /// while it is open. Off is the original game. The key is written only
    /// while on, so a file with the setting off is also read by builds from
    /// before the setting existed.
    #[serde(default, skip_serializing_if = "is_off")]
    pub open_events: bool,
}

fn original_traffic() -> u16 {
    ORIGINAL_TRAFFIC
}

fn is_off(value: &bool) -> bool {
    !*value
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            traffic_percent: ORIGINAL_TRAFFIC,
            rival_limit: None,
            open_events: false,
        }
    }
}

/// The values a command or the session API asks to save; a field left out
/// keeps its saved value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Change {
    /// `--traffic`.
    pub traffic: Option<u16>,
    /// `--rivals`.
    pub rivals: Option<Rivals>,
    /// `--open-events`.
    pub open_events: Option<bool>,
}

impl Change {
    /// Whether nothing is asked to be saved.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Parse an `--open-events` value.
pub fn parse_switch(value: &str) -> std::result::Result<bool, String> {
    if value.eq_ignore_ascii_case("on") {
        Ok(true)
    } else if value.eq_ignore_ascii_case("off") {
        Ok(false)
    } else {
        Err("expected `on` or `off`".into())
    }
}

/// `--rivals`: `original` or the number of rivals to keep active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rivals {
    Original,
    Count(u16),
}

/// Parse a `--rivals` value.
pub fn parse_rivals(value: &str) -> std::result::Result<Rivals, String> {
    if value.eq_ignore_ascii_case("original") {
        return Ok(Rivals::Original);
    }
    match value.parse::<u16>() {
        Ok(count) if count <= MAX_RIVALS => Ok(Rivals::Count(count)),
        _ => Err(format!("expected `original` or 0 to {MAX_RIVALS}")),
    }
}

impl Settings {
    pub fn validate(&self) -> Result<()> {
        if self.traffic_percent > MAX_TRAFFIC_PERCENT
            || self.rival_limit.is_some_and(|limit| limit > MAX_RIVALS)
        {
            return Err(Failure::refused(format!(
                "Invalid {FILE}: traffic_percent must be 0 to {MAX_TRAFFIC_PERCENT} and \
                 rival_limit null or 0 to {MAX_RIVALS}."
            )));
        }
        Ok(())
    }

    /// Server options for these settings; none when they are the original.
    pub fn server_arguments(&self) -> Vec<String> {
        let mut arguments = Vec::new();
        if self.traffic_percent != ORIGINAL_TRAFFIC {
            arguments.push("--traffic-percent".into());
            arguments.push(self.traffic_percent.to_string());
        }
        if let Some(limit) = self.rival_limit {
            arguments.push("--rival-limit".into());
            arguments.push(limit.to_string());
        }
        if self.open_events {
            arguments.push("--open-events".into());
        }
        arguments
    }

    /// One line for the terminal.
    pub fn describe(&self) -> String {
        let traffic = match self.traffic_percent {
            0 => "no traffic".to_owned(),
            ORIGINAL_TRAFFIC => "original traffic".to_owned(),
            percent => format!("{percent}% traffic"),
        };
        let rivals = match self.rival_limit {
            None => "original rivals".to_owned(),
            Some(0) => "no rivals".to_owned(),
            Some(1) => "1 rival".to_owned(),
            Some(count) => format!("{count} rivals"),
        };
        if self.open_events {
            format!("{traffic}, {rivals}, every event open")
        } else {
            format!("{traffic}, {rivals}")
        }
    }
}

/// The saved settings, or the original ones when there is no file yet.
pub fn load(data: &Path) -> Result<Settings> {
    let path = data.join(FILE);
    if std::fs::symlink_metadata(&path).is_err() {
        return Ok(Settings::default());
    }
    let mut settings: Settings = records::read_json(&path)?;
    if settings
        .rival_limit
        .is_some_and(|limit| limit > MAX_RIVALS && limit <= OLDER_MAX_RIVALS)
    {
        settings.rival_limit = Some(MAX_RIVALS);
    }
    if (MAX_TRAFFIC_PERCENT + 1..=OLDER_MAX_TRAFFIC_PERCENT).contains(&settings.traffic_percent) {
        settings.traffic_percent = MAX_TRAFFIC_PERCENT;
    }
    settings.validate()?;
    Ok(settings)
}

/// Apply command-line changes to the saved settings and save the result. The
/// file is created on first use so the player can find and edit it.
pub fn resolve(data: &Path, change: Change) -> Result<Settings> {
    let path = data.join(FILE);
    let exists = std::fs::symlink_metadata(&path).is_ok();
    let mut settings = load(data)?;
    if let Some(percent) = change.traffic {
        settings.traffic_percent = percent;
    }
    match change.rivals {
        Some(Rivals::Original) => settings.rival_limit = None,
        Some(Rivals::Count(count)) => settings.rival_limit = Some(count),
        None => {}
    }
    if let Some(open) = change.open_events {
        settings.open_events = open;
    }
    settings.validate()?;
    if !exists || !change.is_empty() {
        records::replace_json(&path, &settings)?;
    }
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A change of the amounts alone.
    fn change(traffic: Option<u16>, rivals: Option<Rivals>) -> Change {
        Change {
            traffic,
            rivals,
            open_events: None,
        }
    }

    /// A change of open events alone.
    fn open(open_events: bool) -> Change {
        Change {
            open_events: Some(open_events),
            ..Change::default()
        }
    }

    // Executes: EVT-OPEN-005
    // Spec: EVT-OPEN-005
    #[test]
    fn executes_evt_open_005() {
        crate::feature_steps::run(
            include_str!("../../../specs/events/open-events.feature"),
            "EVT-OPEN-005",
            || crate::testing::scratch("settings-open-events"),
            |dir, keyword, step| {
                match (keyword, step) {
                    ("Given", "the saved settings have open events off") => {
                        let saved = resolve(dir, change(Some(150), Some(Rivals::Count(2)))).unwrap();
                        assert!(!saved.open_events);
                        assert!(!saved.server_arguments().contains(&"--open-events".into()));
                    }
                    ("When", "the player saves open events on") => {
                        assert!(resolve(dir, open(true)).unwrap().open_events);
                    }
                    (
                        "Then",
                        "the settings file holds open events on beside the saved traffic and rival amounts",
                    ) => {
                        let saved: serde_json::Value =
                            serde_json::from_slice(&std::fs::read(dir.join(FILE)).unwrap())
                                .unwrap();
                        assert_eq!(
                            saved,
                            serde_json::json!({
                                "traffic_percent": 150, "rival_limit": 2, "open_events": true
                            })
                        );
                    }
                    ("Then", "a later session starts its server with open events on") => {
                        // A later session resolves the saved file without a change.
                        let later = resolve(dir, Change::default()).unwrap();
                        assert_eq!(
                            later.server_arguments(),
                            [
                                "--traffic-percent",
                                "150",
                                "--rival-limit",
                                "2",
                                "--open-events"
                            ]
                        );
                        std::fs::remove_dir_all(&*dir).unwrap();
                    }
                    _ => return false,
                }
                true
            },
        );
    }

    #[test]
    fn open_events_is_off_by_default_written_only_while_on_and_switched_back() {
        assert_eq!(parse_switch("on"), Ok(true));
        assert_eq!(parse_switch("OFF"), Ok(false));
        for bad in ["", "yes", "1", "true", "open"] {
            assert!(parse_switch(bad).is_err(), "{bad}");
        }
        assert!(Change::default().is_empty());
        assert!(!open(false).is_empty());
        let on = Settings {
            open_events: true,
            ..Settings::default()
        };
        assert_eq!(on.server_arguments(), ["--open-events"]);
        assert_eq!(
            on.describe(),
            "original traffic, original rivals, every event open"
        );
        let dir = crate::testing::scratch("settings-open-events-file");
        // Off is not written: the file stays the one older builds read.
        assert!(!resolve(&dir, open(false)).unwrap().open_events);
        let saved = |dir: &Path| -> serde_json::Value {
            serde_json::from_slice(&std::fs::read(dir.join(FILE)).unwrap()).unwrap()
        };
        assert_eq!(
            saved(&dir),
            serde_json::json!({"traffic_percent": 100, "rival_limit": null})
        );
        // On is saved, kept by a change of the amounts and by a later load.
        assert!(resolve(&dir, open(true)).unwrap().open_events);
        let kept = resolve(&dir, change(Some(40), None)).unwrap();
        assert_eq!((kept.traffic_percent, kept.open_events), (40, true));
        assert_eq!(load(&dir).unwrap(), kept);
        assert_eq!(
            saved(&dir),
            serde_json::json!({"traffic_percent": 40, "rival_limit": null, "open_events": true})
        );
        // Off again removes the key and keeps the amounts.
        let off = resolve(&dir, open(false)).unwrap();
        assert_eq!((off.traffic_percent, off.open_events), (40, false));
        assert_eq!(
            saved(&dir),
            serde_json::json!({"traffic_percent": 40, "rival_limit": null})
        );
        // A hand-edited value that is not a Boolean is refused, not ignored.
        for bad in [
            &br#"{"open_events": "on"}"#[..],
            br#"{"open_events": 1}"#,
            br#"{"open_events": null}"#,
        ] {
            std::fs::write(dir.join(FILE), bad).unwrap();
            assert!(load(&dir).is_err(), "{}", String::from_utf8_lossy(bad));
        }
        std::fs::write(dir.join(FILE), br#"{"open_events": false}"#).unwrap();
        assert_eq!(load(&dir).unwrap(), Settings::default());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn originals_need_no_server_options_and_others_are_passed() {
        let original = Settings::default();
        assert!(original.server_arguments().is_empty());
        assert_eq!(original.describe(), "original traffic, original rivals");
        let custom = Settings {
            traffic_percent: 150,
            rival_limit: Some(2),
            ..Settings::default()
        };
        assert_eq!(
            custom.server_arguments(),
            ["--traffic-percent", "150", "--rival-limit", "2"]
        );
        assert_eq!(custom.describe(), "150% traffic, 2 rivals");
        let most = Settings {
            traffic_percent: MAX_TRAFFIC_PERCENT,
            rival_limit: Some(MAX_RIVALS),
            ..Settings::default()
        };
        assert_eq!(most.describe(), "300% traffic, 15 rivals");
        assert_eq!(
            most.server_arguments(),
            ["--traffic-percent", "300", "--rival-limit", "15"]
        );
        let off = Settings {
            traffic_percent: 0,
            rival_limit: Some(0),
            ..Settings::default()
        };
        assert_eq!(off.describe(), "no traffic, no rivals");
        assert_eq!(
            off.server_arguments(),
            ["--traffic-percent", "0", "--rival-limit", "0"]
        );
    }

    #[test]
    fn rivals_values_are_original_or_a_bounded_count() {
        assert_eq!(parse_rivals("original"), Ok(Rivals::Original));
        assert_eq!(parse_rivals("Original"), Ok(Rivals::Original));
        assert_eq!(parse_rivals("0"), Ok(Rivals::Count(0)));
        assert_eq!(parse_rivals("15"), Ok(Rivals::Count(15)));
        for bad in ["16", "128", "-1", "", "lots"] {
            assert!(parse_rivals(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_file_is_created_updated_kept_and_validated() {
        let dir = crate::testing::scratch("settings");
        // First use writes the original settings for the player to edit.
        assert_eq!(resolve(&dir, Change::default()).unwrap(), Settings::default());
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join(FILE)).unwrap()).unwrap();
        assert_eq!(
            saved,
            serde_json::json!({"traffic_percent": 100, "rival_limit": null})
        );
        // Command-line values are saved and later sessions keep them.
        resolve(&dir, change(Some(40), Some(Rivals::Count(3)))).unwrap();
        let kept = resolve(&dir, Change::default()).unwrap();
        assert_eq!((kept.traffic_percent, kept.rival_limit), (40, Some(3)));
        let reset = resolve(&dir, change(None, Some(Rivals::Original))).unwrap();
        assert_eq!((reset.traffic_percent, reset.rival_limit), (40, None));
        // A hand-edited file with missing fields uses the originals for them.
        std::fs::write(dir.join(FILE), br#"{"rival_limit": 1}"#).unwrap();
        assert_eq!(
            load(&dir).unwrap(),
            Settings {
                traffic_percent: 100,
                rival_limit: Some(1),
                ..Settings::default()
            }
        );
        // Amounts saved by older or test builds (rivals up to 128, traffic
        // up to 500 %) read as the largest accepted and are saved as such.
        std::fs::write(
            dir.join(FILE),
            br#"{"traffic_percent": 500, "rival_limit": 40}"#,
        )
        .unwrap();
        assert_eq!(
            load(&dir).unwrap(),
            Settings {
                traffic_percent: MAX_TRAFFIC_PERCENT,
                rival_limit: Some(MAX_RIVALS),
                ..Settings::default()
            }
        );
        resolve(&dir, change(None, Some(Rivals::Count(4)))).unwrap();
        assert_eq!(
            load(&dir).unwrap(),
            Settings {
                traffic_percent: 300,
                rival_limit: Some(4),
                ..Settings::default()
            }
        );
        assert!(
            resolve(&dir, change(Some(400), None)).is_err(),
            "not on the command line"
        );
        // Out-of-range, unknown or malformed settings are refused, not ignored.
        for bad in [
            &br#"{"traffic_percent": 501}"#[..],
            br#"{"rival_limit": 129}"#,
            br#"{"traffic": 50}"#,
            br#"{"traffic_percent": -5}"#,
            b"not json",
        ] {
            std::fs::write(dir.join(FILE), bad).unwrap();
            assert!(load(&dir).is_err(), "{}", String::from_utf8_lossy(bad));
            assert!(resolve(&dir, change(Some(50), None)).is_err());
        }
        assert!(resolve(&dir.join("missing"), change(Some(301), None)).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
