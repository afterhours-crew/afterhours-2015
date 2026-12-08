// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! RECORDED INPUT for a replay: the cops that other racers' pursuits hold.
//!
//! Why it exists (#409, research note "Other cars in the Outlaw
//! recordings"): the official host of a recorded session ran pursuits for
//! other human racers. Its startPursuit (0x1446357d0) looks up the mode
//! holding the racer (0x14462d720 at 0x144635a1a) and the mode holding the
//! cop (0x144635b9c). TRACED: with both present it returns without joining
//! (0x144635bb2-0x144635bb5); with a held cop and a racer that has no
//! pursuit it moves the cop to that racer's new pursuit
//! (0x144635bbb-0x144635c4a). OBSERVED in drag ep4: officer 7564 belongs to
//! racer 108's pursuit from row 117306 to row 118735, and the recorder's
//! report `[7564, 401]` in row 117445 adds nothing to racer 401's pursuit;
//! officer 33 of racer 401's pursuit is taken by racer 103's pursuit in row
//! 96415, whose own row holds officer 33's removal from racer 401's mode
//! (RpcReferences selector 1 method 1, selector 14 method 0, GameModeRoot
//! method 3, TargetVisibility selector 46 method 1: the list calls of a
//! dropped cop), and the host keeps the officer and its car until row
//! 99269.
//!
//! This server hosts one racer per world, so no second pursuit exists for
//! those lookups to find. A replay of a recorded drive is therefore given
//! the one fact the lookups need: "this cop is in another racer's pursuit
//! now" ([`Held`]). The rules around it stay this server's own traced
//! behaviour, on the path a second racer's pursuit would use:
//!
//! - the other pursuit's mode holds the cop as the escape mode does
//!   ([`super::dispatch::Dispatch::mode_add`], S5: holds + 1, a soft chase
//!   ends) and its end releases the hold
//!   ([`super::dispatch::Dispatch::mode_remove`]), so the dispatch manager
//!   does not despawn the cop meanwhile (S6 skips a cop with holds);
//! - a pursued racer's sighting of a held cop joins nothing
//!   ([`super::tracker::Tracker::set_held_elsewhere`]);
//! - a cop of this session's own pursuit that becomes held leaves its mode
//!   as a dropped cop does ([`super::session::Session::release_cop`]).
//!
//! Between two such pursuits the official host can keep a cop that no
//! pursuit holds: its dispatch manager despawns a released cop with no
//! holds only at 400 m or more from EVERY human (S6, TRACED 0x144618920),
//! and the official host's other humans are not in this world. OBSERVED in
//! drag ep4: racer 108's first pursuit releases officer 7564 in row 116349
//! and its second takes the same officer in row 117306; the recording
//! client names the officer in between (row 116516). That outcome of the
//! host's S6 is recorded input too ([`Input::kept`]): this server's S6
//! skips a kept cop and nothing else changes for it (it may be sighted
//! and joined like any free cop).
//!
//! CONSTRUCTED: the goals of a taken cop. Officially it chases the other
//! racer (drag ep4 row 96415: ChaseTargetGoal and LookForLawbreakersGoal on
//! racer 103); that racer is no participant of this server, so the cop
//! takes the wander pair a dropped cop takes.
//!
//! Who can supply it: only a program that embeds the server and implements
//! its world I/O (`net::WorldIo::recorded_other_pursuits`; the reference
//! harness). The live socket answers `None`, no command-line option or
//! configuration file names it and no client message reaches it. With none
//! given nothing here runs and the world loop is unchanged.
//!
//! What was done with the input is counted by the world loop ([`Tally`])
//! and handed back to the embedding program, so its report can state the
//! server's own count and a check can fail a run whose input was not
//! applied in full.

use std::collections::{BTreeMap, BTreeSet};

/// Bound on the cops held at once (the cop pool is far smaller).
pub const MAX_HELD: usize = 64;

/// One cop another racer's pursuit holds now.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Held {
    /// The cop's participant on this server.
    pub cop: u16,
    /// The other racer as the recording names it. A label for the account
    /// only: it is no participant of this server and is never resolved.
    pub racer: u16,
}

/// The input's present state.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Input {
    /// The cops other racers' pursuits hold now.
    pub held: Vec<Held>,
    /// The cops no pursuit holds that the recording's host keeps now (its
    /// S6 did not despawn them between two recorded pursuits).
    pub kept: Vec<u16>,
}

/// A recorded input the bounds refuse.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    TooMany,
    /// One cop named twice.
    Repeated,
}

/// The world loop's own account of what it did with the input.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Tally {
    /// Holds begun: a live cop the input newly names.
    pub taken: usize,
    /// Of those, cops this session's own pursuit held in its mode and
    /// released to the other pursuit.
    pub left_own_pursuit: usize,
    /// Sightings of a held cop by a pursued racer that joined nothing.
    pub sightings_not_joined: usize,
    /// Holds ended: the input no longer names the cop, or the cop is gone.
    pub released: usize,
    /// Of those, cops that were gone from the world before the input
    /// released them.
    pub gone_while_held: usize,
    /// The cops held now.
    pub held: usize,
    /// Keeps begun (a live cop the input newly names as kept by the host
    /// with no pursuit), keeps ended, and the cops kept now.
    pub kept: usize,
    pub kept_ended: usize,
    pub keeping: usize,
}

/// What one application of the input changed.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Change {
    /// Cops newly held, in id order.
    pub taken: Vec<u16>,
    /// Cops no longer held that still live, in id order.
    pub released: Vec<u16>,
}

/// The cops other racers' pursuits hold, as last applied.
#[derive(Clone, Debug, Default)]
pub struct Others {
    held: BTreeMap<u16, u16>,
    kept: BTreeSet<u16>,
    tally: Tally,
}

