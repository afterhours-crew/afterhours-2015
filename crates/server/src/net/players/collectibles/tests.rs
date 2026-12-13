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
        offer: None,
        logics: Default::default(),
        launcher: None,
        mode: None,
    }
}

const VISTA_OFFER: usize = 18;
const DONOR_OFFER: usize = 22;

fn offer(serializer: usize, until_collected: bool) -> Option<nfs_content::collectibles::Offer> {
    Some(nfs_content::collectibles::Offer {
        notification: Endpoint {
            scene_key: SCENE,
            serializer,
        },
        speed: 15.,
        until_collected,
    })
}

/// Two donut spots and the donut counter on the test world's scene.
fn content() -> crate::collectibles::Content {
    crate::collectibles::Content::new(content_source()).unwrap()
}

fn content_source() -> nfs_content::collectibles::Content {
    nfs_content::collectibles::Content {
        spots: vec![
            spot("Donut_101", 10, 11),
            spot("Donut_102", 12, 13),
            Spot {
                family: Family::Vista,
                prompt: Some(Endpoint {
                    scene_key: SCENE,
                    serializer: PROMPT,
                }),
                offer: offer(VISTA_OFFER, false),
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
                offer: offer(DONOR_OFFER, true),
                ..spot("DonorCar_101", 19, 20)
            },
        ],
        counters: vec![Counter {
            total: None,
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
        cinematic_seconds: Some(2.),
        message_seconds: None,
    }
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
    let calls: Vec<_> = listener.outbound.rpcs.drain(..).collect();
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

/// The serializer of a test-scene selector.
fn serializer_of(listener: &PlayerListener, selector: u16) -> usize {
    let world = listener.players.objects();
    let scene = world.scene(SCENE).unwrap();
    let Some(replication::Initial::SubLevel { fields, .. }) = world.get(scene).map(|o| &o.initial)
    else {
        panic!("scene")
    };
    fields
        .iter()
        .position(|f| f.rpc().is_some_and(|r| r.selector == selector))
        .unwrap()
}

fn selector_of(listener: &PlayerListener, serializer: usize) -> u16 {
    let world = listener.players.objects();
    let scene = world.scene(SCENE).unwrap();
    let Some(replication::Initial::SubLevel { fields, .. }) = world.get(scene).map(|o| &o.initial)
    else {
        panic!("scene")
    };
    fields[serializer].rpc().unwrap().selector
}

/// (serializer, enabled) of offer notifications.
fn offers(listener: &PlayerListener, calls: &[HostRpc]) -> Vec<(usize, bool)> {
    calls
        .iter()
        .map(|call| match call {
            HostRpc::ModeNotification(n) => {
                (serializer_of(listener, n.endpoint.selector), n.enabled)
            }
            _ => panic!("offer shape"),
        })
        .collect()
}

fn site(serializer: usize) -> nfs_content::events::discovery::Endpoint {
    nfs_content::events::discovery::Endpoint {
        scene_key: SCENE,
        serializer,
    }
}

/// One offer pass: the calls, adopted as sent.
fn offer_pass(
    listener: &mut PlayerListener,
    inside: &[(u16, nfs_content::events::discovery::Endpoint)],
    collected: &BTreeSet<u32>,
    speed: Option<f32>,
) -> Vec<(usize, bool)> {
    let content = listener
        .progression
        .as_ref()
        .unwrap()
        .collectibles
        .clone()
        .unwrap();
    let velocity = |_: u16| speed.map(|s| [s, 0., 0.]);
    let pass = listener
        .offer_calls(&content, inside, collected, &velocity)
        .unwrap();
    for call in &pass.calls {
        call.encode().unwrap();
    }
    listener.collectibles.offered = pass.offered;
    listener.collectibles.checked = pass.checking;
    offers(listener, &pass.calls)
}

/// A participant inside a prompt spot is offered its prompt (`m0` on the
/// spot's offer notification) while slower than the speed check (15 m/s),
/// once; speeding up, leaving or having no owned motion withdraws it (`m1`).
/// A donut spot offers nothing.
#[test]
fn a_slow_participant_inside_a_prompt_spot_is_offered_once() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let none = BTreeSet::new();
    let vista = [(participant, site(15))];
    assert_eq!(
        offer_pass(&mut listener, &vista, &none, Some(3.)),
        [(VISTA_OFFER, true)]
    );
    assert!(offer_pass(&mut listener, &vista, &none, Some(14.9)).is_empty());
    assert_eq!(
        offer_pass(&mut listener, &vista, &none, Some(15.)),
        [(VISTA_OFFER, false)],
        "the speed check adds only below its speed"
    );
    assert_eq!(
        offer_pass(&mut listener, &vista, &none, Some(1.)),
        [(VISTA_OFFER, true)]
    );
    assert_eq!(
        offer_pass(&mut listener, &[], &none, Some(1.)),
        [(VISTA_OFFER, false)],
        "leaving the volume"
    );
    assert!(offer_pass(&mut listener, &vista, &none, None).is_empty());
    assert!(offer_pass(&mut listener, &[(participant, site(10))], &none, Some(0.)).is_empty());
}

/// E1285: a collected donor car no longer offers its prompt (`DIF` with the
/// collected predicate); a collected vista offers it again.
#[test]
fn only_a_collected_donor_car_stops_offering() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let collected = BTreeSet::from([key("Vista_101"), key("DonorCar_101")]);
    assert_eq!(
        offer_pass(
            &mut listener,
            &[(participant, site(15))],
            &collected,
            Some(0.)
        ),
        [(VISTA_OFFER, true)]
    );
    listener.collectibles.offered.clear();
    assert!(
        offer_pass(
            &mut listener,
            &[(participant, site(19))],
            &collected,
            Some(0.)
        )
        .is_empty()
    );
}

/// The accept is method 0 on the prompt serializer from the owner while
/// offered; any other call on it is consumed without an accept, and other
/// serializers are not prompts.
#[test]
fn only_an_offered_prompt_is_accepted() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let scene = listener.players.objects().scene(SCENE).unwrap();
    let call = |listener: &PlayerListener, serializer: usize, method: u32| {
        let call = prompt_call(
            scene,
            selector_of(listener, serializer),
            participant,
            method,
        );
        listener
            .collectible_prompt(&listener.players, call.span())
            .unwrap()
    };
    assert_eq!(call(&listener, PROMPT, 0), Prompt::Consumed, "not offered");
    offer_pass(
        &mut listener,
        &[(participant, site(15))],
        &BTreeSet::new(),
        Some(0.),
    );
    assert_eq!(
        call(&listener, PROMPT, 0),
        Prompt::Accepted(participant, key("Vista_101"))
    );
    assert_eq!(call(&listener, PROMPT, 1), Prompt::Consumed);
    assert_eq!(call(&listener, VISTA_OFFER, 0), Prompt::Other);
    assert_eq!(call(&listener, 23, 0), Prompt::Other);
    assert!(listener.story_pending.is_empty());
}

#[test]
fn executes_pur_choice_003() {
    crate::feature_steps::example(
        include_str!("../../../../../../specs/police/voluntary-travel-and-restart.feature"),
        "PUR-CHOICE-003",
        &[
            "Given a driver has an outstanding donor part offer",
            "When police start a pursuit before the part is granted",
            "Then the pending request grants nothing and the offer is withdrawn",
            "Then a new offer after release can be accepted",
        ],
        pursuit_refuses_an_offered_donor_and_its_queued_accept,
    );
}

// Spec: PUR-CHOICE-003
#[test]
fn pursuit_refuses_an_offered_donor_and_its_queued_accept() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, p) = setup(&empty);
    let collected = BTreeSet::new();
    let donor = key("DonorCar_101");
    offer_pass(&mut listener, &[(p, site(19))], &collected, Some(0.));
    let call = prompt_call(
        listener.players.objects().scene(SCENE).unwrap(),
        selector_of(&listener, 21),
        p,
        0,
    );
    let prompt = |l: &PlayerListener| l.collectible_prompt(&l.players, call.span()).unwrap();
    assert_eq!(prompt(&listener), Prompt::Accepted(p, donor));
    listener.collectibles.accept(p, donor);
    super::super::pursuits::tests::hold_for_admission(&mut listener, p);
    assert_eq!(prompt(&listener), Prompt::Consumed);
    let content = listener
        .progression
        .as_ref()
        .unwrap()
        .collectibles
        .clone()
        .unwrap();
    listener
        .advance_cinematics(&content, &collected, 1000)
        .unwrap();
    assert!(listener.collectibles.accepts.is_empty());
    assert!(listener.collectibles.runs.is_empty());
    assert!(listener.story_pending.is_empty());
    assert_eq!(
        offer_pass(&mut listener, &[(p, site(19))], &collected, Some(0.)),
        [(DONOR_OFFER, false)]
    );
    listener.pursuit = Default::default();
    assert_eq!(prompt(&listener), Prompt::Consumed);
    assert_eq!(
        offer_pass(&mut listener, &[(p, site(19))], &collected, Some(0.)),
        [(DONOR_OFFER, true)]
    );
    assert_eq!(prompt(&listener), Prompt::Accepted(p, donor));
}

/// A vista's accept withdraws its offer and completes the spot when the
/// cinematic's result time (2 s) has run, once; a repeated accept while the
/// cinematic runs adds nothing.
#[test]
fn a_vista_completes_after_its_cinematic_result_time() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let none = BTreeSet::new();
    let content = listener
        .progression
        .as_ref()
        .unwrap()
        .collectibles
        .clone()
        .unwrap();
    let vista = [(participant, site(15))];
    offer_pass(&mut listener, &vista, &none, Some(0.));
    listener.collectibles.accept(participant, key("Vista_101"));
    listener
        .advance_cinematics(&content, &none, 10_000)
        .unwrap();
    assert_eq!(
        offer_pass(&mut listener, &vista, &none, Some(0.)),
        [(VISTA_OFFER, false)],
        "the cinematic holds the participant's offers"
    );
    listener.collectibles.accept(participant, key("Vista_101"));
    listener
        .advance_cinematics(&content, &none, 11_999)
        .unwrap();
    assert!(listener.story_pending.is_empty());
    listener
        .advance_cinematics(&content, &none, 12_000)
        .unwrap();
    assert_eq!(listener.story_pending.len(), 1);
    assert!(matches!(
        listener.story_pending[0].action,
        crate::net::items::story::Action::Collect { key: k } if k == key("Vista_101")
    ));
    listener
        .advance_cinematics(&content, &none, 13_000)
        .unwrap();
    assert_eq!(listener.story_pending.len(), 1, "one result");
    // After the result the spot is offered again (a collected vista prompts).
    let collected = BTreeSet::from([key("Vista_101")]);
    assert_eq!(
        offer_pass(&mut listener, &vista, &collected, Some(0.)),
        [(VISTA_OFFER, true)]
    );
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
        reminders: vec![],
        out_driving: vec![],
        result_latches: vec![],
        won_feedback: vec![],
        result_forks: vec![],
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
    // The offered prompt's accept completes a donor car at once (E1285:
    // collected 0.3-0.5 s after the accept).
    let none = BTreeSet::new();
    assert_eq!(
        offer_pass(&mut listener, &[(participant, site(19))], &none, Some(2.)),
        [(DONOR_OFFER, true)]
    );
    listener.collectibles.accept(participant, donor);
    let content = listener
        .progression
        .as_ref()
        .unwrap()
        .collectibles
        .clone()
        .unwrap();
    listener.advance_cinematics(&content, &none, 1_000).unwrap();
    assert_eq!(listener.story_pending.len(), 1);
    // Until the commit the offer stands: its withdrawal follows the
    // collected notification in the commit's frame.
    assert!(offer_pass(&mut listener, &[(participant, site(19))], &none, Some(2.)).is_empty());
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
    // E1285 frame order: the collected notification, the family counter
    // (here the donut family, first sent), the withdrawn prompt, then the
    // underground message (method 2).
    let order: Vec<_> = listener
        .outbound
        .rpcs
        .iter()
        .map(|call| match call {
            HostRpc::ModeNotification(n) => {
                format!(
                    "{}:{}",
                    serializer_of(&listener, n.endpoint.selector),
                    n.enabled
                )
            }
            HostRpc::GameMode(c) => format!("call m{}", c.method),
            _ => "other".into(),
        })
        .collect();
    assert_eq!(order, ["20:true", "call m0", "22:false", "call m2"]);
    assert!(listener.collectibles.offered.is_empty());
    let announced: Vec<_> = listener
        .outbound
        .rpcs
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

/// A constructed spot logic on the test scene: root plus one channel
/// reference to `channel`, spawned with sub-ID `sub_id`.
fn spot_logic(
    sub_id: u32,
    local_index: u16,
    channel: usize,
) -> nfs_content::collectibles::SpotLogic {
    use nfs_content::participant_logic::{Channel, Field, Layout, Owner};
    use nfs_world::replication::entity::{Kind, creation::Asset};
    nfs_content::collectibles::SpotLogic {
        layout: Layout {
            asset: Asset {
                bundle: 7,
                type_id: 3404,
                local_index,
            },
            catalog: vec![(3404, 16)],
            scene_content_key: SCENE,
            owner: Owner::Scene,
            bus_count: 1,
            fields: vec![
                Field {
                    kind: Kind::Root,
                    channel: None,
                },
                Field {
                    kind: Kind::RpcReference,
                    channel: Some(Channel::Scene {
                        content_key: SCENE,
                        serializer: channel,
                    }),
                },
            ],
        },
        sub_id,
    }
}

/// The vista of `content()` with its three spot logics (E1285 Vista_021:
/// message 4, speed check 2, HUD 3).
fn logic_content() -> crate::collectibles::Content {
    let mut content = content_source();
    let vista = content
        .spots
        .iter_mut()
        .find(|s| s.id == "Vista_101")
        .unwrap();
    vista.logics = nfs_content::collectibles::SpotLogics {
        message: Some(spot_logic(4, 2, 30)),
        speed_check: Some(spot_logic(2, 1, 31)),
        hud: Some(spot_logic(3, 0, 32)),
    };
    content.message_seconds = Some(0.5);
    crate::collectibles::Content::new(content).unwrap()
}

/// (blueprint, sub-ID, participant) of an entity creation.
fn created(record: &nfs_world::replication::Record) -> (u16, u32, u16) {
    let Some(replication::Initial::Entity { prefix, fields }) = &record.initial else {
        panic!("entity creation")
    };
    let Some(nfs_world::replication::entity::Initial::Root { reference, .. }) = fields.first()
    else {
        panic!("root field")
    };
    (prefix.blueprint, prefix.sub_id, *reference)
}

