// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Installed collectible spots (E1129): every instance of the donut, vista,
//! donor-car and urbex prefabs in the startup scenes, with the key its
//! persistence prefab hashes, its required count, the serializer of its
//! volume filter and of its "collected" notification, and the per-family
//! counter of each family's parent scene. Completion, persistence and
//! delivery belong to the host.
//!
//! Wiring (installed prefabs): the spot's server-realm `StringEntityData`
//! feeds the prefab interface field 525378295, which the prefab forwards to
//! `collectiblespersistence` field -1774655780 (`BoolPropertyPersistenceInterface`
//! `BoolKey` and `StringHash`); the prefab's one
//! `BoolPropertyClientNotificationEntityData` links (-1768286665) to that
//! persistence instance's predicate (1603906473) and drives the map POI's
//! `IsCollected`. A donut spot's `IntEntityData` feeds field 1524251571, the
//! donut count its participant logic compares against. Each family's parent
//! scene holds one `IntParticipantPropertyClientNotificationEntityData` on the
//! participant property a `PersistentParticipantBoolGroupEntityData` fills.
use crate::{
    Error,
    assets::AssetIndex,
    graph::{
        Graph, Node, Site, bad,
        scenes::{SceneLookup, scene_roots},
    },
};
use nfs_frostbite::ebx::Value;
use std::collections::{BTreeMap, BTreeSet};

pub use crate::events::discovery::Endpoint;

/// Prefab assets whose instances are collectible spots.
pub const PREFABS: [(&str, Family); 4] = [
    ("gameplay/collectibles/donutprefab", Family::Donut),
    ("gameplay/collectibles/vistaprefab", Family::Vista),
    ("gameplay/collectibles/donorcarprefab", Family::DonorCar),
    ("gameplay/collectibles/urbexprefab", Family::Urbex),
];
const PERSISTENCE: &str = "gameplay/collectibles/collectiblespersistence";
pub const DONUT_LOGIC: &str = "gameplay/collectibles/donutparticipantlogic";
const VOLUME_FILTER: &str = "VolumeParticipantSetFilterEntityData";
const NOTIFICATION: &str = "BoolPropertyClientNotificationEntityData";
const COUNTER: &str = "IntParticipantPropertyClientNotificationEntityData";
const GROUP: &str = "PersistentParticipantBoolGroupEntityData";
const PROPERTY: &str = "IntParticipantPropertyEntityData";
const LAUNCHER: &str = "SimpleGameModeLauncherEntityData";
const PROMPT: &str = "LocalParticipantEventEntityData";
/// Launcher input event (Launch) and the prompt event's server output.
const LAUNCH: u32 = 230_748_069;
const PROMPT_EVENT: u32 = 1_975_570_652;
const AWARD: &str = "AwardItemTransactionEntityData";
const SENDER: &str = "DynamicMessageSenderEntityData";
/// Award input, the spot's collected output, award output and sender input.
const AWARD_INPUT: u32 = 0xa939_2790;
const COLLECTED_EVENT: u32 = 905_469_908;
const AWARD_OUTPUT: u32 = -1_157_191_321i32 as u32;
const SEND: u32 = 1_037_321_618;
/// Persistence prefab interface: the key string input.
const PERSISTENCE_KEY: u32 = -1_774_655_780i32 as u32;
/// Persistence prefab interface: the predicate link.
const PERSISTENCE_PREDICATE: u32 = 1_603_906_473;
/// `BoolPropertyClientNotification` link to the predicate it reports.
const NOTIFICATION_SOURCE: u32 = -1_768_286_665i32 as u32;
/// Donut prefab interface: the required donut count.
const DONUT_COUNT: u32 = 1_524_251_571;
/// Counter notification and group links to their participant property.
const COUNTER_PROPERTY: u32 = -47_025_586i32 as u32;
const GROUP_PROPERTY: u32 = -1_320_848_144i32 as u32;
pub const MAX_SPOTS: usize = 256;
const MAX_KEY: usize = 64;

/// The prompt offer of a vista, donor-car or urbex prefab: its
/// `SetClientNotification` reports a participant set the client turns into
/// the prompt (client `CompareBool` -> `SimplePromptSender`).
const SET_NOTIFICATION: &str = "SetClientNotificationEntityData";
const SET: &str = "ParticipantSetEntityData";
const SET_PREDICATE: &str = "ParticipantSetPredicateEntityData";
const BOOL_ADAPTER: &str = "ParticipantSetBoolPropertyAdapterEntityData";
const CHANNEL: &str = "LinkedSchematicChannelEntityData";
const SET_SPAWNER: &str = "ParticipantLogicSpawnerSetControlledEntityData";
/// The server-realm logic each spot spawns for the participants inside its
/// volume, and the channel it fills the offered set through.
pub const SPEED_CHECK: &str = "gameplay/vehiclespeedchecklogic";
const SPEED_CHANNEL: &str = "gameplay/vehiclespeedcheckchannel";
/// The notification's set link, the predicate operands `0` and `1` (name
/// hashes) and the channel's set link.
const NOTIFICATION_SET: u32 = -1_629_977_277i32 as u32;
const OPERAND_A: u32 = 177_557;
const OPERAND_B: u32 = 177_556;
const CHANNEL_SET: u32 = -489_239_776i32 as u32;
/// Spawner links: the set that controls it and its channel.
const SPAWNER_SET: u32 = -1_334_461_173i32 as u32;
const SPAWNER_CHANNEL: u32 = -1_772_576_872i32 as u32;
/// The speed-check channel's input: the speed (m/s) the logic compares with.
const SPEED_INPUT: u32 = 396_228_950;
/// Bound on an authored offer speed (m/s).
const MAX_OFFER_SPEED: f32 = 200.;
/// Vista and urbex game modes spawn this logic; its delay is the cinematic's
/// result time.
pub const CINEMATIC_LOGIC: &str = "gameplay/collectibles/vistaparticipantlogic";
const CINEMATIC_MODES: [&str; 2] = [
    "gameplay/collectibles/vistagamemode",
    "gameplay/collectibles/urbexgamemode",
];

