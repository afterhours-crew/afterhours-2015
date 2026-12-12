// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Gated phone reminders (E1288 story rewards, installed
//! `missionprefabs/reminderswitchgated`). The prefab starts a world-time
//! delay when its gate input becomes true, resets it when the gate drops, and
//! when the delay elapses sets the Boolean that drives the chapter's unique
//! sender. Its duration is the override input when that is connected, else
//! `RandomFloat(1200, 1800)`. Only unconnected overrides are accepted here.
//!
//! The prefab's `ParticipantContextReporter` also resets the delay: its
//! context-match output (`-555819444`, canonical
//! `nfs_world::scoring::interpreter::CONTEXT_MATCH`) drives a CompareBool whose
//! OnTrue is `Delay.Reset`, and its `DetailsReferer` link (`109263670`) is the
//! instance's link, which every installed chapter wires to the objective's own
//! referer (E1288 story-save 3.3: build01 #17 -> #63 = Obj04's result reporter
//! #97, #19 -> #61 = Obj05, speed01 #11 -> #102 = Obj1). The reminder therefore
//! carries that objective's result-rule categories; the session cancels the
//! delay when its participant is held by a game mode carrying all of them.
use super::*;
use crate::progression::conditions::{self, Condition, Fact};
use std::collections::BTreeSet;

const PREFAB: &str = "gameplay/progression/missionprefabs/reminderswitchgated";
const SEND: u32 = 1_037_321_618;
/// The prefab's gate input field.
const GATE: u32 = 559_167_455;
/// The prefab's duration override input field.
const OVERRIDE: u32 = 2_021_406_270;
/// The `DetailsReferer` link of the context reporter and the prefab output.
const DETAILS: u32 = 109_263_670;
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
    /// The objective whose result rule links the same `DetailsReferer`.
    pub objective: u64,
    /// That rule's categories: the context reporter matches a participant
    /// held by a game mode carrying all of them.
    pub categories: BTreeSet<u32>,
}

/// A reminder before its context: the instance's `DetailsReferer`.
struct Read {
    reminder: Reminder,
    referer: Key,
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
        let (min, max) = delay(&mut graph, &prefab)?;
        let found = read(
            &mut graph,
            &nodes,
            &world,
            &bindings,
            rules.ports["stable_id"],
            selected,
            (min, max),
        )?;
        drop(graph);
        // The result rules of every objective a gate reads as active; each
        // reminder takes the one rule that links its own referer.
        let objectives: BTreeSet<u64> = found
            .iter()
            .flat_map(|r| r.reminder.gate.facts())
            .filter_map(|f| match f {
                Fact::Active(id) => Some(id),
                _ => None,
            })
            .collect();
        let rules = self.objective_results(&objectives)?;
        contexts(found, &rules)
    }
}

/// Give each reminder the objective and categories of the one result rule
/// that links the same `DetailsReferer`; refuse a reminder without one, or
/// whose gate does not read that objective as active.
fn contexts(
    found: Vec<Read>,
    rules: &[crate::progression::results::Completion],
) -> Result<Vec<Reminder>, Error> {
    found
        .into_iter()
        .map(
            |Read {
                 mut reminder,
                 referer,
             }| {
                let matching: Vec<_> = rules.iter().filter(|r| r.details == referer).collect();
                let [rule] = matching.as_slice() else {
                    return Err(bad("reminder referer matches no single objective result"));
                };
                if !reminder
                    .gate
                    .facts()
                    .any(|f| f == Fact::Active(rule.objective))
                {
                    return Err(bad("reminder gate does not read its objective"));
                }
                reminder.objective = rule.objective;
                reminder.categories = rule.categories.clone();
                Ok(reminder)
            },
        )
        .collect()
}

