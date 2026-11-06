// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Gated phone reminders (E1288 story rewards, installed
//! `missionprefabs/reminderswitchgated`). The prefab starts a world-time
//! delay when its gate input becomes true, resets it when the gate drops, and
//! when the delay elapses sets the Boolean that drives the chapter's unique
//! sender. Its duration is the override input when that is connected, else
//! `RandomFloat(1200, 1800)`. Only unconnected overrides are accepted here.
//! The prefab's `ParticipantContextReporter` also resets the delay; what its
//! output reports is not established, so this reader does not model it.
use super::*;
use crate::progression::conditions::{self, Condition, Fact};
use std::collections::BTreeSet;

const PREFAB: &str = "gameplay/progression/missionprefabs/reminderswitchgated";
const SEND: u32 = 1_037_321_618;
/// The prefab's gate input field.
const GATE: u32 = 559_167_455;
/// The prefab's duration override input field.
const OVERRIDE: u32 = 2_021_406_270;
const MAX_REMINDERS: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub struct Reminder {
    pub hash: u32,
    pub manager: usize,
    /// The gate: true while the delay may run.
    pub gate: Condition,
    /// RandomFloat bounds of the delay, in seconds of world time.
    pub min: f32,
    pub max: f32,
}
// The reader accepts finite bounds only, so equality is reflexive.
impl Eq for Reminder {}

impl AssetIndex {
    /// Resolve every selected reminder sender, refusing any other wiring.
    pub fn reminder_messages(
        &mut self,
        selected: &BTreeSet<String>,
    ) -> Result<Vec<Reminder>, Error> {
        if selected.is_empty()
            || selected.len() > MAX_REMINDERS
            || selected.iter().any(|s| s.is_empty() || s.len() > 512)
        {
            return Err(bad("reminder selection bound"));
        }
        let rules = self.identity.progression.clone();
        let bindings = self
            .scene_bindings(GAMEPLAY)?
            .into_iter()
            .filter(|b| b.class == MANAGER)
            .map(|b| ((b.asset.to_lowercase(), b.object), b.serializer))
            .collect();
        let mut graph = Graph::new(&mut self.assets);
        let nodes = graph.read(Site::root(&rules.main))?;
        let world = graph.read(Site::root(GAMEPLAY))?;
        let prefab = graph.read(Site::root(PREFAB))?;
        let (min, max) = delay(&prefab)?;
        read(
            &mut graph,
            &nodes,
            &world,
            &bindings,
            rules.ports["stable_id"],
            selected,
            (min, max),
        )
    }
}

/// The prefab's delay policy and random bounds, checked once.
fn delay(prefab: &[Node]) -> Result<(f32, f32), Error> {
    let of = |class: &'static str| prefab.iter().filter(move |n| n.object.class == class);
    let [delay] = of("DelayEntityData").collect::<Vec<_>>()[..] else {
        return Err(bad("reminder prefab delay count"));
    };
    let fields = &delay.object.fields;
    if fields.get("TimeDeltaType").and_then(Value::as_enum_name) != Some("TimeDeltaType_World")
        || fields.get("Realm").and_then(Value::as_enum_name) != Some("Realm_Server")
        || fields.get("AutoStart").and_then(Value::as_bool) != Some(false)
        || fields.get("RunOnce").and_then(Value::as_bool) != Some(false)
        || fields.get("RemoveDuplicateEvents").and_then(Value::as_bool) != Some(true)
    {
        return Err(bad("reminder prefab delay policy"));
    }
    let [random] = of("RandomFloatEntityData").collect::<Vec<_>>()[..] else {
        return Err(bad("reminder prefab random count"));
    };
    let fields = &random.object.fields;
    let (Some(Value::Float32(min)), Some(Value::Float32(max))) =
        (fields.get("Min"), fields.get("Max"))
    else {
        return Err(bad("reminder prefab random bounds"));
    };
    if fields.get("TrueRandom").and_then(Value::as_bool) != Some(false)
        || !min.is_finite()
        || !max.is_finite()
        || !(0. ..=*max).contains(min)
        || *max > 7200.
    {
        return Err(bad("reminder prefab random policy"));
    }
    Ok((*min, *max))
}

fn read<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    world: &[Node],
    bindings: &BTreeMap<Key, usize>,
    stable: u32,
    selected: &BTreeSet<String>,
    (min, max): (f32, f32),
) -> Result<Vec<Reminder>, Error> {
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
            return Err(bad("reminder sender has additional state"));
        }
        let bus = graph.source.object(&node.site.bus)?;
        for row in bus
            .fields
            .get("EventConnections")
            .and_then(Value::as_array)
            .ok_or_else(|| bad("reminder event table"))?
        {
            let target = row
                .as_fields()
                .and_then(|f| f.get("Target"))
                .and_then(Value::as_pointer)
                .ok_or_else(|| bad("reminder event target"))?;
            if graph.source.target(&node.site.bus.0, target)?.as_ref() == Some(&node.site.key) {
                return Err(bad("reminder sender has event input"));
            }
        }
        // The sender's only input is the reminder prefab's SendMessage output.
        let sources = graph.property_sources(&node.site, SEND)?;
        let [reference] = sources.as_slice() else {
            return Err(bad("reminder sender input count"));
        };
        let object = graph.object(&reference.site)?;
        if object.class != "LogicPrefabReferenceObjectData"
            || reference.port != SEND
            || graph.target_field(&reference.site, "Blueprint")?.0 != PREFAB
        {
            return Err(bad(
                "reminder sender is not driven by the gated reminder prefab",
            ));
        }
        if !graph
            .property_sources(&reference.site, OVERRIDE)?
            .is_empty()
        {
            return Err(bad("reminder duration override is not modelled"));
        }
        let gate = graph.input(&reference.site, GATE)?;
        let gate = conditions::from_endpoint(graph, gate, stable, world, bindings)?;
        if gate.facts().any(|f| {
            !matches!(
                f,
                Fact::Active(_) | Fact::Completed(_) | Fact::MessageRead { .. }
            )
        }) {
            return Err(bad("reminder gate reads unsupported state"));
        }
        let message = graph.source.object(&asset)?;
        if message.class != "MessageAsset"
            || message.fields.get("Persisted") != Some(&Value::Bool(true))
        {
            return Err(bad("reminder must be a durable message"));
        }
        let reminder = Reminder {
            hash: bits32(
                message
                    .fields
                    .get("HashId")
                    .ok_or_else(|| bad("reminder hash"))?,
            )?,
            manager: sender_manager(graph, &node.site, world, bindings)?,
            gate,
            min,
            max,
        };
        if found.insert(asset.0, reminder).is_some() {
            return Err(bad("reminder has multiple senders"));
        }
    }
    if found.keys().cloned().collect::<BTreeSet<_>>() != *selected {
        return Err(bad("selected reminder missing"));
    }
    Ok(found.into_values().collect())
}
