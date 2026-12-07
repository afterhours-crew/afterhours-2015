// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::super::AwardRequest;
use super::{Drive, Sample, Scores, feature_steps};
use crate::net::items::Service;
use nfs_services::{
    bank::Balance,
    equipment, fresh_account, inventory,
    item_content::ItemContent,
    persistent, purchase,
    reputation::{self, Field, Thresholds},
};
use nfs_storage::{AccountId, InventoryRepository, SqliteRepository, Timestamp};
use nfs_world::items::{
    self, Collection, DefinitionClass, Guid, PurchaseRequest, PurchaseSelection,
};
use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
};

struct Catalogs {
    items: ItemContent,
    tables: persistent::Catalog,
    thresholds: Thresholds,
    progression: nfs_content::progression::Content,
}

fn catalogs() -> &'static Catalogs {
    static DATA: OnceLock<Catalogs> = OnceLock::new();
    DATA.get_or_init(|| {
        let game =
            nfs_content::installed_fixture::game_dir().expect("requires AFTERHOURS_GAME_DIR");
        let cache = std::env::var_os("AFTERHOURS_CONTENT_CACHE")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("afterhours-installed-content"));
        let generated = crate::install_content::resolve(
            std::path::Path::new(""),
            &game,
            Some(&cache),
            &Default::default(),
        )
        .unwrap();
        Catalogs {
            items: ItemContent::load(&generated.item_content).unwrap(),
            tables: persistent::Catalog::load(&generated.persistent_content).unwrap(),
            thresholds: Thresholds::load(&generated.reputation_thresholds).unwrap(),
            progression: nfs_content::progression::Content::load(&generated.progression_content)
                .unwrap(),
        }
    })
}

/// A new post-intro account. Each open gets a new repository handle as it does on restart.
struct Driver {
    dir: PathBuf,
    id: AccountId,
    drive: Drive,
    announced: Vec<items::Item>,
}

impl Drop for Driver {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).unwrap();
    }
}

impl Driver {
    fn new(total: i32) -> Self {
        let c = catalogs();
        let policy = fresh_account::Policy::from_json(&serde_json::json!({
            "format": "nfs-fresh-account-policy", "version": 1,
            "build_sha256": nfs_services::SUPPORTED_BUILD_SHA256, "screenshot_count_max": 20,
            "entitlements": { "scopes": [["test"]], "grants": [] },
        }))
        .unwrap();
        let account = fresh_account::Prepared::new(
            "Spec Driver",
            [23; fresh_account::SEED_BYTES],
            Timestamp(1),
            &policy,
            c.items.inventory().unwrap(),
            &c.tables,
            &c.progression.catalog.post_intro(c.progression.settings),
        )
        .unwrap()
        .with_starting_resources(&c.tables, &c.thresholds, 1, Balance(100_000))
        .unwrap();
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "afterhours-spec-rep-{}-{}-{}",
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        account.publish(&dir).unwrap();
        let driver = Self {
            dir,
            id: account.identity().storage_account(),
            drive: Drive::new(),
            announced: vec![],
        };
        let repo = driver.open();
        let before = repo.snapshot(driver.id).unwrap();
        reputation::set_score_for_operator(
            &repo,
            driver.id,
            &c.tables,
            &c.thresholds,
            before.generation,
            total,
            Timestamp(2),
        )
        .unwrap();
        driver
    }

    fn open(&self) -> SqliteRepository {
        SqliteRepository::open_owned_directory(&self.dir).unwrap()
    }

    fn scores(&self) -> Scores {
        let saved = self.open().snapshot(self.id).unwrap();
        Scores::load(&catalogs().tables.view(&saved).unwrap()).unwrap()
    }

    fn level(&self) -> i32 {
        let c = catalogs();
        let saved = self.open().snapshot(self.id).unwrap();
        let view = c.tables.view(&saved).unwrap();
        let level = c
            .thresholds
            .evaluate(Scores::load(&view).unwrap())
            .get(Field::Level);
        assert_eq!(
            view.stores().get(&(
                persistent::key("RepValuesTable"),
                persistent::key("RepLevel")
            )),
            Some(&level)
        );
        level
    }

