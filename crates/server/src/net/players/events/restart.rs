// This Source Code Form is subject to the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! In-world restart handshake. State calls use the live startup scene's
//! serializers; the destination and fade-in layout come from installed content.
use super::*;
use crate::net::players::outbound::Stamp;
use nfs_world::participants::{Call, Lifecycle, Notification};

#[derive(Clone, Copy, Debug)]
enum Phase {
    /// From the Restart choice until the client leaves the game mode: the
    /// relocation path is committed (input lock, loading screen), nothing of
    /// it is published yet. Bounded by `deadline` (`chosen_expired`).
    Chosen {
        deadline: u64,
    },
    Requested,
    /// Free roam left; the startup chain waits one frame for the exits.
    Left(u64),
    Leaving(u64),
    Sending(u64),
    Teleporting {
        deadline: u64,
    },
    Loading {
        deadline: u64,
    },
    Arriving {
        sequence: u16,
        deadline: u64,
    },
    /// The arrival completed: the published view holds no state, so the
    /// start areas come back (E994: events Enters after STARTUP c79 m1).
    Resuming(u64),
    /// The start areas' Enters are queued; free roam is entered once the
    /// session took them (E994: STARTUP c2 m0 after the events Enters, before
    /// the other families, 3/3).
    Entering,
}
#[derive(Clone, Debug)]
pub(super) struct Instance {
    /// Only a race restart owns an event and preserves its selected children.
    pub(super) event_id: Option<u32>,
    map_site: Option<nfs_content::events::discovery::Endpoint>,
    pub(super) car: u16,
    destination: nfs_content::events::restart::Destination,
    phase: Phase,
    bindings: Option<Bindings>,
    /// The relocation path is in the committed membership.
    committed: bool,
    /// A barrier after the output of the pass that entered `Requested` (the
    /// game mode's deletion) or `Entering` (the start areas' Enters), set
    /// when that pass commits. The phase proceeds once the session has taken
    /// everything before it.
    barrier: Option<Stamp>,
}
/// How long the choice waits for the client to leave the game mode before
/// the host leaves it itself (local policy; E994: the client's leave came
/// 14 ms after root c0 m1 reached it, E1023 23-29 ms). The input lock and
/// the loading screen exist from the choice, so the player is never left
/// under them.
pub(super) const CHOSEN_MS: u64 = 30_000;
impl Instance {
    /// A continuing volume may receive its destination Enter once the owned
    /// map teleport has gone out. Ordinary driving resumes after c79 Leave.
    pub(super) fn map_crossing(&self) -> Option<(nfs_content::events::discovery::Endpoint, bool)> {
        let site = self.map_site?;
        match self.phase {
            Phase::Requested | Phase::Left(_) | Phase::Leaving(_) | Phase::Sending(_) => {
                Some((site, false))
            }
            Phase::Teleporting { .. } | Phase::Loading { .. } | Phase::Arriving { .. } => {
                Some((site, true))
            }
            _ => None,
        }
    }
    #[cfg(test)]
    pub(super) fn new(
        event_id: u32,
        car: u16,
        destination: nfs_content::events::restart::Destination,
    ) -> Self {
        Self {
            event_id: Some(event_id),
            map_site: None,
            car,
            destination,
            phase: Phase::Requested,
            bindings: None,
            committed: true,
            barrier: None,
        }
    }

    /// The pass that entered `Requested` or `Entering` committed its output
    /// before `barrier`.
    pub(super) fn pass_committed(&mut self, barrier: Stamp) {
        if matches!(self.phase, Phase::Requested | Phase::Entering) && self.barrier.is_none() {
            self.barrier = Some(barrier);
        }
    }

    /// The client (or the bound) left the game mode: the relocation starts.
    pub(super) fn promote(&mut self) -> bool {
        if matches!(self.phase, Phase::Chosen { .. }) {
            self.phase = Phase::Requested;
            self.barrier = None;
            true
        } else {
            false
        }
    }

    /// A relocation waiting for its client without a bound (tests).
    #[cfg(test)]
    pub(super) fn waiting(
        event_id: u32,
        car: u16,
        destination: nfs_content::events::restart::Destination,
    ) -> Self {
        Self {
            phase: Phase::Teleporting { deadline: u64::MAX },
            ..Self::new(event_id, car, destination)
        }
    }

    /// After the teleport acknowledgement, the client's car is at the new
    /// location. Populate its surroundings while rendering/arrival completes.
    /// Free-roam presentation is a later, independent gate.
    fn has_teleported(&self) -> bool {
        matches!(
            self.phase,
            Phase::Loading { .. } | Phase::Arriving { .. } | Phase::Resuming(_) | Phase::Entering
        )
    }
}

