// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::net::items::story::Request;

impl PlayerListener {
    pub(super) fn queue_result_story(
        &self,
        content: &event_logic::Content,
        players: &Players,
        race: &Race,
        participant: u16,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        use crate::net::items::story::{Action, Request};
        let mut feedback_jobs = Vec::new();
        // The objective's result messages, sent for a win or a
        // loss alike (installed Obj04: good for 1st or 2nd, bad
        // otherwise).
        if let (Some(progression), Some(loaded), Some(finish)) = (
            &self.progression,
            self.persistent.as_deref(),
            race.finish.as_ref(),
        ) && let Some(messages) = &progression.messages
            && let Ok(feedback) =
                progression.result_feedback(&content.event().categories, finish.position, loaded)
        {
            let player_index = players
                .runtime_index(HOST_SELECTOR as u8, self.persona, participant)
                .map(u32::from)
                .ok_or(replication::Error::UnknownObject)?;
            for (hash, serializer) in feedback {
                let manager = messages
                    .manager(serializer)
                    .ok_or(replication::Error::Shape)?;
                tracing::info!(participant, hash, ?manager, "owned event result message");
                feedback_jobs.push(Request {
                    participant,
                    player_index,
                    progression: progression.clone(),
                    action: Action::Message { hash, manager },
                });
            }
        }
        if let Some(story) = &race.story {
            let objective = story.objective;
            // A single winning result message rides the completion
            // calls before the connection waits for the item offer.
            let action = match feedback_jobs.as_slice() {
                [
                    Request {
                        action: Action::Message { hash, manager },
                        ..
                    },
                ] => {
                    let action = Action::CompleteWithFeedback {
                        objective,
                        hash: *hash,
                        manager: *manager,
                    };
                    feedback_jobs.clear();
                    action
                }
                _ => Action::Complete { objective },
            };
            out.story.push(Request {
                participant,
                player_index: players
                    .runtime_index(HOST_SELECTOR as u8, self.persona, participant)
                    .map(u32::from)
                    .ok_or(replication::Error::UnknownObject)?,
                progression: story.progression.clone(),
                action,
            });
        }
        out.story.extend(feedback_jobs);
        Ok(())
    }

    /// Validate the story worker's callback before any world state is adopted.
    /// A finish credit alone cannot release the authored result-report barrier.
    pub(in crate::net::players) fn event_story_reported(
        &self,
        request: &Request,
        loaded: &crate::persistent::Loaded,
    ) -> Result<bool, replication::Error> {
        let Some(objective) = request.action.completed_objective() else {
            return Ok(false);
        };
        let Some(race) = self
            .event_state
            .entries
            .get(&request.participant)
            .and_then(|e| e.race.as_ref())
        else {
            return Ok(false);
        };
        let Some(story) = &race.story else {
            return Ok(false);
        };
        if story.objective != objective {
            return Ok(false);
        }
        if !race.credit_committed
            || (!race.reporting_started && race.outro_story_ms.is_none())
            || race.exit != Some(Exit::Completed)
        {
            return Err(replication::Error::Shape);
        }
        let restored = story
            .progression
            .catalog
            .restore(loaded, story.progression.settings)
            .map_err(|_| replication::Error::Shape)?;
        if !restored
            .branch(crate::progression::Branch::Main)
            .objectives()
            .get(&objective)
            .is_some_and(|s| s.completed)
        {
            return Err(replication::Error::Shape);
        }
        Ok(true)
    }

    /// Called after output capacity and all other adoption checks pass.
    pub(in crate::net::players) fn release_event_story(&mut self, participant: u16) -> Option<u64> {
        let race = self
            .event_state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())?;
        race.story = None;
        race.outro_story_ms
    }
}
