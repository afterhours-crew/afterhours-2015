// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::{
    garage_logic::{GarageLogic, Which},
    persistent::key,
};
use nfs_storage::{AccountId, InventoryRepository, MemoryRepository, Timestamp};
use nfs_world::game_mode::Arguments;
use serde_json::json;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

struct Repository {
    inner: MemoryRepository,
    fail: AtomicBool,
}
impl InventoryRepository for Repository {
    fn open(&self, a: AccountId) -> Result<nfs_storage::Snapshot, nfs_storage::Error> {
        self.inner.open(a)
    }
    fn snapshot(&self, a: AccountId) -> Result<nfs_storage::Snapshot, nfs_storage::Error> {
        self.inner.snapshot(a)
    }
    fn receipt(
        &self,
        a: AccountId,
        id: u64,
    ) -> Result<Option<nfs_storage::Applied>, nfs_storage::Error> {
        self.inner.receipt(a, id)
    }
    fn apply_with_note(
        &self,
        a: AccountId,
        b: &nfs_storage::Batch,
        note: Option<i64>,
        n: Timestamp,
    ) -> Result<nfs_storage::Applied, nfs_storage::Error> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(nfs_storage::Error::Storage);
        }
        self.inner.apply_with_note(a, b, note, n)
    }
}

struct Case {
    listener: PlayerListener,
    repository: Arc<Repository>,
    profile: crate::net::items::Profile,
    account: AccountId,
    participant: u16,
    player: u16,
    car: u16,
    /// The garage population and item scene, kept to replace the world car.
    population: crate::vehicle_content::population::Population,
    items: Arc<nfs_world::items::Collection>,
    scene_key: u32,
}

fn case() -> Case {
    let (mut listener, participant, items) = super::super::prologue::tests::setup();
    let owner = crate::vehicle_content::population::Owner {
        connection: HOST_SELECTOR as u8,
        persona: listener.persona,
        participant,
    };
    let content = listener.vehicles.clone().unwrap();
    let layout = crate::vehicle_content::population::tests::world_layout(&content.layout);
    let inventory = crate::vehicle_content::population::tests::inventory(items.clone());
    let population = listener.population.as_mut().unwrap();
    population
        .spawn(
            &mut listener.players,
            owner,
            inventory.clone(),
            &content.vehicles,
            &layout,
            [0.; 3],
        )
        .unwrap();
    let spawned = population
        .spawn_world(
            &mut listener.players,
            owner,
            &inventory,
            &content.vehicles,
            &layout,
        )
        .unwrap();
    let car = spawned
        .records
        .iter()
        .find(|r| matches!(r.initial, Some(replication::Initial::Vehicle { .. })))
        .unwrap()
        .id;
    listener.world_cars.insert(car, (participant, true));
    listener.prologue = None;
    let population = listener.population.take().unwrap();
    listener.inventory = None;
    listener.replication_origin_ms = Some(0);
    listener.world_ms = 0;
    let scene_key = layout.item_scene_key;
    let logic = Arc::new(GarageLogic::from_json(&json!({
        "format":"nfs-garage-logic","version":1,"build_sha256":crate::content::BUILD,
        "content":{"catalogs":[{"bundle":87,"entries":[[14,1]]}],
            "profiles":[{"asset":{"bundle":87,"type_id":14,"local_index":0},
                "serializers":["root","rpc_variant","rpc_variant"]}]},
        "spawn":{"entities":[],"scene_updates":[]}, "entry":{"entities":[],"scene_updates":[]},
        "exit":{"entities":[],"scene_updates":[],"events":[{"target":{"scene_content_key":scene_key},"entity":1,"event":1}]},
        "arrived":{"entities":[{"capture_id":8,"asset":{"bundle":87,"type_id":14,"local_index":0},
            "blueprint":{"scene_content_key":scene_key},"roles":[{"kind":"root","bus_count":1},
                {"kind":"variant","tag":null,"value":null},{"kind":"variant","tag":null,"value":null}]}],"scene_updates":[]},
        "driving_distance":{"role":8,"kilometres":1,"miles":2,"period_seconds":1,"metres_per_mile":1609.344}
    })).unwrap());
    let mut ghosts = BTreeMap::new();
    logic
        .produce(
            Which::Arrived,
            &mut listener.players,
            participant,
            &mut ghosts,
        )
        .unwrap();
    listener.logic = Some(logic);
    listener.logic_ghosts.insert(participant, ghosts);
    let progression = Arc::new(
        crate::progression::Content::from_json(&crate::progression::tests::combined()).unwrap(),
    );
    let mut definition = crate::progression::tests::table_definition();
    let stats = definition["tables"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|t| t["name"] == "GameplayStatsTable")
        .unwrap();
    stats["columns"][0] = json!({"name":"DistanceDriven","key":key("DistanceDriven"),"value_type":"int","default":"0"});
    let tables = Arc::new(crate::persistent::Catalog::from_json(&definition).unwrap());
    let repository = Arc::new(Repository {
        inner: MemoryRepository::default(),
        fail: AtomicBool::new(false),
    });
    let account = AccountId::from_owned_config([66; 16]).unwrap();
    let catalog = Arc::new(nfs_world::items::InventoryCatalog::new([], vec![]).unwrap());
    let initial =
        nfs_services::inventory::load(repository.as_ref(), account, &catalog, 1, Timestamp(1))
            .unwrap();
    let (_, loaded) = tables
        .ensure_loaded(repository.as_ref(), account, initial, Timestamp(2))
        .unwrap();
    let restored = progression
        .catalog
        .restore(&loaded, progression.settings)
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
    listener.progression = Some(progression);
    listener.persistent = Some(Arc::new(loaded));
    let profile = crate::net::items::Service::new(repository.clone(), catalog)
        .with_persistent(tables)
        .bind(account);
    let replication::Initial::Participant(owner) =
        &listener.players.objects().get(participant).unwrap().initial
    else {
        panic!()
    };
    let player = owner.player;
    Case {
        listener,
        repository,
        profile,
        account,
        participant,
        player,
        car,
        population,
        items,
        scene_key,
    }
}

