// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_world::{game_mode::Arguments, participants::HostRpc};
use std::sync::Arc;

const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/police/cooldown-progress.feature"
));

struct Chase {
    listener: PlayerListener,
    mode: u16,
    cop: u16,
}

impl Chase {
    fn new(seconds: u32) -> Self {
        let (mut listener, _, pursued, cops) = hosted(1);
        // Keep the remaining pursuit rules and its normal entry path. Each
        // case specifies the duration returned by the game's evade-time curve.
        let content = Arc::make_mut(listener.progression.as_mut().unwrap());
        let hosting = Arc::make_mut(&mut content.pursuit.as_mut().unwrap().0);
        let rules = Arc::make_mut(&mut hosting.rules);
        for (_, duration) in &mut rules.evade_time.points {
            *duration = seconds as f32;
        }
        trigger_after_smashes(&mut listener, 1000, cops[0], pursued, 4);
        listener.advance_pursuit(1000).unwrap();
        let mode = listener.pursuit.session.as_ref().unwrap().1.ids[&Ghost::Mode];
        let cop = cops[0];
        unseen(&mut listener, 1100, cop);
        Self {
            listener,
            mode,
            cop,
        }
    }

    fn send(&mut self, walk: u64) {
        publish_walk(&mut self.listener, walk);
    }

    fn start(&mut self) -> u64 {
        for walk in 33..600 {
            self.send(walk);
            if session(&self.listener).state() == pursuit::State::Cooldown {
                return walk;
            }
        }
        panic!("no cooldown");
    }

    fn values(&self) -> Vec<f32> {
        self.listener
            .outbound
            .entries
            .iter()
            .flat_map(|(s, _)| gauge_readings(s, self.mode, 23))
            .collect()
    }

    fn with_call(&self, matches: impl Fn(&HostRpc) -> bool) -> Vec<f32> {
        self.listener
            .outbound
            .entries
            .iter()
            .filter(|(_, cs)| cs.iter().any(&matches))
            .flat_map(|(s, _)| gauge_readings(s, self.mode, 23))
            .collect()
    }

    fn reading(&self) -> f32 {
        let [reading]: [f32; 1] = self
            .values()
            .try_into()
            .expect("one cooldown reading in the published update");
        reading
    }
}

// Executes: PUR-HUD-CDP-001
// Spec: PUR-HUD-CDP-001
#[test]
fn executes_pur_hud_cdp_001() {
    crate::feature_steps::run(
        FEATURE,
        "PUR-HUD-CDP-001",
        || (None, 0.0),
        |(chase, advance), kind, text| {
            if let ("Given", Some(duration)) = (
                kind,
                text.strip_prefix("the racer is hidden in a ")
                    .and_then(|s| s.strip_suffix("-second cooldown")),
            ) {
                *chase = Some(Chase::new(duration.parse().unwrap()));
            } else if (kind, text) == ("When", "another thirtieth of a second of cooldown passes") {
                let c = chase.as_mut().unwrap();
                let start = c.start();
                c.send(start + 1);
                let earlier = c.reading();
                c.send(start + 2);
                *advance = c.reading() - earlier;
            } else if let ("Then", Some(points)) = (
                kind,
                text.strip_prefix("the bar advances by ").and_then(|s| {
                    s.strip_suffix(" percentage points, rounded to four decimal places")
                }),
            ) {
                let points: f32 = points.parse().unwrap();
                assert_eq!((*advance * 1_000_000.0).round(), (points * 10000.0).round());
            } else {
                return false;
            }
            true
        },
    );
}

// Executes: PUR-HUD-CDP-002
// Spec: PUR-HUD-CDP-002
#[test]
fn executes_pur_hud_cdp_002() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-CDP-002",
        &[
            "Given the racer has just entered a ten-second cooldown",
            "When the server sends the start after two thirtieths of a second of cooldown time",
            "Then the racer receives the timer and one bar reading showing 0.67 percent, rounded to two decimal places",
        ],
        || {
            let start = Chase::new(10).start();
            let mut c = Chase::new(10);
            for walk in 33..start {
                c.send(walk);
            }
            c.send(start + 2);
            let value = c.reading();
            assert_eq!((value * 10000.0).round(), 67.0);
            assert_eq!(
                c.with_call(
                    |rpc| matches!(rpc,HostRpc::GameMode(call) if call.target==c.mode
            && matches!(call.arguments,Arguments::TimerStart{length,..} if length==10f32.to_bits()))
                ),
                [value]
            );
        },
    );
}

