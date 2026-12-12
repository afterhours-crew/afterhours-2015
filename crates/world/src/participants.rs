// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    bits::BitWriter,
    replication::{Error, Initial, Record, sublevel},
};
use nfs_protocol::world::{
    BitSpan,
    rpc::{Envelope, Limits, RouteProfile, Serial},
};
use std::collections::{BTreeMap, BTreeSet};

const MAX_PARTICIPANTS: usize = 128;

mod garage_composite;
pub mod intro;
pub mod membership;
mod narrative;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Endpoint {
    pub scene: u16,
    pub selector: u16,
    pub serial: Serial,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Call {
    Add,
    Enter,
    Leave,
    LoadInventory,
    /// Leave carrying a nonzero 5-bit tail (observed 31 when the garage exit
    /// leaves startup state 4).
    LeaveTagged(u8),
    /// Method-2 call on a participant-scoped garage endpoint at garage exit.
    Notify,
    /// Method-2 call carrying a nonzero 5-bit tail for empty garage slots.
    NotifyTagged(u8),
    /// Method 0 carrying a u32 argument (SpawnPoints assignment id).
    Assign(u32),
    /// Method 1 carrying a u64 item id in two words (the garage slot
    /// binding, the same wire form as `garage::Binding`), re-sent for the
    /// returning car's slot inside the return chain.
    GarageItem(u64),
}
impl Call {
    pub fn method(self) -> u32 {
        match self {
            Self::Add | Self::Enter | Self::Assign(_) => 0,
            Self::Leave | Self::LeaveTagged(_) | Self::GarageItem(_) => 1,
            Self::LoadInventory | Self::Notify | Self::NotifyTagged(_) => 2,
        }
    }
    pub fn argument(self) -> Option<u32> {
        match self {
            Self::Assign(value) => Some(value),
            _ => None,
        }
    }
    /// The 5 bits written after the method word and argument; zero except
    /// `LeaveTagged`.
    pub fn tail(self) -> u8 {
        match self {
            Self::LeaveTagged(tail) | Self::NotifyTagged(tail) => tail,
            _ => 0,
        }
    }
}
/// A host call on one serializer of an entity the client already holds, with
/// no arguments: the collision query's Begin (1) and Terminate (2) controls.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EntityCall {
    pub entity: u16,
    pub selector: u16,
    pub serial: Serial,
    pub method: u32,
}
impl EntityCall {
    pub fn encode(self) -> Result<BitWriter, Error> {
        if self.entity == 0 || self.entity > 8191 || self.selector > 511 {
            return Err(Error::Bound);
        }
        let mut payload = BitWriter::new();
        payload
            .put(self.selector.into(), 9)
            .put(self.serial.value().into(), 10)
            .put(self.method.into(), 32)
            .align();
        let mut body = BitWriter::new();
        body.put(0, 32)
            .put(0, 32)
            .put(1, 8)
            .put(self.entity.into(), 13)
            .put(payload.bytes().len() as u64, 9)
            .put_span(payload.span());
        Ok(body)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Notification {
    pub endpoint: Endpoint,
    pub participant: u16,
    pub call: Call,
}
impl Notification {
    pub fn encode(self) -> Result<BitWriter, Error> {
        if self.endpoint.scene == 0
            || self.endpoint.scene > 8191
            || self.endpoint.selector > 511
            || self.participant == 0
            || self.participant > 8191
            || self.call.tail() > 31
        {
            return Err(Error::Bound);
        }
        let mut payload = BitWriter::new();
        payload
            .put(self.endpoint.selector.into(), 9)
            .put(self.endpoint.serial.value().into(), 10)
            .put(self.call.method().into(), 32);
        if let Call::GarageItem(item) = self.call {
            if item == 0 {
                return Err(Error::Bound);
            }
            payload.put(item & 0xffff_ffff, 32).put(item >> 32, 32);
        } else if let Some(argument) = self.call.argument() {
            payload.put(argument.into(), 32);
        }
        payload.put(self.call.tail().into(), 5);
        payload.align();
        let mut body = BitWriter::new();
        body.put(0, 32)
            .put(0, 32)
            .put(2, 8)
            .put(self.endpoint.scene.into(), 13)
            .put(self.participant.into(), 13)
            .put(payload.bytes().len() as u64, 9)
            .put_span(payload.span());
        Ok(body)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Bindings {
    pub manager: Endpoint,
    pub preparing: Endpoint,
    pub inventory: Endpoint,
    pub persistent: Endpoint,
    pub check_player: Endpoint,
    pub persistent_loaded: Endpoint,
    pub garage: [Endpoint; 5],
    pub recovery: Endpoint,
    pub progression_loaded: Endpoint,
    pub entered_game: Endpoint,
    pub enter_garage_from_boot: Endpoint,
    pub begin_garage: Endpoint,
    pub loading_garage: Endpoint,
    pub composite: Endpoint,
    pub initial_teleport: Endpoint,
    pub customization: Endpoint,
}
impl Bindings {
    pub fn from_records(
        records: &[Record],
        gameplay_key: u32,
        startup_key: u32,
    ) -> Result<Option<Self>, Error> {
        if gameplay_key <= 1 || startup_key <= 1 || gameplay_key == startup_key {
            return Err(Error::Shape);
        }
        fn endpoint(
            records: &[Record],
            key: u32,
            index: usize,
            gameplay_key: u32,
        ) -> Result<Endpoint, Error> {
            let mut found = records.iter().filter_map(|record| match &record.initial {
                Some(Initial::SubLevel { prefix, fields }) if prefix.content_key == key => {
                    Some((record.id, fields))
                }
                _ => None,
            });
            let (scene, fields) = found.next().ok_or(Error::UnknownObject)?;
            if found.next().is_some() {
                return Err(Error::DuplicateObject);
            }
            let rpc = if key == gameplay_key && (8..=12).contains(&index) {
                match fields.get(index) {
                    Some(sublevel::Initial::Rpc(rpc)) => rpc,
                    _ => return Err(Error::TypeMismatch),
                }
            } else {
                match fields.get(index) {
                    Some(sublevel::Initial::RpcReferences { rpc, value }) if value.is_empty() => {
                        rpc
                    }
                    _ => return Err(Error::TypeMismatch),
                }
            };
            Ok(Endpoint {
                scene,
                selector: rpc.selector,
                serial: rpc.serial,
            })
        }
        if !records.iter().any(|r| matches!(&r.initial, Some(Initial::SubLevel { prefix, .. }) if prefix.content_key == startup_key)) { return Ok(None); }
        Ok(Some(Self {
            manager: endpoint(records, gameplay_key, 1, gameplay_key)?,
            preparing: endpoint(records, startup_key, 6, gameplay_key)?,
            inventory: endpoint(records, startup_key, 11, gameplay_key)?,
            persistent: endpoint(records, startup_key, 7, gameplay_key)?,
            check_player: endpoint(records, startup_key, 8, gameplay_key)?,
            persistent_loaded: endpoint(records, startup_key, 25, gameplay_key)?,
            garage: [8, 9, 10, 11, 12]
                .map(|index| endpoint(records, gameplay_key, index, gameplay_key))
                .into_iter()
                .collect::<Result<Vec<_>, _>>()?
                .try_into()
                .map_err(|_| Error::Shape)?,
            recovery: endpoint(records, startup_key, 21, gameplay_key)?,
            progression_loaded: endpoint(records, startup_key, 18, gameplay_key)?,
            entered_game: endpoint(records, startup_key, 19, gameplay_key)?,
            enter_garage_from_boot: endpoint(records, startup_key, 114, gameplay_key)?,
            begin_garage: endpoint(records, startup_key, 95, gameplay_key)?,
            loading_garage: endpoint(records, startup_key, 90, gameplay_key)?,
            composite: endpoint(records, startup_key, 89, gameplay_key)?,
            initial_teleport: endpoint(records, startup_key, 86, gameplay_key)?,
            customization: endpoint(records, startup_key, 87, gameplay_key)?,
        }))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage {
    LoadingInventory,
    LoadingPersistentData,
    PersistentDataLoaded,
    Progressing,
    /// First-drive bootstrap; the temporary vehicle must be ready before teleport.
    IntroSpawning,
    IntroTeleporting,
    IntroRendering,
    IntroOpening,
    /// Opening completed; retain input ownership until the first mode is ready.
    IntroStartingDrive,
    IntroMovie,
    IntroRelocating,
    IntroEnteringGarage,
    IntroLoadingGarage,
    IntroCarSelection,
    IntroComposite,
    LoadingGarage,
    /// A selected garage composite sequence holds Composite State until its
    /// native completion (the career intro instance held it 112.4 s).
    GarageComposite,
    EntryBlocked,
    Customization,
    /// Garage exit requested; the client loads the world (startup state 77).
    ExitingGarage,
    /// The client reported the world loaded (startup state 78).
    EnteringWorld,
    /// The client reported the world ready; the arrive sequence plays
    /// (startup field 79, wire selector 78).
    Arriving,
    /// Startup state 2 after the exit chain: driving in the open world.
    FreeRoam,
    /// The crash cinematic owns input until its sequence completes.
    Crashing,
    /// The client's first startup field-100 request of a spawn-zone visit: its
    /// Enter Garage prompt shows. Still free roam; nothing is answered. The
    /// return begins when the request repeats while the car is still in the
    /// zone, which the client does on PageDown when the first request went
    /// unanswered (E827: a repeat 34 s after the arrival request; E841c: an
    /// answered first request made PageDown close the prompt instead). Leaving
    /// the zone ends the prompt.
    ReturnPrompted,
    /// The garage-entry sequence is running while the garage is prepared.
    ReturningToGarage,
    /// An owned in-world relocation; its caller drives the teleport handshake.
    Relocating,
    /// A narrative location's accepted video mission: its intro sequence,
    /// video and outro hold the participant outside the Alive state.
    NarrativeMovie,
}
/// Garage-exit endpoints of the startup and garage sublevels, by field index:
/// startup 97 and garage 9 are the client's exit requests, startup 81 its
/// world-ready request, the rest host states and garage calls (E747).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExitBindings {
    pub exit_request: Endpoint,
    pub garage_exit_request: Endpoint,
    pub state_94: Endpoint,
    pub state_4: Endpoint,
    pub state_3: Endpoint,
    pub state_77: Endpoint,
    pub state_83: Endpoint,
    pub state_78: Endpoint,
    pub ready_request: Endpoint,
    pub state_79: Endpoint,
    pub state_2: Endpoint,
    pub garage_calls: [Endpoint; 5],
}
type Scene<'a> = (u16, &'a [sublevel::Initial]);
/// Startup state endpoints for an owned return from free roam.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReturnBindings {
    pub request: Endpoint,
    pub free_roam: Endpoint,
    pub preparing: [Endpoint; 4],
    pub sequence: Endpoint,
    pub finishing: [Endpoint; 3],
}
impl ReturnBindings {
    fn entering(
        self,
        participant: u16,
        slots: Option<(Bindings, crate::garage::Slots)>,
    ) -> Vec<Notification> {
        let mut chain = vec![(self.free_roam, Call::Leave)];
        for (i, endpoint) in self.preparing.into_iter().enumerate() {
            chain.push((endpoint, Call::Enter));
            if i == 3
                && let Some((bindings, slots)) = slots
            {
                chain.extend(
                    bindings
                        .garage
                        .into_iter()
                        .zip(slots.values())
                        .map(|(e, item)| {
                            (e, item.map_or(Call::NotifyTagged(19), Call::GarageItem))
                        }),
                );
            }
            chain.push((
                endpoint,
                if i == 1 || i == 2 {
                    Call::LeaveTagged(31)
                } else {
                    Call::Leave
                },
            ));
        }
        chain.push((self.sequence, Call::Enter));
        chain
            .into_iter()
            .map(|(endpoint, call)| Notification {
                endpoint,
                participant,
                call,
            })
            .collect()
    }
    pub fn from_records(records: &[Record], startup_key: u32) -> Result<Option<Self>, Error> {
        let mut scenes = records.iter().filter_map(|r| match &r.initial {
            Some(Initial::SubLevel { prefix, fields }) if prefix.content_key == startup_key => {
                Some((r.id, fields))
            }
            _ => None,
        });
        let Some((scene, fields)) = scenes.next() else {
            return Ok(None);
        };
        if scenes.next().is_some() {
            return Err(Error::DuplicateObject);
        }
        let endpoint = |index| {
            let rpc = match fields.get(index) {
                Some(
                    sublevel::Initial::Rpc(rpc) | sublevel::Initial::RpcReferences { rpc, .. },
                ) => rpc,
                _ => return Err(Error::TypeMismatch),
            };
            Ok(Endpoint {
                scene,
                selector: rpc.selector,
                serial: rpc.serial,
            })
        };
        Ok(Some(Self {
            request: endpoint(101)?,
            free_roam: endpoint(2)?,
            preparing: [endpoint(62)?, endpoint(64)?, endpoint(66)?, endpoint(74)?],
            sequence: endpoint(68)?,
            finishing: [endpoint(69)?, endpoint(71)?, endpoint(61)?],
        }))
    }
}
impl ExitBindings {
    pub fn from_records(
        records: &[Record],
        startup_key: u32,
        garage_key: u32,
    ) -> Result<Option<Self>, Error> {
        fn scene(records: &[Record], key: u32) -> Result<Option<Scene<'_>>, Error> {
            let mut found = records.iter().filter_map(|record| match &record.initial {
                Some(Initial::SubLevel { prefix, fields }) if prefix.content_key == key => {
                    Some((record.id, fields.as_slice()))
                }
                _ => None,
            });
            let first = found.next();
            if found.next().is_some() {
                return Err(Error::DuplicateObject);
            }
            Ok(first)
        }
        fn endpoint((scene, fields): Scene<'_>, index: usize) -> Result<Endpoint, Error> {
            let rpc = match fields.get(index) {
                Some(sublevel::Initial::Rpc(rpc)) => rpc,
                Some(sublevel::Initial::RpcReferences { rpc, .. }) => rpc,
                _ => return Err(Error::TypeMismatch),
            };
            Ok(Endpoint {
                scene,
                selector: rpc.selector,
                serial: rpc.serial,
            })
        }
        if startup_key == garage_key {
            return Err(Error::Shape);
        }
        let (Some(startup), Some(garage)) =
            (scene(records, startup_key)?, scene(records, garage_key)?)
        else {
            return Ok(None);
        };
        Ok(Some(Self {
            exit_request: endpoint(startup, 97)?,
            garage_exit_request: endpoint(garage, 9)?,
            state_94: endpoint(startup, 94)?,
            state_4: endpoint(startup, 4)?,
            state_3: endpoint(startup, 3)?,
            state_77: endpoint(startup, 77)?,
            state_83: endpoint(startup, 83)?,
            state_78: endpoint(startup, 78)?,
            ready_request: endpoint(startup, 81)?,
            state_79: endpoint(startup, 79)?,
            state_2: endpoint(startup, 2)?,
            garage_calls: [
                endpoint(garage, 1)?,
                endpoint(garage, 4)?,
                endpoint(garage, 5)?,
                endpoint(garage, 6)?,
                endpoint(garage, 7)?,
            ],
        }))
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ExitRoute {
    Exit,
    GarageExit,
    WorldLoaded,
    WorldReady,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Entry {
    pub pending_videos: u16,
    pub pending_item_updates: bool,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Lifecycle {
    /// The committed and the published scene membership (`membership::Views`).
    membership: membership::Views,
    bindings: Option<Bindings>,
    intro: Option<intro::Bindings>,
    /// Only participants who entered this session's intro own its late replies.
    intro_started: BTreeMap<u16, intro::Chapter>,
    stages: BTreeMap<u16, Stage>,
    garage: Option<crate::garage::Slots>,
    garage_sent: BTreeSet<u16>,
    entries: BTreeMap<u16, Entry>,
    exit: Option<ExitBindings>,
    exited: Vec<u16>,
    arriving: Vec<u16>,
    returning: Option<ReturnBindings>,
    returned_requests: Vec<u16>,
    prompted_requests: Vec<u16>,
    /// Participants with a garage request before free roam. `arrived`
    /// carries this pending request into free roam; a zone release ends it.
    /// This state alone does not establish whether the client UI is visible.
    arrival_prompts: BTreeSet<u16>,
    /// Participants whose garage-entry box the host disabled (spawnpoints
    /// s4 = 0): the client then sends a request only for the player's
    /// prompt accept, and the first one starts the return (official E742
    /// seg03 and E1026 1118.936 s, answered in 300-408 ms). While the box is
    /// enabled its automatic request on approach is only the prompt.
    entry_box_off: BTreeSet<u16>,
    /// Participants whose garage composite mission is enabled, with the
    /// owner's index of the enabled chapter's composite, as the owner last
    /// reported from committed state (`garage_composite`).
    composite_enabled: BTreeMap<u16, usize>,
    /// Participants whose current garage load selected a composite at its
    /// BeginGarageState Enter, with that chapter's index: kept from the Enter
    /// through the composite's completion (`garage_composite`).
    composite_selected: BTreeMap<u16, usize>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Outcome {
    Unsupported,
    Repeated,
    Advanced(Vec<Notification>),
}
impl Lifecycle {
    /// Drain domain changes inside the same candidate transaction as RPCs.
    pub fn take_state_operations(&mut self) -> Result<Vec<membership::Operation>, Error> {
        self.membership.take()
    }
    /// Drain the published view's changes, in the same transaction.
    pub fn take_published_operations(&mut self) -> Result<Vec<membership::Operation>, Error> {
        self.membership.take_published()
    }
    /// Other scene services (such as a movie) share this transaction journal.
    /// The change is committed and published together.
    pub fn state_operation(&mut self, operation: membership::Operation) {
        self.membership.push(operation);
    }
    /// An owning service supplies its explicit domain path, independently of
    /// how and when it publishes the corresponding wire notifications. The
    /// path is committed and published together.
    pub fn state_path(&mut self, participant: u16, path: &[Endpoint]) {
        self.membership.path(participant, path);
    }
    /// Commit a path without publishing it: the owner publishes the matching
    /// calls later with `publish_calls`.
    pub fn commit_path(&mut self, participant: u16, path: &[Endpoint]) {
        self.membership.commit_path(participant, path);
    }
    /// Record STARTUP calls the owner has just queued in the published view
    /// only (`membership::Views::publish_calls`).
    pub fn publish_calls(&mut self, participant: u16, calls: &[(Endpoint, Call)]) {
        self.membership.publish_calls(participant, calls);
    }
    /// Reserve an in-world relocation only for a participant already in free roam.
    /// The caller publishes its protocol transitions atomically with this change.
    pub fn begin_relocation(&mut self, participant: u16) -> Result<(), Error> {
        let stage = self
            .stages
            .get_mut(&participant)
            .ok_or(Error::UnknownObject)?;
        if !matches!(stage, Stage::FreeRoam | Stage::ReturnPrompted) {
            return Err(Error::Shape);
        }
        *stage = Stage::Relocating;
        self.arrival_prompts.remove(&participant);
        self.prompted_requests.retain(|&p| p != participant);
        Ok(())
    }
    pub fn finish_relocation(&mut self, participant: u16) -> Result<(), Error> {
        let stage = self
            .stages
            .get_mut(&participant)
            .ok_or(Error::UnknownObject)?;
        if *stage != Stage::Relocating {
            return Err(Error::Shape);
        }
        *stage = Stage::FreeRoam;
        Ok(())
    }
    pub fn bind_return(&mut self, records: &[Record], startup_key: u32) -> Result<bool, Error> {
        if self.returning.is_some() {
            return Err(Error::DuplicateObject);
        }
        self.returning = ReturnBindings::from_records(records, startup_key)?;
        Ok(self.returning.is_some())
    }
    pub fn take_returning(&mut self) -> Vec<u16> {
        std::mem::take(&mut self.returned_requests)
    }
    /// The garage-entry box value the client was told for `participant`.
    pub fn set_entry_box(&mut self, participant: u16, enabled: bool) {
        if enabled {
            self.entry_box_off.remove(&participant);
        } else {
            self.entry_box_off.insert(participant);
        }
    }
    /// Participants whose Enter Garage prompt began since the last call.
    pub fn take_prompted(&mut self) -> Vec<u16> {
        std::mem::take(&mut self.prompted_requests)
    }
    /// The prompted participant's car left the spawn zone: the prompt is gone
    /// and the next request is a first request again, in free roam or still
    /// during the arrival.
    pub fn leave_prompt(&mut self, participant: u16) -> Outcome {
        if self.arrival_prompts.remove(&participant) {
            return Outcome::Advanced(Vec::new());
        }
        match self.stages.get_mut(&participant) {
            Some(stage @ Stage::ReturnPrompted) => {
                *stage = Stage::FreeRoam;
                Outcome::Advanced(Vec::new())
            }
            Some(Stage::FreeRoam) => Outcome::Repeated,
            _ => Outcome::Unsupported,
        }
    }
    /// Called only after validating and completing this owner's entry sequence.
    pub fn returned_to_garage(&mut self, participant: u16) -> Outcome {
        let (Some(b), Some(r)) = (self.bindings, self.returning) else {
            return Outcome::Unsupported;
        };
        let Some(stage) = self.stages.get_mut(&participant) else {
            return Outcome::Unsupported;
        };
        *stage = match *stage {
            Stage::ReturningToGarage => Stage::LoadingGarage,
            Stage::IntroEnteringGarage => Stage::IntroLoadingGarage,
            _ => return Outcome::Repeated,
        };
        let ordinary = *stage == Stage::LoadingGarage;
        // BeginGarageState is entered below: the garage composite selection.
        self.select_composite(participant, ordinary);
        let mut path = vec![r.sequence];
        path.extend(r.finishing);
        path.extend([b.begin_garage, b.loading_garage]);
        self.membership.path(participant, &path);
        let mut chain = vec![(r.sequence, Call::Leave)];
        for endpoint in r.finishing {
            chain.extend([(endpoint, Call::Enter), (endpoint, Call::LeaveTagged(31))]);
        }
        chain.extend([
            (b.begin_garage, Call::Enter),
            (b.begin_garage, Call::Leave),
            (b.loading_garage, Call::Enter),
        ]);
        Outcome::Advanced(
            chain
                .into_iter()
                .map(|(endpoint, call)| Notification {
                    endpoint,
                    participant,
                    call,
                })
                .collect(),
        )
    }
    pub fn waiting_garage(&self) -> Vec<u16> {
        self.stages
            .iter()
            .filter_map(|(&id, stage)| (*stage == Stage::LoadingGarage).then_some(id))
            .collect()
    }
    pub fn set_garage(&mut self, ids: [Option<u64>; 5]) -> Result<(), Error> {
        let slots = crate::garage::Slots::new(ids)?;
        if self.garage.is_some_and(|old| old != slots) {
            return Err(Error::Unsupported);
        }
        self.garage = Some(slots);
        Ok(())
    }
    pub fn take_garage_bindings(&mut self) -> Vec<crate::garage::Binding> {
        let (Some(bindings), Some(slots)) = (self.bindings, self.garage) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (&participant, &stage) in &self.stages {
            if stage != Stage::LoadingPersistentData || !self.garage_sent.insert(participant) {
                continue;
            }
            for (endpoint, item) in bindings.garage.into_iter().zip(slots.values()) {
                if let Some(item) = item {
                    out.push(crate::garage::Binding {
                        endpoint,
                        participant,
                        item,
                    });
                }
            }
        }
        out
    }
    /// Publish slot changes only for this owner's participants already in the
    /// garage. Zero is the native empty item reference.
    pub fn replace_garage(
        &mut self,
        previous: crate::garage::Slots,
        next: crate::garage::Slots,
        owns: impl Fn(u16) -> bool,
    ) -> Result<Vec<crate::garage::Binding>, Error> {
        if self.garage != Some(previous) {
            return Err(Error::Shape);
        }
        let bindings = self.bindings.ok_or(Error::UnknownObject)?;
        let mut out = Vec::new();
        let mut owned = false;
        for (&participant, &stage) in &self.stages {
            if !owns(participant) {
                continue;
            }
            owned = true;
            if !matches!(stage, Stage::Customization | Stage::IntroCarSelection)
                || (stage == Stage::Customization && !self.garage_sent.contains(&participant))
            {
                return Err(Error::Shape);
            }
            for (i, endpoint) in bindings.garage.into_iter().enumerate() {
                if previous.values()[i] != next.values()[i] {
                    out.push(crate::garage::Binding {
                        endpoint,
                        participant,
                        item: next.values()[i].unwrap_or(0),
                    });
                }
            }
        }
        if !owned {
            return Err(Error::UnknownObject);
        }
        self.garage = Some(next);
        Ok(out)
    }
    pub fn finish_persistent(&mut self, connected: impl Fn(u16) -> bool) -> Vec<Notification> {
        let Some(bindings) = self.bindings else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (&participant, stage) in &mut self.stages {
            if *stage == Stage::LoadingPersistentData
                && self.garage_sent.contains(&participant)
                && connected(participant)
            {
                *stage = Stage::PersistentDataLoaded;
                self.membership.path(
                    participant,
                    &[
                        bindings.persistent,
                        bindings.check_player,
                        bindings.persistent_loaded,
                    ],
                );
                out.extend(
                    [
                        (bindings.persistent, Call::Leave),
                        (bindings.check_player, Call::Enter),
                        (bindings.check_player, Call::Leave),
                        (bindings.persistent_loaded, Call::Enter),
                    ]
                    .into_iter()
                    .map(|(endpoint, call)| Notification {
                        endpoint,
                        participant,
                        call,
                    }),
                );
            }
        }
        out
    }
    pub fn waiting_progression(&self) -> Vec<u16> {
        self.stages
            .iter()
            .filter(|(_, stage)| **stage == Stage::PersistentDataLoaded)
            .map(|(id, _)| *id)
            .collect()
    }
    pub fn begin_progression(&mut self, participant: u16) -> bool {
        match self.stages.get_mut(&participant) {
            Some(stage) if *stage == Stage::PersistentDataLoaded => {
                *stage = Stage::Progressing;
                true
            }
            _ => false,
        }
    }
    pub fn enter_garage_loading(&mut self, participant: u16) -> Vec<Notification> {
        let Some(b) = self.bindings else {
            return Vec::new();
        };
        let Some(stage) = self.stages.get_mut(&participant) else {
            return Vec::new();
        };
        if *stage != Stage::Progressing {
            return Vec::new();
        }
        *stage = Stage::LoadingGarage;
        // BeginGarageState is entered below: the garage composite selection.
        self.select_composite(participant, true);
        self.membership.path(
            participant,
            &[
                b.persistent_loaded,
                b.recovery,
                b.progression_loaded,
                b.entered_game,
                b.enter_garage_from_boot,
                b.begin_garage,
                b.loading_garage,
            ],
        );
        [
            (b.persistent_loaded, Call::Leave),
            (b.recovery, Call::Enter),
            (b.recovery, Call::Leave),
            (b.progression_loaded, Call::Enter),
            (b.progression_loaded, Call::Leave),
            (b.entered_game, Call::Enter),
            (b.entered_game, Call::Leave),
            (b.enter_garage_from_boot, Call::Enter),
            (b.enter_garage_from_boot, Call::Leave),
            (b.begin_garage, Call::Enter),
            (b.begin_garage, Call::Leave),
            (b.loading_garage, Call::Enter),
        ]
        .into_iter()
        .map(|(endpoint, call)| Notification {
            endpoint,
            participant,
            call,
        })
        .collect()
    }
    pub fn enter_garage_with_actor(
        &mut self,
        binding: crate::actors::Binding,
    ) -> Result<Vec<HostRpc>, Error> {
        binding.encode()?;
        let b = self.bindings.ok_or(Error::UnknownObject)?;
        let chain = self.enter_garage_loading(binding.participant);
        let mut out = Vec::with_capacity(chain.len() + 1);
        for notification in chain {
            if notification.endpoint == b.begin_garage && notification.call == Call::Leave {
                out.push(HostRpc::Actor(binding));
            }
            out.push(HostRpc::Participant(notification));
        }
        Ok(out)
    }
    pub fn in_customization(&self) -> Vec<u16> {
        self.stages
            .iter()
            .filter_map(|(&id, stage)| (*stage == Stage::Customization).then_some(id))
            .collect()
    }
    pub fn set_entry(&mut self, participant: u16, entry: Entry) -> Result<(), Error> {
        if participant == 0 || participant > 8191 {
            return Err(Error::Bound);
        }
        if matches!(
            self.stages.get(&participant),
            Some(Stage::EntryBlocked | Stage::Customization)
        ) {
            return Err(Error::Unsupported);
        }
        self.entries.insert(participant, entry);
        Ok(())
    }
    pub fn entry(&self, participant: u16) -> Entry {
        self.entries.get(&participant).copied().unwrap_or_default()
    }
    pub fn enter_customization(&mut self, participant: u16) -> Outcome {
        let Some(b) = self.bindings else {
            return Outcome::Repeated;
        };
        let Some(stage) = self.stages.get_mut(&participant) else {
            return Outcome::Repeated;
        };
        if *stage != Stage::LoadingGarage {
            return Outcome::Repeated;
        }
        if self.composite_selected.contains_key(&participant) {
            // Composite State is held for the selected sequence; its owner
            // advances the participant (`garage_composite_ready`).
            return Outcome::Repeated;
        }
        let entry = self.entries.get(&participant).copied().unwrap_or_default();
        if entry.pending_videos != 0 || entry.pending_item_updates {
            *stage = Stage::EntryBlocked;
            return Outcome::Unsupported;
        }
        *stage = Stage::Customization;
        self.membership.path(
            participant,
            &[
                b.loading_garage,
                b.composite,
                b.initial_teleport,
                b.customization,
            ],
        );
        Outcome::Advanced(
            [
                (b.loading_garage, Call::Leave),
                (b.composite, Call::Enter),
                (b.composite, Call::Leave),
                (b.initial_teleport, Call::Enter),
                (b.initial_teleport, Call::Leave),
                (b.customization, Call::Enter),
            ]
            .into_iter()
            .map(|(endpoint, call)| Notification {
                endpoint,
                participant,
                call,
            })
            .collect(),
        )
    }
    pub fn bind(
        &mut self,
        records: &[Record],
        gameplay_key: u32,
        startup_key: u32,
    ) -> Result<(), Error> {
        if self.bindings.is_some() || !self.stages.is_empty() {
            return Err(Error::DuplicateObject);
        }
        self.bindings = Bindings::from_records(records, gameplay_key, startup_key)?;
        Ok(())
    }
    /// Bind the garage-exit endpoints after `bind`. `Ok(false)` when the
    /// startup or garage scene is absent; the exit then stays unsupported.
    pub fn bind_exit(
        &mut self,
        records: &[Record],
        startup_key: u32,
        garage_key: u32,
    ) -> Result<bool, Error> {
        if self.exit.is_some() {
            return Err(Error::DuplicateObject);
        }
        self.exit = ExitBindings::from_records(records, startup_key, garage_key)?;
        Ok(self.exit.is_some())
    }
    pub fn exit_bindings(&self) -> Option<ExitBindings> {
        self.exit
    }
    /// The bound startup state endpoints, for callers that follow them.
    pub fn lifecycle_bindings(&self) -> Option<Bindings> {
        self.bindings
    }
    /// Participants whose garage exit was granted since the last call; the
    /// caller turns their garage presence off.
    pub fn take_exited(&mut self) -> Vec<u16> {
        std::mem::take(&mut self.exited)
    }
    /// Participants that entered the arrive state since the last call; the
    /// caller starts their arrive sequence.
    pub fn take_arriving(&mut self) -> Vec<u16> {
        std::mem::take(&mut self.arriving)
    }
    /// The arrive sequence completed: leave the arrive state and enter free
    /// roam (startup state 2), as the official host does once the client has
    /// completed the sequence (E101, E742). Preserve a request received
    /// during arrival so the next request in free roam can confirm it.
    pub fn arrived(&mut self, participant: u16) -> Outcome {
        let Some(x) = self.exit else {
            return Outcome::Unsupported;
        };
        match self.stages.get_mut(&participant) {
            Some(stage @ Stage::Arriving) => {
                *stage = if self.arrival_prompts.remove(&participant) {
                    Stage::ReturnPrompted
                } else {
                    Stage::FreeRoam
                };
                self.membership.path(participant, &[x.state_79, x.state_2]);
                Outcome::Advanced(
                    [(x.state_79, Call::Leave), (x.state_2, Call::Enter)]
                        .into_iter()
                        .map(|(endpoint, call)| Notification {
                            endpoint,
                            participant,
                            call,
                        })
                        .collect(),
                )
            }
            Some(Stage::FreeRoam | Stage::ReturnPrompted) => Outcome::Repeated,
            _ => Outcome::Unsupported,
        }
    }
    /// Whether a request from this zone visit awaits confirmation, in free
    /// roam or during arrival. This does not report client UI visibility.
    pub fn prompted(&self, participant: u16) -> bool {
        self.arrival_prompts.contains(&participant)
            || self.stages.get(&participant) == Some(&Stage::ReturnPrompted)
    }
    pub fn in_free_roam(&self) -> Vec<u16> {
        self.stages
            .iter()
            .filter_map(|(&id, stage)| {
                matches!(stage, Stage::FreeRoam | Stage::ReturnPrompted).then_some(id)
            })
            .collect()
    }
    pub fn crashed(&mut self, participant: u16) -> Result<(), Error> {
        let stage = self
            .stages
            .get_mut(&participant)
            .ok_or(Error::UnknownObject)?;
        if !matches!(stage, Stage::FreeRoam | Stage::ReturnPrompted) {
            return Err(Error::Shape);
        }
        *stage = Stage::Crashing;
        self.arrival_prompts.remove(&participant);
        Ok(())
    }
    pub fn recovered(&mut self, participant: u16) -> Result<(), Error> {
        let stage = self
            .stages
            .get_mut(&participant)
            .ok_or(Error::UnknownObject)?;
        if *stage != Stage::Crashing {
            return Err(Error::Shape);
        }
        *stage = Stage::FreeRoam;
        Ok(())
    }
    pub fn available(&self) -> bool {
        self.bindings.is_some()
    }
    /// Whether any participant has begun.
    pub fn has_participants(&self) -> bool {
        !self.stages.is_empty()
    }
    pub fn stage(&self, id: u16) -> Option<Stage> {
        self.stages.get(&id).copied()
    }
    pub fn begin(&mut self, participant: u16) -> Result<Vec<Notification>, Error> {
        let b = self.bindings.ok_or(Error::UnknownObject)?;
        if participant == 0 || participant > 8191 {
            return Err(Error::Bound);
        }
        if self.stages.contains_key(&participant) {
            return Ok(Vec::new());
        }
        if self.stages.len() >= MAX_PARTICIPANTS {
            return Err(Error::Bound);
        }
        self.stages.insert(participant, Stage::LoadingInventory);
        self.membership.push(membership::Operation::Enter {
            participant,
            state: b.preparing,
        });
        self.membership
            .path(participant, &[b.preparing, b.inventory]);
        Ok([
            (b.manager, Call::Add),
            (b.preparing, Call::Enter),
            (b.preparing, Call::Leave),
            (b.inventory, Call::Enter),
            (b.inventory, Call::LoadInventory),
        ]
        .into_iter()
        .map(|(endpoint, call)| Notification {
            endpoint,
            participant,
            call,
        })
        .collect())
    }
    pub fn receive(
        &mut self,
        body: BitSpan<'_>,
        owns: impl Fn(u16) -> bool,
    ) -> Result<Outcome, Error> {
        let Some(b) = self.bindings else {
            return Ok(Outcome::Unsupported);
        };
        let envelope = Envelope::decode(
            body,
            Limits {
                max_input_bits: 4096,
                max_references: 32,
                max_payload_bytes: 256,
            },
        )
        .map_err(|_| Error::Shape)?;
        let route = envelope
            .route(RouteProfile::ClientSend)
            .map_err(|_| Error::Shape)?;
        if let Some(outcome) = self.intro_route(&envelope, &route, &owns)? {
            return Ok(outcome);
        }
        if let Some(outcome) = self.return_route(&envelope, &route, &owns)? {
            return Ok(outcome);
        }
        if let Some(outcome) = self.exit_route(&envelope, &route, &owns)? {
            return Ok(outcome);
        }
        if envelope.references().first() != Some(&b.inventory.scene)
            || route.selector() != b.inventory.selector
            || route.method_index() != 3
        {
            return Ok(Outcome::Unsupported);
        }
        if envelope.words() != [0, 0]
            || envelope.references().len() != 2
            || !envelope.remaining().is_empty()
            || route.arguments().len() != 7
        {
            return Err(Error::Shape);
        }
        let participant = envelope.references()[1];
        if !owns(participant) {
            return Err(Error::UnknownObject);
        }
        let stage = self
            .stages
            .get_mut(&participant)
            .ok_or(Error::UnknownObject)?;
        if *stage != Stage::LoadingInventory {
            return if matches!(
                *stage,
                Stage::LoadingPersistentData
                    | Stage::PersistentDataLoaded
                    | Stage::Progressing
                    | Stage::IntroSpawning
                    | Stage::IntroTeleporting
                    | Stage::IntroRendering
                    | Stage::IntroOpening
                    | Stage::IntroStartingDrive
                    | Stage::IntroMovie
                    | Stage::NarrativeMovie
                    | Stage::IntroRelocating
                    | Stage::LoadingGarage
                    | Stage::EntryBlocked
                    | Stage::GarageComposite
                    | Stage::Customization
                    | Stage::ExitingGarage
                    | Stage::EnteringWorld
                    | Stage::FreeRoam
                    | Stage::ReturnPrompted
            ) {
                Ok(Outcome::Repeated)
            } else {
                Err(Error::Shape)
            };
        }
        *stage = Stage::LoadingPersistentData;
        self.membership
            .path(participant, &[b.inventory, b.persistent]);
        Ok(Outcome::Advanced(
            [(b.inventory, Call::Leave), (b.persistent, Call::Enter)]
                .into_iter()
                .map(|(endpoint, call)| Notification {
                    endpoint,
                    participant,
                    call,
                })
                .collect(),
        ))
    }
}

impl Lifecycle {
    fn return_route(
        &mut self,
        envelope: &Envelope<'_>,
        route: &nfs_protocol::world::rpc::Route<'_>,
        owns: &impl Fn(u16) -> bool,
    ) -> Result<Option<Outcome>, Error> {
        let Some(r) = self.returning else {
            return Ok(None);
        };
        if envelope.references().first() != Some(&r.request.scene)
            || route.selector() != r.request.selector
            || route.method_index() != 0
        {
            return Ok(None);
        }
        let &[_, participant] = envelope.references() else {
            return Err(Error::Shape);
        };
        if envelope.words() != [0, 0]
            || !envelope.remaining().is_empty()
            || route.arguments().len() != 7
        {
            return Err(Error::Shape);
        }
        if !owns(participant) {
            return Err(Error::UnknownObject);
        }
        let stage = self
            .stages
            .get_mut(&participant)
            .ok_or(Error::UnknownObject)?;
        match *stage {
            Stage::ReturningToGarage => return Ok(Some(Outcome::Repeated)),
            // The player accepted the prompt: the return begins.
            Stage::FreeRoam if self.entry_box_off.contains(&participant) => {}
            Stage::FreeRoam => {
                // First request of this zone visit: the prompt shows and the
                // host answers nothing, so that the client repeats the request
                // on PageDown (`Stage::ReturnPrompted`).
                *stage = Stage::ReturnPrompted;
                self.prompted_requests.push(participant);
                return Ok(Some(Outcome::Advanced(Vec::new())));
            }
            Stage::ReturnPrompted => {}
            Stage::ExitingGarage | Stage::EnteringWorld | Stage::Arriving => {
                // Carry a request before free roam into the arrival result.
                // Nothing before free roam confirms; a repeat here is the
                // same prompt. A zone release ends it (`leave_prompt`).
                if self.arrival_prompts.insert(participant) {
                    self.prompted_requests.push(participant);
                }
                return Ok(Some(Outcome::Advanced(Vec::new())));
            }
            _ => return Ok(Some(Outcome::Unsupported)),
        }
        *stage = Stage::ReturningToGarage;
        let mut path = vec![r.free_roam];
        path.extend(r.preparing);
        path.push(r.sequence);
        self.membership.path(participant, &path);
        self.returned_requests.push(participant);
        Ok(Some(Outcome::Advanced(
            r.entering(participant, self.bindings.zip(self.garage)),
        )))
    }
    /// Garage exit and world entry (E747). `Ok(None)` is "not an exit route".
    fn exit_route(
        &mut self,
        envelope: &Envelope<'_>,
        route: &nfs_protocol::world::rpc::Route<'_>,
        owns: &impl Fn(u16) -> bool,
    ) -> Result<Option<Outcome>, Error> {
        let (Some(b), Some(x)) = (self.bindings, self.exit) else {
            return Ok(None);
        };
        let &[scene, participant] = envelope.references() else {
            return Ok(None);
        };
        let is = |e: Endpoint, method: u32| {
            scene == e.scene && route.selector() == e.selector && route.method_index() == method
        };
        let kind = if is(x.exit_request, 0) {
            ExitRoute::Exit
        } else if is(x.garage_exit_request, 0) {
            ExitRoute::GarageExit
        } else if is(x.state_77, 3) {
            ExitRoute::WorldLoaded
        } else if is(x.ready_request, 0) {
            ExitRoute::WorldReady
        } else {
            return Ok(None);
        };
        if envelope.words() != [0, 0]
            || !envelope.remaining().is_empty()
            || route.arguments().len() != 7
        {
            return Err(Error::Shape);
        }
        if !owns(participant) {
            return Err(Error::UnknownObject);
        }
        let stage = self
            .stages
            .get_mut(&participant)
            .ok_or(Error::UnknownObject)?;
        let chain: Vec<(Endpoint, Call)> = match (kind, *stage) {
            (ExitRoute::GarageExit, Stage::Customization | Stage::ExitingGarage) => {
                return Ok(Some(Outcome::Repeated));
            }
            (ExitRoute::Exit, Stage::Customization) => {
                *stage = Stage::ExitingGarage;
                self.membership.path(
                    participant,
                    &[
                        b.customization,
                        x.state_94,
                        x.state_4,
                        x.state_3,
                        x.state_77,
                    ],
                );
                self.exited.push(participant);
                let mut chain = vec![
                    (b.customization, Call::Leave),
                    (x.state_94, Call::Enter),
                    (x.state_94, Call::Leave),
                ];
                chain.extend(x.garage_calls.map(|e| (e, Call::Notify)));
                chain.extend([
                    (x.state_4, Call::Enter),
                    (x.state_4, Call::LeaveTagged(31)),
                    (x.state_3, Call::Enter),
                    (x.state_3, Call::Leave),
                    (x.state_77, Call::Enter),
                ]);
                chain
            }
            (ExitRoute::WorldLoaded, Stage::ExitingGarage) => {
                *stage = Stage::EnteringWorld;
                self.membership
                    .path(participant, &[x.state_77, x.state_83, x.state_78]);
                vec![
                    (x.state_77, Call::Leave),
                    (x.state_83, Call::Enter),
                    (x.state_83, Call::Leave),
                    (x.state_78, Call::Enter),
                ]
            }
            // The arrive state stays until its sequence completes (`arrived`).
            (ExitRoute::WorldReady, Stage::EnteringWorld) => {
                *stage = Stage::Arriving;
                self.membership.path(participant, &[x.state_78, x.state_79]);
                self.arriving.push(participant);
                vec![(x.state_78, Call::Leave), (x.state_79, Call::Enter)]
            }
            (
                ExitRoute::Exit | ExitRoute::WorldLoaded | ExitRoute::WorldReady,
                Stage::ExitingGarage
                | Stage::EnteringWorld
                | Stage::Arriving
                | Stage::FreeRoam
                | Stage::ReturnPrompted,
            ) => return Ok(Some(Outcome::Repeated)),
            _ => return Ok(Some(Outcome::Unsupported)),
        };
        Ok(Some(Outcome::Advanced(
            chain
                .into_iter()
                .map(|(endpoint, call)| Notification {
                    endpoint,
                    participant,
                    call,
                })
                .collect(),
        )))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HostRpc {
    Movie(crate::fmv::Play),
    Bank(crate::bank::Balance),
    Launcher(crate::launchers::Enabled),
    Participant(Notification),
    Garage(crate::garage::Binding),
    Actor(crate::actors::Binding),
    Vehicle(crate::garage::vehicle::Binding),
    GaragePresence(crate::garage::presence::Notification),
    LiveryInvalidation(crate::garage::livery::Invalidation),
    /// SpawnPoints occupied flag (same scene rpc_bool wire shape as presence).
    SpawnOccupied(crate::garage::presence::Notification),
    /// Level root poll (scene-scoped method 0, same wire shape as presence).
    LevelPoll(crate::garage::presence::Notification),
    /// A scene Boolean notification of a participant-in-game-mode property
    /// (same scene rpc_bool wire shape as presence).
    ModeNotification(crate::garage::presence::Notification),
    SequenceStop(crate::sequences::Stop),
    Event(crate::logic::Fire),
    WorldActivation(crate::world_activation::Notification),
    /// Scoring query control on a participant-owned entity serializer.
    Query(EntityCall),
    /// An owned event's call on a game-mode, logic or scene serializer.
    GameMode(crate::game_mode::Call),
}
impl HostRpc {
    /// Every object the notification names; the client must hold each one
    /// before the notification is sent. One exception: the STARTUP state
    /// Leave and the reset-volume leave of the world AI may name a
    /// participant the session has already deleted, as the official host's
    /// Leaves after a Restart's teleport do (`session`,
    /// `Host::leave_of_retired`); every other call keeps the rule.
    pub fn objects(self) -> Vec<u16> {
        match self {
            Self::Movie(v) => vec![v.endpoint.scene, v.participant],
            Self::Bank(v) => vec![v.endpoint.scene],
            Self::Launcher(v) => vec![v.scene],
            Self::Participant(v) => vec![v.endpoint.scene, v.participant],
            Self::Garage(v) => vec![v.endpoint.scene, v.participant],
            Self::Actor(v) => vec![v.endpoint.scene, v.participant, v.actor],
            Self::Vehicle(v) => vec![v.endpoint.scene, v.participant, v.vehicle],
            Self::GaragePresence(v)
            | Self::SpawnOccupied(v)
            | Self::LevelPoll(v)
            | Self::ModeNotification(v) => {
                vec![v.endpoint.scene]
            }
            Self::LiveryInvalidation(v) => vec![v.endpoint.scene],
            Self::SequenceStop(v) => vec![v.sequence],
            Self::Event(v) => vec![v.target.ghost],
            Self::WorldActivation(v) => {
                let mut ids = vec![v.endpoint.scene];
                ids.extend(v.participant);
                ids
            }
            Self::Query(v) => vec![v.entity],
            Self::GameMode(v) => v.objects(),
        }
    }
    pub fn scene(self) -> u16 {
        match self {
            Self::Movie(v) => v.endpoint.scene,
            Self::Bank(v) => v.endpoint.scene,
            Self::Launcher(v) => v.scene,
            Self::Participant(v) => v.endpoint.scene,
            Self::Garage(v) => v.endpoint.scene,
            Self::Actor(v) => v.endpoint.scene,
            Self::Vehicle(v) => v.endpoint.scene,
            Self::LiveryInvalidation(v) => v.endpoint.scene,
            Self::GaragePresence(v)
            | Self::SpawnOccupied(v)
            | Self::LevelPoll(v)
            | Self::ModeNotification(v) => v.endpoint.scene,
            Self::SequenceStop(v) => v.sequence,
            Self::Event(v) => v.target.ghost,
            Self::WorldActivation(v) => v.endpoint.scene,
            Self::Query(v) => v.entity,
            Self::GameMode(v) => v.target,
        }
    }
    pub fn encode(self) -> Result<BitWriter, Error> {
        match self {
            Self::Movie(v) => v.encode(),
            Self::Bank(v) => v.encode(),
            Self::Launcher(v) => v.encode(),
            Self::Participant(v) => v.encode(),
            Self::Garage(v) => v.encode(),
            Self::Actor(v) => v.encode(),
            Self::Vehicle(v) => v.encode(),
            Self::LiveryInvalidation(v) => v.encode(),
            Self::GaragePresence(v)
            | Self::SpawnOccupied(v)
            | Self::LevelPoll(v)
            | Self::ModeNotification(v) => v.encode(),
            Self::SequenceStop(v) => v.encode(),
            Self::Event(v) => v.encode().map_err(|_| Error::Shape),
            Self::WorldActivation(v) => v.encode(),
            Self::Query(v) => v.encode(),
            Self::GameMode(v) => v.encode().map_err(|e| match e {
                crate::game_mode::Error::Bound => Error::Bound,
                crate::game_mode::Error::Shape => Error::Shape,
            }),
        }
    }
}

#[cfg(test)]
mod tests;
