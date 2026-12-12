// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::{Ghost, Lane, pursuit};
use nfs_diagnostics::Diagnostic;
use serde::Serialize;

#[derive(Serialize)]
struct Officer {
    id: u16,
    sight: &'static str,
    chasing: bool,
    distance_m: Option<f32>,
    crashed: bool,
}

#[derive(Serialize)]
struct EscapeSample {
    participant: u16,
    mode: u16,
    phase: &'static str,
    world_ms: u64,
    hidden_seconds_left: f32,
    holds: pursuit::host::EscapeHolds,
    spotter: Option<u16>,
    officers: Vec<Officer>,
}

impl Diagnostic for EscapeSample {
    const NAME: &'static str = "pursuit.escape_sample";
}

impl Lane {
    /// Called only on accepted updates. Phase changes are immediate. A steady
    /// chase gets two samples per four-second hidden-time window.
    pub(super) fn log_escape(&mut self, now_ms: u64) {
        use pursuit::{State, host::Sight};

        let Some((session, live, participant)) = &self.session else {
            self.logged_escape = None;
            return;
        };
        let Some(&mode) = live.ids.get(&Ghost::Mode) else {
            return;
        };
        let state = session.state();
        if self.logged_escape.is_some_and(|(previous, phase, time)| {
            previous == mode && phase == state && now_ms.saturating_sub(time) < 2000
        }) {
            return;
        }
        self.logged_escape = Some((mode, state, now_ms));
        let host = session.host();
        let officers = host
            .listed()
            .iter()
            .map(|(&id, sight)| Officer {
                id,
                sight: match sight {
                    Sight::Added => "unreported",
                    Sight::Lost => "lost",
                    Sight::Sees => "sees",
                },
                chasing: session.chasing().contains(&id),
                distance_m: host.cop_distance(id),
                crashed: host.crashed(id),
            })
            .collect();
        EscapeSample {
            participant: *participant,
            mode,
            phase: match state {
                State::Spotted => "spotted",
                State::Active => "active",
                State::Cooldown => "cooldown",
                State::Ended => "ended",
            },
            world_ms: now_ms,
            hidden_seconds_left: host.hidden(),
            holds: host.escape_holds(),
            spotter: host.spotter(),
            officers,
        }
        .emit();
    }
}