/// The speed-check logic lives while the participant is inside a prompt
/// spot and the HUD logic while it is in the checked set, each created once
/// with the spot scene as blueprint and its spawner's sub-ID (E1285:
/// created at entry and at the speed check, deleted on leaving); a departed
/// participant's logics go.
#[test]
fn prompt_spot_logics_follow_the_participant() {
    let (_, _, empty) = crate::progression::tests::local();
    let (listener, participant) = setup(&empty);
    let content = logic_content();
    let scene = listener.players.objects().scene(SCENE).unwrap();
    let mut players = listener.players.clone();
    let mut logics = BTreeMap::new();
    let mut until = BTreeMap::new();
    let vista = key("Vista_101");
    let inside = BTreeSet::from([(participant, vista)]);
    let none = BTreeSet::new();
    let mut step =
        |checking: &BTreeSet<(u16, u32)>, slow: &BTreeSet<(u16, u32)>, players: &mut _| {
            spot_logic_changes(
                &content,
                players,
                &mut logics,
                &mut until,
                [(Logic::SpeedCheck, checking), (Logic::Hud, slow)],
                (&BTreeSet::new(), 1_000),
            )
            .unwrap()
        };
    let (records, deleted) = step(&inside, &none, &mut players);
    assert!(deleted.is_empty());
    assert_eq!(
        records.iter().map(created).collect::<Vec<_>>(),
        [(scene, 2, participant)]
    );
    let speed_check = records[0].id;
    let (records, _) = step(&inside, &inside, &mut players);
    assert_eq!(
        records.iter().map(created).collect::<Vec<_>>(),
        [(scene, 3, participant)]
    );
    let hud = records[0].id;
    let (records, deleted) = step(&inside, &inside, &mut players);
    assert!(records.is_empty() && deleted.is_empty(), "created once");
    let (records, deleted) = step(&inside, &none, &mut players);
    assert!(records.is_empty());
    assert_eq!(deleted, [hud], "faster than the speed check");
    let (_, deleted) = step(&none, &none, &mut players);
    assert_eq!(deleted, [speed_check], "left the volume");
    assert!(players.objects().get(speed_check).is_none());
    // A departed participant's logics go without a wanted change.
    step(&inside, &inside, &mut players);
    assert_eq!(logics.len(), 2);
    let gone = spot_logic_changes(
        &content,
        &mut players,
        &mut logics,
        &mut until,
        [(Logic::SpeedCheck, &none), (Logic::Hud, &none)],
        (&BTreeSet::new(), 1_000),
    )
    .unwrap();
    assert_eq!(gone.1.len(), 2);
    assert!(logics.is_empty());
}

/// A completion creates the spot's message logic for the completing
/// participant with the collected notifications and deletes it after its
/// lifetime (0.5 s); a replayed commit creates none.
#[tokio::test]
async fn a_completion_creates_its_message_logic_for_half_a_second() {
    let (repository, account, empty) = crate::progression::tests::local();
    let repository = Arc::new(repository);
    let (mut listener, participant) = setup(&empty);
    let mut progression = (**listener.progression.as_ref().unwrap()).clone();
    progression.collectibles = Some(Arc::new(logic_content()));
    listener.progression = Some(Arc::new(progression));
    let profile = service(repository.clone(), account);
    let vista = key("Vista_101");
    let scene = listener.players.objects().scene(SCENE).unwrap();
    assert!(
        listener
            .collect(participant, vista, &BTreeSet::new())
            .unwrap()
    );
    let request = listener.take_story().unwrap();
    let committed = profile
        .story_for_test(&request, Timestamp(10))
        .await
        .unwrap();
    listener.world_ms = 20_000;
    listener.story_committed(&request, committed).unwrap();
    let created_now: Vec<_> = listener
        .outbound
        .sections
        .iter()
        .flat_map(|s| s.records.iter().map(created))
        .collect();
    assert_eq!(created_now, [(scene, 4, participant)]);
    let ghost = listener.outbound.sections[0].records[0].id;
    assert_eq!(listener.collectibles.message_until[&ghost], 20_500);
    // A replayed commit (no change) creates none.
    listener.outbound.sections.clear();
    let replay = profile
        .story_for_test(&request, Timestamp(11))
        .await
        .unwrap();
    listener.story_committed(&request, replay).unwrap();
    assert!(
        listener
            .outbound
            .sections
            .iter()
            .all(|s| s.records.is_empty())
    );
    // The lifetime runs out.
    let content = logic_content();
    let none = BTreeSet::new();
    let mut players = listener.players.clone();
    let (_, deleted) = spot_logic_changes(
        &content,
        &mut players,
        &mut listener.collectibles.logics,
        &mut listener.collectibles.message_until,
        [(Logic::SpeedCheck, &none), (Logic::Hud, &none)],
        (&BTreeSet::new(), 20_499),
    )
    .unwrap();
    assert!(deleted.is_empty());
    let (_, deleted) = spot_logic_changes(
        &content,
        &mut players,
        &mut listener.collectibles.logics,
        &mut listener.collectibles.message_until,
        [(Logic::SpeedCheck, &none), (Logic::Hud, &none)],
        (&BTreeSet::new(), 20_500),
    )
    .unwrap();
    assert_eq!(deleted, [ghost]);
}

/// `content()` with Donut_101's replicated game mode (the constructed
/// `donutgamemode` shape) on the test scene: launcher 34, mode channels
/// 35-37, HUD channel 38, add-to-set channel 39, Gameplay bindings 40-42.
fn donut_mode_content() -> crate::collectibles::Content {
    crate::collectibles::Content::new(donut_mode_content_source()).unwrap()
}

fn donut_mode_content_source() -> nfs_content::collectibles::Content {
    use nfs_content::events::Binding;
    let mut mode = crate::collectibles::modes::tests::donut_mode();
    mode.scene_content_key = SCENE;
    mode.launcher = 34;
    mode.game_mode.root_bindings = [(SCENE, 40), (SCENE, 41), (SCENE, 42)];
    let rebind = |b: &mut Option<Binding>| {
        if let Some(Binding::Scene {
            content_key,
            serializer,
        }) = b
        {
            *content_key = SCENE;
            *serializer += 30;
        }
    };
    for f in &mut mode.game_mode.layout.fields {
        rebind(&mut f.binding);
    }
    for l in &mut mode.logics {
        for f in &mut l.layout.fields {
            rebind(&mut f.binding);
        }
    }
    let mut source = content_source();
    source.spots[0].mode = Some(mode);
    source
}

fn prompt_mode_content(family: Family) -> (crate::collectibles::Content, u32) {
    let mut source = donut_mode_content_source();
    let mut mode = source.spots[0].mode.take().unwrap();
    let (id, blueprint) = match family {
        Family::Vista => ("Vista_101", "gameplay/collectibles/vistaparticipantlogic"),
        Family::DonorCar => (
            "DonorCar_101",
            "gameplay/collectibles/donorcarparticipantlogic",
        ),
        _ => panic!("prompt fixture family"),
    };
    if family == Family::Vista {
        for class in [
            "ParticipantSequenceSpawnerGameModeStateEntityData",
            "ParticipantStateEntityData",
        ] {
            let mut field = mode.game_mode.layout.fields[1].clone();
            field.class = class.into();
            field.kind = nfs_world::replication::entity::Kind::RpcReferences;
            mode.game_mode.layout.fields.push(field);
        }
    }
    for logic in &mut mode.logics {
        if logic.layout.blueprint == crate::collectibles::modes::tests::LOGIC {
            logic.layout.blueprint = blueprint.into();
        }
    }
    let key = key(id);
    source.spots.iter_mut().find(|s| s.key == key).unwrap().mode = Some(mode);
    (crate::collectibles::Content::new(source).unwrap(), key)
}

/// Admission through the accept owner must be atomic too: the lower-level
/// launch returning false cannot schedule a cinematic result or donor credit.
#[test]
fn prompt_accepts_retry_after_publication_pressure_without_early_results() {
    for family in [Family::Vista, Family::DonorCar] {
        let (_, _, empty) = crate::progression::tests::local();
        let (mut listener, participant) = setup(&empty);
        let (content, key) = prompt_mode_content(family);
        Arc::make_mut(listener.progression.as_mut().unwrap()).collectibles =
            Some(Arc::new(content.clone()));
        let none = BTreeSet::new();
        let before = listener.players.objects().snapshot();
        listener.outbound.entries.clear();
        listener
            .outbound
            .resize_entries(MAX_PENDING, (modes::section_of(vec![], vec![]), vec![]));
        listener.collectibles.accept(participant, key);
        for now in [1_000, 4_000] {
            listener.world_ms = now;
            listener.advance_cinematics(&content, &none, now).unwrap();
            assert_eq!(
                listener.collectibles.accepts,
                VecDeque::from([(participant, key)])
            );
            assert!(listener.collectibles.runs.is_empty());
            assert!(listener.collectibles.cinematics.is_empty());
            assert!(listener.story_pending.is_empty());
            assert_eq!(listener.players.objects().snapshot(), before);
        }
        listener.outbound.entries.clear();
        listener.world_ms = 5_000;
        listener.advance_cinematics(&content, &none, 5_000).unwrap();
        assert!(listener.collectibles.accepts.is_empty());
        assert_eq!(listener.collectibles.runs.len(), 1);
        assert!(!listener.outbound.entries.is_empty());
        if family == Family::Vista {
            assert_eq!(listener.collectibles.cinematics[&(participant, key)], 7_000);
            assert!(listener.story_pending.is_empty());
            listener.advance_cinematics(&content, &none, 6_999).unwrap();
            assert!(listener.story_pending.is_empty());
            listener.advance_cinematics(&content, &none, 7_000).unwrap();
        }
        assert_eq!(listener.story_pending.len(), 1);
        listener.advance_cinematics(&content, &none, 8_000).unwrap();
        assert_eq!(
            listener.story_pending.len(),
            1,
            "one result after admission"
        );
    }
}

#[test]
fn cinematic_timer_capacity_is_reserved_before_launching_the_mode() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let (content, key) = prompt_mode_content(Family::Vista);
    Arc::make_mut(listener.progression.as_mut().unwrap()).collectibles =
        Some(Arc::new(content.clone()));
    listener.collectibles.cinematics = (0..crate::collectibles::MAX_TRACKED)
        .map(|index| ((participant, index as u32), u64::MAX))
        .collect();
    let before = listener.players.objects().snapshot();
    let none = BTreeSet::new();
    listener.collectibles.accept(participant, key);
    listener.advance_cinematics(&content, &none, 1_000).unwrap();
    assert_eq!(
        listener.collectibles.accepts,
        VecDeque::from([(participant, key)])
    );
    assert!(listener.collectibles.runs.is_empty());
    assert!(listener.outbound.entries.is_empty());
    assert_eq!(listener.players.objects().snapshot(), before);
    listener.collectibles.cinematics.clear();
    listener.world_ms = 2_000;
    listener.advance_cinematics(&content, &none, 2_000).unwrap();
    assert!(listener.collectibles.accepts.is_empty());
    assert_eq!(listener.collectibles.runs.len(), 1);
    assert_eq!(listener.collectibles.cinematics[&(participant, key)], 4_000);
}

#[test]
fn donor_worker_capacity_is_reserved_before_launching_the_mode() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let (content, key) = prompt_mode_content(Family::DonorCar);
    Arc::make_mut(listener.progression.as_mut().unwrap()).collectibles =
        Some(Arc::new(content.clone()));
    let none = BTreeSet::new();
    listener
        .collect(
            participant,
            nfs_content::collectibles::key("Donut_101"),
            &none,
        )
        .unwrap();
    let request = listener.story_pending.pop_front().unwrap();
    listener.story_pending = std::iter::repeat_n(request, MAX_PENDING).collect();
    let before = listener.players.objects().snapshot();
    listener.collectibles.accept(participant, key);
    listener.advance_cinematics(&content, &none, 1_000).unwrap();
    assert_eq!(
        listener.collectibles.accepts,
        VecDeque::from([(participant, key)])
    );
    assert!(listener.collectibles.runs.is_empty());
    assert!(listener.outbound.entries.is_empty());
    assert_eq!(listener.players.objects().snapshot(), before);
    listener.story_pending.clear();
    listener.world_ms = 2_000;
    listener.advance_cinematics(&content, &none, 2_000).unwrap();
    assert!(listener.collectibles.accepts.is_empty());
    assert_eq!(listener.collectibles.runs.len(), 1);
    assert_eq!(listener.story_pending.len(), 1);
}

/// What one queued entry carries: its created blueprints' (sub-ID, kind),
/// deleted ghosts and its calls as (target, selector, method, reference).
type Entry = (Vec<(u32, u16)>, Vec<u16>, Vec<(u16, u16, u32, Option<u16>)>);
fn entries(listener: &mut PlayerListener) -> Vec<Entry> {
    listener
        .outbound
        .entries
        .drain(..)
        .map(|(section, calls)| {
            (
                section
                    .records
                    .iter()
                    .filter_map(|r| match &r.initial {
                        Some(replication::Initial::Entity { prefix, .. }) => {
                            Some((prefix.sub_id, prefix.asset.type_id))
                        }
                        _ => None,
                    })
                    .collect(),
                section.deleted.clone(),
                calls
                    .iter()
                    .filter_map(|c| match c {
                        HostRpc::GameMode(c) => Some((c.target, c.selector, c.method, c.reference)),
                        _ => None,
                    })
                    .collect(),
            )
        })
        .collect()
}

