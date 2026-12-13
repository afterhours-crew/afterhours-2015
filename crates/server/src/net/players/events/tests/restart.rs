// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_world::{
    participants::{Bindings, Lifecycle, Outcome, Stage},
    replication::sublevel,
    spawn_points::{RELEASE, REQUEST},
};

// Spec: EVT-RST-001
#[test]
fn executes_evt_rst_001() {
    let mut h = started();
    configure(&mut h);
    let id = h.content.record_id();
    let mut sent = Vec::new();
    let mut destination = None;
    crate::feature_steps::run(
        include_str!("../../../../../../../specs/events/restart.feature"),
        "EVT-RST-001",
        || (),
        |_, kind, step| {
            match (kind, step) {
                ("Given", "a restartable road race is in progress") => {
                    assert_eq!(h.race().phase, Phase::Racing);
                    assert_eq!(h.listener.event_state.event_id(h.participant), Some(id));
                }
                ("When", "the player chooses Restart") => {
                    destination = Some(restart_round(&mut h, 5000, &mut sent));
                }
                ("Then", "the player returns to the start of the same race") => {
                    assert_eq!(
                        destination,
                        Some(h.content.event().restart.as_ref().unwrap()[0].position)
                    );
                    assert_eq!(
                        h.listener.participants.stage(h.participant),
                        Some(Stage::FreeRoam)
                    );
                }
                ("Then", "the server accepts a new start for that race") => {
                    start_again(&mut h, 6100, &mut sent);
                    assert_eq!(h.listener.event_state.event_id(h.participant), Some(id));
                    assert_eq!(h.race().phase, Phase::Intro);
                }
                _ => return false,
            }
            true
        },
    );
}

fn presentation_fixture(h: &mut Harness) {
    use crate::garage_logic::{GarageLogic, Which};
    use serde_json::json;
    let mut v = crate::garage_logic::tests::presentation_json();
    let mut alive = v["spawn"]["entities"][1].clone();
    alive["capture_id"] = json!(22);
    alive["blueprint"] = json!({"scene_content_key": fixture::RACE});
    alive["roles"][2] =
        json!({"kind":"channel", "scene_content_key":fixture::RACE, "scene_serializer":2});
    let mut definition = v["entry"]["entities"][0].clone();
    definition["blueprint"] = json!({"scene_content_key": fixture::RACE});
    definition["roles"][1] =
        json!({"kind":"channel", "scene_content_key":fixture::RACE, "scene_serializer":2});
    let entities = |ids: &[u16]| {
        ids.iter()
            .map(|id| {
                let mut d = definition.clone();
                d["capture_id"] = json!(id);
                d
            })
            .collect::<Vec<_>>()
    };
    v["spawn"] = json!({"scene_updates":[], "entities": entities(&[18,19,20,21])});
    v["entry"] = json!({"scene_updates":[], "entities":[]});
    v["vehicles"] = json!({"scene_updates":[], "entities":[]});
    for phase in [
        "exit",
        "arrive",
        "arrived",
        "world_ready",
        "world_spawn",
        "world_settled",
        "free_roam",
        "in_world_teleport",
        "in_world_arrival",
    ] {
        for event in v[phase]["events"].as_array_mut().unwrap() {
            event["target"] = json!({"scene_content_key": fixture::RACE});
        }
    }
    v["arrive"]["delete_capture_ids"] = json!([18, 19]);
    v["arrived"]["delete_capture_ids"] = json!([20]);
    v["arrived"]["entities"] = json!(entities(&[22, 23, 24]));
    v["arrived"]["entities"][0] = alive;
    v["return_requested"] = json!({"scene_updates":[], "entities":[],
        "events":[{"target":{"capture_id":22},"entity":1,"event":18}]});
    v["map_travel_confirmation"] = json!({"capture_id":22, "entity":2, "event":33});
    v["in_world_teleport"]["delete_capture_ids"] = json!([21, 22, 23, 24]);
    v["in_world_teleport"]["entities"] = json!(entities(&[18, 19, 20, 21]));
    v["in_world_arrival"]["delete_capture_ids"] = json!([18, 19]);
    // The harness's reputation thresholds stay, so credits still bank.
    let thresholds = nfs_services::reputation::Thresholds::new(vec![0, 5000]).unwrap();
    let logic = Arc::new(GarageLogic::from_json_with_reputation(&v, Some(thresholds)).unwrap());
    for which in [Which::Spawn, Which::Arrive, Which::Arrived] {
        PlayerListener::arrive_logic(
            Some(&logic),
            which,
            &mut h.listener.players,
            h.participant,
            &mut h.listener.logic_ghosts,
        )
        .unwrap();
    }
    h.listener.logic = Some(logic);
}

pub(super) fn configure(h: &mut Harness) {
    presentation_fixture(h);
    let mut event = h.content.event().clone();
    restartable(&mut event);
    h.content = Arc::new(
        event_logic::Content::new(
            event,
            "test".into(),
            nfs_services::speedwall::Layout::TimeRep,
        )
        .unwrap(),
    );
    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
    enter_free_roam(&mut h.listener, h.participant);
}

/// `configure` for a harness whose content is already `restartable` (it
/// keeps its own navigation and AI grid).
pub(super) fn configure_lifecycle(h: &mut Harness) {
    presentation_fixture(h);
    enter_free_roam(&mut h.listener, h.participant);
}

/// The event's restart grid and restart arrival sequence (`configure`).
pub(crate) fn restartable(event: &mut nfs_content::events::Event) {
    event.restart = Some(vec![
        nfs_content::events::restart::Destination {
            position: [20., 3., -15.],
            basis: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        },
        nfs_content::events::restart::Destination {
            position: [-20., 3., -15.],
            basis: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        },
    ]);
    let mut arrival = event.sequences[0].clone();
    arrival.layout.blueprint = names::RESTART_ARRIVAL.into();
    arrival.layout.asset.local_index = 39;
    arrival.layout.fields.truncate(1);
    arrival.layout.bus_count = 1;
    arrival.spawner = None;
    arrival.goto = None;
    arrival.wander = None;
    event.sequences.push(arrival);
}

pub(in crate::net::players) fn enter_free_roam(listener: &mut PlayerListener, participant: u16) {
    let mut gameplay = vec![sublevel::Kind::RpcReferences; 13];
    gameplay[0] = sublevel::Kind::Noop;
    gameplay[8..13].fill(sublevel::Kind::Rpc);
    let mut startup = vec![sublevel::Kind::RpcReferences; 117];
    startup[0] = sublevel::Kind::Noop;
    let mut garage = vec![sublevel::Kind::Rpc; 10];
    garage[0] = sublevel::Kind::Noop;
    let profiles = sublevel::Content::new(vec![
        (995, sublevel::Profile::new(false, &gameplay).unwrap()),
        (996, sublevel::Profile::new(false, &startup).unwrap()),
        (997, sublevel::Profile::new(false, &garage).unwrap()),
    ])
    .unwrap();
    let creations = [995, 996, 997]
        .into_iter()
        .enumerate()
        .map(|(i, key)| {
            sublevel::ordinary::creation(
                70 + i as u16,
                key,
                None,
                Serial::new(2).unwrap(),
                &sublevel::ordinary::unpopulated(profiles.profile(key).unwrap()).unwrap(),
                &profiles,
            )
            .unwrap()
        })
        .collect();
    listener
        .players
        .create_scenes(&[70, 71, 72], creations, &profiles)
        .unwrap();
    let records = listener.players.objects().snapshot();
    let mut life = Lifecycle::default();
    life.bind(&records, 995, 996).unwrap();
    life.bind_exit(&records, 996, 997).unwrap();
    let b = Bindings::from_records(&records, 995, 996).unwrap().unwrap();
    let receive = |life: &mut Lifecycle, endpoint: Endpoint, method| {
        let Input::Rpc(bytes, bits) = rpc(
            &[endpoint.scene, participant],
            endpoint.selector,
            method,
            &[(0, 7)],
        ) else {
            unreachable!()
        };
        life.receive(BitSpan::new(&bytes, 0, bits).unwrap(), |p| p == participant)
            .unwrap()
    };
    life.begin(participant).unwrap();
    life.set_garage([None; 5]).unwrap();
    receive(&mut life, b.inventory, 3);
    life.take_garage_bindings();
    life.finish_persistent(|_| true);
    assert!(life.begin_progression(participant));
    life.enter_garage_loading(participant);
    assert!(matches!(
        life.enter_customization(participant),
        Outcome::Advanced(_)
    ));
    let x = life.exit_bindings().unwrap();
    for (endpoint, method) in [(x.exit_request, 0), (x.state_77, 3), (x.ready_request, 0)] {
        assert!(matches!(
            receive(&mut life, endpoint, method),
            Outcome::Advanced(_)
        ));
    }
    life.take_exited();
    life.take_arriving();
    assert!(matches!(life.arrived(participant), Outcome::Advanced(_)));
    listener.participants = life;
    listener.event_state.active.insert(participant);
    listener.free_roam_presented.insert(participant);
}

