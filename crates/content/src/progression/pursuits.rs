// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Pursuit objectives: an objective completed by a reported pursuit result
//! whose score tags pass authored filters, behind authored gates (installed
//! outlaw01 and outlaw02, read 2026-12-03, #409).
//!
//! The installed shapes, from the objective's Complete input back to the
//! result reporter (every hop is checked; any other node refuses):
//!
//! - outlaw01 `1000 fines`: reporter #53 (Pursuits details, Enabled =
//!   IsActive) -> ScoreResultFilter #66 (fine >= Int #48 = 750) ->
//!   `gatebyproperty` #11 (Bool = IsActive) -> Complete;
//! - outlaw01 `Obj02 2 min chase and escape`: `outlawprogressionhelper` #13
//!   (its reporter, Enabled = invite read and active; its filter #4 pursuit
//!   result >= 3 forwards the result) -> ScoreResultFilter #64 (time >= Int
//!   #46 = 120) -> Complete;
//! - outlaw01 `Obj03 2500 fine chase and escape`: helper #7 -> filter #63
//!   (fine >= Int #47 = 2500) -> `gatebyproperty` #10 -> Complete;
//! - outlaw02 `Obj01 2 Roadblocks escape`: reporter #60 -> filter #72
//!   (pursuit result >= 3) -> EventGate #45, which CompareInt #37 opens on
//!   `A=B` or `A>B` and closes on `A<B`, A being the chapter's smashed
//!   roadblock count (interface field 585783473) and B Int #52 (2) ->
//!   Complete.
//!
//! A chapter also latches unique phone senders on the completion event or a
//! parallel filter of that same reporter. For example, the fines reporter
//! forwards a qualifying fine to separate escaped and lost reply filters.
//!
//! The pursuit result score values themselves (which value an escape or a
//! bust reports) are produced by the client's result controller and are not
//! read here; the authored filters only say that a value of 3 or more passes
//! the escaped branch and 2 or less the busted branch.
use super::{
    conditions::{self, Condition},
    results::{Compare, direct, feedback_sender, instance_interface},
};
use crate::{Error, assets::AssetIndex, graph::*};
use nfs_frostbite::ebx::{Pointer, Value};
use std::collections::{BTreeMap, BTreeSet};

const COMPLETE: u32 = 448_895_852;
const RESULT: u32 = 1_108_556_351;
const PASSED: u32 = 519_031_723;
/// A ScoreResultFilter's link to the filters chained after it: the result
/// that passed (installed outlaw01 #66 -> #65 and #68; helper #4 -> its
/// interface output 1607933807).
const FORWARD: u32 = (-396_519_337i32) as u32;
/// The ScoreResultFilter property input that overrides its authored Score
/// (installed outlaw01: Int #48 = 750, #46 = 120, #47 = 2500, the numbers the
/// objectives' descriptions show).
const SCORE_INPUT: u32 = (-452_097_957i32) as u32;
const ENABLED: u32 = 2_662_400;
const DETAILS: u32 = 109_263_670;
const MANAGER: u32 = (-1_713_696_348i32) as u32;
const PARTICIPANT: u32 = (-1_232_400_965i32) as u32;
const VALUE: u32 = 225_375_086;
const IN: u32 = 5_862_146;
const OUT: u32 = 193_453_899;
const BOOL: u32 = 2_088_812_747;
const OPEN: u32 = 2_089_008_817;
const CLOSE: u32 = 212_633_683;
const ON_TRUE: u32 = nfs_world::scoring::nodes::ON_TRUE;
const ON_FALSE: u32 = nfs_world::scoring::nodes::ON_FALSE;
const A: u32 = 177_636;
const B: u32 = 177_639;
/// CompareInt's outputs `A<B`, `A=B` and `A>B`.
const A_LESS: u32 = 193_445_146;
const A_EQUAL: u32 = 193_445_179;
const A_GREATER: u32 = 193_445_336;
/// PropertyChanged's output when its watched value changes (installed
/// outlaw02 #17 -> CompareInt #37 In).
const CHANGED: u32 = 613_089_920;
/// The chapter interface field carrying the pursuit's smashed roadblocks
/// (progression: `activepursuitinterface` 585783473 -> outlaw02 585783473;
/// escapegamemode: CopFineTracker 585783473 -> pursuitstatsprefab).
pub const ROADBLOCKS_FIELD: u32 = 585_783_473;
const GATE_BY_PROPERTY: &str = "gameplay/gatebyproperty";
const MAX_HOPS: usize = 8;
const MAX_SELECTION: usize = 32;

