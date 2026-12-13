// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::activities::{Record, Sample};
use nfs_content::events::{
    activities::{Activity, Counter, DriftCornerRules, Ending, Gate, SpeedRunRules},
    intro::ModeNotification,
};
use nfs_storage::{InventoryRepository, Timestamp};
use nfs_world::{game_mode::Arguments, participants::HostRpc};
use std::sync::Arc;

const SCENE: u32 = 909;
/// Serializers on the test scene.
const START: usize = 30;
const COLLECTED: usize = 31;
const CHECKPOINTS: [usize; 2] = [33, 34];
/// The speed run's notification area (approach to the start box).
const AREA: usize = 35;
const COUNTER: usize = 40;
const GATE_FLAG: usize = 50;
const OTHER_FLAG: usize = 51;
const CORNER: usize = 60;
const GATE: usize = 63;
const CAR: u16 = 4000;
/// The activity details' categories; the gate notification is authored on
/// category 11, the other notification on a category the activity lacks.
const BLOCKING: u32 = 11;

fn site(serializer: usize) -> Site {
    Site {
        scene_key: SCENE,
        serializer,
    }
}
fn run_key() -> u32 {
    nfs_content::collectibles::key("SpeedRun_901")
}
fn wall() -> u32 {
    nfs_content::events::record_id("gameplay/gamemodes/speedrun_901")
}

/// One speed run (two checkpoints, 40 s target) and one drift corner on the
/// test scene, with their family counters (constructed).
fn content() -> crate::activities::Content {
    let ending = Ending {
        disqualified_seconds: 2.,
        crash_pause_seconds: 4.,
    };
    crate::activities::Content::new(nfs_content::events::activities::Content {
        activities: vec![
            Activity {
                family: Family::SpeedRun,
                id: "SpeedRun_901".into(),
                key: run_key(),
                volume: site(START),
                collected: site(COLLECTED),
                launcher: site(32),
                event: "gameplay/gamemodes/speedrun_901".into(),
                categories: BTreeSet::from([BLOCKING, 12]),
                start: Some([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0., 0., 0.]]),
                facing_degrees: Some(45.),
                target_seconds: Some(40.),
                checkpoints: CHECKPOINTS.map(site).to_vec(),
                checkpoint_points: vec![[0., 0., 100.], [0., 0., 200.]],
                gates: vec![],
                target_score: None,
                event_rep: 500,
                // Facing +z, like the start.
                notification: Some(Gate {
                    volume: site(AREA),
                    direction: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0., 0., -50.]],
                    facing_degrees: 45.,
                }),
            },
            Activity {
                family: Family::DriftCorner,
                id: "DriftCorner_901".into(),
                key: nfs_content::collectibles::key("DriftCorner_901"),
                volume: site(CORNER),
                collected: site(61),
                launcher: site(62),
                event: "gameplay/gamemodes/driftcorner_901".into(),
                categories: BTreeSet::from([BLOCKING]),
                start: None,
                facing_degrees: None,
                target_seconds: None,
                checkpoints: vec![],
                checkpoint_points: vec![],
                gates: vec![Gate {
                    volume: site(GATE),
                    direction: [[0., 0., -1.], [0., 1., 0.], [1., 0., 0.], [0., 0., 0.]],
                    facing_degrees: 45.,
                }],
                target_score: Some(3000),
                event_rep: 500,
                notification: None,
            },
        ],
        counters: vec![Counter {
            family: Family::SpeedRun,
            endpoint: site(COUNTER),
        }],
        speed_run: Some(SpeedRunRules {
            stopped_speed_squared: 0.001,
            check_seconds: 0.01,
            countdown_seconds: 4.,
            minimum_speed: 27.,
            reach_seconds: 10.,
            below_seconds: 6.,
            outro_seconds: 5.,
            ending,
        }),
        drift_corner: Some(DriftCornerRules {
            armed_seconds: 10.,
            launch_seconds: 0.01,
            stopped_speed_squared: 0.0001,
            outro_seconds: 5.,
            ending,
        }),
    })
    .unwrap()
}

/// The schema's `ActivitiesTable` column (`Collected`, int, default 0).
fn tables() -> crate::persistent::Catalog {
    let mut definition = crate::progression::tests::table_definition();
    for table in definition["tables"].as_array_mut().unwrap() {
        if table["name"] == nfs_services::activities::TABLE {
            table["columns"] = serde_json::json!([{"name":"Collected","key":crate::persistent::key("Collected"),"value_type":"int","default":"0"}]);
        }
    }
    crate::persistent::Catalog::from_json(&definition).unwrap()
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

struct Harness {
    listener: PlayerListener,
    participant: u16,
}
impl Harness {
    fn new(snapshot: &nfs_storage::Snapshot) -> Self {
        Self::with(snapshot, content())
    }
    fn with(snapshot: &nfs_storage::Snapshot, activities: crate::activities::Content) -> Self {
        let (mut listener, participant, _) = super::super::prologue::tests::setup();
        let mut prologue = (*listener.prologue.clone().unwrap()).clone();
        prologue.mode_notifications = vec![
            (
                SCENE,
                ModeNotification {
                    serializer: GATE_FLAG,
                    categories: BTreeSet::from([BLOCKING, 77]),
                    all: false,
                },
            ),
            (
                SCENE,
                ModeNotification {
                    serializer: OTHER_FLAG,
                    categories: BTreeSet::from([99]),
                    all: false,
                },
            ),
        ];
        listener.prologue = Some(Arc::new(prologue));
        listener.population = None;
        listener.inventory = None;
        listener.world_cars.insert(CAR, (participant, true));
        // Reputation thresholds for the outro's event-REP credit.
        listener.logic = Some(Arc::new(
            crate::garage_logic::GarageLogic::from_json_with_reputation(
                &crate::garage_logic::tests::presentation_json(),
                Some(nfs_services::reputation::Thresholds::new(vec![0, 5000]).unwrap()),
            )
            .unwrap(),
        ));
        let progression = Arc::new(
            crate::progression::Content::from_json(&crate::progression::tests::combined())
                .unwrap()
                .with_activities(activities),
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
        listener.activity_runs.overrides = Some(Overrides {
            samples: BTreeMap::from([(participant, still())]),
            drift: BTreeMap::new(),
            free_roam: BTreeSet::from([participant]),
            members: BTreeSet::from([
                (participant, site(START)),
                (participant, site(AREA)),
                (participant, site(CORNER)),
                (participant, site(GATE)),
            ]),
        });
        Self {
            listener,
            participant,
        }
    }
    fn sample(&mut self, sample: Sample) {
        let participant = self.participant;
        self.listener
            .activity_runs
            .overrides
            .as_mut()
            .unwrap()
            .samples
            .insert(participant, sample);
    }
    fn inside(&mut self, serializer: usize, inside: bool) {
        self.listener
            .activity_inside
            .insert((self.participant, site(serializer)), inside);
    }
    fn seconds(&self) -> f64 {
        self.listener.event_seconds(self.listener.world_ms).unwrap()
    }
    /// Advance the world clock by `ms` in 100 ms steps; the calls queued.
    fn advance(&mut self, ms: u64) -> Vec<HostRpc> {
        let until = self.listener.world_ms + ms;
        while self.listener.world_ms < until {
            self.listener.world_ms += 100;
            let now = self.listener.world_ms;
            self.listener.advance_activities(now).unwrap();
        }
        self.listener.outbound.rpcs.drain(..).collect()
    }
    fn checkpoint(&mut self, index: usize) {
        let seconds = self.seconds();
        self.listener
            .activity_runs
            .queue_checkpoint(CAR, site(CHECKPOINTS[index]), seconds);
    }
    /// (serializer, method or value) of each call on the test scene.
    fn calls(&self, calls: &[HostRpc]) -> Vec<(usize, u32)> {
        let world = self.listener.players.objects();
        let scene = world.scene(SCENE).unwrap();
        let Some(replication::Initial::SubLevel { fields, .. }) =
            world.get(scene).map(|o| &o.initial)
        else {
            panic!("scene")
        };
        let serializer = |selector: u16| {
            fields
                .iter()
                .position(|f| f.rpc().is_some_and(|r| r.selector == selector))
                .unwrap()
        };
        calls
            .iter()
            .map(|call| match call {
                HostRpc::ModeNotification(n) => {
                    (serializer(n.endpoint.selector), u32::from(n.enabled))
                }
                HostRpc::GameMode(c) => match c.arguments {
                    Arguments::Word(v) => (serializer(c.selector), v),
                    Arguments::None => (serializer(c.selector), c.method),
                    _ => panic!("call shape"),
                },
                _ => panic!("call kind"),
            })
            .collect()
    }
    /// Stop in the start box facing the course, launch, drive both
    /// checkpoints `leg` ms apart at 30 m/s; the calls of each phase.
    fn speed_run(&mut self, leg: u64) -> [Vec<(usize, u32)>; 3] {
        self.sample(still());
        self.inside(START, true);
        // The launch logic first, the launch on its next check.
        let launch = self.advance(200);
        let launch = self.calls(&launch);
        self.sample(Sample {
            forward: [0., 0., 1.],
            velocity: [0., 0., 30.],
            crashed: false,
        });
        let start = self.advance(4_100);
        let start = self.calls(&start);
        self.inside(START, false);
        let mut finish = vec![];
        for index in 0..2 {
            finish.extend(self.advance(leg));
            self.checkpoint(index);
        }
        // The finish leaves the main state 0.5 s after the last crossing.
        finish.extend(self.advance(600));
        let finish = self.calls(&finish);
        [launch, start, finish]
    }
}

fn still() -> Sample {
    Sample {
        forward: [0., 0., 1.],
        velocity: [0.; 3],
        crashed: false,
    }
}

/// A speed run's result is written once, survives a restart of a SQLite
/// save, is announced on commit and restored on load; the run sets the
/// gate notification its categories satisfy while it runs and the route's
/// checkpoints while its main state runs; a slower repeat records nothing
/// and a faster one only improves the wall.
#[tokio::test]
async fn a_speed_run_result_is_durable_once_and_restored_after_a_restart() {
    // Also run by executes_act_spd_001 in the same process: each call needs
    // its own save.
    let root = crate::progression::tests::fresh_directory("afterhours-activities");
    let (repository, account, empty) = crate::progression::tests::local_sqlite(&root);
    let repository = Arc::new(repository);
    let profile = service(repository.clone(), account);
    let mut h = Harness::new(&empty);
    // Fresh account: the family counter, value 0, and nothing collected.
    let load = h.advance(100);
    assert_eq!(h.calls(&load), [(COUNTER, 0)]);
    let [launch, start, finish] = h.speed_run(8_000);
    // The passing result's outro credits its event REP to Total at once,
    // as an owned event's completion credit is keyed.
    let award = h.listener.take_award().unwrap();
    assert_eq!(award.participant, h.participant);
    assert_eq!(
        award.credit,
        nfs_services::reputation::Scores {
            total: 500,
            build: 0,
            crew: 0,
            outlaw: 0,
            speed: 0,
            style: 0,
        }
    );
    assert_eq!(
        award.batch_id,
        h.listener.scoring_state.batch_base | (1 << 19) | 1
    );
    assert!(award.event.is_none() && award.story.is_none());
    // One ScoreAward on the Total keeper, no category rows (E1285: `s58`
    // amount 500 alone at 7 of 7 passes).
    assert_eq!(
        award.grants,
        [crate::net::players::scoring::Grant::rep(500)]
    );
    assert!(h.listener.take_award().is_none());
    // Launch sets the gate notification of its categories only.
    assert_eq!(launch, [(GATE_FLAG, 1)]);
    // The countdown's end enables the route; the finish disables it.
    assert_eq!(start, [(CHECKPOINTS[0], 0), (CHECKPOINTS[1], 0)]);
    assert_eq!(finish, [(CHECKPOINTS[0], 1), (CHECKPOINTS[1], 1)]);
    assert_eq!(
        h.listener.activity_runs.running(h.participant),
        Some(run_key())
    );
    // The outro ends after 5 s: the result goes to the worker once and the
    // gate notification clears.
    let outro = h.advance(5_100);
    assert_eq!(h.calls(&outro), [(GATE_FLAG, 0)]);
    assert_eq!(h.listener.story_pending.len(), 1);
    let request = h.listener.take_story().unwrap();
    let Action::Activity { key, record, .. } = &request.action else {
        panic!("activity request")
    };
    assert_eq!(*key, run_key());
    let Record::SpeedRun { time_ms } = *record else {
        panic!("speed-run record")
    };
    // Two 8 s legs plus the finish hold: the main state's lifetime.
    assert!((16_400..=17_000).contains(&time_ms), "{time_ms}");
    let committed = profile
        .story_for_test(&request, Timestamp(10))
        .await
        .unwrap();
    let saved = repository.snapshot(account).unwrap();
    assert_eq!(
        stored(&committed.loaded).unwrap(),
        BTreeSet::from([run_key()])
    );
    assert_eq!(saved.items, empty.items);
    h.listener.story_committed(&request, committed).unwrap();
    let announced = h.advance(100);
    assert_eq!(h.calls(&announced), [(COLLECTED, 1), (COUNTER, 1)]);
    assert!(h.listener.activity_runs.requested().is_empty());
    // A replayed request (a lost reply's retry) changes nothing.
    let repeated = profile
        .story_for_test(&request, Timestamp(11))
        .await
        .unwrap();
    assert_eq!(repository.snapshot(account).unwrap(), saved);
    h.listener.story_committed(&request, repeated).unwrap();
    assert!(h.advance(100).is_empty());
    // A slower repeat must beat the stored best: no result and no REP.
    h.speed_run(10_000);
    h.advance(5_100);
    assert!(h.listener.story_pending.is_empty());
    assert!(h.listener.take_award().is_none());
    // A faster one improves the wall, the activity row stays; its REP
    // takes the next completion ordinal.
    h.speed_run(6_000);
    assert_eq!(
        h.listener.take_award().unwrap().batch_id,
        h.listener.scoring_state.batch_base | (1 << 19) | 2
    );
    h.advance(5_100);
    let request = h.listener.take_story().unwrap();
    let faster = profile
        .story_for_test(&request, Timestamp(12))
        .await
        .unwrap();
    h.listener.story_committed(&request, faster).unwrap();
    let improved = repository.snapshot(account).unwrap();
    let activities = crate::persistent::key(nfs_services::activities::TABLE);
    assert_eq!(improved.tables[&activities], saved.tables[&activities]);
    let best = |snapshot: &nfs_storage::Snapshot| {
        nfs_services::activities::speed_run_best(
            snapshot.tables.get(&crate::persistent::key(
                nfs_services::activities::SPRINT_WALLS,
            )),
            wall(),
        )
        .unwrap()
        .unwrap()
    };
    assert!(best(&improved) < best(&saved));
    // Restart: a new repository on the same directory and a new session.
    drop(profile);
    drop(repository);
    let reopened = Arc::new(nfs_storage::SqliteRepository::open_owned_directory(&root).unwrap());
    let restored = reopened.snapshot(account).unwrap();
    assert_eq!(restored.tables, improved.tables);
    let mut restarted = Harness::new(&restored);
    let load = restarted.advance(100);
    assert_eq!(restarted.calls(&load), [(COLLECTED, 1), (COUNTER, 1)]);
    drop(reopened);
    let _ = std::fs::remove_dir_all(root);
}

/// A failed commit releases the activity; a forged key or a record of the
/// other family is refused by the worker; another account is unaffected.
#[tokio::test]
async fn a_failed_commit_is_released_and_forged_requests_are_refused() {
    let (repository, account, empty) = crate::progression::tests::local();
    let repository = Arc::new(repository);
    let mut h = Harness::new(&empty);
    h.advance(100);
    h.speed_run(8_000);
    h.advance(5_100);
    let request = h.listener.take_story().unwrap();
    assert_eq!(h.listener.activity_runs.requested().len(), 1);
    h.listener.story_failed(&request);
    assert!(h.listener.activity_runs.requested().is_empty());
    let mut forged = request.clone();
    forged.action = Action::Activity {
        key: 12345,
        run: 1,
        record: Record::SpeedRun { time_ms: 1 },
        vehicle: String::new(),
    };
    assert!(
        service(repository.clone(), account)
            .story_for_test(&forged, Timestamp(3))
            .await
            .is_err()
    );
    let mut crossed = request.clone();
    crossed.action = Action::Activity {
        key: run_key(),
        run: 1,
        record: Record::DriftCorner { score: 5000 },
        vehicle: String::new(),
    };
    assert!(
        service(repository.clone(), account)
            .story_for_test(&crossed, Timestamp(3))
            .await
            .is_err()
    );
    assert_eq!(repository.snapshot(account).unwrap().tables, empty.tables);
}

#[test]
fn executes_pur_choice_004() {
    crate::feature_steps::example(
        include_str!("../../../../../../specs/police/voluntary-travel-and-restart.feature"),
        "PUR-CHOICE-004",
        &[
            "Given a driver is held by a pursuit in free roam",
            "When the driver enters a speed run start area",
            "Then the speed run stays inactive and awards nothing",
            "Then the driver can start the speed run on re-entry after release",
        ],
        pursuit_blocks_activity_start_for_the_held_driver,
    );
}

// Spec: PUR-CHOICE-004
#[tokio::test]
async fn pursuit_blocks_activity_start_for_the_held_driver() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::new(&empty);
    h.advance(100);
    h.inside(START, true);
    super::super::pursuits::tests::hold_for_admission(&mut h.listener, h.participant);
    h.advance(1000);
    assert!(h.listener.activity_runs.running(h.participant).is_none());
    assert!(h.listener.scoring_state.pending_awards.is_empty());
    h.listener.pursuit = Default::default();
    h.inside(START, false);
    h.advance(100);
    h.inside(START, true);
    h.advance(4_300);
    assert!(h.listener.activity_runs.running(h.participant).is_some());
}

/// A blocked participant (in an event, the intro or outside free roam)
/// launches nothing, and a crossing on an unpublished membership is
/// ignored; a disqualified run ends without a request.
#[tokio::test]
async fn blocked_participants_and_disqualified_runs_record_nothing() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::new(&empty);
    h.advance(100);
    h.listener.event_suspended.insert(h.participant);
    h.inside(START, true);
    assert!(h.advance(1_000).is_empty());
    assert_eq!(h.listener.activity_runs.running(h.participant), None);
    h.listener.event_suspended.clear();
    // Not published: the report is late.
    h.listener
        .activity_runs
        .overrides
        .as_mut()
        .unwrap()
        .members
        .clear();
    assert!(h.advance(1_000).is_empty());
    h.listener
        .activity_runs
        .overrides
        .as_mut()
        .unwrap()
        .members
        .insert((h.participant, site(START)));
    // Launch, then never reach the minimum speed: disqualified.
    let launch = h.advance(200);
    assert_eq!(h.calls(&launch), [(GATE_FLAG, 1)]);
    let started = h.advance(4_100);
    assert_eq!(h.calls(&started).len(), 2);
    let disqualified = h.advance(10_100);
    assert_eq!(
        h.calls(&disqualified),
        [(CHECKPOINTS[0], 1), (CHECKPOINTS[1], 1)]
    );
    let ended = h.advance(2_100);
    assert_eq!(h.calls(&ended), [(GATE_FLAG, 0)]);
    assert!(h.listener.story_pending.is_empty());
}

