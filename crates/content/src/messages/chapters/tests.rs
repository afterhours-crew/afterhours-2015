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
        edge: Edge::Activated,
        manager: 4,
        counter: ResultCounter {
            objective: 1,
            counted: Counted::Completing,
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

// Memory fixtures for the restrictor and counter-fork compilers (fmv-r1
// defect 2): crew01's #52 and #9 shapes, built node by node, so a compiler
// that picks the wrong member trigger, swaps below and at-or-above, reads
// the wrong Int or accepts a shape it should refuse fails here without the
// installed game.

fn ev(source: usize, sp: u32, target: usize, tp: u32) -> Value {
    Value::Struct(nfs_frostbite::ebx::Fields(vec![
        ("Source".into(), local(source)),
        ("SourceEvent".into(), id(sp)),
        ("Target".into(), local(target)),
        ("TargetEvent".into(), id(tp)),
        ("TargetType".into(), en("EventConnectionTargetType_Server")),
    ]))
}
/// A server-realm node in asset `a`.
fn node(m: &mut Memory, index: usize, class: &str, fields: &[(&str, Value)]) {
    let mut fields = fields.to_vec();
    fields.push(("Realm", en("Realm_Server")));
    m.put("a", index, class, &fields);
}
fn table<'a>(m: &'a mut Memory, name: &str) -> &'a mut Vec<Value> {
    let root = m.0.get_mut(&("a".into(), 0)).unwrap();
    match &mut root.fields.0.iter_mut().find(|(k, _)| k == name).unwrap().1 {
        Value::Array(rows) => rows,
        _ => panic!("{name}"),
    }
}
fn set(m: &mut Memory, index: usize, field: &str, value: Value) {
    let fields = &mut m.0.get_mut(&("a".into(), index)).unwrap().fields.0;
    match fields.iter_mut().find(|(k, _)| k == field) {
        Some(slot) => slot.1 = value,
        None => fields.push((field.into(), value)),
    }
}
/// Two restricted senders (objects 3 and 4, single-letter message assets
/// `first`/`second`: `ptr` names an asset by its first letter) on objective
/// 1 (stable 101), their shared participant (5), channel (6) and manager (7,
/// serializer 4), and restrictor 8. Returns their links.
fn restrictor_group(m: &mut Memory, first: (&str, u32), second: (&str, u32)) -> Vec<Value> {
    node(m, 1, "RaceObjectiveEntityData", &[]);
    m.put(
        "a",
        2,
        "StableUniqueIdEntityData",
        &[("StableUniqueId64", Value::UInt64(101))],
    );
    for (index, (name, hash)) in [(3, first), (4, second)] {
        node(
            m,
            index,
            "UniqueMessageSenderEntityData",
            &[
                ("MessageAsset", ptr(name, 0)),
                ("HasMessageRestrictor", Value::Bool(true)),
                ("SendMessage", Value::Bool(false)),
            ],
        );
        m.put(
            name,
            0,
            "MessageAsset",
            &[
                ("HashId", Value::UInt32(hash)),
                ("Persisted", Value::Bool(true)),
            ],
        );
    }
    m.put("c", 0, "ChannelAsset", &[]);
    node(
        m,
        5,
        "LinkedSchematicChannelReferenceEntityData",
        &[("ChannelAsset", ptr("c", 0))],
    );
    node(
        m,
        6,
        "LinkedSchematicChannelEntityData",
        &[("ChannelAsset", ptr("c", 0))],
    );
    node(m, 7, "MessageManagerEntityData", &[]);
    node(m, 8, "MessageRestrictorEntityData", &[]);
    let mut links = vec![
        edge(local(1), STABLE, local(2), 0),
        edge(local(6), CHANNEL, local(7), 0),
    ];
    for sender in [3, 4] {
        links.extend([
            edge(local(sender), ATTACHMENT, local(1), 0),
            edge(local(sender), CONTEXT, local(5), CONTEXT),
            edge(local(sender), CHANNEL, local(5), CHANNEL),
            edge(local(8), GROUP, local(sender), 0),
        ]);
    }
    links
}
fn root(
    m: &mut Memory,
    count: usize,
    properties: Vec<Value>,
    events: Vec<Value>,
    links: Vec<Value>,
) {
    m.put(
        "a",
        0,
        "LogicPrefabBlueprint",
        &[
            ("Objects", Value::Array((1..=count).map(local).collect())),
            ("PropertyConnections", Value::Array(properties)),
            ("EventConnections", Value::Array(events)),
            ("LinkConnections", Value::Array(links)),
        ],
    );
}

