// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::graph::tests::{Memory, edge, local, ptr};
const STABLE: u32 = 77;
const CHANNEL: u32 = 4_117_124_221;

/// carstorage01's shape: And(IsActive(101), Not(Completed(102))) -> SendMessage.
fn fixture() -> Memory {
    let mut m = Memory::default();
    m.put(
        "a",
        0,
        "LogicPrefabBlueprint",
        &[
            ("Objects", Value::Array((1..=10).map(local).collect())),
            ("PropertyConnections", Value::Array(properties(ACTIVE))),
            ("EventConnections", Value::Array(vec![])),
            (
                "LinkConnections",
                Value::Array(vec![
                    edge(local(1), STABLE, local(2), 0),
                    edge(local(7), STABLE, local(8), 0),
                    edge(local(3), CHANNEL, local(4), CHANNEL),
                    edge(local(5), CHANNEL, local(6), 0),
                ]),
            ),
        ],
    );
    m.put("a", 1, "RaceObjectiveEntityData", &[]);
    m.put(
        "a",
        2,
        "StableUniqueIdEntityData",
        &[("StableUniqueId64", Value::UInt64(101))],
    );
    m.put(
        "a",
        3,
        "UniqueMessageSenderEntityData",
        &[
            ("MessageAsset", ptr("m", 0)),
            ("HasMessageRestrictor", Value::Bool(false)),
            ("SendMessage", Value::Bool(false)),
        ],
    );
    m.put(
        "m",
        0,
        "MessageAsset",
        &[
            ("HashId", Value::UInt32(71)),
            ("Persisted", Value::Bool(true)),
        ],
    );
    m.put("c", 0, "ChannelAsset", &[]);
    m.put(
        "a",
        4,
        "LinkedSchematicChannelReferenceEntityData",
        &[("ChannelAsset", ptr("c", 0))],
    );
    m.put(
        "a",
        5,
        "LinkedSchematicChannelEntityData",
        &[("ChannelAsset", ptr("c", 0))],
    );
    m.put("a", 6, "MessageManagerEntityData", &[]);
    m.put("a", 7, "RaceObjectiveEntityData", &[]);
    m.put(
        "a",
        8,
        "StableUniqueIdEntityData",
        &[("StableUniqueId64", Value::UInt64(102))],
    );
    logic(&mut m, 9, "AndEntityData", Some(2));
    logic(&mut m, 10, "NotEntityData", None);
    m
}
/// The fixture's property wiring, with the first objective's output port.
fn properties(first: u32) -> Vec<Value> {
    vec![
        edge(local(1), first, local(9), AND_INPUTS[0]),
        edge(local(7), COMPLETED, local(10), IN),
        edge(local(10), OUT, local(9), AND_INPUTS[1]),
        edge(local(9), OUT, local(3), SEND),
    ]
}
fn logic(m: &mut Memory, index: usize, class: &str, inputs: Option<u32>) {
    let realm = ("Realm", en("Realm_Server"));
    match inputs {
        Some(n) => m.put(
            "a",
            index,
            class,
            &[realm, ("InputCount", Value::UInt32(n))],
        ),
        None => m.put("a", index, class, &[realm]),
    }
}
fn set_root(m: &mut Memory, key: &str, value: Value) {
    let root = m.0.get_mut(&("a".into(), 0)).unwrap();
    root.fields.0.iter_mut().find(|(k, _)| k == key).unwrap().1 = value;
}
fn compile(m: &mut Memory, selected: &str) -> Result<Chapters, Error> {
    let mut g = Graph::new(m);
    let nodes = g.read(Site::root("a"))?;
    read(
        &mut g,
        &nodes,
        &nodes,
        &BTreeMap::from([(("a".into(), 6), 4)]),
        STABLE,
        &Selection {
            gated: std::slice::from_ref(&selected),
            ..Selection::default()
        },
    )
}
fn en(name: &str) -> Value {
    Value::Enum {
        value: 0,
        name: Some(name.into()),
    }
}
fn and_not() -> Gate {
    Gate::And(
        Box::new(Gate::Active(101)),
        Box::new(Gate::Not(Box::new(Gate::Completed(102)))),
    )
}
fn id(value: u32) -> Value {
    Value::Struct(nfs_frostbite::ebx::Fields(vec![(
        "Id".into(),
        Value::Int32(value as i32),
    )]))
}

#[test]
fn an_and_not_objective_gate_compiles_with_its_message_and_manager() {
    let chapters = compile(&mut fixture(), "m").unwrap();
    assert_eq!(
        chapters.gated,
        [Gated {
            hash: 71,
            manager: 4,
            gate: and_not()
        }]
    );
    assert!(chapters.thresholds.is_empty() && chapters.counts.is_empty());
    assert!(compile(&mut fixture(), "missing").is_err());
    let mut ids = BTreeSet::new();
    and_not().objectives(&mut ids);
    assert_eq!(ids, BTreeSet::from([101, 102]));
}

