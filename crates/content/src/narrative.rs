// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Narrative-location video missions (`gameplay/progression/fmvmission`
//! inside a mission chapter) and the narrative locations that play them
//! (`gameplay/progression/narrativelocation` in `levels/genesis01/
//! narrativelocations`), resolved from the installed composition.
//!
//! - A mission's `FMVSelector` binds, through the main progression's scene
//!   spawner, its video (`FMVReferer`) and the participant state machine's
//!   `FMVParticipantState` (layer4 `fmvlocationstatemachine`).
//! - Its `ParticipantEvent` channel (link -1041614646) ends at the
//!   `ParticipantEventRelay` of exactly one location instance; the location's
//!   trigger blueprint (`narrativelocationtriggerblueprint`, one spawner per
//!   location) ends at the same relay. That shared relay is the mission's
//!   location (installed: StyleFMV01 and OutlawFMV01 -> the Diner,
//!   StyleFMV02 -> the drift warehouse, Crew02FMV -> RiskyDevil).
//! - The trigger's two `StateSequenceSelector`s name the intro and outro
//!   sequences of the location and their states; the intro is the state the
//!   accept's `ParticipantLogicParticipantTransition` enters.
//! - The trigger's EventSyncs carry the client's accept, VideoSkipped and
//!   VideoFinished wire IDs (Flags & 0x1FFFFFF); its server `CompareBool`
//!   on the location's volume set fires the prompt rows.
//!
//! No values, live IDs or timing decisions are inferred here.
use crate::{
    Error,
    assets::AssetIndex,
    events::restart::Destination,
    graph::{
        Graph, Node, Site, Source, bad, bits32,
        scenes::{SceneLookup, scene_roots},
    },
    participant_logic::{Layout, links},
    prologue::movies::{self, bound, sequence_state},
    scoring::events::Identity,
    world::StartupKind,
};
use nfs_frostbite::ebx::Value;
use std::collections::{BTreeMap, BTreeSet};

const PROVIDER_LINK: u32 = (-1_232_400_965i32) as u32;
const STATE_LINK: u32 = 1_234_675_151;
const REFERER_LINK: u32 = 777_057_321;
const EVENT_CHANNEL: u32 = (-1_041_614_646i32) as u32;
const SEQUENCE_REFERER: u32 = (-621_692_900i32) as u32;
const SEQUENCE_PROVIDER: u32 = (-1_813_733_428i32) as u32;
const SEQUENCE_SELECT: u32 = 283_106_254;
const TRANSITION_TARGET: u32 = (-2_056_376_829i32) as u32;
const VOLUME_SET: u32 = 772_610_520;
/// `fmvmission` interface: the `Enabled` input field and the output events.
const MISSION_ENABLED: u32 = 287_753_698;
const MISSION_COMPLETE: u32 = 1_858_468_960;
const ON_SKIP_VIDEO: u32 = 1_416_179_540;
/// `RaceObjective.Complete` and a `SyncedBool`'s `Out`.
const OBJECTIVE_COMPLETE: u32 = 448_895_852;
const SYNCED_OUT: u32 = 193_453_899;
/// `CompareBool` outputs.
const ON_TRUE: u32 = 2_861_454_674;
const ON_FALSE: u32 = 4_213_085_657;
pub const TRIGGER: &str = "gameplay/progression/narrativelocationtriggerblueprint";
pub const LOCATIONS: &str = "levels/genesis01/narrativelocations";
const LOCATION: &str = "gameplay/progression/narrativelocation";
const MAX_LOCATIONS: usize = 16;
const MAX_MISSIONS: usize = 64;

/// A narrative location's map destination (official: the client names it
/// with the RPC selector of this serializer, one after the marker's: Spike
/// 562.486 s selector 7, MRO 655.619 s 11 and 1,821.291 s 15, Manu 365.912 s
/// 19).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Teleport {
    /// The location's `TeleportLocationEntityData`.
    pub location: (u32, usize),
    /// Its locators in authored order, with all parent transforms.
    pub points: Vec<Destination>,
}
// Finite by `Catalog::validate`.
impl Eq for Teleport {}

