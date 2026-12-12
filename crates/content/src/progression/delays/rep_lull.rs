// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! An objective completed by REP earned after a minimum time, or by a
//! timeout (#409, the REP lull after Build 02's first race). Installed
//! `missionprefabs/repmintimelull` (READ, research
//! `r37/build02-next/gameplay_progression_missionprefabs_repmintimelull.json`
//! and `gap-grounding/briefs/g2-build02.txt`), instanced in build02 as #1
//! and completing `Rep lull` (#143):
//!
//! - the prefab's `IsActive` is the objective's (`#143 IsActive -> #1`);
//!   CompareBool #2 (on change, not on start) fires on its true edge: it
//!   loads IntCache #8 with the current total REP (the interface field
//!   -249732689, TRACED to the `repscoreprogressionchannel` total,
//!   `messages::chapters::Property::TotalRep`) and starts Delay #5 (180 s) and Delay #6 (1,200 s), both
//!   server world time;
//! - MathIntOp #10 adds the cached REP and the interface field 58719115
//!   (build02 Int #114, 25,000); CompareInt #4 (on change) compares the
//!   current REP (A) with that sum (B), and its `A>B` reaches
//!   EventAndGate #7 (two events) through the nested prefab #1, as does
//!   Delay #5's `Out`;
//! - the gate's `Out` and Delay #6's `Out` each fire CompareBool #3, which
//!   reads the same `IsActive`; its true edge is the prefab's `Complete`.
//!
//! So, once active: completed when the REP is STRICTLY greater than the
//! REP at activation plus the margin and the minimum has passed (either
//! order), or at the timeout. The minimum's interface override (field
//! 1013155226 to the Delay's field 208768368) must be unconnected: the
//! reader refuses otherwise rather than guess the override's value.
use super::*;
use crate::messages::conditional as c;

const PREFAB: &str = "gameplay/progression/missionprefabs/repmintimelull";
/// The prefab interface's current REP and margin fields.
const REP: u32 = (-249_732_689i32) as u32;
const MARGIN: u32 = 58_719_115;
/// The interface field that would override the minimum Delay's duration.
const MINIMUM_OVERRIDE: u32 = 1_013_155_226;
const DELAY_OVERRIDE: u32 = 208_768_368;
/// CompareInt "A", "B" and its event "A>B".
const A: u32 = 177_636;
const B: u32 = 177_639;
const GREATER: u32 = 193_445_336;
/// EventAndGate inputs (the two `OR_INPUTS` ports).
const GATE_IN: [u32; 2] = c::OR_INPUTS;
/// MathIntOp inputs.
const MATH_IN: [u32; 2] = [193_450_866, 193_450_867];
/// IntCache: value in, value out and its load event.
const CACHE_IN: u32 = 1_658_462_601;
const CACHE_OUT: u32 = 993_810_272;
const CACHE_LOAD: u32 = 2_089_019_715;
/// The largest margin accepted (a bound, not a rule).
const MAX_MARGIN: i32 = 10_000_000;

/// An objective that, once active, completes when the participant's REP
/// is more than `margin` above its value at activation and `minimum` has
/// passed, or when `timeout` has passed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RepLull {
    pub objective: u64,
    /// REP above the activation value that is NOT yet enough (`A>B`).
    pub margin: i32,
    pub minimum: Duration,
    pub timeout: Duration,
}

impl RepLull {
    /// Whether the lull completes early: the minimum has passed and the
    /// REP is strictly above `start + margin` (installed CompareInt #4
    /// `A>B`, EventAndGate #7).
    pub fn early(&self, start: i32, current: i32, elapsed: Duration) -> bool {
        elapsed >= self.minimum && i64::from(current) > i64::from(start) + i64::from(self.margin)
    }
}

