// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use nfs_content::collectibles::{Counter, Endpoint, Family, Spot, key};
use nfs_storage::{InventoryRepository, Timestamp};
use nfs_world::{bits::BitWriter, game_mode::Arguments, participants::HostRpc};
use std::sync::Arc;

const SCENE: u32 = 909;
const PROMPT: usize = 17;
const PART: [u8; 16] = [7; 16];
const DONOR_MESSAGE: u32 = 0x22f6_5a11;

fn spot(id: &str, volume: usize, collected: usize) -> Spot {
    Spot {
        family: Family::Donut,
        id: id.into(),
        key: key(id),
        required: 1,
        volume: Endpoint {
            scene_key: SCENE,
            serializer: volume,
        },
        collected: Endpoint {
            scene_key: SCENE,
            serializer: collected,
        },
        prompt: None,
        reward: None,
    }
}

/// Two donut spots and the donut counter on the test world's scene.
fn content() -> crate::collectibles::Content {
    crate::collectibles::Content::new(nfs_content::collectibles::Content {
        spots: vec![
            spot("Donut_101", 10, 11),
            spot("Donut_102", 12, 13),
            Spot {
                family: Family::Vista,
                prompt: Some(Endpoint {
                    scene_key: SCENE,
                    serializer: PROMPT,
                }),
                ..spot("Vista_101", 15, 16)
            },
            Spot {
                family: Family::DonorCar,
                prompt: Some(Endpoint {
                    scene_key: SCENE,
                    serializer: 21,
                }),
                reward: Some(nfs_content::collectibles::Reward {
                    item: PART,
                    message: DONOR_MESSAGE,
                }),
                ..spot("DonorCar_101", 19, 20)
            },
        ],
        counters: vec![Counter {
            family: Family::Donut,
            endpoint: Endpoint {
                scene_key: SCENE,
                serializer: 14,
            },
        }],
        donut: Some(nfs_world::scoring::donut::Configuration {
            min_linear_velocity: 5.,
            max_linear_velocity: 35.,
            donut_scale_threshold: 0.7,
            time_in_donut_threshold: 0.,
            allow_donuts_in_reverse: false,
        }),
    })
    .unwrap()
}

/// The schema's `CollectiblesTable` column (`Collected`, int, default 0).
fn tables() -> crate::persistent::Catalog {
    let mut definition = crate::progression::tests::table_definition();
    for table in definition["tables"].as_array_mut().unwrap() {
        if table["name"] == nfs_services::collectibles::TABLE {
            table["columns"] = serde_json::json!([{"name":"Collected","key":crate::persistent::key("Collected"),"value_type":"int","default":"0"}]);
        }
        if table["name"] == nfs_services::messages::UNDERGROUND {
            table["columns"] = serde_json::json!(["MessageHash", "Read"].map(|name| serde_json::json!({"name":name,"key":crate::persistent::key(name),"value_type":"int","default":"0"})));
        }
    }
    crate::persistent::Catalog::from_json(&definition).unwrap()
}

fn setup(snapshot: &nfs_storage::Snapshot) -> (PlayerListener, u16) {
    let (mut listener, participant, _) = super::super::prologue::tests::setup();
    listener.prologue = None;
    listener.population = None;
    listener.inventory = None;
    listener.roles = Some(
        crate::scene_roles::SceneRoles::from_json(&serde_json::json!({
            "level":"test/world","gameplay":101,"startup":909,"garage":103,"progression":104,
            "traffic":[11,12,13,14,15,16,17,18,19,20],
            "customization_timer":{"bundle":2,"type_id":3,"local_index":4},
            "streaming_gate":{"bundle":5,"type_id":6,"local_index":7}
        }))
        .unwrap(),
    );
    let progression = Arc::new(
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_collectibles(content()),
    );
    let loaded = Arc::new(tables().view(snapshot).unwrap());
    // The progression roots the committed-progression diff looks up.
    let restored = progression
        .catalog
        .restore(&loaded, progression.settings)
        .unwrap();
    let scene = listener.players.objects().scene(SCENE).unwrap();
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
    listener.progression = Some(progression);
    listener.persistent = Some(loaded);
    (listener, participant)
}

