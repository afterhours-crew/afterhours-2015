// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! RECORDED INPUT for a replay: the official host's roadblock deployment
//! decisions for the pursued racer, in place of this server's own roll.
//!
//! Why it exists (#409, research note "Pursuit specification" §11.49,
//! §11.63 and §11.64): which roadblock the official host deployed, and
//! when, came from a draw of its manager's generator and from the cars of
//! every driver near the site. The generator's position is the whole
//! session's history and the other cars are the official host's own
//! population; no capture holds either. The decisions themselves are in the
//! capture: the `D?_Cops` state-2 RPC rows that share their row with a
//! RoadblockDeploy fine on the racer's tracker ([`Decision`]), and the
//! other state-2 rows of the episode, which share their row with no fine
//! on the racer, each with its next state row ([`Standing`]; OBSERVED rows:
//! the recorded driver smashed two such roadblocks in drag ep4). For whom
//! the official host deployed them is NOT KNOWN: another racer of its
//! session, or the pursued racer again (a record is fined only for its
//! first deployment of an entry, TRACED, so a re-deployment for the same
//! racer is also a state-2 row with no fine; 26 of drag ep4's 64 are at
//! sites with an earlier fined deployment in the episode). A replay of a recorded drive, whose driver steers through the
//! roadblocks the official host had deployed, is given those rows.
//!
//! Who can supply it: only a program that embeds the server and builds its
//! own [`crate::net::WorldServe`] (the reference harness, after
//! `cli::prepare_world`). The server binary's own starts set
//! `recorded_roadblocks: None`, no command-line option or configuration
//! file names it, and no client message reaches it. With none given the
//! world loop is unchanged: the traced roll on the manager's own generator
//! ([`super::Manager::frame_among`]) and the cars of its own AI drivers.
//!
//! What it replaces, for a pursuit that has decisions: the roll's outcome
//! ([`super::Manager::frame_among_with`]: no draw is taken) and the skip
//! for an AI driver's car near the site (the official host's skip is
//! already part of its decision; this server's own traffic and police
//! stand elsewhere). Everything else stays the manager's own traced
//! behaviour: the scan period, the reservations, the skip for a player's
//! car within MinDistanceToPlayer, the deploy check, the record's activity,
//! the fines and the smash check. How long a deployed roadblock stands is
//! recorded too: the official host kept one while any racer's record was
//! within MaxDistanceToPlayer and removed it once no player's car was
//! within MinDistanceToPlayer, and which record or car kept each one
//! standing is not established (the recorder's reports of other racers
//! are partly in the captures and were not tested against these rows;
//! drag ep4: D2 selector 82, deployed for the
//! racer at +705.4 s, stood 273 s and was smashed by the recorded driver
//! at +860.7 s; with this session's one record the manager's own removal
//! takes it away long before). So a roadblock a decision deploys is held
//! until the site's next recorded state row, and a [`Standing`] roadblock
//! is deployed with no fine and no roll at its recorded row and held until
//! its next one ([`super::Manager::hold`], [`super::Manager::release`]).
//! When the pursuit ends the roadblocks still held are freed
//! ([`super::Manager::free`]) and the manager's own removal takes them.
//!
//! CONSTRUCTED: a decision is taken by the first scan, from half a scan
//! period before its recorded time on, in which the manager offers its site
//! to the pursued racer. The recorded time is the capture row's offset from
//! the pursuit mode's creation row; this server's time is the frame's
//! offset from the first frame its manager sees the live pursuit (the frame
//! after the one that creates it), and its scan phase is its own, so a
//! decision lands on the scan nearest its recorded time, or on a later one
//! when the site is not offered then. A decision whose site is
//! never offered is not taken ([`Replay::follow`] returns it when the
//! pursuit ends); nothing is deployed without the manager's own check.
//!
//! What was taken is counted here, not by the program that gave the input:
//! [`Decisions::ledger`] holds one [`Tally`] per pursuit the roadblock
//! frame saw, in the order the input is matched by, so the embedding
//! program's report can say which pursuit took which rows and a check can
//! fail a run whose input was not taken in full.

