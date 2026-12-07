// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::scoring::events::{
    Connection, Delivery, Dispatch, Endpoint, Graph, Handler, PropertyHandler, Remote,
};
use std::collections::BTreeSet;

fn port(node: u16) -> Port {
    Port { node, field: 7 }
}
fn endpoint(node: u16, event: u32) -> Endpoint {
    Endpoint { node, event }
}
fn isolated(initial: Option<f32>, ports: Vec<Port>) -> Definition {
    Definition {
        kind: Kind::Float,
        initial: initial.map(Value::Float),
        ports,
        listeners: vec![],
    }
}

#[test]
fn grouped_outputs_retain_all_values_before_ordered_notifications_and_roll_back() {
    #[derive(Clone)]
    struct Batch {
        store: Store,
        trace: Vec<(u16, [Value; 2])>,
    }
    impl Handler for Batch {
        fn handle(&mut self, _: Endpoint, _: &mut Dispatch<'_>) -> Result<(), Error> {
            Ok(())
        }
    }
    impl PropertyHandler for Batch {
        fn properties(&mut self) -> &mut Store {
            &mut self.store
        }
        fn property_changed(
            &mut self,
            target: Port,
            _: bool,
            d: &mut Dispatch<'_>,
        ) -> Result<(), Error> {
            self.trace.push((
                target.node,
                [
                    self.store.read(port(0))?.unwrap(),
                    self.store.read(port(1))?.unwrap(),
                ],
            ));
            if target.node == 0 {
                d.register(self, Registration::Notify(port(1)))?;
            }
            Ok(())
        }
    }
    let original = Batch {
        store: Store::with_registrations(
            2,
            vec![isolated(None, vec![port(0)]), isolated(None, vec![port(1)])],
            &[Registration::Notify(port(0))],
        )
        .unwrap(),
        trace: vec![],
    };
    let graph = Graph::new(2, vec![]).unwrap();
    let values = [(port(0), Value::Float(2.0)), (port(1), Value::Float(3.0))];
    let (next, _) = graph
        .transaction(&original, |s, d| d.publish_together(s, &values))
        .unwrap();
    assert_eq!(
        next.trace,
        [
            (0, [Value::Float(2.0), Value::Float(3.0)]),
            (1, [Value::Float(2.0), Value::Float(3.0)])
        ]
    );
    for invalid in [
        vec![values[0].clone(), (port(1), Value::Boolean(true))],
        vec![values[0].clone(), values[0].clone()],
    ] {
        assert!(
            graph
                .transaction(&original, |s, d| {
                    let _ = d.publish_together(s, &invalid);
                    Ok(())
                })
                .is_err()
        );
        assert_eq!(original.store.read(port(0)).unwrap(), None);
    }
}

