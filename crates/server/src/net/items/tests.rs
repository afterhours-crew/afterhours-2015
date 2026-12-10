// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

pub(in crate::net) fn item_bindings(jobs: &Exchanges) -> &nfs_world::items::Catalog {
    jobs.profile.as_ref().unwrap().bindings()
}

pub(in crate::net) fn reload_inventory(
    jobs: &Exchanges,
    snapshot: &nfs_storage::Snapshot,
) -> nfs_world::items::Collection {
    nfs_services::inventory::collection(snapshot, jobs.profile.as_ref().unwrap().bindings())
        .unwrap()
}
use nfs_storage::{Batch, MemoryRepository, Op};
use nfs_world::{
    application::{Listener, Queued},
    bits::BitWriter,
    files::{Receiver, Record},
    items::{
        self, Definition, DefinitionClass, DefinitionFlags, Derived, Envelope, OwnershipLevel,
    },
};

fn account(n: u8) -> AccountId {
    AccountId::from_owned_config([n; 16]).unwrap()
}
fn catalog() -> Arc<InventoryCatalog> {
    Arc::new(
        InventoryCatalog::new(
            [(
                [1; 16],
                Definition {
                    class: DefinitionClass::CurrencyItemData,
                    buy_price: 200,
                    sell_price: 100,
                    quantity: 1,
                    ownership_level: OwnershipLevel::Owned,
                    flags: DefinitionFlags::default(),
                    sub_items: vec![],
                    additional_items: vec![],
                    default_derived: Some(Derived::Empty),
                },
            )],
            vec![[1; 16]],
        )
        .unwrap(),
    )
}
fn request(sequence: u32) -> Vec<u8> {
    items::Request {
        sequence,
        operation: items::LOAD_INVENTORY,
    }
    .encode()
    .to_vec()
}

#[tokio::test]
async fn world_challenge_reads_use_the_bound_account_worker_without_rewards_or_replies() {
    let repo = Arc::new(MemoryRepository::default());
    let service = Service::new(repo.clone(), catalog());
    let profile = service.bind(account(3));
    profile.current_challenges(Timestamp(1)).await.unwrap();
    let before = repo.snapshot(account(3)).unwrap();
    let challenges = Arc::new(
        nfs_services::challenges::Catalog::from_json(&serde_json::json!({
            "version":1,"build_sha256":nfs_services::SUPPORTED_BUILD_SHA256,
            "day_id":7,"monthly_start":-11,"awards":[],"ranks":[],"challenges":[]
        }))
        .unwrap(),
    );
    let mut listener = PlayerListener::new(123).with_challenges(Some(challenges));
    let mut jobs = Exchanges::new(Some(profile), 7);
    for sequence in 0..2 {
        let wire = nfs_world::frame::Builder::new()
            .messages(
                None,
                vec![nfs_world::frame::Group {
                    channel: 0,
                    sequence: Some(sequence),
                    messages: vec![nfs_world::frame::Message::ChallengePlayerSync(
                        nfs_world::frame::ChallengePlayerSync {
                            persona: 123,
                            monthly_start: (-11i64) as u64,
                            day_id: 7,
                            challenge_ids: vec![],
                        },
                    )],
                }],
            )
            .build()
            .unwrap();
        assert!(listener.frame(Queued {
            advertised: None,
            frame: sequence.into(),
            data: wire.span()
        }));
        assert!(listener.has_challenge_request());
        jobs.start(&mut listener, 0, Timestamp(2));
        assert!(jobs.working());
        assert!(
            tokio::time::timeout(
                std::time::Duration::from_secs(2),
                jobs.completed(&mut listener)
            )
            .await
            .unwrap()
        );
        assert!(!listener.has_challenge_request());
        assert!(!jobs.working());
        assert!(jobs.pending.iter().all(Option::is_none));
        assert!(jobs.notifications.is_empty());
        assert_eq!(repo.snapshot(account(3)).unwrap(), before);
    }
    assert_eq!(repo.snapshot(account(4)), Err(nfs_storage::Error::Absent));

    // Catalog presence cannot substitute for an account service. Keep the
    // accepted read pending and stop the exchange instead of reporting success.
    let wire = nfs_world::frame::Builder::new()
        .messages(
            None,
            vec![nfs_world::frame::Group {
                channel: 0,
                sequence: Some(2),
                messages: vec![nfs_world::frame::Message::ChallengePlayerSync(
                    nfs_world::frame::ChallengePlayerSync {
                        persona: 123,
                        monthly_start: (-11i64) as u64,
                        day_id: 7,
                        challenge_ids: vec![],
                    },
                )],
            }],
        )
        .build()
        .unwrap();
    assert!(listener.frame(Queued {
        advertised: None,
        frame: 2,
        data: wire.span()
    }));
    let mut missing = Exchanges::new(None, 8);
    missing.start(&mut listener, 0, Timestamp(3));
    assert!(listener.has_challenge_request());
    assert!(!missing.working());
    assert!(missing.failed);
}

