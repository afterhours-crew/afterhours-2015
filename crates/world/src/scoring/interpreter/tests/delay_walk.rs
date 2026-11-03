// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The merged realm delay walk reproduces the traced native list (2026-11-02
//! delay trace): fixed 1/30 s ticks, one walk per tick, entries in shared
//! append order, re-appended entries visited in the same walk unless the
//! visited entry was the tail.
use super::*;
use crate::scoring::delay::{self, Definition as DelayDefinition, Sequence};

const TICK: f32 = 1.0 / 30.0;

/// A delay whose Out increments a counter; `looping` retriggers itself.
fn program(seconds: f32, looping: bool) -> Arc<Program> {
    let mut timer = node(
        0,
        Behavior::Delay(DelayDefinition {
            auto_start: true,
            run_once: !looping,
            remove_duplicates: true,
        }),
    );
    timer.defaults = vec![(delay::DELAY, Value::Float(seconds))];
    let mut counter = node(
        1,
        Behavior::Scalar(Scalar::Integer {
            default: 0,
            step: 1,
        }),
    );
    counter.defaults = vec![(FLOAT_VALUE, Value::Integer(0))];
    let mut connections = vec![Connection {
        source: Endpoint {
            node: 0,
            event: delay::OUT,
        },
        target: Endpoint {
            node: 1,
            event: nodes::INCREMENT,
        },
        delivery: Delivery::Local,
    }];
    if looping {
        connections.push(Connection {
            source: Endpoint {
                node: 0,
                event: delay::OUT,
            },
            target: Endpoint {
                node: 0,
                event: delay::RETRIGGER,
            },
            delivery: Delivery::Local,
        });
    }
    Arc::new(Program {
        nodes: vec![timer, counter],
        cells: vec![cell(Kind::Integer, &[port(1, FLOAT_VALUE)])],
        connections,
        startup: vec![Step::Bind(1), Step::Bind(0)],
        unmodeled: vec![],
    })
}

fn count(session: &Session) -> i32 {
    match session.read(port(1, FLOAT_VALUE)).unwrap() {
        Some(Value::Integer(v)) => v,
        other => panic!("counter {other:?}"),
    }
}

/// Run `ticks` host ticks; session `i` starts before tick `starts[i]`'s walk
/// (from pass 0). Returns, per session, the ticks at which it fired.
fn run(programs: &[(Arc<Program>, usize)], ticks: usize) -> Vec<Vec<usize>> {
    let sequence = Sequence::new();
    let mut sessions: Vec<Session> = programs
        .iter()
        .map(|(p, _)| {
            let mut s = Session::new(p.clone()).unwrap();
            s.share_delay_sequence(&sequence).unwrap();
            s
        })
        .collect();
    let input = inputs();
    let mut fired = vec![Vec::new(); sessions.len()];
    let mut counts = vec![0; sessions.len()];
    for tick in 0..ticks {
        for (i, (_, start)) in programs.iter().enumerate() {
            if *start == tick {
                sessions[i].start(&input).unwrap();
            }
            if sessions[i].started() {
                sessions[i].tick_queries(TICK, &input).unwrap();
            }
        }
        let mut walked: Vec<(&mut Session, &Inputs)> = sessions
            .iter_mut()
            .filter(|s| s.started())
            .map(|s| (s, &input))
            .collect();
        walk_delays(&mut walked, TICK).unwrap();
        for (i, session) in sessions.iter().enumerate() {
            if session.started() && count(session) != counts[i] {
                assert_eq!(count(session), counts[i] + 1, "one fire per walk");
                counts[i] += 1;
                fired[i].push(tick);
            }
        }
    }
    fired
}

fn periods(ticks: &[usize]) -> Vec<usize> {
    ticks.windows(2).map(|w| w[1] - w[0]).collect()
}

#[test]
fn a_lone_loop_fires_every_third_tick_starting_two_ticks_after_its_start() {
    let fired = run(&[(program(0.1, true), 0)], 30);
    assert_eq!(fired[0][0], 2);
    assert!(periods(&fired[0]).iter().all(|&p| p == 3), "{fired:?}");
}

#[test]
fn concurrent_loops_fire_every_second_tick_in_any_phase_and_order() {
    for starts in [[0, 0], [0, 1], [1, 0], [0, 2], [2, 0]] {
        let fired = run(
            &[
                (program(0.1, true), starts[0]),
                (program(0.1, true), starts[1]),
            ],
            40,
        );
        for ticks in &fired {
            // After both run, every period is two ticks.
            let late: Vec<_> = periods(ticks).into_iter().skip(2).collect();
            assert!(late.iter().all(|&p| p == 2), "{starts:?} {fired:?}");
        }
    }
}

#[test]
fn a_later_one_shot_shortens_one_period_of_a_lone_loop() {
    let fired = run(&[(program(0.1, true), 0), (program(0.5, false), 4)], 40);
    assert_eq!(fired[1], [19], "the one-shot fires on its 16th walk");
    let periods = periods(&fired[0]);
    assert_eq!(periods.iter().filter(|&&p| p == 2).count(), 1, "{fired:?}");
    assert!(periods.iter().all(|&p| p == 2 || p == 3), "{fired:?}");
}

#[test]
fn a_half_second_one_shot_fires_on_its_sixteenth_walk() {
    let fired = run(&[(program(0.5, false), 0)], 30);
    assert_eq!(fired[0], [15]);
}

#[test]
fn sessions_on_different_sequences_cannot_share_a_walk() {
    let input = inputs();
    let mut a = Session::new(program(0.1, true)).unwrap();
    let mut b = Session::new(program(0.1, true)).unwrap();
    a.start(&input).unwrap();
    b.start(&input).unwrap();
    let mut walked = vec![(&mut a, &input), (&mut b, &input)];
    assert_eq!(
        walk_delays(&mut walked, TICK).unwrap_err(),
        Error::InvalidGraph
    );
    let mut c = Session::new(program(0.1, true)).unwrap();
    c.start(&input).unwrap();
    assert!(c.share_delay_sequence(&Sequence::new()).is_err());
}
