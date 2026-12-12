// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::super::location_map::{Coordinate, Entry, Group};
use super::*;

/// Official hosts republish the rival location map about every 1.9-2.0 s
/// (E979: 369 updates, median gap 1,901 ms); membership changes go at once.
pub const RIVAL_MAP_PERIOD_MS: u64 = 1900;

/// Official hosts republish the human location map (location service slot 3)
/// about once a second while its members only move: an official story
/// session's human map had 95 updates over 1,018 s, median gap 1,000 ms,
/// shortest 697 ms, also while racing. Membership changes go at once.
pub const HUMAN_MAP_PERIOD_MS: u64 = 1000;

/// Official hosts republish the police location map (location service slot
/// 1) on its own cadence, membership changes included: the median gap
/// between its updates is 2.1 s (MRO map 676, e1026 619 and Manu 630
/// 2.100 s, drag 2086 2.200 s), and a cop joining a CopMap is listed from 0
/// to about 3.1 s later (Manu 29 of 29 within 0.25 s, Outlaw Medium Long at
/// +0.25, +2.0, +2.1, +2.1 and +3.1 s).
pub const POLICE_MAP_PERIOD_MS: u64 = 2100;

/// The local human's group in its location map. Every official story
/// session lists the human under one group, and the client hides a pursuing
/// cop whose group differs (0x14439ae50 -> 0x14439ab20), so police are
/// listed under the same value. Other group values remain codec data.
pub const LOCAL_HUMAN_GROUP: u8 = 1;

/// A session's police location map and the clock of its publications.
#[derive(Clone, Copy, Debug)]
pub(super) struct PoliceMap {
    /// Created with the first listed cop, then kept and bound.
    id: Option<u16>,
    /// The session's first police sync: publications fall on the ticks
    /// `anchor_ms + k * POLICE_MAP_PERIOD_MS`.
    anchor_ms: u64,
    /// The last tick evaluated.
    tick: Option<u64>,
}

impl Players {
    /// The session's police location map, once created.
    pub(super) fn police_map(&self, connection: u8, persona: u64) -> Option<u16> {
        self.police_maps.get(&(connection, persona))?.id
    }

