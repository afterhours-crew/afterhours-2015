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
            // A touge's opponents keep scoring while the human waits in the
            // holding state, until its timer places everyone.
            if !matches!(race.phase, Phase::Countdown | Phase::Racing)
                || race.finish.is_some()
                || !(race.logics.contains_key(&Logic::Score) || race.holding.is_some())
                || catalog
                    .get(race.event_id)
                    .is_none_or(|c| !c.family().scores_opponents())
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
    pub(super) fn event_drift_opponent_scores(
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
                drift_total(
                    scoring,
                    content.family(),
                    ai.which,
                    &ai.session,
                    u64::from(p),
                )
                .map(|s| (p, s))
            })
            .collect()
    }

    /// A drift contest's timer end: the human and every opponent are ranked
    /// by score, descending (`driftcontesteventresultanalysislogic` #41
    /// SortAndRank, `SortOrder_Descending`, `UseTieBreaker false`; E1026
    /// 029_nar: 3 of 3 official placings follow the score order, 4th of 4
    /// lost, 1st won), the opponents finish in rank order, then the human.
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
        // Join order: the race progress roster (the human who launched the
        // contest, then the opponents in spawn order).
        let roster: Vec<u16> = match race.progress.as_ref() {
            Some(progress) => progress.participants().iter().map(|p| p.id).collect(),
            None => std::iter::once(participant)
                .chain(members.iter().copied())
                .collect(),
        };
        let ranking = contest_ranking(participant, human, &roster, &opponents)?;
        // Everyone leaves the pacing group (the human too, as a finish
        // crossing would release it) and the opponents leave the route.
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

/// The contest's placing: every participant of the contest in join order
/// (`roster`), each opponent without a stored score at 0, ranked by
/// `integers::rank` (descending, one-based, stable), with no preference for
/// the human. Equal scores keep join order: a hypothesis until the native
/// `UseTieBreaker false` rank is traced (E1288 O3), so every tie is logged.
/// Returns (score, is_human, participant) in rank order.
pub(super) fn contest_ranking(
    human_participant: u16,
    human: i32,
    roster: &[u16],
    opponents: &BTreeMap<u16, i32>,
) -> Result<Vec<(i32, bool, u16)>, replication::Error> {
    if roster.iter().filter(|&&p| p == human_participant).count() != 1 {
        return Err(replication::Error::Shape);
    }
    let roster: Vec<(i32, bool, u16)> = roster
        .iter()
        .map(|&p| {
            if p == human_participant {
                (human, true, p)
            } else {
                (opponents.get(&p).copied().unwrap_or(0), false, p)
            }
        })
        .collect();
    let values: Vec<i32> = roster.iter().map(|r| r.0).collect();
    let ranks =
        nfs_world::scoring::integers::rank(&values).map_err(|_| replication::Error::Bound)?;
    let mut ranked: Vec<(i32, (i32, bool, u16))> = ranks.into_iter().zip(roster).collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    let ranking: Vec<(i32, bool, u16)> = ranked.into_iter().map(|(_, r)| r).collect();
    for group in ranking.chunk_by(|a, b| a.0 == b.0) {
        if group.len() > 1 {
            tracing::info!(
                participant = human_participant,
                score = group[0].0,
                tied = ?group.iter().map(|r| r.2).collect::<Vec<_>>(),
                "tie: drift contest placing at an equal score keeps join order (untraced, E1288 O3)"
            );
        }
    }
    Ok(ranking)
}

/// Standings slots of a drift contest's score logic.
pub(in crate::net::players) const SLOTS: usize = 3;
/// The first slot's serializer (`driftcontestscorelogic` s4; s5 and s6 follow).
const FIRST_SLOT_SELECTOR: u16 = 4;

/// A drift contest's top-three standings: `participantscorelistlogic`'s
/// sorter over the racers' banked `driftscoreresult` and its three
/// IntParticipantPropertySorterQueryByIndex slots, which the host replicates
/// as `RpcOptionalReferenceI32` serializers s4..s6 (observed):
/// - manu dc027 creation: the slots name the three opponents with 0, in their
///   spawn order (the player's own row is not among them);
/// - E1026 029 D3: each change of a racer's banked score re-sorts the table,
///   and every slot whose holder or score changed is sent as method 0 with
///   the participant and the score (a 32-bit word).
///
/// Sorting follows the traced small-grid contract (`rank_sorter`): rows in
/// first-notification order, equal scores keep their order.
///
/// A touge's slots show a window around the human instead (`window`).
#[derive(Clone, Debug)]
pub(in crate::net::players) struct Standings {
    sorter: nfs_world::scoring::rank_sorter::Sorter,
    notified: BTreeMap<u16, i32>,
    slots: [Option<nfs_world::scoring::rank_query::Row>; SLOTS],
    /// The touge's human, whose rank centres the slot window.
    window: Option<u16>,
}

