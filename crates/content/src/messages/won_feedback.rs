// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A won-result feedback restrictor: four restricted senders of one
//! objective, of which the two "won" members are each sent through a Bool
//! that an EventAndGate sets once three events have arrived: the pass of
//! one position filter on a result reporter's result, a REP comparison
//! (`CompareInt` on the total REP against a constant, below for one member,
//! at or above for the other) and the participant's event context turning
//! true. The two other members are the "lost" branch, which this reader
//! records but does not resolve.
//!
//! READ, installed `missionchapters/speed01` (#409, gap 3): restrictor #149
//! groups `speed_01_obj01_pho_feedback_won_highrep_01` (#215),
//! `..._won_lowrep_01` (#234), `..._lost_highrep_01` (#220) and
//! `..._lost_lowrep_01` (#235), all attached to `SpeedFMV01` (#178).
//! Filter #193 (position == 1) on Obj1's reporter #176, CompareInt #88
//! (A = the chapter interface's total REP, B = 100,000, on property change)
//! and CompareBool #83 (participant context reporter #166) feed
//! EventAndGate #106 (A>=B, into Bool #71, the high-REP member) and #105
//! (A<B, reset by A>=B, into Bool #70). Bool #70 reaches the low-REP member
//! through Or #162, whose other input is `SpeedFMV01`'s IsActive: the
//! installed fallback that sends the low-REP member when the video
//! objective becomes active with no member stored. The lost members are
//! set by `ParticipantAgainstPersona` #164 through a range comparison,
//! which no reader here evaluates.
//! OBSERVED, official spike-easy: flat 278 (`..._won_highrep_01`) at
//! 541.929 s in the circuit's result row, at REP level 7.
use super::conditional::*;
use super::result_latch::Latched;
use super::*;
use crate::progression::{
    delays::Delay,
    results::{self, Requirement},
};

/// "In1", "In2", "In3" and "Reset" of an EventAndGate.
const IN1: u32 = 193_450_867;
const IN2: u32 = 193_450_864;
const IN3: u32 = 193_450_865;
const RESET: u32 = 229_946_160;
/// CompareInt "A", its events "A<B" and "A>=B".
const A: u32 = 177_636;
const LESS: u32 = 193_445_146;
const AT_LEAST: u32 = 2_088_727_237;
/// ScoreResultFilterEntityData's event when the result's score passes.
const PASSED: u32 = 519_031_723;
/// IntParticipantPropertyAccessor "Value" and its channel link.
const ACCESSOR_VALUE: u32 = 731_416_433;
const ACCESSOR_CHANNEL: u32 = (-2_045_894_198i32) as u32;
/// The participant context reporter's in-context output (READ speed01
/// #166 -> #83 Bool; its name is not in the hash map).
const IN_CONTEXT: u32 = (-555_819_444i32) as u32;
/// The total REP accessor's channel and link (as `chapters::Property::
/// TotalRep`).
const TOTAL_REP: (&str, u32) = (
    "gameplay/progression/repscoreprogressionchannel",
    (-1_147_313_331i32) as u32,
);

/// One won-result feedback restrictor, as the server sends it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WonFeedback {
    /// The manager serializer of all four members.
    pub manager: usize,
    /// The objective the four members attach to (`SpeedFMV01`); its
    /// IsActive is the installed fallback input of the below member.
    pub objective: u64,
    /// The REP threshold: below it the first won member, at or above it
    /// the second.
    pub threshold: i32,
    /// The below and the at-or-above member, each as a latched result
    /// message of the reporter, behind the one position filter.
    pub won: [Latched; 2],
    /// The restrictor's two other members (not sent by the server).
    pub others: [u32; 2],
    /// The delay objective the server runs only once a member is stored.
    pub delay: Delay,
}
impl WonFeedback {
    /// The won member for a total REP of `rep`.
    pub fn choose(&self, rep: i32) -> u32 {
        if rep < self.threshold {
            self.won[0].hash
        } else {
            self.won[1].hash
        }
    }
    /// Every member of the restrictor: at most one of them is stored.
    pub fn hashes(&self) -> [u32; 4] {
        [
            self.won[0].hash,
            self.won[1].hash,
            self.others[0],
            self.others[1],
        ]
    }
}