use super::Candidate;
use std::sync::{Arc, Mutex, PoisonError};

/// Bound on the pursuits of one session's decisions.
pub const MAX_PURSUITS: usize = 64;
/// Bound on one pursuit's decisions and on its standing roadblocks (the
/// longest official episode has 38 and 64).
pub const MAX_DECISIONS: usize = 1024;

/// One official deployment for the pursued racer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decision {
    /// Seconds from the pursuit's creation to the deployment's capture row.
    pub at: f64,
    /// Seconds from the pursuit's creation to the site's next state row
    /// (its removal or reservation); infinite when the roadblock outlived
    /// the pursuit.
    pub until: f64,
    /// The district's index in the content's order (D1 to D4).
    pub district: usize,
    /// The roadblock's serializer in the district's sub-level (the wire
    /// selector plus one), as [`super::Event::State`] names it.
    pub serializer: usize,
}

/// A state-2 row of the pursuit's time that shares its row with no fine on
/// the pursued racer (OBSERVED), with the site's next state row. For whom
/// the official host deployed the roadblock is not known (module docs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    /// Seconds from the pursuit's creation to the state-2 row (zero for a
    /// roadblock that stood at the creation).
    pub from: f64,
    /// Seconds from the pursuit's creation to its next state row; infinite
    /// for a roadblock that outlived the pursuit.
    pub to: f64,
    pub district: usize,
    pub serializer: usize,
}

/// One pursuit's recorded roadblock rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pursuit {
    /// In time order.
    pub decisions: Vec<Decision>,
    pub standing: Vec<Standing>,
}

/// A recorded input the bounds refuse.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    TooManyPursuits,
    TooManyDecisions,
    /// A start that is not finite or is negative, or an end before its
    /// start.
    Time,
    /// Decisions not in time order.
    Order,
}

/// The recorded decisions of a session's pursuits, in the order the session
/// creates them; `None` for a pursuit without recorded decisions, which
/// runs on the server's own roll.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Decisions(Vec<Option<Pursuit>>, Ledger);

/// The world loop's own account of one pursuit of the session: what the
/// input held for it and what was done with it. Counted from the
/// [`Replay`]'s state each frame, never from the input alone.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Tally {
    /// The pursuit's place among the pursuits the roadblock frame saw
    /// begin, from 0: the position [`Decisions`] is matched by.
    pub pursuit: usize,
    /// The pursued racer's participant.
    pub racer: u16,
    /// Whether the input holds rows for this place.
    pub recorded: bool,
    /// Whether the pursuit has ended (the counts are final).
    pub ended: bool,
    /// The decisions the input holds for it.
    pub decisions: usize,
    /// Decisions a scan took (a deployment for the racer).
    pub decisions_taken: usize,
    /// Decisions not taken (so far; at the end, never).
    pub decisions_left: usize,
    /// Taken decisions' roadblocks held, and of those released at their
    /// recorded next state row.
    pub decisions_held: usize,
    pub decisions_released: usize,
    /// The standing rows the input holds for it, those held, and of those
    /// released at their recorded next state row.
    pub standing: usize,
    pub standing_held: usize,
    pub standing_released: usize,
}

/// The session's [`Tally`] list, shared with the program that gave the
/// input ([`Decisions::ledger`]). Equal to any other: it is an account,
/// not part of the input.
#[derive(Clone, Debug, Default)]
pub struct Ledger(Arc<Mutex<Vec<Tally>>>);