impl Case {
    /// The client's chassis report: the accepted pose and its receipt, as
    /// `vehicle_reports` stores them.
    fn move_to(&mut self, world_ms: u64, x: f32) {
        self.report(world_ms, [x, 0., 0.]);
    }
    fn report(&mut self, world_ms: u64, position: [f32; 3]) {
        self.place(position);
        self.listener
            .players
            .record_pose(self.car, world_ms)
            .unwrap();
        self.tick(world_ms);
    }
    /// A host-side chassis write without any client report, such as the
    /// pose a car is created with.
    fn place(&mut self, position: [f32; 3]) {
        let physics = self
            .listener
            .players
            .vehicle_physics(HOST_SELECTOR as u8, self.listener.persona, self.car)
            .unwrap();
        let mut motion = physics.decode([0.; 3]).unwrap();
        motion.position = position;
        let controls = replication::vehicle::chassis::Controls::new(0).unwrap();
        let physics = motion.encode([0.; 3], &controls).unwrap();
        self.listener
            .players
            .set_vehicle_physics(
                HOST_SELECTOR as u8,
                self.listener.persona,
                self.car,
                physics,
            )
            .unwrap();
    }
    /// Replace the participant's world car with a new car lifetime, as the
    /// story's temporary car replaces the garage car (`prologue.rs`): the old
    /// car leaves, and the new one is created at a host-chosen pose.
    fn replace_car(&mut self, position: [f32; 3]) {
        let owner = crate::vehicle_content::population::Owner {
            connection: HOST_SELECTOR as u8,
            persona: self.listener.persona,
            participant: self.participant,
        };
        self.listener.world_cars.remove(&self.car);
        self.listener
            .players
            .remove_vehicle(owner.connection, owner.persona, owner.participant, 1)
            .unwrap();
        let content = self.listener.vehicles.clone().unwrap();
        self.population
            .spawn_temporary_world(
                &mut self.listener.players,
                owner,
                crate::vehicle_content::population::TemporaryVehicle {
                    items: self.items.clone(),
                    vehicle: 1,
                    position,
                    basis: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                    blueprint_scene_key: self.scene_key,
                },
                &content.vehicles,
            )
            .unwrap();
        let car = self
            .listener
            .players
            .temporary_vehicle(owner.connection, owner.persona, owner.participant)
            .unwrap();
        assert_ne!(car, self.car, "a new car lifetime");
        self.listener
            .world_cars
            .insert(car, (self.participant, true));
        self.car = car;
    }
    fn tick(&mut self, world_ms: u64) {
        self.listener.world_ms = world_ms;
        self.listener.advance_driving_distance(world_ms);
    }
    async fn commit(&mut self) -> Request {
        let request = self.listener.take_story().expect("distance job");
        let committed = self
            .profile
            .story_for_test(&request, Timestamp(20))
            .await
            .unwrap();
        self.listener.story_committed(&request, committed).unwrap();
        request
    }
    fn metres(&self) -> i32 {
        let snapshot = self.repository.snapshot(self.account).unwrap();
        match snapshot.tables[&key("GameplayStatsTable")].rows[&0][&key("DistanceDriven")] {
            nfs_storage::tables::Value::Int(value) => value,
            _ => panic!(),
        }
    }
    fn publications(&mut self) -> Vec<(u16, u32)> {
        let ghost = self.listener.logic_ghosts[&self.participant][&8];
        self.listener
            .outbound
            .rpcs
            .drain(..)
            .map(|call| {
                let HostRpc::GameMode(call) = call else {
                    panic!("unexpected call")
                };
                assert_eq!(call.target, ghost);
                assert_eq!(call.reference, Some(self.player));
                assert_ne!(call.reference, Some(self.participant));
                assert_eq!(call.method, 0);
                let Arguments::Word(value) = call.arguments else {
                    panic!()
                };
                (call.selector, value)
            })
            .collect()
    }
}

