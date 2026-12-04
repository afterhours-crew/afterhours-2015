// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The escape game mode's host rules for one pursued participant (#409), as
//! a sans-IO state machine: the caller passes time and the decided inputs,
//! and gets back what the host publishes, in order. No socket, clock, ghost
//! or random source lives here.
//!
//! Grounding (research note "Pursuit specification — 2026-12-03", official
//! decodes `Outlaw missions & Drag races`, `ref-mro`, `ref-manu`,
//! `ref-e1026`; installed content through [`nfs_content::pursuit::Rules`]):
//!
//! - creation: the FineSnapshot `values [heat, minimum, maximum]` and one
//!   entry per fined action in action order (observed);
//! - fines: the total is the snapshot plus every fine; field 16 is the heat
//!   of the total clamped to the range (observed on every non-activation
//!   change);
//! - activation `[36]`: field 16 takes the activation heat in the same row,
//!   then the cause's fines top the total up to 500 (observed order, rule
//!   inferred: [`nfs_content::pursuit::Activation`]);
//! - the periodic fine (action 18, amount 0) every `PeriodicFineTime` while
//!   the pursuit is active and not in cooldown (observed: drag 837.882, then
//!   4.699-5.301 s apart outside cooldown in drag ep2, MRO ep2 and MRO ep3;
//!   28 periodic fines in drag ep2 and 54 in MRO ep3 match their active time
//!   less the cooldowns). Restarting the period on a re-spot is inferred;
//! - cooldown: `evade_seconds(heat)` after the cops lose sight, then code 3
//!   (matched, see [`nfs_content::pursuit::Rules::evade_seconds`]);
//! - busted: code 1, then the result phases at `TimeInSummary` and
//!   `TimeInFine` (observed tags 1, 2, 4 at 0, 6.0, 12.0 s), the bank
//!   withdrawal of `min(fine, balance)` (content: `pursuitscoring_busted`);
//! - surrender: code 2 on the client's request while not active and at or
//!   below `SurrenderHeatLevelThreshold` (inferred: code 2 only follows the
//!   client's event 3762967 and only in pursuits without activation).
//!
//! NOT MODELLED here, and not traced in the client: what detects an
//! offence and its amount (the near/far cop uplift), what decides
//! activation, losing sight, re-spotting and the busting meter, the police
//! vehicles (host-simulated: drag ep2 police vehicle 2400 has 243 host
//! updates and no client update), their goals, dispatch and roadblocks, and
//! the escape REP credit. The caller supplies those decisions; this module
//! only applies the rules that follow from them.
use nfs_content::progression::pursuits::ScoreTag;
use nfs_content::pursuit::{Action, Activation, HeatRange, Limit, Rules};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// `surrenderedgamemodestateprefab` Delay before the mode ends (official
/// deletions 1.1-1.2 s after code 2: the delay plus host frames).
pub const SURRENDERED_DELAY: f64 = 1.0;
/// `evadedgamemodestateprefab` Sequence length (official: Chase value 0 about
/// 3.6 s after code 3; deletion 3.7-4.4 s after it, the extra untraced).
pub const EVADED_SEQUENCE: f64 = 3.6;
/// Bound on one fine and on the total (the official maximum total is about
/// 23,040; `HeatLevels` ends at 1,000,000).
pub const MAX_FINE: i32 = 1_000_000;
pub const MAX_TOTAL: i64 = 100_000_000;
/// Bound on distinct snapshot entries (the wire count is a signed byte).
pub const MAX_ENTRIES: usize = 20;

/// The outcome code on the mode's logic entity 5 (34 official episodes).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
#[repr(u8)]
pub enum Outcome {
    Busted = 1,
    /// Inferred meaning (see the module docs).
    Surrendered = 2,
    Evaded = 3,
}

/// The creation FineSnapshot: `values [heat, minimum, maximum]`, entries
/// `(action, 1, amount)` in action order (the middle value is 1 in every
/// official snapshot; its meaning is untraced).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Snapshot {
    pub values: [i8; 3],
    pub entries: Vec<(Action, i32)>,
}

