// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The session's police pursuit (#409): the client's calls on the Cops
//! sub-level and the pursuit's ghosts are claimed here, passed to a
//! [`Session`] once per world tick, and its carriers go out through
//! [`wire`].
//!
//! The trigger: in all nine official fixture creations the client's Cops
//! sub-level selector 4 method 0 report `[Cops, cop, pursued]` comes
//! 0.05-0.24 s before the creation and names the creation's cop in 8 of 9
//! (research note "Pursuit specification - 2026-12-03" §11.7). Which report
//! starts a pursuit is untraced. INFERRED rule used here: the first report
//! naming one of this session's cops and one of its players' participants
//! while no pursuit lives starts one, created inactive with nothing
//! remembered, at the free-roam heat range of the completed outlaw chapters
//! (none completed: [`crate::pursuit::free_roam_range`] with 0; the chapter
//! count is NOT MODELLED). The mode's creation carriers go out in the
//! report's tick.
//!
//! NOT MODELLED: the client's logic events on the mode (the surrender
//! request) are not claimed yet. A finished pursuit completes the story
//! objectives its result satisfies; its REP, feedback messages and the
//! busted withdrawal from the bank are not applied.
use super::*;
use crate::pursuit::{
    self,
    session::{ClientInput, Ghost, Session, Start},
    wire,
};
use nfs_protocol::world::{
    BitSpan,
    rpc::{Envelope, Limits, RouteProfile},
};