#[tokio::test]
async fn publishes_only_committed_whole_units_to_the_owned_player_and_coalesces_jobs() {
    let mut c = case();
    c.move_to(0, 0.);
    c.move_to(1000, 999.);
    assert_eq!(c.listener.distance.cumulative, 999);
    assert_eq!(c.metres(), 0);
    assert!(c.publications().is_empty());
    c.move_to(2000, 1609.5);
    assert_eq!(c.listener.story_pending.len(), 1);
    c.commit().await;
    assert_eq!(c.metres(), 999);
    c.tick(2000);
    assert_eq!(c.publications(), [(1, 0), (2, 0)]);
    c.commit().await;
    c.tick(2000);
    assert_eq!(c.metres(), 1609);
    assert_eq!(c.publications(), [(1, 1)]);
    c.move_to(3000, 1610.);
    c.commit().await;
    c.tick(3000);
    assert_eq!(c.publications(), [(2, 1)]);
    c.tick(3500);
    assert!(c.publications().is_empty());
    assert!(c.listener.take_story().is_none());
}

#[tokio::test]
async fn continuous_new_samples_do_not_starve_committed_publication() {
    let mut c = case();
    c.move_to(0, 0.);
    c.move_to(1000, 1000.);
    c.move_to(2000, 2000.);
    c.commit().await;
    c.tick(2000);
    assert_eq!(c.metres(), 1000);
    assert_eq!(c.publications(), [(1, 1), (2, 0)]);
    assert_eq!(c.listener.distance.queued, Some(2000));
    c.move_to(3000, 3000.);
    c.commit().await;
    c.tick(3000);
    assert_eq!(c.metres(), 2000);
    assert_eq!(c.publications(), [(1, 2), (2, 1)]);
    assert_eq!(c.listener.distance.queued, Some(3000));
}

