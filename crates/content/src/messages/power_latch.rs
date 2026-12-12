// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A restricted invitation sent through a power latch (#409, Build 02).
//! Installed `missionchapters/build02` (READ, research
//! `gap-grounding/briefs/g2-build02.txt`):
//!
//! - `build_02_obj01b_pho_invite_caralreadypowerful_01` (UniqueMessageSender
//!   #159, restrictor #122 with `build_02_obj01b_pho_invite_01` #171, both
//!   attached to `Obj01b Circuit Race` #141): its SendMessage is Bool #60's
//!   value (default false);
//! - Bool #60 is set only by `gatebyproperty` #9's Out; #9's In is
//!   CompareBool #67's OnTrue, which reads #141 IsActive (on change, not on
//!   start); #9's Bool is Bool #59 (default false);
//! - Bool #59 is set only by the two power comparisons' `A>=B`
//!   (CompareInt #86 of `Obj01 Msg 1`, #88 of `Obj01a Upgrade car HP`,
//!   [`crate::progression::delays::power`]).
//!
//! So the invitation is sent on `Obj01b Circuit Race`'s activation edge when
//! a power comparison found the car at or above its threshold. The other
//! member (#171, through Delay #89 1 s and EventGate #106, which #9's Out
//! closes) is the low-power path's and is not described here.
//! `gatebyproperty`'s own contents are checked where pursuits read it
//! (`progression::pursuits`, a CompareBool on Bool that opens and closes
//! an EventGate passing In to Out); this reader names the prefab only.
//!
//! OBSERVED, official `Career - Amy - Medium` flow 9: row 41291 (host
//! selector 106 method 2, flat 906) at 876.246 s since the first
//! telemetry epoch, ten seconds after the three completions of 866 s (the
//! 10 s `Obj01b Delay`); the client's read (method 3) at row 42502.
use super::conditional::*;
use super::*;
use crate::progression::delays::power::power_gated;
use std::collections::BTreeSet;

const GATE_BY_PROPERTY: &str = "gameplay/gatebyproperty";
const AT_LEAST: u32 = 2_088_727_237;

/// The latched member of a restrictor pair.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PowerLatched {
    /// The objective both members are attached to; its activation sends.
    pub objective: u64,
    pub manager: usize,
    /// The latched member's message.
    pub hash: u32,
    /// The other member's message (never sent by this rule).
    pub other: u32,
    /// The power the latching comparisons require.
    pub power: u32,
}

impl AssetIndex {
    /// Resolve `pair[latched]` as the power-latched member of the
    /// restrictor pair `pair`, whose latch only the power comparisons of
    /// `gates` set; any other wiring is refused.
    pub fn power_latched_message(
        &mut self,
        pair: [&str; 2],
        latched: usize,
        gates: &BTreeSet<u64>,
    ) -> Result<PowerLatched, Error> {
        if latched > 1 || pair.iter().any(|s| s.is_empty() || s.len() > 512) || pair[0] == pair[1] {
            return Err(bad("power latch selection"));
        }
        let rules = self.identity.progression.clone();
        let bindings = self
            .scene_bindings(GAMEPLAY)?
            .into_iter()
            .filter(|b| b.class == MANAGER)
            .map(|b| ((b.asset.to_lowercase(), b.object), b.serializer))
            .collect();
        let stable = rules.ports["stable_id"];
        let mut graph = Graph::new(&mut self.assets);
        let nodes = graph.read(Site::root(&rules.main))?;
        let world = graph.read(Site::root(GAMEPLAY))?;
        read(
            &mut graph, &nodes, &world, &bindings, stable, pair, latched, gates,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn read<S: Source>(
    g: &mut Graph<S>,
    nodes: &[Node],
    world: &[Node],
    bindings: &BTreeMap<Key, usize>,
    stable: u32,
    pair: [&str; 2],
    latched: usize,
    gates: &BTreeSet<u64>,
) -> Result<PowerLatched, Error> {
    let Group {
        senders,
        objective,
        manager,
        hashes,
        ..
    } = group(g, nodes, world, bindings, pair)?;
    let sender = &senders[latched];
    let flag_site = property(g, sender, SEND, VALUE)?;
    plain_bool(g, &flag_site)?;
    let setters = g.event_sources(&flag_site, SET_TRUE)?;
    let [(prefab, OUT)] = setters.as_slice() else {
        return Err(bad("power latch flag setter"));
    };
    check(
        g.target_field(prefab, "Blueprint")?.0 == GATE_BY_PROPERTY,
        "power latch gate prefab",
    )?;
    let compare = event(g, prefab, IN, TRUE)?;
    check(
        activation(g, &compare)? == objective,
        "power latch activation objective",
    )?;
    let latch = property(g, prefab, BOOL, VALUE)?;
    let o = class(g, &latch, "BoolEntityData")?;
    flag(&o, "DefaultValue", false)?;
    ports(g, &latch, &[])?;
    // Two comparisons set the latch: `events` refuses a fan-in, so the
    // latch's event inputs are checked as one multiset of SetTrue.
    check(
        set_true_only(g, &latch)?,
        "power latch has other event inputs",
    )?;
    let (gated, compares) = power_gated(g, nodes, stable, gates)?;
    let setters: BTreeSet<_> = g
        .event_sources(&latch, SET_TRUE)?
        .into_iter()
        .map(|(site, port)| (port == AT_LEAST).then_some(site))
        .collect::<Option<_>>()
        .ok_or_else(|| bad("power latch setter event"))?;
    check(
        setters == compares.into_iter().collect::<BTreeSet<_>>(),
        "power latch setters are not the power comparisons",
    )?;
    let power = gated[0].power;
    check(
        gated.iter().all(|g| g.power == power),
        "power latch thresholds differ",
    )?;
    Ok(PowerLatched {
        objective: crate::chapter_notifications::stable(g, stable, &objective)?,
        manager,
        hash: hashes[latched],
        other: hashes[1 - latched],
        power,
    })
}

/// Whether every server event input of `site` is `SetTrue`.
fn set_true_only<S: Source>(g: &mut Graph<S>, site: &Site) -> Result<bool, Error> {
    let bus = g.source.object(&site.bus)?;
    let rows = bus
        .fields
        .get("EventConnections")
        .and_then(Value::as_array)
        .filter(|v| v.len() <= crate::scenes::MAX_GRAPH_OBJECTS)
        .ok_or_else(|| bad("power latch event table bound"))?;
    let mut any = false;
    for row in rows {
        let f = row
            .as_fields()
            .ok_or_else(|| bad("power latch event row"))?;
        let p = f
            .get("Target")
            .and_then(Value::as_pointer)
            .ok_or_else(|| bad("power latch event target"))?;
        if g.source.target(&site.bus.0, p)?.as_ref() != Some(&site.key) {
            continue;
        }
        let port = f
            .get("TargetEvent")
            .and_then(Value::as_fields)
            .and_then(|f| f.get("Id"))
            .and_then(Value::bits32);
        let server = f.get("TargetType").and_then(Value::as_enum_name)
            == Some("EventConnectionTargetType_Server");
        if port != Some(SET_TRUE) || !server {
            return Ok(false);
        }
        any = true;
    }
    Ok(any)
}

/// A server Bool, default false, with no property inputs, set only by
/// `SetTrue` events.
fn plain_bool<S: Source>(g: &mut Graph<S>, site: &Site) -> Result<(), Error> {
    let o = class(g, site, "BoolEntityData")?;
    flag(&o, "DefaultValue", false)?;
    ports(g, site, &[])?;
    events(g, site, &[SET_TRUE])
}

#[cfg(test)]
mod tests;