// Spec: EVT-RST-001 (partly: a constructed race restarts and accepts a new start without driving Amy's actual course)
#[test]
fn restart_waits_for_acknowledgements_resumes_and_can_start_again_without_a_reward() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let target = h.race().logics[&Logic::Restart];
    // A blocked queue must retain both the request and its presentation state.
    // The step waits for its own earlier entry only; an unrelated entry no
    // longer holds it (E1282).
    h.listener
        .outbound
        .push_entry((packed(Vec::new(), Vec::new()), Vec::new()));
    h.listener.event_barrier = Some(h.listener.outbound.barrier());
    h.listener
        .event_state
        .inputs
        .push_back(logic(RESTART, target));
    let snapshot = h.world().snapshot();
    let roles = h.listener.logic_ghosts.clone();
    h.listener.advance_events(5000).unwrap();
    assert_eq!(h.world().snapshot(), snapshot);
    assert_eq!(h.listener.logic_ghosts, roles);
    assert_eq!(h.race().exit, None);
    h.listener.outbound.entries.clear();
    let exiting = h.run(5000, vec![]);
    assert_eq!(
        exiting
            .entries
            .iter()
            .flat_map(|e| &e.1)
            .filter_map(|rpc| match rpc {
                HostRpc::Event(fire) => Some(fire.event()),
                _ => None,
            })
            .collect::<Vec<_>>(),
        vec![22, 23],
        "hide the world and hold black before the delayed race HUD release",
    );
    assert!(h.listener.event_suspended.contains(&p));
    let loading = h.listener.logic_ghosts[&p].clone();
    assert_eq!(
        loading.keys().copied().collect::<Vec<_>>(),
        [18, 19, 20, 21]
    );
    assert!(roles[&p].values().all(|id| h.world().get(*id).is_none()));
    // The roles change in the choice pass's section (E994 row 7001), not
    // behind the pass's calls with the fades.
    assert_eq!(exiting.entries.len(), 1);
    let behind = &exiting.entries[0].0;
    assert!(roles[&p].values().all(|id| !behind.deleted.contains(id)));
    let deleted: Vec<u16> = exiting
        .sections
        .iter()
        .flat_map(|s| s.deleted.clone())
        .collect();
    assert!(roles[&p].values().all(|id| deleted.contains(id)));
    assert!(loading.values().all(|id| {
        exiting
            .sections
            .iter()
            .flat_map(|s| &s.records)
            .any(|r| r.id == *id && r.initial.is_some())
    }));
    h.run(5100, vec![]);
    let leave = h.leave();
    h.listener
        .outbound
        .push_entry((packed(Vec::new(), Vec::new()), Vec::new()));
    h.listener.event_barrier = Some(h.listener.outbound.barrier());
    h.listener.event_state.inputs.push_back(leave);
    let snapshot = h.world().snapshot();
    h.listener.advance_events(5200).unwrap();
    assert_eq!(h.world().snapshot(), snapshot);
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    // The relocation and its destination were taken at the choice; the
    // blocked leave changed nothing.
    assert!(h.listener.event_state.restart_chosen(p));
    assert_eq!(
        h.listener.event_state.restart_cursor[&h.content.record_id()],
        1
    );
    h.listener.outbound.entries.clear();
    let gm = h.race().game_mode;
    let left = h.run(5200, vec![]);
    // The mode goes as a section; free roam is left with a plain call once
    // the session took it, and the startup chain waits a frame more (E994
    // rows 7025, 7066, 7128).
    assert!(left.entries.is_empty(), "{:?}", left.entries);
    assert!(left.deleted().contains(&gm));
    assert!(
        left.calls().iter().all(|c| c.0 != gm),
        "no call on the leaving mode"
    );
    let free_leave = |rpc: &HostRpc| {
        matches!(
            rpc,
            HostRpc::Participant(n) if n.participant == p
                && n.call == nfs_world::participants::Call::Leave
        )
    };
    assert!(!left.rpcs.iter().any(free_leave));
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    let freeing = h.run(5300, vec![]);
    assert_eq!(h.listener.participants.stage(p), Some(Stage::Relocating));
    assert!(h.listener.pending_teleports.is_empty());
    assert!(freeing.entries.is_empty(), "{:?}", freeing.entries);
    assert!(freeing.rpcs.iter().any(free_leave));
    assert_eq!(
        h.listener.event_state.restart_cursor[&h.content.record_id()],
        1
    );
    let x = h.listener.participants.exit_bindings().unwrap();
    let ack = || rpc(&[x.state_77.scene, p], x.state_77.selector, 3, &[(0, 7)]);
    let ready = || {
        rpc(
            &[x.ready_request.scene, p],
            x.ready_request.selector,
            0,
            &[(0, 7)],
        )
    };
    // Early ready/teleport acknowledgements do not advance.
    h.run(5350, vec![ready(), ack()]);
    assert!(h.listener.pending_teleports.is_empty());
    let chain = h.run(5400, vec![]);
    assert_eq!(chain.entries.len(), 1);
    assert_eq!(chain.entries[0].1.len(), 3, "c115 m0, c115 m1, c85 m0");
    h.run(5500, vec![]);
    h.run(5600, vec![]);
    let command = h.listener.due_teleport(5600).unwrap();
    assert_eq!(command.position, [20., 3., -15.]);
    assert_eq!((command.participant, command.vehicle), (p, h.car));
    h.listener.teleport_sent();
    h.run(5650, vec![ack(), ack()]);
    assert!(h.listener.pending_teleports.is_empty());
    let arrived = h.run(5700, vec![ready(), ready()]);
    let sequence = arrived
        .entries
        .iter()
        .flat_map(|e| &e.0.records)
        .find_map(|r| {
            matches!(
                &r.initial,
                Some(nfs_world::replication::Initial::Entity { .. })
            )
            .then_some(r.id)
        })
        .unwrap();
    assert_eq!(arrived.entries.iter().flat_map(|e| &e.0.records).count(), 1);
    let arrival_entry = arrived
        .entries
        .iter()
        .find(|e| !e.0.records.is_empty())
        .unwrap();
    assert!(matches!(&arrival_entry.1[0], HostRpc::Event(fire) if fire.event() == 24));
    assert_eq!(
        arrival_entry.1.len(),
        3,
        "black-screen release and state calls share the arrival creation"
    );
    assert_eq!(h.listener.participants.stage(p), Some(Stage::Relocating));
    let complete = h.completed(sequence);
    assert_eq!(
        h.listener.logic_ghosts[&p]
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        [20, 21]
    );
    assert!(arrival_entry.0.deleted.contains(&loading[&18]));
    assert!(arrival_entry.0.deleted.contains(&loading[&19]));
    h.run(5800, vec![complete.clone(), complete]);
    assert!(h.world().get(sequence).is_none());
    assert_eq!(
        h.listener.logic_ghosts[&p]
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        [21, 22, 23, 24]
    );
    assert!(h.world().get(loading[&20]).is_none());
    let preparing = h.run(5850, vec![]);
    assert!(preparing.rpcs.iter().any(|rpc| matches!(
        rpc, HostRpc::WorldActivation(n) if n.participant == Some(p)
            && matches!(n.call, world_activation::Call::Subscribe { .. })
    )));
    assert_eq!(h.listener.participants.stage(p), Some(Stage::Relocating));
    assert!(h.listener.event_suspended.contains(&p));
    h.run(5900, vec![]);
    // Free roam follows the start areas' Enters (Entering).
    assert_eq!(h.listener.participants.stage(p), Some(Stage::Relocating));
    h.run(6000, vec![]);
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    assert!(!h.listener.event_suspended.contains(&p));
    h.run(6100, vec![h.start_crossing(2)]);
    let prompt = h.listener.event_state.entries[&p].areas[&h.content.record_id()].area[1];
    h.run(6200, vec![logic(START, prompt)]);
    assert_eq!(h.race().phase, Phase::Intro);
    assert!(h.listener.scoring_state.pending_awards.is_empty());
    // A new restart selects the next authored slot; duplicate requests do not
    // consume another slot. Other listener sessions begin at their own slot 0.
    h.run(6300, vec![]);
    let target = h.race().logics[&Logic::Restart];
    h.run(6400, vec![logic(RESTART, target), logic(RESTART, target)]);
    h.run(6500, vec![]);
    h.run(6600, vec![h.leave()]);
    h.run(6700, vec![]);
    h.run(6800, vec![]);
    h.run(6900, vec![]);
    h.run(7000, vec![]);
    assert_eq!(
        h.listener.due_teleport(7000).unwrap().position,
        [-20., 3., -15.]
    );
    assert_eq!(
        h.listener
            .event_state
            .restart_cursor
            .get(&h.content.record_id())
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(
        Harness::new()
            .listener
            .event_state
            .restart_cursor
            .get(&h.content.record_id())
            .copied()
            .unwrap_or(0),
        0
    );
    assert!(h.listener.scoring_state.pending_awards.is_empty());
    // A client that never acknowledges cannot retain a relocation forever;
    // the bound returns it to free roam where it is (SPEC restart §5 edge
    // cases), without ending the session.
    h.run(186_999, vec![]);
    assert_eq!(h.listener.participants.stage(p), Some(Stage::Relocating));
    h.run(187_000, vec![]);
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    assert!(h.listener.event_state.restarts.is_empty());
    assert!(h.listener.events.is_some());
    assert!(!h.listener.event_suspended.contains(&p));
    assert!(
        h.listener.pending_teleports.is_empty(),
        "the unsent teleport is withdrawn"
    );
}

#[test]
fn restart_content_rejects_unbounded_invalid_or_unbound_destinations() {
    let mut h = Harness::new();
    configure(&mut h);
    let event = h.content.event().clone();
    let one = event.restart.as_ref().unwrap()[0];
    for destinations in [
        vec![],
        vec![one; nfs_content::events::restart::MAX_LOCATIONS + 1],
        vec![nfs_content::events::restart::Destination {
            position: [f32::NAN, 0., 0.],
            ..one
        }],
        vec![nfs_content::events::restart::Destination {
            basis: [[0.; 3]; 3],
            ..one
        }],
    ] {
        let mut invalid = event.clone();
        invalid.restart = Some(destinations);
        assert!(
            event_logic::Content::new(
                invalid,
                "test".into(),
                nfs_services::speedwall::Layout::TimeRep
            )
            .is_err()
        );
    }
    let mut invalid = event.clone();
    invalid
        .sequences
        .retain(|s| s.layout.blueprint != names::RESTART_ARRIVAL);
    assert!(
        event_logic::Content::new(
            invalid,
            "test".into(),
            nfs_services::speedwall::Layout::TimeRep
        )
        .is_err()
    );
    let mut invalid = event.clone();
    invalid
        .sequences
        .push(event.sequences.last().unwrap().clone());
    assert!(
        event_logic::Content::new(
            invalid,
            "test".into(),
            nfs_services::speedwall::Layout::TimeRep
        )
        .is_err()
    );
}

