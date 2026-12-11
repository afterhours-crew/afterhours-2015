// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Time attacks (`timeattackgamemode`, DRAFT `specs/events/time-attack.feature`):
//! every racer laps the circuit until the authored EventTime runs out; then
//! everyone is placed by their best completed lap.
//!
//! OBSERVED (official Amy Medium flow 9, `timeattack_014_nar`): the result
//! tracking logic 6478 is created at row 75383 (1,493.224 s) and the result
//! analysis 7484 with the awards selector 7483 at row 85283 (1,673.230 s),
//! 180.006 s later: the installed 180 s EventTime. The mode authors no
//! FinishLine transition (READ, installed lifecycle: Waypoints leaves to the
//! outro by its Triggered transition), so the route's end does not finish it.
//!
//! INFERRED (held until `timeattackresultanalysislogic`'s sort is traced): the
//! placing is by best completed lap, ascending; a racer without a completed
//! lap is placed after every racer with one, in join order; equal laps keep
//! join order. The capture has one timed finish and no placement row.
use super::*;

/// Each racer's lap clock: when its current lap started and its best
/// completed lap (seconds on the race clock).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Laps {
    started: BTreeMap<u16, f32>,
    best: BTreeMap<u16, f32>,
}

impl Laps {
    /// Record an accepted crossing of `racer` at race time `seconds`.
    /// `completed` is whether this crossing ended a lap (the route wrapped to
    /// its first checkpoint). A lap starts at the race start (0 s).
    pub(super) fn crossed(&mut self, racer: u16, completed: bool, seconds: f32) {
        if !completed || !seconds.is_finite() {
            return;
        }
        let start = self.started.get(&racer).copied().unwrap_or(0.);
        let lap = seconds - start;
        if lap > 0. {
            let best = self.best.entry(racer).or_insert(lap);
            if lap < *best {
                *best = lap;
            }
        }
        self.started.insert(racer, seconds);
    }
    /// The racer's best completed lap in whole milliseconds.
    pub(super) fn best_ms(&self, racer: u16) -> Option<i32> {
        self.best.get(&racer).map(|s| (s * 1000.) as i32)
    }
}

/// The placing at the timer: (best lap ms, is_human, participant) in rank
/// order. `roster` is the join order and holds the human exactly once.
pub(super) fn time_attack_ranking(
    human_participant: u16,
    roster: &[u16],
    laps: &Laps,
) -> Result<Vec<(Option<i32>, bool, u16)>, replication::Error> {
    if roster.iter().filter(|&&p| p == human_participant).count() != 1 {
        return Err(replication::Error::Shape);
    }
    let mut ranking: Vec<(Option<i32>, bool, u16)> = roster
        .iter()
        .map(|&p| (laps.best_ms(p), p == human_participant, p))
        .collect();
    // Stable: equal laps, and racers without a lap, keep join order.
    ranking.sort_by_key(|r| (r.0.is_none(), r.0.unwrap_or(i32::MAX)));
    Ok(ranking)
}

impl PlayerListener {
    /// A time attack's timer end: the opponents finish in rank order, then
    /// the human, with the race time at the EventTime.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn event_time_attack_end(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        now_ms: u64,
        out: &mut Out,
        completions: &mut Vec<AwardRequest>,
    ) -> Result<(), replication::Error> {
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
        // Join order. An opponent that already left (its DNF deadline) is
        // not placed again, but still counts among the participants: the
        // placement tiers compare against the joined count.
        let (joined, roster): (usize, Vec<u16>) = match race.progress.as_ref() {
            Some(progress) => (
                progress.participants().len(),
                progress
                    .participants()
                    .iter()
                    .filter(|p| p.id == participant || !p.withdrawn)
                    .map(|p| p.id)
                    .collect(),
            ),
            None => (
                members.len() + 1,
                std::iter::once(participant)
                    .chain(members.iter().copied())
                    .collect(),
            ),
        };
        let ranking = time_attack_ranking(participant, &roster, &race.laps)?;
        for &(_, is_human, racer) in &ranking {
            if !is_human && let Some(progress) = race.progress.as_mut() {
                progress.withdraw(racer);
            }
            if let Some(route) = race.route.as_mut() {
                ai::append(out, route.withdraw_or_clear(players, racer)?);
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
        let best = race.laps.best_ms(participant);
        // The timer ends the human's race: its DNF deadline goes with it
        // (the drift contest's runs to the timer; a time attack's must not
        // fire into the results).
        race.deadline = None;
        tracing::info!(
            participant,
            best_lap_ms = ?best,
            ?ranking,
            position,
            "owned time attack timer ended"
        );
        let finish = Finish {
            race_ms: (event_time * 1000.) as i32,
            position: i32::try_from(position).map_err(|_| replication::Error::Bound)?,
            participants: joined,
            score: None,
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

#[cfg(test)]
mod tests {
    use super::*;

    // Spec: EVT-TAK-003
    #[test]
    fn build02_time_attack_best_completed_lap_places_ascending_and_lapless_racers_last() {
        let mut laps = Laps::default();
        // Human 5: laps of 40 s and 35 s; opponent 7: 38 s; opponent 9 none.
        laps.crossed(5, false, 10.);
        laps.crossed(5, true, 40.);
        laps.crossed(5, true, 75.);
        laps.crossed(7, true, 38.);
        laps.crossed(9, false, 30.);
        assert_eq!(laps.best_ms(5), Some(35_000));
        assert_eq!(laps.best_ms(7), Some(38_000));
        assert_eq!(laps.best_ms(9), None);
        let ranking = time_attack_ranking(5, &[9, 5, 7], &laps).unwrap();
        assert_eq!(
            ranking,
            vec![
                (Some(35_000), true, 5),
                (Some(38_000), false, 7),
                (None, false, 9)
            ]
        );
        // A slower later lap keeps the best.
        laps.crossed(5, true, 120.);
        assert_eq!(laps.best_ms(5), Some(35_000));
    }

    // Spec: EVT-TAK-003
    #[test]
    fn build02_time_attack_equal_laps_keep_join_order_and_the_human_must_be_listed_once() {
        let mut laps = Laps::default();
        laps.crossed(7, true, 40.);
        laps.crossed(5, true, 40.);
        let ranking = time_attack_ranking(5, &[7, 5], &laps).unwrap();
        assert_eq!(ranking[0].2, 7);
        assert_eq!(ranking[1].2, 5);
        assert!(time_attack_ranking(5, &[7], &laps).is_err());
        assert!(time_attack_ranking(5, &[5, 5], &laps).is_err());
    }
}
