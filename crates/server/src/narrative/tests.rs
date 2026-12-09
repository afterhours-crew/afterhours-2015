// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Transition tests on the serialized host output of a narrative video
//! mission, against the official order of the Manu Easy StyleFMV01 cycle
//! (36.295-125.181 s) and the Spike two-trigger dispatch (r29720).
use super::*;
use nfs_content::{
    narrative::{Location, Mission},
    participant_logic::{Channel, Field, Layout, Owner as LogicOwner},
    prologue::movies::{Movie, Sequence},
    scoring::events::Identity,
};
use nfs_protocol::world::rpc::{Envelope, Limits, RouteProfile, Serial};
use nfs_world::{
    bits::BitWriter,
    fmv,
    replication::{
        entity::{self, Kind},
        sublevel,
    },
};

pub(crate) const PSM: u32 = 88;
pub(crate) const LOCATIONS: u32 = 71;
const STYLE: u64 = 2_805_556_753_615_123_311;
const SPEED: u64 = 77;
pub(crate) const ACCEPT: u32 = 1_793_430;
pub(crate) const SKIPPED: u32 = 11_885_939;
pub(crate) const FINISHED: u32 = 3_015_651;

fn identity(index: usize) -> Identity {
    Identity {
        asset: "a".into(),
        index,
        instances: vec![],
    }
}
fn sequence(state: usize) -> Sequence {
    Sequence {
        blueprint: "sequence".into(),
        reference: identity(1),
        state: (PSM, state),
    }
}
/// A location's serializers: channel `base`, marker `base + 1`, volume set
/// `base + 3` (the installed four-serializer location shape).
pub(crate) fn location(base: usize, sub_id: u32) -> Location {
    Location {
        instance: ("layer".into(), base),
        trigger: Layout {
            asset: entity::creation::Asset {
                bundle: 21,
                type_id: 3404,
                local_index: 0,
            },
            catalog: vec![(3404, 1)],
            scene_content_key: LOCATIONS,
            owner: LogicOwner::Scene,
            bus_count: 1,
            fields: vec![
                Field {
                    kind: Kind::Root,
                    channel: None,
                },
                Field {
                    kind: Kind::RpcReference,
                    channel: Some(Channel::Scene {
                        content_key: LOCATIONS,
                        serializer: base,
                    }),
                },
            ],
        },
        sub_id,
        volume: (LOCATIONS, base + 3),
        notification: (LOCATIONS, base + 1),
        teleport: None,
        intro: sequence(1),
        outro: sequence(3),
        spline: None,
        accept: ACCEPT,
        skipped: SKIPPED,
        finished: FINISHED,
        prompt: vec![(1, 4), (1, 6)],
        cancel: vec![(1, 5), (1, 7)],
    }
}
pub(crate) fn mission(objective: u64, location: usize, rows: Vec<(u32, u32)>) -> Mission {
    Mission {
        chapter: "gameplay/progression/missionchapters/style01".into(),
        objective,
        blueprint: "movie".into(),
        video: fmv::Video {
            bundle: 17,
            index: 19,
            count: 30,
        },
        state: (PSM, 2),
        enabled: identity(6),
        location,
        skip_rows: rows,
    }
}

struct Fixture {
    players: Players,
    content: Content,
    a: Owner,
    b: Owner,
}