/// One narrative location instance and its trigger logic.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Location {
    /// The location prefab instance (layer reference) in its scene.
    pub instance: (String, usize),
    /// The trigger logic spawned per participant while the location is
    /// enabled, bound to this location's channel.
    pub trigger: Layout,
    /// The creation prefix sub-ID: the one-based embedded bus of the
    /// spawner (official: Diner 6, Manu Easy 36.295 s and E1026 973.196 s;
    /// pool hall 3, Spike; drift warehouse 4 and RiskyDevil 5, MRO).
    pub sub_id: u32,
    /// The location's `VolumeParticipantSetFilter` (the prompt's set).
    pub volume: (u32, usize),
    /// The location's `BoolPropertyClientNotification` (map marker enabled).
    pub notification: (u32, usize),
    /// The location's map destination; none when the instance has no
    /// teleport location.
    #[serde(default)]
    pub teleport: Option<Teleport>,
    pub intro: movies::Sequence,
    pub outro: movies::Sequence,
    /// The scripted spline goal the intro's `ScriptedSplineCommand` drives
    /// the participant along (official: the Diner's (21, 5371, 4), catalog
    /// [(5371, 6)], Manu ghosts 693 and 2269).
    pub spline: Option<crate::prologue::sequences::Spline>,
    /// Client EventSync wire IDs on the trigger root (entity 1).
    pub accept: u32,
    pub skipped: u32,
    pub finished: u32,
    /// The trigger's networked prompt rows as (bus, ordinal): volume entered
    /// (prompt Send + debug) and left (Cancel + debug).
    pub prompt: Vec<(u32, u32)>,
    pub cancel: Vec<(u32, u32)>,
}

/// One `fmvmission` instance of a mission chapter.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Mission {
    /// The mission chapter asset.
    pub chapter: String,
    /// The objective its `MissionComplete` completes.
    pub objective: u64,
    /// The `VideoRefererAsset` it plays.
    pub blueprint: String,
    pub video: nfs_world::fmv::Video,
    /// `FMVParticipantState` in the participant state machine.
    pub state: (u32, usize),
    /// The `SyncedBool` feeding its `Enabled` input.
    pub enabled: Identity,
    /// Index into [`Catalog::locations`].
    pub location: usize,
    /// Networked rows of its `OnSkipVideo` on the main progression root.
    pub skip_rows: Vec<(u32, u32)>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Catalog {
    pub locations: Vec<Location>,
    pub missions: Vec<Mission>,
    /// The other installed map destinations beside event starts and story
    /// places: the teleport locations of the spawn-points scene (official:
    /// E1285 3,844.562 s r198006 names SpawnPoints selector 2).
    #[serde(default)]
    pub spawn_points: Vec<Teleport>,
}
impl Teleport {
    fn valid(&self) -> bool {
        self.location.0 != 0
            && self.location.1 <= 511
            && !self.points.is_empty()
            && self.points.len() <= crate::events::restart::MAX_LOCATIONS
            && self.points.iter().all(|p| {
                p.position
                    .iter()
                    .chain(p.basis.iter().flatten())
                    .all(|n| n.is_finite())
                    && nfs_world::replication::vehicle::Quaternion25::from_basis(p.basis).is_ok()
            })
    }
}
impl Catalog {
    pub fn mission(&self, objective: u64) -> Option<&Mission> {
        self.missions.iter().find(|m| m.objective == objective)
    }
    pub fn validate(&self) -> Result<(), Error> {
        if self.locations.len() > MAX_LOCATIONS || self.missions.len() > MAX_MISSIONS {
            return Err(bad("narrative catalog bound"));
        }
        let mut objectives = BTreeSet::new();
        for mission in &self.missions {
            mission
                .video
                .validate()
                .map_err(|_| bad("narrative video range"))?;
            if mission.location >= self.locations.len()
                || mission.objective == 0
                || !objectives.insert(mission.objective)
            {
                return Err(bad("narrative mission identity"));
            }
        }
        if self.spawn_points.len() > MAX_LOCATIONS || self.spawn_points.iter().any(|t| !t.valid()) {
            return Err(bad("spawn point destination"));
        }
        let mut ids = BTreeSet::new();
        for location in &self.locations {
            if location.intro.state == location.outro.state
                || [location.accept, location.skipped, location.finished]
                    .iter()
                    .any(|&id| id == 0 || id > 0x1ff_ffff || !ids.insert((id, location.volume)))
                || location.prompt.is_empty()
                || location.cancel.is_empty()
            {
                return Err(bad("narrative location shape"));
            }
            if location.teleport.as_ref().is_some_and(|t| !t.valid()) {
                return Err(bad("narrative location destination"));
            }
        }
        Ok(())
    }
}

