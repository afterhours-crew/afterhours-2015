// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The outro's end (E1288): the client's ready event, or the installed
//! wanderoutro's 30 s server delay when the client never sends it, stops the
//! outro; the client's completion, or a local deadline after the Stop, ends it.
//! Constructed content and calls only.
use super::*;

fn all_rpcs(d: &Delivered) -> Vec<HostRpc> {
    d.rpcs
        .iter()
        .chain(d.entries.iter().flat_map(|e| &e.1))
        .copied()
        .collect()
}

/// The session validates slot calls against the bindings it has already
/// queued. Exercise the same frame budget and flush as a running world, with
/// a constructed score endpoint and participant in the portable race fixture.
#[test]
fn final_standings_reach_the_bound_score_logic_before_the_outro_deletes_it() {
    use crate::net::players::test_wire;
    use nfs_world::session::{Event, MAX_EAGER_NOTIFICATIONS};

    for count in [0, 3, MAX_EAGER_NOTIFICATIONS + 2] {
        let mut h = started();
        let (mut host, mut clock) = test_wire::session_with_world(&h.listener);
        let scores = [
            h.race().logics[&Logic::DrivingStyle],
            h.race().logics[&Logic::OngoingScore],
        ];
        let mut expected: Vec<_> = (0..count)
            .map(|i| {
                HostRpc::GameMode(nfs_world::game_mode::Call {
                    target: scores[i % scores.len()],
                    selector: 4 + (i % 3) as u16,
                    method: 0,
                    serial: nfs_protocol::world::rpc::Serial::new(0).unwrap(),
                    reference: Some(h.participant),
                    arguments: nfs_world::game_mode::Arguments::Word(i as u32),
                })
            })
            .collect();
        let other = telemetry_fire(h.race().logics[&Logic::Telemetry]);
        expected.insert(usize::from(count > MAX_EAGER_NOTIFICATIONS), other);
        expected.push(other);
        let mut out = Out {
            rpcs: expected.clone(),
            entries: vec![(packed(Vec::new(), Vec::new()), vec![other])],
            deleted: scores.to_vec(),
            finished_scores: scores.to_vec(),
            ..Out::default()
        };
        finish::order_final_standings(&mut out).unwrap();

        expected.push(other); // The entry that was already waiting.
        let ordered: Vec<_> = out
            .rpcs
            .iter()
            .chain(out.entries.iter().flat_map(|(_, before)| before))
            .copied()
            .collect();
        assert_eq!(ordered, expected);
        assert_eq!(
            out.deleted.as_slice(),
            if count == 0 { &scores[..] } else { &[] }
        );
        assert_eq!(out.entries.len(), 1 + usize::from(count > 0));
        assert!(out.entries.last().unwrap().0.deleted.is_empty());
        h.listener
            .outbound
            .extend_sections(packing::pack_deletions(Vec::new(), out.deleted));
        h.listener.outbound.extend_rpcs(out.rpcs);
        h.listener.queue_entries(out.entries);
        let mut calls = 0;
        for _ in 0..24 {
            test_wire::flush(&mut h.listener, &mut host).unwrap();
            clock += 50;
            for event in host.poll(clock).events {
                if let Event::RpcNotifications { count, .. } = event {
                    calls += count;
                }
            }
            if h.listener.outbound.len() == (0, 0, 0)
                && host.replication_progress().1 == 0
                && host.rpc_progress().1 == 0
            {
                break;
            }
        }
        assert_eq!(
            calls,
            expected.len(),
            "every standings and telemetry call was sent"
        );
        for score in scores {
            assert!(
                matches!(
                    host.queue_rpc(telemetry_fire(score)),
                    Err(nfs_world::session::Error::Replication(
                        replication::Error::UnknownObject
                    ))
                ),
                "the score logic was actually retired"
            );
        }
    }
}

