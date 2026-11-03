// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Shared inputs to owned scoring and offline reference tools. No captured
//! data or inferred defaults belong here: absent measurements stay absent.
use nfs_world::{
    items::{Collection, Derived, InventoryCatalog},
    nitrous_fuel::{Buildup, Fuel},
    replication::vehicle::{PhysicsControls, chassis::Motion},
    scoring::{
        Error, burnout, donut, interpreter::Vehicle, nos::Sample as NitrousSample, stats::Stats,
    },
};
use std::collections::VecDeque;

/// Same bounded notification queue used by the live listener.
pub const MAX_TRANSITIONS: usize = 64;
const TICK_SECONDS: f32 = 1.0 / 30.0;
const MAX_TICK_SECONDS: f32 = 0.5;
#[cfg(test)]
mod tests;

/// Measurements decoded by the chassis codec, with optional measured controls.
pub fn vehicle(
    identity: u32,
    motion: &Motion,
    controls: Option<&PhysicsControls>,
    nitrous: Option<&Nitrous>,
) -> Result<Vehicle, Error> {
    let mut vehicle = Vehicle::from_motion(identity, motion)?;
    if let Some(controls) = controls {
        vehicle.airborne = Some(controls.is_airborne());
        vehicle.state_3c230e35 = Some(controls.is_crashed());
        vehicle.driver = Some(donut::Controls::from_wire(controls)?);
        vehicle.burnout = burnout::Controls::from_wire(controls, None)?;
    }
    vehicle.nos = nitrous.map(Nitrous::sample);
    Ok(vehicle)
}

/// Current persisted dyno figures against the same car's installed defaults.
pub fn owned_stats(items: &Collection, catalog: &InventoryCatalog, vehicle: u64) -> Option<Stats> {
    let item = items.items.get(&vehicle)?;
    let Derived::RaceVehicle {
        max_hp,
        zero_to_sixty,
        top_speed_mph,
        ..
    } = &item.derived
    else {
        return None;
    };
    let Derived::RaceVehicle {
        max_hp: stock_max_hp,
        zero_to_sixty: stock_zero_to_sixty,
        top_speed_mph: stock_top_speed_mph,
        ..
    } = catalog
        .definition(&item.definition)
        .ok()?
        .default_derived
        .as_ref()?
    else {
        return None;
    };
    let stats = Stats {
        max_hp: *max_hp,
        stock_max_hp: *stock_max_hp,
        top_speed_mph: *top_speed_mph,
        stock_top_speed_mph: *stock_top_speed_mph,
        zero_to_sixty: f32::from_bits(*zero_to_sixty),
        stock_zero_to_sixty: f32::from_bits(*stock_zero_to_sixty),
    };
    stats.validate().ok()?;
    Some(stats)
}

/// One car's nitrous fuel and the world time it was last advanced to.
#[derive(Clone, Debug, PartialEq)]
pub struct Nitrous {
    pub(crate) fuel: Fuel,
    pub(crate) buildup: Buildup,
    pub(crate) transitions: VecDeque<NitrousSample>,
    pub(crate) last_ms: f64,
    pub(crate) clock: Option<(f64, u64)>,
}
impl Nitrous {
    /// A newly owned full tank at the caller's monotonic world time.
    pub fn new(fuel: Fuel, now_ms: f64) -> Result<Self, nfs_world::scoring::Error> {
        if !now_ms.is_finite() || now_ms < 0.0 {
            return Err(nfs_world::scoring::Error::Bound);
        }
        Ok(Self {
            fuel,
            buildup: Buildup::default(),
            transitions: VecDeque::new(),
            last_ms: now_ms,
            clock: None,
        })
    }
    /// Component notifications retain their order between world passes.
    pub fn take_transitions(&mut self) -> VecDeque<NitrousSample> {
        std::mem::take(&mut self.transitions)
    }
    /// Query output feeds the same owned tank before its next advance.
    pub fn merge_buildup(&mut self, buildup: Buildup) -> Result<(), nfs_world::scoring::Error> {
        self.buildup.merge(buildup)
    }

    pub fn sample(&self) -> NitrousSample {
        NitrousSample {
            engaged: self.fuel.engaged(),
            level: self.fuel.fraction(),
            capacity: self.fuel.capacity(),
        }
    }
    pub fn observe_clock(&mut self, clock: f64, now_ms: u64) {
        if clock.is_finite() && clock >= 0.0 {
            self.clock = Some((clock, now_ms));
        }
    }
    pub fn advance_to(&mut self, now_ms: f64) -> Result<(), nfs_world::scoring::Error> {
        if !now_ms.is_finite() {
            return Err(nfs_world::scoring::Error::NonFinite);
        }
        if now_ms <= self.last_ms {
            return Ok(());
        }
        let mut remaining =
            ((now_ms - self.last_ms) / 1000.0).min(f64::from(MAX_TICK_SECONDS)) as f32;
        let mut fuel = self.fuel.clone();
        let mut buildup = self.buildup;
        while remaining > 0.0 {
            let step = remaining.min(TICK_SECONDS);
            fuel.tick(step, buildup)?;
            if !fuel.engaged() {
                buildup.near_misses = 0;
                buildup.cop_slams = 0;
            }
            remaining -= step;
        }
        self.fuel = fuel;
        self.last_ms = now_ms;
        if !self.fuel.engaged() {
            self.buildup = Buildup::default();
        }
        Ok(())
    }
    pub fn request(
        &mut self,
        active: bool,
        client_seconds: f32,
        now_ms: u64,
    ) -> Result<(), nfs_world::scoring::Error> {
        if !client_seconds.is_finite() || client_seconds < 0.0 {
            return Err(nfs_world::scoring::Error::Bound);
        }
        if active == self.fuel.engaged() {
            return Ok(());
        }
        if self.transitions.len() >= MAX_TRANSITIONS {
            return Err(nfs_world::scoring::Error::Bound);
        }
        let mut next = self.clone();
        next.advance_to(now_ms as f64)?;
        // Anchor the game clock to this car's last accepted chassis report.
        // An old/missing anchor uses arrival time only. Compensation is bounded
        // independently of arbitrary finite timestamps in a client request.
        let late = next
            .clock
            .filter(|&(_, at)| now_ms >= at && now_ms - at <= 500)
            .map(|(clock, at)| {
                ((clock + (now_ms - at) as f64 / 1000.0) as f32 - client_seconds)
                    .clamp(0.0, MAX_TICK_SECONDS)
            })
            .unwrap_or(0.0);
        if let Some(level) = next.fuel.request_late(active, late)? {
            next.transitions.push_back(NitrousSample {
                engaged: active,
                level,
                capacity: next.fuel.capacity(),
            });
        }
        *self = next;
        Ok(())
    }
}
