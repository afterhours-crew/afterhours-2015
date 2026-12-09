// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! RECORDED INPUT for a replay: the official host's own motion of police
//! cars it simulated itself.
//!
//! Why it exists (#409, research note "Other cars in the Outlaw
//! recordings"): the host of a recorded session simulated some police cars
//! itself for a stretch. OBSERVED in drag ep4 (pose rows `src=host`,
//! `sim=host`): officer 5698's car 7185 has the recording client's own
//! samples up to capture row 92237 (+343.835 s from the mode's creation),
//! hand-off rows to +344.807 s and then 34 rows of the host's own motion
//! from row 92298 (+344.896 s) to row 92582 (+350.496 s). The recording
//! client sent no movement report for the car in that stretch, so a replay
//! of that client has none to send either, and the host's ChaseInterface
//! drop-off (`super::chase`, TRACED 0x144617a50) measured the car where
//! the host's own simulation had it: 388 m from the racer at +345.0 s,
//! 432 m at +349.0 s, dropped in the host's send at +349.095 s (row
//! 92515), after officer 8146 had joined at +346.999 s (row 92410).
//!
//! This server simulates no police car: every car's pose is the one its
//! simulating client last reported
//! ([`crate::traffic_content::population::Population::refresh_motions`]).
//! A replay of a recorded drive is therefore given the one thing the
//! official host had and the recording client did not send: where the
//! host's own simulation had the car ([`Sample`]).
//!
//! One more fact rides on a sample. A car the recording's host still
//! simulates is a car its dispatch manager had not despawned, and that
//! manager's S6 despawns a released cop with no holds only at 400 m or more
//! from EVERY human (TRACED 0x144618920); the recording's other humans are
//! not in this world. OBSERVED in drag ep4 from +344.8 to +350.5 s: car
//! 7185 is 385.9 to 442.9 m from the recorded racer (the racer's latest
//! own client sample at each of the host's 34 rows) and 110 to 121 m from
//! racer 175's car 62, whose own last row is 92566 (+350.197 s). INFERRED:
//! that racer 175 is why the host kept the car (the host's despawn call is
//! not in the recording; the rows only show both cars). So while
//! a sample stands for a cop's car this server's S6 skips the cop
//! (`net::players::pursuits`, as it skips a cop of
//! [`super::others::Input::kept`]); once the input no longer names the car
//! S6 runs on it as on any other.
//!
//! So the input does two things on this server: it gives the car's pose,
//! and it keeps S6 off the cop while a sample stands. A third effect is
//! the embedding replay's own, not this server's (READ, research
//! `tools/refplay/src/reactive_story/pursuit_poses.rs` `Track::ended` and
//! `pursuit.rs` `Mapping::release_ended`): with its option the host's last
//! row counts as the officer's last sample, so the replay releases its
//! CONSTRUCTED mapping of the officer to a server cop later. What that
//! later release moves in a run was not separated: of the 90 rows that
//! move in time in won-outlaw-01-stage, 84 lie where no sample stands
//! (OBSERVED, round 20 runs `lane-host/resume/run-off-final` against
//! `run-final`; that the later release moves them is INFERRED).
//! The sample stands for the car's pose exactly where a client's report
//! would (the population's pose of the car, which the pursuit's distances,
//! the dispatch manager and the traffic advance read), and the rules that
//! read it are this server's own.
//!
//! Who can supply it: only a program that embeds the server and implements
//! its world I/O (`net::WorldIo::recorded_host_motion`; the reference
//! harness). The live socket answers `None`, no command-line option or
//! configuration file names it and no client message reaches it: it does
//! not travel as a movement report. With none given nothing here runs and
//! the world loop is unchanged.
//!
//! What was done with the input is counted where it is applied
//! ([`Tally`]) and handed back to the embedding program, so its report can
//! state the server's own count and a check can fail a run whose input was
//! not applied in full.

/// Bound on the cars named at once (the cop pool is far smaller).
pub const MAX_CARS: usize = 64;

/// Where the recording's host had one police car at this moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// The cop's participant on this server (the car is the one it
    /// drives).
    pub cop: u16,
    /// The capture row the sample was read from. A label for the account,
    /// and what tells one sample of a car from the next.
    pub row: u32,
    pub position: [f32; 3],
    pub quaternion: [f32; 4],
    /// Metres per second.
    pub velocity: [f32; 3],
}

/// A recorded input the bounds refuse.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    TooMany,
    /// One cop named twice.
    Repeated,
    /// A value that is not finite.
    NotFinite,
}

/// The input's present state: one sample per police car the recording's
/// host simulates now. A car it no longer names takes its client's reports
/// again.
pub fn validate(samples: &[Sample]) -> Result<(), Error> {
    if samples.len() > MAX_CARS {
        return Err(Error::TooMany);
    }
    let mut cops = std::collections::BTreeSet::new();
    for sample in samples {
        if !cops.insert(sample.cop) {
            return Err(Error::Repeated);
        }
        let finite = sample
            .position
            .iter()
            .chain(&sample.quaternion)
            .chain(&sample.velocity)
            .all(|v| v.is_finite());
        if !finite {
            return Err(Error::NotFinite);
        }
    }
    Ok(())
}

/// The server's own account of what it did with the input, counted where
/// the samples are applied.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Tally {
    /// Samples taken: a sample of a live cop's car that differs from the
    /// one the car last took (its row), applied as the car's pose.
    pub taken: usize,
    /// Samples not taken, each counted once: the cop has no car in the
    /// population, or the orientation is no rotation.
    pub not_taken: usize,
    /// Cars whose recorded stretch ended: the input stopped naming them, or
    /// the car left the population while it was named.
    pub ended: usize,
    /// Of those, cars that left the population while the input still named
    /// them.
    pub gone_while_named: usize,
    /// The cars a sample stands for now.
    pub standing: usize,
    /// Inputs the bounds refused whole ([`Error`]).
    pub refused: usize,
}
