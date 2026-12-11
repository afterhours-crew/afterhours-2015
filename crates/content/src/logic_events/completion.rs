// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The networked rows of a mission chapter that an objective's completion
//! fires on the main progression root (proposal
//! `specs/proposals/progression-fires-at-an-objective-completion.md`).
//!
//! READ (installed mission chapters): a `RaceObjectiveEntityData` is
//! completed by one server event row `source.port -> objective.Complete`.
//! The same source carries networked rows of the chapter's bus:
//!
//! - rows of the same source event to the chapter's interface (a result
//!   reporter's reported event, a score filter's pass, an event gate's or
//!   a prefab's output);
//! - for a video mission prefab, its telemetry output's row to a
//!   `TelemetryHookEntityData`.
//!
//! The objective's `IsActive` drives an `objectivedebugprintcontroller`
//! prefab, directly or through the objective's `syncedand` gate; the
//! controller's Hide row is networked.
//!
//! OBSERVED (official mro-easy and manu-easy, every fire on the main
//! progression root after the session's start): a completion sends the
//! telemetry row, the Hide row, the same-event rows, in that order.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

const OBJECTIVE: &str = "RaceObjectiveEntityData";
/// RaceObjectiveEntityData input event Complete (as `progression::results`).
const COMPLETE: u32 = 448_895_852;
const TELEMETRY: &str = "TelemetryHookEntityData";
const GATE: &str = "/syncedand";
const PREFAB: &str = "LogicPrefabReferenceObjectData";
/// Rows one completion may fire (installed maximum 2).
pub const MAX_COMPLETION_FIRES: usize = 8;

/// One row an objective's completion fires on the main progression root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompletionFire {
    /// The registered bus (the fire's entity number).
    pub bus: u32,
    /// The row of that bus's `EventConnections` (the fire's event number).
    pub ordinal: u32,
    /// A video mission's telemetry row (its `OnSkipVideo` row, the same row
    /// as the narrative catalog's `skip_rows`): the host sends it once, as
    /// the player variant carrying the participant's player index, at the
    /// client's VideoSkipped, so a completion's own fires leave it out.
    /// OBSERVED, every telemetry-row fire of the official captures (5 of 5):
    /// mro-easy 681.749 s `[29]` and 1,887.963 s `[20]` with player 3,
    /// manu-easy 122.981 s `[38]` and 458.784 s `[31]` with player 7,
    /// spike-circuit 603.728 s `[96]` with player 5; in each capture that is
    /// the runtime index of the recording account's Player record (persona
    /// 1010416473853), and every Hide and same-event row beside them has no
    /// player. TRACED: the host's builder (0x143978160) makes the plain class
    /// (vtable 0x14201b778) without a source object and a player variant
    /// (0x14201b818 / 0x14201b7c8, a 32-bit player at +0x50/+0x54) with one.
    pub telemetry: bool,
}

struct Row {
    ordinal: u32,
    source: Key,
    port: u32,
    target: Key,
    target_port: u32,
    networked: bool,
}

fn pointer<S: Source>(
    graph: &mut Graph<S>,
    bus: &Node,
    fields: &nfs_frostbite::ebx::Fields,
    name: &str,
) -> Result<Option<Key>, Error> {
    let pointer = fields
        .get(name)
        .and_then(Value::as_pointer)
        .ok_or_else(|| bad("completion fire endpoint pointer"))?;
    graph.source.target(&bus.site.key.0, pointer)
}

fn event_rows<S: Source>(graph: &mut Graph<S>, bus: &Node) -> Result<Vec<Row>, Error> {
    let rows = bus
        .object
        .fields
        .get("EventConnections")
        .and_then(Value::as_array)
        .filter(|r| r.len() <= MAX_EVENTS)
        .ok_or_else(|| bad("event table bound"))?;
    let mut out = Vec::new();
    for (ordinal, row) in rows.iter().enumerate() {
        let fields = row.as_fields().ok_or_else(|| bad("event row"))?;
        let id = |name: &str| {
            fields
                .get(name)
                .and_then(Value::as_fields)
                .and_then(|f| f.get("Id"))
                .ok_or_else(|| bad("event port"))
                .and_then(bits32)
        };
        let (Some(source), Some(target)) = (
            pointer(graph, bus, fields, "Source")?,
            pointer(graph, bus, fields, "Target")?,
        ) else {
            continue;
        };
        let networked = delivery(
            fields
                .get("TargetType")
                .ok_or_else(|| bad("event row field"))?,
        )?
        .is_some();
        out.push(Row {
            ordinal: ordinal as u32,
            source,
            port: id("SourceEvent")?,
            target,
            target_port: id("TargetEvent")?,
            networked,
        });
    }
    Ok(out)
}

