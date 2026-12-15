// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::Accepting;
use crate::vehicle_content::{
    GarageContent,
    population::{Inventory, Population},
};
use nfs_world::{
    application::{HOST_SELECTOR, Listener, Queued},
    frame,
    replication::{
        self,
        players::{Players, Request},
        section::{Section, Setup, split_timed_records as split_scenes},
    },
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
mod activation;
mod activities;
// Free-roam activity runs (speed runs, drift corners): `crate::activities`.
mod activity_runs;
// The runs' replicated game modes and logics (`activity_runs`).
mod activity_modes;
mod challenges;
mod client_info;
mod collectibles;
mod crashing;
mod customization;
mod destinations;
mod diagnostics;
mod driving_distance;
mod equipment;
mod events;
mod garage;
mod garage_composite;
mod narrative;
mod recommendations;
pub(super) use equipment::EquipmentRequest;
pub(super) use garage::{GarageOperation, GarageRequest};
pub(super) use scoring::{AwardRequest, Credited};
mod active_invitations;
mod launchers;
mod licensed;
mod map_feed;
mod map_points;
mod objective_timers;
pub(in crate::net) mod outbound;
mod output;
mod peers;
mod presence;
mod prologue;
mod purchases;
mod pursuits;
mod refusal;
#[cfg(test)]
mod result_tests;
mod returning;
mod rivals;
mod scoring;
mod sequences;
mod synced_bools;
mod traffic;
mod tutorials;
mod unlock_notifications;

#[cfg(test)]
mod deployment_tests;
#[cfg(test)]
mod performance_tests;
#[cfg(test)]
mod test_wire;
mod vehicles;

const MAX_PENDING: usize = 32;
/// Sections other producers must leave free while an event race still owes
/// leave or checkpoint frames, so ambient inflow cannot starve DNF exit
/// (Spike circuitrace_005_nar 2026-12-15: pending=31 room=1, exit needed 2).
const EVENT_SECTION_HEADROOM: usize = 4;
const MAX_WORLD_CARS: usize = 128;
/// Delay from the first glass report to the host teleport (E101 676 ms,
/// E742 870 ms). The spawn assignment follows the teleport (`PendingSpawn`).
const TELEPORT_DELAY_MS: u64 = 650;
const BINDING_REFRESH_DELAY_MS: u64 = 100;
/// One host frame between the first spawn-zone report and held glass replies.
const SETTLE_DELAY_MS: u64 = 100;
/// Glass replies held per world car (three reports per car).
const MAX_HELD_GLASS: usize = 8;

/// A world car's spawn assignment (SpawnPoints field 1, method 0), reserved
/// when the car first reports and sent once the session has sent the car's
/// garage-exit teleport: the official host sends it in the teleport's host
/// frame or the next one, never before (E1288, seven official decodes: 8 of
/// 11 exits in the teleport frame, 3 in the next, e.g. E1285 2,459.326 s ->
/// 2,459.427 s). Its level-poll frame is not required (E1285 3,910.137 s,
/// E912 58.840 s, E994 55.279 s and MRO 656.547 s have no poll).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct PendingSpawn {
    pub notification: nfs_world::participants::Notification,
    /// The world car whose teleport the assignment follows.
    pub vehicle: u16,
    /// The session content count once that teleport has been sent; `None`
    /// until the teleport is queued.
    pub sent_through: Option<usize>,
}

/// Calls that follow a Restart's teleport: the Leaves of the world AI
/// participants its choice deleted (`events::restart::clear_world_ai`).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TeleportCalls {
    pub participant: u16,
    /// The car the teleport moves.
    pub vehicle: u16,
    /// The session content count once that teleport has been sent; `None`
    /// until the teleport is queued.
    pub sent_through: Option<usize>,
    pub calls: Vec<nfs_world::participants::HostRpc>,
}

/// A short label of a host notification for the outbound diagnostics log.
pub(super) fn describe_host_rpc(rpc: &nfs_world::participants::HostRpc) -> String {
    use nfs_world::participants::HostRpc;
    match rpc {
        HostRpc::Participant(n) => format!(
            "participant{}@{}/{}:{:?}",
            n.participant, n.endpoint.scene, n.endpoint.selector, n.call
        ),
        HostRpc::Event(f) => format!(
            "fire{}@{}e{}",
            f.events
                .as_slice()
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(","),
            f.target.ghost,
            f.target.entity
        ),
        HostRpc::Vehicle(b) => format!(
            "vehicle{}@{}/{}p{}",
            b.vehicle, b.endpoint.scene, b.endpoint.selector, b.participant
        ),
        HostRpc::SequenceStop(s) => format!("stop{}", s.sequence),
        HostRpc::WorldActivation(n) => format!(
            "activation{:?}@{}/{}p{:?}",
            n.call, n.endpoint.scene, n.endpoint.selector, n.participant
        ),
        other => format!("{other:?}").chars().take(48).collect(),
    }
}

/// A snapshot of what the listener carries, logged with the loop timing.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(in crate::net) struct LoopLoad {
    pub traffic: usize,
    pub rivals: usize,
    pub ai_scoring: usize,
    pub scoring: usize,
    pub world_cars: usize,
    pub pending: usize,
    pub pending_entries: usize,
    pub pending_rpcs: usize,
    /// How long the oldest waiting notification and entry have waited.
    pub oldest_rpc_ms: Option<u64>,
    pub oldest_entry_ms: Option<u64>,
}

/// Where a client frame was refused: a listener queue bound by name, or
/// another refusing site by its line in `players.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::net) enum RefusalSite {
    Bound(&'static str),
    Line(u32),
}

/// Refusals at one site: count and the first and last listener clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::net) struct RefusalCount {
    pub count: usize,
    pub first_ms: u64,
    pub last_ms: u64,
}

pub(super) struct PlayerListener {
    stats: Accepting,
    messages: frame::receive::Receiver,
    client_info: replication::client_info::State,
    challenges: challenges::State,
    recommendations: recommendations::State,
    /// Latest accepted hardware report, owned only by this connection.
    performance_profile: Option<frame::PerformanceProfile>,
    persona: u64,
    roles: Option<crate::scene_roles::SceneRoles>,
    players: Players,
    launchers: nfs_world::launchers::Launchers,
    participants: nfs_world::participants::Lifecycle,
    persistent: Option<std::sync::Arc<crate::persistent::Loaded>>,
    progression: Option<std::sync::Arc<crate::progression::Content>>,
    prologue: Option<std::sync::Arc<crate::prologue::Content>>,
    /// The committed scene membership: the presentation spawners follow it.
    scene_membership: Option<crate::prologue::membership::Session>,
    /// The published scene membership (the STARTUP calls queued so far):
    /// the volume and map projections follow it (`membership::Views`).
    published_membership: Option<crate::prologue::membership::Session>,
    opening: crate::sequence_content::authored::Instances,
    selection: crate::sequence_content::authored::Instances,
    selection_execution: BTreeMap<u16, prologue::selection::State>,
    story_pending: VecDeque<super::items::story::Request>,
    distance: driving_distance::State,
    seen_points: map_points::State,
    /// The barriers the seen-marker calls wait for.
    map_points_gate: map_points::Gate,
    collectibles: collectibles::State,
    activity_runs: activity_runs::State,
    objective_timers: BTreeMap<u16, crate::progression::timers::State>,
    /// The generation and world time of the last announced story commit:
    /// an objective delay it activates runs from that time
    /// (`objective_timers`).
    story_commit_ms: Option<(u64, u64)>,
    active_invitations: active_invitations::State,
    /// The committed generation the main progression bools were last
    /// brought to (`synced_bools`).
    synced_bools_generation: Option<u64>,
    unlock_notifications: unlock_notifications::State,
    intro_composites: prologue::finale::Composites,
    /// Main-story garage composites by participant (`garage_composite`).
    garage_composites: prologue::finale::Composites,
    intro_modes: prologue::Modes,
    intro_movies: prologue::movies::Movies,
    /// Narrative-location triggers and movies (`crate::narrative`).
    narrative: crate::narrative::Session,
    vehicles: Option<std::sync::Arc<GarageContent>>,
    population: Option<Population>,
    traffic_content: Option<std::sync::Arc<nfs_content::traffic::Content>>,
    traffic_population: Option<crate::traffic_content::population::Population>,
    police_items: Option<(
        std::sync::Arc<nfs_world::items::InventoryCatalog>,
        std::sync::Arc<nfs_services::purchase::Offers>,
    )>,
    traffic_failed: bool,
    rival_content: Option<std::sync::Arc<crate::rival_content::Content>>,
    rival_population: Option<crate::rival_content::population::Population>,
    /// RECORDED INPUT, replay only (`rival_content::recorded`); empty live.
    recorded_rivals: Vec<crate::rival_content::recorded::Car>,
    rivals_failed: bool,
    /// Rival and traffic randomness, keyed by the session's injected words.
    ai_random: crate::seeds::AiRandom,
    /// Human sync, rival-source collection, rival sync; fixed-size counters.
    optional_map_failures: [usize; 3],
    /// Police location map sync ([`Self::sync_optional_maps`]).
    police_map_failures: usize,
    /// Waiting, arrive, crash: counted only when the fallback is committed.
    sequence_fallbacks: [usize; 3],
    scoring_failed: bool,
    ai: crate::ai_settings::AiSettings,
    garage_presence: nfs_world::garage::presence::Presence,
    spawn_points: nfs_world::spawn_points::SpawnPoints,
    level_poll: nfs_world::level_poll::LevelPoll,
    /// World car ghost -> (participant, spawn assigned).
    world_cars: BTreeMap<u16, (u16, bool)>,
    /// Test sessions without an owned car's inventory: the maximum power a
    /// power-gated objective reads (`objective_timers`).
    #[cfg(test)]
    test_car_power: Option<u32>,
    /// World car ghost -> garage car deletions sent once the client reports it.
    deferred_deletions: BTreeMap<u16, Vec<u16>>,
    /// Spawn assignments held until their car's teleport has left.
    pending_spawns: VecDeque<PendingSpawn>,
    /// Calls held until a Restart's teleport has left (`TeleportCalls`).
    pending_teleport_calls: VecDeque<TeleportCalls>,
    /// Participant -> glass replies of its world car, held until the
    /// participant reports the spawn zone.
    held_glass: BTreeMap<u16, Vec<nfs_world::logic::Fire>>,
    /// Participants whose world car has reported the spawn zone this lifetime.
    spawn_settled: BTreeSet<u16>,
    /// Release times (world ms) of the held glass replies.
    pending_settled: VecDeque<(u64, u16)>,
    /// Host teleports of world cars, due at world ms (sent as content).
    /// Each with the outbound barrier it waits for (its producer's output).
    pending_teleports: VecDeque<(u64, nfs_world::teleport::Command, outbound::Stamp)>,
    pub(super) pending_speedwalls: VecDeque<nfs_world::speedwall::Progress>,
    /// Committed progress carried by its own cooldown creation section.
    /// Speedwall progress handed over with its outro-end section, by the
    /// section's stamp (`events::event_outro_done`, `flush_owned`).
    pub(super) speedwall_sections: BTreeMap<outbound::Stamp, nfs_world::speedwall::Progress>,
    /// The session's content count once the last queued Speedwall progress
    /// has been sent. Until then the event step waits, so the participant's
    /// leave and its game-mode deletion cannot overtake a progress that still
    /// waits in the session behind earlier notifications (E1288: official
    /// registry 93 in the outro-end frame, before the mode deletion, 7 of 7).
    pub(super) speedwall_unsent: Option<usize>,
    /// Completion handoffs awaiting a current owned binding snapshot.
    pending_binding_refreshes: VecDeque<(u64, u16)>,
    /// Garage returns whose teardown and staging wait for their world time.
    pending_returns: VecDeque<returning::PendingReturn>,
    /// World ms until which the client's calls are logged (a return began).
    return_trace_until: u64,
    /// Sections waiting in the world session's replication queue, set by the
    /// world loop before each scoring advance (E923: periodic scoring
    /// sections kept that queue at 31 of 32 entries all session and held
    /// every later section, garage-return events included, for ~2.6 s).
    pub(in crate::net) session_backlog: usize,
    /// The world tick the time-driven state last advanced to (see `next_world_tick`).
    world_tick: Option<u64>,
    glass: crate::glass::Glass,
    customization: crate::customization_timer::Timers,
    driving_time: crate::driving_timer::Timers,
    pub(in crate::net) world_ms: u64,
    /// Socket receive time of the datagram whose frames are being handled,
    /// set by the world loop around `Host::receive`; `None` between datagrams.
    pub(in crate::net) received_ms: Option<u64>,
    vehicle_reports: nfs_world::vehicle_reports::Reports,
    traffic_reports: nfs_world::vehicle_reports::Reports,
    trigger_volumes: nfs_world::trigger_volumes::Volumes,
    world_activation: Option<nfs_world::world_activation::Activation>,
    sequences: Option<nfs_world::sequences::Sequences>,
    /// Arrive sequences after garage exit (optional sequence content).
    arrivals: Option<nfs_world::arrival::Arrivals>,
    selected_destinations: destinations::State,
    returns: Option<nfs_world::arrival::Arrivals>,
    crashes: Option<nfs_world::crash::Crashes>,
    inventory: Option<Inventory>,
    equipment: equipment::State,
    garage_commands: VecDeque<GarageRequest>,
    logic: Option<std::sync::Arc<crate::garage_logic::GarageLogic>>,
    logic_ghosts: BTreeMap<u16, BTreeMap<u16, u16>>,
    logic_vehicles_fired: BTreeSet<u16>,
    free_roam_presented: BTreeSet<u16>,
    scoring: Option<std::sync::Arc<crate::scoring::Content>>,
    scoring_state: scoring::State,
    events: Option<std::sync::Arc<crate::event_logic::catalog::Catalog>>,
    event_state: events::State,
    /// RECORDED INPUT of a replay (`crate::peers`): the count of what the
    /// server did with other players' actions it was given.
    peer_tally: crate::peers::Tally,
    /// What this connection's player did that the other seated connections
    /// are told (`crate::peers::Hub`), until the world loop takes it.
    own_peer_actions: Vec<crate::peers::Action>,
    event_discovery: events::discovery::State,
    /// The intro participant's world volume memberships (E1194).
    world_volumes: prologue::volumes::State,
    /// Last participant-in-game-mode notification values sent per intro
    /// participant and notification (prologue content order).
    mode_notified: BTreeMap<(u16, usize), bool>,
    /// Rich Presence logics per participant (`crate::presence`).
    presence: presence::Lane,
    /// The hosted police pursuit (#409, `crate::pursuit`).
    pursuit: pursuits::Lane,
    /// Tutorial logics per participant (`crate::tutorials`).
    tutorials: BTreeMap<u16, crate::tutorials::Session>,
    /// Last driven-distance sample per participant (position, seconds).
    tutorial_samples: BTreeMap<u16, ([f64; 3], f64)>,
    /// Last reported inside value per participant and assigned volume.
    activity_inside: activities::Inside,
    /// Participants whose client reported a licence this session.
    licence_reported: BTreeSet<u16>,
    /// A normal garage exit's Alive Enter, held until the event lane has
    /// subscribed the participant (official E912 75.249-76.538 s), with the
    /// time it was held.
    held_alive: BTreeMap<u16, (nfs_world::participants::HostRpc, u64)>,
    /// When a held Alive was released: its free-roam presentation waits for
    /// the participant's world memberships (official E912 78.037 s).
    alive_released_ms: BTreeMap<u16, u64>,
    /// Chapter notification values sent per participant.
    chapter_sent: BTreeMap<u16, crate::chapter_notifications::Sent>,
    /// The intro objectives' (active, completed) at the last chapter pass.
    chapter_objectives: Option<BTreeMap<u64, (bool, bool)>>,
    /// Last logged waiting-sequence readiness per participant.
    sequence_readiness: BTreeMap<u16, nfs_world::sequences::Readiness>,
    /// Participants in an owned event: free-roam scoring is retired meanwhile.
    event_suspended: BTreeSet<u16>,
    /// The session's replication clock origin, set by the world loop each pass.
    pub(in crate::net) replication_origin_ms: Option<u64>,
    pub(super) pending_content: VecDeque<nfs_world::content::Message>,
    /// Sections, notifications and entries in production order (E1282).
    pub(super) outbound: outbound::Outbound,
    /// The event step's last emission of entries or Speedwall progress: the
    /// next step waits only for that output, not for unrelated backlog.
    event_barrier: Option<outbound::Stamp>,
    /// How many full event steps ran (`Pass::Full`): the world loop runs
    /// one per tick (tests only).
    #[cfg(test)]
    pub(in crate::net) full_event_passes: u64,
    /// World activation waits for the output queued before it was first due.
    activation_barrier: Option<outbound::Stamp>,
    /// Stamp of the last notification reported as waiting too long, and how
    /// many were reported.
    long_wait: (Option<outbound::Stamp>, usize),
    /// Refusals per refusing site, for the close and timing logs.
    refusals: BTreeMap<RefusalSite, RefusalCount>,
    /// Story presentation waiting for its triggering state output to publish.
    pending_intro_presentation: VecDeque<nfs_world::participants::HostRpc>,
    /// How long the prologue's movie step and its presentation release have
    /// been held (reported once per wait past one second).
    movie_hold: prologue::presentation::Hold,
    presentation_hold: prologue::presentation::Hold,
    unsupported_rpcs: usize,
    unsupported_logic: usize,
    unsupported: crate::diagnostics::Unsupported<diagnostics::Route>,
    refused: usize,
    last_error: Option<replication::Error>,
}
/// One host Fire per installed debug-print Hide on the main progression root
/// ghost, in installed order; each must encode.
fn debug_hide_fires(
    ghost: u16,
    hides: &[(u32, u32)],
) -> Result<Vec<nfs_world::participants::HostRpc>, replication::Error> {
    hides
        .iter()
        .map(|&(bus, ordinal)| {
            let fire = nfs_world::logic::Fire {
                events: nfs_world::logic::Events::one(ordinal),
                player: None,
                target: nfs_world::logic::EntityRef { ghost, entity: bus },
            };
            fire.encode().map_err(|_| replication::Error::Shape)?;
            Ok(nfs_world::participants::HostRpc::Event(fire))
        })
        .collect()
}
impl std::fmt::Debug for PlayerListener {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerListener")
            .field("stats", &self.stats)
            .field("objects", &self.players.objects().len())
            .field("pending", &self.outbound.sections.len())
            .field("pending_entries", &self.outbound.entries.len())
            .field("enabled_launchers", &self.launchers.enabled_count())
            .field("participants", &self.participants)
            .field("progression", &self.progression.is_some())
            .field("pending_rpcs", &self.outbound.rpcs.len())
            .field("unsupported_rpcs", &self.unsupported_rpcs)
            .field("unsupported_logic", &self.unsupported_logic)
            .field("refused", &self.refused)
            .field("refusals", &self.refusals)
            .field(
                "performance_profile_received",
                &self.performance_profile.is_some(),
            )
            .field("last_error", &self.last_error)
            .finish()
    }
}
/// `next` merged into a snapshot `tail` the way the host coalesces its queue
/// tail, when both are snapshot sections and the result still fits a frame.
fn coalesced(tail: Option<&Section>, next: &Section) -> Option<Section> {
    let combined = nfs_world::session::combine_snapshots(tail?, next)?;
    entry_admitted(&combined, &[]).then_some(combined)
}
/// Whether the session admits this entry once queued, measured as the
/// session measures it (timestamp included).
pub(super) fn entry_admitted(
    section: &Section,
    calls: &[nfs_world::participants::HostRpc],
) -> bool {
    nfs_world::session::queued_replication_bits(section, calls)
        .is_ok_and(|bits| bits <= nfs_world::session::MAX_REPLICATION_FRAME_BITS)
}
/// Take the leading calls that still fit `section` as one entry (a reply
/// group carries at most fifteen).
pub(super) fn fitting_calls(
    section: &Section,
    remaining: &mut &[nfs_world::participants::HostRpc],
) -> Vec<nfs_world::participants::HostRpc> {
    let mut chunk = Vec::new();
    while let Some((call, tail)) = remaining.split_first() {
        if chunk.len() >= 15 {
            break;
        }
        chunk.push(*call);
        if !entry_admitted(section, &chunk) {
            chunk.pop();
            break;
        }
        *remaining = tail;
    }
    chunk
}

