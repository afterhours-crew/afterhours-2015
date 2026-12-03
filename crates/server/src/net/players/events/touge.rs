// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Touge (`tougegamemode`): a racer that crosses the line enters the
//! holding state; the first entry starts the holding timer, and when it runs
//! out everyone is placed by drift score and the results follow, whether or
//! not the human crossed (official touge runs, grounding 2026-12-03:
//! outlaw-medium touge 002, MRO runs 1-6, Amy touge 010, the Outlaw story
//! touge 002 and the three drift-prestige runs where AI cross first).
//!
//! The score logic (`tougescorelogic`) is the installed program: the host
//! imports the opponents' banks and every racer's road position into it, and
//! its SortAndRank, Math and curve nodes publish the rank (field 8), count
//! (9), window (13..15) and road multiplier 1 + 0.2 x position (18). The
//! standings slots (10..12) are hand-modelled (`drift::Standings::touge`).
//!
//! Not modelled (recorded):
//! - Opponent score scaling towards the target curve: the scaling prefab's
//!   linked curves (`tougescorechannel` 668429175 target, 3300020495 gap) are
//!   bound, but the per-event ProgressionTarget (-1523812658) is not found in
//!   the scene, and the official host's per-tick AI score is not traced. The
//!   opponents run the same score logic on their own cars, as a contest's.
//! - The road position (635200989) is taken to be the remaining route
//!   distance in millimetres (inferred from the decodes, not traced); the
//!   player set (1425239207) is taken to be the humans (inferred).
//! - The holding timer's 5.0 s is read from the prefab by hand, not resolved
//!   at preparation; the holding event (entity 8, event 2) is the observed
//!   pair, its authored connection is not traced.
//! - The last human's slots (ranks 1 and 2 beside its own row) are observed;
//!   the native cause is not traced.
//! - The score logic's creation sends fields 8, 9, 13..15 and 18 absent;
//!   the session's first imports publish them (official creation: 1, N, 1,
//!   2, 3 and 1.2).
//! - A human crossing after an AI but before the timer enters the holding
//!   state like the AI did (not observed). A held racer keeps its route goals
//!   until the timer (the official AI goals in holding are not decoded).
//! - The results frame creates the new restart and leave logics (MRO run 6
//!   created them one frame later). A Restart inside a touge is not observed;
//!   the generic event restart applies.
//! - The calls' 5-bit tails (10010 on the first AI after the human, 11111 on
//!   s35 m1, s14 m1 and s7 m1) are sent as zeros, as for every family.
//! - The DNF calls follow the deletion frame by one frame (officially the
//!   same frame, MRO runs 4 and 5).
//! - With crash recovery owning the human at the timer, the outro calls go
//!   out while its presentation waits for the recovery.
use super::*;

/// The holding timer: `tougeholdinggamemodestateprefab` feeds its shared
/// timer prefab from a FloatEntityData whose DefaultValue is 5.0 (content,
/// read from the installed prefab by hand, not resolved at preparation).
/// Official holding creation to results creation: 4.999-5.099 s where both
/// are decoded (touge 002 265.002 -> 270.001 s; MRO run 1 241.845 ->
/// 246.944 s; run 3 1308.854 -> 1313.855 s; run 6 1779.160 -> 1784.160 s).
pub(super) const HOLD_MS: u64 = 5_000;
/// The game mode's logic event at every holding entry: event 2 on entity 8
/// of the game mode, in the entry frame after the participant's Waypoints m1
/// and Holding m0 (observed in every decoded entry, the human's and the
/// AI's: MRO runs 1, 3 and 6, Amy touge 010, outlaw touge 002, the Outlaw
/// story touge 002 and the drift-prestige runs). The authored connection is
/// not traced; the values are the observed ones.
const HOLD_EVENT: u32 = 2;
const HOLD_ENTITY: u32 = 8;

/// A touge's holding state.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Holding {
    /// When the timer runs out (world ms), from the first entry.
    pub due_ms: u64,
    /// Racers in the holding state with their score at the entry, in entry
    /// order.
    pub entered: Vec<(u16, i32)>,
    /// The AI finishes the outro frame defers to `Step::Finished` when the
    /// human never crossed (drift-prestige run 1: the human's Waypoints m1
    /// in the results' creation frame at 1803.444 s, its outro m0 and every
    /// AI's calls two frames later at 1803.636 s): (racer, position).
    pub deferred: Option<Vec<(u16, u16)>>,
}

