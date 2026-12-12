// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::traffic_content::population::{Focus, Input};
use nfs_world::participants::Stage;

/// The world tick on which the time-driven state advances (the world loop's
/// tick; the rival cohort rotates on the same grid).
pub(super) const WORLD_TICK_MS: u64 = crate::rival_content::population::COHORT_TICK_MS;
/// Ticks caught up at most in one go: 30 s of world time.
const MAX_TICK_CATCH_UP: u64 = 600;

pub(super) fn ai_departures(
    calls: &[nfs_world::participants::HostRpc],
) -> Vec<(Section, Vec<nfs_world::participants::HostRpc>)> {
    // The reliable message group permits at most fifteen calls. Keep each
    // Leave ahead of every detach/deletion even when the whole population retires.
    calls
        .chunks(15)
        .map(|chunk| (returning::empty_section(), chunk.to_vec()))
        .collect()
}

/// The outbound entries of one AI population change: the records in raw
/// sections (absolute world coordinates), each Leave ahead of them
/// (`ai_departures`), and last the deletions with the manager calls, which
/// follow every preceding creation section.
pub(super) fn ai_entries(
    records: Vec<replication::Record>,
    leave: &[nfs_world::participants::HostRpc],
    calls: Vec<nfs_world::participants::HostRpc>,
    deleted: Vec<u16>,
) -> Result<Vec<(Section, Vec<nfs_world::participants::HostRpc>)>, replication::Error> {
    let mut entries: Vec<_> =
        split_scenes(records, nfs_world::application::OUTBOUND_FRAME_BITS - 104)?
            .into_iter()
            .map(|mut section| {
                // Traffic motion is encoded in absolute world coordinates.
                // Reserve the larger raw setup before splitting. An explicit
                // origin also permits bounded co-publication
                // with player chassis updates at the session edge.
                section.setup = Some(Setup::RawEscape([0; 3]));
                (section, Vec::new())
            })
            .collect();
    entries.splice(0..0, ai_departures(leave));
    // Manager RPCs reference newly created ghosts. queue_replication_after
    // orders them after all preceding creation sections; deletions likewise
    // follow the relation-clearing updates instead of preceding them on wire.
    // A frame carries at most `CHUNKS_PER_FRAME` calls (the session refuses
    // more and closes the world), so a longer run of calls goes in
    // consecutive entries, in order, the deletions with the last (a
    // pursuit re-spot with three cops sends 17: lane-wire run-w1; the
    // official host spreads such a walk over two or three frames, drag ep2
    // rows 44145-44156).
    if !calls.is_empty() || !deleted.is_empty() {
        let mut groups: Vec<Vec<nfs_world::participants::HostRpc>> = calls
            .chunks(nfs_world::frame::CHUNKS_PER_FRAME)
            .map(<[_]>::to_vec)
            .collect();
        if groups.is_empty() {
            groups.push(Vec::new());
        }
        let last = groups.len() - 1;
        for (n, group) in groups.into_iter().enumerate() {
            let mut section = returning::empty_section();
            if n == last {
                section.deleted = deleted.clone();
            }
            entries.push((section, group));
        }
    }
    Ok(entries)
}

