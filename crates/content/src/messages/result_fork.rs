// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A won-or-lost-and-REP invitation fork (`missionprefabs/
//! messagefork_wonorlostandrep`): four restricted senders of one objective,
//! split first by the last reported result of one reporter (won: position
//! equal to 1; lost: position not equal to 1) and then, when the objective
//! becomes active, by the total REP against a constant (below, or at and
//! above), exactly as `messagefork_aboveorbelow` splits a threshold pair.
//!
//! READ, installed `missionchapters/speed01` (#409, gap 3; scratch
//! `gap-grounding/briefs/slim-speed01.txt`, `g2-speed01.txt`, prefab
//! internals `prefabs.txt:98-123`): fork #9 groups
//! `speed_01_obj04_pho_invite_won_lowrep_01` (#248),
//! `..._won_highrep_01` (#232), `..._lost_lowrep_01` (#223) and
//! `..._lost_highrep_01` (#219), all attached to `Obj4` (#181). Its
//! interface reads `Obj4`'s IsActive (slim:355), the chapter interface's
//! total REP (slim:368) and Int #125 = 100,000 (slim:68, 283); sprint
//! reporter #173's result links to the prefab's two filters (g2:541).
//! Inside (prefabs.txt): filter #7 (position == 1) opens PropertyGate #3
//! and closes #4, filter #6 (position != 1) opens #4 and closes #3; each
//! gate (Default true, WritePropertyOnOpenGate) passes the objective's
//! IsActive to one `messagefork_aboveorbelow` (#1 won, #2 lost). The won
//! at-or-above member is sent through Or #156 (slim:383, 406), whose other
//! input is `delayedobjectiveisactive` #24 over `Obj4` (slim:381-382): the
//! installed fallback that sends it when `Obj4` has been active for the
//! prefab's delay with no member stored.
//! READ, the delay: `Obj4`'s Active input is exactly `Obj04 Delay`'s
//! Completed; the reader checks it and refuses a delay whose completion
//! does not activate the fork's objective.
//! OBSERVED, official spike-easy (world ms, families-evidence
//! `tl-spike-easy-all.txt` lines 20155-20168 and 20303-20307, extract in
//! scratch `lane-fork/probes/official-979-990.txt`): after the sprint's 3rd
//! place (result row 979138), `Obj04 Delay`'s expiry row 984132 holds, in
//! this order, s27 m0 (progression 408, 00000), s106 m2 (sub-level 169, 37
//! bits 1000000000001000110001011000000000100, the message add) and s18 m2
//! (progression 408, 00000). INFERRED, not traced: the add carries
//! `..._lost_highrep_01`, because its bits hold 110001011 (395, that
//! message's flat number). The client reads it at 1007218 (s106 m3,
//! sub-level 169, participant 362, 31 bits 1000000000001000110001011110000)
//! and the host row 1007330 is, in this order, s104 m1 (224, 00000), s53 m1
//! (224, participant 362, 00000), s105 m0 (224, 00000) and s6 m0 (224,
//! participant 362, 37 bits 0000000000000000000000000000000000011).
//! INFERRED: the session was at REP level 7, above 100,000 total REP (from
//! the unlock row and the installed level thresholds; no REP value is in
//! these rows).
use super::conditional::*;
use super::result_latch::Latched;
use super::*;
use crate::progression::{
    delays::Delay,
    results::{self, Compare, Requirement},
};
use std::time::Duration;

/// CompareInt "A", "B", its events "A<B" and "A>=B".
const A: u32 = 177_636;
const B: u32 = 177_639;
const LESS: u32 = 193_445_146;
const AT_LEAST: u32 = 2_088_727_237;
/// ScoreResultFilterEntityData's event when the result's score passes.
const PASSED: u32 = 519_031_723;
/// IntParticipantPropertyAccessor "Value" and its channel link.
const ACCESSOR_VALUE: u32 = 731_416_433;
const ACCESSOR_CHANNEL: u32 = (-2_045_894_198i32) as u32;
/// The total REP accessor's channel and link (as `won_feedback`).
const TOTAL_REP: (&str, u32) = (
    "gameplay/progression/repscoreprogressionchannel",
    (-1_147_313_331i32) as u32,
);

/// One won-or-lost-and-REP fork, as the server reads it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResultFork {
    /// The manager serializer of all four members.
    pub manager: usize,
    /// The objective the four members attach to; its activation decides.
    pub objective: u64,
    /// The REP threshold of both branches.
    pub threshold: i32,
    /// Won below, won at or above, lost below, lost at or above.
    pub members: [u32; 4],
    /// The reporter's rule and the lost branch's filter (the latched
    /// lost at-or-above member).
    pub lost: Latched,
    /// The won branch's filter on the same reporter.
    pub won: Requirement,
    /// The installed fallback of the won at-or-above member: sent once the
    /// objective has been active this long with no member stored.
    pub fallback: Duration,
    /// The delay objective whose completion activates `objective` (the
    /// objective's Active input is exactly its Completed; checked).
    pub delay: Delay,
}