fn corner_key() -> u32 {
    nfs_content::collectibles::key("DriftCorner_901")
}

/// A driver in an owned event who crosses a drift corner's gate facing it
/// joins no gate set, so reaching the corner right after the event starts
/// nothing; free roaming, the same approach starts it. Proposal
/// recorded-volume-reports-in-a-replay.md (OBSERVED official mro 2961.420 /
/// 2964.788: P's report of a d5_driftcorners gate inside its time trial got
/// no answer from the host).
// Spec: ACT-DRF-003
#[test]
fn a_gate_crossed_in_an_owned_event_arms_nothing() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::new(&empty);
    h.advance(100);
    h.listener.event_suspended.insert(h.participant);
    h.sample(Sample {
        forward: [1., 0., 0.],
        velocity: [20., 0., 0.],
        crashed: false,
    });
    h.inside(GATE, true);
    assert!(h.advance(300).is_empty());
    assert!(
        !h.listener
            .activity_runs
            .runs
            .in_gate(h.participant, corner_key(), 0)
    );
    h.inside(GATE, false);
    h.advance(1_000);
    // The event ends within the armed time; the corner stays unarmed.
    h.listener.event_suspended.clear();
    h.inside(CORNER, true);
    assert!(h.advance(2_000).is_empty());
    assert_eq!(h.listener.activity_runs.running(h.participant), None);
    h.inside(CORNER, false);
    h.advance(200);
    assert_eq!(h.arm_and_enter(), [(GATE_FLAG, 1)]);
    assert_eq!(
        h.listener.activity_runs.running(h.participant),
        Some(corner_key())
    );
}

impl Harness {
    fn drift(&mut self, chain: i32, banked: i32) {
        let participant = self.participant;
        self.listener
            .activity_runs
            .overrides
            .as_mut()
            .unwrap()
            .drift
            .insert(participant, crate::activities::Drift { chain, banked });
    }
    /// Enter the gate facing it, leave it, enter the corner: the launch.
    fn arm_and_enter(&mut self) -> Vec<(usize, u32)> {
        self.sample(Sample {
            forward: [1., 0., 0.],
            velocity: [20., 0., 0.],
            crashed: false,
        });
        self.inside(GATE, true);
        self.advance(300);
        self.inside(GATE, false);
        self.advance(1_000);
        self.inside(CORNER, true);
        let calls = self.advance(200);
        self.calls(&calls)
    }
}

/// The activity's notification gate withdraws, but its separate main-volume
/// subscription keeps receiving real exits. E1285's completed corner exits
/// that main volume while the gate subscriptions are still withdrawn.
#[test]
fn activity_projection_keeps_running_corner_occupancy_and_done_latch() {
    use nfs_content::events::discovery::{membership, volumes::Binding};
    let (_, _, empty) = crate::progression::tests::local();
    for finish_on_exit in [false, true] {
        let mut h = Harness::new(&empty);
        let participant = h.participant;
        let manager = nfs_content::scoring::events::Identity {
            asset: "constructed/player-manager".into(),
            index: 0,
            instances: vec![],
        };
        let program: membership::Program = serde_json::from_value(serde_json::json!({
        "ops": [{"Fact": {"Player": manager}}, {"Fact": {"GameMode": {"categories": [BLOCKING], "all": false}}}, {"Combine": ["Difference", 0, 1]}],
        "ranges": [], "empty_sets": []
    })).unwrap();
        let volumes = crate::prologue::volumes::WorldVolumes {
            activities: BTreeSet::from([site(START), site(CORNER)]),
            spots: BTreeSet::from([site(GATE)]),
            spot_memberships: vec![Binding {
                endpoint: site(GATE),
                program,
            }],
            spot_player_manager: Some(manager),
            driving_order: vec![site(GATE), site(START), site(CORNER)],
            ..Default::default()
        };
        Arc::make_mut(h.listener.prologue.as_mut().unwrap()).volumes = volumes.clone();
        h.listener.world_volumes =
            super::super::prologue::volumes::State::normal_for_test(participant);
        let now = h.listener.world_ms;
        h.listener.advance_world_volumes(now).unwrap();
        h.listener.outbound.rpcs.clear();
        assert!(h.listener.world_volumes.member(participant, site(GATE)));
        h.advance(100);
        assert_eq!(h.arm_and_enter(), [(GATE_FLAG, 1)]);

        let now = h.listener.world_ms;
        h.listener.advance_world_volumes(now).unwrap();
        assert!(!h.listener.world_volumes.member(participant, site(GATE)));
        assert!(h.listener.world_volumes.member(participant, site(CORNER)));
        assert_eq!(
            h.listener.activity_inside.get(&(participant, site(CORNER))),
            Some(&true)
        );
        h.advance(100);
        assert_eq!(
            h.listener.activity_runs.running(participant),
            Some(corner_key())
        );
        let content = content();
        assert!(matches!(
            h.listener.activity_runs.runs.view(&content, participant),
            Some(crate::activities::View::Main { key, .. }) if key == corner_key()
        ));

        let report_exit = |h: &mut Harness| {
            let (scene, selector) = h
                .listener
                .players
                .objects()
                .scene_endpoint(SCENE, CORNER)
                .unwrap();
            let mut payload = nfs_world::bits::BitWriter::new();
            payload
                .put(selector.into(), 9)
                .put(3, 32)
                .put(h.seconds().to_bits(), 64)
                .put(0, 32)
                .put(0, 7);
            let mut body = nfs_world::bits::BitWriter::new();
            body.put(0, 32)
                .put(0, 32)
                .put(2, 8)
                .put(scene.into(), 13)
                .put(participant.into(), 13)
                .put(payload.bytes().len() as u64, 9)
                .put_span(payload.span());
            let mut inside = h.listener.activity_inside.clone();
            assert!(
                h.listener
                    .activity_crossing(
                        &h.listener.players,
                        &mut BTreeMap::new(),
                        &mut inside,
                        body.span()
                    )
                    .unwrap()
            );
            h.listener.activity_inside = inside;
            assert_eq!(
                h.listener.activity_inside.get(&(participant, site(CORNER))),
                Some(&false)
            );
        };
        if finish_on_exit {
            h.drift(3_400, 0);
            report_exit(&mut h);
        } else {
            h.drift(0, 3_400);
        }
        h.advance(100);
        assert!(matches!(
            h.listener.activity_runs.runs.view(&content, participant),
            Some(crate::activities::View::Outro { .. })
        ));
        h.advance(5_100);
        assert_eq!(h.listener.activity_runs.running(participant), None);
        let now = h.listener.world_ms;
        h.listener.advance_world_volumes(now).unwrap();
        assert!(
            h.listener.world_volumes.member(participant, site(GATE)),
            "notification eligibility restored"
        );
        assert_eq!(
            h.listener
                .activity_runs
                .runs
                .sets(&content, participant, corner_key(), h.seconds())
                .done,
            !finish_on_exit,
            "only a physical main-volume exit clears the latch"
        );
        h.advance(200);
        assert_eq!(h.listener.activity_runs.running(participant), None);
        report_exit(&mut h);
        h.advance(100);
        assert!(
            !h.listener
                .activity_runs
                .runs
                .sets(&content, participant, corner_key(), h.seconds())
                .done
        );
    }
}