/// (serializer, value) of each queued notification on the test scene.
fn values(listener: &mut PlayerListener) -> Vec<(usize, u32)> {
    let world = listener.players.objects();
    let scene = world.scene(SCENE).unwrap();
    let Some(replication::Initial::SubLevel { fields, .. }) = world.get(scene).map(|o| &o.initial)
    else {
        panic!("scene")
    };
    let serializer = |selector: u16| {
        fields
            .iter()
            .position(|f| f.rpc().is_some_and(|r| r.selector == selector))
            .unwrap()
    };
    let calls: Vec<_> = listener.pending_rpcs.drain(..).collect();
    calls
        .into_iter()
        .map(|call| match call {
            HostRpc::ModeNotification(n) => (serializer(n.endpoint.selector), u32::from(n.enabled)),
            HostRpc::GameMode(c) => match c.arguments {
                Arguments::Word(v) => (serializer(c.selector), v),
                _ => panic!("counter shape"),
            },
            _ => panic!("notification kind"),
        })
        .collect()
}

fn service<R: InventoryRepository + 'static>(
    repository: Arc<R>,
    account: nfs_storage::AccountId,
) -> crate::net::items::Profile {
    crate::net::items::Service::new(
        repository,
        Arc::new(nfs_world::items::InventoryCatalog::new([], vec![]).unwrap()),
    )
    .with_persistent(Arc::new(tables()))
    .bind(account)
}

