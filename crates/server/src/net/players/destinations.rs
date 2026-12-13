// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Participant-owned garage departures and confirmed free-roam map travel.
use super::*;
use nfs_content::events::{
    discovery::{Endpoint as Site, teleport::Definitions},
    restart::Destination,
};
use nfs_protocol::world::{
    BitSpan,
    rpc::{Envelope, Limits, RouteProfile},
};
use nfs_world::{
    participants::{Lifecycle, Stage},
    teleport::selection::Selection,
};

// A map choice never takes driving away while waiting for its separate
// client confirmation and STARTUP request. Expire unconfirmed UI choices.
const CHOICE_MS: u64 = 30_000;

#[derive(Clone, Debug)]
struct MapChoice {
    site: Site,
    destination: Destination,
    car: Option<u16>,
    until: u64,
    confirmed: bool,
    requested: bool,
    submitted: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    selected: BTreeMap<u16, (Site, Destination)>,
    street: BTreeMap<u16, MapChoice>,
    cursors: BTreeMap<Site, usize>,
    /// RECORDED INPUT of a replay: the locator the official host took at a
    /// teleport location's first use in this session (see [`Self::recorded`]).
    recorded: BTreeMap<Site, [f32; 3]>,
    /// Choices of an installed destination this server does not serve.
    unserved: usize,
}
impl State {
    /// RECORDED INPUT of a replay (`crate::net::RecordedLocator`): a
    /// teleport location rotates through its installed locators by one per
    /// use, shared by the whole session and from the first locator in a
    /// fresh session (OBSERVED E994 81.480/141.082/248.588: slots 0, 1, 2;
    /// mro 867.451/1137.652/1484.957: 2, 3, 4; every first use in E1026 and
    /// E994 slot 0). Where an official session had used a location before
    /// the recorded driver's first use (its other players), the rotation
    /// stood elsewhere; a one-driver recording does not hold those uses.
    /// The named location's first use takes the locator at exactly this
    /// position and the rotation continues after it (proposal
    /// `teleport-location-rotation.md`). A live server never sets it.
    pub(super) fn recorded(&mut self, locators: &[crate::net::RecordedLocator]) {
        self.recorded = locators.iter().map(|l| (l.location, l.position)).collect();
    }
    pub(super) fn retain(&mut self, participants: &Lifecycle) {
        self.selected.retain(|&id, _| {
            matches!(
                participants.stage(id),
                Some(
                    Stage::Customization
                        | Stage::ExitingGarage
                        | Stage::EnteringWorld
                        | Stage::Arriving
                )
            )
        });
    }
    pub(super) fn position(&self, participant: u16) -> Option<Destination> {
        self.selected.get(&participant).map(|(_, point)| *point)
    }
    pub(super) fn discard_street(&mut self, participant: u16) {
        self.street.remove(&participant);
    }