impl Standings {
    /// The opponents in spawn order, each notified at 0.
    pub(in crate::net::players) fn new(opponents: &[u16]) -> Result<Self, replication::Error> {
        use nfs_world::scoring::rank_sorter::{Order, Sorter};
        let mut sorter = Sorter::new(Order::Descending);
        let mut notified = BTreeMap::new();
        for &opponent in opponents {
            sorter
                .notify(u64::from(opponent), 0)
                .map_err(|_| replication::Error::Bound)?;
            notified.insert(opponent, 0);
        }
        let mut slots = [None; SLOTS];
        for (slot, row) in slots.iter_mut().zip(sorter.rows()) {
            *slot = Some(*row);
        }
        Ok(Self {
            sorter,
            notified,
            slots,
            window: None,
        })
    }

    /// A touge's standings (`tougescorelogic` fields 10..12, the
    /// `participantscorelistlogic` queries #6, #4 and #5 in serializer
    /// order): the creation names the opponents at 0 in spawn order, as a
    /// contest's (official touge 002 at 91.498 s: 716, 715 and 719 at 0).
    pub(in crate::net::players) fn touge(
        human: u16,
        opponents: &[u16],
    ) -> Result<Self, replication::Error> {
        let mut standings = Self::new(opponents)?;
        standings.window = Some(human);
        Ok(standings)
    }

    /// The slots' holders for the score logic's creation.
    pub(in crate::net::players) fn holders(&self) -> [Option<(u16, i32)>; SLOTS] {
        self.slots
            .map(|row| row.and_then(|r| u16::try_from(r.participant).ok().map(|p| (p, r.value))))
    }

    /// The human's rank and the participant count as `tougescorelogic`'s
    /// SortAndRank #45 publishes them (the interpreter's contract: a
    /// descending stable sort over the stored values in participant order),
    /// once the human has a stored value.
    pub(in crate::net::players) fn rank(&self) -> Option<(usize, usize)> {
        let human = self.window?;
        if !self.notified.contains_key(&human) {
            return None;
        }
        let mut values: Vec<(u16, i32)> = self.notified.iter().map(|(&p, &v)| (p, v)).collect();
        values.sort_by_key(|v| std::cmp::Reverse(v.1));
        let rank = values.iter().position(|(p, _)| *p == human)? + 1;
        Some((rank, values.len()))
    }

    /// The sorter rows the slots show. A contest shows the top three. A
    /// touge shows the window that `participantscorelistlogic`'s Math #12
    /// centres on the human's rank R of N, `clamp(R, min(2, N-1), N-1) -
    /// min(N-3, 0)`, with Math #13/#10/#11 indexing ranks centre-1, centre
    /// and centre+1 (fields 13..15; content). When the human is last of
    /// three or more, the official slots carry ranks 1 and 2 and only s6
    /// follows field 15 (observed: MRO touge runs 3, 4 and 5 at their ends,
    /// outlaw-medium touge 002 at 108.399 s; the native cause is not traced).
    fn shown(&self) -> [Option<usize>; SLOTS] {
        let Some((rank, count)) = self.rank() else {
            return [Some(0), Some(1), Some(2)];
        };
        if count >= 3 && rank == count {
            return [Some(0), Some(1), Some(count - 1)];
        }
        let (rank, count) = (rank as i64, count as i64);
        let low = 2.min(count - 1);
        let high = count - 1;
        let centre = rank.max(low).min(high) - (count - 3).min(0);
        [centre - 2, centre - 1, centre].map(|i| usize::try_from(i).ok())
    }

