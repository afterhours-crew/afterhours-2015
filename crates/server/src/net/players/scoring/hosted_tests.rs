// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Hosted sessions (the activities' drift-corner main state) run in the
//! world's one delay walk: a lone 0.1 s loop fires every third 1/30 s tick,
//! and two loops in the same walk fire every second tick (the merged native
//! walk, `nfs_world::scoring::interpreter` delay-walk tests).
use super::*;
use nfs_world::scoring::{
    delay::{self, Definition as DelayDefinition},
    events::{Connection, Delivery, Endpoint},
    nodes::{self, Definition as Scalar, FLOAT_VALUE},
    program::{Behavior, Identity, Node, Program, Step},
    properties::{Definition, Kind, Port},
    value::Value,
};

/// A repeating delay whose Out increments a counter (constructed).
fn looping(seconds: f32) -> Arc<Program> {
    let node = |index: u32, behavior| Node {
        identity: Identity {
            asset: "constructed".into(),
            index,
            instances: vec![],
        },
        class: "Test".into(),
        created: true,
        events: true,
        properties: true,
        forward: None,
        defaults: vec![],
        behavior,
    };
    let mut timer = node(
        0,
        Behavior::Delay(DelayDefinition {
            auto_start: true,
            run_once: false,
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
    let out = Endpoint {
        node: 0,
        event: delay::OUT,
    };
    Arc::new(Program {
        nodes: vec![timer, counter],
        cells: vec![Definition {
            kind: Kind::Integer,
            initial: None,
            ports: vec![Port {
                node: 1,
                field: FLOAT_VALUE,
            }],
            listeners: vec![],
        }],
        connections: vec![
            Connection {
                source: out,
                target: Endpoint {
                    node: 1,
                    event: nodes::INCREMENT,
                },
                delivery: Delivery::Local,
            },
            Connection {
                source: out,
                target: Endpoint {
                    node: 0,
                    event: delay::RETRIGGER,
                },
                delivery: Delivery::Local,
            },
        ],
        startup: vec![Step::Bind(1), Step::Bind(0)],
        unmodeled: vec![],
    })
}

fn host(listener: &mut PlayerListener, participant: u16) {
    let mut session = Session::new(looping(0.1)).unwrap();
    session
        .share_delay_sequence(&listener.scoring_state.delays)
        .unwrap();
    let inputs = Inputs {
        participant: u64::from(participant),
        vehicle: None,
        others: vec![],
        participants: vec![],
        road: None,
        stats: None,
        now: 0.,
        time_scale: 1.,
    };
    let output = session.start(&inputs).unwrap();
    let mut hosted = Hosted {
        primed: None,
        session,
        inputs,
        outputs: VecDeque::new(),
    };
    hosted.push(0., output);
    listener.scoring_state.hosted.insert(participant, hosted);
}

fn count(listener: &PlayerListener, participant: u16) -> i32 {
    match listener.scoring_state.hosted[&participant]
        .session
        .read(Port {
            node: 1,
            field: FLOAT_VALUE,
        })
        .unwrap()
    {
        Some(Value::Integer(v)) => v,
        other => panic!("counter {other:?}"),
    }
}

/// Advance one 1/30 s world tick at a time; the ticks at which each
/// participant's counter moved.
fn run(listener: &mut PlayerListener, from: u64, ticks: u64, who: &[u16]) -> Vec<Vec<u64>> {
    let mut fired = vec![vec![]; who.len()];
    for tick in from..from + ticks {
        let before: Vec<i32> = who.iter().map(|&p| count(listener, p)).collect();
        listener
            .advance_scoring((tick * 1000).div_ceil(30))
            .unwrap();
        for (i, &p) in who.iter().enumerate() {
            if count(listener, p) != before[i] {
                fired[i].push(tick);
            }
        }
    }
    fired
}

fn periods(ticks: &[u64]) -> Vec<u64> {
    ticks.windows(2).map(|w| w[1] - w[0]).collect()
}

#[test]
fn hosted_sessions_walk_the_world_delay_order_and_stop_when_removed() {
    let mut listener = PlayerListener::new(100);
    listener.scoring = Some(Arc::new(crate::scoring::tests::content()));
    host(&mut listener, 7);
    let alone = run(&mut listener, 0, 30, &[7]);
    assert!(alone[0].len() >= 9, "{alone:?}");
    assert!(
        periods(&alone[0]).iter().all(|&p| p == 3),
        "a lone loop: {alone:?}"
    );
    // A second hosted session joins the same walk: both loops now fire
    // every second tick, as the native merged walk does.
    host(&mut listener, 8);
    let both = run(&mut listener, 30, 40, &[7, 8]);
    for ticks in &both {
        assert!(ticks.len() >= 18, "{both:?}");
        let late: Vec<_> = periods(ticks).into_iter().skip(2).collect();
        assert!(late.iter().all(|&p| p == 2), "two loops: {both:?}");
    }
    // Removing them leaves scoring idle: its clock restarts.
    listener.scoring_state.hosted.clear();
    listener.advance_scoring(3_000).unwrap();
    assert_eq!(listener.scoring_state.clock, Clock::default());
}

#[test]
fn hosted_outputs_are_bounded_and_empty_outputs_are_not_kept() {
    let mut listener = PlayerListener::new(100);
    host(&mut listener, 7);
    let hosted = listener.scoring_state.hosted.get_mut(&7).unwrap();
    hosted.outputs.clear();
    hosted.push(0., Output::default());
    assert!(hosted.outputs.is_empty());
    let mut output = Output::default();
    output
        .synced
        .push((1, nfs_world::scoring::value::Value::Integer(1)));
    for _ in 0..MAX_HOSTED_OUTPUTS + 5 {
        hosted.push(0., output.clone());
    }
    assert_eq!(hosted.outputs.len(), MAX_HOSTED_OUTPUTS);
}

/// A hosted session primed at its start runs the queries of the world walk
/// index due at that time once (the activities' drift main is created with
/// the core's value after its launch tick): the primed index is the one the
/// world clock runs for the same time, priming twice changes nothing, and
/// the shared delay walk keeps its cadence.
#[test]
fn a_primed_hosted_session_skips_only_its_primed_walk_index() {
    for now_ms in (100..2_000).step_by(7) {
        let (tick, tick_ms) = grid_at(now_ms);
        assert_eq!(Clock::default().due(now_ms), [tick_ms], "{now_ms}");
        assert_eq!(grid_tick(tick_ms), tick, "{now_ms}");
    }
    let mut listener = PlayerListener::new(100);
    listener.scoring = Some(Arc::new(crate::scoring::tests::content()));
    host(&mut listener, 7);
    listener.prime_hosted(7, 0).unwrap();
    assert_eq!(listener.scoring_state.hosted[&7].primed, Some(0));
    listener.prime_hosted(7, 500).unwrap();
    assert_eq!(listener.scoring_state.hosted[&7].primed, Some(0), "once");
    let alone = run(&mut listener, 0, 30, &[7]);
    assert!(alone[0].len() >= 9, "{alone:?}");
    assert!(
        periods(&alone[0]).iter().all(|&p| p == 3),
        "the walk is unchanged: {alone:?}"
    );
    assert!(listener.prime_hosted(8, 0).is_err(), "no such session");
}

/// World time (ms) of walk `tick`, as `run` advances to it.
fn tick_ms(tick: u64) -> u64 {
    (tick * 1000).div_ceil(30)
}

/// A session primed while the world clock runs: the pass after the prime is
/// due several walks (the 50 ms world loop's two, or a catch-up after a
/// deferred pass), and the primed session runs none at or before its primed
/// one, so its time never goes back. The co-walked loop keeps the merged
/// walk's cadence through the launch tick.
#[test]
fn a_session_primed_on_a_running_clock_never_runs_earlier_walks() {
    // The world loop's two walks [32, 33]: the lone loop (7) fires at 3, 6,
    // ..., 33, and the new session (8) starts at 33.
    let mut listener = PlayerListener::new(100);
    listener.scoring = Some(Arc::new(crate::scoring::tests::content()));
    host(&mut listener, 7);
    let alone = run(&mut listener, 0, 32, &[7]);
    assert_eq!(alone[0].last(), Some(&30), "{alone:?}");
    host(&mut listener, 8);
    listener.prime_hosted(8, tick_ms(33)).unwrap();
    assert_eq!(listener.scoring_state.hosted[&8].primed, Some(33));
    let seven = count(&listener, 7);
    listener.advance_scoring(tick_ms(33)).unwrap();
    assert_eq!(count(&listener, 7), seven + 1, "the loop fires in walk 33");
    let after = run(&mut listener, 34, 12, &[7, 8]);
    // 8: walks 33 (its prime), 34, 35; running walk 32 after its prime would
    // make it fire at 34. 7: its entry re-appended in walk 33 is visited in
    // that walk because 8's entries follow it (the tail rule counts the
    // primed session), so it fires every second tick at once; leaving 8 out
    // of the tail rule would make that period 3 (36).
    assert_eq!(after[1][0], 35, "{after:?}");
    assert_eq!(after[0][0], 35, "{after:?}");
    for ticks in &after {
        assert!(periods(ticks).iter().all(|&p| p == 2), "{after:?}");
    }

    // A catch-up list (walks 31..=36, as after passes deferred by pending
    // outbound entries): the session primed at 36 runs none of 31..=35.
    let mut listener = PlayerListener::new(100);
    listener.scoring = Some(Arc::new(crate::scoring::tests::content()));
    host(&mut listener, 7);
    run(&mut listener, 0, 31, &[7]);
    host(&mut listener, 8);
    listener.prime_hosted(8, tick_ms(36)).unwrap();
    let seven = count(&listener, 7);
    listener.advance_scoring(tick_ms(36)).unwrap();
    assert_eq!(count(&listener, 7), seven + 2, "7 fires in walks 33 and 36");
    assert_eq!(count(&listener, 8), 0, "8 ran only its primed walk 36");
    let after = run(&mut listener, 37, 6, &[8]);
    assert_eq!(after[0][0], 38, "{after:?}");
}
