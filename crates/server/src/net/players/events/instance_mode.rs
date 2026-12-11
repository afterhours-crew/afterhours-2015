// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The life of an event's pursuit instance game mode (#409, lane inst;
//! proposal `specs/proposals/event-pursuit-instance-game-mode.md`).
//!
//! The mode is the host's bookkeeping of where the racer is; the client
//! only mirrors its lists. TRACED in the client image (the host classes it
//! also holds): `ServerBlockIfInExternalGameModeStateEntity`'s update
//! 0x14466ac50 walks the state's participants (0x14465df50) and releases
//! one (0x14402c800) as soon as the linked external game mode no longer
//! holds it (0x144060220); `ServerBlockIfInPursuitGameModeStateEntity`'s
//! update 0x14466ad30 (walk 0x14465de10) releases a participant the pursuit
//! manager does not list as pursued (0x14462d720). The client classes
//! (vtables 0x14221a278, 0x14221a3d0) add nothing to the plain participant
//! list state. READ in the installed blueprint: the external state is the
//! entry state, its transition leads to the pursuit state, that one's to
//! the mode's end state.
//!
//! OBSERVED (mro-easy, time_trial_020_nar, mode 6773, world seconds):
//! created 2899.277, one host row after the time trial mode 6766;
//! 2900.077 the instance launcher's `m4` [scene, 6773] right before the
//! event launcher's `m4` [scene, 6766]; 3041.381, the first host row after
//! the client's leave of 6766 (3041.323): external state `m1` [6773, racer],
//! pursuit state `m0` [6773, racer], then root `m7` on 6766 (deleted
//! 3041.482); the racer's pursuit ends 3053.381 (its mode's root `m1`; the
//! mode is deleted 3053.580); 3054.381: pursuit state `m1`, end state `m0`,
//! root `m1`, root `m7` on 6773; the client's root `m0` [6773, racer]
//! 3054.426; 6773 deleted 3054.580.
//!
//! Not built (see the proposal): the mode's traffic list (serializer 14,
//! the cars of the instance's own TrafficManager) and its cops list
//! (serializer 6), and the five alignment bits the official host sets on
//! the external state's `m1` and the event root's `m7` (ours are zero).
use super::*;
use crate::event_logic::InstanceState;
use nfs_world::{game_mode::Call, replication::state::World};

