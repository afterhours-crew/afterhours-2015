// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Mission-chapter phone messages after the intro: unique senders whose
//! SendMessage is an objective expression, a REP threshold fork or a
//! participant-count gate. Each shape is compiled strictly from the installed
//! graph; any node, port, event or property this module cannot evaluate on
//! the server refuses the whole selection.
//!
//! Observed (installed content, NFS16 92aa6ff4…, read 2026-11-03):
//! `missionchapters/carstorage01` #12 and `hotrods01` #16 send on
//! And(IsActive, Not(Completed…)); `speed01` #240/#222 are the two members of
//! restrictor #146 behind `missionprefabs/messagefork_aboveorbelow`
//! (CompareInt A<B / A>=B on the activation edge of Obj1, A = the
//! `repscoreprogressionaccessors` "TotalScore" accessor, B = Int #128 10000);
//! `speedlists01` #10 sends through PropertyGate #1 opened by CompareInt
//! A=B (A = NumberOfSpeedlistsCompleted, B = 0) when RobynIntro activates,
//! and A>B completes RobynIntro instead.
use super::conditional::*;
use super::*;
use std::collections::BTreeSet;

const COMPLETED: u32 = 1_514_830_046;
const ACTIVATED: u32 = (-401_323_747i32) as u32;
const COMPLETE: u32 = 448_895_852;
const AND_INPUTS: [u32; 2] = OR_INPUTS;
const A: u32 = 177_636;
const B: u32 = 177_639;
const LESS: u32 = 193_445_146;
const AT_LEAST: u32 = 2_088_727_237;
const GREATER: u32 = 193_445_336;
const EQUAL: u32 = 193_445_179;
/// IntParticipantPropertyAccessor value output and its channel link.
const ACCESSOR_VALUE: u32 = 731_416_433;
const ACCESSOR_CHANNEL: u32 = (-2_045_894_198i32) as u32;
const MAX_GATE_NODES: usize = 32;
const MAX_SELECTED: usize = 16;

/// A participant integer the server owns, identified by the schematic
/// channel link the accessor is bound to (never by its debug name).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Property {
    /// `repscoreprogressionchannel` link -1147313331: the interface names it
    /// "TotalScore"; the gameplay level binds it to the IntParticipantProperty
    /// the REP total ScoreKeeper (layer8_repscore #35) writes.
    TotalRep,
    /// `progressionchannel` link -1531118476 ("NumberOfSpeedlistsCompleted"):
    /// the gameplay level binds it to layer28_stats #40, persisted through
    /// layer9_persistence as `SpeedListStatsTable` column `Finished`.
    SpeedlistsCompleted,
}
const PROPERTIES: [(&str, u32, Property); 2] = [
    (
        "gameplay/progression/repscoreprogressionchannel",
        (-1_147_313_331i32) as u32,
        Property::TotalRep,
    ),
    (
        "gameplay/progression/progressionchannel",
        (-1_531_118_476i32) as u32,
        Property::SpeedlistsCompleted,
    ),
];

