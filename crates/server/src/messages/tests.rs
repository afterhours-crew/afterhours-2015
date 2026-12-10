// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::event_logic::tests::{GAMEPLAY, world};
use nfs_content::messages::Message;
use nfs_services::messages::Row;

const REMINDER: u32 = 1_422_063_331;
const PREORDER: u32 = 985_423_157;

fn content() -> Content {
    let message = |name: &str, hash, flat| {
        (
            (name.to_string(), 0),
            Message {
                name: name.into(),
                hash,
                flat,
                persisted: true,
            },
        )
    };
    let catalog = Catalog::new(
        3,
        vec![
            message("reminder", REMINDER, 969),
            message("preorderclaimparts", PREORDER, 205),
        ],
    )
    .unwrap();
    let managers = Managers {
        scene_key: GAMEPLAY,
        normal: 3,
        underground: 4,
    };
    let licensed = vec![
        Content::licensed_from(
            &catalog,
            &managers,
            LicensedMessage {
                accept: 23_126_408,
                objective: 41,
                hash: PREORDER,
                manager: 4,
            },
        )
        .unwrap(),
    ];
    Content {
        catalog,
        managers,
        licensed,
        active: vec![],
        power: vec![],
        result: vec![],
        unlocks: None,
        unrestored: Default::default(),
        chapters: Default::default(),
        reminders: vec![],
        out_driving: vec![],
        result_latches: vec![],
        won_feedback: vec![],
        result_forks: vec![],
    }
}

fn calls(rpcs: Vec<HostRpc>) -> Vec<(u16, u32, Option<u16>)> {
    rpcs.into_iter()
        .map(|rpc| {
            let HostRpc::GameMode(call) = rpc else {
                panic!("game mode call")
            };
            let flat = match call.arguments {
                Arguments::Message { flat, .. } => Some(flat),
                _ => None,
            };
            (call.selector, call.method, flat)
        })
        .collect()
}

#[test]
fn each_manager_restores_its_rows_before_its_initiation() {
    let content = content();
    let (players, _, _) = world();
    let world = players.objects();
    let (_, normal) = world.scene_endpoint(GAMEPLAY, 3).unwrap();
    let (_, underground) = world.scene_endpoint(GAMEPLAY, 4).unwrap();
    let row = |hash| Row {
        index: 0,
        hash,
        read: false,
    };
    // E912 32.336 s: s106 restores, s106 m1, s107 restore, s107 m1.
    assert_eq!(
        calls(
            content
                .session_start(world, &[row(REMINDER)], &[row(PREORDER)], &[])
                .unwrap()
        ),
        [
            (normal, RESTORED, Some(969)),
            (normal, INITIATED, None),
            (underground, RESTORED, Some(205)),
            (underground, INITIATED, None),
        ]
    );
    // A fresh account (E1026 36.220 s): the two initiations only; a row of
    // a message that is not installed is skipped.
    assert_eq!(
        calls(content.session_start(world, &[row(7)], &[], &[]).unwrap()),
        [(normal, INITIATED, None), (underground, INITIATED, None)]
    );
    // E1026 1247.925 s: the licensed message is announced on its manager.
    assert_eq!(
        calls(vec![
            content
                .added(world, Manager::Underground, PREORDER)
                .unwrap()
        ]),
        [(underground, ADDED, Some(205))]
    );
}

#[test]
fn a_licensed_message_names_an_installed_message_on_a_known_manager() {
    let content = content();
    assert_eq!(
        content.licensed(23_126_408),
        Some(Licensed {
            accept: 23_126_408,
            objective: 41,
            hash: PREORDER,
            manager: Manager::Underground,
        })
    );
    assert_eq!(content.licensed(23_126_409), None);
    let licensed = |hash, manager| {
        Content::licensed_from(
            &content.catalog,
            &content.managers,
            LicensedMessage {
                accept: 1,
                objective: 41,
                hash,
                manager,
            },
        )
    };
    assert_eq!(licensed(REMINDER, 3).unwrap().manager, Manager::Normal);
    assert!(licensed(PREORDER, 5).is_err());
    assert!(licensed(7, 4).is_err());
    assert_eq!(Manager::Underground.table(), "UgStaticMessages");
    assert_eq!(Manager::Normal.table(), "StaticMessage");
}