#[tokio::test]
async fn storage_failure_retries_without_publishing_or_refusing_movement() {
    let mut c = case();
    c.move_to(0, 0.);
    c.move_to(1000, 2000.);
    let request = c.listener.take_story().unwrap();
    c.repository.fail.store(true, Ordering::SeqCst);
    assert!(
        c.profile
            .story_for_test(&request, Timestamp(30))
            .await
            .is_err()
    );
    c.listener.story_failed(&request);
    assert_eq!(c.metres(), 0);
    assert!(c.publications().is_empty());
    c.tick(1500);
    assert!(c.listener.take_story().is_none());
    c.repository.fail.store(false, Ordering::SeqCst);
    c.move_to(2000, 2100.);
    c.commit().await;
    c.tick(2000);
    assert_eq!(c.metres(), 2100);
    assert_eq!(c.publications(), [(1, 2), (2, 1)]);
    assert_eq!(c.listener.refused, 0);
    assert_eq!(c.listener.distance.failures, 1);
}

#[tokio::test]
async fn retiring_logic_keeps_unsaved_distance_and_new_lifetime_reanchors() {
    let mut c = case();
    c.move_to(0, 0.);
    c.move_to(1000, 1200.);
    let old = c
        .listener
        .logic_ghosts
        .get_mut(&c.participant)
        .unwrap()
        .remove(&8)
        .unwrap();
    c.listener.players.remove_entities(&[old]).unwrap();
    c.tick(1100);
    assert!(c.listener.distance.lifetimes.is_empty());
    c.commit().await;
    assert_eq!(c.metres(), 1200);
    c.tick(1200);
    assert!(c.publications_retired().is_empty());
    let logic = c.listener.logic.clone().unwrap();
    logic
        .produce(
            Which::Arrived,
            &mut c.listener.players,
            c.participant,
            c.listener.logic_ghosts.get_mut(&c.participant).unwrap(),
        )
        .unwrap();
    c.move_to(2000, 20000.);
    c.move_to(3000, 20100.);
    c.commit().await;
    c.tick(3000);
    assert_eq!(c.metres(), 1300);
    assert_eq!(c.publications(), [(1, 1), (2, 0)]);
}

impl Case {
    fn publications_retired(&mut self) -> Vec<HostRpc> {
        self.listener.outbound.rpcs.drain(..).collect()
    }
}

#[tokio::test]
async fn full_publication_queue_retries_both_units_and_drops_calls_to_a_retired_target() {
    let mut c = case();
    c.move_to(0, 0.);
    c.move_to(1000, 1800.);
    c.commit().await;
    let ghost = c.listener.logic_ghosts[&c.participant][&8];
    let filler = HostRpc::GameMode(
        crate::event_logic::call(
            c.listener.players.objects(),
            ghost,
            1,
            1,
            Some(c.player),
            Arguments::Word(99),
        )
        .unwrap(),
    );
    c.listener.outbound.rpcs.clear();
    c.listener
        .outbound
        .resize_rpcs(nfs_world::session::MAX_RPC_QUEUE, filler);
    c.tick(1000);
    assert_eq!(
        c.listener.distance.lifetimes[&c.participant].published,
        None
    );
    c.listener.outbound.rpcs.clear();
    c.tick(1000);
    assert_eq!(c.listener.outbound.rpcs.len(), 2);
    c.listener.outbound.push_rpc(filler);
    c.listener.players.remove_entities(&[ghost]).unwrap();
    c.listener
        .logic_ghosts
        .get_mut(&c.participant)
        .unwrap()
        .remove(&8);
    c.listener.prune_distance_publications();
    assert_eq!(
        c.listener.outbound.rpcs.iter().copied().collect::<Vec<_>>(),
        [filler]
    );
    assert_eq!(c.metres(), 1800);
    assert_eq!(c.listener.distance.failures, 0);
}