/// A committed-objective expression.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Gate {
    Active(u64),
    Completed(u64),
    Not(Box<Gate>),
    And(Box<Gate>, Box<Gate>),
    Or(Box<Gate>, Box<Gate>),
}
impl Gate {
    /// None when an objective is unknown to `state` (active, completed).
    pub fn eval(&self, state: &impl Fn(u64) -> Option<(bool, bool)>) -> Option<bool> {
        Some(match self {
            Self::Active(id) => state(*id)?.0,
            Self::Completed(id) => state(*id)?.1,
            Self::Not(g) => !g.eval(state)?,
            Self::And(a, b) => a.eval(state)? && b.eval(state)?,
            Self::Or(a, b) => a.eval(state)? || b.eval(state)?,
        })
    }
    pub fn objectives(&self, out: &mut BTreeSet<u64>) {
        match self {
            Self::Active(id) | Self::Completed(id) => {
                out.insert(*id);
            }
            Self::Not(g) => g.objectives(out),
            Self::And(a, b) | Self::Or(a, b) => {
                a.objectives(out);
                b.objectives(out);
            }
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Gated {
    pub hash: u32,
    pub manager: usize,
    pub gate: Gate,
}

/// `MessageFork_AboveOrBelow`: decided once when `objective` activates.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Threshold {
    pub objective: u64,
    pub manager: usize,
    pub input: Property,
    pub threshold: i32,
    /// Sent when the input is below the threshold, and at or above it.
    pub below: u32,
    pub at_or_above: u32,
}
impl Threshold {
    pub fn choose(&self, value: i32) -> u32 {
        if value < self.threshold {
            self.below
        } else {
            self.at_or_above
        }
    }
    pub fn hashes(&self) -> [u32; 2] {
        [self.below, self.at_or_above]
    }
}

/// Compared with a constant when `objective` activates (and whenever the
/// input changes): equal sends while the objective is active, greater
/// completes the objective, less does neither.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CountGate {
    pub objective: u64,
    pub manager: usize,
    pub input: Property,
    pub compare: i32,
    pub hash: u32,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CountOutcome {
    Send,
    Complete,
    Nothing,
}
impl CountGate {
    pub fn outcome(&self, value: i32) -> CountOutcome {
        match value.cmp(&self.compare) {
            std::cmp::Ordering::Equal => CountOutcome::Send,
            std::cmp::Ordering::Greater => CountOutcome::Complete,
            std::cmp::Ordering::Less => CountOutcome::Nothing,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Chapters {
    pub gated: Vec<Gated>,
    pub thresholds: Vec<Threshold>,
    pub counts: Vec<CountGate>,
}

/// The selection: gated senders by message asset, threshold forks as
/// (below, at-or-above) asset pairs, count gates by message asset.
#[derive(Clone, Debug, Default)]
pub struct Selection<'a> {
    pub gated: &'a [&'a str],
    pub thresholds: &'a [[&'a str; 2]],
    pub counts: &'a [&'a str],
}