/// What the host publishes, in order. Wire carriers (official decodes):
/// `Created` = illegalactivityplb then the mode and its three plbs with
/// field 16 = `values[0]`; `Activated` = entity 2 `[36]` with fields 9/10
/// false and 12 true; `Heat` = field 16; `Fine` = selector 12; cooldown =
/// entity 1 `[47,48,50]` and `CopMap []`; re-spot = `[54,56,57]`; `Ended` =
/// entity 5 with the code; `ResultTag` = `gameplay/tests/bustedtestsequence`
/// PursuitResult; `Deleted` = the mode's deletion.
#[derive(Clone, Debug, PartialEq)]
pub enum Output {
    Created(Snapshot),
    Activated,
    Heat(usize),
    Fine {
        action: Action,
        amount: i32,
    },
    CooldownStarted {
        seconds: f32,
    },
    CooldownAborted,
    Ended(Outcome),
    /// `words [balance, total fine]`: `words[1]` is the total (observed MRO
    /// ep2: 1200); `words[0]` being the bank balance is inferred.
    ResultTag {
        words: [u32; 2],
        tag: u8,
    },
    /// The busted fine taken from the bank: `min(total, balance)`.
    Withdrawal(i64),
    Deleted,
}

/// An input the rules refuse in the current state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refused {
    Range,
    Bound,
    /// The pursuit has already ended.
    Ended,
    /// The input does not apply in this phase (e.g. a re-spot outside
    /// cooldown, a surrender after activation).
    Phase,
    /// Time went backwards.
    Time,
}

/// The pursuit's phase as the host's report rules see it ([`host`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    /// Created, not yet active (heat below the activation heat, or the
    /// surrender prompt still open).
    Spotted,
    Active,
    Cooldown,
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Spotted,
    Active,
    Cooldown { ends: f64 },
    Ended,
}

/// A finished pursuit, as reported to the progression.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PursuitResult {
    pub outcome: Outcome,
    pub total_fine: i64,
    pub created: f64,
    pub activated: Option<f64>,
    pub ended: f64,
    /// RoadblockSmash fines of this pursuit (inferred to be the chapter's
    /// smashed-roadblock count, field 585783473: MRO ep3 escaped with two
    /// and completed `Run 2 roadblocks`).
    pub roadblocks: u32,
}
impl PursuitResult {
    /// The score a result filter compares. UNTRACED, inferred: the pursuit
    /// result score is the outcome code (filters `>= 3` escaped, `<= 2`
    /// busted), the fine score the total including the snapshot (E1026 ep3:
    /// 810 completed `>= 750`), the time score whole seconds from creation
    /// (drag ep2: 169.4 s from creation, 160.5 s from activation; both pass
    /// `>= 120`, so no official episode separates the two).
    pub fn score(&self, tag: ScoreTag) -> Option<i32> {
        match tag {
            ScoreTag::PursuitResult => Some(self.outcome as i32),
            ScoreTag::Fine => i32::try_from(self.total_fine).ok(),
            ScoreTag::Time => {
                let seconds = (self.ended - self.created).floor();
                (0.0..=f64::from(i32::MAX))
                    .contains(&seconds)
                    .then_some(seconds as i32)
            }
            ScoreTag::Position => None,
        }
    }
}

/// One pursuit of one participant.
#[derive(Clone, Debug)]
pub struct Pursuit {
    rules: Arc<Rules>,
    range: HeatRange,
    phase: Phase,
    total: i64,
    heat: usize,
    created: f64,
    activated: Option<f64>,
    now: f64,
    next_periodic: Option<f64>,
    last_fine: BTreeMap<Action, f64>,
    charged_once: BTreeSet<Action>,
    roadblocks: u32,
    ended: Option<(Outcome, f64)>,
    /// Pending timed outputs after the end, in time order.
    scheduled: Vec<(f64, Output)>,
}