#[test]
fn grouped_publication_respects_bindings_removed_before_and_during_notification() {
    #[derive(Clone)]
    struct Retiring {
        store: Store,
        disabled: BTreeSet<u16>,
        notifications: Vec<u32>,
    }
    impl Handler for Retiring {
        fn enabled(&self, node: u16) -> bool {
            !self.disabled.contains(&node)
        }
        fn handle(&mut self, _: Endpoint, _: &mut Dispatch<'_>) -> Result<(), Error> {
            Ok(())
        }
    }
    impl PropertyHandler for Retiring {
        fn properties(&mut self) -> &mut Store {
            &mut self.store
        }
        fn property_changed(
            &mut self,
            target: Port,
            _: bool,
            _: &mut Dispatch<'_>,
        ) -> Result<(), Error> {
            self.notifications.push(target.field);
            self.disabled.insert(1);
            Ok(())
        }
    }
    let first = Port { node: 2, field: 1 };
    let second = Port { node: 2, field: 2 };
    let graph = Graph::new(3, vec![]).unwrap();
    let original = Retiring {
        store: Store::with_registrations(
            3,
            vec![
                isolated(None, vec![port(0), first]),
                isolated(None, vec![port(1), second]),
            ],
            &[Registration::Notify(first), Registration::Notify(second)],
        )
        .unwrap(),
        disabled: BTreeSet::new(),
        notifications: vec![],
    };
    let values = [(port(0), Value::Float(2.)), (port(1), Value::Float(3.))];
    let (next, _) = graph
        .transaction(&original, |s, d| d.publish_together(s, &values))
        .unwrap();
    // Both cells are retained before the first callback. That callback removes
    // source 1's binding, so its subsequent notification no longer runs, even
    // though the observer (node 2) remains active.
    assert_eq!(next.notifications, [1]);
    assert_eq!(next.store.read(port(1)).unwrap(), Some(Value::Float(3.)));
    let (last, _) = graph
        .transaction(&next, |s, d| {
            d.publish_together(s, &[(port(1), Value::Float(9.))])
        })
        .unwrap();
    assert_eq!(last.notifications, [1]);
    assert_eq!(last.store.read(port(1)).unwrap(), Some(Value::Float(3.)));
}
fn forward(source: u16, target: u16) -> Registration {
    Registration::Forward {
        source: port(source),
        target: port(target),
    }
}
#[test]
fn multiple_sources_forward_into_a_distinct_cell_without_overwriting_each_other() {
    let mut original = State::new(None, 0);
    original.properties = Store::with_registrations(
        3,
        vec![
            isolated(Some(2.0), vec![port(0)]),
            isolated(Some(8.0), vec![port(1)]),
            isolated(None, vec![port(2)]),
        ],
        &[forward(0, 2), forward(1, 2), Registration::Notify(port(2))],
    )
    .unwrap();
    assert_eq!(original.properties.read(port(2)), Ok(None));
    let graph = Graph::new(3, vec![]).unwrap();
    let (a, _) = graph
        .publish(&original, port(0), Value::Float(4.0))
        .unwrap();
    assert_eq!(a.value(port(1)), 8.0);
    assert_eq!(a.value(port(2)), 4.0);
    let (b, _) = graph.publish(&a, port(1), Value::Float(-1.0)).unwrap();
    assert_eq!(b.value(port(0)), 4.0);
    assert_eq!(b.value(port(2)), -1.0);
    let (c, _) = graph.publish(&b, port(1), Value::Float(-1.0)).unwrap();
    assert_eq!(
        c.trace,
        [
            (port(2), true, 4.0),
            (port(2), false, -1.0),
            (port(2), false, -1.0)
        ]
    );
    assert!(original.trace.is_empty());
    assert_eq!(original.value(port(0)), 2.0);
}
#[test]
fn forward_reads_current_source_after_prior_nested_callback_and_failures_rollback() {
    let mut original = State::new(None, 1);
    original.properties = Store::with_registrations(
        3,
        vec![
            isolated(None, vec![port(0), port(1)]),
            isolated(None, vec![port(2)]),
        ],
        &[
            Registration::Notify(port(1)),
            forward(0, 2),
            Registration::Notify(port(2)),
        ],
    )
    .unwrap();
    let graph = Graph::new(3, vec![]).unwrap();
    let (next, _) = graph
        .publish(&original, port(0), Value::Float(5.0))
        .unwrap();
    assert_eq!(
        next.trace,
        [
            (port(1), true, 5.0),
            (port(1), false, 0.0),
            (port(2), true, 0.0),
            (port(2), false, 0.0)
        ]
    );
    for mode in [3, 4] {
        original.mode = mode;
        let before = original.clone();
        assert!(
            graph
                .publish(&original, port(0), Value::Float(5.0))
                .is_err()
        );
        assert_eq!(before, original);
    }
}
#[test]
fn forwarding_cycles_and_invalid_registrations_are_bounded_and_atomic() {
    let cells = vec![
        isolated(None, vec![port(0)]),
        isolated(None, vec![port(1)]),
        isolated(None, vec![port(2)]),
    ];
    let mut state = State::new(None, 0);
    state.properties =
        Store::with_registrations(3, cells.clone(), &[forward(0, 1), forward(1, 0)]).unwrap();
    assert_eq!(
        Graph::new(3, vec![])
            .unwrap()
            .publish(&state, port(0), Value::Float(1.0)),
        Err(Error::Bound)
    );
    assert_eq!(state.properties.read(port(0)), Ok(None));
    assert!(Store::with_registrations(3, cells.clone(), &[forward(0, 4)]).is_err());
    assert!(
        Store::with_registrations(3, cells.clone(), &vec![forward(0, 1); MAX_LISTENERS + 1])
            .is_err()
    );
    let mut mixed = cells.clone();
    mixed[1].kind = Kind::Boolean;
    assert!(Store::with_registrations(3, mixed, &[forward(0, 1)]).is_err());
    let mut local = cells;
    local[0].listeners.push(port(0));
    assert!(Store::with_registrations(3, local, &[]).is_err());
}
fn cell(initial: Option<Value>, listeners: Vec<Port>) -> Definition {
    Definition {
        kind: Kind::Float,
        initial,
        ports: vec![port(0), port(1), port(2)],
        listeners,
    }
}
#[derive(Clone, Debug, PartialEq)]
struct State {
    properties: Store,
    trace: Vec<(Port, bool, f32)>,
    banked: Vec<f32>,
    mode: u8,
}
impl State {
    fn new(initial: Option<Value>, mode: u8) -> Self {
        Self {
            properties: Store::new(3, vec![cell(initial, vec![port(1), port(2)])]).unwrap(),
            trace: vec![],
            banked: vec![],
            mode,
        }
    }
    fn value(&self, target: Port) -> f32 {
        match self.properties.read(target).unwrap().unwrap() {
            Value::Float(value) => value,
            _ => panic!("test property type"),
        }
    }
}
impl Handler for State {
    fn handle(&mut self, target: Endpoint, dispatch: &mut Dispatch<'_>) -> Result<(), Error> {
        if target == endpoint(2, 9) {
            self.banked.push(self.value(port(2)));
            dispatch.publish(self, port(0), Value::Float(0.0))?;
        }
        Ok(())
    }
}
impl PropertyHandler for State {
    fn properties(&mut self) -> &mut Store {
        &mut self.properties
    }
    fn property_changed(
        &mut self,
        target: Port,
        first: bool,
        dispatch: &mut Dispatch<'_>,
    ) -> Result<(), Error> {
        let value = self.value(target);
        self.trace.push((target, first, value));
        if target == port(1) {
            match self.mode {
                1 if value > 0.0 => dispatch.publish(self, port(0), Value::Float(0.0))?,
                2 if value > 0.0 => dispatch.emit(self, endpoint(1, 8))?,
                3 => {
                    let _ = dispatch.publish(self, port(0), Value::Float(value));
                }
                4 => {
                    let _ = dispatch.publish(self, port(0), Value::Boolean(true));
                }
                5 if value > 0.0 => {
                    dispatch.register(self, Registration::Notify(port(2)))?;
                    dispatch.publish(self, port(0), Value::Float(0.0))?;
                }
                6 => {
                    assert!(!dispatch.initialize(
                        self,
                        port(0),
                        Value::Float(9.0),
                        DefaultMode::IfUnready
                    )?);
                }
                7 => {
                    let _ = dispatch.register(self, Registration::Notify(port(9)));
                }
                8 => {
                    let _ = dispatch.initialize(
                        self,
                        port(0),
                        Value::Boolean(true),
                        DefaultMode::Override,
                    );
                }
                _ => {}
            }
        }
        Ok(())
    }
}

