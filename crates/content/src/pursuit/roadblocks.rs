// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The RoadblockManager's content (#409, police-r13 roadblocks trace and its
//! verification, research note "Pursuit specification" §11.37): the
//! manager's settings in `gameplay/cops/copsinstanceprefab` and the 210
//! roadblocks the four `D?_Cops` sub-levels link to it, read from the
//! owner's installation.
//!
//! TRACED (EBX, and the client's host code):
//! - `RoadblockManagerEntityData` (copsinstanceprefab #4): UpdatePeriod 5,
//!   MinDistanceToPlayer 100, MaxDistanceToPlayer 600, DespawnTimeout 15,
//!   and the five spawn probability arrays indexed by heat 0..10 (cached by
//!   the constructor 0x1447471a0).
//! - Each `D?_Cops` SubWorldData links its roadblock prefab instances with
//!   the LinkConnection source field [`ROADBLOCK_LINKS`] (D1 52, D2 67, D3
//!   50, D4 41), and each prefab instance its OBBData with
//!   [`OBB_LINK`] (`0x5d67851f`). The manager's entries follow this link
//!   order, districts in [`DISTRICTS`] order (INFERRED: the links land in
//!   code link `0x815ca287` through the prefab interface; the EBX target
//!   field is `0x3a5634af`).
//! - A roadblock's geometry (0x14453d630): centre = its OBB's translation,
//!   plane = (entity forward, `-forward . centre`), smash radius
//!   `max(hx, hz)`, ten times that for a Spikestrip, squared.
//! - RoadBlockType (1 Smashable, 2 Static, 3 SuperStatic, 4 Staggered, 5
//!   Spikestrip) and UseFacingAngle.
//! - The wire: a roadblock's state RPC goes out on its district's
//!   `D?_Cops` SubLevel ghost at the RoadblockEntityData's own serializer
//!   (the decoder's selector is one less, as on the Cops sub-level: FITTED,
//!   49/49 own deploys pass the deploy check and 6/6 smash fines follow a
//!   crossing of that roadblock, police-r13 verification).
use crate::{Error, assets::AssetIndex, graph::bad, scenes::construct_tree};
use nfs_frostbite::ebx::{Fields, Object, Value};
use std::collections::BTreeMap;

/// The `D?_Cops` sub-levels, in district order (as the cop slots).
pub use super::slots::DISTRICTS;
/// The manager's settings object.
pub const MANAGER_ASSET: &str = "gameplay/cops/copsinstanceprefab";
const MANAGER_CLASS: &str = "RoadblockManagerEntityData";
const ROADBLOCK_CLASS: &str = "RoadblockEntityData";
const OBB_CLASS: &str = "OBBData";
/// Each `D?_Cops` sub-world's LinkConnection source field naming a linked
/// roadblock prefab instance, in [`DISTRICTS`] order.
pub const ROADBLOCK_LINKS: [u32; 4] = [
    1_979_916_195,
    555_723_104,
    -978_418_143i32 as u32,
    -11_996_954i32 as u32,
];
/// A roadblock prefab instance's LinkConnection source field naming its
/// OBBData (interface field 1567065375).
pub const OBB_LINK: u32 = 0x5d67_851f;
/// Heat indexes of the probability arrays (heat 0..10).
pub const HEATS: usize = 11;
/// Bound on one district's roadblocks.
const MAX_ROADBLOCKS: usize = 256;

/// RoadBlockType (runtime data+0x60).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
#[repr(u8)]
pub enum Kind {
    Smashable = 1,
    Static = 2,
    SuperStatic = 3,
    Staggered = 4,
    Spikestrip = 5,
}
impl Kind {
    fn from_value(v: &Value) -> Option<Self> {
        let value = match v {
            Value::Enum { value, .. } | Value::Int32(value) => *value,
            _ => return None,
        };
        Some(match value {
            1 => Self::Smashable,
            2 => Self::Static,
            3 => Self::SuperStatic,
            4 => Self::Staggered,
            5 => Self::Spikestrip,
            _ => return None,
        })
    }
}

