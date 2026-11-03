// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Collectible spots on the host (`nfs_content::collectibles`, E1129). Every
//! family is host-authoritative: the client reports volume crossings and
//! shows "collected" only from the host's notifications.
//!
//! Donut spots: the spot's volume set adds the participant to the launcher's
//! set (`addparticipanttosetlogic`), whose game mode spawns
//! `donutparticipantlogic`; its `RaceVehicleDonutQuery` (server realm here)
//! counts completed donuts, a CompareInt against the spot's required count
//! raises the participant's score, and `collectiblespersistence`'s
//! `ScoreResultFilter` (drift score >= 1) sets the predicate that writes the
//! `CollectiblesTable` row and drives the spot's `BoolPropertyClientNotification`.
//! This host evaluates that chain directly from the owned motion while the
//! participant is inside the spot's volume; it does not replicate the donut
//! game mode (no HUD), which needs the owned game-mode launch path.
//!
//! Notifications: the spot's Bool notification (method 0 = true) for every
//! collected spot, and each family's `IntParticipantPropertyClientNotification`
//! with the family's collected count. The official startup sends the four
//! counters once per session, in startup scene order, as their scenes exist
//! (E1026/E1145: DonorCar, Vistas, Donuts, UrbexSpots at 36.5-38.0 s, value 0
//! on accounts with nothing collected; the five bits after the word are
//! alignment padding). No official capture shows a collection, so the order
//! of the notifications after a completion and a non-zero counter value are
//! inferred from the authored wiring.
use nfs_content::collectibles::{Endpoint, Family, Spot};
use nfs_world::{
    game_mode::Arguments,
    participants::{self, HostRpc},
    replication::{Error, Initial, state::World},
    scoring::donut,
};
use std::collections::{BTreeMap, BTreeSet};

/// Bound on concurrently tracked (participant, spot) donut queries.
pub const MAX_TRACKED: usize = 64;
/// Longest step one advance may integrate: a stalled loop must not turn the
/// last motion sample into a full turn.
pub const MAX_STEP_SECONDS: f32 = 0.25;

#[derive(Clone, Debug, PartialEq)]
pub struct Content {
    content: nfs_content::collectibles::Content,
}
// The donut thresholds are validated finite, so equality is an equivalence.
impl Eq for Content {}

impl Content {
    pub fn prepare(index: &mut nfs_content::assets::AssetIndex) -> Result<Self, crate::Failure> {
        let content = index
            .collectibles()
            .map_err(|_| crate::Failure::ProfileConfig)?;
        Self::new(content)
    }
    pub fn new(content: nfs_content::collectibles::Content) -> Result<Self, crate::Failure> {
        content
            .validate()
            .map_err(|_| crate::Failure::ProfileConfig)?;
        Ok(Self { content })
    }
    /// Refuse a spot whose volume is not one the host assigns: its crossings
    /// would never arrive.
    pub fn check_volumes(&self, volumes: &BTreeSet<Endpoint>) -> Result<(), crate::Failure> {
        if self
            .content
            .spots
            .iter()
            .all(|s| volumes.contains(&s.volume))
        {
            Ok(())
        } else {
            Err(crate::Failure::ProfileConfig)
        }
    }
    pub fn spots(&self) -> &[Spot] {
        &self.content.spots
    }
    pub fn donut(&self) -> Option<donut::Configuration> {
        self.content.donut
    }
    pub fn spot_at_volume(&self, volume: Endpoint) -> Option<&Spot> {
        self.content.spot_at_volume(volume)
    }
    pub fn spot_at_prompt(&self, prompt: Endpoint) -> Option<&Spot> {
        self.content.spot_at_prompt(prompt)
    }
    pub fn knows(&self, key: u32) -> bool {
        self.content.spots.iter().any(|s| s.key == key)
    }
    pub fn spot(&self, key: u32) -> Option<&Spot> {
        self.content.spots.iter().find(|s| s.key == key)
    }
    /// The donor cars' message hashes. The client's message persistence
    /// restores only messages of its `MessageCollection`, which holds none of
    /// them (E1129), so a stored donor message is not restored after a restart.
    pub fn donor_messages(&self) -> std::collections::BTreeSet<u32> {
        self.content
            .spots
            .iter()
            .filter_map(|s| s.reward.map(|r| r.message))
            .collect()
    }

    fn endpoint(
        world: &World,
        endpoint: Endpoint,
    ) -> Result<Option<participants::Endpoint>, Error> {
        let Some(scene) = world.scene(endpoint.scene_key) else {
            return Ok(None);
        };
        let Some(Initial::SubLevel { fields, .. }) = world.get(scene).map(|o| &o.initial) else {
            return Err(Error::TypeMismatch);
        };
        let rpc = fields
            .get(endpoint.serializer)
            .and_then(nfs_world::replication::sublevel::Initial::rpc)
            .ok_or(Error::TypeMismatch)?;
        Ok(Some(participants::Endpoint {
            scene,
            selector: rpc.selector,
            serial: rpc.serial,
        }))
    }

    /// The cinematic game mode's result time for vistas and urbex spots.
    pub fn cinematic_seconds(&self) -> Option<f32> {
        self.content.cinematic_seconds
    }

