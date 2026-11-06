// This Source Code Form is subject to the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use nfs_world::{
    nitrous_fuel::{Boosts, Configuration, Curve, Fuel},
    replication::vehicle::orientation::keyframe_step,
    scoring::{
        delay,
        events::{Connection, Delivery, Endpoint},
        nodes::{self, Definition as Scalar, FLOAT_VALUE},
        program::{Behavior, Identity, Node, Step},
        properties::{Definition, Kind, Port},
        road_network::{Direction, Segment},
    },
};

fn sample(t_ms: u64, clock: f64) -> Sample {
    serde_json::from_value(json!({"t_ms":t_ms,"clock":clock,"position":[1.,0.,0.],"quaternion":[0.,0.,0.,1.],"velocity":[2.,0.,0.],"angular_velocity":[0.,1.,0.],"airborne":false,"crashed":false,
      "wire_controls":{"value3":3,"value6":63,"optional6":null,"flag":true,"values":[1,0,0,0,0,0,0,31,7,0,0],"flags":[true,false,false,false],"wheel_pairs":[[63,0],[63,0],[63,0],[63,0]]}})).unwrap()
}
fn tank() -> Nitrous {
    let config = Configuration::new(
        8.,
        Curve::new(vec![[0., 1.], [2., 1.]]).unwrap(),
        Curve::new(vec![[0., 0.], [2., 0.]]).unwrap(),
        Boosts::default(),
    )
    .unwrap();
    Nitrous::new(Fuel::full(Arc::new(config), 5).unwrap(), 0.).unwrap()
}
fn rider() -> Rider {
    Rider {
        id: 7,
        samples: vec![sample(100, 10.), sample(200, 10.1)],
        next: 0,
        last_ms: None,
        stats: None,
        nitrous: Some(tank()),
        requests: vec![],
        next_request: 0,
        reported: false,
    }
}
fn road() -> Network {
    Network::new(vec![Segment {
        speed_limit_mph: 30,
        width: 10.,
        direction: Direction::Any,
        points: vec![[0., 0., 0.], [10., 0., 0.]],
    }])
    .unwrap()
}

#[test]
fn replay_uses_live_nitrous_policy_and_chassis_without_future_clock_or_defaults() {
    let mut rider = rider();
    rider.requests = vec![
        NitrousRequest {
            t_ms: 150,
            active: true,
            client_seconds: 10.025,
        },
        NitrousRequest {
            t_ms: 175,
            active: false,
            client_seconds: 10.05,
        },
    ];
    let mut live = tank();
    live.observe_clock(10., 100);
    live.request(true, 10.025, 150).unwrap();
    live.request(false, 10.05, 175).unwrap();
    live.observe_clock(10.1, 200);
    rider.accept_until(200.).unwrap();
    assert_eq!(rider.nitrous.as_ref().unwrap(), &live);
    let transitions = rider.nitrous.as_mut().unwrap().take_transitions();
    assert_eq!(transitions.len(), 2);
    assert!(transitions[0].engaged && !transitions[1].engaged);
    assert_eq!(transitions[0].level, 1.);
    assert_eq!(transitions[0].capacity, 8.);
    let mut wrong = tank();
    wrong.observe_clock(99., 200); // Later report must not reach earlier request.
    wrong.request(true, 10.025, 150).unwrap();
    wrong.request(false, 10.05, 175).unwrap();
    assert_ne!(transitions, wrong.take_transitions());
    let measured = rider_inputs(&rider, 1, &road(), 200., false).unwrap();
    let vehicle = measured.vehicle.unwrap();
    assert_eq!(vehicle.airborne, Some(true));
    assert_eq!(vehicle.state_3c230e35, Some(true));
    assert_eq!(vehicle.burnout.unwrap().slip, [63. / 127. * 5.; 4]);
    assert_eq!(vehicle.nos, Some(live.sample()));
    assert!(measured.stats.is_none());
    rider.nitrous = None;
    rider.samples[1].wire_controls = None;
    let absent = rider_inputs(&rider, 1, &road(), 200., false)
        .unwrap()
        .vehicle
        .unwrap();
    assert!(absent.nos.is_none() && absent.burnout.is_none() && absent.driver.is_none());
}

