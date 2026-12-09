// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A unique sender behind its objective's `IsActive` and a participant
//! context guard (#409, gap 22). Installed `missionchapters/dragrace01`
//! (READ, research `gap-grounding/briefs/g2-dragrace01.txt`): sender #19
//! (`dragracing_01_pho_advice_3`, no restrictor) sends on And #4 (In1 =
//! `TravisIntro` #17 IsActive, In2 = Or #14), Or #14 = Not #12 (the in-context
//! output of ParticipantContextReporter #15, categories `dragrace`, Active =
//! #17 IsActive) or Not #13 (BoolParticipantPropertyAccessor #5).
//!
//! The server builds only the branch the official recording holds: the
//! participant is not held by an event with the reporter's categories
//! (spike-easy 1,702.338 s, inside the ordinary `time_trial_032`). The
//! participant bool the other branch reads is not identified, so while the
//! participant is in such an event the server sends nothing (not built).
use super::conditional::*;
use super::*;
use std::collections::BTreeSet;

/// The participant context reporter's in-context output (as
/// `won_feedback`; READ speed01 #166 -> #83).
const IN_CONTEXT: u32 = (-555_819_444i32) as u32;
const REPORTER: &str = "ParticipantContextReporterEntityData";
const BOOL_ACCESSOR: &str = "BoolParticipantPropertyAccessorEntityData";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Guarded {
    pub objective: u64,
    pub hash: u32,
    pub manager: usize,
    /// The reporter's `GameModeCategory` hashes: while the participant is
    /// held by an event with any of them, the server does not send.
    pub categories: BTreeSet<u32>,
}

impl AssetIndex {
    /// Resolve every selected context-guarded sender, or fail.
    pub fn context_guarded_messages(
        &mut self,
        selected: &BTreeSet<String>,
    ) -> Result<Vec<Guarded>, Error> {
        if selected.is_empty()
            || selected.len() > 16
            || selected.iter().any(|s| s.is_empty() || s.len() > 512)
        {
            return Err(bad("guarded invitation selection bound"));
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
            selected,
        )
    }
}

fn read<S: Source>(
    g: &mut Graph<S>,
    nodes: &[Node],
    world: &[Node],
    bindings: &BTreeMap<Key, usize>,
    stable: u32,
    selected: &BTreeSet<String>,
) -> Result<Vec<Guarded>, Error> {
    let mut found = BTreeMap::new();
    for node in nodes
        .iter()
        .filter(|n| n.object.class == "UniqueMessageSenderEntityData")
    {
        let asset = g.target_field(&node.site, "MessageAsset")?;
        if !selected.contains(&asset.0) {
            continue;
        }
        let o = g.object(&node.site)?;
        flag(&o, "SendMessage", false)?;
        flag(&o, "HasMessageRestrictor", false)?;
        ports(g, &node.site, &[SEND])?;
        events(g, &node.site, &[])?;
        let and = property(g, &node.site, SEND, OUT)?;
        let o = class(g, &and, "AndEntityData")?;
        check(
            o.fields.get("InputCount").and_then(Value::bits32) == Some(2),
            "guarded invitation AND count",
        )?;
        ports(g, &and, &OR_INPUTS)?;
        events(g, &and, &[])?;
        let objective = property(g, &and, OR_INPUTS[0], ACTIVE)?;
        class(g, &objective, "RaceObjectiveEntityData")?;
        let either = property(g, &and, OR_INPUTS[1], OUT)?;
        let [first, second] = or(g, &either)?;
        let mut reporter = None;
        let mut accessor = None;
        for input in [first, second] {
            check(input.port == OUT, "guarded invitation NOT output")?;
            class(g, &input.site, "NotEntityData")?;
            ports(g, &input.site, &[IN])?;
            events(g, &input.site, &[])?;
            let source = g.input(&input.site, IN)?;
            let kind = g.object(&source.site)?.class;
            if kind == REPORTER && source.port == IN_CONTEXT && reporter.is_none() {
                reporter = Some(source.site);
            } else if kind == BOOL_ACCESSOR && accessor.is_none() {
                accessor = Some(source.site);
            } else {
                return Err(bad("guarded invitation NOT input"));
            }
        }
        let (Some(reporter), Some(_)) = (reporter, accessor) else {
            return Err(bad("guarded invitation guard pair"));
        };
        // The reporter reports only while the objective is active.
        let o = class(g, &reporter, REPORTER)?;
        flag(&o, "Active", false)?;
        events(g, &reporter, &[])?;
        let active = g.input_ports(&reporter)?;
        let [active] = active.as_slice() else {
            return Err(bad("guarded invitation reporter inputs"));
        };
        check(
            property(g, &reporter, *active, ACTIVE)? == objective,
            "guarded invitation reporter objective",
        )?;
        let categories = crate::events::intro::results::categories(g, &reporter)?;
        check(
            !categories.is_empty(),
            "guarded invitation reporter categories",
        )?;
        let message = g.source.object(&asset)?;
        check(
            message.class == "MessageAsset"
                && message.fields.get("Persisted") == Some(&Value::Bool(true)),
            "guarded invitation must be a durable message",
        )?;
        let guarded = Guarded {
            objective: crate::chapter_notifications::stable(g, stable, &objective)?,
            hash: bits32(
                message
                    .fields
                    .get("HashId")
                    .ok_or_else(|| bad("guarded invitation hash"))?,
            )?,
            manager: sender_manager(g, &node.site, world, bindings)?,
            categories,
        };
        if found.insert(asset.0, guarded).is_some() {
            return Err(bad("guarded invitation has multiple senders"));
        }
    }
    if found.keys().cloned().collect::<BTreeSet<_>>() != *selected {
        return Err(bad("selected guarded invitation missing"));
    }
    Ok(found.into_values().collect())
}

#[cfg(test)]
mod tests;
