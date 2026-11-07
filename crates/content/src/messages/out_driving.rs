// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Unique invitations sent after a span of driving
//! (`missionprefabs/isoutdrivingmessagesender`, E1288 story-save 3.5). The
//! prefab ANDs an objective's `IsActive` with the progression's "out driving"
//! input; the AND's rising edge starts a world-time delay (30 s installed), its
//! falling edge resets the delay and clears the latch, and the elapsed delay
//! sets the Boolean that drives the chapter's unique sender. "Out driving" is
//! `missionprefabs/isoutdriving`: a `ParticipantProviderStateReporter.InState`
//! whose state link resolves, through the progression channel, to the
//! participant state machine's "Alive State" (installed
//! `layer0_participantstatemachine_schematic`). Any other wiring is refused.
use super::*;
use std::collections::BTreeSet;

const PREFAB: &str = "gameplay/progression/missionprefabs/isoutdrivingmessagesender";
const DRIVING: &str = "gameplay/progression/missionprefabs/isoutdriving";
const SEND: u32 = 1_037_321_618;
/// RaceObjective `IsActive`.
const IS_ACTIVE: u32 = 1_010_522_579;
/// The prefab's objective input (fed by the objective's `IsActive`).
const OBJECTIVE_INPUT: u32 = 2_066_757_620;
/// The prefab's out-driving input (fed by the chapter interface).
const DRIVING_INPUT: u32 = (-932_910_536i32) as u32;
/// `ParticipantProviderStateReporter.InState` and its `State` link.
const IN_STATE: u32 = 1_651_923_989;
const STATE: u32 = 230_748_402;
const ALIVE: &str = "Alive State";
const AND_INPUTS: [u32; 2] = [193_450_867, 193_450_864];
const VALUE: u32 = 225_375_086;
const MAX_SENDERS: usize = 16;

/// One out-driving sender: `hash` on `manager` once `objective` has been
/// active while the participant drove for `seconds` of world time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutDriving {
    pub objective: u64,
    pub seconds: f32,
    pub hash: u32,
    pub manager: usize,
}
// The reader accepts finite durations only, so equality is reflexive.
impl Eq for OutDriving {}

impl AssetIndex {
    /// Resolve every selected out-driving sender, refusing any other wiring.
    pub fn out_driving_messages(
        &mut self,
        selected: &BTreeSet<String>,
    ) -> Result<Vec<OutDriving>, Error> {
        if selected.is_empty()
            || selected.len() > MAX_SENDERS
            || selected.iter().any(|s| s.is_empty() || s.len() > 512)
        {
            return Err(bad("out-driving selection bound"));
        }
        let rules = self.identity.progression.clone();
        let level = self.identity.scenes.level.clone();
        let startup = self.startup_entries(&level)?;
        let bindings = self
            .scene_bindings(GAMEPLAY)?
            .into_iter()
            .filter(|b| b.class == MANAGER)
            .map(|b| ((b.asset.to_lowercase(), b.object), b.serializer))
            .collect();
        let mut graph = Graph::new(&mut self.assets);
        let roots = crate::graph::scenes::scene_roots(&mut graph, &level, &startup)?;
        let scene = roots
            .get(&rules.scene)
            .ok_or_else(|| bad("out-driving scene not loaded"))?
            .clone();
        let (nodes, aliases) = crate::participant_logic::context(
            &mut graph,
            scene,
            &rules.main,
            rules.ports["root_channels"],
            rules.ports["spawner_channels"],
        )?;
        let world = graph.read(Site::root(GAMEPLAY))?;
        let prefab = graph.read(Site::root(PREFAB))?;
        let seconds = delay(&mut graph, &prefab)?;
        read(
            &mut graph,
            &nodes,
            &world,
            &bindings,
            &aliases,
            rules.ports["stable_id"],
            selected,
            seconds,
        )
    }
}

fn one<'a>(nodes: &'a [Node], class: &str) -> Result<&'a Node, Error> {
    let found: Vec<_> = nodes.iter().filter(|n| n.object.class == class).collect();
    match found.as_slice() {
        [node] => Ok(node),
        _ => Err(bad(&format!("out-driving prefab {class} count"))),
    }
}

