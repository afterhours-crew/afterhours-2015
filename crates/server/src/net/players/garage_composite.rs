// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The main-story garage composite video (installed build01's
//! `compositevideomission`, the only completer of `BuildFMV02`; E1288
//! story-save 5.7.4, research round 4 build01 composite).
//!
//! - Gate: the mission's `Enabled` is build01 `syncedand #6` of the FMV
//!   invitation's READ and `BuildFMV02` active (content links observed; the
//!   two input fields are not name-resolved, so the reading is inferred).
//! - Trigger: the participant's BeginGarageState Enter while enabled, on
//!   every such entry (no once-only latch; `nfs_world::participants`).
//! - Hold: after the garage waiting sequence the load enters Composite State
//!   and holds it for the composite sequence, the prologue final composite's
//!   shape (career intro instance: LoadingGarage leave and Composite enter
//!   1,135,226 ms, host stop 1,247,425, client ack 1,247,457, Composite leave
//!   1,247,625); the ordinary garage logic entry follows the Composite leave
//!   (progression activation 1,247,825 ms).
//! - Completion: the client EventSync on the main progression ghost (entity
//!   64, event 21758796) completes `BuildFMV02` only while this composite's
//!   `Active` exists and its native sequence completed. Official content
//!   needs no played sequence: should the gate open inside a garage load,
//!   it would complete on that load's Composite leave. That edge has no
//!   sample and is not modeled (recorded coverage divergence); such a signal
//!   is refused with a WARN.
use super::prologue::finale::{self, Composites};
use super::*;
use crate::{messages::Manager, progression::Branch, prologue::composite};
use nfs_world::{
    participants::{HostRpc, Lifecycle, Outcome},
    sequences::Owner,
};

/// The composite mission's `Enabled`: the read of its chapter's out-driving
/// invitation (the one sender of the mission's objective) and that objective
/// active. `active` answers active-and-not-completed in committed state.
pub(super) fn enabled(
    content: &crate::messages::Content,
    objective: u64,
    active: impl Fn(u64) -> Option<bool>,
    read: impl Fn(Manager, u32) -> bool,
) -> Result<bool, replication::Error> {
    let mut senders = content
        .out_driving
        .iter()
        .filter(|s| s.objective == objective);
    let (Some(sender), None) = (senders.next(), senders.next()) else {
        return Err(replication::Error::Shape);
    };
    let manager = content
        .manager(sender.manager)
        .ok_or(replication::Error::Shape)?;
    let active = active(objective).ok_or(replication::Error::UnknownObject)?;
    Ok(active && read(manager, sender.hash))
}

/// The gate at the boot garage entry, from the committed state the main
/// progression was just restored from.
pub(super) fn enabled_at_boot(
    progression: &crate::progression::Content,
    loaded: &crate::persistent::Loaded,
    restored: &crate::progression::Restored,
) -> Result<bool, replication::Error> {
    let (Some(composite), Some(content)) = (&progression.garage_composite, &progression.messages)
    else {
        return Ok(false);
    };
    let rows = |manager: Manager| {
        nfs_services::messages::rows(loaded.tables(), manager.table())
            .map_err(|_| replication::Error::Shape)
    };
    let normal = rows(Manager::Normal)?;
    let underground = rows(Manager::Underground)?;
    let objectives = restored.branch(Branch::Main).objectives();
    enabled(
        content,
        composite.0.data.objective,
        |id| objectives.get(&id).map(|o| o.active && !o.completed),
        |manager, hash| match manager {
            Manager::Normal => normal.iter().any(|r| r.hash == hash && r.read),
            Manager::Underground => underground.iter().any(|r| r.hash == hash && r.read),
        },
    )
}

/// Start the selected composite of `owner`'s participant once its garage
/// waiting sequence completed: Composite State is entered and held, the
/// waiting sequence is deleted and the composite sequence created. `None`
/// when the load's entry inputs block it (as an ordinary entry blocks).
pub(super) fn start(
    content: &composite::Content,
    composites: &mut Composites,
    players: &mut Players,
    participants: &mut Lifecycle,
    sequences: &nfs_world::sequences::Sequences,
    owner: Owner,
    seconds: f64,
) -> Result<Option<(Section, Vec<HostRpc>)>, replication::Error> {
    let participant = owner.participant;
    if composites.get(&participant).is_some_and(|a| !a.finished()) {
        return Err(replication::Error::DuplicateObject);
    }
    // A finished composite of an earlier load is replaced.
    composites.remove(&participant);
    if composites.len() >= nfs_world::sequences::MAX_INSTANCES {
        return Err(replication::Error::Bound);
    }
    let (key, serializer) = content.data.sequence.state;
    let (scene, selector) = players
        .objects()
        .scene_endpoint(key, serializer)
        .ok_or(replication::Error::UnknownObject)?;
    let serial = crate::event_logic::call(
        players.objects(),
        scene,
        selector,
        0,
        Some(participant),
        nfs_world::game_mode::Arguments::None,
    )?
    .serial;
    let chain = match participants.garage_composite_ready(
        participant,
        nfs_world::participants::Endpoint {
            scene,
            selector,
            serial,
        },
    ) {
        Outcome::Advanced(chain) => chain,
        Outcome::Unsupported
            if participants.stage(participant)
                == Some(nfs_world::participants::Stage::EntryBlocked) =>
        {
            return Ok(None);
        }
        _ => return Err(replication::Error::Shape),
    };
    let waiting = sequences
        .ghost(participant)
        .ok_or(replication::Error::UnknownObject)?;
    players.remove_entities(&[waiting])?;
    let (active, record) = composite::Active::start(content, players, owner, seconds)?;
    composites.insert(participant, active);
    let mut sections = split_scenes(vec![record], nfs_world::application::OUTBOUND_FRAME_BITS)?;
    if sections.len() != 1 {
        return Err(replication::Error::Bound);
    }
    let mut section = sections.remove(0);
    section.deleted = vec![waiting];
    Ok(Some((
        section,
        chain.into_iter().map(HostRpc::Participant).collect(),
    )))
}