impl AssetIndex {
    /// Resolve one won-result feedback restrictor from its four member
    /// assets (won below, won at or above, then the two others), with the
    /// delay objective it gates; any other wiring is refused.
    pub fn won_feedback_messages(
        &mut self,
        selected: [&str; 4],
        delay: Delay,
    ) -> Result<WonFeedback, Error> {
        if selected.iter().any(|s| s.is_empty() || s.len() > 512)
            || delay.objective == 0
            || delay.duration.is_zero()
        {
            return Err(bad("won feedback selection"));
        }
        self.with_result_graph(|graph, context| {
            read(
                graph,
                &context.nodes,
                &context.world,
                &context.managers,
                context.stable,
                &context.aliases,
                selected,
                delay,
            )
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn read<S: Source>(
    g: &mut Graph<S>,
    nodes: &[Node],
    world: &[Node],
    managers: &BTreeMap<Key, usize>,
    stable: u32,
    aliases: &BTreeMap<Site, Site>,
    selected: [&str; 4],
    delay: Delay,
) -> Result<WonFeedback, Error> {
    let Group {
        senders,
        objective,
        manager,
        hashes,
        ..
    } = group::<_, 4>(g, nodes, world, managers, selected)?;
    let objective_id = crate::chapter_notifications::stable(g, stable, &objective)?;
    // The at-or-above member: SendMessage is a Bool's value.
    let high = g.input(&senders[1], SEND)?;
    // The below member: SendMessage is an Or of a Bool's value and the
    // restrictor objective's IsActive (the installed fallback).
    let low = g.input(&senders[0], SEND)?;
    check(
        low.port == OUT && g.object(&low.site)?.class == "OrEntityData",
        "won feedback below member is not an Or",
    )?;
    let [a, b] = or(g, &low.site)?;
    let low = match (
        a.site == objective && a.port == ACTIVE,
        b.site == objective && b.port == ACTIVE,
    ) {
        (true, false) => b,
        (false, true) => a,
        _ => return Err(bad("won feedback fallback is not the objective's IsActive")),
    };
    let high_gate = latch(g, &high)?;
    let low_gate = latch(g, &low)?;
    let (high_compare, high_filter, high_context) = gate(g, &high_gate, false)?;
    let (low_compare, low_filter, low_context) = gate(g, &low_gate, true)?;
    check(
        high_compare == low_compare && high_filter == low_filter && high_context == low_context,
        "won feedback gates read different inputs",
    )?;
    let reset = event(g, &low_gate, RESET, AT_LEAST)?;
    check(reset == high_compare, "won feedback below gate reset")?;
    // The REP comparison: total REP against a constant, on change only.
    let compare = g.object(&high_compare)?;
    check(
        compare.class == "CompareIntEntityData",
        "won feedback comparison class",
    )?;
    flag(&compare, "TriggerOnPropertyChange", true)?;
    flag(&compare, "TriggerOnStart", false)?;
    ports(g, &high_compare, &[A])?;
    events(g, &high_compare, &[])?;
    let threshold = match compare.fields.get("B") {
        Some(Value::Int32(n)) => *n,
        _ => return Err(bad("won feedback threshold")),
    };
    let accessor = g.input(&high_compare, A)?;
    total_rep(g, &accessor)?;
    // The event context: a CompareBool on a participant context reporter.
    let context = g.object(&high_context)?;
    check(
        context.class == "CompareBoolEntityData",
        "won feedback context class",
    )?;
    ports(g, &high_context, &[BOOL])?;
    events(g, &high_context, &[])?;
    let reporter = g.input(&high_context, BOOL)?;
    check(
        reporter.port == IN_CONTEXT
            && g.object(&reporter.site)?.class == "ParticipantContextReporterEntityData",
        "won feedback context source",
    )?;
    // The position filter on the result reporter.
    let (result_reporter, tag, compare) = results::result_filter(g, &high_filter)?;
    let rule =
        results::reporter_rule(g, nodes, world, managers, stable, &result_reporter, aliases)?;
    let latched = |hash| Latched {
        hash,
        manager,
        categories: rule.categories.clone(),
        details: rule.details.clone(),
        enabled: rule.enabled.clone(),
        requirement: Some(Requirement {
            tag: tag.clone(),
            any: vec![compare],
        }),
    };
    Ok(WonFeedback {
        manager,
        objective: objective_id,
        threshold,
        won: [latched(hashes[0]), latched(hashes[1])],
        others: [hashes[2], hashes[3]],
        delay,
    })
}

/// The EventAndGate that sets a plain false Bool whose value is `value`.
fn latch<S: Source>(g: &mut Graph<S>, value: &Endpoint) -> Result<Site, Error> {
    check(value.port == VALUE, "won feedback latch output")?;
    let o = g.object(&value.site)?;
    check(
        o.class == "BoolEntityData"
            && o.fields.get("DefaultValue").and_then(Value::as_bool) == Some(false),
        "won feedback latch is not a plain false Bool",
    )?;
    check(
        g.input_ports(&value.site)?.is_empty(),
        "won feedback latch property inputs",
    )?;
    events(g, &value.site, &[SET_TRUE])?;
    let gate = event(g, &value.site, SET_TRUE, OUT)?;
    check(
        g.object(&gate)?.class == "EventAndGateEntityData",
        "won feedback latch setter",
    )?;
    Ok(gate)
}

/// A three-event gate: In1 a REP comparison (A>=B, or A<B with a Reset),
/// In2 a filter pass, In3 a context turning true. Returns the three sources.
fn gate<S: Source>(
    g: &mut Graph<S>,
    site: &Site,
    below: bool,
) -> Result<(Site, Site, Site), Error> {
    let o = g.object(site)?;
    check(
        o.fields.get("EventCount").and_then(Value::bits32) == Some(3),
        "won feedback gate count",
    )?;
    ports(g, site, &[])?;
    if below {
        events(g, site, &[IN1, IN2, IN3, RESET])?;
    } else {
        events(g, site, &[IN1, IN2, IN3])?;
    }
    let compare = event(g, site, IN1, if below { LESS } else { AT_LEAST })?;
    let filter = event(g, site, IN2, PASSED)?;
    let context = event(g, site, IN3, TRUE)?;
    Ok((compare, filter, context))
}

/// A read-only participant integer accessor bound to the total REP.
fn total_rep<S: Source>(g: &mut Graph<S>, accessor: &Endpoint) -> Result<(), Error> {
    check(
        accessor.port == ACCESSOR_VALUE
            && g.object(&accessor.site)?.class == "IntParticipantPropertyAccessorEntityData",
        "won feedback REP accessor",
    )?;
    let links = g.links(&accessor.site, ACCESSOR_CHANNEL)?;
    let [link] = links.as_slice() else {
        return Err(bad("won feedback REP accessor channel link"));
    };
    let channel = g.target_field(&link.site, "ChannelAsset")?;
    check(
        channel.0 == TOTAL_REP.0 && link.port == TOTAL_REP.1,
        "won feedback comparison does not read the total REP",
    )
}
