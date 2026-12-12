// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::graph::tests::{Memory, edge, local};
use nfs_frostbite::ebx::Fields;
const STABLE: u32 = 77;
const ACTIVE: u32 = 1_010_522_579;

fn event(source: usize, output: u32, target: usize, input: u32, delivery: &str) -> Value {
    let value = |id| Value::Struct(Fields(vec![("Id".into(), Value::UInt32(id))]));
    Value::Struct(Fields(vec![
        ("Source".into(), local(source)),
        ("SourceEvent".into(), value(output)),
        ("Target".into(), local(target)),
        ("TargetEvent".into(), value(input)),
        (
            "TargetType".into(),
            Value::Enum {
                value: 0,
                name: Some(delivery.into()),
            },
        ),
    ]))
}
fn fixture() -> Memory {
    let mut m = Memory::default();
    m.put(
        "a",
        0,
        "LogicPrefabBlueprint",
        &[
            ("Objects", Value::Array((1..=8).map(local).collect())),
            (
                "LinkConnections",
                Value::Array(vec![
                    edge(local(1), STABLE, local(2), 0),
                    edge(local(3), DETAILS, local(4), 0),
                    edge(local(3), MANAGER, local(6), 0),
                    edge(local(3), PARTICIPANT, local(7), 0),
                ]),
            ),
            (
                "PropertyConnections",
                Value::Array(vec![edge(local(1), ACTIVE, local(3), ENABLED)]),
            ),
            (
                "EventConnections",
                Value::Array(vec![event(
                    3,
                    REPORTED,
                    1,
                    COMPLETE,
                    "EventConnectionTargetType_Server",
                )]),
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
        "ParticipantResultReporterEntityData",
        &[
            ("Id", Value::Pointer(Pointer::Null)),
            ("Categories", Value::Array(vec![])),
            ("Enabled", Value::Bool(true)),
            ("MatchAnyCategory", Value::Bool(false)),
        ],
    );
    m.put(
        "a",
        4,
        "DetailsRefererEntityData",
        &[
            ("Id", Value::Pointer(Pointer::Null)),
            ("Categories", Value::Array(vec![local(5)])),
        ],
    );
    m.put(
        "a",
        5,
        "GameModeCategory",
        &[("CategoryHash", Value::UInt32(91))],
    );
    m.put("a", 6, "ResultManagerEntityData", &[]);
    m.put("a", 7, "ParticipantLogicParticipantProviderEntityData", &[]);
    m.put("a", 8, "ScoreResultFilterEntityData", &[]);
    m
}
fn field(m: &mut Memory, node: usize, name: &str, value: Value) {
    let object = m.0.get_mut(&("a".into(), node)).unwrap();
    object
        .fields
        .0
        .iter_mut()
        .find(|(k, _)| k == name)
        .unwrap()
        .1 = value;
}
fn program(m: &mut Memory, selected: BTreeSet<u64>) -> Result<Vec<Completion>, Error> {
    let mut graph = Graph::new(m);
    let nodes = graph.read(Site::root("a"))?;
    read(
        &mut graph,
        &nodes,
        &nodes,
        &BTreeMap::new(),
        STABLE,
        &selected,
        &BTreeMap::new(),
    )
}
#[test]
fn direct_completion_preserves_activation_categories_and_separate_result_filters() {
    let mut m = fixture();
    field(
        &mut m,
        0,
        "EventConnections",
        Value::Array(vec![
            event(3, REPORTED, 1, COMPLETE, "EventConnectionTargetType_Server"),
            event(3, REPORTED, 8, 7, "EventConnectionTargetType_Server"),
        ]),
    );
    let rules = program(&mut m, BTreeSet::from([101])).unwrap();
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].objective, 101);
    assert_eq!(rules[0].categories, BTreeSet::from([91]));
    assert_eq!(
        rules[0].enabled.facts().collect::<Vec<_>>(),
        [Fact::Active(101)]
    );
    assert!(!rules[0].enabled.evaluate(|_| Some(false)).unwrap());
    assert!(rules[0].enabled.evaluate(|_| Some(true)).unwrap());
    assert!(rules[0].enabled.evaluate(|_| None).is_err());
}
#[test]
fn incomplete_ambiguous_and_stateful_result_contracts_are_rejected() {
    let selected = BTreeSet::from([101]);
    for (node, name, value) in [
        (3, "MatchAnyCategory", Value::Bool(true)),
        (3, "Enabled", Value::Bool(false)),
        (3, "Categories", Value::Array(vec![local(5)])),
        (4, "Id", local(5)),
        (4, "Categories", Value::Array(vec![])),
        (0, "PropertyConnections", Value::Array(vec![])),
    ] {
        let mut m = fixture();
        field(&mut m, node, name, value);
        assert!(program(&mut m, selected.clone()).is_err(), "{node}:{name}");
    }
    for events in [
        vec![event(
            3,
            REPORTED,
            1,
            COMPLETE,
            "EventConnectionTargetType_Client",
        )],
        vec![event(
            8,
            REPORTED,
            1,
            COMPLETE,
            "EventConnectionTargetType_Server",
        )],
        vec![
            event(3, REPORTED, 1, COMPLETE, "EventConnectionTargetType_Server"),
            event(3, REPORTED, 1, COMPLETE, "EventConnectionTargetType_Server"),
        ],
        vec![
            event(3, REPORTED, 1, COMPLETE, "EventConnectionTargetType_Server"),
            event(8, 7, 3, 8, "EventConnectionTargetType_Server"),
        ],
    ] {
        let mut m = fixture();
        field(&mut m, 0, "EventConnections", Value::Array(events));
        assert!(program(&mut m, selected.clone()).is_err());
    }
    let mut foreign = fixture();
    foreign.0.get_mut(&("a".into(), 7)).unwrap().class =
        "SomeOtherParticipantProviderEntityData".into();
    assert!(program(&mut foreign, selected).is_err());
    assert!(program(&mut fixture(), BTreeSet::from([101, 102])).is_err());
}

