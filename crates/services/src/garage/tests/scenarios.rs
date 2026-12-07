// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::feature_steps;
use std::collections::BTreeSet;

mod installed;
const OWNERSHIP: &str =
    include_str!("../../../../../specs/garage/buying-selecting-selling-cars.feature");
const WAREHOUSE: &str = include_str!("../../../../../specs/garage/warehouse.feature");
const OFFER: [u8; 16] = [5; 16];

struct Garage {
    repo: MemoryRepository,
    catalog: InventoryCatalog,
    session: u64,
}

impl Garage {
    fn new(quantity: u32) -> Self {
        let repo = MemoryRepository::default();
        let session = init(&repo, who(1));
        let base = catalog();
        // The player starts with a different model from the car for sale.
        let mut model = base.definition(&[1; 16]).unwrap().clone();
        model.quantity = quantity;
        let definitions = base
            .definitions()
            .map(|(g, d)| (*g, d.clone()))
            .chain([(OFFER, model)]);
        Self {
            repo,
            catalog: InventoryCatalog::new(definitions, vec![]).unwrap(),
            session,
        }
    }

    fn snapshot(&self) -> Snapshot {
        self.repo.snapshot(who(1)).unwrap()
    }

    fn buy(&self, sequence: u32) -> Result<Changed, Error> {
        buy(
            &self.repo,
            who(1),
            &self.catalog,
            &Offers::new(&self.catalog, [(OFFER, 0)]).unwrap(),
            CommandId {
                session: self.session,
                sequence,
            },
            &PurchaseRequest {
                sequence,
                owner: 0,
                selection: PurchaseSelection::Definitions(vec![OFFER]),
            },
            Timestamp(3),
        )
    }

    fn set_cash(&self, amount: u32) {
        self.repo
            .apply(
                who(1),
                &Batch {
                    id: 33,
                    expected_generation: self.snapshot().generation,
                    ops: vec![Balance(amount).store()],
                },
                Timestamp(2),
            )
            .unwrap();
    }

    fn sell(&self, sequence: u32, car: ItemId) -> Result<Changed, Error> {
        sell(
            &self.repo,
            who(1),
            &self.catalog,
            CommandId {
                session: self.session,
                sequence,
            },
            &SellRequest {
                sequence,
                items: vec![car.get()],
            },
            Timestamp(7),
        )
    }

    fn copies(&self) -> BTreeSet<ItemId> {
        self.snapshot()
            .items
            .values()
            .filter(|r| r.definition.0 == OFFER && r.owner.is_none())
            .map(|r| r.id)
            .collect()
    }

    fn stored(&self) -> BTreeSet<ItemId> {
        let slots = self.snapshot().garage.unwrap().0;
        self.copies()
            .into_iter()
            .filter(|id| !slots.contains(&Some(*id)))
            .collect()
    }

    fn store(&self, car: ItemId, slot: u8) -> Result<Snapshot, Error> {
        move_to_warehouse(
            &self.repo,
            who(1),
            &self.catalog,
            car.get(),
            slot,
            Timestamp(4),
        )
    }

    fn take(&self, car: ItemId, slot: u8, previous: Option<ItemId>) -> Result<Snapshot, Error> {
        take_from_warehouse(
            &self.repo,
            who(1),
            &self.catalog,
            car.get(),
            slot,
            previous.map(ItemId::get),
            Timestamp(5),
        )
    }
}