/// The donut spot's game mode follows the official E1285 cycle: the launch
/// creations (HUD, add-to-set, mode, participant logic) the frame after the
/// entry, the launcher call two frames later; a credited completion's end
/// frame rides its commit around the collected notification and counter
/// (state A leave, collected, counter, state B join, root methods 1 and 7),
/// deletes the participant logic and updates the HUD, and the mode goes
/// 0.15 s later; the HUD and add-to-set logics go after the leave. A
/// revisit runs the same cycle without credit; a leave ends a running mode
/// and deletes every logic in its end frame.
#[tokio::test]
async fn a_donut_spot_runs_its_game_mode_in_the_official_order() {
    let (repository, account, empty) = crate::progression::tests::local();
    let repository = Arc::new(repository);
    let (mut listener, participant) = setup(&empty);
    let mut progression = (**listener.progression.as_ref().unwrap()).clone();
    let content = donut_mode_content()
        .with_sound(spot_logic(1, 0, 1).layout)
        .unwrap();
    progression.collectibles = Some(Arc::new(content.clone()));
    listener.progression = Some(Arc::new(progression));
    let profile = service(repository.clone(), account);
    let donut = key("Donut_101");
    let inside = [(participant, site(10))];
    let none = BTreeSet::new();
    let scene = listener.players.objects().scene(SCENE).unwrap();
    listener
        .reconcile_collectible_sounds(&content, &BTreeSet::from([participant]))
        .unwrap();
    let sound = listener.collectibles.sounds[&participant];
    let sound_entry = listener.outbound.entries.pop_front().unwrap();
    assert_eq!(created(&sound_entry.0.records[0]), (scene, 1, participant));
    let selector = |l: &PlayerListener, s| l.players.objects().scene_endpoint(SCENE, s).unwrap().1;
    // Launch: four creations in one entry, in the official order.
    listener.world_ms = 1_000;
    listener
        .advance_spot_modes(&content, &none, &inside, 1_000)
        .unwrap();
    let launched = entries(&mut listener);
    assert_eq!(launched.len(), 1);
    assert_eq!(
        launched[0].0,
        [(15, 3404), (14, 3404), (2, 3399), (1, 3404)]
    );
    let run = listener.collectibles.runs[&(participant, donut)].clone();
    let gm = run.game_mode.unwrap();
    // Created once while inside; the launcher learns the mode 0.2 s after
    // the creations were taken (here drained before the 1.1 s pass, which
    // observes it one tick after the frame that carried them).
    assert!(run.launch_at.is_none());
    listener.world_ms = 1_100;
    listener
        .advance_spot_modes(&content, &none, &inside, 1_100)
        .unwrap();
    assert!(entries(&mut listener).is_empty());
    listener.world_ms = 1_249;
    listener
        .advance_spot_modes(&content, &none, &inside, 1_249)
        .unwrap();
    assert!(entries(&mut listener).is_empty());
    listener.world_ms = 1_250;
    listener
        .advance_spot_modes(&content, &none, &inside, 1_250)
        .unwrap();
    assert_eq!(
        entries(&mut listener),
        [(
            vec![],
            vec![],
            vec![(scene, selector(&listener, 34), 4, Some(gm))]
        )]
    );
    // A credited completion: the end frame rides the commit.
    assert!(listener.collect(participant, donut, &none).unwrap());
    listener
        .collectibles
        .runs
        .get_mut(&(participant, donut))
        .unwrap()
        .phase = modes::Phase::Crediting;
    let request = listener.take_story().unwrap();
    let committed = profile
        .story_for_test(&request, Timestamp(10))
        .await
        .unwrap();
    listener.world_ms = 5_000;
    listener.outbound.rpcs.clear();
    listener.story_committed(&request, committed).unwrap();
    let mut sounds = vec![];
    let calls: Vec<_> = listener
        .outbound
        .rpcs
        .drain(..)
        .filter_map(|c| match c {
            HostRpc::GameMode(c) => Some((c.target, c.selector, c.method, c.reference)),
            HostRpc::ModeNotification(n) => Some((n.endpoint.scene, n.endpoint.selector, 0, None)),
            HostRpc::Event(fire) => {
                sounds.push(fire);
                None
            }
            other => panic!("call kind {other:?}"),
        })
        .collect();
    assert_eq!(
        sounds,
        [nfs_world::logic::Fire {
            events: nfs_world::logic::Events::one(0),
            player: None,
            target: nfs_world::logic::EntityRef {
                ghost: sound,
                entity: 1
            }
        }]
    );
    let collected_selector = selector(&listener, 11);
    let counter_selector = selector(&listener, 14);
    assert_eq!(
        calls,
        [
            (gm, 1, 1, Some(participant)),
            (scene, collected_selector, 0, None),
            (scene, counter_selector, 0, None),
            (gm, 2, 0, Some(participant)),
            (gm, 0, 1, None),
            (gm, 0, 7, None),
        ]
    );
    let deleted: Vec<u16> = listener
        .outbound
        .sections
        .iter()
        .flat_map(|s| s.deleted.clone())
        .collect();
    assert_eq!(deleted, [run.logic.unwrap()]);
    let updated: Vec<u16> = listener
        .outbound
        .sections
        .iter()
        .flat_map(|s| {
            s.records
                .iter()
                .filter(|r| r.initial.is_none())
                .map(|r| r.id)
        })
        .collect();
    assert_eq!(updated, [run.hud.unwrap()], "the HUD shows (true, 1)");
    // The participant logic leaves with the HUD update and the message logic,
    // in the datagram of the end calls (E1285); no root `s0 m3`.
    let first = listener.outbound.sections.front().unwrap();
    assert_eq!(first.deleted, [run.logic.unwrap()]);
    assert!(first.records.iter().any(|r| r.id == run.hud.unwrap()));
    assert_eq!(
        listener.outbound.sections.len(),
        1,
        "no trailing deletion section"
    );
    assert!(!calls.contains(&(gm, 0, 3, Some(participant))));
    listener.outbound.sections.clear();
    let collected = BTreeSet::from([donut]);
    // The mode goes 0.15 s after the end frame, once the client acknowledged it.
    listener.spot_modes_acked(vec![modes::Acknowledgement::Mode((participant, donut))]);
    listener
        .advance_spot_modes(&content, &collected, &inside, 5_149)
        .unwrap();
    assert!(entries(&mut listener).is_empty());
    listener
        .advance_spot_modes(&content, &collected, &inside, 5_150)
        .unwrap();
    assert_eq!(entries(&mut listener), [(vec![], vec![gm], vec![])]);
    // The leave: the HUD and add-to-set logics go 0.1 s later.
    listener
        .advance_spot_modes(&content, &collected, &[], 6_000)
        .unwrap();
    assert!(entries(&mut listener).is_empty());
    listener
        .advance_spot_modes(&content, &collected, &[], 6_100)
        .unwrap();
    assert_eq!(
        entries(&mut listener),
        [(
            vec![],
            vec![run.hud.unwrap(), run.add_to_set.unwrap()],
            vec![]
        )]
    );
    assert!(listener.collectibles.runs.is_empty());
    // A revisit: the same launch, the end frame without credit.
    listener.world_ms = 7_000;
    listener
        .advance_spot_modes(&content, &collected, &inside, 7_000)
        .unwrap();
    assert_eq!(entries(&mut listener)[0].0.len(), 4);
    let revisit = listener.collectibles.runs[&(participant, donut)].clone();
    let gm = revisit.game_mode.unwrap();
    listener
        .revisit_end(&content, &collected, participant, donut, 9_000)
        .unwrap();
    assert_eq!(
        listener
            .outbound
            .entries
            .iter()
            .flat_map(|(_, calls)| calls)
            .filter_map(|call| match call {
                HostRpc::Event(fire) => Some(fire),
                _ => None,
            })
            .collect::<Vec<_>>(),
        sounds.iter().collect::<Vec<_>>(),
        "a revisit repeats the result sound, without credit"
    );
    assert_eq!(
        entries(&mut listener),
        [(
            vec![],
            vec![revisit.logic.unwrap()],
            vec![
                (gm, 1, 1, Some(participant)),
                (gm, 2, 0, Some(participant)),
                (gm, 0, 1, None),
                (gm, 0, 7, None),
            ]
        )]
    );
    listener.spot_modes_acked(vec![modes::Acknowledgement::Mode((participant, donut))]);
    listener
        .advance_spot_modes(&content, &collected, &[], 10_000)
        .unwrap();
    listener
        .advance_spot_modes(&content, &collected, &[], 10_100)
        .unwrap();
    entries(&mut listener);
    // A leave while the mode runs ends it and deletes every logic at once.
    listener.world_ms = 11_000;
    listener
        .advance_spot_modes(&content, &collected, &inside, 11_000)
        .unwrap();
    entries(&mut listener);
    let aborted = listener.collectibles.runs[&(participant, donut)].clone();
    let gm = aborted.game_mode.unwrap();
    listener
        .advance_spot_modes(&content, &collected, &[], 11_500)
        .unwrap();
    assert!(
        listener
            .outbound
            .entries
            .iter()
            .flat_map(|(_, calls)| calls)
            .all(|call| !matches!(call, HostRpc::Event(_))),
        "leaving an unfinished donut does not play the success sound"
    );
    let ended = entries(&mut listener);
    assert_eq!(
        ended[0].1,
        [
            aborted.logic.unwrap(),
            aborted.hud.unwrap(),
            aborted.add_to_set.unwrap()
        ]
    );
    assert_eq!(
        ended[0].2,
        [
            (gm, 1, 1, Some(participant)),
            (gm, 2, 0, Some(participant)),
            (gm, 0, 1, None),
            (gm, 0, 7, None),
        ]
    );
}

/// An event removes the free-roam sound and departure creates a fresh,
/// participant-bound one. Output backpressure must preserve both the owned
/// object and its lifecycle until its deletion can be published.
#[test]
fn donut_sound_lifecycle_is_owned_and_atomic() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let content = content().with_sound(spot_logic(1, 0, 1).layout).unwrap();
    let wanted = BTreeSet::from([participant]);
    listener
        .reconcile_collectible_sounds(&content, &wanted)
        .unwrap();
    let ghost = listener.collectibles.sounds[&participant];
    let (created, _) = listener.outbound.entries.pop_front().unwrap();
    let Some(replication::Initial::Entity { prefix, fields }) = &created.records[0].initial else {
        panic!("sound")
    };
    let (scene, selector) = listener.players.objects().scene_endpoint(SCENE, 1).unwrap();
    assert_eq!(
        (prefix.blueprint, prefix.sub_id, prefix.owner),
        (scene, 1, None)
    );
    assert!(
        matches!(fields[0], replication::entity::Initial::Root { reference, .. } if reference == participant)
    );
    assert!(
        matches!(fields[1], replication::entity::Initial::RpcReference { reference, target_selector, .. } if reference == scene && target_selector == selector)
    );
    listener
        .reconcile_collectible_sounds(&content, &wanted)
        .unwrap();
    assert!(
        listener.outbound.entries.is_empty(),
        "one sound per participant"
    );
    listener
        .outbound
        .resize_entries(MAX_PENDING, (modes::section_of(vec![], vec![]), vec![]));
    listener
        .reconcile_collectible_sounds(&content, &BTreeSet::new())
        .unwrap();
    assert_eq!(listener.collectibles.sounds[&participant], ghost);
    assert!(listener.players.objects().get(ghost).is_some());
    listener.outbound.entries.clear();
    listener
        .reconcile_collectible_sounds(&content, &BTreeSet::new())
        .unwrap();
    assert!(listener.collectibles.sounds.is_empty());
    assert_eq!(
        listener.outbound.entries.pop_front().unwrap().0.deleted,
        [ghost]
    );
    assert!(listener.players.objects().get(ghost).is_none());
    listener
        .reconcile_collectible_sounds(&content, &wanted)
        .unwrap();
    let recreated = listener.collectibles.sounds[&participant];
    assert_ne!(recreated, ghost);
    assert!(listener.players.objects().get(recreated).is_some());
}