/// The installed build01 drift-contest objective completes through
/// `messagefork_top2ornot`: two position filters (== 1, == 2) feed the
/// completing output; a third (>= 3) feeds the other output only.
fn filtered_fixture(operations: &[(&str, i32, u32)]) -> Memory {
    const OUTPUT: u32 = 2_089_324_092;
    const INPUT: u32 = 3_157_205_196;
    let mut m = fixture();
    field(
        &mut m,
        0,
        "Objects",
        Value::Array((1..=9).map(local).collect()),
    );
    field(
        &mut m,
        0,
        "EventConnections",
        Value::Array(vec![event(
            9,
            OUTPUT,
            1,
            COMPLETE,
            "EventConnectionTargetType_Server",
        )]),
    );
    field(
        &mut m,
        0,
        "LinkConnections",
        Value::Array(vec![
            edge(local(1), STABLE, local(2), 0),
            edge(local(3), DETAILS, local(4), 0),
            edge(local(3), MANAGER, local(6), 0),
            edge(local(3), PARTICIPANT, local(7), 0),
            edge(local(3), RESULT, local(9), INPUT),
        ]),
    );
    m.put(
        "a",
        9,
        "LogicPrefabReferenceObjectData",
        &[("Blueprint", crate::graph::tests::ptr("f", 0))],
    );
    let filters = 2..2 + operations.len();
    m.put(
        "f",
        0,
        "LogicPrefabBlueprint",
        &[
            ("Interface", local(1)),
            (
                "Objects",
                Value::Array((1..2 + operations.len()).map(local).collect()),
            ),
            (
                "EventConnections",
                Value::Array(
                    filters
                        .clone()
                        .zip(operations)
                        .map(|(i, (_, _, output))| {
                            event(i, PASSED, 1, *output, "EventConnectionTargetType_Server")
                        })
                        .collect(),
                ),
            ),
            (
                "LinkConnections",
                Value::Array(
                    filters
                        .clone()
                        .map(|i| edge(local(1), INPUT, local(i), 0))
                        .collect(),
                ),
            ),
        ],
    );
    m.put("f", 1, "InterfaceDescriptorData", &[]);
    for (i, (op, score, _)) in filters.zip(operations) {
        m.put(
            "f",
            i,
            "ScoreResultFilterEntityData",
            &[
                (
                    "CompareOperation",
                    Value::Enum {
                        value: 0,
                        name: Some((*op).into()),
                    },
                ),
                ("Score", Value::Int32(*score)),
                ("ScoreId", crate::graph::tests::ptr("t", 0)),
            ],
        );
    }
    m.put("t", 0, "ScoreTag", &[]);
    m
}

