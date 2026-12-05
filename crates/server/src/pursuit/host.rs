// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The host decisions that follow a client report (#409, police round 2):
//! a [`Host`] wraps one [`Pursuit`] and turns the pursued client's reports
//! into the machine's inputs, with the installed escape and cooldown
//! timings ([`EscapeTimings`]). Sans-IO like the machine: the caller passes
//! the time and the decoded reports and gets the outputs in order.
//!
//! Frame convention: a report carries its arrival time. The caller applies
//! every report received since the last frame, in arrival order and at its
//! arrival time, and only then advances the clock to the frame;
//! [`Host::frame`] does both. The clock never runs backwards (the machine
//! refuses it), so a report held until after `advance(frame)` could only be
//! applied at the frame time, later than it arrived. That moves decisions:
//! in Manu mode 4920 cop 3516 sees the racer again 0.042 s before the
//! creation bound, and the official host started no cooldown; applied at
//! the next 100 ms frame instead, the report lets the bound start one.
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
//!   or has ended (7 reports, none fined). The FineLimit is not applied
//!   here: it is the racer's one limiter 0x14462ca20 (TRACED, shared by
//!   the plb stage, the pursuit and after it), which lives in the racer's
//!   [`super::tracker::Tracker`]; the caller passes every
//!   [`Report::Offence`] through it first and reports only a passed one
//!   (`net::players::pursuits`). The plb's events reach onActionDetected
//!   through the IllegalActivityInterface's event map (TRACED, 0x14462d090
//!   -> 0x14462d1d6; the docs of `Pursuit::charge_and_publish`); which
//!   client call carries which event is the fixtures' correlation. Over
//!   the nine fixtures the tracker's limiter on report times refuses
//!   exactly the 7 limited reports and passes the 141 fined ones (research
//!   spec §11.15; test `the_fixtures_limited_reports_never_reach_the_host`
//!   on the three fixtures with limited reports). The
//!   cooldown and ended rule stays
//!   INFERRED from the 7 reports: onActionDetected's pursuit path calls the
//!   limiter and then fineAdd with no state test of its own
//!   (0x1446301ec-0x144630248); fineAdd 0x144600e80 returns at once when
//!   the pursuit object's (`rec+0x68`) byte `+0x1f0` is 0 or its handle
//!   `+0x1f8` is null
//!   (0x144600e94-0x144600ebd), which may be that rule, but what sets the
//!   byte is NOT TRACED. A refused report has still moved the limiter's
//!   slot (the limiter runs before fineAdd). Three reports while spotted are
//!   not fined officially and are fined here (unexplained). The official
//!   amount is sometimes uplifted by 10 % or 25 % rounded to 5 (CopSmash
//!   165 and 190 for 150): the near/far cop influence, which needs the
//!   cops' distance from the host's own cop simulation; NOT MODELLED, the
//!   base amount is used. A fine charged while spotted only shrinks the
//!   activation top-up to 500 ([`Pursuit::activate`]) until the total
//!   passes 500, so the spotted fines count only above that. Together the
//!   two choices put the total of drag ep2 20 above the official one (520
//!   before the `[36]`, no top-up, against the official 500), drag ep4 185
//!   below (uplifts) and MRO ep3 210 below (its 275 spotted total is
//!   topped up to 500 as officially; the uplifts remain): those three
//!   fixtures cannot match an exact `total_fine` with this host.
//! - Visibility: the client reports each cop that starts (TargetVisibility
//!   selector 46 method 2) or stops (method 3) seeing the racer. The
//!   cooldown starts `TimeHiddenUntilCooldown` (4.0 s) after no cop sees the
//!   racer, and never earlier than `TimeBeforeCooldownAllowed +
//!   TimeHiddenUntilCooldown` (9.0 s) after the mode's creation. Of the 42
//!   official cooldowns, 33 come 0.0-0.4 s (one 0.58 s) after that
//!   prediction, nine of them on the creation bound (9.0-9.1 s after
//!   creation), and three 0.35-2.8 s early. Drag ep4's cops 4046 and 5391
//!   send a method 2 and then nothing for 350 s; taken as removed at that
//!   report, five of its six cooldowns come 0.10-0.23 s after the
//!   prediction and one 3.8 s early. The early ones fit the host removing
//!   a cop itself when it despawns or crashes ([`Report::CopRemoved`], its
//!   own decision). The hidden time counts from the activation at the
//!   earliest: UNTRACED choice; none of the 24 decoded activations came
//!   more than 0.5 s after creation with no cop seeing (the ignored-prompt
//!   ones all had one), so none separates it from counting from creation;
//!   it keeps a late activation from cooling down in its own frame. Method 4 of the same selector (drag
//!   ep4 four calls, E1026 mode 985 two) names a participant that is not
//!   the chased racer and then the null reference; its meaning is not
//!   traced and no [`Report`] carries it (NOT MODELLED).
//! - Re-spot (INFERRED from one data point, and contradicted at the
//!   maximum): during cooldown, seeing time accumulates and the chase
//!   resumes once it reaches `MinSpottedTime` (0.5 s). Accumulation is
//!   chosen from drag ep2's 52.202 re-spot alone (its continuous stretch
//!   from 51.985 is 0.217 s, below the minimum). Drag ep4's 939.303
//!   re-spot comes after 3.363 s of accumulated seeing time, past
//!   `MaxSpottedTime` 3.0 (3.029 s counted per stretch from the m2 at
//!   936.274), and its 957.801 re-spot after 3.026 s accumulated against
//!   2.593 s continuous, so neither model fits both fixtures. The official
//!   re-spots
//!   come 0.2-1.0 s after the first report, a few up to 2.7 s, and drag
//!   ep4's five (its silent cops removed as above) after 0.86-3.36 s of
//!   seeing time, so the host re-spots there up to 2.9 s of seeing time
//!   early: the distance-scaled spotted time up to `MaxSpottedTime`
//!   (3.0 s), which needs the cops' distance; NOT MODELLED beyond the
//!   minimum. Seeing time counts only inside a cooldown: every cooldown,
//!   the host's own or one the caller starts through
//!   [`Host::pursuit_mut`], starts it at zero, counting a cop that already
//!   sees from the first clock step after.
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
    /// An offence the racer's limiter already passed (module docs: the
    /// host applies no FineLimit of its own).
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
    /// Whether the pursuit was in cooldown at the last clock step: seeing
    /// time restarts on every change.
    cooling: bool,
    /// Seeing time accumulated in the current cooldown, and when the
    /// current seeing stretch of the cooldown began.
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
        let cooling = pursuit.state() == State::Cooldown;
        Ok(Self {
            pursuit,
            timings,
            seeing: BTreeSet::new(),
            hidden_since,
            cooling,
            spotted: 0.0,
            seeing_since: None,
        })
    }

    pub fn pursuit(&self) -> &Pursuit {
        &self.pursuit
    }
    /// The host's own decisions (activation, behaviour fines, busts). A
    /// cooldown or re-spot decided here is picked up at the next clock step.
    /// A fine given through [`Pursuit::fine`] must have passed the racer's
    /// limiter ([`super::tracker::Tracker::offence`]) already; nothing here
    /// enforces it (the fines that pass it officially and are NOT MODELLED:
    /// [`Pursuit::fine`]).
    pub fn pursuit_mut(&mut self) -> &mut Pursuit {
        &mut self.pursuit
    }
    pub fn seeing(&self) -> &BTreeSet<u16> {
        &self.seeing
    }

    /// When the cooldown falls due while active and unseen: the hidden time
    /// counts from the activation at the earliest (module docs).
    fn lost_sight_due(&self) -> Option<f64> {
        if self.pursuit.state() != State::Active || !self.seeing.is_empty() {
            return None;
        }
        let hidden = f64::from(self.timings.time_hidden_until_cooldown);
        let allowed = f64::from(self.timings.time_before_cooldown_allowed);
        let start = self
            .pursuit
            .activated()
            .map_or(self.hidden_since, |a| a.max(self.hidden_since));
        Some((start + hidden).max(self.pursuit.created() + allowed + hidden))
    }
    fn spotted_at(&self, now: f64) -> f64 {
        self.spotted + self.seeing_since.map_or(0.0, |s| (now - s).max(0.0))
    }
    /// Follow a change into or out of cooldown, whoever decided it: the
    /// seeing time restarts, from `now` if a cop already sees the racer. On
    /// leaving a cooldown with no cop seeing (only a caller's re-spot through
    /// [`Self::pursuit_mut`] can do that; the host re-spots on seeing time)
    /// the hidden time restarts too, at the clock step that follows it, so
    /// the next cooldown falls due
    /// `TimeHiddenUntilCooldown` later instead of at the next clock step.
    /// UNTRACED choice: no official re-spot came with nobody seeing.
    fn sync(&mut self, now: f64) {
        let cooling = self.pursuit.state() == State::Cooldown;
        if cooling != self.cooling {
            self.cooling = cooling;
            self.spotted = 0.0;
            self.seeing_since = (cooling && !self.seeing.is_empty()).then_some(now);
            if !cooling && self.seeing.is_empty() {
                self.hidden_since = now;
            }
        }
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
        self.sync(now);
        if self.lost_sight_due().is_some_and(|due| due <= now) {
            out.extend(self.pursuit.lost_sight(now)?);
            self.sync(now);
        }
        if self.cooling && self.spotted_at(now) >= f64::from(self.timings.min_spotted_time) {
            out.extend(self.pursuit.respotted(now)?);
            self.sync(now);
        }
        Ok(out)
    }

    /// Apply one report at its arrival time `now` (the clock runs first).
    /// Apply every report that arrived before a frame ahead of
    /// `advance(frame)`, or use [`Self::frame`] (module docs).
    pub fn report(&mut self, now: f64, report: Report) -> Result<(Vec<Output>, Effect), Refused> {
        let mut next = self.clone();
        let result = next.report_now(now, report)?;
        *self = next;
        Ok(result)
    }
    fn report_now(&mut self, now: f64, report: Report) -> Result<(Vec<Output>, Effect), Refused> {
        let mut out = self.advance_now(now)?;
        match report {
            Report::CopSees(cop) => {
                if !self.seeing.contains(&cop) && self.seeing.len() >= MAX_COPS {
                    return Err(Refused::Bound);
                }
                if self.seeing.is_empty() && self.cooling {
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
                if self.cooling || self.pursuit.state() == State::Ended {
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

    /// One host frame: every report received since the last frame at its
    /// arrival time, in order, then the clock to `now`. Each report is
    /// applied on its own and all-or-nothing ([`Self::report`]): a refused
    /// one (out of order, after `now`, a surrender once active, a cop past
    /// [`MAX_COPS`]) changes nothing and the rest still apply. The result
    /// has every output with the time it was decided and, per report in
    /// input order, its [`Effect`] or why it was refused. Only a frame time
    /// before the host's clock refuses the whole frame (nothing applied).
    pub fn frame(&mut self, now: f64, reports: &[(f64, Report)]) -> Result<Frame, Refused> {
        if !now.is_finite() || now < self.pursuit.now {
            return Err(Refused::Time);
        }
        let mut frame = Frame::default();
        for &(at, report) in reports {
            let result = if at > now {
                Err(Refused::Time)
            } else {
                self.report(at, report)
            };
            frame.reports.push(result.map(|(produced, effect)| {
                frame.outputs.extend(produced.into_iter().map(|o| (at, o)));
                effect
            }));
        }
        let produced = self.advance(now)?;
        frame.outputs.extend(produced.into_iter().map(|o| (now, o)));
        Ok(frame)
    }
}

/// What one [`Host::frame`] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// Every output with the time it was decided, in order.
    pub outputs: Vec<(f64, Output)>,
    /// Per report, in input order: its effect, or why it was refused.
    pub reports: Vec<Result<Effect, Refused>>,
}
impl Frame {
    /// The input indexes of the refused reports.
    pub fn refused(&self) -> impl Iterator<Item = (usize, Refused)> + '_ {
        self.reports
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.err().map(|e| (i, e)))
    }
}

#[cfg(test)]
mod tests;
