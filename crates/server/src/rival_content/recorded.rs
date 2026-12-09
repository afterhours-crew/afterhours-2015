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
//!
//! What the population does with a car the recording holds:
//!
//! - The car is created at the recorded creation row, at the recorded
//!   creation position. A racer the population had not activated is
//!   activated there; a racer it already had continues from there; a car
//!   the racer already had is handed back first, because the recording's
//!   row is the creation of a car (drag ep4, host row 141277: vehicle 6799
//!   and its sub-level are new objects of that row).
//! - While the input carries a recorded sample of the car
//!   ([`Car::sample`]), the car's state on this server is that sample:
//!   [`super::population::Population::feed_recorded`] writes it at every
//!   world tick (each run of the rival stage) and counts the ticks for
//!   the replay's report ([`Holding::samples`]). The samples are the
//!   recording client's own reports of the car. That the official host
//!   took them as the car's state is OBSERVED for drag ep4's car 1213
//!   (108 of its 109 host rows in the raw pose extract repeat an earlier
//!   client row of the same revision in all 13 pose fields; the 109th is
//!   the creation row) and INFERRED for car 6799, of which the extract
//!   has no host row. When a sample takes effect is CONSTRUCTED: the
//!   newest one at the replay's step clock is written on the next world
//!   tick with no delay, while in the capture the host's row follows the
//!   client's row it repeats by 86 to 131 ms (car 1213).
//! - When the input no longer names the car (the recorded deletion row),
//!   the car is removed at the population's next advance, and nothing is
//!   created for the racer on that tick: a cop's tail on it ends by the
//!   dispatch's own rule (S4, the target has no car). That advance waits
//!   while anything is queued for the session (`PlayerListener::ai_busy`),
//!   and the samples above are not written for a car the input no longer
//!   names: until the advance runs, the car is still there as its last
//!   written sample or a later client report left it. OBSERVED in the
//!   trial of Outlaw 01's final chase with this input (drag ep4): the
//!   tail on car 6799 ends one world tick after the input drops the car;
//!   the tail on car 1213 ends six world ticks after it, 303 ms after the
//!   deletion row, with a stowed cop's entries queued in between. What
//!   the official host did with the racer after that row is not in the
//!   input; a racer the population already had is under its own rules
//!   from the next tick (CONSTRUCTED), one it activated for the car is
//!   retired.

/// One roster racer's car that the recording's host holds at this moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Car {
    /// The racer's installed persona: the provider and personality ordinals
    /// published on its actor.
    pub words: [u16; 2],
    /// Where the recording's host created the car.
    pub position: [f32; 3],
    /// The car's recorded state at this moment: the newest sample of the
    /// car the recording holds at the current recorded time. `None` before
    /// the first sample and for a recording whose samples are not fed.
    pub sample: Option<Sample>,
}

/// One recorded sample of a held car, in world coordinates: what the
/// recording client reported for the car it simulated.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub position: [f32; 3],
    pub quaternion: [f32; 4],
    /// Metres per second.
    pub velocity: [f32; 3],
    /// Radians per second.
    pub angular_velocity: [f32; 3],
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
    /// car; `Some(false)`: it moved a racer it already had to the recorded
    /// creation position (a car that racer had was handed back first);
    /// `None`: it has not advanced since the car was named, or no road is
    /// near the recorded position and a racer it already had stays as it
    /// was.
    pub placed: Option<bool>,
    /// The racer's participant ghost while it is active.
    pub participant: Option<u16>,
    /// The racer's car (vehicle ghost) while it has one.
    pub vehicle: Option<u16>,
    /// World ticks (runs of the rival stage, not world-loop passes) in
    /// which the population wrote a recorded sample to the racer's car
    /// ([`Car::sample`]) since the recording named the racer.
    pub samples: u64,
    /// World ticks in which a sample was given and not written: the
    /// population had no car created for the recording then.
    pub samples_unwritten: u64,
}

/// A recorded car resolved against the installed racers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Held {
    /// Index into the installed personas.
    pub persona: usize,
    pub position: [f32; 3],
}
