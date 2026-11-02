// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Rich Presence logics of the session's participants (`crate::presence`).
//! A participant is held by its owned event's game mode while the event's
//! in-event flags are set (the host release, as for the other mode-category
//! properties) and by the prologue's intro modes while it plays them. Runs
//! once per world tick after the event step, so a game mode created in this
//! tick is observed in the same tick and its value goes out one host frame
//! later.
use super::*;

/// The presence content and per-participant state of one world session.
#[derive(Clone, Debug, Default)]
pub(in crate::net) struct Lane {
    /// Set by a test; production content comes with the progression.
    pub(in crate::net) content: Option<std::sync::Arc<crate::presence::Content>>,
    pub(in crate::net) state: crate::presence::State,
}

impl PlayerListener {
    fn presence_content(&self) -> Option<std::sync::Arc<crate::presence::Content>> {
        self.presence.content.clone().or_else(|| {
            self.progression
                .as_ref()?
                .presence
                .as_ref()
                .map(|p| p.0.clone())
        })
    }

    /// Whether `participant` is held by a mode with any of `categories`:
    /// its owned event (None: unknown event content) or its intro modes.
    fn presence_held(&self, participant: u16, categories: &BTreeSet<u32>) -> Option<bool> {
        let event = self.event_state.matches_held_mode(
            participant,
            self.events.as_deref(),
            categories,
            false,
        )?;
        let intro = match (self.prologue.as_deref(), self.intro_modes.get(&participant)) {
            (Some(prologue), Some((active, canceller, chapter))) => [
                prologue
                    .mode(*chapter)
                    .ok()
                    .and_then(|m| active.held_categories(m)),
                prologue
                    .driving
                    .as_ref()
                    .and_then(|pair| canceller.held_categories(&pair.1)),
            ]
            .into_iter()
            .flatten()
            .any(|held| !held.is_disjoint(categories)),
            _ => false,
        };
        Some(event || intro)
    }

    /// Create each participant's logic and send its changed values. A full
    /// section queue retries at a later tick; pending changes keep their
    /// due time.
    pub(in crate::net) fn advance_presence(
        &mut self,
        now_ms: u64,
    ) -> Result<(), replication::Error> {
        let Some(content) = self.presence_content() else {
            return Ok(());
        };
        if self.presence.state.failed() || self.pending.len() >= MAX_PENDING {
            return Ok(());
        }
        let participants: Vec<u16> = self.players.player_participants().collect();
        let mut players = self.players.clone();
        let mut state = self.presence.state.clone();
        let records = state.advance(&content, &mut players, &participants, now_ms, |p, c| {
            self.presence_held(p, c)
        })?;
        if records.is_empty() {
            self.presence.state = state;
            return Ok(());
        }
        let sections = split_scenes(records, nfs_world::application::OUTBOUND_FRAME_BITS - 96)?;
        if sections.len() > MAX_PENDING.saturating_sub(self.pending.len()) {
            return Ok(());
        }
        for participant in &participants {
            if self.presence.state.ghost(*participant).is_none()
                && let Some(ghost) = state.ghost(*participant)
            {
                tracing::info!(participant, ghost, "rich presence logic created");
            }
        }
        self.players = players;
        self.presence.state = state;
        self.pending.extend(sections);
        Ok(())
    }

    /// A rejected presence update: stop reporting for this session.
    pub(in crate::net) fn disable_presence(&mut self) {
        self.presence.state.disable();
    }
}