/// A completed spot is written once, survives a server restart on a SQLite
/// save, is announced on commit and restored on load, and a second visit or
/// a replayed request adds nothing.
#[tokio::test]
async fn a_collected_spot_is_durable_once_and_restored_after_a_restart() {
    let root = std::env::temp_dir().join(format!(
        "afterhours-collectibles-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let (repository, account, empty) = crate::progression::tests::local_sqlite(&root);
    let repository = Arc::new(repository);
    let profile = service(repository.clone(), account);
    let (mut listener, participant) = setup(&empty);
    let donut = key("Donut_101");
    // Fresh account: the family counter, value 0, and no spot.
    listener.advance_collectibles(1_000).unwrap();
    assert_eq!(values(&mut listener), [(14, 0)]);
    listener.advance_collectibles(1_100).unwrap();
    assert!(values(&mut listener).is_empty());
    // The completion queues one durable request; a repeat while it is in
    // flight and an unknown spot queue nothing.
    let none = BTreeSet::new();
    assert!(listener.collect(participant, donut, &none).unwrap());
    assert!(!listener.collect(participant, donut, &none).unwrap());
    assert!(!listener.collect(participant, 12345, &none).unwrap());
    assert_eq!(listener.story_pending.len(), 1);
    let request = listener.take_story().unwrap();
    let committed = profile
        .story_for_test(&request, Timestamp(10))
        .await
        .unwrap();
    let saved = repository.snapshot(account).unwrap();
    assert_eq!(stored(&committed.loaded).unwrap(), BTreeSet::from([donut]));
    let mut expected = empty.tables.clone();
    let table = crate::persistent::key(nfs_services::collectibles::TABLE);
    expected.insert(table, saved.tables[&table].clone());
    assert_eq!(
        saved.tables, expected,
        "only the collectibles table changed"
    );
    assert_eq!(saved.items, empty.items);
    listener.story_committed(&request, committed).unwrap();
    listener.advance_collectibles(1_200).unwrap();
    assert_eq!(values(&mut listener), [(11, 1), (14, 1)]);
    assert!(listener.collectibles.requested().is_empty());
    // A replayed request (a retry after a lost reply) changes nothing.
    let repeated = profile
        .story_for_test(&request, Timestamp(11))
        .await
        .unwrap();
    assert_eq!(repository.snapshot(account).unwrap(), saved);
    listener.story_committed(&request, repeated).unwrap();
    listener.advance_collectibles(1_300).unwrap();
    assert!(values(&mut listener).is_empty());
    // A second visit to the collected spot queues nothing.
    let stored_now = stored(listener.persistent.as_ref().unwrap()).unwrap();
    assert!(!listener.collect(participant, donut, &stored_now).unwrap());
    // Restart: a new repository on the same directory and a new session.
    drop(profile);
    drop(repository);
    let reopened = Arc::new(nfs_storage::SqliteRepository::open_owned_directory(&root).unwrap());
    let restored = reopened.snapshot(account).unwrap();
    assert_eq!(restored.tables, saved.tables);
    let (mut restarted, participant) = setup(&restored);
    restarted.advance_collectibles(5_000).unwrap();
    assert_eq!(values(&mut restarted), [(11, 1), (14, 1)]);
    let loaded = stored(restarted.persistent.as_ref().unwrap()).unwrap();
    assert!(!restarted.collect(participant, donut, &loaded).unwrap());
    // The other spot is still collectable, and its row joins the first.
    assert!(
        restarted
            .collect(participant, key("Donut_102"), &loaded)
            .unwrap()
    );
    let request = restarted.take_story().unwrap();
    let again = service(reopened.clone(), account)
        .story_for_test(&request, Timestamp(20))
        .await
        .unwrap();
    assert_eq!(
        stored(&again.loaded).unwrap(),
        BTreeSet::from([donut, key("Donut_102")])
    );
    restarted.story_committed(&request, again).unwrap();
    restarted.advance_collectibles(5_100).unwrap();
    assert_eq!(values(&mut restarted), [(13, 1), (14, 2)]);
    drop(reopened);
    let _ = std::fs::remove_dir_all(root);
}

/// A worker failure releases the spot for a later completion; a request for
/// a key the installation does not author is refused by the worker.
#[tokio::test]
async fn a_failed_commit_can_be_retried_and_an_unknown_key_is_refused() {
    let (repository, account, empty) = crate::progression::tests::local();
    let repository = Arc::new(repository);
    let (mut listener, participant) = setup(&empty);
    let donut = key("Donut_102");
    let none = BTreeSet::new();
    assert!(listener.collect(participant, donut, &none).unwrap());
    let request = listener.take_story().unwrap();
    listener.story_failed(&request);
    assert!(listener.collectibles.requested().is_empty());
    assert!(listener.collect(participant, donut, &none).unwrap());
    let mut forged = listener.take_story().unwrap();
    forged.action = crate::net::items::story::Action::Collect { key: 12345 };
    assert!(
        service(repository.clone(), account)
            .story_for_test(&forged, Timestamp(3))
            .await
            .is_err()
    );
    assert_eq!(repository.snapshot(account).unwrap(), empty);
}

/// Another account's save is not this listener's: two accounts collect
/// independently.
#[tokio::test]
async fn accounts_are_isolated() {
    let (repository, account, empty) = crate::progression::tests::local();
    let repository = Arc::new(repository);
    let other = nfs_storage::AccountId::from_owned_config([42; 16]).unwrap();
    repository.open(other).unwrap();
    let (mut listener, participant) = setup(&empty);
    listener
        .collect(participant, key("Donut_101"), &BTreeSet::new())
        .unwrap();
    let request = listener.take_story().unwrap();
    service(repository.clone(), account)
        .story_for_test(&request, Timestamp(4))
        .await
        .unwrap();
    let theirs = repository.snapshot(other).unwrap();
    assert!(
        nfs_services::collectibles::collected(
            theirs
                .tables
                .get(&crate::persistent::key(nfs_services::collectibles::TABLE))
        )
        .unwrap()
        .is_empty()
    );
}

/// A client call on a spot's prompt serializer, in the garage request's form
/// (selector, 32-bit method, 7 padding bits; references scene, participant).
fn prompt_call(scene: u16, selector: u16, participant: u16, method: u32) -> BitWriter {
    let mut payload = BitWriter::new();
    payload
        .put(selector.into(), 9)
        .put(method.into(), 32)
        .put(0, 7);
    let mut body = BitWriter::new();
    body.put(0, 32)
        .put(0, 32)
        .put(2, 8)
        .put(scene.into(), 13)
        .put(participant.into(), 13)
        .put(payload.bytes().len() as u64, 9)
        .put_span(payload.span());
    body
}

/// A prompt accept is recognised on the spot's own serializer and consumed
/// without completing anything (its cinematic game mode is not run here);
/// other serializers are not prompts.
#[test]
fn a_prompt_accept_is_consumed_without_completing_the_spot() {
    let (_, _, empty) = crate::progression::tests::local();
    let (listener, participant) = setup(&empty);
    let world = listener.players.objects();
    let scene = world.scene(SCENE).unwrap();
    let Some(replication::Initial::SubLevel { fields, .. }) = world.get(scene).map(|o| &o.initial)
    else {
        panic!("scene")
    };
    let selector = |serializer: usize| fields[serializer].rpc().unwrap().selector;
    for method in [0, 1] {
        let call = prompt_call(scene, selector(PROMPT), participant, method);
        assert!(
            listener
                .collectible_prompt(&listener.players, call.span())
                .unwrap()
        );
    }
    let other = prompt_call(scene, selector(PROMPT + 1), participant, 0);
    assert!(
        !listener
            .collectible_prompt(&listener.players, other.span())
            .unwrap()
    );
    assert!(listener.story_pending.is_empty());
}

fn donor_messages() -> crate::messages::Content {
    use nfs_content::messages::{Catalog, Managers, Message};
    crate::messages::Content {
        catalog: Catalog::new(
            3,
            vec![(
                ("constructed/donor".to_owned(), 0),
                Message {
                    name: "constructed/donor".into(),
                    hash: DONOR_MESSAGE,
                    flat: 10,
                    persisted: true,
                },
            )],
        )
        .unwrap(),
        managers: Managers {
            scene_key: SCENE,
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
    }
}

/// A donor car's completion (here called directly; its trigger is the
/// cinematic game mode's result) commits its row, a claimable part (state 8,
/// no owner, the award's definition) and its underground message in one
/// transaction; the commit sends the part as an added-record change
/// notification and announces the message on the underground manager. A
/// replay adds nothing, and a restart does not restore the donor message.
#[tokio::test]
async fn a_donor_completion_awards_a_claimable_part_and_its_message_once() {
    let (repository, account, empty) = crate::progression::tests::local();
    let repository = Arc::new(repository);
    let (mut listener, participant) = setup(&empty);
    let messages = donor_messages();
    let mut progression = (**listener.progression.as_ref().unwrap()).clone();
    progression.messages = Some(Arc::new(messages.clone()));
    let progression = Arc::new(progression);
    listener.progression = Some(progression);
    let part = nfs_world::items::Definition {
        class: nfs_world::items::DefinitionClass::CurrencyItemData,
        buy_price: 5,
        sell_price: 2,
        quantity: 1,
        ownership_level: nfs_world::items::OwnershipLevel::Claimable,
        flags: Default::default(),
        sub_items: vec![],
        additional_items: vec![],
        default_derived: Some(nfs_world::items::Derived::Empty),
    };
    let catalog =
        Arc::new(nfs_world::items::InventoryCatalog::new([(PART, part)], vec![]).unwrap());
    let profile = crate::net::items::Service::new(repository.clone(), catalog.clone())
        .with_persistent(Arc::new(tables()))
        .bind(account);
    let donor = key("DonorCar_101");
    assert!(
        listener
            .collect(participant, donor, &BTreeSet::new())
            .unwrap()
    );
    let request = listener.take_story().unwrap();
    let committed = profile
        .story_for_test(&request, Timestamp(10))
        .await
        .unwrap();
    let awarded: Vec<_> = committed
        .items
        .items
        .values()
        .filter(|i| i.definition == PART)
        .collect();
    let [record] = awarded.as_slice() else {
        panic!("one awarded part")
    };
    assert_eq!(
        (record.state, record.owner),
        (nfs_world::items::CLAIMABLE, 0)
    );
    let [notification] = committed.notifications.as_slice() else {
        panic!("one change notification")
    };
    let change =
        nfs_world::items::ChangeNotification::decode(notification, catalog.bindings()).unwrap();
    assert_eq!(change.player_index, request.player_index);
    assert_eq!(change.added.roots, [record.id]);
    assert!(change.removed.items.is_empty());
    let rows = nfs_services::messages::rows(
        committed.loaded.tables(),
        nfs_services::messages::UNDERGROUND,
    )
    .unwrap();
    assert_eq!(
        rows.iter()
            .map(|r| (r.index, r.hash, r.read))
            .collect::<Vec<_>>(),
        [(0, DONOR_MESSAGE, false)]
    );
    assert_eq!(stored(&committed.loaded).unwrap(), BTreeSet::from([donor]));
    let saved = repository.snapshot(account).unwrap();
    listener.story_committed(&request, committed).unwrap();
    let announced: Vec<_> = listener
        .pending_rpcs
        .drain(..)
        .filter(|call| matches!(call, HostRpc::GameMode(c) if c.method == 2))
        .collect();
    let [HostRpc::GameMode(call)] = announced.as_slice() else {
        panic!("one message announcement")
    };
    assert!(matches!(
        call.arguments,
        Arguments::Message {
            bundle: 3,
            flat: 10,
            flag: false
        }
    ));
    // A replay commits nothing new and notifies nothing.
    let replay = profile
        .story_for_test(&request, Timestamp(11))
        .await
        .unwrap();
    assert!(replay.notifications.is_empty());
    assert_eq!(repository.snapshot(account).unwrap(), saved);
    // A restart restores no donor message; without the exclusion it would.
    let world = listener.players.objects();
    let restores = |content: &crate::messages::Content| {
        content
            .session_start(world, &[], &rows, &[])
            .unwrap()
            .into_iter()
            .filter(|c| matches!(c, HostRpc::GameMode(c) if c.method == 0))
            .count()
    };
    assert_eq!(restores(&messages), 1);
    assert_eq!(
        restores(&messages.with_unrestored(BTreeSet::from([DONOR_MESSAGE]))),
        0
    );
}