    /// Publish this session's pursuing cops for the client's minimap. The
    /// minimap draws a cop only if the cop is in the map bound to the
    /// location service's slot 1 or 2 (0x14439cf00, slot 1 is the service's
    /// +0x1d0 through 0x14439c750 at svc+0x30), under the local human's
    /// group (0x14439ae50), and on its pursuit's CopMap (0x144271290).
    /// Official hosts bind such a map (e1026 619, MRO 676, drag 2086) and
    /// list the pursuing cops in it under the racer's group (643 of 643
    /// samples).
    ///
    /// Each entry is a cop participant this session owns, never one listed
    /// in its rival map (the client takes a participant's group from the
    /// first map that lists it, and a non-cop in slot 1 loses its marker),
    /// with its car's world position. The map is created with the first cop
    /// and kept, empty, when the last one leaves; slot 1 is never sent as 0
    /// once bound (an unresolvable slot-1 reference clears the slot-2 field
    /// instead, 0x14439c90a-0x14439c930). Slots 0, 2 and 3 are left alone.
    ///
    /// Publications, membership changes included, fall on the map's own
    /// ticks, [`POLICE_MAP_PERIOD_MS`] apart from the session's first call:
    /// the first call in a tick publishes what changed, later calls in the
    /// same tick publish nothing. An error changes nothing.
    pub fn sync_police_locations(
        &mut self,
        connection: u8,
        persona: u64,
        cops: &[(u16, [f32; 3])],
        site: crate::world_activation::Site,
        now_ms: u64,
    ) -> Result<Vec<Record>, Error> {
        if cops.len() > 128 {
            return Err(Error::Bound);
        }
        if connection == 0 || persona == 0 {
            return Err(Error::Shape);
        }
        let scene = self
            .objects
            .scene(site.scene_key)
            .ok_or(Error::UnknownObject)?;
        let Some(state::Object {
            current: Update::SubLevel { profile, fields },
            ..
        }) = self.objects.get(scene)
        else {
            return Err(Error::TypeMismatch);
        };
        if profile.kinds().get(site.serializer) != Some(&sublevel::Kind::RpcFourReferences) {
            return Err(Error::TypeMismatch);
        }
        let profile = profile.clone();
        let bound = match fields.get(site.serializer) {
            Some(Some(sublevel::Update::FourReferences(values))) => values[1].unwrap_or(0),
            _ => return Err(Error::TypeMismatch),
        };
        let key = (connection, persona);
        let previous = self.police_maps.get(&key).copied();
        let owned = previous.and_then(|s| s.id);
        if bound != 0 && Some(bound) != owned {
            return Err(Error::UnknownObject);
        }
        if previous.is_none() && self.police_maps.len() >= 128 {
            return Err(Error::Bound);
        }
        let rivals: Vec<u16> = match self
            .rival_maps
            .get(&key)
            .and_then(|&(id, _)| self.objects.get(id))
        {
            Some(state::Object {
                current: Update::ParticipantLocationMap(map),
                ..
            }) => map
                .groups
                .iter()
                .flatten()
                .flat_map(|g| g.entries.iter().map(|e| e.participant))
                .collect(),
            Some(_) => return Err(Error::TypeMismatch),
            None => Vec::new(),
        };
        let mut entries = Vec::with_capacity(cops.len());
        for &(participant, position) in cops {
            if !self.owns_ai_participant(connection, persona, participant)
                || rivals.contains(&participant)
            {
                return Err(Error::UnknownObject);
            }
            entries.push(Entry {
                participant,
                x: Coordinate::from_world(position[0])?,
                z: Coordinate::from_world(position[2])?,
            });
        }
        entries.sort_by_key(|e| e.participant);
        if entries
            .windows(2)
            .any(|w| w[0].participant == w[1].participant)
        {
            return Err(Error::DuplicateObject);
        }
        let anchor_ms = previous.map_or(now_ms, |s| s.anchor_ms);
        if now_ms < anchor_ms {
            return Err(Error::Shape);
        }
        let tick = (now_ms - anchor_ms) / POLICE_MAP_PERIOD_MS;
        let last = previous.and_then(|s| s.tick);
        let due = last.is_none_or(|last| tick > last);
        let mut clock = PoliceMap {
            id: owned,
            anchor_ms,
            tick: due.then_some(tick).or(last),
        };
        if !due || (entries.is_empty() && owned.is_none()) {
            self.police_maps.insert(key, clock);
            return Ok(Vec::new());
        }
        let groups = if entries.is_empty() {
            Vec::new()
        } else {
            vec![Group {
                value: LOCAL_HUMAN_GROUP,
                entries,
            }]
        };
        let update = Update::ParticipantLocationMap(location_map::Update {
            groups: Some(groups),
        });
        let mut next = self.clone();
        let mut records = Vec::new();
        let target = match owned {
            Some(id) => {
                records.extend(next.objects.change(id, update)?);
                id
            }
            None => {
                let record = next
                    .objects
                    .spawn(Initial::ParticipantLocationMap, update)?;
                let id = record.id;
                clock.id = Some(id);
                records.push(record);
                id
            }
        };
        if bound != target {
            let mut fields = vec![None; profile.kinds().len()];
            fields[site.serializer] = Some(sublevel::Update::FourReferences([
                None,
                Some(target),
                None,
                None,
            ]));
            records.extend(
                next.objects
                    .change(scene, Update::SubLevel { profile, fields })?,
            );
        }
        next.police_maps.insert(key, clock);
        *self = next;
        Ok(records)
    }

    /// [`Self::sync_location_service`] at the official cadence: while the map
    /// exists, is bound and keeps its participants, moved positions wait for
    /// [`HUMAN_MAP_PERIOD_MS`] after the last publication. A new map, a
    /// membership change, a clear and a rebinding publish at once.
    pub fn sync_location_service_paced(
        &mut self,
        connection: u8,
        persona: u64,
        cars: &BTreeMap<u16, u16>,
        origin: [f32; 3],
        site: crate::world_activation::Site,
        now_ms: u64,
    ) -> Result<Vec<Record>, Error> {
        let key = (connection, persona);
        if let (Some(&id), Some(&published)) = (
            self.location_maps.get(&key),
            self.location_published.get(&key),
        ) && now_ms.saturating_sub(published) < HUMAN_MAP_PERIOD_MS
            && self.location_service_reference(site, 3)? == id
            && let Some(state::Object {
                current: Update::ParticipantLocationMap(current),
                ..
            }) = self.objects.get(id)
        {
            let listed: Vec<u16> = current
                .groups
                .iter()
                .flatten()
                .flat_map(|g| g.entries.iter().map(|e| e.participant))
                .collect();
            if listed.iter().eq(cars.keys()) {
                // Same members as published; ownership and cars are still
                // checked by the next due publication.
                return Ok(Vec::new());
            }
        }
        let records = self.sync_location_service(connection, persona, cars, origin, site)?;
        if let Some(&id) = self.location_maps.get(&key)
            && records.iter().any(|record| record.id == id)
        {
            self.location_published.insert(key, now_ms);
        }
        Ok(records)
    }

