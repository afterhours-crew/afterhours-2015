// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::crash::{Destination, route::Geometry};

#[derive(Clone, Copy)]
struct Piece {
    segment: usize,
    from: f32,
    to: f32,
    forward: bool,
}

impl Spline {
    pub(super) fn tangent(&self, offset: f32, forward: bool) -> Option<[f32; 3]> {
        let t = self.parameter(offset);
        let v = std::array::from_fn(|i| {
            self.coefficients[1][i]
                + 2. * t * self.coefficients[2][i]
                + 3. * t * t * self.coefficients[3][i]
        });
        let length = dot(v, v).sqrt();
        if !length.is_finite() || length < 0.000_001 {
            return None;
        }
        let scale = if forward { 1. / length } else { -1. / length };
        Some(v.map(|n| n * scale))
    }
}

impl Network {
    fn lane_pieces(
        &self,
        pieces: &mut Vec<Piece>,
        lane: usize,
        from: Option<Location>,
        to: Option<Location>,
        forward: bool,
    ) -> Result<(), Error> {
        let ids = &self.lanes.get(lane).ok_or(Error::Shape)?.segments;
        let index = |p: Location| {
            ids.iter()
                .position(|&id| id == p.segment)
                .ok_or(Error::Shape)
        };
        let start = from
            .map(index)
            .transpose()?
            .unwrap_or(if forward { 0 } else { ids.len() - 1 });
        let end = to
            .map(index)
            .transpose()?
            .unwrap_or(if forward { ids.len() - 1 } else { 0 });
        if (forward && start > end) || (!forward && start < end) {
            return Err(Error::Shape);
        }
        for n in 0..=start.abs_diff(end) {
            if pieces.len() >= MAX_SEGMENTS {
                return Err(Error::Bound);
            }
            let i = if forward { start + n } else { start - n };
            let length = self.segments[ids[i]].spline.length();
            pieces.push(Piece {
                segment: ids[i],
                forward,
                from: if i == start {
                    from.map(|p| p.offset)
                } else {
                    None
                }
                .unwrap_or(if forward { 0. } else { length }),
                to: if i == end { to.map(|p| p.offset) } else { None }.unwrap_or(if forward {
                    length
                } else {
                    0.
                }),
            });
        }
        Ok(())
    }

    /// Project onto the route toward the next checkpoint, independently of the
    /// vehicle's heading. The path follows precomputed successors, with no
    /// per-movement graph search. All geometry remains bounded by the network.
    /// The lane pieces of the shortest route from `from` to the target, in
    /// travel order, or None when no route exists.
    fn pieces(&self, from: Location, target: &Target) -> Result<Option<Vec<Piece>>, Error> {
        if self.distance(from, target)?.is_none() {
            return Ok(None);
        }
        let a = &self.segments[from.segment];
        let b = &self.segments[target.location.segment];
        let endpoints = self.endpoints(from)?;
        let best = endpoints
            .into_iter()
            .min_by(|(a, da), (b, db)| (da + target.nodes[*a]).total_cmp(&(db + target.nodes[*b])))
            .ok_or(Error::Shape)?;
        let direct = a.lane == b.lane
            && (from.segment == target.location.segment
                || ((a.before + from.offset) - (b.before + target.location.offset)).abs()
                    <= best.1 + target.nodes[best.0]);
        let mut pieces = Vec::new();
        if direct {
            let forward = a.before + from.offset <= b.before + target.location.offset;
            self.lane_pieces(
                &mut pieces,
                a.lane,
                Some(from),
                Some(target.location),
                forward,
            )?;
        } else {
            let mut node = best.0;
            self.lane_pieces(
                &mut pieces,
                a.lane,
                Some(from),
                None,
                node == self.lanes[a.lane].end,
            )?;
            let mut count = 0;
            while let Some((lane, next)) = target.steps[node] {
                count += 1;
                if count > self.adjacent.len() || target.nodes[next] >= target.nodes[node] {
                    return Err(Error::Shape);
                }
                self.lane_pieces(
                    &mut pieces,
                    lane,
                    None,
                    None,
                    node == self.lanes[lane].start,
                )?;
                node = next;
            }
            let lane = &self.lanes[b.lane];
            if node != lane.start && node != lane.end {
                return Err(Error::Shape);
            }
            self.lane_pieces(
                &mut pieces,
                b.lane,
                None,
                Some(target.location),
                node == lane.start,
            )?;
        }
        Ok(Some(pieces))
    }