fn stops(d: &Delivered) -> Vec<u16> {
    all_rpcs(d)
        .iter()
        .filter_map(|r| match r {
            HostRpc::SequenceStop(s) => Some(s.sequence),
            _ => None,
        })
        .collect()
}

/// The synthetic sprint finished at 7 s with the outro's authored wander and
/// speed-limit goals; returns the outro sequence.
fn finished() -> (Harness, u16) {
    let mut h = started();
    h.content = Arc::new(fixture::wander_content());
    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
    h.run(6_000, vec![h.checkpoint(6, 30.)]);
    h.run(7_000, vec![h.checkpoint(7, 60.)]);
    h.run(7_200, vec![]);
    let Some((Sequence::Outro, outro, false)) = h.race().sequence else {
        panic!("a running outro: {:?}", h.race().sequence)
    };
    assert_eq!(h.race().goals.len(), 2, "the outro's goals hold the car");
    (h, outro)
}

/// The outro was created at 7 s.
const FALLBACK_AT: u64 = 7_000 + OUTRO_FALLBACK_MS;

#[test]
fn outro_without_ready_event_stops_after_the_authored_30_s_delay() {
    let (mut h, outro) = finished();
    let gm = h.race().game_mode;
    let goals = h.race().goals.clone();
    for now in [8_000, 20_000, FALLBACK_AT - 1] {
        assert!(stops(&h.run(now, vec![])).is_empty(), "no Stop at {now} ms");
    }
    assert_eq!(h.race().sequence, Some((Sequence::Outro, outro, false)));
    let mut stop = None;
    let output = crate::diagnostics::testing::capture(|| {
        stop = Some(h.run(FALLBACK_AT, vec![]));
    });
    let stop = stop.unwrap();
    assert_eq!(stops(&stop), vec![outro], "one Stop on the outro");
    assert_eq!(all_rpcs(&stop).len(), 1);
    assert!(output.contains("WARN"), "{output}");
    assert!(output.contains("owned event outro fallback"), "{output}");
    assert!(output.contains("producer=\"event outro\""), "{output}");
    assert_eq!(h.race().sequence, Some((Sequence::Outro, outro, true)));
    // A late ready report after the fallback's Stop is silent.
    assert!(all_rpcs(&h.run(FALLBACK_AT + 50, vec![logic(OUTRO_READY, outro)])).is_empty());
    // The client's completion ends the outro as after a reported one: the
    // goals go with it, the cooldown appears, driving resumes.
    let ended = h.run(FALLBACK_AT + 100, vec![h.completed(outro)]);
    assert!(ended.deleted().contains(&outro));
    assert!(goals.iter().all(|g| ended.deleted().contains(g)));
    assert!(h.race().goals.is_empty());
    assert_eq!(
        ended.created().len(),
        2,
        "cooldown logic and the Actor's release"
    );
    assert_eq!(h.race().exit, Some(Exit::Completed));
    assert!(!h.listener.event_suspended.contains(&h.participant));
    let ending = h.run(FALLBACK_AT + 300, vec![]).calls();
    assert!(
        ending.contains(&(gm, 0, 1, None)),
        "the final states and the departure request follow: {ending:?}"
    );
    // The completion deadline of the fallback's Stop finds nothing to end.
    let later = h.run(FALLBACK_AT + OUTRO_COMPLETION_MS, vec![]);
    assert!(later.deleted().is_empty() && stops(&later).is_empty());
}

#[test]
fn outro_ready_before_the_fallback_wins_and_the_fallback_is_silent() {
    let (mut h, outro) = finished();
    // E1288: the client reports ready 9.2-20.1 s after the outro's creation
    // and repeats it every frame until the outro goes.
    let ready = 7_000 + 9_300;
    let stop = h.run(ready, vec![logic(OUTRO_READY, outro)]);
    assert_eq!(stops(&stop), vec![outro]);
    for i in 1..=11 {
        let repeat = h.run(ready + i * 33, vec![logic(OUTRO_READY, outro)]);
        assert!(
            all_rpcs(&repeat).is_empty() && repeat.sections.is_empty(),
            "repeat {i} is silent"
        );
    }
    let ended = h.run(ready + 400, vec![h.completed(outro)]);
    assert!(ended.deleted().contains(&outro));
    h.run(ready + 600, vec![]);
    for now in [
        FALLBACK_AT - 1,
        FALLBACK_AT,
        FALLBACK_AT + OUTRO_COMPLETION_MS,
    ] {
        let quiet = h.run(now, vec![]);
        assert!(stops(&quiet).is_empty(), "no second Stop at {now} ms");
        assert!(!quiet.deleted().contains(&outro));
    }
}

