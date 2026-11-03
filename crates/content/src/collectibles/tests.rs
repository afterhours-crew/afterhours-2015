// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::graph::tests::{Memory, edge, local, ptr};

const STRING_OUT: u32 = -974_853_808i32 as u32;
const INT_OUT: u32 = 225_375_086;

fn realm(name: &str) -> Value {
    Value::Enum {
        value: 0,
        name: Some(name.into()),
    }
}

/// A sub-world `s` with one schematic part `w` instancing the donut prefab
/// `d`, whose persistence instance is the prefab `p`. The key string and the
/// donut count enter the prefab through its interface, as installed.
fn spot_scene(key_realm: &str, notifications: usize, prompts: usize) -> Memory {
    let mut m = Memory::default();
    m.put(
        "s",
        0,
        "SubWorldData",
        &[
            ("Objects", Value::Array(vec![local(1)])),
            (
                "PropertyConnections",
                Value::Array(vec![
                    edge(ptr("w", 2), STRING_OUT, ptr("w", 1), 525_378_295),
                    edge(ptr("w", 3), INT_OUT, ptr("w", 1), DONUT_COUNT),
                ]),
            ),
            ("LinkConnections", Value::Array(vec![])),
        ],
    );
    m.put(
        "s",
        1,
        "WorldPartReferenceObjectData",
        &[("Blueprint", ptr("w", 0))],
    );
    m.put(
        "w",
        0,
        "WorldPartData",
        &[(
            "Objects",
            Value::Array(vec![ptr("w", 1), ptr("w", 2), ptr("w", 3)]),
        )],
    );
    m.put(
        "w",
        1,
        "LogicPrefabReferenceObjectData",
        &[("Blueprint", ptr("d", 0))],
    );
    m.put(
        "w",
        2,
        "StringEntityData",
        &[
            ("Realm", realm(key_realm)),
            ("DefaultString", Value::String("Donut_007".into())),
        ],
    );
    m.put(
        "w",
        3,
        "IntEntityData",
        &[("DefaultValue", Value::Int32(2))],
    );
    let mut objects = vec![local(1), local(3)];
    let mut links = vec![];
    let mut events = vec![];
    if prompts > 0 {
        objects.push(local(20));
    }
    for i in 0..prompts {
        objects.push(local(21 + i));
        events.push(event(local(21 + i), PROMPT_EVENT, local(20), LAUNCH));
    }
    for i in 0..notifications {
        objects.push(local(5 + i));
        links.push(edge(
            local(5 + i),
            NOTIFICATION_SOURCE,
            local(1),
            PERSISTENCE_PREDICATE,
        ));
    }
    m.put(
        "d",
        0,
        "LogicPrefabBlueprint",
        &[
            ("Objects", Value::Array(objects)),
            ("Interface", local(4)),
            (
                "PropertyConnections",
                Value::Array(vec![edge(local(4), 525_378_295, local(1), PERSISTENCE_KEY)]),
            ),
            ("LinkConnections", Value::Array(links)),
            ("EventConnections", Value::Array(events)),
        ],
    );
    m.put("d", 20, LAUNCHER, &[]);
    for i in 0..prompts {
        m.put("d", 21 + i, PROMPT, &[]);
    }
    m.put(
        "d",
        1,
        "LogicPrefabReferenceObjectData",
        &[("Blueprint", ptr("p", 0))],
    );
    m.put("d", 3, VOLUME_FILTER, &[]);
    m.put("d", 4, "InterfaceDescriptorData", &[]);
    for i in 0..notifications {
        m.put("d", 5 + i, NOTIFICATION, &[]);
    }
    m.put(
        "p",
        0,
        "LogicPrefabBlueprint",
        &[("Objects", Value::Array(vec![]))],
    );
    m
}

fn event(source: Value, source_event: u32, target: Value, target_event: u32) -> Value {
    let id = |n: u32| {
        Value::Struct(nfs_frostbite::ebx::Fields(vec![(
            "Id".into(),
            Value::Int32(n as i32),
        )]))
    };
    Value::Struct(nfs_frostbite::ebx::Fields(vec![
        ("Source".into(), source),
        ("SourceEvent".into(), id(source_event)),
        ("Target".into(), target),
        ("TargetEvent".into(), id(target_event)),
    ]))
}

