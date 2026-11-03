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
    // A prompt without the offer wiring is refused too.
    let mut memory = spot_scene("Realm_Server", 1, 1);
    let mut graph = Graph::new(&mut memory);
    let nodes = graph.read(Site::root("s")).unwrap();
    let volume = filter(&nodes);
    assert!(resolve(&mut graph, &nodes, &volume, Family::Vista, "p").is_err());
    let vista = resolve_prompt(&mut prompt_scene(Wiring::Set), Family::Vista).unwrap();
    assert_eq!(vista.required, 1, "no count is read outside donuts");
    assert_eq!(vista.prompt.unwrap().key, ("d".to_owned(), 21));
    // A donut instance with a prompt is not the installed wiring.
    assert!(resolve_prompt(&mut prompt_scene(Wiring::Set), Family::Donut).is_err());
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
        offer: None,
        logics: SpotLogics::default(),
        launcher: None,
        mode: None,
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
        cinematic_seconds: None,
        message_seconds: None,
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
    // Every prompt spot offers its prompt from its own scene through the
    // speed check; only donor cars stop offering once collected (E1285: a
    // collected vista or urbex spot offers again, a donor car does not).
    let mut speeds = BTreeSet::new();
    for spot in content.spots.iter().filter(|s| s.prompt.is_some()) {
        let offer = spot
            .offer
            .unwrap_or_else(|| panic!("{} has no offer", spot.id));
        assert_eq!(
            offer.notification.scene_key, spot.volume.scene_key,
            "{}",
            spot.id
        );
        assert_eq!(
            offer.until_collected,
            spot.family == Family::DonorCar,
            "{}",
            spot.id
        );
        speeds.insert(offer.speed.to_bits());
    }
    let speeds: Vec<f32> = speeds.into_iter().map(f32::from_bits).collect();
    eprintln!("offer speeds (m/s): {speeds:?}");
    assert_eq!(speeds, [15.]);
    assert_eq!(content.cinematic_seconds, Some(2.));
    // E1285 creations: every spot spawns its message logic in its own scene
    // (the official sub-IDs of message, speed check and HUD logic: Donut_009
    // 17; DonorCar_007 15, 13, 16; DonorCar_001 10, 8, 11; Vista_021 4, 2, 3);
    // prompt spots also the speed check and the HUD logic.
    assert_eq!(content.message_seconds, Some(0.5));
    let sub = |id: &str| {
        content
            .spots
            .iter()
            .find(|s| s.id == id)
            .and_then(|s| s.logics.message.as_ref())
            .map(|l| l.sub_id)
    };
    let ids = |id: &str| {
        let logics = &content.spots.iter().find(|s| s.id == id).unwrap().logics;
        [&logics.message, &logics.speed_check, &logics.hud].map(|l| l.as_ref().map(|l| l.sub_id))
    };
    assert_eq!(sub("Donut_009"), Some(17));
    assert_eq!(ids("DonorCar_007"), [Some(15), Some(13), Some(16)]);
    assert_eq!(ids("DonorCar_001"), [Some(10), Some(8), Some(11)]);
    assert_eq!(ids("Vista_021"), [Some(4), Some(2), Some(3)]);
    for spot in &content.spots {
        let logics = &spot.logics;
        let message = logics
            .message
            .as_ref()
            .unwrap_or_else(|| panic!("{}", spot.id));
        assert_eq!(
            message.layout.scene_content_key, spot.volume.scene_key,
            "{}",
            spot.id
        );
        assert_eq!(
            logics.speed_check.is_some() && logics.hud.is_some(),
            spot.prompt.is_some(),
            "{}",
            spot.id
        );
    }
}

/// The prefab interface field carrying the speed-check speed (installed
/// prefabs: `Float32 15`).
const SPEED_FIELD: u32 = -141_474_860i32 as u32;

/// How a constructed prompt prefab differs from the installed wiring.
#[derive(Clone, Copy, PartialEq)]
enum Wiring {
    /// The set itself (vista and urbex prefabs).
    Set,
    /// `DIF` of the set and the collected predicate's adapter (donor prefab).
    Difference,
    /// A `UNION` instead of the `DIF`.
    Union,
    /// The speed-check spawner is controlled by another filter.
    OtherFilter,
    /// The spawner's channel is not the speed-check channel.
    OtherChannel,
    /// Two notifications in the instance.
    TwoNotifications,
    /// The instance sets the speed (12.5) in its parent.
    InstanceSpeed,
}

