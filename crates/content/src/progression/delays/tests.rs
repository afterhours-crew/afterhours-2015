// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::graph::tests::{Memory, edge, local};
use nfs_frostbite::ebx::Fields;

const STABLE: u32 = 77;
fn structure(rows: &[(&str, Value)]) -> Value {
    Value::Struct(Fields(
        rows.iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect(),
    ))
}
fn enumeration(name: &str) -> Value {
    Value::Enum {
        value: 0,
        name: Some(name.into()),
    }
}
fn event(source: usize, output: u32, target: usize, input: u32) -> Value {
    structure(&[
        ("Source", local(source)),
        ("Target", local(target)),
        ("SourceEvent", structure(&[("Id", Value::UInt32(output))])),
        ("TargetEvent", structure(&[("Id", Value::UInt32(input))])),
        (
            "TargetType",
            enumeration("EventConnectionTargetType_Server"),
        ),
    ])
}
fn fixture() -> Memory {
    let mut m = Memory::default();
    m.put(
        "a",
        0,
        "LogicPrefabBlueprint",
        &[
            ("Objects", Value::Array((1..=7).map(local).collect())),
            (
                "LinkConnections",
                Value::Array(vec![
                    edge(local(1), STABLE, local(3), 0),
                    edge(local(4), STABLE, local(6), 0),
                ]),
            ),
            ("PropertyConnections", Value::Array(vec![])),
            (
                "EventConnections",
                Value::Array(vec![
                    event(1, ACTIVATED, 2, IN),
                    event(2, OUT, 7, IN),
                    event(7, OUT, 1, COMPLETE),
                    event(4, ACTIVATED, 5, IN),
                    event(5, OUT, 4, COMPLETE),
                ]),
            ),
        ],
    );
    for (i, seconds) in [(2, 2.25), (5, 0.), (7, 0.5)] {
        m.put(
            "a",
            i,
            "DelayEntityData",
            &[
                ("Delay", Value::Float32(seconds)),
                ("Realm", enumeration("Realm_Server")),
                ("TimeDeltaType", enumeration("TimeDeltaType_World")),
                ("AutoStart", Value::Bool(false)),
                ("RunOnce", Value::Bool(false)),
                ("RemoveDuplicateEvents", Value::Bool(true)),
            ],
        );
    }
    for (node, key, id) in [(1, 3, 100), (4, 6, 200)] {
        m.put("a", node, OBJECTIVE, &[]);
        m.put(
            "a",
            key,
            "StableUniqueIdEntityData",
            &[("StableUniqueId64", Value::UInt64(id))],
        );
    }
    m
}
fn fields(m: &mut Memory, node: usize) -> &mut Vec<(String, Value)> {
    &mut m.0.get_mut(&("a".into(), node)).unwrap().fields.0
}
fn set(m: &mut Memory, node: usize, key: &str, value: Value) {
    fields(m, node)
        .iter_mut()
        .find(|(k, _)| k == key)
        .unwrap()
        .1 = value;
}
fn events(m: &mut Memory) -> &mut Vec<Value> {
    let Value::Array(rows) = &mut fields(m, 0)
        .iter_mut()
        .find(|(k, _)| k == "EventConnections")
        .unwrap()
        .1
    else {
        panic!()
    };
    rows
}

#[test]
fn selected_objectives_keep_independent_chains_and_fractional_world_time() {
    let all = read(&mut fixture(), "a", STABLE, &BTreeSet::from([100, 200])).unwrap();
    assert_eq!(
        all,
        vec![
            Delay {
                objective: 100,
                duration: Duration::from_millis(2750)
            },
            Delay {
                objective: 200,
                duration: Duration::ZERO
            }
        ]
    );
    let mut m = fixture();
    // An unselected race result is not interpreted as a timer.
    events(&mut m)[4] = event(5, 99, 4, COMPLETE);
    assert_eq!(
        read(&mut m, "a", STABLE, &BTreeSet::from([100])).unwrap(),
        all[..1]
    );
    assert!(read(&mut m, "a", STABLE, &BTreeSet::from([200])).is_err());
    assert!(read(&mut m, "a", STABLE, &BTreeSet::from([300])).is_err());
}