impl PartialEq for Ledger {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Ledger {
    /// One tally per pursuit the roadblock frame saw, in order.
    pub fn tallies(&self) -> Vec<Tally> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
    fn set(&self, tally: Tally) {
        let mut list = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match list.iter_mut().find(|t| t.pursuit == tally.pursuit) {
            Some(slot) => *slot = tally,
            None => list.push(tally),
        }
    }
}

impl Decisions {
    pub fn new(pursuits: Vec<Option<Pursuit>>) -> Result<Self, Error> {
        if pursuits.len() > MAX_PURSUITS {
            return Err(Error::TooManyPursuits);
        }
        let span = |from: f64, to: f64| from.is_finite() && from >= 0. && to >= from;
        for pursuit in pursuits.iter().flatten() {
            let Pursuit {
                decisions,
                standing,
            } = pursuit;
            if decisions.len() > MAX_DECISIONS || standing.len() > MAX_DECISIONS {
                return Err(Error::TooManyDecisions);
            }
            if !decisions.iter().all(|d| span(d.at, d.until))
                || !standing.iter().all(|s| span(s.from, s.to))
            {
                return Err(Error::Time);
            }
            if decisions.windows(2).any(|w| w[0].at > w[1].at) {
                return Err(Error::Order);
            }
        }
        Ok(Self(pursuits, Ledger::default()))
    }
    /// The recorded rows of the session's `n`-th pursuit.
    pub fn pursuit(&self, n: usize) -> Option<&Pursuit> {
        self.0.get(n)?.as_ref()
    }
    /// The world loop's account of what it did with this input.
    pub fn ledger(&self) -> Ledger {
        self.1.clone()
    }
}

/// What the manager is to do with a roadblock.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change {
    /// [`super::Manager::hold`].
    Hold { district: usize, serializer: usize },
    /// [`super::Manager::release`].
    Release { district: usize, serializer: usize },
    /// [`super::Manager::free`].
    Free { district: usize, serializer: usize },
}

/// A recorded row's place: before its time.
const WAITING: u8 = 0;
/// A decision the roll has taken, not yet held.
const TAKEN: u8 = 1;
const HELD: u8 = 2;
const GONE: u8 = 3;

#[derive(Clone, Debug)]
struct Live {
    racer: u16,
    created: f64,
    /// The pursuit's place among the session's pursuits.
    index: usize,
    /// The pursuit's index in the session; `None` when it has no recorded
    /// decisions.
    recorded: Option<usize>,
    /// Each decision's and each standing roadblock's place.
    decisions: Vec<u8>,
    standing: Vec<u8>,
}

/// The world loop's place in a session's [`Decisions`].
#[derive(Clone, Debug)]
pub struct Replay {
    decisions: Arc<Decisions>,
    /// The pursuits the session has created so far.
    begun: usize,
    live: Option<Live>,
    /// The roadblocks an ended pursuit left held.
    ended: Vec<Change>,
}

