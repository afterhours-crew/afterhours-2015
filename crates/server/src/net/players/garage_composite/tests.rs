// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_content::messages::{Catalog, Managers, Message, out_driving::OutDriving};
use nfs_world::{
    logic::EntityRef,
    replication::{entity::creation::Asset, players::Players},
    scoring::event_sync::Binding,
    sequences::Completed,
};

const HASH: u32 = 71;
const OBJECTIVE: u64 = 30;

fn messages(senders: Vec<OutDriving>) -> crate::messages::Content {
    crate::messages::Content {
        catalog: Catalog::new(
            3,
            vec![(
                ("constructed/invitation".into(), 0),
                Message {
                    name: "constructed/invitation".into(),
                    hash: HASH,
                    flat: 10,
                    persisted: true,
                },
            )],
        )
        .unwrap(),
        managers: Managers {
            scene_key: 909,
            normal: 3,
            underground: 4,
        },
        licensed: vec![],
        active: vec![],
        power: vec![],
        result: vec![],
        unlocks: None,
        unrestored: Default::default(),
        chapters: Default::default(),
        reminders: vec![],
        out_driving: senders,
    }
}
fn sender() -> OutDriving {
    OutDriving {
        objective: OBJECTIVE,
        seconds: 30.,
        hash: HASH,
        manager: 3,
    }
}

/// The mission's `Enabled` (build01 `syncedand #6`): the invitation read on
/// its own manager and the objective active, nothing else.
#[test]
fn the_composite_gate_is_the_invitation_read_and_its_objective_active() {
    let content = messages(vec![sender()]);
    let read = |manager: Manager, hash: u32| manager == Manager::Normal && hash == HASH;
    assert_eq!(enabled(&content, OBJECTIVE, |_| Some(true), read), Ok(true));
    // Unread, read on the other manager, or another message read.
    assert_eq!(
        enabled(&content, OBJECTIVE, |_| Some(true), |_, _| false),
        Ok(false)
    );
    assert_eq!(
        enabled(
            &content,
            OBJECTIVE,
            |_| Some(true),
            |m, _| m == Manager::Underground
        ),
        Ok(false)
    );
    assert_eq!(
        enabled(&content, OBJECTIVE, |_| Some(true), |_, h| h != HASH),
        Ok(false)
    );
    // Not active (or completed) closes the gate even with the read.
    assert_eq!(
        enabled(&content, OBJECTIVE, |_| Some(false), read),
        Ok(false)
    );
    assert_eq!(
        enabled(&content, OBJECTIVE, |_| None, read),
        Err(replication::Error::UnknownObject)
    );
    // Exactly one invitation names the mission's objective.
    assert_eq!(
        enabled(&content, OBJECTIVE + 1, |_| Some(true), read),
        Err(replication::Error::Shape)
    );
    let two = messages(vec![
        sender(),
        OutDriving {
            hash: HASH + 1,
            ..sender()
        },
    ]);
    assert_eq!(
        enabled(&two, OBJECTIVE, |_| Some(true), read),
        Err(replication::Error::Shape)
    );
    let foreign = messages(vec![OutDriving {
        manager: 9,
        ..sender()
    }]);
    assert_eq!(
        enabled(&foreign, OBJECTIVE, |_| Some(true), read),
        Err(replication::Error::Shape)
    );
}

fn parent_of(players: &Players, asset: Asset, participant: u16) -> u16 {
    let found: Vec<_> = players
        .objects()
        .iter()
        .filter_map(|(id, o)| match &o.initial {
            replication::Initial::Entity { prefix, fields }
                if prefix.asset == asset
                    && matches!(fields.first(), Some(replication::entity::Initial::Root { reference, .. }) if *reference == participant) =>
            {
                Some(id)
            }
            _ => None,
        })
        .collect();
    let [id] = found.as_slice() else {
        panic!("one parent of {participant}");
    };
    *id
}

/// A constructed composite whose completion is the main-root binding
/// (entity 64, event 21758796).
fn constructed(
    objective: u64,
    sequence: crate::sequence_content::authored::Authored,
    parent: Asset,
) -> composite::Content {
    composite::Content::for_test(
        nfs_content::prologue::composite::Composite {
            objective,
            sequence: nfs_content::prologue::movies::Sequence {
                blueprint: "test".into(),
                reference: nfs_content::scoring::events::Identity {
                    asset: "test".into(),
                    index: 1,
                    instances: vec![],
                },
                state: (7, 2),
            },
            completion: Binding {
                entity: 64,
                event: 21_758_796,
                node: 2667,
            },
        },
        sequence,
        parent,
    )
}

