// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The event start sequence (E1288): the telemetry fire, the countdown frame
//! (countdown created stopping, race logics, route goal and pacing group) and
//! the race start on the host's timer, on constructed content.
use super::*;
use nfs_world::replication::{Initial, Update, pacing};

/// From the start volume to the intro's Stop; returns the intro.
fn intro_played(h: &mut Harness) -> u16 {
    h.listener.outbound.rpcs.clear();
    h.run(1_000, vec![h.start_crossing(2)]);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    h.run(2_000, vec![logic(START, area[1])]);
    h.run(2_100, vec![]);
    h.run(2_300, vec![]);
    let intro = h.race().sequence.unwrap().1;
    h.run(3_000, vec![logic(h.content.intro_ready(), intro)]);
    intro
}

fn records(d: &Delivered) -> Vec<&nfs_world::replication::Record> {
    d.sections
        .iter()
        .chain(d.entries.iter().map(|e| &e.0))
        .flat_map(|s| &s.records)
        .collect()
}

fn all_rpcs(d: &Delivered) -> Vec<HostRpc> {
    d.rpcs
        .iter()
        .chain(d.entries.iter().flat_map(|e| &e.1))
        .copied()
        .collect()
}

fn stops(d: &Delivered, sequence: u16) -> usize {
    all_rpcs(d)
        .iter()
        .filter(|r| matches!(r, HostRpc::SequenceStop(s) if s.sequence == sequence))
        .count()
}

