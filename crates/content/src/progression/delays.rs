// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Authored objective timers: Activated -> server world-time Delay -> Complete.
//! This reader covers explicitly requested objectives, not every completion in
//! a chapter. Race results and conditional event chains have different owners.
use crate::{Error, assets::AssetIndex, graph::*};
use nfs_frostbite::ebx::Value;
use std::{collections::BTreeSet, time::Duration};

const OBJECTIVE: &str = "RaceObjectiveEntityData";
const ACTIVATED: u32 = (-401_323_747i32) as u32;
const COMPLETE: u32 = 448_895_852;
const IN: u32 = nfs_world::scoring::nodes::IN;
const OUT: u32 = nfs_world::scoring::nodes::OUT;
const MAX_DELAYS: usize = 64;
const MAX_HOPS: usize = 8;
/// Longest single authored delay accepted: style01's `FMV01 Delay` waits
/// 900 s of world time (E1026 flow 9: Manu's invitation at 935.394 s, 900 s
/// after the 35.4 s world start).
const MAX_DELAY_SECONDS: f32 = 3600.;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Delay {
    pub objective: u64,
    pub duration: Duration,
}

impl AssetIndex {
    /// Resolve every requested timer or fail; unknown event logic is never
    /// converted to an immediate completion or a guessed default duration.
    pub fn objective_delays(
        &mut self,
        chapter: &str,
        objectives: &BTreeSet<u64>,
    ) -> Result<Vec<Delay>, Error> {
        let stable = self.identity.progression.ports["stable_id"];
        read(&mut self.assets, chapter, stable, objectives)
    }
}

/// Keep event delivery in the contract. Graph::event_sources intentionally
/// omits it for inventory callers, but a client-only edge cannot fire this timer.
pub(crate) fn server_source<S: Source>(
    graph: &mut Graph<S>,
    site: &Site,
    port: u32,
) -> Result<(Site, u32), Error> {
    let rows = graph.object(&Site {
        key: site.bus.clone(),
        ..site.clone()
    })?;
    let rows = rows
        .fields
        .get("EventConnections")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("objective delay event table"))?;
    if rows.len() > crate::scenes::MAX_GRAPH_OBJECTS {
        return Err(bad("objective delay event bound"));
    }
    let sources = graph.event_sources(site, port)?;
    let [source] = sources.as_slice() else {
        return Err(bad("objective delay input must have exactly one source"));
    };
    for row in rows {
        let row = row
            .as_fields()
            .ok_or_else(|| bad("objective delay event row"))?;
        let input = row
            .get("TargetEvent")
            .and_then(Value::as_fields)
            .and_then(|f| f.get("Id"))
            .and_then(Value::bits32);
        if input != Some(port) {
            continue;
        }
        let pointer = row
            .get("Target")
            .and_then(Value::as_pointer)
            .ok_or_else(|| bad("objective delay event target"))?;
        if graph.source.target(&site.bus.0, pointer)?.as_ref() != Some(&site.key) {
            continue;
        }
        if row.get("TargetType").and_then(Value::as_enum_name)
            != Some("EventConnectionTargetType_Server")
        {
            return Err(bad("objective delay needs a server event connection"));
        }
    }
    Ok(source.clone())
}

fn read<S: Source>(
    source: &mut S,
    chapter: &str,
    stable: u32,
    objectives: &BTreeSet<u64>,
) -> Result<Vec<Delay>, Error> {
    if objectives.is_empty() || objectives.len() > MAX_DELAYS || objectives.contains(&0) {
        return Err(bad("objective delay selection bound"));
    }
    let mut graph = Graph::new(source);
    let nodes = graph.read(Site::root(chapter))?;
    let mut found = BTreeSet::new();
    let mut out = Vec::new();
    for node in nodes.iter().filter(|n| n.object.class == OBJECTIVE) {
        let objective = crate::chapter_notifications::stable(&mut graph, stable, &node.site)?;
        if !objectives.contains(&objective) {
            continue;
        }
        if !found.insert(objective) {
            return Err(bad("duplicate objective delay identity"));
        }
        let (mut site, mut port) = server_source(&mut graph, &node.site, COMPLETE)?;
        let mut visited = BTreeSet::new();
        let mut seconds = 0f64;
        loop {
            if visited.len() >= MAX_HOPS || !visited.insert(site.clone()) || port != OUT {
                return Err(bad("objective delay chain bound or output"));
            }
            seconds += f64::from(delay_node(&mut graph, &site)?);
            (site, port) = server_source(&mut graph, &site, IN)?;
            if site == node.site && port == ACTIVATED {
                break;
            }
        }
        out.push(Delay {
            objective,
            duration: Duration::from_secs_f64(seconds),
        });
    }
    if &found != objectives {
        return Err(bad("requested objective timer missing"));
    }
    out.sort_by_key(|d| d.objective);
    Ok(out)
}

