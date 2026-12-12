// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;

#[derive(Clone, Debug)]
pub(super) struct Presentation {
    pub properties: BTreeMap<nfs_content::scoring::participant_properties::Property, i32>,
    pub awards: Option<nfs_content::events::awards::ResultValues>,
}

/// Changed standings can arrive on the exact tick a contest's timer expires.
/// Their target must still be bound when the host sends the final slot calls.
pub(super) fn order_final_standings(out: &mut Out) -> Result<(), replication::Error> {
    let mut scores = std::mem::take(&mut out.finished_scores);
    scores.retain(|score| {
        out.rpcs
            .iter()
            .any(|rpc| matches!(rpc, HostRpc::GameMode(call) if call.target == *score))
    });
    if scores.is_empty() {
        return Ok(());
    }
    out.deleted.retain(|id| !scores.contains(id));
    let deletion = packed(Vec::new(), scores);
    // The nonempty suffix waits for the ordinary prefix to drain. Keeping
    // their original order also covers other racers' standings and the
    // notifications a finish produces after the final bank. The step's
    // original entries still follow all these notifications.
    let first = out
        .rpcs
        .len()
        .saturating_sub(nfs_world::session::MAX_EAGER_NOTIFICATIONS);
    let first = (first..out.rpcs.len())
        .find(|&i| entry_admitted(&deletion, &out.rpcs[i..]))
        .ok_or(replication::Error::Bound)?;
    let before = out.rpcs.split_off(first);
    out.entries.insert(0, (deletion, before));
    Ok(())
}

/// A time trial's result row replaces its results set logic: in the frame
/// that takes the participant from the outro to its result reporting and
/// final states the host creates the mode's third
/// `addsetparticipantnoevent` and deletes the results frame's set logic,
/// awards logic and result analysis logic; the new set logic goes with the
/// game mode. Returns whether the frame was produced: the step's calls
/// then leave in that frame or later (`Out::follow_from`), never ahead of
/// it (officially creation, deletions and the calls are one row).
///
/// OBSERVED, official mro-easy (world seconds; proposal
/// `specs/proposals/time-trial-end-rows-against-the-official-runs.md`):
/// time_trial_020_nar, mode 6766: 7421 created at 3041.280 in the row of
/// s64 m1, s24 m0, s24 m1, s5 m0 and s0 m1, with 7392 (the finish row's set
/// logic), 7393 (awards) and 7394 (result analysis) deleted in that row;
/// 7421 deleted with the mode at 3041.482. time_trial_027_nar, mode 3640:
/// 4445 created at 801.651 in the row of the same five calls, 4331, 4332
/// and 4333 deleted there. READ, installed content: every time trial's
/// game mode authors three spawners of this logic (sub-ID 7, channels 79,
/// 80 and 81 in time_trial_027_nar); the first is the race's
/// (`event_countdown_frame`), the second the results frame's
/// (`event_finish_presentation`). OBSERVED: the creation record names its
/// spawner, the `target_selector` of its reference to the mode. All ten
/// time trial set logics of mro-easy: 79 at the countdown (2298, 3702,
/// 6577, 6819), 80 at the finish (4331, 7392), 81 in the result or exit
/// row (4445, 7421, 3166, 6606): the third spawner is this row's. A mode
/// that authors no third spawner keeps its results logics to the
/// departure. NOT BUILT: after a race with an opponent the official set
/// logic and the mode's telemetry logic outlive the mode (4445 and 3642
/// deleted at 829.149, 27.3 s after mode 3640; 3166 at 624.946 after a
/// bust); a quit creates one in its exit row (6606 at 2850.279).
pub(super) fn result_set(
    content: &event_logic::Content,
    players: &mut Players,
    race: &mut Race,
    participant: u16,
    out: &mut Out,
) -> Result<bool, replication::Error> {
    if content.family() != event_logic::Family::TimeTrial {
        return Ok(false);
    }
    let Ok(layout) = content.logic(Owner::GameMode, names::ADD_SET, 2) else {
        return Ok(false);
    };
    let creation =
        content.game_mode_logic(layout, players.objects(), participant, race.game_mode, None)?;
    let record = players
        .spawn_entities(vec![creation], content.creation_content())?
        .remove(0);
    let mut gone = Vec::new();
    for logic in [Logic::AddSet(1), Logic::Outro, Logic::Awards] {
        gone.extend(race.logics.remove(&logic));
    }
    players.remove_entities(&gone)?;
    race.logics.insert(Logic::AddSet(2), record.id);
    out.records.push(record);
    out.deleted.extend(gone);
    Ok(true)
}

