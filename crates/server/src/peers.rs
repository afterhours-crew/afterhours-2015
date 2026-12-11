// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What another player's activity makes the host send to a connected player
//! (proposal `specs/proposals/other-players-activity-in-a-replay.md`).
//!
//! The official sessions held other human players, and the host told the
//! recorded player about three of their actions:
//!
//! - another participant's event starts or ends: the host enables (method 0)
//!   or disables (method 1) that event's route waypoints on its scene, in the
//!   event's route order, for every client. The calls name only the scene
//!   and carry no requester (OBSERVED mro-easy: district03_sprintraces m1 x27
//!   at 419.644 s, district06_sprintraces m0 x27 at 457.544 s,
//!   district06_touge m0 x18 at 465.343 s, district02_dragraces m0 x3 at
//!   2926.778 s and m1 x3 at 3016.182 s; the recorded player starts none of
//!   those events);
//! - another player's garage livery editor reports a cache key: the host
//!   passes the persona and key on (`liveryCacheUpdated`, garage component
//!   8 method 1). The client applies only keys of other players (TRACED
//!   handler 0x1441e14c0, round 33 scope TRACE section 1);
//! - another player leaves: the host sends that player's persona with an
//!   empty key (OBSERVED: each of the 11 empty calls of mro-easy names a
//!   player that leaves, 9 in the row that deletes the player object).
//!
//! This server's connections do not share a world (`WLD-PEER`: a shared
//! multi-driver session remains unverified), so no second connection can
//! cause these today. A replay of a recorded player hands them over as
//! RECORDED INPUT through `net::WorldIo::recorded_peer_actions`, which a
//! live socket never answers; the rules below then decide what is sent.

use nfs_world::{
    garage::livery::{Invalidation, Key},
    participants::Endpoint,
    replication::Error,
};

/// One action of another player of a recording's session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Another participant's event on the scene `scene` (the level's last
    /// path component, as a decode names it) started (`started`) or ended.
    /// `selectors` are the route waypoints the recording's host called:
    /// they pick the installed event whose route is exactly those
    /// waypoints of that scene.
    Event {
        scene: String,
        selectors: Vec<u16>,
        started: bool,
    },
    /// Another player's livery cache key; empty when that player left.
    Livery { persona: u64, key: Vec<u8> },
}

/// The server's own count of what it did with the actions it was given.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// Event actions that became route calls.
    pub events: u32,
    /// Route calls queued for them.
    pub event_calls: u32,
    /// Event actions with no installed event of that scene and route in
    /// this world (nothing is sent for them).
    pub events_unknown: u32,
    /// Livery actions passed on.
    pub liveries: u32,
    /// Livery actions not passed on: the player's own persona, a zero
    /// persona, a key over the bound or no garage component in this world.
    pub liveries_refused: u32,
}

/// One installed event's route: the event's scene name (its content path)
/// and each route waypoint's scene object and selector, in route order.
pub struct Route<'a> {
    pub scene: &'a str,
    pub waypoints: Vec<(u16, u16)>,
}

/// The waypoints (scene object, selector), in route order, of the first
/// installed event whose scene is `scene` and whose route waypoints are
/// exactly `selectors` on one scene object. `None` when no route matches.
pub fn pick_route<'a>(
    routes: impl IntoIterator<Item = Route<'a>>,
    scene: &str,
    selectors: &[u16],
) -> Option<Vec<(u16, u16)>> {
    let mut wanted = selectors.to_vec();
    wanted.sort_unstable();
    wanted.dedup();
    if wanted.is_empty() || wanted.len() != selectors.len() {
        return None;
    }
    routes.into_iter().find_map(|route| {
        if !scene_matches(route.scene, scene) {
            return None;
        }
        let first = route.waypoints.first()?.0;
        if route.waypoints.iter().any(|&(object, _)| object != first) {
            return None;
        }
        let mut have: Vec<u16> = route.waypoints.iter().map(|&(_, s)| s).collect();
        have.sort_unstable();
        (have == wanted).then_some(route.waypoints)
    })
}

/// A content scene path names the decoded scene when its last path
/// component is that name (case ignored).
fn scene_matches(path: &str, name: &str) -> bool {
    let last = path.rsplit(['/', '\\']).next().unwrap_or(path);
    !name.is_empty() && last.eq_ignore_ascii_case(name)
}

