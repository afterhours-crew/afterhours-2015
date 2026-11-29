// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A file queued behind calls (`Host::queue_file_after_calls`): its Start
//! record is the host frame directly after the frame that publishes the last
//! of those calls, whatever the phase of the 50 ms replication slot and the
//! 100 ms movement timer. Every frame is read back from the datagrams of the
//! real poll.

use super::super::testing::{host_masks, sending_host_with_client};
use super::*;
use crate::{
    files::Completed,
    launchers::Enabled,
    participants::HostRpc,
    replication::{
        Record,
        sublevel::{Rpc, root},
    },
};
use nfs_protocol::world::rpc::Serial;

const MESSAGES: u8 = 1 << frame::MESSAGES;
const MOVEMENT: u8 = 1 << frame::MOVEMENT;
const FILE: u8 = 1 << 4;

fn scene(id: u16) -> Section {
    let creation = root::creation(
        Rpc {
            selector: 0,
            serial: Serial::new(0).unwrap(),
        },
        [None; root::REFERENCES],
    )
    .unwrap();
    let mut section = owned_section(1);
    section.records = vec![Record::from_scene(id, creation, &root::content().unwrap()).unwrap()];
    section
}

fn call() -> HostRpc {
    HostRpc::Launcher(Enabled {
        scene: 1,
        selector: 0,
        serial: Serial::new(0).unwrap(),
    })
}

fn items() -> Completed {
    Completed {
        name: b"Items".to_vec(),
        bytes: vec![1, 2, 3],
    }
}

fn starts(out: &Output) -> usize {
    out.events
        .iter()
        .filter(|event| {
            matches!(
                event,
                Event::FileRecord {
                    handler: 4,
                    kind: 1
                }
            )
        })
        .count()
}

/// A replicating session whose client holds scene 1 and reports movement
/// for it. At the returned time `t` the replication slot was just used (the
/// next is due at `t + 50`) and the movement grants left at `t + 1` (the
/// next are due at `t + 101`).
fn replicating() -> (Host, Client, u64) {
    let (mut host, client, now) = sending_host_with_client([]);
    host.queue_replication(scene(1)).unwrap();
    let t = now + REPLICATION_INTERVAL_MS;
    assert!(
        host.poll(t)
            .events
            .iter()
            .any(|event| matches!(event, Event::Replication { records: 1, .. }))
    );
    host.set_movement([1].into_iter().collect()).unwrap();
    let out = host.poll(t + 1);
    assert_eq!(host_masks(&client, &out.send), [MOVEMENT]);
    (host, client, t)
}

/// The Start is the frame directly after the last frame carrying calls, and
/// the movement grants of the same poll follow it.
fn assert_start_follows_completion(client: &Client, out: &Output) {
    let masks = host_masks(client, &out.send);
    let completion = masks
        .iter()
        .rposition(|mask| mask & MESSAGES != 0)
        .unwrap_or_else(|| panic!("no completion frame in {masks:?}"));
    assert_eq!(
        masks.iter().position(|mask| mask & FILE != 0),
        Some(completion + 1),
        "{masks:?}"
    );
    assert_eq!(masks.iter().filter(|mask| *mask & FILE != 0).count(), 1);
    assert!(
        masks[completion + 2..]
            .iter()
            .any(|mask| mask & MOVEMENT != 0),
        "the movement grants are due in this poll: {masks:?}"
    );
    assert_eq!(starts(out), 1);
}

#[test]
fn a_file_behind_calls_starts_right_after_their_frame_when_the_slot_was_busy() {
    let (mut host, client, t) = replicating();
    // The completion's calls ride ahead of the next replication frame.
    host.queue_replication(scene(2)).unwrap();
    host.queue_rpc(call()).unwrap();
    host.queue_rpc(call()).unwrap();
    host.queue_file_after_calls(4, &items(), t + 2).unwrap();
    // The slot is not due: neither the calls nor the Start leave.
    for at in [t + 10, t + 20, t + 30] {
        let out = host.poll(at);
        assert_eq!(starts(&out), 0);
        assert!(
            host_masks(&client, &out.send)
                .iter()
                .all(|mask| mask & (FILE | MESSAGES) == 0)
        );
    }
    assert_eq!(host.rpc_progress(), (0, 2));
    // The slot and the movement grants are due in one poll.
    let out = host.poll(t + 1 + MOVEMENT_INTERVAL_MS);
    assert_eq!(host.rpc_progress(), (2, 0));
    assert_start_follows_completion(&client, &out);
    let published = out
        .events
        .iter()
        .position(|event| matches!(event, Event::RpcNotifications { count: 2, .. }))
        .unwrap();
    assert_eq!(
        out.events[published + 1],
        Event::FileRecord {
            handler: 4,
            kind: 1
        }
    );
    assert!(
        !out.events
            .iter()
            .any(|event| matches!(event, Event::FileStartReleased { .. }))
    );
}

#[test]
fn a_file_behind_calls_starts_right_after_their_frame_when_the_slot_is_due_at_once() {
    let (mut host, client, t) = replicating();
    // Nothing waits at the next slot, so it stays due.
    assert!(host.poll(t + 60).events.is_empty());
    let queued = t + MOVEMENT_INTERVAL_MS;
    host.queue_rpc(call()).unwrap();
    host.queue_file_after_calls(4, &items(), queued).unwrap();
    // The first poll after queueing publishes the calls; the movement
    // grants are due in it too.
    let out = host.poll(queued + 1);
    assert_eq!(host.rpc_progress(), (1, 0));
    assert_start_follows_completion(&client, &out);
}