/// The score a pursuit result filter compares (`ScoreId`).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum ScoreTag {
    /// `gameplay/scoring/scoretags/pursuitresultscoretag`
    PursuitResult,
    /// `gameplay/scoring/scoretags/finescoretag`
    Fine,
    /// `gameplay/scoring/scoretags/timescoretag`
    Time,
    /// `gameplay/scoring/scoretags/positionscoretag`: the same filtered
    /// shape completes outlaw02's NAR drift trial (`EVENT: Obj05 Drift
    /// trial`, filter #75 position == 1 straight into Complete).
    Position,
}
impl ScoreTag {
    fn from_asset(name: &str) -> Option<Self> {
        Some(match name {
            "gameplay/scoring/scoretags/pursuitresultscoretag" => Self::PursuitResult,
            "gameplay/scoring/scoretags/finescoretag" => Self::Fine,
            "gameplay/scoring/scoretags/timescoretag" => Self::Time,
            "gameplay/scoring/scoretags/positionscoretag" => Self::Position,
            _ => return None,
        })
    }
}

/// One authored filter on the path: the result's `tag` score must satisfy
/// `op` against `value`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScoreFilter {
    pub tag: ScoreTag,
    pub op: Compare,
    pub value: i32,
}
impl ScoreFilter {
    pub fn holds(&self, score: i32) -> bool {
        self.op.holds(score, self.value)
    }
}

/// A result may set a phone sender's flag through the completion gate or
/// through its own score filters, including when the objective stays active.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FeedbackWhen {
    Completed,
    Scores(Vec<ScoreFilter>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PursuitFeedback {
    pub when: FeedbackWhen,
    pub hash: u32,
    pub manager: usize,
}

/// A pursuit objective's completion contract.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PursuitCompletion {
    pub objective: u64,
    /// The reporter's details categories (installed: the `/Pursuits` details).
    pub categories: BTreeSet<u32>,
    /// When the reporter reports at all.
    pub enabled: Condition,
    /// Every filter between the reporter and the completion, reporter first.
    /// All must pass for one reported result.
    pub filters: Vec<ScoreFilter>,
    /// `gatebyproperty` gates the passing result must cross: each condition
    /// must hold when the result arrives.
    pub gates: Vec<Condition>,
    /// An EventGate open while the pursuit's smashed roadblocks are at least
    /// this many.
    pub roadblocks: Option<i32>,
    pub feedback: Vec<PursuitFeedback>,
}
impl PursuitCompletion {
    /// Whether one pursuit result with these scores passes every filter. The
    /// gates and the reporter's enable condition are the caller's state.
    pub fn passes(&self, scores: impl Fn(ScoreTag) -> Option<i32>) -> bool {
        self.filters
            .iter()
            .all(|f| scores(f.tag).is_some_and(|s| f.holds(s)))
    }
}

impl AssetIndex {
    /// Resolve every selected pursuit objective or fail.
    pub fn pursuit_completions(
        &mut self,
        objectives: &BTreeSet<u64>,
    ) -> Result<Vec<PursuitCompletion>, Error> {
        if objectives.is_empty() || objectives.len() > MAX_SELECTION || objectives.contains(&0) {
            return Err(bad("pursuit objective selection bound"));
        }
        let rules = self.identity.progression.clone();
        let level = self.identity.scenes.level.clone();
        let startup = self.startup_entries(&level)?;
        let managers = self.message_manager_bindings()?;
        let mut graph = Graph::new(&mut self.assets);
        let roots = crate::graph::scenes::scene_roots(&mut graph, &level, &startup)?;
        let scene = roots
            .get(&rules.scene)
            .ok_or_else(|| bad("pursuit objective scene not loaded"))?
            .clone();
        let (nodes, aliases) = crate::participant_logic::context(
            &mut graph,
            scene,
            &rules.main,
            rules.ports["root_channels"],
            rules.ports["spawner_channels"],
        )?;
        let world = graph.read(Site::root(super::conditions::GAMEPLAY))?;
        let reader = Reader {
            stable: rules.ports["stable_id"],
            world: &world,
            managers: &managers,
            aliases: &aliases,
        };
        reader.read(&mut graph, &nodes, objectives)
    }
}

