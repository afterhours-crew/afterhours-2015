// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Installed composition of one event: its start area in a scene, the start area's
//! game-mode launcher, the launched game mode's serializers and channel bindings, the
//! participant logics spawned by the start area or the game mode, and the game mode's
//! sequences. Every channel is bound through the spawner that creates the entity, as
//! the client binds it; a channel asset matching elsewhere is never used.
//! Lifecycle, values, timing and live object identities belong to the caller.
use crate::{
    Error,
    assets::AssetIndex,
    graph::{
        scenes::{SceneLookup, embedded_bus, scene_roots},
        *,
    },
    participant_logic::{Rules, shape},
    scan::Assets,
    scoring::participant_properties::{Property, mirrored},
    world::StartupKind,
};
use nfs_frostbite::ebx::{Object, Value};
use nfs_world::replication::entity::{Kind, Profile, creation::Asset};
use std::collections::{BTreeMap, BTreeSet};

pub mod activities;
pub mod ai;
pub mod awards;
pub mod bounds;
pub mod discovery;
pub mod drag;
pub mod instance_mode;
pub mod intro;
mod invitations;
pub mod lifecycle;
mod pacing;
pub mod recommendations;
mod recovery;
mod request;
pub mod restart;
mod rewards;
mod route;
mod sequence;
pub(crate) mod spatial;
mod speed_walls;
mod standings;
pub(crate) mod values;
use values::{Evaluator, Number, name};

pub const MAX_CHECKPOINTS: usize = 255;
const LAUNCHER: &str = "SimpleGameModeLauncherEntityData";
const DETAILS: &str = "EventDetailsEntityData";
const DETAILS_CHANNEL: &str = "EventDetailsChannelEntityData";
const WAYPOINTS_CHANNEL: &str = "WaypointListChannelEntityData";
const CHECKPOINT: &str = "VolumeWaypointEntityData";
const START_VOLUME: &str = "VolumeParticipantSetFilterEntityData";
const NOTIFICATION: &str = "SetClientNotificationEntityData";
const BOOL_NOTIFICATION: &str = "BoolPropertyClientNotificationEntityData";
const DNF_TRANSITION: &str = "DNFGameModeStateTransitionEntityData";
const GOTO_COMMAND: &str = "GotoWaypointCommandEntityData";
const GOTO_PRECISION: &str = "GotoWaypointCommandPrecisionEntityData";
const LOCATOR: &str = "LocatorEntityData";
const SPEED_LIMIT: &str = "SpeedLimitCommandEntityData";
/// Link field of a start-area prefab instance naming its external participant set
/// (E996: start areas of one event's variants link the same set; name unrecovered).
const EXTERNAL_SET: u32 = 2_017_017_944;
const MANAGER_CLASSES: [&str; 3] = [
    "GameTimeEntityData",
    "GameModeManagerEntityData",
    "ParticipantManagerEntityData",
];

/// Where a channel reference points: a scene serializer or a serializer of the
/// event's game mode.
#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum Binding {
    Scene {
        content_key: u32,
        serializer: usize,
    },
    GameMode {
        serializer: usize,
    },
    /// Channel owned by the participant logic that launched this mode.
    Participant {
        serializer: usize,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Field {
    pub kind: Kind,
    pub class: String,
    /// The composition asset that declares the serializer, and its object index there.
    pub asset: String,
    pub object: usize,
    pub binding: Option<Binding>,
    /// The integer participant property a synchronized integer mirrors (its
    /// input is an accessor's `OutputValue`; #138).
    pub mirrors: Option<Property>,
}

/// A blueprint instance with its creation asset and serializer layout.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Layout {
    pub blueprint: String,
    pub asset: Asset,
    pub catalog: Vec<(u32, u32)>,
    pub bus_count: u16,
    /// One-based embedded bus of the spawner in its owner (the creation sub-ID).
    pub sub_id: u32,
    /// Which spawner of this blueprint, in its owner's composition order.
    pub occurrence: usize,
    pub fields: Vec<Field>,
}
impl Layout {
    pub fn profile(&self) -> Result<Profile, Error> {
        Profile::new(&self.fields.iter().map(|f| f.kind).collect::<Vec<_>>())
            .map_err(|_| bad("event serializer profile"))
    }
    /// The serializer index of the first field of `class`, or of the only one.
    pub fn unique(&self, class: &str) -> Result<usize, Error> {
        let mut found = self
            .fields
            .iter()
            .enumerate()
            .filter(|(_, f)| f.class == class);
        let (index, _) = found
            .next()
            .ok_or_else(|| bad(&format!("event layout has no {class}")))?;
        if found.next().is_some() {
            return Err(bad(&format!("event layout has several {class}")));
        }
        Ok(index)
    }
}

/// The game mode: its layout (owned by the Gameplay game-mode manager), the root's
/// three Gameplay endpoints (game time, game-mode manager, participant manager), and
/// the start area's checkpoint route.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GameMode {
    pub lifecycle: lifecycle::Lifecycle,
    pub recovery: Option<nfs_world::crash::route::Config>,
    pub layout: Layout,
    pub root_bindings: [(u32, usize); 3],
    pub checkpoints: Vec<(u32, usize)>,
    /// AI destination locators in checkpoint order, including an explicitly
    /// linked continuation past the finish. These differ from volume centers.
    pub points: Vec<[f32; 3]>,
    /// Ordinary waypoint locators used to measure progress, without continuation.
    pub checkpoint_points: Vec<[f32; 3]>,
    /// Authored waypoint-channel driving command; None when this mode has none.
    pub drift: Option<bool>,
    pub pacing: Option<nfs_world::race_pacing::Config>,
    /// Authored repeating cache-load delay for the ongoing race position.
    /// Score- and time-based modes without that collector have no such timer.
    pub standings_interval: Option<f32>,
    pub laps: u8,
    /// A timed mode's event duration in seconds: the `EventTime` input of the
    /// mode's state prefab, published by the event scene through a channel
    /// (installed drift contests: 120). None for untimed modes.
    #[serde(default)]
    pub event_time: Option<f32>,
    /// A time trial's target in seconds: the `TargetTime` input of the mode's
    /// state prefab, from the event scene through `gameplay/timetrialtargets`.
    #[serde(default)]
    pub target_time: Option<f32>,
    /// A drift trial's target score: the scene value the mode publishes as the
    /// participant's `TargetDriftScore` (through `driftscoretargets`;
    /// installed drift trial 023_nar: 15000, official result field 8).
    #[serde(default)]
    pub target_score: Option<f32>,
    /// Scene curves and sets the mode's score channels link to.
    #[serde(default)]
    pub score_links: ScoreLinks,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Sequence {
    pub layout: Layout,
    /// The sequence manager endpoint in the manager scene.
    pub manager: (u32, usize),
    /// The game-mode state that spawns it, when it has channels to bind.
    pub spawner: Option<usize>,
    /// The AI goal of a go-to-waypoint sequence (a race intro).
    pub goto: Option<Goto>,
    /// Authored post-race AI commands and the sequence's server timeout.
    pub wander: Option<Wander>,
    /// The scripted inputs of a cinematic intro and when they switch.
    #[serde(default)]
    pub scripted: Option<Scripted>,
}

/// One ScriptedInputCommand's controls.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Controls {
    pub throttle: f32,
    pub steering: f32,
    pub brake: f32,
    pub handbrake: f32,
    pub use_nos: bool,
}

/// A cinematic intro's scripted inputs: the controls of the state its
/// participants enter at the start and that state's object, and the
/// timeline switch to a second state when the intro has one (installed
/// `driftintrosequence`: objects 95 and 96, handbrake 1 then 0 at 6000 ms;
/// `dragraceintrosequence`: object 90 only, handbrake 1, no switch).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Scripted {
    pub first: Controls,
    pub first_state: (String, usize),
    pub switch: Option<Switch>,
}