#[tokio::test]
async fn full_job_queue_preserves_distance_until_an_account_checkpoint_can_run() {
    let mut c = case();
    c.move_to(0, 0.);
    c.move_to(1000, 100.);
    c.commit().await;
    let filler = Request {
        participant: c.participant,
        player_index: 0,
        progression: c.listener.progression.clone().unwrap(),
        action: Action::Tutorial { key: 77 },
    };
    c.listener.story_pending = std::iter::repeat_n(filler, MAX_PENDING).collect();
    c.move_to(2000, 1000.);
    c.move_to(3000, 1700.);
    assert_eq!(c.listener.distance.cumulative, 1700);
    assert_eq!(c.listener.distance.queued, None);
    assert_eq!(c.metres(), 100);
    c.listener.story_pending.clear();
    c.tick(3000);
    c.commit().await;
    assert_eq!(c.metres(), 1700);
    assert_eq!(c.listener.distance.failures, 0);
}

#[test]
fn foreign_logic_or_writer_cannot_publish_or_acknowledge_owned_distance() {
    let mut c = case();
    c.move_to(0, 0.);
    let player = c
        .listener
        .players
        .create(
            2,
            999,
            replication::players::Request {
                name: b"Other".to_vec(),
                flag: false,
                slot: 0,
            },
        )
        .unwrap()
        .unwrap()
        .id;
    let participant = c.listener.players.join(2, 999, player).unwrap().unwrap().id;
    let mut ghosts = BTreeMap::new();
    c.listener
        .logic
        .as_ref()
        .unwrap()
        .produce(
            Which::Arrived,
            &mut c.listener.players,
            participant,
            &mut ghosts,
        )
        .unwrap();
    c.listener
        .logic_ghosts
        .get_mut(&c.participant)
        .unwrap()
        .insert(8, ghosts[&8]);
    c.move_to(1000, 2000.);
    assert_eq!(c.listener.distance.cumulative, 0);
    assert!(c.listener.outbound.rpcs.is_empty());
    assert!(c.listener.story_pending.is_empty());
    assert_eq!(c.listener.refused, 0);
    assert_eq!(
        c.listener
            .observation(1000, 0, 0, false)
            .health
            .driving_distance_failures,
        1
    );
    assert!(
        c.listener
            .validate_distance_commit(&Action::Distance {
                writer: Writer::default(),
                cumulative: 0
            })
            .is_err()
    );
}

#[tokio::test]
async fn an_explicit_teleport_drops_the_anchor_without_erasing_prior_uncommitted_distance() {
    let mut c = case();
    c.move_to(0, 0.);
    c.move_to(1000, 100.);
    c.listener.push_teleport(
        1500,
        nfs_world::teleport::Command {
            endpoint: nfs_world::participants::Endpoint {
                scene: 1,
                selector: 1,
                serial: nfs_protocol::world::rpc::Serial::new(0).unwrap(),
            },
            participant: c.participant,
            vehicle: c.car,
            position: [20000., 0., 0.],
            basis: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            speed: 0.,
        },
    );
    c.move_to(1500, 20000.);
    c.listener.pending_teleports.clear();
    c.move_to(2000, 20000.);
    c.move_to(3000, 20100.);
    assert_eq!(c.listener.distance.cumulative, 200);
    c.commit().await;
    c.tick(3000);
    c.commit().await;
    assert_eq!(c.metres(), 200);
    assert_eq!(c.listener.distance.failures, 0);
}

/// Unrelated lifecycle output: a deletion of an object these calls never name.
fn noise() -> Section {
    Section {
        float_bits: None,
        flag: false,
        deleted: vec![9],
        setup: None,
        records: vec![],
    }
}

impl Case {
    /// One flush pass under unrelated inflow: the session takes the oldest
    /// lane item, the pass ends and more unrelated output arrives.
    fn inflow_pass(&mut self) {
        self.listener.outbound.pop_lane();
        self.listener.outbound.seal();
        self.listener.outbound.push_section(noise());
    }
}

