// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use nfs_content::messages::unlocks::{Delivery, Notification, Trigger};
use nfs_services::persistent::key;
use nfs_storage::{InventoryRepository, Timestamp};
use nfs_world::participants::HostRpc;
fn delivery() -> Delivery {
    Delivery {
        notifications: vec![
            Notification {
                hash: 17,
                manager: 4,
                delay: std::time::Duration::from_millis(2500),
                trigger: Trigger::Part {
                    include: false,
                    ids: BTreeSet::new(),
                },
            },
            Notification {
                hash: 18,
                manager: 4,
                delay: std::time::Duration::from_secs(5),
                trigger: Trigger::Categories { mask: 4 },
            },
        ],
        controller: [1; 16],
        parts: vec![],
        dynamic_manager: 4,
        dynamic_capacity: 7,
    }
}
#[test]
fn committed_signal_replaces_delay_but_property_change_does_not_and_ready_waits() {
    let content = delivery();
    let mut state = State::default();
    let first = Pending {
        hash: 17,
        signal: 5,
        part: Some(100),
        order: 0,
    };
    state.advance(&content, &[first], 1000).unwrap();
    state
        .advance(
            &content,
            &[Pending {
                part: Some(200),
                ..first
            }],
            2000,
        )
        .unwrap();
    assert!(state.ready.is_empty());
    state.advance(&content, &[first], 3500).unwrap();
    assert_eq!(state.ready, [(17, 5)]);
    state.advance(&content, &[first], 20_000).unwrap();
    assert_eq!(
        state.ready,
        [(17, 5)],
        "downstream pressure does not drop or repeat a ready intent"
    );
    let replacement = Pending { signal: 7, ..first };
    state.advance(&content, &[replacement], 20_001).unwrap();
    assert!(state.ready.is_empty());
    state.advance(&content, &[replacement], 22_501).unwrap();
    assert_eq!(state.ready, [(17, 7)]);
    state.advance(&content, &[], 22_502).unwrap();
    assert!(state.ready.is_empty());
    assert!(state.advance(&content, &[], 22_501).is_err());
}

#[test]
fn independent_senders_keep_order_and_fresh_session_restarts_pending_delay() {
    let content = delivery();
    let rows = [
        Pending {
            hash: 17,
            signal: 5,
            part: Some(100),
            order: 0,
        },
        Pending {
            hash: 18,
            signal: 5,
            part: None,
            order: 1,
        },
    ];
    let mut old = State::default();
    old.advance(&content, &rows, 10_000).unwrap();
    old.advance(&content, &rows, 12_000).unwrap();
    let mut restarted = State::default();
    restarted.advance(&content, &rows, 50).unwrap();
    restarted.advance(&content, &rows, 2550).unwrap();
    assert_eq!(restarted.ready, [(17, 5)]);
    restarted.advance(&content, &rows, 5050).unwrap();
    assert_eq!(restarted.ready, [(17, 5), (18, 5)]);
    assert!(
        old.ready.is_empty(),
        "session/account timer instances are isolated"
    );
}

/// E1026 flow 9 levels 2-6: both messages of a level leave 6.5-6.8 s after
/// the credit, in one row; at a two-item level the category message comes
/// first, at a one-item level the part message.
#[test]
fn one_commit_schedules_its_rules_in_event_order_and_delivers_them_together() {
    let mut content = delivery();
    for notification in &mut content.notifications {
        notification.delay = std::time::Duration::from_millis(6500);
    }
    let level = |part_order, category_order| {
        [
            Pending {
                hash: 17,
                signal: 5,
                part: Some(100),
                order: part_order,
            },
            Pending {
                hash: 18,
                signal: 5,
                part: None,
                order: category_order,
            },
        ]
    };
    for (rows, expected) in [
        // Two parts: part, controller, part again.
        (level(2, 1), [(18, 5), (17, 5)]),
        // One part: part, controller.
        (level(0, 1), [(17, 5), (18, 5)]),
    ] {
        for start in [1000, 50] {
            // A fresh state is a restart: the full delay runs again.
            let mut state = State::default();
            state.advance(&content, &rows, start).unwrap();
            state.advance(&content, &rows, start + 6499).unwrap();
            assert!(state.ready.is_empty());
            assert_eq!(state.due(), None);
            state.advance(&content, &rows, start + 6500).unwrap();
            assert_eq!(state.ready, expected);
            // Both rows leave in one job, once.
            assert_eq!(state.due(), Some(expected.to_vec()));
            assert_eq!(state.due(), None);
            // A failed job releases its rows for the next attempt.
            for (hash, signal) in expected {
                state.failed(hash, signal);
            }
            assert_eq!(state.due(), Some(expected.to_vec()));
        }
    }
}