fn property_rows<S: Source>(graph: &mut Graph<S>, bus: &Node) -> Result<Vec<(Key, Key)>, Error> {
    let Some(rows) = bus
        .object
        .fields
        .get("PropertyConnections")
        .and_then(Value::as_array)
    else {
        return Ok(Vec::new());
    };
    if rows.len() > MAX_EVENTS {
        return Err(bad("property table bound"));
    }
    let mut out = Vec::new();
    for row in rows {
        let fields = row
            .as_fields()
            .ok_or_else(|| bad("property connection row"))?;
        if let (Some(source), Some(target)) = (
            pointer(graph, bus, fields, "Source")?,
            pointer(graph, bus, fields, "Target")?,
        ) {
            out.push((source, target));
        }
    }
    Ok(out)
}

fn class<S: Source>(graph: &mut Graph<S>, bus: &Node, key: &Key) -> Result<String, Error> {
    Ok(graph
        .object(&Site {
            key: key.clone(),
            ..bus.site.clone()
        })?
        .class)
}

/// Whether `key` is the chapter's `syncedand` gate prefab.
fn gate<S: Source>(graph: &mut Graph<S>, bus: &Node, key: &Key) -> Result<bool, Error> {
    let site = Site {
        key: key.clone(),
        ..bus.site.clone()
    };
    if graph.object(&site)?.class != PREFAB {
        return Ok(false);
    }
    Ok(graph.target_field(&site, "Blueprint")?.0.ends_with(GATE))
}

/// Per objective (stable id), the rows its completion fires, as
/// (bus, ordinal) in firing order. An objective with more than one
/// completing source is left out: the rows depend on which one fired.
pub(super) fn completion_fires<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    stable: u32,
) -> Result<BTreeMap<u64, Vec<CompletionFire>>, Error> {
    let mut out = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut bus_count = 0u32;
    for bus in nodes.iter().filter(|n| bus_class(&n.object.class)) {
        let flags = match bus.object.fields.get("Flags") {
            Some(Value::UInt16(n)) => u32::from(*n),
            Some(v) => bits32(v)?,
            None => return Err(bad("event bus flags")),
        };
        if flags & 1 == 0 {
            continue;
        }
        bus_count = bus_count
            .checked_add(1)
            .filter(|n| *n <= u16::MAX.into())
            .ok_or_else(|| bad("event bus count"))?;
        let rows = event_rows(graph, bus)?;
        let mut properties = None;
        for done in rows.iter().filter(|r| r.target_port == COMPLETE) {
            if class(graph, bus, &done.target)? != OBJECTIVE {
                continue;
            }
            let site = Site {
                key: done.target.clone(),
                ..bus.site.clone()
            };
            let Ok(objective) = crate::chapter_notifications::stable(graph, stable, &site) else {
                continue;
            };
            if !seen.insert(objective) {
                out.remove(&objective);
                continue;
            }
            let properties = match &properties {
                Some(p) => p,
                None => properties.insert(property_rows(graph, bus)?),
            };
            // The objective's own property targets, and what its gate drives.
            let mut driven = BTreeSet::new();
            for (_, target) in properties.iter().filter(|(s, _)| *s == done.target) {
                driven.insert(target.clone());
                if gate(graph, bus, target)? {
                    driven.extend(
                        properties
                            .iter()
                            .filter(|(s, _)| s == target)
                            .map(|(_, t)| t.clone()),
                    );
                }
            }
            let (mut telemetry, mut hides, mut same) = (Vec::new(), Vec::new(), Vec::new());
            for row in rows.iter().filter(|r| r.networked) {
                let fire = CompletionFire {
                    bus: bus_count,
                    ordinal: row.ordinal,
                    telemetry: false,
                };
                if row.source == done.source && row.port == done.port {
                    same.push(fire);
                } else if row.source == done.source && class(graph, bus, &row.target)? == TELEMETRY
                {
                    telemetry.push(CompletionFire {
                        telemetry: true,
                        ..fire
                    });
                } else if row.target_port == DEBUG_HIDE
                    && driven.contains(&row.source)
                    && class(graph, bus, &row.target)? == PROPERTY_DEBUG
                {
                    hides.push(fire);
                }
            }
            telemetry.extend(hides);
            telemetry.extend(same);
            if telemetry.len() > MAX_COMPLETION_FIRES {
                return Err(bad("objective completion fire bound"));
            }
            if !telemetry.is_empty() {
                out.insert(objective, telemetry);
            }
        }
    }
    Ok(out)
}

impl AssetIndex {
    /// The rows the main progression root fires when each objective
    /// completes, by objective stable id.
    pub fn progression_completion_fires(
        &mut self,
    ) -> Result<BTreeMap<u64, Vec<CompletionFire>>, Error> {
        let progression = self.identity.progression.clone();
        let stable = *progression
            .ports
            .get("stable_id")
            .ok_or_else(|| bad("progression stable id port"))?;
        let mut graph = Graph::new(&mut self.assets);
        let nodes = graph.read(Site::root(&progression.main))?;
        completion_fires(&mut graph, &nodes, stable)
    }
}