#[test]
fn timer_does_not_ignore_gates_other_objectives_resets_or_client_delivery() {
    for replacement in [
        event(4, ACTIVATED, 2, IN),
        event(7, OUT, 2, IN),
        event(1, COMPLETE, 2, IN),
    ] {
        let mut m = fixture();
        events(&mut m)[0] = replacement;
        assert!(read(&mut m, "a", STABLE, &BTreeSet::from([100])).is_err());
    }
    for extra in [
        event(4, ACTIVATED, 2, IN),
        event(1, ACTIVATED, 2, 123),
        event(4, ACTIVATED, 1, COMPLETE),
    ] {
        let mut m = fixture();
        events(&mut m).push(extra);
        assert!(read(&mut m, "a", STABLE, &BTreeSet::from([100])).is_err());
    }
    for index in [0, 1, 2] {
        let mut m = fixture();
        let Value::Struct(row) = &mut events(&mut m)[index] else {
            panic!()
        };
        row.0.iter_mut().find(|(k, _)| k == "TargetType").unwrap().1 =
            enumeration("EventConnectionTargetType_Client");
        assert!(read(&mut m, "a", STABLE, &BTreeSet::from([100])).is_err());
    }
    let mut m = fixture();
    m.0.get_mut(&("a".into(), 2)).unwrap().class = "EventGateEntityData".into();
    assert!(read(&mut m, "a", STABLE, &BTreeSet::from([100])).is_err());
}

#[test]
fn unsupported_clock_policy_dynamic_duration_and_bounds_fail_closed() {
    for (key, value) in [
        ("Realm", enumeration("Realm_Client")),
        ("TimeDeltaType", enumeration("TimeDeltaType_Real")),
        ("AutoStart", Value::Bool(true)),
        ("RunOnce", Value::Bool(true)),
        ("RemoveDuplicateEvents", Value::Bool(false)),
        ("Delay", Value::Float32(f32::NAN)),
        ("Delay", Value::Float32(-1.)),
        ("Delay", Value::Float32(3601.)),
    ] {
        let mut m = fixture();
        set(&mut m, 2, key, value);
        assert!(
            read(&mut m, "a", STABLE, &BTreeSet::from([100])).is_err(),
            "{key}"
        );
    }
    let mut m = fixture();
    set(
        &mut m,
        0,
        "PropertyConnections",
        Value::Array(vec![edge(local(1), 99, local(2), 101)]),
    );
    assert!(read(&mut m, "a", STABLE, &BTreeSet::from([100])).is_err());
    for ids in [BTreeSet::new(), BTreeSet::from([0]), (1..=65).collect()] {
        assert!(read(&mut fixture(), "a", STABLE, &ids).is_err());
    }
    let mut m = fixture();
    set(&mut m, 6, "StableUniqueId64", Value::UInt64(100));
    assert!(read(&mut m, "a", STABLE, &BTreeSet::from([100])).is_err());
}

/// style01's FMV01 Delay is 900 s (installed; E1026 flow 9 935.394 s).
#[test]
fn a_fifteen_minute_delay_is_an_authored_duration() {
    let mut m = fixture();
    set(&mut m, 2, "Delay", Value::Float32(900.));
    set(&mut m, 7, "Delay", Value::Float32(0.));
    assert_eq!(
        read(&mut m, "a", STABLE, &BTreeSet::from([100])).unwrap(),
        [Delay {
            objective: 100,
            duration: Duration::from_secs(900)
        }]
    );
}

