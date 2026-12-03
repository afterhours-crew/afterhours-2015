// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A notification that follows the sections queued before it
//! (`Host::queue_rpc_after_replication`) leaves in the frame of the last of
//! them or later, while an ordinary notification naming only held objects
//! still rides ahead of earlier unrelated sections. Constructed scenes only.

use super::super::testing::sending_host;
use super::*;
use crate::{
    launchers::Enabled,
    participants::HostRpc,
    replication::{
        Record,
        sublevel::{Rpc, root},
    },
};
use nfs_protocol::world::rpc::Serial;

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

/// A call naming scene 1 only, which the client holds.
fn call() -> HostRpc {
    HostRpc::Launcher(Enabled {
        scene: 1,
        selector: 0,
        serial: Serial::new(0).unwrap(),
    })
}

/// A session whose client holds scene 1, with three more sections waiting
/// (scenes 2, 3 and 4), at a time when the next replication slot is due.
fn backlog() -> (Host, u64) {
    let (mut host, now) = sending_host([]);
    host.queue_replication(scene(1)).unwrap();
    let mut t = now + REPLICATION_INTERVAL_MS;
    host.poll(t);
    assert!(host.sent_objects.contains(&1));
    for id in 2..=4 {
        host.queue_replication(scene(id)).unwrap();
    }
    t += REPLICATION_INTERVAL_MS;
    (host, t)
}

/// Poll one replication slot after another until nothing waits; for each
/// frame the section number it carried and the calls ahead of it.
fn frames(host: &mut Host, mut t: u64) -> Vec<(usize, usize)> {
    let mut frames = Vec::new();
    for _ in 0..16 {
        let (sent, _) = host.replication_progress();
        let calls = host
            .poll(t)
            .events
            .iter()
            .map(|event| match event {
                Event::RpcNotifications { count, .. } => *count,
                _ => 0,
            })
            .sum();
        let (now_sent, waiting) = host.replication_progress();
        if now_sent > sent || calls > 0 {
            frames.push((now_sent, calls));
        }
        if waiting == 0 && host.rpc_progress().1 == 0 {
            return frames;
        }
        t += REPLICATION_INTERVAL_MS;
    }
    panic!("the session did not drain: {frames:?}");
}

#[test]
fn an_ordinary_call_rides_ahead_of_earlier_unrelated_sections() {
    let (mut host, t) = backlog();
    host.queue_rpc(call()).unwrap();
    // It rides with the first waiting section (number 2), ahead of 3 and 4.
    assert_eq!(frames(&mut host, t), [(2, 1), (3, 0), (4, 0)]);
}

#[test]
fn a_following_call_leaves_with_the_last_section_queued_before_it() {
    let (mut host, t) = backlog();
    host.queue_rpc_after_replication(call()).unwrap();
    // A later section does not hold it.
    host.queue_replication(scene(5)).unwrap();
    assert_eq!(
        frames(&mut host, t),
        [(2, 0), (3, 0), (4, 1), (5, 0)],
        "the call waits for sections 2 and 3 and rides with 4"
    );
}

#[test]
fn calls_after_a_following_call_keep_their_order() {
    let (mut host, t) = backlog();
    host.queue_rpc(call()).unwrap();
    host.queue_rpc_after_replication(call()).unwrap();
    host.queue_rpc(call()).unwrap();
    // The first call rides with section 2; the following call and the
    // ordinary call queued after it wait for section 4.
    assert_eq!(frames(&mut host, t), [(2, 1), (3, 0), (4, 2)]);
}

#[test]
fn a_following_call_with_nothing_waiting_leaves_in_the_next_frame() {
    let (mut host, t) = backlog();
    frames(&mut host, t);
    assert_eq!(host.replication_progress().1, 0);
    host.queue_rpc_after_replication(call()).unwrap();
    let out = host.poll(t + 10 * REPLICATION_INTERVAL_MS);
    assert!(
        out.events
            .iter()
            .any(|event| matches!(event, Event::RpcNotifications { count: 1, .. })),
        "{:?}",
        out.events
    );
}
