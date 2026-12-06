// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Owned road measurements for the road-driving query, taken from the
//! installed road network (E916: `RoadNetworkEntityData` with 8,652 lane
//! segments, each a sampled spline with an integer speed limit in mph, a
//! lane width and a lane direction). The caller converts installed content
//! into [`Segment`]s and attaches the native lane query
//! ([`crate::road_distance::Network`], built from the same `LaneSegment`
//! objects in the same order); [`Network::sample`] answers the
//! measurements the query contract (E904) needs: the distance to the lane,
//! the lane's speed limit and an owned wrong-direction classification.
//!
//! The lane, traced in the server road query (NFS16 0x1446a0b10, police-r13
//! wrongway trace and verifier): the per-vehicle lane lookup (road service
//! slot 1 0x144112140, layer mask 0xFFFF, no direction) runs the grid
//! search 0x14410d2b0 over the 3x3 EBX-Grid cells around the car with no
//! radius, picks the lane point with the smallest `sqrt(dx² + (5·dy)² +
//! dz²)` (closure 0x14410f750) and evaluates the Bézier at the projected
//! distance along: [`crate::road_distance::Network::locate`] ports it. The
//! on-road distance is the plain unsigned 3D distance to that Bézier point
//! (0x144111810), which the road query compares with MaxDistToSegment.
//! With no candidate lane the query returns before changing any state
//! (0x1446a0c8b, 0x1446a0ccb): [`Network::sample`] answers None.
//!
//! Classification, traced in the server road query (NFS16 0x1446a10da to
//! 0x1446a1227, lane direction at lane segment `+0xd0`, SDK
//! `LaneDirection` Forward 1, Backward 2, Any 3), on the normalized
//! velocity:
//! - Forward: the Bézier tangent at the lane point (0x1440203b0) against
//!   the velocity below cosine -0.8; Backward: the reversed tangent;
//! - Any (two-way): the Bézier lane point, seen from the car, against the
//!   car's first transform row below cosine -0.4, while the velocity's
//!   forward component (third row) is not negative.
//!
//! The native query reads the lane from its road manager; here they are
//! server measurements, never a client assertion.
use super::{Error, finite, road::Sample};
use crate::road_distance;
use std::sync::Arc;

pub const MAX_SEGMENTS: usize = 65_536;
pub const MAX_POINTS: usize = 64;
/// Native wrong-direction cosine against a directional lane's tangent
/// (constant at 0x142033880).
pub const WRONG_WAY_COSINE: f32 = -0.8;
/// Native two-way side cosine: the lane point against the car's first
/// transform row (constant at 0x141f7c81c).
pub const TWO_WAY_SIDE_COSINE: f32 = -0.4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Any,
    Forward,
    Backward,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    /// Installed integer speed limit in mph.
    pub speed_limit_mph: u16,
    pub width: f32,
    pub direction: Direction,
    /// Sampled spline points in order (at least two, finite).
    pub points: Vec<[f32; 3]>,
}

impl Segment {
    fn validate(&self) -> Result<(), Error> {
        if self.points.len() < 2 || self.points.len() > MAX_POINTS {
            return Err(Error::Bound);
        }
        for point in &self.points {
            for c in point {
                finite(*c)?;
            }
        }
        // Every piece must have a finite extent: the lane query measures
        // distances along and to it.
        for pair in self.points.windows(2) {
            for (b, a) in pair[1].iter().zip(&pair[0]) {
                finite(b - a)?;
            }
        }
        if !(self.width.is_finite() && self.width > 0.0) {
            return Err(Error::NonFinite);
        }
        Ok(())
    }
}

/// The car's orientation as the server road query reads it from the car's
/// pose: the first and third rows of its transform (`+0x00`, `+0x20`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heading {
    pub side: [f32; 3],
    pub forward: [f32; 3],
}

#[derive(Clone, Debug)]
pub struct Network {
    segments: Vec<Segment>,
    /// The native lane query over the same segments (index for index).
    /// Without it nothing is on a road.
    locator: Option<Arc<road_distance::Network>>,
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Network {
    pub fn new(segments: Vec<Segment>) -> Result<Self, Error> {
        if segments.is_empty() || segments.len() > MAX_SEGMENTS {
            return Err(Error::Bound);
        }
        for segment in &segments {
            segment.validate()?;
        }
        Ok(Self {
            segments,
            locator: None,
        })
    }

    /// Attach the native lane query built from the same `LaneSegment`
    /// objects in the same order (segment `i` here is its segment `i`).
    pub fn with_locator(mut self, locator: Arc<road_distance::Network>) -> Result<Self, Error> {
        if locator.segment_count() != self.segments.len() {
            return Err(Error::Bound);
        }
        self.locator = Some(locator);
        Ok(self)
    }

    /// Whether the native lane query is attached ([`Self::sample`] answers
    /// None without it).
    pub fn located(&self) -> bool {
        self.locator.is_some()
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// Road-driving query sample for an owned car, or None when the lane
    /// query finds no candidate lane (or none is attached).
    pub fn sample(
        &self,
        position: [f32; 3],
        velocity: [f32; 3],
        heading: Heading,
    ) -> Result<Option<Sample>, Error> {
        for c in position.iter().chain(&velocity) {
            finite(*c)?;
        }
        let Some(locator) = self.locator.as_deref() else {
            return Ok(None);
        };
        let Some(location) = locator.locate(position).map_err(|_| Error::Bound)? else {
            return Ok(None);
        };
        let segment = self.segments.get(location.segment()).ok_or(Error::Bound)?;
        let point = location.point();
        let to_lane = [0, 1, 2].map(|k| point[k] - position[k]);
        let distance = finite(dot(to_lane, to_lane).sqrt())?;
        let speed = finite(dot(velocity, velocity).sqrt())?;
        let wrong_direction = if speed <= f32::EPSILON {
            false
        } else {
            let unit = velocity.map(|v| v / speed);
            match segment.direction {
                Direction::Forward | Direction::Backward => {
                    // A degenerate tangent has no direction to be against.
                    let tangent = locator.tangent(location).map_err(|_| Error::Bound)?;
                    tangent.is_some_and(|tangent| {
                        let sign = if segment.direction == Direction::Backward {
                            -1.0
                        } else {
                            1.0
                        };
                        dot(tangent.map(|v| sign * v), unit) < WRONG_WAY_COSINE
                    })
                }
                Direction::Any => {
                    distance > f32::EPSILON
                        && dot(heading.side, to_lane.map(|v| v / distance)) < TWO_WAY_SIDE_COSINE
                        && dot(heading.forward, unit) >= 0.0
                }
            }
        };
        Ok(Some(Sample {
            speed_limit: f32::from(segment.speed_limit_mph),
            speed_limit_override: None,
            distance_to_segment: distance,
            speed_metres_per_second: speed,
            wrong_direction,
        }))
    }
}

#[cfg(test)]
mod tests;