struct Reader<'a> {
    stable: u32,
    world: &'a [Node],
    managers: &'a BTreeMap<Key, usize>,
    aliases: &'a BTreeMap<Site, Site>,
}

impl Reader<'_> {
    fn read<S: Source>(
        &self,
        graph: &mut Graph<S>,
        nodes: &[Node],
        objectives: &BTreeSet<u64>,
    ) -> Result<Vec<PursuitCompletion>, Error> {
        let mut found = BTreeSet::new();
        let mut out = Vec::new();
        for node in nodes
            .iter()
            .filter(|n| n.object.class == "RaceObjectiveEntityData")
        {
            let objective = crate::chapter_notifications::stable(graph, self.stable, &node.site)?;
            if !objectives.contains(&objective) {
                continue;
            }
            if !found.insert(objective) {
                return Err(bad("duplicate pursuit objective"));
            }
            out.push(self.objective(graph, nodes, objective, &node.site)?);
        }
        if &found != objectives {
            return Err(bad("selected pursuit objective missing"));
        }
        Ok(out)
    }

    fn condition<S: Source>(
        &self,
        graph: &mut Graph<S>,
        end: Endpoint,
    ) -> Result<Condition, Error> {
        conditions::from_endpoint(graph, end, self.stable, self.world, self.managers)
    }

    fn objective<S: Source>(
        &self,
        graph: &mut Graph<S>,
        nodes: &[Node],
        objective: u64,
        site: &Site,
    ) -> Result<PursuitCompletion, Error> {
        let mut gates = Vec::new();
        let mut roadblocks = None;
        let completion = super::delays::server_source(graph, site, COMPLETE)?;
        let (mut at, mut port) = completion.clone();
        // Gates between the last filter and the completion.
        for hop in 0.. {
            if hop >= MAX_HOPS {
                return Err(bad("pursuit objective gate chain bound"));
            }
            let class = graph.object(&at)?.class;
            if class == "ScoreResultFilterEntityData" && port == PASSED {
                break;
            }
            if port != OUT {
                return Err(bad("pursuit objective gate output"));
            }
            if class.ends_with("ReferenceObjectData") {
                gates.push(self.gate_by_property(graph, &at)?);
            } else if class == "EventGateEntityData" {
                if roadblocks.replace(roadblock_gate(graph, &at)?).is_some() {
                    return Err(bad("pursuit objective has two roadblock gates"));
                }
            } else {
                return Err(bad("unsupported pursuit objective gate"));
            }
            (at, port) = super::delays::server_source(graph, &at, IN)?;
        }
        let (reporter, filters) = filter_chain(graph, at)?;
        let feedback = self.feedback(graph, nodes, site, &reporter, &completion)?;
        let (categories, enabled) = self.reporter(graph, &reporter)?;
        Ok(PursuitCompletion {
            objective,
            categories,
            enabled,
            filters,
            gates,
            roadblocks,
            feedback,
        })
    }

    /// A chapter's unique senders can share the completion event, or latch
    /// another filter of the same reporter. Trace the instance too: the two
    /// invitation-gated Outlaw chases use separate instances of one prefab.
    fn feedback<S: Source>(
        &self,
        graph: &mut Graph<S>,
        nodes: &[Node],
        objective: &Site,
        reporter: &Site,
        completion: &(Site, u32),
    ) -> Result<Vec<PursuitFeedback>, Error> {
        const SEND: u32 = 1_037_321_618;
        const SET_TRUE: u32 = (-1_541_066_415i32) as u32;
        let mut out = Vec::new();
        for sender in nodes.iter().filter(|n| {
            n.site.bus == objective.bus
                && n.site.parents == objective.parents
                && n.object.class == "UniqueMessageSenderEntityData"
        }) {
            let sources = graph.property_sources(&sender.site, SEND)?;
            let [source] = sources.as_slice() else {
                continue;
            };
            let latch = graph.object(&source.site)?;
            if latch.class != "BoolEntityData" || source.port != VALUE {
                continue;
            }
            let setters = graph.event_sources(&source.site, SET_TRUE)?;
            let [setter] = setters.as_slice() else {
                continue;
            };
            let when = if setter == completion {
                FeedbackWhen::Completed
            } else {
                let (mut filter, mut event) = setter.clone();
                if graph
                    .object(&filter)?
                    .class
                    .ends_with("ReferenceObjectData")
                {
                    let interface = instance_interface(graph, &filter)?;
                    let outputs = graph.event_sources(&interface, event)?;
                    let [(output, PASSED)] = outputs.as_slice() else {
                        continue;
                    };
                    if graph.object(output)?.class != "ScoreResultFilterEntityData" {
                        continue;
                    }
                    (filter, event) = super::delays::server_source(graph, &interface, event)?;
                }
                if event != PASSED || graph.object(&filter)?.class != "ScoreResultFilterEntityData"
                {
                    continue;
                }
                let (source, filters) = filter_chain(graph, filter)?;
                if source != *reporter {
                    continue;
                }
                FeedbackWhen::Scores(filters)
            };
            if latch.fields.get("Realm").and_then(Value::as_enum_name) != Some("Realm_Server") {
                return Err(bad("pursuit feedback latch realm"));
            }
            crate::messages::conditional::flag(&latch, "DefaultValue", false)?;
            super::delays::server_source(graph, &source.site, SET_TRUE)?;
            let (hash, manager) = feedback_sender(graph, sender, self.world, self.managers)?;
            out.push(PursuitFeedback {
                when,
                hash,
                manager,
            });
        }
        Ok(out)
    }

    /// A `gatebyproperty` instance: a server CompareBool (on change, not on
    /// start) on the instance's `Bool` opens and closes an EventGate (default
    /// closed) that passes `In` to `Out`. Returns the condition on `Bool`.
    fn gate_by_property<S: Source>(
        &self,
        graph: &mut Graph<S>,
        reference: &Site,
    ) -> Result<Condition, Error> {
        if graph.target_field(reference, "Blueprint")?.0 != GATE_BY_PROPERTY {
            return Err(bad("pursuit objective gate prefab"));
        }
        let interface = instance_interface(graph, reference)?;
        let inner = graph.read(Site {
            key: interface.bus.clone(),
            ..interface.clone()
        })?;
        let mut classes: Vec<_> = inner
            .iter()
            .filter(|n| n.site.parents.len() == interface.parents.len())
            .map(|n| n.object.class.as_str())
            .filter(|c| !matches!(*c, "LogicPrefabBlueprint" | "InterfaceDescriptorData"))
            .collect();
        classes.sort_unstable();
        if classes != ["CompareBoolEntityData", "EventGateEntityData"] {
            return Err(bad("pursuit objective gate prefab contents"));
        }
        let gate = event_gate(graph, &interface, OUT)?;
        let opens = graph.event_sources(&gate, OPEN)?;
        let [(compare, ON_TRUE)] = opens.as_slice() else {
            return Err(bad("pursuit objective gate open"));
        };
        let compare = compare.clone();
        if graph.event_sources(&gate, CLOSE)? != [(compare.clone(), ON_FALSE)] {
            return Err(bad("pursuit objective gate close"));
        }
        let o = crate::messages::conditional::class(graph, &compare, "CompareBoolEntityData")?;
        for (name, value) in [
            ("Bool", false),
            ("TriggerOnPropertyChange", true),
            ("TriggerOnStart", false),
            ("AlwaysSend", false),
        ] {
            crate::messages::conditional::flag(&o, name, value)?;
        }
        if graph.event_sources(&gate, IN)? != [(interface.clone(), IN)] {
            return Err(bad("pursuit objective gate input"));
        }
        let input = graph.input(&compare, BOOL)?;
        self.condition(graph, input)
    }

    /// The reporter's details categories and enable condition. Same policy
    /// as the direct objective results: enabled, no ID or category filter of
    /// its own, no event inputs.
    fn reporter<S: Source>(
        &self,
        graph: &mut Graph<S>,
        reporter: &Site,
    ) -> Result<(BTreeSet<u32>, Condition), Error> {
        let object = graph.object(reporter)?;
        if object.fields.get("Id").and_then(Value::as_pointer) != Some(Pointer::Null)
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
            || has_event_inputs(graph, reporter)?
        {
            return Err(bad("unsupported pursuit result reporter policy"));
        }
        let details = direct(
            graph,
            reporter,
            DETAILS,
            "DetailsRefererEntityData",
            self.aliases,
        )?;
        if graph
            .object(&details)?
            .fields
            .get("Id")
            .and_then(Value::as_pointer)
            != Some(Pointer::Null)
        {
            return Err(bad("pursuit result details include an ID filter"));
        }
        let categories = crate::events::intro::results::categories(graph, &details)?;
        if categories.is_empty() {
            return Err(bad("pursuit result has no category filter"));
        }
        direct(
            graph,
            reporter,
            MANAGER,
            "ResultManagerEntityData",
            self.aliases,
        )?;
        direct(
            graph,
            reporter,
            PARTICIPANT,
            "ParticipantLogicParticipantProviderEntityData",
            self.aliases,
        )?;
        let input = graph.input(reporter, ENABLED)?;
        Ok((categories, self.condition(graph, input)?))
    }
}

