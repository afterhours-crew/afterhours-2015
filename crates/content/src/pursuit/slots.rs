// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The CopDispatchManager's spawn slots (#409, police-r12 trace item 2,
//! research note "Pursuit specification" §11.32): the `D?_Cops` sub-levels'
//! CopSpawnPoints and CopSpawnPatrols that the dispatch manager is linked
//! to, read from the owner's installation.
//!
//! TRACED in the client's host code: the manager's init 0x14460aed0 pushes
//! one free-list entry per linked CopSpawnPoint (link `0x114cb69d`, type 0)
//! and per linked CopSpawnPatrol (link `0x24e45f27`, type 1), a patrol with
//! [`PATROL_SAMPLES`] arc-length samples (0x144604db0). In each `D?_Cops`
//! SubWorldData the links are the LinkConnections whose `SourceFieldId` is
//! [`POINT_LINK`] or [`PATROL_LINK`] (the sub-world's outputs into the
//! manager), each naming its point or patrol as its target; slots that are
//! not linked are not on the free list (D1 patrol 2, D2 points 20-24, D3
//! point 34: `police-r12-trace/population/out/slots.tsv`). A patrol cop's
//! route goal is `TrafficGoal(D?_Cops, 5373, local_index)`, where the local
//! index is the patrol's position among the sub-level's registered
//! CopSpawnPatrols (official E1210/E1211 goals: bundle 135 with catalog
//! count 8 = D1's eight patrols, local indexes 1 and 6). The class label
//! 5373 is INFERRED from the bounded native family (E1210).
//!
//! INFERRED: the samples are taken along the SegmentPoints polyline, an
//! approximation of the engine's spline arc length (as the trace's
//! `slots.py`), with the polyline's direction there as the forward axis.
use crate::{Error, assets::AssetIndex, graph::bad};
use nfs_frostbite::ebx::{Object, Value};

mod personas;

/// The `D?_Cops` sub-levels, in district order.
pub const DISTRICTS: [&str; 4] = [
    "levels/genesis01/d1_cops",
    "levels/genesis01/d2_cops",
    "levels/genesis01/d3_cops",
    "levels/genesis01/d4_cops",
];
/// A `D?_Cops` sub-world's LinkConnection source field naming a linked
/// CopSpawnPoint (`0x28c98537`).
pub const POINT_LINK: u32 = 0x28c9_8537;
/// A `D?_Cops` sub-world's LinkConnection source field naming a linked
/// CopSpawnPatrol (`0x7ae9894a`).
pub const PATROL_LINK: u32 = 0x7ae9_894a;
/// Arc-length samples per patrol (0x144604db0: `k * L / 8`, `k = 0..7`).
pub const PATROL_SAMPLES: usize = 8;
/// The route goal's asset class of a CopSpawnPatrol (E1210 label, INFERRED).
pub const PATROL_CLASS: u16 = 5373;
const POINT_CLASS: &str = "CopSpawnPointEntityData";
const PATROL_ENTITY: &str = "CopSpawnPatrolEntityData";
/// Bounds on one district's slots and one patrol's points.
const MAX_SLOTS: usize = 64;
const MAX_POINTS: usize = 16_384;
/// RequiredHeat is a heat level (1..10) or 0 for none.
const MAX_HEAT: i32 = 10;

/// The vehicle obtained from a cop slot's linked provider.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum CopVehicle {
    /// An older prepared instance or a constructed slot without vehicle data.
    #[default]
    Unspecified,
    /// The installed slot's vehicle link has no provider or no matching vehicle.
    Unavailable,
    Assigned(Box<crate::rivals::Persona>),
}

/// A linked CopSpawnPoint: a parked cop's place.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub persona: CopVehicle,
    pub position: [f32; 3],
    /// `[right, up, forward]` of its transform.
    pub basis: [[f32; 3]; 3],
    pub required_heat: i32,
    pub auto_spawn: bool,
}

/// One arc-length sample of a patrol: a place on its route and the route's
/// direction there.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Sample {
    pub position: [f32; 3],
    pub forward: [f32; 3],
}

/// A linked CopSpawnPatrol: a patrol cop's route.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Patrol {
    #[serde(default)]
    pub persona: CopVehicle,
    /// Its position among the sub-level's registered CopSpawnPatrols (the
    /// route goal's local index).
    pub local_index: u16,
    pub required_heat: i32,
    pub auto_spawn: bool,
    pub samples: Vec<Sample>,
}

