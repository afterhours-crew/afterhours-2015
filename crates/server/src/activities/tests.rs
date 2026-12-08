// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_content::events::activities::{Counter, Gate};
use nfs_protocol::world::rpc::Serial;
use nfs_world::replication::{
    players::Players,
    sublevel::{self, Kind as SceneKind, Profile},
};

pub(crate) const RUNS: u32 = 919_587_157;
pub(crate) const CORNERS: u32 = 1_945_314_833;
pub(crate) const RUN_FAMILY: u32 = 2_407_931_356;
pub(crate) const CORNER_FAMILY: u32 = 2_458_839_352;

fn at(scene_key: u32, serializer: usize) -> Endpoint {
    Endpoint {
        scene_key,
        serializer,
    }
}
const IDENTITY: [[f32; 3]; 4] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0., 0., 0.]];

/// A speed run facing +z with three checkpoints and a 40 s target, and a
/// drift corner with two gates facing +x and a 3000 target (constructed).
pub(crate) fn activities() -> nfs_content::events::activities::Content {
    nfs_content::events::activities::Content {
        activities: vec![
            Activity {
                family: Family::SpeedRun,
                id: "SpeedRun_901".into(),
                key: nfs_content::collectibles::key("SpeedRun_901"),
                volume: at(RUNS, 1),
                collected: at(RUNS, 2),
                launcher: at(RUNS, 3),
                event: "gameplay/gamemodes/speedrun_901".into(),
                categories: BTreeSet::from([11, 12]),
                start: Some(IDENTITY),
                facing_degrees: Some(45.),
                target_seconds: Some(40.),
                checkpoints: vec![at(RUNS, 4), at(RUNS, 5), at(RUNS, 6)],
                checkpoint_points: vec![[0., 0., 100.], [0., 0., 200.], [0., 0., 300.]],
                gates: vec![],
                target_score: None,
                event_rep: 500,
                // The approach area before the start box, facing +z.
                notification: Some(Gate {
                    volume: at(RUNS, 7),
                    direction: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0., 0., -50.]],
                    facing_degrees: 45.,
                }),
            },
            Activity {
                family: Family::DriftCorner,
                id: "DriftCorner_901".into(),
                key: nfs_content::collectibles::key("DriftCorner_901"),
                volume: at(CORNERS, 1),
                collected: at(CORNERS, 2),
                launcher: at(CORNERS, 3),
                event: "gameplay/gamemodes/driftcorner_901".into(),
                categories: BTreeSet::from([11, 13]),
                start: None,
                facing_degrees: None,
                target_seconds: None,
                checkpoints: vec![],
                checkpoint_points: vec![],
                gates: vec![
                    Gate {
                        volume: at(CORNERS, 4),
                        direction: [[0., 0., -1.], [0., 1., 0.], [1., 0., 0.], [0., 0., 0.]],
                        facing_degrees: 45.,
                    },
                    Gate {
                        volume: at(CORNERS, 5),
                        direction: [[0., 0., -1.], [0., 1., 0.], [1., 0., 0.], [0., 0., 0.]],
                        facing_degrees: 45.,
                    },
                ],
                target_score: Some(3000),
                event_rep: 500,
                notification: None,
            },
        ],
        counters: vec![
            Counter {
                family: Family::SpeedRun,
                endpoint: at(RUN_FAMILY, 2),
            },
            Counter {
                family: Family::DriftCorner,
                endpoint: at(CORNER_FAMILY, 2),
            },
        ],
        speed_run: Some(SpeedRunRules {
            stopped_speed_squared: 0.001,
            check_seconds: 0.01,
            countdown_seconds: 4.,
            minimum_speed: 27.,
            reach_seconds: 10.,
            below_seconds: 6.,
            outro_seconds: 5.,
            ending: Ending {
                disqualified_seconds: 2.,
                crash_pause_seconds: 4.,
            },
        }),
        drift_corner: Some(DriftCornerRules {
            armed_seconds: 10.,
            launch_seconds: 0.01,
            stopped_speed_squared: 0.0001,
            outro_seconds: 5.,
            ending: Ending {
                disqualified_seconds: 2.,
                crash_pause_seconds: 4.,
            },
        }),
    }
}
pub(crate) fn content() -> Content {
    Content::new(activities()).unwrap()
}
fn run_key() -> u32 {
    nfs_content::collectibles::key("SpeedRun_901")
}
fn corner_key() -> u32 {
    nfs_content::collectibles::key("DriftCorner_901")
}

fn still(forward: [f32; 3]) -> Sample {
    Sample {
        forward,
        velocity: [0.; 3],
        crashed: false,
    }
}
fn moving(speed: f32) -> Sample {
    Sample {
        forward: [0., 0., 1.],
        velocity: [0., 0., speed],
        crashed: false,
    }
}

/// A driver for one participant: the launch volumes it is in, its sample,
/// its account standing and drift values, on a 1/30 s clock.
struct Driver {
    content: Content,
    runs: Runs,
    participant: u16,
    now: f64,
    /// The clock's count of whole milliseconds, on a millisecond clock
    /// (`on_a_millisecond_clock`): a tick is then 50 ms and `now` the
    /// count over 1000, as the world loop gives them.
    now_ms: Option<u64>,
    inside: BTreeSet<Endpoint>,
    sample: Option<Sample>,
    blocked: bool,
    standing: Standing,
    drift: Option<Drift>,
    events: Vec<Event>,
}
impl Driver {
    fn new(participant: u16) -> Self {
        Self {
            content: content(),
            runs: Runs::default(),
            participant,
            now: 100.,
            now_ms: None,
            inside: BTreeSet::new(),
            sample: Some(still([0., 0., 1.])),
            blocked: false,
            standing: Standing::default(),
            drift: None,
            events: vec![],
        }
    }
    /// A driver on the world loop's kind of clock: whole milliseconds, a
    /// tick every 50 ms, starting at `ms`.
    fn on_a_millisecond_clock(participant: u16, ms: u64) -> Self {
        Self {
            now: ms as f64 / 1000.,
            now_ms: Some(ms),
            ..Self::new(participant)
        }
    }
    fn tick(&mut self) -> Vec<Event> {
        match &mut self.now_ms {
            Some(ms) => {
                *ms += 50;
                self.now = *ms as f64 / 1000.;
            }
            None => self.now += 1. / 30.,
        }
        let inside = self.inside.clone();
        let standing = self.standing;
        let events = self
            .runs
            .tick(
                &self.content,
                self.participant,
                Tick {
                    now: self.now,
                    now_ms: self.now_ms,
                    sample: self.sample,
                    blocked: self.blocked,
                    inside: &|e| inside.contains(&e),
                    standing: &|_| standing,
                    drift: self.drift,
                },
            )
            .unwrap();
        self.events.extend(events.iter().copied());
        events
    }
    fn run_for(&mut self, seconds: f64) -> Vec<Event> {
        let until = self.now + seconds;
        let mut out = vec![];
        while self.now < until {
            out.extend(self.tick());
        }
        out
    }
    fn cross(&mut self, volume: Endpoint, inside: bool) -> Vec<Event> {
        if inside {
            self.inside.insert(volume);
        } else {
            self.inside.remove(&volume);
        }
        let events = self
            .runs
            .crossing(
                &self.content,
                self.participant,
                volume,
                inside,
                self.now,
                self.sample,
            )
            .unwrap();
        self.events.extend(events.iter().copied());
        events
    }
    fn checkpoint(&mut self, serializer: usize) -> Vec<Event> {
        let events = self
            .runs
            .checkpoint(
                &self.content,
                self.participant,
                at(RUNS, serializer),
                self.now,
                self.now,
            )
            .unwrap();
        self.events.extend(events.iter().copied());
        events
    }
    /// Launch the speed run and drive it to its finish at `speed`, one
    /// checkpoint every `leg` seconds, through the finish hold into the
    /// outro.
    fn speed_run(&mut self, speed: f32, leg: f64) {
        self.drive_to_the_line(speed, leg);
        let crossed = self.now;
        while !self.finished() {
            assert!(self.now < crossed + FINISH_HOLD_S + 0.1, "no finish");
            self.tick();
        }
    }
    /// The speed run up to its last crossing (reported at `now`).
    fn drive_to_the_line(&mut self, speed: f32, leg: f64) {
        self.cross(at(RUNS, 1), true);
        // The launch logic exists first; its check launches a tick later.
        assert!(self.tick().is_empty());
        assert_eq!(self.tick(), [Event::Launched { key: run_key() }]);
        self.sample = Some(moving(0.));
        let started = self.run_for(4.1);
        assert_eq!(started, [Event::Started { key: run_key() }]);
        self.sample = Some(moving(speed));
        self.cross(at(RUNS, 1), false);
        for serializer in 4..=6 {
            self.run_for(leg);
            self.checkpoint(serializer);
        }
    }
    fn finished(&self) -> bool {
        self.events
            .iter()
            .any(|e| matches!(e, Event::Finished { .. }))
    }
    /// The main state's init time.
    fn since(&self) -> f64 {
        match self.runs.view(&self.content, self.participant) {
            Some(View::Main { since, .. }) => since,
            other => panic!("main state: {other:?}"),
        }
    }
    /// The last checkpoint's crossing at `seconds`.
    fn cross_the_line_at(&mut self, seconds: f64) -> Vec<Event> {
        let events = self
            .runs
            .checkpoint(
                &self.content,
                self.participant,
                at(RUNS, 6),
                seconds,
                self.now,
            )
            .unwrap();
        self.events.extend(events.iter().copied());
        events
    }
}

