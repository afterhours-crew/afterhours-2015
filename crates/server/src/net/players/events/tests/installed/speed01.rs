// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Speed 01's circuit (#409, gap 3) through the session's result report:
//! a won `circuitrace_005_nar` completes Obj1 and sends the won feedback of
//! restrictor #149 that the total REP selects, with that completion, from
//! the server's own lists (`chapters::speed01`: its story event pair and its
//! won feedback restrictor).
//!
//! READ, installed (`missionchapters/speed01`): reporter #176's result goes
//! straight to Obj1's Complete; filter #193 (position == 1) on the same
//! result, CompareInt #88 (total REP against 100,000) and the context
//! CompareBool #83 set Bool #71 (`..._won_highrep_01`, at or above) or Bool
//! #70 (`..._won_lowrep_01`, below).
//! OBSERVED, official spike-easy: the high-REP member (flat 278) in the
//! circuit's result row at 541.929 s with Obj1's completion calls, at REP
//! level 7.
//! CONSTRUCTED: the test catalog holds objective 30, not the installed one,
//! so the installed completion rule and the restrictor's reporter enable
//! are re-homed on objective 30, as the Style 01 and trial position tests
//! do; the REP total is set in the test account.
use super::*;
use crate::net::items::story::Action;
use nfs_content::progression::conditions::{Condition, Fact};
use nfs_storage::{InventoryRepository, Timestamp, tables::Value};

const OBJ1: u64 = 2_740_464_867_844_456_122;

/// The test tables with the REP store's columns.
fn tables() -> crate::persistent::Catalog {
    let mut definition = crate::progression::tests::table_definition();
    for table in definition["tables"].as_array_mut().unwrap() {
        if table["name"] == "RepValuesTable" {
            table["columns"] = serde_json::json!(
                [
                    "RepScore",
                    "RepLevel",
                    "BuildScore",
                    "CrewScore",
                    "OutlawScore",
                    "SpeedScore",
                    "StyleScore",
                ]
                .into_iter()
                .map(|name| serde_json::json!({
                    "name": name, "key": crate::persistent::key(name),
                    "value_type": "int", "default": "0"
                }))
                .collect::<Vec<_>>()
            );
        }
    }
    crate::persistent::Catalog::from_json(&definition).unwrap()
}

/// The test catalog with objective 30 active and completing as `rule`
/// does, `messages` as its phone content and `rep` as the total REP.
fn story(
    rule: nfs_content::progression::results::Completion,
    messages: crate::messages::Content,
    rep: i32,
) -> (
    Arc<crate::progression::Content>,
    Arc<crate::persistent::Loaded>,
) {
    let mut progression =
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_objective_results(vec![nfs_content::progression::results::Completion {
                objective: 30,
                enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
                ..rule
            }])
            .unwrap();
    progression.messages = Some(Arc::new(messages));
    let progression = Arc::new(progression);
    let (repository, account, _) = crate::progression::tests::local();
    let tables = tables();
    let policy = progression.catalog.story_policy(progression.settings);
    for objective in [10, 20] {
        let before = repository.snapshot(account).unwrap();
        let nfs_services::story::Prepared::Mutation(batch) = policy
            .complete(
                &before,
                before.generation,
                policy.next_operation(&before).unwrap(),
                objective,
                vec![],
            )
            .unwrap()
        else {
            panic!("new completion");
        };
        repository.apply(account, &batch, Timestamp(3)).unwrap();
    }
    // The REP store's one row, written directly (the account has none yet).
    let snapshot = repository.snapshot(account).unwrap();
    let key = crate::persistent::key("RepValuesTable");
    let row: std::collections::BTreeMap<u32, Value> = [
        "RepScore",
        "RepLevel",
        "BuildScore",
        "CrewScore",
        "OutlawScore",
        "SpeedScore",
        "StyleScore",
    ]
    .into_iter()
    .map(|name| {
        let value = if name == "RepScore" { rep } else { 0 };
        (crate::persistent::key(name), Value::Int(value))
    })
    .collect();
    repository
        .apply(
            account,
            &nfs_storage::Batch {
                id: 900 + snapshot.generation,
                expected_generation: snapshot.generation,
                ops: vec![nfs_storage::Op::SetTable(
                    key,
                    nfs_storage::tables::Table {
                        rows: std::collections::BTreeMap::from([(0, row)]),
                    },
                )],
            },
            Timestamp(5),
        )
        .unwrap();
    let loaded = Arc::new(tables.view(&repository.snapshot(account).unwrap()).unwrap());
    (progression, loaded)
}

/// A won circuit below and at the threshold: one completion of the
/// circuit's objective carrying the low-REP and the high-REP member.
#[test]
fn a_won_speed01_circuit_sends_the_won_feedback_its_rep_selects_with_the_completion() {
    let Some(mut installed) = installed() else {
        return;
    };
    let speed01 = crate::messages::chapters::speed01::CHAPTER;
    let Some(&(id, objective)) = speed01
        .story_events
        .iter()
        .find(|(event, _)| event.ends_with("/circuitrace_005_nar"))
    else {
        panic!("speed01 prepares no circuitrace_005_nar")
    };
    assert_eq!(objective, OBJ1);
    let [(chapter, members, delay)] = speed01.won_feedback else {
        panic!(
            "one speed01 won feedback restrictor: {:?}",
            speed01.won_feedback
        )
    };
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let world = world(&mut installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    let rule = installed
        .index
        .objective_results(&BTreeSet::from([objective]))
        .unwrap()
        .remove(0);
    assert!(rule.requirement.is_none());
    assert!(rule.categories.is_subset(&content.event().categories));
    let [delay] = installed
        .index
        .objective_delays(chapter, &BTreeSet::from([*delay]))
        .unwrap()[..]
    else {
        panic!("one delay")
    };
    let mut plan = installed
        .index
        .won_feedback_messages(*members, delay)
        .unwrap();
    for won in &mut plan.won {
        won.enabled = Condition::all(&[Fact::Active(30)]).unwrap();
    }
    let [below, above] = [plan.won[0].hash, plan.won[1].hash];
    let threshold = plan.threshold;
    assert_eq!(threshold, 100_000);
    let messages = crate::messages::Content::prepare(&mut installed.index)
        .unwrap()
        .with_won_feedback(vec![plan])
        .unwrap();
    for (rep, hash) in [(threshold - 1, below), (threshold, above)] {
        let (progression, loaded) = story(rule.clone(), messages.clone(), rep);
        let (mut h, run, now, frame, _) = drive_to_intro_end(&world, Arc::new(content.clone()));
        h.listener.progression = Some(progression);
        h.listener.persistent = Some(loaded);
        let run =
            drive_from_countdown_at(h, run, now, frame, &mut |_: &mut Harness, _: u64| {}, SPEED);
        assert_eq!(run.position, Some(1), "{id}");
        let story: Vec<_> = run
            .story
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    Action::Complete { .. }
                        | Action::CompleteWithFeedback { .. }
                        | Action::Message { .. }
                )
            })
            .collect();
        assert!(
            matches!(
                story.as_slice(),
                [Action::CompleteWithFeedback { objective: 30, hash: h, manager: crate::messages::Manager::Normal }] if *h == hash
            ),
            "{id}: REP {rep}: {:?}",
            run.story
        );
    }
}
