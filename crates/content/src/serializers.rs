// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Serializer profile of one installed blueprint under its family's class
//! rules, independently of the scene, owner or service that spawns it. A
//! decoder of whole sessions needs the bit layout of every created entity;
//! spawning still goes through the family layout builders, which also bind
//! channels. Channel binding does not change bit boundaries.
use crate::{
    Error,
    assets::AssetIndex,
    graph::{Graph, Site, bad},
    participant_logic::Rules,
};
use nfs_world::replication::entity::{Kind, Profile};

impl AssetIndex {
    /// Families: participant logic, participant and vehicle state sequences,
    /// game modes. Any class outside the family rules fails; nothing is guessed.
    pub fn serializer_profile(&mut self, blueprint: &str) -> Result<Profile, Error> {
        let name = blueprint.to_lowercase();
        if name.is_empty() || name.len() > 512 || name.contains("..") {
            return Err(bad("blueprint asset name bound"));
        }
        let participant = Rules::from_json(&self.identity.participant_logic.to_json())?;
        let sequences = self.identity.sequences.clone();
        let nodes = Graph::new(&mut self.assets).read(Site::root(&name))?;
        let kinds: Vec<Kind> = match nodes.first().map(|n| n.object.class.as_str()) {
            Some("ParticipantLogicBlueprint") => {
                crate::participant_logic::shape(&nodes, &participant)?
                    .1
                    .into_iter()
                    .map(|(_, kind)| kind)
                    .collect()
            }
            Some("ParticipantStateSequenceBlueprint" | "VehicleStateSequenceBlueprint") => {
                crate::sequences::authored::shape(&nodes, &sequences)?
                    .1
                    .into_iter()
                    .map(|(_, _, kind)| kind)
                    .collect()
            }
            Some("GameModeBlueprint") => {
                crate::events::fields(&nodes, &participant, "GameModeEntityData")?
                    .1
                    .into_iter()
                    .map(|(_, _, kind)| kind)
                    .collect()
            }
            _ => return Err(bad("blueprint has no serializer family")),
        };
        Profile::new(&kinds).map_err(|_| bad("serializer profile"))
    }
}

#[cfg(test)]
mod tests {
    use crate::{assets::AssetIndex, synthetic};
    use nfs_frostbite::synthetic::{Asset as Fixture, Field as F, PartitionWriter};
    use nfs_world::replication::entity::Kind;

    fn blueprint(seed: u8, name: &str, class: &str, objects: Vec<&str>) -> Fixture {
        Fixture {
            name: name.into(),
            partition: PartitionWriter::default().build_many(
                [seed; 16],
                class,
                [seed + 100; 16],
                vec![
                    ("Flags", F::UInt(1)),
                    (
                        "Objects",
                        F::RawPointers((2..objects.len() as u32 + 2).collect()),
                    ),
                ],
                objects
                    .into_iter()
                    .map(|c| {
                        let fields = if c == "UIWidgetBlueprint" {
                            vec![("Flags", F::UInt(0))]
                        } else {
                            vec![]
                        };
                        (c, fields)
                    })
                    .collect(),
            ),
        }
    }
    struct Installation(std::path::PathBuf);
    impl Drop for Installation {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn nocops_state_fields_preserve_neighbors_and_reject_unknown_classes() {
        use crate::graph::{
            Graph, Site,
            tests::{Memory, local},
        };
        use nfs_frostbite::ebx::Value;
        let mut memory = Memory::default();
        let classes = [
            "GameModeEntityData",
            "SyncedFloatEntityData",
            "BlockIfInExternalGameModeStateEntityData",
            "InstanceGameModeResolverEntityData",
            "BlockIfInPursuitGameModeStateEntityData",
            "SyncedBoolEntityData",
        ];
        memory.put(
            "mode",
            0,
            "GameModeBlueprint",
            &[
                ("Flags", Value::UInt32(1)),
                (
                    "Objects",
                    Value::Array((1..=classes.len()).map(local).collect()),
                ),
            ],
        );
        for (ordinal, class) in classes.iter().enumerate() {
            memory.put("mode", ordinal + 1, class, &[]);
        }
        let mut nodes = Graph::new(&mut memory).read(Site::root("mode")).unwrap();
        let rules = crate::BuildIdentity::supported().participant_logic;
        let (buses, fields) = crate::events::fields(&nodes, &rules, "GameModeEntityData").unwrap();
        assert_eq!(buses, 1);
        assert_eq!(
            fields
                .iter()
                .map(|(site, _, kind)| (site.key.1, *kind))
                .collect::<Vec<_>>(),
            [
                (1, Kind::GameModeRoot),
                (2, Kind::FloatProperty),
                (3, Kind::RpcReferences),
                (5, Kind::RpcReferences),
                (6, Kind::BoolProperty),
            ]
        );
        for ordinal in 3..=5 {
            let original = nodes[ordinal].object.class.clone();
            nodes[ordinal].object.class = "UnverifiedBlockingStateEntityData".into();
            assert!(crate::events::fields(&nodes, &rules, "GameModeEntityData").is_err());
            nodes[ordinal].object.class = original;
        }
    }