/// A drift corner armed through its gate launches on corner entry, banks
/// its chain from the drift core, and records its result only at or above
/// the target; a score below it records nothing. The score values are
/// injected here: the core's cadence is not settled (families lane).
#[tokio::test]
async fn a_drift_corner_records_a_banked_score_at_or_above_its_target() {
    for banked in [3_000, 3_400] {
        let (repository, account, empty) = crate::progression::tests::local();
        let repository = Arc::new(repository);
        let profile = service(repository.clone(), account);
        let mut h = Harness::new(&empty);
        h.advance(100);
        assert_eq!(h.arm_and_enter(), [(GATE_FLAG, 1)]);
        assert_eq!(
            h.listener.activity_runs.running(h.participant),
            Some(corner_key())
        );
        // Drifting builds a chain; the first bank ends the main state.
        h.drift(1_800, 0);
        assert!(h.advance(1_000).is_empty());
        h.drift(0, banked);
        h.advance(100);
        assert_eq!(h.listener.take_award().unwrap().credit.total, 500);
        let outro = h.advance(5_100);
        assert_eq!(h.calls(&outro), [(GATE_FLAG, 0)]);
        let request = h.listener.take_story().unwrap();
        assert!(matches!(
            request.action,
            Action::Activity {
                key,
                record: Record::DriftCorner { score },
                ..
            } if key == corner_key() && score == banked
        ));
        let committed = profile
            .story_for_test(&request, Timestamp(5))
            .await
            .unwrap();
        assert_eq!(
            stored(&committed.loaded).unwrap(),
            BTreeSet::from([corner_key()])
        );
        h.listener.story_committed(&request, committed).unwrap();
        // The corner's collected notification (no drift-corner counter here).
        let announced = h.advance(100);
        assert_eq!(h.calls(&announced), [(61, 1)]);
    }
    // Below the target, leaving the corner while drifting: no result.
    let (_, _, empty) = crate::progression::tests::local();
    let mut short = Harness::new(&empty);
    short.advance(100);
    short.arm_and_enter();
    short.drift(900, 0);
    short.advance(500);
    short.inside(CORNER, false);
    short.advance(100);
    short.advance(5_100);
    assert!(short.listener.story_pending.is_empty());
    assert!(short.listener.take_award().is_none());
    assert_eq!(
        short.listener.activity_runs.running(short.participant),
        None
    );
}

const VISTA_PROMPT: usize = 70;
const DONOR_PROMPT: usize = 72;

fn spots() -> crate::collectibles::Content {
    use nfs_content::collectibles::{Family as Spot, Reward, Spot as Definition, key};
    let spot = |family, id: &str, base: usize, prompt: usize| Definition {
        family,
        id: id.into(),
        key: key(id),
        required: 1,
        volume: site(base),
        collected: site(base + 1),
        prompt: Some(site(prompt)),
        reward: (family == Spot::DonorCar).then_some(Reward {
            item: [7; 16],
            message: 0x22f6_5a11,
        }),
        offer: None,
        logics: Default::default(),
        launcher: None,
        mode: None,
    };
    crate::collectibles::Content::new(nfs_content::collectibles::Content {
        spots: vec![
            spot(Spot::Vista, "Vista_901", 80, VISTA_PROMPT),
            spot(Spot::DonorCar, "DonorCar_901", 84, DONOR_PROMPT),
        ],
        counters: vec![],
        donut: None,
        cinematic_seconds: Some(2.),
        message_seconds: None,
    })
    .unwrap()
}

/// The prompt call the client sends on a spot's `LocalParticipantEvent`
/// (method on `[scene, participant]`, the garage request's form).
fn prompt_call(
    h: &Harness,
    serializer: usize,
    participant: u16,
    method: u32,
) -> nfs_world::bits::BitWriter {
    let world = h.listener.players.objects();
    let scene = world.scene(SCENE).unwrap();
    let selector = world.scene_endpoint(SCENE, serializer).unwrap().1;
    let mut payload = nfs_world::bits::BitWriter::new();
    payload
        .put(selector.into(), 9)
        .put(method.into(), 32)
        .put(0, 7);
    let mut body = nfs_world::bits::BitWriter::new();
    body.put(0, 32)
        .put(0, 32)
        .put(2, 8)
        .put(scene.into(), 13)
        .put(participant.into(), 13)
        .put(payload.bytes().len() as u64, 9)
        .put_span(payload.span());
    body
}

