// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;

fn finished() -> Harness {
    finish(started())
}

pub(super) fn finish(mut h: Harness) -> Harness {
    h.run(6000, vec![h.checkpoint(6, 30.)]);
    h.run(7000, vec![h.checkpoint(7, 60.)]);
    let batch = h
        .listener
        .scoring_state
        .pending_awards
        .back()
        .unwrap()
        .batch_id;
    let event = h.content.record_id();
    let race = h
        .listener
        .event_state
        .entries
        .get_mut(&h.participant)
        .unwrap()
        .race
        .as_mut()
        .unwrap();
    race.speedwall = Some(nfs_world::speedwall::Progress {
        score_bits: 0,
        time_ms_bits: (race.finish.unwrap().race_ms as f32).to_bits(),
        rep_bits: 9000f32.to_bits(),
        position: race.finish.unwrap().position as u32,
        event_id: event,
        vehicle: b"ID_CAR_TEST".to_vec(),
    });
    assert_eq!(race.credit_batch, Some(batch));
    let outro = race.sequence.unwrap().1;
    h.run(8000, vec![logic(OUTRO_READY, outro)]);
    h.run(8100, vec![h.completed(outro)]);
    h
}

#[test]
fn result_handoff_waits_for_its_own_committed_credit_then_publishes_once() {
    let mut h = finished();
    let frozen = h.race().speedwall.clone().unwrap();
    let gm = h.race().game_mode;
    let batch = h.race().credit_batch.unwrap();
    let delayed = h.run(8300, vec![]);
    assert!(!delayed.calls().contains(&(gm, 0, 1, None)));
    assert!(h.listener.pending_speedwalls.is_empty());
    assert!(!h.race().awaiting_leave);
    h.listener.event_credit_committed(h.participant, batch + 1);
    h.listener.event_credit_committed(h.participant + 1, batch);
    assert!(!h.race().credit_committed);
    h.listener.event_credit_committed(h.participant, batch);
    let ending = h.run(8500, vec![]);
    assert!(ending.calls().contains(&(gm, 0, 1, None)));
    assert_eq!(h.listener.pending_speedwalls.pop_front(), Some(frozen));
    assert!(h.race().speedwall.is_none());
    h.run(8600, vec![h.leave()]);
    h.listener.event_credit_committed(h.participant, batch);
    h.run(8700, vec![]);
    assert!(h.listener.pending_speedwalls.is_empty());
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none()
    );
}

#[test]
fn full_output_queue_rolls_back_progress_and_leave_together() {
    let mut h = finished();
    let batch = h.race().credit_batch.unwrap();
    h.listener.event_credit_committed(h.participant, batch);
    let frozen = h.race().speedwall.clone();
    let dummy = HostRpc::GameMode(
        h.content
            .state_call(
                h.world(),
                h.race().game_mode,
                Gm::Root,
                2,
                None,
                Arguments::None,
            )
            .unwrap(),
    );
    h.listener.outbound.rpcs.clear();
    h.listener
        .outbound
        .resize_rpcs(nfs_world::session::MAX_RPC_QUEUE, dummy);
    h.run(8300, vec![]);
    assert_eq!(h.race().speedwall, frozen);
    assert!(!h.race().awaiting_leave);
    assert!(h.listener.pending_speedwalls.is_empty());
    h.run(8400, vec![]);
    assert_eq!(h.listener.pending_speedwalls.len(), 1);
    let leave = h.leave();
    h.run(8500, vec![leave]);
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_some(),
        "later leave waits for the ordered handoff to be queued"
    );
    h.listener.pending_speedwalls.pop_front();
    h.run(8600, vec![]);
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none()
    );
}

