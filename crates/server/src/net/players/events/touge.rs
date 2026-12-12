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
//! The human's category totals are the ones its driving-style session banks
//! when it retires (the root disable closes the open drift chain into the
//! categories): after the holding entry when the human crossed, or, when an
//! AI crossed first and the timer runs out with the human on the course,
//! after the results, whose totals then come from a copy of the live session
//! retired at the timer. The results and awards built at the timer present
//! them either way (official results carry the categories and their sum
//! in [15] after the logics' deletion at the entry: MRO run 1 at 246.944 s
//! [9]..[13] 1,439, 1,561, 957, 3,641, 4,177 and [15] 26,275 = 11,775 +
//! 13,500 + the 1,000 award). That an unheld human's open chain is in them
//! is grounded by the fixed-decoder drift-prestige decode with rows
//! (lane-touge-r3), not by the [15] identity, which holds either way: in
//! pres-run1 the human's `eventdrivingstylescoringparticipantlogic` 459 last
//! replicates its categories at 1,802.437 s (field 120 18,854.359; fields
//! 119..123 map onto [13], [12], [10], [9], [11]), its chain ends at
//! 1,803.238 s with no category update and field 11 (mirrored at 83) at
//! 254.281, and the results at 1,803.444 s, which delete 459, present
//! [12] 19,108 = 18,854.359 + 254.281: the open chain, banked. The decode
//! has 8 results: 3 touges (1298 above, 2423, 4020) and 5 drift contests
//! (1428, 2983, 4613, 6241, 7679). In 7 of them the results' [12] less the
//! last replicated field 120 matches field 11 within 1 ([12] truncates):
//! field 11 at the chain's end where the chain ended before the results
//! (field 14 false: touges 1298 above and 2423 2,203.0 for 2,203.098;
//! contests 2983 5,066.1 for 5,066.198, 6241 256.1 for 256.163 and 7679
//! 894.3 for 895.123), and field 11 at the results where the chain was
//! still open then (field 14 true: touge 4020 490.0 for 490.122, contest
//! 4613 5,060.1 for 5,060.198). Field 3 does not match: at the results it
//! is 697.223 at 4613 and 150.396 at 4020, and its last value before the
//! chain ended is 1,201.185 at 2983, 257.079 at 2423 and 226.232 at 7679;
//! it coincides only at 6241 (256.163) and is 0.1 short at 1298 (254.18).
//! The eighth does not match: drift contest results 1428 (235.943 s, style
//! logic 781 deleted in that frame) present [12] 19,120, 1,978.461 over
//! field 120's 17,141.539 (last replicated at 228.533 s), against field 11
//! 1,344.283 (final at 235.336 s), 634.2 more. A new drift was building at
//! its finish (field 3 back up to 145.24 at 235.834 s, field 14 false,
//! field 11 unchanged by it), but that does not explain the extra: contest
//! 7679 has the same shape and matches (its chain ends at 1,532.737 s with
//! field 11 at 895.123, field 3 starts again at 1,533.037 s, 0.0 -> 0.595,
//! with field 14 false and field 11 unchanged, and the results at
//! 1,533.135 s present [12] 28,462 = floor(27,567.695 + 895.123), nothing
//! of the new drift). So 1428 is an unexplained exception, not modelled
//! (below). Field 11's meaning is observed from these values, not traced in
//! the client.
//!
//! Not modelled (recorded):
//! - Official drift contest results 1428 (drift-prestige) bank 634.2 more
//!   into [12] than the chain's field 11, and why is not known. A new drift
//!   was building at its finish (field 3 running, field 14 false, field 11
//!   not updated), but contest 7679 had that shape too (field 3 at 0.595,
//!   field 14 false) and banked exactly field 11, so the building drift is
//!   not shown to be the cause. One visible difference: in 1428 field 3
//!   only fell to 0.022 (235.136 s) and field 14 stayed true until
//!   235.336 s, while in 7679 field 3 reached 0.0 in the frame field 14
//!   went false; a minimum-drift threshold is another possibility. Neither
//!   is traced or checked, and no unit test or story case drives a finish
//!   like 1428's (the constructed slide in the tests is one chain, and
//!   `assert_chain_banks_field_11` checks only it). A lead, not traced: at
//!   234.735, 234.835 and 234.935 s field 11 grew by 4 x field 3's
//!   increments within rounding (+6.642 for +1.661, +9.542 for +2.385,
//!   +0.436 for +0.109), though not at 234.635 s (+228.718 for +9.872); and
//!   634.178 = 4 x 158.54, but what 158.54 would be is not established
//!   (not searched for in the decode).
//! - The holding trigger. This host enters the holding state in the frame of
//!   the racer's final route checkpoint; officially the entry follows the
//!   final Waypoints progress by 0.3-0.8 s (human: MRO run 1 241.343 ->
//!   241.845 s, run 3 1308.355 -> 1308.854, run 6 1778.762 -> 1779.160,
//!   Amy 2074.399 -> 2074.798, outlaw 264.703 -> 265.002; AI in pres-run1:
//!   1798.137 -> 1798.438, 1800.936 -> 1801.736), and in pres-run2 AI 1487
//!   passed all 19 waypoints 0.3 s before the timer without being held. The
//!   trigger is therefore not the last checkpoint and is not traced.
//! - The holding fire's place in the frame: this host sends it after the
//!   entry's Waypoints m1 and Holding m0 (MRO runs 1, 3 and 6); the outlaw
//!   touge 002 fires before them (265.002 s, s21 m1 at 265.101, s84 m0 at
//!   265.201), and pres-run1 has an entry without a fire (170 at 1801.937 s)
//!   and a fire without an entry (1801.437 s).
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
//! - The last human's slots (ranks 1 and 2 beside its own row) fit the
//!   end-of-race snapshots only (MRO runs 3, 4 and 5); mid-race MRO run 3
//!   shows the Math #12 window instead, and outlaw 106.799 s shows no row
//!   for the human. The native rule is not traced.
//! - The final slot update in the human's entry frame (MRO run 1 at
//!   241.845 s: s4 holder 377, word 186130) is not sent: the score logic is
//!   deleted in that frame before a standings refresh.
//! - The score logic's creation sends fields 8, 9, 13..15 and 18 absent;
//!   the session's first imports publish them (official creation: 1, N, 1,
//!   2, 3 and 1.2).
//! - A human crossing after an AI but before the timer enters the holding
//!   state like the AI did (not observed).
//! - Held racers' goals: the final crossing releases the racer's route goal
//!   and pacing entry (`route.crossed`) and nothing replaces them until the
//!   timer. Officially the human's entry deletes its GotoWaypointGoal and
//!   creates a WanderGoal (MRO run 1 241.943 s, run 3 1308.854, run 6
//!   1779.160, outlaw 265.002), and a held AI gets one too (pres-run2
//!   WanderGoals at 1957.542, 1958.238, 1958.839 and 1959.340 s beside the
//!   AI entries); this host creates none.
//! - The end order. Grounded: every unheld AI leaves before every held
//!   racer (pres-run1, pres-run2, pres-run3; with the human held, MRO runs
//!   1, 3, 6, the outlaw touge 002 and Amy touge 010: every AI, then the
//!   human). Not grounded: the held racers' order among themselves. This
//!   host sends them in reverse entry order, which fits pres-run2 (entries
//!   1485, 1488, 1486, 1483, exits 1483, 1486, 1488, 1485) but not pres-run1
//!   (entries 171 at 1798.438 s, 169 at 1799.837, 164 then 168 at 1801.736,
//!   170 at 1801.937, 166 at 1802.339; exits 166, 164, 168, then 170, 169,
//!   171: the same-frame pair keeps its entry order and 170 leaves after
//!   it; only taking the unmatched fire at 1801.437 s as 170's entry and
//!   keeping same-frame entries in their order would fit both); pres-run3
//!   holds one racer, and no run holds the human beside an AI. Also not
//!   grounded: the unheld AIs' order (spawn order here; it matches the
//!   score-logic seed order of MRO 1/3/6 and outlaw, not pres-run3's), and
//!   where an unheld human goes among them (first here, as pres-run1; second
//!   in pres-run2, fourth in pres-run3). Officially the calls spread over two
//!   or three frames when the human never crossed; this host sends all of
//!   them in the results' frame.
//! - A timed-out AI stays among the participants the places count (4th of
//!   5 with one timed out): the server's `rewards_for_finish` rule for every
//!   family, not a touge observation; its drift session goes with it, so it
//!   is placed at score 0 by the tie order.
//! - Game-mode calls the official host sends at the event's end: s5 m1, s43
//!   m0 and s0 m4 on the human about 0.9 s after the mode's end calls (s5
//!   m0, s0 m1): MRO runs 1 and 3-6 at 258.144, 1335.754, 1477.256,
//!   1609.558 and 1806.461 s, outlaw touge 002 at 291.400 s, Amy touge 010
//!   at 2102.299 s; at a leave s90 m0/m1, s5 m0, s0 m3, s5 m1, s43 m0 and s0
//!   m4 for every AI (MRO run 2 1015.151-1015.350 s); s22 m1 on a DNF (MRO
//!   runs 4 and 5). This host's finished touge sends none of s90, s43 m0,
//!   s0 m4, s5 m1 or s22 m1; their trigger is not traced.
//! - The results frame creates the new restart and leave logics (MRO run 6
//!   created them one frame later). A Restart inside a touge is not observed;
//!   the generic event restart applies.
//! - The calls' 5-bit tails (10010 on the first AI after the human, 11111 on
//!   s35 m1, s14 m1 and s7 m1) are sent as zeros, as for every family.
//! - When the official host banks an unheld human's open chain: no category
//!   update replicates it before the style logic's deletion with the
//!   results (pres-run1 1,803.238 -> 1,803.444 s), so the native moment is
//!   not traced; this host retires a copy at the timer with idle inputs. The
//!   amount banked is observed for a single chain (field 11 at the chain's
//!   end in 7 of 8 results, above; results 1428 bank more, unexplained);
//!   the native code that adds it is not traced.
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
/// of the game mode, sent in the entry frame after the participant's
/// Waypoints m1 and Holding m0 (MRO runs 1, 3 and 6; the outlaw touge 002
/// fires before them and pres-run1 has an entry without a fire, see the
/// module's not-modelled list). The authored connection is not traced; the
/// values are the observed ones.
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
    /// The human's driving-style logic at its holding entry. Its session
    /// retires on the next scoring pass, whose root disable banks the open
    /// chain; the results and awards at the timer present the totals that
    /// retire banked (`event_banked_properties`). None while the human is
    /// on the course: the results then bank a copy of the live session.
    pub style: Option<u16>,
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
    /// holding state, and the game mode fires its holding event (the entry
    /// frame's calls of MRO run 1 at 241.845 s: s21 m1, s84 m0, logic event
    /// [2] on entity 8). This host enters at the final route checkpoint;
    /// the official entry follows it by 0.3-0.8 s from a trigger that is not
    /// traced (module doc). The human's entry also creates the holding logic
    /// and deletes its restart, leave, driving-style and score logics in that
    /// frame (MRO runs 1, 3 and 6; outlaw touge 002 at 265.002 s); its
    /// driving-style logic is kept to find the totals its retire banks. The
    /// racer's score is frozen at the entry. The first entry starts the
    /// timer.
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
        if racer == participant {
            holding.style = race.logics.get(&Logic::DrivingStyle).copied();
        }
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
    /// holding logic and every racer moves to the outro in the results'
    /// frame: an unheld human first (Waypoints m1, outro m0), then each
    /// unheld AI in spawn order (Waypoints m1, outro m0), then the held
    /// racers (Holding m1, outro m0) in reverse entry order. With the human
    /// held this is the official order of MRO runs 1, 3 and 6, Amy touge 010
    /// and outlaw touge 002 (every AI, then the human); the drift-prestige
    /// runs ground the held racers' place after every unheld AI, not their
    /// order among themselves (module doc).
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
        // Held racers leave last; reverse entry order is this host's choice
        // (not grounded, module doc).
        let held: Vec<u16> = holding.entered.iter().rev().map(|(p, _)| *p).collect();
        let members: Vec<u16> = race
            .ai
            .iter()
            .flat_map(|g| g.racers.members.iter().map(|m| m.ids.participant))
            .collect();
        // The progress roster keeps finished, withdrawn and timed-out racers
        // (`rewards_for_finish`: departures must not reduce participants).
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
        // The racing AI's places: unheld in spawn order, then held in
        // reverse entry order.
        let place = |racer: u16| -> Result<(u16, u16), replication::Error> {
            let rank = ranking
                .iter()
                .position(|r| r.2 == racer)
                .ok_or(replication::Error::Shape)?;
            Ok((
                racer,
                u16::try_from(rank + 1).map_err(|_| replication::Error::Bound)?,
            ))
        };
        let unheld: Vec<(u16, u16)> = members
            .iter()
            .filter(|r| !held.contains(r))
            .map(|&r| place(r))
            .collect::<Result<_, _>>()?;
        // None stands for the human.
        let held_places: Vec<Option<(u16, u16)>> = held
            .iter()
            .filter(|&&r| r == participant || members.contains(&r))
            .map(|&r| {
                if r == participant {
                    Ok(None)
                } else {
                    place(r).map(Some)
                }
            })
            .collect::<Result<_, _>>()?;
        let position = ranking
            .iter()
            .position(|r| r.1)
            .ok_or(replication::Error::Shape)?
            + 1;
        tracing::info!(
            participant,
            human,
            crossed,
            ?opponents,
            position,
            "owned touge holding timer ended"
        );
        let finish = Finish {
            race_ms: race_ms_at(start, now_ms),
            position: i32::try_from(position).map_err(|_| replication::Error::Bound)?,
            participants: roster.len(),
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
        )?;
        let race = state
            .entries
            .get_mut(&participant)
            .and_then(|e| e.race.as_mut())
            .ok_or(replication::Error::Shape)?;
        if !crossed {
            self.event_touge_human_outro(content, players, race, participant, false, out)?;
        }
        for (racer, place) in unheld {
            self.event_ai_finish(content, players, race, racer, place, now_ms, out)?;
        }
        for entry in held_places {
            match entry {
                Some((racer, place)) => {
                    self.event_ai_finish(content, players, race, racer, place, now_ms, out)?;
                }
                None => {
                    self.event_touge_human_outro(content, players, race, participant, true, out)?;
                }
            }
        }
        Ok(())
    }

    /// The human's move from the holding state (`held`) or Waypoints to the
    /// outro.
    pub(super) fn event_touge_human_outro(
        &self,
        content: &event_logic::Content,
        players: &Players,
        race: &Race,
        participant: u16,
        held: bool,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let p = Some(participant);
        out.rpcs.push(HostRpc::GameMode(content.state_call(
            players.objects(),
            race.game_mode,
            if held { Gm::Holding } else { Gm::Waypoints },
            1,
            p,
            Arguments::None,
        )?));
        out.rpcs.push(HostRpc::GameMode(content.field_call(
            players.objects(),
            race.game_mode,
            content.spawner(names::OUTRO_SEQUENCE)?,
            0,
            p,
        )?));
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

/// A touge's race time when its holding timer ends at `now_ms` of the
/// world clock: the time since the race's start (seconds on that clock), in
/// ms, rounded to the nearest. Both are readings of a millisecond clock (the
/// start is one plus the countdown lead), so the difference is a whole
/// number of ms up to the doubles' rounding, which the rounding takes out:
/// the same race gives the same time at any clock reading.
pub(in crate::net::players) fn race_ms_at(start: f64, now_ms: u64) -> i32 {
    let now = now_ms as f64 / 1000.;
    ((now - start).max(0.) * 1000.).round() as i32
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
/// store. Grouped by the key each is imported under, in key order: the
/// session's own racer `own` under `own_key`, the key its session writes
/// its own properties under (the human's persona, `scoring_inputs`; an
/// opponent's participant id), the others under their participant id. The
/// score logic's drift core reads its own racer's road position under that
/// key (`driftscorerouteenforcinglogicprefab`); under the participant id
/// the human's chain never moved (#409 r37).
pub(in crate::net::players) fn touge_imports(
    session: &nfs_world::scoring::interpreter::Session,
    own: u16,
    own_key: u64,
    bank: &nfs_world::scoring::participant_properties::Property,
    road: Option<&nfs_world::scoring::participant_properties::Property>,
    banks: &BTreeMap<u16, i32>,
    remaining: &BTreeMap<u16, i32>,
) -> Vec<(
    u64,
    Vec<(
        nfs_world::scoring::participant_properties::Property,
        nfs_world::scoring::value::Value,
    )>,
)> {
    use nfs_world::scoring::value::Value;
    let key = |racer: u16| {
        if racer == own {
            own_key
        } else {
            u64::from(racer)
        }
    };
    let mut out: BTreeMap<u64, Vec<_>> = BTreeMap::new();
    for (&racer, &value) in banks {
        if racer != own && session.participant_property(key(racer), bank) != Some(value) {
            out.entry(key(racer))
                .or_default()
                .push((bank.clone(), Value::Integer(value)));
        }
    }
    if let Some(road) = road {
        for (&racer, &value) in remaining {
            if session.participant_property(key(racer), road) != Some(value) {
                out.entry(key(racer))
                    .or_default()
                    .push((road.clone(), Value::Integer(value)));
            }
        }
    }
    out.into_iter().collect()
}