/// The authored collectible families with world spots.
#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum Family {
    Donut,
    Vista,
    DonorCar,
    Urbex,
}
impl Family {
    pub fn of_prefab(asset: &str) -> Option<Self> {
        PREFABS
            .iter()
            .find(|(prefab, _)| prefab.eq_ignore_ascii_case(asset))
            .map(|(_, family)| *family)
    }
}

/// The persistence key of a collectible id: `CollectiblesTable.CollectibleID`
/// and the menu record's `PKEY`. The server persistence entity lower-cases
/// ASCII letters and hashes with djb2-xor (RVA `0x46db30a`); the 24 official
/// collectible records of E306 match it.
pub fn key(id: &str) -> u32 {
    nfs_frostbite::name_hash(id.to_ascii_lowercase().as_bytes())
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Spot {
    pub family: Family,
    /// The server-realm key string (`Donut_001`).
    pub id: String,
    pub key: u32,
    /// Donut spots: the donuts the participant logic requires. Other
    /// families complete through their prompt and carry 1.
    pub required: u32,
    /// The spot's `VolumeParticipantSetFilter` (the membership the host gives).
    pub volume: Endpoint,
    /// The spot's "collected" `BoolPropertyClientNotification`.
    pub collected: Endpoint,
    /// Vista, donor-car and urbex spots: the `LocalParticipantEvent` the
    /// client prompt sends, whose server event launches the spot's game mode
    /// and sets its prompt predicate. Donut spots launch from the volume.
    pub prompt: Option<Endpoint>,
    /// Donor cars: the part their `AwardItemTransaction` creates and the phone
    /// message their `DynamicMessageSender` sends after it.
    pub reward: Option<Reward>,
    /// Vista, donor-car and urbex spots: when the host offers the prompt.
    #[serde(default)]
    pub offer: Option<Offer>,
    /// The participant logics the spot's instance spawns.
    #[serde(default)]
    pub logics: SpotLogics,
    /// The spot's `SimpleGameModeLauncher` (every family launches its game
    /// mode through it: donuts from the volume, the others from the prompt).
    #[serde(default)]
    pub launcher: Option<Endpoint>,
    /// The composition the launcher launches: the spot's game mode and the
    /// logics it and the spot instance spawn (E1285: donut, donor-car, vista
    /// and urbex game modes).
    #[serde(default)]
    pub mode: Option<crate::events::activities::LaunchedMode>,
}

/// One participant logic a spot's prefab instance spawns: its layout under
/// the build rules, with channels bound to the spot's scene, and the
/// spawner's embedded bus in that scene (the creation sub-ID; E1285 creates
/// them with the spot scene as blueprint).
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SpotLogic {
    pub layout: crate::participant_logic::Layout,
    pub sub_id: u32,
}

/// The participant logics of one spot (E1285 creations, every family:
/// `collectiblesmessagelogic` at the completion; prompt spots:
/// `vehiclespeedchecklogic` while inside the volume, `collectibleshudlogic`
/// while offered).
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SpotLogics {
    pub message: Option<SpotLogic>,
    pub speed_check: Option<SpotLogic>,
    pub hud: Option<SpotLogic>,
}

/// The prompt offer of one spot (installed prefabs). The spot spawns
/// `vehiclespeedchecklogic` for every participant inside its volume; that
/// logic adds the participant to the offered set while the authored speed
/// squared is greater than its velocity's (`CompareFloat` GREATER on
/// speed x speed against velocity . velocity) and removes it otherwise and when
/// it ends. The prefab's `SetClientNotification` reports that set, minus the
/// participants who collected the spot when `until_collected` (the donor
/// prefab's `DIF` with the collected predicate; vistas and urbex spots report
/// the set itself, so they offer the prompt again after a collection).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Offer {
    pub notification: Endpoint,
    /// The speed, in m/s, below which an inside participant is offered.
    pub speed: f32,
    pub until_collected: bool,
}
// The speed is validated finite and positive, so equality is an equivalence.
impl Eq for Offer {}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Counter {
    pub family: Family,
    /// The family's `IntParticipantPropertyClientNotification`.
    pub endpoint: Endpoint,
    /// The family scene's SyncedInt fed by the persistence group's total.
    #[serde(default)]
    pub total: Option<Endpoint>,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Content {
    /// In scene and composition order.
    pub spots: Vec<Spot>,
    /// In startup scene order (the official startup sends them in it).
    pub counters: Vec<Counter>,
    /// The donut query of `donutparticipantlogic`, which the donut game mode
    /// spawns for its participant; present when there are donut spots.
    pub donut: Option<nfs_world::scoring::donut::Configuration>,
    /// Vista and urbex spots: the seconds from the cinematic game mode's
    /// start to its result (the `Delay` of the `vistaparticipantlogic` both
    /// modes spawn); present when there are such spots.
    #[serde(default)]
    pub cinematic_seconds: Option<f32>,
    /// The seconds `collectiblesmessagelogic` lives: the delay its start
    /// runs before it clears its own spawn predicate (E1285: deleted
    /// 0.3-0.5 s after its creation).
    #[serde(default)]
    pub message_seconds: Option<f32>,
}
impl Content {
    pub fn validate(&self) -> Result<(), Error> {
        if self.spots.len() > MAX_SPOTS || self.counters.len() > PREFABS.len() {
            return Err(bad("collectible bound"));
        }
        let mut keys = BTreeSet::new();
        let mut endpoints = BTreeSet::new();
        for spot in &self.spots {
            if spot.id.is_empty()
                || spot.id.len() > MAX_KEY
                || spot.key != key(&spot.id)
                || spot.required == 0
                || !keys.insert(spot.key)
                || !endpoints.insert(spot.volume)
                || !endpoints.insert(spot.collected)
                || spot.prompt.is_some_and(|p| !endpoints.insert(p))
                || spot.prompt.is_some() == (spot.family == Family::Donut)
                || spot.reward.is_some() != (spot.family == Family::DonorCar)
                || spot.offer.is_some_and(|o| {
                    spot.prompt.is_none()
                        || !endpoints.insert(o.notification)
                        || !(o.speed.is_finite() && o.speed > 0. && o.speed <= MAX_OFFER_SPEED)
                })
            {
                return Err(bad("collectible spot"));
            }
        }
        let cinematic = self
            .spots
            .iter()
            .any(|s| matches!(s.family, Family::Vista | Family::Urbex));
        match self.cinematic_seconds {
            Some(s) if !(s.is_finite() && (0. ..=600.).contains(&s)) => {
                return Err(bad("cinematic result delay"));
            }
            None if cinematic => return Err(bad("cinematic spots without a result delay")),
            _ => {}
        }
        let messages = self.spots.iter().any(|s| s.logics.message.is_some());
        match self.message_seconds {
            Some(s) if !(s.is_finite() && (0. ..=600.).contains(&s)) => {
                return Err(bad("message logic lifetime"));
            }
            None if messages => return Err(bad("message logics without a lifetime")),
            _ => {}
        }
        let families: BTreeSet<_> = self.counters.iter().map(|c| c.family).collect();
        if families.len() != self.counters.len()
            || self.counters.iter().any(|c| !endpoints.insert(c.endpoint))
        {
            return Err(bad("collectible counter"));
        }
        let donuts = self.spots.iter().any(|s| s.family == Family::Donut);
        match self.donut {
            Some(configuration) if configuration.validate().is_err() => {
                return Err(bad("donut query thresholds"));
            }
            None if donuts => return Err(bad("donut spots without a donut query")),
            _ => {}
        }
        Ok(())
    }
    pub fn spot_at_volume(&self, volume: Endpoint) -> Option<&Spot> {
        self.spots.iter().find(|s| s.volume == volume)
    }
    pub fn spot_at_prompt(&self, prompt: Endpoint) -> Option<&Spot> {
        self.spots.iter().find(|s| s.prompt == Some(prompt))
    }
    pub fn counter(&self, family: Family) -> Option<&Counter> {
        self.counters.iter().find(|c| c.family == family)
    }
}

/// One prefab instance: its bus and the frames above it.
fn same_instance(a: &Site, b: &Site) -> bool {
    a.bus == b.bus && a.parents == b.parents
}

/// The spot resolved inside one prefab instance, before serializer lookup.
pub(crate) struct Found {
    pub family: Family,
    pub id: String,
    pub required: u32,
    pub volume: Site,
    pub collected: Site,
    pub prompt: Option<Site>,
    pub reward: Option<Reward>,
    pub offer: Option<FoundOffer>,
    pub launcher: Option<Site>,
}

/// An [`Offer`] before serializer lookup.
pub(crate) struct FoundOffer {
    pub notification: Site,
    pub speed: f32,
    pub until_collected: bool,
}

fn unique_link(
    graph: &mut Graph<impl crate::graph::Source>,
    site: &Site,
    port: u32,
) -> Result<Site, Error> {
    let targets = graph.link_targets(site, port)?;
    match targets.as_slice() {
        [one] if one.port == 0 => Ok(one.site.clone()),
        _ => Err(bad("collectible offer link")),
    }
}

/// The offer of one prompt instance: its one `SetClientNotification`, the
/// set it reports (directly, or the `DIF` of that set and the collected
/// predicate's adapter), the speed-check spawner controlled by the spot's own
/// volume filter that fills the same set through its channel, and the speed
/// that channel carries (the instance's value, else the prefab default).
fn offer<S: crate::graph::Source>(
    graph: &mut Graph<S>,
    instance: &[&Node],
    volume: &Site,
    persistence: &Site,
    (logic, channel_asset): (&str, &str),
) -> Result<FoundOffer, Error> {
    let notifications: Vec<&&Node> = instance
        .iter()
        .filter(|n| n.object.class == SET_NOTIFICATION)
        .collect();
    let [notification] = notifications.as_slice() else {
        return Err(bad("collectible offer notification"));
    };
    let reported = unique_link(graph, &notification.site, NOTIFICATION_SET)?;
    let (set, until_collected) = match graph.object(&reported)?.class.as_str() {
        SET => (reported, false),
        SET_PREDICATE => {
            let object = graph.object(&reported)?;
            if object.fields.get("Operation").and_then(Value::as_enum_name) != Some("DIF") {
                return Err(bad("collectible offer set operation"));
            }
            let set = unique_link(graph, &reported, OPERAND_A)?;
            let collected = unique_link(graph, &reported, OPERAND_B)?;
            if graph.object(&set)?.class != SET || graph.object(&collected)?.class != BOOL_ADAPTER {
                return Err(bad("collectible offer operands"));
            }
            let predicate = graph.link_targets(&collected, NOTIFICATION_SOURCE)?;
            if !matches!(predicate.as_slice(), [p] if p.site.key == persistence.key
                && p.site.bus == persistence.bus && p.port == PERSISTENCE_PREDICATE)
            {
                return Err(bad("collectible offer collected operand"));
            }
            (set, true)
        }
        _ => return Err(bad("collectible offer set class")),
    };
    let mut channels = vec![];
    for spawner in instance.iter().filter(|n| n.object.class == SET_SPAWNER) {
        if graph.target_field(&spawner.site, "ParticipantLogicBlueprint")? != (logic.to_owned(), 0)
        {
            continue;
        }
        if unique_link(graph, &spawner.site, SPAWNER_SET)? != *volume {
            continue;
        }
        let channel = unique_link(graph, &spawner.site, SPAWNER_CHANNEL)?;
        if graph.object(&channel)?.class != CHANNEL
            || graph.target_field(&channel, "ChannelAsset")?.0 != channel_asset
            || unique_link(graph, &channel, CHANNEL_SET)? != set
        {
            return Err(bad("collectible speed-check channel"));
        }
        channels.push(channel);
    }
    let [channel] = channels.as_slice() else {
        return Err(bad("collectible speed check"));
    };
    let speed = speed(graph, channel)?;
    Ok(FoundOffer {
        notification: notification.site.clone(),
        speed,
        until_collected,
    })
}

/// The speed on the speed-check channel's input: the prefab interface field
/// it comes from, as the instance sets it in its parent (a `FloatEntityData`)
/// or else the interface default.
fn speed<S: crate::graph::Source>(graph: &mut Graph<S>, channel: &Site) -> Result<f32, Error> {
    let sources = graph.property_sources(channel, SPEED_INPUT)?;
    let [source] = sources.as_slice() else {
        return Err(bad("speed-check speed source"));
    };
    let interface = graph.object(&source.site)?;
    if interface.class != "InterfaceDescriptorData" {
        return Err(bad("speed-check speed is not a prefab input"));
    }
    let mut parent = source.site.clone();
    let frame = parent
        .parents
        .pop()
        .ok_or_else(|| bad("speed-check prefab reference"))?;
    parent.key = frame.reference;
    parent.bus = frame.bus;
    let set = graph.property_sources(&parent, source.port)?;
    let value = match set.as_slice() {
        [] => {
            let fields = interface
                .fields
                .get("Fields")
                .and_then(Value::as_array)
                .ok_or_else(|| bad("speed-check interface fields"))?;
            let mut found = fields
                .iter()
                .filter_map(Value::as_fields)
                .filter(|f| f.get("Id").and_then(Value::bits32) == Some(source.port));
            let field = found
                .next()
                .ok_or_else(|| bad("speed-check interface field"))?;
            if found.next().is_some() {
                return Err(bad("duplicate speed-check interface field"));
            }
            let text = field
                .get("Value")
                .and_then(Value::as_str)
                .ok_or_else(|| bad("speed-check interface default"))?;
            text.strip_prefix("Float32 ")
                .and_then(|v| v.parse::<f32>().ok())
                .ok_or_else(|| bad("speed-check interface default"))?
        }
        [one] => {
            let object = graph.object(&one.site)?;
            match (object.class.as_str(), object.fields.get("DefaultValue")) {
                ("FloatEntityData", Some(Value::Float32(v))) => *v,
                _ => return Err(bad("speed-check instance speed")),
            }
        }
        _ => return Err(bad("speed-check speed sources")),
    };
    if !(value.is_finite() && value > 0. && value <= MAX_OFFER_SPEED) {
        return Err(bad("speed-check speed"));
    }
    Ok(value)
}

/// The prompt event of one prefab instance: the `LocalParticipantEvent` whose
/// server event launches the instance's game mode.
fn prompt<S: crate::graph::Source>(
    graph: &mut Graph<S>,
    instance: &[&Node],
) -> Result<Option<Site>, Error> {
    let mut found = vec![];
    for launcher in instance.iter().filter(|n| n.object.class == LAUNCHER) {
        for (source, event) in graph.event_sources(&launcher.site, LAUNCH)? {
            if event == PROMPT_EVENT && graph.object(&source)?.class == PROMPT {
                found.push(source);
            }
        }
    }
    match found.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one.clone())),
        _ => Err(bad("ambiguous collectible prompt")),
    }
}