impl Others {
    /// Whether another racer's pursuit holds `cop`.
    pub fn holds(&self, cop: u16) -> bool {
        self.held.contains_key(&cop)
    }
    /// The held cops.
    pub fn cops(&self) -> BTreeSet<u16> {
        self.held.keys().copied().collect()
    }
    /// Whether the recording's host keeps `cop` with no pursuit holding
    /// it: S6 does not despawn it.
    pub fn keeps(&self, cop: u16) -> bool {
        self.kept.contains(&cop)
    }
    pub fn tally(&self) -> Tally {
        self.tally
    }
    /// Apply the input's present state: `held` are the cops other pursuits
    /// hold now, `live` the cops this world has. A named cop that does not
    /// live is not held (and is taken once it does); a held cop that no
    /// longer lives is dropped without a release.
    pub fn set(&mut self, input: &Input, live: &[u16]) -> Result<Change, Error> {
        let Input { held, kept } = input;
        if held.len() > MAX_HELD || kept.len() > MAX_HELD {
            return Err(Error::TooMany);
        }
        let mut wanted = BTreeMap::new();
        for h in held {
            if wanted.insert(h.cop, h.racer).is_some() {
                return Err(Error::Repeated);
            }
        }
        let kept: BTreeSet<u16> = kept.iter().copied().filter(|c| live.contains(c)).collect();
        self.tally.kept += kept.difference(&self.kept).count();
        self.tally.kept_ended += self.kept.difference(&kept).count();
        self.tally.keeping = kept.len();
        self.kept = kept;
        wanted.retain(|cop, _| live.contains(cop));
        let mut change = Change::default();
        for &cop in self.held.keys() {
            if !wanted.contains_key(&cop) {
                self.tally.released += 1;
                if live.contains(&cop) {
                    change.released.push(cop);
                } else {
                    self.tally.gone_while_held += 1;
                }
            }
        }
        for &cop in wanted.keys() {
            if !self.held.contains_key(&cop) {
                self.tally.taken += 1;
                change.taken.push(cop);
            }
        }
        self.held = wanted;
        self.tally.held = self.held.len();
        Ok(change)
    }
    /// The session's own pursuit released `cop` to the other pursuit.
    pub fn count_left_own_pursuit(&mut self) {
        self.tally.left_own_pursuit += 1;
    }
    /// A pursued racer's sighting of a held cop joined nothing.
    pub fn count_sighting_not_joined(&mut self) {
        self.tally.sightings_not_joined += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(cop: u16) -> Held {
        Held { cop, racer: 108 }
    }
    fn input(held: &[Held]) -> Input {
        Input {
            held: held.to_vec(),
            kept: vec![],
        }
    }

    /// A cop is taken when the input first names it while it lives and
    /// released when the input stops naming it; the tally counts both.
    #[test]
    fn a_hold_begins_and_ends_with_the_input() {
        let mut others = Others::default();
        assert_eq!(others.set(&input(&[]), &[5, 6]).unwrap(), Change::default());
        assert_eq!(others.tally(), Tally::default());
        let change = others.set(&input(&[held(5)]), &[5, 6]).unwrap();
        assert_eq!(change.taken, [5]);
        assert!(others.holds(5) && !others.holds(6));
        assert_eq!(
            others.set(&input(&[held(5)]), &[5, 6]).unwrap(),
            Change::default()
        );
        let change = others.set(&input(&[]), &[5, 6]).unwrap();
        assert_eq!(change.released, [5]);
        assert!(!others.holds(5));
        assert_eq!(
            others.tally(),
            Tally {
                taken: 1,
                released: 1,
                ..Tally::default()
            }
        );
    }

    /// A named cop that is not in the world is not held; one that goes
    /// while held is dropped with no release for the caller to act on.
    #[test]
    fn only_a_live_cop_is_held() {
        let mut others = Others::default();
        assert_eq!(
            others.set(&input(&[held(9)]), &[5]).unwrap(),
            Change::default()
        );
        assert!(!others.holds(9));
        assert_eq!(others.set(&input(&[held(9)]), &[5, 9]).unwrap().taken, [9]);
        assert_eq!(
            others.set(&input(&[held(9)]), &[5]).unwrap(),
            Change::default()
        );
        let tally = others.tally();
        assert_eq!(
            (
                tally.taken,
                tally.released,
                tally.gone_while_held,
                tally.held
            ),
            (1, 1, 1, 0)
        );
    }

    /// A cop the host keeps with no pursuit is kept only while it lives
    /// and the input names it; a hold and a keep are counted apart.
    #[test]
    fn a_keep_begins_and_ends_with_the_input() {
        let mut others = Others::default();
        let kept = |cops: &[u16]| Input {
            held: vec![],
            kept: cops.to_vec(),
        };
        assert_eq!(others.set(&kept(&[5, 9]), &[5]).unwrap(), Change::default());
        assert!(others.keeps(5) && !others.keeps(9) && !others.holds(5));
        others.set(&kept(&[5]), &[5]).unwrap();
        others.set(&input(&[held(5)]), &[5]).unwrap();
        assert!(!others.keeps(5) && others.holds(5));
        let tally = others.tally();
        assert_eq!(
            (tally.kept, tally.kept_ended, tally.keeping, tally.taken),
            (1, 1, 0, 1)
        );
    }

    #[test]
    fn a_repeated_cop_or_too_many_are_refused() {
        let mut others = Others::default();
        assert_eq!(
            others.set(&input(&[held(5), held(5)]), &[5]),
            Err(Error::Repeated)
        );
        let many: Vec<Held> = (0..=MAX_HELD as u16).map(held).collect();
        assert_eq!(others.set(&input(&many), &[]), Err(Error::TooMany));
        assert_eq!(others.tally(), Tally::default());
    }
}
