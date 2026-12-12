// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Selected direct participant-result completions, with authored enable and
//! category filters. Result production and ownership remain the event service's
//! responsibility; this reader does not turn a client report into success.
use super::conditions::{self, Condition, Fact};
use crate::{Error, assets::AssetIndex, graph::*};
use nfs_frostbite::ebx::{Pointer, Value};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) mod dual;
mod speed_gate;
pub use dual::{DualCompletion, DualLeg};
pub use speed_gate::SpeedGate;

const COMPLETE: u32 = 448_895_852;
const REPORTED: u32 = 89_858_563;
const ENABLED: u32 = 2_662_400;
const DETAILS: u32 = 109_263_670;
const MANAGER: u32 = (-1_713_696_348i32) as u32;
const PARTICIPANT: u32 = (-1_232_400_965i32) as u32;
const GAMEPLAY: &str = "levels/genesis01/gameplay";
/// The reporter's result link into a filter prefab (installed build01).
const RESULT: u32 = 1_108_556_351;
/// ScoreResultFilterEntityData's event when the result's score passes.
const PASSED: u32 = 519_031_723;
const MAX_FILTERS: usize = 8;

/// An installed object: its lower-case asset name and object index.
pub type Identity = (String, usize);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Completion {
    pub objective: u64,
    pub categories: BTreeSet<u32>,
    /// The installed `DetailsReferer` the result reporter links (link
    /// `109263670`); the objective's gated reminder links the same object
    /// (installed build01 #97 and reminder #17 -> #63).
    pub details: Identity,
    pub enabled: Condition,
    /// None: every reported result completes the objective. Some: only a
    /// result whose score passes one of the authored filters does (a filter
    /// prefab's completing output, or one filter wired straight to Complete).
    pub requirement: Option<Requirement>,
    /// Messages the result-filter prefab sends for a result whose score
    /// passes their own filters, good or bad (installed Obj04: position 1 or
    /// 2 sends `build_01_obj03_pho_feedback02_goodresult_01`, 3 or worse
    /// `build_02_obj06_pho_feedback03_badresult_01`).
    pub feedback: Vec<Feedback>,
    /// None: the result alone completes. Some: the result completes only
    /// when the car's speed reached the gate's threshold inside the event
    /// context (installed build02 EventAndGate #103, [`speed_gate`]).
    pub speed: Option<SpeedGate>,
}

/// One result message: its persisted hash, its manager serializer and the
/// filters whose pass sends it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Feedback {
    pub hash: u32,
    pub manager: usize,
    pub requirement: Requirement,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Compare {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}
impl Compare {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "CompareOp_Equal" => Self::Equal,
            "CompareOp_NotEqual" => Self::NotEqual,
            "CompareOp_Less" => Self::Less,
            "CompareOp_LessOrEqual" => Self::LessOrEqual,
            "CompareOp_Greater" => Self::Greater,
            "CompareOp_GreaterOrEqual" => Self::GreaterOrEqual,
            _ => return None,
        })
    }
    pub fn holds(self, value: i32, against: i32) -> bool {
        match self {
            Self::Equal => value == against,
            Self::NotEqual => value != against,
            Self::Less => value < against,
            Self::LessOrEqual => value <= against,
            Self::Greater => value > against,
            Self::GreaterOrEqual => value >= against,
        }
    }
}

/// An objective completed through a result filter prefab (installed build01:
/// `missionprefabs/messagefork_top2ornot` fires its completing output when the
/// position score equals 1 or 2; `messagefork_wonornot` when it equals 1).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Requirement {
    /// The lower-case score-tag asset every filter compares.
    pub tag: String,
    /// The result passes when any (operation, score) holds.
    pub any: Vec<(Compare, i32)>,
}
impl Requirement {
    pub fn accepts(&self, score: i32) -> bool {
        self.any
            .iter()
            .any(|&(op, against)| op.holds(score, against))
    }
}

/// The main participant logic as the result readers see it: its nodes and
/// aliases, the gameplay world's nodes, the message managers' serializers
/// and the stable-id port.
pub(crate) struct ResultGraph {
    pub nodes: Vec<Node>,
    pub world: Vec<Node>,
    pub managers: BTreeMap<Key, usize>,
    pub stable: u32,
    pub aliases: BTreeMap<Site, Site>,
}

