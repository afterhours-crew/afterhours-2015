// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_world::{
    frame::{Movement, MovementRecord},
    replication::{Update, location_map::Coordinate, vehicle::movement::Sample},
    vehicle_reports::Reports,
};

struct Trip {
    population: Population,
    players: Players,
    content: Content,
    layout: Layout,
    inventory: Inventory,
    participant: u16,
    car: u16,
    selected: Asset,
    distance: f32,
}

impl Trip {
    fn garage() -> Self {
        let (mut population, mut players, content, layout, items, p) = fixture();
        let layout = world_layout(&layout);
        let inventory = inventory(items);
        players.enable_player_manager().unwrap();
        let garage = population
            .spawn(
                &mut players,
                owner(p),
                inventory.clone(),
                &content,
                &layout,
                [0.; 3],
            )
            .unwrap();
        for b in &garage.bindings {
            population
                .acknowledge(&players, owner(p), b.expected())
                .unwrap();
        }
        let car = players.owned_vehicle(3, 0x100000002, p, 1).unwrap();
        let Initial::Vehicle { prefix, .. } = &players.objects().get(car).unwrap().initial else {
            panic!("missing selected garage car")
        };
        let selected = prefix.asset;
        Self {
            population,
            players,
            content,
            layout,
            inventory,
            participant: p,
            car,
            selected,
            distance: 0.,
        }
    }
    fn check_car(&self, sub_id: u32) {
        let p = self.participant;
        assert_eq!(
            self.players.owned_vehicle(3, 0x100000002, p, 1),
            Some(self.car)
        );
        let Initial::Vehicle { prefix, .. } =
            &self.players.objects().get(self.car).unwrap().initial
        else {
            panic!("expected car")
        };
        assert_eq!((prefix.asset, prefix.sub_id), (self.selected, sub_id));
    }
    fn exit(&mut self) {
        let p = self.participant;
        let old = self.car;
        let out = self
            .population
            .spawn_world(
                &mut self.players,
                owner(p),
                &self.inventory,
                &self.content,
                &self.layout,
            )
            .unwrap();
        assert!(out.deleted.contains(&old));
        self.car = out.records[0].id;
        self.players
            .bind_player_vehicle(3, 0x100000002, p, Some(self.car))
            .unwrap();
        self.check_car(WORLD_SUB_ID);
    }
    fn return_to_garage(&mut self) {
        let p = self.participant;
        let out = self
            .population
            .prepare_return(
                &mut self.players,
                owner(p),
                self.inventory.clone(),
                &self.content,
                &self.layout,
            )
            .unwrap();
        assert_eq!(out.bindings.len(), 1);
        let b = out.bindings[0];
        self.population
            .acknowledge(&self.players, owner(p), b.expected())
            .unwrap();
        self.players
            .bind_player_vehicle(3, 0x100000002, p, None)
            .unwrap();
        let deleted = self
            .population
            .finish_return(&mut self.players, owner(p), &self.inventory, &self.layout)
            .unwrap();
        assert_eq!(deleted, self.car);
        self.car = b.vehicle;
        self.check_car(1);
    }
    fn motion(&self) -> vehicle::chassis::Motion {
        self.players
            .vehicle_physics(3, 0x100000002, self.car)
            .unwrap()
            .decode([0.; 3])
            .unwrap()
    }
    fn drive(&mut self) {
        let mut sample = Sample {
            physics: self
                .players
                .vehicle_physics(3, 0x100000002, self.car)
                .unwrap(),
            flag: true,
        };
        let start = self.motion().position;
        sample.physics.identity_words = [(5f64.to_bits() >> 32) as u32, 0, 150];
        sample.physics.controls.value3 = 0;
        sample.physics.velocity = vehicle::SparseVector::from_vector([17., 0., 0.], 5).unwrap();
        sample.physics.position =
            vehicle::Vector::from_position([start[0] + 35., start[1], start[2]], [0.; 3], 7)
                .unwrap();
        let (header, body) = sample.encode().unwrap();
        let movement = Movement {
            header: Some(header.span()),
            records: vec![MovementRecord {
                id: self.car,
                component: 0,
                data: body.span(),
            }],
        };
        let owned = self.players.owned_vehicles(3, 0x100000002);
        let records = Reports::default()
            .receive(&mut self.players, 3, 0x100000002, &movement, &owned, 5000)
            .unwrap();
        assert!(records.iter().any(|r| r.id == self.car));
        self.distance = self.motion().position[0] - start[0];
    }
    fn check_marker(&mut self) {
        let at = self.motion().position;
        let record = self
            .players
            .sync_location_map(
                3,
                0x100000002,
                &BTreeMap::from([(self.participant, self.car)]),
                [0.; 3],
            )
            .unwrap();
        let records = self.players.objects().snapshot();
        let map = records
            .iter()
            .find_map(|r| {
                if let Update::ParticipantLocationMap(m) = &r.update {
                    Some(m)
                } else {
                    None
                }
            })
            .unwrap();
        let entries = &map.groups.as_ref().unwrap()[0].entries;
        assert_eq!(entries.len(), 1);
        assert_eq!(
            (entries[0].participant, entries[0].x, entries[0].z),
            (
                self.participant,
                Coordinate::from_world(at[0]).unwrap(),
                Coordinate::from_world(at[2]).unwrap()
            )
        );
        assert!(record.is_some(), "movement must publish a new marker");
    }
}