/// The free-roam heat range: `[0, cap]`, the cap indexed by the completed
/// outlaw chapters (observed 4 before outlaw01 completes and 8 after).
pub fn free_roam_range(rules: &Rules, completed_outlaw_chapters: usize) -> Option<HeatRange> {
    HeatRange::new(0, rules.thread_cap(completed_outlaw_chapters))
}

fn heat_value(heat: usize) -> Result<i8, Refused> {
    i8::try_from(heat).map_err(|_| Refused::Range)
}

impl Pursuit {
    /// Create the mode. `remembered` are the fines the tracker charged
    /// before the mode existed (the trigger, MRO ep2's ObeyingSpeedLimit);
    /// `active` creates it already active (E1026 ep3, MRO ep2, TT020): the
    /// activation fines then travel in the snapshot, except an instance's
    /// zero-amount Racing, which officially follows as a fine 0.2-0.4 s later
    /// and is returned here right after `Created` and `Activated`.
    pub fn create(
        rules: Arc<Rules>,
        now: f64,
        range: HeatRange,
        remembered: &[(Action, i32)],
        active: Option<Activation>,
    ) -> Result<(Self, Vec<Output>), Refused> {
        if !range.valid() || i8::try_from(range.maximum).is_err() {
            return Err(Refused::Range);
        }
        if !now.is_finite() {
            return Err(Refused::Time);
        }
        let mut pursuit = Self {
            rules,
            range,
            phase: Phase::Spotted,
            total: 0,
            heat: 0,
            created: now,
            activated: None,
            now,
            next_periodic: None,
            last_fine: BTreeMap::new(),
            charged_once: BTreeSet::new(),
            roadblocks: 0,
            ended: None,
            scheduled: Vec::new(),
        };
        let mut entries: BTreeMap<Action, i32> = BTreeMap::new();
        let mut charge = |p: &mut Self, action: Action, amount: i32| -> Result<(), Refused> {
            p.add(action, amount)?;
            p.last_fine.insert(action, now);
            let entry = entries.entry(action).or_default();
            *entry = entry.checked_add(amount).ok_or(Refused::Bound)?;
            Ok(())
        };
        for &(action, amount) in remembered {
            charge(&mut pursuit, action, amount)?;
        }
        let mut after = Vec::new();
        if let Some(cause) = active {
            let fines = pursuit.rules.activation_fines(pursuit.total, cause);
            for (i, (action, amount)) in fines.into_iter().enumerate() {
                if cause == Activation::Instance && i > 0 {
                    pursuit.add(action, amount)?;
                    pursuit.last_fine.insert(action, now);
                    after.push(Output::Fine { action, amount });
                } else {
                    charge(&mut pursuit, action, amount)?;
                }
            }
            pursuit.start_active(now);
        }
        if entries.len() > MAX_ENTRIES {
            return Err(Refused::Bound);
        }
        let floor = if active.is_some() {
            pursuit.rules.activation_heat()
        } else {
            0
        };
        pursuit.heat = pursuit
            .clamped(pursuit.total)?
            .max(pursuit.clamp_heat(floor));
        let snapshot = Snapshot {
            values: [
                heat_value(pursuit.heat)?,
                heat_value(range.minimum as usize)?,
                heat_value(range.maximum as usize)?,
            ],
            entries: entries.into_iter().collect(),
        };
        let mut out = vec![Output::Created(snapshot)];
        if active.is_some() {
            out.push(Output::Activated);
        }
        out.extend(after);
        Ok((pursuit, out))
    }

