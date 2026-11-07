// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Hosted sessions (the activities' drift-corner main state) run in the
//! world's one delay walk: a lone 0.1 s loop fires every third 1/30 s tick,
//! and two loops in the same walk fire every second tick (the merged native
//! walk, `nfs_world::scoring::interpreter` delay-walk tests). A speed edge
//! sets a drift loop's phase: its first fire comes 2 walks after the edge.
use super::*;
use nfs_world::scoring::{
    delay::{self, Definition as DelayDefinition},
    events::{Connection, Delivery, Endpoint},
    nodes::{self, Definition as Scalar, FLOAT_VALUE},
    program::{Behavior, Identity, Node, Program, Step},
    properties::{Definition, Kind, Port, Registration},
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
    host_program(listener, participant, looping(0.1));
}

fn host_program(listener: &mut PlayerListener, participant: u16, program: Arc<Program>) {
    let mut session = Session::new(program).unwrap();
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

/// A speed gate in front of `loops` drift loops, as the installed
/// SimpleDriftScoringLogic wires its 0.1 s loop (constructed values): a host
/// snapshot (node 0) publishes A of one CompareFloat (node 1, B = 10, on
/// change) whose `A>=B` sends In to each loop's delay (0.1 s,
/// RemoveDuplicateEvents, AutoStart false; node `2 + 2i`) and whose `A<B`
/// resets each delay. Each delay's Out restarts it and increments that
/// loop's counter (node `3 + 2i`). The free-roam driving-style program
/// holds two such loops (E1285: CurrentDrift nodes 50 and 658).
fn gated(loops: u16) -> Arc<Program> {
    use nfs_world::scoring::nodes::{A, B, Comparison, GREATER_EQUAL, LESS};
    let node = |index: u16, behavior| Node {
        identity: Identity {
            asset: "constructed".into(),
            index: u32::from(index),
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
    let mut compare = node(
        1,
        Behavior::Scalar(Scalar::Compare {
            kind: Comparison::Float,
            on_change: true,
            on_start: false,
        }),
    );
    compare.defaults = vec![(B, Value::Float(10.))];
    let mut nodes = vec![
        node(0, Behavior::Snapshot(vec![(A, Value::Float(0.))])),
        compare,
    ];
    let mut cells = vec![Definition {
        kind: Kind::Float,
        initial: None,
        ports: vec![Port { node: 0, field: A }, Port { node: 1, field: A }],
        listeners: vec![],
    }];
    let mut connections = Vec::new();
    let mut startup = vec![
        Step::Bind(0),
        Step::Bind(1),
        Step::Register(Registration::Notify(Port { node: 1, field: A })),
    ];
    for i in 0..loops {
        let (timer, counter) = (2 + 2 * i, 3 + 2 * i);
        let mut delay = node(
            timer,
            Behavior::Delay(DelayDefinition {
                auto_start: false,
                run_once: false,
                remove_duplicates: true,
            }),
        );
        delay.defaults = vec![(delay::DELAY, Value::Float(0.1))];
        let mut count = node(
            counter,
            Behavior::Scalar(Scalar::Integer {
                default: 0,
                step: 1,
            }),
        );
        count.defaults = vec![(FLOAT_VALUE, Value::Integer(0))];
        nodes.extend([delay, count]);
        cells.push(Definition {
            kind: Kind::Integer,
            initial: None,
            ports: vec![Port {
                node: counter,
                field: FLOAT_VALUE,
            }],
            listeners: vec![],
        });
        connections.extend([
            link((1, GREATER_EQUAL), (timer, delay::IN)),
            link((1, LESS), (timer, delay::RESET)),
            link((timer, delay::OUT), (timer, delay::RETRIGGER)),
            link((timer, delay::OUT), (counter, nodes::INCREMENT)),
        ]);
        startup.extend([Step::Bind(counter), Step::Bind(timer)]);
    }
    startup.push(Step::Activate(1));
    Arc::new(Program {
        nodes,
        cells,
        connections,
        startup,
        unmodeled: vec![],
    })
}

fn counter(listener: &PlayerListener, participant: u16, node: u16) -> i32 {
    match listener.scoring_state.hosted[&participant]
        .session
        .read(Port {
            node,
            field: FLOAT_VALUE,
        })
        .unwrap()
    {
        Some(Value::Integer(v)) => v,
        other => panic!("counter {other:?}"),
    }
}

/// Walks `from..to` of the world pass. Before each walk, `speed(participant,
/// walk)` is published as the gate's A on each listed hosted session (the
/// query pass of that tick: the edge's delay entry is walked in the same
/// tick). Returns, per participant and loop, the walks at which the loop's
/// counter moved.
fn drive(
    listener: &mut PlayerListener,
    (from, to): (u64, u64),
    who: &[(u16, u16)],
    speed: impl Fn(u16, u64) -> f32,
) -> Vec<Vec<Vec<u64>>> {
    let mut fired: Vec<Vec<Vec<u64>>> = who
        .iter()
        .map(|&(_, loops)| vec![vec![]; usize::from(loops)])
        .collect();
    for walk in from..to {
        let mut before = Vec::new();
        for &(participant, loops) in who {
            let hosted = listener.scoring_state.hosted.get_mut(&participant).unwrap();
            let inputs = hosted.inputs.clone();
            let output = hosted
                .session
                .update_snapshot(
                    0,
                    &[(nodes::A, Value::Float(speed(participant, walk)))],
                    &inputs,
                )
                .unwrap();
            hosted.push(tick_ms(walk) as f64, output);
            before.push(
                (0..loops)
                    .map(|i| counter(listener, participant, 3 + 2 * i))
                    .collect::<Vec<_>>(),
            );
        }
        listener.advance_scoring(tick_ms(walk)).unwrap();
        for (p, &(participant, loops)) in who.iter().enumerate() {
            for i in 0..loops {
                let now = counter(listener, participant, 3 + 2 * i);
                let was = before[p][usize::from(i)];
                if now != was {
                    assert_eq!(now, was + 1, "one fire per walk");
                    fired[p][usize::from(i)].push(walk);
                }
            }
        }
    }
    fired
}

/// Speed 9 before walk `edge`, 11 from it, 9 again from walk `fall`.
fn profile(edge: u64, fall: u64) -> impl Fn(u16, u64) -> f32 {
    move |_, walk| {
        if (edge..fall).contains(&walk) {
            11.
        } else {
            9.
        }
    }
}

fn gated_listener() -> PlayerListener {
    let mut listener = PlayerListener::new(100);
    listener.scoring = Some(Arc::new(crate::scoring::tests::content()));
    listener
}

/// rep-chain0 SPEC 5.2.4a / 6.1 C4 (E1285: the first fire comes 2 walks
/// after the rise through 10, official row 77506; period 2 rests on the
/// participant's own two drift loops): loops a speed edge starts in the
/// world's one walk fire 2 walks after the edge and then every second walk,
/// after a rebuild (garage return or Restart) as before it, and for two
/// players each from its own edge. A lone loop fires every third walk (a
/// free-roam program with one drift loop would score 2/3). A fall below 10
/// cancels the next fire.
#[test]
fn drift_loops_started_by_a_speed_edge_fire_two_walks_later_and_every_second_walk() {
    // (i) The driving-style shape, two loops in one session, edge at 10;
    // (v) back to 9 at 20: the fire due at 20 is cancelled, none after.
    let mut listener = gated_listener();
    host_program(&mut listener, 7, gated(2));
    let fired = drive(&mut listener, (0, 30), &[(7, 2)], profile(10, 20));
    assert_eq!(fired, [vec![vec![12, 14, 16, 18]; 2]]);
    // (iii) The rebuild: the session leaves, the clock resets, and a fresh
    // session meets a new edge at 105 with the same spacing.
    listener.scoring_state.hosted.clear();
    listener.advance_scoring(tick_ms(40)).unwrap();
    assert_eq!(listener.scoring_state.clock, Clock::default());
    host_program(&mut listener, 7, gated(2));
    let fired = drive(&mut listener, (100, 125), &[(7, 2)], profile(105, 115));
    assert_eq!(fired, [vec![vec![107, 109, 111, 113]; 2]]);
    // (ii) One drift loop alone in the world: every third walk.
    let mut listener = gated_listener();
    host_program(&mut listener, 7, gated(1));
    let fired = drive(&mut listener, (0, 30), &[(7, 1)], profile(10, 20));
    assert_eq!(fired, [vec![vec![12, 15, 18]]]);
    // (iv) Two players with edges at 10 and 11: each fires 2 walks after its
    // own edge, then every second walk.
    let mut listener = gated_listener();
    host_program(&mut listener, 7, gated(2));
    host_program(&mut listener, 8, gated(2));
    let fired = drive(&mut listener, (0, 30), &[(7, 2), (8, 2)], |p, walk| {
        let edge = if p == 7 { 10 } else { 11 };
        profile(edge, edge + 10)(p, walk)
    });
    assert_eq!(
        fired,
        [vec![vec![12, 14, 16, 18]; 2], vec![vec![13, 15, 17, 19]; 2]]
    );
}

/// E1285 row 74752 (chain 0, 0.8477 at that row): speed (field 8, m/s) and
/// slip angle (field 7, rad, magnitude) of the drifting car.
const SLIDE: (f32, f32) = (10.973_022, 0.462_644_43);

/// Installed content (gated on `AFTERHOURS_GAME_DIR`), rep-chain0 SPEC
/// 5.2.4b / 6.1 C5: the free-roam programs as the world starts them on its
/// one delay order. The driving-style program holds two SimpleDriftScoring
/// loops (CurrentDrift, `simpledriftscoringlogic:7`) and acquisition one,
/// so a slide that rises through 10 m/s moves the driving chain 2 walks
/// after the edge and then every second walk, also with acquisition retired
/// (the Restart rule) and in a rebuilt session.
#[test]
fn installed_free_roam_drift_chain_moves_every_second_walk_after_its_edge() {
    use nfs_world::scoring::interpreter::Vehicle;
    let Some(dir) = std::env::var_os("AFTERHOURS_GAME_DIR") else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR is not set");
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let content = Arc::new(
        Content::new(Arc::new(
            index.scoring_content("levels/genesis01/gameplay").unwrap(),
        ))
        .unwrap(),
    );
    let chains = |which: Which| -> Vec<u16> {
        (0u16..)
            .zip(&content.program(which).unwrap().nodes)
            .filter(|(_, n)| {
                n.identity.asset.rsplit('/').next() == Some("simpledriftscoringlogic")
                    && n.identity.index == 7
            })
            .map(|(i, _)| i)
            .collect()
    };
    let driving = chains(Which::Scoring);
    assert_eq!(driving.len(), 2, "driving-style CurrentDrift nodes");
    assert_eq!(chains(Which::Acquisition).len(), 1, "acquisition");
    // The slide's slip angle at `speed` (m/s).
    let inputs = |speed: f32| {
        let mut vehicle = Vehicle::from_motion(
            1,
            &nfs_world::replication::vehicle::chassis::Motion {
                identity: 0,
                revision: 0,
                position: [0., 0., 0.],
                quaternion: [0., 0., 0., 1.],
                velocity: [speed * SLIDE.1.sin(), 0., speed * SLIDE.1.cos()],
                angular_velocity: [0., 0., 0.],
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
            now: 0.,
            time_scale: crate::scoring::TIME_SCALE,
        }
    };
    // Hosted under keys 7 (driving style) and 107 (acquisition), both for
    // participant 7: the world pass runs their queries and walks their
    // delays with every other session's, as it does a live participant's.
    let start = |listener: &mut PlayerListener, key: u16, which: Which| {
        let inputs = inputs(9.);
        let (session, output) = content
            .start(which, &inputs, &listener.scoring_state.delays)
            .unwrap();
        let mut hosted = Hosted {
            primed: None,
            session,
            inputs,
            outputs: VecDeque::new(),
        };
        hosted.push(0., output);
        listener.scoring_state.hosted.insert(key, hosted);
    };
    // Walks `from..to`, 9 m/s before walk `edge` and the slide from it; per
    // driving chain node, the walks at which it changed, with the value.
    let drive = |listener: &mut PlayerListener, (from, to): (u64, u64), edge: u64| {
        let mut changes: Vec<Vec<(u64, f32)>> = vec![vec![]; driving.len()];
        for walk in from..to {
            let speed = if walk >= edge { SLIDE.0 } else { 9. };
            for hosted in listener.scoring_state.hosted.values_mut() {
                hosted.inputs = inputs(speed);
                hosted.outputs.clear();
            }
            listener.advance_scoring(tick_ms(walk)).unwrap();
            let outputs = &listener.scoring_state.hosted[&7].outputs;
            for (i, chain) in driving.iter().enumerate() {
                let last = outputs
                    .iter()
                    .flat_map(|(_, o)| &o.synced)
                    .filter(|(n, _)| n == chain)
                    .filter_map(|(_, v)| match v {
                        Value::Float(v) => Some(*v),
                        _ => None,
                    })
                    .next_back();
                if let Some(value) = last {
                    changes[i].push((walk, value));
                }
            }
        }
        changes
    };
    let walks = |changes: &[(u64, f32)]| changes.iter().map(|(w, _)| *w).collect::<Vec<_>>();
    let every_second = |edge: u64, to: u64| (edge + 2..to).step_by(2).collect::<Vec<_>>();
    let mut listener = PlayerListener::new(100);
    listener.scoring = Some(content.clone());
    start(&mut listener, 7, Which::Scoring);
    start(&mut listener, 107, Which::Acquisition);
    let first = drive(&mut listener, (0, 50), 30);
    eprintln!("driving chain changes: {first:?}");
    for changes in &first {
        assert_eq!(walks(changes), every_second(30, 50), "{first:?}");
        assert!(changes.windows(2).all(|w| w[1].1 > w[0].1), "{first:?}");
    }
    // Restart: acquisition retires with the choice. The car dips below 10
    // at walk 50 and rises again at 60: the edge resets the chain, which
    // then grows 2 walks later and every second walk.
    listener.scoring_state.hosted.remove(&107);
    let second = drive(&mut listener, (50, 80), 60);
    eprintln!("after retiring acquisition: {second:?}");
    for changes in &second {
        assert_eq!(changes.first(), Some(&(60, 0.)), "{second:?}");
        assert_eq!(walks(&changes[1..]), every_second(60, 80), "{second:?}");
    }
    // Rebuild: a fresh driving-style session alone after the clock reset
    // repeats the first slide's values at the same walks from its edge.
    listener.scoring_state.hosted.clear();
    listener.advance_scoring(tick_ms(200)).unwrap();
    assert_eq!(listener.scoring_state.clock, Clock::default());
    start(&mut listener, 7, Which::Scoring);
    let third = drive(&mut listener, (300, 350), 330);
    let shifted: Vec<Vec<(u64, f32)>> = first
        .iter()
        .map(|changes| changes.iter().map(|&(w, v)| (w + 300, v)).collect())
        .collect();
    assert_eq!(third, shifted, "a rebuilt session repeats the slide");
}