/// One server world-time Delay node of a timer chain: its policy, its
/// bounded duration in seconds, and no event input other than `In`.
fn delay_node<S: Source>(graph: &mut Graph<S>, site: &Site) -> Result<f32, Error> {
    let object = graph.object(site)?;
    let fields = &object.fields;
    if object.class != "DelayEntityData"
        || fields.get("Realm").and_then(Value::as_enum_name) != Some("Realm_Server")
        || fields.get("TimeDeltaType").and_then(Value::as_enum_name) != Some("TimeDeltaType_World")
        || fields.get("AutoStart").and_then(Value::as_bool) != Some(false)
        || fields.get("RunOnce").and_then(Value::as_bool) != Some(false)
        || fields.get("RemoveDuplicateEvents").and_then(Value::as_bool) != Some(true)
        || !graph.input_ports(site)?.is_empty()
    {
        return Err(bad("unsupported objective delay policy"));
    }
    let Some(Value::Float32(delay)) = fields.get("Delay") else {
        return Err(bad("objective delay duration"));
    };
    if !delay.is_finite() || !(0. ..=MAX_DELAY_SECONDS).contains(delay) {
        return Err(bad("objective delay duration bound"));
    }
    // Reset/abort/other event inputs would change the lifetime. Do not
    // silently ignore them when reducing a graph to a fixed deadline.
    let bus = graph.object(&Site {
        key: site.bus.clone(),
        ..site.clone()
    })?;
    for row in bus
        .fields
        .get("EventConnections")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("objective delay event table"))?
    {
        let row = row
            .as_fields()
            .ok_or_else(|| bad("objective delay event row"))?;
        let pointer = row
            .get("Target")
            .and_then(Value::as_pointer)
            .ok_or_else(|| bad("objective delay event target"))?;
        if graph.source.target(&site.bus.0, pointer)?.as_ref() == Some(&site.key)
            && row
                .get("TargetEvent")
                .and_then(Value::as_fields)
                .and_then(|f| f.get("Id"))
                .and_then(Value::bits32)
                != Some(IN)
        {
            return Err(bad("unsupported objective delay control input"));
        }
    }
    Ok(*delay)
}

/// An objective timer behind a gate another objective's completion opens
/// (installed outlaw01 `FMVGate`, read 2026-12-03, #409):
///
/// - `progression` CompareBool #75 (on change, not on start) reads style01's
///   interface field -42575915, bound to `StyleFMV01` Completed, and its
///   OnTrue fires outlaw01's input event 474495419;
/// - that event opens outlaw01 PropertyGate #19 (WritePropertyOnOpenGate,
///   BoolIn = `FMVGate` IsActive), which `FMVGate`'s own completion closes
///   through CompareBool #35;
/// - the gate's output feeds CompareBool #36 (on change, not on start), whose
///   OnTrue starts Delay #37 (180 s server world time), whose Out completes
///   `FMVGate`.
///
/// So the delay starts when the objective is active with the gate open: on
/// the opener's in-session completion edge if the objective is already
/// active, else on the objective's activation edge after that opening.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GatedDelay {
    pub objective: u64,
    /// The objective whose Completed change to true opens the gate.
    pub opener: u64,
    pub duration: Duration,
}

impl AssetIndex {
    /// Resolve every requested gated timer across the whole progression, or
    /// fail; any node, port, flag or event outside the shape refuses.
    pub fn objective_gated_delays(
        &mut self,
        objectives: &BTreeSet<u64>,
    ) -> Result<Vec<GatedDelay>, Error> {
        let rules = self.identity.progression.clone();
        let stable = rules.ports["stable_id"];
        let mut graph = Graph::new(&mut self.assets);
        let nodes = graph.read(Site::root(&rules.main))?;
        gated(&mut graph, &nodes, stable, objectives)
    }
}