    /// The location service's reference in `slot` (0 when unset).
    fn location_service_reference(
        &self,
        site: crate::world_activation::Site,
        slot: usize,
    ) -> Result<u16, Error> {
        let scene = self
            .objects
            .scene(site.scene_key)
            .ok_or(Error::UnknownObject)?;
        let Some(state::Object {
            current: Update::SubLevel { profile, fields },
            ..
        }) = self.objects.get(scene)
        else {
            return Err(Error::TypeMismatch);
        };
        if profile.kinds().get(site.serializer) != Some(&sublevel::Kind::RpcFourReferences) {
            return Err(Error::TypeMismatch);
        }
        match fields.get(site.serializer) {
            Some(Some(sublevel::Update::FourReferences(values))) => {
                Ok(values.get(slot).copied().flatten().unwrap_or(0))
            }
            _ => Err(Error::TypeMismatch),
        }
    }

    /// Publish an owner's locations and bind the resulting human map to the
    /// configured location service. The map precedes its reference in the
    /// returned batch. Returning to the garage clears both atomically; a later
    /// exit reuses the map and restores the binding. Other map slots are kept.
    pub fn sync_location_service(
        &mut self,
        connection: u8,
        persona: u64,
        cars: &BTreeMap<u16, u16>,
        origin: [f32; 3],
        site: crate::world_activation::Site,
    ) -> Result<Vec<Record>, Error> {
        let scene = self
            .objects
            .scene(site.scene_key)
            .ok_or(Error::UnknownObject)?;
        let Some(state::Object {
            current: Update::SubLevel { profile, fields },
            ..
        }) = self.objects.get(scene)
        else {
            return Err(Error::TypeMismatch);
        };
        if profile.kinds().get(site.serializer) != Some(&sublevel::Kind::RpcFourReferences) {
            return Err(Error::TypeMismatch);
        }
        let profile = profile.clone();
        let bound = match fields.get(site.serializer) {
            Some(Some(sublevel::Update::FourReferences(values))) => values[3].unwrap_or(0),
            _ => return Err(Error::TypeMismatch),
        };
        let owned = self.location_maps.get(&(connection, persona)).copied();
        if bound != 0 && Some(bound) != owned {
            return Err(Error::UnknownObject);
        }
        let mut next = self.clone();
        let mut records: Vec<_> = next
            .sync_location_map(connection, persona, cars, origin)?
            .into_iter()
            .collect();
        let target = if cars.is_empty() {
            0
        } else {
            *next
                .location_maps
                .get(&(connection, persona))
                .ok_or(Error::UnknownObject)?
        };
        if bound != target {
            let mut fields = vec![None; profile.kinds().len()];
            fields[site.serializer] = Some(sublevel::Update::FourReferences([
                None,
                None,
                None,
                Some(target),
            ]));
            records.extend(
                next.objects
                    .change(scene, Update::SubLevel { profile, fields })?,
            );
        }
        *self = next;
        Ok(records)
    }

