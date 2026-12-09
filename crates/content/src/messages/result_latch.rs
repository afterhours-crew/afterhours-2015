// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Result messages through a latch: an unrestricted unique sender whose
//! `SendMessage` is the value of one Bool (default false) that exactly one
//! event sets true, and nothing ever clears: a result reporter's report (any
//! reported result), or the pass of one ScoreResultFilter on that reporter's
//! result link. The message is sent once, at the reported result.
//!
//! Installed and official (#409): style01 #88 -> Bool #50 ->
//! `style_01_obj02_pho_feedback_01` (Manu Easy 860.487 s); outlaw02 #61 ->
//! Bool #31 -> `outlaw_02_obj02_msg_feedback_won_01` (MRO 3,041.280 s) and
//! #62 -> filter #75 (position == 1) -> Bool #32 ->
//! `outlaw_02_obj05_msg_feedback_goodresult_highrep_01` (long 473.395 s, in
//! the result's row); crew01 #58 -> filter #71 (position >= 4) -> Bool #32 ->
//! `crew_01_obj05_pho_invite_retry_01` (MRO 1,334.855 s, after a 5th place
//! of 5). A result that is not reported (a bust inside the event) sets no
//! latch. Any other sender, latch or setter wiring is refused.
use super::*;
use crate::progression::{
    conditions::Condition,
    results::{self, Identity, Requirement},
};
use std::collections::BTreeSet;

const SEND: u32 = 1_037_321_618;
const VALUE: u32 = 225_375_086;
const SET_TRUE: u32 = (-1_541_066_415i32) as u32;
const REPORTED: u32 = 89_858_563;
const PASSED: u32 = 519_031_723;

/// One latched result message.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Latched {
    /// The persisted message and its manager serializer.
    pub hash: u32,
    pub manager: usize,
    /// The reporter's event categories (its `DetailsReferer`): the result
    /// of a game mode carrying all of them is the reporter's.
    pub categories: BTreeSet<u32>,
    pub details: Identity,
    /// The reporter's `Enabled` input: it reports only while this holds.
    pub enabled: Condition,
    /// None: every reported result sets the latch. Some: only a result
    /// whose score passes the one authored filter does.
    pub requirement: Option<Requirement>,
}
impl Latched {
    /// Whether a reported result with this score sets the latch.
    pub fn accepts(&self, score: i32) -> bool {
        self.requirement.as_ref().is_none_or(|r| r.accepts(score))
    }
}

impl AssetIndex {
    /// Resolve every selected message asset as a latched result message of
    /// the main participant logic, in the order of the asset names; any
    /// other wiring is refused.
    pub fn result_latch_messages(
        &mut self,
        selected: &BTreeSet<String>,
    ) -> Result<Vec<Latched>, Error> {
        if selected.is_empty()
            || selected.len() > 32
            || selected.iter().any(|s| s.is_empty() || s.len() > 512)
        {
            return Err(bad("result latch selection bound"));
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
            )
        })
    }
}

fn read<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    world: &[Node],
    managers: &BTreeMap<Key, usize>,
    stable: u32,
    aliases: &BTreeMap<Site, Site>,
    selected: &BTreeSet<String>,
) -> Result<Vec<Latched>, Error> {
    let mut found = BTreeMap::new();
    for node in nodes
        .iter()
        .filter(|n| n.object.class == "UniqueMessageSenderEntityData")
    {
        let asset = graph.target_field(&node.site, "MessageAsset")?;
        if !selected.contains(&asset.0) {
            continue;
        }
        // Unrestricted, persisted, with SendMessage as its only input.
        if graph.input_ports(&node.site)? != [SEND]
            || results::event_inputs(graph, &node.site)? != 0
        {
            return Err(bad("result latch sender has additional state"));
        }
        let (hash, manager) = results::feedback_sender(graph, node, world, managers)?;
        let sources = graph.property_sources(&node.site, SEND)?;
        let [flag] = sources.as_slice() else {
            return Err(bad("result latch sender input"));
        };
        let latch = graph.object(&flag.site)?;
        if flag.port != VALUE
            || latch.class != "BoolEntityData"
            || latch.fields.get("DefaultValue").and_then(Value::as_bool) != Some(false)
            || !graph.input_ports(&flag.site)?.is_empty()
        {
            return Err(bad("result latch is not a plain false Bool"));
        }
        // Exactly one event reaches the latch, and it sets it true.
        let setters = graph.event_sources(&flag.site, SET_TRUE)?;
        let [(setter, event)] = setters.as_slice() else {
            return Err(bad("result latch needs exactly one setter"));
        };
        if results::event_inputs(graph, &flag.site)? != 1 {
            return Err(bad("result latch has other event inputs"));
        }
        let (reporter, requirement) = match (graph.object(setter)?.class.as_str(), *event) {
            ("ParticipantResultReporterEntityData", REPORTED) => (setter.clone(), None),
            ("ScoreResultFilterEntityData", PASSED) => {
                let (reporter, tag, compare) = results::result_filter(graph, setter)?;
                (
                    reporter,
                    Some(Requirement {
                        tag,
                        any: vec![compare],
                    }),
                )
            }
            _ => return Err(bad("unsupported result latch setter")),
        };
        let rule =
            results::reporter_rule(graph, nodes, world, managers, stable, &reporter, aliases)?;
        let latched = Latched {
            hash,
            manager,
            categories: rule.categories,
            details: rule.details,
            enabled: rule.enabled,
            requirement,
        };
        if found.insert(asset.0, latched).is_some() {
            return Err(bad("result latch message has multiple senders"));
        }
    }
    if found.keys().cloned().collect::<BTreeSet<_>>() != *selected {
        return Err(bad("selected result latch message missing"));
    }
    Ok(found.into_values().collect())
}

#[cfg(test)]
mod tests;
