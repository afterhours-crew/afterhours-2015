// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::super::tests::{
    drain, native_completion, send, send_all, tick_with_normal_presentation,
};
use super::*;
use nfs_world::{bits::BitWriter, participants::Endpoint};
use std::sync::Arc;
mod returning;

fn request(endpoint: Endpoint, participant: u16, method: u32) -> BitWriter {
    let mut payload = BitWriter::new();
    payload
        .put(endpoint.selector.into(), 9)
        .put(method.into(), 32)
        .put(crate::net::players::test_wire::client_padding(), 7);
    let mut body = BitWriter::new();
    body.put(0, 32)
        .put(0, 32)
        .put(2, 8)
        .put(endpoint.scene.into(), 13)
        .put(participant.into(), 13)
        .put(payload.bytes().len() as u64, 9)
        .put_span(payload.span());
    body
}
fn fixture() -> (PlayerListener, u16, Endpoint) {
    let (mut listener, participant) = super::super::selection::tests::selected(true);
    let bindings = listener.participants.intro_bindings().unwrap();
    assert!(matches!(
        listener.participants.intro_teleport_begin(participant),
        Outcome::Advanced(_)
    ));
    // Startup acknowledgements carry opaque byte-alignment bits too.
    let startup = |endpoint: Endpoint, method: u32| {
        let mut p = BitWriter::new();
        p.put(endpoint.selector.into(), 9)
            .put(method.into(), 32)
            .put(crate::net::players::test_wire::client_padding(), 7);
        let mut wire = BitWriter::new();
        wire.put(0, 32)
            .put(0, 32)
            .put(2, 8)
            .put(endpoint.scene.into(), 13)
            .put(participant.into(), 13)
            .put(p.bytes().len() as u64, 9)
            .put_span(p.span());
        wire
    };
    listener
        .participants
        .receive_intro(startup(bindings.teleport, 3).span(), |_| true)
        .unwrap();
    listener
        .participants
        .receive_intro(startup(bindings.render_ready, 0).span(), |_| true)
        .unwrap();
    listener.participants.intro_opening_complete(participant);
    listener.participants.intro_drive_ready(participant);
    assert_eq!(
        listener.participants.stage(participant),
        Some(Stage::FreeRoam)
    );
    let sequence = |state| nfs_content::prologue::movies::Sequence {
        blueprint: "test/movie-sequence".into(),
        reference: nfs_content::scoring::events::Identity {
            asset: "test/movie".into(),
            index: 1,
            instances: vec![],
        },
        state: (909, state),
    };
    let content = Arc::make_mut(listener.prologue.as_mut().unwrap());
    content.manu_movie = Some(crate::prologue::movies::Content::for_test(
        nfs_content::prologue::movies::Movie {
            objective: 10,
            blueprint: "test/movie".into(),
            video: nfs_world::fmv::Video {
                bundle: 30,
                index: 1,
                count: 3,
            },
            state: (909, 56),
            before: sequence(55),
            after: sequence(57),
        },
        content.opening.clone(),
        0.,
    ));
    let scene = listener.players.objects().scene(909).unwrap();
    let endpoint = Endpoint {
        scene,
        selector: 55,
        serial: nfs_protocol::world::rpc::Serial::new(0).unwrap(),
    };
    drain(&mut listener);
    (listener, participant, endpoint)
}

#[test]
fn committed_activation_and_native_movie_gates_are_transactional_and_once_only() {
    crate::net::players::test_wire::with_native_padding(|| {
        finished_movie();
    });
}