#[test]
fn defaults_fill_once_and_explicit_override_notifies_as_initialization() {
    let original = State::new(None, 6);
    let graph = Graph::new(3, vec![]).unwrap();
    let (mut next, _) = graph
        .transaction(&original, |s, d| {
            assert!(d.initialize(s, port(0), Value::Float(2.0), DefaultMode::IfUnready)?);
            assert!(!d.initialize(s, port(1), Value::Float(3.0), DefaultMode::IfUnready)?);
            assert!(d.initialize(s, port(0), Value::Float(2.0), DefaultMode::Override)?);
            Ok(())
        })
        .unwrap();
    assert_eq!(next.value(port(0)), 2.0);
    assert_eq!(
        next.trace,
        [
            (port(1), true, 2.0),
            (port(2), true, 2.0),
            (port(1), true, 2.0),
            (port(2), true, 2.0),
        ]
    );
    next.mode = 0;
    let (next, _) = graph.publish(&next, port(0), Value::Float(2.0)).unwrap();
    assert_eq!(
        &next.trace[4..],
        &[(port(1), false, 2.0), (port(2), false, 2.0)]
    );
    assert_eq!(original.properties.read(port(0)), Ok(None));
}

#[test]
fn initialization_retains_before_nested_callbacks_and_latches_failures() {
    let graph = Graph::new(3, vec![]).unwrap();
    let original = State::new(Some(Value::Float(7.0)), 1);
    let (next, _) = graph
        .transaction(&original, |s, d| {
            d.initialize(s, port(0), Value::Float(5.0), DefaultMode::Override)?;
            Ok(())
        })
        .unwrap();
    assert_eq!(
        next.trace,
        [
            (port(1), true, 5.0),
            (port(1), false, 0.0),
            (port(2), false, 0.0),
            (port(2), true, 0.0),
        ]
    );
    assert_eq!(original.value(port(0)), 7.0);
    for mode in [3, 4, 7, 8] {
        let original = State::new(None, mode);
        assert!(
            graph
                .transaction(&original, |s, d| {
                    let _ = d.initialize(s, port(0), Value::Float(5.0), DefaultMode::IfUnready);
                    Ok(())
                })
                .is_err()
        );
        assert_eq!(original.properties.read(port(0)), Ok(None));
        assert!(original.trace.is_empty());
    }
}