#[test]
fn outro_stop_without_client_completion_ends_after_the_completion_deadline() {
    // After the client's ready event.
    let (mut h, outro) = finished();
    let goals = h.race().goals.clone();
    assert_eq!(
        stops(&h.run(8_000, vec![logic(OUTRO_READY, outro)])),
        vec![outro]
    );
    let early = h.run(8_000 + OUTRO_COMPLETION_MS - 1, vec![]);
    assert!(early.deleted().is_empty());
    assert_eq!(h.race().sequence, Some((Sequence::Outro, outro, true)));
    let mut ended = None;
    let output = crate::diagnostics::testing::capture(|| {
        ended = Some(h.run(8_000 + OUTRO_COMPLETION_MS, vec![]));
    });
    let ended = ended.unwrap();
    assert!(output.contains("WARN"), "{output}");
    assert!(output.contains("outro completion fallback"), "{output}");
    assert!(output.contains("producer=\"event outro\""), "{output}");
    assert!(ended.deleted().contains(&outro));
    assert!(goals.iter().all(|g| ended.deleted().contains(g)));
    assert_eq!(ended.created().len(), 2, "cooldown and the Actor's release");
    assert!(h.race().sequence.is_none());
    assert_eq!(h.race().exit, Some(Exit::Completed));
    // It ran once: the Ending follows; a late completion and the outro's own
    // fallback change nothing.
    let gm = h.race().game_mode;
    assert!(
        h.run(8_000 + OUTRO_COMPLETION_MS + 200, vec![])
            .calls()
            .contains(&(gm, 0, 1, None))
    );
    let late = h.run(8_000 + OUTRO_COMPLETION_MS + 300, vec![h.completed(outro)]);
    assert!(late.deleted().is_empty() && late.created().is_empty());
    // (The cooldown logic goes after its 10 s lifetime.)
    h.run(8_000 + OUTRO_COMPLETION_MS + COOLDOWN_MS, vec![]);
    let quiet = h.run(FALLBACK_AT, vec![]);
    assert!(stops(&quiet).is_empty() && quiet.deleted().is_empty());

    // After the fallback's own Stop.
    let (mut h, outro) = finished();
    assert_eq!(stops(&h.run(FALLBACK_AT, vec![])), vec![outro]);
    assert!(
        h.run(FALLBACK_AT + OUTRO_COMPLETION_MS - 1, vec![])
            .deleted()
            .is_empty()
    );
    let ended = h.run(FALLBACK_AT + OUTRO_COMPLETION_MS, vec![]);
    assert!(ended.deleted().contains(&outro));
    assert_eq!(h.race().exit, Some(Exit::Completed));
}