    fn clamp_heat(&self, heat: usize) -> usize {
        heat.clamp(self.range.minimum as usize, self.range.maximum as usize)
    }
    fn clamped(&self, total: i64) -> Result<usize, Refused> {
        self.rules
            .clamped_heat(total, self.range)
            .ok_or(Refused::Range)
    }
    fn add(&mut self, action: Action, amount: i32) -> Result<(), Refused> {
        if !(0..=MAX_FINE).contains(&amount) {
            return Err(Refused::Bound);
        }
        let total = self.total + i64::from(amount);
        if total > MAX_TOTAL {
            return Err(Refused::Bound);
        }
        self.total = total;
        if action == Action::RoadblockSmash {
            self.roadblocks = self.roadblocks.saturating_add(1);
        }
        if self.rules.fine(action).limit == Limit::OncePerChase {
            self.charged_once.insert(action);
        }
        Ok(())
    }
    fn start_active(&mut self, now: f64) {
        self.phase = Phase::Active;
        self.activated.get_or_insert(now);
        self.next_periodic = Some(now + f64::from(self.rules.periodic_fine_time));
    }
    /// Every public input is all-or-nothing: it runs on a copy and commits
    /// only on success. A refused input leaves the pursuit exactly as it
    /// was, so the timed outputs that fell due before it (periodic fines,
    /// the cooldown's code 3) are not consumed and the next input or
    /// [`Self::advance`] still returns them.
    fn atomically(
        &mut self,
        input: impl FnOnce(&mut Self) -> Result<Vec<Output>, Refused>,
    ) -> Result<Vec<Output>, Refused> {
        let mut next = self.clone();
        let out = input(&mut next)?;
        *self = next;
        Ok(out)
    }
    fn step(&mut self, now: f64) -> Result<(), Refused> {
        if !now.is_finite() || now < self.now {
            return Err(Refused::Time);
        }
        self.now = now;
        Ok(())
    }
    fn live(&self) -> Result<(), Refused> {
        if self.phase == Phase::Ended {
            Err(Refused::Ended)
        } else {
            Ok(())
        }
    }
    /// Charge a fine and publish it, then any heat change it causes. A fine
    /// inside its action's limiter is dropped without output (content
    /// `FineLimit`: a Timer action within `LimitTime` of its last charge, a
    /// once-per-chase action charged before; inferred from the field names
    /// and consistent with the official counts).
    fn charge_and_publish(
        &mut self,
        action: Action,
        amount: i32,
        out: &mut Vec<Output>,
    ) -> Result<(), Refused> {
        let fine = *self.rules.fine(action);
        let limited = match fine.limit {
            Limit::None => false,
            Limit::OncePerChase => self.charged_once.contains(&action),
            Limit::Timer => self
                .last_fine
                .get(&action)
                .is_some_and(|&t| self.now - t < f64::from(fine.limit_time)),
        };
        if limited {
            return Ok(());
        }
        self.add(action, amount)?;
        self.last_fine.insert(action, self.now);
        out.push(Output::Fine { action, amount });
        let heat = self.clamped(self.total)?.max(self.heat);
        if heat != self.heat {
            self.heat = heat;
            out.push(Output::Heat(heat));
        }
        Ok(())
    }

    /// A fine the host detected (the detection itself is not modelled).
    pub fn fine(&mut self, now: f64, action: Action, amount: i32) -> Result<Vec<Output>, Refused> {
        self.atomically(|p| p.fine_now(now, action, amount))
    }
    fn fine_now(&mut self, now: f64, action: Action, amount: i32) -> Result<Vec<Output>, Refused> {
        self.live()?;
        self.step(now)?;
        let mut out = self.advance_to(now)?;
        if self.phase == Phase::Ended {
            return Ok(out);
        }
        self.charge_and_publish(action, amount, &mut out)?;
        Ok(out)
    }

