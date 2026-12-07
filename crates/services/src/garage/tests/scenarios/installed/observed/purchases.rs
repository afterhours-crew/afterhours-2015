// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use DefinitionClass::*;

// Executes: GAR-PRT-001
// Spec: GAR-PRT-001
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_prt_001() {
    let mut filter = None;
    let mut cooling = None;
    let mut before = 0;
    let mut price = 0;
    feature_steps::run(PARTS, "GAR-PRT-001", funded, |w, keyword, step| {
        match (keyword, step) {
            (
                "Given",
                "the player owns an unequipped part and can afford a compatible upgrade in another slot",
            ) => {
                let car = w.active();
                filter = Some(w.buy_offer(car, AirFilterItemData, None));
                before = w.cash();
                let offer = w.offer(car, RadiatorItemData, None);
                price = w.catalog().definition(&offer).unwrap().buy_price;
                assert!(before >= price);
            }
            (
                "When",
                "the player fits the owned part, buys and fits the upgrade and saves the edit",
            ) => {
                let car = w.active();
                w.equip(car, filter.unwrap());
                cooling = Some(w.fit_offer(car, RadiatorItemData, None));
            }
            ("Then", "both parts remain fitted when the server reloads the account") => {
                w.reopen();
                w.assert_equipped(w.active(), filter.unwrap());
                w.assert_equipped(w.active(), cooling.unwrap());
            }
            ("Then", "the balance falls by the purchased upgrade’s listed price once") => {
                assert_eq!(before - w.cash(), price);
            }
            _ => return false,
        }
        true
    });
}