fn root_aliases<S: Source>(
    graph: &mut Graph<S>,
    branch: &[Node],
    spawner: &Site,
    root_channels: u32,
    spawner_channels: u32,
) -> Result<BTreeMap<Site, Site>, Error> {
    let roots: Vec<_> = branch
        .iter()
        .filter(|n| n.object.class == "ParticipantLogicEntityData")
        .collect();
    let [root] = roots.as_slice() else {
        return Err(bad("narrative participant root"));
    };
    let refs = graph.links(&root.site, root_channels)?;
    let targets = graph.links(spawner, spawner_channels)?;
    crate::participant_logic::bind(graph, branch, refs, targets)
}

fn spawners<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    blueprint: &str,
) -> Result<Vec<Site>, Error> {
    let mut out = Vec::new();
    for n in nodes
        .iter()
        .filter(|n| n.object.class == "ParticipantLogicSpawnerEntityData")
    {
        if graph.target_field(&n.site, "ParticipantLogicBlueprint")? == (blueprint.to_owned(), 0) {
            out.push(n.site.clone());
        }
    }
    Ok(out)
}

/// The single resolved end of `site`'s `port` through `aliases`.
fn one_link<S: Source>(
    graph: &mut Graph<S>,
    site: &Site,
    port: u32,
    aliases: &BTreeMap<Site, Site>,
    class: &str,
) -> Result<Site, Error> {
    let ends = links(graph, site, port, aliases, &mut BTreeSet::new())?;
    let [end] = ends.as_slice() else {
        return Err(bad("narrative link cardinality"));
    };
    if graph.object(&end.site)?.class != class {
        return Err(bad(&format!("narrative link expected {class}")));
    }
    Ok(end.site.clone())
}

/// The location prefab instance a site of it belongs to (its last frame).
fn instance(site: &Site) -> Result<(String, usize), Error> {
    site.parents
        .last()
        .map(|f| f.reference.clone())
        .ok_or_else(|| bad("narrative location instance"))
}

fn server(object: &nfs_frostbite::ebx::Object) -> bool {
    matches!(object.fields.get("Realm"),
        Some(Value::Enum { name: Some(n), .. }) if n == "Realm_Server")
}