/// crew01 #52: highrep (3) sends on And(Completed(style01 Drift Contest),
/// IsActive(Obj01)); invite01_01 (4) through `delayedobjectiveisactive`
/// (PropertyGate 12 <- Delay 13 (5 s) <- CompareBool 14 on IsActive).
fn restricted_fixture() -> Memory {
    let mut m = Memory::default();
    let mut links = restrictor_group(&mut m, ("g", 91), ("d", 92));
    logic(&mut m, 9, "AndEntityData", Some(2));
    node(&mut m, 10, "RaceObjectiveEntityData", &[]);
    m.put(
        "a",
        11,
        "StableUniqueIdEntityData",
        &[("StableUniqueId64", Value::UInt64(202))],
    );
    node(
        &mut m,
        12,
        "PropertyGateEntityData",
        &[
            ("Default", Value::Bool(false)),
            ("WritePropertyOnOpenGate", Value::Bool(true)),
        ],
    );
    node(
        &mut m,
        13,
        "DelayEntityData",
        &[
            ("Delay", Value::Float32(5.)),
            ("TimeDeltaType", en("TimeDeltaType_World")),
            ("AutoStart", Value::Bool(false)),
            ("RunOnce", Value::Bool(false)),
            ("RemoveDuplicateEvents", Value::Bool(true)),
        ],
    );
    node(
        &mut m,
        14,
        "CompareBoolEntityData",
        &[
            ("Bool", Value::Bool(false)),
            ("TriggerOnPropertyChange", Value::Bool(true)),
            ("TriggerOnStart", Value::Bool(false)),
            ("AlwaysSend", Value::Bool(false)),
        ],
    );
    links.push(edge(local(10), STABLE, local(11), 0));
    root(
        &mut m,
        14,
        vec![
            edge(local(10), COMPLETED, local(9), AND_INPUTS[0]),
            edge(local(1), ACTIVE, local(9), AND_INPUTS[1]),
            edge(local(9), OUT, local(3), SEND),
            edge(local(12), BOOL_OUT, local(4), SEND),
            edge(local(1), ACTIVE, local(12), BOOL_IN),
            edge(local(1), ACTIVE, local(14), BOOL),
        ],
        vec![ev(14, TRUE, 13, IN), ev(13, OUT, 12, OPEN)],
        links,
    );
    m
}
/// A refusal by the compiler, not a fixture object the test forgot.
fn shape_error<T>(result: Result<T, Error>) -> bool {
    matches!(&result, Err(e) if !e.to_string().contains("test object missing"))
}
fn compile_restricted(m: &mut Memory, selected: [&str; 2]) -> Result<Restricted, Error> {
    let mut g = Graph::new(m);
    let nodes = g.read(Site::root("a"))?;
    let mut chapters = read(
        &mut g,
        &nodes,
        &nodes,
        &BTreeMap::from([(("a".into(), 7), 4)]),
        STABLE,
        &Selection {
            restricted: &[selected],
            ..Selection::default()
        },
    )?;
    Ok(chapters.restricted.remove(0))
}
fn highrep() -> Member {
    Member {
        hash: 91,
        trigger: Trigger::Gate(Gate::And(
            Box::new(Gate::Completed(202)),
            Box::new(Gate::Active(101)),
        )),
    }
}
fn delayed(seconds: f32) -> Member {
    Member {
        hash: 92,
        trigger: Trigger::DelayedActive(Duration::from_secs_f32(seconds)),
    }
}

#[test]
fn a_restrictor_pair_compiles_its_gate_and_delayed_members_in_selection_order() {
    assert_eq!(
        compile_restricted(&mut restricted_fixture(), ["g", "d"]).unwrap(),
        Restricted {
            objective: 101,
            manager: 4,
            members: vec![highrep(), delayed(5.)],
        }
    );
    // Selection order is member order; the delay is read, not assumed.
    let mut m = restricted_fixture();
    set(&mut m, 13, "Delay", Value::Float32(7.5));
    assert_eq!(
        compile_restricted(&mut m, ["d", "g"]).unwrap().members,
        [delayed(7.5), highrep()]
    );
}

