// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::graph::tests::{Memory, edge, local};
use crate::progression::conditions::Fact;
use nfs_frostbite::ebx::Fields;

const ONE_THOUSAND_FINES: u64 = 2_374_737_825_278_157_855;
const TWO_MINUTE_CHASE: u64 = 2_320_941_771_764_199_010;
const FINE_CHASE_2500: u64 = 2_816_389_300_434_692_546;
const TWO_ROADBLOCKS: u64 = 2_566_646_229_725_851_176;
const OUTLAW01_OBJ01_DELAY: u64 = 2_820_477_066_109_024_165;
const OUTLAW02_TIME_TRIAL: u64 = 2_357_013_514_779_745_870;
/// The PropertyChanged input watched by the fixture (any single port).
const WATCHED: u32 = 0x5eed;

fn structure(rows: &[(&str, Value)]) -> Value {
    Value::Struct(Fields(
        rows.iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect(),
    ))
}
fn event(source: usize, output: u32, target: usize, input: u32) -> Value {
    structure(&[
        ("Source", local(source)),
        ("Target", local(target)),
        ("SourceEvent", structure(&[("Id", Value::UInt32(output))])),
        ("TargetEvent", structure(&[("Id", Value::UInt32(input))])),
    ])
}
fn realm() -> Value {
    Value::Enum {
        value: 1,
        name: Some("Realm_Server".into()),
    }
}

/// outlaw02's roadblock gate as constructed objects: EventGate #1 (#45),
/// CompareInt #2 (#37), SyncedInt #3 (#4), the chapter interface #4 (#55),
/// Int #5 (#52, 2), the escaped filter #6 (#72) and the PropertyChanged #7
/// (#17) on the SyncedInt that runs the comparison.
fn roadblocks(events: Vec<Value>, minimum: i32, field: u32) -> (Memory, Site) {
    let mut m = Memory::default();
    m.put(
        "a",
        0,
        "LogicPrefabBlueprint",
        &[
            ("Objects", Value::Array((1..=7).map(local).collect())),
            ("LinkConnections", Value::Array(vec![])),
            (
                "PropertyConnections",
                Value::Array(vec![
                    edge(local(4), field, local(3), IN),
                    edge(local(3), OUT, local(2), A),
                    edge(local(5), VALUE, local(2), B),
                    edge(local(3), OUT, local(7), WATCHED),
                ]),
            ),
            ("EventConnections", Value::Array(events)),
        ],
    );
    m.put(
        "a",
        1,
        "EventGateEntityData",
        &[("Realm", realm()), ("Default", Value::Bool(false))],
    );
    m.put(
        "a",
        2,
        "CompareIntEntityData",
        &[
            ("TriggerOnPropertyChange", Value::Bool(false)),
            ("TriggerOnStart", Value::Bool(false)),
        ],
    );
    m.put("a", 3, "SyncedIntEntityData", &[]);
    m.put("a", 4, "InterfaceDescriptorData", &[]);
    m.put(
        "a",
        5,
        "IntEntityData",
        &[
            ("Realm", realm()),
            ("DefaultValue", Value::Int32(minimum)),
            ("IncDecValue", Value::Int32(1)),
        ],
    );
    m.put("a", 6, "ScoreResultFilterEntityData", &[]);
    m.put(
        "a",
        7,
        "PropertyChangedEntityData",
        &[
            ("Enabled", Value::Bool(true)),
            ("AlwaysFire", Value::Bool(false)),
            ("SuppressFirstChange", Value::Bool(false)),
        ],
    );
    let mut site = Site::root("a");
    site.key.1 = 1;
    (m, site)
}
fn installed_events() -> Vec<Value> {
    vec![
        event(2, A_EQUAL, 1, OPEN),
        event(2, A_GREATER, 1, OPEN),
        event(2, A_LESS, 1, CLOSE),
        event(6, PASSED, 1, IN),
        event(7, CHANGED, 2, IN),
    ]
}

// Spec: PUR-OBJ-RBL-001 (partly: a constructed graph in the installed gate's shape; asserts only that the reader returns the minimum 2, not a completion.)
#[test]
fn the_roadblock_gate_opens_at_its_authored_minimum() {
    let (mut m, site) = roadblocks(installed_events(), 2, ROADBLOCKS_FIELD);
    assert_eq!(roadblock_gate(&mut Graph::new(&mut m), &site).unwrap(), 2);
}