/// `spot_scene` with one prompt and the offer wiring of the installed
/// prompt prefabs: notification `d.30` reports set `d.31` (or predicate
/// `d.32` over it and adapter `d.33`), spawner `d.34` of the speed-check
/// logic `v` controlled by the volume filter `d.3` fills `d.31` through
/// channel `d.35` (asset `c`), whose speed comes from interface field
/// `SPEED_FIELD` (default 15).
fn prompt_scene(wiring: Wiring) -> Memory {
    let mut m = spot_scene("Realm_Server", 1, 1);
    let mut objects = vec![
        local(1),
        local(3),
        local(5),
        local(20),
        local(21),
        local(30),
        local(31),
        local(33),
        local(34),
        local(35),
        local(36),
    ];
    let mut links = vec![
        edge(
            local(5),
            NOTIFICATION_SOURCE,
            local(1),
            PERSISTENCE_PREDICATE,
        ),
        edge(
            local(33),
            NOTIFICATION_SOURCE,
            local(1),
            PERSISTENCE_PREDICATE,
        ),
        edge(
            local(34),
            SPAWNER_SET,
            local(if wiring == Wiring::OtherFilter { 36 } else { 3 }),
            0,
        ),
        edge(local(34), SPAWNER_CHANNEL, local(35), 0),
        edge(local(35), CHANNEL_SET, local(31), 0),
    ];
    match wiring {
        Wiring::Difference | Wiring::Union => {
            objects.push(local(32));
            links.push(edge(local(30), NOTIFICATION_SET, local(32), 0));
            links.push(edge(local(32), OPERAND_A, local(31), 0));
            links.push(edge(local(32), OPERAND_B, local(33), 0));
        }
        _ => links.push(edge(local(30), NOTIFICATION_SET, local(31), 0)),
    }
    if wiring == Wiring::TwoNotifications {
        objects.push(local(37));
        links.push(edge(local(37), NOTIFICATION_SET, local(31), 0));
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
                Value::Array(vec![
                    edge(local(4), 525_378_295, local(1), PERSISTENCE_KEY),
                    edge(local(4), SPEED_FIELD, local(35), SPEED_INPUT),
                ]),
            ),
            ("LinkConnections", Value::Array(links)),
            (
                "EventConnections",
                Value::Array(vec![event(local(21), PROMPT_EVENT, local(20), LAUNCH)]),
            ),
        ],
    );
    let field = |id: u32, value: &str| {
        Value::Struct(nfs_frostbite::ebx::Fields(vec![
            ("Value".into(), Value::String(value.into())),
            ("Id".into(), Value::Int32(id as i32)),
        ]))
    };
    m.put(
        "d",
        4,
        "InterfaceDescriptorData",
        &[(
            "Fields",
            Value::Array(vec![
                field(525_378_295, ""),
                field(SPEED_FIELD, "Float32 15"),
            ]),
        )],
    );
    m.put("d", 30, SET_NOTIFICATION, &[]);
    m.put("d", 37, SET_NOTIFICATION, &[]);
    m.put("d", 31, SET, &[]);
    let operation = if wiring == Wiring::Union {
        "UNION"
    } else {
        "DIF"
    };
    m.put(
        "d",
        32,
        SET_PREDICATE,
        &[(
            "Operation",
            Value::Enum {
                value: 0,
                name: Some(operation.into()),
            },
        )],
    );
    m.put("d", 33, BOOL_ADAPTER, &[]);
    m.put(
        "d",
        34,
        SET_SPAWNER,
        &[("ParticipantLogicBlueprint", ptr("v", 0))],
    );
    let channel = if wiring == Wiring::OtherChannel {
        "x"
    } else {
        "c"
    };
    m.put("d", 35, CHANNEL, &[("ChannelAsset", ptr(channel, 0))]);
    m.put("d", 36, VOLUME_FILTER, &[]);
    m.put("v", 0, "ParticipantLogicBlueprint", &[]);
    m.put("c", 0, "LinkedSchematicChannelAsset", &[]);
    m.put("x", 0, "LinkedSchematicChannelAsset", &[]);
    if wiring == Wiring::InstanceSpeed {
        let world = m.0.get_mut(&("s".to_owned(), 0)).unwrap();
        let (_, edges) = world
            .fields
            .0
            .iter_mut()
            .find(|(k, _)| k == "PropertyConnections")
            .unwrap();
        let Value::Array(edges) = edges else {
            unreachable!()
        };
        edges.push(edge(ptr("w", 4), 0, ptr("w", 1), SPEED_FIELD));
        let part = m.0.get_mut(&("w".to_owned(), 0)).unwrap();
        part.fields.0[0].1 = Value::Array(vec![ptr("w", 1), ptr("w", 2), ptr("w", 3), ptr("w", 4)]);
        m.put(
            "w",
            4,
            "FloatEntityData",
            &[("DefaultValue", Value::Float32(12.5))],
        );
    }
    m
}