#[test]
fn a_restrictor_pair_refuses_every_missing_connection_and_foreign_shape() {
    for name in ["PropertyConnections", "EventConnections", "LinkConnections"] {
        let count = table(&mut restricted_fixture(), name).len();
        for i in 0..count {
            let mut m = restricted_fixture();
            table(&mut m, name).remove(i);
            assert!(
                shape_error(compile_restricted(&mut m, ["g", "d"])),
                "{name} row {i} removed"
            );
        }
    }
    let refused = |edit: &dyn Fn(&mut Memory)| {
        let mut m = restricted_fixture();
        edit(&mut m);
        shape_error(compile_restricted(&mut m, ["g", "d"]))
    };
    // A gate member that can be open without the group's objective active.
    assert!(refused(&|m| {
        table(m, "PropertyConnections")[1] = edge(local(10), ACTIVE, local(9), AND_INPUTS[1]);
    }));
    assert!(refused(&|m| logic(m, 9, "OrEntityData", Some(2))));
    // The delayed member's CompareBool on start, or always sending.
    assert!(refused(&|m| set(
        m,
        14,
        "TriggerOnStart",
        Value::Bool(true)
    )));
    assert!(refused(&|m| set(m, 14, "AlwaysSend", Value::Bool(true))));
    // Its delay over another objective, on another clock, or unbounded.
    assert!(refused(&|m| {
        table(m, "PropertyConnections")[5] = edge(local(10), ACTIVE, local(14), BOOL);
    }));
    assert!(refused(&|m| {
        set(m, 13, "TimeDeltaType", en("TimeDeltaType_Real"));
    }));
    assert!(refused(&|m| set(m, 13, "Delay", Value::Float32(61.))));
    assert!(refused(&|m| set(m, 13, "Delay", Value::Float32(0.))));
    // A gate that closes again, or a member without the restrictor.
    assert!(refused(&|m| set(m, 12, "Default", Value::Bool(true))));
    assert!(refused(&|m| {
        set(m, 3, "HasMessageRestrictor", Value::Bool(false));
    }));
    // A third member in the restrictor.
    assert!(refused(&|m| {
        node(
            m,
            15,
            "UniqueMessageSenderEntityData",
            &[
                ("MessageAsset", ptr("g", 0)),
                ("HasMessageRestrictor", Value::Bool(true)),
                ("SendMessage", Value::Bool(false)),
            ],
        );
        table(m, "Objects").push(local(15));
        table(m, "LinkConnections").push(edge(local(8), GROUP, local(15), 0));
    }));
    // A selection that is not one restrictor's two senders.
    assert!(compile_restricted(&mut restricted_fixture(), ["g", "g"]).is_err());
    assert!(compile_restricted(&mut restricted_fixture(), ["g", "missing"]).is_err());
}

