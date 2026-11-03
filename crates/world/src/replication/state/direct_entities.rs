// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

impl World {
    /// Create a modeled GameObjectData entity in its live owning scene.
    /// Rejected references, endpoints and encodings consume no object ID.
    pub fn spawn_direct_entity(
        &mut self,
        prefix: direct_entity::Prefix,
        fields: direct_entity::References,
        content: &direct_entity::Content,
    ) -> Result<Record, Error> {
        if self.next > MAX_OBJECTS {
            return Err(Error::Bound);
        }
        let record = Record::from_direct_entity(self.next as u16, prefix.clone(), fields, content)?;
        self.validate_direct_references(&prefix, fields, None)?;
        let owner = |prefix: &direct_entity::Prefix| {
            prefix
                .parent
                .as_ref()
                .and_then(|p| p.reference)
                .filter(|id| *id != 0)
        };
        if self.objects.values().any(|object| {
            matches!(&object.initial, Initial::DirectEntity(existing)
                if existing.blueprint == prefix.blueprint && existing.asset == prefix.asset
                && existing.sub_id == prefix.sub_id && owner(existing) == owner(&prefix))
        }) {
            return Err(Error::DuplicateObject);
        }
        self.objects.insert(
            record.id,
            Object {
                initial: record.initial.clone().ok_or(Error::Shape)?,
                current: record.update.clone(),
            },
        );
        self.next += 1;
        Ok(record)
    }

    pub(super) fn change_direct_entity(&mut self, record: Record) -> Result<Option<Record>, Error> {
        let object = self.objects.get(&record.id).ok_or(Error::UnknownObject)?;
        let (
            Initial::DirectEntity(prefix),
            Update::DirectEntity {
                binding: old_binding,
                fields: old,
            },
            Update::DirectEntity { binding, fields },
        ) = (&object.initial, &object.current, &record.update)
        else {
            return Err(Error::TypeMismatch);
        };
        if binding != old_binding || binding.asset() != prefix.asset {
            return Err(Error::TypeMismatch);
        }
        let merged = direct_entity::References {
            first: fields.first.or(old.first),
            second: fields.second.or(old.second),
        };
        self.validate_direct_references(prefix, merged, None)?;
        if merged == *old {
            return Ok(None);
        }
        let current = Update::DirectEntity {
            binding: binding.clone(),
            fields: merged,
        };
        Record {
            id: record.id,
            initial: Some(object.initial.clone()),
            update: current.clone(),
        }
        .encode()?;
        self.objects
            .get_mut(&record.id)
            .ok_or(Error::UnknownObject)?
            .current = current;
        Ok(Some(record))
    }

    pub(super) fn validate_direct_entity_object(
        &self,
        object: &Object,
        removed: Option<u16>,
    ) -> Result<(), Error> {
        let (Initial::DirectEntity(prefix), Update::DirectEntity { binding, fields }) =
            (&object.initial, &object.current)
        else {
            return Err(Error::TypeMismatch);
        };
        if binding.asset() != prefix.asset {
            return Err(Error::TypeMismatch);
        }
        self.validate_direct_references(prefix, *fields, removed)
    }

    fn validate_direct_references(
        &self,
        prefix: &direct_entity::Prefix,
        fields: direct_entity::References,
        removed: Option<u16>,
    ) -> Result<(), Error> {
        let Some(Object {
            initial: Initial::SubLevel { prefix: scene, .. },
            ..
        }) = self.objects.get(&prefix.blueprint)
        else {
            return Err(Error::UnknownObject);
        };
        if removed == Some(prefix.blueprint) {
            return Err(Error::UnknownObject);
        }
        if scene.level_id != prefix.asset.bundle {
            return Err(Error::TypeMismatch);
        }
        let parent = prefix.parent.as_ref().and_then(|p| p.reference);
        for id in [parent, fields.first, fields.second].into_iter().flatten() {
            if id != 0 && (removed == Some(id) || !self.objects.contains_key(&id)) {
                return Err(Error::UnknownObject);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
