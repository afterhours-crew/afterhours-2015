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
//! [`Pursuit::set_cop_distances`] adjusts fines for nearby chasing officers.
//! [`host::Host`] and [`session::Session`] drive sight, arrest and chase
//! transitions. The world listener supplies vehicle motion, dispatch and
//! roadblock reports, then applies the pursuit result to the driver's account.
use nfs_content::progression::pursuits::ScoreTag;
use nfs_content::pursuit::{Action, Activation, HeatRange, Limit, Rules};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Native simulation passes in the order the server dispatches them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum UpdatePass {
    PreSim,
    PostSim,
}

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
/// PursuitResult (tag 1 creates it, tag 4 also stops it); `Deleted` = the
/// mode's deletion (busted: the sequence stop, the end row follows the
/// client's completion).
#[derive(Clone, Debug, PartialEq)]
pub enum Output {
    Created(Snapshot),
    /// `updatePrompt` state 0 -> 1 (TRACED 0x14466cb40): `+0x37c = 1` and
    /// `+0x318 = 1`, the mode's field 9 true (drag ep2 825.383, row 41518).
    PromptShown,
    Activated,
    Heat(usize),
    Fine {
        action: Action,
        amount: i32,
    },
    CooldownStarted {
        seconds: f32,
    },
    CooldownTimerRestarted {
        remaining: f32,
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
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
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

/// The escape state's prompt sub-state while spotted (`updatePrompt`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum PromptState {
    /// State 0: no prompt yet.
    Waiting,
    /// State 1: prompt shown, activation allowed after `deadline` (seconds
    /// from the creation).
    Shown { deadline: f32 },
}

/// The amount `onActionDetected` passes for an ExcessiveSpeeding report of
/// step `k`: `ExcessiveSpeedingExtraFine * k + Amount` (TRACED
/// 0x14463022b-0x14463023c; installed 20k + 75).
pub fn excessive_speeding_amount(rules: &Rules, k: i32) -> i32 {
    let extra = rules.tracker.excessive_speeding_extra_fine;
    extra
        .saturating_mul(k.max(0))
        .saturating_add(rules.fine(Action::ExcessiveSpeeding).amount)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Spotted,
    Active,
    Cooldown { seconds: f32, clock: CooldownClock },
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum CooldownClock {
    /// The standalone machine advances directly to a supplied time.
    Since(f64),
    /// The hosted cooldown manager advances once on each simulation pass.
    Elapsed(f32),
}

impl CooldownClock {
    fn elapsed(self, now: f64) -> f32 {
        match self {
            Self::Since(start) => (now - start) as f32,
            Self::Elapsed(elapsed) => elapsed,
        }
    }
}

/// A finished pursuit, as reported to the progression.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PursuitResult {
    pub outcome: Outcome,
    pub total_fine: i64,
    pub created: f64,
    pub activated: Option<f64>,
    pub ended: f64,
    /// RoadblockSmash fines of this pursuit, the chapter's smashed-roadblock
    /// count: field 585783473 (0x22ea58b1) is the action-14 entry of the
    /// client's per-action field table (keys 0-19 = the fine actions,
    /// built at 0x1445fab77-0x1445fb11d, `[rbp+0x58] = 0xe` with `r9d =
    /// 0x22ea58b1`). MRO ep3 escaped with two and completed `Run 2
    /// roadblocks`. Whether a refused fine counts is not traced (the
    /// table's reader).
    pub roadblocks: u32,
    /// The heat at the end (field 16).
    pub heat: usize,
    /// The CopFineTracker's Rep output at the end ([`Rules::escape_rep`],
    /// TRACED), which the evaded state credits through
    /// `pursuitscoring_escaped` (content); meaningful for an escape.
    pub rep: i32,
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
    /// Actions fined at least once (the per-action count of `fineAdd`
    /// 0x144600e80: the first fine of an IsNoSurrender action tops the
    /// total up).
    fined: BTreeSet<Action>,
    /// The near/far cop uplift `m` (0x144605cf0), 1.0 without cops.
    uplift: f32,
    prompt: PromptState,
    /// Sum of the frame deltas passed to updatePrompt while waiting or prompting.
    prompt_clock: f32,
    /// The CopFineTracker's enable byte `+0x1f0` (TRACED, police-r10):
    /// set at construction (0x1445f98d2); its event handler 0x144604c90
    /// clears it on Disable #4b57e81e (and zeroes the periodic accumulator
    /// `+0x1d0`) and sets it on Enable #fe07de8b. fineAdd 0x144600e80
    /// returns at once while it is clear (0x144600e94/0x144600ea3), and the
    /// periodic fine is gated the same way (0x14460ea2d). The escape mode
    /// fires Disable when the surrender prompt shows (0x14466ce47), at the
    /// cooldown start (0x14465d4a3), at a surrender (0x14466b08b), a bust
    /// (0x14466bdd0) and an escape from cooldown (0x14466aefd); Enable at
    /// the activation (0x14466a986, 0x14466ccea, 0x1446667b6) and at a
    /// re-spot from cooldown (0x14466d40a, before the Spotted fine). EBX
    /// `escapegamemode` object 16 and its connections from objects 2 and 5.
    fines_enabled: bool,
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

/// The outlaw threads completed: how many of `threads` (in thread order)
/// `completed` reports complete.
pub fn completed_outlaw_threads(threads: &[u64], completed: impl Fn(u64) -> bool) -> usize {
    threads.iter().filter(|&&id| completed(id)).count()
}

fn heat_value(heat: usize) -> Result<i8, Refused> {
    i8::try_from(heat).map_err(|_| Refused::Range)
}

/// A mode sampled for a snapshot can have seen a heat update already.
enum CreationHeat {
    BeforeUpdate,
    AfterUpdate(Option<Activation>),
}

/// A fine raised by the running mode itself (IgnoredSurrender or Spotted).
type ModeFine<'a> = dyn FnMut(&mut Pursuit, Action, &mut Vec<Output>) -> Result<(), Refused> + 'a;

/// Standalone decisions charge activation directly; only a host with a
/// racer tracker can decide a sighting fine.
fn standalone_mode_fine(
    p: &mut Pursuit,
    action: Action,
    out: &mut Vec<Output>,
) -> Result<(), Refused> {
    if action != Action::Spotted {
        p.charge_and_publish(action, 0, out)?;
    }
    Ok(())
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
        Self::create_with_heat(
            rules,
            now,
            range,
            remembered,
            CreationHeat::AfterUpdate(active),
        )
    }

    fn create_with_heat(
        rules: Arc<Rules>,
        now: f64,
        range: HeatRange,
        remembered: &[(Action, i32)],
        heat: CreationHeat,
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
            fined: BTreeSet::new(),
            uplift: 1.0,
            prompt: PromptState::Waiting,
            prompt_clock: 0.0,
            fines_enabled: true,
            roadblocks: 0,
            ended: None,
            scheduled: Vec::new(),
        };
        let mut entries: BTreeMap<Action, i32> = BTreeMap::new();
        let mut charge = |p: &mut Self, action: Action, passed: i32| -> Result<(), Refused> {
            let amount = p.add(action, passed)?;
            let entry = entries.entry(action).or_default();
            *entry = entry.checked_add(amount).ok_or(Refused::Bound)?;
            Ok(())
        };
        // onPursuitCreated 0x144634d70 replays the remembered fines into the
        // new tracker in list order, TRACED: the loop over `[rec+0x48,
        // rec+0x50)` at 0x144634e10-0x144634e62 calls fineAdd per entry
        // (passed 0, or `ExcessiveSpeedingExtraFine * k + Amount` for
        // action 10), then clears the list. MRO ep2 fits it: ObeyingSpeedLimit
        // was reported before the Racing trigger (50, then Racing 450, then
        // the activation's IgnoredSurrender 0). The list order is the
        // tracker's (swap-with-last on expiry, [`tracker`]). The replay
        // calls fineAdd directly, not the limiter 0x14462ca20: the entries
        // passed it when they were remembered, and the racer's limiter
        // slots keep those times (the pursuit has no limiter of its own).
        for &(action, passed) in remembered {
            charge(&mut pursuit, action, passed)?;
        }
        let mut after = Vec::new();
        // A newly raised trigger has the initial fine and heat. The
        // HeatEscalation PreSim update publishes BustingEnabled later.
        // An already evaluated snapshot includes the activation top-up.
        let cause = match heat {
            CreationHeat::BeforeUpdate => None,
            CreationHeat::AfterUpdate(active) => active
                .or((pursuit.clamped(pursuit.total)? > pursuit.threshold())
                    .then_some(Activation::IgnoredSurrender)),
        };
        if let Some(cause) = cause {
            for (i, &action) in cause.actions().iter().enumerate() {
                if cause == Activation::Instance && i > 0 {
                    let amount = pursuit.add(action, 0)?;
                    after.push(Output::Fine { action, amount });
                } else {
                    charge(&mut pursuit, action, 0)?;
                }
            }
            pursuit.start_active(now);
        }
        if entries.len() > MAX_ENTRIES {
            return Err(Refused::Bound);
        }
        let floor = if cause.is_some() {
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
        if cause.is_some() {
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
    fn threshold(&self) -> usize {
        usize::try_from(self.rules.surrender_heat_level_threshold).unwrap_or(0)
    }
    /// The amount `fineAdd` (0x144600e80) charges for a `passed` amount,
    /// TRACED: the first fine of an IsNoSurrender action (IgnoredSurrender,
    /// Racing) is `max(0, HeatLevels[1] - total)`, ignoring the passed
    /// amount and the uplift (0x14460100d-0x144601031); any other fine is
    /// the passed amount, or the descriptor's when 0, times the uplift `m`,
    /// truncated and rounded up to a multiple of 5 (`5 * ((trunc(f32(base)
    /// * m) + 4) / 5)`, the /5 magic at 0x144601059).
    fn amount(&self, action: Action, passed: i32) -> Result<i32, Refused> {
        let fine = self.rules.fine(action);
        if fine.no_surrender && !self.fined.contains(&action) {
            let target = i64::from(self.rules.activation_total());
            return i32::try_from((target - self.total).max(0)).map_err(|_| Refused::Bound);
        }
        let base = if passed != 0 { passed } else { fine.amount };
        if !(0..=MAX_FINE).contains(&base) {
            return Err(Refused::Bound);
        }
        let scaled = (base as f32 * self.uplift).trunc();
        if !(0.0..=MAX_FINE as f32).contains(&scaled) {
            return Err(Refused::Bound);
        }
        Ok(5 * ((scaled as i32 + 4) / 5))
    }
    /// Charge `action` for a `passed` amount ([`Self::amount`]); the amount
    /// charged.
    fn add(&mut self, action: Action, passed: i32) -> Result<i32, Refused> {
        let amount = self.amount(action, passed)?;
        if !(0..=MAX_FINE).contains(&amount) {
            return Err(Refused::Bound);
        }
        let total = self.total + i64::from(amount);
        if total > MAX_TOTAL {
            return Err(Refused::Bound);
        }
        self.total = total;
        self.fined.insert(action);
        if action == Action::RoadblockSmash {
            self.roadblocks = self.roadblocks.saturating_add(1);
        }
        Ok(amount)
    }

    /// The pursuing cops' distances from the racer (metres): the uplift `m`
    /// of the next fines, TRACED (0x144605cf0): 1.0, the distances sorted
    /// and the nearest dropped, then each other cop adds
    /// `NearCopFineInfluence` (0.25) within `NearCopRadius` (15 m), else
    /// `FarCopFineInfluence` (0.10) within `FarCopRadius` (30 m); squared
    /// distances in float32. Which cops the list holds (`[+0x258]+0x2e0`
    /// less `[+0x328]`) is INFERRED to be the pursuit's own.
    pub fn set_cop_distances(&mut self, distances: &[f32]) {
        let r = &self.rules;
        let mut squared: Vec<f32> = distances
            .iter()
            .filter(|d| d.is_finite())
            .map(|d| d * d)
            .collect();
        squared.sort_by(f32::total_cmp);
        let (near, far) = (
            r.near_cop_radius * r.near_cop_radius,
            r.far_cop_radius * r.far_cop_radius,
        );
        self.uplift = squared.iter().skip(1).fold(1.0f32, |m, &d2| {
            if d2 < near {
                m + r.near_cop_fine_influence
            } else if d2 < far {
                m + r.far_cop_fine_influence
            } else {
                m
            }
        });
    }
    /// Activation and re-spot: both fire the CopFineTracker's Enable, and
    /// the periodic accumulator restarts from 0 (it was zeroed at the
    /// Disable before, or is 0 since the construction), so the next
    /// periodic fine is a full `PeriodicFineTime` later (official: the
    /// first periodic after each enable 4.7-5.3 s later).
    fn start_active(&mut self, now: f64) {
        self.phase = Phase::Active;
        self.fines_enabled = true;
        self.activated.get_or_insert(now);
        self.next_periodic = Some(now + f64::from(self.rules.periodic_fine_time));
    }
    /// The CopFineTracker's Disable: no fine until the next Enable, and the
    /// periodic accumulator zeroed.
    fn disable_fines(&mut self) {
        self.fines_enabled = false;
        self.next_periodic = None;
    }
    /// Whether fineAdd charges now (the enable byte, [`Self::fines_enabled`]).
    pub fn fines_enabled(&self) -> bool {
        self.fines_enabled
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
    /// Charge a fine and publish it, then any heat change it causes. The
    /// pursuit has no limiter of its own: the client's one limiter
    /// 0x14462ca20 is per racer and lives in its illegal-activity tracker
    /// ([`tracker::Tracker`], TRACED, one slot per racer and action at
    /// `rec+0x70+4*action`), and onActionDetected 0x144630170 runs it before
    /// fineAdd (0x14463020c-0x144630248). The fines the pursuit charges, and
    /// what the limiter does with each:
    ///
    /// - a client offence on the plb (selectors 1, 4, 8, and the near-miss
    ///   call) and the plb's road query: the caller passes it through the
    ///   racer's tracker first (`net::players::pursuits`). TRACED from the
    ///   plb's events on: the illegalactivityplb blueprint connects its
    ///   queries' output events to its IllegalActivityInterface's input
    ///   events (EBX); the server entity with vtable 0x1422be590 builds an
    ///   event-id -> action map at `this+0x40` (slot 21, 0x1446313e0:
    ///   1200299389 CopSmash, 1712874787 VehicleCollision, 328387521
    ///   VehicleNearMiss, 1119205172 ObjectSmash, -489209502 Speeding, ...)
    ///   and its event handler (slot 10, 0x14462d090) looks the event up and
    ///   calls onActionDetected at 0x14462d1d6. NOT TRACED: the step from the
    ///   client's call on the plb to that query's server event (which call
    ///   carries which query is the fixtures' correlation, research spec
    ///   §11.12 and §11.15);
    /// - a Racing fine: the plb's Racing event (-996389099, from its
    ///   CompareBool over two ParticipantContextReporters) takes the same
    ///   path (map entry 16), so a Racing offence passes the limiter (10 s
    ///   Timer); the Racing input is NOT MODELLED (`tracker`);
    /// - the activation's Racing with no amount (NoSurrender, Instance:
    ///   [`Activation::actions`], here and at the creation): charged
    ///   directly, the tracker's Racing slot is not moved. NOT MODELLED. Its
    ///   client path is NOT TRACED: no caller of 0x1446305c0 passes action
    ///   16 (the callsites pass 0, 1, 2, 3, 13 and 14) and no direct caller
    ///   of onActionDetected passes a constant 16 (0x14463405e passes 6);
    ///   INFERRED from TT020 (Racing +0 at 2978.282, the next Racing +50 at
    ///   2988.682, 10.4 s) that it moves the Racing slot, which fits it
    ///   being the plb's Racing event. No effect today: the world loop
    ///   supplies no Racing and activates only for IgnoredSurrender;
    /// - the activation's IgnoredSurrender: activate 0x14466a8d0
    ///   (0x14466a9e0-0x14466a9ed) and updatePrompt's inline activation
    ///   (0x14466cd44-0x14466cd51) report it with action 0 through
    ///   0x1446305c0 -> onActionDetected (0x144630613), so it passes the
    ///   same shared limiter as a reported offence. Releasing the chased
    ///   racer clears its once-per-chase slot ([`tracker::Tracker::pursuit_ended`]);
    /// - the remembered fines replayed at the creation (onPursuitCreated
    ///   calls fineAdd directly, TRACED, [`Self::create`]);
    /// - the periodic fine: its caller is NOT TRACED; its descriptor has no
    ///   limit (installed `FL_None`), so a limiter would pass it anyway;
    /// - a fine given to [`Self::fine`]: the limiter is its caller's to run
    ///   ([`Self::fine`]).
    fn charge_and_publish(
        &mut self,
        action: Action,
        amount: i32,
        out: &mut Vec<Output>,
    ) -> Result<(), Refused> {
        let amount = self.add(action, amount)?;
        out.push(Output::Fine { action, amount });
        let heat = self.clamped(self.total)?.max(self.heat);
        if heat != self.heat {
            self.heat = heat;
            out.push(Output::Heat(heat));
        }
        Ok(())
    }

    /// A fine the host detected, for a `passed` amount (0: the descriptor's;
    /// ExcessiveSpeeding passes `ExcessiveSpeedingExtraFine * k + Amount`,
    /// [`excessive_speeding_amount`]), already passed by the racer's
    /// limiter ([`tracker::Event::Fine`]; [`Self::charge_and_publish`]).
    /// The pursuit applies no limiter: a caller must pass the fine through
    /// the racer's [`tracker::Tracker::offence`] first, and nothing here
    /// enforces it. The world loop gives only the tracker's passed fines.
    /// Officially every fine the client reports through 0x1446305c0 passes
    /// the shared limiter on onActionDetected's pursuit path (0x144630613):
    /// ResistedArrest (1, 0x14466bd8a), Spotted (2, 0x14466d4b6), CopJoin
    /// (3, 0x144635fa6), RoadblockDeploy (13, 0x144753668) and
    /// RoadblockSmash (14, 0x14474635c), as does CopTakedown (6, a direct
    /// call at 0x14463405e). The world loop gives CopJoin, at a re-spot
    /// Spotted (police-r10), the roadblock fines (lane-roadblocks) and the
    /// busting meter's ResistedArrest (police-r13 fix), each after the
    /// tracker; CopTakedown is NOT MODELLED there; a caller that gives it
    /// must run the tracker first.
    /// The charged amount follows `fineAdd` (see `amount`). A fine that
    /// lifts the heat of a mode still spotted above
    /// `SurrenderHeatLevelThreshold` activates it (BustingEnabled, TRACED
    /// 0x14466b42c).
    pub fn fine(&mut self, now: f64, action: Action, amount: i32) -> Result<Vec<Output>, Refused> {
        self.atomically(|p| p.fine_now(now, action, amount, &mut standalone_mode_fine))
    }
    fn fine_now(
        &mut self,
        now: f64,
        action: Action,
        amount: i32,
        mode_fine: &mut ModeFine<'_>,
    ) -> Result<Vec<Output>, Refused> {
        self.live()?;
        self.step(now)?;
        let mut out = self.advance_to(now)?;
        if self.phase == Phase::Ended {
            return Ok(out);
        }
        // fineAdd returns at once while the enable byte is clear (TRACED
        // 0x144600e94/0x144600ea3): no fine, no heat change. The caller's
        // limiter already ran (onActionDetected's limiter comes before
        // fineAdd, 0x144630170), so a refused report still holds its slot.
        if !self.fines_enabled {
            return Ok(out);
        }
        self.charge_and_publish(action, amount, &mut out)?;
        if self.phase == Phase::Spotted && self.heat > self.threshold() {
            out.extend(self.activate_now(now, Activation::IgnoredSurrender, mode_fine)?);
        }
        Ok(out)
    }

    /// The surrender prompt (`updatePrompt` 0x14466cb40, TRACED) at the
    /// racer's speed `speed_mph` (None: no motion known, only the caps
    /// apply), elapsed from the creation. First the state's cap
    /// (0x14466cb69-0x14466cb9c): `allowed_without_stopping` (`+0x38`) in
    /// state 0, `allowed_total` (`+0x3c`) in state 1, activating at
    /// `elapsed >= cap`. Then the state's rule: state 0 -> 1 once
    /// `elapsed >= delay_time` (`+0x30` SurrenderPromptDelayTime, `ja` skip
    /// at 0x14466cd74; installed 0.0) and below `start_speed_mph` (strict,
    /// squared speeds, 0x14466cdfb), with the deadline `elapsed +
    /// min_prompt_time` (`+0x34`); state 1 activates at `elapsed >=
    /// deadline` (`jb` skip at 0x14466cbc6) above `end_speed_mph` (strict,
    /// 0x14466cc4d). Without a racer vehicle neither rule runs. The prompt clock pauses
    /// during cooldown. Nothing once active. The
    /// timestamp-based entry point samples elapsed time from creation. The
    /// world loop supplies the accumulated prompt clock on each update.
    pub fn prompt(
        &mut self,
        now: f64,
        speed_mph: Option<f32>,
        prompt: &nfs_content::pursuit::Prompt,
    ) -> Result<Vec<Output>, Refused> {
        let elapsed = (now - self.created) as f32;
        self.atomically(|p| {
            p.prompt_now(now, elapsed, speed_mph, prompt, &mut standalone_mode_fine)
        })
    }
    fn prompt_now(
        &mut self,
        now: f64,
        elapsed: f32,
        speed_mph: Option<f32>,
        prompt: &nfs_content::pursuit::Prompt,
        mode_fine: &mut ModeFine<'_>,
    ) -> Result<Vec<Output>, Refused> {
        self.live()?;
        self.step(now)?;
        let mut out = self.advance_to(now)?;
        if self.phase != Phase::Spotted {
            return Ok(out);
        }
        self.prompt_clock = elapsed;
        let speed = speed_mph.filter(|s| s.is_finite());
        let cap = match self.prompt {
            PromptState::Waiting => prompt.allowed_without_stopping,
            PromptState::Shown { .. } => prompt.allowed_total,
        };
        let due = elapsed >= cap
            || match self.prompt {
                PromptState::Waiting => {
                    if elapsed >= prompt.delay_time
                        && speed.is_some_and(|s| s < prompt.start_speed_mph)
                    {
                        self.prompt = PromptState::Shown {
                            deadline: elapsed + prompt.min_prompt_time,
                        };
                        // The prompt's #4f3af01d is the tracker's Disable
                        // (0x14466ce47): drag ep2's ObjectSmash at +3.081
                        // (prompt +1.702, activation +8.902) is not fined.
                        self.disable_fines();
                        out.push(Output::PromptShown);
                    }
                    false
                }
                PromptState::Shown { deadline } => {
                    elapsed >= deadline && speed.is_some_and(|s| s > prompt.end_speed_mph)
                }
            };
        if due {
            out.extend(self.activate_now(now, Activation::IgnoredSurrender, mode_fine)?);
        }
        Ok(out)
    }

    /// Activation `[36]`: the activation heat in the same row, then the
    /// cause's top-up fines.
    pub fn activate(&mut self, now: f64, cause: Activation) -> Result<Vec<Output>, Refused> {
        self.atomically(|p| p.activate_now(now, cause, &mut standalone_mode_fine))
    }
    fn activate_now(
        &mut self,
        now: f64,
        cause: Activation,
        mode_fine: &mut ModeFine<'_>,
    ) -> Result<Vec<Output>, Refused> {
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
        // activate() reports the cause's actions with no amount; the first
        // fine of each (IsNoSurrender) tops the total up ([`Self::amount`]).
        // The escape state reports IgnoredSurrender through onActionDetected
        // (0x14466a9e0 / 0x14466cd44); the world supplies the racer's limiter.
        for &action in cause.actions() {
            if action == Action::IgnoredSurrender {
                mode_fine(self, action, &mut out)?;
            } else {
                self.charge_and_publish(action, 0, &mut out)?;
            }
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
        self.atomically(|p| p.lost_sight_now(now, CooldownClock::Since(now)))
    }
    fn lost_sight_now(&mut self, now: f64, clock: CooldownClock) -> Result<Vec<Output>, Refused> {
        self.live()?;
        self.step(now)?;
        let mut out = self.advance_to(now)?;
        if !matches!(self.phase, Phase::Spotted | Phase::Active) {
            return Err(Refused::Phase);
        }
        let seconds = self
            .rules
            .evade_seconds(self.heat)
            .filter(|s| s.is_finite() && *s >= 0.0)
            .ok_or(Refused::Range)?;
        self.phase = Phase::Cooldown { seconds, clock };
        // The cooldown start fires #fe73a620, the tracker's Disable
        // (0x14465d440 at 0x14466b00f, pair at 0x14465d4a3).
        self.disable_fines();
        out.push(Output::CooldownStarted { seconds });
        Ok(out)
    }

    fn cooldown_progress(&self) -> f32 {
        let Phase::Cooldown { seconds, clock } = self.phase else {
            return 0.0;
        };
        if seconds > 0.0 {
            (clock.elapsed(self.now) / seconds).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// The crash start event (0x14466cf19..0x14466cf75) increases the
    /// configured duration. The cooldown prefab's Math #10 sends the new
    /// duration minus the elapsed time to SyncedTimer #15 before its Start.
    fn cooldown_crash(&mut self, now: f64) -> Option<Output> {
        let Phase::Cooldown { seconds, clock } = &mut self.phase else {
            return None;
        };
        *seconds += self.rules.crash_time_penalty;
        Some(Output::CooldownTimerRestarted {
            remaining: *seconds - clock.elapsed(now),
        })
    }

    /// The cooldown PreSim manager (0x14466ae8e) accumulates dt in f32,
    /// publishes elapsed / duration, then checks strictly beyond duration
    /// (0x14466c32a..0x14466c3b8). A completed cooldown skips re-sighting.
    fn cooldown_walk(&mut self, now: f64, dt: f32) -> Option<Output> {
        let Phase::Cooldown {
            seconds,
            clock: CooldownClock::Elapsed(elapsed),
        } = &mut self.phase
        else {
            return None;
        };
        *elapsed += dt;
        (*elapsed > *seconds).then(|| self.evade(now))
    }

    fn evade(&mut self, at: f64) -> Output {
        self.end(at, Outcome::Evaded);
        self.scheduled.push((at + EVADED_SEQUENCE, Output::Deleted));
        Output::Ended(Outcome::Evaded)
    }

    /// Re-spotted during cooldown: back to the chase.
    pub fn respotted(&mut self, now: f64) -> Result<Vec<Output>, Refused> {
        self.atomically(|p| p.respotted_now(now, &mut standalone_mode_fine))
    }
    fn respotted_now(
        &mut self,
        now: f64,
        mode_fine: &mut ModeFine<'_>,
    ) -> Result<Vec<Output>, Refused> {
        self.live()?;
        self.step(now)?;
        let mut out = self.advance_to(now)?;
        if !matches!(self.phase, Phase::Cooldown { .. }) {
            return Err(Refused::Phase);
        }
        out.push(Output::CooldownAborted);
        // The cooldown enables fines and reports Spotted before moving
        // the participants back to escape (0x14466d40a..0x14466d4c1).
        self.fines_enabled = true;
        mode_fine(self, Action::Spotted, &mut out)?;
        if self.activated.is_some() {
            self.start_active(now);
        } else {
            // Removing the pursued car from escape in prompt state 0 or 1
            // set state 3 (0x14466966d). Its return activates immediately.
            self.phase = Phase::Spotted;
            out.extend(self.activate_now(now, Activation::IgnoredSurrender, mode_fine)?);
        }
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

    /// Every outcome disables the tracker (surrender #3837d22b, bust
    /// #690d2ff5, escape from cooldown #524e2ec3).
    fn end(&mut self, now: f64, outcome: Outcome) {
        self.phase = Phase::Ended;
        self.disable_fines();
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
                Phase::Cooldown {
                    seconds,
                    clock: CooldownClock::Since(start),
                } if start + f64::from(seconds) <= now => {
                    out.push(self.evade(start + f64::from(seconds)));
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
            heat: self.heat,
            rep: self.rules.escape_rep(self.heat, self.total),
        })
    }
}

pub mod bust;
pub mod chase;
pub mod dispatch;
pub mod host;
pub mod host_motion;
pub mod others;
pub mod roadblocks;
pub mod session;
pub mod tracker;
pub mod wire;

/// What a session needs to host pursuits: the installed rules, the escape
/// timings and the pursuit ghosts.
#[derive(Clone, Debug)]
pub struct Hosting {
    pub rules: Arc<Rules>,
    pub timings: nfs_content::pursuit::EscapeTimings,
    /// The escape state's surrender prompt thresholds.
    pub prompt: nfs_content::pursuit::Prompt,
    /// The illegalactivityplb's road query.
    pub road: tracker::Road,
    /// The plb's donut and burnout Hooning chains
    /// (`AssetIndex::pursuit_plb_hooning`; None: those queries do not run).
    pub hooning: Option<nfs_content::pursuit::PlbHooning>,
    /// The categories of the plb's Racing context reporters
    /// (`AssetIndex::pursuit_plb_racing`).
    pub racing: std::collections::BTreeSet<u32>,
    /// Categories published by the pursuit mode itself while its root holds the driver.
    pub categories: std::collections::BTreeSet<u32>,
    /// The objectives whose completion completes each outlaw thread, in
    /// thread order ([`nfs_content::assets::AssetIndex::pursuit_outlaw_finales`]); the number completed
    /// indexes the free-roam heat cap ([`free_roam_range`]).
    pub outlaw_threads: Vec<u64>,
    pub wire: wire::Content,
    /// The cop pool's spawn slots (`AssetIndex::cop_slots`; police-r12
    /// trace item 2): the traffic population places its cops there.
    pub cop_slots: Arc<nfs_content::pursuit::slots::CopSlots>,
    /// The RoadblockManager's settings and roadblocks
    /// (`AssetIndex::roadblocks`; police-r13 roadblocks trace): None hosts
    /// no roadblocks.
    pub roadblocks: Option<Arc<nfs_content::pursuit::roadblocks::Roadblocks>>,
}
impl Hosting {
    pub fn prepare(
        index: &mut nfs_content::assets::AssetIndex,
    ) -> Result<Self, nfs_content::Error> {
        let rules = Arc::new(index.pursuit_rules()?);
        let timings = index.pursuit_escape_timings()?;
        let prompt = index.pursuit_prompt()?;
        let plb = index.pursuit_plb_road()?;
        let racing = index.pursuit_plb_racing()?;
        let hooning = Some(index.pursuit_plb_hooning()?);
        let wire = wire::Content::new(index.pursuit_ghosts()?)
            .map_err(|e| nfs_content::Error::Content(format!("pursuit ghosts: {e:?}")))?;
        let cop_slots = Arc::new(index.cop_slots()?);
        let roadblocks = Some(Arc::new(index.roadblocks()?));
        Ok(Self {
            rules,
            timings,
            prompt,
            road: tracker::Road {
                configuration: plb.configuration,
                speed_limit_override: plb.speed_limit_override,
            },
            hooning,
            racing,
            categories: index.pursuit_mode_categories()?,
            outlaw_threads: index.pursuit_outlaw_finales()?,
            wire,
            cop_slots,
            roadblocks,
        })
    }
}
#[cfg(test)]
pub(crate) mod tests;
