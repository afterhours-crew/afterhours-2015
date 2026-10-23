// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! A collectible sub-level under the runtime level: one donut spot and one
//! donor car with their roster, trigger areas, game modes and message, plus a
//! beatable car that has no spot. The IDs are installed roster IDs so the key
//! hash can be checked against the official records.
use super::{Asset, Field, PartitionWriter, RUNTIME_LEVEL, layer_reference, sub_world, vector};

pub const SCENE: &str = "levels/Runtime/Collectibles";
pub const DONUT: &str = "Donut_002";
pub const DONOR: &str = "DonorCar_001";
pub const BEATABLE: &str = "Racer_Nissan_180sx_VehicleTag";
pub const MESSAGE_HASH: u32 = 586_581_457;
pub const DONUT_POSITION: [f32; 3] = [10., 2., -5.];
pub const DONOR_POSITION: [f32; 3] = [-20., 1., 30.];
/// The spatial part a broken-fixture test removes to lose the trigger area.
pub const DONUT_SPATIAL_PART: &str = "levels/runtime/collectibles_001";

/// Partition GUIDs of this fixture: a fill byte no other fixture uses.
pub fn guid(seed: u8) -> [u8; 16] {
    let mut g = [0xe9; 16];
    g[15] = seed;
    g
}
fn instance(seed: u8) -> [u8; 16] {
    guid(seed ^ 0x80)
}
fn import(seed: u8) -> Field {
    Field::Import(guid(seed), instance(seed))
}
fn layer(seed: u8) -> (&'static str, Vec<(&'static str, Field)>) {
    (
        "WorldPartReferenceObjectData",
        vec![("Blueprint", import(seed))],
    )
}
fn asset(
    seed: u8,
    name: &str,
    class: &str,
    extras: Vec<(&'static str, Vec<(&'static str, Field)>)>,
) -> Asset {
    Asset {
        name: name.to_lowercase(),
        partition: PartitionWriter::default().build_many(
            guid(seed),
            class,
            instance(seed),
            vec![("Name", Field::CString(name.into()))],
            extras,
        ),
    }
}
fn realm(name: &'static str, value: i32) -> (&'static str, Field) {
    ("Realm", Field::Enum("Realm", name, value))
}
fn transform(position: [f32; 3]) -> Field {
    Field::Struct(
        "LinearTransform",
        vec![
            ("right", vector(1., 0., 0.)),
            ("up", vector(0., 1., 0.)),
            ("forward", vector(0., 0., 1.)),
            ("trans", vector(position[0], position[1], position[2])),
        ],
    )
}
fn string(
    realm_name: &'static str,
    realm_value: i32,
    text: &str,
) -> (&'static str, Vec<(&'static str, Field)>) {
    (
        "StringEntityData",
        vec![
            realm(realm_name, realm_value),
            ("DefaultString", Field::CString(text.into())),
        ],
    )
}