/// A session that has received this world, and its clock.
fn session(h: &Harness) -> (nfs_world::session::Host, u64) {
    use nfs_world::replication::Initial;
    let snapshot = h.listener.players.objects().snapshot();
    let levels: Vec<u16> = snapshot
        .iter()
        .filter_map(|record| match &record.initial {
            Some(Initial::SubLevel { prefix, .. }) => Some(prefix.level_id),
            _ => None,
        })
        .collect();
    let (mut host, mut clock) = nfs_world::session::testing::sending_host(levels);
    for section in
        split_scenes(snapshot, nfs_world::application::OUTBOUND_FRAME_BITS - 104).unwrap()
    {
        host.queue_replication(section).unwrap();
    }
    while host.replication_progress().1 > 0 {
        clock += 50;
        host.poll(clock);
        assert!(clock < 10_000, "the world snapshot drains");
    }
    (host, clock)
}

/// One world-loop pass: events at `now`, the flush with the Speedwall
/// handoff, then the session's send 50 ms later on its own clock.
fn pass(
    h: &mut Harness,
    host: &mut nfs_world::session::Host,
    clock: &mut u64,
    now: u64,
    inputs: Vec<Input>,
) {
    h.listener.world_ms = now;
    h.listener.event_state.inputs.extend(inputs);
    h.listener
        .advance_events(now)
        .unwrap_or_else(|error| panic!("advance_events at {now}: {error:?}"));
    crate::net::players::test_wire::flush_with_speedwalls(&mut h.listener, host)
        .unwrap_or_else(|error| panic!("flush at {now}: {error}"));
    *clock += 50;
    host.poll(*clock);
}

/// The synthetic sprint finished with a Speedwall progress, and a session
/// holding its world; the credit is committed when `committed`.
fn finished_on_the_wire(committed: bool) -> (Harness, nfs_world::session::Host, u64, u16, u64) {
    let mut h = started();
    h.run(6000, vec![h.checkpoint(6, 30.)]);
    h.run(7000, vec![h.checkpoint(7, 60.)]);
    h.run(7200, vec![]);
    let event = h.content.record_id();
    let batch = h.race().credit_batch.unwrap();
    let race = h
        .listener
        .event_state
        .entries
        .get_mut(&h.participant)
        .unwrap()
        .race
        .as_mut()
        .unwrap();
    race.speedwall = Some(nfs_world::speedwall::Progress {
        score_bits: 0,
        time_ms_bits: (race.finish.unwrap().race_ms as f32).to_bits(),
        rep_bits: 9000f32.to_bits(),
        position: race.finish.unwrap().position as u32,
        event_id: event,
        vehicle: b"ID_CAR_TEST".to_vec(),
    });
    if committed {
        h.listener.event_credit_committed(h.participant, batch);
    }
    let (host, clock) = session(&h);
    let outro = h.race().sequence.unwrap().1;
    (h, host, clock, outro, batch)
}

