// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The host's CopDispatchManager per-cop entries (#409, police-r7
//! dispatch trace, disassembly 0x14460a260..0x14460db30 and the E1026 /
//! Manu cop vectors), sans IO:
//!
//! - S1: every cop the host adds (Cops selector 12 method 0) gets an entry
//!   `{state 0 (patrol), holds 0, target none}`.
//! - S2: the client's Cops selector 11 method 0 `[Cops, cop, vehicle]` asks
//!   for a soft chase. It is granted only when the cop is in state 0, the
//!   vehicle is a racer's (a roaming rival or an event AI opponent, never a
//!   human or traffic) and no other state-1 cop targets that racer. A
//!   grant gives the cop `Chase(racer)` + LookForLawbreakers `{0, true}`,
//!   state 1, holds 1 (E1026 cop 1115: selector 11 at 432.579 s for
//!   vehicle 2134, `Chase(t2100)` + `LFL(t0, t)` at 432.693 s; its second
//!   request at 437.714 s while in state 1 is not answered).
//! - S3: a state-1 cop (the manager's NonPursuitParticipants set) refuses
//!   to start a pursuit for any action but CopSmash and CopTakedown unless
//!   it faces the racer: `dot(racer - cop, cop forward) > 1e-6`
//!   ([`facing`]). A refusal leaves the racer's limiter slot set and
//!   creates nothing (E1026 cop 1115: sightings of racer 362 every 0.87 s
//!   from 436.579 s; the pursuit only at 447.294 s).
//! - S4: a soft chase whose target is gone, or more than 800 m away
//!   horizontally, is released: Wander `[f, f, t]` + LookForLawbreakers,
//!   state 2, holds - 1.
//! - S5: the escape mode's add ends any soft chase, then state 2, holds
//!   + 1; the mode's removal (selector 46 method 1) or deletion gives holds
//!   - 1, and at 0 the cop resumes (Wander + LookForLawbreakers).
//! - S6: a cop with state != 0, holds 0 and a vehicle, at least 400 m
//!   horizontally from every human, is despawned ([`Dispatch::despawnable`];
//!   Manu cop 24 released at 1.9 s and removed at 414 m, cop 40 at 556 m).
use std::collections::BTreeMap;

/// Horizontal metres beyond which a soft chase's target is lost (S4).
pub const RELEASE_DISTANCE: f32 = 800.;
/// Horizontal metres from every human beyond which a free cop despawns (S6).
pub const DESPAWN_DISTANCE: f32 = 400.;
/// The facing threshold of startPursuit's check (S3).
pub const FACING_EPSILON: f32 = 1e-6;
/// Bound on the entries (one per live cop).
pub const MAX_COPS: usize = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    /// 0: added, on patrol.
    Patrol,
    /// 1: soft-chasing a racer.
    Soft,
    /// 2: released or used by a pursuit.
    Released,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Entry {
    pub state: State,
    pub holds: i32,
    pub target: Option<u16>,
}

/// A goal change the caller applies to a cop.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Goals {
    /// `Chase(racer)` + LookForLawbreakers `{0, true}` (S2).
    SoftChase(u16),
    /// Wander `[f, f, t]` + LookForLawbreakers `{0, true}` (S4, S5).
    Resume,
}

#[derive(Clone, Debug, Default)]
pub struct Dispatch {
    cops: BTreeMap<u16, Entry>,
}