#[test]
fn construction_registrations_are_silent_and_publication_snapshots_are_stable() {
    let mut original = State::new(None, 0);
    original.properties = Store::new(3, vec![cell(None, vec![])]).unwrap();
    let graph = Graph::new(3, vec![]).unwrap();
    let (next, _) = graph
        .transaction(&original, |s, d| {
            d.initialize(s, port(0), Value::Float(2.0), DefaultMode::IfUnready)?;
            d.register(s, Registration::Notify(port(1)))?;
            assert!(s.trace.is_empty());
            d.publish(s, port(0), Value::Float(3.0))
        })
        .unwrap();
    assert_eq!(next.trace, [(port(1), false, 3.0)]);

    original.mode = 5;
    original.properties = Store::new(3, vec![cell(None, vec![port(1)])]).unwrap();
    let (next, _) = graph
        .publish(&original, port(0), Value::Float(2.0))
        .unwrap();
    assert_eq!(
        next.trace,
        [
            (port(1), true, 2.0),
            (port(1), false, 0.0),
            (port(2), false, 0.0),
        ]
    );
}

#[test]
fn late_forwarding_has_no_catchup_and_registration_limits_include_initial_listeners() {
    let graph = Graph::new(3, vec![]).unwrap();
    let mut original = State::new(None, 0);
    original.properties = Store::new(
        3,
        vec![
            isolated(Some(4.0), vec![port(0)]),
            isolated(None, vec![port(1)]),
        ],
    )
    .unwrap();
    let (next, _) = graph
        .transaction(&original, |s, d| {
            d.register(s, forward(0, 1))?;
            assert_eq!(s.properties.read(port(1)), Ok(None));
            d.initialize(s, port(0), Value::Float(6.0), DefaultMode::Override)?;
            Ok(())
        })
        .unwrap();
    assert_eq!(next.value(port(1)), 6.0);
    let mut bounded = original.clone();
    bounded.properties = Store::new(3, vec![cell(None, vec![port(1); MAX_LISTENERS])]).unwrap();
    assert_eq!(
        graph.transaction(&bounded, |s, d| {
            let _ = d.register(s, Registration::Notify(port(2)));
            Ok(())
        }),
        Err(Error::Bound)
    );
    assert!(
        graph
            .transaction(&original, |s, d| {
                for _ in 0..=crate::scoring::events::MAX_STEPS {
                    d.initialize(s, port(0), Value::Float(1.0), DefaultMode::IfUnready)?;
                }
                Ok(())
            })
            .is_err()
    );
}