impl AssetIndex {
    pub fn chapter_messages(&mut self, selection: &Selection<'_>) -> Result<Chapters, Error> {
        let names: Vec<&str> = selection
            .gated
            .iter()
            .copied()
            .chain(selection.thresholds.iter().flatten().copied())
            .chain(selection.counts.iter().copied())
            .collect();
        if names.is_empty()
            || names.len() > MAX_SELECTED
            || names.iter().any(|s| s.is_empty() || s.len() > 512)
            || names.iter().collect::<BTreeSet<_>>().len() != names.len()
        {
            return Err(bad("chapter message selection"));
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
        read(
            &mut graph,
            &nodes,
            &world,
            &bindings,
            rules.ports["stable_id"],
            selection,
        )
    }
}

pub(crate) fn read<S: Source>(
    g: &mut Graph<S>,
    nodes: &[Node],
    world: &[Node],
    bindings: &BTreeMap<Key, usize>,
    stable: u32,
    selection: &Selection<'_>,
) -> Result<Chapters, Error> {
    let mut out = Chapters::default();
    for name in selection.gated {
        let (site, hash) = unrestricted(g, nodes, name)?;
        let input = g.input(&site, SEND)?;
        let mut count = 0;
        let gate = expression(g, &input, stable, &mut count)?;
        out.gated.push(Gated {
            hash,
            manager: sender_manager(g, &site, world, bindings)?,
            gate,
        });
    }
    for pair in selection.thresholds {
        out.thresholds
            .push(threshold(g, nodes, world, bindings, stable, *pair)?);
    }
    for name in selection.counts {
        out.counts
            .push(count_gate(g, nodes, world, bindings, stable, name)?);
    }
    Ok(out)
}

/// The single unrestricted sender of a durable message, with only its
/// SendMessage property wired and no event inputs.
fn unrestricted<S: Source>(
    g: &mut Graph<S>,
    nodes: &[Node],
    name: &str,
) -> Result<(Site, u32), Error> {
    let mut found = Vec::new();
    for n in nodes
        .iter()
        .filter(|n| n.object.class == "UniqueMessageSenderEntityData")
    {
        let asset = g.target_field(&n.site, "MessageAsset")?;
        if asset.0 != name {
            continue;
        }
        flag(&n.object, "HasMessageRestrictor", false)?;
        flag(&n.object, "SendMessage", false)?;
        ports(g, &n.site, &[SEND])?;
        events(g, &n.site, &[])?;
        found.push((n.site.clone(), message_hash(g, &asset)?));
    }
    match <[_; 1]>::try_from(found) {
        Ok([one]) => Ok(one),
        Err(_) => Err(bad("chapter message sender missing or ambiguous")),
    }
}

fn message_hash<S: Source>(g: &mut Graph<S>, asset: &Key) -> Result<u32, Error> {
    let m = g.source.object(asset)?;
    check(m.class == "MessageAsset", "chapter message asset")?;
    flag(&m, "Persisted", true)?;
    bits32(
        m.fields
            .get("HashId")
            .ok_or_else(|| bad("chapter message hash"))?,
    )
}

/// Compile one boolean property source into a gate over objective state.
fn expression<S: Source>(
    g: &mut Graph<S>,
    source: &Endpoint,
    stable: u32,
    count: &mut usize,
) -> Result<Gate, Error> {
    *count += 1;
    check(*count <= MAX_GATE_NODES, "chapter message gate bound")?;
    let o = g.object(&source.site)?;
    match (o.class.as_str(), source.port) {
        ("RaceObjectiveEntityData", ACTIVE) => Ok(Gate::Active(
            crate::chapter_notifications::stable(g, stable, &source.site)?,
        )),
        ("RaceObjectiveEntityData", COMPLETED) => Ok(Gate::Completed(
            crate::chapter_notifications::stable(g, stable, &source.site)?,
        )),
        ("NotEntityData", OUT) => {
            class(g, &source.site, "NotEntityData")?;
            ports(g, &source.site, &[IN])?;
            events(g, &source.site, &[])?;
            let input = g.input(&source.site, IN)?;
            Ok(Gate::Not(Box::new(expression(g, &input, stable, count)?)))
        }
        (kind @ ("AndEntityData" | "OrEntityData"), OUT) => {
            let o = class(g, &source.site, kind)?;
            check(
                o.fields.get("InputCount").and_then(Value::bits32) == Some(2),
                "chapter message gate input count",
            )?;
            ports(g, &source.site, &AND_INPUTS)?;
            events(g, &source.site, &[])?;
            let a = g.input(&source.site, AND_INPUTS[0])?;
            let b = g.input(&source.site, AND_INPUTS[1])?;
            let a = Box::new(expression(g, &a, stable, count)?);
            let b = Box::new(expression(g, &b, stable, count)?);
            Ok(if kind == "AndEntityData" {
                Gate::And(a, b)
            } else {
                Gate::Or(a, b)
            })
        }
        _ => Err(bad(&format!(
            "chapter message gate cannot evaluate {} port {}",
            o.class, source.port
        ))),
    }
}

/// A read-only participant integer accessor bound to a known server-owned
/// property.
fn property_of<S: Source>(g: &mut Graph<S>, accessor: &Endpoint) -> Result<Property, Error> {
    check(
        accessor.port == ACCESSOR_VALUE,
        "chapter message accessor output",
    )?;
    let o = g.object(&accessor.site)?;
    check(
        o.class == "IntParticipantPropertyAccessorEntityData",
        "chapter message accessor class",
    )?;
    ports(g, &accessor.site, &[])?;
    events(g, &accessor.site, &[])?;
    let links = g.links(&accessor.site, ACCESSOR_CHANNEL)?;
    let [link] = links.as_slice() else {
        return Err(bad("chapter message accessor channel link"));
    };
    check(
        g.object(&link.site)?.class == "LinkedSchematicChannelReferenceEntityData",
        "chapter message accessor channel",
    )?;
    let channel = g.target_field(&link.site, "ChannelAsset")?;
    PROPERTIES
        .iter()
        .find(|(name, port, _)| channel.0 == *name && link.port == *port)
        .map(|(_, _, p)| *p)
        .ok_or_else(|| bad("chapter message property the server does not own"))
}

fn threshold<S: Source>(
    g: &mut Graph<S>,
    nodes: &[Node],
    world: &[Node],
    bindings: &BTreeMap<Key, usize>,
    stable: u32,
    selected: [&str; 2],
) -> Result<Threshold, Error> {
    let Group {
        senders,
        objective,
        manager,
        hashes,
        ..
    } = group(g, nodes, world, bindings, selected)?;
    let latches = [
        property(g, &senders[0], SEND, VALUE)?,
        property(g, &senders[1], SEND, VALUE)?,
    ];
    check(
        latches[0] != latches[1],
        "threshold message distinct latches",
    )?;
    let mut compares = Vec::new();
    for (latch, output) in latches.iter().zip([LESS, AT_LEAST]) {
        let o = class(g, latch, "BoolEntityData")?;
        flag(&o, "DefaultValue", false)?;
        ports(g, latch, &[])?;
        events(g, latch, &[SET_TRUE])?;
        compares.push(event(g, latch, SET_TRUE, output)?);
    }
    check(
        compares[0] == compares[1],
        "threshold message shared comparison",
    )?;
    let compare = &compares[0];
    let o = class(g, compare, "CompareIntEntityData")?;
    flag(&o, "TriggerOnPropertyChange", false)?;
    flag(&o, "TriggerOnStart", false)?;
    ports(g, compare, &[A, B])?;
    events(g, compare, &[IN])?;
    let activation_edge = event(g, compare, IN, TRUE)?;
    check(
        activation(g, &activation_edge)? == objective,
        "threshold message activation objective",
    )?;
    let accessor = g.input(compare, A)?;
    let input = property_of(g, &accessor)?;
    let number = property(g, compare, B, VALUE)?;
    let o = class(g, &number, "IntEntityData")?;
    ports(g, &number, &[])?;
    events(g, &number, &[])?;
    let threshold = match o.fields.get("DefaultValue") {
        Some(Value::Int32(n)) => *n,
        _ => return Err(bad("threshold message constant")),
    };
    Ok(Threshold {
        objective: crate::chapter_notifications::stable(g, stable, &objective)?,
        manager,
        input,
        threshold,
        below: hashes[0],
        at_or_above: hashes[1],
    })
}

fn count_gate<S: Source>(
    g: &mut Graph<S>,
    nodes: &[Node],
    world: &[Node],
    bindings: &BTreeMap<Key, usize>,
    stable: u32,
    name: &str,
) -> Result<CountGate, Error> {
    let (sender, hash) = unrestricted(g, nodes, name)?;
    let gate = property(g, &sender, SEND, BOOL_OUT)?;
    let o = class(g, &gate, "PropertyGateEntityData")?;
    flag(&o, "Default", false)?;
    ports(g, &gate, &[BOOL_IN])?;
    events(g, &gate, &[OPEN])?;
    let objective = property(g, &gate, BOOL_IN, ACTIVE)?;
    class(g, &objective, "RaceObjectiveEntityData")?;
    let compare = event(g, &gate, OPEN, EQUAL)?;
    let o = class(g, &compare, "CompareIntEntityData")?;
    flag(&o, "TriggerOnStart", false)?;
    ports(g, &compare, &[A])?;
    events(g, &compare, &[IN])?;
    check(
        event(g, &compare, IN, ACTIVATED)? == objective,
        "count message activation objective",
    )?;
    let constant = match o.fields.get("B") {
        Some(Value::Int32(n)) => *n,
        _ => return Err(bad("count message constant")),
    };
    // Greater completes the same objective; no other event may complete it
    // from this comparison.
    check(
        g.event_sources(&objective, COMPLETE)?
            .iter()
            .any(|(s, p)| *s == compare && *p == GREATER),
        "count message completion",
    )?;
    let accessor = g.input(&compare, A)?;
    let input = property_of(g, &accessor)?;
    Ok(CountGate {
        objective: crate::chapter_notifications::stable(g, stable, &objective)?,
        manager: sender_manager(g, &sender, world, bindings)?,
        input,
        compare: constant,
        hash,
    })
}

#[cfg(test)]
mod tests;
