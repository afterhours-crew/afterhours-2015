// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::super::values::name;
use super::*;
use crate::graph::tests::{Memory, edge, local};
use nfs_frostbite::ebx::{Fields, Value};

fn site(index: usize) -> Site {
    Site {
        key: ("a".into(), index),
        ..Site::root("a")
    }
}
fn interface(id: u32, text: &str) -> Value {
    Value::Struct(Fields(vec![
        ("Id".into(), Value::UInt32(id)),
        ("Value".into(), Value::String(text.into())),
    ]))
}
fn event(source: usize, output: &str, target: usize, input: &str) -> Value {
    Value::Struct(Fields(vec![
        ("Source".into(), local(source)),
        ("Target".into(), local(target)),
        (
            "SourceEvent".into(),
            Value::Struct(Fields(vec![("Id".into(), Value::UInt32(name(output)))])),
        ),
        (
            "TargetEvent".into(),
            Value::Struct(Fields(vec![("Id".into(), Value::UInt32(name(input)))])),
        ),
    ]))
}

fn fixture() -> Memory {
    let mut memory = Memory::default();
    memory.put(
        "a",
        0,
        "Blueprint",
        &[
            ("EventConnections", Value::Array(vec![])),
            (
                "PropertyConnections",
                Value::Array(vec![
                    edge(local(1), 1, local(3), name("In0")),
                    edge(local(1), 2, local(3), name("In1")),
                    edge(local(1), 3, local(2), 42),
                    edge(local(3), name("Out"), local(2), 42),
                ]),
            ),
        ],
    );
    memory.put(
        "a",
        1,
        "InterfaceDescriptorData",
        &[(
            "Fields",
            Value::Array(vec![
                interface(1, "Int32 2100"),
                interface(2, "Int32 3700"),
                interface(3, "Int32 400"),
                interface(4, ""),
            ]),
        )],
    );
    memory.put("a", 2, "LinkedSchematicChannelEntityData", &[]);
    memory.put(
        "a",
        3,
        "IntHubEntityData",
        &[
            ("InputCount", Value::UInt32(2)),
            ("InputSelect", Value::UInt32(0)),
        ],
    );
    memory
}

#[test]
fn startup_calculation_replaces_initial_reward_without_waiving_other_ambiguity() {
    let mut memory = fixture();
    assert_eq!(
        amount(&mut Graph::new(&mut memory), &site(2), 42).unwrap(),
        2100
    );
    // The general evaluator continues to reject this disagreeing fan-in.
    assert!(
        Evaluator::new(&mut Graph::new(&mut memory))
            .input(&site(2), 42)
            .is_err()
    );
    memory.put(
        "a",
        3,
        "IntHubEntityData",
        &[
            ("InputCount", Value::UInt32(2)),
            ("InputSelect", Value::UInt32(1)),
        ],
    );
    assert_eq!(
        amount(&mut Graph::new(&mut memory), &site(2), 42).unwrap(),
        3700
    );
    let Value::Array(edges) = &mut memory
        .0
        .get_mut(&("a".into(), 0))
        .unwrap()
        .fields
        .0
        .iter_mut()
        .find(|(k, _)| k == "PropertyConnections")
        .unwrap()
        .1
    else {
        panic!("connections")
    };
    edges.push(edge(local(3), name("Out"), local(2), 42));
    assert!(amount(&mut Graph::new(&mut memory), &site(2), 42).is_err());
}

#[test]
fn boolean_selection_distinguishes_no_default_from_initial_publication() {
    for (text, fallback, on_start, expected) in [
        ("", false, false, 2100),
        ("", true, false, 2100),
        ("", true, true, 3700),
        ("Boolean False", true, true, 2100),
        ("Boolean True", false, false, 3700),
        ("Boolean True", true, false, 3700),
    ] {
        let mut memory = fixture();
        memory.put(
            "a",
            1,
            "InterfaceDescriptorData",
            &[(
                "Fields",
                Value::Array(vec![
                    interface(1, "Int32 2100"),
                    interface(2, "Int32 3700"),
                    interface(3, "Int32 400"),
                    interface(4, text),
                ]),
            )],
        );
        memory.put(
            "a",
            0,
            "Blueprint",
            &[
                (
                    "PropertyConnections",
                    Value::Array(vec![
                        edge(local(1), 1, local(3), name("In0")),
                        edge(local(1), 2, local(3), name("In1")),
                        edge(local(1), 4, local(4), name("Bool")),
                    ]),
                ),
                (
                    "EventConnections",
                    Value::Array(vec![event(4, "OnTrue", 3, "SelectIn1")]),
                ),
            ],
        );
        memory.put(
            "a",
            4,
            "CompareBoolEntityData",
            &[
                ("Bool", Value::Bool(fallback)),
                ("TriggerOnStart", Value::Bool(on_start)),
                ("TriggerOnPropertyChange", Value::Bool(true)),
            ],
        );
        assert_eq!(
            Evaluator::new(&mut Graph::new(&mut memory))
                .output(&site(3), name("Out"))
                .unwrap(),
            Number::Integer(expected),
            "{text:?}, {fallback}, {on_start}"
        );
    }
}