    fn commit(&mut self, scores: Scores, id: u64) {
        let c = catalogs();
        let catalog = c.items.inventory().unwrap();
        let profile = Service::new(Arc::new(self.open()), Arc::new(catalog.clone()))
            .with_persistent(Arc::new(c.tables.clone()))
            .with_purchase_offers(c.items.purchase_offers().unwrap().clone())
            .with_category_unlocks(c.items.category_unlocks().unwrap().clone())
            .bind(self.id);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let request = AwardRequest {
            participant: 1,
            credit: scores,
            thresholds: c.thresholds.clone(),
            batch_id: id,
            player_index: Some(0),
            event: None,
            story: None,
            grants: vec![],
            withdrawal: None,
        };
        let credited = runtime
            .block_on(profile.credit_for_test(&request, Timestamp(id)))
            .unwrap();
        assert!(!credited.replayed);
        assert_eq!(credited.total, Some(self.scores().total));
        assert_eq!(credited.unannounced, 0);
        for notification in credited.notifications {
            if let Ok(change) = items::ChangeNotification::decode(&notification, catalog.bindings())
            {
                assert_eq!(change.player_index, 0);
                self.announced.extend(change.added.items.into_values());
            }
        }
    }

    fn drive_to_level(&mut self, level: i32) {
        self.drive.inputs.road = Some(Sample {
            speed_limit: 35.,
            speed_limit_override: None,
            distance_to_segment: 1.,
            speed_metres_per_second: 0.,
            wrong_direction: false,
        });
        for bank in 1..=16 {
            self.drive.straight(300, 30.);
            self.drive.straight(210, 0.);
            let scores = self.drive.bank().expect("drive must bank a real award");
            assert!(scores.speed > 0);
            self.commit(scores, 100 + bank);
            self.drive.awards.clear();
            if self.level() == level {
                return;
            }
        }
        panic!("driving awards failed to reach level {level}");
    }

    fn inventory(&self) -> Collection {
        let c = catalogs();
        let inventory = c.items.inventory().unwrap();
        let reply = inventory::answer_load_with_unlocks(
            &items::Request {
                sequence: 1,
                operation: items::LOAD_INVENTORY,
            }
            .encode(),
            &self.open(),
            self.id,
            inventory,
            1,
            Timestamp(200),
            Some(&c.tables),
            c.items.category_unlocks(),
            c.items.purchase_offers().unwrap().item_unlocks(),
            None,
        )
        .unwrap()
        .unwrap();
        items::Envelope::decode(&reply.bytes)
            .unwrap()
            .collection(inventory.bindings())
            .unwrap()
    }

    fn restart(&mut self) {
        // Drop the per-drive scoring sessions. Read through a freshly opened game/server save.
        self.drive = Drive::new();
        self.inventory();
    }

    fn rewards(&self, class: DefinitionClass, level: u32) -> Vec<Guid> {
        let c = catalogs();
        let threshold = c.thresholds.score_for_level(level).unwrap();
        let inventory = c.items.inventory().unwrap();
        c.items
            .purchase_offers()
            .unwrap()
            .item_unlocks()
            .unwrap()
            .requirements()
            .iter()
            .filter(|(guid, score)| {
                **score == threshold && inventory.bindings().class(guid).unwrap() == class
            })
            .map(|(guid, _)| *guid)
            .collect()
    }

    fn offers(&self, guids: &[Guid]) -> Vec<u64> {
        self.inventory()
            .items
            .values()
            .filter(|item| {
                guids.contains(&item.definition)
                    && item.state == items::PURCHASABLE
                    && item.owner == 0
            })
            .map(|item| item.id)
            .collect()
    }

    fn buy(&self, offer: u64) -> (u64, u64) {
        let c = catalogs();
        let repo = self.open();
        let catalog = c.items.inventory().unwrap();
        let offers = c.items.purchase_offers().unwrap();
        let before = repo.snapshot(self.id).unwrap();
        let collection = inventory::collection(&before, catalog.bindings()).unwrap();
        let slots = before.garage.unwrap();
        let car = slots
            .0
            .into_iter()
            .flatten()
            .map(|id| id.get())
            .find(|id| {
                offers.allows(
                    &collection.items[id].definition,
                    &collection.items[&offer].definition,
                )
            })
            .expect("compatible garage car");
        let bought = purchase::buy(
            &repo,
            self.id,
            catalog,
            offers,
            &PurchaseRequest {
                sequence: 4,
                owner: car,
                selection: PurchaseSelection::Items(vec![offer]),
            },
            Timestamp(300),
        )
        .unwrap();
        assert_eq!(bought.items.roots, [offer]);
        assert_eq!(bought.items.items[&offer].owner, car);
        assert_eq!(bought.items.items[&offer].state, items::OWNED);
        let (mut client, _, _) = crate::net::players::prologue::tests::setup();
        client.inventory = Some(crate::vehicle_content::population::Inventory {
            slots: nfs_world::garage::Slots::new(slots.0.map(|id| id.map(|id| id.get()))).unwrap(),
            items: Arc::new(collection),
        });
        let after = inventory::collection(&bought.snapshot, catalog.bindings()).unwrap();
        let messages = client
            .purchase_notifications(&after, catalog.bindings())
            .unwrap();
        let offers: Vec<_> = messages
            .iter()
            .flat_map(|m| {
                items::ChangeNotification::decode(m, catalog.bindings())
                    .unwrap()
                    .added
                    .items
                    .into_values()
            })
            .filter(|i| {
                i.definition == bought.items.items[&offer].definition
                    && i.state == items::PURCHASABLE
                    && i.owner == 0
            })
            .collect();
        assert_eq!(
            offers.len(),
            1,
            "the replacement must be announced to this garage before another award"
        );
        (car, offer)
    }

