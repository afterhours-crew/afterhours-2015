// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A story objective completed by its event's reported result AND a vehicle
//! speed reached inside that event (#409, Build 02 `Obj02 Time Trial +
//! target speed`, DRAFT `STY-B02-008`).
//!
//! READ, installed `gameplay/progression/missionchapters/build02` (research
//! `r37/build02-next/README.md`, `check_next.py`):
//!
//! - EventAndGate #103 (two events) `Out` -> `Obj02 Time Trial + target
//!   speed` (#137) `Complete`; its In2 is ParticipantResultReporter #131's
//!   `Reported` (details #100, Enabled = `syncedand` #5 `Out`), its In1 is
//!   `gatebyproperty` #18's `Out`;
//! - #18 passes CompareFloat #84's `A>=B` while its Bool, the in-context
//!   output of ParticipantContextReporter #127 (the narrative event's
//!   category, Active = #5 `Out`), is true;
//! - #84 compares A, PropertyGate #38's float (opened by CompareBool #80 on
//!   #127's true edge, never closed), fed by VectorMathOp #177
//!   (`VectorMathOp_Length`) of RaceVehiclePhysicsQuery #145, with B, the
//!   `missionprefabs/id_build02_obj02_desc` instance #14's Float
//!   (67.05599975585938 m/s, the 150 mph of the objective text);
//! - #103 is reset by Delay #94 (5 s world time, started by #80's false
//!   edge: leaving the event context) and by CompareBool #76 (#5's true
//!   edge: the objective becoming enabled).
//!
//! So the objective completes on a reported result of its event once the
//! car's speed has been at least the threshold while the participant was in
//! the event context. Any other node, port, flag or event refuses.
use super::*;
use crate::messages::conditional as c;
use std::time::Duration;

/// EventAndGate's output.
pub(super) const OUT: u32 = c::OUT;
/// EventAndGate's reset input.
const RESET: u32 = 229_946_160;
/// CompareFloat's events `A>=B` and `A<B`.
const AT_LEAST: u32 = 2_088_727_237;
const A: u32 = 177_636;
const B: u32 = 177_639;
/// PropertyGate float input and output.
const FLOAT_IN: u32 = 2_134_484_562;
const FLOAT_OUT: u32 = 1_718_507_291;
/// VectorMathOp's input and output.
const VECTOR_IN: u32 = (-1_882_417_649i32) as u32;
const VECTOR_OUT: u32 = (-1_699_151_818i32) as u32;
/// RaceVehiclePhysicsQuery's velocity output.
const VELOCITY: u32 = 1_252_550_863;
/// ParticipantContextReporter's in-context output and Active input.
const IN_CONTEXT: u32 = (-555_819_444i32) as u32;
const CONTEXT_ACTIVE: u32 = (-1_810_789_047i32) as u32;
const ON_FALSE: u32 = nfs_world::scoring::nodes::ON_FALSE;
const GATE_BY_PROPERTY: &str = "gameplay/gatebyproperty";
/// The largest threshold accepted (a bound, not a rule): 500 m/s.
const MAX_SPEED: f32 = 500.;

/// The speed half of a speed-and-result gate.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SpeedGate {
    /// The threshold's f32 bits (CompareFloat `A>=B`, B).
    pub threshold_bits: u32,
    /// The context reporter's categories: only speed reached while the
    /// participant is held by an event with these categories counts.
    pub context: BTreeSet<u32>,
    /// The gate resets this long after the participant leaves the context.
    pub leave_reset: Duration,
}

impl SpeedGate {
    pub fn threshold(&self) -> f32 {
        f32::from_bits(self.threshold_bits)
    }
    /// Whether a sampled speed (the length of the decoded chassis velocity)
    /// passes `A>=B`.
    pub fn reached(&self, speed: f32) -> bool {
        speed >= self.threshold()
    }
}

