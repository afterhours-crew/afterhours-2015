// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The installed composition of a pursuit's ghosts (#409): the escape game
//! mode the copslogic's PursuitManager launches, its participant logics and
//! the busted result sequence, all registered in the Cops sub-level.
//!
//! - The mode's channel references bind to the PursuitManager's linked
//!   channels in declared order, like an event's mode binds to its start
//!   area (`events::bind`); official drag ep2 row 41422 names the Cops
//!   sub-level's selectors 9, 1, 2, 3, 5, 7, 8 and the Gameplay scene's 60.
//! - The illegalactivityplb is a scene logic of the Cops sub-level
//!   (`participant_layout`, its spawner there).
//! - The roadblockcollision, pursuitstats and pursuitvfx plbs and the busted
//!   sequence are the mode's children: their linked channel references bind
//!   to the mode's linked channels with the same channel asset, i.e. a mode
//!   field (official: pursuitstatsplb on mode selectors 36, 41, 38, 39;
//!   pursuitvfxplb 36, 40; the busted sequence 16, 17).
//!
//! Values, lifecycle and ghost IDs are the caller's.
use super::{BUSTED_SEQUENCE, COPS_LOGIC, ESCAPE_GAME_MODE};
use crate::{
    Error,
    assets::AssetIndex,
    events::{bind, channel_class, fields},
    graph::{
        scenes::{SceneLookup, scene_roots},
        *,
    },
    participant_logic::{Owner, Rules},
    world::StartupKind,
};
use nfs_frostbite::ebx::Value;
use nfs_world::replication::entity::{Kind, Profile, creation::Asset};
use std::collections::BTreeMap;

pub const COPS_SCENE: &str = "levels/genesis01/cops";
pub const ILLEGAL_ACTIVITY: &str = "gameplay/cops/illegalactivityplb";
pub const ROADBLOCK_COLLISION: &str = "gameplay/cops/roadblockcollisionplb";
pub const STATS: &str = "gameplay/cops/pursuitstatsplb";
pub const VFX: &str = "gameplay/cops/pursuitvfxplb";
/// The busted state's input lock (EBX bustedgamemodestateprefab #7
/// ParticipantLogicSpawner).
pub const LOCK: &str = "gameplay/lockvehicleinputparticipantlogic";
const MANAGER_SCENE: &str = "levels/genesis01/gameplay";
const MANAGER_CLASSES: [&str; 3] = [
    "GameTimeEntityData",
    "GameModeManagerEntityData",
    "ParticipantManagerEntityData",
];

/// Where one channel reference field points.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Target {
    /// A scene serializer (content key, serializer field index).
    Scene { content_key: u32, serializer: usize },
    /// A field of the escape game mode.
    Mode { field: usize },
}

/// One pursuit ghost's installed composition.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Ghost {
    pub asset: Asset,
    pub bus_count: u16,
    pub kinds: Vec<Kind>,
    /// Channel reference fields and their targets.
    pub channels: BTreeMap<usize, Target>,
}
impl Ghost {
    pub fn profile(&self) -> Result<Profile, Error> {
        Profile::new(&self.kinds).map_err(|_| bad("pursuit ghost profile"))
    }
}

/// Every pursuit ghost of the installation.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Ghosts {
    /// The Cops sub-level: its content key and catalog (bundle in the assets).
    pub scene_key: u32,
    pub catalog: Vec<(u32, u32)>,
    pub mode: Ghost,
    /// The game time, game-mode manager and participant manager endpoints
    /// the mode's root names (scene content key, serializer).
    pub manager: [(u32, usize); 3],
    pub illegal_activity: Ghost,
    pub roadblock_collision: Ghost,
    pub stats: Ghost,
    pub vfx: Ghost,
    pub busted: Ghost,
    /// The sequence manager the busted sequence's `SequenceRoot` names
    /// (scene content key, serializer): the Gameplay sub-level's one
    /// `StateSequenceManagerEntityData`, as the event intro sequences'
    /// (`events::intro::spawned`). Official: `(186, 2)` in MRO (every one of
    /// its SequenceRoots) and `(205, 2)` in outlaw-drag, the Gameplay
    /// SubLevel (content key 1286940107) selector 2.
    pub sequence_manager: (u32, usize),
    /// `gameplay/lockvehicleinputparticipantlogic`, which the busted state
    /// spawns on the mode (EBX `gameplay/cops/gamemodes/
    /// bustedgamemodestateprefab` #7 ParticipantLogicSpawner; official MRO
    /// row 30927 ghost 3091 and drag ep3 row 65648 ghost 5257: blueprint the
    /// mode, sub-ID 3, asset `(1, 3404, 65)`, one `Root` naming the busted
    /// racer). Registered in the Gameplay sub-level (bundle 1).
    pub lock: Ghost,
    /// The catalog of the lock's bundle (official binding entries
    /// `(3392, 29), (3399, 1), (3404, 76), (3424, 2)`).
    pub lock_catalog: Vec<(u32, u32)>,
}