#[test]
fn other_roadblock_gate_wiring_refuses() {
    let refused = [
        // Opening on A>B only (a strict minimum), or never closing.
        roadblocks(
            vec![event(2, A_GREATER, 1, OPEN), event(2, A_LESS, 1, CLOSE)],
            2,
            ROADBLOCKS_FIELD,
        ),
        roadblocks(
            vec![event(2, A_EQUAL, 1, OPEN), event(2, A_GREATER, 1, OPEN)],
            2,
            ROADBLOCKS_FIELD,
        ),
        // Another interface field, a zero minimum, an Int events change.
        roadblocks(installed_events(), 2, ROADBLOCKS_FIELD + 1),
        roadblocks(installed_events(), 0, ROADBLOCKS_FIELD),
        roadblocks(
            [installed_events(), vec![event(6, PASSED, 5, IN)]].concat(),
            2,
            ROADBLOCKS_FIELD,
        ),
    ];
    for (i, (mut m, site)) in refused.into_iter().enumerate() {
        assert!(
            roadblock_gate(&mut Graph::new(&mut m), &site).is_err(),
            "case {i}"
        );
    }
    // The comparison must run only on a change of the count: no trigger, a
    // second trigger, a trigger watching another value, or a comparison
    // that also fires at start or on its own property changes refuse.
    let without_trigger = || {
        let mut events = installed_events();
        events.pop();
        events
    };
    let mut cases = vec![
        roadblocks(without_trigger(), 2, ROADBLOCKS_FIELD),
        roadblocks(
            [without_trigger(), vec![event(6, PASSED, 2, IN)]].concat(),
            2,
            ROADBLOCKS_FIELD,
        ),
        roadblocks(
            [installed_events(), vec![event(6, PASSED, 2, IN)]].concat(),
            2,
            ROADBLOCKS_FIELD,
        ),
    ];
    for (key, value) in [("TriggerOnStart", true), ("TriggerOnPropertyChange", true)] {
        let (mut m, site) = roadblocks(installed_events(), 2, ROADBLOCKS_FIELD);
        let mut fields = vec![
            ("TriggerOnPropertyChange", Value::Bool(false)),
            ("TriggerOnStart", Value::Bool(false)),
        ];
        fields.iter_mut().find(|(k, _)| *k == key).unwrap().1 = Value::Bool(value);
        m.put("a", 2, "CompareIntEntityData", &fields);
        cases.push((m, site));
    }
    for (key, value) in [("SuppressFirstChange", true), ("Enabled", false)] {
        let (mut m, site) = roadblocks(installed_events(), 2, ROADBLOCKS_FIELD);
        let mut fields = vec![
            ("Enabled", Value::Bool(true)),
            ("AlwaysFire", Value::Bool(false)),
            ("SuppressFirstChange", Value::Bool(false)),
        ];
        fields.iter_mut().find(|(k, _)| *k == key).unwrap().1 = Value::Bool(value);
        m.put("a", 7, "PropertyChangedEntityData", &fields);
        cases.push((m, site));
    }
    for (i, (mut m, site)) in cases.into_iter().enumerate() {
        assert!(
            roadblock_gate(&mut Graph::new(&mut m), &site).is_err(),
            "trigger case {i}"
        );
    }
    // A gate that starts open.
    let (mut m, site) = roadblocks(installed_events(), 2, ROADBLOCKS_FIELD);
    m.put(
        "a",
        1,
        "EventGateEntityData",
        &[("Realm", realm()), ("Default", Value::Bool(true))],
    );
    assert!(roadblock_gate(&mut Graph::new(&mut m), &site).is_err());
}

fn filter(tag: ScoreTag, op: Compare, value: i32) -> ScoreFilter {
    ScoreFilter { tag, op, value }
}

