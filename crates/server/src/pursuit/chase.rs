// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The host's ChaseInterface cop drop-off for one pursuit (#409,
//! police-r8), sans-IO: which chasing cops leave the chase (CopRemoved,
//! the CopMap without them). TRACED in the client executable's host code
//! (police-r6 cop-lifecycle trace, research note "Pursuit specification -
//! 2026-12-03" §11.16):
//!
//! - the drop-off 0x144617a50 runs every host frame on the chasing cops,
//!   with distances from the racer's vehicle to each cop's vehicle;
//! - the excess list 0x1446172e0: the `n - CopLimit` farthest cops, where
//!   `CopLimit` is `HeatLevelDefs[heat - 1].CopLimit` (`[1, 1, 2, 2, 2, 3,
//!   3, 4, 4, 4]`, heat 0 takes the first); recomputed `2.0` s after every
//!   cop added and every `2.0` s after that, and at once on every removal
//!   (0x144609b90 -> 0x1446172e0);
//! - the radii: `Excess(h) = 300 + 500 * clamp((h - 2) / 8, 0, 1)`,
//!   `Inner(h) = 200 + 200 * clamp((h - 2) / 8, 0, 1)`, `Outer = 800`;
//!   the far time `T` counts while no chasing cop is within `Inner(h)` and
//!   resets to 0 otherwise, and `R = Outer + (Inner - Outer) * clamp(T / 5,
//!   0, 1)` shrinks the keep radius over 5 s;
//! - the drop: an excess cop farther than `min(Excess, R)`; a non-excess
//!   cop farther than `R` while another non-excess cop remains (the last
//!   one is never dropped); any cop without a vehicle.
//!
//! Fit on the official decodes (`cop-lifecycle/out/dropfit-events.tsv`):
//! 13 of the 21 drops predicted within 0.35 s (drag ep4 4046 at 1502.087,
//! 309.5 m at heat 2: its excess list from the 2.0 s recompute after 4355
//! joined), the others another cop of the same frame, an earlier frame
//! (medium-long, the motion samples are sample-and-hold) or no prediction
//! (four drops of non-excess cops at 20-510 m: their cause is not this
//! rule; NOT MODELLED). The caller supplies the distances from its own cop
//! poses: the official ones come from the host's cop simulation, which is
//! not modelled, so the stand-in cops drop where their poses put them.
use nfs_content::pursuit::Rules;
use std::collections::{BTreeMap, BTreeSet};

pub const OUTER: f32 = 800.0;
/// Seconds over which the keep radius shrinks from Outer to Inner.
pub const SHRINK: f32 = 5.0;
/// Seconds between excess recomputations after an add.
pub const RECOMPUTE: f32 = 2.0;
/// Bound on the chasing cops one pursuit tracks.
pub const MAX_CHASERS: usize = super::host::MAX_COPS;

fn by_heat(heat: usize, low: f32, high: f32) -> f32 {
    let h = (heat as f32).clamp(2.0, 10.0);
    low + (h - 2.0) / 8.0 * (high - low)
}
/// `Excess(h)`: an excess cop beyond it leaves the chase.
pub fn excess_distance(heat: usize) -> f32 {
    by_heat(heat, 300.0, 800.0)
}
/// `Inner(h)`: a cop within it keeps the far time at 0.
pub fn inner_distance(heat: usize) -> f32 {
    by_heat(heat, 200.0, 400.0)
}
/// `CopLimit` of the heat: `HeatLevelDefs[heat - 1]`, heat 0 taking the
/// first, the last for a heat past the list.
pub fn cop_limit(rules: &Rules, heat: usize) -> usize {
    let defs = &rules.heat_level_defs;
    let i = heat.saturating_sub(1).min(defs.len().saturating_sub(1));
    defs.get(i)
        .map_or(1, |d| usize::try_from(d.cop_limit.max(0)).unwrap_or(0))
}

/// One pursuit's chase list and drop-off state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chase {
    cops: BTreeSet<u16>,
    excess: BTreeSet<u16>,
    recompute: f32,
    far_time: f32,
    last: Option<f64>,
}