impl PlayerListener {
    /// Finish rank, clock and rewards commit at the crossing. Only presentation
    /// waits when crash recovery already owns this participant's sequence. This
    /// prevents a late crash completion from restoring driving over the outro.
    pub(super) fn event_finish_presentation(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        now_ms: u64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let race = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .ok_or(replication::Error::Shape)?;
        let Some(snapshot) = race.pending_outro.take() else {
            return Ok(());
        };
        let finish = race.finish.ok_or(replication::Error::Shape)?;
        let game_mode = race.game_mode;
        // A touge's results frame also creates a new restart and leave
        // logic, after the participant set and before the awards (official
        // touge 002 at 270.001 s: ghosts 1945 addset, 1946 restart, 1947
        // leave, 1948 awards, 1949 results, 1950 outro; MRO runs 1 and 3,
        // Amy touge 010, the Outlaw story touge 002; MRO run 6 created the
        // restart and leave one frame later). The holding logic and any
        // earlier restart and leave logic go in the same frame.
        let touge = content.family().holds_at_line();
        let mut gone = Vec::new();
        if touge {
            for logic in [Logic::Holding, Logic::Restart, Logic::Leave] {
                gone.extend(race.logics.remove(&logic));
            }
        }
        let created: &[Logic] = if touge {
            &[
                Logic::AddSet(1),
                Logic::Restart,
                Logic::Leave,
                Logic::Awards,
                Logic::Outro,
            ]
        } else if content.family() == event_logic::Family::TimeAttack {
            // OBSERVED time attack (flow 9 row 85283): participant set 7482,
            // awards 7483, result analysis 7484.
            &[Logic::AddSet(1), Logic::Awards, Logic::Outro]
        } else {
            &[Logic::AddSet(1), Logic::Outro, Logic::Awards]
        };
        let mut creations = Vec::new();
        for &logic in created {
            let (name, occurrence) = logic
                .name(content.family())
                .ok_or(replication::Error::Shape)?;
            let layout = content.logic(Owner::GameMode, name, occurrence)?;
            creations.push(content.game_mode_logic(
                layout,
                players.objects(),
                participant,
                game_mode,
                Some(event_logic::Results {
                    finish,
                    properties: &snapshot.properties,
                    awards: snapshot.awards.as_ref(),
                }),
            )?);
        }
        let mut records = players.spawn_entities(creations, content.creation_content())?;
        for (&logic, record) in created.iter().zip(&records) {
            race.logics.insert(logic, record.id);
        }
        let outro = content.sequence_creation(
            names::OUTRO_SEQUENCE,
            players.objects(),
            participant,
            game_mode,
        )?;
        let outro = players
            .spawn_entities(vec![outro], content.creation_content())?
            .remove(0);
        race.sequence = Some((Sequence::Outro, outro.id, false));
        let sequence = outro.id;
        records.push(outro);
        // The results screen drives the car (E1280: at the human's finish frame
        // the official host creates the outro's authored wander and speed-limit
        // goals and sets the Actor's first flag with them; both go at the outro's
        // end). Goals the intro left on the Actor are released first; a refused
        // assignment keeps the finish and is logged.
        let held = std::mem::take(&mut race.goals);
        release_goals(players, self.persona, participant, held, out);
        if content.sequence(names::OUTRO_SEQUENCE)?.wander.is_some() {
            match players.start_controlled_goals(
                HOST_SELECTOR as u8,
                self.persona,
                participant,
                content.outro_goals()?,
            ) {
                Ok(assigned) => {
                    race.goals = assigned[..assigned.len() - 1]
                        .iter()
                        .map(|r| r.id)
                        .collect();
                    tracing::info!(
                        participant,
                        goals = ?race.goals,
                        "owned event outro goals assigned; the Actor drives the results screen"
                    );
                    records.extend(assigned);
                }
                Err(error) => tracing::warn!(
                    participant,
                    ?error,
                    "owned event outro goals not assigned; the results screen keeps manual control"
                ),
            }
        }
        out.finished_scores
            .extend(race.logics.get(&Logic::Score).copied());
        for logic in [
            Logic::Restart,
            Logic::Leave,
            Logic::AddSet(0),
            Logic::OngoingScore,
            Logic::ResultTracking,
            Logic::DrivingStyle,
            Logic::Score,
        ] {
            // A touge keeps the restart and leave logics it just created.
            if touge && matches!(logic, Logic::Restart | Logic::Leave) {
                continue;
            }
            gone.extend(race.logics.remove(&logic));
        }
        players.remove_entities(&gone)?;
        state
            .steps
            .push_back((now_ms + FINISH_FOLLOW_MS, participant, Step::Finished));
        // The outro's authored server delay stops it when the client never
        // reports the results screen done (installed wanderoutro Delay #49).
        state.steps.push_back((
            now_ms + OUTRO_FALLBACK_MS,
            participant,
            Step::OutroFallback { sequence },
        ));
        out.records.extend(records);
        out.deleted.extend(gone);
        Ok(())
    }
}