#[test]
fn movie_fade_waits_for_publication_and_capacity_failure_keeps_the_movie_unchanged() {
    crate::net::players::test_wire::with_native_padding(|| {
        let (mut listener, participant, _) = fixture();
        let key = listener.vehicles.as_ref().unwrap().layout.item_scene_key;
        let value = crate::garage_logic::tests::intro_json()
            .to_string()
            .replace(
                "\"scene_content_key\":101",
                &format!("\"scene_content_key\":{key}"),
            );
        let logic =
            crate::garage_logic::GarageLogic::from_json(&serde_json::from_str(&value).unwrap())
                .unwrap();
        let mut ghosts = BTreeMap::new();
        let spawn = logic
            .produce_intro_spawn(&mut listener.players, participant, &mut ghosts)
            .unwrap();
        let fade = ghosts[&277];
        assert!(spawn.events.iter().all(|fire| fire.target.ghost != fade));
        listener.logic_ghosts.insert(participant, ghosts);
        listener.logic = Some(Arc::new(logic));
        let (_, _, snapshot) = crate::progression::tests::local();
        listener.persistent = Some(Arc::new(
            crate::progression::tests::tables().view(&snapshot).unwrap(),
        ));
        tick_with_normal_presentation(&mut listener).unwrap();
        let sequence = listener.intro_movies[&participant].sequence().unwrap();
        drain(&mut listener);
        let done = native_completion(Completed {
            sequence,
            participant,
        });
        let placeholder = HostRpc::Event(nfs_world::logic::Fire {
            target: nfs_world::logic::EntityRef {
                ghost: fade,
                entity: 1,
            },
            events: nfs_world::logic::Events::one(2),
            player: None,
        });
        listener
            .pending_intro_presentation
            .resize(nfs_world::session::MAX_RPC_QUEUE, placeholder);
        let world = listener.players.objects().snapshot();
        assert!(!send(&mut listener, 28, 47, done.span()));
        assert_eq!(listener.players.objects().snapshot(), world);
        assert_eq!(
            listener.intro_movies[&participant].phase(),
            nfs_world::fmv::Phase::Before
        );
        assert_eq!(
            listener.pending_intro_presentation.len(),
            nfs_world::session::MAX_RPC_QUEUE
        );
        listener.pending_intro_presentation.clear();
        assert!(send(&mut listener, 28, 47, done.span()));
        assert_eq!(
            listener.intro_movies[&participant].phase(),
            nfs_world::fmv::Phase::Playing
        );
        assert!(
            listener
                .outbound
                .rpcs
                .iter()
                .chain(
                    listener
                        .outbound
                        .entries
                        .iter()
                        .flat_map(|(_, calls)| calls)
                )
                .all(|call| !matches!(call, HostRpc::Event(f) if f.target.ghost == fade))
        );
        assert_eq!(
            listener
                .pending_intro_presentation
                .iter()
                .map(|call| match call {
                    HostRpc::Event(f) => f.event(),
                    _ => panic!("expected a fade event"),
                })
                .collect::<Vec<_>>(),
            [1, 2]
        );
        let empty_session = crate::net::players::test_wire::session_host();
        listener.release_intro_presentation(&empty_session);
        assert_eq!(
            listener.pending_intro_presentation.len(),
            2,
            "producer output still pending"
        );
        drain(&mut listener);
        assert_eq!(listener.observation(0, 0, 0, false).owned_queues[2], 2);
        // A drained producer is insufficient while its session still holds output.
        let mut busy_session = crate::net::players::test_wire::session_host();
        for section in super::super::super::split_scenes(
            listener.players.objects().snapshot(),
            nfs_world::application::OUTBOUND_FRAME_BITS,
        )
        .unwrap()
        {
            busy_session.queue_replication(section).unwrap();
        }
        busy_session.queue_rpc(placeholder).unwrap();
        listener.release_intro_presentation(&busy_session);
        assert_eq!(listener.pending_intro_presentation.len(), 2);
        // A separately constructed empty session is the unit control for the
        // drained publication state. Full replay checks the real session loop.
        listener.release_intro_presentation(&empty_session);
        assert!(listener.pending_intro_presentation.is_empty());
        assert_eq!(listener.outbound.rpcs.len(), 2);
        listener.release_intro_presentation(&empty_session);
        assert_eq!(listener.outbound.rpcs.len(), 2);
    });
}
fn finished_movie() -> (PlayerListener, u16) {
    let (mut listener, participant, endpoint) = fixture();
    let old_actor = listener
        .players
        .owned_actor(HOST_SELECTOR as u8, listener.persona, participant)
        .unwrap();
    // The selected fixture has already completed objective10; no movie replay.
    tick_with_normal_presentation(&mut listener).unwrap();
    assert!(listener.intro_movies.is_empty());
    let (_, _, snapshot) = crate::progression::tests::local();
    listener.persistent = Some(Arc::new(
        crate::progression::tests::tables().view(&snapshot).unwrap(),
    ));
    let world = listener.players.objects().snapshot();
    listener
        .outbound
        .resize_sections(MAX_PENDING, super::super::super::returning::empty_section());
    tick_with_normal_presentation(&mut listener).unwrap();
    assert!(listener.intro_movies.is_empty());
    assert_eq!(listener.players.objects().snapshot(), world);
    drain(&mut listener);
    tick_with_normal_presentation(&mut listener).unwrap();
    assert_eq!(
        listener.participants.stage(participant),
        Some(Stage::IntroMovie)
    );
    assert!(!listener.participants.in_free_roam().contains(&participant));
    let before = listener.intro_movies[&participant].sequence().unwrap();
    assert_eq!(
        listener
            .outbound
            .sections
            .iter()
            .flat_map(|s| &s.records)
            .count(),
        1
    );
    drain(&mut listener);
    tick_with_normal_presentation(&mut listener).unwrap();
    assert!(listener.outbound.sections.is_empty());
    let done = native_completion(Completed {
        sequence: before,
        participant,
    });
    listener.outbound.resize_rpcs(
        nfs_world::session::MAX_RPC_QUEUE,
        HostRpc::Participant(nfs_world::participants::Notification {
            endpoint,
            participant,
            call: nfs_world::participants::Call::Enter,
        }),
    );
    let world = listener.players.objects().snapshot();
    assert!(!send(&mut listener, 28, 47, done.span()));
    assert_eq!(listener.players.objects().snapshot(), world);
    assert_eq!(
        listener.intro_movies[&participant].phase(),
        nfs_world::fmv::Phase::Before
    );
    drain(&mut listener);
    assert!(send(&mut listener, 28, 47, done.span()));
    assert_eq!(
        listener
            .players
            .owned_actor(HOST_SELECTOR as u8, listener.persona, participant),
        None
    );
    assert!(listener.players.objects().get(old_actor).is_none());
    assert_eq!(
        listener.intro_movies[&participant].phase(),
        nfs_world::fmv::Phase::Playing
    );
    assert_eq!(
        listener
            .outbound
            .rpcs
            .iter()
            .filter(|r| matches!(r, HostRpc::Movie(_)))
            .count(),
        1
    );
    drain(&mut listener);
    assert!(send(&mut listener, 29, 47, done.span()));
    assert!(listener.outbound.rpcs.is_empty());
    assert!(!send(
        &mut listener,
        30,
        47,
        request(endpoint, participant + 1, 3).span()
    ));
    assert_eq!(
        listener.intro_movies[&participant].phase(),
        nfs_world::fmv::Phase::Playing
    );
    listener
        .outbound
        .resize_sections(MAX_PENDING, super::super::super::returning::empty_section());
    let world = listener.players.objects().snapshot();
    assert!(!send(
        &mut listener,
        30,
        47,
        request(endpoint, participant, 3).span()
    ));
    assert_eq!(listener.players.objects().snapshot(), world);
    assert_eq!(
        listener.intro_movies[&participant].phase(),
        nfs_world::fmv::Phase::Playing
    );
    drain(&mut listener);
    assert!(send(
        &mut listener,
        30,
        47,
        request(endpoint, participant, 3).span()
    ));
    let after = listener.intro_movies[&participant].sequence().unwrap();
    let replacement = listener
        .players
        .owned_actor(HOST_SELECTOR as u8, listener.persona, participant)
        .unwrap();
    assert_ne!(replacement, old_actor);
    assert!(replacement < after);
    assert_ne!(before, after);
    drain(&mut listener);
    assert!(send(
        &mut listener,
        31,
        47,
        request(endpoint, participant, 3).span()
    ));
    assert!(listener.outbound.sections.is_empty());
    let done = native_completion(Completed {
        sequence: after,
        participant,
    });
    assert!(send(&mut listener, 32, 47, done.span()));
    assert!(
        matches!(listener.outbound.rpcs.front(),Some(HostRpc::Actor(binding)) if binding.actor==replacement && binding.participant==participant)
    );
    assert_eq!(
        listener.participants.stage(participant),
        Some(Stage::FreeRoam)
    );
    assert_eq!(
        listener.intro_movies[&participant].phase(),
        nfs_world::fmv::Phase::Finished
    );
    drain(&mut listener);
    assert!(send(&mut listener, 33, 47, done.span()));
    tick_with_normal_presentation(&mut listener).unwrap();
    assert!(listener.outbound.sections.is_empty());
    assert!(listener.outbound.rpcs.is_empty());
    assert_eq!(
        listener
            .players
            .owned_actor(HOST_SELECTOR as u8, listener.persona, participant),
        Some(replacement)
    );
    (listener, participant)
}