/// The prefab's delay policy and random bounds, checked once, and its
/// context reset: one `ParticipantContextReporter` whose referer link is the
/// prefab's `DetailsReferer` output and whose context match drives a
/// CompareBool that resets the delay on true.
fn delay<S: Source>(graph: &mut Graph<S>, prefab: &[Node]) -> Result<(f32, f32), Error> {
    use nfs_world::scoring::{interpreter::CONTEXT_MATCH, nodes};
    let of = |class: &'static str| prefab.iter().filter(move |n| n.object.class == class);
    let [delay] = of("DelayEntityData").collect::<Vec<_>>()[..] else {
        return Err(bad("reminder prefab delay count"));
    };
    let [reporter] = of("ParticipantContextReporterEntityData").collect::<Vec<_>>()[..] else {
        return Err(bad("reminder prefab context reporter count"));
    };
    let links = graph.link_targets(&reporter.site, DETAILS)?;
    let [link] = links.as_slice() else {
        return Err(bad("reminder context reporter referer link"));
    };
    if link.port != DETAILS || graph.object(&link.site)?.class != "InterfaceDescriptorData" {
        return Err(bad(
            "reminder context reporter referer is not the instance's",
        ));
    }
    let mut context_reset = false;
    for (source, event) in graph.event_sources(&delay.site, nodes::RESET)? {
        if event != nodes::ON_TRUE || graph.object(&source)?.class != "CompareBoolEntityData" {
            continue;
        }
        let inputs = graph.property_sources(&source, nodes::BOOL)?;
        if let [input] = inputs.as_slice()
            && input.site == reporter.site
            && input.port == CONTEXT_MATCH
        {
            context_reset = true;
        }
    }
    if !context_reset {
        return Err(bad("reminder prefab context reset"));
    }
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
) -> Result<Vec<Read>, Error> {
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
        // The instance's referer link: exactly one DetailsReferer.
        let links = graph.link_targets(&reference.site, DETAILS)?;
        let [referer] = links.as_slice() else {
            return Err(bad("reminder referer link count"));
        };
        if referer.port != 0 || graph.object(&referer.site)?.class != "DetailsRefererEntityData" {
            return Err(bad("reminder referer is not a DetailsReferer"));
        }
        let referer = referer.site.key.clone();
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
            objective: 0,
            categories: BTreeSet::new(),
        };
        if found.insert(asset.0, Read { reminder, referer }).is_some() {
            return Err(bad("reminder has multiple senders"));
        }
    }
    if found.keys().cloned().collect::<BTreeSet<_>>() != *selected {
        return Err(bad("selected reminder missing"));
    }
    Ok(found.into_values().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progression::results::Completion;

    fn reminder(objective: u64) -> Reminder {
        Reminder {
            hash: 72,
            manager: 3,
            gate: Condition::all(&[
                Fact::Active(objective),
                Fact::MessageRead {
                    hash: 71,
                    manager: 3,
                },
            ])
            .unwrap(),
            min: 1200.,
            max: 1800.,
            objective: 0,
            categories: BTreeSet::new(),
        }
    }
    fn rule(objective: u64, referer: usize, category: u32) -> Completion {
        Completion {
            objective,
            categories: BTreeSet::from([category]),
            details: ("chapter".into(), referer),
            enabled: Condition::all(&[Fact::Active(objective)]).unwrap(),
            requirement: None,
            speed: None,
            feedback: vec![],
        }
    }
    fn read(objective: u64, referer: usize) -> Read {
        Read {
            reminder: reminder(objective),
            referer: ("chapter".into(), referer),
        }
    }

    /// The reminder takes the objective and categories of the one result
    /// rule linking its own referer (installed build01 #17 and #97 -> #63).
    #[test]
    fn a_reminder_takes_the_categories_of_the_rule_sharing_its_referer() {
        let rules = [rule(40, 63, 0x40), rule(50, 61, 0x50)];
        let out = contexts(vec![read(40, 63)], &rules).unwrap();
        let [reminder] = out.as_slice() else { panic!() };
        assert_eq!(reminder.objective, 40);
        assert_eq!(reminder.categories, BTreeSet::from([0x40]));
        // No rule links the referer, or two do: refused.
        assert!(contexts(vec![read(40, 62)], &rules).is_err());
        assert!(contexts(vec![read(40, 63)], &[rule(40, 63, 1), rule(41, 63, 2)]).is_err());
        // The referer's rule belongs to another objective than the gate's.
        assert!(contexts(vec![read(50, 63)], &rules).is_err());
    }
}