    fn fit(&self, car: u64, part: u64) {
        let c = catalogs();
        let repo = self.open();
        let inventory = c.items.inventory().unwrap();
        let before = repo.snapshot(self.id).unwrap();
        let current = inventory::collection(&before, inventory.bindings()).unwrap();
        let edit = equipment::prepare(
            self.id,
            before.generation,
            &current,
            car,
            part,
            inventory,
            c.items.purchase_offers().unwrap(),
        )
        .unwrap();
        let fitted = equipment::commit(&repo, self.id, inventory, &edit, Timestamp(301)).unwrap();
        assert!(
            fitted.items[&nfs_storage::ItemId::new(car).unwrap()]
                .sub_items
                .iter()
                .any(|id| id.get() == part)
        );
    }
}

/// Credit the account with the interpreter's actual bank, then read the saved categories.
pub(super) fn saved_scores(earned: Scores) -> Scores {
    let mut driver = Driver::new(0);
    driver.commit(earned, 101);
    driver.scores()
}

// Executes: REP-LVL-001
// Spec: REP-LVL-001
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_rep_lvl_001() {
    feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/rep/levels.feature"
        )),
        "REP-LVL-001",
        || (Driver::new(9_000), 0),
        |(driver, banked), keyword, step| {
            match (keyword, step) {
                ("Given", "the driver's saved REP is below the next level threshold") => {
                    assert_eq!((driver.scores().total, driver.level()), (9_000, 1));
                    assert_eq!(catalogs().thresholds.score_for_level(2).unwrap(), 10_000);
                }
                ("When", "the driver earns and banks driving REP that crosses the threshold") => {
                    driver.drive_to_level(2)
                }
                ("Then", "the player's REP level advances to the newly earned level") => {
                    *banked = driver.scores().total;
                    assert!(*banked >= 10_000);
                    assert_eq!(driver.level(), 2);
                }
                (
                    "When",
                    "the game and server restart and the player continues with that driver",
                ) => driver.restart(),
                ("Then", "the driver retains the banked REP and the newly earned level") => {
                    assert_eq!((driver.scores().total, driver.level()), (*banked, 2))
                }
                _ => return false,
            }
            true
        },
    );
}

const UNLOCKS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/rep/shop-unlocks.feature"
));