// Spec: PRO-FLOW-002 (partly: checks that the second race reuses the selected car, without playing either race)
#[test]
fn second_race_reuses_the_selected_car_and_rolls_back_relocation_under_pressure() {
    crate::net::players::test_wire::with_native_padding(|| {
        let (mut listener, participant) = finished_movie();
        let owner = Owner {
            connection: HOST_SELECTOR as u8,
            persona: listener.persona,
            participant,
        };
        let vehicles = Arc::make_mut(listener.vehicles.as_mut().unwrap());
        vehicles.layout = crate::vehicle_content::population::tests::world_layout(&vehicles.layout);
        let inventory = listener.inventory.clone().unwrap();
        listener
            .population
            .as_mut()
            .unwrap()
            .spawn_world(
                &mut listener.players,
                crate::vehicle_content::population::Owner {
                    connection: owner.connection,
                    persona: owner.persona,
                    participant,
                },
                &inventory,
                &vehicles.vehicles,
                &vehicles.layout,
            )
            .unwrap();
        let car = listener
            .players
            .owned_vehicle(
                owner.connection,
                owner.persona,
                participant,
                inventory.slots.values()[0].unwrap(),
            )
            .unwrap();
        listener
            .players
            .bind_player_vehicle(owner.connection, owner.persona, participant, Some(car))
            .unwrap();
        listener.world_cars.insert(car, (participant, true));
        let content = Arc::make_mut(listener.prologue.as_mut().unwrap());
        content.second_race = content.first_race.clone();
        content
            .second_race
            .as_mut()
            .unwrap()
            .destination
            .teleport
            .position = [200., 30., 400.];
        let arrival = listener
            .opening
            .start_stopped(
                &content.first_race.as_ref().unwrap().arrival,
                &mut listener.players,
                owner,
            )
            .unwrap()
            .unwrap()
            .id;
        listener
            .opening
            .complete(
                &mut listener.players,
                owner,
                Completed {
                    sequence: arrival,
                    participant,
                },
            )
            .unwrap();
        let previous = listener.intro_modes[&participant].0.ghost;
        let cancel = listener.intro_modes[&participant].1.ghost;
        assert!(send(
            &mut listener,
            34,
            47,
            request(
                Endpoint {
                    scene: previous,
                    selector: 0,
                    serial: nfs_protocol::world::rpc::Serial::new(1).unwrap()
                },
                participant,
                0
            )
            .span()
        ));
        assert!(listener.intro_modes[&participant].0.has_left());
        // The constructed mode is shared by both race fixtures; adopt its completed
        // first-race occurrence after exercising the same native retirement path.
        listener.intro_modes.get_mut(&participant).unwrap().2 = Chapter::FirstRace;
        drain(&mut listener);
        tick_with_normal_presentation(&mut listener).unwrap();
        assert_eq!(
            listener.participants.stage(participant),
            Some(Stage::IntroRelocating)
        );
        assert_eq!(
            listener.participants.intro_chapter(participant),
            Some(Chapter::SecondRace)
        );
        drain(&mut listener);
        let b = listener.participants.intro_bindings().unwrap();
        let dummy = Command {
            endpoint: b.teleport,
            participant,
            vehicle: car,
            position: [0.; 3],
            basis: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            speed: 0.,
        };
        let barrier = listener.outbound.barrier();
        listener
            .pending_teleports
            .resize(MAX_PENDING, (0, dummy, barrier));
        let before = listener.players.objects().snapshot();
        tick_with_normal_presentation(&mut listener).unwrap();
        assert_eq!(
            listener.participants.stage(participant),
            Some(Stage::IntroRelocating)
        );
        assert_eq!(listener.players.objects().snapshot(), before);
        listener.pending_teleports.clear();
        tick_with_normal_presentation(&mut listener).unwrap();
        assert_eq!(listener.pending_teleports.len(), 1);
        let teleport = listener.pending_teleports[0].1;
        assert_eq!(teleport.vehicle, car);
        assert_eq!(teleport.position, [200., 30., 400.]);
        assert_eq!(listener.world_cars.len(), 1);
        drain(&mut listener);
        tick_with_normal_presentation(&mut listener).unwrap();
        assert_eq!(listener.pending_teleports.len(), 1);
        let startup = |endpoint: Endpoint, method: u32| {
            let mut payload = BitWriter::new();
            payload
                .put(endpoint.selector.into(), 9)
                .put(method.into(), 32)
                .put(crate::net::players::test_wire::client_padding(), 7);
            let mut wire = BitWriter::new();
            wire.put(0, 32)
                .put(0, 32)
                .put(2, 8)
                .put(endpoint.scene.into(), 13)
                .put(participant.into(), 13)
                .put(payload.bytes().len() as u64, 9)
                .put_span(payload.span());
            wire
        };
        assert!(send(&mut listener, 35, 47, startup(b.teleport, 3).span()));
        assert!(send(
            &mut listener,
            36,
            47,
            startup(b.render_ready, 0).span()
        ));
        drain(&mut listener);
        tick_with_normal_presentation(&mut listener).unwrap();
        let arrival = listener.opening.ghost(participant).unwrap();
        let done = native_completion(Completed {
            sequence: arrival,
            participant,
        });
        assert!(send(&mut listener, 37, 47, done.span()));
        drain(&mut listener);
        tick_with_normal_presentation(&mut listener).unwrap();
        assert_eq!(
            listener.participants.stage(participant),
            Some(Stage::FreeRoam)
        );
        assert_eq!(listener.intro_modes[&participant].2, Chapter::SecondRace);
        assert_eq!(listener.intro_modes[&participant].1.ghost, cancel);
        assert_eq!(
            listener.players.owned_vehicle(
                owner.connection,
                owner.persona,
                participant,
                inventory.slots.values()[0].unwrap()
            ),
            Some(car)
        );
    });
}

