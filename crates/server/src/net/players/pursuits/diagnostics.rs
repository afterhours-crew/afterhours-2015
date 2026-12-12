// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::{Ghost, Lane, pursuit};
use nfs_diagnostics::Diagnostic;
use serde::Serialize;

fn world_ms(seconds: f64) -> u64 {
    (seconds * 1000.0).round() as u64
}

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
    host_frame_ms: Option<u64>,
    hidden_seconds_left: f32,
    holds: pursuit::host::EscapeHolds,
    spotter: Option<u16>,
    officers: Vec<Officer>,
}

impl Diagnostic for EscapeSample {
    const NAME: &'static str = "pursuit.escape_sample";
}

/// A client's sight or spotter report and the decision made for that input.
#[derive(Serialize)]
pub(super) struct VisibilityReport {
    participant: u16,
    mode: u16,
    world_ms: u64,
    method: u8,
    report: &'static str,
    officer: Option<u16>,
    outcome: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<pursuit::Refused>,
}

impl Diagnostic for VisibilityReport {
    const NAME: &'static str = "pursuit.visibility_report";
}

impl VisibilityReport {
    pub(super) fn from_input(
        racer: u16,
        live: &pursuit::wire::Live,
        at: f64,
        input: pursuit::session::ClientInput,
        decision: Result<pursuit::session::Taken, pursuit::Refused>,
    ) -> Option<Self> {
        use pursuit::{
            host::Effect,
            session::{ClientInput, Taken},
        };

        let ClientInput::Visibility {
            method,
            participant,
        } = input
        else {
            return None;
        };
        let report = match (method, participant) {
            (2, _) => "sees",
            (3, _) => "lost",
            (4, 0) => "spotter_clear",
            (4, _) => "spotter_set",
            _ => "unknown",
        };
        let outcome = match decision {
            Ok(Taken::Report(Effect::Applied)) => "applied",
            Ok(Taken::Report(Effect::NotListed)) => "not_listed",
            Ok(Taken::Report(Effect::Inactive)) => "inactive",
            Ok(_) => "ignored",
            Err(_) => "refused",
        };
        Some(Self {
            participant: racer,
            mode: *live.ids.get(&Ghost::Mode)?,
            world_ms: world_ms(at),
            method,
            report,
            officer: (participant != 0).then_some(participant),
            outcome,
            reason: decision.err(),
        })
    }
}

impl Lane {
    /// Called only on accepted updates. Phase changes are immediate. A steady
    /// chase gets two samples per four-second hidden-time window.
    pub(super) fn log_escape(&mut self, now_ms: u64, reports: Vec<VisibilityReport>) {
        use pursuit::{State, host::Sight};

        for report in reports {
            report.emit();
        }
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
            host_frame_ms: host.last_frame().map(world_ms),
            hidden_seconds_left: host.hidden(),
            holds: host.escape_holds(),
            spotter: host.spotter(),
            officers,
        }
        .emit();
    }
}