/// E1288: every official human finish sent the speed-wall progress
/// (registry 93) in the outro-end frame, with the cooldown's creation and
/// before the game mode's deletion (E1026, 7 of 7). Ours sent it 1.0 s after
/// the outro's end and after the mode deletion: it was produced with the
/// final-state calls and waited in the session behind them while the
/// client's leave deleted the mode.
#[test]
fn speedwall_progress_precedes_the_mode_deletion() {
    use nfs_world::{
        frame,
        session::testing::{Client, host_frames},
    };
    // Credit committed before the outro ends: the progress leaves with it.
    let (mut h, mut host, mut clock, outro, _) = finished_on_the_wire(true);
    let gm = h.race().game_mode;
    pass(
        &mut h,
        &mut host,
        &mut clock,
        8000,
        vec![logic(OUTRO_READY, outro)],
    );
    let (replicated, _) = host.replication_progress();
    let (content, _) = host.content_progress();
    let progress = h.race().speedwall.as_ref().unwrap().clone();
    h.listener.world_ms = 8100;
    h.listener.event_state.inputs.push_back(h.completed(outro));
    h.listener.advance_events(8100).unwrap();
    assert_eq!(
        h.listener.speedwall_sections.len(),
        1,
        "the progress is produced at the outro's end"
    );
    let cooldown = h.listener.event_state.cooldowns.back().unwrap().1;
    let mut section = h
        .listener
        .outbound
        .sections
        .iter()
        .find(|s| {
            s.records
                .iter()
                .any(|r| r.id == cooldown && r.initial.is_some())
        })
        .unwrap()
        .clone();
    assert!(section.deleted.contains(&outro));
    assert!(!h.race().awaiting_leave, "before the final states");
    let client = Client::new();
    let mut deliveries = 0;
    while !h.listener.speedwall_sections.is_empty()
        || host.replication_progress().1 > 0
        || host.content_progress().1 > 0
    {
        crate::net::players::test_wire::flush_with_speedwalls(&mut h.listener, &mut host).unwrap();
        let (sent, queued) = host.content_progress();
        if h.listener.speedwall_sections.is_empty() {
            assert!(sent + queued > content, "committed progress handed over");
            let (sent, queued) = host.replication_progress();
            assert!(sent + queued > replicated, "and its cooldown section");
        } else {
            assert_eq!(sent + queued, content, "no partial handoff on backpressure");
        }
        clock += 50;
        let out = host.poll(clock);
        assert!(clock < 20_000, "cooldown delivery must drain");
        for (bytes, bits) in host_frames(&client, &out.send) {
            let wire = BitSpan::new(&bytes, 0, bits).unwrap();
            let received = frame::parse(wire, frame::Direction::FromHost).unwrap();
            let carries_outro = received
                .ghost
                .as_ref()
                .is_some_and(|g| g.prefix.deleted().contains(&u32::from(outro)));
            let mut payload = Vec::new();
            if let Some(messages) = &received.messages {
                for group in &messages.groups {
                    let mut wall = false;
                    for message in &group.messages {
                        if let frame::Message::Chunk {
                            target,
                            bytes,
                            last,
                            ..
                        } = message
                        {
                            if let Some(target) = target {
                                wall = *target == nfs_world::speedwall::CONTENT_TARGET;
                            }
                            if wall {
                                payload.extend_from_slice(bytes);
                            }
                            if *last {
                                wall = false;
                            }
                        }
                    }
                }
            }
            assert_eq!(carries_outro, !payload.is_empty(), "same application frame");
            if carries_outro {
                deliveries += 1;
                assert_eq!(
                    nfs_world::speedwall::Progress::decode(&payload).unwrap(),
                    progress
                );
                let ghost = received.ghost.unwrap();
                section.flag = ghost.prefix.flag();
                section.float_bits = ghost.prefix.float_bits();
                let expected = section.encode().unwrap();
                let mut observed = nfs_world::bits::BitWriter::new();
                observed.put_span(wire.slice(ghost.start, expected.len()).unwrap());
                assert_eq!(
                    observed.into_bytes(),
                    expected.into_bytes(),
                    "exact outro-end section, with its cooldown"
                );
            }
        }
    }
    assert_eq!(deliveries, 1);
    // The final states follow; the client's leave then deletes the mode, by
    // then the progress is on the wire.
    let mut now = 8150;
    while !h.race().awaiting_leave {
        pass(&mut h, &mut host, &mut clock, now, vec![]);
        now += 50;
        assert!(now < 9000, "the final states follow");
    }
    assert_eq!(host.content_progress().1, 0, "the progress was sent first");
    let leave = h.leave();
    pass(&mut h, &mut host, &mut clock, now, vec![leave]);
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none(),
        "the leave deletes the mode"
    );
    assert!(h.listener.players.objects().get(gm).is_none());
    assert!(h.listener.speedwall_unsent.is_none());

    // Credit committed only after the outro's end: the final states wait for
    // it and carry the progress; the client's leave then waits until the
    // session has sent the progress, which waits behind earlier calls.
    let (mut h, mut host, mut clock, outro, batch) = finished_on_the_wire(false);
    let gm = h.race().game_mode;
    pass(
        &mut h,
        &mut host,
        &mut clock,
        8000,
        vec![logic(OUTRO_READY, outro)],
    );
    let completed = h.completed(outro);
    pass(&mut h, &mut host, &mut clock, 8100, vec![completed]);
    assert!(h.listener.pending_speedwalls.is_empty());
    assert!(
        h.race().speedwall.is_some(),
        "uncommitted: the progress waits"
    );
    pass(&mut h, &mut host, &mut clock, 8300, vec![]);
    pass(&mut h, &mut host, &mut clock, 8400, vec![]);
    assert!(
        !h.race().awaiting_leave,
        "the final states wait for the credit"
    );
    assert!(h.race().speedwall.is_some());
    // Earlier notifications fill the session's queue.
    let dummy = HostRpc::GameMode(
        h.content
            .state_call(h.world(), gm, Gm::Root, 2, None, Arguments::None)
            .unwrap(),
    );
    for _ in 0..90 {
        host.queue_rpc(dummy).unwrap();
    }
    h.listener.event_credit_committed(h.participant, batch);
    pass(&mut h, &mut host, &mut clock, 8500, vec![]);
    assert!(h.race().awaiting_leave);
    assert!(h.listener.pending_speedwalls.is_empty());
    assert!(
        host.content_progress().1 > 0,
        "the progress waits in the session"
    );
    let mut inputs = vec![h.leave()];
    let mut now = 8550;
    let mut waited = 0;
    loop {
        // The world loop learns that the session sent the progress in its
        // flush, so the step of that pass still waits.
        let unsent = host.content_progress().1 > 0 || h.listener.speedwall_unsent.is_some();
        pass(
            &mut h,
            &mut host,
            &mut clock,
            now,
            std::mem::take(&mut inputs),
        );
        if h.listener.event_state.entries[&h.participant]
            .race
            .is_none()
        {
            assert!(
                !unsent,
                "the leave went through at {now} ms before the progress"
            );
            break;
        }
        assert!(
            unsent,
            "the leave waits only for the unsent progress: at {now} content {:?}, \
             mark {:?}, inputs {}, queues {:?}, session calls {:?}",
            host.content_progress(),
            h.listener.speedwall_unsent,
            h.listener.event_state.inputs.len(),
            crate::net::players::test_wire::queued(&h.listener),
            host.rpc_progress(),
        );
        waited += 1;
        now += 50;
        assert!(
            now < 10_000,
            "the leave goes through once the progress is sent"
        );
    }
    assert!(waited > 0, "the leave waited for the progress");
    assert_eq!(host.content_progress().1, 0, "the progress left first");
    assert!(h.listener.players.objects().get(gm).is_none());
}