    /// The drag instance mode ends its components with ClearTrafficEntityData
    /// (`gameplay/gamemodes/dragraceinstancegamemode` #6). The client has no
    /// twin of the class (strings: only `ServerClearTrafficEntity`), the scene
    /// table already declares it null, and the E1285 official decode creates
    /// the mode with 12 fields and 0 host failures under that rule. Without
    /// the participant-logic row the mode has no profile and every later host
    /// frame of the drag window fails (`binding: Unsupported`, E1285 4094.739 s).
    #[test]
    fn clear_traffic_is_a_known_null_game_mode_class() {
        use crate::graph::{
            Graph, Site,
            tests::{Memory, local},
        };
        use nfs_frostbite::ebx::Value;
        let mut memory = Memory::default();
        let classes = [
            "GameModeEntityData",
            "ParticipantTransitionEntityData",
            "GameModeStateEntityData",
            "TrafficManagerEntityData",
            "ClearTrafficEntityData",
        ];
        memory.put(
            "mode",
            0,
            "GameModeBlueprint",
            &[
                ("Flags", Value::UInt32(1)),
                (
                    "Objects",
                    Value::Array((1..=classes.len()).map(local).collect()),
                ),
            ],
        );
        for (ordinal, class) in classes.iter().enumerate() {
            memory.put("mode", ordinal + 1, class, &[]);
        }
        let nodes = Graph::new(&mut memory).read(Site::root("mode")).unwrap();
        let mut rules = crate::BuildIdentity::supported().participant_logic;
        let (_, fields) = crate::events::fields(&nodes, &rules, "GameModeEntityData").unwrap();
        assert_eq!(
            fields
                .iter()
                .map(|(site, _, kind)| (site.key.1, *kind))
                .collect::<Vec<_>>(),
            [
                (1, Kind::GameModeRoot),
                (2, Kind::Rpc),
                (3, Kind::RpcReferences),
            ]
        );
        assert_eq!(rules.classes.remove("ClearTrafficEntityData"), Some(None));
        let error = crate::events::fields(&nodes, &rules, "GameModeEntityData").unwrap_err();
        assert!(
            error
                .to_string()
                .contains("unsupported event class ClearTrafficEntityData"),
            "{error}"
        );
    }

    /// The installed drag instance mode: 12 components in the official
    /// decode's order (E1285 #1804 and outlaw-drag #3876: `fields=12`, its
    /// 12 published selectors equal its component indexes).
    #[test]
    fn installed_drag_instance_profile_is_derived_without_hypotheses() {
        let Some(dir) = crate::installed_fixture::game_dir() else {
            return;
        };
        let mut index =
            AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
        let profile = index
            .serializer_profile("gameplay/gamemodes/dragraceinstancegamemode")
            .unwrap();
        assert_eq!(
            profile.kinds(),
            [
                Kind::GameModeRoot,
                Kind::RpcReference,
                Kind::RpcReference,
                Kind::Rpc,
                Kind::Rpc,
                Kind::RpcReferences,
                Kind::RpcReferences,
                Kind::RpcReference,
                Kind::RpcReference,
                Kind::RpcReferences,
                Kind::RpcReference,
                Kind::RpcReferences,
            ]
        );
        let drag = index
            .serializer_profile("gameplay/gamemodes/dragracegamemode")
            .unwrap();
        assert_eq!(drag.kinds().len(), 183);
    }

    #[test]
    fn installed_pursuit_sequence_profile_is_derived_without_hypotheses() {
        let Some(dir) = crate::installed_fixture::game_dir() else {
            return;
        };
        let mut index =
            AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
        let profile = index
            .serializer_profile("gameplay/tests/bustedtestsequence")
            .unwrap();
        assert_eq!(profile.kinds()[0], Kind::SequenceRoot);
        assert_eq!(
            profile
                .kinds()
                .iter()
                .filter(|&&kind| kind == Kind::RpcPursuitResult)
                .count(),
            1
        );
    }