/// The one timeline event that moves a scripted intro's participants to its
/// second state: that state's controls, the event's time after the start
/// and the state's object.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Switch {
    pub controls: Controls,
    pub at_ms: u32,
    pub state: (String, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Wander {
    pub urgent: bool,
    pub prefer_straight: bool,
    pub speed_limit: f32,
    pub timeout: f32,
}

/// A go-to-waypoint sequence's AI goal (E997): the location and the speed-limit
/// command linked from the scene channel bound to the sequence, and the reach
/// radius of the sequence's own precision setting (official intro goal: the
/// `Sprint_Race_007` locator, radius 150 and limit 22.35).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Goto {
    pub point: [f32; 3],
    pub radius: f32,
    pub speed_limit: f32,
}

/// The first-place rewards the start area presents (its `CashReward` and
/// `RepReward` inputs), evaluated from installed defaults at creation. Server
/// time-limited bonuses are separate outputs and are not included.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Rewards {
    pub cash: i32,
    pub rep: i32,
}

/// One event's composition. Logic and sequence names are the caller's selection.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Event {
    /// Snapshot-independent threshold and weight values from this event's
    /// bound award channels, resolved through its own spawner.
    #[serde(with = "crate::prepared_cache::ordered_map")]
    pub award_values: BTreeMap<Property, nfs_world::scoring::value::Value>,
    pub ai: ai::Roster,
    pub invitations: Invitations,
    pub restart: Option<Vec<restart::Destination>>,
    pub scene: String,
    pub scene_content_key: u32,
    pub game_mode_id: String,
    /// Categories of this exact start area's authored event details.
    pub categories: BTreeSet<u32>,
    pub launcher: usize,
    pub start_volume: usize,
    pub rewards: Rewards,
    /// First, second, third and other payouts. The last finisher also selects
    /// "other", using the race's maximum participant count.
    pub placement_rewards: Option<[Rewards; 4]>,
    /// A trial's cash for an attempt that misses its target (content: the
    /// result analysis pays the cash channel's failed amount).
    #[serde(default)]
    pub failed_cash: Option<i32>,
    /// A trial's event REP for an attempt that misses its target: the
    /// `eventreprewards` "other" output of the event's REP reward prefab,
    /// which the result score logic selects with `Position` 0 (content,
    /// E1288 O5). None for the other families.
    #[serde(default)]
    pub failed_rep: Option<i32>,
    pub game_mode: GameMode,
    pub start_logics: Vec<Layout>,
    pub game_mode_logics: Vec<Layout>,
    pub sequences: Vec<Sequence>,
    /// Logics spawned in other startup scenes, in request order.
    pub scene_logics: Vec<SceneLogic>,
    /// The linked logic's layouts in the other start areas that share this area's
    /// external participant set, in scene order.
    pub linked_logics: Vec<Layout>,
    /// Event-scene serializers of the requested start-area notifications.
    pub area_notifications: Vec<usize>,
    /// Event-scene serializers of the requested scene notifications.
    pub scene_notifications: Vec<usize>,
    /// (scene content key, serializer) of the requested in-event flags.
    pub game_mode_notifications: Vec<(u32, usize)>,
    /// The game mode's DNF transition time-out, in seconds.
    pub dnf_timeout: f32,
    /// A drag mode.s start zones and state-spawned logics; None for the
    /// other families.
    #[serde(default)]
    pub drag: Option<drag::DragRace>,
    /// The start area's pursuit instance (its PursuitHeatInstance range and
    /// the instance's own CopSpawnPatrols, `pursuit::instance`); None when
    /// neither links the start area.
    #[serde(default)]
    pub pursuit_instance: Option<crate::pursuit::instance::EventInstance>,
    /// The pursuit instance game mode the start area's instance launcher
    /// launches beside the event's own mode (`instance_mode`); None when no
    /// `instancegamemodelauncher` links the start area.
    #[serde(default)]
    pub instance_mode: Option<instance_mode::InstanceMode>,
}

/// The Events scene's invitation-availability output. Its threshold is authored
/// against the human participant set after the Prestige-mode exclusion.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Invitations {
    pub scene_content_key: u32,
    pub serializer: usize,
    /// Availability is true only when the eligible count exceeds this value.
    pub count_above: usize,
}

/// A logic spawned by a spawner in another startup scene, which owns it and whose
/// bundle registers its blueprint.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SceneLogic {
    pub scene_content_key: u32,
    pub layout: Layout,
}

/// What to resolve. `bundle` is the startup sublevel whose registry holds the
/// event blueprints; `scene` is the sublevel that places the start area.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Request {
    pub bundle: String,
    pub scene: String,
    pub game_mode_id: String,
    /// The game-mode blueprint the start area's launcher must name.
    pub game_mode: String,
    pub manager_scene: String,
    pub start_logics: Vec<String>,
    pub game_mode_logics: Vec<String>,
    pub sequences: Vec<String>,
    /// Sequences from another loaded scene bundle, as (bundle, blueprint).
    pub external_sequences: Vec<(String, String)>,
    /// Logics spawned in other startup scenes, as (scene, blueprint).
    pub scene_logics: Vec<(String, String)>,
    /// A start-area logic also resolved in the start areas linked to this one.
    pub linked_logic: Option<String>,
    /// (asset, object) of client notifications inside the start area.
    pub area_notifications: Vec<(String, usize)>,
    /// (asset, object) of client notifications unique in the event scene.
    pub scene_notifications: Vec<(String, usize)>,
    /// (scene, asset, object) of Boolean client notifications in other startup
    /// scenes that the host sets while the participant is in the game mode.
    pub game_mode_notifications: Vec<(String, String, usize)>,
}

/// The djb2 hash with XOR mixing of the lower-case asset name: the race-event ID
/// of the account's statistics records (E995: `gameplay/gamemodes/sprint_race_007`
/// gives 1761118161).
pub fn record_id(game_mode_id: &str) -> u32 {
    game_mode_id
        .to_lowercase()
        .bytes()
        .fold(5381u32, |h, b| h.wrapping_mul(33) ^ u32::from(b))
}

fn within(site: &Site, instance: &Key) -> bool {
    site.parents.iter().any(|f| f.reference == *instance)
}
/// The unique node of `class` declared directly in the same prefab as `member`.
fn sibling<'a>(nodes: &'a [Node], class: &str, member: &Site) -> Result<&'a Node, Error> {
    let mut found = nodes.iter().filter(|n| {
        n.object.class == class && n.site.bus == member.bus && n.site.parents == member.parents
    });
    let node = found
        .next()
        .ok_or_else(|| bad(&format!("start area has no {class}")))?;
    if found.next().is_some() {
        return Err(bad(&format!("start area has several {class}")));
    }
    Ok(node)
}
fn unique_in<'a>(nodes: &'a [Node], class: &str, instance: &Key) -> Result<&'a Node, Error> {
    let mut found = nodes
        .iter()
        .filter(|n| n.object.class == class && within(&n.site, instance));
    let node = found
        .next()
        .ok_or_else(|| bad(&format!("start area has no {class}")))?;
    if found.next().is_some() {
        return Err(bad(&format!("start area has several {class}")));
    }
    Ok(node)
}
fn one_port<S: Source>(graph: &mut Graph<S>, site: &Site) -> Result<u32, Error> {
    match graph.link_ports(site)?.as_slice() {
        [port] => Ok(*port),
        _ => Err(bad("expected one outgoing link port")),
    }
}
fn finite(value: Option<&Value>, what: &str) -> Result<f32, Error> {
    match value {
        Some(Value::Float32(v)) if v.is_finite() => Ok(*v),
        _ => Err(bad(what)),
    }
}
/// A locator's position: its transform's translation.
fn location(object: &Object) -> Result<[f32; 3], Error> {
    let trans = object
        .fields
        .get("Transform")
        .and_then(Value::as_fields)
        .and_then(|t| t.get("trans"))
        .and_then(Value::as_fields)
        .ok_or_else(|| bad("locator transform"))?;
    Ok([
        finite(trans.get("x"), "locator position")?,
        finite(trans.get("y"), "locator position")?,
        finite(trans.get("z"), "locator position")?,
    ])
}
fn class_kind(rules: &Rules, class: &str) -> Result<Option<Kind>, Error> {
    rules
        .classes
        .get(class)
        .copied()
        .ok_or_else(|| bad(&format!("unsupported event class {class}")))
}
/// The reference class a channel class binds, or the channel class a reference names.
pub(crate) fn channel_class(reference: &str) -> Option<&'static str> {
    Some(match reference {
        "LinkedSchematicChannelReferenceEntityData" => "LinkedSchematicChannelEntityData",
        "WaypointListChannelReferenceEntityData" => WAYPOINTS_CHANNEL,
        "StateSequenceChannelReferenceEntityData" => "StateSequenceChannelEntityData",
        "EventDetailsChannelReferenceEntityData" => DETAILS_CHANNEL,
        "NotificationCollectorChannelReferenceEntityData" => {
            "NotificationCollectorChannelEntityData"
        }
        _ => return None,
    })
}

