// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Drift contest opponents: the host runs the contest's score logic for each
//! opponent on its own car (official E1026 029: AI scores beside the
//! player's). The sessions are host-local: no entity, no replication.
use super::*;

/// A car without a movement report for this long is held at rest: its last
/// sample would otherwise keep a drift scoring (offline E1026 contest
/// replay: a 14 s sample gap kept one opponent drifting to 64407).
const REST_AFTER_MS: u64 = 500;

#[derive(Clone, Debug)]
pub(in crate::net::players) struct DriftAi {
    pub owner: u16,
    pub which: Which,
    pub session: Session,
    pub last_ms: u64,
}

impl PlayerListener {
    /// Start and retire opponents' score logics with their contests and
    /// return each one's inputs for this advance.
    pub(super) fn advance_drift_ai(
        &self,
        content: &Content,
        players: &Players,
        state: &mut State,
        reported: &BTreeSet<u16>,
        now_ms: u64,
    ) -> Result<BTreeMap<u16, Inputs>, replication::Error> {
        let desired = self.event_drift_racers();
        state.drift_ai.retain(|p, ai| {
            desired
                .iter()
                .any(|r| r.participant == *p && r.owner == ai.owner)
        });
        let mut inputs = BTreeMap::new();
        for racer in desired {
            let Some(which) = content.event_logic_kind(racer.event_id) else {
                continue;
            };
            let mut sample = idle_inputs(u64::from(racer.participant), now_ms);
            if let Ok(physics) =
                players.ai_vehicle_physics(HOST_SELECTOR as u8, self.persona, racer.car_key)
            {
                sample.vehicle = Some(
                    Vehicle::from_physics(u32::from(racer.vehicle), &physics)
                        .map_err(fail("drift opponent physics"))?,
                );
            }
            if !state.drift_ai.contains_key(&racer.participant) {
                if state.drift_ai.len() >= nfs_world::replication::players::ai::MAX_AI {
                    return Err(replication::Error::Bound);
                }
                let (session, _) = content
                    .start_logic(which, &sample, &state.delays, false)
                    .map_err(fail("drift opponent start"))?;
                state.drift_ai.insert(
                    racer.participant,
                    DriftAi {
                        owner: racer.owner,
                        which,
                        session,
                        last_ms: now_ms,
                    },
                );
                tracing::info!(
                    participant = racer.participant,
                    owner = racer.owner,
                    "drift contest opponent score started"
                );
            }
            let ai = state
                .drift_ai
                .get_mut(&racer.participant)
                .ok_or(replication::Error::Shape)?;
            if reported.contains(&racer.vehicle) {
                ai.last_ms = now_ms;
            }
            if now_ms > ai.last_ms + REST_AFTER_MS
                && let Some(vehicle) = sample.vehicle.as_mut()
            {
                vehicle.velocity = [0.; 3];
                vehicle.angular_velocity = [0.; 3];
            }
            inputs.insert(racer.participant, sample);
        }
        Ok(inputs)
    }
}
