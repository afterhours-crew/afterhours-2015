// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The drag mode's lanes and its state-spawned logics, read from the
//! installed `gameplay/gamemodes/dragracegamemode` and the event scene.
//!
//! The mode reaches its two start zones through its reference to the
//! `gameplay/dragracestartvolumes` channel (mode object #144), which the
//! event's own schematic binds. The scene feeds the channel's two zone
//! transforms (ports `ZONE_TRANSFORMS`) from the `0x72c13d1c` output of each
//! zone's `gameplay/gamemodes/spawnlocators/dragrace_startbox` locator
//! (official district02 drag_race_001: zone 1 at x 548.09, zone 2 at x 547.83,
//! 12.7 m apart), and the mode's two `VolumeParticipantSetFilterEntityData`
//! (#222, #223) link to the zones' start-box volumes through the channel's
//! ports `ZONE_VOLUMES` (#222 zone 1, #223 zone 2). The installed
//! `gameplay/gamemodes/selectclosestzone` picks the zone whose transform is
//! nearer the human's vehicle, and `gameplay/aigotozone` sends the opponent to
//! the other zone's channel waypoint (the same start-box locator, linked
//! through the zone's `0x51250a8d` port), stopping inside a 150 m radius.
use super::finite;
use crate::{
    Error,
    graph::{Graph, Site, Source, bad},
};
use nfs_frostbite::ebx::Value;
use std::collections::BTreeMap;

/// The drag mode asset.
pub const MODE: &str = "gameplay/gamemodes/dragracegamemode";
/// The channel naming the two start zones.
pub const START_VOLUMES: &str = "gameplay/dragracestartvolumes";
/// `gameplay/dragracestartvolumes` property ports of zone 1 and zone 2's
/// transform (its `Properties`, `0x4139e566` and `0xe79d5445`).
pub const ZONE_TRANSFORMS: [u32; 2] = [0x4139_e566, 0xe79d_5445];
/// The channel's link ports to each zone's start-box volume.
pub const ZONE_VOLUMES: [u32; 2] = [0x0cab_ffe2, 0xd1cb_4be1];
/// A `VolumeParticipantSetFilterEntityData`'s link to its volume.
const FILTER_VOLUME: u32 = 0x0dd0_46ea;
/// A `ParticipantLogicSpawnerSetControlledEntityData`'s link to the set
/// adapter whose state controls it, and the adapter's link to that state.
const SPAWNER_ADAPTER: u32 = 0xb075_bd0b;
const ADAPTER_STATE: u32 = 0x9e22_81be;
/// The spawner's links to the channel instances it binds for its logic.
const SPAWNER_CHANNEL: u32 = 0x9658_9f98;
/// A bound channel's ports to the transition's source state and to its
/// target state (`gameplay/selectstartvolume` names its two zone targets
/// instead: [`ZONE_TARGETS`]).
pub const SOURCE_STATE: u32 = 0xb1f1_eecf;
pub const TARGET_STATE: u32 = 0x856e_2e03;
/// `gameplay/zonetransitionstates` ports of the zone 1 and zone 2 targets
/// (`gameplay/gamemodes/selectclosestzone` sends the closer zone through
/// its first transition to port `0x88bacd8c`).
pub const ZONE_TARGETS: [u32; 2] = [0x88ba_cd8c, 0xabc8_692f];
const FILTER_CLASS: &str = "VolumeParticipantSetFilterEntityData";
const SPAWNER_CLASS: &str = "ParticipantLogicSpawnerSetControlledEntityData";

/// One start zone: its locator's world position and the serializer of the
/// mode's volume filter on its start box.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Zone {
    pub point: [f32; 3],
    pub filter: usize,
}

/// One game-mode logic occurrence spawned while a participant is in a state.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Spawned {
    pub blueprint: String,
    pub occurrence: usize,
    /// The game-mode serializer of the controlling state.
    pub state: usize,
    /// The game-mode states its bound channels link, by channel port.
    pub links: Vec<(u32, usize)>,
}