/// Publications follow this lane's own last calls, not unrelated sections
/// that keep the queue non-empty (E1282's whole-queue class).
#[tokio::test]
async fn publication_follows_its_own_output_not_unrelated_inflow() {
    let mut c = case();
    c.move_to(0, 0.);
    c.move_to(1000, 1000.);
    c.commit().await;
    c.listener.outbound.seal();
    c.listener
        .outbound
        .resize_sections(MAX_PENDING - 1, noise());
    c.inflow_pass();
    c.tick(1000);
    let first: Vec<_> = c.listener.outbound.rpcs.iter().copied().collect();
    assert_eq!(first.len(), 2, "published under inflow");
    // Its own publication still waits: the next one waits for it. (A story
    // commit itself still waits for an empty section and entry queue,
    // `take_story`, so the noise leaves for the commit.)
    c.listener.outbound.sections.clear();
    c.move_to(2000, 2000.);
    c.commit().await;
    c.listener.outbound.seal();
    c.listener
        .outbound
        .resize_sections(MAX_PENDING - 1, noise());
    c.inflow_pass();
    c.tick(2000);
    assert_eq!(c.listener.outbound.rpcs.len(), 2);
    assert_eq!(c.publications(), [(1, 1), (2, 0)]);
    c.inflow_pass();
    c.tick(2000);
    assert_eq!(c.publications(), [(1, 2), (2, 1)]);
    assert_eq!(c.listener.outbound.sections.len(), MAX_PENDING - 1);
    c.inflow_pass();
    c.tick(2000);
    assert!(c.publications().is_empty(), "nothing changed");
}

/// A lifetime's first publication follows the output queued when it began
/// (its logic's creation, here an entry of the same pass); output queued
/// after it never holds the publication.
#[tokio::test]
async fn a_new_lifetime_follows_the_output_queued_when_it_began() {
    let mut c = case();
    c.move_to(0, 0.);
    c.move_to(1000, 1000.);
    c.commit().await;
    c.listener.outbound.seal();
    // The logic is replaced; the new one's creation is queued in this pass.
    let old = c
        .listener
        .logic_ghosts
        .get_mut(&c.participant)
        .unwrap()
        .remove(&8)
        .unwrap();
    c.listener.players.remove_entities(&[old]).unwrap();
    let logic = c.listener.logic.clone().unwrap();
    logic
        .produce(
            Which::Arrived,
            &mut c.listener.players,
            c.participant,
            c.listener.logic_ghosts.get_mut(&c.participant).unwrap(),
        )
        .unwrap();
    c.listener.outbound.push_entry((noise(), Vec::new()));
    c.move_to(2000, 1000.);
    c.move_to(3000, 1000.);
    assert!(c.publications().is_empty(), "the creation waits");
    c.listener.outbound.seal();
    c.listener.outbound.push_entry((noise(), Vec::new()));
    c.listener.outbound.push_section(noise());
    c.tick(3000);
    assert!(c.publications().is_empty(), "the creation still waits");
    c.listener.outbound.entries.pop_front();
    c.tick(3000);
    assert_eq!(c.publications(), [(1, 1), (2, 0)]);
    assert_eq!(
        c.listener.outbound.len(),
        (1, 1, 0),
        "later output still waits"
    );
}

