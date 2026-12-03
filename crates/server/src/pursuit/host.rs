// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The host decisions that follow a client report (#409, police round 2):
//! a [`Host`] wraps one [`Pursuit`] and turns the pursued client's reports
//! into the machine's inputs, with the installed escape and cooldown
//! timings ([`EscapeTimings`]). Sans-IO like the machine: the caller passes
//! the time and the decoded reports and gets the outputs in order.
//!
//! Grounding (research note "Pursuit specification — 2026-12-03", section
//! 11; `tools/conformance/pursuit_rules.py` over the nine official
//! fixtures and the grounding timelines of all decoded episodes). Every
//! rule is INFERRED: it matches the official rows, the client and host code
//! that decide it are not traced.
//!
//! - Offences: every CopSmash, VehicleCollision, ObjectSmash and
//!   VehicleNearMiss fine of the nine fixtures follows a client report on
//!   the pursuit's `illegalactivityplb` (selectors 4, 8, 1 and the
//!   near-miss call) 0.08-0.54 s later (141 reports fined, no fine without
//!   a report). A report is fined at the descriptor amount unless the
//!   action's FineLimit applies (7 reports) or the pursuit is in cooldown
//!   or has ended (7 reports, none fined). Three reports while spotted are
//!   not fined officially and are fined here (unexplained). The official
//!   amount is sometimes uplifted by 10 % or 25 % rounded to 5 (CopSmash
//!   165 and 190 for 150): the near/far cop influence, which needs the
//!   cops' distance from the host's own cop simulation; NOT MODELLED, the
//!   base amount is used.
//! - Visibility: the client reports each cop that starts (TargetVisibility
//!   selector 46 method 2) or stops (method 3) seeing the racer. The
//!   cooldown starts `TimeHiddenUntilCooldown` (4.0 s) after no cop sees the
//!   racer, and never earlier than `TimeBeforeCooldownAllowed +
//!   TimeHiddenUntilCooldown` (9.0 s) after the mode's creation. Of the 36
//!   official cooldowns the reports can measure, 33 come 0.0-0.4 s (one
//!   0.58 s) after that prediction, nine of them on the creation bound
//!   (9.0-9.1 s after creation); three come 0.35-2.8 s early, which fits
//!   the host removing a cop itself when it despawns or crashes
//!   ([`Report::CopRemoved`], its own decision: drag ep4's cops 4046 and
//!   5391 stop reporting for 350 s without a method 3).
//! - Re-spot: during cooldown, seeing time accumulates and the chase
//!   resumes once it reaches `MinSpottedTime` (0.5 s); the official re-spots
//!   come 0.2-1.0 s after the first report, a few up to 2.7 s, the
//!   distance-scaled spotted time up to `MaxSpottedTime` (3.0 s), which
//!   needs the cops' distance; NOT MODELLED beyond the minimum.
//! - Surrender: the client's request (LOGIC entity 2 event 3762967).
//!
//! NOT decided here (no client report precedes them; they follow the host's
//! cop simulation, which is not traced): creation, activation, the
//! behaviour fines (Speeding, ExcessiveSpeeding, ObeyingSpeedLimit,
//! WrongWayDriving, Hooning, Racing), Spotted, CopJoin, the roadblock
//! fines, ResistedArrest and the busting meter. The caller supplies them
//! through [`Host::pursuit_mut`].
use super::{Output, Pursuit, Refused, State};
use nfs_content::pursuit::{Action, EscapeTimings};
use std::collections::BTreeSet;

/// Bound on the cops one pursuit tracks (the official episodes name at most
/// a few dozen; drag ep4 has 53 patrol goals).
pub const MAX_COPS: usize = 64;

/// A client offence report on the pursuit's `illegalactivityplb`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Offence {
    /// Client selector 4 (RpcBool, method 0).
    CopSmash,
    /// Client selector 8 (RpcBool, method 0).
    VehicleCollision,
    /// Client selector 1 (method 0).
    ObjectSmash,
    /// The near-miss call (its selector is not read by the decoder).
    NearMiss,
}
impl Offence {
    pub fn action(self) -> Action {
        match self {
            Self::CopSmash => Action::CopSmash,
            Self::VehicleCollision => Action::VehicleCollision,
            Self::ObjectSmash => Action::ObjectSmash,
            Self::NearMiss => Action::VehicleNearMiss,
        }
    }
}

/// What the pursued client reported, or a cop the host removed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Report {
    /// TargetVisibility method 2 naming this cop participant.
    CopSees(u16),
    /// TargetVisibility method 3 naming this cop participant.
    CopLost(u16),
    /// The host despawned or lost this cop (its own decision).
    CopRemoved(u16),
    Offence(Offence),
    /// The client's surrender request (LOGIC entity 2 event 3762967).
    SurrenderRequest,
}

