// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! RECORDED INPUT for the reference replay. A live session never reads it.
//!
//! An official session's host held roaming racers that this server's own
//! population cannot reproduce from one recorded driver: racers it had
//! activated before that driver joined, or for other players of the session.
//! The capture rows hold each such car's creation and deletion. The replay
//! harness hands the cars live at the current recorded time to the world
//! loop through [`crate::net::WorldIo::recorded_rival_cars`]. That method's
//! default, which the live socket keeps, gives none, and no client message
//! reaches this type. With none given,
//! [`super::population::Population::advance`] takes the decisions it took
//! before this module existed.

/// One roster racer's car that the recording's host holds at this moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Car {
    /// The racer's installed persona: the provider and personality ordinals
    /// published on its actor.
    pub words: [u16; 2],
    /// Where the recording's host created the car.
    pub position: [f32; 3],
}

/// The server's own account of one car the recording holds, for the replay's
/// report ([`crate::net::WorldIo::recorded_rivals_held`]): what the rival
/// population has for that racer after its last advance. It changes no
/// decision.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Holding {
    /// The racer's persona words, as the input named them.
    pub words: [u16; 2],
    /// The roster racer's ordinal.
    pub racer: usize,
    /// `Some(true)`: the population activated the racer for the recorded
    /// car; `Some(false)`: it moved a racer it already had; `None`: it
    /// already had the racer with a car and kept that car, or has not
    /// advanced since the car was named.
    pub placed: Option<bool>,
    /// The racer's participant ghost while it is active.
    pub participant: Option<u16>,
    /// The racer's car (vehicle ghost) while it has one.
    pub vehicle: Option<u16>,
}

/// A recorded car resolved against the installed racers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Held {
    /// Index into the installed personas.
    pub persona: usize,
    pub position: [f32; 3],
}