/// A reported result's branch, as the fork's gates hold it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Branch {
    Won,
    Lost,
}

impl ResultFork {
    /// The branch a reported result at `position` selects (the gate its
    /// filter opens); None when neither filter passes.
    pub fn branch(&self, position: i32) -> Option<Branch> {
        match (self.won.accepts(position), self.lost.accepts(position)) {
            (true, false) => Some(Branch::Won),
            (false, true) => Some(Branch::Lost),
            _ => None,
        }
    }
    /// The member the installed fork sends for `branch` and a total REP of
    /// `rep` when the objective becomes active.
    pub fn installed(&self, branch: Branch, rep: i32) -> u32 {
        let above = usize::from(rep >= self.threshold);
        match branch {
            Branch::Won => self.members[above],
            Branch::Lost => self.members[2 + above],
        }
    }
    /// The member an official row shows: only the lost at-or-above member
    /// (spike-easy 984132, flat 395, INFERRED from the add's bits). None for
    /// every other member: no official recording sends it. A decision was
    /// made (d8, round 26): the session sends [`Self::installed`] for every
    /// branch and REP side, and a member this returns None for is labelled
    /// INSTALLED-ONLY wherever it is asserted.
    pub fn built(&self, branch: Branch, rep: i32) -> Option<u32> {
        (branch == Branch::Lost && rep >= self.threshold).then_some(self.members[3])
    }
}

