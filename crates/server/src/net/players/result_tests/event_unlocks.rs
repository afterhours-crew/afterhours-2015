// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A part unlocked by an event payout reaches the shop in the same session.
//! E925 (live): a part granted by a level-up appeared in the shop only after
//! the next inventory load, which the client makes once per session. E926
//! (official level-up): the host pushes every new record in its own Items
//! change notification, then the category controller update; E927 validated
//! that for driving-score credits. An event completion commits through the
//! same account worker, so its level-up must be announced the same way and
//! the part must be buyable without another load.
use super::*;
use nfs_world::items::{
    self, ChangeNotification, Definition, DefinitionClass, DefinitionFlags, Derived,
    InventoryCatalog, Layout, OwnershipLevel, PurchaseRequest, PurchaseSelection,
};

const CAR: [u8; 16] = [1; 16];
const PART: [u8; 16] = [2; 16];
/// Constructed: the part's minimum REP equals the level-2 threshold.
const LEVEL_2: i32 = 5000;

fn inventory() -> Arc<InventoryCatalog> {
    let part = Definition {
        class: DefinitionClass::ForcedInductionItemData,
        buy_price: 19,
        sell_price: 9,
        quantity: 1,
        ownership_level: OwnershipLevel::Claimable,
        flags: DefinitionFlags {
            requires_owner: true,
            ..Default::default()
        },
        sub_items: vec![],
        additional_items: vec![],
        default_derived: Some(Derived::Empty),
    };
    let car = Definition {
        class: DefinitionClass::RaceVehicleItemData,
        flags: DefinitionFlags::default(),
        ownership_level: OwnershipLevel::Owned,
        default_derived: Some(Derived::decode(Layout::RaceVehicle, &[0; 68]).unwrap()),
        ..part.clone()
    };
    Arc::new(InventoryCatalog::new([(CAR, car), (PART, part)], vec![CAR]).unwrap())
}

fn offers(inventory: &InventoryCatalog) -> nfs_services::purchase::Offers {
    nfs_services::purchase::Offers::new([PART])
        .unwrap()
        .with_vehicle_scopes(inventory, [(CAR, vec![PART])])
        .unwrap()
        .with_part_policy(inventory, [], [(PART, LEVEL_2)])
        .unwrap()
        .with_item_unlocks(
            nfs_services::item_unlocks::Policy::new(inventory, [(PART, LEVEL_2)]).unwrap(),
        )
        .unwrap()
}

fn content() -> crate::event_logic::Content {
    let mut event = crate::event_logic::tests::event();
    event.rewards = nfs_content::events::Rewards {
        cash: 2000,
        rep: 9000,
    };
    event.placement_rewards = Some([event.rewards; 4]);
    crate::event_logic::Content::new(
        event,
        "SpeedWall_SprintRace".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap()
}

#[tokio::test]
async fn an_event_level_up_announces_its_part_and_the_part_is_buyable_without_a_load() {
    let (mut listener, participant, _) = prologue::tests::setup();
    listener.logic = Some(Arc::new(
        crate::garage_logic::GarageLogic::from_json_with_reputation(
            &crate::garage_logic::tests::presentation_json(),
            Some(Thresholds::new(vec![0, LEVEL_2, 25000]).unwrap()),
        )
        .unwrap(),
    ));
    let repository = Arc::new(MemoryRepository::new());
    let account = AccountId::from_owned_config([81; 16]).unwrap();
    let inventory = inventory();
    let tables = tables();
    // The session's one inventory load, before the race.
    let loaded =
        nfs_services::inventory::load(repository.as_ref(), account, &inventory, 1, Timestamp(1))
            .unwrap();
    let loaded = tables
        .ensure_loaded(repository.as_ref(), account, loaded, Timestamp(2))
        .unwrap()
        .0;
    let before = nfs_services::inventory::collection(&loaded, inventory.bindings()).unwrap();
    assert!(before.items.values().all(|i| i.definition != PART));
    let car = before
        .items
        .values()
        .find(|i| i.definition == CAR)
        .unwrap()
        .id;
    let offers = offers(&inventory);
    let profile = Service::new(repository.clone(), inventory.clone())
        .with_persistent(tables)
        .with_purchase_offers(offers.clone())
        .bind(account);
    let finish = crate::event_logic::Finish {
        race_ms: 147_062,
        position: 1,
        participants: 4,
        score: None,
    };
    let award = listener
        .event_completion(&content(), participant, 1, finish, 0, None)
        .unwrap()
        .unwrap();
    let index = award
        .player_index
        .expect("the owned driver has a runtime index");
    let credited = profile
        .credit_for_test(&award, Timestamp(10))
        .await
        .unwrap();
    // The level-up's part is announced in its own change notification, so
    // the client's shop holds it without another inventory load.
    assert_eq!(credited.unannounced, 0);
    let announced: Vec<_> = credited
        .notifications
        .iter()
        .filter_map(|bytes| ChangeNotification::decode(bytes, inventory.bindings()).ok())
        .inspect(|change| assert_eq!(change.player_index, index))
        .flat_map(|change| change.added.items.into_values())
        .collect();
    assert_eq!(announced.len(), 1, "{announced:?}");
    assert_eq!(announced[0].definition, PART);
    assert_eq!(announced[0].state, items::PURCHASABLE);
    // The purchase that follows in the same session is accepted.
    let bought = nfs_services::purchase::buy(
        repository.as_ref(),
        account,
        &inventory,
        &offers,
        &PurchaseRequest {
            sequence: 3,
            owner: car,
            selection: PurchaseSelection::Definitions(vec![PART]),
        },
        Timestamp(11),
    )
    .unwrap();
    assert!(
        bought
            .items
            .items
            .values()
            .any(|i| i.definition == PART && i.owner == car)
    );
    // A repeat of the event pays again but unlocks nothing new: nothing to
    // announce and nothing left for the next load.
    let repeat = listener
        .event_completion(&content(), participant, 2, finish, 0, None)
        .unwrap()
        .unwrap();
    let again = profile
        .credit_for_test(&repeat, Timestamp(12))
        .await
        .unwrap();
    assert!(!again.replayed);
    assert_eq!(again.unannounced, 0);
    assert!(again.notifications.is_empty());
}