/// The synthetic sprint with an authored countdown of `seconds`.
fn countdown_content(seconds: f32) -> event_logic::Content {
    let countdown = fixture::content().state(Gm::Countdown);
    let mut event = fixture::event();
    for state in &mut event.game_mode.lifecycle.states {
        if state.serializer == countdown {
            state.configuration = nfs_content::events::lifecycle::StateConfiguration::Countdown {
                sequence: ("gameplay/sequences/sequenceids/countdown".into(), 0),
                seconds,
            };
        }
    }
    event_logic::Content::new(
        event,
        "SpeedWall_SprintRace".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap()
}

/// E1288 R1-R4: every family creates the countdown sequence after the intro,
/// time trial included, already stopping with the human alone; the client
/// completes it and the host never stops it.
#[test]
fn countdown_is_created_stopping_for_every_family() {
    for (family, mut h) in [
        ("sprint", Harness::new()),
        ("time trial", Harness::with(time_trial_content())),
        ("sprint with opponents", ai::harness()),
    ] {
        let intro = intro_played(&mut h);
        let frame = h.run(3_100, vec![h.completed(intro)]);
        let Some((Sequence::Countdown, countdown, true)) = h.race().sequence else {
            panic!(
                "{family}: a stopping countdown, not {:?}",
                h.race().sequence
            )
        };
        let roots: Vec<_> = records(&frame)
            .into_iter()
            .filter(|r| r.initial.is_some())
            .filter_map(|r| sequence_root(r).map(|root| (r.id, root)))
            .collect();
        let [(id, (_, members, stopping))] = roots.as_slice() else {
            panic!("{family}: one sequence creation: {roots:?}")
        };
        assert_eq!(*id, countdown, "{family}");
        assert_eq!(members, &[h.participant], "{family}: the human alone");
        assert!(*stopping, "{family}: created stopping");
        assert_eq!(stops(&frame, countdown), 0, "{family}");
        let mut later = vec![h.run(3_200, vec![])];
        later.push(h.run(3_300, vec![h.completed(countdown)]));
        assert!(later[1].deleted().contains(&countdown), "{family}");
        later.push(h.run(3_400, vec![]));
        later.push(h.run(5_300, vec![]));
        for delivered in &later {
            assert_eq!(stops(delivered, countdown), 0, "{family}: no host Stop");
        }
        assert_eq!(h.race().phase, Phase::Racing, "{family}");
        assert!(h.race().sequence.is_none(), "{family}");
    }
}

/// E1288 R12 and the client's ordering of live sequences: the countdown is
/// numbered while the intro is still registered (official TT020: intro 0,
/// countdown 1), and never below another live sequence of the same manager.
#[test]
fn countdown_sequence_number_counts_the_intro() {
    use nfs_world::replication::players::Request;
    // One player: intro 0, countdown 1.
    let mut h = Harness::new();
    let intro = intro_played(&mut h);
    assert_eq!(
        initial_root(&h.world().get(intro).unwrap().initial),
        Some((0, vec![h.participant], false))
    );
    let frame = h.run(3_100, vec![h.completed(intro)]);
    let countdown = h.race().sequence.unwrap().1;
    let root = records(&frame)
        .into_iter()
        .find(|r| r.id == countdown)
        .and_then(sequence_root);
    assert_eq!(root, Some((1, vec![h.participant], true)));

    // A second player's intro on the shared manager is counted too.
    let mut h = Harness::new();
    let intro = intro_played(&mut h);
    let other = {
        let players = &mut h.listener.players;
        let player = players
            .create(
                2,
                88,
                Request {
                    name: b"Other".to_vec(),
                    flag: false,
                    slot: 0,
                },
            )
            .unwrap()
            .unwrap()
            .id;
        players.join(2, 88, player).unwrap().unwrap().id
    };
    let gm = h.race().game_mode;
    let theirs = h
        .content
        .sequence_creation(names::INTRO_SEQUENCE, h.world(), other, gm)
        .unwrap();
    let theirs = h
        .listener
        .players
        .spawn_entities(vec![theirs], h.content.creation_content())
        .unwrap()
        .remove(0)
        .id;
    assert_eq!(
        initial_root(&h.world().get(theirs).unwrap().initial).map(|r| r.0),
        Some(1)
    );
    let frame = h.run(3_100, vec![h.completed(intro)]);
    let countdown = h.race().sequence.unwrap().1;
    let root = records(&frame)
        .into_iter()
        .find(|r| r.id == countdown)
        .and_then(sequence_root)
        .unwrap();
    assert_eq!(root.0, 2, "both intros were live at its construction");
    // The countdown is the highest-numbered live sequence of the manager.
    let manager = h.content.manager(h.world(), names::INTRO_SEQUENCE).unwrap();
    assert_eq!(
        h.content
            .manager(h.world(), names::COUNTDOWN_SEQUENCE)
            .unwrap(),
        manager
    );
    for (id, object) in h.world().iter() {
        if let Some((number, _, _)) = initial_root(&object.initial)
            && id != countdown
        {
            assert!(number < root.0, "live sequence {id} numbered {number}");
        }
    }
}

/// E1288 R3, R5, R6, R8: one frame deletes the intro and creates the
/// countdown, the race logics, the pacing group and the human's route goal
/// before the human's countdown calls; the opponents' calls follow the
/// human's. The human's Actor lists the route with its control flag clear.
#[test]
fn countdown_frame_creates_race_logics_and_route_before_calls() {
    let mut h = ai::harness();
    let intro = intro_played(&mut h);
    let goals = h.race().goals.clone();
    let frame = h.run(3_100, vec![h.completed(intro)]);
    let race = h.race();
    let countdown = race.sequence.unwrap().1;
    let route = race.route.as_ref().unwrap();
    let group = route.pacing().unwrap();
    let opponents: Vec<u16> = race
        .ai
        .as_ref()
        .unwrap()
        .racers
        .members
        .iter()
        .map(|m| m.ids.participant)
        .collect();
    assert_eq!(route.members()[0], h.participant);
    assert_eq!(&route.members()[1..], opponents.as_slice());
    // Every creation rides the frame's sections (the same flush as the
    // calls, which the session sends after them), none an entry.
    assert!(frame.entries.is_empty());
    let created: Vec<u16> = frame
        .sections
        .iter()
        .flat_map(|s| &s.records)
        .filter(|r| r.initial.is_some())
        .map(|r| r.id)
        .collect();
    assert!(created.contains(&countdown));
    for logic in [
        Logic::AddSet(0),
        Logic::OngoingScore,
        Logic::ResultTracking,
        Logic::DrivingStyle,
    ] {
        assert!(created.contains(&race.logics[&logic]), "{logic:?}");
    }
    assert!(created.contains(&group));
    let actor = h
        .listener
        .players
        .owned_actor(HOST_SELECTOR as u8, h.listener.persona, h.participant)
        .unwrap();
    let listed = frame
        .sections
        .iter()
        .flat_map(|s| &s.records)
        .rfind(|r| r.id == actor)
        .unwrap();
    let Update::Actor(update) = &listed.update else {
        panic!()
    };
    let [goal, listed_group] = update.references_a.as_deref().unwrap() else {
        panic!("route goal and group: {update:?}")
    };
    assert_eq!(*listed_group, group);
    assert!(created.contains(goal));
    // E1288 §9 constraint A: no Actor update of the human sets its control
    // flag in this frame, and the Actor ends with it clear.
    for record in records(&frame).into_iter().filter(|r| r.id == actor) {
        assert!(
            !matches!(&record.update, Update::Actor(a) if a.flag_a == Some(true) || a.flag_b == Some(true)),
            "{record:?}"
        );
    }
    let Update::Actor(current) = &h.world().get(actor).unwrap().current else {
        panic!()
    };
    assert_eq!(current.flag_a, Some(false));
    assert_ne!(current.flag_b, Some(true));
    assert_eq!(current.references_a.as_deref(), Some(&[*goal, group][..]));
    // The intro, its logic and its goals go in the same frame.
    let deleted = frame.deleted();
    assert!(deleted.contains(&intro));
    assert!(goals.iter().all(|g| deleted.contains(g)));
    // The human's countdown entry first, then the opponents'.
    let gm = race.game_mode;
    let calls = frame.calls();
    let intro_state = h.content.spawner(names::INTRO_SEQUENCE).unwrap() as u16;
    let countdown_state = h.content.state(Gm::Countdown) as u16;
    assert_eq!(
        calls[..3],
        [
            (gm, intro_state, 1, Some(h.participant)),
            (gm, countdown_state, 0, Some(h.participant)),
            (gm, countdown_state, 2, None),
        ]
    );
    let first_opponent = calls
        .iter()
        .position(|c| c.3.is_some_and(|p| opponents.contains(&p)))
        .unwrap();
    assert_eq!(first_opponent, 3);
    for &p in &opponents {
        let theirs: Vec<_> = calls.iter().filter(|c| c.3 == Some(p)).copied().collect();
        assert_eq!(
            theirs,
            [
                (gm, intro_state, 1, Some(p)),
                (gm, countdown_state, 0, Some(p))
            ]
        );
    }
}

/// E1288 R9, R10: the race starts one host frame after the countdown frame,
/// without the client's completion, in the official order: Countdown `m1`,
/// Waypoints `m0`, the positions, the DNF deadline, then the car ID.
#[test]
fn race_start_calls_follow_the_official_order() {
    let order = |car, alone| {
        race_start_calls(7, 90., car, alone)
            .into_iter()
            .map(|(state, method, reference, _)| (state, method, reference))
            .collect::<Vec<_>>()
    };
    let p = Some(7);
    let head = [
        (Gm::Countdown, 1, p),
        (Gm::Waypoints, 0, p),
        (Gm::Positions, 0, p),
        (Gm::LocalPosition, 0, None),
        (Gm::Positions, 0, p),
        (Gm::Dnf, 0, p),
    ];
    let mut with_car = head.to_vec();
    with_car.push((Gm::Waypoints, 3, p));
    assert_eq!(order(Some(762_201_586), false), with_car);
    with_car.extend([(Gm::LocalPosition, 0, None), (Gm::Positions, 0, p)]);
    assert_eq!(order(Some(762_201_586), true), with_car);
    assert_eq!(order(None, false), head.to_vec());
    let car = race_start_calls(7, 90., Some(762_201_586), true)
        .into_iter()
        .find(|c| (c.0, c.1) == (Gm::Waypoints, 3))
        .unwrap();
    assert_eq!(car.3, Arguments::Word(762_201_586));

    // On the synthetic sprint (no car blueprint here): no countdown
    // completion is needed.
    let mut h = Harness::new();
    let intro = intro_played(&mut h);
    h.run(3_100, vec![h.completed(intro)]);
    let racing = h.run(3_200, vec![]);
    assert_eq!(h.race().phase, Phase::Racing);
    assert!(h.race().sequence.is_some(), "the countdown is still live");
    let gm = h.race().game_mode;
    let s = |state| h.content.state(state) as u16;
    let p = Some(h.participant);
    assert_eq!(
        racing.calls(),
        [
            (gm, s(Gm::Countdown), 1, p),
            (gm, s(Gm::Waypoints), 0, p),
            (gm, s(Gm::Positions), 0, p),
            (gm, s(Gm::LocalPosition), 0, None),
            (gm, s(Gm::Positions), 0, p),
            (gm, s(Gm::Dnf), 0, p),
            (gm, s(Gm::LocalPosition), 0, None),
            (gm, s(Gm::Positions), 0, p),
        ]
    );
    // The opponents' calls follow the human's, each with its car ID after
    // its DNF deadline.
    let mut h = ai::harness();
    let intro = intro_played(&mut h);
    h.run(3_100, vec![h.completed(intro)]);
    let racing = h.run(3_200, vec![]);
    let calls = racing.calls();
    let gm = h.race().game_mode;
    let s = |state| h.content.state(state) as u16;
    // The human's race start ends with its DNF deadline (no car blueprint
    // here); the standings tick that follows is not part of it.
    let human_last = calls
        .iter()
        .position(|c| c.3 == Some(h.participant) && (c.1, c.2) == (s(Gm::Dnf), 0))
        .unwrap();
    for member in &h.race().ai.as_ref().unwrap().racers.members {
        let p = Some(member.ids.participant);
        let theirs: Vec<_> = calls.iter().enumerate().filter(|(_, c)| c.3 == p).collect();
        let start = theirs
            .iter()
            .find(|(_, c)| (c.1, c.2) == (s(Gm::Countdown), 1))
            .unwrap();
        assert!(start.0 > human_last);
        let dnf = theirs
            .iter()
            .position(|(_, c)| (c.1, c.2) == (s(Gm::Dnf), 0))
            .unwrap();
        let car = theirs
            .iter()
            .position(|(_, c)| (c.0, c.1, c.2) == (gm, s(Gm::Waypoints), 3))
            .unwrap();
        assert!(dnf < car);
    }
}

/// E1288 R4: the client's completion only deletes the countdown, before or
/// after the race calls; a repeat changes nothing and schedules nothing.
#[test]
fn countdown_completion_only_deletes() {
    let mut h = Harness::new();
    let intro = intro_played(&mut h);
    h.run(3_100, vec![h.completed(intro)]);
    let countdown = h.race().sequence.unwrap().1;
    // Before the race calls (official TT020).
    let done = h.run(3_150, vec![h.completed(countdown)]);
    assert_eq!(done.deleted(), vec![countdown]);
    assert!(done.rpcs.is_empty() && done.created().is_empty());
    assert_eq!(h.race().phase, Phase::Countdown);
    assert!(h.world().get(countdown).is_none());
    let racing = h.run(3_200, vec![]);
    assert_eq!(h.race().phase, Phase::Racing);
    let started_calls = racing.calls().len();
    assert!(started_calls > 0);
    // A repeat after the race started is inert.
    let repeat = h.run(3_250, vec![h.completed(countdown)]);
    assert!(repeat.deleted().is_empty() && repeat.rpcs.is_empty());
    let later = h.run(3_400, vec![]);
    assert!(later.calls().is_empty(), "no second race start");
    // Neither does the fallback act on a completed countdown.
    let fallback = h.run(5_100, vec![]);
    assert!(fallback.deleted().is_empty());
}

/// Local policy: a countdown the client never completes is deleted after
/// 2 s with a warning naming its producer; the race already runs.
#[test]
fn countdown_without_completion_falls_back_with_warning() {
    let mut h = Harness::new();
    let intro = intro_played(&mut h);
    h.run(3_100, vec![h.completed(intro)]);
    let countdown = h.race().sequence.unwrap().1;
    h.run(3_200, vec![]);
    assert_eq!(h.race().phase, Phase::Racing);
    let early = h.run(5_099, vec![]);
    assert!(early.deleted().is_empty());
    assert!(h.world().get(countdown).is_some());
    let mut deleted = Vec::new();
    let output = crate::diagnostics::testing::capture(|| {
        deleted = h.run(5_100, vec![]).deleted();
    });
    assert_eq!(deleted, vec![countdown]);
    assert!(output.contains("WARN"), "{output}");
    assert!(output.contains("countdown completion fallback"), "{output}");
    assert!(output.contains("producer=\"event countdown\""), "{output}");
    assert!(h.race().sequence.is_none());
    assert!(h.world().get(countdown).is_none());
    // Nothing more, and a late completion is ignored.
    for now in [5_200, 7_100] {
        assert!(h.run(now, vec![]).deleted().is_empty());
    }
    let late = h.run(7_200, vec![h.completed(countdown)]);
    assert!(late.deleted().is_empty() && late.rpcs.is_empty());
}

/// A countdown authored above 0 s (no installed event) is created running and
/// stopped once at its deadline; its completion counts only after the Stop.
#[test]
fn positive_countdown_time_keeps_the_host_stop() {
    let mut h = Harness::with(countdown_content(1.0));
    assert!(!h.content.countdown_over_at_start().unwrap());
    let intro = intro_played(&mut h);
    let frame = h.run(3_100, vec![h.completed(intro)]);
    let Some((Sequence::Countdown, countdown, false)) = h.race().sequence else {
        panic!("a running countdown: {:?}", h.race().sequence)
    };
    let root = records(&frame)
        .into_iter()
        .find(|r| r.id == countdown)
        .and_then(sequence_root);
    assert_eq!(root, Some((1, vec![h.participant], false)));
    let mut seen = 0;
    seen += stops(&h.run(3_200, vec![]), countdown);
    // A completion before the Stop is not accepted.
    let early = h.run(3_500, vec![h.completed(countdown)]);
    assert!(early.deleted().is_empty());
    seen += stops(&early, countdown);
    seen += stops(&h.run(4_099, vec![]), countdown);
    assert_eq!(seen, 0);
    let stop = h.run(4_100, vec![]);
    assert_eq!(stops(&stop, countdown), 1, "one Stop at the deadline");
    assert_eq!(
        h.race().sequence,
        Some((Sequence::Countdown, countdown, true))
    );
    let done = h.run(4_200, vec![h.completed(countdown)]);
    assert_eq!(done.deleted(), vec![countdown]);
    for now in [4_300, 6_100, 6_200] {
        let later = h.run(now, vec![]);
        assert_eq!(stops(&later, countdown), 0);
        assert!(later.deleted().is_empty());
    }
}

/// E1288 R6, R7: a human racing without opponents gets the route goal and a
/// pacing group of its own at 0.5 in the countdown frame, refreshed unchanged
/// every 2001 ms, with the goal's progress per checkpoint; its finish
/// releases the goal and deletes the group; a later teardown is inert.
#[test]
fn lone_human_gets_route_and_pacing() {
    let mut h = Harness::new();
    let intro = intro_played(&mut h);
    let frame = h.run(3_100, vec![h.completed(intro)]);
    let route = h.race().route.as_ref().unwrap();
    assert_eq!(route.members(), &[h.participant]);
    let group = route.pacing().unwrap();
    let lone = Some(vec![pacing::Entry {
        participant: h.participant,
        value: 0x3F00_0000,
    }]);
    let records = records(&frame);
    let created = records.iter().find(|r| r.id == group).unwrap();
    assert!(matches!(created.initial, Some(Initial::AiPacingGroup)));
    assert_eq!(
        created.update,
        Update::AiPacingGroup(pacing::Update {
            entries: lone.clone()
        })
    );
    let goal = records
        .iter()
        .find(|r| matches!(r.initial, Some(Initial::GotoWaypointGoal(_))))
        .unwrap();
    assert_eq!(
        goal.update,
        Update::GotoWaypointGoal(nfs_world::replication::goto_waypoint::Update::Progress(
            Some([0, 0])
        ))
    );
    let goal = goal.id;
    let Update::Actor(actor) = &h.world().get(h.actor()).unwrap().current else {
        panic!()
    };
    assert_eq!(actor.references_a.as_deref(), Some(&[goal, group][..]));
    assert_eq!(actor.flag_a, Some(false));
    h.run(3_150, vec![h.completed(h.race().sequence.unwrap().1)]);
    h.run(3_200, vec![]);
    let refreshes = |d: &Delivered| -> Vec<Update> {
        d.sections
            .iter()
            .flat_map(|s| &s.records)
            .filter(|r| r.id == group && r.initial.is_none())
            .map(|r| r.update.clone())
            .collect()
    };
    assert!(refreshes(&h.run(5_100, vec![])).is_empty());
    let refreshed = h.run(5_101, vec![]);
    assert_eq!(
        refreshes(&refreshed),
        [Update::AiPacingGroup(pacing::Update {
            entries: lone.clone()
        })]
    );
    assert!(refreshes(&h.run(7_101, vec![])).is_empty());
    let crossed = h.run(7_102, vec![h.checkpoint(6, 7.)]);
    assert_eq!(
        refreshes(&crossed).len(),
        1,
        "the cadence holds through a crossing"
    );
    let progress: Vec<_> = crossed
        .sections
        .iter()
        .flat_map(|s| &s.records)
        .filter(|r| r.id == goal)
        .map(|r| r.update.clone())
        .collect();
    assert_eq!(
        progress,
        [Update::GotoWaypointGoal(
            nfs_world::replication::goto_waypoint::Update::Progress(Some([1, 1]))
        )]
    );
    // The finish releases the route and deletes the group.
    let finish = h.run(8_000, vec![h.checkpoint(7, 8.)]);
    assert!(finish.deleted().contains(&goal));
    assert!(finish.deleted().contains(&group));
    assert!(h.world().get(group).is_none() && h.world().get(goal).is_none());
    assert!(h.race().route.as_ref().unwrap().members().is_empty());
    // No refresh after the finish; the outro and departure leave it alone.
    for (now, inputs) in [(9_200, vec![]), (10_200, vec![])] {
        let d = h.run(now, inputs);
        assert!(refreshes(&d).is_empty());
    }
    let outro = h.race().sequence.unwrap().1;
    h.run(10_300, vec![logic(OUTRO_READY, outro)]);
    h.run(10_400, vec![h.completed(outro)]);
    h.run(10_600, vec![]);
    let left = h.run(10_700, vec![h.leave()]);
    assert!(!left.deleted().contains(&group));
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none()
    );
}