/// outlaw01's FMVGate shape across two prefabs: progression "p" holds the
/// opener CompareBool (#75) between chapter "s" (opener objective 100) and
/// chapter "o" (gate #19, close #35, start #36, Delay #37, objective 200).
mod gated {
    use super::*;
    use crate::messages::conditional as c;
    const ACTIVE: u32 = 1_010_522_579;
    const COMPLETED: u32 = 1_514_830_046;
    const OPENER_OUT: u32 = 11;
    const OPEN_IN: u32 = 12;
    fn compare_bool(m: &mut Memory, asset: &str, index: usize) {
        m.put(
            asset,
            index,
            "CompareBoolEntityData",
            &[
                ("Realm", enumeration("Realm_Server")),
                ("Bool", Value::Bool(false)),
                ("TriggerOnPropertyChange", Value::Bool(true)),
                ("TriggerOnStart", Value::Bool(false)),
                ("AlwaysSend", Value::Bool(false)),
            ],
        );
    }
    fn blueprint(m: &mut Memory, asset: &str, objects: usize, tables: [Vec<Value>; 3]) {
        let [links, properties, events] = tables;
        m.put(
            asset,
            0,
            "LogicPrefabBlueprint",
            &[
                ("Interface", local(1)),
                ("Objects", Value::Array((2..=objects).map(local).collect())),
                ("LinkConnections", Value::Array(links)),
                ("PropertyConnections", Value::Array(properties)),
                ("EventConnections", Value::Array(events)),
            ],
        );
        m.put(asset, 1, "InterfaceDescriptorData", &[]);
    }
    fn objective(m: &mut Memory, asset: &str, id: u64) {
        m.put(asset, 2, OBJECTIVE, &[]);
        m.put(
            asset,
            3,
            "StableUniqueIdEntityData",
            &[("StableUniqueId64", Value::UInt64(id))],
        );
    }
    fn fixture() -> Memory {
        let mut m = Memory::default();
        m.put(
            "p",
            0,
            "LogicPrefabBlueprint",
            &[
                ("Objects", Value::Array((1..=3).map(local).collect())),
                ("LinkConnections", Value::Array(vec![])),
                (
                    "PropertyConnections",
                    Value::Array(vec![edge(local(1), OPENER_OUT, local(2), c::BOOL)]),
                ),
                (
                    "EventConnections",
                    Value::Array(vec![event(2, c::TRUE, 3, OPEN_IN)]),
                ),
            ],
        );
        for (index, asset) in [(1, "s"), (3, "o")] {
            m.put(
                "p",
                index,
                "LogicPrefabReferenceObjectData",
                &[("Blueprint", crate::graph::tests::ptr(asset, 0))],
            );
        }
        compare_bool(&mut m, "p", 2);
        blueprint(
            &mut m,
            "s",
            3,
            [
                vec![edge(local(2), STABLE, local(3), 0)],
                vec![edge(local(2), COMPLETED, local(1), OPENER_OUT)],
                vec![],
            ],
        );
        objective(&mut m, "s", 100);
        blueprint(
            &mut m,
            "o",
            7,
            [
                vec![edge(local(2), STABLE, local(3), 0)],
                vec![
                    edge(local(2), ACTIVE, local(4), c::BOOL_IN),
                    edge(local(4), c::BOOL_OUT, local(6), c::BOOL),
                    edge(local(2), COMPLETED, local(5), c::BOOL),
                ],
                vec![
                    event(1, OPEN_IN, 4, c::OPEN),
                    event(5, c::TRUE, 4, c::CLOSE),
                    event(6, c::TRUE, 7, IN),
                    event(7, OUT, 2, COMPLETE),
                ],
            ],
        );
        objective(&mut m, "o", 200);
        m.put(
            "o",
            4,
            "PropertyGateEntityData",
            &[
                ("Realm", enumeration("Realm_Server")),
                ("Default", Value::Bool(false)),
                ("WritePropertyOnOpenGate", Value::Bool(true)),
            ],
        );
        compare_bool(&mut m, "o", 5);
        compare_bool(&mut m, "o", 6);
        m.put(
            "o",
            7,
            "DelayEntityData",
            &[
                ("Delay", Value::Float32(180.)),
                ("Realm", enumeration("Realm_Server")),
                ("TimeDeltaType", enumeration("TimeDeltaType_World")),
                ("AutoStart", Value::Bool(false)),
                ("RunOnce", Value::Bool(false)),
                ("RemoveDuplicateEvents", Value::Bool(true)),
            ],
        );
        m
    }
    fn compile(m: &mut Memory, ids: &[u64]) -> Result<Vec<GatedDelay>, Error> {
        let mut g = Graph::new(m);
        let nodes = g.read(Site::root("p"))?;
        gated(&mut g, &nodes, STABLE, &ids.iter().copied().collect())
    }
    fn put_field(m: &mut Memory, key: (&str, usize), name: &str, value: Value) {
        let fields = &mut m.0.get_mut(&(key.0.into(), key.1)).unwrap().fields.0;
        match fields.iter_mut().find(|(k, _)| k == name) {
            Some(field) => field.1 = value,
            None => fields.push((name.into(), value)),
        }
    }

