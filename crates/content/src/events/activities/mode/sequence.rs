// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Sequences of a simple launched mode. Resolve the sequence ID through its
//! bound state-sequence table and every channel through the exact spawner.
use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn extract(
    graph: &mut Graph<Assets>,
    scenes: &mut SceneLookup<'_>,
    rules: &Rules,
    sequence_rules: &crate::sequences::Rules,
    fields: &[(Site, String, Kind)],
    bound: &BTreeMap<Site, (Site, Binding)>,
    manager_nodes: &[Node],
) -> Result<Vec<Sequence>, Error> {
    let spawners: Vec<_> = fields
        .iter()
        .enumerate()
        .filter(|(_, (_, class, _))| class == "ParticipantSequenceSpawnerGameModeStateEntityData")
        .collect();
    if spawners.is_empty() {
        return Ok(vec![]);
    }
    let tables: Vec<_> = fields
        .iter()
        .filter(|(_, class, _)| class == "StateSequenceChannelReferenceEntityData")
        .filter_map(|(site, _, _)| bound.get(site).map(|(target, _)| target))
        .collect();
    let [table] = tables.as_slice() else {
        return Err(bad("launched sequence table"));
    };
    let object = graph.object(table)?;
    let rows = object
        .fields
        .get("Sequences")
        .and_then(Value::as_array)
        .filter(|rows| rows.len() <= 64)
        .ok_or_else(|| bad("launched sequence table rows"))?;
    let mut names = BTreeMap::new();
    for row in rows {
        let row = row
            .as_fields()
            .ok_or_else(|| bad("launched sequence table entry"))?;
        let mut target = |name: &str| {
            let pointer = row
                .get(name)
                .and_then(Value::as_pointer)
                .ok_or_else(|| bad("launched sequence table pointer"))?;
            graph
                .source
                .target(&table.key.0, pointer)?
                .ok_or_else(|| bad("launched sequence null pointer"))
        };
        let (id, blueprint) = (target("Id")?, target("Sequence")?);
        if names.insert(id, blueprint.0).is_some() {
            return Err(bad("launched sequence repeated ID"));
        }
    }
    let managers: Vec<_> = manager_nodes
        .iter()
        .filter(|node| node.object.class == "StateSequenceManagerEntityData")
        .collect();
    let [manager] = managers.as_slice() else {
        return Err(bad("launched sequence manager"));
    };
    let manager_endpoint = scenes.endpoint(graph, &manager.site)?;
    let sub_id = embedded_bus(manager_nodes, &manager.site)?;
    let indices: BTreeMap<_, _> = fields
        .iter()
        .enumerate()
        .map(|(index, (site, _, _))| (site, index))
        .collect();
    let mut sequences = vec![];
    for (spawner_index, (spawner, _, _)) in spawners {
        let id = graph.target_field(spawner, "SequenceId")?;
        let name = names
            .get(&id)
            .ok_or_else(|| bad("launched state sequence ID not registered"))?;
        let nodes = graph.read(Site::root(name))?;
        let (bus_count, sequence_fields) =
            crate::sequences::authored::shape(&nodes, sequence_rules)?;
        let references: Vec<_> = sequence_fields
            .iter()
            .filter(|(_, _, kind)| *kind == Kind::RpcReference)
            .map(|(site, class, _)| (site.clone(), class.clone()))
            .collect();
        let targets = bind(graph, &references, &sequence_fields[0].0, spawner, rules)?;
        let mut bindings = BTreeMap::new();
        for ((reference, _), target) in references.iter().zip(targets) {
            let binding = match indices.get(&target) {
                Some(&serializer) => Binding::GameMode { serializer },
                None => {
                    let (content_key, serializer) = scenes.endpoint(graph, &target)?;
                    Binding::Scene {
                        content_key,
                        serializer,
                    }
                }
            };
            bindings.insert(reference.clone(), binding);
        }
        let layout = Layout {
            blueprint: name.clone(),
            asset: Asset {
                bundle: 0,
                type_id: 0,
                local_index: 0,
            },
            catalog: vec![],
            bus_count,
            sub_id,
            occurrence: 0,
            fields: sequence_fields
                .iter()
                .map(|(site, class, kind)| {
                    Ok(Field {
                        kind: *kind,
                        class: class.clone(),
                        asset: site.key.0.clone(),
                        object: site.key.1,
                        binding: bindings.get(site).copied(),
                        mirrors: mirrored(graph, site)?,
                    })
                })
                .collect::<Result<_, Error>>()?,
        };
        layout.profile()?;
        sequences.push(Sequence {
            layout,
            manager: manager_endpoint,
            spawner: Some(spawner_index),
            goto: None,
            wander: None,
            scripted: None,
        });
    }
    Ok(sequences)
}