#[test]
fn a_standing_start_facing_the_course_launches_and_a_wrong_way_start_warns() {
    let mut driver = Driver::new(5);
    // Rolling through the start box launches nothing.
    driver.sample = Some(moving(5.));
    driver.cross(at(RUNS, 1), true);
    assert!(driver.run_for(1.).is_empty());
    // Stopped facing sideways (90 degrees): the wrong-direction flag only.
    driver.sample = Some(still([1., 0., 0.]));
    assert_eq!(
        driver.tick(),
        [Event::WrongDirection {
            key: run_key(),
            on: true
        }]
    );
    assert!(driver.run_for(1.).is_empty());
    // Turned within 45 degrees: the flag clears and the run launches.
    driver.sample = Some(still([0.5, 0., 0.9]));
    assert_eq!(
        driver.tick(),
        [
            Event::WrongDirection {
                key: run_key(),
                on: false
            },
            Event::Launched { key: run_key() }
        ]
    );
    assert_eq!(driver.runs.running(5), Some(run_key()));
    assert!(facing([0., 0., 1.], [1., 0., 1.0001], 45.));
    assert!(!facing([0., 0., 1.], [1., 0., 0.999], 45.));
    assert!(!facing([0., 0., 1.], [0., 0., 0.], 45.));
}

/// The launch logic is spawned for the launch set's members and checks on
/// its own delay, so a car arriving stopped and facing launches on a check
/// after the tick it joined the set (E1285: the logic existed 297–1,507 ms
/// before each official launch); leaving the box or being blocked restarts
/// the wait.
#[test]
fn a_speed_run_launches_on_the_check_after_joining_its_launch_set() {
    let mut driver = Driver::new(5);
    driver.cross(at(RUNS, 1), true);
    assert!(driver.tick().is_empty());
    assert_eq!(driver.runs.running(5), None);
    driver.cross(at(RUNS, 1), false);
    driver.cross(at(RUNS, 1), true);
    assert!(driver.tick().is_empty(), "the wait restarts on re-entry");
    driver.blocked = true;
    assert!(driver.tick().is_empty());
    driver.blocked = false;
    assert!(driver.tick().is_empty(), "the wait restarts after a block");
    assert_eq!(driver.tick(), [Event::Launched { key: run_key() }]);
}

/// The gate's facing test runs while the car is inside the gate, not only
/// at its entry (E1285 DC-e: the add-to-set logic came 2.5 s after the
/// gate's notification, without a new entry): turning to face it arms the
/// corner, turning away leaves the gate's set and starts the armed time.
#[test]
fn a_gate_arms_while_the_car_faces_it_inside() {
    let mut driver = Driver::new(5);
    let away = Sample {
        forward: [-1., 0., 0.],
        velocity: [-20., 0., 0.],
        crashed: false,
    };
    let toward = Sample {
        forward: [1., 0., 0.],
        velocity: [20., 0., 0.],
        crashed: false,
    };
    driver.sample = Some(away);
    driver.cross(at(CORNERS, 4), true);
    driver.run_for(0.5);
    let sets = |d: &Driver| d.runs.sets(&d.content, 5, corner_key(), d.now);
    assert!(!sets(&driver).gated && !sets(&driver).armed);
    driver.sample = Some(toward);
    driver.tick();
    assert!(sets(&driver).gated && sets(&driver).armed);
    driver.sample = Some(away);
    driver.tick();
    assert!(!sets(&driver).gated, "facing away leaves the set");
    assert!(sets(&driver).armed, "the armed time runs from there");
    driver.cross(at(CORNERS, 4), false);
    driver.run_for(1.);
    driver.cross(at(CORNERS, 1), true);
    assert_eq!(driver.run_for(0.1), [Event::Launched { key: corner_key() }]);
}

#[test]
fn a_blocked_or_done_participant_does_not_launch_until_it_leaves_the_box() {
    let mut driver = Driver::new(5);
    driver.blocked = true;
    driver.cross(at(RUNS, 1), true);
    assert!(driver.run_for(1.).is_empty());
    driver.blocked = false;
    assert!(driver.tick().is_empty());
    assert_eq!(driver.tick(), [Event::Launched { key: run_key() }]);
    // Disqualified for never reaching the minimum speed, still in the box.
    driver.run_for(4.1 + 10.1);
    driver.run_for(2.1);
    assert!(driver.events.contains(&Event::Ended { key: run_key() }));
    assert_eq!(driver.runs.running(5), None);
    // Done until the box is left: no relaunch while still stopped inside.
    driver.sample = Some(still([0., 0., 1.]));
    assert!(driver.run_for(1.).is_empty());
    driver.cross(at(RUNS, 1), false);
    driver.cross(at(RUNS, 1), true);
    assert!(driver.tick().is_empty());
    assert_eq!(driver.tick(), [Event::Launched { key: run_key() }]);
}

#[test]
fn a_speed_run_inside_its_target_runs_countdown_route_outro_and_reports() {
    let mut driver = Driver::new(5);
    driver.speed_run(40., 8.);
    let finish = driver
        .events
        .iter()
        .find_map(|e| match e {
            Event::Finished { record, .. } => Some(*record),
            _ => None,
        })
        .unwrap();
    let Record::SpeedRun { time_ms } = finish else {
        panic!("speed-run record")
    };
    // Three 8 s legs after the countdown's end, plus the tick overshoots,
    // plus the finish hold: the main state's lifetime.
    assert!((24_500..=24_850).contains(&time_ms), "{time_ms}");
    assert!(driver.run_for(4.9).is_empty());
    assert_eq!(
        driver.run_for(0.2),
        [
            Event::Completed {
                key: run_key(),
                record: finish
            },
            Event::Ended { key: run_key() }
        ]
    );
    let passed: Vec<_> = driver
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Checkpoint { passed, .. } => Some(*passed),
            _ => None,
        })
        .collect();
    assert_eq!(passed, [1, 2, 3]);
}

/// Ticks from the main state's start to each checkpoint's crossing.
const LEGS: [u32; 3] = [104, 104, 103];
/// The course of `timed_on_a_millisecond_clock`: the legs and the hold.
const COURSE_MS: u32 = (104 + 104 + 103 + 10) * 50;

/// One speed run on a millisecond clock that reads `start_ms` before the
/// launch: a tick every 50 ms, the checkpoints `LEGS` ticks apart after the
/// countdown's end, each crossed at its tick's own time, and the finish
/// hold's 10 ticks: a course of `COURSE_MS`. Returns the recorded time and
/// the three progress times.
fn timed_on_a_millisecond_clock(start_ms: u64) -> (u32, Vec<u32>) {
    let mut driver = Driver::on_a_millisecond_clock(5, start_ms);
    driver.cross(at(RUNS, 1), true);
    assert!(driver.tick().is_empty());
    assert_eq!(driver.tick(), [Event::Launched { key: run_key() }]);
    driver.sample = Some(moving(0.));
    // The 4 s countdown: 80 ticks from the launch tick.
    for tick in 1..=80 {
        let events = driver.tick();
        if tick < 80 {
            assert!(events.is_empty(), "tick {tick} at {start_ms}: {events:?}");
        } else {
            assert_eq!(events, [Event::Started { key: run_key() }], "{start_ms}");
        }
    }
    driver.sample = Some(moving(40.));
    driver.cross(at(RUNS, 1), false);
    for (serializer, leg) in (4..=6).zip(LEGS) {
        for _ in 0..leg {
            assert!(driver.tick().is_empty());
        }
        driver.checkpoint(serializer);
    }
    // The finish hold: 0.5 s, 10 ticks from the last crossing.
    for tick in 1..=10 {
        let events = driver.tick();
        assert_eq!(
            events.iter().any(|e| matches!(e, Event::Finished { .. })),
            tick == 10,
            "tick {tick} at {start_ms}: {events:?}"
        );
    }
    let time = driver
        .events
        .iter()
        .find_map(|e| match e {
            Event::Finished {
                record: Record::SpeedRun { time_ms },
                ..
            } => Some(*time_ms),
            _ => None,
        })
        .unwrap();
    let progress = driver
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Checkpoint { time_ms, .. } => Some(*time_ms),
            _ => None,
        })
        .collect();
    (time, progress)
}

/// On a millisecond clock (`Tick::now_ms`) the recorded time is the
/// difference of the clock's two counts: the same 16,050 ms course records
/// 16,050 at every one of 400 clock readings 50 ms apart, ten minutes into
/// a session and ten hours into one. 16,050 is a time whose own best a
/// collected run misses by the target's 1 ms (see
/// `an_equal_repeat_meets_the_target_only_where_the_wall_best_survives_its_round_trip`).
/// That the time is the same at any clock reading is proposed as
/// ACT-SPD-005 (specs/proposals/speed-run-time-and-equal-repeat.md).
// Spec: ACT-SPD-001 (partly: the time the server records)
#[test]
fn a_speed_run_on_a_millisecond_clock_records_the_difference_of_the_counts() {
    for base in [600_000u64, 36_000_000] {
        for reading in 0..200u64 {
            let (time, _) = timed_on_a_millisecond_clock(base + 50 * reading);
            assert_eq!(time, COURSE_MS, "clock reading {}", base + 50 * reading);
        }
    }
}

/// The progress call's time at a checkpoint (`Runs::checkpoint`) is cut
/// from a difference of two clock quotients, so for a crossing exactly N ms
/// into the main state it reads N or N - 1 with the clock reading. It is
/// the time shown at the checkpoint and nothing else: the recorded time,
/// which the wall saves and the outro compares, comes from the counts and
/// is the same at every reading.
#[test]
fn a_checkpoint_progress_time_may_read_1_ms_short_and_the_recorded_time_does_not_move() {
    let mut short = 0;
    for reading in 0..400u64 {
        let (time, progress) = timed_on_a_millisecond_clock(600_000 + 50 * reading);
        assert_eq!(time, COURSE_MS, "clock reading {reading}");
        let mut exact = 0;
        for (leg, time_ms) in LEGS.iter().zip(&progress) {
            exact += leg * 50;
            assert!(
                *time_ms == exact || *time_ms + 1 == exact,
                "clock reading {reading} at {exact}: {time_ms}"
            );
            short += u32::from(*time_ms != exact);
        }
        assert_eq!(progress.len(), 3);
    }
    // Some readings do cut a progress time 1 ms short.
    assert!(short > 0);
}

