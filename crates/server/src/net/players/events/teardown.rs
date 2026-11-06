// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! An event's AI racers after the human leaves its game mode.
//!
//! Official decodes (E1026 Amy race 1, families world-9 circuit 005, a sprint
//! of spike-easy, time trial 027 with one AI; findings lane 2026-11-03):
//! - the racers outlive the game mode. Each runs the outro wander sequence,
//!   whose stop is the installed `wanderoutro` server Delay of 30.0 s: a racer
//!   finished before the human left keeps the outro of its own finish (Amy
//!   participant 638: finish 267.993 s, actor deleted 298.093 s), the others
//!   get theirs after the departure (Amy: 1.9-5.7 s after the mode's deletion
//!   at 269.994 s, actors deleted 30.0-30.1 s later). The start of the
//!   unfinished racers' outro is taken at the departure here; the official
//!   stagger, and the 17-68 s seen in the circuit, are not traced;
//! - the cars leave the world when out of view during that time (car culls
//!   9-32 s after the finish, at about 430-450 m horizontal from the parked
//!   player in the circuit decode; the roaming retention of E965 is 400 m);
//! - the checkpoint disables of the event's route go out in the frames that
//!   delete the racers' participants, after the last racer's actor (Amy
//!   305.796-305.991 s, circuit 440.986-441.083 s, spike 1298.637-1298.735 s,
//!   time trial 624.946 s), never at the departure.
//!
//! Here an unfinished racer enters the outro at the departure, a finished one
//! keeps its own, each joins the roaming population when its outro ends (the
//! native roaming manager's imported racers, E965), and the checkpoint disables
//! wait until none of the event's racers is left in the world. A later
//! enable of the same checkpoints sends the pending disables first, so every
//! enable keeps exactly one disable before the next.
use super::*;
use crate::event_ai::Racers;

/// Left events whose racers are still in the world, at most.
pub(super) const MAX_TEARDOWNS: usize = MAX_ENTRIES;

/// One left event whose racers are still in the world.
#[derive(Clone, Debug)]
pub(super) struct Teardown {
    pub(super) event_id: u32,
    /// Racers still in their outro, not yet in the roaming population.
    pub(super) racers: Racers,
    /// Each outro racer's due time (world ms).
    pub(super) outros: BTreeMap<u16, u64>,
    /// The event's racer participants at the departure.
    pub(super) participants: Vec<u16>,
    /// The route's checkpoints, and their disables still to send.
    pub(super) checkpoints: Vec<(u32, usize)>,
    pub(super) disables: Vec<HostRpc>,
}

impl State {
    pub(super) fn teardown_members(&self) -> impl Iterator<Item = &crate::event_ai::Member> + '_ {
        self.teardowns.iter().flat_map(|t| &t.racers.members)
    }
    /// Send the pending disables of every left event that shares one of
    /// `checkpoints`, before they are enabled again (a restart, or another
    /// event on the same route).
    pub(super) fn flush_teardown_disables(&mut self, checkpoints: &[(u32, usize)], out: &mut Out) {
        for teardown in &mut self.teardowns {
            if teardown.checkpoints.iter().any(|c| checkpoints.contains(c)) {
                out.rpcs.append(&mut teardown.disables);
            }
        }
    }
}

impl PlayerListener {
    /// The human left the game mode: its racers' outros continue past the
    /// mode. Unfinished racers get the outro goals now. Returns the racers
    /// still in their outros with their due times, and every racer
    /// participant of the race (released earlier or not); None without a grid.
    #[allow(clippy::type_complexity)]
    pub(super) fn event_ai_depart(
        &self,
        content: &event_logic::Content,
        players: &mut Players,
        race: &mut Race,
        now_ms: u64,
        out: &mut Out,
    ) -> Result<Option<(Racers, BTreeMap<u16, u64>, Vec<u16>)>, replication::Error> {
        // The route goes first, with or without opponents; after a finish or
        // an exit it is already released and this is inert.
        if let Some(mut route) = race.route.take() {
            ai::append(out, route.clear(players)?);
        }
        let Some(grid) = &mut race.ai else {
            return Ok(None);
        };
        let mut outros = std::mem::take(&mut grid.outros);
        if !grid.racers.members.is_empty() {
            let timeout = content
                .sequence(names::OUTRO_SEQUENCE)?
                .wander
                .ok_or(replication::Error::Shape)?
                .timeout;
            let due = now_ms.saturating_add((f64::from(timeout) * 1000.) as u64);
            for member in &grid.racers.members {
                if outros.contains_key(&member.ids.participant) {
                    continue;
                }
                ai::append(
                    out,
                    players.replace_ai_goals(
                        HOST_SELECTOR as u8,
                        self.persona,
                        member.selection.car_key,
                        ai::goals(content.outro_goals()?)?,
                        None,
                    )?,
                );
                outros.insert(member.ids.participant, due);
            }
        }
        grid.deadlines.clear();
        let racers = grid.racers.clone();
        grid.racers.members.clear();
        Ok(Some((racers, outros, grid.all.clone())))
    }

    /// Keep a left event's racers and checkpoint disables until the racers
    /// are gone; the oldest left event gives way when the list is full.
    pub(super) fn event_teardown_begin(
        &self,
        players: &mut Players,
        state: &mut State,
        teardown: Teardown,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        if state.teardowns.len() >= MAX_TEARDOWNS {
            let mut oldest = state.teardowns.remove(0);
            self.event_teardown_end(players, &mut oldest, out)?;
        }
        tracing::info!(
            event_id = teardown.event_id,
            racers = ?teardown.participants,
            outros = teardown.outros.len(),
            "owned event left; racers finish their outros before the checkpoints disable"
        );
        state.teardowns.push(teardown);
        Ok(())
    }

    /// Release every remaining racer to the roaming population and send the
    /// disables now (a full list, or an event fault).
    pub(super) fn event_teardown_end(
        &self,
        players: &mut Players,
        teardown: &mut Teardown,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        while !teardown.racers.members.is_empty() {
            self.event_ai_adopt(players, &mut teardown.racers, 0, out)?;
        }
        teardown.outros.clear();
        out.rpcs.append(&mut teardown.disables);
        Ok(())
    }

    /// Release racers whose outro ended, and finish each left event whose
    /// racers have all left the world.
    pub(super) fn advance_teardowns(
        &self,
        players: &mut Players,
        state: &mut State,
        now_ms: u64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        let mut teardowns = std::mem::take(&mut state.teardowns);
        for teardown in &mut teardowns {
            let due: Vec<u16> = teardown
                .outros
                .iter()
                .filter(|(_, at)| **at <= now_ms)
                .map(|(&p, _)| p)
                .collect();
            for participant in due {
                teardown.outros.remove(&participant);
                if let Some(index) = teardown
                    .racers
                    .members
                    .iter()
                    .position(|m| m.ids.participant == participant)
                {
                    self.event_ai_adopt(players, &mut teardown.racers, index, out)?;
                }
            }
        }
        for mut teardown in teardowns {
            let left = teardown.outros.is_empty()
                && teardown.racers.members.is_empty()
                && teardown
                    .participants
                    .iter()
                    .all(|&p| players.objects().get(p).is_none());
            if left {
                tracing::info!(
                    event_id = teardown.event_id,
                    disables = teardown.disables.len(),
                    "owned event racers gone; checkpoints disabled"
                );
                out.rpcs.append(&mut teardown.disables);
            } else {
                state.teardowns.push(teardown);
            }
        }
        Ok(())
    }
}