fn fixture() -> Fixture {
    fixture_with(vec![
        mission(STYLE, 0, vec![(2, 38)]),
        mission(SPEED, 1, vec![(9, 96)]),
    ])
}
fn fixture_with(missions: Vec<Mission>) -> Fixture {
    let (mut players, authored, a, b) = crate::sequence_content::authored::tests::fixture();
    add_scenes(&mut players, [100, 101]);
    // The participants drive in free roam: each has its actor.
    for owner in [a, b] {
        players
            .create_actor(owner.connection, owner.persona, owner.participant)
            .unwrap()
            .unwrap();
    }
    Fixture {
        players,
        content: content_with(missions, authored),
        a,
        b,
    }
}
/// The participant state machine (`PSM`) and narrative-locations
/// (`LOCATIONS`) scenes as levels `ids`.
pub(crate) fn add_scenes(players: &mut Players, ids: [u16; 2]) {
    let rpc = sublevel::Kind::Rpc;
    let scenes = sublevel::Content::new(vec![
        (
            PSM,
            sublevel::Profile::new(false, &[sublevel::Kind::Noop, rpc, rpc, rpc]).unwrap(),
        ),
        (
            LOCATIONS,
            sublevel::Profile::new(false, &[&[sublevel::Kind::Noop][..], &[rpc; 8]].concat())
                .unwrap(),
        ),
    ])
    .unwrap();
    players
        .create_scenes(
            &ids,
            vec![
                sublevel::passive::creation(ids[0], PSM, Serial::new(10).unwrap(), &scenes)
                    .unwrap(),
                sublevel::passive::creation(ids[1], LOCATIONS, Serial::new(11).unwrap(), &scenes)
                    .unwrap(),
            ],
            &scenes,
        )
        .unwrap();
}
/// The narrative content of `missions` at the Diner (location 0, with its
/// intro's spline) and a second location, with `authored` movies.
pub(crate) fn content_with(
    missions: Vec<Mission>,
    authored: crate::sequence_content::authored::Authored,
) -> Content {
    // The Diner (sub-ID 6, its intro's spline) and a second location (the
    // Spike pool hall, here without a spline).
    let mut diner = location(1, 6);
    diner.spline = Some(nfs_content::prologue::sequences::Spline {
        asset: entity::creation::Asset {
            bundle: 21,
            type_id: 5371,
            local_index: 4,
        },
        catalog: vec![(5371, 6)],
        flag: false,
    });
    let catalog = Catalog {
        locations: vec![diner, location(5, 3)],
        missions,
        spawn_points: vec![],
    };
    let movie = |m: &Mission| {
        crate::prologue::movies::Content::for_test(
            Movie {
                objective: m.objective,
                blueprint: m.blueprint.clone(),
                video: m.video,
                state: m.state,
                before: sequence(1),
                after: sequence(3),
            },
            authored.clone(),
            2.0,
        )
    };
    let prepared = catalog.missions.iter().map(movie).collect();
    Content::new(catalog, prepared).unwrap()
}

/// One host call as the client receives it: (references, selector, method)
/// for an RPC, (ghost, entity, events, player) for a logic fire.
#[derive(Debug, PartialEq, Eq)]
enum Wire {
    Rpc(Vec<u16>, u16, u32),
    Fire(u16, u32, Vec<u32>, Option<i32>),
}
fn wire(call: HostRpc) -> Wire {
    if let HostRpc::Event(fire) = call {
        fire.encode().unwrap();
        return Wire::Fire(
            fire.target.ghost,
            fire.target.entity,
            fire.events.as_slice().to_vec(),
            fire.player,
        );
    }
    let bits = call.encode().unwrap();
    let envelope = Envelope::decode(
        bits.span(),
        Limits {
            max_input_bits: 4096,
            max_references: 4,
            max_payload_bytes: 256,
        },
    )
    .unwrap();
    let route = envelope.route(RouteProfile::ClientReceive).unwrap();
    Wire::Rpc(
        envelope.references().to_vec(),
        route.selector(),
        route.method_index(),
    )
}
fn wires(calls: Vec<HostRpc>) -> Vec<Wire> {
    calls.into_iter().map(wire).collect()
}
fn ack(scene: u16, selector: u16, participant: u16) -> BitWriter {
    let mut payload = BitWriter::new();
    payload.put(selector.into(), 9).put(3, 32).put(127, 7);
    let mut out = BitWriter::new();
    out.put(0, 32)
        .put(0, 32)
        .put(2, 8)
        .put(scene.into(), 13)
        .put(participant.into(), 13)
        .put(6, 9)
        .put_span(payload.span());
    out
}
fn set(ids: &[u64]) -> BTreeSet<u64> {
    ids.iter().copied().collect()
}