#[test]
fn filtered_completion_keeps_only_the_completing_position_filters() {
    const OUTPUT: u32 = 2_089_324_092;
    const OTHER: u32 = 3_089_582_000;
    let mut m = filtered_fixture(&[
        ("CompareOp_Equal", 1, OUTPUT),
        ("CompareOp_Equal", 2, OUTPUT),
        ("CompareOp_GreaterOrEqual", 3, OTHER),
    ]);
    let rules = program(&mut m, BTreeSet::from([101])).unwrap();
    let requirement = rules[0].requirement.as_ref().unwrap();
    assert_eq!(requirement.tag, "t");
    assert_eq!(requirement.any, [(Compare::Equal, 1), (Compare::Equal, 2)]);
    assert!(requirement.accepts(1) && requirement.accepts(2));
    assert!(!requirement.accepts(3) && !requirement.accepts(4) && !requirement.accepts(0));
    // A direct reporter keeps no requirement.
    assert!(
        program(&mut fixture(), BTreeSet::from([101])).unwrap()[0]
            .requirement
            .is_none()
    );
}

#[test]
fn unsupported_filter_wiring_is_refused() {
    const OUTPUT: u32 = 2_089_324_092;
    // An unknown comparison and an empty completing output.
    for operations in [
        vec![("CompareOp_Between", 1, OUTPUT)],
        vec![("CompareOp_Equal", 1, 1)],
    ] {
        let mut m = filtered_fixture(&operations);
        assert!(program(&mut m, BTreeSet::from([101])).is_err());
    }
    // A filter on another score tag.
    let mut m = filtered_fixture(&[
        ("CompareOp_Equal", 1, OUTPUT),
        ("CompareOp_Equal", 2, OUTPUT),
    ]);
    m.put("u", 0, "ScoreTag", &[]);
    field_in(&mut m, "f", 3, "ScoreId", crate::graph::tests::ptr("u", 0));
    assert!(program(&mut m, BTreeSet::from([101])).is_err());
}

fn field_in(m: &mut Memory, asset: &str, node: usize, name: &str, value: Value) {
    let object = m.0.get_mut(&(asset.into(), node)).unwrap();
    object
        .fields
        .0
        .iter_mut()
        .find(|(k, _)| k == name)
        .unwrap()
        .1 = value;
}

/// One ScoreResultFilter wired straight to the objective's Complete, reading
/// the reporter's result link (installed outlaw02 #62 -> #75 -> `EVENT:
/// Obj05 Drift trial`; crew01 #58 -> #69 -> `Obj05 Touge`).
fn direct_filter_fixture(operation: &str, score: i32) -> Memory {
    let mut m = fixture();
    field(
        &mut m,
        0,
        "EventConnections",
        Value::Array(vec![event(
            8,
            PASSED,
            1,
            COMPLETE,
            "EventConnectionTargetType_Server",
        )]),
    );
    field(
        &mut m,
        0,
        "LinkConnections",
        Value::Array(vec![
            edge(local(1), STABLE, local(2), 0),
            edge(local(3), DETAILS, local(4), 0),
            edge(local(3), MANAGER, local(6), 0),
            edge(local(3), PARTICIPANT, local(7), 0),
            edge(local(3), RESULT, local(8), 0),
        ]),
    );
    m.put(
        "a",
        8,
        "ScoreResultFilterEntityData",
        &[
            (
                "CompareOperation",
                Value::Enum {
                    value: 0,
                    name: Some(operation.into()),
                },
            ),
            ("Score", Value::Int32(score)),
            ("ScoreId", crate::graph::tests::ptr("t", 0)),
        ],
    );
    m.put("t", 0, "ScoreTag", &[]);
    m
}