fn filter(nodes: &[Node]) -> Node {
    nodes
        .iter()
        .find(|n| n.object.class == VOLUME_FILTER)
        .unwrap()
        .clone()
}

#[test]
fn a_spot_resolves_its_key_count_and_collected_notification_through_the_interfaces() {
    let mut memory = spot_scene("Realm_Server", 1, 0);
    let mut graph = Graph::new(&mut memory);
    let nodes = graph.read(Site::root("s")).unwrap();
    let volume = filter(&nodes);
    let found = resolve(&mut graph, &nodes, &volume, Family::Donut, "p").unwrap();
    assert_eq!(found.id, "Donut_007");
    assert_eq!(found.required, 2);
    assert_eq!(found.collected.key, ("d".to_owned(), 5));
    assert!(same_instance(&found.collected, &volume.site));
    assert!(found.prompt.is_none());
    // A vista completes through its prompt; without one it is refused.
    assert!(resolve(&mut graph, &nodes, &volume, Family::Vista, "p").is_err());
    let mut memory = spot_scene("Realm_Server", 1, 1);
    let mut graph = Graph::new(&mut memory);
    let nodes = graph.read(Site::root("s")).unwrap();
    let volume = filter(&nodes);
    let vista = resolve(&mut graph, &nodes, &volume, Family::Vista, "p").unwrap();
    assert_eq!(vista.required, 1, "no count is read outside donuts");
    assert_eq!(vista.prompt.unwrap().key, ("d".to_owned(), 21));
    // A donut instance with a prompt is not the installed wiring.
    assert!(resolve(&mut graph, &nodes, &volume, Family::Donut, "p").is_err());
}

#[test]
fn a_client_key_an_ambiguous_notification_or_a_missing_persistence_is_refused() {
    for (mut memory, persistence) in [
        (spot_scene("Realm_Client", 1, 0), "p"),
        (spot_scene("Realm_Server", 2, 0), "p"),
        (spot_scene("Realm_Server", 0, 0), "p"),
        (spot_scene("Realm_Server", 1, 0), "x"),
        (spot_scene("Realm_Server", 1, 2), "p"),
    ] {
        let mut graph = Graph::new(&mut memory);
        let nodes = graph.read(Site::root("s")).unwrap();
        let volume = filter(&nodes);
        assert!(resolve(&mut graph, &nodes, &volume, Family::Donut, persistence).is_err());
    }
}

#[test]
fn the_family_counter_is_the_notification_on_the_grouped_property() {
    let mut m = Memory::default();
    m.put(
        "f",
        0,
        "WorldPartData",
        &[
            (
                "Objects",
                Value::Array(vec![local(1), local(2), local(3), local(4)]),
            ),
            (
                "LinkConnections",
                Value::Array(vec![
                    edge(local(1), GROUP_PROPERTY, local(2), 0),
                    edge(local(3), COUNTER_PROPERTY, local(2), 0),
                    edge(local(4), COUNTER_PROPERTY, local(2), 0),
                ]),
            ),
        ],
    );
    m.put("f", 1, GROUP, &[]);
    m.put("f", 2, PROPERTY, &[]);
    m.put("f", 3, COUNTER, &[]);
    m.put("f", 4, "Unrelated", &[]);
    let mut graph = Graph::new(&mut m);
    let nodes = graph.read(Site::root("f")).unwrap();
    assert_eq!(counter(&mut graph, &nodes).unwrap().unwrap().key.1, 3);
    // Without the group the notification is not a family counter.
    let ungrouped: Vec<_> = nodes
        .iter()
        .filter(|n| n.object.class != GROUP)
        .cloned()
        .collect();
    assert_eq!(counter(&mut graph, &ungrouped).unwrap(), None);
}