/// crew01 #9 (`messagefork_aboveorbelow`, flattened): badresult (3) and
/// goodresult (4) latched by CompareInt 12's Less / AtLeast on Obj02's
/// activation edge (CompareBool 13); Current = Int 14, incremented by
/// ScoreResultFilter 15 (position == 1) of reporter 16, which completes Obj01
/// (17, stable 202); Target = Int 19 (1).
fn counter_fixture() -> Memory {
    let mut m = Memory::default();
    let mut links = restrictor_group(&mut m, ("l", 81), ("h", 82));
    for latch in [10, 11] {
        node(
            &mut m,
            latch,
            "BoolEntityData",
            &[("DefaultValue", Value::Bool(false))],
        );
    }
    node(
        &mut m,
        12,
        "CompareIntEntityData",
        &[
            ("TriggerOnPropertyChange", Value::Bool(false)),
            ("TriggerOnStart", Value::Bool(false)),
        ],
    );
    node(
        &mut m,
        13,
        "CompareBoolEntityData",
        &[
            ("Bool", Value::Bool(false)),
            ("TriggerOnPropertyChange", Value::Bool(true)),
            ("TriggerOnStart", Value::Bool(false)),
            ("AlwaysSend", Value::Bool(false)),
        ],
    );
    node(
        &mut m,
        14,
        "IntEntityData",
        &[
            ("DefaultValue", Value::Int32(0)),
            ("IncDecValue", Value::Int32(1)),
        ],
    );
    node(
        &mut m,
        15,
        "ScoreResultFilterEntityData",
        &[
            ("CompareOperation", en("CompareOp_Equal")),
            ("Score", Value::Int32(1)),
            ("ScoreId", ptr("p", 0)),
        ],
    );
    m.put("p", 0, "ScoreTag", &[]);
    node(&mut m, 16, "ParticipantResultReporterEntityData", &[]);
    node(&mut m, 17, "RaceObjectiveEntityData", &[]);
    m.put(
        "a",
        18,
        "StableUniqueIdEntityData",
        &[("StableUniqueId64", Value::UInt64(202))],
    );
    node(
        &mut m,
        19,
        "IntEntityData",
        &[("DefaultValue", Value::Int32(1))],
    );
    links.extend([
        edge(local(17), STABLE, local(18), 0),
        edge(local(16), RESULT, local(15), 0),
    ]);
    root(
        &mut m,
        19,
        vec![
            edge(local(10), VALUE, local(3), SEND),
            edge(local(11), VALUE, local(4), SEND),
            edge(local(14), VALUE, local(12), A),
            edge(local(19), VALUE, local(12), B),
            edge(local(1), ACTIVE, local(13), BOOL),
        ],
        vec![
            ev(12, LESS, 10, SET_TRUE),
            ev(12, AT_LEAST, 11, SET_TRUE),
            ev(13, TRUE, 12, IN),
            ev(15, PASSED, 14, INCREMENT),
            ev(16, REPORTED, 17, COMPLETE),
        ],
        links,
    );
    // Object 9 (the restrictor fixture's And) is not part of this shape.
    table(&mut m, "Objects").retain(|o| *o != local(9));
    m
}
fn compile_counter(m: &mut Memory, selected: [&str; 2]) -> Result<CounterFork, Error> {
    let mut g = Graph::new(m);
    let nodes = g.read(Site::root("a"))?;
    let mut chapters = read(
        &mut g,
        &nodes,
        &nodes,
        &BTreeMap::from([(("a".into(), 7), 4)]),
        STABLE,
        &Selection {
            counters: &[selected],
            ..Selection::default()
        },
    )?;
    Ok(chapters.counters.remove(0))
}
fn crew01_fork() -> CounterFork {
    CounterFork {
        objective: 101,
        edge: Edge::Activated,
        manager: 4,
        counter: ResultCounter {
            objective: 202,
            counted: Counted::Completing,
            requirement: Requirement {
                tag: "p".into(),
                any: vec![(Compare::Equal, 1)],
            },
            initial: 0,
            step: 1,
        },
        threshold: 1,
        below: 81,
        at_or_above: 82,
    }
}

#[test]
fn a_counter_fork_compiles_its_counter_filter_target_and_tiers() {
    assert_eq!(
        compile_counter(&mut counter_fixture(), ["l", "h"]).unwrap(),
        crew01_fork()
    );
    // Every value is read from its own node.
    let mut m = counter_fixture();
    set(&mut m, 14, "DefaultValue", Value::Int32(3));
    set(&mut m, 14, "IncDecValue", Value::Int32(2));
    set(&mut m, 15, "CompareOperation", en("CompareOp_LessOrEqual"));
    set(&mut m, 15, "Score", Value::UInt32(3));
    set(&mut m, 19, "DefaultValue", Value::Int32(5));
    let mut expected = crew01_fork();
    expected.counter.initial = 3;
    expected.counter.step = 2;
    expected.counter.requirement.any = vec![(Compare::LessOrEqual, 3)];
    expected.threshold = 5;
    assert_eq!(compile_counter(&mut m, ["l", "h"]).unwrap(), expected);
}

