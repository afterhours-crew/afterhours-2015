// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The installed story timers the server's start attaches to the progression
//! content (`cli.rs` `prepare`), in one function the start calls and the
//! installed session tests call too (`net/players/events/tests/installed/
//! story_session.rs`), so a test builds exactly what the start builds and
//! dropping one link of the chain fails a test (the pattern of
//! `crate::messages::installed`).
use super::Content;
use crate::Failure;
use nfs_content::{
    messages::context_guarded::Guarded,
    progression::delays::{
        Delay, GatedDelay, level::LevelGatedDelay, power::PowerGate, rep_lull::RepLull,
    },
};

/// The power-gated objectives, read from the installation: build02's
/// `Obj01 Msg 1` and `Obj01a Upgrade car HP`
/// (`crate::messages::chapters::build02::POWER_GATES`).
pub fn power_gates(
    index: &mut nfs_content::assets::AssetIndex,
) -> Result<Vec<PowerGate>, nfs_content::Error> {
    index.objective_power_gates(
        &crate::messages::chapters::build02::POWER_GATES
            .iter()
            .copied()
            .collect(),
    )
}

/// The REP lulls, read from the installation: build02's `Rep lull`
/// (`crate::messages::chapters::build02::REP_LULLS`).
pub fn rep_lulls(
    index: &mut nfs_content::assets::AssetIndex,
) -> Result<Vec<RepLull>, nfs_content::Error> {
    index.objective_rep_lulls(
        &crate::messages::chapters::build02::REP_LULLS
            .iter()
            .copied()
            .collect(),
    )
}

/// The REP-level-gated timers and the context-guarded senders, read from
/// the installation: dragrace01's (#409 gap 22) `ThreadStartDelay` and
/// advice sender (`crate::messages::chapters::dragrace01`) and eddie01's
/// `ThreadStartDelay` (level 20, `crate::messages::chapters::eddie01`;
/// proposal `mro-account-threads-in-the-narrative-windows` section 2).
pub fn level_gated_and_guarded(
    index: &mut nfs_content::assets::AssetIndex,
) -> (
    Result<Vec<LevelGatedDelay>, nfs_content::Error>,
    Result<Vec<Guarded>, nfs_content::Error>,
) {
    use crate::messages::chapters::{dragrace01 as travis, eddie01 as eddie};
    (
        index.objective_level_gated_delays(
            &travis::LEVEL_GATED_DELAYS
                .iter()
                .chain(eddie::LEVEL_GATED_DELAYS)
                .copied()
                .collect(),
        ),
        index.context_guarded_messages(
            &travis::GUARDED_INVITATIONS
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        ),
    )
}

/// The installed lists the start reads beside its plain and gated delays,
/// each still a result: dragrace01's and eddie01's REP-level timers and
/// advice sender ([`level_gated_and_guarded`]), build02's power gates
/// ([`power_gates`]) and its REP lull ([`rep_lulls`]). `cli.rs` and the installed session tests both build
/// their [`StoryTimers`] from it ([`Reads::timers`]), so dropping a list on
/// the way fails the build02 session tests.
pub struct Reads {
    pub level_gated_delays: Result<Vec<LevelGatedDelay>, nfs_content::Error>,
    pub guarded_invitations: Result<Vec<Guarded>, nfs_content::Error>,
    pub power_gates: Result<Vec<PowerGate>, nfs_content::Error>,
    pub rep_lulls: Result<Vec<RepLull>, nfs_content::Error>,
}

/// Read [`Reads`] from the installation.
pub fn reads(index: &mut nfs_content::assets::AssetIndex) -> Reads {
    let (level_gated_delays, guarded_invitations) = level_gated_and_guarded(index);
    Reads {
        level_gated_delays,
        guarded_invitations,
        // build02: the objectives the car's power completes.
        power_gates: power_gates(index),
        // build02: the REP lull after the first race.
        rep_lulls: rep_lulls(index),
    }
}

impl Reads {
    /// The story timers with the plain and gated delays; an unavailable
    /// list refuses the start (logged by kind).
    pub fn timers(
        self,
        objective_delays: Vec<Delay>,
        gated_delays: Vec<GatedDelay>,
    ) -> Result<StoryTimers, Failure> {
        let level_gated_delays = self.level_gated_delays.map_err(|error| {
            tracing::error!(%error, "authored level-gated story timers unavailable");
            Failure::ProfileConfig
        })?;
        let guarded_invitations = self.guarded_invitations.map_err(|error| {
            tracing::error!(%error, "authored context-guarded messages unavailable");
            Failure::ProfileConfig
        })?;
        let power_gates = self.power_gates.map_err(|error| {
            tracing::error!(%error, "authored power-gated objectives unavailable");
            Failure::ProfileConfig
        })?;
        let rep_lulls = self.rep_lulls.map_err(|error| {
            tracing::error!(%error, "authored REP lulls unavailable");
            Failure::ProfileConfig
        })?;
        Ok(StoryTimers {
            objective_delays,
            gated_delays,
            level_gated_delays,
            guarded_invitations,
            power_gates,
            rep_lulls,
        })
    }
}

/// The story timers the start read from the installation.
pub struct StoryTimers {
    /// The plain runtime story delays (`crate::messages::runtime_story_delays`).
    pub objective_delays: Vec<Delay>,
    /// The opener-gated delays (`crate::messages::GATED_DELAYS`).
    pub gated_delays: Vec<GatedDelay>,
    /// The REP-level-gated delays ([`level_gated_and_guarded`]).
    pub level_gated_delays: Vec<LevelGatedDelay>,
    /// The context-guarded invitations ([`level_gated_and_guarded`]).
    pub guarded_invitations: Vec<Guarded>,
    /// The power-gated objectives ([`power_gates`]).
    pub power_gates: Vec<PowerGate>,
    /// The REP lulls ([`rep_lulls`]).
    pub rep_lulls: Vec<RepLull>,
}

impl StoryTimers {
    /// `current` with every list attached, in the order each attach
    /// requires (a level-gated delay must name an objective no plain or
    /// gated delay times).
    pub fn attach(self, current: Content) -> Result<Content, Failure> {
        current
            .with_objective_delays(self.objective_delays)?
            .with_gated_delays(self.gated_delays)?
            .with_level_gated_delays(self.level_gated_delays)?
            .with_power_gates(self.power_gates)?
            .with_rep_lulls(self.rep_lulls)?
            .with_guarded_invitations(self.guarded_invitations)
    }
}
