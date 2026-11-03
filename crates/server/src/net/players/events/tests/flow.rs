// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Race output under sustained client motion (E1282). The client reports its
//! own car and the cars it simulates 30 times a second while the human map
//! follows its car; the session sends at most one replication frame per
//! 50 ms tick. Race progress must still reach the wire within a bound, and
//! no client frame may be refused at a listener queue bound.
use super::*;
use nfs_world::{
    bits::BitWriter,
    replication::{
        Initial,
        sublevel::{Content as Scenes, Kind, Profile, ordinary},
        vehicle::{Physics, Vector, movement::Sample},
    },
    session::{Event, testing::sending_host},
    world_activation::{Catalog, Site},
};

const FRAME_MS: u64 = 33;
const TICK_MS: u64 = 50;
/// A crossing's progress is on the wire within five world ticks.
const PROGRESS_BOUND_MS: u64 = 250;
/// The longest the session may go without sending a queued notification.
const RPC_SILENCE_MS: u64 = 2_000;

/// One client frame reporting every car's movement (the human's own car and
/// the AI cars it simulates), as the client sends it.
fn movement(cars: &[(u16, Physics)]) -> BitWriter {
    let encoded: Vec<_> = cars
        .iter()
        .map(|(id, physics)| {
            let (header, body) = Sample {
                physics: physics.clone(),
                flag: true,
            }
            .encode()
            .unwrap();
            (*id, header, body)
        })
        .collect();
    let mut wire = BitWriter::new();
    wire.put(1 << frame::MOVEMENT, 6)
        .put_span(encoded[0].1.span())
        .put(encoded.len() as u64, 6);
    for (id, _, body) in &encoded {
        wire.put((*id).into(), 16)
            .put(0, 4)
            .put(body.len() as u64, 16)
            .put_span(body.span());
    }
    wire.align();
    wire
}

/// The race harness plus the free-roam location service, so the human map
/// follows the car as in a live session.
fn harness_with_map() -> Harness {
    let mut h = ai::harness();
    ai::race(&mut h);
    let key = 989;
    let profiles = Scenes::new(vec![(
        key,
        Profile::new(
            false,
            &[
                Kind::Noop,
                Kind::RpcBool,
                Kind::Rpc,
                Kind::RpcFourReferences,
            ],
        )
        .unwrap(),
    )])
    .unwrap();
    let scene = ordinary::creation(
        89,
        key,
        None,
        nfs_protocol::world::rpc::Serial::new(0).unwrap(),
        &ordinary::unpopulated(profiles.profile(key).unwrap()).unwrap(),
        &profiles,
    )
    .unwrap();
    h.listener
        .players
        .create_scenes(&[89], vec![scene], &profiles)
        .unwrap();
    let mut roles = crate::net::players::deployment_tests::content()
        .roles
        .unwrap();
    let site = |serializer| Site {
        scene_key: key,
        serializer,
    };
    roles.free_roam = Some(Catalog {
        volumes: vec![],
        presence: site(1),
        streamed: site(2),
        location: site(3),
    });
    h.listener.roles = Some(roles);
    h
}