// Executes: REP-UNL-001
// Spec: REP-UNL-001
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_rep_unl_001() {
    feature_steps::run(
        UNLOCKS,
        "REP-UNL-001",
        || (Driver::new(20_950), Vec::new()),
        |(d, tires), keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "a driver just below level 3 has already loaded their garage inventory",
                ) => {
                    assert_eq!(d.level(), 2);
                    *tires = d.rewards(DefinitionClass::TireCompositionItemData, 3);
                    assert_eq!(tires.len(), 2);
                    assert!(d.offers(tires).is_empty());
                }
                ("When", "the driver earns level 3 in free roam and returns to the garage") => {
                    d.drive_to_level(3)
                }
                ("Then", "the level-three tires are available to buy during that session") => {
                    for tire in tires.iter() {
                        assert!(d.announced.iter().any(|i| i.definition == *tire
                            && i.state == items::PURCHASABLE
                            && i.owner == 0));
                    }
                }
                ("Then", "the player can buy and fit one of those tires") => {
                    // Use the live change notification directly without reloading the inventory.
                    let tire = d
                        .announced
                        .iter()
                        .find(|i| tires.contains(&i.definition))
                        .unwrap();
                    let (car, bought) = d.buy(tire.id);
                    d.fit(car, bought);
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: REP-UNL-003
// Spec: REP-UNL-003
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_rep_unl_003() {
    feature_steps::run(
        UNLOCKS,
        "REP-UNL-003",
        || Driver::new(9_900),
        |d, keyword, step| {
            match (keyword, step) {
                ("Given", "the driver has earned level 2 for the first time in free roam") => {
                    assert_eq!(d.level(), 1);
                    d.drive_to_level(2);
                }
                (
                    "When",
                    "the player restarts the game and server and opens the garage parts shop",
                ) => d.restart(),
                ("Then", "the level-two air intake is available to buy and fit") => {
                    let intakes = d.rewards(DefinitionClass::AirFilterItemData, 2);
                    assert_eq!(intakes.len(), 1);
                    let offers = d.offers(&intakes);
                    assert_eq!(offers.len(), 1);
                    let (car, bought) = d.buy(offers[0]);
                    d.fit(car, bought);
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: REP-UNL-004
// Spec: REP-UNL-004
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_rep_unl_004() {
    feature_steps::run(
        UNLOCKS,
        "REP-UNL-004",
        || (Driver::new(21_000), 0, 0, 0),
        |(d, tire, car, replacement), keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "a player who has reached level 3 still has an unpurchased level-three tire offer",
                ) => {
                    assert_eq!(d.level(), 3);
                    *tire = d.offers(&d.rewards(DefinitionClass::TireCompositionItemData, 3))[0];
                }
                ("When", "the player purchases that tire in the garage") => {
                    (*car, _) = d.buy(*tire);
                }
                (
                    "Then",
                    "the purchased tire belongs to the car and another offer for the same tire becomes available before the next REP award",
                ) => {
                    // Inspect the purchase commit itself, before another load could reconcile a missing offer.
                    let c = catalogs().items.inventory().unwrap();
                    let after =
                        inventory::collection(&d.open().snapshot(d.id).unwrap(), c.bindings())
                            .unwrap();
                    let bought = &after.items[tire];
                    assert_eq!((bought.state, bought.owner), (items::OWNED, *car));
                    let fresh: Vec<_> = after
                        .items
                        .values()
                        .filter(|i| {
                            i.definition == bought.definition
                                && i.state == items::PURCHASABLE
                                && i.owner == 0
                        })
                        .collect();
                    assert_eq!(fresh.len(), 1);
                    *replacement = fresh[0].id;
                    assert_ne!(*tire, *replacement);
                    assert_eq!(d.scores().total, 21_000);
                }
                ("When", "the game and server restart") => d.restart(),
                ("Then", "the purchased tire and its replacement offer are both retained") => {
                    let inventory = d.inventory();
                    let bought = &inventory.items[tire];
                    let offer = &inventory.items[replacement];
                    assert_eq!((bought.state, bought.owner), (items::OWNED, *car));
                    assert_eq!(
                        (offer.state, offer.owner, offer.definition),
                        (items::PURCHASABLE, 0, bought.definition)
                    );
                    assert_eq!(d.scores().total, 21_000);
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: REP-UNL-002
// Spec: REP-UNL-002
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_rep_unl_002() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/rep/shop-unlocks.feature"
        )),
        "REP-UNL-002",
        || {
            (
                Driver::new(catalogs().thresholds.score_for_level(61).unwrap() - 1),
                [0; 16],
            )
        },
        |(d, pack), keyword, step| {
            match (keyword, step) {
                ("Given", "the driver is below level 61 and does not own its decal pack") => {
                    assert_eq!(d.level(), 60);
                    let c = catalogs();
                    let inventory = c.items.inventory().unwrap();
                    let score = c.thresholds.score_for_level(61).unwrap();
                    let rewards = c
                        .items
                        .purchase_offers()
                        .unwrap()
                        .item_unlocks()
                        .unwrap()
                        .rewards()
                        .unwrap();
                    let swatches: Vec<_> = rewards
                        .iter()
                        .filter(|(guid, required)| {
                            **required == score
                                && inventory.bindings().class(guid).unwrap()
                                    == DefinitionClass::LiveryDecalSwatchPackItemData
                        })
                        .map(|(guid, _)| *guid)
                        .collect();
                    assert_eq!(
                        swatches.len(),
                        1,
                        "expected the installed level-61 decal pack"
                    );
                    *pack = swatches[0];
                    assert!(d.inventory().items.values().all(|i| i.definition != *pack));
                }
                ("When", "driving REP takes the driver to level 61") => {
                    d.drive_to_level(61);
                }
                (
                    "Then",
                    "the inventory update grants the player the owned level-61 decal pack",
                ) => {
                    assert!(
                        d.announced
                            .iter()
                            .any(|i| i.definition == *pack && i.state == items::OWNED)
                    );
                }
                ("When", "the game and server restart") => {
                    d.restart();
                }
                (
                    "Then",
                    "the player’s reloaded inventory still contains the same owned decal pack",
                ) => {
                    assert_eq!(d.level(), 61);
                    assert_eq!(
                        d.inventory()
                            .items
                            .values()
                            .filter(|i| i.definition == *pack && i.state == items::OWNED)
                            .count(),
                        1
                    );
                }
                _ => return false,
            }
            true
        },
    );
}

mod relay;
