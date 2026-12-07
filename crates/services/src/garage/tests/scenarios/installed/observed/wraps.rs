// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use DefinitionClass::*;
use nfs_storage::records::{Repository as Records, SqliteRecords, UnixMicros};

const FIRST: &str = "LiveryRecipe_0X2";
const SECOND: &str = "LiveryRecipe_0X3";
const BASE: &[u8] = &[0, 0x10, 0xC0, 0xFF];
const STRIPED: &[u8] = &[0, 0xAA, 0x11, 0xBB, 0x42, 0xFF];
const MOVED: &[u8] = &[0, 0xAA, 0x22, 0xBB, 0x42, 0xFF];
const YELLOW: [u32; 3] = [1f32.to_bits(), 1f32.to_bits(), 0];

fn store_recipe(w: &Installed, key: &str, bytes: &[u8], time: u64) {
    SqliteRecords(w.repo.clone())
        .put(
            who(1),
            key,
            "application/octet-stream",
            bytes,
            UnixMicros(time),
        )
        .unwrap();
}
fn recipe(w: &Installed, key: &str) -> nfs_storage::records::Record {
    SqliteRecords(w.repo.clone())
        .get(who(1), key)
        .unwrap()
        .expect("library recipe")
}
fn library_item(w: &Installed) -> ItemId {
    w.snapshot()
        .items
        .values()
        .find(|r| {
            r.owner.is_none()
                && r.state == items::OWNED
                && w.catalog().definition(&r.definition.0).unwrap().class
                    == LiveryCustomizationItemData
        })
        .unwrap()
        .id
}
fn wrap_edit(
    w: &Installed,
    edit: equipment::Edit,
    c: &Collection,
    recipe: u32,
    color: [u32; 3],
) -> equipment::Edit {
    let item = library_item(w).get();
    let offers = w.content.purchase_offers().unwrap();
    edit.with_livery(c, w.catalog(), item, recipe, u32::MAX)
        .unwrap()
        .with_paint(
            c,
            w.catalog(),
            offers,
            equipment::Paint::new(0, color, [0; 3]).unwrap(),
        )
        .unwrap()
        .with_part(c, item, w.catalog(), offers)
        .unwrap()
}
fn apply_wrap(w: &Installed, recipe: u32, color: [u32; 3]) {
    w.edit(w.active(), |e, c| wrap_edit(w, e, c, recipe, color));
}
fn assert_wrap(w: &Installed, recipe: u32, color: [u32; 3]) {
    let c = w.items();
    let car = &c.items[&w.active().get()];
    let wrap = library_item(w).get();
    assert!(car.children.contains(&wrap));
    assert!(
        matches!(car.derived, Derived::RaceVehicle { default_paint, .. } if default_paint == color)
    );
    assert!(
        matches!(c.items[&wrap].derived, Derived::LiveryCustomization { byte_vault_data_id, .. } if byte_vault_data_id == recipe)
    );
}