/// One entry as entries the session admits: the section with the leading
/// calls that fit, then call-only entries for the rest, in order.
/// Presentation adds calls to entries after they were sized (E1191: a
/// fifteen-call garage completion became eighteen and closed the world).
pub(super) fn admitted_entries(
    section: Section,
    calls: Vec<nfs_world::participants::HostRpc>,
) -> Result<Vec<(Section, Vec<nfs_world::participants::HostRpc>)>, replication::Error> {
    if entry_admitted(&section, &calls) {
        return Ok(vec![(section, calls)]);
    }
    if !entry_admitted(&section, &[]) {
        return Err(replication::Error::Bound);
    }
    let mut remaining = calls.as_slice();
    let chunk = fitting_calls(&section, &mut remaining);
    let mut entries = vec![(section, chunk)];
    while !remaining.is_empty() {
        let section = returning::empty_section();
        let chunk = fitting_calls(&section, &mut remaining);
        if chunk.is_empty() {
            return Err(replication::Error::Bound);
        }
        entries.push((section, chunk));
    }
    defer_deletions(&mut entries);
    Ok(entries)
}

/// An entry's calls run before its section's deletions, but a later entry's
/// calls run after them: the session refuses a call naming an object an
/// earlier entry deleted (UnknownObject). Deletions a later call names move
/// to the last entry, or to a deletion-only entry after it when the last one
/// would no longer be admitted.
pub(super) fn defer_deletions(entries: &mut Vec<(Section, Vec<nfs_world::participants::HostRpc>)>) {
    let Some(last) = entries.len().checked_sub(1) else {
        return;
    };
    let mut moved = Vec::new();
    for index in 0..last {
        let later: BTreeSet<u16> = entries[index + 1..]
            .iter()
            .flat_map(|(_, calls)| calls.iter().flat_map(|call| call.objects()))
            .collect();
        let (keep, defer): (Vec<u16>, Vec<u16>) = entries[index]
            .0
            .deleted
            .iter()
            .partition(|id| !later.contains(id));
        entries[index].0.deleted = keep;
        moved.extend(defer);
    }
    if moved.is_empty() {
        return;
    }
    let (section, calls) = &mut entries[last];
    let before = section.deleted.len();
    section.deleted.extend(&moved);
    if !entry_admitted(section, calls) {
        section.deleted.truncate(before);
        let mut deletions = returning::empty_section();
        deletions.deleted = moved;
        entries.push((deletions, Vec::new()));
    }
}

/// Put a garage-entry revoke of the garage-zone (SpawnPoints) assignment in
/// the entry that deletes the world car `car` (SpawnPoints SPEC C1: the
/// official host revokes in the world car's deletion frame). It closes that
/// entry's calls when it still fits there. When that entry is full, the
/// car's deletion leaves it and goes last with the revoke alone, as the
/// official intro garage entry splits them: the fifteen-call chain with the
/// entry sequence's deletion at career 298.018 s, the car's deletion with
/// the revoke 99 ms later at 298.117 s (E1288). Appending the revoke as a
/// sixteenth call sent it in a later call-only entry, after the car's
/// deletion. Entries are unchanged without a revoke.
pub(super) fn with_world_car_revoke(
    mut entries: Vec<(Section, Vec<nfs_world::participants::HostRpc>)>,
    car: u16,
    revoke: Option<nfs_world::participants::HostRpc>,
) -> Result<Vec<(Section, Vec<nfs_world::participants::HostRpc>)>, replication::Error> {
    let Some(revoke) = revoke else {
        return Ok(entries);
    };
    let Some((section, calls)) = entries
        .iter_mut()
        .find(|(section, _)| section.deleted.contains(&car))
    else {
        tracing::error!(
            world_car = car,
            "garage-zone revoke refused: no entry deletes the world car"
        );
        return Err(replication::Error::UnknownObject);
    };
    calls.push(revoke);
    if entry_admitted(section, calls) {
        return Ok(entries);
    }
    calls.pop();
    section.deleted.retain(|&id| id != car);
    let mut deletion = returning::empty_section();
    deletion.deleted = vec![car];
    let calls = vec![revoke];
    if !entry_admitted(&deletion, &calls) {
        return Err(replication::Error::Bound);
    }
    entries.push((deletion, calls));
    Ok(entries)
}
impl PlayerListener {
    /// What the world loop is carrying, for its periodic timing summary:
    /// traffic and rival participants, AI and player scoring sessions, world
    /// cars, and the sections, entries and calls still waiting to be flushed.
    pub(in crate::net) fn loop_load(&self) -> LoopLoad {
        let (pending, pending_entries, pending_rpcs) = self.outbound.len();
        let (oldest_rpc_ms, oldest_entry_ms) = self.outbound.oldest_age_ms(self.world_ms);
        LoopLoad {
            traffic: self.traffic_population.as_ref().map_or(0, |p| p.count()),
            rivals: self.rival_population.as_ref().map_or(0, |p| p.count()),
            ai_scoring: self.scoring_state.ai.len(),
            scoring: self.scoring_state.live.len(),
            world_cars: self.world_cars.len(),
            pending,
            pending_entries,
            pending_rpcs,
            oldest_rpc_ms,
            oldest_entry_ms,
        }
    }

    /// Refusals per refusing site, for the world loop's timing summary.
    pub(in crate::net) fn refusals(&self) -> &BTreeMap<RefusalSite, RefusalCount> {
        &self.refusals
    }

    /// Queue entries for the world flush. The flush refuses an entry the
    /// session does not admit and closes the world (E1186, E1188), so each
    /// entry is measured here, where its producer is still known: test builds
    /// fail at the producer, release builds log it before the flush refuses it.
    #[track_caller]
    pub(super) fn queue_entries(
        &mut self,
        entries: impl IntoIterator<Item = (Section, Vec<nfs_world::participants::HostRpc>)>,
    ) {
        for (section, calls) in entries {
            if !entry_admitted(&section, &calls) {
                let producer = std::panic::Location::caller();
                let bits = nfs_world::session::queued_replication_bits(&section, &calls);
                if cfg!(debug_assertions) {
                    panic!(
                        "entry from {producer} is not admitted by the session \
                         ({bits:?} bits, {} records, {} calls)",
                        section.records.len(),
                        calls.len()
                    );
                }
                tracing::error!(
                    connection = self.unsupported.connection(),
                    %producer,
                    ?bits,
                    limit = nfs_world::session::MAX_REPLICATION_FRAME_BITS,
                    records = section.records.len(),
                    calls = calls.len(),
                    "owned entry exceeds the session frame; the flush will refuse it and close the world"
                );
            }
            self.outbound.push_entry((section, calls));
        }
    }

    pub(super) fn purchase_ready(&self) -> bool {
        self.inventory.is_some()
            && self.persistent.is_some()
            && self.bank_notification(0).is_ok_and(|reply| reply.is_some())
    }

    fn bank_notification(
        &self,
        amount: u32,
    ) -> Result<Option<nfs_world::participants::HostRpc>, replication::Error> {
        let Some(bank) = self.roles.as_ref().and_then(|roles| roles.bank) else {
            return Ok(None);
        };
        let scene = self
            .players
            .objects()
            .scene(bank.scene)
            .ok_or(replication::Error::UnknownObject)?;
        let Some(replication::Initial::SubLevel { fields, .. }) =
            self.players.objects().get(scene).map(|o| &o.initial)
        else {
            return Err(replication::Error::TypeMismatch);
        };
        let rpc = fields
            .get(bank.serializer)
            .and_then(replication::sublevel::Initial::rpc)
            .ok_or(replication::Error::TypeMismatch)?;
        Ok(Some(nfs_world::participants::HostRpc::Bank(
            nfs_world::bank::Balance {
                endpoint: nfs_world::participants::Endpoint {
                    scene,
                    selector: rpc.selector,
                    serial: rpc.serial,
                },
                amount,
            },
        )))
    }

    /// A purchase adds a leaf or promotes a purchasable leaf in place, without
    /// equipping it or replacing a live car. ItemBuilder owns that transition.
    /// Other persistent game tables and previously owned records stay identical.
    pub(super) fn purchased_inventory(
        &mut self,
        garage: [Option<u64>; 5],
        persistent: Option<std::sync::Arc<crate::persistent::Loaded>>,
        items: std::sync::Arc<nfs_world::items::Collection>,
    ) -> Result<(), replication::Error> {
        let old = self.inventory.as_ref().ok_or(replication::Error::Shape)?;
        let before = self.persistent.as_ref().ok_or(replication::Error::Shape)?;
        let after = persistent.as_ref().ok_or(replication::Error::Shape)?;
        let slots = nfs_world::garage::Slots::new(garage)?;
        if slots != old.slots
            || after.garage() != garage
            || after.generation() < before.generation()
            || after.tables() != before.tables()
            || after.stores() != before.stores()
            || !purchases::valid_refresh(&old.items, &items)
        {
            return Err(replication::Error::Shape);
        }
        let reply = self
            .bank_notification(after.balance().0)?
            .ok_or(replication::Error::Unsupported)?;
        if self.outbound.rpcs.len() >= nfs_world::session::MAX_RPC_QUEUE {
            return Err(replication::Error::Bound);
        }
        let inventory = Inventory { slots, items };
        if let Some(population) = &mut self.population {
            population.refresh_inventory(
                &self.players,
                HOST_SELECTOR as u8,
                self.persona,
                old,
                &inventory,
            )?;
        }
        self.inventory = Some(inventory);
        self.persistent = persistent;
        self.outbound.push_rpc(reply);
        Ok(())
    }