/// A collected run's target is the wall best through the installed main
/// state's own arithmetic (speedrunmainstateplb: Clamp 14, Math 30
/// `wall / 1000.0`, Math 32, Math 31 `intf(seconds * 1000.0)`, in f32;
/// `intf` truncates, 0x3765420) and the outro passes a time at or below it
/// (CompareInt 28). Where the best survives that round trip an equal repeat
/// passes; where it comes back 1 ms short an equal repeat misses. A repeat
/// in exactly the saved time is proposed as ACT-SPD-006
/// (specs/proposals/speed-run-time-and-equal-repeat.md).
// Spec: ACT-SPD-001 (partly: a repeat that misses its target earns nothing)
#[test]
fn an_equal_repeat_meets_the_target_only_where_the_wall_best_survives_its_round_trip() {
    let content = content();
    let activity = content.activity(run_key()).unwrap();
    let standing = |best| Standing {
        collected: true,
        best: Some(best),
    };
    let equal = |best: u32| {
        passes(
            activity,
            Record::SpeedRun { time_ms: best },
            standing(i64::from(best)),
        )
    };
    for best in [16_600u32, 20_549, 20_550] {
        assert_eq!(
            target(activity, standing(i64::from(best))),
            Target::SpeedRun {
                seconds: best as f32 / 1000.,
                ms: best as i32
            }
        );
        assert!(equal(best), "{best}");
    }
    for best in [8_150u32, 16_050, 16_300, 32_100] {
        assert_eq!(
            target(activity, standing(i64::from(best))),
            Target::SpeedRun {
                seconds: best as f32 / 1000.,
                ms: best as i32 - 1
            }
        );
        assert!(!equal(best), "{best}");
        // 1 ms faster passes there, and is a new best.
        assert!(passes(
            activity,
            Record::SpeedRun { time_ms: best - 1 },
            standing(i64::from(best))
        ));
    }
    // How many whole-millisecond bests between 1 s and 120 s come back
    // 1 ms short; none comes back further off.
    let mut short = 0;
    for best in 1_000..=120_000i32 {
        let Target::SpeedRun { ms, .. } = target(activity, standing(i64::from(best))) else {
            panic!("speed run");
        };
        assert!(ms == best || ms == best - 1, "{best}: {ms}");
        short += i32::from(ms != best);
    }
    assert_eq!(short, 734);
}