/// One game-mode logic occurrence whose spawner several states control: it
/// lives while the participant is in any of them.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Held {
    pub blueprint: String,
    pub occurrence: usize,
    /// The game-mode serializers of the controlling states.
    pub states: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DragRace {
    pub zones: [Zone; 2],
    /// Every game-mode logic occurrence whose spawner a state controls
    /// directly, in the event's logic order.
    pub spawned: Vec<Spawned>,
    /// Every occurrence whose spawner several states control (the check
    /// logics' adapter, `dragracegamemode` #201), in the event's logic order.
    #[serde(default)]
    pub held: Vec<Held>,
}
impl DragRace {
    /// The states that hold the occurrence of `blueprint`, when one
    /// multi-state spawner spawns it.
    pub fn held_in(&self, blueprint: &str) -> Option<&[usize]> {
        let mut found = self
            .held
            .iter()
            .filter(|h| h.blueprint.eq_ignore_ascii_case(blueprint));
        let first = found.next()?;
        found.next().is_none().then_some(first.states.as_slice())
    }
    /// The occurrence of `blueprint` that `state` spawns.
    /// The occurrence of `blueprint` that `state` spawns, with its links.
    pub fn spawned_in(&self, blueprint: &str, state: usize) -> Option<&Spawned> {
        let mut found = self
            .spawned
            .iter()
            .filter(|s| s.state == state && s.blueprint.eq_ignore_ascii_case(blueprint));
        let first = found.next()?;
        found.next().is_none().then_some(first)
    }
    /// The state a logic spawned in `state` links at `port`.
    pub fn link(&self, blueprint: &str, state: usize, port: u32) -> Option<usize> {
        let mut found = self
            .spawned_in(blueprint, state)?
            .links
            .iter()
            .filter(|(p, _)| *p == port);
        let (_, first) = found.next()?;
        found.next().is_none().then_some(*first)
    }
    pub fn occurrence(&self, blueprint: &str, state: usize) -> Option<usize> {
        let mut found = self
            .spawned
            .iter()
            .filter(|s| s.state == state && s.blueprint.eq_ignore_ascii_case(blueprint));
        let first = found.next()?;
        found.next().is_none().then_some(first.occurrence)
    }
}

type Fields = [(Site, String, nfs_world::replication::entity::Kind)];