/// E1288 §5.3.7: the lone human's route goes with a leave, a restart choice
/// and the participant's departure from free roam.
#[test]
fn lone_human_route_is_released_on_leave_restart_and_disconnect() {
    let check = |h: &Harness, deleted: &[u16], group: u16, goal: u16| {
        assert!(deleted.contains(&group) && deleted.contains(&goal));
        assert!(h.world().get(group).is_none() && h.world().get(goal).is_none());
        let Update::Actor(actor) = &h.world().get(h.actor()).unwrap().current else {
            panic!()
        };
        assert_eq!(actor.references_a.as_deref(), Some(&[][..]));
    };
    let route = |h: &Harness| {
        let group = h.race().route.as_ref().unwrap().pacing().unwrap();
        let Update::Actor(actor) = &h.world().get(h.actor()).unwrap().current else {
            panic!()
        };
        (group, actor.references_a.as_ref().unwrap()[0])
    };
    for choice in [LEAVE, RESTART] {
        let mut h = started();
        if choice == RESTART {
            super::restart::configure(&mut h);
        }
        let (group, goal) = route(&h);
        let target = h.race().logics[&if choice == RESTART {
            Logic::Restart
        } else {
            Logic::Leave
        }];
        let chosen = h.run(5_000, vec![logic(choice, target)]);
        check(&h, &chosen.deleted(), group, goal);
        assert!(h.race().route.is_none());
        h.run(5_100, vec![]);
        let left = h.run(5_200, vec![h.leave()]);
        assert!(!left.deleted().contains(&group));
    }
    // Leaving free roam mid-race.
    let mut h = started();
    let (group, goal) = route(&h);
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
            h.participant,
            &mut out,
        )
        .unwrap();
    h.listener.players = players;
    check(&h, &out.deleted, group, goal);
}