impl PlayerListener {
    pub(super) fn ai_busy(&self) -> bool {
        !self.outbound.entries.is_empty()
            || !self.outbound.sections.is_empty()
            || !self.outbound.rpcs.is_empty()
            || !self.pending_content.is_empty()
            || self.session_backlog > 1
    }
    pub(super) fn ai_focus(&self) -> Result<Vec<Focus>, replication::Error> {
        let mut focus = Vec::new();
        let arriving: BTreeSet<_> = self.event_state.restart_arrivals().collect();
        // A race Restart's car is still in free roam from the choice until
        // its relocation begins, but it is no focus: the choice cleared the
        // world's AI cars (`restart::clear_world_ai`) and none is created
        // before the destination (E994: no vehicle created between the
        // request at row 6997 and the teleport at row 7197; the first ones
        // at row 7585, after the arrival's Completed at row 7573).
        let leaving: BTreeSet<_> = self.event_state.restart_leaving().collect();
        let participants: BTreeSet<_> = self
            .world_cars
            .values()
            .filter_map(|(owner, ready)| ready.then_some(*owner))
            .collect();
        for participant in participants {
            if leaving.contains(&participant) {
                continue;
            }
            match self.participants.stage(participant) {
                // Crashing suspends driving presentation, but the car remains
                // in the world. Keep it as a focus for traffic and rivals.
                Some(Stage::Crashing) => {}
                Some(Stage::FreeRoam | Stage::ReturnPrompted)
                    if self.free_roam_presented.contains(&participant) => {}
                _ if arriving.contains(&participant) => {}
                _ => continue,
            }
            let Some(car) = self.ready_world_car(participant) else {
                continue;
            };
            focus.push(self.car_focus(participant, car)?);
        }
        Ok(focus)
    }
    fn ready_world_car(&self, participant: u16) -> Option<u16> {
        self.world_cars
            .iter()
            .find(|(_, (owner, ready))| *owner == participant && *ready)
            .map(|(&car, _)| car)
    }
    fn car_focus(&self, participant: u16, car: u16) -> Result<Focus, replication::Error> {
        let motion = self
            .players
            .vehicle_physics(HOST_SELECTOR as u8, self.persona, car)?
            .decode([0.; 3])?;
        Ok(Focus {
            id: participant,
            position: motion.position,
            velocity: motion.velocity,
            forward: replication::vehicle::orientation::basis_from_quaternion(motion.quaternion)?
                [2],
        })
    }
    /// The pursued racer's own car for its pursuit while [`Self::ai_focus`]
    /// leaves it out only because its free-roam presentation is pending:
    /// in free roam with its ready world car, not yet (or not again)
    /// presented, and not leaving for a Restart. A crash recovery goes
    /// back to free roam before the world activation presents the driver
    /// again (#409 round 37 join4: a full pass in between); the racer
    /// drives that car meanwhile, and the escape and cooldown updates
    /// measure the cops against it (`pursuit::host`, from the racer's
    /// vehicle). Without it the host kept the distances of the last pose
    /// it was given (lane copdist: a racer relocated 400 m from a seeing
    /// cop at the recovery stayed hidden-time full until the
    /// presentation).
    pub(super) fn pursued_car_focus(&self, participant: u16) -> Option<Focus> {
        if self.free_roam_presented.contains(&participant)
            || self.event_state.restart_leaving().any(|p| p == participant)
            || !matches!(
                self.participants.stage(participant),
                Some(Stage::FreeRoam | Stage::ReturnPrompted)
            )
        {
            return None;
        }
        let car = self.ready_world_car(participant)?;
        self.car_focus(participant, car).ok()
    }
    /// The next world tick at or before `now` that the time-driven state has
    /// not advanced to, and records it as done. Ticks lie on the world
    /// clock's 50 ms grid from the first call; after a gap longer than
    /// [`MAX_TICK_CATCH_UP`] ticks the grid resumes at `now` (the same rule
    /// live and in a replay).
    pub(in crate::net) fn next_world_tick(&mut self, now: u64) -> Option<u64> {
        let floor = now / WORLD_TICK_MS * WORLD_TICK_MS;
        let due = match self.world_tick {
            None => floor,
            Some(last) if floor.saturating_sub(last) > MAX_TICK_CATCH_UP * WORLD_TICK_MS => floor,
            Some(last) => last + WORLD_TICK_MS,
        };
        (due <= now).then(|| {
            self.world_tick = Some(due);
            due
        })
    }
    pub(in crate::net) fn advance_traffic(
        &mut self,
        now_ms: u64,
    ) -> Result<(), replication::Error> {
        if self.ai_busy() || self.traffic_content.is_none() || self.traffic_population.is_none() {
            return Ok(());
        }
        let instance = self.pursuit_patrol_instance();
        self.advance_traffic_instance(now_ms, instance)
    }