#[test]
fn a_file_behind_more_calls_than_one_frame_waits_for_the_last_of_them() {
    let (mut host, client, t) = replicating();
    for _ in 0..MAX_EAGER_NOTIFICATIONS + 5 {
        host.queue_rpc(call()).unwrap();
    }
    host.queue_file_after_calls(4, &items(), t + 2).unwrap();
    // A later call is not part of the ordering point.
    host.queue_rpc(call()).unwrap();
    let out = host.poll(t + 10);
    assert_eq!(starts(&out), 0);
    // The first frame of calls leaves at the next slot, without the Start.
    let out = host.poll(t + REPLICATION_INTERVAL_MS);
    assert_eq!(host.rpc_progress(), (MAX_EAGER_NOTIFICATIONS, 6));
    assert_eq!(starts(&out), 0);
    assert!(
        host_masks(&client, &out.send)
            .iter()
            .all(|mask| mask & FILE == 0)
    );
    // The second frame publishes the last marked call: the Start follows
    // it, ahead of the movement grants.
    let out = host.poll(t + 1 + MOVEMENT_INTERVAL_MS);
    assert_eq!(host.rpc_progress(), (MAX_EAGER_NOTIFICATIONS + 6, 0));
    assert_start_follows_completion(&client, &out);
}

#[test]
fn a_file_behind_an_entrys_calls_starts_right_after_the_entrys_frame() {
    let (mut host, client, t) = replicating();
    host.queue_replication_after(scene(2), vec![call()])
        .unwrap();
    host.queue_file_after_calls(4, &items(), t + 2).unwrap();
    let out = host.poll(t + 10);
    assert_eq!(starts(&out), 0);
    assert!(out.send.is_empty());
    let out = host.poll(t + 1 + MOVEMENT_INTERVAL_MS);
    assert_start_follows_completion(&client, &out);
}

#[test]
fn a_file_behind_calls_is_released_at_the_deadline_and_when_calls_cannot_be_published() {
    let (mut host, client, t) = replicating();
    let Stage::Running { world, .. } = &mut host.stage else {
        panic!("running")
    };
    // A notification flush that never comes due.
    world.last_replication_ms = Some(t + 10 * FILE_ORDER_WAIT_MS);
    host.queue_rpc(call()).unwrap();
    host.queue_file_after_calls(4, &items(), t + 2).unwrap();
    let out = host.poll(t + 1 + FILE_ORDER_WAIT_MS);
    assert_eq!(starts(&out), 0);
    assert!(
        !out.events
            .iter()
            .any(|event| matches!(event, Event::FileStartReleased { .. }))
    );
    let out = host.poll(t + 2 + FILE_ORDER_WAIT_MS);
    assert_eq!(
        out.events
            .iter()
            .filter(|event| matches!(
                event,
                Event::FileStartReleased { .. } | Event::FileRecord { .. }
            ))
            .collect::<Vec<_>>(),
        [
            &Event::FileStartReleased {
                handler: 4,
                waited_ms: FILE_ORDER_WAIT_MS,
                unsent_calls: 1,
                reason: FileRelease::Deadline,
            },
            &Event::FileRecord {
                handler: 4,
                kind: 1
            }
        ]
    );
    assert!(
        host_masks(&client, &out.send)
            .iter()
            .any(|mask| mask & FILE != 0)
    );
    assert_eq!(host.rpc_progress(), (0, 1), "the calls still wait");
    // Released once: the transfer continues as an ordinary file.
    let out = host.poll(t + 3 + FILE_ORDER_WAIT_MS);
    assert!(
        !out.events
            .iter()
            .any(|event| matches!(event, Event::FileStartReleased { .. }))
    );

    // A session that cannot publish notifications releases the file at once.
    let (mut host, _, t) = replicating();
    host.queue_rpc(call()).unwrap();
    host.queue_file_after_calls(5, &items(), t + 2).unwrap();
    let Stage::Running { world, .. } = &mut host.stage else {
        panic!("running")
    };
    world.client_time_ready = false;
    let out = host.poll(t + 3);
    assert!(out.events.contains(&Event::FileStartReleased {
        handler: 5,
        waited_ms: 1,
        unsent_calls: 1,
        reason: FileRelease::NotPublishing,
    }));
    assert!(out.events.contains(&Event::FileRecord {
        handler: 5,
        kind: 1
    }));
}

#[test]
fn an_unmarked_file_keeps_its_place_ahead_of_the_calls() {
    let (mut host, client, t) = replicating();
    host.queue_replication(scene(2)).unwrap();
    host.queue_rpc(call()).unwrap();
    host.queue_file(4, &items(), t + 2).unwrap();
    // The Start does not wait for the slot.
    let out = host.poll(t + 10);
    assert_eq!(host_masks(&client, &out.send), [FILE]);
    assert_eq!(starts(&out), 1);
    assert_eq!(host.rpc_progress(), (0, 1));

    // With the slot due, the file frame still leads the poll.
    let (mut host, client, t) = replicating();
    host.queue_replication(scene(2)).unwrap();
    host.queue_rpc(call()).unwrap();
    host.queue_file(4, &items(), t + 2).unwrap();
    let out = host.poll(t + 1 + MOVEMENT_INTERVAL_MS);
    let masks = host_masks(&client, &out.send);
    assert_eq!(masks[0], FILE, "{masks:?}");
    assert!(masks[1] & MESSAGES != 0, "{masks:?}");
    assert_eq!(host.rpc_progress(), (1, 0));

    // A marked file with no call ahead of it is an ordinary file.
    let (mut host, client, t) = replicating();
    host.queue_file_after_calls(4, &items(), t + 2).unwrap();
    let out = host.poll(t + 10);
    assert_eq!(host_masks(&client, &out.send), [FILE]);
    assert!(
        !out.events
            .iter()
            .any(|event| matches!(event, Event::FileStartReleased { .. }))
    );
}
