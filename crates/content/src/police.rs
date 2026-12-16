// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Installed police and pursuit rules extracted from the game's Frostbite
//! assets (`gameplay/cops/copslogic`, `gameplay/cops/gamemodes/escapegamemode`,
//! `gameplay/cops/gamemodes/escapegamemodestateprefab`, and `Levels/Genesis01/Cops`).
//! Runtime pursuit simulation, fine persistence and AI lifecycle belong to
//! `nfs-world`, `nfs-services` and `nfs-server`.
use crate::{
    Error,
    assets::AssetIndex,
    events::{Binding, Field, Layout},
    graph::{
        Graph, Site, Source,
        scenes::{SceneLookup, embedded_bus, scene_roots},
    },
    participant_logic::Rules,
    world::StartupKind,
};
use nfs_frostbite::ebx::{Object, Value};
use nfs_world::replication::entity::{Kind, creation::Asset};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const FORMAT: &str = "nfs-police-content";
pub const VERSION: u64 = 1;
pub const MAX_FINE_DESCRIPTORS: usize = 64;
pub const MAX_HEAT_LEVELS: usize = 32;
pub const MAX_OUTLAW_CAPS: usize = 16;
pub const MAX_CONTENT_BYTES: u64 = 4 << 20;

const COPS_LOGIC: &str = "gameplay/cops/copslogic";
const ESCAPE_GAME_MODE: &str = "gameplay/cops/gamemodes/escapegamemode";
const ESCAPE_STATE_PREFAB: &str = "gameplay/cops/gamemodes/escapegamemodestateprefab";
const COOLDOWN_STATE_PREFAB: &str = "gameplay/cops/gamemodes/cooldowngamemodestateprefab";
const EVADED_STATE_PREFAB: &str = "gameplay/cops/gamemodes/evadedgamemodestateprefab";
const BUSTED_STATE_PREFAB: &str = "gameplay/cops/gamemodes/bustedgamemodestateprefab";
const SURRENDERED_STATE_PREFAB: &str = "gameplay/cops/gamemodes/surrenderedgamemodestateprefab";
const FINAL_STATE_PREFAB: &str = "gameplay/gamemodes/gamemodefinalstateprefab";
const COPS_SUBLEVEL: &str = "Levels/Genesis01/Cops";
const PURSUIT_STATS_LOGIC: &str = "gameplay/cops/pursuitstatsplb";
const PURSUIT_VFX_LOGIC: &str = "gameplay/cops/pursuitvfxplb";
const LOCK_VEHICLE_INPUT_LOGIC: &str = "gameplay/lockvehicleinputparticipantlogic";
const BUSTED_SEQUENCE: &str = "gameplay/tests/bustedtestsequence";
const MANAGER_SCENE: &str = "levels/genesis01/gameplay";
const MANAGER_CLASSES: [&str; 3] = [
    "GameTimeEntityData",
    "GameModeManagerEntityData",
    "ParticipantManagerEntityData",
];

const COP_DISTRICTS: [&str; 4] = [
    "levels/genesis01/d1_cops",
    "levels/genesis01/d2_cops",
    "levels/genesis01/d3_cops",
    "levels/genesis01/d4_cops",
];

/// Authored parked police cruiser spawn pose extracted from `CopSpawnPointEntityData`
/// in `levels/genesis01/d1_cops`..`d4_cops`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StationSpawn {
    pub position: [f32; 3],
    pub basis: [[f32; 3]; 3],
}

/// Authored police roadblock endpoint and world pose extracted from
/// `RoadblockEntityData` in `levels/genesis01/d1_cops`..`d4_cops`.
/// `breakable` is `true` for `RoadBlockType::Smashable` (`1`) and `false` for
/// static/heavy roadblocks (`2 | 3 | 4`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoadblockSpec {
    pub scene_key: u32,
    pub serializer: usize,
    pub position: [f32; 3],
    pub forward: [f32; 3],
    pub breakable: bool,
}

/// Networked `EventConnections` row indices on `EscapeGameMode`'s root entity
/// bus (`entity = 1`), used with `nfs_world::logic::Fire`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct EscapeEvents {
    pub start: Vec<u32>,
    pub cooldown: Vec<u32>,
    pub resume_chase: Vec<u32>,
    pub busted: Vec<u32>,
    pub surrendered: Vec<u32>,
    pub evaded: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EscapeGameMode {
    pub layout: Layout,
    pub stats_logic: Layout,
    pub vfx_logic: Layout,
    pub lock_input_logic: Option<Layout>,
    pub busted_sequence: Option<Layout>,
    pub sequence_manager: Option<(u32, usize)>,
    pub root_bindings: [(u32, usize); 3],
    pub launcher_scene_key: u32,
    pub launcher_serializer: usize,
    pub escape_state: usize,
    pub cooldown_state: usize,
    pub evaded_state: usize,
    pub busted_state: usize,
    pub surrendered_state: usize,
    pub final_state: usize,
    pub fine_tracker_field: Option<usize>,
    pub cooldown_timer_field: Option<usize>,
    pub events: EscapeEvents,
    pub police_persona: Option<crate::rivals::Persona>,
    #[serde(default)]
    pub station_spawns: Vec<StationSpawn>,
    #[serde(default)]
    pub roadblocks: Vec<RoadblockSpec>,
}

