// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::traffic_content::population::{Input, tests as traffic};

fn free_roam() -> (PlayerListener, Owner, u16) {
    let (mut l, owner) = setup();
    let id = car(&mut l, owner);
    l.world_cars.insert(id, (owner.participant, true));
    l.free_roam_presented.insert(owner.participant);
    let mut physics = l
        .players
        .vehicle_physics(owner.connection, owner.persona, id)
        .unwrap();
    physics.position = nfs_world::replication::vehicle::Vector::from_position(
        traffic::focus().position,
        [0.; 3],
        7,
    )
    .unwrap();
    l.players
        .set_vehicle_physics(owner.connection, owner.persona, id, physics)
        .unwrap();
    assert_eq!(
        l.participants.stage(owner.participant),
        Some(Stage::FreeRoam)
    );
    (l, owner, id)
}
// A crash sequence must be signalled by the affected participant, then completed by its own ghost.
fn start_sequence(l: &mut PlayerListener, owner: Owner) -> u16 {
    l.advance_crashes(l.world_ms).unwrap();
    assert_eq!(
        l.participants.stage(owner.participant),
        Some(Stage::Crashing)
    );
    let (creation, _) = l.outbound.entries.pop_front().unwrap();
    creation.records.into_iter().find(|r| matches!(&r.initial,Some(Initial::Entity{fields,..}) if matches!(fields.first(),Some(nfs_world::replication::entity::Initial::SequenceRoot{..})))).unwrap().id
}
fn finish_sequence(l: &mut PlayerListener, owner: Owner, ghost: u16) {
    let done = completion_frame(owner, ghost, 0);
    assert!(l.frame(Queued {
        advertised: None,
        frame: 0,
        data: done.span()
    }));
}

// Executes: VEH-CRASH-001
// Spec: VEH-CRASH-001
#[test]
fn executes_veh_crash_001() {
    crate::net::players::test_wire::with_native_padding(|| {
        crate::feature_steps::run(
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../specs/vehicle/crash-and-reset.feature"
            )),
            "VEH-CRASH-001",
            || {
                (
                    free_roam(),
                    traffic::fixture_with(HOST_SELECTOR as u8),
                    None,
                )
            },
            |((l, owner, _car), (p, world, content), traffic_id), keyword, step| {
                match (keyword, step) {
                    ("Given", "an ordinary traffic car is in range of a driver in free roam") => {
                        *traffic_id = traffic::spawn(p, world, content, owner.connection)
                            .spawned
                            .map(|i| i.vehicle);
                        assert!(traffic_id.is_some());
                        l.participants
                            .bind_return(&l.players.objects().snapshot(), 702)
                            .unwrap();
                    }
                    (
                        "When",
                        "the driver reports a crash and completes the server’s crash sequence",
                    ) => {
                        let crashes = l.crashes.as_mut().unwrap();
                        crashes.observe(&l.players, *owner, 1, true, true).unwrap();
                        crashes.observe(&l.players, *owner, 2, false, true).unwrap();
                        let ghost = start_sequence(l, *owner);
                        l.advance_world_activation().unwrap();
                        let focus = l.ai_focus().unwrap();
                        assert_eq!(focus.len(), 1);
                        let update = p
                            .advance(
                                world,
                                owner.connection,
                                100,
                                content,
                                Input {
                                    now: 5000,
                                    focus: &focus,
                                    random: [0; 2],
                                },
                            )
                            .unwrap();
                        assert!(!update.deleted.contains(&traffic_id.unwrap()));
                        finish_sequence(l, *owner, ghost);
                    }
                    (
                        "Then",
                        "the same traffic car remains in the world and the participant returns to free roam",
                    ) => {
                        assert!(world.objects().get(traffic_id.unwrap()).is_some());
                        assert_eq!(
                            l.participants.stage(owner.participant),
                            Some(Stage::FreeRoam)
                        );
                    }
                    (
                        "Then",
                        "the server accepts the driver’s subsequent garage return through its entry prompt",
                    ) => {
                        let ep = nfs_world::participants::ReturnBindings::from_records(
                            &l.players.objects().snapshot(),
                            702,
                        )
                        .unwrap()
                        .unwrap()
                        .request;
                        for _ in 0..2 {
                            assert!(matches!(
                                l.participants
                                    .receive(request(ep, owner.participant, 0).span(), |p| p
                                        == owner.participant)
                                    .unwrap(),
                                nfs_world::participants::Outcome::Advanced(_)
                            ));
                        }
                        assert_eq!(
                            l.participants.stage(owner.participant),
                            Some(Stage::ReturningToGarage)
                        );
                    }
                    _ => return false,
                }
                true
            },
        )
    });
}

