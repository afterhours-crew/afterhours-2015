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
}
impl State {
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
            if old.site == site {
                return Ok(());
            }
            if old.submitted {
                return Err(replication::Error::Shape);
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
    pub(super) fn receive(
        &mut self,
        definitions: Option<&Definitions>,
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
        let mut matches = definitions.locations.iter().filter(|(site, _)| {
            world.scene_endpoint(site.scene_key, site.serializer)
                == Some((request.scene, request.selector))
        });
        let Some((&site, points)) = matches.next() else {
            return Err(replication::Error::UnknownObject);
        };
        if matches.next().is_some() {
            return Err(replication::Error::Shape);
        }
        let stage = participants.stage(request.participant);
        if matches!(stage, Some(Stage::FreeRoam | Stage::ReturnPrompted)) {
            self.select_street(request.participant, site, points, now)?;
        } else {
            self.select(request.participant, site, stage, points)?;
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
        if self.street.is_empty() {
            return Ok(false);
        }
        let Some(exit) = participants.exit_bindings() else {
            return Ok(false);
        };
        let world = players.objects();
        let Some(replication::Initial::SubLevel { prefix, .. }) =
            world.get(exit.state_77.scene).map(|o| &o.initial)
        else {
            return Ok(false);
        };
        let Some(endpoint) = world.scene_endpoint(prefix.content_key, 97) else {
            return Ok(false);
        };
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
        if envelope.references().first() != Some(&endpoint.0) || route.selector() != endpoint.1 {
            return Ok(false);
        }
        let &[_, p] = envelope.references() else {
            return Err(replication::Error::Shape);
        };
        if !players.owns_participant(HOST_SELECTOR as u8, persona, p) {
            return Err(replication::Error::UnknownObject);
        }
        if envelope.words() != [0, 0]
            || !envelope.remaining().is_empty()
            || route.method_index() != 0
            || route.arguments().len() != 7
            || route.arguments().read_u32(0, 7) != Ok(0)
        {
            return Err(replication::Error::Shape);
        }
        let choice = self.street.get_mut(&p).ok_or(replication::Error::Shape)?;
        choice.requested = true;
        Ok(true)
    }
    pub(super) fn ready(
        &mut self,
        confirmations: &BTreeSet<u16>,
        cars: &BTreeMap<u16, (u16, bool)>,
        allowed: impl Fn(u16) -> bool,
    ) -> Result<Vec<events::Input>, replication::Error> {
        for &p in confirmations {
            self.confirm(p);
        }
        let mut inputs = Vec::new();
        for (&participant, choice) in &mut self.street {
            if !choice.confirmed || !choice.requested || choice.submitted {
                continue;
            }
            if !allowed(participant) {
                return Err(replication::Error::Shape);
            }
            let mut owned = cars
                .iter()
                .filter_map(|(&car, &owner)| (owner == (participant, true)).then_some(car));
            let car = owned.next().ok_or(replication::Error::UnknownObject)?;
            if owned.next().is_some() {
                return Err(replication::Error::DuplicateObject);
            }
            inputs.push(events::Input::MapTravel {
                participant,
                car,
                destination: choice.destination,
            });
            choice.submitted = true;
        }
        Ok(inputs)
    }
}

#[cfg(test)]
mod tests;