#[test]
fn checkpoints_out_of_order_or_outside_the_main_state_are_ignored() {
    let mut driver = Driver::new(5);
    driver.cross(at(RUNS, 1), true);
    driver.run_for(0.07);
    // During the countdown the route is not enabled.
    assert!(driver.checkpoint(4).is_empty());
    driver.sample = Some(moving(30.));
    driver.run_for(4.1);
    assert!(driver.checkpoint(5).is_empty());
    assert!(matches!(
        driver.checkpoint(4).as_slice(),
        [Event::Checkpoint {
            key,
            passed: 1,
            time_ms,
        }] if *key == run_key() && *time_ms > 0
    ));
    assert!(driver.checkpoint(4).is_empty());
    // Another participant's crossing does not advance this run.
    assert!(
        driver
            .runs
            .checkpoint(&driver.content, 6, at(RUNS, 5), driver.now, driver.now)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_slow_run_misses_its_target_and_a_collected_run_must_beat_its_best() {
    // 3 x 14 s legs: about 42 s, over the 40 s target.
    let mut slow = Driver::new(5);
    slow.speed_run(40., 14.);
    assert_eq!(
        slow.run_for(5.2),
        [
            Event::Missed { key: run_key() },
            Event::Ended { key: run_key() }
        ]
    );
    // Collected with a 20 s best: a 24 s run does not report...
    let mut repeat = Driver::new(5);
    repeat.standing = Standing {
        collected: true,
        best: Some(20_000),
    };
    repeat.speed_run(40., 8.);
    assert!(
        repeat
            .run_for(5.2)
            .contains(&Event::Missed { key: run_key() })
    );
    // ...a faster one does.
    let mut faster = Driver::new(5);
    faster.standing = Standing {
        collected: true,
        best: Some(30_000),
    };
    faster.speed_run(40., 8.);
    assert!(
        faster
            .run_for(5.2)
            .iter()
            .any(|e| matches!(e, Event::Completed { .. }))
    );
    // Collected without a best: never (Math 32 gives -1 s).
    let mut none = Driver::new(5);
    none.standing = Standing {
        collected: true,
        best: None,
    };
    none.speed_run(40., 1.);
    assert!(
        none.run_for(5.2)
            .contains(&Event::Missed { key: run_key() })
    );
}

#[test]
fn speed_rules_and_collisions_disqualify_and_end_after_the_disqualified_state() {
    // Never reaching 27 m/s within 10 s.
    let mut slow = Driver::new(5);
    slow.cross(at(RUNS, 1), true);
    slow.run_for(0.07);
    slow.sample = Some(moving(26.9));
    slow.run_for(4.1 + 9.8);
    assert!(
        !slow
            .events
            .iter()
            .any(|e| matches!(e, Event::Disqualified { .. }))
    );
    assert_eq!(
        slow.run_for(0.3),
        [Event::Disqualified {
            key: run_key(),
            reason: Reason::TooSlowToStart
        }]
    );
    assert!(slow.run_for(1.6).is_empty());
    assert_eq!(slow.run_for(0.6), [Event::Ended { key: run_key() }]);
    // Below 27 m/s for 6 s after reaching it; a short dip resets.
    let mut dip = Driver::new(5);
    dip.cross(at(RUNS, 1), true);
    dip.run_for(0.07);
    dip.sample = Some(moving(30.));
    dip.run_for(4.1 + 1.);
    dip.sample = Some(moving(20.));
    dip.run_for(5.);
    dip.sample = Some(moving(30.));
    dip.run_for(0.5);
    dip.sample = Some(moving(20.));
    assert!(dip.run_for(5.8).is_empty());
    assert_eq!(
        dip.run_for(0.4),
        [Event::Disqualified {
            key: run_key(),
            reason: Reason::BelowMinimumSpeed
        }]
    );
    // A collision report disqualifies at once; checkpoints then do nothing.
    let mut hit = Driver::new(5);
    hit.cross(at(RUNS, 1), true);
    hit.run_for(0.07);
    hit.sample = Some(moving(30.));
    hit.run_for(4.1);
    assert_eq!(
        hit.runs.collision(&hit.content, 5),
        [Event::Disqualified {
            key: run_key(),
            reason: Reason::Collision
        }]
    );
    assert!(hit.checkpoint(4).is_empty());
    assert!(hit.runs.collision(&hit.content, 5).is_empty());
}

#[test]
fn a_crash_in_the_outro_pauses_its_stopwatch_for_the_restart_delay() {
    let mut driver = Driver::new(5);
    driver.speed_run(40., 8.);
    driver.run_for(2.);
    driver.sample = Some(Sample {
        crashed: true,
        ..moving(0.)
    });
    driver.tick();
    driver.sample = Some(moving(0.));
    // 3 s of the outro remain after the crash, which adds the 4 s delay.
    assert!(driver.run_for(6.8).is_empty());
    assert!(
        driver
            .run_for(0.4)
            .iter()
            .any(|e| matches!(e, Event::Completed { .. }))
    );
}

/// The last crossing queues the finish: the main state ends at the first
/// tick at least `FINISH_HOLD_S` after the crossing's own time, not after
/// its processing, and the run's time is the main state's lifetime (E1285
/// SR-a..d: record − crossing 547–584 ms). The checkpoint's progress goes
/// at processing. A report processed later than the hold finishes in its
/// own tick; a repeated last crossing changes nothing.
#[test]
fn finish_waits_half_a_second_from_the_crossing_time() {
    // The last crossing is reported, and processed, 0.3 s after its time.
    let mut driver = Driver::new(5);
    driver.cross(at(RUNS, 1), true);
    driver.tick();
    driver.tick();
    driver.sample = Some(moving(30.));
    driver.run_for(4.1);
    driver.cross(at(RUNS, 1), false);
    for serializer in 4..=5 {
        driver.run_for(6.);
        driver.checkpoint(serializer);
    }
    driver.run_for(6.);
    let crossing = driver.now - 0.3;
    assert!(matches!(
        driver.cross_the_line_at(crossing).as_slice(),
        [Event::Checkpoint { passed: 3, .. }]
    ));
    assert!(driver.cross_the_line_at(crossing).is_empty(), "repeat");
    let main_since = driver.since();
    let mut finish = None;
    while finish.is_none() {
        let before = driver.now;
        let events = driver.tick();
        if let Some(Event::Finished { record, .. }) =
            events.iter().find(|e| matches!(e, Event::Finished { .. }))
        {
            finish = Some((driver.now, *record));
            assert!(before < crossing + FINISH_HOLD_S, "not earlier than due");
        } else {
            assert!(
                driver.now < crossing + FINISH_HOLD_S,
                "due at {}",
                driver.now
            );
        }
    }
    let (finished_at, record) = finish.unwrap();
    assert!(
        finished_at >= crossing + FINISH_HOLD_S
            && finished_at <= crossing + FINISH_HOLD_S + 1. / 30. + 1e-9
    );
    assert_eq!(
        record,
        Record::SpeedRun {
            time_ms: ((finished_at - main_since) * 1000.) as u32
        }
    );
    let Record::SpeedRun { time_ms } = record else {
        unreachable!()
    };
    let crossed_ms = ((crossing - main_since) * 1000.) as u32;
    assert!((499..=535).contains(&(time_ms - crossed_ms)), "{time_ms}");
    // Late: processed 0.7 s after the crossing, the finish comes in the
    // tick that processes it.
    let mut late = Driver::new(5);
    late.cross(at(RUNS, 1), true);
    late.tick();
    late.tick();
    late.sample = Some(moving(30.));
    late.run_for(4.1);
    late.cross(at(RUNS, 1), false);
    for serializer in 4..=5 {
        late.run_for(6.);
        late.checkpoint(serializer);
    }
    late.run_for(6.);
    let crossing = late.now - 0.7;
    late.cross_the_line_at(crossing);
    assert!(matches!(late.tick().as_slice(), [Event::Finished { .. }]));
}

/// A crossing time ahead of its processing (a client clock offset or a
/// malformed report; every official crossing lies before it) anchors the
/// hold at the processing time: the finish comes 0.5 s after the report,
/// not 0.5 s after the claimed time, and the progress call keeps the
/// reported time.
#[test]
fn a_crossing_time_in_the_future_holds_from_its_processing() {
    let mut driver = Driver::new(5);
    driver.cross(at(RUNS, 1), true);
    driver.tick();
    driver.tick();
    driver.sample = Some(moving(30.));
    driver.run_for(4.1);
    driver.cross(at(RUNS, 1), false);
    for serializer in 4..=5 {
        driver.run_for(6.);
        driver.checkpoint(serializer);
    }
    driver.run_for(6.);
    let processed = driver.now;
    let claimed = processed + 3.;
    let since = driver.since();
    let events = driver.cross_the_line_at(claimed);
    let [
        Event::Checkpoint {
            passed: 3, time_ms, ..
        },
    ] = events.as_slice()
    else {
        panic!("the last checkpoint")
    };
    assert_eq!(*time_ms, ((claimed - since) * 1000.) as u32);
    let mut finished_at = None;
    while finished_at.is_none() {
        assert!(driver.now < processed + 1., "no finish");
        if driver
            .tick()
            .iter()
            .any(|e| matches!(e, Event::Finished { .. }))
        {
            finished_at = Some(driver.now);
        }
    }
    let finished_at = finished_at.unwrap();
    assert!(
        finished_at >= processed + FINISH_HOLD_S
            && finished_at <= processed + FINISH_HOLD_S + 1. / 30. + 1e-9,
        "{finished_at} after {processed}"
    );
}

/// A collision report during the hold disqualifies (the main state, its
/// query and transition 36 live until the hold ends); one the listener
/// processes after the tick that ends the hold finds the outro (E1285 SR-a:
/// reported 505 ms after the crossing, passed); after that tick it is
/// ignored too.
#[test]
fn collision_during_the_finish_hold_disqualifies() {
    let mut driver = Driver::new(5);
    driver.drive_to_the_line(40., 8.);
    assert!(driver.run_for(0.3).is_empty());
    assert_eq!(
        driver.runs.collision(&driver.content, 5),
        [Event::Disqualified {
            key: run_key(),
            reason: Reason::Collision
        }]
    );
    driver.run_for(1.);
    assert!(!driver.finished(), "a disqualified finisher is skipped");
    assert!(
        driver
            .run_for(1.2)
            .contains(&Event::Ended { key: run_key() })
    );
    assert!(
        !driver
            .events
            .iter()
            .any(|e| matches!(e, Event::Completed { .. }))
    );
}

#[test]
fn collision_in_the_expiry_tick_passes() {
    let mut driver = Driver::new(5);
    driver.drive_to_the_line(40., 8.);
    let crossed = driver.now;
    // The hold's last tick before the expiry: still in the main state.
    while driver.now + 1. / 30. < crossed + FINISH_HOLD_S {
        assert!(driver.tick().is_empty());
    }
    // The tick that ends the hold runs before the replicated reports.
    assert!(matches!(driver.tick().as_slice(), [Event::Finished { .. }]));
    assert!(driver.runs.collision(&driver.content, 5).is_empty());
    assert!(
        driver
            .run_for(5.2)
            .iter()
            .any(|e| matches!(e, Event::Completed { .. }))
    );
}

#[test]
fn collision_after_the_outro_is_ignored() {
    let mut driver = Driver::new(5);
    driver.speed_run(40., 8.);
    driver.run_for(1.);
    assert!(driver.runs.collision(&driver.content, 5).is_empty());
    assert!(
        driver
            .run_for(4.2)
            .iter()
            .any(|e| matches!(e, Event::Completed { .. }))
    );
}

/// The host model takes any report as a collision: the evaluator's weight
/// (official 50 on a speed run, 1 on a drift corner) is not compared.
#[test]
fn collision_value_1_and_50_both_disqualify() {
    let mut run = Driver::new(5);
    run.drive_to_the_line(40., 8.);
    assert!(matches!(
        run.runs.collision(&run.content, 5).as_slice(),
        [Event::Disqualified {
            reason: Reason::Collision,
            ..
        }]
    ));
    let mut corner = Driver::new(5);
    approach(&mut corner, [1., 0., 0.], 1.);
    corner.run_for(0.1);
    assert!(corner.runs.drifting(5));
    assert!(matches!(
        corner.runs.collision(&corner.content, 5).as_slice(),
        [Event::Disqualified {
            reason: Reason::Collision,
            ..
        }]
    ));
}

/// The outro's stopwatch ends the run in one tick: the result (or the miss)
/// and the final state together, with nothing waiting on a commit.
#[test]
fn end_is_at_the_stopwatch_and_completed_with_it() {
    for (leg, completed) in [(8., true), (14., false)] {
        let mut driver = Driver::new(5);
        driver.speed_run(40., leg);
        let outro_from = driver.now;
        let mut ended = None;
        while ended.is_none() {
            let events = driver.tick();
            if events.contains(&Event::Ended { key: run_key() }) {
                ended = Some(events);
            }
            assert!(driver.now < outro_from + 5.1);
        }
        let events = ended.unwrap();
        assert_eq!(events.len(), 2, "{events:?}");
        assert_eq!(
            matches!(events[0], Event::Completed { .. }),
            completed,
            "{events:?}"
        );
        assert_eq!(
            matches!(events[0], Event::Missed { .. }),
            !completed,
            "{events:?}"
        );
        assert!(driver.now >= outro_from + 5. - 1e-9);
    }
}

/// NewBest is the outro's best compare after the passing compare, against
/// the own wall row; an empty row reads 0.0 (E1285: 7 of 7; G9–G11).
#[test]
fn new_best_compares_the_own_row_and_an_empty_row_reads_zero() {
    let run = |time_ms| Record::SpeedRun { time_ms };
    let corner = |score| Record::DriftCorner { score };
    // Empty walls: a speed run never, a drift corner above zero.
    assert!(!new_best(run(18_032), None, true));
    assert!(new_best(corner(15_678), None, true));
    assert!(!new_best(corner(0), None, true));
    // Better, equal, worse against the own row.
    assert!(new_best(run(17_000), Some(17_867), true));
    assert!(!new_best(run(17_867), Some(17_867), true));
    assert!(!new_best(run(18_000), Some(17_867), true));
    assert!(new_best(corner(15_678), Some(12_859), true));
    assert!(!new_best(corner(12_859), Some(12_859), true));
    assert!(!new_best(corner(9_707), Some(11_439), true));
    // A missed run never.
    assert!(!new_best(corner(15_678), None, false));
    assert!(!new_best(run(1), Some(17_867), false));
}

/// The speed run's notification flag lives while the participant is inside
/// the area and runs nothing: the facing test of the car's orientation
/// (not its velocity) against the area's direction; leaving clears it; the
/// area launches nothing; a launched run clears it.
#[test]
fn notification_facing_follows_the_area() {
    let mut driver = Driver::new(5);
    let area = at(RUNS, 7);
    let flag = |d: &Driver| d.runs.notification_facing(5, run_key());
    driver.sample = Some(moving(20.));
    driver.tick();
    assert_eq!(flag(&driver), None, "outside");
    assert!(driver.cross(area, true).is_empty());
    assert!(driver.run_for(1.).is_empty(), "no launch effect");
    assert_eq!(flag(&driver), Some(true));
    // Facing away while sliding forward: the orientation decides.
    driver.sample = Some(Sample {
        forward: [0., 0., -1.],
        velocity: [0., 0., 20.],
        crashed: false,
    });
    driver.tick();
    assert_eq!(flag(&driver), Some(false));
    // Facing it while moving sideways.
    driver.sample = Some(Sample {
        forward: [0.6, 0., 0.8],
        velocity: [20., 0., 0.],
        crashed: false,
    });
    driver.tick();
    assert_eq!(flag(&driver), Some(true));
    driver.cross(area, false);
    driver.tick();
    assert_eq!(flag(&driver), None);
    // Inside the area and the start box at once: the run clears it.
    driver.cross(area, true);
    driver.sample = Some(still([0., 0., 1.]));
    driver.cross(at(RUNS, 1), true);
    driver.tick();
    assert_eq!(flag(&driver), Some(true));
    assert_eq!(driver.tick(), [Event::Launched { key: run_key() }]);
    driver.tick();
    assert_eq!(flag(&driver), None, "running");
}

/// Two participants in one area and on one speed run: each has its own
/// notification flag, and each finish ends its own main state at its own
/// crossing plus the hold.
#[test]
fn two_participants_have_independent_notifications_and_holds() {
    let content = content();
    let mut runs = Runs::default();
    let area = at(RUNS, 7);
    let start = at(RUNS, 1);
    let mut now = 100.;
    let toward = still([0., 0., 1.]);
    let away = still([0., 0., -1.]);
    let tick = |runs: &mut Runs, p: u16, now: f64, inside: &[Endpoint], sample: Sample| {
        let inside: BTreeSet<Endpoint> = inside.iter().copied().collect();
        runs.tick(
            &content,
            p,
            Tick {
                now,
                now_ms: None,
                sample: Some(sample),
                blocked: false,
                inside: &|e| inside.contains(&e),
                standing: &|_| Standing::default(),
                drift: None,
            },
        )
        .unwrap()
    };
    tick(&mut runs, 1, now, &[area], toward);
    tick(&mut runs, 2, now, &[area], away);
    assert_eq!(runs.notification_facing(1, run_key()), Some(true));
    assert_eq!(runs.notification_facing(2, run_key()), Some(false));
    // Both launch from the box and run their mains.
    for _ in 0..3 {
        now += 0.1;
        tick(&mut runs, 1, now, &[start], toward);
        tick(&mut runs, 2, now, &[start], toward);
    }
    assert_eq!(runs.running(1), Some(run_key()));
    assert_eq!(runs.running(2), Some(run_key()));
    assert_eq!(runs.notification_facing(1, run_key()), None);
    let fast = Sample {
        forward: [0., 0., 1.],
        velocity: [0., 0., 30.],
        crashed: false,
    };
    for _ in 0..42 {
        now += 0.1;
        tick(&mut runs, 1, now, &[], fast);
        tick(&mut runs, 2, now, &[], fast);
    }
    for serializer in 4..=5 {
        for p in [1, 2] {
            runs.checkpoint(&content, p, at(RUNS, serializer), now, now)
                .unwrap();
        }
    }
    // The last crossings 0.2 s apart, both processed now.
    let first = now - 0.2;
    runs.checkpoint(&content, 1, at(RUNS, 6), first, now)
        .unwrap();
    runs.checkpoint(&content, 2, at(RUNS, 6), first + 0.2, now)
        .unwrap();
    let mut finished = BTreeMap::new();
    for _ in 0..12 {
        now += 0.1;
        for p in [1, 2] {
            if tick(&mut runs, p, now, &[], fast)
                .iter()
                .any(|e| matches!(e, Event::Finished { .. }))
            {
                finished.insert(p, now);
            }
        }
    }
    // Each at its own crossing plus the hold, within one 0.1 s tick.
    let one = finished[&1];
    let two = finished[&2];
    assert!(one >= first + FINISH_HOLD_S && one < first + FINISH_HOLD_S + 0.15);
    assert!(two >= first + 0.2 + FINISH_HOLD_S && two < first + 0.2 + FINISH_HOLD_S + 0.15);
}

/// Drive into a gate while facing `forward`, out of it, then into the corner
/// `wait` seconds later.
fn approach(driver: &mut Driver, forward: [f32; 3], wait: f64) -> Vec<Event> {
    driver.sample = Some(Sample {
        forward,
        velocity: forward.map(|c| c * 20.),
        crashed: false,
    });
    driver.cross(at(CORNERS, 4), true);
    driver.run_for(0.5);
    driver.cross(at(CORNERS, 4), false);
    driver.run_for(wait);
    driver.cross(at(CORNERS, 1), true);
    driver.run_for(0.1)
}

#[test]
fn a_drift_corner_launches_only_when_armed_by_a_gate_entered_facing_it() {
    let mut facing = Driver::new(5);
    assert_eq!(
        approach(&mut facing, [1., 0., 0.], 3.),
        [Event::Launched { key: corner_key() }]
    );
    // Entering the gate facing away arms nothing.
    let mut away = Driver::new(5);
    assert!(approach(&mut away, [-1., 0., 0.], 3.).is_empty());
    // The arming lapses 10 s after leaving the gate.
    let mut late = Driver::new(5);
    assert!(approach(&mut late, [1., 0., 0.], 10.5).is_empty());
    // At the ten-second deadline the corner is already disarmed.
    let mut deadline = Driver::new(5);
    assert!(approach(&mut deadline, [1., 0., 0.], 10.).is_empty());
    // A blocked participant does not launch.
    let mut blocked = Driver::new(5);
    blocked.blocked = true;
    assert!(approach(&mut blocked, [1., 0., 0.], 1.).is_empty());
}

#[test]
fn a_drift_corner_banks_its_chain_and_reports_only_at_or_above_its_target() {
    let mut driver = Driver::new(5);
    approach(&mut driver, [1., 0., 0.], 1.);
    driver.drift = Some(Drift {
        chain: 1500,
        banked: 0,
    });
    assert!(driver.run_for(1.).is_empty());
    driver.drift = Some(Drift {
        chain: 0,
        banked: 3200,
    });
    let record = Record::DriftCorner { score: 3200 };
    assert_eq!(
        driver.tick(),
        [Event::Finished {
            key: corner_key(),
            record
        }]
    );
    driver.run_for(4.9);
    assert_eq!(
        driver.run_for(0.2),
        [
            Event::Completed {
                key: corner_key(),
                record
            },
            Event::Ended { key: corner_key() }
        ]
    );
    // Leaving while drifting banks the running chain; below target misses.
    let mut short = Driver::new(5);
    approach(&mut short, [1., 0., 0.], 1.);
    short.drift = Some(Drift {
        chain: 900,
        banked: 0,
    });
    short.tick();
    short.cross(at(CORNERS, 1), false);
    assert_eq!(
        short.tick(),
        [Event::Finished {
            key: corner_key(),
            record: Record::DriftCorner { score: 900 }
        }]
    );
    assert!(
        short
            .run_for(5.2)
            .contains(&Event::Missed { key: corner_key() })
    );
    // Leaving without drifting ends it without a result.
    let mut idle = Driver::new(5);
    approach(&mut idle, [1., 0., 0.], 1.);
    idle.cross(at(CORNERS, 1), false);
    assert_eq!(idle.tick(), [Event::Ended { key: corner_key() }]);
    // Stopping disqualifies.
    let mut stopped = Driver::new(5);
    approach(&mut stopped, [1., 0., 0.], 1.);
    stopped.sample = Some(still([1., 0., 0.]));
    assert_eq!(
        stopped.tick(),
        [Event::Disqualified {
            key: corner_key(),
            reason: Reason::Stopped
        }]
    );
}

#[test]
fn two_participants_run_independently() {
    let content = content();
    let mut runs = Runs::default();
    let inside = |e: Endpoint| e == at(RUNS, 1);
    let standing = |_| Standing::default();
    let tick = |now, sample| Tick {
        now,
        now_ms: None,
        sample: Some(sample),
        blocked: false,
        inside: &inside,
        standing: &standing,
        drift: None,
    };
    // The first check comes after the tick 5 joined the launch set.
    assert!(
        runs.tick(&content, 5, tick(1., still([0., 0., 1.])))
            .unwrap()
            .is_empty()
    );
    let a = runs
        .tick(&content, 5, tick(1.1, still([0., 0., 1.])))
        .unwrap();
    let b = runs.tick(&content, 6, tick(1., moving(10.))).unwrap();
    assert_eq!(a, [Event::Launched { key: run_key() }]);
    assert!(b.is_empty());
    assert_eq!(runs.running(5), Some(run_key()));
    assert_eq!(runs.running(6), None);
    // 5's collision leaves 6 untouched; 6 launches on its own stop.
    runs.tick(&content, 5, tick(6., moving(30.))).unwrap();
    assert_eq!(runs.collision(&content, 5).len(), 1);
    assert!(runs.collision(&content, 6).is_empty());
    assert_eq!(
        runs.tick(&content, 6, tick(6., still([0., 0., 1.])))
            .unwrap(),
        [Event::Launched { key: run_key() }]
    );
    runs.retain(|p| p == 6);
    assert_eq!(runs.running(5), None);
    assert_eq!(runs.running(6), Some(run_key()));
}

#[test]
fn the_participant_bound_is_enforced() {
    let content = content();
    let mut runs = Runs::default();
    let inside = |_| false;
    let standing = |_| Standing::default();
    for participant in 0..MAX_PARTICIPANTS as u16 {
        runs.tick(
            &content,
            participant,
            Tick {
                now: 1.,
                now_ms: None,
                sample: None,
                blocked: false,
                inside: &inside,
                standing: &standing,
                drift: None,
            },
        )
        .unwrap();
    }
    assert_eq!(
        runs.tick(
            &content,
            999,
            Tick {
                now: 1.,
                now_ms: None,
                sample: None,
                blocked: false,
                inside: &inside,
                standing: &standing,
                drift: None,
            },
        ),
        Err(Error::Bound)
    );
}

fn world(scenes: &[u32]) -> Players {
    let mut players = Players::default();
    let mut startup = vec![SceneKind::RpcReferences; 10];
    startup[0] = SceneKind::Noop;
    let profiles = scenes
        .iter()
        .map(|&k| (k, Profile::new(false, &startup).unwrap()))
        .collect();
    let content = sublevel::Content::new(profiles).unwrap();
    let ids: Vec<u16> = (0..scenes.len() as u16).map(|i| 70 + i).collect();
    let creations = scenes
        .iter()
        .zip(&ids)
        .map(|(&key, &id)| {
            sublevel::ordinary::creation(
                id,
                key,
                None,
                Serial::new(0).unwrap(),
                &sublevel::ordinary::unpopulated(content.profile(key).unwrap()).unwrap(),
                &content,
            )
            .unwrap()
        })
        .collect();
    players.create_scenes(&ids, creations, &content).unwrap();
    players
}

#[test]
fn notifications_send_counters_once_and_each_completed_activity_as_its_scene_exists() {
    let content = content();
    let mut sent = Sent::default();
    // Only the speed-run scenes exist: the drift-corner counter waits.
    let players = world(&[RUNS, RUN_FAMILY]);
    let calls = content
        .update(players.objects(), &BTreeSet::from([run_key()]), &mut sent)
        .unwrap();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(
        matches!(
            calls[0],
            HostRpc::ModeNotification(n)
                if n.enabled && Some(n.endpoint.scene) == players.objects().scene(RUNS)
        ),
        "{calls:?}"
    );
    assert!(matches!(
        calls[1],
        HostRpc::GameMode(c)
            if Some(c.target) == players.objects().scene(RUN_FAMILY)
                && c.arguments == Arguments::Word(1)
    ));
    assert!(
        content
            .update(players.objects(), &BTreeSet::from([run_key()]), &mut sent)
            .unwrap()
            .is_empty()
    );
    let all = world(&[RUNS, RUN_FAMILY, CORNERS, CORNER_FAMILY]);
    let calls = content
        .update(all.objects(), &BTreeSet::from([run_key()]), &mut sent)
        .unwrap();
    assert!(matches!(
        calls.as_slice(),
        [HostRpc::GameMode(c)] if c.arguments == Arguments::Word(0)
    ));
    for call in &calls {
        call.encode().unwrap();
    }
    // Checkpoint enables address the run's three checkpoints.
    let enables = content
        .checkpoint_calls(all.objects(), run_key(), 0)
        .unwrap();
    assert_eq!(enables.len(), 3);
    let launches = BTreeSet::from([at(RUNS, 1), at(CORNERS, 1)]);
    // The spot memberships: the drift gates and the speed run's area.
    let gates = BTreeSet::from([at(CORNERS, 4), at(CORNERS, 5), at(RUNS, 7)]);
    assert!(
        content
            .check_volumes(&BTreeSet::from([at(RUNS, 1)]), &gates)
            .is_err()
    );
    assert!(
        content
            .check_volumes(&launches, &BTreeSet::from([at(CORNERS, 4), at(RUNS, 7)]))
            .is_err()
    );
    assert!(
        content
            .check_volumes(&launches, &BTreeSet::from([at(CORNERS, 4), at(CORNERS, 5)]))
            .is_err(),
        "the speed run's notification area must be assigned"
    );
    assert!(content.check_volumes(&launches, &gates).is_ok());
}

/// `whole_ms` takes a duration that is a whole number of milliseconds and
/// no other: with any other countdown the main state's start is no count
/// of the clock and the time falls back to the seconds (`lifetime_ms`).
#[test]
fn only_a_whole_millisecond_countdown_puts_the_main_state_on_the_clocks_count() {
    assert_eq!(whole_ms(4.), Some(4_000));
    assert_eq!(whole_ms(0.), Some(0));
    assert_eq!(whole_ms(0.5), Some(500));
    assert_eq!(whole_ms(0.125), Some(125));
    // 3.3 and 0.001 as f32 are not whole milliseconds.
    assert_eq!(whole_ms(3.3), None);
    assert_eq!(whole_ms(0.001), None);
    assert_eq!(whole_ms(-1.), None);
    assert_eq!(whole_ms(f32::NAN), None);
    assert_eq!(whole_ms(f32::INFINITY), None);
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`): the countdown of the
/// installed speed runs (one rule set for all ten, the countdown state's
/// time) is a whole number of milliseconds, 4,000. So on the world loop's
/// millisecond clock every installed speed run's main state starts on a
/// count of that clock and its time is the difference of two counts; the
/// fallback to the seconds is never taken with the installed game.
#[test]
fn installed_speed_run_countdown_is_whole_milliseconds() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let content = Content::prepare(&mut index).unwrap();
    let rules = content.speed_run_rules().unwrap();
    assert_eq!(rules.countdown_seconds, 4.);
    assert_eq!(whole_ms(rules.countdown_seconds), Some(4_000));
    let runs = content
        .activities()
        .iter()
        .filter(|a| a.family == Family::SpeedRun)
        .count();
    assert_eq!(runs, 10);
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`): every installed
/// speed run launches from a standing start facing its start direction (and
/// warns facing sideways), runs its route at a speed that beats its target
/// and reports its result, which persistence records once; a run slower
/// than its target reports nothing.
#[test]
fn installed_every_speed_run_runs_start_to_finish() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let content = Content::prepare(&mut index).unwrap();
    let rules = content.speed_run_rules().unwrap();
    let runs: Vec<Activity> = content
        .activities()
        .iter()
        .filter(|a| a.family == Family::SpeedRun)
        .cloned()
        .collect();
    assert_eq!(runs.len(), 10);
    for activity in &runs {
        let start = activity.start.unwrap();
        let forward = start[2];
        let target = f64::from(activity.target_seconds.unwrap());
        // Route length from the start through every checkpoint locator.
        let mut length = 0f64;
        let mut from = start[3];
        for point in &activity.checkpoint_points {
            length += f64::from(
                ((point[0] - from[0]).powi(2)
                    + (point[1] - from[1]).powi(2)
                    + (point[2] - from[2]).powi(2))
                .sqrt(),
            );
            from = *point;
        }
        let drive = |speed: f64| -> (Vec<Event>, Option<u32>) {
            let mut runs = Runs::default();
            let mut now = 10.;
            let mut events = vec![];
            let standing = |_| Standing::default();
            let step = |runs: &mut Runs, now: f64, sample: Sample, inside: bool| {
                let volume = activity.volume;
                let inside_fn = move |e: Endpoint| inside && e == volume;
                runs.tick(
                    &content,
                    1,
                    Tick {
                        now,
                        now_ms: None,
                        sample: Some(sample),
                        blocked: false,
                        inside: &inside_fn,
                        standing: &standing,
                        drift: None,
                    },
                )
                .unwrap()
            };
            // Stopped facing sideways first: the warning only.
            let side = [forward[2], 0., -forward[0]];
            events.extend(step(
                &mut runs,
                now,
                Sample {
                    forward: side,
                    velocity: [0.; 3],
                    crashed: false,
                },
                true,
            ));
            now += 0.05;
            events.extend(step(
                &mut runs,
                now,
                Sample {
                    forward,
                    velocity: [0.; 3],
                    crashed: false,
                },
                true,
            ));
            let moving = Sample {
                forward,
                velocity: forward.map(|c| c * speed as f32),
                crashed: false,
            };
            let tick = 1. / 30.;
            let countdown_end = now + f64::from(rules.countdown_seconds);
            while now < countdown_end + tick {
                now += tick;
                events.extend(step(&mut runs, now, moving, false));
            }
            let mut from = start[3];
            for (checkpoint, point) in activity.checkpoints.iter().zip(&activity.checkpoint_points)
            {
                let leg = f64::from(
                    ((point[0] - from[0]).powi(2)
                        + (point[1] - from[1]).powi(2)
                        + (point[2] - from[2]).powi(2))
                    .sqrt(),
                ) / speed;
                let arrive = now + leg;
                while now < arrive {
                    now += tick;
                    events.extend(step(&mut runs, now, moving, false));
                }
                events.extend(runs.checkpoint(&content, 1, *checkpoint, now, now).unwrap());
                from = *point;
            }
            let outro_end = now + FINISH_HOLD_S + f64::from(rules.outro_seconds) + 0.2;
            while now < outro_end {
                now += tick;
                events.extend(step(&mut runs, now, moving, false));
            }
            let time = events.iter().find_map(|e| match e {
                Event::Finished {
                    record: Record::SpeedRun { time_ms },
                    ..
                } => Some(*time_ms),
                _ => None,
            });
            (events, time)
        };
        let key = activity.key;
        let speed = (length / (0.8 * target)).max(f64::from(rules.minimum_speed) + 1.);
        let (events, time) = drive(speed);
        eprintln!(
            "{} route {:.0} m target {} s speed {:.1} m/s time {:?} ms",
            activity.id, length, target, speed, time
        );
        assert_eq!(
            events[..2],
            [
                Event::WrongDirection { key, on: true },
                Event::WrongDirection { key, on: false }
            ],
            "{}",
            activity.id
        );
        assert!(events.contains(&Event::Launched { key }), "{}", activity.id);
        assert!(events.contains(&Event::Started { key }), "{}", activity.id);
        let passed = events
            .iter()
            .filter(|e| matches!(e, Event::Checkpoint { .. }))
            .count();
        assert_eq!(passed, activity.checkpoints.len(), "{}", activity.id);
        let time_ms = time.unwrap();
        assert!(
            events.contains(&Event::Completed {
                key,
                record: Record::SpeedRun { time_ms }
            }),
            "{}: {events:?}",
            activity.id
        );
        assert_eq!(events.last(), Some(&Event::Ended { key }));
        // Persistence records the result once under the run's wall.
        let snapshot = nfs_storage::Snapshot {
            generation: 3,
            updated_at: Default::default(),
            items: Default::default(),
            garage: None,
            tables: Default::default(),
        };
        let completion = nfs_services::activities::Completion {
            activity: key,
            speedwall: nfs_content::events::record_id(&activity.event),
            run: 1,
            record: nfs_services::activities::Record::SpeedRun {
                time_ms,
                rep: activity.event_rep,
                vehicle: "car".into(),
            },
        };
        assert!(
            nfs_services::activities::complete(&snapshot, &completion)
                .unwrap()
                .is_some()
        );
        // Slower than the target: no result.
        let slow = (length / (1.2 * target)).max(f64::from(rules.minimum_speed) + 0.5);
        if length / slow > target {
            let (events, _) = drive(slow);
            assert!(events.contains(&Event::Missed { key }), "{}", activity.id);
        }
    }
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`): the drift corner's
/// compiled main-state logic builds a chain while the car slides and banks
/// it after the slide ends. The values are not asserted: the native delay
/// cadence the chain accumulates on is not settled (families lane, round 2).
#[test]
fn installed_drift_corner_core_chains_and_banks_a_slide() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let content = Content::prepare(&mut index).unwrap();
    let score = content.drift_score().unwrap();
    let mut scorer = DriftScorer::default();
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
    let mut now = 100.;
    let mut peak = 0;
    let mut last = Drift::default();
    // Four seconds of a 35 degree slide at 20 m/s, then two seconds straight.
    for step in 0..180 {
        now += 1. / 30.;
        let sliding = step < 120;
        let velocity = if sliding {
            [11.5, 0., 16.4]
        } else {
            [0., 0., 20.]
        };
        last = scorer
            .step(
                score,
                7,
                Some(car(velocity, if sliding { 1.2 } else { 0. })),
                now,
            )
            .unwrap();
        peak = peak.max(last.chain);
        // Another participant driving straight beside it scores nothing.
        let other = scorer
            .step(score, 8, Some(car([0., 0., 20.], 0.)), now)
            .unwrap();
        assert_eq!(other, Drift::default());
    }
    eprintln!(
        "drift corner core: peak chain {peak}, banked {}",
        last.banked
    );
    assert!(peak > 0, "no chain while sliding");
    // One slide, one bank: the banked amount is the chain it ended with.
    assert_eq!(last.banked, peak);
    assert_eq!(last.chain, 0);
    assert_eq!(scorer.len(), 2);
    scorer.stop(7);
    scorer.retain(|p| p != 8);
    assert!(scorer.is_empty());
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`): the drift core's
/// first step is its start plus the update of the launch's grid tick, the
/// value a drift main logic is created with (E1285: chain 0 at 6 of 7
/// creations, 13 at DC-c whose car already slid); a straight car's is 0.
/// Whether one tick of a slide already chains is not asserted (open).
#[test]
fn drift_scorer_first_step_runs_start_and_the_launch_tick() {
    use nfs_world::scoring::interpreter::{Inputs, Session};
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let content = Content::prepare(&mut index).unwrap();
    let score = content.drift_score().unwrap();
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
    let now = 100.02;
    for (vehicle, sliding) in [
        (car([11.5, 0., 16.4], 1.2), true),
        (car([0., 0., 20.], 0.), false),
    ] {
        let inputs = |now: f64| Inputs {
            participant: 7,
            vehicle: Some(vehicle),
            others: vec![],
            participants: vec![],
            road: None,
            stats: None,
            now,
            time_scale: 1.,
        };
        // Constructed separately: start, then the launch's grid tick.
        let mut session = Session::new(std::sync::Arc::clone(&score.program)).unwrap();
        let mut expected = Drift::default();
        DriftScorer::apply(score, &mut expected, &session.start(&inputs(now)).unwrap());
        let tick = DriftScorer::grid(now);
        let output = session
            .tick(
                (1. / DRIFT_TICKS_PER_SECOND) as f32,
                &inputs(tick as f64 / DRIFT_TICKS_PER_SECOND),
            )
            .unwrap();
        DriftScorer::apply(score, &mut expected, &output);
        let mut scorer = DriftScorer::default();
        let first = scorer.step(score, 7, Some(vehicle), now).unwrap();
        eprintln!("drift core first step (sliding {sliding}): {first:?}");
        assert_eq!(first, expected);
        // The launch tick is not run twice.
        assert_eq!(scorer.step(score, 7, Some(vehicle), now).unwrap(), first);
        if !sliding {
            assert_eq!(first.chain, 0);
        }
    }
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`): every installed
/// drift corner arms through a gate entered facing its direction, launches
/// on entering the corner, scores a slide on the compiled drift core, banks
/// it when the slide ends and reports the result exactly when the banked
/// score reaches the corner's target. Entering the gate facing away arms
/// nothing. Scores are parameterised: the core's cadence is not settled.
#[test]
fn installed_every_drift_corner_runs_start_to_finish() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let content = Content::prepare(&mut index).unwrap();
    let score = content.drift_score().unwrap();
    let corners: Vec<Activity> = content
        .activities()
        .iter()
        .filter(|a| a.family == Family::DriftCorner)
        .cloned()
        .collect();
    assert_eq!(corners.len(), 10);
    let vehicle = |forward: [f32; 3], velocity: [f32; 3], yaw: f32| {
        // A car whose forward is `forward` (rotation about up).
        let angle = forward[0].atan2(forward[2]);
        let mut v = nfs_world::scoring::interpreter::Vehicle::from_motion(
            1,
            &nfs_world::replication::vehicle::chassis::Motion {
                identity: 0,
                revision: 0,
                position: [0., 0., 0.],
                quaternion: [0., (angle / 2.).sin(), 0., (angle / 2.).cos()],
                velocity,
                angular_velocity: [0., yaw, 0.],
            },
        )
        .unwrap();
        v.airborne = Some(false);
        v.state_3c230e35 = Some(false);
        v
    };
    for corner in &corners {
        let key = corner.key;
        let gate = &corner.gates[0];
        let forward = gate.direction[2];
        let drive = |facing: [f32; 3], slide_seconds: f64| -> (Vec<Event>, i32) {
            let mut runs = Runs::default();
            let mut scorer = DriftScorer::default();
            let mut events = vec![];
            let mut now = 50.;
            let mut inside_corner = false;
            let standing = |_| Standing::default();
            let car = vehicle(facing, facing.map(|c| c * 20.), 0.);
            let sample = Sample::from_vehicle(&car);
            events.extend(
                runs.crossing(&content, 1, gate.volume, true, now, Some(sample))
                    .unwrap(),
            );
            now += 0.5;
            events.extend(
                runs.crossing(&content, 1, gate.volume, false, now, Some(sample))
                    .unwrap(),
            );
            now += 1.;
            let tick = 1. / 30.;
            let mut banked = 0;
            let end = now + slide_seconds + 8.;
            let slide_end = now + 0.2 + slide_seconds;
            while now < end {
                now += tick;
                if !inside_corner {
                    inside_corner = true;
                }
                let sliding = now < slide_end;
                // A 35 degree slide at 20 m/s while sliding, else straight.
                let (s, c) = (35f32.to_radians().sin(), 35f32.to_radians().cos());
                let velocity = if sliding {
                    [
                        (facing[0] * c + facing[2] * s) * 20.,
                        0.,
                        (facing[2] * c - facing[0] * s) * 20.,
                    ]
                } else {
                    facing.map(|v| v * 20.)
                };
                let car = vehicle(facing, velocity, if sliding { 1.2 } else { 0. });
                let drift = if runs.drifting(1) {
                    let drift = scorer.step(score, 1, Some(car), now).unwrap();
                    banked = drift.banked;
                    Some(drift)
                } else {
                    scorer.stop(1);
                    None
                };
                let volume = corner.volume;
                let inside = move |e: Endpoint| inside_corner && e == volume;
                events.extend(
                    runs.tick(
                        &content,
                        1,
                        Tick {
                            now,
                            now_ms: None,
                            sample: Some(Sample::from_vehicle(&car)),
                            blocked: false,
                            inside: &inside,
                            standing: &standing,
                            drift,
                        },
                    )
                    .unwrap(),
                );
            }
            (events, banked)
        };
        let (events, banked) = drive(forward, 6.);
        let target = corner.target_score.unwrap();
        eprintln!("{} target {target} banked {banked}", corner.id);
        assert!(events.contains(&Event::Launched { key }), "{}", corner.id);
        let finished = events.iter().find_map(|e| match e {
            Event::Finished {
                record: Record::DriftCorner { score },
                ..
            } => Some(*score),
            _ => None,
        });
        let score = finished.unwrap_or_else(|| panic!("{}: {events:?}", corner.id));
        assert!(score > 0, "{}", corner.id);
        if score >= target {
            assert!(
                events.contains(&Event::Completed {
                    key,
                    record: Record::DriftCorner { score }
                }),
                "{}",
                corner.id
            );
        } else {
            assert!(events.contains(&Event::Missed { key }), "{}", corner.id);
        }
        assert_eq!(events.last(), Some(&Event::Ended { key }), "{}", corner.id);
        // A short slide banks below the target: no result.
        let (short, short_banked) = drive(forward, 1.5);
        assert!(short_banked > 0 && short_banked < target, "{}", corner.id);
        assert!(short.contains(&Event::Missed { key }), "{}", corner.id);
        // Entering the gate facing away arms nothing.
        let (away, _) = drive(forward.map(|c| -c), 1.);
        assert!(!away.contains(&Event::Launched { key }), "{}", corner.id);
    }
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`): every activity's
/// replicated composition is prepared, and the synchronized values with a
/// host source land on the installed fields of the kind they present: the
/// launch logic's flag, the main logics' target and collected flag (and
/// the drift chain and the collisions prefab's flag), all six outro values
/// and the disqualified logic's family reason. Every main logic's query is
/// created querying, the drift one from its collisions sub-prefab.
#[test]
fn installed_activity_modes_prepare_and_present_their_values() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    use nfs_content::events::activities::{
        DISQUALIFIED, DRIFT_CORNER_MAIN, DRIFT_CORNER_OUTRO, SPEED_RUN_LAUNCH, SPEED_RUN_MAIN,
        SPEED_RUN_OUTRO,
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let content = Content::prepare(&mut index).unwrap();
    let modes = content.modes().expect("activity modes");
    assert_eq!(modes.len(), content.activities().len());
    // The events scene's presence logics the runs swap at the release.
    for kind in [
        crate::collectibles::Presence::InMode,
        crate::collectibles::Presence::Cooldown,
    ] {
        assert!(content.has_presence(kind), "{kind:?}");
    }
    for activity in content.activities() {
        let mode = modes.mode(activity.key).unwrap();
        let (record, target) = match activity.family {
            Family::SpeedRun => (
                Record::SpeedRun { time_ms: 20_000 },
                Target::SpeedRun {
                    seconds: 30.,
                    ms: 30_000,
                },
            ),
            Family::DriftCorner => (
                Record::DriftCorner { score: 4_000 },
                Target::DriftCorner { score: 3_000 },
            ),
        };
        let facts = replication::Facts {
            target: Some(target),
            record: Some(record),
            passed: Some(true),
            new_best: Some(true),
            event_rep: 500,
            family: Some(activity.family),
            facing: Some(true),
            ..Default::default()
        };
        for (index, logic) in mode.logics.iter().enumerate() {
            let expected = match logic.layout.blueprint.as_str() {
                SPEED_RUN_LAUNCH => 1,
                SPEED_RUN_MAIN => 2,
                DRIFT_CORNER_MAIN => 4,
                SPEED_RUN_OUTRO | DRIFT_CORNER_OUTRO => 6,
                DISQUALIFIED => 1,
                nfs_content::events::activities::NOTIFICATION_LOGIC => 1,
                _ => 0,
            };
            assert_eq!(
                modes.values(activity.key, index, &facts).len(),
                expected,
                "{} {}",
                activity.id,
                logic.layout.blueprint
            );
            let querying = matches!(
                logic.layout.blueprint.as_str(),
                SPEED_RUN_MAIN | DRIFT_CORNER_MAIN
            );
            assert_eq!(
                modes.collision_query(activity.key, index).is_some(),
                querying,
                "{}",
                logic.layout.blueprint
            );
            // The query (and, for drift corners, its flag) is declared by
            // the source the replication keys on: created querying.
            if let Some(query) = modes.collision_query(activity.key, index) {
                let field = &logic.layout.fields[query];
                let (asset, object) = match activity.family {
                    Family::SpeedRun => (SPEED_RUN_MAIN, 39),
                    Family::DriftCorner => ("gameplay/scoring/driftscorecollisionslogicprefab", 11),
                };
                assert_eq!((field.asset.as_str(), field.object), (asset, object));
                if activity.family == Family::DriftCorner {
                    let flag = &logic.layout.fields[query + 1];
                    assert_eq!(
                        (flag.kind, flag.asset.as_str(), flag.object),
                        (nfs_world::replication::entity::Kind::BoolProperty, asset, 1)
                    );
                }
            }
        }
        // Each notification area's logic (drift-corner gates, the speed
        // run's area): spawned for the area volume, its SyncedBool object 2
        // the facing flag.
        assert_eq!(
            activity.notification.is_some(),
            activity.family == Family::SpeedRun
        );
        for volume in activity.notification_volumes() {
            let index = modes
                .notification_logic(activity.key, volume)
                .unwrap_or_else(|| panic!("{} notification", activity.id));
            let layout = modes.layout(activity.key, index).unwrap();
            assert_eq!(
                layout.fields.iter().map(|f| f.kind).collect::<Vec<_>>(),
                [
                    nfs_world::replication::entity::Kind::Root,
                    nfs_world::replication::entity::Kind::RpcReference,
                    nfs_world::replication::entity::Kind::BoolProperty,
                ]
            );
            assert_eq!(
                modes.values(activity.key, index, &facts),
                [(2, crate::event_logic::Value::Bool(true))]
            );
            eprintln!(
                "{} notification {:?} sub {}",
                activity.id,
                (layout.asset.type_id, layout.asset.local_index),
                layout.sub_id
            );
        }
        // One notification logic per area, none other.
        assert_eq!(
            mode.logics
                .iter()
                .filter(
                    |l| l.layout.blueprint == nfs_content::events::activities::NOTIFICATION_LOGIC
                )
                .count(),
            activity.notification_volumes().count(),
            "{}",
            activity.id
        );
        assert_eq!(mode.started.len(), 1, "{}", activity.id);
        // Every mode authors the leaving prefab's DNF-triggered transition,
        // its leave logic and the instance's screenshot logic; speed runs
        // also the waypoints' DNF transition with its time-out, the restart
        // logic and the countdown's scripted-input hold.
        let roles = modes.roles(activity.key).unwrap();
        assert!(roles.dnf_triggered.is_some(), "{}", activity.id);
        for blueprint in [
            "gameplay/gamemodes/leaveeventlogic",
            "gameplay/activities/activityscreenshotlogic",
        ] {
            assert!(
                modes.logic_named(activity.key, blueprint).is_some(),
                "{blueprint}"
            );
        }
        let speed_run = activity.family == Family::SpeedRun;
        assert_eq!(roles.dnf.is_some(), speed_run, "{}", activity.id);
        assert_eq!(
            modes
                .logic_named(activity.key, "gameplay/gamemodes/restarteventlogic")
                .is_some(),
            speed_run
        );
        if speed_run {
            eprintln!(
                "{} DNF time-out {:?}",
                activity.id,
                modes.dnf_timeout(activity.key)
            );
            assert!(modes.dnf_timeout(activity.key).is_some());
            let goals = modes.held(activity.key, roles.countdown.unwrap()).unwrap();
            let [nfs_world::replication::Initial::ScriptedInputGoal(goal)] = goals.as_slice()
            else {
                panic!("{}: one countdown goal", activity.id)
            };
            assert_eq!(
                (goal.throttle, goal.steering, goal.brake, goal.handbrake),
                (
                    1f32.to_bits(),
                    0f32.to_bits(),
                    1f32.to_bits(),
                    1f32.to_bits()
                )
            );
            assert!(modes.held(activity.key, roles.main).unwrap().is_empty());
        }
    }
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`): the drift corner's
/// 0.1 s chain loop walks the host world's one delay queue with the
/// participant's free-roam acquisition and driving-style sessions (the
/// 2026-11-02 delay trace: one list per realm, fixed 1/30 s ticks). Alone
/// it adds every third tick; with the driving-style drift loop behind it in
/// the same walk, every second tick, the 2:1 zig-zag of the official drift
/// series.
#[test]
fn installed_drift_corner_chain_shares_the_world_walk_with_free_roam_scoring() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    use nfs_world::scoring::{
        delay::Sequence,
        interpreter::{Inputs, Session, walk_delays},
        value::Value,
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let score = index.drift_corner_score().unwrap();
    let scoring = crate::scoring::Content::new(std::sync::Arc::new(
        index.scoring_content("levels/genesis01/gameplay").unwrap(),
    ))
    .unwrap();
    let car = |now: f64| {
        let mut vehicle = nfs_world::scoring::interpreter::Vehicle::from_motion(
            1,
            &nfs_world::replication::vehicle::chassis::Motion {
                identity: 0,
                revision: 0,
                position: [0., 0., 0.],
                quaternion: [0., 0., 0., 1.],
                velocity: [11.5, 0., 16.4],
                angular_velocity: [0., 1.2, 0.],
            },
        )
        .unwrap();
        vehicle.airborne = Some(false);
        vehicle.state_3c230e35 = Some(false);
        Inputs {
            participant: 7,
            vehicle: Some(vehicle),
            others: vec![],
            participants: vec![],
            road: None,
            stats: None,
            now,
            time_scale: crate::scoring::TIME_SCALE,
        }
    };
    // The ticks at which the drift chain grew, over a 4 s slide.
    let run = |free_roam: bool| -> Vec<u64> {
        let sequence = Sequence::new();
        let mut drift = Session::new(std::sync::Arc::clone(&score.program)).unwrap();
        drift.share_delay_sequence(&sequence).unwrap();
        let mut sessions = vec![];
        if free_roam {
            for which in crate::scoring::Which::FREE_ROAM {
                sessions.push(scoring.start(which, &car(0.), &sequence).unwrap().0);
            }
        }
        drift.start(&car(0.)).unwrap();
        let (mut chain, mut grew) = (0, vec![]);
        for tick in 1..=120u64 {
            let inputs = car(tick as f64 / 30.);
            let mut outputs = vec![drift.tick_queries(1. / 30., &inputs).unwrap()];
            for session in &mut sessions {
                session.tick_queries(1. / 30., &inputs).unwrap();
            }
            let mut walked: Vec<(&mut Session, &Inputs)> = vec![(&mut drift, &inputs)];
            walked.extend(sessions.iter_mut().map(|s| (s, &inputs)));
            outputs.extend(
                walk_delays(&mut walked, 1. / 30.)
                    .unwrap()
                    .into_iter()
                    .filter(|(i, _)| *i == 0)
                    .map(|(_, o)| o),
            );
            let last = outputs
                .iter()
                .flat_map(|o| &o.synced)
                .filter(|(n, _)| *n == score.chain)
                .filter_map(|(_, v)| match v {
                    Value::Integer(v) => Some(*v),
                    _ => None,
                })
                .next_back();
            if let Some(value) = last {
                if value > chain {
                    grew.push(tick);
                }
                chain = value;
            }
        }
        grew
    };
    let periods = |ticks: &[u64]| -> Vec<u64> { ticks.windows(2).map(|w| w[1] - w[0]).collect() };
    let alone = run(false);
    let shared = run(true);
    eprintln!("alone {alone:?}\nshared {shared:?}");
    assert!(alone.len() > 10 && shared.len() > 10);
    assert!(periods(&alone).iter().skip(1).all(|&p| p == 3), "{alone:?}");
    assert!(
        periods(&shared).iter().skip(1).all(|&p| p == 2),
        "{shared:?}"
    );
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`): the host assigns
/// every installed activity's volumes, launch volumes among the activity
/// memberships and drift-corner gates among the spot memberships. With the
/// gates required among the activity memberships (the earlier check) the
/// server left every activity inert on the installed game ("activity
/// volumes are not assigned", restart lane 2026-11-03).
#[test]
fn installed_activity_volumes_are_all_assigned() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let content = Content::prepare(&mut index).unwrap();
    // Preparation checked each activity's wall layout (speed runs Time and
    // REP, drift corners Score and REP). E1288: REP 500 on every official
    // free-roam row (drift corner 1093714997 among them).
    let corners = content.corner_walls();
    assert_eq!(corners.len(), 10);
    assert!(corners.values().all(|&rep| rep == 500), "{corners:?}");
    assert!(corners.contains_key(&1_093_714_997), "{corners:?}");
    let volumes = crate::prologue::volumes::WorldVolumes::prepare(&mut index).unwrap();
    content
        .check_volumes(&volumes.activities, &volumes.spots)
        .unwrap();
    // Drift gates and the speed runs' notification areas (10) are spot
    // memberships, published like every `activitynotificationarea`.
    let gates: BTreeSet<_> = content
        .activities()
        .iter()
        .flat_map(|a| a.notification_volumes())
        .collect();
    let areas = content
        .activities()
        .iter()
        .filter_map(|a| a.notification.as_ref())
        .filter(|n| volumes.spots.contains(&n.volume))
        .count();
    assert_eq!(areas, 10);
    assert!(!gates.is_empty());
    assert!(gates.iter().all(|g| !volumes.activities.contains(g)));
    assert!(
        content
            .check_volumes(&volumes.activities, &volumes.activities)
            .is_err()
    );
}