/// A donor sub-world: the trigger instance `w1` (holding the volume filter),
/// the award `w2` fired by its collected event and the sender `w3` fired by
/// the award; `wrong` wires the award to another instance.
fn donor_scene(wrong: bool) -> Memory {
    let mut m = Memory::default();
    let source = if wrong { ptr("w", 4) } else { ptr("w", 1) };
    m.put(
        "s",
        0,
        "SubWorldData",
        &[
            ("Objects", Value::Array(vec![local(1)])),
            ("PropertyConnections", Value::Array(vec![])),
            ("LinkConnections", Value::Array(vec![])),
            (
                "EventConnections",
                Value::Array(vec![
                    event(source, COLLECTED_EVENT, ptr("w", 2), AWARD_INPUT),
                    event(ptr("w", 2), AWARD_OUTPUT, ptr("w", 3), SEND),
                ]),
            ),
        ],
    );
    m.put(
        "s",
        1,
        "WorldPartReferenceObjectData",
        &[("Blueprint", ptr("w", 0))],
    );
    m.put(
        "w",
        0,
        "WorldPartData",
        &[(
            "Objects",
            Value::Array(vec![ptr("w", 1), ptr("w", 2), ptr("w", 3), ptr("w", 4)]),
        )],
    );
    for i in [1, 4] {
        m.put(
            "w",
            i,
            "LogicPrefabReferenceObjectData",
            &[("Blueprint", ptr("d", 0))],
        );
    }
    m.put("w", 2, AWARD, &[("AwardedItem", ptr("i", 0))]);
    m.put("w", 3, SENDER, &[("MessageAsset", ptr("m", 0))]);
    m.put(
        "d",
        0,
        "LogicPrefabBlueprint",
        &[("Objects", Value::Array(vec![local(1)]))],
    );
    m.put("d", 1, VOLUME_FILTER, &[]);
    m.put("i", 0, "FendersItemData", &[]);
    m.0.get_mut(&("i".to_owned(), 0)).unwrap().guid = Some([5; 16]);
    m.put(
        "m",
        0,
        "MessageAsset",
        &[
            ("HashId", Value::UInt32(586_581_457)),
            ("Persisted", Value::Bool(true)),
        ],
    );
    m
}

#[test]
fn a_donor_reward_is_the_award_fired_by_its_own_instance_and_its_message() {
    let mut memory = donor_scene(false);
    let mut graph = Graph::new(&mut memory);
    let nodes = graph.read(Site::root("s")).unwrap();
    let volumes: Vec<_> = nodes
        .iter()
        .filter(|n| n.object.class == VOLUME_FILTER)
        .cloned()
        .collect();
    let rewards: Vec<_> = volumes
        .iter()
        .map(|v| reward(&mut graph, &nodes, &v.site))
        .collect();
    // The instance the award listens to gets it; the other gets nothing.
    assert_eq!(
        rewards[0].as_ref().unwrap(),
        &Reward {
            item: [5; 16],
            message: 586_581_457
        }
    );
    assert!(rewards[1].is_err());
    let mut memory = donor_scene(true);
    let mut graph = Graph::new(&mut memory);
    let nodes = graph.read(Site::root("s")).unwrap();
    let first = nodes
        .iter()
        .find(|n| n.object.class == VOLUME_FILTER)
        .unwrap()
        .clone();
    assert!(reward(&mut graph, &nodes, &first.site).is_err());
}

/// The client lower-cases ASCII letters before hashing; the vectors are the
/// key rule applied to two roster ids (the official records carry them).
#[test]
fn keys_are_the_lower_cased_djb2_xor_of_the_id() {
    assert_eq!(key("Donut_002"), 3_037_363_980);
    assert_eq!(key("donut_002"), key("DONUT_002"));
    assert_eq!(key("DriftCorner_006"), 2_856_372_102);
}

fn spot(id: &str, volume: usize, collected: usize) -> Spot {
    Spot {
        family: Family::Donut,
        id: id.into(),
        key: key(id),
        required: 1,
        volume: Endpoint {
            scene_key: 7,
            serializer: volume,
        },
        collected: Endpoint {
            scene_key: 7,
            serializer: collected,
        },
        prompt: None,
        reward: None,
    }
}