struct Failable {
    inner: nfs_storage::MemoryRepository,
    fail: std::sync::atomic::AtomicBool,
}
impl InventoryRepository for Failable {
    fn open(&self, a: nfs_storage::AccountId) -> Result<nfs_storage::Snapshot, nfs_storage::Error> {
        self.inner.open(a)
    }
    fn snapshot(
        &self,
        a: nfs_storage::AccountId,
    ) -> Result<nfs_storage::Snapshot, nfs_storage::Error> {
        self.inner.snapshot(a)
    }
    fn receipt(
        &self,
        a: nfs_storage::AccountId,
        id: u64,
    ) -> Result<Option<nfs_storage::Applied>, nfs_storage::Error> {
        self.inner.receipt(a, id)
    }
    fn apply_with_note(
        &self,
        a: nfs_storage::AccountId,
        b: &nfs_storage::Batch,
        note: Option<i64>,
        now: Timestamp,
    ) -> Result<nfs_storage::Applied, nfs_storage::Error> {
        if self.fail.load(std::sync::atomic::Ordering::SeqCst) {
            Err(nfs_storage::Error::Storage)
        } else {
            self.inner.apply_with_note(a, b, note, now)
        }
    }
}

fn intent(
    repo: &dyn InventoryRepository,
    account: nfs_storage::AccountId,
    part: u32,
    previous_signal: Option<u64>,
) -> u64 {
    use nfs_storage::tables::{Table, Value};
    let snapshot = repo.snapshot(account).unwrap();
    let signal = previous_signal.unwrap_or(snapshot.generation + 1);
    let table = Table {
        rows: [(
            17,
            [
                (key("Version"), Value::Int(1)),
                (key("Signal"), Value::String(signal.to_string())),
                (key("Kind"), Value::Int(1)),
                (key("Part"), Value::Int(part as i32)),
            ]
            .into(),
        )]
        .into(),
    };
    repo.apply(
        account,
        &nfs_storage::Batch {
            id: 10_000 + snapshot.generation,
            expected_generation: snapshot.generation,
            ops: vec![nfs_storage::Op::SetTable(
                key(nfs_services::messages::unlocks::TABLE),
                table,
            )],
        },
        Timestamp(10),
    )
    .unwrap();
    signal
}