impl AssetIndex {
    /// Resolve every requested REP-lull objective across the whole
    /// progression, or fail; any node, port, flag or event outside the
    /// shape refuses.
    pub fn objective_rep_lulls(
        &mut self,
        objectives: &BTreeSet<u64>,
    ) -> Result<Vec<RepLull>, Error> {
        let rules = self.identity.progression.clone();
        let stable = rules.ports["stable_id"];
        let mut graph = Graph::new(&mut self.assets);
        let nodes = graph.read(Site::root(&rules.main))?;
        rep_lulls(&mut graph, &nodes, stable, objectives)
    }
}

pub(crate) fn rep_lulls<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    stable: u32,
    objectives: &BTreeSet<u64>,
) -> Result<Vec<RepLull>, Error> {
    if objectives.is_empty() || objectives.len() > MAX_DELAYS || objectives.contains(&0) {
        return Err(bad("rep lull selection bound"));
    }
    let mut found = BTreeSet::new();
    let mut out = Vec::new();
    for node in nodes.iter().filter(|n| n.object.class == OBJECTIVE) {
        let objective = crate::chapter_notifications::stable(graph, stable, &node.site)?;
        if !objectives.contains(&objective) {
            continue;
        }
        if !found.insert(objective) {
            return Err(bad("duplicate rep lull identity"));
        }
        let (margin, minimum, timeout) = lull(graph, &node.site)?;
        out.push(RepLull {
            objective,
            margin,
            minimum: Duration::from_secs_f32(minimum),
            timeout: Duration::from_secs_f32(timeout),
        });
    }
    if &found != objectives {
        return Err(bad("requested rep lull missing"));
    }
    out.sort_by_key(|l| l.objective);
    Ok(out)
}