/// A serializing node's composition site, class and serializer kind.
type FieldSite = (Site, String, Kind);
/// A blueprint registered outside the event bundle: bundle, catalog and reference.
type Registry<'a> = (u16, &'a [(u32, u32)], crate::assets::AssetReference);

/// Fields of a blueprint composition under the class rules, with the composition
/// sites of serializing nodes and the bus count.
pub(crate) fn fields(
    nodes: &[Node],
    rules: &Rules,
    root_class: &str,
) -> Result<(u16, Vec<FieldSite>), Error> {
    let mut buses = 0u16;
    let mut out = Vec::new();
    for node in nodes {
        if node.object.class.ends_with("Blueprint") {
            let flags = match node.object.fields.get("Flags") {
                Some(Value::UInt16(v)) => u32::from(*v),
                Some(v) => bits32(v)?,
                None => return Err(bad("event bus flags")),
            };
            if flags & 1 != 0 {
                buses = buses.checked_add(1).ok_or_else(|| bad("event bus count"))?;
            }
            continue;
        }
        if let Some(kind) = class_kind(rules, &node.object.class)? {
            out.push((node.site.clone(), node.object.class.clone(), kind));
        }
    }
    if buses == 0
        || out.first().is_none_or(|(_, class, _)| class != root_class)
        || out.len() > nfs_world::replication::entity::MAX_SERIALIZERS
    {
        return Err(bad("event root or bus count"));
    }
    Ok((buses, out))
}

/// Bind the channel references linked from `root` to the channels linked from
/// `spawner`, in declared order: a linked-schematic reference takes the next
/// unused target with its channel asset; a typed reference takes the next unused
/// target of its channel class.
/// The float a mode-root prefab instance's input `field` receives from the
/// event scene: a channel reference of the mode feeds it, bound to the start
/// area's channel like the mode's other channels, and the scene's channel
/// carries the authored value. None when no root prefab reads `field` from a
/// channel; several readers or disagreeing values are refused.
fn scene_input<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    root: &Site,
    launcher: &Site,
    rules: &Rules,
    field: &str,
) -> Result<Option<f32>, Error> {
    scene_value(
        graph,
        nodes,
        root,
        launcher,
        rules,
        "LogicPrefabReferenceObjectData",
        field,
        3600.,
    )
}

/// The value a mode-root node of `class` receives at input `field` from the
/// event scene through one of the mode's channel references, positive and at
/// most `bound`.
#[allow(clippy::too_many_arguments)]
fn scene_value<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    root: &Site,
    launcher: &Site,
    rules: &Rules,
    class: &str,
    field: &str,
    bound: f32,
) -> Result<Option<f32>, Error> {
    let port = name(field);
    let mut found = None;
    for node in nodes
        .iter()
        .filter(|n| n.site.parents.is_empty() && n.object.class == class)
    {
        let mut references = Vec::new();
        for source in graph.property_sources(&node.site, port)? {
            let class = graph.object(&source.site)?.class;
            if class == "LinkedSchematicChannelReferenceEntityData" {
                references.push((source.site, class));
            }
        }
        if references.is_empty() {
            continue;
        }
        if found.is_some() {
            return Err(bad(&format!("several {field} channel readers")));
        }
        let targets = bind(graph, &references, root, launcher, rules)?;
        let channels: BTreeMap<Site, Site> = references
            .iter()
            .map(|(site, _)| site.clone())
            .zip(targets)
            .collect();
        let value = Evaluator::with_channels(graph, &channels).input(&node.site, port)?;
        found = Some(match value {
            Some(Number::Float(v)) if v.is_finite() && v > 0. && v <= bound => v,
            Some(Number::Integer(v)) if v > 0 && v as f32 <= bound => v as f32,
            _ => return Err(bad(&format!("{field} value"))),
        });
    }
    Ok(found)
}

/// A curve the event scene lends to one of the mode's score channels.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LinkedCurve {
    /// The score channel link a participant logic's CurveWrapper reads.
    pub property: Property,
    pub curve: nfs_world::scoring::curve::Curve,
    pub apply: bool,
}

/// Scene-owned values a mode root's score channels link to through the start
/// area: content curves and participant sets. Installed drift contests link
/// the time-scaling curves of `driftcontestscorechannel` to the event
/// schematic's server curves and its set to the gameplay player-set adapter.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ScoreLinks {
    pub curves: Vec<LinkedCurve>,
    /// Score channel links that resolve to the set of human players.
    pub player_sets: Vec<Property>,
}

/// Follow each root score channel link that a channel reference forwards (the
/// reference binds to the start area's channel like the mode's other
/// channels) to the scene entity at its end. Curves and the player set are
/// collected; other forwarded entities belong to their own readers.
fn score_links<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    root: &Site,
    launcher: &Site,
    rules: &Rules,
) -> Result<ScoreLinks, Error> {
    let mut links = ScoreLinks::default();
    for node in nodes.iter().filter(|n| {
        n.site.parents.is_empty() && n.object.class == "LinkedSchematicChannelEntityData"
    }) {
        let channel = graph.target_field(&node.site, "ChannelAsset")?.0;
        for port in graph.link_ports(&node.site)? {
            let mut forwarded = Vec::new();
            for target in graph.link_targets(&node.site, port)? {
                let class = graph.object(&target.site)?.class;
                if class == "LinkedSchematicChannelReferenceEntityData" && target.port == port {
                    forwarded.push((target.site, class));
                }
            }
            if forwarded.is_empty() {
                continue;
            }
            if forwarded.len() != 1 {
                return Err(bad("score channel link forwarded twice"));
            }
            let bound = bind(graph, &forwarded, root, launcher, rules)?;
            let ends = graph.links(&bound[0], port)?;
            let [end] = ends.as_slice() else {
                return Err(bad("score channel link end"));
            };
            let object = graph.object(&end.site)?;
            let property = Property {
                channel: channel.clone(),
                port,
            };
            match (object.class.as_str(), end.port) {
                ("CurveEntityData", 0) => {
                    let crate::scoring::Calculation::Curve { curve, apply, .. } =
                        crate::scoring::compile_curve(&object.fields)?
                    else {
                        return Err(bad("score channel curve"));
                    };
                    links.curves.push(LinkedCurve {
                        property,
                        curve,
                        apply,
                    });
                }
                ("ParticipantSetPlayerAdapterEntityData", 0) => links.player_sets.push(property),
                // Other forwarded entities (event details, waypoints) are bound
                // by their own readers.
                _ => {}
            }
        }
    }
    Ok(links)
}

pub(crate) fn bind<S: Source>(
    graph: &mut Graph<S>,
    references: &[(Site, String)],
    root: &Site,
    spawner: &Site,
    rules: &Rules,
) -> Result<Vec<Site>, Error> {
    let targets = graph.links(spawner, rules.spawner_channels)?;
    bind_targets(graph, references, root, rules, &targets)
}