/// E1288: the official in-game walls (2050/20) hold an own row for every
/// family, with the authored stat set of the wall's SpeedWall category. A
/// completion commits the row of its wall's layout (the content decides it
/// from the stat set): REP and Time on sprint and time-trial walls, REP,
/// Time and Position on circuit walls, REP and Score on drift-trial walls,
/// REP, Score and Position on drift-contest walls. Every value comes from
/// the finish's Speedwall progress (the Time from the race time it carries).
#[test]
fn completions_carry_the_durable_row_of_their_wall() {
    use nfs_services::speedwall::{Circuit, DriftContest, Layout, Record, ScoreTrial, Sprint};
    let finish = Finish {
        race_ms: 98_000,
        position: 2,
        participants: 4,
        score: Some(42_000),
    };
    let vehicle = || "ID_CAR_TEST".to_owned();
    let sprint: Record = Sprint {
        time_ms: 98_000,
        rep: 11_000,
        vehicle: vehicle(),
    }
    .into();
    for (category, layout, expected) in [
        ("SpeedWall_SprintRace", Layout::TimeRep, sprint.clone()),
        ("SpeedWall_TimeTrial", Layout::TimeRep, sprint),
        (
            "SpeedWall_DriftContest",
            Layout::ScoreRepPosition,
            DriftContest {
                score: 42_000,
                rep: 11_000,
                position: 2,
                vehicle: vehicle(),
            }
            .into(),
        ),
        (
            "SpeedWall_CircuitRace",
            Layout::TimeRepPosition,
            Circuit {
                time_ms: 98_000,
                rep: 11_000,
                position: 2,
                vehicle: vehicle(),
            }
            .into(),
        ),
        (
            "SpeedWall_DriftTrial",
            Layout::ScoreRep,
            ScoreTrial {
                score: 42_000,
                rep: 11_000,
                vehicle: vehicle(),
            }
            .into(),
        ),
    ] {
        let h = Harness::with(
            event_logic::Content::new(fixture::event(), category.into(), layout).unwrap(),
        );
        let progress = nfs_world::speedwall::Progress {
            score_bits: 42_000f32.to_bits(),
            time_ms_bits: 98_000f32.to_bits(),
            rep_bits: 11_000f32.to_bits(),
            position: h.content.speedwall_position(finish).unwrap(),
            event_id: h.content.speedwall_event(),
            vehicle: b"ID_CAR_TEST".to_vec(),
        };
        let request = h
            .listener
            .event_completion(&h.content, h.participant, 1, finish, 0, Some(&progress))
            .unwrap()
            .unwrap();
        let completion = request.event.unwrap();
        assert_eq!(completion.kind, category);
        assert_eq!(completion.layout, layout, "{category}");
        assert_eq!(completion.speedwall, Some(expected), "{category}");
        // A progress that disagrees with the finish is refused.
        let wrong = nfs_world::speedwall::Progress {
            position: progress.position + 1,
            ..progress.clone()
        };
        assert!(
            h.listener
                .event_completion(&h.content, h.participant, 1, finish, 0, Some(&wrong))
                .is_err()
        );
        // Without progress (a bust, a quit, no vehicle content) nothing is
        // recorded: no row and no attempt (E1288: mro-easy time_trial_027
        // counted one of two runs; the arrest sent no registry 93).
        let bare = h
            .listener
            .event_completion(&h.content, h.participant, 1, finish, 0, None)
            .unwrap()
            .unwrap();
        assert_eq!(bare.event.unwrap().speedwall, None);
    }
}