// Executes: GAR-EXIT-001
// Spec: GAR-EXIT-001
#[test]
fn executes_gar_exit_001() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/garage/garage-exit.feature"
        )),
        "GAR-EXIT-001",
        Trip::garage,
        |trip, keyword, step| {
            match (keyword, step) {
                ("Given", "the garage has spawned the driver’s selected car") => {
                    trip.check_car(1);
                }
                ("When", "the server handles the garage exit for that driver") => {
                    trip.exit();
                }
                (
                    "Then",
                    "the driver takes control of that same car model on the road and the server accepts its movement",
                ) => {
                    trip.drive();
                    trip.check_car(WORLD_SUB_ID);
                    assert!(trip.distance > 0.);
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: GAR-RET-001
// Spec: GAR-RET-001
#[test]
fn executes_gar_ret_001() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/garage/return-to-garage.feature"
        )),
        "GAR-RET-001",
        Trip::garage,
        |trip, keyword, step| {
            match (keyword, step) {
                ("Given", "the garage has an active car assigned to the driver") => {
                    trip.check_car(1);
                }
                ("When", "the driver takes that car out and the server handles their return") => {
                    trip.exit();
                    trip.drive();
                    trip.return_to_garage();
                }
                ("Then", "the garage has loaded the same selected model for the same driver") => {
                    trip.check_car(1);
                }
                ("When", "the driver leaves and returns again in the same session") => {
                    trip.exit();
                    trip.drive();
                    trip.return_to_garage();
                }
                ("Then", "the second return restores the car to its active garage slot") => {
                    trip.check_car(1);
                    assert!(trip.population.all_loaded(trip.participant));
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: VEH-MOVE-001
// Spec: VEH-MOVE-001
#[test]
fn executes_veh_move_001() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/vehicle/driving-movement.feature"
        )),
        "VEH-MOVE-001",
        Trip::garage,
        |trip, keyword, step| {
            match (keyword, step) {
                ("Given", "the driver has left the garage in their active car") => {
                    trip.exit();
                }
                ("When", "the client reports forward movement for that car") => {
                    trip.drive();
                }
                ("Then", "the server updates the owned car’s position along the road") => {
                    assert!(trip.distance > 30.);
                }
                (
                    "Then",
                    "the speed and direction the server shares for that car match the reported movement",
                ) => {
                    assert!(trip.motion().velocity[0] > 0.);
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: FRM-ACT-001
// Spec: FRM-ACT-001
#[test]
fn executes_frm_act_001() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/freeroam/world-activation.feature"
        )),
        "FRM-ACT-001",
        Trip::garage,
        |trip, keyword, step| {
            match (keyword, step) {
                ("Given", "the driver has left the garage and has a location on the map") => {
                    trip.exit();
                    trip.check_marker();
                }
                ("When", "the client reports the car moving along the road") => {
                    trip.drive();
                }
                (
                    "Then",
                    "the server publishes that participant’s new car coordinates on the map",
                ) => {
                    trip.check_marker();
                }
                (
                    "When",
                    "the driver returns to the garage, drives out again and moves along the road",
                ) => {
                    trip.return_to_garage();
                    trip.players
                        .sync_location_map(3, 0x100000002, &BTreeMap::new(), [0.; 3])
                        .unwrap();
                    trip.exit();
                    trip.check_marker();
                    trip.drive();
                }
                (
                    "Then",
                    "the map publishes the new position of the same participant on the second drive",
                ) => {
                    trip.check_marker();
                }
                _ => return false,
            }
            true
        },
    );
}