// Executes: GAR-OWN-005
// Spec: GAR-OWN-005
#[test]
fn executes_gar_own_005() {
    let garage = Garage::new(u32::MAX);
    let price = garage.catalog.definition(&OFFER).unwrap().buy_price;
    let starting_balance = Balance::from_snapshot(&garage.snapshot()).unwrap().0;
    let mut first = None;
    feature_steps::run(
        OWNERSHIP,
        "GAR-OWN-005",
        || (),
        |_, keyword, step| {
            match (keyword, step) {
                ("Given", "the player has bought a model that permits multiple copies") => {
                    first = Some(garage.buy(2).unwrap());
                }
                (
                    "When",
                    "that successful request is immediately repeated on the same connection before any newer request",
                ) => {
                    let retry = garage.buy(2).unwrap();
                    assert!(retry.replayed);
                    assert_eq!(retry.items, first.as_ref().unwrap().items);
                }
                ("Then", "the player still owns one copy and has paid once") => {
                    assert_eq!(garage.copies().len(), 1);
                    assert_eq!(
                        Balance::from_snapshot(&garage.snapshot()).unwrap().0,
                        starting_balance - price
                    );
                }
                (
                    "When",
                    "the player makes a new purchase of that model with sufficient cash and space",
                ) => {
                    assert!(!garage.buy(3).unwrap().replayed);
                }
                ("Then", "the player owns two distinct cars and pays for the second copy") => {
                    let snapshot = garage.snapshot();
                    let slots = snapshot.garage.unwrap().0;
                    let copies = garage.copies();
                    assert_eq!(copies.len(), 2);
                    assert_eq!(copies, slots[1..].iter().flatten().copied().collect());
                    assert_eq!(
                        Balance::from_snapshot(&snapshot).unwrap().0,
                        starting_balance - 2 * price
                    );
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: GAR-OWN-006
// Spec: GAR-OWN-006
#[test]
fn executes_gar_own_006() {
    let garage = Garage::new(1);
    let mut before = None;
    feature_steps::run(
        OWNERSHIP,
        "GAR-OWN-006",
        || (),
        |_, keyword, step| {
            match (keyword, step) {
                ("Given", "the player already owns a car whose offer permits just one") => {
                    garage.buy(2).unwrap();
                    assert_eq!(garage.copies().len(), 1);
                    before = Some(garage.snapshot());
                }
                ("When", "the player tries to buy the same offer again") => {
                    assert_eq!(
                        garage.buy(3).unwrap_err(),
                        Error::Rejected(Reason::Quantity)
                    );
                }
                ("Then", "the balance and the owned cars stay the same") => {
                    assert_eq!(&garage.snapshot(), before.as_ref().unwrap());
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: GAR-OWN-007
// Spec: GAR-OWN-007
#[test]
fn executes_gar_own_007() {
    let garage = Garage::new(u32::MAX);
    let mut before = None;
    feature_steps::run(
        OWNERSHIP,
        "GAR-OWN-007",
        || (),
        |_, keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "the garage has a free slot but the player has less than the car’s listed price",
                ) => {
                    garage.set_cash(garage.catalog.definition(&OFFER).unwrap().buy_price - 1);
                    let snapshot = garage.snapshot();
                    assert!(snapshot.garage.unwrap().0[1..].contains(&None));
                    before = Some(snapshot);
                }
                ("When", "the player tries to buy that car") => {
                    assert_eq!(garage.buy(2).unwrap_err(), Error::Rejected(Reason::Funds));
                }
                ("Then", "the balance, free slot and owned cars stay the same") => {
                    assert_eq!(&garage.snapshot(), before.as_ref().unwrap());
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: GAR-WHS-005
// Spec: GAR-WHS-005
#[test]
fn executes_gar_whs_005() {
    let garage = Garage::new(u32::MAX);
    let mut parked = None;
    let mut stored = BTreeSet::new();
    feature_steps::run(
        WAREHOUSE,
        "GAR-WHS-005",
        || (),
        |_, keyword, step| {
            match (keyword, step) {
                ("Given", "the warehouse already holds 100 cars") => {
                    garage.set_cash(100_000);
                    for sequence in 2..102 {
                        let car =
                            garage.buy(sequence).unwrap().snapshot.garage.unwrap().0[1].unwrap();
                        garage.store(car, 0).unwrap();
                        assert!(stored.insert(car));
                    }
                    assert_eq!(garage.stored(), stored);
                    parked = garage.buy(102).unwrap().snapshot.garage.unwrap().0[1];
                }
                ("When", "the player tries to store another secondary car") => {
                    assert_eq!(
                        garage.store(parked.unwrap(), 0),
                        Err(Error::Rejected(Reason::Full))
                    );
                }
                ("Then", "that car stays in its slot and the warehouse count stays at 100") => {
                    assert_eq!(garage.snapshot().garage.unwrap().0[1], parked);
                    assert_eq!(garage.stored(), stored);
                    assert_eq!(stored.len(), 100);
                }
                ("When", "the player swaps the car for one already in the warehouse") => {
                    garage.take(*stored.first().unwrap(), 0, parked).unwrap();
                }
                ("Then", "the two cars exchange places and the warehouse still holds 100 cars") => {
                    assert_eq!(garage.snapshot().garage.unwrap().0[1], stored.pop_first());
                    assert!(stored.insert(parked.unwrap()));
                    assert_eq!(garage.stored(), stored);
                    assert_eq!(stored.len(), 100);
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: GAR-WHS-006
// Spec: GAR-WHS-006
#[test]
fn executes_gar_whs_006() {
    let garage = Garage::new(u32::MAX);
    let mut before = None;
    let mut other = None;
    let active = id(10);
    feature_steps::run(
        WAREHOUSE,
        "GAR-WHS-006",
        || (),
        |_, keyword, step| {
            match (keyword, step) {
                ("Given", "the player has an active car and another owned garage car") => {
                    let snapshot = garage.buy(2).unwrap().snapshot;
                    assert_eq!(snapshot.garage.unwrap().0[0], Some(active));
                    other = snapshot.garage.unwrap().0[1];
                    before = Some(snapshot);
                }
                ("When", "the player attempts to store or sell the active car") => {
                    assert_eq!(
                        garage.store(active, 0),
                        Err(Error::Rejected(Reason::Primary))
                    );
                    assert_eq!(
                        garage.sell(3, active).unwrap_err(),
                        Error::Rejected(Reason::Primary)
                    );
                }
                ("Then", "the active car stays in the garage and the balance stays the same") => {
                    assert_eq!(&garage.snapshot(), before.as_ref().unwrap());
                }
                ("When", "the player selects the other garage car") => {
                    select(
                        &garage.repo,
                        who(1),
                        &garage.catalog,
                        other.unwrap().get(),
                        active.get(),
                        Timestamp(6),
                    )
                    .unwrap();
                }
                (
                    "Then",
                    "the former active car occupies a secondary slot eligible for storage or sale",
                ) => {
                    assert_eq!(
                        garage.snapshot().garage.unwrap().0[..2],
                        [other, Some(active)]
                    );
                    garage.store(active, 0).unwrap();
                    garage.take(active, 0, None).unwrap();
                    let sold = garage.sell(4, active).unwrap();
                    assert_eq!(
                        sold.snapshot.garage.unwrap().0,
                        [other, None, None, None, None]
                    );
                    assert!(!sold.snapshot.items.contains_key(&active));
                }
                _ => return false,
            }
            true
        },
    );
}
