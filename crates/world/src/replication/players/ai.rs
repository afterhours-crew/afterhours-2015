// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! AI lifecycle in the world's shared object namespace. AI participants have
//! no Player or owned inventory entry. The host supplies actor configuration;
//! this layer does not infer delegation or movement policy from a mode number.
use super::*;

pub const MAX_AI: usize = 128;
mod goals;
use goals::Assign;
pub use goals::GoalChanges;

/// A cop's official goal lists around a pursuit (#409), each replacing the
/// last ([`Players::set_ai_police_goals`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PoliceGoals {
    /// ChaseTargetGoal and LookForLawbreakersGoal `{target, flag false}`:
    /// the cop of a pursuit's creation (outlaw-drag row 41422: 2380 serial
    /// 4 and 2382 serial 5 on target 401, the targetless 2260 deleted;
    /// E1026 row 23014; E1026 ep4 one frame after, row 30049) and every
    /// chasing cop at a re-spot (outlaw-drag 875.982 row 44151).
    Chase(u16),
    /// ChaseTargetGoal on a racer and LookForLawbreakersGoal `{0, true}`:
    /// the dispatch manager's soft chase of a roaming or event AI racer
    /// (E1026 row 22256: cop 1115 `Chase(t2100)` + `LFL(t0, t)` 0.114 s
    /// after its Cops selector 11 request, police-r7 dispatch trace).
    SoftChase(u16),
    /// SearchFindTargetGoal, SearchGotoGoal and LookForLawbreakersGoal
    /// `{target, flag false}`: every chasing cop at the cooldown
    /// (outlaw-drag rows 44062 and 49550, E1026 row 24064).
    Search(u16),
    /// WanderGoal `[false, false, true]` and LookForLawbreakersGoal `{0,
    /// true}`: a chasing cop after the pursuit (E1026 rows 24599 evaded and
    /// 30173 surrendered; MRO row 31563 after the bust, actor 1695).
    Resume,
    /// One ScriptedInputGoal `{selector 0, serial 1, throttle 0, steering
    /// 0, brake 0, handbrake 1.0, use_nos false}`: the busting cop at the
    /// bust (MRO 608.949 row 30927: ScriptedInputGoal 3093, allocation
    /// serial 12, actor 1695 `[3093]`, its chase pair 2925/2930 deleted).
    /// Officially the goal is deleted alone at 620.948 (row 31558, the
    /// actor `[]`) one frame before the wander pair (row 31563); here the
    /// [`Self::Resume`] list replaces it in one step (DIVERGENCE, one
    /// frame).
    Halted,
    /// The list the cop had when the pursuit took it, built again with new
    /// goals ([`PoliceBase`]): its route's TrafficGoal and
    /// LookForLawbreakersGoal `{0, true}`, the LookForLawbreakersGoal
    /// alone, or the wander pair. OBSERVED at the pursuit's outcome, 9 of 9
    /// cops still chasing then in mro-easy and E1026 (the Actor record has
    /// `flag_a` absent): route pair before and after, actors 6867
    /// (2970.082), 7068 (3008.882), 7288 (3049.781); the lone
    /// LookForLawbreakersGoal before and after, actors 1478 (2760.577),
    /// 1904 (554.949) and E1026 1229 (301.793, surrendered); the wander
    /// pair before and after, E1026 1221 (900.894); a tail (soft chase)
    /// before and the wander pair after, E1026 1119 (476.894) and 1733
    /// (582.695, surrendered). The receiver in the host is NOT TRACED
    /// (`specs/proposals/police-goal-lists-at-a-pursuits-outcome.md`).
    Restore,
}

/// What a cop does outside a pursuit, by the last list it was given there:
/// the list [`PoliceGoals::Restore`] builds again.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) enum PoliceBase {
    /// The wander pair ([`PoliceGoals::Resume`]); also a cop whose tail a
    /// pursuit ended ([`PoliceGoals::SoftChase`]; draft PUR-DSP-TAIL-009)
    /// and an AI that was given no police list.
    #[default]
    Wander,
    /// The LookForLawbreakersGoal alone
    /// ([`Players::start_ai_police_goal`]).
    Look,
    /// The patrol pair on this route ([`Players::start_ai_patrol_goals`]).
    Route(traffic::Initial),
}

/// Installed serializer ordinals, supplied by content preparation. They are
/// distinct from RPC selector numbers and allocated scene ghost IDs.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Managers {
    pub scene: u32,
    pub participants: usize,
    pub actors: usize,
    pub alive: State,
    /// Server-controlled streamed trigger-volume collection consumed by the
    /// client's AI reset tracker. Its membership is not retained in scene
    /// state; the host enters each spawned AI vehicle and leaves it at removal.
    pub reset_volumes: State,
}