    /// Whether `participant` is offered `spot`'s prompt: inside its volume
    /// (the caller's published membership), slower than the offer's speed
    /// (the speed check adds while speed squared exceeds velocity squared;
    /// no owned motion offers nothing) and, for donor cars, not collected
    /// (`DIF` with the collected predicate, E1285: no prompt after a donor
    /// collection, a vista or urbex spot prompts again).
    pub fn offered(spot: &Spot, velocity: Option<[f32; 3]>, collected: bool) -> bool {
        let Some(offer) = spot.offer else {
            return false;
        };
        let Some(v) = velocity else {
            return false;
        };
        let squared = v.iter().map(|c| c * c).sum::<f32>();
        squared.is_finite()
            && offer.speed * offer.speed > squared
            && !(offer.until_collected && collected)
    }

    /// The spot's prompt offer notification: method 0 while the participant
    /// is in the offered set, 1 when it leaves it (E1285: `m0`/`m1`, 5-bit
    /// arguments, on the spot scene). `None` until the scene exists.
    pub fn offer_call(
        &self,
        world: &World,
        spot: &Spot,
        enabled: bool,
    ) -> Result<Option<HostRpc>, Error> {
        let offer = spot.offer.ok_or(Error::Unsupported)?;
        let Some(endpoint) = Self::endpoint(world, offer.notification)? else {
            return Ok(None);
        };
        Ok(Some(HostRpc::ModeNotification(
            nfs_world::garage::presence::Notification { endpoint, enabled },
        )))
    }

    /// The calls that bring the client to `collected`: each collected spot's
    /// notification once (and false again if a sent spot is no longer
    /// stored), then each family counter whose value changed, the first time
    /// always. Endpoints whose scene does not exist yet wait for a later pass.
    pub fn update(
        &self,
        world: &World,
        collected: &BTreeSet<u32>,
        sent: &mut Sent,
    ) -> Result<Vec<HostRpc>, Error> {
        let mut out = vec![];
        for spot in &self.content.spots {
            let stored = collected.contains(&spot.key);
            if stored == sent.spots.contains(&spot.key) {
                continue;
            }
            let Some(endpoint) = Self::endpoint(world, spot.collected)? else {
                continue;
            };
            out.push(HostRpc::ModeNotification(
                nfs_world::garage::presence::Notification {
                    endpoint,
                    enabled: stored,
                },
            ));
            if stored {
                sent.spots.insert(spot.key);
            } else {
                sent.spots.remove(&spot.key);
            }
        }
        for counter in &self.content.counters {
            let value = self
                .content
                .spots
                .iter()
                .filter(|s| s.family == counter.family && collected.contains(&s.key))
                .count() as u32;
            if sent.counters.get(&counter.family) == Some(&value) {
                continue;
            }
            let Some(endpoint) = Self::endpoint(world, counter.endpoint)? else {
                continue;
            };
            out.push(HostRpc::GameMode(crate::event_logic::call(
                world,
                endpoint.scene,
                endpoint.selector,
                0,
                None,
                Arguments::Word(value),
            )?));
            sent.counters.insert(counter.family, value);
        }
        Ok(out)
    }
}

/// What this connection's client was told.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Sent {
    pub spots: BTreeSet<u32>,
    pub counters: BTreeMap<Family, u32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Tracker {
    node: donut::Node,
    donuts: u32,
}

/// The owned donut queries of participants inside donut spots.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Donuts {
    trackers: BTreeMap<(u16, Endpoint), Tracker>,
}
impl Donuts {
    /// Advance the participant's donut query in `spot` by `elapsed` seconds
    /// of `sample`. True when the spot's required donuts are complete: the
    /// score that the persistence filter accepts. The tracker then stops; a
    /// new one starts only if the spot is still uncollected later.
    pub fn step(
        &mut self,
        participant: u16,
        spot: &Spot,
        configuration: donut::Configuration,
        sample: donut::Sample,
        elapsed: f32,
    ) -> Result<bool, Error> {
        if spot.family != Family::Donut {
            return Ok(false);
        }
        let key = (participant, spot.volume);
        if !self.trackers.contains_key(&key) && self.trackers.len() >= MAX_TRACKED {
            return Err(Error::Bound);
        }
        let tracker = self.trackers.entry(key).or_default();
        let elapsed = elapsed.clamp(0., MAX_STEP_SECONDS);
        if tracker
            .node
            .step(configuration, sample, elapsed)
            .map_err(|_| Error::Shape)?
        {
            tracker.donuts = tracker.donuts.saturating_add(1);
        }
        if tracker.donuts >= spot.required {
            self.trackers.remove(&key);
            return Ok(true);
        }
        Ok(false)
    }
    /// Drop the queries of participants no longer inside their spot.
    pub fn retain(&mut self, mut inside: impl FnMut(u16, Endpoint) -> bool) {
        self.trackers.retain(|&(p, v), _| inside(p, v));
    }
    pub fn len(&self) -> usize {
        self.trackers.len()
    }
    pub fn is_empty(&self) -> bool {
        self.trackers.is_empty()
    }
}

/// A sample from the owned vehicle measurement.
pub fn sample(vehicle: &nfs_world::scoring::interpreter::Vehicle) -> donut::Sample {
    let [right, up, forward, _] = vehicle.transform;
    donut::Sample {
        basis: [right, up, forward],
        velocity: vehicle.velocity,
        angular_velocity: vehicle.angular_velocity,
    }
}

#[cfg(test)]
mod tests;
