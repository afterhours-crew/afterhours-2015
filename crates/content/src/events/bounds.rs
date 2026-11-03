// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Installed event start-area geometry. This is spatial data, independent of
//! the filter's participant membership, subscription and client reports.
use super::*;

const VOLUME: u32 = 231_753_450;

/// An authored box after every containing prefab transform. The inverse
/// preserves non-uniform scale; bounds include their boundary.
#[derive(Clone, Debug, PartialEq)]
pub struct Bounds {
    center: [f64; 3],
    inverse: [[f64; 3]; 3],
    half_extents: [f64; 3],
}
impl Bounds {
    /// Test a finite world position. Invalid positions never imply departure.
    pub fn contains(&self, position: [f32; 3]) -> Result<bool, Error> {
        if position.iter().any(|v| !v.is_finite()) {
            return Err(bad("volume test position"));
        }
        let delta: [f64; 3] = std::array::from_fn(|i| f64::from(position[i]) - self.center[i]);
        Ok(self
            .inverse
            .iter()
            .zip(self.half_extents)
            .all(|(row, half)| {
                row.iter().zip(delta).map(|(a, b)| a * b).sum::<f64>().abs() <= half
            }))
    }
}

fn read<S: Source>(graph: &mut Graph<S>, filter: &Site) -> Result<Bounds, Error> {
    let links = graph.links(filter, VOLUME)?;
    let [link] = links.as_slice() else {
        return Err(bad("start volume requires one shape"));
    };
    let object = graph.object(&link.site)?;
    if link.port != 0 || object.class != "OBBData" {
        return Err(bad("unsupported start volume shape"));
    }
    let half_extents = spatial::vector(
        object
            .fields
            .get("HalfExtents")
            .ok_or_else(|| bad("start volume extents"))?,
    )?
    .map(f64::from);
    if half_extents.iter().any(|v| *v <= 0.) {
        return Err(bad("start volume extents"));
    }
    let transform = spatial::affine_location(graph, &link.site)?;
    let [a, b, c] = transform.basis.map(|v| v.map(f64::from));
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let bc = cross(b, c);
    let determinant: f64 = a.iter().zip(bc).map(|(a, b)| a * b).sum();
    if !determinant.is_finite() || determinant.abs() <= f64::EPSILON {
        return Err(bad("singular start volume transform"));
    }
    Ok(Bounds {
        center: transform.position.map(f64::from),
        inverse: [bc, cross(c, a), cross(a, b)].map(|row| row.map(|v| v / determinant)),
        half_extents,
    })
}

impl AssetIndex {
    /// Resolve the selected event's start filter to its installed spatial box.
    /// Unknown shapes and ambiguous bindings fail instead of assuming departure.
    /// This does not change event subscription or runtime occupancy policy.
    pub fn event_start_bounds(&mut self, scene: &str, game_mode_id: &str) -> Result<Bounds, Error> {
        let startup = self.startup_entries(&self.identity.scenes.level.clone())?;
        let mut graph = Graph::new(&mut self.assets);
        let roots = scene_roots(&mut graph, &self.identity.scenes.level, &startup)?;
        let root = roots
            .get(&scene.to_lowercase())
            .ok_or_else(|| bad("event scene root"))?
            .clone();
        let nodes = graph.read(root)?;
        let (_, instance) = request::start_area(&mut graph, &nodes, &game_mode_id.to_lowercase())?;
        let filter = unique_in(&nodes, START_VOLUME, &instance)?;
        read(&mut graph, &filter.site)
    }
}

#[cfg(test)]
mod tests;