impl AssetIndex {
    /// Run a reader over the main participant logic's result graph.
    pub(crate) fn with_result_graph<R>(
        &mut self,
        run: impl FnOnce(&mut Graph<'_, crate::scan::Assets>, &ResultGraph) -> Result<R, Error>,
    ) -> Result<R, Error> {
        let rules = self.identity.progression.clone();
        let level = self.identity.scenes.level.clone();
        let startup = self.startup_entries(&level)?;
        let managers = self
            .scene_bindings(GAMEPLAY)?
            .into_iter()
            .filter(|b| b.class == "MessageManagerEntityData")
            .map(|b| ((b.asset.to_lowercase(), b.object), b.serializer))
            .collect();
        let mut graph = Graph::new(&mut self.assets);
        let roots = crate::graph::scenes::scene_roots(&mut graph, &level, &startup)?;
        let scene = roots
            .get(&rules.scene)
            .ok_or_else(|| bad("result scene not loaded"))?
            .clone();
        let (nodes, aliases) = crate::participant_logic::context(
            &mut graph,
            scene,
            &rules.main,
            rules.ports["root_channels"],
            rules.ports["spawner_channels"],
        )?;
        let world = graph.read(Site::root(GAMEPLAY))?;
        let context = ResultGraph {
            nodes,
            world,
            managers,
            stable: rules.ports["stable_id"],
            aliases,
        };
        run(&mut graph, &context)
    }

    /// Every selected objective must have one direct server-side result source.
    /// Filtered/event-gated completions are not approximated by this reader.
    pub fn objective_results(
        &mut self,
        objectives: &BTreeSet<u64>,
    ) -> Result<Vec<Completion>, Error> {
        if objectives.is_empty() || objectives.len() > 64 || objectives.contains(&0) {
            return Err(bad("objective result selection bound"));
        }
        self.with_result_graph(|graph, context| {
            read(
                graph,
                &context.nodes,
                &context.world,
                &context.managers,
                context.stable,
                objectives,
                &context.aliases,
            )
        })
    }
}

pub(super) fn direct<S: Source>(
    graph: &mut Graph<S>,
    site: &Site,
    port: u32,
    class: &str,
    aliases: &BTreeMap<Site, Site>,
) -> Result<Site, Error> {
    let ends = crate::participant_logic::links(graph, site, port, aliases, &mut BTreeSet::new())?;
    match ends.as_slice() {
        [end] if end.port == 0 && graph.object(&end.site)?.class == class => Ok(end.site.clone()),
        _ => Err(bad(&format!(
            "objective result needs one {class} at {port}: {ends:?}"
        ))),
    }
}

/// A completion through a result-filter prefab instance: every server source
/// of the prefab output that completes the objective must be a
/// ScoreResultFilter on one score tag, and every filter must read the same
/// reporter's result link. Any other node or wiring is refused.
fn filtered<S: Source>(
    graph: &mut Graph<S>,
    reference: &Site,
    output: u32,
) -> Result<(Site, Requirement), Error> {
    let interface = instance_interface(graph, reference)?;
    let sources = graph.event_sources(&interface, output)?;
    if sources.is_empty() || sources.len() > MAX_FILTERS {
        return Err(bad("objective result filter count"));
    }
    let mut tag = None;
    let mut reporter = None;
    let mut any = Vec::new();
    for (site, event) in sources {
        if graph.object(&site)?.class != "ScoreResultFilterEntityData" || event != PASSED {
            return Err(bad("unsupported objective result filter"));
        }
        let (source, scored, compare) = result_filter(graph, &site)?;
        if *tag.get_or_insert_with(|| scored.clone()) != scored {
            return Err(bad("objective result filters compare different scores"));
        }
        if *reporter.get_or_insert_with(|| source.clone()) != source {
            return Err(bad("objective result filters read different reporters"));
        }
        any.push(compare);
    }
    let (Some(tag), Some(reporter)) = (tag, reporter) else {
        return Err(bad("objective result filter count"));
    };
    Ok((reporter, Requirement { tag, any }))
}

/// One ScoreResultFilter: the reporter whose result link it reads, the
/// lower-case score-tag asset it compares and its (operation, score).
pub(crate) fn result_filter<S: Source>(
    graph: &mut Graph<S>,
    site: &Site,
) -> Result<(Site, String, (Compare, i32)), Error> {
    let object = graph.object(site)?;
    if object.class != "ScoreResultFilterEntityData" {
        return Err(bad("unsupported objective result filter"));
    }
    let op = object
        .fields
        .get("CompareOperation")
        .and_then(Value::as_enum_name)
        .and_then(Compare::from_name)
        .ok_or_else(|| bad("objective result filter operation"))?;
    let score = match object.fields.get("Score") {
        Some(Value::Int32(v)) => *v,
        Some(Value::UInt32(v)) => {
            i32::try_from(*v).map_err(|_| bad("objective result filter score"))?
        }
        _ => return Err(bad("objective result filter score")),
    };
    let scored = graph.target_field(site, "ScoreId")?.0;
    let source = graph.linked_source(site, 0)?;
    if source.port != RESULT
        || graph.object(&source.site)?.class != "ParticipantResultReporterEntityData"
    {
        return Err(bad("objective result filter input"));
    }
    Ok((source.site, scored, (op, score)))
}

const SEND: u32 = 1_037_321_618;
const VALUE: u32 = 225_375_086;
const SET_TRUE: u32 = (-1_541_066_415i32) as u32;
const OR_OUT: u32 = 193_453_899;
const OR_INPUTS: [u32; 2] = [193_450_867, 193_450_864];

/// The interface of a filter prefab instance, in the instance's context.
pub(super) fn instance_interface<S: Source>(
    graph: &mut Graph<S>,
    reference: &Site,
) -> Result<Site, Error> {
    let child = graph.target_field(reference, "Blueprint")?;
    let mut interface = reference.clone();
    interface.parents.push(Frame {
        bus: reference.bus.clone(),
        reference: reference.key.clone(),
    });
    interface.key = child.clone();
    interface.bus = child;
    interface.key = graph.target_field(&interface, "Interface")?;
    Ok(interface)
}

/// The persisted message and bound manager of an unrestricted unique sender.
pub(crate) fn feedback_sender<S: Source>(
    graph: &mut Graph<S>,
    sender: &Node,
    world: &[Node],
    managers: &BTreeMap<Key, usize>,
) -> Result<(u32, usize), Error> {
    let fields = &sender.object.fields;
    if fields.get("HasMessageRestrictor").and_then(Value::as_bool) != Some(false)
        || fields.get("SendMessage").and_then(Value::as_bool) != Some(false)
    {
        return Err(bad("unsupported result feedback sender"));
    }
    let asset = graph.target_field(&sender.site, "MessageAsset")?;
    let message = graph.source.object(&asset)?;
    if message.class != "MessageAsset"
        || message.fields.get("Persisted").and_then(Value::as_bool) != Some(true)
    {
        return Err(bad("result feedback message"));
    }
    let hash = message
        .fields
        .get("HashId")
        .and_then(Value::bits32)
        .ok_or_else(|| bad("result feedback hash"))?;
    let manager = crate::messages::sender_manager(graph, &sender.site, world, managers)?;
    Ok((hash, manager))
}

/// The result messages a filter prefab instance sends: each unique sender
/// whose SendMessage property is one of the instance's outputs, where that
/// output is a Bool, or an Or of Bools, that ScoreResultFilters set on pass.
/// The senders hold no restrictor and no objective attachment; their
/// messages persist.
fn feedbacks<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    world: &[Node],
    managers: &BTreeMap<Key, usize>,
    reference: &Site,
) -> Result<Vec<Feedback>, Error> {
    let mut out = Vec::new();
    let mut interface = None;
    for sender in nodes
        .iter()
        .filter(|n| n.object.class == "UniqueMessageSenderEntityData")
    {
        let sources = graph.property_sources(&sender.site, SEND)?;
        let [source] = sources.as_slice() else {
            continue;
        };
        if source.site != *reference {
            continue;
        }
        let (hash, manager) = feedback_sender(graph, sender, world, managers)?;
        let interface = match &interface {
            Some(site) => site,
            None => interface.insert(instance_interface(graph, reference)?),
        };
        // The output's value: one Bool, or an Or over Bools.
        let values = graph.property_sources(interface, source.port)?;
        let [value] = values.as_slice() else {
            return Err(bad("result feedback output"));
        };
        let mut bools = Vec::new();
        match (graph.object(&value.site)?.class.as_str(), value.port) {
            ("BoolEntityData", VALUE) => bools.push(value.site.clone()),
            ("OrEntityData", OR_OUT) => {
                for input in OR_INPUTS {
                    let inputs = graph.property_sources(&value.site, input)?;
                    let [input] = inputs.as_slice() else {
                        return Err(bad("result feedback alternative"));
                    };
                    if graph.object(&input.site)?.class != "BoolEntityData" || input.port != VALUE {
                        return Err(bad("result feedback alternative"));
                    }
                    bools.push(input.site.clone());
                }
            }
            _ => return Err(bad("unsupported result feedback output")),
        }
        let mut tag = None;
        let mut any = Vec::new();
        for flag in bools {
            if graph
                .object(&flag)?
                .fields
                .get("DefaultValue")
                .and_then(Value::as_bool)
                != Some(false)
            {
                return Err(bad("result feedback latch default"));
            }
            let setters = graph.event_sources(&flag, SET_TRUE)?;
            if setters.is_empty() || setters.len() > MAX_FILTERS {
                return Err(bad("result feedback filter count"));
            }
            for (filter, event) in setters {
                let object = graph.object(&filter)?;
                if object.class != "ScoreResultFilterEntityData" || event != PASSED {
                    return Err(bad("unsupported result feedback filter"));
                }
                let op = object
                    .fields
                    .get("CompareOperation")
                    .and_then(Value::as_enum_name)
                    .and_then(Compare::from_name)
                    .ok_or_else(|| bad("result feedback filter operation"))?;
                let score = match object.fields.get("Score") {
                    Some(Value::Int32(v)) => *v,
                    Some(Value::UInt32(v)) => {
                        i32::try_from(*v).map_err(|_| bad("result feedback filter score"))?
                    }
                    _ => return Err(bad("result feedback filter score")),
                };
                let scored = graph.target_field(&filter, "ScoreId")?.0;
                if *tag.get_or_insert_with(|| scored.clone()) != scored {
                    return Err(bad("result feedback filters compare different scores"));
                }
                any.push((op, score));
            }
        }
        let tag = tag.ok_or_else(|| bad("result feedback filter count"))?;
        out.push(Feedback {
            hash,
            manager,
            requirement: Requirement { tag, any },
        });
    }
    Ok(out)
}