    /// Points every `step` metres along the shortest route from `from` to the
    /// target, on the road splines, ending at the target. None when no route
    /// exists. Research/diagnostic sampling; bounded by the segment count.
    pub fn path_samples(
        &self,
        from: Location,
        target: &Target,
        step: f32,
    ) -> Result<Option<Vec<[f32; 3]>>, Error> {
        Ok(self
            .path_locations(from, target, step)?
            .map(|locations| locations.iter().map(Location::point).collect()))
    }

    /// The route locations behind `path_samples`: each sample keeps the
    /// segment and offset of the route lane that produced it, which the
    /// nearest-road query can resolve to another lane near a junction.
    pub fn path_locations(
        &self,
        from: Location,
        target: &Target,
        step: f32,
    ) -> Result<Option<Vec<Location>>, Error> {
        if !(1.0..=1_000.).contains(&finite(step)?) {
            return Err(Error::Bound);
        }
        let Some(pieces) = self.pieces(from, target)? else {
            return Ok(None);
        };
        let mut out = Vec::new();
        let mut carry = 0.;
        for piece in &pieces {
            let spline = &self.segments[piece.segment].spline;
            let length = (piece.to - piece.from).abs();
            let mut along = carry;
            while along <= length {
                if out.len() >= MAX_SEGMENTS * 64 {
                    return Err(Error::Bound);
                }
                let offset = if piece.forward {
                    piece.from + along
                } else {
                    piece.from - along
                };
                out.push(Location {
                    segment: piece.segment,
                    offset,
                    point: spline.at(offset),
                });
                along += step;
            }
            carry = along - length;
        }
        let end = target.location;
        out.push(Location {
            point: self.segments[end.segment].spline.at(end.offset),
            ..end
        });
        Ok(Some(out))
    }

    /// The lane that holds a segment, or None for an unknown segment.
    pub fn lane(&self, segment: usize) -> Option<usize> {
        self.segments.get(segment).map(|s| s.lane)
    }

    /// The location's lane end nodes with the road distance to each, as the
    /// distance query uses them (lane start first).
    pub fn endpoint_distances(&self, location: Location) -> Result<[(usize, f32); 2], Error> {
        self.endpoints(location)
    }

    pub fn recovery(
        &self,
        from: Location,
        target: &Target,
        sharp_degrees: f32,
    ) -> Result<Option<Geometry>, Error> {
        if !(0.0..=180.).contains(&finite(sharp_degrees)?) {
            return Err(Error::Bound);
        }
        let Some(distance) = self.distance(from, target)? else {
            return Ok(None);
        };
        let Some(pieces) = self.pieces(from, target)? else {
            return Ok(None);
        };
        let first = pieces.first().ok_or(Error::Shape)?;
        let spline = &self.segments[first.segment].spline;
        let Some(forward) = spline.tangent(first.from, first.forward) else {
            return Ok(None);
        };
        let right = [forward[2], 0., -forward[0]];
        if dot(right, right) < 0.000_001 {
            return Ok(None);
        }
        let threshold = crate::crt_math::cosf(sharp_degrees * std::f32::consts::PI * (1. / 180.));
        let mut travelled = 0.;
        let mut corner = None;
        for pair in pieces.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            travelled += (a.to - a.from).abs();
            let Some(end) = self.segments[a.segment].spline.tangent(a.to, a.forward) else {
                return Ok(None);
            };
            let Some(start) = self.segments[b.segment].spline.tangent(b.from, b.forward) else {
                return Ok(None);
            };
            if dot(end, start) < threshold {
                corner = Some(travelled);
                break;
            }
        }
        Ok(Some(Geometry {
            destination: Destination {
                position: spline.at(first.from),
                basis: [right, [0., 1., 0.], forward],
            },
            distance,
            corner,
        }))
    }
}