/// E1026 flow 9 (269.798 / 269.891 / 276.593 s, 809.698 / 809.698 /
/// 816.293 s): a story objective's completion state goes out first, its
/// part offer's Items notification in the same or the next frame, and the
/// part's `unlockmessage` follows its delay. The account already owns the
/// part installed on its car, as every starter car does with the story
/// ExhaustManifold (E1026 career start 497.921 s); that copy does not
/// suppress the message. Driven through the connection's Items exchanges.
#[tokio::test]
async fn a_completion_announces_its_state_before_its_offer_and_the_part_message_follows() {
    use crate::net::players::prologue::tests::setup;
    use nfs_content::messages::{Catalog, Managers, Message};
    use nfs_world::items::{Definition, DefinitionClass, DefinitionFlags, Derived, Layout};
    use std::sync::Arc;
    const PART: u32 = 0x401c_0c8e;
    let (mut listener, participant, _) = setup();
    let (repository, account, _) = crate::progression::tests::local();
    let repository = Arc::new(repository);
    let definition = |class, buy_price, sell_price, quantity, derived| Definition {
        class,
        buy_price,
        sell_price,
        quantity,
        ownership_level: nfs_world::items::OwnershipLevel::Claimable,
        flags: DefinitionFlags {
            requires_owner: class != DefinitionClass::RaceVehicleItemData,
            uses_scope: class == DefinitionClass::RaceVehicleItemData,
            ..Default::default()
        },
        sub_items: vec![],
        additional_items: vec![],
        default_derived: Some(derived),
    };
    let catalog = Arc::new(
        nfs_world::items::InventoryCatalog::new(
            [
                (
                    [7; 16],
                    definition(
                        DefinitionClass::CylinderHeadsItemData,
                        960,
                        624,
                        1,
                        Derived::Empty,
                    ),
                ),
                (
                    [9; 16],
                    definition(
                        DefinitionClass::RaceVehicleItemData,
                        100,
                        50,
                        u32::MAX,
                        Derived::decode(Layout::RaceVehicle, &[0; 68]).unwrap(),
                    ),
                ),
            ],
            vec![],
        )
        .unwrap(),
    );
    let unlocks = nfs_services::item_unlocks::Policy::new(&catalog, [])
        .unwrap()
        .with_story(&catalog, [(30, [7; 16])])
        .unwrap();
    let offers = nfs_services::purchase::Offers::new([[7; 16]])
        .unwrap()
        .with_vehicle_scopes(&catalog, [])
        .unwrap()
        .with_part_policy(&catalog, [], [([7; 16], 0)])
        .unwrap()
        .with_item_unlocks(unlocks)
        .unwrap();
    let mut plan = delivery();
    plan.notifications.truncate(1);
    plan.notifications[0].delay = std::time::Duration::from_millis(6500);
    plan.parts = vec![nfs_content::messages::unlocks::Part {
        definition: [7; 16],
        id: PART,
    }];
    let messages = crate::messages::Content {
        catalog: Catalog::new(
            3,
            vec![(
                ("constructed/17".into(), 0),
                Message {
                    name: "constructed/17".into(),
                    hash: 17,
                    flat: 10,
                    persisted: true,
                },
            )],
        )
        .unwrap(),
        managers: Managers {
            scene_key: 909,
            normal: 3,
            underground: 4,
        },
        licensed: vec![],
        active: vec![],
        power: vec![],
        result: vec![],
        unlocks: None,
        unrestored: Default::default(),
        chapters: Default::default(),
        reminders: vec![],
        out_driving: vec![],
    }
    .with_unlocks(plan)
    .unwrap();
    let progression = Arc::new(
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_messages(messages),
    );
    let mut definition = crate::progression::tests::table_definition();
    for table in definition["tables"].as_array_mut().unwrap() {
        let columns = match table["name"].as_str().unwrap() {
            "DynamicMessage" => vec!["Asset", "Read", "Data"],
            "StaticMessage" => vec!["Asset", "Read"],
            "UgStaticMessages" => vec!["MessageHash", "Read"],
            _ => continue,
        };
        table["columns"] = serde_json::json!(columns.into_iter().map(|name| serde_json::json!({"name":name,"key":key(name),"value_type":if name == "Data" {"string"} else {"int"},"default":if name == "Data" {""} else {"0"}})).collect::<Vec<_>>());
    }
    let tables = Arc::new(crate::persistent::Catalog::from_json(&definition).unwrap());
    let profile = crate::net::items::Service::new(repository.clone(), catalog)
        .with_persistent(tables.clone())
        .with_purchase_offers(offers)
        .bind(account)
        .with_unlock_notifications(
            nfs_services::messages::unlocks::Policy::new(
                None,
                [([7; 16], PART)].into(),
                [(
                    17,
                    nfs_services::messages::unlocks::Trigger::Part {
                        include: false,
                        ids: BTreeSet::new(),
                    },
                )]
                .into(),
            )
            .unwrap(),
        )
        .unwrap();
    let mut request = Request {
        participant,
        player_index: 6,
        progression: progression.clone(),
        action: Action::Complete { objective: 10 },
    };
    for objective in [10, 20] {
        request.action = Action::Complete { objective };
        profile
            .story_for_test(&request, Timestamp(9))
            .await
            .unwrap();
    }
    // The starter car with its stock copy of the part installed.
    let snapshot = repository.snapshot(account).unwrap();
    let car = nfs_storage::ItemId::new(900).unwrap();
    let stock = nfs_storage::ItemId::new(901).unwrap();
    let record = |id, definition, owner, children: Vec<_>, derived| nfs_storage::ItemRecord {
        id,
        definition: nfs_storage::DefinitionGuid(definition),
        owner,
        state: nfs_world::items::OWNED,
        buy_price: 960,
        sell_price: 624,
        default_items: children.clone(),
        sub_items: children,
        derived,
    };
    repository
        .apply(
            account,
            &nfs_storage::Batch {
                id: 77,
                expected_generation: snapshot.generation,
                ops: vec![
                    nfs_storage::Op::Insert(record(car, [9; 16], None, vec![stock], vec![0; 68])),
                    nfs_storage::Op::Insert(record(stock, [7; 16], Some(car), vec![], vec![])),
                ],
            },
            Timestamp(9),
        )
        .unwrap();
    listener.progression = Some(progression.clone());
    listener.persistent = Some(Arc::new(
        tables.view(&repository.snapshot(account).unwrap()).unwrap(),
    ));
    let restored = progression
        .catalog
        .restore(listener.persistent.as_ref().unwrap(), progression.settings)
        .unwrap();
    let scene = listener.players.objects().scene(909).unwrap();
    for branch in [
        crate::progression::Branch::Intro,
        crate::progression::Branch::Main,
    ] {
        let creation = progression
            .construction
            .build(
                branch,
                restored.branch(branch),
                participant,
                scene,
                |_, _| {
                    Some(crate::progression::entities::SceneEndpoint {
                        ghost: scene,
                        selector: 1,
                    })
                },
            )
            .unwrap();
        listener
            .players
            .spawn_entities(vec![creation], progression.construction.content())
            .unwrap();
    }
    listener
        .advance_unlock_notifications(listener.world_ms)
        .unwrap();
    let before = listener.persistent.as_ref().unwrap().generation();
    request.action = Action::Complete { objective: 30 };
    listener.story_pending.push_back(request);
    let mut exchanges = crate::net::items::Exchanges::new(Some(profile), 7);
    exchanges.start(&mut listener, 0, Timestamp(10));
    assert!(exchanges.completed(&mut listener).await);
    // Committed, not yet announced: the offer waits for the world state.
    assert_eq!(listener.persistent.as_ref().unwrap().generation(), before);
    assert_eq!(exchanges.queued_items(), 0);
    exchanges.start(&mut listener, 50, Timestamp(10));
    let announced = listener.persistent.as_ref().unwrap().generation();
    assert!(announced > before);
    assert!(
        progression
            .catalog
            .story_policy(progression.settings)
            .objective(&repository.snapshot(account).unwrap(), 30)
            .unwrap()
            .completed
    );
    assert_eq!(exchanges.queued_items(), 1);
    // The part's message intent rides the completion and expires after its
    // delay, counted from the announced commit.
    listener
        .advance_unlock_notifications(listener.world_ms)
        .unwrap();
    listener.world_ms += 6400;
    listener
        .advance_unlock_notifications(listener.world_ms)
        .unwrap();
    assert!(listener.take_story().is_none());
    listener.world_ms += 100;
    listener
        .advance_unlock_notifications(listener.world_ms)
        .unwrap();
    assert_eq!(
        listener.take_story().unwrap().action,
        Action::UnlockMessage {
            rows: vec![(17, announced)]
        }
    );
}

