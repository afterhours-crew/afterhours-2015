// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::feature_steps;
use crate::scoring::{Content, Which};
use nfs_content::{Options, assets::AssetIndex};
use nfs_services::reputation::Scores;
use nfs_world::scoring::interpreter::Inputs;
use nfs_world::{
    replication::vehicle::chassis::Motion,
    scoring::{
        delay::Sequence,
        donut::Controls,
        interpreter::{Award, Session, Vehicle, walk_delays},
        road::Sample,
    },
};
use std::sync::{Arc, OnceLock};

mod driver;
mod queries;

const DT: f32 = 1.0 / 30.0;

fn content() -> &'static Content {
    static CONTENT: OnceLock<Content> = OnceLock::new();
    CONTENT.get_or_init(|| {
        let dir = nfs_content::installed_fixture::game_dir()
            .expect("set AFTERHOURS_GAME_DIR to the supported installation for this scenario");
        let mut index = AssetIndex::open(&dir, &Options::default()).unwrap();
        Content::new(Arc::new(
            index.scoring_content("levels/genesis01/gameplay").unwrap(),
        ))
        .unwrap()
    })
}

struct Drive {
    inputs: Inputs,
    acquisition: Session,
    scoring: Session,
    awards: Vec<Award>,
}

impl Drive {
    fn new() -> Self {
        let mut vehicle = Vehicle::from_motion(
            1,
            &Motion {
                identity: 0,
                revision: 0,
                quaternion: [0., 0., 0., 1.],
                position: [0.; 3],
                velocity: [0.; 3],
                angular_velocity: [0.; 3],
            },
        )
        .unwrap();
        vehicle.airborne = Some(false);
        vehicle.state_3c230e35 = Some(false);
        let inputs = Inputs {
            participant: 1,
            vehicle: Some(vehicle),
            others: vec![],
            participants: vec![],
            road: None,
            stats: None,
            now: 0.,
            time_scale: crate::scoring::TIME_SCALE,
        };
        let delays = Sequence::new();
        let (acquisition, _) = content()
            .start(Which::Acquisition, &inputs, &delays)
            .unwrap();
        let (scoring, started) = content().start(Which::Scoring, &inputs, &delays).unwrap();
        Self {
            inputs,
            acquisition,
            scoring,
            awards: started.awards,
        }
    }

    fn tick(&mut self) {
        self.inputs.now += f64::from(DT);
        self.acquisition.tick_queries(DT, &self.inputs).unwrap();
        self.awards
            .extend(self.scoring.tick_queries(DT, &self.inputs).unwrap().awards);
        let sessions = &mut [
            (&mut self.acquisition, &self.inputs),
            (&mut self.scoring, &self.inputs),
        ];
        for (index, out) in walk_delays(sessions, DT).unwrap() {
            if index == 1 {
                self.awards.extend(out.awards);
            }
        }
    }

    /// One walk as [`Self::tick`] runs it, returning the driving score's
    /// synchronized changes (the queries' first, then the delay walk's).
    fn tick_synced(&mut self) -> Vec<(u16, nfs_world::scoring::value::Value)> {
        self.inputs.now += f64::from(DT);
        self.acquisition.tick_queries(DT, &self.inputs).unwrap();
        let out = self.scoring.tick_queries(DT, &self.inputs).unwrap();
        self.awards.extend(out.awards);
        let mut synced = out.synced;
        let sessions = &mut [
            (&mut self.acquisition, &self.inputs),
            (&mut self.scoring, &self.inputs),
        ];
        for (index, out) in walk_delays(sessions, DT).unwrap() {
            if index == 1 {
                self.awards.extend(out.awards);
                synced.extend(out.synced);
            }
        }
        synced
    }

    fn straight(&mut self, frames: usize, speed: f32) {
        for _ in 0..frames {
            let car = self.inputs.vehicle.as_mut().unwrap();
            car.velocity = [0., 0., speed];
            car.transform[3][2] += speed * DT;
            if let Some(road) = &mut self.inputs.road {
                road.speed_metres_per_second = speed;
            }
            self.tick();
        }
    }