/// Installed outlaw01/outlaw02 (gated on `AFTERHOURS_GAME_DIR`). Official
/// completions: E1026 ep3 escaped with 810 total fine completes `1000 fines`
/// (row 24599); drag ep2 escaped after 169.4 s completes the 2-minute chase
/// (row 50340); drag ep4 escaped with about 23,040 completes the 2500 chase
/// (row 145830) after ep3's bust at 2,590 did not; MRO ep3 escaped with two
/// RoadblockSmash fines completes the roadblock objective (row 143214).
// Spec: PUR-OBJ-BIG-001 (partly: asserts only that a score triple (escaped, 23,040) passes the installed contract's filters; the invitation's read and the completion are not exercised.)
// Spec: PUR-OBJ-BIG-002 (partly: asserts only that the installed contract's filter is 'fine >= 2500'; a total of exactly 2,500 is not tried and no completion is asserted.)
// Spec: PUR-OBJ-BIG-003 (partly: asserts only that the installed contract's filter is 'fine >= 2500'; a total of 2,499 is not tried.)
// Spec: PUR-OBJ-BIG-004 (partly: asserts only that a busted result with 2,590 fails the installed contract's filters; no objective state is asserted.)
// Spec: PUR-OBJ-FIN-001 (partly: asserts only that the installed contract's filter is 'fine >= 750'; a total of exactly 750 is not tried and no objective completion is asserted; the test returns early without the installed game.)
// Spec: PUR-OBJ-FIN-002 (partly: the contract is tried with a fine score of 310, not 749, and only 'does not pass the filter' is asserted, not that the objective stays active.)
// Spec: PUR-OBJ-FIN-003 (partly: 810 and 310 are handed to the contract as numbers; that the compared score is the total with the creation fines is not asserted, nor a completion.)
// Spec: PUR-OBJ-FIN-004 (partly: asserts only that a busted result with 1,200 passes the installed contract's filters; no objective completion is asserted.)
// Spec: PUR-OBJ-FIN-005 (partly: asserts only that the fines contract's enable condition has one fact (its own objective active); no completion with an unread phone is run.)
// Spec: PUR-OBJ-GATE-001 (partly: asserts only that each installed contract's enable condition and gates name their own objective's active state; no result is evaluated with the objective inactive.)
// Spec: PUR-OBJ-GATE-002 (partly: asserts only that the three contracts' enable conditions hold some message-read fact; which message is not asserted and no result is evaluated with the invitation unread.)
// Spec: PUR-OBJ-RBL-001 (partly: asserts only the contract's escaped filter and its minimum of 2 roadblocks; no result with a roadblock count is run through to a completion.)
// Spec: PUR-OBJ-RBL-002 (partly: asserts only that the installed contract's roadblock minimum is 2; a count of 1 is not tried.)
// Spec: PUR-OBJ-RBL-003 (partly: asserts only that the installed contract's roadblock minimum is 2; a count of 3 is not tried.)
// Spec: PUR-OBJ-RBL-004 (partly: asserts only that the contract's one filter is 'pursuit result >= 3'; a busted result with 2 roadblocks is not tried.)
// Spec: PUR-OBJ-TIME-001 (partly: asserts only that a score triple (escaped, 2,340, 169 s) passes the installed contract's filters; the invitation's read and the completion are not exercised.)
// Spec: PUR-OBJ-TIME-002 (partly: asserts only that a time score of 119 fails the installed contract's filters; no objective state is asserted.)
// Spec: PUR-OBJ-TIME-003 (partly: asserts only that the contract's filters are 'pursuit result >= 3' and 'time >= 120'; a busted result is not tried on this objective.)
#[test]
fn installed_outlaw_pursuit_objectives() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    let selected = BTreeSet::from([
        ONE_THOUSAND_FINES,
        TWO_MINUTE_CHASE,
        FINE_CHASE_2500,
        TWO_ROADBLOCKS,
    ]);
    let mut all = index.pursuit_completions(&selected).unwrap();
    all.sort_by_key(|c| c.objective);
    let by = |id: u64| all.iter().find(|c| c.objective == id).unwrap();
    use Compare::*;
    use ScoreTag::*;
    let catalog = index.message_catalog().unwrap();
    let manager = index.message_managers().unwrap().normal;
    let feedback = |id| {
        by(id)
            .feedback
            .iter()
            .map(|message| {
                assert_eq!(message.manager, manager);
                let name = &catalog.by_hash(message.hash).unwrap().name;
                (name.rsplit('/').next().unwrap(), message.when.clone())
            })
            .collect::<BTreeMap<_, _>>()
    };
    let scores = |filters: Vec<ScoreFilter>| FeedbackWhen::Scores(filters);
    let escape = filter(PursuitResult, GreaterOrEqual, 3);
    let lost = filter(PursuitResult, LessOrEqual, 2);
    let fine = filter(Fine, GreaterOrEqual, 750);
    assert_eq!(
        feedback(ONE_THOUSAND_FINES),
        [
            (
                "outlaw_01_obj01_msg_feedback_escaped_01",
                scores(vec![fine, escape])
            ),
            (
                "outlaw_01_obj01_msg_feedback_busted_01",
                scores(vec![fine, lost])
            ),
        ]
        .into()
    );
    assert_eq!(
        feedback(TWO_MINUTE_CHASE),
        [
            (
                "outlaw_01_obj02_msg_invite_retry_lost_busted_01",
                scores(vec![lost])
            ),
            (
                "outlaw_01_obj02_msg_invite_retry_lost_tooshort_01",
                scores(vec![escape, filter(Time, Less, 120)])
            ),
            ("outlaw_01_obj02_msg_feedback", FeedbackWhen::Completed),
        ]
        .into()
    );
    assert_eq!(
        feedback(FINE_CHASE_2500),
        [
            (
                "outlaw_01_obj03_msg_invite_retry_lost_busted_01",
                scores(vec![lost])
            ),
            (
                "outlaw_01_obj03_msg_feedback_won_01",
                FeedbackWhen::Completed
            ),
        ]
        .into()
    );
    assert_eq!(
        feedback(TWO_ROADBLOCKS),
        [
            (
                "outlaw_02_obj01_msg_feedback_lost_busted_01",
                scores(vec![lost])
            ),
            (
                "outlaw_02_obj01_msg_feedback_won_01",
                FeedbackWhen::Completed
            ),
        ]
        .into()
    );
    assert_eq!(
        by(ONE_THOUSAND_FINES).filters,
        [filter(Fine, GreaterOrEqual, 750)]
    );
    assert_eq!(
        by(TWO_MINUTE_CHASE).filters,
        [
            filter(PursuitResult, GreaterOrEqual, 3),
            filter(Time, GreaterOrEqual, 120)
        ]
    );
    assert_eq!(
        by(FINE_CHASE_2500).filters,
        [
            filter(PursuitResult, GreaterOrEqual, 3),
            filter(Fine, GreaterOrEqual, 2500)
        ]
    );
    assert_eq!(
        by(TWO_ROADBLOCKS).filters,
        [filter(PursuitResult, GreaterOrEqual, 3)]
    );
    assert_eq!(
        all.iter().map(|c| c.roadblocks).collect::<Vec<_>>(),
        all.iter()
            .map(|c| (c.objective == TWO_ROADBLOCKS).then_some(2))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        all.iter().map(|c| c.gates.len()).collect::<Vec<_>>(),
        all.iter()
            .map(|c| usize::from(matches!(c.objective, ONE_THOUSAND_FINES | FINE_CHASE_2500)))
            .collect::<Vec<_>>()
    );
    for c in &all {
        // Every reporter and gate depends on its own objective being active.
        assert!(c.enabled.facts().any(|f| f == Fact::Active(c.objective)));
        for gate in &c.gates {
            assert!(gate.facts().any(|f| f == Fact::Active(c.objective)));
        }
        assert_eq!(c.categories.len(), 1, "{}", c.objective);
    }
    // The pursuit details are one category, the same for all four.
    assert!(all.windows(2).all(|w| w[0].categories == w[1].categories));
    // The chase objectives also wait for their invitation's read, the
    // first objective does not.
    assert_eq!(by(ONE_THOUSAND_FINES).enabled.facts().count(), 1);
    for id in [TWO_MINUTE_CHASE, FINE_CHASE_2500, TWO_ROADBLOCKS] {
        assert!(
            by(id)
                .enabled
                .facts()
                .any(|f| matches!(f, Fact::MessageRead { .. })),
            "{id}"
        );
    }
    // Escape code 3 / bust code <= 2 against the official episodes.
    let scores = |result: i32, fine: i32, time: i32| {
        move |tag: ScoreTag| match tag {
            PursuitResult => Some(result),
            Fine => Some(fine),
            Time => Some(time),
            Position => None,
        }
    };
    assert!(by(ONE_THOUSAND_FINES).passes(scores(3, 810, 29)));
    assert!(!by(ONE_THOUSAND_FINES).passes(scores(3, 310, 29)));
    // The first objective counts a busted pursuit's fine too.
    assert!(by(ONE_THOUSAND_FINES).passes(scores(1, 1200, 29)));
    assert!(by(TWO_MINUTE_CHASE).passes(scores(3, 2340, 169)));
    assert!(!by(TWO_MINUTE_CHASE).passes(scores(3, 2340, 119)));
    assert!(!by(FINE_CHASE_2500).passes(scores(1, 2590, 120)));
    assert!(by(FINE_CHASE_2500).passes(scores(3, 23040, 1365)));
    assert!(by(TWO_ROADBLOCKS).passes(scores(3, 8470, 298)));
    assert!(!by(TWO_ROADBLOCKS).passes(|_| None));

    // A timer objective and an event-result objective are not pursuit
    // objectives.
    for other in [OUTLAW01_OBJ01_DELAY, OUTLAW02_TIME_TRIAL] {
        assert!(
            index.pursuit_completions(&BTreeSet::from([other])).is_err(),
            "{other}"
        );
    }
    assert!(index.pursuit_completions(&BTreeSet::new()).is_err());
    assert!(index.pursuit_completions(&BTreeSet::from([1])).is_err());
}

