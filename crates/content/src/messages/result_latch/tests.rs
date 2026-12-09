// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::graph::tests::{Memory, edge, local, ptr};
use crate::progression::{conditions::Fact, results::Compare};
use nfs_frostbite::ebx::{Fields, Pointer};

const STABLE: u32 = 77;
const ACTIVE: u32 = 1_010_522_579;
const ENABLED: u32 = 2_662_400;
const DETAILS: u32 = 109_263_670;
const MANAGER: u32 = (-1_713_696_348i32) as u32;
const PARTICIPANT: u32 = (-1_232_400_965i32) as u32;
const RESULT: u32 = 1_108_556_351;
const CHANNEL: u32 = 4_117_124_221;
const SERVER: &str = "EventConnectionTargetType_Server";

fn event(source: usize, output: u32, target: usize, input: u32) -> Value {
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
                name: Some(SERVER.into()),
            },
        ),
    ]))
}

/// Objective 1 (stable 101), reporter 3 (enabled by the objective's Active,
/// category 91), filter 8 on the reporter's result link, latch 9 and the
/// unique sender 10 of message "m" on manager serializer 4. `setter` is the
/// event connection that sets the latch.
fn fixture(setter: Value) -> Memory {
    let mut m = Memory::default();
    m.put(
        "a",
        0,
        "LogicPrefabBlueprint",
        &[
            ("Objects", Value::Array((1..=13).map(local).collect())),
            (
                "LinkConnections",
                Value::Array(vec![
                    edge(local(1), STABLE, local(2), 0),
                    edge(local(3), DETAILS, local(4), 0),
                    edge(local(3), MANAGER, local(6), 0),
                    edge(local(3), PARTICIPANT, local(7), 0),
                    edge(local(3), RESULT, local(8), 0),
                    edge(local(10), CHANNEL, local(11), CHANNEL),
                    edge(local(12), CHANNEL, local(13), 0),
                ]),
            ),
            (
                "PropertyConnections",
                Value::Array(vec![
                    edge(local(1), ACTIVE, local(3), ENABLED),
                    edge(local(9), VALUE, local(10), SEND),
                ]),
            ),
            ("EventConnections", Value::Array(vec![setter])),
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
    m.put(
        "a",
        8,
        "ScoreResultFilterEntityData",
        &[
            (
                "CompareOperation",
                Value::Enum {
                    value: 0,
                    name: Some("CompareOp_GreaterOrEqual".into()),
                },
            ),
            ("Score", Value::Int32(4)),
            ("ScoreId", ptr("t", 0)),
        ],
    );
    m.put("t", 0, "ScoreTag", &[]);
    m.put(
        "a",
        9,
        "BoolEntityData",
        &[("DefaultValue", Value::Bool(false))],
    );
    m.put(
        "a",
        10,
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
        11,
        "LinkedSchematicChannelReferenceEntityData",
        &[("ChannelAsset", ptr("c", 0))],
    );
    m.put(
        "a",
        12,
        "LinkedSchematicChannelEntityData",
        &[("ChannelAsset", ptr("c", 0))],
    );
    m.put("a", 13, "MessageManagerEntityData", &[]);
    m
}
fn field(m: &mut Memory, asset: &str, node: usize, name: &str, value: Value) {
    let object = m.0.get_mut(&(asset.into(), node)).unwrap();
    object
        .fields
        .0
        .iter_mut()
        .find(|(k, _)| k == name)
        .unwrap()
        .1 = value;
}
fn compile(m: &mut Memory) -> Result<Vec<Latched>, Error> {
    let mut graph = Graph::new(m);
    let nodes = graph.read(Site::root("a"))?;
    read(
        &mut graph,
        &nodes,
        &nodes,
        &BTreeMap::from([(("a".into(), 13), 4)]),
        STABLE,
        &BTreeMap::new(),
        &BTreeSet::from(["m".into()]),
    )
}

/// style01 #122 and outlaw02 #95: the reporter's report sets the latch, so
/// every reported result sends the message.
#[test]
fn a_reported_result_sets_the_latch_of_one_message() {
    let mut m = fixture(event(3, REPORTED, 9, SET_TRUE));
    let senders = compile(&mut m).unwrap();
    let [sender] = senders.as_slice() else {
        panic!("one latched message")
    };
    assert_eq!((sender.hash, sender.manager), (71, 4));
    assert_eq!(sender.categories, BTreeSet::from([91]));
    assert_eq!(sender.details, ("a".to_owned(), 4));
    assert_eq!(
        sender.enabled.facts().collect::<Vec<_>>(),
        [Fact::Active(101)]
    );
    assert_eq!(sender.requirement, None);
    for position in [1, 2, 5, 8] {
        assert!(sender.accepts(position));
    }
}

/// outlaw02 #97 (position == 1) and crew01 #87 (position >= 4): the pass of
/// one filter on the reporter's result link sets the latch.
#[test]
fn a_filter_pass_sets_the_latch_of_one_message() {
    for (operation, score, compare, pass, fail) in [
        ("CompareOp_Equal", 1, Compare::Equal, vec![1], vec![2, 5]),
        (
            "CompareOp_GreaterOrEqual",
            4,
            Compare::GreaterOrEqual,
            vec![4, 5],
            vec![1, 3],
        ),
        (
            "CompareOp_LessOrEqual",
            3,
            Compare::LessOrEqual,
            vec![1, 3],
            vec![4, 5],
        ),
    ] {
        let mut m = fixture(event(8, PASSED, 9, SET_TRUE));
        field(
            &mut m,
            "a",
            8,
            "CompareOperation",
            Value::Enum {
                value: 0,
                name: Some(operation.into()),
            },
        );
        field(&mut m, "a", 8, "Score", Value::Int32(score));
        let senders = compile(&mut m).unwrap();
        let [sender] = senders.as_slice() else {
            panic!("one latched message")
        };
        assert_eq!((sender.hash, sender.manager), (71, 4));
        assert_eq!(sender.categories, BTreeSet::from([91]));
        assert_eq!(
            sender.requirement,
            Some(Requirement {
                tag: "t".into(),
                any: vec![(compare, score)],
            })
        );
        for position in pass {
            assert!(sender.accepts(position), "{operation} {position}");
        }
        for position in fail {
            assert!(!sender.accepts(position), "{operation} {position}");
        }
    }
}

#[test]
fn other_sender_latch_and_setter_wiring_is_refused() {
    let reported = || fixture(event(3, REPORTED, 9, SET_TRUE));
    // A restricted sender, a sender already sending, a message that does
    // not persist.
    for (asset, node, name) in [("a", 10, "HasMessageRestrictor"), ("a", 10, "SendMessage")] {
        let mut m = reported();
        field(&mut m, asset, node, name, Value::Bool(true));
        assert!(compile(&mut m).is_err(), "{name}");
    }
    let mut m = reported();
    field(&mut m, "m", 0, "Persisted", Value::Bool(false));
    assert!(compile(&mut m).is_err());
    // A latch that starts true, and a sender fed by something else.
    let mut m = reported();
    field(&mut m, "a", 9, "DefaultValue", Value::Bool(true));
    assert!(compile(&mut m).is_err());
    let mut m = reported();
    m.put("a", 9, "OrEntityData", &[]);
    assert!(compile(&mut m).is_err());
    // No setter, two setters, a second event on the latch (a clear), a
    // setter that is neither a report nor a filter pass.
    for events in [
        vec![],
        vec![
            event(3, REPORTED, 9, SET_TRUE),
            event(8, PASSED, 9, SET_TRUE),
        ],
        vec![
            event(3, REPORTED, 9, SET_TRUE),
            event(3, REPORTED, 9, 668_205_626),
        ],
        vec![event(3, PASSED, 9, SET_TRUE)],
        vec![event(8, REPORTED, 9, SET_TRUE)],
        vec![event(1, REPORTED, 9, SET_TRUE)],
    ] {
        let mut m = reported();
        field(
            &mut m,
            "a",
            0,
            "EventConnections",
            Value::Array(events.clone()),
        );
        assert!(compile(&mut m).is_err(), "{}", events.len());
    }
    // An event into the sender itself.
    let mut m = reported();
    field(
        &mut m,
        "a",
        0,
        "EventConnections",
        Value::Array(vec![
            event(3, REPORTED, 9, SET_TRUE),
            event(3, REPORTED, 10, 7),
        ]),
    );
    assert!(compile(&mut m).is_err());
    // The reporter's own policy applies, and a filter must read a reporter.
    let mut m = reported();
    field(&mut m, "a", 3, "MatchAnyCategory", Value::Bool(true));
    assert!(compile(&mut m).is_err());
    let mut m = fixture(event(8, PASSED, 9, SET_TRUE));
    field(
        &mut m,
        "a",
        0,
        "LinkConnections",
        Value::Array(vec![
            edge(local(1), STABLE, local(2), 0),
            edge(local(3), DETAILS, local(4), 0),
            edge(local(3), MANAGER, local(6), 0),
            edge(local(3), PARTICIPANT, local(7), 0),
            edge(local(10), CHANNEL, local(11), CHANNEL),
            edge(local(12), CHANNEL, local(13), 0),
        ]),
    );
    assert!(compile(&mut m).is_err());
    // A selected message with no sender.
    let mut m = reported();
    let mut graph = Graph::new(&mut m);
    let nodes = graph.read(Site::root("a")).unwrap();
    assert!(
        read(
            &mut graph,
            &nodes,
            &nodes,
            &BTreeMap::from([(("a".into(), 13), 4)]),
            STABLE,
            &BTreeMap::new(),
            &BTreeSet::from(["m".into(), "missing".into()]),
        )
        .is_err()
    );
}

/// The four official deliveries (#409), resolved from the installation:
/// style01 `style_01_obj02_pho_feedback_01` (reporter #88 -> Bool #50; Manu
/// Easy 860.487 s) and outlaw02 `outlaw_02_obj02_msg_feedback_won_01`
/// (reporter #61 -> Bool #31; MRO 3,041.280 s) on any reported result;
/// outlaw02 `outlaw_02_obj05_msg_feedback_goodresult_highrep_01` (filter #75
/// position == 1 -> Bool #32; long 473.395 s row 24536) and crew01
/// `crew_01_obj05_pho_invite_retry_01` (filter #71 position >= 4 -> Bool
/// #32; MRO 1,334.855 s after a 5th place of 5).
#[test]
fn installed_result_latch_messages_resolve() {
    const POSITION: &str = "gameplay/scoring/scoretags/positionscoretag";
    const STYLE_FEEDBACK: &str = "gameplay/progression/messages/style_01_obj02_pho_feedback_01";
    const OUTLAW_WON: &str = "gameplay/progression/messages/outlaw_02_obj02_msg_feedback_won_01";
    const OUTLAW_GOOD: &str =
        "gameplay/progression/messages/outlaw_02_obj05_msg_feedback_goodresult_highrep_01";
    const CREW_RETRY: &str = "gameplay/progression/messages/crew_01_obj05_pho_invite_retry_01";
    const STYLE_DRIFT_TRIAL: u64 = 2_493_080_601_309_776_656;
    const OUTLAW_TIME_TRIAL: u64 = 2_357_013_514_779_745_870;
    const OUTLAW_DRIFT_TRIAL: u64 = 2_866_680_567_972_885_865;
    const CREW_TOUGE: u64 = 2_675_938_798_991_808_773;
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index =
        crate::assets::AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default())
            .unwrap();
    let normal = index.message_managers().unwrap().normal;
    let catalog = index.message_catalog().unwrap();
    let names = [STYLE_FEEDBACK, OUTLAW_WON, OUTLAW_GOOD, CREW_RETRY];
    let senders = index
        .result_latch_messages(&names.iter().map(|n| (*n).to_owned()).collect())
        .unwrap();
    assert_eq!(senders.len(), 4);
    // The reader returns the senders in the order of their message assets.
    let mut sorted = names;
    sorted.sort_unstable();
    let by_name = |name: &str| &senders[sorted.iter().position(|n| *n == name).unwrap()];
    // Each reporter is the one that completes its event's objective: the
    // same categories, details and enable condition.
    let rules = index
        .objective_results(&BTreeSet::from([
            STYLE_DRIFT_TRIAL,
            OUTLAW_TIME_TRIAL,
            OUTLAW_DRIFT_TRIAL,
            CREW_TOUGE,
        ]))
        .unwrap();
    for (name, objective, requirement) in [
        (STYLE_FEEDBACK, STYLE_DRIFT_TRIAL, None),
        (OUTLAW_WON, OUTLAW_TIME_TRIAL, None),
        (OUTLAW_GOOD, OUTLAW_DRIFT_TRIAL, Some((Compare::Equal, 1))),
        (CREW_RETRY, CREW_TOUGE, Some((Compare::GreaterOrEqual, 4))),
    ] {
        let sender = by_name(name);
        let message = catalog.by_hash(sender.hash).unwrap();
        assert!(message.persisted, "{name}");
        let installed = message.name.to_lowercase();
        assert!(
            name.ends_with(&installed) || installed.ends_with(name),
            "{name}: {installed}"
        );
        assert_eq!(sender.manager, normal, "{name}");
        assert_eq!(
            sender.requirement,
            requirement.map(|compare| Requirement {
                tag: POSITION.into(),
                any: vec![compare],
            }),
            "{name}"
        );
        let rule = rules.iter().find(|r| r.objective == objective).unwrap();
        assert_eq!(sender.categories, rule.categories, "{name}");
        assert_eq!(sender.details, rule.details, "{name}");
        assert_eq!(sender.enabled, rule.enabled, "{name}");
        assert!(
            sender.enabled.facts().any(|f| f == Fact::Active(objective)),
            "{name}"
        );
    }
    // The retry is for a result the touge's own filter (position <= 3) does
    // not complete on, and the good-result feedback for the completing one.
    let retry = by_name(CREW_RETRY);
    let touge = rules.iter().find(|r| r.objective == CREW_TOUGE).unwrap();
    for position in 1..=8 {
        assert_ne!(
            retry.accepts(position),
            touge.requirement.as_ref().unwrap().accepts(position),
            "{position}"
        );
    }
    let good = by_name(OUTLAW_GOOD);
    let drift = rules
        .iter()
        .find(|r| r.objective == OUTLAW_DRIFT_TRIAL)
        .unwrap();
    for position in 1..=8 {
        assert_eq!(
            good.accepts(position),
            drift.requirement.as_ref().unwrap().accepts(position),
            "{position}"
        );
    }
}