// Executes: VEH-CRASH-002
// Spec: VEH-CRASH-002
#[test]
fn executes_veh_crash_002() {
    crate::net::players::test_wire::with_native_padding(|| {
        crate::feature_steps::run(
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../specs/vehicle/crash-and-reset.feature"
            )),
            "VEH-CRASH-002",
            || (free_roam(), None),
            |((l, owner, vehicle), sent_endpoint), keyword, step| {
                match (keyword, step) {
                    (
                        "Given",
                        "the driver has reported upright road positions followed by a crash with the car at rest on its roof",
                    ) => {
                        use nfs_world::replication::vehicle::{
                            chassis::{Controls, Motion},
                            movement::Sample,
                        };
                        for i in 0..=40 {
                            let inverted = i == 40;
                            let motion = Motion {
                                identity: (f64::from(i) / 4.).to_bits(),
                                revision: i + 1,
                                position: [i as f32, 2., -80.],
                                quaternion: if inverted {
                                    [1., 0., 0., 0.]
                                } else {
                                    [0., 0., 0., 1.]
                                },
                                velocity: [0.; 3],
                                angular_velocity: [0.; 3],
                            };
                            let mut controls = Controls::new(4).unwrap();
                            controls.flags[0] = inverted;
                            let sample = Sample {
                                physics: motion.encode([0.; 3], &controls).unwrap(),
                                flag: true,
                            };
                            l.crashes
                                .as_mut()
                                .unwrap()
                                .observe_vehicle(&l.players, *owner, *vehicle, &sample, true, None)
                                .unwrap();
                        }
                        assert_eq!(l.crashes.as_ref().unwrap().pending(), [*owner]);
                    }
                    ("When", "the game finishes the crash sequence") => {
                        l.world_ms = 10000;
                        let ghost = start_sequence(l, *owner);
                        finish_sequence(l, *owner, ghost);
                        assert!(l.crashes.as_ref().unwrap().relocating(owner.participant));
                        l.outbound.entries.clear();
                    }
                    (
                        "Then",
                        "the server sends the driver’s car an upright road position from before the crash",
                    ) => {
                        let command = l.due_teleport(l.world_ms).unwrap();
                        assert_eq!(command.vehicle, *vehicle);
                        assert_eq!(command.position, [29., 2., -80.]);
                        assert_eq!(command.basis, [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]);
                        *sent_endpoint = Some(command.endpoint);
                        l.teleport_sent();
                    }
                    ("When", "the game acknowledges that teleport for the car") => {
                        let ack = request(sent_endpoint.take().unwrap(), owner.participant, 3);
                        let frame = frame::Builder::new()
                            .messages(
                                None,
                                vec![frame::Group {
                                    channel: 0,
                                    sequence: Some(1),
                                    messages: vec![frame::Message::Opaque {
                                        index: 47,
                                        body: ack.span(),
                                    }],
                                }],
                            )
                            .build()
                            .unwrap();
                        assert!(l.frame(Queued {
                            advertised: None,
                            frame: 1,
                            data: frame.span()
                        }));
                    }
                    ("Then", "the server returns the same driver to free roam") => {
                        assert_eq!(
                            l.participants.stage(owner.participant),
                            Some(Stage::FreeRoam)
                        );
                        assert!(!l.crashes.as_ref().unwrap().relocating(owner.participant));
                    }
                    _ => return false,
                }
                true
            },
        )
    });
}