fn program() -> Arc<Program> {
    let node = |index, behavior| Node {
        identity: Identity {
            asset: "synthetic-delay".into(),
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
        Behavior::Delay(delay::Definition {
            auto_start: true,
            run_once: true,
            remove_duplicates: true,
        }),
    );
    timer.defaults.push((delay::DELAY, Value::Float(0.1)));
    Arc::new(Program {
        nodes: vec![
            timer,
            node(
                1,
                Behavior::Scalar(Scalar::Integer {
                    default: 0,
                    step: 1,
                }),
            ),
        ],
        cells: vec![Definition {
            kind: Kind::Integer,
            initial: None,
            ports: vec![Port {
                node: 1,
                field: FLOAT_VALUE,
            }],
            listeners: vec![],
        }],
        connections: vec![Connection {
            source: Endpoint {
                node: 0,
                event: delay::OUT,
            },
            target: Endpoint {
                node: 1,
                event: nodes::INCREMENT,
            },
            delivery: Delivery::Local,
        }],
        startup: vec![Step::Bind(1), Step::Bind(0)],
        unmodeled: vec![],
    })
}

#[test]
fn explicit_activation_preserves_staggered_starts_and_shared_delays() {
    CAPTURE.with(|c| *c.borrow_mut() = Some(vec![]));
    let sequence = Sequence::new();
    let mut runs: Vec<_> = [100, 150]
        .into_iter()
        .map(|start_ms| {
            let program = program();
            let mut session = Session::new(program.clone()).unwrap();
            session.share_delay_sequence(&sequence).unwrap();
            Running {
                participant: 7,
                name: format!("s{start_ms}"),
                session,
                names: names(&program),
                categories: Arc::new(BTreeMap::new()),
                timed: None,
                selectors: BTreeMap::new(),
                start_ms,
                started: false,
                initial_sets: vec![],
            }
        })
        .collect();
    let mut riders = vec![rider()];
    activate_due(&mut runs, &mut riders, &road(), 99.).unwrap();
    assert!(runs.iter().all(|r| !r.started));
    let mut fired = vec![];
    for tick in 3..=7 {
        let now = tick as f64 * TICK_MS;
        activate_due(&mut runs, &mut riders, &road(), now).unwrap();
        if tick == 3 {
            assert!(runs[0].started && !runs[1].started);
        }
        let input = rider_inputs(&riders[0], 0, &road(), now, false).unwrap();
        let mut sessions: Vec<_> = runs
            .iter_mut()
            .filter(|r| r.started)
            .map(|r| (&mut r.session, &input))
            .collect();
        walk_delays(&mut sessions, TICK_SECONDS).unwrap();
        for (i, run) in runs.iter().enumerate().filter(|(_, r)| r.started) {
            if run
                .session
                .read(Port {
                    node: 1,
                    field: FLOAT_VALUE,
                })
                .unwrap()
                == Some(Value::Integer(1))
                && !fired.iter().any(|&(owner, _)| owner == i)
            {
                fired.push((i, tick));
            }
        }
    }
    assert_eq!(fired, vec![(0, 5), (1, 7)]);
    activate_due(&mut runs, &mut riders, &road(), 500.).unwrap();
    assert!(runs.iter().all(|run| {
        run.session
            .read(Port {
                node: 1,
                field: FLOAT_VALUE,
            })
            .unwrap()
            == Some(Value::Integer(1))
    }));
    CAPTURE.with(|c| c.borrow_mut().take());
}

#[test]
fn legacy_activation_does_not_accept_a_future_lagged_sample() {
    CAPTURE.with(|c| *c.borrow_mut() = Some(vec![]));
    let program = program();
    let mut runs = vec![Running {
        participant: 7,
        name: "legacy".into(),
        session: Session::new(program.clone()).unwrap(),
        names: names(&program),
        categories: Arc::new(BTreeMap::new()),
        timed: None,
        selectors: BTreeMap::new(),
        start_ms: 100,
        started: false,
        initial_sets: vec![],
    }];
    let mut riders = vec![rider()];
    activate_legacy(&mut runs, &mut riders, &road()).unwrap();
    assert!(runs[0].started);
    assert_eq!(riders[0].next, 0);
    assert!(!riders[0].accept_until(99.).unwrap());
    assert_eq!(riders[0].next, 0);
    assert!(riders[0].accept_until(100.).unwrap());
    assert_eq!(riders[0].next, 1);
    CAPTURE.with(|c| c.borrow_mut().take());
}

/// A rotation about the vertical axis.
fn yaw(angle: f32) -> [f32; 4] {
    [0., (angle / 2.).sin(), 0., (angle / 2.).cos()]
}

/// The arrival rule of the research export, `ceil(k * 1000 / 30) - 1`.
fn arrival(k: u64) -> u64 {
    (k * 1000).div_ceil(30) - 1
}

/// Arrival-timed samples are first held at their own grid tick k for every
/// phase of k modulo 3, never at k - 1, and the keyframed pose then steps
/// from the newest sample at or before (k - 1) * 1000 / 30. A sample exactly
/// on an integer grid time (k divisible by 3) is also held at k; the export
/// avoids that boundary.
#[test]
fn arrival_timed_samples_are_held_at_their_own_grid_tick() {
    let at = |t_ms: u64, angle: f32| {
        let mut s = sample(t_ms, 10.);
        s.quaternion = yaw(angle);
        s.position = [t_ms as f32, 0., 0.];
        s
    };
    for k in (30..36).chain(74_748..74_754) {
        // Newest at or before (k - 1) * 1000 / 30, then one after it.
        let (from, decoy) = (arrival(k - 1), (k - 1) * 1000 / 30 + 1);
        let target = arrival(k);
        assert!(from < decoy && decoy < target, "k {k}");
        let samples = vec![
            at(from - 10, 0.),
            at(from, 0.2),
            at(decoy, 0.4),
            at(target, 0.9),
        ];
        let mut held = rider();
        held.nitrous = None;
        held.samples = samples.clone();
        held.accept_until(walk_ms(0., k - 1)).unwrap();
        assert_eq!(held.next, 2, "k {k}: held at k - 1");
        held.accept_until(walk_ms(0., k)).unwrap();
        assert_eq!(held.next, 4, "k {k}: not held at k");
        // One tick later the pose reads the target, keyframed from `from`.
        let pose = pose(&samples, 3, walk_ms(0., k + 1)).unwrap();
        let expected = keyframe_step(yaw(0.2), yaw(0.9));
        assert_eq!(pose, (expected, samples[3].position), "k {k}");
        for other in [0., 0.4] {
            assert_ne!(keyframe_step(yaw(other), yaw(0.9)), expected);
        }
        if k % 3 == 0 {
            let mut exact = rider();
            exact.nitrous = None;
            exact.samples = vec![at(k * 1000 / 30, 0.)];
            exact.accept_until(walk_ms(0., k - 1)).unwrap();
            assert_eq!(exact.next, 0, "k {k}: exact time held at k - 1");
            exact.accept_until(walk_ms(0., k)).unwrap();
            assert_eq!(exact.next, 1, "k {k}: exact time not held at k");
        }
    }
}

#[test]
fn grid_epoch_preserves_exact_second_and_phase_boundaries() {
    for second in [1, 2, 3, 10, 100, 1000] {
        let begin = second * 1000;
        assert_eq!(previous_tick(begin - 1, 0.), second * 30 - 1);
        assert_eq!(previous_tick(begin, 0.), second * 30);
        assert_eq!(previous_tick(begin + 1, 0.), second * 30);
        assert_eq!(previous_tick(begin + 99, 100.), second * 30 - 1);
        assert_eq!(previous_tick(begin + 100, 100.), second * 30);
    }
}
