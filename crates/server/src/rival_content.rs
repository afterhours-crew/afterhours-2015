// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Installed roaming-racer definitions, ephemeral vehicle presets and the
//! road graph the host drives them on.
use crate::{Failure, vehicle_content};
use nfs_world::{items::Collection, road_graph::Graph};
use std::{path::Path, sync::Arc};

pub mod population;

#[derive(Clone, Debug)]
pub struct Content {
    data: nfs_content::rivals::Content,
    vehicles: vehicle_content::Content,
    presets: Vec<Arc<Collection>>,
    police: Option<(nfs_content::rivals::Persona, Arc<Collection>)>,
    /// Required by the population: rivals are simulated on it (E987).
    graph: Option<Arc<Graph>>,
}

impl Content {
    pub fn load(
        path: &Path,
        vehicles: vehicle_content::Content,
        items: &nfs_services::item_content::ItemContent,
    ) -> Result<Self, Failure> {
        let data = nfs_content::rivals::Content::load(path).map_err(|_| Failure::ProfileConfig)?;
        Self::new(data, vehicles, items)
    }

    pub fn new(
        data: nfs_content::rivals::Content,
        vehicles: vehicle_content::Content,
        items: &nfs_services::item_content::ItemContent,
    ) -> Result<Self, Failure> {
        // Public callers can construct Content directly; apply the same closure
        // and bounds checks as the on-disk loader before retaining anything.
        let data = nfs_content::rivals::Content::from_json(&data.to_json())
            .map_err(|_| Failure::ProfileConfig)?;
        let catalog = items.inventory().ok_or(Failure::ProfileConfig)?;
        let slots = items.purchase_offers().ok_or(Failure::ProfileConfig)?;
        let presets = data
            .personas
            .iter()
            .map(|persona| {
                vehicles
                    .definition(&persona.preset.vehicle)
                    .ok_or(Failure::ProfileConfig)?;
                vehicles
                    .rival_preset(&persona.preset, catalog, slots)
                    .map(Arc::new)
                    .map_err(|_| Failure::ProfileConfig)
            })
            .collect::<Result<_, _>>()?;
        let police = vehicles.police_vehicle_guid().and_then(|vehicle| {
            let preset = nfs_content::rivals::preset::Preset {
                vehicle,
                color: None,
                style: None,
                additional: Vec::new(),
            };
            let items = vehicles.rival_preset(&preset, catalog, slots).ok()?;
            let persona = nfs_content::rivals::Persona {
                name: "SlowCopCrownVic".into(),
                provider_index: 0,
                personality_index: u16::MAX,
                preset,
                driving: nfs_world::replication::vehicle::customization::SpawnOverrides::default(),
            };
            Some((persona, Arc::new(items)))
        });
        Ok(Self {
            data,
            vehicles,
            presets,
            police,
            graph: None,
        })
    }

    /// Attach the installed road graph the host moves inactive rivals on.
    pub fn with_graph(mut self, graph: Arc<Graph>) -> Self {
        self.graph = Some(graph);
        self
    }

    /// Replace the fallback police preset with an authored `PersonaEntityData`
    /// extracted from `Levels/Genesis01/Cops` (with full livery, lightbar and
    /// bodykit parts).
    pub fn with_police_persona(
        mut self,
        persona: nfs_content::rivals::Persona,
        items: &nfs_services::item_content::ItemContent,
    ) -> Self {
        if let (Some(catalog), Some(slots)) = (items.inventory(), items.purchase_offers())
            && let Ok(collection) = self.vehicles.rival_preset(&persona.preset, catalog, slots)
        {
            self.police = Some((persona, Arc::new(collection)));
        }
        self
    }

    pub fn racers(&self) -> usize {
        self.data.racers.len()
    }

    pub(crate) fn police_preset(
        &self,
    ) -> Option<(&nfs_content::rivals::Persona, &Arc<Collection>)> {
        self.police.as_ref().map(|(p, c)| (p, c))
    }

    pub(crate) fn vehicles(&self) -> &vehicle_content::Content {
        &self.vehicles
    }

    pub(crate) fn managers(&self) -> nfs_world::replication::players::ai::Managers {
        self.data.managers
    }
}