#[test]
fn diner_replaces_finished_movie_and_timer_waits_for_capacity_and_native_ack() {
    crate::net::players::test_wire::with_native_padding(|| {
        finished_diner();
    });
}
#[test]
fn return_drive_waits_for_retirement_and_keeps_the_owned_car_and_canceller() {
    crate::net::players::test_wire::with_native_padding(|| {
        return_drive_started();
    });
}
fn return_drive_started() -> (PlayerListener, u16, u16) {
    let (listener, participant, car, _) = return_drive_started_with(None);
    (listener, participant, car)
}
/// Also returns the calls queued by the frame that started the return drive.
fn return_drive_started_with(
    launch: Option<nfs_content::events::intro::LaunchEvent>,
) -> (PlayerListener, u16, u16, Vec<HostRpc>) {
    let (mut listener, participant) = finished_diner();
    let owner = Owner {
        connection: HOST_SELECTOR as u8,
        persona: listener.persona,
        participant,
    };
    let vehicles = Arc::make_mut(listener.vehicles.as_mut().unwrap());
    vehicles.layout = crate::vehicle_content::population::tests::world_layout(&vehicles.layout);
    let inventory = listener.inventory.clone().unwrap();
    let entry = vehicles
        .layout
        .occupied(inventory.slots, &inventory.items)
        .unwrap()[0];
    let old_car = listener
        .players
        .owned_vehicle(owner.connection, owner.persona, participant, entry.item)
        .unwrap();
    let (scene, selector) = listener
        .players
        .objects()
        .scene_endpoint(vehicles.layout.scene_key, entry.slot.component_index)
        .unwrap();
    // This fixture skips driving both races, but their original garage load
    // acknowledgement must still exist before that slot can be replaced.
    listener
        .population
        .as_mut()
        .unwrap()
        .acknowledge(
            &listener.players,
            crate::vehicle_content::population::Owner {
                connection: owner.connection,
                persona: owner.persona,
                participant,
            },
            nfs_world::garage::vehicle::Loaded {
                scene,
                selector,
                participant,
                vehicle: old_car,
            },
        )
        .unwrap();
    listener
        .population
        .as_mut()
        .unwrap()
        .spawn_world(
            &mut listener.players,
            crate::vehicle_content::population::Owner {
                connection: owner.connection,
                persona: owner.persona,
                participant,
            },
            &inventory,
            &vehicles.vehicles,
            &vehicles.layout,
        )
        .unwrap();
    let item = inventory.slots.values()[0].unwrap();
    let car = listener
        .players
        .owned_vehicle(owner.connection, owner.persona, participant, item)
        .unwrap();
    listener
        .players
        .bind_player_vehicle(owner.connection, owner.persona, participant, Some(car))
        .unwrap();
    listener.world_cars.insert(car, (participant, true));
    let content = Arc::make_mut(listener.prologue.as_mut().unwrap());
    content.second_race = content.first_race.clone();
    // A self-contained mode exercises listener ownership/ordering; installed
    // return-mode timer and wire checks live in the private reference harness.
    content.return_drive = Some(content.first_race.as_ref().unwrap().mode.clone());
    content.return_drive.as_mut().unwrap().data.launch_event = launch;
    let arrival = listener
        .opening
        .start_stopped(
            &content.second_race.as_ref().unwrap().arrival,
            &mut listener.players,
            owner,
        )
        .unwrap()
        .unwrap()
        .id;
    listener
        .opening
        .complete(
            &mut listener.players,
            owner,
            Completed {
                sequence: arrival,
                participant,
            },
        )
        .unwrap();
    let old = listener.intro_modes[&participant].0.ghost;
    let canceller = listener.intro_modes[&participant].1.ghost;
    tick_with_normal_presentation(&mut listener).unwrap();
    assert_eq!(
        listener.participants.intro_chapter(participant),
        Some(Chapter::SecondRace)
    );
    assert_eq!(listener.intro_modes[&participant].0.ghost, old);
    assert!(send(
        &mut listener,
        37,
        47,
        request(
            Endpoint {
                scene: old,
                selector: 0,
                serial: nfs_protocol::world::rpc::Serial::new(1).unwrap(),
            },
            participant,
            0
        )
        .span()
    ));
    assert!(listener.intro_modes[&participant].0.has_left());
    listener.intro_modes.get_mut(&participant).unwrap().2 = Chapter::SecondRace;
    drain(&mut listener);
    let snapshot = listener.players.objects().snapshot();
    listener
        .outbound
        .resize_sections(MAX_PENDING, super::super::super::returning::empty_section());
    tick_with_normal_presentation(&mut listener).unwrap();
    assert_eq!(listener.players.objects().snapshot(), snapshot);
    assert_eq!(
        listener.participants.intro_chapter(participant),
        Some(Chapter::SecondRace)
    );
    drain(&mut listener);
    listener.world_cars.insert(car, (participant, false));
    assert!(tick_with_normal_presentation(&mut listener).is_err());
    assert_eq!(listener.players.objects().snapshot(), snapshot);
    assert_eq!(listener.intro_modes[&participant].0.ghost, old);
    listener.world_cars.insert(car, (participant, true));
    tick_with_normal_presentation(&mut listener).unwrap();
    let started: Vec<HostRpc> = listener.outbound.rpcs.iter().copied().collect();
    assert_eq!(
        listener.participants.intro_chapter(participant),
        Some(Chapter::ReturnDrive)
    );
    assert_eq!(
        listener.participants.stage(participant),
        Some(Stage::FreeRoam)
    );
    assert_eq!(listener.intro_modes[&participant].2, Chapter::ReturnDrive);
    assert_ne!(listener.intro_modes[&participant].0.ghost, old);
    assert_eq!(listener.intro_modes[&participant].1.ghost, canceller);
    assert!(listener.pending_teleports.is_empty());
    assert_eq!(
        listener
            .players
            .owned_vehicle(owner.connection, owner.persona, participant, item),
        Some(car)
    );
    let snapshot = listener.players.objects().snapshot();
    drain(&mut listener);
    tick_with_normal_presentation(&mut listener).unwrap();
    assert_eq!(listener.players.objects().snapshot(), snapshot);
    assert!(listener.outbound.sections.is_empty());
    assert!(listener.outbound.rpcs.is_empty());
    (listener, participant, car, started)
}

