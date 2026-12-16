// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Server-owned police pursuit runtime for one connected player listener:
//! drives the sans-IO `nfs_world::pursuit::Engine` from live vehicle motion,
//! cop observations and infractions, mirrors pursuit state into the Outlaw
//! scoring interpreter (#91), and queues atomic durable fine/REP commits via
//! `nfs_services::pursuit_outcomes`.
use super::*;
use crate::event_logic;
use nfs_content::events::Binding as EventBinding;
use nfs_content::police::EscapeGameMode;
#[cfg(test)]
use nfs_content::police::{Content as PoliceContent, FineLimiter as ContentLimiter};
use nfs_world::game_mode::Arguments;
use nfs_world::participants::HostRpc;
use nfs_world::pursuit::{
    Config, CopGoal, CopObservation, DEFAULT_COOLDOWN_DURATION, DEFAULT_EXCESSIVE_SPEEDING_MPS,
    DEFAULT_PERIODIC_BASE_FINE, DEFAULT_SIGHT_RANGE, DEFAULT_SPEEDING_MPS, Engine, Event,
    FineLimiter, FineRule, KMH_TO_MPS, Outcome, Phase, Snapshot, TickInput, actions,
};
use nfs_world::replication::{entity, players::ai, pursuit as rep_pursuit};

/// `Levels/Genesis01/Cops` sublevel content key (`0x71d2_b58e`).
const DEFAULT_COPS_SCENE_KEY: u32 = 0x71d2_b58e;
/// `PursuitManagerEntityData` serializer index in `Levels/Genesis01/Cops`.
const DEFAULT_PURSUIT_MANAGER_SERIALIZER: usize = 1;
/// One host frame between EscapeGameMode creation and its launcher RPC call.
const ESCAPE_GM_FOLLOW_MS: u64 = 100;
/// Hold the Evaded/Surrendered state long enough for the client results HUD.
const ESCAPE_GM_RESULTS_HOLD_MS: u64 = 5_000;
/// Hold the Busted state long enough for the Busted camera and fine summary to finish.
const ESCAPE_GM_BUSTED_HOLD_MS: u64 = 11_500;
/// Delay between sending `Final` + `Root` end and deleting the `EscapeGameMode` ghost.
const ESCAPE_GM_FINAL_LEAVE_MS: u64 = 250;
/// Grace period (ms) after a pursuit ends/tears down before proximity bump re-triggers one.
const POST_OUTCOME_BUMP_COOLDOWN_MS: u64 = 15_000;

/// Maximum distance (meters) before a delegated police car is retired.
const COP_RETIRE_DIST_SQ: f32 = 850.0 * 850.0;
/// Grace period (ms) after spawn before distance retirement applies.
const COP_SPAWN_GRACE_MS: u64 = 2_000;
/// Hard cap on simultaneously active police cars per session.
const MAX_ACTIVE_COPS: usize = 6;
/// Maximum distance (meters) from the player within which a police station's parked cruiser spawns.
const STATION_SPAWN_RADIUS_SQ: f32 = 600.0 * 600.0;
/// Minimum distance (meters) from the player before spawning a parked station cruiser.
const STATION_MIN_DIST_SQ: f32 = 45.0 * 45.0;
/// Distance (meters) within which a player collision report counts as hitting a cop.
const COP_COLLISION_RADIUS_SQ: f32 = 14.0 * 14.0;
/// Direct physical contact distance (meters) that triggers `COP_SMASH` when
/// bumping a patrol cop even if no scoring collision report arrives.
const COP_BUMP_RADIUS_SQ: f32 = 4.2 * 4.2;
/// Distance (meters) within which doing a burnout in front of a cop triggers `HOONING`.
const COP_BURNOUT_RADIUS_SQ: f32 = 75.0 * 75.0;

/// Visual heat level at which police begin deploying roadblocks ahead of the player.
const ROADBLOCK_MIN_VISUAL_HEAT: u8 = 3;
/// Maximum number of simultaneously deployed roadblocks.
const MAX_DEPLOYED_ROADBLOCKS: usize = 4;
/// Minimum interval (ms) between roadblock deployment scans.
const ROADBLOCK_SCAN_INTERVAL_MS: u64 = 2_000;
/// Distance window (meters) ahead of the player to deploy a roadblock.
const ROADBLOCK_MIN_AHEAD_M: f32 = 110.0;
const ROADBLOCK_MAX_AHEAD_M: f32 = 500.0;
/// Minimum clearance (meters) from player/cops before deploying or timing out a roadblock.
const ROADBLOCK_CLEAR_RADIUS_SQ: f32 = 100.0 * 100.0;
/// Distance (meters) beyond which a deployed roadblock is removed.
const ROADBLOCK_DESPAWN_DIST_SQ: f32 = 580.0 * 580.0;
/// Lifetime (ms) after which a distant deployed roadblock is recycled.
const ROADBLOCK_MAX_AGE_MS: u64 = 45_000;
/// Native `RoadblockEntityData` method-0 word arguments (`1` = remove, `2` = deploy).
const ROADBLOCK_STATE_REMOVE: u32 = 1;
const ROADBLOCK_STATE_DEPLOY: u32 = 2;

/// Bit tag reserving pursuit batch IDs in the listener's session batch space
/// so they never collide with driving-scoring or event-completion batch IDs.
const PURSUIT_BATCH_TAG: u64 = 1 << 20;

/// Build a `nfs_world::pursuit::Config` from extracted Frostbite police content.
#[cfg(test)]
pub fn config_from_content(content: &PoliceContent) -> Config {
    let fine_rules = content
        .fine_descriptors
        .iter()
        .map(|d| FineRule {
            action: d.action,
            amount: d.amount,
            limiter: match d.limiter {
                ContentLimiter::None => FineLimiter::None,
                ContentLimiter::Timer => FineLimiter::Timer,
                ContentLimiter::OncePerChase => FineLimiter::OncePerChase,
            },
            limit_time: d.limit_time,
            is_pursuit_trigger: d.is_pursuit_trigger,
            is_no_surrender: d.is_no_surrender,
        })
        .collect();
    let cop_limits = content
        .heat_level_defs
        .iter()
        .map(|d| d.cop_limit.max(1))
        .collect();
    let max_heat = content
        .max_heat_per_outlaw_thread_unlocked
        .last()
        .copied()
        .unwrap_or(10)
        .min(content.heat_levels.len().saturating_sub(1) as u8);
    Config {
        fine_rules,
        excessive_speeding_extra_fine: content.excessive_speeding_extra_fine,
        periodic_fine_time: content.periodic_fine_time,
        periodic_base_fine: DEFAULT_PERIODIC_BASE_FINE,
        heat_levels: content.heat_levels.clone(),
        rep_per_heat: content.rep_per_heat.clone(),
        visual_heat_per_heat: content.visual_heat_per_heat.clone(),
        cop_limits,
        near_cop_radius: content.near_cop_radius,
        near_cop_fine_influence: content.near_cop_fine_influence,
        far_cop_radius: content.far_cop_radius,
        far_cop_fine_influence: content.far_cop_fine_influence,
        surrender_heat_level_threshold: content.surrender_heat_level_threshold,
        bust_time: content.escape.bust_time,
        bust_escape_time: content.escape.bust_escape_time,
        bust_min_target_speed: content.escape.bust_min_target_speed * KMH_TO_MPS,
        bust_max_target_speed: content.escape.bust_max_target_speed * KMH_TO_MPS,
        busting_multiple_cop_bonus: content.escape.busting_multiple_cop_bonus,
        bust_target_begin_max_range: content.escape.bust_target_begin_max_range,
        bust_target_end_min_range: content.escape.bust_target_end_min_range,
        cooldown_dist_threshold: content.escape.cooldown_dist_threshold,
        time_hidden_until_cooldown: content.escape.time_hidden_until_cooldown,
        time_before_cooldown_allowed: content.escape.time_before_cooldown_allowed,
        cooldown_duration: DEFAULT_COOLDOWN_DURATION,
        max_heat,
        speeding_mps: DEFAULT_SPEEDING_MPS,
        excessive_speeding_mps: DEFAULT_EXCESSIVE_SPEEDING_MPS,
        sight_range: DEFAULT_SIGHT_RANGE,
    }
}

