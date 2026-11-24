// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Non-map consumers of an already compiled notification's exact set.
use super::*;

const SET: u32 = 2_664_990_019;

pub(super) fn read<'a, S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    selected: impl Iterator<Item = &'a Site>,
) -> Result<BTreeMap<Site, Vec<Site>>, Error> {
    let mut peers = BTreeMap::new();
    for selected in selected {
        let links = graph.links(selected, SET)?;
        let [source] = links.as_slice() else {
            return Err(bad("selected notification set missing or ambiguous"));
        };
        let mut paired = Vec::new();
        for node in nodes.iter().filter(|node| {
            node.object.class == NOTIFICATION
                && node.site != *selected
                && node.site.bus == selected.bus
                && node.site.parents == selected.parents
        }) {
            let inputs = graph.links(&node.site, SET)?;
            if inputs.contains(source) {
                if inputs.len() != 1 {
                    return Err(bad("paired notification set is ambiguous"));
                }
                paired.push(node.site.clone());
                if paired.len() > 16 {
                    return Err(bad("paired notification bound"));
                }
            }
        }
        peers.insert(selected.clone(), paired);
    }
    Ok(peers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::tests::{Memory, edge, local};

    fn fixture(extra: Vec<Value>) -> (Memory, Vec<Node>) {
        let mut memory = Memory::default();
        let mut links = vec![
            edge(local(1), SET, local(4), 0),
            edge(local(2), SET, local(4), 0),
            edge(local(3), SET, local(5), 0),
        ];
        links.extend(extra);
        memory.put(
            "a",
            0,
            "Blueprint",
            &[("LinkConnections", Value::Array(links))],
        );
        memory.put("a", 4, "ParticipantSetEntityData", &[]);
        memory.put("a", 5, "ParticipantSetEntityData", &[]);
        let mut nodes = Vec::new();
        for index in 1..=3 {
            memory.put("a", index, NOTIFICATION, &[]);
            let mut site = Site::root("a");
            site.key.1 = index;
            nodes.push(Node {
                object: memory.0[&site.key].clone(),
                site,
            });
        }
        (memory, nodes)
    }

    #[test]
    fn paired_consumers_require_the_same_resolved_set_and_instance() {
        let (mut memory, mut nodes) = fixture(vec![]);
        let mut foreign = nodes[1].clone();
        foreign.site.parents.push(Frame {
            bus: ("other".into(), 0),
            reference: ("other".into(), 1),
        });
        nodes.push(foreign);
        let selected = nodes[0].site.clone();
        let result = read(
            &mut Graph::new(&mut memory),
            &nodes,
            [&selected].into_iter(),
        )
        .unwrap();
        assert_eq!(result[&selected], [nodes[1].site.clone()]);
    }

    #[test]
    fn ambiguous_selected_or_paired_inputs_are_rejected() {
        for index in [1, 2] {
            let (mut memory, nodes) = fixture(vec![edge(local(index), SET, local(5), 0)]);
            let selected = nodes[0].site.clone();
            assert!(
                read(
                    &mut Graph::new(&mut memory),
                    &nodes,
                    [&selected].into_iter()
                )
                .is_err()
            );
        }
    }

    #[test]
    fn installed_event_notifications_share_authored_membership_without_visibility_gating() {
        let Some(dir) = crate::installed_fixture::game_dir() else {
            return;
        };
        let mut index =
            AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
        let availability = index.event_availability().unwrap();
        // The map marker and the participant-bearing volume have separate
        // predicates. Exercise the installed filter itself during relocation.
        let volume = |id: &str| {
            let entry = availability.entries.iter().find(|e| e.id == id).unwrap();
            assert!(availability.start_locations.contains_key(&entry.volume));
            &availability.start_volumes[&entry.volume]
        };
        let story = volume("gameplay/gamemodes/driftcontest_029_nar");
        let normal = volume("gameplay/gamemodes/time_trial_027");
        let member = |program: &membership::Program, unlocked, complete, relocating| {
            program.evaluate(|fact| Some(match fact {
                membership::Fact::Boolean(id) => match id.as_str() {
                    "gameplay/progression/missionboolassets/mission_build_01_04" => unlocked,
                    "gameplay/progression/missionboolassets/mission_build_01_04_complete" => complete,
                    _ => false,
                },
                membership::Fact::States(sites) => relocating && sites.contains(&Endpoint { scene_key: 2514048300, serializer: 85 }),
                membership::Fact::Player(_) => true,
                membership::Fact::Copy(_) => false,
                _ => return None,
            })).unwrap()
        };
        assert!(member(story, true, false, true));
        assert!(!member(story, true, true, true));
        assert!(!member(story, false, false, true));
        assert!(member(normal, true, false, false));
        assert!(!member(normal, true, false, true));
        let definitions: BTreeMap<_, _> = availability
            .memberships
            .iter()
            .map(|binding| (binding.notification, &binding.program))
            .collect();
        let scene = "levels/genesis01/district02_sprintraces_sublevel2";
        let rules = index.identity.scenes.clone();
        let startup = index.startup_entries(&rules.level).unwrap();
        let mut graph = Graph::new(&mut index.assets);
        let mut scenes = SceneLookup {
            roots: scene_roots(&mut graph, &rules.level, &startup).unwrap(),
            rules: &rules,
            endpoints: BTreeMap::new(),
            loaded: BTreeSet::new(),
        };
        let nodes = graph.read(scenes.roots[scene].clone()).unwrap();
        let mut pairs = 0;
        for a in nodes
            .iter()
            .filter(|node| node.site.key == ("eventlogic(set)".into(), 70))
        {
            let (scene_key, serializer) = scenes.endpoint(&mut graph, &a.site).unwrap();
            let a_site = Endpoint {
                scene_key,
                serializer,
            };
            let Some(program) = definitions.get(&a_site) else {
                continue;
            };
            let b = nodes
                .iter()
                .find(|node| {
                    node.site.key == ("eventlogic(set)".into(), 72)
                        && node.site.bus == a.site.bus
                        && node.site.parents == a.site.parents
                })
                .unwrap();
            assert_eq!(
                graph.links(&a.site, SET).unwrap(),
                graph.links(&b.site, SET).unwrap()
            );
            let (scene_key, serializer) = scenes.endpoint(&mut graph, &b.site).unwrap();
            let b_site = Endpoint {
                scene_key,
                serializer,
            };
            assert_eq!(definitions.get(&b_site), Some(program));
            assert!(
                availability
                    .visibility
                    .values()
                    .all(|rule| !rule.conditions.contains_key(&b_site))
            );
            pairs += 1;
        }
        assert!(pairs >= 2, "normal and story notification pairs");
        eprintln!("{pairs} installed notification pairs retain independent membership");
    }
}