/// What a result reporter reports for: its event categories, the
/// `DetailsReferer` that holds them and its `Enabled` condition.
pub(crate) struct Reporter {
    pub categories: BTreeSet<u32>,
    pub details: Identity,
    pub enabled: Condition,
}

/// The number of event connections that end at `site` in its own bus.
pub(crate) fn event_inputs<S: Source>(graph: &mut Graph<S>, site: &Site) -> Result<usize, Error> {
    let bus = graph.source.object(&site.bus)?;
    let mut count = 0;
    for row in bus
        .fields
        .get("EventConnections")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("objective result event table"))?
    {
        let fields = row
            .as_fields()
            .ok_or_else(|| bad("objective result event row"))?;
        let pointer = fields
            .get("Target")
            .and_then(Value::as_pointer)
            .ok_or_else(|| bad("objective result event target"))?;
        if graph.source.target(&site.bus.0, pointer)?.as_ref() == Some(&site.key) {
            count += 1;
        }
    }
    Ok(count)
}

/// One participant result reporter of the owning branch, with the only
/// policy the server reproduces: no ID filter, its categories on its linked
/// `DetailsReferer`, the result manager, the branch's participant and an
/// `Enabled` property with no event inputs.
pub(crate) fn reporter_rule<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    world: &[Node],
    managers: &BTreeMap<Key, usize>,
    stable: u32,
    reporter: &Site,
    aliases: &BTreeMap<Site, Site>,
) -> Result<Reporter, Error> {
    let object = graph.object(reporter)?;
    if object.class != "ParticipantResultReporterEntityData"
        || object.fields.get("Id").and_then(Value::as_pointer) != Some(Pointer::Null)
        || object.fields.get("Enabled").and_then(Value::as_bool) != Some(true)
        || object
            .fields
            .get("MatchAnyCategory")
            .and_then(Value::as_bool)
            != Some(false)
        || !object
            .fields
            .get("Categories")
            .and_then(Value::as_array)
            .is_some_and(|a| a.is_empty())
        || graph.input_ports(reporter)? != [ENABLED]
    {
        return Err(bad("unsupported objective result reporter policy"));
    }
    let details = direct(
        graph,
        reporter,
        DETAILS,
        "DetailsRefererEntityData",
        aliases,
    )?;
    if graph
        .object(&details)?
        .fields
        .get("Id")
        .and_then(Value::as_pointer)
        != Some(Pointer::Null)
    {
        return Err(bad("objective result details include an ID filter"));
    }
    let categories = crate::events::intro::results::categories(graph, &details)?;
    if categories.is_empty() {
        return Err(bad("objective result has no category filter"));
    }
    direct(graph, reporter, MANAGER, "ResultManagerEntityData", aliases)?;
    let provider = direct(
        graph,
        reporter,
        PARTICIPANT,
        "ParticipantLogicParticipantProviderEntityData",
        aliases,
    )?;
    if !nodes.iter().any(|n| n.site == provider) {
        return Err(bad("objective result participant is outside owning branch"));
    }
    let input = graph.input(reporter, ENABLED)?;
    let enabled = conditions::from_endpoint(graph, input, stable, world, managers)?;
    // Event-driven enable/disable inputs would need their own state owner.
    if event_inputs(graph, reporter)? != 0 {
        return Err(bad("objective result reporter has event inputs"));
    }
    Ok(Reporter {
        categories,
        details: details.key.clone(),
        enabled,
    })
}