/// Two humans racing the same event 5 s apart: each outro's fallback is due
/// 30 s after its own creation and stops only that outro. A timer naming
/// another sequence (a stale one) stops nothing.
#[test]
fn outro_fallback_timers_are_per_participant() {
    use nfs_world::replication::players::Request;
    let mut h = Harness::new();
    h.listener.outbound.rpcs.clear();
    let first = h.participant;
    let second_car = 4001;
    let second = {
        let players = &mut h.listener.players;
        let player = players
            .create(
                HOST_SELECTOR as u8,
                fixture::PERSONA,
                Request {
                    name: b"Second".to_vec(),
                    flag: false,
                    slot: 1,
                },
            )
            .unwrap()
            .unwrap()
            .id;
        let participant = players
            .join(HOST_SELECTOR as u8, fixture::PERSONA, player)
            .unwrap()
            .unwrap()
            .id;
        players
            .create_actor(HOST_SELECTOR as u8, fixture::PERSONA, participant)
            .unwrap();
        participant
    };
    h.listener.world_cars.insert(second_car, (second, true));
    let mut state = h.listener.event_state.clone();
    let mut out = Out::default();
    h.listener
        .event_join(
            &h.content,
            &h.listener.players,
            &mut state,
            second,
            &mut out,
        )
        .unwrap();
    h.listener.event_state = state;
    let crossing = |h: &Harness, participant: u16| {
        let t = 12.5f64.to_bits();
        rpc(
            &[h.scene(), participant],
            h.selector(2),
            2,
            &[(t >> 32, 32), (t & 0xffff_ffff, 32), (0, 32), (0, 7)],
        )
    };
    let checkpoint = |h: &Harness, car: u16, serializer: usize, seconds: f64| {
        let t = seconds.to_bits();
        rpc(
            &[h.scene(), car],
            h.selector(serializer),
            2,
            &[(t >> 32, 32), (t & 0xffff_ffff, 32), (0, 7)],
        )
    };
    let race = |h: &Harness, p: u16| {
        h.listener.event_state.entries[&p]
            .race
            .as_ref()
            .unwrap()
            .clone()
    };
    h.run(1_000, vec![crossing(&h, first), crossing(&h, second)]);
    let prompt = |h: &Harness, p: u16| {
        h.listener.event_state.entries[&p].areas[&h.content.record_id()].area[1]
    };
    let starts = vec![
        logic(START, prompt(&h, first)),
        logic(START, prompt(&h, second)),
    ];
    h.run(2_000, starts);
    h.run(2_100, vec![]);
    h.run(2_300, vec![]);
    let intros = [first, second].map(|p| race(&h, p).sequence.unwrap().1);
    h.run(
        3_000,
        intros
            .iter()
            .map(|&intro| logic(INTRO_READY, intro))
            .collect(),
    );
    let completions = [first, second]
        .map(|p| rpc(&[race(&h, p).sequence.unwrap().1, p], 0, 1, &[(0, 7)]))
        .to_vec();
    h.run(3_100, completions);
    h.run(3_200, vec![]);
    assert!(
        [first, second]
            .iter()
            .all(|&p| race(&h, p).phase == Phase::Racing)
    );
    h.run(6_000, vec![checkpoint(&h, h.car, 6, 30.)]);
    h.run(7_000, vec![checkpoint(&h, h.car, 7, 60.)]);
    h.run(11_000, vec![checkpoint(&h, second_car, 6, 35.)]);
    h.run(12_000, vec![checkpoint(&h, second_car, 7, 65.)]);
    let outros = [first, second].map(|p| match race(&h, p).sequence {
        Some((Sequence::Outro, outro, false)) => outro,
        other => panic!("{p}: {other:?}"),
    });
    assert_ne!(outros[0], outros[1]);
    // Stale timers: each names the other participant's outro.
    for (participant, sequence) in [(first, outros[1]), (second, outros[0])] {
        h.listener.event_state.steps.push_back((
            20_000,
            participant,
            Step::OutroFallback { sequence },
        ));
    }
    assert!(stops(&h.run(20_000, vec![])).is_empty());
    assert!(stops(&h.run(FALLBACK_AT - 1, vec![])).is_empty());
    assert_eq!(stops(&h.run(FALLBACK_AT, vec![])), vec![outros[0]]);
    assert!(
        !race(&h, second).sequence.unwrap().2,
        "the second still runs"
    );
    assert!(stops(&h.run(FALLBACK_AT + 4_999, vec![])).is_empty());
    // The first outro ends on its completion deadline at +2 s; the second
    // stops at its own +30 s.
    assert!(race(&h, first).sequence.is_none());
    assert_eq!(stops(&h.run(FALLBACK_AT + 5_000, vec![])), vec![outros[1]]);
    // The second human leaves free roam during its stopped outro: the
    // departure drops its timers, so its deadline never ends a later race.
    let mut state = h.listener.event_state.clone();
    let mut players = h.listener.players.clone();
    let mut suspended = h.listener.event_suspended.clone();
    let mut out = Out::default();
    h.listener
        .event_part(
            h.listener.events.as_deref().unwrap(),
            &mut players,
            &mut state,
            &mut suspended,
            second,
            &mut out,
        )
        .unwrap();
    assert!(out.deleted.contains(&outros[1]));
    assert!(
        !state.steps.iter().any(|(_, p, _)| *p == second),
        "no timer survives the departure"
    );
    h.listener.players = players;
    h.listener.event_state = state;
    h.listener.event_suspended = suspended;
    let after = h.run(FALLBACK_AT + 5_000 + OUTRO_COMPLETION_MS, vec![]);
    assert!(stops(&after).is_empty() && !after.deleted().contains(&outros[1]));
}