/// A server CompareBool that fires on the change of its one Bool input
/// (`Bool` default false, not on start, no event input): that input.
fn edge<S: Source>(graph: &mut Graph<S>, compare: &Site) -> Result<Endpoint, Error> {
    use crate::messages::conditional as c;
    let o = c::class(graph, compare, "CompareBoolEntityData")?;
    for (name, value) in [
        ("Bool", false),
        ("TriggerOnPropertyChange", true),
        ("TriggerOnStart", false),
        ("AlwaysSend", false),
    ] {
        c::flag(&o, name, value)?;
    }
    c::ports(graph, compare, &[c::BOOL])?;
    c::events(graph, compare, &[])?;
    graph.input(compare, c::BOOL)
}

/// The objective whose Completed a CompareBool watches.
fn completion_edge<S: Source>(graph: &mut Graph<S>, compare: &Site) -> Result<Site, Error> {
    const COMPLETED: u32 = 1_514_830_046;
    let source = edge(graph, compare)?;
    if source.port != COMPLETED || graph.object(&source.site)?.class != OBJECTIVE {
        return Err(bad("gated delay completion comparison"));
    }
    Ok(source.site)
}

pub(crate) fn gated<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    stable: u32,
    objectives: &BTreeSet<u64>,
) -> Result<Vec<GatedDelay>, Error> {
    use crate::messages::conditional as c;
    if objectives.is_empty() || objectives.len() > MAX_DELAYS || objectives.contains(&0) {
        return Err(bad("gated delay selection bound"));
    }
    let mut found = BTreeSet::new();
    let mut out = Vec::new();
    for node in nodes.iter().filter(|n| n.object.class == OBJECTIVE) {
        let objective = crate::chapter_notifications::stable(graph, stable, &node.site)?;
        if !objectives.contains(&objective) {
            continue;
        }
        if !found.insert(objective) {
            return Err(bad("duplicate gated delay identity"));
        }
        let (delay, port) = server_source(graph, &node.site, COMPLETE)?;
        if port != OUT {
            return Err(bad("gated delay completion output"));
        }
        let seconds = delay_node(graph, &delay)?;
        let (compare, port) = server_source(graph, &delay, IN)?;
        if port != c::TRUE {
            return Err(bad("gated delay start"));
        }
        let Endpoint { site: gate, port } = edge(graph, &compare)?;
        if port != c::BOOL_OUT {
            return Err(bad("gated delay start input"));
        }
        let o = c::class(graph, &gate, "PropertyGateEntityData")?;
        c::flag(&o, "Default", false)?;
        c::flag(&o, "WritePropertyOnOpenGate", true)?;
        c::ports(graph, &gate, &[c::BOOL_IN])?;
        c::events(graph, &gate, &[c::OPEN, c::CLOSE])?;
        if c::property(graph, &gate, c::BOOL_IN, c::ACTIVE)? != node.site {
            return Err(bad("gated delay gate input"));
        }
        // The objective's own completion closes the gate.
        let close = c::event(graph, &gate, c::CLOSE, c::TRUE)?;
        if completion_edge(graph, &close)? != node.site {
            return Err(bad("gated delay close"));
        }
        // The opening event enters the objective's prefab through its
        // interface; one server CompareBool of the parent bus fires it.
        let sources = graph.event_sources(&gate, c::OPEN)?;
        let [(interface, input)] = sources.as_slice() else {
            return Err(bad("gated delay open source"));
        };
        if graph.object(interface)?.class != "InterfaceDescriptorData" {
            return Err(bad("gated delay open interface"));
        }
        let mut reference = interface.clone();
        let frame = reference
            .parents
            .pop()
            .ok_or_else(|| bad("gated delay root interface"))?;
        reference.key = frame.reference;
        reference.bus = frame.bus;
        c::events(graph, &reference, &[*input])?;
        let opener = c::event(graph, &reference, *input, c::TRUE)?;
        let opener = completion_edge(graph, &opener)?;
        out.push(GatedDelay {
            objective,
            opener: crate::chapter_notifications::stable(graph, stable, &opener)?,
            duration: Duration::from_secs_f32(seconds),
        });
    }
    if &found != objectives {
        return Err(bad("requested gated delay missing"));
    }
    out.sort_by_key(|d| d.objective);
    Ok(out)
}

#[cfg(test)]
mod tests;

pub mod level;
pub mod power;
pub mod rep_lull;