#[test]
fn cinematic_membership_withdraws_notification_gates_and_preserves_activity_occupancy() {
    use nfs_content::events::discovery::{membership, volumes::Binding};
    use nfs_world::replication::sublevel;
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let (template, _, _) = super::super::prologue::tests::setup();
    let mut prologue = (**template.prologue.as_ref().unwrap()).clone();
    let identity = nfs_content::scoring::events::Identity {
        asset: "constructed/manager".into(),
        index: 0,
        instances: vec![],
    };
    let program: membership::Program = serde_json::from_value(serde_json::json!({
        "ops": [ {"Fact": {"Player": identity}}, {"Fact": {"GameMode": {"categories": [42], "all": false}}}, {"Combine": ["Difference", 0, 1]} ], "ranges": [], "empty_sets": []
    })).unwrap();
    prologue.volumes = crate::prologue::volumes::WorldVolumes {
        spots: BTreeSet::from([site(10), site(59)]),
        activities: BTreeSet::from([site(60), site(61), site(62)]),
        events: BTreeSet::from([site(63)]),
        spot_memberships: [10, 59]
            .map(|index| Binding {
                endpoint: site(index),
                program: program.clone(),
            })
            .to_vec(),
        spot_player_manager: Some(identity),
        driving_order: vec![site(10), site(59), site(60), site(61), site(62)],
        ..Default::default()
    };
    let activity_scene = nfs_content::assets::scene_key("levels/genesis01/activities");
    let event_scene = nfs_content::assets::scene_key("levels/genesis01/events");
    let collectible_scene = nfs_content::assets::scene_key("levels/genesis01/collectibles");
    prologue.mode_notifications = [
        (event_scene, 2),
        (event_scene, 10),
        (collectible_scene, 2),
        (activity_scene, 1),
    ]
    .map(|(scene, serializer)| {
        (
            scene,
            nfs_content::events::intro::ModeNotification {
                serializer,
                categories: BTreeSet::from([42]),
                all: false,
            },
        )
    })
    .to_vec();
    for (ordinal, (scene, count)) in [
        (event_scene, 11),
        (collectible_scene, 3),
        (activity_scene, 2),
    ]
    .into_iter()
    .enumerate()
    {
        let source_id = 2000 + ordinal as u16;
        let mut fields = vec![sublevel::Kind::RpcBool; count];
        fields[0] = sublevel::Kind::Noop;
        let profiles = sublevel::Content::new(vec![(
            scene,
            sublevel::Profile::new(false, &fields).unwrap(),
        )])
        .unwrap();
        let creation = sublevel::ordinary::creation(
            source_id,
            scene,
            None,
            nfs_protocol::world::rpc::Serial::new(0).unwrap(),
            &sublevel::ordinary::unpopulated(profiles.profile(scene).unwrap()).unwrap(),
            &profiles,
        )
        .unwrap();
        listener
            .players
            .create_scenes(&[source_id], vec![creation], &profiles)
            .unwrap();
    }
    let mut activities = crate::activities::tests::activities();
    for (index, activity) in activities.activities.iter_mut().enumerate() {
        activity.volume = site(60 + index);
    }
    let content = donut_mode_content();
    let mut progression = (**listener.progression.as_ref().unwrap()).clone();
    progression.collectibles = Some(Arc::new(content.clone()));
    progression.activities = Some(Arc::new(
        crate::activities::Content::new(activities).unwrap(),
    ));
    listener.progression = Some(Arc::new(progression));
    listener.prologue = Some(Arc::new(prologue));
    let mut volumes = super::super::prologue::volumes::State::normal_for_test(participant);
    let mut state = listener.collectibles.clone();
    listener
        .stage_cinematic_membership(
            &content,
            &listener.players,
            &mut state,
            &mut volumes,
            participant,
        )
        .unwrap();
    volumes.commit(
        &listener.prologue.as_ref().unwrap().volumes,
        &[super::super::prologue::volumes::Change {
            participant: Some(participant),
            site: site(63),
            join: true,
        }],
        |_| true,
    );
    listener.world_volumes = volumes.clone();
    listener
        .advance_spot_modes(
            &content,
            &BTreeSet::new(),
            &[(participant, site(10))],
            1_000,
        )
        .unwrap();
    state = listener.collectibles.clone();
    let calls = listener
        .stage_cinematic_membership(
            &content,
            &listener.players,
            &mut state,
            &mut volumes,
            participant,
        )
        .unwrap();
    let scene = listener.players.objects().scene(SCENE).unwrap();
    let selector = |index| {
        listener
            .players
            .objects()
            .scene_endpoint(SCENE, index)
            .unwrap()
            .1
    };
    let activity_ghost = listener.players.objects().scene(activity_scene).unwrap();
    let event_ghost = listener.players.objects().scene(event_scene).unwrap();
    let collectible_ghost = listener.players.objects().scene(collectible_scene).unwrap();
    let describe = |calls: Vec<HostRpc>| {
        calls
            .into_iter()
            .map(|call| match call {
                HostRpc::GameMode(call) => {
                    (call.target, call.selector, call.method, call.reference)
                }
                _ => panic!("mode call"),
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        describe(calls),
        [
            (event_ghost, 1, 0, None),
            (event_ghost, 9, 0, None),
            (scene, selector(10), 1, Some(participant)),
            (collectible_ghost, 1, 0, None),
            (scene, selector(59), 1, Some(participant)),
            (activity_ghost, 0, 0, None)
        ]
    );
    assert!(
        volumes.member(participant, site(62)),
        "narrative volume remains"
    );
    assert!(
        volumes.member(participant, site(63)),
        "event volume remains"
    );
    assert!(!volumes.member(participant, site(10)));
    assert!(
        !volumes.member(participant, site(59)),
        "notification gate withdraws"
    );
    for index in [60, 61] {
        assert!(
            volumes.member(participant, site(index)),
            "activity main volume remains"
        );
    }
    state
        .runs
        .get_mut(&(participant, key("Donut_101")))
        .unwrap()
        .phase = modes::Phase::Ended;
    let calls = listener
        .stage_cinematic_membership(
            &content,
            &listener.players,
            &mut state,
            &mut volumes,
            participant,
        )
        .unwrap();
    assert_eq!(
        describe(calls),
        [
            (event_ghost, 1, 1, None),
            (event_ghost, 9, 1, None),
            (scene, selector(10), 0, Some(participant)),
            (collectible_ghost, 1, 1, None),
            (scene, selector(59), 0, Some(participant)),
            (activity_ghost, 0, 1, None)
        ]
    );
    for index in [10, 59, 60, 61, 62, 63] {
        assert!(volumes.member(participant, site(index)));
    }
}

/// The speed check's first evaluation (E1285, all 8 donor cars): a car
/// entering at the check's speed or faster is offered and withdrawn in the
/// creation tick (m0 then m1); a slower one is offered once; a later pass
/// repeats nothing, and a collected donor car offers nothing even then.
#[test]
fn a_fast_entry_offers_and_withdraws_in_the_speed_checks_first_tick() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let none = BTreeSet::new();
    let donor = [(participant, site(19))];
    assert_eq!(
        offer_pass(&mut listener, &donor, &none, Some(20.)),
        [(DONOR_OFFER, true), (DONOR_OFFER, false)]
    );
    assert!(offer_pass(&mut listener, &donor, &none, Some(20.)).is_empty());
    assert_eq!(
        offer_pass(&mut listener, &donor, &none, Some(3.)),
        [(DONOR_OFFER, true)],
        "slowing below the speed check offers"
    );
    offer_pass(&mut listener, &[], &none, Some(3.));
    assert_eq!(
        offer_pass(&mut listener, &donor, &none, Some(3.)),
        [(DONOR_OFFER, true)],
        "a slow entry offers once"
    );
    offer_pass(&mut listener, &[], &none, Some(3.));
    let collected = BTreeSet::from([key("DonorCar_101")]);
    assert!(offer_pass(&mut listener, &donor, &collected, Some(20.)).is_empty());
}

/// A spot HUD logic in the `collectibleshudlogic` field order (root, the
/// collected Bool, the channel reference, the family count).
fn hud_logic(
    sub_id: u32,
    local_index: u16,
    channel: usize,
) -> nfs_content::collectibles::SpotLogic {
    use nfs_content::participant_logic::Field;
    use nfs_world::replication::entity::Kind;
    let mut logic = spot_logic(sub_id, local_index, channel);
    logic.layout.fields.insert(
        1,
        Field {
            kind: Kind::BoolProperty,
            channel: None,
        },
    );
    logic.layout.fields.push(Field {
        kind: Kind::I32Property,
        channel: None,
    });
    logic
}

/// The (Bool, I32) values of a HUD creation or update.
fn hud_fields(record: &nfs_world::replication::Record) -> (Option<bool>, Option<i32>) {
    use nfs_world::replication::entity::{Initial, Update};
    let mut values = (None, None);
    match (&record.initial, &record.update) {
        (Some(replication::Initial::Entity { fields, .. }), _) => {
            for field in fields {
                match field {
                    Initial::BoolProperty(v) => values.0 = *v,
                    Initial::I32Property(v) => values.1 = *v,
                    _ => {}
                }
            }
        }
        (None, replication::Update::Entity { fields, .. }) => {
            for field in fields.iter().flatten() {
                match field {
                    Update::BoolProperty(v) => values.0 = *v,
                    Update::I32Property(v) => values.1 = *v,
                    _ => {}
                }
            }
        }
        _ => panic!("entity record"),
    }
    values
}

/// `content()` with the donor car's replicated mode in the installed
/// `donorcargamemode` lifecycle shape (initial state 2, its transition into
/// state 1) and its message, speed-check and HUD logics.
fn donor_content() -> (crate::collectibles::Content, u32) {
    let mut source = donut_mode_content_source();
    let mut mode = source.spots[0].mode.take().unwrap();
    for logic in &mut mode.logics {
        if logic.layout.blueprint == crate::collectibles::modes::tests::LOGIC {
            logic.layout.blueprint = "gameplay/collectibles/donorcarparticipantlogic".into();
        }
    }
    let lifecycle = &mut mode.game_mode.lifecycle;
    lifecycle.initial = 2;
    lifecycle.final_state = 1;
    lifecycle.transitions[0].sources[0].serializer = 2;
    lifecycle.transitions[0].target = Some(nfs_content::events::lifecycle::Endpoint {
        serializer: 1,
        port: 0,
    });
    let donor = key("DonorCar_101");
    let spot = source.spots.iter_mut().find(|s| s.key == donor).unwrap();
    spot.mode = Some(mode);
    spot.logics = nfs_content::collectibles::SpotLogics {
        message: Some(spot_logic(4, 8, 30)),
        speed_check: Some(spot_logic(2, 5, 31)),
        hud: Some(hud_logic(3, 7, 33)),
    };
    source.message_seconds = Some(0.5);
    (crate::collectibles::Content::new(source).unwrap(), donor)
}

fn install(listener: &mut PlayerListener, content: &crate::collectibles::Content) {
    let mut progression = (**listener.progression.as_ref().unwrap()).clone();
    progression.collectibles = Some(Arc::new(content.clone()));
    progression.messages = Some(Arc::new(donor_messages()));
    listener.progression = Some(Arc::new(progression));
}

/// The participant's speed check and HUD on `key`, as the slow pass leaves
/// them (`collected` is the committed table).
fn spot_logics_for(
    listener: &mut PlayerListener,
    content: &crate::collectibles::Content,
    participant: u16,
    key: u32,
    collected: &BTreeSet<u32>,
) -> Vec<nfs_world::replication::Record> {
    let inside = BTreeSet::from([(participant, key)]);
    let mut players = listener.players.clone();
    let (records, _) = spot_logic_changes(
        content,
        &mut players,
        &mut listener.collectibles.logics,
        &mut listener.collectibles.message_until,
        [(Logic::SpeedCheck, &inside), (Logic::Hud, &inside)],
        (collected, 900),
    )
    .unwrap();
    listener.players = players;
    records
}

/// Official E1285, every HUD creation (34/34 completions, 16/16 cinematic
/// re-creations): `collectibleshudlogic` carries the spot's collected flag
/// and the family's committed count, matched by field kind; a restart's
/// first HUD shows the restored table.
#[test]
fn hud_logic_creation_carries_collected_flag_and_family_count() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let mut source = donor_content_source_with_second_donor();
    let first = key("DonorCar_101");
    let second = key("DonorCar_102");
    for spot in &mut source.spots {
        if spot.key == second {
            spot.logics.hud = Some(hud_logic(3, 9, 34));
        }
    }
    let content = crate::collectibles::Content::new(source).unwrap();
    install(&mut listener, &content);
    // One of the two donor cars is collected (a restored table).
    let collected = BTreeSet::from([second]);
    let created = spot_logics_for(&mut listener, &content, participant, first, &collected);
    let hud = created
        .iter()
        .find(|r| {
            Some(r.id)
                == listener
                    .collectibles
                    .logics
                    .get(&(participant, first, Logic::Hud))
                    .copied()
        })
        .unwrap();
    assert_eq!(hud_fields(hud), (Some(false), Some(1)));
    let created = spot_logics_for(&mut listener, &content, participant, second, &collected);
    let hud = created
        .iter()
        .find(|r| {
            Some(r.id)
                == listener
                    .collectibles
                    .logics
                    .get(&(participant, second, Logic::Hud))
                    .copied()
        })
        .unwrap();
    assert_eq!(
        hud_fields(hud),
        (Some(true), Some(1)),
        "a restored spot shows collected"
    );
    // A requested spot that is not committed counts as not collected.
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    install(&mut listener, &content);
    assert!(
        listener
            .collect(participant, first, &BTreeSet::new())
            .unwrap()
    );
    let created = spot_logics_for(
        &mut listener,
        &content,
        participant,
        first,
        &BTreeSet::new(),
    );
    let hud = created
        .iter()
        .find(|r| {
            Some(r.id)
                == listener
                    .collectibles
                    .logics
                    .get(&(participant, first, Logic::Hud))
                    .copied()
        })
        .unwrap();
    assert_eq!(hud_fields(hud), (Some(false), Some(0)));
    // The donut HUD's other field order carries the same values.
    let donut = donut_mode_content();
    let hud = crate::collectibles::hud_value(
        donut.hud_values(key("Donut_101"), &BTreeSet::from([key("Donut_102")])),
        nfs_world::replication::entity::Kind::I32Property,
    );
    assert!(matches!(hud, Some(crate::event_logic::Value::Int(1))));
    let flag = crate::collectibles::hud_value(
        donut.hud_values(key("Donut_101"), &BTreeSet::from([key("Donut_102")])),
        nfs_world::replication::entity::Kind::BoolProperty,
    );
    assert!(matches!(flag, Some(crate::event_logic::Value::Bool(false))));
}

/// `donor_content()` with a second donor car on serializers 23-26.
fn donor_content_source_with_second_donor() -> nfs_content::collectibles::Content {
    let mut source = content_source();
    let donor = source
        .spots
        .iter()
        .find(|s| s.family == Family::DonorCar)
        .unwrap()
        .clone();
    source.spots.push(Spot {
        id: "DonorCar_102".into(),
        key: key("DonorCar_102"),
        volume: Endpoint {
            scene_key: SCENE,
            serializer: 23,
        },
        collected: Endpoint {
            scene_key: SCENE,
            serializer: 24,
        },
        prompt: Some(Endpoint {
            scene_key: SCENE,
            serializer: 25,
        }),
        offer: offer(26, true),
        ..donor
    });
    for spot in &mut source.spots {
        if spot.key == key("DonorCar_101") {
            spot.logics.hud = Some(hud_logic(3, 7, 33));
        }
    }
    source
}