/// E1282: a pause-menu Restart relocates the car without leaving the world,
/// so the garage-zone subscription from the garage exit must survive it. The
/// official host neither clears nor assigns SpawnPoints again around a
/// restart (E994). Clearing it left the client without the zone: back in free
/// roam it never reported the zone again and never showed Enter Garage.
#[test]
fn a_restart_keeps_the_garage_zone_subscription_into_free_roam() {
    use nfs_world::{
        replication::sublevel::{Content as Scenes, Kind, Profile, gameplay, ordinary},
        spawn_points::REQUEST,
        world_activation::{Activation, Catalog as Volumes, Site},
    };
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    // The garage exit's world: the gameplay volumes and SpawnPoints.
    let profiles = Scenes::new(vec![
        (990, gameplay::profile().unwrap()),
        (
            991,
            Profile::new(false, &[Kind::Noop, Kind::Rpc, Kind::RpcBool]).unwrap(),
        ),
    ])
    .unwrap();
    let creations = [990, 991]
        .into_iter()
        .enumerate()
        .map(|(i, key)| {
            sublevel::ordinary::creation(
                80 + i as u16,
                key,
                None,
                Serial::new(0).unwrap(),
                &ordinary::unpopulated(profiles.profile(key).unwrap()).unwrap(),
                &profiles,
            )
            .unwrap()
        })
        .collect();
    let records = h
        .listener
        .players
        .create_scenes(&[80, 81], creations, &profiles)
        .unwrap();
    assert!(h.listener.spawn_points.bind(&records, 991).unwrap());
    let site = |serializer| Site {
        scene_key: 990,
        serializer,
    };
    h.listener.world_activation = Some(
        Activation::bind(
            &records,
            &Volumes {
                volumes: vec![site(5)],
                presence: site(19),
                streamed: site(47),
                location: site(28),
            },
        )
        .unwrap(),
    );
    // The garage exit assigned the zone and free roam presented it.
    let assign = h.listener.spawn_points.assign(p, 1).unwrap();
    h.listener
        .spawn_points
        .set_presentation_ready(p, true)
        .unwrap();
    h.listener.advance_world_activation().unwrap();
    h.listener.outbound.rpcs.clear();
    // Every pass of the world loop also advances world activation.
    let mut sent = Vec::new();
    let mut pass = |h: &mut Harness, now: u64, inputs: Vec<Input>| {
        let delivered = h.run(now, inputs);
        h.listener.advance_world_activation().unwrap();
        sent.extend(delivered.rpcs.iter().copied());
        sent.extend(delivered.entries.iter().flat_map(|e| e.1.iter().copied()));
        sent.extend(h.listener.outbound.rpcs.drain(..));
        delivered
    };
    let target = h.race().logics[&Logic::Restart];
    pass(&mut h, 5000, vec![logic(RESTART, target)]);
    pass(&mut h, 5100, vec![]);
    let leave = h.leave();
    pass(&mut h, 5200, vec![leave]);
    pass(&mut h, 5300, vec![]);
    assert_eq!(h.listener.participants.stage(p), Some(Stage::Relocating));
    let x = h.listener.participants.exit_bindings().unwrap();
    let ack = || rpc(&[x.state_77.scene, p], x.state_77.selector, 3, &[(0, 7)]);
    let ready = || {
        rpc(
            &[x.ready_request.scene, p],
            x.ready_request.selector,
            0,
            &[(0, 7)],
        )
    };
    pass(&mut h, 5400, vec![]);
    pass(&mut h, 5500, vec![]);
    pass(&mut h, 5600, vec![]);
    assert!(h.listener.due_teleport(5600).is_some());
    h.listener.teleport_sent();
    pass(&mut h, 5650, vec![ack()]);
    let arrived = pass(&mut h, 5700, vec![ready()]);
    let sequence = arrived
        .entries
        .iter()
        .flat_map(|e| &e.0.records)
        .find_map(|r| {
            matches!(
                &r.initial,
                Some(nfs_world::replication::Initial::Entity { .. })
            )
            .then_some(r.id)
        })
        .unwrap();
    let complete = h.completed(sequence);
    pass(&mut h, 5800, vec![complete]);
    pass(&mut h, 5850, vec![]);
    pass(&mut h, 5900, vec![]);
    pass(&mut h, 6000, vec![]);
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    // No SpawnPoints call went out for the restart: no Leave, no new Assign.
    assert!(
        !sent.iter().any(|rpc| matches!(
            rpc,
            HostRpc::Participant(n) if n.endpoint == assign.endpoint
        )),
        "SpawnPoints calls around the restart: {:?}",
        sent.iter()
            .filter(|rpc| matches!(rpc, HostRpc::Participant(n) if n.endpoint == assign.endpoint))
            .collect::<Vec<_>>()
    );
    assert!(h.listener.spawn_points.subscribed(p));
    assert_eq!(h.listener.spawn_points.assigned(p), Some(1));
    // Back in free roam the client reports the zone under the same token and
    // the occupied notification (the Enter Garage prompt) goes out.
    let mut payload = BitWriter::new();
    payload
        .put(assign.endpoint.selector.into(), 9)
        .put(REQUEST.into(), 32)
        .put(6.0f64.to_bits(), 64)
        .put(1, 32)
        .align();
    let mut request = BitWriter::new();
    request
        .put(0, 32)
        .put(0, 32)
        .put(2, 8)
        .put(assign.endpoint.scene.into(), 13)
        .put(p.into(), 13)
        .put(payload.bytes().len() as u64, 9)
        .put_span(payload.span());
    let flag = h
        .listener
        .spawn_points
        .receive(request.span(), |id| id == p)
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(flag.enabled);
    assert_eq!(HostRpc::SpawnOccupied(flag).scene(), assign.endpoint.scene);
}

/// E1282 1a: a restart's relocation teleport and re-presentation follow the
/// restart's own output, not unrelated output that keeps arriving. Every
/// pass the session takes what was produced and new unrelated output waits;
/// before, the teleport needed every listener queue empty and never left.
#[test]
fn restart_relocation_teleport_leaves_under_backlog() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let noise = packed(Vec::new(), Vec::new());
    assert!(!nfs_world::session::snapshots_only(&noise));
    let pass = |h: &mut Harness, now: u64, inputs: Vec<Input>| {
        let delivered = h.run(now, inputs);
        h.listener.outbound.seal();
        h.listener.outbound.push_section(noise.clone());
        delivered
    };
    let target = h.race().logics[&Logic::Restart];
    pass(&mut h, 5000, vec![logic(RESTART, target)]);
    pass(&mut h, 5100, vec![]);
    let leave = h.leave();
    pass(&mut h, 5200, vec![leave]);
    pass(&mut h, 5300, vec![]);
    assert_eq!(h.listener.participants.stage(p), Some(Stage::Relocating));
    let x = h.listener.participants.exit_bindings().unwrap();
    let ack = || rpc(&[x.state_77.scene, p], x.state_77.selector, 3, &[(0, 7)]);
    let ready = || {
        rpc(
            &[x.ready_request.scene, p],
            x.ready_request.selector,
            0,
            &[(0, 7)],
        )
    };
    pass(&mut h, 5400, vec![]);
    pass(&mut h, 5500, vec![]);
    pass(&mut h, 5600, vec![]);
    assert!(
        !h.listener.outbound.sections.is_empty(),
        "later output waits"
    );
    let command = h
        .listener
        .due_teleport(5600)
        .expect("the relocation leaves within its pass under backlog");
    assert_eq!(command.position, [20., 3., -15.]);
    h.listener.teleport_sent();
    pass(&mut h, 5650, vec![ack()]);
    let arrived = pass(&mut h, 5700, vec![ready()]);
    let sequence = arrived
        .entries
        .iter()
        .flat_map(|e| &e.0.records)
        .find_map(|r| {
            matches!(
                &r.initial,
                Some(nfs_world::replication::Initial::Entity { .. })
            )
            .then_some(r.id)
        })
        .unwrap();
    let complete = h.completed(sequence);
    pass(&mut h, 5800, vec![complete]);
    let preparing = pass(&mut h, 5850, vec![]);
    assert!(preparing.rpcs.iter().any(|rpc| matches!(
        rpc, HostRpc::WorldActivation(n) if n.participant == Some(p)
            && matches!(n.call, world_activation::Call::Subscribe { .. })
    )));
    pass(&mut h, 5900, vec![]);
    // Free roam follows the start areas' Enters one pass later (Entering).
    assert_eq!(h.listener.participants.stage(p), Some(Stage::Relocating));
    pass(&mut h, 6000, vec![]);
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    assert!(h.listener.pending_teleports.is_empty());
}