#[tokio::test]
async fn worker_delivery_waits_for_commit_and_capacity_then_restores_and_reads_the_first_delivery()
{
    use crate::net::players::prologue::tests::setup;
    use nfs_content::messages::{Catalog, Managers, Message};
    use nfs_world::game_mode::Arguments;
    use std::sync::{Arc, atomic::Ordering};
    let (mut listener, participant, _) = setup();
    let (repository, account, _) = crate::progression::tests::local();
    let repository = Arc::new(Failable {
        inner: repository,
        fail: std::sync::atomic::AtomicBool::new(false),
    });
    let mut plan = delivery();
    plan.parts = vec![
        nfs_content::messages::unlocks::Part {
            definition: [2; 16],
            id: 100,
        },
        nfs_content::messages::unlocks::Part {
            definition: [3; 16],
            id: 200,
        },
    ];
    let messages = crate::messages::Content {
        catalog: Catalog::new(
            3,
            [17, 18]
                .into_iter()
                .enumerate()
                .map(|(i, hash)| {
                    (
                        (format!("constructed/{hash}"), 0),
                        Message {
                            name: format!("constructed/{hash}"),
                            hash,
                            flat: 10 + i as u16,
                            persisted: true,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
        managers: Managers {
            scene_key: 909,
            normal: 3,
            underground: 4,
        },
        licensed: vec![],
        active: vec![],
        power: vec![],
        result: vec![],
        unlocks: None,
        unrestored: Default::default(),
        chapters: Default::default(),
        reminders: vec![],
        out_driving: vec![],
    }
    .with_unlocks(plan)
    .unwrap();
    let progression = Arc::new(
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_messages(messages.clone()),
    );
    let mut definition = crate::progression::tests::table_definition();
    for table in definition["tables"].as_array_mut().unwrap() {
        let columns = match table["name"].as_str().unwrap() {
            "DynamicMessage" => vec!["Asset", "Read", "Data"],
            "StaticMessage" => vec!["Asset", "Read"],
            "UgStaticMessages" => vec!["MessageHash", "Read"],
            _ => continue,
        };
        table["columns"] = serde_json::json!(columns.into_iter().map(|name| serde_json::json!({"name":name,"key":key(name),"value_type":if name == "Data" {"string"} else {"int"},"default":if name == "Data" {""} else {"0"}})).collect::<Vec<_>>());
    }
    let tables = Arc::new(crate::persistent::Catalog::from_json(&definition).unwrap());
    let profile = crate::net::items::Service::new(
        repository.clone(),
        Arc::new(nfs_world::items::InventoryCatalog::new([], vec![]).unwrap()),
    )
    .with_persistent(tables.clone())
    .bind(account);
    let signal = intent(repository.as_ref(), account, 100, None);
    listener.progression = Some(progression.clone());
    listener.persistent = Some(Arc::new(
        tables.view(&repository.snapshot(account).unwrap()).unwrap(),
    ));
    let restored = progression
        .catalog
        .restore(listener.persistent.as_ref().unwrap(), progression.settings)
        .unwrap();
    let scene = listener.players.objects().scene(909).unwrap();
    for branch in [
        crate::progression::Branch::Intro,
        crate::progression::Branch::Main,
    ] {
        let creation = progression
            .construction
            .build(
                branch,
                restored.branch(branch),
                participant,
                scene,
                |_, _| {
                    Some(crate::progression::entities::SceneEndpoint {
                        ghost: scene,
                        selector: 1,
                    })
                },
            )
            .unwrap();
        listener
            .players
            .spawn_entities(vec![creation], progression.construction.content())
            .unwrap();
    }
    let dummy = Request {
        participant,
        player_index: 0,
        progression: progression.clone(),
        action: Action::UnlockMessage {
            rows: vec![(17, signal)],
        },
    };
    listener
        .advance_unlock_notifications(listener.world_ms)
        .unwrap();
    listener.story_pending = VecDeque::from(vec![dummy; MAX_PENDING]);
    listener.world_ms += 2500;
    listener
        .advance_unlock_notifications(listener.world_ms)
        .unwrap();
    assert_eq!(listener.story_pending.len(), MAX_PENDING);
    assert!(listener.unlock_notifications.queued.is_empty());
    listener.story_pending.clear();
    listener
        .advance_unlock_notifications(listener.world_ms)
        .unwrap();
    let request = listener.take_story().unwrap();
    assert_eq!(
        request.action,
        Action::UnlockMessage {
            rows: vec![(17, signal)]
        }
    );
    let before = repository.snapshot(account).unwrap();
    repository.fail.store(true, Ordering::SeqCst);
    assert!(
        profile
            .story_for_test(&request, Timestamp(11))
            .await
            .is_err()
    );
    assert_eq!(repository.snapshot(account).unwrap(), before);
    listener.story_failed(&request);
    repository.fail.store(false, Ordering::SeqCst);
    listener
        .advance_unlock_notifications(listener.world_ms)
        .unwrap();
    assert_eq!(listener.take_story().unwrap().action, request.action);
    // The attachment is sampled from the worker's current account snapshot.
    intent(repository.as_ref(), account, 200, Some(signal));
    let committed = profile
        .story_for_test(&request, Timestamp(12))
        .await
        .unwrap();
    let old_generation = listener.persistent.as_ref().unwrap().generation();
    let filler = messages
        .added(
            listener.players.objects(),
            crate::messages::Manager::Underground,
            18,
        )
        .unwrap();
    listener.outbound.rpcs.clear();
    listener
        .outbound
        .resize_rpcs(nfs_world::session::MAX_RPC_QUEUE, filler);
    assert_eq!(
        listener.story_committed(&request, committed.clone()),
        Err(replication::Error::Bound)
    );
    assert_eq!(
        listener.persistent.as_ref().unwrap().generation(),
        old_generation
    );
    assert!(
        listener
            .unlock_notifications
            .first
            .as_ref()
            .unwrap()
            .is_empty()
    );
    listener.outbound.rpcs.clear();
    listener
        .story_committed(&request, committed.clone())
        .unwrap();
    let parts = |listener: &PlayerListener| {
        listener
            .outbound
            .rpcs
            .iter()
            .filter_map(|r| match r {
                HostRpc::GameMode(c) if c.method == 2 => match c.arguments {
                    Arguments::CarPartMessage { part, .. } => Some(part.item_data_id),
                    _ => None,
                },
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(parts(&listener), [200]);
    listener.story_committed(&request, committed).unwrap();
    let retry = profile
        .story_for_test(&request, Timestamp(13))
        .await
        .unwrap();
    listener.story_committed(&request, retry).unwrap();
    assert_eq!(parts(&listener), [200]);
    let first = listener
        .unlock_notifications
        .first(17, &messages, listener.persistent.as_ref().unwrap())
        .unwrap()
        .unwrap();
    let mut read = request.clone();
    read.action = Action::DynamicMessageRead {
        identity: first.clone(),
        read: true,
    };
    let committed = profile.story_for_test(&read, Timestamp(14)).await.unwrap();
    listener.story_committed(&read, committed).unwrap();
    let second_signal = intent(repository.as_ref(), account, 100, None);
    let mut second = request.clone();
    second.action = Action::UnlockMessage {
        rows: vec![(17, second_signal)],
    };
    let committed = profile
        .story_for_test(&second, Timestamp(15))
        .await
        .unwrap();
    listener.story_committed(&second, committed).unwrap();
    assert_eq!(parts(&listener), [200, 100]);
    assert_eq!(
        listener
            .unlock_notifications
            .first(17, &messages, listener.persistent.as_ref().unwrap())
            .unwrap()
            .unwrap(),
        first
    );
    read.action = Action::DynamicMessageRead {
        identity: first,
        read: false,
    };
    let committed = profile.story_for_test(&read, Timestamp(16)).await.unwrap();
    listener.story_committed(&read, committed).unwrap();
    let saved = repository.snapshot(account).unwrap();
    let loaded = tables.view(&saved).unwrap();
    let dynamic = messages.dynamic_rows(&loaded).unwrap();
    assert_eq!(
        dynamic.iter().map(|r| r.read).collect::<Vec<_>>(),
        [false, false]
    );
    let replay = messages
        .session_start(listener.players.objects(), &[], &[], &dynamic)
        .unwrap();
    assert!(matches!(replay.last(), Some(HostRpc::GameMode(c)) if c.method == 1));
    let restored: Vec<_> = replay
        .iter()
        .filter_map(|r| match r {
            HostRpc::GameMode(c) => match c.arguments {
                Arguments::CarPartMessage { part, .. } => {
                    assert_eq!(c.method, 0);
                    Some(part.item_data_id)
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(restored, [200, 100]);
    let (mut restarted, _, _) = setup();
    restarted.progression = Some(progression);
    restarted.persistent = Some(Arc::new(loaded));
    restarted
        .advance_unlock_notifications(restarted.world_ms)
        .unwrap();
    restarted
        .advance_unlock_notifications(restarted.world_ms + 60_000)
        .unwrap();
    assert!(restarted.take_story().is_none());
    assert_eq!(repository.snapshot(account).unwrap(), saved);
}
