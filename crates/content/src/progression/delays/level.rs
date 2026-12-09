// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! An objective timer behind the participant's REP level (#409, gap 22).
//! Installed `missionchapters/dragrace01` (READ, research
//! `gap-grounding/briefs/g2-dragrace01.txt`):
//!
//! - `ThreadStartDelay` (#18) is active from the chapter enable;
//! - CompareBool #6 (Bool false, on change, not on start, AlwaysSend false)
//!   reads #18 IsActive, and its OnTrue fires CompareInt #7's `In`;
//! - CompareInt #7 (on change, not on start): A = the chapter interface's
//!   `RepLevel`, B = Int #10 (DefaultValue 10); its `A>=B` starts Delay #9
//!   (1 s, server world time), whose `Out` completes #18.
//!
//! So the delay starts when the objective turns active with the level at or
//! above B, or when the level changes to at or above B while it is active.
//! Official spike-easy (OBSERVED, world time): the REP level calculation
//! call (s5 m0 on `replevelcalculationlogic`) at 1,581.581 s, the next
//! objective's activation at 1,582.438 s and `ThreadStartDelay`'s
//! completion call at 1,582.541 s (telemetry 1601).
use super::*;
use crate::messages::conditional as c;

/// CompareInt "A", "B" and its event "A>=B" (as `messages::chapters`).
const A: u32 = 177_636;
const B: u32 = 177_639;
const AT_LEAST: u32 = 2_088_727_237;
/// The REP level's channel and link (READ: the chapter interface field -6377324,
/// the case-sensitive hash of "RepLevel", resolves through the progression to
/// `repscoreprogressionaccessors` object 6 on this channel at link 1929443483;
/// the link's own name is not resolved).
const REP_LEVEL: (&str, u32) = (
    "gameplay/progression/repscoreprogressionchannel",
    1_929_443_483,
);

/// A timer that starts once its objective is active and the participant's
/// REP level is at least `level`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LevelGatedDelay {
    pub objective: u64,
    /// The lowest REP level that starts the timer (CompareInt B).
    pub level: i32,
    pub duration: Duration,
}

impl AssetIndex {
    /// Resolve every requested level-gated timer across the whole
    /// progression, or fail; any node, port, flag or event outside the
    /// shape refuses.
    pub fn objective_level_gated_delays(
        &mut self,
        objectives: &BTreeSet<u64>,
    ) -> Result<Vec<LevelGatedDelay>, Error> {
        let rules = self.identity.progression.clone();
        let stable = rules.ports["stable_id"];
        let mut graph = Graph::new(&mut self.assets);
        let nodes = graph.read(Site::root(&rules.main))?;
        level_gated(&mut graph, &nodes, stable, objectives)
    }
}

pub(crate) fn level_gated<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    stable: u32,
    objectives: &BTreeSet<u64>,
) -> Result<Vec<LevelGatedDelay>, Error> {
    if objectives.is_empty() || objectives.len() > MAX_DELAYS || objectives.contains(&0) {
        return Err(bad("level gated delay selection bound"));
    }
    let mut found = BTreeSet::new();
    let mut out = Vec::new();
    for node in nodes.iter().filter(|n| n.object.class == OBJECTIVE) {
        let objective = crate::chapter_notifications::stable(graph, stable, &node.site)?;
        if !objectives.contains(&objective) {
            continue;
        }
        if !found.insert(objective) {
            return Err(bad("duplicate level gated delay identity"));
        }
        let (delay, port) = server_source(graph, &node.site, COMPLETE)?;
        if port != OUT {
            return Err(bad("level gated delay completion output"));
        }
        let seconds = delay_node(graph, &delay)?;
        let (compare, port) = server_source(graph, &delay, IN)?;
        if port != AT_LEAST {
            return Err(bad("level gated delay start"));
        }
        let o = c::class(graph, &compare, "CompareIntEntityData")?;
        c::flag(&o, "TriggerOnPropertyChange", true)?;
        c::flag(&o, "TriggerOnStart", false)?;
        c::ports(graph, &compare, &[A, B])?;
        c::events(graph, &compare, &[c::IN])?;
        // The comparison runs on the objective's own activation edge.
        let edge = c::event(graph, &compare, c::IN, c::TRUE)?;
        if c::activation(graph, &edge)? != node.site {
            return Err(bad("level gated delay activation objective"));
        }
        let level = graph.input(&compare, B)?;
        let level = constant(graph, &level)?;
        let input = graph.input(&compare, A)?;
        rep_level(graph, &input)?;
        out.push(LevelGatedDelay {
            objective,
            level,
            duration: Duration::from_secs_f32(seconds),
        });
    }
    if &found != objectives {
        return Err(bad("requested level gated delay missing"));
    }
    out.sort_by_key(|d| d.objective);
    Ok(out)
}

/// A server Int with no inputs: its default value.
fn constant<S: Source>(graph: &mut Graph<S>, source: &Endpoint) -> Result<i32, Error> {
    let o = graph.object(&source.site)?;
    c::check(o.class == "IntEntityData", "level gated delay level class")?;
    c::ports(graph, &source.site, &[])?;
    c::events(graph, &source.site, &[])?;
    match (o.fields.get("DefaultValue"), o.fields.get("IncDecValue")) {
        (Some(Value::Int32(n)), Some(Value::Int32(0))) => Ok(*n),
        _ => Err(bad("level gated delay level constant")),
    }
}

/// The participant's REP level, as the progression binds the chapter
/// interface's `RepLevel`: a read-only participant integer accessor
/// (`repscoreprogressionaccessors`) on the REP progression channel.
fn rep_level<S: Source>(graph: &mut Graph<S>, source: &Endpoint) -> Result<(), Error> {
    const ACCESSOR_VALUE: u32 = 731_416_433;
    const ACCESSOR_CHANNEL: u32 = (-2_045_894_198i32) as u32;
    c::check(
        source.port == ACCESSOR_VALUE,
        "level gated delay accessor output",
    )?;
    c::check(
        graph.object(&source.site)?.class == "IntParticipantPropertyAccessorEntityData",
        "level gated delay accessor class",
    )?;
    c::ports(graph, &source.site, &[])?;
    c::events(graph, &source.site, &[])?;
    let links = graph.links(&source.site, ACCESSOR_CHANNEL)?;
    let [link] = links.as_slice() else {
        return Err(bad("level gated delay accessor channel link"));
    };
    let channel = graph.target_field(&link.site, "ChannelAsset")?;
    c::check(
        channel.0 == REP_LEVEL.0 && link.port == REP_LEVEL.1,
        "level gated delay input is not the REP level",
    )
}

#[cfg(test)]
mod tests;