/// The garage exit's world: the gameplay volumes and SpawnPoints, the zone
/// assigned (token 1) and presented. Returns the assignment endpoint.
pub(super) fn garage_zone(h: &mut Harness) -> Endpoint {
    use nfs_world::{
        replication::sublevel::{Content as Scenes, Kind, Profile, gameplay, ordinary},
        world_activation::{Activation, Catalog as Volumes, Site},
    };
    let p = h.participant;
    let profiles = Scenes::new(vec![
        (990, gameplay::profile().unwrap()),
        (
            991,
            Profile::new(false, &[Kind::Noop, Kind::Rpc, Kind::RpcBool]).unwrap(),
        ),
    ])
    .unwrap();
    let creations = [990, 991]
        .into_iter()
        .enumerate()
        .map(|(i, key)| {
            sublevel::ordinary::creation(
                80 + i as u16,
                key,
                None,
                Serial::new(0).unwrap(),
                &ordinary::unpopulated(profiles.profile(key).unwrap()).unwrap(),
                &profiles,
            )
            .unwrap()
        })
        .collect();
    let records = h
        .listener
        .players
        .create_scenes(&[80, 81], creations, &profiles)
        .unwrap();
    assert!(h.listener.spawn_points.bind(&records, 991).unwrap());
    let site = |serializer| Site {
        scene_key: 990,
        serializer,
    };
    h.listener.world_activation = Some(
        Activation::bind(
            &records,
            &Volumes {
                volumes: vec![site(5)],
                presence: site(19),
                streamed: site(47),
                location: site(28),
            },
        )
        .unwrap(),
    );
    let assign = h.listener.spawn_points.assign(p, 1).unwrap();
    h.listener
        .spawn_points
        .set_presentation_ready(p, true)
        .unwrap();
    h.listener.advance_world_activation().unwrap();
    h.listener.outbound.rpcs.clear();
    assign.endpoint
}

use crate::net::players::test_wire::zone_report;

/// The flag a zone report produces.
fn zone_flag(
    h: &mut Harness,
    assign: Endpoint,
    method: u32,
) -> nfs_world::garage::presence::Notification {
    let p = h.participant;
    let report = zone_report(assign, p, method, 1);
    h.listener
        .spawn_points
        .receive(report.span(), |id| id == p)
        .unwrap()
        .unwrap()
        .unwrap()
}

/// One world-loop pass: the events, then world activation; every call queued
/// for the session is collected in `sent`.
pub(super) fn zone_pass(
    h: &mut Harness,
    now: u64,
    inputs: Vec<Input>,
    sent: &mut Vec<HostRpc>,
) -> Delivered {
    let delivered = h.run(now, inputs);
    h.listener.advance_world_activation().unwrap();
    sent.extend(delivered.rpcs.iter().copied());
    sent.extend(delivered.entries.iter().flat_map(|e| e.1.iter().copied()));
    sent.extend(h.listener.outbound.rpcs.drain(..));
    delivered
}

/// One Restart from the choice at `t` back to free roam at `t + 1000`, with
/// constructed client replies. Returns the teleport destination.
pub(super) fn restart_round(h: &mut Harness, t: u64, sent: &mut Vec<HostRpc>) -> [f32; 3] {
    let p = h.participant;
    let target = h.race().logics[&Logic::Restart];
    zone_pass(h, t, vec![logic(RESTART, target)], sent);
    zone_pass(h, t + 100, vec![], sent);
    let leave = h.leave();
    zone_pass(h, t + 200, vec![leave], sent);
    zone_pass(h, t + 300, vec![], sent);
    assert_eq!(h.listener.participants.stage(p), Some(Stage::Relocating));
    let x = h.listener.participants.exit_bindings().unwrap();
    for now in [t + 400, t + 500, t + 600] {
        zone_pass(h, now, vec![], sent);
    }
    let position = h.listener.due_teleport(t + 600).unwrap().position;
    h.listener.teleport_sent();
    let ack = rpc(&[x.state_77.scene, p], x.state_77.selector, 3, &[(0, 7)]);
    zone_pass(h, t + 650, vec![ack], sent);
    let ready = rpc(
        &[x.ready_request.scene, p],
        x.ready_request.selector,
        0,
        &[(0, 7)],
    );
    let arrived = zone_pass(h, t + 700, vec![ready], sent);
    let sequence = arrived
        .entries
        .iter()
        .flat_map(|e| &e.0.records)
        .find_map(|r| {
            matches!(
                &r.initial,
                Some(nfs_world::replication::Initial::Entity { .. })
            )
            .then_some(r.id)
        })
        .unwrap();
    let complete = h.completed(sequence);
    for (now, inputs) in [
        (t + 800, vec![complete]),
        (t + 850, vec![]),
        (t + 900, vec![]),
        (t + 1000, vec![]),
    ] {
        zone_pass(h, now, inputs, sent);
    }
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    assert!(h.listener.event_state.restarts.is_empty());
    position
}

pub(super) fn map_request(h: &Harness) -> Input {
    Input::MapTravel {
        participant: h.participant,
        car: h.car,
        site: nfs_content::events::discovery::Endpoint {
            scene_key: 699,
            serializer: 12,
        },
        destination: nfs_content::events::restart::Destination {
            position: [27., 4., -1.],
            basis: [[0., 0., 1.], [0., 1., 0.], [-1., 0., 0.]],
        },
    }
}

// Spec: GAR-DEST-001 (partly: the active car receives the selected pose and returns to free roam; the Roadrunning start prompt is checked in replay)
#[test]
fn free_roam_map_travel_moves_the_owned_car_and_waits_for_the_shared_arrival() {
    use nfs_world::participants::Call::{Enter, Leave};
    let mut h = Harness::new();
    configure(&mut h);
    let p = h.participant;
    let selected = super::selection::select(&mut h, 1000);
    super::selection::abandon(&mut h, 4600);
    assert!(selected.iter().all(|&g| h.world().get(g).is_some()));
    let request = map_request(&h);
    let mut sent = Vec::new();
    zone_pass(&mut h, 5000, vec![request.clone(), request], &mut sent);
    assert_eq!(h.listener.event_state.map_travel_car(p), Some(h.car));
    assert_eq!(h.listener.event_state.event_id(p), None);
    for now in [5100, 5200, 5300, 5400] {
        zone_pass(&mut h, now, vec![], &mut sent);
    }
    let command = h.listener.due_teleport(5400).unwrap();
    assert_eq!((command.participant, command.vehicle), (p, h.car));
    assert_eq!(command.position, [27., 4., -1.]);
    assert_eq!(command.basis, [[0., 0., 1.], [0., 1., 0.], [-1., 0., 0.]]);
    assert!(selected.iter().all(|&g| h.world().get(g).is_none()));
    let x = h.listener.participants.exit_bindings().unwrap();
    let client = |endpoint: Endpoint, method| {
        rpc(&[endpoint.scene, p], endpoint.selector, method, &[(0, 7)])
    };
    let ack = client(x.state_77, 3);
    let ready = client(x.ready_request, 0);
    let Input::Rpc(bytes, bits) = &ack else {
        unreachable!()
    };
    assert!(
        h.listener
            .event_claims_rpc(BitSpan::new(bytes, 0, *bits).unwrap())
    );
    zone_pass(&mut h, 5450, vec![ack.clone(), ready.clone()], &mut sent);
    assert_eq!(h.listener.event_state.restart_arrivals().next(), None);
    h.listener.teleport_sent();
    zone_pass(&mut h, 5500, vec![ready.clone(), ack], &mut sent);
    let arrived = zone_pass(&mut h, 5600, vec![ready], &mut sent);
    let seq = arrived
        .entries
        .iter()
        .flat_map(|e| &e.0.records)
        .find_map(|r| {
            matches!(
                r.initial,
                Some(nfs_world::replication::Initial::Entity { .. })
            )
            .then_some(r.id)
        })
        .unwrap();
    let complete = h.completed(seq);
    assert_eq!(h.listener.participants.stage(p), Some(Stage::Relocating));
    zone_pass(&mut h, 5700, vec![complete], &mut sent);
    for now in [5800, 5900, 6000] {
        zone_pass(&mut h, now, vec![], &mut sent);
    }
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    assert!(h.listener.event_state.map_travel_allowed(p));
    assert!(h.listener.pending_teleports.is_empty());
    let startup = x.state_77.scene;
    let chain: Vec<_> = sent
        .iter()
        .filter_map(|rpc| match rpc {
            HostRpc::Participant(n) if n.participant == p && n.endpoint.scene == startup => {
                Some((n.endpoint.selector, n.call))
            }
            _ => None,
        })
        .collect();
    let expected = [
        (2, Leave),
        (85, Enter),
        (85, Leave),
        (77, Enter),
        (77, Leave),
        (83, Enter),
        (83, Leave),
        (78, Enter),
        (78, Leave),
        (79, Enter),
        (79, Leave),
        (2, Enter),
    ];
    let expected =
        expected.map(|(field, call)| (h.world().scene_endpoint(996, field).unwrap().1, call));
    assert_eq!(chain, expected);
    let released: Vec<_> = sent
        .iter()
        .filter_map(|rpc| match rpc {
            HostRpc::GameMode(c) => Some((c.target, c.selector, c.method, c.reference)),
            _ => None,
        })
        .collect();
    assert!(h.flags(1)[3..].iter().all(|flag| released.contains(flag)));
}