/// A donor car's accepted prompt replicates its game mode (E1285, 8/8): the
/// mode (no root participant, flag set, the participant in selector 1), its
/// participant logic and the message logic in the frame after the accept,
/// with the live HUD updated to (collected, count + 1); the commit's frame is
/// one entry whose calls (launcher, collected, counter, withdrawal, message)
/// run before its deletion of the mode and logic; nothing later deletes
/// again.
#[tokio::test]
async fn donor_accept_updates_the_live_hud_to_collected_in_the_mode_frame() {
    let (repository, account, empty) = crate::progression::tests::local();
    let repository = Arc::new(repository);
    let (mut listener, participant) = setup(&empty);
    let (content, donor) = donor_content();
    install(&mut listener, &content);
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
    let profile = crate::net::items::Service::new(repository.clone(), catalog)
        .with_persistent(Arc::new(tables()))
        .bind(account);
    let none = BTreeSet::new();
    spot_logics_for(&mut listener, &content, participant, donor, &none);
    let hud = listener.collectibles.logics[&(participant, donor, Logic::Hud)];
    assert_eq!(
        offer_pass(&mut listener, &[(participant, site(19))], &none, Some(2.)),
        [(DONOR_OFFER, true)]
    );
    listener.world_ms = 1_000;
    listener.collectibles.accept(participant, donor);
    listener.advance_cinematics(&content, &none, 1_000).unwrap();
    let (section, calls) = listener.outbound.entries.pop_front().unwrap();
    assert!(calls.is_empty() && listener.outbound.entries.is_empty());
    let created: Vec<_> = section
        .records
        .iter()
        .filter_map(|r| match &r.initial {
            Some(replication::Initial::Entity { prefix, .. }) => {
                Some((prefix.sub_id, prefix.asset.type_id))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        created,
        [(2, 3399), (1, 3404), (4, 3404)],
        "mode, logic, message"
    );
    let update = section
        .records
        .iter()
        .find(|r| r.initial.is_none())
        .unwrap();
    assert_eq!(update.id, hud);
    assert_eq!(
        hud_fields(update),
        (Some(true), Some(1)),
        "(true, count + 1)"
    );
    let run = listener.collectibles.runs[&(participant, donor)].clone();
    let gm = run.game_mode.unwrap();
    let Some(replication::Initial::Entity { fields, .. }) = listener
        .players
        .objects()
        .get(gm)
        .map(|o| o.initial.clone())
    else {
        panic!("mode")
    };
    let nfs_world::replication::entity::Initial::GameModeRoot(root) = &fields[0] else {
        panic!("root")
    };
    assert!(root.participants.is_empty() && root.flag);
    assert!(
        matches!(&fields[1], nfs_world::replication::entity::Initial::RpcReferences { references, .. } if references == &[participant])
    );
    assert!(
        matches!(&fields[2], nfs_world::replication::entity::Initial::RpcReferences { references, .. } if references.is_empty())
    );
    // The client acknowledges the donor mode's creation.
    listener.spot_modes_acked(vec![modes::Acknowledgement::Mode((participant, donor))]);
    let request = listener.take_story().unwrap();
    let committed = profile
        .story_for_test(&request, Timestamp(10))
        .await
        .unwrap();
    listener.outbound.rpcs.clear();
    listener.outbound.sections.clear();
    let before = crate::net::players::test_wire::queued(&listener);
    listener.story_committed(&request, committed).unwrap();
    crate::net::players::test_wire::assert_wire_ready(&listener, before);
    assert!(
        listener.outbound.rpcs.is_empty(),
        "every commit call rides the entry"
    );
    let [(section, calls)] = listener
        .outbound
        .entries
        .iter()
        .cloned()
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    assert_eq!(section.deleted, [run.logic.unwrap(), gm]);
    let scene = listener.players.objects().scene(SCENE).unwrap();
    let launcher = listener
        .players
        .objects()
        .scene_endpoint(SCENE, 34)
        .unwrap()
        .1;
    let order: Vec<_> = calls
        .iter()
        .map(|call| match call {
            HostRpc::GameMode(c) if c.method == 4 => {
                assert_eq!(
                    (c.target, c.selector, c.reference),
                    (scene, launcher, Some(gm))
                );
                "launcher".to_owned()
            }
            HostRpc::ModeNotification(n) => {
                format!(
                    "{}:{}",
                    serializer_of(&listener, n.endpoint.selector),
                    n.enabled
                )
            }
            HostRpc::GameMode(c) => format!("call m{}", c.method),
            other => panic!("commit call {other:?}"),
        })
        .collect();
    assert_eq!(
        order,
        ["launcher", "20:true", "call m0", "22:false", "call m2"]
    );
    assert!(listener.players.objects().get(gm).is_none());
    assert!(
        !listener
            .collectibles
            .runs
            .contains_key(&(participant, donor))
    );
    // No later pass deletes the mode again.
    listener.outbound.entries.clear();
    let collected = BTreeSet::from([donor]);
    listener
        .advance_spot_modes(&content, &collected, &[], 5_000)
        .unwrap();
    assert!(listener.outbound.entries.is_empty());
    // Without a live HUD (a fast car), the accept updates nothing.
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    install(&mut listener, &content);
    listener.collectibles.offer_for_test(participant, donor);
    listener.world_ms = 1_000;
    listener.collectibles.accept(participant, donor);
    listener.advance_cinematics(&content, &none, 1_000).unwrap();
    let (section, _) = listener.outbound.entries.pop_front().unwrap();
    assert!(section.records.iter().all(|r| r.initial.is_some()));
}

/// A failed donor commit returns the live HUD to the committed values
/// (local policy: the capture has no failed commit).
#[test]
fn a_failed_donor_commit_reverts_its_hud() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let (content, donor) = donor_content();
    install(&mut listener, &content);
    let none = BTreeSet::new();
    spot_logics_for(&mut listener, &content, participant, donor, &none);
    let hud = listener.collectibles.logics[&(participant, donor, Logic::Hud)];
    listener.collectibles.offer_for_test(participant, donor);
    listener.world_ms = 1_000;
    listener.collectibles.accept(participant, donor);
    listener.advance_cinematics(&content, &none, 1_000).unwrap();
    listener.outbound.entries.clear();
    let request = listener.take_story().unwrap();
    listener.story_failed(&request);
    let reverted = listener.outbound.sections.pop_front().unwrap();
    assert_eq!(reverted.records.len(), 1);
    assert_eq!(reverted.records[0].id, hud);
    assert_eq!(hud_fields(&reverted.records[0]), (Some(false), Some(0)));
    assert!(listener.collectibles.requested().is_empty());
    // A retried accept on the still live mode shows the accept on the HUD
    // again (the mode frame's `(true, n + 1)`) and requests the commit; the
    // mode is not created a second time.
    listener.collectibles.accept(participant, donor);
    listener.advance_cinematics(&content, &none, 1_200).unwrap();
    assert!(listener.outbound.entries.is_empty(), "no second mode");
    let shown = listener.outbound.sections.pop_front().unwrap();
    assert_eq!(shown.records.len(), 1);
    assert_eq!(shown.records[0].id, hud);
    assert_eq!(hud_fields(&shown.records[0]), (Some(true), Some(1)));
    assert!(listener.outbound.sections.is_empty(), "shown once");
    assert!(listener.collectibles.requested().contains(&donor));
    let retried = listener.take_story().unwrap();
    assert!(matches!(retried.action, Action::Collect { key } if key == donor));
}

/// Log lines `run` writes through `tracing` (WARN and above included).
fn logged<T>(run: impl FnOnce() -> T) -> (T, String) {
    #[derive(Clone, Default)]
    struct Lines(Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Lines {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    crate::diagnostics::testing::share_callsite_interest();
    let lines = Lines::default();
    let writer = lines.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .without_time()
        .with_max_level(tracing::Level::WARN)
        .finish();
    let out = tracing::subscriber::with_default(subscriber, run);
    let text = String::from_utf8(lines.0.lock().unwrap().clone()).unwrap();
    (out, text)
}

/// A failed donor commit whose revert finds the section queue full is not
/// dropped: it logs the deferral (producer and reason) and goes on a later
/// pass with the committed values.
#[test]
fn a_donor_hud_revert_waits_for_room_in_the_section_queue() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let (content, donor) = donor_content();
    install(&mut listener, &content);
    let none = BTreeSet::new();
    spot_logics_for(&mut listener, &content, participant, donor, &none);
    let hud = listener.collectibles.logics[&(participant, donor, Logic::Hud)];
    listener.collectibles.offer_for_test(participant, donor);
    listener.world_ms = 1_000;
    listener.collectibles.accept(participant, donor);
    listener.advance_cinematics(&content, &none, 1_000).unwrap();
    listener.outbound.entries.clear();
    let request = listener.take_story().unwrap();
    listener
        .outbound
        .resize_sections(MAX_PENDING, modes::section_of(vec![], vec![]));
    let ((), logs) = logged(|| listener.story_failed(&request));
    assert_eq!(listener.outbound.sections.len(), MAX_PENDING);
    assert!(
        logs.contains("WARN")
            && logs.contains("collectible donor hud")
            && logs.contains("section queue full")
            && logs.contains("deferred"),
        "{logs}"
    );
    // The next pass with room sends the committed values.
    listener.outbound.sections.clear();
    listener.advance_collectibles(1_100).unwrap();
    let reverted = listener.outbound.sections.pop_front().unwrap();
    assert_eq!(reverted.records.len(), 1);
    assert_eq!(reverted.records[0].id, hud);
    assert!(reverted.records[0].initial.is_none(), "an update");
    assert_eq!(hud_fields(&reverted.records[0]), (Some(false), Some(0)));
    // Sent once.
    listener.outbound.sections.clear();
    listener.advance_collectibles(1_150).unwrap();
    assert!(
        listener
            .outbound
            .sections
            .iter()
            .flat_map(|s| &s.records)
            .all(|r| r.id != hud || r.initial.is_some())
    );
}

/// The vista of `content()` with its cinematic mode (the constructed
/// `vistagamemode` shape: sequence-spawner state 8, participant state 9,
/// the test sequence and the handbrake goal), the result sound, in-mode and
/// cooldown presence; with `spot_logics`, also its speed-check and HUD logics
/// (the HUD in the `collectibleshudlogic` field order).
fn vista_content(spot_logics: bool) -> (crate::collectibles::Content, u32) {
    cinematic_content(Family::Vista, spot_logics)
}

fn cinematic_content(family: Family, spot_logics: bool) -> (crate::collectibles::Content, u32) {
    use nfs_content::events::Field;
    use nfs_world::replication::entity::Kind;
    let mut source = donut_mode_content_source();
    let mut mode = source.spots[0].mode.take().unwrap();
    for class in [
        "ParticipantSequenceSpawnerGameModeStateEntityData",
        "ParticipantStateEntityData",
    ] {
        let mut field: Field = mode.game_mode.layout.fields[1].clone();
        field.class = class.into();
        field.kind = Kind::RpcReferences;
        mode.game_mode.layout.fields.push(field);
    }
    let mut fixed = crate::activities::replication::tests::speed_run_mode(
        1,
        crate::activities::replication::tests::RACE_PLACE,
    )
    .game_mode
    .lifecycle
    .bindings;
    for control in &mut fixed.ai_controls {
        control.states = vec![nfs_content::events::lifecycle::Endpoint {
            serializer: 8,
            port: 0,
        }];
    }
    for command in fixed.ai_commands.values_mut() {
        if let nfs_content::events::lifecycle::bindings::ai::Command::ScriptedInput {
            controls,
            ..
        } = command
        {
            *controls = [0f32, 0., 1., 0.].map(f32::to_bits);
        }
    }
    mode.game_mode.lifecycle.bindings.ai_controls = fixed.ai_controls;
    mode.game_mode.lifecycle.bindings.ai_commands = fixed.ai_commands;
    let mut sequence_layout = mode.game_mode.layout.clone();
    sequence_layout.blueprint = "gameplay/tests/testparticipantstatesequence".into();
    sequence_layout.asset = replication::entity::creation::Asset {
        bundle: 250,
        type_id: 3424,
        local_index: 0,
    };
    sequence_layout.catalog = vec![(3424, 1)];
    sequence_layout.sub_id = 2;
    sequence_layout.bus_count = 1;
    sequence_layout.fields = [
        (Kind::SequenceRoot, None),
        (
            Kind::RpcReference,
            Some(nfs_content::events::Binding::GameMode { serializer: 9 }),
        ),
        (Kind::RpcOptionalReference, None),
    ]
    .map(|(kind, binding)| Field {
        kind,
        binding,
        ..mode.game_mode.layout.fields[1].clone()
    })
    .into();
    mode.sequences = vec![nfs_content::events::Sequence {
        layout: sequence_layout,
        manager: (SCENE, 35),
        spawner: Some(8),
        goto: None,
        wander: None,
        scripted: None,
    }];
    for logic in &mut mode.logics {
        if logic.layout.blueprint == crate::collectibles::modes::tests::LOGIC {
            logic.layout.blueprint = "gameplay/collectibles/vistaparticipantlogic".into();
        }
    }
    let spot = source
        .spots
        .iter_mut()
        .find(|s| s.family == Family::Vista)
        .unwrap();
    let id = match family {
        Family::Vista => "Vista_101",
        Family::Urbex => "Urbex_101",
        _ => panic!("expected a cinematic spot"),
    };
    spot.id = id.into();
    spot.family = family;
    let vista = key(id);
    spot.key = vista;
    spot.mode = Some(mode);
    if spot_logics {
        spot.logics.speed_check = Some(spot_logic(2, 5, 31));
        spot.logics.hud = Some(hud_logic(3, 6, 32));
    }
    let content = crate::collectibles::Content::new(source)
        .unwrap()
        .with_sound(spot_logic(1, 0, 1).layout)
        .unwrap()
        .with_presence(
            crate::collectibles::Presence::InMode,
            spot_logic(1, 1, 31).layout,
        )
        .unwrap()
        .with_presence(
            crate::collectibles::Presence::Cooldown,
            spot_logic(1, 2, 32).layout,
        )
        .unwrap();
    (content, vista)
}

/// A vista's accepted prompt replicates its cinematic game mode (E1285,
/// 16/16): the mode holding the participant in its sequence-spawner and
/// participant states with its vista logic in the frame after the accept,
/// the launcher call 0.8 s later, the result after the vista logic's 2 s,
/// and at +6 s the end (spawner state leave, final state join, root
/// method one) with the vista logic's deletion; the mode goes 0.15 s later.
/// No offer while the mode lives.
#[test]
fn a_vista_runs_its_cinematic_game_mode() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let (content, vista) = vista_content(false);
    let mut progression = (**listener.progression.as_ref().unwrap()).clone();
    progression.collectibles = Some(Arc::new(content.clone()));
    listener.progression = Some(Arc::new(progression));
    let none = BTreeSet::new();
    let scene = listener.players.objects().scene(SCENE).unwrap();
    listener
        .reconcile_collectible_sounds(&content, &BTreeSet::from([participant]))
        .unwrap();
    let old_sound = listener.collectibles.sounds[&participant];
    entries(&mut listener);
    listener.world_ms = 1_000;
    listener.collectibles.accept(participant, vista);
    listener.advance_cinematics(&content, &none, 1_000).unwrap();
    let launched = entries(&mut listener);
    assert_eq!(launched[0].0, [(2, 3399), (1, 3404), (1, 3404), (2, 3424)]);
    assert_eq!(launched[0].1, [old_sound]);
    let run = listener.collectibles.runs[&(participant, vista)].clone();
    let gm = run.game_mode.unwrap();
    let launcher = listener
        .players
        .objects()
        .scene_endpoint(SCENE, 34)
        .unwrap()
        .1;
    assert_eq!(
        launched.len(),
        1,
        "the launcher names the new mode: a later frame"
    );
    let queued: Vec<_> = listener.outbound.rpcs.drain(..).collect();
    assert!(
        matches!(queued.as_slice(), [HostRpc::GameMode(c)] if (c.target, c.selector, c.method, c.reference) == (scene, launcher, 4, Some(gm))),
        "launcher queued after creations and memberships; no fixed delay"
    );
    let sequence = run.sequence.unwrap();
    let [goal] = run.goals.as_slice() else {
        panic!("cinematic handbrake goal")
    };
    let goal = *goal;
    let Some(replication::Initial::ScriptedInputGoal(input)) =
        listener.players.objects().get(goal).map(|o| &o.initial)
    else {
        panic!("goal shape")
    };
    assert_eq!(
        (
            input.throttle,
            input.brake,
            input.handbrake,
            input.steering,
            input.use_nos
        ),
        (
            0f32.to_bits(),
            0f32.to_bits(),
            1f32.to_bits(),
            0f32.to_bits(),
            false
        )
    );
    let actor = listener
        .players
        .owned_actor(HOST_SELECTOR as u8, listener.persona, participant)
        .unwrap();
    assert!(
        matches!(&listener.players.objects().get(actor).unwrap().current, replication::Update::Actor(a) if a.flag_a == Some(true) && a.references_a.as_deref() == Some(&[goal]))
    );
    let Some(replication::Initial::Entity { fields, .. }) = listener
        .players
        .objects()
        .get(gm)
        .map(|o| o.initial.clone())
    else {
        panic!("mode")
    };
    let held: Vec<usize> = fields
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            matches!(f, nfs_world::replication::entity::Initial::RpcReferences { references, .. }
                if references == &vec![participant])
        })
        .map(|(i, _)| i)
        .collect();
    assert_eq!(held, [8, 9], "the spawner and participant states hold it");
    // No offer while the mode lives.
    assert!(offer_pass(&mut listener, &[(participant, site(15))], &none, Some(1.)).is_empty());
    listener
        .advance_spot_modes(&content, &none, &[], 1_799)
        .unwrap();
    assert!(entries(&mut listener).is_empty());
    listener
        .advance_spot_modes(&content, &none, &[], 1_800)
        .unwrap();
    assert!(entries(&mut listener).is_empty());
    listener.advance_cinematics(&content, &none, 3_000).unwrap();
    assert_eq!(listener.story_pending.len(), 1, "the result after 2 s");
    listener
        .advance_spot_modes(&content, &none, &[], 7_000)
        .unwrap();
    let stopped = listener.outbound.entries.pop_front().unwrap();
    assert!(stopped.0.deleted.is_empty());
    // One fire with both rows (E1285 16/16), after the stop.
    assert!(
        matches!(stopped.1.as_slice(), [HostRpc::SequenceStop(stop), HostRpc::Event(a)] if stop.sequence == sequence && a.target.ghost == sequence && a.target.entity == 1 && a.events.as_slice() == [2, 6] && a.player.is_none())
    );
    let answer = nfs_world::sequences::Completed {
        sequence,
        participant,
    }
    .encode()
    .unwrap();
    let ack = listener
        .spot_mode_input(&listener.players, answer.span())
        .unwrap();
    assert_eq!(ack, modes::Acknowledgement::Sequence((participant, vista)));
    listener.world_ms = 7_020;
    listener.spot_modes_acked(vec![ack]);
    // The end frame comes 0.15 s after the answer (E1285: 0.17-0.20 s after
    // the stop); a repeated answer does not move it.
    listener.world_ms = 7_100;
    listener.spot_modes_acked(vec![ack]);
    listener
        .advance_spot_modes(&content, &none, &[], 7_169)
        .unwrap();
    assert!(entries(&mut listener).is_empty());
    listener
        .advance_spot_modes(&content, &none, &[], 7_170)
        .unwrap();
    assert_eq!(
        entries(&mut listener),
        [(
            vec![(1, 3404), (1, 3404)],
            vec![run.logic.unwrap(), sequence, run.in_mode.unwrap()],
            vec![
                (gm, 8, 1, Some(participant)),
                (gm, 2, 0, Some(participant)),
                (gm, 0, 1, None)
            ]
        )]
    );
    let cooldown = listener.collectibles.cooldowns[&participant].0;
    assert_ne!(listener.collectibles.sounds[&participant], old_sound);
    // Without the client's acknowledgement the mode stays, up to a bound.
    listener
        .advance_spot_modes(&content, &none, &[], 7_320)
        .unwrap();
    assert!(entries(&mut listener).is_empty());
    assert!(
        listener.players.objects().get(goal).is_some(),
        "hold remains until mode deletion"
    );
    listener
        .advance_spot_modes(&content, &none, &[], 8_319)
        .unwrap();
    assert!(entries(&mut listener).is_empty());
    assert_eq!(listener.collectibles.fallbacks(), 0);
    listener
        .advance_spot_modes(&content, &none, &[], 8_320)
        .unwrap();
    assert_eq!(entries(&mut listener), [(vec![], vec![goal, gm], vec![])]);
    assert_eq!(
        listener.collectibles.fallbacks(),
        1,
        "the acknowledgement fallback"
    );
    assert!(listener.players.objects().get(goal).is_none());
    assert!(
        matches!(&listener.players.objects().get(actor).unwrap().current, replication::Update::Actor(a) if a.flag_a == Some(false) && a.references_a.as_deref() == Some(&[]))
    );
    assert!(listener.collectibles.runs.is_empty());
    listener
        .advance_spot_modes(&content, &none, &[], 17_170)
        .unwrap();
    assert_eq!(entries(&mut listener), [(vec![], vec![cooldown], vec![])]);
    assert_eq!(
        offer_pass(&mut listener, &[(participant, site(15))], &none, Some(1.)),
        [(VISTA_OFFER, true)],
        "offered again once the mode is gone"
    );
}