/// The trigger blueprint's EventSync wire IDs, keyed by role: accept (its Out
/// selects the sequences), skipped and finished (their Out opens the gate in
/// front of the `ParticipantEvent` input of that name).
fn sync_ids(
    nodes: &[Node],
    branch: &crate::scoring::events::Composition,
) -> Result<[u32; 3], Error> {
    let video_skipped = nfs_frostbite::name_hash(b"VideoSkipped");
    let video_finished = nfs_frostbite::name_hash(b"VideoFinished");
    let class = |node: usize| branch.nodes[node].class.as_str();
    let targets = |node: usize| {
        branch
            .connections
            .iter()
            .filter(move |c| usize::from(c.source.node) == node)
            .map(|c| (usize::from(c.target.node), c.target.event))
    };
    let mut found = [None; 3];
    for (index, node) in branch.nodes.iter().enumerate() {
        if node.class != "EventSyncEntityData" {
            continue;
        }
        let site = nodes
            .iter()
            .find(|n| Identity::from(&n.site) == node.identity)
            .ok_or_else(|| bad("narrative sync occurrence"))?;
        let id = bits32(
            site.object
                .fields
                .get("Flags")
                .ok_or_else(|| bad("narrative sync flags"))?,
        )? & 0x1ff_ffff;
        let role = if targets(index)
            .any(|(t, e)| class(t) == "StateSequenceSelectorEntityData" && e == SEQUENCE_SELECT)
        {
            0
        } else {
            let gated: Vec<u32> = targets(index)
                .filter(|&(t, _)| class(t) == "EventGateEntityData")
                .flat_map(|(gate, _)| targets(gate).collect::<Vec<_>>())
                .filter(|&(t, _)| class(t) == "ParticipantEventEntityData")
                .map(|(_, e)| e)
                .collect();
            match gated.as_slice() {
                [e] if *e == video_skipped => 1,
                [e] if *e == video_finished => 2,
                _ => return Err(bad("narrative sync role")),
            }
        };
        if found[role].replace(id).is_some() {
            return Err(bad("narrative sync duplicate role"));
        }
    }
    match found {
        [Some(a), Some(s), Some(f)] => Ok([a, s, f]),
        _ => Err(bad("narrative sync missing")),
    }
}