/// A vista's accepted prompt completes the spot through `collect` when its
/// cinematic reports, 2 s after the accept; a donor car's at once. Other
/// methods, other participants and other serializers are not accepts. One
/// owner handles the accept (`collectibles`; this lane's original
/// `cinematic_prompt` path was folded into it).
#[tokio::test]
async fn cinematic_prompts_complete_their_spots_on_the_authored_schedule() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::new(&empty);
    let spot_content = spots();
    let progression = (**h.listener.progression.as_ref().unwrap())
        .clone()
        .with_collectibles(spot_content.clone())
        .with_activities(content());
    h.listener.progression = Some(Arc::new(progression));
    h.advance(100);
    let participant = h.participant;
    let vista = nfs_content::collectibles::key("Vista_901");
    let donor = nfs_content::collectibles::key("DonorCar_901");
    h.listener.collectibles.offer_for_test(participant, vista);
    h.listener.collectibles.offer_for_test(participant, donor);
    for (serializer, who, method) in [
        (VISTA_PROMPT, participant, 1),
        (VISTA_PROMPT, participant + 1, 0),
        (VISTA_PROMPT + 1, participant, 0),
    ] {
        let call = prompt_call(&h, serializer, who, method);
        assert!(!matches!(
            h.listener
                .collectible_prompt(&h.listener.players, call.span())
                .unwrap(),
            super::super::collectibles::Prompt::Accepted(..)
        ));
    }
    let call = prompt_call(&h, VISTA_PROMPT, participant, 0);
    assert_eq!(
        h.listener
            .collectible_prompt(&h.listener.players, call.span())
            .unwrap(),
        super::super::collectibles::Prompt::Accepted(participant, vista)
    );
    let none = BTreeSet::new();
    let mut now = h.listener.world_ms;
    h.listener.collectibles.accept(participant, vista);
    h.listener
        .advance_cinematics(&spot_content, &none, now)
        .unwrap();
    now += 1_900;
    h.listener
        .advance_cinematics(&spot_content, &none, now)
        .unwrap();
    assert!(h.listener.story_pending.is_empty());
    now += 200;
    h.listener
        .advance_cinematics(&spot_content, &none, now)
        .unwrap();
    let request = h.listener.take_story().unwrap();
    assert_eq!(request.action, Action::Collect { key: vista });
    // A repeated accept while the first is in flight queues nothing more.
    h.listener.collectibles.accept(participant, vista);
    h.listener
        .advance_cinematics(&spot_content, &none, now)
        .unwrap();
    now += 2_100;
    h.listener
        .advance_cinematics(&spot_content, &none, now)
        .unwrap();
    assert!(h.listener.story_pending.is_empty());
    // The donor car's result follows at once.
    let call = prompt_call(&h, DONOR_PROMPT, participant, 0);
    assert_eq!(
        h.listener
            .collectible_prompt(&h.listener.players, call.span())
            .unwrap(),
        super::super::collectibles::Prompt::Accepted(participant, donor)
    );
    h.listener.collectibles.accept(participant, donor);
    h.listener
        .advance_cinematics(&spot_content, &none, now)
        .unwrap();
    let request = h.listener.take_story().unwrap();
    assert_eq!(request.action, Action::Collect { key: donor });
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`): the drift corner's
/// core registered in the world's scoring walk (`scoring::Hosted`) builds
/// and banks a slide like the stand-alone scorer when it walks alone. Both
/// run the start's grid tick as one update (the hosted session primes it
/// whole and the world walk leaves it out of that tick), so both present
/// the same launch value; the walked chain may still hold one more loop
/// increment (107 or 108 points). A pass-0 value its walk resets in the
/// same tick is not a bank (priming only the queries made one: 107).
#[test]
fn installed_drift_core_runs_in_the_world_scoring_walk() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let content = crate::activities::Content::prepare(&mut index).unwrap();
    let score = content.drift_score().unwrap();
    let mut listener = PlayerListener::new(100);
    listener.scoring = Some(Arc::new(crate::scoring::tests::content()));
    let mut state = State::default();
    let mut alone = crate::activities::DriftScorer::default();
    let car = |velocity: [f32; 3], yaw: f32| {
        let mut vehicle = nfs_world::scoring::interpreter::Vehicle::from_motion(
            1,
            &nfs_world::replication::vehicle::chassis::Motion {
                identity: 0,
                revision: 0,
                position: [0., 0., 0.],
                quaternion: [0., 0., 0., 1.],
                velocity,
                angular_velocity: [0., yaw, 0.],
            },
        )
        .unwrap();
        vehicle.airborne = Some(false);
        vehicle.state_3c230e35 = Some(false);
        vehicle
    };
    let mut reference = crate::activities::Drift::default();
    let (mut peak, mut reference_peak) = (0, 0);
    // Four seconds of a 35 degree slide at 20 m/s, then two seconds straight,
    // one 1/30 s world tick per step.
    for step in 0..180u64 {
        let now_ms = 100_000 + (step * 1000).div_ceil(30);
        let now = now_ms as f64 / 1000.;
        let sliding = step < 120;
        let vehicle = car(
            if sliding {
                [11.5, 0., 16.4]
            } else {
                [0., 0., 20.]
            },
            if sliding { 1.2 } else { 0. },
        );
        state.world_ms = now_ms;
        let drift = listener
            .hosted_drift(&mut state, score, 7, Some(vehicle), now)
            .unwrap();
        listener.advance_scoring(now_ms).unwrap();
        reference = alone.step(score, 7, Some(vehicle), now).unwrap();
        if step == 0 {
            // Both present the core after the launch tick (the drift main
            // logic's creation value).
            assert_eq!(drift, reference, "launch tick");
        }
        peak = peak.max(drift.chain);
        reference_peak = reference_peak.max(reference.chain);
    }
    // Drain the last ticks' outputs.
    state.world_ms = 106_000;
    let hosted = listener
        .hosted_drift(&mut state, score, 7, None, 106.)
        .unwrap();
    eprintln!(
        "hosted: peak {peak} banked {}; alone: peak {reference_peak} banked {}",
        hosted.banked, reference.banked
    );
    assert!(peak > 0);
    assert_eq!(hosted.banked, peak, "one slide, one bank");
    assert_eq!(reference.banked, reference_peak);
    assert!(
        (0..=108).contains(&(peak - reference_peak)),
        "{peak} against {reference_peak}"
    );
    assert_eq!(listener.scoring_state.hosted.len(), 1);
}

/// The events scene's presence logics, constructed on the test scene
/// (bundle 11 as installed; local indices of this fixture).
fn presence(local_index: u16) -> nfs_content::participant_logic::Layout {
    use nfs_content::participant_logic::{Channel, Field, Layout, Owner};
    use nfs_world::replication::entity::{Kind, creation::Asset};
    Layout {
        asset: Asset {
            bundle: 11,
            type_id: 3404,
            local_index,
        },
        catalog: vec![(3404, 42)],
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
                    serializer: 80,
                }),
            },
        ],
    }
}
/// The fixture's in-game-mode and cooldown logics (type, local index).
const IN_MODE: (u16, u16) = (3404, 41);
const COOLDOWN: (u16, u16) = (3404, 40);
/// The speed run's area notification logic (type, local index).
const AREA_LOGIC: (u16, u16) = (3404, 11);

/// A notification area's logic (`activitynotificationplb`: root, the
/// area's channel, its SyncedBool object 2), spawned for the members of the
/// area volume at `serializer` (constructed; the drift gate's local index 2
/// as installed, the speed run's area another index of its bundle).
fn area_notification(
    serializer: usize,
    local_index: u16,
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
                local_index,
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
                        content_key: SCENE,
                        serializer: 80,
                    }),
                ),
                field(Kind::BoolProperty, "SyncedBoolEntityData", 2, None),
            ],
        },
        owner: nfs_content::events::activities::LogicOwner::Scene,
        sets: vec![(
            "VolumeParticipantSetFilterEntityData".into(),
            Some((SCENE, serializer)),
        )],
        screenshot: vec![],
    }
}

/// The constructed activities with their replicated compositions on the
/// test scene (`activities::replication::tests` shapes), the drift gate's
/// notification logic and the presence logics.
fn replicated() -> crate::activities::Content {
    use crate::activities::replication::{
        Modes,
        tests::{Place, drift_corner_mode, speed_run_mode},
    };
    let place = |launcher| Place {
        scene: SCENE,
        launcher,
        manager_scene: SCENE,
        managers: [70, 71, 72],
        route: CHECKPOINTS,
        channel: 80,
    };
    let mut corner = drift_corner_mode(corner_key(), place(62));
    corner.logics.push(area_notification(GATE, 2));
    let mut run = speed_run_mode(run_key(), place(32));
    run.logics.push(area_notification(AREA, AREA_LOGIC.1));
    for layout in std::iter::once(&mut corner.game_mode.layout)
        .chain(corner.logics.iter_mut().map(|l| &mut l.layout))
    {
        layout.asset.bundle = 8;
    }
    content()
        .with_modes(Modes::new(vec![run, corner]).unwrap())
        .with_presence(crate::collectibles::Presence::InMode, presence(41))
        .unwrap()
        .with_presence(crate::collectibles::Presence::Cooldown, presence(40))
        .unwrap()
}

/// A client RPC: references, selector, method and argument bits.
fn client_call(
    refs: &[u16],
    selector: u16,
    method: u32,
    args: &[(u64, usize)],
) -> nfs_world::bits::BitWriter {
    let mut payload = nfs_world::bits::BitWriter::new();
    payload.put(selector.into(), 9).put(method.into(), 32);
    for &(value, bits) in args {
        payload.put(value, bits);
    }
    let mut body = nfs_world::bits::BitWriter::new();
    body.put(0, 32).put(0, 32).put(refs.len() as u64, 8);
    for &r in refs {
        body.put(r.into(), 13);
    }
    body.put(payload.bytes().len() as u64, 9)
        .put_span(payload.span());
    body
}

/// What one replicated entry delivers, in order.
#[derive(Clone, Debug, PartialEq)]
enum Out {
    /// A creation: its ghost and registry (type, local index).
    Created(u16, (u16, u16)),
    Updated(u16),
    Deleted(Vec<u16>),
    /// (target, selector, method, reference)
    Call(u16, u16, u32, Option<u16>),
    Progress(u32, u32),
    Fire(u16, u32, u32),
    Begin(u16),
    Other,
}
fn out(call: &HostRpc) -> Out {
    match call {
        HostRpc::GameMode(c) => match c.arguments {
            Arguments::Progress { passed, next, .. } => Out::Progress(passed, next),
            _ => Out::Call(c.target, c.selector, c.method, c.reference),
        },
        HostRpc::Event(f) => Out::Fire(f.target.ghost, f.target.entity, f.event()),
        HostRpc::Query(q) => Out::Begin(q.entity),
        _ => Out::Other,
    }
}
impl Harness {
    /// The queued entries, drained, in order; each entry's calls after its
    /// section's records and deletions.
    fn entries(&mut self) -> Vec<Out> {
        let mut out = vec![];
        for (section, calls) in self.listener.outbound.entries.drain(..) {
            for record in &section.records {
                match &record.initial {
                    Some(replication::Initial::Entity { prefix, .. }) => out.push(Out::Created(
                        record.id,
                        (prefix.asset.type_id, prefix.asset.local_index),
                    )),
                    _ => out.push(Out::Updated(record.id)),
                }
            }
            if !section.deleted.is_empty() {
                out.push(Out::Deleted(section.deleted.clone()));
            }
            out.extend(calls.iter().map(self::out));
        }
        out
    }
    /// The ids deleted by plain queued sections, drained.
    fn deleted_sections(&mut self) -> Vec<u16> {
        self.listener
            .outbound
            .sections
            .drain(..)
            .flat_map(|s| s.deleted)
            .collect()
    }
    fn game_mode(&self) -> Option<u16> {
        self.listener
            .activity_runs
            .replication()
            .game_mode(self.participant)
    }
    fn replication(&self) -> &super::super::activity_modes::State {
        self.listener.activity_runs.replication()
    }
    /// The participant's leave request on the released mode (`s0 m0 a7`).
    fn leave_request(&self, gm: u16, participant: u16) -> nfs_world::bits::BitWriter {
        client_call(&[gm, participant], 0, 0, &[(0, 7)])
    }
    fn send(&mut self, body: &nfs_world::bits::BitWriter) -> bool {
        let Some(input) = self
            .listener
            .activity_mode_input(&self.listener.players, body.span())
            .unwrap()
        else {
            return false;
        };
        if let super::super::activity_modes::ActivityCall::Queue(input) = input {
            self.listener.activity_runs.queue_mode_input(input);
        }
        true
    }
    /// The main logic's collision query selector (its field 2).
    fn query_selector(&self, main: u16) -> u16 {
        let Some(replication::Initial::Entity { fields, .. }) = self
            .listener
            .players
            .objects()
            .get(main)
            .map(|o| &o.initial)
        else {
            panic!("main logic")
        };
        let replication::entity::Initial::RpcBool { rpc, value } = &fields[2] else {
            panic!("query")
        };
        assert!(*value, "created querying");
        rpc.selector
    }
    /// Advance in 100 ms steps until the run's result is queued for the
    /// worker (the outro's end).
    fn until_reported(&mut self) {
        for _ in 0..80 {
            if !self.listener.story_pending.is_empty() {
                return;
            }
            self.advance(100);
        }
        panic!("no result reported")
    }
}
fn created(out: &[Out]) -> Vec<(u16, u16)> {
    out.iter()
        .filter_map(|o| match o {
            Out::Created(_, asset) => Some(*asset),
            _ => None,
        })
        .collect()
}
/// The (selector, method) of each call on the game mode.
fn state_calls(out: &[Out], gm: u16) -> Vec<(u16, u32)> {
    out.iter()
        .filter_map(|o| match o {
            Out::Call(t, s, m, _) if *t == gm => Some((*s, *m)),
            _ => None,
        })
        .collect()
}
fn deleted(out: &[Out]) -> Vec<u16> {
    out.iter()
        .flat_map(|o| match o {
            Out::Deleted(ids) => ids.clone(),
            _ => vec![],
        })
        .collect()
}

/// A speed run replicated start to finish, each transition one frame as
/// E1285's official speed runs: the launch logic before the launch; the
/// launch frame (game mode, in-game-mode logic, countdown, leave, restart
/// and done-set logics; the launch logic deleted; no call), the launcher
/// call and the started row behind calls queued since; the main state's
/// start (countdown 1, waypoints 0, DNF deadline, the main logic created
/// querying without a Begin); per checkpoint the deadline then the
/// progress; the outro frame 0.5 s after the last crossing, deleting main,
/// leave and restart; the end frame at the outro's stopwatch, before any
/// commit, with reporting, the screenshot and cooldown logics; the client's
/// leave deleting the mode in the next frame without departure calls; the
/// screenshot's 0.5 s and the cooldown's 10 s.
#[tokio::test]
async fn a_speed_run_is_replicated_on_the_event_path() {
    let (repository, account, empty) = crate::progression::tests::local();
    let profile = service(Arc::new(repository), account);
    let mut h = Harness::with(&empty, replicated());
    h.advance(100);
    h.entries();
    h.listener.outbound.sections.clear();
    // Stopped in the start box, facing away: the launch logic, flag on.
    h.sample(Sample {
        forward: [0., 0., -1.],
        velocity: [0.; 3],
        crashed: false,
    });
    h.inside(START, true);
    h.advance(100);
    let facing_away = h.entries();
    assert_eq!(created(&facing_away), [(3404, 5)]);
    let Out::Created(launch, _) = facing_away[0] else {
        panic!("launch logic")
    };
    let flag = |h: &Harness| {
        let Some(replication::Initial::Entity { fields, .. }) =
            h.listener.players.objects().get(launch).map(|o| &o.initial)
        else {
            panic!("launch logic")
        };
        fields[2].clone()
    };
    assert_eq!(
        flag(&h),
        replication::entity::Initial::BoolProperty(Some(true))
    );
    // Facing the course: the launch, in one frame.
    h.sample(still());
    let calls = h.advance(100);
    // The flag clears on the replication queue, ahead of the entry.
    assert!(
        h.listener
            .outbound
            .sections
            .iter()
            .any(|s| s.records.iter().any(|r| r.id == launch))
    );
    h.listener.outbound.sections.clear();
    assert_eq!(h.listener.outbound.entries.len(), 1, "one launch frame");
    let launched = h.entries();
    let gm = h.game_mode().unwrap();
    let in_mode = h.replication().in_mode(h.participant).unwrap();
    assert_eq!(launched[0], Out::Created(gm, (3399, 0)));
    assert_eq!(launched[1], Out::Created(in_mode, IN_MODE));
    assert_eq!(
        created(&launched),
        [
            (3399, 0),
            IN_MODE,
            (3404, 9),
            (3404, 10),
            (3404, 8),
            (3404, 6)
        ]
    );
    assert!(deleted(&launched).contains(&launch));
    assert!(
        launched
            .iter()
            .all(|o| !matches!(o, Out::Call(..) | Out::Fire(..) | Out::Begin(..))),
        "no call in the launch frame: {launched:?}"
    );
    let world = h.listener.players.objects();
    let launcher = world.scene_endpoint(SCENE, 32).unwrap();
    assert!(
        !calls
            .iter()
            .map(out)
            .any(|o| o == Out::Call(launcher.0, launcher.1, 4, Some(gm)))
    );
    // A call queued behind the launch frame (a membership change it
    // caused) drains before the launcher's call and the started row.
    let marker = *calls
        .iter()
        .find(|c| matches!(c, HostRpc::ModeNotification(_)))
        .expect("the run's mode notification");
    h.listener.outbound.push_rpc(marker);
    let announced = h.advance(100);
    assert_eq!(announced[0], marker);
    assert_eq!(
        announced[1..].iter().map(out).collect::<Vec<_>>(),
        [
            Out::Call(launcher.0, launcher.1, 4, Some(gm)),
            Out::Fire(gm, 1, 2)
        ]
    );
    assert!(h.advance(100).iter().all(|c| out(c) != Out::Fire(gm, 1, 2)));
    // The countdown holds the car: its scripted-input goal on the Actor,
    // controls in the native order throttle, steering, brake, handbrake.
    let goals = h.replication().goals(h.participant);
    let [goal] = goals.as_slice() else {
        panic!("one countdown goal")
    };
    let Some(replication::Initial::ScriptedInputGoal(held)) =
        h.listener.players.objects().get(*goal).map(|o| &o.initial)
    else {
        panic!("scripted-input goal")
    };
    assert_eq!(
        (held.throttle, held.steering, held.brake, held.handbrake),
        (1f32.to_bits(), 0, 1f32.to_bits(), 1f32.to_bits())
    );
    let countdown = h.replication().logic(h.participant, 2).unwrap();
    // The countdown's end, one frame: countdown left, waypoints entered,
    // the DNF deadline (selector 11; no car blueprint here, so no car ID);
    // the countdown logic and the goal deleted, the main logic created
    // querying, and no Begin call.
    h.sample(Sample {
        forward: [0., 0., 1.],
        velocity: [0., 0., 30.],
        crashed: false,
    });
    h.advance(4_000);
    assert_eq!(h.listener.outbound.entries.len(), 1, "one start frame");
    let started = h.entries();
    assert_eq!(state_calls(&started, gm), [(1, 1), (2, 0), (11, 0)]);
    assert_eq!(deleted(&started), [countdown, *goal]);
    assert!(h.listener.players.objects().get(*goal).is_none());
    assert_eq!(created(&started), [(3404, 0)]);
    let main = h.replication().logic(h.participant, 3).unwrap();
    h.query_selector(main);
    assert!(!started.iter().any(|o| matches!(o, Out::Begin(_))));
    // Checkpoints: the renewed deadline, then the progress.
    h.inside(START, false);
    h.advance(8_000);
    h.entries();
    h.checkpoint(0);
    h.advance(100);
    let first = h.entries();
    let at = |o: &Out| first.iter().position(|x| x == o).unwrap();
    assert!(at(&Out::Call(gm, 11, 0, Some(h.participant))) < at(&Out::Progress(0, 1)));
    assert_eq!(state_calls(&first, gm), [(11, 0)]);
    h.advance(8_000);
    h.entries();
    h.checkpoint(1);
    h.advance(100);
    // The last crossing: deadline and progress at once; the main state, its
    // logic and query live through the 0.5 s hold.
    let crossed = h.entries();
    assert_eq!(state_calls(&crossed, gm), [(11, 0)]);
    assert!(crossed.contains(&Out::Progress(1, 0)));
    h.advance(300);
    assert!(h.entries().is_empty(), "the finish hold");
    assert!(h.listener.players.objects().get(main).is_some());
    // The finish: the outro frame (main, leave and restart logics deleted,
    // the outro created), then its screenshot fire.
    h.advance(200);
    let finished = h.entries();
    assert_eq!(state_calls(&finished, gm), [(2, 1), (3, 0)]);
    assert_eq!(created(&finished), [(3404, 4)]);
    let outro = h.replication().logic(h.participant, 5).unwrap();
    assert_eq!(deleted(&finished).len(), 3, "main, leave and restart");
    assert!(deleted(&finished).contains(&main));
    assert!(
        finished.contains(&Out::Fire(outro, 1, 22)),
        "first completion"
    );
    // The outro's stopwatch: the end frame in the tick that requests the
    // durable result, before its commit.
    h.until_reported();
    assert_eq!(h.listener.outbound.entries.len(), 1, "one end frame");
    let ended = h.entries();
    let request = h.listener.take_story().unwrap();
    let committed = profile
        .story_for_test(&request, Timestamp(20))
        .await
        .unwrap();
    h.listener.story_committed(&request, committed).unwrap();
    assert_eq!(
        state_calls(&ended, gm),
        [(3, 1), (5, 0), (5, 1), (6, 0), (0, 1)]
    );
    let screenshot = h
        .replication()
        .screenshot(h.participant, run_key())
        .unwrap();
    let cooldown = h.replication().cooldown(h.participant).unwrap();
    assert!(ended.contains(&Out::Created(screenshot, (3404, 3))));
    assert!(ended.contains(&Out::Created(cooldown, COOLDOWN)));
    assert_eq!(deleted(&ended), [outro, in_mode]);
    // Another participant's leave is not this run's; this one's deletes the
    // mode in a plain section of the next frame, without departure calls.
    assert!(!h.send(&h.leave_request(gm, h.participant + 1)));
    assert!(h.send(&h.leave_request(gm, h.participant)));
    h.listener.outbound.sections.clear();
    let calls = h.advance(100);
    assert!(state_calls(&calls.iter().map(out).collect::<Vec<_>>(), gm).is_empty());
    assert!(state_calls(&h.entries(), gm).is_empty());
    assert_eq!(h.deleted_sections(), [gm]);
    assert!(h.listener.players.objects().get(gm).is_none());
    assert_eq!(h.game_mode(), None);
    assert_eq!(h.replication().fallbacks(), 0);
    // A repeated leave finds no mode.
    assert!(!h.send(&h.leave_request(gm, h.participant)));
    // The screenshot logic ends itself after 0.5 s, the cooldown after 10 s.
    h.advance(300);
    assert!(h.listener.players.objects().get(screenshot).is_some());
    h.advance(200);
    assert!(h.listener.players.objects().get(screenshot).is_none());
    assert!(h.deleted_sections().contains(&screenshot));
    h.advance(9_300);
    assert!(h.listener.players.objects().get(cooldown).is_some());
    h.advance(200);
    assert!(h.listener.players.objects().get(cooldown).is_none());
    assert!(h.deleted_sections().contains(&cooldown));
    assert_eq!(h.replication().cooldown(h.participant), None);
}

/// Pure order of the main state's start calls after its entry: the DNF
/// deadline, then the car ID (E1285 SR-a..d).
#[test]
fn speed_run_start_and_checkpoint_call_order() {
    use crate::activities::replication::Role;
    assert_eq!(
        super::super::activity_modes::main_start(Some(84.5), Some(77)),
        [
            (Role::Dnf, 0, Arguments::time(84.5)),
            (Role::Main, 3, Arguments::Word(77))
        ]
    );
    assert_eq!(
        super::super::activity_modes::main_start(None, Some(77)),
        [(Role::Main, 3, Arguments::Word(77))]
    );
    assert!(super::super::activity_modes::main_start(None, None).is_empty());
}

/// A drift corner replicated with its main logic's collision query: never
/// a `driftcornerlaunchlogic` (E1285: 0 of 7 launches); the main logic
/// created querying with the collisions prefab's flag false; chain updates
/// carrying only the chain; the client's report (word 1, no context)
/// disqualifies in one frame with the family's reason 1; a second report
/// changes nothing; the disqualified state's end after 2.0 s swaps the
/// presence logics; without the client's leave the mode goes after the
/// fallback with a WARN, and without departure calls.
#[tokio::test]
async fn a_drift_corner_collision_report_disqualifies_and_the_mode_is_removed() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::with(&empty, replicated());
    h.advance(100);
    h.entries();
    h.arm_and_enter();
    let launched = h.entries();
    let gm = h.game_mode().unwrap();
    // Entering the gate facing it created the gate-set logic, leaving it
    // the armed-set logic; no launch logic; the main state is the initial
    // one: its logic comes with the mode.
    let assets = created(&launched);
    assert_eq!(&assets[..2], [(3404, 5), (3404, 4)]);
    assert!(!assets.contains(&(3404, 0)), "no drift launch logic");
    let at = assets.iter().position(|a| *a == (3399, 0)).unwrap();
    assert_eq!(
        assets[at..],
        [(3399, 0), IN_MODE, (3404, 1), (3404, 10), (3404, 8)]
    );
    let main = h.replication().logic(h.participant, 4).unwrap();
    assert!(!launched.iter().any(|o| matches!(o, Out::Begin(_))));
    let selector = h.query_selector(main);
    let Some(replication::Initial::Entity { fields, .. }) =
        h.listener.players.objects().get(main).map(|o| &o.initial)
    else {
        panic!("main logic")
    };
    assert_eq!(
        fields[3..],
        [
            replication::entity::Initial::BoolProperty(Some(false)),
            replication::entity::Initial::I32Property(Some(0)),
            replication::entity::Initial::I32Property(Some(3_000)),
            replication::entity::Initial::BoolProperty(Some(false)),
        ]
    );
    // The running chain reaches the main logic: only the chain field.
    h.listener.outbound.sections.clear();
    h.drift(1_800, 0);
    h.advance(200);
    let updates: Vec<replication::Record> = h
        .listener
        .outbound
        .sections
        .iter()
        .flat_map(|s| s.records.clone())
        .filter(|r| r.id == main)
        .collect();
    let [update] = updates.as_slice() else {
        panic!("one update for one change: {updates:?}")
    };
    let replication::Update::Entity { fields, .. } = &update.update else {
        panic!("entity update")
    };
    let changed: Vec<usize> = fields
        .iter()
        .enumerate()
        .filter(|(_, f)| f.is_some())
        .map(|(i, _)| i)
        .collect();
    assert_eq!(changed, [4], "only the chain");
    h.advance(300);
    assert_eq!(
        h.listener
            .outbound
            .sections
            .iter()
            .flat_map(|s| &s.records)
            .filter(|r| r.id == main)
            .count(),
        1,
        "an unchanged chain sends nothing"
    );
    // The client reports a collision on the main logic's query.
    let report = client_call(&[main, 0], selector, 0, &[(1, 32), (0, 7)]);
    assert!(h.send(&report));
    h.advance(100);
    assert_eq!(
        h.listener.outbound.entries.len(),
        1,
        "one disqualified frame"
    );
    let disqualified = h.entries();
    assert_eq!(state_calls(&disqualified, gm), [(2, 1), (6, 0)]);
    let leave = deleted(&disqualified);
    assert_eq!(leave.len(), 2, "main and leave");
    assert!(leave.contains(&main));
    assert_eq!(created(&disqualified), [(3404, 3)]);
    let dq = h.replication().logic(h.participant, 7).unwrap();
    let Some(replication::Initial::Entity { fields, .. }) =
        h.listener.players.objects().get(dq).map(|o| &o.initial)
    else {
        panic!("disqualified logic")
    };
    assert_eq!(
        fields[2],
        replication::entity::Initial::I32Property(Some(1)),
        "CORNER FAILED"
    );
    // A second report finds no query.
    assert!(!h.send(&report));
    // The disqualified state's end: final and the release in one frame.
    let in_mode = h.replication().in_mode(h.participant).unwrap();
    h.advance(1_900);
    assert!(state_calls(&h.entries(), gm).is_empty());
    h.advance(200);
    let ended = h.entries();
    assert_eq!(state_calls(&ended, gm), [(6, 1), (1, 0), (0, 1)]);
    assert_eq!(deleted(&ended), [dq, in_mode]);
    let cooldown = h.replication().cooldown(h.participant).unwrap();
    assert!(ended.contains(&Out::Created(cooldown, COOLDOWN)));
    // No leave comes: the fallback removes the mode, counted.
    h.advance(9_000);
    assert!(h.listener.players.objects().get(gm).is_some());
    h.listener.outbound.sections.clear();
    let calls = h.advance(1_100);
    assert!(state_calls(&calls.iter().map(out).collect::<Vec<_>>(), gm).is_empty());
    assert!(state_calls(&h.entries(), gm).is_empty());
    assert!(h.deleted_sections().contains(&gm));
    assert!(h.listener.players.objects().get(gm).is_none());
    assert_eq!(h.replication().fallbacks(), 1);
    assert!(h.listener.story_pending.is_empty());
}

/// A drift corner below its target: the outro's end skips result
/// reporting and the screenshot (E1285 DC-c/e: `s18 m1, s1 m0, s0 m1`),
/// still swapping the presence logics; the next run's launch frame deletes
/// that cooldown logic (DC-e/f: in the next mode's creation frame).
#[tokio::test]
async fn a_missed_drift_corner_skips_reporting_and_its_cooldown_yields_to_the_next_run() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::with(&empty, replicated());
    h.advance(100);
    h.arm_and_enter();
    h.entries();
    let gm = h.game_mode().unwrap();
    let in_mode = h.replication().in_mode(h.participant).unwrap();
    h.drift(900, 0);
    h.advance(200);
    h.inside(CORNER, false);
    h.advance(100);
    let outro = h.entries();
    assert_eq!(state_calls(&outro, gm), [(2, 1), (5, 0)]);
    let outro_logic = h.replication().logic(h.participant, 6).unwrap();
    assert!(!outro.iter().any(|o| matches!(o, Out::Fire(..))));
    h.drift(0, 0);
    h.advance(5_100);
    let ended = h.entries();
    assert_eq!(state_calls(&ended, gm), [(5, 1), (1, 0), (0, 1)]);
    assert_eq!(deleted(&ended), [outro_logic, in_mode]);
    let cooldown = h.replication().cooldown(h.participant).unwrap();
    assert_eq!(created(&ended), [COOLDOWN]);
    assert!(h.listener.story_pending.is_empty());
    assert!(h.listener.take_award().is_none());
    assert!(h.send(&h.leave_request(gm, h.participant)));
    h.advance(100);
    assert!(h.deleted_sections().contains(&gm));
    // Out of the corner, armed again and back in within 10 s.
    h.advance(500);
    h.entries();
    assert_eq!(h.arm_and_enter(), [(GATE_FLAG, 1)]);
    let launched = h.entries();
    assert!(deleted(&launched).contains(&cooldown));
    assert!(h.listener.players.objects().get(cooldown).is_none());
    assert_eq!(h.replication().cooldown(h.participant), None);
    assert_ne!(h.game_mode(), Some(gm));
}

impl Harness {
    /// Drive the speed run over its last crossing (reported at its own
    /// time and processed in the next tick); the main logic and its query
    /// selector.
    fn cross_the_line(&mut self) -> (u16, u16) {
        self.drive_into_main();
        let main = self.replication().logic(self.participant, 3).unwrap();
        let selector = self.query_selector(main);
        self.inside(START, false);
        self.advance(8_000);
        self.checkpoint(0);
        self.advance(8_000);
        self.checkpoint(1);
        self.advance(100);
        self.entries();
        (main, selector)
    }
}

/// E1285 SR-a: a collision report (word 50) the client sent 505 ms after
/// the last crossing, still on the live main logic, is processed in the
/// tick that ends the finish hold, after the host model's tick: the main
/// state already left, the run passes.
#[tokio::test]
async fn a_collision_report_in_the_finish_tick_is_ignored() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::with(&empty, replicated());
    let (main, selector) = h.cross_the_line();
    h.advance(300);
    assert!(h.listener.players.objects().get(main).is_some(), "the hold");
    let report = client_call(&[main, 0], selector, 0, &[(50, 32), (0, 7)]);
    assert!(h.send(&report), "the main logic still queries");
    h.advance(200);
    let after = h.entries();
    assert!(created(&after).contains(&(3404, 4)), "the outro");
    assert!(
        !created(&after).contains(&(3404, 2)),
        "no disqualified logic"
    );
    assert!(!h.send(&report), "the query went with the main logic");
    h.until_reported();
    h.entries();
    assert!(matches!(
        h.listener.take_story().unwrap().action,
        Action::Activity { .. }
    ));
}

/// The host can retire the main logic before the client sees the outro.
/// Its in-flight report is inert and the ordinary result is still saved once.
#[tokio::test]
async fn speed_run_accepts_an_in_flight_collision_through_its_outro() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::with(&empty, replicated());
    let (main, selector) = h.cross_the_line();
    h.advance(550);
    assert!(h.listener.players.objects().retired(main));
    let report = client_call(&[main, 0], selector, 0, &[(50, 32), (0, 7)]);
    assert!(h.send(&report));
    assert!(h.send(&report));
    let other_method = client_call(&[main, 0], selector, 1, &[(50, 32), (0, 7)]);
    assert!(!h.send(&other_method));
    assert_eq!(h.listener.take_award().unwrap().credit.total, 500);
    h.until_reported();
    h.entries();
    assert!(matches!(
        h.listener.take_story().unwrap().action,
        Action::Activity { .. }
    ));
    assert!(h.listener.take_award().is_none());
    assert!(h.listener.take_story().is_none());
    assert!(!h.send(&report), "the binding ends with the outro");
}

/// A report during the hold (word 50, 0.3 s after the crossing)
/// disqualifies: one frame to the disqualified state, no outro, no REP and
/// no result.
#[tokio::test]
async fn collision_during_the_finish_hold_disqualifies() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::with(&empty, replicated());
    let (main, selector) = h.cross_the_line();
    let gm = h.game_mode().unwrap();
    h.advance(100);
    let report = client_call(&[main, 0], selector, 0, &[(50, 32), (0, 7)]);
    assert!(h.send(&report));
    h.advance(100);
    let disqualified = h.entries();
    assert_eq!(state_calls(&disqualified, gm), [(2, 1), (4, 0)]);
    assert_eq!(created(&disqualified), [(3404, 2)]);
    h.advance(3_000);
    assert!(!created(&h.entries()).contains(&(3404, 4)), "no outro");
    assert!(h.listener.take_award().is_none());
    assert!(h.listener.story_pending.is_empty());
    assert_eq!(h.listener.activity_runs.running(h.participant), None);
}

/// Any collision report disqualifies a running main state: the speed
/// run's evaluator weight 50 and the drift corner's 1 alike (E1285 SR-a
/// 50, DC-d and DC-f 1).
#[tokio::test]
async fn collision_value_1_and_50_both_disqualify() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut run = Harness::with(&empty, replicated());
    let gm = run.drive_into_main();
    let main = run.replication().logic(run.participant, 3).unwrap();
    let selector = run.query_selector(main);
    assert!(run.send(&client_call(&[main, 0], selector, 0, &[(50, 32), (0, 7)])));
    run.advance(100);
    assert_eq!(state_calls(&run.entries(), gm), [(2, 1), (4, 0)]);
    let mut corner = Harness::with(&empty, replicated());
    corner.advance(100);
    corner.arm_and_enter();
    corner.entries();
    let gm = corner.game_mode().unwrap();
    let main = corner.replication().logic(corner.participant, 4).unwrap();
    let selector = corner.query_selector(main);
    assert!(corner.send(&client_call(&[main, 0], selector, 0, &[(1, 32), (0, 7)])));
    corner.advance(100);
    assert_eq!(state_calls(&corner.entries(), gm), [(2, 1), (6, 0)]);
}

/// Leave requests: one before the release is ignored (the official client
/// never sends one), another participant's is not this run's, and a
/// repeated one after the deletion finds nothing; the in-run leave choice
/// releases the mode, whose leave then deletes it.
#[tokio::test]
async fn repeated_early_and_foreign_acks_are_ignored() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::with(&empty, replicated());
    let gm = h.drive_into_main();
    assert!(h.send(&h.leave_request(gm, h.participant)));
    h.advance(100);
    assert!(h.listener.players.objects().get(gm).is_some(), "early");
    assert_eq!(h.game_mode(), Some(gm));
    assert!(!h.send(&h.leave_request(gm, h.participant + 1)));
    assert!(h.choose(false));
    h.advance(100);
    h.entries();
    assert!(!h.send(&h.leave_request(gm, h.participant + 1)));
    assert!(h.send(&h.leave_request(gm, h.participant)));
    h.listener.outbound.sections.clear();
    h.advance(100);
    assert_eq!(h.deleted_sections(), [gm]);
    assert!(!h.send(&h.leave_request(gm, h.participant)));
    assert_eq!(h.replication().fallbacks(), 0);
}

impl Harness {
    /// The client's in-run menu choice on the run's leave (false) or
    /// restart (true) logic.
    fn choose(&mut self, restart: bool) -> bool {
        let modes = replicated();
        let modes = modes.modes().unwrap();
        let blueprint = if restart {
            "gameplay/gamemodes/restarteventlogic"
        } else {
            "gameplay/gamemodes/leaveeventlogic"
        };
        let index = modes.logic_named(run_key(), blueprint).unwrap();
        let Some(ghost) = self.replication().logic(self.participant, index) else {
            return false;
        };
        let message = nfs_world::logic::Message::Reached {
            event: if restart {
                super::super::events::RESTART
            } else {
                super::super::events::LEAVE
            },
            target: nfs_world::logic::EntityRef { ghost, entity: 1 },
            player: 0,
        };
        let Some(input) = self.listener.activity_mode_choice(&message) else {
            return false;
        };
        self.listener.activity_runs.queue_mode_input(input);
        true
    }
    /// Launch the speed run and drive into its main state.
    fn drive_into_main(&mut self) -> u16 {
        self.advance(100);
        self.sample(still());
        self.inside(START, true);
        self.advance(200);
        self.sample(Sample {
            forward: [0., 0., 1.],
            velocity: [0., 0., 30.],
            crashed: false,
        });
        self.advance(4_100);
        self.entries();
        self.listener.outbound.sections.clear();
        self.game_mode().unwrap()
    }
}

/// The in-run leave choice ends a speed run the way the event path's
/// abandon does, in one frame: DNF-triggered (selector 12), waypoints left,
/// Final, the root's abandon and release, the participant's logics and the
/// in-game-mode logic deleted, the cooldown logic created; no result; a
/// repeated choice changes nothing; the client's leave then deletes the
/// mode without departure calls. The restart choice takes the same path
/// without the abandon.
#[tokio::test]
async fn in_run_choices_end_the_run_through_the_event_exit() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::with(&empty, replicated());
    let gm = h.drive_into_main();
    let main = h.replication().logic(h.participant, 3).unwrap();
    let in_mode = h.replication().in_mode(h.participant).unwrap();
    assert!(h.choose(false));
    h.advance(100);
    assert_eq!(h.listener.outbound.entries.len(), 1, "one exit frame");
    let left = h.entries();
    assert_eq!(
        state_calls(&left, gm),
        [(12, 0), (2, 1), (6, 0), (0, 3), (0, 1)]
    );
    let gone = deleted(&left);
    assert!(gone.contains(&main) && gone.contains(&in_mode));
    let cooldown = h.replication().cooldown(h.participant).unwrap();
    assert!(left.contains(&Out::Created(cooldown, COOLDOWN)));
    assert_eq!(h.listener.activity_runs.running(h.participant), None);
    // The leave logic is gone with the others: a repeated choice finds no
    // logic, and a queued one does nothing.
    assert!(!h.choose(false));
    h.listener
        .activity_runs
        .queue_mode_input(super::super::activity_modes::Input::Choice {
            participant: h.participant,
            restart: false,
        });
    h.advance(100);
    assert!(state_calls(&h.entries(), gm).is_empty());
    assert!(h.send(&h.leave_request(gm, h.participant)));
    h.listener.outbound.sections.clear();
    let calls = h.advance(100);
    assert!(state_calls(&calls.iter().map(out).collect::<Vec<_>>(), gm).is_empty());
    assert!(state_calls(&h.entries(), gm).is_empty());
    assert_eq!(h.deleted_sections(), [gm]);
    assert!(h.listener.players.objects().get(gm).is_none());
    assert!(h.listener.story_pending.is_empty());
    assert!(h.listener.take_award().is_none());
    // Restart: no abandon call; the run ends the same way.
    let mut r = Harness::with(&empty, replicated());
    let gm = r.drive_into_main();
    assert!(r.choose(true));
    r.advance(100);
    assert_eq!(
        state_calls(&r.entries(), gm),
        [(12, 0), (2, 1), (6, 0), (0, 1)]
    );
    assert_eq!(r.listener.activity_runs.running(r.participant), None);
}

/// Without a crossing the DNF deadline expires: the DNF transition's
/// method 1, waypoints left, Final, the root's abandon and release; the
/// activity runs again after the released mode goes, its launch frame
/// deleting the earlier cooldown logic; a participant the connection no
/// longer owns takes its replicated and presence objects with it.
#[tokio::test]
async fn the_dnf_time_out_ends_a_run_and_a_departed_participant_takes_its_objects() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::with(&empty, replicated());
    let gm = h.drive_into_main();
    // Keep above the minimum speed: only the deadline can end the run.
    h.advance(59_000);
    assert!(state_calls(&h.entries(), gm).is_empty());
    h.advance(1_200);
    assert_eq!(
        state_calls(&h.entries(), gm),
        [(11, 1), (2, 1), (6, 0), (0, 3), (0, 1)]
    );
    assert_eq!(h.listener.activity_runs.running(h.participant), None);
    let cooldown = h.replication().cooldown(h.participant).unwrap();
    // Without the client's leave the released mode goes after the fallback;
    // the activity runs again (a repeat), then the connection no longer
    // owns the participant (its departure): its objects go with it.
    h.inside(START, false);
    h.advance(10_100);
    assert!(h.listener.players.objects().get(gm).is_none());
    assert!(h.listener.players.objects().get(cooldown).is_none());
    let again = h.drive_into_main();
    assert_ne!(again, gm);
    let in_mode = h.replication().in_mode(h.participant).unwrap();
    h.listener.persona ^= 1;
    h.advance(100);
    assert!(h.listener.players.objects().get(again).is_none());
    assert!(h.listener.players.objects().get(in_mode).is_none());
    assert_eq!(h.game_mode(), None);
}

/// A first completion's end frame goes in the outro stopwatch's tick, with
/// no commit (E1285: at the stopwatch in 7 of 7 passes): the left state,
/// reporting, Final and the release, the screenshot and cooldown logics
/// created; the durable request is queued in the same tick. A refused
/// commit later releases the request (WARN `activity result not
/// committed`) and leaves the frame as it went; nothing is announced.
#[tokio::test]
async fn first_completion_end_frame_goes_at_the_stopwatch_without_a_commit() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::with(&empty, replicated());
    let gm = h.drive_into_main();
    h.inside(START, false);
    h.advance(8_000);
    h.checkpoint(0);
    h.advance(8_000);
    h.checkpoint(1);
    h.advance(600);
    h.entries();
    assert!(h.listener.story_pending.is_empty());
    h.until_reported();
    let ended = h.entries();
    assert_eq!(
        state_calls(&ended, gm),
        [(3, 1), (5, 0), (5, 1), (6, 0), (0, 1)]
    );
    let screenshot = h
        .replication()
        .screenshot(h.participant, run_key())
        .unwrap();
    assert!(ended.contains(&Out::Created(screenshot, (3404, 3))));
    assert!(created(&ended).contains(&COOLDOWN));
    assert_eq!(h.listener.story_pending.len(), 1, "requested in the tick");
    let request = h.listener.take_story().unwrap();
    assert_eq!(h.listener.activity_runs.requested().len(), 1);
    let ((), warned) =
        crate::net::players::test_wire::warnings(|| h.listener.story_failed(&request));
    assert!(
        warned.contains("WARN")
            && warned.contains("activity result not committed")
            && warned.contains("producer=\"activity result\"")
            && warned.contains("reason=\"commit failed\""),
        "{warned}"
    );
    assert!(h.listener.activity_runs.requested().is_empty());
    let after = h.advance(1_000);
    assert!(state_calls(&h.entries(), gm).is_empty());
    assert!(
        !h.calls(&after).contains(&(COLLECTED, 1)),
        "nothing announced"
    );
    assert_eq!(
        h.replication().screenshot(h.participant, run_key()),
        None,
        "ended itself"
    );
}