/// The reporter and speed gate of an EventAndGate wired to `Complete`.
pub(super) fn read<S: Source>(
    graph: &mut Graph<S>,
    gate: &Site,
) -> Result<(Site, SpeedGate), Error> {
    let o = c::class(graph, gate, "EventAndGateEntityData")?;
    c::check(
        o.fields.get("EventCount").and_then(Value::bits32) == Some(2),
        "speed gate event count",
    )?;
    c::ports(graph, gate, &[])?;
    let reporters = graph.event_sources(gate, c::OR_INPUTS[1])?;
    let [(reporter, REPORTED)] = reporters.as_slice() else {
        return Err(bad("speed gate result input"));
    };
    c::check(
        graph.object(reporter)?.class == "ParticipantResultReporterEntityData",
        "speed gate result reporter",
    )?;
    let enabled = graph.input(reporter, ENABLED)?;
    let latch = c::event(graph, gate, c::OR_INPUTS[0], c::OUT)?;
    // `gatebyproperty`: In passes to Out while its Bool holds.
    c::check(
        graph.object(&latch)?.class == "LogicPrefabReferenceObjectData"
            && graph.target_field(&latch, "Blueprint")?.0 == GATE_BY_PROPERTY,
        "speed gate latch prefab",
    )?;
    let held_by = gate_by_property(graph, &latch)?;
    c::ports(graph, &latch, &[c::BOOL])?;
    c::events(graph, &latch, &[c::IN])?;
    let context = c::property(graph, &latch, c::BOOL, IN_CONTEXT)?;
    c::check(
        held_by.site == context && held_by.port == IN_CONTEXT,
        "speed gate latch bool",
    )?;
    let reporter_context = c::class(graph, &context, "ParticipantContextReporterEntityData")?;
    c::flag(&reporter_context, "Active", false)?;
    c::check(
        reporter_context
            .fields
            .get("Id")
            .and_then(Value::as_pointer)
            == Some(nfs_frostbite::ebx::Pointer::Null),
        "speed gate context ID filter",
    )?;
    c::ports(graph, &context, &[CONTEXT_ACTIVE])?;
    c::events(graph, &context, &[])?;
    c::check(
        graph.input(&context, CONTEXT_ACTIVE)? == enabled,
        "speed gate context and result enabled differently",
    )?;
    let categories = crate::events::intro::results::categories(graph, &context)?;
    c::check(!categories.is_empty(), "speed gate context categories")?;
    // CompareFloat #84 `A>=B` into the latch.
    let compare = c::event(graph, &latch, c::IN, AT_LEAST)?;
    let o = c::class(graph, &compare, "CompareFloatEntityData")?;
    c::flag(&o, "TriggerOnPropertyChange", true)?;
    c::flag(&o, "TriggerOnStart", false)?;
    c::ports(graph, &compare, &[A, B])?;
    c::events(graph, &compare, &[])?;
    let threshold = threshold(graph, &compare)?;
    // A: the speed, behind PropertyGate #38 opened in context.
    let held = c::property(graph, &compare, A, FLOAT_OUT)?;
    let o = c::class(graph, &held, "PropertyGateEntityData")?;
    c::flag(&o, "Default", false)?;
    c::flag(&o, "WritePropertyOnOpenGate", false)?;
    c::ports(graph, &held, &[FLOAT_IN])?;
    c::events(graph, &held, &[c::OPEN])?;
    let entered = c::event(graph, &held, c::OPEN, c::TRUE)?;
    context_edge(graph, &entered, &context)?;
    let length = c::property(graph, &held, FLOAT_IN, VECTOR_OUT)?;
    let o = c::class(graph, &length, "VectorMathOpEntityData")?;
    c::check(
        o.fields.get("MathOperator").and_then(Value::as_enum_name) == Some("VectorMathOp_Length"),
        "speed gate vector operator",
    )?;
    c::ports(graph, &length, &[VECTOR_IN])?;
    c::events(graph, &length, &[])?;
    let query = c::property(graph, &length, VECTOR_IN, VELOCITY)?;
    c::class(graph, &query, "RaceVehiclePhysicsQueryEntityData")?;
    c::ports(graph, &query, &[])?;
    // Resets: leaving the context (5 s later) and the enable's true edge.
    let mut resets = graph.event_sources(gate, RESET)?;
    resets.sort();
    c::check(resets.len() == 2, "speed gate resets")?;
    let mut leave_reset = None;
    let mut enable_reset = false;
    for (site, port) in resets {
        match (graph.object(&site)?.class.as_str(), port) {
            ("DelayEntityData", c::OUT) if leave_reset.is_none() => {
                let o = c::class(graph, &site, "DelayEntityData")?;
                for (name, value) in [
                    ("AutoStart", false),
                    ("RunOnce", false),
                    ("RemoveDuplicateEvents", true),
                ] {
                    c::flag(&o, name, value)?;
                }
                c::check(
                    o.fields.get("TimeDeltaType").and_then(Value::as_enum_name)
                        == Some("TimeDeltaType_World"),
                    "speed gate reset clock",
                )?;
                c::ports(graph, &site, &[])?;
                c::events(graph, &site, &[c::IN])?;
                let left = c::event(graph, &site, c::IN, ON_FALSE)?;
                c::check(left == entered, "speed gate leave edge")?;
                leave_reset = match o.fields.get("Delay") {
                    Some(Value::Float32(d)) if d.is_finite() && *d > 0. && *d <= 60. => {
                        Some(Duration::from_secs_f32(*d))
                    }
                    _ => return Err(bad("speed gate reset delay")),
                };
            }
            ("CompareBoolEntityData", c::TRUE) if !enable_reset => {
                let o = c::class(graph, &site, "CompareBoolEntityData")?;
                c::flag(&o, "TriggerOnPropertyChange", true)?;
                c::flag(&o, "TriggerOnStart", false)?;
                c::ports(graph, &site, &[c::BOOL])?;
                c::events(graph, &site, &[])?;
                c::check(
                    graph.input(&site, c::BOOL)? == enabled,
                    "speed gate enable reset source",
                )?;
                enable_reset = true;
            }
            _ => return Err(bad("speed gate reset source")),
        }
    }
    let (Some(leave_reset), true) = (leave_reset, enable_reset) else {
        return Err(bad("speed gate resets"));
    };
    Ok((
        reporter.clone(),
        SpeedGate {
            threshold_bits: threshold.to_bits(),
            context: categories,
            leave_reset,
        },
    ))
}