fn read<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    world: &[Node],
    managers: &BTreeMap<Key, usize>,
    stable: u32,
    objectives: &BTreeSet<u64>,
    aliases: &BTreeMap<Site, Site>,
) -> Result<Vec<Completion>, Error> {
    let mut found = BTreeSet::new();
    let mut out = Vec::new();
    for node in nodes
        .iter()
        .filter(|n| n.object.class == "RaceObjectiveEntityData")
    {
        let objective = crate::chapter_notifications::stable(graph, stable, &node.site)?;
        if !objectives.contains(&objective) {
            continue;
        }
        if !found.insert(objective) {
            return Err(bad("duplicate result objective"));
        }
        let (source, port) = super::delays::server_source(graph, &node.site, COMPLETE)?;
        let mut feedback = Vec::new();
        let mut speed = None;
        let (reporter, port, requirement) = if port == speed_gate::OUT
            && graph.object(&source)?.class == "EventAndGateEntityData"
        {
            // Build02 #103: the result AND the speed inside the event.
            let (reporter, gate) = speed_gate::read(graph, &source)?;
            speed = Some(gate);
            (reporter, REPORTED, None)
        } else if graph
            .object(&source)?
            .class
            .ends_with("ReferenceObjectData")
        {
            let (reporter, requirement) = filtered(graph, &source, port)?;
            feedback = feedbacks(graph, nodes, world, managers, &source)?;
            (reporter, REPORTED, Some(requirement))
        } else if port == PASSED && graph.object(&source)?.class == "ScoreResultFilterEntityData" {
            // One ScoreResultFilter wired straight to Complete (installed
            // outlaw02 #75 position == 1, crew01 #69 and speed01 #194
            // position <= 3): the objective completes only on a reported
            // result whose score passes that filter. Official: outlaw02
            // `EVENT: Obj05 Drift trial` and crew01 `Obj05 Touge` complete
            // on a win (long telemetry 481 s, MRO 1,808 s) and the touge
            // not on a 5th place (MRO 1,338 s).
            let (reporter, tag, compare) = result_filter(graph, &source)?;
            let requirement = Requirement {
                tag,
                any: vec![compare],
            };
            (reporter, REPORTED, Some(requirement))
        } else {
            (source, port, None)
        };
        if port != REPORTED {
            return Err(bad("unsupported objective result reporter policy"));
        }
        let Reporter {
            categories,
            details,
            enabled,
        } = reporter_rule(graph, nodes, world, managers, stable, &reporter, aliases)?;
        if !enabled.facts().any(|f| f == Fact::Active(objective)) {
            return Err(bad("objective result does not depend on its activation"));
        }
        out.push(Completion {
            objective,
            categories,
            details,
            enabled,
            requirement,
            feedback,
            speed,
        });
    }
    if &found != objectives {
        return Err(bad("selected result objective missing"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
