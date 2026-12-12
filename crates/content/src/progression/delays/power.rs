// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! An objective completed by the participant's car power (#409, Build 02).
//! Installed `missionchapters/build02` (READ, research
//! `gap-grounding/briefs/g2-build02.txt` and `ids.out`):
//!
//! - `Obj01 Msg 1` (#142): CompareBool #82 (on change, not on start) reads
//!   #142 IsActive and its OnTrue opens PropertyGate #42 (default closed),
//!   whose Int input is `VehicleStatsProvider` #178's current maximum power
//!   (field -1458887796, `nfs_world::scoring::stats::MAX_HP`); the gate's
//!   output is CompareInt #86's A (on change, not on start; B = 350, the
//!   node's own constant); its `A>=B` completes #142;
//! - `Obj01a Upgrade car HP` (#136): the same shape, CompareBool #77,
//!   PropertyGate #41, `VehicleStatsProvider` #180, CompareInt #88 (B = 350).
//!
//! So the objective completes when it turns active with the car's power at
//! or above B, or when the power changes to at or above B while it is
//! active. The other completers of both objectives (#142: Delay #95, 20 s
//! after the low-power invitation is read; #136: `gatebyproperty` #17 after
//! the upgrade invitation is read) belong to the low-power path, which no
//! official recording shows yet; this reader returns only the power
//! comparison and does not describe them.
//!
//! OBSERVED, official `Career - Amy - Medium` (telemetry seconds): the
//! garage video's `BuildFMV02` completion at 746 s, then three objective
//! completions sharing 866 s (`Obj01 Delay` 120 s, `Obj01 Msg 1`, `Obj01a
//! Upgrade car HP`) and neither low-power invitation in the flows.
use super::*;
use crate::messages::conditional as c;

/// CompareInt "A" and its event "A>=B" (as `messages::power`).
const A: u32 = 177_636;
const AT_LEAST: u32 = 2_088_727_237;
/// PropertyGate Int input and output (as `messages::power`).
const INT_IN: u32 = 214_528_497;
const INT_OUT: u32 = (-1_510_504_872i32) as u32;
const CURRENT: u32 = nfs_world::scoring::stats::MAX_HP;
/// The highest power the comparison may name (the bound of
/// `messages::power::Invitation`).
const MAX_POWER: i32 = 1500;

/// An objective that completes once it is active and the participant's car
/// has at least `power` maximum horsepower.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PowerGate {
    pub objective: u64,
    /// The lowest maximum power that completes it (CompareInt B).
    pub power: u32,
}

impl AssetIndex {
    /// Resolve every requested power-gated objective across the whole
    /// progression, or fail; any node, port, flag or event outside the
    /// shape refuses.
    pub fn objective_power_gates(
        &mut self,
        objectives: &BTreeSet<u64>,
    ) -> Result<Vec<PowerGate>, Error> {
        let rules = self.identity.progression.clone();
        let stable = rules.ports["stable_id"];
        let mut graph = Graph::new(&mut self.assets);
        let nodes = graph.read(Site::root(&rules.main))?;
        let (gates, _) = power_gated(&mut graph, &nodes, stable, objectives)?;
        Ok(gates)
    }
}

/// The gates and, for each, the CompareInt site whose `A>=B` completes it.
pub(crate) fn power_gated<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    stable: u32,
    objectives: &BTreeSet<u64>,
) -> Result<(Vec<PowerGate>, Vec<Site>), Error> {
    if objectives.is_empty() || objectives.len() > MAX_DELAYS || objectives.contains(&0) {
        return Err(bad("power gate selection bound"));
    }
    let mut found = BTreeSet::new();
    let mut out = Vec::new();
    for node in nodes.iter().filter(|n| n.object.class == OBJECTIVE) {
        let objective = crate::chapter_notifications::stable(graph, stable, &node.site)?;
        if !objectives.contains(&objective) {
            continue;
        }
        if !found.insert(objective) {
            return Err(bad("duplicate power gate identity"));
        }
        let mut compares = Vec::new();
        for (source, port) in graph.event_sources(&node.site, COMPLETE)? {
            if port == AT_LEAST && graph.object(&source)?.class == "CompareIntEntityData" {
                compares.push(source);
            }
        }
        let [compare] = compares.as_slice() else {
            return Err(bad("power gate needs exactly one power comparison"));
        };
        let power = comparison(graph, compare, &node.site)?;
        out.push((PowerGate { objective, power }, compare.clone()));
    }
    if &found != objectives {
        return Err(bad("requested power gate missing"));
    }
    out.sort_by_key(|(g, _)| g.objective);
    Ok(out.into_iter().unzip())
}

/// The power comparison of `objective`: a server CompareInt (on change,
/// not on start) whose A is a PropertyGate's Int output, the gate opened by
/// the objective's activation edge, its Int input the vehicle stats
/// provider's current maximum power; B is the node's own constant.
pub(crate) fn comparison<S: Source>(
    graph: &mut Graph<S>,
    compare: &Site,
    objective: &Site,
) -> Result<u32, Error> {
    let o = c::class(graph, compare, "CompareIntEntityData")?;
    c::flag(&o, "TriggerOnPropertyChange", true)?;
    c::flag(&o, "TriggerOnStart", false)?;
    c::ports(graph, compare, &[A])?;
    c::events(graph, compare, &[])?;
    let power = match o.fields.get("B") {
        Some(Value::Int32(n)) if (1..=MAX_POWER).contains(n) => *n as u32,
        _ => return Err(bad("power gate threshold")),
    };
    let gate = c::property(graph, compare, A, INT_OUT)?;
    let g = c::class(graph, &gate, "PropertyGateEntityData")?;
    c::flag(&g, "Default", false)?;
    c::ports(graph, &gate, &[INT_IN])?;
    let opener = c::event(graph, &gate, c::OPEN, c::TRUE)?;
    c::check(
        c::activation(graph, &opener)? == *objective,
        "power gate activation objective",
    )?;
    let stats = c::property(graph, &gate, INT_IN, CURRENT)?;
    c::check(
        graph.object(&stats)?.class == "VehicleStatsProviderEntityData",
        "power gate vehicle stats provider",
    )?;
    c::ports(graph, &stats, &[])?;
    c::events(graph, &stats, &[])?;
    Ok(power)
}

#[cfg(test)]
mod tests;