fn mode_calls(calls: &[HostRpc]) -> usize {
    calls
        .iter()
        .filter(|c| matches!(c, HostRpc::GameMode(_)))
        .count()
}
fn launch_fire(calls: &[HostRpc]) -> Option<u16> {
    calls.iter().find_map(|c| match c {
        HostRpc::Event(fire) if fire.target.entity == 8 && fire.event() == 7 => {
            Some(fire.target.ghost)
        }
        _ => None,
    })
}

#[test]
fn return_drive_launch_waits_for_the_clients_launcher_answer() {
    crate::net::players::test_wire::with_native_padding(|| {
        let event = nfs_content::events::intro::LaunchEvent { bus: 8, ordinal: 7 };
        let (_, _, _, immediate) = return_drive_started_with(None);
        assert_eq!(launch_fire(&immediate), None);
        let (mut listener, participant, _, started) = return_drive_started_with(Some(event));
        // The launch event replaces the launch call until the client answers;
        // the item clear (gameplay s7 m2, official E1026 891.523 s) goes with
        // the launch event only.
        let clears = |calls: &[HostRpc]| {
            calls
                .iter()
                .filter(|c| matches!(c, HostRpc::GameMode(g)
                    if g.method == 2 && g.reference == Some(participant)
                        && matches!(g.arguments, nfs_world::game_mode::Arguments::None)
                        && g.selector == listener.participants.lifecycle_bindings().unwrap().garage[0].selector))
                .count()
        };
        assert_eq!(clears(&started), 1);
        assert_eq!(clears(&immediate), 0);
        assert_eq!(mode_calls(&started), mode_calls(&immediate));
        let parent = launch_fire(&started).expect("launch event on the participant logic");
        let (scene, selector) = listener.intro_modes[&participant]
            .0
            .launcher_endpoint(
                listener
                    .prologue
                    .as_ref()
                    .unwrap()
                    .mode(Chapter::ReturnDrive)
                    .unwrap(),
                &listener.players,
            )
            .unwrap();
        assert_eq!(scene, parent);
        let endpoint = Endpoint {
            scene,
            selector,
            serial: nfs_protocol::world::rpc::Serial::new(0).unwrap(),
        };
        assert!(send(
            &mut listener,
            38,
            47,
            request(endpoint, participant, 6).span()
        ));
        let answered: Vec<HostRpc> = listener.outbound.rpcs.iter().copied().collect();
        assert_eq!(mode_calls(&answered), 1);
        assert_eq!(answered.len(), 1);
        drain(&mut listener);
        // Answered once: a repeated answer launches nothing more, and the
        // deadline no longer applies.
        assert!(send(
            &mut listener,
            39,
            47,
            request(endpoint, participant, 6).span()
        ));
        assert_eq!(
            mode_calls(&listener.outbound.rpcs.iter().copied().collect::<Vec<_>>()),
            0
        );
        drain(&mut listener);
        listener.world_ms += 10_000;
        tick_with_normal_presentation(&mut listener).unwrap();
        assert_eq!(
            mode_calls(&listener.outbound.rpcs.iter().copied().collect::<Vec<_>>()),
            0
        );
    });
}

