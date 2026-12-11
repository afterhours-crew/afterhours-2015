// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Other players' actions handed over by a replay (`crate::peers`), turned
//! into this connection's calls by the rules there.

use super::*;
use crate::peers::{self, Action, Route, Tally};
use nfs_world::game_mode::Arguments;
use nfs_world::participants::HostRpc;

impl PlayerListener {
    /// Other players' actions since the last pass: RECORDED INPUT of a
    /// replay (`net::WorldIo::recorded_peer_actions`, which the live socket
    /// never answers), or what the other connections seated at this server's
    /// hub published (`exchange_with_peers`). Each becomes this connection's
    /// calls, queued now and sent with the next flush; the returned count
    /// covers every action given so far.
    pub(in crate::net) fn apply_peer_actions(&mut self, actions: Vec<Action>) -> Tally {
        for action in actions {
            match action {
                Action::Event {
                    scene,
                    selectors,
                    started,
                } => match self.peer_route_calls(&scene, &selectors, started) {
                    Some(calls) => {
                        self.peer_tally.events += 1;
                        self.peer_tally.event_calls += calls.len() as u32;
                        tracing::info!(
                            scene,
                            started,
                            calls = calls.len(),
                            "other player's event route calls (recorded input)"
                        );
                        for call in calls {
                            self.outbound.push_rpc(HostRpc::GameMode(call));
                        }
                    }
                    None => {
                        self.peer_tally.events_unknown += 1;
                        tracing::warn!(
                            scene,
                            ?selectors,
                            started,
                            "other player's event has no installed route here (recorded input)"
                        );
                    }
                },
                Action::Livery { persona, key } => match self.peer_livery(persona, &key) {
                    Some(invalidation) => {
                        self.peer_tally.liveries += 1;
                        tracing::info!(
                            persona,
                            key_bytes = key.len(),
                            "other player's livery key passed on (recorded input)"
                        );
                        self.outbound
                            .push_rpc(HostRpc::LiveryInvalidation(invalidation));
                    }
                    None => {
                        self.peer_tally.liveries_refused += 1;
                        tracing::warn!(persona, "other player's livery key not passed on");
                    }
                },
            }
        }
        self.peer_tally
    }

    /// This connection's player's own actions since the last call, for the
    /// other seated connections (`crate::peers::Hub`).
    pub(in crate::net) fn take_own_peer_actions(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.own_peer_actions)
    }

    /// Tells the other connections seated at `seat`'s hub what this
    /// connection's player did since the last pass, and queues this
    /// connection's calls for what they did, by the same rules as a
    /// replay's handed actions (proposal `peer-clients-share-actions.md`).
    pub(in crate::net) fn exchange_with_peers(&mut self, seat: &crate::peers::Seat) {
        seat.publish(self.take_own_peer_actions());
        let heard = seat.take();
        if !heard.is_empty() {
            self.apply_peer_actions(heard);
        }
    }

    fn peer_route_calls(
        &self,
        scene: &str,
        selectors: &[u16],
        started: bool,
    ) -> Option<Vec<nfs_world::game_mode::Call>> {
        let catalog = self.events.as_ref()?;
        let world = self.players.objects();
        let routes = catalog.iter().filter_map(|content| {
            let event = content.event();
            let waypoints = event
                .game_mode
                .checkpoints
                .iter()
                .map(|&(key, serializer)| world.scene_endpoint(key, serializer))
                .collect::<Option<Vec<_>>>()?;
            Some(Route {
                scene: &event.scene,
                waypoints,
            })
        });
        let waypoints = peers::pick_route(routes, scene, selectors)?;
        waypoints
            .into_iter()
            .map(|(object, selector)| {
                crate::event_logic::call(
                    world,
                    object,
                    selector,
                    if started { 0 } else { 1 },
                    None,
                    Arguments::None,
                )
                .ok()
            })
            .collect()
    }

    fn peer_livery(
        &self,
        persona: u64,
        key: &[u8],
    ) -> Option<nfs_world::garage::livery::Invalidation> {
        use nfs_world::{
            garage::livery,
            replication::{Initial, sublevel},
        };
        let roles = self.roles.as_ref()?;
        let objects = self.players.objects();
        let scene = objects.scene(roles.garage)?;
        let Some(Initial::SubLevel { fields, .. }) = objects.get(scene).map(|o| &o.initial) else {
            return None;
        };
        let Some(sublevel::Initial::Rpc(rpc)) = fields.get(livery::COMPONENT) else {
            return None;
        };
        peers::livery(
            nfs_world::participants::Endpoint {
                scene,
                selector: rpc.selector,
                serial: rpc.serial,
            },
            self.persona,
            persona,
            key,
        )
        .ok()
        .flatten()
    }
}
