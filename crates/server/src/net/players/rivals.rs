// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::rival_content::population::{Focus, Input};

type MapError = (&'static str, Option<u16>, replication::Error);
const POLICE_MAP_FAILURE: usize = 3;

impl PlayerListener {
    /// Count a dropped optional map update: slots 0 to 2 of
    /// `optional_map_failures`, or [`POLICE_MAP_FAILURE`] for the police map.
    fn map_failure(&mut self, slot: usize, (source, participant, error): MapError) {
        let count = match slot {
            POLICE_MAP_FAILURE => &mut self.police_map_failures,
            _ => &mut self.optional_map_failures[slot],
        };
        *count = count.saturating_add(1);
        if super::refusal::logged(*count) {
            tracing::warn!(
                connection = self.unsupported.connection(),
                source,
                ?participant,
                ?error,
                optional_sync_failures = *count,
                "optional location sync dropped; movement remains eligible"
            );
        }
    }

    /// Each map API validates and commits atomically. Preserve a successful
    /// human update even if an unrelated rival update fails, with its records.
    pub(super) fn sync_optional_maps(
        &mut self,
        players: &mut Players,
        intro_modes: &prologue::Modes,
        cars: &BTreeMap<u16, u16>,
        site: nfs_world::world_activation::Site,
    ) -> Vec<replication::Record> {
        let mut records = match players.sync_location_service_paced(
            HOST_SELECTOR as u8,
            self.persona,
            cars,
            [0.; 3],
            site,
            self.world_ms,
        ) {
            Ok(records) => records,
            Err(error) => {
                self.map_failure(0, ("human location map", None, error));
                Vec::new()
            }
        };
        match self.rival_map(players, intro_modes) {
            Ok(Some(rivals)) => match players.sync_rival_locations(
                HOST_SELECTOR as u8,
                self.persona,
                &rivals,
                site,
                self.world_ms,
            ) {
                Ok(batch) => records.extend(batch),
                Err(error) => self.map_failure(2, ("rival location map", None, error)),
            },
            Ok(None) => {}
            Err(error) => self.map_failure(1, error),
        }
        // Called on every frame from the world's entry, so the police map's
        // cadence runs from there whether or not a pursuit is live.
        match self.police_locations(players) {
            Ok(Some(cops)) => match players.sync_police_locations(
                HOST_SELECTOR as u8,
                self.persona,
                &cops,
                site,
                self.world_ms,
            ) {
                Ok(batch) => records.extend(batch),
                Err(error) => {
                    self.map_failure(POLICE_MAP_FAILURE, ("police location map", None, error));
                }
            },
            Ok(None) => {}
            Err(error) => self.map_failure(POLICE_MAP_FAILURE, error),
        }
        records
    }

    /// Entries for the police map: the live pursuit's cops on its CopMap or
    /// hidden by its cooldown that still drive a car of this session's
    /// traffic ([`Self::pursuit_map_cops`]), with the car's position. Official
    /// slot-1 maps keep a cop through the cooldown (drag 2257, listed from
    /// 823.681 to 996.782 s across its CopMap's empty 874.284-875.883) and
    /// drop it from 0.1 s before to 40.7 s after its mode's deletion (drag
    /// 2257; MRO 1694, 1476, 1106; e1026 1228, 1731), and list cops outside
    /// any CopMap too. Here, a stated subset: a cop is listed while the
    /// pursuit names it and leaves at the first tick after. Left unchanged
    /// (None) while frame entries are queued, as the rival map is
    /// ([`Self::rival_map`]).
    pub(super) fn police_locations(
        &self,
        players: &Players,
    ) -> Result<Option<Vec<crate::rival_content::population::Location>>, MapError> {
        if !self.outbound.entries.is_empty() {
            return Ok(None);
        }
        let cops = self.pursuit_map_cops();
        if cops.is_empty() {
            return Ok(Some(Vec::new()));
        }
        let connection = HOST_SELECTOR as u8;
        let failed = |participant: Option<u16>| {
            move |error: replication::Error| -> MapError {
                ("police location map", participant, error)
            }
        };
        players
            .ai_participants(connection, self.persona)
            .map_err(failed(None))?
            .into_iter()
            .filter(|p| cops.contains(&p.participant))
            .filter_map(|p| Some((p.participant, p.car?.0)))
            .map(|(participant, key)| {
                players
                    .ai_vehicle_physics(connection, self.persona, key)
                    .and_then(|physics| physics.decode([0.; 3]))
                    .map(|decoded| (participant, decoded.position))
                    .map_err(failed(Some(participant)))
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
    }

    pub(super) fn rival_glass_owner(
        &self,
        players: &Players,
        vehicle: u16,
        local_slot: u8,
    ) -> Option<crate::glass::Owner> {
        let connection = HOST_SELECTOR as u8;
        // Every car the host delegates to this client: rivals, event and
        // intro racers, and the traffic population's cars (traffic and its
        // stand-in cops). The official host answers the glass signals on
        // ambient traffic too: in the ref-MRO decode every client glass
        // triple inside the host logic head (25 cars, e.g. traffic car 656,
        // bundle 177, no owner) has its Fire 11/9/7 replies (police-r11).
        let delegated = self.delegated_ai(players);
        let ids = players.ai_ids(connection, self.persona, *delegated.get(&vehicle)?)?;
        Some(crate::glass::Owner {
            vehicle,
            participant: ids.participant,
            local_slot,
            runtime_index: players.local_runtime_index(connection, self.persona, local_slot)?,
        })
    }

    /// Entries for the rival map: every active racer, driven by the client or
    /// by the host. Frame records drain before queued rival entries, so the
    /// map is left unchanged (None) until a new participant's creation has
    /// been handed to the host.
    pub(super) fn rival_map(
        &self,
        players: &Players,
        intro_modes: &prologue::Modes,
    ) -> Result<Option<Vec<crate::rival_content::population::Location>>, MapError> {
        if !self.outbound.entries.is_empty() {
            return Ok(None);
        }
        // Return context to the single bounded logger; do not log every frame.
        let failed = |source: &'static str, participant: Option<u16>| {
            move |error| (source, participant, error)
        };
        let mut locations = self
            .rival_population
            .as_ref()
            .map(|r| r.locations(players, HOST_SELECTOR as u8, self.persona))
            .transpose()
            .map_err(failed("roaming rivals", None))?
            .unwrap_or_default();
        locations.extend(
            self.event_state
                .locations(players, self.persona)
                .map_err(failed("event racers", None))?,
        );
        // A client frame can retire a story roster before committing either
        // snapshot. Read the modes staged with these players, not self's old
        // roster against the new object registry.
        for (&participant, (active, _, _)) in intro_modes {
            locations.extend(
                active
                    .locations(players)
                    .map_err(failed("intro race opponents", Some(participant)))?,
            );
        }
        Ok(Some(locations))
    }

    pub(in crate::net) fn advance_rivals(&mut self, now: u64) -> Result<(), replication::Error> {
        self.advance_own_rivals(now)?;
        // RECORDED INPUT, replay only: the held cars' recorded samples, at
        // every world tick, also one whose advance waited for queued
        // entries. Nothing in a live session.
        if self.recorded_rivals.iter().any(|car| car.sample.is_some())
            && let Some(rivals) = &mut self.rival_population
        {
            rivals.feed_recorded(
                &mut self.players,
                HOST_SELECTOR as u8,
                self.persona,
                &self.recorded_rivals,
                now,
            )?;
        }
        Ok(())
    }

    fn advance_own_rivals(&mut self, now: u64) -> Result<(), replication::Error> {
        if self.ai_busy() {
            return Ok(());
        }
        let Some(rivals) = &self.rival_population else {
            return Ok(());
        };
        let mut rivals = rivals.clone();
        // RECORDED INPUT, replay only: nothing in a live session.
        rivals.set_recorded(&self.recorded_rivals);
        let mut population = self.population.clone().ok_or(replication::Error::Shape)?;
        let previous = population.registrations().clone();
        let mut registrations = previous.clone();
        let focus = if self.rivals_failed {
            vec![]
        } else {
            self.ai_focus()?
                .into_iter()
                .map(|f| Focus {
                    id: f.id,
                    position: f.position,
                })
                .collect()
        };
        let mut players = self.players.clone();
        let mut preserved = self.event_state.preserved(&players, self.persona);
        for (active, _, _) in self.intro_modes.values() {
            preserved.extend(active.locations(&players)?.into_iter().map(|(p, _)| p));
        }
        // A soft-chased racer stays while the chase lasts: the world refuses
        // to delete a participant a cop's ChaseTargetGoal names
        // (`soft_chase_targets`).
        for racer in self.soft_chase_targets() {
            if !preserved.contains(&racer)
                && players.owns_ai_participant(HOST_SELECTOR as u8, self.persona, racer)
            {
                preserved.push(racer);
            }
        }
        let changes = rivals.advance(
            &mut players,
            &mut registrations,
            HOST_SELECTOR as u8,
            self.persona,
            Input {
                now,
                focus: &focus,
                random: self.ai_random.word(
                    now,
                    crate::seeds::AiStream::Rival,
                    rivals.count() as u64,
                ),
                preserved: &preserved,
            },
        )?;
        let entries = super::traffic::ai_entries(
            changes.records,
            &changes.leave,
            changes.calls,
            changes.deleted,
        )?;
        if entries.len() > MAX_PENDING.saturating_sub(self.outbound.entries.len())
            || changes.messages.len() > MAX_PENDING.saturating_sub(self.pending_content.len())
        {
            return Ok(());
        }
        population.update_registrations(&previous, registrations)?;
        if let Some(ids) = changes.activated {
            tracing::info!(
                participant = ids.participant,
                actor = ids.actor,
                count = rivals.count(),
                "owned roaming rival activated"
            );
        }
        if let Some(ids) = changes.spawned {
            tracing::info!(
                participant = ids.participant,
                actor = ids.actor,
                vehicle = ids.vehicle,
                count = rivals.count(),
                "owned roaming rival car handed to the client"
            );
        }
        self.players = players;
        self.population = Some(population);
        self.rival_population = Some(rivals);
        // The edge drains content before these creation sections, so the client
        // knows every selected part's mesh identity before it constructs the car.
        self.pending_content.extend(changes.messages);
        self.queue_entries(entries);
        Ok(())
    }
    /// RECORDED INPUT, replay only (`rival_content::recorded`): the roster
    /// racers' cars the recording's host holds now, from
    /// [`crate::net::WorldIo::recorded_rival_cars`]. The next rival advance
    /// applies them. No client message leads here.
    pub(in crate::net) fn set_recorded_rivals(
        &mut self,
        cars: Vec<crate::rival_content::recorded::Car>,
    ) {
        if self.recorded_rivals == cars {
            return;
        }
        // A new sample of a held car changes its state, not what is held.
        let held = |cars: &[crate::rival_content::recorded::Car]| {
            cars.iter()
                .map(|car| (car.words, car.position.map(f32::to_bits)))
                .collect::<Vec<_>>()
        };
        if held(&self.recorded_rivals) != held(&cars) {
            let unknown = self
                .rival_population
                .as_ref()
                .map(|rivals| rivals.clone().set_recorded(&cars));
            tracing::info!(
                ?cars,
                ?unknown,
                "RECORDED INPUT (replay only): roaming rival cars held by the recording's host"
            );
        }
        self.recorded_rivals = cars;
    }
    /// RECORDED INPUT, replay only (`rival_content::recorded`): what the
    /// rival population has for each car the recording holds, for
    /// [`crate::net::WorldIo::recorded_rivals_held`]. Empty in a live
    /// session.
    pub(in crate::net) fn recorded_rivals_held(
        &self,
    ) -> Vec<crate::rival_content::recorded::Holding> {
        self.rival_population
            .as_ref()
            .map(|rivals| rivals.recorded_holdings(&self.players))
            .unwrap_or_default()
    }
    pub(in crate::net) fn disable_rivals(&mut self) -> bool {
        !std::mem::replace(&mut self.rivals_failed, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delegated_callbacks_commit_atomically_with_motion_and_glass() {
        use nfs_world::{
            bits::BitWriter,
            logic::{EntityRef, Message},
            replication::{
                Initial, Update,
                vehicle::{self, chassis, movement::Sample},
            },
        };
        let connection = HOST_SELECTOR as u8;
        let (mut rivals, mut world, mut registrations, _) =
            crate::rival_content::population::tests::fixture(connection);
        let ids = crate::rival_content::population::tests::spawn(
            &mut rivals,
            &mut world,
            &mut registrations,
            connection,
        )
        .spawned
        .unwrap();
        let key = crate::traffic_content::population::RIVAL_KEY_START;
        let Initial::Vehicle { creation, .. } = &world.objects().get(ids.vehicle).unwrap().initial
        else {
            panic!()
        };
        let horn_selector = creation
            .fields
            .iter()
            .find_map(|f| match f {
                vehicle::Initial::Chassis(c) => Some(c.rpc.selector),
                _ => None,
            })
            .unwrap();
        let nos_selector = creation
            .fields
            .iter()
            .find_map(|f| match f {
                vehicle::Initial::Index { rpc, .. } => Some(rpc.selector),
                _ => None,
            })
            .unwrap();
        let wheel_selector = creation
            .fields
            .iter()
            .find_map(|f| match f {
                vehicle::Initial::Wheel { rpc, .. } => Some(rpc.selector),
                _ => None,
            })
            .unwrap();
        // Driving callbacks use the same ordinary component endpoints as owned cars.
        let rpc = |selector: u16, method: u32, value: u64, bits: usize| {
            let mut payload = BitWriter::new();
            payload
                .put(selector.into(), 9)
                .put(method.into(), 32)
                .put(value, bits)
                .put(0, if bits == 1 { 6 } else { 7 });
            let mut body = BitWriter::new();
            body.put(0, 32)
                .put(0, 32)
                .put(1, 8)
                .put(ids.vehicle.into(), 13)
                .put((payload.len() / 8) as u64, 9)
                .put_span(payload.span());
            body
        };
        let before = world.ai_vehicle_physics(connection, 100, key).unwrap();
        let mut motion = before.decode([0.; 3]).unwrap();
        motion.identity = 100f64.to_bits();
        motion.position[0] += 10.;
        motion.velocity = [5., 0., 0.];
        let sample = Sample {
            physics: motion
                .encode([0.; 3], &chassis::Controls::new(4).unwrap())
                .unwrap(),
            flag: false,
        };
        let (header, movement) = sample.encode().unwrap();
        let make_frame = |sequence, active: bool, invalid: bool| {
            let calls = [
                rpc(horn_selector, 0, u64::from(active), 1),
                rpc(nos_selector, u32::from(!active), 10f32.to_bits().into(), 32),
                rpc(wheel_selector, u32::from(!active), 0, 1),
                rpc(
                    horn_selector,
                    2,
                    if invalid { f32::NAN } else { 8.75f32 }.to_bits().into(),
                    32,
                ),
            ];
            let glass = Message::Reached {
                event: 28_404_286,
                target: EntityRef {
                    ghost: ids.vehicle,
                    entity: 2,
                },
                player: 0,
            }
            .encode()
            .unwrap();
            let mut messages: Vec<_> = calls
                .iter()
                .map(|b| frame::Message::Opaque {
                    index: 47,
                    body: b.span(),
                })
                .collect();
            messages.push(frame::Message::Opaque {
                index: 82,
                body: glass.span(),
            });
            let messages = frame::Builder::new().messages(
                None,
                vec![frame::Group {
                    channel: 0,
                    sequence: Some(sequence),
                    messages,
                }],
            );
            let mut wire = BitWriter::new();
            wire.put((1 << frame::MESSAGES) | (1 << frame::MOVEMENT), 6);
            messages.append(&mut wire).unwrap();
            wire.put_span(header.span())
                .put(1, 6)
                .put(ids.vehicle.into(), 16)
                .put(0, 4)
                .put(movement.len() as u64, 16)
                .put_span(movement.span())
                .align();
            wire
        };
        let deliver = |listener: &mut PlayerListener, wire: &BitWriter| {
            listener.frame(Queued {
                advertised: None,
                frame: 0,
                data: wire.span(),
            })
        };
        let mut listener = PlayerListener::new(100);
        listener.players = world;
        listener.rival_population = Some(rivals);
        let snapshot = listener.players.objects().snapshot();
        // The final malformed RPC rolls back valid horn, nitrous, glass and motion.
        assert!(!deliver(&mut listener, &make_frame(0, true, true)));
        assert_eq!(listener.players.objects().snapshot(), snapshot);
        assert!(listener.outbound.sections.is_empty() && listener.outbound.rpcs.is_empty());
        assert!(listener.glass.state(ids.vehicle).is_none());
        let valid = make_frame(0, true, false);
        listener
            .outbound
            .resize_sections(MAX_PENDING, returning::empty_section());
        assert!(!deliver(&mut listener, &valid));
        assert_eq!(listener.players.objects().snapshot(), snapshot);
        assert!(listener.glass.state(ids.vehicle).is_none());
        listener.outbound.sections.clear();
        assert!(deliver(&mut listener, &valid));
        assert_eq!(
            listener
                .players
                .ai_vehicle_physics(connection, 100, key)
                .unwrap(),
            sample.physics
        );
        assert_eq!(listener.outbound.rpcs.len(), 1);
        assert_eq!(listener.unsupported_rpcs, 0);
        let Update::Vehicle { fields, .. } =
            &listener.players.objects().get(ids.vehicle).unwrap().current
        else {
            panic!()
        };
        assert!(
            fields
                .iter()
                .any(|f| matches!(f, Some(vehicle::Update::Chassis(c)) if c.flag == Some(true)))
        );
        assert!(
            fields
                .iter()
                .any(|f| matches!(f, Some(vehicle::Update::Index { index: Some(1), .. })))
        );
        assert!(listener.world_cars.is_empty() && listener.scoring_state.nitrous.is_empty());
        assert_eq!(
            fields
                .iter()
                .filter(|f| matches!(f, Some(vehicle::Update::Wheel(Some(true)))))
                .count(),
            1
        );
        let committed = listener.players.objects().snapshot();
        listener.outbound.sections.clear();
        listener.outbound.rpcs.clear();
        // A repeated reliable frame must not repeat events or change state.
        assert!(deliver(&mut listener, &valid));
        assert_eq!(listener.players.objects().snapshot(), committed);
        assert!(listener.outbound.sections.is_empty() && listener.outbound.rpcs.is_empty());
        // Five messages consumed sequence indices 0..4; the next frame turns all off.
        assert!(deliver(&mut listener, &make_frame(5, false, false)));
        let Update::Vehicle { fields, .. } =
            &listener.players.objects().get(ids.vehicle).unwrap().current
        else {
            panic!()
        };
        assert!(
            fields
                .iter()
                .any(|f| matches!(f, Some(vehicle::Update::Chassis(c)) if c.flag == Some(false)))
        );
        assert!(
            fields
                .iter()
                .any(|f| matches!(f, Some(vehicle::Update::Index { index: Some(0), .. })))
        );
        listener
            .players
            .remove_ai_vehicle(connection, 100, key)
            .unwrap();
        assert!(
            !listener
                .delegated_ai(&listener.players)
                .contains_key(&ids.vehicle)
        );
    }

    #[test]
    fn rival_glass_reports_commit_with_movement_and_reliable_delivery() {
        use nfs_world::{
            logic::{EntityRef, Message},
            participants::HostRpc,
            replication::vehicle::{chassis, movement::Sample},
        };
        let connection = HOST_SELECTOR as u8;
        let (mut rivals, mut world, mut registrations, _) =
            crate::rival_content::population::tests::fixture(connection);
        let ids = crate::rival_content::population::tests::spawn(
            &mut rivals,
            &mut world,
            &mut registrations,
            connection,
        )
        .spawned
        .unwrap();
        let key = crate::traffic_content::population::RIVAL_KEY_START;
        let before = world.ai_vehicle_physics(connection, 100, key).unwrap();
        let mut motion = before.decode([0.; 3]).unwrap();
        motion.identity = 100f64.to_bits();
        motion.position[0] += 10.;
        motion.velocity = [5., 0., 0.];
        let sample = Sample {
            physics: motion
                .encode([0.; 3], &chassis::Controls::new(4).unwrap())
                .unwrap(),
            flag: false,
        };
        let (header, body) = sample.encode().unwrap();
        let mut listener = PlayerListener::new(100);
        listener.players = world;
        listener.rival_population = Some(rivals);
        assert!(
            listener
                .rival_glass_owner(&listener.players, ids.vehicle, 1)
                .is_none()
        );
        assert!(
            listener
                .rival_glass_owner(&listener.players, ids.actor, 0)
                .is_none()
        );
        listener.persona = 200;
        assert!(
            listener
                .rival_glass_owner(&listener.players, ids.vehicle, 0)
                .is_none()
        );
        listener.persona = 100;
        let make_frame = |sequence, foreign| {
            let mut events = [28_404_286, 14_703_462, 21_578_436]
                .map(|event| {
                    Message::Reached {
                        event,
                        target: EntityRef {
                            ghost: ids.vehicle,
                            entity: 2,
                        },
                        player: 0,
                    }
                    .encode()
                    .unwrap()
                })
                .to_vec();
            if foreign {
                // A malformed logic body: the whole frame is refused. (A
                // well-formed report on an unowned object is consumed
                // instead, E1252.)
                let mut malformed = nfs_world::bits::BitWriter::new();
                malformed.put(1, 3);
                events.push(malformed);
            }
            let messages = frame::Builder::new().messages(
                None,
                vec![frame::Group {
                    channel: 0,
                    sequence: Some(sequence),
                    messages: events
                        .iter()
                        .map(|b| frame::Message::Opaque {
                            index: 82,
                            body: b.span(),
                        })
                        .collect(),
                }],
            );
            let mut wire = nfs_world::bits::BitWriter::new();
            wire.put((1 << frame::MESSAGES) | (1 << frame::MOVEMENT), 6);
            messages.append(&mut wire).unwrap();
            wire.put_span(header.span())
                .put(1, 6)
                .put(ids.vehicle.into(), 16)
                .put(0, 4)
                .put(body.len() as u64, 16)
                .put_span(body.span())
                .align();
            wire
        };
        let deliver = |listener: &mut PlayerListener, wire: &nfs_world::bits::BitWriter| {
            listener.frame(Queued {
                advertised: None,
                frame: 0,
                data: wire.span(),
            })
        };
        // A later malformed event must roll back the earlier valid glass and motion.
        assert!(!deliver(&mut listener, &make_frame(0, true)));
        assert!(listener.glass.state(ids.vehicle).is_none());
        assert_eq!(
            listener
                .players
                .ai_vehicle_physics(connection, 100, key)
                .unwrap(),
            before
        );
        assert!(listener.outbound.rpcs.is_empty());
        let valid = make_frame(0, false);
        listener.outbound.resize_rpcs(
            nfs_world::session::MAX_RPC_QUEUE,
            HostRpc::Event(nfs_world::logic::Fire {
                events: nfs_world::logic::Events::one(7),
                player: Some(3),
                target: EntityRef {
                    ghost: ids.vehicle,
                    entity: 2,
                },
            }),
        );
        assert!(!deliver(&mut listener, &valid));
        assert!(listener.glass.state(ids.vehicle).is_none());
        assert_eq!(
            listener
                .players
                .ai_vehicle_physics(connection, 100, key)
                .unwrap(),
            before
        );
        listener.outbound.rpcs.clear();
        assert!(deliver(&mut listener, &valid));
        assert_eq!(
            listener
                .players
                .ai_vehicle_physics(connection, 100, key)
                .unwrap(),
            sample.physics
        );
        assert_eq!(
            listener.glass.state(ids.vehicle),
            Some(&[Some(crate::glass::Condition::BelowThreshold); 3])
        );
        assert_eq!(
            listener
                .outbound
                .rpcs
                .iter()
                .filter_map(|rpc| match rpc {
                    HostRpc::Event(fire) => Some((fire.event(), fire.player, fire.target)),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            [7, 9, 11].map(|event| (
                event,
                Some(3),
                EntityRef {
                    ghost: ids.vehicle,
                    entity: 2
                }
            ))
        );
        assert!(listener.world_cars.is_empty() && listener.pending_spawns.is_empty());
        listener.outbound.sections.clear();
        listener.outbound.rpcs.clear();
        assert!(deliver(&mut listener, &valid));
        assert!(listener.outbound.rpcs.is_empty());
        // A new report fires again; retirement immediately revokes event authority.
        assert!(deliver(&mut listener, &make_frame(3, false)));
        assert_eq!(listener.outbound.rpcs.len(), 3);
        listener
            .players
            .remove_ai_vehicle(connection, 100, key)
            .unwrap();
        assert!(
            listener
                .rival_glass_owner(&listener.players, ids.vehicle, 0)
                .is_none()
        );
    }

    #[test]
    fn accepted_ai_movement_notifies_scoring_between_echoes_and_rolls_back_with_frame() {
        crate::net::players::test_wire::with_native_padding(|| {
            use nfs_world::bits::BitWriter;
            use nfs_world::replication::vehicle::movement::Sample;
            let connection = HOST_SELECTOR as u8;
            let (mut rivals, mut world, mut registrations, _) =
                crate::rival_content::population::tests::fixture(connection);
            let ids = crate::rival_content::population::tests::spawn(
                &mut rivals,
                &mut world,
                &mut registrations,
                connection,
            )
            .spawned
            .unwrap();
            let mut listener = PlayerListener::new(100);
            listener.players = world;
            listener.rival_population = Some(rivals);
            let key = listener.delegated_ai(&listener.players)[&ids.vehicle];
            let initial = listener
                .players
                .ai_vehicle_physics(connection, 100, key)
                .unwrap();
            let wire = |revision, seconds: f64| {
                let mut physics = initial.clone();
                let clock = seconds.to_bits();
                physics.identity_words = [(clock >> 32) as u32, clock as u32, revision];
                let (header, body) = Sample {
                    physics,
                    flag: false,
                }
                .encode()
                .unwrap();
                let mut frame = BitWriter::new();
                frame
                    .put(1 << frame::MOVEMENT, 6)
                    .put_span(header.span())
                    .put(1, 6)
                    .put(ids.vehicle.into(), 16)
                    .put(0, 4)
                    .put(body.len() as u64, 16)
                    .put_span(body.span())
                    .align();
                frame
            };
            let mut retained = initial.clone();
            for (revision, now, seconds, accepted, echo) in [
                (1, 100, 5.0, true, true),
                (2, 120, 5.02, true, false),
                (2, 140, 99.0, false, false),
                (1, 160, 98.0, false, false),
                (3, 180, 5.08, true, false),
                (4, 200, 5.1, true, true),
            ] {
                listener.world_ms = now;
                let packet = wire(revision, seconds);
                assert!(listener.frame(Queued {
                    advertised: None,
                    frame: now as u16,
                    data: packet.span()
                }));
                assert_eq!(
                    std::mem::take(&mut listener.scoring_state.reported),
                    if accepted {
                        BTreeSet::from([ids.vehicle])
                    } else {
                        BTreeSet::new()
                    },
                    "AI scoring notification at {now}ms"
                );
                if accepted {
                    let clock = seconds.to_bits();
                    retained.identity_words = [(clock >> 32) as u32, clock as u32, revision];
                }
                assert_eq!(
                    listener
                        .players
                        .ai_vehicle_physics(connection, 100, key)
                        .unwrap(),
                    retained
                );
                assert_eq!(!listener.outbound.sections.is_empty(), echo);
                listener.outbound.sections.clear();
            }
            listener.world_ms = 300;
            let packet = wire(5, 5.2);
            let before = listener.players.objects().snapshot();
            listener
                .outbound
                .resize_sections(MAX_PENDING, returning::empty_section());
            assert!(!listener.frame(Queued {
                advertised: None,
                frame: 300,
                data: packet.span()
            }));
            assert_eq!(listener.players.objects().snapshot(), before);
            assert!(listener.scoring_state.reported.is_empty());
            listener.outbound.sections.clear();
            assert!(listener.frame(Queued {
                advertised: None,
                frame: 300,
                data: packet.span()
            }));
            assert_eq!(
                std::mem::take(&mut listener.scoring_state.reported),
                BTreeSet::from([ids.vehicle])
            );
            listener.outbound.sections.clear();
            // Retirement revokes delegation immediately. A repeated old input
            // cannot leave a scoring notification for the deleted car.
            listener
                .players
                .remove_ai_vehicle(connection, 100, key)
                .unwrap();
            assert!(listener.frame(Queued {
                advertised: None,
                frame: 301,
                data: packet.span()
            }));
            assert!(listener.scoring_state.reported.is_empty());
        });
    }

    #[test]
    fn mixed_traffic_and_rival_reports_keep_both_delegations_and_echo_clocks() {
        use nfs_world::replication::vehicle::{chassis, movement::Sample};
        let connection = HOST_SELECTOR as u8;
        let (mut rivals, mut world, mut registrations, _) =
            crate::rival_content::population::tests::fixture(connection);
        let rival = crate::rival_content::population::tests::spawn(
            &mut rivals,
            &mut world,
            &mut registrations,
            connection,
        )
        .spawned
        .unwrap();
        let (mut traffic, _, content) =
            crate::traffic_content::population::tests::fixture_with(connection);
        let ambient = crate::traffic_content::population::tests::spawn(
            &mut traffic,
            &mut world,
            &content,
            connection,
        )
        .spawned
        .unwrap();
        let mut listener = PlayerListener::new(100);
        listener.players = world;
        listener.traffic_population = Some(traffic);
        listener.rival_population = Some(rivals);
        let ids = [ambient.vehicle, rival.vehicle];
        assert_eq!(listener.movement_objects(), ids.into_iter().collect());
        let delegated = listener.delegated_ai(&listener.players);
        assert_eq!(delegated[&ids[0]], 1);
        assert_eq!(
            delegated[&ids[1]],
            crate::traffic_content::population::RIVAL_KEY_START
        );
        for (step, now, echo) in [(0, 100, true), (1, 120, false), (2, 200, true)] {
            let samples = ids.map(|id| {
                let mut motion = listener
                    .players
                    .ai_vehicle_physics(connection, 100, delegated[&id])
                    .unwrap()
                    .decode([0.; 3])
                    .unwrap();
                motion.identity = (100. + step as f64 * 0.1).to_bits();
                motion.revision = 3000 + step * 3;
                motion.position[0] += 1.;
                motion.velocity = [5., 0., 0.];
                Sample {
                    physics: motion
                        .encode([0.; 3], &chassis::Controls::new(4).unwrap())
                        .unwrap(),
                    flag: false,
                }
            });
            let encoded = samples.each_ref().map(|sample| sample.encode().unwrap());
            assert_eq!(encoded[0].0, encoded[1].0);
            let movement = frame::Movement {
                header: Some(encoded[0].0.span()),
                records: ids
                    .into_iter()
                    .zip(&encoded)
                    .map(|(id, (_, body))| frame::MovementRecord {
                        id,
                        component: 0,
                        data: body.span(),
                    })
                    .collect(),
            };
            let before = listener.players.objects().snapshot();
            let mut wrong_key = delegated.clone();
            wrong_key.insert(ids[1], delegated[&ids[0]]);
            for (c, p, cars) in [
                (connection + 1, 100, &delegated),
                (connection, 101, &delegated),
                (connection, 100, &wrong_key),
            ] {
                assert!(listener.traffic_reports.receive_ai_with_accepted(
                    &mut listener.players, c, p, &movement, cars, now,
                ).is_err());
                assert_eq!(listener.players.objects().snapshot(), before);
            }
            let received = listener
                .traffic_reports
                .receive_ai_with_accepted(
                    &mut listener.players,
                    connection,
                    100,
                    &movement,
                    &delegated,
                    now,
                )
                .unwrap();
            assert_eq!(
                received.accepted.iter().copied().collect::<BTreeSet<_>>(),
                ids.into_iter().collect()
            );
            let echoes = received.echoes;
            assert_eq!(
                echoes
                    .iter()
                    .map(|r| r.id)
                    .filter(|id| ids.contains(id))
                    .collect::<BTreeSet<_>>(),
                if echo {
                    ids.into_iter().collect()
                } else {
                    BTreeSet::new()
                }
            );
            // Only each car's first report releases its actor's held control.
            let actors = [ambient.actor, rival.actor];
            let released: BTreeSet<_> = echoes
                .iter()
                .filter(|r| !ids.contains(&r.id))
                .map(|r| r.id)
                .collect();
            assert_eq!(
                released,
                if step == 0 {
                    actors.into_iter().collect()
                } else {
                    BTreeSet::new()
                }
            );
            for (id, sample) in ids.into_iter().zip(samples) {
                assert_eq!(
                    listener
                        .players
                        .ai_vehicle_physics(connection, 100, delegated[&id])
                        .unwrap(),
                    sample.physics
                );
            }
            let repeated = listener
                .traffic_reports
                .receive_ai_with_accepted(
                    &mut listener.players,
                    connection,
                    100,
                    &movement,
                    &delegated,
                    now,
                )
                .unwrap();
            assert!(repeated.accepted.is_empty() && repeated.echoes.is_empty());
        }
    }
    /// Glass signals on a traffic car (and so on the traffic stand-in cops)
    /// have an owner: the official host answers them like a rival's (the
    /// ref-MRO decode answers traffic car 656's triple with Fire 11/9/7;
    /// drag ep2's 15 police-vehicle signals are on traffic Crown
    /// Victorias). Only the sender's own slot resolves, as for rivals.
    #[test]
    fn traffic_cars_own_their_glass_signals() {
        let connection = HOST_SELECTOR as u8;
        let (mut traffic, mut world, content) =
            crate::traffic_content::population::tests::fixture_with(connection);
        let car = crate::traffic_content::population::tests::spawn(
            &mut traffic,
            &mut world,
            &content,
            connection,
        )
        .spawned
        .unwrap();
        let mut listener = PlayerListener::new(100);
        listener.players = world;
        listener.traffic_population = Some(traffic);
        let owner = listener
            .rival_glass_owner(&listener.players, car.vehicle, 0)
            .expect("a traffic car's glass has an owner");
        assert_eq!(
            (owner.vehicle, owner.participant),
            (car.vehicle, car.participant)
        );
        assert!(
            listener
                .rival_glass_owner(&listener.players, car.actor, 0)
                .is_none()
        );
        assert!(
            listener
                .rival_glass_owner(&listener.players, car.vehicle, 1)
                .is_none()
        );
    }

    #[test]
    fn backpressure_preserves_rivals_and_disable_retires_in_wire_order() {
        let (mut rivals, mut world, mut registrations, messages) =
            crate::rival_content::population::tests::fixture(HOST_SELECTOR as u8);
        crate::rival_content::population::tests::spawn(
            &mut rivals,
            &mut world,
            &mut registrations,
            HOST_SELECTOR as u8,
        );
        let mut population = Population::new(&messages).unwrap();
        let before = population.registrations().clone();
        population
            .update_registrations(&before, registrations)
            .unwrap();
        let mut listener = PlayerListener::new(100);
        listener.players = world;
        listener.rival_population = Some(rivals);
        listener.population = Some(population);
        assert_eq!(listener.movement_objects().len(), 1);
        listener.session_backlog = 2;
        assert!(listener.disable_rivals());
        assert!(!listener.disable_rivals());
        listener.advance_rivals(1).unwrap();
        assert_eq!(listener.rival_population.as_ref().unwrap().count(), 1);
        assert!(listener.outbound.entries.is_empty());
        listener.session_backlog = 0;
        listener.advance_rivals(2).unwrap();
        assert!(listener.movement_objects().is_empty());
        assert_eq!(listener.outbound.entries.len(), 3);
        let (section, calls) = &listener.outbound.entries[0];
        assert!(section.records.is_empty() && section.deleted.is_empty());
        assert!(
            matches!(calls.as_slice(), [nfs_world::participants::HostRpc::Participant(call), nfs_world::participants::HostRpc::WorldActivation(untrack)] if call.call == nfs_world::participants::Call::Leave && untrack.call == nfs_world::world_activation::Call::StreamedParticipantLeave)
        );
        let (detach, calls) = &listener.outbound.entries[1];
        assert!(calls.is_empty() && detach.deleted.is_empty());
        assert_eq!(detach.records.len(), 2);
        let (delete, calls) = &listener.outbound.entries[2];
        assert!(calls.is_empty() && delete.records.is_empty());
        assert_eq!(delete.deleted.len(), 4);
    }

    /// police-r13 fix run (won-outlaw-01-stage, world 575.3 s): rival 902,
    /// soft-chased by cop 1001, retired with its car out of every view while
    /// the cop's ChaseTargetGoal still named it; the world refused the
    /// participant's deletion (UnknownObject) and the rivals were disabled
    /// for the session. A soft-chased rival now stays until the chase ends.
    #[test]
    fn a_soft_chased_rival_is_kept_until_the_chase_ends() {
        let connection = HOST_SELECTOR as u8;
        let (mut rivals, mut world, mut registrations, messages) =
            crate::rival_content::population::tests::fixture(connection);
        let ids = crate::rival_content::population::tests::spawn(
            &mut rivals,
            &mut world,
            &mut registrations,
            connection,
        )
        .spawned
        .unwrap();
        let mut population = Population::new(&messages).unwrap();
        let before = population.registrations().clone();
        population
            .update_registrations(&before, registrations)
            .unwrap();
        let mut listener = PlayerListener::new(100);
        listener.players = world;
        listener.rival_population = Some(rivals);
        listener.population = Some(population);
        assert!(listener.grant_soft_chase(7, ids.participant));
        // No human: an unchased rival retires here (the test above).
        listener.advance_rivals(2).unwrap();
        assert_eq!(listener.rival_population.as_ref().unwrap().count(), 1);
        assert!(
            listener
                .players
                .owns_ai_participant(connection, 100, ids.participant)
        );
        // The chase over (the cop left), the rival retires.
        listener.drop_dispatch_cop(7);
        listener.outbound.entries.clear();
        listener.pending_content.clear();
        listener.advance_rivals(3).unwrap();
        assert!(
            !listener
                .players
                .owns_ai_participant(connection, 100, ids.participant)
        );
    }

    /// RECORDED INPUT, replay only (`rival_content::recorded`): the car a
    /// recording's host holds exists for the client and for a cop's tail
    /// request (the grant behind Cops selector 11 method 0) with no player
    /// near and no region asking for the racer; once the recording drops
    /// it the car goes, and the racer follows when the chase ends. No
    /// behaviour spec: no client can reach this input.
    #[test]
    fn a_recorded_rival_car_is_there_for_a_cop_to_tail() {
        let connection = HOST_SELECTOR as u8;
        let (mut rivals, world, registrations, messages) =
            crate::rival_content::population::tests::fixture(connection);
        let words = crate::rival_content::population::tests::own_persona(&mut rivals, 0);
        let mut population = Population::new(&messages).unwrap();
        let before = population.registrations().clone();
        population
            .update_registrations(&before, registrations)
            .unwrap();
        let mut listener = PlayerListener::new(100);
        listener.players = world;
        listener.rival_population = Some(rivals);
        listener.population = Some(population);
        // The own rules activate nobody: there is no player.
        listener.advance_rivals(50).unwrap();
        assert_eq!(listener.rival_population.as_ref().unwrap().count(), 0);
        let car = crate::rival_content::recorded::Car {
            words,
            position: [600., 0., 2.],
            sample: None,
        };
        listener.set_recorded_rivals(vec![car]);
        listener.advance_rivals(100).unwrap();
        let cars = |listener: &PlayerListener| {
            listener.rival_population.as_ref().unwrap().delegated(
                &listener.players,
                connection,
                100,
            )
        };
        assert_eq!(cars(&listener).len(), 1);
        // The server's own account of the held car, for the replay's report.
        let [holding] = listener.recorded_rivals_held()[..] else {
            panic!("one holding")
        };
        assert_eq!((holding.words, holding.placed), (words, Some(true)));
        assert_eq!(
            holding.vehicle,
            cars(&listener).keys().next().copied(),
            "{holding:?}"
        );
        let [(racer, at)] = listener
            .rival_population
            .as_ref()
            .unwrap()
            .locations(&listener.players, connection, 100)
            .unwrap()[..]
        else {
            panic!("one held racer")
        };
        assert!(
            (at[0] - 600.).abs() < 1. && (at[2] - 2.).abs() < 1.,
            "{at:?}"
        );
        assert!(listener.grant_soft_chase(7, racer));
        assert_eq!(holding.participant, Some(racer));
        // Held: later advances keep the car.
        listener.advance_rivals(150).unwrap();
        assert_eq!(cars(&listener).len(), 1);
        // The recording's deletion row: the car goes; the chased racer stays.
        listener.set_recorded_rivals(vec![]);
        listener.outbound.entries.clear();
        listener.pending_content.clear();
        listener.advance_rivals(200).unwrap();
        assert!(cars(&listener).is_empty());
        assert!(listener.recorded_rivals_held().is_empty());
        assert!(listener.players.owns_ai_participant(connection, 100, racer));
        listener.drop_dispatch_cop(7);
        listener.outbound.entries.clear();
        listener.pending_content.clear();
        listener.advance_rivals(250).unwrap();
        assert!(!listener.players.owns_ai_participant(connection, 100, racer));
    }

    /// RECORDED INPUT, replay only (`rival_content::recorded`): a cop's
    /// tail on a held car lasts while the car's recorded samples keep it
    /// within S4's 800 m of the cop, whatever the client reports for the
    /// car between two passes and also on a pass whose rival advance
    /// waits for queued entries; it ends at the recorded deletion, when
    /// the car is gone. Distances as in drag ep4 (police-r7 raw pose
    /// extract): officer 5147 and car 6799 were 35 to 184 m apart from
    /// +1291.5 s to +1327.4 s, the car's deletion row 143776 is at
    /// +1327.509 s; without the samples this server's own car stood
    /// 800.283 m away (lane rival2) and the tail ended there. No behaviour
    /// spec: no client can reach this input.
    #[test]
    fn a_tail_on_a_recorded_car_lasts_to_its_recorded_deletion() {
        use nfs_world::replication::vehicle::chassis;
        let connection = HOST_SELECTOR as u8;
        let (mut rivals, world, registrations, messages) =
            crate::rival_content::population::tests::fixture(connection);
        let words = crate::rival_content::population::tests::own_persona(&mut rivals, 0);
        let mut population = Population::new(&messages).unwrap();
        let before = population.registrations().clone();
        population
            .update_registrations(&before, registrations)
            .unwrap();
        let mut listener = PlayerListener::new(100);
        listener.players = world;
        listener.rival_population = Some(rivals);
        listener.population = Some(population);
        listener.advance_rivals(50).unwrap();
        let cop_at = [700., 0., 2.];
        let car = |metres: f32| crate::rival_content::recorded::Car {
            words,
            position: [600., 0., 2.],
            sample: Some(crate::rival_content::recorded::Sample {
                position: [cop_at[0] - metres, 0., 2.],
                quaternion: [0., 0., 0., 1.],
                velocity: [3.75, 0., 0.],
                angular_velocity: [0.; 3],
            }),
        };
        listener.set_recorded_rivals(vec![car(100.)]);
        listener.advance_rivals(100).unwrap();
        let (&vehicle, &key) = listener
            .rival_population
            .as_ref()
            .unwrap()
            .delegated(&listener.players, connection, 100)
            .iter()
            .next()
            .unwrap();
        let racers = listener.ai_racers(&listener.players);
        let (racer, _) = racers[&vehicle];
        assert!(listener.grant_soft_chase(7, racer));
        let release = |listener: &mut PlayerListener| {
            let racers: BTreeMap<u16, [f32; 3]> = listener
                .ai_racers(&listener.players)
                .values()
                .copied()
                .collect();
            let at = racers.get(&racer).copied();
            (listener.release_soft_chases(cop_at), at)
        };
        // The entries of the hand-over stay queued: the rival advance of
        // the next passes waits, the samples are written all the same.
        assert!(listener.ai_busy());
        let mut now = 100;
        for pass in 0..40u16 {
            now += 50;
            // What the client reports for the car it drives: 900 m away.
            let client = chassis::Motion {
                identity: 100f64.to_bits(),
                revision: 2 + u32::from(pass),
                position: [cop_at[0] - 900., 0., 2.],
                quaternion: [0., 0., 0., 1.],
                velocity: [0.; 3],
                angular_velocity: [0.; 3],
            }
            .encode([0.; 3], &chassis::Controls::new(4).unwrap())
            .unwrap();
            listener
                .players
                .set_ai_vehicle_physics(connection, 100, key, client)
                .unwrap();
            let metres = 35. + f32::from(pass) * 3.75;
            listener.set_recorded_rivals(vec![car(metres)]);
            listener.advance_rivals(now).unwrap();
            let (released, at) = release(&mut listener);
            assert_eq!(at, Some([cop_at[0] - metres, 0., 2.]), "pass {pass}");
            assert!(released.is_empty(), "pass {pass}: {released:?}");
        }
        let [holding] = listener.recorded_rivals_held()[..] else {
            panic!("one holding")
        };
        assert_eq!(
            (holding.samples, holding.samples_unwritten, holding.vehicle),
            (41, 0, Some(vehicle))
        );
        // The recorded deletion row: the car goes, and with it the tail.
        listener.set_recorded_rivals(vec![]);
        listener.outbound.entries.clear();
        listener.pending_content.clear();
        listener.advance_rivals(now + 50).unwrap();
        let (released, at) = release(&mut listener);
        assert_eq!((released, at), (vec![7], None));
        assert!(listener.soft_chase_targets().is_empty());
    }

    #[test]
    fn rival_map_waits_for_queued_rival_entries() {
        let connection = HOST_SELECTOR as u8;
        let (mut rivals, mut world, mut registrations, _) =
            crate::rival_content::population::tests::fixture(connection);
        let ids = crate::rival_content::population::tests::spawn(
            &mut rivals,
            &mut world,
            &mut registrations,
            connection,
        )
        .spawned
        .unwrap();
        let mut listener = PlayerListener::new(100);
        assert_eq!(
            listener.rival_map(&world, &listener.intro_modes),
            Ok(Some(vec![]))
        );
        listener.rival_population = Some(rivals);
        // A client frame may be handled before the creation entries drain;
        // frame records would then reach the client ahead of the participant.
        listener
            .outbound
            .push_entry((returning::empty_section(), Vec::new()));
        assert_eq!(listener.rival_map(&world, &listener.intro_modes), Ok(None));
        listener.outbound.entries.clear();
        let entries = listener
            .rival_map(&world, &listener.intro_modes)
            .unwrap()
            .unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, ids.participant);
    }
}