    /// Activation `[36]`: the activation heat in the same row, then the
    /// cause's top-up fines.
    pub fn activate(&mut self, now: f64, cause: Activation) -> Result<Vec<Output>, Refused> {
        self.atomically(|p| p.activate_now(now, cause))
    }
    fn activate_now(&mut self, now: f64, cause: Activation) -> Result<Vec<Output>, Refused> {
        self.live()?;
        self.step(now)?;
        if self.phase != Phase::Spotted {
            return Err(Refused::Phase);
        }
        let mut out = vec![Output::Activated];
        self.start_active(now);
        let heat = self.clamp_heat(self.rules.activation_heat()).max(self.heat);
        if heat != self.heat {
            self.heat = heat;
            out.push(Output::Heat(heat));
        }
        for (action, amount) in self.rules.activation_fines(self.total, cause) {
            self.charge_and_publish(action, amount, &mut out)?;
        }
        Ok(out)
    }

    /// The client's surrender request (client LOGIC event 3762967 on the
    /// mode): code 2, deleted after the surrendered state's delay. Refused
    /// once active or above `SurrenderHeatLevelThreshold`.
    pub fn surrender(&mut self, now: f64) -> Result<Vec<Output>, Refused> {
        self.atomically(|p| p.surrender_now(now))
    }
    fn surrender_now(&mut self, now: f64) -> Result<Vec<Output>, Refused> {
        self.live()?;
        self.step(now)?;
        let threshold = usize::try_from(self.rules.surrender_heat_level_threshold).unwrap_or(0);
        if self.phase != Phase::Spotted || self.heat > threshold {
            return Err(Refused::Phase);
        }
        self.end(now, Outcome::Surrendered);
        self.scheduled
            .push((now + SURRENDERED_DELAY, Output::Deleted));
        Ok(vec![Output::Ended(Outcome::Surrendered)])
    }

    /// The cops lost sight: cooldown for the evade time of the current heat.
    pub fn lost_sight(&mut self, now: f64) -> Result<Vec<Output>, Refused> {
        self.atomically(|p| p.lost_sight_now(now))
    }
    fn lost_sight_now(&mut self, now: f64) -> Result<Vec<Output>, Refused> {
        self.live()?;
        self.step(now)?;
        let mut out = self.advance_to(now)?;
        if self.phase != Phase::Active {
            return Err(Refused::Phase);
        }
        let seconds = self
            .rules
            .evade_seconds(self.heat)
            .filter(|s| s.is_finite() && *s >= 0.0)
            .ok_or(Refused::Range)?;
        self.phase = Phase::Cooldown {
            ends: now + f64::from(seconds),
        };
        self.next_periodic = None;
        out.push(Output::CooldownStarted { seconds });
        Ok(out)
    }

    /// Re-spotted during cooldown: back to the chase.
    pub fn respotted(&mut self, now: f64) -> Result<Vec<Output>, Refused> {
        self.atomically(|p| p.respotted_now(now))
    }
    fn respotted_now(&mut self, now: f64) -> Result<Vec<Output>, Refused> {
        self.live()?;
        self.step(now)?;
        let mut out = self.advance_to(now)?;
        if !matches!(self.phase, Phase::Cooldown { .. }) {
            return Err(Refused::Phase);
        }
        self.start_active(now);
        out.push(Output::CooldownAborted);
        Ok(out)
    }

    /// Busting completed: code 1, the result phases and the withdrawal.
    pub fn busted(&mut self, now: f64, balance: i64) -> Result<Vec<Output>, Refused> {
        self.atomically(|p| p.busted_now(now, balance))
    }
    fn busted_now(&mut self, now: f64, balance: i64) -> Result<Vec<Output>, Refused> {
        self.live()?;
        self.step(now)?;
        let mut out = self.advance_to(now)?;
        if self.phase != Phase::Active || balance < 0 {
            return Err(Refused::Phase);
        }
        let total = u32::try_from(self.total).map_err(|_| Refused::Bound)?;
        let words = [u32::try_from(balance).unwrap_or(u32::MAX), total];
        self.end(now, Outcome::Busted);
        out.push(Output::Ended(Outcome::Busted));
        out.push(Output::ResultTag { words, tag: 1 });
        out.push(Output::Withdrawal(self.total.min(balance)));
        let summary = now + f64::from(self.rules.result.in_summary);
        let fine = summary + f64::from(self.rules.result.in_fine);
        self.scheduled
            .push((summary, Output::ResultTag { words, tag: 2 }));
        self.scheduled
            .push((fine, Output::ResultTag { words, tag: 4 }));
        self.scheduled.push((fine, Output::Deleted));
        Ok(out)
    }