/// The `liveryCacheUpdated` call that passes another player's key on, at
/// the garage component `endpoint`. `None` for the recipient's own persona
/// (its own key reaches it through its own report's answer) and for a zero
/// persona.
pub fn livery(
    endpoint: Endpoint,
    own: u64,
    persona: u64,
    key: &[u8],
) -> Result<Option<Invalidation>, Error> {
    if persona == 0 || persona == own {
        return Ok(None);
    }
    Ok(Some(Invalidation {
        endpoint,
        persona,
        key: Key::new(key)?,
    }))
}

/// The world connections of one running server that tell each other their
/// players' actions (proposal `specs/proposals/peer-clients-share-actions.md`):
/// what one connection's player does reaches every other connection seated
/// at that moment as an [`Action`], and each connection applies it by the
/// rules above. A connection that is not seated hears nothing and is heard
/// by nobody; a replay seats none.
#[derive(Clone, Debug, Default)]
pub struct Hub {
    inboxes: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<u32, Vec<Action>>>>,
}

impl Hub {
    /// Seats `connection` (player `persona`) until the returned seat drops;
    /// the drop tells the others that player left (rule 2: its persona with
    /// an empty key).
    pub fn seat(&self, connection: u32, persona: u64) -> Seat {
        self.inboxes().entry(connection).or_default();
        Seat {
            hub: self.clone(),
            connection,
            persona,
        }
    }

    /// How many other players' actions wait for `connection` that it has
    /// not taken yet (none when it is not seated).
    pub fn waiting(&self, connection: u32) -> usize {
        self.inboxes().get(&connection).map_or(0, Vec::len)
    }

    fn inboxes(&self) -> std::sync::MutexGuard<'_, std::collections::BTreeMap<u32, Vec<Action>>> {
        // A poisoned lock only means another connection panicked while
        // queueing; the queued actions are still whole.
        self.inboxes.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn publish(&self, from: u32, action: &Action) {
        for (connection, inbox) in self.inboxes().iter_mut() {
            if *connection != from {
                inbox.push(action.clone());
            }
        }
    }
}

/// One connection's place at a [`Hub`].
#[derive(Debug)]
pub struct Seat {
    hub: Hub,
    connection: u32,
    persona: u64,
}

impl Seat {
    /// Tells every other seated connection what this connection's player did.
    pub fn publish(&self, actions: impl IntoIterator<Item = Action>) {
        for action in actions {
            self.hub.publish(self.connection, &action);
        }
    }