/// The manager's settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Tenths of a second between deploy scans (the update compares its
    /// accumulator with `UpdatePeriod * 0.1`).
    pub update_period: f32,
    pub min_distance: f32,
    pub max_distance: f32,
    pub despawn_timeout: f32,
    /// Spawn probability by [`Kind`] (index `kind - 1`) and heat.
    pub probability: [[f32; HEATS]; 5],
}
impl Settings {
    pub fn probability(&self, kind: Kind, heat: usize) -> f32 {
        self.probability[kind as usize - 1][heat.min(HEATS - 1)]
    }
}

/// One linked roadblock.
#[derive(Clone, Debug, PartialEq)]
pub struct Roadblock {
    /// The RoadblockEntityData's serializer in its district's scene.
    pub serializer: usize,
    pub kind: Kind,
    pub use_facing: bool,
    /// The OBB's centre (entity+0x190).
    pub centre: [f32; 3],
    /// The entity's world forward: the smash plane's normal and the facing
    /// axis (entity+0x1a0).
    pub forward: [f32; 3],
    /// The squared smash radius (entity+0x1b0).
    pub radius_squared: f32,
}
impl Roadblock {
    /// The plane's `d` (`-forward . centre`).
    pub fn plane_d(&self) -> f32 {
        -(self.forward[0] * self.centre[0]
            + self.forward[1] * self.centre[1]
            + self.forward[2] * self.centre[2])
    }
}

/// One `D?_Cops` sub-level's linked roadblocks, in link order.
#[derive(Clone, Debug, PartialEq)]
pub struct District {
    pub name: String,
    /// Its scene content key (`assets::scene_key`).
    pub scene: u32,
    pub roadblocks: Vec<Roadblock>,
}

/// The manager's settings and every district's roadblocks.
#[derive(Clone, Debug, PartialEq)]
pub struct Roadblocks {
    pub settings: Settings,
    pub districts: Vec<District>,
}

fn field<'a>(o: &'a Object, name: &str) -> Result<&'a Value, Error> {
    o.fields
        .get(name)
        .ok_or_else(|| bad(&format!("roadblock field {name}")))
}
fn float(o: &Object, name: &str) -> Result<f32, Error> {
    match field(o, name)? {
        Value::Float32(v) if v.is_finite() && *v >= 0. => Ok(*v),
        _ => Err(bad(&format!("roadblock manager {name}"))),
    }
}
fn vector(value: Option<&Value>) -> Result<[f32; 3], Error> {
    let f = value
        .and_then(Value::as_fields)
        .ok_or_else(|| bad("roadblock vector"))?;
    let c = |name| match f.get(name) {
        Some(Value::Float32(v)) if v.is_finite() => Ok(*v),
        _ => Err(bad("roadblock vector component")),
    };
    Ok([c("x")?, c("y")?, c("z")?])
}

/// A LinearTransform as `[right, up, forward, trans]` rows.
type Matrix = [[f32; 3]; 4];
const IDENTITY: Matrix = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0., 0., 0.]];

fn matrix(fields: &Fields) -> Result<Matrix, Error> {
    Ok([
        vector(fields.get("right"))?,
        vector(fields.get("up"))?,
        vector(fields.get("forward"))?,
        vector(fields.get("trans"))?,
    ])
}
fn transform(o: &Object, name: &str) -> Result<Option<Matrix>, Error> {
    match o.fields.get(name) {
        None => Ok(None),
        Some(v) => matrix(v.as_fields().ok_or_else(|| bad("roadblock transform"))?).map(Some),
    }
}
/// Row-vector composition: `child` placed in `parent` (`child * parent`).
fn compose(child: &Matrix, parent: &Matrix) -> Matrix {
    let mut out = [[0f32; 3]; 4];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = (0..3).map(|k| child[i][k] * parent[k][j]).sum();
        }
    }
    for j in 0..3 {
        out[3][j] = (0..3).map(|k| child[3][k] * parent[k][j]).sum::<f32>() + parent[3][j];
    }
    out
}