fn text(object: &nfs_frostbite::ebx::Object, field: &str) -> Result<String, Error> {
    object
        .fields
        .get(field)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= MAX_KEY && s.is_ascii())
        .map(str::to_owned)
        .ok_or_else(|| bad("collectible key string"))
}

/// Resolve the spot whose volume filter is `volume` among `nodes` (one
/// scene's composition).
pub(crate) fn resolve<S: crate::graph::Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    volume: &Node,
    family: Family,
    persistence_asset: &str,
) -> Result<Found, Error> {
    resolve_with(
        graph,
        nodes,
        volume,
        family,
        persistence_asset,
        (SPEED_CHECK, SPEED_CHANNEL),
    )
}

/// [`resolve`] with the speed-check logic and channel asset names.
pub(crate) fn resolve_with<S: crate::graph::Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    volume: &Node,
    family: Family,
    persistence_asset: &str,
    names: (&str, &str),
) -> Result<Found, Error> {
    let instance: Vec<&Node> = nodes
        .iter()
        .filter(|n| same_instance(&n.site, &volume.site))
        .collect();
    let mut persistence = vec![];
    for node in &instance {
        if node.object.class == "LogicPrefabReferenceObjectData"
            && graph.target_field(&node.site, "Blueprint")?.0 == persistence_asset
        {
            persistence.push(node.site.clone());
        }
    }
    let [persistence] = persistence.as_slice() else {
        return Err(bad("collectible persistence instance"));
    };
    let source = graph.input(persistence, PERSISTENCE_KEY)?;
    let object = graph.object(&source.site)?;
    if object.class != "StringEntityData"
        || object.fields.get("Realm").and_then(Value::as_enum_name) != Some("Realm_Server")
    {
        return Err(bad("collectible key source"));
    }
    let id = text(&object, "DefaultString")?;
    let mut collected = vec![];
    for node in instance.iter().filter(|n| n.object.class == NOTIFICATION) {
        let targets = graph.link_targets(&node.site, NOTIFICATION_SOURCE)?;
        if targets
            .iter()
            .any(|t| t.site.key == persistence.key && t.port == PERSISTENCE_PREDICATE)
        {
            collected.push(node.site.clone());
        }
    }
    let [collected] = collected.as_slice() else {
        return Err(bad("collectible notification"));
    };
    let required = if family == Family::Donut {
        let frame = volume
            .site
            .parents
            .last()
            .ok_or_else(|| bad("collectible prefab reference"))?;
        let reference = Site {
            key: frame.reference.clone(),
            bus: frame.bus.clone(),
            parents: volume.site.parents[..volume.site.parents.len() - 1].to_vec(),
        };
        let source = graph.input(&reference, DONUT_COUNT)?;
        let object = graph.object(&source.site)?;
        match (object.class.as_str(), object.fields.get("DefaultValue")) {
            ("IntEntityData", Some(Value::Int32(n))) if *n > 0 => *n as u32,
            _ => return Err(bad("donut count")),
        }
    } else {
        1
    };
    let prompt = prompt(graph, &instance)?;
    let launchers: Vec<Site> = instance
        .iter()
        .filter(|n| n.object.class == LAUNCHER)
        .map(|n| n.site.clone())
        .collect();
    let launcher = match launchers.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        _ => return Err(bad("ambiguous collectible launcher")),
    };
    let reward = if family == Family::DonorCar {
        Some(reward(graph, nodes, &volume.site)?)
    } else {
        None
    };
    if prompt.is_some() == (family == Family::Donut) {
        return Err(bad("collectible prompt"));
    }
    let offer = match prompt {
        Some(_) => Some(offer(graph, &instance, &volume.site, persistence, names)?),
        None => None,
    };
    Ok(Found {
        family,
        id,
        required,
        volume: volume.site.clone(),
        collected: collected.clone(),
        prompt,
        reward,
        offer,
        launcher,
    })
}