fn bind_targets<S: Source>(
    graph: &mut Graph<S>,
    references: &[(Site, String)],
    root: &Site,
    rules: &Rules,
    targets: &[Endpoint],
) -> Result<Vec<Site>, Error> {
    let linked: BTreeSet<Site> = graph
        .links(root, rules.root_channels)?
        .into_iter()
        .filter(|e| e.port == 0)
        .map(|e| e.site)
        .collect();
    let mut used = BTreeSet::new();
    let mut out = Vec::new();
    for (site, class) in references {
        if !linked.contains(site) {
            return Err(bad("channel reference is not linked from the root"));
        }
        let wanted = channel_class(class).ok_or_else(|| bad("unsupported channel reference"))?;
        let asset = if class == "LinkedSchematicChannelReferenceEntityData" {
            Some(graph.target_field(site, "ChannelAsset")?)
        } else {
            None
        };
        let mut chosen = None;
        for (index, target) in targets.iter().enumerate() {
            if used.contains(&index) || target.port != 0 {
                continue;
            }
            let target_class = graph.object(&target.site)?.class;
            if target_class != wanted
                && !(class == "LinkedSchematicChannelReferenceEntityData" && target_class == *class)
            {
                continue;
            }
            if let Some(asset) = &asset
                && graph.target_field(&target.site, "ChannelAsset")? != *asset
            {
                continue;
            }
            chosen = Some(index);
            break;
        }
        let index = chosen.ok_or_else(|| bad(&format!("unbound channel reference {class}")))?;
        used.insert(index);
        out.push(targets[index].site.clone());
    }
    Ok(out)
}

impl AssetIndex {
    /// Recover serializer occurrence identities using the same composition
    /// traversal and rules that produced this layout. Repeated prefab assets
    /// retain separate identities; matching only asset/object would be ambiguous.
    pub fn event_serializer_identities(
        &mut self,
        layout: &Layout,
        root_class: &str,
    ) -> Result<Vec<crate::scoring::events::Identity>, Error> {
        let rules = Rules::from_json(&self.identity.participant_logic.to_json())?;
        let nodes = Graph::new(&mut self.assets).read(Site::root(&layout.blueprint))?;
        let (buses, actual) = fields(&nodes, &rules, root_class)?;
        if buses != layout.bus_count || actual.len() != layout.fields.len() {
            return Err(bad("event serializer identity layout"));
        }
        actual
            .into_iter()
            .zip(&layout.fields)
            .map(|((site, class, kind), field)| {
                if class != field.class
                    || kind != field.kind
                    || site.key != (field.asset.clone(), field.object)
                {
                    return Err(bad("event serializer identity mismatch"));
                }
                Ok(crate::scoring::events::Identity::from(&site))
            })
            .collect()
    }

    /// Resolve one event's composition. Ambiguous or missing spawners, channels,
    /// start areas or checkpoints are errors.
    pub fn event(&mut self, request: &Request) -> Result<Event, Error> {
        self.event_with_progress(request, |_, _| {})
    }