fn resolve_prompt(memory: &mut Memory, family: Family) -> Result<Found, Error> {
    let mut graph = Graph::new(memory);
    let nodes = graph.read(Site::root("s")).unwrap();
    let volume = nodes
        .iter()
        .find(|n| n.object.class == VOLUME_FILTER && n.site.key.1 == 3)
        .unwrap()
        .clone();
    resolve_with(&mut graph, &nodes, &volume, family, "p", ("v", "c"))
}

#[test]
fn a_prompt_spot_offers_the_speed_checked_set_and_a_donor_excludes_collectors() {
    let vista = resolve_prompt(&mut prompt_scene(Wiring::Set), Family::Vista).unwrap();
    let offer = vista.offer.unwrap();
    assert_eq!(offer.notification.key, ("d".to_owned(), 30));
    assert_eq!(offer.speed, 15.);
    assert!(!offer.until_collected, "a vista offers its prompt again");
    let donor = resolve_prompt(&mut prompt_scene(Wiring::Difference), Family::Vista).unwrap();
    assert!(donor.offer.unwrap().until_collected);
    let instance = resolve_prompt(&mut prompt_scene(Wiring::InstanceSpeed), Family::Vista).unwrap();
    assert_eq!(
        instance.offer.unwrap().speed,
        12.5,
        "the instance value wins"
    );
}

#[test]
fn an_offer_with_other_wiring_is_refused() {
    for wiring in [
        Wiring::Union,
        Wiring::OtherFilter,
        Wiring::OtherChannel,
        Wiring::TwoNotifications,
    ] {
        assert!(resolve_prompt(&mut prompt_scene(wiring), Family::Vista).is_err());
    }
}

/// `vehiclespeedchecklogic` as installed (`v`), or with its GREATER and
/// LESS_EQUAL outputs swapped.
fn speed_logic(swapped: bool) -> Memory {
    let (greater, less) = (193_445_336, 2_088_725_063);
    let (set_true, set_false) = (-1_541_066_415i32 as u32, 668_205_626);
    let (on_true, on_false) = (-1_433_512_622i32 as u32, -81_881_639i32 as u32);
    let (add, remove) = (-1_657_392_005i32 as u32, -772_017_604i32 as u32);
    let mut m = Memory::default();
    let classes = [
        "CompareFloatEntityData",
        "MathOpEntityData",
        "VectorMathOpEntityData",
        "RaceVehiclePhysicsQueryEntityData",
        "BoolEntityData",
        "CompareBoolEntityData",
        "ParticipantSetAccessorEntityData",
        "LinkedSchematicChannelReferenceEntityData",
    ];
    let (first, second) = if swapped {
        (less, greater)
    } else {
        (greater, less)
    };
    m.put(
        "v",
        0,
        "ParticipantLogicBlueprint",
        &[
            (
                "Objects",
                Value::Array((1..=classes.len()).map(local).collect()),
            ),
            (
                "PropertyConnections",
                Value::Array(vec![
                    edge(local(2), 193_453_899, local(1), 177_636),
                    edge(local(3), -2_106_434_364i32 as u32, local(1), 177_639),
                    edge(local(8), SPEED_INPUT, local(2), 193_450_866),
                    edge(local(8), SPEED_INPUT, local(2), 193_450_867),
                    edge(local(4), 0x4aa8_68cf, local(3), -1_882_417_649i32 as u32),
                    edge(local(4), 0x4aa8_68cf, local(3), -1_993_058_836i32 as u32),
                    edge(local(5), 225_375_086, local(6), 2_088_812_747),
                ]),
            ),
            ("LinkConnections", Value::Array(vec![])),
            (
                "EventConnections",
                Value::Array(vec![
                    event(local(1), first, local(5), set_true),
                    event(local(1), second, local(5), set_false),
                    event(local(6), on_true, local(7), add),
                    event(local(6), on_false, local(7), remove),
                ]),
            ),
        ],
    );
    for (i, class) in classes.iter().enumerate() {
        m.put("v", i + 1, class, &[]);
    }
    let name = |n: &str| Value::Enum {
        value: 0,
        name: Some(n.into()),
    };
    m.put(
        "v",
        2,
        "MathOpEntityData",
        &[("Operators", Value::Array(vec![name("MathOp_Multiply")]))],
    );
    m.put(
        "v",
        3,
        "VectorMathOpEntityData",
        &[("MathOperator", name("VectorMathOp_Dot"))],
    );
    m
}

#[test]
fn the_speed_check_adds_only_while_slower_than_the_channel_speed() {
    let mut memory = speed_logic(false);
    speed_check(&mut Graph::new(&mut memory), "v").unwrap();
    let mut memory = speed_logic(true);
    assert!(speed_check(&mut Graph::new(&mut memory), "v").is_err());
}

