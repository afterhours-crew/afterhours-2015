// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::feature_steps as steps;
use nfs_world::replication::{Initial, Update};

// Executes: EVT-FIN-001
// Spec: EVT-FIN-001
#[test]
fn executes_evt_fin_001() {
    let mut h = started();
    let mut transition = None;
    let mut goals = Vec::new();
    steps::run(
        include_str!("../../../../../../../specs/events/finish-results-outro.feature"),
        "EVT-FIN-001",
        || (),
        |_, kind, step| {
            match (kind, step) {
                (
                    "Given",
                    "the active road race defines driving and speed-limit instructions for its outro",
                ) => {
                    h.content = Arc::new(fixture::wander_content());
                    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
                    h.run(6_000, vec![h.checkpoint(6, 30.)]);
                }
                ("When", "the player finishes the race and the results sequence begins") => {
                    transition = Some(h.run(7_000, vec![h.checkpoint(7, 60.)]));
                }
                (
                    "Then",
                    "the player's car receives both instructions with the speed limit defined by the outro",
                ) => {
                    let frame = transition.take().unwrap();
                    let records: Vec<_> = frame
                        .sections
                        .iter()
                        .chain(frame.entries.iter().map(|e| &e.0))
                        .flat_map(|s| &s.records)
                        .collect();
                    let wander = records
                        .iter()
                        .find(|r| matches!(r.initial, Some(Initial::WanderGoal(_))))
                        .unwrap();
                    let speed = records.iter().find(|r| matches!(&r.initial, Some(Initial::SpeedLimitGoal(s)) if s.limit == 25f32.to_bits())).unwrap();
                    goals = vec![wander.id, speed.id];
                    assert!(records.iter().any(|r| r.id == h.actor() && matches!(&r.update, Update::Actor(a) if a.flag_a == Some(true) && a.references_a.as_deref() == Some(goals.as_slice()))));
                }
                ("When", "the outro ends") => {
                    let outro = h.race().sequence.unwrap().1;
                    h.run(8_000, vec![logic(OUTRO_READY, outro)]);
                    transition = Some(h.run(8_100, vec![h.completed(outro)]));
                }
                ("Then", "the car is released from both instructions") => {
                    let frame = transition.take().unwrap();
                    assert!(goals.iter().all(|id| frame.deleted().contains(id)));
                    let released = frame.sections.iter().chain(frame.entries.iter().map(|e| &e.0)).flat_map(|s| &s.records).any(|r| {
                    r.id == h.actor() && matches!(&r.update, Update::Actor(a) if a.flag_a == Some(false) && a.references_a.as_deref() == Some(&[]))
                });
                    assert!(released && h.race().goals.is_empty());
                }
                _ => return false,
            }
            true
        },
    );
}
