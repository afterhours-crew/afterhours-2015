// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
fn player(world: &mut Players, c: u8, p: u64) -> (u16, u16) {
    let player = world
        .create(
            c,
            p,
            Request {
                name: format!("Driver{c}").into_bytes(),
                flag: false,
                slot: 0,
            },
        )
        .unwrap()
        .unwrap()
        .id;
    let participant = world.join(c, p, player).unwrap().unwrap().id;
    world.create_actor(c, p, participant).unwrap();
    (player, participant)
}
fn car(world: &mut Players, c: u8, p: u64, participant: u16, item: u64) -> u16 {
    let (creation, content) = car_creation(c);
    world
        .create_vehicle(c, p, participant, item, creation, &content)
        .unwrap()
        .id
}

fn car_creation(c: u8) -> (vehicle::EntityCreation, entity::creation::Content) {
    use entity::creation::{Asset, Catalog, Content, Prefix};
    let asset = Asset {
        bundle: 2,
        type_id: 30,
        local_index: 0,
    };
    let content = Content::new(vec![Catalog::new(2, &[(30, 1)]).unwrap()], vec![])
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
                serial: nfs_protocol::world::rpc::Serial::new(1).unwrap(),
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
                connection_id: u16::from(c),
                fields: vec![
                    vehicle::Initial::Root(Box::new(root)),
                    vehicle::Initial::Chassis(Box::new(vehicle::ChassisInitial {
                        rpc: entity::Rpc {
                            selector: 1,
                            serial: nfs_protocol::world::rpc::Serial::new(2).unwrap(),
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
    (creation, content)
}

#[test]
fn previews_are_owned_displays_without_inventory_or_driving_authority() {
    let mut world = Players::default();
    let (player_id, one) = player(&mut world, 1, 101);
    let (_, two) = player(&mut world, 2, 202);
    let owned = car(&mut world, 1, 101, one, 1);
    let (creation, content) = car_creation(1);
    let preview = world
        .create_preview_vehicle(1, 101, one, 17, creation.clone(), &content)
        .unwrap()
        .id;
    assert_eq!(world.preview_vehicle(1, 101, one, 17), Some(preview));
    assert_eq!(
        world.owned_vehicles(1, 101),
        [owned, preview].into_iter().collect()
    );
    assert_eq!(world.player_vehicle_item(1, 101, player_id, preview), None);
    assert!(!world.owns_participant_vehicle(1, 101, one, preview));
    assert!(
        world
            .bind_player_vehicle(1, 101, one, Some(preview))
            .is_err()
    );
    let before = world.objects().snapshot();
    assert!(
        world
            .create_preview_vehicle(1, 101, one, 17, creation.clone(), &content)
            .is_err()
    );
    assert!(
        world
            .create_preview_vehicle(1, 101, two, 17, creation.clone(), &content)
            .is_err()
    );
    let mut wrong = creation.clone();
    wrong.body.creation.as_mut().unwrap().connection_id = 2;
    assert!(
        world
            .create_preview_vehicle(1, 101, one, 18, wrong, &content)
            .is_err()
    );
    assert!(world.remove_preview_vehicle(2, 202, one, 17).is_err());
    assert_eq!(world.objects().snapshot(), before);
    let (creation, other_content) = car_creation(2);
    let other = world
        .create_preview_vehicle(2, 202, two, 17, creation, &other_content)
        .unwrap()
        .id;
    assert_eq!(world.remove_preview_vehicle(1, 101, one, 17), Ok(preview));
    assert!(world.objects().get(preview).is_none());
    assert_eq!(world.preview_vehicle(2, 202, two, 17), Some(other));
    assert_eq!(world.owned_vehicle(1, 101, one, 1), Some(owned));
}

fn entries(record: &Record) -> Vec<Entry> {
    let Update::ParticipantLocationMap(map) = &record.update else {
        panic!()
    };
    map.groups
        .iter()
        .flatten()
        .flat_map(|g| g.entries.clone())
        .collect()
}

#[test]
fn temporary_player_car_has_seats_physics_and_map_but_no_inventory_identity() {
    let mut world = Players::default();
    world.enable_player_manager().unwrap();
    let (_, one) = player(&mut world, 1, 101);
    let (_, two) = player(&mut world, 2, 202);
    world.sync_player_manager().unwrap();
    let owned = car(&mut world, 1, 101, one, 1);
    let (creation, content) = car_creation(1);
    let temporary = world
        .create_temporary_vehicle(1, 101, one, creation.clone(), &content)
        .unwrap()
        .id;
    assert_eq!(world.owned_vehicle(1, 101, one, 1), Some(owned));
    assert_eq!(world.temporary_vehicle(1, 101, one), Some(temporary));
    assert_eq!(world.temporary_vehicle(2, 202, one), None);
    assert_eq!(world.vehicle_item_of(1, 101, temporary), None);
    assert!(world.owns_participant_vehicle(1, 101, one, temporary));
    assert!(world.owns_participant_vehicle(1, 101, one, owned));
    assert!(!world.owns_participant_vehicle(2, 202, two, temporary));
    assert!(!world.owns_participant_vehicle(1, 202, one, temporary));
    assert!(!world.owns_participant_vehicle(2, 101, one, temporary));
    assert_eq!(
        world.owned_vehicles(1, 101),
        [owned, temporary].into_iter().collect()
    );
    assert!(world.owned_vehicles(2, 202).is_empty());
    assert!(
        !world
            .bind_player_vehicle(1, 101, one, Some(temporary))
            .unwrap()
            .is_empty()
    );
    assert!(
        world
            .bind_player_vehicle(2, 202, two, Some(temporary))
            .is_err()
    );
    assert_eq!(
        world.remove_temporary_vehicle(1, 101, one),
        Err(Error::Shape)
    );
    assert!(world.vehicle_physics(1, 101, temporary).is_ok());
    assert!(world.vehicle_physics(2, 202, temporary).is_err());
    let mut physics = world.vehicle_physics(1, 101, temporary).unwrap();
    physics.position = vehicle::Vector::from_position([80., 2., -80.], [0.; 3], 7).unwrap();
    world
        .set_vehicle_physics(1, 101, temporary, physics)
        .unwrap();
    let map = world
        .sync_location_map(1, 101, &BTreeMap::from([(one, temporary)]), [0.; 3])
        .unwrap()
        .unwrap();
    assert_eq!(entries(&map).len(), 1);
    assert_eq!(entries(&map)[0].participant, one);
    assert!(
        world
            .sync_location_map(2, 202, &BTreeMap::from([(two, temporary)]), [0.; 3])
            .is_err()
    );
    assert!(
        world
            .create_temporary_vehicle(1, 101, one, creation.clone(), &content)
            .is_err()
    );
    world.bind_player_vehicle(1, 101, one, None).unwrap();
    assert_eq!(world.remove_temporary_vehicle(1, 101, one), Ok(temporary));
    assert_eq!(world.temporary_vehicle(1, 101, one), None);
    assert!(!world.owns_participant_vehicle(1, 101, one, temporary));
    assert!(world.vehicle_physics(1, 101, temporary).is_err());
    assert_eq!(world.owned_vehicle(1, 101, one, 1), Some(owned));
    assert!(world.objects().get(owned).is_some());
    assert!(
        world
            .bind_player_vehicle(1, 101, one, Some(temporary))
            .is_err()
    );
    let replacement = world
        .create_temporary_vehicle(1, 101, one, creation, &content)
        .unwrap()
        .id;
    assert_ne!(replacement, temporary);
}

#[test]
fn failed_or_foreign_temporary_creation_keeps_both_owners_and_allocator_unchanged() {
    let mut world = Players::default();
    let (_, one) = player(&mut world, 1, 101);
    let (_, two) = player(&mut world, 2, 202);
    let (creation, content) = car_creation(1);
    let mut control = world.clone();
    let before = world.objects().len();
    assert!(
        world
            .create_temporary_vehicle(2, 202, one, creation.clone(), &content)
            .is_err()
    );
    assert!(
        world
            .create_temporary_vehicle(1, 101, two, creation.clone(), &content)
            .is_err()
    );
    let mut invalid = creation.clone();
    invalid.prefix.asset.bundle = 999;
    assert!(
        world
            .create_temporary_vehicle(1, 101, one, invalid, &content)
            .is_err()
    );
    let mut foreign = creation.clone();
    foreign.body.creation.as_mut().unwrap().connection_id = 2;
    assert!(
        world
            .create_temporary_vehicle(1, 101, one, foreign, &content)
            .is_err()
    );
    assert_eq!(world.objects().len(), before);
    assert_eq!(world.temporary_vehicle(1, 101, one), None);
    let expected = control
        .create_temporary_vehicle(1, 101, one, creation.clone(), &content)
        .unwrap();
    assert_eq!(
        world
            .create_temporary_vehicle(1, 101, one, creation, &content)
            .unwrap(),
        expected
    );
    let (other, content) = car_creation(2);
    let other = world
        .create_temporary_vehicle(2, 202, two, other, &content)
        .unwrap()
        .id;
    assert_eq!(world.owned_vehicles(2, 202), [other].into_iter().collect());
    assert_eq!(
        world.remove_temporary_vehicle(1, 101, two),
        Err(Error::UnknownObject)
    );
    assert_eq!(world.temporary_vehicle(2, 202, two), Some(other));
}

#[test]
fn customization_updates_only_owned_chassis_and_preserves_motion_and_identity() {
    let mut world = Players::default();
    let (player, participant) = player(&mut world, 1, 101);
    let car = car(&mut world, 1, 101, participant, 10);
    assert_eq!(
        world.player_vehicle_item(1, 101, player, car),
        Some((participant, 10))
    );
    assert_eq!(world.player_vehicle_item(2, 101, player, car), None);
    let before = world.objects().get(car).unwrap().clone();
    let Update::Vehicle { fields, .. } = &before.current else {
        panic!()
    };
    let Some(vehicle::Update::Chassis(chassis)) = &fields[1] else {
        panic!()
    };
    let mut custom = vehicle::Customization {
        value: 0,
        list_a: vec![],
        list_b: vec![],
        index: None,
        values: [0; 2],
        flag: false,
        tuning: [0; 32],
    };
    custom.values[0] = 2;
    assert!(
        world
            .set_vehicle_customization(2, 101, car, custom.clone())
            .is_err()
    );
    assert_eq!(world.objects().get(car).unwrap(), &before);
    let record = world
        .set_vehicle_customization(1, 101, car, custom.clone())
        .unwrap()
        .unwrap();
    let Update::Vehicle { fields, .. } = record.update else {
        panic!()
    };
    assert!(fields[0].is_none());
    let Some(vehicle::Update::Chassis(delta)) = &fields[1] else {
        panic!()
    };
    assert_eq!(delta.custom, Some(custom.clone()));
    assert!(delta.physics.is_none() && delta.flag.is_none() && delta.pair.is_none());
    let after = world.objects().get(car).unwrap();
    assert_eq!(after.initial, before.initial);
    let Update::Vehicle { fields, .. } = &after.current else {
        panic!()
    };
    let Some(vehicle::Update::Chassis(current)) = &fields[1] else {
        panic!()
    };
    assert_eq!(current.physics, chassis.physics);
    assert_eq!(current.flag, chassis.flag);
    assert_eq!(current.pair, chassis.pair);
    assert!(
        world
            .set_vehicle_customization(1, 101, car, custom)
            .unwrap()
            .is_none()
    );
}

#[test]
fn equipment_delta_rejects_foreign_cars_motion_and_creation_and_keeps_identity() {
    let mut world = Players::default();
    let (_, participant) = player(&mut world, 1, 101);
    let car = car(&mut world, 1, 101, participant, 10);
    let before = world.objects().get(car).unwrap().clone();
    let Update::Vehicle { fields, .. } = &before.current else {
        panic!()
    };
    let Some(vehicle::Update::Chassis(chassis)) = &fields[1] else {
        panic!()
    };
    let mut custom = vehicle::Customization {
        value: 0,
        list_a: vec![],
        list_b: vec![],
        index: None,
        values: [0; 2],
        flag: false,
        tuning: [0; 32],
    };
    custom.values[0] = 2;
    let delta = vehicle::Body {
        creation: None,
        updates: vec![
            None,
            Some(vehicle::Update::Chassis(Box::new(vehicle::ChassisUpdate {
                physics: None,
                flag: None,
                custom: Some(custom),
                pair: None,
            }))),
        ],
    };
    assert_eq!(
        world.set_vehicle_equipment(2, 101, car, delta.clone()),
        Err(Error::UnknownObject)
    );
    let mut invalid = delta.clone();
    invalid.updates[1] = fields[1].clone();
    assert!(world.set_vehicle_equipment(1, 101, car, invalid).is_err());
    let mut invalid = delta.clone();
    invalid.updates[0] = Some(vehicle::Update::Root(None));
    assert!(world.set_vehicle_equipment(1, 101, car, invalid).is_err());
    assert_eq!(world.objects().get(car), Some(&before));
    assert!(
        world
            .set_vehicle_equipment(1, 101, car, delta.clone())
            .unwrap()
            .is_some()
    );
    assert_eq!(world.objects().get(car).unwrap().initial, before.initial);
    assert_eq!(
        world.vehicle_physics(1, 101, car).unwrap(),
        chassis.physics.clone().unwrap()
    );
    assert!(
        world
            .set_vehicle_equipment(1, 101, car, delta)
            .unwrap()
            .is_none()
    );
}
#[test]
fn marker_moves_clears_and_rebinds_to_three_car_lifetimes() {
    let mut world = Players::default();
    let (_, participant) = player(&mut world, 1, 101);
    assert_eq!(
        world
            .sync_location_map(1, 101, &BTreeMap::new(), [0.; 3])
            .unwrap(),
        None
    );
    let mut map_id = None;
    for lifetime in 0..3 {
        let car = car(&mut world, 1, 101, participant, 10);
        let cars = BTreeMap::from([(participant, car)]);
        let published = world
            .sync_location_map(1, 101, &cars, [0.; 3])
            .unwrap()
            .unwrap();
        assert_eq!(published.initial.is_some(), lifetime == 0);
        assert_eq!(*map_id.get_or_insert(published.id), published.id);
        assert_eq!(
            entries(&published),
            vec![Entry {
                participant,
                x: Coordinate::from_world(40.).unwrap(),
                z: Coordinate::from_world(-80.).unwrap()
            }]
        );
        assert!(
            world
                .sync_location_map(1, 101, &cars, [0.; 3])
                .unwrap()
                .is_none()
        );
        let mut physics = world.vehicle_physics(1, 101, car).unwrap();
        physics.position = vehicle::Vector::from_position([100., 2., -180.], [0.; 3], 7).unwrap();
        world.set_vehicle_physics(1, 101, car, physics).unwrap();
        let moved = world
            .sync_location_map(1, 101, &cars, [0.; 3])
            .unwrap()
            .unwrap();
        assert_eq!(entries(&moved)[0].x, Coordinate::from_world(100.).unwrap());
        let empty = world
            .sync_location_map(1, 101, &BTreeMap::new(), [0.; 3])
            .unwrap()
            .unwrap();
        assert_eq!(empty.id, published.id);
        assert!(entries(&empty).is_empty());
        world.remove_vehicle(1, 101, participant, 10).unwrap();
        assert_eq!(
            world.sync_location_map(1, 101, &cars, [0.; 3]),
            Err(Error::UnknownObject)
        );
    }
}
#[test]
fn ownership_bad_pairs_and_map_references_fail_without_mutation() {
    let mut world = Players::default();
    let (a, ap) = player(&mut world, 1, 101);
    let (_, bp) = player(&mut world, 2, 202);
    let ac = car(&mut world, 1, 101, ap, 10);
    let bc = car(&mut world, 2, 202, bp, 20);
    let first = world
        .sync_location_map(1, 101, &BTreeMap::from([(ap, ac)]), [0.; 3])
        .unwrap()
        .unwrap();
    let second = world
        .sync_location_map(2, 202, &BTreeMap::from([(bp, bc)]), [0.; 3])
        .unwrap()
        .unwrap();
    assert_ne!(first.id, second.id);
    let before = world.objects.snapshot();
    for (c, p, pairs) in [
        (1, 101, vec![(bp, bc)]),
        (2, 202, vec![(ap, ac)]),
        (1, 202, vec![(ap, ac)]),
        (1, 101, vec![(ap, bc)]),
        (1, 101, vec![(ap, ac), (bp, bc)]),
    ] {
        assert_eq!(
            world.sync_location_map(c, p, &pairs.into_iter().collect(), [0.; 3]),
            Err(Error::UnknownObject)
        );
        assert_eq!(world.objects.snapshot(), before);
    }
    let invalid = Update::ParticipantLocationMap(location_map::Update {
        groups: Some(vec![Group {
            value: 255,
            entries: vec![Entry {
                participant: a,
                x: Coordinate::from_raw(0).unwrap(),
                z: Coordinate::from_raw(0).unwrap(),
            }],
        }]),
    });
    assert_eq!(
        world.objects.change(first.id, invalid),
        Err(Error::UnknownObject)
    );
    assert_eq!(world.objects.remove(ap), Err(Error::UnknownObject));
    assert_eq!(world.objects.snapshot(), before);
    world
        .sync_location_map(1, 101, &BTreeMap::new(), [0.; 3])
        .unwrap();
    assert_eq!(world.objects.get(second.id).unwrap().current, second.update);
}

fn service(world: &mut Players, key: u32) -> (crate::world_activation::Site, u16) {
    use sublevel::{Content, Kind, Profile, ordinary};
    let content = Content::new(vec![(
        key,
        Profile::new(false, &[Kind::Noop, Kind::RpcFourReferences]).unwrap(),
    )])
    .unwrap();
    let level = u16::try_from(key).unwrap();
    let creation = ordinary::creation(
        level,
        key,
        None,
        nfs_protocol::world::rpc::Serial::new(0).unwrap(),
        &ordinary::unpopulated(content.profile(key).unwrap()).unwrap(),
        &content,
    )
    .unwrap();
    let scene = world
        .create_scenes(&[level], vec![creation], &content)
        .unwrap()[0]
        .id;
    (
        crate::world_activation::Site {
            scene_key: key,
            serializer: 1,
        },
        scene,
    )
}

fn service_refs(world: &Players, scene: u16) -> [Option<u16>; 4] {
    let Update::SubLevel { fields, .. } = &world.objects.get(scene).unwrap().current else {
        panic!()
    };
    let Some(sublevel::Update::FourReferences(refs)) = &fields[1] else {
        panic!()
    };
    *refs
}

#[test]
fn service_binds_after_map_creation_and_rebinds_across_garage_lifetimes() {
    let mut world = Players::default();
    let (_, participant) = player(&mut world, 1, 101);
    let (site, scene) = service(&mut world, 501);
    let mut map_id = None;
    for lifetime in 0..3 {
        let car_id = car(&mut world, 1, 101, participant, 10);
        let cars = BTreeMap::from([(participant, car_id)]);
        let batch = world
            .sync_location_service(1, 101, &cars, [0.; 3], site)
            .unwrap();
        assert_eq!(batch.len(), 2);
        assert_eq!(batch[0].initial.is_some(), lifetime == 0);
        assert_eq!(*map_id.get_or_insert(batch[0].id), batch[0].id);
        assert_eq!(batch[1].id, scene);
        assert_eq!(
            service_refs(&world, scene),
            [Some(0), Some(0), Some(0), map_id]
        );
        // Unchanged cars produce neither another map nor a redundant binding.
        assert!(
            world
                .sync_location_service(1, 101, &cars, [0.; 3], site)
                .unwrap()
                .is_empty()
        );
        let mut physics = world.vehicle_physics(1, 101, car_id).unwrap();
        physics.position = vehicle::Vector::from_position([160., 2., -200.], [0.; 3], 7).unwrap();
        world.set_vehicle_physics(1, 101, car_id, physics).unwrap();
        let moved = world
            .sync_location_service(1, 101, &cars, [0.; 3], site)
            .unwrap();
        assert_eq!(moved.len(), 1);
        assert_eq!(
            entries(&moved[0])[0].x,
            Coordinate::from_world(160.).unwrap()
        );
        let cleared = world
            .sync_location_service(1, 101, &BTreeMap::new(), [0.; 3], site)
            .unwrap();
        assert_eq!(cleared.len(), 2);
        assert!(entries(&cleared[0]).is_empty());
        assert_eq!(service_refs(&world, scene), [Some(0); 4]);
        world.remove_vehicle(1, 101, participant, 10).unwrap();
        assert!(
            world
                .sync_location_service(1, 101, &BTreeMap::new(), [0.; 3], site)
                .unwrap()
                .is_empty()
        );
    }
    // A fresh connection owns a fresh world; no retired map reference survives.
    let mut reconnect = Players::default();
    let (_, scene) = service(&mut reconnect, 501);
    assert_eq!(service_refs(&reconnect, scene), [Some(0); 4]);
}

#[test]
fn paced_human_map_publishes_moves_once_a_period_and_membership_at_once() {
    let mut world = Players::default();
    let (_, participant) = player(&mut world, 1, 101);
    let (site, scene) = service(&mut world, 501);
    let car_id = car(&mut world, 1, 101, participant, 10);
    let cars = BTreeMap::from([(participant, car_id)]);
    let move_to = |world: &mut Players, x: f32| {
        let mut physics = world.vehicle_physics(1, 101, car_id).unwrap();
        physics.position = vehicle::Vector::from_position([x, 2., -200.], [0.; 3], 7).unwrap();
        world.set_vehicle_physics(1, 101, car_id, physics).unwrap();
    };
    // Creation and binding go at once.
    let created = world
        .sync_location_service_paced(1, 101, &cars, [0.; 3], site, 10_000)
        .unwrap();
    assert_eq!(created.len(), 2);
    let map = created[0].id;
    assert_eq!(service_refs(&world, scene)[3], Some(map));
    // A car moving every client frame (30 Hz) publishes once a period, with
    // the newest position.
    let mut published = Vec::new();
    for frame in 1..=90u64 {
        let now = 10_000 + frame * 33;
        move_to(&mut world, 100. + frame as f32 * 2.);
        let batch = world
            .sync_location_service_paced(1, 101, &cars, [0.; 3], site, now)
            .unwrap();
        if !batch.is_empty() {
            assert_eq!(batch.len(), 1);
            assert_eq!(batch[0].id, map);
            assert_eq!(
                entries(&batch[0])[0].x,
                Coordinate::from_world(100. + frame as f32 * 2.).unwrap()
            );
            published.push(now);
        }
    }
    assert_eq!(published, [11_023, 12_046]);
    assert!(
        published
            .windows(2)
            .all(|w| w[1] - w[0] >= HUMAN_MAP_PERIOD_MS - 33)
    );
    // Leaving the world (garage return) clears at once, inside the period.
    let cleared = world
        .sync_location_service_paced(1, 101, &BTreeMap::new(), [0.; 3], site, 13_000)
        .unwrap();
    assert_eq!(cleared.len(), 2);
    assert!(entries(&cleared[0]).is_empty());
    // A new world car (membership) publishes and rebinds at once.
    let again = world
        .sync_location_service_paced(1, 101, &cars, [0.; 3], site, 13_010)
        .unwrap();
    assert_eq!(again.len(), 2);
    assert_eq!(service_refs(&world, scene)[3], Some(map));
}

#[test]
fn service_rejects_foreign_binding_and_bad_sites_without_partial_map_mutation() {
    let mut world = Players::default();
    let (_, a) = player(&mut world, 1, 101);
    let (_, b) = player(&mut world, 2, 202);
    let ac = car(&mut world, 1, 101, a, 10);
    let bc = car(&mut world, 2, 202, b, 20);
    let (site, scene) = service(&mut world, 501);
    let (other_site, other_scene) = service(&mut world, 502);
    let a_cars = BTreeMap::from([(a, ac)]);
    let b_cars = BTreeMap::from([(b, bc)]);
    let empty = world.objects.snapshot();
    for bad in [
        crate::world_activation::Site {
            scene_key: 999,
            ..site
        },
        crate::world_activation::Site {
            serializer: 0,
            ..site
        },
        crate::world_activation::Site {
            serializer: usize::MAX,
            ..site
        },
    ] {
        assert!(
            world
                .sync_location_service(1, 101, &a_cars, [0.; 3], bad)
                .is_err()
        );
        assert_eq!(world.objects.snapshot(), empty);
        assert!(world.location_maps.is_empty());
    }
    world
        .sync_location_service(1, 101, &a_cars, [0.; 3], site)
        .unwrap();
    let first_refs = service_refs(&world, scene);
    let before = world.objects.snapshot();
    for cars in [&a_cars, &b_cars, &BTreeMap::new()] {
        assert_eq!(
            world.sync_location_service(2, 202, cars, [0.; 3], site),
            Err(Error::UnknownObject)
        );
        assert_eq!(world.objects.snapshot(), before);
    }
    world
        .sync_location_service(2, 202, &b_cars, [0.; 3], other_site)
        .unwrap();
    assert_ne!(first_refs[3], service_refs(&world, other_scene)[3]);
    world
        .sync_location_service(2, 202, &BTreeMap::new(), [0.; 3], other_site)
        .unwrap();
    assert_eq!(service_refs(&world, scene), first_refs);
}

fn rival(world: &mut Players, c: u8, p: u64, key: u64) -> super::super::ai::Ids {
    let (mut creation, content) = car_creation(0);
    creation.prefix.owner = None;
    world
        .spawn_ai_vehicle(
            c,
            p,
            super::super::ai::Request {
                key,
                name: b"ID_TEST_ROAMER".to_vec(),
                flags: [true, true],
                words: [1, 2],
                mode: 2,
            },
            creation,
            &content,
        )
        .unwrap()
        .unwrap()
        .ids
}

/// A spawned rival's participant and current car position.
fn at(world: &Players, c: u8, p: u64, key: u64) -> (u16, [f32; 3]) {
    let ids = world.ai_ids(c, p, key).unwrap();
    let position = world
        .ai_vehicle_physics(c, p, key)
        .unwrap()
        .position
        .to_position([0.; 3], 7)
        .unwrap();
    (ids.participant, position)
}

#[test]
fn rivals_have_their_own_first_slot_map_alongside_the_human_marker() {
    let mut world = Players::default();
    let (_, participant) = player(&mut world, 1, 101);
    player(&mut world, 2, 202);
    let (site, scene) = service(&mut world, 501);
    // No rival yet: no map and no binding.
    assert!(
        world
            .sync_rival_locations(1, 101, &[], site, 0)
            .unwrap()
            .is_empty()
    );
    assert_eq!(service_refs(&world, scene), [Some(0); 4]);
    let a = rival(&mut world, 1, 101, 7);
    let b = rival(&mut world, 1, 101, 8);
    let other = rival(&mut world, 2, 202, 7);
    // Another session's participant, a human participant and duplicates fail
    // without mutation.
    let before = world.objects.snapshot();
    let (a7, a8) = (at(&world, 1, 101, 7), at(&world, 1, 101, 8));
    let foreign = at(&world, 2, 202, 7);
    for entries in [
        vec![foreign],
        vec![(participant, [0.; 3])],
        vec![a7, a7],
        vec![(a7.0, [f32::NAN, 0., 0.])],
    ] {
        assert!(
            world
                .sync_rival_locations(1, 101, &entries, site, 0)
                .is_err()
        );
        assert_eq!(world.objects.snapshot(), before);
    }
    let batch = world
        .sync_rival_locations(1, 101, &[a8, a7], site, 0)
        .unwrap();
    assert_eq!(batch.len(), 2);
    assert!(matches!(
        batch[0].initial,
        Some(Initial::ParticipantLocationMap)
    ));
    let map = batch[0].id;
    assert_eq!(batch[1].id, scene);
    assert_eq!(
        entries(&batch[0])
            .iter()
            .map(|e| e.participant)
            .collect::<Vec<_>>(),
        vec![a.participant, b.participant]
    );
    assert!(
        !entries(&batch[0])
            .iter()
            .any(|e| e.participant == other.participant)
    );
    assert_eq!(
        service_refs(&world, scene),
        [Some(map), Some(0), Some(0), Some(0)]
    );
    // The human marker keeps its own last slot and leaves the rivals bound.
    let car_id = car(&mut world, 1, 101, participant, 10);
    world
        .sync_location_service(
            1,
            101,
            &BTreeMap::from([(participant, car_id)]),
            [0.; 3],
            site,
        )
        .unwrap();
    let refs = service_refs(&world, scene);
    assert_eq!(refs[0], Some(map));
    assert!(refs[3].is_some_and(|human| human != map && human != 0));
    // Unchanged rivals produce nothing; a moved rival updates only the map.
    assert!(
        world
            .sync_rival_locations(1, 101, &[a7, a8], site, 100)
            .unwrap()
            .is_empty()
    );
    let mut physics = world.ai_vehicle_physics(1, 101, 7).unwrap();
    physics.position = vehicle::Vector::from_position([300., 2., 900.], [0.; 3], 7).unwrap();
    world.set_ai_vehicle_physics(1, 101, 7, physics).unwrap();
    // Position-only changes wait for the official republish period.
    let (a7, a8) = (at(&world, 1, 101, 7), at(&world, 1, 101, 8));
    assert!(
        world
            .sync_rival_locations(1, 101, &[a7, a8], site, 1899)
            .unwrap()
            .is_empty()
    );
    let moved = world
        .sync_rival_locations(1, 101, &[a7, a8], site, 1900)
        .unwrap();
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].id, map);
    let moved_entry = entries(&moved[0])
        .into_iter()
        .find(|e| e.participant == a.participant)
        .unwrap();
    assert_eq!(moved_entry.x, Coordinate::from_world(300.).unwrap());
    assert_eq!(moved_entry.z, Coordinate::from_world(900.).unwrap());
    // Retirement removes each rival from the map in its own transaction,
    // before the participant's deletion, and keeps the slot bound.
    let first = world.remove_ai_vehicle(1, 101, 7).unwrap();
    let update = first.records.iter().find(|r| r.id == map).unwrap();
    assert_eq!(
        entries(update)
            .iter()
            .map(|e| e.participant)
            .collect::<Vec<_>>(),
        vec![b.participant]
    );
    assert!(first.deleted.contains(&a.participant));
    let last = world.remove_ai_vehicle(1, 101, 8).unwrap();
    assert!(entries(last.records.iter().find(|r| r.id == map).unwrap()).is_empty());
    assert!(
        world
            .sync_rival_locations(1, 101, &[], site, 1950)
            .unwrap()
            .is_empty()
    );
    assert_eq!(service_refs(&world, scene)[0], Some(map));
    // The other session cannot claim the bound slot with its own map.
    let before = world.objects.snapshot();
    assert_eq!(
        world.sync_rival_locations(2, 202, &[foreign], site, 2000),
        Err(Error::UnknownObject)
    );
    assert_eq!(world.objects.snapshot(), before);
    // A host clock that runs backwards is rejected rather than republished.
    assert_eq!(
        world.sync_rival_locations(1, 101, &[], site, 1000),
        Err(Error::Shape)
    );
}

// Executes: WLD-PEER-001
// Spec: WLD-PEER-001
#[test]
fn executes_wld_peer_001() {
    crate::feature_steps::example(
        include_str!("../../../../../../specs/world/other-players.feature"),
        "WLD-PEER-001",
        &[
            "Given two local connections have separate participants, cars and map service sites",
            "When the second connection tries to update or clear the first driver’s map",
            "Then the server refuses the change and keeps the first map unchanged",
            "Then the second connection can update and clear its own map independently",
        ],
        service_rejects_foreign_binding_and_bad_sites_without_partial_map_mutation,
    );
}