/// Two humans on one host: each has its own fire, countdown and pacing group
/// listing only itself; one leaving does not touch the other's.
#[test]
fn two_players_have_isolated_routes_and_fires() {
    use nfs_world::replication::players::Request;
    let mut h = Harness::new();
    h.listener.outbound.rpcs.clear();
    let first = h.participant;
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
    h.listener.world_cars.insert(4001, (second, true));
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
    let fired = h.run(2_300, vec![]);
    let fires: Vec<_> = fired
        .rpcs
        .iter()
        .filter(|r| matches!(r, HostRpc::Event(_)))
        .copied()
        .collect();
    assert_eq!(
        fires,
        [
            telemetry_fire(race(&h, first).logics[&Logic::Telemetry]),
            telemetry_fire(race(&h, second).logics[&Logic::Telemetry]),
        ]
    );
    for p in [first, second] {
        let intro = race(&h, p).sequence.unwrap().1;
        h.run(3_000, vec![logic(INTRO_READY, intro)]);
    }
    let completions = [first, second]
        .map(|p| rpc(&[race(&h, p).sequence.unwrap().1, p], 0, 1, &[(0, 7)]))
        .to_vec();
    h.run(3_100, completions);
    let mut groups = Vec::new();
    for p in [first, second] {
        let r = race(&h, p);
        assert!(matches!(r.sequence, Some((Sequence::Countdown, _, true))));
        let route = r.route.as_ref().unwrap();
        assert_eq!(route.members(), &[p]);
        let group = route.pacing().unwrap();
        let Some(Update::AiPacingGroup(pacing::Update {
            entries: Some(entries),
        })) = h.world().get(group).map(|o| o.current.clone())
        else {
            panic!()
        };
        assert_eq!(
            entries.iter().map(|e| e.participant).collect::<Vec<_>>(),
            [p]
        );
        groups.push(group);
    }
    assert_ne!(groups[0], groups[1]);
    // The second human leaves free roam: the first keeps its group and goal.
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
    assert!(out.deleted.contains(&groups[1]));
    assert!(!out.deleted.contains(&groups[0]));
    h.listener.players = players;
    h.listener.event_state = state;
    h.listener.event_suspended = suspended;
    assert!(h.world().get(groups[0]).is_some());
    assert_eq!(race(&h, first).route.as_ref().unwrap().members(), &[first]);
    let refreshed = h.run(5_101, vec![]);
    assert!(
        refreshed
            .sections
            .iter()
            .flat_map(|s| &s.records)
            .any(|r| r.id == groups[0])
    );
}