/// True when any event connection of the site's bus ends at the site.
fn has_event_inputs<S: Source>(graph: &mut Graph<S>, site: &Site) -> Result<bool, Error> {
    let bus = graph.source.object(&site.bus)?;
    for row in bus
        .fields
        .get("EventConnections")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("pursuit event table"))?
    {
        let fields = row.as_fields().ok_or_else(|| bad("pursuit event row"))?;
        let pointer = fields
            .get("Target")
            .and_then(Value::as_pointer)
            .ok_or_else(|| bad("pursuit event target"))?;
        if graph.source.target(&site.bus.0, pointer)?.as_ref() == Some(&site.key) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The server EventGate (default closed) whose output reaches `output` of
/// `interface` in the same bus.
fn event_gate<S: Source>(
    graph: &mut Graph<S>,
    interface: &Site,
    output: u32,
) -> Result<Site, Error> {
    let sources = graph.event_sources(interface, output)?;
    let [(gate, OUT)] = sources.as_slice() else {
        return Err(bad("pursuit gate output source"));
    };
    let gate = gate.clone();
    let o = crate::messages::conditional::class(graph, &gate, "EventGateEntityData")?;
    crate::messages::conditional::flag(&o, "Default", false)?;
    if o.fields.get("Realm").and_then(Value::as_enum_name) != Some("Realm_Server") {
        return Err(bad("pursuit gate realm"));
    }
    Ok(gate)
}

/// An Int whose value no event changes: its default.
fn constant_int<S: Source>(graph: &mut Graph<S>, end: &Endpoint) -> Result<i32, Error> {
    let o = graph.object(&end.site)?;
    if o.class != "IntEntityData" || end.port != VALUE || has_event_inputs(graph, &end.site)? {
        return Err(bad("pursuit threshold is not a constant Int"));
    }
    match o.fields.get("DefaultValue") {
        Some(Value::Int32(v)) => Ok(*v),
        _ => Err(bad("pursuit threshold value")),
    }
}

/// The forwarded score tags and their originating reporter in its prefab instance.
fn filter_chain<S: Source>(
    graph: &mut Graph<S>,
    mut filter: Site,
) -> Result<(Site, Vec<ScoreFilter>), Error> {
    let mut filters = Vec::new();
    let reporter = loop {
        if filters.len() >= MAX_HOPS {
            return Err(bad("pursuit objective filter chain bound"));
        }
        filters.push(score_filter(graph, &filter)?);
        let source = graph.linked_source(&filter, 0)?;
        let class = graph.object(&source.site)?.class;
        match (class.as_str(), source.port) {
            ("ScoreResultFilterEntityData", FORWARD) => filter = source.site,
            ("ParticipantResultReporterEntityData", RESULT) => break source.site,
            _ => return Err(bad("pursuit objective filter input")),
        }
    };
    filters.reverse();
    Ok((reporter, filters))
}

/// One ScoreResultFilter: tag, operation and the compared value (the Int on
/// its score input when connected, else its authored Score).
fn score_filter<S: Source>(graph: &mut Graph<S>, site: &Site) -> Result<ScoreFilter, Error> {
    let object = graph.object(site)?;
    if object.class != "ScoreResultFilterEntityData" {
        return Err(bad("pursuit filter class"));
    }
    let op = object
        .fields
        .get("CompareOperation")
        .and_then(Value::as_enum_name)
        .and_then(Compare::from_name)
        .ok_or_else(|| bad("pursuit filter operation"))?;
    let tag = ScoreTag::from_asset(&graph.target_field(site, "ScoreId")?.0)
        .ok_or_else(|| bad("pursuit filter score tag"))?;
    let ports = graph.input_ports(site)?;
    let value = match ports.as_slice() {
        [] => match object.fields.get("Score") {
            Some(Value::UInt32(v)) => i32::try_from(*v).map_err(|_| bad("pursuit filter score"))?,
            Some(Value::Int32(v)) => *v,
            _ => return Err(bad("pursuit filter score")),
        },
        [SCORE_INPUT] => {
            let sources = graph.property_sources(site, SCORE_INPUT)?;
            let [source] = sources.as_slice() else {
                return Err(bad("pursuit filter score input"));
            };
            constant_int(graph, source)?
        }
        _ => return Err(bad("pursuit filter inputs")),
    };
    Ok(ScoreFilter { tag, op, value })
}

/// The roadblock EventGate: opened by a CompareInt's `A=B` and `A>B`, closed
/// by its `A<B`, A the chapter's roadblock field (through a SyncedInt) and B a
/// constant Int. Returns B.
fn roadblock_gate<S: Source>(graph: &mut Graph<S>, gate: &Site) -> Result<i32, Error> {
    let o = crate::messages::conditional::class(graph, gate, "EventGateEntityData")?;
    crate::messages::conditional::flag(&o, "Default", false)?;
    if o.fields.get("Realm").and_then(Value::as_enum_name) != Some("Realm_Server") {
        return Err(bad("roadblock gate realm"));
    }
    let mut opens = graph.event_sources(gate, OPEN)?;
    opens.sort_by_key(|(_, e)| *e);
    let [(compare, A_EQUAL), (other, A_GREATER)] = opens.as_slice() else {
        return Err(bad("roadblock gate open"));
    };
    let compare = compare.clone();
    if *other != compare || graph.event_sources(gate, CLOSE)? != [(compare.clone(), A_LESS)] {
        return Err(bad("roadblock gate comparison"));
    }
    let c = graph.object(&compare)?;
    if c.class != "CompareIntEntityData" {
        return Err(bad("roadblock gate comparison class"));
    }
    // The comparison runs only when the count changes: it does not fire on
    // its own property changes or at start (installed #37), and its only
    // event input is a PropertyChanged on the same count (#17 -> In).
    crate::messages::conditional::flag(&c, "TriggerOnPropertyChange", false)?;
    crate::messages::conditional::flag(&c, "TriggerOnStart", false)?;
    // A: a SyncedInt fed by the chapter interface's roadblock field.
    let a = graph.property_sources(&compare, A)?;
    let [a] = a.as_slice() else {
        return Err(bad("roadblock count input"));
    };
    if graph.object(&a.site)?.class != "SyncedIntEntityData" || a.port != OUT {
        return Err(bad("roadblock count source"));
    }
    let triggers = graph.event_sources(&compare, IN)?;
    let [(changed, CHANGED)] = triggers.as_slice() else {
        return Err(bad("roadblock comparison trigger"));
    };
    let changed = changed.clone();
    let p = graph.object(&changed)?;
    if p.class != "PropertyChangedEntityData" {
        return Err(bad("roadblock comparison trigger class"));
    }
    for (name, value) in [
        ("Enabled", true),
        ("AlwaysFire", false),
        ("SuppressFirstChange", false),
    ] {
        crate::messages::conditional::flag(&p, name, value)?;
    }
    let watched = match graph.input_ports(&changed)?.as_slice() {
        [port] => graph.property_sources(&changed, *port)?,
        _ => return Err(bad("roadblock comparison trigger inputs")),
    };
    if watched.as_slice() != std::slice::from_ref(a) || has_event_inputs(graph, &changed)? {
        return Err(bad("roadblock comparison trigger watches another value"));
    }
    let fed = graph.property_sources(&a.site, IN)?;
    let [fed] = fed.as_slice() else {
        return Err(bad("roadblock count feed"));
    };
    if graph.object(&fed.site)?.class != "InterfaceDescriptorData" || fed.port != ROADBLOCKS_FIELD {
        return Err(bad("roadblock count field"));
    }
    let b = graph.property_sources(&compare, B)?;
    let [b] = b.as_slice() else {
        return Err(bad("roadblock minimum input"));
    };
    let minimum = constant_int(graph, b)?;
    if minimum < 1 {
        return Err(bad("roadblock minimum"));
    }
    Ok(minimum)
}

#[cfg(test)]
mod tests;
