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
