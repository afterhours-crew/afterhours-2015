// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_protocol::world::rpc::Serial;

fn fixture() -> (World, u16, direct_entity::Content) {
    let mut world = World::default();
    let scene_content = sublevel::Content::new(vec![(
        123,
        sublevel::Profile::new(false, &[sublevel::Kind::Noop]).unwrap(),
    )])
    .unwrap();
    world.register_levels(&[7]).unwrap();
    let scene = sublevel::ordinary::creation(
        7,
        123,
        None,
        Serial::new(1).unwrap(),
        &sublevel::ordinary::unpopulated(scene_content.profile(123).unwrap()).unwrap(),
        &scene_content,
    )
    .unwrap();
    let scene = world.spawn_scene(scene, &scene_content).unwrap().id;
    let content = direct_entity::Content::new(vec![
        direct_entity::Catalog::new(
            7,
            4,
            &[
                (1, direct_entity::Composition::RaceSpawner),
                (2, direct_entity::Composition::RaceSpawner),
            ],
        )
        .unwrap(),
    ])
    .unwrap();
    (world, scene, content)
}

fn target(world: &mut World) -> u16 {
    world
        .spawn(
            Initial::WanderGoal(wander::Initial {
                allocation_serial: 0,
                flags: [false; 3],
            }),
            Update::WanderGoal,
        )
        .unwrap()
        .id
}

fn prefix(scene: u16) -> direct_entity::Prefix {
    direct_entity::Prefix {
        parent: None,
        blueprint: scene,
        sub_id: 17,
        asset: direct_entity::Asset {
            bundle: 7,
            index: 1,
        },
    }
}

fn delta(record: &Record, first: Option<u16>, second: Option<u16>) -> Update {
    Update::DirectEntity {
        binding: record.direct_entity_binding().unwrap().clone(),
        fields: direct_entity::References { first, second },
    }
}

#[test]
fn direct_references_merge_independently_and_failed_updates_are_atomic() {
    let (mut world, scene, content) = fixture();
    let a = target(&mut world);
    let b = target(&mut world);
    let created = world
        .spawn_direct_entity(
            prefix(scene),
            direct_entity::References {
                first: Some(a),
                second: Some(b),
            },
            &content,
        )
        .unwrap();
    let before = world.snapshot();
    assert_eq!(
        world.change(created.id, delta(&created, Some(0), Some(777))),
        Err(Error::UnknownObject)
    );
    assert_eq!(world.snapshot(), before);
    assert_eq!(
        world.change(created.id, delta(&created, None, None)),
        Ok(None)
    );
    let change = world
        .change(created.id, delta(&created, Some(0), None))
        .unwrap()
        .unwrap();
    assert_eq!(change.update, delta(&created, Some(0), None));
    assert_eq!(
        world.get(created.id).unwrap().current,
        delta(&created, Some(0), Some(b))
    );
    assert_eq!(
        world.change(created.id, delta(&created, Some(0), None)),
        Ok(None)
    );
    world.remove(a).unwrap();
    assert_eq!(world.remove(b), Err(Error::UnknownObject));
    world
        .change(created.id, delta(&created, None, Some(0)))
        .unwrap()
        .unwrap();
    world.remove(b).unwrap();
    let state = world.get(created.id).unwrap();
    assert_eq!(state.initial, created.initial.unwrap());
    assert_eq!(state.current, delta(&change, Some(0), Some(0)));
    for record in world.snapshot() {
        record.encode().unwrap();
    }
}

#[test]
fn direct_scene_parent_and_child_dependencies_must_retire_in_order() {
    let (mut world, scene, content) = fixture();
    let parent = target(&mut world);
    let mut p = prefix(scene);
    p.parent = Some(direct_entity::Parent {
        reference: Some(parent),
    });
    let child = world
        .spawn_direct_entity(p, direct_entity::References::default(), &content)
        .unwrap();
    let mut p = prefix(scene);
    p.asset.index = 2;
    let dependent = world
        .spawn_direct_entity(
            p,
            direct_entity::References {
                first: Some(child.id),
                second: None,
            },
            &content,
        )
        .unwrap();
    let before = world.snapshot();
    for id in [scene, parent, child.id] {
        assert_eq!(world.remove(id), Err(Error::UnknownObject));
        assert_eq!(world.snapshot(), before);
    }
    world.remove(dependent.id).unwrap();
    world.remove(child.id).unwrap();
    world.remove(parent).unwrap();
    world.remove(scene).unwrap();
    assert!(world.is_empty());
}