/// What a donor car gives: the `AwardedItem` definition GUID of its
/// server-realm `AwardItemTransactionEntityData` (fired by the spot's
/// collected event 905469908 on its input 0xa9392790) and the `HashId` of the
/// persisted `MessageAsset` its `DynamicMessageSenderEntityData` sends when
/// the award reports (output −1157191321 → send 1037321618).
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Reward {
    pub item: [u8; 16],
    pub message: u32,
}

/// The award and message of the donor spot whose volume filter is `volume`:
/// the award whose input event comes from one of the instances that hold the
/// volume filter (the trigger-area or prefab reference).
fn reward<S: crate::graph::Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    volume: &Site,
) -> Result<Reward, Error> {
    let mut awards = vec![];
    for node in nodes.iter().filter(|n| n.object.class == AWARD) {
        for (source, event) in graph.event_sources(&node.site, AWARD_INPUT)? {
            if event == COLLECTED_EVENT
                && volume
                    .parents
                    .iter()
                    .any(|f| f.reference == source.key && f.bus == source.bus)
            {
                awards.push(node);
            }
        }
    }
    let [award] = awards.as_slice() else {
        return Err(bad("donor award"));
    };
    let target = graph.target_field(&award.site, "AwardedItem")?;
    let item = graph.object(&Site {
        key: target.clone(),
        bus: target,
        parents: vec![],
    })?;
    if !item.class.ends_with("ItemData") {
        return Err(bad("donor award item class"));
    }
    let item = item
        .guid
        .ok_or_else(|| bad("donor award item is not exported"))?;
    let mut messages = vec![];
    for node in nodes
        .iter()
        .filter(|n| n.object.class == SENDER && same_instance(&n.site, &award.site))
    {
        if graph
            .event_sources(&node.site, SEND)?
            .iter()
            .any(|(source, event)| *event == AWARD_OUTPUT && source.key == award.site.key)
        {
            messages.push(node);
        }
    }
    let [sender] = messages.as_slice() else {
        return Err(bad("donor message sender"));
    };
    let target = graph.target_field(&sender.site, "MessageAsset")?;
    let asset = graph.object(&Site {
        key: target.clone(),
        bus: target,
        parents: vec![],
    })?;
    let persisted = matches!(asset.fields.get("Persisted"), Some(Value::Bool(true)));
    let hash = match asset.fields.get("HashId") {
        Some(Value::Int32(n)) => *n as u32,
        Some(Value::UInt32(n)) => *n,
        _ => return Err(bad("donor message hash")),
    };
    if asset.class != "MessageAsset" || !persisted {
        return Err(bad("donor message asset"));
    }
    Ok(Reward {
        item,
        message: hash,
    })
}

