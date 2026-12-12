// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Build 03's two race legs through the session's result report (#409 lane
//! dualrace2): the narrative Sprint 037, finished while the combined
//! objective is open, queues the save of its own leg with Amy's "either leg
//! saved" message (flat 116); the ordinary Sprint 037 queues nothing; with
//! the objective closed nothing is queued. The narrative Touge 010 reports
//! through the same path; this harness does not drive a touge course (its
//! crossings are not modelled), so its leg is checked through the rule
//! (`progression::dual`) and the installed categories instead.
//!
//! OBSERVED, official Amy Medium flow 21 (`r37/build03-lane/dual-drive.json`):
//! narrative Sprint 037 P1 (event 0xc120f490) with 116 added in its wall
//! result frame; narrative Touge 010 P1 (0xeaa7edb1); the combined objective
//! one telemetry second later.
//! READ: the installed rule (`persisterdualevent` instance #4: legs, gate,
//! sender #66).
//! CONSTRUCTED: the test catalog holds objective 30 and Ints 42 and
//! u64::MAX, so the installed rule is re-homed on them (gate: objective 30
//! active), as the Gymkhana test does. Crossings are constructed.
use super::*;
use crate::net::items::story::Action;
use nfs_content::progression::conditions::{Condition, Fact};

const SPRINT_NAR: &str = "gameplay/gamemodes/sprint_race_037_nar";
const SPRINT: &str = "gameplay/gamemodes/sprint_race_037";

/// The saves the legs are reported against: objective 30 active (10 and 20
/// completed), and objective 30 not yet reached.
fn saves(progression: &crate::progression::Content) -> [Arc<crate::persistent::Loaded>; 2] {
    use nfs_storage::{InventoryRepository, Timestamp};
    let (repository, account, closed) = crate::progression::tests::local();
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
    let tables = crate::progression::tests::tables();
    [
        Arc::new(tables.view(&repository.snapshot(account).unwrap()).unwrap()),
        Arc::new(tables.view(&closed).unwrap()),
    ]
}

// Spec: STY-B3D-001
// Spec: STY-B3D-003
// Spec: STY-B3D-007
#[test]
fn the_narrative_sprint_reported_while_open_queues_its_leg_save_with_116() {
    let Some(mut installed) = installed() else {
        return;
    };
    let objective = crate::messages::chapters::build03::OBJ03;
    let mut rule = installed
        .index
        .dual_results(&BTreeSet::from([objective]))
        .unwrap()
        .remove(0);
    let saved_message = rule.saved_message;
    rule.objective = 30;
    rule.enabled = Condition::all(&[Fact::Active(30)]).unwrap();
    rule.legs[0].integer = 42;
    rule.legs[1].integer = u64::MAX;
    let prepared = installed.prepare(&[SPRINT_NAR, SPRINT]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let messages = crate::messages::Content::prepare(&mut installed.index).unwrap();
    let manager = messages.manager(saved_message.1).expect("116's manager");
    let mut progression =
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_dual_results(vec![rule])
            .unwrap();
    progression.messages = Some(Arc::new(messages));
    let progression = Arc::new(progression);
    let [open, closed] = saves(&progression);
    let legs = |story: &[Action]| -> Vec<Action> {
        story
            .iter()
            .filter(|a| matches!(a, Action::SaveLeg { .. }))
            .cloned()
            .collect()
    };
    for (id, loaded, expected) in [
        (SPRINT_NAR, open.clone(), Some(42)),
        (SPRINT, open, None),
        (SPRINT_NAR, closed, None),
    ] {
        let content = prepared
            .contents()
            .find(|c| c.event().game_mode_id == id)
            .unwrap()
            .clone();
        let (mut h, run, now, frame, _) = drive_to_intro_end(&world, Arc::new(content));
        h.listener.progression = Some(progression.clone());
        h.listener.persistent = Some(loaded);
        let run = drive_from_countdown(h, run, now, frame, &mut |_, _| {});
        assert!(run.position.is_some(), "{id}: a reported result");
        let expected: Vec<Action> = expected
            .map(|integer| Action::SaveLeg {
                objective: 30,
                integer,
                saved_message: Some((saved_message.0, manager)),
            })
            .into_iter()
            .collect();
        assert_eq!(legs(&run.story), expected, "{id}: {:?}", run.story);
        // A leg completes nothing by itself: the objective is the timer's.
        assert!(
            !run.story.iter().any(|a| a.completed_objective().is_some()),
            "{id}: {:?}",
            run.story
        );
    }
}
