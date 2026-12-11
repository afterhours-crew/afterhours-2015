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
//!
//! The swap itself through the real full pass (round 33c, the review's
//! coverage gap): `swap_setup` adds a narrative variant to the gated
//! fixture, so one pass releases one event and joins the other. These tests
//! fail when the map stops reserving the swap's notifications, publishes
//! them as well, hands the pass none, does not take the pass's own as
//! published, reserves while the event step waits, or when the pass sends
//! one notification twice.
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

/// One variant of the constructed swap: its roster entry's notifications'
/// selectors, in roster order, and its start volume's selector.
struct Variant {
    notifications: Vec<u16>,
    volume: u16,
}

/// The gated fixture's event (the ordinary variant, map notification 8) and
/// a second event on its scene (the narrative variant, start volume 12, its
/// own notification 11, map notification 9), offered by the story objective
/// as `saved` sets it. With `shared` the narrative variant's roster entry
/// also lists the ordinary event's scene notification 5. CONSTRUCTED; the
/// shape (each entry its own notifications and one map notification, the
/// ordinary variant's the lower selector) is the installed one
/// (`installed::start_area_swap_order`).
fn swap_setup(shared: bool) -> (Harness, Variant, Variant) {
    let mut h = setup();
    let mut event = fixture::event();
    event.game_mode_id = "constructed/narrative_variant".into();
    event.start_volume = 12;
    event.area_notifications = vec![11];
    event.scene_notifications = if shared { vec![5] } else { vec![] };
    let narrative = event_logic::Content::new(
        event,
        "narrative_category".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap();
    let availability = event_logic::availability::swap_fixture((&h.content, 8), (&narrative, 9));
    let catalog = Catalog::new_gated(
        vec![h.content.as_ref().clone(), narrative.clone()],
        availability,
    )
    .unwrap();
    let variant = |content: &event_logic::Content| Variant {
        notifications: catalog
            .notifications(content.record_id())
            .iter()
            .map(|site| h.selector(site.serializer))
            .collect(),
        volume: h.selector(content.event().start_volume),
    };
    let (ordinary, narrative) = (variant(&h.content), variant(&narrative));
    assert!(
        h.selector(8) < h.selector(9),
        "the ordinary map notification K"
    );
    assert_eq!(
        (ordinary.notifications.len(), narrative.notifications.len()),
        (4, 2 + usize::from(shared)),
        "the constructed roster entries"
    );
    h.listener.events = Some(Arc::new(catalog));
    (h, ordinary, narrative)
}

/// One event's calls in a swap: each of its notifications not sent yet in
/// the pass, then its start volume (method 0 joins, 1 releases).
fn swap_calls(
    variant: &Variant,
    on: bool,
    p: u16,
    sent: &mut Vec<u16>,
) -> Vec<(u16, u32, Option<u16>)> {
    let method = u32::from(!on);
    let mut calls = Vec::new();
    for &selector in &variant.notifications {
        if !sent.contains(&selector) {
            sent.push(selector);
            calls.push((selector, method, None));
        }
    }
    calls.push((variant.volume, method, Some(p)));
    calls
}

/// The whole swap in one real full pass, both directions: the map's
/// publication reserves the swapped events' pending notifications
/// (`advance_event_discovery`) and leaves them out of its own block, the
/// start-area pass sends each just before its event's start volume (the
/// ordinary variant first), and the commit takes them as published, so no
/// later pass sends them again. OBSERVED rule, the 38 official swap rows
/// (DriftTrial_023: mro-easy 477.848 `s11 m0, s59 m0 a37, s12 m1, s32 m1`,
/// manu-easy 1033.090 `s11 m1, s59 m1, s12 m0, s32 m0 a37`); proposal
/// `specs/proposals/start-areas-swap-in-notification-order.md`, not an
/// approved scenario. The approved scenario below covers the offer and
/// the withdrawal only.
// Spec: EVT-MAP-001 (partly: the objective's activation offers the story variant in the ordinary event's place and its completion withdraws it; the call order is the proposal's)
#[test]
fn a_full_pass_that_swaps_variants_sends_each_notification_once_beside_its_volume() {
    let (mut h, ordinary, narrative) = swap_setup(false);
    let p = h.participant;
    // Before the objective the ordinary event alone is offered: a pass that
    // only joins, published by the map.
    let first = h.run(1000, vec![]);
    assert!(h.listener.event_discovery.reserved.is_empty(), "join only");
    let mut got = sent(&first.rpcs);
    got.sort_unstable();
    let mut expected: Vec<_> = ordinary
        .notifications
        .iter()
        .map(|&s| (s, 0, None))
        .collect();
    expected.push((ordinary.volume, 0, Some(p)));
    expected.sort_unstable();
    assert_eq!(got, expected, "the ordinary event offered");
    assert!(h.run(1100, vec![]).rpcs.is_empty(), "published once");
    // The objective becomes active: the narrative variant replaces the
    // ordinary event in one pass. N(K) m1, V m1, N(K+1) m0, V m0.
    h.listener.persistent = Some(saved(true, false));
    let swapped = h.run(2000, vec![]);
    let mut once = Vec::new();
    assert_eq!(
        sent(&swapped.rpcs),
        [
            swap_calls(&ordinary, false, p, &mut once),
            swap_calls(&narrative, true, p, &mut once)
        ]
        .concat(),
        "activation: each notification once, just before its volume"
    );
    assert_eq!(
        h.listener.event_discovery.reserved.len(),
        ordinary.notifications.len() + narrative.notifications.len(),
        "the map left every changed notification to the start-area pass"
    );
    assert!(
        h.run(2100, vec![]).rpcs.is_empty(),
        "the map took the swap's notifications as published"
    );
    // The objective completes: the ordinary event comes back in one pass.
    // N(K) m0, V m0, N(K+1) m1, V m1.
    h.listener.persistent = Some(saved(true, true));
    let back = h.run(2300, vec![]);
    let mut once = Vec::new();
    assert_eq!(
        sent(&back.rpcs),
        [
            swap_calls(&ordinary, true, p, &mut once),
            swap_calls(&narrative, false, p, &mut once)
        ]
        .concat(),
        "completion: each notification once, just before its volume"
    );
    assert!(
        h.run(2400, vec![]).rpcs.is_empty(),
        "the map took the swap's notifications as published"
    );
}

/// Spec: none (proposal `start-areas-swap-in-notification-order.md`,
/// "Built": each changed event sends the pending changes of its roster
/// entry's notifications before its start volume call).
/// A notification two swapped events both list goes out once, before the
/// first of the two events' volumes. CONSTRUCTED shared entry (the scene
/// notification 5 in both roster entries): the rule only keeps one pass
/// from sending one change twice.
#[test]
fn a_notification_two_swapped_events_list_is_sent_once() {
    let (mut h, ordinary, narrative) = swap_setup(true);
    let p = h.participant;
    h.run(1000, vec![]);
    assert!(h.run(1100, vec![]).rpcs.is_empty());
    h.listener.persistent = Some(saved(true, false));
    let swapped = h.run(2000, vec![]);
    let mut once = Vec::new();
    let expected = [
        swap_calls(&ordinary, false, p, &mut once),
        swap_calls(&narrative, true, p, &mut once),
    ]
    .concat();
    let shared = h.selector(5);
    assert_eq!(
        expected.iter().filter(|c| c.0 == shared).count(),
        1,
        "the shared notification is in the ordinary event's calls only"
    );
    assert_eq!(sent(&swapped.rpcs), expected, "activation");
    assert!(h.run(2100, vec![]).rpcs.is_empty(), "published once");
    h.listener.persistent = Some(saved(true, true));
    let back = h.run(2300, vec![]);
    let mut once = Vec::new();
    assert_eq!(
        sent(&back.rpcs),
        [
            swap_calls(&ordinary, true, p, &mut once),
            swap_calls(&narrative, false, p, &mut once)
        ]
        .concat(),
        "completion"
    );
    assert!(h.run(2400, vec![]).rpcs.is_empty(), "published once");
}

/// Spec: none (proposal `start-areas-swap-in-notification-order.md`,
/// "Built": a pass that does not reach the start-area reconcile leaves the
/// notifications to the map's own publication).
/// A swap while the event step waits for its own output: the start-area
/// pass does not run, so the map reserves nothing and publishes the
/// notifications itself at once; the volumes follow when the step runs
/// again, without the notifications (`event_area_notifications`).
#[test]
fn a_swap_while_the_event_step_waits_leaves_the_notifications_to_the_map() {
    let (mut h, ordinary, narrative) = swap_setup(false);
    let p = h.participant;
    h.run(1000, vec![]);
    assert!(h.run(1100, vec![]).rpcs.is_empty());
    // An earlier call of the step still waits in the queue.
    let earlier = PlayerListener::discovery_call(
        h.listener.players.objects(),
        nfs_content::events::discovery::Endpoint {
            scene_key: fixture::RACE,
            serializer: 10,
        },
        true,
    )
    .unwrap()
    .unwrap();
    h.listener.outbound.push_rpc(earlier);
    h.listener.event_barrier = Some(h.listener.outbound.barrier());
    h.listener.persistent = Some(saved(true, false));
    let waiting = h.run(2000, vec![]);
    let mut got = sent(&waiting.rpcs);
    assert_eq!(got.remove(0), (h.selector(10), 0, None), "the earlier call");
    got.sort_unstable();
    let mut expected: Vec<_> = ordinary
        .notifications
        .iter()
        .map(|&s| (s, 1, None))
        .chain(narrative.notifications.iter().map(|&s| (s, 0, None)))
        .collect();
    expected.sort_unstable();
    assert_eq!(got, expected, "the map publishes the swap's notifications");
    assert!(
        h.listener.event_discovery.reserved.is_empty(),
        "nothing reserved while the step waits"
    );
    assert_eq!(
        sent(&h.run(2100, vec![]).rpcs),
        [
            (ordinary.volume, 1, Some(p)),
            (narrative.volume, 0, Some(p))
        ],
        "the volumes follow without the notifications"
    );
    assert!(h.run(2200, vec![]).rpcs.is_empty(), "published once");
}