    /// The other players' actions queued for this connection since the last
    /// call, in the order they happened.
    pub fn take(&self) -> Vec<Action> {
        self.hub
            .inboxes()
            .get_mut(&self.connection)
            .map(std::mem::take)
            .unwrap_or_default()
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.hub.inboxes().remove(&self.connection);
        self.hub.publish(
            self.connection,
            &Action::Livery {
                persona: self.persona,
                key: Vec::new(),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfs_protocol::world::rpc::Serial;

    fn livery_of(persona: u64, key: &[u8]) -> Action {
        Action::Livery {
            persona,
            key: key.to_vec(),
        }
    }

    // Proposal peer-clients-share-actions rule 1 (with
    // other-players-activity-in-a-replay WLD-PEER-LIV-001; drafts, no spec ID yet).
    #[test]
    fn a_seated_players_action_reaches_every_other_seated_connection_once() {
        let hub = Hub::default();
        let a = hub.seat(1, 1_010_416_473_853);
        let b = hub.seat(2, 855_928_882);
        let c = hub.seat(3, 7);
        b.publish([livery_of(855_928_882, b"BakedLivery_0X0")]);
        assert!(b.take().is_empty(), "a connection never hears itself");
        assert_eq!((hub.waiting(1), hub.waiting(2), hub.waiting(3)), (1, 0, 1));
        assert_eq!(
            hub.waiting(4),
            0,
            "nothing waits for a connection not seated"
        );
        assert_eq!(a.take(), [livery_of(855_928_882, b"BakedLivery_0X0")]);
        assert_eq!(hub.waiting(1), 0);
        assert_eq!(c.take(), [livery_of(855_928_882, b"BakedLivery_0X0")]);
        assert!(a.take().is_empty(), "each action is taken once");
        let event = Action::Event {
            scene: "district06_touge".into(),
            selectors: vec![142, 143],
            started: true,
        };
        a.publish([event.clone(), livery_of(1, b"K")]);
        assert_eq!(b.take(), [event, livery_of(1, b"K")]);
    }

    // Proposal peer-clients-share-actions rule 2 (WLD-PEER-LIV-002; drafts).
    #[test]
    fn a_connection_that_ends_is_named_with_an_empty_key_to_those_still_seated() {
        let hub = Hub::default();
        let a = hub.seat(1, 1_010_416_473_853);
        let late_action = {
            let b = hub.seat(2, 1_006_560_218_264);
            b.publish([livery_of(1_006_560_218_264, b"X")]);
            drop(b);
            a.take()
        };
        assert_eq!(
            late_action,
            [
                livery_of(1_006_560_218_264, b"X"),
                livery_of(1_006_560_218_264, b"")
            ]
        );
        // Only connections seated when it happened hear it, and the one that
        // left hears nothing more.
        let c = hub.seat(3, 9);
        assert!(c.take().is_empty());
        a.publish([livery_of(5, b"Y")]);
        assert_eq!(c.take(), [livery_of(5, b"Y")]);
        assert_eq!(hub.inboxes().len(), 2);
    }

    fn route(scene: &str, waypoints: &[(u16, u16)]) -> Route<'static> {
        Route {
            scene: Box::leak(scene.to_owned().into_boxed_str()),
            waypoints: waypoints.to_vec(),
        }
    }

    // Proposal other-players-activity-in-a-replay, WLD-PEER-EVT-001 rules 1-2 (a draft:
    // no spec ID to cite until the owner approves it).
    #[test]
    fn the_event_with_exactly_those_waypoints_gives_its_route_order() {
        let routes = vec![
            route("levels/x/district06_sprintraces", &[(40, 116), (40, 117)]),
            route(
                "levels/x/district06_sprintraces",
                &[(40, 118), (40, 116), (40, 117)],
            ),
            route(
                "levels/x/district03_sprintraces",
                &[(41, 116), (41, 117), (41, 118)],
            ),
        ];
        assert_eq!(
            pick_route(routes, "District06_SprintRaces", &[116, 117, 118]),
            Some(vec![(40, 118), (40, 116), (40, 117)])
        );
    }

    // Proposal other-players-activity-in-a-replay, rule 2 (a draft).
    #[test]
    fn no_route_is_picked_for_another_scene_a_subset_or_repeated_selectors() {
        let routes = || vec![route("levels/x/district06_touge", &[(9, 142), (9, 143)])];
        assert_eq!(
            pick_route(routes(), "district06_sprintraces", &[142, 143]),
            None
        );
        assert_eq!(pick_route(routes(), "district06_touge", &[142]), None);
        assert_eq!(
            pick_route(routes(), "district06_touge", &[142, 142, 143]),
            None
        );
        assert_eq!(pick_route(routes(), "district06_touge", &[]), None);
        assert_eq!(
            pick_route(
                vec![route("district06_touge", &[(9, 142), (10, 143)])],
                "district06_touge",
                &[142, 143]
            ),
            None
        );
    }

    fn endpoint() -> Endpoint {
        Endpoint {
            scene: 201,
            selector: 7,
            serial: Serial::new(44).unwrap(),
        }
    }

    // Proposal other-players-activity-in-a-replay, WLD-PEER-LIV-001/002 rule 3 (a draft).
    #[test]
    fn another_players_key_is_passed_on_and_an_empty_key_for_a_leaver() {
        let call = livery(
            endpoint(),
            1_010_416_473_853,
            855_928_882,
            b"BakedLivery_0X0",
        )
        .unwrap()
        .unwrap();
        assert_eq!(call.persona, 855_928_882);
        assert_eq!(call.key.bytes(), b"BakedLivery_0X0");
        assert_eq!(call.endpoint, endpoint());
        let left = livery(endpoint(), 1_010_416_473_853, 1_006_560_218_264, b"")
            .unwrap()
            .unwrap();
        assert!(left.key.bytes().is_empty());
        assert!(left.encode().is_ok());
    }

    // Proposal other-players-activity-in-a-replay, rule 3 (a draft).
    #[test]
    fn the_own_persona_a_zero_persona_and_an_oversized_key_are_not_passed_on() {
        assert_eq!(livery(endpoint(), 77, 77, b"k").unwrap(), None);
        assert_eq!(livery(endpoint(), 77, 0, b"k").unwrap(), None);
        assert!(livery(endpoint(), 77, 78, &[b'x'; 129]).is_err());
    }
}
