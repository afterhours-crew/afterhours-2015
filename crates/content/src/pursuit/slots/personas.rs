// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Vehicle and driver attached to each police spawn slot. The manager stores
//! the vehicle returned by its parked or patrol slot (0x14460b74f/0x14460b9f2)
//! and uses it directly during dispatch (0x144618310/0x144618388). A null
//! vehicle leaves the slot empty (0x1446183a8). District slots reach their
//! providers through subworld interfaces. Event patrols can reach the same
//! police PersonaSet through a linked schematic channel.

use super::CopVehicle;
use crate::{
    Error,
    assets::AssetIndex,
    graph::{Endpoint, Graph, Key, Site, Source, bad, scenes::scene_roots},
    rivals::{
        Links,
        extract::{persona, tags},
    },
};

// A level's relay reaches its matching channel through this authored link.
const CHANNEL: u32 = 0x2780_2951;

fn only(links: &[Endpoint]) -> Result<&Endpoint, Error> {
    let [link] = links else {
        return Err(bad("ambiguous or missing cop vehicle provider link"));
    };
    Ok(link)
}

fn select<S: Source>(g: &mut Graph<S>, slot: &Site, ports: Links) -> Result<CopVehicle, Error> {
    // Both CopSpawnPoint and CopSpawnPatrol ask the provider on this link
    // (0x144606960, 0x1446067b0) and take its first returned vehicle.
    let providers = g.links(slot, ports.provider)?;
    if providers.is_empty() {
        return Ok(CopVehicle::Unavailable);
    }
    let provider = &only(&providers)?.site;
    let object = g.object(provider)?;
    if object.class != "SpecificVehicleProviderEntityData" {
        return Err(bad("cop vehicle provider class"));
    }
    let required = tags(g, &provider.key, &object)?;
    let link = only(&g.links(provider, ports.provider)?)?.clone();
    let set = if g.object(&link.site)?.class == "LinkedSchematicChannelRelayEntityData" {
        let channel = only(&g.links(&link.site, CHANNEL)?)?.site.clone();
        if g.object(&channel)?.class != "LinkedSchematicChannelEntityData"
            || g.target_field(&link.site, "ChannelAsset")?
                != g.target_field(&channel, "ChannelAsset")?
        {
            return Err(bad("cop vehicle provider channel"));
        }
        only(&g.links(&channel, link.port)?)?.clone()
    } else {
        link
    };
    if set.port != 0 || g.object(&set.site)?.class != "PersonaSetEntityData" {
        return Err(bad("cop vehicle persona set"));
    }
    let mut matched = None;
    for (ordinal, member) in g.links(&set.site, ports.personas)?.into_iter().enumerate() {
        let object = g.object(&member.site)?;
        if member.port != 0 || object.class != "PersonaEntityData" {
            return Err(bad("cop vehicle persona"));
        }
        if required.is_subset(&tags(g, &member.site.key, &object)?) {
            // The first native result depends on the provider's runtime set order.
            // A unique match is sufficient without assuming that order.
            if matched.is_some() {
                return Err(bad(&format!(
                    "multiple police vehicles match the provider for {}:{}",
                    slot.key.0, slot.key.1
                )));
            }
            matched = Some((member.site, ordinal));
        }
    }
    let Some((member, ordinal)) = matched else {
        return Ok(CopVehicle::Unavailable);
    };
    let mut selected = persona(g, &member.key, ordinal)?;
    let personalities = g.links(&member, ports.personality)?;
    if !personalities.is_empty() {
        let target = &only(&personalities)?.site;
        let libraries: Vec<_> = g
            .link_sources_at(target, 0)?
            .into_iter()
            .filter(|consumer| consumer.port == ports.personalities)
            .collect();
        let library = &only(&libraries)?.site;
        if g.object(library)?.class != "PersonalityLibraryEntityData" {
            return Err(bad("cop personality library"));
        }
        selected.personality_index = g
            .links(library, ports.personalities)?
            .iter()
            .position(|p| p.site.key == target.key)
            .and_then(|i| u16::try_from(i).ok())
            .ok_or_else(|| bad("cop personality index"))?;
    }
    Ok(CopVehicle::Assigned(Box::new(selected)))
}

impl AssetIndex {
    pub(in crate::pursuit) fn cop_slot_persona(
        &mut self,
        scene: &str,
        key: &Key,
    ) -> Result<CopVehicle, Error> {
        let level = self.identity.scenes.level.clone();
        let startup = self.startup_entries(&level)?;
        let ports = self.identity.rival_links;
        let mut graph = Graph::new(&mut self.assets);
        let roots = scene_roots(&mut graph, &level, &startup)?;
        let root = roots
            .get(scene)
            .ok_or_else(|| bad("cop vehicle provider scene"))?;
        select(
            &mut graph,
            &Site {
                key: key.clone(),
                ..root.clone()
            },
            ports,
        )
    }
}
