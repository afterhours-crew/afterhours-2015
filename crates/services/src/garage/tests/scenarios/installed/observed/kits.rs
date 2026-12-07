// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use DefinitionClass::*;

fn kit_for(w: &Installed, car: ItemId) -> Guid {
    let offers = w.content.purchase_offers().unwrap();
    let model = w.snapshot().items[&car].definition.0;
    *offers
        .body_kits()
        .keys()
        .find(|g| offers.allows(&model, g))
        .unwrap()
}

// Executes: GAR-KIT-001
// Spec: GAR-KIT-001
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_kit_001() {
    let mut guid = None;
    let mut before = None;
    let mut kit = None;
    feature_steps::run(KITS, "GAR-KIT-001", funded, |w, keyword, step| {
        match (keyword, step) {
            (
                "Given",
                "the car has an offer for a compatible body kit that includes visual parts",
            ) => {
                guid = Some(kit_for(w, w.active()));
                assert!(
                    !w.catalog()
                        .definition(&guid.unwrap())
                        .unwrap()
                        .sub_items
                        .is_empty()
                );
                before = Some(w.snapshot());
            }
            ("When", "the game requests the same kit offer again without buying it") => {
                assert_eq!(kit_for(w, w.active()), guid.unwrap());
            }
            ("Then", "the inventory and cash stay the same") => {
                assert_eq!(&w.snapshot(), before.as_ref().unwrap());
            }
            ("When", "the player buys the kit") => {
                kit = Some(w.buy_part(
                    w.active(),
                    PurchaseSelection::Definitions(vec![guid.unwrap()]),
                ));
            }
            ("Then", "the car owns the body kit together with every part included in it") => {
                let snap = w.snapshot();
                let kit = &snap.items[&kit.unwrap()];
                assert_eq!(kit.owner, Some(w.active()));
                let actual: Vec<_> = kit
                    .sub_items
                    .iter()
                    .map(|id| {
                        let c = &snap.items[id];
                        assert_eq!((c.owner, c.state), (Some(kit.id), items::OWNED));
                        c.definition.0
                    })
                    .collect();
                assert_eq!(
                    actual,
                    w.catalog().definition(&guid.unwrap()).unwrap().sub_items
                );
            }
            ("Then", "the player pays the kit’s listed price once") => {
                assert_eq!(
                    Balance::from_snapshot(before.as_ref().unwrap()).unwrap().0 - w.cash(),
                    w.catalog().definition(&guid.unwrap()).unwrap().buy_price
                );
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-KIT-002
// Spec: GAR-KIT-002
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_kit_002() {
    let mut wheels = vec![];
    let mut kit = None;
    feature_steps::run(KITS, "GAR-KIT-002", funded, |w, keyword, step| {
        match (keyword, step) {
            (
                "Given",
                "the car has selected wheels and accepted plate text outside the new kit’s covered slots",
            ) => {
                let car = w.active();
                for axle in [0, 1] {
                    let p = w.fit_offer(car, RimsItemData, Some(axle));
                    wheels.push((axle, w.snapshot().items[&p].clone()));
                }
                w.set_plate(car, b"MYKIT");
            }
            ("When", "the player fits the compatible body kit") => {
                let car = w.active();
                let k = w.buy_part(car, PurchaseSelection::Definitions(vec![kit_for(w, car)]));
                w.equip(car, k);
                kit = Some(k);
            }
            ("Then", "the reloaded vehicle retains the fitted body kit") => {
                w.reopen();
                w.assert_equipped(w.active(), kit.unwrap());
            }
            ("Then", "the existing wheels and plate text remain") => {
                for (axle, p) in &wheels {
                    assert_eq!(
                        w.installed_part(w.active(), RimsItemData, Some(*axle)),
                        Some(p.id)
                    );
                    assert_eq!(&w.snapshot().items[&p.id], p);
                }
                assert!(
                    matches!(w.items().items[&w.active().get()].derived, Derived::RaceVehicle { default_license_plate_text, .. } if &default_license_plate_text[..6] == b"MYKIT\0")
                );
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-KIT-003
// Spec: GAR-KIT-003
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_kit_003() {
    let mut kit = None;
    let mut hood = None;
    let mut balance = 0;
    feature_steps::run(KITS, "GAR-KIT-003", funded, |w, keyword, step| {
        match (keyword, step) {
            (
                "Given",
                "the player has fitted a kit that covers the hood and still owns the previous hood",
            ) => {
                let car = w.active();
                hood = Some(w.fit_offer(car, HoodItemData, None));
                let guid = kit_for(w, car);
                assert!(
                    w.catalog()
                        .definition(&guid)
                        .unwrap()
                        .sub_items
                        .iter()
                        .any(|g| w.catalog().definition(g).unwrap().class == HoodItemData)
                );
                let k = w.buy_part(car, PurchaseSelection::Definitions(vec![guid]));
                w.equip(car, k);
                kit = Some(k);
                balance = w.cash();
            }
            ("When", "the player reopens the garage with the kit fitted") => {
                w.reopen();
                let saved = w.items();
                let shell = &saved.items[&kit.unwrap().get()];
                assert!(shell.children.iter().any(|id| {
                    w.catalog()
                        .definition(&saved.items[id].definition)
                        .unwrap()
                        .class
                        == HoodItemData
                }));
            }
            ("Then", "the car uses the kit’s hood and the previous hood is unequipped") => {
                w.assert_equipped(w.active(), kit.unwrap());
                assert!(
                    !w.items().items[&w.active().get()]
                        .children
                        .contains(&hood.unwrap().get())
                );
            }
            ("When", "the player restores stock except wheels") => {
                w.edit(w.active(), |e, c| {
                    e.with_stock_visual(c, w.catalog(), true).unwrap()
                });
            }
            ("Then", "the kit comes off and the player can fit the hood they already own") => {
                let car = w.active();
                assert!(!w.snapshot().items[&car].sub_items.contains(&kit.unwrap()));
                w.equip(car, hood.unwrap());
                w.assert_equipped(car, hood.unwrap());
            }
            ("Then", "the player can refit the owned kit without paying again") => {
                w.equip(w.active(), kit.unwrap());
                w.assert_equipped(w.active(), kit.unwrap());
                assert_eq!(w.cash(), balance);
            }
            _ => return false,
        }
        true
    });
}