#[test]
fn content_validation_refuses_duplicates_and_mismatched_keys() {
    let good = Content {
        spots: vec![spot("Donut_001", 1, 2), spot("Donut_002", 3, 4)],
        counters: vec![Counter {
            family: Family::Donut,
            endpoint: Endpoint {
                scene_key: 9,
                serializer: 1,
            },
        }],
        donut: Some(nfs_world::scoring::donut::Configuration {
            min_linear_velocity: 5.,
            max_linear_velocity: 35.,
            donut_scale_threshold: 0.7,
            time_in_donut_threshold: 0.,
            allow_donuts_in_reverse: false,
        }),
    };
    good.validate().unwrap();
    let at = Endpoint {
        scene_key: 7,
        serializer: 3,
    };
    assert_eq!(good.spot_at_volume(at).unwrap().id, "Donut_002");
    let mut bad_key = good.clone();
    bad_key.spots[0].key ^= 1;
    let mut duplicate = good.clone();
    duplicate.spots[1].volume = duplicate.spots[0].volume;
    let mut twice = good.clone();
    twice.counters.push(twice.counters[0].clone());
    let mut zero = good.clone();
    zero.spots[0].required = 0;
    let mut no_query = good.clone();
    no_query.donut = None;
    for content in [bad_key, duplicate, twice, zero, no_query] {
        assert!(content.validate().is_err());
    }
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`; skipped without it):
/// the census counts of E1129 (30 donut spots, 30 vistas, 24 donor cars and
/// 10 urbex spots, every donut requiring one donut) and one counter per
/// family in its parent scene.
#[test]
fn installed_spots_and_counters_match_the_census() {
    let Some(dir) = std::env::var_os("AFTERHOURS_GAME_DIR") else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR is not set");
        return;
    };
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    let content = index.collectibles().unwrap();
    let count = |family| content.spots.iter().filter(|s| s.family == family).count();
    assert_eq!(
        [
            count(Family::Donut),
            count(Family::Vista),
            count(Family::DonorCar),
            count(Family::Urbex)
        ],
        [30, 30, 24, 10]
    );
    assert!(
        content
            .spots
            .iter()
            .filter(|s| s.family == Family::Donut)
            .all(|s| s.required == 1)
    );
    let families: Vec<_> = content.counters.iter().map(|c| c.family).collect();
    assert_eq!(
        families,
        [
            Family::DonorCar,
            Family::Vista,
            Family::Donut,
            Family::Urbex
        ]
    );
    for spot in &content.spots {
        assert_eq!(
            spot.volume.scene_key, spot.collected.scene_key,
            "{}",
            spot.id
        );
    }
    assert!(content.spots.iter().any(|s| s.id == "Donut_002"));
    let donut = content.donut.unwrap();
    assert_eq!(
        (donut.min_linear_velocity, donut.max_linear_velocity),
        (5., 35.)
    );
    assert!(!donut.allow_donuts_in_reverse);
    // Every donor reward matches the roster entry of the same id (the client
    // menu's AwardedItem) and names a persisted message.
    let roster = index
        .assets
        .objects("gameplay/gamemetadata/collectibles")
        .unwrap()
        .to_vec();
    let catalog = index.message_catalog().unwrap();
    let mut catalogued = 0;
    for spot in content
        .spots
        .iter()
        .filter(|s| s.family == Family::DonorCar)
    {
        let reward = spot.reward.unwrap();
        let entry = roster
            .iter()
            .find(|o| o.fields.get("Id").and_then(Value::as_str) == Some(spot.id.as_str()))
            .unwrap_or_else(|| panic!("{} not in the roster", spot.id));
        let (_, item) = index
            .assets
            .resolve(entry.fields.get("AwardedItem").and_then(Value::as_pointer))
            .unwrap();
        assert_eq!(item.guid, Some(reward.item), "{}", spot.id);
        catalogued += usize::from(catalog.by_hash(reward.message).is_some());
    }
    eprintln!("donor messages in the gameplay message catalog: {catalogued} of 24");
    // Every vista, donor car and urbex spot has its prompt; no donut has one.
    for spot in &content.spots {
        assert_eq!(
            spot.prompt.is_some(),
            spot.family != Family::Donut,
            "{}",
            spot.id
        );
    }
}