const OUTLAW01: &str = "gameplay/progression/missionchapters/outlaw01";
const OUTLAW02: &str = "gameplay/progression/missionchapters/outlaw02";
const OUTLAW02_DRIFT_TRIAL: u64 = 2_866_680_567_972_885_865;

/// The rest of the outlaw01/outlaw02 chapter wiring the installed content
/// gives (gated on `AFTERHOURS_GAME_DIR`), with the official spacing of each
/// timer (objectives.tsv: completion of the objective before -> completion
/// of the delay): outlaw01 Obj02 Delay 476.894 -> 537.192 s (60.3), Obj03
/// Delay 993.081 -> 1053.083 (60.0); outlaw02 Obj01 Delay 458.784 ->
/// 578.785 (120.0), Obj02 Delay 2760.577 -> 2822.779 (62.2, see the note),
/// Obj05 Delay 3041.280 -> 3101.280 (60.0), FMV Delay 473.395 -> 503.393
/// (30.0). outlaw01 Obj01 Delay (5 s after the career start) is not indexed
/// in a decode.
#[test]
fn installed_outlaw_chapter_timers_and_event_objectives() {
    use crate::progression::delays::Delay;
    use std::time::Duration;
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    let delay = |objective, seconds| Delay {
        objective,
        duration: Duration::from_secs(seconds),
    };
    let outlaw01 = [
        (OUTLAW01_OBJ01_DELAY, 5),
        (2_748_999_098_179_995_301, 60),
        (2_795_448_027_163_298_105, 60),
    ];
    let outlaw02 = [
        (2_838_802_512_618_236_442, 120),
        (2_478_344_332_022_739_250, 60),
        (2_698_846_870_108_984_457, 60),
        (2_637_919_909_798_882_945, 30),
    ];
    for (chapter, rows) in [(OUTLAW01, &outlaw01[..]), (OUTLAW02, &outlaw02[..])] {
        let mut expected: Vec<_> = rows.iter().map(|&(o, s)| delay(o, s)).collect();
        expected.sort_by_key(|d| d.objective);
        let ids = rows.iter().map(|r| r.0).collect();
        assert_eq!(index.objective_delays(chapter, &ids).unwrap(), expected);
    }
    // FMVGate: 180 s behind StyleFMV01's completion (FMV lane reader).
    let gated = index
        .objective_gated_delays(&BTreeSet::from([2_703_073_839_509_526_730]))
        .unwrap();
    assert_eq!(gated.len(), 1);
    assert_eq!(gated[0].duration, Duration::from_secs(180));
    // The TT020_nar time trial completes on any reported result of its
    // details (direct reporter #61); the drift trial on position 1 (#75).
    let results = index
        .objective_results(&BTreeSet::from([OUTLAW02_TIME_TRIAL]))
        .unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].requirement, None);
    let drift = index
        .pursuit_completions(&BTreeSet::from([OUTLAW02_DRIFT_TRIAL]))
        .unwrap();
    assert_eq!(
        drift[0].filters,
        [filter(ScoreTag::Position, Compare::Equal, 1)]
    );
    assert!((drift[0].gates.is_empty(), drift[0].roadblocks) == (true, None));
    assert_ne!(drift[0].categories, results[0].categories);
}
