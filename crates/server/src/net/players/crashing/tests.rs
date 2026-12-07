// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use nfs_protocol::world::rpc::Serial;
use nfs_world::{
    bits::BitWriter,
    participants::{Bindings, Endpoint},
    replication::{
        Initial,
        entity::creation::{Asset, Catalog, Content as Entities},
        sublevel::{self, Content, Kind, Profile, ordinary},
    },
    sequences::Component,
};
use serde_json::json;

fn request(endpoint: Endpoint, participant: u16, method: u64) -> BitWriter {
    let mut payload = BitWriter::new();
    payload
        .put(endpoint.selector.into(), 9)
        .put(method, 32)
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
fn setup() -> (PlayerListener, Owner) {
    let mut startup = vec![Kind::RpcReferences; 117];
    startup[0] = Kind::Noop;
    let mut garage = vec![Kind::Rpc; 28];
    garage[0] = Kind::Noop;
    let scenes = Content::new(vec![
        (701, sublevel::gameplay::profile().unwrap()),
        (702, Profile::new(false, &startup).unwrap()),
        (703, Profile::new(false, &garage).unwrap()),
    ])
    .unwrap();
    let mut listener = PlayerListener::new(400);
    let creations = scenes
        .profiles()
        .enumerate()
        .map(|(i, (key, p))| {
            ordinary::creation(
                (i + 1) as u16,
                key,
                None,
                Serial::new(0).unwrap(),
                &ordinary::unpopulated(p).unwrap(),
                &scenes,
            )
            .unwrap()
        })
        .collect();
    let records = listener
        .players
        .create_scenes(&[1, 2, 3], creations, &scenes)
        .unwrap();
    listener.participants.bind(&records, 701, 702).unwrap();
    listener.participants.bind_exit(&records, 702, 703).unwrap();
    let bindings = Bindings::from_records(&records, 701, 702).unwrap().unwrap();
    let player = listener
        .players
        .create(
            HOST_SELECTOR as u8,
            400,
            Request {
                name: b"Driver".to_vec(),
                flag: false,
                slot: 0,
            },
        )
        .unwrap()
        .unwrap()
        .id;
    let participant = listener
        .players
        .join(HOST_SELECTOR as u8, 400, player)
        .unwrap()
        .unwrap()
        .id;
    let owner = Owner {
        connection: HOST_SELECTOR as u8,
        persona: 400,
        participant,
    };
    listener.participants.begin(participant).unwrap();
    listener.participants.set_garage([None; 5]).unwrap();
    listener
        .participants
        .receive(request(bindings.inventory, participant, 3).span(), |_| true)
        .unwrap();
    listener.participants.take_garage_bindings();
    listener.participants.finish_persistent(|_| true);
    assert!(listener.participants.begin_progression(participant));
    listener.participants.enter_garage_loading(participant);
    listener.participants.enter_customization(participant);
    let exit = listener.participants.exit_bindings().unwrap();
    for (e, m) in [
        (exit.exit_request, 0),
        (exit.state_77, 3),
        (exit.ready_request, 0),
    ] {
        listener
            .participants
            .receive(request(e, participant, m).span(), |_| true)
            .unwrap();
    }
    listener.participants.take_exited();
    listener.participants.take_arriving();
    listener.participants.arrived(participant);
    assert_eq!(
        listener.participants.stage(participant),
        Some(Stage::FreeRoam)
    );
    let asset = Asset {
        bundle: 9,
        type_id: 77,
        local_index: 0,
    };
    listener.crashes = Some(
        Crashes::new(
            nfs_world::crash::Definition {
                asset,
                manager: Component {
                    scene_key: 701,
                    index: 3,
                },
                embedded_bus: 2,
            },
            Entities::new(
                vec![Catalog::new(9, &[(77, 1)]).unwrap()],
                vec![(asset, nfs_world::crash::profile())],
            )
            .unwrap(),
            4500,
        )
        .unwrap(),
    );
    let logic = crate::garage_logic::GarageLogic::from_json(&logic_document()).unwrap();
    let mut ghosts = BTreeMap::new();
    logic
        .produce(
            crate::garage_logic::Which::Spawn,
            &mut listener.players,
            participant,
            &mut ghosts,
        )
        .unwrap();
    listener.logic_ghosts.insert(participant, ghosts);
    listener.logic = Some(std::sync::Arc::new(logic));
    listener.players.sync_player_views().unwrap();
    listener.players.sync_player_manager().unwrap();
    (listener, owner)
}

fn logic_document() -> serde_json::Value {
    let entity = |id, index| {
        json!({"capture_id":id,
        "asset":{"bundle":10,"type_id":80,"local_index":index},
        "blueprint":{"scene_content_key":701},"roles":[{"kind":"root","bus_count":1}]})
    };
    let empty = json!({"scene_updates":[],"entities":[]});
    json!({
        "format":"nfs-garage-logic","version":1,"build_sha256":crate::content::BUILD,
        "content":{"catalogs":[{"bundle":10,"entries":[[80,2]]}],
            "profiles":([0,1].map(|i|json!({"asset":{"bundle":10,"type_id":80,"local_index":i},"serializers":["root"]})))},
        "spawn":{"scene_updates":[],"entities":[entity(100,0)]},
        "entry":empty,
        "crashed":{"scene_updates":[],"entities":[entity(101,1)],"delete_capture_ids":[100]},
        "resetting":{"scene_updates":[],"entities":[entity(102,1)]},
        "reset_arrived":{"scene_updates":[],"entities":[],"delete_capture_ids":[102]},
        "recovered":{"scene_updates":[],"entities":[entity(100,0)],"delete_capture_ids":[101],
            "events":[{"target":{"capture_id":100},"entity":1,"event":17}]}
    })
}

#[test]
fn reset_presentation_requires_paired_phases_and_cleanup() {
    crate::net::players::test_wire::with_native_padding(|| {
        use crate::garage_logic::GarageLogic;
        for missing in ["resetting", "reset_arrived"] {
            let mut doc = logic_document();
            doc.as_object_mut().unwrap().remove(missing);
            assert!(GarageLogic::from_json(&doc).is_err());
        }
        let mut doc = logic_document();
        doc["reset_arrived"]["delete_capture_ids"] = json!([]);
        assert!(GarageLogic::from_json(&doc).is_err());
        // Older deployment documents remain compatible.
        doc.as_object_mut().unwrap().remove("resetting");
        doc.as_object_mut().unwrap().remove("reset_arrived");
        assert!(GarageLogic::from_json(&doc).is_ok());
    });
}

// Spec: VEH-CRASH-001 (partly: existing cars survive repeated crashes; rendered traffic and subsequent garage entry are observed live)
#[test]
fn crash_keeps_ai_focus_and_existing_traffic_while_driving_presentation_is_hidden() {
    crate::net::players::test_wire::with_native_padding(|| {
        use crate::traffic_content::population::{Input, tests as traffic};
        let (mut listener, owner) = setup();
        let vehicle = car(&mut listener, owner);
        let mut physics = listener
            .players
            .vehicle_physics(owner.connection, owner.persona, vehicle)
            .unwrap();
        physics.position = nfs_world::replication::vehicle::Vector::from_position(
            traffic::focus().position,
            [0.; 3],
            7,
        )
        .unwrap();
        listener
            .players
            .set_vehicle_physics(owner.connection, owner.persona, vehicle, physics)
            .unwrap();
        listener
            .world_cars
            .insert(vehicle, (owner.participant, true));
        assert!(
            listener.ai_focus().unwrap().is_empty(),
            "initial presentation is still required"
        );
        listener.free_roam_presented.insert(owner.participant);
        let initial_focus = listener.ai_focus().unwrap();
        assert_eq!(initial_focus.len(), 1);
        let describe = |focus: &[crate::traffic_content::population::Focus]| {
            focus
                .iter()
                .map(|f| (f.id, f.position, f.velocity, f.forward))
                .collect::<Vec<_>>()
        };
        let (mut population, mut world, content) = traffic::fixture_with(owner.connection);
        let ids = traffic::spawn(&mut population, &mut world, &content, owner.connection)
            .spawned
            .unwrap();
        for cycle in 0..3 {
            listener.participants.crashed(owner.participant).unwrap();
            listener.advance_world_activation().unwrap();
            assert!(listener.participants.in_free_roam().is_empty());
            assert!(!listener.free_roam_presented.contains(&owner.participant));
            let focus = listener.ai_focus().unwrap();
            assert_eq!(describe(&focus), describe(&initial_focus));
            let changes = population
                .advance(
                    &mut world,
                    owner.connection,
                    100,
                    &content,
                    Input {
                        now: 1002 + cycle * 5000,
                        focus: &focus,
                        random: [0; 2],
                    },
                )
                .unwrap();
            assert!(changes.leave.is_empty() && changes.deleted.is_empty());
            assert!(population.count() >= 1);
            assert!(world.objects().get(ids.vehicle).is_some());
            listener.participants.recovered(owner.participant).unwrap();
            listener.advance_world_activation().unwrap();
            assert_eq!(
                describe(&listener.ai_focus().unwrap()),
                describe(&initial_focus)
            );
        }
        listener.world_cars.get_mut(&vehicle).unwrap().1 = false;
        listener.participants.crashed(owner.participant).unwrap();
        assert!(
            listener.ai_focus().unwrap().is_empty(),
            "unready cars remain excluded"
        );
        listener.world_cars.clear();
        assert!(
            listener.ai_focus().unwrap().is_empty(),
            "removed cars cannot retain AI"
        );
    });
}
fn completion_frame(owner: Owner, ghost: u16, sequence: u8) -> BitWriter {
    let call = Completed {
        sequence: ghost,
        participant: owner.participant,
    }
    .encode()
    .unwrap();
    frame::Builder::new()
        .messages(
            None,
            vec![frame::Group {
                channel: 0,
                sequence: Some(sequence),
                messages: vec![frame::Message::Opaque {
                    index: 47,
                    body: call.span(),
                }],
            }],
        )
        .build()
        .unwrap()
}

fn transport_with_snapshot(players: &Players) -> nfs_world::session::Host {
    use nfs_world::{
        application::{Fixed, Policy},
        session::{Host, Ids},
        transport::Codec,
    };
    let key = nfs_world::crypto::session_key(
        "11111111-2222-3333-4444-555555555555",
        "66666666-7777-8888-9999-aaaaaaaaaaaa",
    )
    .unwrap();
    let mut host = Host::new(
        Codec::new(key, [5; 64]).unwrap(),
        Ids {
            client: 1,
            host: 2,
            host_index: 0,
        },
        Policy::default(),
        Box::new(Fixed::new([1, 2, 3])),
    )
    .unwrap();
    for section in split_scenes(
        players.objects().snapshot(),
        nfs_world::application::OUTBOUND_FRAME_BITS,
    )
    .unwrap()
    {
        host.queue_replication(section).unwrap();
    }
    host
}

// Spec: VEH-CRASH-001 (partly: repeated crash completions restore the free-roam state; driving and entering the garage are observed live)
#[test]
fn crash_start_and_completion_are_atomic_under_queue_pressure_and_repeat() {
    crate::net::players::test_wire::with_native_padding(|| {
        let (mut listener, owner) = setup();
        let initial_count = listener.players.objects().len();
        for cycle in 0..3 {
            let mut transport = transport_with_snapshot(&listener.players);
            assert_eq!(
                transport.queue_rpc(HostRpc::SequenceStop(nfs_world::sequences::Stop {
                    sequence: listener.logic_ghosts[&owner.participant][&100],
                    serial: Serial::new(1).unwrap(),
                })),
                Err(nfs_world::session::Error::Replication(
                    replication::Error::UnknownObject
                ))
            );
            let before = listener.players.objects().snapshot();
            let crashes = listener.crashes.as_mut().unwrap();
            crashes
                .observe(&listener.players, owner, cycle * 3 + 1, true, true)
                .unwrap();
            crashes
                .observe(&listener.players, owner, cycle * 3 + 2, false, true)
                .unwrap();
            listener.session_backlog = MAX_PENDING;
            listener.advance_crashes(u64::from(cycle) * 5000).unwrap();
            assert_eq!(listener.players.objects().snapshot(), before);
            assert!(listener.outbound.entries.is_empty());
            assert_eq!(
                listener.participants.stage(owner.participant),
                Some(Stage::FreeRoam)
            );
            listener.session_backlog = 0;
            listener
                .advance_crashes(u64::from(cycle) * 5000 + 1)
                .unwrap();
            assert_eq!(
                listener.participants.stage(owner.participant),
                Some(Stage::Crashing)
            );
            let (section, calls) = listener.outbound.entries.pop_front().unwrap();
            transport
                .queue_replication_after(section.clone(), calls.clone())
                .unwrap();
            let bindings = ResetBindings::from_scene(
                &listener.players,
                listener.participants.exit_bindings().unwrap().state_2.scene,
            )
            .unwrap();
            // Recovery re-enters Alive, so the crash must leave it first.
            // Check both endpoints and order, including retries and repeats.
            assert!(matches!(calls.as_slice(),
                [HostRpc::Participant(leave), HostRpc::Participant(enter)] if
                    leave.participant == owner.participant
                    && leave.endpoint == bindings.alive && leave.call == Call::Leave
                    && enter.participant == owner.participant
                    && enter.endpoint == bindings.cinematic && enter.call == Call::Enter));
            assert_eq!(section.deleted.len(), 1);
            assert_eq!(section.records.len(), 2);
            let ghost = section
                .records
                .iter()
                .find_map(|r| {
                    let Some(Initial::Entity { fields, .. }) = &r.initial else {
                        return None;
                    };
                    matches!(
                        fields[0],
                        nfs_world::replication::entity::Initial::SequenceRoot { .. }
                    )
                    .then_some(r.id)
                })
                .unwrap();
            assert!(!listener.logic_ghosts[&owner.participant].contains_key(&100));
            assert!(!listener.logic_ghosts[&owner.participant].contains_key(&102));
            if cycle > 0 {
                listener
                    .advance_crashes(u64::from(cycle) * 5000 + 4501)
                    .unwrap();
                assert!(listener.outbound.rpcs.iter().any(|rpc| matches!(
                    rpc, HostRpc::SequenceStop(stop) if stop.sequence == ghost
                )));
                if cycle == 2 {
                    // A slow cinematic must be allowed to receive its timer Stop
                    // through the production host's sequence type validation.
                    let stop = listener.outbound.rpcs.pop_front().unwrap();
                    transport
                        .queue_replication_after(returning::empty_section(), vec![stop])
                        .unwrap();
                }
            }
            let wire = completion_frame(owner, ghost, cycle as u8);
            listener
                .outbound
                .resize_entries(MAX_PENDING - 1, (returning::empty_section(), vec![]));
            let crashed = listener.players.objects().snapshot();
            assert!(!listener.frame(Queued {
                advertised: None,
                frame: cycle as u16,
                data: wire.span()
            }));
            assert_eq!(listener.players.objects().snapshot(), crashed);
            assert_eq!(
                listener.participants.stage(owner.participant),
                Some(Stage::Crashing)
            );
            listener.outbound.entries.clear();
            assert!(listener.frame(Queued {
                advertised: None,
                frame: cycle as u16,
                data: wire.span()
            }));
            assert_eq!(
                listener.participants.stage(owner.participant),
                Some(Stage::FreeRoam)
            );
            assert_eq!(listener.players.objects().len(), initial_count);
            assert!(listener.logic_ghosts[&owner.participant].contains_key(&100));
            assert!(!listener.logic_ghosts[&owner.participant].contains_key(&101));
            assert!(!listener.logic_ghosts[&owner.participant].contains_key(&102));
            assert!(!listener.outbound.rpcs.iter().any(|rpc| matches!(
                rpc, HostRpc::SequenceStop(stop) if stop.sequence == ghost
            )));
            // Exercise the socket host's reference validation as well as encoding.
            // Recovered statistics events name entities created by this transition.
            let entries: Vec<_> = listener.outbound.entries.drain(..).collect();
            assert_eq!(entries.len(), 2);
            assert!(!entries[0].0.records.is_empty());
            assert!(entries[0].1.is_empty());
            assert!(entries[1].0.records.is_empty());
            assert!(!entries[1].1.is_empty());
            assert!(matches!(entries[1].1.as_slice(),
                [HostRpc::Event(_), HostRpc::Participant(leave), HostRpc::Participant(enter)] if
                    leave.participant == owner.participant
                    && leave.endpoint == bindings.cinematic && leave.call == Call::Leave
                    && enter.participant == owner.participant
                    && enter.endpoint == bindings.alive && enter.call == Call::Enter));
            for (section, calls) in entries {
                transport.queue_replication_after(section, calls).unwrap();
            }
            assert_eq!(
                transport.queue_rpc(HostRpc::SequenceStop(nfs_world::sequences::Stop {
                    sequence: ghost,
                    serial: Serial::new(1).unwrap(),
                })),
                Err(nfs_world::session::Error::Replication(
                    replication::Error::UnknownObject
                ))
            );
            let complete = listener.players.objects().snapshot();
            listener.outbound.entries.clear();
            listener.outbound.sections.clear();
            assert!(listener.frame(Queued {
                advertised: None,
                frame: cycle as u16,
                data: wire.span()
            }));
            assert_eq!(listener.players.objects().snapshot(), complete);
            assert!(listener.outbound.entries.is_empty());
        }
        assert_eq!(listener.unsupported_rpcs, 0);
    });
}

pub(in crate::net::players) fn car(listener: &mut PlayerListener, owner: Owner) -> u16 {
    use nfs_world::replication::{
        entity::{self, creation::Prefix},
        vehicle,
    };
    listener
        .players
        .create_actor(owner.connection, owner.persona, owner.participant)
        .unwrap();
    let asset = Asset {
        bundle: 12,
        type_id: 30,
        local_index: 0,
    };
    let content = Entities::new(vec![Catalog::new(12, &[(30, 1)]).unwrap()], vec![])
        .unwrap()
        .with_vehicles(vec![(
            asset,
            vehicle::Profile::new(vec![
                vehicle::Kind::Root {
                    property_owner: false,
                },
                vehicle::Kind::Chassis,
            ])
            .unwrap(),
        )])
        .unwrap();
    let root = vehicle::root::State::new(None)
        .unwrap()
        .initial(
            [0.; 3],
            [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            [0.; 3],
            entity::Rpc {
                selector: 0,
                serial: Serial::new(1).unwrap(),
            },
        )
        .unwrap();
    let custom = vehicle::Customization {
        value: 0,
        list_a: vec![],
        list_b: vec![],
        index: None,
        values: [0; 2],
        flag: false,
        tuning: [0; 32],
    };
    let chassis =
        vehicle::chassis::State::new([40., 2., -80.], [0., 0., 0., 1.], 3, custom.clone()).unwrap();
    let creation = vehicle::EntityCreation {
        prefix: Prefix {
            parent: None,
            blueprint: 0,
            sub_id: 1,
            owner: None,
            asset,
        },
        body: vehicle::Body {
            creation: Some(vehicle::Creation {
                setup: None,
                connection_id: owner.connection.into(),
                fields: vec![
                    vehicle::Initial::Root(Box::new(root)),
                    vehicle::Initial::Chassis(Box::new(vehicle::ChassisInitial {
                        rpc: entity::Rpc {
                            selector: 1,
                            serial: Serial::new(2).unwrap(),
                        },
                        vectors: [[None; 3]; 2],
                        custom,
                    })),
                ],
            }),
            updates: vec![
                Some(vehicle::Update::Root(None)),
                Some(chassis.update([0.; 3], 11).unwrap()),
            ],
        },
    };
    listener
        .players
        .create_vehicle(
            owner.connection,
            owner.persona,
            owner.participant,
            1,
            creation,
            &content,
        )
        .unwrap()
        .id
}

#[test]
fn accepted_movement_notifies_scoring_and_nitrous_between_echoes() {
    crate::net::players::test_wire::with_native_padding(|| {
        use crate::net::players::scoring::Nitrous;
        use nfs_world::nitrous_fuel::{Boosts, Buildup, Configuration, Curve, Fuel};

        let (mut listener, owner) = setup();
        let id = car(&mut listener, owner);
        listener.world_cars.insert(id, (owner.participant, true));
        let config = Configuration::new(
            8.0,
            Curve::new(vec![[0.0, 1.0], [2.0, 1.0]]).unwrap(),
            Curve::new(vec![[0.0, 0.0], [2.0, 0.0]]).unwrap(),
            Boosts::default(),
        )
        .unwrap();
        listener.scoring_state.nitrous.insert(
            id,
            Nitrous {
                fuel: Fuel::full(std::sync::Arc::new(config), 5).unwrap(),
                buildup: Buildup::default(),
                transitions: VecDeque::new(),
                last_ms: 0.0,
                clock: None,
            },
        );
        let initial = listener
            .players
            .vehicle_physics(owner.connection, owner.persona, id)
            .unwrap();
        let wire = |revision, seconds: f64| {
            let mut sample = Sample {
                physics: initial.clone(),
                flag: true,
            };
            let clock = seconds.to_bits();
            sample.physics.identity_words = [(clock >> 32) as u32, clock as u32, revision];
            let (header, body) = sample.encode().unwrap();
            let mut frame = BitWriter::new();
            frame
                .put(1 << frame::MOVEMENT, 6)
                .put_span(header.span())
                .put(1, 6)
                .put(id.into(), 16)
                .put(0, 4)
                .put(body.len() as u64, 16)
                .put_span(body.span())
                .align();
            frame
        };
        // Fresh revisions with unchanged pose still carry a new client clock.
        // Stale revisions must neither notify scoring nor replace that clock.
        let mut expected_clock = None;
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
                data: packet.span(),
            }));
            assert_eq!(
                std::mem::take(&mut listener.scoring_state.reported),
                if accepted {
                    BTreeSet::from([id])
                } else {
                    BTreeSet::new()
                },
                "accepted scoring input at {now}ms"
            );
            if accepted {
                expected_clock = Some((seconds, now));
            }
            assert_eq!(listener.scoring_state.nitrous[&id].clock, expected_clock);
            assert_eq!(listener.outbound.sections.len(), usize::from(echo));
            listener.outbound.sections.clear();
        }
        // A rejected echo cannot commit an input notification or clock. The
        // same revision must remain admissible once output capacity returns.
        listener.world_ms = 300;
        let packet = wire(5, 5.2);
        let before = listener.players.objects().snapshot();
        listener
            .outbound
            .resize_sections(MAX_PENDING, crate::net::players::returning::empty_section());
        assert!(!listener.frame(Queued {
            advertised: None,
            frame: 300,
            data: packet.span(),
        }));
        assert_eq!(listener.players.objects().snapshot(), before);
        assert!(listener.scoring_state.reported.is_empty());
        assert_eq!(listener.scoring_state.nitrous[&id].clock, expected_clock);
        listener.outbound.sections.clear();
        assert!(listener.frame(Queued {
            advertised: None,
            frame: 300,
            data: packet.span(),
        }));
        assert_eq!(listener.scoring_state.reported, BTreeSet::from([id]));
        assert_eq!(listener.scoring_state.nitrous[&id].clock, Some((5.2, 300)));
        assert_eq!(listener.outbound.sections.len(), 1);
        assert_eq!(listener.refused, 1);
    });
}

