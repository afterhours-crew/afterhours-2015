// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::garage_logic::{GarageLogic, Which};
use crate::net::players::scoring::{AwardRequest, Credited};
use nfs_world::game_mode::Arguments;
use nfs_world::replication::entity::Initial;

struct Case {
    listener: PlayerListener,
    profile: crate::net::items::Profile,
    participant: u16,
    player: u16,
    ghost: u16,
    selector: u16,
}

fn world() -> (nfs_world::replication::players::Players, u16) {
    let (mut players, _) = crate::garage_logic::tests::world();
    let player = players
        .create(
            HOST_SELECTOR as u8,
            100,
            nfs_world::replication::players::Request {
                name: b"Owned".to_vec(),
                flag: false,
                slot: 0,
            },
        )
        .unwrap()
        .unwrap()
        .id;
    let participant = players
        .join(HOST_SELECTOR as u8, 100, player)
        .unwrap()
        .unwrap()
        .id;
    (players, participant)
}

fn case() -> Case {
    let (mut players, participant) = world();
    let replication::Initial::Participant(owner) =
        &players.objects().get(participant).unwrap().initial
    else {
        panic!()
    };
    let player = owner.player;
    assert_ne!(player, participant);
    assert!(matches!(
        players.objects().get(player).unwrap().initial,
        replication::Initial::Player(_)
    ));
    let logic =
        Arc::new(GarageLogic::from_json(&crate::garage_logic::tests::reputation_json()).unwrap());
    let mut ghosts = BTreeMap::new();
    logic
        .produce_with_reputation(
            Which::Spawn,
            &mut players,
            participant,
            &mut ghosts,
            Some(scores(0)),
        )
        .unwrap();
    let ghost = ghosts[&277];
    let replication::Initial::Entity { fields, .. } =
        &players.objects().get(ghost).unwrap().initial
    else {
        panic!()
    };
    let selector = fields[3].rpc().unwrap().selector;
    let repository = Arc::new(MemoryRepository::new());
    let account = AccountId::from_owned_config([72; 16]).unwrap();
    let inventory = Arc::new(nfs_world::items::InventoryCatalog::new([], vec![]).unwrap());
    let catalog = tables();
    let initial =
        nfs_services::inventory::load(repository.as_ref(), account, &inventory, 1, Timestamp(1))
            .unwrap();
    let initial = catalog
        .ensure_loaded(repository.as_ref(), account, initial, Timestamp(2))
        .unwrap()
        .0;
    let profile = Service::new(repository, inventory)
        .with_persistent(catalog.clone())
        .bind(account);
    let mut listener = PlayerListener::new(100);
    listener.players = players;
    assert!(
        listener
            .players
            .owns_participant(HOST_SELECTOR as u8, 100, participant)
    );
    listener.logic = Some(logic);
    listener.logic_ghosts.insert(participant, ghosts);
    listener.persistent = Some(Arc::new(catalog.view(&initial).unwrap()));
    Case {
        listener,
        profile,
        participant,
        player,
        ghost,
        selector,
    }
}

fn scores(total: i32) -> Scores {
    Scores {
        total,
        build: 0,
        crew: 0,
        outlaw: 0,
        speed: total,
        style: 0,
    }
}

impl Case {
    fn request(&self, amount: i32, batch_id: u64) -> AwardRequest {
        AwardRequest {
            participant: self.participant,
            credit: scores(amount),
            // Inventory initialization owns batch 1. Runtime scoring supplies
            // its own disjoint session/sequence namespace.
            batch_id: 0x1000_0000 + batch_id,
            thresholds: Thresholds::new(vec![0, 10, 25]).unwrap(),
            player_index: Some(0),
            event: None,
            story: None,
            grants: Vec::new(),
            withdrawal: None,
        }
    }
    async fn commit(&self, request: &AwardRequest) -> Credited {
        self.profile
            .credit_for_test(request, Timestamp(3))
            .await
            .unwrap()
    }
    fn levels(&self) -> Vec<u32> {
        self.listener
            .outbound
            .rpcs
            .iter()
            .map(|rpc| {
                let HostRpc::GameMode(call) = rpc else {
                    panic!("unexpected call")
                };
                assert_eq!(call.target, self.ghost);
                assert_eq!(call.selector, self.selector);
                assert_eq!(call.method, 0);
                assert_eq!(call.reference, Some(self.player));
                assert_ne!(call.reference, Some(self.participant));
                let Arguments::Word(value) = call.arguments else {
                    panic!()
                };
                // Exercise the production envelope encoder with the actual owned
                // target/player and the serializer's current publication serial.
                call.encode().unwrap();
                value
            })
            .collect()
    }
}