    pub(super) fn retain_street(&mut self, participants: &Lifecycle, now: u64) {
        self.street.retain(|&p, choice| {
            now < choice.until
                && matches!(
                    participants.stage(p),
                    Some(Stage::FreeRoam | Stage::ReturnPrompted)
                )
        });
    }
    fn next_point(
        &mut self,
        site: Site,
        points: &[Destination],
    ) -> Result<Destination, replication::Error> {
        if points.is_empty() {
            return Err(replication::Error::Shape);
        }
        if self.cursors.len() >= nfs_content::events::discovery::MAX_EVENTS
            && !self.cursors.contains_key(&site)
        {
            return Err(replication::Error::Bound);
        }
        if let Some(position) = self.recorded.get(&site) {
            // The recorded locator must be one of the installed ones, exactly.
            let Some(at) = points.iter().position(|p| p.position == *position) else {
                return Err(replication::Error::Shape);
            };
            self.recorded.remove(&site);
            self.cursors.insert(site, at);
        }
        let next = self.cursors.entry(site).or_default();
        let index = *next % points.len();
        *next = (index + 1) % points.len();
        Ok(points[index])
    }
    fn select_street(
        &mut self,
        participant: u16,
        site: Site,
        points: &[Destination],
        now: u64,
    ) -> Result<(), replication::Error> {
        if let Some(old) = self.street.get(&participant) {
            if old.site == site || old.submitted {
                return Ok(());
            }
        } else if self.street.len() >= nfs_world::participant_states::MAX_PARTICIPANTS {
            return Err(replication::Error::Bound);
        }
        let destination = self.next_point(site, points)?;
        self.street.insert(
            participant,
            MapChoice {
                site,
                destination,
                car: None,
                until: now.saturating_add(CHOICE_MS),
                confirmed: false,
                requested: false,
                submitted: false,
            },
        );
        Ok(())
    }
    fn select(
        &mut self,
        participant: u16,
        site: Site,
        stage: Option<Stage>,
        points: &[Destination],
    ) -> Result<(), replication::Error> {
        if !matches!(stage, Some(Stage::Customization | Stage::ExitingGarage)) || points.is_empty()
        {
            return Err(replication::Error::Shape);
        }
        if self
            .selected
            .get(&participant)
            .is_some_and(|(old, _)| *old == site)
        {
            return Ok(());
        }
        if stage != Some(Stage::Customization) {
            return Err(replication::Error::Shape);
        }
        if self.selected.len() >= nfs_world::participant_states::MAX_PARTICIPANTS
            && !self.selected.contains_key(&participant)
        {
            return Err(replication::Error::Bound);
        }
        let destination = self.next_point(site, points)?;
        self.selected.insert(participant, (site, destination));
        Ok(())
    }
    /// The story places of the installed narrative catalog as destinations:
    /// each location's teleport location and its points.
    pub(super) fn places(catalog: &nfs_content::narrative::Catalog) -> Vec<(Site, &[Destination])> {
        catalog
            .locations
            .iter()
            .filter_map(|location| location.teleport.as_ref())
            .chain(&catalog.spawn_points)
            .map(|teleport| {
                (
                    Site {
                        scene_key: teleport.location.0,
                        serializer: teleport.location.1,
                    },
                    teleport.points.as_slice(),
                )
            })
            .collect()
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn receive(
        &mut self,
        definitions: Option<&Definitions>,
        places: &[(Site, &[Destination])],
        players: &Players,
        participants: &Lifecycle,
        persona: u64,
        now: u64,
        body: nfs_protocol::world::BitSpan<'_>,
    ) -> Result<bool, replication::Error> {
        let Some(definitions) = definitions else {
            return Ok(false);
        };
        let Some(manager) = definitions.manager else {
            return Ok(false);
        };
        let world = players.objects();
        let Some(manager) = world.scene_endpoint(manager.scene_key, manager.serializer) else {
            return Ok(false);
        };
        let Some(request) = Selection::decode(body, manager)? else {
            return Ok(false);
        };
        if !players.owns_participant(HOST_SELECTOR as u8, persona, request.participant) {
            return Err(replication::Error::UnknownObject);
        }
        // Event starts first, then the story places that are not among them.
        let mut matches = definitions
            .locations
            .iter()
            .map(|(site, points)| (*site, points.as_slice()))
            .chain(
                places
                    .iter()
                    .filter(|(site, _)| !definitions.locations.contains_key(site))
                    .copied(),
            )
            .filter(|(site, _)| {
                world.scene_endpoint(site.scene_key, site.serializer)
                    == Some((request.scene, request.selector))
            });
        let stage = participants.stage(request.participant);
        let Some((site, points)) = matches.next() else {
            // Only a published RPC selector of a live scene is something the
            // client's map can name; anything else is no client choice.
            let Some(scene_key) = world.published_scene_rpc(request.scene, request.selector) else {
                return Err(replication::Error::UnknownObject);
            };
            // An installed destination this server does not serve. Refusing
            // the frame would leave it unacknowledged and every later frame
            // would resend the choice (E838). No recording shows a host
            // declining a destination, so the choice is consumed, the racer
            // stays where it is and an earlier unsent street choice is
            // withdrawn (constructed; proposal `map-travel-destinations.md`).
            // A garage choice made earlier is kept: an existing test expects
            // it, and withdrawing it waits for a decision (same proposal).
            self.unserved = self.unserved.saturating_add(1);
            if self
                .street
                .get(&request.participant)
                .is_some_and(|choice| !choice.submitted)
            {
                self.street.remove(&request.participant);
            }
            tracing::warn!(
                participant = request.participant,
                scene_key,
                selector = request.selector,
                ?stage,
                unserved = self.unserved,
                "map destination is not served: the choice is ignored"
            );
            return Ok(true);
        };
        if matches.next().is_some() {
            return Err(replication::Error::Shape);
        }
        if matches!(stage, Some(Stage::FreeRoam | Stage::ReturnPrompted)) {
            self.select_street(request.participant, site, points, now)?;
        } else if matches!(
            stage,
            None | Some(Stage::Customization | Stage::ExitingGarage)
        ) {
            self.select(request.participant, site, stage, points)?;
        } else if stage != Some(Stage::Relocating) {
            // The racer's state takes no map choice (loading, a crash, a
            // movie, a return in progress). Like an unserved destination the
            // choice is consumed, so that the frame is kept (constructed).
            self.unserved = self.unserved.saturating_add(1);
            tracing::warn!(
                participant = request.participant,
                scene_key = site.scene_key,
                serializer = site.serializer,
                ?stage,
                unserved = self.unserved,
                "map destination chosen in a state without map choice: ignored"
            );
        }
        Ok(true)
    }

    fn confirm(&mut self, p: u16) {
        if let Some(choice) = self.street.get_mut(&p) {
            choice.confirmed = true;
        }
    }

    pub(super) fn confirmed_owner(
        logic: Option<&crate::garage_logic::GarageLogic>,
        ghosts: &BTreeMap<u16, BTreeMap<u16, u16>>,
        players: &Players,
        persona: u64,
        message: &nfs_world::logic::Message,
    ) -> Option<u16> {
        let nfs_world::logic::Message::Reached {
            target,
            event,
            player,
        } = message
        else {
            return None;
        };
        let logic = logic?;
        ghosts.iter().find_map(|(&participant, roles)| {
            (logic.confirms_map_travel(roles, *target, *event)
                && players.local_slot(HOST_SELECTOR as u8, persona, participant) == Some(*player)
                && players.objects().get(target.ghost).is_some())
            .then_some(participant)
        })
    }

    /// Recognize only the authenticated participant's map transition on the
    /// live startup scene (the selector is assigned when its field is published).
    pub(super) fn request_street(
        &mut self,
        body: BitSpan<'_>,
        players: &Players,
        participants: &Lifecycle,
        persona: u64,
    ) -> Result<bool, replication::Error> {
        let Some(exit) = participants.exit_bindings() else {
            return Ok(false);
        };
        // Map travel and an ordinary garage departure share this STARTUP
        // request. The participant's current lifecycle owns its meaning.
        let endpoint = exit.exit_request;
        let envelope = Envelope::decode(
            body,
            Limits {
                max_input_bits: 65_536,
                max_references: 32,
                max_payload_bytes: 8192,
            },
        )
        .map_err(|_| replication::Error::Shape)?;
        let route = envelope
            .route(RouteProfile::ClientSend)
            .map_err(|_| replication::Error::Shape)?;
        if envelope.references().first() != Some(&endpoint.scene)
            || route.selector() != endpoint.selector
        {
            return Ok(false);
        }
        let &[_, p] = envelope.references() else {
            return Err(replication::Error::Shape);
        };
        if !players.owns_participant(HOST_SELECTOR as u8, persona, p) {
            return Err(replication::Error::UnknownObject);
        }
        if !matches!(
            participants.stage(p),
            Some(Stage::FreeRoam | Stage::ReturnPrompted | Stage::Relocating)
        ) {
            return Ok(false);
        }
        if envelope.words() != [0, 0]
            || !envelope.remaining().is_empty()
            || route.method_index() != 0
            || route.arguments().len() != 7
            || route.arguments().read_u32(0, 7) != Ok(0)
        {
            return Err(replication::Error::Shape);
        }
        if let Some(choice) = self.street.get_mut(&p) {
            choice.requested = true;
        }
        Ok(true)
    }
    pub(super) fn ready(
        &mut self,
        confirmations: &BTreeSet<u16>,
        cars: &BTreeMap<u16, (u16, bool)>,
        allowed: impl Fn(u16) -> bool,
    ) -> Vec<events::Input> {
        for &p in confirmations {
            self.confirm(p);
        }
        let mut inputs = Vec::new();
        self.street.retain(|&participant, choice| {
            if !allowed(participant) {
                return false;
            }
            let mut owned = cars
                .iter()
                .filter_map(|(&car, &owner)| (owner == (participant, true)).then_some(car));
            let Some(car) = owned.next() else {
                return false;
            };
            if owned.next().is_some() || *choice.car.get_or_insert(car) != car {
                return false;
            }
            if !choice.confirmed || !choice.requested || choice.submitted {
                return true;
            }
            inputs.push(events::Input::MapTravel {
                participant,
                car,
                site: choice.site,
                destination: choice.destination,
            });
            choice.submitted = true;
            true
        });
        inputs
    }
}

#[cfg(test)]
mod tests;
