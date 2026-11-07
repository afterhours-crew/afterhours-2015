// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Cinematic gates and subscriptions use the shared authored mode-category
//! projection. Their complete ordered output is reserved with the mode;
//! the session's fifteen-call FIFO determines publication time.
use super::*;
use nfs_world::participants::HostRpc;

impl PlayerListener {
    pub(super) fn stage_cinematic_membership(
        &self,
        content: &crate::collectibles::Content,
        players: &Players,
        state: &mut State,
        volumes: &mut super::super::prologue::volumes::State,
        participant: u16,
    ) -> Result<Vec<HostRpc>, replication::Error> {
        let Some(prologue) = self.prologue.as_deref() else {
            return Ok(vec![]);
        };
        self.project_world_spots_with_collectibles(
            volumes,
            players,
            self.published_membership.as_ref(),
            &self.event_state,
            state,
        )?;
        let memberships = volumes.reserve_normal(&prologue.volumes, players)?;
        let collectible_scene = nfs_content::assets::scene_key("levels/genesis01/collectibles");
        let activity_scene = nfs_content::assets::scene_key("levels/genesis01/activities");
        let mut leading = vec![];
        let mut collectible_gate = vec![];
        let mut activity_gate = vec![];
        for (index, (key, notification)) in prologue.mode_notifications.iter().enumerate() {
            let wanted = self
                .held_mode_matches(
                    &self.event_state,
                    state,
                    participant,
                    &notification.categories,
                    notification.all,
                )
                .ok_or(replication::Error::Unsupported)?;
            if wanted
                == state
                    .mode_notified
                    .get(&(participant, index))
                    .copied()
                    .unwrap_or(false)
            {
                continue;
            }
            let (scene, selector) = players
                .objects()
                .scene_endpoint(*key, notification.serializer)
                .ok_or(replication::Error::UnknownObject)?;
            let call = HostRpc::GameMode(crate::event_logic::call(
                players.objects(),
                scene,
                selector,
                u32::from(!wanted),
                None,
                nfs_world::game_mode::Arguments::None,
            )?);
            if *key == collectible_scene {
                collectible_gate.push(call);
            } else if *key == activity_scene {
                activity_gate.push(call);
            } else {
                leading.push(call);
            }
            state.mode_notified.insert((participant, index), wanted);
        }
        // The collectible gate follows the last collectible membership,
        // while the activities gate follows the activity subscriptions.
        let spot_endpoints: BTreeSet<_> = content
            .spots()
            .iter()
            .filter_map(|spot| {
                players
                    .objects()
                    .scene_endpoint(spot.volume.scene_key, spot.volume.serializer)
            })
            .collect();
        let last_spot = memberships.iter().rposition(|call| matches!(call, HostRpc::GameMode(call) if spot_endpoints.contains(&(call.target, call.selector))));
        for (index, call) in memberships.into_iter().enumerate() {
            leading.push(call);
            if last_spot == Some(index) {
                leading.append(&mut collectible_gate);
            }
        }
        leading.extend(collectible_gate);
        leading.extend(activity_gate);
        state.mode_notified.retain(|_, enabled| *enabled);
        Ok(leading)
    }
}