/// Each listener keeps its own barriers: one player's queued output never
/// holds another's publication. The held listener's queue is asserted on its
/// own: its next publication waits for its own previous calls (its barrier),
/// not for the unrelated inflow of its own pushed after that barrier.
#[tokio::test]
async fn one_players_backlog_does_not_hold_anothers_publication() {
    let mut held = case();
    let mut free = case();
    for c in [&mut held, &mut free] {
        c.move_to(0, 0.);
        c.move_to(1000, 1000.);
        c.commit().await;
    }
    // The held player's first publication stays queued: its barrier.
    held.tick(1000);
    assert_eq!(held.listener.outbound.len(), (0, 0, 2));
    held.listener.outbound.seal();
    held.move_to(2000, 2000.);
    held.commit().await;
    // Unrelated inflow of its own, queued after the barrier.
    held.listener.outbound.push_entry((noise(), Vec::new()));
    held.listener.outbound.push_section(noise());
    held.tick(2000);
    assert_eq!(
        held.listener.outbound.len(),
        (1, 1, 2),
        "the next publication waits for the barrier alone"
    );
    // The other player publishes at once; nothing of the held queue is in
    // its own.
    free.tick(1000);
    assert_eq!(free.publications(), [(1, 1), (2, 0)]);
    assert_eq!(free.listener.outbound.len(), (0, 0, 0));
    // The barrier leaves; the held publication follows while the held
    // player's unrelated inflow is still queued.
    assert_eq!(held.publications(), [(1, 1), (2, 0)]);
    held.tick(2000);
    assert_eq!(held.publications(), [(1, 2), (2, 1)]);
    assert_eq!(
        held.listener.outbound.len(),
        (1, 1, 0),
        "its unrelated inflow still waits"
    );
    free.tick(1000);
    assert!(free.publications().is_empty(), "nothing changed");
}

/// The garage car's resting pose the world car is created at, and the
/// driver's first two reports, from the 2026-11-30 matrix case amy-won
/// (server 6616f734, `server.log` "driving distance" lines at 68.4, 539.4 and
/// 540.4 s). Anchoring at the creation pose added the straight line to the
/// first report: 624.4 m, published as 624 before any driving.
const GARAGE_ROOT: [f32; 3] = [958.476_56, -54.796_875, -518.031_25];
const FIRST_REPORT: [f32; 3] = [611.632_8, 112.703_125, -1_009.429_7];
const SECOND_REPORT: [f32; 3] = [589.734_4, 112.812_5, -1_024.351_6];

/// Failing case (E1293): the lane anchored at the host's creation pose and
/// counted 624 m when the client's first report arrived. Corrected: no
/// sample, commit or publication until the client reports the car; the
/// first report is the anchor, so the second adds only the 26.5 m driven.
#[tokio::test]
async fn the_creation_pose_is_no_anchor_before_the_clients_first_report() {
    let mut c = case();
    c.place(GARAGE_ROOT);
    // (tick, queued jobs, queued calls) before the first report.
    let mut early = Vec::new();
    for world_ms in [68_400, 69_400, 70_400, 300_400, 538_400] {
        c.tick(world_ms);
        early.push((
            world_ms,
            c.listener.story_pending.len(),
            c.listener.outbound.rpcs.len(),
        ));
    }
    let sampled = c.listener.distance.lifetimes[&c.participant].sampled;
    c.report(539_400, FIRST_REPORT);
    assert_eq!(c.listener.distance.cumulative, 0, "was 624 from the root");
    c.report(540_400, SECOND_REPORT);
    assert_eq!(c.listener.distance.cumulative, 26, "was 650");
    assert!(!sampled, "the creation pose was sampled");
    assert!(
        early
            .iter()
            .all(|&(_, jobs, calls)| jobs == 0 && calls == 0),
        "nothing to commit or publish before the first report: {early:?}"
    );
    c.commit().await;
    c.tick(540_400);
    assert_eq!(c.metres(), 26);
    assert_eq!(c.publications(), [(1, 0), (2, 0)]);
    assert_eq!(c.listener.distance.failures, 0);
}