    fn advance_traffic_instance(
        &mut self,
        now_ms: u64,
        instance: Option<(
            u16,
            u32,
            std::sync::Arc<nfs_content::pursuit::instance::EventInstance>,
        )>,
    ) -> Result<(), replication::Error> {
        let focus = if self.traffic_failed {
            vec![]
        } else {
            self.ai_focus()?
        };
        // Without a focus every car retires, the pursuit's cops too: the
        // pursuit goes first (`abandon_pursuit`).
        if focus.is_empty() {
            self.abandon_pursuit()?;
        }
        let held = self.pursuit_held_cops();
        let humans: Vec<[f32; 3]> = focus.iter().map(|point| point.position).collect();
        let cops: Vec<(u16, [f32; 3])> = self
            .traffic_population
            .as_ref()
            .map(|p| p.cop_motions())
            .unwrap_or_default()
            .into_iter()
            .map(|(cop, at, _)| (cop, at))
            .collect();
        let despawnable = self.pursuit_despawnable_cops(&cops, &humans);
        // The event instance's own dispatch manager and the patrol requests
        // on its patrols (lane-tt020b, `population::InstancePool`).
        let (Some(content), Some(population)) = (&self.traffic_content, &self.traffic_population)
        else {
            return Ok(());
        };
        let mut population = population.clone();
        if self.traffic_failed {
            population.require_driver_for_dispatch();
        }
        population.set_despawnable(despawnable);
        population.set_instance(instance);
        for &(mode, scene, serializer) in &self.pursuit.patrols {
            let forced = population.force_patrol(mode, scene, serializer);
            tracing::info!(scene, serializer, forced, "instance patrol request");
        }
        if now_ms % 1000 < 50 && !cops.is_empty() {
            // Once a world second: each live cop's distance to the nearest
            // human, its pursuit hold and its dispatch entry.
            let rows: Vec<_> = cops
                .iter()
                .map(|&(cop, at)| {
                    let near = humans
                        .iter()
                        .map(|&h| crate::pursuit::dispatch::horizontal(h, at))
                        .fold(f32::INFINITY, f32::min);
                    let entry = self.pursuit_cop_entry(cop).map(|e| (e.state, e.holds));
                    (cop, near.round() as i32, held.contains(&cop), entry)
                })
                .collect();
            let departed = population.departed_cops();
            tracing::debug!(now_ms, ?rows, ?departed, "cop pool state");
        }
        population.hold_cops(held);
        if !population.has_cop_slots()
            && let Some(slots) = self.pursuit_cop_slots()
        {
            population.set_cop_slots(slots);
        }
        population.set_heats(self.pursuit_heats(&focus));
        let mut players = self.players.clone();
        let models = self
            .vehicles
            .as_ref()
            .zip(self.police_items.as_ref())
            .zip(self.population.as_ref())
            .map(|((cars, (catalog, offers)), owner)| {
                crate::traffic_content::population::PoliceVehicles {
                    vehicles: &cars.vehicles,
                    catalog,
                    offers,
                    registrations: owner.registrations(),
                }
            });
        let changes = population.advance_with_models(
            &mut players,
            HOST_SELECTOR as u8,
            self.persona,
            content,
            Input {
                now: now_ms,
                focus: &focus,
                random: [
                    self.ai_random.word(
                        now_ms,
                        crate::seeds::AiStream::TrafficStart,
                        population.count() as u64,
                    ),
                    self.ai_random.word(
                        now_ms,
                        crate::seeds::AiStream::TrafficCar,
                        population.count() as u64,
                    ),
                ],
            },
            models,
        )?;
        let entries = ai_entries(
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
        if let Some((before, after)) = changes.registrations {
            self.population
                .as_mut()
                .ok_or(replication::Error::Shape)?
                .update_registrations(&before, after)?;
        }
        if let Some(ids) = changes.spawned {
            tracing::info!(
                participant = ids.participant,
                actor = ids.actor,
                vehicle = ids.vehicle,
                count = population.count(),
                "owned traffic spawn queued"
            );
        }
        self.players = players;
        self.traffic_population = Some(population);
        self.pursuit.patrols.clear();
        self.pending_content.extend(changes.messages);
        self.queue_entries(entries);
        Ok(())
    }

    pub(in crate::net) fn disable_traffic(&mut self) -> bool {
        // Stop spawning while retaining the normal transactional retirement
        // path on subsequent ticks. Do not strand already published AI cars.
        !std::mem::replace(&mut self.traffic_failed, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    mod police_vehicles;

    /// A run of calls longer than one frame admits goes in consecutive
    /// entries of at most `CHUNKS_PER_FRAME` calls, in order, the deletions
    /// with the last one, and every entry is admitted by the session (the
    /// lane-wire run-w1 re-spot: 17 calls in one entry closed the world).
    // Spec: PUR-WIRE-CAP-001 (partly: asserts 15 calls in the first admitted entry and the remaining two in the second; the test does not send the frames to a client)
    #[test]
    fn calls_past_one_frame_split_into_admitted_entries() {
        use nfs_world::logic::{EntityRef, Events, Fire};
        let fire = |n: u32| {
            nfs_world::participants::HostRpc::Event(Fire {
                target: EntityRef {
                    ghost: 373,
                    entity: n,
                },
                events: Events::new(&[3]).unwrap(),
                player: None,
            })
        };
        let calls: Vec<_> = (0..17).map(fire).collect();
        let entries = ai_entries(Vec::new(), &[], calls.clone(), vec![9]).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].1, calls[..15]);
        assert_eq!(entries[1].1, calls[15..]);
        assert!(entries[0].0.deleted.is_empty());
        assert_eq!(entries[1].0.deleted, [9]);
        for (section, calls) in &entries {
            assert!(entry_admitted(section, calls));
        }
        // One frame's worth stays one entry; deletions alone, one entry.
        assert_eq!(
            ai_entries(Vec::new(), &[], calls[..15].to_vec(), vec![])
                .unwrap()
                .len(),
            1
        );
        let only = ai_entries(Vec::new(), &[], vec![], vec![9]).unwrap();
        assert_eq!((only.len(), only[0].0.deleted.clone()), (1, vec![9]));
    }

    /// The steps depend only on input times: live ticks every 50 ms and a
    /// replay that only sees the inputs with sends run the same steps.
    #[test]
    fn world_ticks_follow_the_world_clock_grid_not_the_loop_passes() {
        let steps = |inputs: &[u64]| {
            let mut listener = PlayerListener::new(100);
            let mut steps = Vec::new();
            for &now in inputs {
                while let Some(tick) = listener.next_world_tick(now) {
                    steps.push((tick, now));
                }
            }
            steps
        };
        // Live: every 50 ms tick (with jitter) plus client datagrams.
        let live = steps(&[
            1_007, 1_033, 1_051, 1_066, 1_099, 1_101, 1_133, 1_149, 1_150, 1_166,
        ]);
        // Replay: the datagrams and the ticks that sent something only.
        let replay = steps(&[1_007, 1_033, 1_066, 1_099, 1_133, 1_150, 1_166]);
        let ticks = |s: &[(u64, u64)]| s.iter().map(|(t, _)| *t).collect::<Vec<_>>();
        assert_eq!(ticks(&live), [1_000, 1_050, 1_100, 1_150]);
        assert_eq!(ticks(&live), ticks(&replay));
        // Every step runs before the first input at or after its tick.
        assert_eq!(live[1], (1_050, 1_051));
        assert_eq!(replay[1], (1_050, 1_066));
        // A long gap resumes the grid instead of replaying every tick.
        let mut listener = PlayerListener::new(100);
        assert_eq!(listener.next_world_tick(1_000), Some(1_000));
        assert_eq!(listener.next_world_tick(1_000), None);
        let far = 1_000 + (MAX_TICK_CATCH_UP + 2) * WORLD_TICK_MS;
        assert_eq!(listener.next_world_tick(far + 7), Some(far));
        assert_eq!(listener.next_world_tick(far + 7), None);
    }

    fn unpublished_traffic() -> (
        PlayerListener,
        nfs_world::session::Host,
        u16,
        nfs_world::replication::vehicle::movement::Sample,
        nfs_world::bits::BitWriter,
    ) {
        use nfs_world::replication::vehicle::{chassis, movement::Sample};
        let connection = HOST_SELECTOR as u8;
        let (mut population, mut world, content) =
            crate::traffic_content::population::tests::fixture_with(connection);
        let mut host = test_wire::session_host();
        for section in split_scenes(
            world.objects().snapshot(),
            nfs_world::application::OUTBOUND_FRAME_BITS,
        )
        .unwrap()
        {
            host.queue_replication(section).unwrap();
        }
        let changes = crate::traffic_content::population::tests::spawn(
            &mut population,
            &mut world,
            &content,
            connection,
        );
        let ids = changes.spawned.unwrap();
        let mut motion = world
            .ai_vehicle_physics(connection, 100, 1)
            .unwrap()
            .decode([0.; 3])
            .unwrap();
        motion.identity = 100f64.to_bits();
        motion.position[0] += 10.;
        motion.velocity = [5., 0., 0.];
        let sample = Sample {
            physics: motion
                .encode([0.; 3], &chassis::Controls::new(4).unwrap())
                .unwrap(),
            flag: false,
        };
        let mut listener = PlayerListener::new(100);
        listener.players = world;
        listener.traffic_population = Some(population);
        // The scheduler has committed its owned state; its creation is still
        // behind the session window when the next client frame arrives.
        let mut entries: Vec<_> = split_scenes(
            changes.records,
            nfs_world::application::OUTBOUND_FRAME_BITS - 104,
        )
        .unwrap()
        .into_iter()
        .map(|mut section| {
            section.setup = Some(Setup::RawEscape([0; 3]));
            (section, Vec::new())
        })
        .collect();
        entries.push((returning::empty_section(), changes.calls));
        listener.queue_entries(entries);
        let (header, body) = sample.encode().unwrap();
        let mut wire = nfs_world::bits::BitWriter::new();
        wire.put(1 << frame::MOVEMENT, 6)
            .put_span(header.span())
            .put(1, 6)
            .put(ids.vehicle.into(), 16)
            .put(0, 4)
            .put(body.len() as u64, 16)
            .put_span(body.span())
            .align();
        (listener, host, ids.vehicle, sample, wire)
    }

    #[test]
    fn client_motion_cannot_overtake_queued_traffic_creation() {
        let (mut listener, mut host, _, sample, wire) = unpublished_traffic();
        assert!(listener.frame(Queued {
            advertised: None,
            frame: 0,
            data: wire.span()
        }));
        assert_eq!(
            listener
                .players
                .ai_vehicle_physics(HOST_SELECTOR as u8, 100, 1)
                .unwrap(),
            sample.physics
        );
        test_wire::flush(&mut listener, &mut host).unwrap();
        assert!(listener.outbound.sections.is_empty() && listener.outbound.entries.is_empty());
    }

    #[test]
    fn unpublished_traffic_backpressure_rolls_back_and_retry_keeps_creation_first() {
        let (mut listener, mut host, _, sample, wire) = unpublished_traffic();
        let queued = listener.outbound.entries.clone();
        let before = listener.players.objects().snapshot();
        // The frame's motion takes a section slot behind the queued
        // creation (it no longer becomes an entry), so a full section queue
        // refuses it.
        listener
            .outbound
            .resize_sections(MAX_PENDING, returning::empty_section());
        let blocked = listener.outbound.sections.clone();
        assert!(!listener.frame(Queued {
            advertised: None,
            frame: 0,
            data: wire.span()
        }));
        assert_eq!(listener.players.objects().snapshot(), before);
        assert_eq!(listener.outbound.sections, blocked);
        assert_eq!(listener.outbound.entries, queued);
        assert!(listener.outbound.rpcs.is_empty());
        listener.outbound.sections.clear();
        assert!(listener.frame(Queued {
            advertised: None,
            frame: 0,
            data: wire.span()
        }));
        assert_eq!(listener.outbound.entries, queued);
        assert!(!listener.outbound.sections.is_empty());
        assert!(
            matches!(
                listener.outbound.lane_head(),
                Some(crate::net::players::outbound::LaneHead::Entry(_))
            ),
            "the creation leaves first"
        );
        test_wire::flush(&mut listener, &mut host).unwrap();
        // A repeated sample after publication follows the ordinary queue path.
        assert!(listener.frame(Queued {
            advertised: None,
            frame: 0,
            data: wire.span()
        }));
        test_wire::flush(&mut listener, &mut host).unwrap();
        assert_eq!(
            listener
                .players
                .ai_vehicle_physics(HOST_SELECTOR as u8, 100, 1)
                .unwrap(),
            sample.physics
        );
        assert!(listener.outbound.sections.is_empty() && listener.outbound.entries.is_empty());
    }

    #[test]
    fn older_notifications_stay_ahead_of_queued_deletion() {
        use nfs_world::{
            logic::{EntityRef, Fire},
            participants::HostRpc,
        };
        let (mut listener, mut host, car, _, _) = unpublished_traffic();
        test_wire::flush(&mut listener, &mut host).unwrap();
        let older = HostRpc::Event(Fire {
            events: nfs_world::logic::Events::one(7),
            player: Some(0),
            target: EntityRef {
                ghost: car,
                entity: 1,
            },
        });
        listener.outbound.push_rpc(older);
        let mut deletion = returning::empty_section();
        deletion.deleted.push(car);
        listener.queue_entries([(deletion, Vec::new())]);
        let mut empty = nfs_world::bits::BitWriter::new();
        empty.put(0, 6).align();
        assert!(listener.frame(Queued {
            advertised: None,
            frame: 0,
            data: empty.span()
        }));
        assert_eq!(listener.outbound.rpcs.front(), Some(&older));
        test_wire::flush(&mut listener, &mut host).unwrap();
        assert!(listener.outbound.rpcs.is_empty() && listener.outbound.entries.is_empty());
    }

    #[test]
    fn full_population_departures_fit_reliable_groups_and_frame_budget() {
        use nfs_world::participants::{Call, Endpoint, HostRpc, Notification};
        let calls: Vec<_> = (1..=nfs_world::replication::players::ai::MAX_AI)
            .map(|n| {
                HostRpc::Participant(Notification {
                    endpoint: Endpoint {
                        scene: 1,
                        selector: 3,
                        serial: nfs_protocol::world::rpc::Serial::new(7).unwrap(),
                    },
                    participant: n as u16 + 1,
                    call: Call::Leave,
                })
            })
            .collect();
        let entries = ai_departures(&calls);
        assert_eq!(
            entries
                .iter()
                .flat_map(|(_, c)| c.iter().copied())
                .collect::<Vec<_>>(),
            calls
        );
        for (section, calls) in entries {
            assert!(
                nfs_world::session::replication_frame(&section, &calls, 127)
                    .unwrap()
                    .len()
                    + 104
                    <= nfs_world::application::OUTBOUND_FRAME_BITS
            );
            assert!(section.records.is_empty() && section.deleted.is_empty());
        }
    }
    #[test]
    fn backpressure_retains_traffic_and_disable_orders_detach_before_deletion() {
        let (mut population, mut world, content) =
            crate::traffic_content::population::tests::fixture_with(HOST_SELECTOR as u8);
        crate::traffic_content::population::tests::spawn(
            &mut population,
            &mut world,
            &content,
            HOST_SELECTOR as u8,
        );
        let mut listener =
            PlayerListener::new(100).with_traffic(Some(std::sync::Arc::new(content)), None);
        listener.players = world;
        listener.traffic_population = Some(population);
        let delegated = listener.movement_objects();
        assert_eq!(delegated.len(), 1);
        assert!(
            listener
                .players
                .owned_vehicles(HOST_SELECTOR as u8, 100)
                .is_empty()
        );
        listener.session_backlog = 2;
        assert!(listener.disable_traffic());
        assert!(!listener.disable_traffic());
        listener.advance_traffic(1002).unwrap();
        assert_eq!(listener.traffic_population.as_ref().unwrap().count(), 1);
        assert!(listener.outbound.entries.is_empty());
        listener.session_backlog = 0;
        listener.advance_traffic(1003).unwrap();
        assert_eq!(listener.traffic_population.as_ref().unwrap().count(), 0);
        assert!(listener.movement_objects().is_empty());
        assert_eq!(listener.outbound.entries.len(), 3);
        let (section, calls) = &listener.outbound.entries[0];
        assert!(section.records.is_empty() && section.deleted.is_empty());
        assert!(
            matches!(calls.as_slice(), [nfs_world::participants::HostRpc::Participant(call), nfs_world::participants::HostRpc::WorldActivation(untrack)] if call.call == nfs_world::participants::Call::Leave && untrack.call == nfs_world::world_activation::Call::StreamedParticipantLeave)
        );
        let (detach, before) = &listener.outbound.entries[1];
        assert!(before.is_empty() && detach.deleted.is_empty());
        assert_eq!(detach.records.len(), 2);
        let (delete, before) = &listener.outbound.entries[2];
        assert!(before.is_empty() && delete.records.is_empty());
        assert_eq!(delete.deleted.len(), 4);
    }

    // The world tick before the first view, including queue backpressure and disabling traffic.
    #[test]
    fn also_pur_car_model_005() {
        use crate::traffic_content::population::tests::{constructed_slots, cop_fixture, placed};
        let (mut population, world, content) = cop_fixture(HOST_SELECTOR as u8);
        population.set_cop_slots(constructed_slots());
        let mut listener =
            PlayerListener::new(100).with_traffic(Some(std::sync::Arc::new(content)), None);
        listener.players = world;
        listener.traffic_population = Some(population);
        let before = listener.players.objects().snapshot();
        listener.session_backlog = 2;
        listener.advance_traffic(0).unwrap();
        assert_eq!(placed(listener.traffic_population.as_ref().unwrap()), 0);
        listener.session_backlog = 0;
        for now in [50, 100] {
            listener.advance_traffic(now).unwrap();
            assert_eq!(placed(listener.traffic_population.as_ref().unwrap()), 3);
            assert_eq!(listener.players.objects().snapshot(), before);
            assert!(listener.outbound.entries.is_empty());
        }
        assert!(listener.disable_traffic());
        for now in [150, 200] {
            listener.advance_traffic(now).unwrap();
            assert_eq!(placed(listener.traffic_population.as_ref().unwrap()), 0);
        }
    }

    #[test]
    fn saved_settings_reach_every_running_session_on_its_next_tick() {
        use crate::ai_settings::{AiSettings, Live};
        let (sender, live) = Live::channel(AiSettings::default());
        // Two players' world sessions on one server share the handle.
        let mut sessions: Vec<_> = (0..2u8)
            .map(|player| {
                let (traffic, _, content) =
                    crate::traffic_content::population::tests::fixture_with(player + 1);
                let (rivals, ..) = crate::rival_content::population::tests::fixture(player + 1);
                let mut listener =
                    PlayerListener::new(100).with_traffic(Some(std::sync::Arc::new(content)), None);
                listener.traffic_population = Some(traffic);
                listener.rival_population = Some(rivals);
                let mut live = live.clone();
                let initial = live.changed().unwrap_or_else(|| live.current());
                (listener.with_ai_settings(initial), live)
            })
            .collect();
        for (_, live) in &mut sessions {
            assert_eq!(live.changed(), None, "nothing saved yet");
        }
        for saved in [
            AiSettings::new(300, Some(15)).unwrap(),
            AiSettings::new(0, Some(0)).unwrap(),
            AiSettings::default(),
        ] {
            sender.send_replace(saved);
            for (listener, live) in &mut sessions {
                // What the world loop does each tick.
                if let Some(settings) = live.changed() {
                    listener.set_ai_settings(settings);
                }
                assert_eq!(listener.ai, saved);
                assert_eq!(
                    listener
                        .traffic_population
                        .as_ref()
                        .unwrap()
                        .traffic_percent(),
                    saved.traffic_percent()
                );
                assert_eq!(
                    listener.rival_population.as_ref().unwrap().limit(),
                    saved.rival_limit().map(usize::from)
                );
                assert_eq!(live.changed(), None, "applied once");
            }
        }
    }

    // Executes: TRF-ORD-001
    // Spec: TRF-ORD-001
    #[test]
    fn executes_trf_ord_001() {
        crate::feature_steps::example(
            include_str!("../../../../../specs/traffic/delivery-order-and-removal.feature"),
            "TRF-ORD-001",
            &[
                "Given a traffic car has a queued creation and its controlling client has already sent motion",
                "When the movement update cannot fit and the server retries after space becomes available",
                "Then the refused update leaves the world unchanged and the queued creation still precedes that car’s movement",
            ],
            unpublished_traffic_backpressure_rolls_back_and_retry_keeps_creation_first,
        );
    }

    // Executes: TRF-ORD-002
    // Spec: TRF-ORD-002
    #[test]
    fn executes_trf_ord_002() {
        crate::feature_steps::example(
            include_str!("../../../../../specs/traffic/delivery-order-and-removal.feature"),
            "TRF-ORD-002",
            &[
                "Given ordinary traffic is active when the server is asked to disable it",
                "When the server has to wait before it can send the departure notices",
                "Then it keeps the car until it can report the participant leaving, detach the car and delete it in that order",
                "Then when more than fifteen calls are waiting, the server sends them in order in groups of at most fifteen",
            ],
            || {
                backpressure_retains_traffic_and_disable_orders_detach_before_deletion();
                calls_past_one_frame_split_into_admitted_entries();
            },
        );
    }
}
