// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Rich Presence logics of the session's participants (`crate::presence`).
//! A participant is held by its owned event's game mode while the event's
//! in-event flags are set (the host release, as for the other mode-category
//! properties) and by the prologue's intro modes while it plays them. The
//! logic is created with the participant's join, in its section (official
//! E1026: one frame); the world tick creates it later only when its scenes
//! did not exist at the join. Runs once per world tick after the event step,
//! so a game mode created in this tick is observed in the same tick and its
//! value goes out one host frame later, in the section that tick's event
//! step queued last (E1026: the race bool left in the frame that created the
//! event's starting logics), not in a section of its own behind it.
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

    /// The participant's logic created with its join (None: no content,
    /// scenes not there yet, disabled, or already created). A rejected
    /// creation disables reporting for the session instead of refusing the
    /// join.
    pub(super) fn presence_join(
        &self,
        state: &mut crate::presence::State,
        players: &mut Players,
        participant: u16,
    ) -> Option<replication::Record> {
        let content = self.presence_content()?;
        match state.create(&content, players, participant) {
            Ok(Some(record)) => {
                tracing::info!(
                    participant,
                    ghost = record.id,
                    "rich presence logic created with the join"
                );
                Some(record)
            }
            Ok(None) => None,
            Err(error) => {
                tracing::warn!(
                    participant,
                    ?error,
                    "rich presence creation rejected; presence disabled for this session"
                );
                state.disable();
                None
            }
        }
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
        if self.presence.state.failed()
            || self.outbound.sections.len() >= self.section_admit_limit()
        {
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
        // The last queued section is the latest output (this tick's event
        // step, when it had any): the records leave in its frame when they
        // fit, which keeps their order behind it. The merged section keeps
        // that section's production stamp, so it may not be joined across a
        // later entry, or a later call naming one of the records' objects:
        // the records would leave ahead of it.
        let objects: Vec<u16> = records.iter().map(|record| record.id).collect();
        let merged = self
            .outbound
            .joinable_tail(&objects)
            .and_then(|back| join_section(back, &records));
        let sections = if merged.is_some() {
            Vec::new()
        } else {
            split_scenes(records, nfs_world::application::OUTBOUND_FRAME_BITS - 96)?
        };
        if sections.len() > self.section_admit_limit().saturating_sub(self.outbound.sections.len())
        {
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
        if let Some(merged) = merged {
            *self
                .outbound
                .sections
                .back_mut()
                .ok_or(replication::Error::Shape)? = merged;
        }
        self.outbound.extend_sections(sections);
        Ok(())
    }

    /// A rejected presence update: stop reporting for this session.
    pub(in crate::net) fn disable_presence(&mut self) {
        self.presence.state.disable();
    }
}

/// `back` with `records` appended, when `back` is an ordinary host section
/// (packed setup, or deletions only; not a motion snapshot, whose queue
/// handling differs), names none of the records' objects, and the result
/// still fits one stamped frame.
pub(super) fn join_section(back: &Section, records: &[replication::Record]) -> Option<Section> {
    let ordinary = Setup::Packed {
        tag: None,
        width: None,
        axes: [None; 3],
    };
    let shape_ok = match back.setup {
        Some(setup) => setup == ordinary && !back.records.is_empty(),
        None => back.records.is_empty() && !back.deleted.is_empty(),
    };
    if !shape_ok
        || records.is_empty()
        || nfs_world::session::snapshots_only(back)
        || records
            .iter()
            .any(|r| back.deleted.contains(&r.id) || back.records.iter().any(|b| b.id == r.id))
    {
        return None;
    }
    let mut merged = back.clone();
    merged.setup = Some(ordinary);
    merged.records.extend(records.iter().cloned());
    let bits = nfs_world::session::queued_replication_bits(&merged, &[]).ok()?;
    (bits <= nfs_world::session::MAX_REPLICATION_FRAME_BITS).then_some(merged)
}