impl Dispatch {
    /// S1: a cop the host added. An existing entry is kept.
    pub fn add(&mut self, cop: u16) -> bool {
        if self.cops.len() >= MAX_COPS && !self.cops.contains_key(&cop) {
            return false;
        }
        self.cops.entry(cop).or_insert(Entry {
            state: State::Patrol,
            holds: 0,
            target: None,
        });
        true
    }
    /// The cop left (despawned or retired).
    pub fn remove(&mut self, cop: u16) {
        self.cops.remove(&cop);
    }
    /// Forget every cop not in `live`.
    pub fn retain(&mut self, live: &[u16]) {
        self.cops.retain(|cop, _| live.contains(cop));
    }
    pub fn entry(&self, cop: u16) -> Option<Entry> {
        self.cops.get(&cop).copied()
    }
    /// S2: a soft-chase request for `racer` (None: the vehicle is not a
    /// racer's). The goals to give the cop when granted.
    pub fn request(&mut self, cop: u16, racer: Option<u16>) -> Option<Goals> {
        let racer = racer?;
        if self
            .cops
            .iter()
            .any(|(&c, e)| c != cop && e.state == State::Soft && e.target == Some(racer))
        {
            return None;
        }
        let entry = self.cops.get_mut(&cop)?;
        if entry.state != State::Patrol {
            return None;
        }
        *entry = Entry {
            state: State::Soft,
            holds: 1,
            target: Some(racer),
        };
        Some(Goals::SoftChase(racer))
    }
    /// The racers a state-1 cop soft-chases (its `Chase(racer)` names them).
    pub fn soft_targets(&self) -> impl Iterator<Item = u16> + '_ {
        self.cops
            .values()
            .filter(|e| e.state == State::Soft)
            .filter_map(|e| e.target)
    }
    /// S3: the cop is in the NonPursuitParticipants set (state 1).
    pub fn soft(&self, cop: u16) -> bool {
        self.cops.get(&cop).is_some_and(|e| e.state == State::Soft)
    }
    /// S4: release every soft chase whose target `position` reports gone
    /// (None) or more than [`RELEASE_DISTANCE`] from the cop at
    /// `cop_position` (horizontal). The released cops, to resume.
    pub fn release(
        &mut self,
        cop_position: impl Fn(u16) -> Option<[f32; 3]>,
        position: impl Fn(u16) -> Option<[f32; 3]>,
    ) -> Vec<u16> {
        let mut released = Vec::new();
        for (&cop, entry) in &mut self.cops {
            if entry.state != State::Soft {
                continue;
            }
            let lost = match (entry.target.and_then(&position), cop_position(cop)) {
                (Some(target), Some(at)) => horizontal(target, at) > RELEASE_DISTANCE,
                (None, _) => true,
                (Some(_), None) => false,
            };
            if lost {
                entry.state = State::Released;
                entry.holds -= 1;
                entry.target = None;
                released.push(cop);
            }
        }
        released
    }
    /// S5: the escape mode added the cop. True when it ended a soft chase.
    pub fn mode_add(&mut self, cop: u16) -> bool {
        let Some(entry) = self.cops.get_mut(&cop) else {
            return false;
        };
        let soft = entry.state == State::Soft;
        if soft {
            entry.holds -= 1;
            entry.target = None;
        }
        entry.state = State::Released;
        entry.holds += 1;
        soft
    }
    /// S5: the escape mode removed the cop or ended. True when its holds
    /// reached 0 (the cop resumes).
    pub fn mode_remove(&mut self, cop: u16) -> bool {
        let Some(entry) = self.cops.get_mut(&cop) else {
            return false;
        };
        if entry.holds <= 0 {
            return false;
        }
        entry.holds -= 1;
        entry.holds == 0
    }
    /// S6: the cop may be despawned: state != 0, no holds, and at least
    /// [`DESPAWN_DISTANCE`] horizontally from every human (`humans`; none
    /// known keeps it).
    pub fn despawnable(&self, cop: u16, at: [f32; 3], humans: &[[f32; 3]]) -> bool {
        self.cops.get(&cop).is_some_and(|e| {
            e.state != State::Patrol && e.holds == 0 && beyond_every_human(at, humans)
        })
    }
}

/// S6's distance test: `at` is [`DESPAWN_DISTANCE`] or more horizontally
/// from every human (`humans`; none known is never beyond).
pub fn beyond_every_human(at: [f32; 3], humans: &[[f32; 3]]) -> bool {
    !humans.is_empty()
        && humans
            .iter()
            .all(|&h| horizontal(h, at) >= DESPAWN_DISTANCE)
}

/// S3: the cop at `cop` with forward axis `forward` faces the racer at
/// `racer`: `dot(racer - cop, forward) > 1e-6`.
pub fn facing(racer: [f32; 3], cop: [f32; 3], forward: [f32; 3]) -> bool {
    let d: f32 = (0..3).map(|i| (racer[i] - cop[i]) * forward[i]).sum();
    d > FACING_EPSILON
}

/// Horizontal (x, z) distance in metres.
pub fn horizontal(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[cfg(test)]
mod tests;