/// The mission and the invitation that enables it are attached together:
/// a composite without its main objective's out-driving invitation is
/// refused (E1288 story-save 5.7.5).
#[test]
fn the_composite_attaches_only_with_its_main_objective_invitation() {
    let (_, sequence, _, _) = crate::sequence_content::authored::tests::fixture();
    let parent = Asset {
        bundle: 4,
        type_id: 8,
        local_index: 0,
    };
    let base =
        crate::progression::Content::from_json(&crate::progression::tests::combined()).unwrap();
    let composite = |objective| constructed(objective, sequence.clone(), parent);
    assert!(
        base.clone()
            .with_garage_composite(composite(OBJECTIVE))
            .is_err()
    );
    assert!(
        base.clone()
            .with_messages(messages(vec![]))
            .with_garage_composite(composite(OBJECTIVE))
            .is_err()
    );
    // An unknown objective, or a prologue (intro branch) one.
    for objective in [999_999, 20] {
        let other = OutDriving {
            objective,
            ..sender()
        };
        assert!(
            base.clone()
                .with_messages(messages(vec![other]))
                .with_garage_composite(composite(objective))
                .is_err()
        );
    }
    let attached = base
        .with_messages(messages(vec![sender()]))
        .with_garage_composite(composite(OBJECTIVE))
        .unwrap();
    assert_eq!(
        attached
            .garage_composite
            .as_ref()
            .map(|c| c.0.data.objective),
        Some(OBJECTIVE)
    );
}

/// E1288 research round 4, build01 composite: the main-root EventSync
/// (entity 64, event 21758796 on the main progression ghost) completes the
/// objective only after the selected composite played and its native
/// completion was acknowledged; without a composite it is only recognized
/// (and refused by the frame with a WARN), never claimed.
#[test]
fn the_main_root_completion_needs_a_played_composite_and_is_claimed_once() {
    let (mut players, sequence, a, b) = crate::sequence_content::authored::tests::fixture();
    let parent = Asset {
        bundle: 4,
        type_id: 8,
        local_index: 0,
    };
    let content = constructed(17, sequence, parent);
    let root_a = parent_of(&players, parent, a.participant);
    let root_b = parent_of(&players, parent, b.participant);
    let signal = |ghost, entity, event, player| nfs_world::logic::Message::Reached {
        event,
        target: EntityRef { ghost, entity },
        player,
    };
    let completion = signal(root_a, 64, 21_758_796, 0);
    assert!(is_completion(&content, &players, &completion));
    assert!(is_completion(
        &content,
        &players,
        &signal(root_b, 64, 21_758_796, 1)
    ));
    for other in [
        signal(root_a, 63, 21_758_796, 0),
        signal(root_a, 64, 21_758_797, 0),
        signal(8000, 64, 21_758_796, 0),
    ] {
        assert!(!is_completion(&content, &players, &other));
    }
    // No composite: nothing claims the signal.
    let mut composites = Composites::new();
    let mut calls = vec![];
    assert_eq!(
        finale::signal_with(
            Some(&content),
            &mut composites,
            &players,
            a.persona,
            &completion,
            &mut calls,
        ),
        Ok(false)
    );
    assert!(calls.is_empty());
    // A played composite: the signal alone, before the native completion,
    // claims nothing; after it, exactly once.
    let (mut active, record) = composite::Active::start(&content, &mut players, a, 5.).unwrap();
    assert!(!is_completion(
        &content,
        &players,
        &signal(record.id, 64, 21_758_796, 0)
    ));
    assert_eq!(active.completion(&players, &completion).unwrap(), None);
    // The other participant's signal is not this composite's.
    assert_eq!(
        active
            .completion(&players, &signal(root_b, 64, 21_758_796, 1))
            .unwrap(),
        None
    );
    let ack = Completed {
        sequence: record.id,
        participant: a.participant,
    };
    assert!(active.completed(&mut players, ack).is_err());
    assert!(
        active
            .signal(&content, &players, &signal(record.id, 1, 37, 0))
            .unwrap()
            .is_some()
    );
    assert_eq!(
        active.completed(&mut players, ack).unwrap(),
        Some(record.id)
    );
    assert_eq!(active.pending_completion(), Some(17));
    assert_eq!(active.pending_completion(), None);
    assert_eq!(active.completion(&players, &completion).unwrap(), None);
}