/// Kinds and bus count of a non-mode blueprint (participant logic or
/// participant state sequence).
fn composition(nodes: &[Node], rules: &Rules) -> Result<(u16, Vec<(Site, Kind)>), Error> {
    let mut buses = 0u16;
    let mut out = Vec::new();
    for node in nodes {
        let kind = rules
            .classes
            .get(&node.object.class)
            .ok_or_else(|| bad(&format!("unsupported pursuit class {}", node.object.class)))?;
        if node.object.class.ends_with("Blueprint") {
            let flags = match node.object.fields.get("Flags") {
                Some(Value::UInt16(v)) => u32::from(*v),
                Some(v) => bits32(v)?,
                None => return Err(bad("pursuit bus flags")),
            };
            if flags & 1 != 0 {
                buses = buses
                    .checked_add(1)
                    .ok_or_else(|| bad("pursuit bus count"))?;
            }
        }
        if let Some(kind) = kind {
            out.push((node.site.clone(), *kind));
        }
    }
    if buses == 0 || out.is_empty() {
        return Err(bad("pursuit ghost root or bus count"));
    }
    Ok((buses, out))
}

impl AssetIndex {
    pub fn pursuit_ghosts(&mut self) -> Result<Ghosts, Error> {
        let rules = Rules::from_json(&self.identity.participant_logic.to_json())?;
        let sequences = self.identity.sequences.clone();
        let scene_rules = self.identity.scenes.clone();
        let startup = self.startup_entries(&scene_rules.level)?;
        let bundle = startup
            .iter()
            .position(|e| {
                e.kind == StartupKind::SubLevel && e.name.eq_ignore_ascii_case(COPS_SCENE)
            })
            .and_then(|i| u16::try_from(i + 1).ok())
            .ok_or_else(|| bad("cops sub-level is not loaded"))?;
        let catalog = self.catalog(COPS_SCENE)?;
        let asset = |index: &mut Self, name: &str| -> Result<Asset, Error> {
            let r = index.reference(COPS_SCENE, name)?;
            Ok(Asset {
                bundle,
                type_id: u16::try_from(r.class_id).map_err(|_| bad("pursuit class ID"))?,
                local_index: u16::try_from(r.local_index).map_err(|_| bad("pursuit ordinal"))?,
            })
        };
        let assets = [
            ESCAPE_GAME_MODE,
            ROADBLOCK_COLLISION,
            STATS,
            VFX,
            BUSTED_SEQUENCE,
        ]
        .map(|name| asset(self, name));
        let [
            mode_asset,
            roadblock_asset,
            stats_asset,
            vfx_asset,
            busted_asset,
        ] = assets;
        let illegal = self.participant_layout(COPS_SCENE, ILLEGAL_ACTIVITY, Owner::Scene)?;
        let illegal_activity = Ghost {
            asset: illegal.asset,
            bus_count: illegal.bus_count,
            kinds: illegal.fields.iter().map(|f| f.kind).collect(),
            channels: illegal
                .fields
                .iter()
                .enumerate()
                .filter_map(|(i, f)| match f.channel {
                    Some(crate::participant_logic::Channel::Scene {
                        content_key,
                        serializer,
                    }) => Some(Ok((
                        i,
                        Target::Scene {
                            content_key,
                            serializer,
                        },
                    ))),
                    Some(_) => Some(Err(bad("illegal activity channel owner"))),
                    None => None,
                })
                .collect::<Result<_, Error>>()?,
        };
        // The roadblock collision logic is a scene logic of the Cops
        // sub-level without channels (official: blueprint Cops, sub-ID 2).
        let roadblock = self.participant_layout(COPS_SCENE, ROADBLOCK_COLLISION, Owner::Scene)?;
        if roadblock.asset != roadblock_asset?
            || roadblock.fields.iter().any(|f| f.channel.is_some())
        {
            return Err(bad("roadblock collision layout"));
        }
        let roadblock_collision = Ghost {
            asset: roadblock.asset,
            bus_count: roadblock.bus_count,
            kinds: roadblock.fields.iter().map(|f| f.kind).collect(),
            channels: BTreeMap::new(),
        };
        let mut graph = Graph::new(&mut self.assets);
        let mut scenes = SceneLookup {
            roots: scene_roots(&mut graph, &scene_rules.level, &startup)?,
            rules: &scene_rules,
            endpoints: BTreeMap::new(),
            loaded: Default::default(),
        };
        // The launcher: the copslogic's PursuitManager in the Cops sub-level.
        let cops_nodes = graph.read(
            scenes
                .roots
                .get(COPS_SCENE)
                .ok_or_else(|| bad("cops scene missing"))?
                .clone(),
        )?;
        let mut launchers = Vec::new();
        for node in cops_nodes
            .iter()
            .filter(|n| n.object.class == "PursuitManagerEntityData")
        {
            if graph.target_field(&node.site, "GameMode")? == (ESCAPE_GAME_MODE.to_owned(), 0) {
                launchers.push(node.site.clone());
            }
        }
        let [launcher] = launchers.as_slice() else {
            return Err(bad(&format!(
                "{COPS_LOGIC}: missing or ambiguous pursuit manager ({})",
                launchers.len()
            )));
        };
        let mode_nodes = graph.read(Site::root(ESCAPE_GAME_MODE))?;
        let (mode_buses, mode_fields) = fields(&mode_nodes, &rules, "GameModeEntityData")?;
        let references: Vec<(Site, String)> = mode_fields
            .iter()
            .filter(|(_, class, kind)| {
                *kind == Kind::RpcReference && channel_class(class).is_some()
            })
            .map(|(site, class, _)| (site.clone(), class.clone()))
            .collect();
        let bound = bind(&mut graph, &references, &mode_fields[0].0, launcher, &rules)?;
        let mut mode_channels = BTreeMap::new();
        for ((site, _), target) in references.iter().zip(bound) {
            let field = mode_fields
                .iter()
                .position(|(s, _, _)| s == site)
                .ok_or_else(|| bad("mode channel field"))?;
            let (content_key, serializer) = scenes.endpoint(&mut graph, &target)?;
            mode_channels.insert(
                field,
                Target::Scene {
                    content_key,
                    serializer,
                },
            );
        }
        let manager_nodes = graph.read(
            scenes
                .roots
                .get(MANAGER_SCENE)
                .ok_or_else(|| bad("manager scene missing"))?
                .clone(),
        )?;
        let mut manager = [(0, 0); 3];
        for (slot, class) in MANAGER_CLASSES.iter().enumerate() {
            let found: Vec<_> = manager_nodes
                .iter()
                .filter(|n| n.object.class == *class)
                .collect();
            let [node] = found.as_slice() else {
                return Err(bad(&format!("manager scene {class}")));
            };
            manager[slot] = scenes.endpoint(&mut graph, &node.site)?;
        }
        let sequence_manager = {
            let found: Vec<_> = manager_nodes
                .iter()
                .filter(|n| n.object.class == "StateSequenceManagerEntityData")
                .collect();
            let [node] = found.as_slice() else {
                return Err(bad("manager scene StateSequenceManagerEntityData"));
            };
            scenes.endpoint(&mut graph, &node.site)?
        };
        // The mode's children: their linked channel references bind, in
        // declared order, to the channels their spawner in the mode links (a
        // participant-logic spawner naming the blueprint; the busted
        // sequence's is the mode's sequence-spawner state), matched by
        // channel asset; the bound channel is a mode field.
        let spawner_of = |graph: &mut Graph<_>, name: &str| -> Result<Site, Error> {
            let mut found = Vec::new();
            for node in &mode_nodes {
                let hit = match node.object.class.as_str() {
                    "ParticipantLogicSpawnerEntityData" => {
                        graph.target_field(&node.site, "ParticipantLogicBlueprint")?
                            == (name.to_owned(), 0)
                    }
                    "ParticipantSequenceSpawnerGameModeStateEntityData" => name == BUSTED_SEQUENCE,
                    _ => false,
                };
                if hit {
                    found.push(node.site.clone());
                }
            }
            match found.as_slice() {
                [one] => Ok(one.clone()),
                _ => Err(bad(&format!(
                    "{name}: missing or ambiguous spawner in the mode"
                ))),
            }
        };
        let child = |graph: &mut Graph<_>, name: &str, asset: Asset| -> Result<Ghost, Error> {
            let nodes = graph.read(Site::root(name))?;
            let (bus_count, fields) = if name == BUSTED_SEQUENCE {
                let (buses, fields) = crate::sequences::authored::shape(&nodes, &sequences)?;
                (
                    buses,
                    fields
                        .into_iter()
                        .map(|(site, _, kind)| (site, kind))
                        .collect(),
                )
            } else {
                composition(&nodes, &rules)?
            };
            let spawner = spawner_of(graph, name)?;
            let targets = graph.links(&spawner, rules.spawner_channels)?;
            let mut used = std::collections::BTreeSet::new();
            let mut channels = BTreeMap::new();
            for (index, (site, kind)) in fields.iter().enumerate() {
                if *kind != Kind::RpcReference {
                    continue;
                }
                if graph.object(site)?.class != "LinkedSchematicChannelReferenceEntityData" {
                    return Err(bad(&format!("{name}: channel reference class")));
                }
                let wanted = graph.target_field(site, "ChannelAsset")?;
                let mut chosen = None;
                for (n, target) in targets.iter().enumerate() {
                    if used.contains(&n)
                        || target.port != 0
                        || graph.object(&target.site)?.class != "LinkedSchematicChannelEntityData"
                        || graph.target_field(&target.site, "ChannelAsset")? != wanted
                    {
                        continue;
                    }
                    chosen = Some(n);
                    break;
                }
                let n =
                    chosen.ok_or_else(|| bad(&format!("{name}: unbound channel {wanted:?}")))?;
                used.insert(n);
                let field = mode_fields
                    .iter()
                    .position(|(s, _, _)| *s == targets[n].site)
                    .ok_or_else(|| bad(&format!("{name}: channel outside the mode")))?;
                channels.insert(index, Target::Mode { field });
            }
            Ok(Ghost {
                asset,
                bus_count,
                kinds: fields.into_iter().map(|(_, k)| k).collect(),
                channels,
            })
        };
        // The input lock: a Gameplay sub-level logic with no channels.
        let lock_nodes = graph.read(Site::root(LOCK))?;
        let (lock_buses, lock_fields) = composition(&lock_nodes, &rules)?;
        if lock_fields.iter().any(|(_, k)| *k == Kind::RpcReference) {
            return Err(bad("lock vehicle input layout"));
        }
        let stats = child(&mut graph, STATS, stats_asset?)?;
        let vfx = child(&mut graph, VFX, vfx_asset?)?;
        let busted = child(&mut graph, BUSTED_SEQUENCE, busted_asset?)?;
        let mode = Ghost {
            asset: mode_asset?,
            bus_count: mode_buses,
            kinds: mode_fields.iter().map(|(_, _, k)| *k).collect(),
            channels: mode_channels,
        };
        let lock_bundle = startup
            .iter()
            .position(|e| {
                e.kind == StartupKind::SubLevel && e.name.eq_ignore_ascii_case(MANAGER_SCENE)
            })
            .and_then(|i| u16::try_from(i + 1).ok())
            .ok_or_else(|| bad("gameplay sub-level is not loaded"))?;
        let lock_reference = self.reference(MANAGER_SCENE, LOCK)?;
        let lock = Ghost {
            asset: Asset {
                bundle: lock_bundle,
                type_id: u16::try_from(lock_reference.class_id)
                    .map_err(|_| bad("lock class ID"))?,
                local_index: u16::try_from(lock_reference.local_index)
                    .map_err(|_| bad("lock ordinal"))?,
            },
            bus_count: lock_buses,
            kinds: lock_fields.into_iter().map(|(_, k)| k).collect(),
            channels: BTreeMap::new(),
        };
        let lock_catalog = self.catalog(MANAGER_SCENE)?;
        for ghost in [
            &lock,
            &mode,
            &illegal_activity,
            &roadblock_collision,
            &stats,
            &vfx,
            &busted,
        ] {
            ghost.profile()?;
        }
        Ok(Ghosts {
            scene_key: crate::assets::scene_key(COPS_SCENE),
            catalog,
            mode,
            manager,
            illegal_activity,
            roadblock_collision,
            stats,
            vfx,
            busted,
            sequence_manager,
            lock,
            lock_catalog,
        })
    }
}