    #[test]
    fn a_completion_gated_timer_names_its_opener_and_duration() {
        assert_eq!(
            compile(&mut fixture(), &[200]).unwrap(),
            [GatedDelay {
                objective: 200,
                opener: 100,
                duration: Duration::from_secs(180),
            }]
        );
        // The opener itself has no gated timer; an unknown id is refused.
        assert!(compile(&mut fixture(), &[100]).is_err());
        assert!(compile(&mut fixture(), &[300]).is_err());
        assert!(compile(&mut fixture(), &[]).is_err());
    }

    #[test]
    fn other_flags_inputs_or_wiring_refuse_the_gated_timer() {
        let refused: [(&str, usize, &str, Value); 7] = [
            // The opener firing on start, or with another Bool default.
            ("p", 2, "TriggerOnStart", Value::Bool(true)),
            ("p", 2, "Bool", Value::Bool(true)),
            // A gate that does not write on open or starts open.
            ("o", 4, "WritePropertyOnOpenGate", Value::Bool(false)),
            ("o", 4, "Default", Value::Bool(true)),
            // A client-side start comparison or a real-time delay.
            ("o", 6, "Realm", enumeration("Realm_Client")),
            ("o", 7, "TimeDeltaType", enumeration("TimeDeltaType_Real")),
            ("o", 5, "AlwaysSend", Value::Bool(true)),
        ];
        for (asset, index, name, value) in refused {
            let mut m = fixture();
            put_field(&mut m, (asset, index), name, value);
            assert!(compile(&mut m, &[200]).is_err(), "{asset}#{index} {name}");
        }
        // The opener watching IsActive instead of Completed.
        let mut m = fixture();
        put_field(
            &mut m,
            ("s", 0),
            "PropertyConnections",
            Value::Array(vec![edge(local(2), ACTIVE, local(1), OPENER_OUT)]),
        );
        assert!(compile(&mut m, &[200]).is_err());
        // No close, or an extra reset into the delay.
        for events in [
            vec![
                event(1, OPEN_IN, 4, c::OPEN),
                event(6, c::TRUE, 7, IN),
                event(7, OUT, 2, COMPLETE),
            ],
            vec![
                event(1, OPEN_IN, 4, c::OPEN),
                event(5, c::TRUE, 4, c::CLOSE),
                event(6, c::TRUE, 7, IN),
                event(5, c::TRUE, 7, 99),
                event(7, OUT, 2, COMPLETE),
            ],
        ] {
            let mut m = fixture();
            put_field(&mut m, ("o", 0), "EventConnections", Value::Array(events));
            assert!(compile(&mut m, &[200]).is_err());
        }
        // A client delivery of the opening event.
        let mut m = fixture();
        let Value::Struct(row) = event(2, c::TRUE, 3, OPEN_IN) else {
            panic!()
        };
        let mut row = row;
        row.0.iter_mut().find(|(k, _)| k == "TargetType").unwrap().1 =
            enumeration("EventConnectionTargetType_Client");
        put_field(
            &mut m,
            ("p", 0),
            "EventConnections",
            Value::Array(vec![Value::Struct(row)]),
        );
        assert!(compile(&mut m, &[200]).is_err());
    }
}