#[test]
fn a_video_mission_follows_the_official_host_order_from_enable_to_alive() {
    let Fixture {
        mut players,
        content,
        a,
        b,
    } = fixture();
    let mut session = Session::default();
    let enabled = set(&[STYLE]);
    let p = a.participant;
    let nl = players.objects().scene(LOCATIONS).unwrap();
    let psm = players.objects().scene(PSM).unwrap();
    // 1. Enable (Manu 345.498 s): trigger creation (sub-ID 6, the Diner's
    //    channel) and marker true (s18 m0 @narrativelocations) in one pass.
    let out = session
        .reconcile(&content, &mut players, p, &enabled, |_| false)
        .unwrap();
    let [record] = out.records.as_slice() else {
        panic!("{out:?}")
    };
    let trigger = record.id;
    match &record.initial {
        Some(nfs_world::replication::Initial::Entity { prefix, fields }) => {
            assert_eq!(prefix.sub_id, 6);
            assert_eq!(prefix.blueprint, nl);
            assert!(matches!(
                fields.as_slice(),
                [
                    entity::Initial::Root { reference, .. },
                    entity::Initial::RpcReference {
                        reference: channel,
                        target_selector: 0,
                        ..
                    }
                ] if *reference == p && *channel == nl
            ));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(wires(out.calls), [Wire::Rpc(vec![nl], 1, 0)]);
    // 2. The pass after: outside the volume, [5,7] (345.690 s); entering,
    //    [4,6] on the pass after the entry report (inferred: officially
    //    1.59 s after the client's s20 m2 at 377.509 s, at 379.100 s); a
    //    repeat pass sends nothing.
    let out = session
        .reconcile(&content, &mut players, p, &enabled, |_| false)
        .unwrap();
    assert_eq!(wires(out.calls), [Wire::Fire(trigger, 1, vec![5, 7], None)]);
    let out = session
        .reconcile(&content, &mut players, p, &enabled, |v| v == (LOCATIONS, 4))
        .unwrap();
    assert_eq!(wires(out.calls), [Wire::Fire(trigger, 1, vec![4, 6], None)]);
    assert!(
        session
            .reconcile(&content, &mut players, p, &enabled, |v| v == (LOCATIONS, 4))
            .unwrap()
            .calls
            .is_empty()
    );
    // 3. Accept (380.679 -> 380.800 s): the intro sequence and IntroState.
    let out = session
        .signal(
            &content,
            &mut players,
            a,
            EntityRef {
                ghost: trigger,
                entity: 1,
            },
            ACCEPT,
            &enabled,
            Some((7, 7)),
            10.0,
        )
        .unwrap()
        .unwrap();
    // The spline goal and the actor's goal list lead the frame (r18892:
    // ScriptedSplineGoal 2269 (21, 5371, 4), actor 710 references_a
    // [2269]), then the intro sequence.
    let [goal, assigned, sequence] = out.records.as_slice() else {
        panic!("{:?}", out.records)
    };
    let actor = players.owned_actor(a.connection, a.persona, p).unwrap();
    match &goal.initial {
        Some(nfs_world::replication::Initial::ScriptedSplineGoal(g)) => {
            assert_eq!(
                (g.definition.asset.bundle, g.definition.asset.type_id),
                (21, 5371)
            );
            assert_eq!(g.definition.asset.local_index, 4);
            assert!(!g.definition.flag);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(assigned.id, actor);
    assert!(matches!(
        &assigned.update,
        nfs_world::replication::Update::Actor(u)
            if u.references_a.as_deref() == Some(&[goal.id][..]) && u.flag_a.is_none()
    ));
    let (goal, intro) = (goal.id, sequence.id);
    // The listener's InWorldTeleport deletions of the accept frame are
    // recreated at the outro's completion (113.982 s seven deleted, 125.181 s
    // the same seven created).
    session.retire_captures(p, vec![22, 23, 27]);
    // IntroState enter is not in the accept's output: officially it follows
    // the sequence's creation and the client's start report (114.014 ->
    // 114.181 s; 380.846 -> 381.885 s).
    assert!(out.calls.is_empty(), "{:?}", wires(out.calls));
    assert_eq!(out.begun.map(|e| e.selector), Some(0));
    // The world deactivation removes the participant from the volume sets:
    // [5,7] (382.191 s).
    let out = session
        .reconcile(&content, &mut players, p, &enabled, |_| false)
        .unwrap();
    assert_eq!(wires(out.calls), [Wire::Fire(trigger, 1, vec![5, 7], None)]);
    // The actor's first flag two host frames after the accept (380.999 s),
    // once.
    let (records, calls) = session.advance(&content, &mut players, 10.1).unwrap();
    assert!(records.is_empty() && calls.is_empty());
    let (records, calls) = session.advance(&content, &mut players, 10.2).unwrap();
    assert!(calls.is_empty());
    assert!(matches!(
        records.as_slice(),
        [r] if r.id == actor && matches!(&r.update,
            nfs_world::replication::Update::Actor(u) if u.flag_a == Some(true))
    ));
    assert!(
        session
            .advance(&content, &mut players, 10.3)
            .unwrap()
            .0
            .is_empty()
    );
    // The intro's start and end reports (s3 m0 at 114.014 s, s4 m0 at
    // 120.214 s) are accepted on the playing intro only; the start report
    // releases IntroState enter (114.181 s), once.
    assert!(session.intro_report(intro, p, 2, 0).is_none());
    assert!(session.intro_report(intro, p, 3, 1).is_none());
    assert!(session.intro_report(intro, b.participant, 3, 0).is_none());
    assert!(session.intro_report(trigger, p, 3, 0).is_none());
    assert_eq!(
        wires(session.intro_report(intro, p, 3, 0).unwrap()),
        [Wire::Rpc(vec![psm, p], 0, 0)]
    );
    assert_eq!(session.intro_report(intro, p, 3, 0), Some(vec![]));
    assert_eq!(session.intro_report(intro, p, 4, 0), Some(vec![]));
    // 4. Intro completion (387.088 s): IntroState leave, FMV enter, video.
    let out = session
        .completed(
            &mut players,
            a,
            Completed {
                sequence: intro,
                participant: p,
            },
        )
        .unwrap()
        .unwrap();
    assert!(out.playing);
    assert_eq!(out.deleted, [intro]);
    assert_eq!(
        wires(out.calls),
        [
            Wire::Rpc(vec![psm, p], 0, 1),
            Wire::Rpc(vec![psm, p], 1, 0),
            Wire::Rpc(vec![psm, p], 1, 2),
        ]
    );
    // The video frame releases the goal with the actor (387.088 s: 2269 and
    // actor 710 deleted): the actor then retires; a second release is empty.
    assert_eq!(session.release_goal(&mut players, a).unwrap(), Some(goal));
    assert!(players.objects().get(goal).is_none());
    assert_eq!(session.release_goal(&mut players, a).unwrap(), None);
    assert!(matches!(
        players.objects().get(actor).map(|o| &o.current),
        Some(nfs_world::replication::Update::Actor(u))
            if u.references_a.as_deref().is_none_or(<[u16]>::is_empty)
    ));
    // 5. The client's pair (458.618 s): the skip telemetry row on the
    //    progression root for the player, then the completion: the
    //    trigger's deletion and the marker false (458.784 s).
    let video = |session: &mut Session, players: &mut Players, event| {
        session
            .signal(
                &content,
                players,
                a,
                EntityRef {
                    ghost: trigger,
                    entity: 1,
                },
                event,
                &enabled,
                Some((7, 7)),
                20.0,
            )
            .unwrap()
            .unwrap()
    };
    let out = video(&mut session, &mut players, SKIPPED);
    assert!(out.complete.is_empty());
    assert_eq!(wires(out.calls), [Wire::Fire(7, 2, vec![38], Some(7))]);
    let out = video(&mut session, &mut players, FINISHED);
    assert_eq!(out.complete, [STYLE]);
    assert_eq!(out.deleted, [trigger]);
    assert_eq!(wires(out.calls), [Wire::Rpc(vec![nl], 1, 1)]);
    assert!(players.objects().get(trigger).is_none());
    // A repeated pair completes nothing more.
    assert!(
        session
            .signal(
                &content,
                &mut players,
                a,
                EntityRef {
                    ghost: trigger,
                    entity: 1
                },
                FINISHED,
                &enabled,
                None,
                20.0
            )
            .unwrap()
            .is_none()
    );
    // The commit has not landed: the gate stays closed (no recreation).
    let out = session
        .reconcile(&content, &mut players, p, &enabled, |_| false)
        .unwrap();
    assert!(out.records.is_empty() && out.calls.is_empty());
    // 6. The FMV acknowledgement (458.643 s): FMV leave, OutroState enter
    //    and the outro sequence.
    let fmv = session.fmv_state(p).unwrap();
    session.clock(p, 20.0).unwrap();
    let out = session
        .receive(
            &content,
            &mut players,
            a,
            ack(fmv.scene, fmv.selector, p).span(),
            |_| Ok(vec![]),
        )
        .unwrap()
        .unwrap();
    assert_eq!(out.records.len(), 1);
    let outro = out.records[0].id;
    assert_eq!(
        wires(out.calls),
        [Wire::Rpc(vec![psm, p], 1, 1), Wire::Rpc(vec![psm, p], 2, 0)]
    );
    // The outro's host stop after its authored 2 s and one host update
    // (`movies::HOST_FINISH_UPDATE_MS`; 460.882 s, 21 frames after the
    // creation).
    for tick in [21.0, 22.0] {
        assert!(
            session
                .advance(&content, &mut players, tick)
                .unwrap()
                .1
                .is_empty()
        );
    }
    let (_, stops) = session.advance(&content, &mut players, 22.05).unwrap();
    assert!(matches!(stops.as_slice(), [HostRpc::SequenceStop(s)] if s.sequence == outro));
    // 7. Outro completion (461.183 s): OutroState leave; Alive follows from
    //    the lifecycle.
    let out = session
        .completed(
            &mut players,
            a,
            Completed {
                sequence: outro,
                participant: p,
            },
        )
        .unwrap()
        .unwrap();
    assert_eq!(wires(out.calls), [Wire::Rpc(vec![psm, p], 2, 1)]);
    assert_eq!(out.released.map(|e| e.selector), Some(2));
    assert_eq!(out.retired, [22, 23, 27]);
    assert_eq!(session.playing(p), None);
    // The commit lands: the mission is no longer enabled, nothing remains.
    let out = session
        .reconcile(&content, &mut players, p, &set(&[]), |_| false)
        .unwrap();
    assert!(out.records.is_empty() && out.calls.is_empty() && out.deleted.is_empty());
}

#[test]
fn video_events_pass_only_the_trigger_whose_accept_opened_its_gates() {
    // Spike r29720: the pair goes to both enabled triggers (2351, 412).
    let Fixture {
        mut players,
        content,
        a,
        ..
    } = fixture();
    let mut session = Session::default();
    let enabled = set(&[STYLE, SPEED]);
    let p = a.participant;
    let inside_pool = |v: (u32, usize)| v == (LOCATIONS, 8);
    for _ in 0..2 {
        session
            .reconcile(&content, &mut players, p, &enabled, inside_pool)
            .unwrap();
    }
    let diner = session.trigger(p, 0).unwrap();
    let pool = session.trigger(p, 1).unwrap();
    let send = |session: &mut Session, players: &mut Players, ghost, event| {
        session
            .signal(
                &content,
                players,
                a,
                EntityRef { ghost, entity: 1 },
                event,
                &enabled,
                Some((7, 5)),
                1.0,
            )
            .unwrap()
            .unwrap()
    };
    // Before any accept, a pair on either trigger is inert.
    for ghost in [diner, pool] {
        for event in [SKIPPED, FINISHED] {
            let out = send(&mut session, &mut players, ghost, event);
            assert!(out.calls.is_empty() && out.complete.is_empty());
        }
    }
    let out = send(&mut session, &mut players, pool, ACCEPT);
    assert_eq!(out.records.len(), 1);
    // The Diner's trigger stays closed while the pool hall's movie runs.
    for event in [SKIPPED, FINISHED] {
        let out = send(&mut session, &mut players, diner, event);
        assert!(out.calls.is_empty() && out.complete.is_empty() && out.deleted.is_empty());
    }
    let out = send(&mut session, &mut players, pool, SKIPPED);
    assert_eq!(wires(out.calls), [Wire::Fire(7, 9, vec![96], Some(5))]);
    let out = send(&mut session, &mut players, pool, FINISHED);
    assert_eq!(out.complete, [SPEED]);
    assert_eq!(out.deleted, [pool]);
    // The Diner's trigger and marker are untouched.
    assert_eq!(session.trigger(p, 0), Some(diner));
}

/// Regression (fmv-r3): the accept frame entered IntroState (`s54 m0`)
/// ahead of the intro sequence's creation, the reverse of both official
/// cycles. The enter now waits for the client's start report; an intro the
/// client completes without one enters IntroState before leaving it.
#[test]
fn intro_state_enter_follows_the_intro_start_report_or_leads_its_completion() {
    let Fixture {
        mut players,
        content,
        a,
        ..
    } = fixture();
    let p = a.participant;
    let psm = players.objects().scene(PSM).unwrap();
    let enabled = set(&[STYLE]);
    let inside = |v: (u32, usize)| v == (LOCATIONS, 4);
    let accept = |session: &mut Session, players: &mut Players| {
        for _ in 0..2 {
            session
                .reconcile(&content, players, p, &enabled, inside)
                .unwrap();
        }
        let trigger = session.trigger(p, 0).unwrap();
        let out = session
            .signal(
                &content,
                players,
                a,
                EntityRef {
                    ghost: trigger,
                    entity: 1,
                },
                ACCEPT,
                &enabled,
                None,
                1.0,
            )
            .unwrap()
            .unwrap();
        assert!(out.calls.is_empty());
        session.sequence(p).unwrap()
    };
    let complete = |session: &mut Session, players: &mut Players, intro| {
        let out = session
            .completed(
                players,
                a,
                Completed {
                    sequence: intro,
                    participant: p,
                },
            )
            .unwrap()
            .unwrap();
        wires(out.calls)
    };
    let video = [
        Wire::Rpc(vec![psm, p], 0, 1),
        Wire::Rpc(vec![psm, p], 1, 0),
        Wire::Rpc(vec![psm, p], 1, 2),
    ];
    // Reported: the enter leaves with the report, the completion only leaves.
    let mut session = Session::default();
    let mut world = players.clone();
    let intro = accept(&mut session, &mut world);
    assert_eq!(
        wires(session.intro_report(intro, p, 3, 0).unwrap()),
        [Wire::Rpc(vec![psm, p], 0, 0)]
    );
    assert_eq!(complete(&mut session, &mut world, intro), video);
    // Unreported: the completion enters, then leaves.
    let mut session = Session::default();
    let intro = accept(&mut session, &mut players);
    let mut expected = vec![Wire::Rpc(vec![psm, p], 0, 0)];
    expected.extend(video);
    assert_eq!(complete(&mut session, &mut players, intro), expected);
}

#[test]
fn an_accept_needs_its_own_prompted_trigger_and_one_enabled_mission() {
    let Fixture {
        mut players,
        content,
        a,
        b,
    } = fixture();
    let mut session = Session::default();
    let enabled = set(&[STYLE]);
    let p = a.participant;
    session
        .reconcile(&content, &mut players, p, &enabled, |_| true)
        .unwrap();
    let trigger = session.trigger(p, 0).unwrap();
    {
        let mut accept = |session: &mut Session, owner: Owner, entity, event| {
            session.signal(
                &content,
                &mut players,
                owner,
                EntityRef {
                    ghost: trigger,
                    entity,
                },
                event,
                &enabled,
                None,
                1.0,
            )
        };
        // No prompt was reported yet (the creation pass): refused, consumed.
        let out = accept(&mut session, a, 1, ACCEPT).unwrap().unwrap();
        assert!(out.records.is_empty() && out.begun.is_none());
        // Another participant's accept on this ghost is not its trigger.
        assert!(accept(&mut session, b, 1, ACCEPT).unwrap().is_none());
        // Another entity or event of the ghost is not a narrative signal.
        assert!(accept(&mut session, a, 2, ACCEPT).unwrap().is_none());
        assert!(accept(&mut session, a, 1, 42).unwrap().is_none());
    }
    session
        .reconcile(&content, &mut players, p, &enabled, |_| true)
        .unwrap();
    let mut accept = |session: &mut Session| {
        session
            .signal(
                &content,
                &mut players,
                a,
                EntityRef {
                    ghost: trigger,
                    entity: 1,
                },
                ACCEPT,
                &enabled,
                None,
                1.0,
            )
            .unwrap()
            .unwrap()
    };
    assert!(accept(&mut session).begun.is_some());
    // A repeated accept while the movie runs starts nothing.
    let out = accept(&mut session);
    assert!(out.records.is_empty() && out.begun.is_none());
    assert_eq!(session.playing(p), Some(STYLE));
}

#[test]
fn a_disabled_location_retires_its_trigger_and_marker_per_participant() {
    let Fixture {
        mut players,
        content,
        a,
        b,
    } = fixture();
    let mut session = Session::default();
    let nl = players.objects().scene(LOCATIONS).unwrap();
    // Never enabled: no marker false is news.
    let out = session
        .reconcile(&content, &mut players, a.participant, &set(&[]), |_| false)
        .unwrap();
    assert!(out.calls.is_empty() && out.records.is_empty());
    session
        .reconcile(
            &content,
            &mut players,
            a.participant,
            &set(&[STYLE]),
            |_| false,
        )
        .unwrap();
    session
        .reconcile(
            &content,
            &mut players,
            b.participant,
            &set(&[STYLE]),
            |_| false,
        )
        .unwrap();
    let ta = session.trigger(a.participant, 0).unwrap();
    let tb = session.trigger(b.participant, 0).unwrap();
    assert_ne!(ta, tb);
    let out = session
        .reconcile(&content, &mut players, a.participant, &set(&[]), |_| false)
        .unwrap();
    assert_eq!(out.deleted, [ta]);
    assert_eq!(wires(out.calls), [Wire::Rpc(vec![nl], 1, 1)]);
    assert_eq!(session.trigger(b.participant, 0), Some(tb));
    assert!(players.objects().get(tb).is_some());
    // A participant that is no longer owned is forgotten.
    session.retain(|p| p != b.participant);
    assert_eq!(session.trigger(b.participant, 0), None);
}

#[test]
fn content_refuses_movies_that_do_not_match_the_catalog() {
    let Fixture { content, .. } = fixture();
    let catalog = content.catalog.clone();
    let mut movies = content.movies.clone();
    movies.pop();
    assert!(Content::new(catalog.clone(), movies).is_err());
    let mut movies = content.movies.clone();
    movies.swap(0, 1);
    assert!(Content::new(catalog, movies).is_err());
}

/// Every installed mission prepares with its location's authored intro and
/// outro: the host stops follow those timers (official intro create ->
/// stop 113.982 -> 120.182 s and 380.800 -> 386.884 s, outro 122.981 ->
/// 124.982 s and 458.784 -> 460.882 s; host frames are about 0.1 s apart).
#[test]
fn installed_narrative_movies_prepare_with_their_official_sequence_timers() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let parent = entity::creation::Asset {
        bundle: 17,
        type_id: 3404,
        local_index: 0,
    };
    let content = Content::prepare(&mut index, parent).unwrap();
    assert_eq!(content.movies.len(), content.catalog.missions.len());
    // Authored clocks per intro, against the official create -> video
    // spans (each adds the client's completion and up to two host frames).
    for (index, mission) in content.catalog.missions.iter().enumerate() {
        let location = &content.catalog.locations[mission.location];
        let (intro, outro) = content.movie(index).unwrap().seconds();
        let expected = match location.intro.blueprint.as_str() {
            // Manu 113.982 -> 120.182 s and 380.800 -> 386.884 s; MRO
            // 671.049 -> 677.349 s (video).
            "gameplay/tests/narrativelocationoutlawsequence"
            | "gameplay/tests/narrativelocationstylesequence" => 6.0,
            // MRO 1,877.962 -> 1,886.162 s, Spike 579.827 -> 588.026 s.
            "gameplay/tests/narrativelocationcrewsequence"
            | "gameplay/tests/narrativelocationspeedsequence" => 8.0,
            other => panic!("{other}"),
        };
        assert!((intro - expected).abs() < 1e-3, "{intro}");
        // Manu 122.981 -> 124.982 s and 458.784 -> 460.882 s.
        assert_eq!(outro, 2.0);
        assert!(content.movie(index).unwrap().timed_outro());
    }
    assert!(content.mission_by_objective(STYLE).is_some());
}

/// The startup attachment (cli.rs): every installed mission's `Enabled` is a
/// modelled synced Bool of the main progression ghost, exactly its
/// invitation's read and its objective active, and a fresh account has
/// every narrative gate closed.
#[test]
fn installed_narrative_missions_attach_to_their_synced_gates() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let parent = entity::creation::Asset {
        bundle: 17,
        type_id: 3404,
        local_index: 0,
    };
    let content = Content::prepare(&mut index, parent).unwrap();
    let messages = crate::messages::Content::prepare(&mut index).unwrap();
    let bytes = nfs_content::progression::build(&mut index, &"00".repeat(32)).unwrap();
    let progression =
        crate::progression::Content::from_json(&serde_json::from_slice(&bytes).unwrap())
            .unwrap()
            .with_messages(messages)
            .with_narrative(content)
            .unwrap();
    let narrative = progression.narrative.as_ref().unwrap();
    assert_eq!(narrative.1.len(), narrative.0.catalog.missions.len());
    let (_, _, snapshot) = crate::progression::tests::local();
    let loaded = crate::progression::synced_bools::tests::tables()
        .view(&snapshot)
        .unwrap();
    let values = progression.synced_bools(&loaded).unwrap();
    assert!(values.unavailable.is_empty(), "{:?}", values.unavailable);
    for field in &narrative.1 {
        assert_eq!(values.values.get(field), Some(&false), "{field}");
    }
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`): StyleFMV01's
/// `Enabled` (style01 `#6 syncedand`) opens exactly when the mission is
/// active and `style_01_pho_invitefmv01_01` (1467366508) is read (official
/// E1026 flow 9: read 973.043 s, the trigger created 973.196 s), and no
/// other mission's opens with it; unread or completed it stays closed.
#[test]
fn installed_style_fmv01_gate_opens_on_its_read_invitation_and_active_objective() {
    const INVITATION: u32 = 1_467_366_508;
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let parent = entity::creation::Asset {
        bundle: 17,
        type_id: 3404,
        local_index: 0,
    };
    let content = Content::prepare(&mut index, parent).unwrap();
    let messages = crate::messages::Content::prepare(&mut index).unwrap();
    let bytes = nfs_content::progression::build(&mut index, &"00".repeat(32)).unwrap();
    let progression =
        crate::progression::Content::from_json(&serde_json::from_slice(&bytes).unwrap())
            .unwrap()
            .with_messages(messages)
            .with_narrative(content)
            .unwrap();
    let narrative = progression.narrative.as_ref().unwrap();
    let style = narrative
        .0
        .catalog
        .missions
        .iter()
        .position(|m| m.objective == STYLE)
        .unwrap();
    let field = narrative.1[style];
    let gates = |active: bool, completed: bool, read: Option<bool>| {
        let (_, _, mut snapshot) = crate::progression::tests::local();
        crate::progression::tests::store_objective(&mut snapshot, STYLE, active, completed);
        if let Some(read) = read {
            let column = crate::persistent::key;
            snapshot
                .tables
                .entry(column("StaticMessage"))
                .or_default()
                .rows
                .insert(
                    0,
                    nfs_storage::tables::Row::from([
                        (
                            column("Asset"),
                            nfs_storage::tables::Value::Int(INVITATION as i32),
                        ),
                        (
                            column("Read"),
                            nfs_storage::tables::Value::Int(i32::from(read)),
                        ),
                    ]),
                );
        }
        let loaded = crate::progression::synced_bools::tests::tables()
            .view(&snapshot)
            .unwrap();
        let values = progression.synced_bools(&loaded).unwrap();
        assert!(values.unavailable.is_empty(), "{:?}", values.unavailable);
        narrative
            .1
            .iter()
            .map(|f| (*f, values.values[f]))
            .collect::<BTreeMap<_, _>>()
    };
    let open = gates(true, false, Some(true));
    assert!(open[&field]);
    assert!(
        open.iter().all(|(f, v)| *f == field || !v),
        "only StyleFMV01 opens: {open:?}"
    );
    for (active, completed, read) in [
        (true, false, Some(false)),
        (true, false, None),
        (false, false, Some(true)),
        (true, true, Some(true)),
    ] {
        assert!(
            !gates(active, completed, read)[&field],
            "active {active}, completed {completed}, read {read:?}"
        );
    }
}

/// A mission attaches only through a modelled main-ghost Bool that is
/// exactly an invitation read and its objective active (one read, or any
/// of several), on a main objective.
#[test]
fn missions_attach_only_to_an_invitation_and_objective_gate() {
    use crate::progression::synced_bools::tests::{
        self as gates, EITHER, GATE, OBJECTIVE, UNMODELLED,
    };
    let progression = || {
        crate::progression::Content::from_json(&gates::gated())
            .unwrap()
            .with_messages(gates::messages())
    };
    let gated = |field: usize, objective: u64| {
        let mut m = mission(objective, 0, vec![(2, 38)]);
        m.enabled = gates::node(field);
        fixture_with(vec![m]).content
    };
    for field in [GATE, EITHER] {
        let attached = progression()
            .with_narrative(gated(field, OBJECTIVE))
            .unwrap();
        assert_eq!(attached.narrative.unwrap().1, [field]);
    }
    // An unmodelled Bool role, a gate of another objective, or a mission on
    // no main objective is refused.
    assert!(
        progression()
            .with_narrative(gated(UNMODELLED, OBJECTIVE))
            .is_err()
    );
    assert!(progression().with_narrative(gated(GATE, STYLE)).is_err());
}