    /// A racer's banked score; the slots whose holder or score changed. An
    /// equal score is not a notification (the score store suppresses it).
    pub(in crate::net::players) fn notify(
        &mut self,
        racer: u16,
        score: i32,
    ) -> Result<Vec<(usize, u16, i32)>, replication::Error> {
        if self.notified.get(&racer) == Some(&score) {
            return Ok(Vec::new());
        }
        self.notified.insert(racer, score);
        self.sorter
            .notify(u64::from(racer), score)
            .map_err(|_| replication::Error::Bound)?;
        let rows = self.sorter.rows().to_vec();
        let shown = match self.window {
            Some(_) => self.shown(),
            None => [Some(0), Some(1), Some(2)],
        };
        let mut changed = Vec::new();
        for (slot, current) in self.slots.iter_mut().enumerate() {
            let row = shown[slot].and_then(|index| rows.get(index).copied());
            if row != *current {
                *current = row;
                if let Some(row) = row {
                    let holder =
                        u16::try_from(row.participant).map_err(|_| replication::Error::Shape)?;
                    changed.push((slot, holder, row.value));
                }
            }
        }
        Ok(changed)
    }
}

/// Name the standings' holders in the score logic's slot serializers, in
/// field order (s4, s5, s6).
pub(in crate::net::players) fn seed_slots(
    creation: &mut nfs_world::replication::entity::creation::Creation,
    holders: [Option<(u16, i32)>; SLOTS],
) -> Result<(), replication::Error> {
    use nfs_world::replication::entity::Initial;
    let initial = creation
        .body
        .initial
        .as_mut()
        .ok_or(replication::Error::Shape)?;
    let mut holders = holders.into_iter();
    for field in initial.iter_mut() {
        if let Initial::RpcOptionalReferenceI32 { rpc, value } = field {
            let slot = rpc
                .selector
                .checked_sub(FIRST_SLOT_SELECTOR)
                .ok_or(replication::Error::Shape)?;
            if usize::from(slot) >= SLOTS {
                return Err(replication::Error::Shape);
            }
            *value = holders.next().ok_or(replication::Error::Shape)?;
        }
    }
    Ok(())
}