    #[test]
    fn installed_nocops_profile_preserves_rpc_fields_and_channels() {
        let Some(dir) = crate::installed_fixture::game_dir() else {
            return;
        };
        let mut index =
            AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
        let profile = index
            .serializer_profile("gameplay/gamemodes/nocopsinstancegamemode")
            .unwrap();
        assert_eq!(
            profile.kinds(),
            [
                Kind::GameModeRoot,
                Kind::RpcReference,
                Kind::RpcReference,
                Kind::Rpc,
                Kind::Rpc,
                Kind::RpcReferences,
                Kind::RpcReferences,
                Kind::RpcReference,
                Kind::RpcReference,
                Kind::RpcReferences,
                Kind::RpcReference,
                Kind::RpcReferences,
            ]
        );
    }

    #[test]
    fn each_family_uses_its_own_rules_and_unknown_compositions_fail() {
        let assets = vec![
            blueprint(
                1,
                "test/logic",
                "ParticipantLogicBlueprint",
                vec![
                    "ParticipantLogicEntityData",
                    "LinkedSchematicChannelReferenceEntityData",
                ],
            ),
            blueprint(
                2,
                "test/sequence",
                "ParticipantStateSequenceBlueprint",
                vec![
                    "ParticipantStateSequenceEntityData",
                    "LinkedSchematicChannelReferenceEntityData",
                    "StateSequenceParticipantProviderEntityData",
                ],
            ),
            blueprint(
                3,
                "test/mode",
                "GameModeBlueprint",
                vec![
                    "GameModeEntityData",
                    "CountdownGameModeStateEntityData",
                    "SimpleGameModeStateEntityData",
                ],
            ),
            blueprint(
                4,
                "test/unknown",
                "ParticipantLogicBlueprint",
                vec!["ParticipantLogicEntityData", "NotARuledClassEntityData"],
            ),
            blueprint(5, "test/other", "SpatialPrefabBlueprint", vec![]),
            blueprint(
                6,
                "test/inspection",
                "GameModeBlueprint",
                vec![
                    "GameModeEntityData",
                    "ControlCopRacerAiInGameModeStateEntityData",
                    "EscapeGameModeStateEntityData",
                    "CopAudioInterfaceEntityData",
                    "ChaseInterfaceEntityData",
                    "CopFineTrackerEntityData",
                    "DisplayCopsOnMapEntityData",
                    "TargetVisibilityEntityData",
                    "CooldownGameModeStateEntityData",
                    "SyncedTimerEntityData",
                    "SurrenderPromptSenderEntityData",
                ],
            ),
            blueprint(
                7,
                "test/local",
                "ParticipantLogicBlueprint",
                vec![
                    "ParticipantLogicEntityData",
                    "RaceVehicleRoadblockCollisionEntityData",
                    "IllegalActivityInterfaceEntityData",
                    "Vec3PresentationDataCollectorEntityData",
                    "ConditionalVec3EntityData",
                    "UIWidgetBlueprint",
                    "StateSequenceSelectorEntityData",
                    "ParticipantEventEntityData",
                    "SyncedBoolEntityData",
                ],
            ),
        ];
        let temp = Installation(std::env::temp_dir().join(format!(
            "nfs-serializer-profiles-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        )));
        let _ = std::fs::remove_dir_all(&temp.0);
        let (options, _) = synthetic::write(&temp.0, &assets).unwrap();
        let mut index = AssetIndex::open(&temp.0, &options).unwrap();
        let kinds = |index: &mut AssetIndex, name: &str| {
            index.serializer_profile(name).map(|p| p.kinds().to_vec())
        };
        assert_eq!(
            kinds(&mut index, "Test/Logic").unwrap(),
            [Kind::Root, Kind::RpcReference]
        );
        assert_eq!(
            kinds(&mut index, "test/sequence").unwrap(),
            [
                Kind::SequenceRoot,
                Kind::RpcReference,
                Kind::RpcOptionalReference
            ]
        );
        assert_eq!(
            kinds(&mut index, "test/mode").unwrap(),
            [
                Kind::GameModeRoot,
                Kind::CountdownState,
                Kind::RpcReferences
            ]
        );
        assert!(kinds(&mut index, "test/unknown").is_err());
        assert!(kinds(&mut index, "test/other").is_err());
        assert!(kinds(&mut index, "test/missing").is_err());
        assert!(kinds(&mut index, "").is_err());
        assert_eq!(
            kinds(&mut index, "test/inspection").unwrap(),
            [
                Kind::GameModeRoot,
                Kind::RpcReferences,
                Kind::RpcBoolUpdate,
                Kind::RpcChaseUpdate,
                Kind::RpcCopFineTracker,
                Kind::RpcCopMapUpdate,
                Kind::RpcTargetVisibilityUpdate,
                Kind::RpcReferences,
                Kind::Rpc,
            ]
        );
        assert_eq!(
            kinds(&mut index, "test/local").unwrap(),
            [Kind::Root, Kind::BoolProperty]
        );
    }
}