// Executes: PUR-HUD-CDP-003
// Spec: PUR-HUD-CDP-003
#[test]
fn executes_pur_hud_cdp_003() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-CDP-003",
        &[
            "Given the racer stays hidden during a fifteen-second cooldown",
            "When updates arrive a tenth of a second apart",
            "Then each update has one reading and the bar advances by two thirds of a percentage point",
        ],
        || {
            let mut c = Chase::new(15);
            let start = c.start();
            let mut previous = 0.0;
            for i in 1..150 {
                c.send(start + 3 * i);
                let value = c.reading();
                assert!((value - previous - 0.1 / 15.0).abs() < 0.000001);
                previous = value;
            }
        },
    );
}

// Executes: PUR-HUD-CDP-004
// Spec: PUR-HUD-CDP-004
#[test]
fn executes_pur_hud_cdp_004() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-CDP-004",
        &[
            "Given the racer stays hidden until the cooldown runs out",
            "When the racer receives the escape result",
            "Then the bar resets to zero in that update",
            "Then the racer never receives a full bar or a later cooldown reading",
        ],
        || {
            let mut c = Chase::new(15);
            let start = c.start();
            for elapsed in 1..450 {
                c.send(start + elapsed);
                let value = c.reading();
                assert!(value > 0.0 && value < 1.0);
                if elapsed == 449 {
                    assert_eq!((value * 10000.0).round(), 9978.0);
                }
            }
            c.send(start + 450);
            assert_eq!(c.values(), [0.0]);
            assert_eq!(
                c.with_call(
                    |rpc| matches!(rpc,HostRpc::Event(f) if f.target.ghost==c.mode
            && f.target.entity==5 && f.events.as_slice()==[3])
                ),
                [0.0]
            );
            for elapsed in [451, 455, 462] {
                c.send(start + elapsed);
                assert!(c.values().is_empty());
            }
        },
    );
}

// Executes: PUR-HUD-CDP-005
// Spec: PUR-HUD-CDP-005
#[test]
fn executes_pur_hud_cdp_005() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-CDP-005",
        &[
            "Given the racer has made progress toward escaping",
            "When police spot the racer and the chase resumes",
            "Then the chase update clears the bar to zero",
            "Then the bar stays clear while the chase continues",
        ],
        || {
            let mut c = Chase::new(10);
            let start = c.start();
            c.send(start + 30);
            assert!(c.reading() > 0.0);
            c.listener.pursuit.inputs.push((
                ((start + 30) * 1000).div_ceil(30) + 1,
                Claim::Input(ClientInput::Visibility {
                    method: 2,
                    participant: c.cop,
                }),
            ));
            for elapsed in 31..200 {
                c.send(start + elapsed);
                if session(&c.listener).state() != pursuit::State::Active {
                    continue;
                }
                assert_eq!(c.values(), [0.0]);
                assert_eq!(
                    c.with_call(
                        |rpc| matches!(rpc,HostRpc::Event(f) if f.target.ghost==c.mode
                && f.target.entity==1 && f.events.as_slice()==[54,56,57])
                    ),
                    [0.0]
                );
                for extra in [1, 3, 7] {
                    c.send(start + elapsed + extra);
                    assert!(c.values().is_empty());
                }
                return;
            }
            panic!("cop did not re-spot the racer");
        },
    );
}

impl Chase {
    fn add_racer_car(&mut self) -> u16 {
        let participant = self.listener.pursuit.session.as_ref().unwrap().2;
        let owner = nfs_world::sequences::Owner {
            connection: HOST_SELECTOR as u8,
            persona: 100,
            participant,
        };
        let car = crate::net::players::crashing::tests::car(&mut self.listener, owner);
        self.listener.world_cars.insert(car, (participant, true));
        crate::net::players::events::tests::enter_free_roam(&mut self.listener, participant);
        self.report_crash(car, 1000, false);
        car
    }

    fn report_crash(&mut self, car: u16, at_ms: u64, crashed: bool) {
        use nfs_world::replication::vehicle::Vector;
        let (_, mut position, _) = self
            .listener
            .traffic_population
            .as_ref()
            .unwrap()
            .cop_motions()[0];
        // The officer cannot arrest the stopped racer or see them from here.
        position[0] += 300.0;
        let mut sample = self
            .listener
            .players
            .vehicle_physics(HOST_SELECTOR as u8, 100, car)
            .unwrap();
        sample.position = Vector::from_position(position, [0.0; 3], 7).unwrap();
        sample.controls.flags[0] = crashed;
        sample.identity_words = [0, 0, at_ms as u32];
        let packet = crate::net::players::test_wire::movement(&[(car, sample)]);
        self.listener.received_ms = Some(at_ms);
        assert!(self.listener.frame(nfs_world::application::Queued {
            advertised: None,
            frame: at_ms as u16,
            data: packet.span(),
        }));
        self.listener.received_ms = None;
        let received = self
            .listener
            .players
            .physics_at(car, at_ms as f64)
            .expect("accepted movement report");
        assert_eq!(received.controls.is_crashed(), crashed);
    }

