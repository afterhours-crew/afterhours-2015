// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The full event pass on the gated fixture (#409, round 33): a pass that
//! only offers or only withdraws an event (here the fixture's one event)
//! leaves its notifications to the map's own publication, as before round
//! 33; only a pass that swaps one start area for another (it joins and
//! releases events of one participant, the shape of the 38 official rows)
//! has the reconcile send them beside the volumes. The order inside a swap is
//! tested on the installed catalog (`installed::start_area_swap_order`). Proposal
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
fn a_pass_that_only_offers_or_only_withdraws_leaves_the_notifications_to_the_map() {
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
    // The save unlocks the event: a pass that only joins. The map keeps its
    // notifications (nothing reserved) and publishes them itself.
    h.listener.persistent = Some(saved(true, false));
    let enabled = h.run(2000, vec![]);
    assert!(
        h.listener.event_discovery.reserved.is_empty(),
        "offered: nothing reserved"
    );
    let mut got = sent(&enabled.rpcs);
    got.sort_unstable();
    let mut expected: Vec<_> = notifications.iter().map(|&s| (s, 0, None)).collect();
    expected.push((volume, 0, Some(p)));
    expected.sort_unstable();
    assert_eq!(got, expected, "offered: each call once");
    assert!(h.run(2100, vec![]).rpcs.is_empty(), "published once");
    // The objective completes: a pass that only releases.
    h.listener.persistent = Some(saved(true, true));
    let disabled = h.run(2300, vec![]);
    assert!(
        h.listener.event_discovery.reserved.is_empty(),
        "withdrawn: nothing reserved"
    );
    let mut got = sent(&disabled.rpcs);
    got.sort_unstable();
    let mut expected: Vec<_> = notifications.iter().map(|&s| (s, 1, None)).collect();
    expected.push((volume, 1, Some(p)));
    expected.sort_unstable();
    assert_eq!(got, expected, "withdrawn: each call once");
    assert!(h.run(2400, vec![]).rpcs.is_empty(), "published once");
}