/// The Cops sub-level's selector of the client's sighting report.
const SIGHTING_SELECTOR: u16 = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Claim {
    /// Cops sub-level selector 4 method 0 `[Cops, cop, pursued]`.
    Sighting {
        cop: u16,
        pursued: u16,
    },
    Input(ClientInput),
    /// A call on a pursuit ghost the session does not model.
    Dropped,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Lane {
    session: Option<(Session, wire::Live, u16)>,
    inputs: Vec<(u64, Claim)>,
    failed: bool,
}

fn route(body: BitSpan<'_>) -> Option<(Vec<u16>, u16, u32)> {
    let e = Envelope::decode(
        body,
        Limits {
            max_input_bits: 4096,
            max_references: 32,
            max_payload_bytes: 256,
        },
    )
    .ok()?;
    let r = e.route(RouteProfile::ClientSend).ok()?;
    Some((e.references().to_vec(), r.selector(), r.method_index()))
}

/// What one client call is to the pursuit lane, if anything.
pub(super) fn claim(
    players: &Players,
    cops: &[u16],
    live: Option<&wire::Live>,
    body: BitSpan<'_>,
) -> Option<Claim> {
    let (refs, selector, method) = route(body)?;
    let target = *refs.first()?;
    let cops_scene = players
        .objects()
        .scene(crate::traffic_content::population::COPS_SCENE);
    if Some(target) == cops_scene && selector == SIGHTING_SELECTOR && method == 0 {
        let &[_, cop, pursued] = refs.as_slice() else {
            return None;
        };
        let player = players.player_participants().any(|p| p == pursued);
        return (cops.contains(&cop) && player).then_some(Claim::Sighting { cop, pursued });
    }
    let live = live?;
    let role = live
        .ids
        .iter()
        .find_map(|(ghost, &id)| (id == target).then_some(*ghost))?;
    let method8 = u8::try_from(method).ok();
    Some(match (role, selector, method8) {
        (Ghost::Mode, 46, Some(method)) => match refs.get(1) {
            Some(&participant) => Claim::Input(ClientInput::Visibility {
                method,
                participant,
            }),
            None => Claim::Dropped,
        },
        (Ghost::Mode, 0, Some(method)) => Claim::Input(ClientInput::ModeRoot { method }),
        (Ghost::IllegalActivity, 1 | 4 | 8, Some(0)) => {
            Claim::Input(ClientInput::IllegalActivity {
                selector: selector as u8,
            })
        }
        _ => Claim::Dropped,
    })
}

impl PlayerListener {
    fn pursuit_hosting(&self) -> Option<std::sync::Arc<pursuit::Hosting>> {
        self.progression
            .as_ref()?
            .pursuit
            .as_ref()
            .map(|h| h.0.clone())
    }
    fn pursuit_cops(&self) -> Vec<u16> {
        self.traffic_population
            .as_ref()
            .map(|p| p.cops())
            .unwrap_or_default()
    }

    /// Claim a client call for the pursuit lane; it is applied at the next
    /// world tick at its arrival time.
    pub(super) fn pursuit_claims_rpc(&mut self, players: &Players, body: BitSpan<'_>) -> bool {
        if self.pursuit.failed || self.pursuit_hosting().is_none() {
            return false;
        }
        let cops = self.pursuit_cops();
        let live = self.pursuit.session.as_ref().map(|(_, live, _)| live);
        match claim(players, &cops, live, body) {
            Some(claim) => {
                if self.pursuit.inputs.len() < 256 {
                    self.pursuit.inputs.push((self.world_ms, claim));
                }
                true
            }
            None => false,
        }
    }

    /// Report a finished pursuit to the story: every pursuit objective its
    /// result completes (`Content::pursuit_objectives`, contracts compiled
    /// at start) is completed through the account worker, like an elapsed
    /// delay. Only a participant this connection owns is reported.
    ///
    /// NOT MODELLED: the busted withdrawal from the bank
    /// (`pursuitscoring_busted`, never observed on the wire), the result's
    /// REP and the authored feedback messages (escaped, busted, too short).
    fn report_pursuit(&mut self, finished: Option<(u16, pursuit::PursuitResult)>) {
        let Some((pursued, result)) = finished else {
            return;
        };
        let (Some(progression), Some(loaded)) = (&self.progression, &self.persistent) else {
            return;
        };
        let Some(player_index) =
            self.players
                .runtime_index(HOST_SELECTOR as u8, self.persona, pursued)
        else {
            return;
        };
        let objectives = match progression.pursuit_objectives(&result, loaded) {
            Ok(objectives) => objectives,
            Err(error) => {
                tracing::warn!(?error, "pursuit result not reported");
                return;
            }
        };
        for objective in objectives {
            tracing::info!(objective, pursued, "pursuit result completes an objective");
            self.story_pending
                .push_back(crate::net::items::story::Request {
                    participant: pursued,
                    player_index: u32::from(player_index),
                    progression: progression.clone(),
                    action: crate::net::items::story::Action::Complete { objective },
                });
        }
    }

    pub(in crate::net) fn disable_pursuit(&mut self) {
        self.pursuit.failed = true;
        self.pursuit.inputs.clear();
    }

    pub(in crate::net) fn advance_pursuit(
        &mut self,
        now_ms: u64,
    ) -> Result<(), replication::Error> {
        let Some(hosting) = self.pursuit_hosting() else {
            return Ok(());
        };
        if self.pursuit.failed || self.outbound.sections.len() >= MAX_PENDING {
            return Ok(());
        }
        let seconds = |ms: u64| ms as f64 / 1000.;
        let mut lane = self.pursuit.clone();
        let inputs = std::mem::take(&mut lane.inputs);
        let mut players = self.players.clone();
        let cops = self.pursuit_cops();
        let mut out = wire::Out::default();
        let mut finished = None;
        let carriers;
        match &mut lane.session {
            None => {
                let Some((cop, pursued)) = inputs.iter().find_map(|(_, claim)| match claim {
                    Claim::Sighting { cop, pursued } => Some((*cop, *pursued)),
                    _ => None,
                }) else {
                    self.pursuit = lane;
                    return Ok(());
                };
                let range =
                    pursuit::free_roam_range(&hosting.rules, 0).ok_or(replication::Error::Shape)?;
                let (session, created) = Session::start(Start {
                    rules: hosting.rules.clone(),
                    timings: hosting.timings.clone(),
                    now: seconds(now_ms),
                    pursued,
                    cop,
                    chase_flag: false,
                    range,
                    remembered: &[],
                    active: None,
                })
                .map_err(|_| replication::Error::Shape)?;
                tracing::info!(cop, pursued, "pursuit created on a cop sighting");
                carriers = created;
                lane.session = Some((session, wire::Live::default(), pursued));
            }
            Some((session, _, pursued)) => {
                let client: Vec<(f64, ClientInput)> = inputs
                    .iter()
                    .filter_map(|&(at, claim)| match claim {
                        Claim::Input(input) => Some((seconds(at.min(now_ms)), input)),
                        _ => None,
                    })
                    .collect();
                let frame = session
                    .frame(seconds(now_ms), &client)
                    .map_err(|_| replication::Error::Shape)?;
                for (n, taken) in frame.inputs.iter().enumerate() {
                    if let Err(refused) = taken {
                        tracing::info!(?refused, input = ?client[n].1, "pursuit input refused");
                    }
                }
                if let Some(result) = &frame.result {
                    tracing::info!(?result, "pursuit finished");
                    finished = Some((*pursued, *result));
                }
                carriers = frame.carriers;
            }
        }
        if let Some((session, live, pursued)) = &mut lane.session {
            let others: Vec<u16> = players
                .player_participants()
                .filter(|p| !cops.contains(p))
                .collect();
            for (at, carrier) in &carriers {
                hosting.wire.apply(
                    &mut players,
                    live,
                    &wire::Context {
                        pursued: *pursued,
                        cops: &cops,
                        others: &others,
                        seconds: *at,
                    },
                    carrier,
                    &mut out,
                )?;
            }
            if session.finished() {
                tracing::info!("pursuit ghosts deleted");
                lane.session = None;
            }
        }
        if out.records.is_empty() && out.calls.is_empty() && out.deleted.is_empty() {
            self.pursuit = lane;
            self.report_pursuit(finished);
            return Ok(());
        }
        let entries = traffic::ai_entries(out.records, &[], out.calls, out.deleted)?;
        if entries.len() > MAX_PENDING.saturating_sub(self.outbound.entries.len()) {
            return Ok(());
        }
        self.players = players;
        self.pursuit = lane;
        self.queue_entries(entries);
        self.report_pursuit(finished);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