/// Related case, same class: a car reported once keeps its anchor across a
/// new logic lifetime, but a replacement car is a new lifetime that starts
/// unreported. Its creation pose is never an anchor, wherever the host put
/// it; the anchor is its own first report.
#[tokio::test]
async fn a_replacement_car_waits_for_its_own_first_report() {
    let mut c = case();
    c.move_to(0, 0.);
    c.move_to(1000, 300.);
    assert_eq!(c.listener.distance.cumulative, 300);
    let old = c.car;
    c.replace_car(GARAGE_ROOT);
    assert!(!c.listener.players.has_reported_pose(c.car));
    for world_ms in [2000, 3000, 4000] {
        c.tick(world_ms);
        assert_eq!(c.listener.distance.cumulative, 300);
    }
    assert_eq!(
        c.listener.distance.lifetimes[&c.participant].car,
        Some(c.car)
    );
    assert_ne!(c.car, old);
    c.report(5000, FIRST_REPORT);
    assert_eq!(c.listener.distance.cumulative, 300, "no line from the root");
    c.report(6000, SECOND_REPORT);
    assert_eq!(c.listener.distance.cumulative, 326);
    // A new logic lifetime for the already reported car anchors at once: on
    // the first tick that sees the new logic, at the car's newest report
    // (6000 ms), without waiting for a report made after the logic's
    // creation. Waiting would anchor at the 8000 ms report instead and lose
    // the 100 m driven from the 6000 ms pose.
    let previous = c
        .listener
        .logic_ghosts
        .get_mut(&c.participant)
        .unwrap()
        .remove(&8)
        .unwrap();
    c.listener.players.remove_entities(&[previous]).unwrap();
    c.tick(6500);
    let logic = c.listener.logic.clone().unwrap();
    logic
        .produce(
            Which::Arrived,
            &mut c.listener.players,
            c.participant,
            c.listener.logic_ghosts.get_mut(&c.participant).unwrap(),
        )
        .unwrap();
    let ghost = c.listener.logic_ghosts[&c.participant][&8];
    assert_ne!(ghost, previous);
    // A tick with no report after the logic's creation.
    c.tick(7000);
    let life = &c.listener.distance.lifetimes[&c.participant];
    assert_eq!((life.ghost, life.car), (ghost, Some(c.car)));
    assert_eq!(c.listener.distance.cumulative, 326);
    // The first report after the logic's creation, 100 m from the 6000 ms
    // pose (same f32 binade, so the step is exactly 100 m).
    c.report(8000, [589.734_4, 112.812_5, -1_124.351_6]);
    assert_eq!(
        c.listener.distance.cumulative, 426,
        "anchored at the newest report when the logic began"
    );
    c.report(9000, [589.734_4, 112.812_5, -1_224.351_6]);
    assert_eq!(c.listener.distance.cumulative, 526);
    assert_eq!(c.listener.distance.failures, 0);
}

// Executes: VEH-DIST-001
// Spec: VEH-DIST-001
#[test]
fn executes_veh_dist_001() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/vehicle/driving-distance.feature"
        )),
        "VEH-DIST-001",
        case,
        |c, keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "the server has created the owned car away from its first driven position",
                ) => {
                    c.place([0., 0., 0.]);
                    c.tick(0);
                    c.tick(1000);
                    assert_eq!(c.metres(), 0);
                    assert!(c.listener.take_story().is_none());
                }
                ("When", "that car sends its first position report") => {
                    c.report(2000, [400., 0., 0.]);
                }
                (
                    "Then",
                    "the distance between where the car appeared and its first reported position adds nothing to the odometer",
                ) => {
                    assert_eq!((c.metres(), c.listener.distance.cumulative), (0, 0));
                    assert!(c.listener.take_story().is_none());
                }
                (
                    "When",
                    "that car drives between reported positions and the server saves the distance",
                ) => {
                    c.report(3000, [2010., 0., 0.]);
                    assert_eq!(c.metres(), 0);
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .unwrap()
                        .block_on(c.commit());
                    c.tick(3000);
                }
                (
                    "Then",
                    "the server adds the driven metres to the account and reports the total to the game in both whole kilometres and whole miles",
                ) => {
                    assert_eq!(c.metres(), 1610);
                    assert_eq!(c.publications(), [(1, 1), (2, 1)]);
                }
                _ => return false,
            }
            true
        },
    );
}