    fn bank(&self) -> Option<Scores> {
        content().credit(&self.awards).unwrap()
    }
}

// Executes: REP-SPD-001
// Spec: REP-SPD-001
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_rep_spd_001() {
    feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/rep/speed-and-outlaw-rep.feature"
        )),
        "REP-SPD-001",
        Drive::new,
        |drive, keyword, step| {
            match (keyword, step) {
                ("Given", step)
                    if step.starts_with(
                        "the driver is in free roam on a road with a posted limit of ",
                    ) =>
                {
                    let Some(limit) = step
                        .strip_prefix(
                            "the driver is in free roam on a road with a posted limit of ",
                        )
                        .and_then(|value| value.strip_suffix(" mph"))
                        .and_then(|value| value.parse::<f32>().ok())
                    else {
                        return false;
                    };
                    drive.inputs.road = Some(Sample {
                        speed_limit: limit,
                        speed_limit_override: None,
                        distance_to_segment: 1.,
                        speed_metres_per_second: 0.,
                        wrong_direction: false,
                    });
                    drive.straight(300, 12.);
                    drive.straight(210, 0.);
                    assert!(drive.bank().is_none_or(|scores| scores.speed == 0));
                }
                ("When", step) if step.starts_with("the driver holds ") => {
                    let Some((speed, seconds)) = step
                        .strip_prefix("the driver holds ")
                        .and_then(|value| {
                            value.strip_suffix(" seconds and then banks the driving score")
                        })
                        .and_then(|value| value.split_once(" mph for "))
                    else {
                        return false;
                    };
                    let (Ok(speed), Ok(seconds)) = (speed.parse::<f32>(), seconds.parse::<usize>())
                    else {
                        return false;
                    };
                    drive.straight(seconds * 30, speed * 0.44704);
                    drive.straight(210, 0.);
                }
                ("Then", "the driver's saved Speed REP stays the same") => {
                    assert!(drive.bank().is_none_or(|scores| scores.speed == 0));
                }
                ("Then", "the driver's saved Speed REP increases") => {
                    let bank = driver::saved_scores(
                        drive.bank().expect("driving program did not emit a bank"),
                    );
                    assert!(bank.speed > 0 && bank.total >= bank.speed, "{bank:?}");
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: REP-STY-002
// Spec: REP-STY-002
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_rep_sty_002() {
    feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/rep/style-rep.feature"
        )),
        "REP-STY-002",
        Drive::new,
        |drive, keyword, step| {
            match (keyword, step) {
                ("Given", "the car is in free roam with no other active Style award") => {
                    drive.straight(60, 0.);
                    assert!(drive.bank().is_none_or(|s| s.style == 0));
                }
                (
                    "When",
                    "the car slides sideways at walking pace through four full turns within one 15-second scoring window",
                ) => {
                    // E919: ~115 degrees/sec, 2–3.5 m/s, more than 70% lateral.
                    let yaw = -std::f32::consts::TAU / 3.2;
                    for frame in 0..384 {
                        let car = drive.inputs.vehicle.as_mut().unwrap();
                        let (sin, cos) = (yaw * frame as f32 * DT).sin_cos();
                        car.transform[0] = [cos, 0., -sin];
                        car.transform[2] = [sin, 0., cos];
                        car.velocity = [2.4 * cos + 1.8 * sin, 0., -2.4 * sin + 1.8 * cos];
                        for i in [0, 2] {
                            car.transform[3][i] += car.velocity[i] * DT;
                        }
                        car.angular_velocity = [0., yaw, 0.];
                        car.driver = Some(Controls {
                            steering: -1.,
                            throttle: 1.,
                            ..Default::default()
                        });
                        drive.tick();
                    }
                }
                ("When", "the driver banks the score") => {
                    let car = drive.inputs.vehicle.as_mut().unwrap();
                    car.driver = Some(Controls::default());
                    car.angular_velocity = [0.; 3];
                    drive.straight(210, 0.);
                }
                (
                    "Then",
                    "the driver receives one doughnut Style award for that 15-second window",
                ) => {
                    let style = drive
                        .awards
                        .iter()
                        .filter_map(|a| {
                            let scores = content().credit(std::slice::from_ref(a)).unwrap()?;
                            (scores.style > 0).then_some(scores.style)
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(style, [300]);
                    assert_eq!(driver::saved_scores(drive.bank().unwrap()).style, 300);
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: REP-SPD-002
// Spec: REP-SPD-002
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_rep_spd_002() {
    feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/rep/speed-and-outlaw-rep.feature"
        )),
        "REP-SPD-002",
        Drive::new,
        |d, keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "the driver is in free roam on a road with a defined traffic direction and a posted limit of 55 mph",
                ) => {
                    d.inputs.road = Some(Sample {
                        speed_limit: 55.,
                        speed_limit_override: None,
                        distance_to_segment: 1.,
                        speed_metres_per_second: 0.,
                        wrong_direction: false,
                    });
                    d.straight(300, 45.);
                    d.straight(210, 0.);
                    assert!(
                        d.bank().is_none_or(|s| s.outlaw == 0),
                        "the same speed with traffic must not earn Outlaw"
                    );
                    d.awards.clear();
                }
                (
                    "When",
                    "the driver banks a run of more than 75 metres against traffic above 20 mph",
                ) => {
                    d.inputs.road.as_mut().unwrap().wrong_direction = true;
                    d.straight(300, 45.);
                    d.inputs.road.as_mut().unwrap().wrong_direction = false;
                    d.straight(210, 0.);
                }
                (
                    "Then",
                    "the driver earns Outlaw REP when their speed also meets the award threshold of 1.5 times the posted limit",
                ) => {
                    assert!(driver::saved_scores(d.bank().unwrap()).outlaw > 0)
                }
                (
                    "Then",
                    "a shorter run or a run below that award speed earns no wrong-way REP",
                ) => {
                    // At 30 Hz these runs cover 73.5 metres at about 101 mph
                    // and 300 metres at about 67 mph on the same 55 mph road.
                    for (frames, speed) in [(49, 45.), (300, 30.)] {
                        let mut other = Drive::new();
                        other.inputs.road = d.inputs.road;
                        other.inputs.road.as_mut().unwrap().wrong_direction = true;
                        other.straight(frames, speed);
                        other.inputs.road.as_mut().unwrap().wrong_direction = false;
                        other.straight(210, 0.);
                        assert!(other.bank().is_none_or(|scores| scores.outlaw == 0));
                    }
                }
                _ => return false,
            }
            true
        },
    );
}

// No scenario states how long the Speed award flag stays on; the drive is
// REP-SPD-001's second example.
// OBSERVED, installed gameplay/scoring/speedcategoryscoringlogic: one event of
// its high-speed logic sets Bool 23 and starts Delay 29 (0.5 s, world time);
// the delay's Out clears the Bool, and the Bool feeds SyncedBool 5, the
// Speed award flag of the score object. OBSERVED, official recording E1285:
// the flag is on for 497 to 504 ms in all 27 pulses between 2,650,000 and
// 3,320,000 ms.
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn the_speed_award_flag_stays_on_for_the_installed_half_second() {
    use nfs_world::scoring::value::Value;
    let mut drive = Drive::new();
    drive.inputs.road = Some(Sample {
        speed_limit: 35.,
        speed_limit_override: None,
        distance_to_segment: 1.,
        speed_metres_per_second: 0.,
        wrong_direction: false,
    });
    let program = content().program(Which::Scoring).unwrap();
    let flag = program
        .nodes
        .iter()
        .position(|node| {
            node.identity.asset == "gameplay/scoring/speedcategoryscoringlogic"
                && node.identity.index == 5
        })
        .expect("the Speed award flag of the installed driving score");
    let flag = u16::try_from(flag).unwrap();
    // REP-SPD-001's second example, twice: 67 mph on a 35 mph road for ten
    // seconds, then standing until the bank.
    let mut edges = Vec::new();
    let mut walk = 0_u32;
    for (frames, speed) in [
        (300, 67. * 0.44704),
        (210, 0.),
        (300, 67. * 0.44704),
        (210, 0.),
    ] {
        for _ in 0..frames {
            let car = drive.inputs.vehicle.as_mut().unwrap();
            car.velocity = [0., 0., speed];
            car.transform[3][2] += speed * DT;
            drive.inputs.road.as_mut().unwrap().speed_metres_per_second = speed;
            for (node, value) in drive.tick_synced() {
                if node == flag
                    && let Value::Boolean(on) = value
                {
                    edges.push((walk, on));
                }
            }
            walk += 1;
        }
    }
    let pulses: Vec<u32> = edges
        .chunks(2)
        .map(|pair| {
            assert!(pair.len() == 2 && pair[0].1 && !pair[1].1, "{edges:?}");
            pair[1].0 - pair[0].0
        })
        .collect();
    assert!(
        !pulses.is_empty(),
        "the drive never raised the Speed award flag"
    );
    // 0.5 s on the 1/30 s walks.
    assert!(pulses.iter().all(|&walks| walks == 15), "{edges:?}");
}

impl Drive {
    /// The story harness's constructed slide as the server reads it in the
    /// story case won-activity-dq (research
    /// `tools/refplay/src/reactive_story/slide.rs`: 11.5 m/s to the right
    /// and 16.4 m/s forward, yaw rate 1.2, steering and throttle held; the
    /// case's `scoring vehicle sample` rows give lateral 11.478182 and
    /// forward 16.388395 after the movement report's own rounding) for
    /// `walks` scoring walks after an approach at 15 m/s, then its straight
    /// at 20 m/s until the chain has banked.
    fn slide(&mut self, walks: usize) {
        self.slide_after(60, walks);
    }

    /// [`Self::slide`] with the approach's length in walks given, so that
    /// the slide's first walk can fall on either parity of the walks counted
    /// from this drive's start.
    fn slide_after(&mut self, approach: usize, walks: usize) {
        self.straight(approach, 15.);
        for _ in 0..walks {
            let car = self.inputs.vehicle.as_mut().unwrap();
            car.velocity = [11.478_182, 0., 16.388_395];
            car.angular_velocity = [0., 1.199_218_8, 0.];
            car.driver = Some(Controls {
                steering: 1.,
                throttle: 1.,
                ..Default::default()
            });
            for i in [0, 2] {
                car.transform[3][i] += car.velocity[i] * DT;
            }
            self.tick();
        }
        let car = self.inputs.vehicle.as_mut().unwrap();
        car.angular_velocity = [0.; 3];
        car.driver = Some(Controls::default());
        self.straight(240, 20.);
    }
}

/// What the installed driving score banks for the story harness's slide
/// follows the scoring walks that read the slide: how many, and for an odd
/// count also on which walk the slide begins. In the short slides below
/// every second walk adds one step of 3.2894406 to the drift score and the
/// bank is the whole number below it (12 steps 39 ... 19 steps 62). The
/// story case won-activity-dq banked Style 46, 49 and 52 on three server
/// builds whose slides lasted 980, 1,030 and 1,080 ms. OBSERVED in its
/// scoring trace: 15 steps on a 49 build and 16 on a 52 build. INFERRED:
/// 14 steps on the 46 builds, from the amount and the table below; no 46
/// build was run with the scoring trace. The slide's length follows the
/// host frame on which the harness sees the drift corner's logic, so those
/// builds differ in the drive, not in the scoring. No scenario states the
/// drift step, so none is cited.
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn a_slide_banks_style_by_the_walks_that_read_it() {
    let style = |walks| {
        let mut drive = Drive::new();
        drive.slide(walks);
        let banked = drive.bank().expect("the slide banks");
        assert_eq!(
            (banked.speed, banked.build, banked.crew, banked.outlaw),
            (0, 0, 0, 0)
        );
        banked.style
    };
    let banked: Vec<(usize, i32)> = (24..=38).map(|walks| (walks, style(walks))).collect();
    eprintln!("slide walks and Style banked: {banked:?}");
    assert_eq!(
        banked,
        [
            (24, 39),
            (25, 42),
            (26, 42),
            (27, 46),
            (28, 46),
            (29, 49),
            (30, 49),
            (31, 52),
            (32, 52),
            (33, 55),
            (34, 55),
            (35, 59),
            (36, 59),
            (37, 62),
            (38, 62),
        ]
    );
    // The passing visit of won-activity-pass slides for 4,500 ms of harness
    // time and banked 174 and 175 on two server builds whose visits began
    // 50 ms apart in world time. Measured here, after the 60 approach walks
    // of `slide`: 133 and 134 walks bank 174, 135 and 136 bank 175. That
    // is not what separates the case's two amounts. OBSERVED in the two
    // builds' scoring traces: the slide spans 90 host frames in both, 135
    // walks by the scoring clock's rule (an advance ran on 85 and 86 of
    // the 90; the walks of a frame without one run in the next advance);
    // the 175 build holds 68 steps of the drift score and the 174 build
    // 67. The amounts differ by the walk the slide begins on, which the
    // rows after this table measure.
    let long: Vec<(usize, i32)> = (133..=138).map(|walks| (walks, style(walks))).collect();
    eprintln!("long slide walks and Style banked: {long:?}");
    assert_eq!(
        long,
        [
            (133, 174),
            (134, 174),
            (135, 175),
            (136, 175),
            (137, 176),
            (138, 176)
        ]
    );
    // The same slide begun one walk later. Measured here on the installed
    // driving score: a slide of an odd number of walks banks one of two
    // amounts by the parity of the walk it begins on (29 walks 49 or 46,
    // 31 walks 52 or 49, 135 walks 175 or 174), and a slide of an even
    // number of walks banks one amount at either parity. Approaches of 62
    // and 63 walks repeat 60 and 61. In this drive the parity is counted
    // from the drive's start; in the server the walks run on the absolute
    // 1/30 s grid of world time. OBSERVED in four story traces (two of
    // won-activity-pass, two of won-activity-dq): the steps logged in each
    // host frame equal the even-numbered grid walks run in that frame.
    // NOT established: whether a step on every second walk, fixed to walk
    // parity and not to the slide's own start, is the game's rule or this
    // interpreter's. The step rule is run in the interpreter here; it was
    // not read in the installed logic.
    let after = |approach: usize| -> Vec<(usize, i32)> {
        [28, 29, 30, 31, 32, 134, 135, 136]
            .into_iter()
            .map(|walks| {
                let mut drive = Drive::new();
                drive.slide_after(approach, walks);
                let banked = drive.bank().expect("the slide banks");
                assert_eq!(
                    (banked.speed, banked.build, banked.crew, banked.outlaw),
                    (0, 0, 0, 0)
                );
                (walks, banked.style)
            })
            .collect()
    };
    let even_start = [
        (28, 46),
        (29, 49),
        (30, 49),
        (31, 52),
        (32, 52),
        (134, 174),
        (135, 175),
        (136, 175),
    ];
    let odd_start = [
        (28, 46),
        (29, 46),
        (30, 49),
        (31, 49),
        (32, 52),
        (134, 174),
        (135, 174),
        (136, 175),
    ];
    for approach in [60, 61, 62, 63] {
        let banked = after(approach);
        eprintln!("approach {approach} walks, slide walks and Style banked: {banked:?}");
        let expected = if approach % 2 == 0 {
            even_start
        } else {
            odd_start
        };
        assert_eq!(banked, expected, "approach {approach}");
    }
}