/// The manager's settings from its `RoadblockManagerEntityData`.
pub fn settings(o: &Object) -> Result<Settings, Error> {
    if o.class != MANAGER_CLASS {
        return Err(bad("roadblock manager class"));
    }
    let array = |name: &str| -> Result<[f32; HEATS], Error> {
        let values = field(o, name)?
            .as_array()
            .filter(|a| a.len() == HEATS)
            .ok_or_else(|| bad(&format!("roadblock manager {name}")))?;
        let mut out = [0f32; HEATS];
        for (n, v) in values.iter().enumerate() {
            match v {
                Value::Float32(p) if (0.0..=1.0).contains(p) => out[n] = *p,
                _ => return Err(bad(&format!("roadblock manager {name} value"))),
            }
        }
        Ok(out)
    };
    let settings = Settings {
        update_period: float(o, "UpdatePeriod")?,
        min_distance: float(o, "MinDistanceToPlayer")?,
        max_distance: float(o, "MaxDistanceToPlayer")?,
        despawn_timeout: float(o, "DespawnTimeout")?,
        probability: [
            array("SmashableRoadblockSpawnProbability")?,
            array("StaticRoadblockSpawnProbability")?,
            array("SuperStaticRoadblockSpawnProbability")?,
            array("StaggeredRoadblockSpawnProbability")?,
            array("SpikestripRoadblockSpawnProbability")?,
        ],
    };
    if settings.update_period <= 0. || settings.min_distance > settings.max_distance {
        return Err(bad("roadblock manager distances"));
    }
    Ok(settings)
}

/// A roadblock's geometry from its entity's world transform and its OBB
/// (0x14453d630).
pub fn roadblock(
    serializer: usize,
    entity: &Object,
    world: &Matrix,
    obb: &Object,
    obb_world: &Matrix,
) -> Result<Roadblock, Error> {
    let kind = Kind::from_value(field(entity, "RoadBlockType")?)
        .ok_or_else(|| bad("roadblock RoadBlockType"))?;
    let use_facing = field(entity, "UseFacingAngle")?
        .as_bool()
        .ok_or_else(|| bad("roadblock UseFacingAngle"))?;
    if obb.class != OBB_CLASS {
        return Err(bad("roadblock OBB class"));
    }
    let half = vector(obb.fields.get("HalfExtents"))?;
    let scale = if kind == Kind::Spikestrip { 10. } else { 1. };
    let radius = half[0].max(half[2]) * scale;
    let local = transform(obb, "Transform")?.ok_or_else(|| bad("roadblock OBB transform"))?;
    let centre = compose(&local, obb_world)[3];
    Ok(Roadblock {
        serializer,
        kind,
        use_facing,
        centre,
        forward: world[2],
        radius_squared: radius * radius,
    })
}

fn link_source(link: &Fields) -> Result<u32, Error> {
    match link.get("SourceFieldId") {
        Some(Value::Int32(v)) => Ok(*v as u32),
        Some(Value::UInt32(v)) => Ok(*v),
        _ => Err(bad("roadblock link field")),
    }
}

impl AssetIndex {
    fn link_end(
        &mut self,
        name: &str,
        link: &Fields,
        end: &str,
    ) -> Result<Option<(String, usize)>, Error> {
        let pointer = link
            .get(end)
            .and_then(Value::as_pointer)
            .ok_or_else(|| bad("roadblock link end"))?;
        self.assets.target(name, pointer)
    }