/// E1288 R11: one start fire per game mode on its own telemetry logic, after
/// the logic's creation went out; none for a participant gone before it, and
/// a new start fires again.
#[test]
fn telemetry_start_fires_once() {
    // A participant gone before the fire gets none.
    let mut h = Harness::new();
    h.listener.outbound.rpcs.clear();
    h.run(1_000, vec![h.start_crossing(2)]);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    h.run(2_000, vec![logic(START, area[1])]);
    let followed = h.run(2_100, vec![]);
    let telemetry = h.race().logics[&Logic::Telemetry];
    assert!(followed.created().contains(&telemetry));
    assert!(!followed.rpcs.iter().any(|r| matches!(r, HostRpc::Event(_))));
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
            h.participant,
            &mut out,
        )
        .unwrap();
    h.listener.players = players;
    h.listener.event_state = state;
    h.listener.event_suspended = suspended;
    let none = h.run(2_300, vec![]);
    assert!(!none.rpcs.iter().any(|r| matches!(r, HostRpc::Event(_))));

    // Once per game mode: `started` sees exactly one at +200 ms; no tick
    // repeats it.
    let mut h = started();
    let first = h.race().logics[&Logic::Telemetry];
    for now in [3_400, 5_000] {
        let d = h.run(now, vec![]);
        assert!(!d.rpcs.iter().any(|r| matches!(r, HostRpc::Event(_))));
    }
    // Leave and start again: the new game mode fires on its own logic.
    let leave = h.race().logics[&Logic::Leave];
    h.run(5_100, vec![logic(LEAVE, leave)]);
    h.run(5_200, vec![]);
    h.run(5_300, vec![h.leave()]);
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none()
    );
    h.run(5_400, vec![]);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    assert_eq!(area.len(), 3, "the prompt is back");
    h.run(6_000, vec![logic(START, area[1])]);
    h.run(6_100, vec![]);
    let second = h.race().logics[&Logic::Telemetry];
    assert_ne!(first, second);
    let fired = h.run(6_300, vec![]);
    let fires: Vec<_> = fired
        .rpcs
        .iter()
        .filter(|r| matches!(r, HostRpc::Event(_)))
        .copied()
        .collect();
    assert_eq!(fires, [telemetry_fire(second)]);
}

