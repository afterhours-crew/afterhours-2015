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

/// How the late session of `late_start` takes part in the walk of its
/// start tick.
#[derive(Clone, Copy, PartialEq)]
enum Late {
    /// Walked with the others (the merged native walk).
    Merged,
    /// Its own whole tick ran at its start; the walk skips it but counts its
    /// last entry for the tail rule (`walk_delays_after_settled`).
    Settled,
    /// Its own whole tick ran at its start and the walk ignores it.
    Left,
}

/// A lone 0.1 s loop from tick 0 and a 1 s one-shot started before walk
/// `start`; the ticks at which each fired.
fn late_start(start: usize, late: Late) -> Vec<Vec<usize>> {
    let sequence = Sequence::new();
    let mut lone = Session::new(program(0.1, true)).unwrap();
    let mut other = Session::new(program(1.0, false)).unwrap();
    lone.share_delay_sequence(&sequence).unwrap();
    other.share_delay_sequence(&sequence).unwrap();
    let input = inputs();
    lone.start(&input).unwrap();
    let mut fired = vec![Vec::new(), Vec::new()];
    for tick in 0..60 {
        let before = [
            count(&lone),
            if other.started() { count(&other) } else { 0 },
        ];
        lone.tick_queries(TICK, &input).unwrap();
        let mut settled = None;
        if tick == start {
            other.start(&input).unwrap();
            if late == Late::Merged {
                other.tick_queries(TICK, &input).unwrap();
            } else {
                other.tick(TICK, &input).unwrap();
                settled = (late == Late::Settled)
                    .then(|| other.last_delay())
                    .flatten();
            }
        } else if other.started() {
            other.tick_queries(TICK, &input).unwrap();
        }
        let walk_other = other.started() && (tick != start || late == Late::Merged);
        let mut walked: Vec<(&mut Session, &Inputs)> = vec![(&mut lone, &input)];
        if walk_other {
            walked.push((&mut other, &input));
        }
        walk_delays_after_settled(&mut walked, TICK, settled).unwrap();
        if count(&lone) != before[0] {
            fired[0].push(tick);
        }
        if other.started() && count(&other) != before[1] {
            fired[1].push(tick);
        }
    }
    fired
}

#[test]
fn a_session_settled_at_its_start_keeps_the_others_merged_cadence() {
    // The lone loop fires at 2, 5, ...: a session starting at 5 follows
    // its entry, so the merged walk visits the loop's re-appended entry in
    // walk 5 and that period shortens to 2 (later re-appended entries follow
    // the one-shot's again: 3).
    let merged = late_start(5, Late::Merged);
    assert_eq!(&merged[0][..4], [2, 5, 7, 10], "{merged:?}");
    assert_eq!(late_start(5, Late::Settled), merged);
    // Leaving the settled session out of the tail rule ends walk 5 at the
    // loop's entry: that period stays 3, one tick later than merged.
    let left = late_start(5, Late::Left);
    assert_eq!(&left[0][..4], [2, 5, 8, 11], "{left:?}");
    assert_eq!(left[1], merged[1], "the late session itself is unchanged");
    // A start in a tick where the loop does not fire changes nothing.
    for start in [3, 4, 6] {
        assert_eq!(
            late_start(start, Late::Settled),
            late_start(start, Late::Merged)
        );
    }
}

/// The chain's value before the first rising edge (raised through `SEED`),
/// so that edge's reset is visible.
const CHAIN_START: i32 = 5;
/// A constructed event of the snapshot node that increments the chain.
const SEED: u32 = 1;