/// The installed shapes: position == 1 (outlaw02 #75), position <= 3
/// (crew01 #69, speed01 #194) and position >= 4 (crew01 #71's comparison).
/// Official: completions on a win and none on a 5th place.
#[test]
fn a_filter_wired_straight_to_complete_keeps_its_one_comparison() {
    for (operation, score, compare, pass, fail) in [
        ("CompareOp_Equal", 1, Compare::Equal, vec![1], vec![2, 3, 5]),
        (
            "CompareOp_LessOrEqual",
            3,
            Compare::LessOrEqual,
            vec![1, 2, 3],
            vec![4, 5],
        ),
        (
            "CompareOp_GreaterOrEqual",
            4,
            Compare::GreaterOrEqual,
            vec![4, 5],
            vec![1, 2, 3],
        ),
    ] {
        let mut m = direct_filter_fixture(operation, score);
        let rules = program(&mut m, BTreeSet::from([101])).unwrap();
        let [rule] = rules.as_slice() else {
            panic!("one rule")
        };
        assert_eq!(rule.objective, 101);
        assert_eq!(rule.categories, BTreeSet::from([91]));
        assert_eq!(
            rule.enabled.facts().collect::<Vec<_>>(),
            [Fact::Active(101)]
        );
        assert!(rule.feedback.is_empty());
        let requirement = rule.requirement.as_ref().expect(operation);
        assert_eq!(requirement.tag, "t");
        assert_eq!(requirement.any, [(compare, score)]);
        for position in pass {
            assert!(requirement.accepts(position), "{operation} {position}");
        }
        for position in fail {
            assert!(!requirement.accepts(position), "{operation} {position}");
        }
    }
}

#[test]
fn unsupported_direct_filter_wiring_is_refused() {
    let selected = BTreeSet::from([101]);
    // An unknown comparison.
    let mut m = direct_filter_fixture("CompareOp_Between", 1);
    assert!(program(&mut m, selected.clone()).is_err());
    // A filter that reads no reporter's result link.
    let mut m = direct_filter_fixture("CompareOp_Equal", 1);
    field(
        &mut m,
        0,
        "LinkConnections",
        Value::Array(vec![
            edge(local(1), STABLE, local(2), 0),
            edge(local(3), DETAILS, local(4), 0),
            edge(local(3), MANAGER, local(6), 0),
            edge(local(3), PARTICIPANT, local(7), 0),
        ]),
    );
    assert!(program(&mut m, selected.clone()).is_err());
    // The reporter's own policy still applies behind the filter.
    let mut m = direct_filter_fixture("CompareOp_Equal", 1);
    field(&mut m, 3, "MatchAnyCategory", Value::Bool(true));
    assert!(program(&mut m, selected.clone()).is_err());
    // Another event of the filter is not its pass.
    let mut m = direct_filter_fixture("CompareOp_Equal", 1);
    field(
        &mut m,
        0,
        "EventConnections",
        Value::Array(vec![event(
            8,
            PASSED + 1,
            1,
            COMPLETE,
            "EventConnectionTargetType_Server",
        )]),
    );
    assert!(program(&mut m, selected).is_err());
}