#[tokio::test]
async fn level_stat_follows_committed_property_changes_not_each_award_or_retry() {
    let mut c = case();
    let untouched = case();
    for (amount, batch, expected) in [
        (9, 1, vec![]),
        (1, 2, vec![2]),
        (1, 3, vec![2]),
        (20, 4, vec![2, 3]),
    ] {
        let request = c.request(amount, batch);
        let before = c.listener.players.objects().snapshot();
        let committed = c.commit(&request).await;
        assert!(
            !committed.replayed,
            "a fresh award cannot collide with initialization"
        );
        assert_eq!(
            c.listener.players.objects().snapshot(),
            before,
            "storage cannot publish"
        );
        c.listener.awarded(&request, committed).unwrap();
        assert_eq!(c.levels(), expected);
        let repeat = c.commit(&request).await;
        assert!(repeat.replayed);
        c.listener.awarded(&request, repeat).unwrap();
        assert_eq!(
            c.levels(),
            expected,
            "re-adoption must not repeat a changed event"
        );
    }
    assert!(untouched.levels().is_empty());
    assert_eq!(
        Scores::load(untouched.listener.persistent.as_ref().unwrap()).unwrap(),
        scores(0)
    );
}

#[tokio::test]
async fn newer_loaded_view_does_not_suppress_an_unpublished_level_change() {
    let mut c = case();
    let request = c.request(25, 1);
    let committed = c.commit(&request).await;
    c.listener.persistent = Some(committed.loaded.clone());
    c.listener.awarded(&request, committed).unwrap();
    assert_eq!(
        c.levels(),
        [3],
        "a multi-threshold credit publishes its resulting level once"
    );
}

#[tokio::test]
async fn map_changes_precede_each_held_level_and_its_keepers() {
    use crate::event_logic::{availability, catalog::Catalog, tests as event};
    use crate::scoring::tests::{add_keeper_scene, content_with_event_bank, with_keeper_scene};
    let mut c = case();
    event::add_scenes(&mut c.listener.players, 50);
    super::super::events::tests::enter_free_roam(&mut c.listener, c.participant);
    let mode = event::content();
    let ranges = availability::level_fixture(&mode);
    let sites: Vec<_> = ranges
        .notifications()
        .into_iter()
        .map(|s| {
            c.listener
                .players
                .objects()
                .scene_endpoint(s.scene_key, s.serializer)
                .unwrap()
        })
        .collect();
    c.listener.events = Some(Arc::new(Catalog::new_gated(vec![mode], ranges).unwrap()));
    c.listener.progression = Some(Arc::new(
        crate::progression::Content::from_json(&crate::progression::tests::combined()).unwrap(),
    ));
    let keepers = add_keeper_scene(&mut c.listener.players, 40);
    c.listener.scoring = Some(Arc::new(with_keeper_scene(
        content_with_event_bank(0),
        keepers,
    )));
    let first = c.request(10, 1);
    let second = c.request(15, 2);
    c.listener
        .scoring_state
        .held
        .extend([first.batch_id, second.batch_id]);
    let mut exchanges = crate::net::items::Exchanges::new(Some(c.profile.clone()), 1);
    c.listener
        .scoring_state
        .pending_awards
        .push_back(first.clone());
    let filler = HostRpc::Query(nfs_world::participants::EntityCall {
        entity: c.ghost,
        selector: c.selector,
        serial: nfs_protocol::world::rpc::Serial::new(0).unwrap(),
        method: 0,
    });
    // Seven slots fit the level and six keepers, but not its map change.
    c.listener
        .outbound
        .resize_rpcs(nfs_world::session::MAX_RPC_QUEUE - 7, filler);
    exchanges.start(&mut c.listener, 1, Timestamp(3));
    assert!(exchanges.working());
    assert!(exchanges.completed(&mut c.listener).await);
    assert!(c.listener.scoring_state.held_rpcs.is_empty());
    exchanges.start(&mut c.listener, 2, Timestamp(4));
    assert!(
        !exchanges.working(),
        "the durable credit must not be applied again"
    );
    assert!(c.listener.scoring_state.held_rpcs.is_empty());
    c.listener.outbound.rpcs.clear();
    exchanges.start(&mut c.listener, 3, Timestamp(5));
    assert!(c.listener.outbound.rpcs.is_empty());
    // The score-derived site is independent of the old/new level pair.
    // It still publishes on the ordinary tick while the credit is held.
    c.listener.advance_events(100).unwrap();
    let ordinary: Vec<_> = c
        .listener
        .outbound
        .rpcs
        .drain(..)
        .filter_map(|r| match r {
            HostRpc::GameMode(call) if sites.contains(&(call.target, call.selector)) => {
                Some((call.target, call.selector))
            }
            _ => None,
        })
        .collect();
    assert_eq!(ordinary, [sites[2]]);
    c.listener.scoring_state.pending_awards.push_back(second);
    exchanges.start(&mut c.listener, 100, Timestamp(6));
    assert!(exchanges.completed(&mut c.listener).await);
    let calls: Vec<_> = c.listener.outbound.rpcs.drain(..).collect();
    assert_eq!(calls.len(), 17);
    let map = |n: usize, site: usize, method| {
        let HostRpc::GameMode(call) = &calls[n] else {
            panic!("map")
        };
        assert_eq!((call.target, call.selector), sites[site]);
        assert_eq!(
            (call.method, call.reference, &call.arguments),
            (method, None, &Arguments::None)
        );
    };
    map(0, 0, 0);
    map(8, 0, 1);
    map(9, 1, 0);
    for (i, level, amount) in [(1, 2, 10), (10, 3, 15)] {
        let HostRpc::GameMode(call) = &calls[i] else {
            panic!("level")
        };
        assert_eq!(
            (call.target, call.reference, &call.arguments),
            (c.ghost, Some(c.player), &Arguments::Word(level))
        );
        for (rpc, index) in calls[i + 1..i + 7].iter().zip([0, 2, 3, 1, 4, 5]) {
            let HostRpc::GameMode(keeper) = rpc else {
                panic!("keeper")
            };
            assert_eq!(keeper.selector, keepers[index]);
            assert_eq!(keeper.reference, Some(c.participant));
            let Arguments::ScoreAward {
                amount: credited, ..
            } = keeper.arguments
            else {
                panic!("credit")
            };
            assert_eq!(credited, if index == 0 || index == 4 { amount } else { 0 });
        }
    }
    c.listener.advance_events(200).unwrap();
    assert!(!c.listener.outbound.rpcs.iter().any(
        |r| matches!(r, HostRpc::GameMode(call) if sites.contains(&(call.target, call.selector)))
    ));
}