fn bad(message: &str) -> Error {
    Error::Content(format!("police: {message}"))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum FineLimiter {
    None,
    Timer,
    OncePerChase,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FineDescriptor {
    pub action: u32,
    pub name: String,
    pub amount: u32,
    pub limiter: FineLimiter,
    pub limit_time: f32,
    pub is_pursuit_trigger: bool,
    pub is_no_surrender: bool,
    pub no_siren_blip: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HeatLevelDef {
    pub cop_limit: u8,
    pub allow_ram_maneuvers: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EscapeRules {
    pub bust_time: f32,
    pub bust_escape_time: f32,
    pub bust_min_target_speed: f32,
    pub bust_max_target_speed: f32,
    pub busting_multiple_cop_bonus: f32,
    pub bust_target_begin_max_range: f32,
    pub bust_target_end_min_range: f32,
    pub cooldown_dist_threshold: f32,
    pub time_hidden_until_cooldown: f32,
    pub time_before_cooldown_allowed: f32,
    pub surrender_start_speed_mph: f32,
    pub surrender_end_speed_mph: f32,
    pub min_surrender_prompt_time: f32,
    pub surrender_allowed_time_total: f32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Endpoints {
    pub cops_scene_key: u32,
    pub pursuit_manager: usize,
    pub illegal_activity_tracker: usize,
    pub cop_dispatch_manager: usize,
    pub cop_spawn_patrol: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Content {
    pub format: String,
    pub version: u64,
    pub build_sha256: String,
    pub endpoints: Endpoints,
    pub fine_descriptors: Vec<FineDescriptor>,
    pub excessive_speeding_extra_fine: u32,
    pub fine_remember_time: f32,
    pub cop_hit_remember_time: f32,
    pub periodic_fine_time: f32,
    pub heat_levels: Vec<u32>,
    pub rep_per_heat: Vec<u32>,
    pub visual_heat_per_heat: Vec<u8>,
    pub near_cop_radius: f32,
    pub near_cop_fine_influence: f32,
    pub far_cop_radius: f32,
    pub far_cop_fine_influence: f32,
    pub surrender_heat_level_threshold: u8,
    pub heat_level_defs: Vec<HeatLevelDef>,
    pub max_heat_per_outlaw_thread_unlocked: Vec<u8>,
    pub escape: EscapeRules,
}

impl Content {
    pub fn load(path: &Path) -> Result<Self, Error> {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(path)?
            .take(MAX_CONTENT_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_CONTENT_BYTES {
            return Err(bad("content byte bound"));
        }
        let parsed: Self = serde_json::from_slice(&bytes).map_err(|_| bad("JSON"))?;
        parsed.validate()?;
        Ok(parsed)
    }

    pub fn to_json(&self) -> Result<serde_json::Value, Error> {
        self.validate()?;
        serde_json::to_value(self).map_err(|_| bad("serialize"))
    }

    pub fn from_json(v: &serde_json::Value) -> Result<Self, Error> {
        let parsed: Self = serde_json::from_value(v.clone()).map_err(|_| bad("JSON"))?;
        parsed.validate()?;
        Ok(parsed)
    }

    pub fn validate(&self) -> Result<(), Error> {
        if self.format != FORMAT || self.version != VERSION {
            return Err(bad("format or version"));
        }
        if self.build_sha256.len() != 64
            || !self.build_sha256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(bad("build_sha256"));
        }
        if self.endpoints.cops_scene_key == 0 {
            return Err(bad("cops_scene_key"));
        }
        if self.fine_descriptors.is_empty() || self.fine_descriptors.len() > MAX_FINE_DESCRIPTORS {
            return Err(bad("fine_descriptors bound"));
        }
        for d in &self.fine_descriptors {
            if d.name.is_empty()
                || d.name.len() > 128
                || !d.limit_time.is_finite()
                || d.limit_time < 0.0
            {
                return Err(bad("fine descriptor field"));
            }
        }
        let n = self.heat_levels.len();
        if n == 0
            || n > MAX_HEAT_LEVELS
            || self.rep_per_heat.len() != n
            || self.visual_heat_per_heat.len() != n
        {
            return Err(bad("heat tables length"));
        }
        if self.heat_level_defs.is_empty() || self.heat_level_defs.len() > MAX_HEAT_LEVELS {
            return Err(bad("heat_level_defs bound"));
        }
        if self.max_heat_per_outlaw_thread_unlocked.is_empty()
            || self.max_heat_per_outlaw_thread_unlocked.len() > MAX_OUTLAW_CAPS
        {
            return Err(bad("max_heat_per_outlaw_thread_unlocked bound"));
        }
        for f in [
            self.fine_remember_time,
            self.cop_hit_remember_time,
            self.periodic_fine_time,
            self.near_cop_radius,
            self.near_cop_fine_influence,
            self.far_cop_radius,
            self.far_cop_fine_influence,
            self.escape.bust_time,
            self.escape.bust_escape_time,
            self.escape.bust_min_target_speed,
            self.escape.bust_max_target_speed,
            self.escape.busting_multiple_cop_bonus,
            self.escape.bust_target_begin_max_range,
            self.escape.bust_target_end_min_range,
            self.escape.cooldown_dist_threshold,
            self.escape.time_hidden_until_cooldown,
            self.escape.time_before_cooldown_allowed,
            self.escape.surrender_start_speed_mph,
            self.escape.surrender_end_speed_mph,
            self.escape.min_surrender_prompt_time,
            self.escape.surrender_allowed_time_total,
        ] {
            if !f.is_finite() || f < 0.0 {
                return Err(bad("negative or non-finite float"));
            }
        }
        if self.periodic_fine_time <= 0.0
            || self.escape.bust_time <= 0.0
            || self.escape.bust_escape_time <= 0.0
            || self.escape.cooldown_dist_threshold <= 0.0
        {
            return Err(bad("non-positive required timer or distance"));
        }
        Ok(())
    }
}

fn find_object<'a>(objects: &'a [Object], class: &str) -> Result<&'a Object, Error> {
    objects
        .iter()
        .find(|o| o.class == class)
        .ok_or_else(|| bad(&format!("missing {class}")))
}

fn f32_field(object: &Object, name: &str) -> Result<f32, Error> {
    match object.fields.get(name) {
        Some(Value::Float32(v)) if v.is_finite() && *v >= 0.0 => Ok(*v),
        _ => Err(bad(&format!("float field {name}"))),
    }
}

fn u32_from_i32_field(object: &Object, name: &str) -> Result<u32, Error> {
    match object.fields.get(name) {
        Some(Value::Int32(v)) if *v >= 0 => Ok(*v as u32),
        Some(Value::UInt32(v)) => Ok(*v),
        _ => Err(bad(&format!("int field {name}"))),
    }
}

fn u8_from_i32_field(object: &Object, name: &str) -> Result<u8, Error> {
    let v = u32_from_i32_field(object, name)?;
    u8::try_from(v).map_err(|_| bad(&format!("u8 bound {name}")))
}

fn i32_array(object: &Object, name: &str) -> Result<Vec<u32>, Error> {
    let Some(Value::Array(items)) = object.fields.get(name) else {
        return Err(bad(&format!("array field {name}")));
    };
    items
        .iter()
        .map(|v| match v {
            Value::Int32(n) if *n >= 0 => Ok(*n as u32),
            Value::UInt32(n) => Ok(*n),
            _ => Err(bad(&format!("array element in {name}"))),
        })
        .collect()
}

fn extract_fine_descriptors(tracker: &Object) -> Result<Vec<FineDescriptor>, Error> {
    let Some(Value::Array(items)) = tracker.fields.get("FineDescriptors") else {
        return Err(bad("missing FineDescriptors"));
    };
    if items.is_empty() || items.len() > MAX_FINE_DESCRIPTORS {
        return Err(bad("FineDescriptors bound"));
    }
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Value::Struct(fields) = item else {
            return Err(bad("FineDescriptor struct"));
        };
        let (action, name) = match fields.get("Action") {
            Some(Value::Enum { value, name }) if *value >= 0 => (
                *value as u32,
                name.clone().unwrap_or_else(|| format!("FA_{value}")),
            ),
            _ => return Err(bad("FineDescriptor.Action")),
        };
        let amount = match fields.get("Amount") {
            Some(Value::Int32(v)) if *v >= 0 => *v as u32,
            _ => return Err(bad("FineDescriptor.Amount")),
        };
        let limiter = match fields.get("Limiter") {
            Some(Value::Enum { value: 0, .. }) => FineLimiter::None,
            Some(Value::Enum { value: 1, .. }) => FineLimiter::Timer,
            Some(Value::Enum { value: 2, .. }) => FineLimiter::OncePerChase,
            _ => return Err(bad("FineDescriptor.Limiter")),
        };
        let limit_time = match fields.get("LimitTime") {
            Some(Value::Float32(v)) if v.is_finite() && *v >= 0.0 => *v,
            _ => return Err(bad("FineDescriptor.LimitTime")),
        };
        let bool_field = |k: &str| match fields.get(k) {
            Some(Value::Bool(b)) => Ok(*b),
            _ => Err(bad(&format!("FineDescriptor.{k}"))),
        };
        out.push(FineDescriptor {
            action,
            name,
            amount,
            limiter,
            limit_time,
            is_pursuit_trigger: bool_field("IsPursuitTrigger")?,
            is_no_surrender: bool_field("IsNoSurrender")?,
            no_siren_blip: bool_field("NoSirenBlip")?,
        });
    }
    Ok(out)
}

fn extract_heat_level_defs(escalation: &Object) -> Result<Vec<HeatLevelDef>, Error> {
    let Some(Value::Array(items)) = escalation.fields.get("HeatLevelDefs") else {
        return Err(bad("missing HeatLevelDefs"));
    };
    if items.is_empty() || items.len() > MAX_HEAT_LEVELS {
        return Err(bad("HeatLevelDefs bound"));
    }
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Value::Struct(fields) = item else {
            return Err(bad("HeatLevelDef struct"));
        };
        let cop_limit = match fields.get("CopLimit") {
            Some(Value::Int32(v)) if *v >= 0 && *v <= i32::from(u8::MAX) => *v as u8,
            _ => return Err(bad("HeatLevelDef.CopLimit")),
        };
        let allow_ram_maneuvers = match fields.get("AllowRamManeuvers") {
            Some(Value::Bool(b)) => *b,
            _ => return Err(bad("HeatLevelDef.AllowRamManeuvers")),
        };
        out.push(HeatLevelDef {
            cop_limit,
            allow_ram_maneuvers,
        });
    }
    Ok(out)
}

/// Extract authored police and pursuit configuration from an opened installation.
pub fn extract(index: &mut AssetIndex) -> Result<Content, Error> {
    let build_sha256 = index.identity.executable_sha256.clone();

    let cops_bindings = index.scene_bindings(COPS_SUBLEVEL)?;
    let find_ser = |class: &str| {
        cops_bindings
            .iter()
            .find(|b| b.class == class)
            .map(|b| b.serializer)
            .ok_or_else(|| bad(&format!("missing {class} in {COPS_SUBLEVEL}")))
    };
    let endpoints = Endpoints {
        cops_scene_key: crate::assets::scene_key(COPS_SUBLEVEL),
        pursuit_manager: find_ser("PursuitManagerEntityData")?,
        illegal_activity_tracker: find_ser("IllegalActivityTrackerEntityData")?,
        cop_dispatch_manager: find_ser("CopDispatchManagerEntityData")?,
        cop_spawn_patrol: find_ser("CopSpawnPatrolEntityData")?,
    };

    let cops_objs = index.assets.objects(COPS_LOGIC)?.to_vec();
    let tracker = find_object(&cops_objs, "IllegalActivityTrackerEntityData")?;
    let heat_mgr = find_object(&cops_objs, "PursuitHeatManagerEntityData")?;

    let fine_descriptors = extract_fine_descriptors(tracker)?;
    let excessive_speeding_extra_fine = u32_from_i32_field(tracker, "ExcessiveSpeedingExtraFine")?;
    let fine_remember_time = f32_field(tracker, "FineRememberTime")?;
    let cop_hit_remember_time = f32_field(tracker, "CopHitRememberTime")?;
    let max_heat_per_outlaw_thread_unlocked =
        i32_array(heat_mgr, "MaxHeatPerOutlawThreadUnlocked")?
            .into_iter()
            .map(|v| u8::try_from(v).map_err(|_| bad("outlaw heat cap u8")))
            .collect::<Result<Vec<_>, _>>()?;

    let gm_objs = index.assets.objects(ESCAPE_GAME_MODE)?.to_vec();
    let fine_tracker = find_object(&gm_objs, "CopFineTrackerEntityData")?;
    let heat_escalation = find_object(&gm_objs, "HeatEscalationEntityData")?;

    let periodic_fine_time = f32_field(fine_tracker, "PeriodicFineTime")?;
    let heat_levels = i32_array(fine_tracker, "HeatLevels")?;
    let rep_per_heat = i32_array(fine_tracker, "RepPerHeat")?;
    let visual_heat_per_heat = i32_array(fine_tracker, "VisualHeatPerHeat")?
        .into_iter()
        .map(|v| u8::try_from(v).map_err(|_| bad("visual heat u8")))
        .collect::<Result<Vec<_>, _>>()?;
    let near_cop_radius = f32_field(fine_tracker, "NearCopRadius")?;
    let near_cop_fine_influence = f32_field(fine_tracker, "NearCopFineInfluence")?;
    let far_cop_radius = f32_field(fine_tracker, "FarCopRadius")?;
    let far_cop_fine_influence = f32_field(fine_tracker, "FarCopFineInfluence")?;

    let surrender_heat_level_threshold =
        u8_from_i32_field(heat_escalation, "SurrenderHeatLevelThreshold")?;
    let heat_level_defs = extract_heat_level_defs(heat_escalation)?;

    let state_objs = index.assets.objects(ESCAPE_STATE_PREFAB)?.to_vec();
    let escape_state = find_object(&state_objs, "EscapeGameModeStateEntityData")?;
    let escape = EscapeRules {
        bust_time: f32_field(escape_state, "BustTime")?,
        bust_escape_time: f32_field(escape_state, "BustEscapeTime")?,
        bust_min_target_speed: f32_field(escape_state, "BustMinTargetSpeed")?,
        bust_max_target_speed: f32_field(escape_state, "BustMaxTargetSpeed")?,
        busting_multiple_cop_bonus: f32_field(escape_state, "BustingMultipleCopBonus")?,
        bust_target_begin_max_range: f32_field(escape_state, "BustTargetBeginMaxRange")?,
        bust_target_end_min_range: f32_field(escape_state, "BustTargetEndMinRange")?,
        cooldown_dist_threshold: f32_field(escape_state, "CooldownDistThreshold")?,
        time_hidden_until_cooldown: f32_field(escape_state, "TimeHiddenUntilCooldown")?,
        time_before_cooldown_allowed: f32_field(escape_state, "TimeBeforeCooldownAllowed")?,
        surrender_start_speed_mph: f32_field(escape_state, "SurrenderStartSpeedMph")?,
        surrender_end_speed_mph: f32_field(escape_state, "SurrenderEndSpeedMph")?,
        min_surrender_prompt_time: f32_field(escape_state, "MinSurrenderPromptTime")?,
        surrender_allowed_time_total: f32_field(escape_state, "SurrenderAllowedTimeTotal")?,
    };

    let content = Content {
        format: FORMAT.into(),
        version: VERSION,
        build_sha256,
        endpoints,
        fine_descriptors,
        excessive_speeding_extra_fine,
        fine_remember_time,
        cop_hit_remember_time,
        periodic_fine_time,
        heat_levels,
        rep_per_heat,
        visual_heat_per_heat,
        near_cop_radius,
        near_cop_fine_influence,
        far_cop_radius,
        far_cop_fine_influence,
        surrender_heat_level_threshold,
        heat_level_defs,
        max_heat_per_outlaw_thread_unlocked,
        escape,
    };
    content.validate()?;
    Ok(content)
}

/// Extract the replicated `EscapeGameMode` blueprint layout, manager bindings,
/// channel bindings and state serializer indices from an opened installation.
pub fn extract_escape_game_mode(index: &mut AssetIndex) -> Result<EscapeGameMode, Error> {
    let rules = Rules::from_json(&index.identity.participant_logic.to_json())?;
    let scene_rules = index.identity.scenes.clone();
    let startup = index.startup_entries(&scene_rules.level)?;
    let cops_scene_lower = COPS_SUBLEVEL.to_lowercase();
    let bundle = startup
        .iter()
        .position(|e| {
            e.kind == StartupKind::SubLevel && e.name.eq_ignore_ascii_case(&cops_scene_lower)
        })
        .and_then(|i| u16::try_from(i + 1).ok())
        .ok_or_else(|| bad("cops sublevel bundle is not loaded"))?;
    let catalog = index.catalog(&cops_scene_lower)?;
    let gm_ref = index.reference(&cops_scene_lower, ESCAPE_GAME_MODE)?;
    let stats_ref = index.reference(&cops_scene_lower, PURSUIT_STATS_LOGIC)?;
    let vfx_ref = index.reference(&cops_scene_lower, PURSUIT_VFX_LOGIC)?;
    let lock_reg = match index.reference(&cops_scene_lower, LOCK_VEHICLE_INPUT_LOGIC) {
        Ok(r) => Some((bundle, catalog.clone(), r)),
        Err(_) => startup
            .iter()
            .position(|e| {
                e.kind == StartupKind::SubLevel && e.name.eq_ignore_ascii_case(MANAGER_SCENE)
            })
            .and_then(|i| u16::try_from(i + 1).ok())
            .and_then(|b| {
                let c = index.catalog(MANAGER_SCENE).ok()?;
                let r = index
                    .reference(MANAGER_SCENE, LOCK_VEHICLE_INPUT_LOGIC)
                    .ok()?;
                Some((b, c, r))
            }),
    };
    let busted_seq_reg = match index.reference(&cops_scene_lower, BUSTED_SEQUENCE) {
        Ok(r) => Some((bundle, catalog.clone(), r)),
        Err(_) => startup
            .iter()
            .position(|e| {
                e.kind == StartupKind::SubLevel && e.name.eq_ignore_ascii_case(MANAGER_SCENE)
            })
            .and_then(|i| u16::try_from(i + 1).ok())
            .and_then(|b| {
                let c = index.catalog(MANAGER_SCENE).ok()?;
                let r = index.reference(MANAGER_SCENE, BUSTED_SEQUENCE).ok()?;
                Some((b, c, r))
            }),
    };
    let sequence_rules = index.identity.sequences.clone();

    let mut graph = Graph::new(&mut index.assets);
    let mut scenes = SceneLookup {
        roots: scene_roots(&mut graph, &scene_rules.level, &startup)?,
        rules: &scene_rules,
        endpoints: BTreeMap::new(),
        loaded: BTreeSet::new(),
    };
    let cops_root = scenes
        .roots
        .get(&cops_scene_lower)
        .ok_or_else(|| bad("cops sublevel root missing"))?
        .clone();
    let cops_nodes = graph.read(cops_root)?;
    let launcher = cops_nodes
        .iter()
        .find(|n| n.object.class == "PursuitManagerEntityData")
        .ok_or_else(|| bad("PursuitManagerEntityData missing in cops scene"))?
        .site
        .clone();
    let (launcher_scene_key, launcher_serializer) = scenes.endpoint(&mut graph, &launcher)?;

    let gm_nodes = graph.read(Site::root(ESCAPE_GAME_MODE))?;
    let (gm_buses, gm_fields) = crate::events::fields(&gm_nodes, &rules, "GameModeEntityData")?;
    let gm_root = gm_fields[0].0.clone();

    // Channels linked from the GameMode root bind to the launcher in Cops;
    // channels internal to sub-prefabs (if any) bind to matching local channels.
    let root_linked: BTreeSet<Site> = graph
        .links(&gm_root, rules.root_channels)?
        .into_iter()
        .filter(|e| e.port == 0)
        .map(|e| e.site)
        .collect();
    let external_channels: Vec<(Site, String)> = gm_fields
        .iter()
        .filter(|(site, class, kind)| {
            *kind == Kind::RpcReference
                && crate::events::channel_class(class).is_some()
                && root_linked.contains(site)
        })
        .map(|(site, class, _)| (site.clone(), class.clone()))
        .collect();
    let bound_external =
        crate::events::bind(&mut graph, &external_channels, &gm_root, &launcher, &rules)?;
    let mut gm_binding = BTreeMap::new();
    for ((reference, _), target) in external_channels.iter().zip(bound_external) {
        let (content_key, serializer) = scenes.endpoint(&mut graph, &target)?;
        gm_binding.insert(
            reference.clone(),
            Binding::Scene {
                content_key,
                serializer,
            },
        );
    }

    // Bind internal LinkedSchematicChannelReferenceEntityData to matching local
    // LinkedSchematicChannelEntityData inside EscapeGameMode by ChannelAsset.
    let mut local_channels: Vec<(usize, (String, usize))> = Vec::new();
    for (idx, (site, class, kind)) in gm_fields.iter().enumerate() {
        if *kind == Kind::Rpc
            && class == "LinkedSchematicChannelEntityData"
            && let Ok(asset) = graph.target_field(site, "ChannelAsset")
        {
            local_channels.push((idx, asset));
        }
    }
    for (site, class, kind) in &gm_fields {
        if *kind == Kind::RpcReference
            && class == "LinkedSchematicChannelReferenceEntityData"
            && !gm_binding.contains_key(site)
            && let Ok(asset) = graph.target_field(site, "ChannelAsset")
            && let Some((serializer, _)) = local_channels.iter().find(|(_, a)| *a == asset)
        {
            gm_binding.insert(
                site.clone(),
                Binding::GameMode {
                    serializer: *serializer,
                },
            );
        }
    }

    let manager_root = scenes
        .roots
        .get(MANAGER_SCENE)
        .ok_or_else(|| bad("manager scene missing"))?
        .clone();
    let manager_nodes = graph.read(manager_root)?;
    // Scan startup sublevels for an authored police PersonaEntityData (matched
    // by its VehicleItemData referencing a police interceptor rather than its
    // localization PersonaNameId, so it carries the complete bumper/lightbar/livery
    // part list).
    let mut police_persona: Option<crate::rivals::Persona> = None;
    let all_roots: Vec<Site> = scenes.roots.values().cloned().collect();
    'persona_search: for root in all_roots {
        let Ok(nodes) = graph.read(root) else {
            continue;
        };
        for (ordinal, node) in nodes
            .iter()
            .filter(|n| n.object.class == "PersonaEntityData")
            .enumerate()
        {
            let is_police_vehicle =
                graph
                    .target_field(&node.site, "VehicleItemData")
                    .is_ok_and(|(veh_asset, _)| {
                        let lower = veh_asset.to_ascii_lowercase();
                        lower.contains("crownvictoriapoliceinterceptor") || lower.contains("police")
                    });
            if !is_police_vehicle {
                continue;
            }
            if let Ok(p) = crate::rivals::extract::persona(&mut graph, &node.site.key, ordinal) {
                let prefers = p.preset.additional.len()
                    > police_persona
                        .as_ref()
                        .map_or(0, |cur| cur.preset.additional.len());
                if police_persona.is_none() || prefers {
                    police_persona = Some(p);
                }
                if police_persona
                    .as_ref()
                    .is_some_and(|cur| !cur.preset.additional.is_empty())
                {
                    break 'persona_search;
                }
            }
        }
    }
    let mut root_bindings = [(0, 0); 3];
    let mut game_mode_bus = None;
    for (slot, class) in MANAGER_CLASSES.iter().enumerate() {
        let node = manager_nodes
            .iter()
            .find(|n| n.object.class == *class)
            .ok_or_else(|| bad(&format!("manager scene has no {class}")))?;
        root_bindings[slot] = scenes.endpoint(&mut graph, &node.site)?;
        if slot == 1 {
            game_mode_bus = Some(embedded_bus(&manager_nodes, &node.site)?);
        }
    }

    let sequence_manager = manager_nodes
        .iter()
        .find(|n| n.object.class == "StateSequenceManagerEntityData")
        .and_then(|n| scenes.endpoint(&mut graph, &n.site).ok());
    // Extract parked police station spawn points (`CopSpawnPointEntityData`)
    // and roadblocks (`RoadblockEntityData`) across the four district Cops
    // sublevels.
    let read_linear_transform = |object: &Object| -> Option<[[f32; 3]; 4]> {
        let Value::Struct(tf) = object
            .fields
            .get("BlueprintTransform")
            .or_else(|| object.fields.get("Transform"))?
        else {
            return None;
        };
        let vec3 = |key: &str| -> Option<[f32; 3]> {
            let Value::Struct(v) = tf.get(key)? else {
                return None;
            };
            let f = |axis: &str| match v.get(axis) {
                Some(Value::Float32(x)) if x.is_finite() => Some(*x),
                _ => None,
            };
            Some([f("x")?, f("y")?, f("z")?])
        };
        Some([
            vec3("right")?,
            vec3("up")?,
            vec3("forward")?,
            vec3("trans")?,
        ])
    };
    let compose_transform = |child: [[f32; 3]; 4], parent: [[f32; 3]; 4]| -> [[f32; 3]; 4] {
        let mul_dir = |v: [f32; 3]| -> [f32; 3] {
            [
                v[0] * parent[0][0] + v[1] * parent[1][0] + v[2] * parent[2][0],
                v[0] * parent[0][1] + v[1] * parent[1][1] + v[2] * parent[2][1],
                v[0] * parent[0][2] + v[1] * parent[1][2] + v[2] * parent[2][2],
            ]
        };
        let t = mul_dir(child[3]);
        [
            mul_dir(child[0]),
            mul_dir(child[1]),
            mul_dir(child[2]),
            [
                t[0] + parent[3][0],
                t[1] + parent[3][1],
                t[2] + parent[3][2],
            ],
        ]
    };
    const IDENTITY_TF: [[f32; 3]; 4] = [
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 0.0],
    ];
    let mut station_spawns: Vec<StationSpawn> = Vec::new();
    let mut roadblocks: Vec<RoadblockSpec> = Vec::new();
    const OBB_LINK: u32 = 0x5d67_851f;
    for district in COP_DISTRICTS {
        let Some(root) = scenes.roots.get(district).cloned() else {
            continue;
        };
        if let Ok(nodes) = graph.read(root) {
            for node in nodes
                .iter()
                .filter(|n| n.object.class == "CopSpawnPointEntityData")
            {
                let req_heat = match node.object.fields.get("RequiredHeat") {
                    Some(Value::Int32(v)) => *v,
                    _ => 0,
                };
                let auto_spawn = match node.object.fields.get("AutoSpawn") {
                    Some(Value::Bool(v)) => *v,
                    _ => true,
                };
                if req_heat > 0 || !auto_spawn {
                    continue;
                }
                let Some([right, up, forward, trans]) = read_linear_transform(&node.object) else {
                    continue;
                };
                let too_close = station_spawns.iter().any(|s| {
                    let dx = s.position[0] - trans[0];
                    let dz = s.position[2] - trans[2];
                    dx * dx + dz * dz < 120.0 * 120.0
                });
                if !too_close && station_spawns.len() < 32 {
                    station_spawns.push(StationSpawn {
                        position: trans,
                        basis: [right, up, forward],
                    });
                }
            }
        }
        // Extract RoadblockEntityData directly from the district's scene walk
        // (`construct_tree`) and its linked OBBData (`OBB_LINK = 0x5d67_851f`),
        // matching the native RoadblockManager geometry (centre = OBB translation).
        let scene_key = crate::assets::scene_key(district);
        let mut obbs: BTreeMap<(String, usize), (String, usize)> = BTreeMap::new();
        if let Ok(subworld) = graph.source.object(&(district.to_owned(), 0))
            && let Some(Value::Array(links)) = subworld.fields.get("LinkConnections")
        {
            for link in links {
                let Some(fields) = link.as_fields() else {
                    continue;
                };
                let src_field = match fields.get("SourceFieldId") {
                    Some(Value::Int32(v)) => *v as u32,
                    Some(Value::UInt32(v)) => *v,
                    _ => continue,
                };
                if src_field != OBB_LINK {
                    continue;
                }
                let (Some(src_ptr), Some(tgt_ptr)) = (
                    fields.get("Source").and_then(Value::as_pointer),
                    fields.get("Target").and_then(Value::as_pointer),
                ) else {
                    continue;
                };
                if let (Ok(Some(from)), Ok(Some(to))) = (
                    graph.source.target(district, src_ptr),
                    graph.source.target(district, tgt_ptr),
                ) {
                    obbs.insert(from, to);
                }
            }
        }
        if let Ok((_, instances, parents)) =
            crate::scenes::construct_tree(graph.source, &scene_rules, district, true)
        {
            for (n, instance) in instances.iter().enumerate() {
                let Ok(object) = graph
                    .source
                    .object(&(instance.asset.clone(), instance.index))
                else {
                    continue;
                };
                if object.class != "RoadblockEntityData" {
                    continue;
                }
                let Some(serializer) = instance.serializer else {
                    continue;
                };
                let breakable = match object.fields.get("RoadBlockType") {
                    Some(Value::Enum { value: 1, .. } | Value::Int32(1)) => true,
                    Some(Value::Enum { value: 2..=4, .. } | Value::Int32(2..=4)) => false,
                    _ => continue,
                };
                let mut world = read_linear_transform(&object).unwrap_or(IDENTITY_TF);
                let mut layer = IDENTITY_TF;
                let mut prefab: Option<(String, usize)> = None;
                let mut at = n;
                let mut depth = 0usize;
                while let Some(Some((p, blueprint))) = parents.get(at).copied() {
                    at = p;
                    depth += 1;
                    if depth > crate::scenes::MAX_GRAPH_DEPTH {
                        break;
                    }
                    if !blueprint {
                        continue;
                    }
                    let reference = &instances[p];
                    if let Ok(ref_obj) = graph
                        .source
                        .object(&(reference.asset.clone(), reference.index))
                        && let Some(placed) = read_linear_transform(&ref_obj)
                    {
                        world = compose_transform(world, placed);
                        if prefab.is_none() {
                            prefab = Some((reference.asset.clone(), reference.index));
                        } else {
                            layer = compose_transform(layer, placed);
                        }
                    } else if prefab.is_none() {
                        prefab = Some((reference.asset.clone(), reference.index));
                    }
                }
                let position = prefab
                    .as_ref()
                    .and_then(|key| obbs.get(key))
                    .and_then(|obb_key| graph.source.object(obb_key).ok())
                    .and_then(|obb| read_linear_transform(&obb))
                    .map(|local| compose_transform(local, layer)[3])
                    .unwrap_or(world[3]);
                if position[0] == 0.0 && position[1] == 0.0 && position[2] == 0.0 {
                    continue;
                }
                roadblocks.push(RoadblockSpec {
                    scene_key,
                    serializer,
                    position,
                    forward: world[2],
                    breakable,
                });
            }
        }
    }

    let gm_index: BTreeMap<Site, usize> = gm_fields
        .iter()
        .enumerate()
        .map(|(i, (site, _, _))| (site.clone(), i))
        .collect();

    let extract_logic = |graph: &mut Graph<crate::scan::Assets>,
                         scenes: &mut SceneLookup<'_>,
                         bp: &str,
                         logic_bundle: u16,
                         logic_catalog: &[(u32, u32)],
                         logic_ref: crate::assets::AssetReference|
     -> Result<Layout, Error> {
        let spawner = gm_nodes
            .iter()
            .find(|n| {
                n.object.class == "ParticipantLogicSpawnerEntityData"
                    && graph
                        .target_field(&n.site, "ParticipantLogicBlueprint")
                        .is_ok_and(|(name, _)| name.eq_ignore_ascii_case(bp))
            })
            .ok_or_else(|| bad(&format!("spawner for {bp} missing")))?
            .site
            .clone();
        let nodes = graph.read(Site::root(bp))?;
        let (buses, field_sites) = crate::participant_logic::shape(&nodes, &rules)?;
        let refs: Vec<(Site, String)> = field_sites
            .iter()
            .filter(|(_, k)| *k == Kind::RpcReference)
            .map(|(s, _)| Ok((s.clone(), graph.object(s)?.class)))
            .collect::<Result<_, Error>>()?;
        let targets = crate::events::bind(graph, &refs, &field_sites[0].0, &spawner, &rules)?;
        let mut bindings = BTreeMap::new();
        for ((reference, _), target) in refs.iter().zip(targets) {
            let binding = if let Some(&index) = gm_index.get(&target) {
                Binding::GameMode { serializer: index }
            } else {
                let (content_key, serializer) = scenes.endpoint(graph, &target)?;
                Binding::Scene {
                    content_key,
                    serializer,
                }
            };
            bindings.insert(reference.clone(), binding);
        }
        let sub_id = embedded_bus(&gm_nodes, &spawner)?;
        let fields_out = field_sites
            .iter()
            .map(|(site, kind)| {
                let class = graph.object(site)?.class;
                Ok(Field {
                    kind: *kind,
                    class,
                    asset: site.key.0.clone(),
                    object: site.key.1,
                    binding: bindings.get(site).copied(),
                    mirrors: None,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let layout = Layout {
            blueprint: bp.to_lowercase(),
            asset: Asset {
                bundle: logic_bundle,
                type_id: u16::try_from(logic_ref.class_id)
                    .map_err(|_| bad("police logic class ID"))?,
                local_index: u16::try_from(logic_ref.local_index)
                    .map_err(|_| bad("police logic ordinal"))?,
            },
            catalog: logic_catalog.to_vec(),
            bus_count: buses,
            sub_id,
            occurrence: 0,
            fields: fields_out,
        };
        layout.profile()?;
        Ok(layout)
    };

    let stats_logic = extract_logic(
        &mut graph,
        &mut scenes,
        PURSUIT_STATS_LOGIC,
        bundle,
        &catalog,
        stats_ref,
    )?;
    let vfx_logic = extract_logic(
        &mut graph,
        &mut scenes,
        PURSUIT_VFX_LOGIC,
        bundle,
        &catalog,
        vfx_ref,
    )?;
    let lock_input_logic = match lock_reg {
        Some((b, c, r)) => {
            extract_logic(&mut graph, &mut scenes, LOCK_VEHICLE_INPUT_LOGIC, b, &c, r).ok()
        }
        None => None,
    };

    let busted_sequence = busted_seq_reg.and_then(|(seq_bundle, seq_catalog, seq_ref)| {
        let spawner = gm_nodes
            .iter()
            .find(|n| {
                n.site.key.0.eq_ignore_ascii_case(BUSTED_STATE_PREFAB)
                    && n.object.class == "ParticipantSequenceSpawnerGameModeStateEntityData"
            })?
            .site
            .clone();
        let nodes = graph.read(Site::root(BUSTED_SEQUENCE)).ok()?;
        let (buses, field_sites) =
            crate::sequences::authored::shape(&nodes, &sequence_rules).ok()?;
        let refs: Vec<(Site, String)> = field_sites
            .iter()
            .filter(|(_, _, k)| *k == Kind::RpcReference)
            .map(|(s, class, _)| (s.clone(), class.clone()))
            .collect();
        let targets =
            crate::events::bind(&mut graph, &refs, &field_sites[0].0, &spawner, &rules).ok()?;
        let mut bindings = BTreeMap::new();
        for ((reference, _), target) in refs.iter().zip(targets) {
            let binding = if let Some(&index) = gm_index.get(&target) {
                Binding::GameMode { serializer: index }
            } else {
                let (content_key, serializer) = scenes.endpoint(&mut graph, &target).ok()?;
                Binding::Scene {
                    content_key,
                    serializer,
                }
            };
            bindings.insert(reference.clone(), binding);
        }
        let sub_id = embedded_bus(&gm_nodes, &spawner).ok()?;
        let fields_out: Vec<Field> = field_sites
            .iter()
            .map(|(site, class, kind)| Field {
                kind: *kind,
                class: class.clone(),
                asset: site.key.0.clone(),
                object: site.key.1,
                binding: bindings.get(site).copied(),
                mirrors: None,
            })
            .collect();
        let layout = Layout {
            blueprint: BUSTED_SEQUENCE.to_lowercase(),
            asset: Asset {
                bundle: seq_bundle,
                type_id: u16::try_from(seq_ref.class_id).ok()?,
                local_index: u16::try_from(seq_ref.local_index).ok()?,
            },
            catalog: seq_catalog,
            bus_count: buses,
            sub_id,
            occurrence: 0,
            fields: fields_out,
        };
        layout.profile().ok()?;
        Some(layout)
    });

    // Extract networked EventConnections row indices on EscapeGameMode's root bus.
    let mut events = EscapeEvents::default();
    if let Ok(gm_bp) = graph.object(&Site::root(ESCAPE_GAME_MODE))
        && let Some(Value::Array(conns)) = gm_bp.fields.get("EventConnections")
    {
        for (raw_idx, conn) in conns.iter().enumerate() {
            let Value::Struct(s) = conn else {
                continue;
            };
            let is_networked =
                matches!(s.get("TargetType"), Some(Value::Enum { value: 4 | 5, .. }));
            if !is_networked {
                continue;
            }
            let event_id = match s.get("SourceEvent") {
                Some(Value::Struct(ev)) => match ev.get("Id") {
                    Some(Value::Int32(id)) => *id,
                    _ => continue,
                },
                _ => continue,
            };
            let row = raw_idx as u32;
            match event_id {
                1527540373 => events.start.push(row),
                684192801 => events.cooldown.push(row),
                -25975264 => events.resume_chase.push(row),
                1762471925 => events.busted.push(row),
                943182379 => events.surrendered.push(row),
                1380855491 => events.evaded.push(row),
                _ => {}
            }
        }
    }

    let gm_fields_out: Vec<Field> = gm_fields
        .iter()
        .map(|(site, class, kind)| {
            Ok(Field {
                kind: *kind,
                class: class.clone(),
                asset: site.key.0.clone(),
                object: site.key.1,
                binding: gm_binding.get(site).copied(),
                mirrors: None,
            })
        })
        .collect::<Result<_, Error>>()?;

    let find_state = |asset: &str, class: &str| {
        gm_fields_out
            .iter()
            .position(|f| f.asset.eq_ignore_ascii_case(asset) && f.class == class)
            .ok_or_else(|| bad(&format!("missing state {class} in {asset}")))
    };

    let escape_state = find_state(ESCAPE_STATE_PREFAB, "EscapeGameModeStateEntityData")?;
    let cooldown_state = find_state(COOLDOWN_STATE_PREFAB, "CooldownGameModeStateEntityData")?;
    let evaded_state = find_state(EVADED_STATE_PREFAB, "SimpleGameModeStateEntityData")?;
    let busted_state = find_state(
        BUSTED_STATE_PREFAB,
        "ParticipantSequenceSpawnerGameModeStateEntityData",
    )?;
    let surrendered_state = find_state(SURRENDERED_STATE_PREFAB, "SimpleGameModeStateEntityData")?;
    let final_state = find_state(FINAL_STATE_PREFAB, "SimpleGameModeStateEntityData")?;
    let fine_tracker_field = gm_fields_out
        .iter()
        .position(|f| f.kind == Kind::RpcCopFineTracker);
    let cooldown_timer_field = gm_fields_out.iter().position(|f| {
        f.asset.eq_ignore_ascii_case(COOLDOWN_STATE_PREFAB) && f.class == "SyncedTimerEntityData"
    });

    let layout = Layout {
        blueprint: ESCAPE_GAME_MODE.into(),
        asset: Asset {
            bundle,
            type_id: u16::try_from(gm_ref.class_id)
                .map_err(|_| bad("escape game mode class ID"))?,
            local_index: u16::try_from(gm_ref.local_index)
                .map_err(|_| bad("escape game mode ordinal"))?,
        },
        catalog,
        bus_count: gm_buses,
        sub_id: game_mode_bus.ok_or_else(|| bad("game mode manager bus"))?,
        occurrence: 0,
        fields: gm_fields_out,
    };
    layout.profile()?;

    Ok(EscapeGameMode {
        layout,
        stats_logic,
        vfx_logic,
        lock_input_logic,
        busted_sequence,
        sequence_manager,
        root_bindings,
        launcher_scene_key,
        launcher_serializer,
        escape_state,
        cooldown_state,
        evaded_state,
        busted_state,
        surrendered_state,
        final_state,
        fine_tracker_field,
        cooldown_timer_field,
        events,
        police_persona,
        station_spawns,
        roadblocks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_content() -> Content {
        Content {
            format: FORMAT.into(),
            version: VERSION,
            build_sha256: "a".repeat(64),
            endpoints: Endpoints {
                cops_scene_key: 0x71d2_b58e,
                pursuit_manager: 1,
                illegal_activity_tracker: 5,
                cop_dispatch_manager: 12,
                cop_spawn_patrol: 15,
            },
            fine_descriptors: vec![
                FineDescriptor {
                    action: 4,
                    name: "FA_CopSmash".into(),
                    amount: 150,
                    limiter: FineLimiter::Timer,
                    limit_time: 5.0,
                    is_pursuit_trigger: true,
                    is_no_surrender: false,
                    no_siren_blip: false,
                },
                FineDescriptor {
                    action: 9,
                    name: "FA_Speeding".into(),
                    amount: 50,
                    limiter: FineLimiter::None,
                    limit_time: 0.0,
                    is_pursuit_trigger: true,
                    is_no_surrender: false,
                    no_siren_blip: false,
                },
            ],
            excessive_speeding_extra_fine: 20,
            fine_remember_time: 3.0,
            cop_hit_remember_time: 3.0,
            periodic_fine_time: 5.0,
            heat_levels: vec![100, 500, 1500, 3000],
            rep_per_heat: vec![0, 100, 1000, 2500],
            visual_heat_per_heat: vec![1, 1, 1, 2],
            near_cop_radius: 15.0,
            near_cop_fine_influence: 0.25,
            far_cop_radius: 30.0,
            far_cop_fine_influence: 0.1,
            surrender_heat_level_threshold: 1,
            heat_level_defs: vec![
                HeatLevelDef {
                    cop_limit: 1,
                    allow_ram_maneuvers: false,
                },
                HeatLevelDef {
                    cop_limit: 2,
                    allow_ram_maneuvers: false,
                },
            ],
            max_heat_per_outlaw_thread_unlocked: vec![4, 8, 8, 15, 15, 15],
            escape: EscapeRules {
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
        }
    }

    #[test]
    fn json_round_trip_and_bounds_validation() {
        let content = sample_content();
        let json = content.to_json().unwrap();
        let decoded = Content::from_json(&json).unwrap();
        assert_eq!(decoded, content);

        let mut bad_heat = content.clone();
        bad_heat.rep_per_heat.pop();
        assert!(bad_heat.validate().is_err());

        let mut bad_timer = content.clone();
        bad_timer.escape.bust_time = 0.0;
        assert!(bad_timer.validate().is_err());

        let mut bad_nan = content.clone();
        bad_nan.near_cop_radius = f32::NAN;
        assert!(bad_nan.validate().is_err());
    }
}