    fn roadblock_district(&mut self, district: usize, name: &str) -> Result<District, Error> {
        let root = self
            .assets
            .objects(name)?
            .first()
            .cloned()
            .filter(|o| o.class == "SubWorldData")
            .ok_or_else(|| bad("roadblock district sub-world"))?;
        let links = field(&root, "LinkConnections")?
            .as_array()
            .ok_or_else(|| bad("roadblock district links"))?
            .to_vec();
        let mut order: Vec<(String, usize)> = Vec::new();
        let mut obbs: BTreeMap<(String, usize), (String, usize)> = BTreeMap::new();
        for link in &links {
            let link = link.as_fields().ok_or_else(|| bad("roadblock link"))?;
            let source = link_source(link)?;
            if source == ROADBLOCK_LINKS[district] {
                let target = self
                    .link_end(name, link, "Target")?
                    .ok_or_else(|| bad("null roadblock link"))?;
                if order.contains(&target) {
                    return Err(bad("roadblock linked twice"));
                }
                order.push(target);
            } else if source == OBB_LINK {
                let (Some(from), Some(to)) = (
                    self.link_end(name, link, "Source")?,
                    self.link_end(name, link, "Target")?,
                ) else {
                    return Err(bad("null roadblock OBB link"));
                };
                if obbs.insert(from, to).is_some() {
                    return Err(bad("roadblock OBB linked twice"));
                }
            }
            if order.len() > MAX_ROADBLOCKS {
                return Err(bad("roadblock bound"));
            }
        }
        // The walk: each RoadblockEntityData occurrence, its prefab instance
        // (the reference whose Blueprint reached it) and its world transform.
        let (_, instances, parents) =
            construct_tree(&mut self.assets, &self.identity.scenes, name, true)?;
        let up = |mut at: usize| -> Vec<(usize, bool)> {
            let mut chain = Vec::new();
            while let Some(Some(p)) = parents.get(at).copied() {
                chain.push(p);
                at = p.0;
                if chain.len() > crate::scenes::MAX_GRAPH_DEPTH {
                    break;
                }
            }
            chain
        };
        let mut found: BTreeMap<(String, usize), Roadblock> = BTreeMap::new();
        for (n, instance) in instances.iter().enumerate() {
            let object = self.assets.objects(&instance.asset)?[instance.index].clone();
            if object.class != ROADBLOCK_CLASS {
                continue;
            }
            let serializer = instance
                .serializer
                .ok_or_else(|| bad("roadblock without a serializer"))?;
            let chain = up(n);
            let mut world = transform(&object, "Transform")?.unwrap_or(IDENTITY);
            let mut prefab = None;
            // The transform above the prefab instance (its layer's).
            let mut layer = IDENTITY;
            for &(p, blueprint) in &chain {
                if !blueprint {
                    continue;
                }
                let reference = &instances[p];
                let o = self.assets.objects(&reference.asset)?[reference.index].clone();
                let placed = transform(&o, "BlueprintTransform")?.unwrap_or(IDENTITY);
                world = compose(&world, &placed);
                if prefab.is_none() {
                    prefab = Some((reference.asset.clone(), reference.index));
                } else {
                    layer = compose(&layer, &placed);
                }
            }
            let prefab = prefab.ok_or_else(|| bad("roadblock outside a prefab"))?;
            let obb_key = obbs
                .get(&prefab)
                .cloned()
                .ok_or_else(|| bad("roadblock without an OBB"))?;
            let obb = self.assets.objects(&obb_key.0)?[obb_key.1].clone();
            let rb = roadblock(serializer, &object, &world, &obb, &layer)?;
            if found.insert(prefab, rb).is_some() {
                return Err(bad("roadblock prefab with two roadblocks"));
            }
        }
        if found.len() != order.len() {
            return Err(bad("roadblock links and occurrences differ"));
        }
        let roadblocks = order
            .iter()
            .map(|key| {
                found
                    .remove(key)
                    .ok_or_else(|| bad("linked roadblock not in the scene"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(District {
            name: name.to_owned(),
            scene: crate::assets::scene_key(name),
            roadblocks,
        })
    }

    /// The RoadblockManager's settings and the `D?_Cops` roadblocks
    /// ([`Roadblocks`]).
    pub fn roadblocks(&mut self) -> Result<Roadblocks, Error> {
        let manager = self
            .assets
            .objects(MANAGER_ASSET)?
            .iter()
            .filter(|o| o.class == MANAGER_CLASS)
            .cloned()
            .collect::<Vec<_>>();
        let [manager] = manager.as_slice() else {
            return Err(bad("roadblock manager count"));
        };
        let settings = settings(manager)?;
        let districts = DISTRICTS
            .iter()
            .enumerate()
            .map(|(n, name)| self.roadblock_district(n, name))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Roadblocks {
            settings,
            districts,
        })
    }
}

#[cfg(test)]
mod tests;