impl State {
    pub(in crate::net::players) fn map_travel_car(&self, participant: u16) -> Option<u16> {
        let instance = self.restarts.get(&participant)?;
        instance.event_id.is_none().then_some(instance.car)
    }

    pub(in crate::net::players) fn restart_arrivals(&self) -> impl Iterator<Item = u16> + '_ {
        self.restarts
            .iter()
            .filter_map(|(&p, r)| r.has_teleported().then_some(p))
    }

    /// Participants whose race Restart is chosen and whose relocation has
    /// not begun (their stage is still free roam).
    pub(in crate::net::players) fn restart_leaving(&self) -> impl Iterator<Item = u16> + '_ {
        self.restarts.iter().filter_map(|(&p, r)| {
            (r.event_id.is_some() && matches!(r.phase, Phase::Chosen { .. } | Phase::Requested))
                .then_some(p)
        })
    }

    /// Participants with a restart in any phase, from the choice to the
    /// return to free roam. Their map eligibility stays with the authored
    /// programs, which read the published membership, instead of being
    /// cleared with free roam.
    pub(in crate::net::players) fn restart_active(&self) -> impl Iterator<Item = u16> + '_ {
        self.restarts.keys().copied()
    }

    /// Restarting participants whose start-area subscriptions stay: until
    /// STARTUP c85 m0 (L7 Leave World Sequence) is queued, and again once
    /// c79 m1 (leaving L6 Arrive) is (E994: the events family's exits
    /// follow c85 m0 and its Enters follow c79 m1, before c2 m0; 3/3 each,
    /// E1023 5/5). The publication anchors decide this directly, whether or
    /// not the authored eligibility programs are loaded.
    pub(super) fn restart_in_areas(&self) -> impl Iterator<Item = u16> + '_ {
        self.restarts.iter().filter_map(|(&p, r)| {
            matches!(
                r.phase,
                Phase::Chosen { .. }
                    | Phase::Requested
                    | Phase::Left(_)
                    | Phase::Resuming(_)
                    | Phase::Entering
            )
            .then_some(p)
        })
    }

    /// Participants whose choice waited longer than `CHOSEN_MS` for the
    /// client's game-mode leave.
    pub(super) fn chosen_expired(&self, now: u64) -> Vec<(u16, u64)> {
        self.restarts
            .iter()
            .filter_map(|(&p, r)| match r.phase {
                Phase::Chosen { deadline } if now >= deadline => Some((p, deadline)),
                _ => None,
            })
            .collect()
    }

    /// A participant whose restart is chosen and not yet left (tests).
    #[cfg(test)]
    pub(super) fn restart_chosen(&self, participant: u16) -> bool {
        self.restarts
            .get(&participant)
            .is_some_and(|r| matches!(r.phase, Phase::Chosen { .. }))
    }
}