/// The committed "collected" notifications wait for the activity lane's
/// own output only: under continuous unrelated section inflow (the
/// session taking the oldest section each pass while a new one arrives)
/// they still go out (race-stall addendum; the whole-queue gate held them
/// for as long as any section waited).
#[tokio::test]
async fn collected_notifications_go_out_under_unrelated_section_inflow() {
    let (repository, account, empty) = crate::progression::tests::local();
    let profile = service(Arc::new(repository), account);
    let mut h = Harness::new(&empty);
    h.advance(100);
    h.speed_run(8_000);
    h.advance(5_100);
    let request = h.listener.take_story().unwrap();
    let committed = profile
        .story_for_test(&request, Timestamp(10))
        .await
        .unwrap();
    h.listener.story_committed(&request, committed).unwrap();
    let unrelated = Section {
        float_bits: None,
        flag: false,
        deleted: vec![0x1fff],
        setup: None,
        records: vec![],
    };
    let mut calls = vec![];
    for _ in 0..5 {
        // One flush pass: the session takes the oldest section, another
        // arrives, the epoch ends.
        h.listener.outbound.sections.pop_front();
        h.listener.outbound.push_section(unrelated.clone());
        h.listener.outbound.seal();
        assert!(!h.listener.outbound.sections.is_empty());
        calls.extend(h.advance(100));
    }
    assert!(
        h.calls(&calls).contains(&(COLLECTED, 1)),
        "{:?}",
        h.calls(&calls)
    );
}