// Proposal: specs/proposals/map-travel-destinations.md, MAP-DEST-PLACE-001.
// A story place is no event start: its site is unknown to the event catalog.
// The host steps are those of the official travel to the Speed place
// (spike-easy 562.927 to 573.929 s; official selectors are these serializers
// minus one): free roam left (selector 1 method 1), 84 (0, 1), 76 (0) with
// the teleport of the same car (method 2, 565.329 s r27698), the client's
// acceptance (76 method 3, 567.188 s), 76 (1), 82 (0, 1), 77 (0), the
// client's render report (80 method 0, 572.620 s), 77 (1), 78 (0), 78 (1),
// free roam again. The travel owns no event.
// This pins the event layer as it was before story places became
// destinations: the test passes on the base code (780c3828), so it does not
// fail without the change. It starts at the travel input. No test drives a
// story place from the client's destination request to the teleport in one
// session: the request to the kept choice and the kept choice to the travel
// input are tested in `destinations/tests.rs`.
#[test]
fn free_roam_travel_to_a_story_place_follows_the_official_host_steps() {
    use nfs_world::participants::Call::{Enter, Leave};
    let mut h = Harness::new();
    configure(&mut h);
    let p = h.participant;
    let position = [-1627.732, 123.7335, 2404.9692];
    let basis = [
        [-0.3491557, 0.0, -0.9370646],
        [0.0, 1.0, 0.0],
        [0.9370646, 0.0, -0.3491557],
    ];
    let request = Input::MapTravel {
        participant: p,
        car: h.car,
        site: nfs_content::events::discovery::Endpoint {
            scene_key: 4_113_390_511,
            serializer: 8,
        },
        destination: nfs_content::events::restart::Destination { position, basis },
    };
    let mut sent = Vec::new();
    zone_pass(&mut h, 5000, vec![request.clone(), request], &mut sent);
    assert_eq!(h.listener.event_state.map_travel_car(p), Some(h.car));
    assert_eq!(h.listener.event_state.event_id(p), None);
    for now in [5100, 5200, 5300, 5400] {
        zone_pass(&mut h, now, vec![], &mut sent);
    }
    let command = h.listener.due_teleport(5400).unwrap();
    assert_eq!((command.participant, command.vehicle), (p, h.car));
    assert_eq!((command.position, command.basis), (position, basis));
    assert_eq!(command.speed, 0.);
    let x = h.listener.participants.exit_bindings().unwrap();
    let client = |endpoint: Endpoint, method| {
        rpc(&[endpoint.scene, p], endpoint.selector, method, &[(0, 7)])
    };
    let ack = client(x.state_77, 3);
    let ready = client(x.ready_request, 0);
    zone_pass(&mut h, 5450, vec![ack.clone(), ready.clone()], &mut sent);
    h.listener.teleport_sent();
    zone_pass(&mut h, 5500, vec![ready.clone(), ack], &mut sent);
    let arrived = zone_pass(&mut h, 5600, vec![ready], &mut sent);
    let seq = arrived
        .entries
        .iter()
        .flat_map(|e| &e.0.records)
        .find_map(|r| {
            matches!(
                r.initial,
                Some(nfs_world::replication::Initial::Entity { .. })
            )
            .then_some(r.id)
        })
        .unwrap();
    let complete = h.completed(seq);
    assert_eq!(h.listener.participants.stage(p), Some(Stage::Relocating));
    zone_pass(&mut h, 5700, vec![complete], &mut sent);
    for now in [5800, 5900, 6000] {
        zone_pass(&mut h, now, vec![], &mut sent);
    }
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    assert!(h.listener.event_state.restarts.is_empty());
    assert!(h.listener.event_state.map_travel_allowed(p));
    assert!(h.listener.pending_teleports.is_empty());
    // No event is owned at any point of the travel.
    assert_eq!(h.listener.event_state.event_id(p), None);
    let startup = x.state_77.scene;
    let chain: Vec<_> = sent
        .iter()
        .filter_map(|rpc| match rpc {
            HostRpc::Participant(n) if n.participant == p && n.endpoint.scene == startup => {
                Some((n.endpoint.selector, n.call))
            }
            _ => None,
        })
        .collect();
    let expected = [
        (2, Leave),
        (85, Enter),
        (85, Leave),
        (77, Enter),
        (77, Leave),
        (83, Enter),
        (83, Leave),
        (78, Enter),
        (78, Leave),
        (79, Enter),
        (79, Leave),
        (2, Enter),
    ];
    let expected =
        expected.map(|(field, call)| (h.world().scene_endpoint(996, field).unwrap().1, call));
    assert_eq!(chain, expected);
}

#[test]
fn free_roam_map_travel_rejects_stale_inputs_and_withdraws_a_stale_queued_car() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let request = map_request(&h);
    h.run(5000, vec![request.clone()]);
    assert!(!h.listener.event_state.map_travel_allowed(p));
    assert!(h.listener.event_state.restarts.is_empty());
    super::selection::abandon(&mut h, 5100);
    h.listener.world_cars.insert(h.car, (p, false));
    h.run(5500, vec![request.clone()]);
    assert!(h.listener.event_state.restarts.is_empty());
    h.listener.world_cars.insert(h.car, (p, true));
    h.listener
        .outbound
        .push_entry((packed(vec![], vec![]), vec![]));
    h.listener.event_barrier = Some(h.listener.outbound.barrier());
    h.listener.event_state.inputs.push_back(request);
    h.listener.advance_events(5600).unwrap();
    assert_eq!(h.listener.event_state.inputs.len(), 1);
    assert!(h.listener.event_state.restarts.is_empty());
    h.listener.outbound.entries.clear();
    for now in [5700, 5800, 5900, 6000, 6100] {
        h.run(now, vec![]);
    }
    assert_eq!(h.listener.due_teleport(6100).unwrap().vehicle, h.car);
    h.listener.world_cars.remove(&h.car);
    h.run(6200, vec![]);
    assert!(h.listener.pending_teleports.is_empty());
    assert!(h.listener.event_state.restarts.is_empty());
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
}

pub(super) fn choice_bool(h: &Harness, ghost: u16) -> Option<bool> {
    let replication::Initial::Entity { fields, .. } = &h.world().get(ghost).unwrap().initial else {
        panic!("expected logic entity");
    };
    fields.iter().find_map(|field| match field {
        replication::entity::Initial::BoolProperty(value) => *value,
        _ => None,
    })
}

#[test]
fn executes_pur_choice_002() {
    crate::feature_steps::example(
        include_str!("../../../../../../../specs/police/voluntary-travel-and-restart.feature"),
        "PUR-CHOICE-002",
        &[
            "Given a free-roam driver has queued a map travel request",
            "When a pursuit starts before relocation",
            "Then the map disables travel and the driver keeps the car in free roam",
            "Then after police release the driver only a fresh request can relocate the car",
        ],
        map_confirmation_queued_before_pursuit_is_discarded_and_a_fresh_one_works_afterward,
    );
}

// Spec: PUR-CHOICE-002
#[test]
fn map_confirmation_queued_before_pursuit_is_discarded_and_a_fresh_one_works_afterward() {
    let mut h = super::ai::restartable_harness();
    super::ai::race(&mut h);
    configure_lifecycle(&mut h);
    let p = h.participant;
    super::selection::abandon(&mut h, 5_100);
    let request = map_request(&h);
    assert!(h.listener.map_travel_allowed(
        &h.listener.event_state,
        &h.listener.participants,
        &h.listener.pursuit,
        p
    ));
    h.listener.event_state.inputs.push_back(request.clone());
    let persona = h.listener.persona;
    let ([_, cops], _) =
        super::departures::official_traffic_cops_and_content(&mut h, persona, 0, 1);
    use crate::net::players::pursuits::tests::{host_pursuits, trigger_after_smashes};
    host_pursuits(&mut h.listener, None);
    trigger_after_smashes(&mut h.listener, 5_300, cops[0].participant, p, 4);
    assert!(h.listener.relocation_choice_pending());
    let alive = h.listener.logic_ghosts[&p][&22];
    assert_eq!(choice_bool(&h, alive), Some(true));
    // The police pass can defer without consuming the choice or changing the menu.
    let queued = std::mem::take(&mut h.listener.outbound);
    while h.listener.outbound.sections.len() < MAX_PENDING {
        h.listener.outbound.push_section(packed(vec![], vec![]));
    }
    assert!(!h.listener.advance_pursuit(5_350).unwrap());
    assert!(h.listener.relocation_choice_pending());
    assert_eq!(choice_bool(&h, alive), Some(true));
    h.listener.outbound = queued;
    assert!(h.listener.advance_pursuit(5_400).unwrap());
    assert!(!h.listener.relocation_choice_pending());
    assert_eq!(choice_bool(&h, alive), Some(false));
    let category = |owner, keys: &[u32], all| {
        h.listener.held_mode_matches(
            &h.listener.event_state,
            &h.listener.collectibles,
            owner,
            &keys.iter().copied().collect(),
            all,
        )
    };
    assert_eq!(category(p, &[31, 32], true), Some(true));
    assert_eq!(category(p, &[31, 45], false), Some(true));
    assert_eq!(category(p, &[31, 45], true), Some(false));
    assert_eq!(category(p + 1, &[31], false), Some(false));

    assert!(!h.listener.map_travel_allowed(
        &h.listener.event_state,
        &h.listener.participants,
        &h.listener.pursuit,
        p
    ));

    h.run(5_500, vec![request.clone()]);
    assert!(h.listener.event_state.inputs.is_empty());
    assert!(h.listener.event_state.restarts.is_empty());
    assert!(h.listener.pending_teleports.is_empty());
    crate::net::players::pursuits::tests::course_focus::focus_at(
        &mut h.listener,
        p,
        [2_000., 0., 0.],
    );
    let mut cooldown = false;
    let mut outcome_before_release = false;
    for now in (5_550..=120_000).step_by(50) {
        if now == 6_000 {
            crate::net::players::pursuits::tests::unseen(&mut h.listener, now, cops[0].participant);
        }
        h.listener.advance_pursuit(now).unwrap();
        h.run(now, vec![]);
        let chase = crate::net::players::pursuits::tests::session(&h.listener);
        if chase.holds_racer() {
            cooldown |= chase.state() == crate::pursuit::State::Cooldown;
            outcome_before_release |= chase.pursuit().result().is_some();
            assert_eq!(choice_bool(&h, alive), Some(false));
        } else {
            assert!(
                cooldown && outcome_before_release,
                "release at {now}, cooldown={cooldown}, outcome held={outcome_before_release}, result={:?}",
                chase.pursuit().result()
            );
            assert!(
                h.listener.pursuit.pursuing(p),
                "enabled at release before mode deletion"
            );
            assert_eq!(choice_bool(&h, alive), Some(true));
            assert!(h.listener.event_state.restarts.is_empty());
            h.run(now + 50, vec![request]);
            break;
        }
    }
    assert!(h.listener.event_state.restarts.contains_key(&p));
}