/// The counter notification of one family parent scene's composition.
pub(crate) fn counter<S: crate::graph::Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
) -> Result<Option<Site>, Error> {
    let mut found = vec![];
    for node in nodes.iter().filter(|n| n.object.class == COUNTER) {
        for property in graph.link_targets(&node.site, COUNTER_PROPERTY)? {
            if graph.object(&property.site)?.class != PROPERTY {
                continue;
            }
            let mut grouped = false;
            for group in nodes.iter().filter(|n| n.object.class == GROUP) {
                grouped |= graph
                    .link_targets(&group.site, GROUP_PROPERTY)?
                    .iter()
                    .any(|t| t.site == property.site);
            }
            if grouped {
                found.push(node.site.clone());
            }
        }
    }
    match found.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one.clone())),
        _ => Err(bad("ambiguous collectible counter")),
    }
}

/// `vehiclespeedchecklogic` as installed: `CompareFloat` A is the channel
/// speed times itself (`MathOp` Multiply) and B the car's velocity dotted with
/// itself (`VectorMathOp` Dot of `RaceVehiclePhysicsQuery` Velocity); GREATER
/// sets the Boolean, LESS_EQUAL clears it; the Boolean's `CompareBool` true
/// adds the participant to the channel's set and false removes it. Any other
/// wiring is refused, so [`Offer`] semantics stay the authored ones.
pub(crate) fn speed_check<S: crate::graph::Source>(
    graph: &mut Graph<S>,
    logic: &str,
) -> Result<(), Error> {
    const A: u32 = 177_636;
    const B: u32 = 177_639;
    const MATH_OUT: u32 = 193_453_899;
    const MATH_IN: [u32; 2] = [193_450_866, 193_450_867];
    const DOT_OUT: u32 = -2_106_434_364i32 as u32;
    const DOT_IN: [u32; 2] = [-1_882_417_649i32 as u32, -1_993_058_836i32 as u32];
    const VELOCITY: u32 = 0x4aa8_68cf;
    const BOOL_OUT: u32 = 225_375_086;
    const COMPARE_IN: u32 = 2_088_812_747;
    const GREATER: u32 = 193_445_336;
    const LESS_OR_EQUAL: u32 = 2_088_725_063;
    const SET_TRUE: u32 = -1_541_066_415i32 as u32;
    const SET_FALSE: u32 = 668_205_626;
    const TRUE: u32 = -1_433_512_622i32 as u32;
    const FALSE: u32 = -81_881_639i32 as u32;
    const ADD: u32 = -1_657_392_005i32 as u32;
    const REMOVE: u32 = -772_017_604i32 as u32;
    let nodes = graph.read(Site::root(logic))?;
    let one = |class: &str| -> Result<Site, Error> {
        let found: Vec<_> = nodes.iter().filter(|n| n.object.class == class).collect();
        match found.as_slice() {
            [n] => Ok(n.site.clone()),
            _ => Err(bad("speed-check logic shape")),
        }
    };
    let compare = one("CompareFloatEntityData")?;
    let multiply = one("MathOpEntityData")?;
    let dot = one("VectorMathOpEntityData")?;
    let query = one("RaceVehiclePhysicsQueryEntityData")?;
    let boolean = one("BoolEntityData")?;
    let test = one("CompareBoolEntityData")?;
    let accessor = one("ParticipantSetAccessorEntityData")?;
    let channel = one("LinkedSchematicChannelReferenceEntityData")?;
    let from = |graph: &mut Graph<S>, site: &Site, port: u32| -> Result<(Site, u32), Error> {
        match graph.property_sources(site, port)?.as_slice() {
            [e] => Ok((e.site.clone(), e.port)),
            _ => Err(bad("speed-check logic input")),
        }
    };
    let fields = |graph: &mut Graph<S>, site: &Site| graph.object(site).map(|o| o.fields);
    let ops = fields(graph, &multiply)?;
    let multiplies = matches!(ops.get("Operators").and_then(Value::as_array),
        Some([op]) if op.as_enum_name() == Some("MathOp_Multiply"));
    let dots = fields(graph, &dot)?
        .get("MathOperator")
        .and_then(Value::as_enum_name)
        == Some("VectorMathOp_Dot");
    let mut wired = multiplies
        && dots
        && from(graph, &compare, A)? == (multiply.clone(), MATH_OUT)
        && from(graph, &compare, B)? == (dot.clone(), DOT_OUT)
        && from(graph, &test, COMPARE_IN)? == (boolean.clone(), BOOL_OUT);
    for port in MATH_IN {
        wired &= from(graph, &multiply, port)? == (channel.clone(), SPEED_INPUT);
    }
    for port in DOT_IN {
        wired &= from(graph, &dot, port)? == (query.clone(), VELOCITY);
    }
    let fired = |graph: &mut Graph<S>, target: &Site, event: u32, source: &Site, out: u32| {
        graph.event_sources(target, event).map(|s| {
            s.iter()
                .any(|(site, e)| site.key == source.key && *e == out)
        })
    };
    wired = wired
        && fired(graph, &boolean, SET_TRUE, &compare, GREATER)?
        && fired(graph, &boolean, SET_FALSE, &compare, LESS_OR_EQUAL)?
        && fired(graph, &accessor, ADD, &test, TRUE)?
        && fired(graph, &accessor, REMOVE, &test, FALSE)?
        && !fired(graph, &accessor, ADD, &test, FALSE)?
        && !fired(graph, &boolean, SET_TRUE, &compare, LESS_OR_EQUAL)?;
    if !wired {
        return Err(bad("speed-check logic wiring"));
    }
    Ok(())
}

