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
                && h.listener.outbound.rpcs.is_empty()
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
                        h.listener.outbound.sections.len(),
                        h.listener.outbound.rpcs.len(),
                        host.replication_progress(),
                    );
                }
            }
            if !h.listener.outbound.rpcs.is_empty() || host.rpc_progress().1 > 0 {
                assert!(
                    next_tick - last_rpc_send <= RPC_SILENCE_MS,
                    "notifications waited {} ms at {next_tick} ms",
                    next_tick - last_rpc_send
                );
            }
            next_tick += TICK_MS;
        }
        peaks = (
            peaks.0.max(h.listener.outbound.sections.len()),
            peaks.1.max(host.replication_progress().1),
        );
        assert!(
            h.listener.outbound.sections.len() < MAX_PENDING,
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

/// A session holding this world, and the cars the client reports.
fn sent_world(h: &Harness) -> (nfs_world::session::Host, u64, Vec<(u16, Physics)>) {
    let persona = h.listener.persona;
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
        host.poll(now);
        assert!(now < 10_000, "the world snapshot drains");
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
    (host, now, cars)
}

/// A state change of an existing scene: its current state again, a
/// non-snapshot section touching that scene only.
fn scene_change(h: &Harness, scene: u16) -> Section {
    let mut record = h
        .listener
        .players
        .objects()
        .snapshot()
        .into_iter()
        .find(|r| r.id == scene)
        .unwrap();
    record.initial = None;
    split_scenes(
        vec![record],
        nfs_world::application::OUTBOUND_FRAME_BITS - 104,
    )
    .unwrap()
    .remove(0)
}

/// The load of one lifecycle flow run (offsets in ms from the start).
struct Lifecycle {
    /// While a producer adds unrelated non-coalescible sections, up to one
    /// per client frame, so the session queue sits at its bound.
    backlog: std::ops::Range<u64>,
    /// The listener section queue depth the producer keeps.
    depth: usize,
    /// Whether traffic-like entries keep coming during the backlog.
    entries_in_backlog: bool,
    /// One more entry (a crash-like transition) at this offset.
    entry_at: Option<u64>,
}

/// What a lifecycle flow run measured.
struct Measured {
    /// Each crossing's racer and its delay to the wire.
    answered: Vec<(u16, u64)>,
    racers: Vec<u16>,
    forced: usize,
    entries_made: usize,
    entries_left: usize,
    session_full: usize,
    /// The most entries the listener held at once.
    peak_entries: usize,
    outbound: (usize, usize, usize),
}

/// Thirty seconds of a race with client frames every 33 ms (the human and
/// its delegated opponent at about 55 m/s), crossings every 2 s alternating
/// between them, scene state changes standing in for pacing and
/// waypoint-goal progress every 250 ms, traffic-like entries every 350 ms
/// and the `load`'s backlog. Every crossing must be answered on the wire
/// within the bound, no client frame may be refused, the session must keep
/// sending queued notifications, and entries leave in production order,
/// never ahead of an earlier section.
fn lifecycle_flow(load: Lifecycle) -> Measured {
    let mut h = harness_with_map();
    let p = h.participant;
    let opponent = h.race().ai.as_ref().unwrap().racers.members[0].ids;
    let (mut host, now0, mut cars) = sent_world(&h);
    assert!(cars.len() >= 2, "the human's car and a delegated opponent");
    // Scenes no race call names: every scene except the race and map scenes.
    let race_scene = h.scene();
    let map_scene = h.listener.players.objects().scene(989).unwrap();
    let unrelated: Vec<u16> = h
        .listener
        .players
        .objects()
        .snapshot()
        .iter()
        .filter(|r| matches!(r.initial, Some(Initial::SubLevel { .. })))
        .map(|r| r.id)
        .filter(|id| ![race_scene, map_scene].contains(id))
        .collect();
    assert!(unrelated.len() >= 4, "{unrelated:?}");
    let start = now0.div_ceil(1000) * 1000;
    let backlog = (start + load.backlog.start)..(start + load.backlog.end);
    let mut crossings: Vec<_> = (1..15u64)
        .map(|n| {
            let at = start + n * 2_000;
            let seconds = at as f64 / 1000.;
            if n % 2 == 1 {
                (at, h.checkpoint(6, seconds), p)
            } else {
                (
                    at,
                    ai::checkpoint(&h, opponent.vehicle, 6, seconds),
                    opponent.participant,
                )
            }
        })
        .collect();
    let racers: Vec<u16> = crossings.iter().map(|(_, _, racer)| *racer).collect();
    crossings.reverse();
    let mut waiting: Option<(u64, u16)> = None;
    let mut answered = Vec::new();
    let mut last_rpc_send = start;
    let (mut entries_made, mut entries_left) = (0, 0);
    let mut forced = 0;
    let mut session_full = 0;
    let mut peak_entries = 0;
    let mut frame = 0u32;
    let mut next_tick = start;
    let mut now = start;
    while now < start + 30_000 {
        h.listener.world_ms = now;
        frame += 1;
        let seconds = now as f64 / 1000.;
        for (i, (_, physics)) in cars.iter_mut().enumerate() {
            let clock = seconds.to_bits();
            physics.identity_words = [(clock >> 32) as u32, clock as u32, frame + 100];
            physics.position = Vector::from_position(
                [
                    seconds as f32 * 44. + i as f32 * 6.,
                    2.,
                    seconds as f32 * 33. + 40.,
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
            "client frame {frame} refused at {now} ms: {:?} (listener {:?} \
             sections/entries/calls, refusals {:?})",
            h.listener.last_error,
            h.listener.outbound.len(),
            h.listener.refusals,
        );
        // The backlog producer: unrelated sections, keeping its queue depth
        // (and so room for the client's frames, as producers check their
        // own bound).
        let (sections, entries, _) = h.listener.outbound.len();
        peak_entries = peak_entries.max(entries);
        if backlog.contains(&now) && sections < load.depth {
            let change = scene_change(&h, unrelated[3]);
            h.listener.outbound.push_section(change);
            forced += 1;
        }
        if crossings.last().is_some_and(|(at, _, _)| *at <= now) {
            let (at, input, racer) = crossings.pop().unwrap();
            h.listener.event_state.inputs.push_back(input);
            waiting = Some((at, racer));
        }
        while next_tick <= now {
            let offset = next_tick - start;
            if offset.is_multiple_of(250) {
                let change = scene_change(&h, unrelated[1 + (offset / 250 % 2) as usize]);
                h.listener.outbound.push_section(change);
            }
            if offset.is_multiple_of(350)
                && (load.entries_in_backlog || !backlog.contains(&next_tick))
            {
                let change = scene_change(&h, unrelated[0]);
                h.listener.queue_entries([(change, Vec::new())]);
                entries_made += 1;
            }
            if load.entry_at == Some(offset) {
                let change = scene_change(&h, unrelated[2]);
                h.listener.queue_entries([(change, Vec::new())]);
                entries_made += 1;
            }
            h.listener.advance_events(next_tick).unwrap();
            let entries_before = h.listener.outbound.entries.stamps();
            crate::net::players::test_wire::flush(&mut h.listener, &mut host)
                .unwrap_or_else(|refused| panic!("flush refused at {next_tick}: {refused:?}"));
            // Entries leave from the front, each after every section
            // produced before it.
            let entries_after = h.listener.outbound.entries.stamps();
            let left = entries_before.len() - entries_after.len();
            assert_eq!(entries_before[left..], entries_after[..]);
            if let Some(last) = entries_before[..left].last()
                && let Some(section) = h.listener.outbound.sections.stamps().first()
            {
                assert!(
                    section > last,
                    "an entry left ahead of an earlier section at {next_tick} ms"
                );
            }
            entries_left += left;
            if host.replication_progress().1 == nfs_world::session::MAX_REPLICATION_QUEUE {
                session_full += 1;
            }
            let out = host.poll(next_tick);
            if out
                .events
                .iter()
                .any(|e| matches!(e, Event::RpcNotifications { .. }))
            {
                last_rpc_send = next_tick;
            }
            let delivered = h.listener.event_state.inputs.is_empty()
                && h.listener.outbound.rpcs.is_empty()
                && host.rpc_progress().1 == 0;
            if let Some((at, racer)) = waiting {
                if delivered {
                    answered.push((racer, next_tick - at));
                    waiting = None;
                } else {
                    assert!(
                        next_tick - at <= PROGRESS_BOUND_MS,
                        "crossing of {racer} at {at} ms not on the wire at {next_tick} ms \
                         (listener {:?} sections/entries/calls; session queue {:?})",
                        h.listener.outbound.len(),
                        host.replication_progress(),
                    );
                }
            }
            if !h.listener.outbound.rpcs.is_empty() || host.rpc_progress().1 > 0 {
                assert!(
                    next_tick - last_rpc_send <= RPC_SILENCE_MS,
                    "notifications waited {} ms at {next_tick} ms",
                    next_tick - last_rpc_send
                );
            }
            next_tick += TICK_MS;
        }
        now += FRAME_MS;
    }
    assert_eq!(h.listener.refused, 0, "{:?}", h.listener.refusals);
    Measured {
        answered,
        racers,
        forced,
        entries_made,
        entries_left,
        session_full,
        peak_entries,
        outbound: h.listener.outbound.len(),
    }
}

impl Measured {
    fn report(&self, name: &str) {
        eprintln!(
            "{name}: crossing latencies {:?}, {} backlog sections, {} entries made, \
             {} left, peak {} waiting, {} ticks with a full session, left over {:?}",
            self.answered,
            self.forced,
            self.entries_made,
            self.entries_left,
            self.peak_entries,
            self.session_full,
            self.outbound
        );
    }
    /// Every crossing was answered (the bound is checked as it runs).
    fn answered_every_crossing(&self) {
        assert_eq!(
            self.answered
                .iter()
                .map(|(racer, _)| *racer)
                .collect::<Vec<_>>(),
            self.racers
        );
    }
}

/// E1282 1a: race answers must not wait for unrelated lifecycle output.
/// From 10 s to 20 s a producer keeps the listener's section queue near its
/// bound with unrelated non-coalescible sections at up to 30 per second, so
/// the session queue sits at its bound. Crossings in that window are
/// answered within the bound; before, notifications waited for a section
/// queue that later inflow kept non-empty (20.7 s and 20.1 s live).
/// Traffic-like entries pause in that window: an entry is a barrier for
/// every later call, so one produced behind a lane this deep holds the next
/// answer for the lane's length (see the single-entry case below).
#[test]
fn race_progress_reaches_the_wire_under_lifecycle_inflow_and_a_full_session() {
    let measured = lifecycle_flow(Lifecycle {
        backlog: 10_000..20_000,
        depth: MAX_PENDING - 4,
        entries_in_backlog: false,
        entry_at: None,
    });
    measured.report("lifecycle flow");
    measured.answered_every_crossing();
    assert!(
        measured.forced >= 100,
        "{} backlog sections",
        measured.forced
    );
    assert!(
        measured.session_full >= 100,
        "{} ticks with a full session",
        measured.session_full
    );
    // Ten seconds after the backlog, every entry made has left, in order.
    assert_eq!(measured.entries_left, measured.entries_made);
    let (sections, entries, calls) = measured.outbound;
    assert!(
        sections < 4 && entries < 4 && calls < 4,
        "{sections} {entries} {calls}"
    );
}

/// Traffic-like entries keep coming every 350 ms while the session sits at
/// its bound for the whole race and the listener lane stays shallow: each
/// entry leaves within a few ticks, crossings are answered within the bound,
/// and the entries do not accumulate.
#[test]
fn race_progress_reaches_the_wire_while_entries_flow_into_a_full_session() {
    let measured = lifecycle_flow(Lifecycle {
        backlog: 0..30_000,
        depth: 3,
        entries_in_backlog: true,
        entry_at: None,
    });
    measured.report("entry flow");
    measured.answered_every_crossing();
    assert!(
        measured.session_full >= 400,
        "{} ticks with a full session",
        measured.session_full
    );
    assert!(
        measured.entries_made >= 80,
        "{} entries",
        measured.entries_made
    );
    assert!(
        measured.peak_entries <= 2,
        "{} entries",
        measured.peak_entries
    );
    assert!(measured.entries_made - measured.entries_left <= 1);
}

/// One entry waiting behind a deep lane must not turn the client's later
/// frames into entries. A crash-like entry joins a listener lane near its
/// bound while the session is full; it leaves after the lane ahead of it.
/// When a frame's motion and calls became entries while any entry waited,
/// every 33 ms frame queued one more entry behind it than the 50 ms tick
/// could take, the entries reached their bound and refused client frames,
/// and race answers waited behind the chain.
#[test]
fn a_waiting_entry_does_not_chain_client_frames_behind_it() {
    let measured = lifecycle_flow(Lifecycle {
        backlog: 10_000..20_000,
        depth: MAX_PENDING - 4,
        entries_in_backlog: false,
        entry_at: Some(12_100),
    });
    measured.report("single entry flow");
    measured.answered_every_crossing();
    assert!(
        measured.session_full >= 100,
        "{} ticks with a full session",
        measured.session_full
    );
    assert!(
        measured.peak_entries <= 6,
        "{} entries",
        measured.peak_entries
    );
    assert_eq!(measured.entries_left, measured.entries_made);
}

/// Traffic, rival and crash entries no longer freeze the event step: it
/// waits only for its own last entries (E1282: the step was skipped while
/// any entry waited, so one traffic entry behind a backlog held the race).
#[test]
fn an_unrelated_pending_entry_does_not_hold_the_event_step() {
    let mut h = started();
    let unrelated = h.world().scene(fixture::EVENTS).unwrap();
    let change = scene_change(&h, unrelated);
    h.listener.queue_entries([(change.clone(), Vec::new())]);
    h.listener
        .event_state
        .inputs
        .push_back(h.checkpoint(6, 30.));
    h.listener.advance_events(6_000).unwrap();
    assert!(
        h.listener.event_state.inputs.is_empty(),
        "the crossing was processed"
    );
    assert!(matches!(
        h.listener.outbound.rpcs.front(),
        Some(HostRpc::GameMode(call))
            if call.target == h.race().game_mode && call.selector == h.content.state(Gm::Dnf) as u16
                && call.method == 0 && call.reference == Some(h.participant)
    ));
    assert!(matches!(
        h.listener.outbound.rpcs.get(1),
        Some(HostRpc::GameMode(call))
            if call.target == h.race().game_mode && call.selector == h.content.state(Gm::Waypoints) as u16
                && call.method == 2 && call.reference == Some(h.participant)
                && matches!(call.arguments, Arguments::Progress { passed: 0, next: 1, .. })
    ));
    // The step's own entries still hold its next step until they leave.
    // The session took everything so far; the step left one entry of its
    // own, and an unrelated one follows.
    h.listener.outbound.rpcs.clear();
    h.listener.outbound.entries.clear();
    h.listener.outbound.sections.clear();
    h.listener
        .queue_entries([(packed(Vec::new(), Vec::new()), Vec::new())]);
    h.listener.event_barrier = Some(h.listener.outbound.barrier());
    h.listener.outbound.seal();
    h.listener.queue_entries([(change.clone(), Vec::new())]);
    h.listener
        .event_state
        .inputs
        .push_back(h.checkpoint(7, 60.));
    h.listener.advance_events(6_100).unwrap();
    assert_eq!(h.listener.event_state.inputs.len(), 1, "own entry waiting");
    h.listener.outbound.entries.pop_front();
    h.listener.advance_events(6_200).unwrap();
    assert!(h.listener.event_state.inputs.is_empty());
    assert_eq!(
        h.listener
            .outbound
            .entries
            .front()
            .map(|(section, _)| section),
        Some(&change),
        "the later entry is not its own and did not hold it"
    );
}