// Executes: GAR-LIV-001
// Spec: GAR-LIV-001
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_liv_001() {
    feature_steps::run(WRAPS, "GAR-LIV-001", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "the player has saved two different wrap designs under different names") => {
                store_recipe(w, FIRST, BASE, 1);
                store_recipe(w, SECOND, STRIPED, 2);
            }
            ("When", "the player reopens the saved garage") => {
                w.reopen();
            }
            ("Then", "opening each name returns the exact design saved under it") => {
                assert_eq!(recipe(w, FIRST).bytes, BASE);
                assert_eq!(recipe(w, SECOND).bytes, STRIPED);
            }
            (
                "When",
                "the player equips the second wrap, saves its body paint and reopens the garage",
            ) => {
                apply_wrap(w, 3, YELLOW);
                w.reopen();
            }
            (
                "Then",
                "the car still has that same wrap equipped, with the second design selected and the body paint the player saved",
            ) => {
                assert_wrap(w, 3, YELLOW);
                assert_eq!(recipe(w, SECOND).bytes, STRIPED);
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-LIV-002
// Spec: GAR-LIV-002
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_liv_002() {
    feature_steps::run(WRAPS, "GAR-LIV-002", funded, |w, keyword, step| {
        match (keyword, step) {
            (
                "Given",
                "the player's car has a saved wrap design equipped and a saved body paint",
            ) => {
                store_recipe(w, SECOND, STRIPED, 1);
                apply_wrap(w, 3, YELLOW);
            }
            (
                "When",
                "the player previews a different wrap selection and body paint and leaves without saving",
            ) => {
                let items = w.items();
                let base = equipment::prepare_vehicle(
                    who(1),
                    w.snapshot().generation,
                    &items,
                    w.active().get(),
                    w.catalog(),
                )
                .unwrap();
                let preview = wrap_edit(w, base, &items, 4, GREEN)
                    .preview(&items)
                    .unwrap();
                assert!(matches!(
                    preview.items[&w.active().get()].derived,
                    Derived::RaceVehicle {
                        default_paint: GREEN,
                        ..
                    }
                ));
                assert!(matches!(
                    preview.items[&library_item(w).get()].derived,
                    Derived::LiveryCustomization {
                        byte_vault_data_id: 4,
                        ..
                    }
                ));
            }
            ("Then", "the car keeps its original paint and selected wrap") => {
                assert_wrap(w, 3, YELLOW);
            }
            (
                "Then",
                "reopening the garage returns the same saved design data, wrap selection and paint",
            ) => {
                w.reopen();
                assert_wrap(w, 3, YELLOW);
                assert_eq!(recipe(w, SECOND).bytes, STRIPED);
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-LIV-003
// Spec: GAR-LIV-003
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_liv_003() {
    feature_steps::run(WRAPS, "GAR-LIV-003", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "the player has saved a named wrap and equipped it on the car") => {
                store_recipe(w, SECOND, STRIPED, 10);
                apply_wrap(w, 3, YELLOW);
            }
            (
                "When",
                "the player overwrites the design under that name and saves a new body paint",
            ) => {
                store_recipe(w, SECOND, MOVED, 20);
                w.paint(w.active(), 0, GREEN);
            }
            (
                "Then",
                "after reopening the garage, that name returns the exact replacement design with the wrap's original creation time",
            ) => {
                w.reopen();
                let record = recipe(w, SECOND);
                assert_eq!(record.bytes, MOVED);
                assert_eq!(record.created, UnixMicros(10));
                assert_eq!(record.updated, UnixMicros(20));
            }
            ("Then", "the car still has the same wrap equipped and the newly saved paint") => {
                assert_wrap(w, 3, GREEN);
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-LIV-004
// Spec: GAR-LIV-004
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_liv_004() {
    let mut before = None;
    let mut selected = vec![];
    let mut wheel = None;
    feature_steps::run(WRAPS, "GAR-LIV-004", funded, |w, keyword, step| {
        match (keyword, step) {
            (
                "Given",
                "the car has an equipped wrap, custom body paint, a wheel finish, plate text, a performance upgrade and nitrous",
            ) => {
                let car = w.active();
                store_recipe(w, SECOND, STRIPED, 1);
                apply_wrap(w, 3, GREEN);
                w.paint(car, 1, YELLOW);
                w.set_plate(car, b"MYWRAP");
                for class in [AirFilterItemData, NosTuningItemData] {
                    selected.push(w.fit_offer(car, class, None));
                }
                wheel = w.installed_part(car, RimsItemData, Some(0));
                assert_wrap(w, 3, GREEN);
                before = Some(w.snapshot());
            }
            (
                "When",
                "the player removes the equipped wrap, restores factory body paint and saves the car",
            ) => {
                w.edit(w.active(), |e, c| {
                    e.without_part(
                        c,
                        library_item(w).get(),
                        w.catalog(),
                        w.content.purchase_offers().unwrap(),
                    )
                    .unwrap()
                    .with_stock_paint(w.catalog())
                    .unwrap()
                });
            }
            (
                "Then",
                "reopening the garage returns the car’s own factory paint and material with the wrap unequipped",
            ) => {
                w.reopen();
                let items = w.items();
                let car = &items.items[&w.active().get()];
                let Some(Derived::RaceVehicle {
                    default_paint: stock,
                    material: finish,
                    ..
                }) = &w
                    .catalog()
                    .definition(&car.definition)
                    .unwrap()
                    .default_derived
                else {
                    panic!()
                };
                assert_ne!(stock, &GREEN);
                assert!(
                    matches!(&car.derived, Derived::RaceVehicle { default_paint, material, .. } if default_paint == stock && material == finish)
                );
                assert!(!car.children.contains(&library_item(w).get()));
            }
            (
                "Then",
                "the saved wheel finish, plate text, performance part and nitrous remain unchanged",
            ) => {
                let car = w.active();
                for p in &selected {
                    w.assert_equipped(car, *p);
                    assert_eq!(w.snapshot().items[p], before.as_ref().unwrap().items[p]);
                }
                let p = wheel.unwrap();
                assert_eq!(w.installed_part(car, RimsItemData, Some(0)), Some(p));
                assert_eq!(w.snapshot().items[&p], before.as_ref().unwrap().items[&p]);
                assert!(
                    matches!(w.items().items[&car.get()].derived, Derived::RaceVehicle { default_license_plate_text, .. } if &default_license_plate_text[..7] == b"MYWRAP\0")
                );
            }
            _ => return false,
        }
        true
    });
}
