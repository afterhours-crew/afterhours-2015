// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::feature_steps;
use crate::pursuit::tracker::WALK_SECONDS;

const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/police/pull-over-time-limits.feature"
));

fn set_speed(session: &mut Session, mph: f32) {
    session.set_walk_inputs(WalkInputs {
        prompt: Some((Some(mph), crate::pursuit::tests::prompt_rules())),
        bust: None,
    });
}

fn prompt_flag(value: bool) -> Carrier {
    Carrier::Bool { field: 9, value }
}

// Executes: PUR-ACT-CLK-001
// Spec: PUR-ACT-CLK-001
#[test]
fn executes_pur_act_clk_001() {
    feature_steps::run(
        FEATURE,
        "PUR-ACT-CLK-001",
        || start(401, 2257, range(0, 4), &[], None).0,
        |session, kind, step| {
            match (kind, step) {
                (
                    "Given",
                    "the driver has had 10 seconds to pull over and the prompt is hidden",
                )
                | (
                    "Given",
                    "the driver has had 10 seconds to pull over and the prompt is visible",
                ) => {
                    let visible = step.ends_with("visible");
                    let speed = if visible { 0.0 } else { 60.0 };
                    session
                        .prompt(10.0, Some(speed), &crate::pursuit::tests::prompt_rules())
                        .unwrap();
                    assert_eq!(session.pursuit().prompt_clock, 10.0);
                    assert_eq!(session.surrender_prompt, Some(visible));
                    set_speed(session, speed);
                }
                ("When", "one more pursuit update runs") => {
                    session.frame_walks(12.0, &[], &[]).unwrap();
                    session.frame_walks(12.1, &[12.1], &[]).unwrap();
                }
                ("Then", "the time spent waiting increases by the duration of that update") => {
                    assert_eq!(session.pursuit().prompt_clock, 10.0 + WALK_SECONDS);
                }
                _ => return false,
            }
            true
        },
    );
}

fn chase_at_time_limit(stops: bool, limit: u16) {
    let (mut session, _) = start(401, 2257, range(0, 4), &[], None);
    set_speed(&mut session, 60.0);
    for walk in 1..=limit * 30 {
        if stops && walk == 60 {
            set_speed(&mut session, 0.0);
        }
        let at = f64::from(walk) / 30.0;
        let frame = session.frame_walks(at, &[at], &[]).unwrap();
        assert_eq!(
            session.state(),
            State::Spotted,
            "chase started early at {at}"
        );
        assert_eq!(session.surrender_prompt, Some(stops && walk >= 60));
        let shown = frame.carriers.contains(&(at, prompt_flag(true)));
        assert_eq!(shown, stops && walk == 60);
    }

    // At nominally 25 or 30 seconds the sum of the actual f32 updates
    // is still below the limit. Wall time alone cannot start the chase.
    assert!(session.pursuit().prompt_clock < f32::from(limit));
    let paused = f64::from(limit) + 1.0;
    session.frame_walks(paused, &[], &[]).unwrap();
    assert_eq!(session.state(), State::Spotted);
    let at = paused + 1.0 / 30.0;
    let frame = session.frame_walks(at, &[at], &[]).unwrap();
    assert!(session.pursuit().prompt_clock >= f32::from(limit));
    assert_eq!(session.state(), State::Active);
    assert_eq!(session.surrender_prompt, None);
    assert_eq!(frame.carriers.contains(&(at, prompt_flag(false))), stops);
    assert!(frame.carriers.contains(&(at, logic(Ghost::Mode, 2, &[36]))));
}

// Executes: PUR-ACT-CAP-001
// Spec: PUR-ACT-CAP-001
#[test]
fn executes_pur_act_cap_001() {
    feature_steps::example(
        FEATURE,
        "PUR-ACT-CAP-001",
        &[
            "Given the driver continues at 60 mph after police signal them to pull over",
            "When the pursuit clock reaches 25 seconds",
            "Then the chase starts without a pull-over prompt",
        ],
        || chase_at_time_limit(false, 25),
    );
}

// Executes: PUR-ACT-CAP-002
// Spec: PUR-ACT-CAP-002
#[test]
fn executes_pur_act_cap_002() {
    feature_steps::example(
        FEATURE,
        "PUR-ACT-CAP-002",
        &[
            "Given the driver stops 2 seconds after police signal them to pull over",
            "Given the driver stays stopped with the pull-over prompt visible",
            "When the pursuit clock reaches 30 seconds",
            "Then the prompt closes and the chase starts",
        ],
        || chase_at_time_limit(true, 30),
    );
}