impl AssetIndex {
    /// Resolve one won-or-lost-and-REP fork from its four member assets
    /// (won below, won at or above, lost below, lost at or above), with the
    /// delay objective whose completion activates their objective. Refused:
    /// members in another order, a delay whose Completed is not exactly the
    /// objective's Active input, and the other wiring the reader checks
    /// (gates, filters, threshold, fallback). The delay's duration is the
    /// caller's (`objective_delays`) and is not checked here.
    pub fn result_fork_messages(
        &mut self,
        selected: [&str; 4],
        delay: Delay,
    ) -> Result<ResultFork, Error> {
        if selected.iter().any(|s| s.is_empty() || s.len() > 512)
            || delay.objective == 0
            || delay.duration.is_zero()
        {
            return Err(bad("result fork selection"));
        }
        let ports = &self.identity.progression.ports;
        let activation = (ports["active"], ports["completed"]);
        self.with_result_graph(|graph, context| {
            read(
                graph,
                &context.nodes,
                &context.world,
                &context.managers,
                context.stable,
                &context.aliases,
                selected,
                (delay, activation),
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
    (delay, (active, completed)): (Delay, (u32, u32)),
) -> Result<ResultFork, Error> {
    let Group {
        senders,
        objective,
        manager,
        hashes,
        ..
    } = group::<_, 4>(g, nodes, world, managers, selected)?;
    let objective_id = crate::chapter_notifications::stable(g, stable, &objective)?;
    check(
        objective_id != delay.objective,
        "result fork delay is its own objective",
    )?;
    // The objective's Active input is exactly the delay objective's
    // Completed: the delay's completion activates it.
    let activator = g.input(&objective, active)?;
    check(
        activator.port == completed
            && g.object(&activator.site)?.class == "RaceObjectiveEntityData"
            && crate::chapter_notifications::stable(g, stable, &activator.site)? == delay.objective,
        "result fork delay does not activate its objective",
    )?;
    // The won at-or-above member: an Or of the won latch and the
    // `delayedobjectiveisactive` fallback over the objective.
    let won_high = g.input(&senders[1], SEND)?;
    check(
        won_high.port == OUT && g.object(&won_high.site)?.class == "OrEntityData",
        "result fork won at-or-above member is not an Or",
    )?;
    let [a, b] = or(g, &won_high.site)?;
    let (won_high, fallback) = if a.port == VALUE { (a, b) } else { (b, a) };
    let fallback = delayed(g, &fallback, &objective)?;
    let won_low = g.input(&senders[0], SEND)?;
    let lost_low = g.input(&senders[2], SEND)?;
    let lost_high = g.input(&senders[3], SEND)?;
    let (won_compare, won_gate) = side(g, &won_low, &won_high, &objective)?;
    let (lost_compare, lost_gate) = side(g, &lost_low, &lost_high, &objective)?;
    check(won_gate != lost_gate, "result fork shares one gate")?;
    let won_threshold = threshold(g, &won_compare)?;
    let lost_threshold = threshold(g, &lost_compare)?;
    check(
        won_threshold == lost_threshold,
        "result fork thresholds differ",
    )?;
    // Each gate is opened by one filter and closed by the other.
    let won_open = event(g, &won_gate, OPEN, PASSED)?;
    let won_close = event(g, &won_gate, CLOSE, PASSED)?;
    let lost_open = event(g, &lost_gate, OPEN, PASSED)?;
    let lost_close = event(g, &lost_gate, CLOSE, PASSED)?;
    check(
        won_open == lost_close && lost_open == won_close && won_open != lost_open,
        "result fork gates are not crossed",
    )?;
    let (won_reporter, won_tag, won_compare) = results::result_filter(g, &won_open)?;
    let (lost_reporter, lost_tag, lost_compare) = results::result_filter(g, &lost_open)?;
    check(
        won_reporter == lost_reporter && won_tag == lost_tag,
        "result fork filters read different results",
    )?;
    // The two filters must split every position: won exactly 1, lost every
    // other (the installed pair; any other pair is refused).
    check(
        won_compare == (Compare::Equal, 1) && lost_compare == (Compare::NotEqual, 1),
        "result fork filters are not won == 1 and lost != 1",
    )?;
    let rule = results::reporter_rule(g, nodes, world, managers, stable, &won_reporter, aliases)?;
    Ok(ResultFork {
        manager,
        objective: objective_id,
        threshold: won_threshold,
        members: hashes,
        lost: Latched {
            hash: hashes[3],
            manager,
            categories: rule.categories.clone(),
            details: rule.details.clone(),
            enabled: rule.enabled.clone(),
            requirement: Some(Requirement {
                tag: lost_tag,
                any: vec![lost_compare],
            }),
        },
        won: Requirement {
            tag: won_tag,
            any: vec![won_compare],
        },
        fallback,
        delay,
    })
}

/// One `messagefork_aboveorbelow` behind a PropertyGate: two plain false
/// Bools set by one CompareInt's A<B and A>=B, compared once when a
/// CompareBool sees the gate's output turn true, the gate passing the
/// objective's IsActive. Returns the comparison and the gate.
fn side<S: Source>(
    g: &mut Graph<S>,
    below: &Endpoint,
    above: &Endpoint,
    objective: &Site,
) -> Result<(Site, Site), Error> {
    let mut compares = Vec::new();
    for (latch, output) in [(below, LESS), (above, AT_LEAST)] {
        check(latch.port == VALUE, "result fork latch output")?;
        let o = class(g, &latch.site, "BoolEntityData")?;
        flag(&o, "DefaultValue", false)?;
        ports(g, &latch.site, &[])?;
        events(g, &latch.site, &[SET_TRUE])?;
        compares.push(event(g, &latch.site, SET_TRUE, output)?);
    }
    check(below.site != above.site, "result fork distinct latches")?;
    check(compares[0] == compares[1], "result fork shared comparison")?;
    let compare = compares.remove(0);
    let o = class(g, &compare, "CompareIntEntityData")?;
    flag(&o, "TriggerOnPropertyChange", false)?;
    flag(&o, "TriggerOnStart", false)?;
    ports(g, &compare, &[A, B])?;
    events(g, &compare, &[IN])?;
    let edge = event(g, &compare, IN, TRUE)?;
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
    let gate = property(g, &edge, BOOL, BOOL_OUT)?;
    let o = class(g, &gate, "PropertyGateEntityData")?;
    flag(&o, "Default", true)?;
    flag(&o, "WritePropertyOnOpenGate", true)?;
    ports(g, &gate, &[BOOL_IN])?;
    events(g, &gate, &[OPEN, CLOSE])?;
    check(
        property(g, &gate, BOOL_IN, ACTIVE)? == *objective,
        "result fork gate does not pass the objective's IsActive",
    )?;
    Ok((compare, gate))
}

/// The comparison's constant B, its A the total REP.
fn threshold<S: Source>(g: &mut Graph<S>, compare: &Site) -> Result<i32, Error> {
    let accessor = g.input(compare, A)?;
    check(
        accessor.port == ACCESSOR_VALUE
            && g.object(&accessor.site)?.class == "IntParticipantPropertyAccessorEntityData",
        "result fork REP accessor",
    )?;
    let links = g.links(&accessor.site, ACCESSOR_CHANNEL)?;
    let [link] = links.as_slice() else {
        return Err(bad("result fork REP accessor channel link"));
    };
    let channel = g.target_field(&link.site, "ChannelAsset")?;
    check(
        channel.0 == TOTAL_REP.0 && link.port == TOTAL_REP.1,
        "result fork comparison does not read the total REP",
    )?;
    let number = property(g, compare, B, VALUE)?;
    let o = class(g, &number, "IntEntityData")?;
    ports(g, &number, &[])?;
    events(g, &number, &[])?;
    match o.fields.get("DefaultValue") {
        Some(Value::Int32(n)) => Ok(*n),
        _ => Err(bad("result fork threshold constant")),
    }
}

#[cfg(test)]
mod tests;