/// What a report did besides its outputs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    Applied,
    /// An offence during cooldown or after the end: no fine (official: 7
    /// reports, none fined).
    Inactive,
}

/// One pursuit and the client reports that drive it.
#[derive(Clone, Debug)]
pub struct Host {
    pursuit: Pursuit,
    timings: EscapeTimings,
    seeing: BTreeSet<u16>,
    /// When no cop last saw the racer (the creation until a cop reports).
    hidden_since: f64,
    /// Seeing time accumulated in the current cooldown, and when the
    /// current seeing stretch began.
    spotted: f64,
    seeing_since: Option<f64>,
}

impl Host {
    pub fn new(pursuit: Pursuit, timings: EscapeTimings) -> Result<Self, Refused> {
        let floats = [
            timings.time_hidden_until_cooldown,
            timings.time_before_cooldown_allowed,
            timings.min_spotted_time,
        ];
        if floats.iter().any(|v| !v.is_finite() || *v < 0.0) {
            return Err(Refused::Range);
        }
        let hidden_since = pursuit.created();
        Ok(Self {
            pursuit,
            timings,
            seeing: BTreeSet::new(),
            hidden_since,
            spotted: 0.0,
            seeing_since: None,
        })
    }

    pub fn pursuit(&self) -> &Pursuit {
        &self.pursuit
    }
    /// The host's own decisions (activation, behaviour fines, busts).
    pub fn pursuit_mut(&mut self) -> &mut Pursuit {
        &mut self.pursuit
    }
    pub fn seeing(&self) -> &BTreeSet<u16> {
        &self.seeing
    }

    /// When the cooldown falls due while active and unseen.
    fn lost_sight_due(&self) -> Option<f64> {
        if self.pursuit.state() != State::Active || !self.seeing.is_empty() {
            return None;
        }
        let hidden = f64::from(self.timings.time_hidden_until_cooldown);
        let allowed = f64::from(self.timings.time_before_cooldown_allowed);
        Some((self.hidden_since + hidden).max(self.pursuit.created() + allowed + hidden))
    }
    fn spotted_at(&self, now: f64) -> f64 {
        self.spotted + self.seeing_since.map_or(0.0, |s| (now - s).max(0.0))
    }

    /// Run the clock: the machine's timed outputs, then a cooldown or a
    /// re-spot that has fallen due.
    pub fn advance(&mut self, now: f64) -> Result<Vec<Output>, Refused> {
        let mut next = self.clone();
        let out = next.advance_now(now)?;
        *self = next;
        Ok(out)
    }
    fn advance_now(&mut self, now: f64) -> Result<Vec<Output>, Refused> {
        let mut out = self.pursuit.advance(now)?;
        if self.lost_sight_due().is_some_and(|due| due <= now) {
            out.extend(self.pursuit.lost_sight(now)?);
            self.spotted = 0.0;
            self.seeing_since = None;
        }
        if self.pursuit.state() == State::Cooldown
            && self.spotted_at(now) >= f64::from(self.timings.min_spotted_time)
        {
            out.extend(self.pursuit.respotted(now)?);
            self.spotted = 0.0;
        }
        Ok(out)
    }

    /// Apply one report at `now` (the clock runs first).
    pub fn report(&mut self, now: f64, report: Report) -> Result<(Vec<Output>, Effect), Refused> {
        let mut next = self.clone();
        let result = next.report_now(now, report)?;
        *self = next;
        Ok(result)
    }
    fn report_now(&mut self, now: f64, report: Report) -> Result<(Vec<Output>, Effect), Refused> {
        let mut out = self.advance_now(now)?;
        let cooling = self.pursuit.state() == State::Cooldown;
        match report {
            Report::CopSees(cop) => {
                if !self.seeing.contains(&cop) && self.seeing.len() >= MAX_COPS {
                    return Err(Refused::Bound);
                }
                if self.seeing.is_empty() && cooling {
                    self.seeing_since = Some(now);
                }
                self.seeing.insert(cop);
            }
            Report::CopLost(cop) | Report::CopRemoved(cop) => {
                if self.seeing.remove(&cop) && self.seeing.is_empty() {
                    self.hidden_since = now;
                    if let Some(since) = self.seeing_since.take() {
                        self.spotted += (now - since).max(0.0);
                    }
                }
            }
            Report::Offence(offence) => {
                if cooling || self.pursuit.state() == State::Ended {
                    return Ok((out, Effect::Inactive));
                }
                let action = offence.action();
                let amount = self.pursuit.rules.fine(action).amount;
                out.extend(self.pursuit.fine(now, action, amount)?);
            }
            Report::SurrenderRequest => out.extend(self.pursuit.surrender(now)?),
        }
        // A report can make a re-spot fall due at once (seeing time already
        // accumulated) or open the hidden stretch that ends in a cooldown.
        out.extend(self.advance_now(now)?);
        Ok((out, Effect::Applied))
    }
}

#[cfg(test)]
mod tests;