    pub(super) fn inventory_with_items(
        &mut self,
        garage: [Option<u64>; 5],
        persistent: Option<std::sync::Arc<crate::persistent::Loaded>>,
        items: Option<std::sync::Arc<nfs_world::items::Collection>>,
    ) -> Result<(), replication::Error> {
        if persistent.as_ref().is_some_and(|p| p.garage() != garage)
            || self
                .persistent
                .as_ref()
                .is_some_and(|old| persistent.as_ref() != Some(old))
        {
            return Err(replication::Error::Shape);
        }
        let mut participants = self.participants.clone();
        let mut players = self.players.clone();
        let mut population = self.population.clone();
        let mut garage_presence = self.garage_presence.clone();
        let mut launchers = self.launchers.clone();
        let mut sequences = self.sequences.clone();
        let mut logic_ghosts = self.logic_ghosts.clone();
        let inventory = items
            .map(|items| {
                nfs_world::garage::Slots::new(garage).map(|slots| Inventory { slots, items })
            })
            .transpose()?;
        if self.inventory.as_ref().is_some_and(|old| {
            inventory
                .as_ref()
                .is_none_or(|new| old.slots != new.slots || old.items != new.items)
        }) {
            return Err(replication::Error::Unsupported);
        }
        participants.set_garage(garage)?;
        let mut replies = Self::loaded_replies(&mut participants, persistent.as_deref(), |id| {
            self.players
                .owns_participant(HOST_SELECTOR as u8, self.persona, id)
        });
        let mut sections = Vec::new();
        if let (Some(progression), Some(loaded)) = (&self.progression, persistent.as_deref()) {
            let (spawned, chain) = self.progress(
                progression,
                &mut players,
                &mut participants,
                loaded,
                &mut logic_ghosts,
            )?;
            sections = spawned;
            replies.extend(chain);
        }
        sections.extend(Self::start_sequences(
            &mut players,
            &participants,
            sequences.as_mut(),
            self.persona,
        )?);
        let spawned = Self::populate(
            &mut players,
            &participants,
            population.as_mut(),
            inventory.as_ref(),
            self.vehicles.as_deref(),
            self.persona,
        )?;
        sections.extend(spawned.sections);
        replies.extend(Self::garage_presence(
            self.roles.as_ref(),
            &players,
            &spawned.replies,
            &mut garage_presence,
            self.persona,
        )?);
        let mut logic_vehicles_fired = self.logic_vehicles_fired.clone();
        let vehicle_events = Self::vehicle_events(
            self.logic.as_deref(),
            &mut players,
            self.persona,
            &spawned.replies,
            &mut logic_ghosts,
            &mut logic_vehicles_fired,
        )?;
        replies.extend(spawned.replies);
        replies.extend(vehicle_events);
        Self::bind_progression_launchers(
            self.progression.as_deref(),
            &players,
            &sections,
            &mut launchers,
            self.persona,
        )?;
        let scene_membership = self.stage_scene_membership(&mut players, &mut participants)?;
        sections.extend(prologue::movies::sections(
            scene_membership.records,
            scene_membership.deleted,
        )?);
        if spawned.messages.len() > MAX_PENDING.saturating_sub(self.pending_content.len())
            || replies.len() > nfs_world::session::MAX_RPC_QUEUE - self.outbound.rpcs.len()
            || sections.len() > MAX_PENDING - self.outbound.sections.len()
        {
            return Err(replication::Error::Bound);
        }
        self.scene_membership = scene_membership.session;
        self.published_membership = scene_membership.published;
        self.participants = participants;
        self.launchers = launchers;
        self.players = players;
        self.persistent = persistent;
        self.population = population;
        self.garage_presence = garage_presence;
        self.sequences = sequences;
        self.inventory = inventory;
        self.logic_ghosts = logic_ghosts;
        self.logic_vehicles_fired = logic_vehicles_fired;
        self.pending_content.extend(spawned.messages);
        self.outbound.extend_rpcs(replies);
        self.outbound.extend_sections(sections);
        Ok(())
    }
    fn progress(
        &self,
        progression: &crate::progression::Content,
        players: &mut Players,
        participants: &mut nfs_world::participants::Lifecycle,
        loaded: &crate::persistent::Loaded,
        logic_ghosts: &mut BTreeMap<u16, BTreeMap<u16, u16>>,
    ) -> Result<(Vec<Section>, Vec<nfs_world::participants::HostRpc>), replication::Error> {
        use crate::progression::{Branch, dispatch, entities::SceneEndpoint, ready};
        let roles = self.roles.as_ref().ok_or(replication::Error::Unsupported)?;
        let persona = self.persona;
        let logic = self.logic.as_deref();
        let mut records = Vec::new();
        let mut replies = Vec::new();
        for participant in participants.waiting_progression() {
            if let Some(actor) = players.create_actor(HOST_SELECTOR as u8, persona, participant)? {
                records.push(actor);
            }
            let mut restored = progression
                .catalog
                .restore(loaded, progression.settings)
                .map_err(|_| replication::Error::Shape)?;
            let dispatched = dispatch(&mut restored).map_err(|_| replication::Error::Shape)?;
            let blueprint = players
                .objects()
                .scene(roles.progression)
                .ok_or(replication::Error::UnknownObject)?;
            // The main ghost's synced bools carry the committed values in
            // the creation's initial values (a restored TRUE included).
            let bools = synced_bools::evaluate(progression, loaded)
                .map(|b| b.values)
                .unwrap_or_default();
            let none = BTreeMap::new();
            let mut creations = Vec::new();
            for branch in [Branch::Main, Branch::Intro] {
                let creation = progression
                    .construction
                    .build_with_bools(
                        branch,
                        restored.branch(branch),
                        participant,
                        blueprint,
                        |key, index| {
                            players
                                .objects()
                                .scene_endpoint(key, index)
                                .map(|(ghost, selector)| SceneEndpoint { ghost, selector })
                        },
                        if branch == Branch::Main {
                            &bools
                        } else {
                            &none
                        },
                    )
                    .map_err(|_| replication::Error::Unsupported)?;
                creations.push(creation);
            }
            let spawned = players.spawn_entities(creations, progression.construction.content())?;
            // Branches spawn in order: the first record is the main root.
            let main_root = spawned.first().map(|r| r.id);
            records.extend(spawned);
            if !participants.begin_progression(participant) {
                return Err(replication::Error::Shape);
            }
            let restored_branches = [Branch::Main, Branch::Intro]
                .map(|b| dispatched.get(&b).is_some_and(|d| d.restored()));
            let activated: usize = dispatched.values().map(|d| d.activated.len()).sum();
            tracing::info!(
                participant,
                main_restored = restored_branches[0],
                intro_restored = restored_branches[1],
                activated,
                "progression restored; activation RPCs/events are not emitted"
            );
            if ready(&dispatched, progression.speed_list_bypass) {
                let binding = players
                    .bind_actor(roles.gameplay, HOST_SELECTOR as u8, persona, participant)?
                    .ok_or(replication::Error::Shape)?;
                let intro = self
                    .prologue
                    .as_ref()
                    .is_some_and(|content| content.active(&restored));
                replies.extend(if intro {
                    participants.enter_intro_with_actor(binding)?
                } else {
                    // The boot load enters BeginGarageState too (official
                    // E1026 37,989 ms): the composite gate is read there,
                    // from the mission's synced `Enabled` the creation above
                    // carries.
                    participants.set_composite_chapter(
                        participant,
                        garage_composite::enabled_in(progression, &bools),
                    );
                    participants.enter_garage_with_actor(binding)?
                });
                // After EnteredGame: hide every objective chapter's debug print
                // on the main root (official E1026 38.217 s and E912 33.641 s,
                // after their EnteredGame leave; E1249).
                if let Some(ghost) = main_root {
                    replies.extend(debug_hide_fires(ghost, &progression.debug_hides)?);
                }
                // The message managers restore the stored messages and report
                // themselves initiated (official E1026 36.220 s, E912 restores).
                if let Some(messages) = &progression.messages {
                    let rows = |manager: crate::messages::Manager| {
                        nfs_services::messages::rows(loaded.tables(), manager.table())
                            .map_err(|_| replication::Error::Shape)
                    };
                    replies.extend(messages.session_start(
                        players.objects(),
                        &rows(crate::messages::Manager::Normal)?,
                        &rows(crate::messages::Manager::Underground)?,
                        &messages.dynamic_rows(loaded)?,
                    )?);
                }
                // The notified tutorial seen values join the same flush
                // (E1026 36.220-36.319 s, E912 32.336 s).
                replies.extend(self.tutorial_notifications(players, loaded)?);
                if let Some(bank) = roles.bank {
                    let scene = players
                        .objects()
                        .scene(bank.scene)
                        .ok_or(replication::Error::UnknownObject)?;
                    let Some(replication::Initial::SubLevel { fields, .. }) =
                        players.objects().get(scene).map(|o| &o.initial)
                    else {
                        return Err(replication::Error::TypeMismatch);
                    };
                    let rpc = fields
                        .get(bank.serializer)
                        .and_then(replication::sublevel::Initial::rpc)
                        .ok_or(replication::Error::TypeMismatch)?;
                    replies.push(nfs_world::participants::HostRpc::Bank(
                        nfs_world::bank::Balance {
                            endpoint: nfs_world::participants::Endpoint {
                                scene,
                                selector: rpc.selector,
                                serial: rpc.serial,
                            },
                            amount: loaded.balance().0,
                        },
                    ));
                }
                if let Some(logic) = logic {
                    let ghosts = logic_ghosts.entry(participant).or_default();
                    if !ghosts.is_empty() {
                        return Err(replication::Error::DuplicateObject);
                    }
                    // The prologue gets the spawn logic its events address
                    // (official career start fade control 480 and 482; E1183,
                    // E1184) and the installed intro spawn logic, never the
                    // garage presentation.
                    let needs = if intro {
                        logic.intro_requires_reputation()
                    } else {
                        logic.requires_reputation()
                    };
                    let scores = needs
                        .then(|| {
                            crate::garage_logic::ReputationScores::load(loaded)
                                .map_err(|_| replication::Error::Shape)
                        })
                        .transpose()?;
                    let out = if intro {
                        logic.produce_intro_spawn_with_reputation(
                            players,
                            participant,
                            ghosts,
                            scores,
                        )?
                    } else {
                        logic.produce_with_reputation(
                            crate::garage_logic::Which::Spawn,
                            players,
                            participant,
                            ghosts,
                            scores,
                        )?
                    };
                    records.extend(out.records);
                    replies.extend(
                        out.events
                            .into_iter()
                            .map(nfs_world::participants::HostRpc::Event),
                    );
                }
            }
        }
        let sections = if records.is_empty() {
            Vec::new()
        } else {
            split_scenes(records, nfs_world::application::OUTBOUND_FRAME_BITS)?
        };
        Ok((sections, replies))
    }
    fn vehicle_events(
        logic: Option<&crate::garage_logic::GarageLogic>,
        players: &mut Players,
        persona: u64,
        replies: &[nfs_world::participants::HostRpc],
        logic_ghosts: &mut BTreeMap<u16, BTreeMap<u16, u16>>,
        fired: &mut BTreeSet<u16>,
    ) -> Result<Vec<nfs_world::participants::HostRpc>, replication::Error> {
        let Some(logic) = logic else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        let mut populated: BTreeMap<u16, Vec<u16>> = BTreeMap::new();
        for reply in replies {
            if let nfs_world::participants::HostRpc::Vehicle(v) = reply {
                populated.entry(v.participant).or_default().push(v.vehicle);
            }
        }
        for (participant, _) in populated {
            let Some(ghosts) = logic_ghosts.get_mut(&participant) else {
                continue;
            };
            if ghosts.is_empty() || !fired.insert(participant) {
                continue;
            }
            let produced = logic.produce(
                crate::garage_logic::Which::Vehicles,
                players,
                participant,
                ghosts,
            )?;
            out.extend(
                produced
                    .events
                    .into_iter()
                    .map(nfs_world::participants::HostRpc::Event),
            );
            if !players.owns_participant(HOST_SELECTOR as u8, persona, participant) {
                return Err(replication::Error::UnknownObject);
            }
        }
        Ok(out)
    }
    fn enter_logic(
        logic: &crate::garage_logic::GarageLogic,
        players: &mut Players,
        sequences: &nfs_world::sequences::Sequences,
        participant: u16,
        ghosts: &mut BTreeMap<u16, u16>,
    ) -> Result<(Vec<Section>, Vec<nfs_world::logic::Fire>), replication::Error> {
        let mut out = logic.produce(
            crate::garage_logic::Which::Entry,
            players,
            participant,
            ghosts,
        )?;
        if let Some(sequence) = sequences.ghost(participant) {
            players.remove_entities(&[sequence])?;
            out.deleted.push(sequence);
        }
        let mut sections = if out.records.is_empty() {
            vec![Section {
                float_bits: None,
                flag: false,
                deleted: Vec::new(),
                setup: None,
                records: Vec::new(),
            }]
        } else {
            split_scenes(out.records, nfs_world::application::OUTBOUND_FRAME_BITS)?
        };
        sections[0].deleted = out.deleted;
        Ok((sections, out.events))
    }
    fn loaded_replies(
        participants: &mut nfs_world::participants::Lifecycle,
        persistent: Option<&crate::persistent::Loaded>,
        connected: impl Fn(u16) -> bool,
    ) -> Vec<nfs_world::participants::HostRpc> {
        use nfs_world::participants::HostRpc;
        let mut replies: Vec<_> = participants
            .take_garage_bindings()
            .into_iter()
            .map(HostRpc::Garage)
            .collect();
        if persistent.is_some() {
            replies.extend(
                participants
                    .finish_persistent(connected)
                    .into_iter()
                    .map(HostRpc::Participant),
            );
        }
        replies
    }
    pub(super) fn take_file(&mut self, index: usize) -> Option<nfs_world::files::Completed> {
        self.stats.take_file(index)
    }
    pub(super) fn files_alive(&mut self, now: u64) -> bool {
        self.stats.files_alive(now) && self.messages.alive(now)
    }
    /// The next host teleport due by `world_ms`, oldest first. A world car's
    /// spawn assignment follows its teleport (`PendingSpawn`), so the
    /// teleport does not wait for it: the official host never assigns before
    /// the exit teleport's frame (E1288, seven decodes), and E845 disproved
    /// assignment-first ordering as the cause of the missing prompt. It
    /// follows the output produced before it was scheduled, not output
    /// produced since: waiting for empty queues let later inflow hold it
    /// (E1282).
    pub(super) fn due_teleport(&self, world_ms: u64) -> Option<nfs_world::teleport::Command> {
        let (at, command, barrier) = self.pending_teleports.front()?;
        if *at > world_ms
            || !self.outbound.passed(*barrier)
            || !self.pending_content.is_empty()
            || self
                .event_state
                .map_travel_car(command.participant)
                .is_some_and(|car| {
                    car != command.vehicle
                        || self.world_cars.get(&car) != Some(&(command.participant, true))
                })
            || (self
                .crashes
                .as_ref()
                .is_some_and(|c| c.relocating(command.participant))
                && self.session_backlog != 0)
        {
            return None;
        }
        let mut command = *command;
        if let Some(crashes) = &self.crashes
            && crashes.relocating(command.participant)
        {
            if !self.event_state.inputs.is_empty() {
                return None;
            }
            if !crashes.route_is_current(
                command.participant,
                self.event_state
                    .recovery_key(command.participant, command.vehicle),
            ) {
                command.speed = 0.;
                if let Some(destination) = crashes.fallback_destination(command.participant) {
                    command.position = destination.position;
                    command.basis = destination.basis;
                }
            }
        }
        Some(command)
    }
    /// Schedule a host teleport behind everything produced so far.
    #[cfg(test)]
    pub(super) fn push_teleport(&mut self, at: u64, command: nfs_world::teleport::Command) {
        let barrier = self.outbound.barrier();
        self.pending_teleports.push_back((at, command, barrier));
    }
    /// The due teleport, treated as sent at once (tests without a session).
    #[cfg(test)]
    pub(super) fn teleport_sent(&mut self) {
        self.teleport_queued(0);
    }
    /// The due teleport was queued in the session; it has been sent once the
    /// session's content count reaches `sent_through`. A spawn assignment
    /// waiting for this car's teleport is released then
    /// (`release_teleported_spawns`).
    pub(super) fn teleport_queued(&mut self, sent_through: usize) {
        let Some((_, command, _)) = self.pending_teleports.pop_front() else {
            return;
        };
        if let Some(spawn) = self.pending_spawns.iter_mut().find(|s| {
            s.sent_through.is_none()
                && s.vehicle == command.vehicle
                && s.notification.participant == command.participant
        }) {
            spawn.sent_through = Some(sent_through);
        }
        for calls in self.pending_teleport_calls.iter_mut().filter(|c| {
            c.sent_through.is_none()
                && c.vehicle == command.vehicle
                && c.participant == command.participant
        }) {
            calls.sent_through = Some(sent_through);
        }
        if let Some(crashes) = &mut self.crashes {
            crashes.relocation_sent(command.participant, command.vehicle);
        }
    }
    /// Queue the spawn assignments whose car teleport the session has sent
    /// (`content_sent`, the session's sent content count), oldest first, so
    /// they reach the session in the next pass and leave in the teleport's
    /// host frame or a later one, never before it. Runs before the pass's
    /// flush. Another car's unsent teleport holds back only its own
    /// assignment; a full notification queue retries on the next pass.
    pub(super) fn release_teleported_spawns(&mut self, content_sent: usize) {
        let mut index = 0;
        while let Some(&spawn) = self.pending_spawns.get(index) {
            if spawn
                .sent_through
                .is_none_or(|through| through > content_sent)
            {
                index += 1;
                continue;
            }
            if self.outbound.rpcs.len() >= nfs_world::session::MAX_RPC_QUEUE {
                break;
            }
            self.pending_spawns.remove(index);
            tracing::info!(
                participant = spawn.notification.participant,
                vehicle = spawn.vehicle,
                call = ?spawn.notification.call,
                "owned spawn point assigned after the car's teleport"
            );
            self.outbound
                .push_rpc(nfs_world::participants::HostRpc::Participant(
                    spawn.notification,
                ));
        }
        self.release_teleported_calls(content_sent);
    }
    /// Queue a Restart's held calls once its teleport has been sent, in the
    /// same way: they leave in the teleport's host frame or a later one
    /// (E994 run-02: the world AI Leaves one and two frames after the
    /// teleport, rows 7203 and 7208 against row 7197). A group moves whole,
    /// keeping its order; a full notification queue retries on the next pass.
    pub(super) fn release_teleported_calls(&mut self, content_sent: usize) {
        let mut index = 0;
        while let Some(calls) = self.pending_teleport_calls.get(index) {
            if calls
                .sent_through
                .is_none_or(|through| through > content_sent)
            {
                index += 1;
                continue;
            }
            if calls.calls.len()
                > nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.outbound.rpcs.len())
            {
                break;
            }
            let Some(calls) = self.pending_teleport_calls.remove(index) else {
                break;
            };
            tracing::info!(
                participant = calls.participant,
                vehicle = calls.vehicle,
                calls = calls.calls.len(),
                "restart's world AI leaves queued after the teleport"
            );
            self.outbound.extend_rpcs(calls.calls);
        }
    }
    /// Cars this connection's client simulates and reports movement for: the
    /// garage cars, then the world car (official E101 grants).
    pub(super) fn movement_objects(&self) -> BTreeSet<u16> {
        let mut objects = Self::ready_movement(
            self.players
                .owned_vehicles(HOST_SELECTOR as u8, self.persona),
            &self.world_cars,
        );
        objects.extend(self.delegated_ai(&self.players).keys());
        objects
    }
    fn delegated_ai(&self, players: &Players) -> BTreeMap<u16, u64> {
        let mut cars = self
            .traffic_population
            .as_ref()
            .map(|p| p.delegated(players, HOST_SELECTOR as u8, self.persona))
            .unwrap_or_default();
        if let Some(rivals) = &self.rival_population {
            cars.extend(rivals.delegated(players, HOST_SELECTOR as u8, self.persona));
        }
        cars.extend(self.event_state.delegated(players, self.persona));
        for (active, _, _) in self.intro_modes.values() {
            cars.extend(active.delegated(players));
        }
        cars
    }
    pub(super) fn new(persona: u64) -> Self {
        Self {
            stats: Accepting::default(),
            messages: frame::receive::Receiver::default(),
            // The PC client has one local slot per connection. Remote players
            // do not change this constructor context or share its inbound IDs.
            client_info: replication::client_info::State::new(1).expect("PC local slot context"),
            challenges: challenges::State::default(),
            recommendations: recommendations::State::default(),
            performance_profile: None,
            persona,
            roles: None,
            players: Players::default(),
            launchers: nfs_world::launchers::Launchers::default(),
            participants: nfs_world::participants::Lifecycle::default(),
            persistent: None,
            progression: None,
            prologue: None,
            scene_membership: None,
            published_membership: None,
            opening: crate::sequence_content::authored::Instances::default(),
            selection: crate::sequence_content::authored::Instances::default(),
            selection_execution: BTreeMap::new(),
            story_pending: VecDeque::new(),
            distance: driving_distance::State::default(),
            seen_points: map_points::State::default(),
            map_points_gate: map_points::Gate::default(),
            collectibles: collectibles::State::default(),
            activity_runs: activity_runs::State::default(),
            objective_timers: BTreeMap::new(),
            story_commit_ms: None,
            active_invitations: active_invitations::State::default(),
            synced_bools_generation: None,
            unlock_notifications: unlock_notifications::State::default(),
            intro_composites: BTreeMap::new(),
            garage_composites: BTreeMap::new(),
            intro_modes: BTreeMap::new(),
            intro_movies: BTreeMap::new(),
            narrative: crate::narrative::Session::default(),
            vehicles: None,
            population: None,
            traffic_content: None,
            traffic_population: None,
            police_items: None,
            traffic_failed: false,
            rival_content: None,
            rival_population: None,
            recorded_rivals: Vec::new(),
            rivals_failed: false,
            ai_random: crate::seeds::AiRandom::default(),
            optional_map_failures: [0; 3],
            police_map_failures: 0,
            sequence_fallbacks: [0; 3],
            scoring_failed: false,
            ai: crate::ai_settings::AiSettings::default(),
            garage_presence: nfs_world::garage::presence::Presence::default(),
            spawn_points: nfs_world::spawn_points::SpawnPoints::default(),
            level_poll: nfs_world::level_poll::LevelPoll::default(),
            world_cars: BTreeMap::new(),
            #[cfg(test)]
            test_car_power: None,
            deferred_deletions: BTreeMap::new(),
            pending_spawns: VecDeque::new(),
            pending_teleport_calls: VecDeque::new(),
            held_glass: BTreeMap::new(),
            spawn_settled: BTreeSet::new(),
            pending_settled: VecDeque::new(),
            pending_teleports: VecDeque::new(),
            pending_speedwalls: VecDeque::new(),
            speedwall_sections: BTreeMap::new(),
            speedwall_unsent: None,
            pending_binding_refreshes: VecDeque::new(),
            pending_returns: VecDeque::new(),
            return_trace_until: 0,
            session_backlog: 0,
            world_tick: None,
            arrivals: None,
            selected_destinations: Default::default(),
            returns: None,
            crashes: None,
            glass: crate::glass::Glass::default(),
            customization: crate::customization_timer::Timers::default(),
            driving_time: crate::driving_timer::Timers::default(),
            world_ms: 0,
            received_ms: None,
            vehicle_reports: nfs_world::vehicle_reports::Reports::default(),
            traffic_reports: nfs_world::vehicle_reports::Reports::default(),
            trigger_volumes: nfs_world::trigger_volumes::Volumes::default(),
            world_activation: None,
            sequences: None,
            inventory: None,
            equipment: equipment::State::default(),
            garage_commands: VecDeque::new(),
            logic: None,
            logic_ghosts: BTreeMap::new(),
            logic_vehicles_fired: BTreeSet::new(),
            free_roam_presented: BTreeSet::new(),
            scoring: None,
            scoring_state: scoring::State {
                trace: std::env::var_os("NFS_SCORING_TRACE").is_some(),
                ..scoring::State::default()
            },
            events: None,
            event_state: events::State::default(),
            peer_tally: crate::peers::Tally::default(),
            own_peer_actions: Vec::new(),
            event_discovery: events::discovery::State::default(),
            world_volumes: prologue::volumes::State::default(),
            mode_notified: BTreeMap::new(),
            presence: presence::Lane::default(),
            pursuit: pursuits::Lane::default(),
            tutorials: BTreeMap::new(),
            tutorial_samples: BTreeMap::new(),
            activity_inside: BTreeMap::new(),
            licence_reported: BTreeSet::new(),
            held_alive: BTreeMap::new(),
            alive_released_ms: BTreeMap::new(),
            chapter_sent: BTreeMap::new(),
            chapter_objectives: None,
            sequence_readiness: BTreeMap::new(),
            event_suspended: BTreeSet::new(),
            replication_origin_ms: None,
            pending_content: VecDeque::new(),
            outbound: outbound::Outbound::default(),
            event_barrier: None,
            #[cfg(test)]
            full_event_passes: 0,
            activation_barrier: None,
            long_wait: (None, 0),
            refusals: BTreeMap::new(),
            pending_intro_presentation: VecDeque::new(),
            movie_hold: prologue::presentation::Hold::default(),
            presentation_hold: prologue::presentation::Hold::default(),
            unsupported_rpcs: 0,
            unsupported_logic: 0,
            unsupported: crate::diagnostics::Unsupported::new("world", 0),
            refused: 0,
            last_error: None,
        }
    }

    pub(super) fn with_progression(
        mut self,
        progression: Option<std::sync::Arc<crate::progression::Content>>,
    ) -> Self {
        self.progression = progression;
        self
    }
    pub(super) fn with_vehicles(mut self, vehicles: Option<std::sync::Arc<GarageContent>>) -> Self {
        self.vehicles = vehicles;
        self
    }
    pub(super) fn with_traffic(
        mut self,
        content: Option<std::sync::Arc<nfs_content::traffic::Content>>,
        inventory: Option<&super::InventoryProfile>,
    ) -> Self {
        self.police_items =
            inventory.and_then(|items| Some((items.item_catalog(), items.vehicle_parts()?)));
        self.traffic_content = content;
        self
    }
    pub(super) fn with_ai_settings(mut self, ai: crate::ai_settings::AiSettings) -> Self {
        self.ai = ai;
        self
    }
    /// New player-chosen amounts while the session runs. Populations read
    /// them on their next tick: more traffic fills in at the spawn pacing,
    /// less lets cars retire as they leave the retain range, and a lower
    /// rival count retires rivals only where no car is shown. The event map
    /// reads the open-events setting on its next pass
    /// (`events::discovery`): events appear or go as their unlock
    /// notifications change, like a REP level change.
    pub(super) fn set_ai_settings(&mut self, ai: crate::ai_settings::AiSettings) {
        self.ai = ai;
        if let Some(traffic) = &mut self.traffic_population {
            traffic.set_traffic_percent(ai.traffic_percent());
        }
        if let Some(rivals) = &mut self.rival_population {
            rivals.set_limit(ai.rival_limit());
        }
    }
    pub(super) fn with_arrivals(mut self, arrivals: Option<nfs_world::arrival::Arrivals>) -> Self {
        self.arrivals = arrivals;
        self
    }
    pub(super) fn with_ai_random(mut self, random: crate::seeds::AiRandom) -> Self {
        self.ai_random = random;
        self
    }
    pub(super) fn with_rivals(
        mut self,
        content: Option<std::sync::Arc<crate::rival_content::Content>>,
    ) -> Self {
        self.rival_content = content;
        self
    }
    /// RECORDED INPUT of a replay: the official host's roadblock decisions
    /// ([`crate::pursuit::roadblocks::recorded`]); `None` leaves the world
    /// loop on its own roll.
    pub(super) fn with_recorded_roadblocks(
        mut self,
        decisions: Option<std::sync::Arc<crate::pursuit::roadblocks::recorded::Decisions>>,
    ) -> Self {
        self.pursuit.recorded_roadblocks =
            decisions.map(crate::pursuit::roadblocks::recorded::Replay::new);
        self
    }
    /// RECORDED INPUT of a replay: the official host's locator at a teleport
    /// location's first use (`destinations::State::recorded`).
    pub(super) fn with_recorded_locators(
        mut self,
        locators: Option<&[crate::net::RecordedLocator]>,
    ) -> Self {
        self.selected_destinations
            .recorded(locators.unwrap_or_default());
        self
    }
    pub(super) fn with_returns(mut self, returns: Option<nfs_world::arrival::Arrivals>) -> Self {
        self.returns = returns;
        self
    }
    pub(super) fn with_crashes(mut self, crashes: Option<nfs_world::crash::Crashes>) -> Self {
        self.crashes = crashes;
        self
    }
    pub(super) fn with_prologue(
        mut self,
        content: Option<std::sync::Arc<crate::prologue::Content>>,
    ) -> Self {
        self.prologue = content;
        self
    }
    fn stage_scene_membership(
        &self,
        players: &mut Players,
        participants: &mut nfs_world::participants::Lifecycle,
    ) -> Result<crate::prologue::membership::Staged, replication::Error> {
        crate::prologue::membership::stage(
            self.prologue
                .as_ref()
                .and_then(|content| content.membership.as_ref()),
            self.scene_membership.as_ref(),
            self.published_membership.as_ref(),
            players,
            (HOST_SELECTOR as u8, self.persona),
            participants,
        )
    }
    pub(super) fn with_sequences(
        mut self,
        sequences: Option<nfs_world::sequences::Sequences>,
    ) -> Self {
        self.sequences = sequences;
        self
    }
    pub(super) fn with_garage_logic(
        mut self,
        logic: Option<std::sync::Arc<crate::garage_logic::GarageLogic>>,
    ) -> Self {
        self.logic = logic;
        self
    }
    pub(super) fn initialize_world(
        &mut self,
        content: &crate::content::WorldContent,
    ) -> Result<(), replication::Error> {
        // Logics another owner creates leave the authored garage batches:
        // the scene presentation and the tutorials.
        let mut owned: BTreeSet<_> = self
            .prologue
            .as_ref()
            .and_then(|content| content.membership.as_ref())
            .map(|content| content.assets().collect())
            .unwrap_or_default();
        if let Some(tutorials) = self.progression.as_ref().and_then(|p| p.tutorials.as_ref()) {
            owned.extend(tutorials.0.assets());
        }
        let logic = match &self.logic {
            Some(logic) if !owned.is_empty() => {
                Some(std::sync::Arc::new(logic.without_assets(&owned)?))
            }
            _ => self.logic.clone(),
        };
        use nfs_protocol::world::rpc::Serial;
        use nfs_world::content::bindings::Bindings;
        use replication::sublevel::{Rpc, genesis};
        let roles = content
            .roles
            .as_ref()
            .ok_or(replication::Error::Unsupported)?;
        roles.validate().map_err(|_| replication::Error::Shape)?;
        if content.level.level != roles.level {
            return Err(replication::Error::Unsupported);
        }
        if self.outbound.sections.len() >= MAX_PENDING {
            return Err(replication::Error::Bound);
        }
        let messages = content.generate().map_err(|_| replication::Error::Shape)?;
        let population = self
            .vehicles
            .as_ref()
            .map(|_| Population::new(&messages))
            .transpose()?;
        let bindings = Bindings::from_messages(&messages).map_err(|_| replication::Error::Shape)?;
        let traffic_population = self
            .traffic_content
            .as_ref()
            .map(|content| {
                crate::traffic_content::population::Population::new(bindings.clone(), content)
                    .map(|p| p.with_traffic_percent(self.ai.traffic_percent()))
            })
            .transpose()?;
        let rival_population = self
            .rival_content
            .as_ref()
            .map(|content| {
                if population.is_none() {
                    return Err(replication::Error::Shape);
                }
                crate::rival_content::population::Population::new(&bindings, content.clone())
                    .map(|p| p.with_limit(self.ai.rival_limit()))
            })
            .transpose()?;
        let rpc = Rpc {
            selector: 0,
            serial: Serial::new(0).ok_or(replication::Error::Shape)?,
        };
        let profiles = content
            .scene_profiles
            .as_ref()
            .ok_or(replication::Error::Unsupported)?;
        let mut scenes = genesis::tree(rpc, &bindings, profiles, &roles.traffic)?;
        if let Some(spots) = self
            .progression
            .as_ref()
            .and_then(|p| p.collectibles.as_ref())
        {
            spots.set_scene_totals(&mut scenes)?;
        }
        let mut players = self.players.clone();
        let mut records = players.create_scene_tree(scenes, profiles)?;
        if let Some(spawners) = &content.garage_spawners {
            if spawners.scene != roles.garage {
                return Err(replication::Error::Shape);
            }
            records.extend(players.spawn_scene_spawners(
                spawners.scene,
                spawners.count,
                &spawners.indices,
            )?);
        }
        records.extend(players.enable_player_manager()?);
        let mut launchers = self.launchers.clone();
        if let Some(catalog) = &content.launchers {
            launchers.bind(&records, catalog)?;
        }
        let mut participants = self.participants.clone();
        participants.bind(&records, roles.gameplay, roles.startup)?;
        if self.prologue.is_some() && !participants.bind_intro(&records, roles.startup)? {
            return Err(replication::Error::UnknownObject);
        }
        match participants.bind_exit(&records, roles.startup, roles.garage) {
            Ok(true) => {}
            Ok(false) => tracing::info!("garage exit scenes absent; garage exit stays unsupported"),
            Err(error) => {
                tracing::warn!(
                    ?error,
                    "garage exit endpoints unbound; garage exit stays unsupported"
                )
            }
        }
        let mut spawn_points = nfs_world::spawn_points::SpawnPoints::default();
        if self.returns.is_some() {
            use crate::garage_logic::Which;
            if self.logic.as_ref().is_some_and(|logic| {
                [Which::ReturnRequested, Which::Returning, Which::Returned]
                    .into_iter()
                    .all(|phase| logic.has(phase))
            }) && self.sequences.is_some()
                && self.vehicles.is_some()
            {
                participants.bind_return(&records, roles.startup)?;
            } else {
                tracing::warn!(
                    "garage return presentation or loading content absent; return stays unsupported"
                );
            }
        }
        match roles
            .spawn_points
            .map(|key| spawn_points.bind(&records, key))
        {
            Some(Ok(true)) => {}
            None | Some(Ok(false)) => {
                tracing::info!("SpawnPoints scene absent; world spawns stay unsupported")
            }
            Some(Err(error)) => {
                tracing::warn!(
                    ?error,
                    "SpawnPoints endpoints unbound; world spawns stay unsupported"
                )
            }
        }
        let mut level_poll = nfs_world::level_poll::LevelPoll::default();
        match level_poll.bind(&records, roles.gameplay) {
            Ok(true) => {}
            Ok(false) => tracing::info!("level root absent; level poll stays unsupported"),
            Err(error) => {
                tracing::warn!(
                    ?error,
                    "level poll endpoint unbound; poll stays unsupported"
                )
            }
        }
        let mut trigger_volumes = self.trigger_volumes.clone();
        trigger_volumes.bind(&records)?;
        let world_activation = roles
            .free_roam
            .as_ref()
            .map(|catalog| nfs_world::world_activation::Activation::bind(&records, catalog))
            .transpose()?;
        let mut sections = split_scenes(records, nfs_world::application::OUTBOUND_FRAME_BITS)?;
        let scene_membership = self.stage_scene_membership(&mut players, &mut participants)?;
        sections.extend(prologue::movies::sections(
            scene_membership.records,
            scene_membership.deleted,
        )?);
        if sections.len() > MAX_PENDING - self.outbound.sections.len() {
            return Err(replication::Error::Bound);
        }
        self.logic = logic;
        self.scene_membership = scene_membership.session;
        self.published_membership = scene_membership.published;
        self.players = players;
        self.launchers = launchers;
        self.participants = participants;
        self.spawn_points = spawn_points;
        self.level_poll = level_poll;
        self.trigger_volumes = trigger_volumes;
        self.world_activation = world_activation;
        self.outbound.extend_sections(sections);
        self.population = population;
        self.traffic_population = traffic_population;
        self.rival_population = rival_population;
        self.roles = Some(roles.clone());
        Ok(())
    }
}