// Executes: ACT-SPD-003
// Spec: ACT-SPD-003
#[test]
fn executes_act_spd_003() {
    crate::feature_steps::example(
        include_str!("../../../../specs/activities/speed-runs.feature"),
        "ACT-SPD-003",
        &[
            "Given the speed-run start area is active",
            "When the car rolls through, stops facing away, then turns toward the route",
            "Then the server waits during the rolling approach, reports the wrong direction while stopped and launches when aligned",
        ],
        a_standing_start_facing_the_course_launches_and_a_wrong_way_start_warns,
    );
}

// Executes: ACT-SPD-004
// Spec: ACT-SPD-004
#[test]
fn executes_act_spd_004() {
    crate::feature_steps::example(
        include_str!("../../../../specs/activities/speed-runs.feature"),
        "ACT-SPD-004",
        &[
            "Given a driver is starting a speed run with ordered checkpoints",
            "When checkpoint crossings arrive during the countdown, out of order, repeated or from another driver",
            "Then only the driver’s expected crossing during the timed run advances the checkpoint count",
        ],
        checkpoints_out_of_order_or_outside_the_main_state_are_ignored,
    );
}

// Executes: ACT-DRF-003
// Spec: ACT-DRF-003
#[test]
fn executes_act_drf_003() {
    crate::feature_steps::example(
        include_str!("../../../../specs/activities/drift-corners.feature"),
        "ACT-DRF-003",
        &[
            "Given the drift corner has a gate that marks the approach direction",
            "When a free-roaming driver crosses the gate facing that direction and enters the corner less than ten seconds after leaving the gate",
            "Then the drift corner starts",
            "When a driver leaves the gate without ever facing the marked direction, reaches the corner ten seconds or more after leaving the gate, or is already in another event",
            "Then the drift corner does not start",
        ],
        a_drift_corner_launches_only_when_armed_by_a_gate_entered_facing_it,
    );
}
