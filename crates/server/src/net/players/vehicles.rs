// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::vehicle_content::population::Owner;
use nfs_protocol::world::{
    BitSpan,
    rpc::{Envelope, Limits, RouteProfile},
};
use nfs_world::{
    content::Message,
    garage::vehicle::Loaded,
    participants::{HostRpc, Lifecycle},
};

#[derive(Default)]
pub(super) struct Output {
    pub messages: Vec<Message>,
    pub sections: Vec<Section>,
    pub replies: Vec<HostRpc>,
}
impl PlayerListener {
    pub(super) fn presentation_events(
        logic: Option<&crate::garage_logic::GarageLogic>,
        which: crate::garage_logic::Which,
        players: &Players,
        ghosts: &BTreeMap<u16, BTreeMap<u16, u16>>,
        persona: u64,
        participant: u16,
    ) -> Result<Vec<HostRpc>, replication::Error> {
        let Some(logic) = logic.filter(|l| l.has(which)) else {
            return Ok(Vec::new());
        };
        if !players.owns_participant(HOST_SELECTOR as u8, persona, participant) {
            return Err(replication::Error::UnknownObject);
        }
        let empty = BTreeMap::new();
        Ok(logic
            .events(which, players, ghosts.get(&participant).unwrap_or(&empty))?
            .into_iter()
            .map(HostRpc::Event)
            .collect())
    }
    pub(super) fn binding_sections(
        bindings: Vec<replication::Record>,
    ) -> Result<Vec<Section>, replication::Error> {
        // The standard section encoder supplies the required setup and validates
        // the complete frame before the listener commits the readiness transition.
        split_scenes(bindings, nfs_world::application::OUTBOUND_FRAME_BITS)
    }
    /// Keep completion refreshes behind their presentation creation, including
    /// under reliable-window backpressure. A due item is consumed only after
    /// its complete generated section is validated and queued.
    pub(super) fn advance_binding_refreshes(
        &mut self,
        world_ms: u64,
    ) -> Result<(), replication::Error> {
        while let Some(&(due, participant)) = self.pending_binding_refreshes.front() {
            if due > world_ms {
                break;
            }
            let records = self.players.vehicle_binding_snapshot(
                HOST_SELECTOR as u8,
                self.persona,
                participant,
            )?;
            let sections = Self::binding_sections(records)?;
            if sections.len() > MAX_PENDING.saturating_sub(self.outbound.entries.len()) {
                break;
            }
            self.queue_entries(sections.into_iter().map(|section| (section, Vec::new())));
            self.pending_binding_refreshes.pop_front();
            tracing::info!(participant, "owned driving handoff bindings refreshed");
        }
        Ok(())
    }
    /// Grant simulation only after a newly created world car reports readiness.
    /// Existing garage cars retain their usual authority.
    pub(super) fn ready_movement(
        owned: BTreeSet<u16>,
        world_cars: &BTreeMap<u16, (u16, bool)>,
    ) -> BTreeSet<u16> {
        owned
            .into_iter()
            .filter(|id| world_cars.get(id).is_none_or(|(_, ready)| *ready))
            .collect()
    }
    pub(super) fn garage_presence(
        roles: Option<&crate::scene_roles::SceneRoles>,
        players: &Players,
        replies: &[HostRpc],
        presence: &mut nfs_world::garage::presence::Presence,
        persona: u64,
    ) -> Result<Vec<HostRpc>, replication::Error> {
        let mut out = Vec::new();
        for reply in replies {
            let HostRpc::Vehicle(vehicle) = reply else {
                continue;
            };
            let endpoint = Self::presence_endpoint(roles, players)?;
            if let Some(notification) = presence.set(endpoint, vehicle.participant, true, |id| {
                players.owns_participant(HOST_SELECTOR as u8, persona, id)
            })? {
                out.push(HostRpc::GaragePresence(notification));
            }
        }
        Ok(out)
    }
    pub(super) fn presence_endpoint(
        roles: Option<&crate::scene_roles::SceneRoles>,
        players: &Players,
    ) -> Result<nfs_world::participants::Endpoint, replication::Error> {
        use nfs_world::{
            garage::presence::COMPONENT,
            participants::Endpoint,
            replication::{Initial, sublevel},
        };
        let scene = players
            .objects()
            .scene(roles.ok_or(replication::Error::Unsupported)?.garage)
            .ok_or(replication::Error::UnknownObject)?;
        let Some(Initial::SubLevel { fields, .. }) =
            players.objects().get(scene).map(|o| &o.initial)
        else {
            return Err(replication::Error::TypeMismatch);
        };
        let Some(sublevel::Initial::RpcBool { rpc, value: false }) = fields.get(COMPONENT) else {
            return Err(replication::Error::TypeMismatch);
        };
        Ok(Endpoint {
            scene,
            selector: rpc.selector,
            serial: rpc.serial,
        })
    }
    /// A participant leaving the garage: presence off when it was the last one.
    pub(super) fn garage_presence_leave(
        roles: Option<&crate::scene_roles::SceneRoles>,
        players: &Players,
        presence: &mut nfs_world::garage::presence::Presence,
        participant: u16,
        persona: u64,
    ) -> Result<Option<HostRpc>, replication::Error> {
        let endpoint = Self::presence_endpoint(roles, players)?;
        Ok(presence
            .set(endpoint, participant, false, |id| {
                players.owns_participant(HOST_SELECTOR as u8, persona, id)
            })?
            .map(HostRpc::GaragePresence))
    }
    /// Remember the world car of a single exiting participant. The car leads
    /// the exit section; garage logic records may follow it (E758).
    pub(super) fn register_world_car(
        world_cars: &mut BTreeMap<u16, (u16, bool)>,
        exited: &[u16],
        section: &Section,
    ) -> Result<(), replication::Error> {
        let ([participant], Some(record)) = (exited, section.records.first()) else {
            return Ok(());
        };
        if !world_cars.contains_key(&record.id) && world_cars.len() >= MAX_WORLD_CARS {
            return Err(replication::Error::Bound);
        }
        world_cars.insert(record.id, (*participant, false));
        Ok(())
    }
    /// The client's glass condition reports on a world car we created (it
    /// sends three on every new player car; E748/E750/E751). The first one
    /// assigns the participant its next spawn value; `Some(None)` is a
    /// recognized report that needs no assignment (repeat, or no SpawnPoints
    /// scene bound). The glass reply and the assignment's delivery (see
    /// `release_spawns`) are the caller's.
    pub(super) fn world_car_ready(
        message: &nfs_world::logic::Message,
        world_cars: &mut BTreeMap<u16, (u16, bool)>,
        spawn_points: &mut nfs_world::spawn_points::SpawnPoints,
    ) -> Result<Option<Option<nfs_world::participants::Notification>>, replication::Error> {
        let nfs_world::logic::Message::Reached { target, .. } = message else {
            return Ok(None);
        };
        if !crate::glass::Glass::recognizes(message) {
            return Ok(None);
        }
        let Some((participant, assigned)) = world_cars.get_mut(&target.ghost) else {
            return Ok(None);
        };
        if *assigned || spawn_points.bindings().is_none() {
            return Ok(Some(None));
        }
        let value = spawn_points.next_value(*participant);
        let notification = spawn_points.assign(*participant, value)?;
        *assigned = true;
        Ok(Some(Some(notification)))
    }
    /// The host teleport of a world car to the configured SpawnPoints
    /// TeleportLocation, on the startup TeleportingParticipantState endpoint
    /// (`nfs_world::teleport`). `None` without exit bindings or destination.
    pub(super) fn exit_teleport(
        exit: Option<nfs_world::participants::ExitBindings>,
        layout: Option<&crate::vehicle_content::layout::Layout>,
        participant: u16,
        vehicle: u16,
        selected: Option<nfs_content::events::restart::Destination>,
    ) -> Option<nfs_world::teleport::Command> {
        let (position, basis) = match selected {
            Some(destination) => (destination.position, destination.basis),
            None => {
                let destination = layout?.exit_teleport()?;
                (destination.locator(), destination.basis())
            }
        };
        Some(nfs_world::teleport::Command {
            endpoint: exit?.state_77,
            participant,
            vehicle,
            position,
            basis,
            speed: 0.,
        })
    }
    /// Assignments due by `world_ms`, oldest first. Official hosts send the
    /// spawn assignment 0.8-1 s after the world car's glass reports, in a frame
    /// with a level poll (E101: 777 ms, E742: 970 ms); E765's assignment 145 ms
    /// after exit was never requested.
    pub(super) fn release_spawns(
        pending: &mut VecDeque<(u64, nfs_world::participants::Notification)>,
        world_ms: u64,
    ) -> Vec<nfs_world::participants::Notification> {
        let mut due = Vec::new();
        while let Some(&(at, notification)) = pending.front() {
            if at > world_ms {
                break;
            }
            due.push(notification);
            pending.pop_front();
        }
        due
    }
    /// Garage exit: swap the participant's garage car for its world car in one
    /// section (deletion and creation, absolute origin as for garage cars).
    /// `None` when no world spawn or garage content is configured.
    pub(super) fn exit_world_car(
        players: &mut Players,
        population: Option<&mut Population>,
        inventory: Option<&Inventory>,
        content: Option<&GarageContent>,
        participant: u16,
        persona: u64,
    ) -> Result<Option<(Section, Vec<u16>)>, replication::Error> {
        let (Some(population), Some(inventory), Some(content)) = (population, inventory, content)
        else {
            return Ok(None);
        };
        if content.layout.world_spawn().is_none() && content.layout.exit_teleport().is_none() {
            return Ok(None);
        }
        let mut spawned = population.spawn_world(
            players,
            Owner {
                connection: HOST_SELECTOR as u8,
                persona,
                participant,
            },
            inventory,
            &content.vehicles,
            &content.layout,
        )?;
        if !spawned.messages.is_empty() {
            // The car bundle was registered at garage entry; a new registration
            // here would need content delivery before the creation.
            return Err(replication::Error::Unsupported);
        }
        spawned.records.extend(players.actor_departing(
            HOST_SELECTOR as u8,
            persona,
            participant,
        )?);
        // The garage car stays on the wire until the client reports the world
        // car; the official host deletes it in a later frame (E742, E759).
        Ok(Some((
            Section {
                float_bits: None,
                flag: false,
                deleted: Vec::new(),
                setup: Some(Setup::RawEscape([0; 3])),
                records: spawned.records,
            },
            spawned.deleted,
        )))
    }
    /// The deferred garage car deletion for a world car's first report.
    pub(super) fn garage_car_deletion(
        message: &nfs_world::logic::Message,
        deferred: &mut BTreeMap<u16, Vec<u16>>,
    ) -> Option<Section> {
        let nfs_world::logic::Message::Reached { target, .. } = message else {
            return None;
        };
        let deleted = deferred.remove(&target.ghost)?;
        Some(Section {
            float_bits: None,
            flag: false,
            deleted,
            setup: None,
            records: Vec::new(),
        })
    }
    pub(super) fn populate(
        players: &mut Players,
        participants: &Lifecycle,
        population: Option<&mut Population>,
        inventory: Option<&Inventory>,
        content: Option<&GarageContent>,
        persona: u64,
    ) -> Result<Output, replication::Error> {
        let (Some(population), Some(inventory), Some(content)) = (population, inventory, content)
        else {
            return Ok(Output::default());
        };
        let mut output = Output::default();
        for participant in participants.waiting_garage() {
            let spawned = population.spawn(
                players,
                Owner {
                    connection: HOST_SELECTOR as u8,
                    persona,
                    participant,
                },
                inventory.clone(),
                &content.vehicles,
                &content.layout,
                [0.; 3],
            )?;
            let mut sections = if spawned.records.is_empty() {
                Vec::new()
            } else {
                split_scenes(
                    spawned.records,
                    nfs_world::application::OUTBOUND_FRAME_BITS - 100,
                )?
            };
            for section in &mut sections {
                section.setup = Some(Setup::RawEscape([0; 3]));
            }
            output.sections.extend(sections);
            output.messages.extend(spawned.messages);
            output
                .replies
                .extend(spawned.bindings.into_iter().map(HostRpc::Vehicle));
        }
        Ok(output)
    }
    pub(super) fn vehicle_loaded(
        population: &mut Population,
        players: &Players,
        persona: u64,
        body: BitSpan<'_>,
    ) -> Result<bool, replication::Error> {
        let envelope = Envelope::decode(
            body,
            Limits {
                max_input_bits: 4096,
                max_references: 32,
                max_payload_bytes: 256,
            },
        )
        .map_err(|_| replication::Error::Shape)?;
        let route = envelope
            .route(RouteProfile::ClientSend)
            .map_err(|_| replication::Error::Shape)?;
        let Some(&scene) = envelope.references().first() else {
            return Ok(false);
        };
        if !population.has_endpoint(scene, route.selector()) || route.method_index() != 1 {
            return Ok(false);
        }
        let loaded = Loaded::decode(body)?;
        population.acknowledge(
            players,
            Owner {
                connection: HOST_SELECTOR as u8,
                persona,
                participant: loaded.participant,
            },
            loaded,
        )?;
        Ok(true)
    }
}
