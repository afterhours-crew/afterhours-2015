// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use nfs_content::messages::unlocks::{Delivery, Notification, Trigger};
use nfs_services::persistent::key;
use nfs_storage::{InventoryRepository, Timestamp};
use nfs_world::participants::HostRpc;

mod items_order;
mod pursuit_feedback;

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

/// A connection whose account has completed the intro objectives before
/// `granting` (an objective whose completion offers the story part
/// `0x401c0c8e` with its 6.5 s part message), with both progression roots
/// in its world and the account worker behind its Items exchanges.
struct Offer {
    listener: PlayerListener,
    participant: u16,
    repository: std::sync::Arc<dyn InventoryRepository>,
    account: nfs_storage::AccountId,
    progression: std::sync::Arc<crate::progression::Content>,
    profile: crate::net::items::Profile,
}
impl Offer {
    const PART: u32 = 0x401c_0c8e;
    fn request(&self, objective: u64) -> Request {
        Request {
            participant: self.participant,
            player_index: 6,
            progression: self.progression.clone(),
            action: Action::Complete { objective },
        }
    }
    fn generation(&self) -> u64 {
        self.listener.persistent.as_ref().unwrap().generation()
    }
    fn completed(&self, objective: u64) -> bool {
        self.progression
            .catalog
            .story_policy(self.progression.settings)
            .objective(&self.repository.snapshot(self.account).unwrap(), objective)
            .unwrap()
            .completed
    }
    /// The account's ownerless purchasable copies of the offered part.
    fn offers(&self) -> usize {
        self.repository
            .snapshot(self.account)
            .unwrap()
            .items
            .values()
            .filter(|r| {
                r.definition == nfs_storage::DefinitionGuid([7; 16])
                    && r.owner.is_none()
                    && r.state == nfs_world::items::PURCHASABLE
            })
            .count()
    }
}
async fn offer(granting: u64) -> Offer {
    offer_with(granting, None, None).await
}

async fn offer_with(
    granting: u64,
    progression: Option<crate::progression::Content>,
    solo_account_dir: Option<&std::path::Path>,
) -> Offer {
    use crate::net::players::prologue::tests::setup_world;
    use nfs_content::messages::{Catalog, Managers, Message};
    use nfs_world::items::{Definition, DefinitionClass, DefinitionFlags, Derived, Layout};
    use std::sync::Arc;
    let (mut listener, participant, _) = setup_world(solo_account_dir.is_some());
    let (repository, account): (Arc<dyn InventoryRepository>, _) =
        if let Some(dir) = solo_account_dir {
            let (repo, account, _) = crate::progression::tests::local_sqlite(dir);
            (Arc::new(repo), account)
        } else {
            let (repo, account, _) = crate::progression::tests::local();
            (Arc::new(repo), account)
        };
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
        .with_story(&catalog, [(granting, [7; 16])])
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
        id: Offer::PART,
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
        result_latches: vec![],
        won_feedback: vec![],
        result_forks: vec![],
    }
    .with_unlocks(plan)
    .unwrap();
    let progression = Arc::new(progression.unwrap_or_else(|| {
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_messages(messages)
    }));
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
                [([7; 16], Offer::PART)].into(),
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
    for objective in [10, 20].into_iter().filter(|&o| o < granting) {
        request.action = Action::Complete { objective };
        profile
            .story_for_test(&request, Timestamp(9))
            .await
            .unwrap();
    }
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
    Offer {
        listener,
        participant,
        repository,
        account,
        progression,
        profile,
    }
}

/// E1026 flow 9 (269.798 / 269.891 / 276.593 s, 809.698 / 809.698 /
/// 816.293 s): a main story objective's completion state goes out first,
/// its part offer's Items notification in the same or the next frame, and
/// the part's `unlockmessage` follows its delay. Driven through the
/// connection's Items exchanges.
#[tokio::test]
pub(in crate::net::players) async fn a_completion_announces_its_state_before_its_offer_and_the_part_message_follows()
 {
    let mut f = offer(30).await;
    let before = f.generation();
    let request = f.request(30);
    f.listener.story_pending.push_back(request);
    let mut exchanges = crate::net::items::Exchanges::new(Some(f.profile.clone()), 7);
    exchanges.start(&mut f.listener, 0, Timestamp(10));
    assert!(exchanges.completed(&mut f.listener).await);
    // Committed, not yet announced: the offer waits for the world state.
    assert_eq!(f.generation(), before);
    assert_eq!(exchanges.queued_items(), 0);
    exchanges.start(&mut f.listener, 50, Timestamp(10));
    let announced = f.generation();
    assert!(announced > before);
    assert!(f.completed(30));
    assert_eq!(exchanges.queued_items(), 1);
    // The part's message intent rides the completion and expires after its
    // delay, counted from the announced commit.
    f.listener
        .advance_unlock_notifications(f.listener.world_ms)
        .unwrap();
    f.listener.world_ms += 6400;
    f.listener
        .advance_unlock_notifications(f.listener.world_ms)
        .unwrap();
    assert!(f.listener.take_story().is_none());
    f.listener.world_ms += 100;
    f.listener
        .advance_unlock_notifications(f.listener.world_ms)
        .unwrap();
    assert_eq!(
        f.listener.take_story().unwrap().action,
        Action::UnlockMessage {
            rows: vec![(17, announced)]
        }
    );
}