impl AssetIndex {
    /// Every installed narrative location and every main-progression video
    /// mission played at one of them.
    pub fn narrative_catalog(&mut self) -> Result<Catalog, Error> {
        let progression = self.identity.progression.clone();
        let rules = self.identity.scenes.clone();
        let startup = self.startup_entries(&rules.level)?;
        let root_channels = progression.ports["root_channels"];
        let spawner_channels = progression.ports["spawner_channels"];
        let stable_port = progression.ports["stable_id"];
        let videos = self.registered_objects(&progression.scene, "VideoRefererAsset")?;
        let bundle = startup
            .iter()
            .position(|e| e.name.eq_ignore_ascii_case(&progression.scene))
            .and_then(|i| u16::try_from(i + 1).ok())
            .ok_or_else(|| bad("narrative video bundle"))?;
        let layouts = self.scene_spawned_layouts(LOCATIONS, TRIGGER)?;
        let trigger_events = self.network_events(TRIGGER)?;
        let main_events = self.network_events(&progression.main)?;
        let trigger_composition =
            crate::scoring::events::read_at(&mut self.assets, Site::root(TRIGGER))?;
        let mut graph = Graph::new(&mut self.assets);
        let mut scenes = SceneLookup {
            roots: scene_roots(&mut graph, &rules.level, &startup)?,
            rules: &rules,
            endpoints: BTreeMap::new(),
            loaded: BTreeSet::new(),
        };
        // Locations: one trigger spawner each.
        let scene = scenes
            .roots
            .get(LOCATIONS)
            .ok_or_else(|| bad("narrative location scene"))?
            .clone();
        let scene_nodes = graph.read(scene)?;
        let trigger = graph.read(Site::root(TRIGGER))?;
        let accept_ids = sync_ids(&trigger, &trigger_composition)?;
        let compare = {
            let found: Vec<_> = trigger
                .iter()
                .filter(|n| n.object.class == "CompareBoolEntityData" && server(&n.object))
                .collect();
            let [compare] = found.as_slice() else {
                return Err(bad("narrative trigger compare"));
            };
            compare.site.key.clone()
        };
        let rows = |port| -> Vec<(u32, u32)> {
            trigger_events
                .iter()
                .filter(|e| {
                    e.source.asset.eq_ignore_ascii_case(&compare.0)
                        && e.source.index == compare.1
                        && e.source.port == port
                })
                .map(|e| (e.bus, e.ordinal))
                .collect()
        };
        let (prompt, cancel) = (rows(ON_TRUE), rows(ON_FALSE));
        let mut catalog = Catalog::default();
        let mut relays = Vec::new();
        for spawner in spawners(&mut graph, &scene_nodes, TRIGGER)? {
            let place = instance(&spawner)?;
            let aliases = root_aliases(
                &mut graph,
                &trigger,
                &spawner,
                root_channels,
                spawner_channels,
            )?;
            let mut sequences = Vec::new();
            let mut transition = None;
            let mut relay = None;
            let mut volume = None;
            for node in &trigger {
                match node.object.class.as_str() {
                    "StateSequenceSelectorEntityData" => {
                        let referer = bound(
                            &mut graph,
                            &node.site,
                            SEQUENCE_REFERER,
                            &aliases,
                            "StateSequenceRefererEntityData",
                        )?;
                        let sequence = graph.target_field(&referer, "Sequence")?;
                        let provider = bound(
                            &mut graph,
                            &node.site,
                            SEQUENCE_PROVIDER,
                            &aliases,
                            "StateSequenceProviderEntityData",
                        )?;
                        let state = sequence_state(&mut graph, &provider)?;
                        sequences.push((sequence.0, referer, state));
                    }
                    "ParticipantLogicParticipantTransitionEntityData" => {
                        let target = one_link(
                            &mut graph,
                            &node.site,
                            TRANSITION_TARGET,
                            &aliases,
                            "StateSequenceParticipantStateEntityData",
                        )?;
                        if transition.replace(target).is_some() {
                            return Err(bad("narrative trigger transition"));
                        }
                    }
                    "ParticipantEventEntityData" => {
                        let site = one_link(
                            &mut graph,
                            &node.site,
                            EVENT_CHANNEL,
                            &aliases,
                            "ParticipantEventRelayEntityData",
                        )?;
                        if relay.replace(site).is_some() {
                            return Err(bad("narrative trigger relay"));
                        }
                    }
                    "ParticipantSetAccessorEntityData" => {
                        let site = one_link(
                            &mut graph,
                            &node.site,
                            VOLUME_SET,
                            &aliases,
                            "VolumeParticipantSetFilterEntityData",
                        )?;
                        if volume.replace(site).is_some() {
                            return Err(bad("narrative trigger volume set"));
                        }
                    }
                    _ => {}
                }
            }
            let (Some(transition), Some(relay), Some(volume)) = (transition, relay, volume) else {
                return Err(bad("narrative trigger wiring"));
            };
            let [a, b]: [(String, Site, Site); 2] = sequences
                .try_into()
                .map_err(|_| bad("narrative intro/outro count"))?;
            // The accept's transition enters the intro state.
            let (intro, outro) = match (a.2 == transition, b.2 == transition) {
                (true, false) => (a, b),
                (false, true) => (b, a),
                _ => return Err(bad("narrative intro state")),
            };
            for site in [&relay, &volume] {
                if instance(site)? != place {
                    return Err(bad("narrative trigger crosses its location"));
                }
            }
            // The location's map-marker notification: its one
            // BoolPropertyClientNotification serializer.
            let notifications: Vec<&Node> = scene_nodes
                .iter()
                .filter(|n| {
                    n.object.class == "BoolPropertyClientNotificationEntityData"
                        && n.site.key.0 == LOCATION
                        && instance(&n.site).ok().as_ref() == Some(&place)
                })
                .collect();
            let [notification] = notifications.as_slice() else {
                return Err(bad("narrative location notification"));
            };
            // The location's map destination: its one teleport location and
            // the locators it links.
            let teleports: Vec<&Node> = scene_nodes
                .iter()
                .filter(|n| {
                    n.object.class == "TeleportLocationEntityData"
                        && n.site.key.0 == LOCATION
                        && instance(&n.site).ok().as_ref() == Some(&place)
                })
                .collect();
            let teleport = match teleports.as_slice() {
                [] => None,
                [teleport] => Some(teleport.site.clone()),
                _ => return Err(bad("narrative location teleport")),
            };
            let identity = Identity::from(&spawner);
            let layout = layouts
                .iter()
                .find(|(i, _)| *i == identity)
                .map(|(_, l)| l.clone())
                .ok_or_else(|| bad("narrative trigger layout"))?;
            let mut sequence = |s: (String, Site, Site)| -> Result<movies::Sequence, Error> {
                Ok(movies::Sequence {
                    blueprint: s.0,
                    reference: Identity::from(&s.1),
                    state: scenes.endpoint(&mut graph, &s.2)?,
                })
            };
            let intro = sequence(intro)?;
            let outro = sequence(outro)?;
            let sub_id = scenes.embedded_bus(&mut graph, &spawner)?;
            let teleport = match teleport {
                Some(site) => Some(Teleport {
                    points: crate::events::restart::locators(&mut graph, &site)?,
                    location: scenes.endpoint(&mut graph, &site)?,
                }),
                None => None,
            };
            catalog.locations.push(Location {
                instance: place,
                trigger: layout,
                sub_id,
                volume: scenes.endpoint(&mut graph, &volume)?,
                notification: scenes.endpoint(&mut graph, &notification.site)?,
                teleport,
                intro,
                outro,
                spline: None,
                accept: accept_ids[0],
                skipped: accept_ids[1],
                finished: accept_ids[2],
                prompt: prompt.clone(),
                cancel: cancel.clone(),
            });
            relays.push(relay);
        }
        // The spawn-points scene's teleport locations that link locators. One
        // this reader cannot resolve is no destination.
        let spawn_points = rules
            .level
            .rsplit_once('/')
            .map(|(directory, _)| format!("{directory}/spawnpoints").to_lowercase())
            .and_then(|name| scenes.roots.get(&name).cloned());
        if let Some(root) = spawn_points {
            for node in graph.read(root)? {
                if node.object.class != "TeleportLocationEntityData"
                    || graph.links(&node.site, 1_361_382_029)?.is_empty()
                {
                    continue;
                }
                match crate::events::restart::locators(&mut graph, &node.site) {
                    Ok(points) => catalog.spawn_points.push(Teleport {
                        points,
                        location: scenes.endpoint(&mut graph, &node.site)?,
                    }),
                    Err(Error::Content(_)) => {}
                    Err(error) => return Err(error),
                }
            }
        }
        // Missions: every FMVSelector of the main progression.
        let branch = graph.read(Site::root(&progression.main))?;
        let progression_scene = scenes
            .roots
            .get(&progression.scene.to_lowercase())
            .ok_or_else(|| bad("narrative progression scene"))?
            .clone();
        let progression_nodes = graph.read(progression_scene)?;
        let found = spawners(&mut graph, &progression_nodes, &progression.main)?;
        let [main_spawner] = found.as_slice() else {
            return Err(bad("narrative progression spawner"));
        };
        let aliases = root_aliases(
            &mut graph,
            &branch,
            main_spawner,
            root_channels,
            spawner_channels,
        )?;
        for selector in branch
            .iter()
            .filter(|n| n.object.class == "FMVSelectorEntityData")
        {
            let selector = &selector.site;
            // fmvmission (the selector's prefab) inside its chapter.
            let [.., _, mission_frame] = selector.parents.as_slice() else {
                return Err(bad("narrative mission nesting"));
            };
            // The mission reference lives in its chapter's bus.
            let chapter = mission_frame.bus.0.clone();
            let mission = Site {
                key: mission_frame.reference.clone(),
                bus: mission_frame.bus.clone(),
                parents: selector.parents[..selector.parents.len() - 1].to_vec(),
            };
            let referer = bound(
                &mut graph,
                selector,
                REFERER_LINK,
                &aliases,
                "FMVRefererEntityData",
            )?;
            let video = graph.target_field(&referer, "VideoAsset")?;
            if graph.source.object(&video)?.class != "VideoRefererAsset" {
                return Err(bad("narrative video class"));
            }
            let state = bound(
                &mut graph,
                selector,
                STATE_LINK,
                &aliases,
                "FMVParticipantStateEntityData",
            )?;
            bound(
                &mut graph,
                selector,
                PROVIDER_LINK,
                &aliases,
                "ParticipantLogicParticipantProviderEntityData",
            )?;
            // The mission's ParticipantEvent and the relay its channel reaches.
            let events: Vec<&Node> = branch
                .iter()
                .filter(|n| {
                    n.object.class == "ParticipantEventEntityData"
                        && n.site.parents == selector.parents
                })
                .collect();
            let [event] = events.as_slice() else {
                return Err(bad("narrative mission event"));
            };
            let relay = bound(
                &mut graph,
                &event.site,
                EVENT_CHANNEL,
                &aliases,
                "ParticipantEventRelayEntityData",
            )?;
            let location = relays
                .iter()
                .position(|r| *r == relay)
                .ok_or_else(|| bad("narrative mission location"))?;
            // Enabled: the chapter SyncedBool feeding the mission reference.
            let source = graph.input(&mission, MISSION_ENABLED)?;
            if source.port != SYNCED_OUT
                || graph.object(&source.site)?.class != "SyncedBoolEntityData"
            {
                return Err(bad("narrative mission Enabled source"));
            }
            // The one chapter objective its MissionComplete completes.
            let mut completed = Vec::new();
            for node in branch.iter().filter(|n| {
                n.object.class == "RaceObjectiveEntityData" && n.site.parents == mission.parents
            }) {
                if graph
                    .event_sources(&node.site, OBJECTIVE_COMPLETE)?
                    .iter()
                    .any(|(source, event)| {
                        *event == MISSION_COMPLETE
                            && source.key == mission.key
                            && source.parents == mission.parents
                    })
                {
                    completed.push(node.site.clone());
                }
            }
            let [objective] = completed.as_slice() else {
                return Err(bad("narrative mission completes no single objective"));
            };
            let stable = {
                let ends = graph.links(objective, stable_port)?;
                let [end] = ends.as_slice() else {
                    return Err(bad("narrative objective identity link"));
                };
                if end.port != 0 || graph.object(&end.site)?.class != "StableUniqueIdEntityData" {
                    return Err(bad("narrative objective identity"));
                }
                end.site.clone()
            };
            let objective = match graph.object(&stable)?.fields.get("StableUniqueId64") {
                Some(Value::UInt64(n)) if *n != 0 => *n,
                Some(Value::Int64(n)) if *n != 0 => *n as u64,
                _ => return Err(bad("narrative objective ID")),
            };
            let video_index = videos
                .iter()
                .position(|k| *k == video)
                .ok_or_else(|| bad("narrative video not registered"))?;
            let skip_rows = main_events
                .iter()
                .filter(|e| {
                    e.source.asset.eq_ignore_ascii_case(&mission.key.0)
                        && e.source.index == mission.key.1
                        && e.source.port == ON_SKIP_VIDEO
                })
                .map(|e| (e.bus, e.ordinal))
                .collect();
            catalog.missions.push(Mission {
                chapter,
                objective,
                blueprint: video.0,
                video: nfs_world::fmv::Video {
                    bundle,
                    index: u16::try_from(video_index).map_err(|_| bad("narrative video index"))?,
                    count: u16::try_from(videos.len()).map_err(|_| bad("narrative video count"))?,
                },
                state: scenes.endpoint(&mut graph, &state)?,
                enabled: Identity::from(&source.site),
                location,
                skip_rows,
            });
        }
        // The intro spline of every location a mission plays at (the
        // location without one, `narrativeintrosequence`, is no
        // ParticipantStateSequence and starts no movie here).
        let hosting: BTreeSet<usize> = catalog.missions.iter().map(|m| m.location).collect();
        for (i, location) in catalog.locations.iter_mut().enumerate() {
            if hosting.contains(&i) {
                location.spline = crate::prologue::sequences::referenced_spline(
                    self,
                    &location.intro.blueprint,
                    &location.intro.reference,
                )?;
            }
        }
        catalog.validate()?;
        Ok(catalog)
    }