impl Holding {
    pub(super) fn held(&self, racer: u16) -> bool {
        self.entered.iter().any(|(p, _)| *p == racer)
    }
    fn score(&self, racer: u16) -> Option<i32> {
        self.entered
            .iter()
            .find(|(p, _)| *p == racer)
            .map(|(_, s)| *s)
    }
}

impl PlayerListener {
    /// A racer crossed the touge's line: it leaves Waypoints and enters the
    /// holding state, and the game mode fires its holding event (official
    /// MRO run 1 at 241.845 s: s21 m1, s84 m0, logic event [2] on entity 8,
    /// in one frame). The human's entry also creates the holding logic and
    /// deletes its restart, leave, driving-style and score logics in that
    /// frame (MRO runs 1, 3 and 6; outlaw touge 002 at 265.002 s). The
    /// racer's score is frozen at the entry. The first entry starts the timer.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn event_touge_hold(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        racer: u16,
        now_ms: u64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let score = if racer == participant {
            self.event_drift_score(content, participant).unwrap_or(0)
        } else {
            self.event_drift_opponent_scores(content, participant)
                .get(&racer)
                .copied()
                .unwrap_or(0)
        };
        let race = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .ok_or(replication::Error::Shape)?;
        let holding = race.holding.get_or_insert_with(|| Holding {
            due_ms: now_ms.saturating_add(HOLD_MS),
            ..Holding::default()
        });
        if holding.held(racer) {
            return Ok(());
        }
        holding.entered.push((racer, score));
        let game_mode = race.game_mode;
        if racer == participant {
            race.deadline = None;
            let layout = content.logic(Owner::GameMode, names::TOUGE_HOLDING, 0)?;
            let creation =
                content.game_mode_logic(layout, players.objects(), participant, game_mode, None)?;
            let record = players
                .spawn_entities(vec![creation], content.creation_content())?
                .remove(0);
            race.logics.insert(Logic::Holding, record.id);
            out.records.push(record);
            // Final standings reach the score logic before its deletion, as a
            // contest's do at its timer (`finish::order_final_standings`).
            out.finished_scores
                .extend(race.logics.get(&Logic::Score).copied());
            let mut gone = Vec::new();
            for logic in [
                Logic::Restart,
                Logic::Leave,
                Logic::DrivingStyle,
                Logic::Score,
            ] {
                gone.extend(race.logics.remove(&logic));
            }
            players.remove_entities(&gone)?;
            out.deleted.extend(gone);
        } else if let Some(grid) = race.ai.as_mut() {
            grid.deadlines.remove(&racer);
        }
        let world = players.objects();
        let p = Some(racer);
        out.rpcs.extend([
            HostRpc::GameMode(content.state_call(
                world,
                game_mode,
                Gm::Waypoints,
                1,
                p,
                Arguments::None,
            )?),
            HostRpc::GameMode(content.state_call(
                world,
                game_mode,
                Gm::Holding,
                0,
                p,
                Arguments::None,
            )?),
            HostRpc::Event(nfs_world::logic::Fire {
                events: nfs_world::logic::Events::one(HOLD_EVENT),
                player: None,
                target: nfs_world::logic::EntityRef {
                    ghost: game_mode,
                    entity: HOLD_ENTITY,
                },
            }),
        ]);
        tracing::info!(
            participant,
            racer,
            score,
            due_ms = race.holding.as_ref().map(|h| h.due_ms),
            "owned touge racer entered the holding state"
        );
        Ok(())
    }

    /// The holding timer ran out: everyone is placed by score (a racer in
    /// the holding state with its entry score, the others with their score
    /// now; `driftcontesteventresultanalysislogic` SortAndRank descending
    /// without a tie breaker, as the contest), the results replace the
    /// holding logic and every racer moves to the outro. With the human in
    /// the holding state, every call goes in the results' frame: each AI in
    /// spawn order (Waypoints m1 or Holding m1, then the outro's m0), then the
    /// human's Holding m1 and outro m0 (MRO runs 1, 3 and 6, Amy touge 010,
    /// outlaw touge 002). Without it the human leaves Waypoints in that frame
    /// and the outro calls follow two frames later (drift-prestige run 1).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn event_touge_end(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        now_ms: u64,
        out: &mut Out,
        completions: &mut Vec<AwardRequest>,
    ) -> Result<(), replication::Error> {
        let live_human = self.event_drift_score(content, participant).unwrap_or(0);
        let mut opponents = self.event_drift_opponent_scores(content, participant);
        let race = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .ok_or(replication::Error::Shape)?;
        let holding = race.holding.as_ref().ok_or(replication::Error::Shape)?;
        let crossed = holding.held(participant);
        let human = holding.score(participant).unwrap_or(live_human);
        for (racer, score) in &holding.entered {
            if *racer != participant {
                opponents.insert(*racer, *score);
            }
        }
        let members: Vec<u16> = race
            .ai
            .iter()
            .flat_map(|g| g.racers.members.iter().map(|m| m.ids.participant))
            .collect();
        let roster: Vec<u16> = match race.progress.as_ref() {
            Some(progress) => progress.participants().iter().map(|p| p.id).collect(),
            None => std::iter::once(participant)
                .chain(members.iter().copied())
                .collect(),
        };
        let ranking = drift::contest_ranking(participant, human, &roster, &opponents)?;
        let start = race.start.ok_or(replication::Error::Shape)?;
        // Every racer still on the route leaves it and the pacing group.
        for &(_, is_human, racer) in &ranking {
            if !is_human && let Some(progress) = race.progress.as_mut() {
                progress.withdraw(racer);
            }
            if let Some(route) = race.route.as_mut() {
                ai::append(out, route.withdraw_or_clear(players, racer)?);
            }
        }
        let p = Some(participant);
        if !crossed {
            out.rpcs.push(HostRpc::GameMode(content.state_call(
                players.objects(),
                race.game_mode,
                Gm::Waypoints,
                1,
                p,
                Arguments::None,
            )?));
        }
        // The AI's places, in spawn order.
        let places: Vec<(u16, u16)> = members
            .iter()
            .map(|&racer| {
                let rank = ranking
                    .iter()
                    .position(|r| r.2 == racer)
                    .ok_or(replication::Error::Shape)?;
                Ok((
                    racer,
                    u16::try_from(rank + 1).map_err(|_| replication::Error::Bound)?,
                ))
            })
            .collect::<Result<_, replication::Error>>()?;
        let position = ranking
            .iter()
            .position(|r| r.1)
            .ok_or(replication::Error::Shape)?
            + 1;
        let now = now_ms as f64 / 1000.;
        let race_s = (now - start).max(0.);
        tracing::info!(
            participant,
            human,
            crossed,
            ?opponents,
            position,
            "owned touge holding timer ended"
        );
        let finish = Finish {
            race_ms: (race_s * 1000.).round() as i32,
            position: i32::try_from(position).map_err(|_| replication::Error::Bound)?,
            participants: members.len() + 1,
            score: Some(human),
        };
        if crossed {
            self.event_human_finished(
                content,
                players,
                state,
                participant,
                finish,
                now_ms,
                out,
                completions,
            )?;
            let race = state
                .entries
                .get_mut(&participant)
                .and_then(|e| e.race.as_mut())
                .ok_or(replication::Error::Shape)?;
            for (racer, place) in places {
                self.event_ai_finish(content, players, race, racer, place, now_ms, out)?;
            }
            self.event_touge_human_outro(content, players, race, participant, true, out)?;
        } else {
            let race = state
                .entries
                .get_mut(&participant)
                .and_then(|e| e.race.as_mut())
                .ok_or(replication::Error::Shape)?;
            if let Some(holding) = race.holding.as_mut() {
                holding.deferred = Some(places);
            }
            self.event_human_finished(
                content,
                players,
                state,
                participant,
                finish,
                now_ms,
                out,
                completions,
            )?;
        }
        Ok(())
    }

    /// The human's move from the holding state (or Waypoints, already left)
    /// to the outro.
    pub(super) fn event_touge_human_outro(
        &self,
        content: &event_logic::Content,
        players: &Players,
        race: &Race,
        participant: u16,
        crossed: bool,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let p = Some(participant);
        if crossed {
            out.rpcs.push(HostRpc::GameMode(content.state_call(
                players.objects(),
                race.game_mode,
                Gm::Holding,
                1,
                p,
                Arguments::None,
            )?));
        }
        out.rpcs.push(HostRpc::GameMode(content.field_call(
            players.objects(),
            race.game_mode,
            content.spawner(names::OUTRO_SEQUENCE)?,
            0,
            p,
        )?));
        Ok(())
    }

    /// The deferred outro calls of a human who never crossed: its outro m0,
    /// then every AI's calls in spawn order (drift-prestige run 1 at
    /// 1803.636 s).
    pub(super) fn event_touge_deferred(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        race: &mut Race,
        participant: u16,
        now_ms: u64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let Some(places) = race.holding.as_mut().and_then(|h| h.deferred.take()) else {
            return Ok(());
        };
        self.event_touge_human_outro(content, players, race, participant, false, out)?;
        for (racer, place) in places {
            self.event_ai_finish(content, players, race, racer, place, now_ms, out)?;
        }
        Ok(())
    }
}

