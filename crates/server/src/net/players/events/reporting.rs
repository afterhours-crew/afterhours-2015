// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::net::items::story::Request;

impl PlayerListener {
    /// Hand an opening sprint's paid winning result to the story worker,
    /// once: when the host stops the outro, or at the outro's end when the
    /// credit had not committed by the Stop.
    ///
    /// Officially the result's completion calls leave in the frame that
    /// ends the outro and creates the cooldown (E1026 flow 9: 269,798 ms,
    /// with the outro's deletion and the cooldown's creation; the Stop left
    /// at 269,592 ms and the client completed at 269,620 ms). The completion
    /// here is a durable transaction announced only after it commits, a
    /// world pass after it was handed over, so it is handed over at the
    /// Stop, which the outro's end always follows (the client's completion
    /// or `OUTRO_COMPLETION_MS`), and its announcement is held until that
    /// end (`event_result_held`). A commit that lands later is announced
    /// when it lands, as before.
    pub(super) fn submit_opening_result(
        &self,
        content: &event_logic::Content,
        players: &Players,
        race: &mut Race,
        participant: u16,
        now_ms: u64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        if race.result_submitted_ms.is_none()
            && race.credit_committed
            && race.story.is_some()
            && names::AMY_OPENING_SPRINTS
                .iter()
                .any(|(id, _)| *id == content.event().game_mode_id)
        {
            self.queue_result_story(content, players, race, participant, out)?;
            race.result_submitted_ms = Some(now_ms);
        }
        Ok(())
    }

    /// Whether `participant`'s committed result for `objective` waits for
    /// its stopped outro to end before it is announced. Bounded by the
    /// outro's own completion deadline, so a race that can no longer end its
    /// outro (events disabled) never keeps the commit unannounced.
    pub(in crate::net::players) fn event_result_held(
        &self,
        participant: u16,
        objective: u64,
    ) -> bool {
        self.event_state
            .entries
            .get(&participant)
            .and_then(|e| e.race.as_ref())
            .is_some_and(|race| {
                race.story
                    .as_ref()
                    .is_some_and(|s| s.objective == objective)
                    && matches!(race.sequence, Some((Sequence::Outro, _, true)))
                    && race
                        .result_submitted_ms
                        .is_some_and(|at| self.world_ms <= at + OUTRO_COMPLETION_MS)
            })
    }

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
        // The position the result reports to the filters: a trial's 1 or 0
        // against its target (`event_logic::Content::result_position`).
        let position = race
            .finish
            .map(|finish| content.result_position(finish))
            .transpose()?;
        if let (Some(progression), Some(loaded), Some(position)) =
            (&self.progression, self.persistent.as_deref(), position)
            && let Some(messages) = &progression.messages
            && let Ok(mut feedback) = progression.played_result_feedback(
                content.played(),
                &content.event().categories,
                position,
                loaded,
            )
        {
            // The latches this reported result sets
            // (`active_invitations::result_latch`).
            feedback.extend(self.result_latch_messages(
                progression,
                &content.event().categories,
                position,
                loaded,
            ));
            // The won feedback a won result selects (`active_invitations::won_feedback`).
            feedback.extend(self.won_feedback_messages(
                progression,
                &content.event().categories,
                position,
                loaded,
            ));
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
        // The chapter counters this reported result increments, committed
        // with the pass (`active_invitations::counter_fork`).
        if let Some(messages) = self.progression.as_ref().and_then(|p| p.messages.as_ref()) {
            out.counted
                .extend(super::super::active_invitations::counter_fork::steps(
                    &messages.chapters.counters,
                    race.story.as_ref().map(|s| s.objective),
                    position,
                ));
        }
        // The fork branches this reported result records, applied with the
        // pass (`active_invitations::result_fork`).
        if let (Some(progression), Some(loaded), Some(position)) =
            (&self.progression, self.persistent.as_deref(), position)
        {
            out.forked.extend(self.result_fork_steps(
                progression,
                &content.event().categories,
                position,
                loaded,
            ));
        }
        // A two-result objective's race leg (`progression::dual`): the
        // reported result of a narrative leg, while the objective's gate is
        // open, saves that leg's integer, with the rule's "either leg saved"
        // message (Build 03 flat 116). OBSERVED official Amy Medium flow 21:
        // 116 was added in the narrative Sprint 037's wall result frame; the
        // game sees the save only as the race switch turning off (maps309,
        // STY-B3M-002), sent with the commit's synced bools.
        if let (Some(progression), Some(loaded), Some(position)) =
            (&self.progression, self.persistent.as_deref(), position)
            && !progression.dual_results.is_empty()
        {
            match progression.saved_leg(content.played(), &content.event().categories, loaded) {
                Ok(Some(leg)) => {
                    // The leg counters this result increments, and the reset
                    // the first saved leg starts (`counter_fork::leg_steps`;
                    // Build 03 fork #9, flat 936 at the completion).
                    if let Some(messages) = &progression.messages {
                        // The "either leg saved" edge: no leg saved before
                        // this one (an unreadable save counts as not first).
                        let first_leg = progression
                            .saved_legs(leg.objective, loaded)
                            .is_ok_and(|n| n == 0);
                        out.counted.extend(
                            super::super::active_invitations::counter_fork::leg_steps(
                                &messages.chapters.counters,
                                leg.objective,
                                position,
                                first_leg,
                            ),
                        );
                    }
                    let saved_message = progression
                        .dual_results
                        .iter()
                        .find(|r| r.objective == leg.objective)
                        .and_then(|r| {
                            let manager =
                                progression.messages.as_ref()?.manager(r.saved_message.1)?;
                            Some((r.saved_message.0, manager))
                        });
                    if saved_message.is_none() {
                        tracing::warn!(
                            participant,
                            objective = leg.objective,
                            "two-result leg message has no manager; the leg is saved alone"
                        );
                    }
                    tracing::info!(
                        participant,
                        objective = leg.objective,
                        integer = leg.integer,
                        "owned event result saves a race leg"
                    );
                    out.story.push(Request {
                        participant,
                        player_index: players
                            .runtime_index(HOST_SELECTOR as u8, self.persona, participant)
                            .map(u32::from)
                            .ok_or(replication::Error::UnknownObject)?,
                        progression: progression.clone(),
                        action: Action::SaveLeg {
                            objective: leg.objective,
                            integer: leg.integer,
                            saved_message,
                        },
                    });
                }
                Ok(None) => {}
                // A narrative leg finished with the gate closed (objective
                // done or invitation unread) saves nothing.
                Err(error) => tracing::warn!(
                    participant,
                    ?error,
                    "narrative race leg reported with its gate closed; nothing saved"
                ),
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
        if race.result_submitted_ms.is_some()
            && race.outro_story_ms.is_none()
            && !race.reporting_started
        {
            // Submitted at the Stop, and the outro did not end inside its
            // completion deadline (`event_result_held` gave up): the commit
            // is durable and is adopted like any other completion, without
            // this race's timer origin.
            tracing::warn!(
                participant = request.participant,
                objective,
                producer = "event result",
                reason = "the stopped outro never ended",
                "opening result announced without its outro's end"
            );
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