/// An account store whose every write takes `delay` (a loaded PC's disk).
struct SlowStore {
    inner: Arc<nfs_storage::MemoryRepository>,
    delay: std::time::Duration,
}
impl InventoryRepository for SlowStore {
    fn open(
        &self,
        account: nfs_storage::AccountId,
    ) -> Result<nfs_storage::Snapshot, nfs_storage::Error> {
        self.inner.open(account)
    }
    fn snapshot(
        &self,
        account: nfs_storage::AccountId,
    ) -> Result<nfs_storage::Snapshot, nfs_storage::Error> {
        self.inner.snapshot(account)
    }
    fn receipt(
        &self,
        account: nfs_storage::AccountId,
        batch_id: u64,
    ) -> Result<Option<nfs_storage::Applied>, nfs_storage::Error> {
        self.inner.receipt(account, batch_id)
    }
    fn apply_with_note(
        &self,
        account: nfs_storage::AccountId,
        batch: &nfs_storage::Batch,
        note: Option<i64>,
        now: Timestamp,
    ) -> Result<nfs_storage::Applied, nfs_storage::Error> {
        std::thread::sleep(self.delay);
        self.inner.apply_with_note(account, batch, note, now)
    }
}

/// The world loop stays free during a 5.5-second story write (longer than
/// the old job deadline that stopped the session under load, 2026-11-03):
/// with the loop's own select (inventory completion against the 50 ms
/// tick), every tick keeps advancing the listener, flushing its output
/// into the session and passing the Items deadline check; a second spot
/// collected meanwhile waits for the first write (one account job at a
/// time) and is not lost; each commit is delivered as its write lands, in
/// order, with its collected notification and counter.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_world_loop_keeps_serving_during_a_slow_story_write() {
    let (memory, account, empty) = crate::progression::tests::local();
    let memory = Arc::new(memory);
    let store = Arc::new(SlowStore {
        inner: memory.clone(),
        delay: std::time::Duration::from_millis(5_500),
    });
    let mut jobs = crate::net::items::Exchanges::new(Some(service(store, account)), 1);
    let mut host = crate::net::players::test_wire::session_host();
    let (mut listener, participant) = setup(&empty);
    listener.advance_collectibles(1_000).unwrap();
    assert_eq!(values(&mut listener), [(14, 0)]);
    let none = BTreeSet::new();
    assert!(
        listener
            .collect(participant, key("Donut_101"), &none)
            .unwrap()
    );
    let utc = Timestamp(10);
    let mut now = 1_100;
    jobs.start(&mut listener, now, utc);
    assert!(jobs.working(), "the first write is in flight");
    let started = std::time::Instant::now();
    let mut ticks = 0;
    let mut delivered = vec![];
    let mut tick = tokio::time::interval(std::time::Duration::from_millis(50));
    while delivered.len() < 2 {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(30),
            "bounded"
        );
        let working = jobs.working();
        tokio::select! {
            success = jobs.completed(&mut listener), if working => {
                assert!(success, "a slow write is not a failure");
            }
            _ = tick.tick() => {
                now += 50;
                ticks += 1;
                if ticks == 20 {
                    // Collected while the first write is still running.
                    let stored = BTreeSet::from([]);
                    assert!(listener.collect(participant, key("Donut_102"), &stored).unwrap());
                }
            }
        }
        // The rest of one loop pass, as in `run_world`.
        assert!(jobs.advance(&mut host, &[], now), "no Items deadline");
        jobs.start(&mut listener, now, utc);
        listener.advance_collectibles(now).unwrap();
        let counters = values(&mut listener);
        if !counters.is_empty() {
            delivered.push((started.elapsed(), counters));
        }
        crate::net::players::test_wire::flush(&mut listener, &mut host).unwrap();
    }
    let first = &delivered[0];
    assert!(
        first.0 >= std::time::Duration::from_millis(5_500),
        "delivered when the write landed, not before"
    );
    assert_eq!(first.1, [(11, 1), (14, 1)]);
    assert!(
        ticks >= 90,
        "the loop served {ticks} ticks during the write"
    );
    let second = &delivered[1];
    assert!(second.0 >= first.0 + std::time::Duration::from_millis(5_500));
    assert_eq!(second.1, [(13, 1), (14, 2)]);
    assert_eq!(
        stored(listener.persistent.as_ref().unwrap()).unwrap(),
        BTreeSet::from([key("Donut_101"), key("Donut_102")])
    );
    assert_eq!(
        stored(listener.persistent.as_ref().unwrap()).unwrap().len(),
        2,
        "each spot written once"
    );
}

/// The cinematic membership world of
/// `cinematic_membership_withdraws_notification_gates_and_preserves_activity_occupancy`
/// for `content`: spot volumes `spots` (each with the player-minus-mode
/// program), three activity volumes, an event volume, the four category
/// gates and their scenes; the participant joined everywhere.
fn cinematic_world(
    listener: &mut PlayerListener,
    participant: u16,
    content: &crate::collectibles::Content,
    spots: &[usize],
) -> [u16; 3] {
    use nfs_content::events::discovery::{membership, volumes::Binding};
    use nfs_world::replication::sublevel;
    let (template, _, _) = super::super::prologue::tests::setup();
    let mut prologue = (**template.prologue.as_ref().unwrap()).clone();
    let identity = nfs_content::scoring::events::Identity {
        asset: "constructed/manager".into(),
        index: 0,
        instances: vec![],
    };
    let program: membership::Program = serde_json::from_value(serde_json::json!({
        "ops": [ {"Fact": {"Player": identity}}, {"Fact": {"GameMode": {"categories": [42], "all": false}}}, {"Combine": ["Difference", 0, 1]} ], "ranges": [], "empty_sets": []
    })).unwrap();
    prologue.volumes = crate::prologue::volumes::WorldVolumes {
        spots: spots.iter().map(|&i| site(i)).collect(),
        activities: BTreeSet::from([site(110), site(111), site(112)]),
        events: BTreeSet::from([site(113)]),
        spot_memberships: spots
            .iter()
            .map(|&index| Binding {
                endpoint: site(index),
                program: program.clone(),
            })
            .collect(),
        spot_player_manager: Some(identity),
        driving_order: spots
            .iter()
            .map(|&i| site(i))
            .chain([site(110), site(111), site(112)])
            .collect(),
        ..Default::default()
    };
    let activity_scene = nfs_content::assets::scene_key("levels/genesis01/activities");
    let event_scene = nfs_content::assets::scene_key("levels/genesis01/events");
    let collectible_scene = nfs_content::assets::scene_key("levels/genesis01/collectibles");
    prologue.mode_notifications = [
        (event_scene, 2),
        (event_scene, 10),
        (collectible_scene, 2),
        (activity_scene, 1),
    ]
    .map(|(scene, serializer)| {
        (
            scene,
            nfs_content::events::intro::ModeNotification {
                serializer,
                categories: BTreeSet::from([42]),
                all: false,
            },
        )
    })
    .to_vec();
    for (ordinal, (scene, count)) in [
        (event_scene, 11),
        (collectible_scene, 3),
        (activity_scene, 2),
    ]
    .into_iter()
    .enumerate()
    {
        let source_id = 2000 + ordinal as u16;
        let mut fields = vec![sublevel::Kind::RpcBool; count];
        fields[0] = sublevel::Kind::Noop;
        let profiles = sublevel::Content::new(vec![(
            scene,
            sublevel::Profile::new(false, &fields).unwrap(),
        )])
        .unwrap();
        let creation = sublevel::ordinary::creation(
            source_id,
            scene,
            None,
            nfs_protocol::world::rpc::Serial::new(0).unwrap(),
            &sublevel::ordinary::unpopulated(profiles.profile(scene).unwrap()).unwrap(),
            &profiles,
        )
        .unwrap();
        listener
            .players
            .create_scenes(&[source_id], vec![creation], &profiles)
            .unwrap();
    }
    let mut activities = crate::activities::tests::activities();
    for (index, activity) in activities.activities.iter_mut().enumerate() {
        activity.volume = site(110 + index);
    }
    let mut progression = (**listener.progression.as_ref().unwrap()).clone();
    progression.collectibles = Some(Arc::new(content.clone()));
    progression.activities = Some(Arc::new(
        crate::activities::Content::new(activities).unwrap(),
    ));
    listener.progression = Some(Arc::new(progression));
    listener.prologue = Some(Arc::new(prologue));
    let mut volumes = super::super::prologue::volumes::State::normal_for_test(participant);
    let mut state = listener.collectibles.clone();
    listener
        .stage_cinematic_membership(
            content,
            &listener.players,
            &mut state,
            &mut volumes,
            participant,
        )
        .unwrap();
    listener.world_volumes = volumes;
    let world = listener.players.objects();
    [event_scene, collectible_scene, activity_scene].map(|key| world.scene(key).unwrap())
}

/// (target, selector, method, reference) of a mode call, or the offer
/// notification as (scene, selector, enabled, None).
fn described(calls: &[HostRpc]) -> Vec<(u16, u16, u32, Option<u16>)> {
    calls
        .iter()
        .map(|call| match call {
            HostRpc::GameMode(c) => (c.target, c.selector, c.method, c.reference),
            HostRpc::ModeNotification(n) => (
                n.endpoint.scene,
                n.endpoint.selector,
                u32::from(n.enabled),
                None,
            ),
            other => panic!("call {other:?}"),
        })
        .collect()
}

/// E1285 vista/urbex creation frames: the spot's speed check and HUD are
/// deleted with the mode's creation, the frame carries the leading calls
/// (the event gates and the leaves), the offer withdrawal comes directly
/// after the leave of the spot's own volume and once only, and the launcher
/// (naming the new mode) goes in a later frame.
#[test]
fn cinematic_creation_frame_removes_spot_logics_and_carries_leading_calls() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let (content, vista) = vista_content(true);
    let [event_ghost, collectible_ghost, activity_ghost] =
        cinematic_world(&mut listener, participant, &content, &[15, 59]);
    let none = BTreeSet::new();
    spot_logics_for(&mut listener, &content, participant, vista, &none);
    let speed_check = listener.collectibles.logics[&(participant, vista, Logic::SpeedCheck)];
    let hud = listener.collectibles.logics[&(participant, vista, Logic::Hud)];
    listener.collectibles.offer_for_test(participant, vista);
    listener.outbound.rpcs.clear();
    listener.outbound.entries.clear();
    listener.world_ms = 1_000;
    listener.collectibles.accept(participant, vista);
    let before = crate::net::players::test_wire::queued(&listener);
    listener.advance_cinematics(&content, &none, 1_000).unwrap();
    crate::net::players::test_wire::assert_wire_ready(&listener, before);
    let (section, calls) = listener.outbound.entries.pop_front().unwrap();
    assert!(listener.outbound.entries.is_empty(), "one creation entry");
    assert!(section.deleted.contains(&speed_check) && section.deleted.contains(&hud));
    for ghost in [speed_check, hud] {
        assert!(listener.players.objects().get(ghost).is_none());
    }
    assert!(
        !listener
            .collectibles
            .logics
            .keys()
            .any(|&(p, k, _)| (p, k) == (participant, vista))
    );
    let scene = listener.players.objects().scene(SCENE).unwrap();
    let selector = |index| selector_of(&listener, index);
    assert_eq!(
        described(&calls),
        [
            (event_ghost, 1, 0, None),
            (event_ghost, 9, 0, None),
            (scene, selector(15), 1, Some(participant)),
            (scene, selector(VISTA_OFFER), 0, None),
            (collectible_ghost, 1, 0, None),
            (scene, selector(59), 1, Some(participant)),
            (activity_ghost, 0, 0, None),
        ]
    );
    let gm = listener.collectibles.runs[&(participant, vista)]
        .game_mode
        .unwrap();
    let launcher = selector(34);
    assert_eq!(
        described(&listener.outbound.rpcs.drain(..).collect::<Vec<_>>()),
        [(scene, launcher, 4, Some(gm))]
    );
    // Nothing withdraws the prompt a second time.
    assert!(
        !listener
            .collectibles
            .offered
            .contains(&(participant, vista))
    );
    assert!(offer_pass(&mut listener, &[], &none, Some(1.)).is_empty());
}

use crate::net::players::test_wire::session_with_world;

/// Every call the listener holds now, for the whole-run checks.
fn held_calls(listener: &PlayerListener) -> Vec<HostRpc> {
    listener
        .outbound
        .rpcs
        .iter()
        .copied()
        .chain(
            listener
                .outbound
                .entries
                .iter()
                .flat_map(|(_, calls)| calls.iter().copied()),
        )
        .collect()
}

