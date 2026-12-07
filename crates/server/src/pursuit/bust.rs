// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The host's busting meter for one pursuit (#409, police-r8), sans-IO.
//! TRACED in the client executable's host code (police-r6 bust trace,
//! research note "Pursuit specification - 2026-12-03" §11.16):
//!
//! - membership 0x14466c030, per chasing cop: a cop joins the busting cops
//!   when the racer's speed is at most 5 mph and the cop's speed is at most
//!   5 mph within 15 m (or near a roadblock: NOT MODELLED, no roadblocks);
//!   it leaves when the racer or the cop reaches 20 mph or the distance
//!   reaches 20 m (squared comparisons, `<=` to join, `>=` to leave);
//! - the meter 0x14466bb10, clamped to `[0, 1]`: with no busting cop it
//!   falls at 0.5/s; otherwise it rises at `(1 - clamp((v - 10) / 10, 0, 1))
//!   * 0.25 * (1 + 0.2 * (n - 1))` per second, `v` the racer's speed in mph
//!   and `n` the busting cops;
//! - the first busting cop sends mode entity 1 `[16]` (busting started);
//!   the meter falling back to 0 sends `[17]` (busting ended); a full meter
//!   with a busting cop is the bust (code 1, [`super::Pursuit::busted`]).
//!
//! Fit on the official motion (`bust-outlaw02/out/bustfit-*.txt`): MRO
//! ep2 starts at 604.833 against the official `[16]` at 604.951 and fills
//! at 0.25/s to the bust at 608.949 (the official meter field rises
//! 0.0250 per 0.1 s frame, `meter-mro-ep2.txt`); drag ep3 starts at
//! 1273.200, ends at 1274.300 when the racer drives off, and starts again
//! at 1281.367. The meter field itself (an escapegamemode per-frame float)
//! is NOT MODELLED on the wire. ResistedArrest (a meter past 0.5 that
//! falls back to 0, `resisted`) is reported to the caller, which fines it
//! (police-r13 fix: the path is TRACED, `Session::resisted_arrest`). The
//! `resisted` flag follows `+0x301`: set while busting above `+0x58`
//! (0x14466bd0d) and cleared when busting starts (0x14466c251), so
//! clearing it at the `[17]` is the same (the meter cannot rise without a
//! new start). On the official poses with the official CopMap cops
//! (`police-r13f/resist/fit2.py`) the rule gives MRO ep3's one
//! ResistedArrest 0.134 s before the official +210.599 and none in the
//! six other episodes, which have none.
use std::collections::BTreeSet;

pub const MPH: f32 = 0.447_04;
pub const JOIN_SPEED_MPH: f32 = 5.0;
pub const JOIN_DISTANCE: f32 = 15.0;
pub const LEAVE_SPEED_MPH: f32 = 20.0;
pub const LEAVE_DISTANCE: f32 = 20.0;
pub const RATE: f32 = 0.25;
pub const PER_EXTRA_COP: f32 = 0.2;
pub const DECAY: f32 = 0.5;
/// Bound on the busting cops (the chase list's).
pub const MAX_BUSTING: usize = super::chase::MAX_CHASERS;

/// One chasing cop as the meter sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cop {
    pub id: u16,
    /// Squared 3D distance from the racer in metres squared.
    pub distance_squared: f32,
    /// m/s.
    pub speed: f32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    /// Mode entity 1 `[16]`.
    Started,
    /// Mode entity 1 `[17]`; `resisted` when the meter had passed 0.5.
    Ended { resisted: bool },
    /// The meter is full with a busting cop.
    Busted,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meter {
    busting: BTreeSet<u16>,
    value: f32,
    resisting: bool,
    last: Option<f64>,
}

impl Meter {
    pub fn value(&self) -> f32 {
        self.value
    }
    pub fn busting(&self) -> &BTreeSet<u16> {
        &self.busting
    }

    /// One host frame at `now` with the racer's speed (m/s) and the chasing
    /// cops; the meter integrates the time since the last frame.
    pub fn frame(&mut self, now: f64, racer_speed: f32, cops: &[Cop]) -> Vec<Event> {
        let dt = self.last.map_or(0.0, |t| (now - t).max(0.0)) as f32;
        self.last = Some(now);
        self.step(dt, racer_speed, cops)
    }

    /// One host update walk at `at` with the walk's own `dt` (police-r15
    /// fix0): the mode's update 0x14466af70 calls the membership
    /// 0x14466be90 and the meter 0x14466bb10 with the UpdateInfo's dt
    /// (`movss xmm1, [r12]` at 0x14466b148) while the mode is active
    /// (`+0x37c == 4`, 0x14466b014), after the escape update and the
    /// cooldown start of the same walk.
    pub fn walk(&mut self, at: f64, dt: f32, racer_speed: f32, cops: &[Cop]) -> Vec<Event> {
        self.last = Some(at);
        self.step(dt, racer_speed, cops)
    }

    fn step(&mut self, dt: f32, racer_speed: f32, cops: &[Cop]) -> Vec<Event> {
        let mut out = Vec::new();
        let (v2, join2, leave2) = (
            racer_speed * racer_speed,
            (JOIN_SPEED_MPH * MPH).powi(2),
            (LEAVE_SPEED_MPH * MPH).powi(2),
        );
        self.busting.retain(|c| cops.iter().any(|cop| cop.id == *c));
        for cop in cops.iter().take(MAX_BUSTING) {
            let (c2, d2) = (cop.speed * cop.speed, cop.distance_squared);
            if !self.busting.contains(&cop.id) {
                if v2 <= join2 && c2 <= join2 && d2 <= JOIN_DISTANCE * JOIN_DISTANCE {
                    self.busting.insert(cop.id);
                    if self.busting.len() == 1 {
                        // The first cop starts a fresh attempt, even if the
                        // previous attempt's meter is still draining.
                        self.resisting = false;
                        out.push(Event::Started);
                    }
                }
            } else if v2 >= leave2 || c2 >= leave2 || d2 >= LEAVE_DISTANCE * LEAVE_DISTANCE {
                self.busting.remove(&cop.id);
            }
        }
        let n = self.busting.len();
        let rate = if n == 0 {
            -DECAY
        } else {
            let mph = racer_speed / MPH;
            (1.0 - ((mph - 10.0) / 10.0).clamp(0.0, 1.0))
                * RATE
                * (1.0 + PER_EXTRA_COP * (n as f32 - 1.0))
        };
        let before = self.value;
        self.value = (self.value + rate * dt).clamp(0.0, 1.0);
        if n > 0 && self.value > 0.5 {
            self.resisting = true;
        }
        if before > 0.0 && self.value == 0.0 {
            out.push(Event::Ended {
                resisted: self.resisting,
            });
        }
        if self.value >= 1.0 && n > 0 {
            out.push(Event::Busted);
        }
        out
    }
}

#[cfg(test)]
mod tests;