/// The AI fixture's driver with running free-roam scoring sessions (the
/// constructed scoring participants live on scene 101) and a stand-in donut
/// sound. Returns (harness, driving-style ghost, acquisition ghost, sound).
fn scored_with_sound() -> (Harness, u16, u16, u16) {
    use crate::scoring::Which;
    use nfs_world::replication::sublevel::{Content, Kind, Profile, ordinary};
    let mut h = super::ai::harness();
    let p = h.participant;
    let scenes = Content::new(vec![(101, Profile::new(false, &[Kind::Noop]).unwrap())]).unwrap();
    let (key, profile) = scenes.profiles().next().unwrap();
    let creation = ordinary::creation(
        60,
        key,
        None,
        Serial::new(0).unwrap(),
        &ordinary::unpopulated(profile).unwrap(),
        &scenes,
    )
    .unwrap();
    h.listener
        .players
        .create_scenes(&[60], vec![creation], &scenes)
        .unwrap();
    h.listener.scoring = Some(Arc::new(
        crate::scoring::tests::content_with_free_roam_cells(),
    ));
    h.listener.open_free_roam_scoring(p, 500).unwrap();
    let running = |which: Which| {
        h.listener.scoring_state.live[&p]
            .entities
            .iter()
            .find(|e| e.which == which)
            .map(|e| e.ghost)
            .unwrap()
    };
    let (driving, acquisition) = (running(Which::Scoring), running(Which::Acquisition));
    let creation = h
        .content
        .scene_logic_creation(names::IN_GAME_MODE, h.world(), p)
        .unwrap();
    let sound = h
        .listener
        .players
        .spawn_entities(vec![creation], h.content.creation_content())
        .unwrap()
        .remove(0)
        .id;
    h.listener.set_collectible_sound(p, sound);
    h.listener.outbound.sections.clear();
    h.listener.outbound.rpcs.clear();
    h.listener.outbound.entries.clear();
    (h, driving, acquisition, sound)
}

/// The start prompt's area logics after the start volume's crossing.
fn prompted(h: &mut Harness) -> Vec<u16> {
    super::restart::step(h, 1_000, vec![h.start_crossing(2)]);
    h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone()
}

fn lane_sections(sent: Vec<super::restart::Sent>) -> Vec<Option<Section>> {
    use super::restart::Sent;
    sent.into_iter()
        .filter_map(|sent| match sent {
            Sent::Section(section) => Some(Some(section)),
            Sent::Entry(_) => Some(None),
            Sent::Rpc(_) => None,
        })
        .collect()
}