#[tokio::test]
async fn full_queue_preserves_old_projection_and_retries_the_committed_level() {
    let mut c = case();
    let request = c.request(10, 1);
    let committed = c.commit(&request).await;
    let before = c.listener.players.objects().snapshot();
    let generation = c.listener.persistent.as_ref().unwrap().generation();
    let filler = HostRpc::Query(nfs_world::participants::EntityCall {
        entity: c.ghost,
        selector: c.selector,
        serial: nfs_protocol::world::rpc::Serial::new(0).unwrap(),
        method: 0,
    });
    c.listener
        .outbound
        .resize_rpcs(nfs_world::session::MAX_RPC_QUEUE, filler);
    assert_eq!(
        c.listener.awarded(&request, committed),
        Err(replication::Error::Bound)
    );
    assert_eq!(c.listener.players.objects().snapshot(), before);
    assert_eq!(
        c.listener.persistent.as_ref().unwrap().generation(),
        generation
    );
    assert!(c.listener.scoring_state.dirty.is_empty());
    c.listener.outbound.rpcs.clear();
    let retry = c.commit(&request).await;
    assert!(retry.replayed);
    c.listener.awarded(&request, retry).unwrap();
    assert_eq!(c.levels(), [2]);
}

#[tokio::test]
async fn foreign_participant_mapping_cannot_publish_or_mutate_its_projection() {
    let mut c = case();
    let request = c.request(10, 1);
    let committed = c.commit(&request).await;
    // A foreign participant cannot borrow this local account's mapping.
    c.listener.persona = 200;
    let before = c.listener.players.objects().snapshot();
    c.listener.awarded(&request, committed).unwrap();
    assert!(c.levels().is_empty());
    assert_eq!(c.listener.players.objects().snapshot(), before);
}

#[tokio::test]
async fn reconnect_initializes_the_stat_from_saved_level_without_repeating_the_change() {
    let mut c = case();
    let request = c.request(10, 1);
    let committed = c.commit(&request).await;
    c.listener.awarded(&request, committed).unwrap();
    let durable = Scores::load(c.listener.persistent.as_ref().unwrap()).unwrap();
    let logic = c.listener.logic.as_ref().unwrap();
    let (mut players, participant) = world();
    let mut ghosts = BTreeMap::new();
    logic
        .produce_with_reputation(
            Which::Spawn,
            &mut players,
            participant,
            &mut ghosts,
            Some(durable),
        )
        .unwrap();
    let replication::Initial::Entity { fields, .. } =
        &players.objects().get(ghosts[&277]).unwrap().initial
    else {
        panic!()
    };
    assert_eq!(fields[2], Initial::I32Property(Some(2)));
    assert!(matches!(
        fields[3],
        Initial::RpcVariant {
            value: Some((0, Some(2))),
            ..
        }
    ));
    c.listener.players = players;
    c.listener.logic_ghosts = BTreeMap::from([(participant, ghosts)]);
    c.listener.outbound.rpcs.clear();
    let repeated = c.commit(&request).await;
    c.listener.awarded(&request, repeated).unwrap();
    assert!(c.levels().is_empty());
}