/// Append the fixture, rebuilding the runtime level so it auto-loads the
/// collectible sub-level after its role sub-levels.
pub fn install(assets: &mut Vec<Asset>) {
    let level = RUNTIME_LEVEL.to_lowercase();
    assets.retain(|a| a.name != level);
    let roles = [
        "Garage",
        "SpawnPoints",
        "Gameplay",
        "Progression",
        "ParticipantStateMachine",
    ];
    let mut extras: Vec<_> = roles
        .iter()
        .map(|role| sub_world(&format!("levels/Runtime/{role}"), true))
        .collect();
    extras.push(layer_reference(0x26));
    extras.push(sub_world(SCENE, true));
    assets.push(Asset {
        name: level,
        partition: PartitionWriter::default().build_many(
            super::guid(0x20),
            "LevelData",
            super::guid(0x30),
            vec![
                ("Name", Field::CString(RUNTIME_LEVEL.into())),
                ("Objects", Field::RawPointers(vec![7])),
            ],
            extras,
        ),
    });
    assets.push(asset(
        0x01,
        SCENE,
        "SubWorldData",
        vec![layer(0x02), layer(0x03), layer(0x04), layer(0x05)],
    ));
    assets.push(asset(
        0x02,
        "levels/Runtime/Collectibles_001_Schematic",
        "WorldPartData",
        vec![
            (
                "LogicPrefabReferenceObjectData",
                vec![("Blueprint", import(0x06))],
            ),
            string("Realm_Server", 1, DONUT),
            string("Realm_Client", 0, "ID_COLLECTIBLE_DONUTSPOT_002"),
            (
                "IntEntityData",
                vec![
                    realm("Realm_ClientAndServer", 2),
                    ("DefaultValue", Field::Int(3)),
                    ("IncDecValue", Field::Int(1)),
                ],
            ),
            (
                "EventDetailsEntityData",
                vec![("Id", Field::Import(super::guid(0x74), super::guid(0xF4)))],
            ),
            (
                "TeleportLocationEntityData",
                vec![("DebugName", Field::CString(DONUT.into()))],
            ),
        ],
    ));
    assets.push(asset(
        0x03,
        "levels/Runtime/Collectibles_001",
        "WorldPartData",
        vec![(
            "SpatialPrefabReferenceObjectData",
            vec![
                ("Blueprint", import(0x07)),
                ("BlueprintTransform", transform(DONUT_POSITION)),
            ],
        )],
    ));
    assets.push(asset(
        0x04,
        "levels/Runtime/DonorCar_001_Schematic",
        "WorldPartData",
        vec![
            (
                "LogicPrefabReferenceObjectData",
                vec![("Blueprint", import(0x08))],
            ),
            string("Realm_Server", 1, DONOR),
            string("Realm_Client", 0, "ID_COLLECTIBLE_DONORCAR_001"),
            (
                "EventDetailsEntityData",
                vec![("Id", Field::Import(super::guid(0x75), super::guid(0xF5)))],
            ),
            (
                "AwardItemTransactionEntityData",
                vec![
                    realm("Realm_Server", 1),
                    (
                        "AwardedItem",
                        Field::Import(super::reference(1).0, super::reference(1).1),
                    ),
                ],
            ),
            (
                "DynamicMessageSenderEntityData",
                vec![("MessageAsset", import(0x0A))],
            ),
        ],
    ));
    assets.push(asset(
        0x05,
        "levels/Runtime/DonorCar_001_Content",
        "WorldPartData",
        vec![(
            "ReferenceObjectData",
            vec![
                ("Blueprint", import(0x09)),
                ("BlueprintTransform", transform(DONOR_POSITION)),
            ],
        )],
    ));
    assets.push(asset(
        0x06,
        "gameplay/collectibles/donutprefab",
        "LogicPrefabBlueprint",
        vec![],
    ));
    assets.push(asset(
        0x07,
        "gameplay/collectibles/donuttriggerarea",
        "SpatialPrefabBlueprint",
        vec![("OBBData", vec![("HalfExtents", vector(15., 5., 15.))])],
    ));
    assets.push(asset(
        0x08,
        "gameplay/collectibles/donorcarprefab",
        "LogicPrefabBlueprint",
        vec![],
    ));
    assets.push(asset(
        0x09,
        "gameplay/collectibles/donorcartriggerarea",
        "SpatialPrefabBlueprint",
        vec![("OBBData", vec![("HalfExtents", vector(4., 2., 6.))])],
    ));
    assets.push(Asset {
        name: "gameplay/progression/messages/collectibles/donor_part_01".into(),
        partition: PartitionWriter::default().build(
            guid(0x0A),
            "MessageAsset",
            instance(0x0A),
            vec![
                (
                    "Name",
                    Field::CString(
                        "Gameplay/Progression/Messages/Collectibles/Donor_Part_01".into(),
                    ),
                ),
                ("HashId", Field::UInt(MESSAGE_HASH)),
                ("AttachmentHash", Field::UInt(5381)),
                (
                    "Title",
                    Field::CString("ID_DONOR_PART_NOTIFICATION_TITLE".into()),
                ),
                (
                    "Body",
                    Field::CString("ID_DONOR_PART_01_NOTIFICATION_BODY".into()),
                ),
                ("Persisted", Field::Bool(true)),
            ],
        ),
    });
    assets.push(roster(vec![
        entry(
            DONUT,
            "ID_COLLECTIBLE_DRIFTSPOT",
            "ID_COLLECTIBLE_DONUTSPOT_002",
            Field::RawPointer(0),
            Field::RawPointer(0),
            "",
        ),
        entry(
            DONOR,
            "ID_COLLECTIBLES_DONORCAR",
            "ID_COLLECTIBLE_DONORCAR_001",
            Field::Import(super::reference(1).0, super::reference(1).1),
            Field::RawPointer(0),
            "",
        ),
        entry(
            BEATABLE,
            "ID_COLLECTIBLES_BEATABLE_CAR",
            "ID_COLLECTIBLES_BEATABLE_CAR",
            Field::RawPointer(0),
            Field::Import(super::reference(3).0, super::reference(3).1),
            "ID_AIPERSONA_ROAMER_032",
        ),
    ]));
}

fn entry(
    id: &str,
    kind: &str,
    name: &str,
    item: Field,
    vehicle: Field,
    persona: &str,
) -> (&'static str, Vec<(&'static str, Field)>) {
    (
        "CollectibleMetaData",
        vec![
            ("Id", Field::CString(id.into())),
            ("CollectibleType", Field::CString(kind.into())),
            ("CollectibleName", Field::CString(name.into())),
            ("AwardedItem", item),
            ("AssociatedVehicle", vehicle),
            ("AssociatedPersonaName", Field::CString(persona.into())),
        ],
    )
}

/// The roster asset with the given entries (pointers 2.. in order).
pub fn roster(entries: Vec<(&'static str, Vec<(&'static str, Field)>)>) -> Asset {
    let pointers = (0..entries.len() as u32).map(|i| i + 2).collect();
    Asset {
        name: crate::collectibles::ROSTER_ASSET.into(),
        partition: PartitionWriter::default().build_many(
            guid(0x0B),
            "CollectibleMetaDataCollection",
            instance(0x0B),
            vec![
                (
                    "Name",
                    Field::CString("Gameplay/GameMetaData/Collectibles".into()),
                ),
                ("Collectibles", Field::RawPointers(pointers)),
            ],
            entries,
        ),
    }
}
