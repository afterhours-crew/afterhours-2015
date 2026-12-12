// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Capture the race state before removal, emit only once the transition succeeds.
use super::{Exit, Phase, Race};
use nfs_diagnostics::Diagnostic;
use serde::Serialize;

#[derive(Serialize)]
pub(super) struct Finished {
    pub participant: u16,
    pub event_id: u32,
    pub standard_event_id: u32,
    pub prior_phase: Phase,
    pub position: i32,
    pub race_ms: i32,
    pub score: Option<i32>,
    pub reward_batch: Option<u64>,
}
impl Diagnostic for Finished {
    const NAME: &'static str = "race.finished";
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Retirement {
    StateFailed,
    ParticipantInactive,
    RestartRelocation,
    LeaveProcessed,
}

#[derive(Serialize)]
pub(super) struct Retired {
    participant: u16,
    event_id: u32,
    prior_phase: Phase,
    next_checkpoint: usize,
    exit: Option<Exit>,
    reason: Retirement,
    busted: bool,
}
impl Retired {
    pub fn capture(participant: u16, race: &Race, reason: Retirement) -> Self {
        Self {
            participant,
            event_id: race.event_id,
            prior_phase: race.phase,
            next_checkpoint: race.next,
            exit: race.exit,
            reason,
            busted: race.busted,
        }
    }
}
impl Diagnostic for Retired {
    const NAME: &'static str = "race.retired";
}
