// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Drift families: the score each participant's drift score logic holds, the
//! contest's opponents and the contest's end on its timer.
use super::*;

/// One drift contest opponent whose score logic the host runs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::net::players) struct DriftRacer {
    /// The human whose event the opponent races in.
    pub owner: u16,
    pub event_id: u32,
    pub participant: u16,
    pub car_key: u64,
    pub vehicle: u16,
}

impl PlayerListener {
    /// Opponents of running drift contests, each with its own score logic
    /// fed by its car (official E1026 029: the host ranks AI scores 17848
    /// and 16822 beside the player's 52970).
    pub(in crate::net::players) fn event_drift_racers(&self) -> Vec<DriftRacer> {
        let Some(catalog) = self.events.as_deref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (&owner, entry) in &self.event_state.entries {
            let Some(race) = entry.race.as_ref() else {
                continue;
            };
            if !matches!(race.phase, Phase::Countdown | Phase::Racing)
                || race.finish.is_some()
                || !race.logics.contains_key(&Logic::Score)
                || catalog
                    .get(race.event_id)
                    .is_none_or(|c| c.family() != event_logic::Family::DriftContest)
            {
                continue;
            }
            for member in race.ai.iter().flat_map(|g| &g.racers.members) {
                out.push(DriftRacer {
                    owner,
                    event_id: race.event_id,
                    participant: member.ids.participant,
                    car_key: member.selection.car_key,
                    vehicle: member.ids.vehicle,
                });
            }
        }
        out
    }

    /// Each contest opponent's score at this moment (bank plus chain).
    fn event_drift_opponent_scores(
        &self,
        content: &event_logic::Content,
        owner: u16,
    ) -> BTreeMap<u16, i32> {
        let Some(scoring) = self.scoring.as_deref() else {
            return BTreeMap::new();
        };
        self.scoring_state
            .drift_ai
            .iter()
            .filter(|(_, ai)| ai.owner == owner)
            .filter_map(|(&p, ai)| {
                drift_total(scoring, content.family(), ai.which, &ai.session, p).map(|s| (p, s))
            })
            .collect()
    }

    /// A drift contest's timer end: the human and every opponent are ranked
    /// by score (ties keep the human ahead), the opponents finish in rank
    /// order, then the human (official E1026 029_nar: 4th of 4 lost, 1st won).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn event_contest_end(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        now_ms: u64,
        out: &mut Out,
        completions: &mut Vec<AwardRequest>,
    ) -> Result<(), replication::Error> {
        let human = self.event_drift_score(content, participant).unwrap_or(0);
        let opponents = self.event_drift_opponent_scores(content, participant);
        let race = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .ok_or(replication::Error::Shape)?;
        let members: Vec<u16> = race
            .ai
            .iter()
            .flat_map(|g| g.racers.members.iter().map(|m| m.ids.participant))
            .collect();
        let mut ranking: Vec<(i32, bool, u16)> = members
            .iter()
            .map(|&p| (opponents.get(&p).copied().unwrap_or(0), false, p))
            .chain(std::iter::once((human, true, participant)))
            .collect();
        ranking.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
        // Everyone leaves the pacing group (the human too, as a finish
        // crossing would release it) and the opponents leave the route.
        for &(_, is_human, racer) in &ranking {
            if !is_human && let Some(progress) = race.progress.as_mut() {
                progress.withdraw(racer);
            }
            if let Some(commands) = race.ai.as_mut().and_then(|g| g.commands.as_mut()) {
                ai::append(out, commands.withdraw(players, racer)?);
            }
        }
        for (rank, &(_, is_human, racer)) in ranking.iter().enumerate() {
            if !is_human {
                let position = u16::try_from(rank + 1).map_err(|_| replication::Error::Bound)?;
                self.event_ai_finish(content, players, race, racer, position, now_ms, out)?;
            }
        }
        let position = ranking
            .iter()
            .position(|r| r.1)
            .ok_or(replication::Error::Shape)?
            + 1;
        let event_time = content
            .event()
            .game_mode
            .event_time
            .ok_or(replication::Error::Shape)?;
        tracing::info!(
            participant,
            human,
            ?opponents,
            position,
            "owned drift contest timer ended"
        );
        let finish = Finish {
            race_ms: (event_time * 1000.) as i32,
            position: i32::try_from(position).map_err(|_| replication::Error::Bound)?,
            participants: members.len() + 1,
            score: Some(human),
        };
        self.event_human_finished(
            content,
            players,
            state,
            participant,
            finish,
            now_ms,
            out,
            completions,
        )
    }
}