/// E1288 C5, 40 of 40 official registry-93 entries: a wall reports the stat
/// its layout ranks and 0 in the other field. Time walls send score 0 and
/// the total race time; Score walls time 0 and the final score (E1026 D3:
/// 52,970 = the contest's final player score). The old server sent the drift
/// contest's 120 s event time (`verify/reg93-ours-old.txt`).
#[test]
fn progress_zeroes_the_field_its_wall_does_not_rank() {
    use nfs_services::speedwall::Layout;
    let (listener, car) = raced_listener();
    let properties = std::collections::BTreeMap::new();
    let finish = Finish {
        race_ms: 120_000,
        position: 1,
        participants: 4,
        score: Some(52_970),
    };
    let results = || event_logic::Results {
        finish,
        properties: &properties,
        awards: None,
    };
    for (layout, score, time) in [
        (Layout::ScoreRepPosition, 52_970., 0.),
        (Layout::ScoreRep, 52_970., 0.),
        (Layout::TimeRepPosition, 0., 120_000.),
        (Layout::TimeRep, 0., 120_000.),
    ] {
        let content =
            event_logic::Content::new(fixture::event(), "SpeedWall_Constructed".into(), layout)
                .unwrap();
        let progress = listener
            .event_speedwall(&content, &listener.players, car, results())
            .unwrap()
            .unwrap();
        assert_eq!(
            (
                f32::from_bits(progress.score_bits),
                f32::from_bits(progress.time_ms_bits)
            ),
            (score, time),
            "{layout:?}"
        );
        assert_eq!(progress.position, 1);
        progress.encode().unwrap();
    }
}