#[test]
fn a_counter_fork_refuses_swapped_tiers_missing_connections_and_foreign_shapes() {
    // The first selected sender must be the Less tier.
    assert!(compile_counter(&mut counter_fixture(), ["h", "l"]).is_err());
    let mut m = counter_fixture();
    let events = table(&mut m, "EventConnections");
    events[0] = ev(12, AT_LEAST, 10, SET_TRUE);
    events[1] = ev(12, LESS, 11, SET_TRUE);
    assert!(shape_error(compile_counter(&mut m, ["l", "h"])));
    for name in ["PropertyConnections", "EventConnections", "LinkConnections"] {
        let count = table(&mut counter_fixture(), name).len();
        for i in 0..count {
            let mut m = counter_fixture();
            table(&mut m, name).remove(i);
            assert!(
                shape_error(compile_counter(&mut m, ["l", "h"])),
                "{name} row {i} removed"
            );
        }
    }
    let refused = |edit: &dyn Fn(&mut Memory)| {
        let mut m = counter_fixture();
        edit(&mut m);
        shape_error(compile_counter(&mut m, ["l", "h"]))
    };
    // A fork comparing on change or on start.
    assert!(refused(&|m| {
        set(m, 12, "TriggerOnPropertyChange", Value::Bool(true));
    }));
    assert!(refused(&|m| set(
        m,
        12,
        "TriggerOnStart",
        Value::Bool(true)
    )));
    // A counter that is not a plain server Int.
    assert!(refused(&|m| set(m, 14, "IncDecValue", Value::Float32(1.))));
    assert!(refused(&|m| {
        table(m, "PropertyConnections").push(edge(local(19), VALUE, local(14), VALUE));
    }));
    assert!(refused(&|m| {
        table(m, "EventConnections").push(ev(13, TRUE, 14, INCREMENT));
    }));
    // A filter that is not a ScoreResultFilter, or an unknown operation.
    assert!(refused(&|m| {
        node(m, 15, "ScoreFilterEntityData", &[("ScoreId", ptr("p", 0))]);
    }));
    assert!(refused(&|m| {
        set(m, 15, "CompareOperation", en("CompareOp_Between"));
    }));
    // A result link from something other than a result reporter.
    assert!(refused(&|m| {
        node(m, 16, "ParticipantContextReporterEntityData", &[]);
    }));
    // The reporter completes no objective alone: a second completer of
    // Obj01, or a second objective it completes.
    assert!(refused(&|m| {
        table(m, "EventConnections").push(ev(13, TRUE, 17, COMPLETE));
    }));
    assert!(refused(&|m| {
        table(m, "EventConnections").push(ev(16, REPORTED, 1, COMPLETE));
    }));
    // A target that is not a constant.
    assert!(refused(&|m| {
        table(m, "PropertyConnections")[3] = edge(local(14), VALUE, local(12), B);
    }));
    assert!(refused(&|m| {
        table(m, "PropertyConnections").push(edge(local(11), VALUE, local(19), VALUE));
    }));
}

/// `constant()` through a prefab interface: crew01's fork Target is the
/// chapter interface field -141474860, unbound in `progression`, default
/// `Int32 1`. Here CompareInt 3 sits in prefab `f`, its B fed by the
/// interface field FIELD of instance 1.
fn interface_fixture(default: &str) -> Memory {
    const FIELD: u32 = 4_153_492_436;
    let mut m = Memory::default();
    m.put(
        "a",
        0,
        "LogicPrefabBlueprint",
        &[
            ("Objects", Value::Array(vec![local(1), local(2)])),
            ("PropertyConnections", Value::Array(vec![])),
            ("EventConnections", Value::Array(vec![])),
            ("LinkConnections", Value::Array(vec![])),
        ],
    );
    m.put(
        "a",
        1,
        "LogicPrefabReferenceObjectData",
        &[("Blueprint", ptr("f", 0))],
    );
    node(
        &mut m,
        2,
        "IntEntityData",
        &[("DefaultValue", Value::Int32(7))],
    );
    m.put(
        "f",
        0,
        "LogicPrefabBlueprint",
        &[
            ("Objects", Value::Array(vec![local(3)])),
            ("Interface", local(4)),
            (
                "PropertyConnections",
                Value::Array(vec![edge(local(4), FIELD, local(3), B)]),
            ),
            ("EventConnections", Value::Array(vec![])),
            ("LinkConnections", Value::Array(vec![])),
        ],
    );
    m.put(
        "f",
        3,
        "CompareIntEntityData",
        &[("Realm", en("Realm_Server"))],
    );
    m.put(
        "f",
        4,
        "InterfaceDescriptorData",
        &[(
            "Fields",
            Value::Array(vec![Value::Struct(nfs_frostbite::ebx::Fields(vec![
                ("Value".into(), Value::String(default.into())),
                (
                    "ValueRef".into(),
                    Value::Pointer(nfs_frostbite::ebx::Pointer::Null),
                ),
                ("Id".into(), Value::Int32(FIELD as i32)),
                ("AccessType".into(), en("FieldAccessType_Target")),
            ]))]),
        )],
    );
    m
}
fn interface_constant(m: &mut Memory) -> Result<i32, Error> {
    let mut g = Graph::new(m);
    let nodes = g.read(Site::root("a"))?;
    let compare = nodes
        .iter()
        .find(|n| n.object.class == "CompareIntEntityData")
        .unwrap()
        .site
        .clone();
    constant(&mut g, &compare, B)
}

