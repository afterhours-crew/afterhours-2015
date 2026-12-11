// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Other players' event actions handed over by a replay (RECORDED INPUT,
//! `crate::peers`) on a connection with an event catalog (#409, round 35).
use super::*;
use crate::peers::{Action, Tally};

/// Spec: none (proposal `other-players-activity-in-a-replay.md`, rules 1-2;
/// draft WLD-PEER-EVT). Another participant's event start enables (method
/// 0) and its end disables (method 1) the installed event's route
/// waypoints on its scene, in route order, with no requester; an event of
/// a scene or route this world does not have sends nothing. OBSERVED
/// mro-easy: district06_sprintraces m0 x27 at 457.544 s, district03 m1
/// x27 at 419.644 s. CONSTRUCTED: the event (`fixture::content`, scene
/// `race`, route serializers 6 and 7).
#[test]
fn another_players_event_becomes_its_route_calls() {
    let mut h = Harness::new();
    h.listener.outbound.rpcs.clear();
    let route = [h.selector(6), h.selector(7)];
    let scene = h.scene();
    let event = |name: &str, selectors: Vec<u16>, started| Action::Event {
        scene: name.into(),
        selectors,
        started,
    };
    let tally = h.listener.apply_peer_actions(vec![
        event("Race", vec![route[1], route[0]], true),
        event("race", route.to_vec(), false),
        event("district06_touge", route.to_vec(), true),
        event("race", vec![route[0]], true),
    ]);
    assert_eq!(
        tally,
        Tally {
            events: 2,
            event_calls: 4,
            events_unknown: 2,
            ..Tally::default()
        }
    );
    let calls: Vec<(u16, u16, u32, Option<u16>)> = h
        .listener
        .outbound
        .rpcs
        .iter()
        .map(|r| match r {
            HostRpc::GameMode(c) => (c.target, c.selector, c.method, c.reference),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        calls,
        [
            (scene, route[0], 0, None),
            (scene, route[1], 0, None),
            (scene, route[0], 1, None),
            (scene, route[1], 1, None),
        ]
    );
    // The count covers every action given so far.
    assert_eq!(
        h.listener.apply_peer_actions(vec![]),
        Tally {
            events: 2,
            event_calls: 4,
            events_unknown: 2,
            ..Tally::default()
        }
    );
}

/// Spec: none (proposal `other-players-activity-in-a-replay.md`). Without
/// an event catalog no event action becomes a call.
#[test]
fn without_an_event_catalog_an_event_action_sends_nothing() {
    let mut h = Harness::new();
    h.listener.events = None;
    h.listener.outbound.rpcs.clear();
    let tally = h.listener.apply_peer_actions(vec![Action::Event {
        scene: "race".into(),
        selectors: vec![h.selector(6), h.selector(7)],
        started: true,
    }]);
    assert_eq!(tally.events_unknown, 1);
    assert_eq!(tally.events, 0);
    assert!(h.listener.outbound.rpcs.is_empty());
}