#[test]
fn integer_range_selector_uses_closed_bounds_before_reward_evaluation() {
    for (difficulty, expected) in [(10, 2100), (11, 3700), (25, 3700), (26, 2100)] {
        let mut memory = fixture();
        memory.put(
            "a",
            0,
            "Blueprint",
            &[
                (
                    "PropertyConnections",
                    Value::Array(vec![
                        edge(local(1), 1, local(3), name("In0")),
                        edge(local(1), 2, local(3), name("In1")),
                        edge(local(5), name("Value"), local(4), name("Value")),
                    ]),
                ),
                (
                    "EventConnections",
                    Value::Array(vec![event(4, "InRange", 3, "SelectIn1")]),
                ),
            ],
        );
        memory.put(
            "a",
            4,
            "CompareIntRangeEntityData",
            &[
                ("Min", Value::Int32(11)),
                ("Max", Value::Int32(25)),
                ("TriggerOnStart", Value::Bool(true)),
            ],
        );
        memory.put(
            "a",
            5,
            "IntEntityData",
            &[("DefaultValue", Value::Int32(difficulty))],
        );
        assert_eq!(
            Evaluator::new(&mut Graph::new(&mut memory))
                .output(&site(3), name("Out"))
                .unwrap(),
            Number::Integer(expected),
        );
    }
}

fn math_instruction(code: &str, value: i32, result: u32, p1: u32, p2: u32) -> Value {
    Value::Struct(Fields(vec![
        (
            "Code".into(),
            Value::Enum {
                value,
                name: Some(format!("MathOpCode_{code}")),
            },
        ),
        ("Result".into(), Value::UInt32(result)),
        ("Param1".into(), Value::UInt32(p1)),
        ("Param2".into(), Value::UInt32(p2)),
    ]))
}

/// A constructed trial REP reward prefab in the layout the installed
/// `reprewardtimetrial` uses: a `RepLevel` integer selects one input of each
/// hub through three start-triggered closed ranges (0-10, 11-25, 26-50); the
/// passed hub reaches the channel through `int(float(x) * y)` with y the
/// `IsNarrative` factor (1.5 / 1.0), the failed hub reaches it directly; each
/// channel property also has an initial interface default.
fn rep_reward(rep_level: i32, narrative: bool) -> Memory {
    const PASSED: [u32; 3] = [11, 12, 13];
    const FAILED: [u32; 3] = [21, 22, 23];
    let mut memory = Memory::default();
    let mut properties = vec![
        edge(local(8), name("Value"), local(5), name("Value")),
        edge(local(8), name("Value"), local(6), name("Value")),
        edge(local(8), name("Value"), local(7), name("Value")),
        edge(local(9), name("Value"), local(10), name("Condition")),
        edge(local(3), name("Out"), local(11), name("x")),
        edge(local(10), name("Output"), local(11), name("y")),
        edge(local(11), name("Out"), local(2), REP_PORTS[0]),
        edge(local(4), name("Out"), local(2), FAILED_REP),
        edge(local(1), 31, local(2), REP_PORTS[0]),
        edge(local(1), 30, local(2), FAILED_REP),
    ];
    for k in 0..3 {
        let input = name(&format!("In{k}"));
        properties.push(edge(local(1), PASSED[k], local(3), input));
        properties.push(edge(local(1), FAILED[k], local(4), input));
    }
    let mut events = Vec::new();
    for (k, selector) in [5, 6, 7].into_iter().enumerate() {
        let select = format!("SelectIn{k}");
        events.push(event(selector, "InRange", 3, &select));
        events.push(event(selector, "InRange", 4, &select));
    }
    memory.put(
        "a",
        0,
        "Blueprint",
        &[
            ("PropertyConnections", Value::Array(properties)),
            ("EventConnections", Value::Array(events)),
        ],
    );
    memory.put(
        "a",
        1,
        "InterfaceDescriptorData",
        &[(
            "Fields",
            Value::Array(vec![
                interface(11, "Int32 9000"),
                interface(12, "Int32 12000"),
                interface(13, "Int32 19500"),
                interface(21, "Int32 1500"),
                interface(22, "Int32 2500"),
                interface(23, "Int32 3500"),
                interface(30, "Int32 100"),
                interface(31, "Int32 10000"),
            ]),
        )],
    );
    memory.put("a", 2, "LinkedSchematicChannelEntityData", &[]);
    for hub in [3, 4] {
        memory.put(
            "a",
            hub,
            "IntHubEntityData",
            &[
                ("InputCount", Value::UInt32(3)),
                ("InputSelect", Value::UInt32(0)),
            ],
        );
    }
    for (index, (min, max)) in [(5, (0, 10)), (6, (11, 25)), (7, (26, 50))] {
        memory.put(
            "a",
            index,
            "CompareIntRangeEntityData",
            &[
                ("Value", Value::Int32(0)),
                ("Min", Value::Int32(min)),
                ("Max", Value::Int32(max)),
                ("TriggerOnPropertyChange", Value::Bool(false)),
                ("TriggerOnStart", Value::Bool(true)),
            ],
        );
    }
    memory.put(
        "a",
        8,
        "IntEntityData",
        &[("DefaultValue", Value::Int32(rep_level))],
    );
    memory.put(
        "a",
        9,
        "BoolEntityData",
        &[("DefaultValue", Value::Bool(narrative))],
    );
    memory.put(
        "a",
        10,
        "ConditionalFloatEntityData",
        &[
            ("ValueIfTrue", Value::Float32(1.5)),
            ("ValueIfFalse", Value::Float32(1.0)),
            ("Condition", Value::Bool(false)),
        ],
    );
    let parameters = |register: u32| {
        Value::Struct(Fields(vec![(
            "Parameters".into(),
            Value::Array(vec![Value::UInt32(register)]),
        )]))
    };
    memory.put(
        "a",
        11,
        "MathEntityData",
        &[
            ("EvaluateOnEvent", Value::Bool(false)),
            (
                "Assembly",
                Value::Struct(Fields(vec![
                    (
                        "FunctionCalls".into(),
                        Value::Array(vec![parameters(0), parameters(0)]),
                    ),
                    (
                        "Instructions".into(),
                        Value::Array(vec![
                            math_instruction("InputI", 4, 0, name("x"), 0),
                            math_instruction("Func", 66, 0, 1_358_875_324, 0),
                            math_instruction("InputF", 5, 1, name("y"), 0),
                            math_instruction("MulF", 36, 0, 0, 1),
                            math_instruction("Func", 66, 0, 2_087_826_864, 1),
                            math_instruction("Return", 67, 0, 2, 0),
                        ]),
                    ),
                ])),
            ),
        ],
    );
    memory
}