#[test]
fn return_drive_launches_at_the_handshake_deadline_without_an_answer() {
    crate::net::players::test_wire::with_native_padding(|| {
        let event = nfs_content::events::intro::LaunchEvent { bus: 8, ordinal: 7 };
        let (mut listener, _, _, started) = return_drive_started_with(Some(event));
        assert!(launch_fire(&started).is_some());
        let deadline_ms = (crate::prologue::driving::LAUNCH_HANDSHAKE_SECONDS * 1000.) as u64;
        listener.world_ms += deadline_ms - 1_000;
        tick_with_normal_presentation(&mut listener).unwrap();
        assert_eq!(
            mode_calls(&listener.outbound.rpcs.iter().copied().collect::<Vec<_>>()),
            0
        );
        listener.world_ms += 1_000;
        tick_with_normal_presentation(&mut listener).unwrap();
        let launched: Vec<HostRpc> = listener.outbound.rpcs.iter().copied().collect();
        assert_eq!(mode_calls(&launched), 1);
        drain(&mut listener);
        tick_with_normal_presentation(&mut listener).unwrap();
        assert_eq!(
            mode_calls(&listener.outbound.rpcs.iter().copied().collect::<Vec<_>>()),
            0
        );
    });
}
fn finished_diner() -> (PlayerListener, u16) {
    let (mut listener, participant) = finished_movie();
    let b = listener.participants.intro_bindings().unwrap();
    assert!(matches!(
        listener.participants.intro_second_race_begin(participant),
        Outcome::Advanced(_)
    ));
    listener.participants.intro_relocation_ready(participant);
    for (endpoint, method) in [(b.teleport, 3), (b.render_ready, 0)] {
        let mut p = BitWriter::new();
        p.put(endpoint.selector.into(), 9)
            .put(method, 32)
            .put(crate::net::players::test_wire::client_padding(), 7);
        let mut wire = BitWriter::new();
        wire.put(0, 32)
            .put(0, 32)
            .put(2, 8)
            .put(endpoint.scene.into(), 13)
            .put(participant.into(), 13)
            .put(p.bytes().len() as u64, 9)
            .put_span(p.span());
        listener
            .participants
            .receive_intro(wire.span(), |_| true)
            .unwrap();
    }
    listener.participants.intro_opening_complete(participant);
    listener.participants.intro_drive_ready(participant);
    assert_eq!(
        listener.participants.intro_chapter(participant),
        Some(Chapter::SecondRace)
    );
    let c = Arc::make_mut(listener.prologue.as_mut().unwrap());
    let mut data = c.manu_movie.as_ref().unwrap().data.clone();
    data.objective = 20;
    data.video.index = 0;
    c.diner_movie = Some(crate::prologue::movies::Content::for_test(
        data,
        c.opening.clone(),
        2.,
    ));
    // The next objective is not active until the prior result is committed.
    let started = listener.world_ms + 1000;
    listener.world_ms = started;
    tick_with_normal_presentation(&mut listener).unwrap();
    assert_eq!(listener.intro_movies[&participant].objective(), 10);
    use nfs_storage::InventoryRepository;
    let (repo, account, saved) = crate::progression::tests::local();
    let progression = listener.progression.as_ref().unwrap();
    let policy = progression.catalog.story_policy(progression.settings);
    let nfs_services::story::Prepared::Mutation(batch) = policy
        .complete(
            &saved,
            saved.generation,
            policy.next_operation(&saved).unwrap(),
            10,
            vec![],
        )
        .unwrap()
    else {
        panic!()
    };
    repo.apply(account, &batch, nfs_storage::Timestamp(3))
        .unwrap();
    let saved = repo.snapshot(account).unwrap();
    listener.persistent = Some(Arc::new(
        crate::progression::tests::tables().view(&saved).unwrap(),
    ));
    tick_with_normal_presentation(&mut listener).unwrap();
    assert_eq!(listener.intro_movies.len(), 1);
    assert_eq!(listener.intro_movies[&participant].objective(), 20);
    let before = listener.intro_movies[&participant].sequence().unwrap();
    drain(&mut listener);
    let done = native_completion(Completed {
        sequence: before,
        participant,
    });
    assert!(send(&mut listener, 34, 47, done.span()));
    drain(&mut listener);
    let endpoint = Endpoint {
        scene: b.alive.scene,
        selector: 55,
        serial: b.alive.serial,
    };
    listener.world_ms = started + 2000;
    assert!(send(
        &mut listener,
        35,
        47,
        request(endpoint, participant, 3).span()
    ));
    assert!(matches!(
        listener.outbound.rpcs.back(),
        Some(HostRpc::Actor(_))
    ));
    let after = listener.intro_movies[&participant].sequence().unwrap();
    drain(&mut listener);
    let done = native_completion(Completed {
        sequence: after,
        participant,
    });
    let snapshot = listener.players.objects().snapshot();
    assert!(!send(&mut listener, 36, 47, done.span()));
    assert_eq!(listener.players.objects().snapshot(), snapshot);
    // The timed sequence stops one host update after its length
    // (`prologue::movies::HOST_FINISH_UPDATE_MS`).
    listener.world_ms = started + 4032;
    tick_with_normal_presentation(&mut listener).unwrap();
    assert!(listener.outbound.rpcs.is_empty());
    listener.world_ms = started + 4034;
    listener.outbound.resize_rpcs(
        nfs_world::session::MAX_RPC_QUEUE,
        HostRpc::Participant(nfs_world::participants::Notification {
            endpoint,
            participant,
            call: nfs_world::participants::Call::Enter,
        }),
    );
    tick_with_normal_presentation(&mut listener).unwrap();
    assert_eq!(listener.players.objects().snapshot(), snapshot);
    drain(&mut listener);
    tick_with_normal_presentation(&mut listener).unwrap();
    assert!(
        matches!(listener.outbound.rpcs.front(), Some(HostRpc::SequenceStop(stop)) if stop.sequence == after)
    );
    assert_eq!(
        listener.participants.stage(participant),
        Some(Stage::IntroMovie)
    );
    drain(&mut listener);
    tick_with_normal_presentation(&mut listener).unwrap();
    assert!(listener.outbound.rpcs.is_empty());
    assert!(send(&mut listener, 36, 47, done.span()));
    assert!(
        !listener
            .outbound
            .rpcs
            .iter()
            .any(|c| matches!(c, HostRpc::Actor(_)))
    );
    assert_eq!(
        listener.participants.stage(participant),
        Some(Stage::FreeRoam)
    );
    assert_eq!(
        listener.intro_movies[&participant].phase(),
        nfs_world::fmv::Phase::Finished
    );
    drain(&mut listener);
    tick_with_normal_presentation(&mut listener).unwrap();
    assert!(listener.outbound.sections.is_empty());
    assert!(listener.outbound.rpcs.is_empty());
    (listener, participant)
}