// Spec: SAV-RST-001 (partly: saved messages are restored using constructed messages, without the Amy career or its other rewards)
#[test]
fn restored_messages_keep_their_read_flags_and_new_announcements_are_unread() {
    let content = content();
    let (players, _, _) = world();
    let row = |hash, read| Row {
        index: 0,
        hash,
        read,
    };
    let mut restored = content
        .session_start(
            players.objects(),
            &[row(REMINDER, true)],
            &[row(PREORDER, false)],
            &[],
        )
        .unwrap();
    restored.push(
        content
            .added(players.objects(), Manager::Normal, REMINDER)
            .unwrap(),
    );
    let flags: Vec<_> = restored
        .iter()
        .filter_map(|rpc| {
            if let HostRpc::GameMode(call) = rpc
                && let Arguments::Message { flag, .. } = call.arguments
            {
                Some((call.method, flag))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(flags, [(RESTORED, true), (RESTORED, false), (ADDED, false)]);
}

#[test]
fn the_official_thirty_one_bit_read_is_a_read_of_the_normal_manager() {
    use nfs_world::bits::BitWriter;
    // E1288 story-save 2.1: 52/52 official reads carry 31 argument bits on
    // the wire, the 26 meaningful bits followed by `10000` (verify census
    // key (106, 3, 31); career decode 923.634 s, E1026 287.617 s).
    let content = content();
    let (players, _, _) = world();
    let world = players.objects();
    let (scene, selector) = world.scene_endpoint(GAMEPLAY, 3).unwrap();
    let mut payload = BitWriter::new();
    payload
        .put(selector.into(), 9)
        .put(3, 32)
        .put(0b10, 2)
        .put(3, 11)
        .put(969, 12)
        .put(1, 1)
        .put(0b10000, 5)
        .align();
    let mut body = BitWriter::new();
    body.put(0, 32)
        .put(0, 32)
        .put(2, 8)
        .put(scene.into(), 13)
        .put(42, 13)
        .put(payload.bytes().len() as u64, 9)
        .put_span(payload.span());
    assert_eq!(
        content.read(world, body.span(), |p| p == 42).unwrap(),
        Some((REMINDER, 42, Manager::Normal, true))
    );
}

#[test]
fn read_reports_preserve_both_flag_values_and_require_the_owned_participant() {
    use nfs_world::bits::BitWriter;
    let content = content();
    let (players, _, _) = world();
    let world = players.objects();
    let (scene, selector) = world.scene_endpoint(GAMEPLAY, 3).unwrap();
    for read in [false, true] {
        // Construct a client RPC independently of the host message writer.
        let mut payload = BitWriter::new();
        payload
            .put(selector.into(), 9)
            .put(3, 32)
            .put(2, 2)
            .put(3, 11)
            .put(969, 12)
            .put(u64::from(read), 1)
            .align();
        let mut body = BitWriter::new();
        body.put(0, 32)
            .put(0, 32)
            .put(2, 8)
            .put(scene.into(), 13)
            .put(42, 13)
            .put(payload.bytes().len() as u64, 9)
            .put_span(payload.span());
        assert_eq!(
            content.read(world, body.span(), |p| p == 42).unwrap(),
            Some((REMINDER, 42, Manager::Normal, read))
        );
        assert!(content.read(world, body.span(), |_| false).is_err());
    }
}

/// Held story timers stay out of the runtime list until the session
/// sends the invitations their objectives' activation carries; the startup
/// (`cli.rs`) runs exactly `runtime_story_delays`, which is `STORY_DELAYS`.
#[test]
fn held_story_delays_are_not_run() {
    let runtime: Vec<_> = runtime_story_delays().collect();
    assert_eq!(runtime, STORY_DELAYS.to_vec());
    let run: Vec<u64> = runtime
        .iter()
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect();
    for (_, ids) in HELD_STORY_DELAYS {
        assert!(!ids.is_empty());
        assert!(ids.iter().all(|id| !run.contains(id)));
    }
    // crew01's 840 s Obj01 Delay runs, and since the thread after the drift
    // trial is built (#409, gap 6) its three 10 s successors run too: crew01
    // holds none. (style01, earlier in `chapters::ALL`, holds a delay.)
    for id in [
        2_695_293_771_330_722_334,
        2_312_280_903_485_256_741,
        2_709_211_797_915_522_864,
        2_854_810_215_125_104_838,
    ] {
        assert!(run.contains(&id), "{id}");
    }
    assert!(
        !HELD_STORY_DELAYS
            .iter()
            .any(|(chapter, _)| chapter.ends_with("/crew01"))
    );
}

// Spec: PHO-BOX-001
#[test]
fn executes_pho_box_001() {
    crate::feature_steps::example(
        include_str!("../../../../specs/phone/inbox.feature"),
        "PHO-BOX-001",
        &[
            "Given the driver has saved messages in both the normal and Underground inboxes",
            "When the driver starts a new session",
            "Then the game receives the normal inbox messages followed by its ready signal",
            "Then it receives the Underground inbox messages followed by that inbox’s ready signal",
        ],
        each_manager_restores_its_rows_before_its_initiation,
    );
}

// Spec: PHO-BOX-002
#[test]
fn executes_pho_box_002() {
    crate::feature_steps::example(
        include_str!("../../../../specs/phone/inbox.feature"),
        "PHO-BOX-002",
        &[
            "Given a driver's saved inbox has read and unread messages",
            "When the server restores the inbox and announces a new message",
            "Then restored messages keep their saved read flags and the new message is unread",
        ],
        restored_messages_keep_their_read_flags_and_new_announcements_are_unread,
    );
}

/// A latched result message must be a durable installed message on a known
/// manager, selected once, with its reporter's categories; a filtered one
/// compares the finishing position with one value.
#[test]
fn result_latches_are_checked_against_the_installed_messages() {
    use nfs_content::messages::result_latch::Latched;
    use nfs_content::progression::{
        conditions::{Condition, Fact},
        results::{Compare, Requirement},
    };
    let latch = |hash: u32, manager: usize| Latched {
        hash,
        manager,
        categories: std::collections::BTreeSet::from([91]),
        details: ("constructed".into(), 0),
        enabled: Condition::all(&[Fact::Active(7)]).unwrap(),
        requirement: Some(Requirement {
            tag: crate::progression::results::POSITION_TAG.into(),
            any: vec![(Compare::GreaterOrEqual, 4)],
        }),
    };
    let accepted = content()
        .with_result_latches(vec![latch(REMINDER, 3), latch(PREORDER, 4)])
        .unwrap();
    assert_eq!(accepted.result_latches.len(), 2);
    assert!(
        content()
            .with_result_latches(vec![])
            .unwrap()
            .result_latches
            .is_empty()
    );
    // Unknown manager, message that is not installed, the same message twice.
    assert!(
        content()
            .with_result_latches(vec![latch(REMINDER, 9)])
            .is_err()
    );
    assert!(content().with_result_latches(vec![latch(5, 3)]).is_err());
    assert!(
        content()
            .with_result_latches(vec![latch(REMINDER, 3), latch(REMINDER, 3)])
            .is_err()
    );
    // No categories, another score, more than one comparison.
    let mut bare = latch(REMINDER, 3);
    bare.categories.clear();
    assert!(content().with_result_latches(vec![bare]).is_err());
    let mut other = latch(REMINDER, 3);
    other.requirement.as_mut().unwrap().tag = "gameplay/scoring/scoretags/other".into();
    assert!(content().with_result_latches(vec![other]).is_err());
    let mut two = latch(REMINDER, 3);
    two.requirement
        .as_mut()
        .unwrap()
        .any
        .push((Compare::Equal, 1));
    assert!(content().with_result_latches(vec![two]).is_err());
    // Any reported result: no filter.
    let mut any = latch(REMINDER, 3);
    any.requirement = None;
    assert!(content().with_result_latches(vec![any]).is_ok());
}
