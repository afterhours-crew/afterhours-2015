// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_world::replication::{Initial, Update, entity};

const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/police/patrol-after-an-arrest.feature"
));

fn close_fine_display() -> (PlayerListener, u16, u16, u64) {
    let (mut listener, _, cop, busted) = busted_in_the_world_loop();
    let sequence = listener.pursuit.session.as_ref().unwrap().1.ids[&Ghost::BustedSequence];
    let key = listener
        .traffic_population
        .as_ref()
        .unwrap()
        .cop_key(cop)
        .unwrap();
    let actor = listener
        .players
        .ai_ids(HOST_SELECTOR as u8, 100, key)
        .unwrap()
        .actor;
    let Update::Actor(state) = &listener.players.objects().get(actor).unwrap().current else {
        panic!("missing officer's actor");
    };
    let [handbrake] = state.references_a.as_deref().unwrap() else {
        panic!("expected the officer's handbrake")
    };
    let handbrake = *handbrake;
    for t in (busted + 50..=busted + 12_500).step_by(50) {
        assert!(
            matches!(cop_goals(&listener, cop).as_slice(), [Initial::ScriptedInputGoal(g)]
            if g.handbrake == 1.0f32.to_bits())
        );
        listener.outbound.entries.clear();
        listener.advance_pursuit(t).unwrap();
        let closed = listener.outbound.entries.iter().any(|(section, _)| section.records.iter().any(|r| {
            r.id == sequence && matches!(&r.update, Update::Entity { fields, .. }
                if matches!(&fields[2], Some(entity::Update::PursuitResult(result)) if result.tag == Some(4)))
        }));
        if closed {
            return (listener, cop, handbrake, t);
        }
    }
    panic!("fine display did not close");
}

// Executes: PUR-BST-SEQ-005
// Spec: PUR-BST-SEQ-005
#[test]
fn executes_pur_bst_seq_005() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-BST-SEQ-005",
        &[
            "Given the arresting officer is holding the police car stationary",
            "When the server closes the fine display",
            "Then it releases the officer's handbrake in that update",
        ],
        || {
            let (listener, _, handbrake, _) = close_fine_display();
            assert!(
                listener
                    .outbound
                    .entries
                    .iter()
                    .any(|(section, _)| section.deleted.contains(&handbrake)),
                "officer's handbrake was still published when the fine display closed"
            );
            assert!(listener.players.objects().get(handbrake).is_none());
        },
    );
}

// Executes: PUR-BST-SEQ-004
// Spec: PUR-BST-SEQ-004
#[test]
fn executes_pur_bst_seq_004() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-BST-SEQ-004",
        &[
            "Given the fine display has closed and the driver has yet to finish the results",
            "When a tenth of a second has passed",
            "Then the officer is patrolling and looking for other offences",
        ],
        || {
            let (mut listener, cop, _, when) = close_fine_display();
            for t in [when + 50, when + 100] {
                listener.outbound.entries.clear();
                listener.advance_pursuit(t).unwrap();
            }
            let live = &listener.pursuit.session.as_ref().unwrap().1;
            assert!(live.ids.contains_key(&Ghost::BustedSequence));
            assert!(matches!(cop_goals(&listener, cop).as_slice(),
            [Initial::WanderGoal(_), Initial::LookForLawbreakersGoal(goal)] if goal.flag));
        },
    );
}