/// Authored Genesis01 baseline configuration used when prepared police content
/// is not supplied explicitly (e.g. unit fixtures).
pub fn default_config() -> Config {
    Config {
        fine_rules: vec![
            FineRule {
                action: actions::SPOTTED,
                amount: 100,
                limiter: FineLimiter::None,
                limit_time: 0.0,
                is_pursuit_trigger: false,
                is_no_surrender: false,
            },
            FineRule {
                action: actions::COP_JOIN,
                amount: 50,
                limiter: FineLimiter::None,
                limit_time: 0.0,
                is_pursuit_trigger: false,
                is_no_surrender: false,
            },
            FineRule {
                action: actions::COP_SMASH,
                amount: 150,
                limiter: FineLimiter::Timer,
                limit_time: 5.0,
                is_pursuit_trigger: true,
                is_no_surrender: false,
            },
            FineRule {
                action: actions::COP_GRIND,
                amount: 50,
                limiter: FineLimiter::Timer,
                limit_time: 5.0,
                is_pursuit_trigger: false,
                is_no_surrender: false,
            },
            FineRule {
                action: actions::COP_TAKEDOWN,
                amount: 2500,
                limiter: FineLimiter::None,
                limit_time: 0.0,
                is_pursuit_trigger: false,
                is_no_surrender: false,
            },
            FineRule {
                action: actions::VEHICLE_COLLISION,
                amount: 75,
                limiter: FineLimiter::Timer,
                limit_time: 5.0,
                is_pursuit_trigger: false,
                is_no_surrender: false,
            },
            FineRule {
                action: actions::SPEEDING,
                amount: 50,
                limiter: FineLimiter::Timer,
                limit_time: 5.0,
                is_pursuit_trigger: true,
                is_no_surrender: false,
            },
            FineRule {
                action: actions::EXCESSIVE_SPEEDING,
                amount: 75,
                limiter: FineLimiter::Timer,
                limit_time: 5.0,
                is_pursuit_trigger: true,
                is_no_surrender: false,
            },
            FineRule {
                action: actions::HOONING,
                amount: 25,
                limiter: FineLimiter::Timer,
                limit_time: 5.0,
                is_pursuit_trigger: true,
                is_no_surrender: false,
            },
        ],
        excessive_speeding_extra_fine: 20,
        periodic_fine_time: 5.0,
        periodic_base_fine: DEFAULT_PERIODIC_BASE_FINE,
        heat_levels: vec![
            100, 500, 1500, 3000, 5000, 8000, 11000, 14000, 17000, 25000, 1_000_000,
        ],
        rep_per_heat: vec![
            0, 100, 1000, 2500, 5000, 10000, 20000, 40000, 57000, 70000, 100000,
        ],
        visual_heat_per_heat: vec![1, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5],
        cop_limits: vec![1, 1, 2, 2, 2, 3, 3, 4, 4, 5],
        near_cop_radius: 15.0,
        near_cop_fine_influence: 0.25,
        far_cop_radius: 30.0,
        far_cop_fine_influence: 0.1,
        surrender_heat_level_threshold: 1,
        bust_time: 4.0,
        bust_escape_time: 2.0,
        bust_min_target_speed: 10.0 * KMH_TO_MPS,
        bust_max_target_speed: 25.0 * KMH_TO_MPS,
        busting_multiple_cop_bonus: 0.2,
        bust_target_begin_max_range: 18.0,
        bust_target_end_min_range: 24.0,
        cooldown_dist_threshold: 250.0,
        time_hidden_until_cooldown: 4.0,
        time_before_cooldown_allowed: 5.0,
        cooldown_duration: DEFAULT_COOLDOWN_DURATION,
        max_heat: 10,
        speeding_mps: DEFAULT_SPEEDING_MPS,
        excessive_speeding_mps: DEFAULT_EXCESSIVE_SPEEDING_MPS,
        sight_range: DEFAULT_SIGHT_RANGE,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EscapeState {
    Escape,
    Cooldown,
    Evaded,
    Busted,
    Surrendered,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EscapeCleanup {
    Active,
    ResultsHold { until_ms: u64 },
    FinalSent { delete_at_ms: u64 },
}

#[derive(Clone, Debug)]
struct EscapeSession {
    ghost: u16,
    state: EscapeState,
    launcher_sent: bool,
    spawned_at_ms: u64,
    cleanup: EscapeCleanup,
    stats_logic_ghost: Option<u16>,
    vfx_logic_ghost: Option<u16>,
    child_logics: Vec<u16>,
    busted_sequence: Option<u16>,
    busted_outcome: bool,
}

#[derive(Clone, Debug)]
struct ParticipantPursuit {
    engine: Engine,
    in_pursuit: bool,
    pending_infractions: Vec<u32>,
    pending_fine_rpcs: Vec<(u32, u32)>,
    info_ghost: Option<u16>,
    pursuit_id: u32,
    game_mode: Option<EscapeSession>,
    last_outcome: Option<Outcome>,
    retrigger_cooldown_until_ms: u64,
}

#[derive(Clone, Debug)]
struct CopUnit {
    slot: Option<u64>,
    station: Option<usize>,
    ids: ai::Ids,
    goal: CopGoal,
    siren: bool,
    search_light: bool,
    born_ms: u64,
    position: [f32; 3],
}

#[derive(Clone, Debug)]
pub(super) struct Runtime {
    config: Config,
    cops_scene_key: u32,
    pursuit_manager_serializer: usize,
    escape_game_mode: Option<std::sync::Arc<EscapeGameMode>>,
    pursuits: BTreeMap<u16, ParticipantPursuit>,
    /// Active cop participants/vehicles and their latest world positions.
    cops: BTreeMap<u16, [f32; 3]>,
    /// Latest player positions used to match reference-less collision reports.
    player_positions: BTreeMap<u16, [f32; 3]>,
    /// Latest player velocities used to project roadblocks ahead of a chased player.
    player_velocities: BTreeMap<u16, [f32; 3]>,
    /// Spawned police AI vehicles keyed by host spawn key (`POLICE_KEY_START..`).
    units: BTreeMap<u64, CopUnit>,
    /// Currently deployed roadblocks (`index into EscapeGameMode::roadblocks -> deployed_at_ms`).
    deployed_roadblocks: BTreeMap<usize, u64>,
    last_roadblock_scan_ms: u64,
    prefer_breakable_roadblock: bool,
    authority: nfs_world::replication::vehicle::authority::Registry,
    next_key: u64,
    next_pursuit_id: u32,
    completed_ordinal: u64,
    disabled: bool,
}

impl Default for Runtime {
    fn default() -> Self {
        Self::new(default_config())
    }
}

impl Runtime {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            cops_scene_key: DEFAULT_COPS_SCENE_KEY,
            pursuit_manager_serializer: DEFAULT_PURSUIT_MANAGER_SERIALIZER,
            escape_game_mode: None,
            pursuits: BTreeMap::new(),
            cops: BTreeMap::new(),
            player_positions: BTreeMap::new(),
            player_velocities: BTreeMap::new(),
            units: BTreeMap::new(),
            deployed_roadblocks: BTreeMap::new(),
            last_roadblock_scan_ms: 0,
            prefer_breakable_roadblock: true,
            authority: nfs_world::replication::vehicle::authority::Registry::default(),
            next_key: crate::traffic_content::population::POLICE_KEY_START,
            next_pursuit_id: 0,
            completed_ordinal: 0,
            disabled: false,
        }
    }

    pub fn locations(&self) -> Vec<(u16, [f32; 3])> {
        self.units
            .values()
            .filter(|u| matches!(u.goal, CopGoal::Chase | CopGoal::Search))
            .map(|u| (u.ids.participant, u.position))
            .collect()
    }

    pub fn delegated(&self, world: &Players, connection: u8, persona: u64) -> BTreeMap<u16, u64> {
        self.units
            .keys()
            .filter_map(|&key| {
                world
                    .ai_ids(connection, persona, key)
                    .map(|ids| (ids.vehicle, key))
            })
            .collect()
    }

    #[cfg(test)]
    pub fn register_cop(&mut self, participant: u16, position: [f32; 3]) {
        self.cops.insert(participant, position);
    }

    pub fn is_cop(&self, participant: u16) -> bool {
        self.cops.contains_key(&participant)
    }

    /// True while `participant` is actively chased or has a live pursuit
    /// `EscapeGameMode` (used to block voluntary garage entry during chases).
    pub(super) fn in_pursuit(&self, participant: u16) -> bool {
        self.pursuits
            .get(&participant)
            .is_some_and(|p| p.in_pursuit || p.game_mode.is_some())
    }

    /// Client acknowledged completion of the Busted cutscene sequence.
    pub(super) fn complete_busted_sequence(&mut self, ghost: u16, now_ms: u64) -> bool {
        for entry in self.pursuits.values_mut() {
            if let Some(session) = entry.game_mode.as_mut()
                && session.busted_sequence == Some(ghost)
                && matches!(session.cleanup, EscapeCleanup::ResultsHold { .. })
            {
                session.cleanup = EscapeCleanup::ResultsHold { until_ms: now_ms };
                return true;
            }
        }
        false
    }

    pub fn record_player_collision(&mut self, participant: u16, reference: Option<u16>) {
        if self.disabled {
            return;
        }
        let hit_cop = reference.is_some_and(|target| self.is_cop(target))
            || self.player_positions.get(&participant).is_some_and(|&pos| {
                self.cops.values().any(|&cop| {
                    let dx = pos[0] - cop[0];
                    let dy = pos[1] - cop[1];
                    let dz = pos[2] - cop[2];
                    dx * dx + dy * dy + dz * dz <= COP_COLLISION_RADIUS_SQ
                })
            });
        if hit_cop {
            self.record_infraction(participant, actions::COP_SMASH);
        }
    }

    pub fn record_infraction(&mut self, participant: u16, action: u32) {
        if self.disabled {
            return;
        }
        let config = self.config.clone();
        let entry = self
            .pursuits
            .entry(participant)
            .or_insert_with(|| ParticipantPursuit {
                engine: Engine::new(config).expect("validated police config"),
                in_pursuit: false,
                pending_infractions: Vec::new(),
                pending_fine_rpcs: Vec::new(),
                info_ghost: None,
                pursuit_id: 0,
                game_mode: None,
                last_outcome: None,
                retrigger_cooldown_until_ms: 0,
            });
        if entry.pending_infractions.len() < 32 {
            entry.pending_infractions.push(action);
        }
    }

    pub fn abort(&mut self, participant: u16) -> bool {
        let Some(entry) = self.pursuits.get_mut(&participant) else {
            return false;
        };
        entry.pending_infractions.clear();
        entry.in_pursuit = false;
        entry.engine.abort()
    }

    #[cfg(test)]
    pub fn snapshot(&self, participant: u16, now_ms: u64) -> Option<Snapshot> {
        self.pursuits
            .get(&participant)
            .map(|p| p.engine.snapshot(now_ms))
    }

    fn cop_observations(&self) -> Vec<CopObservation> {
        self.cops
            .iter()
            .map(|(&participant, &position)| CopObservation {
                participant,
                position,
            })
            .collect()
    }
}

fn pursuit_pair_state(phase: Phase) -> u8 {
    match phase {
        Phase::Idle => 0,
        Phase::Chasing => 1,
        Phase::Cooldown => 2,
    }
}

fn quantize_progress(value: f32) -> f32 {
    (value.clamp(0.0, 1.0) * 50.0).round() / 50.0
}

fn pursuit_info_update(
    participant: u16,
    snapshot: &Snapshot,
    units: &BTreeMap<u64, CopUnit>,
) -> rep_pursuit::Update {
    let pair_state = pursuit_pair_state(snapshot.phase);
    let pairs: Vec<rep_pursuit::Pair> = units
        .values()
        .filter(|u| matches!(u.goal, CopGoal::Chase | CopGoal::Search))
        .take(rep_pursuit::MAX_PAIRS)
        .map(|u| rep_pursuit::Pair {
            reference: u.ids.participant,
            value: pair_state,
        })
        .collect();
    rep_pursuit::Update {
        reference: Some(participant),
        pairs: Some(pairs),
        single: Some(snapshot.fine),
        value4: Some(snapshot.heat.min(15)),
        value3: Some(pair_state),
        two: Some([
            quantize_progress(snapshot.bust_progress).to_bits(),
            quantize_progress(snapshot.cooldown_progress).to_bits(),
        ]),
        flag: Some(snapshot.in_pursuit),
        ..Default::default()
    }
}

fn escape_state_index(gm: &EscapeGameMode, state: EscapeState) -> usize {
    match state {
        EscapeState::Escape => gm.escape_state,
        EscapeState::Cooldown => gm.cooldown_state,
        EscapeState::Evaded => gm.evaded_state,
        EscapeState::Busted => gm.busted_state,
        EscapeState::Surrendered => gm.surrendered_state,
    }
}

fn build_escape_game_mode_creation(
    gm: &EscapeGameMode,
    world: &replication::state::World,
    participant: u16,
    start_seconds: f64,
    max_heat: u8,
) -> Result<(entity::creation::Creation, entity::creation::Content), replication::Error> {
    let layout = &gm.layout;
    let mut bindings = [(0, 0); 3];
    for (slot, &(key, serializer)) in gm.root_bindings.iter().enumerate() {
        bindings[slot] = world
            .scene_endpoint(key, serializer)
            .ok_or(replication::Error::UnknownObject)?;
    }
    let kinds: Vec<entity::Kind> = layout.fields.iter().map(|f| f.kind).collect();
    let shape = nfs_world::game_mode::authored::Blueprint::new(
        layout.asset,
        layout.sub_id,
        layout.bus_count,
        &kinds,
    )?;
    let mut creation = shape.creation(
        nfs_world::game_mode::authored::Instance {
            bindings,
            participant,
            start_seconds: start_seconds.max(0.0),
            age_seconds: 0.0,
            laps: 1,
            waypoints: Vec::new(),
            members: BTreeSet::from([gm.escape_state]),
        },
        |index| {
            let binding = layout
                .fields
                .get(index)
                .and_then(|f| f.binding)
                .ok_or(replication::Error::Unsupported)?;
            match binding {
                EventBinding::Scene {
                    content_key,
                    serializer,
                } => world
                    .scene_endpoint(content_key, serializer)
                    .ok_or(replication::Error::UnknownObject),
                EventBinding::GameMode { .. } | EventBinding::Participant { .. } => {
                    Err(replication::Error::Unsupported)
                }
            }
        },
    )?;
    // Initialize CopFineTracker FineSnapshot values `[heat, min, max]` with
    // the full unlocked max_heat so all 5 visual heat stages appear on the HUD
    // and fill progressively as fines accumulate.
    if let Some(initial) = creation.body.initial.as_mut() {
        let max_h = i8::try_from(max_heat).unwrap_or(10);
        for value in initial.iter_mut() {
            if let entity::Initial::RpcCopFineTracker { snapshot, .. } = value {
                snapshot.values = [0, 0, max_h];
            }
        }
    }
    let entries: Vec<(u16, u16)> = layout
        .catalog
        .iter()
        .map(|&(class_id, count)| {
            Ok((
                u16::try_from(class_id).map_err(|_| replication::Error::Bound)?,
                u16::try_from(count).map_err(|_| replication::Error::Bound)?,
            ))
        })
        .collect::<Result<_, replication::Error>>()?;
    let catalog = entity::creation::Catalog::new(layout.asset.bundle, &entries)?;
    let profile = entity::Profile::new(&kinds)?;
    let content = entity::creation::Content::new(vec![catalog], vec![(layout.asset, profile)])?;
    creation.encode(&content)?;
    Ok((creation, content))
}

fn spawn_escape_child_logic(
    players: &mut Players,
    layout: &nfs_content::events::Layout,
    gm_layout: &nfs_content::events::Layout,
    gm_ghost: u16,
    participant: u16,
) -> Result<replication::Record, replication::Error> {
    let world = players.objects();
    let creation = event_logic::logic_creation(
        layout,
        gm_ghost,
        participant,
        |binding| match binding {
            EventBinding::Scene {
                content_key,
                serializer,
            } => world
                .scene_endpoint(content_key, serializer)
                .ok_or(replication::Error::UnknownObject),
            EventBinding::GameMode { serializer } => {
                let sel = event_logic::selector(gm_layout, serializer)?;
                Ok((gm_ghost, sel))
            }
            EventBinding::Participant { .. } => Err(replication::Error::Unsupported),
        },
        &|_, _| None,
    )?;
    let entries: Vec<(u16, u16)> = layout
        .catalog
        .iter()
        .map(|&(class_id, count)| {
            Ok((
                u16::try_from(class_id).map_err(|_| replication::Error::Bound)?,
                u16::try_from(count).map_err(|_| replication::Error::Bound)?,
            ))
        })
        .collect::<Result<_, replication::Error>>()?;
    let catalog = entity::creation::Catalog::new(layout.asset.bundle, &entries)?;
    let kinds: Vec<entity::Kind> = layout.fields.iter().map(|f| f.kind).collect();
    let profile = entity::Profile::new(&kinds)?;
    let content = entity::creation::Content::new(vec![catalog], vec![(layout.asset, profile)])?;
    creation.encode(&content)?;
    players
        .spawn_entities(vec![creation], &content)?
        .into_iter()
        .next()
        .ok_or(replication::Error::Shape)
}

fn spawn_busted_sequence(
    players: &mut Players,
    gm: &EscapeGameMode,
    gm_ghost: u16,
    participant: u16,
    fine: u32,
    duration_s: u32,
) -> Result<replication::Record, replication::Error> {
    let layout = gm
        .busted_sequence
        .as_ref()
        .ok_or(replication::Error::Unsupported)?;
    let sequence_manager = gm.sequence_manager.ok_or(replication::Error::Unsupported)?;
    let gm_layout = &gm.layout;
    let world = players.objects();
    let manager = world
        .scene_endpoint(sequence_manager.0, sequence_manager.1)
        .ok_or(replication::Error::UnknownObject)?;
    let kinds: Vec<entity::Kind> = layout.fields.iter().map(|f| f.kind).collect();
    let blueprint = nfs_world::sequences::authored::Blueprint::new(
        layout.asset,
        layout.sub_id,
        layout.bus_count,
        &kinds,
    )?;
    let mut creation = blueprint.creation(
        nfs_world::sequences::authored::Instance {
            manager,
            number: 0,
            participant,
        },
        |index| {
            let binding = layout
                .fields
                .get(index)
                .and_then(|f| f.binding)
                .ok_or(replication::Error::Unsupported)?;
            match binding {
                EventBinding::Scene {
                    content_key,
                    serializer,
                } => world
                    .scene_endpoint(content_key, serializer)
                    .ok_or(replication::Error::UnknownObject),
                EventBinding::GameMode { serializer } => {
                    let sel = event_logic::selector(gm_layout, serializer)?;
                    Ok((gm_ghost, sel))
                }
                EventBinding::Participant { .. } => Err(replication::Error::Unsupported),
            }
        },
    )?;
    if let Some(initial) = creation.body.initial.as_mut() {
        for value in initial.iter_mut() {
            if let entity::Initial::RpcPursuitResult { snapshot, .. } = value {
                snapshot.words = [fine, duration_s];
                snapshot.tag = 0;
            }
        }
    }
    let entries: Vec<(u16, u16)> = layout
        .catalog
        .iter()
        .map(|&(class_id, count)| {
            Ok((
                u16::try_from(class_id).map_err(|_| replication::Error::Bound)?,
                u16::try_from(count).map_err(|_| replication::Error::Bound)?,
            ))
        })
        .collect::<Result<_, replication::Error>>()?;
    let catalog = entity::creation::Catalog::new(layout.asset.bundle, &entries)?;
    let profile = entity::Profile::new(&kinds)?;
    let content = entity::creation::Content::new(vec![catalog], vec![(layout.asset, profile)])?;
    creation.encode(&content)?;
    players
        .spawn_entities(vec![creation], &content)?
        .into_iter()
        .next()
        .ok_or(replication::Error::Shape)
}

fn escape_synced_fields(
    gm: &EscapeGameMode,
    participant: u16,
    snapshot: &Snapshot,
    units: &BTreeMap<u64, CopUnit>,
    player_pos: Option<[f32; 3]>,
) -> Vec<Option<entity::Update>> {
    let mut fields = vec![None; gm.layout.fields.len()];
    let bust_q = (snapshot.bust_progress.clamp(0.0, 1.0) * 100.0).round() / 100.0;
    let cooldown_q = quantize_progress(snapshot.cooldown_progress);
    let closest_cop_dist = player_pos
        .and_then(|pos| {
            units
                .values()
                .map(|u| {
                    let dx = pos[0] - u.position[0];
                    let dy = pos[1] - u.position[1];
                    let dz = pos[2] - u.position[2];
                    (dx * dx + dy * dy + dz * dz).sqrt()
                })
                .reduce(f32::min)
        })
        .map(|d| d.round())
        .unwrap_or(999.0);
    let cops: Vec<u16> = units
        .values()
        .filter(|u| matches!(u.goal, CopGoal::Chase | CopGoal::Search))
        .map(|u| u.ids.participant)
        .collect();
    for (i, field) in gm.layout.fields.iter().enumerate() {
        match (field.kind, field.asset.as_str(), field.object) {
            (
                entity::Kind::FloatProperty,
                "gameplay/cops/gamemodes/escapegamemodestateprefab",
                1,
            ) => {
                fields[i] = Some(entity::Update::FloatProperty(Some(bust_q.to_bits())));
            }
            (
                entity::Kind::BoolProperty,
                "gameplay/cops/gamemodes/escapegamemodestateprefab",
                2,
            ) => {
                fields[i] = Some(entity::Update::BoolProperty(Some(
                    snapshot.surrender_prompt,
                )));
            }
            (
                entity::Kind::BoolProperty,
                "gameplay/cops/gamemodes/escapegamemodestateprefab",
                3,
            ) => {
                // Property 483901375: BustingEnabled / active chase (false during
                // low-heat pull-over grace period, true once resisting arrest begins).
                fields[i] = Some(entity::Update::BoolProperty(Some(
                    snapshot.resisting_arrest,
                )));
            }
            (
                entity::Kind::BoolProperty,
                "gameplay/cops/gamemodes/escapegamemodestateprefab",
                4,
            ) => {
                // Property -497476105: CanSurrender / Pull Over status (true during
                // grace period -> displays "PULL OVER TO PAY FINE"; false after
                // grace period -> displays the pursuit timer).
                fields[i] = Some(entity::Update::BoolProperty(Some(
                    snapshot.surrender_eligible,
                )));
            }
            (
                entity::Kind::FloatProperty,
                "gameplay/cops/gamemodes/cooldowngamemodestateprefab",
                1 | 2,
            ) => {
                fields[i] = Some(entity::Update::FloatProperty(Some(cooldown_q.to_bits())));
            }
            (entity::Kind::I32Property, "gameplay/cops/gamemodes/escapegamemode", 7) => {
                fields[i] = Some(entity::Update::I32Property(Some(
                    snapshot.fine.min(i32::MAX as u32) as i32,
                )));
            }
            (entity::Kind::I32Property, "gameplay/cops/gamemodes/escapegamemode", 6) => {
                fields[i] = Some(entity::Update::I32Property(Some(i32::from(snapshot.heat))));
            }
            (entity::Kind::FloatProperty, "gameplay/cops/gamemodes/escapegamemode", 1) => {
                fields[i] = Some(entity::Update::FloatProperty(Some(
                    closest_cop_dist.to_bits(),
                )));
            }
            (entity::Kind::RpcCopFineTracker, _, _) => {
                // Creation sets FineSnapshot [0, 0, max_heat] (5 HUD stages);
                // ghost updates carry the current heat level (0..=max_heat ->
                // Visual Heat 1..=5).
                fields[i] = Some(entity::Update::CopFineTracker(Some(snapshot.heat as i8)));
            }
            (entity::Kind::RpcBoolUpdate, _, _) => {
                fields[i] = Some(entity::Update::BoolProperty(Some(snapshot.in_pursuit)));
            }
            (entity::Kind::RpcCopMapUpdate, _, _) => {
                fields[i] = Some(entity::Update::CopMap(Some(cops.clone())));
            }
            (entity::Kind::RpcChaseUpdate, _, _) => {
                fields[i] = Some(entity::Update::Chase(entity::ChaseUpdate {
                    value: Some(snapshot.heat),
                    participant: Some(participant),
                    flag: Some(snapshot.in_pursuit),
                }));
            }
            (entity::Kind::RpcTargetVisibilityUpdate, _, _) => {
                fields[i] = Some(entity::Update::TargetVisibility(
                    entity::TargetVisibilityUpdate {
                        participant: Some(participant),
                        references: Some(cops.clone()),
                    },
                ));
            }
            _ => {}
        }
    }
    fields
}

impl PlayerListener {
    pub(in crate::net) fn with_police_game_mode(
        mut self,
        gm: Option<std::sync::Arc<EscapeGameMode>>,
    ) -> Self {
        if let Some(ref mode) = gm {
            self.police.cops_scene_key = mode.launcher_scene_key;
            self.police.pursuit_manager_serializer = mode.launcher_serializer;
            tracing::info!(
                station_spawns = mode.station_spawns.len(),
                roadblocks = mode.roadblocks.len(),
                breakable_roadblocks = mode.roadblocks.iter().filter(|r| r.breakable).count(),
                "police EscapeGameMode content attached"
            );
        }
        self.police.escape_game_mode = gm;
        self
    }
    pub(in crate::net) fn advance_police(&mut self, now_ms: u64) -> Result<(), replication::Error> {
        if self.police.disabled {
            return Ok(());
        }
        let focus = self.ai_focus()?;
        let connection = HOST_SELECTOR as u8;

        // Refresh live positions of any spawned police vehicles from client physics.
        let mut live_cops = BTreeMap::new();
        for (&key, unit) in &mut self.police.units {
            if let Ok(physics) = self
                .players
                .ai_vehicle_physics(connection, self.persona, key)
                && let Ok(motion) = physics.decode([0.; 3])
            {
                unit.position = motion.position;
            }
            live_cops.insert(unit.ids.participant, unit.position);
            live_cops.insert(unit.ids.vehicle, unit.position);
        }
        if !self.police.units.is_empty() {
            self.police.cops = live_cops;
        }

        let cops = self.police.cop_observations();
        let mut outcomes: Vec<(u16, Outcome)> = Vec::new();
        let mut pursuit_toggles: Vec<(u16, bool)> = Vec::new();
        let mut desired_cops: usize = if focus.is_empty() { 0 } else { 1 };
        let mut target_goal = CopGoal::Patrol;
        let mut target_siren = false;
        let mut target_light = false;
        let mut primary_target: Option<(u16, [f32; 3])> = focus.first().map(|f| (f.id, f.position));

        for f in &focus {
            self.police.player_positions.insert(f.id, f.position);
            self.police.player_velocities.insert(f.id, f.velocity);
            let speed_mps = (f.velocity[0] * f.velocity[0]
                + f.velocity[1] * f.velocity[1]
                + f.velocity[2] * f.velocity[2])
                .sqrt();
            let is_burnout = self
                .world_cars
                .iter()
                .find(|(_, (owner, ready))| *owner == f.id && *ready)
                .and_then(|(&car, _)| {
                    self.players
                        .vehicle_physics(connection, self.persona, car)
                        .ok()
                })
                .and_then(|physics| {
                    nfs_world::scoring::burnout::Controls::from_wire(&physics.controls, None)
                        .ok()
                        .flatten()
                })
                .is_some_and(|b| {
                    b.throttle > 0.25
                        && (b.slip[0].min(b.slip[1]) > 1.0 || b.slip[2].min(b.slip[3]) > 1.0)
                });
            let config = self.police.config.clone();
            let entry = self
                .police
                .pursuits
                .entry(f.id)
                .or_insert_with(|| ParticipantPursuit {
                    engine: Engine::new(config).expect("validated police config"),
                    in_pursuit: false,
                    pending_infractions: Vec::new(),
                    pending_fine_rpcs: Vec::new(),
                    info_ghost: None,
                    pursuit_id: 0,
                    game_mode: None,
                    last_outcome: None,
                    retrigger_cooldown_until_ms: 0,
                });
            let mut infractions = std::mem::take(&mut entry.pending_infractions);
            // Direct physical bump against a patrol cop starts a pursuit immediately
            // even if the client's scoring collision query didn't fire.
            if !entry.in_pursuit
                && now_ms >= entry.retrigger_cooldown_until_ms
                && cops.iter().any(|c| {
                    let dx = f.position[0] - c.position[0];
                    let dy = f.position[1] - c.position[1];
                    let dz = f.position[2] - c.position[2];
                    dx * dx + dy * dy + dz * dz <= COP_BUMP_RADIUS_SQ
                })
            {
                infractions.push(actions::COP_SMASH);
            }
            // Doing a burnout in front of a nearby patrol/station cop triggers a pursuit.
            if !entry.in_pursuit
                && now_ms >= entry.retrigger_cooldown_until_ms
                && is_burnout
                && cops.iter().any(|c| {
                    let dx = f.position[0] - c.position[0];
                    let dy = f.position[1] - c.position[1];
                    let dz = f.position[2] - c.position[2];
                    dx * dx + dy * dy + dz * dz <= COP_BURNOUT_RADIUS_SQ
                })
            {
                infractions.push(actions::HOONING);
            }
            let output = match entry.engine.advance(TickInput {
                now_ms,
                player_position: f.position,
                player_speed_mps: speed_mps,
                cops: &cops,
                infractions: &infractions,
            }) {
                Ok(out) => out,
                Err(nfs_world::pursuit::Error::ClockReversed) => continue,
                Err(nfs_world::pursuit::Error::InvalidConfig) => {
                    self.police.disabled = true;
                    return Ok(());
                }
            };
            if output.snapshot.in_pursuit {
                desired_cops = desired_cops
                    .max(usize::from(output.snapshot.desired_cops))
                    .min(MAX_ACTIVE_COPS);
                target_goal = output.snapshot.cop_goal;
                target_siren = output.snapshot.siren_active;
                target_light = output.snapshot.phase != Phase::Idle;
                primary_target = Some((f.id, f.position));
            }
            if output.snapshot.in_pursuit != entry.in_pursuit {
                entry.in_pursuit = output.snapshot.in_pursuit;
                pursuit_toggles.push((f.id, entry.in_pursuit));
            }
            for event in output.events {
                match event {
                    Event::Activated {
                        trigger_action,
                        fine,
                        heat,
                        visual_heat,
                    } => {
                        entry.pending_fine_rpcs.clear();
                        tracing::info!(
                            participant = f.id,
                            trigger_action,
                            fine,
                            heat,
                            visual_heat,
                            "police pursuit activated"
                        );
                    }
                    Event::FineAdded { action, amount } => {
                        entry.pending_fine_rpcs.push((action, amount));
                    }
                    Event::HeatChanged {
                        heat,
                        visual_heat,
                        desired_cops,
                    } => {
                        tracing::info!(
                            participant = f.id,
                            heat,
                            visual_heat,
                            desired_cops,
                            "police pursuit heat escalated"
                        );
                    }
                    Event::EnteredCooldown => {
                        tracing::info!(participant = f.id, "police pursuit entered cooldown");
                    }
                    Event::ReturnedToChase => {
                        tracing::info!(participant = f.id, "police pursuit returned to chase");
                    }
                    Event::ResistingArrest {
                        fine,
                        heat,
                        visual_heat,
                    } => {
                        tracing::info!(
                            participant = f.id,
                            fine,
                            heat,
                            visual_heat,
                            "police pursuit escalated to resisting arrest"
                        );
                    }
                    Event::Completed(outcome) => {
                        entry.last_outcome = Some(outcome);
                        entry.retrigger_cooldown_until_ms =
                            now_ms.saturating_add(POST_OUTCOME_BUMP_COOLDOWN_MS);
                        outcomes.push((f.id, outcome));
                    }
                }
            }
        }

        // Propagate dynamic in-pursuit boolean property into Outlaw scoring (#91).
        for (participant, active) in pursuit_toggles {
            self.notify_scoring_pursuit(participant, active);
        }

        // Enqueue durable outcome commits (escape REP + stat, or bust fine debit + stat).
        for (participant, outcome) in outcomes {
            self.enqueue_pursuit_outcome(participant, outcome);
        }

        // Spawn, update or retire live police Crown Victoria vehicles when the
        // session has traffic content and outbound queue room.
        if !self.ai_busy()
            && let (Some(content), Some(population)) =
                (&self.traffic_content, &self.traffic_population)
        {
            let mut population = population.clone();
            let mut players = self.players.clone();
            let mut police = self.police.clone();
            let mut garage_pop = self.population.clone();
            let prev_regs = garage_pop.as_ref().map(|p| p.registrations().clone());
            let mut regs = prev_regs.clone();
            let mut content_messages: Vec<nfs_world::content::Message> = Vec::new();
            let mut combined = crate::traffic_content::population::Changes::default();

            // 1. Retire distant or excess cops (or all cops when focus is empty).
            let retire_keys: Vec<(u64, Option<u64>)> = police
                .units
                .iter()
                .filter(|(_, u)| {
                    focus.is_empty()
                        || (now_ms.saturating_sub(u.born_ms) > COP_SPAWN_GRACE_MS
                            && !focus.iter().any(|f| {
                                let dx = f.position[0] - u.position[0];
                                let dy = f.position[1] - u.position[1];
                                let dz = f.position[2] - u.position[2];
                                dx * dx + dy * dy + dz * dz <= COP_RETIRE_DIST_SQ
                            }))
                })
                .map(|(&k, u)| (k, u.slot))
                .collect();
            if !retire_keys.is_empty() {
                let retiring_participants: BTreeSet<u16> = retire_keys
                    .iter()
                    .filter_map(|(k, _)| police.units.get(k).map(|u| u.ids.participant))
                    .collect();
                for (&participant, entry) in &police.pursuits {
                    let Some(info_id) = entry.info_ghost else {
                        continue;
                    };
                    let snap = entry.engine.snapshot(now_ms);
                    let remaining_pairs: Vec<rep_pursuit::Pair> = police
                        .units
                        .values()
                        .filter(|u| !retiring_participants.contains(&u.ids.participant))
                        .map(|u| rep_pursuit::Pair {
                            reference: u.ids.participant,
                            value: pursuit_pair_state(snap.phase),
                        })
                        .collect();
                    if let Ok(Some(rec)) = players.update_pursuit_info(
                        info_id,
                        rep_pursuit::Update {
                            pairs: Some(remaining_pairs),
                            ..Default::default()
                        },
                    ) {
                        combined.records.push(rec);
                    }
                    let _ = participant;
                }
            }
            for (key, slot) in retire_keys {
                let removed = match slot {
                    Some(slot_key) => players
                        .remove_ai_slot(connection, self.persona, slot_key)
                        .map(|r| {
                            police.authority.remove_group(key);
                            let mut c = crate::traffic_content::population::Changes::default();
                            c.records.extend(r.records);
                            c.leave.extend(
                                r.leave
                                    .into_iter()
                                    .map(nfs_world::participants::HostRpc::Participant),
                            );
                            c.leave.extend(
                                r.untracked
                                    .into_iter()
                                    .map(nfs_world::participants::HostRpc::WorldActivation),
                            );
                            c.deleted.extend(r.deleted);
                            c
                        }),
                    None => {
                        population.remove_police_car(&mut players, connection, self.persona, key)
                    }
                };
                if let Ok(removed) = removed {
                    combined.leave.extend(removed.leave);
                    combined.records.extend(removed.records);
                    combined.deleted.extend(removed.deleted);
                    if let Some(unit) = police.units.remove(&key) {
                        police.cops.remove(&unit.ids.participant);
                        police.cops.remove(&unit.ids.vehicle);
                    }
                }
            }

            // 2. Update goals and siren/search-light state on active cops when phase changes.
            if let Some((target_id, focus_pos)) = primary_target {
                let to_update: Vec<(u64, CopGoal)> = police
                    .units
                    .iter()
                    .filter_map(|(&k, u)| {
                        let desired_goal = if target_goal == CopGoal::Patrol && u.station.is_some()
                        {
                            CopGoal::Parked
                        } else {
                            target_goal
                        };
                        (u.goal != desired_goal
                            || u.siren != target_siren
                            || u.search_light != target_light)
                            .then_some((k, desired_goal))
                    })
                    .collect();
                for (key, unit_goal) in to_update {
                    if let Ok(changed) = population.update_police_car(
                        &mut players,
                        connection,
                        self.persona,
                        key,
                        target_id,
                        unit_goal,
                        target_siren,
                        target_light,
                    ) {
                        combined.records.extend(changed.records);
                        combined.deleted.extend(changed.deleted);
                        if let Some(unit) = police.units.get_mut(&key) {
                            unit.goal = unit_goal;
                            unit.siren = target_siren;
                            unit.search_light = target_light;
                            tracing::info!(
                                participant = unit.ids.participant,
                                vehicle = unit.ids.vehicle,
                                goal = ?unit_goal,
                                siren = target_siren,
                                search_light = target_light,
                                "police unit goal and lights updated"
                            );
                        }
                    }
                }

                // 3. Spawn at most one new police vehicle per tick:
                //    - First ensure any nearby police station has its parked cruiser.
                //    - Otherwise keep roaming patrol/pursuit cruisers up to desired_cops.
                let nearby_station = police.escape_game_mode.as_ref().and_then(|gm| {
                    gm.station_spawns
                        .iter()
                        .enumerate()
                        .filter(|(idx, s)| {
                            let dx = s.position[0] - focus_pos[0];
                            let dz = s.position[2] - focus_pos[2];
                            let dist_sq = dx * dx + dz * dz;
                            (STATION_MIN_DIST_SQ..=STATION_SPAWN_RADIUS_SQ).contains(&dist_sq)
                                && !police.units.values().any(|u| u.station == Some(*idx))
                        })
                        .min_by(|(_, a), (_, b)| {
                            let da = (a.position[0] - focus_pos[0]).powi(2)
                                + (a.position[2] - focus_pos[2]).powi(2);
                            let db = (b.position[0] - focus_pos[0]).powi(2)
                                + (b.position[2] - focus_pos[2]).powi(2);
                            da.total_cmp(&db)
                        })
                        .map(|(idx, s)| (idx, *s))
                });
                let roaming_cops = police
                    .units
                    .values()
                    .filter(|u| u.station.is_none())
                    .count();
                let need_spawn = nearby_station.is_some() || roaming_cops < desired_cops;
                if need_spawn
                    && police.units.len() < MAX_ACTIVE_COPS
                    && players.ai_count() < ai::MAX_AI
                    && combined.deleted.is_empty()
                {
                    let mut spawned_real = false;
                    let (spawn_station, spawn_pose, spawn_goal, spawn_speed) =
                        if let Some((idx, st)) = nearby_station {
                            let goal = if target_goal == CopGoal::Patrol {
                                CopGoal::Parked
                            } else {
                                target_goal
                            };
                            (Some(idx), Some((st.position, st.basis)), goal, 0.0)
                        } else {
                            (
                                None,
                                crate::traffic_content::population::pick_police_spawn_pose(
                                    content, focus_pos,
                                ),
                                target_goal,
                                crate::rival_content::population::WANDER_SPEED,
                            )
                        };
                    if let (Some(rivals), Some(regs_mut)) =
                        (self.rival_content.as_deref(), regs.as_mut())
                        && let Some((provider, preset)) = rivals.police_preset()
                        && let Some((pos, basis)) = spawn_pose
                    {
                        let slot_key = police.next_key;
                        let car_key = slot_key.saturating_add(1);
                        let managers = rivals.managers();
                        match players.create_ai_slot(
                            connection,
                            self.persona,
                            ai::Request {
                                key: slot_key,
                                name: provider.name.as_bytes().to_vec(),
                                flags: [true, true],
                                words: [provider.provider_index, provider.personality_index],
                                mode: 1,
                            },
                            managers,
                        ) {
                            Ok(Some(slot_created)) => {
                                match crate::vehicle_content::ai::attach(
                                    rivals.vehicles(),
                                    &mut players,
                                    regs_mut,
                                    &mut police.authority,
                                    crate::vehicle_content::ai::Spawn {
                                        connection,
                                        persona: self.persona,
                                        slot: slot_key,
                                        key: car_key,
                                        manager_scene: managers.scene,
                                        provider,
                                        preset,
                                        locator: pos,
                                        basis,
                                        speed: spawn_speed,
                                        placement: crate::vehicle_content::Placement::Police,
                                    },
                                ) {
                                    Ok(attached) => {
                                        let goal_res = players.replace_ai_goals(
                                            connection,
                                            self.persona,
                                            car_key,
                                            crate::traffic_content::population::police_goal_records(
                                                spawn_goal, target_id,
                                            ),
                                            None,
                                        );
                                        let lights_res = if target_siren || target_light {
                                            players.set_ai_police_lights(
                                                connection,
                                                self.persona,
                                                car_key,
                                                target_siren,
                                                target_light,
                                            )
                                        } else {
                                            Ok(None)
                                        };
                                        if let (Ok(goal_changes), Ok(lights)) =
                                            (goal_res, lights_res)
                                        {
                                            police.next_key = car_key.saturating_add(1);
                                            content_messages.extend(attached.messages);
                                            combined.records.extend(slot_created.records);
                                            combined.records.extend(attached.records);
                                            combined.records.extend(goal_changes.records);
                                            combined.records.extend(lights);
                                            combined.calls.extend(slot_created.bound.add.map(
                                                nfs_world::participants::HostRpc::Participant,
                                            ));
                                            combined.calls.extend(
                                                slot_created
                                                    .bound
                                                    .bind
                                                    .map(nfs_world::participants::HostRpc::Actor),
                                            );
                                            combined.calls.extend(slot_created.bound.enter.map(
                                                nfs_world::participants::HostRpc::Participant,
                                            ));
                                            combined.calls.push(
                                                nfs_world::participants::HostRpc::WorldActivation(
                                                    attached.tracked,
                                                ),
                                            );
                                            combined.deleted.extend(goal_changes.deleted);
                                            police.units.insert(
                                                car_key,
                                                CopUnit {
                                                    slot: Some(slot_key),
                                                    station: spawn_station,
                                                    ids: attached.ids,
                                                    goal: spawn_goal,
                                                    siren: target_siren,
                                                    search_light: target_light,
                                                    born_ms: now_ms,
                                                    position: pos,
                                                },
                                            );
                                            police.cops.insert(attached.ids.participant, pos);
                                            police.cops.insert(attached.ids.vehicle, pos);
                                            spawned_real = true;
                                            tracing::info!(
                                                participant = attached.ids.participant,
                                                actor = attached.ids.actor,
                                                vehicle = attached.ids.vehicle,
                                                station = ?spawn_station,
                                                goal = ?spawn_goal,
                                                siren = target_siren,
                                                count = police.units.len(),
                                                "owned police interceptor spawned"
                                            );
                                        }
                                    }
                                    Err(error) => {
                                        tracing::warn!(
                                            slot_key,
                                            car_key,
                                            ?error,
                                            "police interceptor attach failed"
                                        );
                                    }
                                }
                            }
                            Ok(None) => {}
                            Err(error) => {
                                tracing::warn!(
                                    slot_key,
                                    ?error,
                                    "police interceptor slot creation failed"
                                );
                            }
                        }
                    }

                    if !spawned_real && spawn_station.is_none() {
                        let key = police.next_key;
                        match population.spawn_police_car(
                            &mut players,
                            connection,
                            self.persona,
                            content,
                            key,
                            focus_pos,
                            target_id,
                            spawn_goal,
                            target_siren,
                            target_light,
                        ) {
                            Ok(Some((ids, pos, spawned))) => {
                                police.next_key = key.saturating_add(1);
                                police.units.insert(
                                    key,
                                    CopUnit {
                                        slot: None,
                                        station: None,
                                        ids,
                                        goal: spawn_goal,
                                        siren: target_siren,
                                        search_light: target_light,
                                        born_ms: now_ms,
                                        position: pos,
                                    },
                                );
                                police.cops.insert(ids.participant, pos);
                                police.cops.insert(ids.vehicle, pos);
                                combined.records.extend(spawned.records);
                                combined.calls.extend(spawned.calls);
                                combined.deleted.extend(spawned.deleted);
                                tracing::info!(
                                    participant = ids.participant,
                                    actor = ids.actor,
                                    vehicle = ids.vehicle,
                                    ?target_goal,
                                    siren = target_siren,
                                    count = police.units.len(),
                                    "owned police vehicle spawned"
                                );
                            }
                            Ok(None) => {}
                            Err(error) => {
                                tracing::warn!(key, ?error, "owned police vehicle spawn failed");
                            }
                        }
                    }
                }
            }

            if !combined.leave.is_empty()
                || !combined.records.is_empty()
                || !combined.calls.is_empty()
                || !combined.deleted.is_empty()
            {
                let mut entries: Vec<_> = split_scenes(
                    combined.records,
                    nfs_world::application::OUTBOUND_FRAME_BITS - 104,
                )?
                .into_iter()
                .map(|mut section| {
                    section.setup = Some(Setup::RawEscape([0; 3]));
                    (section, Vec::new())
                })
                .collect();
                entries.splice(0..0, super::traffic::ai_departures(&combined.leave));
                if !combined.calls.is_empty() || !combined.deleted.is_empty() {
                    let mut section = returning::empty_section();
                    section.deleted = combined.deleted;
                    entries.push((section, combined.calls));
                }
                if entries.len() <= MAX_PENDING.saturating_sub(self.pending_entries.len())
                    && content_messages.len()
                        <= MAX_PENDING.saturating_sub(self.pending_content.len())
                {
                    if let (Some(gpop), Some(prev), Some(next_regs)) =
                        (garage_pop.as_mut(), prev_regs.as_ref(), regs)
                    {
                        gpop.update_registrations(prev, next_regs)?;
                        self.population = garage_pop;
                    }
                    self.players = players;
                    self.traffic_population = Some(population);
                    self.police = police;
                    self.pending_content.extend(content_messages);
                    self.queue_entries(entries);
                }
            }
        }
        self.sync_pursuit_replication(now_ms)?;
        Ok(())
    }

    fn sync_pursuit_replication(&mut self, now_ms: u64) -> Result<(), replication::Error> {
        if self.ai_busy() {
            return Ok(());
        }
        let start_seconds = self.event_seconds(now_ms).unwrap_or(0.0);
        let escape_gm = self.police.escape_game_mode.clone();
        let mut players = self.players.clone();
        let mut police = self.police.clone();
        let mut records: Vec<replication::Record> = Vec::new();
        let mut calls: Vec<HostRpc> = Vec::new();
        let mut to_delete_info: Vec<u16> = Vec::new();
        let mut to_delete_entities: Vec<u16> = Vec::new();
        let mut busted_garage_returns: Vec<u16> = Vec::new();
        let mut maps_dirty = false;

        let participants: Vec<u16> = police.pursuits.keys().copied().collect();
        for participant in participants {
            let Some(entry) = police.pursuits.get_mut(&participant) else {
                continue;
            };
            if entry.in_pursuit {
                let snapshot = entry.engine.snapshot(now_ms);
                let update = pursuit_info_update(participant, &snapshot, &police.units);
                match entry.info_ghost {
                    None => {
                        let rec = players.spawn_pursuit_info(update)?;
                        police.next_pursuit_id = police.next_pursuit_id.saturating_add(1);
                        entry.info_ghost = Some(rec.id);
                        entry.pursuit_id = police.next_pursuit_id;
                        tracing::info!(
                            participant,
                            info_ghost = rec.id,
                            pursuit_id = entry.pursuit_id,
                            heat = snapshot.heat,
                            fine = snapshot.fine,
                            "replicated PursuitInfo spawned"
                        );
                        records.push(rec);
                        maps_dirty = true;
                    }
                    Some(info_id) => {
                        if let Some(rec) = players.update_pursuit_info(info_id, update)? {
                            records.push(rec);
                        }
                    }
                }

                // Drive EscapeGameMode for the native pursuit HUD.
                if let Some(gm) = escape_gm.as_deref() {
                    if let Some(existing) = entry.game_mode.as_ref()
                        && existing.cleanup != EscapeCleanup::Active
                    {
                        // Finish tearing down any lingering previous game mode before spawning a new one.
                        let old_ghost = existing.ghost;
                        to_delete_entities.extend(existing.child_logics.iter().copied());
                        if let Ok(final_sel) = event_logic::selector(&gm.layout, gm.final_state) {
                            if let Ok(c) = event_logic::call(
                                players.objects(),
                                old_ghost,
                                0,
                                4,
                                Some(participant),
                                Arguments::None,
                            ) {
                                calls.push(HostRpc::GameMode(c));
                            }
                            if let Ok(c) = event_logic::call(
                                players.objects(),
                                old_ghost,
                                final_sel,
                                1,
                                Some(participant),
                                Arguments::None,
                            ) {
                                calls.push(HostRpc::GameMode(c));
                            }
                        }
                        to_delete_entities.push(old_ghost);
                        entry.game_mode = None;
                    }
                    match entry.game_mode.as_mut() {
                        None => {
                            match build_escape_game_mode_creation(
                                gm,
                                players.objects(),
                                participant,
                                start_seconds,
                                police.config.max_heat,
                            ) {
                                Ok((creation, content)) => {
                                    match players.spawn_entities(vec![creation], &content) {
                                        Ok(spawned) => {
                                            if let Some(rec) = spawned.into_iter().next() {
                                                let ghost = rec.id;
                                                entry.game_mode = Some(EscapeSession {
                                                    ghost,
                                                    state: EscapeState::Escape,
                                                    launcher_sent: false,
                                                    spawned_at_ms: now_ms,
                                                    cleanup: EscapeCleanup::Active,
                                                    stats_logic_ghost: None,
                                                    vfx_logic_ghost: None,
                                                    child_logics: Vec::new(),
                                                    busted_sequence: None,
                                                    busted_outcome: false,
                                                });
                                                tracing::info!(
                                                    participant,
                                                    game_mode = ghost,
                                                    "EscapeGameMode spawned for pursuit HUD"
                                                );
                                                records.push(rec);
                                            }
                                        }
                                        Err(error) => {
                                            tracing::warn!(
                                                participant,
                                                ?error,
                                                "EscapeGameMode spawn failed"
                                            );
                                        }
                                    }
                                }
                                Err(error) => {
                                    tracing::warn!(
                                        participant,
                                        ?error,
                                        "EscapeGameMode creation build failed"
                                    );
                                }
                            }
                        }
                        Some(session) => {
                            let gm_ghost = session.ghost;
                            if !session.launcher_sent
                                && now_ms
                                    >= session.spawned_at_ms.saturating_add(ESCAPE_GM_FOLLOW_MS)
                                && let Some((scene_id, launcher_sel)) = players
                                    .objects()
                                    .scene_endpoint(gm.launcher_scene_key, gm.launcher_serializer)
                                && let Ok(call) = event_logic::call(
                                    players.objects(),
                                    scene_id,
                                    launcher_sel,
                                    4,
                                    Some(gm_ghost),
                                    Arguments::None,
                                )
                            {
                                calls.push(HostRpc::GameMode(call));
                                session.launcher_sent = true;
                                for (name, logic_layout) in [
                                    ("pursuitstatsplb", &gm.stats_logic),
                                    ("pursuitvfxplb", &gm.vfx_logic),
                                ] {
                                    match spawn_escape_child_logic(
                                        &mut players,
                                        logic_layout,
                                        &gm.layout,
                                        gm_ghost,
                                        participant,
                                    ) {
                                        Ok(rec) => {
                                            tracing::info!(
                                                participant,
                                                game_mode = gm_ghost,
                                                logic = name,
                                                ghost = rec.id,
                                                "pursuit HUD/VFX participant logic spawned"
                                            );
                                            if name == "pursuitstatsplb" {
                                                session.stats_logic_ghost = Some(rec.id);
                                            } else if name == "pursuitvfxplb" {
                                                session.vfx_logic_ghost = Some(rec.id);
                                            }
                                            session.child_logics.push(rec.id);
                                            records.push(rec);
                                        }
                                        Err(error) => {
                                            tracing::warn!(
                                                participant,
                                                game_mode = gm_ghost,
                                                logic = name,
                                                ?error,
                                                "pursuit participant logic spawn failed"
                                            );
                                        }
                                    }
                                }
                                tracing::info!(
                                    participant,
                                    game_mode = gm_ghost,
                                    "PursuitManager launcher method 4 sent"
                                );
                                // Fire EscapeGameMode pursuit-start networked events
                                // (starts StopWatch duration timers, HUD start event, music).
                                for &event in &gm.events.start {
                                    calls.push(HostRpc::Event(nfs_world::logic::Fire {
                                        event,
                                        player: None,
                                        target: nfs_world::logic::EntityRef {
                                            ghost: gm_ghost,
                                            entity: 1,
                                        },
                                    }));
                                }
                            }
                            // Drain queued fine awards to CopFineTrackerEntityData (method 0)
                            // so the client HUD's total fine updates live.
                            if session.launcher_sent
                                && !entry.pending_fine_rpcs.is_empty()
                                && let Some(tracker_idx) = gm.fine_tracker_field
                                && let Ok(tracker_sel) =
                                    event_logic::selector(&gm.layout, tracker_idx)
                            {
                                for (action, amount) in std::mem::take(&mut entry.pending_fine_rpcs)
                                {
                                    if let Ok(fine_call) = event_logic::call(
                                        players.objects(),
                                        gm_ghost,
                                        tracker_sel,
                                        0,
                                        None,
                                        Arguments::Fine { action, amount },
                                    ) {
                                        calls.push(HostRpc::GameMode(fine_call));
                                    }
                                }
                            }
                            // Transition between Escape and Cooldown states (enter new state before exiting old).
                            let desired_state = match snapshot.phase {
                                Phase::Cooldown => EscapeState::Cooldown,
                                Phase::Chasing | Phase::Idle => EscapeState::Escape,
                            };
                            if session.launcher_sent && session.state != desired_state {
                                let old_idx = escape_state_index(gm, session.state);
                                let new_idx = escape_state_index(gm, desired_state);
                                if let (Ok(old_sel), Ok(new_sel)) = (
                                    event_logic::selector(&gm.layout, old_idx),
                                    event_logic::selector(&gm.layout, new_idx),
                                ) {
                                    if let Ok(enter_call) = event_logic::call(
                                        players.objects(),
                                        gm_ghost,
                                        new_sel,
                                        0,
                                        Some(participant),
                                        Arguments::None,
                                    ) {
                                        calls.push(HostRpc::GameMode(enter_call));
                                    }
                                    if let Ok(exit_call) = event_logic::call(
                                        players.objects(),
                                        gm_ghost,
                                        old_sel,
                                        1,
                                        Some(participant),
                                        Arguments::None,
                                    ) {
                                        calls.push(HostRpc::GameMode(exit_call));
                                    }
                                    let transition_events = match desired_state {
                                        EscapeState::Cooldown => &gm.events.cooldown,
                                        EscapeState::Escape => &gm.events.resume_chase,
                                        _ => &gm.events.resume_chase,
                                    };
                                    for &event in transition_events {
                                        calls.push(HostRpc::Event(nfs_world::logic::Fire {
                                            event,
                                            player: None,
                                            target: nfs_world::logic::EntityRef {
                                                ghost: gm_ghost,
                                                entity: 1,
                                            },
                                        }));
                                    }
                                    // Fire pursuitstatsplb's own networked cooldown
                                    // enter (row 8) / cooldown exit (row 10) events
                                    // so the chase HUD switches to the Cooldown HUD
                                    // and restores if cooldown is interrupted.
                                    if let Some(stats_ghost) = session.stats_logic_ghost {
                                        let stats_event = match desired_state {
                                            EscapeState::Cooldown => Some(8u32),
                                            EscapeState::Escape => Some(10u32),
                                            _ => None,
                                        };
                                        if let Some(event) = stats_event {
                                            calls.push(HostRpc::Event(nfs_world::logic::Fire {
                                                event,
                                                player: None,
                                                target: nfs_world::logic::EntityRef {
                                                    ghost: stats_ghost,
                                                    entity: 1,
                                                },
                                            }));
                                        }
                                    }
                                    if desired_state == EscapeState::Cooldown
                                        && let Some(timer_idx) = gm.cooldown_timer_field
                                        && let Ok(timer_sel) =
                                            event_logic::selector(&gm.layout, timer_idx)
                                        && let Ok(timer_call) = event_logic::call(
                                            players.objects(),
                                            gm_ghost,
                                            timer_sel,
                                            0,
                                            None,
                                            Arguments::TimerStart {
                                                start: (start_seconds.max(0.0) as f32).to_bits(),
                                                length: police.config.cooldown_duration.to_bits(),
                                            },
                                        )
                                    {
                                        calls.push(HostRpc::GameMode(timer_call));
                                    }
                                    session.state = desired_state;
                                    tracing::info!(
                                        participant,
                                        game_mode = gm_ghost,
                                        state = ?desired_state,
                                        "EscapeGameMode state transitioned"
                                    );
                                }
                            }
                            // Update synced HUD properties and pursuit entity serializers.
                            if let Some(obj) = players.objects().get(gm_ghost)
                                && let replication::Update::Entity { binding, .. } = &obj.current
                            {
                                let binding = binding.clone();
                                let player_pos = police.player_positions.get(&participant).copied();
                                let fields = escape_synced_fields(
                                    gm,
                                    participant,
                                    &snapshot,
                                    &police.units,
                                    player_pos,
                                );
                                if let Ok(Some(rec)) = players.change(
                                    gm_ghost,
                                    replication::Update::Entity { binding, fields },
                                ) {
                                    records.push(rec);
                                }
                            }
                        }
                    }
                }
            } else if let (Some(gm), Some(session)) =
                (escape_gm.as_deref(), entry.game_mode.as_mut())
            {
                let gm_ghost = session.ghost;
                match session.cleanup {
                    EscapeCleanup::Active => {
                        let outcome = entry.last_outcome.take();
                        let target_state = match outcome {
                            Some(Outcome::Escaped { .. }) => Some(EscapeState::Evaded),
                            Some(Outcome::Busted { .. }) => Some(EscapeState::Busted),
                            Some(Outcome::Surrendered { .. }) => Some(EscapeState::Surrendered),
                            None => None,
                        };
                        if let Some(next_state) = target_state {
                            let old_idx = escape_state_index(gm, session.state);
                            let new_idx = escape_state_index(gm, next_state);
                            if let (Ok(old_sel), Ok(new_sel)) = (
                                event_logic::selector(&gm.layout, old_idx),
                                event_logic::selector(&gm.layout, new_idx),
                            ) {
                                // Enter results state before exiting active state; keep PursuitInfo alive during hold.
                                if let Ok(enter_call) = event_logic::call(
                                    players.objects(),
                                    gm_ghost,
                                    new_sel,
                                    0,
                                    Some(participant),
                                    Arguments::None,
                                ) {
                                    calls.push(HostRpc::GameMode(enter_call));
                                }
                                if let Ok(exit_call) = event_logic::call(
                                    players.objects(),
                                    gm_ghost,
                                    old_sel,
                                    1,
                                    Some(participant),
                                    Arguments::None,
                                ) {
                                    calls.push(HostRpc::GameMode(exit_call));
                                }
                                session.state = next_state;
                                // Remove pursuitstatsplb / pursuitvfxplb immediately
                                // on outcome so the active chase HUD does not overlap
                                // the Escaped / Surrendered / Busted results HUD.
                                for ghost_slot in
                                    [&mut session.stats_logic_ghost, &mut session.vfx_logic_ghost]
                                {
                                    if let Some(id) = ghost_slot.take() {
                                        session.child_logics.retain(|&g| g != id);
                                        to_delete_entities.push(id);
                                    }
                                }
                                let end_events = match next_state {
                                    EscapeState::Busted => &gm.events.busted,
                                    EscapeState::Surrendered => &gm.events.surrendered,
                                    EscapeState::Evaded => &gm.events.evaded,
                                    _ => &gm.events.evaded,
                                };
                                for &event in end_events {
                                    calls.push(HostRpc::Event(nfs_world::logic::Fire {
                                        event,
                                        player: None,
                                        target: nfs_world::logic::EntityRef {
                                            ghost: gm_ghost,
                                            entity: 1,
                                        },
                                    }));
                                }
                                if next_state == EscapeState::Busted {
                                    session.busted_outcome = true;
                                    if let Some(lock_layout) = gm.lock_input_logic.as_ref()
                                        && let Ok(rec) = spawn_escape_child_logic(
                                            &mut players,
                                            lock_layout,
                                            &gm.layout,
                                            gm_ghost,
                                            participant,
                                        )
                                    {
                                        session.child_logics.push(rec.id);
                                        records.push(rec);
                                    }
                                    if let Some(Outcome::Busted {
                                        fine, duration_ms, ..
                                    }) = outcome
                                        && gm.busted_sequence.is_some()
                                        && gm.sequence_manager.is_some()
                                    {
                                        match spawn_busted_sequence(
                                            &mut players,
                                            gm,
                                            gm_ghost,
                                            participant,
                                            fine,
                                            (duration_ms / 1000) as u32,
                                        ) {
                                            Ok(rec) => {
                                                tracing::info!(
                                                    participant,
                                                    game_mode = gm_ghost,
                                                    sequence = rec.id,
                                                    fine,
                                                    "busted cutscene sequence spawned"
                                                );
                                                session.busted_sequence = Some(rec.id);
                                                session.child_logics.push(rec.id);
                                                records.push(rec);
                                            }
                                            Err(error) => {
                                                tracing::warn!(
                                                    participant,
                                                    game_mode = gm_ghost,
                                                    ?error,
                                                    "busted cutscene sequence spawn failed"
                                                );
                                            }
                                        }
                                    }
                                }
                                tracing::info!(
                                    participant,
                                    game_mode = gm_ghost,
                                    state = ?next_state,
                                    "EscapeGameMode entered results state"
                                );
                            }
                            let hold_ms = if next_state == EscapeState::Busted {
                                ESCAPE_GM_BUSTED_HOLD_MS
                            } else {
                                ESCAPE_GM_RESULTS_HOLD_MS
                            };
                            session.cleanup = EscapeCleanup::ResultsHold {
                                until_ms: now_ms.saturating_add(hold_ms),
                            };
                        } else {
                            session.cleanup = EscapeCleanup::ResultsHold { until_ms: now_ms };
                        }
                    }
                    EscapeCleanup::ResultsHold { until_ms } if now_ms >= until_ms => {
                        // Step 1 of GameMode teardown (matches RaceGameMode):
                        // Root method 3 (participant finished), Final enter (0),
                        // old state exit (1), Root method 1 (end game mode).
                        let old_idx = escape_state_index(gm, session.state);
                        if let (Ok(old_sel), Ok(final_sel)) = (
                            event_logic::selector(&gm.layout, old_idx),
                            event_logic::selector(&gm.layout, gm.final_state),
                        ) {
                            for (sel, method, target) in [
                                (0u16, 3u32, Some(participant)),
                                (final_sel, 0, Some(participant)),
                                (old_sel, 1, Some(participant)),
                                (0, 1, None),
                            ] {
                                if let Ok(c) = event_logic::call(
                                    players.objects(),
                                    gm_ghost,
                                    sel,
                                    method,
                                    target,
                                    Arguments::None,
                                ) {
                                    calls.push(HostRpc::GameMode(c));
                                }
                            }
                        }
                        session.cleanup = EscapeCleanup::FinalSent {
                            delete_at_ms: now_ms.saturating_add(ESCAPE_GM_FINAL_LEAVE_MS),
                        };
                    }
                    EscapeCleanup::FinalSent { delete_at_ms } if now_ms >= delete_at_ms => {
                        // Step 2 of GameMode teardown: Root method 4 (remove participant),
                        // Final exit (1), then delete EscapeGameMode and PursuitInfo.
                        if let Ok(final_sel) = event_logic::selector(&gm.layout, gm.final_state) {
                            for (sel, method) in [(0u16, 4u32), (final_sel, 1)] {
                                if let Ok(c) = event_logic::call(
                                    players.objects(),
                                    gm_ghost,
                                    sel,
                                    method,
                                    Some(participant),
                                    Arguments::None,
                                ) {
                                    calls.push(HostRpc::GameMode(c));
                                }
                            }
                        }
                        let was_busted = session.busted_outcome;
                        to_delete_entities.append(&mut session.child_logics);
                        to_delete_entities.push(gm_ghost);
                        entry.game_mode = None;
                        entry.pending_fine_rpcs.clear();
                        entry.retrigger_cooldown_until_ms =
                            now_ms.saturating_add(POST_OUTCOME_BUMP_COOLDOWN_MS);
                        if was_busted {
                            busted_garage_returns.push(participant);
                        }
                        if let Some(info_id) = entry.info_ghost.take() {
                            to_delete_info.push(info_id);
                            maps_dirty = true;
                        }
                        tracing::info!(
                            participant,
                            game_mode = gm_ghost,
                            "EscapeGameMode cleanly torn down"
                        );
                    }
                    _ => {}
                }
            } else if let Some(info_id) = entry.info_ghost.take() {
                to_delete_info.push(info_id);
                maps_dirty = true;
            }
        }

        // Heat 3+ roadblock management: deploy a mix of breakable (smashable)
        // and unbreakable (static/heavy) roadblocks ahead of chased players and
        // clean them up once left behind or when the Heat 3+ chase ends.
        if let Some(gm) = escape_gm.as_ref()
            && !gm.roadblocks.is_empty()
        {
            let chased_heat3 = police.pursuits.iter().find_map(|(&participant, entry)| {
                let snap = entry.engine.snapshot(now_ms);
                if entry.in_pursuit
                    && snap.phase == Phase::Chasing
                    && snap.visual_heat >= ROADBLOCK_MIN_VISUAL_HEAT
                {
                    let pos = *police.player_positions.get(&participant)?;
                    let vel = police
                        .player_velocities
                        .get(&participant)
                        .copied()
                        .unwrap_or([0.0; 3]);
                    Some((pos, vel))
                } else {
                    None
                }
            });

            let mut to_remove: Vec<usize> = Vec::new();
            for (&idx, &deployed_at_ms) in &police.deployed_roadblocks {
                let Some(rb) = gm.roadblocks.get(idx) else {
                    to_remove.push(idx);
                    continue;
                };
                let remove = match chased_heat3 {
                    None => true,
                    Some((p_pos, _)) => {
                        let dx = rb.position[0] - p_pos[0];
                        let dz = rb.position[2] - p_pos[2];
                        let dist_sq = dx * dx + dz * dz;
                        dist_sq > ROADBLOCK_DESPAWN_DIST_SQ
                            || (now_ms >= deployed_at_ms.saturating_add(ROADBLOCK_MAX_AGE_MS)
                                && dist_sq > ROADBLOCK_CLEAR_RADIUS_SQ)
                    }
                };
                if remove {
                    to_remove.push(idx);
                }
            }
            for idx in to_remove {
                police.deployed_roadblocks.remove(&idx);
                if let Some(rb) = gm.roadblocks.get(idx)
                    && let Some((scene_id, sel)) = players
                        .objects()
                        .scene_endpoint(rb.scene_key, rb.serializer)
                    && let Ok(call) = event_logic::call(
                        players.objects(),
                        scene_id,
                        sel,
                        0,
                        None,
                        Arguments::Word(ROADBLOCK_STATE_REMOVE),
                    )
                {
                    calls.push(HostRpc::GameMode(call));
                }
            }

            if let Some((p_pos, p_vel)) = chased_heat3
                && police.deployed_roadblocks.len() < MAX_DEPLOYED_ROADBLOCKS
                && now_ms
                    >= police
                        .last_roadblock_scan_ms
                        .saturating_add(ROADBLOCK_SCAN_INTERVAL_MS)
            {
                police.last_roadblock_scan_ms = now_ms;
                let h_speed = (p_vel[0] * p_vel[0] + p_vel[2] * p_vel[2]).sqrt();
                let heading = (h_speed >= 5.0).then_some([p_vel[0] / h_speed, p_vel[2] / h_speed]);
                let mut best_preferred: Option<(usize, f32)> = None;
                let mut best_any: Option<(usize, f32)> = None;
                for (idx, rb) in gm.roadblocks.iter().enumerate() {
                    if police.deployed_roadblocks.contains_key(&idx) {
                        continue;
                    }
                    let dx = rb.position[0] - p_pos[0];
                    let dz = rb.position[2] - p_pos[2];
                    let dist = (dx * dx + dz * dz).sqrt();
                    if !(ROADBLOCK_MIN_AHEAD_M..=ROADBLOCK_MAX_AHEAD_M).contains(&dist) {
                        continue;
                    }
                    if let Some([hx, hz]) = heading
                        && (dx * hx + dz * hz) < 0.25 * dist
                    {
                        continue;
                    }
                    if police.cops.values().any(|c| {
                        let cdx = rb.position[0] - c[0];
                        let cdz = rb.position[2] - c[2];
                        cdx * cdx + cdz * cdz < ROADBLOCK_CLEAR_RADIUS_SQ
                    }) {
                        continue;
                    }
                    if players
                        .objects()
                        .scene_endpoint(rb.scene_key, rb.serializer)
                        .is_none()
                    {
                        continue;
                    }
                    if rb.breakable == police.prefer_breakable_roadblock
                        && best_preferred.is_none_or(|(_, d)| dist < d)
                    {
                        best_preferred = Some((idx, dist));
                    }
                    if best_any.is_none_or(|(_, d)| dist < d) {
                        best_any = Some((idx, dist));
                    }
                }
                if let Some((idx, dist)) = best_preferred.or(best_any)
                    && let Some(rb) = gm.roadblocks.get(idx)
                    && let Some((scene_id, sel)) = players
                        .objects()
                        .scene_endpoint(rb.scene_key, rb.serializer)
                    && let Ok(call) = event_logic::call(
                        players.objects(),
                        scene_id,
                        sel,
                        0,
                        None,
                        Arguments::Word(ROADBLOCK_STATE_DEPLOY),
                    )
                {
                    calls.push(HostRpc::GameMode(call));
                    police.deployed_roadblocks.insert(idx, now_ms);
                    police.prefer_breakable_roadblock = !rb.breakable;
                    tracing::info!(
                        roadblock = idx,
                        breakable = rb.breakable,
                        dist_m = dist.round(),
                        active = police.deployed_roadblocks.len(),
                        "police roadblock deployed"
                    );
                }
            }
        }

        if maps_dirty && players.objects().scene(police.cops_scene_key).is_some() {
            let map0: Vec<(u32, u16)> = police
                .pursuits
                .values()
                .filter_map(|p| p.info_ghost.map(|id| (p.pursuit_id, id)))
                .collect();
            let map1: Vec<(u32, u16)> = police
                .pursuits
                .iter()
                .filter_map(|(&participant, p)| p.info_ghost.map(|id| (u32::from(participant), id)))
                .collect();
            match players.set_pursuit_maps(
                police.cops_scene_key,
                police.pursuit_manager_serializer,
                [Some(map0), Some(map1)],
            ) {
                Ok(Some(rec)) => {
                    tracing::info!(
                        scene = police.cops_scene_key,
                        "replicated PursuitMaps updated"
                    );
                    records.push(rec);
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(?error, "PursuitMaps update skipped");
                }
            }
        }

        let mut deleted: Vec<u16> = Vec::new();
        for info_id in to_delete_info {
            players.remove_pursuit_info(info_id)?;
            deleted.push(info_id);
        }
        if !to_delete_entities.is_empty() {
            players.remove_entities(&to_delete_entities)?;
            deleted.extend(to_delete_entities);
        }

        if records.is_empty() && calls.is_empty() && deleted.is_empty() {
            return Ok(());
        }

        let mut entries: Vec<_> =
            split_scenes(records, nfs_world::application::OUTBOUND_FRAME_BITS - 104)?
                .into_iter()
                .map(|mut section| {
                    section.setup = Some(Setup::RawEscape([0; 3]));
                    (section, Vec::new())
                })
                .collect();
        if !calls.is_empty() || !deleted.is_empty() {
            let mut section = returning::empty_section();
            section.deleted = deleted;
            entries.push((section, calls));
        }
        if entries.len() <= MAX_PENDING.saturating_sub(self.pending_entries.len()) {
            self.players = players;
            self.police = police;
            self.queue_entries(entries);
            for participant in busted_garage_returns {
                self.trigger_busted_garage_return(participant, now_ms);
            }
        }
        Ok(())
    }

    /// Handle an incoming client `logic::Message::Reached` targeting a live
    /// `EscapeGameMode` (e.g. `SurrenderPromptSenderEntityData` -> `EventSyncEntityData`).
    pub(super) fn handle_pursuit_logic_reached(&mut self, ghost: u16, now_ms: u64) -> bool {
        let target = self.police.pursuits.iter().find_map(|(&participant, p)| {
            (p.in_pursuit && p.game_mode.as_ref().is_some_and(|gm| gm.ghost == ghost))
                .then_some(participant)
        });
        let Some(participant) = target else {
            return false;
        };
        let outcome = self
            .police
            .pursuits
            .get_mut(&participant)
            .and_then(|p| p.engine.surrender(now_ms));
        if let Some(outcome) = outcome {
            if let Some(entry) = self.police.pursuits.get_mut(&participant) {
                entry.in_pursuit = false;
                entry.last_outcome = Some(outcome);
                entry.retrigger_cooldown_until_ms =
                    now_ms.saturating_add(POST_OUTCOME_BUMP_COOLDOWN_MS);
            }
            self.notify_scoring_pursuit(participant, false);
            self.enqueue_pursuit_outcome(participant, outcome);
            tracing::info!(
                participant,
                ?outcome,
                "player surrendered via client prompt"
            );
            return true;
        }
        false
    }

    /// Send a busted participant straight into `LoadingGarage` after the Busted
    /// cutscene finishes, skipping the drive-into-garage cinematic completely.
    fn trigger_busted_garage_return(&mut self, participant: u16, _now_ms: u64) {
        if self
            .pending_returns
            .iter()
            .any(|r| r.participant == participant)
        {
            return;
        }
        let (Some(mut population), Some(inventory), Some(content)) = (
            self.population.clone(),
            self.inventory.as_ref(),
            self.vehicles.as_deref(),
        ) else {
            return;
        };
        let mut participants = self.participants.clone();
        let notifications = match participants.force_loading_garage(participant) {
            Ok(Some(n)) => n,
            Ok(None) | Err(_) => return,
        };
        let mut players = self.players.clone();
        let mut ghosts = self.logic_ghosts.clone();
        let mut garage_presence = self.garage_presence.clone();
        let mut sequences = self.sequences.clone();
        let mut arrivals = self.arrivals.clone();
        let mut crashes = self.crashes.clone();
        let mut spawn_points = self.spawn_points.clone();
        let owner = crate::vehicle_content::population::Owner {
            connection: HOST_SELECTOR as u8,
            persona: self.persona,
            participant,
        };
        let seq_owner = nfs_world::sequences::Owner {
            connection: HOST_SELECTOR as u8,
            persona: self.persona,
            participant,
        };

        let result = (|| -> Result<_, replication::Error> {
            let staged = population.prepare_return(
                &mut players,
                owner,
                inventory.clone(),
                &content.vehicles,
                &content.layout,
            )?;
            let mut records = staged.records;
            records.extend(players.actor_arriving(
                HOST_SELECTOR as u8,
                self.persona,
                participant,
            )?);
            records.extend(players.bind_player_vehicle(
                HOST_SELECTOR as u8,
                self.persona,
                participant,
                None,
            )?);
            let removed =
                population.finish_return(&mut players, owner, inventory, &content.layout)?;
            let mut deleted = vec![removed];

            if let Some(seq) = sequences.as_mut() {
                seq.reset(&players, seq_owner)?;
            }
            if let Some(arr) = arrivals.as_mut() {
                arr.reset(&players, seq_owner)?;
            }
            if let Some(cr) = crashes.as_mut() {
                cr.discard_pending(participant);
                cr.retire(participant)?;
            }

            let del_logic = Self::arrive_logic_part(
                self.logic.as_deref(),
                crate::garage_logic::Which::Returning,
                &mut players,
                participant,
                &mut ghosts,
                crate::garage_logic::Part::Deletions,
            )?;
            deleted.extend(del_logic.deleted);
            let ret_logic = Self::arrive_logic(
                self.logic.as_deref(),
                crate::garage_logic::Which::Returned,
                &mut players,
                participant,
                &mut ghosts,
            )?;
            records.extend(ret_logic.records);
            deleted.extend(ret_logic.deleted);

            let mut chain: Vec<HostRpc> = notifications
                .into_iter()
                .map(HostRpc::Participant)
                .collect();
            if let Ok(endpoint) = Self::presence_endpoint(self.roles.as_ref(), &players)
                && let Some(present) = garage_presence.set(endpoint, participant, true, |p| {
                    players.owns_participant(HOST_SELECTOR as u8, self.persona, p)
                })?
            {
                // Presence enters between BeginGarage enter/leave.
                let at = chain.len().saturating_sub(2);
                chain.insert(at, HostRpc::GaragePresence(present));
            }
            if spawn_points.assigned(participant).is_some()
                && let Some((notification, flag)) = spawn_points.clear(participant)?
            {
                chain.push(HostRpc::Participant(notification));
                chain.extend(flag.map(HostRpc::SpawnOccupied));
            }
            chain.extend(ret_logic.events.into_iter().map(HostRpc::Event));

            let mut entries: Vec<_> =
                split_scenes(records, nfs_world::application::OUTBOUND_FRAME_BITS - 104)?
                    .into_iter()
                    .map(|mut section| {
                        section.setup = Some(Setup::RawEscape([0; 3]));
                        (section, Vec::new())
                    })
                    .collect();
            let mut tail = returning::empty_section();
            tail.deleted = deleted;
            entries.push((tail, chain));
            if !staged.bindings.is_empty() {
                entries.push((
                    returning::empty_section(),
                    staged.bindings.into_iter().map(HostRpc::Vehicle).collect(),
                ));
            }
            Ok((entries, staged.messages, removed))
        })();

        match result {
            Ok((entries, messages, removed)) => {
                if entries.len() > MAX_PENDING.saturating_sub(self.pending_entries.len())
                    || messages.len() > MAX_PENDING.saturating_sub(self.pending_content.len())
                {
                    return;
                }
                self.players = players;
                self.participants = participants;
                self.population = Some(population);
                self.logic_ghosts = ghosts;
                self.garage_presence = garage_presence;
                self.sequences = sequences;
                self.arrivals = arrivals;
                self.crashes = crashes;
                self.spawn_points = spawn_points;
                self.world_cars.remove(&removed);
                self.pending_spawns
                    .retain(|(_, n)| n.participant != participant);
                self.pending_settled.retain(|(_, p)| *p != participant);
                self.held_glass.remove(&participant);
                self.spawn_settled.remove(&participant);
                self.spawn_released.remove(&participant);
                self.pending_teleports.retain(|(_, n)| n.vehicle != removed);
                self.pending_binding_refreshes
                    .retain(|(_, p)| *p != participant);
                self.pending_content.extend(messages);
                self.queue_entries(entries);
                tracing::info!(
                    participant,
                    world_car = removed,
                    "busted participant sent directly to garage loading (no entry cutscene)"
                );
            }
            Err(error) => {
                tracing::warn!(participant, ?error, "busted direct garage loading failed");
            }
        }
    }

    pub(super) fn notify_scoring_pursuit(&mut self, participant: u16, active: bool) {
        let Some(live) = self.scoring_state.live.get_mut(&participant) else {
            return;
        };
        let inputs = super::scoring::idle_inputs(self.persona, self.world_ms);
        for entity in &mut live.entities {
            if let Err(error) = entity.session.set_pursuit_active(active, &inputs) {
                tracing::debug!(
                    participant,
                    active,
                    ?error,
                    "pursuit property update skipped on scoring entity"
                );
            }
        }
    }

    pub(super) fn enqueue_pursuit_outcome(&mut self, participant: u16, outcome: Outcome) {
        let Some(thresholds) = self
            .logic
            .as_deref()
            .and_then(|l| l.reputation_thresholds())
            .cloned()
        else {
            tracing::warn!(
                participant,
                ?outcome,
                "pursuit outcome skipped: reputation thresholds not loaded"
            );
            return;
        };
        self.police.completed_ordinal = self.police.completed_ordinal.saturating_add(1);
        let batch_id =
            self.scoring_state.batch_base | PURSUIT_BATCH_TAG | self.police.completed_ordinal;
        let player_index = self
            .players
            .runtime_index(HOST_SELECTOR as u8, self.persona, participant)
            .map(u32::from);

        let (credit, service_outcome) = match outcome {
            Outcome::Escaped { fine, rep, .. } => {
                let rep_i32 = i32::try_from(rep).unwrap_or(i32::MAX);
                let scores = nfs_services::reputation::Scores {
                    total: rep_i32,
                    build: 0,
                    crew: 0,
                    outlaw: rep_i32,
                    speed: 0,
                    style: 0,
                };
                (
                    scores,
                    nfs_services::pursuit_outcomes::Outcome::Escaped {
                        fine,
                        rep: scores,
                        batch_id,
                    },
                )
            }
            Outcome::Busted { fine, .. } => (
                nfs_services::reputation::Scores {
                    total: 0,
                    build: 0,
                    crew: 0,
                    outlaw: 0,
                    speed: 0,
                    style: 0,
                },
                nfs_services::pursuit_outcomes::Outcome::Busted { fine, batch_id },
            ),
            Outcome::Surrendered { fine, .. } => (
                nfs_services::reputation::Scores {
                    total: 0,
                    build: 0,
                    crew: 0,
                    outlaw: 0,
                    speed: 0,
                    style: 0,
                },
                nfs_services::pursuit_outcomes::Outcome::Surrendered { fine, batch_id },
            ),
        };

        tracing::info!(
            participant,
            batch_id,
            ?outcome,
            "queued durable police pursuit outcome"
        );
        self.scoring_state.pending_awards.push_back(AwardRequest {
            participant,
            credit,
            batch_id,
            thresholds,
            player_index,
            event: None,
            pursuit: Some(service_outcome),
        });
    }

    pub(super) fn abort_pursuit(&mut self, participant: u16) {
        if self.police.abort(participant) {
            self.notify_scoring_pursuit(participant, false);
            tracing::info!(participant, "aborted active police pursuit");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfs_world::pursuit::Phase;

    #[test]
    fn runtime_tracks_escape_and_bust_lifecycle_and_abort() {
        let mut rt = Runtime::default();
        rt.register_cop(90, [10.0, 0.0, 0.0]);
        assert!(rt.is_cop(90));

        // Seed pursuit via cop smash.
        rt.record_infraction(10, actions::COP_SMASH);
        let cops = rt.cop_observations();
        let entry = rt.pursuits.get_mut(&10).unwrap();
        let inf = std::mem::take(&mut entry.pending_infractions);
        let out = entry
            .engine
            .advance(TickInput {
                now_ms: 1000,
                player_position: [0.0, 0.0, 0.0],
                player_speed_mps: 35.0,
                cops: &cops,
                infractions: &inf,
            })
            .unwrap();
        assert_eq!(out.snapshot.phase, Phase::Chasing);
        assert!(out.snapshot.in_pursuit);

        // Abort resets pursuit cleanly.
        assert!(rt.abort(10));
        assert_eq!(rt.snapshot(10, 2000).unwrap().phase, Phase::Idle);
    }

    #[test]
    fn config_from_content_maps_authored_rules() {
        let content = PoliceContent {
            format: nfs_content::police::FORMAT.into(),
            version: nfs_content::police::VERSION,
            build_sha256: "a".repeat(64),
            endpoints: nfs_content::police::Endpoints {
                cops_scene_key: 0x71d2_b58e,
                pursuit_manager: 1,
                illegal_activity_tracker: 5,
                cop_dispatch_manager: 12,
                cop_spawn_patrol: 15,
            },
            fine_descriptors: vec![nfs_content::police::FineDescriptor {
                action: actions::COP_SMASH,
                name: "FA_CopSmash".into(),
                amount: 150,
                limiter: ContentLimiter::Timer,
                limit_time: 5.0,
                is_pursuit_trigger: true,
                is_no_surrender: false,
                no_siren_blip: false,
            }],
            excessive_speeding_extra_fine: 20,
            fine_remember_time: 3.0,
            cop_hit_remember_time: 3.0,
            periodic_fine_time: 5.0,
            heat_levels: vec![100, 500],
            rep_per_heat: vec![0, 100],
            visual_heat_per_heat: vec![1, 1],
            near_cop_radius: 15.0,
            near_cop_fine_influence: 0.25,
            far_cop_radius: 30.0,
            far_cop_fine_influence: 0.1,
            surrender_heat_level_threshold: 1,
            heat_level_defs: vec![nfs_content::police::HeatLevelDef {
                cop_limit: 2,
                allow_ram_maneuvers: false,
            }],
            max_heat_per_outlaw_thread_unlocked: vec![4, 8],
            escape: nfs_content::police::EscapeRules {
                bust_time: 4.0,
                bust_escape_time: 2.0,
                bust_min_target_speed: 10.0,
                bust_max_target_speed: 20.0,
                busting_multiple_cop_bonus: 0.2,
                bust_target_begin_max_range: 15.0,
                bust_target_end_min_range: 20.0,
                cooldown_dist_threshold: 250.0,
                time_hidden_until_cooldown: 4.0,
                time_before_cooldown_allowed: 5.0,
                surrender_start_speed_mph: 20.0,
                surrender_end_speed_mph: 30.0,
                min_surrender_prompt_time: 4.0,
                surrender_allowed_time_total: 30.0,
            },
        };
        let cfg = config_from_content(&content);
        assert!(Engine::new(cfg).is_ok());
    }
}