/// A car arriving stopped and facing the course: the launch logic comes
/// first, then the launch frame on its next check deletes it (E1285: each
/// official speed run's launch logic was deleted in its launch frame).
#[tokio::test]
async fn launch_logic_replicated_before_a_speed_run_launch() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::with(&empty, replicated());
    h.advance(100);
    h.entries();
    h.sample(still());
    h.inside(START, true);
    h.advance(100);
    let first = h.entries();
    assert_eq!(created(&first), [(3404, 5)]);
    let Out::Created(launch, _) = first[0] else {
        panic!("launch logic")
    };
    assert_eq!(h.game_mode(), None);
    assert_eq!(
        h.replication().scene_logic(h.participant, run_key(), 0),
        Some(launch)
    );
    h.advance(100);
    let launched = h.entries();
    assert!(h.game_mode().is_some());
    assert!(deleted(&launched).contains(&launch));
    assert_eq!(
        h.replication().scene_logic(h.participant, run_key(), 0),
        None
    );
    assert!(h.listener.players.objects().get(launch).is_none());
}

/// A drift corner gate's notification logic exists while the participant is
/// inside the gate and in no mode; its flag is the facing test, sent at the
/// creation and as a property update of that field alone when it changes
/// (E1285: created true or false, later flipped); leaving the gate deletes
/// it, and so does the launch frame (DC-a/d: deleted in the creation frame
/// of the mode, with the add-to-set logic).
#[tokio::test]
async fn notification_logic_follows_the_gate_volume_and_facing() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::with(&empty, replicated());
    h.advance(100);
    h.entries();
    h.listener.outbound.sections.clear();
    let toward = Sample {
        forward: [1., 0., 0.],
        velocity: [20., 0., 0.],
        crashed: false,
    };
    let away = Sample {
        forward: [-1., 0., 0.],
        velocity: [-20., 0., 0.],
        crashed: false,
    };
    let flag = |h: &Harness, ghost: u16| {
        let Some(replication::Initial::Entity { fields, .. }) =
            h.listener.players.objects().get(ghost).map(|o| &o.initial)
        else {
            panic!("notification logic")
        };
        fields[2].clone()
    };
    let flag_updates = |h: &mut Harness, ghost: u16| -> Vec<Option<bool>> {
        h.listener
            .outbound
            .sections
            .drain(..)
            .flat_map(|s| s.records)
            .filter(|r| r.id == ghost && r.initial.is_none())
            .map(|r| {
                let replication::Update::Entity { fields, .. } = r.update else {
                    panic!("entity update")
                };
                assert!(
                    fields
                        .iter()
                        .enumerate()
                        .all(|(i, f)| f.is_none() || i == 2)
                );
                match fields[2] {
                    Some(replication::entity::Update::BoolProperty(v)) => v,
                    ref other => panic!("flag update {other:?}"),
                }
            })
            .collect()
    };
    // Entering the gate facing away: the logic, flag false; no add-to-set.
    h.sample(away);
    h.inside(GATE, true);
    h.advance(100);
    let entered = h.entries();
    assert_eq!(created(&entered), [(3404, 2)]);
    let Out::Created(notification, _) = entered[0] else {
        panic!("notification")
    };
    assert_eq!(
        flag(&h, notification),
        replication::entity::Initial::BoolProperty(Some(false))
    );
    // Turning toward the gate inside it: the flag alone, and the gate set.
    h.sample(toward);
    h.advance(100);
    assert_eq!(flag_updates(&mut h, notification), [Some(true)]);
    let joined = h.entries();
    assert!(created(&joined).contains(&(3404, 5)), "add-to-set");
    // Turning away again: false, the set left (its logic deleted).
    h.sample(away);
    h.advance(100);
    assert_eq!(flag_updates(&mut h, notification), [Some(false)]);
    assert!(!deleted(&h.entries()).is_empty());
    h.advance(100);
    assert!(
        flag_updates(&mut h, notification).is_empty(),
        "no change, nothing sent"
    );
    // Leaving the gate deletes it.
    h.inside(GATE, false);
    h.advance(100);
    assert!(deleted(&h.entries()).contains(&notification));
    assert!(h.listener.players.objects().get(notification).is_none());
    // Back in facing it, then into the corner: the launch frame deletes the
    // notification and the add-to-set logic.
    h.sample(toward);
    h.inside(GATE, true);
    h.advance(100);
    let again = h.entries();
    let Some(&Out::Created(notification, _)) = again
        .iter()
        .find(|o| matches!(o, Out::Created(_, (3404, 2))))
    else {
        panic!("notification again")
    };
    assert_eq!(
        flag(&h, notification),
        replication::entity::Initial::BoolProperty(Some(true))
    );
    let Some(&Out::Created(add, _)) = again
        .iter()
        .find(|o| matches!(o, Out::Created(_, (3404, 5))))
    else {
        panic!("add-to-set")
    };
    h.inside(CORNER, true);
    h.advance(200);
    let gm = h.game_mode().unwrap();
    let launched = h.entries();
    let frame = launched
        .iter()
        .position(|o| *o == Out::Created(gm, (3399, 0)))
        .unwrap();
    let gone = deleted(&launched[frame..]);
    assert!(
        gone.contains(&notification) && gone.contains(&add),
        "{launched:?}"
    );
    assert!(h.listener.players.objects().get(notification).is_none());
}