// Spec: AMY-RACE-002 (partly: the server publishes the result-dependent message after objective completion using a constructed race; the Amy variants have replay evidence)
#[tokio::test]
async fn result_feedback_follows_completion_before_the_offer_waits_for_delivery() {
    let mut f = offer(30).await;
    let mut request = f.request(30);
    let manager = crate::messages::Manager::Normal;
    request.action = Action::CompleteWithFeedback {
        objective: 30,
        hash: 17,
        manager,
    };
    let phone = f
        .progression
        .messages
        .as_ref()
        .unwrap()
        .added(f.listener.players.objects(), manager, 17)
        .unwrap();
    let before = f.generation();
    f.listener.outbound.rpcs.clear();
    f.listener.story_pending.push_back(request.clone());
    let mut exchanges = crate::net::items::Exchanges::new(Some(f.profile.clone()), 7);
    exchanges.start(&mut f.listener, 0, Timestamp(10));
    assert!(exchanges.completed(&mut f.listener).await);
    assert!(f.listener.outbound.rpcs.is_empty());
    assert_eq!(exchanges.queued_items(), 0);

    exchanges.start(&mut f.listener, 50, Timestamp(10));
    assert_eq!(f.generation(), before + 1);
    assert!(f.completed(30));
    assert_eq!(f.offers(), 1);
    assert_eq!(exchanges.queued_items(), 1);
    let calls: Vec<_> = f.listener.outbound.rpcs.iter().collect();
    assert!(
        calls
            .windows(2)
            .any(|p| matches!(p[0], HostRpc::Query(q) if q.method == 2) && p[1] == &phone)
    );
    assert_eq!(calls.iter().filter(|&&call| call == &phone).count(), 1);

    let snapshot = f.repository.snapshot(f.account).unwrap();
    let replay = f
        .profile
        .story_for_test(&request, Timestamp(11))
        .await
        .unwrap();
    assert!(replay.notifications.is_empty());
    f.listener.outbound.rpcs.clear();
    f.listener.story_committed(&request, replay).unwrap();
    assert!(f.listener.outbound.rpcs.is_empty());
    assert_eq!(f.repository.snapshot(f.account).unwrap(), snapshot);
}

#[tokio::test]
async fn a_result_on_an_already_completed_objective_delivers_only_missing_feedback() {
    let f = offer(30).await;
    let mut request = f.request(30);
    f.profile
        .story_for_test(&request, Timestamp(10))
        .await
        .unwrap();
    let before = f.repository.snapshot(f.account).unwrap();
    request.action = Action::CompleteWithFeedback {
        objective: 30,
        hash: 17,
        manager: crate::messages::Manager::Normal,
    };
    let result = f
        .profile
        .story_for_test(&request, Timestamp(11))
        .await
        .unwrap();
    assert!(result.notifications.is_empty());
    assert_eq!(result.loaded.generation(), before.generation + 1);
    let rows = nfs_services::messages::rows(
        result.loaded.tables(),
        crate::messages::Manager::Normal.table(),
    )
    .unwrap();
    assert_eq!(rows.iter().map(|row| row.hash).collect::<Vec<_>>(), [17]);
    assert_eq!(f.offers(), 1);
}

/// An intro objective completion that offers items keeps the older order:
/// its Items notifications first, the world state after their delivery. The
/// official order for intro completions is not established.
#[tokio::test]
async fn an_intro_completion_still_delivers_its_items_before_its_state() {
    let mut f = offer(20).await;
    let before = f.generation();
    let request = f.request(20);
    f.listener.story_pending.push_back(request);
    let mut exchanges = crate::net::items::Exchanges::new(Some(f.profile.clone()), 7);
    exchanges.start(&mut f.listener, 0, Timestamp(10));
    assert!(exchanges.completed(&mut f.listener).await);
    assert!(f.completed(20));
    assert_eq!(f.offers(), 1);
    assert_eq!(exchanges.queued_items(), 1);
    // The queued Items hold the announcement back.
    exchanges.start(&mut f.listener, 50, Timestamp(10));
    assert_eq!(f.generation(), before);
}