#[test]
fn movement_pulse_between_echoes_survives_and_only_owned_ready_cars_trigger() {
    crate::net::players::test_wire::with_native_padding(|| {
        let (mut listener, owner) = setup();
        let id = car(&mut listener, owner);
        listener.world_cars.insert(id, (owner.participant, true));
        let initial = listener
            .players
            .vehicle_physics(owner.connection, owner.persona, id)
            .unwrap();
        let wire = |revision, signal| {
            let mut sample = Sample {
                physics: initial.clone(),
                flag: true,
            };
            sample.physics.identity_words = [0, 0, revision];
            sample.physics.controls.flags[0] = signal;
            let (header, body) = sample.encode().unwrap();
            let mut frame = BitWriter::new();
            frame
                .put(1 << frame::MOVEMENT, 6)
                .put_span(header.span())
                .put(1, 6)
                .put(id.into(), 16)
                .put(0, 4)
                .put(body.len() as u64, 16)
                .put_span(body.span())
                .align();
            frame
        };
        for (revision, now, signal) in [(1, 100, false), (2, 120, true), (3, 140, false)] {
            listener.world_ms = now;
            let packet = wire(revision, signal);
            assert!(listener.frame(Queued {
                advertised: None,
                frame: revision as u16,
                data: packet.span()
            }));
            listener.outbound.sections.clear();
        }
        assert_eq!(listener.crashes.as_ref().unwrap().pending(), vec![owner]);
        // Neither the short crash pulse nor its clearing report were echoed.
        assert!(
            !listener
                .players
                .vehicle_physics(owner.connection, owner.persona, id)
                .unwrap()
                .controls
                .flags[0]
        );
        listener.advance_crashes(150).unwrap();
        assert_eq!(
            listener.participants.stage(owner.participant),
            Some(Stage::Crashing)
        );

        let (mut fresh, owner) = setup();
        let id = car(&mut fresh, owner);
        let physics = fresh
            .players
            .vehicle_physics(owner.connection, owner.persona, id)
            .unwrap();
        let mut sample = Sample {
            physics,
            flag: true,
        };
        sample.physics.controls.flags[0] = true;
        let (header, body) = sample.encode().unwrap();
        let movement = frame::Movement {
            header: Some(header.span()),
            records: vec![frame::MovementRecord {
                id,
                component: 0,
                data: body.span(),
            }],
        };
        // Unselected/AI traffic never feeds this player's crash state.
        PlayerListener::observe_crashes(
            fresh.crashes.as_mut().unwrap(),
            &fresh.players,
            &fresh.participants,
            &BTreeMap::new(),
            owner.persona,
            &movement,
            (&fresh.event_state, None),
        )
        .unwrap();
        assert!(fresh.crashes.as_ref().unwrap().pending().is_empty());
        PlayerListener::observe_crashes(
            fresh.crashes.as_mut().unwrap(),
            &fresh.players,
            &fresh.participants,
            &BTreeMap::from([(id, (owner.participant, false))]),
            owner.persona,
            &movement,
            (&fresh.event_state, None),
        )
        .unwrap();
        assert!(fresh.crashes.as_ref().unwrap().pending().is_empty());
        assert!(
            PlayerListener::observe_crashes(
                fresh.crashes.as_mut().unwrap(),
                &fresh.players,
                &fresh.participants,
                &BTreeMap::from([(id, (owner.participant, true))]),
                owner.persona + 1,
                &movement,
                (&fresh.event_state, None),
            )
            .is_err()
        );
    });
}