/// The spot participant logics (E1285 creations).
pub const MESSAGE_LOGIC: &str = "gameplay/collectibles/collectiblesmessagelogic";
pub const HUD_LOGIC: &str = "gameplay/collectibles/collectibleshudlogic";

/// Whether `site` lies in the prefab instance holding `volume`: the instance
/// itself or a prefab nested in it.
fn in_instance(site: &Site, volume: &Site) -> bool {
    let n = volume.parents.len();
    site.parents.len() >= n
        && site.parents[..n] == volume.parents[..]
        && match site.parents.get(n) {
            None => site.bus == volume.bus,
            Some(frame) => frame.bus == volume.bus,
        }
}

/// How long `collectiblesmessagelogic` lives: the one delay its root's start
/// event starts that clears the logic's spawn Boolean (the 0.5 s delay; the
/// 20 s auto-start delay is its fallback).
pub(crate) fn message_seconds<S: crate::graph::Source>(
    graph: &mut Graph<S>,
    logic: &str,
) -> Result<f32, Error> {
    const ROOT_STARTED: u32 = -1_635_202_463i32 as u32;
    const START: u32 = 5_862_146;
    const OUT: u32 = 193_453_899;
    const SET_FALSE: u32 = 668_205_626;
    let nodes = graph.read(Site::root(logic))?;
    let roots: Vec<_> = nodes
        .iter()
        .filter(|n| n.object.class == "ParticipantLogicEntityData")
        .collect();
    let [root] = roots.as_slice() else {
        return Err(bad("message logic root"));
    };
    let booleans: Vec<_> = nodes
        .iter()
        .filter(|n| n.object.class == "BoolEntityData")
        .collect();
    let [boolean] = booleans.as_slice() else {
        return Err(bad("message logic Boolean"));
    };
    let clears = graph.event_sources(&boolean.site, SET_FALSE)?;
    let mut found = vec![];
    for delay in nodes.iter().filter(|n| n.object.class == "DelayEntityData") {
        let started = graph
            .event_sources(&delay.site, START)?
            .iter()
            .any(|(s, e)| s.key == root.site.key && *e == ROOT_STARTED);
        let clearing = clears
            .iter()
            .any(|(s, e)| s.key == delay.site.key && *e == OUT);
        if started && clearing {
            found.push(delay);
        }
    }
    match found.as_slice() {
        [d] => match d.object.fields.get("Delay") {
            Some(Value::Float32(s)) if s.is_finite() && (0. ..=600.).contains(s) => Ok(*s),
            _ => Err(bad("message logic delay")),
        },
        _ => Err(bad("message logic delay")),
    }
}

/// The cinematic result delay: the one `Delay` of `vistaparticipantlogic`,
/// which both cinematic game modes spawn.
pub(crate) fn cinematic_seconds<S: crate::graph::Source>(
    graph: &mut Graph<S>,
) -> Result<f32, Error> {
    for mode in CINEMATIC_MODES {
        let nodes = graph.read(Site::root(mode))?;
        let mut spawns = false;
        for node in nodes
            .iter()
            .filter(|n| n.object.class == "ParticipantLogicSpawnerEntityData")
        {
            spawns |= graph.target_field(&node.site, "ParticipantLogicBlueprint")?
                == (CINEMATIC_LOGIC.to_owned(), 0);
        }
        if !spawns {
            return Err(bad("cinematic game mode does not spawn the vista logic"));
        }
    }
    let nodes = graph.read(Site::root(CINEMATIC_LOGIC))?;
    let delays: Vec<_> = nodes
        .iter()
        .filter(|n| n.object.class == "DelayEntityData")
        .collect();
    match delays.as_slice() {
        [d] => match d.object.fields.get("Delay") {
            Some(Value::Float32(s)) if s.is_finite() && (0. ..=600.).contains(s) => Ok(*s),
            _ => Err(bad("cinematic result delay")),
        },
        _ => Err(bad("cinematic result delay")),
    }
}

