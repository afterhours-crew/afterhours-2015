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

/// A recorded car resolved against the installed racers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Held {
    /// Index into the installed personas.
    pub persona: usize,
    pub position: [f32; 3],
}
