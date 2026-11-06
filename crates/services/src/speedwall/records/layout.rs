// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The authored stat sets of the installed speed walls and the four row
//! layouts they fall into.
//!
//! Every installed `SpeedWallAsset` (`gameplay/speedwallshapecontainer`)
//! names its category and its `Stats`, each with a data type, a default, an
//! update method and the ranked flags (SDK `SpeedWallDataProperty`). The
//! official `2050/20` rows of every wall carry exactly the stat set of the
//! wall's category, and every own-row change follows the authored update
//! methods (E1288: 23 captures, every row of every persona, no wall with two
//! key sets). The content reader parses the `Stats`; [`Layout::from_stats`]
//! decides the layout from the stat set alone, so services keep no
//! category map.

/// The bound of one wall's authored stat list.
pub const MAX_STATS: usize = 16;
/// The bound of a stat name and of its authored default text.
pub const MAX_STAT_NAME_BYTES: usize = 32;

/// `SpeedWallDataType`.
#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum StatKind {
    Integer,
    Float,
    String,
}

/// The `SpeedWallDataUpdateMethod`s the installed walls use. The authored
/// enum also names `AlwaysHigh`, `AlwaysLow` and `Decrement`, which no
/// installed wall uses; the content reader refuses them.
#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum UpdateMethod {
    Set,
    High,
    Low,
    Increment,
}

/// One authored stat of a speed wall (`SpeedWallDataProperty`).
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatSpec {
    pub name: String,
    pub kind: StatKind,
    pub update: UpdateMethod,
    /// The authored `DefaultValue` text (`""` for REP and the vehicles).
    pub default: String,
    /// `IsRankedStat`: the stat type 0 list sorts by it.
    pub ranked: bool,
    /// `IsSecondaryRankedStat`: the stat type 1 list sorts by it.
    pub secondary: bool,
}

/// The four authored stat sets (E1288, `swassets.txt`):
///
/// - Time and REP: sprint, time trial, speed run, drag race;
/// - Time, REP and Position: circuit, time attack;
/// - Score and REP: drift trial, touge, drift train, drift corner;
/// - Score, REP and Position: drift contest, gymkhana.
///
/// Each also carries Attempts, Vehicle and SecondaryVehicle.
#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Layout {
    TimeRep,
    TimeRepPosition,
    ScoreRep,
    ScoreRepPosition,
}

impl Layout {
    /// Every layout, in the order the owned rows are listed.
    pub const ALL: [Self; 4] = [
        Self::TimeRep,
        Self::ScoreRepPosition,
        Self::TimeRepPosition,
        Self::ScoreRep,
    ];

    /// The layout of an authored stat set: REP (Float, High, ranked),
    /// Attempts (Integer, Increment), Vehicle and SecondaryVehicle (String,
    /// Set), exactly one secondary ranked stat, Time (Float, Low) or Score
    /// (Float, High), and optionally Position (Integer, Low). Names, types,
    /// methods and flags must match exactly; any other stat or a repeated
    /// name gives `None`. Defaults are not compared (the installed Touge
    /// Score default is empty and the Gymkhana Position default 9999).
    pub fn from_stats(stats: &[StatSpec]) -> Option<Self> {
        use StatKind::{Float, Integer, String};
        use UpdateMethod::{High, Increment, Low, Set};
        if stats.len() > MAX_STATS {
            return None;
        }
        let mut names = std::collections::BTreeSet::new();
        if !stats.iter().all(|s| names.insert(s.name.as_str())) {
            return None;
        }
        let has = |name: &str, kind, update, ranked, secondary| {
            stats.iter().any(|s| {
                s.name == name
                    && s.kind == kind
                    && s.update == update
                    && s.ranked == ranked
                    && s.secondary == secondary
            })
        };
        if !(has("REP", Float, High, true, false)
            && has("Attempts", Integer, Increment, false, false)
            && has("Vehicle", String, Set, false, false)
            && has("SecondaryVehicle", String, Set, false, false))
        {
            return None;
        }
        let position = names.contains("Position");
        if position && !has("Position", Integer, Low, false, false) {
            return None;
        }
        if stats.len() != 5 + usize::from(position) {
            return None;
        }
        let time = has("Time", Float, Low, false, true);
        let score = has("Score", Float, High, false, true);
        Some(match (time, score, position) {
            (true, false, false) => Self::TimeRep,
            (true, false, true) => Self::TimeRepPosition,
            (false, true, false) => Self::ScoreRep,
            (false, true, true) => Self::ScoreRepPosition,
            _ => return None,
        })
    }

    /// The account table that owns this layout's rows.
    pub fn table(self) -> &'static str {
        match self {
            Self::TimeRep => super::SPRINT_TABLE,
            Self::TimeRepPosition => super::CIRCUIT_TABLE,
            Self::ScoreRep => super::SCORE_TRIAL_TABLE,
            Self::ScoreRepPosition => super::DRIFT_CONTEST_TABLE,
        }
    }
    /// The secondary ranked stat: `Time` (Low) or `Score` (High).
    pub fn secondary(self) -> &'static str {
        if self.timed() { "Time" } else { "Score" }
    }
    /// Whether the secondary ranked stat is a time (kept low).
    pub fn timed(self) -> bool {
        matches!(self, Self::TimeRep | Self::TimeRepPosition)
    }
    /// Whether the wall carries a Position (kept low).
    pub fn positioned(self) -> bool {
        matches!(self, Self::TimeRepPosition | Self::ScoreRepPosition)
    }
    /// The stored columns: the stats plus `Version` and `EventId`.
    pub(super) fn columns(self) -> &'static [&'static str] {
        match self {
            Self::TimeRep => &[
                "Version",
                "Attempts",
                "REP",
                "Time",
                "Vehicle",
                "SecondaryVehicle",
                "EventId",
            ],
            Self::TimeRepPosition => &[
                "Version",
                "Attempts",
                "Position",
                "REP",
                "Time",
                "Vehicle",
                "SecondaryVehicle",
                "EventId",
            ],
            Self::ScoreRep => &[
                "Version",
                "Attempts",
                "REP",
                "Score",
                "Vehicle",
                "SecondaryVehicle",
                "EventId",
            ],
            Self::ScoreRepPosition => &[
                "Version",
                "Attempts",
                "Position",
                "REP",
                "Score",
                "Vehicle",
                "SecondaryVehicle",
                "EventId",
            ],
        }
    }
}