#[test]
fn a_constant_is_an_input_free_int_or_an_unbound_interface_default() {
    const FIELD: u32 = 4_153_492_436;
    // Unbound all the way up: the interface's Int32 default.
    assert_eq!(
        interface_constant(&mut interface_fixture("Int32 1")).unwrap(),
        1
    );
    assert_eq!(
        interface_constant(&mut interface_fixture("Int32 -3")).unwrap(),
        -3
    );
    // Bound at the instance: the outer Int instead of the default.
    let mut m = interface_fixture("Int32 1");
    table(&mut m, "PropertyConnections").push(edge(local(2), VALUE, local(1), FIELD));
    assert_eq!(interface_constant(&mut m).unwrap(), 7);
    // An outer Int that is itself fed is no constant.
    let mut fed = interface_fixture("Int32 1");
    table(&mut fed, "PropertyConnections").extend([
        edge(local(2), VALUE, local(1), FIELD),
        edge(local(1), FIELD, local(2), VALUE),
    ]);
    assert!(interface_constant(&mut fed).is_err());
    // Two sources at the instance.
    let mut two = interface_fixture("Int32 1");
    node(
        &mut two,
        5,
        "IntEntityData",
        &[("DefaultValue", Value::Int32(2))],
    );
    table(&mut two, "Objects").push(local(5));
    table(&mut two, "PropertyConnections").extend([
        edge(local(2), VALUE, local(1), FIELD),
        edge(local(5), VALUE, local(1), FIELD),
    ]);
    assert!(interface_constant(&mut two).is_err());
    // A default of another type, none, or a field the prefab writes.
    for default in ["Float32 1", "Boolean True", ""] {
        assert!(
            interface_constant(&mut interface_fixture(default)).is_err(),
            "{default:?}"
        );
    }
    let mut source = interface_fixture("Int32 1");
    let interface = source.0.get_mut(&("f".into(), 4)).unwrap();
    let Value::Array(fields) = &mut interface.fields.0[0].1 else {
        panic!()
    };
    let Value::Struct(field) = &mut fields[0] else {
        panic!()
    };
    field.0[3].1 = en("FieldAccessType_Source");
    assert!(interface_constant(&mut source).is_err());
    // The node's own input unbound.
    let mut unbound = interface_fixture("Int32 1");
    let prefab = unbound.0.get_mut(&("f".into(), 0)).unwrap();
    prefab.fields.0[2].1 = Value::Array(vec![]);
    assert!(interface_constant(&mut unbound).is_err());
}

/// A fork on an objective's `Completed` edge (members without an objective
/// attachment) counts only the legs of the two-result instance that
/// completes that objective: the crew01 shape moved to the completion edge,
/// whose counter is incremented by a reporter completing another objective,
/// is refused; so is a detached pair whose CompareBool reads `IsActive`.
#[test]
fn a_completion_edge_fork_refuses_a_counter_of_another_objectives_result() {
    let detached = |port: u32| {
        let mut m = counter_fixture();
        for sender in [3, 4] {
            let attachment = edge(local(sender), ATTACHMENT, local(1), 0);
            table(&mut m, "LinkConnections").retain(|l| *l != attachment);
        }
        let properties = table(&mut m, "PropertyConnections");
        let at = properties
            .iter()
            .position(|e| *e == edge(local(1), ACTIVE, local(13), BOOL))
            .unwrap();
        properties[at] = edge(local(1), port, local(13), BOOL);
        m
    };
    assert!(shape_error(compile_counter(
        &mut detached(COMPLETED),
        ["l", "h"]
    )));
    assert!(shape_error(compile_counter(
        &mut detached(ACTIVE),
        ["l", "h"]
    )));
    // The attached crew01 shape itself still compiles.
    assert_eq!(
        compile_counter(&mut counter_fixture(), ["l", "h"]).unwrap(),
        crew01_fork()
    );
}
