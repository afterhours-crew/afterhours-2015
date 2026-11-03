// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! File adapters only; owned stats, chassis policy and fuel use server APIs.
use super::*;
use nfs_server::scoring::input::{Nitrous, owned_stats};
use nfs_world::{nitrous_fuel::Fuel, scoring::stats::Stats};

#[derive(Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WireControls {
    value3: u8,
    value6: u8,
    optional6: Option<u8>,
    flag: bool,
    values: [u16; 11],
    flags: [bool; 4],
    wheel_pairs: Option<[[u8; 2]; 4]>,
}
impl WireControls {
    fn retain_wheels(&mut self, previous: Option<&Self>) {
        let mut wire = self.wire();
        wire.retain_wheels(previous.map(Self::wire).as_ref());
        self.wheel_pairs = wire.wheel_pairs;
    }
    pub fn wire(&self) -> PhysicsControls {
        PhysicsControls {
            value3: self.value3,
            value6: self.value6,
            optional6: self.optional6,
            flag: self.flag,
            values: self.values,
            flags: self.flags,
            wheel_pairs: self.wheel_pairs,
        }
    }
}

/// A canonical UpdateItems file plus installed catalogs, never score outputs.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OwnedSpec {
    pub items: PathBuf,
    pub content: PathBuf,
    pub vehicle: u64,
    /// Explicit fresh-tank activation; absent leaves NOS unmeasured.
    pub nitrous_start_ms: Option<u64>,
}

pub(super) fn owned(
    spec: Option<&OwnedSpec>,
    index: &mut AssetIndex,
) -> Result<(Option<Stats>, Option<Nitrous>), Failure> {
    let Some(spec) = spec else {
        return Ok((None, None));
    };
    let items =
        nfs_services::item_content::ItemContent::load(&spec.content.join("item-content.json"))?;
    let catalog = items.inventory().ok_or("missing item definitions")?;
    let snapshot = nfs_world::items::UpdateNotification::decode(
        &std::fs::read(&spec.items)?,
        catalog.bindings(),
    )?;
    let stats =
        owned_stats(&snapshot.items, catalog, spec.vehicle).ok_or("missing owned vehicle stats")?;
    let nitrous = if let Some(start_ms) = spec.nitrous_start_ms {
        let vehicles = nfs_server::vehicle_content::Content::load_with_parts(
            &spec.content.join("vehicle-profiles.json"),
            catalog.bindings(),
            Some(&spec.content.join("vehicle-parts.json")),
        )?;
        let guid = vehicles
            .nitrous_definition(&snapshot.items, spec.vehicle)
            .ok_or("missing owned NOS")?;
        let setting = vehicles
            .nitrous_setting(&snapshot.items, spec.vehicle)
            .ok_or("missing NOS setting")?;
        let config = index
            .nitrous_configurations()?
            .remove(&guid)
            .ok_or("missing installed NOS configuration")?;
        Some(Nitrous::new(Fuel::full(config, setting)?, start_ms as f64)?)
    } else {
        None
    };
    Ok((Some(stats), nitrous))
}

#[derive(Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NitrousRequest {
    pub t_ms: u64,
    pub active: bool,
    pub client_seconds: f32,
}

impl Rider {
    /// Consume measured chassis clocks and requests in arrival order. A later
    /// chassis clock must never compensate an earlier nitrous request.
    pub fn accept_until(&mut self, at_ms: f64) -> Result<bool, Failure> {
        let mut reported = false;
        loop {
            let sample = self.samples.get(self.next).map(|s| s.t_ms);
            let request = self.requests.get(self.next_request).map(|r| r.t_ms);
            let Some(next) = sample.into_iter().chain(request).min() else {
                break;
            };
            if next as f64 > at_ms {
                break;
            }
            if sample == Some(next) {
                let previous = self
                    .next
                    .checked_sub(1)
                    .and_then(|i| self.samples[i].wire_controls.clone());
                if let Some(wire) = &mut self.samples[self.next].wire_controls {
                    wire.retain_wheels(previous.as_ref());
                }
                let sample = &self.samples[self.next];
                if let (Some(nitrous), Some(clock)) = (&mut self.nitrous, sample.clock) {
                    nitrous.observe_clock(clock, sample.t_ms);
                }
                self.last_ms = Some(sample.t_ms);
                self.next += 1;
            } else {
                let request = &self.requests[self.next_request];
                self.nitrous
                    .as_mut()
                    .ok_or("NOS request without an owned tank")?
                    .request(request.active, request.client_seconds, request.t_ms)?;
                self.next_request += 1;
            }
            reported = true;
        }
        Ok(reported)
    }
}