#[test]
fn unsupported_file_and_items_warn_without_payloads_or_storage_access() {
    let repo = Arc::new(MemoryRepository::default());
    let service = Service::new(repo.clone(), catalog());
    let output = crate::diagnostics::testing::capture(|| {
        let mut exchanges = Exchanges::new(Some(service.bind(account(3))), 19);
        let mut listener = PlayerListener::new(999);
        for _ in 0..2 {
            transfer(
                &mut listener,
                0,
                b"do-not-log-file-name",
                b"do-not-log-file-body".to_vec(),
            );
            exchanges.start(&mut listener, 0, Timestamp(0));
        }
        transfer(&mut listener, 1, b"Items", vec![0; 5]);
        exchanges.start(&mut listener, 0, Timestamp(0));
        assert!(!exchanges.working());
        // An unknown operation completes as a rejected transaction (E1130).
        assert_eq!(
            exchanges.pending[1].as_ref().unwrap().bytes,
            [0, 0, 0, 0, 3]
        );
        assert_eq!(repo.snapshot(account(3)), Err(nfs_storage::Error::Absent));
    });
    assert_eq!(output.matches("WARN").count(), 2, "{output}");
    for value in [
        "connection=19",
        "handler: 4",
        "handler: 5",
        "operation: 0",
        "unsupported_total=3",
        "suppressed_total=1",
    ] {
        assert!(output.contains(value), "{output}");
    }
    assert!(!output.contains("do-not-log"), "{output}");
}

/// Exercise File framing/acknowledgement for the item update integration tests.
pub(in crate::net) fn deliver_notification(exchanges: &mut Exchanges) -> items::UpdateNotification {
    let response = exchanges.pending[0].take().unwrap();
    let mut sender =
        nfs_world::files::sender::Sender::new(response.clone(), Default::default(), 0).unwrap();
    let mut receiver = Receiver::default();
    for ticket in 0..64 {
        let Some(record) = sender.offer(ticket).unwrap() else {
            break;
        };
        let wire = record.encode(sender.size()).unwrap();
        let (decoded, _) = nfs_world::files::decode(wire.span(), receiver.size()).unwrap();
        receiver.receive(&decoded).unwrap();
        sender.sent(&record, ticket, ticket).unwrap();
        sender.acknowledge(ticket, true, ticket).unwrap();
    }
    assert!(sender.done());
    let received = receiver.take_completed().unwrap();
    assert_eq!(received, response);
    exchanges.started[0] = None; // accepted FileComplete for this delivery
    items::UpdateNotification::decode(
        &received.bytes,
        exchanges.profile.as_ref().unwrap().bindings(),
    )
    .unwrap()
}

