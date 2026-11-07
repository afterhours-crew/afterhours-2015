// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::synthetic::{self, connection};
use nfs_frostbite::synthetic::{Asset as Fixture, Field as F, PartitionWriter};
use serde_json::json;

const LEVEL: &str = "levels/test/root";
const SCENE: &str = "levels/test/scene";
const CHILD: &str = "test/child";
const PARENT: &str = "test/parent";

#[test]
fn invite_local_nodes_preserve_neighboring_serializer_indices() {
    use crate::graph::tests::{Memory, local};
    let mut memory = Memory::default();
    let classes = [
        "ParticipantLogicEntityData",
        "SyncedFloatEntityData",
        "SimpleGameModeLauncherProxyEntityData",
        "GroupInvitePromptSenderEntityData",
        "GameGroupPresentationDataCollectorEntityData",
        "ParticipantSetCopyEntityData",
        "RequirementEntityData",
        "RequirementsCollectionEntityData",
        "SetInitialTeleportLocationEntityData",
        "StringCacheEntityData",
        "SyncedBoolEntityData",
        "GameGroupPlayerProviderEntityData",
        "SetClientNotificationEntityData",
        "ParticipantSetTransitionEntityData",
    ];
    memory.put(
        "invite",
        0,
        "ParticipantLogicBlueprint",
        &[
            ("Flags", Value::UInt32(1)),
            (
                "Objects",
                Value::Array((1..=classes.len()).map(local).collect()),
            ),
        ],
    );
    for (ordinal, class) in classes.iter().enumerate() {
        memory.put("invite", ordinal + 1, class, &[]);
    }
    let mut nodes = Graph::new(&mut memory).read(Site::root("invite")).unwrap();
    let rules = crate::BuildIdentity::supported().participant_logic;
    let (buses, fields) = shape(&nodes, &rules).unwrap();
    assert_eq!(buses, 1);
    assert_eq!(
        fields
            .iter()
            .map(|(site, kind)| (site.key.1, *kind))
            .collect::<Vec<_>>(),
        [
            (1, Kind::Root),
            (2, Kind::FloatProperty),
            (11, Kind::BoolProperty),
            (12, Kind::RpcSet64),
            (13, Kind::RpcBool),
            (14, Kind::Rpc)
        ]
    );
    // Explicit class rules must not become a blanket skip of unknown nodes.
    for ordinal in (3..=10).chain(12..=14) {
        let original = nodes[ordinal].object.class.clone();
        nodes[ordinal].object.class = "UnverifiedInviteNodeEntityData".into();
        assert!(shape(&nodes, &rules).is_err());
        nodes[ordinal].object.class = original;
    }
}

#[test]
fn installed_invite_profiles_preserve_channels_and_rpc_order() {
    let Some(dir) = std::env::var_os("AFTERHOURS_GAME_DIR") else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR is not set");
        return;
    };
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    for name in [
        "gameplay/invite/invitewaitingplb",
        "gameplay/invite/invitepromptplb",
    ] {
        let profile = index.serializer_profile(name).unwrap();
        assert_eq!(
            profile.kinds(),
            [Kind::Root, Kind::RpcReference, Kind::RpcReference]
        );
    }
    let mode = index
        .serializer_profile("gameplay/invite/eventinvitegamemode")
        .unwrap();
    let kinds = mode.kinds();
    assert_eq!(kinds.len(), 23);
    assert_eq!(kinds[0], Kind::GameModeRoot);
    assert_eq!(
        &kinds[14..21],
        &[
            Kind::RpcSet64,
            Kind::RpcSet64,
            Kind::RpcSet64,
            Kind::Rpc,
            Kind::RpcBool,
            Kind::RpcBool,
            Kind::RpcBool
        ]
    );
}

