// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use DefinitionClass::*;

// Executes: GAR-APP-001
// Spec: GAR-APP-001
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_app_001() {
    let mut stock = None;
    let mut front = None;
    let mut rear = None;
    let mut saved = None;
    let mut cash = 0;
    feature_steps::run(FINISH, "GAR-APP-001", funded, |w, keyword, step| {
        match (keyword, step) {
            (
                "Given",
                "the player has saved distinct primary and secondary rim colors and a custom front rim size",
            ) => {
                let car = w.active();
                stock = w.installed_part(car, TiresItemData, Some(0));
                w.fit_offer(car, TiresItemData, Some(0));
                front = w.installed_part(car, RimsItemData, Some(0));
                rear = w.installed_part(car, RimsItemData, Some(1));
                w.paint(car, 1, GREEN);
                w.paint(car, 2, [1f32.to_bits(), 1f32.to_bits(), 0]);
                w.paint(car, 3, GREEN);
                w.edit(car, |e, c| {
                    e.with_rim_size(c, w.catalog(), front.unwrap().get(), 2)
                        .unwrap()
                });
                saved = Some(w.snapshot());
                cash = w.cash();
            }
            ("When", "the player replaces the front tire with an owned stock tire") => {
                w.equip(w.active(), stock.unwrap());
            }
            ("Then", "the reloaded front rim retains both colors and its selected size") => {
                w.reopen();
                let p = front.unwrap();
                assert_eq!(w.snapshot().items[&p], saved.as_ref().unwrap().items[&p]);
                assert!(
                    matches!(w.items().items[&p.get()].derived, Derived::Rims { primary_paint: GREEN, secondary_paint, rim_selection: 2, .. } if secondary_paint == [1f32.to_bits(), 1f32.to_bits(), 0])
                );
            }
            ("Then", "the rear rim retains its saved finish and the balance stays the same") => {
                let p = rear.unwrap();
                assert_eq!(w.snapshot().items[&p], saved.as_ref().unwrap().items[&p]);
                assert_eq!(w.cash(), cash);
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-APP-002
// Spec: GAR-APP-002
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_app_002() {
    let mut draft = None;
    feature_steps::run(FINISH, "GAR-APP-002", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "the player has changed the window tint") => {
                let car = w.active();
                let s = w.snapshot();
                let c = w.items();
                draft = Some(
                    equipment::prepare_vehicle(who(1), s.generation, &c, car.get(), w.catalog())
                        .unwrap()
                        .with_window_tint(equipment::WindowTint::new(0.73f32.to_bits()).unwrap())
                        .unwrap(),
                );
            }
            ("When", "the player saves the tint and reopens the garage") => {
                equipment::commit(
                    &w.repo,
                    who(1),
                    w.catalog(),
                    draft.as_ref().unwrap(),
                    Timestamp(4),
                )
                .unwrap();
                w.reopen();
            }
            ("Then", "the car has the exact tint the player selected") => {
                assert!(
                    matches!(w.items().items[&w.active().get()].derived, Derived::RaceVehicle { window_tint, .. } if window_tint == 0.73f32.to_bits())
                );
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-APP-003
// Spec: GAR-APP-003
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_app_003() {
    let text = b"PLATE07";
    feature_steps::run(FINISH, "GAR-APP-003", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "the car has saved plate text and the player chooses different text") => {
                assert!(
                    !matches!(w.items().items[&w.active().get()].derived, Derived::RaceVehicle { default_license_plate_text, .. } if &default_license_plate_text[..7] == text)
                );
            }
            (
                "When",
                "the server accepts the new plate text and the player saves another appearance change",
            ) => {
                let car = w.active();
                w.set_plate(car, text);
                let before = w.snapshot();
                let items = w.items();
                let second = equipment::prepare_vehicle(
                    who(1),
                    before.generation,
                    &items,
                    car.get(),
                    w.catalog(),
                )
                .unwrap()
                .with_window_tint(equipment::WindowTint::new(0.6f32.to_bits()).unwrap())
                .unwrap();
                equipment::commit(&w.repo, who(1), w.catalog(), &second, Timestamp(60)).unwrap();
            }
            ("Then", "the reloaded car’s plate still has the text the player chose") => {
                w.reopen();
                assert!(
                    matches!(w.items().items[&w.active().get()].derived, Derived::RaceVehicle { default_license_plate_text, .. } if &default_license_plate_text[..7] == text)
                );
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-APP-006
// Spec: GAR-APP-006
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_app_006() {
    let mut first = None;
    let mut second = None;
    let mut saved = None;
    feature_steps::run(FINISH, "GAR-APP-006", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "the player previews a different appearance on the active car") => {
                let car = w.active();
                first = Some(car);
                second = Some(w.customized_mx5());
                let s = w.snapshot();
                let items = w.items();
                let preview = equipment::prepare_vehicle(
                    who(1),
                    s.generation,
                    &items,
                    car.get(),
                    w.catalog(),
                )
                .unwrap()
                .with_window_tint(equipment::WindowTint::new(0.75f32.to_bits()).unwrap())
                .unwrap()
                .preview(&items)
                .unwrap();
                assert_ne!(
                    preview.items[&car.get()].derived,
                    items.items[&car.get()].derived
                );
                saved = Some(s);
            }
            ("When", "the player switches to another car without saving and then returns") => {
                w.select(second.unwrap());
                w.select(first.unwrap());
            }
            ("Then", "the first car retains its saved appearance") => {
                let car = first.unwrap();
                assert_eq!(w.active(), car);
                assert_eq!(
                    w.snapshot().items[&car],
                    saved.as_ref().unwrap().items[&car]
                );
            }
            ("Then", "the second car keeps its own appearance") => {
                let car = second.unwrap();
                assert_eq!(
                    w.snapshot().items[&car],
                    saved.as_ref().unwrap().items[&car]
                );
                w.assert_customized(car);
            }
            _ => return false,
        }
        true
    });
}
