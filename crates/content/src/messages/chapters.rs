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
//!
//! Crew 01 (installed `missionchapters/crew01`, read 2026-12-03, #409):
//! restrictor #52 groups the two Obj01 invitations. #92 highrep sends on And
//! #31 (In1 = interface field 1839700569, bound in `progression` to style01's
//! Obj01 Drift Contest Completed; In2 = Obj01 Drift trial IsActive); #91
//! invite01_01 sends through `missionprefabs/delayedobjectiveisactive` #11
//! (PropertyGate opened by a 5 s world Delay started on the IsActive edge).
//! The Obj02 invitations hang off `messagefork_aboveorbelow` #9, whose
//! Current is the chapter's own server Int #47 (Increment on ScoreResultFilter
//! #70 "position == 1" of Obj01's result reporter #59) and whose Target is
//! the chapter interface field -141474860, unbound in `progression`, default
//! `Int32 1`.
use super::conditional::*;
use super::*;
use crate::progression::results::{Compare, Requirement};
use std::{collections::BTreeSet, time::Duration};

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
/// IntEntityData's increment event.
const INCREMENT: u32 = 1_736_970_756;
/// The ParticipantResultReporter's reported event and result link, and a
/// ScoreResultFilter's pass event (as `progression::results`).
const REPORTED: u32 = 89_858_563;
const RESULT: u32 = 1_108_556_351;
const PASSED: u32 = 519_031_723;
/// IntEntityData's reset event (`nfs_world::scoring::nodes::RESET`).
const RESET: u32 = 229_946_160;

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

/// What sets one restrictor member's SendMessage.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Trigger {
    /// A committed-objective expression that requires the group's objective
    /// to be active.
    Gate(Gate),
    /// `missionprefabs/delayedobjectiveisactive` over the group's objective:
    /// a CompareBool (on change, not on start) starts a server world-time
    /// Delay on the objective's activation edge; the Delay opens a
    /// PropertyGate (WritePropertyOnOpenGate, no close) that then passes the
    /// objective's Active. An objective restored active counts as that
    /// change at session load (inferred from `reminderswitchgated`, the same
    /// CompareBool flags, E1026 flow 9; the server's `Restricting`).
    DelayedActive(Duration),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Member {
    pub hash: u32,
    pub trigger: Trigger,
}

/// One MessageRestrictor group: its members share the objective attachment,
/// participant and manager, and at most one of them is ever stored.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Restricted {
    pub objective: u64,
    pub manager: usize,
    /// In selection order.
    pub members: Vec<Member>,
}
impl Restricted {
    pub fn hashes(&self) -> impl Iterator<Item = u32> + '_ {
        self.members.iter().map(|m| m.hash)
    }
}

/// A server Int owned by the chapter graph (not persisted): `initial`, plus
/// `step` for every counted result (`counted`) whose score passes
/// `requirement` (the ScoreResultFilter that increments it).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResultCounter {
    /// The objective the counted results report to: the one the reporter
    /// completes ([`Counted::Completing`]) or the two-result objective whose
    /// race legs are counted ([`Counted::DualLegs`]).
    pub objective: u64,
    pub counted: Counted,
    pub requirement: Requirement,
    pub initial: i32,
    pub step: i32,
}

/// Which reported results increment a [`ResultCounter`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Counted {
    /// The result of the one reporter that completes the objective alone
    /// (crew01 #59 -> `Obj01 Drift trial`).
    Completing,
    /// Either race leg of the objective's two-result rule
    /// (`missionprefabs/persisterdualevent`, both leg reporters' result
    /// links; installed Build 03 #4 links 332056643/332056640 -> #54).
    /// `reset_after_first_leg`: the counter returns to its default this long
    /// after the rule's "either leg saved" output turns true (installed
    /// build03 CompareBool #26 on #4's -766449792 -> Delay #29 1 s -> Int
    /// #41 Reset), so a leg saved first never counts at the fork.
    DualLegs {
        reset_after_first_leg: Option<Duration>,
    },
}

/// The objective edge that decides a [`CounterFork`] (the fork prefab's
/// CompareBool input, through its instance input 1010522579).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Edge {
    /// `IsActive` turning true (crew01 Obj02 fork #9); the members are
    /// attached to the objective.
    Activated,
    /// `Completed` turning true (build03 fork #9 on the combined
    /// objective #48); the members carry no objective attachment.
    Completed,
}