/// Installed participant-state serializer, possibly in a different scene.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct State {
    pub scene: u32,
    pub serializer: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Bound {
    pub add: Option<crate::participants::Notification>,
    pub bind: Option<crate::actors::Binding>,
    pub enter: Option<crate::participants::Notification>,
    /// Reset-volume tracking for the bound vehicle; follows `enter` on wire.
    pub tracked: Option<crate::world_activation::Notification>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Request {
    /// Host-issued spawn identity; independent of ghost IDs and inventory IDs.
    pub key: u64,
    pub name: Vec<u8>,
    pub flags: [bool; 2],
    pub words: [u16; 2],
    pub mode: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ids {
    pub participant: u16,
    pub actor: u16,
    pub vehicle: u16,
}

#[derive(Clone, Debug)]
pub struct Spawned {
    pub ids: Ids,
    pub records: Vec<Record>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Removed {
    /// Leave the live state before publishing relation changes or deletion.
    pub leave: Vec<crate::participants::Notification>,
    /// Reset-volume leave for each tracked vehicle, sent after `leave`.
    pub untracked: Vec<crate::world_activation::Notification>,
    /// Detach relations before publishing the deletion list.
    pub records: Vec<Record>,
    pub deleted: Vec<u16>,
}

#[derive(Clone, Debug)]
pub(super) struct Instance {
    request: Request,
    creation: vehicle::EntityCreation,
    ids: Ids,
    goals: Vec<u16>,
    managers: Option<Managers>,
    /// The requested control-suppression flag has been cleared after the
    /// car's first accepted client report.
    released: bool,
    /// The persistent slot this car belongs to; removing the car then keeps
    /// the slot's participant and actor.
    slot: Option<u64>,
    /// The cop's list outside a pursuit ([`PoliceGoals::Restore`]).
    police_base: PoliceBase,
    /// The cop's list is a tail's ([`PoliceGoals::SoftChase`]).
    tailing: bool,
}

/// A persistent AI participant and actor whose car is created and removed
/// separately. Official roaming rivals keep their participant for the whole
/// time the racer is active while the host hands cars to and from the client
/// (E986): each car gets its own goal, reset-volume entry and control hold.
#[derive(Clone, Debug)]
pub(super) struct Slot {
    request: Request,
    participant: u16,
    actor: u16,
    managers: Managers,
    car: Option<u64>,
    /// The car and actor are gone (`retire_ai_vehicle`); only the participant
    /// remains until `remove_ai_slot`.
    departed: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SlotIds {
    pub participant: u16,
    pub actor: u16,
    /// Spawn key of the slot's current car.
    pub car: Option<u64>,
}

/// An owned AI participant, including persistent slots between car handoffs.
/// Membership and delegation policy belong to the population owner; neither
/// is inferred from the actor's mode or the presence of a car.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Participant {
    pub participant: u16,
    pub actor: u16,
    pub personality: u16,
    pub managers: Option<Managers>,
    /// Current car's spawn key and ghost. Absent while a slot has no car.
    pub car: Option<(u64, u16)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SlotCreated {
    pub ids: SlotIds,
    pub records: Vec<Record>,
    /// Participant add, actor binding and Alive enter; no reset tracking until
    /// the slot has a car.
    pub bound: Bound,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SlotAttached {
    pub ids: Ids,
    pub records: Vec<Record>,
    /// Reset-volume enter for the participant, sent after the car is bound.
    pub tracked: crate::world_activation::Notification,
}

fn validate_managers(managers: Managers) -> Result<(), Error> {
    let manager_fields = [managers.participants, managers.actors];
    if (managers.alive.scene == managers.scene
        && manager_fields.contains(&managers.alive.serializer))
        || (managers.reset_volumes.scene == managers.scene
            && manager_fields.contains(&managers.reset_volumes.serializer))
        || managers.reset_volumes == managers.alive
    {
        return Err(Error::Shape);
    }
    Ok(())
}

fn validate_request(request: &Request) -> Result<(), Error> {
    if request.key == 0 || request.name.is_empty() || request.name.contains(&0) || request.mode > 2
    {
        return Err(Error::Shape);
    }
    if request.name.len() > 64 {
        return Err(Error::Bound);
    }
    Ok(())
}

/// Take `participant` off location map `map`: the map's change record, or
/// None when the map did not list it.
fn unlist(next: &mut state::World, map: u16, participant: u16) -> Result<Option<Record>, Error> {
    let Some(state::Object {
        current: Update::ParticipantLocationMap(current),
        ..
    }) = next.get(map)
    else {
        return Err(Error::TypeMismatch);
    };
    let groups: Vec<_> = current
        .groups
        .iter()
        .flatten()
        .map(|g| super::super::location_map::Group {
            value: g.value,
            entries: g
                .entries
                .iter()
                .filter(|e| e.participant != participant)
                .cloned()
                .collect(),
        })
        .filter(|g| !g.entries.is_empty())
        .collect();
    if current.groups.as_ref() == Some(&groups) {
        return Ok(None);
    }
    next.change(
        map,
        Update::ParticipantLocationMap(super::super::location_map::Update {
            groups: Some(groups),
        }),
    )
}

impl Players {
    /// Shared budget for all host-owned AI populations in this world.
    pub fn ai_count(&self) -> usize {
        self.ai.len()
    }

    /// Persistent AI participants in this world, with or without a car.
    pub fn ai_slot_count(&self) -> usize {
        self.ai_slots.len()
    }

    pub fn ai_ids(&self, connection: u8, persona: u64, key: u64) -> Option<Ids> {
        self.ai.get(&(connection, persona, key)).map(|a| a.ids)
    }

    /// Snapshot the session's AI participants once each, in participant order.
    /// Attached slot cars do not create a second participant. Unbound instances
    /// remain explicitly unbound, rather than acquiring a guessed manager.
    pub fn ai_participants(&self, connection: u8, persona: u64) -> Result<Vec<Participant>, Error> {
        if self.account_runtime_index(connection, persona).is_none() {
            return Err(Error::UnknownObject);
        }
        let mut result = Vec::new();
        for (&(c, p, key), slot) in &self.ai_slots {
            // A departed racer keeps only its participant until the game
            // mode's deletion; it has no actor or role any more.
            if (c, p) != (connection, persona) || slot.departed {
                continue;
            }
            let car = slot
                .car
                .map(|car| {
                    let instance = self.ai.get(&(c, p, car)).ok_or(Error::UnknownObject)?;
                    if instance.slot != Some(key)
                        || instance.ids.participant != slot.participant
                        || instance.ids.actor != slot.actor
                        || instance.managers != Some(slot.managers)
                    {
                        return Err(Error::Shape);
                    }
                    Ok((car, instance.ids.vehicle))
                })
                .transpose()?;
            result.push(Participant {
                participant: slot.participant,
                actor: slot.actor,
                personality: slot.request.words[1],
                managers: Some(slot.managers),
                car,
            });
        }
        for (&(c, p, key), instance) in &self.ai {
            if (c, p) != (connection, persona) || instance.slot.is_some() {
                continue;
            }
            result.push(Participant {
                participant: instance.ids.participant,
                actor: instance.ids.actor,
                personality: instance.request.words[1],
                managers: instance.managers,
                car: Some((key, instance.ids.vehicle)),
            });
        }
        result.sort_by_key(|p| p.participant);
        Ok(result)
    }

    /// Allocate the participant, actor and car together. A failed car record or
    /// exhausted namespace consumes neither IDs nor the host's retry key.
    pub fn spawn_ai_vehicle(
        &mut self,
        connection: u8,
        persona: u64,
        request: Request,
        creation: vehicle::EntityCreation,
        content: &entity::creation::Content,
    ) -> Result<Option<Spawned>, Error> {
        if self.account_runtime_index(connection, persona).is_none() {
            return Err(Error::UnknownObject);
        }
        validate_request(&request)?;
        let key = (connection, persona, request.key);
        if let Some(old) = self.ai.get(&key) {
            return if old.request == request && old.creation == creation {
                Ok(None)
            } else {
                Err(Error::DuplicateObject)
            };
        }
        if self.ai.len() >= MAX_AI {
            return Err(Error::Bound);
        }
        let mut next = self.objects.clone();
        let identity = NamedIdentity {
            identity: Identity {
                persona: 0,
                bytes: Vec::new(),
            },
            name: request.name.clone(),
        };
        let participant = next.spawn(
            Initial::Participant(ParticipantInit {
                selector: 0,
                serial: 0,
                identity: identity.clone(),
                player: 0,
            }),
            Update::Participant(ParticipantUpdate {
                player: Some(0),
                entity: None,
                identity: Some(identity),
            }),
        )?;
        let actor = next.spawn(
            Initial::Actor(ActorInit {
                participant: participant.id,
                flag_a: request.flags[0],
                flag_b: request.flags[1],
                word_a: request.words[0],
                word_b: request.words[1],
            }),
            Update::Actor(ActorUpdate {
                flag_a: Some(request.flags[0]),
                flag_b: Some(request.flags[1]),
                word_pair: Some(request.words),
                word_c: Some(request.mode),
                ..ActorUpdate::default()
            }),
        )?;
        let vehicle = next.spawn_vehicle(creation.clone(), content)?;
        let attached = next
            .change(
                participant.id,
                Update::Participant(ParticipantUpdate {
                    entity: Some(vehicle.id),
                    ..ParticipantUpdate::default()
                }),
            )?
            .ok_or(Error::Shape)?;
        let ids = Ids {
            participant: participant.id,
            actor: actor.id,
            vehicle: vehicle.id,
        };
        self.objects = next;
        self.ai.insert(
            key,
            Instance {
                request,
                creation,
                ids,
                goals: Vec::new(),
                managers: None,
                released: false,
                slot: None,
                police_base: PoliceBase::default(),
                tailing: false,
            },
        );
        Ok(Some(Spawned {
            ids,
            records: vec![participant, actor, vehicle, attached],
        }))
    }

    /// Whether `participant` is one of this session's AI participants.
    pub fn owns_ai_participant(&self, connection: u8, persona: u64, participant: u16) -> bool {
        self.ai.iter().any(|(&(c, p, _), instance)| {
            c == connection && p == persona && instance.ids.participant == participant
        }) || self.ai_slots.iter().any(|(&(c, p, _), slot)| {
            c == connection && p == persona && slot.participant == participant
        })
    }

    /// Attach an explicitly owned logic entity to an AI participant's lifetime.
    /// Only registered children cascade; unrelated incoming references still
    /// reject retirement. Detaching a slot's car retains these children.
    pub fn bind_ai_entity(
        &mut self,
        connection: u8,
        persona: u64,
        participant: u16,
        entity: u16,
    ) -> Result<(), Error> {
        if !self.owns_ai_participant(connection, persona, participant) {
            return Err(Error::UnknownObject);
        }
        let Some(Initial::Entity { fields, .. }) = self.objects.get(entity).map(|o| &o.initial)
        else {
            return Err(Error::TypeMismatch);
        };
        if !matches!(fields.first(), Some(entity::Initial::Root { reference, .. }) if *reference == participant)
        {
            return Err(Error::Shape);
        }
        if let Some(owner) = self.ai_entities.get(&entity) {
            return if *owner == participant {
                Ok(())
            } else {
                Err(Error::Shape)
            };
        }
        if self.ai_entities.len() >= MAX_AI {
            return Err(Error::Bound);
        }
        self.ai_entities.insert(entity, participant);
        Ok(())
    }

    pub fn ai_slot(&self, connection: u8, persona: u64, key: u64) -> Option<SlotIds> {
        self.ai_slots
            .get(&(connection, persona, key))
            .map(|slot| SlotIds {
                participant: slot.participant,
                actor: slot.actor,
                car: slot.car,
            })
    }

    /// Create a persistent AI participant and actor without a car and bind
    /// them to the installed managers in one step. Retrying the same request
    /// is inert; a different request under the same key is rejected.
    pub fn create_ai_slot(
        &mut self,
        connection: u8,
        persona: u64,
        request: Request,
        managers: Managers,
    ) -> Result<Option<SlotCreated>, Error> {
        if self.account_runtime_index(connection, persona).is_none() {
            return Err(Error::UnknownObject);
        }
        validate_request(&request)?;
        validate_managers(managers)?;
        let key = (connection, persona, request.key);
        if let Some(old) = self.ai_slots.get(&key) {
            return if old.request == request && old.managers == managers {
                Ok(None)
            } else {
                Err(Error::DuplicateObject)
            };
        }
        if self.ai_slots.len() >= MAX_AI {
            return Err(Error::Bound);
        }
        let mut next = self.objects.clone();
        let identity = NamedIdentity {
            identity: Identity {
                persona: 0,
                bytes: Vec::new(),
            },
            name: request.name.clone(),
        };
        let participant = next.spawn(
            Initial::Participant(ParticipantInit {
                selector: 0,
                serial: 0,
                identity: identity.clone(),
                player: 0,
            }),
            Update::Participant(ParticipantUpdate {
                player: Some(0),
                entity: None,
                identity: Some(identity),
            }),
        )?;
        let actor = next.spawn(
            Initial::Actor(ActorInit {
                participant: participant.id,
                flag_a: request.flags[0],
                flag_b: request.flags[1],
                word_a: request.words[0],
                word_b: request.words[1],
            }),
            Update::Actor(ActorUpdate {
                flag_a: Some(request.flags[0]),
                flag_b: Some(request.flags[1]),
                word_pair: Some(request.words),
                word_c: Some(request.mode),
                ..ActorUpdate::default()
            }),
        )?;
        let mut bound = next.bind_ai_managers(managers, participant.id, actor.id)?;
        bound.enter = next.ai_state(managers.alive, participant.id, true)?;
        let ids = SlotIds {
            participant: participant.id,
            actor: actor.id,
            car: None,
        };
        self.objects = next;
        self.ai_slots.insert(
            key,
            Slot {
                request,
                participant: ids.participant,
                actor: ids.actor,
                managers,
                car: None,
                departed: false,
            },
        );
        Ok(Some(SlotCreated {
            ids,
            records: vec![participant, actor],
            bound,
        }))
    }

    /// Give a slot a new car under spawn key `car`. The car's participant is
    /// the slot's; it enters the reset-volume collection and its control stays
    /// held until the client's first report, like the official host (E986).
    pub fn attach_ai_slot_vehicle(
        &mut self,
        connection: u8,
        persona: u64,
        slot: u64,
        car: u64,
        creation: vehicle::EntityCreation,
        content: &entity::creation::Content,
    ) -> Result<SlotAttached, Error> {
        let owner = self
            .ai_slots
            .get(&(connection, persona, slot))
            .ok_or(Error::UnknownObject)?;
        if owner.departed {
            return Err(Error::Shape);
        }
        if owner.car.is_some() || car == 0 || self.ai.contains_key(&(connection, persona, car)) {
            return Err(Error::DuplicateObject);
        }
        if self.ai.len() >= MAX_AI {
            return Err(Error::Bound);
        }
        let mut next = self.objects.clone();
        let vehicle = next.spawn_vehicle(creation.clone(), content)?;
        let attached = next
            .change(
                owner.participant,
                Update::Participant(ParticipantUpdate {
                    entity: Some(vehicle.id),
                    ..ParticipantUpdate::default()
                }),
            )?
            .ok_or(Error::Shape)?;
        let tracked = next.ai_tracking(owner.managers.reset_volumes, owner.participant, true)?;
        let ids = Ids {
            participant: owner.participant,
            actor: owner.actor,
            vehicle: vehicle.id,
        };
        let request = Request {
            key: car,
            ..owner.request.clone()
        };
        let managers = owner.managers;
        self.objects = next;
        self.ai.insert(
            (connection, persona, car),
            Instance {
                request,
                creation,
                ids,
                goals: Vec::new(),
                managers: Some(managers),
                released: false,
                slot: Some(slot),
                police_base: PoliceBase::default(),
                tailing: false,
            },
        );
        if let Some(owner) = self.ai_slots.get_mut(&(connection, persona, slot)) {
            owner.car = Some(car);
        }
        Ok(SlotAttached {
            ids,
            records: vec![vehicle, attached],
            tracked,
        })
    }

    /// Retire a slot with its car, if any, as one transaction.
    pub fn remove_ai_slot(
        &mut self,
        connection: u8,
        persona: u64,
        slot: u64,
    ) -> Result<Removed, Error> {
        let Some(owner) = self.ai_slots.get(&(connection, persona, slot)).cloned() else {
            return Ok(Removed::default());
        };
        let car = owner.car.and_then(|key| {
            self.ai
                .get(&(connection, persona, key))
                .map(|i| (key, i.clone()))
        });
        let mut next = self.objects.clone();
        let result = if owner.departed {
            // Car, actor, live state and managers went with the departure.
            let mut result = Removed::default();
            for (&entity, &participant) in &self.ai_entities {
                if participant == owner.participant {
                    next.remove(entity)?;
                    result.deleted.push(entity);
                }
            }
            // A departed cop can still be on the police map.
            if let Some(map) = self.police_map(connection, persona) {
                result
                    .records
                    .extend(unlist(&mut next, map, owner.participant)?);
            }
            next.remove(owner.participant)?;
            result.deleted.push(owner.participant);
            result
        } else {
            self.retire(
                &mut next,
                connection,
                persona,
                Retired {
                    participant: owner.participant,
                    actor: owner.actor,
                    vehicle: car.as_ref().map(|(_, i)| i.ids.vehicle),
                    goals: car
                        .as_ref()
                        .map(|(_, i)| i.goals.clone())
                        .unwrap_or_default(),
                    alive: Some(owner.managers),
                    tracked: car.is_some().then_some(owner.managers),
                    keep_participant: false,
                },
            )?
        };
        self.objects = next;
        if let Some((key, _)) = car {
            self.ai.remove(&(connection, persona, key));
        }
        self.ai_slots.remove(&(connection, persona, slot));
        self.ai_entities
            .retain(|id, _| !result.deleted.contains(id));
        Ok(result)
    }

    /// A racer leaving a restarted event: its car (with goals) and actor go,
    /// it leaves the live state, the reset volumes, the managers and the
    /// session's map, and its participant stays until `remove_ai_slot`. The
    /// official host deletes a restart's rival actors in the choice frame and
    /// their participants with the game mode (E994 rows 7001 and 7030; E1023
    /// four restarts, the participants in the mode's frame).
    pub fn retire_ai_vehicle(
        &mut self,
        connection: u8,
        persona: u64,
        slot: u64,
    ) -> Result<Removed, Error> {
        let owner = self
            .ai_slots
            .get(&(connection, persona, slot))
            .cloned()
            .ok_or(Error::UnknownObject)?;
        if owner.departed {
            return Ok(Removed::default());
        }
        let car = owner.car.and_then(|key| {
            self.ai
                .get(&(connection, persona, key))
                .map(|i| (key, i.clone()))
        });
        let mut next = self.objects.clone();
        let result = self.retire(
            &mut next,
            connection,
            persona,
            Retired {
                participant: owner.participant,
                actor: owner.actor,
                vehicle: car.as_ref().map(|(_, i)| i.ids.vehicle),
                goals: car
                    .as_ref()
                    .map(|(_, i)| i.goals.clone())
                    .unwrap_or_default(),
                alive: Some(owner.managers),
                tracked: car.is_some().then_some(owner.managers),
                keep_participant: true,
            },
        )?;
        self.objects = next;
        if let Some((key, _)) = car {
            self.ai.remove(&(connection, persona, key));
        }
        if let Some(owner) = self.ai_slots.get_mut(&(connection, persona, slot)) {
            owner.car = None;
            owner.departed = true;
        }
        Ok(result)
    }

    /// A host spawn whose car and actor leave while its participant stays:
    /// the car (with its goals) and the actor are deleted, the participant
    /// leaves the live state, the reset volumes and the managers as a
    /// departed racer does ([`Self::retire_ai_vehicle`]), and it is kept as
    /// a departed slot under the same key until [`Self::remove_ai_slot`].
    /// The official host removes a cop this way while its escape mode still
    /// names it (outlaw-drag cop 4046: its LookForLawbreakersGoal, actor
    /// and vehicle deleted at rows 77792-77796, its participant with the
    /// mode at row 146013). A slot's car, a car with no managers and a key
    /// a slot already holds are refused.
    pub fn depart_ai_vehicle(
        &mut self,
        connection: u8,
        persona: u64,
        key: u64,
    ) -> Result<Removed, Error> {
        let instance = self
            .ai
            .get(&(connection, persona, key))
            .cloned()
            .ok_or(Error::UnknownObject)?;
        let Some(managers) = instance.managers else {
            return Err(Error::Shape);
        };
        if instance.slot.is_some() {
            return Err(Error::Shape);
        }
        if self.ai_slots.contains_key(&(connection, persona, key)) {
            return Err(Error::DuplicateObject);
        }
        if self.ai_slots.len() >= MAX_AI {
            return Err(Error::Bound);
        }
        let mut next = self.objects.clone();
        let result = self.retire(
            &mut next,
            connection,
            persona,
            Retired {
                participant: instance.ids.participant,
                actor: instance.ids.actor,
                vehicle: Some(instance.ids.vehicle),
                goals: instance.goals,
                alive: Some(managers),
                tracked: Some(managers),
                keep_participant: true,
            },
        )?;
        self.objects = next;
        self.ai.remove(&(connection, persona, key));
        self.ai_slots.insert(
            (connection, persona, key),
            Slot {
                request: instance.request,
                participant: instance.ids.participant,
                actor: instance.ids.actor,
                managers,
                car: None,
                departed: true,
            },
        );
        self.ai_entities
            .retain(|id, _| !result.deleted.contains(id));
        Ok(result)
    }

    /// Bind the AI participant and actor to their installed scene managers.
    /// Manager/Alive snapshots and their RPCs commit together; retry is inert.
    /// The first binding also enters the car's participant into the reset-volume
    /// collection, as the official host does once the car exists (E981).
    pub fn bind_ai_managers(
        &mut self,
        connection: u8,
        persona: u64,
        key: u64,
        managers: Managers,
    ) -> Result<Bound, Error> {
        validate_managers(managers)?;
        let instance = self
            .ai
            .get(&(connection, persona, key))
            .ok_or(Error::UnknownObject)?;
        if instance.managers.is_some_and(|old| old != managers) {
            return Err(Error::DuplicateObject);
        }
        let first = instance.managers.is_none();
        let mut next = self.objects.clone();
        let mut bound =
            next.bind_ai_managers(managers, instance.ids.participant, instance.ids.actor)?;
        bound.enter = next.ai_state(managers.alive, instance.ids.participant, true)?;
        if first {
            bound.tracked =
                Some(next.ai_tracking(managers.reset_volumes, instance.ids.participant, true)?);
        }
        self.objects = next;
        self.ai
            .get_mut(&(connection, persona, key))
            .ok_or(Error::UnknownObject)?
            .managers = Some(managers);
        Ok(bound)
    }

    /// Attach an installed TrafficGoal. The global goal serial is shared with
    /// scripted human goals and advances only after a successful assignment.
    pub fn start_ai_traffic_goal(
        &mut self,
        connection: u8,
        persona: u64,
        key: u64,
        mut initial: traffic::Initial,
    ) -> Result<(Record, Record), Error> {
        self.start_ai_goal(connection, persona, key, |serial| {
            initial.allocation_serial = serial;
            (Initial::TrafficGoal(initial), Update::TrafficGoal)
        })
    }

    /// Attach the native wandering goal to an owned AI actor. Its allocation
    /// counter is shared with all other goals; failed assignment is atomic.
    pub fn start_ai_wander_goal(
        &mut self,
        connection: u8,
        persona: u64,
        key: u64,
        flags: [bool; 3],
    ) -> Result<(Record, Record), Error> {
        self.start_ai_goal(connection, persona, key, |serial| {
            (
                Initial::WanderGoal(wander::Initial {
                    allocation_serial: serial,
                    flags,
                }),
                Update::WanderGoal,
            )
        })
    }

    /// Attach the police goal of a cop created with its car: one
    /// LookForLawbreakersGoal with no target and its flag set (official
    /// outlaw-drag 808.280 row 40637: cop 2257, Actor 2258, vehicle 2259 and
    /// LookForLawbreakersGoal 2260 `{target 0, flag true}` in one row, the
    /// actor naming `[2260]` in the bind row 40648).
    ///
    /// Both official shapes exist: cop 2257 has this goal only, while MRO
    /// cop 6866 (TT020 ep4, row 152657: TrafficGoal 6869 on bundle 68 plus LFL 6870,
    /// actor `[6869, 6870]`) and the outlaw-drag cop of row 39386
    /// (TrafficGoal 2076 plus LFL 2077) also have a patrol route. Which
    /// shape the host chooses, and whether a cop without a route goal drives
    /// at all, is untraced; the caller's choice of this shape is INFERRED.
    pub fn start_ai_police_goal(
        &mut self,
        connection: u8,
        persona: u64,
        key: u64,
    ) -> Result<(Record, Record), Error> {
        self.start_ai_goal(connection, persona, key, |serial| {
            (
                Initial::LookForLawbreakersGoal(
                    crate::replication::target_goal::LookForLawbreakers {
                        allocation_serial: serial,
                        target: 0,
                        flag: true,
                    },
                ),
                Update::LookForLawbreakersGoal,
            )
        })
        .inspect(|_| self.set_police_base(connection, persona, key, PoliceBase::Look))
    }

    /// Record the list a cop has outside a pursuit. Called only at a cop's
    /// first list (both callers refuse a cop that has goals), when it is
    /// not tailing.
    fn set_police_base(&mut self, connection: u8, persona: u64, key: u64, base: PoliceBase) {
        if let Some(instance) = self.ai.get_mut(&(connection, persona, key)) {
            instance.police_base = base;
        }
    }

    /// Attach a patrol cop's goals in one list: its route's TrafficGoal
    /// and a LookForLawbreakersGoal `{target 0, flag true}` (official
    /// outlaw-drag row 39386: TrafficGoal 2076 serial 44 and LFL 2077
    /// serial 45; MRO cop 6866, row 152657: TrafficGoal 6869 and LFL 6870,
    /// actor `[6869, 6870]`). The cop must have no goals yet; a failure
    /// changes nothing.
    pub fn start_ai_patrol_goals(
        &mut self,
        connection: u8,
        persona: u64,
        key: u64,
        route: traffic::Initial,
    ) -> Result<GoalChanges, Error> {
        let instance = self
            .ai
            .get(&(connection, persona, key))
            .ok_or(Error::UnknownObject)?;
        if !instance.goals.is_empty() {
            return Err(Error::DuplicateObject);
        }
        let changes = self.replace_ai_goals(
            connection,
            persona,
            key,
            Self::patrol_pair(route.clone()),
            None,
        )?;
        self.set_police_base(connection, persona, key, PoliceBase::Route(route));
        Ok(changes)
    }

    /// A route's TrafficGoal and a LookForLawbreakersGoal `{0, true}`.
    fn patrol_pair(route: traffic::Initial) -> Vec<(Initial, Update)> {
        vec![
            (Initial::TrafficGoal(route), Update::TrafficGoal),
            (
                Initial::LookForLawbreakersGoal(
                    crate::replication::target_goal::LookForLawbreakers {
                        allocation_serial: 0,
                        target: 0,
                        flag: true,
                    },
                ),
                Update::LookForLawbreakersGoal,
            ),
        ]
    }

    /// Replace a cop's goals with one of the official police goal lists
    /// ([`PoliceGoals`]), with consecutive allocation serials; the old goals
    /// are deleted. The actor names the new list in ONE record:
    /// `references_a` alone, and `flag_a` true only on a list the dispatch
    /// manager builds. OBSERVED (`r33/cops/copgoals-*.txt`, every list
    /// change of every chasing cop of mro-easy and E1026; review
    /// `r33/review-cops/copgoals-old-*.txt` for manu, e1285 and
    /// spike-circuit): `flag_a` is absent on the chase pair, the search
    /// triple, the halt and the outcome's list (actor 6867: 2940.979,
    /// 2950.080, 2970.082; 1695: 608.949); `Some(true)` on a tail's start
    /// (E1026 1119 432.693, 1219 422.993, 1733 556.296) and on the chase
    /// pair of a pursuit that takes a tailing cop (1119 447.294, 1219
    /// 462.793, 1733 580.496).
    ///
    /// The wander pair of a hold's end or of a bust's release is ONE record
    /// with `flag_a` true in 17 of 22 official samples (mro-easy 7068
    /// 3012.581, 1478 2764.276, 1105 2748.777; E1026 1221 904.594, 1229
    /// 302.794, 1219 469.792; manu 54, 42, 65 at 792.186, 673 at 806.387
    /// and 838.088, 472, 3510, 3517, 4578; e1285 2069, 6338) and SPLIT in
    /// 5: an empty list with `flag_a` true, then the wander pair with
    /// `flag_a` absent one row later (mro-easy 1695 620.948 / 621.047, the
    /// bust's release at the fine display's close; E1026 1733 583.598 /
    /// 583.696, a surrender's end row; manu 65 816.989 / 817.089; manu 4252
    /// 1156.291 / 1156.390; e1285 7821 4068.041 / 4068.137). What makes the
    /// host split it is NOT TRACED and not told apart by the samples; here
    /// every such pair is one record with `flag_a` true (DIVERGENCE on the
    /// 5 split samples, among them the bust's release, whose one official
    /// sample is split; `specs/proposals/police-goal-lists-at-a-pursuits-outcome.md`,
    /// Not built).
    ///
    /// TRACED: the dispatch's game-mode remove 0x144609e30 builds the
    /// wander pair at hold 0 (WanderGoal 0x143fbd610, LookForLawbreakersGoal
    /// 0x14463a9f0 `{+0x88 = 0, +0x90 = 1}`) and hands it to 0x143fcf300;
    /// what sets the Actor's first flag there is not traced.
    pub fn set_ai_police_goals(
        &mut self,
        connection: u8,
        persona: u64,
        key: u64,
        goals: PoliceGoals,
    ) -> Result<GoalChanges, Error> {
        use crate::replication::target_goal::{
            Chase, LookForLawbreakers, SearchFindTarget, SearchGoto,
        };
        let look = |target, flag| {
            (
                Initial::LookForLawbreakersGoal(LookForLawbreakers {
                    allocation_serial: 0,
                    target,
                    flag,
                }),
                Update::LookForLawbreakersGoal,
            )
        };
        let instance = self
            .ai
            .get(&(connection, persona, key))
            .ok_or(Error::UnknownObject)?;
        let (base, tailing) = (instance.police_base.clone(), instance.tailing);
        let wander = || {
            (
                Initial::WanderGoal(wander::Initial {
                    allocation_serial: 0,
                    flags: [false, false, true],
                }),
                Update::WanderGoal,
            )
        };
        // The dispatch manager's lists carry the Actor's first flag.
        let flag_a = match goals {
            PoliceGoals::Resume | PoliceGoals::SoftChase(_) => Some(true),
            PoliceGoals::Chase(_) if tailing => Some(true),
            _ => None,
        };
        let list = match goals {
            PoliceGoals::Restore => match base {
                PoliceBase::Route(route) => Self::patrol_pair(route),
                PoliceBase::Look => vec![look(0, true)],
                PoliceBase::Wander => vec![wander(), look(0, true)],
            },
            PoliceGoals::Chase(target) => vec![
                (
                    Initial::ChaseTargetGoal(Chase {
                        allocation_serial: 0,
                        target,
                    }),
                    Update::ChaseTargetGoal,
                ),
                look(target, false),
            ],
            PoliceGoals::SoftChase(target) => vec![
                (
                    Initial::ChaseTargetGoal(Chase {
                        allocation_serial: 0,
                        target,
                    }),
                    Update::ChaseTargetGoal,
                ),
                look(0, true),
            ],
            PoliceGoals::Search(target) => vec![
                (
                    Initial::SearchFindTargetGoal(SearchFindTarget {
                        allocation_serial: 0,
                        target,
                    }),
                    Update::SearchFindTargetGoal,
                ),
                (
                    Initial::SearchGotoGoal(SearchGoto {
                        allocation_serial: 0,
                    }),
                    Update::SearchGotoGoal,
                ),
                look(target, false),
            ],
            PoliceGoals::Resume => vec![wander(), look(0, true)],
            PoliceGoals::Halted => vec![(
                Initial::ScriptedInputGoal(crate::replication::scripted_input::Initial {
                    selector: 0,
                    serial: 1,
                    allocation_serial: 0,
                    throttle: 0,
                    steering: 0,
                    brake: 0,
                    handbrake: 1f32.to_bits(),
                    use_nos: false,
                }),
                Update::ScriptedInputGoal,
            )],
        };
        let changes =
            self.replace_goals(connection, persona, key, list, None, Assign::One(flag_a))?;
        if let Some(instance) = self.ai.get_mut(&(connection, persona, key)) {
            match goals {
                PoliceGoals::Resume => instance.police_base = PoliceBase::Wander,
                // A pursuit that takes a tailing cop ends the tail (draft
                // PUR-DSP-TAIL-009); its tail's end is the wander pair's
                // (PUR-DSP-TAIL-008).
                PoliceGoals::SoftChase(_) => instance.police_base = PoliceBase::Wander,
                _ => {}
            }
            instance.tailing = matches!(goals, PoliceGoals::SoftChase(_));
        }
        Ok(changes)
    }

    fn start_ai_goal(
        &mut self,
        connection: u8,
        persona: u64,
        key: u64,
        create: impl FnOnce(u8) -> (Initial, Update),
    ) -> Result<(Record, Record), Error> {
        let instance = self
            .ai
            .get(&(connection, persona, key))
            .ok_or(Error::UnknownObject)?;
        if !instance.goals.is_empty() {
            return Err(Error::DuplicateObject);
        }
        let allocation_serial = (self.goal_allocation_serial + 1) & 63;
        let (initial, update) = create(allocation_serial);
        let mut next = self.objects.clone();
        let goal = next.spawn(initial, update)?;
        let assigned = next
            .change(
                instance.ids.actor,
                Update::Actor(ActorUpdate {
                    references_a: Some(vec![goal.id]),
                    ..ActorUpdate::default()
                }),
            )?
            .ok_or(Error::Shape)?;
        self.objects = next;
        self.goal_allocation_serial = allocation_serial;
        self.ai
            .get_mut(&(connection, persona, key))
            .ok_or(Error::UnknownObject)?
            .goals = vec![goal.id];
        Ok((goal, assigned))
    }

    /// Retire one host spawn; repeated removal is inert. Manager snapshots release
    /// their references atomically with deletion, matching client death listeners.
    /// A slot's car is detached instead: the participant and actor stay, the
    /// car leaves the reset volumes and its control is held again (E986).
    pub fn remove_ai_vehicle(
        &mut self,
        connection: u8,
        persona: u64,
        key: u64,
    ) -> Result<Removed, Error> {
        let Some(instance) = self.ai.get(&(connection, persona, key)).cloned() else {
            return Ok(Removed::default());
        };
        let mut next = self.objects.clone();
        let result = if let Some(slot) = instance.slot {
            let result = self.detach(&mut next, &instance)?;
            if let Some(owner) = self.ai_slots.get_mut(&(connection, persona, slot)) {
                owner.car = None;
            }
            result
        } else {
            self.retire(
                &mut next,
                connection,
                persona,
                Retired {
                    participant: instance.ids.participant,
                    actor: instance.ids.actor,
                    vehicle: Some(instance.ids.vehicle),
                    goals: instance.goals,
                    alive: instance.managers,
                    tracked: instance.managers,
                    keep_participant: false,
                },
            )?
        };
        self.objects = next;
        self.ai.remove(&(connection, persona, key));
        self.ai_entities
            .retain(|id, _| !result.deleted.contains(id));
        Ok(result)
    }

    /// Remove a slot car, keeping its participant and actor.
    fn detach(&self, next: &mut state::World, instance: &Instance) -> Result<Removed, Error> {
        let mut result = Removed::default();
        result.records.extend(next.change(
            instance.ids.participant,
            Update::Participant(ParticipantUpdate {
                entity: Some(0),
                ..ParticipantUpdate::default()
            }),
        )?);
        if !instance.goals.is_empty() {
            result.records.extend(next.change(
                instance.ids.actor,
                Update::Actor(ActorUpdate {
                    references_a: Some(Vec::new()),
                    references_b: Some(Vec::new()),
                    ..ActorUpdate::default()
                }),
            )?);
            for &goal in &instance.goals {
                next.remove(goal)?;
                result.deleted.push(goal);
            }
        }
        next.remove(instance.ids.vehicle)?;
        result.deleted.push(instance.ids.vehicle);
        if instance.request.flags[1] && instance.released {
            result.records.extend(next.change(
                instance.ids.actor,
                Update::Actor(ActorUpdate {
                    flag_b: Some(true),
                    ..ActorUpdate::default()
                }),
            )?);
        }
        if let Some(managers) = instance.managers {
            result.untracked.push(next.ai_tracking(
                managers.reset_volumes,
                instance.ids.participant,
                false,
            )?);
        }
        Ok(result)
    }

    /// Delete a participant, its actor and optional car and goal, leaving the
    /// managers, reset volumes and the session's rival map in one transaction.
    fn retire(
        &self,
        next: &mut state::World,
        connection: u8,
        persona: u64,
        retired: Retired,
    ) -> Result<Removed, Error> {
        let mut result = Removed::default();
        // A kept participant keeps its bound logic entities.
        for (&entity, &participant) in &self.ai_entities {
            if participant == retired.participant && !retired.keep_participant {
                next.remove(entity)?;
                result.deleted.push(entity);
            }
        }
        if let Some(managers) = retired.alive {
            result
                .leave
                .extend(next.ai_state(managers.alive, retired.participant, false)?);
        }
        if let Some(managers) = retired.tracked {
            result.untracked.push(next.ai_tracking(
                managers.reset_volumes,
                retired.participant,
                false,
            )?);
        }
        if let Some(managers) = retired.alive {
            next.release_ai_managers(managers, retired.participant, retired.actor)?;
        }
        // A listed rival must leave the session's map before its participant
        // can be deleted; the map update precedes the deletion on wire.
        if let Some(&(map, _)) = self.rival_maps.get(&(connection, persona)) {
            result
                .records
                .extend(unlist(next, map, retired.participant)?);
        }
        // A listed cop stays on the police map while its participant does
        // (the map's own cadence takes it off) and leaves it only with the
        // participant's deletion, which the map's reference would refuse.
        if !retired.keep_participant
            && let Some(map) = self.police_map(connection, persona)
        {
            result
                .records
                .extend(unlist(next, map, retired.participant)?);
        }
        if retired.vehicle.is_some() {
            result.records.extend(next.change(
                retired.participant,
                Update::Participant(ParticipantUpdate {
                    entity: Some(0),
                    ..ParticipantUpdate::default()
                }),
            )?);
        }
        if !retired.goals.is_empty() {
            result.records.extend(next.change(
                retired.actor,
                Update::Actor(ActorUpdate {
                    references_a: Some(Vec::new()),
                    references_b: Some(Vec::new()),
                    ..ActorUpdate::default()
                }),
            )?);
            for goal in retired.goals {
                next.remove(goal)?;
                result.deleted.push(goal);
            }
        }
        for id in retired
            .vehicle
            .into_iter()
            .chain([retired.actor])
            .chain((!retired.keep_participant).then_some(retired.participant))
        {
            next.remove(id)?;
            result.deleted.push(id);
        }
        Ok(result)
    }

    /// Session cleanup is all-or-nothing even when a retained scene reference
    /// prevents one of this connection's AI participants from being retired.
    pub fn remove_ai_for_connection(&mut self, connection: u8) -> Result<Removed, Error> {
        let slots: Vec<_> = self
            .ai_slots
            .keys()
            .filter(|(c, _, _)| *c == connection)
            .copied()
            .collect();
        let mut next = self.clone();
        let mut result = Removed::default();
        let groups: Vec<_> = next
            .pacing_groups
            .iter()
            .filter(|(_, (c, _))| *c == connection)
            .map(|(&id, &owner)| (id, owner))
            .collect();
        if !groups.is_empty() {
            for &(group, (c, p)) in &groups {
                let human_goals: Vec<_> = next
                    .actors
                    .iter()
                    .filter_map(|(&participant, &actor)| {
                        if !next.owns_participant(c, p, participant) {
                            return None;
                        }
                        let Update::Actor(current) = &next.objects.get(actor)?.current else {
                            return None;
                        };
                        let [goal, pacing] = current.references_a.as_deref()? else {
                            return None;
                        };
                        (*pacing == group).then_some((participant, *goal))
                    })
                    .collect();
                for (participant, goal) in human_goals {
                    let released =
                        next.release_player_race_goals(c, p, participant, goal, group)?;
                    result.records.extend(released.records);
                    result.deleted.extend(released.deleted);
                }
            }
            let cars: Vec<_> = next
                .ai
                .keys()
                .filter(|(c, _, _)| *c == connection)
                .copied()
                .collect();
            for (c, p, k) in cars {
                let released = next.replace_ai_goals(c, p, k, vec![], None)?;
                result.records.extend(released.records);
                result.deleted.extend(released.deleted);
            }
            for (id, (c, p)) in groups {
                next.remove_ai_pacing_group(c, p, id)?;
                result.deleted.push(id);
            }
        }
        let mut merge = |removed: Removed| {
            result.leave.extend(removed.leave);
            result.untracked.extend(removed.untracked);
            result.records.extend(removed.records);
            result.deleted.extend(removed.deleted);
        };
        for (c, p, k) in slots {
            merge(next.remove_ai_slot(c, p, k)?);
        }
        let keys: Vec<_> = next
            .ai
            .keys()
            .filter(|(c, _, _)| *c == connection)
            .copied()
            .collect();
        for (c, p, k) in keys {
            merge(next.remove_ai_vehicle(c, p, k)?);
        }
        *self = next;
        Ok(result)
    }

    /// Clear the actor's control-suppression flag once the car's client has
    /// reported it. Official traffic and rival actors are created with
    /// `flag_b` set and cleared one tick after the first report (E981); the
    /// client sends zero control while it is set. Later reports are inert.
    pub fn release_ai_control(
        &mut self,
        connection: u8,
        persona: u64,
        key: u64,
    ) -> Result<Option<Record>, Error> {
        let instance = self
            .ai
            .get(&(connection, persona, key))
            .ok_or(Error::UnknownObject)?;
        if instance.released || !instance.request.flags[1] {
            return Ok(None);
        }
        let actor = instance.ids.actor;
        let record = self
            .objects
            .change(
                actor,
                Update::Actor(ActorUpdate {
                    flag_b: Some(false),
                    ..ActorUpdate::default()
                }),
            )?
            .ok_or(Error::Shape)?;
        self.ai
            .get_mut(&(connection, persona, key))
            .ok_or(Error::UnknownObject)?
            .released = true;
        Ok(Some(record))
    }
}

/// What [`Players::retire`] deletes and leaves.
struct Retired {
    participant: u16,
    actor: u16,
    vehicle: Option<u16>,
    goals: Vec<u16>,
    alive: Option<Managers>,
    tracked: Option<Managers>,
    /// Delete the car and actor only (`retire_ai_vehicle`).
    keep_participant: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use entity::creation::{Asset, Catalog, Content, Prefix};
    use nfs_protocol::world::rpc::Serial;

    fn world() -> Players {
        let mut world = Players::default();
        for (connection, persona) in [(1, 100), (2, 200)] {
            let player = world
                .create(
                    connection,
                    persona,
                    super::super::Request {
                        name: b"Local".to_vec(),
                        flag: false,
                        slot: 0,
                    },
                )
                .unwrap()
                .unwrap();
            world.join(connection, persona, player.id).unwrap();
        }
        world
    }
    fn request(key: u64) -> Request {
        Request {
            key,
            name: b"Constructed traffic".to_vec(),
            flags: [false; 2],
            words: [u16::MAX; 2],
            mode: 0,
        }
    }
    fn car() -> (vehicle::EntityCreation, Content) {
        let asset = Asset {
            bundle: 7,
            type_id: 100,
            local_index: 0,
        };
        let profile = vehicle::Profile::new(vec![vehicle::Kind::Root {
            property_owner: true,
        }])
        .unwrap();
        let content = Content::new(vec![Catalog::new(7, &[(100, 1)]).unwrap()], vec![])
            .unwrap()
            .with_vehicles(vec![(asset, profile)])
            .unwrap();
        let root = vehicle::root::State::new(Some(1)).unwrap();
        let initial = root
            .initial(
                [0.; 3],
                [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                [0.; 3],
                entity::Rpc {
                    selector: 0,
                    serial: Serial::new(1).unwrap(),
                },
            )
            .unwrap();
        (
            vehicle::EntityCreation {
                prefix: Prefix {
                    parent: None,
                    blueprint: 0,
                    sub_id: 0,
                    owner: None,
                    asset,
                },
                body: vehicle::Body {
                    creation: Some(vehicle::Creation {
                        setup: None,
                        connection_id: 0,
                        fields: vec![vehicle::Initial::Root(Box::new(initial))],
                    }),
                    updates: vec![Some(vehicle::Update::Root(Some(0)))],
                },
            },
            content,
        )
    }
    fn goal() -> traffic::Initial {
        traffic::Initial {
            asset: Asset {
                bundle: 1,
                type_id: 99,
                local_index: 0,
            },
            catalog: Catalog::new(1, &[(99, 1)]).unwrap(),
            allocation_serial: 63,
            asset_mode: 2,
        }
    }

    #[test]
    fn waypoint_completion_requires_delegation_and_keeps_the_sequence_in_control() {
        use crate::{bits::BitWriter, replication::goto_waypoint};
        let mut world = world();
        let (creation, content) = car();
        let ids = world
            .spawn_ai_vehicle(1, 100, request(1), creation, &content)
            .unwrap()
            .unwrap()
            .ids;
        let goals = || {
            vec![(
                Initial::GotoWaypointGoal(goto_waypoint::Initial {
                    selector: 3,
                    serial: 1,
                    allocation_serial: 0,
                    waypoint: 0,
                    word: 1,
                    points: vec![[0; 3]],
                    flags: [false; 2],
                    radius: 2f32.to_bits(),
                    progress_updates: false,
                }),
                Update::GotoWaypointGoal(goto_waypoint::Update::NoProgress),
            )]
        };
        let assigned = world.replace_ai_goals(1, 100, 1, goals(), None).unwrap();
        let request = |goal: u16| {
            let mut payload = BitWriter::new();
            payload.put(3, 9).put(0, 32).put(127, 7);
            let mut body = BitWriter::new();
            body.put(0, 32)
                .put(0, 32)
                .put(1, 8)
                .put(goal.into(), 13)
                .put(payload.bytes().len() as u64, 9)
                .put_span(payload.span());
            body
        };
        let body = request(assigned.goals[0]);
        let before = world.objects.snapshot();
        for delegation in [
            BTreeMap::new(),
            BTreeMap::from([(ids.vehicle, 2)]),
            BTreeMap::from([(ids.vehicle + 1, 1)]),
        ] {
            assert_eq!(
                world.receive_goal_completion(1, 100, body.span(), &delegation),
                Err(Error::UnknownObject)
            );
        }
        let delegated = BTreeMap::from([(ids.vehicle, 1)]);
        assert_eq!(
            world.receive_goal_completion(2, 200, body.span(), &delegated),
            Err(Error::UnknownObject)
        );
        let completed = world
            .receive_goal_completion(1, 100, body.span(), &delegated)
            .unwrap()
            .unwrap();
        assert_eq!(
            (completed.actor, completed.participant, completed.first),
            (ids.actor, ids.participant, true)
        );
        assert!(
            !world
                .receive_goal_completion(1, 100, body.span(), &delegated)
                .unwrap()
                .unwrap()
                .first
        );
        assert_eq!(world.objects.snapshot(), before);
        let replaced = world.replace_ai_goals(1, 100, 1, goals(), None).unwrap();
        assert!(
            !world
                .receive_goal_completion(1, 100, body.span(), &delegated)
                .unwrap()
                .unwrap()
                .first
        );
        assert!(
            world
                .receive_goal_completion(1, 100, request(replaced.goals[0]).span(), &delegated)
                .unwrap()
                .unwrap()
                .first
        );
    }

    #[test]
    fn race_commands_replace_atomically_and_share_pacing_until_last_release() {
        use crate::replication::{goto_waypoint, pacing, speed_limit};
        let mut world = world();
        let (creation, content) = car();
        let a = world
            .spawn_ai_vehicle(1, 100, request(1), creation.clone(), &content)
            .unwrap()
            .unwrap()
            .ids;
        let b = world
            .spawn_ai_vehicle(1, 100, request(2), creation.clone(), &content)
            .unwrap()
            .unwrap()
            .ids;
        let other = world
            .spawn_ai_vehicle(2, 200, request(1), creation, &content)
            .unwrap()
            .unwrap()
            .ids;
        let entry = |p| pacing::Entry {
            participant: p,
            value: 0.5f32.to_bits(),
        };
        let before = world.objects.snapshot();
        assert!(
            world
                .create_ai_pacing_group(
                    1,
                    100,
                    vec![entry(a.participant), entry(other.participant)]
                )
                .is_err()
        );
        assert_eq!(world.objects.snapshot(), before);
        let group = world
            .create_ai_pacing_group(1, 100, vec![entry(a.participant), entry(b.participant)])
            .unwrap()
            .id;
        let route = || {
            (
                Initial::GotoWaypointGoal(goto_waypoint::Initial {
                    selector: 0,
                    serial: 1,
                    allocation_serial: 0,
                    waypoint: 0,
                    word: 1,
                    points: vec![[0; 3], [10f32.to_bits(), 0, 0]],
                    flags: [false; 2],
                    radius: 150f32.to_bits(),
                    progress_updates: true,
                }),
                Update::GotoWaypointGoal(goto_waypoint::Update::Progress(Some([0, 0]))),
            )
        };
        let speed = || {
            (
                Initial::SpeedLimitGoal(speed_limit::Initial {
                    selector: 0,
                    serial: 1,
                    allocation_serial: 0,
                    limit: 25f32.to_bits(),
                }),
                Update::SpeedLimitGoal,
            )
        };
        let burnout = world
            .replace_ai_goals(
                1,
                100,
                1,
                vec![(
                    Initial::ScriptedInputGoal(crate::replication::scripted_input::Initial {
                        selector: 0,
                        serial: 1,
                        allocation_serial: 0,
                        throttle: 1f32.to_bits(),
                        steering: 0,
                        brake: 1f32.to_bits(),
                        handbrake: 0,
                        use_nos: false,
                    }),
                    Update::ScriptedInputGoal,
                )],
                None,
            )
            .unwrap();
        assert_eq!(burnout.goals.len(), 1);
        let intro = world
            .replace_ai_goals(1, 100, 1, vec![route(), speed()], None)
            .unwrap();
        assert_eq!(intro.goals.len(), 2);
        assert_eq!(intro.deleted, burnout.goals);
        assert!(world.objects.get(burnout.goals[0]).is_none());
        let before = world.objects.snapshot();
        let serial = world.goal_allocation_serial;
        let mut invalid = speed();
        if let Initial::SpeedLimitGoal(g) = &mut invalid.0 {
            g.limit = f32::NAN.to_bits();
        }
        assert!(
            world
                .replace_ai_goals(1, 100, 1, vec![route(), invalid], Some(group))
                .is_err()
        );
        assert_eq!(world.objects.snapshot(), before);
        assert_eq!(world.goal_allocation_serial, serial);
        assert!(
            world
                .replace_ai_goals(2, 200, 1, vec![route()], Some(group))
                .is_err()
        );
        assert_eq!(world.objects.snapshot(), before);
        let race = world
            .replace_ai_goals(1, 100, 1, vec![route()], Some(group))
            .unwrap();
        assert_eq!(race.deleted, intro.goals);
        assert!(
            race.deleted
                .iter()
                .all(|&id| world.objects.get(id).is_none())
        );
        world
            .replace_ai_goals(1, 100, 2, vec![route()], Some(group))
            .unwrap();
        let Update::Actor(actor) = &world.objects.get(a.actor).unwrap().current else {
            panic!()
        };
        assert_eq!(actor.references_a, Some(vec![race.goals[0], group]));
        assert!(world.remove_ai_pacing_group(1, 100, group).is_err());
        world.replace_ai_goals(1, 100, 1, vec![], None).unwrap();
        assert!(world.objects.get(group).is_some());
        assert!(world.remove_ai_pacing_group(1, 100, group).is_err());
        world.replace_ai_goals(1, 100, 2, vec![], None).unwrap();
        assert!(world.remove_ai_pacing_group(2, 200, group).is_err());
        assert!(world.remove_ai_pacing_group(1, 100, group).unwrap());
        assert!(!world.remove_ai_pacing_group(1, 100, group).unwrap());
        world
            .replace_ai_goals(1, 100, 1, vec![route(), speed()], None)
            .unwrap();
        let removed = world.remove_ai_vehicle(1, 100, 1).unwrap();
        assert_eq!(removed.deleted.len(), 5);
        assert!(world.objects.get(other.vehicle).is_some());
        assert!(world.objects.get(b.vehicle).is_some());
        assert!(
            world
                .remove_ai_vehicle(1, 100, 1)
                .unwrap()
                .deleted
                .is_empty()
        );
        let group = world
            .create_ai_pacing_group(1, 100, vec![entry(b.participant)])
            .unwrap()
            .id;
        world
            .replace_ai_goals(1, 100, 2, vec![route()], Some(group))
            .unwrap();
        let removed = world.remove_ai_for_connection(1).unwrap();
        assert!(removed.deleted.contains(&group));
        assert!(world.pacing_groups.is_empty());
        assert!(world.objects.get(other.vehicle).is_some());
    }

    fn world_with_traffic_and_rival_cars() -> Players {
        let mut world = world();
        let (car, content) = car();
        for (connection, persona) in [(1, 100), (2, 200)] {
            world
                .spawn_ai_vehicle(connection, persona, request(1), car.clone(), &content)
                .unwrap();
        }
        world
    }

    #[test]
    fn wandering_and_traffic_share_serials_and_keep_owned_lifecycles_isolated() {
        let mut world = world_with_traffic_and_rival_cars();
        let before = world.objects.snapshot();
        assert!(matches!(
            world.start_ai_wander_goal(2, 100, 1, [false, false, true]),
            Err(Error::UnknownObject)
        ));
        assert_eq!(world.objects.snapshot(), before);
        world.goal_allocation_serial = 62;
        let (traffic, _) = world.start_ai_traffic_goal(1, 100, 1, goal()).unwrap();
        assert!(
            matches!(traffic.initial, Some(Initial::TrafficGoal(v)) if v.allocation_serial == 63)
        );
        let (wander, assigned) = world
            .start_ai_wander_goal(2, 200, 1, [false, false, true])
            .unwrap();
        assert_eq!(
            wander.initial,
            Some(Initial::WanderGoal(wander::Initial {
                allocation_serial: 0,
                flags: [false, false, true],
            }))
        );
        assert!(
            matches!(assigned.update, Update::Actor(v) if v.references_a == Some(vec![wander.id]))
        );
        let before = world.objects.snapshot();
        assert!(matches!(
            world.start_ai_wander_goal(2, 200, 1, [true; 3]),
            Err(Error::DuplicateObject)
        ));
        assert_eq!(world.objects.snapshot(), before);
        assert_eq!(world.goal_allocation_serial, 0);
        assert!(
            world
                .remove_ai_for_connection(2)
                .unwrap()
                .deleted
                .contains(&wander.id)
        );
        assert!(world.objects.get(traffic.id).is_some());
        assert_eq!(
            world.remove_ai_for_connection(2).unwrap(),
            Removed::default()
        );
    }

    /// Official outlaw-drag row 40637: a cop created with its car carries one
    /// LookForLawbreakersGoal `{target 0, flag true}` at the next allocation
    /// serial, and its actor names it.
    #[test]
    fn a_police_goal_is_a_targetless_look_for_lawbreakers() {
        let mut world = world();
        let (car, content) = car();
        world
            .spawn_ai_vehicle(1, 100, request(1), car, &content)
            .unwrap()
            .unwrap();
        world.goal_allocation_serial = 11;
        let (goal, assigned) = world.start_ai_police_goal(1, 100, 1).unwrap();
        assert!(matches!(
            goal.initial,
            Some(Initial::LookForLawbreakersGoal(
                crate::replication::target_goal::LookForLawbreakers {
                    allocation_serial: 12,
                    target: 0,
                    flag: true
                }
            ))
        ));
        assert!(matches!(&assigned.update,
            Update::Actor(a) if a.references_a.as_deref() == Some(&[goal.id][..])));
        assert_eq!(
            world.start_ai_police_goal(1, 100, 1),
            Err(Error::DuplicateObject)
        );
    }

    /// A cop's official goal lists (#409, outlaw-drag): patrol TrafficGoal +
    /// LookForLawbreakers with consecutive serials (row 39386: 2076 serial
    /// 44, 2077 serial 45), the chase pair at the pursuit (row 41422) and the
    /// search triple at the cooldown (row 44062), each replacing the last.
    #[test]
    fn police_goal_lists_replace_each_other_with_consecutive_serials() {
        use crate::replication::target_goal::{
            Chase, LookForLawbreakers, SearchFindTarget, SearchGoto,
        };
        let mut world = world();
        let (car, content) = car();
        let spawned = world
            .spawn_ai_vehicle(1, 100, request(1), car, &content)
            .unwrap()
            .unwrap();
        let racer = spawned.ids.participant;
        world.goal_allocation_serial = 43;
        let lfl = |target, flag| {
            (
                Initial::LookForLawbreakersGoal(LookForLawbreakers {
                    allocation_serial: 0,
                    target,
                    flag,
                }),
                Update::LookForLawbreakersGoal,
            )
        };
        let patrol = world
            .replace_ai_goals(
                1,
                100,
                1,
                vec![
                    (Initial::TrafficGoal(goal()), Update::TrafficGoal),
                    lfl(0, true),
                ],
                None,
            )
            .unwrap();
        let serials: Vec<_> = patrol
            .records
            .iter()
            .filter_map(|r| match &r.initial {
                Some(Initial::TrafficGoal(g)) => Some(g.allocation_serial),
                Some(Initial::LookForLawbreakersGoal(g)) => Some(g.allocation_serial),
                _ => None,
            })
            .collect();
        assert_eq!(serials, [44, 45]);
        assert!(matches!(&patrol.records.last().unwrap().update,
            Update::Actor(a) if a.references_a.as_deref() == Some(&patrol.goals[..])));
        let chase = world
            .replace_ai_goals(
                1,
                100,
                1,
                vec![
                    (
                        Initial::ChaseTargetGoal(Chase {
                            allocation_serial: 0,
                            target: racer,
                        }),
                        Update::ChaseTargetGoal,
                    ),
                    lfl(racer, false),
                ],
                None,
            )
            .unwrap();
        assert_eq!(chase.deleted, patrol.goals);
        assert_eq!(chase.goals.len(), 2);
        let search = world
            .replace_ai_goals(
                1,
                100,
                1,
                vec![
                    (
                        Initial::SearchFindTargetGoal(SearchFindTarget {
                            allocation_serial: 0,
                            target: racer,
                        }),
                        Update::SearchFindTargetGoal,
                    ),
                    (
                        Initial::SearchGotoGoal(SearchGoto {
                            allocation_serial: 0,
                        }),
                        Update::SearchGotoGoal,
                    ),
                    lfl(racer, false),
                ],
                None,
            )
            .unwrap();
        assert_eq!(search.deleted, chase.goals);
        assert_eq!(world.goal_allocation_serial, 50);
        let released = world.replace_ai_goals(1, 100, 1, vec![], None).unwrap();
        assert_eq!(released.deleted, search.goals);
        assert!(search.goals.iter().all(|g| world.objects.get(*g).is_none()));
    }

    /// The pursuit goal lists (E1026 ep3 rows 23014, 24064 and 24599): the
    /// cop's targetless LFL gives way to the chase pair at the creation
    /// (serials 5 and 6 after 4), the search triple at the cooldown and the
    /// wander `[false, false, true]` plus targetless LFL after the pursuit;
    /// each list deletes the last and the actor names the new one.
    // Spec: PUR-BST-OUT-005 (partly: asserts what the halted order is (handbrake 1.0, the rest 0, the earlier orders deleted) when it is asked for; not that a bust asks for it.)
    // Spec: PUR-BST-SEQ-004 (partly: asserts the patrol orders that replace the handbrake order when asked for; not when the host asks.)
    #[test]
    fn a_cop_takes_the_official_pursuit_goal_lists_in_turn() {
        use crate::replication::target_goal::{Chase, LookForLawbreakers, SearchFindTarget};
        let mut world = world();
        let (car, content) = car();
        let spawned = world
            .spawn_ai_vehicle(1, 100, request(1), car, &content)
            .unwrap()
            .unwrap();
        world.goal_allocation_serial = 3;
        let (patrol, _) = world.start_ai_police_goal(1, 100, 1).unwrap();
        let racer = spawned.ids.participant;
        let initial = |c: &GoalChanges| {
            c.records
                .iter()
                .filter_map(|r| r.initial.clone())
                .collect::<Vec<_>>()
        };
        let named = |c: &GoalChanges| {
            matches!(&c.records.last().unwrap().update,
                Update::Actor(a) if a.references_a.as_deref() == Some(&c.goals[..]))
        };
        let chase = world
            .set_ai_police_goals(1, 100, 1, PoliceGoals::Chase(racer))
            .unwrap();
        assert_eq!(chase.deleted, [patrol.id]);
        assert_eq!(
            initial(&chase),
            [
                Initial::ChaseTargetGoal(Chase {
                    allocation_serial: 5,
                    target: racer
                }),
                Initial::LookForLawbreakersGoal(LookForLawbreakers {
                    allocation_serial: 6,
                    target: racer,
                    flag: false
                }),
            ]
        );
        assert!(named(&chase));
        let search = world
            .set_ai_police_goals(1, 100, 1, PoliceGoals::Search(racer))
            .unwrap();
        assert_eq!(search.deleted, chase.goals);
        assert_eq!(search.goals.len(), 3);
        assert!(matches!(
            initial(&search)[0],
            Initial::SearchFindTargetGoal(SearchFindTarget { target, .. }) if target == racer
        ));
        let resumed = world
            .set_ai_police_goals(1, 100, 1, PoliceGoals::Resume)
            .unwrap();
        assert_eq!(resumed.deleted, search.goals);
        assert_eq!(
            initial(&resumed),
            [
                Initial::WanderGoal(wander::Initial {
                    allocation_serial: 10,
                    flags: [false, false, true]
                }),
                Initial::LookForLawbreakersGoal(LookForLawbreakers {
                    allocation_serial: 11,
                    target: 0,
                    flag: true
                }),
            ]
        );
        assert!(named(&resumed));
        // The bust: MRO row 30927, ScriptedInputGoal 3093 with the
        // handbrake at 1.0 and nothing else, the actor naming it alone.
        let halted = world
            .set_ai_police_goals(1, 100, 1, PoliceGoals::Halted)
            .unwrap();
        assert_eq!(halted.deleted, resumed.goals);
        assert_eq!(
            initial(&halted),
            [Initial::ScriptedInputGoal(
                crate::replication::scripted_input::Initial {
                    selector: 0,
                    serial: 1,
                    allocation_serial: 12,
                    throttle: 0,
                    steering: 0,
                    brake: 0,
                    handbrake: 1065353216,
                    use_nos: false,
                }
            )]
        );
        assert!(named(&halted));
        let after = world
            .set_ai_police_goals(1, 100, 1, PoliceGoals::Resume)
            .unwrap();
        assert_eq!(after.deleted, halted.goals);
        // The dispatch soft chase: E1026 row 22256, `Chase(t2100)` and
        // `LFL(t0, t)`.
        let soft = world
            .set_ai_police_goals(1, 100, 1, PoliceGoals::SoftChase(racer))
            .unwrap();
        assert_eq!(soft.deleted, after.goals);
        assert_eq!(
            initial(&soft),
            [
                Initial::ChaseTargetGoal(Chase {
                    allocation_serial: 15,
                    target: racer
                }),
                Initial::LookForLawbreakersGoal(LookForLawbreakers {
                    allocation_serial: 16,
                    target: 0,
                    flag: true
                }),
            ]
        );
        assert!(named(&soft));
    }

    /// A police list change is ONE Actor record: the list, `flag_a` true
    /// only on the dispatch's lists, no emptying record and no
    /// `references_b` (OBSERVED mro-easy and E1026: actor 6867 chase
    /// 2940.979, search 2950.080 and outcome 2970.082 with `flag_a` absent;
    /// 7068's wander pair 3012.581, E1026 1119's tail 432.693 and its chase
    /// out of the tail 447.294 with `flag_a` true). The hold's-end wander
    /// pair is one record in 17 of 22 official samples; the 5 split ones
    /// (an empty list, then the pair one row later: mro-easy 1695 620.948,
    /// E1026 1733 583.598, manu 65 816.989, manu 4252 1156.291, e1285 7821
    /// 4068.041) are an open difference ([`Players::set_ai_police_goals`]).
    /// `Restore` builds the list the cop had outside the
    /// pursuit: the lone LookForLawbreakersGoal (mro-easy 1478 2760.577),
    /// the wander pair after a hold's end or a tail (E1026 1221 900.894,
    /// 1119 476.894).
    // Proposal: specs/proposals/police-goal-lists-at-a-pursuits-outcome.md (no scenario states this yet)
    #[test]
    fn a_police_list_change_is_one_actor_record() {
        use crate::replication::target_goal::LookForLawbreakers;
        let mut world = world();
        let (car, content) = car();
        let spawned = world
            .spawn_ai_vehicle(1, 100, request(1), car, &content)
            .unwrap()
            .unwrap();
        world.start_ai_police_goal(1, 100, 1).unwrap();
        let racer = spawned.ids.participant;
        let actor = spawned.ids.actor;
        let set = |world: &mut Players, goals| {
            let changes = world.set_ai_police_goals(1, 100, 1, goals).unwrap();
            let records: Vec<_> = changes
                .records
                .iter()
                .filter(|r| r.id == actor)
                .map(|r| r.update.clone())
                .collect();
            let [Update::Actor(update)] = records.as_slice() else {
                panic!("{goals:?}: one Actor record, found {records:?}");
            };
            assert_eq!(update.references_a.as_deref(), Some(&changes.goals[..]));
            assert_eq!(update.references_b, None, "{goals:?}");
            let kinds: Vec<Initial> = changes
                .records
                .iter()
                .filter_map(|r| r.initial.clone())
                .collect();
            (update.flag_a, kinds)
        };
        let lone = |kinds: &[Initial]| {
            matches!(
                kinds,
                [Initial::LookForLawbreakersGoal(LookForLawbreakers {
                    target: 0,
                    flag: true,
                    ..
                })]
            )
        };
        let wander = |kinds: &[Initial]| {
            matches!(
                kinds,
                [
                    Initial::WanderGoal(_),
                    Initial::LookForLawbreakersGoal(LookForLawbreakers {
                        target: 0,
                        flag: true,
                        ..
                    })
                ]
            )
        };
        // A cop created with the lone goal: chase, search, its own list.
        assert_eq!(set(&mut world, PoliceGoals::Chase(racer)).0, None);
        assert_eq!(set(&mut world, PoliceGoals::Search(racer)).0, None);
        let (flag, kinds) = set(&mut world, PoliceGoals::Restore);
        assert!(flag.is_none() && lone(&kinds), "{flag:?} {kinds:?}");
        // The hold's end: the dispatch's wander pair, `flag_a` true.
        let (flag, kinds) = set(&mut world, PoliceGoals::Resume);
        assert!(flag == Some(true) && wander(&kinds), "{flag:?} {kinds:?}");
        // From then on the wander pair is the cop's own list.
        assert_eq!(set(&mut world, PoliceGoals::Chase(racer)).0, None);
        assert_eq!(set(&mut world, PoliceGoals::Halted).0, None);
        let (flag, kinds) = set(&mut world, PoliceGoals::Restore);
        assert!(flag.is_none() && wander(&kinds), "{flag:?} {kinds:?}");
        // Out of a pursuit that took it wandering, the next chase is the
        // pursuit's again.
        assert_eq!(set(&mut world, PoliceGoals::Chase(racer)).0, None);
        // A second cop, created with the lone goal and tailing: the tail is
        // the dispatch's; so is the chase that takes the cop out of it, and
        // the cop's own list is the wander pair after it (not the lone goal
        // of its creation).
        let (car, content) = self::car();
        let second = world
            .spawn_ai_vehicle(1, 100, request(2), car, &content)
            .unwrap()
            .unwrap();
        world.start_ai_police_goal(1, 100, 2).unwrap();
        let actor = second.ids.actor;
        let set = |world: &mut Players, goals| {
            let changes = world.set_ai_police_goals(1, 100, 2, goals).unwrap();
            let records: Vec<_> = changes
                .records
                .iter()
                .filter(|r| r.id == actor)
                .map(|r| r.update.clone())
                .collect();
            let [Update::Actor(update)] = records.as_slice() else {
                panic!("{goals:?}: one Actor record, found {records:?}");
            };
            let kinds: Vec<Initial> = changes
                .records
                .iter()
                .filter_map(|r| r.initial.clone())
                .collect();
            (update.flag_a, kinds)
        };
        assert_eq!(set(&mut world, PoliceGoals::SoftChase(racer)).0, Some(true));
        assert_eq!(set(&mut world, PoliceGoals::Chase(racer)).0, Some(true));
        assert_eq!(set(&mut world, PoliceGoals::Search(racer)).0, None);
        // The re-spot's chase pair is the pursuit's own: no flag.
        assert_eq!(set(&mut world, PoliceGoals::Chase(racer)).0, None);
        let (flag, kinds) = set(&mut world, PoliceGoals::Restore);
        assert!(flag.is_none() && wander(&kinds), "{flag:?} {kinds:?}");
    }

    #[test]
    fn suppressed_control_is_released_once_per_spawn_and_isolated() {
        let mut world = world();
        let (car, content) = car();
        let held = Request {
            flags: [true, true],
            ..request(1)
        };
        let a = world
            .spawn_ai_vehicle(1, 100, held.clone(), car.clone(), &content)
            .unwrap()
            .unwrap();
        let Some(Initial::Actor(init)) = &a.records[1].initial else {
            panic!()
        };
        assert!(init.flag_a && init.flag_b);
        world
            .spawn_ai_vehicle(2, 200, held, car.clone(), &content)
            .unwrap();
        world
            .spawn_ai_vehicle(1, 100, request(2), car, &content)
            .unwrap();
        // Unknown spawn keys and other sessions are rejected without changes.
        let before = world.objects.snapshot();
        assert_eq!(
            world.release_ai_control(1, 200, 1),
            Err(Error::UnknownObject)
        );
        assert_eq!(world.objects.snapshot(), before);
        let record = world.release_ai_control(1, 100, 1).unwrap().unwrap();
        assert_eq!(record.id, a.ids.actor);
        assert!(matches!(
            record.update,
            Update::Actor(ActorUpdate {
                flag_b: Some(false),
                flag_a: None,
                references_a: None,
                ..
            })
        ));
        record.encode().unwrap();
        assert!(matches!(
            world.objects.get(a.ids.actor).unwrap().current,
            Update::Actor(ActorUpdate {
                flag_b: Some(false),
                ..
            })
        ));
        // Repeated reports and actors created unsuppressed stay inert.
        assert_eq!(world.release_ai_control(1, 100, 1), Ok(None));
        assert_eq!(world.release_ai_control(1, 100, 2), Ok(None));
        // The other session's identical spawn is still held.
        let other = world.ai_ids(2, 200, 1).unwrap();
        assert!(matches!(
            world.objects.get(other.actor).unwrap().current,
            Update::Actor(ActorUpdate {
                flag_b: Some(true),
                ..
            })
        ));
        world.remove_ai_vehicle(1, 100, 1).unwrap();
        assert_eq!(
            world.release_ai_control(1, 100, 1),
            Err(Error::UnknownObject)
        );
    }

    #[test]
    fn failed_wandering_actor_assignment_consumes_neither_id_nor_serial() {
        let mut world = world();
        let (car, content) = car();
        let actor = world
            .spawn_ai_vehicle(1, 100, request(1), car, &content)
            .unwrap()
            .unwrap()
            .ids
            .actor;
        // Inject a stale actor reference to exercise failure after goal encoding.
        world.objects.remove(actor).unwrap();
        let before = world.objects.snapshot();
        assert!(matches!(
            world.start_ai_wander_goal(1, 100, 1, [false, false, true]),
            Err(Error::UnknownObject)
        ));
        assert_eq!(world.objects.snapshot(), before);
        assert_eq!(world.goal_allocation_serial, 0);
        assert!(world.ai[&(1, 100, 1)].goals.is_empty());
    }
    #[test]
    fn ai_uses_null_player_identity_and_cannot_be_used_as_owned_inventory() {
        let mut world = world();
        let (car, content) = car();
        let spawned = world
            .spawn_ai_vehicle(1, 100, request(1), car.clone(), &content)
            .unwrap()
            .unwrap();
        let ids = spawned.ids;
        let Some(Initial::Participant(p)) = &spawned.records[0].initial else {
            panic!()
        };
        assert_eq!(p.player, 0);
        assert_eq!(p.identity.identity.persona, 0);
        assert!(p.identity.identity.bytes.is_empty());
        assert!(!world.owns_participant(1, 100, ids.participant));
        assert!(world.owned_vehicle(1, 100, ids.participant, 1).is_none());
        assert!(world.player_vehicle_item(1, 100, 1, ids.vehicle).is_none());
        assert!(world.create_actor(1, 100, ids.participant).is_err());
        assert!(
            world
                .spawn_ai_vehicle(1, 100, request(1), car.clone(), &content)
                .unwrap()
                .is_none()
        );
        let b = world
            .spawn_ai_vehicle(2, 200, request(1), car, &content)
            .unwrap()
            .unwrap();
        assert_ne!(ids, b.ids);
        assert_eq!(
            world.remove_ai_vehicle(2, 100, 1).unwrap(),
            Removed::default()
        );
        assert!(
            matches!(world.objects.get(ids.participant).unwrap().current,
            Update::Participant(ParticipantUpdate{entity:Some(id),..}) if id==ids.vehicle)
        );
    }
    #[test]
    fn invalid_late_creation_and_duplicate_retry_leave_namespace_unchanged() {
        let mut world = world();
        let (car, content) = car();
        let before = world.objects.snapshot();
        let mut invalid = car.clone();
        invalid.prefix.owner = Some(8191);
        assert!(
            world
                .spawn_ai_vehicle(1, 100, request(1), invalid, &content)
                .is_err()
        );
        assert_eq!(world.objects.snapshot(), before);
        assert!(world.ai_ids(1, 100, 1).is_none());
        assert!(
            world
                .spawn_ai_vehicle(1, 200, request(1), car.clone(), &content)
                .is_err()
        );
        let first = world
            .spawn_ai_vehicle(1, 100, request(1), car.clone(), &content)
            .unwrap()
            .unwrap();
        assert_eq!(first.ids.participant, 5);
        let mut changed = request(1);
        changed.name = b"Other".to_vec();
        let before = world.objects.snapshot();
        assert!(
            world
                .spawn_ai_vehicle(1, 100, changed, car, &content)
                .is_err()
        );
        assert_eq!(world.objects.snapshot(), before);
    }
    #[test]
    fn goal_assignment_and_connection_cleanup_are_isolated_and_repeat_safe() {
        let mut world = world();
        let (car, content) = car();
        let a = world
            .spawn_ai_vehicle(1, 100, request(1), car.clone(), &content)
            .unwrap()
            .unwrap()
            .ids;
        let b = world
            .spawn_ai_vehicle(2, 200, request(1), car.clone(), &content)
            .unwrap()
            .unwrap()
            .ids;
        let mut invalid = goal();
        invalid.asset.local_index = 4;
        let before = world.objects.snapshot();
        assert!(world.start_ai_traffic_goal(1, 100, 1, invalid).is_err());
        assert_eq!(world.objects.snapshot(), before);
        assert_eq!(world.goal_allocation_serial, 0);
        let (goal, assigned) = world.start_ai_traffic_goal(1, 100, 1, goal()).unwrap();
        assert_eq!(world.goal_allocation_serial, 1);
        assert_eq!(assigned.id, a.actor);
        let independent = world.clone();
        let removed = world.remove_ai_for_connection(1).unwrap();
        assert_eq!(
            removed.deleted,
            vec![goal.id, a.vehicle, a.actor, a.participant]
        );
        assert_eq!(removed.records.len(), 2);
        assert!(removed.deleted.iter().all(|id| world.objects.retired(*id)));
        assert!(world.objects.get(b.vehicle).is_some());
        assert!(independent.objects.get(a.vehicle).is_some());
        assert_eq!(
            world.remove_ai_for_connection(1).unwrap(),
            Removed::default()
        );
        let replacement = world
            .spawn_ai_vehicle(1, 100, request(2), car, &content)
            .unwrap()
            .unwrap()
            .ids;
        assert!(replacement.participant > goal.id);
    }
    #[test]
    fn population_bound_does_not_consume_a_retry_key_or_ghost_id() {
        let mut world = world();
        let (car, content) = car();
        for i in 1..=MAX_AI as u64 {
            world
                .spawn_ai_vehicle(1, 100, request(i), car.clone(), &content)
                .unwrap();
        }
        let before = world.objects.snapshot();
        assert!(matches!(
            world.spawn_ai_vehicle(1, 100, request(999), car.clone(), &content),
            Err(Error::Bound)
        ));
        assert_eq!(world.objects.snapshot(), before);
        world.remove_ai_vehicle(1, 100, 1).unwrap();
        assert!(
            world
                .spawn_ai_vehicle(1, 100, request(999), car, &content)
                .unwrap()
                .is_some()
        );
    }

    fn managers(world: &mut Players) -> (Managers, u16) {
        let key = 912;
        let profile = sublevel::Profile::new(
            false,
            &[
                sublevel::Kind::Noop,
                sublevel::Kind::RpcPairs,
                sublevel::Kind::RpcReferences,
                sublevel::Kind::RpcReferences,
                sublevel::Kind::Rpc,
            ],
        )
        .unwrap();
        let content = sublevel::Content::new(vec![(key, profile.clone())]).unwrap();
        let creation = sublevel::ordinary::creation(
            1,
            key,
            None,
            Serial::new(7).unwrap(),
            &sublevel::ordinary::unpopulated(&profile).unwrap(),
            &content,
        )
        .unwrap();
        let scene = world.create_scenes(&[1], vec![creation], &content).unwrap()[0].id;
        (
            Managers {
                alive: State {
                    scene: key,
                    serializer: 3,
                },
                reset_volumes: State {
                    scene: key,
                    serializer: 4,
                },
                scene: key,
                participants: 2,
                actors: 1,
            },
            scene,
        )
    }

    #[test]
    fn manager_registration_is_atomic_retained_and_owned_and_death_releases_both_lists() {
        let mut world = world();
        let (managers, scene) = managers(&mut world);
        let (car, content) = car();
        let a = world
            .spawn_ai_vehicle(1, 100, request(1), car.clone(), &content)
            .unwrap()
            .unwrap()
            .ids;
        let b = world
            .spawn_ai_vehicle(2, 200, request(1), car, &content)
            .unwrap()
            .unwrap()
            .ids;
        let before = world.objects.snapshot();
        assert_eq!(
            world.bind_ai_managers(2, 100, 1, managers),
            Err(Error::UnknownObject)
        );
        // Fail after adding the participant to a pending copy, at the actor field.
        assert_eq!(
            world.bind_ai_managers(
                1,
                100,
                1,
                Managers {
                    actors: 0,
                    ..managers
                }
            ),
            Err(Error::TypeMismatch)
        );
        assert_eq!(world.objects.snapshot(), before);
        // Alive can be in another scene; an unresolved endpoint must roll back
        // both successfully prepared manager memberships.
        assert_eq!(
            world.bind_ai_managers(
                1,
                100,
                1,
                Managers {
                    alive: State {
                        scene: 999,
                        serializer: 1
                    },
                    ..managers
                }
            ),
            Err(Error::UnknownObject)
        );
        assert_eq!(world.objects.snapshot(), before);
        // The reset-volume collection must be a plain RPC field in a live scene.
        for reset_volumes in [
            State {
                scene: managers.scene,
                serializer: 2,
            },
            State {
                scene: 999,
                serializer: 4,
            },
        ] {
            assert!(
                world
                    .bind_ai_managers(
                        1,
                        100,
                        1,
                        Managers {
                            reset_volumes,
                            ..managers
                        }
                    )
                    .is_err()
            );
            assert_eq!(world.objects.snapshot(), before);
        }
        let bound = world.bind_ai_managers(1, 100, 1, managers).unwrap();
        let tracked = bound.tracked.unwrap();
        assert_eq!(tracked.participant, Some(a.participant));
        assert_eq!(
            tracked.call,
            crate::world_activation::Call::StreamedParticipant
        );
        assert_eq!(
            (
                tracked.endpoint.scene,
                tracked.endpoint.selector,
                tracked.endpoint.serial.value()
            ),
            (scene, 3, 7)
        );
        // Method 3 with no arguments: 5 zero padding bits after the method.
        let wire = tracked.encode().unwrap();
        let envelope = nfs_protocol::world::rpc::Envelope::decode(
            wire.span(),
            nfs_protocol::world::rpc::Limits {
                max_input_bits: 163,
                max_references: 2,
                max_payload_bytes: 7,
            },
        )
        .unwrap();
        assert_eq!(envelope.references(), &[scene, a.participant]);
        let route = envelope
            .route(nfs_protocol::world::rpc::RouteProfile::ClientReceive)
            .unwrap();
        assert_eq!((route.selector(), route.method_index()), (3, 3));
        let enter = bound.enter.unwrap();
        assert_eq!(enter.participant, a.participant);
        assert_eq!(enter.call, crate::participants::Call::Enter);
        assert_eq!((enter.endpoint.scene, enter.endpoint.selector), (scene, 2));
        enter.encode().unwrap();
        let add = bound.add.unwrap();
        let bind = bound.bind.unwrap();
        assert_eq!(
            (
                add.endpoint.scene,
                add.endpoint.selector,
                add.endpoint.serial.value()
            ),
            (scene, 1, 7)
        );
        assert_eq!(
            (
                bind.endpoint.scene,
                bind.endpoint.selector,
                bind.participant,
                bind.actor
            ),
            (scene, 0, a.participant, a.actor)
        );
        let wire = add.encode().unwrap();
        let envelope = nfs_protocol::world::rpc::Envelope::decode(
            wire.span(),
            nfs_protocol::world::rpc::Limits {
                max_input_bits: 163,
                max_references: 2,
                max_payload_bytes: 7,
            },
        )
        .unwrap();
        assert_eq!(envelope.references(), &[scene, a.participant]);
        assert_eq!(
            envelope
                .route(nfs_protocol::world::rpc::RouteProfile::ClientReceive)
                .unwrap()
                .method_index(),
            0
        );
        assert_eq!(
            crate::actors::Binding::decode(bind.encode().unwrap().span()).unwrap(),
            bind
        );
        assert_eq!(
            world.bind_ai_managers(1, 100, 1, managers).unwrap(),
            Bound::default()
        );
        assert_eq!(
            world.bind_ai_managers(
                1,
                100,
                1,
                Managers {
                    scene: 999,
                    ..managers
                }
            ),
            Err(Error::DuplicateObject)
        );
        world.bind_ai_managers(2, 200, 1, managers).unwrap();
        let removed = world.remove_ai_for_connection(1).unwrap();
        assert!(removed.deleted.contains(&a.participant));
        assert_eq!(removed.leave.len(), 1);
        assert_eq!(removed.leave[0].participant, a.participant);
        assert_eq!(removed.leave[0].call, crate::participants::Call::Leave);
        removed.leave[0].encode().unwrap();
        assert_eq!(removed.untracked.len(), 1);
        assert_eq!(removed.untracked[0].participant, Some(a.participant));
        assert_eq!(removed.untracked[0].endpoint, tracked.endpoint);
        assert_eq!(
            removed.untracked[0].call,
            crate::world_activation::Call::StreamedParticipantLeave
        );
        removed.untracked[0].encode().unwrap();
        let Initial::SubLevel { fields, .. } = &world.objects.get(scene).unwrap().initial else {
            panic!()
        };
        assert!(
            matches!(&fields[1],sublevel::Initial::RpcPairs {value,..} if value == &vec![(b.participant,b.actor)])
        );
        assert!(
            matches!(&fields[2],sublevel::Initial::RpcReferences {value,..} if value == &vec![b.participant])
        );
        assert!(
            matches!(&fields[3],sublevel::Initial::RpcReferences {value,..} if value == &vec![b.participant])
        );
        for record in world.objects.snapshot() {
            record.encode().unwrap();
        }
        world.remove_ai_for_connection(2).unwrap();
        assert_eq!(
            world.remove_ai_for_connection(2).unwrap(),
            Removed::default()
        );
    }

    #[test]
    fn failed_deletion_restores_manager_snapshots_and_ai_ownership() {
        let mut world = world();
        let (managers, _) = managers(&mut world);
        let (car, content) = car();
        let a = world
            .spawn_ai_vehicle(1, 100, request(1), car, &content)
            .unwrap()
            .unwrap()
            .ids;
        world.bind_ai_managers(1, 100, 1, managers).unwrap();
        // A separate consumer retains this vehicle. It must be released first.
        let key = 913;
        let profile = sublevel::Profile::new(
            false,
            &[sublevel::Kind::Noop, sublevel::Kind::RpcReferences],
        )
        .unwrap();
        let content = sublevel::Content::new(vec![(key, profile)]).unwrap();
        let creation = sublevel::ordinary::creation(
            2,
            key,
            None,
            Serial::new(1).unwrap(),
            &[
                sublevel::ordinary::Value::Noop,
                sublevel::ordinary::Value::References(vec![a.vehicle]),
            ],
            &content,
        )
        .unwrap();
        let blocker = world.create_scenes(&[2], vec![creation], &content).unwrap()[0].id;
        let before = world.objects.snapshot();
        assert!(world.remove_ai_for_connection(1).is_err());
        assert_eq!(world.objects.snapshot(), before);
        assert_eq!(world.ai_ids(1, 100, 1), Some(a));
        assert_eq!(
            world.bind_ai_managers(1, 100, 1, managers).unwrap(),
            Bound::default()
        );
        world.objects.remove(blocker).unwrap();
        assert_eq!(world.remove_ai_for_connection(1).unwrap().deleted.len(), 3);
    }

    #[test]
    fn alive_in_another_scene_is_retained_and_cleanup_preserves_other_members() {
        let mut world = world();
        let (mut managers, _) = managers(&mut world);
        let (car, content) = car();
        let a = world
            .spawn_ai_vehicle(1, 100, request(1), car.clone(), &content)
            .unwrap()
            .unwrap()
            .ids;
        let b = world
            .spawn_ai_vehicle(2, 200, request(1), car, &content)
            .unwrap()
            .unwrap()
            .ids;
        let key = 914;
        let profile = sublevel::Profile::new(
            false,
            &[sublevel::Kind::Noop, sublevel::Kind::RpcReferences],
        )
        .unwrap();
        let content = sublevel::Content::new(vec![(key, profile)]).unwrap();
        let creation = sublevel::ordinary::creation(
            2,
            key,
            None,
            Serial::new(9).unwrap(),
            &[
                sublevel::ordinary::Value::Noop,
                sublevel::ordinary::Value::References(vec![b.participant]),
            ],
            &content,
        )
        .unwrap();
        let scene = world.create_scenes(&[2], vec![creation], &content).unwrap()[0].id;
        managers.alive = State {
            scene: key,
            serializer: 1,
        };
        let bound = world.bind_ai_managers(1, 100, 1, managers).unwrap();
        let enter = bound.enter.unwrap();
        assert_eq!(
            (
                enter.endpoint.scene,
                enter.endpoint.selector,
                enter.endpoint.serial.value()
            ),
            (scene, 0, 9)
        );
        assert_eq!(
            world.bind_ai_managers(1, 100, 1, managers).unwrap(),
            Bound::default()
        );
        let Initial::SubLevel { fields, .. } = &world.objects.get(scene).unwrap().initial else {
            panic!()
        };
        assert!(
            matches!(&fields[1], sublevel::Initial::RpcReferences {value,..} if value == &vec![b.participant,a.participant])
        );
        let removed = world.remove_ai_vehicle(1, 100, 1).unwrap();
        assert_eq!(removed.leave[0].endpoint, enter.endpoint);
        let Initial::SubLevel { fields, .. } = &world.objects.get(scene).unwrap().initial else {
            panic!()
        };
        assert!(
            matches!(&fields[1], sublevel::Initial::RpcReferences {value,..} if value == &vec![b.participant])
        );
        for record in world.objects.snapshot() {
            record.encode().unwrap();
        }
    }

    fn rival_request(key: u64) -> Request {
        Request {
            key,
            name: b"ID_AIPERSONA_ROAMER_040".to_vec(),
            flags: [true, true],
            words: [7, 16],
            mode: 2,
        }
    }

    #[test]
    fn pacing_lookup_uses_current_owned_group_and_preserves_absence() {
        let mut world = world();
        let (managers, _) = managers(&mut world);
        let (car, content) = car();
        let slot = world
            .create_ai_slot(1, 100, rival_request(50), managers)
            .unwrap()
            .unwrap()
            .ids;
        let other = world
            .create_ai_slot(2, 200, rival_request(50), managers)
            .unwrap()
            .unwrap()
            .ids;
        assert_eq!(world.ai_pacing_sample(1, 100, slot.participant), Ok(None));
        assert_eq!(
            world.ai_pacing_sample(2, 200, slot.participant),
            Err(Error::UnknownObject)
        );
        assert_eq!(
            world.ai_pacing_sample(1, 100, other.participant),
            Err(Error::UnknownObject)
        );
        let entry = |value: f32| pacing::Entry {
            participant: slot.participant,
            value: value.to_bits(),
        };
        let group = world
            .create_ai_pacing_group(1, 100, vec![entry(0.75)])
            .unwrap()
            .id;
        assert_eq!(
            world.ai_pacing_sample(1, 100, slot.participant),
            Ok(Some(0.75))
        );
        let attached = world
            .attach_ai_slot_vehicle(1, 100, 50, 900, car, &content)
            .unwrap();
        assert_eq!(
            world.ai_pacing_sample(1, 100, slot.participant),
            Ok(Some(0.75))
        );
        world.remove_ai_vehicle(1, 100, 900).unwrap();
        assert!(world.objects.get(attached.ids.vehicle).is_none());
        assert_eq!(
            world.ai_pacing_sample(1, 100, slot.participant),
            Ok(Some(0.75))
        );
        // Read the retained update rather than the creation's original value.
        world
            .change(
                group,
                Update::AiPacingGroup(pacing::Update {
                    entries: Some(vec![entry(-0.25)]),
                }),
            )
            .unwrap();
        assert_eq!(
            world.ai_pacing_sample(1, 100, slot.participant),
            Ok(Some(-0.25))
        );
        for entries in [vec![entry(f32::NAN)], vec![entry(0.5), entry(0.5)]] {
            let mut damaged = world.clone();
            damaged
                .change(
                    group,
                    Update::AiPacingGroup(pacing::Update {
                        entries: Some(entries),
                    }),
                )
                .unwrap();
            assert_eq!(
                damaged.ai_pacing_sample(1, 100, slot.participant),
                Err(Error::Shape)
            );
        }
        let duplicate = world
            .create_ai_pacing_group(1, 100, vec![entry(0.75)])
            .unwrap()
            .id;
        assert_eq!(
            world.ai_pacing_sample(1, 100, slot.participant),
            Err(Error::Shape)
        );
        world.remove_ai_pacing_group(1, 100, duplicate).unwrap();
        world
            .change(
                group,
                Update::AiPacingGroup(pacing::Update {
                    entries: Some(vec![]),
                }),
            )
            .unwrap();
        assert_eq!(world.ai_pacing_sample(1, 100, slot.participant), Ok(None));
        world.remove_ai_pacing_group(1, 100, group).unwrap();
        assert_eq!(world.ai_pacing_sample(1, 100, slot.participant), Ok(None));
        world.remove_ai_slot(1, 100, 50).unwrap();
        assert_eq!(
            world.ai_pacing_sample(1, 100, slot.participant),
            Err(Error::UnknownObject)
        );
    }

    #[test]
    fn participant_inventory_tracks_slots_binding_and_session_ownership() {
        let mut world = world();
        let (managers, _) = managers(&mut world);
        let (car, content) = car();
        let slot = world
            .create_ai_slot(1, 100, rival_request(50), managers)
            .unwrap()
            .unwrap()
            .ids;
        let unbound = world
            .spawn_ai_vehicle(1, 100, request(1), car.clone(), &content)
            .unwrap()
            .unwrap()
            .ids;
        let foreign = world
            .create_ai_slot(2, 200, rival_request(50), managers)
            .unwrap()
            .unwrap()
            .ids;
        let expected = Participant {
            participant: slot.participant,
            actor: slot.actor,
            personality: 16,
            managers: Some(managers),
            car: None,
        };
        let snapshot = world.ai_participants(1, 100).unwrap();
        assert_eq!(snapshot.len(), 2);
        assert_eq!(snapshot[0], expected);
        assert_eq!(
            snapshot[1],
            Participant {
                participant: unbound.participant,
                actor: unbound.actor,
                personality: request(1).words[1],
                managers: None,
                car: Some((1, unbound.vehicle)),
            }
        );
        assert_eq!(
            world.ai_participants(2, 200).unwrap()[0].participant,
            foreign.participant
        );
        assert_eq!(world.ai_participants(2, 100), Err(Error::UnknownObject));
        assert_eq!(world.ai_participants(1, 200), Err(Error::UnknownObject));
        world.bind_ai_managers(1, 100, 1, managers).unwrap();
        assert_eq!(
            world.ai_participants(1, 100).unwrap()[1].managers,
            Some(managers)
        );
        for key in [900, 901] {
            let attached = world
                .attach_ai_slot_vehicle(1, 100, 50, key, car.clone(), &content)
                .unwrap();
            let snapshot = world.ai_participants(1, 100).unwrap();
            assert_eq!(snapshot.len(), 2);
            assert_eq!(
                snapshot[0],
                Participant {
                    car: Some((key, attached.ids.vehicle)),
                    ..expected
                }
            );
            // An inconsistent retained car association must not silently
            // produce a believable participant snapshot.
            let mut damaged = world.clone();
            damaged.ai.get_mut(&(1, 100, key)).unwrap().ids.actor = unbound.actor;
            assert_eq!(damaged.ai_participants(1, 100), Err(Error::Shape));
            world.remove_ai_vehicle(1, 100, key).unwrap();
            assert_eq!(world.ai_participants(1, 100).unwrap()[0], expected);
        }
        world.remove_ai_slot(1, 100, 50).unwrap();
        assert_eq!(world.ai_participants(1, 100).unwrap().len(), 1);
        world.remove_ai_vehicle(1, 100, 1).unwrap();
        assert!(world.ai_participants(1, 100).unwrap().is_empty());
        assert_eq!(
            world.ai_participants(2, 200).unwrap()[0].participant,
            foreign.participant
        );
    }

    #[test]
    fn persistent_slots_keep_their_participant_while_cars_come_and_go() {
        let mut world = world();
        let (managers, scene) = managers(&mut world);
        let (car, content) = car();
        // Invalid managers and unknown sessions fail without mutation.
        let before = world.objects.snapshot();
        assert_eq!(
            world.create_ai_slot(
                1,
                100,
                rival_request(50),
                Managers {
                    reset_volumes: managers.alive,
                    ..managers
                }
            ),
            Err(Error::Shape)
        );
        assert_eq!(
            world.create_ai_slot(3, 100, rival_request(50), managers),
            Err(Error::UnknownObject)
        );
        assert_eq!(world.objects.snapshot(), before);

        let created = world
            .create_ai_slot(1, 100, rival_request(50), managers)
            .unwrap()
            .unwrap();
        assert_eq!(created.records.len(), 2);
        assert!(matches!(
            created.records[0].initial,
            Some(Initial::Participant(_))
        ));
        let Some(Initial::Actor(init)) = &created.records[1].initial else {
            panic!()
        };
        assert!(init.flag_a && init.flag_b);
        assert_eq!((init.word_a, init.word_b), (7, 16));
        let enter = created.bound.enter.unwrap();
        assert_eq!(enter.participant, created.ids.participant);
        assert!(created.bound.add.is_some() && created.bound.bind.is_some());
        assert!(created.bound.tracked.is_none());
        assert_eq!(created.ids.car, None);
        // Retry is inert; a different request under the key is rejected.
        assert!(
            world
                .create_ai_slot(1, 100, rival_request(50), managers)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            world.create_ai_slot(
                1,
                100,
                Request {
                    words: [2, 16],
                    ..rival_request(50)
                },
                managers
            ),
            Err(Error::DuplicateObject)
        );

        let first = world
            .attach_ai_slot_vehicle(1, 100, 50, 900, car.clone(), &content)
            .unwrap();
        assert_eq!(first.ids.participant, created.ids.participant);
        assert_eq!(first.ids.actor, created.ids.actor);
        assert!(matches!(
            first.records[1].update,
            Update::Participant(ParticipantUpdate { entity: Some(v), .. }) if v == first.ids.vehicle
        ));
        assert_eq!(first.tracked.participant, Some(created.ids.participant));
        assert_eq!(
            first.tracked.call,
            crate::world_activation::Call::StreamedParticipant
        );
        assert_eq!(first.tracked.endpoint.scene, scene);
        assert_eq!(world.ai_ids(1, 100, 900), Some(first.ids));
        assert_eq!(world.ai_slot(1, 100, 50).unwrap().car, Some(900));
        // One car per slot; spawn keys stay unique; other sessions are refused.
        for (c, p, slot, key) in [(1, 100, 50, 901), (1, 100, 51, 902), (2, 200, 50, 903)] {
            assert!(
                world
                    .attach_ai_slot_vehicle(c, p, slot, key, car.clone(), &content)
                    .is_err()
            );
        }
        world
            .start_ai_wander_goal(1, 100, 900, [false, false, true])
            .unwrap();
        assert!(world.release_ai_control(1, 100, 900).unwrap().is_some());

        // Removing the car keeps the slot: no Alive leave, the car leaves the
        // reset volumes, its goal and car are deleted and control is held again.
        let detached = world.remove_ai_vehicle(1, 100, 900).unwrap();
        assert!(detached.leave.is_empty());
        assert_eq!(detached.untracked.len(), 1);
        assert_eq!(
            detached.untracked[0].call,
            crate::world_activation::Call::StreamedParticipantLeave
        );
        assert_eq!(detached.deleted.len(), 2);
        assert!(detached.deleted.contains(&first.ids.vehicle));
        assert!(!detached.deleted.contains(&created.ids.participant));
        assert!(detached.records.iter().any(|r| matches!(
            r.update,
            Update::Participant(ParticipantUpdate {
                entity: Some(0),
                ..
            })
        )));
        assert!(detached.records.iter().any(|r| matches!(
            r.update,
            Update::Actor(ActorUpdate {
                flag_b: Some(true),
                ..
            })
        )));
        assert!(world.objects.get(created.ids.participant).is_some());
        assert!(world.objects.get(created.ids.actor).is_some());
        assert!(world.objects.get(first.ids.vehicle).is_none());
        assert_eq!(world.ai_ids(1, 100, 900), None);
        assert_eq!(world.ai_slot(1, 100, 50).unwrap().car, None);
        assert!(world.owns_ai_participant(1, 100, created.ids.participant));

        // A new car under the same slot is held again until its first report.
        let second = world
            .attach_ai_slot_vehicle(1, 100, 50, 901, car.clone(), &content)
            .unwrap();
        assert_ne!(second.ids.vehicle, first.ids.vehicle);
        assert!(world.release_ai_control(1, 100, 901).unwrap().is_some());
        assert_eq!(world.release_ai_control(1, 100, 901), Ok(None));

        // The other session's slot is independent.
        let other = world
            .create_ai_slot(2, 200, rival_request(50), managers)
            .unwrap()
            .unwrap();
        assert_ne!(other.ids.participant, created.ids.participant);

        let removed = world.remove_ai_slot(1, 100, 50).unwrap();
        assert_eq!(removed.leave.len(), 1);
        assert_eq!(removed.untracked.len(), 1);
        for id in [
            created.ids.participant,
            created.ids.actor,
            second.ids.vehicle,
        ] {
            assert!(removed.deleted.contains(&id));
        }
        assert_eq!(world.ai_slot(1, 100, 50), None);
        assert_eq!(world.ai_ids(1, 100, 901), None);
        assert_eq!(
            world.remove_ai_slot(1, 100, 50).unwrap(),
            Removed::default()
        );
        // A slot without a car has no reset-volume leave.
        let cleanup = world.remove_ai_for_connection(2).unwrap();
        assert_eq!(cleanup.leave.len(), 1);
        assert!(cleanup.untracked.is_empty());
        assert!(cleanup.deleted.contains(&other.ids.participant));
        for record in world.objects.snapshot() {
            record.encode().unwrap();
        }
    }

    /// A racer leaving a restarted event: its car and actor go with the live
    /// state and reset-volume leaves, the participant stays until the slot
    /// is removed, which then deletes only it; repeats are inert.
    #[test]
    fn a_departing_slot_keeps_its_participant_until_removed() {
        let mut world = world();
        let (managers, _) = managers(&mut world);
        let (car, content) = car();
        let created = world
            .create_ai_slot(1, 100, rival_request(50), managers)
            .unwrap()
            .unwrap();
        let attached = world
            .attach_ai_slot_vehicle(1, 100, 50, 900, car.clone(), &content)
            .unwrap();
        world
            .start_ai_wander_goal(1, 100, 900, [false, false, true])
            .unwrap();
        let departed = world.retire_ai_vehicle(1, 100, 50).unwrap();
        assert_eq!(departed.leave.len(), 1, "STARTUP Alive leave");
        assert_eq!(departed.leave[0].participant, created.ids.participant);
        assert_eq!(departed.untracked.len(), 1, "reset-volume leave");
        assert!(departed.deleted.contains(&attached.ids.vehicle));
        assert!(departed.deleted.contains(&created.ids.actor));
        assert!(!departed.deleted.contains(&created.ids.participant));
        assert!(world.objects.get(created.ids.participant).is_some());
        assert!(world.objects.get(created.ids.actor).is_none());
        assert_eq!(world.ai_ids(1, 100, 900), None);
        assert!(world.ai_participants(1, 100).unwrap().is_empty());
        assert!(world.owns_ai_participant(1, 100, created.ids.participant));
        // Inert again; no car can be attached to it.
        assert_eq!(
            world.retire_ai_vehicle(1, 100, 50).unwrap(),
            Removed::default()
        );
        assert!(
            world
                .attach_ai_slot_vehicle(1, 100, 50, 901, car, &content)
                .is_err()
        );
        let removed = world.remove_ai_slot(1, 100, 50).unwrap();
        assert!(removed.leave.is_empty() && removed.untracked.is_empty());
        assert_eq!(removed.deleted, vec![created.ids.participant]);
        assert!(world.objects.get(created.ids.participant).is_none());
        assert_eq!(world.ai_slot(1, 100, 50), None);
        for record in world.objects.snapshot() {
            record.encode().unwrap();
        }
    }

    /// A cop the escape mode still names (outlaw-drag 4046, rows
    /// 77792-77796): its goal, actor and car go with the live state, reset
    /// volume and manager leaves, the AI budget is freed, and the
    /// participant stays as a departed slot until removed, which deletes it
    /// alone. A car without managers, a slot's car and a repeat are refused.
    #[test]
    fn a_departing_car_keeps_its_participant_as_a_departed_slot() {
        let mut world = world();
        let (managers, _) = managers(&mut world);
        let (car, content) = car();
        let spawned = world
            .spawn_ai_vehicle(1, 100, request(1), car.clone(), &content)
            .unwrap()
            .unwrap();
        // No managers yet: refused, nothing changed.
        let before = world.objects.snapshot();
        assert_eq!(world.depart_ai_vehicle(1, 100, 1), Err(Error::Shape));
        assert_eq!(world.objects.snapshot(), before);
        world.bind_ai_managers(1, 100, 1, managers).unwrap();
        let (goal, _) = world.start_ai_police_goal(1, 100, 1).unwrap();
        assert_eq!(world.ai_count(), 1);
        let departed = world.depart_ai_vehicle(1, 100, 1).unwrap();
        assert_eq!(departed.leave.len(), 1, "STARTUP Alive leave");
        assert_eq!(departed.leave[0].participant, spawned.ids.participant);
        assert_eq!(departed.untracked.len(), 1, "reset-volume leave");
        for id in [goal.id, spawned.ids.actor, spawned.ids.vehicle] {
            assert!(departed.deleted.contains(&id), "{id}");
            assert!(world.objects.get(id).is_none());
        }
        assert!(!departed.deleted.contains(&spawned.ids.participant));
        assert!(world.objects.get(spawned.ids.participant).is_some());
        assert_eq!(world.ai_count(), 0);
        assert_eq!(world.ai_ids(1, 100, 1), None);
        assert!(world.ai_participants(1, 100).unwrap().is_empty());
        assert!(world.owns_ai_participant(1, 100, spawned.ids.participant));
        assert_eq!(
            world.ai_slot(1, 100, 1),
            Some(SlotIds {
                participant: spawned.ids.participant,
                actor: spawned.ids.actor,
                car: None,
            })
        );
        assert_eq!(
            world.depart_ai_vehicle(1, 100, 1),
            Err(Error::UnknownObject)
        );
        let removed = world.remove_ai_slot(1, 100, 1).unwrap();
        assert!(removed.leave.is_empty() && removed.untracked.is_empty());
        assert_eq!(removed.deleted, vec![spawned.ids.participant]);
        assert!(world.objects.get(spawned.ids.participant).is_none());
        // A slot's car keeps the slot's own departure.
        world
            .create_ai_slot(1, 100, rival_request(50), managers)
            .unwrap()
            .unwrap();
        world
            .attach_ai_slot_vehicle(1, 100, 50, 900, car, &content)
            .unwrap();
        assert_eq!(world.depart_ai_vehicle(1, 100, 900), Err(Error::Shape));
        for record in world.objects.snapshot() {
            record.encode().unwrap();
        }
    }

    // Executes: AI-LIFE-001
    // Spec: AI-LIFE-001
    #[test]
    fn executes_ai_life_001() {
        crate::feature_steps::example(
            include_str!("../../../../../specs/traffic/ai-participants.feature"),
            "AI-LIFE-001",
            &[
                "Given a driver’s world connection is available to host an AI car",
                "When the server creates an AI participant and its vehicle",
                "Then the participant has no player identity and the car cannot be addressed as player inventory",
                "Then repeating that spawn creates no second AI participant",
            ],
            ai_uses_null_player_identity_and_cannot_be_used_as_owned_inventory,
        );
    }

    // Executes: AI-LIFE-002
    // Spec: AI-LIFE-002
    #[test]
    fn executes_ai_life_002() {
        crate::feature_steps::example(
            include_str!("../../../../../specs/traffic/ai-participants.feature"),
            "AI-LIFE-002",
            &[
                "Given one connection controls a traffic car on a route and another controls a roaming rival",
                "When the rival’s connection leaves the world",
                "Then the server removes the rival’s driving instruction and keeps the traffic car’s instruction active",
            ],
            || {
                let mut world = world_with_traffic_and_rival_cars();
                let (traffic, _) = world.start_ai_traffic_goal(1, 100, 1, goal()).unwrap();
                let (rival, _) = world
                    .start_ai_wander_goal(2, 200, 1, [false, false, true])
                    .unwrap();
                let removed = world.remove_ai_for_connection(2).unwrap();
                assert!(removed.deleted.contains(&rival.id));
                assert!(world.objects.get(rival.id).is_none());
                assert!(world.objects.get(traffic.id).is_some());
            },
        );
    }

    // Executes: AI-LIFE-003
    // Spec: AI-LIFE-003
    #[test]
    fn executes_ai_life_003() {
        crate::feature_steps::example(
            include_str!("../../../../../specs/traffic/ai-participants.feature"),
            "AI-LIFE-003",
            &[
                "Given the last driving instruction used number 62",
                "When the server assigns a route to a traffic car and then a wandering instruction to a rival",
                "Then the traffic instruction receives number 63 and the rival instruction receives number 0",
            ],
            || {
                let mut world = world_with_traffic_and_rival_cars();
                world.goal_allocation_serial = 62;
                let (traffic, _) = world.start_ai_traffic_goal(1, 100, 1, goal()).unwrap();
                let (rival, _) = world
                    .start_ai_wander_goal(2, 200, 1, [false, false, true])
                    .unwrap();
                assert!(
                    matches!(traffic.initial, Some(Initial::TrafficGoal(v)) if v.allocation_serial == 63)
                );
                assert!(
                    matches!(rival.initial, Some(Initial::WanderGoal(v)) if v.allocation_serial == 0)
                );
            },
        );
    }
}