#[test]
fn aliases_read_current_shared_value_after_nested_publication() {
    let original = State::new(None, 1);
    let graph = Graph::new(3, vec![]).unwrap();
    let (next, output) = graph
        .publish(&original, port(0), Value::Float(5.0))
        .unwrap();
    assert!(output.is_empty());
    assert_eq!(
        next.trace,
        [
            (port(1), true, 5.0),
            (port(1), false, 0.0),
            (port(2), false, 0.0),
            (port(2), true, 0.0),
        ]
    );
    assert_eq!(original.properties.read(port(2)), Ok(None));
    assert_eq!(next.properties.read(port(2)), Ok(Some(Value::Float(0.0))));
    assert_eq!(
        next.properties.read(Port {
            node: 2,
            field: 999
        }),
        Err(Error::MissingInput)
    );
    assert!(original.trace.is_empty());
}

#[test]
fn equal_values_and_repeated_registrations_are_not_coalesced() {
    let mut original = State::new(Some(Value::Float(0.0)), 0);
    original.properties = Store::new(
        3,
        vec![cell(
            Some(Value::Float(0.0)),
            vec![port(2), port(1), port(2)],
        )],
    )
    .unwrap();
    let graph = Graph::new(3, vec![]).unwrap();
    for _ in 0..2 {
        let (next, _) = graph
            .publish(&original, port(0), Value::Float(0.0))
            .unwrap();
        original = next;
    }
    assert_eq!(
        original.trace,
        [
            (port(2), false, 0.0),
            (port(1), false, 0.0),
            (port(2), false, 0.0),
            (port(2), false, 0.0),
            (port(1), false, 0.0),
            (port(2), false, 0.0),
        ]
    );
}

#[test]
fn property_event_property_chain_banks_before_reset_and_defers_remote_output() {
    let original = State::new(None, 2);
    let remote = Remote { bus: 0, index: 17 };
    let graph = Graph::new(
        3,
        vec![Connection {
            source: endpoint(1, 8),
            target: endpoint(2, 9),
            delivery: Delivery::NetworkedClientAndServer(remote),
        }],
    )
    .unwrap();
    let (next, output) = graph
        .publish(&original, port(0), Value::Float(125.0))
        .unwrap();
    assert_eq!(next.banked, [125.0]);
    assert_eq!(next.value(port(2)), 0.0);
    assert_eq!(next.trace.last(), Some(&(port(2), true, 0.0)));
    assert_eq!(output.len(), 1);
    assert_eq!(output[0].source, endpoint(1, 8));
    assert_eq!(output[0].connections, [remote]);
    assert!(original.banked.is_empty());
    let other_session = State::new(Some(Value::Float(30.0)), 0);
    assert_eq!(other_session.value(port(1)), 30.0);
}

#[test]
fn swallowed_nested_errors_and_cycles_poison_whole_candidate() {
    let graph = Graph::new(3, vec![]).unwrap();
    for (mode, error) in [(3, Error::Bound), (4, Error::InvalidGraph)] {
        let original = State::new(None, mode);
        let before = original.clone();
        assert_eq!(
            graph.publish(&original, port(0), Value::Float(1.0)),
            Err(error)
        );
        assert_eq!(original, before);
    }
}