#[tokio::test]
async fn purchase_wire_reply_contains_only_purchased_item_and_retry_preserves_cash() {
    let repo = Arc::new(MemoryRepository::default());
    let car = Definition {
        class: DefinitionClass::RaceVehicleItemData,
        buy_price: 100,
        sell_price: 50,
        quantity: 1,
        ownership_level: OwnershipLevel::Owned,
        flags: DefinitionFlags::default(),
        sub_items: vec![],
        additional_items: vec![],
        default_derived: Some(Derived::decode(items::Layout::RaceVehicle, &[0; 68]).unwrap()),
    };
    let part = Definition {
        class: DefinitionClass::AirFilterItemData,
        buy_price: 23,
        sell_price: 10,
        default_derived: Some(Derived::Empty),
        flags: DefinitionFlags {
            purchasable: true,
            requires_owner: true,
            ..Default::default()
        },
        ..car.clone()
    };
    let catalog =
        Arc::new(InventoryCatalog::new([([1; 16], car), ([2; 16], part)], vec![[1; 16]]).unwrap());
    let profile = Service::new(repo.clone(), catalog.clone())
        .with_purchase_offers(nfs_services::purchase::Offers::new([[2; 16]]).unwrap())
        .bind(account(19));
    profile
        .answer(request(2), Timestamp(1))
        .await
        .unwrap()
        .unwrap();
    repo.apply(
        account(19),
        &Batch {
            id: 77,
            expected_generation: 1,
            ops: vec![nfs_services::bank::Balance(30).store()],
        },
        Timestamp(2),
    )
    .unwrap();
    let purchase = items::PurchaseRequest {
        sequence: 3,
        owner: 1,
        selection: items::PurchaseSelection::Definitions(vec![[2; 16]]),
    };
    let bought = profile
        .answer(purchase.encode().unwrap(), Timestamp(3))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(bought.kind, ReplyKind::Purchase);
    let wire = items::PurchaseReply::decode(&bought.reply.bytes, catalog.bindings()).unwrap();
    assert_eq!(wire.sequence, 3);
    assert_eq!(wire.purchased.unwrap().roots, [2]);
    assert_eq!(bought.items.items.len(), 2);
    let before = repo.snapshot(account(19)).unwrap();
    assert_eq!(
        nfs_services::bank::Balance::from_snapshot(&before)
            .unwrap()
            .0,
        7
    );
    let retry = profile
        .answer(purchase.encode().unwrap(), Timestamp(4))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(retry.reply.bytes, bought.reply.bytes);
    assert_eq!(repo.snapshot(account(19)).unwrap(), before);
    let rejected = profile
        .answer(
            items::PurchaseRequest {
                owner: 77,
                ..purchase
            }
            .encode()
            .unwrap(),
            Timestamp(5),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(rejected.kind, ReplyKind::Rejected);
    assert_eq!(rejected.reply.bytes, [3, 0, 0, 0, 3]);
    assert_eq!(repo.snapshot(account(19)).unwrap(), before);
}
fn deliver(
    listener: &mut PlayerListener,
    index: usize,
    record: Record,
    size: Option<usize>,
) -> bool {
    let mut bits = BitWriter::new();
    bits.put(1 << (index + 4), 6)
        .put_span(record.encode(size).unwrap().span())
        .align();
    listener.frame(Queued {
        advertised: None,
        frame: 0,
        data: bits.span(),
    })
}
pub(in crate::net) fn transfer(
    listener: &mut PlayerListener,
    index: usize,
    name: &[u8],
    bytes: Vec<u8>,
) {
    let size = bytes.len();
    assert!(deliver(
        listener,
        index,
        Record::Start {
            name: name.to_vec(),
            bytes: size
        },
        None
    ));
    assert!(deliver(
        listener,
        index,
        Record::Blocks {
            first: 0,
            blocks: vec![bytes]
        },
        Some(size)
    ));
    assert!(deliver(listener, index, Record::Finish, Some(size)));
}

pub(in crate::net) fn enable_cars(jobs: &mut Exchanges, items: &items::Collection) {
    let profile = jobs.profile.as_mut().unwrap();
    let catalog = &profile.service.catalog;
    let definitions = catalog
        .definitions()
        .map(|(&guid, d)| {
            let mut d = d.clone();
            if guid == [1; 16] {
                d.buy_price = 30;
                d.sell_price = 15;
                d.quantity = u32::MAX;
                d.flags.purchasable = true;
                d.flags.uses_scope = true;
                d.sub_items = items.items[&1]
                    .children
                    .iter()
                    .filter_map(|id| {
                        let item = &items.items[id];
                        (item.owner == 1).then_some(item.definition)
                    })
                    .collect();
            }
            (guid, d)
        })
        .collect::<Vec<_>>();
    let catalog = Arc::new(InventoryCatalog::new(definitions, vec![]).unwrap());
    profile.service.car_offers = Some(Arc::new(
        nfs_services::garage::Offers::new(&catalog, [([1; 16], 0)]).unwrap(),
    ));
    profile.service.catalog = catalog;
}
pub(in crate::net) fn deliver_car_reply(jobs: &mut Exchanges) -> Vec<u8> {
    let bytes = jobs.pending[0].take().unwrap().bytes;
    jobs.started[0] = None;
    bytes
}

#[tokio::test]
async fn complete_file_generates_committed_reply_and_backpressure_preserves_next_request() {
    let repo = Arc::new(MemoryRepository::default());
    let catalog = catalog();
    let service = Service::new(repo.clone(), catalog.clone());
    let mut exchanges = Exchanges::new(Some(service.bind(account(1))), 7);
    let mut listener = PlayerListener::new(123);
    assert!(listener.files_alive(10));
    transfer(&mut listener, 0, b"Items", request(21));
    exchanges.start(&mut listener, 11, Timestamp(1));
    assert!(exchanges.working());
    assert!(exchanges.completed(&mut listener).await);
    let state = repo.snapshot(account(1)).unwrap();
    assert_eq!(state.generation, 1);
    let response = exchanges.pending[0].as_ref().unwrap();
    let parsed = Envelope::decode(&response.bytes).unwrap();
    assert_eq!(parsed.sequence, 21);
    assert_eq!(
        parsed.collection(catalog.bindings()).unwrap().items.len(),
        1
    );
    let mut sender =
        nfs_world::files::sender::Sender::new(response.clone(), Default::default(), 11).unwrap();
    let mut received = Receiver::default();
    for ticket in 0..16 {
        let Some(record) = sender.offer(12 + ticket).unwrap() else {
            break;
        };
        let wire = record.encode(sender.size()).unwrap();
        let (decoded, _) = nfs_world::files::decode(wire.span(), received.size()).unwrap();
        received.receive(&decoded).unwrap();
        sender.sent(&record, ticket, 12 + ticket).unwrap();
        sender.acknowledge(ticket, true, 12 + ticket).unwrap();
    }
    assert!(sender.done());
    assert_eq!(received.take_completed().unwrap(), *response);

    transfer(&mut listener, 0, b"Items", request(22));
    exchanges.start(&mut listener, 30, Timestamp(2));
    assert!(!exchanges.working());
    assert!(listener.files_alive(31));
    assert_eq!(listener.take_file(0).unwrap().bytes, request(22));
    assert_eq!(repo.snapshot(account(1)).unwrap().generation, 1);
}

#[tokio::test]
async fn profiles_reconnect_preserve_changes_and_unknown_requests_do_not_open_storage() {
    let repo = Arc::new(MemoryRepository::default());
    let service = Service::new(repo.clone(), catalog());
    let a = service.bind(account(1));
    let b = service.bind(account(2));
    a.answer(request(1), Timestamp(0)).await.unwrap().unwrap();
    b.answer(request(1), Timestamp(0)).await.unwrap().unwrap();
    let mut item = repo
        .snapshot(account(1))
        .unwrap()
        .items
        .into_values()
        .next()
        .unwrap();
    item.buy_price = 900;
    repo.apply(
        account(1),
        &Batch {
            id: 2,
            expected_generation: 1,
            ops: vec![Op::Update(item)],
        },
        Timestamp(1),
    )
    .unwrap();
    drop(a);
    let again = service
        .bind(account(1))
        .answer(request(2), Timestamp(2))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(again.reply.generation, 2);
    let parsed = Envelope::decode(&again.reply.bytes)
        .unwrap()
        .collection(service.catalog.bindings())
        .unwrap();
    assert_eq!(parsed.items[&1].buy_price, 900);
    assert_eq!(*again.items, parsed);
    assert_eq!(
        repo.snapshot(account(2))
            .unwrap()
            .items
            .values()
            .next()
            .unwrap()
            .buy_price,
        200
    );
    let c = service.bind(account(3));
    assert!(c.answer(vec![0; 5], Timestamp(0)).await.unwrap().is_none());
    assert!(c.answer(vec![0; 6], Timestamp(0)).await.is_err());
    assert_eq!(repo.snapshot(account(3)), Err(nfs_storage::Error::Absent));
    let mut exchanges = Exchanges::new(Some(c), 1);
    let mut listener = PlayerListener::new(999);
    transfer(&mut listener, 1, b"Unknown", request(1));
    exchanges.start(&mut listener, 0, Timestamp(0));
    assert!(!exchanges.working());
    assert_eq!(repo.snapshot(account(3)), Err(nfs_storage::Error::Absent));
}

#[test]
fn incoming_deadline_is_fixed_and_covers_completed_backpressure() {
    let mut a = PlayerListener::new(1);
    let mut b = PlayerListener::new(2);
    let start = Record::Start {
        name: b"Items".to_vec(),
        bytes: 5,
    };
    assert!(a.files_alive(100));
    assert!(deliver(&mut a, 0, start.clone(), None));
    assert!(a.files_alive(59_999));
    assert!(deliver(&mut a, 0, start, None));
    assert!(deliver(
        &mut a,
        0,
        Record::Blocks {
            first: 0,
            blocks: vec![request(1)]
        },
        Some(5)
    ));
    assert!(deliver(&mut a, 0, Record::Finish, Some(5)));
    assert!(a.files_alive(60_099));
    assert!(!a.files_alive(60_100));
    assert!(b.files_alive(60_100));
    transfer(&mut b, 1, b"Items", request(2));
    b.take_file(1).unwrap();
    assert!(b.files_alive(120_100));
    assert!(!b.files_alive(120_099));
}

struct Blocked {
    signal: tokio::sync::mpsc::UnboundedSender<std::thread::ThreadId>,
    release: std::sync::Mutex<bool>,
    ready: std::sync::Condvar,
}
impl InventoryRepository for Blocked {
    fn receipt(
        &self,
        _: AccountId,
        _: u64,
    ) -> Result<Option<nfs_storage::Applied>, nfs_storage::Error> {
        unreachable!()
    }
    fn open(&self, _: AccountId) -> Result<nfs_storage::Snapshot, nfs_storage::Error> {
        self.signal.send(std::thread::current().id()).unwrap();
        let guard = self.release.lock().unwrap();
        let _ = self
            .ready
            .wait_timeout_while(guard, Duration::from_secs(2), |released| !*released)
            .unwrap();
        Err(nfs_storage::Error::Storage)
    }
    fn snapshot(&self, _: AccountId) -> Result<nfs_storage::Snapshot, nfs_storage::Error> {
        unreachable!()
    }
    fn apply_with_note(
        &self,
        _: AccountId,
        _: &Batch,
        _: Option<i64>,
        _: Timestamp,
    ) -> Result<nfs_storage::Applied, nfs_storage::Error> {
        unreachable!()
    }
}

#[tokio::test]
async fn cancellation_keeps_running_workers_bounded_and_does_not_block_executor() {
    let executor = std::thread::current().id();
    let (signal, mut signals) = tokio::sync::mpsc::unbounded_channel();
    let repo = Arc::new(Blocked {
        signal,
        release: std::sync::Mutex::new(false),
        ready: std::sync::Condvar::new(),
    });
    let service = Service::new(repo.clone(), catalog());
    let mut jobs = JoinSet::new();
    for n in 1..=12 {
        let profile = service.bind(account(n));
        jobs.spawn(async move { profile.answer(request(1), Timestamp(0)).await });
    }
    for _ in 0..WORKERS {
        let thread = timeout(Duration::from_secs(1), signals.recv())
            .await
            .unwrap()
            .unwrap();
        assert_ne!(thread, executor);
    }
    jobs.shutdown().await;
    assert_eq!(service.workers.available_permits(), 0);
    assert!(signals.try_recv().is_err());
    *repo.release.lock().unwrap() = true;
    repo.ready.notify_all();
    timeout(Duration::from_secs(1), async {
        loop {
            if service.workers.available_permits() == WORKERS {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(signals.try_recv().is_err());
}

fn record(id: u64, state: u8) -> items::Item {
    items::Item {
        id,
        definition: [1; 16],
        owner: 0,
        defaults: vec![],
        children: vec![],
        state,
        buy_price: 215,
        sell_price: 139,
        derived: Derived::Empty,
    }
}

/// E1026 flow 9: a two-item level sends item, controller, item (level 3:
/// 260.196, 260.792, 261.393 s), a one-item level item, controller. Each new
/// record has its own change notification (E926).
#[test]
fn credit_announces_the_first_new_record_then_each_changed_root_then_the_rest() {
    let bindings = catalog();
    let bindings = bindings.bindings();
    let before = items::Collection {
        roots: vec![1, 2],
        items: [(1, record(1, items::OWNED)), (2, record(2, items::OWNED))].into(),
    };
    assert_eq!(
        credit_notifications(2, &before, &before, bindings),
        Ok((vec![], 0))
    );
    // A level-up: the controller (1) changes, two offers and a grant arrive.
    let mut after = before.clone();
    after.items.get_mut(&1).unwrap().buy_price = 1;
    for (id, state) in [
        (5, items::PURCHASABLE),
        (4, items::PURCHASABLE),
        (6, items::OWNED),
    ] {
        after.roots.push(id);
        after.items.insert(id, record(id, state));
    }
    let (sent, unannounced) = credit_notifications(2, &before, &after, bindings).unwrap();
    assert_eq!(unannounced, 0);
    assert_eq!(sent.len(), 4);
    for (bytes, id) in [&sent[0], &sent[2], &sent[3]].into_iter().zip([5, 4, 6]) {
        let change = items::ChangeNotification::decode(bytes, bindings).unwrap();
        assert_eq!(change.player_index, 2);
        assert_eq!(change.added, after.for_roots(vec![id]).unwrap());
        assert_eq!(change.removed, items::Collection::default());
    }
    let update = items::UpdateNotification::decode(&sent[1], bindings).unwrap();
    assert_eq!(update.items, after.for_roots(vec![1]).unwrap());
    // One new record: record, controller.
    let mut single = before.clone();
    single.items.get_mut(&1).unwrap().buy_price = 1;
    single.roots.push(5);
    single.items.insert(5, record(5, items::PURCHASABLE));
    let (sent, _) = credit_notifications(2, &before, &single, bindings).unwrap();
    assert_eq!(sent.len(), 2);
    assert_eq!(
        items::ChangeNotification::decode(&sent[0], bindings)
            .unwrap()
            .added,
        single.for_roots(vec![5]).unwrap()
    );
    assert_eq!(
        items::UpdateNotification::decode(&sent[1], bindings)
            .unwrap()
            .items,
        single.for_roots(vec![1]).unwrap()
    );
    // Many grants share a bounded number of notifications; removals are
    // never described.
    let mut many = before.clone();
    many.roots.retain(|&id| id != 2);
    many.items.remove(&2);
    for id in 10..30 {
        many.roots.push(id);
        many.items.insert(id, record(id, items::PURCHASABLE));
    }
    let (sent, unannounced) = credit_notifications(2, &before, &many, bindings).unwrap();
    assert_eq!(unannounced, 1);
    assert_eq!(sent.len(), 10);
    let added: Vec<_> = sent
        .iter()
        .flat_map(|bytes| {
            items::ChangeNotification::decode(bytes, bindings)
                .unwrap()
                .added
                .roots
        })
        .collect();
    assert_eq!(added, (10..30).collect::<Vec<_>>());
}

#[test]
fn a_story_award_announces_its_whole_item_tree_in_one_change_notification() {
    let bindings = catalog();
    let bindings = bindings.bindings();
    let before = items::Collection {
        roots: vec![1, 2],
        items: [(1, record(1, items::OWNED)), (2, record(2, items::OWNED))].into(),
    };
    assert_eq!(
        award_notifications(2, &before, &before, bindings),
        Ok((vec![], 0))
    );
    // E1026: the starter car and its parts arrive in one notification, where a
    // level-up credit of as many records would use thirteen.
    let mut after = before.clone();
    after.items.get_mut(&1).unwrap().buy_price = 1;
    for id in 10..59 {
        after.roots.push(id);
        after.items.insert(id, record(id, items::OWNED));
    }
    let (sent, unannounced) = award_notifications(2, &before, &after, bindings).unwrap();
    assert_eq!(unannounced, 0);
    assert_eq!(sent.len(), 2);
    let change = items::ChangeNotification::decode(&sent[0], bindings).unwrap();
    assert_eq!(change.player_index, 2);
    assert_eq!(change.added.roots, (10..59).collect::<Vec<_>>());
    assert_eq!(change.removed, items::Collection::default());
    let update = items::UpdateNotification::decode(&sent[1], bindings).unwrap();
    assert_eq!(update.items, after.for_roots(vec![1]).unwrap());
    let (credit, _) = credit_notifications(2, &before, &after, bindings).unwrap();
    assert_eq!(credit.len(), 14);
}

#[tokio::test]
async fn queued_notifications_go_out_one_at_a_time_ahead_of_requests() {
    let repo = Arc::new(MemoryRepository::default());
    let service = Service::new(repo, catalog());
    let mut exchanges = Exchanges::new(Some(service.bind(account(4))), 7);
    let mut listener = PlayerListener::new(999);
    for bytes in [vec![1], vec![2]] {
        exchanges.notifications.push_back(Completed {
            name: b"Items".to_vec(),
            bytes,
        });
    }
    transfer(&mut listener, 0, b"Items", request(1));
    // A request waits until every queued notification went out.
    exchanges.start(&mut listener, 0, Timestamp(0));
    assert!(!exchanges.working());
    exchanges.promote();
    assert_eq!(exchanges.pending[0].as_ref().unwrap().bytes, [1]);
    exchanges.promote();
    assert_eq!(exchanges.pending[0].as_ref().unwrap().bytes, [1]);
    // Queued on the wire: the next waits for its FileComplete.
    exchanges.pending[0] = None;
    exchanges.started[0] = Some(0);
    exchanges.promote();
    assert!(exchanges.pending[0].is_none());
    exchanges.started[0] = None;
    exchanges.promote();
    assert_eq!(exchanges.pending[0].take().unwrap().bytes, [2]);
    exchanges.start(&mut listener, 0, Timestamp(0));
    assert!(exchanges.working());
}

/// Take the reply a request left for the client and free its handler.
fn take_reply(exchanges: &mut Exchanges, index: usize) -> Option<Vec<u8>> {
    let reply = exchanges.pending[index].take().map(|c| c.bytes);
    exchanges.started[index] = None;
    reply
}

/// E1130 regression: the parts-inbox claim (operation 0x20, one part: 25
/// bytes) and every other operation the server did not model got no reply,
/// which left the client's File and the game's loading screen waiting. The
/// claim is now answered by the account worker (see the claim tests); every
/// other unmodeled or malformed request gets the rejected transaction at once
/// and nothing touches the account.
#[test]
fn every_unmodeled_items_operation_gets_the_rejected_transaction() {
    let repo = Arc::new(MemoryRepository::default());
    let service = Service::new(repo.clone(), catalog());
    let mut exchanges = Exchanges::new(Some(service.bind(account(5))), 3);
    let mut listener = PlayerListener::new(999);
    let claim = items::ClaimRequest {
        sequence: 0x0102_0304,
        items: vec![95],
        owner: 12,
    }
    .encode()
    .unwrap();
    assert_eq!(claim.len(), 25);
    // Award: sequence, 1, a counted GUID list, the owner and the item state.
    let mut award = vec![7, 0, 0, 0, items::AWARD_ITEMS, 1, 0, 0, 0];
    award.extend([0xab; 16]);
    award.extend(12u64.to_le_bytes());
    award.push(items::OWNED);
    // Update carries a reflected object that is not decoded.
    let update = vec![8, 0, 0, 0, items::UPDATE_ITEMS, 1, 2, 3, 4, 5, 6];
    let unknown = vec![9, 0, 0, 0, 0x40, 0xff];
    let mut truncated_claim = claim.clone();
    truncated_claim[0] = 10;
    truncated_claim.truncate(20);
    for (bytes, sequence) in [
        (award, [7, 0, 0, 0]),
        (update, [8, 0, 0, 0]),
        (unknown, [9, 0, 0, 0]),
        (truncated_claim, [10, 3, 2, 1]),
        // A load with a trailing byte is malformed, not silent.
        (vec![11, 0, 0, 0, items::LOAD_INVENTORY, 0], [11, 0, 0, 0]),
    ] {
        transfer(&mut listener, 0, b"Items", bytes);
        exchanges.start(&mut listener, 0, Timestamp(0));
        assert!(!exchanges.working());
        let reply = take_reply(&mut exchanges, 0).expect("a reply");
        assert_eq!(reply, [sequence.as_slice(), &[items::REJECTED]].concat());
    }
    // A request without a sequence cannot be answered; it is consumed.
    transfer(&mut listener, 0, b"Items", vec![1, 2, 3]);
    exchanges.start(&mut listener, 0, Timestamp(0));
    assert!(take_reply(&mut exchanges, 0).is_none());
    assert!(listener.take_file(0).is_none());
    assert_eq!(repo.snapshot(account(5)), Err(nfs_storage::Error::Absent));
}

/// A purchase the session cannot serve yet (owned inventory not loaded, or no
/// offers configured) is refused with a reply instead of left waiting.
#[tokio::test]
async fn an_unservable_purchase_is_rejected_not_left_waiting() {
    let repo = Arc::new(MemoryRepository::default());
    let service = Service::new(repo.clone(), catalog());
    let purchase = items::PurchaseRequest {
        sequence: 31,
        owner: 5,
        selection: items::PurchaseSelection::Items(vec![1]),
    }
    .encode()
    .unwrap();
    let mut exchanges = Exchanges::new(Some(service.bind(account(6))), 3);
    let mut listener = PlayerListener::new(999);
    assert!(!listener.purchase_ready());
    transfer(&mut listener, 1, b"Items", purchase.clone());
    exchanges.start(&mut listener, 0, Timestamp(0));
    assert!(!exchanges.working());
    assert_eq!(take_reply(&mut exchanges, 1).unwrap(), [31, 0, 0, 0, 3]);
    // Without offers the worker answers nothing; the File still completes.
    let profile = service.bind(account(6));
    assert!(
        profile
            .answer(purchase, Timestamp(0))
            .await
            .unwrap()
            .is_none()
    );
    exchanges
        .jobs
        .spawn(async { (1, items::PURCHASE_ITEMS, Some([32, 0, 0, 0, 3]), Ok(None)) });
    exchanges.started[1] = Some(0);
    assert!(exchanges.completed(&mut listener).await);
    assert_eq!(take_reply(&mut exchanges, 1).unwrap(), [32, 0, 0, 0, 3]);
    assert_eq!(repo.snapshot(account(6)), Err(nfs_storage::Error::Absent));
}

/// Without an Items service the request still completes.
#[test]
fn an_unconfigured_items_service_rejects_instead_of_hanging() {
    let mut exchanges = Exchanges::new(None, 3);
    let mut listener = PlayerListener::new(999);
    transfer(&mut listener, 0, b"Items", request(44));
    exchanges.start(&mut listener, 0, Timestamp(0));
    assert_eq!(take_reply(&mut exchanges, 0).unwrap(), [44, 0, 0, 0, 3]);
}

fn claim_catalog() -> Arc<InventoryCatalog> {
    let car = Definition {
        class: DefinitionClass::RaceVehicleItemData,
        buy_price: 100,
        sell_price: 50,
        quantity: 1,
        ownership_level: OwnershipLevel::Owned,
        flags: DefinitionFlags::default(),
        sub_items: vec![],
        additional_items: vec![],
        default_derived: Some(Derived::decode(items::Layout::RaceVehicle, &[0; 68]).unwrap()),
    };
    let part = Definition {
        class: DefinitionClass::CurrencyItemData,
        buy_price: 5,
        sell_price: 2,
        quantity: 1,
        ownership_level: OwnershipLevel::Claimable,
        flags: DefinitionFlags::default(),
        sub_items: vec![],
        additional_items: vec![],
        default_derived: Some(Derived::Empty),
    };
    Arc::new(InventoryCatalog::new([([1; 16], car), ([7; 16], part)], vec![[1; 16]]).unwrap())
}

/// A claim of a claimable part into the account's car commits, then replies
/// `seq | 2 | len | collection` with the part alone (owned, owner = the car);
/// a repeat, a foreign owner or an unknown id gets `seq | 3` and changes
/// nothing (E1130's claim no longer hangs or shows "claim failed").
#[tokio::test]
async fn a_parts_inbox_claim_commits_then_replies_with_the_owned_part() {
    let repo = Arc::new(MemoryRepository::default());
    let catalog = claim_catalog();
    let service = Service::new(repo.clone(), catalog.clone());
    let profile = service.bind(account(8));
    profile
        .answer(request(1), Timestamp(0))
        .await
        .unwrap()
        .unwrap();
    let loaded = repo.snapshot(account(8)).unwrap();
    let car = loaded.items.keys().next().unwrap().get();
    let d = catalog.definition(&[7; 16]).unwrap();
    repo.apply(
        account(8),
        &Batch {
            id: 9,
            expected_generation: loaded.generation,
            ops: vec![Op::Insert(nfs_storage::ItemRecord {
                id: nfs_storage::ItemId::new(95).unwrap(),
                definition: nfs_storage::DefinitionGuid([7; 16]),
                owner: None,
                state: items::CLAIMABLE,
                buy_price: d.buy_price,
                sell_price: d.sell_price,
                default_items: vec![],
                sub_items: vec![],
                derived: vec![],
            })],
        },
        Timestamp(1),
    )
    .unwrap();
    let claim = |sequence, owner| {
        items::ClaimRequest {
            sequence,
            items: vec![95],
            owner,
        }
        .encode()
        .unwrap()
    };
    for (sequence, owner) in [(20, 95), (21, 0), (22, 777)] {
        let refused = profile
            .answer(claim(sequence, owner), Timestamp(2))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(refused.kind, ReplyKind::Rejected);
        assert_eq!(refused.reply.bytes, [sequence as u8, 0, 0, 0, 3]);
    }
    let before = repo.snapshot(account(8)).unwrap();
    let done = profile
        .answer(claim(23, car), Timestamp(3))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(done.kind, ReplyKind::Claim);
    assert_eq!(&done.reply.bytes[..5], &[23, 0, 0, 0, 2]);
    let reply = items::PurchaseReply::decode(&done.reply.bytes, catalog.bindings()).unwrap();
    let claimed = reply.purchased.unwrap();
    assert_eq!(claimed.roots, [95]);
    assert_eq!(claimed.items.len(), 1, "the vehicle record is not included");
    assert_eq!(
        (claimed.items[&95].state, claimed.items[&95].owner),
        (items::OWNED, car)
    );
    let after = repo.snapshot(account(8)).unwrap();
    assert_eq!(
        after.generation,
        before.generation + 1,
        "committed before the reply"
    );
    assert_eq!(done.items.items[&95].state, items::OWNED);
    let repeat = profile
        .answer(claim(24, car), Timestamp(4))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(repeat.reply.bytes, [24, 0, 0, 0, 3]);
    assert_eq!(repo.snapshot(account(8)).unwrap(), after);
}

/// A slow account job is waited for; only one outliving its ceiling ends,
/// and the ceiling, not the Items exchange deadline, is what bounds it.
#[tokio::test]
async fn a_slow_job_is_waited_for_and_only_a_stuck_one_reaches_its_ceiling() {
    let slow = std::time::Duration::from_millis(40);
    let ceiling = std::time::Duration::from_millis(400);
    let finished = patient_within(
        async {
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            7
        },
        slow,
        ceiling,
    )
    .await;
    assert_eq!(finished.ok(), Some(7));
    let started = std::time::Instant::now();
    let stuck = patient_within(std::future::pending::<()>(), slow, ceiling).await;
    assert!(stuck.is_err());
    assert!(started.elapsed() >= ceiling);
    // The production bounds: a stuck job meets its own ceiling, and the
    // exchange clock only runs for the reply's transfer.
    assert!(JOB_CEILING > SLOW_JOB);
    assert_eq!(EXCHANGE_MS, 60_000);
}

fn session_host() -> Host {
    let key = nfs_world::crypto::session_key(
        "11111111-2222-3333-4444-555555555555",
        "66666666-7777-8888-9999-aaaaaaaaaaaa",
    )
    .unwrap();
    let codec =
        nfs_world::transport::Codec::new(key, std::array::from_fn(|i| (i * 5) as u8)).unwrap();
    Host::new(
        codec,
        nfs_world::session::Ids {
            client: 0x0102_0304,
            host: 0x0a0b_0c0d,
            host_index: 0,
        },
        nfs_world::application::Policy::default(),
        Box::new(nfs_world::application::Fixed::new([1, 2, 3])),
    )
    .unwrap()
}

/// The exchange deadline cannot end a request whose account job is still
/// running (that is the job ceiling's call, which names the job); once the
/// reply exists, its transfer gets the full exchange window from queueing.
#[test]
fn the_exchange_deadline_times_the_transfer_not_the_running_job() {
    let mut host = session_host();
    let mut jobs = Exchanges::new(None, 9);
    // A request accepted at 0 whose job is still running far past 60 s.
    jobs.started[0] = Some(0);
    jobs.answering[0] = true;
    assert!(jobs.advance(&mut host, &[], EXCHANGE_MS * 2));
    // Its reply is ready at 130 s (the job phase cleared the clock).
    jobs.answering[0] = false;
    jobs.started[0] = None;
    jobs.pending[0] = Some(Completed {
        name: b"Items".to_vec(),
        bytes: request(1),
    });
    let ready = 130_000;
    assert!(jobs.advance(&mut host, &[], ready));
    assert_eq!(
        jobs.started[0],
        Some(ready),
        "the transfer clock starts at queueing"
    );
    assert!(jobs.advance(&mut host, &[], ready + EXCHANGE_MS - 1));
    // A transfer that never completes still ends at the exchange deadline.
    assert!(!jobs.advance(&mut host, &[], ready + EXCHANGE_MS));
    // Without the job phase flag the old single clock would have ended it.
    let mut old = Exchanges::new(None, 9);
    old.started[0] = Some(0);
    assert!(!old.advance(&mut host, &[], EXCHANGE_MS));
}

// Spec: ITM-OPS-001
#[test]
fn executes_itm_ops_001() {
    crate::feature_steps::example(
        include_str!("../../../../../specs/items/item-transactions.feature"),
        "ITM-OPS-001",
        &[
            "Given a story reward contains a root item and child items",
            "When the server announces the award",
            "Then one change notification contains the complete awarded item tree",
        ],
        a_story_award_announces_its_whole_item_tree_in_one_change_notification,
    );
}

// Spec: ITM-OPS-002
#[test]
fn executes_itm_ops_002() {
    crate::feature_steps::example(
        include_str!("../../../../../specs/items/item-transactions.feature"),
        "ITM-OPS-002",
        &[
            "Given a driver has an open inventory session",
            "When the driver sends an unsupported inventory operation",
            "Then the server returns a rejected transaction",
        ],
        every_unmodeled_items_operation_gets_the_rejected_transaction,
    );
}

// Executes: COL-CAR-002
// Spec: COL-CAR-002
#[test]
fn executes_col_car_002() {
    crate::feature_steps::example(
        include_str!("../../../../../specs/collectibles/donor-cars.feature"),
        "COL-CAR-002",
        &[
            "Given the driver has a claimable part in the inbox and an owned car",
            "When the driver sends a claim for that part to the owned car",
            "Then the server commits the part to the car and replies with that owned part alone",
            "Then claiming the same part again receives a refusal and leaves the inventory unchanged",
        ],
        a_parts_inbox_claim_commits_then_replies_with_the_owned_part,
    );
}

// Executes: ITM-DSC-001
// Spec: ITM-DSC-001
#[test]
fn executes_itm_dsc_001() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let who = account(7);
    let id = nfs_storage::ItemId::new(95).unwrap();
    let discount = Derived::TimedDiscount {
        discount_percent: 25,
        start_time: [1; 24],
        end_time: [2; 24],
        applicable_item_ids: vec![7, 23],
        applicable_item_tag_ids: vec![419],
    };
    crate::feature_steps::run(
        include_str!("../../../../../specs/items/discounts.feature"),
        "ITM-DSC-001",
        || {
            let repo = Arc::new(MemoryRepository::default());
            let definition = Definition {
                class: DefinitionClass::TimedDiscountItemData,
                buy_price: 0,
                sell_price: 0,
                quantity: 1,
                ownership_level: OwnershipLevel::Owned,
                flags: DefinitionFlags::default(),
                sub_items: vec![],
                additional_items: vec![],
                default_derived: None,
            };
            let catalog = Arc::new(InventoryCatalog::new([([9; 16], definition)], vec![]).unwrap());
            let service = Service::new(repo.clone(), catalog);
            (repo, service, None)
        },
        |(repo, service, received), keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "a saved timed discount has its own percentage, dates and applicable item and tag identifiers",
                ) => {
                    let profile = service.bind(who);
                    rt.block_on(profile.answer(request(1), Timestamp(1)))
                        .unwrap()
                        .unwrap();
                    let before = repo.snapshot(who).unwrap();
                    let record = nfs_storage::ItemRecord {
                        id,
                        definition: nfs_storage::DefinitionGuid([9; 16]),
                        owner: None,
                        state: items::OWNED,
                        buy_price: 0,
                        sell_price: 0,
                        default_items: vec![],
                        sub_items: vec![],
                        derived: discount.encode().unwrap(),
                    };
                    repo.apply(
                        who,
                        &Batch {
                            id: 42,
                            expected_generation: before.generation,
                            ops: vec![Op::Insert(record)],
                        },
                        Timestamp(2),
                    )
                    .unwrap();
                }
                ("When", "the server answers the account's inventory load request") => {
                    let answer = rt
                        .block_on(service.bind(who).answer(request(3), Timestamp(3)))
                        .unwrap()
                        .unwrap();
                    *received = Some(
                        Envelope::decode(&answer.reply.bytes)
                            .unwrap()
                            .collection(service.catalog.bindings())
                            .unwrap(),
                    );
                }
                (
                    "Then",
                    "the returned discount has the same percentage, dates and eligible item and tag lists",
                ) => {
                    assert_eq!(
                        received.as_ref().unwrap().items[&id.get()].derived,
                        discount
                    );
                }
                _ => return false,
            }
            true
        },
    );
}

mod queued_items;