#[test]
fn an_or_gate_compiles_and_every_shape_evaluates_on_committed_state() {
    let mut m = fixture();
    logic(&mut m, 9, "OrEntityData", Some(2));
    let gate = compile(&mut m, "m").unwrap().gated.remove(0).gate;
    assert_eq!(
        gate,
        Gate::Or(
            Box::new(Gate::Active(101)),
            Box::new(Gate::Not(Box::new(Gate::Completed(102))))
        )
    );
    // (active, completed) per objective.
    let state = |a: (bool, bool), b: (bool, bool)| {
        move |id: u64| match id {
            101 => Some(a),
            102 => Some(b),
            _ => None,
        }
    };
    let and = and_not();
    assert_eq!(and.eval(&state((true, false), (true, false))), Some(true));
    assert_eq!(and.eval(&state((true, false), (false, true))), Some(false));
    assert_eq!(and.eval(&state((false, false), (true, false))), Some(false));
    assert_eq!(
        gate.eval(&state((false, false), (false, true))),
        Some(false)
    );
    assert_eq!(gate.eval(&state((false, false), (true, false))), Some(true));
    assert_eq!(
        Gate::Active(9).eval(&state((true, true), (true, true))),
        None
    );
}

#[test]
fn nodes_ports_events_and_flags_the_server_cannot_evaluate_are_refused() {
    // A latch, comparison or gate in place of Not.
    for class in [
        "CompareBoolEntityData",
        "BoolEntityData",
        "PropertyGateEntityData",
    ] {
        let mut m = fixture();
        logic(&mut m, 10, class, None);
        assert!(compile(&mut m, "m").is_err(), "{class}");
    }
    // Three-input And.
    let mut m = fixture();
    logic(&mut m, 9, "AndEntityData", Some(3));
    assert!(compile(&mut m, "m").is_err());
    // A client-realm Not.
    let mut m = fixture();
    m.put("a", 10, "NotEntityData", &[("Realm", en("Realm_Client"))]);
    assert!(compile(&mut m, "m").is_err());
    // A restricted or already-sending sender.
    for field in ["HasMessageRestrictor", "SendMessage"] {
        let mut m = fixture();
        m.0.get_mut(&("a".into(), 3))
            .unwrap()
            .fields
            .0
            .iter_mut()
            .find(|(k, _)| k == field)
            .unwrap()
            .1 = Value::Bool(true);
        assert!(compile(&mut m, "m").is_err(), "{field}");
    }
    // An objective output that is neither IsActive nor Completed.
    let mut m = fixture();
    set_root(&mut m, "PropertyConnections", Value::Array(properties(999)));
    assert!(compile(&mut m, "m").is_err());
    // An event into the And node.
    let mut m = fixture();
    set_root(
        &mut m,
        "EventConnections",
        Value::Array(vec![Value::Struct(nfs_frostbite::ebx::Fields(vec![
            ("Source".into(), local(1)),
            ("SourceEvent".into(), id(ACTIVATED)),
            ("Target".into(), local(9)),
            ("TargetEvent".into(), id(IN)),
            ("TargetType".into(), en("EventConnectionTargetType_Server")),
        ]))]),
    );
    assert!(compile(&mut m, "m").is_err());
}

#[test]
fn threshold_and_count_outcomes_follow_the_authored_comparisons() {
    let t = Threshold {
        objective: 1,
        manager: 4,
        input: Property::TotalRep,
        threshold: 10_000,
        below: 5,
        at_or_above: 6,
    };
    assert_eq!(t.choose(9_999), 5);
    assert_eq!(t.choose(10_000), 6);
    assert_eq!(t.choose(-1), 5);
    assert_eq!(t.hashes(), [5, 6]);
    let c = CountGate {
        objective: 2,
        manager: 4,
        input: Property::SpeedlistsCompleted,
        compare: 0,
        hash: 7,
    };
    assert_eq!(c.outcome(0), CountOutcome::Send);
    assert_eq!(c.outcome(1), CountOutcome::Complete);
    assert_eq!(c.outcome(-1), CountOutcome::Nothing);
}

#[test]
fn a_restricted_gate_needs_its_objective_active_in_every_open_state() {
    let active = |id| Box::new(Gate::Active(id));
    let completed = |id| Box::new(Gate::Completed(id));
    // crew01 #92: And(style01 Drift Contest Completed, Obj01 IsActive).
    assert!(requires_active(&Gate::And(completed(9), active(5)), 5));
    assert!(requires_active(&Gate::Active(5), 5));
    assert!(!requires_active(&Gate::And(completed(9), active(6)), 5));
    assert!(!requires_active(&Gate::Or(completed(9), active(5)), 5));
    assert!(!requires_active(&Gate::Not(active(5)), 5));
    let group = Restricted {
        objective: 5,
        manager: 4,
        members: vec![
            Member {
                hash: 1,
                trigger: Trigger::Gate(Gate::Active(5)),
            },
            Member {
                hash: 2,
                trigger: Trigger::DelayedActive(Duration::from_secs(5)),
            },
        ],
    };
    assert_eq!(group.hashes().collect::<Vec<_>>(), [1, 2]);
}

#[test]
fn a_counter_fork_compares_the_count_with_its_target() {
    let fork = CounterFork {
        objective: 2,
        manager: 4,
        counter: ResultCounter {
            objective: 1,
            requirement: Requirement {
                tag: "gameplay/scoring/scoretags/positionscoretag".into(),
                any: vec![(Compare::Equal, 1)],
            },
            initial: 0,
            step: 1,
        },
        threshold: 1,
        below: 5,
        at_or_above: 6,
    };
    // No win yet: the bad-result invitation; one or more wins: the good one.
    assert_eq!(fork.choose(fork.counter.initial), 5);
    assert_eq!(fork.choose(fork.counter.initial + fork.counter.step), 6);
    assert_eq!(fork.choose(3), 6);
    assert_eq!(fork.hashes(), [5, 6]);
    assert!(fork.counter.requirement.accepts(1) && !fork.counter.requirement.accepts(2));
}