/// `MessageFork_AboveOrBelow` whose Current is a [`ResultCounter`] and whose
/// Target is a constant: decided once, on `objective`'s `edge`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CounterFork {
    pub objective: u64,
    pub edge: Edge,
    pub manager: usize,
    pub counter: ResultCounter,
    pub threshold: i32,
    /// Sent when the counter is below the threshold, and at or above it.
    pub below: u32,
    pub at_or_above: u32,
}
impl CounterFork {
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

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Chapters {
    pub gated: Vec<Gated>,
    pub thresholds: Vec<Threshold>,
    pub counts: Vec<CountGate>,
    pub restricted: Vec<Restricted>,
    pub counters: Vec<CounterFork>,
}

/// The selection: gated senders by message asset, threshold forks as
/// (below, at-or-above) asset pairs, count gates by message asset,
/// restrictor pairs by their two member assets and counter forks as
/// (below, at-or-above) asset pairs.
#[derive(Clone, Debug, Default)]
pub struct Selection<'a> {
    pub gated: &'a [&'a str],
    pub thresholds: &'a [[&'a str; 2]],
    pub counts: &'a [&'a str],
    pub restricted: &'a [[&'a str; 2]],
    pub counters: &'a [[&'a str; 2]],
}

impl AssetIndex {
    pub fn chapter_messages(&mut self, selection: &Selection<'_>) -> Result<Chapters, Error> {
        let names: Vec<&str> = selection
            .gated
            .iter()
            .copied()
            .chain(selection.thresholds.iter().flatten().copied())
            .chain(selection.counts.iter().copied())
            .chain(selection.restricted.iter().flatten().copied())
            .chain(selection.counters.iter().flatten().copied())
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
    for pair in selection.restricted {
        out.restricted
            .push(restricted(g, nodes, world, bindings, stable, *pair)?);
    }
    for pair in selection.counters {
        out.counters
            .push(counter_fork(g, nodes, world, bindings, stable, *pair)?);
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
    let compare = &fork(g, &senders, &objective)?;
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

/// The `MessageFork_AboveOrBelow` body behind two restricted senders: each
/// SendMessage is a false-default Bool latched by the shared CompareInt's
/// Less (first sender) or AtLeast (second) output, and the comparison runs
/// once on `objective`'s activation edge. Returns the CompareInt.
fn fork<S: Source>(g: &mut Graph<S>, senders: &[Site], objective: &Site) -> Result<Site, Error> {
    let (compare, activation_edge) = fork_body(g, senders)?;
    check(
        activation(g, &activation_edge)? == *objective,
        "threshold message activation objective",
    )?;
    Ok(compare)
}

/// The fork body behind two restricted senders (as [`fork`]) decided on an
/// objective's `Completed` edge instead: the shared CompareInt's `In` is
/// the true edge of a CompareBool on the objective's `Completed`, with the
/// activation edge's flags. Returns the CompareInt and the objective.
fn completion_fork<S: Source>(g: &mut Graph<S>, senders: &[Site]) -> Result<(Site, Site), Error> {
    let (compare, edge) = fork_body(g, senders)?;
    let o = class(g, &edge, "CompareBoolEntityData")?;
    for (name, value) in [
        ("Bool", false),
        ("TriggerOnPropertyChange", true),
        ("TriggerOnStart", false),
        ("AlwaysSend", false),
    ] {
        flag(&o, name, value)?;
    }
    ports(g, &edge, &[BOOL])?;
    events(g, &edge, &[])?;
    let objective = property(g, &edge, BOOL, COMPLETED)?;
    class(g, &objective, "RaceObjectiveEntityData")?;
    Ok((compare, objective))
}

/// The two latches and the CompareInt they share; returns the CompareInt
/// and the event source of its `In` (the CompareBool true edge).
fn fork_body<S: Source>(g: &mut Graph<S>, senders: &[Site]) -> Result<(Site, Site), Error> {
    let [first, second] = senders else {
        return Err(bad("threshold message sender count"));
    };
    let latches = [
        property(g, first, SEND, VALUE)?,
        property(g, second, SEND, VALUE)?,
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
    let compare = compares.remove(0);
    let o = class(g, &compare, "CompareIntEntityData")?;
    flag(&o, "TriggerOnPropertyChange", false)?;
    flag(&o, "TriggerOnStart", false)?;
    ports(g, &compare, &[A, B])?;
    events(g, &compare, &[IN])?;
    let edge = event(g, &compare, IN, TRUE)?;
    Ok((compare, edge))
}

/// Whether `gate` can only be open while `objective` is active: a direct
/// Active term, or a conjunction with one.
fn requires_active(gate: &Gate, objective: u64) -> bool {
    match gate {
        Gate::Active(id) => *id == objective,
        Gate::And(a, b) => requires_active(a, objective) || requires_active(b, objective),
        _ => false,
    }
}

/// A restrictor group of exactly the two selected senders. Each member is
/// either an objective expression that needs the group's objective active or
/// `delayedobjectiveisactive` over that objective; anything else refuses.
fn restricted<S: Source>(
    g: &mut Graph<S>,
    nodes: &[Node],
    world: &[Node],
    bindings: &BTreeMap<Key, usize>,
    stable: u32,
    selected: [&str; 2],
) -> Result<Restricted, Error> {
    let Group {
        senders,
        objective,
        manager,
        hashes,
        ..
    } = group(g, nodes, world, bindings, selected)?;
    let id = crate::chapter_notifications::stable(g, stable, &objective)?;
    let mut members = Vec::new();
    for (sender, hash) in senders.iter().zip(hashes) {
        let input = g.input(sender, SEND)?;
        let trigger =
            if input.port == BOOL_OUT && g.object(&input.site)?.class == "PropertyGateEntityData" {
                Trigger::DelayedActive(delayed(g, &input, &objective)?)
            } else {
                let gate = expression(g, &input, stable, &mut 0)?;
                check(
                    requires_active(&gate, id),
                    "restricted message gate without its objective",
                )?;
                Trigger::Gate(gate)
            };
        members.push(Member { hash, trigger });
    }
    Ok(Restricted {
        objective: id,
        manager,
        members,
    })
}

/// A constant reaching `site`'s Int field `port`: an IntEntityData with no
/// inputs, or a prefab interface field that is unbound all the way up and
/// declares an `Int32` default.
fn constant<S: Source>(g: &mut Graph<S>, site: &Site, port: u32) -> Result<i32, Error> {
    let mut at = Endpoint {
        site: site.clone(),
        port,
    };
    for _ in 0..crate::scenes::MAX_GRAPH_DEPTH {
        let sources = g.property_sources(&at.site, at.port)?;
        // Only an interface field reached from inside its prefab instance
        // has a default to fall back on (below); the node's own field must
        // be connected.
        let source = match sources.as_slice() {
            [one] => one.clone(),
            [] => return Err(bad("counter fork unbound constant")),
            _ => return Err(bad("counter fork constant fan-in")),
        };
        let o = g.object(&source.site)?;
        match o.class.as_str() {
            "InterfaceDescriptorData" => {
                let mut parent = source.site.clone();
                let frame = parent
                    .parents
                    .pop()
                    .ok_or_else(|| bad("counter fork root interface"))?;
                parent.key = frame.reference;
                parent.bus = frame.bus;
                // Keep the interface for its default; step to the instance.
                let inner = source.clone();
                let outer = g.property_sources(&parent, source.port)?;
                match outer.as_slice() {
                    [] => return interface_int(g, &inner),
                    [_] => {
                        at = Endpoint {
                            site: parent,
                            port: source.port,
                        }
                    }
                    _ => return Err(bad("counter fork constant fan-in")),
                }
            }
            "IntEntityData" if source.port == VALUE => {
                class(g, &source.site, "IntEntityData")?;
                ports(g, &source.site, &[])?;
                events(g, &source.site, &[])?;
                return match o.fields.get("DefaultValue") {
                    Some(Value::Int32(n)) => Ok(*n),
                    _ => Err(bad("counter fork constant value")),
                };
            }
            _ => return Err(bad("counter fork constant source")),
        }
    }
    Err(bad("counter fork constant depth"))
}

fn interface_int<S: Source>(g: &mut Graph<S>, field: &Endpoint) -> Result<i32, Error> {
    let o = g.object(&field.site)?;
    check(
        o.class == "InterfaceDescriptorData",
        "counter fork constant interface",
    )?;
    let fields = o
        .fields
        .get("Fields")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("counter fork interface fields"))?;
    let mut found = fields
        .iter()
        .filter_map(Value::as_fields)
        .filter(|f| f.get("Id").and_then(Value::bits32) == Some(field.port));
    let (Some(f), None) = (found.next(), found.next()) else {
        return Err(bad("counter fork interface field"));
    };
    check(
        f.get("AccessType").and_then(Value::as_enum_name) == Some("FieldAccessType_Target")
            && f.get("ValueRef").and_then(Value::as_pointer)
                == Some(nfs_frostbite::ebx::Pointer::Null),
        "counter fork interface field access",
    )?;
    let text = f
        .get("Value")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("counter fork interface default"))?;
    match crate::scoring::interfaces::default(text)? {
        Some(nfs_world::scoring::value::Value::Integer(n)) => Ok(n),
        _ => Err(bad("counter fork interface default type")),
    }
}

/// The server Int a fork reads as Current: default `initial`, `step` per
/// Increment, incremented only by one ScoreResultFilter pass whose result
/// comes either from the reporter that completes one objective alone, or
/// from both leg reporters of the two-result instance that completes the
/// fork's own `objective` (the completion-edge fork). Only the leg counter
/// may also be Reset, and only by the instance's "either leg saved" edge
/// after a world-time delay.
fn result_counter<S: Source>(
    g: &mut Graph<S>,
    nodes: &[Node],
    stable: u32,
    counter: &Endpoint,
    objective: &Site,
) -> Result<ResultCounter, Error> {
    check(counter.port == VALUE, "result counter output")?;
    let o = class(g, &counter.site, "IntEntityData")?;
    ports(g, &counter.site, &[])?;
    let resets = !g.event_sources(&counter.site, RESET)?.is_empty();
    events(
        g,
        &counter.site,
        if resets {
            &[INCREMENT, RESET]
        } else {
            &[INCREMENT]
        },
    )?;
    let (Some(Value::Int32(initial)), Some(Value::Int32(step))) =
        (o.fields.get("DefaultValue"), o.fields.get("IncDecValue"))
    else {
        return Err(bad("result counter values"));
    };
    let filter = event(g, &counter.site, INCREMENT, PASSED)?;
    let f = g.object(&filter)?;
    check(
        f.class == "ScoreResultFilterEntityData",
        "result counter filter",
    )?;
    let op = f
        .fields
        .get("CompareOperation")
        .and_then(Value::as_enum_name)
        .and_then(Compare::from_name)
        .ok_or_else(|| bad("result counter filter operation"))?;
    let score = match f.fields.get("Score") {
        Some(Value::Int32(v)) => *v,
        Some(Value::UInt32(v)) => {
            i32::try_from(*v).map_err(|_| bad("result counter filter score"))?
        }
        _ => return Err(bad("result counter filter score")),
    };
    let tag = g.target_field(&filter, "ScoreId")?.0;
    let reporters = g.linked_sources(&filter, 0, 2)?;
    for reporter in &reporters {
        check(
            reporter.port == RESULT
                && g.object(&reporter.site)?.class == "ParticipantResultReporterEntityData",
            "result counter reporter",
        )?;
    }
    let (id, counted) = match reporters.as_slice() {
        [reporter] => {
            check(!resets, "result counter reset")?;
            // The objective that reporter completes, directly and alone.
            let mut completed = Vec::new();
            for node in nodes
                .iter()
                .filter(|n| n.object.class == "RaceObjectiveEntityData")
            {
                let sources = g.event_sources(&node.site, COMPLETE)?;
                if sources
                    .iter()
                    .any(|(s, p)| *s == reporter.site && *p == REPORTED)
                {
                    check(sources.len() == 1, "result counter objective completion")?;
                    completed.push(node.site.clone());
                }
            }
            let [objective] = completed.as_slice() else {
                return Err(bad("result counter objective"));
            };
            // The completion is a server event connection.
            crate::progression::delays::server_source(g, objective, COMPLETE)?;
            (
                crate::chapter_notifications::stable(g, stable, objective)?,
                Counted::Completing,
            )
        }
        [first, second] => {
            let instance = dual_instance(g, objective)?;
            // Two distinct reporters, each directly inside that instance.
            for reporter in [first, second] {
                check(
                    reporter.site.parents.len() == instance.parents.len() + 1
                        && reporter.site.parents.last()
                            == Some(&crate::graph::Frame {
                                bus: instance.bus.clone(),
                                reference: instance.key.clone(),
                            }),
                    "result counter leg reporter outside its two-result instance",
                )?;
            }
            check(first.site != second.site, "result counter leg reporters")?;
            let reset_after_first_leg = if resets {
                Some(leg_reset(g, &counter.site, &instance)?)
            } else {
                None
            };
            (
                crate::chapter_notifications::stable(g, stable, objective)?,
                Counted::DualLegs {
                    reset_after_first_leg,
                },
            )
        }
        _ => return Err(bad("result counter reporter count")),
    };
    Ok(ResultCounter {
        objective: id,
        counted,
        requirement: Requirement {
            tag,
            any: vec![(op, score)],
        },
        initial: *initial,
        step: *step,
    })
}

/// The `persisterdualevent` instance whose both-saved edge completes
/// `objective` through one server Delay (as `progression::results::dual`
/// reads it).
fn dual_instance<S: Source>(g: &mut Graph<S>, objective: &Site) -> Result<Site, Error> {
    use crate::progression::results::dual;
    let (delay, port) = crate::progression::delays::server_source(g, objective, COMPLETE)?;
    check(
        port == OUT && g.object(&delay)?.class == "DelayEntityData",
        "result counter two-result completion",
    )?;
    let (instance, event) = crate::progression::delays::server_source(g, &delay, IN)?;
    check(
        event == dual::BOTH
            && g.object(&instance)?.class.ends_with("ReferenceObjectData")
            && g.target_field(&instance, "Blueprint")?.0 == dual::PREFAB,
        "result counter two-result instance",
    )?;
    Ok(instance)
}

/// The leg counter's Reset: a world-time server Delay started by the true
/// edge of a CompareBool reading only `instance`'s "either leg saved"
/// output. Returns the delay.
fn leg_reset<S: Source>(
    g: &mut Graph<S>,
    counter: &Site,
    instance: &Site,
) -> Result<Duration, Error> {
    let delay = event(g, counter, RESET, OUT)?;
    let o = class(g, &delay, "DelayEntityData")?;
    for (name, value) in [
        ("AutoStart", false),
        ("RunOnce", false),
        ("RemoveDuplicateEvents", true),
    ] {
        flag(&o, name, value)?;
    }
    check(
        o.fields.get("Realm").and_then(Value::as_enum_name) == Some("Realm_Server")
            && o.fields.get("TimeDeltaType").and_then(Value::as_enum_name)
                == Some("TimeDeltaType_World"),
        "result counter reset clock",
    )?;
    ports(g, &delay, &[])?;
    events(g, &delay, &[IN])?;
    let edge = event(g, &delay, IN, TRUE)?;
    let c = class(g, &edge, "CompareBoolEntityData")?;
    for (name, value) in [
        ("Bool", false),
        ("TriggerOnPropertyChange", true),
        ("TriggerOnStart", false),
        ("AlwaysSend", false),
    ] {
        flag(&c, name, value)?;
    }
    ports(g, &edge, &[BOOL])?;
    events(g, &edge, &[])?;
    check(
        g.property_sources(&edge, BOOL)?
            == [Endpoint {
                site: instance.clone(),
                port: crate::progression::results::dual::ANY_SAVED,
            }],
        "result counter reset source",
    )?;
    match o.fields.get("Delay") {
        Some(Value::Float32(v)) if v.is_finite() && *v > 0. && *v <= 10. => {
            Ok(Duration::from_secs_f32(*v))
        }
        _ => Err(bad("result counter reset delay bound")),
    }
}

/// A counter fork: decided on its members' attached objective's activation
/// edge, or (members with no attachment) on the `Completed` edge of the
/// objective its CompareBool reads.
fn counter_fork<S: Source>(
    g: &mut Graph<S>,
    nodes: &[Node],
    world: &[Node],
    bindings: &BTreeMap<Key, usize>,
    stable: u32,
    selected: [&str; 2],
) -> Result<CounterFork, Error> {
    let (compare, objective, edge, manager, hashes) =
        match group(g, nodes, world, bindings, selected) {
            Ok(Group {
                senders,
                objective,
                manager,
                hashes,
                ..
            }) => {
                let compare = fork(g, &senders, &objective)?;
                (compare, objective, Edge::Activated, manager, hashes)
            }
            Err(attached) => {
                let Ok(super::conditional::Members {
                    senders,
                    manager,
                    hashes,
                    ..
                }) = detached_group(g, nodes, world, bindings, selected)
                else {
                    return Err(attached);
                };
                let (compare, objective) = completion_fork(g, &senders)?;
                (compare, objective, Edge::Completed, manager, hashes)
            }
        };
    let current = g.input(&compare, A)?;
    let counter = result_counter(g, nodes, stable, &current, &objective)?;
    // A completion-edge fork counts its own objective's legs; an
    // activation-edge fork counts another objective's completing result.
    check(
        matches!(
            (edge, counter.counted),
            (Edge::Activated, Counted::Completing) | (Edge::Completed, Counted::DualLegs { .. })
        ),
        "counter fork edge and counted results",
    )?;
    let threshold = constant(g, &compare, B)?;
    Ok(CounterFork {
        objective: crate::chapter_notifications::stable(g, stable, &objective)?,
        edge,
        manager,
        counter,
        threshold,
        below: hashes[0],
        at_or_above: hashes[1],
    })
}

#[cfg(test)]
mod tests;
