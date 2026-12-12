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
//! participant is inside the spot's volume, and replicates the donut game
//! mode with its HUD and logics around it (`modes`; official E1285).
//!
//! Notifications: the spot's Bool notification (method 0 = true) for every
//! collected spot, and each family's `IntParticipantPropertyClientNotification`
//! with the family's collected count. The official startup sends the four
//! counters once per session, in startup scene order, as their scenes exist
//! (E1026/E1145: DonorCar, Vistas, Donuts, UrbexSpots at 36.5-38.0 s, value 0
//! on accounts with nothing collected; the five bits after the word are
//! alignment padding). Official E1285 records completions of every family;
//! completion notifications and counters follow that ordering.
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

/// A spot participant logic (E1285 creations).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Logic {
    /// `collectiblesmessagelogic`: at the completion, for `message_seconds`.
    Message,
    /// `vehiclespeedchecklogic`: while inside a prompt spot.
    SpeedCheck,
    /// `collectibleshudlogic`: while in the speed-checked set.
    Hud,
}

/// Scene-owned presentation shared by free roam and launched cinematics.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Presence {
    Sound,
    InMode,
    Cooldown,
}
type PresenceLayout = (
    nfs_content::participant_logic::Layout,
    nfs_world::replication::entity::creation::Content,
);

#[derive(Clone, Debug, PartialEq)]
pub struct Content {
    content: nfs_content::collectibles::Content,
    /// The creation codec of each spot logic, derived from its layout.
    codecs: BTreeMap<(u32, Logic), nfs_world::replication::entity::creation::Content>,
    /// Each spot's launched game mode and logics.
    modes: modes::Modes,
    /// Free-roam donut result feedback, owned by the donuts scene.
    presence: BTreeMap<Presence, PresenceLayout>,
}
// The donut thresholds are validated finite, so equality is an equivalence.
impl Eq for Content {}

impl Content {
    pub fn prepare(index: &mut nfs_content::assets::AssetIndex) -> Result<Self, crate::Failure> {
        let content = index
            .collectibles()
            .map_err(|_| crate::Failure::ProfileConfig)?;
        let sound = index
            .participant_layout(
                "levels/genesis01/donuts",
                "gameplay/collectibles/donutsoundlogic",
                nfs_content::participant_logic::Owner::Scene,
            )
            .map_err(|_| crate::Failure::ProfileConfig)?;
        let mut content = Self::new(content)?.with_sound(sound)?;
        for (kind, blueprint) in [
            (
                Presence::InMode,
                "gameplay/gamemodes/participantingamemodelogic",
            ),
            (
                Presence::Cooldown,
                "gameplay/gamemodes/participantincooldownlogic",
            ),
        ] {
            let layout = index
                .participant_layout(
                    "levels/genesis01/events",
                    blueprint,
                    nfs_content::participant_logic::Owner::Scene,
                )
                .map_err(|_| crate::Failure::ProfileConfig)?;
            content = content.with_presence(kind, layout)?;
        }
        Ok(content)
    }
    pub fn new(content: nfs_content::collectibles::Content) -> Result<Self, crate::Failure> {
        content
            .validate()
            .map_err(|_| crate::Failure::ProfileConfig)?;
        let mut codecs = BTreeMap::new();
        for spot in &content.spots {
            for (logic, layout) in [
                (Logic::Message, &spot.logics.message),
                (Logic::SpeedCheck, &spot.logics.speed_check),
                (Logic::Hud, &spot.logics.hud),
            ] {
                let Some(layout) = layout else {
                    continue;
                };
                let codec = codec(&layout.layout).map_err(|_| crate::Failure::ProfileConfig)?;
                codecs.insert((spot.key, logic), codec);
            }
        }
        let modes = modes::Modes::new(&content.spots).map_err(|_| crate::Failure::ProfileConfig)?;
        Ok(Self {
            content,
            codecs,
            modes,
            presence: BTreeMap::new(),
        })
    }
    /// Install the scene-owned result sound layout. The participant owns its
    /// root; the scene supplies its result channel (official E1285).
    pub fn with_sound(
        self,
        layout: nfs_content::participant_logic::Layout,
    ) -> Result<Self, crate::Failure> {
        self.with_presence(Presence::Sound, layout)
    }