impl Listener for PlayerListener {
    fn frame(&mut self, queued: Queued<'_>) -> bool {
        let mut parsed = match self.stats.parse(queued) {
            Ok(parsed) => parsed,
            Err(error) => {
                self.diagnose_decode(error);
                return self.stats.invalid();
            }
        };
        let client_info = match self.prepare_client_info(queued.data, &mut parsed) {
            Ok(next) => next,
            Err(()) => return self.stats.invalid(),
        };
        let files = match self.stats.file_transition(&parsed) {
            Ok(files) => files,
            Err(error) => {
                self.diagnose_decode(frame::Error::File(error));
                return self.stats.invalid();
            }
        };
        let (messages, received) = match &parsed.messages {
            Some(input) => match self.messages.prepare(input, self.stats.now) {
                Ok(prepared) => prepared,
                Err(error) => {
                    if refusal::logged(self.stats.errors + 1) {
                        tracing::warn!(
                            connection = self.unsupported.connection(),
                            ?error,
                            "refused MessageEX ordering or chunk assembly"
                        );
                    }
                    return self.stats.invalid();
                }
            },
            None => (self.messages.clone(), Vec::new()),
        };
        let decoded = match received
            .iter()
            .map(|m| m.decode())
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(decoded) => decoded,
            Err(error) => {
                self.diagnose_decode(error);
                return self.stats.invalid();
            }
        };
        self.diagnose_unconsumed(&decoded);
        let performance_profile = decoded.iter().rev().find_map(|message| match message {
            frame::Message::PerformanceProfile(value) => Some(value.clone()),
            _ => None,
        });
        let challenges = match self.prepare_challenges(&decoded) {
            Ok(next) => next,
            Err(error) => return self.refuse(error),
        };
        let recommendations = match self.prepare_recommendations(&decoded) {
            Ok(next) => next,
            Err(error) => return self.refuse(error),
        };
        let requests: Vec<_> = decoded
            .iter()
            .filter_map(|m| match m {
                frame::Message::CreatePlayer { name, flag, slot } => Some(Request {
                    name: name.clone(),
                    flag: *flag,
                    slot: *slot,
                }),
                _ => None,
            })
            .collect();
        let rpcs = decoded
            .iter()
            .filter_map(|m| match m {
                frame::Message::Opaque { index: 47, body } => Some(*body),
                _ => None,
            })
            .collect::<Vec<_>>();
        let logic_events = decoded
            .iter()
            .filter_map(|m| match m {
                frame::Message::Opaque { index: 82, body } => Some(*body),
                _ => None,
            })
            .collect::<Vec<_>>();
        if requests.is_empty()
            && rpcs.is_empty()
            && logic_events.is_empty()
            && parsed.movement.is_none()
        {
            self.messages = messages;
            self.client_info = client_info;
            if let Some(profile) = performance_profile {
                self.performance_profile = Some(profile);
            }
            if let Some(next) = challenges {
                self.challenges = next;
            }
            if let Some(next) = recommendations {
                self.recommendations = next;
            }
            return self.stats.record(&parsed, files);
        }
        let mut players = self.players.clone();
        let mut participants = self.participants.clone();
        let mut records = Vec::new();
        let mut population = self.population.clone();
        let mut garage_presence = self.garage_presence.clone();
        let mut spawn_points = self.spawn_points.clone();
        let mut level_poll = self.level_poll.clone();
        let mut world_cars = self.world_cars.clone();
        let mut deferred_deletions = self.deferred_deletions.clone();
        let mut deferred_sections = Vec::new();
        let mut movement_section = None;
        let mut vehicle_reports = self.vehicle_reports.clone();
        let mut traffic_reports = self.traffic_reports.clone();
        let mut scoring_reported = BTreeSet::new();
        let mut scoring_reports = Vec::new();
        // Fuel, clock anchors and transition snapshots commit with this frame.
        let mut nitrous = self.scoring_state.nitrous.clone();
        let mut nitrous_reported = BTreeSet::new();
        let mut trigger_volumes = self.trigger_volumes.clone();
        let mut world_activation = self.world_activation.clone();
        let mut crashes = self.crashes.clone();
        // Reports carry their socket receive time, so a scoring sub-tick of
        // a later world tick never reads one that arrived after it.
        let received_ms = self.received_ms.unwrap_or(self.world_ms);
        if let Some(movement) = &parsed.movement {
            let cars = world_cars.keys().copied().collect();
            match vehicle_reports.receive_with_accepted(
                &mut players,
                HOST_SELECTOR as u8,
                self.persona,
                movement,
                &cars,
                received_ms,
            ) {
                Ok(received) => {
                    scoring_reported.extend(received.accepted.iter().copied());
                    for id in received.accepted {
                        if let Some(fuel) = nitrous.get_mut(&id)
                            && let Ok(physics) =
                                players.vehicle_physics(HOST_SELECTOR as u8, self.persona, id)
                        {
                            let [high, low, _] = physics.identity_words;
                            fuel.observe_clock(
                                f64::from_bits((u64::from(high) << 32) | u64::from(low)),
                                self.world_ms,
                            );
                        }
                    }
                    if !received.echoes.is_empty() {
                        movement_section = Some(Section {
                            float_bits: None,
                            flag: false,
                            deleted: Vec::new(),
                            setup: Some(Setup::RawEscape([0; 3])),
                            records: received.echoes,
                        });
                    }
                }
                Err(error) => {
                    return self.refuse(error);
                }
            }
            if let Some(crashes) = &mut crashes
                && let Err(error) = Self::observe_crashes(
                    crashes,
                    &players,
                    &participants,
                    &world_cars,
                    self.persona,
                    movement,
                    (&self.event_state, self.events.as_deref()),
                )
            {
                return self.refuse(error);
            }
            if self.traffic_population.is_some()
                || self.rival_population.is_some()
                || !self
                    .event_state
                    .delegated(&players, self.persona)
                    .is_empty()
                || self
                    .intro_modes
                    .values()
                    .any(|(a, _, _)| !a.delegated(&players).is_empty())
            {
                let delegated = self.delegated_ai(&players);
                match traffic_reports.receive_ai_with_accepted(
                    &mut players,
                    HOST_SELECTOR as u8,
                    self.persona,
                    movement,
                    &delegated,
                    received_ms,
                ) {
                    Ok(received) => {
                        scoring_reported.extend(received.accepted);
                        deferred_sections.extend(received.echoes.into_iter().map(|record| {
                            Section {
                                float_bits: None,
                                flag: false,
                                deleted: Vec::new(),
                                setup: Some(Setup::RawEscape([0; 3])),
                                records: vec![record],
                            }
                        }))
                    }
                    Err(error) => return self.refuse(error),
                }
            }
        }
        let mut scheduled_spawns = Vec::new();
        let mut held_glass = self.held_glass.clone();
        let mut spawn_settled = self.spawn_settled.clone();
        let mut scheduled_settled = Vec::new();
        let mut arrivals = self.arrivals.clone();
        let mut selected_destinations = self.selected_destinations.clone();
        selected_destinations.retain(&self.participants);
        selected_destinations.retain_street(&self.participants, self.world_ms);
        let mut map_confirmations = BTreeSet::new();
        let mut returns = self.returns.clone();
        let mut completed_returns = Vec::new();
        let mut scheduled_teleports = Vec::new();
        let mut scheduled_binding_refreshes = Vec::new();
        let mut scheduled_returns = Vec::new();
        let mut pending_returns = self.pending_returns.clone();
        let mut return_trace = false;
        let mut sequences = self.sequences.clone();
        let mut logic_ghosts = self.logic_ghosts.clone();
        let mut opening = self.opening.clone();
        let mut selection = self.selection.clone();
        let mut selection_execution = self.selection_execution.clone();
        let mut story_pending = self.story_pending.clone();
        let mut tutorial_sessions = self.tutorials.clone();
        let mut licence_reported = self.licence_reported.clone();
        let mut held_alive = self.held_alive.clone();
        licence_reported
            .retain(|&p| players.owns_participant(HOST_SELECTOR as u8, self.persona, p));
        let mut activity_inside = self.activity_inside.clone();
        let mut intro_modes = self.intro_modes.clone();
        let mut intro_movies = self.intro_movies.clone();
        let mut narrative = self.narrative.clone();
        let mut intro_composites = self.intro_composites.clone();
        let mut garage_composites = self.garage_composites.clone();
        let composite_progression = self
            .progression
            .clone()
            .filter(|p| !p.garage_composites.is_empty());
        let mut unsupported_logic = 0;
        let mut event_inputs = Vec::new();
        let mut collectible_accepts = Vec::new();
        let mut mode_acks = Vec::new();
        let mut activity_checkpoints = Vec::new();
        let mut activity_mode_inputs = Vec::new();
        let mut glass = self.glass.clone();
        let mut customization = self.customization.clone();
        customization.retain_ghosts(|id| players.objects().get(id).is_some());
        let mut driving_time = self.driving_time.clone();
        driving_time.retain_ghosts(|id| players.objects().get(id).is_some());
        let mut driving_measurements = Vec::new();
        let mut measurements = Vec::new();
        let mut responses = Vec::new();
        // This player's own livery reports, told to the other seated
        // connections once the frame is accepted (`crate::peers::Hub`).
        let mut own_liveries = Vec::new();
        // A narrative movie's calls follow the sections their input produced
        // (`crate::narrative`, host order): queued after this frame's output.
        let mut narrative_following = Vec::new();
        // The intro sequence of a narrative accept consumed in this frame:
        // its section takes the frame's scene membership output
        // (`narrative::join_accept`).
        let mut narrative_accept = None;
        let mut deferred_presentation = Vec::new();
        let mut pursuit_logic = Vec::new();
        let logic_result = (|| {
            if let Some(sequences) = &mut sequences {
                Self::refresh_readiness(
                    self.roles.as_ref(),
                    sequences,
                    &players,
                    &participants,
                    population.as_ref(),
                    self.persona,
                )?;
            }
            for body in logic_events {
                let message = nfs_world::logic::Message::decode(82, body)
                    .map_err(|_| replication::Error::Shape)?;
                if let Some(claim) = self.pursuit_claims_logic(&message) {
                    pursuit_logic.push(claim);
                    continue;
                }
                if let Some(p) = destinations::State::confirmed_owner(
                    self.logic.as_deref(),
                    &logic_ghosts,
                    &players,
                    self.persona,
                    &message,
                ) {
                    map_confirmations.insert(p);
                    continue;
                }
                if self.tutorial_accept(
                    &mut tutorial_sessions,
                    &players,
                    &mut story_pending,
                    &message,
                )? {
                    continue;
                }
                if let Some((sections, calls, accept)) = self.narrative_signal(
                    narrative::Frame {
                        session: &mut narrative,
                        players: &mut players,
                        participants: &mut participants,
                        logic_ghosts: &mut logic_ghosts,
                        story_pending: &mut story_pending,
                    },
                    &message,
                )? {
                    deferred_sections.extend(sections);
                    narrative_following.extend(calls);
                    narrative_accept = accept.or(narrative_accept);
                    continue;
                }
                if self.licence_report(
                    &mut licence_reported,
                    &players,
                    &mut story_pending,
                    &message,
                )? {
                    continue;
                }
                if let Some(content) = self.prologue.as_deref()
                    && prologue::finale::signal(
                        content,
                        &mut intro_composites,
                        &players,
                        self.persona,
                        &message,
                        &mut responses,
                    )?
                {
                    continue;
                }
                if let Some(progression) = &composite_progression {
                    if prologue::finale::signal_with(
                        |active| garage_composite::content_of(progression, active),
                        &mut garage_composites,
                        &players,
                        self.persona,
                        &message,
                        &mut responses,
                    )? {
                        continue;
                    }
                    // Official content would complete the objective on any
                    // Composite leave while enabled; this server completes it
                    // only after a selected, played composite (E1288 round 4
                    // build01 composite, recorded divergence).
                    if progression
                        .garage_composites
                        .iter()
                        .any(|c| garage_composite::is_completion(&c.0, &players, &message))
                    {
                        tracing::warn!(
                            producer = "garage composite",
                            reason = "no active composite sequence",
                            "garage composite completion signal refused"
                        );
                        continue;
                    }
                }
                if let nfs_world::logic::Message::Reached { target, .. } = &message
                    && let Some(owner) = selection.owner(target.ghost)
                {
                    let Some(state) =
                        selection_execution.get_mut(&owner.participant).filter(|_| {
                            owner.connection == HOST_SELECTOR as u8 && owner.persona == self.persona
                        })
                    else {
                        Self::unowned_logic(&message, replication::Error::UnknownObject);
                        unsupported_logic += 1;
                        self.diagnose_logic(&message);
                        continue;
                    };
                    let effects = state.signal(
                        &message,
                        &mut prologue::selection::Context {
                            content: self
                                .prologue
                                .as_deref()
                                .ok_or(replication::Error::Unsupported)?,
                            vehicles: self
                                .vehicles
                                .as_deref()
                                .ok_or(replication::Error::Unsupported)?,
                            progression: self
                                .progression
                                .as_ref()
                                .ok_or(replication::Error::Unsupported)?,
                            players: &mut players,
                            population: population
                                .as_mut()
                                .ok_or(replication::Error::Unsupported)?,
                            instances: &mut selection,
                            owner,
                            inventory: self.inventory.as_ref(),
                            seconds: self
                                .event_seconds(self.world_ms)
                                .ok_or(replication::Error::Shape)?,
                        },
                    )?;
                    if effects.jobs.len() > MAX_PENDING.saturating_sub(story_pending.len()) {
                        return Err(replication::Error::Bound);
                    }
                    story_pending.extend(effects.jobs);
                    responses.extend(effects.calls);
                    if !effects.deleted.is_empty() {
                        deferred_sections.push(Section {
                            float_bits: None,
                            flag: false,
                            setup: None,
                            records: vec![],
                            deleted: effects.deleted,
                        });
                    }
                    continue;
                }
                if let Some(content) = self.prologue.as_deref()
                    && Self::opening_signal(
                        content,
                        &mut opening,
                        &players,
                        self.persona,
                        &message,
                        &mut responses,
                    )?
                {
                    continue;
                }
                // An activity run's in-run leave or restart choice.
                if let Some(choice) = self.activity_mode_choice(&message) {
                    activity_mode_inputs.push(choice);
                    continue;
                }
                if self.event_claims_logic(&message) {
                    if !self.restart_blocked(&message) {
                        event_inputs.push(Self::event_input_logic(&message));
                    }

                    continue;
                }
                if let Some(content) = self.prologue.as_deref()
                    && Self::driving_signal(
                        content,
                        &mut intro_modes,
                        &players,
                        &message,
                        &mut responses,
                    )?
                {
                    continue;
                }
                let streamed = sequences
                    .as_mut()
                    .map(|s| s.streaming_event(&message))
                    .transpose()?
                    .unwrap_or(false);
                if let nfs_world::logic::Message::Reached { event, target, .. } = &message
                    && matches!(
                        *event,
                        nfs_world::sequences::STREAMING_LOADED
                            | nfs_world::sequences::STREAMING_UNLOADED
                    )
                {
                    tracing::info!(
                        ghost = target.ghost,
                        entity = target.entity,
                        loaded = *event == nfs_world::sequences::STREAMING_LOADED,
                        consumed = streamed,
                        "streaming gate event"
                    );
                }
                if streamed {
                    continue;
                }
                if pending_returns
                    .iter_mut()
                    .any(|pending| pending.confirm(&players, self.persona, &message))
                {
                    continue;
                }
                // The client played the arrive sequence: stop it (E101, E742).
                if let Some(arrivals) = arrivals.as_mut()
                    && arrivals.recognizes_arrival(
                        &players,
                        HOST_SELECTOR as u8,
                        self.persona,
                        &message,
                    )
                {
                    if let Some(stop) =
                        arrivals.arrived(&players, HOST_SELECTOR as u8, self.persona, &message)?
                    {
                        tracing::info!(
                            sequence = stop.sequence,
                            "owned arrive sequence played; stopping it"
                        );
                        responses.push(nfs_world::participants::HostRpc::SequenceStop(stop));
                    }
                    continue;
                }
                if let Some((logic, action)) = self.logic.as_ref().and_then(|logic| {
                    logic
                        .driving_timer()?
                        .action(&message)
                        .map(|action| (logic, action))
                }) {
                    let owner = match logic.driving_timer_owner(
                        &players,
                        &logic_ghosts,
                        HOST_SELECTOR as u8,
                        self.persona,
                        &message,
                    ) {
                        Ok(owner) => owner,
                        Err(error) if Self::is_unowned(error) => {
                            Self::unowned_logic(&message, error);
                            unsupported_logic += 1;
                            self.diagnose_logic(&message);
                            continue;
                        }
                        Err(error) => return Err(error),
                    };
                    let mut cars = world_cars
                        .iter()
                        .filter(|(_, (p, _))| *p == owner.participant)
                        .filter_map(|(&car, _)| {
                            players.vehicle_item_of(HOST_SELECTOR as u8, self.persona, car)
                        });
                    let item = match (cars.next(), cars.next()) {
                        (item, None) => item,
                        _ => return Err(replication::Error::DuplicateObject),
                    };
                    if let Some(measurement) =
                        driving_time.receive(owner, action, item, self.world_ms)?
                    {
                        driving_measurements.push((owner.participant, measurement));
                    }
                } else if crate::customization_timer::Timers::recognizes(&message) {
                    let owner = match Self::customization_owner(
                        self.roles.as_ref(),
                        &players,
                        &logic_ghosts,
                        self.persona,
                        &message,
                    ) {
                        Ok(owner) => owner,
                        Err(error) if Self::is_unowned(error) => {
                            Self::unowned_logic(&message, error);
                            unsupported_logic += 1;
                            self.diagnose_logic(&message);
                            continue;
                        }
                        Err(error) => return Err(error),
                    };
                    let item = self.inventory.as_ref().and_then(|i| {
                        let id = i.slots.values()[0]?;
                        i.items.items.contains_key(&id).then_some(id)
                    });
                    if let Some(measurement) =
                        customization.receive(owner, item, self.world_ms, &message)?
                    {
                        measurements.push((owner.participant, measurement));
                    }
                } else if crate::glass::Glass::recognizes(&message) {
                    let nfs_world::logic::Message::Reached { target, player, .. } = &message else {
                        return Err(replication::Error::Shape);
                    };
                    let Some(owner) = population
                        .as_ref()
                        .and_then(|p| {
                            p.signal_owner(
                                &players,
                                HOST_SELECTOR as u8,
                                self.persona,
                                target.ghost,
                            )
                        })
                        .or_else(|| self.rival_glass_owner(&players, target.ghost, *player))
                    else {
                        Self::unowned_logic(&message, replication::Error::UnknownObject);
                        unsupported_logic += 1;
                        self.diagnose_logic(&message);
                        continue;
                    };
                    let fire = glass.receive(owner, &message)?;
                    if players.temporary_vehicle(
                        HOST_SELECTOR as u8,
                        self.persona,
                        owner.participant,
                    ) == Some(target.ghost)
                        || (participants.intro_chapter(owner.participant).is_some()
                            && world_cars
                                .get(&target.ghost)
                                .is_some_and(|(p, _)| *p == owner.participant))
                    {
                        responses.push(nfs_world::participants::HostRpc::Event(fire));
                        if world_cars.get(&target.ghost) == Some(&(owner.participant, false))
                            && let Some((records, calls, command)) = Self::intro_car_ready(
                                self.prologue.as_deref(),
                                &mut players,
                                &mut participants,
                                self.persona,
                                owner.participant,
                                target.ghost,
                            )?
                        {
                            deferred_sections.extend(Self::binding_sections(records)?);
                            responses.extend(calls);
                            scheduled_teleports.push((self.world_ms, command));
                            world_cars.insert(target.ghost, (owner.participant, true));
                            // The official host assigns the intro car its spawn
                            // point once per assignment lifetime (career start
                            // 38618 and 563021 ms), after the car's teleport
                            // (38317 and 563021 ms); its garage-zone report
                            // during the return cinematic needs it (E1183).
                            if spawn_points.bindings().is_some()
                                && !spawn_points.subscribed(owner.participant)
                            {
                                let value = spawn_points.next_value(owner.participant);
                                let notification = spawn_points.assign(owner.participant, value)?;
                                scheduled_spawns.push(PendingSpawn {
                                    notification,
                                    vehicle: command.vehicle,
                                    sent_through: None,
                                });
                            }
                        }
                        continue;
                    }
                    match world_cars.get(&target.ghost) {
                        // A world car's replies wait for the participant's
                        // spawn-zone report; garage cars answer at once.
                        Some((participant, _)) if !spawn_settled.contains(participant) => {
                            let held = held_glass.entry(*participant).or_default();
                            if held.len() >= MAX_HELD_GLASS {
                                return Err(replication::Error::Bound);
                            }
                            held.push(fire);
                        }
                        _ => responses.push(nfs_world::participants::HostRpc::Event(fire)),
                    }
                    // A world car's first glass report also shows that the
                    // client has the car: assign its spawn point (E751), sent
                    // once the car's exit teleport has left (`PendingSpawn`).
                    if let Some(notification) =
                        Self::world_car_ready(&message, &mut world_cars, &mut spawn_points)?
                            .flatten()
                    {
                        responses.extend(
                            spawn_points
                                .set_presentation_ready(notification.participant, false)?
                                .map(nfs_world::participants::HostRpc::SpawnOccupied),
                        );
                        tracing::info!(
                            participant = notification.participant,
                            call = ?notification.call,
                            "owned world car created; spawn point assignment scheduled"
                        );
                        let mut bindings = players.bind_player_vehicle(
                            HOST_SELECTOR as u8,
                            self.persona,
                            notification.participant,
                            Some(target.ghost),
                        )?;
                        bindings.extend(players.actor_vehicle_ready(
                            HOST_SELECTOR as u8,
                            self.persona,
                            notification.participant,
                        )?);
                        deferred_sections.extend(Self::binding_sections(bindings)?);
                        responses.extend(Self::presentation_events(
                            self.logic.as_deref(),
                            crate::garage_logic::Which::WorldReady,
                            &players,
                            &logic_ghosts,
                            self.persona,
                            notification.participant,
                        )?);
                        let teleport = Self::exit_teleport(
                            self.participants.exit_bindings(),
                            self.vehicles.as_deref().map(|c| &c.layout),
                            notification.participant,
                            target.ghost,
                            selected_destinations.position(notification.participant),
                        );
                        if teleport.is_none() {
                            // No teleport to follow: the assignment goes in
                            // the next pass instead of waiting forever.
                            tracing::warn!(
                                participant = notification.participant,
                                vehicle = target.ghost,
                                producer = "world car ready",
                                "no garage-exit teleport for the world car (no exit binding or destination); its spawn assignment goes without one"
                            );
                        }
                        scheduled_spawns.push(PendingSpawn {
                            notification,
                            vehicle: target.ghost,
                            sent_through: teleport.is_none().then_some(0),
                        });
                        if let Some(command) = teleport {
                            scheduled_teleports.push((self.world_ms + TELEPORT_DELAY_MS, command));
                        }
                    }
                    if let Some(section) =
                        Self::garage_car_deletion(&message, &mut deferred_deletions)
                    {
                        tracing::info!(
                            deleted = ?section.deleted,
                            "world car reported; garage car deleted"
                        );
                        deferred_sections.push(section);
                    }
                } else {
                    unsupported_logic += 1;
                    self.diagnose_logic(&message);
                }
            }
            Ok::<(), replication::Error>(())
        })();
        if let Err(error) = logic_result {
            return self.refuse(error);
        }
        for request in requests {
            match players.create(HOST_SELECTOR as u8, self.persona, request) {
                Ok(Some(record)) => records.push(record),
                Ok(None) => {}
                Err(error) => {
                    return self.refuse(error);
                }
            }
        }
        // Rich Presence logics created with their participants' joins.
        let mut presence = self.presence.state.clone();
        let mut presence_records = Vec::new();
        if participants.available() {
            let player_ids = records.iter().map(|r| r.id).collect::<Vec<_>>();
            for player in player_ids {
                let joined = players
                    .join(HOST_SELECTOR as u8, self.persona, player)
                    .and_then(|record| {
                        if let Some(record) = record {
                            let replies = participants.begin(record.id)?;
                            let participant = record.id;
                            records.push(record);
                            responses.extend(
                                replies
                                    .into_iter()
                                    .map(nfs_world::participants::HostRpc::Participant),
                            );
                            presence_records.extend(self.presence_join(
                                &mut presence,
                                &mut players,
                                participant,
                            ));
                        }
                        Ok(())
                    });
                if let Err(error) = joined {
                    return self.refuse(error);
                }
            }
        }
        match players.sync_player_views() {
            Ok(views) => records.extend(views),
            Err(error) => {
                return self.refuse(error);
            }
        }
        match players.sync_player_manager() {
            Ok(record) => records.extend(record),
            Err(error) => {
                return self.refuse(error);
            }
        }
        if !records.is_empty() && self.outbound.sections.len() >= MAX_PENDING {
            return self.refuse(replication::Error::Bound);
        }
        let mut launchers = self.launchers.clone();
        let mut unsupported = 0;
        let mut exit_entries = Vec::new();
        let mut equipment = self.equipment.clone();
        let mut garage_commands = self.garage_commands.clone();
        let delegated = self.delegated_ai(&players);
        let story_places = self.narrative();
        let places = story_places
            .as_ref()
            .map(|n| destinations::State::places(&n.0.catalog))
            .unwrap_or_default();
        for body in rpcs {
            match selected_destinations.receive(
                self.events
                    .as_ref()
                    .and_then(|c| c.availability())
                    .map(|c| c.teleports()),
                &places,
                &players,
                &participants,
                self.persona,
                self.world_ms,
                body,
            ) {
                Ok(true) => continue,
                Ok(false) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            match selected_destinations.request_street(body, &players, &participants, self.persona)
            {
                Ok(true) => continue,
                Ok(false) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            match Self::livery_cache_update(self.roles.as_ref(), &players, self.persona, body) {
                Ok(Some(invalidation)) => {
                    own_liveries.push(crate::peers::Action::Livery {
                        persona: invalidation.persona,
                        key: invalidation.key.bytes().to_vec(),
                    });
                    responses.push(nfs_world::participants::HostRpc::LiveryInvalidation(
                        invalidation,
                    ));
                    continue;
                }
                Ok(None) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            if self.pursuit_claims_rpc(&players, body) {
                continue;
            }
            if self.event_claims_rpc(body) {
                event_inputs.push(Self::event_input_rpc(body));
                continue;
            }
            if self.world_ms < self.return_trace_until
                && let Some(label) = refusal::route_label(body)
            {
                tracing::info!(
                    selector = label.selector,
                    method = label.method,
                    references = ?label.references,
                    "client call during a garage return"
                );
            }
            match nfs_world::vehicle_nitrous::receive_with_ai(
                &mut players,
                HOST_SELECTOR as u8,
                self.persona,
                body,
                |id| world_cars.get(&id).is_some_and(|(_, ready)| *ready),
                &delegated,
            ) {
                Ok(Some(report)) => {
                    tracing::info!(
                        vehicle = report.vehicle,
                        active = report.active,
                        client_seconds = report.client_seconds,
                        changed = report.record.is_some(),
                        "driver nitrous transition"
                    );
                    records.extend(report.record);
                    if let Some(fuel) = nitrous.get_mut(&report.vehicle) {
                        if fuel
                            .request(report.active, report.client_seconds, self.world_ms)
                            .is_err()
                        {
                            return self.refuse_rpc(replication::Error::Bound, body);
                        }
                        nitrous_reported.insert(report.vehicle);
                    }
                    continue;
                }
                Ok(None) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            match players.receive_goal_completion(
                HOST_SELECTOR as u8,
                self.persona,
                body,
                &delegated,
            ) {
                Ok(Some(report)) => {
                    tracing::debug!(
                        goal = report.goal,
                        actor = report.actor,
                        participant = report.participant,
                        first = report.first,
                        retired = report.retired,
                        "owned client goal completed"
                    );
                    continue;
                }
                Ok(None) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            match nfs_world::vehicle_chassis::receive(
                &mut players,
                HOST_SELECTOR as u8,
                self.persona,
                body,
                |id| world_cars.get(&id).is_some_and(|(_, ready)| *ready),
                &delegated,
            ) {
                Ok(Some(nfs_world::vehicle_chassis::Report::Horn { record, .. })) => {
                    records.extend(record.map(|r| *r));
                    continue;
                }
                Ok(Some(nfs_world::vehicle_chassis::Report::DriftExit { vehicle, value })) => {
                    // No challenge gameplay hook is registered in free roam.
                    // The independent REP graphs retain their own query inputs.
                    tracing::debug!(vehicle, value, "driver drift exit without a challenge hook");
                    continue;
                }
                Ok(None) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            match nfs_world::vehicle_switches::receive(
                &mut players,
                HOST_SELECTOR as u8,
                self.persona,
                body,
                |id| world_cars.get(&id).is_some_and(|(_, ready)| *ready),
                &delegated,
            ) {
                Ok(Some(report)) => {
                    records.extend(report.record);
                    continue;
                }
                Ok(None) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            match self.scoring_report(&players, body) {
                Ok(Some(queued)) => {
                    if scoring_reports.len() >= scoring::MAX_QUEUED_REPORTS {
                        return self.refuse_rpc(replication::Error::Bound, body);
                    }
                    scoring_reports.push(queued);
                    continue;
                }
                Ok(None) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            match self.stage_garage(&players, body, &mut garage_commands) {
                Ok(true) => continue,
                Ok(false) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            match self.stage_equipment(&players, body, &mut equipment) {
                Ok(true) => continue,
                Ok(false) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            match Self::item_builder_begin(self.roles.as_ref(), &players, self.persona, body) {
                Ok(true) => continue,
                Ok(false) => {}
                Err(error) => {
                    return self.refuse_rpc(error, body);
                }
            }
            if let Some(sequences) = &mut sequences {
                match Self::sequence_completed(sequences, &players, self.persona, body) {
                    Ok(true) => continue,
                    Ok(false) => {}
                    Err(error) => {
                        return self.refuse_rpc(error, body);
                    }
                }
            }
            // A garage composite's native completion: Composite leave, then
            // the ordinary garage logic entry (career 1,247,625 and
            // 1,247,825 ms).
            match garage_composite::input(
                &mut garage_composites,
                &mut players,
                &mut participants,
                self.logic.as_deref(),
                &mut logic_ghosts,
                self.persona,
                body,
            ) {
                Ok(Some((records, deleted, calls))) => {
                    deferred_sections.extend(match prologue::movies::sections(records, deleted) {
                        Ok(sections) => sections,
                        Err(error) => return self.refuse_rpc(error, body),
                    });
                    responses.extend(calls);
                    continue;
                }
                Ok(None) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            // Before the prologue movies: a finished intro movie kept for its
            // chapter would otherwise take the narrative FMV state's ack.
            match self.narrative_input(
                narrative::Frame {
                    session: &mut narrative,
                    players: &mut players,
                    participants: &mut participants,
                    logic_ghosts: &mut logic_ghosts,
                    story_pending: &mut story_pending,
                },
                body,
            ) {
                Ok(Some((sections, calls))) => {
                    deferred_sections.extend(sections);
                    narrative_following.extend(calls);
                    continue;
                }
                Ok(None) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            if let Some(content) = self.prologue.as_deref() {
                match prologue::finale::input(
                    &mut intro_composites,
                    &mut players,
                    &mut participants,
                    self.persona,
                    body,
                ) {
                    Ok(Some(out)) => {
                        // Entering customization from the intro's final
                        // composite: the garage gains the ordinary logic set
                        // its later exit deletes (career start 1247625 ms).
                        let mut created = Vec::new();
                        if let (Some(logic), Some(participant)) = (
                            self.logic.as_deref(),
                            out.1.iter().find_map(|c| match c {
                                nfs_world::participants::HostRpc::Participant(n) => {
                                    Some(n.participant)
                                }
                                _ => None,
                            }),
                        ) && logic.has_exit()
                        {
                            created = match logic.intro_customization(
                                &mut players,
                                participant,
                                logic_ghosts.entry(participant).or_default(),
                            ) {
                                Ok(records) => records,
                                Err(e) => return self.refuse_rpc(e, body),
                            };
                        }
                        deferred_sections.extend(
                            match prologue::movies::sections(created, out.0) {
                                Ok(s) => s,
                                Err(e) => return self.refuse_rpc(e, body),
                            },
                        );
                        responses.extend(out.1);
                        continue;
                    }
                    Ok(None) => {}
                    Err(e) => return self.refuse_rpc(e, body),
                }
                match prologue::movies::input(
                    content,
                    &mut intro_movies,
                    &mut players,
                    &mut participants,
                    prologue::movies::Input {
                        persona: self.persona,
                        gameplay: self.roles.as_ref().map(|r| r.gameplay),
                        seconds: self.world_ms as f64 / 1000.,
                    },
                    body,
                ) {
                    Ok(Some(out)) => {
                        deferred_sections.extend(
                            match prologue::movies::sections(out.records, out.deleted) {
                                Ok(sections) => sections,
                                Err(error) => return self.refuse_rpc(error, body),
                            },
                        );
                        responses.extend(out.calls);
                        continue;
                    }
                    Ok(None) => {}
                    Err(error) => return self.refuse_rpc(error, body),
                }
            }
            match participants.receive_intro(body, |id| {
                players.owns_participant(HOST_SELECTOR as u8, self.persona, id)
            }) {
                Ok(Some(nfs_world::participants::Outcome::Advanced(calls))) => {
                    // Opening entry depends on a sequence that is constructed
                    // by the prologue owner on its next update. That owner
                    // publishes the entry after the sequence's creation; a
                    // normal RPC could be sent eagerly before those records.
                    let opening = self
                        .prologue
                        .as_ref()
                        .and_then(|_| participants.intro_bindings())
                        .map(|bindings| bindings.opening);
                    responses.extend(
                        calls
                            .into_iter()
                            .filter(|call| {
                                Some(call.endpoint) != opening
                                    || call.call != nfs_world::participants::Call::Enter
                            })
                            .map(nfs_world::participants::HostRpc::Participant),
                    );
                    continue;
                }
                Ok(Some(_)) => continue,
                Ok(None) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            match prologue::selection::completed(&mut selection, &mut players, self.persona, body) {
                Ok(Some(Some(ghost))) => {
                    if let Some(content) =
                        self.prologue.as_deref().filter(|c| c.first_race.is_some())
                    {
                        let transition = (|| {
                            let owner = selection
                                .owner(ghost)
                                .ok_or(replication::Error::UnknownObject)?;
                            opening.retire_completed(&players, owner)?;
                            let nfs_world::participants::Outcome::Advanced(chain) =
                                participants.intro_selection_complete(owner.participant)
                            else {
                                return Err(replication::Error::Shape);
                            };
                            let mut out = crate::prologue::driving::Output::default();
                            prologue::garage::notify(
                                content,
                                &mut intro_modes,
                                &mut players,
                                chain,
                                &mut out,
                            )?;
                            // The transfer to the first race creates the same
                            // transfer presentation as a relocation (career
                            // start 562–563 s: logic 3012 fires after the
                            // teleport, 3013–3015 go at the arrival).
                            if let Some(logic) = self.logic.as_deref() {
                                out.records.extend(
                                    logic
                                        .produce_present(
                                            crate::garage_logic::Which::InWorldTeleport,
                                            &mut players,
                                            owner.participant,
                                            logic_ghosts.entry(owner.participant).or_default(),
                                            crate::garage_logic::Part::Creations,
                                        )?
                                        .records,
                                );
                            }
                            deferred_sections.extend(Self::binding_sections(out.records)?);
                            if !out.deleted.is_empty() {
                                deferred_sections.push(Section {
                                    float_bits: None,
                                    flag: false,
                                    setup: None,
                                    records: vec![],
                                    deleted: out.deleted,
                                });
                            }
                            responses.extend(out.calls);
                            responses.extend(Self::garage_presence_leave(
                                self.roles.as_ref(),
                                &players,
                                &mut garage_presence,
                                owner.participant,
                                self.persona,
                            )?);
                            if let Some(previews) = content.previews.as_deref() {
                                responses.extend(prologue::garage::preview_slot_unloads(
                                    &previews.garage,
                                    &players,
                                    owner.participant,
                                )?);
                            }
                            Ok::<_, replication::Error>(())
                        })();
                        if let Err(error) = transition {
                            return self.refuse_rpc(error, body);
                        }
                    }
                    deferred_sections.push(Section {
                        float_bits: None,
                        flag: false,
                        setup: None,
                        records: vec![],
                        deleted: vec![ghost],
                    });
                    continue;
                }
                Ok(Some(None)) => continue,
                Ok(None) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            match Self::opening_completed(
                &mut opening,
                &mut players,
                &mut participants,
                self.logic.as_deref(),
                &mut logic_ghosts,
                self.persona,
                body,
            ) {
                Ok(Some(Some((section, calls)))) => {
                    deferred_sections.push(section);
                    responses.extend(calls);
                    continue;
                }
                Ok(Some(None)) => continue,
                Ok(None) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            if let Some(content) = self.prologue.as_deref() {
                match Self::driving_input(
                    content,
                    self.vehicles.as_deref(),
                    self.inventory.as_ref(),
                    &mut intro_modes,
                    &mut players,
                    self.event_seconds(self.world_ms),
                    body,
                ) {
                    Ok(Some(out)) => {
                        if !out.departures.is_empty() {
                            match prologue::retirement(out) {
                                Ok(retired) => exit_entries.extend(retired),
                                Err(error) => return self.refuse(error),
                            }
                            continue;
                        }
                        // Records need a setup (E1180: a completion without one
                        // closed the world). Deletions travel with the first
                        // records, as in the official completion frame.
                        match Self::driving_sections(out.records, out.deleted) {
                            Ok(sections) => deferred_sections.extend(sections),
                            Err(error) => return self.refuse_rpc(error, body),
                        }
                        responses.extend(out.calls);
                        continue;
                    }
                    Ok(None) => {}
                    Err(error) => return self.refuse_rpc(error, body),
                }
            }
            if let Some(content) = self.prologue.as_deref() {
                match Self::intro_garage_input(
                    content,
                    &mut intro_modes,
                    &mut players,
                    &mut participants,
                    returns.as_mut(),
                    population.as_mut(),
                    sequences.as_mut(),
                    self.inventory.as_ref().zip(self.vehicles.as_deref()).map(
                        |(inventory, content)| prologue::garage::OwnedGarage { inventory, content },
                    ),
                    self.logic.as_deref(),
                    &mut logic_ghosts,
                    self.persona,
                    self.world_ms,
                    body,
                ) {
                    Ok(Some(mut out)) => {
                        scheduled_returns.extend(out.pending.take());
                        let mut car_revoke = None;
                        if let Some((participant, removed)) = out.removed {
                            if world_cars.remove(&removed).is_none() {
                                return self.refuse_rpc(replication::Error::UnknownObject, body);
                            }
                            // The intro keeps its spawn assignment through the
                            // return cinematic; the garage entry revokes it in
                            // the entry that deletes the car (career start
                            // 298117 and 1127014 ms), without a flag change
                            // (C2). It is placed once the entries are sized.
                            match Self::garage_entry_revoke(
                                &mut spawn_points,
                                &world_cars,
                                participant,
                                "intro garage entry",
                            ) {
                                Ok(revoke) => car_revoke = Some((removed, revoke)),
                                Err(error) => return self.refuse_rpc(error, body),
                            }
                            if let Some(crashes) = &mut crashes {
                                crashes.discard_pending(participant);
                                if let Err(error) = crashes.retire(participant) {
                                    return self.refuse_rpc(error, body);
                                }
                            }
                            completed_returns.push((participant, removed));
                            let presence = (|| {
                                let endpoint =
                                    Self::presence_endpoint(self.roles.as_ref(), &players)?;
                                garage_presence.set(endpoint, participant, true, |id| {
                                    players.owns_participant(HOST_SELECTOR as u8, self.persona, id)
                                })
                            })();
                            match presence {
                                Ok(Some(value)) => {
                                    prologue::garage::insert_presence(&mut out.output.calls, value)
                                }
                                Ok(None) => {}
                                Err(error) => return self.refuse_rpc(error, body),
                            }
                        }
                        if !out.output.records.is_empty()
                            || !out.output.deleted.is_empty()
                            || !out.output.calls.is_empty()
                        {
                            // Records split to frame size with the deletions on
                            // the first section (E1186: one packed entry with
                            // installed content refused every resent completion).
                            let entries = Self::garage_entries(
                                out.output.records,
                                out.output.deleted,
                                out.output.calls,
                            )
                            .and_then(|entries| match car_revoke {
                                Some((car, revoke)) => with_world_car_revoke(entries, car, revoke),
                                None => Ok(entries),
                            });
                            match entries {
                                Ok(entries) => exit_entries.extend(entries),
                                Err(error) => return self.refuse_rpc(error, body),
                            }
                        }
                        continue;
                    }
                    Ok(None) => {}
                    Err(error) => return self.refuse_rpc(error, body),
                }
            }
            if let Some(crashes) = &mut crashes {
                match Self::finish_crash_call(
                    body,
                    crashes,
                    &mut players,
                    &mut participants,
                    self.logic.as_deref(),
                    &mut logic_ghosts,
                    self.persona,
                    self.vehicles.as_deref().map(|c| &c.layout),
                    &self.event_state,
                ) {
                    Ok(Some(Some((section, events, teleport)))) => {
                        // Recovery events name the replacement driving objects.
                        // Entry calls run before their section, so publish those
                        // creations first and put the events in a following entry.
                        exit_entries.push((section, Vec::new()));
                        if !events.is_empty() {
                            exit_entries.push((returning::empty_section(), events));
                        }
                        if let Some(command) = teleport {
                            scheduled_teleports.push((self.world_ms, command));
                        }
                        continue;
                    }
                    Ok(Some(None)) => continue,
                    Ok(None) => {}
                    Err(error) => return self.refuse_rpc(error, body),
                }
            }
            if let Some(arrivals) = &mut arrivals {
                match Self::arrival_call(arrivals, &players, &mut participants, self.persona, body)
                {
                    Ok(Some(None)) => continue,
                    Ok(Some(Some((sequence, participant, mut chain)))) => {
                        let (mut rollout_records, rollout_deleted) = match arrivals.finish_rollout(
                            &mut players,
                            nfs_world::sequences::Owner {
                                connection: HOST_SELECTOR as u8,
                                persona: self.persona,
                                participant,
                            },
                        ) {
                            Ok(output) => output,
                            Err(error) => {
                                return self.refuse_rpc(error, body);
                            }
                        };
                        // The exit presentation's last logic leaves with the
                        // sequence (E101 115,292 ms).
                        let logic = match Self::arrive_logic(
                            self.logic.as_deref(),
                            crate::garage_logic::Which::Arrived,
                            &mut players,
                            participant,
                            &mut logic_ghosts,
                        ) {
                            Ok(logic) => logic,
                            Err(error) => {
                                return self.refuse_rpc(error, body);
                            }
                        };
                        tracing::info!(
                            sequence,
                            deleted = ?logic.deleted,
                            "owned arrive sequence completed; participant enters FreeRoam"
                        );
                        chain.extend(
                            logic
                                .events
                                .into_iter()
                                .map(nfs_world::participants::HostRpc::Event),
                        );
                        rollout_records.extend(logic.records);
                        // With an event lane the Alive Enter waits for the
                        // participant's event subscriptions (official E912:
                        // the opening's Leave at 75.249 s, the event start
                        // volumes, Alive at 76.538 s).
                        if self.events.is_some()
                            && !self.event_state.failed
                            && let Some(index) = chain.iter().position(|c| {
                                matches!(c, nfs_world::participants::HostRpc::Participant(n)
                                    if n.participant == participant
                                        && n.call == nfs_world::participants::Call::Enter)
                            })
                        {
                            held_alive.insert(participant, (chain.remove(index), self.world_ms));
                        }
                        scheduled_binding_refreshes.push((
                            self.world_ms.saturating_add(BINDING_REFRESH_DELAY_MS),
                            participant,
                        ));
                        exit_entries.push((
                            Section {
                                float_bits: None,
                                flag: false,
                                deleted: rollout_deleted.into_iter().chain(logic.deleted).collect(),
                                setup: (!rollout_records.is_empty()).then_some(
                                    nfs_world::replication::section::Setup::Packed {
                                        tag: None,
                                        width: None,
                                        axes: [None; 3],
                                    },
                                ),
                                records: rollout_records,
                            },
                            chain,
                        ));
                        continue;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        return self.refuse_rpc(error, body);
                    }
                }
            }
            if let (
                Some(returns),
                Some(population),
                Some(inventory),
                Some(content),
                Some(sequences),
            ) = (
                returns.as_mut(),
                population.as_mut(),
                self.inventory.as_ref(),
                self.vehicles.as_deref(),
                sequences.as_mut(),
            ) {
                match Self::finish_return_call(
                    body,
                    returns,
                    &mut players,
                    &mut participants,
                    population,
                    inventory,
                    content,
                    sequences,
                    arrivals.as_mut(),
                    self.logic.as_deref(),
                    &mut logic_ghosts,
                    &mut garage_presence,
                    self.roles.as_ref(),
                    self.persona,
                ) {
                    Ok(Some(None)) => continue,
                    Ok(Some(Some((entry, removed)))) => {
                        let Some((participant, _)) = world_cars.remove(&removed) else {
                            return self.refuse_rpc(replication::Error::UnknownObject, body);
                        };
                        // The drive-in revoke goes in this entry, which
                        // deletes the world car, not at the client's request.
                        let entries = match Self::with_garage_entry_revoke(
                            entry,
                            removed,
                            &mut spawn_points,
                            &world_cars,
                            participant,
                        ) {
                            Ok(entries) => entries,
                            Err(error) => return self.refuse_rpc(error, body),
                        };
                        if let Some(crashes) = &mut crashes {
                            crashes.discard_pending(participant);
                            if let Err(error) = crashes.retire(participant) {
                                return self.refuse_rpc(error, body);
                            }
                        }
                        completed_returns.push((participant, removed));
                        exit_entries.extend(entries);
                        continue;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        return self.refuse_rpc(error, body);
                    }
                }
            }
            if let Some(population) = &mut population {
                match Self::vehicle_loaded(population, &players, self.persona, body) {
                    Ok(true) => continue,
                    Ok(false) => {}
                    Err(error) => {
                        return self.refuse_rpc(error, body);
                    }
                }
            }
            match self.activity_crossing(
                &players,
                &mut tutorial_sessions,
                &mut activity_inside,
                body,
            ) {
                Ok(true) => continue,
                Ok(false) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            match self.cop_patrol_request(&players, body) {
                Ok(true) => continue,
                Ok(false) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            // A replicated spot game mode's acknowledgement (consumed).
            if let Some(id) = self.spot_mode_input(&players, body) {
                mode_acks.push(id);
                continue;
            }
            match self.collectible_prompt(&players, body) {
                Ok(collectibles::Prompt::Accepted(participant, key)) => {
                    collectible_accepts.push((participant, key));
                    continue;
                }
                Ok(collectibles::Prompt::Consumed) => continue,
                Ok(collectibles::Prompt::Other) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            // A replicated activity's leave request or collision report.
            match self.activity_mode_input(&players, body) {
                Ok(Some(activity_modes::ActivityCall::FinishedCollision)) => continue,
                Ok(Some(activity_modes::ActivityCall::Queue(input))) => {
                    activity_mode_inputs.push(input);
                    continue;
                }
                Ok(None) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            // A speed run's checkpoint crossing (`activity_runs`).
            match self.activity_checkpoint(&players, body) {
                Ok(Some(crossing)) => {
                    activity_checkpoints.push(crossing);
                    continue;
                }
                Ok(None) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            if let Some(activation) = &mut world_activation {
                match activation.receive_ready(
                    body,
                    |id| players.owns_participant(HOST_SELECTOR as u8, self.persona, id),
                    |id| {
                        matches!(
                            participants.stage(id),
                            Some(
                                nfs_world::participants::Stage::FreeRoam
                                    | nfs_world::participants::Stage::ReturnPrompted
                            )
                        )
                    },
                ) {
                    Ok(Some(nfs_world::world_activation::Report::Retired { participant })) => {
                        // Queued unsubscription not yet applied by the client (E838).
                        tracing::info!(participant, "late world report from a retired participant");
                        continue;
                    }
                    Ok(Some(report)) => {
                        tracing::debug!(?report, "owned world volume or location report");
                        continue;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        return self.refuse_rpc(error, body);
                    }
                }
            }
            match trigger_volumes.receive_retired(
                body,
                |id| {
                    (world_cars.contains_key(&id)
                        && players
                            .owned_vehicles(HOST_SELECTOR as u8, self.persona)
                            .contains(&id))
                        || delegated.contains_key(&id)
                },
                |id| players.objects().retired(id),
            ) {
                Ok(Some(nfs_world::trigger_volumes::Outcome::Retired { vehicle })) => {
                    tracing::info!(vehicle, "late trigger volume report for a removed car");
                    continue;
                }
                Ok(Some(nfs_world::trigger_volumes::Outcome::Observed(report))) => {
                    if report.changed {
                        tracing::info!(
                            scene = report.scene,
                            selector = report.selector,
                            vehicle = report.vehicle,
                            entered = report.entered,
                            seconds = report.seconds,
                            "owned trigger volume crossing"
                        );
                    }
                    continue;
                }
                Ok(None) => {}
                Err(error) => {
                    return self.refuse_rpc(error, body);
                }
            }
            match level_poll.receive(body, |id| {
                players.owns_participant(HOST_SELECTOR as u8, self.persona, id)
            }) {
                Ok(Some(_)) => continue,
                Ok(None) => {}
                Err(error) => {
                    return self.refuse_rpc(error, body);
                }
            }
            match spawn_points.report(body, |id| {
                players.owns_participant(HOST_SELECTOR as u8, self.persona, id)
            }) {
                Ok(Some(report)) => {
                    tracing::info!(
                        participant = report.participant,
                        release = report.release,
                        current = report.current,
                        flag = ?report.flag,
                        "owned spawn request or release"
                    );
                    responses.extend(
                        report
                            .flag
                            .map(nfs_world::participants::HostRpc::SpawnOccupied),
                    );
                    // First current zone report of a world-car lifetime:
                    // publish spawn presentation and schedule held replies.
                    // The intro's first zone report comes from its return
                    // cinematic, not a garage-exit spawn: the official host
                    // only publishes occupancy there (E1183, 290318 ms).
                    if !report.release
                        && report.current
                        && participants.intro_chapter(report.participant).is_none()
                        && !spawn_settled.contains(&report.participant)
                        && world_cars.values().any(|(p, _)| *p == report.participant)
                    {
                        spawn_settled.insert(report.participant);
                        match Self::presentation_events(
                            self.logic.as_deref(),
                            crate::garage_logic::Which::WorldSpawn,
                            &players,
                            &logic_ghosts,
                            self.persona,
                            report.participant,
                        ) {
                            Ok(events) => responses.extend(events),
                            Err(error) => return self.refuse_rpc(error, body),
                        }
                        scheduled_settled
                            .push((self.world_ms + SETTLE_DELAY_MS, report.participant));
                        tracing::info!(
                            participant = report.participant,
                            held = held_glass.get(&report.participant).map_or(0, Vec::len),
                            "owned world car settled at the spawn; presentation sent, glass replies due"
                        );
                    }
                    // The car left the spawn zone: the Enter Garage prompt is
                    // gone, so the next field-100 request is a first request.
                    // Later visits report the first assignment's id (E843:
                    // every second-visit call was stale), so a stale release
                    // ends the prompt too.
                    if report.release
                        && participants.leave_prompt(report.participant)
                            == nfs_world::participants::Outcome::Advanced(Vec::new())
                    {
                        tracing::info!(
                            participant = report.participant,
                            "garage prompt ended; the car left the spawn zone"
                        );
                    }
                    continue;
                }
                Ok(None) => {}
                Err(error) => {
                    return self.refuse_rpc(error, body);
                }
            }
            match self.map_point_request(&players, body) {
                Ok(Some(request)) => {
                    if story_pending.len() >= MAX_PENDING {
                        return self.refuse_rpc(replication::Error::Bound, body);
                    }
                    story_pending.push_back(request);
                    continue;
                }
                Ok(None) => {}
                Err(error) => return self.refuse_rpc(error, body),
            }
            // The client read a message (official career decode 923.634 s;
            // E1026 287.617 s): the
            // stored row is marked read; nothing is answered.
            if let Some(progression) = self.progression.clone()
                && let Some(messages) = progression.messages.clone()
            {
                match messages.read(players.objects(), body, |id| {
                    players.owns_participant(HOST_SELECTOR as u8, self.persona, id)
                }) {
                    Ok(Some((hash, participant, manager, read))) => {
                        let Some(player_index) =
                            players.runtime_index(HOST_SELECTOR as u8, self.persona, participant)
                        else {
                            return self.refuse_rpc(replication::Error::UnknownObject, body);
                        };
                        if story_pending.len() >= MAX_PENDING {
                            return self.refuse_rpc(replication::Error::Bound, body);
                        }
                        let dynamic = messages.unlocks.as_ref().is_some_and(|d| {
                            messages.manager(d.dynamic_manager) == Some(manager)
                                && d.notifications.iter().any(|n| {
                                    n.hash == hash
                                        && matches!(
                                            n.trigger,
                                            nfs_content::messages::unlocks::Trigger::Part { .. }
                                        )
                                })
                        });
                        let action = if dynamic {
                            let Some(loaded) = self.persistent.as_deref() else {
                                return self.refuse_rpc(replication::Error::Shape, body);
                            };
                            match self.unlock_notifications.first(hash, &messages, loaded) {
                                Ok(Some(identity)) => {
                                    super::items::story::Action::DynamicMessageRead {
                                        identity,
                                        read,
                                    }
                                }
                                Ok(None) => continue,
                                Err(error) => return self.refuse_rpc(error, body),
                            }
                        } else {
                            super::items::story::Action::MessageRead {
                                hash,
                                manager,
                                read,
                            }
                        };
                        story_pending.push_back(super::items::story::Request {
                            participant,
                            player_index: u32::from(player_index),
                            progression,
                            action,
                        });
                        continue;
                    }
                    Ok(None) => {}
                    Err(error) => return self.refuse_rpc(error, body),
                }
            }
            match launchers.receive(body, |id| {
                players.owns(HOST_SELECTOR as u8, self.persona, id)
            }) {
                Ok(
                    nfs_world::launchers::Outcome::Enabled(reply)
                    | nfs_world::launchers::Outcome::Repeated(reply),
                ) => responses.push(nfs_world::participants::HostRpc::Launcher(reply)),
                Ok(nfs_world::launchers::Outcome::Unsupported) => {
                    match participants.receive(body, |id| {
                        players.owns_participant(HOST_SELECTOR as u8, self.persona, id)
                    }) {
                        Ok(nfs_world::participants::Outcome::Advanced(replies)) => {
                            let mut chain: Vec<_> = replies
                                .into_iter()
                                .map(nfs_world::participants::HostRpc::Participant)
                                .collect();
                            let prompted = participants.take_prompted();
                            if let [participant] = prompted.as_slice() {
                                // First field-100 request of this zone visit:
                                // nothing goes out, so that PageDown repeats it.
                                // Before free roam the prompt is carried into
                                // it by the arrival.
                                tracing::info!(
                                    participant,
                                    stage = ?participants.stage(*participant),
                                    "garage prompt shown; the return waits for the confirming request"
                                );
                                continue;
                            }
                            let returning = participants.take_returning();
                            if let [participant] = returning.as_slice() {
                                let Some(returns) = returns.as_mut() else {
                                    return self.refuse_rpc(replication::Error::Unsupported, body);
                                };
                                if population.is_none()
                                    || self.inventory.is_none()
                                    || self.vehicles.is_none()
                                {
                                    return self.refuse_rpc(replication::Error::Unsupported, body);
                                }
                                // Garage slot refreshes follow the staged car
                                // (E921: official slot calls 1.8 s after the
                                // request); the other replies ride the teardown.
                                let (slots, chain): (Vec<_>, Vec<_>) =
                                    chain.into_iter().partition(|rpc| {
                                        matches!(
                                            rpc,
                                            nfs_world::participants::HostRpc::Participant(n)
                                                if matches!(
                                                    n.call,
                                                    nfs_world::participants::Call::GarageItem(_)
                                                        | nfs_world::participants::Call::NotifyTagged(_)
                                                )
                                        )
                                    });
                                match Self::begin_return(
                                    &mut players,
                                    returns,
                                    self.logic.as_deref(),
                                    &logic_ghosts,
                                    self.persona,
                                    *participant,
                                ) {
                                    Ok(entries) => exit_entries.extend(entries),
                                    Err(error) => {
                                        return self.refuse_rpc(error, body);
                                    }
                                }
                                let confirmation = match self
                                    .logic
                                    .as_deref()
                                    .map(|logic| {
                                        logic.return_confirmation(
                                            &players,
                                            logic_ghosts
                                                .get(participant)
                                                .unwrap_or(&BTreeMap::new()),
                                        )
                                    })
                                    .transpose()
                                {
                                    Ok(value) => value.flatten(),
                                    Err(error) => return self.refuse_rpc(error, body),
                                };
                                scheduled_returns.push(returning::PendingReturn {
                                    participant: *participant,
                                    intro: false,
                                    requested_ms: self.world_ms,
                                    torn_down: false,
                                    confirmed: confirmation.is_none(),
                                    confirmation,
                                    chain,
                                    slots,
                                });
                                return_trace = true;
                                tracing::info!(
                                    participant,
                                    teardown_ms = returning::RETURN_TEARDOWN_DELAY_MS,
                                    staging_ms = returning::RETURN_STAGING_DELAY_MS,
                                    "garage return requested; presentation event queued, teardown and staging scheduled"
                                );
                                continue;
                            }
                            let exited = participants.take_exited();
                            // Official order: presence off follows the leave of
                            // customization and state 94 (E747).
                            for &participant in &exited {
                                match Self::garage_presence_leave(
                                    self.roles.as_ref(),
                                    &players,
                                    &mut garage_presence,
                                    participant,
                                    self.persona,
                                ) {
                                    Ok(Some(rpc)) => chain.insert(3.min(chain.len()), rpc),
                                    Ok(None) => {}
                                    Err(error) => {
                                        return self.refuse_rpc(error, body);
                                    }
                                }
                            }
                            let mut garage_deletions = Vec::new();
                            let mut world_car = match exited.as_slice() {
                                [participant] => match Self::exit_world_car(
                                    &mut players,
                                    population.as_mut(),
                                    self.inventory.as_ref(),
                                    self.vehicles.as_deref(),
                                    *participant,
                                    self.persona,
                                ) {
                                    Ok(Some((section, deleted))) => {
                                        garage_deletions = deleted;
                                        Some(section)
                                    }
                                    Ok(None) => None,
                                    Err(error) => {
                                        return self.refuse_rpc(error, body);
                                    }
                                },
                                _ => None,
                            };
                            // The same exit frame deletes the garage-only logic and
                            // recreates the loading presentation (E757).
                            if let (Some(section), Some(logic), [participant]) =
                                (world_car.as_mut(), self.logic.as_deref(), exited.as_slice())
                                && logic.has_exit()
                            {
                                match logic.produce(
                                    crate::garage_logic::Which::Exit,
                                    &mut players,
                                    *participant,
                                    logic_ghosts.entry(*participant).or_default(),
                                ) {
                                    Ok(out) => {
                                        section.deleted.extend(out.deleted);
                                        section.records.extend(out.records);
                                        chain.extend(
                                            out.events
                                                .into_iter()
                                                .map(nfs_world::participants::HostRpc::Event),
                                        );
                                    }
                                    Err(error) => {
                                        return self.refuse_rpc(error, body);
                                    }
                                }
                            }
                            for &participant in &exited {
                                // Retain object-lifetime diagnostics across
                                // repeated garage/world transitions.
                                let ids: Vec<u16> =
                                    players.objects().iter().map(|(id, _)| id).collect();
                                tracing::info!(
                                    participant,
                                    world_car = world_car.is_some(),
                                    objects = ids.len(),
                                    ?ids,
                                    "owned garage exit granted; participant loads the world (startup state 77)"
                                );
                            }
                            match world_car {
                                // The official exit frame carries the car swap and
                                // the state chain together (E748).
                                Some(section) => {
                                    if let Err(error) =
                                        Self::register_world_car(&mut world_cars, &exited, &section)
                                    {
                                        return self.refuse_rpc(error, body);
                                    }
                                    for participant in &exited {
                                        spawn_settled.remove(participant);
                                        held_glass.remove(participant);
                                    }
                                    if let Some(car) = section.records.first()
                                        && !garage_deletions.is_empty()
                                    {
                                        if deferred_deletions.len() >= MAX_WORLD_CARS {
                                            return self
                                                .refuse_rpc(replication::Error::Bound, body);
                                        }
                                        deferred_deletions
                                            .insert(car.id, std::mem::take(&mut garage_deletions));
                                    }
                                    exit_entries.push((section, chain))
                                }
                                None => {
                                    match Self::start_arrivals(
                                        &mut players,
                                        &mut participants,
                                        (arrivals.as_mut(), &selected_destinations),
                                        self.logic.as_deref(),
                                        &mut logic_ghosts,
                                        self.persona,
                                        chain,
                                    ) {
                                        Ok((Some(section), chain)) => {
                                            exit_entries.push((section, chain))
                                        }
                                        Ok((None, chain)) => match Self::intro_unblack(
                                            self.logic.as_deref(),
                                            &mut players,
                                            &participants,
                                            &mut logic_ghosts,
                                            &chain,
                                        ) {
                                            Ok(Some(section)) => {
                                                exit_entries.push((section, chain))
                                            }
                                            Ok(None) => responses.extend(chain),
                                            Err(error) => {
                                                return self.refuse_rpc(error, body);
                                            }
                                        },
                                        Err(error) => {
                                            return self.refuse_rpc(error, body);
                                        }
                                    }
                                }
                            }
                        }
                        Ok(nfs_world::participants::Outcome::Repeated) => {}
                        Ok(nfs_world::participants::Outcome::Unsupported) => {
                            // A call no handler took whose target this world
                            // created and has since removed: the client sent
                            // it before our deletion reached it (police-r13
                            // fix run: a horn on traffic car 1209 3 ms after
                            // its retirement). Dropped, as the engine's
                            // datagram handler drops a call to a deleted
                            // ghost (0x14411cb07, read on the client;
                            // INFERRED for the host, which runs the same
                            // netcode).
                            if let Some(target) = refusal::route_label(body)
                                .and_then(|label| label.references.first().copied())
                                .filter(|&id| players.objects().retired(id))
                            {
                                tracing::info!(
                                    target,
                                    "late client call on a removed object dropped"
                                );
                            } else {
                                unsupported += 1;
                                self.diagnose_rpc(body, &players);
                            }
                        }
                        Err(error) => {
                            return self.refuse_rpc(error, body);
                        }
                    }
                }
                Err(error) => {
                    return self.refuse_rpc(error, body);
                }
            }
        }
        let travel = selected_destinations.ready(&map_confirmations, &world_cars, |p| {
            self.events.is_some()
                && self.map_travel_allowed(&self.event_state, &participants, &self.pursuit, p)
        });
        if !travel.is_empty()
            && event_inputs.len() + travel.len()
                > events::MAX_INPUTS.saturating_sub(self.event_state.inputs.len())
        {
            return self.refuse(replication::Error::Bound);
        }
        event_inputs.extend(travel);
        responses.extend(Self::loaded_replies(
            &mut participants,
            self.persistent.as_deref(),
            |id| players.owns_participant(HOST_SELECTOR as u8, self.persona, id),
        ));
        let mut sections = Vec::new();
        if let (Some(progression), Some(loaded)) = (&self.progression, self.persistent.as_deref()) {
            match self.progress(
                progression,
                &mut players,
                &mut participants,
                loaded,
                &mut logic_ghosts,
            ) {
                Ok((spawned, chain)) => {
                    sections = spawned;
                    responses.extend(chain);
                }
                Err(error) => {
                    return self.refuse(error);
                }
            }
        }
        match Self::start_sequences(
            &mut players,
            &participants,
            sequences.as_mut(),
            self.persona,
        ) {
            Ok(spawned) if !completed_returns.is_empty() => {
                // Publish the return completion and garage loading context
                // before starting the next waiting sequence.
                exit_entries.extend(spawned.into_iter().map(|section| (section, Vec::new())));
            }
            Ok(spawned) => sections.extend(spawned),
            Err(error) => {
                return self.refuse(error);
            }
        }
        let spawned = match Self::populate(
            &mut players,
            &participants,
            population.as_mut(),
            self.inventory.as_ref(),
            self.vehicles.as_deref(),
            self.persona,
        ) {
            Ok(output) => output,
            Err(error) => {
                return self.refuse(error);
            }
        };
        sections.extend(spawned.sections);
        match Self::garage_presence(
            self.roles.as_ref(),
            &players,
            &spawned.replies,
            &mut garage_presence,
            self.persona,
        ) {
            Ok(replies) => responses.extend(replies),
            Err(error) => {
                return self.refuse(error);
            }
        }
        let mut logic_vehicles_fired = self.logic_vehicles_fired.clone();
        match Self::vehicle_events(
            self.logic.as_deref(),
            &mut players,
            self.persona,
            &spawned.replies,
            &mut logic_ghosts,
            &mut logic_vehicles_fired,
        ) {
            Ok(events) => {
                responses.extend(spawned.replies);
                responses.extend(events);
            }
            Err(error) => {
                return self.refuse(error);
            }
        }
        let mut blocked = Vec::new();
        let mut entered = Vec::new();
        let mut entries = Vec::new();
        if let Some(sequences) = &sequences {
            for participant in participants.waiting_garage() {
                if !sequences.is_complete(participant) {
                    continue;
                }
                if let Some(chapter) = participants.selected_composite(participant) {
                    // The load selected a chapter's garage composite at its
                    // BeginGarageState Enter: hold Composite State for it.
                    let (Some(composite), Some(seconds)) = (
                        composite_progression
                            .as_ref()
                            .and_then(|p| p.garage_composites.get(chapter)),
                        self.event_seconds(self.world_ms),
                    ) else {
                        continue;
                    };
                    let owner = nfs_world::sequences::Owner {
                        connection: HOST_SELECTOR as u8,
                        persona: self.persona,
                        participant,
                    };
                    match garage_composite::start(
                        &composite.0,
                        &mut garage_composites,
                        &mut players,
                        &mut participants,
                        sequences,
                        owner,
                        seconds,
                    ) {
                        Ok(Some((section, replies))) => {
                            if !entry_admitted(&section, &replies) {
                                return self.refuse(replication::Error::Bound);
                            }
                            tracing::info!(
                                participant,
                                "owned waiting-for-garage sequence completed; garage composite holds Composite State"
                            );
                            entries.push((section, replies));
                        }
                        Ok(None) => blocked.push(participant),
                        Err(error) => return self.refuse(error),
                    }
                    continue;
                }
                match participants.enter_customization(participant) {
                    nfs_world::participants::Outcome::Advanced(chain) => {
                        entered.push(participant);
                        let mut entry_replies: Vec<_> = chain
                            .into_iter()
                            .map(nfs_world::participants::HostRpc::Participant)
                            .collect();
                        if let Some(logic) = self.logic.as_deref() {
                            match Self::enter_logic(
                                logic,
                                &mut players,
                                sequences,
                                participant,
                                logic_ghosts.entry(participant).or_default(),
                            ) {
                                Ok((mut section, events)) => {
                                    entry_replies.extend(
                                        events
                                            .into_iter()
                                            .map(nfs_world::participants::HostRpc::Event),
                                    );
                                    if section.len() != 1
                                        || !entry_admitted(&section[0], &entry_replies)
                                    {
                                        return self.refuse(replication::Error::Bound);
                                    }
                                    entries.push((section.remove(0), entry_replies));
                                }
                                Err(error) => {
                                    return self.refuse(error);
                                }
                            }
                        } else {
                            responses.extend(entry_replies);
                        }
                    }
                    nfs_world::participants::Outcome::Unsupported => blocked.push(participant),
                    nfs_world::participants::Outcome::Repeated => {}
                }
            }
        }
        for (section, replies) in &exit_entries {
            if !entry_admitted(section, replies) {
                return self.refuse(replication::Error::Bound);
            }
        }
        entries.extend(exit_entries);
        if let Some(loading) = self
            .prologue
            .as_ref()
            .and_then(|content| content.loading.as_ref())
        {
            match loading.sync(
                &mut players,
                &participants,
                HOST_SELECTOR as u8,
                self.persona,
            ) {
                Ok(batch) => records.extend(batch),
                Err(error) => return self.refuse(error),
            }
        }
        let map_cars = world_cars
            .iter()
            .map(|(&car, &(participant, _))| (participant, car))
            .collect();
        if let Some(location) = self
            .roles
            .as_ref()
            .and_then(|roles| roles.free_roam.as_ref())
            .map(|catalog| catalog.location)
        {
            let mut batch =
                self.sync_optional_maps(&mut players, &intro_modes, &map_cars, location);
            // Keep movement and map records together when they fit, without
            // letting optional map failures poison a valid movement frame.
            if let Some(section) = &mut movement_section {
                let original_len = section.records.len();
                section.records.append(&mut batch);
                if !entry_admitted(section, &[]) {
                    batch = section.records.split_off(original_len);
                }
            }
            records.extend(batch);
        }
        if let Err(error) = Self::bind_progression_launchers(
            self.progression.as_deref(),
            &players,
            &sections,
            &mut launchers,
            self.persona,
        ) {
            return self.refuse(error);
        }
        if let Some(section) = movement_section {
            deferred_sections.insert(0, section);
        }
        // These snapshots all originate in the same accepted client frame.
        // Packing them here prevents one frame per delegated car from filling
        // the listener queue before the session can coalesce them. The helper
        // preserves non-motion records as ordering barriers.
        if let Err(error) = self.stage_first_drive_return(
            &players,
            &participants,
            responses
                .iter()
                .chain(&narrative_following)
                .chain(entries.iter().flat_map(|(_, calls)| calls)),
            &mut story_pending,
        ) {
            return self.refuse(error);
        }
        // Presentation events accompany the intro state notifications, so add
        // them before the queue bounds are checked.
        {
            let ctx = prologue::presentation::Context {
                logic: self.logic.as_deref(),
                ghosts: &logic_ghosts,
                players: &players,
                participants: &participants,
                content: self.prologue.as_deref(),
            };
            responses = match prologue::presentation::present(
                &ctx,
                responses,
                &mut deferred_presentation,
            ) {
                Ok(calls) => calls,
                Err(error) => return self.refuse(error),
            };
            narrative_following = match prologue::presentation::present(
                &ctx,
                narrative_following,
                &mut deferred_presentation,
            ) {
                Ok(calls) => calls,
                Err(error) => return self.refuse(error),
            };
            for (_, calls) in entries.iter_mut() {
                *calls = match prologue::presentation::present(
                    &ctx,
                    std::mem::take(calls),
                    &mut deferred_presentation,
                ) {
                    Ok(calls) => calls,
                    Err(error) => return self.refuse(error),
                };
            }
            // The added events can take an entry past a reply group.
            let mut admitted = Vec::with_capacity(entries.len());
            for (section, calls) in entries {
                match admitted_entries(section, calls) {
                    Ok(split) => admitted.extend(split),
                    Err(error) => return self.refuse(error),
                }
            }
            entries = admitted;
        }
        let scene_membership = match self.stage_scene_membership(&mut players, &mut participants) {
            Ok(value) => value,
            Err(error) => return self.refuse(error),
        };
        match prologue::movies::sections(scene_membership.records, scene_membership.deleted) {
            // A narrative accept's frame carries the membership's output
            // (suppressvoip) in the accept's own section (Manu r5578).
            Ok(batch) => match narrative_accept {
                Some(intro) => match narrative::join_accept(&mut deferred_sections, intro, batch) {
                    Ok(rest) => sections.extend(rest),
                    Err(error) => return self.refuse(error),
                },
                None => sections.extend(batch),
            },
            Err(error) => return self.refuse(error),
        }
        deferred_sections = output::pack_motion(deferred_sections);
        if !records.is_empty() {
            let joined = Section {
                float_bits: None,
                flag: false,
                deleted: Vec::new(),
                setup: Some(Setup::Packed {
                    tag: None,
                    width: None,
                    axes: [None; 3],
                }),
                records,
            };
            // The presence logics leave in their participants' section when
            // they fit (official E1026: one frame), else right after it.
            if presence_records.is_empty() {
                sections.insert(0, joined);
            } else if let Some(merged) = presence::join_section(&joined, &presence_records) {
                sections.insert(0, merged);
            } else {
                let batch = match split_scenes(
                    presence_records,
                    nfs_world::application::OUTBOUND_FRAME_BITS - 96,
                ) {
                    Ok(batch) => batch,
                    Err(error) => return self.refuse(error),
                };
                sections.insert(0, joined);
                for (i, section) in batch.into_iter().enumerate() {
                    sections.insert(1 + i, section);
                }
            }
        }
        if let Some(crashes) = &crashes {
            let crashed = |rpc: &nfs_world::participants::HostRpc| {
                matches!(
                    rpc,
                    nfs_world::participants::HostRpc::SequenceStop(stop) if crashes.completed(stop.sequence)
                )
            };
            responses.retain(|rpc| !crashed(rpc));
            narrative_following.retain(|rpc| !crashed(rpc));
        }
        // Earlier transitions may own objects whose creation has not yet
        // reached the host. All output from this later frame must follow
        // those entries, including motion and callbacks naming the objects:
        // its sections queue behind them in the section/entry FIFO and its
        // calls wait for them (see `outbound`). Older replication/RPC queues
        // stay in place: their calls may need to precede a deletion in one
        // of the earlier entries. The frame's output keeps its kinds; turned
        // into entries, as the flush once needed, every client frame became
        // a barrier for later calls while one entry waited, and with the
        // session full the entries outgrew their bound and refused client
        // frames while race answers waited behind them.
        self.outbound.follow_entries();
        let section_slots = self
            .outbound
            .section_slots(sections.iter().chain(&deferred_sections));
        // Each queue this frame adds to, as (name, wanted, room).
        let bounds = [
            (
                "content",
                spawned.messages.len(),
                MAX_PENDING.saturating_sub(self.pending_content.len()),
            ),
            (
                "intro_presentation",
                deferred_presentation.len(),
                nfs_world::session::MAX_RPC_QUEUE
                    .saturating_sub(self.pending_intro_presentation.len()),
            ),
            (
                "returns",
                scheduled_returns.len(),
                MAX_PENDING.saturating_sub(self.pending_returns.len()),
            ),
            (
                "teleports",
                scheduled_teleports.len(),
                MAX_PENDING.saturating_sub(self.pending_teleports.len()),
            ),
            (
                "rpcs",
                responses.len() + narrative_following.len(),
                nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.outbound.rpcs.len()),
            ),
            (
                "sections",
                section_slots,
                self.section_admit_limit()
                    .saturating_sub(self.outbound.sections.len()),
            ),
            (
                "entries",
                entries.len(),
                MAX_PENDING.saturating_sub(self.outbound.entries.len()),
            ),
            (
                "binding_refreshes",
                scheduled_binding_refreshes.len(),
                MAX_PENDING.saturating_sub(self.pending_binding_refreshes.len()),
            ),
        ];
        if let Some(&(queue, wanted, room)) = bounds.iter().find(|(_, wanted, room)| wanted > room)
        {
            // Rate-limited with the refusal counter; names the queue that was full.
            if refusal::logged(self.refused.saturating_add(1)) {
                tracing::warn!(
                    queue,
                    wanted,
                    room,
                    pending = self.outbound.sections.len(),
                    pending_rpcs = self.outbound.rpcs.len(),
                    pending_entries = self.outbound.entries.len(),
                    "client frame refused at a listener queue bound"
                );
            }
            return self.refuse_at(RefusalSite::Bound(queue), replication::Error::Bound);
        }
        // The world host closes the session on a section or call it cannot
        // send (E1180), so check them here, before anything is committed.
        if let Some(error) = sections
            .iter()
            .chain(&deferred_sections)
            .chain(entries.iter().map(|(section, _)| section))
            .find_map(|section| section.encode().err())
            .or_else(|| {
                responses
                    .iter()
                    .chain(&narrative_following)
                    .chain(entries.iter().flat_map(|(_, calls)| calls))
                    .find_map(|call| call.encode().err())
            })
        {
            return self.refuse(error);
        }
        for participant in participants.in_free_roam() {
            if self.participants.stage(participant)
                == Some(nfs_world::participants::Stage::Crashing)
            {
                tracing::info!(
                    participant,
                    "crash recovery completed; driving context restored"
                );
            } else if !matches!(
                self.participants.stage(participant),
                Some(
                    nfs_world::participants::Stage::FreeRoam
                        | nfs_world::participants::Stage::ReturnPrompted
                )
            ) {
                tracing::info!(
                    participant,
                    "world entry completed; participant entered free roam"
                );
            }
        }
        self.players = players;
        self.own_peer_actions.extend(own_liveries);
        self.presence.state = presence;
        self.launchers = launchers;
        self.scene_membership = scene_membership.session;
        self.published_membership = scene_membership.published;
        self.participants = participants;
        self.opening = opening;
        self.selection = selection;
        self.selection_execution = selection_execution;
        self.story_pending = story_pending;
        self.pursuit_logic(pursuit_logic);
        self.tutorials = tutorial_sessions;
        self.licence_reported = licence_reported;
        self.held_alive = held_alive;
        self.activity_inside = activity_inside;
        self.intro_modes = intro_modes;
        self.intro_movies = intro_movies;
        self.narrative = narrative;
        self.intro_composites = intro_composites;
        self.garage_composites = garage_composites;
        self.pending_intro_presentation
            .extend(deferred_presentation);
        for (participant, key) in collectible_accepts {
            self.collectibles.accept(participant, key);
        }
        self.spot_modes_acked(mode_acks);
        for (car, checkpoint, seconds) in activity_checkpoints {
            self.activity_runs
                .queue_checkpoint(car, checkpoint, seconds);
        }
        for input in activity_mode_inputs {
            self.activity_runs.queue_mode_input(input);
        }
        for input in event_inputs {
            if self.event_state.inputs.len() >= events::MAX_INPUTS {
                tracing::warn!("owned event input queue full; input dropped");
                break;
            }
            self.event_state.inputs.push_back(input);
        }
        for participant in self.participants.waiting_garage() {
            if population
                .as_ref()
                .is_some_and(|p| p.all_loaded(participant))
                && self
                    .population
                    .as_ref()
                    .is_none_or(|p| !p.all_loaded(participant))
            {
                tracing::info!(
                    participant,
                    "garage vehicles loaded; waiting for garage readiness"
                );
            }
        }
        self.population = population;
        self.garage_presence = garage_presence;
        self.spawn_points = spawn_points;
        self.level_poll = level_poll;
        trigger_volumes
            .retain_vehicles(|id| world_cars.contains_key(&id) || delegated.contains_key(&id));
        self.world_cars = world_cars;
        self.trigger_volumes = trigger_volumes;
        self.vehicle_reports = vehicle_reports;
        self.traffic_reports = traffic_reports;
        self.world_activation = world_activation;
        self.deferred_deletions = deferred_deletions;
        self.pending_spawns.extend(scheduled_spawns);
        self.held_glass = held_glass;
        self.spawn_settled = spawn_settled;
        self.pending_settled.extend(scheduled_settled);
        self.arrivals = arrivals;
        self.selected_destinations = selected_destinations;
        self.returns = returns;
        self.pending_returns = pending_returns;
        self.crashes = crashes;
        if let Some(crashes) = &self.crashes {
            self.outbound.rpcs.retain(|rpc| !matches!(
                rpc,
                nfs_world::participants::HostRpc::SequenceStop(stop) if crashes.completed(stop.sequence)
            ));
        }
        for (participant, removed) in completed_returns {
            self.pending_spawns
                .retain(|s| s.notification.participant != participant);
            self.pending_settled.retain(|(_, p)| *p != participant);
            self.held_glass.remove(&participant);
            self.spawn_settled.remove(&participant);
            self.pending_teleports
                .retain(|(_, n, _)| n.vehicle != removed);
            self.pending_binding_refreshes
                .retain(|(_, p)| *p != participant);
            self.pending_returns
                .retain(|r| r.participant != participant);
            tracing::info!(
                participant,
                world_car = removed,
                "garage return completed; garage loading begins"
            );
        }
        self.pending_binding_refreshes
            .extend(scheduled_binding_refreshes);
        self.pending_returns.extend(scheduled_returns);
        if return_trace {
            self.return_trace_until = self.world_ms.saturating_add(returning::RETURN_TRACE_MS);
        }
        glass.retain_vehicles(|id| self.players.objects().get(id).is_some());
        self.glass = glass;
        self.customization = customization;
        self.driving_time = driving_time;
        for (participant, measurement) in driving_measurements {
            tracing::info!(
                participant,
                ?measurement,
                "owned driving timer sampled (local measurement)"
            );
        }
        for (participant, measurement) in measurements {
            tracing::info!(
                participant,
                ?measurement,
                "owned customization timer completed (local measurement)"
            );
        }
        for participant in &blocked {
            tracing::warn!(
                participant,
                entry = ?self.participants.entry(*participant),
                "owned garage entry inputs select an unmodeled branch; client stays in LoadingGarage90"
            );
        }
        for participant in entered {
            tracing::info!(
                participant,
                "owned waiting-for-garage sequence completed; participant entered CustomizationState87"
            );
        }
        self.sequences = sequences;
        self.equipment = equipment;
        self.garage_commands = garage_commands;
        self.logic_ghosts = logic_ghosts;
        self.logic_vehicles_fired = logic_vehicles_fired;
        self.pending_content.extend(spawned.messages);
        self.unsupported_rpcs += unsupported;
        self.unsupported_logic += unsupported_logic;
        self.scoring_state.reported.extend(scoring_reported);
        self.scoring_state.reports.extend(scoring_reports);
        self.scoring_state.nitrous = nitrous;
        self.scoring_state.reported.extend(nitrous_reported);
        // The frame's output joins the production order (see `outbound`);
        // its teleports wait for all of it.
        self.outbound
            .append_sections(sections.into_iter().chain(deferred_sections));
        self.outbound.extend_rpcs(responses);
        self.outbound
            .extend_rpcs_after_sections(narrative_following);
        self.queue_entries(entries);
        let barrier = self.outbound.barrier();
        self.pending_teleports.extend(
            scheduled_teleports
                .into_iter()
                .map(|(at, command)| (at, command, barrier)),
        );
        self.messages = messages;
        self.client_info = client_info;
        if let Some(profile) = performance_profile {
            self.performance_profile = Some(profile);
        }
        if let Some(next) = challenges {
            self.challenges = next;
        }
        if let Some(next) = recommendations {
            self.recommendations = next;
        }
        self.stats.record(&parsed, files)
    }
}
