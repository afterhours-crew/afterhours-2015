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

/// The result tracking's live best-lap board (`timeattackresulttrackinglogic`
/// fields 8-10, the `participantscorelistlogic` sorter queries by index 1, 2
/// and 3). OBSERVED (official Amy Medium flow 9, tracking 6478): the
/// creation at row 75383 sets the query indices (fields 11-13) to 1, 2 and 3
/// and the tracking's own field 4 to 0, every slot empty; 14 host updates
/// then name a participant and its best lap ms on the slot's query (`[6478,
/// participant]`, selectors 4-6, method 0), each time a racer's completed
/// lap changes a slot's holder or value: the human's first-slot laps 30516,
/// 26929, 25976 and 24934, the final slots 24934, 29667 and 32732 of four
/// entrants. Where one lap changes two slots, the lower slot went first (row
/// 79373: slot 3 then slot 2; one sample). Equal laps keep the first holder
/// (the sorter is stable; no official tie).
/// The first slot's sorter-query selector on the tracking (official 6478
/// publishes components 8, 9 and 10 as selectors 4, 5 and 6).
pub(super) const FIRST_SLOT_SELECTOR: u16 = 4;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct LapBoard {
    sorter: nfs_world::scoring::rank_sorter::Sorter,
    slots: [Option<nfs_world::scoring::rank_query::Row>; drift::SLOTS],
}

impl Default for LapBoard {
    fn default() -> Self {
        Self {
            sorter: nfs_world::scoring::rank_sorter::Sorter::new(
                nfs_world::scoring::rank_sorter::Order::Ascending,
            ),
            slots: [None; drift::SLOTS],
        }
    }
}

impl LapBoard {
    /// A racer's best lap after a completed lap: the slots whose holder or
    /// value changed, as (slot, holder, lap ms), the lowest slot first.
    pub(super) fn notify(
        &mut self,
        racer: u16,
        best_ms: i32,
    ) -> Result<Vec<(usize, u16, i32)>, replication::Error> {
        let rows = self
            .sorter
            .notify(u64::from(racer), best_ms)
            .map_err(|_| replication::Error::Bound)?
            .to_vec();
        let mut changed = Vec::new();
        for (slot, current) in self.slots.iter_mut().enumerate() {
            let row = rows.get(slot).copied();
            if row != *current {
                *current = row;
                if let Some(row) = row {
                    let holder =
                        u16::try_from(row.participant).map_err(|_| replication::Error::Shape)?;
                    changed.push((slot, holder, row.value));
                }
            }
        }
        changed.reverse();
        Ok(changed)
    }
}

/// The result tracking's own HUD fields (`timeattackresulttrackinglogic`,
/// field order of the creation): the signed split at each checkpoint, the
/// local player's best lap and the first-lap flags.
pub(super) const SPLIT_FIELD: usize = 4;
pub(super) const BEST_LAP_FIELDS: [usize; 2] = [5, 14];
pub(super) const FIRST_LAP_FIELDS: [usize; 2] = [2, 6];
/// The split reference before a completed lap exists (OBSERVED: the first
/// lap's deltas are 2^31 ms less the elapsed time, e.g. 2147479522 at
/// 4,126 ms, flow 9 row 75616).
const NO_REFERENCE_MS: u32 = 1 << 31;

/// The local player's split clock on its result tracking (OBSERVED, official
/// Amy Medium flow 9 narrative and flow 18 ordinary `timeattack_014`, all 50
/// and 55 tracking state updates, `check_splits.py`): at every accepted
/// crossing of the player the tracking publishes, in the frame of that
/// crossing,
/// - field 4 = the elapsed time at that waypoint in the player's FASTEST
///   completed lap less the elapsed time now (2^31 ms before a completed
///   lap exists), with elapsed = truncate((crossing s - lap start s) *
///   1000) on the race clock the crossing carries (f32, as `Laps`);
/// - on a new fastest lap (strictly faster) the reference becomes this lap
///   BEFORE publishing, so that crossing's field 4 is 0, and fields 5 and 14
///   carry the lap ms;
/// - on the first completed lap fields 2 and 6 become 1.
///
/// Ruled out: the previous lap as reference (flow 18 lap 5 checkpoint 0
/// would give +1,697; the wire has -31). Only changed fields are sent.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Splits {
    started: f32,
    current: BTreeMap<u32, i32>,
    fastest: BTreeMap<u32, i32>,
    best_ms: Option<i32>,
}