    pub fn with_presence(
        mut self,
        kind: Presence,
        layout: nfs_content::participant_logic::Layout,
    ) -> Result<Self, crate::Failure> {
        let codec = codec(&layout).map_err(|_| crate::Failure::ProfileConfig)?;
        self.presence.insert(kind, (layout, codec));
        Ok(self)
    }

    pub fn spawn_sound(
        &self,
        players: &mut nfs_world::replication::players::Players,
        participant: u16,
    ) -> Result<Option<nfs_world::replication::Record>, Error> {
        self.spawn_presence(players, Presence::Sound, participant)
    }

    pub fn spawn_presence(
        &self,
        players: &mut nfs_world::replication::players::Players,
        kind: Presence,
        participant: u16,
    ) -> Result<Option<nfs_world::replication::Record>, Error> {
        let Some((layout, codec)) = self.presence.get(&kind) else {
            return Ok(None);
        };
        spawn_logic(players, layout, codec, 1, participant, |_| None)
    }
    /// Each spot's launched game mode and logics.
    pub fn modes(&self) -> &modes::Modes {
        &self.modes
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

    /// Publish the installed roster size in the creation of each family scene.
    /// This field is shared by every driver, including one on a fresh save.
    pub(crate) fn set_scene_totals(
        &self,
        scenes: &mut [nfs_world::replication::sublevel::genesis::Scene],
    ) -> Result<(), Error> {
        use nfs_world::replication::sublevel::Initial;
        for counter in &self.content.counters {
            let Some(endpoint) = counter.total else {
                continue;
            };
            let field = scenes
                .iter_mut()
                .find(|scene| scene.creation.prefix.content_key == endpoint.scene_key)
                .and_then(|scene| scene.creation.body.initial.as_mut())
                .and_then(|fields| fields.get_mut(endpoint.serializer));
            let Some(Initial::I32Property(value)) = field else {
                return Err(Error::TypeMismatch);
            };
            let count = self
                .spots()
                .iter()
                .filter(|spot| spot.family == counter.family)
                .count();
            *value = Some(i32::try_from(count).map_err(|_| Error::Bound)?);
        }
        Ok(())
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

/// The creation codec of one spot logic layout (its scene bundle catalog and
/// serializer profile).
pub(crate) fn codec(
    layout: &nfs_content::participant_logic::Layout,
) -> Result<nfs_world::replication::entity::creation::Content, Error> {
    use nfs_world::replication::entity::creation::{Catalog, Content as Codec};
    let entries = layout
        .catalog
        .iter()
        .map(|&(a, b)| {
            Ok((
                u16::try_from(a).map_err(|_| Error::Bound)?,
                u16::try_from(b).map_err(|_| Error::Bound)?,
            ))
        })
        .collect::<Result<Vec<_>, Error>>()?;
    Codec::new(
        vec![Catalog::new(layout.asset.bundle, &entries)?],
        vec![(layout.asset, layout.profile().map_err(|_| Error::Shape)?)],
    )
}

impl Content {
    /// The seconds a message logic lives.
    pub fn message_seconds(&self) -> Option<f32> {
        self.content.message_seconds
    }

    /// How many spots of `family` the committed `collected` table holds.
    pub fn family_count(&self, family: Family, collected: &BTreeSet<u32>) -> i32 {
        self.content
            .spots
            .iter()
            .filter(|s| s.family == family && collected.contains(&s.key))
            .count() as i32
    }

    /// A spot HUD's (collected flag, family count) from the committed
    /// table: official E1285, every `collectibleshudlogic` creation (34/34
    /// completions and 16/16 re-creations after a cinematic) carries
    /// `BoolProperty(Some(collected))` and `I32Property(Some(count))`. A spot
    /// requested but not committed counts as not collected.
    pub fn hud_values(&self, key: u32, collected: &BTreeSet<u32>) -> Option<(bool, i32)> {
        let spot = self.spot(key)?;
        Some((
            collected.contains(&key),
            self.family_count(spot.family, collected),
        ))
    }

    /// Create one spot logic for `participant`: an entity creation with the
    /// spot scene as blueprint, the spawner's sub-ID and its channel
    /// references on the scene's serializers (E1285: e.g. Donut_009's message
    /// logic, blueprint D2_Donuts, sub-ID 17). The HUD logic carries its
    /// collected flag and family count from `collected` (`hud_values`; its
    /// Bool and I32 fields matched by kind). `None` when the spot has no such
    /// logic or its scene does not exist yet.
    pub fn spawn(
        &self,
        players: &mut nfs_world::replication::players::Players,
        key: u32,
        logic: Logic,
        participant: u16,
        collected: &BTreeSet<u32>,
    ) -> Result<Option<nfs_world::replication::Record>, Error> {
        let (Some(spot), Some(codec)) = (self.spot(key), self.codecs.get(&(key, logic))) else {
            return Ok(None);
        };
        let layout = match logic {
            Logic::Message => &spot.logics.message,
            Logic::SpeedCheck => &spot.logics.speed_check,
            Logic::Hud => &spot.logics.hud,
        };
        let Some(layout) = layout else {
            return Ok(None);
        };
        let hud = match logic {
            Logic::Hud => self.hud_values(key, collected),
            _ => None,
        };
        spawn_logic(
            players,
            &layout.layout,
            codec,
            layout.sub_id,
            participant,
            |kind| hud_value(hud, kind),
        )
    }
}

/// A HUD field's value by its kind: the Bool is the collected flag, the
/// I32 the family count (`collectibleshudlogic` and `donuthudlogic` order
/// these fields differently).
pub(crate) fn hud_value(
    hud: Option<(bool, i32)>,
    kind: nfs_world::replication::entity::Kind,
) -> Option<crate::event_logic::Value> {
    use nfs_world::replication::entity::Kind;
    let (collected, count) = hud?;
    match kind {
        Kind::BoolProperty => Some(crate::event_logic::Value::Bool(collected)),
        Kind::I32Property => Some(crate::event_logic::Value::Int(count)),
        _ => None,
    }
}

pub(crate) fn spawn_logic(
    players: &mut nfs_world::replication::players::Players,
    layout: &nfs_content::participant_logic::Layout,
    codec: &nfs_world::replication::entity::creation::Content,
    sub_id: u32,
    participant: u16,
    value: impl Fn(nfs_world::replication::entity::Kind) -> Option<crate::event_logic::Value>,
) -> Result<Option<nfs_world::replication::Record>, Error> {
    use nfs_content::events::Binding;
    use nfs_content::participant_logic::Channel;
    let world = players.objects();
    let Some(scene) = world.scene(layout.scene_content_key) else {
        return Ok(None);
    };
    let fields = layout.fields.iter().map(|f| {
        let binding = f.channel.as_ref().map(|channel| match *channel {
            Channel::Scene {
                content_key,
                serializer,
            } => Binding::Scene {
                content_key,
                serializer,
            },
            Channel::Participant { serializer } => Binding::Participant { serializer },
        });
        (f.kind, binding, value(f.kind))
    });
    let creation = crate::event_logic::logic_creation_fields(
        layout.asset,
        (sub_id, layout.bus_count),
        scene,
        participant,
        fields,
        |binding| match binding {
            Binding::Scene {
                content_key,
                serializer,
            } => world
                .scene_endpoint(content_key, serializer)
                .ok_or(Error::UnknownObject),
            _ => Err(Error::Unsupported),
        },
    )?;
    Ok(players.spawn_entities(vec![creation], codec)?.pop())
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
        // The traced donut query (`nfs_world::scoring::donut`) counts a
        // completed turn when its scale has held above the threshold.
        if tracker
            .node
            .step(configuration, sample, elapsed)
            .map_err(|_| Error::Shape)?
            .completed
            .is_some()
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

/// A sample from the owned vehicle measurement: its pose rows, motion and the
/// driver's controls; `None` without controls (the native query skips a car
/// without physics input).
pub fn sample(vehicle: &nfs_world::scoring::interpreter::Vehicle) -> Option<donut::Sample> {
    let [_, up, forward, _] = vehicle.transform;
    Some(donut::Sample {
        up,
        forward,
        velocity: vehicle.velocity,
        angular_velocity: vehicle.angular_velocity,
        controls: vehicle.driver?,
    })
}

pub mod modes;

#[cfg(test)]
pub(crate) mod tests;