/// The prefab's shape and its delay in seconds of world time.
fn delay<S: Source>(graph: &mut Graph<S>, prefab: &[Node]) -> Result<f32, Error> {
    use nfs_world::scoring::nodes;
    let and = one(prefab, "AndEntityData")?;
    let latch = one(prefab, "BoolEntityData")?;
    let compare = one(prefab, "CompareBoolEntityData")?;
    let delay = one(prefab, "DelayEntityData")?;
    let root = Site::root(PREFAB);
    let interface = Site {
        key: graph.target_field(&root, "Interface")?,
        ..root
    };
    let int = |node: &Node, field| node.object.fields.get(field).and_then(|v| bits32(v).ok());
    let flag = |node: &Node, field| node.object.fields.get(field).and_then(Value::as_bool);
    if int(and, "InputCount") != Some(2)
        || flag(latch, "DefaultValue") != Some(false)
        || flag(compare, "TriggerOnPropertyChange") != Some(true)
        || flag(compare, "TriggerOnStart") != Some(false)
        || delay
            .object
            .fields
            .get("TimeDeltaType")
            .and_then(Value::as_enum_name)
            != Some("TimeDeltaType_World")
        || flag(delay, "AutoStart") != Some(false)
        || flag(delay, "RunOnce") != Some(false)
        || flag(delay, "RemoveDuplicateEvents") != Some(true)
    {
        return Err(bad("out-driving prefab policy"));
    }
    let Some(Value::Float32(seconds)) = delay.object.fields.get("Delay") else {
        return Err(bad("out-driving prefab duration"));
    };
    if !seconds.is_finite() || *seconds <= 0. || *seconds > 600. {
        return Err(bad("out-driving prefab duration bound"));
    }
    let property = |graph: &mut Graph<S>, site: &Site, port| -> Result<(Site, u32), Error> {
        let sources = graph.property_sources(site, port)?;
        match sources.as_slice() {
            [source] => Ok((source.site.clone(), source.port)),
            _ => Err(bad("out-driving prefab property input")),
        }
    };
    let events = |graph: &mut Graph<S>, site: &Site, event| graph.event_sources(site, event);
    if property(graph, &compare.site, nodes::BOOL)? != (and.site.clone(), nodes::OUT)
        || property(graph, &and.site, AND_INPUTS[0])? != (interface.clone(), DRIVING_INPUT)
        || property(graph, &and.site, AND_INPUTS[1])? != (interface.clone(), OBJECTIVE_INPUT)
        || property(graph, &interface, SEND)? != (latch.site.clone(), VALUE)
        || events(graph, &delay.site, nodes::IN)? != [(compare.site.clone(), nodes::ON_TRUE)]
        || events(graph, &delay.site, nodes::RESET)? != [(compare.site.clone(), nodes::ON_FALSE)]
        || events(graph, &latch.site, nodes::SET_TRUE)? != [(delay.site.clone(), nodes::OUT)]
        || events(graph, &latch.site, nodes::SET_FALSE)?
            != [(compare.site.clone(), nodes::ON_FALSE)]
    {
        return Err(bad("out-driving prefab wiring"));
    }
    Ok(*seconds)
}

#[allow(clippy::too_many_arguments)]
fn read<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    world: &[Node],
    bindings: &BTreeMap<Key, usize>,
    aliases: &BTreeMap<Site, Site>,
    stable: u32,
    selected: &BTreeSet<String>,
    seconds: f32,
) -> Result<Vec<OutDriving>, Error> {
    let mut found = BTreeMap::new();
    for node in nodes
        .iter()
        .filter(|n| n.object.class == "UniqueMessageSenderEntityData")
    {
        let asset = graph.target_field(&node.site, "MessageAsset")?;
        if !selected.contains(&asset.0) {
            continue;
        }
        if node.object.fields.get("HasMessageRestrictor") != Some(&Value::Bool(false))
            || node.object.fields.get("SendMessage") != Some(&Value::Bool(false))
            || graph.input_ports(&node.site)? != [SEND]
        {
            return Err(bad("out-driving sender has additional state"));
        }
        let bus = graph.source.object(&node.site.bus)?;
        for row in bus
            .fields
            .get("EventConnections")
            .and_then(Value::as_array)
            .ok_or_else(|| bad("out-driving event table"))?
        {
            let target = row
                .as_fields()
                .and_then(|f| f.get("Target"))
                .and_then(Value::as_pointer)
                .ok_or_else(|| bad("out-driving event target"))?;
            if graph.source.target(&node.site.bus.0, target)?.as_ref() == Some(&node.site.key) {
                return Err(bad("out-driving sender has event input"));
            }
        }
        // The sender's only input is the out-driving prefab's SendMessage.
        let sources = graph.property_sources(&node.site, SEND)?;
        let [reference] = sources.as_slice() else {
            return Err(bad("out-driving sender input count"));
        };
        if graph.object(&reference.site)?.class != "LogicPrefabReferenceObjectData"
            || reference.port != SEND
            || graph.target_field(&reference.site, "Blueprint")?.0 != PREFAB
        {
            return Err(bad("out-driving sender is not driven by its prefab"));
        }
        // Objective input: exactly one RaceObjective's IsActive.
        let objective = graph.input(&reference.site, OBJECTIVE_INPUT)?;
        if objective.port != IS_ACTIVE
            || graph.object(&objective.site)?.class != "RaceObjectiveEntityData"
        {
            return Err(bad("out-driving objective input"));
        }
        // Driving input: the isoutdriving prefab's state reporter.
        let driving = graph.input(&reference.site, DRIVING_INPUT)?;
        if driving.port != IN_STATE
            || driving.site.bus.0 != DRIVING
            || graph.object(&driving.site)?.class != "ParticipantProviderStateReporterEntityData"
        {
            return Err(bad(
                "out-driving input is not the isoutdriving state reporter",
            ));
        }
        let states = crate::participant_logic::links(
            graph,
            &driving.site,
            STATE,
            aliases,
            &mut BTreeSet::new(),
        )?;
        let [state] = states.as_slice() else {
            return Err(bad("out-driving state link count"));
        };
        if graph
            .object(&state.site)?
            .fields
            .get("DebugId")
            .and_then(Value::as_str)
            != Some(ALIVE)
        {
            return Err(bad("out-driving state is not the Alive State"));
        }
        let message = graph.source.object(&asset)?;
        if message.class != "MessageAsset"
            || message.fields.get("Persisted") != Some(&Value::Bool(true))
        {
            return Err(bad("out-driving message must be durable"));
        }
        let sender = OutDriving {
            objective: crate::chapter_notifications::stable(graph, stable, &objective.site)?,
            seconds,
            hash: bits32(
                message
                    .fields
                    .get("HashId")
                    .ok_or_else(|| bad("out-driving hash"))?,
            )?,
            manager: sender_manager(graph, &node.site, world, bindings)?,
        };
        if found.insert(asset.0, sender).is_some() {
            return Err(bad("out-driving message has multiple senders"));
        }
    }
    if found.keys().cloned().collect::<BTreeSet<_>>() != *selected {
        return Err(bad("selected out-driving sender missing"));
    }
    Ok(found.into_values().collect())
}

#[cfg(test)]
mod tests;