    /// Same strict preparation with completed-stage timings for startup tools.
    pub fn event_with_progress(
        &mut self,
        request: &Request,
        mut report: impl FnMut(&'static str, std::time::Duration),
    ) -> Result<Event, Error> {
        let mut stage = std::time::Instant::now();
        let mut phase = |name| {
            let now = std::time::Instant::now();
            report(name, now.duration_since(stage));
            stage = now;
        };
        let rival_links = self.identity.rival_links;
        let ai_links = self.identity.ai_links;
        let rules = Rules::from_json(&self.identity.participant_logic.to_json())?;
        let self_sequences_rules = self.identity.sequences.to_json();
        let scene_rules = self.identity.scenes.clone();
        let startup = self.startup_entries(&scene_rules.level)?;
        let bundle_scene = request.bundle.to_lowercase();
        let scene = request.scene.to_lowercase();
        let game_mode_id = request.game_mode_id.to_lowercase();
        let bundle = startup
            .iter()
            .position(|e| {
                e.kind == StartupKind::SubLevel && e.name.eq_ignore_ascii_case(&bundle_scene)
            })
            .and_then(|i| u16::try_from(i + 1).ok())
            .ok_or_else(|| bad("event bundle is not loaded"))?;
        let catalog = self.catalog(&bundle_scene)?;
        // Registry references before the graph borrows the assets.
        let mut references = BTreeMap::new();
        for name in std::iter::once(&request.game_mode)
            .chain(&request.start_logics)
            .chain(&request.linked_logic)
            .chain(&request.game_mode_logics)
            .chain(&request.sequences)
        {
            let name = name.to_lowercase();
            let r = self.reference(&bundle_scene, &name)?;
            references.insert(name, r);
        }
        let mut scene_registries = Vec::new();
        let mut sequence_registries = BTreeMap::new();
        for (scene, blueprint) in &request.external_sequences {
            let scene = scene.to_lowercase();
            let name = blueprint.to_lowercase();
            let bundle = startup
                .iter()
                .position(|e| {
                    e.kind == StartupKind::SubLevel && e.name.eq_ignore_ascii_case(&scene)
                })
                .and_then(|i| u16::try_from(i + 1).ok())
                .ok_or_else(|| bad("external sequence bundle is not loaded"))?;
            if sequence_registries
                .insert(
                    name.clone(),
                    (
                        bundle,
                        self.catalog(&scene)?,
                        self.reference(&scene, &name)?,
                    ),
                )
                .is_some()
            {
                return Err(bad("duplicate external sequence"));
            }
        }
        for (scene_name, blueprint) in &request.scene_logics {
            let scene_name = scene_name.to_lowercase();
            let blueprint = blueprint.to_lowercase();
            let scene_bundle = startup
                .iter()
                .position(|e| {
                    e.kind == StartupKind::SubLevel && e.name.eq_ignore_ascii_case(&scene_name)
                })
                .and_then(|i| u16::try_from(i + 1).ok())
                .ok_or_else(|| bad("scene-logic bundle is not loaded"))?;
            let scene_catalog = self.catalog(&scene_name)?;
            let r = self.reference(&scene_name, &blueprint)?;
            scene_registries.push((scene_name, blueprint, scene_bundle, scene_catalog, r));
        }
        // The scene's instance launchers and the instance mode's registry
        // reference, before the graph borrows the assets.
        let instance_launchers = self.instance_launcher_links(&scene)?;
        let instance_registry = self.reference(&bundle_scene, instance_mode::MODE).ok();
        phase("registries");
        let mut graph = Graph::new(&mut self.assets);
        let mut scenes = SceneLookup {
            roots: scene_roots(&mut graph, &scene_rules.level, &startup)?,
            rules: &scene_rules,
            endpoints: BTreeMap::new(),
            loaded: BTreeSet::new(),
        };
        let scene_root = scenes
            .roots
            .get(&scene)
            .ok_or_else(|| bad("event scene is not a startup scene"))?
            .clone();
        let scene_nodes = graph.read(scene_root)?;
        let (launcher, instance) = request::start_area(&mut graph, &scene_nodes, &game_mode_id)?;
        let mut details = Vec::new();
        for node in scene_nodes.iter().filter(|n| n.object.class == DETAILS) {
            if graph.target_field(&node.site, "Id")? == (game_mode_id.clone(), 0) {
                details.push(node.site.clone());
            }
        }
        let [details] = details.as_slice() else {
            return Err(bad("event details identity missing or ambiguous"));
        };
        let categories = intro::results::categories(&mut graph, details)?;
        phase("start_area");
        let scene_content_key = crate::assets::scene_key(&scene);
        let rewards = {
            let frame = launcher
                .parents
                .last()
                .ok_or_else(|| bad("start area frame"))?
                .clone();
            let mut area = launcher.clone();
            area.parents.pop();
            area.key = frame.reference;
            area.bus = frame.bus;
            let mut values = Evaluator::new(&mut graph);
            let mut reward = |field: &str| -> Result<i32, Error> {
                match values.input(&area, name(field))? {
                    Some(Number::Integer(v)) if v >= 0 => Ok(v),
                    _ => Err(bad(&format!(
                        "start area {field} is not a non-negative integer"
                    ))),
                }
            };
            Rewards {
                cash: reward("CashReward")?,
                rep: reward("RepReward")?,
            }
        };
        let endpoint = |graph: &mut Graph<Assets>, scenes: &mut SceneLookup<'_>, site: &Site| {
            scenes.endpoint(graph, site)
        };
        let (key, launcher_serializer) = endpoint(&mut graph, &mut scenes, &launcher)?;
        let volume = unique_in(&scene_nodes, START_VOLUME, &instance)?
            .site
            .clone();
        let (volume_key, start_volume) = endpoint(&mut graph, &mut scenes, &volume)?;
        if key != scene_content_key || volume_key != key {
            return Err(bad("start area outside the event scene"));
        }
        let instance_site = {
            let mut found = scene_nodes.iter().filter(|n| {
                n.site.key == instance && n.object.class.ends_with("ReferenceObjectData")
            });
            let node = found.next().ok_or_else(|| bad("start area instance"))?;
            if found.next().is_some() {
                return Err(bad("repeated start area instance"));
            }
            node.site.clone()
        };
        // Client notifications by their declaring asset and object.
        let notification = |graph: &mut Graph<Assets>,
                            scenes: &mut SceneLookup<'_>,
                            (asset, object): &(String, usize),
                            inside: bool|
         -> Result<usize, Error> {
            let mut found = scene_nodes.iter().filter(|n| {
                n.site.key.0.eq_ignore_ascii_case(asset)
                    && n.site.key.1 == *object
                    && (!inside || within(&n.site, &instance))
            });
            let node = found
                .next()
                .ok_or_else(|| bad("missing client notification"))?;
            if found.next().is_some() {
                return Err(bad("ambiguous client notification"));
            }
            if node.object.class != NOTIFICATION {
                return Err(bad("client notification class"));
            }
            let (key, serializer) = scenes.endpoint(graph, &node.site)?;
            if key != scene_content_key {
                return Err(bad("client notification outside the event scene"));
            }
            Ok(serializer)
        };
        let mut area_notifications = Vec::new();
        for n in &request.area_notifications {
            area_notifications.push(notification(&mut graph, &mut scenes, n, true)?);
        }
        let mut scene_notifications = Vec::new();
        for n in &request.scene_notifications {
            scene_notifications.push(notification(&mut graph, &mut scenes, n, false)?);
        }
        let mut game_mode_notifications = Vec::new();
        for (scene_name, asset, object) in &request.game_mode_notifications {
            let scene_name = scene_name.to_lowercase();
            let root = scenes
                .roots
                .get(&scene_name)
                .ok_or_else(|| bad("in-event flag scene is not a startup scene"))?
                .clone();
            let nodes = graph.read(root)?;
            let mut found = nodes
                .iter()
                .filter(|n| n.site.key.0.eq_ignore_ascii_case(asset) && n.site.key.1 == *object);
            let node = found.next().ok_or_else(|| bad("missing in-event flag"))?;
            if found.next().is_some() {
                return Err(bad("ambiguous in-event flag"));
            }
            if node.object.class != BOOL_NOTIFICATION {
                return Err(bad("in-event flag class"));
            }
            let site = node.site.clone();
            let (key, serializer) = scenes.endpoint(&mut graph, &site)?;
            if key != crate::assets::scene_key(&scene_name) {
                return Err(bad("in-event flag outside its scene"));
            }
            game_mode_notifications.push((key, serializer));
        }
        phase("scene_bindings");
        // Checkpoint route: the waypoint-list channel's targets in link order.
        let waypoints = sibling(&scene_nodes, WAYPOINTS_CHANNEL, &launcher)?;
        let laps = route::laps(&mut graph, &waypoints.site)?;
        let waypoint_site = waypoints.site.clone();
        let port = one_port(&mut graph, &waypoint_site)?;
        let mut checkpoints = Vec::new();
        let mut points = Vec::new();
        let mut checkpoint_points = Vec::new();
        for target in graph.links(&waypoint_site, port)? {
            if target.port != 0 || graph.object(&target.site)?.class != CHECKPOINT {
                return Err(bad("checkpoint route endpoint"));
            }
            checkpoints.push(endpoint(&mut graph, &mut scenes, &target.site)?);
            points.push(route::point(&mut graph, &target.site)?);
            checkpoint_points.push(route::checkpoint(&mut graph, &target.site)?);
        }
        if checkpoints.is_empty()
            || checkpoints.len() > MAX_CHECKPOINTS
            || checkpoints.iter().collect::<BTreeSet<_>>().len() != checkpoints.len()
        {
            return Err(bad("checkpoint route bound"));
        }
        phase("route");
        // The game mode.
        let gm_name = request.game_mode.to_lowercase();
        if graph.target_field(&launcher, "GameMode")? != (gm_name.clone(), 0) {
            return Err(bad("start area launches another game mode"));
        }
        let gm_nodes = graph.read(Site::root(&gm_name))?;
        let (gm_buses, gm_fields) = fields(&gm_nodes, &rules, "GameModeEntityData")?;
        let gm_root = gm_fields[0].0.clone();
        let dnf_timeout = {
            let mut found = gm_fields
                .iter()
                .filter(|(_, class, _)| class == DNF_TRANSITION);
            let (site, _, _) = found
                .next()
                .ok_or_else(|| bad("game mode has no DNF transition"))?;
            if found.next().is_some() {
                return Err(bad("game mode has several DNF transitions"));
            }
            let site = site.clone();
            match Evaluator::new(&mut graph).field_or_input(
                &site,
                name("TimeOutDuration"),
                "TimeOutDuration",
            )? {
                Number::Float(v) if v.is_finite() && v > 0. && v <= 3600. => v,
                _ => return Err(bad("DNF time-out")),
            }
        };
        let channels: Vec<(Site, String)> = gm_fields
            .iter()
            .filter(|(_, class, kind)| {
                *kind == Kind::RpcReference && channel_class(class).is_some()
            })
            .map(|(site, class, _)| (site.clone(), class.clone()))
            .collect();
        let bound = bind(&mut graph, &channels, &gm_root, &launcher, &rules)?;
        let mut gm_binding = BTreeMap::new();
        for ((reference, _), target) in channels.iter().zip(bound) {
            let (content_key, serializer) = endpoint(&mut graph, &mut scenes, &target)?;
            gm_binding.insert(
                reference.clone(),
                (
                    target,
                    Binding::Scene {
                        content_key,
                        serializer,
                    },
                ),
            );
        }
        // Sprints and circuits present placement tiers through the race
        // reward channels; extraction refuses a circuit whose channels are not
        // bound or whose first tier disagrees with the start area. Drift
        // contests and touges place by score through their own cash channel
        // and the same REP channel; time attacks place by lap through theirs
        // (`rewards::cash_channel`). Other families have no placement tiers.
        let placement_rewards = matches!(
            gm_name.as_str(),
            "gameplay/gamemodes/racegamemode"
                | "gameplay/gamemodes/circuitracegamemode"
                | "gameplay/gamemodes/driftcontestgamemode"
                | "gameplay/gamemodes/tougegamemode"
                | "gameplay/gamemodes/timeattackgamemode"
        )
        .then(|| {
            rewards::extract(
                &mut graph,
                &gm_binding,
                rewards,
                rewards::cash_channel(&gm_name),
            )
        })
        .transpose()?;
        // A drag's tiers come from the reward prefabs beside its start area
        // (`rewards::drag_extract`), which the drag mode does not reference.
        let placement_rewards = match placement_rewards {
            None if gm_name == drag::MODE => Some(rewards::drag_extract(
                &mut graph,
                &scene_nodes,
                &instance_site,
                rewards,
            )?),
            tiers => tiers,
        };
        let trial = rewards::trial_cash_channel(&gm_name)
            .map(|channel| rewards::trial_rewards(&mut graph, &gm_binding, channel, rewards))
            .transpose()?;
        let failed_cash = trial.map(|(failed, _)| failed.cash);
        let failed_rep = trial.map(|(failed, _)| failed.rep);
        // A trial whose start area shows its channels swapped pays the
        // channels: one tier, which a solo finish selects.
        let placement_rewards =
            placement_rewards.or(trial.and_then(|(_, payout)| payout).map(|paid| [paid; 4]));
        let manager_root = scenes
            .roots
            .get(&request.manager_scene.to_lowercase())
            .ok_or_else(|| bad("event manager scene missing"))?
            .clone();
        let manager_nodes = graph.read(manager_root)?;
        let mut root_bindings = [(0, 0); 3];
        let mut game_mode_bus = None;
        for (slot, class) in MANAGER_CLASSES.iter().enumerate() {
            let mut found = manager_nodes.iter().filter(|n| n.object.class == *class);
            let node = found
                .next()
                .ok_or_else(|| bad(&format!("manager scene has no {class}")))?;
            if found.next().is_some() {
                return Err(bad(&format!("manager scene has several {class}")));
            }
            root_bindings[slot] = endpoint(&mut graph, &mut scenes, &node.site)?;
            if slot == 1 {
                game_mode_bus = Some(embedded_bus(&manager_nodes, &node.site)?);
            }
        }
        let gm_fields_out = gm_fields
            .iter()
            .map(|(site, class, kind)| {
                Ok(Field {
                    kind: *kind,
                    class: class.clone(),
                    asset: site.key.0.clone(),
                    object: site.key.1,
                    binding: gm_binding.get(site).map(|(_, b)| *b),
                    mirrors: mirrored(&mut graph, site)?,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let gm_index: BTreeMap<Site, usize> = gm_fields
            .iter()
            .enumerate()
            .map(|(i, (site, _, _))| (site.clone(), i))
            .collect();
        let gm_reference = references
            .get(&gm_name)
            .ok_or_else(|| bad("game mode not registered"))?;
        let (gm_class, gm_local) = (gm_reference.class_id, gm_reference.local_index);
        let mut lifecycle = lifecycle::extract(&mut graph, &gm_fields)?;
        lifecycle.bindings.channels = lifecycle::channels::read(&mut graph, &gm_binding)?;
        lifecycle::resolve_configurations(&mut lifecycle, &mut graph, &gm_fields, &gm_binding)?;
        lifecycle::resolve_imports(
            &mut lifecycle,
            &mut graph,
            &gm_fields,
            &gm_binding,
            |graph, site| endpoint(graph, &mut scenes, site),
        )?;
        let game_mode = GameMode {
            lifecycle,
            recovery: recovery::extract(&gm_nodes)?,
            layout: Layout {
                blueprint: gm_name.clone(),
                asset: Asset {
                    bundle,
                    type_id: u16::try_from(gm_class).map_err(|_| bad("game mode class ID"))?,
                    local_index: u16::try_from(gm_local).map_err(|_| bad("game mode ordinal"))?,
                },
                catalog: catalog.clone(),
                bus_count: gm_buses,
                sub_id: game_mode_bus.ok_or_else(|| bad("game mode manager bus"))?,
                occurrence: 0,
                fields: gm_fields_out,
            },
            root_bindings,
            checkpoints,
            points,
            checkpoint_points,
            drift: route::drift(&gm_nodes)?,
            pacing: pacing::extract(&mut graph, &gm_nodes, &gm_binding)?,
            standings_interval: standings::interval(&mut graph, &gm_nodes)?,
            laps,
            event_time: scene_input(
                &mut graph,
                &gm_nodes,
                &gm_root,
                &launcher,
                &rules,
                "EventTime",
            )?,
            target_time: scene_input(
                &mut graph,
                &gm_nodes,
                &gm_root,
                &launcher,
                &rules,
                "TargetTime",
            )?,
            target_score: scene_value(
                &mut graph,
                &gm_nodes,
                &gm_root,
                &launcher,
                &rules,
                "LinkedSchematicChannelEntityData",
                "TargetDriftScore",
                10_000_000.,
            )?,
            score_links: score_links(&mut graph, &gm_nodes, &gm_root, &launcher, &rules)?,
        };
        game_mode.layout.profile()?;
        phase("game_mode");
        // Resolve a spawned participant logic's channels against its spawner.
        let spawned = |graph: &mut Graph<Assets>,
                       scenes: &mut SceneLookup<'_>,
                       name: &str,
                       spawner: &Site,
                       occurrence: usize,
                       owner_nodes: &[Node],
                       owner_bus_scene: bool,
                       registry: Option<Registry<'_>>|
         -> Result<Layout, Error> {
            let nodes = graph.read(Site::root(name))?;
            let (buses, field_sites) = shape(&nodes, &rules)?;
            let refs: Vec<(Site, String)> = field_sites
                .iter()
                .filter(|(_, k)| *k == Kind::RpcReference)
                .map(|(s, _)| Ok((s.clone(), graph.object(s)?.class)))
                .collect::<Result<_, Error>>()?;
            let targets = bind(graph, &refs, &field_sites[0].0, spawner, &rules)?;
            let mut bindings = BTreeMap::new();
            for ((reference, _), target) in refs.iter().zip(targets) {
                let binding = if let Some(index) = gm_index.get(&target) {
                    Binding::GameMode { serializer: *index }
                } else {
                    let (content_key, serializer) = scenes.endpoint(graph, &target)?;
                    Binding::Scene {
                        content_key,
                        serializer,
                    }
                };
                bindings.insert(reference.clone(), binding);
            }
            let sub_id = if owner_bus_scene {
                scenes.embedded_bus(graph, spawner)?
            } else {
                embedded_bus(owner_nodes, spawner)?
            };
            let (bundle, catalog, r) = match registry {
                Some(registry) => registry,
                None => (
                    bundle,
                    catalog.as_slice(),
                    *references
                        .get(&name.to_lowercase())
                        .ok_or_else(|| bad("spawned blueprint not registered"))?,
                ),
            };
            let layout = Layout {
                blueprint: name.to_lowercase(),
                asset: Asset {
                    bundle,
                    type_id: u16::try_from(r.class_id).map_err(|_| bad("spawned class ID"))?,
                    local_index: u16::try_from(r.local_index)
                        .map_err(|_| bad("spawned ordinal"))?,
                },
                catalog: catalog.to_vec(),
                bus_count: buses,
                sub_id,
                occurrence,
                fields: field_sites
                    .iter()
                    .map(|(site, kind)| {
                        Ok(Field {
                            kind: *kind,
                            class: graph.object(site)?.class,
                            asset: site.key.0.clone(),
                            object: site.key.1,
                            binding: bindings.get(site).copied(),
                            mirrors: mirrored(graph, site)?,
                        })
                    })
                    .collect::<Result<_, Error>>()?,
            };
            layout.profile()?;
            Ok(layout)
        };
        let spawner_for = |graph: &mut Graph<Assets>,
                           nodes: &[Node],
                           name: &str,
                           filter: &dyn Fn(&Site) -> bool|
         -> Result<Vec<Site>, Error> {
            let mut found = Vec::new();
            for node in nodes {
                if rules.spawners.contains(&node.object.class)
                    && filter(&node.site)
                    && graph.target_field(&node.site, "ParticipantLogicBlueprint")?
                        == (name.to_lowercase(), 0)
                {
                    found.push(node.site.clone());
                }
            }
            if found.is_empty() {
                return Err(bad(&format!("no spawner for {name}")));
            }
            Ok(found)
        };
        // Sequences: the state-sequence channel the game mode is bound to lists each
        // sequence ID with its blueprint; the game-mode state with that ID spawns it.
        let seq_rules = crate::sequences::Rules::from_json(&self_sequences_rules)?;
        let state_channel = gm_binding
            .iter()
            .find(|(site, _)| {
                gm_fields.iter().any(|(s, class, _)| {
                    s == *site && class == "StateSequenceChannelReferenceEntityData"
                })
            })
            .map(|(_, (target, _))| target.clone())
            .ok_or_else(|| bad("game mode has no bound state-sequence channel"))?;
        let mut sequence_ids = BTreeMap::new();
        let table = graph.object(&state_channel)?;
        for entry in table
            .fields
            .get("Sequences")
            .and_then(Value::as_array)
            .filter(|a| a.len() <= 64)
            .ok_or_else(|| bad("state-sequence channel table"))?
        {
            let fields = entry
                .as_fields()
                .ok_or_else(|| bad("state-sequence entry"))?;
            let mut target = |field: &str| -> Result<Key, Error> {
                let pointer = fields
                    .get(field)
                    .and_then(Value::as_pointer)
                    .ok_or_else(|| bad("state-sequence entry pointer"))?;
                graph
                    .source
                    .target(&state_channel.key.0, pointer)?
                    .ok_or_else(|| bad("null state-sequence entry"))
            };
            let (id, sequence) = (target("Id")?, target("Sequence")?);
            if sequence_ids.insert(sequence.0, id).is_some() {
                return Err(bad("repeated state-sequence blueprint"));
            }
        }
        let manager_node = {
            let mut found = manager_nodes
                .iter()
                .filter(|n| n.object.class == "StateSequenceManagerEntityData");
            let node = found.next().ok_or_else(|| bad("no sequence manager"))?;
            if found.next().is_some() {
                return Err(bad("several sequence managers"));
            }
            node.site.clone()
        };
        let manager = endpoint(&mut graph, &mut scenes, &manager_node)?;
        let manager_bus = embedded_bus(&manager_nodes, &manager_node)?;
        let mut sequences = Vec::new();
        for name in request.sequences.iter().chain(sequence_registries.keys()) {
            let name = name.to_lowercase();
            let nodes = graph.read(Site::root(&name))?;
            let (buses, field_sites) = crate::sequences::authored::shape(&nodes, &seq_rules)?;
            let refs: Vec<Site> = field_sites
                .iter()
                .filter(|(_, _, k)| *k == Kind::RpcReference)
                .map(|(s, _, _)| s.clone())
                .collect();
            let mut spawner = None;
            let mut bindings = BTreeMap::new();
            let mut channels = Vec::new();
            if !refs.is_empty() {
                let id = sequence_ids
                    .get(&name)
                    .ok_or_else(|| bad("sequence not listed by the state-sequence channel"))?
                    .clone();
                let mut states = Vec::new();
                for (index, (site, class, _)) in gm_fields.iter().enumerate() {
                    if class == "ParticipantSequenceSpawnerGameModeStateEntityData"
                        && graph.target_field(site, "SequenceId")? == id
                    {
                        states.push((index, site.clone()));
                    }
                }
                let [(state_index, state)] = <[_; 1]>::try_from(states)
                    .map_err(|_| bad("missing or ambiguous sequence spawner state"))?;
                spawner = Some(state_index);
                // Spawner targets; a channel reference with a port continues
                // through the scene channel it is bound to.
                let mut targets = Vec::new();
                for target in graph.links(&state, rules.spawner_channels)? {
                    if target.port == 0 {
                        targets.push(target.site);
                        continue;
                    }
                    let (bound, _) = gm_binding
                        .get(&target.site)
                        .ok_or_else(|| bad("sequence spawner reaches an unbound reference"))?
                        .clone();
                    for next in graph.links(&bound, target.port)? {
                        if next.port != 0 {
                            return Err(bad("sequence channel chain depth"));
                        }
                        targets.push(next.site);
                    }
                }
                let root = field_sites[0].0.clone();
                let linked: BTreeSet<Site> = graph
                    .links(&root, rules.root_channels)?
                    .into_iter()
                    .filter(|e| e.port == 0)
                    .map(|e| e.site)
                    .collect();
                let mut used = BTreeSet::new();
                for site in &refs {
                    if !linked.contains(site) {
                        return Err(bad("sequence channel is not linked from its root"));
                    }
                    let asset = graph.target_field(site, "ChannelAsset")?;
                    let mut chosen = None;
                    for (i, t) in targets.iter().enumerate() {
                        if used.contains(&i)
                            || graph.object(t)?.class != "LinkedSchematicChannelEntityData"
                            || graph.target_field(t, "ChannelAsset")? != asset
                        {
                            continue;
                        }
                        chosen = Some(i);
                        break;
                    }
                    let i = chosen.ok_or_else(|| bad("unbound sequence channel"))?;
                    used.insert(i);
                    channels.push(targets[i].clone());
                    let binding = if let Some(index) = gm_index.get(&targets[i]) {
                        Binding::GameMode { serializer: *index }
                    } else {
                        let (content_key, serializer) =
                            endpoint(&mut graph, &mut scenes, &targets[i])?;
                        Binding::Scene {
                            content_key,
                            serializer,
                        }
                    };
                    bindings.insert(site.clone(), binding);
                }
            }
            let goto = sequence::goto(&mut graph, &nodes, &channels, &BTreeMap::new())?;
            let (sequence_bundle, sequence_catalog, r) = match sequence_registries.get(&name) {
                Some((b, c, r)) => (*b, c, r),
                None => (
                    bundle,
                    &catalog,
                    references
                        .get(&name)
                        .ok_or_else(|| bad("sequence not registered"))?,
                ),
            };
            let layout = Layout {
                blueprint: name.clone(),
                asset: Asset {
                    bundle: sequence_bundle,
                    type_id: u16::try_from(r.class_id).map_err(|_| bad("sequence class ID"))?,
                    local_index: u16::try_from(r.local_index)
                        .map_err(|_| bad("sequence ordinal"))?,
                },
                catalog: sequence_catalog.clone(),
                bus_count: buses,
                sub_id: manager_bus,
                occurrence: 0,
                fields: field_sites
                    .iter()
                    .map(|(site, class, kind)| {
                        Ok(Field {
                            kind: *kind,
                            class: class.clone(),
                            asset: site.key.0.clone(),
                            object: site.key.1,
                            binding: bindings.get(site).copied(),
                            mirrors: mirrored(&mut graph, site)?,
                        })
                    })
                    .collect::<Result<_, Error>>()?,
            };
            layout.profile()?;
            sequences.push(Sequence {
                layout,
                manager,
                spawner,
                goto,
                wander: sequence::wander(&mut graph, &nodes)?,
                scripted: sequence::scripted(&mut graph, &nodes)?,
            });
        }
        phase("sequences");
        let mut start_logics = Vec::new();
        for name in &request.start_logics {
            let spawners = spawner_for(&mut graph, &scene_nodes, name, &|s| within(s, &instance))?;
            for (occurrence, spawner) in spawners.iter().enumerate() {
                start_logics.push(spawned(
                    &mut graph,
                    &mut scenes,
                    name,
                    spawner,
                    occurrence,
                    &scene_nodes,
                    true,
                    None,
                )?);
            }
        }
        let mut game_mode_logics = Vec::new();
        let mut gm_spawners = Vec::new();
        let mut award_values = BTreeMap::new();
        for name in &request.game_mode_logics {
            let spawners = spawner_for(&mut graph, &gm_nodes, name, &|_| true)?;
            for (occurrence, spawner) in spawners.iter().enumerate() {
                if name.eq_ignore_ascii_case(awards::BLUEPRINT) {
                    if occurrence != 0 {
                        return Err(bad("ambiguous award spawner"));
                    }
                    let nodes = graph.read(Site::root(name))?;
                    let (_, fields) = shape(&nodes, &rules)?;
                    let refs = fields
                        .iter()
                        .filter(|(_, kind)| *kind == Kind::RpcReference)
                        .map(|(site, _)| Ok((site.clone(), graph.object(site)?.class)))
                        .collect::<Result<Vec<_>, Error>>()?;
                    let targets = bind(&mut graph, &refs, &fields[0].0, spawner, &rules)?;
                    award_values = awards::bound_values(&mut graph, &refs, targets, &gm_binding)?;
                }
                gm_spawners.push((name.to_lowercase(), occurrence, spawner.clone()));
                game_mode_logics.push(spawned(
                    &mut graph,
                    &mut scenes,
                    name,
                    spawner,
                    occurrence,
                    &gm_nodes,
                    false,
                    None,
                )?);
            }
        }
        phase("participants");
        // The linked logic in the other start areas joined to this area's external
        // participant set (E996: the variants of one event).
        let mut linked_logics = Vec::new();
        if let Some(name) = &request.linked_logic {
            let own: BTreeSet<Endpoint> = graph
                .links(&instance_site, EXTERNAL_SET)?
                .into_iter()
                .collect();
            if own.is_empty() {
                return Err(bad("start area has no external participant set"));
            }
            let mut linked = Vec::new();
            // Only instances placed beside this one: an object key inside a prefab
            // asset is shared by every instance of that prefab.
            for node in &scene_nodes {
                if node.site.key == instance
                    || node.site.bus != instance_site.bus
                    || node.site.parents != instance_site.parents
                    || !node.object.class.ends_with("ReferenceObjectData")
                {
                    continue;
                }
                let targets: BTreeSet<Endpoint> =
                    graph.links(&node.site, EXTERNAL_SET)?.into_iter().collect();
                if targets == own {
                    linked.push(node.site.key.clone());
                }
            }
            for other in linked {
                let spawners = spawner_for(&mut graph, &scene_nodes, name, &|s| within(s, &other))?;
                for (occurrence, spawner) in spawners.iter().enumerate() {
                    linked_logics.push(spawned(
                        &mut graph,
                        &mut scenes,
                        name,
                        spawner,
                        occurrence,
                        &scene_nodes,
                        true,
                        None,
                    )?);
                }
            }
        }
        phase("linked_variants");
        let mut scene_logics = Vec::new();
        for (scene_name, blueprint, scene_bundle, scene_catalog, r) in &scene_registries {
            let root = scenes
                .roots
                .get(scene_name)
                .ok_or_else(|| bad("scene-logic scene is not a startup scene"))?
                .clone();
            let nodes = graph.read(root)?;
            let spawners = spawner_for(&mut graph, &nodes, blueprint, &|_| true)?;
            let [spawner] = <[Site; 1]>::try_from(spawners)
                .map_err(|_| bad("ambiguous scene-logic spawner"))?;
            let layout = spawned(
                &mut graph,
                &mut scenes,
                blueprint,
                &spawner,
                0,
                &nodes,
                true,
                Some((*scene_bundle, scene_catalog.as_slice(), *r)),
            )?;
            scene_logics.push(SceneLogic {
                scene_content_key: crate::assets::scene_key(scene_name),
                layout,
            });
        }
        phase("scene_logics");
        let mut ai = ai::extract(&mut graph, &instance_site, &manager_nodes, rival_links)?;
        if !ai.spawns.is_empty() {
            let unique = |class: &str| -> Result<Site, Error> {
                let nodes: Vec<_> = manager_nodes
                    .iter()
                    .filter(|n| n.object.class == class)
                    .collect();
                let [node] = nodes.as_slice() else {
                    return Err(bad("event AI manager missing or ambiguous"));
                };
                Ok(node.site.clone())
            };
            ai.managers = Some(crate::ai::managers(
                &mut graph,
                &mut scenes,
                &unique("AiParticipantManagerEntityData")?,
                &unique("AiActorManagerEntityData")?,
                ai_links,
            )?);
        }
        phase("opponents");
        let invitations = invitations::extract(&mut graph, &mut scenes)?;
        phase("invitations");
        let restart = restart::destinations(&mut graph, &instance_site)?;
        phase("restart");
        let drag = (gm_name == drag::MODE)
            .then(|| drag::extract(&mut graph, &gm_fields, &gm_index, &gm_binding, &gm_spawners))
            .transpose()?;
        let instance_mode = {
            let mut linked = instance_launchers
                .iter()
                .filter(|(_, area)| *area == instance)
                .map(|(launcher, _)| launcher);
            match (linked.next(), linked.next()) {
                (None, _) => None,
                (Some(reference), None) => instance_mode::extract(
                    &mut graph,
                    &mut scenes,
                    &rules,
                    &scene_nodes,
                    scene_content_key,
                    reference,
                    game_mode.root_bindings,
                    game_mode.layout.sub_id,
                    instance_registry.map(|r| (bundle, catalog.as_slice(), r)),
                )?,
                (Some(_), Some(_)) => return Err(bad("pursuit instance count")),
            }
        };
        drop(graph);
        let pursuit_instance = self.pursuit_event_instance(&scene, &instance)?;
        phase("pursuit_instance");
        Ok(Event {
            award_values,
            ai,
            invitations,
            restart,
            scene,
            scene_content_key,
            game_mode_id,
            categories,
            launcher: launcher_serializer,
            start_volume,
            rewards,
            placement_rewards,
            failed_cash,
            failed_rep,
            game_mode,
            start_logics,
            game_mode_logics,
            sequences,
            scene_logics,
            linked_logics,
            area_notifications,
            scene_notifications,
            game_mode_notifications,
            dnf_timeout,
            drag,
            pursuit_instance,
            instance_mode,
        })
    }
    /// The SpeedWall category of a game-mode ID: the `CategoryName` of the SpeedWall
    /// asset in the installed shape container whose `GameModeIds` name it (E996:
    /// `SpeedWall_SprintRace` for `gameplay/gamemodes/sprint_race_007`). The account's
    /// race-event record carries it as its type string. A repeated listing of the
    /// same category is one category (the installed container names
    /// `sprint_race_030_nar` twice, both `SpeedWall_SprintRace`); two different
    /// categories are ambiguous and refused.
    pub fn speed_wall_category(&mut self, game_mode_id: &str) -> Result<String, Error> {
        let wanted = game_mode_id.to_lowercase();
        let walls = self.speed_wall_categories()?;
        single_category(walls.iter().filter(|(mode, _)| *mode == wanted))
    }
    /// The category of `game_mode_id`, or of its standard event when no wall
    /// names the variant itself. The installed NarrativeToStandardEventMap is
    /// the key the client already uses for this variant's speed walls (E1280).
    /// A variant with its own entry keeps it; ambiguity is still refused.
    pub fn speed_wall_category_or_standard(
        &mut self,
        game_mode_id: &str,
        map: &recommendations::NarrativeEventMap,
    ) -> Result<String, Error> {
        let walls = self.speed_wall_categories()?;
        let wanted = game_mode_id.to_lowercase();
        let event = record_id(&wanted);
        let standard = map.standard_event(event);
        if standard != event && !walls.iter().any(|(mode, _)| *mode == wanted) {
            return single_category(walls.iter().filter(|(mode, _)| record_id(mode) == standard));
        }
        single_category(walls.iter().filter(|(mode, _)| *mode == wanted))
    }
}

fn single_category<'a>(rows: impl Iterator<Item = &'a (String, String)>) -> Result<String, Error> {
    let categories: BTreeSet<_> = rows.map(|(_, category)| category.clone()).collect();
    let [category] = <[String; 1]>::try_from(categories.into_iter().collect::<Vec<_>>())
        .map_err(|_| bad("missing or ambiguous speed wall category"))?;
    Ok(category)
}