/// The margin, minimum and timeout of the `repmintimelull` instance that
/// completes `objective`.
fn lull<S: Source>(graph: &mut Graph<S>, objective: &Site) -> Result<(i32, f32, f32), Error> {
    let (prefab, port) = server_source(graph, objective, COMPLETE)?;
    c::check(port == COMPLETE, "rep lull completion output")?;
    c::check(
        graph.object(&prefab)?.class == "LogicPrefabReferenceObjectData",
        "rep lull completer is not a prefab",
    )?;
    let blueprint = graph.target_field(&prefab, "Blueprint")?;
    c::check(blueprint.0 == PREFAB, "rep lull prefab blueprint")?;
    let mut parents = prefab.parents.clone();
    parents.push(Frame {
        bus: prefab.bus.clone(),
        reference: prefab.key.clone(),
    });
    let inside = |key: Key| Site {
        key,
        bus: blueprint.clone(),
        parents: parents.clone(),
    };
    let interface = inside(graph.target_field(&inside(blueprint.clone()), "Interface")?);
    // The completion: CompareBool #3 on the objective's IsActive.
    let done = c::event(graph, &interface, COMPLETE, c::TRUE)?;
    // Realm_ClientAndServer: the one node here not on the server alone.
    let o = graph.object(&done)?;
    c::check(
        o.class == "CompareBoolEntityData",
        "rep lull completion class",
    )?;
    c::flag(&o, "TriggerOnPropertyChange", false)?;
    c::flag(&o, "TriggerOnStart", false)?;
    is_active(graph, &done, objective)?;
    let mut sources = graph.event_sources(&done, c::IN)?;
    sources.sort();
    c::check(sources.len() == 2, "rep lull completion inputs")?;
    let mut timeout = None;
    let mut gate = None;
    for (site, port) in sources {
        c::check(port == c::OUT, "rep lull completion input port")?;
        match graph.object(&site)?.class.as_str() {
            "DelayEntityData" if timeout.is_none() => timeout = Some(site),
            "EventAndGateEntityData" if gate.is_none() => gate = Some(site),
            _ => return Err(bad("rep lull completion input class")),
        }
    }
    let (Some(timeout), Some(gate)) = (timeout, gate) else {
        return Err(bad("rep lull completion inputs"));
    };
    // Both delays start on the activation edge (CompareBool #2).
    let timeout_seconds = delay_node(graph, &timeout)?;
    let start = c::event(graph, &timeout, c::IN, c::TRUE)?;
    c::check(
        c::activation(graph, &start)? == *objective,
        "rep lull activation objective",
    )?;
    let g = c::class(graph, &gate, "EventAndGateEntityData")?;
    c::check(
        g.fields.get("EventCount").and_then(Value::bits32) == Some(2),
        "rep lull gate count",
    )?;
    c::events(graph, &gate, &GATE_IN)?;
    let minimum = c::event(graph, &gate, GATE_IN[0], c::OUT)?;
    let minimum_seconds = minimum_delay(graph, &prefab, &minimum, &start)?;
    // The REP crossing, through the nested prefab #1 (its `Out` on the
    // CompareInt's `A>B`).
    let crossing = c::event(graph, &gate, GATE_IN[1], c::OUT)?;
    c::check(
        graph.object(&crossing)?.class == "LogicPrefabReferenceObjectData",
        "rep lull crossing relay",
    )?;
    let compare = c::event(graph, &crossing, c::IN, GREATER)?;
    let o = c::class(graph, &compare, "CompareIntEntityData")?;
    c::flag(&o, "TriggerOnPropertyChange", true)?;
    c::flag(&o, "TriggerOnStart", false)?;
    c::ports(graph, &compare, &[A, B])?;
    c::events(graph, &compare, &[])?;
    let current = graph.input(&compare, A)?;
    let sum = c::property(graph, &compare, B, c::OUT)?;
    let math = c::class(graph, &sum, "MathIntOpEntityData")?;
    c::check(
        math.fields
            .get("Operators")
            .and_then(Value::as_array)
            .is_some_and(|ops| ops.len() == 1 && ops[0].as_enum_name() == Some("IntMathOp_Add")),
        "rep lull sum operator",
    )?;
    c::ports(graph, &sum, &MATH_IN)?;
    let cache = c::property(graph, &sum, MATH_IN[0], CACHE_OUT)?;
    let o = c::class(graph, &cache, "IntCacheEntityData")?;
    c::flag(&o, "LoadOnCreate", true)?;
    c::ports(graph, &cache, &[CACHE_IN])?;
    c::events(graph, &cache, &[CACHE_LOAD])?;
    c::check(
        c::event(graph, &cache, CACHE_LOAD, c::TRUE)? == start,
        "rep lull cache load",
    )?;
    c::check(
        graph.input(&cache, CACHE_IN)? == current,
        "rep lull cache and comparison read different values",
    )?;
    // The margin is bound outside (build02 Int #114), not the interface's
    // own default (10,000).
    c::check(
        graph.property_sources(&prefab, MARGIN)?.len() == 1,
        "rep lull margin binding",
    )?;
    let margin = graph.input(&sum, MATH_IN[1])?;
    let margin = constant(graph, &margin)?;
    // The value both read is the chapter interface's REP field.
    let rep = graph.property_sources(&prefab, REP)?;
    c::check(rep.len() == 1, "rep lull REP binding")?;
    rep_score(graph, &current)?;
    Ok((margin, minimum_seconds, timeout_seconds))
}

/// `site`'s Bool reads `objective`'s IsActive.
fn is_active<S: Source>(graph: &mut Graph<S>, site: &Site, objective: &Site) -> Result<(), Error> {
    c::ports(graph, site, &[c::BOOL])?;
    let source = graph.input(site, c::BOOL)?;
    c::check(
        source.site == *objective && source.port == c::ACTIVE,
        "rep lull completion reads another objective",
    )
}