/// A main completion whose announcement the world rejects (not for lack of
/// queue room) never sends the offer it held back: the connection fails,
/// the warning names the dropped notifications, and the account keeps the
/// committed offer for the next load.
#[tokio::test]
async fn a_rejected_completion_announcement_drops_its_held_offer_and_the_account_keeps_it() {
    let mut f = offer(30).await;
    let before = f.generation();
    // A participant this connection does not own: the worker commits, the
    // announcement fails with UnknownObject.
    let mut request = f.request(30);
    request.participant = f.participant.wrapping_add(1000);
    f.listener.story_pending.push_back(request);
    let mut exchanges = crate::net::items::Exchanges::new(Some(f.profile.clone()), 7);
    exchanges.start(&mut f.listener, 0, Timestamp(10));
    assert!(exchanges.completed(&mut f.listener).await);
    assert_eq!(exchanges.queued_items(), 0);
    let ((), warnings) = crate::net::players::test_wire::warnings(|| {
        exchanges.start(&mut f.listener, 50, Timestamp(10));
    });
    assert!(
        warnings.contains("committed story snapshot rejected")
            && warnings.contains("dropped_notifications=1"),
        "{warnings}"
    );
    assert_eq!(exchanges.queued_items(), 0);
    let mut host = crate::net::players::test_wire::session_host();
    assert!(!exchanges.advance(&mut host, &[], 100));
    exchanges.start(&mut f.listener, 150, Timestamp(10));
    assert_eq!(exchanges.queued_items(), 0);
    assert_eq!(host.files_pending(), 0);
    assert_eq!(f.generation(), before);
    // Durable: the next snapshot holds the completion and its offer.
    assert!(f.completed(30));
    assert_eq!(f.offers(), 1);
}

/// The world loop's own order on a sending session (`net.rs`: completed,
/// poll, advance, start, queue_owned, announce; a world tick in a pass without a
/// finished job): the completion calls leave in a poll before, or in the
/// same poll as, the offer's Items file start record (E1026 flow 9: calls
/// at 269.798 s, Items start at 269.891 s; both at 809.698 s), and the part
/// message comes due 6.5 s after the tick whose pass sends those calls.
#[tokio::test]
async fn on_the_session_the_completion_calls_leave_no_later_than_the_offers_items_file() {
    use nfs_world::session::Event;
    let mut f = offer(30).await;
    f.listener.outbound.rpcs.clear();
    f.listener.outbound.entries.clear();
    f.listener.outbound.sections.clear();
    let (mut host, mut clock) = crate::net::players::test_wire::session_with_world(&f.listener);
    let before = f.generation();
    let request = f.request(30);
    f.listener.story_pending.push_back(request);
    let mut exchanges = crate::net::items::Exchanges::new(Some(f.profile.clone()), 7);
    let mut tick = f.listener.world_ms;
    // Host calls queued through the completion's pass, and the passes
    // whose polls sent them and the Items file start.
    let mut calls_queued = None;
    let mut calls_sent = None;
    let mut items_started = None;
    let mut calls_tick = None;
    let mut message_due = None;
    for pass in 0..200 {
        if exchanges.working() {
            assert!(exchanges.completed(&mut f.listener).await);
        } else {
            tick += 50;
            f.listener.advance_unlock_notifications(tick).unwrap();
            f.listener.world_ms = tick;
            if let Some(request) = f.listener.story_pending.front()
                && matches!(request.action, Action::UnlockMessage { .. })
            {
                message_due = Some(tick);
                break;
            }
        }
        clock += 50;
        let output = host.poll(clock);
        if calls_queued.is_some_and(|queued| host.rpc_progress().0 >= queued) {
            calls_sent.get_or_insert(pass);
            calls_tick.get_or_insert(tick);
        }
        if output.events.iter().any(|e| {
            matches!(
                e,
                Event::FileRecord {
                    handler: 4,
                    kind: 1
                }
            )
        }) {
            items_started.get_or_insert(pass);
        }
        assert!(exchanges.advance(&mut host, &output.events, clock));
        exchanges.start(&mut f.listener, clock, Timestamp(10));
        let announced = calls_queued.is_none() && f.generation() > before;
        if announced {
            // The objective's completion call (method 2 on its RPC field).
            assert!(f.listener.outbound.rpcs.iter().any(|call| matches!(
                call,
                nfs_world::participants::HostRpc::Query(q) if q.method == 2
            )));
        }
        crate::net::queue_owned(&mut f.listener, &mut host, clock, 1).unwrap();
        assert!(exchanges.announce(&f.listener, &mut host, clock));
        if announced {
            assert!(f.listener.outbound.rpcs.is_empty());
            let (sent, queued) = host.rpc_progress();
            calls_queued = Some(sent + queued);
        }
    }
    let (calls_sent, items_started) = (calls_sent.unwrap(), items_started.unwrap());
    assert!(
        calls_sent <= items_started,
        "calls in pass {calls_sent}, Items start in pass {items_started}"
    );
    assert_eq!(message_due.unwrap() - calls_tick.unwrap(), 6500);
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
        result_latches: vec![],
        won_feedback: vec![],
        result_forks: vec![],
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