#[test]
fn rollover_relocation_waits_for_publication_and_acknowledgement_then_repeats() {
    exercise_rollover(false);
}

// Spec: VEH-CRASH-002 (partly: a rollover places the car at its reset position and restores free roam; the test does not drive it afterwards)
#[test]
fn controlled_rollover_waits_for_arrival_under_queue_pressure_then_repeats() {
    exercise_rollover(true);
}

fn exercise_rollover(controlled: bool) {
    crate::net::players::test_wire::with_native_padding(|| {
        use nfs_world::replication::vehicle::{
            chassis::{Controls, Motion},
            movement::Sample,
        };
        let stride = if controlled { 6 } else { 4 };
        let (mut listener, owner) = setup();
        if controlled {
            let asset = Asset {
                bundle: 9,
                type_id: 77,
                local_index: 1,
            };
            let layout = nfs_world::sequences::Layout::ControlledArrival;
            let arrival = nfs_world::crash::arrival::Arrivals::new(
                nfs_world::sequences::Definition {
                    layout,
                    asset,
                    manager: Component {
                        scene_key: 701,
                        index: 3,
                    },
                    embedded_bus: 2,
                    channel: Component {
                        scene_key: 701,
                        index: 56,
                    },
                    presentation: None,
                },
                Entities::new(
                    vec![Catalog::new(9, &[(77, 2)]).unwrap()],
                    vec![(asset, layout.profile())],
                )
                .unwrap(),
                700,
            )
            .unwrap();
            listener.crashes = Some(
                listener
                    .crashes
                    .take()
                    .unwrap()
                    .with_arrival(arrival)
                    .unwrap(),
            );
        }
        let car_id = car(&mut listener, owner);
        listener
            .world_cars
            .insert(car_id, (owner.participant, true));
        let mut revision = 0;
        let mut previous_loading = None;
        for cycle in 0..2 {
            let offset = f64::from(cycle) * 20.0;
            for i in 0..41 {
                revision += 1;
                let crashed = i == 40;
                let motion = Motion {
                    identity: (offset + f64::from(i) / 4.0).to_bits(),
                    revision,
                    position: [i as f32, 2.0, -80.0],
                    quaternion: if crashed {
                        [1., 0., 0., 0.]
                    } else {
                        [0., 0., 0., 1.]
                    },
                    velocity: [0.; 3],
                    angular_velocity: [0.; 3],
                };
                let mut controls = Controls::new(4).unwrap();
                controls.flags[0] = crashed;
                let sample = Sample {
                    physics: motion.encode([0.; 3], &controls).unwrap(),
                    flag: true,
                };
                listener
                    .crashes
                    .as_mut()
                    .unwrap()
                    .observe_vehicle(&listener.players, owner, car_id, &sample, true, None)
                    .unwrap();
            }
            listener.world_ms = (offset * 1000.0) as u64 + 10_000;
            let mut transport = transport_with_snapshot(&listener.players);
            listener.advance_crashes(listener.world_ms).unwrap();
            let (creation, calls) = listener.outbound.entries.pop_front().unwrap();
            let sequence = creation.records.last().unwrap().id;
            transport.queue_replication_after(creation, calls).unwrap();
            let done = completion_frame(owner, sequence, cycle * stride);
            // Failure to enqueue the complete transition must not expose the
            // loading entity or consume the sequence completion.
            listener
                .outbound
                .resize_entries(MAX_PENDING - 1, (returning::empty_section(), vec![]));
            let before = listener.players.objects().snapshot();
            assert!(!listener.frame(Queued {
                advertised: None,
                frame: u16::from(cycle * stride),
                data: done.span()
            }));
            assert_eq!(listener.players.objects().snapshot(), before);
            assert!(!listener.logic_ghosts[&owner.participant].contains_key(&102));
            listener.outbound.entries.clear();
            assert!(listener.frame(Queued {
                advertised: None,
                frame: u16::from(cycle * stride),
                data: done.span()
            }));
            assert!(
                listener
                    .crashes
                    .as_ref()
                    .unwrap()
                    .relocating(owner.participant)
            );
            assert_eq!(
                listener.participants.stage(owner.participant),
                Some(Stage::Crashing)
            );
            assert!(listener.logic_ghosts[&owner.participant].contains_key(&101));
            let loading = listener.logic_ghosts[&owner.participant][&102];
            assert_ne!(previous_loading, Some(loading));
            previous_loading = Some(loading);
            assert!(
                listener.outbound.entries[0]
                    .0
                    .records
                    .iter()
                    .any(|r| r.id == loading)
            );
            assert!(listener.outbound.entries[0].0.deleted.contains(&sequence));
            assert!(listener.due_teleport(listener.world_ms).is_none());
            let bindings = ResetBindings::from_scene(
                &listener.players,
                listener.participants.exit_bindings().unwrap().state_2.scene,
            )
            .unwrap();
            // An old/early acknowledgement cannot finish a command not yet sent.
            let ack_body = request(bindings.teleport, owner.participant, 3);
            let ack = |sequence| {
                frame::Builder::new()
                    .messages(
                        None,
                        vec![frame::Group {
                            channel: 0,
                            sequence: Some(sequence),
                            messages: vec![frame::Message::Opaque {
                                index: 47,
                                body: ack_body.span(),
                            }],
                        }],
                    )
                    .build()
                    .unwrap()
            };
            let early = ack(cycle * stride + 1);
            assert!(listener.frame(Queued {
                advertised: None,
                frame: u16::from(cycle * stride + 1),
                data: early.span()
            }));
            assert!(
                listener
                    .crashes
                    .as_ref()
                    .unwrap()
                    .relocating(owner.participant)
            );
            assert!(listener.players.objects().get(loading).is_some());
            for (section, calls) in listener.outbound.entries.drain(..) {
                transport.queue_replication_after(section, calls).unwrap();
            }
            listener.session_backlog = 1;
            assert!(listener.due_teleport(listener.world_ms).is_none());
            listener.session_backlog = 0;
            let command = listener.due_teleport(listener.world_ms).unwrap();
            assert_eq!(command.vehicle, car_id);
            assert_eq!(command.endpoint, bindings.teleport);
            assert_eq!(command.position, [29., 2., -80.]);
            assert_eq!(command.basis, [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]);
            transport
                .queue_content(
                    nfs_world::teleport::CONTENT_TARGET,
                    &command.encode().unwrap(),
                )
                .unwrap();
            listener.teleport_sent();
            assert!(listener.pending_teleports.is_empty());
            // Another participant cannot acknowledge this owner's relocation.
            let mut foreign_crashes = listener.crashes.clone().unwrap();
            let mut foreign_players = listener.players.clone();
            let mut foreign_participants = listener.participants.clone();
            let mut foreign_ghosts = listener.logic_ghosts.clone();
            let bad_body = request(bindings.teleport, owner.participant + 1, 3);
            let objects = foreign_players.objects().len();
            assert!(
                PlayerListener::finish_crash_call(
                    bad_body.span(),
                    &mut foreign_crashes,
                    &mut foreign_players,
                    &mut foreign_participants,
                    listener.logic.as_deref(),
                    &mut foreign_ghosts,
                    owner.persona,
                    None,
                    &listener.event_state,
                )
                .is_err()
            );
            assert_eq!(foreign_players.objects().len(), objects);
            assert!(foreign_crashes.relocating(owner.participant));
            let completed = ack(cycle * stride + 2);
            listener
                .outbound
                .resize_entries(MAX_PENDING - 1, (returning::empty_section(), vec![]));
            let before = listener.players.objects().snapshot();
            assert!(!listener.frame(Queued {
                advertised: None,
                frame: u16::from(cycle * stride + 2),
                data: completed.span()
            }));
            assert_eq!(listener.players.objects().snapshot(), before);
            assert!(listener.players.objects().get(loading).is_some());
            listener.outbound.entries.clear();
            assert!(listener.frame(Queued {
                advertised: None,
                frame: u16::from(cycle * stride + 2),
                data: completed.span()
            }));
            let arrival_id = if controlled {
                assert_eq!(
                    listener.participants.stage(owner.participant),
                    Some(Stage::Crashing)
                );
                assert!(
                    listener
                        .crashes
                        .as_ref()
                        .unwrap()
                        .arriving(owner.participant)
                );
                assert!(!listener.logic_ghosts[&owner.participant].contains_key(&100));
                assert!(!listener.logic_ghosts[&owner.participant].contains_key(&102));
                let actor = listener
                    .players
                    .owned_actor(owner.connection, owner.persona, owner.participant)
                    .unwrap();
                let controlled_flag = |p: &Players| {
                    let replication::Update::Actor(a) = &p.objects().get(actor).unwrap().current
                    else {
                        panic!("actor");
                    };
                    a.flag_a
                };
                assert_eq!(controlled_flag(&listener.players), Some(false));
                let awaiting = listener.players.objects().snapshot();
                listener.advance_crashes(listener.world_ms + 1).unwrap();
                assert_eq!(listener.players.objects().snapshot(), awaiting);
                let states: Vec<_> = listener
                    .outbound
                    .entries
                    .iter()
                    .flat_map(|(_, calls)| calls)
                    .filter_map(|rpc| {
                        if let HostRpc::Participant(n) = rpc {
                            Some(*n)
                        } else {
                            None
                        }
                    })
                    .collect();
                assert_eq!(states, bindings.arrived(owner.participant));
                for (section, calls) in listener.outbound.entries.drain(..) {
                    transport.queue_replication_after(section, calls).unwrap();
                }
                listener.session_backlog = 1;
                listener.advance_crashes(listener.world_ms + 2).unwrap();
                assert_eq!(listener.players.objects().snapshot(), awaiting);
                assert!(listener.outbound.entries.is_empty());
                listener.session_backlog = 0;
                listener.advance_crashes(listener.world_ms + 100).unwrap();
                let ids: Vec<_> = listener
                    .outbound
                    .entries
                    .iter()
                    .flat_map(|(s, _)| &s.records)
                    .filter(|r| {
                        listener
                            .crashes
                            .as_ref()
                            .unwrap()
                            .has_arrival_completion(r.id, 0)
                    })
                    .map(|r| r.id)
                    .collect();
                assert_eq!(ids.len(), 1);
                let arrival_id = ids[0];
                assert_eq!(controlled_flag(&listener.players), Some(true));
                assert!(
                    listener
                        .crashes
                        .as_ref()
                        .unwrap()
                        .pending_arrivals()
                        .is_empty()
                );
                for (section, calls) in listener.outbound.entries.drain(..) {
                    transport.queue_replication_after(section, calls).unwrap();
                }
                listener.advance_crashes(listener.world_ms + 799).unwrap();
                assert!(listener.outbound.entries.is_empty());
                listener
                    .outbound
                    .resize_entries(MAX_PENDING - 1, (returning::empty_section(), vec![]));
                let held = listener.players.objects().snapshot();
                listener.advance_crashes(listener.world_ms + 800).unwrap();
                assert_eq!(listener.players.objects().snapshot(), held);
                listener.outbound.entries.clear();
                listener.advance_crashes(listener.world_ms + 801).unwrap();
                assert_eq!(controlled_flag(&listener.players), Some(false));
                assert_eq!(
                    listener.participants.stage(owner.participant),
                    Some(Stage::Crashing)
                );
                assert_eq!(listener.outbound.entries.len(), 2);
                assert_eq!(listener.outbound.entries[0].0.records[0].id, actor);
                assert!(listener.outbound.entries[0].1.is_empty());
                assert!(listener.outbound.entries[1].0.records.is_empty());
                assert!(
                    matches!(listener.outbound.entries[1].1.as_slice(), [HostRpc::SequenceStop(stop)] if stop.sequence == arrival_id)
                );
                assert_eq!(listener.sequence_fallbacks, [0; 3]);
                for (section, calls) in listener.outbound.entries.drain(..) {
                    transport.queue_replication_after(section, calls).unwrap();
                }
                let completion = completion_frame(owner, arrival_id, cycle * stride + 3);
                listener
                    .outbound
                    .resize_entries(MAX_PENDING - 1, (returning::empty_section(), vec![]));
                let held = listener.players.objects().snapshot();
                assert!(!listener.frame(Queued {
                    advertised: None,
                    frame: u16::from(cycle * stride + 3),
                    data: completion.span()
                }));
                assert_eq!(listener.players.objects().snapshot(), held);
                assert!(
                    listener
                        .crashes
                        .as_ref()
                        .unwrap()
                        .arriving(owner.participant)
                );
                listener.outbound.entries.clear();
                assert!(listener.frame(Queued {
                    advertised: None,
                    frame: u16::from(cycle * stride + 3),
                    data: completion.span()
                }));
                Some(arrival_id)
            } else {
                None
            };
            assert_eq!(
                listener.participants.stage(owner.participant),
                Some(Stage::FreeRoam)
            );
            assert!(
                !listener
                    .crashes
                    .as_ref()
                    .unwrap()
                    .relocating(owner.participant)
            );
            assert!(listener.logic_ghosts[&owner.participant].contains_key(&100));
            assert!(!listener.logic_ghosts[&owner.participant].contains_key(&102));
            assert!(listener.players.objects().get(loading).is_none());
            let entries: Vec<_> = listener.outbound.entries.drain(..).collect();
            assert_eq!(entries.len(), 2);
            assert!(
                entries[0]
                    .0
                    .deleted
                    .contains(&arrival_id.unwrap_or(loading))
            );
            assert!(entries[0].1.is_empty());
            let states: Vec<_> = entries[1]
                .1
                .iter()
                .filter_map(|rpc| {
                    if let HostRpc::Participant(n) = rpc {
                        Some(*n)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(
                states,
                if controlled {
                    bindings.resume(owner.participant)
                } else {
                    bindings.finish(owner.participant)
                }
            );
            for (section, calls) in entries {
                transport.queue_replication_after(section, calls).unwrap();
            }
            let count = listener.players.objects().len();
            let duplicate_sequence = cycle * stride + if controlled { 4 } else { 3 };
            let duplicate = ack(duplicate_sequence);
            assert!(listener.frame(Queued {
                advertised: None,
                frame: u16::from(duplicate_sequence),
                data: duplicate.span()
            }));
            assert_eq!(listener.players.objects().len(), count);
            assert!(listener.outbound.entries.is_empty());
            if let Some(arrival) = arrival_id {
                let duplicate = completion_frame(owner, arrival, cycle * stride + 5);
                assert!(listener.frame(Queued {
                    advertised: None,
                    frame: u16::from(cycle * stride + 5),
                    data: duplicate.span()
                }));
                assert!(listener.outbound.entries.is_empty());
                assert_eq!(listener.players.objects().len(), count);
            }
            listener.outbound.sections.clear();
        }
        assert_eq!(listener.unsupported_rpcs, 0);
    });
}

#[test]
fn crash_without_history_uses_installed_road_spawn_and_rejects_invalid_clock() {
    crate::net::players::test_wire::with_native_padding(|| {
        let (mut listener, owner) = setup();
        let id = car(&mut listener, owner);
        let mut sample = Sample {
            physics: listener
                .players
                .vehicle_physics(owner.connection, owner.persona, id)
                .unwrap(),
            flag: true,
        };
        sample.physics.controls.flags[0] = true;
        sample.physics.identity_words = [0x7ff8_0000, 0, 1];
        let crashes = listener.crashes.as_mut().unwrap();
        assert!(
            crashes
                .observe_vehicle(&listener.players, owner, id, &sample, true, None)
                .is_err()
        );
        assert!(crashes.pending().is_empty());
        sample.physics.identity_words = [0, 0, 1];
        crashes
            .observe_vehicle(&listener.players, owner, id, &sample, true, None)
            .unwrap();
        listener.advance_crashes(1).unwrap();
        let (creation, _) = listener.outbound.entries.pop_front().unwrap();
        let sequence = creation.records.last().unwrap().id;
        let body = Completed {
            sequence,
            participant: owner.participant,
        }
        .encode()
        .unwrap();
        let mut fixture = crate::vehicle_content::layout::tests::fixture();
        fixture["exit_teleport"] = json!({"transform_bits":fixture["main"][1]["transform_bits"]});
        let layout = crate::vehicle_content::layout::Layout::from_json(&fixture).unwrap();
        let result = PlayerListener::finish_crash_call(
            body.span(),
            listener.crashes.as_mut().unwrap(),
            &mut listener.players,
            &mut listener.participants,
            listener.logic.as_deref(),
            &mut listener.logic_ghosts,
            owner.persona,
            Some(&layout),
            &listener.event_state,
        )
        .unwrap()
        .unwrap()
        .unwrap();
        let command = result.2.unwrap();
        assert_eq!(command.position, [7., 0., 0.]);
        assert_eq!(command.vehicle, id);
        assert_eq!(
            listener.participants.stage(owner.participant),
            Some(Stage::Crashing)
        );
    });
}

/// Reports keep their socket receive time between world ticks. The host
/// pairs, at each 1/30 s tick, the velocity of the newest report it has
/// received with the pose of the newest one received a tick earlier; a tick
/// without a new report keeps the last one (observed on 3042 E914 host scan
/// rows). Within one 50 ms batch, a sub-tick must not read a report that
/// arrived after it.
#[test]
fn reports_arriving_between_sub_ticks_keep_their_receive_time() {
    crate::net::players::test_wire::with_native_padding(|| {
        use nfs_world::replication::vehicle::{Physics, SparseVector};
        use nfs_world::scoring::interpreter::{Inputs, Vehicle};

        let (mut listener, owner) = setup();
        let id = car(&mut listener, owner);
        listener.world_cars.insert(id, (owner.participant, true));
        let initial = listener
            .players
            .vehicle_physics(owner.connection, owner.persona, id)
            .unwrap();
        let wire = |revision: u32, seconds: f64, speed: f32| {
            let mut sample = Sample {
                physics: initial.clone(),
                flag: true,
            };
            let clock = seconds.to_bits();
            sample.physics.identity_words = [(clock >> 32) as u32, clock as u32, revision];
            sample.physics.velocity = SparseVector::from_vector([speed, 0., 0.], 5).unwrap();
            let (header, body) = sample.encode().unwrap();
            let mut frame = BitWriter::new();
            frame
                .put(1 << frame::MOVEMENT, 6)
                .put_span(header.span())
                .put(1, 6)
                .put(id.into(), 16)
                .put(0, 4)
                .put(body.len() as u64, 16)
                .put_span(body.span())
                .align();
            frame
        };
        // The last world tick ran at 1000 ms; the next runs at 1050 ms. One
        // report came before it, two between it and the next.
        listener.world_ms = 1_000;
        for (revision, seconds, speed, received) in [
            (1, 5.0, 10.0, 990),
            (2, 5.033, 20.0, 1_010),
            (3, 5.066, 30.0, 1_045),
        ] {
            listener.received_ms = Some(received);
            let packet = wire(revision, seconds, speed);
            assert!(listener.frame(Queued {
                advertised: None,
                frame: received as u16,
                data: packet.span(),
            }));
            listener.received_ms = None;
            listener.outbound.sections.clear();
        }
        let revision = |p: Option<&Physics>| p.map(|p| p.identity_words[2]);
        let tick = 1_000.0 + 1_000.0 / 30.0;
        // The sub-tick at 1033.3 ms: velocity from the report received at
        // 1010 ms, pose from the one received by 1000 ms. Revision 3 (1045)
        // is not yet the host's.
        assert_eq!(revision(listener.players.physics_at(id, tick)), Some(2));
        assert_eq!(revision(listener.players.pose_at(id, tick)), Some(1));
        assert_eq!(revision(listener.players.physics_at(id, 1_050.0)), Some(3));
        // The scoring snapshot is built from the newest report (30 m/s); the
        // walk at the sub-tick reads 20 m/s and the 10 m/s report's pose.
        let latest = listener
            .players
            .vehicle_physics(owner.connection, owner.persona, id)
            .unwrap();
        let inputs = Inputs {
            participant: u64::from(owner.participant),
            vehicle: Some(Vehicle::from_physics(u32::from(id), &latest).unwrap()),
            others: vec![],
            participants: vec![],
            road: None,
            stats: None,
            now: tick / 1000.0,
            time_scale: 1.0,
        };
        let walk = crate::net::players::scoring::posed(&listener.players, &inputs, tick).unwrap();
        let vehicle = walk.vehicle.unwrap();
        assert_eq!(vehicle.velocity, [20.0, 0.0, 0.0]);
        // Before any report is old enough the snapshot stays as it is.
        let early = crate::net::players::scoring::posed(&listener.players, &inputs, 980.0).unwrap();
        assert_eq!(early.vehicle.unwrap().velocity, [30.0, 0.0, 0.0]);
    });
}

/// The host's pose is its keyframed body, which steps from the pose it
/// applied before to the newest report received a tick earlier, integrated
/// to first order (E914 drift-angle field, 3096 of 3105 rows). A 0.2 rad yaw
/// between reports reaches 2 atan(0.1), not 0.2.
#[test]
fn the_walk_pose_is_the_keyframed_step_towards_the_report() {
    crate::net::players::test_wire::with_native_padding(|| {
        use nfs_world::replication::vehicle::Quaternion14;
        use nfs_world::scoring::interpreter::{Inputs, Vehicle};

        let (mut listener, owner) = setup();
        let id = car(&mut listener, owner);
        listener.world_cars.insert(id, (owner.participant, true));
        let initial = listener
            .players
            .vehicle_physics(owner.connection, owner.persona, id)
            .unwrap();
        let yaw = |angle: f32| [0.0, (angle / 2.0).sin(), 0.0, (angle / 2.0).cos()];
        let wire = |revision: u32, seconds: f64, angle: f32| {
            let mut sample = Sample {
                physics: initial.clone(),
                flag: true,
            };
            let clock = seconds.to_bits();
            sample.physics.identity_words = [(clock >> 32) as u32, clock as u32, revision];
            sample.physics.rotation = Quaternion14::from_quaternion(yaw(angle)).unwrap();
            let (header, body) = sample.encode().unwrap();
            let mut frame = BitWriter::new();
            frame
                .put(1 << frame::MOVEMENT, 6)
                .put_span(header.span())
                .put(1, 6)
                .put(id.into(), 16)
                .put(0, 4)
                .put(body.len() as u64, 16)
                .put_span(body.span())
                .align();
            frame
        };
        listener.world_ms = 1_000;
        for (revision, seconds, angle, received) in [(1, 5.0, 0.0, 990), (2, 5.033, 0.2, 1_010)] {
            listener.received_ms = Some(received);
            let packet = wire(revision, seconds, angle);
            assert!(listener.frame(Queued {
                advertised: None,
                frame: received as u16,
                data: packet.span(),
            }));
            listener.received_ms = None;
            listener.outbound.sections.clear();
        }
        let latest = listener
            .players
            .vehicle_physics(owner.connection, owner.persona, id)
            .unwrap();
        let tick = 1_000.0 + 2.0 * 1_000.0 / 30.0;
        let inputs = Inputs {
            participant: u64::from(owner.participant),
            vehicle: Some(Vehicle::from_physics(u32::from(id), &latest).unwrap()),
            others: vec![],
            participants: vec![],
            road: None,
            stats: None,
            now: tick / 1000.0,
            time_scale: 1.0,
        };
        let walk = crate::net::players::scoring::posed(&listener.players, &inputs, tick).unwrap();
        // Row 2 (forward) of a yaw by a: (sin a, 0, cos a).
        let forward = walk.vehicle.unwrap().transform[2];
        let reached = forward[0].atan2(forward[2]);
        let reported = latest.decode([0.0; 3]).unwrap().quaternion;
        let reported = 2.0 * reported[1].atan2(reported[3]);
        // First order from rest: normalize(1, reported/2) is a yaw of 2 atan(reported/2).
        assert!(
            (reached - 2.0 * (reported / 2.0).atan()).abs() < 1e-4,
            "reached {reached}, reported {reported}"
        );
        assert!((reached - reported).abs() > 1e-4, "the report itself");
    });
}

/// E1288 C4 scope (regression): a free-roam crash moves the participant out
/// of free roam, so the scoring pass retires its acquisition and driving-style
/// sessions with the root disable. No rule names a crash: an all-zero bank
/// there queues no zero group and no keeper call, as before. The event
/// start's retire of the same session still queues its group.
#[test]
fn a_free_roam_crash_retire_sends_no_zero_group() {
    crate::net::players::test_wire::with_native_padding(|| {
        use crate::scoring::Which;
        let (mut listener, owner) = setup();
        let p = owner.participant;
        // The constructed scoring participants live on scene 101.
        let scenes =
            Content::new(vec![(101, Profile::new(false, &[Kind::Noop]).unwrap())]).unwrap();
        let (key, profile) = scenes.profiles().next().unwrap();
        let creation = ordinary::creation(
            50,
            key,
            None,
            Serial::new(0).unwrap(),
            &ordinary::unpopulated(profile).unwrap(),
            &scenes,
        )
        .unwrap();
        listener
            .players
            .create_scenes(&[50], vec![creation], &scenes)
            .unwrap();
        let vehicle = car(&mut listener, owner);
        listener.world_cars.insert(vehicle, (p, true));
        listener.free_roam_presented.insert(p);
        listener.scoring = Some(std::sync::Arc::new(
            crate::scoring::tests::content_with_free_roam_cells(),
        ));
        let running = |listener: &PlayerListener| -> Vec<Which> {
            listener
                .scoring_state
                .live
                .get(&p)
                .map(|l| l.entities.iter().map(|e| e.which).collect())
                .unwrap_or_default()
        };
        let clear = |listener: &mut PlayerListener| {
            listener.outbound.sections.clear();
            listener.outbound.rpcs.clear();
            listener.outbound.entries.clear();
        };
        clear(&mut listener);
        listener.advance_scoring(1_000).unwrap();
        assert_eq!(running(&listener), [Which::Acquisition, Which::Scoring]);
        clear(&mut listener);
        listener.participants.crashed(p).unwrap();
        listener.advance_scoring(1_100).unwrap();
        assert!(running(&listener).is_empty(), "both sessions retired");
        assert!(listener.scoring_state.zero_banks.is_empty());
        assert!(listener.scoring_state.pending_awards.is_empty());
        assert!(listener.take_award().is_none());
        let calls = listener
            .outbound
            .rpcs
            .iter()
            .chain(&listener.scoring_state.held_rpcs)
            .filter(|rpc| {
                matches!(
                    rpc,
                    HostRpc::GameMode(call)
                        if matches!(call.arguments, nfs_world::game_mode::Arguments::ScoreAward { .. })
                )
            })
            .count();
        assert_eq!(calls, 0, "no keeper call at a wreck");
        // Back in free roam the sessions start again; an event start retires
        // the driving-style session and that retire queues its zero group.
        listener.participants.recovered(p).unwrap();
        clear(&mut listener);
        listener.advance_scoring(1_200).unwrap();
        assert_eq!(running(&listener), [Which::Acquisition, Which::Scoring]);
        listener
            .retire_event_free_roam_scoring(&BTreeSet::from([p]), 1_300)
            .unwrap();
        assert_eq!(running(&listener), [Which::Acquisition]);
        assert_eq!(listener.scoring_state.zero_banks.len(), 1);
    });
}

mod driving;