/// The minimum Delay: the timer policy of [`delay_node`], started by
/// `start`, its duration override unconnected outside `prefab`.
fn minimum_delay<S: Source>(
    graph: &mut Graph<S>,
    prefab: &Site,
    delay: &Site,
    start: &Site,
) -> Result<f32, Error> {
    let object = graph.object(delay)?;
    let fields = &object.fields;
    if object.class != "DelayEntityData"
        || fields.get("Realm").and_then(Value::as_enum_name) != Some("Realm_Server")
        || fields.get("TimeDeltaType").and_then(Value::as_enum_name) != Some("TimeDeltaType_World")
        || fields.get("AutoStart").and_then(Value::as_bool) != Some(false)
        || fields.get("RunOnce").and_then(Value::as_bool) != Some(false)
        || fields.get("RemoveDuplicateEvents").and_then(Value::as_bool) != Some(true)
    {
        return Err(bad("unsupported rep lull minimum policy"));
    }
    c::ports(graph, delay, &[DELAY_OVERRIDE])?;
    let sources = graph.property_sources(delay, DELAY_OVERRIDE)?;
    let [source] = sources.as_slice() else {
        return Err(bad("rep lull minimum override source"));
    };
    c::check(
        source.port == MINIMUM_OVERRIDE
            && graph.object(&source.site)?.class == "InterfaceDescriptorData",
        "rep lull minimum override source",
    )?;
    c::check(
        graph.property_sources(prefab, MINIMUM_OVERRIDE)?.is_empty(),
        "rep lull minimum override is connected",
    )?;
    c::events(graph, delay, &[c::IN])?;
    c::check(
        c::event(graph, delay, c::IN, c::TRUE)? == *start,
        "rep lull minimum start",
    )?;
    match fields.get("Delay") {
        Some(Value::Float32(d)) if d.is_finite() && (0. ..=MAX_DELAY_SECONDS).contains(d) => Ok(*d),
        _ => Err(bad("rep lull minimum duration")),
    }
}

/// A server Int with no property or event inputs (so its `IncDecValue`,
/// 1 on build02 #114, never applies): its default value, a positive margin.
fn constant<S: Source>(graph: &mut Graph<S>, source: &Endpoint) -> Result<i32, Error> {
    let o = graph.object(&source.site)?;
    c::check(o.class == "IntEntityData", "rep lull margin class")?;
    c::ports(graph, &source.site, &[])?;
    c::events(graph, &source.site, &[])?;
    match o.fields.get("DefaultValue") {
        Some(Value::Int32(n)) if (1..=MAX_MARGIN).contains(n) => Ok(*n),
        _ => Err(bad("rep lull margin constant")),
    }
}

/// The participant's total REP as the progression binds it: a read-only
/// participant integer accessor on the REP progression channel's total.
fn rep_score<S: Source>(graph: &mut Graph<S>, source: &Endpoint) -> Result<(), Error> {
    const ACCESSOR_VALUE: u32 = 731_416_433;
    const ACCESSOR_CHANNEL: u32 = (-2_045_894_198i32) as u32;
    c::check(source.port == ACCESSOR_VALUE, "rep lull accessor output")?;
    c::check(
        graph.object(&source.site)?.class == "IntParticipantPropertyAccessorEntityData",
        "rep lull accessor class",
    )?;
    let links = graph.links(&source.site, ACCESSOR_CHANNEL)?;
    let [link] = links.as_slice() else {
        return Err(bad("rep lull accessor channel link"));
    };
    let channel = graph.target_field(&link.site, "ChannelAsset")?;
    c::check(
        channel.0 == REP_SCORE.0 && link.port == REP_SCORE.1,
        &format!(
            "rep lull input is not the REP score: {} {}",
            channel.0, link.port
        ),
    )
}

/// The total REP accessor's channel and link (as
/// `messages::chapters::Property::TotalRep`: the interface names it
/// "TotalScore", the REP total ScoreKeeper writes it).
const REP_SCORE: (&str, u32) = (
    "gameplay/progression/repscoreprogressionchannel",
    (-1_147_313_331i32) as u32,
);

#[cfg(test)]
mod tests;