/// One world-loop pass on the session: flush, then one send interval.
fn send(
    listener: &mut PlayerListener,
    host: &mut nfs_world::session::Host,
    clock: &mut u64,
    seen: &mut Vec<HostRpc>,
) {
    seen.extend(held_calls(listener));
    crate::net::players::test_wire::flush(listener, host).unwrap();
    *clock += 50;
    let out = host.poll(*clock);
    assert!(
        !out.events
            .iter()
            .any(|e| matches!(e, nfs_world::session::Event::ApplicationError(_))),
        "{:?}",
        out.events
    );
}

/// E1285 16/16 cinematic cycles on a session: after the client's
/// acknowledgement the mode (and the held goal) go out while the rejoin
/// calls still drain, not behind them; no call names the mode after its
/// deletion (no root `s0 m7`/`s0 m4`/`s0 m3`, no final-state or root-state
/// tail); after the rejoin and the client's re-entry the speed check and HUD
/// come back while joins are still queued, and the re-offer of a slow car
/// queues behind them; a repeated re-entry creates nothing, the leave
/// deletes both and withdraws.
#[test]
fn acknowledged_cinematic_mode_is_deleted_while_rejoins_drain() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let (content, vista) = vista_content(true);
    let spots: Vec<usize> = std::iter::once(15).chain(43..=107).collect();
    cinematic_world(&mut listener, participant, &content, &spots);
    listener.outbound.rpcs.clear();
    listener.outbound.entries.clear();
    listener.outbound.sections.clear();
    let (mut host, mut clock) = session_with_world(&listener);
    let mut seen = vec![];
    let none = BTreeSet::new();
    listener.collectibles.offer_for_test(participant, vista);
    listener.world_ms = 1_000;
    listener.collectibles.accept(participant, vista);
    listener.advance_cinematics(&content, &none, 1_000).unwrap();
    let gm = listener.collectibles.runs[&(participant, vista)]
        .game_mode
        .unwrap();
    let sequence = listener.collectibles.runs[&(participant, vista)]
        .sequence
        .unwrap();
    for _ in 0..20 {
        send(&mut listener, &mut host, &mut clock, &mut seen);
    }
    assert_eq!(host.rpc_progress().1, 0, "the leaves drained");
    listener
        .advance_spot_modes(&content, &none, &[], 7_000)
        .unwrap();
    send(&mut listener, &mut host, &mut clock, &mut seen);
    let answer = nfs_world::sequences::Completed {
        sequence,
        participant,
    }
    .encode()
    .unwrap();
    let ack = listener
        .spot_mode_input(&listener.players, answer.span())
        .unwrap();
    listener.world_ms = 7_020;
    listener.spot_modes_acked(vec![ack]);
    listener
        .advance_spot_modes(&content, &none, &[], 7_170)
        .unwrap();
    let ended = held_calls(&listener);
    assert!(
        ended.len() > 60,
        "end calls and the rejoins: {}",
        ended.len()
    );
    assert!(
        listener.outbound.entries.len() == 1,
        "one end entry; the rejoins are not call-only entries"
    );
    send(&mut listener, &mut host, &mut clock, &mut seen);
    send(&mut listener, &mut host, &mut clock, &mut seen);
    // The client acknowledges the end (`s0 m0 [mode, participant]`).
    listener.world_ms = 7_220;
    listener.spot_modes_acked(vec![modes::Acknowledgement::Mode((participant, vista))]);
    listener
        .advance_spot_modes(&content, &none, &[], 7_320)
        .unwrap();
    assert!(listener.players.objects().get(gm).is_none());
    assert!(
        held_calls(&listener)
            .iter()
            .all(|call| !call.objects().contains(&gm)),
        "no queued call names the deleted mode"
    );
    let queued_before = host.replication_progress().1;
    seen.extend(held_calls(&listener));
    crate::net::players::test_wire::flush(&mut listener, &mut host).unwrap();
    assert_eq!(
        host.replication_progress().1,
        queued_before + 1,
        "the deletion is taken"
    );
    let draining = host.rpc_progress().1;
    assert!(draining > 15, "rejoins still drain: {draining}");
    clock += 50;
    host.poll(clock);
    assert_eq!(
        host.replication_progress().1,
        0,
        "the deletion leaves in the next frame, not behind the rejoins"
    );
    assert!(host.rpc_progress().1 > 0, "while the rejoins still drain");
    assert_eq!(listener.collectibles.fallbacks(), 0, "acknowledged path");
    // The client re-enters its spot (`m2`) while the joins are queued; a slow
    // car gets the speed check, the HUD and the re-offer behind them.
    listener
        .collectibles
        .velocities
        .insert(participant, [1., 0., 0.]);
    listener
        .activity_inside
        .insert((participant, site(15)), true);
    assert!(listener.world_volumes.member(participant, site(15)));
    let pending = listener.outbound.rpcs.len() + host.rpc_progress().1;
    assert!(pending > 0);
    listener.world_ms = 7_400;
    listener.advance_collectibles(7_400).unwrap();
    let created: Vec<_> = listener
        .outbound
        .sections
        .iter()
        .flat_map(|s| {
            s.records
                .iter()
                .filter(|r| r.initial.is_some())
                .map(|r| r.id)
        })
        .collect();
    let speed_check = listener.collectibles.logics[&(participant, vista, Logic::SpeedCheck)];
    let hud = listener.collectibles.logics[&(participant, vista, Logic::Hud)];
    assert!(created.contains(&speed_check) && created.contains(&hud));
    let offer = selector_of(&listener, VISTA_OFFER);
    assert!(
        matches!(listener.outbound.rpcs.back(), Some(HostRpc::ModeNotification(n)) if n.endpoint.selector == offer && n.enabled),
        "the re-offer queues behind the joins"
    );
    send(&mut listener, &mut host, &mut clock, &mut seen);
    // A repeated re-entry creates nothing.
    listener.advance_collectibles(7_450).unwrap();
    assert!(listener.outbound.sections.is_empty() && listener.outbound.rpcs.is_empty());
    // The leave deletes both in one section and withdraws the offer.
    listener
        .activity_inside
        .insert((participant, site(15)), false);
    listener.advance_collectibles(7_500).unwrap();
    let deleted: Vec<_> = listener
        .outbound
        .sections
        .iter()
        .flat_map(|s| s.deleted.clone())
        .collect();
    assert_eq!(deleted.len(), 2);
    assert!(deleted.contains(&speed_check) && deleted.contains(&hud));
    assert!(
        matches!(listener.outbound.rpcs.back(), Some(HostRpc::ModeNotification(n)) if n.endpoint.selector == offer && !n.enabled)
    );
    while listener.outbound.len() != (0, 0, 0) || host.rpc_progress().1 > 0 {
        send(&mut listener, &mut host, &mut clock, &mut seen);
        assert!(clock < 60_000, "everything drains");
    }
    // No tail calls on the mode, ever (official post-deletion calls are
    // no-ops on a deleted ghost), and never the root's `s0 m3`.
    let on_mode: Vec<_> = seen
        .iter()
        .filter_map(|call| match call {
            HostRpc::GameMode(c) if c.target == gm => Some((c.selector, c.method)),
            _ => None,
        })
        .collect();
    assert_eq!(on_mode, [(8, 1), (2, 0), (0, 1)]);
}

/// Without the client's sequence answer the cinematic ends after the bound,
/// counted as a fallback; the answered path counts none (see above).
#[test]
fn a_cinematic_without_its_sequence_answer_ends_after_the_fallback() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let (content, vista) = vista_content(false);
    install(&mut listener, &content);
    let none = BTreeSet::new();
    listener.world_ms = 1_000;
    listener.collectibles.accept(participant, vista);
    listener.advance_cinematics(&content, &none, 1_000).unwrap();
    entries(&mut listener);
    listener.outbound.rpcs.clear();
    listener
        .advance_spot_modes(&content, &none, &[], 7_000)
        .unwrap();
    entries(&mut listener);
    listener
        .advance_spot_modes(&content, &none, &[], 16_999)
        .unwrap();
    assert!(entries(&mut listener).is_empty());
    assert_eq!(listener.collectibles.fallbacks(), 0);
    listener
        .advance_spot_modes(&content, &none, &[], 17_000)
        .unwrap();
    assert_eq!(entries(&mut listener).len(), 1, "the end frame");
    assert_eq!(listener.collectibles.fallbacks(), 1);
}

/// A fallback pass that does not fit the queues is discarded and repeated:
/// it neither logs nor counts its fallback until the pass is committed, then
/// once.
#[test]
fn a_backpressured_fallback_is_reported_once_when_its_pass_is_committed() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let (content, vista) = vista_content(false);
    install(&mut listener, &content);
    let none = BTreeSet::new();
    listener.world_ms = 1_000;
    listener.collectibles.accept(participant, vista);
    listener.advance_cinematics(&content, &none, 1_000).unwrap();
    entries(&mut listener);
    listener.outbound.rpcs.clear();
    listener
        .advance_spot_modes(&content, &none, &[], 7_000)
        .unwrap();
    entries(&mut listener);
    let full = (modes::section_of(vec![], vec![]), vec![]);
    listener.outbound.resize_entries(MAX_PENDING, full);
    let mut warned = 0;
    for at in [17_000, 17_050, 17_100] {
        let (result, logs) = logged(|| listener.advance_spot_modes(&content, &none, &[], at));
        result.unwrap();
        warned += logs.matches("collectible sequence not answered").count();
    }
    assert_eq!(warned, 0, "a discarded pass reports nothing");
    assert_eq!(listener.collectibles.fallbacks(), 0);
    listener.outbound.entries.clear();
    let (result, logs) = logged(|| listener.advance_spot_modes(&content, &none, &[], 17_150));
    result.unwrap();
    assert_eq!(
        logs.matches("collectible sequence not answered").count(),
        1,
        "{logs}"
    );
    assert!(logs.contains("WARN") && logs.contains("collectible cinematic end"));
    assert_eq!(entries(&mut listener).len(), 1, "the end frame");
    assert_eq!(listener.collectibles.fallbacks(), 1);
}

/// Two participants on one spot: A's cinematic deletes only A's speed check
/// and HUD and withdraws only A's offer; B's stay.
#[test]
fn two_participants_cinematic_and_offers_are_isolated() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, a) = setup(&empty);
    let (content, vista) = vista_content(true);
    install(&mut listener, &content);
    let b = second_participant(&mut listener);
    let none = BTreeSet::new();
    let both = BTreeSet::from([(a, vista), (b, vista)]);
    let mut players = listener.players.clone();
    spot_logic_changes(
        &content,
        &mut players,
        &mut listener.collectibles.logics,
        &mut listener.collectibles.message_until,
        [(Logic::SpeedCheck, &both), (Logic::Hud, &both)],
        (&none, 900),
    )
    .unwrap();
    listener.players = players;
    for p in [a, b] {
        listener.collectibles.offer_for_test(p, vista);
    }
    let theirs: Vec<u16> = [Logic::SpeedCheck, Logic::Hud]
        .map(|l| listener.collectibles.logics[&(b, vista, l)])
        .to_vec();
    listener.world_ms = 1_000;
    listener.collectibles.accept(a, vista);
    listener.advance_cinematics(&content, &none, 1_000).unwrap();
    let (section, calls) = listener.outbound.entries.pop_front().unwrap();
    assert_eq!(section.deleted.len(), 2);
    for ghost in &theirs {
        assert!(!section.deleted.contains(ghost));
        assert!(listener.players.objects().get(*ghost).is_some());
    }
    assert!(listener.collectibles.offered.contains(&(b, vista)));
    assert!(!listener.collectibles.offered.contains(&(a, vista)));
    let withdrawals = calls
        .iter()
        .chain(listener.outbound.rpcs.iter())
        .filter(|c| matches!(c, HostRpc::ModeNotification(n) if !n.enabled))
        .count();
    assert_eq!(withdrawals, 1);
}

/// Two participants on one donor car (T14): A's accept updates only A's
/// live HUD; B's HUD gets no record and keeps its values.
#[test]
fn a_donor_accept_updates_only_the_accepting_participants_hud() {
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, a) = setup(&empty);
    let (content, donor) = donor_content();
    install(&mut listener, &content);
    let b = second_participant(&mut listener);
    let none = BTreeSet::new();
    let both = BTreeSet::from([(a, donor), (b, donor)]);
    let mut players = listener.players.clone();
    spot_logic_changes(
        &content,
        &mut players,
        &mut listener.collectibles.logics,
        &mut listener.collectibles.message_until,
        [(Logic::SpeedCheck, &both), (Logic::Hud, &both)],
        (&none, 900),
    )
    .unwrap();
    listener.players = players;
    let ours = listener.collectibles.logics[&(a, donor, Logic::Hud)];
    let theirs = listener.collectibles.logics[&(b, donor, Logic::Hud)];
    assert_ne!(ours, theirs);
    listener.outbound.entries.clear();
    listener.outbound.sections.clear();
    listener.world_ms = 1_000;
    listener.collectibles.accept(a, donor);
    listener.advance_cinematics(&content, &none, 1_000).unwrap();
    let updates: Vec<_> = listener
        .outbound
        .entries
        .iter()
        .map(|(section, _)| section)
        .chain(listener.outbound.sections.iter())
        .flat_map(|section| &section.records)
        .filter(|record| record.initial.is_none())
        .collect();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].id, ours);
    assert_eq!(hud_fields(updates[0]), (Some(true), Some(1)));
    assert!(
        listener
            .outbound
            .entries
            .iter()
            .flat_map(|(section, _)| &section.deleted)
            .all(|&ghost| ghost != theirs)
    );
    assert!(listener.players.objects().get(theirs).is_some());
    assert!(!listener.collectibles.runs.contains_key(&(b, donor)));
    assert_eq!(
        listener.collectibles.logics.get(&(b, donor, Logic::Hud)),
        Some(&theirs)
    );
}

/// An `activitynotificationplb` gate notification logic on `gate`
/// (constructed: root, the area's channel, its SyncedBool; the gate volume's
/// set filter), as the activities lane spawns it for the gate's members.
fn gate_notification_logic(
    gate: nfs_content::events::discovery::Endpoint,
) -> nfs_content::events::activities::ModeLogic {
    use nfs_content::events::{Binding, Field, Layout, activities::NOTIFICATION_LOGIC};
    use nfs_world::replication::entity::{Kind, creation::Asset};
    let field = |kind, class: &str, object, binding| Field {
        kind,
        class: class.into(),
        asset: NOTIFICATION_LOGIC.into(),
        object,
        binding,
        mirrors: None,
    };
    nfs_content::events::activities::ModeLogic {
        layout: Layout {
            blueprint: NOTIFICATION_LOGIC.into(),
            asset: Asset {
                bundle: 7,
                type_id: 3404,
                local_index: 2,
            },
            catalog: vec![(3399, 1), (3404, 12)],
            bus_count: 2,
            sub_id: 3,
            occurrence: 0,
            fields: vec![
                field(Kind::Root, "ParticipantLogicEntityData", 1, None),
                field(
                    Kind::RpcReference,
                    "LinkedSchematicChannelReferenceEntityData",
                    19,
                    Some(Binding::Scene {
                        content_key: gate.scene_key,
                        serializer: 80,
                    }),
                ),
                field(Kind::BoolProperty, "SyncedBoolEntityData", 2, None),
            ],
        },
        owner: nfs_content::events::activities::LogicOwner::Scene,
        sets: vec![(
            "VolumeParticipantSetFilterEntityData".into(),
            Some((gate.scene_key, gate.serializer)),
        )],
        screenshot: vec![],
    }
}