/// The movie start's `alive` leave reaches the world volumes through the same
/// send path as every notification, so the activity memberships leave with it.
#[test]
fn movie_start_leaves_the_activity_volumes_once_sent() {
    crate::net::players::test_wire::with_native_padding(|| {
        let (mut listener, participant, _) = fixture();
        let content = Arc::make_mut(listener.prologue.as_mut().unwrap());
        content.volumes.activities = (21..=23)
            .map(|serializer| nfs_content::events::discovery::Endpoint {
                scene_key: 909,
                serializer,
            })
            .collect();
        let alive = listener.participants.intro_bindings().unwrap().alive;
        let memberships = |sent: &[HostRpc], method: u32| {
            sent.iter()
                .filter(|rpc| matches!(rpc, HostRpc::GameMode(c) if c.method == method))
                .count()
        };
        listener.outbound.push_rpc(HostRpc::Participant(
            nfs_world::participants::Notification {
                endpoint: alive,
                participant,
                call: nfs_world::participants::Call::Enter,
            },
        ));
        send_all(&mut listener);
        listener.advance_world_volumes(0).unwrap();
        assert_eq!(memberships(&send_all(&mut listener), 0), 3);
        let (_, _, snapshot) = crate::progression::tests::local();
        listener.persistent = Some(Arc::new(
            crate::progression::tests::tables().view(&snapshot).unwrap(),
        ));
        tick_with_normal_presentation(&mut listener).unwrap();
        assert_eq!(
            listener.participants.stage(participant),
            Some(Stage::IntroMovie)
        );
        // Queued but not yet accepted by the session: nothing changes.
        listener.advance_world_volumes(0).unwrap();
        let sent = send_all(&mut listener);
        assert_eq!(memberships(&sent, 1), 0);
        assert!(sent.iter().any(|rpc| matches!(rpc,
            HostRpc::Participant(n) if n.endpoint == alive
                && n.participant == participant
                && n.call == nfs_world::participants::Call::Leave)));
        // That sent the movie start; the next tick leaves the activities.
        listener.advance_world_volumes(0).unwrap();
        assert_eq!(memberships(&send_all(&mut listener), 1), 3);
    });
}

const HELD: &str = "prologue gate held its step";

/// The fixture with committed story state that starts the manu movie.
fn startable() -> (PlayerListener, u16) {
    let (mut listener, participant, _) = fixture();
    let (_, _, snapshot) = crate::progression::tests::local();
    listener.persistent = Some(Arc::new(
        crate::progression::tests::tables().view(&snapshot).unwrap(),
    ));
    (listener, participant)
}

fn movie_step_at(listener: &mut PlayerListener, ms: u64) {
    listener.world_ms = ms;
    listener.advance_story_movies().unwrap();
}