/// E1288: the outro player provider's client update reader (`0x1443e0340`) is
/// not the set reader the game-group provider uses (`0x1443e04f0`).
#[test]
fn outro_player_provider_has_its_own_serializer_kind() {
    use crate::graph::tests::{Memory, local};
    let rules = crate::BuildIdentity::supported().participant_logic;
    assert_eq!(
        rules.classes["EventOutroPlayerProviderEntityData"],
        Some(Kind::RpcEventOutroPlayers)
    );
    assert_eq!(
        rules.classes["GameGroupPlayerProviderEntityData"],
        Some(Kind::RpcSet64)
    );
    let json = rules.to_json();
    assert_eq!(
        json["classes"]["EventOutroPlayerProviderEntityData"],
        "rpc_event_outro_players"
    );
    assert_eq!(Rules::from_json(&json).unwrap(), rules);
    // Scene profiles have their own kinds; the participant-logic name is not one.
    assert_eq!(
        nfs_world::replication::sublevel::Kind::from_name("rpc_event_outro_players"),
        None
    );
    let mut memory = Memory::default();
    let classes = [
        "ParticipantLogicEntityData",
        "EventOutroPlayerProviderEntityData",
        "GameGroupPlayerProviderEntityData",
        "SyncedBoolEntityData",
    ];
    memory.put(
        "a",
        0,
        "ParticipantLogicBlueprint",
        &[
            ("Flags", Value::UInt16(1)),
            (
                "Objects",
                Value::Array((1..=classes.len()).map(local).collect()),
            ),
        ],
    );
    for (index, class) in classes.iter().enumerate() {
        memory.put("a", index + 1, class, &[]);
    }
    let nodes = Graph::new(&mut memory).read(Site::root("a")).unwrap();
    let (_, fields) = shape(&nodes, &rules).unwrap();
    assert_eq!(
        fields.iter().map(|(_, kind)| *kind).collect::<Vec<_>>(),
        [
            Kind::Root,
            Kind::RpcEventOutroPlayers,
            Kind::RpcSet64,
            Kind::BoolProperty
        ]
    );
}

#[test]
fn server_pacing_node_preserves_neighboring_replication_fields() {
    use crate::graph::tests::{Memory, local};
    let mut memory = Memory::default();
    memory.put(
        "r",
        0,
        "ParticipantLogicBlueprint",
        &[
            ("Flags", Value::UInt32(1)),
            ("Objects", Value::Array((1..=4).map(local).collect())),
        ],
    );
    memory.put("r", 1, "ParticipantLogicEntityData", &[]);
    memory.put("r", 2, "SyncedFloatEntityData", &[]);
    memory.put("r", 3, "ParticipantPacingAccessorEntityData", &[]);
    memory.put("r", 4, "SyncedFloatEntityData", &[]);
    let mut nodes = Graph::new(&mut memory).read(Site::root("r")).unwrap();
    let rules = crate::BuildIdentity::supported().participant_logic;
    let (buses, fields) = shape(&nodes, &rules).unwrap();
    assert_eq!(buses, 1);
    assert_eq!(
        fields
            .iter()
            .map(|(site, kind)| (site.key.1, *kind))
            .collect::<Vec<_>>(),
        [
            (1, Kind::Root),
            (2, Kind::FloatProperty),
            (4, Kind::FloatProperty)
        ]
    );
    nodes[3].object.class = "UnknownPacingAccessorEntityData".into();
    assert!(shape(&nodes, &rules).is_err());
}