impl PlayerListener {
    /// A racing touge's road order for its score logics: each active
    /// racer's remaining route distance in millimetres (`Grid::remaining`).
    pub(in crate::net::players) fn event_touge_remaining(
        &self,
        participant: u16,
    ) -> Option<&BTreeMap<u16, i32>> {
        let race = self.event_state.entries.get(&participant)?.race.as_ref()?;
        if !matches!(race.phase, Phase::Racing) || race.finish.is_some() {
            return None;
        }
        let catalog = self.events.as_deref()?;
        if !catalog.get(race.event_id)?.family().holds_at_line() {
            return None;
        }
        race.ai.as_ref().map(|grid| &grid.remaining)
    }
}

/// The road-position property a touge score logic ranks (`tougescorelogic`
/// SortAndRank #46 over `tougescorechannel` 635200989): the program's one
/// participant rank whose property is not the banked drift score. None for
/// a logic without one.
pub(in crate::net::players) fn road_property(
    program: &nfs_world::scoring::program::Program,
    bank: &nfs_world::scoring::participant_properties::Property,
) -> Option<nfs_world::scoring::participant_properties::Property> {
    let mut found = program.nodes.iter().filter_map(|n| match &n.behavior {
        nfs_world::scoring::program::Behavior::ParticipantRank { property, .. }
            if property != bank =>
        {
            Some(property.clone())
        }
        _ => None,
    });
    let property = found.next()?;
    found.all(|p| p == property).then_some(property)
}

