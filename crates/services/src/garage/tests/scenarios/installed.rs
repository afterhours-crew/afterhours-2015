// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

mod observed;
use crate::{equipment, item_content::ItemContent, persistent::key, purchase};
use nfs_storage::tables::{Table, Value};
use nfs_world_core::items::{self, Guid, HandlingChanges};
use std::collections::BTreeMap;
use std::path::PathBuf;

const MX5: &str = "Car_Mazda_MX5_1996";
const VOLVO: &str = "Car_Volvo_242DL_1975";
const GREEN: [u32; 3] = [0, 1f32.to_bits(), 0];

struct Installed {
    content: &'static ItemContent,
    profiles: &'static serde_json::Value,
    directory: PathBuf,
    db_path: PathBuf,
    repo: SqliteRepository,
    session: u64,
    sequence: u32,
}

impl Drop for Installed {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.db_path).unwrap();
    }
}

impl Installed {
    fn new() -> Self {
        let directory = PathBuf::from(
            std::env::var_os("AFTERHOURS_SPEC_CONTENT")
                .expect("set AFTERHOURS_SPEC_CONTENT to the prepared game content directory"),
        );
        static CONTENT: std::sync::OnceLock<(ItemContent, serde_json::Value)> =
            std::sync::OnceLock::new();
        let (content, profiles) = CONTENT.get_or_init(|| {
            let content = ItemContent::load(&directory.join("item-content.json")).unwrap();
            let profiles = serde_json::from_reader(
                std::fs::File::open(directory.join("vehicle-profiles.json")).unwrap(),
            )
            .unwrap();
            (content, profiles)
        });
        static NEXT_DB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let db_path = std::env::temp_dir().join(format!(
            "afterhours-spec-garage-{}-{}-{}",
            std::process::id(),
            NEXT_DB.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&db_path).unwrap();
        let repo = SqliteRepository::open_owned_directory(&db_path).unwrap();
        let initial =
            inventory::load(&repo, who(1), content.inventory().unwrap(), 1, Timestamp(1)).unwrap();
        repo.apply(
            who(1),
            &Batch {
                id: 33,
                expected_generation: initial.generation,
                ops: vec![Balance(1_000_000).store()],
            },
            Timestamp(2),
        )
        .unwrap();
        let session = open_session(&repo, who(1), Timestamp(3)).unwrap();
        Self {
            content,
            profiles,
            directory,
            db_path,
            repo,
            session,
            sequence: 2,
        }
    }

    fn snapshot(&self) -> Snapshot {
        self.repo.snapshot(who(1)).unwrap()
    }
    fn catalog(&self) -> &InventoryCatalog {
        self.content.inventory().unwrap()
    }

    fn equip(&self, car: ItemId, part: ItemId) -> Snapshot {
        let snapshot = self.snapshot();
        let items = inventory::collection(&snapshot, self.catalog().bindings()).unwrap();
        let edit = equipment::prepare(
            who(1),
            snapshot.generation,
            &items,
            car.get(),
            part.get(),
            self.catalog(),
            self.content.purchase_offers().unwrap(),
        )
        .unwrap();
        equipment::commit(&self.repo, who(1), self.catalog(), &edit, Timestamp(45)).unwrap()
    }

    fn set_level(&self, level: u32) -> i32 {
        let thresholds =
            crate::reputation::Thresholds::load(&self.directory.join("reputation-thresholds.json"))
                .unwrap();
        let score = thresholds.score_for_level(level).unwrap();
        let snapshot = self.snapshot();
        self.repo
            .apply(
                who(1),
                &Batch {
                    id: 34,
                    expected_generation: snapshot.generation,
                    ops: vec![Op::SetTable(
                        key("RepValuesTable"),
                        Table {
                            rows: BTreeMap::from([(
                                0,
                                BTreeMap::from([
                                    (key("RepScore"), Value::Int(score)),
                                    (key("RepLevel"), Value::Int(level as i32)),
                                ]),
                            )]),
                        },
                    )],
                },
                Timestamp(20),
            )
            .unwrap();
        score
    }

    fn model(&self, name: &str) -> Guid {
        let profile = self.profiles["vehicles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["blueprint"].as_str().unwrap().rsplit('/').next() == Some(name))
            .unwrap_or_else(|| panic!("missing installed model {name}"));
        let offered = self.content.car_offers().unwrap();
        let guids: Vec<_> = profile["definitions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                u128::from_str_radix(s.as_str().unwrap(), 16)
                    .unwrap()
                    .to_be_bytes()
            })
            .filter(|g| offered.entries().any(|(offer, _)| offer == g))
            .collect();
        assert_eq!(guids.len(), 1, "expected one installed offer for {name}");
        guids[0]
    }

    fn buy_model(&mut self, model: &str) -> ItemId {
        let definition = self.model(model);
        let sequence = self.sequence;
        self.sequence += 1;
        let bought = buy(
            &self.repo,
            who(1),
            self.catalog(),
            self.content.car_offers().unwrap(),
            CommandId {
                session: self.session,
                sequence,
            },
            &PurchaseRequest {
                sequence,
                owner: 0,
                selection: PurchaseSelection::Definitions(vec![definition]),
            },
            Timestamp(sequence.into()),
        )
        .unwrap();
        id(bought
            .items
            .items
            .values()
            .find(|i| i.owner == 0 && i.state == items::OWNED && i.definition == definition)
            .unwrap()
            .id)
    }

    fn buy_part(&mut self, car: ItemId, selection: PurchaseSelection) -> ItemId {
        let sequence = self.sequence;
        self.sequence += 1;
        let result = purchase::buy(
            &self.repo,
            who(1),
            self.catalog(),
            self.content.purchase_offers().unwrap(),
            &PurchaseRequest {
                sequence,
                owner: car.get(),
                selection,
            },
            Timestamp(sequence.into()),
        )
        .unwrap();
        id(result.items.roots[0])
    }

    fn customized_mx5(&mut self) -> ItemId {
        let mx5 = self.buy_model(MX5);
        let model = self.model(MX5);
        let offers = self.content.purchase_offers().unwrap();
        let filter = *offers
            .definitions()
            .find(|g| {
                let part = self.catalog().definition(g).unwrap();
                offers.allows(&model, g)
                    && part.class == DefinitionClass::AirFilterItemData
                    && part.flags.purchasable
                    && part.buy_price > 0
            })
            .expect("a purchasable, compatible aftermarket air filter");
        let filter = self.buy_part(mx5, PurchaseSelection::Definitions(vec![filter]));
        let snapshot = self.snapshot();
        let catalog = self.catalog();
        let items = inventory::collection(&snapshot, catalog.bindings()).unwrap();
        let edit = equipment::prepare(
            who(1),
            snapshot.generation,
            &items,
            mx5.get(),
            filter.get(),
            catalog,
            self.content.purchase_offers().unwrap(),
        )
        .unwrap()
        .with_paint(
            &items,
            catalog,
            self.content.purchase_offers().unwrap(),
            equipment::Paint::new(0, GREEN, [0; 3]).unwrap(),
        )
        .unwrap()
        .with_handling(
            &items,
            catalog,
            HandlingChanges::new([(26, 10), (27, 3), (8, 8)]).unwrap(),
            None,
        )
        .unwrap();
        equipment::commit(&self.repo, who(1), catalog, &edit, Timestamp(10)).unwrap();
        self.assert_customized(mx5);
        mx5
    }

    fn assert_customized(&self, mx5: ItemId) {
        let items = inventory::collection(&self.snapshot(), self.catalog().bindings()).unwrap();
        let car = &items.items[&mx5.get()];
        assert_eq!(car.definition, self.model(MX5));
        assert!(matches!(
            car.derived,
            Derived::RaceVehicle {
                default_paint: GREEN,
                ..
            }
        ));
        let parts: Vec<_> = car.children.iter().map(|id| &items.items[id]).collect();
        assert!(parts.iter().any(|p| p.owner == mx5.get()
            && p.state == items::OWNED
            && self.catalog().definition(&p.definition).unwrap().class
                == DefinitionClass::AirFilterItemData
            && !car.defaults.contains(&p.id)));
        assert!(parts.iter().any(|p| matches!(
            p.derived,
            Derived::PersistantTuning {
                air_pressure_front_setting: 10,
                air_pressure_rear_setting: 3,
                ..
            }
        )));
        assert!(parts.iter().any(|p| matches!(
            p.derived,
            Derived::SteeringTuning {
                steer_rate_setting: 8,
                ..
            }
        )));
    }

    fn stored(&self) -> BTreeSet<ItemId> {
        let snapshot = self.snapshot();
        let slots = snapshot.garage.unwrap().0;
        snapshot
            .items
            .values()
            .filter(|r| {
                r.owner.is_none()
                    && r.state == items::OWNED
                    && self.catalog().definition(&r.definition.0).unwrap().class
                        == DefinitionClass::RaceVehicleItemData
                    && !slots.contains(&Some(r.id))
            })
            .map(|r| r.id)
            .collect()
    }

    fn store(&self, car: ItemId, slot: u8) {
        move_to_warehouse(
            &self.repo,
            who(1),
            self.catalog(),
            car.get(),
            slot,
            Timestamp(11),
        )
        .unwrap();
    }
    fn take(&self, car: ItemId, slot: u8, previous: Option<ItemId>) {
        take_from_warehouse(
            &self.repo,
            who(1),
            self.catalog(),
            car.get(),
            slot,
            previous.map(ItemId::get),
            Timestamp(12),
        )
        .unwrap();
    }
    fn select(&self, car: ItemId) {
        let active = self.snapshot().garage.unwrap().0[0].unwrap();
        select(
            &self.repo,
            who(1),
            self.catalog(),
            car.get(),
            active.get(),
            Timestamp(13),
        )
        .unwrap();
    }
    fn reopen(&mut self) {
        self.repo = SqliteRepository::open_existing_directory(&self.db_path).unwrap();
        inventory::load(&self.repo, who(1), self.catalog(), 1, Timestamp(14)).unwrap();
        self.session = open_session(&self.repo, who(1), Timestamp(15)).unwrap();
        self.sequence = 2;
    }
}

// Executes: GAR-WHS-001
// Spec: GAR-WHS-001
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_whs_001() {
    let mut car = None;
    let mut before = None;
    feature_steps::run(
        WAREHOUSE,
        "GAR-WHS-001",
        Installed::new,
        |w, keyword, step| {
            match (keyword, step) {
                ("Given", "a customized MX-5 occupies a secondary garage slot") => {
                    car = Some(w.customized_mx5());
                    let snapshot = w.snapshot();
                    assert_eq!(snapshot.garage.unwrap().0[1], car);
                    before = Some(snapshot);
                }
                ("When", "the player moves it to the warehouse") => w.store(car.unwrap(), 0),
                ("Then", "its garage slot becomes available for another car") => {
                    assert_eq!(w.snapshot().garage.unwrap().0[1], None);
                }
                ("Then", "the MX-5 remains owned with the same parts, appearance and tuning") => {
                    assert!(w.stored().contains(&car.unwrap()));
                    w.assert_customized(car.unwrap());
                    assert_eq!(w.snapshot().items, before.as_ref().unwrap().items);
                }
                ("Then", "the balance stays the same") => {
                    assert_eq!(
                        Balance::from_snapshot(&w.snapshot()).unwrap(),
                        Balance::from_snapshot(before.as_ref().unwrap()).unwrap()
                    );
                    let replacement = w.buy_model(VOLVO);
                    assert_eq!(w.snapshot().garage.unwrap().0[1], Some(replacement));
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: GAR-WHS-002
// Spec: GAR-WHS-002
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_whs_002() {
    let mut car = None;
    let mut before = None;
    feature_steps::run(
        WAREHOUSE,
        "GAR-WHS-002",
        Installed::new,
        |w, keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "the warehouse holds the customized MX-5 and the garage has a free secondary slot",
                ) => {
                    car = Some(w.customized_mx5());
                    w.store(car.unwrap(), 0);
                    assert!(w.stored().contains(&car.unwrap()));
                    let snapshot = w.snapshot();
                    assert_eq!(snapshot.garage.unwrap().0[3], None);
                    before = Some(snapshot);
                }
                ("When", "the player retrieves the MX-5 into that slot") => {
                    w.take(car.unwrap(), 2, None)
                }
                ("Then", "the same customized car occupies the selected slot") => {
                    assert_eq!(w.snapshot().garage.unwrap().0[3], car);
                    w.assert_customized(car.unwrap());
                    assert_eq!(w.snapshot().items, before.as_ref().unwrap().items);
                }
                ("Then", "it leaves the warehouse without a charge") => {
                    assert!(!w.stored().contains(&car.unwrap()));
                    assert_eq!(
                        Balance::from_snapshot(&w.snapshot()).unwrap(),
                        Balance::from_snapshot(before.as_ref().unwrap()).unwrap()
                    );
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: GAR-WHS-003
// Spec: GAR-WHS-003
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_whs_003() {
    let mut mx5 = None;
    let mut volvo = None;
    let mut before = None;
    feature_steps::run(
        WAREHOUSE,
        "GAR-WHS-003",
        Installed::new,
        |w, keyword, step| {
            match (keyword, step) {
                ("Given", "all five slots are filled and the Volvo occupies a secondary slot") => {
                    mx5 = Some(w.customized_mx5());
                    w.store(mx5.unwrap(), 0);
                    volvo = Some(w.buy_model(VOLVO));
                    for _ in 0..3 {
                        w.buy_model(MX5);
                    }
                    let snapshot = w.snapshot();
                    assert!(snapshot.garage.unwrap().0.iter().all(Option::is_some));
                    assert_eq!(snapshot.garage.unwrap().0[1], volvo);
                    assert!(w.stored().contains(&mx5.unwrap()));
                    before = Some(snapshot);
                }
                ("When", "the player swaps the stored MX-5 for the Volvo") => {
                    w.take(mx5.unwrap(), 0, volvo)
                }
                (
                    "Then",
                    "the MX-5 occupies the Volvo’s slot and the Volvo is in the warehouse",
                ) => {
                    assert_eq!(w.snapshot().garage.unwrap().0[1], mx5);
                    assert!(w.stored().contains(&volvo.unwrap()));
                    assert!(!w.stored().contains(&mx5.unwrap()));
                }
                ("Then", "both cars keep their inventory and the balance stays the same") => {
                    let snapshot = w.snapshot();
                    assert_eq!(snapshot.items, before.as_ref().unwrap().items);
                    assert_eq!(
                        Balance::from_snapshot(&snapshot).unwrap(),
                        Balance::from_snapshot(before.as_ref().unwrap()).unwrap()
                    );
                    w.assert_customized(mx5.unwrap());
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: GAR-OWN-002
// Spec: GAR-OWN-002
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_own_002() {
    let mut mx5 = None;
    let mut before = None;
    feature_steps::run(
        OWNERSHIP,
        "GAR-OWN-002",
        Installed::new,
        |w, keyword, step| {
            match (keyword, step) {
                ("Given", "the garage has restarted with the previously selected car active") => {
                    let mx = w.customized_mx5();
                    mx5 = Some(mx);
                    let volvo = w.buy_model(VOLVO);
                    w.select(volvo);
                    let saved = w.snapshot();
                    w.reopen();
                    let reopened = w.snapshot();
                    assert_eq!(reopened.garage, saved.garage);
                    assert_eq!(reopened.items, saved.items);
                    assert_eq!(reopened.garage.unwrap().0[..2], [Some(volvo), Some(mx)]);
                    before = Some(reopened);
                }
                ("When", "the player selects the customized MX-5 in a secondary slot") => {
                    w.select(mx5.unwrap())
                }
                (
                    "Then",
                    "the MX-5 becomes active with its own green finish, installed air filter and tuning",
                ) => {
                    assert_eq!(w.snapshot().garage.unwrap().0[0], mx5);
                    w.assert_customized(mx5.unwrap());
                }
                (
                    "Then",
                    "the previously active car takes the vacated slot with its own equipment",
                ) => {
                    let snapshot = w.snapshot();
                    let before = before.as_ref().unwrap();
                    assert_eq!(snapshot.garage.unwrap().0[1], before.garage.unwrap().0[0]);
                    assert_eq!(snapshot.items, before.items);
                }
                _ => return false,
            }
            true
        },
    );
}

// Spec: GAR-WHS-004 (partly: reopens both cars in SQLite and retrieves the customized MX-5; the warehouse list and rendering of a saved wrap require the game)
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn two_stored_models_keep_their_parts_finish_and_tuning_across_reopen() {
    let mut w = Installed::new();
    let mx5 = w.customized_mx5();
    let volvo = w.buy_model(VOLVO);
    w.store(mx5, 0);
    w.store(volvo, 1);
    let before = w.snapshot();
    w.reopen();
    assert_eq!(w.stored(), [mx5, volvo].into());
    w.take(mx5, 0, None);
    w.select(mx5);
    assert_eq!(w.stored(), [volvo].into());
    assert_eq!(w.snapshot().garage.unwrap().0[0], Some(mx5));
    assert_eq!(w.snapshot().items, before.items);
    w.assert_customized(mx5);
}

// Spec: GAR-EQP-008 (partly: buys compatible hood and front-light definitions, fits them and reopens the car. Outdoor meshes and garage return require the game)
// Spec: GAR-EQP-009 (partly: buys compatible canards and rear calipers, fits them and checks both after reopening. Their visible placement through the wheels requires the game)
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn hood_lights_canards_and_rear_calipers_stay_fitted_to_the_installed_car() {
    let mut w = Installed::new();
    w.set_level(70);
    let initial = w.snapshot();
    let car = initial.garage.unwrap().0[0].unwrap();
    let model = initial.items[&car].definition.0;
    let mut fitted = Vec::new();
    for (class, location) in [
        (DefinitionClass::HoodItemData, None),
        (DefinitionClass::LightsItemData, Some(0)),
        (DefinitionClass::CanardItemData, Some(0)),
        (DefinitionClass::CalipersItemData, Some(1)),
    ] {
        let items = inventory::collection(&w.snapshot(), w.catalog().bindings()).unwrap();
        let offers = w.content.purchase_offers().unwrap();
        let definition = *offers
            .definitions()
            .find(|g| {
                let d = w.catalog().definition(g).unwrap();
                d.class == class
                    && d.flags.purchasable
                    && d.buy_price > 0
                    && offers.allows(&model, g)
                    && offers.location(g) == location
                    && offers.fits(&items, car.get(), g, w.catalog()).unwrap()
            })
            .unwrap_or_else(|| panic!("no compatible {class:?} offer for slot {location:?}"));
        let part = w.buy_part(car, PurchaseSelection::Definitions(vec![definition]));
        w.equip(car, part);
        fitted.push((part, definition));
    }
    w.reopen();
    let saved = w.snapshot();
    assert_eq!(saved.garage.unwrap().0[0], Some(car));
    for (part, definition) in fitted {
        let item = &saved.items[&part];
        assert_eq!(
            (item.owner, item.state, item.definition.0),
            (Some(car), items::OWNED, definition)
        );
        assert!(saved.items[&car].sub_items.contains(&part));
    }
}

// Spec: GAR-TUN-003 (partly: saves/reopens distinct front and rear camber selections and retains the height. Physical wheel angles in free roam require the game)
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn saved_stance_keeps_height_when_front_and_rear_camber_are_reversed() {
    let mut w = Installed::new();
    let car = w.snapshot().garage.unwrap().0[0].unwrap();
    for (changes, front, rear) in [
        (vec![(10, 0), (15, 10), (16, 5)], 10, 5),
        (vec![(15, 5), (16, 10)], 5, 10),
    ] {
        let saved = w.snapshot();
        let items = inventory::collection(&saved, w.catalog().bindings()).unwrap();
        let edit =
            equipment::prepare_vehicle(who(1), saved.generation, &items, car.get(), w.catalog())
                .unwrap()
                .with_handling(
                    &items,
                    w.catalog(),
                    HandlingChanges::new(changes).unwrap(),
                    None,
                )
                .unwrap();
        equipment::commit(&w.repo, who(1), w.catalog(), &edit, Timestamp(45)).unwrap();
        w.reopen();
        let items = inventory::collection(&w.snapshot(), w.catalog().bindings()).unwrap();
        let stance = items.items[&car.get()]
            .children
            .iter()
            .find_map(|id| {
                if let Derived::ControlArmTuning {
                    ride_height_height_setting,
                    camber_front_setting,
                    camber_rear_setting,
                    ..
                } = items.items[id].derived
                {
                    Some((
                        ride_height_height_setting,
                        camber_front_setting,
                        camber_rear_setting,
                    ))
                } else {
                    None
                }
            })
            .expect("active car's installed control arms");
        assert_eq!(stance, (0, front, rear));
    }
}

// Spec: GAR-KIT-001 (partly: buys the installed Mustang kit and validates every child and the single debit; cancellation at the confirmation screen requires the game)
// Spec: GAR-KIT-002 (partly: checks selected wheels and accepted plate text after equipping the kit and reopening storage; the mounted kit's visible mesh requires the game)
// Spec: GAR-KIT-003 (partly: checks stock restoration and refitting the owned kit without charge; the covered hood menu requires the game)
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn mustang_kit_charges_for_the_complete_tree_and_refits_after_stock_restoration() {
    let mut w = Installed::new();
    w.set_level(70);
    let initial = w.snapshot();
    let car = initial.garage.unwrap().0[0].unwrap();
    let model = initial.items[&car].definition.0;
    let offers = w.content.purchase_offers().unwrap();
    let kits: Vec<_> = offers
        .body_kits()
        .keys()
        .filter(|g| offers.allows(&model, g))
        .copied()
        .collect();
    let [kit] = kits.as_slice() else {
        panic!("expected the Mustang Race Kit for the starter car")
    };
    let kit = *kit;
    let expected_children = w.catalog().definition(&kit).unwrap().sub_items.clone();
    let price = w.catalog().definition(&kit).unwrap().buy_price;
    let items = inventory::collection(&initial, w.catalog().bindings()).unwrap();
    let wheels: Vec<_> = initial.items[&car]
        .sub_items
        .iter()
        .filter(|id| {
            w.catalog()
                .definition(&initial.items[id].definition.0)
                .unwrap()
                .class
                == DefinitionClass::RimsItemData
        })
        .copied()
        .collect();
    assert_eq!(wheels.len(), 2);
    let plate =
        equipment::prepare_vehicle(who(1), initial.generation, &items, car.get(), w.catalog())
            .unwrap()
            .with_license_plate(equipment::LicensePlate::new(b"KIT"))
            .unwrap();
    let accepted = equipment::commit(&w.repo, who(1), w.catalog(), &plate, Timestamp(40)).unwrap();
    let accepted_items = inventory::collection(&accepted, w.catalog().bindings()).unwrap();
    let Derived::RaceVehicle {
        default_license_plate_text: saved_plate,
        ..
    } = accepted_items.items[&car.get()].derived
    else {
        panic!()
    };
    assert_eq!(&saved_plate[..4], b"KIT\0");
    let kit = w.buy_part(car, PurchaseSelection::Definitions(vec![kit]));
    let bought = w.snapshot();
    assert_eq!(
        Balance::from_snapshot(&initial).unwrap().0 - Balance::from_snapshot(&bought).unwrap().0,
        price
    );
    let bundle = &bought.items[&kit];
    assert_eq!(bundle.owner, Some(car));
    let children: Vec<_> = bundle
        .sub_items
        .iter()
        .map(|id| {
            let child = &bought.items[id];
            assert_eq!((child.owner, child.state), (Some(kit), items::OWNED));
            child.definition.0
        })
        .collect();
    assert_eq!(children, expected_children);
    w.equip(car, kit);
    w.reopen();
    let fitted = w.snapshot();
    assert!(fitted.items[&car].sub_items.contains(&kit));
    for wheel in wheels {
        assert!(fitted.items[&car].sub_items.contains(&wheel));
        assert_eq!(fitted.items[&wheel], initial.items[&wheel]);
    }
    let items = inventory::collection(&fitted, w.catalog().bindings()).unwrap();
    assert!(
        matches!(items.items[&car.get()].derived, Derived::RaceVehicle { default_license_plate_text, .. } if default_license_plate_text == saved_plate)
    );
    let reset =
        equipment::prepare_vehicle(who(1), fitted.generation, &items, car.get(), w.catalog())
            .unwrap()
            .with_stock_visual(&items, w.catalog(), true)
            .unwrap();
    let reset = equipment::commit(&w.repo, who(1), w.catalog(), &reset, Timestamp(50)).unwrap();
    assert!(!reset.items[&car].sub_items.contains(&kit));
    assert_eq!(reset.items[&kit], *bundle);
    let refitted = w.equip(car, kit);
    assert!(refitted.items[&car].sub_items.contains(&kit));
    assert_eq!(
        Balance::from_snapshot(&refitted).unwrap(),
        Balance::from_snapshot(&bought).unwrap()
    );
}

// Spec: GAR-PRT-009 (partly: buys and fits a real nitrous kit independently of the air filter, checks the price and reopens the saved car; the equipped label requires the game)
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn nitrous_purchase_charges_its_own_price_and_remains_fitted_after_reopen() {
    let mut w = Installed::new();
    w.set_level(70);
    let car = w.customized_mx5();
    let before = w.snapshot();
    let has_nitrous = |id: &ItemId| {
        w.catalog()
            .definition(&before.items[id].definition.0)
            .unwrap()
            .class
            == DefinitionClass::NosTuningItemData
    };
    assert!(!before.items[&car].sub_items.iter().any(has_nitrous));
    let offers = w.content.purchase_offers().unwrap();
    let definition = *offers
        .definitions()
        .find(|g| {
            let d = w.catalog().definition(g).unwrap();
            d.class == DefinitionClass::NosTuningItemData
                && d.flags.purchasable
                && offers.allows(&before.items[&car].definition.0, g)
        })
        .unwrap();
    let price = w.catalog().definition(&definition).unwrap().buy_price;
    let part = w.buy_part(car, PurchaseSelection::Definitions(vec![definition]));
    assert!(!w.snapshot().items[&car].sub_items.contains(&part));
    w.equip(car, part);
    w.select(car);
    w.reopen();
    assert_eq!(w.snapshot().garage.unwrap().0[0], Some(car));
    assert!(w.snapshot().items[&car].sub_items.contains(&part));
    assert_eq!(
        Balance::from_snapshot(&before).unwrap().0
            - Balance::from_snapshot(&w.snapshot()).unwrap().0,
        price
    );
    w.assert_customized(car);
}

// Executes: SAV-ACC-002
// Spec: SAV-ACC-002
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_sav_acc_002() {
    let mut second = None;
    feature_steps::run(
        include_str!("../../../../../../specs/saves/local-account.feature"),
        "SAV-ACC-002",
        Installed::new,
        |w, keyword, step| {
            match (keyword, step) {
                ("Given", "two local drivers have separate saves in one state directory") => {
                    let snapshot =
                        inventory::load(&w.repo, who(2), w.catalog(), 1, Timestamp(30)).unwrap();
                    assert!(snapshot.garage.unwrap().0[0].is_some());
                    assert!(w.snapshot().garage.unwrap().0[0].is_some());
                    second = Some(snapshot);
                }
                ("When", "the first driver buys and equips an upgrade") => {
                    w.customized_mx5();
                }
                ("Then", "the second driver's saved account is unchanged") => {
                    let restarted = SqliteRepository::open_existing_directory(&w.db_path).unwrap();
                    assert_eq!(&restarted.open(who(2)).unwrap(), second.as_ref().unwrap());
                }
                _ => return false,
            }
            true
        },
    );
}

// Spec: SAV-RST-002 (partly: buys and fits an installed upgrade and reopens the garage database, the game client is needed to reopen its garage screen)
// Spec: GAR-TUN-001 (partly: checks independent front and rear pressures and steering after reopening the active car, the garage controls and free-roam drive require the game)
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn purchased_upgrade_cash_and_handling_reload_with_the_active_car() {
    let mut w = Installed::new();
    let mx5 = w.customized_mx5();
    w.select(mx5);
    let before = w.snapshot();
    w.reopen();
    let after = w.snapshot();
    assert_eq!(after.garage.unwrap().0[0], Some(mx5));
    assert_eq!(after.items, before.items);
    assert_eq!(
        Balance::from_snapshot(&after).unwrap(),
        Balance::from_snapshot(&before).unwrap()
    );
    w.assert_customized(mx5);
}

// Executes: GAR-PRT-003
// Spec: GAR-PRT-003
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_prt_003() {
    const PARTS: &str = include_str!("../../../../../../specs/garage/buying-parts.feature");
    let mut car = None;
    let mut offer = None;
    let mut starting_cash = 0;
    feature_steps::run(PARTS, "GAR-PRT-003", Installed::new, |w, keyword, step| {
        if let Some((part, level)) = step
            .strip_prefix("the car has an unpurchased ")
            .and_then(|s| s.split_once(" offer unlocked at REP level "))
        {
            assert_eq!(keyword, "Given");
            let class = match part {
                "tire" => DefinitionClass::TireCompositionItemData,
                "air filter" => DefinitionClass::AirFilterItemData,
                _ => return false,
            };
            let mx5 = w.buy_model(MX5);
            car = Some(mx5);
            let level: u32 = level.parse().unwrap();
            let score = w.set_level(level);
            let offers = w.content.purchase_offers().unwrap();
            let unlocks = offers.item_unlocks().unwrap();
            let snapshot = unlocks
                .ensure(&w.repo, who(1), w.catalog(), w.snapshot(), Timestamp(21))
                .unwrap();
            let model = w.model(MX5);
            offer = Some(
                snapshot
                    .items
                    .values()
                    .find(|r| {
                        r.state == items::PURCHASABLE
                            && r.owner.is_none()
                            && unlocks.requirements().get(&r.definition.0) == Some(&score)
                            && w.catalog().definition(&r.definition.0).unwrap().class == class
                            && offers.allows(&model, &r.definition.0)
                    })
                    .expect("matching installed unlock offer")
                    .clone(),
            );
            starting_cash = Balance::from_snapshot(&snapshot).unwrap().0;
        } else if let Some(price) = step
            .strip_prefix("the player buys the part at its listed price of ")
            .and_then(|s| s.strip_suffix(" dollars"))
        {
            assert_eq!(keyword, "When");
            let offer = offer.as_ref().unwrap();
            assert_eq!(offer.buy_price, price.parse::<u32>().unwrap());
            assert_eq!(
                w.buy_part(car.unwrap(), PurchaseSelection::Items(vec![offer.id.get()])),
                offer.id
            );
        } else if (keyword, step) == ("Then", "the purchased part belongs to that car") {
            let offer = offer.as_ref().unwrap();
            let purchased = &w.snapshot().items[&offer.id];
            assert_eq!(
                (purchased.definition, purchased.owner, purchased.state),
                (offer.definition, car, items::OWNED)
            );
        } else if let Some(price) = step
            .strip_prefix("the balance falls by exactly ")
            .and_then(|s| s.strip_suffix(" dollars"))
        {
            assert_eq!(keyword, "Then");
            assert_eq!(
                Balance::from_snapshot(&w.snapshot()).unwrap().0,
                starting_cash - price.parse::<u32>().unwrap()
            );
        } else {
            return false;
        }
        true
    });
}