// Executes: SAV-RST-002
// Spec: SAV-RST-002
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_sav_rst_002() {
    let mut car = None;
    let mut part = None;
    let mut balance = 0;
    feature_steps::run(
        include_str!("../../../../../../../../specs/saves/restart-keeps-everything.feature"),
        "SAV-RST-002",
        funded,
        |w, keyword, step| {
            match (keyword, step) {
                ("Given", "the player has bought a part and fitted it to an owned car") => {
                    let mx = w.buy_model(MX5);
                    w.select(mx);
                    let f = w.fit_offer(mx, AirFilterItemData, None);
                    car = Some(mx);
                    part = Some(f);
                    balance = w.cash();
                }
                (
                    "When",
                    "the server opens a new session for the same account and loads the active car",
                ) => {
                    w.reopen();
                    assert_eq!(w.active(), car.unwrap());
                }
                (
                    "Then",
                    "the same part is fitted to that car and the balance matches the balance after purchase",
                ) => {
                    w.assert_equipped(car.unwrap(), part.unwrap());
                    assert_eq!(w.cash(), balance);
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: GAR-PRT-002
// Spec: GAR-PRT-002
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_prt_002() {
    let mut offer = None;
    let mut before = None;
    let mut part = None;
    feature_steps::run(PARTS, "GAR-PRT-002", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "a compatible upgrade is unlocked and available to buy") => {
                let c = w.catalog();
                let car = w.active();
                let offers = w.content.purchase_offers().unwrap();
                let unlocked = offers
                    .item_unlocks()
                    .unwrap()
                    .ensure(&w.repo, who(1), c, w.snapshot(), Timestamp(4))
                    .unwrap();
                offer = Some(
                    unlocked
                        .items
                        .values()
                        .find(|r| {
                            r.state == items::PURCHASABLE
                                && offers
                                    .allows(&unlocked.items[&car].definition.0, &r.definition.0)
                                && c.definition(&r.definition.0).unwrap().class
                                    == TireCompositionItemData
                        })
                        .unwrap()
                        .clone(),
                );
                before = Some(unlocked);
            }
            (
                "When",
                "the account requests its unlocked offers again without buying the upgrade",
            ) => {
                w.content
                    .purchase_offers()
                    .unwrap()
                    .item_unlocks()
                    .unwrap()
                    .ensure(&w.repo, who(1), w.catalog(), w.snapshot(), Timestamp(5))
                    .unwrap();
            }
            (
                "Then",
                "the offer remains available and neither the owned parts nor the balance changes",
            ) => {
                let snapshot = w.snapshot();
                let o = offer.as_ref().unwrap();
                assert_eq!(&snapshot, before.as_ref().unwrap());
                assert_eq!(snapshot.items[&o.id].state, items::PURCHASABLE);
            }
            ("When", "the player subsequently buys the upgrade, fits it and saves") => {
                let car = w.active();
                let o = offer.as_ref().unwrap();
                part = Some(w.buy_part(car, PurchaseSelection::Items(vec![o.id.get()])));
                w.equip(car, part.unwrap());
            }
            (
                "Then",
                "the player pays its listed price once and the equipped upgrade and balance survive restart",
            ) => {
                w.reopen();
                w.assert_equipped(w.active(), part.unwrap());
                assert_eq!(
                    Balance::from_snapshot(before.as_ref().unwrap()).unwrap().0 - w.cash(),
                    offer.as_ref().unwrap().buy_price
                );
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-PRT-004
// Spec: GAR-PRT-004
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_prt_004() {
    let mut offer = None;
    let mut before = None;
    feature_steps::run(PARTS, "GAR-PRT-004", funded, |w, keyword, step| {
        match (keyword, step) {
            (
                "Given",
                "the player does not own the offered part and has less cash than its listed price",
            ) => {
                let guid = w.offer(w.active(), RadiatorItemData, None);
                let price = w.catalog().definition(&guid).unwrap().buy_price;
                let b = w.snapshot();
                w.repo
                    .apply(
                        who(1),
                        &Batch {
                            id: 41,
                            expected_generation: b.generation,
                            ops: vec![Balance(price - 1).store()],
                        },
                        Timestamp(3),
                    )
                    .unwrap();
                offer = Some(guid);
                before = Some(w.snapshot());
            }
            ("When", "the account submits the purchase request") => {
                let result = purchase::buy(
                    &w.repo,
                    who(1),
                    w.catalog(),
                    w.content.purchase_offers().unwrap(),
                    &PurchaseRequest {
                        sequence: w.sequence,
                        owner: w.active().get(),
                        selection: PurchaseSelection::Definitions(vec![offer.unwrap()]),
                    },
                    Timestamp(4),
                );
                assert_eq!(
                    result.unwrap_err(),
                    purchase::Error::Rejected(purchase::Reason::Funds)
                );
            }
            (
                "Then",
                "the purchase is rejected for insufficient funds and the part remains unpurchased",
            ) => {
                assert!(
                    !w.snapshot()
                        .items
                        .values()
                        .any(|r| r.owner == Some(w.active())
                            && r.definition.0 == offer.unwrap()
                            && r.state == items::OWNED)
                );
            }
            ("Then", "the player’s balance and inventory stay the same") => {
                assert_eq!(&w.snapshot(), before.as_ref().unwrap());
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-PRT-009
// Spec: GAR-PRT-009
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_prt_009() {
    let mut car = None;
    let mut kit = None;
    let mut price = 0;
    let mut before = 0;
    feature_steps::run(PARTS, "GAR-PRT-009", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "the car has other performance upgrades and no installed nitrous kit") => {
                let mx = w.customized_mx5();
                w.select(mx);
                assert!(w.installed_part(mx, NosTuningItemData, None).is_none());
                car = Some(mx);
                before = w.cash();
            }
            (
                "When",
                "the player buys a compatible nitrous kit at its listed price and saves it as equipped",
            ) => {
                let car = car.unwrap();
                let guid = w.offer(car, NosTuningItemData, None);
                price = w.catalog().definition(&guid).unwrap().buy_price;
                let k = w.buy_part(car, PurchaseSelection::Definitions(vec![guid]));
                assert!(!w.snapshot().items[&car].sub_items.contains(&k));
                w.equip(car, k);
                kit = Some(k);
            }
            ("Then", "the kit is fitted to the car and its price is deducted once") => {
                w.assert_equipped(car.unwrap(), kit.unwrap());
                assert_eq!(w.cash(), before - price);
            }
            ("Then", "the equipped kit and resulting balance survive an account reload") => {
                w.reopen();
                w.assert_equipped(w.active(), kit.unwrap());
                assert_eq!(w.cash(), before - price);
            }
            _ => return false,
        }
        true
    });
}