/// The installed direct result filters (#409): outlaw02 `EVENT: Obj05 Drift
/// trial` (#66) completes through filter #75 (position == 1), crew01 `Obj05
/// Touge` (#68) through #69 (position <= 3) and speed01 `Obj6` (#179)
/// through #194 (position <= 3); speed01 `Obj2` (#187) keeps its direct
/// reporter #173 (any reported result). Official: the drift trial and the
/// touge complete on a win (long telemetry 481 s, MRO 1,808 s) and the touge
/// does not on a 5th place of 5 (MRO 1,338 s).
#[test]
fn installed_direct_result_filters_resolve() {
    use crate::Options;
    const POSITION: &str = "gameplay/scoring/scoretags/positionscoretag";
    const OUTLAW02_DRIFT_TRIAL: u64 = 2_866_680_567_972_885_865;
    const CREW01_TOUGE: u64 = 2_675_938_798_991_808_773;
    const SPEED01_OBJ6: u64 = 2_496_017_856_599_897_237;
    const SPEED01_OBJ2: u64 = 2_710_825_135_862_089_248;
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index = AssetIndex::open(std::path::Path::new(&dir), &Options::default()).unwrap();
    let rules = index
        .objective_results(&BTreeSet::from([
            OUTLAW02_DRIFT_TRIAL,
            CREW01_TOUGE,
            SPEED01_OBJ6,
            SPEED01_OBJ2,
        ]))
        .unwrap();
    let rule = |objective: u64| rules.iter().find(|r| r.objective == objective).unwrap();
    for (objective, compare, pass, fail) in [
        (
            OUTLAW02_DRIFT_TRIAL,
            (Compare::Equal, 1),
            vec![1],
            vec![2, 5],
        ),
        (
            CREW01_TOUGE,
            (Compare::LessOrEqual, 3),
            vec![1, 2, 3],
            vec![4, 5],
        ),
        (
            SPEED01_OBJ6,
            (Compare::LessOrEqual, 3),
            vec![1, 2, 3],
            vec![4, 5],
        ),
    ] {
        let rule = rule(objective);
        let requirement = rule.requirement.as_ref().expect("a filtered completion");
        assert_eq!(requirement.tag, POSITION, "{objective}");
        assert_eq!(requirement.any, [compare], "{objective}");
        for position in pass {
            assert!(requirement.accepts(position), "{objective} {position}");
        }
        for position in fail {
            assert!(!requirement.accepts(position), "{objective} {position}");
        }
        // The reporter is enabled only while its objective is active, and
        // carries the chapter's one event category.
        assert!(rule.enabled.facts().any(|f| f == Fact::Active(objective)));
        assert!(!rule.categories.is_empty(), "{objective}");
        assert!(rule.feedback.is_empty(), "{objective}");
    }
    // Any reported result completes speed01 Obj2.
    assert!(rule(SPEED01_OBJ2).requirement.is_none());
    let categories: BTreeSet<_> = rules.iter().map(|r| r.categories.clone()).collect();
    assert_eq!(categories.len(), 4, "each objective has its own category");
}

/// Build02 `Obj02 Time Trial + target speed` (#137) completes through
/// EventAndGate #103: the narrative event's reported result (any result,
/// no position filter) AND CompareFloat #84 `A>=B` on the car's speed
/// inside the narrative event's context, B = 67.05599975585938 m/s. The
/// gate resets 5 s after the participant leaves the context. On the wire
/// (research `r37/build02-next/speed_wire.log`): the chassis codec reads
/// 67.056 back as 67.03125, which fails; 67.0625 and the recorded
/// narrative vector [-15.59375, 5.25, -65.09375] pass.
// Spec: STY-B02-008
#[test]
fn installed_build02_time_trial_needs_its_result_and_the_target_speed() {
    use crate::Options;
    const OBJ02_TIME_TRIAL: u64 = 2_790_938_272_479_611_464;
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index = AssetIndex::open(std::path::Path::new(&dir), &Options::default()).unwrap();
    let rules = index
        .objective_results(&BTreeSet::from([OBJ02_TIME_TRIAL]))
        .unwrap();
    let [rule] = rules.as_slice() else {
        panic!("one rule: {rules:?}")
    };
    assert_eq!(rule.objective, OBJ02_TIME_TRIAL);
    assert!(rule.requirement.is_none(), "any reported result");
    assert!(rule.feedback.is_empty());
    assert!(!rule.categories.is_empty());
    assert!(
        rule.enabled
            .facts()
            .any(|f| f == Fact::Active(OBJ02_TIME_TRIAL))
    );
    let gate = rule.speed.as_ref().expect("the speed gate #103");
    assert_eq!(gate.threshold_bits, 67.056_f32.to_bits());
    assert_eq!(f64::from(gate.threshold()), 67.055_999_755_859_38);
    assert_eq!(gate.leave_reset, std::time::Duration::from_secs(5));
    assert!(!gate.context.is_empty());
    let length = |v: [f32; 3]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    assert!(!gate.reached(67.031_25), "codec-rounded 67.056");
    assert!(!gate.reached(0.));
    assert!(gate.reached(gate.threshold()), "A>=B: equal passes");
    assert!(gate.reached(67.0625));
    assert!(gate.reached(length([-15.593_75, 5.25, -65.093_75])));
}