fn good_donut() -> Option<nfs_world::scoring::donut::Configuration> {
    Some(nfs_world::scoring::donut::Configuration {
        min_linear_velocity: 5.,
        max_linear_velocity: 35.,
        donut_scale_threshold: 0.7,
        time_in_donut_threshold: 0.,
        allow_donuts_in_reverse: false,
    })
}

#[test]
fn validation_refuses_offers_without_prompts_and_cinematics_without_a_delay() {
    let offer = Offer {
        notification: Endpoint {
            scene_key: 7,
            serializer: 9,
        },
        speed: 15.,
        until_collected: false,
    };
    let mut vista = spot("Vista_001", 1, 2);
    vista.family = Family::Vista;
    vista.prompt = Some(Endpoint {
        scene_key: 7,
        serializer: 3,
    });
    vista.offer = Some(offer);
    let good = Content {
        spots: vec![vista.clone()],
        counters: vec![],
        donut: None,
        cinematic_seconds: Some(2.),
        message_seconds: None,
    };
    good.validate().unwrap();
    let mut no_delay = good.clone();
    no_delay.cinematic_seconds = None;
    let mut slow = good.clone();
    slow.spots[0].offer = Some(Offer {
        speed: f32::NAN,
        ..offer
    });
    let mut shared = good.clone();
    shared.spots[0].offer = Some(Offer {
        notification: vista.collected,
        ..offer
    });
    let mut donut = spot("Donut_001", 1, 2);
    donut.offer = Some(offer);
    let unprompted = Content {
        spots: vec![donut],
        counters: vec![],
        donut: good_donut(),
        cinematic_seconds: None,
        message_seconds: None,
    };
    for content in [no_delay, slow, shared, unprompted] {
        assert!(content.validate().is_err());
    }
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`): every spot's
/// launcher resolves the composition it launches, with the official
/// sub-IDs (E1285: Donut_009 HUD 15, add-to-set 14, message 17; DonorCar_007
/// speed check 13, HUD 16, message 15; Vista_021 2, 3, 4; Urbex_008 18, 19,
/// 20; each mode's participant logic sub 1, owned by the mode).
#[test]
fn installed_spot_launchers_resolve_their_game_modes() {
    use crate::events::activities::LogicOwner;
    let Some(dir) = std::env::var_os("AFTERHOURS_GAME_DIR") else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR is not set");
        return;
    };
    let mut index =
        crate::assets::AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default())
            .unwrap();
    let content = index.collectibles().unwrap();
    assert!(content.spots.iter().all(|s| s.mode.is_some()));
    for (id, mode, logics) in [
        (
            "Donut_009",
            "gameplay/collectibles/donutgamemode",
            vec![
                ("gameplay/collectibles/donuthudlogic", 15),
                ("gameplay/collectibles/addparticipanttosetlogic", 14),
                ("gameplay/collectibles/collectiblesmessagelogic", 17),
                ("gameplay/collectibles/donutparticipantlogic", 1),
            ],
        ),
        (
            "DonorCar_007",
            "gameplay/collectibles/donorcargamemode",
            vec![
                ("gameplay/collectibles/collectiblesmessagelogic", 15),
                ("gameplay/vehiclespeedchecklogic", 13),
                ("gameplay/collectibles/collectibleshudlogic", 16),
                ("gameplay/collectibles/donorcarparticipantlogic", 1),
            ],
        ),
        (
            "Vista_021",
            "gameplay/collectibles/vistagamemode",
            vec![
                ("gameplay/collectibles/collectibleshudlogic", 3),
                ("gameplay/vehiclespeedchecklogic", 2),
                ("gameplay/collectibles/collectiblesmessagelogic", 4),
                ("gameplay/collectibles/vistaparticipantlogic", 1),
            ],
        ),
        (
            "Urbex_008",
            "gameplay/collectibles/urbexgamemode",
            vec![
                ("gameplay/collectibles/collectibleshudlogic", 19),
                ("gameplay/vehiclespeedchecklogic", 18),
                ("gameplay/collectibles/collectiblesmessagelogic", 20),
                ("gameplay/collectibles/vistaparticipantlogic", 1),
            ],
        ),
    ] {
        let spot = content.spots.iter().find(|s| s.id == id).unwrap();
        let launched = spot.mode.as_ref().unwrap();
        assert_eq!(launched.game_mode.layout.blueprint, mode, "{id}");
        assert_eq!(launched.game_mode.layout.sub_id, 2, "{id}");
        let got: Vec<_> = launched
            .logics
            .iter()
            .map(|l| (l.layout.blueprint.as_str(), l.layout.sub_id))
            .collect();
        assert_eq!(got, logics, "{id}");
        assert_eq!(
            launched.logics.last().unwrap().owner,
            LogicOwner::GameMode,
            "{id}"
        );
    }
}