impl AssetIndex {
    /// Resolve every collectible spot and family counter in the startup
    /// scenes. A spot whose wiring differs from the installed prefabs fails
    /// preparation rather than being skipped.
    pub fn collectibles(&mut self) -> Result<Content, Error> {
        let donuts = self.scoring_donuts(DONUT_LOGIC)?;
        let rules = self.identity.scenes.clone();
        let startup = self.startup_entries(&rules.level)?;
        let mut graph = Graph::new(&mut self.assets);
        let roots = scene_roots(&mut graph, &rules.level, &startup)?;
        let order: Vec<String> = std::iter::once(rules.level.to_lowercase())
            .chain(startup.iter().map(|e| e.name.to_lowercase()))
            .filter(|name| roots.contains_key(name))
            .collect();
        let mut scenes = SceneLookup {
            roots: roots.clone(),
            rules: &rules,
            endpoints: BTreeMap::new(),
            loaded: BTreeSet::new(),
        };
        let mut spots = vec![];
        let mut places = vec![];
        let mut parents = BTreeSet::new();
        for name in &order {
            let root = roots[name].clone();
            let nodes = graph.read(root.clone())?;
            for node in nodes.iter().filter(|n| n.object.class == VOLUME_FILTER) {
                let Some(family) = Family::of_prefab(&node.site.key.0) else {
                    continue;
                };
                let found = resolve(&mut graph, &nodes, node, family, PERSISTENCE)?;
                let (scene_key, serializer) = scenes.endpoint(&mut graph, &found.volume)?;
                let volume = Endpoint {
                    scene_key,
                    serializer,
                };
                let (scene_key, serializer) = scenes.endpoint(&mut graph, &found.collected)?;
                let collected = Endpoint {
                    scene_key,
                    serializer,
                };
                let prompt = match &found.prompt {
                    Some(site) => {
                        let (scene_key, serializer) = scenes.endpoint(&mut graph, site)?;
                        Some(Endpoint {
                            scene_key,
                            serializer,
                        })
                    }
                    None => None,
                };
                let offer = match &found.offer {
                    Some(o) => {
                        let (scene_key, serializer) =
                            scenes.endpoint(&mut graph, &o.notification)?;
                        Some(Offer {
                            notification: Endpoint {
                                scene_key,
                                serializer,
                            },
                            speed: o.speed,
                            until_collected: o.until_collected,
                        })
                    }
                    None => None,
                };
                let launcher = match &found.launcher {
                    Some(site) => {
                        let (scene_key, serializer) = scenes.endpoint(&mut graph, site)?;
                        Some(Endpoint {
                            scene_key,
                            serializer,
                        })
                    }
                    None => None,
                };
                if let Some(parent) = root.parents.last() {
                    parents.insert((parent.bus.0.clone(), family));
                }
                if spots.len() >= MAX_SPOTS {
                    return Err(bad("collectible bound"));
                }
                places.push((spots.len(), name.clone(), found.volume.clone()));
                spots.push(Spot {
                    family: found.family,
                    key: key(&found.id),
                    id: found.id,
                    required: found.required,
                    volume,
                    collected,
                    prompt,
                    reward: found.reward,
                    offer,
                    logics: SpotLogics::default(),
                    launcher,
                    mode: None,
                });
            }
        }
        if spots.iter().any(|s| s.offer.is_some()) {
            speed_check(&mut graph, SPEED_CHECK)?;
        }
        let cinematic_seconds = if spots
            .iter()
            .any(|s| matches!(s.family, Family::Vista | Family::Urbex))
        {
            Some(cinematic_seconds(&mut graph)?)
        } else {
            None
        };
        let mut counters = vec![];
        for name in &order {
            let families: Vec<Family> = parents
                .iter()
                .filter(|(parent, _)| parent == name)
                .map(|(_, f)| *f)
                .collect();
            let [family] = families.as_slice() else {
                if families.len() > 1 {
                    return Err(bad("collectible families share a parent scene"));
                }
                continue;
            };
            let family = *family;
            let nodes = graph.read(roots[name].clone())?;
            let Some(site) = counter(&mut graph, &nodes)? else {
                return Err(bad("collectible family counter missing"));
            };
            let (scene_key, serializer) = scenes.endpoint(&mut graph, &site)?;
            // The collected count is a per-player notification. The total is
            // a separate replicated integer driven by the group's key count.
            let mut totals = vec![];
            for node in nodes
                .iter()
                .filter(|n| n.object.class == "SyncedIntEntityData")
            {
                let sources = graph.property_sources(&node.site, 5_862_146)?;
                if let [source] = sources.as_slice()
                    && source.port == 144_257_352
                    && graph.object(&source.site)?.class == GROUP
                {
                    totals.push(scenes.endpoint(&mut graph, &node.site)?);
                }
            }
            let [(total_scene, total_serializer)] = totals.as_slice() else {
                return Err(bad("collectible family total missing or ambiguous"));
            };
            counters.push(Counter {
                family,
                total: Some(Endpoint {
                    scene_key: *total_scene,
                    serializer: *total_serializer,
                }),
                endpoint: Endpoint {
                    scene_key,
                    serializer,
                },
            });
        }
        let message_seconds = if spots.is_empty() {
            None
        } else {
            Some(message_seconds(&mut graph, MESSAGE_LOGIC)?)
        };
        self.spot_logics(&mut spots, &places, &startup)?;
        for spot in &mut spots {
            if let Some(launcher) = spot.launcher {
                spot.mode = Some(self.launched_mode(launcher)?);
            }
        }
        let donut = match donuts.as_slice() {
            [] if !spots.iter().any(|s| s.family == Family::Donut) => None,
            [one] => Some(one.configuration),
            _ => return Err(bad("donut participant logic query")),
        };
        let content = Content {
            spots,
            counters,
            donut,
            cinematic_seconds,
            message_seconds,
        };
        content.validate()?;
        Ok(content)
    }
}