/// CompareBool #80 on the context reporter's in-context output.
fn context_edge<S: Source>(
    graph: &mut Graph<S>,
    compare: &Site,
    context: &Site,
) -> Result<(), Error> {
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
    c::check(
        c::property(graph, compare, c::BOOL, IN_CONTEXT)? == *context,
        "speed gate context edge source",
    )
}

/// The threshold: a constant server-readable Float inside the description
/// prefab bound to B.
fn threshold<S: Source>(graph: &mut Graph<S>, compare: &Site) -> Result<f32, Error> {
    let mut source = graph.input(compare, B)?;
    if graph
        .object(&source.site)?
        .class
        .ends_with("ReferenceObjectData")
    {
        let interface = instance_interface(graph, &source.site)?;
        let inner = graph.property_sources(&interface, source.port)?;
        let [inner] = inner.as_slice() else {
            return Err(bad("speed gate threshold source"));
        };
        source = inner.clone();
    }
    let o = graph.object(&source.site)?;
    c::check(
        o.class == "FloatEntityData" && source.port == VALUE,
        "speed gate threshold class",
    )?;
    c::ports(graph, &source.site, &[])?;
    c::events(graph, &source.site, &[])?;
    match o.fields.get("DefaultValue") {
        Some(Value::Float32(v)) if v.is_finite() && *v > 0. && *v <= MAX_SPEED => Ok(*v),
        _ => Err(bad("speed gate threshold")),
    }
}

/// The installed `gatebyproperty` contents: one CompareBool (on change)
/// opening on true and closing on false an EventGate that passes `In`.
/// Returns the endpoint the CompareBool reads.
fn gate_by_property<S: Source>(graph: &mut Graph<S>, reference: &Site) -> Result<Endpoint, Error> {
    const ON_TRUE: u32 = c::TRUE;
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
    c::check(
        classes == ["CompareBoolEntityData", "EventGateEntityData"],
        "speed gate latch contents",
    )?;
    let outs = graph.event_sources(&interface, c::OUT)?;
    let [(event_gate, c::OUT)] = outs.as_slice() else {
        return Err(bad("speed gate latch output"));
    };
    let event_gate = event_gate.clone();
    c::check(
        graph.object(&event_gate)?.class == "EventGateEntityData",
        "speed gate latch output",
    )?;
    let opens = graph.event_sources(&event_gate, c::OPEN)?;
    let [(compare, ON_TRUE)] = opens.as_slice() else {
        return Err(bad("speed gate latch open"));
    };
    let compare = compare.clone();
    c::check(
        graph.event_sources(&event_gate, c::CLOSE)? == [(compare.clone(), ON_FALSE)],
        "speed gate latch close",
    )?;
    let o = graph.object(&compare)?;
    c::check(
        o.class == "CompareBoolEntityData",
        "speed gate latch compare",
    )?;
    c::flag(&o, "TriggerOnPropertyChange", true)?;
    c::flag(&o, "TriggerOnStart", false)?;
    c::check(
        graph.event_sources(&event_gate, c::IN)? == [(interface.clone(), c::IN)],
        "speed gate latch input",
    )?;
    graph.input(&compare, c::BOOL)
}
