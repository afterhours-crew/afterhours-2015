// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The object map's copy-on-write clone and scene index (lane-perf,
//! 2026-12-07): a clone shares every object until one side writes it, and
//! `World::scene` answers as the walk over every object did.
use super::*;
use nfs_protocol::world::rpc::Serial;

fn scene_content(keys: &[u32]) -> sublevel::Content {
    sublevel::Content::new(
        keys.iter()
            .map(|&key| {
                (
                    key,
                    sublevel::Profile::new(false, &[sublevel::Kind::Noop]).unwrap(),
                )
            })
            .collect(),
    )
    .unwrap()
}

fn spawn_scene(world: &mut World, level: u16, key: u32) -> u16 {
    let content = scene_content(&[key]);
    let creation = sublevel::ordinary::creation(
        level,
        key,
        None,
        Serial::new(1).unwrap(),
        &sublevel::ordinary::unpopulated(content.profile(key).unwrap()).unwrap(),
        &content,
    )
    .unwrap();
    world.spawn_scene(creation, &content).unwrap().id
}

fn goal(world: &mut World) -> u16 {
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

/// The scene lookup as it was: one scene with the key among all objects.
fn walked_scene(world: &World, content_key: u32) -> Option<u16> {
    let mut found = world
        .iter()
        .filter_map(|(id, object)| match &object.initial {
            Initial::SubLevel { prefix, .. } if prefix.content_key == content_key => Some(id),
            _ => None,
        });
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

#[test]
fn a_clone_shares_every_object_until_written() {
    let mut world = World::default();
    world.register_levels(&[7, 8]).unwrap();
    let scene = spawn_scene(&mut world, 7, 123);
    let goals: Vec<u16> = (0..40).map(|_| goal(&mut world)).collect();
    let copy = world.clone();
    // Shared: the clone reads the very same objects (a deep copy did not).
    for id in std::iter::once(scene).chain(goals.iter().copied()) {
        assert!(std::ptr::eq(world.get(id).unwrap(), copy.get(id).unwrap()));
    }
    // A write copies the map's entries, not the objects it does not touch.
    let removed = world.remove(goals[3]).unwrap();
    assert_eq!(&removed, copy.get(goals[3]).unwrap());
    assert!(world.get(goals[3]).is_none());
    assert!(std::ptr::eq(
        world.get(goals[4]).unwrap(),
        copy.get(goals[4]).unwrap()
    ));
    assert_eq!(copy.len(), world.len() + 1);
    assert_eq!(format!("{:?}", copy.objects), {
        let plain: BTreeMap<u16, Object> = copy.iter().map(|(id, o)| (id, o.clone())).collect();
        format!("{plain:?}")
    });
}

#[test]
fn the_scene_index_answers_as_the_walk_over_every_object() {
    let mut world = World::default();
    world.register_levels(&[7, 8, 9]).unwrap();
    let a = spawn_scene(&mut world, 7, 123);
    goal(&mut world);
    let b = spawn_scene(&mut world, 8, 456);
    for key in [123, 456, 789] {
        assert_eq!(world.scene(key), walked_scene(&world, key));
    }
    assert_eq!(world.scene(123), Some(a));
    assert_eq!(world.scene(456), Some(b));
    // Two scenes with one key: none, as the walk answered.
    let c = spawn_scene(&mut world, 9, 123);
    assert_eq!(world.scene(123), None);
    assert_eq!(walked_scene(&world, 123), None);
    let copy = world.clone();
    world.remove(c).unwrap();
    assert_eq!(world.scene(123), Some(a));
    assert_eq!(world.scene(123), walked_scene(&world, 123));
    // The clone keeps its own index.
    assert_eq!(copy.scene(123), None);
    world.remove(a).unwrap();
    assert_eq!(world.scene(123), None);
    assert_eq!(world.scene(456), Some(b));
    for key in [123, 456, 789] {
        assert_eq!(world.scene(key), walked_scene(&world, key));
        assert_eq!(copy.scene(key), walked_scene(&copy, key));
    }
}