/// Each replicated entry's calls go on the wire ahead of its section
/// (`Host::queue_replication_after`), so a call may only name objects created
/// by an earlier entry. The launch's launcher call and started event named
/// the new game mode, and a logic's collision query (no longer sent) named
/// the logic: the session refused them ("entry transition", UnknownObject)
/// and stopped the world on the installed game (restart lane, 2026-11-03).
/// The one-frame launch and start entries carry no call on what they
/// create; the launcher call and started row follow as plain calls.
#[tokio::test]
async fn a_launched_speed_run_is_admitted_by_the_session() {
    fn flush(h: &mut Harness, host: &mut nfs_world::session::Host) {
        let mut early = vec![];
        for (section, calls) in &h.listener.outbound.entries {
            let created: BTreeSet<u16> = section
                .records
                .iter()
                .filter(|r| r.initial.is_some())
                .map(|r| r.id)
                .collect();
            early.extend(
                calls
                    .iter()
                    .filter(|c| c.objects().iter().any(|id| created.contains(id)))
                    .copied(),
            );
        }
        let admitted = crate::net::players::test_wire::flush(&mut h.listener, host).map_err(
            |(queue, error, entry)| format!("{queue}: {error:?} {:?}", entry.map(|e| e.1)),
        );
        assert_eq!(admitted, Ok(()), "calls ahead of their creation: {early:?}");
        assert!(early.is_empty());
        assert!(
            h.listener.outbound.entries.is_empty(),
            "every entry admitted"
        );
    }
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::with(&empty, replicated());
    let mut host = crate::net::players::test_wire::session_host();
    h.advance(100);
    // The session holds the world as the client was given it.
    for section in super::super::split_scenes(
        h.listener.players.objects().snapshot(),
        nfs_world::application::OUTBOUND_FRAME_BITS,
    )
    .unwrap()
    {
        host.queue_replication(section).unwrap();
    }
    h.listener.outbound.sections.clear();
    h.listener.outbound.entries.clear();
    h.listener.outbound.rpcs.clear();
    h.sample(still());
    h.inside(START, true);
    for _ in 0..3 {
        h.advance(100);
        flush(&mut h, &mut host);
    }
    assert!(h.game_mode().is_some(), "launched");
    // The countdown's end: the main logic and its collision query.
    h.sample(Sample {
        forward: [0., 0., 1.],
        velocity: [0., 0., 30.],
        crashed: false,
    });
    h.advance(4_100);
    flush(&mut h, &mut host);
}

/// The single-field updates of a logic's flag (field 2), drained.
fn flag_updates(h: &mut Harness, ghost: u16) -> Vec<Option<bool>> {
    h.listener
        .outbound
        .sections
        .drain(..)
        .flat_map(|s| s.records)
        .filter(|r| r.id == ghost && r.initial.is_none())
        .map(|r| {
            let replication::Update::Entity { fields, .. } = r.update else {
                panic!("entity update")
            };
            assert!(
                fields
                    .iter()
                    .enumerate()
                    .all(|(i, f)| f.is_none() || i == 2)
            );
            match fields[2] {
                Some(replication::entity::Update::BoolProperty(v)) => v,
                ref other => panic!("flag update {other:?}"),
            }
        })
        .collect()
}
/// A live logic's creation field `index`.
fn field(h: &Harness, ghost: u16, index: usize) -> replication::entity::Initial {
    let Some(replication::Initial::Entity { fields, .. }) =
        h.listener.players.objects().get(ghost).map(|o| &o.initial)
    else {
        panic!("logic {ghost}")
    };
    fields[index].clone()
}
/// The property updates queued for `ghost`, drained with the sections.
fn updates_of(h: &mut Harness, ghost: u16) -> Vec<replication::Record> {
    h.listener
        .outbound
        .sections
        .drain(..)
        .flat_map(|s| s.records)
        .filter(|r| r.id == ghost && r.initial.is_none())
        .collect()
}

/// The speed run's notification logic (`activitynotificationplb` of its
/// notification area) lives while the participant's crossing reports put it
/// inside the area and it runs nothing (E1285: created after the entry,
/// deleted after the exit, never alive at a launch): created with the
/// facing flag of the car's orientation, a flip sent as an update of the
/// flag alone, deleted on the exit report, absent while in a mode and
/// deleted in the launch frame.
#[tokio::test]
async fn speed_run_notification_logic_lives_while_inside_its_area() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::with(&empty, replicated());
    h.advance(100);
    h.entries();
    h.listener.outbound.sections.clear();
    let toward = Sample {
        forward: [0., 0., 1.],
        velocity: [0., 0., 20.],
        crashed: false,
    };
    // Facing away while rolling forward: the orientation decides.
    let away = Sample {
        forward: [0., 0., -1.],
        velocity: [0., 0., 20.],
        crashed: false,
    };
    h.sample(away);
    h.inside(AREA, true);
    h.advance(100);
    let entered = h.entries();
    assert_eq!(created(&entered), [AREA_LOGIC]);
    let Out::Created(notification, _) = entered[0] else {
        panic!("notification")
    };
    assert_eq!(
        field(&h, notification, 2),
        replication::entity::Initial::BoolProperty(Some(false))
    );
    h.sample(toward);
    h.advance(100);
    assert_eq!(flag_updates(&mut h, notification), [Some(true)]);
    h.advance(100);
    assert!(flag_updates(&mut h, notification).is_empty(), "no change");
    // The exit report deletes it.
    h.inside(AREA, false);
    h.advance(100);
    assert!(deleted(&h.entries()).contains(&notification));
    assert!(h.listener.players.objects().get(notification).is_none());
    // Back in, then stopped in the start box while still inside the area:
    // the launch frame deletes it and no other comes while in the mode.
    h.inside(AREA, true);
    h.advance(100);
    let again = h.entries();
    let Some(&Out::Created(notification, _)) = again
        .iter()
        .find(|o| matches!(o, Out::Created(_, asset) if *asset == AREA_LOGIC))
    else {
        panic!("notification again")
    };
    assert_eq!(
        field(&h, notification, 2),
        replication::entity::Initial::BoolProperty(Some(true))
    );
    h.sample(still());
    h.inside(START, true);
    h.advance(200);
    let gm = h.game_mode().unwrap();
    let launched = h.entries();
    let frame = launched
        .iter()
        .position(|o| *o == Out::Created(gm, (3399, 0)))
        .unwrap();
    assert!(deleted(&launched[frame..]).contains(&notification));
    h.advance(500);
    assert!(
        !created(&h.entries()).contains(&AREA_LOGIC),
        "no notification in a mode"
    );
    let modes = replicated();
    let index = modes
        .modes()
        .unwrap()
        .notification_logic(run_key(), site(AREA))
        .unwrap();
    assert_eq!(
        h.replication().scene_logic(h.participant, run_key(), index),
        None
    );
}

/// The drift main logic is created with the core's chain after the launch
/// tick's update, not a constant 0 (E1285 DC-c: 13 at creation): the core is
/// read in the launch tick; the unchanged value sends no update after.
#[tokio::test]
async fn drift_main_is_created_with_the_launch_tick_chain() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::with(&empty, replicated());
    h.advance(100);
    h.entries();
    // The core's value whenever it is read (the car slides into the corner).
    h.drift(13, 0);
    h.arm_and_enter();
    h.entries();
    let main = h.replication().logic(h.participant, 4).unwrap();
    assert_eq!(
        field(&h, main, 4),
        replication::entity::Initial::I32Property(Some(13))
    );
    h.listener.outbound.sections.clear();
    h.advance(300);
    assert!(
        updates_of(&mut h, main).is_empty(),
        "the chain was sent at the creation"
    );
}

/// NewBest at the outro against the own wall row: an empty wall reads 0.0,
/// so a first speed-run completion shows false and a first drift-corner
/// completion true; a collected repeat compares its own best. A collected
/// repeat's main logic is created with its target pending (-1 s), and the
/// own best follows in the next frame as an update of the target alone (Math
/// 32; E1285 DC-c: -1, then the own best 300 ms later); a first run's main
/// target is the authored one and never updated.
#[tokio::test]
async fn new_best_and_collected_target_follow_the_own_wall() {
    let (repository, account, empty) = crate::progression::tests::local();
    let profile = service(Arc::new(repository), account);
    let mut h = Harness::with(&empty, replicated());
    // First speed run, empty wall: authored target, NewBest false.
    let gm = h.drive_into_main();
    let main = h.replication().logic(h.participant, 3).unwrap();
    assert_eq!(
        field(&h, main, 3),
        replication::entity::Initial::FloatProperty(Some(40f32.to_bits()))
    );
    h.listener.outbound.sections.clear();
    h.inside(START, false);
    h.advance(8_000);
    assert!(
        updates_of(&mut h, main).is_empty(),
        "a first run's target is never updated"
    );
    h.checkpoint(0);
    h.advance(8_000);
    h.checkpoint(1);
    h.advance(600);
    let outro = h.replication().logic(h.participant, 5).unwrap();
    assert_eq!(
        field(&h, outro, 7),
        replication::entity::Initial::BoolProperty(Some(false)),
        "empty wall: a speed run's time is never below 0.0"
    );
    h.until_reported();
    h.entries();
    let request = h.listener.take_story().unwrap();
    let Action::Activity {
        record: Record::SpeedRun { time_ms: best },
        ..
    } = request.action
    else {
        panic!("speed-run request")
    };
    let committed = profile
        .story_for_test(&request, Timestamp(30))
        .await
        .unwrap();
    h.listener.story_committed(&request, committed).unwrap();
    assert!(h.send(&h.leave_request(gm, h.participant)));
    h.advance(100);
    h.entries();
    // The collected repeat: target -1 s at the creation, the own best next.
    h.sample(still());
    h.inside(START, true);
    h.advance(200);
    h.sample(Sample {
        forward: [0., 0., 1.],
        velocity: [0., 0., 30.],
        crashed: false,
    });
    let mut created_main = None;
    for _ in 0..45 {
        h.advance(100);
        if let Some(main) = h.replication().logic(h.participant, 3) {
            created_main = Some(main);
            break;
        }
    }
    let main = created_main.expect("the repeat's main logic");
    h.entries();
    assert_eq!(
        field(&h, main, 3),
        replication::entity::Initial::FloatProperty(Some((-1f32).to_bits()))
    );
    assert_eq!(
        field(&h, main, 4),
        replication::entity::Initial::BoolProperty(Some(true))
    );
    h.listener.outbound.sections.clear();
    h.advance(100);
    let updates = updates_of(&mut h, main);
    let [update] = updates.as_slice() else {
        panic!("one target update: {updates:?}")
    };
    let replication::Update::Entity { fields, .. } = &update.update else {
        panic!("entity update")
    };
    let changed: Vec<usize> = (0..fields.len()).filter(|&i| fields[i].is_some()).collect();
    assert_eq!(changed, [3], "the target alone");
    assert_eq!(
        fields[3],
        Some(replication::entity::Update::FloatProperty(Some(
            (best as f32 / 1000.).to_bits()
        )))
    );
    // Faster than the own best: passes and is a new best.
    h.inside(START, false);
    h.advance(6_000);
    h.checkpoint(0);
    h.advance(6_000);
    h.checkpoint(1);
    h.advance(600);
    let outro = h.replication().logic(h.participant, 5).unwrap();
    assert_eq!(
        field(&h, outro, 7),
        replication::entity::Initial::BoolProperty(Some(true))
    );
    // A first drift corner, empty wall: NewBest true.
    let mut corner = Harness::with(&empty, replicated());
    corner.advance(100);
    corner.arm_and_enter();
    corner.drift(0, 3_500);
    corner.advance(100);
    let outro = corner.replication().logic(corner.participant, 6).unwrap();
    assert_eq!(
        field(&corner, outro, 6),
        replication::entity::Initial::BoolProperty(Some(true)),
        "empty wall: a drift score above 0.0"
    );
}