/// The outro's end reports the result: a live tutorial whose result reporter
/// takes the mode's category is committed (installed
/// `tutoriallogic_dragracevoice` on a drag). Its story request is part of
/// the pass's output: with the story queue full the whole outro-end pass
/// waits (nothing of it commits) and goes out with the request once the
/// queue drains, instead of committing the outro's end and dropping the
/// tutorial for the rest of the session.
#[test]
fn a_full_story_queue_holds_the_outro_end_with_its_reported_tutorial() {
    const CATEGORY: u32 = 0x92ca_66b7;
    let mut h = started();
    let mut event = crate::event_logic::tests::wander_content().event().clone();
    event.categories = [CATEGORY].into();
    h.content = Arc::new(
        event_logic::Content::new(
            event,
            "SpeedWall_SprintRace".into(),
            nfs_services::speedwall::Layout::TimeRep,
        )
        .unwrap(),
    );
    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
    let (tutorials, session) = crate::tutorials::tests::reporting([CATEGORY].into());
    let progression = Arc::new(
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_tutorials(tutorials),
    );
    h.listener.progression = Some(progression.clone());
    h.listener.tutorials.insert(h.participant, session);
    h.run(6_000, vec![h.checkpoint(6, 30.)]);
    h.run(7_000, vec![h.checkpoint(7, 60.)]);
    h.run(7_200, vec![]);
    let Some((Sequence::Outro, outro, false)) = h.race().sequence else {
        panic!("a running outro: {:?}", h.race().sequence)
    };
    assert_eq!(
        stops(&h.run(8_000, vec![logic(OUTRO_READY, outro)])),
        vec![outro]
    );
    let filler = crate::net::items::story::Request {
        participant: h.participant,
        player_index: 0,
        progression,
        action: crate::net::items::story::Action::Tutorial { key: 0 },
    };
    h.listener.story_pending = std::iter::repeat_n(filler, MAX_PENDING).collect();
    let tutorial = |h: &Harness| {
        h.listener
            .story_pending
            .iter()
            .filter(|r| {
                matches!(r.action, crate::net::items::story::Action::Tutorial { key } if key != 0)
            })
            .count()
    };
    let held = h.run(8_400, vec![h.completed(outro)]);
    assert!(
        !held.deleted().contains(&outro),
        "the outro's end waits for story room"
    );
    assert_eq!(h.race().sequence, Some((Sequence::Outro, outro, true)));
    h.listener.story_pending.clear();
    let ended = h.run(8_500, vec![]);
    assert!(ended.deleted().contains(&outro));
    assert_eq!(h.race().exit, Some(Exit::Completed));
    assert_eq!(
        tutorial(&h),
        1,
        "the reported result's tutorial is queued once"
    );
    h.run(8_700, vec![]);
    assert_eq!(tutorial(&h), 1);
}
