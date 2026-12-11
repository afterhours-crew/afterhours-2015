// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The full event pass on the gated fixture (#409, round 33): the map leaves
//! a changed event's pending notifications to the start-area reconcile, which
//! sends them just before the event's start-volume call and has the map take
//! them as published with the pass. The order of two events is tested on the
//! installed catalog (`installed::start_area_swap_order`). Proposal
//! `specs/proposals/start-areas-swap-in-notification-order.md`; no approved
//! scenario states the order. CONSTRUCTED fixture: one event whose roster
//! entry lists its three notifications.
use super::*;

/// The pass's calls in the order queued: a notification as (selector,
/// method), a start-volume call as (selector, method) with its participant.
fn sent(rpcs: &[HostRpc]) -> Vec<(u16, u32, Option<u16>)> {
    rpcs.iter()
        .map(|rpc| match rpc {
            HostRpc::GameMode(call) => (call.selector, call.method, call.reference),
            HostRpc::WorldActivation(n) => (
                n.endpoint.selector,
                match n.call {
                    nfs_world::world_activation::Call::Subscribe { token, inside } => {
                        assert_eq!((token, inside), (START_VOLUME_TOKEN, false));
                        0
                    }
                    nfs_world::world_activation::Call::Unsubscribe => 1,
                    other => panic!("start volume call {other:?}"),
                },
                n.participant,
            ),
            other => panic!("unexpected call {other:?}"),
        })
        .collect()
}

#[test]
fn a_full_pass_sends_a_changed_events_notifications_just_before_its_volume_once() {
    let mut h = setup();
    let p = h.participant;
    let id = h.content.record_id();
    let event = h.content.event().clone();
    let notifications: Vec<u16> = {
        let catalog = h.listener.events.as_ref().unwrap();
        catalog
            .notifications(id)
            .iter()
            .map(|site| h.selector(site.serializer))
            .collect()
    };
    assert_eq!(notifications.len(), 3, "the fixture's roster entry");
    let volume = h.selector(event.start_volume);
    assert!(h.run(1000, vec![]).rpcs.is_empty(), "locked");
    // The save unlocks the event: its notifications and its volume change
    // in one pass.
    h.listener.persistent = Some(saved(true, false));
    let enabled = h.run(2000, vec![]);
    let mut expected: Vec<_> = notifications.iter().map(|&s| (s, 0, None)).collect();
    expected.push((volume, 0, Some(p)));
    assert_eq!(sent(&enabled.rpcs), expected, "offered");
    // The map left exactly these three to the start-area pass.
    assert_eq!(
        h.listener
            .event_discovery
            .reserved
            .values()
            .copied()
            .collect::<Vec<_>>(),
        [true; 3]
    );
    // Taken as published: nothing is sent again.
    assert!(h.run(2100, vec![]).rpcs.is_empty(), "published once");
    assert!(h.listener.event_discovery.reserved.is_empty());
    // The objective completes: the notifications go off just before the
    // volume's release.
    h.listener.persistent = Some(saved(true, true));
    let disabled = h.run(2300, vec![]);
    let mut expected: Vec<_> = notifications.iter().map(|&s| (s, 1, None)).collect();
    expected.push((volume, 1, Some(p)));
    assert_eq!(sent(&disabled.rpcs), expected, "withdrawn");
    assert!(h.run(2400, vec![]).rpcs.is_empty(), "published once");
    // A pass that does not reach the start-area reconcile leaves the
    // notifications to the map, as before.
    h.listener.persistent = Some(saved(true, false));
    let earlier = h
        .content
        .scene_call(h.world(), event.start_volume, 0, None)
        .unwrap();
    h.listener.outbound.push_rpc(HostRpc::GameMode(earlier));
    h.listener.event_barrier = Some(h.listener.outbound.barrier());
    let waiting = h.run(2500, vec![]);
    assert!(h.listener.event_discovery.reserved.is_empty());
    assert_eq!(
        sent(&waiting.rpcs[1..]),
        notifications
            .iter()
            .map(|&s| (s, 0, None))
            .collect::<Vec<_>>(),
        "the map's own publication while the event step waits"
    );
}