/// Enter the start area and accept the prompt again after a restart.
pub(super) fn start_again(h: &mut Harness, t: u64, sent: &mut Vec<HostRpc>) {
    let p = h.participant;
    let crossing = h.start_crossing(2);
    zone_pass(h, t, vec![crossing], sent);
    let prompt = h.listener.event_state.entries[&p].areas[&h.content.record_id()].area[1];
    zone_pass(h, t + 100, vec![logic(START, prompt)], sent);
    zone_pass(h, t + 200, vec![], sent);
    assert_eq!(h.race().phase, Phase::Intro);
}

fn spawn_points_calls(sent: &[HostRpc], assign: Endpoint) -> Vec<HostRpc> {
    sent.iter()
        .copied()
        .filter(|rpc| matches!(rpc, HostRpc::Participant(n) if n.endpoint == assign))
        .collect()
}

/// SPEC restart §5 Priority 1 and §6.1 test 8 (E994: one assignment at the
/// garage exit, 55.279 s; no SpawnPoints call through the restart; a zone
/// enter answered with the occupied flag and a leave with its clear, rows
/// 2742/2745 and 3216/3224). Between a Restart and the next garage entry the
/// assignment is never cleared, and the zone still drives the prompt.
#[test]
fn garage_zone_request_after_restart_raises_the_prompt_flag() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let assign = garage_zone(&mut h);
    let mut sent = Vec::new();
    restart_round(&mut h, 5000, &mut sent);
    assert_eq!(spawn_points_calls(&sent, assign), vec![]);
    assert!(h.listener.spawn_points.subscribed(p));
    assert_eq!(h.listener.spawn_points.assigned(p), Some(1));
    for (method, enabled) in [(REQUEST, true), (RELEASE, false), (REQUEST, true)] {
        let flag = zone_flag(&mut h, assign, method);
        assert_eq!(flag.enabled, enabled);
        assert_eq!(HostRpc::SpawnOccupied(flag).scene(), assign.scene);
    }
    assert!(h.listener.spawn_points.subscribed(p));
}

/// SPEC restart §5 edge case "Restart twice" and §6.1 test 9: each Restart
/// runs the whole chain, the authored grid cursor advances, the zone stays.
#[test]
fn restart_twice_repeats_the_chain_and_keeps_the_zone() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let assign = garage_zone(&mut h);
    let mut sent = Vec::new();
    let first = restart_round(&mut h, 5000, &mut sent);
    start_again(&mut h, 6100, &mut sent);
    let second = restart_round(&mut h, 6400, &mut sent);
    assert_eq!(first, [20., 3., -15.]);
    assert_eq!(second, [-20., 3., -15.]);
    assert_eq!(
        h.listener.event_state.restart_cursor[&h.content.record_id()],
        0,
        "two slots, used in turn"
    );
    let free = h.world().scene_endpoint(996, 2).unwrap();
    let free_leaves = sent
        .iter()
        .filter(|rpc| {
            matches!(rpc, HostRpc::Participant(n)
                if n.participant == p
                    && n.call == nfs_world::participants::Call::Leave
                    && (n.endpoint.scene, n.endpoint.selector) == free)
        })
        .count();
    assert_eq!(free_leaves, 2, "each restart leaves free roam once");
    assert_eq!(spawn_points_calls(&sent, assign), vec![]);
    assert!(h.listener.spawn_points.subscribed(p));
    assert_eq!(h.listener.spawn_points.assigned(p), Some(1));
    assert!(!h.listener.event_suspended.contains(&p));
    assert!(zone_flag(&mut h, assign, REQUEST).enabled);
}

/// SPEC restart §5 edge case "Restart then abandon" (E994 abandon at
/// 196.100 s: no teleport, root m3 to the local participant at +0.585 s, the
/// mode deleted 87 ms after the leave, no SpawnPoints call) and §6.1 test 10.
#[test]
fn restart_then_abandon_keeps_the_zone_and_sends_local_root_3() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let assign = garage_zone(&mut h);
    let mut sent = Vec::new();
    restart_round(&mut h, 5000, &mut sent);
    start_again(&mut h, 6100, &mut sent);
    let gm = h.race().game_mode;
    let leave_logic = h.race().logics[&Logic::Leave];
    zone_pass(&mut h, 6400, vec![logic(LEAVE, leave_logic)], &mut sent);
    let exiting = zone_pass(&mut h, 6500, vec![], &mut sent);
    assert!(exiting.calls().contains(&(gm, 0, 3, Some(p))));
    let leave = h.leave();
    let left = zone_pass(&mut h, 6600, vec![leave], &mut sent);
    assert!(left.sections.iter().any(|s| s.deleted.contains(&gm)));
    assert!(left.calls().iter().all(|c| c.0 != gm));
    for now in [6700, 6800, 6900] {
        zone_pass(&mut h, now, vec![], &mut sent);
    }
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    assert!(h.listener.pending_teleports.is_empty(), "no relocation");
    assert!(h.listener.event_state.restarts.is_empty());
    assert_eq!(spawn_points_calls(&sent, assign), vec![]);
    assert!(zone_flag(&mut h, assign, REQUEST).enabled);
}

/// SpawnPoints SPEC rule 3 and C4 (E1288: none of 116 official event game
/// modes calls SpawnPoints): a won race's finish, outro, departure and
/// cooldown leave the garage-zone assignment alone, with no flag change,
/// and the zone still drives the prompt afterwards.
#[test]
fn an_event_finish_keeps_the_garage_zone_assignment() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let assign = garage_zone(&mut h);
    let mut sent = Vec::new();
    for (now, serializer, seconds) in [(6_000, 6, 30.), (7_000, 7, 60.)] {
        let crossing = h.checkpoint(serializer, seconds);
        zone_pass(&mut h, now, vec![crossing], &mut sent);
    }
    assert!(h.race().finish.is_some());
    zone_pass(&mut h, 7_200, vec![], &mut sent);
    let outro = h.race().sequence.unwrap().1;
    zone_pass(&mut h, 8_000, vec![logic(OUTRO_READY, outro)], &mut sent);
    let completed = h.completed(outro);
    zone_pass(&mut h, 8_100, vec![completed], &mut sent);
    zone_pass(&mut h, 8_300, vec![], &mut sent);
    let leave = h.leave();
    zone_pass(&mut h, 8_400, vec![leave], &mut sent);
    zone_pass(&mut h, 9_200, vec![], &mut sent);
    zone_pass(&mut h, 8_100 + COOLDOWN_MS, vec![], &mut sent);
    assert!(h.listener.event_state.entries[&p].race.is_none());
    assert_eq!(spawn_points_calls(&sent, assign), vec![]);
    assert!(
        !sent
            .iter()
            .any(|rpc| matches!(rpc, HostRpc::SpawnOccupied(_)))
    );
    assert!(h.listener.spawn_points.subscribed(p));
    assert_eq!(h.listener.spawn_points.assigned(p), Some(1));
    assert!(zone_flag(&mut h, assign, REQUEST).enabled);
}

/// What the world loop's flush hands the session, in its order.
#[derive(Debug)]
pub(super) enum Sent {
    Section(Section),
    Rpc(HostRpc),
    Entry(Vec<HostRpc>),
}
pub(super) fn flush(h: &mut Harness) -> Vec<Sent> {
    use crate::net::players::outbound::{LaneHead, Ready};
    h.listener.outbound.seal();
    let mut sent = Vec::new();
    while let Some(ready) = h.listener.outbound.ready(true, true) {
        match ready {
            Ready::Rpc => {
                sent.push(Sent::Rpc(*h.listener.outbound.rpcs.front().unwrap()));
                h.listener.rpc_sent();
            }
            Ready::Lane => match h.listener.outbound.lane_head().unwrap() {
                LaneHead::Section(section) => {
                    sent.push(Sent::Section(section.clone()));
                    h.listener.outbound.pop_lane();
                }
                LaneHead::Entry((_, calls)) => {
                    sent.push(Sent::Entry(calls.clone()));
                    h.listener.entry_sent();
                }
            },
        }
    }
    sent
}
pub(super) fn step(h: &mut Harness, now: u64, inputs: Vec<Input>) -> Vec<Sent> {
    h.listener.event_state.inputs.extend(inputs);
    h.listener.advance_events(now).unwrap();
    flush(h)
}

