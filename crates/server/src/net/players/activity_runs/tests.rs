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
                .with_activities(content()),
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
        self.listener.pending_rpcs.drain(..).collect()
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
    };
    crate::collectibles::Content::new(nfs_content::collectibles::Content {
        spots: vec![
            spot(Spot::Vista, "Vista_901", 80, VISTA_PROMPT),
            spot(Spot::DonorCar, "DonorCar_901", 84, DONOR_PROMPT),
        ],
        counters: vec![],
        donut: None,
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
/// cinematic game mode reports, 2 s after its participant logic starts; a
/// donor car's at the first update of its updateable state. Other methods,
/// other participants and other serializers are not accepts.
#[tokio::test]
async fn cinematic_prompts_complete_their_spots_on_the_authored_schedule() {
    let (_, _, empty) = crate::progression::tests::local();
    let mut h = Harness::new(&empty);
    let progression = (**h.listener.progression.as_ref().unwrap())
        .clone()
        .with_collectibles(spots())
        .with_activities(content().with_cinematic(
            nfs_content::events::activities::CinematicRules { result_seconds: 2. },
        ));
    h.listener.progression = Some(Arc::new(progression));
    h.advance(100);
    let participant = h.participant;
    for (serializer, who, method) in [
        (VISTA_PROMPT, participant, 1),
        (VISTA_PROMPT, participant + 1, 0),
        (VISTA_PROMPT + 1, participant, 0),
    ] {
        let call = prompt_call(&h, serializer, who, method);
        assert_eq!(
            h.listener
                .cinematic_prompt(&h.listener.players, call.span())
                .unwrap(),
            None
        );
    }
    let vista = nfs_content::collectibles::key("Vista_901");
    let call = prompt_call(&h, VISTA_PROMPT, participant, 0);
    let accept = h
        .listener
        .cinematic_prompt(&h.listener.players, call.span())
        .unwrap();
    assert_eq!(accept, Some((participant, vista)));
    h.listener.activity_runs.queue_prompt(participant, vista);
    h.advance(1_900);
    assert!(h.listener.story_pending.is_empty());
    h.advance(200);
    let request = h.listener.take_story().unwrap();
    assert_eq!(request.action, Action::Collect { key: vista });
    // A repeated accept while the first is in flight queues nothing more.
    h.listener.activity_runs.queue_prompt(participant, vista);
    h.advance(2_100);
    assert!(h.listener.story_pending.is_empty());
    // The donor car's result follows at its state's first update.
    let donor = nfs_content::collectibles::key("DonorCar_901");
    let call = prompt_call(&h, DONOR_PROMPT, participant, 0);
    assert_eq!(
        h.listener
            .cinematic_prompt(&h.listener.players, call.span())
            .unwrap(),
        Some((participant, donor))
    );
    h.listener.activity_runs.queue_prompt(participant, donor);
    h.advance(100);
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
