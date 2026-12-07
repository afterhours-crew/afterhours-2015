// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use DefinitionClass::*;

// Executes: GAR-OWN-001
// Spec: GAR-OWN-001
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_own_001() {
    let mut before = None;
    let mut car = None;
    feature_steps::run(OWNERSHIP, "GAR-OWN-001", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "the garage has a free secondary slot and the player can afford the car") => {
                let snap = w.snapshot();
                assert!(snap.garage.unwrap().0[1..].contains(&None));
                assert!(w.cash() >= w.catalog().definition(&w.model(MX5)).unwrap().buy_price);
                before = Some(snap);
            }
            ("When", "the player confirms the purchase") => {
                car = Some(w.buy_model(MX5));
            }
            ("Then", "the new stock car appears in a free slot") => {
                let car = car.unwrap();
                let after = w.snapshot();
                let index = after
                    .garage
                    .unwrap()
                    .0
                    .iter()
                    .position(|v| *v == Some(car))
                    .unwrap();
                assert!(index > 0 && before.as_ref().unwrap().garage.unwrap().0[index].is_none());
                let item = &after.items[&car];
                assert_eq!(item.definition.0, w.model(MX5));
                let defaults = &w
                    .catalog()
                    .definition(&item.definition.0)
                    .unwrap()
                    .sub_items;
                let installed: Vec<_> = item
                    .sub_items
                    .iter()
                    .map(|id| after.items[id].definition.0)
                    .collect();
                assert_eq!(&installed, defaults);
                let (slots, items) = w.inventory_reply();
                assert_eq!(slots[index], Some(car.get()));
                assert_eq!(items.items[&car.get()].definition, item.definition.0);
            }
            ("Then", "the balance falls by its purchase price") => {
                assert_eq!(
                    Balance::from_snapshot(before.as_ref().unwrap()).unwrap().0 - w.cash(),
                    w.catalog().definition(&w.model(MX5)).unwrap().buy_price
                );
            }
            _ => return false,
        }
        true
    });
}