/// One `D?_Cops` sub-level's linked slots, in link order.
#[derive(Clone, Debug, PartialEq)]
pub struct District {
    pub name: String,
    /// Its scene content key (`assets::scene_key`).
    pub scene: u32,
    /// The registered CopSpawnPatrols (the route goal's catalog count).
    pub patrol_count: u16,
    pub points: Vec<Point>,
    pub patrols: Vec<Patrol>,
}

/// Every district's slots, in [`DISTRICTS`] order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CopSlots {
    pub districts: Vec<District>,
}

fn field<'a>(o: &'a Object, name: &str) -> Result<&'a Value, Error> {
    o.fields
        .get(name)
        .ok_or_else(|| bad(&format!("cop slot field {name}")))
}
fn heat(o: &Object) -> Result<i32, Error> {
    match field(o, "RequiredHeat")? {
        Value::Int32(v) if (0..=MAX_HEAT).contains(v) => Ok(*v),
        _ => Err(bad("cop slot RequiredHeat")),
    }
}
fn auto_spawn(o: &Object) -> Result<bool, Error> {
    field(o, "AutoSpawn")?
        .as_bool()
        .ok_or_else(|| bad("cop slot AutoSpawn"))
}
fn vector(value: Option<&Value>) -> Result<[f32; 3], Error> {
    let f = value
        .and_then(Value::as_fields)
        .ok_or_else(|| bad("cop slot vector"))?;
    let c = |name| match f.get(name) {
        Some(Value::Float32(v)) if v.is_finite() => Ok(*v),
        _ => Err(bad("cop slot vector component")),
    };
    Ok([c("x")?, c("y")?, c("z")?])
}

fn point(o: &Object, persona: CopVehicle) -> Result<Point, Error> {
    let t = field(o, "Transform")?
        .as_fields()
        .ok_or_else(|| bad("cop slot Transform"))?;
    Ok(Point {
        persona,
        position: vector(t.get("trans"))?,
        basis: [
            vector(t.get("right"))?,
            vector(t.get("up"))?,
            vector(t.get("forward"))?,
        ],
        required_heat: heat(o)?,
        auto_spawn: auto_spawn(o)?,
    })
}

/// [`PATROL_SAMPLES`] samples at `k * L / 8` along the polyline `points`
/// (consecutive duplicates dropped), `L` its length.
pub fn samples(points: &[[f32; 3]]) -> Result<Vec<Sample>, Error> {
    let mut line: Vec<[f32; 3]> = Vec::new();
    for &p in points {
        if line.last() != Some(&p) {
            line.push(p);
        }
    }
    if line.len() < 2 {
        return Err(bad("cop patrol polyline"));
    }
    let distance = |a: [f32; 3], b: [f32; 3]| -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    };
    let mut cumulative = vec![0f32];
    for pair in line.windows(2) {
        let last = *cumulative.last().unwrap_or(&0.);
        cumulative.push(last + distance(pair[0], pair[1]));
    }
    let length = *cumulative.last().unwrap_or(&0.);
    if !length.is_finite() || length <= 0. {
        return Err(bad("cop patrol length"));
    }
    (0..PATROL_SAMPLES)
        .map(|k| {
            let s = k as f32 * length / PATROL_SAMPLES as f32;
            // The last polyline segment starting at or before `s`.
            let i = cumulative
                .iter()
                .rposition(|&c| c <= s)
                .unwrap_or(0)
                .min(line.len() - 2);
            let (a, b) = (line[i], line[i + 1]);
            let span = cumulative[i + 1] - cumulative[i];
            let f = if span > 0. {
                ((s - cumulative[i]) / span).clamp(0., 1.)
            } else {
                0.
            };
            let position = std::array::from_fn(|n| a[n] + f * (b[n] - a[n]));
            let d = distance(a, b);
            if d <= 0. {
                return Err(bad("cop patrol direction"));
            }
            let forward = std::array::from_fn(|n| (b[n] - a[n]) / d);
            Ok(Sample { position, forward })
        })
        .collect()
}

