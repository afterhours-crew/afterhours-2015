// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The per-player Rich Presence participant logic,
//! `gameplay/richpresencegamemodeplb`, which the gameplay scene's
//! `layer35_richpresence_schematic` spawns for every player. Its root binds
//! one scene channel; each of its SyncedBools is the output of one server
//! `ParticipantContextReporter`, true while the participant is held by a game
//! mode with any of the reporter's categories. The client forwards each
//! bool's change to its `RichPresenceProxy`, whose state becomes the Rich
//! Presence description (race and drift groups). This reads the installed
//! bool order and each reporter's category hashes; values belong to the caller.
use crate::{
    Error,
    assets::AssetIndex,
    graph::{Graph, Site, Source, bad, bits32},
    participant_logic::{Rules, shape},
    scoring::events::Identity,
};
use nfs_frostbite::ebx::Value;
use nfs_world::replication::entity::Kind;
use std::collections::BTreeSet;

pub const SCENE: &str = "levels/genesis01/gameplay";
pub const BLUEPRINT: &str = "gameplay/richpresencegamemodeplb";
const REPORTER: &str = "ParticipantContextReporterEntityData";
const SYNCED: &str = "SyncedBoolEntityData";
/// Bound on the logic's bool serializers (the supported build has 15).
const MAX_FIELDS: usize = 64;
/// Bound on one reporter's category list.
const MAX_CATEGORIES: usize = 16;

/// One SyncedBool serializer of the logic and the reporter that drives it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reporter {
    /// Serializer index in the logic's layout.
    pub serializer: usize,
    /// The SyncedBool object.
    pub synced: Identity,
    /// The server ParticipantContextReporter feeding it.
    pub reporter: Identity,
    /// Its `GameModeCategory` hashes (authored order is not significant).
    pub categories: BTreeSet<u32>,
}

impl AssetIndex {
    /// Every bool serializer of the Rich Presence logic with its reporter's
    /// categories, in serializer order. Each bool must be fed by exactly one
    /// server reporter of this participant (its own provider), bound to one
    /// of the logic's channel references and always active (an authored
    /// `Active: true` without an input); anything else is refused.
    pub fn rich_presence_reporters(&mut self) -> Result<Vec<Reporter>, Error> {
        let rules = Rules::from_json(&self.identity.participant_logic.to_json())?;
        let port = |name: &str| rules.boolean_ports[name];
        let mut graph = Graph::new(&mut self.assets);
        let nodes = graph.read(Site::root(BLUEPRINT))?;
        let (_, fields) = shape(&nodes, &rules)?;
        let mut result = Vec::new();
        for (serializer, (site, kind)) in fields.iter().enumerate() {
            if *kind != Kind::BoolProperty {
                continue;
            }
            if result.len() >= MAX_FIELDS {
                return Err(bad("rich presence bool bound"));
            }
            if graph.object(site)?.class != SYNCED {
                return Err(bad("rich presence bool class"));
            }
            if graph.input_ports(site)? != [port("synced_input")] {
                return Err(bad("rich presence bool inputs"));
            }
            let sources = graph.property_sources(site, port("synced_input"))?;
            let [source] = sources.as_slice() else {
                return Err(bad("rich presence bool source count"));
            };
            let object = graph.object(&source.site)?;
            if object.class != REPORTER || source.port != port("context_output") {
                return Err(bad("rich presence bool source"));
            }
            if object.fields.get("Active").and_then(Value::as_bool) != Some(true)
                || !graph
                    .property_sources(&source.site, port("active"))?
                    .is_empty()
            {
                return Err(bad("rich presence reporter is not always active"));
            }
            // This participant's own provider, rooted at the logic.
            let providers = graph.links(&source.site, port("participant"))?;
            let [provider] = providers.as_slice() else {
                return Err(bad("rich presence reporter provider count"));
            };
            let roots = graph.links(&provider.site, port("provider_root"))?;
            if provider.port != 0
                || graph.object(&provider.site)?.class
                    != "ParticipantLogicParticipantProviderEntityData"
                || roots.len() != 1
                || roots[0].port != 0
                || roots[0].site != fields[0].0
            {
                return Err(bad("rich presence reporter provider"));
            }
            let channels = graph.links(&source.site, port("context_link"))?;
            let [channel] = channels.as_slice() else {
                return Err(bad("rich presence reporter channel count"));
            };
            if !fields
                .iter()
                .any(|(s, k)| *s == channel.site && *k == Kind::RpcReference)
            {
                return Err(bad("rich presence reporter channel outside the logic"));
            }
            match object.fields.get("Realm") {
                Some(Value::Enum { name: Some(n), .. }) if n == "Realm_Server" => {}
                Some(Value::String(n)) if n == "Realm_Server" => {}
                _ => return Err(bad("rich presence reporter realm")),
            }
            let rows = object
                .fields
                .get("Categories")
                .and_then(Value::as_array)
                .filter(|r| !r.is_empty() && r.len() <= MAX_CATEGORIES)
                .ok_or_else(|| bad("rich presence reporter categories"))?;
            let mut categories = BTreeSet::new();
            for row in rows {
                let key = graph
                    .source
                    .target(
                        &source.site.key.0,
                        row.as_pointer()
                            .ok_or_else(|| bad("rich presence category pointer"))?,
                    )?
                    .ok_or_else(|| bad("rich presence null category"))?;
                let category = graph.source.object(&key)?;
                if category.class != "GameModeCategory" {
                    return Err(bad("rich presence category class"));
                }
                let hash = bits32(
                    category
                        .fields
                        .get("CategoryHash")
                        .ok_or_else(|| bad("rich presence category hash"))?,
                )?;
                if !categories.insert(hash) {
                    return Err(bad("rich presence duplicate category"));
                }
            }
            result.push(Reporter {
                serializer,
                synced: Identity::from(site),
                reporter: Identity::from(&source.site),
                categories,
            });
        }
        if result.is_empty() {
            return Err(bad("rich presence without bools"));
        }
        Ok(result)
    }
}
