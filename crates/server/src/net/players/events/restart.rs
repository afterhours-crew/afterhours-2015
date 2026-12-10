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
    /// The Leaves of the world AI participants the choice deleted, held
    /// until the teleport has been sent (`clear_world_ai`).
    leaves: Vec<HostRpc>,
    /// The left race mode whose course is still held: from the client's
    /// leave until this relocation has sent its STARTUP Leave. The official
    /// host releases the course's roadblocks right after the free-roam Leave
    /// (OBSERVED E994 run 02 row 7066: STARTUP selector 1 method 1, Gameplay
    /// selector 45 method 4 with the participant, then the Cops scene's
    /// states, value 1; three more in row 7070 before Gameplay selector 18
    /// method 1). Ours queues them after the STARTUP call and before the
    /// Gameplay call, which the world activation pass sends later in the
    /// tick (won-restart-007 row 9300 on server 1ad0a6e9); open.
    pub(super) course: Option<u16>,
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
            leaves: Vec::new(),
            course: None,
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
    /// `course` is the left mode when it held a course.
    pub(super) fn promote(&mut self, course: Option<u16>) -> bool {
        if matches!(self.phase, Phase::Chosen { .. }) {
            self.phase = Phase::Requested;
            self.barrier = None;
            self.course = course;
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
            leaves: Vec::new(),
            course: None,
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
            leaves: Vec::new(),
            course: None,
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

/// A Restart choice's output in its three publications.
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
/// The racers go in the same two frames, ahead of their own departure
/// calls, which name only the participant, the mode and the managers'
/// scenes: the choice frame deletes their actors and goals and carries
/// their participants' car release (E994 row 7001: actors 688, 689, 709,
/// 711 and 714, the participants' `entity` 0; E1023 R1 row 26204 and R4
/// row 188179: the rival actors, appendix 48 R7, 3/3 decided), and `next`
/// deletes their cars one host frame later (E994 row 7005: cars 707, 708,
/// 710, 712 and 715, while the departure calls of 692, 694 and 690 still
/// go out up to row 7016; every non-local vehicle within one host frame of
/// the choice in 5/5 official Restarts, appendix 48 R7). Their participants
/// stay until the mode's deletion (`event_ai_departed`).
///
/// `behind` is an entry, which follows every call of the pass (E1282
/// ordering, `outbound`): the presentation's fade events (no earlier than
/// the loading screen, E994 4/4), and any deletion of an object one of
/// those calls names.
pub(super) struct Choice {
    pub(super) frame: Changes,
    pub(super) next: Vec<u16>,
    pub(super) behind: (Section, Vec<HostRpc>),
}

impl Choice {
    /// Split the choice's output. `presentation` is the relocation
    /// presentation, `exit` what the exit changes besides (event logics,
    /// cooldown), `racers` the racers' retirement with the route and goal
    /// releases, `cars` the racers' cars among its deletions, `calls` the
    /// calls that leave after the pass's section: the pass's own and those
    /// still waiting in the listener (within one flush epoch a section sorts
    /// ahead of every call, also one another producer queued earlier in the
    /// tick, `outbound`).
    ///
    /// Records keep their production order (the presentation, the racers,
    /// the exit) in the choice frame. A deletion stays behind the calls when
    /// one of those calls or a fade event names the object (the session
    /// refuses a call naming an object deleted before it, which closes the
    /// world; the entry waits for every earlier call); a racer's car goes
    /// one frame after the choice frame; everything else goes in it.
    pub(super) fn split<'a>(
        presentation: crate::garage_logic::Output,
        exit: Changes,
        racers: Changes,
        cars: &BTreeSet<u16>,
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
        let mut frame = Changes::default();
        let mut next = Vec::new();
        let mut behind = Vec::new();
        let presentation = Changes {
            records: presentation.records,
            deleted: presentation.deleted,
        };
        for changes in [presentation, racers, exit] {
            frame.records.extend(changes.records);
            for id in changes.deleted {
                if named.contains(&id) {
                    behind.push(id);
                } else if cars.contains(&id) {
                    next.push(id);
                } else {
                    frame.deleted.push(id);
                }
            }
        }
        // Releasing a route resets its Actor's goals. A racer's Actor
        // deleted in the choice frame has already gone when the client reads
        // the frame's records (deletions come first; the official frame
        // carries no update of the deleted actors, E994 row 7001). Keep the
        // surviving human's reset and the racers' participant and map
        // updates.
        let deleted = &frame.deleted;
        frame.records.retain(|r| {
            r.initial.is_some()
                || !matches!(r.update, replication::Update::Actor(_))
                || !deleted.contains(&r.id)
        });
        Self {
            frame,
            next,
            behind: (packed(Vec::new(), behind), events),
        }
    }
}

/// The world's other AI cars at a Restart choice, in the official frames:
/// the records and deletions of the choice frame, the participants one
/// host frame later, and their Leaves after the teleport.
#[derive(Default)]
struct Cleared {
    records: Vec<replication::Record>,
    deleted: Vec<u16>,
    participants: Vec<u16>,
    calls: Vec<HostRpc>,
    /// The populations' other departure calls, which the session takes
    /// only while the participant they name is held: a cop's police-list
    /// removal (`depart`).
    releases: Vec<HostRpc>,
    /// The participants' STARTUP and reset-volume Leaves, in the
    /// populations' order (each participant's STARTUP Leave first).
    leaves: Vec<HostRpc>,
}

/// Whether a population's departure call is one of the two the official
/// host sends after a Restart's teleport, naming a deleted participant: a
/// participant's state Leave or its reset-volume leave (`clear_world_ai`).
/// The session admits exactly these two for a deleted participant, by
/// scene and selector (`Host::leave_of_retired`).
fn follows_teleport(rpc: &HostRpc) -> bool {
    match rpc {
        HostRpc::Participant(n) => n.call == Call::Leave,
        HostRpc::WorldActivation(n) => {
            n.call == nfs_world::world_activation::Call::StreamedParticipantLeave
        }
        _ => false,
    }
}

impl Cleared {
    /// Sort a population's departure calls (`Changes::leave`): the two
    /// Leaves that follow the teleport are held for it; any other call
    /// stays ahead of the deletion of the participant it names.
    fn depart(&mut self, calls: Vec<HostRpc>) {
        for rpc in calls {
            if follows_teleport(&rpc) {
                self.leaves.push(rpc);
            } else {
                self.releases.push(rpc);
            }
        }
    }
    fn take(&mut self, before: &Players, records: Vec<replication::Record>, deleted: Vec<u16>) {
        self.records.extend(records);
        for id in deleted {
            let participant = before
                .objects()
                .get(id)
                .is_some_and(|o| matches!(o.current, replication::Update::Participant(_)));
            if participant {
                self.participants.push(id);
            } else {
                self.deleted.push(id);
            }
        }
    }
}

/// The Restart choice also clears the world's other AI cars: the ambient
/// traffic and the roaming racers go as an advance without any focus
/// retires them (`retire_all`), in this pass. Until the relocation begins
/// the participant is no AI focus (`restart_leaving`), so none returns
/// before the destination.
///
/// Official frames (E994 run-02; E1023 second decode R1-R4):
/// - Every non-local vehicle goes within one host frame of the choice
///   (appendix 48 R7, 5/5 Restarts). The non-race ones go in the choice
///   frame itself, before the racers' cars (E994 row 7001, +0.105 s: 653,
///   817, 821, 827, 849 and 862 with their actors; racers' cars at row
///   7005; teleport at row 7197, +3.882 s). Their vehicles, actors and goals
///   therefore join the choice frame, with the participants' car release
///   (`entity` 0 at row 7001 for 652, 797, 810, 820, 833, 842, 848, 853,
///   860 and 865).
/// - Their participants go after their actors: one host frame later in
///   E994 (row 7005, all ten). E1023 spreads them over the frames around
///   the choice, mostly after it; ours deletes all of them one frame after
///   the choice.
/// - Their Leaves, the STARTUP state Leave (`sel 1 m1`) and the S161
///   reset-volume leave (`sel 46 m4`, for a participant still tracked), go
///   after the teleport, naming the deleted participants. E994: teleport at
///   row 7197 (141.082 s); STARTUP Leaves for 652, 833 and 860 at row 7203
///   (+1 frame, 141.182 s) and for 865, 853, 820, 797, 810, 848 and 842 at
///   row 7208 (+2 frames, 141.285 s), 10 of 10, with S161 leaves for 652,
///   860, 820 and 848, fifteen calls a frame behind the racers'
///   post-deletion calls. E1023 R1-R4 agree in the main (Leaves one to
///   eight frames after the teleport), but its ghost sections mostly fail
///   to decode and its host reuses ids, so its participants are counted
///   from their STARTUP Enter calls: at least 52 non-race participants
///   alive at the request are deleted before the teleport, at least 17 of
///   them in the choice frame, and at least 35 get a Leave by id. One does
///   not follow the pattern: R2 participant 6120 is deleted a frame before
///   the choice and its Leaves go before the teleport (rows 31441, 31457).
///   An ordinary retirement leaves in its deletion frame instead (E994 row
///   6996, 612).
/// - In the same frames the official host sends S161 leaves this change
///   does not model, for participants still live (E1023 R1 row 26407: 4812
///   and 4993).
///
/// The Leaves are therefore held with the relocation (`Instance::leaves`)
/// and queued once its teleport has been sent (`TeleportCalls`). The
/// client resolves the deleted participant to null, as it does for the
/// official calls (`session`, `Host::leave_of_retired`).
///
/// A cop also leaves the police list (Cops selector 12 method 1 `[Cops,
/// cop]`, `traffic_content::population`), a call the session takes only
/// while the cop's participant is held: nothing but the two Leaves above
/// may name a deleted participant. It is therefore not held for the
/// teleport. The cop's car, actor and goals go in the choice frame with
/// the other cars; its participant goes with the removal in one entry
/// behind this pass's frames and calls, the call first, before the
/// teleport. Before (since 11d4446e) the call was held with the Leaves,
/// queued after the participant's deletion and refused by the session,
/// which stopped the world host (story cases restart-007 and
/// won-restart-007, 8 December).
///
/// The removal so reaches the client a few frames after the cop's car,
/// actor and goals are deleted. The handler of the call does not need
/// them. The handler also calls the state's listeners, which are not
/// traced, so that the client as a whole takes the call with the car gone
/// rests on the official rows below, not on the trace.
/// TRACED (flat client image, virtual addresses; the handler only): Cops
/// selector 12 is the sub-level's serializer 13, the cops instance
/// prefab's SimpleGameModeStateEntity (installed scene bindings). Its
/// client class (vtable 0x14214efa8, installed at 0x144045b55) installs
/// its own network interface table 0x14214ef20 at +0x30 (0x144045b5f to
/// 0x144045b66); the table of its base ClientParticipantStateEntity is
/// 0x142145348. Slot 3 of both is the init 0x1440152b0, which registers
/// ParticipantAdded 0x144014730 as method 0 and ParticipantRemoved
/// 0x144014940 as method 1. The call's delegate (0x144722650) resolves
/// the reference and skips the handler when it is null (0x144722689).
/// The handler returns for a null participant, erases the participant
/// from the state's own set (state+0x178, 0x14401496a), stops there when
/// it was no member, else takes the state off the participant's own list
/// (participant+0x1e8, 0x14401498a), calls virtual slot 0xc8, the empty
/// stub 0x143293240 for this class, and hands the state and the
/// participant to each of the state's listeners (state+0x1b0,
/// 0x1440149bf). Nothing in the handler itself reaches the participant's
/// vehicle or actor. NOT TRACED: which entities listen to the Cops
/// sub-level's state, and what they read of the participant.
/// OBSERVED: the official host sends this removal after the car is gone,
/// with the participant not deleted before the call's row. E1026
/// participant 2560: added `[222, 2560]` at row 24812, car 3473 deleted
/// at row 36305, removal `[222, 2560]` in row 41643 together with the
/// deletion of 2560 and its actor 2561. E1026 1218: added at row 10840,
/// car 1595 deleted at row 15235, removal and participant deletion in
/// row 15658. E1026 26: actor 62 deleted at row 9979, car 984 at row
/// 9987, removal `[222, 26]` at row 9993, participant deleted at row
/// 10812. Manu 37: actor 69 at row 13933, car 1330 at row 13939, removal
/// `[198, 37]` at row 13945, participant deleted at row 15238. No add of
/// 26 or 37 is decoded (both are created at world start), so that they
/// are police cars and members of the client's set is not shown.
/// In E1026 3104 (car 4072 deleted at row 47515, participant and actor
/// 3105 at row 47900, removal `[222, 3104]` at row 47910) and Manu 62
/// (rows 16757, 16859, 16863) the participant is deleted before the
/// call. The delegate skips the handler for a null reference (traced);
/// that a deleted participant resolves to null is INFERRED (the resolver
/// 0x143a92300 and the decoding of the reference are not traced), so
/// those rows are read as a no-op. 172 of the 431 removals of the six decoded
/// captures carry a null reference. Other removals go in the frame that
/// deletes the cop's actor and goal, one frame before its car (drag ep4
/// rows 77792 and 77796).
/// INFERRED: the frame of the removal at an official Restart; no official
/// Restart with a cop in the world is decoded.
///
/// A deletion that an earlier call still names cannot go ahead of that
/// call: then the clearing stays behind every call of the pass, as one
/// population change (`ai_entries`), each police-list removal ahead of it;
/// its Leaves still follow the teleport.
/// A population that refuses the clearing stays as it is and is left to
/// the focus rule, as the populations' own advances are
/// (`advance_traffic`, `advance_rivals`).
pub(super) fn clear_world_ai(
    listener: &PlayerListener,
    players: &mut Players,
    state: &mut State,
    participant: u16,
    out: &mut Out,
) -> Result<(), replication::Error> {
    let connection = HOST_SELECTOR as u8;
    let persona = listener.persona;
    let before = players.clone();
    let mut world = players.clone();
    let mut cleared = Cleared::default();
    let mut cars = 0;
    let staged = out.traffic.is_some();
    if let Some(mut traffic) = out
        .traffic
        .take()
        .or_else(|| listener.traffic_population.clone())
    {
        let count = traffic.count();
        match traffic.retire_all(&mut world, connection, persona) {
            Ok(changes) => {
                cars = count;
                cleared.take(&before, changes.records, changes.deleted);
                cleared.depart(changes.leave);
                cleared.calls.extend(changes.calls);
                out.traffic = Some(traffic);
            }
            Err(error) => {
                // `retire_all` changes nothing when it fails.
                tracing::warn!(
                    participant,
                    ?error,
                    population = "traffic",
                    "restart choice left the population to the focus rule"
                );
                out.traffic = staged.then_some(traffic);
            }
        }
    }
    let mut racers = 0;
    let staged = out.rivals.is_some();
    if let Some(mut rivals) = out
        .rivals
        .take()
        .or_else(|| listener.rival_population.clone())
    {
        let count = rivals.count();
        let retired = (|| {
            // Participants an active game mode still holds stay, as in the
            // rivals' advance (`advance_rivals`).
            let mut preserved = state.preserved(&world, persona);
            for (active, _, _) in listener.intro_modes.values() {
                preserved.extend(active.locations(&world)?.into_iter().map(|(p, _)| p));
            }
            rivals.retire_all(&mut world, connection, persona, &preserved)
        })();
        match retired {
            Ok(changes) => {
                racers = count.saturating_sub(rivals.count());
                cleared.take(&before, changes.records, changes.deleted);
                cleared.depart(changes.leave);
                cleared.calls.extend(changes.calls);
                out.rivals = Some(rivals);
            }
            Err(error) => {
                tracing::warn!(
                    participant,
                    ?error,
                    population = "rivals",
                    "restart choice left the population to the focus rule"
                );
                out.rivals = staged.then_some(rivals);
            }
        }
    }
    if cleared.deleted.is_empty()
        && cleared.participants.is_empty()
        && cleared.records.is_empty()
        && cleared.releases.is_empty()
    {
        *players = world;
        return hold_leaves(state, participant, cleared.leaves);
    }
    let named: BTreeSet<u16> = out
        .rpcs
        .iter()
        .chain(listener.outbound.rpcs.iter())
        .chain(out.entries.iter().flat_map(|(_, calls)| calls))
        .flat_map(|rpc| rpc.objects())
        .collect();
    let waits = cleared
        .deleted
        .iter()
        .chain(&cleared.participants)
        .any(|id| named.contains(id));
    let Cleared {
        mut records,
        mut deleted,
        participants,
        calls,
        releases,
        leaves,
    } = cleared;
    let released: BTreeSet<u16> = releases.iter().flat_map(|rpc| rpc.objects()).collect();
    let (released, participants): (Vec<u16>, Vec<u16>) = participants
        .into_iter()
        .partition(|id| released.contains(id));
    if waits {
        deleted.extend(participants);
        deleted.extend(released);
        let entries = crate::net::players::traffic::ai_entries(records, &releases, calls, deleted)?;
        out.entries.extend(entries);
    } else {
        // An actor deleted in the choice frame takes no update in it
        // (deletions come first); its participant's update stays.
        records.retain(|r| {
            r.initial.is_some()
                || !matches!(r.update, replication::Update::Actor(_))
                || !deleted.contains(&r.id)
        });
        out.records.extend(records);
        out.deleted.extend(deleted);
        out.next_frame.extend(participants);
        // A released participant goes with its release, as one entry: the
        // entry follows this pass's frames and calls, and its calls go
        // ahead of its deletions.
        if !releases.is_empty() {
            let entries =
                crate::net::players::traffic::ai_entries(Vec::new(), &[], releases, released)?;
            out.entries.extend(entries);
        }
        if !calls.is_empty() {
            out.entries.push((returning::empty_section(), calls));
        }
    }
    *players = world;
    tracing::info!(
        participant,
        traffic_cars = cars,
        roaming_racers = racers,
        leaves_after_teleport = leaves.len(),
        behind_calls = waits,
        "restart choice clears the world's AI cars"
    );
    hold_leaves(state, participant, leaves)
}

/// Hold the world AI participants' Leaves with the relocation until its
/// teleport (`clear_world_ai`).
fn hold_leaves(
    state: &mut State,
    participant: u16,
    leaves: Vec<HostRpc>,
) -> Result<(), replication::Error> {
    let instance = state
        .restarts
        .get_mut(&participant)
        .ok_or(replication::Error::Shape)?;
    instance.leaves.extend(leaves);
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
    // The Leaves held for a teleport that never leaves go now (local
    // policy, as the recovery itself): the participants they name are gone.
    out.rpcs.extend(instance.leaves.iter().copied());
    out.rpcs.extend(
        listener
            .pending_teleport_calls
            .iter()
            .filter(|c| c.participant == participant && c.sent_through.is_none())
            .flat_map(|c| c.calls.iter().copied()),
    );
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
                // Free roam is left: the old mode's course ends here, and
                // this tick's pursuit pass queues its roadblocks' releases
                // after this STARTUP Leave (`State::roadblock_course`).
                instance.course = None;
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
                // The world AI Leaves follow the teleport (`clear_world_ai`).
                if !instance.leaves.is_empty() {
                    out.teleport_calls.push(super::super::TeleportCalls {
                        participant,
                        vehicle: instance.car,
                        sent_through: None,
                        calls: std::mem::take(&mut instance.leaves),
                    });
                }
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
