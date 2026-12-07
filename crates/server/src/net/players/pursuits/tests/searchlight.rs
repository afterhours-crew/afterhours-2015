// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::traffic_content::population::tests::{cop_fixture, fill};
use nfs_world::replication::{Initial, Record, Update, vehicle};

fn charger_components() -> Vec<vehicle::Kind> {
    use vehicle::Kind::*;
    // The Chargers' wheels use selectors 3–6, siren 9 and searchlight 10.
    vec![
        Root {
            property_owner: true,
        },
        Chassis,
        Part { variants: 1 },
        Bool,
        Rpc,
        Wheel,
        Wheel,
        Wheel,
        Wheel,
        Index,
        Rpc,
        Siren,
        SearchLight,
        FourBit,
        GuidFloat,
    ]
}

fn controlled_cars(kinds: Vec<vehicle::Kind>) -> (PlayerListener, [u16; 2]) {
    let connection = HOST_SELECTOR as u8;
    let (mut traffic, mut world, mut content) = cop_fixture(connection);
    content.vehicles.values_mut().next().unwrap().profile = vehicle::Profile::new(kinds).unwrap();
    let cars = fill(&mut traffic, &mut world, &content, connection, 100, 2);
    let mut listener = PlayerListener::new(100);
    listener.players = world;
    listener.traffic_population = Some(traffic);
    (listener, [cars[0].vehicle, cars[1].vehicle])
}

fn send(listener: &mut PlayerListener, sequence: u8, car: u16, selector: u16, method: u32) -> bool {
    let rpc = client(&[car], selector, method, 7);
    let packet = nfs_world::frame::Builder::new()
        .messages(
            None,
            vec![nfs_world::frame::Group {
                channel: 0,
                sequence: Some(sequence),
                messages: vec![nfs_world::frame::Message::Opaque {
                    index: 47,
                    body: rpc.span(),
                }],
            }],
        )
        .build()
        .unwrap();
    listener.frame(Queued {
        advertised: None,
        frame: sequence.into(),
        data: packet.span(),
    })
}

fn light(listener: &PlayerListener, car: u16) -> bool {
    let object = listener.players.objects().get(car).unwrap();
    let Initial::Vehicle { creation, .. } = &object.initial else {
        panic!("car")
    };
    let slot = creation
        .fields
        .iter()
        .position(|f| matches!(f, vehicle::Initial::SearchLight { .. }))
        .unwrap();
    let Update::Vehicle { fields, .. } = &object.current else {
        panic!("car")
    };
    let Some(vehicle::Update::SearchLight(Some(on))) = fields[slot] else {
        panic!("searchlight state")
    };
    on
}

fn published(listener: &mut PlayerListener) -> Vec<(u16, vehicle::Update)> {
    let mut changes = Vec::new();
    while let Some(section) = listener.outbound.sections.pop_front() {
        for record in section.records {
            if record.initial.is_some() {
                continue;
            }
            let Update::Vehicle { binding, .. } = &record.update else {
                continue;
            };
            let encoded = record.encode().unwrap();
            let read = Record::decode_context(
                encoded.span(),
                Some(nfs_world::replication::Kind::Entity),
                None,
                None,
                None,
                Some(binding),
            )
            .unwrap();
            assert_eq!(read.bits, encoded.len());
            let Update::Vehicle { fields, .. } = read.record.update else {
                panic!("vehicle update")
            };
            changes.extend(fields.into_iter().flatten().map(|field| (record.id, field)));
        }
    }
    changes
}

// Executes: PUR-CAR-LIGHT-001
// Spec: PUR-CAR-LIGHT-001
#[test]
fn executes_pur_car_light_001() {
    crate::feature_steps::example(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/police/police-car-searchlights.feature"
        )),
        "PUR-CAR-LIGHT-001",
        &[
            "Given two police cars have searchlights and their lights are off",
            "When one police car switches its searchlight on",
            "Then the server shows that light on and leaves the other car's light off",
            "When the same car switches its searchlight off",
            "Then the server shows both lights off",
        ],
        || {
            let (mut listener, cars) = controlled_cars(charger_components());
            assert_eq!(cars.map(|c| light(&listener, c)), [false; 2]);
            for (method, on) in [(0, true), (1, false)] {
                assert!(send(&mut listener, method as u8, cars[0], 10, method));
                assert_eq!(
                    published(&mut listener),
                    [(cars[0], vehicle::Update::SearchLight(Some(on)))]
                );
                assert_eq!(cars.map(|c| light(&listener, c)), [on, false]);
                assert_eq!(listener.unsupported_rpcs, 0);
            }
        },
    );
}

// Spec: PUR-CAR-LIGHT-001 (partly: checks duplicate commands, separate components and loss of car control)
#[test]
fn searchlight_commands_follow_the_component_and_current_controller() {
    let (mut listener, [car, other]) = controlled_cars(charger_components());
    assert!(send(&mut listener, 0, car, 10, 0));
    assert_eq!(
        published(&mut listener),
        [(car, vehicle::Update::SearchLight(Some(true)))]
    );
    assert!(send(&mut listener, 1, car, 10, 0));
    assert!(published(&mut listener).is_empty());
    assert!(send(&mut listener, 2, car, 9, 1));
    assert!(
        published(&mut listener)
            .iter()
            .all(|(_, field)| !matches!(field, vehicle::Update::SearchLight(_)))
    );
    assert!(light(&listener, car));
    assert!(send(&mut listener, 3, car, 3, 0));
    assert_eq!(
        published(&mut listener),
        [(car, vehicle::Update::Wheel(Some(true)))]
    );
    assert!(light(&listener, car) && !light(&listener, other));
    crate::traffic_content::population::tests::set_owner(
        listener.traffic_population.as_mut().unwrap(),
        HOST_SELECTOR as u8,
        999,
    );
    assert!(!send(&mut listener, 4, car, 10, 1));
    assert!(published(&mut listener).is_empty());
    assert!(light(&listener, car) && !light(&listener, other));
}

// Spec: PUR-CAR-LIGHT-001 (partly: a car with its light at a different selector still changes only its own light, and a removed car cannot change it)
#[test]
fn a_searchlight_uses_its_equipped_component_and_leaves_with_the_car() {
    let mut kinds = charger_components();
    kinds.swap(5, 12);
    let (mut listener, [car, other]) = controlled_cars(kinds);
    // This car has a wheel at selector 10 and its searchlight at selector 3.
    assert!(send(&mut listener, 0, car, 10, 0));
    assert_eq!(
        published(&mut listener),
        [(car, vehicle::Update::Wheel(Some(true)))]
    );
    assert!(!light(&listener, car));
    assert!(send(&mut listener, 1, car, 3, 0));
    assert_eq!(
        published(&mut listener),
        [(car, vehicle::Update::SearchLight(Some(true)))]
    );
    let key = listener.delegated_ai(&listener.players)[&car];
    listener
        .players
        .remove_ai_vehicle(HOST_SELECTOR as u8, 100, key)
        .unwrap();
    assert!(listener.players.objects().get(car).is_none());
    send(&mut listener, 2, car, 3, 1);
    assert!(published(&mut listener).is_empty());
    assert!(!light(&listener, other));
}
