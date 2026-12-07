// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use DefinitionClass::*;

// Executes: GAR-EQP-001
// Spec: GAR-EQP-001
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_eqp_001() {
    let mut front = None;
    let mut rear = None;
    let mut replacement = None;
    feature_steps::run(EQUIP, "GAR-EQP-001", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "both axles have their stock rims") => {
                let car = w.active();
                front = w.installed_part(car, RimsItemData, Some(0));
                rear = w.installed_part(car, RimsItemData, Some(1));
                assert!(front.is_some() && rear.is_some());
                let defaults = &w.snapshot().items[&car].default_items;
                assert!(defaults.contains(&front.unwrap()) && defaults.contains(&rear.unwrap()));
            }
            ("When", "the player fits a compatible replacement to the front axle") => {
                replacement = Some(w.fit_offer(w.active(), RimsItemData, Some(0)));
            }
            ("Then", "the reloaded car has the replacement installed on its front axle") => {
                w.reopen();
                assert_ne!(front, replacement);
                assert_eq!(
                    w.installed_part(w.active(), RimsItemData, Some(0)),
                    replacement
                );
            }
            ("Then", "the rear keeps its stock rim") => {
                assert_eq!(w.installed_part(w.active(), RimsItemData, Some(1)), rear);
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-EQP-003
// Spec: GAR-EQP-003
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_eqp_003() {
    let mut fittings = vec![];
    feature_steps::run(EQUIP, "GAR-EQP-003", funded, |w, keyword, step| {
        match (keyword, step) {
            (
                "Given",
                "the plate has a separately fitted frame and background and accepted text",
            ) => {
                let car = w.active();
                for class in [LicensePlateFrameItemData, LicensePlateBackgroundItemData] {
                    fittings.push(w.fit_offer(car, class, None));
                }
                w.set_plate(car, b"DRIVE");
            }
            ("When", "the player removes those fittings and saves") => {
                w.edit(w.active(), |mut edit, c| {
                    for p in &fittings {
                        edit = edit
                            .without_part(
                                c,
                                p.get(),
                                w.catalog(),
                                w.content.purchase_offers().unwrap(),
                            )
                            .unwrap();
                    }
                    edit
                });
            }
            (
                "Then",
                "the car has no fitted frame or background and retains its accepted plate text",
            ) => {
                let c = w.items();
                let car = &c.items[&w.active().get()];
                assert!(
                    matches!(car.derived, Derived::RaceVehicle { default_license_plate_text, .. } if &default_license_plate_text[..6] == b"DRIVE\0")
                );
                assert!(fittings.iter().all(|p| !car.children.contains(&p.get())));
            }
            ("Then", "the removed fittings remain owned") => {
                let snap = w.snapshot();
                for p in &fittings {
                    assert_eq!(snap.items[p].state, items::OWNED);
                    assert_eq!(snap.items[p].owner, Some(w.active()));
                }
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-EQP-004
// Spec: GAR-EQP-004
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_eqp_004() {
    let mut fitted = vec![];
    let mut cash = 0;
    let mut original = vec![];
    let dyno = items::DynoStats::new([144, 257, 300, 120], [5.66, 10., 12.]).unwrap();
    feature_steps::run(EQUIP, "GAR-EQP-004", funded, |w, keyword, step| {
        match (keyword, step) {
            (
                "Given",
                "the car has purchased performance upgrades and an aftermarket nitrous kit installed",
            ) => {
                let car = w.active();
                original = w.snapshot().items[&car].sub_items.clone();
                for cl in [AirFilterItemData, RadiatorItemData, NosTuningItemData] {
                    fitted.push(w.fit_offer(car, cl, None));
                }
                w.paint(car, 0, GREEN);
                cash = w.cash();
            }
            (
                "When",
                "the player restores stock performance and the game supplies the dyno figures for that setup",
            ) => {
                w.edit(w.active(), |e, c| {
                    e.with_stock_performance(c, w.catalog())
                        .unwrap()
                        .with_dyno(dyno)
                        .unwrap()
                });
            }
            (
                "Then",
                "the paid upgrades and nitrous kit stay in the garage as spares, and the player's cash and the car's finish stay the same",
            ) => {
                let snap = w.snapshot();
                for p in &fitted {
                    assert!(!snap.items[&w.active()].sub_items.contains(p));
                    assert_eq!(snap.items[p].owner, Some(w.active()));
                    assert_eq!(snap.items[p].state, items::OWNED);
                }
                assert_eq!(cash, w.cash());
                assert!(matches!(
                    w.items().items[&w.active().get()].derived,
                    Derived::RaceVehicle {
                        default_paint: GREEN,
                        ..
                    }
                ));
            }
            ("When", "the player reopens the saved garage") => {
                w.reopen();
            }
            (
                "Then",
                "the car has its stock performance parts fitted and the player still owns the spares",
            ) => {
                let snap = w.snapshot();
                for p in original.iter().filter(|p| {
                    purchase::performance_class(
                        w.catalog()
                            .definition(&snap.items[p].definition.0)
                            .unwrap()
                            .class,
                    )
                }) {
                    assert!(snap.items[&w.active()].sub_items.contains(p));
                }
                for p in &fitted {
                    assert_eq!(snap.items[p].state, items::OWNED);
                }
            }
            (
                "Then",
                "the saved horsepower, top speed and 0–60 time match the figures the game supplied for the stock setup",
            ) => {
                let d = w.items().items[&w.active().get()].derived.clone();
                assert!(
                    matches!(d, Derived::RaceVehicle { max_hp: 257, top_speed_mph: 144, zero_to_sixty, .. } if zero_to_sixty == dyno.times()[0].to_bits())
                );
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-EQP-005
// Spec: GAR-EQP-005
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_eqp_005() {
    let mut stock_hood = None;
    let mut rim = None;
    let mut finish = None;
    feature_steps::run(EQUIP, "GAR-EQP-005", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "the car has customized body parts and wheels") => {
                let car = w.active();
                stock_hood = w.installed_part(car, HoodItemData, None);
                w.fit_offer(car, HoodItemData, None);
                let selected = w.fit_offer(car, RimsItemData, Some(0));
                w.paint(car, 1, GREEN);
                finish = Some(w.snapshot().items[&selected].clone());
                rim = Some(selected);
            }
            ("When", "the player chooses stock visual parts except wheels") => {
                w.edit(w.active(), |e, c| {
                    e.with_stock_visual(c, w.catalog(), true).unwrap()
                });
            }
            ("Then", "the body parts return to stock") => {
                assert_eq!(w.installed_part(w.active(), HoodItemData, None), stock_hood);
            }
            ("Then", "the reloaded car retains the selected wheels and their saved finish") => {
                w.reopen();
                assert_eq!(w.installed_part(w.active(), RimsItemData, Some(0)), rim);
                assert_eq!(&w.snapshot().items[&rim.unwrap()], finish.as_ref().unwrap());
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-EQP-006
// Spec: GAR-EQP-006
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_eqp_006() {
    let mut stock = vec![];
    feature_steps::run(EQUIP, "GAR-EQP-006", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "the car has aftermarket wheel parts") => {
                let car = w.active();
                for class in [RimsItemData, TiresItemData, CalipersItemData] {
                    for axle in [0, 1] {
                        let p = w.installed_part(car, class, Some(axle)).unwrap();
                        stock.push((class, axle, p));
                        let added = w.fit_offer(car, class, Some(axle));
                        assert_ne!(p, added);
                    }
                }
            }
            ("When", "the player chooses stock visual parts including wheels") => {
                w.edit(w.active(), |e, c| {
                    e.with_stock_visual(c, w.catalog(), false).unwrap()
                });
            }
            ("Then", "the garage restores the stock rims, tires and calipers") => {
                for &(class, axle, p) in &stock {
                    assert_eq!(w.installed_part(w.active(), class, Some(axle)), Some(p));
                }
            }
            ("Then", "the reloaded car retains the stock parts on both axles") => {
                w.reopen();
                for &(_, _, p) in &stock {
                    w.assert_equipped(w.active(), p);
                }
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-EQP-008
// Spec: GAR-EQP-008
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_eqp_008() {
    let mut parts = vec![];
    feature_steps::run(EQUIP, "GAR-EQP-008", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "the car has compatible aftermarket hood and headlight options") => {
                let car = w.active();
                assert_ne!(
                    w.offer(car, HoodItemData, None),
                    w.offer(car, LightsItemData, Some(0))
                );
            }
            ("When", "the player buys and fits both parts and saves") => {
                let car = w.active();
                for (class, loc) in [(HoodItemData, None), (LightsItemData, Some(0))] {
                    parts.push(w.fit_offer(car, class, loc));
                }
            }
            ("Then", "the saved car contains both the purchased hood and the headlights") => {
                for p in &parts {
                    w.assert_equipped(w.active(), *p);
                }
            }
            ("Then", "both remain fitted after a full restart") => {
                w.reopen();
                for p in &parts {
                    w.assert_equipped(w.active(), *p);
                }
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-EQP-009
// Spec: GAR-EQP-009
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_eqp_009() {
    let mut parts = vec![];
    feature_steps::run(EQUIP, "GAR-EQP-009", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "the player owns compatible canards and rear calipers for the car") => {
                let car = w.active();
                for (class, loc) in [(CanardItemData, Some(0)), (CalipersItemData, Some(1))] {
                    parts.push(w.buy_offer(car, class, loc));
                }
            }
            ("When", "the player fits both parts, saves the car and reopens the garage") => {
                let car = w.active();
                for p in &parts {
                    w.equip(car, *p);
                }
                w.reopen();
            }
            ("Then", "the car still owns both parts") => {
                for p in &parts {
                    w.assert_equipped(w.active(), *p);
                }
            }
            (
                "Then",
                "the canards and rear caliper remain fitted in the slots the player selected",
            ) => {
                assert_eq!(
                    w.installed_part(w.active(), CanardItemData, Some(0)),
                    Some(parts[0])
                );
                assert_eq!(
                    w.installed_part(w.active(), CalipersItemData, Some(1)),
                    Some(parts[1])
                );
            }
            _ => return false,
        }
        true
    });
}