/// A speed gate in front of a self-retriggering 0.1 s delay, wired as the
/// installed SimpleDriftScoringLogic wires its drift loop (constructed
/// values): a host snapshot (node 0) publishes A of a CompareFloat (node 1,
/// B = 10, on change); `A>=B` resets the chain (node 4), starts the delay
/// (node 2, RemoveDuplicateEvents, AutoStart false) and opens the gate
/// (node 3); `A<B` resets the delay and closes the gate. Each delay Out
/// passes the gate, which increments the chain, and restarts the delay.
/// `SEED` from node 0 also increments the chain (test set-up only).
fn gated() -> Arc<Program> {
    use crate::scoring::nodes::{A, B, CLOSE, Comparison, GREATER_EQUAL, LESS, OPEN};
    let mut compare = node(
        1,
        Behavior::Scalar(Scalar::Compare {
            kind: Comparison::Float,
            on_change: true,
            on_start: false,
        }),
    );
    compare.defaults = vec![(B, Value::Float(10.0))];
    let mut timer = node(
        2,
        Behavior::Delay(DelayDefinition {
            auto_start: false,
            run_once: false,
            remove_duplicates: true,
        }),
    );
    timer.defaults = vec![(delay::DELAY, Value::Float(0.1))];
    let mut chain = node(
        4,
        Behavior::Scalar(Scalar::Integer {
            default: 0,
            step: 1,
        }),
    );
    chain.defaults = vec![(FLOAT_VALUE, Value::Integer(0))];
    let link = |source: (u16, u32), target: (u16, u32)| Connection {
        source: Endpoint {
            node: source.0,
            event: source.1,
        },
        target: Endpoint {
            node: target.0,
            event: target.1,
        },
        delivery: Delivery::Local,
    };
    Arc::new(Program {
        nodes: vec![
            node(0, Behavior::Snapshot(vec![(A, Value::Float(0.0))])),
            compare,
            timer,
            node(3, Behavior::Scalar(Scalar::Gate { open: true })),
            chain,
        ],
        cells: vec![
            cell(Kind::Float, &[port(0, A), port(1, A)]),
            cell(Kind::Integer, &[port(4, FLOAT_VALUE)]),
        ],
        connections: vec![
            link((1, GREATER_EQUAL), (4, nodes::RESET)),
            link((1, GREATER_EQUAL), (2, delay::IN)),
            link((1, GREATER_EQUAL), (3, OPEN)),
            link((1, LESS), (2, delay::RESET)),
            link((1, LESS), (3, CLOSE)),
            link((2, delay::OUT), (3, nodes::IN)),
            link((2, delay::OUT), (2, delay::RETRIGGER)),
            link((3, nodes::OUT), (4, nodes::INCREMENT)),
            link((0, SEED), (4, nodes::INCREMENT)),
        ],
        startup: vec![
            Step::Bind(0),
            Step::Bind(1),
            Step::Register(Registration::Notify(port(1, nodes::A))),
            Step::Bind(4),
            Step::Bind(3),
            Step::Bind(2),
            Step::Activate(1),
        ],
        unmodeled: vec![],
    })
}

fn chain(session: &Session) -> i32 {
    match session.read(port(4, FLOAT_VALUE)).unwrap() {
        Some(Value::Integer(v)) => v,
        other => panic!("chain {other:?}"),
    }
}

/// Walks 0..=30 of the gated loop with A = 9 for walks 0-4, 11 from walk 5
/// (odd) to 11, 9 for 12-15 and 11 from walk 16 (even); A is published
/// before each walk's query pass. With `other`, a self-retriggering 0.1 s
/// loop of a second session starts at walk 0 on the same sequence. Returns
/// the walks at which the chain was reset to 0 and those at which it grew.
fn edges(other: bool) -> (Vec<usize>, Vec<usize>) {
    let sequence = Sequence::new();
    let mut gate = Session::new(gated()).unwrap();
    gate.share_delay_sequence(&sequence).unwrap();
    let mut loops = Session::new(program(0.1, true)).unwrap();
    loops.share_delay_sequence(&sequence).unwrap();
    let input = inputs();
    gate.start(&input).unwrap();
    for _ in 0..CHAIN_START {
        gate.event(0, SEED, &input).unwrap();
    }
    assert_eq!(chain(&gate), CHAIN_START);
    if other {
        loops.start(&input).unwrap();
    }
    let (mut resets, mut grew) = (Vec::new(), Vec::new());
    for walk in 0..=30 {
        let speed = match walk {
            0..=4 | 12..=15 => 9.0,
            _ => 11.0,
        };
        let before = chain(&gate);
        gate.update_snapshot(0, &[(nodes::A, Value::Float(speed))], &input)
            .unwrap();
        if chain(&gate) == 0 && before != 0 {
            resets.push(walk);
        }
        let reset = chain(&gate);
        gate.tick_queries(TICK, &input).unwrap();
        let mut walked: Vec<(&mut Session, &Inputs)> = vec![(&mut gate, &input)];
        if other {
            walked.push((&mut loops, &input));
        }
        walk_delays(&mut walked, TICK).unwrap();
        match chain(&gate) - reset {
            0 => {}
            1 => grew.push(walk),
            more => panic!("walk {walk}: {more} increments in one walk"),
        }
    }
    (resets, grew)
}

/// rep-chain0 SPEC 6.1 C3 (E1285 chain 0; official row 77506 of the full
/// decode: first fire exactly 2 walks after the rise through 10): the
/// rising edge of the speed compare resets the chain and sets the phase of
/// the drift loop, whose first increment comes 2 walks after the edge
/// whatever another session's loop is doing; a fall below 10 cancels the
/// pending fire. Alone the loop then fires every third walk; with a second
/// loop in the same walk every second walk.
#[test]
fn a_compare_edge_sets_the_phase_of_a_self_retriggering_delay() {
    let (resets, alone) = edges(false);
    assert_eq!(resets, [5, 16], "the rising edges reset the chain");
    assert_eq!(alone, [7, 10, 18, 21, 24, 27, 30], "a lone loop");
    let (resets, shared) = edges(true);
    assert_eq!(resets, [5, 16]);
    assert_eq!(shared[0], 7, "{shared:?}");
    assert!(shared.contains(&18) && !shared.contains(&17), "{shared:?}");
    assert!(
        shared.iter().all(|w| !(12..=17).contains(w)),
        "no fire after the fall below 10: {shared:?}"
    );
    assert_eq!(shared, [7, 9, 11, 18, 20, 22, 24, 26, 28, 30], "two loops");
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
