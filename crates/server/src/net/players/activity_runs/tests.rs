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
        let launch = self.advance(100);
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
        finish.extend(self.advance(100));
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
    let root = std::env::temp_dir().join(format!(
        "afterhours-activities-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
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
    assert!((15_900..=16_400).contains(&time_ms), "{time_ms}");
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
    let launch = h.advance(100);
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
    h.drift(0, 3_400);
    h.advance(100);
    assert_eq!(h.listener.take_award().unwrap().credit.total, 500);
    let outro = h.advance(5_100);
    assert_eq!(h.calls(&outro), [(GATE_FLAG, 0)]);
    let request = h.listener.take_story().unwrap();
    assert!(matches!(
        request.action,
        Action::Activity {
            key,
            record: Record::DriftCorner { score: 3_400 },
            ..
        } if key == corner_key()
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
    // Below the target, leaving the corner while drifting: no result.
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
/// and banks a slide like the stand-alone scorer when it walks alone. The
/// idle world clock runs its first walk at the start time, one tick before
/// the stand-alone scorer's first, so the walked chain may hold one more
/// loop increment (107 or 108 points). A pass-0 value its walk resets in
/// the same tick is not a bank.
#[test]
fn installed_drift_core_runs_in_the_world_scoring_walk() {
    let Some(dir) = std::env::var_os("AFTERHOURS_GAME_DIR") else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR is not set");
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
        let drift = listener
            .hosted_drift(&mut state, score, 7, Some(vehicle), now)
            .unwrap();
        listener.advance_scoring(now_ms).unwrap();
        reference = alone.step(score, 7, Some(vehicle), now).unwrap();
        peak = peak.max(drift.chain);
        reference_peak = reference_peak.max(reference.chain);
    }
    // Drain the last ticks' outputs.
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

/// The constructed activities with their replicated compositions on the
/// test scene (`activities::replication::tests` shapes).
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
    for layout in std::iter::once(&mut corner.game_mode.layout)
        .chain(corner.logics.iter_mut().map(|l| &mut l.layout))
    {
        layout.asset.bundle = 8;
    }
    content().with_modes(Modes::new(vec![speed_run_mode(run_key(), place(32)), corner]).unwrap())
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
}
impl Harness {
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
            for call in calls {
                out.push(match call {
                    HostRpc::GameMode(c) => match c.arguments {
                        Arguments::Progress { passed, next, .. } => Out::Progress(passed, next),
                        _ => Out::Call(c.target, c.selector, c.method, c.reference),
                    },
                    HostRpc::Event(f) => Out::Fire(f.target.ghost, f.target.entity, f.event),
                    HostRpc::Query(q) => Out::Begin(q.entity),
                    other => panic!("call kind {other:?}"),
                });
            }
        }
        out
    }
    fn game_mode(&self) -> Option<u16> {
        self.listener
            .activity_runs
            .replication()
            .game_mode(self.participant)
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

/// A speed run replicated start to finish on the event path: the launch
/// logic presents the wrong-direction flag while the car faces away; the
/// launch creates the game mode with the participant in the countdown, the
/// launcher's call and the root's OnStarted row, then the countdown and
/// leave logics; each state change calls the states and swaps their
/// logics; checkpoints report progress; a first completion's outro takes
/// the screenshot; the release waits for the client's leave, after which
/// everything is deleted. Another participant's leave is not this run's.
#[tokio::test]
async fn a_speed_run_is_replicated_on_the_event_path() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::with(&empty, replicated());
    h.advance(100);
    h.entries();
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
    // Facing the course: launch.
    h.sample(still());
    h.advance(100);
    // The flag clears on the replication queue, ahead of the entries.
    assert!(
        h.listener
            .outbound
            .sections
            .iter()
            .any(|s| s.records.iter().any(|r| r.id == launch))
    );
    h.listener.outbound.sections.clear();
    let launched = h.entries();
    let gm = h.game_mode().unwrap();
    assert_eq!(launched[0], Out::Created(gm, (3399, 0)));
    let world = h.listener.players.objects();
    let launcher = world.scene_endpoint(SCENE, 32).unwrap();
    assert_eq!(launched[1], Out::Call(launcher.0, launcher.1, 4, Some(gm)));
    assert_eq!(launched[2], Out::Fire(gm, 1, 2));
    // Countdown, leave and restart logics, then the launch logic goes and
    // the done-set logic comes.
    assert_eq!(
        created(&launched),
        [(3399, 0), (3404, 9), (3404, 10), (3404, 8), (3404, 6)]
    );
    assert!(launched.contains(&Out::Deleted(vec![launch])));
    // The countdown holds the car: its scripted-input goal on the Actor,
    // controls in the native order throttle, steering, brake, handbrake.
    let goals = h.listener.activity_runs.replication().goals(h.participant);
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
    let countdown = h
        .listener
        .activity_runs
        .replication()
        .logic(h.participant, 2)
        .unwrap();
    // The countdown's end: countdown left, waypoints entered, the countdown
    // logic swapped for the main logic, whose collision query begins.
    h.sample(Sample {
        forward: [0., 0., 1.],
        velocity: [0., 0., 30.],
        crashed: false,
    });
    h.advance(4_100);
    let started = h.entries();
    // Countdown left, waypoints entered, then the DNF deadline (selector 11).
    assert_eq!(state_calls(&started, gm), [(1, 1), (2, 0), (11, 0)]);
    assert!(started.contains(&Out::Deleted(vec![countdown])));
    // The countdown's end releases the car.
    assert!(started.contains(&Out::Deleted(goals.clone())));
    assert!(h.listener.players.objects().get(*goal).is_none());
    assert_eq!(created(&started), [(3404, 0)]);
    let main = h
        .listener
        .activity_runs
        .replication()
        .logic(h.participant, 3)
        .unwrap();
    assert!(started.contains(&Out::Begin(main)));
    // Checkpoints: progress, then the finish into the outro.
    h.inside(START, false);
    h.advance(8_000);
    h.checkpoint(0);
    h.advance(100);
    let first = h.entries();
    assert!(first.contains(&Out::Progress(0, 1)));
    // Each crossing renews the DNF deadline.
    assert_eq!(state_calls(&first, gm), [(11, 0)]);
    h.advance(8_000);
    h.checkpoint(1);
    h.advance(100);
    let finished = h.entries();
    assert!(finished.contains(&Out::Progress(1, 0)));
    assert_eq!(state_calls(&finished, gm), [(11, 0), (2, 1), (3, 0)]);
    assert!(finished.contains(&Out::Deleted(vec![main])));
    assert_eq!(created(&finished), [(3404, 4)]);
    let outro = h
        .listener
        .activity_runs
        .replication()
        .logic(h.participant, 5)
        .unwrap();
    assert!(
        finished.contains(&Out::Fire(outro, 1, 22)),
        "first completion"
    );
    // The outro's end: reporting, final, and the root's release.
    h.advance(5_100);
    let ended = h.entries();
    assert_eq!(
        state_calls(&ended, gm),
        [(3, 1), (5, 0), (5, 1), (6, 0), (0, 1)]
    );
    assert!(ended.contains(&Out::Deleted(vec![outro])));
    // Another participant's leave is not this run's; this one's ends it.
    let leave = |participant: u16| client_call(&[gm, participant], 0, 0, &[(0, 7)]);
    let other = leave(h.participant + 1);
    assert!(
        h.listener
            .activity_mode_input(&h.listener.players, other.span())
            .unwrap()
            .is_none()
    );
    let own = leave(h.participant);
    let input = h
        .listener
        .activity_mode_input(&h.listener.players, own.span())
        .unwrap()
        .unwrap();
    h.listener.activity_runs.queue_mode_input(input);
    h.advance(100);
    let left = h.entries();
    assert_eq!(state_calls(&left, gm), [(0, 4), (7, 0), (6, 1)]);
    let Some(Out::Deleted(gone)) = left.last() else {
        panic!("deletion")
    };
    assert!(gone.contains(&gm));
    assert!(h.listener.players.objects().get(gm).is_none());
    assert_eq!(h.game_mode(), None);
}

/// A drift corner replicated with its main logic's collision query: the
/// client's collision report disqualifies the run (the content's
/// OnCollision transition), the disqualified state's logic replaces the
/// main one, and without a leave request the released game mode is removed
/// after the fallback.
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
    // the armed-set logic; the main state is the initial one: its logic
    // comes with the mode.
    let assets = created(&launched);
    assert_eq!(&assets[..2], [(3404, 5), (3404, 4)]);
    let at = assets.iter().position(|a| *a == (3399, 0)).unwrap();
    assert_eq!(assets[at + 1..at + 3], [(3404, 1), (3404, 10)]);
    let main = h
        .listener
        .activity_runs
        .replication()
        .logic(h.participant, 4)
        .unwrap();
    assert!(launched.contains(&Out::Begin(main)));
    // The running chain reaches the main logic's synchronized value.
    h.listener.outbound.sections.clear();
    h.drift(1_800, 0);
    h.advance(200);
    let chain = h
        .listener
        .outbound
        .sections
        .iter()
        .flat_map(|s| &s.records)
        .filter(|r| r.id == main)
        .count();
    assert_eq!(chain, 1, "one update for one change");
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
    let selector = {
        let Some(replication::Initial::Entity { fields, .. }) =
            h.listener.players.objects().get(main).map(|o| &o.initial)
        else {
            panic!("main logic")
        };
        let replication::entity::Initial::RpcBool { rpc, .. } = &fields[2] else {
            panic!("query")
        };
        rpc.selector
    };
    let report = client_call(&[main, 0], selector, 0, &[(7, 32), (0, 7)]);
    let input = h
        .listener
        .activity_mode_input(&h.listener.players, report.span())
        .unwrap()
        .unwrap();
    h.listener.activity_runs.queue_mode_input(input);
    h.advance(100);
    let disqualified = h.entries();
    assert_eq!(state_calls(&disqualified, gm), [(2, 1), (6, 0)]);
    assert!(disqualified.contains(&Out::Deleted(vec![main])));
    assert!(created(&disqualified).contains(&(3404, 3)));
    // The disqualified state's end: final and the release; no leave comes.
    h.advance(2_100);
    let ended = h.entries();
    assert_eq!(state_calls(&ended, gm), [(6, 1), (1, 0), (0, 1)]);
    h.advance(9_000);
    assert!(h.listener.players.objects().get(gm).is_some());
    h.advance(1_100);
    let removed = h.entries();
    assert_eq!(state_calls(&removed, gm), [(0, 4), (3, 0), (1, 1)]);
    assert!(h.listener.players.objects().get(gm).is_none());
    assert!(h.listener.story_pending.is_empty());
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
        let Some(ghost) = self
            .listener
            .activity_runs
            .replication()
            .logic(self.participant, index)
        else {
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
        self.advance(100);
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
/// abandon does: DNF-triggered (selector 12), waypoints left, Final, the
/// root's abandon and release, the participant's logics deleted at once,
/// no result; a repeated choice changes nothing; the client's leave then
/// takes the abandoned departure order (root 7, Final 1, root state 0,
/// root 4). The restart choice takes the same path without the abandon.
#[tokio::test]
async fn in_run_choices_end_the_run_through_the_event_exit() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::with(&empty, replicated());
    let gm = h.drive_into_main();
    let main = h
        .listener
        .activity_runs
        .replication()
        .logic(h.participant, 3)
        .unwrap();
    assert!(h.choose(false));
    h.advance(100);
    let left = h.entries();
    assert_eq!(
        state_calls(&left, gm),
        [(12, 0), (2, 1), (6, 0), (0, 3), (0, 1)]
    );
    let Some(Out::Deleted(gone)) = left.iter().find(|o| matches!(o, Out::Deleted(_))) else {
        panic!("logics deleted")
    };
    assert!(gone.contains(&main));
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
    let leave = client_call(&[gm, h.participant], 0, 0, &[(0, 7)]);
    let input = h
        .listener
        .activity_mode_input(&h.listener.players, leave.span())
        .unwrap()
        .unwrap();
    h.listener.activity_runs.queue_mode_input(input);
    h.advance(100);
    assert_eq!(
        state_calls(&h.entries(), gm),
        [(0, 7), (6, 1), (7, 0), (0, 4)]
    );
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
/// activity runs again after the released mode goes, and a participant
/// the connection no longer owns takes its replicated objects with it.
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
    // Without the client's leave the released mode goes after the fallback;
    // the activity runs again (a repeat), then the connection no longer
    // owns the participant (its departure): its objects go with it.
    h.inside(START, false);
    h.advance(10_100);
    assert!(h.listener.players.objects().get(gm).is_none());
    let again = h.drive_into_main();
    assert_ne!(again, gm);
    h.listener.persona ^= 1;
    h.advance(100);
    assert!(h.listener.players.objects().get(again).is_none());
    assert_eq!(h.game_mode(), None);
}

/// A committed first completion spawns the instance's screenshot logic
/// (the persistence's `OnSet` sets its spawner's predicate) for the 0.5 s
/// its own delay keeps it; a run that records nothing spawns none.
#[tokio::test]
async fn a_committed_completion_spawns_the_screenshot_logic_for_half_a_second() {
    let (repository, account, empty) = crate::progression::tests::local();
    let profile = service(Arc::new(repository), account);
    let mut h = Harness::with(&empty, replicated());
    h.drive_into_main();
    h.inside(START, false);
    h.advance(8_000);
    h.checkpoint(0);
    h.advance(8_000);
    h.checkpoint(1);
    h.advance(5_200);
    // The replicated output goes first (the worker waits for it).
    h.entries();
    h.listener.outbound.sections.clear();
    let request = h.listener.take_story().unwrap();
    let screenshot = |h: &Harness| {
        h.listener
            .activity_runs
            .replication()
            .screenshot(h.participant, run_key())
    };
    h.advance(100);
    assert_eq!(screenshot(&h), None, "nothing before the commit");
    let committed = profile
        .story_for_test(&request, Timestamp(20))
        .await
        .unwrap();
    h.listener.story_committed(&request, committed).unwrap();
    h.entries();
    h.advance(100);
    let ghost = screenshot(&h).unwrap();
    let Some(replication::Initial::Entity { prefix, .. }) =
        h.listener.players.objects().get(ghost).map(|o| &o.initial)
    else {
        panic!("screenshot logic")
    };
    assert_eq!((prefix.asset.type_id, prefix.asset.local_index), (3404, 3));
    assert_eq!(
        prefix.blueprint,
        h.listener.players.objects().scene(SCENE).unwrap()
    );
    h.advance(300);
    assert!(h.listener.players.objects().get(ghost).is_some());
    h.advance(300);
    assert!(h.listener.players.objects().get(ghost).is_none());
    assert_eq!(screenshot(&h), None);
}

/// Each replicated entry's calls go on the wire ahead of its section
/// (`Host::queue_replication_after`), so a call may only name objects created
/// by an earlier entry. The launch's launcher call and started event name
/// the new game mode, and a logic's collision query names the logic: the
/// session refused them ("entry transition", UnknownObject) and stopped the
/// world on the installed game (restart lane, 2026-11-03).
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