/// Requalification K, R6/S5. Observed, official: the frame that deletes the
/// start-area logics also deletes `drivingstylescoringparticipantlogic` and
/// `donutsoundlogic` in 38 of 38 event starts of six decodes, and creates
/// the game mode in 29 of them (E1026 host frames at 99,996, 396,304,
/// 663,296, 918,094, 1,098,694 and 1,528,303 ms; E994 run 02 at 95,893 and
/// 275,790 ms; the mode follows one frame later in 9, E1026 at 1,734,894 ms
/// and E994 run 02 at 153,584 ms), and the starting
/// logics follow in the next frame with a replication section (E1026
/// 100,088 ms). Observed, ours (matrix amy-base): mode frame at 525,500 ms,
/// the two deletions alone at 525,550 and 525,600 ms, starting logics at
/// 525,650 ms. One queued section is one host frame, so both retirements
/// belong to the step's own last section, the AI registration step's raw
/// setup included.
#[test]
fn the_start_frame_retires_free_roam_scoring_and_the_donut_sound() {
    use super::restart::step;
    use crate::scoring::Which;
    let (mut h, driving, acquisition, sound) = scored_with_sound();
    let p = h.participant;
    let area = prompted(&mut h);
    let mut lane = lane_sections(step(&mut h, 2_000, vec![logic(START, area[1])]));
    assert_eq!(h.race().phase, Phase::Intro);
    let gm = h.race().game_mode;
    let mode = lane
        .iter()
        .position(|frame| {
            frame
                .as_ref()
                .is_some_and(|s| s.records.iter().any(|r| r.id == gm && r.initial.is_some()))
        })
        .expect("the game mode's frame");
    let frame = lane[mode].clone().unwrap();
    assert_eq!(frame.setup, Some(Setup::RawEscape([0; 3])), "AI step");
    for gone in area.iter().chain([&driving, &sound]) {
        assert!(
            frame.deleted.contains(gone),
            "{gone} is deleted in the mode frame: {:?}",
            frame.deleted
        );
    }
    assert!(
        frame.frame().unwrap().len() <= nfs_world::application::OUTBOUND_FRAME_BITS - 104,
        "one host frame"
    );
    assert_eq!(lane.len(), mode + 1, "nothing behind the mode frame");
    // Both objects left the world and their lanes; acquisition runs on, and
    // the retire still banks its zero group.
    assert!(h.world().get(driving).is_none() && h.world().get(sound).is_none());
    assert_eq!(h.listener.collectible_sound(p), None);
    let live = &h.listener.scoring_state.live[&p];
    assert!(live.entities.iter().all(|e| e.which != Which::Scoring));
    assert!(live.entities.iter().any(|e| e.ghost == acquisition));
    assert!(h.world().get(acquisition).is_some());
    assert_eq!(h.listener.scoring_state.zero_banks.len(), 1);
    // The next frame is the starting logics', one FOLLOW_MS later.
    lane.extend(lane_sections(step(&mut h, 2_050, vec![])));
    lane.extend(lane_sections(step(&mut h, 2_100, vec![])));
    let starting = h.race().scene.clone();
    assert!(!starting.is_empty());
    let next = lane
        .get(mode + 1)
        .and_then(Option::as_ref)
        .expect("a section directly after the mode frame");
    for id in &starting {
        assert!(
            next.records
                .iter()
                .any(|r| r.id == *id && r.initial.is_some())
        );
    }
    for gone in [driving, sound] {
        assert_eq!(
            lane.iter()
                .flatten()
                .filter(|s| s.deleted.contains(&gone))
                .count(),
            1,
            "{gone} is deleted once"
        );
    }
}

/// The ordering guards of the start frame's retirements (`outbound`: a
/// section sorts ahead of the calls of its flush epoch, and the session
/// refuses a call naming a deleted object). A sound that a waiting call
/// names stays for the sound pass; a scoring retire whose section carries
/// records keeps a section of its own behind the mode frame.
#[test]
fn the_start_frame_leaves_a_named_sound_and_a_retire_with_records() {
    use super::restart::step;
    let (mut h, driving, _, sound) = scored_with_sound();
    let p = h.participant;
    let area = prompted(&mut h);
    h.listener
        .outbound
        .push_rpc(HostRpc::Event(nfs_world::logic::Fire::single(
            22,
            None,
            EntityRef {
                ghost: sound,
                entity: 1,
            },
        )));
    let lane = lane_sections(step(&mut h, 2_000, vec![logic(START, area[1])]));
    assert_eq!(h.race().phase, Phase::Intro);
    assert_eq!(h.listener.collectible_sound(p), Some(sound));
    assert!(h.world().get(sound).is_some());
    assert!(lane.iter().flatten().all(|s| !s.deleted.contains(&sound)));
    assert!(lane.iter().flatten().any(|s| s.deleted.contains(&driving)));

    let (mut h, driving, acquisition, sound) = scored_with_sound();
    let area = prompted(&mut h);
    h.buffer_scoring_update(acquisition);
    let lane = lane_sections(step(&mut h, 2_000, vec![logic(START, area[1])]));
    let gm = h.race().game_mode;
    let mode = lane
        .iter()
        .flatten()
        .find(|s| s.records.iter().any(|r| r.id == gm && r.initial.is_some()))
        .expect("the game mode's frame");
    assert!(mode.deleted.contains(&sound));
    assert!(!mode.deleted.contains(&driving));
    let own = lane
        .iter()
        .flatten()
        .find(|s| s.deleted.contains(&driving))
        .expect("the retire's own section");
    assert!(own.records.iter().any(|r| r.id == acquisition));
}