/// The Restart choice: bind the startup chain, take the next authored
/// destination and record the relocation. Its path is committed in this
/// pass (`advance`), so the input lock and the loading screen are created
/// in the choice frame (E994 row 7001; E1023 restart 4 row 188179), while
/// the STARTUP calls follow the client's leave as before.
pub(super) fn choose(
    players: &Players,
    participants: &Lifecycle,
    content: &event_logic::Content,
    state: &mut State,
    participant: u16,
    car: u16,
    now: u64,
) -> Result<(), replication::Error> {
    if state.restarts.len() >= MAX_ENTRIES || state.restarts.contains_key(&participant) {
        return Err(replication::Error::Bound);
    }
    let bindings = Bindings::new(players, participants, true)?;
    let destinations = content
        .event()
        .restart
        .as_ref()
        .ok_or(replication::Error::Unsupported)?;
    let cursor = state.restart_cursor.entry(content.record_id()).or_default();
    let destination = *destinations.get(*cursor).ok_or(replication::Error::Shape)?;
    *cursor = (*cursor + 1) % destinations.len();
    state.restarts.insert(
        participant,
        Instance {
            event_id: Some(content.record_id()),
            map_site: None,
            car,
            destination,
            phase: Phase::Chosen {
                deadline: now.saturating_add(CHOSEN_MS),
            },
            bindings: Some(bindings),
            committed: false,
            barrier: None,
        },
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn map_travel(
    listener: &PlayerListener,
    catalog: &Catalog,
    players: &mut Players,
    participants: &mut Lifecycle,
    state: &mut State,
    participant: u16,
    car: u16,
    site: nfs_content::events::discovery::Endpoint,
    destination: nfs_content::events::restart::Destination,
    out: &mut Out,
) -> Result<(), replication::Error> {
    if !state.map_travel_allowed(participant)
        || state.restarts.len() >= MAX_ENTRIES
        || listener.activity_runs.running(participant).is_some()
        || !matches!(
            participants.stage(participant),
            Some(
                nfs_world::participants::Stage::FreeRoam
                    | nfs_world::participants::Stage::ReturnPrompted
            )
        )
        || !players.owns_participant(HOST_SELECTOR as u8, listener.persona, participant)
        || listener.world_cars.get(&car) != Some(&(participant, true))
        || !matches!(catalog.destination_sequence(), Ok(Some(_)))
    {
        return Ok(());
    }
    let Ok(b) = Bindings::new(players, participants, false) else {
        tracing::warn!(
            participant,
            "map travel unavailable without its startup endpoints"
        );
        return Ok(());
    };
    let teleport = nfs_world::teleport::Command {
        endpoint: b.teleport,
        participant,
        vehicle: car,
        position: destination.position,
        basis: destination.basis,
        speed: 0.,
    };
    if teleport.encode().is_err() {
        return Ok(());
    }
    let presentation = presentation(
        listener,
        crate::garage_logic::Which::InWorldTeleport,
        players,
        participant,
        out,
    )?;
    out.entries.push((
        packed(presentation.records, presentation.deleted),
        presentation
            .events
            .into_iter()
            .map(HostRpc::Event)
            .collect(),
    ));
    participants.commit_path(participant, &[b.free, b.leave, b.teleport]);
    state.restarts.insert(
        participant,
        Instance {
            event_id: None,
            map_site: Some(site),
            car,
            destination,
            phase: Phase::Requested,
            bindings: Some(b),
            committed: true,
            barrier: None,
        },
    );
    Ok(())
}
#[derive(Clone, Copy, Debug)]
struct Bindings {
    free: Endpoint,
    pre: Option<Endpoint>,
    leave: Endpoint,
    teleport: Endpoint,
    check: Endpoint,
    wait: Endpoint,
    ready: Endpoint,
    arrive: Endpoint,
}
impl Bindings {
    fn new(
        players: &Players,
        participants: &Lifecycle,
        pre: bool,
    ) -> Result<Self, replication::Error> {
        let scene = participants
            .exit_bindings()
            .ok_or(replication::Error::Unsupported)?
            .state_77
            .scene;
        let Some(nfs_world::replication::Initial::SubLevel { prefix, .. }) =
            players.objects().get(scene).map(|o| &o.initial)
        else {
            return Err(replication::Error::UnknownObject);
        };
        let startup = prefix.content_key;
        let endpoint = |field| {
            let (scene, selector) = players
                .objects()
                .scene_endpoint(startup, field)
                .ok_or(replication::Error::UnknownObject)?;
            let serial =
                event_logic::call(players.objects(), scene, selector, 0, None, Arguments::None)?
                    .serial;
            Ok(Endpoint {
                scene,
                selector,
                serial,
            })
        };
        // E994 restart, same installed startup layout as garage exit.
        Ok(Self {
            free: endpoint(2)?,
            pre: pre.then(|| endpoint(115)).transpose()?,
            leave: endpoint(85)?,
            teleport: endpoint(77)?,
            check: endpoint(83)?,
            wait: endpoint(78)?,
            ready: endpoint(81)?,
            arrive: endpoint(79)?,
        })
    }
}
fn calls(participant: u16, chain: &[(Endpoint, Call)]) -> Vec<HostRpc> {
    chain
        .iter()
        .map(|&(endpoint, call)| {
            HostRpc::Participant(Notification {
                endpoint,
                participant,
                call,
            })
        })
        .collect()
}
fn publish(out: &mut Out, participant: u16, chain: &[(Endpoint, Call)]) {
    out.entries
        .push((packed(Vec::new(), Vec::new()), calls(participant, chain)));
}
/// Publish calls of a path committed earlier: queue them and record them in
/// the published view.
fn announce(
    participants: &mut Lifecycle,
    out: &mut Out,
    participant: u16,
    chain: &[(Endpoint, Call)],
) {
    participants.publish_calls(participant, chain);
    publish(out, participant, chain);
}

/// Restart replaces presentation roles, including the free-roam stats role.
/// Delete the old identities before allocating replacements under the same
/// role keys. The caller commits this map atomically with Players and output.
pub(super) fn presentation(
    listener: &PlayerListener,
    which: crate::garage_logic::Which,
    players: &mut Players,
    participant: u16,
    out: &mut Out,
) -> Result<crate::garage_logic::Output, replication::Error> {
    let ghosts = out
        .logic_ghosts
        .get_or_insert_with(|| listener.logic_ghosts.clone());
    PlayerListener::arrive_logic(
        listener.logic.as_deref(),
        which,
        players,
        participant,
        ghosts,
    )
}
/// Records and deletions of one publication.
#[derive(Default)]
pub(super) struct Changes {
    pub(super) records: Vec<replication::Record>,
    pub(super) deleted: Vec<u16>,
}

/// A Restart choice's output in its two publications.
///
/// The official host changes the relocation's objects in one frame: the
/// input lock, the loading screen and the voice suppression are created and
/// the Alive-gated objects are deleted together (E994 4/4 relocation
/// starts; at the Restart, row 7001, the same frame also replaces
/// freeroamstats, creates the cooldown and deletes the event logics), while
/// the racers' departure calls drain over the following frames (rows
/// 7001-7016, fifteen messages a frame). `frame` therefore joins the pass's
/// section, beside the membership's creations, and does not wait for those
/// calls.
///
/// `behind` is an entry, which follows every call of the pass (E1282
/// ordering, `outbound`): the racers' cars, actors and spawn sub-levels and
/// the route and goal releases, with the presentation's fade events (no
/// earlier than the loading screen, E994 4/4). The official host deletes
/// the rival actors in the choice frame and their cars one frame later
/// (rows 7001, 7005); ours keeps both behind the calls that the racers'
/// departure produces.
pub(super) struct Choice {
    pub(super) frame: Changes,
    pub(super) behind: (Section, Vec<HostRpc>),
}

impl Choice {
    /// Split the choice's output. `presentation` is the relocation
    /// presentation, `exit` what the exit changes besides (event logics,
    /// cooldown), `racers` the racers' retirement with the route and goal
    /// releases, `calls` the calls that leave after the pass's section:
    /// the pass's own and those still waiting in the listener (within one
    /// flush epoch a section sorts ahead of every call, also one another
    /// producer queued earlier in the tick, `outbound`).
    ///
    /// An object stays behind the calls when the racers' changes touch it
    /// (one object's records keep their order), or when the choice deletes
    /// it and one of those calls or a fade event names it (the session
    /// refuses a call naming an object deleted before it, which closes the
    /// world; the entry waits for every earlier call).
    pub(super) fn split<'a>(
        presentation: crate::garage_logic::Output,
        exit: Changes,
        racers: Changes,
        calls: impl IntoIterator<Item = &'a HostRpc>,
    ) -> Self {
        let events: Vec<HostRpc> = presentation
            .events
            .into_iter()
            .map(HostRpc::Event)
            .collect();
        let named: BTreeSet<u16> = calls
            .into_iter()
            .copied()
            .chain(events.iter().copied())
            .flat_map(|rpc| rpc.objects())
            .collect();
        let touched: BTreeSet<u16> = racers
            .records
            .iter()
            .map(|r| r.id)
            .chain(racers.deleted.iter().copied())
            .collect();
        let mut frame = Changes::default();
        let mut behind = Changes::default();
        // Production order: the presentation, the racers, the exit.
        let mut place = |changes: Changes, behind: &mut Changes| {
            for record in changes.records {
                if touched.contains(&record.id) {
                    behind.records.push(record);
                } else {
                    frame.records.push(record);
                }
            }
            for id in changes.deleted {
                if touched.contains(&id) || named.contains(&id) {
                    behind.deleted.push(id);
                } else {
                    frame.deleted.push(id);
                }
            }
        };
        place(
            Changes {
                records: presentation.records,
                deleted: presentation.deleted,
            },
            &mut behind,
        );
        behind.records.extend(racers.records);
        behind.deleted.extend(racers.deleted);
        place(exit, &mut behind);
        // Releasing a route resets its Actor's goals. A rival Actor retired
        // in this entry has already gone when the client reads the records
        // (deletions come first). Keep the surviving human's reset and the
        // rivals' participant and map updates.
        let Changes {
            mut records,
            deleted,
        } = behind;
        records.retain(|r| {
            r.initial.is_some()
                || !matches!(r.update, replication::Update::Actor(_))
                || !deleted.contains(&r.id)
        });
        Self {
            frame,
            behind: (packed(records, deleted), events),
        }
    }
}

/// The Restart choice also clears the world's other AI cars: the ambient
/// traffic and the roaming racers go as an advance without any focus
/// retires them (`retire_all`), in this pass, behind the racers' entry. The
/// official host deletes every non-local vehicle within one host frame of
/// the choice, long before the teleport (E994 row 7001, +0.105 s: the six
/// non-race vehicles 653, 817, 821, 827, 849 and 862; row 7005, +0.184 s:
/// the five racers' cars; teleport at row 7197, +3.882 s. Appendix 48 R7:
/// 5/5 official Restarts, every non-local vehicle alive at the request, at
/// the choice frame or one host frame later). Until the relocation begins
/// the participant is no AI focus (`restart_leaving`), so none returns
/// before the destination.
pub(super) fn clear_world_ai(
    listener: &PlayerListener,
    players: &mut Players,
    state: &State,
    participant: u16,
    out: &mut Out,
) -> Result<(), replication::Error> {
    let connection = HOST_SELECTOR as u8;
    let persona = listener.persona;
    let mut traffic = match (out.traffic.take(), &listener.traffic_population) {
        (Some(staged), _) => Some(staged),
        (None, current) => current.clone(),
    };
    let mut rivals = match (out.rivals.take(), &listener.rival_population) {
        (Some(staged), _) => Some(staged),
        (None, current) => current.clone(),
    };
    let mut world = players.clone();
    let (mut records, mut leave, mut calls, mut deleted) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut cars = 0;
    if let Some(traffic) = &mut traffic {
        cars += traffic.count();
        let changes = traffic.retire_all(&mut world, connection, persona)?;
        records.extend(changes.records);
        leave.extend(changes.leave);
        calls.extend(changes.calls);
        deleted.extend(changes.deleted);
    }
    let mut racers = 0;
    if let Some(rivals) = &mut rivals {
        // Participants an active game mode still holds stay, as in the
        // rivals' advance (`advance_rivals`).
        let mut preserved = state.preserved(&world, persona);
        for (active, _, _) in listener.intro_modes.values() {
            preserved.extend(active.locations(&world)?.into_iter().map(|(p, _)| p));
        }
        racers = rivals.count();
        let changes = rivals.retire_all(&mut world, connection, persona, &preserved)?;
        racers -= rivals.count();
        records.extend(changes.records);
        leave.extend(changes.leave);
        calls.extend(changes.calls);
        deleted.extend(changes.deleted);
    }
    let entries = crate::net::players::traffic::ai_entries(records, &leave, calls, deleted)?;
    *players = world;
    out.traffic = traffic;
    out.rivals = rivals;
    if !entries.is_empty() {
        tracing::info!(
            participant,
            traffic_cars = cars,
            roaming_racers = racers,
            "restart choice clears the world's AI cars"
        );
    }
    out.entries.extend(entries);
    Ok(())
}

pub(super) fn claims(state: &State, refs: &[u16], selector: u16, method: u32) -> bool {
    let &[scene, participant] = refs else {
        return false;
    };
    let Some(instance) = state.restarts.get(&participant) else {
        return false;
    };
    let Some(b) = instance.bindings else {
        return false;
    };
    (scene == b.teleport.scene && selector == b.teleport.selector && method == 3)
        || (scene == b.ready.scene && selector == b.ready.selector && method == 0)
        || matches!(instance.phase, Phase::Arriving { sequence, .. } if scene == sequence && selector == 0 && method == 1)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn input(
    listener: &PlayerListener,
    content: &event_logic::Content,
    players: &mut Players,
    participants: &mut nfs_world::participants::Lifecycle,
    state: &mut State,
    body: BitSpan<'_>,
    now: u64,
    out: &mut Out,
) -> Result<bool, replication::Error> {
    let Some((refs, selector, method, bits)) = route(body) else {
        return Ok(false);
    };
    if !claims(state, &refs, selector, method) {
        return Ok(false);
    }
    let participant = refs[1];
    if bits != 7 || !players.owns_participant(HOST_SELECTOR as u8, listener.persona, participant) {
        return Err(replication::Error::Shape);
    }
    let instance = state
        .restarts
        .get_mut(&participant)
        .ok_or(replication::Error::UnknownObject)?;
    let b = instance.bindings.ok_or(replication::Error::Shape)?;
    if instance.event_id.is_none()
        && matches!(instance.phase, Phase::Teleporting { .. })
        && (listener.world_cars.get(&instance.car) != Some(&(participant, true))
            || listener.pending_teleports.iter().any(|(_, command, _)| {
                command.participant == participant && command.vehicle == instance.car
            }))
    {
        return Ok(true);
    }
    match instance.phase {
        Phase::Teleporting { .. }
            if refs[0] == b.teleport.scene && selector == b.teleport.selector =>
        {
            participants.state_path(participant, &[b.teleport, b.check, b.wait]);
            publish(
                out,
                participant,
                &[
                    (b.teleport, Call::Leave),
                    (b.check, Call::Enter),
                    (b.check, Call::Leave),
                    (b.wait, Call::Enter),
                ],
            );
            instance.phase = Phase::Loading {
                deadline: now.saturating_add(REPLY_MS),
            };
        }
        Phase::Loading { .. } if refs[0] == b.ready.scene && selector == b.ready.selector => {
            participants.state_path(participant, &[b.wait, b.arrive]);
            let mut creation = content.sequence_creation(
                names::RESTART_ARRIVAL,
                players.objects(),
                participant,
                0,
            )?;
            // This authored sequence connects server Started straight to Stop.
            // Its client fade completes asynchronously and acknowledges the root.
            let initial = creation
                .body
                .initial
                .as_mut()
                .ok_or(replication::Error::Shape)?;
            let [nfs_world::replication::entity::Initial::SequenceRoot { stopping, .. }] =
                initial.as_mut_slice()
            else {
                return Err(replication::Error::Unsupported);
            };
            *stopping = true;
            let record = players
                .spawn_entities(vec![creation], content.creation_content())?
                .remove(0);
            let sequence = record.id;
            let mut presentation = presentation(
                listener,
                crate::garage_logic::Which::InWorldArrival,
                players,
                participant,
                out,
            )?;
            presentation.records.push(record);
            let mut events: Vec<_> = presentation
                .events
                .into_iter()
                .map(HostRpc::Event)
                .collect();
            events.extend(calls(
                participant,
                &[(b.wait, Call::Leave), (b.arrive, Call::Enter)],
            ));
            out.entries
                .push((packed(presentation.records, presentation.deleted), events));
            instance.phase = Phase::Arriving {
                sequence,
                deadline: now.saturating_add(ARRIVAL_MS),
            };
        }
        Phase::Arriving { sequence, .. } if refs[0] == sequence => {
            let completed = Completed::decode(body)?;
            if completed.sequence != sequence || completed.participant != participant {
                return Err(replication::Error::Shape);
            }
            participants.state_operation(
                nfs_world::participants::membership::Operation::Complete {
                    participant,
                    state: b.arrive,
                },
            );
            // The host's state machine returns to Alive with the arrival's
            // completion, so the Alive-gated objects are created in its frame
            // (E994: 7 entities at rows 4443, 7580 and 13044, each the c79 m1
            // frame). Free roam itself is published later, after the start
            // areas came back (`Entering`); until then the published view
            // holds no state.
            participants.commit_path(participant, &[b.arrive, b.free]);
            participants.publish_calls(participant, &[(b.arrive, Call::Leave)]);
            players.remove_entities(&[sequence])?;
            let mut presentation = presentation(
                listener,
                crate::garage_logic::Which::Arrived,
                players,
                participant,
                out,
            )?;
            presentation.deleted.push(sequence);
            let mut events: Vec<_> = presentation
                .events
                .into_iter()
                .map(HostRpc::Event)
                .collect();
            events.extend(calls(participant, &[(b.arrive, Call::Leave)]));
            out.entries
                .push((packed(presentation.records, presentation.deleted), events));
            instance.phase = Phase::Resuming(now.saturating_add(FOLLOW_MS));
        }
        _ => {} // Repeated or early acknowledgements cannot skip a phase.
    }
    Ok(true)
}

/// A client that never acknowledges the teleport, never reports ready or
/// never completes the arrival does not keep its participant relocating, and
/// does not end the session: after the bound the participant returns to free
/// roam where it is, with the driving presentation restored (local policy;
/// no official relocation missed a reply).
#[allow(clippy::too_many_arguments)]
fn recover(
    listener: &PlayerListener,
    players: &mut Players,
    participants: &mut Lifecycle,
    participant: u16,
    instance: &Instance,
    deadline: Option<u64>,
    now: u64,
    out: &mut Out,
) -> Result<(), replication::Error> {
    let b = instance.bindings.ok_or(replication::Error::Shape)?;
    let (from, reason, sequence) = match instance.phase {
        Phase::Sending(_) | Phase::Teleporting { .. } if deadline.is_none() => {
            (b.teleport, "the selected car is no longer current", None)
        }
        Phase::Teleporting { .. } => (
            b.teleport,
            "the client never acknowledged the teleport",
            None,
        ),
        Phase::Loading { .. } => (b.wait, "the client never reported ready", None),
        Phase::Arriving { sequence, .. } => (
            b.arrive,
            "the client never completed the arrival",
            Some(sequence),
        ),
        _ => return Err(replication::Error::Shape),
    };
    let mut records = Vec::new();
    let mut deleted = Vec::new();
    let mut events = Vec::new();
    match sequence {
        // The arrival already released the loading presentation.
        Some(sequence) => {
            participants.state_operation(
                nfs_world::participants::membership::Operation::Complete {
                    participant,
                    state: b.arrive,
                },
            );
            if players.objects().get(sequence).is_some() {
                players.remove_entities(&[sequence])?;
                deleted.push(sequence);
            }
        }
        None => {
            let arrival = presentation(
                listener,
                crate::garage_logic::Which::InWorldArrival,
                players,
                participant,
                out,
            )?;
            records.extend(arrival.records);
            deleted.extend(arrival.deleted);
            events.extend(arrival.events);
        }
    }
    let arrived = presentation(
        listener,
        crate::garage_logic::Which::Arrived,
        players,
        participant,
        out,
    )?;
    records.extend(arrived.records);
    deleted.extend(arrived.deleted);
    events.extend(arrived.events);
    participants.finish_relocation(participant)?;
    participants.state_path(participant, &[from, b.free]);
    // A teleport still waiting in the queue would move the car later.
    out.withdrawn_teleports.push(participant);
    let mut rpcs: Vec<HostRpc> = events.into_iter().map(HostRpc::Event).collect();
    rpcs.extend(calls(
        participant,
        &[(from, Call::Leave), (b.free, Call::Enter)],
    ));
    out.entries.push((packed(records, deleted), rpcs));
    tracing::warn!(
        participant,
        producer = if instance.event_id.is_some() {
            "event restart"
        } else {
            "map travel"
        },
        reason,
        waited_ms = deadline.map_or(0, |d| now.saturating_sub(d) + bound(instance.phase)),
        "owned relocation recovered to free roam at the current position"
    );
    Ok(())
}

/// How long each relocation phase waits for its client reply.
fn bound(phase: Phase) -> u64 {
    match phase {
        Phase::Arriving { .. } => ARRIVAL_MS,
        _ => REPLY_MS,
    }
}
/// The teleport acknowledgement and the ready report each get this long
/// (local policy; E994: 0.92 s and 5.13 s).
const REPLY_MS: u64 = 180_000;
/// The arrival's completion gets this long (local policy; E994: 1.02 s).
const ARRIVAL_MS: u64 = 30_000;

#[allow(clippy::too_many_arguments)]
pub(super) fn advance(
    listener: &PlayerListener,
    players: &mut Players,
    participants: &mut Lifecycle,
    state: &mut State,
    now: u64,
    out: &mut Out,
) -> Result<Vec<u16>, replication::Error> {
    if state.failed && !state.restarts.is_empty() {
        return Err(replication::Error::Shape);
    }
    let mut done = Vec::new();
    for (&participant, instance) in &mut state.restarts {
        // Participants belong to this connection's session; its state ends
        // with the session, so a foreign participant here is a fault.
        if !players.owns_participant(HOST_SELECTOR as u8, listener.persona, participant) {
            return Err(replication::Error::UnknownObject);
        }
        let passed = instance
            .barrier
            .is_some_and(|barrier| listener.outbound.passed(barrier));
        match instance.phase {
            // The choice commits the whole relocation path at once: the
            // official host's state machine is in L6 Teleporting at the
            // choice, since the input lock and the loading screen, spawned
            // from a list without L7 Leave World Sequence and L15
            // Pre-teleporting (psm list 1764653931), are created in the
            // choice frame (E994 row 7001), while STARTUP c2 m1 to c77 m0
            // drain over rows 7066-7197. The calls stay where they are.
            Phase::Chosen { .. } if !instance.committed => {
                let b = instance.bindings.ok_or(replication::Error::Shape)?;
                let pre = b.pre.ok_or(replication::Error::Shape)?;
                participants.commit_path(participant, &[b.free, pre, b.leave, b.teleport]);
                instance.committed = true;
            }
            // The mode's deletion goes before free roam is left (E994: mode
            // deleted at +0.582 s, row 7025; STARTUP c2 m1 at +1.381 s, row
            // 7066). The deletion is a section that waits only for calls
            // naming the mode, and c2 m1 names neither it nor a section of
            // the leave pass, so in the leave pass c2 m1 would overtake the
            // deletion while the session's replication window is full. The
            // relocation begins once the session took the leave pass's
            // output; the volume exits follow it as before.
            Phase::Requested if !passed => {}
            Phase::Requested => {
                let b = instance.bindings.ok_or(replication::Error::Shape)?;
                participants.begin_relocation(participant)?;
                // Free roam is left first and the participant's volume exits
                // follow it; the startup chain comes after them (E994: STARTUP
                // c2 m1 at +1.381 s, 150 exits, c115 m0/m1 and c85 m0 at
                // +2.583 s). The leave is a plain call: the volume exits that
                // leaving free roam produces are calls queued after it, and the
                // entry with the rest of the chain waits for every call queued
                // before it. The published view follows each call as it is
                // queued; the projections read it.
                let chain = [(b.free, Call::Leave)];
                participants.publish_calls(participant, &chain);
                out.rpcs.extend(calls(participant, &chain));
                instance.phase = Phase::Left(now.saturating_add(FOLLOW_MS));
                tracing::info!(participant, event = ?instance.event_id, "owned relocation leaving world");
            }
            Phase::Left(at) if now >= at => {
                // One host frame later: the world volume exits of the
                // participant's departure from free roam (the next passes)
                // are queued, and this entry follows them. The start areas
                // leave after it, when the published view reaches L7 Leave
                // World Sequence (E994: events exits after c85 m0, 3/3).
                let b = instance.bindings.ok_or(replication::Error::Shape)?;
                if let Some(pre) = b.pre {
                    announce(
                        participants,
                        out,
                        participant,
                        &[
                            (pre, Call::Enter),
                            (pre, Call::Leave),
                            (b.leave, Call::Enter),
                        ],
                    );
                } else {
                    announce(participants, out, participant, &[(b.leave, Call::Enter)]);
                }
                instance.phase = Phase::Leaving(now.saturating_add(FOLLOW_MS));
            }
            Phase::Leaving(at) if now >= at => {
                let b = instance.bindings.ok_or(replication::Error::Shape)?;
                announce(
                    participants,
                    out,
                    participant,
                    &[(b.leave, Call::Leave), (b.teleport, Call::Enter)],
                );
                instance.phase = Phase::Sending(now.saturating_add(FOLLOW_MS));
            }
            Phase::Sending(_) | Phase::Teleporting { .. }
                if instance.event_id.is_none()
                    && listener.world_cars.get(&instance.car) != Some(&(participant, true)) =>
            {
                recover(
                    listener,
                    players,
                    participants,
                    participant,
                    instance,
                    None,
                    now,
                    out,
                )?;
                done.push(participant);
            }
            Phase::Sending(at) if now >= at => {
                let destination = instance.destination;
                let command = nfs_world::teleport::Command {
                    endpoint: instance.bindings.ok_or(replication::Error::Shape)?.teleport,
                    participant,
                    vehicle: instance.car,
                    position: destination.position,
                    basis: destination.basis,
                    speed: 0.,
                };
                command.encode()?;
                out.teleports.push(command);
                instance.phase = Phase::Teleporting {
                    deadline: now.saturating_add(REPLY_MS),
                };
            }
            Phase::Teleporting { deadline }
            | Phase::Loading { deadline }
            | Phase::Arriving { deadline, .. }
                if now >= deadline =>
            {
                recover(
                    listener,
                    players,
                    participants,
                    participant,
                    instance,
                    Some(deadline),
                    now,
                    out,
                )?;
                done.push(participant);
            }
            // The start areas' Enters (discovery and the event subscriptions,
            // which read the published view) are queued from the arrival on;
            // the barrier after this pass keeps free roam behind them.
            Phase::Resuming(at) if now >= at => {
                instance.phase = Phase::Entering;
                instance.barrier = None;
            }
            Phase::Entering if !passed => {}
            Phase::Entering => {
                let b = instance.bindings.ok_or(replication::Error::Shape)?;
                participants.finish_relocation(participant)?;
                announce(participants, out, participant, &[(b.free, Call::Enter)]);
                done.push(participant);
                tracing::info!(
                    participant,
                    event = ?instance.event_id,
                    "owned relocation completed; free roam resumes"
                );
            }
            _ => {}
        }
    }
    for participant in &done {
        state.restarts.remove(participant);
    }
    Ok(done)
}