    /// Publish this session's roaming rivals for the client map and minimap.
    /// Official hosts list the rival participants in their own location map,
    /// bound to the location service's first slot, while the human map keeps
    /// the last slot (E981). Each entry is a participant this session owns and
    /// its world position: the car's while a client drives it, otherwise the
    /// host's own simulation (E986). The map is created with the first rival
    /// and kept, empty, after the last one retires. Membership changes publish
    /// at once; moved rivals wait for the official period,
    /// [`RIVAL_MAP_PERIOD_MS`].
    pub fn sync_rival_locations(
        &mut self,
        connection: u8,
        persona: u64,
        rivals: &[(u16, [f32; 3])],
        site: crate::world_activation::Site,
        now_ms: u64,
    ) -> Result<Vec<Record>, Error> {
        if rivals.len() > 128 {
            return Err(Error::Bound);
        }
        if connection == 0 || persona == 0 {
            return Err(Error::Shape);
        }
        let scene = self
            .objects
            .scene(site.scene_key)
            .ok_or(Error::UnknownObject)?;
        let Some(state::Object {
            current: Update::SubLevel { profile, fields },
            ..
        }) = self.objects.get(scene)
        else {
            return Err(Error::TypeMismatch);
        };
        if profile.kinds().get(site.serializer) != Some(&sublevel::Kind::RpcFourReferences) {
            return Err(Error::TypeMismatch);
        }
        let profile = profile.clone();
        let bound = match fields.get(site.serializer) {
            Some(Some(sublevel::Update::FourReferences(values))) => values[0].unwrap_or(0),
            _ => return Err(Error::TypeMismatch),
        };
        let key = (connection, persona);
        let owned = self.rival_maps.get(&key).map(|(id, _)| *id);
        if bound != 0 && Some(bound) != owned {
            return Err(Error::UnknownObject);
        }
        let mut entries = Vec::with_capacity(rivals.len());
        for &(participant, position) in rivals {
            if !self.owns_ai_participant(connection, persona, participant) {
                return Err(Error::UnknownObject);
            }
            entries.push(Entry {
                participant,
                x: Coordinate::from_world(position[0])?,
                z: Coordinate::from_world(position[2])?,
            });
        }
        entries.sort_by_key(|e| e.participant);
        if entries
            .windows(2)
            .any(|w| w[0].participant == w[1].participant)
        {
            return Err(Error::DuplicateObject);
        }
        if entries.is_empty() && owned.is_none() {
            return Ok(Vec::new());
        }
        if let Some(&(id, published)) = self.rival_maps.get(&key) {
            let Some(state::Object {
                current: Update::ParticipantLocationMap(current),
                ..
            }) = self.objects.get(id)
            else {
                return Err(Error::TypeMismatch);
            };
            if now_ms < published {
                return Err(Error::Shape);
            }
            let listed: Vec<u16> = current
                .groups
                .iter()
                .flatten()
                .flat_map(|g| g.entries.iter().map(|e| e.participant))
                .collect();
            let members: Vec<u16> = entries.iter().map(|e| e.participant).collect();
            if listed == members && bound == id && now_ms - published < RIVAL_MAP_PERIOD_MS {
                return Ok(Vec::new());
            }
        }
        let groups = if entries.is_empty() {
            Vec::new()
        } else {
            vec![Group { value: 1, entries }]
        };
        let update = Update::ParticipantLocationMap(location_map::Update {
            groups: Some(groups),
        });
        let mut next = self.clone();
        let mut records = Vec::new();
        let target = match owned {
            Some(id) => {
                let changed = next.objects.change(id, update)?;
                if changed.is_some() {
                    next.rival_maps.insert(key, (id, now_ms));
                }
                records.extend(changed);
                id
            }
            None => {
                if next.rival_maps.len() >= 128 {
                    return Err(Error::Bound);
                }
                let record = next
                    .objects
                    .spawn(Initial::ParticipantLocationMap, update)?;
                let id = record.id;
                next.rival_maps.insert(key, (id, now_ms));
                records.push(record);
                id
            }
        };
        if bound != target {
            let mut fields = vec![None; profile.kinds().len()];
            fields[site.serializer] = Some(sublevel::Update::FourReferences([
                Some(target),
                None,
                None,
                None,
            ]));
            records.extend(
                next.objects
                    .change(scene, Update::SubLevel { profile, fields })?,
            );
        }
        *self = next;
        Ok(records)
    }

    /// Publish this owner's active world cars. Empty input clears an existing
    /// map; no map is allocated until there is a world car. The caller selects
    /// world cars, while ownership and participant/car association are checked
    /// here before any mutation. Repeated quantized positions produce no output.
    pub fn sync_location_map(
        &mut self,
        connection: u8,
        persona: u64,
        cars: &BTreeMap<u16, u16>,
        origin: [f32; 3],
    ) -> Result<Option<Record>, Error> {
        if cars.len() > 128 {
            return Err(Error::Bound);
        }
        if connection == 0 || persona == 0 || origin.iter().any(|v| !v.is_finite()) {
            return Err(Error::Shape);
        }
        let mut entries = Vec::with_capacity(cars.len());
        for (&participant, &car) in cars {
            if !self.owns_participant(connection, persona, participant)
                || !self.participant_has_vehicle(participant, car)
            {
                return Err(Error::UnknownObject);
            }
            let position = self
                .vehicle_physics(connection, persona, car)?
                .position
                .to_position(origin, 7)?;
            entries.push(Entry {
                participant,
                x: Coordinate::from_world(position[0])?,
                z: Coordinate::from_world(position[2])?,
            });
        }
        let groups = if entries.is_empty() {
            Vec::new()
        } else {
            vec![Group {
                value: LOCAL_HUMAN_GROUP,
                entries,
            }]
        };
        let key = (connection, persona);
        if groups.is_empty() && !self.location_maps.contains_key(&key) {
            return Ok(None);
        }
        let update = Update::ParticipantLocationMap(location_map::Update {
            groups: Some(groups),
        });
        if let Some(&id) = self.location_maps.get(&key) {
            return self.objects.change(id, update);
        }
        if self.location_maps.len() >= 128 {
            return Err(Error::Bound);
        }
        let record = self
            .objects
            .spawn(Initial::ParticipantLocationMap, update)?;
        self.location_maps.insert(key, record.id);
        Ok(Some(record))
    }
}

#[cfg(test)]
mod tests;