impl Splits {
    /// The player's accepted crossing of waypoint `passed` at race time
    /// `seconds`; `completed` when it ends a lap. Returns the tracking
    /// fields to publish as (field, value), ascending.
    pub(super) fn crossed(
        &mut self,
        passed: u32,
        completed: bool,
        seconds: f32,
    ) -> Vec<(usize, i32)> {
        let elapsed = ((seconds - self.started) * 1000.) as i32;
        self.current.insert(passed, elapsed);
        let mut fields = Vec::new();
        if completed && self.best_ms.is_none_or(|best| elapsed < best) {
            if self.best_ms.is_none() {
                fields.extend(FIRST_LAP_FIELDS.map(|f| (f, 1)));
            }
            self.best_ms = Some(elapsed);
            self.fastest = self.current.clone();
            fields.extend(BEST_LAP_FIELDS.map(|f| (f, elapsed)));
        }
        let reference = self
            .fastest
            .get(&passed)
            .map_or(NO_REFERENCE_MS, |&ms| ms as u32);
        // Two's complement, as the wire's signed 32-bit field.
        fields.push((SPLIT_FIELD, reference.wrapping_sub(elapsed as u32) as i32));
        if completed {
            self.started = seconds;
            self.current.clear();
        }
        fields.sort_unstable();
        fields
    }
}

/// The record that sets the tracking's I32 `fields`, holding only the
/// fields whose value changes (None when none does).
pub(super) fn tracking_update(
    players: &mut Players,
    tracking: u16,
    fields: &[(usize, i32)],
) -> Result<Option<replication::Record>, replication::Error> {
    use nfs_world::replication::entity::{Initial, Update};
    let object = players
        .objects()
        .get(tracking)
        .ok_or(replication::Error::UnknownObject)?;
    let (
        replication::Initial::Entity {
            fields: current, ..
        },
        replication::Update::Entity { binding, .. },
    ) = (&object.initial, &object.current)
    else {
        return Err(replication::Error::TypeMismatch);
    };
    let mut update = vec![None; current.len()];
    let mut changed = false;
    for &(index, value) in fields {
        let Some(Initial::I32Property(now)) = current.get(index) else {
            return Err(replication::Error::TypeMismatch);
        };
        if *now != Some(value) {
            update[index] = Some(Update::I32Property(Some(value)));
            changed = true;
        }
    }
    if !changed {
        return Ok(None);
    }
    let binding = binding.clone();
    players.change(
        tracking,
        replication::Update::Entity {
            binding,
            fields: update,
        },
    )
}

/// The tracking creation's board values (official row 75383): the three
/// sorter-query indices 1, 2 and 3 (the `participantscorelistlogic`
/// SyncedInts, fields 11-13 in field order) and the tracking's own
/// unmirrored SyncedInt object 2 (field 4) at 0; its meaning is not traced.
pub(super) fn seed_tracking(
    creation: &mut nfs_world::replication::entity::creation::Creation,
    layout: &nfs_content::events::Layout,
) -> Result<(), replication::Error> {
    use nfs_world::replication::entity::Initial;
    const LIST: &str = "gameplay/scoring/participantscorelistlogic";
    let initial = creation
        .body
        .initial
        .as_mut()
        .ok_or(replication::Error::Shape)?;
    if initial.len() != layout.fields.len() {
        return Err(replication::Error::Shape);
    }
    let mut index = 0;
    for (value, field) in initial.iter_mut().zip(&layout.fields) {
        let int = field.class == "SyncedIntEntityData";
        let seeded = if int && field.asset == LIST {
            index += 1;
            index
        } else if int
            && field.asset == layout.blueprint
            && field.object == 2
            && field.mirrors.is_none()
        {
            0
        } else {
            continue;
        };
        let Initial::I32Property(slot) = value else {
            return Err(replication::Error::TypeMismatch);
        };
        *slot = Some(seeded);
    }
    if index != drift::SLOTS as i32 {
        return Err(replication::Error::Shape);
    }
    Ok(())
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

    // Proposal: specs/proposals/time-attack-wall-time-and-lap-board.md, TAK-HUD-001.
    #[test]
    fn build02_time_attack_splits_compare_with_the_fastest_lap_and_publish_new_bests() {
        let mut s = Splits::default();
        // Lap 1 (two waypoints): no reference yet (official 2147479522 at
        // 4,126 ms); its end is the first lap: flags, best, split 0.
        assert_eq!(s.crossed(0, false, 4.126_478_7), [(4, 2_147_479_522)]);
        assert_eq!(
            s.crossed(1, true, 30.),
            [(2, 1), (4, 0), (5, 30_000), (6, 1), (14, 30_000)]
        );
        // Lap 2, slower: split against lap 1, no best.
        assert_eq!(s.crossed(0, false, 34.), [(4, 126)]);
        assert_eq!(s.crossed(1, true, 61.), [(4, -1_000)]);
        // Lap 3, faster: the reference is replaced before publishing.
        assert_eq!(s.crossed(0, false, 64.), [(4, 1_126)]);
        assert_eq!(s.crossed(1, true, 89.), [(4, 0), (5, 28_000), (14, 28_000)]);
        // Lap 4, slower than lap 3 but faster than lap 2: compared with the
        // fastest lap (3), not the previous one; an equal lap is no best.
        assert_eq!(s.crossed(0, false, 92.), [(4, 0)]);
        assert_eq!(s.crossed(1, true, 117.), [(4, 0)]);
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