/// E1288 O5: a trial's failed REP is the reward prefab's "other" output,
/// chosen by the RepLevel tier at the closed bounds and never scaled by
/// `IsNarrative`, while the passed REP is. The startup hub replaces the
/// initial default of 100 on both properties.
#[test]
fn trial_failed_rep_follows_the_rep_level_tier_without_the_narrative_factor() {
    assert_eq!(FAILED_REP, 261_720_921);
    for (rep_level, failed, passed) in [
        (0, 1500, 9000),
        (10, 1500, 9000),
        (11, 2500, 12000),
        (25, 2500, 12000),
        (26, 3500, 19500),
        (50, 3500, 19500),
    ] {
        for narrative in [false, true] {
            let mut memory = rep_reward(rep_level, narrative);
            let mut graph = Graph::new(&mut memory);
            assert_eq!(
                amount(&mut graph, &site(2), FAILED_REP).unwrap(),
                failed,
                "RepLevel {rep_level}, narrative {narrative}"
            );
            let scaled = if narrative { passed * 3 / 2 } else { passed };
            assert_eq!(
                amount(&mut graph, &site(2), REP_PORTS[0]).unwrap(),
                scaled,
                "RepLevel {rep_level}, narrative {narrative}"
            );
        }
    }
}

#[test]
fn negative_or_missing_calculator_and_conflicting_start_selectors_are_rejected() {
    let mut memory = fixture();
    memory.put(
        "a",
        3,
        "IntHubEntityData",
        &[
            ("InputCount", Value::UInt32(2)),
            ("InputSelect", Value::UInt32(2)),
        ],
    );
    assert!(amount(&mut Graph::new(&mut memory), &site(2), 42).is_err());
    memory.put(
        "a",
        3,
        "IntHubEntityData",
        &[
            ("InputCount", Value::UInt32(2)),
            ("InputSelect", Value::UInt32(0)),
        ],
    );
    memory.put(
        "a",
        1,
        "InterfaceDescriptorData",
        &[(
            "Fields",
            Value::Array(vec![
                interface(1, "Int32 -1"),
                interface(2, "Int32 3700"),
                interface(3, "Int32 400"),
            ]),
        )],
    );
    assert!(amount(&mut Graph::new(&mut memory), &site(2), 42).is_err());
    memory.put(
        "a",
        0,
        "Blueprint",
        &[(
            "PropertyConnections",
            Value::Array(vec![edge(local(1), 3, local(2), 42)]),
        )],
    );
    assert!(amount(&mut Graph::new(&mut memory), &site(2), 42).is_err());
    memory.put(
        "a",
        0,
        "Blueprint",
        &[
            (
                "PropertyConnections",
                Value::Array(vec![
                    edge(local(1), 1, local(3), name("In0")),
                    edge(local(1), 2, local(3), name("In1")),
                ]),
            ),
            (
                "EventConnections",
                Value::Array(vec![
                    event(4, "OnTrue", 3, "SelectIn0"),
                    event(4, "OnTrue", 3, "SelectIn1"),
                ]),
            ),
        ],
    );
    memory.put(
        "a",
        4,
        "CompareBoolEntityData",
        &[
            ("Bool", Value::Bool(true)),
            ("TriggerOnStart", Value::Bool(true)),
            ("TriggerOnPropertyChange", Value::Bool(false)),
        ],
    );
    assert!(
        Evaluator::new(&mut Graph::new(&mut memory))
            .output(&site(3), name("Out"))
            .is_err()
    );
}