// Executes: SES-END-002
// Spec: SES-END-002
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_ses_end_002() {
    let mut saved = None;
    let mut car = None;
    crate::feature_steps::run(
        include_str!("../../../../../../../../specs/world/leaving-and-reconnecting.feature"),
        "SES-END-002",
        funded,
        |world, keyword, step| {
            match (keyword, step) {
                ("Given", "the driver has saved an active vehicle with custom equipment") => {
                    let selected = world.customized_mx5();
                    world.select(selected);
                    car = Some(selected);
                    saved = Some(world.inventory_reply());
                }
                ("When", "a fresh session for the same account requests its garage") => {
                    world.reopen();
                }
                (
                    "Then",
                    "the server reports the same active garage slot and returns the same car with its saved equipment fitted",
                ) => {
                    let reply = world.inventory_reply();
                    assert_eq!(reply.0[0], Some(car.unwrap().get()));
                    assert_eq!(reply, *saved.as_ref().unwrap());
                    world.assert_customized(car.unwrap());
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: GAR-OWN-003
// Spec: GAR-OWN-003
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_own_003() {
    let mut car = None;
    let mut before = None;
    let mut sold = None;
    feature_steps::run(OWNERSHIP, "GAR-OWN-003", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "the secondary car owns installed parts and purchased spares") => {
                let mx5 = w.customized_mx5();
                let spare = w.buy_offer(mx5, RadiatorItemData, None);
                assert!(!w.snapshot().items[&mx5].sub_items.contains(&spare));
                car = Some(mx5);
                before = Some(w.snapshot());
            }
            ("When", "the player sells that car") => {
                let seq = w.sequence;
                w.sequence += 1;
                sold = Some(
                    sell(
                        &w.repo,
                        who(1),
                        w.catalog(),
                        CommandId {
                            session: w.session,
                            sequence: seq,
                        },
                        &SellRequest {
                            sequence: seq,
                            items: vec![car.unwrap().get()],
                        },
                        Timestamp(60),
                    )
                    .unwrap()
                    .snapshot,
                );
            }
            ("Then", "its display disappears and the slot can be used for a new purchase") => {
                let (slots, items) = w.inventory_reply();
                assert_eq!(slots[1], None);
                assert!(!items.items.contains_key(&car.unwrap().get()));
                let replacement = w.buy_model(VOLVO);
                assert_eq!(w.snapshot().garage.unwrap().0[1], Some(replacement));
            }
            (
                "Then",
                "the player receives the stored sale price with no extra refund for those parts",
            ) => {
                let b = before.as_ref().unwrap();
                assert_eq!(
                    Balance::from_snapshot(sold.as_ref().unwrap()).unwrap().0,
                    Balance::from_snapshot(b).unwrap().0 + b.items[&car.unwrap()].sell_price
                );
            }
            ("Then", "the sold car and its parts are gone while account-owned wraps remain") => {
                let b = before.as_ref().unwrap();
                let after = sold.as_ref().unwrap();
                assert!(!after.items.contains_key(&car.unwrap()));
                assert!(!after.items.values().any(|r| r.owner == car));
                let wraps: Vec<_> = b
                    .items
                    .values()
                    .filter(|r| {
                        r.owner.is_none()
                            && w.catalog().definition(&r.definition.0).unwrap().class
                                == LiveryCustomizationItemData
                    })
                    .collect();
                assert!(!wraps.is_empty());
                for wrap in wraps {
                    assert_eq!(after.items.get(&wrap.id), Some(wrap));
                }
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-OWN-004
// Spec: GAR-OWN-004
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_own_004() {
    let mut full = None;
    feature_steps::run(OWNERSHIP, "GAR-OWN-004", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "the active car and four secondary cars fill the garage") => {
                for _ in 0..4 {
                    w.buy_model(MX5);
                }
                let snap = w.snapshot();
                assert!(snap.garage.unwrap().0.iter().all(Option::is_some));
                full = Some(snap);
            }
            ("When", "the player looks for another car to buy") => {
                let seq = w.sequence;
                assert_eq!(
                    buy(
                        &w.repo,
                        who(1),
                        w.catalog(),
                        w.content.car_offers().unwrap(),
                        CommandId {
                            session: w.session,
                            sequence: seq
                        },
                        &PurchaseRequest {
                            sequence: seq,
                            owner: 0,
                            selection: PurchaseSelection::Definitions(vec![w.model(VOLVO)])
                        },
                        Timestamp(70)
                    )
                    .unwrap_err(),
                    Error::Rejected(Reason::Full)
                );
            }
            ("Then", "there is no sixth purchase available") => {
                assert_eq!(&w.snapshot(), full.as_ref().unwrap());
                let (slots, _) = w.inventory_reply();
                assert!(slots.iter().all(Option::is_some));
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-WHS-004
// Spec: GAR-WHS-004
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_whs_004() {
    let mut mx = None;
    let mut volvo = None;
    let mut wrap = None;
    let mut saved = None;
    feature_steps::run(WAREHOUSE, "GAR-WHS-004", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "the MX-5 and Volvo were both stored before the game and server stopped") => {
                let car = w.customized_mx5();
                let v = w.buy_model(VOLVO);
                let owned = w
                    .snapshot()
                    .items
                    .values()
                    .find(|r| {
                        r.owner.is_none()
                            && r.state == items::OWNED
                            && w.catalog().definition(&r.definition.0).unwrap().class
                                == LiveryCustomizationItemData
                    })
                    .unwrap()
                    .id;
                w.edit(car, |e, c| {
                    e.with_livery(c, w.catalog(), owned.get(), 3, u32::MAX)
                        .unwrap()
                        .with_part(
                            c,
                            owned.get(),
                            w.catalog(),
                            w.content.purchase_offers().unwrap(),
                        )
                        .unwrap()
                });
                w.store(car, 0);
                w.store(v, 1);
                mx = Some(car);
                volvo = Some(v);
                wrap = Some(owned);
                saved = Some(w.snapshot());
            }
            ("When", "the player reopens the warehouse after restart") => {
                w.reopen();
            }
            ("Then", "both cars appear in the list") => {
                let (slots, inventory) = w.inventory_reply();
                let stored: BTreeSet<_> = inventory
                    .roots
                    .iter()
                    .filter(|id| {
                        !slots.contains(&Some(**id))
                            && matches!(inventory.items[id].derived, Derived::RaceVehicle { .. })
                    })
                    .copied()
                    .collect();
                assert_eq!(stored, [mx.unwrap().get(), volvo.unwrap().get()].into());
            }
            ("When", "the player retrieves the MX-5 and makes it active") => {
                w.take(mx.unwrap(), 0, None);
                w.select(mx.unwrap());
            }
            (
                "Then",
                "its green wrap, installed parts and tuning are retained while the Volvo stays stored",
            ) => {
                let car = mx.unwrap();
                assert_eq!(w.active(), car);
                assert_eq!(w.stored(), [volvo.unwrap()].into());
                assert_eq!(w.snapshot().items, saved.as_ref().unwrap().items);
                assert!(w.snapshot().items[&car].sub_items.contains(&wrap.unwrap()));
                w.assert_customized(car);
                let (slots, decoded) = w.inventory_reply();
                assert_eq!(slots[0], Some(car.get()));
                assert!(!slots.contains(&Some(volvo.unwrap().get())));
                assert!(decoded.items.contains_key(&volvo.unwrap().get()));
                assert!(
                    decoded.items[&car.get()]
                        .children
                        .contains(&wrap.unwrap().get())
                );
                assert!(matches!(
                    decoded.items[&wrap.unwrap().get()].derived,
                    Derived::LiveryCustomization {
                        byte_vault_data_id: 3,
                        ..
                    }
                ));
            }
            _ => return false,
        }
        true
    });
}
