// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use items::Collection;

mod finishes;
mod kits;
mod ownership;
mod parts;
mod purchases;
mod tuning;
mod wraps;

const WRAPS: &str = include_str!("../../../../../../../specs/garage/wraps.feature");

const PARTS: &str = include_str!("../../../../../../../specs/garage/buying-parts.feature");
const EQUIP: &str = include_str!("../../../../../../../specs/garage/equipping-parts.feature");
const FINISH: &str =
    include_str!("../../../../../../../specs/garage/paint-plate-tint-rims.feature");
const KITS: &str = include_str!("../../../../../../../specs/garage/body-kits.feature");
const TUNING: &str = include_str!("../../../../../../../specs/garage/tuning-stance-dyno.feature");

fn funded() -> Installed {
    let garage = Installed::new();
    garage.set_level(70);
    garage
}

impl Installed {
    fn active(&self) -> ItemId {
        self.snapshot().garage.unwrap().0[0].unwrap()
    }
    fn cash(&self) -> u32 {
        Balance::from_snapshot(&self.snapshot()).unwrap().0
    }
    fn inventory_reply(&self) -> ([Option<u64>; 5], Collection) {
        let request = items::Request {
            sequence: self.sequence,
            operation: items::LOAD_INVENTORY,
        }
        .encode();
        let reply = inventory::answer_load(
            &request,
            &self.repo,
            who(1),
            self.catalog(),
            1,
            Timestamp(80),
        )
        .unwrap()
        .unwrap();
        let envelope = items::Envelope::decode(&reply.bytes).unwrap();
        assert_eq!(envelope.sequence, self.sequence);
        (
            reply.garage,
            envelope.collection(self.catalog().bindings()).unwrap(),
        )
    }
    fn items(&self) -> Collection {
        self.inventory_reply().1
    }

    fn offer(&self, car: ItemId, class: DefinitionClass, location: Option<u8>) -> Guid {
        let collection = self.items();
        let vehicle = &collection.items[&car.get()];
        let offers = self.content.purchase_offers().unwrap();
        *offers
            .definitions()
            .find(|guid| {
                let item = self.catalog().definition(guid).unwrap();
                item.class == class
                    && item.flags.purchasable
                    && item.buy_price > 0
                    && offers.allows(&vehicle.definition, guid)
                    && offers.location(guid) == location
                    && offers
                        .fits(&collection, car.get(), guid, self.catalog())
                        .unwrap()
                    && !vehicle
                        .children
                        .iter()
                        .any(|id| collection.items[id].definition == **guid)
            })
            .unwrap_or_else(|| panic!("no compatible {class:?} offer in {location:?}"))
    }

    fn installed_part(
        &self,
        car: ItemId,
        class: DefinitionClass,
        location: Option<u8>,
    ) -> Option<ItemId> {
        let items = self.items();
        let offers = self.content.purchase_offers().unwrap();
        items.items[&car.get()]
            .children
            .iter()
            .copied()
            .find(|id| {
                let guid = &items.items[id].definition;
                self.catalog().definition(guid).unwrap().class == class
                    && offers.location(guid) == location
            })
            .map(id)
    }

    fn buy_offer(&mut self, car: ItemId, class: DefinitionClass, location: Option<u8>) -> ItemId {
        let guid = self.offer(car, class, location);
        self.buy_part(car, PurchaseSelection::Definitions(vec![guid]))
    }

    fn fit_offer(&mut self, car: ItemId, class: DefinitionClass, location: Option<u8>) -> ItemId {
        let part = self.buy_offer(car, class, location);
        self.equip(car, part);
        part
    }

    fn edit(
        &self,
        car: ItemId,
        change: impl FnOnce(equipment::Edit, &Collection) -> equipment::Edit,
    ) -> Snapshot {
        let before = self.snapshot();
        let items = inventory::collection(&before, self.catalog().bindings()).unwrap();
        let edit = equipment::prepare_vehicle(
            who(1),
            before.generation,
            &items,
            car.get(),
            self.catalog(),
        )
        .unwrap();
        equipment::commit(
            &self.repo,
            who(1),
            self.catalog(),
            &change(edit, &items),
            Timestamp(50),
        )
        .unwrap()
    }

    fn set_plate(&self, car: ItemId, text: &[u8]) {
        self.edit(car, |edit, _| {
            edit.with_license_plate(equipment::LicensePlate::new(text))
                .unwrap()
        });
    }

    fn paint(&self, car: ItemId, target: u8, color: [u32; 3]) {
        self.edit(car, |edit, items| {
            edit.with_paint(
                items,
                self.catalog(),
                self.content.purchase_offers().unwrap(),
                equipment::Paint::new(target, color, [0; 3]).unwrap(),
            )
            .unwrap()
        });
    }

    fn tune(&self, car: ItemId, values: &[(u8, u8)]) {
        self.edit(car, |edit, items| {
            edit.with_handling(
                items,
                self.catalog(),
                HandlingChanges::new(values.iter().copied()).unwrap(),
                Some([10, 0]),
            )
            .unwrap()
        });
    }

    fn assert_equipped(&self, car: ItemId, part: ItemId) {
        let snapshot = self.snapshot();
        assert_eq!(snapshot.items[&part].owner, Some(car));
        assert_eq!(snapshot.items[&part].state, items::OWNED);
        assert!(snapshot.items[&car].sub_items.contains(&part));
    }
}