/// The participant values a touge score session lacks: the other racers'
/// banked scores (`own` excluded; its own bank is the session's) and every
/// racer's road position, each only when it differs from the session's
/// store. Grouped by participant in participant order.
pub(in crate::net::players) fn touge_imports(
    session: &nfs_world::scoring::interpreter::Session,
    own: u16,
    bank: &nfs_world::scoring::participant_properties::Property,
    road: Option<&nfs_world::scoring::participant_properties::Property>,
    banks: &BTreeMap<u16, i32>,
    remaining: &BTreeMap<u16, i32>,
) -> Vec<(
    u16,
    Vec<(
        nfs_world::scoring::participant_properties::Property,
        nfs_world::scoring::value::Value,
    )>,
)> {
    use nfs_world::scoring::value::Value;
    let mut out: BTreeMap<u16, Vec<_>> = BTreeMap::new();
    for (&racer, &value) in banks {
        if racer != own && session.participant_property(u64::from(racer), bank) != Some(value) {
            out.entry(racer)
                .or_default()
                .push((bank.clone(), Value::Integer(value)));
        }
    }
    if let Some(road) = road {
        for (&racer, &value) in remaining {
            if session.participant_property(u64::from(racer), road) != Some(value) {
                out.entry(racer)
                    .or_default()
                    .push((road.clone(), Value::Integer(value)));
            }
        }
    }
    out.into_iter().collect()
}