/// SPEC restart D5 and §6.1 test 4 (E994: client leave at +0.498 s, game mode
/// deleted at +0.582 s while 126 volume calls were still going out; root m7,
/// Final m1, Main m0 and root m4 at +1.381 s go to the deleted object, which
/// the client drops). The deletion leaves while unrelated calls wait, and no
/// departure call precedes it.
#[test]
fn restart_retires_the_mode_one_frame_after_the_leave_without_root_7() {
    use crate::net::players::outbound::{LaneHead, Ready};
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let gm = h.race().game_mode;
    let target = h.race().logics[&Logic::Restart];
    step(&mut h, 5000, vec![logic(RESTART, target)]);
    step(&mut h, 5100, vec![]);
    // Volume calls of the exit still wait for the session.
    let world = h.world();
    let event = h.content.event();
    let (scene, selector) = world
        .scene_endpoint(event.scene_content_key, event.start_volume)
        .unwrap();
    let serial = event_logic::call(world, scene, selector, 0, None, Arguments::None)
        .unwrap()
        .serial;
    let unrelated = HostRpc::WorldActivation(world_activation::Notification {
        endpoint: Endpoint {
            scene,
            selector,
            serial,
        },
        participant: Some(p),
        call: world_activation::Call::Subscribe {
            token: 0,
            inside: false,
        },
    });
    h.listener.outbound.seal();
    h.listener.outbound.extend_rpcs(vec![unrelated; 126]);
    h.listener.outbound.seal();
    h.listener.event_state.inputs.push_back(h.leave());
    h.listener.advance_events(5200).unwrap();
    // With the session's call window shut, the lane still moves, and its
    // head is the mode's deletion.
    assert!(matches!(
        h.listener.outbound.ready(true, false),
        Some(Ready::Lane)
    ));
    let Some(LaneHead::Section(head)) = h.listener.outbound.lane_head() else {
        panic!("the deletion is a section");
    };
    assert!(head.deleted.contains(&gm));
    assert!(
        h.listener
            .outbound
            .rpcs
            .iter()
            .chain(h.listener.outbound.entries.iter().flat_map(|e| &e.1))
            .all(|rpc| !matches!(rpc, HostRpc::GameMode(c) if c.target == gm)),
        "no root m7, Final m1, Main m0 or root m4 for the departure"
    );
}

/// SPEC restart D6 and §6.1 test 5 (E994: STARTUP c2 m1 at +1.381 s, c115
/// m0/m1 and c85 m0 at +2.583 s, c85 m1 and c77 m0 with the teleport at
/// +3.882 s), in the listener's flush order. The start area's exit follows
/// c85 m0 and precedes c85 m1 (restart-rest R10: events exits between c85 m0
/// and c85 m1, E994 3/3 and E1023 5/5; it preceded c115 m0 before).
#[test]
fn restart_startup_chain_order_free_leave_exits_then_teleport() {
    use nfs_world::participants::Call::{Enter, Leave};
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let gm = h.race().game_mode;
    let target = h.race().logics[&Logic::Restart];
    step(&mut h, 5000, vec![logic(RESTART, target)]);
    step(&mut h, 5100, vec![]);
    let leave = h.leave();
    let mut sent = step(&mut h, 5200, vec![leave]);
    for now in [5250, 5300, 5350, 5400, 5450, 5500] {
        sent.extend(step(&mut h, now, vec![]));
    }
    assert!(
        h.listener.pending_teleports.is_empty(),
        "no teleport before the chain"
    );
    sent.extend(step(&mut h, 5550, vec![]));
    let startup = |field: usize| h.world().scene_endpoint(996, field).unwrap();
    let call = |s: &Sent, field: usize, method: nfs_world::participants::Call| {
        let calls: &[HostRpc] = match s {
            Sent::Rpc(rpc) => std::slice::from_ref(rpc),
            Sent::Entry(calls) => calls,
            Sent::Section(_) => &[],
        };
        calls.iter().any(|rpc| {
            matches!(rpc, HostRpc::Participant(n)
                if n.participant == p && n.call == method
                    && (n.endpoint.scene, n.endpoint.selector) == startup(field))
        })
    };
    let at = |what: &dyn Fn(&Sent) -> bool| {
        sent.iter()
            .position(what)
            .unwrap_or_else(|| panic!("missing in {sent:#?}"))
    };
    let deletion = at(&|s| matches!(s, Sent::Section(s) if s.deleted.contains(&gm)));
    let free_leave = at(&|s| call(s, 2, Leave));
    let exit = at(&|s| {
        matches!(s, Sent::Rpc(HostRpc::WorldActivation(n))
            if n.participant == Some(p) && n.call == world_activation::Call::Unsubscribe)
    });
    let chain = at(&|s| call(s, 115, Enter) && call(s, 115, Leave) && call(s, 85, Enter));
    let teleport_state = at(&|s| call(s, 85, Leave) && call(s, 77, Enter));
    assert!(
        deletion < free_leave && free_leave < chain && chain < exit && exit < teleport_state,
        "{deletion} {free_leave} {chain} {exit} {teleport_state}: {sent:#?}"
    );
    // The teleport follows everything produced before it, the chain included.
    let command = h.listener.due_teleport(5550).unwrap();
    assert_eq!(command.participant, p);
}

/// SPEC restart §2.1 and §6.3 (E994: game mode deleted at +0.582 s, row 7025;
/// STARTUP c2 m1 at +1.381 s, row 7066; the exits after it): while the
/// session's replication window is full and its call window open, free roam
/// is not left ahead of the mode's deletion. Review regression: c2 m1 was a
/// call of the leave pass and overtook the deletion section.
#[test]
fn restart_free_roam_leave_waits_for_the_mode_deletion_under_a_full_window() {
    use crate::net::players::outbound::Ready;
    use nfs_world::participants::Call::Leave;
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let gm = h.race().game_mode;
    let target = h.race().logics[&Logic::Restart];
    step(&mut h, 5000, vec![logic(RESTART, target)]);
    step(&mut h, 5100, vec![]);
    let free = h.world().scene_endpoint(996, 2).unwrap();
    let free_leave = |rpc: &HostRpc| {
        matches!(rpc, HostRpc::Participant(n)
            if n.participant == p && n.call == Leave
                && (n.endpoint.scene, n.endpoint.selector) == free)
    };
    // The session takes calls only; the lane (sections, entries) waits.
    let mut calls = Vec::new();
    let mut calls_only = |h: &mut Harness, now: u64, inputs: Vec<Input>| {
        h.listener.event_state.inputs.extend(inputs);
        h.listener.advance_events(now).unwrap();
        h.listener.outbound.seal();
        while let Some(Ready::Rpc) = h.listener.outbound.ready(false, true) {
            calls.push(*h.listener.outbound.rpcs.front().unwrap());
            h.listener.rpc_sent();
        }
    };
    let leave = h.leave();
    calls_only(&mut h, 5200, vec![leave]);
    for now in [5300, 5400, 5500] {
        calls_only(&mut h, now, vec![]);
    }
    assert!(
        h.listener
            .outbound
            .sections
            .iter()
            .any(|s| s.deleted.contains(&gm)),
        "the deletion still waits"
    );
    assert!(!calls.iter().any(free_leave), "{calls:#?}");
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    assert!(h.listener.pending_teleports.is_empty());
    // The window opens: the deletion goes, then free roam is left.
    let mut sent = flush(&mut h);
    sent.extend(step(&mut h, 5600, vec![]));
    let deletion = sent
        .iter()
        .position(|s| matches!(s, Sent::Section(s) if s.deleted.contains(&gm)))
        .unwrap();
    let left = sent
        .iter()
        .position(|s| matches!(s, Sent::Rpc(rpc) if free_leave(rpc)))
        .unwrap_or_else(|| panic!("{sent:#?}"));
    assert!(deletion < left);
    assert_eq!(h.listener.participants.stage(p), Some(Stage::Relocating));
}

/// SPEC restart D9 (E994 row 7843: eventstartinglogic 695 deleted only at the
/// restarted accept): back in free roam, a participant whose free-roam
/// presentation still waits in the session keeps its start areas and the
/// launch's selected set. Review regression: the first events pass after the
/// resume, before the presentation, parted it and deleted them.
#[test]
fn restart_keeps_event_starting_logic_until_the_free_roam_presentation() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let id = h.content.record_id();
    let first = h.listener.event_state.entries[&p].selected_children[&id];
    let mut sent = Vec::new();
    let t = 5000;
    let target = h.race().logics[&Logic::Restart];
    zone_pass(&mut h, t, vec![logic(RESTART, target)], &mut sent);
    zone_pass(&mut h, t + 100, vec![], &mut sent);
    let leave = h.leave();
    zone_pass(&mut h, t + 200, vec![leave], &mut sent);
    for now in [t + 300, t + 400, t + 500, t + 600] {
        zone_pass(&mut h, now, vec![], &mut sent);
    }
    let x = h.listener.participants.exit_bindings().unwrap();
    h.listener.due_teleport(t + 600).unwrap();
    h.listener.teleport_sent();
    let ack = rpc(&[x.state_77.scene, p], x.state_77.selector, 3, &[(0, 7)]);
    zone_pass(&mut h, t + 650, vec![ack], &mut sent);
    let ready = rpc(
        &[x.ready_request.scene, p],
        x.ready_request.selector,
        0,
        &[(0, 7)],
    );
    let arrived = zone_pass(&mut h, t + 700, vec![ready], &mut sent);
    let sequence = arrived
        .entries
        .iter()
        .flat_map(|e| &e.0.records)
        .find_map(|r| {
            matches!(
                &r.initial,
                Some(nfs_world::replication::Initial::Entity { .. })
            )
            .then_some(r.id)
        })
        .unwrap();
    let complete = h.completed(sequence);
    zone_pass(&mut h, t + 800, vec![complete], &mut sent);
    zone_pass(&mut h, t + 850, vec![], &mut sent);
    zone_pass(&mut h, t + 900, vec![], &mut sent);
    // The resume pass; the session took its output.
    h.run(t + 1000, vec![]);
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    assert!(h.listener.event_state.restarts.is_empty());
    // Later output still waits, so the free-roam presentation does too.
    h.listener.outbound.seal();
    let world = h.world();
    let event = h.content.event();
    let (scene, selector) = world
        .scene_endpoint(event.scene_content_key, event.start_volume)
        .unwrap();
    let serial = event_logic::call(world, scene, selector, 0, None, Arguments::None)
        .unwrap()
        .serial;
    h.listener
        .outbound
        .push_rpc(HostRpc::WorldActivation(world_activation::Notification {
            endpoint: Endpoint {
                scene,
                selector,
                serial,
            },
            participant: Some(p),
            call: world_activation::Call::Subscribe {
                token: 0,
                inside: false,
            },
        }));
    h.listener.advance_world_activation().unwrap();
    assert!(!h.listener.free_roam_presented.contains(&p));
    let next = h.run(t + 1100, vec![]);
    assert!(
        !next.rpcs.iter().any(|rpc| matches!(
            rpc, HostRpc::WorldActivation(n) if n.participant == Some(p)
                && n.call == world_activation::Call::Unsubscribe
        )),
        "the start areas stay subscribed: {:?}",
        next.rpcs
    );
    for ghost in first {
        assert!(h.world().get(ghost).is_some(), "kept until the accept");
    }
    assert_eq!(
        h.listener.event_state.entries[&p].selected_children[&id],
        first
    );
    // Presented, the participant drives on and the accept replaces the set.
    zone_pass(&mut h, t + 1200, vec![], &mut sent);
    assert!(h.listener.free_roam_presented.contains(&p));
    start_again(&mut h, 6200, &mut sent);
    for ghost in first {
        assert!(h.world().get(ghost).is_none(), "replaced at the accept");
    }
}