    /// The layout of `blueprint` for each of its spawners in `scene`, keyed
    /// by the spawner's identity. [`Self::participant_layout`] refuses a
    /// blueprint spawned more than once; each location binds its own channel.
    pub(crate) fn scene_spawned_layouts(
        &mut self,
        scene: &str,
        blueprint: &str,
    ) -> Result<Vec<(Identity, Layout)>, Error> {
        use crate::participant_logic::{Channel, Field, Owner, Rules, bind, shape};
        let rules = Rules::from_json(&self.identity.participant_logic.to_json())?;
        let scene_rules = self.identity.scenes.clone();
        let startup = self.startup_entries(&scene_rules.level)?;
        let bundle = startup
            .iter()
            .position(|e| e.kind == StartupKind::SubLevel && e.name.eq_ignore_ascii_case(scene))
            .and_then(|i| u16::try_from(i + 1).ok())
            .ok_or_else(|| bad("participant bundle is not loaded"))?;
        let reference = self.reference(scene, blueprint)?;
        let asset = nfs_world::replication::entity::creation::Asset {
            bundle,
            type_id: u16::try_from(reference.class_id).map_err(|_| bad("participant class ID"))?,
            local_index: u16::try_from(reference.local_index)
                .map_err(|_| bad("participant asset ordinal"))?,
        };
        let catalog = self.catalog(scene)?;
        let mut graph = Graph::new(&mut self.assets);
        let nodes = graph.read(Site::root(blueprint))?;
        let (bus_count, fields) = shape(&nodes, &rules)?;
        let mut scenes = SceneLookup {
            roots: scene_roots(&mut graph, &scene_rules.level, &startup)?,
            rules: &scene_rules,
            endpoints: BTreeMap::new(),
            loaded: BTreeSet::new(),
        };
        let root = scenes
            .roots
            .get(scene)
            .ok_or_else(|| bad("participant scene missing"))?
            .clone();
        let scene_nodes = graph.read(root)?;
        let mut out = Vec::new();
        for spawner in scene_nodes
            .iter()
            .filter(|n| rules.spawners.contains(&n.object.class))
        {
            if graph.target_field(&spawner.site, "ParticipantLogicBlueprint")?
                != (blueprint.to_owned(), 0)
            {
                continue;
            }
            let references = graph.links(&fields[0].0, rules.root_channels)?;
            let targets = graph.links(&spawner.site, rules.spawner_channels)?;
            let mut bindings = BTreeMap::new();
            for (source, target) in bind(&mut graph, &nodes, references, targets)? {
                let (content_key, serializer) = scenes.endpoint(&mut graph, &target)?;
                bindings.insert(
                    source,
                    Channel::Scene {
                        content_key,
                        serializer,
                    },
                );
            }
            let layout = Layout {
                asset,
                catalog: catalog.clone(),
                scene_content_key: crate::assets::scene_key(scene),
                owner: Owner::Scene,
                bus_count,
                fields: fields
                    .iter()
                    .map(|(site, kind)| {
                        let channel = bindings.get(site).cloned();
                        if (*kind == nfs_world::replication::entity::Kind::RpcReference)
                            != channel.is_some()
                        {
                            return Err(bad("participant channel layout"));
                        }
                        Ok(Field {
                            kind: *kind,
                            channel,
                        })
                    })
                    .collect::<Result<_, Error>>()?,
            };
            layout.profile()?;
            out.push((Identity::from(&spawner.site), layout));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests;