/// A listener whose owned car has installed vehicle information, as the
/// configured runtime resolves the raced car for Speedwall progress.
pub(in crate::net::players) fn raced_listener() -> (PlayerListener, u16) {
    use crate::vehicle_content::{
        GarageContent,
        population::{Inventory, Owner, tests as population_tests},
    };
    use nfs_world::replication::players::Request;
    let (mut population, mut players, _, layout, items, _) = population_tests::fixture();
    let (mut document, classes, _) = crate::vehicle_content::tests::fixture();
    document["vehicles"][0]["vehicle_info"] = serde_json::json!({"bundle": 0xf123_4567u32, "short_name": "ID_CAR_CONSTRUCTED_SHORT_NAME"});
    let vehicles = crate::vehicle_content::Content::from_json(&document, &classes).unwrap();
    let persona = fixture::PERSONA;
    let player = players
        .create(
            HOST_SELECTOR as u8,
            persona,
            Request {
                name: b"Driver".to_vec(),
                flag: false,
                slot: 0,
            },
        )
        .unwrap()
        .unwrap()
        .id;
    let participant = players
        .join(HOST_SELECTOR as u8, persona, player)
        .unwrap()
        .unwrap()
        .id;
    players
        .create_actor(HOST_SELECTOR as u8, persona, participant)
        .unwrap();
    let inventory = Inventory {
        slots: nfs_world::garage::Slots::new([Some(1), None, None, None, None]).unwrap(),
        items,
    };
    let spawned = population
        .spawn(
            &mut players,
            Owner {
                connection: HOST_SELECTOR as u8,
                persona,
                participant,
            },
            inventory.clone(),
            &vehicles,
            &layout,
            [0.; 3],
        )
        .unwrap();
    let car = spawned.bindings[0].vehicle;
    let mut listener = PlayerListener::new(persona);
    listener.players = players;
    listener.inventory = Some(inventory);
    listener.vehicles = Some(Arc::new(GarageContent { vehicles, layout }));
    (listener, car)
}