impl PlayerListener {
    /// Every racer's banked score in a running drift contest (opponents in
    /// spawn order, then the human), notified to the standings; each changed
    /// slot is sent on the score logic (official E1026 029 s4..s6 m0).
    pub(super) fn event_contest_standings(
        &self,
        players: &Players,
        state: &mut State,
        participant: u16,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let Some(scoring) = self.scoring.as_deref() else {
            return Ok(());
        };
        let mut banks: Vec<(u16, i32)> = Vec::new();
        let race = state
            .entries
            .get(&participant)
            .and_then(|e| e.race.as_ref())
            .ok_or(replication::Error::Shape)?;
        for member in race.ai.iter().flat_map(|g| &g.racers.members) {
            let racer = member.ids.participant;
            if let Some(ai) = self.scoring_state.drift_ai.get(&racer)
                && ai.owner == participant
                && let Some(bank) = drift_bank(scoring, ai.which, &ai.session, u64::from(racer))
            {
                banks.push((racer, bank));
            }
        }
        let human = self.scoring_state.live.get(&participant).and_then(|live| {
            let entity = live
                .entities
                .iter()
                .find(|e| matches!(e.which, crate::scoring::Which::EventLogic(_)))?;
            drift_bank(scoring, entity.which, &entity.session, self.persona)
        });
        if let Some(bank) = human {
            banks.push((participant, bank));
        }
        let race = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .ok_or(replication::Error::Shape)?;
        let ghost = *race
            .logics
            .get(&Logic::Score)
            .ok_or(replication::Error::Shape)?;
        let Some(standings) = race.standings.as_mut() else {
            return Ok(());
        };
        for (racer, bank) in banks {
            for (slot, holder, score) in standings.notify(racer, bank)? {
                let selector = FIRST_SLOT_SELECTOR + slot as u16;
                out.rpcs.push(HostRpc::GameMode(
                    event_logic::call(
                        players.objects(),
                        ghost,
                        selector,
                        0,
                        Some(holder),
                        Arguments::Word(score as u32),
                    )
                    .map_err(|_| replication::Error::Shape)?,
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placing(roster: &[u16], human: i32, opponents: &[(u16, i32)]) -> Vec<(i32, bool, u16)> {
        contest_ranking(1, human, roster, &opponents.iter().copied().collect()).unwrap()
    }
    fn position(ranking: &[(i32, bool, u16)]) -> usize {
        ranking.iter().position(|r| r.1).unwrap() + 1
    }

    /// E1288: the contest placing follows the score, descending (content
    /// #41; 3 of 3 official E1026 contests). The official numbers are used
    /// as plain integers: 107 against 16,707, 16,492 and 3,535 placed 4th;
    /// 46,644 (the last banked value at the awards creation; the final
    /// 49,383 ranks the same) against 17,438, 16,900 and 3,930 placed 1st.
    #[test]
    fn drift_contest_ranking_has_no_human_bias() {
        let roster = [1, 598, 601, 604];
        let lost = placing(&roster, 107, &[(598, 16_707), (601, 16_492), (604, 3_535)]);
        assert_eq!(position(&lost), 4);
        assert_eq!(
            lost.iter().map(|r| r.2).collect::<Vec<_>>(),
            [598, 601, 604, 1]
        );
        for human in [46_644, 49_383] {
            let won = placing(
                &roster,
                human,
                &[(598, 17_438), (601, 16_900), (604, 3_930)],
            );
            assert_eq!(position(&won), 1);
        }
        // Opponents without a stored score enter at 0: the human's 0 is one
        // of four placings, not 1 of 1.
        let empty = placing(&roster, 0, &[]);
        assert_eq!(empty.len(), 4);
        assert!(empty.iter().all(|r| r.0 == 0));
        // An exact tie keeps join order (hypothesis, E1288 O3), whoever
        // joined first; the human gets no preference.
        assert_eq!(position(&empty), 1);
        let joined_later = placing(&[598, 601, 1, 604], 0, &[]);
        assert_eq!(position(&joined_later), 3);
        let tied = placing(&[598, 1, 601], 500, &[(598, 500), (601, 900)]);
        assert_eq!(tied.iter().map(|r| r.2).collect::<Vec<_>>(), [601, 598, 1]);
        // The roster must hold the human exactly once.
        assert!(contest_ranking(1, 0, &[598, 601], &BTreeMap::new()).is_err());
        assert!(contest_ranking(1, 0, &[1, 1], &BTreeMap::new()).is_err());
    }

    #[test]
    fn standings_start_with_the_opponents_and_send_only_changed_slots() {
        // Three opponents in spawn order hold the slots at 0 (manu dc027).
        let mut s = Standings::new(&[2636, 2637, 2635]).unwrap();
        assert_eq!(
            s.holders(),
            [Some((2636, 0)), Some((2637, 0)), Some((2635, 0))]
        );
        // The player at 0 is the fourth row: no slot changes.
        assert_eq!(s.notify(2628, 0).unwrap(), vec![]);
        // An equal score is not a notification.
        assert_eq!(s.notify(2636, 0).unwrap(), vec![]);
        // The last opponent banks first and takes the top slot.
        assert_eq!(
            s.notify(2635, 20).unwrap(),
            vec![(0, 2635, 20), (1, 2636, 0), (2, 2637, 0)]
        );
        // A raised score that keeps its place changes only its own slot.
        assert_eq!(s.notify(2635, 30).unwrap(), vec![(0, 2635, 30)]);
        // The player passes everyone; ties keep their earlier order.
        assert_eq!(
            s.notify(2628, 4872).unwrap(),
            vec![(0, 2628, 4872), (1, 2635, 30), (2, 2636, 0)]
        );
        assert_eq!(
            s.holders(),
            [Some((2628, 4872)), Some((2635, 30)), Some((2636, 0))]
        );
    }

    fn touge(human: u16, opponents: &[u16], scores: &[(u16, i32)]) -> Standings {
        let mut s = Standings::touge(human, opponents).unwrap();
        for &(racer, score) in scores {
            s.notify(racer, score).unwrap();
        }
        s
    }

    /// The touge's creation names the opponents at 0 in spawn order (official
    /// touge 002 at 91.498 s: 716, 715, 719), like a contest's.
    #[test]
    fn touge_standings_start_with_the_opponents_in_spawn_order() {
        let s = Standings::touge(438, &[716, 715, 719, 718, 717, 714]).unwrap();
        assert_eq!(
            s.holders(),
            [Some((716, 0)), Some((715, 0)), Some((719, 0))]
        );
        assert_eq!(s.rank(), None, "no rank before the human's bank is stored");
    }

    /// The window: ranks centre-1, centre and centre+1 around the human's
    /// rank (content Math #12, clamped to 2..N-1). Official touge 002: 1st of
    /// 7 shows ranks 1-3 (s4 438, s5 714, s6 719 at the end), 5th of 7 shows
    /// ranks 4-6 (127.398 s: s4 717, s5 438, s6 718).
    #[test]
    fn touge_standings_centre_a_window_on_the_human() {
        let opponents = [716, 715, 719, 718, 717, 714];
        let first = touge(
            438,
            &opponents,
            &[
                (438, 134_522),
                (714, 84_290),
                (719, 82_479),
                (718, 82_146),
                (715, 81_893),
                (717, 80_337),
                (716, 20_252),
            ],
        );
        assert_eq!(first.rank(), Some((1, 7)));
        assert_eq!(
            first.holders(),
            [
                Some((438, 134_522)),
                Some((714, 84_290)),
                Some((719, 82_479))
            ]
        );
        let fifth = touge(
            438,
            &opponents,
            &[
                (714, 30_000),
                (715, 25_000),
                (719, 20_850),
                (717, 14_568),
                (438, 12_712),
                (718, 11_863),
                (716, 10_326),
            ],
        );
        assert_eq!(fifth.rank(), Some((5, 7)));
        assert_eq!(
            fifth.holders(),
            [
                Some((717, 14_568)),
                Some((438, 12_712)),
                Some((718, 11_863))
            ]
        );
    }

    /// A last human sees ranks 1 and 2 and its own row (official MRO touge
    /// run 3 at the end: s4 6214 35,496, s5 6213 34,996, s6 377 10,374 while
    /// fields 13..15 are 3, 4, 5); the window rule alone would show ranks 3-5.
    #[test]
    fn a_last_touge_human_sees_the_top_two_and_its_own_row() {
        let s = touge(
            377,
            &[6212, 6213, 6214, 6215],
            &[
                (377, 10_374),
                (6214, 35_496),
                (6213, 34_996),
                (6215, 29_708),
                (6212, 16_642),
            ],
        );
        assert_eq!(s.rank(), Some((5, 5)));
        assert_eq!(
            s.holders(),
            [
                Some((6214, 35_496)),
                Some((6213, 34_996)),
                Some((377, 10_374))
            ]
        );
        // One opponent: both rows, a last human included (Outlaw story
        // touge 002: s4 291, s5 6025).
        let duel = touge(291, &[6025], &[(291, 0), (6025, 59_832)]);
        assert_eq!(duel.holders(), [Some((6025, 59_832)), Some((291, 0)), None]);
        // A contest's standings stay the top three.
        let mut contest = Standings::new(&[6212, 6213, 6214, 6215]).unwrap();
        for (racer, score) in [
            (377, 10_374),
            (6214, 35_496),
            (6213, 34_996),
            (6215, 29_708),
        ] {
            contest.notify(racer, score).unwrap();
        }
        assert_eq!(contest.holders()[2], Some((6215, 29_708)));
    }

    #[test]
    fn fewer_racers_leave_slots_empty_until_someone_fills_them() {
        let mut s = Standings::new(&[8064]).unwrap();
        assert_eq!(s.holders(), [Some((8064, 0)), None, None]);
        assert_eq!(s.notify(362, 0).unwrap(), vec![(1, 362, 0)]);
        assert_eq!(s.notify(362, 5).unwrap(), vec![(0, 362, 5), (1, 8064, 0)]);
        assert_eq!(s.holders()[2], None);
    }

    #[test]
    fn slot_seeding_names_the_holders_in_selector_order() {
        use nfs_world::replication::entity::{
            Body, Initial, Rpc,
            creation::{Asset, Creation, Prefix},
        };
        let rpc = |selector| Rpc {
            selector,
            serial: Serial::new(1).unwrap(),
        };
        let slot = |selector| Initial::RpcOptionalReferenceI32 {
            rpc: rpc(selector),
            value: None,
        };
        let mut creation = Creation {
            prefix: Prefix {
                parent: None,
                blueprint: 1,
                sub_id: 1,
                owner: None,
                asset: Asset {
                    bundle: 1,
                    type_id: 1,
                    local_index: 0,
                },
            },
            body: Body {
                initial: Some(vec![
                    Initial::I32Property(Some(0)),
                    slot(4),
                    slot(5),
                    slot(6),
                    Initial::I32Property(Some(1)),
                ]),
                updates: vec![],
            },
        };
        seed_slots(&mut creation, [Some((7, 0)), Some((8, 0)), None]).unwrap();
        let values: Vec<_> = creation
            .body
            .initial
            .as_ref()
            .unwrap()
            .iter()
            .filter_map(|f| match f {
                Initial::RpcOptionalReferenceI32 { value, .. } => Some(*value),
                _ => None,
            })
            .collect();
        assert_eq!(values, vec![Some((7, 0)), Some((8, 0)), None]);
        // A slot outside s4..s6 is not a standings slot.
        creation.body.initial.as_mut().unwrap()[1] = slot(9);
        assert!(seed_slots(&mut creation, [None; SLOTS]).is_err());
    }
}