impl Chase {
    /// The cops the drop-off counts as chasing.
    pub fn cops(&self) -> &BTreeSet<u16> {
        &self.cops
    }
    pub fn excess(&self) -> &BTreeSet<u16> {
        &self.excess
    }

    /// One host frame at `now`: `cops` are the chasing cops with their
    /// distance from the racer (metres; `None` for a cop without a
    /// vehicle), `limit` the heat's [`cop_limit`]. Returns the cops that
    /// leave the chase in this frame, in id order; they are no longer
    /// counted.
    pub fn frame(
        &mut self,
        now: f64,
        heat: usize,
        limit: usize,
        cops: &BTreeMap<u16, Option<f32>>,
    ) -> Vec<u16> {
        if !now.is_finite() {
            *self = Self::default();
            return Vec::new();
        }
        let dt = self.last.map_or(0.0, |last| (now - last).max(0.0) as f32);
        self.last = Some(now);
        self.walk(dt, heat, limit, cops)
    }

    fn rank(&mut self, cops: &BTreeMap<u16, Option<f32>>, limit: usize) {
        let mut order: Vec<_> = self
            .cops
            .iter()
            .map(|&id| (id, cops[&id].unwrap_or(f32::INFINITY)))
            .collect();
        order.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let n = order.len().saturating_sub(limit);
        self.excess = order.into_iter().take(n).map(|(id, _)| id).collect();
    }

    /// The simulation checks distance with the previous excess list before
    /// its single-precision countdown ranks the surviving cars (0x14460e6b2
    /// and 0x14460e73b). Removing a car also refreshes the list immediately.
    pub(super) fn walk(
        &mut self,
        dt: f32,
        heat: usize,
        limit: usize,
        cops: &BTreeMap<u16, Option<f32>>,
    ) -> Vec<u16> {
        if cops.is_empty() || cops.len() > MAX_CHASERS {
            *self = Self::default();
            return Vec::new();
        }
        let added = cops.keys().any(|c| !self.cops.contains(c));
        let removed = self.cops.iter().any(|c| !cops.contains_key(c));
        self.cops = cops.keys().copied().collect();
        if added {
            self.recompute = RECOMPUTE;
        }
        if removed {
            self.rank(cops, limit);
        }
        let (excess, inner) = (excess_distance(heat), inner_distance(heat));
        let shrink = (self.far_time / SHRINK).clamp(0.0, 1.0);
        let keep = OUTER + (inner - OUTER) * shrink;
        let mut kept = cops.keys().filter(|c| !self.excess.contains(c)).count();
        let mut dropped = Vec::new();
        for (&cop, &distance) in cops {
            let Some(d) = distance else {
                if !self.excess.contains(&cop) {
                    kept -= 1;
                }
                dropped.push(cop);
                continue;
            };
            if self.excess.contains(&cop) {
                if d > excess.min(keep) {
                    dropped.push(cop);
                }
            } else if kept > 1 && d > keep {
                kept -= 1;
                dropped.push(cop);
            }
        }
        if !dropped.is_empty() {
            // The operands of the frame's drops: a diagnostic at debug
            // level (target `nfs_server::pursuit::chase`). This code runs
            // on the live server too, whose log is written at info level
            // (`cli.rs`, the subscriber's default), so the line is not
            // written there; a log shows it only when its filter lets
            // DEBUG through for this target. Nothing reads the line.
            tracing::debug!(
                ?dropped,
                ?cops,
                excess_list = ?self.excess,
                heat,
                limit,
                excess_distance = excess,
                keep_radius = keep,
                far_time = self.far_time,
                "chase drop-off operands"
            );
        }
        let near = cops.values().flatten().any(|&d| d < inner);
        self.far_time = if near { 0.0 } else { self.far_time + dt };
        if !dropped.is_empty() {
            for cop in &dropped {
                self.cops.remove(cop);
            }
            self.rank(cops, limit);
        }
        if self.recompute > 0.0 {
            self.recompute -= dt;
            if self.recompute <= 0.0 {
                self.rank(cops, limit);
                self.recompute = RECOMPUTE;
            }
        }
        dropped
    }
}

#[cfg(test)]
mod tests;