    fn end(&mut self, now: f64, outcome: Outcome) {
        self.phase = Phase::Ended;
        self.next_periodic = None;
        self.ended = Some((outcome, now));
    }

    fn advance_to(&mut self, now: f64) -> Result<Vec<Output>, Refused> {
        let mut out = Vec::new();
        loop {
            match self.phase {
                Phase::Active => {
                    let Some(due) = self.next_periodic.filter(|&t| t <= now) else {
                        break;
                    };
                    self.next_periodic = Some(due + f64::from(self.rules.periodic_fine_time));
                    self.charge_and_publish(Action::Periodic, 0, &mut out)?;
                }
                Phase::Cooldown { ends } if ends <= now => {
                    self.end(ends, Outcome::Evaded);
                    out.push(Output::Ended(Outcome::Evaded));
                    self.scheduled
                        .push((ends + EVADED_SEQUENCE, Output::Deleted));
                }
                _ => break,
            }
        }
        Ok(out)
    }

    /// Run the clock: periodic fines, the cooldown's end and the timed
    /// outputs after an ending.
    pub fn advance(&mut self, now: f64) -> Result<Vec<Output>, Refused> {
        self.atomically(|p| p.advance_now(now))
    }
    fn advance_now(&mut self, now: f64) -> Result<Vec<Output>, Refused> {
        self.step(now)?;
        let mut out = self.advance_to(now)?;
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.scheduled)
            .into_iter()
            .partition(|(t, _)| *t <= now);
        self.scheduled = later;
        out.extend(due.into_iter().map(|(_, o)| o));
        Ok(out)
    }

    pub fn heat(&self) -> usize {
        self.heat
    }
    pub fn state(&self) -> State {
        match self.phase {
            Phase::Spotted => State::Spotted,
            Phase::Active => State::Active,
            Phase::Cooldown { .. } => State::Cooldown,
            Phase::Ended => State::Ended,
        }
    }
    pub fn created(&self) -> f64 {
        self.created
    }
    /// The first activation (None while spotted).
    pub fn activated(&self) -> Option<f64> {
        self.activated
    }
    pub fn total_fine(&self) -> i64 {
        self.total
    }
    pub fn deleted(&self) -> bool {
        self.phase == Phase::Ended && self.scheduled.is_empty()
    }
    /// The finished pursuit (None while it runs).
    pub fn result(&self) -> Option<PursuitResult> {
        let (outcome, ended) = self.ended?;
        Some(PursuitResult {
            outcome,
            total_fine: self.total,
            created: self.created,
            activated: self.activated,
            ended,
            roadblocks: self.roadblocks,
        })
    }
}

pub mod host;
pub mod session;
pub mod wire;

/// What a session needs to host pursuits: the installed rules, the escape
/// timings and the pursuit ghosts.
#[derive(Clone, Debug)]
pub struct Hosting {
    pub rules: Arc<Rules>,
    pub timings: nfs_content::pursuit::EscapeTimings,
    pub wire: wire::Content,
}
impl Hosting {
    pub fn prepare(
        index: &mut nfs_content::assets::AssetIndex,
    ) -> Result<Self, nfs_content::Error> {
        let rules = Arc::new(index.pursuit_rules()?);
        let timings = index.pursuit_escape_timings()?;
        let wire = wire::Content::new(index.pursuit_ghosts()?)
            .map_err(|e| nfs_content::Error::Content(format!("pursuit ghosts: {e:?}")))?;
        Ok(Self {
            rules,
            timings,
            wire,
        })
    }
}
#[cfg(test)]
pub(crate) mod tests;
