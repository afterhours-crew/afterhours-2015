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

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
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
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Counter {
    pub family: Family,
    /// The family's `IntParticipantPropertyClientNotification`.
    pub endpoint: Endpoint,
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
            {
                return Err(bad("collectible spot"));
            }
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
    let reward = if family == Family::DonorCar {
        Some(reward(graph, nodes, &volume.site)?)
    } else {
        None
    };
    if prompt.is_some() == (family == Family::Donut) {
        return Err(bad("collectible prompt"));
    }
    Ok(Found {
        family,
        id,
        required,
        volume: volume.site.clone(),
        collected: collected.clone(),
        prompt,
        reward,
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
                if let Some(parent) = root.parents.last() {
                    parents.insert((parent.bus.0.clone(), family));
                }
                if spots.len() >= MAX_SPOTS {
                    return Err(bad("collectible bound"));
                }
                spots.push(Spot {
                    family: found.family,
                    key: key(&found.id),
                    id: found.id,
                    required: found.required,
                    volume,
                    collected,
                    prompt,
                    reward: found.reward,
                });
            }
        }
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
            counters.push(Counter {
                family,
                endpoint: Endpoint {
                    scene_key,
                    serializer,
                },
            });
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
        };
        content.validate()?;
        Ok(content)
    }
}

#[cfg(test)]
mod tests;