impl AssetIndex {
    /// Each spot's participant logics: the one spawner of the blueprint in
    /// the spot's prefab instance (or a prefab nested in it), its layout under
    /// the build rules with every channel reference bound to the spot scene's
    /// serializers, and the spawner's embedded bus (the creation sub-ID).
    /// Every spot spawns `collectiblesmessagelogic`; prompt spots also the
    /// speed check and the collectibles HUD logic. Missing or ambiguous
    /// spawners fail preparation.
    fn spot_logics(
        &mut self,
        spots: &mut [Spot],
        places: &[(usize, String, Site)],
        startup: &[crate::world::StartupEntry],
    ) -> Result<(), Error> {
        use crate::participant_logic::{Channel, Field, Layout, Owner, Rules, bind, shape};
        use nfs_world::replication::entity::{Kind, creation::Asset};
        let logic_rules = Rules::from_json(&self.identity.participant_logic.to_json())?;
        let scene_rules = self.identity.scenes.clone();
        let blueprints = [MESSAGE_LOGIC, SPEED_CHECK, HUD_LOGIC];
        // Per scene: bundle, catalog and each blueprint's registry reference.
        let mut registry = BTreeMap::new();
        for (_, name, _) in places {
            if registry.contains_key(name) {
                continue;
            }
            let bundle = startup
                .iter()
                .position(|e| {
                    e.kind == crate::world::StartupKind::SubLevel
                        && e.name.eq_ignore_ascii_case(name)
                })
                .and_then(|i| u16::try_from(i + 1).ok())
                .ok_or_else(|| bad("collectible scene bundle is not loaded"))?;
            let catalog = self.catalog(name)?;
            let mut references = BTreeMap::new();
            for blueprint in blueprints {
                if let Ok(reference) = self.reference(name, blueprint) {
                    references.insert(blueprint, reference);
                }
            }
            registry.insert(name.clone(), (bundle, catalog, references));
        }
        let mut graph = Graph::new(&mut self.assets);
        let roots = scene_roots(&mut graph, &scene_rules.level, startup)?;
        let mut scenes = SceneLookup {
            roots: roots.clone(),
            rules: &scene_rules,
            endpoints: BTreeMap::new(),
            loaded: BTreeSet::new(),
        };
        let mut shapes = BTreeMap::new();
        for blueprint in blueprints {
            let nodes = graph.read(Site::root(blueprint))?;
            let (buses, fields) = shape(&nodes, &logic_rules)?;
            let references = graph.links(&fields[0].0, logic_rules.root_channels)?;
            shapes.insert(blueprint, (nodes, buses, fields, references));
        }
        let mut scene_nodes: BTreeMap<String, Vec<Node>> = BTreeMap::new();
        for (index, name, volume) in places {
            if !scene_nodes.contains_key(name) {
                let root = roots
                    .get(name)
                    .ok_or_else(|| bad("collectible scene missing"))?
                    .clone();
                scene_nodes.insert(name.clone(), graph.read(root)?);
            }
            let nodes = &scene_nodes[name];
            let spot = spots
                .get_mut(*index)
                .ok_or_else(|| bad("collectible spot index"))?;
            let (bundle, catalog, references) = &registry[name];
            let wanted: &[&str] = if spot.prompt.is_some() {
                &blueprints
            } else {
                &blueprints[..1]
            };
            for &blueprint in wanted {
                let mut spawners = vec![];
                for node in nodes.iter().filter(|n| {
                    logic_rules.spawners.contains(&n.object.class) && in_instance(&n.site, volume)
                }) {
                    if graph.target_field(&node.site, "ParticipantLogicBlueprint")?
                        == (blueprint.to_owned(), 0)
                    {
                        spawners.push(node.site.clone());
                    }
                }
                let [spawner] = spawners.as_slice() else {
                    return Err(bad(&format!(
                        "{}: missing or ambiguous {blueprint} spawner",
                        spot.id
                    )));
                };
                let (logic_nodes, buses, fields, refs) = &shapes[blueprint];
                let targets = graph.links(spawner, logic_rules.spawner_channels)?;
                let bound = bind(&mut graph, logic_nodes, refs.clone(), targets)?;
                let mut layout_fields = Vec::with_capacity(fields.len());
                for (site, kind) in fields {
                    let channel = match bound.get(site) {
                        Some(target) => {
                            let (content_key, serializer) = scenes.endpoint(&mut graph, target)?;
                            Some(Channel::Scene {
                                content_key,
                                serializer,
                            })
                        }
                        None => None,
                    };
                    if (*kind == Kind::RpcReference) != channel.is_some() {
                        return Err(bad("collectible logic channel layout"));
                    }
                    layout_fields.push(Field {
                        kind: *kind,
                        channel,
                    });
                }
                let reference = references
                    .get(blueprint)
                    .ok_or_else(|| bad(&format!("{blueprint} is not registered in {name}")))?;
                let layout = Layout {
                    asset: Asset {
                        bundle: *bundle,
                        type_id: u16::try_from(reference.class_id)
                            .map_err(|_| bad("collectible logic class ID"))?,
                        local_index: u16::try_from(reference.local_index)
                            .map_err(|_| bad("collectible logic ordinal"))?,
                    },
                    catalog: catalog.clone(),
                    scene_content_key: crate::assets::scene_key(name),
                    owner: Owner::Scene,
                    bus_count: *buses,
                    fields: layout_fields,
                };
                layout.profile()?;
                let logic = SpotLogic {
                    layout,
                    sub_id: scenes.embedded_bus(&mut graph, spawner)?,
                };
                match blueprint {
                    MESSAGE_LOGIC => spot.logics.message = Some(logic),
                    SPEED_CHECK => spot.logics.speed_check = Some(logic),
                    _ => spot.logics.hud = Some(logic),
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