/// E1285 vista 1 creation frame (`-1997 DELETE activitynotificationplb
/// #1472` with the mode's creation, before the speed check and HUD): the
/// cinematic deletes the participant's live gate notification logic of a
/// gate the cinematic leaves, in its creation section, and the activities
/// lane forgets it; a gate the participant stays in and another
/// participant's logic stay.
#[test]
fn cinematic_creation_frame_deletes_the_left_gate_notification() {
    use crate::activities::replication::{
        Modes as ActivityModes,
        tests::{RACE_PLACE, drift_corner_mode},
    };
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    let (content, vista) = vista_content(true);
    cinematic_world(&mut listener, participant, &content, &[15, 59]);
    // The drift corner's gates: one on spot membership 59 (the cinematic
    // leaves it), one on activity volume 112 (the participant stays).
    let mut source = crate::activities::tests::activities();
    for (index, activity) in source.activities.iter_mut().enumerate() {
        activity.volume = site(110 + index);
    }
    let corner = source
        .activities
        .iter_mut()
        .find(|a| a.family == nfs_content::events::activities::Family::DriftCorner)
        .unwrap();
    let template = corner.gates[0].clone();
    corner.gates = [59, 112]
        .map(|index| nfs_content::events::activities::Gate {
            volume: site(index),
            ..template.clone()
        })
        .to_vec();
    let corner_key = corner.key;
    let mut mode = drift_corner_mode(corner_key, RACE_PLACE);
    let first = mode.logics.len();
    mode.logics.push(gate_notification_logic(site(59)));
    mode.logics.push(gate_notification_logic(site(112)));
    let activities = crate::activities::Content::new(source)
        .unwrap()
        .with_modes(ActivityModes::new(vec![mode]).unwrap());
    let modes = activities.modes().unwrap();
    assert_eq!(modes.notification_logic(corner_key, site(59)), Some(first));
    assert_eq!(
        modes.notification_logic(corner_key, site(112)),
        Some(first + 1)
    );
    let mut progression = (**listener.progression.as_ref().unwrap()).clone();
    progression.activities = Some(Arc::new(activities));
    listener.progression = Some(Arc::new(progression));
    let b = second_participant(&mut listener);
    // Stand-in live logics for the activities lane's map (any live entity:
    // the collectible lane deletes by ghost).
    let mut players = listener.players.clone();
    let mut live = || {
        content
            .spawn_presence(
                &mut players,
                crate::collectibles::Presence::Cooldown,
                participant,
            )
            .unwrap()
            .unwrap()
            .id
    };
    let (left, stays, others) = (live(), live(), live());
    listener.players = players;
    let replication = listener.activity_runs.replication_mut();
    replication.insert_scene_logic_for_test(participant, corner_key, first, left);
    replication.insert_scene_logic_for_test(participant, corner_key, first + 1, stays);
    replication.insert_scene_logic_for_test(b, corner_key, first, others);
    let none = BTreeSet::new();
    spot_logics_for(&mut listener, &content, participant, vista, &none);
    let speed_check = listener.collectibles.logics[&(participant, vista, Logic::SpeedCheck)];
    let hud = listener.collectibles.logics[&(participant, vista, Logic::Hud)];
    listener.collectibles.offer_for_test(participant, vista);
    listener.outbound.rpcs.clear();
    listener.outbound.entries.clear();
    listener.outbound.sections.clear();
    listener.world_ms = 1_000;
    listener.collectibles.accept(participant, vista);
    listener.advance_cinematics(&content, &none, 1_000).unwrap();
    let (section, _) = listener.outbound.entries.pop_front().unwrap();
    assert_eq!(
        section.deleted,
        [left, speed_check, hud],
        "the gate notification before the spot logics"
    );
    assert!(listener.players.objects().get(left).is_none());
    assert!(!listener.world_volumes.member(participant, site(59)));
    assert!(listener.world_volumes.member(participant, site(112)));
    let replication = listener.activity_runs.replication();
    assert_eq!(
        replication.scene_logic(participant, corner_key, first),
        None
    );
    assert_eq!(
        replication.scene_logic(participant, corner_key, first + 1),
        Some(stays)
    );
    assert_eq!(replication.scene_logic(b, corner_key, first), Some(others));
    for ghost in [stays, others] {
        assert!(listener.players.objects().get(ghost).is_some());
    }
    // Without the activities lane's logic the frame is unchanged.
    let (_, _, empty) = crate::progression::tests::local();
    let (mut listener, participant) = setup(&empty);
    cinematic_world(&mut listener, participant, &content, &[15, 59]);
    spot_logics_for(&mut listener, &content, participant, vista, &none);
    listener.outbound.entries.clear();
    listener.world_ms = 1_000;
    listener.collectibles.accept(participant, vista);
    listener.advance_cinematics(&content, &none, 1_000).unwrap();
    let (section, _) = listener.outbound.entries.pop_front().unwrap();
    assert_eq!(section.deleted.len(), 2, "speed check and HUD only");
}

/// A second participant of this connection.
fn second_participant(listener: &mut PlayerListener) -> u16 {
    let persona = listener.persona;
    let player = listener
        .players
        .create(
            HOST_SELECTOR as u8,
            persona,
            nfs_world::replication::players::Request {
                name: b"Second".to_vec(),
                flag: false,
                slot: 1,
            },
        )
        .unwrap()
        .unwrap()
        .id;
    listener
        .players
        .join(HOST_SELECTOR as u8, persona, player)
        .unwrap()
        .unwrap()
        .id
}

/// Continuous unrelated section inflow does not hold the committed
/// collected notifications: they wait only for the lane's own output.
#[tokio::test]
async fn collected_notifications_follow_the_lanes_own_output_under_unrelated_inflow() {
    let (repository, account, empty) = crate::progression::tests::local();
    let repository = Arc::new(repository);
    let (mut listener, participant) = setup(&empty);
    let profile = service(repository.clone(), account);
    listener.advance_collectibles(1_000).unwrap();
    assert_eq!(values(&mut listener), [(14, 0)]);
    assert!(
        listener
            .collect(participant, key("Donut_101"), &BTreeSet::new())
            .unwrap()
    );
    let request = listener.take_story().unwrap();
    let committed = profile
        .story_for_test(&request, Timestamp(10))
        .await
        .unwrap();
    listener.story_committed(&request, committed).unwrap();
    assert_eq!(values(&mut listener), [(11, 1), (14, 1)]);
    // A restored table on a new connection while unrelated output keeps the
    // section and entry queues busy.
    let unrelated = || modes::section_of(vec![], vec![]);
    let saved = repository.snapshot(account).unwrap();
    let (mut restarted, _) = setup(&saved);
    restarted
        .outbound
        .resize_sections(MAX_PENDING - 1, unrelated());
    restarted
        .outbound
        .resize_entries(MAX_PENDING - 1, (unrelated(), vec![]));
    restarted.advance_collectibles(5_000).unwrap();
    assert_eq!(values(&mut restarted), [(11, 1), (14, 1)]);
    // The lane's barrier: output produced before it holds the next update
    // until it was taken; inflow produced after it does not.
    restarted.collectibles.output = Some(restarted.outbound.barrier());
    restarted.outbound.seal();
    restarted.outbound.push_section(unrelated());
    restarted.collectibles.sent = Default::default();
    restarted.advance_collectibles(5_100).unwrap();
    assert!(
        values(&mut restarted).is_empty(),
        "output before the barrier waits"
    );
    restarted.outbound.sections.clear();
    restarted.outbound.entries.clear();
    restarted.outbound.seal();
    restarted
        .outbound
        .resize_sections(MAX_PENDING - 1, unrelated());
    restarted.advance_collectibles(5_200).unwrap();
    assert_eq!(values(&mut restarted), [(11, 1), (14, 1)]);
}

// Executes: COL-DON-002
// Spec: COL-DON-002
#[test]
fn executes_col_don_002() {
    crate::feature_steps::example(
        include_str!("../../../../../../specs/collectibles/donut-spots.feature"),
        "COL-DON-002",
        &[
            "Given the driver's game is ready to play sounds at an uncollected donut spot",
            "When the driver completes the spot for the first time",
            "Then once the completion is saved, the server sends that driver's game the success sound, collection notice, updated donut count and HUD change",
            "When the driver revisits the collected spot",
            "Then the server sends the success sound again without a new completion or another donut-count update",
            "When the driver leaves an attempt unfinished",
            "Then the server sends no success sound",
        ],
        a_donut_spot_runs_its_game_mode_in_the_official_order,
    );
}

// Executes: COL-CAR-001
// Spec: COL-CAR-001
#[test]
fn executes_col_car_001() {
    crate::feature_steps::example(
        include_str!("../../../../../../specs/collectibles/donor-cars.feature"),
        "COL-CAR-001",
        &[
            "Given a driver with an uncollected donor car is offered its reward",
            "When the driver accepts the donor car and the server commits the collection",
            "Then the inventory change identifies one unclaimed part and the account has one unread donor message",
            "Then the server marks the car collected, withdraws its offer and announces the message",
            "Then replaying the collection leaves the save unchanged",
        ],
        a_donor_completion_awards_a_claimable_part_and_its_message_once,
    );
}

// Executes: COL-CIN-001
// Spec: COL-CIN-001
#[test]
fn executes_col_cin_001() {
    crate::feature_steps::example(
        include_str!("../../../../../../specs/collectibles/vista-and-urbex-spots.feature"),
        "COL-CIN-001",
        &[
            "Given the driver is at a vista with an available cinematic",
            "When the driver accepts the vista prompt",
            "Then the server starts the cinematic and instructs the car to hold its handbrake",
            "When the cinematic stops and the game acknowledges its end",
            "Then the server releases the car from the handbrake hold",
            "Then once the cinematic is cleared, a driver still at the vista at low speed can receive the prompt again",
        ],
        a_vista_runs_its_cinematic_game_mode,
    );
}

// Executes: COL-CIN-002
// Spec: COL-CIN-002
#[test]
fn executes_col_cin_002() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    crate::feature_steps::run(
        include_str!("../../../../../../specs/collectibles/vista-and-urbex-spots.feature"),
        "COL-CIN-002",
        || {
            let (repository, account, empty) = crate::progression::tests::local();
            (
                setup(&empty),
                service(Arc::new(repository), account),
                None,
                None,
            )
        },
        |((listener, participant), profile, active, request), keyword, step| {
            let none = BTreeSet::new();
            match (keyword, step) {
                (
                    "Given",
                    "a driver slows down at an uncollected vista spot"
                    | "a driver slows down at an uncollected urbex spot",
                ) => {
                    let family = if step.contains("urbex") {
                        Family::Urbex
                    } else {
                        Family::Vista
                    };
                    let (content, key) = cinematic_content(family, false);
                    install(listener, &content);
                    let inside = [(*participant, site(15))];
                    assert_eq!(
                        offer_pass(listener, &inside, &none, Some(1.)),
                        [(VISTA_OFFER, true)]
                    );
                    let prompt = prompt_call(
                        listener.players.objects().scene(SCENE).unwrap(),
                        selector_of(listener, PROMPT),
                        *participant,
                        0,
                    );
                    assert_eq!(
                        listener
                            .collectible_prompt(&listener.players, prompt.span())
                            .unwrap(),
                        Prompt::Accepted(*participant, key)
                    );
                    *active = Some((content, key));
                }
                (
                    "When",
                    "the driver accepts the offered cinematic and its two-second result delay expires",
                ) => {
                    let (content, key) = active.as_ref().unwrap();
                    listener.world_ms = 1_000;
                    listener.collectibles.accept(*participant, *key);
                    for now in [1_000, 2_999] {
                        listener.advance_cinematics(content, &none, now).unwrap();
                        assert!(listener.story_pending.is_empty());
                    }
                    listener.advance_cinematics(content, &none, 3_000).unwrap();
                    assert!(
                        !entries(listener).is_empty(),
                        "mode creation precedes the write"
                    );
                    *request = listener.take_story();
                }
                ("Then", "one completion is committed for that spot") => {
                    let (_, key) = active.as_ref().unwrap();
                    let req = request.as_ref().unwrap();
                    assert!(
                        matches!(req.action, crate::net::items::story::Action::Collect { key: k } if k == *key)
                    );
                    let committed = rt
                        .block_on(profile.story_for_test(req, Timestamp(10)))
                        .unwrap();
                    assert!(stored(&committed.loaded).unwrap().contains(key));
                    let before = committed.loaded.clone();
                    listener.story_committed(req, committed).unwrap();
                    let repeated = rt
                        .block_on(profile.story_for_test(req, Timestamp(11)))
                        .unwrap();
                    assert_eq!(repeated.loaded.tables(), before.tables());
                    assert!(repeated.notifications.is_empty());
                }
                ("Then", "the driver can accept the same scenic spot after its cinematic ends") => {
                    let (content, key) = active.as_ref().unwrap();
                    let collected = stored(listener.persistent.as_ref().unwrap()).unwrap();
                    assert!(collected.contains(key));
                    let sequence = listener.collectibles.runs[&(*participant, *key)]
                        .sequence
                        .unwrap();
                    listener
                        .advance_spot_modes(content, &collected, &[], 7_000)
                        .unwrap();
                    let answer = nfs_world::sequences::Completed {
                        sequence,
                        participant: *participant,
                    }
                    .encode()
                    .unwrap();
                    let ack = listener
                        .spot_mode_input(&listener.players, answer.span())
                        .unwrap();
                    listener.world_ms = 7_020;
                    listener.spot_modes_acked(vec![ack]);
                    for now in [7_170, 8_320, 17_170] {
                        listener
                            .advance_spot_modes(content, &collected, &[], now)
                            .unwrap();
                    }
                    assert!(listener.collectibles.runs.is_empty());
                    let inside = [(*participant, site(15))];
                    assert_eq!(
                        offer_pass(listener, &inside, &collected, Some(1.)),
                        [(VISTA_OFFER, true)]
                    );
                    let retry = prompt_call(
                        listener.players.objects().scene(SCENE).unwrap(),
                        selector_of(listener, PROMPT),
                        *participant,
                        0,
                    );
                    assert_eq!(
                        listener
                            .collectible_prompt(&listener.players, retry.span())
                            .unwrap(),
                        Prompt::Accepted(*participant, *key)
                    );
                }
                _ => return false,
            }
            true
        },
    );
}