/// From the last tick the racer's pursuit was live to its release from the
/// pursuit state. OBSERVED, one sample: the pursuit mode is deleted at
/// 3053.580 and the release is sent at 3054.381 (0.801 s; 1.000 s after the
/// pursuit's end row). What times it in the host is not traced.
pub(super) const PURSUIT_RELEASE_MS: u64 = 800;
/// How long an ended mode waits for the client's leave before the host
/// deletes it anyway. Local policy: the official client answered in 45 ms
/// and the mode went 154 ms later.
pub(super) const LEAVE_FALLBACK_MS: u64 = 2_000;
/// Instance modes one participant can hold at once (an ended one and the
/// next event's).
const MAX_INSTANCES: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Stage {
    /// The racer is in the external block state: the event's mode holds it.
    External,
    /// The racer is in the pursuit block state since `since_ms`; the last
    /// tick a pursuit of it was live. The state's update runs from the next
    /// event pass on: that pass follows the entries of the one that moved
    /// the racer here (`PlayerListener::event_barrier`), so the end calls
    /// can never overtake the calls that put the racer into the state.
    Pursuit {
        since_ms: u64,
        pursued_ms: Option<u64>,
    },
    /// The end calls went out; the mode waits for the client's leave.
    Ended { at_ms: u64 },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Instance {
    pub(super) mode: u16,
    pub(super) event_id: u32,
    /// The event game mode this one was launched beside.
    pub(super) event_mode: u16,
    pub(super) stage: Stage,
}

pub(super) type Instances = BTreeMap<u16, Vec<Instance>>;

impl State {
    /// The client's leave of one of its instance modes: `(participant, mode)`.
    pub(super) fn instance_leave(&self, body: BitSpan<'_>) -> Option<(u16, u16)> {
        let leave = Leave::decode(body).ok()??;
        self.instances
            .get(&leave.participant)?
            .iter()
            .any(|i| i.mode == leave.game_mode)
            .then_some((leave.participant, leave.game_mode))
    }
    #[cfg(test)]
    pub(super) fn instance_modes(&self, participant: u16) -> Vec<(u16, Stage)> {
        self.instances
            .get(&participant)
            .into_iter()
            .flatten()
            .map(|i| (i.mode, i.stage))
            .collect()
    }
}

/// Create the instance mode of the event `content` beside its mode
/// `event_mode`, in the pass's next frame. Nothing for an event without one.
pub(super) fn create(
    content: &event_logic::Content,
    players: &mut Players,
    instances: &mut Instances,
    participant: u16,
    event_mode: u16,
    now: f64,
    out: &mut Out,
) -> Result<(), replication::Error> {
    let Some(creation) = content.instance_mode_creation(players.objects(), participant, now)?
    else {
        return Ok(());
    };
    let list = instances.entry(participant).or_default();
    if list.len() >= MAX_INSTANCES {
        return Err(replication::Error::Bound);
    }
    let record = players
        .spawn_entities(vec![creation], content.creation_content())?
        .remove(0);
    tracing::info!(
        participant,
        event_mode,
        instance_mode = record.id,
        "event pursuit instance game mode created"
    );
    list.push(Instance {
        mode: record.id,
        event_id: content.record_id(),
        event_mode,
        stage: Stage::External,
    });
    out.next_frame_records.push(record);
    Ok(())
}

/// The instance launcher's call for the mode launched beside `event_mode`.
pub(super) fn launcher_call(
    content: &event_logic::Content,
    world: &World,
    instances: &Instances,
    participant: u16,
    event_mode: u16,
) -> Result<Option<Call>, replication::Error> {
    let Some(instance) = instances.get(&participant).and_then(|list| {
        list.iter()
            .find(|i| i.event_mode == event_mode && i.stage == Stage::External)
    }) else {
        return Ok(None);
    };
    if world.get(instance.mode).is_none() {
        return Ok(None);
    }
    Ok(Some(content.instance_launcher_call(world, instance.mode)?))
}

/// The racer left `event_mode`: it leaves the external block state for the
/// pursuit block state. The two calls, in the official order.
pub(super) fn released(
    content: &event_logic::Content,
    world: &World,
    instances: &mut Instances,
    participant: u16,
    event_mode: u16,
    now_ms: u64,
) -> Result<Vec<Call>, replication::Error> {
    let Some(instance) = instances.get_mut(&participant).and_then(|list| {
        list.iter_mut()
            .find(|i| i.event_mode == event_mode && i.stage == Stage::External)
    }) else {
        return Ok(Vec::new());
    };
    if world.get(instance.mode).is_none() {
        return Ok(Vec::new());
    }
    let calls = vec![
        content.instance_state_call(
            world,
            instance.mode,
            InstanceState::External,
            1,
            participant,
        )?,
        content.instance_state_call(
            world,
            instance.mode,
            InstanceState::Pursuit,
            0,
            participant,
        )?,
    ];
    instance.stage = Stage::Pursuit {
        since_ms: now_ms,
        pursued_ms: None,
    };
    Ok(calls)
}

/// The client left an ended instance mode: the mode is deleted.
pub(super) fn left(
    players: &mut Players,
    instances: &mut Instances,
    participant: u16,
    mode: u16,
    out: &mut Out,
) -> Result<(), replication::Error> {
    let Some(list) = instances.get_mut(&participant) else {
        return Ok(());
    };
    let Some(at) = list
        .iter()
        .position(|i| i.mode == mode && matches!(i.stage, Stage::Ended { .. }))
    else {
        return Ok(());
    };
    list.remove(at);
    remove(players, mode, out)?;
    tracing::info!(
        participant,
        instance_mode = mode,
        "event pursuit instance game mode left and deleted"
    );
    Ok(())
}

fn remove(players: &mut Players, mode: u16, out: &mut Out) -> Result<(), replication::Error> {
    if players.objects().get(mode).is_some() {
        players.remove_entities(&[mode])?;
        out.deleted.push(mode);
    }
    Ok(())
}

/// Delete every instance mode (a failed event state's teardown).
pub(super) fn clear(
    players: &mut Players,
    instances: &mut Instances,
    out: &mut Out,
) -> Result<(), replication::Error> {
    for instance in std::mem::take(instances).into_values().flatten() {
        remove(players, instance.mode, out)?;
    }
    Ok(())
}

impl PlayerListener {
    /// One tick of every instance mode: the host's two block-state updates
    /// and the ended modes' fallback. `held` names participants counted as
    /// pursued without a session (empty outside tests).
    pub(super) fn advance_instances(
        &self,
        catalog: &Catalog,
        players: &mut Players,
        instances: &mut Instances,
        held: &BTreeSet<u16>,
        now_ms: u64,
        out: &mut Out,
    ) -> Result<(), replication::Error> {
        for (&participant, list) in instances.iter_mut() {
            let pursued = self.pursuit.pursuing(participant) || held.contains(&participant);
            let mut kept = Vec::with_capacity(list.len());
            for mut instance in std::mem::take(list) {
                if advance(
                    catalog,
                    players,
                    participant,
                    pursued,
                    &mut instance,
                    now_ms,
                    out,
                )? {
                    kept.push(instance);
                }
            }
            *list = kept;
        }
        instances.retain(|_, list| !list.is_empty());
        Ok(())
    }
}

/// Whether the instance is kept.
fn advance(
    catalog: &Catalog,
    players: &mut Players,
    participant: u16,
    pursued: bool,
    instance: &mut Instance,
    now_ms: u64,
    out: &mut Out,
) -> Result<bool, replication::Error> {
    let mode = instance.mode;
    if players.objects().get(mode).is_none() {
        return Ok(false);
    }
    // Its racer or its event is gone: nothing can end it any more.
    let Some(content) = catalog
        .get(instance.event_id)
        .filter(|_| players.objects().get(participant).is_some())
    else {
        remove(players, mode, out)?;
        return Ok(false);
    };
    let world = players.objects();
    let state_call = |state: InstanceState, method: u32| {
        content
            .instance_state_call(world, mode, state, method, participant)
            .map(HostRpc::GameMode)
    };
    // The external state's update: the event's mode is gone on a path that
    // was not the client's leave (`released`).
    if instance.stage == Stage::External && world.get(instance.event_mode).is_none() {
        out.rpcs.push(state_call(InstanceState::External, 1)?);
        out.rpcs.push(state_call(InstanceState::Pursuit, 0)?);
        instance.stage = Stage::Pursuit {
            since_ms: now_ms,
            pursued_ms: None,
        };
    }
    if let Stage::Pursuit {
        since_ms,
        pursued_ms,
    } = &mut instance.stage
    {
        if pursued {
            *pursued_ms = Some(now_ms);
        } else if now_ms > *since_ms
            && pursued_ms.is_none_or(|at| now_ms >= at + PURSUIT_RELEASE_MS)
        {
            // The pursuit state's update releases the racer into the end
            // state; the mode ends.
            out.rpcs.push(state_call(InstanceState::Pursuit, 1)?);
            out.rpcs.push(state_call(InstanceState::End, 0)?);
            for method in [1, 7] {
                out.rpcs.push(HostRpc::GameMode(
                    content.instance_root_call(world, mode, method)?,
                ));
            }
            instance.stage = Stage::Ended { at_ms: now_ms };
            tracing::info!(
                participant,
                instance_mode = mode,
                "event pursuit instance game mode ended"
            );
            return Ok(true);
        }
    }
    if let Stage::Ended { at_ms } = instance.stage
        && now_ms >= at_ms + LEAVE_FALLBACK_MS
    {
        tracing::warn!(
            participant,
            instance_mode = mode,
            producer = "event pursuit instance",
            reason = "the client never left the ended instance game mode",
            "instance game mode deleted without the client's leave"
        );
        remove(players, mode, out)?;
        return Ok(false);
    }
    Ok(true)
}