fn reference(seed: u8) -> ([u8; 16], [u8; 16]) {
    ([seed; 16], [seed + 100; 16])
}
fn import(seed: u8) -> F {
    let (a, b) = reference(seed);
    F::Import(a, b)
}
fn fixture(
    seed: u8,
    name: &str,
    class: &str,
    fields: Vec<(&'static str, F)>,
    objects: Vec<(&str, Vec<(&'static str, F)>)>,
) -> Fixture {
    let (a, b) = reference(seed);
    Fixture {
        name: name.into(),
        partition: PartitionWriter::default().build_many(a, class, b, fields, objects),
    }
}
struct Installation(std::path::PathBuf);
impl Drop for Installation {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn make_index(ambiguous: bool) -> (Installation, AssetIndex) {
    let port = crate::BuildIdentity::supported().participant_logic;
    let mut scene_objects = vec![
        (
            "ParticipantLogicSpawnerSetControlledEntityData",
            vec![("ParticipantLogicBlueprint", import(3))],
        ),
        (
            "LinkedSchematicChannelEntityData",
            vec![("ChannelAsset", import(4))],
        ),
        // Same-asset decoy before the bound channel must not win a global lookup.
        (
            "LinkedSchematicChannelEntityData",
            vec![("ChannelAsset", import(4))],
        ),
    ];
    if ambiguous {
        scene_objects.push((
            "ParticipantLogicSpawnerEntityData",
            vec![("ParticipantLogicBlueprint", import(3))],
        ));
    }
    let assets = vec![
        fixture(
            1,
            LEVEL,
            "LevelData",
            vec![("Objects", F::RawPointers(vec![2]))],
            vec![(
                "SubWorldReferenceObjectData",
                vec![
                    ("BundleName", F::CString(SCENE.into())),
                    ("AutoLoad", F::Bool(true)),
                    ("IsWin32SubLevel", F::Bool(true)),
                ],
            )],
        ),
        fixture(
            2,
            SCENE,
            "SubWorldData",
            vec![
                (
                    "Objects",
                    F::RawPointers((2..scene_objects.len() as u32 + 2).collect()),
                ),
                (
                    "LinkConnections",
                    F::Structs(
                        "LinkConnection",
                        vec![connection(2, port.spawner_channels, 4, 0)],
                    ),
                ),
            ],
            scene_objects,
        ),
        fixture(
            3,
            CHILD,
            "ParticipantLogicBlueprint",
            vec![
                ("Flags", F::UInt(1)),
                ("Objects", F::RawPointers(vec![2, 3])),
                (
                    "LinkConnections",
                    F::Structs(
                        "LinkConnection",
                        vec![connection(2, port.root_channels, 3, 0)],
                    ),
                ),
            ],
            vec![
                ("ParticipantLogicEntityData", vec![]),
                (
                    "LinkedSchematicChannelReferenceEntityData",
                    vec![("ChannelAsset", import(4))],
                ),
            ],
        ),
        fixture(4, "test/channel", "SchematicChannelAsset", vec![], vec![]),
        fixture(
            5,
            &format!("{SCENE}_networkregistry_win32"),
            "NetworkRegistryAsset",
            vec![("Objects", F::Imports(vec![reference(6), reference(3)]))],
            vec![],
        ),
        fixture(
            6,
            PARENT,
            "ParticipantLogicBlueprint",
            vec![
                ("Flags", F::UInt(1)),
                ("Objects", F::RawPointers(vec![2, 3])),
            ],
            vec![
                ("ParticipantLogicEntityData", vec![]),
                (
                    "LinkedSchematicChannelEntityData",
                    vec![("ChannelAsset", import(4))],
                ),
            ],
        ),
    ];
    let temp = Installation(std::env::temp_dir().join(format!(
        "nfs-participant-layout-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    )));
    let _ = std::fs::remove_dir_all(&temp.0);
    let (mut options, _) = synthetic::write(&temp.0, &assets).unwrap();
    options.identity.scenes.level = LEVEL.into();
    options.identity.scenes.classes.insert(
        "ParticipantLogicSpawnerSetControlledEntityData".into(),
        None,
    );
    options
        .identity
        .blueprint_class_ids
        .insert("ParticipantLogicBlueprint".into(), 30);
    let index = AssetIndex::open(&temp.0, &options).unwrap();
    (temp, index)
}

#[test]
fn installed_registry_order_and_explicit_scene_links_determine_layout() {
    let (_temp, mut index) = make_index(false);
    let layout = index
        .participant_layout(SCENE, CHILD, Owner::Scene)
        .unwrap();
    assert_eq!(
        layout.asset,
        Asset {
            bundle: 1,
            type_id: 30,
            local_index: 1
        }
    );
    assert_eq!(layout.catalog, [(30, 2)]);
    assert_eq!(layout.bus_count, 1);
    assert_eq!(
        layout.fields[1].channel,
        Some(Channel::Scene {
            content_key: crate::assets::scene_key(SCENE),
            serializer: 2
        })
    );
    assert_eq!(
        layout.profile().unwrap().kinds(),
        [Kind::Root, Kind::RpcReference]
    );
    let child = index
        .participant_layout(
            SCENE,
            CHILD,
            Owner::Participant {
                blueprint: PARENT.into(),
            },
        )
        .unwrap();
    assert_eq!(
        child.fields[1].channel,
        Some(Channel::Participant { serializer: 1 })
    );
    assert!(
        index
            .participant_layout(
                SCENE,
                CHILD,
                Owner::Participant {
                    blueprint: CHILD.into()
                }
            )
            .is_err()
    );
    assert!(
        index
            .participant_layout(SCENE, "missing", Owner::Scene)
            .is_err()
    );
}

#[test]
fn ambiguous_spawner_and_unsupported_composition_fail() {
    let (_temp, mut index) = make_index(true);
    assert!(
        index
            .participant_layout(SCENE, CHILD, Owner::Scene)
            .unwrap_err()
            .to_string()
            .contains("ambiguous")
    );
    let (_temp, mut index) = make_index(false);
    index
        .identity
        .participant_logic
        .classes
        .remove("LinkedSchematicChannelReferenceEntityData");
    assert!(
        index
            .participant_layout(SCENE, CHILD, Owner::Scene)
            .unwrap_err()
            .to_string()
            .contains("unsupported")
    );
}

#[test]
fn rules_reject_unknown_kinds_duplicate_spawners_and_unbounded_identifiers() {
    let rules = crate::BuildIdentity::supported().participant_logic;
    assert_eq!(Rules::from_json(&rules.to_json()).unwrap(), rules);
    let mut v = rules.to_json();
    v["root_channels"] = json!(0);
    assert!(Rules::from_json(&v).is_err());
    let mut v = rules.to_json();
    v["classes"]["Unknown"] = json!("guess");
    assert!(Rules::from_json(&v).is_err());
    let mut v = rules.to_json();
    v["spawners"] = json!(["Spawner", "Spawner"]);
    assert!(Rules::from_json(&v).is_err());
    let mut v = rules.to_json();
    v["extra"] = json!(1);
    assert!(Rules::from_json(&v).is_err());
}

#[test]
fn synced_float_keeps_its_position_between_other_serializers() {
    use crate::graph::tests::{Memory, local};
    let mut source = Memory::default();
    source.put(
        "a",
        0,
        "ParticipantLogicBlueprint",
        &[
            ("Flags", Value::UInt16(1)),
            (
                "Objects",
                Value::Array(vec![local(1), local(2), local(3), local(4)]),
            ),
        ],
    );
    source.put("a", 1, "ParticipantLogicEntityData", &[]);
    source.put("a", 2, "SyncedIntEntityData", &[]);
    source.put("a", 3, "SyncedFloatEntityData", &[]);
    source.put("a", 4, "SyncedBoolEntityData", &[]);
    let rules = crate::BuildIdentity::supported().participant_logic;
    let nodes = Graph::new(&mut source).read(Site::root("a")).unwrap();
    let (_, fields) = shape(&nodes, &rules).unwrap();
    assert_eq!(
        fields.iter().map(|(_, kind)| *kind).collect::<Vec<_>>(),
        vec![
            Kind::Root,
            Kind::I32Property,
            Kind::FloatProperty,
            Kind::BoolProperty
        ]
    );
    assert_eq!(Rules::from_json(&rules.to_json()).unwrap(), rules);
}

#[test]
fn score_debug_reference_keeps_initial_and_update_boundaries() {
    use crate::graph::tests::{Memory, local};
    use nfs_world::{
        bits::BitWriter,
        replication::{
            Error as WireError,
            entity::{Body, Initial, Update},
        },
    };
    let mut source = Memory::default();
    source.put(
        "a",
        0,
        "ParticipantLogicBlueprint",
        &[
            ("Flags", Value::UInt16(1)),
            ("Objects", Value::Array((1..=4).map(local).collect())),
        ],
    );
    source.put("a", 1, "ParticipantLogicEntityData", &[]);
    source.put("a", 2, "DebugScoreSetterEntityData", &[]);
    source.put("a", 3, "RepDebugMenuEntityData", &[]);
    source.put("a", 4, "SyncedBoolEntityData", &[]);
    let rules = crate::BuildIdentity::supported().participant_logic;
    assert_eq!(Rules::from_json(&rules.to_json()).unwrap(), rules);
    let nodes = Graph::new(&mut source).read(Site::root("a")).unwrap();
    let (_, fields) = shape(&nodes, &rules).unwrap();
    let kinds = fields.iter().map(|(_, kind)| *kind).collect::<Vec<_>>();
    assert_eq!(
        kinds,
        [Kind::Root, Kind::RpcGhostReference, Kind::BoolProperty]
    );
    let profile = Profile::new(&kinds).unwrap();
    for next_reference in [None, Some(0), Some(7), Some(8191)] {
        // Independently packed root, menu RPC/reference and following Boolean.
        // A local score setter contributes no network serializer. The menu's
        // update distinguishes an absent change from an explicit null reference.
        let mut wire = BitWriter::new();
        wire.put(1, 16).put(0, 9).put(1, 10).put(0, 13);
        wire.put(1, 9).put(3, 10).put(6, 13);
        wire.put(1, 1).put(0, 1);
        wire.put(0, 1).put(1, 1);
        wire.put(u64::from(next_reference.is_some()), 1);
        if let Some(reference) = next_reference {
            wire.put(u64::from(reference), 13);
        }
        wire.put(1, 1).put(1, 1).put(1, 1);
        let decoded = Body::decode(wire.span(), &profile, true).unwrap();
        assert_eq!(decoded.initial_bits, Some(82));
        assert_eq!(
            decoded.bits,
            if next_reference.is_some() { 101 } else { 88 }
        );
        assert!(matches!(
            &decoded.body.initial.as_ref().unwrap()[1],
            Initial::RpcGhostReference { rpc, reference: 6 }
                if rpc.selector == 1 && rpc.serial.value() == 3
        ));
        assert_eq!(
            decoded.body.updates,
            vec![
                None,
                Some(Update::GhostReference(next_reference)),
                Some(Update::BoolProperty(Some(true))),
            ]
        );
        assert_eq!(decoded.body.encode(&profile).unwrap(), wire);
        for end in 0..wire.len() {
            assert_eq!(
                Body::decode(wire.span().slice(0, end).unwrap(), &profile, true),
                Err(WireError::Truncated)
            );
        }
        for wrong in [serde_json::Value::Null, serde_json::json!("rpc")] {
            let mut missing = rules.to_json();
            missing["classes"]["RepDebugMenuEntityData"] = wrong;
            let (_, fields) = shape(&nodes, &Rules::from_json(&missing).unwrap()).unwrap();
            let profile =
                Profile::new(&fields.iter().map(|(_, kind)| *kind).collect::<Vec<_>>()).unwrap();
            assert!(
                !Body::decode(wire.span(), &profile, true)
                    .is_ok_and(|decoded| decoded.bits == wire.len())
            );
        }
    }
}

#[test]
fn kickback_rpc_identity_keeps_the_following_property_aligned() {
    use crate::graph::tests::{Memory, local};
    use nfs_world::{
        bits::BitWriter,
        replication::entity::{Body, Initial},
    };
    let mut source = Memory::default();
    source.put(
        "a",
        0,
        "ParticipantLogicBlueprint",
        &[
            ("Flags", Value::UInt16(1)),
            (
                "Objects",
                Value::Array(vec![local(1), local(4), local(2), local(3)]),
            ),
        ],
    );
    source.put("a", 1, "ParticipantLogicEntityData", &[]);
    source.put("a", 2, "KickbackNotificationEntityData", &[]);
    source.put("a", 3, "SyncedBoolEntityData", &[]);
    source.put("a", 4, "KickbackEntityData", &[]);
    let rules = crate::BuildIdentity::supported().participant_logic;
    let nodes = Graph::new(&mut source).read(Site::root("a")).unwrap();
    let (_, fields) = shape(&nodes, &rules).unwrap();
    let kinds = fields.iter().map(|(_, kind)| *kind).collect::<Vec<_>>();
    assert_eq!(kinds, [Kind::Root, Kind::Rpc, Kind::BoolProperty]);
    let profile = Profile::new(&kinds).unwrap();
    // Initial root, Kickback's 9+10-bit RPC identity, and a Boolean. The RPC
    // has an empty update, so its presence bit must not consume property data.
    let mut wire = BitWriter::new();
    wire.put(1, 16)
        .put(0, 9)
        .put(1, 10)
        .put(0, 13)
        .put(1, 9)
        .put(3, 10)
        .put(1, 1)
        .put(0, 1)
        .put(0, 1)
        .put(1, 1)
        .put(1, 1)
        .put(1, 1)
        .put(1, 1);
    let decoded = Body::decode(wire.span(), &profile, true).unwrap();
    assert_eq!(decoded.initial_bits, Some(69));
    assert_eq!(decoded.bits, 74);
    assert!(
        matches!(&decoded.body.initial.as_ref().unwrap()[1], Initial::Rpc(rpc) if rpc.selector==1 && rpc.serial.value()==3)
    );
    assert_eq!(decoded.body.encode(&profile).unwrap(), wire);
    let mut missing = rules.to_json();
    missing["classes"]["KickbackNotificationEntityData"] = serde_json::Value::Null;
    let (_, fields) = shape(&nodes, &Rules::from_json(&missing).unwrap()).unwrap();
    let profile = Profile::new(&fields.iter().map(|(_, kind)| *kind).collect::<Vec<_>>()).unwrap();
    assert!(
        !Body::decode(wire.span(), &profile, true).is_ok_and(|decoded| decoded.bits == wire.len())
    );
}

#[test]
fn driving_queries_keep_distinct_serializers_and_unknown_classes_fail() {
    use crate::graph::tests::{Memory, local};
    let mut source = Memory::default();
    let classes = [
        "ParticipantLogicEntityData",
        "RaceVehicleNearMissQueryEntityData",
        "RaceVehicleCollisionQueryEntityData",
        "RaceVehicleSlamAParticipantCollisionEvaluatorEntityData",
        "RaceVehicleNosQueryEntityData",
        "SyncedFloatEntityData",
    ];
    source.put(
        "a",
        0,
        "ParticipantLogicBlueprint",
        &[
            ("Flags", Value::UInt16(1)),
            (
                "Objects",
                Value::Array((1..=classes.len()).map(local).collect()),
            ),
        ],
    );
    for (index, class) in classes.iter().enumerate() {
        source.put("a", index + 1, class, &[]);
    }
    let rules = crate::BuildIdentity::supported().participant_logic;
    let mut nodes = Graph::new(&mut source).read(Site::root("a")).unwrap();
    let (_, fields) = shape(&nodes, &rules).unwrap();
    assert_eq!(
        fields.iter().map(|(_, kind)| *kind).collect::<Vec<_>>(),
        vec![
            Kind::Root,
            Kind::Rpc,
            Kind::RpcBool,
            Kind::RpcReferences,
            Kind::FloatProperty
        ]
    );
    assert_eq!(Rules::from_json(&rules.to_json()).unwrap(), rules);
    nodes.last_mut().unwrap().object.class = "UnverifiedDrivingQuery".into();
    assert!(
        shape(&nodes, &rules)
            .unwrap_err()
            .to_string()
            .contains("unsupported")
    );
}

#[test]
fn local_participant_nodes_do_not_shift_following_serializers() {
    use crate::graph::tests::{Memory, local};
    let mut source = Memory::default();
    let classes = [
        "ParticipantLogicEntityData",
        "CountDownEntityData",
        "LinkedSchematicChannelEntityData",
        "RichPresenceProxyEntityData",
        "ServerRecommendationsManagerEntityData",
        "SpeedWallGameReporterEntityData",
        "VehicleSlotQueryEntityData",
        "ParticipantProviderStateReporterEntityData",
        "CountDownEntityData",
        "SyncedBoolEntityData",
    ];
    source.put(
        "a",
        0,
        "ParticipantLogicBlueprint",
        &[
            ("Flags", Value::UInt16(1)),
            (
                "Objects",
                Value::Array((1..=classes.len()).map(local).collect()),
            ),
        ],
    );
    for (index, class) in classes.iter().enumerate() {
        source.put("a", index + 1, class, &[]);
    }
    let rules = crate::BuildIdentity::supported().participant_logic;
    let mut nodes = Graph::new(&mut source).read(Site::root("a")).unwrap();
    let (buses, fields) = shape(&nodes, &rules).unwrap();
    assert_eq!(buses, 1);
    assert_eq!(
        fields.iter().map(|(_, k)| *k).collect::<Vec<_>>(),
        vec![Kind::Root, Kind::Rpc, Kind::BoolProperty]
    );
    // Similar names are not permission to silently omit a new serializer.
    nodes[2].object.class = "UnknownCountDownVariantEntityData".into();
    assert!(shape(&nodes, &rules).is_err());
}

#[test]
fn shape_counts_repeated_prefab_occurrences_and_rejects_duplicate_roots() {
    use crate::graph::tests::{Memory, local, ptr};
    let mut source = Memory::default();
    source.put(
        "a",
        0,
        "ParticipantLogicBlueprint",
        &[
            ("Flags", Value::UInt16(1)),
            ("Objects", Value::Array(vec![local(1), local(2), local(3)])),
        ],
    );
    source.put("a", 1, "ParticipantLogicEntityData", &[]);
    for i in [2, 3] {
        source.put(
            "a",
            i,
            "LogicPrefabReferenceObjectData",
            &[("Blueprint", ptr("b", 0))],
        );
    }
    source.put(
        "b",
        0,
        "LogicPrefabBlueprint",
        &[
            ("Flags", Value::UInt16(1)),
            ("Objects", Value::Array(vec![local(1)])),
        ],
    );
    source.put("b", 1, "SyncedBoolEntityData", &[]);
    let rules = crate::BuildIdentity::supported().participant_logic;
    let mut nodes = Graph::new(&mut source).read(Site::root("a")).unwrap();
    let (buses, fields) = shape(&nodes, &rules).unwrap();
    assert_eq!(buses, 3);
    assert_eq!(fields.len(), 3);
    assert_ne!(fields[1].0, fields[2].0);
    nodes.push(nodes[1].clone());
    assert!(shape(&nodes, &rules).is_err());
}

#[test]
fn channel_binding_rejects_missing_duplicate_and_mistyped_endpoints() {
    use crate::graph::tests::{Memory, local, ptr};
    let mut source = Memory::default();
    source.put(
        "a",
        0,
        "ParticipantLogicBlueprint",
        &[
            ("Flags", Value::UInt16(1)),
            ("Objects", Value::Array(vec![local(1), local(2)])),
        ],
    );
    source.put("a", 1, "ParticipantLogicEntityData", &[]);
    source.put(
        "a",
        2,
        "LinkedSchematicChannelReferenceEntityData",
        &[("ChannelAsset", ptr("c", 0))],
    );
    source.put(
        "b",
        0,
        "LinkedSchematicChannelEntityData",
        &[("ChannelAsset", ptr("c", 0))],
    );
    source.put("c", 0, "SchematicChannelAsset", &[]);
    let mut graph = Graph::new(&mut source);
    let nodes = graph.read(Site::root("a")).unwrap();
    let reference = Endpoint {
        site: nodes[2].site.clone(),
        port: 0,
    };
    let target = Endpoint {
        site: Site::root("b"),
        port: 0,
    };
    assert_eq!(
        bind(
            &mut graph,
            &nodes,
            vec![reference.clone()],
            vec![target.clone()]
        )
        .unwrap()
        .len(),
        1
    );
    assert!(bind(&mut graph, &nodes, vec![reference.clone()], vec![]).is_err());
    assert!(
        bind(
            &mut graph,
            &nodes,
            vec![reference.clone(), reference.clone()],
            vec![target.clone(), target.clone()]
        )
        .is_err()
    );
    let mut wrong = target.clone();
    wrong.port = 9;
    assert!(bind(&mut graph, &nodes, vec![reference.clone()], vec![wrong]).is_err());
    assert!(bind(&mut graph, &nodes, vec![reference.clone()], vec![reference]).is_err());
}

/// The classes the prestige-mode progression participant (E1023 ghost 566,
/// `gameplay/progression/prestigemodeprogression`) adds to the participant
/// rules, with their roles. Each is already ruled the same way by the
/// progression table (the main and intro progression participants), or by
/// the scene table, of the same build; `KeyValueMapWriter` (common) and
/// `ObjectivesStats` (server only) have no runtime class in both realms.
const PRESTIGE_CLASSES: [(&str, Option<Kind>); 11] = [
    ("ConfigEntityData", None),
    ("DebugObjectiveGroupManipulatorEntityData", None),
    ("IdentifiedBoolAccessorEntityData", None),
    ("IntSwitchEntityData", None),
    ("KeyValueMapWriterEntityData", None),
    ("MapGenericPoiDecorationRuleEntityData", None),
    ("ObjectivePersistenceEntityData", None),
    ("ObjectivePresentationDataCollectorEntityData", None),
    ("ObjectivesStatsEntityData", None),
    ("RaceObjectiveEntityData", Some(Kind::RpcFlags)),
    ("UniqueMessageSenderEntityData", None),
];

/// E1288 (E1023 decode, row 2957): the client-only map POI decoration rule
/// failed the prestige progression's creation as an unsupported participant
/// class. The participant rules and the progression rules of one build must
/// not disagree about a class they both list.
#[test]
fn prestige_progression_classes_agree_with_the_progression_family() {
    let identity = crate::BuildIdentity::supported();
    let rules = &identity.participant_logic;
    for (class, kind) in PRESTIGE_CLASSES {
        assert_eq!(rules.classes.get(class), Some(&kind), "{class}");
    }
    let progression = |role: &Option<String>| match role.as_deref() {
        None => None,
        Some("root") => Some(Kind::Root),
        Some("objective") => Some(Kind::RpcFlags),
        Some("channel") => Some(Kind::RpcReference),
        Some("rpc" | "launcher") => Some(Kind::Rpc),
        Some("bool") => Some(Kind::BoolProperty),
        Some("int") => Some(Kind::I32Property),
        Some(other) => panic!("progression role {other}"),
    };
    let mut shared = 0;
    for (class, role) in &identity.progression.classes {
        if let Some(kind) = rules.classes.get(class) {
            assert_eq!(*kind, progression(role), "{class}");
            shared += 1;
        }
    }
    assert!(shared >= 9, "{shared}");
    for class in ["ConfigEntityData", "IntSwitchEntityData"] {
        assert_eq!(identity.scenes.classes.get(class), Some(&None), "{class}");
    }
    let json = rules.to_json();
    assert_eq!(json["classes"]["RaceObjectiveEntityData"], "rpc_flags");
    assert!(json["classes"]["MapGenericPoiDecorationRuleEntityData"].is_null());
    assert_eq!(&Rules::from_json(&json).unwrap(), rules);
}

/// A progression-style participant: objectives keep their flag serializers in
/// traversal order, also inside a prefab, and the decoration rules add none.
/// A rule's `Rule` and `Categories` pointers are data, not composition: the
/// graph does not walk them, so their targets' classes need no rule.
#[test]
fn prestige_objectives_keep_flag_serializers_and_decoration_rules_add_none() {
    use crate::graph::tests::{Memory, local, ptr};
    let mut memory = Memory::default();
    let classes = [
        "ParticipantLogicEntityData",
        "MapGenericPoiDecorationRuleEntityData",
        "RaceObjectiveEntityData",
        "ObjectivePersistenceEntityData",
        "ObjectivePresentationDataCollectorEntityData",
        "SyncedIntEntityData",
        "ObjectivesStatsEntityData",
        "KeyValueMapWriterEntityData",
        "IntSwitchEntityData",
        "ConfigEntityData",
        "IdentifiedBoolAccessorEntityData",
        "DebugObjectiveGroupManipulatorEntityData",
        "UniqueMessageSenderEntityData",
        "SyncedBoolEntityData",
    ];
    let prefab = classes.len() + 1;
    memory.put(
        "p",
        0,
        "ParticipantLogicBlueprint",
        &[
            ("Flags", Value::UInt32(1)),
            ("Objects", Value::Array((1..=prefab).map(local).collect())),
        ],
    );
    for (ordinal, class) in classes.iter().enumerate() {
        let fields = if *class == "MapGenericPoiDecorationRuleEntityData" {
            vec![
                ("Rule", ptr("r", 0)),
                ("Categories", Value::Array(vec![ptr("r", 1)])),
                ("RuleActive", Value::Bool(false)),
            ]
        } else {
            vec![]
        };
        memory.put("p", ordinal + 1, class, &fields);
    }
    memory.put(
        "p",
        prefab,
        "LogicPrefabReferenceObjectData",
        &[("Blueprint", ptr("c", 0))],
    );
    memory.put(
        "c",
        0,
        "LogicPrefabBlueprint",
        &[
            ("Flags", Value::UInt16(0)),
            ("Objects", Value::Array(vec![local(1), local(2), local(3)])),
        ],
    );
    memory.put("c", 1, "MapGenericPoiDecorationRuleEntityData", &[]);
    memory.put("c", 2, "RaceObjectiveEntityData", &[]);
    memory.put("c", 3, "MapGenericPoiDecorationRuleEntityData", &[]);
    memory.put("r", 0, "UnverifiedPoiRuleData", &[]);
    memory.put("r", 1, "UnverifiedPoiCategoryData", &[]);
    let mut nodes = Graph::new(&mut memory).read(Site::root("p")).unwrap();
    let rules = crate::BuildIdentity::supported().participant_logic;
    let (buses, fields) = shape(&nodes, &rules).unwrap();
    assert_eq!(buses, 1);
    assert_eq!(
        fields
            .iter()
            .map(|(site, kind)| (site.key.clone(), *kind))
            .collect::<Vec<_>>(),
        [
            (("p".into(), 1), Kind::Root),
            (("p".into(), 3), Kind::RpcFlags),
            (("p".into(), 6), Kind::I32Property),
            (("p".into(), 14), Kind::BoolProperty),
            (("c".into(), 2), Kind::RpcFlags),
        ]
    );
    assert!(nodes.iter().all(|n| n.site.key.0 != "r"));
    // Each ruled class is explicit: an unknown class in its place still fails.
    for ordinal in (2..=5).chain(7..=13).chain([17, 18]) {
        let original = nodes[ordinal].object.class.clone();
        nodes[ordinal].object.class = "UnverifiedProgressionNodeEntityData".into();
        assert!(shape(&nodes, &rules).is_err(), "{original}");
        nodes[ordinal].object.class = original;
    }
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`): the prestige-mode
/// progression participant (E1023 ghost 566, created at 57.623 s) now has a
/// serializer profile: one root, a flag serializer per objective node and no
/// field for its 41 decoration rule nodes. Of the serializer-family
/// blueprints, only the three progression participants hold decoration
/// rules; the main and intro participants prepare through the progression
/// family, which already ruled the class out of their profiles.
#[test]
fn installed_decoration_rule_holders_prepare() {
    let Some(dir) = std::env::var_os("AFTERHOURS_GAME_DIR") else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR is not set");
        return;
    };
    const RULE: &str = "MapGenericPoiDecorationRuleEntityData";
    const PRESTIGE: &str = "gameplay/progression/prestigemodeprogression";
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    let mut holders = BTreeMap::new();
    for family in [
        "ParticipantLogicBlueprint",
        "GameModeBlueprint",
        "ParticipantStateSequenceBlueprint",
        "VehicleStateSequenceBlueprint",
    ] {
        for name in index.assets.named(family) {
            let nodes = Graph::new(&mut index.assets)
                .read(Site::root(&name))
                .unwrap();
            let count = |class: &str| nodes.iter().filter(|n| n.object.class == class).count();
            if count(RULE) > 0 {
                holders.insert(name, (count(RULE), count("RaceObjectiveEntityData")));
            }
        }
    }
    assert_eq!(
        holders.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "gameplay/progression/prestigemodeprogression",
            "gameplay/progression/progression",
            "gameplay/progression/progression_intro",
        ]
    );
    assert_eq!(holders[PRESTIGE], (41, 125));
    let profile = index.serializer_profile(PRESTIGE).unwrap();
    let kinds = profile.kinds();
    assert_eq!(kinds.len(), 185);
    assert_eq!(kinds[0], Kind::Root);
    assert_eq!(kinds.iter().filter(|&&k| k == Kind::Root).count(), 1);
    assert_eq!(kinds.iter().filter(|&&k| k == Kind::RpcFlags).count(), 125);
    let progression: serde_json::Value =
        serde_json::from_slice(&crate::progression::build(&mut index, &"00".repeat(32)).unwrap())
            .unwrap();
    assert_eq!(
        progression["entities"]["branches"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["main", "intro"]
    );
}