/// E1280: the client's speed-wall store is keyed by the standard event of the
/// installed NarrativeToStandardEventMap, the ID it requests through 2050/20.
/// After the narrative "In The Driver's Seat" (`sprint_race_007_nar`, record
/// 3196290035) the official host sent progress for 1761118161; progress under
/// the narrative ID is a null-wall dereference in the client (RVA 0x4428b75).
#[test]
fn narrative_progress_is_keyed_by_the_standard_event_the_client_holds() {
    use nfs_content::events::recommendations::NarrativeEventMap;
    let mut event = fixture::event();
    event.game_mode_id = "gameplay/gamemodes/sprint_race_007_nar".into();
    let content = event_logic::Content::new(
        event,
        "sprint".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap();
    assert_eq!(content.record_id(), 3_196_290_035);
    assert_eq!(
        content.speedwall_event(),
        3_196_290_035,
        "unmapped until prepared"
    );
    let map = NarrativeEventMap::from_pairs([(3_196_290_035, 1_761_118_161)]).unwrap();
    let content = content.with_speedwall_event(&map);
    assert_eq!(
        content.record_id(),
        3_196_290_035,
        "the catalog keys the narrative record ID"
    );
    assert_eq!(
        content.standard_event(),
        1_761_118_161,
        "completions record under the standard event (E1283)"
    );
    let (listener, car) = raced_listener();
    let properties = std::collections::BTreeMap::new();
    let results = |position| event_logic::Results {
        finish: Finish {
            race_ms: 147_062,
            position,
            participants: 4,
            score: None,
        },
        properties: &properties,
        awards: None,
    };
    let progress = listener
        .event_speedwall(&content, &listener.players, car, results(1))
        .unwrap()
        .unwrap();
    assert_eq!(progress.event_id, 1_761_118_161);
    assert_eq!(progress.position, 1);
    assert_eq!(f32::from_bits(progress.time_ms_bits), 147_062.);
    assert_eq!(progress.vehicle, b"ID_CAR_CONSTRUCTED_SHORT_NAME".to_vec());
    progress.encode().unwrap();
    // The standard event and any event outside the map keep their record ID;
    // the native lookup converts once and never chains.
    let standard = fixture::content().with_speedwall_event(&map);
    assert_eq!(standard.record_id(), 1_761_118_161);
    assert_eq!(standard.speedwall_event(), 1_761_118_161);
    let chained = NarrativeEventMap::from_pairs([(1_761_118_161, 7)]).unwrap();
    assert_eq!(standard.with_speedwall_event(&chained).speedwall_event(), 7);
    assert_eq!(
        content.with_speedwall_event(&chained).speedwall_event(),
        3_196_290_035,
        "re-resolution starts from the record ID"
    );
    let unrelated =
        fixture::content().with_speedwall_event(&NarrativeEventMap::from_pairs([(5, 6)]).unwrap());
    assert_eq!(unrelated.speedwall_event(), 1_761_118_161);
    let unconfigured = PlayerListener::new(fixture::PERSONA);
    assert_eq!(
        unconfigured
            .event_speedwall(&unrelated, &unconfigured.players, car, results(2))
            .unwrap(),
        None,
        "reference harnesses without inventory send no progress"
    );
}

// Spec: LCH-DIA-002
#[test]
fn executes_lch_dia_002() {
    use crate::diagnostics::testing::{capture, records};
    let mut ids = None;
    let output = capture(|| {
        let mut h = finished();
        ids = Some((h.participant, h.race().event_id));
        h.run(8300, vec![]);
        h.listener
            .event_credit_committed(h.participant, h.race().credit_batch.unwrap());
        h.run(8500, vec![]);
        assert!(h.listener.pending_speedwalls.pop_front().is_some());
        assert!(h.race().awaiting_leave);
        h.run(8600, vec![h.leave()]);
        h.run(8700, vec![]);
    });
    let (participant, event) = ids.unwrap();
    let finished = records(&output, "race.finished");
    let retired = records(&output, "race.retired");
    assert_eq!((finished.len(), retired.len()), (1, 1), "{output}");
    for record in [&finished[0], &retired[0]] {
        assert_eq!(record["fields"]["participant"], participant);
        assert_eq!(record["fields"]["event_id"], event);
    }
    assert_eq!(finished[0]["fields"]["prior_phase"], "racing");
    assert!(finished[0]["fields"]["race_ms"].as_i64().unwrap() > 0);
    assert_eq!(retired[0]["fields"]["prior_phase"], "outro");
    assert_eq!(retired[0]["fields"]["reason"], "leave_processed");
}

// Spec: LCH-DIA-003
#[test]
fn also_lch_dia_003() {
    use crate::diagnostics::testing::{capture, records};
    let mut h = finished();
    let progress = h.race().speedwall.as_ref().unwrap().clone();
    let (mut host, _) = session(&h);
    h.listener.pending_speedwalls.push_back(progress.clone());
    let output = capture(|| {
        crate::net::queue_speedwalls(&mut h.listener, &mut host, 1).unwrap();
    });
    assert!(h.listener.pending_speedwalls.is_empty());
    let rows = records(&output, "leaderboard.queued");
    assert_eq!(rows.len(), 1, "{output}");
    let row = &rows[0]["fields"];
    assert_eq!(row["event_id"], progress.event_id);
    assert_eq!(row["position"], progress.position);
    for (field, bits) in [
        ("time_ms", progress.time_ms_bits),
        ("score", progress.score_bits),
        ("rep", progress.rep_bits),
    ] {
        assert_eq!(
            row[field].as_f64().unwrap(),
            f64::from(f32::from_bits(bits))
        );
    }
}