impl AssetIndex {
    pub(crate) fn cop_patrol(
        &mut self,
        key: &(String, usize),
    ) -> Result<(i32, bool, Vec<Sample>), Error> {
        let patrol = self.assets.objects(&key.0)?[key.1].clone();
        let asset = self
            .assets
            .target(
                &key.0,
                field(&patrol, "SpeedSegmentAsset")?
                    .as_pointer()
                    .ok_or_else(|| bad("cop patrol segment asset"))?,
            )?
            .ok_or_else(|| bad("null cop patrol segment asset"))?;
        let segments = self.assets.objects(&asset.0)?[asset.1].clone();
        let mut points = Vec::new();
        for value in field(&segments, "SpeedSegments")?
            .as_array()
            .filter(|a| !a.is_empty() && a.len() <= MAX_SLOTS * 4)
            .ok_or_else(|| bad("cop patrol segments"))?
        {
            let at = self
                .assets
                .target(
                    &asset.0,
                    value
                        .as_pointer()
                        .ok_or_else(|| bad("cop patrol segment pointer"))?,
                )?
                .ok_or_else(|| bad("null cop patrol segment"))?;
            let segment = self.assets.objects(&at.0)?[at.1].clone();
            let list = field(&segment, "Spline")?
                .as_fields()
                .and_then(|f| f.get("SegmentPoints"))
                .and_then(Value::as_array)
                .ok_or_else(|| bad("cop patrol segment points"))?;
            for p in list {
                points.push(vector(Some(p))?);
                if points.len() > MAX_POINTS {
                    return Err(bad("cop patrol point bound"));
                }
            }
        }
        Ok((heat(&patrol)?, auto_spawn(&patrol)?, samples(&points)?))
    }

    fn cop_district(&mut self, name: &str) -> Result<District, Error> {
        let root = self
            .assets
            .objects(name)?
            .first()
            .cloned()
            .filter(|o| o.class == "SubWorldData")
            .ok_or_else(|| bad("cop district sub-world"))?;
        let registered = self.registered_objects(name, PATROL_ENTITY)?;
        for class in ["TrafficSplineEntityData", "ScriptedAISplineEntityData"] {
            if !self.registered_objects(name, class)?.is_empty() {
                return Err(bad("cop district registers other route splines"));
            }
        }
        let patrol_count = u16::try_from(registered.len())
            .ok()
            .filter(|&n| usize::from(n) <= MAX_SLOTS)
            .ok_or_else(|| bad("cop district patrol count"))?;
        let mut district = District {
            name: name.to_owned(),
            scene: crate::assets::scene_key(name),
            patrol_count,
            points: Vec::new(),
            patrols: Vec::new(),
        };
        let links = field(&root, "LinkConnections")?
            .as_array()
            .ok_or_else(|| bad("cop district links"))?
            .to_vec();
        for link in links {
            let link = link.as_fields().ok_or_else(|| bad("cop district link"))?;
            let source = match link.get("SourceFieldId") {
                Some(Value::Int32(v)) => *v as u32,
                Some(Value::UInt32(v)) => *v,
                _ => return Err(bad("cop district link field")),
            };
            if source != POINT_LINK && source != PATROL_LINK {
                continue;
            }
            let key = self
                .assets
                .target(
                    name,
                    link.get("Target")
                        .and_then(Value::as_pointer)
                        .ok_or_else(|| bad("cop district link target"))?,
                )?
                .ok_or_else(|| bad("null cop district link target"))?;
            let object = self.assets.objects(&key.0)?[key.1].clone();
            let persona = self.cop_slot_persona(name, &key)?;
            match (source, object.class.as_str()) {
                (POINT_LINK, POINT_CLASS) => district.points.push(point(&object, persona)?),
                (PATROL_LINK, PATROL_ENTITY) => {
                    let local_index = registered
                        .iter()
                        .position(|r| *r == key)
                        .and_then(|i| u16::try_from(i).ok())
                        .ok_or_else(|| bad("cop patrol not registered"))?;
                    if district
                        .patrols
                        .iter()
                        .any(|p| p.local_index == local_index)
                    {
                        return Err(bad("cop patrol linked twice"));
                    }
                    let (required_heat, auto_spawn, samples) = self.cop_patrol(&key)?;
                    district.patrols.push(Patrol {
                        persona,
                        local_index,
                        required_heat,
                        auto_spawn,
                        samples,
                    });
                }
                _ => return Err(bad("cop district link class")),
            }
            if district.points.len() + district.patrols.len() > MAX_SLOTS {
                return Err(bad("cop district slot bound"));
            }
        }
        Ok(district)
    }

    /// The dispatch manager's linked spawn slots of every `D?_Cops`
    /// sub-level ([`CopSlots`]).
    pub fn cop_slots(&mut self) -> Result<CopSlots, Error> {
        let districts = DISTRICTS
            .iter()
            .map(|name| self.cop_district(name))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(CopSlots { districts })
    }
}

#[cfg(test)]
mod tests;
