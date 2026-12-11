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
    progression::delays::{Delay, GatedDelay, level::LevelGatedDelay},
};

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
            .with_guarded_invitations(self.guarded_invitations)
    }
}