#[test]
fn malformed_layout_and_publication_fail_without_mutation() {
    for definition in [
        cell(Some(Value::Integer(0)), vec![]),
        cell(Some(Value::Float(f32::NAN)), vec![]),
        cell(None, vec![Port { node: 1, field: 99 }]),
        Definition {
            ports: vec![],
            ..cell(None, vec![])
        },
        Definition {
            ports: vec![port(0), port(0)],
            ..cell(None, vec![])
        },
    ] {
        assert!(Store::new(3, vec![definition]).is_err());
    }
    assert_eq!(
        Store::new(2, vec![cell(None, vec![])]),
        Err(Error::UnknownNode)
    );
    assert_eq!(
        Store::new(3, vec![cell(None, vec![]), cell(None, vec![])]),
        Err(Error::InvalidGraph)
    );
    assert_eq!(
        Store::new(3, vec![cell(None, vec![port(1); MAX_LISTENERS + 1])]),
        Err(Error::Bound)
    );
    let original = State::new(None, 0);
    let graph = Graph::new(3, vec![]).unwrap();
    for (value, error) in [
        (Value::Boolean(false), Error::InvalidGraph),
        (Value::Float(f32::INFINITY), Error::NonFinite),
    ] {
        assert_eq!(graph.publish(&original, port(0), value), Err(error));
        assert_eq!(original.properties.read(port(0)), Ok(None));
    }
    assert_eq!(
        Graph::new(2, vec![])
            .unwrap()
            .publish(&original, port(0), Value::Float(0.0)),
        Err(Error::InvalidGraph)
    );
}

#[test]
fn publication_fanout_consumes_the_shared_dispatch_budget() {
    // A forwarding cycle re-publishes without end; the shared budget stops
    // it and the whole candidate, including the first write, is discarded.
    let mut original = State::new(None, 0);
    original.properties = Store::with_registrations(
        3,
        vec![isolated(None, vec![port(0)]), isolated(None, vec![port(2)])],
        &[forward(0, 2), forward(2, 0)],
    )
    .unwrap();
    let graph = Graph::new(3, vec![]).unwrap();
    assert_eq!(
        graph.publish(&original, port(0), Value::Float(1.0)),
        Err(Error::Bound)
    );
    assert!(original.trace.is_empty());
    assert_eq!(original.properties.read(port(2)), Ok(None));
}

/// lane-perf (2026-12-07): the interpreter clones its whole state per
/// transaction; the store's cells, ports and registrations are shared by a
/// clone and copied only where one side writes, and a clone reads, compares
/// and formats as the store it was taken from.
#[test]
fn a_cloned_store_shares_its_cells_until_one_side_writes() {
    let mut store = Store::with_registrations(
        3,
        vec![
            isolated(Some(1.0), vec![port(0)]),
            isolated(None, vec![port(1), port(2)]),
        ],
        &[Registration::Notify(port(2))],
    )
    .unwrap();
    let copy = store.clone();
    assert!(Arc::ptr_eq(&store.cells, &copy.cells));
    assert!(Arc::ptr_eq(&store.ports, &copy.ports));
    assert!(Arc::ptr_eq(&store.registrations, &copy.registrations));
    assert_eq!(format!("{store:?}"), format!("{copy:?}"));
    let change = store.write(port(1), Value::Float(2.5)).unwrap();
    assert!(change.first);
    assert_eq!(change.listeners, vec![Registration::Notify(port(2))]);
    // The written cell is the writer's own; the other cell and the layout
    // stay shared, and the clone still reads what it had.
    assert!(!Arc::ptr_eq(&store.cells, &copy.cells));
    assert!(Arc::ptr_eq(&store.cells[0], &copy.cells[0]));
    assert!(!Arc::ptr_eq(&store.cells[1], &copy.cells[1]));
    assert!(Arc::ptr_eq(&store.ports, &copy.ports));
    assert_eq!(store.read(port(2)).unwrap(), Some(Value::Float(2.5)));
    assert_eq!(copy.read(port(2)).unwrap(), None);
    assert_ne!(store, copy);
    let mut again = copy.clone();
    again.write(port(1), Value::Float(2.5)).unwrap();
    assert_eq!(again, store);
    // A refused write changes nothing on either side.
    assert!(again.write(port(0), Value::Boolean(true)).is_err());
    assert_eq!(again, store);
    again.register(Registration::Notify(port(1))).unwrap();
    assert_eq!(
        copy.listeners(port(1)).unwrap(),
        vec![Registration::Notify(port(2))]
    );
    assert_eq!(
        again.listeners(port(1)).unwrap(),
        vec![Registration::Notify(port(2)), Registration::Notify(port(1))]
    );
}
