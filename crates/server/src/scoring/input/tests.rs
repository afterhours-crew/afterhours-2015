// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use nfs_world::items::{Definition, DefinitionClass, DefinitionFlags, Item, OwnershipLevel};
use nfs_world::replication::vehicle::chassis::Controls;

#[test]
fn shared_chassis_inputs_preserve_the_live_recipe_and_absent_measurements() {
    let motion = Motion {
        identity: 17,
        revision: 31,
        position: [1., 2., 3.],
        quaternion: [0., 0., 0., 1.],
        velocity: [4., 5., 6.],
        angular_velocity: [0., 1., 0.],
    };
    let mut controls = Controls::new(3).unwrap();
    controls.axes = [-0.5, 1., 0.25];
    controls.flags[0] = true;
    controls.counters[0] = 2; // Physical state 2 is not airborne.
    controls.wheels = [[2., 0.]; 4];
    let physics = motion.encode([0.; 3], &controls).unwrap();
    let decoded = physics.decode([0.; 3]).unwrap();
    let mut before = Vehicle::from_physics(9, &physics).unwrap();
    before.burnout = burnout::Controls::from_wire(&physics.controls, None).unwrap();
    let after = vehicle(9, &decoded, Some(&physics.controls), None).unwrap();
    assert_eq!(before, after);
    assert_eq!(after.airborne, Some(false));
    assert_eq!(after.state_3c230e35, Some(true));
    assert!(after.driver.is_some() && after.burnout.is_some());
    let absent = vehicle(9, &decoded, None, None).unwrap();
    assert!(absent.driver.is_none() && absent.burnout.is_none() && absent.nos.is_none());
    assert!(absent.airborne.is_none() && absent.state_3c230e35.is_none());
    let mut no_wheels = physics.controls.clone();
    no_wheels.wheel_pairs = None;
    assert!(
        vehicle(9, &decoded, Some(&no_wheels), None)
            .unwrap()
            .burnout
            .is_none()
    );
    no_wheels.retain_wheels(Some(&physics.controls));
    assert_eq!(vehicle(9, &decoded, Some(&no_wheels), None).unwrap(), after);
}

fn derived(hp: u32, speed: u32, sixty: f32) -> Derived {
    Derived::RaceVehicle {
        default_paint: [0; 3],
        material: [0; 3],
        window_tint: 0,
        default_license_plate_text: [0; 8],
        max_hp: hp,
        max_torque: 0,
        zero_to_sixty: sixty.to_bits(),
        zero_to_one_hundred: 0,
        top_speed_mph: speed,
        quarter_mile_mph: 0,
        quarter_mile_time: 0,
        vehicle_item_flags: 0,
    }
}

#[test]
fn owned_stats_bind_to_the_owned_definition_without_inventing_missing_defaults() {
    let definition = |stock| Definition {
        class: DefinitionClass::RaceVehicleItemData,
        buy_price: 0,
        sell_price: 0,
        quantity: 1,
        ownership_level: OwnershipLevel::Owned,
        flags: DefinitionFlags::default(),
        sub_items: vec![],
        additional_items: vec![],
        default_derived: stock,
    };
    let catalog = InventoryCatalog::new(
        [
            ([1; 16], definition(Some(derived(205, 155, 4.75)))),
            ([2; 16], definition(Some(derived(100, 100, 8.)))),
            ([3; 16], definition(None)),
        ],
        vec![],
    )
    .unwrap();
    let mut items = Collection::default();
    items.items.insert(
        5,
        Item {
            id: 5,
            definition: [1; 16],
            owner: 0,
            defaults: vec![],
            children: vec![],
            state: 2,
            buy_price: 0,
            sell_price: 0,
            derived: derived(340, 180, 4.125),
        },
    );
    assert_eq!(
        owned_stats(&items, &catalog, 5),
        Some(Stats {
            max_hp: 340,
            stock_max_hp: 205,
            top_speed_mph: 180,
            stock_top_speed_mph: 155,
            zero_to_sixty: 4.125,
            stock_zero_to_sixty: 4.75
        })
    );
    assert!(owned_stats(&items, &catalog, 6).is_none());
    items.items.get_mut(&5).unwrap().definition = [2; 16];
    assert_eq!(owned_stats(&items, &catalog, 5).unwrap().stock_max_hp, 100);
    items.items.get_mut(&5).unwrap().definition = [3; 16];
    assert!(owned_stats(&items, &catalog, 5).is_none());
    items.items.get_mut(&5).unwrap().definition = [1; 16];
    items.items.get_mut(&5).unwrap().derived = derived(1501, 180, 4.125);
    assert!(owned_stats(&items, &catalog, 5).is_none());
    items.items.get_mut(&5).unwrap().derived = derived(340, 180, f32::NAN);
    assert!(owned_stats(&items, &catalog, 5).is_none());
}