pub(super) fn extract<S: Source>(
    graph: &mut Graph<S>,
    gm_fields: &Fields,
    gm_index: &BTreeMap<Site, usize>,
    gm_binding: &BTreeMap<Site, (Site, super::Binding)>,
    spawners: &[(String, usize, Site)],
) -> Result<DragRace, Error> {
    // The mode's reference to the start-volume channel and its bound scene
    // channel.
    let mut references = Vec::new();
    for site in gm_binding.keys() {
        if graph.object(site)?.class == "LinkedSchematicChannelReferenceEntityData"
            && graph.target_field(site, "ChannelAsset")?.0 == START_VOLUMES
        {
            references.push(site.clone());
        }
    }
    let [reference] = references.as_slice() else {
        return Err(bad("drag start-volume channel reference"));
    };
    let bound = gm_binding[reference].0.clone();
    let mut points = [[0.; 3]; 2];
    for (point, port) in points.iter_mut().zip(ZONE_TRANSFORMS) {
        let sources = graph.inputs(&bound, port)?;
        let [source] = sources.as_slice() else {
            return Err(bad("drag zone transform source"));
        };
        *point = world_point(graph, &source.site)?;
    }
    // The filters and the zone each one watches.
    let mut filters = [None, None];
    for (site, class, _) in gm_fields {
        if class != FILTER_CLASS {
            continue;
        }
        let targets = graph.link_targets(site, FILTER_VOLUME)?;
        let [target] = targets.as_slice() else {
            return Err(bad("drag lane filter volume"));
        };
        if &target.site != reference {
            return Err(bad("drag lane filter outside the start-volume channel"));
        }
        let zone = ZONE_VOLUMES
            .iter()
            .position(|&p| p == target.port)
            .ok_or_else(|| bad("drag lane filter zone"))?;
        let index = *gm_index
            .get(site)
            .ok_or_else(|| bad("drag lane filter serializer"))?;
        if filters[zone].replace(index).is_some() {
            return Err(bad("several drag lane filters for one zone"));
        }
    }
    let [Some(first), Some(second)] = filters else {
        return Err(bad("drag lane filters"));
    };
    let mut spawned = Vec::new();
    let mut held = Vec::new();
    for (blueprint, occurrence, spawner) in spawners {
        if graph.object(spawner)?.class != SPAWNER_CLASS {
            continue;
        }
        let mut states = Vec::new();
        for adapter in graph.link_targets(spawner, SPAWNER_ADAPTER)? {
            for state in graph.link_targets(&adapter.site, ADAPTER_STATE)? {
                if let Some(&index) = gm_index.get(&state.site) {
                    states.push(index);
                }
            }
        }
        let mut links = Vec::new();
        for channel in graph.link_targets(spawner, SPAWNER_CHANNEL)? {
            if channel.port != 0 {
                continue;
            }
            for port in graph.link_ports(&channel.site)? {
                for target in graph.link_targets(&channel.site, port)? {
                    if let Some(&index) = gm_index.get(&target.site) {
                        links.push((port, index));
                    }
                }
            }
        }
        if let [state] = states.as_slice() {
            spawned.push(Spawned {
                blueprint: blueprint.clone(),
                occurrence: *occurrence,
                state: *state,
                links,
            });
        } else if states.len() > 1 {
            held.push(Held {
                blueprint: blueprint.clone(),
                occurrence: *occurrence,
                states,
            });
        }
    }
    Ok(DragRace {
        zones: [
            Zone {
                point: points[0],
                filter: first,
            },
            Zone {
                point: points[1],
                filter: second,
            },
        ],
        spawned,
        held,
    })
}

/// The world position of a locator: its own translation through the
/// transforms of every prefab reference that contains it, innermost first.
fn world_point<S: Source>(graph: &mut Graph<S>, site: &Site) -> Result<[f32; 3], Error> {
    let object = graph.object(site)?;
    if object.class != "LocatorEntityData" {
        return Err(bad("drag zone transform is not a locator"));
    }
    let mut point = translation(object.fields.get("Transform"))?;
    for frame in site.parents.iter().rev() {
        let reference = graph.source.object(&frame.reference)?;
        let transform = reference.fields.get("BlueprintTransform");
        point = apply(transform, point)?;
    }
    Ok(point)
}

fn vector(value: Option<&Value>, what: &str) -> Result<[f32; 3], Error> {
    let fields = value.and_then(Value::as_fields).ok_or_else(|| bad(what))?;
    Ok([
        finite(fields.get("x"), what)?,
        finite(fields.get("y"), what)?,
        finite(fields.get("z"), what)?,
    ])
}

fn translation(transform: Option<&Value>) -> Result<[f32; 3], Error> {
    let fields = transform
        .and_then(Value::as_fields)
        .ok_or_else(|| bad("drag zone transform"))?;
    vector(fields.get("trans"), "drag zone translation")
}

/// `transform` applied to a point (Frostbite linear transform: rows right,
/// up, forward, then the translation).
fn apply(transform: Option<&Value>, point: [f32; 3]) -> Result<[f32; 3], Error> {
    let fields = transform
        .and_then(Value::as_fields)
        .ok_or_else(|| bad("drag zone prefab transform"))?;
    let right = vector(fields.get("right"), "drag zone right")?;
    let up = vector(fields.get("up"), "drag zone up")?;
    let forward = vector(fields.get("forward"), "drag zone forward")?;
    let trans = vector(fields.get("trans"), "drag zone translation")?;
    let mut out = [0.; 3];
    for (k, o) in out.iter_mut().enumerate() {
        *o = point[0] * right[k] + point[1] * up[k] + point[2] * forward[k] + trans[k];
        if !o.is_finite() {
            return Err(bad("drag zone position"));
        }
    }
    Ok(out)
}