#[test]
fn race_progress_reaches_the_wire_while_client_motion_and_the_map_load_the_session() {
    let mut h = harness_with_map();
    let persona = h.listener.persona;
    let p = h.participant;
    let opponent = h.race().ai.as_ref().unwrap().racers.members[0].ids;
    // A session that has loaded every level of this world, then sent it.
    let snapshot = h.listener.players.objects().snapshot();
    let levels: Vec<u16> = snapshot
        .iter()
        .filter_map(|record| match &record.initial {
            Some(Initial::SubLevel { prefix, .. }) => Some(prefix.level_id),
            _ => None,
        })
        .collect();
    let (mut host, mut now) = sending_host(levels);
    for section in
        split_scenes(snapshot, nfs_world::application::OUTBOUND_FRAME_BITS - 104).unwrap()
    {
        host.queue_replication(section).unwrap();
    }
    while host.replication_progress().1 > 0 {
        now += TICK_MS;
        let out = host.poll(now);
        assert!(
            now < 10_000,
            "the world snapshot drains: {:?} {:?}",
            out.events,
            host.stage()
        );
    }
    let mut cars = vec![(
        h.car,
        h.listener
            .players
            .vehicle_physics(HOST_SELECTOR as u8, persona, h.car)
            .unwrap(),
    )];
    for (vehicle, key) in h.listener.delegated_ai(&h.listener.players) {
        cars.push((
            vehicle,
            h.listener
                .players
                .ai_vehicle_physics(HOST_SELECTOR as u8, persona, key)
                .unwrap(),
        ));
    }
    assert!(cars.len() >= 2, "the human's car and a delegated opponent");
    let start = now.div_ceil(1000) * 1000;
    // Crossings the client reports while it drives: the human's and the
    // opponent's checkpoint.
    let mut crossings = vec![
        (
            start + 40_000,
            h.checkpoint(6, (start + 40_000) as f64 / 1000.),
            p,
        ),
        (
            start + 50_000,
            ai::checkpoint(&h, opponent.vehicle, 6, (start + 50_000) as f64 / 1000.),
            opponent.participant,
        ),
    ];
    crossings.reverse();
    let mut waiting: Option<(u64, u16)> = None;
    let mut answered = Vec::new();
    let mut last_rpc_send = start;
    let mut map_records = 0;
    let mut map_state = None;
    let mut peaks = (0, 0);
    let mut frame = 0u32;
    let mut next_tick = start;
    now = start;
    while now < start + 60_000 {
        // A client frame every 33 ms, every car moving at 50 m/s on a diagonal
        // so the human map changes 15.6 times a second (E1282 race 2: 60-77
        // publications per 5 s). As live, the frame carries the human's car
        // and half of the simulated cars, alternating.
        h.listener.world_ms = now;
        frame += 1;
        let seconds = now as f64 / 1000.;
        for (i, (_, physics)) in cars.iter_mut().enumerate() {
            let clock = seconds.to_bits();
            physics.identity_words = [(clock >> 32) as u32, clock as u32, frame + 100];
            physics.position = Vector::from_position(
                [
                    seconds as f32 * 40. + i as f32 * 6.,
                    2.,
                    seconds as f32 * 30. + 40.,
                ],
                [0.; 3],
                7,
            )
            .unwrap();
        }
        let reported: Vec<_> = cars
            .iter()
            .enumerate()
            .filter(|(i, _)| *i == 0 || (*i as u32 + frame).is_multiple_of(2))
            .map(|(_, car)| car.clone())
            .collect();
        let wire = movement(&reported);
        assert!(
            h.listener.frame(Queued {
                advertised: None,
                frame: frame as u16,
                data: wire.span(),
            }),
            "client frame {frame} refused at {now} ms: {:?}",
            h.listener.last_error
        );
        // The human map is the location service's last reference.
        let world = h.listener.players.objects();
        if let Some(nfs_world::replication::Update::SubLevel { fields, .. }) =
            world.get(world.scene(989).unwrap()).map(|o| &o.current)
            && let Some(Some(nfs_world::replication::sublevel::Update::FourReferences(refs))) =
                fields.get(3)
            && let Some(map) = refs[3].filter(|id| *id != 0)
        {
            let current = world.get(map).unwrap().current.clone();
            if map_state.as_ref() != Some(&current) {
                map_records += 1;
                map_state = Some(current);
            }
        }
        if crossings.last().is_some_and(|(at, _, _)| *at <= now) {
            let (at, input, racer) = crossings.pop().unwrap();
            h.listener.event_state.inputs.push_back(input);
            waiting = Some((at, racer));
        }
        // The world loop's ticks: events, the flush, then the session's send.
        while next_tick <= now {
            h.listener.advance_events(next_tick).unwrap();
            crate::net::players::test_wire::flush(&mut h.listener, &mut host)
                .unwrap_or_else(|refused| panic!("flush refused at {next_tick}: {refused:?}"));
            let out = host.poll(next_tick);
            if out
                .events
                .iter()
                .any(|e| matches!(e, Event::RpcNotifications { .. }))
            {
                last_rpc_send = next_tick;
            }
            let delivered = h.listener.event_state.inputs.is_empty()
                && h.listener.pending_rpcs.is_empty()
                && host.rpc_progress().1 == 0;
            if let Some((at, racer)) = waiting {
                if delivered {
                    answered.push((racer, next_tick - at));
                    waiting = None;
                } else {
                    assert!(
                        next_tick - at <= PROGRESS_BOUND_MS,
                        "crossing of {racer} at {at} ms not on the wire at {next_tick} ms \
                         (listener: {} sections, {} notifications; session queue {:?})",
                        h.listener.pending.len(),
                        h.listener.pending_rpcs.len(),
                        host.replication_progress(),
                    );
                }
            }
            if !h.listener.pending_rpcs.is_empty() || host.rpc_progress().1 > 0 {
                assert!(
                    next_tick - last_rpc_send <= RPC_SILENCE_MS,
                    "notifications waited {} ms at {next_tick} ms",
                    next_tick - last_rpc_send
                );
            }
            next_tick += TICK_MS;
        }
        peaks = (
            peaks.0.max(h.listener.pending.len()),
            peaks.1.max(host.replication_progress().1),
        );
        assert!(
            h.listener.pending.len() < MAX_PENDING,
            "listener section queue at its bound at {now} ms (session queue {:?})",
            host.replication_progress()
        );
        now += FRAME_MS;
    }
    eprintln!(
        "flow: {} cars, crossing latencies {answered:?}, {map_records} map publications, \n         peak listener sections {}, peak session queue {}",
        cars.len(),
        peaks.0,
        peaks.1
    );
    assert_eq!(h.listener.refused, 0);
    assert_eq!(
        answered.iter().map(|(racer, _)| *racer).collect::<Vec<_>>(),
        [p, opponent.participant]
    );
    // The map moved every frame and publishes at the official cadence.
    assert!(
        (50..=70).contains(&map_records),
        "{map_records} map publications in 60 s"
    );
    assert!(host.replication_progress().1 < nfs_world::session::MAX_REPLICATION_QUEUE);
}