    fn timer_starts(&self) -> Vec<(f32, f32)> {
        self.listener
            .outbound
            .entries
            .iter()
            .flat_map(|(_, calls)| calls)
            .filter_map(|rpc| match rpc {
                HostRpc::GameMode(call) if call.target == self.mode => match call.arguments {
                    Arguments::TimerStart { start, length } => {
                        Some((f32::from_bits(start), f32::from_bits(length)))
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }
}

// Executes: PUR-HUD-CDP-006
// Spec: PUR-HUD-CDP-006
#[test]
fn executes_pur_hud_cdp_006() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-CDP-006",
        &[
            "Given the racer has stayed hidden for two seconds of a ten-second cooldown",
            "When the racer's car crashes",
            "Then the timer restarts with 23 seconds left",
            "Then the bar shows the time already spent hidden against the new 25-second cooldown",
            "Then the racer escapes after the extended cooldown runs out",
        ],
        || {
            let mut c = Chase::new(10);
            let car = c.add_racer_car();
            let start = c.start();
            for elapsed in (3..=57).step_by(3) {
                c.send(start + elapsed);
            }
            c.send(start + 59);
            assert!((c.reading() - 59.0 / 30.0 / 10.0).abs() < 0.000001);
            let crash_walk = start + 61;
            // The next send covers three checks. The crash arrives on
            // the middle check, which supplies the timer's start stamp.
            c.report_crash(car, (crash_walk * 1000) / 30, true);
            c.send(start + 62);
            assert_eq!(
                c.timer_starts(),
                [((crash_walk as f64 / 30.0) as f32, 23.0)]
            );
            assert!((c.reading() - (62.0 / 30.0) / 25.0).abs() < 0.000001);
            for walk in (start + 65..=start + 749).step_by(3) {
                c.send(walk);
                assert_eq!(session(&c.listener).state(), pursuit::State::Cooldown);
                assert!(c.timer_starts().is_empty());
            }
            c.send(start + 750);
            assert_eq!(session(&c.listener).state(), pursuit::State::Cooldown);
            c.send(start + 751);
            assert_eq!(
                session(&c.listener).pursuit().result().unwrap().outcome,
                pursuit::Outcome::Evaded
            );
            assert_eq!(c.values(), [0.0]);
        },
    );
}

// Executes: PUR-HUD-CDP-007
// Spec: PUR-HUD-CDP-007
#[test]
fn executes_pur_hud_cdp_007() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-CDP-007",
        &[
            "Given the racer's car has crashed during cooldown and the timer has restarted",
            "When the car stays crashed through more updates",
            "Then the timer keeps counting down without another penalty",
            "When the car recovers and crashes again",
            "Then the remaining time increases by another fifteen seconds",
        ],
        || {
            let mut c = Chase::new(10);
            let car = c.add_racer_car();
            let start = c.start();
            for elapsed in (3..=30).step_by(3) {
                c.send(start + elapsed);
            }
            c.report_crash(car, ((start + 31) * 1000) / 30, true);
            c.send(start + 31);
            assert_eq!(c.timer_starts().len(), 1);
            for elapsed in [34, 37, 40] {
                c.report_crash(car, ((start + elapsed) * 1000) / 30, true);
                c.send(start + elapsed);
                assert!(c.timer_starts().is_empty());
                assert!((c.reading() - elapsed as f32 / 30.0 / 25.0).abs() < 0.000001);
            }
            // Both reports reach the next publication, on successive checks.
            c.report_crash(car, ((start + 41) * 1000) / 30, false);
            c.report_crash(car, ((start + 42) * 1000) / 30, true);
            c.send(start + 43);
            let [(at, remaining)]: [(f32, f32); 1] =
                c.timer_starts().try_into().expect("one fresh restart");
            assert_eq!(at, ((start + 42) as f64 / 30.0) as f32);
            assert!((remaining - (40.0 - 41.0 / 30.0)).abs() < 0.00001);
            assert!((c.reading() - (43.0 / 30.0) / 40.0).abs() < 0.000001);
        },
    );
}