#[test]
fn failed_creation_duplicate_endpoint_and_foreign_binding_do_not_mutate() {
    let (mut world, scene, content) = fixture();
    let other_kind = target(&mut world);
    let mut cases = Vec::new();
    let mut p = prefix(777);
    cases.push(p.clone());
    p.blueprint = other_kind;
    cases.push(p);
    let mut p = prefix(scene);
    p.parent = Some(direct_entity::Parent {
        reference: Some(777),
    });
    cases.push(p);
    let before = world.snapshot();
    let next = world.next;
    for p in cases {
        assert_eq!(
            world.spawn_direct_entity(p, direct_entity::References::default(), &content),
            Err(Error::UnknownObject)
        );
        assert_eq!(world.snapshot(), before);
        assert_eq!(world.next, next);
    }
    let wrong_bundle = direct_entity::Content::new(vec![
        direct_entity::Catalog::new(8, 4, &[(1, direct_entity::Composition::RaceSpawner)]).unwrap(),
    ])
    .unwrap();
    let mut p = prefix(scene);
    p.asset.bundle = 8;
    assert_eq!(
        world.spawn_direct_entity(p, direct_entity::References::default(), &wrong_bundle),
        Err(Error::TypeMismatch)
    );
    assert_eq!(
        world.spawn_direct_entity(
            prefix(scene),
            direct_entity::References {
                first: Some(8192),
                second: None
            },
            &content
        ),
        Err(Error::Shape)
    );
    assert_eq!(world.next, next);
    let created = world
        .spawn_direct_entity(
            prefix(scene),
            direct_entity::References::default(),
            &content,
        )
        .unwrap();
    assert_eq!(created.id, next as u16);
    let before = world.snapshot();
    let next = world.next;
    let mut p = prefix(scene);
    p.parent = Some(direct_entity::Parent { reference: Some(0) });
    assert_eq!(
        world.spawn_direct_entity(p, direct_entity::References::default(), &content),
        Err(Error::DuplicateObject)
    );
    let foreign = direct_entity::Content::new(vec![
        direct_entity::Catalog::new(7, 8, &[(1, direct_entity::Composition::RaceSpawner)]).unwrap(),
    ])
    .unwrap();
    let foreign = Record::from_direct_entity(
        created.id,
        prefix(scene),
        direct_entity::References {
            first: Some(other_kind),
            second: None,
        },
        &foreign,
    )
    .unwrap();
    assert_eq!(
        world.change(created.id, foreign.update),
        Err(Error::TypeMismatch)
    );
    assert_eq!(world.snapshot(), before);
    assert_eq!(world.next, next);
}

#[test]
fn worlds_and_monotone_id_bound_are_independent() {
    let (mut a, scene, content) = fixture();
    let (mut b, other_scene, _) = fixture();
    let only_a = target(&mut a);
    assert_eq!(
        b.spawn_direct_entity(
            prefix(other_scene),
            direct_entity::References {
                first: Some(only_a),
                second: None
            },
            &content
        ),
        Err(Error::UnknownObject)
    );
    assert_eq!(b.next, 2);
    let created = a
        .spawn_direct_entity(
            prefix(scene),
            direct_entity::References::default(),
            &content,
        )
        .unwrap();
    assert!(b.get(created.id).is_none());
    b.next = MAX_OBJECTS;
    let last = b
        .spawn_direct_entity(
            prefix(other_scene),
            direct_entity::References::default(),
            &content,
        )
        .unwrap();
    assert_eq!(usize::from(last.id), MAX_OBJECTS);
    let before = b.snapshot();
    let mut p = prefix(other_scene);
    p.asset.index = 2;
    assert_eq!(
        b.spawn_direct_entity(p, direct_entity::References::default(), &content),
        Err(Error::Bound)
    );
    assert_eq!(b.snapshot(), before);
    a.remove(created.id).unwrap();
    assert!(b.get(last.id).is_some());
}

// Spec: WLD-ENT-001
#[test]
fn executes_wld_ent_001() {
    crate::feature_steps::example(
        include_str!("../../../../../../specs/world/replicated-objects.feature"),
        "WLD-ENT-001",
        &[
            "Given replicated objects refer to a scene, parent and child in the same world",
            "When the server tries to remove an object while another live object still depends on it",
            "Then every live world object keeps the same state after the server refuses the removal",
            "Then removing dependants first allows the whole group to retire",
        ],
        direct_scene_parent_and_child_dependencies_must_retire_in_order,
    );
}