/// The drift corner's collected repeat, the only official sample (E1285
/// DC-c): its main logic is created with the target pending (Math 41: I32
/// -1) and the collected flag set, and the own best follows in the next
/// frame as an update of the target alone, without resending the chain; a
/// first (uncollected) run is created with the authored target and never
/// updated.
#[tokio::test]
async fn a_collected_drift_repeat_gets_its_own_best_after_the_creation() {
    use replication::entity::{Initial, Update};
    const TARGET: usize = 5;
    const COLLECTED: usize = 6;
    let (repository, account, empty) = crate::progression::tests::local();
    let profile = service(Arc::new(repository), account);
    let mut h = Harness::with(&empty, replicated());
    h.advance(100);
    // First run: authored target, not collected, no update.
    h.drift(0, 0);
    h.arm_and_enter();
    h.entries();
    let gm = h.game_mode().unwrap();
    let main = h.replication().logic(h.participant, 4).unwrap();
    assert_eq!(field(&h, main, TARGET), Initial::I32Property(Some(3000)));
    assert_eq!(
        field(&h, main, COLLECTED),
        Initial::BoolProperty(Some(false))
    );
    h.listener.outbound.sections.clear();
    h.advance(500);
    assert!(
        updates_of(&mut h, main).is_empty(),
        "a first run's target is never updated"
    );
    h.drift(0, 3_400);
    h.until_reported();
    h.entries();
    let request = h.listener.take_story().unwrap();
    let Action::Activity {
        record: Record::DriftCorner { score: best },
        ..
    } = request.action
    else {
        panic!("drift-corner request")
    };
    let committed = profile
        .story_for_test(&request, Timestamp(30))
        .await
        .unwrap();
    h.listener.story_committed(&request, committed).unwrap();
    assert!(h.send(&h.leave_request(gm, h.participant)));
    h.drift(0, 0);
    h.inside(CORNER, false);
    h.advance(500);
    h.entries();
    // The collected repeat.
    h.arm_and_enter();
    h.entries();
    let main = h.replication().logic(h.participant, 4).unwrap();
    assert_ne!(h.game_mode(), Some(gm), "a new run");
    assert_eq!(field(&h, main, TARGET), Initial::I32Property(Some(-1)));
    assert_eq!(
        field(&h, main, COLLECTED),
        Initial::BoolProperty(Some(true))
    );
    h.listener.outbound.sections.clear();
    h.advance(100);
    let updates = updates_of(&mut h, main);
    let [update] = updates.as_slice() else {
        panic!("one target update: {updates:?}")
    };
    let replication::Update::Entity { fields, .. } = &update.update else {
        panic!("entity update")
    };
    let changed: Vec<usize> = (0..fields.len()).filter(|&i| fields[i].is_some()).collect();
    assert_eq!(changed, [TARGET], "the target alone, not the chain");
    assert_eq!(fields[TARGET], Some(Update::I32Property(Some(best))));
    h.advance(500);
    assert!(updates_of(&mut h, main).is_empty(), "sent once");
}

/// The official collected repeat (E1285 DC-c, driftcornermainstateplb id
/// 3592): its +300 ms update carries the own best (11,439) together with a
/// chain change (13 to 555), fields 4 and 5 of one update. When the chain
/// changes in the pass where the own best arrives, both go in one update,
/// not as a target update followed by a chain update.
#[tokio::test]
async fn a_collected_drift_repeat_sends_its_own_best_with_a_due_chain_change_in_one_update() {
    use replication::entity::{Initial, Update};
    const CHAIN: usize = 4;
    const TARGET: usize = 5;
    let (repository, account, empty) = crate::progression::tests::local();
    let profile = service(Arc::new(repository), account);
    let mut h = Harness::with(&empty, replicated());
    h.advance(100);
    h.drift(0, 0);
    h.arm_and_enter();
    h.entries();
    let gm = h.game_mode().unwrap();
    h.drift(0, 3_400);
    h.until_reported();
    h.entries();
    let request = h.listener.take_story().unwrap();
    let Action::Activity {
        record: Record::DriftCorner { score: best },
        ..
    } = request.action
    else {
        panic!("drift-corner request")
    };
    let committed = profile
        .story_for_test(&request, Timestamp(30))
        .await
        .unwrap();
    h.listener.story_committed(&request, committed).unwrap();
    assert!(h.send(&h.leave_request(gm, h.participant)));
    h.drift(0, 0);
    h.inside(CORNER, false);
    h.advance(500);
    h.entries();
    // The collected repeat, created with chain 13 and the target pending.
    h.drift(13, 0);
    h.arm_and_enter();
    h.entries();
    let main = h.replication().logic(h.participant, 4).unwrap();
    assert_eq!(field(&h, main, CHAIN), Initial::I32Property(Some(13)));
    assert_eq!(field(&h, main, TARGET), Initial::I32Property(Some(-1)));
    h.listener.outbound.sections.clear();
    // The chain moves on before the own best arrives, and the arrival pass
    // comes after the chain's flush interval (150 ms after the creation; the
    // official update came 300 ms after it).
    h.drift(555, 0);
    h.listener.world_ms += 50;
    h.advance(100);
    let updates = updates_of(&mut h, main);
    let [update] = updates.as_slice() else {
        panic!("one update: {updates:?}")
    };
    let replication::Update::Entity { fields, .. } = &update.update else {
        panic!("entity update")
    };
    let changed: Vec<usize> = (0..fields.len()).filter(|&i| fields[i].is_some()).collect();
    assert_eq!(changed, [CHAIN, TARGET], "the target with the chain change");
    assert_eq!(fields[CHAIN], Some(Update::I32Property(Some(555))));
    assert_eq!(fields[TARGET], Some(Update::I32Property(Some(best))));
    h.advance(500);
    assert!(updates_of(&mut h, main).is_empty(), "both sent once");
}

/// A leave or restart chosen during the speed run's 0.5 s finish hold still
/// finds the main state (its leave and restart logics live until its end):
/// the exit frame goes, and the run records nothing (no outro, REP or
/// durable request). A participant gone during the hold takes its run.
#[tokio::test]
async fn leave_or_restart_during_the_finish_hold_records_nothing() {
    let (_, _, empty) = crate::progression::tests::local();
    for restart in [false, true] {
        let mut h = Harness::with(&empty, replicated());
        h.cross_the_line();
        let gm = h.game_mode().unwrap();
        h.advance(100);
        assert!(h.choose(restart), "the choice logics live in the hold");
        h.advance(100);
        let exit = h.entries();
        let mut expected = vec![(12, 0), (2, 1), (6, 0)];
        if !restart {
            expected.push((0, 3));
        }
        expected.push((0, 1));
        assert_eq!(state_calls(&exit, gm), expected);
        h.advance(6_000);
        assert!(!created(&h.entries()).contains(&(3404, 4)), "no outro");
        assert!(h.listener.take_award().is_none());
        assert!(h.listener.story_pending.is_empty());
    }
    // Gone during the hold: no record.
    let mut gone = Harness::with(&empty, replicated());
    gone.cross_the_line();
    gone.listener.persona ^= 1;
    gone.advance(6_000);
    gone.listener.persona ^= 1;
    gone.advance(100);
    assert!(gone.listener.take_award().is_none());
    assert!(gone.listener.story_pending.is_empty());
    assert_eq!(gone.listener.activity_runs.running(gone.participant), None);
}

/// A speed run's time is the main state's lifetime on the world clock, in
/// its whole milliseconds, whatever the clock reads when the run starts: the
/// same course driven at 64 clock readings 50 ms apart records the same
/// time. The last crossing lies 30 ms before its processing (official
/// crossings all lie before theirs, E1285 SR-a..d), so the finish hold ends
/// on the tick 500 ms after the processing at every reading.
///
/// Story case won-speed-run-repeat, 8 December 2026: the equal second pass
/// began 50 ms later on the clock than in earlier builds and recorded
/// 20,550 ms against the first pass's 20,549 for the same course, so it
/// missed the own best by the clock's quotient rounding and was not counted.
// Spec: ACT-SPD-001
#[test]
fn a_speed_run_time_is_the_same_whole_milliseconds_at_any_clock_reading() {
    let (_, _, empty) = crate::progression::tests::local();
    const LEG: u64 = 8_000;
    let mut times = BTreeMap::new();
    for reading in 0..64_u64 {
        let mut h = Harness::new(&empty);
        h.listener.world_ms += 50 * reading;
        h.advance(100);
        h.sample(still());
        h.inside(START, true);
        // The launch logic first, the launch on its next check: the
        // countdown starts 200 ms from here and ends 4 s later.
        h.advance(200);
        let launched = h.listener.world_ms;
        assert_eq!(
            h.listener.activity_runs.running(h.participant),
            Some(run_key())
        );
        h.sample(Sample {
            forward: [0., 0., 1.],
            velocity: [0., 0., 30.],
            crashed: false,
        });
        h.advance(4_100);
        h.inside(START, false);
        h.advance(LEG);
        h.checkpoint(0);
        h.advance(LEG);
        let crossing = h.seconds() - 0.03;
        h.listener
            .activity_runs
            .queue_checkpoint(CAR, site(CHECKPOINTS[1]), crossing);
        let processed = h.listener.world_ms;
        h.advance(600);
        h.advance(5_100);
        let request = h.listener.take_story().unwrap();
        let Action::Activity {
            record: Record::SpeedRun { time_ms },
            ..
        } = request.action
        else {
            panic!("speed-run record")
        };
        // From the countdown's end to the tick that ends the finish hold.
        let lifetime = (processed + 500) - (launched + 4_000);
        assert_eq!(lifetime, 100 + 2 * LEG + 500);
        times.insert(reading, u64::from(time_ms));
    }
    let wrong: BTreeMap<_, _> = times
        .iter()
        .filter(|&(_, &time)| time != 100 + 2 * LEG + 500)
        .collect();
    assert!(wrong.is_empty(), "clock reading -> time: {wrong:?}");
}

// Executes: ACT-SPD-001
// Spec: ACT-SPD-001
#[test]
fn executes_act_spd_001() {
    crate::feature_steps::example(
        include_str!("../../../../../../specs/activities/speed-runs.feature"),
        "ACT-SPD-001",
        &[
            "Given the driver starts an uncollected speed run from its start area",
            "When the driver completes the checkpoints before the target time",
            "Then the server credits the event REP, records the time and announces the first completion once",
            "Then a slower repeat earns nothing while a faster repeat improves the saved best",
            "Then reopening the save restores one completed activity and its best time",
        ],
        a_speed_run_result_is_durable_once_and_restored_after_a_restart,
    );
}

// Executes: ACT-SPD-002
// Spec: ACT-SPD-002
#[test]
fn executes_act_spd_002() {
    crate::feature_steps::example(
        include_str!("../../../../../../specs/activities/speed-runs.feature"),
        "ACT-SPD-002",
        &[
            "Given the driver is in a speed run with a minimum speed and a deadline to reach it",
            "When the countdown ends and the driver stays stopped past that deadline",
            "Then the server disables the route, ends the run and records no result",
        ],
        blocked_participants_and_disqualified_runs_record_nothing,
    );
}

// Executes: ACT-DRF-001
// Spec: ACT-DRF-001
#[test]
fn executes_act_drf_001() {
    crate::feature_steps::example(
        include_str!("../../../../../../specs/activities/drift-corners.feature"),
        "ACT-DRF-001",
        &[
            "Given the driver enters a drift corner through its approach gate",
            "When the driver banks a drift chain equal to or above the target",
            "Then the driver earns event REP and the server saves the corner as completed with that score",
            "When a driver leaves the corner with a score below the target",
            "Then the server records no result and gives no award for that attempt",
        ],
        a_drift_corner_records_a_banked_score_at_or_above_its_target,
    );
}

// Executes: ACT-DRF-002
// Spec: ACT-DRF-002
#[test]
fn executes_act_drf_002() {
    crate::feature_steps::example(
        include_str!("../../../../../../specs/activities/drift-corners.feature"),
        "ACT-DRF-002",
        &[
            "Given the drift corner is running and the driver's game is reporting collisions",
            "When the driver's game reports a collision to the running drift corner",
            "Then the server tells the driver they are disqualified once and ends the attempt without saving a result",
        ],
        a_drift_corner_collision_report_disqualifies_and_the_mode_is_removed,
    );
}