/// E1288 R3, R8: the countdown frame's calls (the intro-state leave,
/// Countdown `m0` and the race clock, Countdown `m2`) go in the countdown
/// frame or later, never ahead of it, also when earlier output still waits
/// in the session. Before, they named only objects the client held, so the
/// session sent them ahead of a waiting departure's sections, a frame before
/// the countdown frame that clears the Actor's intro goals: the client got
/// the race clock while the intro goal still drove the car (seen on the
/// third race of one session, behind an opponent departure).
#[test]
fn countdown_calls_never_leave_ahead_of_the_countdown_frame_behind_a_backlog() {
    use crate::net::players::{returning, test_wire};
    use nfs_world::session::REPLICATION_INTERVAL_MS;
    let mut h = ai::harness();
    let intro = intro_played(&mut h);
    let (mut host, mut clock) = test_wire::session_with_world(&h.listener);
    // A world AI departure produced one tick before the intro's completion:
    // its calls with an empty section, then two more sections, each an entry
    // (official shape of a departure: calls, records, deletions). Here the
    // later two change only the race scene, which no countdown call names.
    let telemetry = h.race().logics[&Logic::Telemetry];
    let scene = h.scene();
    let mut record = h
        .world()
        .snapshot()
        .into_iter()
        .find(|r| r.id == scene)
        .unwrap();
    record.initial = None;
    let change = packed(vec![record], Vec::new());
    h.listener
        .outbound
        .push_entry((returning::empty_section(), vec![telemetry_fire(telemetry)]));
    h.listener.outbound.push_entry((change.clone(), Vec::new()));
    h.listener.outbound.push_entry((change, Vec::new()));
    test_wire::flush(&mut h.listener, &mut host).unwrap();
    assert_eq!(host.replication_progress().1, 3);
    clock += REPLICATION_INTERVAL_MS;
    host.poll(clock);
    assert_eq!(
        host.replication_progress().1,
        2,
        "the departure's calls left"
    );
    let (published, waiting) = host.rpc_progress();
    let published_before = published + waiting;

    // The intro completes one tick later: the countdown frame and its calls.
    h.listener.event_state.inputs.push_back(h.completed(intro));
    h.listener.advance_events(3_100).unwrap();
    let countdown = h.race().sequence.unwrap().1;
    let countdown_state = h.content.state(Gm::Countdown) as u16;
    let calls: Vec<HostRpc> = h.listener.outbound.rpcs.iter().copied().collect();
    assert!(
        calls.iter().any(|r| matches!(r, HostRpc::GameMode(c)
            if c.selector == countdown_state && c.method == 2)),
        "the race clock is among the frame's calls: {calls:?}"
    );
    assert!(
        h.listener.outbound.sections.iter().any(|s| s
            .records
            .iter()
            .any(|r| r.id == countdown && r.initial.is_some())),
        "the countdown frame creates the countdown"
    );
    test_wire::flush(&mut h.listener, &mut host).unwrap();
    assert_eq!(h.listener.outbound.len(), (0, 0, 0));
    // The session number of the countdown frame's last section.
    let (sent, waiting) = host.replication_progress();
    let countdown_frame = sent + waiting;
    assert!(
        waiting > 2,
        "the backlog is still ahead of the countdown frame"
    );
    for _ in 0..32 {
        clock += REPLICATION_INTERVAL_MS;
        host.poll(clock);
        let (sections_sent, _) = host.replication_progress();
        let (calls_sent, calls_waiting) = host.rpc_progress();
        assert!(
            calls_sent <= published_before || sections_sent >= countdown_frame,
            "a countdown call left with section {sections_sent}, ahead of the countdown frame {countdown_frame}"
        );
        if calls_waiting == 0 && host.replication_progress().1 == 0 {
            break;
        }
    }
    assert_eq!(host.rpc_progress(), (published_before + calls.len(), 0));
    assert_eq!(host.replication_progress().1, 0);
}

// Executes: EVT-START-001
// Spec: EVT-START-001
#[test]
fn executes_evt_start_001() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/events/start-sequence.feature"
        )),
        "EVT-START-001",
        || (Harness::new(), 0, 0),
        |(h, intro, countdown), keyword, step| {
            match (keyword, step) {
                ("Given", "the driver has accepted a road race and its intro is playing") => {
                    *intro = intro_played(h);
                    assert!(h.world().get(*intro).is_some());
                }
                ("When", "the client completes the intro sequence") => {
                    let frame = h.run(3100, vec![h.completed(*intro)]);
                    *countdown = h.race().sequence.unwrap().1;
                    assert!(frame.deleted().contains(intro));
                }
                (
                    "Then",
                    "the server creates the countdown for the human driver before the race begins",
                ) => {
                    assert_eq!(h.race().phase, Phase::Countdown);
                    assert_eq!(
                        initial_root(&h.world().get(*countdown).unwrap().initial),
                        Some((1, vec![h.participant], true))
                    );
                }
                ("When", "the client completes the countdown and the race clock starts") => {
                    assert_eq!(
                        h.run(3150, vec![h.completed(*countdown)]).deleted(),
                        [*countdown]
                    );
                    let start = h.run(3200, vec![]);
                    assert!(!start.calls().is_empty());
                }
                (
                    "Then",
                    "the server removes the countdown, the race is running and a repeated completion leaves the same race clock running",
                ) => {
                    assert_eq!(h.race().phase, Phase::Racing);
                    let clock = h.race().start.unwrap();
                    let repeat = h.run(3250, vec![h.completed(*countdown)]);
                    assert!(repeat.deleted().is_empty() && repeat.rpcs.is_empty());
                    assert!(h.run(3400, vec![]).calls().is_empty());
                    assert_eq!(h.race().start, Some(clock));
                }
                _ => return false,
            }
            true
        },
    );
}