/// A movie start held for at most a second is not reported, nor is a closed
/// gate while the step has nothing to do.
#[test]
fn a_short_movie_hold_and_an_idle_step_are_not_reported() {
    let (mut listener, participant) = startable();
    let start = listener.world_ms;
    let ((), log) = crate::net::players::test_wire::warnings(|| {
        listener
            .outbound
            .push_section(super::super::super::returning::empty_section());
        for ms in [0, 500, 1_000] {
            movie_step_at(&mut listener, start + ms);
        }
        assert!(listener.intro_movies.is_empty());
        listener.outbound.sections.clear();
        movie_step_at(&mut listener, start + 1_050);
        assert!(listener.intro_movies.contains_key(&participant));
    });
    assert!(!log.contains(HELD), "{log}");
    // The selected fixture has completed objective 10: nothing to start.
    let (mut idle, _, _) = fixture();
    let start = idle.world_ms;
    let ((), log) = crate::net::players::test_wire::warnings(|| {
        idle.outbound
            .push_section(super::super::super::returning::empty_section());
        for ms in (0..=3_000).step_by(100) {
            movie_step_at(&mut idle, start + ms);
        }
    });
    assert!(idle.intro_movies.is_empty());
    assert!(!log.contains(HELD), "{log}");
}

/// A movie start held for more than a second is reported once for the wait;
/// the gate itself is unchanged and the movie starts once it opens.
#[test]
fn a_long_movie_hold_is_reported_once() {
    let (mut listener, participant) = startable();
    let start = listener.world_ms;
    let ((), log) = crate::net::players::test_wire::warnings(|| {
        listener
            .outbound
            .push_section(super::super::super::returning::empty_section());
        for ms in (0..=3_000).step_by(50) {
            movie_step_at(&mut listener, start + ms);
        }
        assert!(listener.intro_movies.is_empty(), "the gate still holds");
        listener.outbound.sections.clear();
        movie_step_at(&mut listener, start + 3_050);
        assert!(listener.intro_movies.contains_key(&participant));
    });
    assert_eq!(log.matches(HELD).count(), 1, "{log}");
    assert!(log.contains("intro movie step"));
    assert_eq!(listener.movie_hold.reports, 1);
}

/// The movie selection restores the committed story only when some intro
/// participant could start a movie (free roam, a chapter with a movie, no
/// running movie of its own). The movie step asks on every closed pass, so
/// with no such participant the restore is skipped: a save that cannot be
/// restored is not even read. With one, the restore runs and its failure is
/// reported as before, and a restorable save still selects the movie.
#[test]
fn the_movie_selection_restores_story_state_only_for_a_candidate() {
    let (mut listener, participant) = startable();
    let content = listener.prologue.clone().unwrap();
    assert!(matches!(
        listener.startable_story_movie(&content),
        Ok(Some((p, _))) if p == participant
    ));
    let restorable = listener.persistent.clone();
    listener.persistent = Some(Arc::new(crate::progression::tests::unrestorable_view()));
    assert!(matches!(
        listener.startable_story_movie(&content),
        Err(replication::Error::Shape)
    ));
    // A chapter without a movie: no candidate, no restore.
    let mut without = content.as_ref().clone();
    without.manu_movie = None;
    assert!(matches!(listener.startable_story_movie(&without), Ok(None)));
    // The participant's movie running: it has left free roam.
    listener.persistent = restorable;
    let start = listener.world_ms;
    movie_step_at(&mut listener, start);
    assert!(listener.intro_movies.contains_key(&participant));
    assert_ne!(
        listener.participants.stage(participant),
        Some(Stage::FreeRoam)
    );
    listener.persistent = Some(Arc::new(crate::progression::tests::unrestorable_view()));
    assert!(matches!(listener.startable_story_movie(&content), Ok(None)));
    // The open movie step with that save: no candidate, nothing to report.
    let world_ms = listener.world_ms + 100;
    listener.outbound.rpcs.clear();
    listener.outbound.sections.clear();
    listener.world_ms = world_ms;
    assert!(listener.advance_story_movies().is_ok());
}

// Executes: PRO-MOV-001
// Spec: PRO-MOV-001
#[test]
fn executes_pro_mov_001() {
    crate::feature_steps::example(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/prologue/videos-fades-screens.feature"
        )),
        "PRO-MOV-001",
        &[
            "Given the driver has reached the story objective that starts its intro movie",
            "When the server starts the lead-in sequence and receives reports that it finished",
            "Then a completion report from another participant cannot start playback for the driver",
            "Then the driver’s own completion report starts playback once",
            "Then the server sends the movie’s fade instructions only after earlier world changes and messages have cleared the outgoing queues",
        ],
        || {
            committed_activation_and_native_movie_gates_are_transactional_and_once_only();
            movie_fade_waits_for_publication_and_capacity_failure_keeps_the_movie_unchanged();
        },
    );
}

// Executes: PRO-MOV-002
// Spec: PRO-MOV-002
#[test]
fn executes_pro_mov_002() {
    crate::feature_steps::example(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/prologue/videos-fades-screens.feature"
        )),
        "PRO-MOV-002",
        &[
            "Given the driver has completed the second prologue race and reached the Diner",
            "When the Diner sequence starts and its playback timer elapses",
            "Then the server stops the owned sequence and waits for its completion report before the return drive",
        ],
        diner_replaces_finished_movie_and_timer_waits_for_capacity_and_native_ack,
    );
}

// Executes: PRO-VOL-001
// Spec: PRO-VOL-001
#[test]
fn executes_pro_vol_001() {
    crate::feature_steps::example(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/prologue/map-markers-and-zones.feature"
        )),
        "PRO-VOL-001",
        &[
            "Given the server is monitoring the configured driving activity areas for this driver",
            "When a prologue movie begins and the driver leaves active play",
            "Then the server tells the game the driver has left active play before it withdraws each monitored activity area",
        ],
        movie_start_leaves_the_activity_volumes_once_sent,
    );
}
