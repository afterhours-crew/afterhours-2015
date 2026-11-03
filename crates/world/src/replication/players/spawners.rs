// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

impl Players {
    /// Publish the installed disabled direct spawners under their live scene.
    /// Their identities come from that scene's registered bundle, not from a
    /// player's vehicle or a captured ghost. The entire batch is atomic.
    pub fn spawn_scene_spawners(
        &mut self,
        scene: u32,
        count: u16,
        indices: &[u16],
    ) -> Result<Vec<Record>, Error> {
        if indices.is_empty() || indices.len() > 64 {
            return Err(Error::Bound);
        }
        let owner = self.objects.scene(scene).ok_or(Error::UnknownObject)?;
        let Some(state::Object {
            initial: Initial::SubLevel { prefix, .. },
            ..
        }) = self.objects.get(owner)
        else {
            return Err(Error::TypeMismatch);
        };
        let bundle = prefix.level_id;
        let entries: Vec<_> = indices
            .iter()
            .map(|&i| (i, direct_entity::Composition::RaceSpawner))
            .collect();
        let content = direct_entity::Content::new(vec![direct_entity::Catalog::new(
            bundle, count, &entries,
        )?])?;
        let mut next = self.objects.clone();
        let mut records = Vec::with_capacity(indices.len());
        for &index in indices {
            records.push(next.spawn_direct_entity(
                direct_entity::Prefix {
                    parent: None,
                    blueprint: owner,
                    sub_id: 1,
                    asset: direct_entity::Asset { bundle, index },
                },
                direct_entity::References {
                    first: Some(0),
                    second: Some(0),
                },
                &content,
            )?);
        }
        self.objects = next;
        Ok(records)
    }
}