/// The composite sequence's native completion: leave Composite State, pass
/// the teleport into customization and create the ordinary garage logic
/// entry. Returns the records, deleted ghosts and calls, or `None` when the
/// input is not this composite's.
pub(super) type Completion = (Vec<replication::Record>, Vec<u16>, Vec<HostRpc>);
pub(super) fn input(
    composites: &mut Composites,
    players: &mut Players,
    participants: &mut Lifecycle,
    logic: Option<&crate::garage_logic::GarageLogic>,
    logic_ghosts: &mut BTreeMap<u16, BTreeMap<u16, u16>>,
    persona: u64,
    body: nfs_protocol::world::BitSpan<'_>,
) -> Result<Option<Completion>, replication::Error> {
    let Some((mut deleted, mut calls)) = finale::input_with(
        composites,
        players,
        participants,
        persona,
        body,
        Lifecycle::garage_composite_complete,
    )?
    else {
        return Ok(None);
    };
    let participant = calls.iter().find_map(|c| match c {
        HostRpc::Participant(n) => Some(n.participant),
        _ => None,
    });
    let mut records = Vec::new();
    if let (Some(logic), Some(participant)) = (logic, participant) {
        let out = logic.produce(
            crate::garage_logic::Which::Entry,
            players,
            participant,
            logic_ghosts.entry(participant).or_default(),
        )?;
        records = out.records;
        deleted.extend(out.deleted);
        calls.extend(out.events.into_iter().map(HostRpc::Event));
    }
    Ok(Some((records, deleted, calls)))
}

impl PlayerListener {
    /// Fallback stops of running composites and the durable completion of
    /// finished, acknowledged ones; a composite whose completion is queued
    /// (or refused) ends, so a later signal no longer finds it. A
    /// participant no longer owned drops its composite. Queue pressure
    /// defers the whole evaluation.
    pub(super) fn advance_garage_composites(
        &mut self,
        world_ms: u64,
    ) -> Result<(), replication::Error> {
        if self.garage_composites.is_empty() {
            return Ok(());
        }
        let Some(progression) = self.progression.clone() else {
            return Ok(());
        };
        let Some(content) = progression.garage_composite.clone() else {
            return Ok(());
        };
        let mut composites = self.garage_composites.clone();
        composites.retain(|&participant, active| {
            self.players.owns_participant(
                active.owner().connection,
                active.owner().persona,
                participant,
            )
        });
        let Some(seconds) = self.event_seconds(world_ms) else {
            self.garage_composites = composites;
            return Ok(());
        };
        let mut stops = Vec::new();
        for active in composites.values_mut() {
            if let Some(stop) = active.advance(&content.0, &self.players, seconds)? {
                stops.push(stop);
            }
        }
        if stops.len() > nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.outbound.rpcs.len())
        {
            return Ok(());
        }
        let mut pending = self.story_pending.clone();
        let mut done = Vec::new();
        for (&participant, active) in composites.iter_mut() {
            let Some(objective) = active.pending_completion() else {
                continue;
            };
            let loaded = self
                .persistent
                .as_deref()
                .ok_or(replication::Error::Unsupported)?;
            let restored = progression
                .catalog
                .restore(loaded, progression.settings)
                .map_err(|_| replication::Error::Shape)?;
            if !restored
                .branch(Branch::Main)
                .objectives()
                .get(&objective)
                .is_some_and(|s| s.active || s.completed)
            {
                tracing::warn!(
                    producer = "garage composite",
                    reason = "objective not active",
                    participant,
                    objective,
                    "garage composite completion refused"
                );
                done.push(participant);
                continue;
            }
            if pending.len() >= MAX_PENDING {
                return Ok(());
            }
            let owner = active.owner();
            let player_index = self
                .players
                .runtime_index(owner.connection, owner.persona, owner.participant)
                .ok_or(replication::Error::UnknownObject)?;
            tracing::info!(
                participant = owner.participant,
                objective,
                "garage composite completed; objective completion queued"
            );
            pending.push_back(crate::net::items::story::Request {
                participant: owner.participant,
                player_index: player_index.into(),
                progression: progression.clone(),
                action: crate::net::items::story::Action::Complete { objective },
            });
            done.push(participant);
        }
        for participant in done {
            composites.remove(&participant);
        }
        for stop in stops {
            tracing::info!(
                sequence = stop.sequence,
                "garage composite fallback timer elapsed; sequence stopped"
            );
            self.outbound.push_rpc(HostRpc::SequenceStop(stop));
        }
        self.garage_composites = composites;
        self.story_pending = pending;
        Ok(())
    }
}

/// Whether `message` is the composite's completion signal: the EventSync
/// identity on a root ghost of the composite's parent asset.
pub(super) fn is_completion(
    content: &composite::Content,
    players: &Players,
    message: &nfs_world::logic::Message,
) -> bool {
    let nfs_world::logic::Message::Reached { target, event, .. } = message else {
        return false;
    };
    let signal = content.data.completion;
    target.entity == signal.entity
        && *event == signal.event
        && content.is_parent(players, target.ghost)
}

#[cfg(test)]
mod tests;