impl Replay {
    pub fn new(decisions: Arc<Decisions>) -> Self {
        Self {
            decisions,
            begun: 0,
            live: None,
            ended: Vec::new(),
        }
    }
    /// Follow the session's pursuits: `pursued` is the racer of the live
    /// pursuit this frame. A pursuit that has just ended returns the
    /// decisions it did not take.
    pub fn follow(&mut self, pursued: Option<u16>, now: f64) -> Vec<Decision> {
        let mut left = Vec::new();
        if self.live.as_ref().map(|l| l.racer) == pursued {
            return left;
        }
        self.note(true);
        if let Some(live) = self.live.take()
            && let Some(pursuit) = live.recorded.and_then(|n| self.decisions.pursuit(n))
        {
            for (d, place) in pursuit.decisions.iter().zip(live.decisions) {
                match place {
                    WAITING => left.push(*d),
                    TAKEN | HELD => self.ended.push(Change::Free {
                        district: d.district,
                        serializer: d.serializer,
                    }),
                    _ => {}
                }
            }
            for (s, place) in pursuit.standing.iter().zip(live.standing) {
                if place == HELD {
                    self.ended.push(Change::Free {
                        district: s.district,
                        serializer: s.serializer,
                    });
                }
            }
        }
        if let Some(racer) = pursued {
            let n = self.begun;
            self.begun += 1;
            let pursuit = self.decisions.pursuit(n);
            self.live = Some(Live {
                racer,
                created: now,
                index: n,
                recorded: pursuit.map(|_| n),
                decisions: vec![WAITING; pursuit.map_or(0, |p| p.decisions.len())],
                standing: vec![WAITING; pursuit.map_or(0, |p| p.standing.len())],
            });
            self.note(false);
        }
        left
    }
    /// Write the live pursuit's [`Tally`] from its rows' places.
    fn note(&self, ended: bool) {
        let Some(live) = self.live.as_ref() else {
            return;
        };
        let count = |places: &[u8], of: &[u8]| places.iter().filter(|p| of.contains(p)).count();
        self.decisions.1.set(Tally {
            pursuit: live.index,
            racer: live.racer,
            recorded: live.recorded.is_some(),
            ended,
            decisions: live.decisions.len(),
            decisions_taken: count(&live.decisions, &[TAKEN, HELD, GONE]),
            decisions_left: count(&live.decisions, &[WAITING]),
            decisions_held: count(&live.decisions, &[HELD, GONE]),
            decisions_released: count(&live.decisions, &[GONE]),
            standing: live.standing.len(),
            standing_held: count(&live.standing, &[HELD, GONE]),
            standing_released: count(&live.standing, &[GONE]),
        });
    }
    /// The changes due this frame, before the manager's frame: the
    /// roadblocks an ended pursuit left held are freed; a roadblock a
    /// decision deployed in an earlier frame is held, and released at its
    /// recorded next state row; a standing roadblock is held from its
    /// recorded row to its next.
    pub fn changes(&mut self, now: f64) -> Vec<Change> {
        let mut out = std::mem::take(&mut self.ended);
        let Some(live) = self.live.as_mut() else {
            return out;
        };
        let Some(pursuit) = live.recorded.and_then(|n| self.decisions.pursuit(n)) else {
            return out;
        };
        let at = now - live.created;
        let rows = pursuit
            .decisions
            .iter()
            .map(|d| (None, d.until, d.district, d.serializer))
            .zip(&mut live.decisions)
            .chain(
                pursuit
                    .standing
                    .iter()
                    .map(|s| (Some(s.from), s.to, s.district, s.serializer))
                    .zip(&mut live.standing),
            );
        for ((from, to, district, serializer), place) in rows {
            let due = match from {
                Some(from) => *place == WAITING && from <= at,
                None => *place == TAKEN,
            };
            if due {
                *place = HELD;
                out.push(Change::Hold {
                    district,
                    serializer,
                });
            }
            if *place == HELD && to <= at {
                *place = GONE;
                out.push(Change::Release {
                    district,
                    serializer,
                });
            }
        }
        self.note(false);
        out
    }
    /// Whether the live pursuit's deployments come from recorded decisions.
    pub fn decides(&self) -> bool {
        self.live.as_ref().is_some_and(|l| l.recorded.is_some())
    }
    /// The recorded decision this candidate takes, if one is due: the
    /// earliest untaken decision for the candidate's site whose time is no
    /// more than `lead` seconds ahead of the candidate's pursuit time. The
    /// decision and the candidate's pursuit time are returned.
    pub fn decide(&mut self, candidate: &Candidate, lead: f64) -> Option<(Decision, f64)> {
        let live = self.live.as_mut()?;
        if candidate.racer != live.racer {
            return None;
        }
        let at = candidate.now - live.created;
        let decisions = &self.decisions.pursuit(live.recorded?)?.decisions;
        let due = decisions.iter().enumerate().position(|(i, d)| {
            live.decisions[i] == WAITING
                && d.district == candidate.district
                && d.serializer == candidate.serializer
                && d.at - lead <= at
        })?;
        live.decisions[due] = TAKEN;
        let taken = (decisions[due], at);
        self.note(false);
        Some(taken)
    }
}