/// SPEC restart D9 and §6.1 test 7 (E994: eventstartinglogic 695 and its
/// telemetry child from the first launch live through the restart and are
/// replaced at the restarted accept, +16.295 s, row 7843).
#[test]
fn restart_keeps_event_starting_logic_until_the_accept() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let id = h.content.record_id();
    let first = h.listener.event_state.entries[&p].selected_children[&id];
    let mut sent = Vec::new();
    restart_round(&mut h, 5000, &mut sent);
    for ghost in first {
        assert!(h.world().get(ghost).is_some(), "kept through the restart");
    }
    assert_eq!(
        h.listener.event_state.entries[&p].selected_children[&id],
        first
    );
    start_again(&mut h, 6100, &mut sent);
    let second = h.listener.event_state.entries[&p].selected_children[&id];
    assert_ne!(second, first);
    for ghost in first {
        assert!(h.world().get(ghost).is_none(), "replaced at the accept");
    }
    for ghost in second {
        assert!(h.world().get(ghost).is_some());
    }
}

/// SPEC restart D3 (E994 row 7001: drivingdataacquisition deleted in the
/// choice frame with the event logics; a new one at the arrival, +11.191 s).
#[test]
fn restart_retires_data_acquisition_with_the_choice() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let acquiring = |h: &Harness| {
        h.listener
            .desired_scoring(false)
            .get(&p)
            .is_some_and(|kinds| {
                kinds
                    .iter()
                    .any(|(which, _)| *which == crate::scoring::Which::Acquisition)
            })
    };
    assert!(acquiring(&h));
    let leave_logic = h.race().logics[&Logic::Leave];
    let target = h.race().logics[&Logic::Restart];
    h.run(5000, vec![logic(RESTART, target)]);
    assert!(!acquiring(&h), "retired with the choice");
    h.run(5100, vec![]);
    assert!(!acquiring(&h));
    let mut sent = Vec::new();
    let leave = h.leave();
    zone_pass(&mut h, 5200, vec![leave], &mut sent);
    assert!(!acquiring(&h));
    // An abandon keeps it (E994 196.100 s: no acquisition deletion).
    let mut other = started();
    configure(&mut other);
    other.run(5000, vec![logic(LEAVE, leave_logic)]);
    assert!(acquiring(&other));
}

/// SPEC restart §5 edge case "Deadlines" and §6.1 test 13: a client that never
/// sends the teleport acknowledgement, the ready report or the arrival's
/// completion is returned to free roam at the bound, with the driving
/// presentation back and a warning; the session continues.
#[test]
fn missing_arrival_reply_recovers_to_free_roam_with_warning() {
    for missing in ["teleport", "ready", "arrival"] {
        let mut h = started();
        configure(&mut h);
        let p = h.participant;
        let target = h.race().logics[&Logic::Restart];
        h.run(5000, vec![logic(RESTART, target)]);
        h.run(5100, vec![]);
        h.run(5200, vec![h.leave()]);
        for now in [5300, 5400, 5500, 5600] {
            h.run(now, vec![]);
        }
        assert!(h.listener.due_teleport(5600).is_some());
        let x = h.listener.participants.exit_bindings().unwrap();
        let ack = rpc(&[x.state_77.scene, p], x.state_77.selector, 3, &[(0, 7)]);
        let ready = rpc(
            &[x.ready_request.scene, p],
            x.ready_request.selector,
            0,
            &[(0, 7)],
        );
        let mut sequence = None;
        let bound = match missing {
            "teleport" => 5600 + 180_000,
            "ready" => {
                h.listener.teleport_sent();
                h.run(5650, vec![ack]);
                5650 + 180_000
            }
            _ => {
                h.listener.teleport_sent();
                h.run(5650, vec![ack]);
                let arrived = h.run(5700, vec![ready]);
                sequence = arrived
                    .entries
                    .iter()
                    .flat_map(|e| &e.0.records)
                    .map(|r| r.id)
                    .next();
                5700 + 30_000
            }
        };
        h.run(bound - 1, vec![]);
        assert_eq!(h.listener.participants.stage(p), Some(Stage::Relocating));
        let mut recovered = None;
        let output = crate::diagnostics::testing::capture(|| {
            recovered = Some(h.run(bound, vec![]));
        });
        let recovered = recovered.unwrap();
        assert!(output.contains("WARN"), "{output}");
        assert!(output.contains("recovered to free roam"), "{output}");
        assert!(output.contains("producer=\"event restart\""), "{output}");
        assert!(output.contains("reason="), "{output}");
        assert_eq!(
            h.listener.participants.stage(p),
            Some(Stage::FreeRoam),
            "{missing}"
        );
        assert!(h.listener.event_state.restarts.is_empty());
        assert!(h.listener.events.is_some(), "the session continues");
        assert!(!h.listener.event_suspended.contains(&p));
        assert!(h.listener.pending_teleports.is_empty());
        // The driving presentation is back, as after a completed arrival.
        assert_eq!(
            h.listener.logic_ghosts[&p]
                .keys()
                .copied()
                .collect::<Vec<_>>(),
            [21, 22, 23, 24],
            "{missing}"
        );
        if let Some(sequence) = sequence {
            assert!(h.world().get(sequence).is_none());
            assert!(recovered.deleted().contains(&sequence));
        }
        let free = h.world().scene_endpoint(996, 2).unwrap();
        assert!(recovered.entries.iter().flat_map(|e| &e.1).any(|rpc| {
            matches!(rpc, HostRpc::Participant(n)
                if n.participant == p
                    && n.call == nfs_world::participants::Call::Enter
                    && (n.endpoint.scene, n.endpoint.selector) == free)
        }));
        // The start area comes back like after an arrival.
        h.run(bound + 100, vec![]);
        h.run(bound + 200, vec![h.start_crossing(2)]);
        assert!(
            !h.listener.event_state.entries[&p].areas[&h.content.record_id()]
                .area
                .is_empty()
        );
    }
}

/// SPEC restart §5 edge case: a further Restart request while the
/// participant's relocation runs changes nothing and is logged, the session
/// continues (it was a session failure at the leave).
#[test]
fn a_restart_while_one_runs_is_refused_without_change() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let target = h.race().logics[&Logic::Restart];
    let instance = super::super::restart::Instance::waiting(
        h.content.record_id(),
        h.car,
        h.content.event().restart.as_ref().unwrap()[0],
    );
    h.listener.event_state.restarts.insert(p, instance);
    let world = h.world().snapshot();
    let mut refused = None;
    let output = crate::diagnostics::testing::capture(|| {
        refused = Some(h.run(5000, vec![logic(RESTART, target)]));
    });
    let refused = refused.unwrap();
    assert!(output.contains("WARN"), "{output}");
    assert!(output.contains("restart refused"), "{output}");
    assert!(output.contains("producer=\"event restart\""), "{output}");
    assert!(refused.entries.is_empty());
    assert!(!refused.deleted().contains(&target));
    assert_eq!(h.world().snapshot(), world);
    assert_eq!(h.race().exit, None);
    assert!(h.listener.events.is_some());
}

/// E1288 §2.3 (rule "no registry 93, no count"; mro-easy `time_trial_027`
/// counted one attempt over an arrest and a success, E1285 drift corner
/// 1093714997 one over two disqualifications, a miss and a pass): a
/// pause-menu restart and a quit before the finish report no Speedwall
/// progress, so they queue no completion, no durable row and no attempt.
#[test]
fn restart_or_quit_before_finish_writes_no_row() {
    let mut h = started();
    configure(&mut h);
    garage_zone(&mut h);
    let no_completion = |h: &Harness| {
        h.listener
            .scoring_state
            .pending_awards
            .iter()
            .all(|award| award.event.is_none())
    };
    let mut sent = Vec::new();
    restart_round(&mut h, 5000, &mut sent);
    assert!(no_completion(&h), "a restart before the finish");
    start_again(&mut h, 6100, &mut sent);
    assert!(h.race().speedwall.is_none());
    let leave_logic = h.race().logics[&Logic::Leave];
    zone_pass(&mut h, 6400, vec![logic(LEAVE, leave_logic)], &mut sent);
    zone_pass(&mut h, 6500, vec![], &mut sent);
    let leave = h.leave();
    zone_pass(&mut h, 6600, vec![leave], &mut sent);
    for now in [6700, 6800, 6900] {
        zone_pass(&mut h, now, vec![], &mut sent);
    }
    assert!(no_completion(&h), "a quit before the finish");
}
