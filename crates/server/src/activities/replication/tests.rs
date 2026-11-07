// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::activities::{Record, Target};
use crate::event_logic::tests::{GAMEPLAY, RACE};
use nfs_content::events::{
    GameMode,
    activities::{
        DISQUALIFIED, DRIFT_CORNER_LAUNCH, DRIFT_CORNER_MAIN, DRIFT_CORNER_OUTRO, ModeLogic,
        SPEED_RUN_COUNTDOWN, SPEED_RUN_LAUNCH, SPEED_RUN_MAIN, SPEED_RUN_OUTRO,
    },
    lifecycle::Lifecycle,
};
use nfs_world::replication::entity::{Initial, creation::Asset};

/// Where a constructed activity lives: its scene, launcher, Gameplay
/// endpoints, route and a free serializer for its channels.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub scene: u32,
    pub launcher: usize,
    pub manager_scene: u32,
    pub managers: [usize; 3],
    pub route: [usize; 2],
    pub channel: usize,
}
pub(crate) const RACE_PLACE: Place = Place {
    scene: RACE,
    launcher: 3,
    manager_scene: GAMEPLAY,
    managers: [1, 2, 3],
    route: [6, 7],
    channel: 9,
};

fn field(kind: Kind, class: &str, asset: &str, object: usize, binding: Option<Binding>) -> Field {
    Field {
        kind,
        class: class.into(),
        asset: asset.into(),
        object,
        binding,
        mirrors: None,
    }
}
fn layout(blueprint: &str, type_id: u16, local_index: u16, fields: Vec<Field>) -> Layout {
    Layout {
        blueprint: blueprint.into(),
        asset: Asset {
            bundle: 7,
            type_id,
            local_index,
        },
        catalog: vec![(3399, 1), (3404, 12)],
        bus_count: 2,
        sub_id: 3,
        occurrence: 0,
        fields,
    }
}
/// A participant logic: root, one channel bound as given, then `extra`.
fn logic(
    blueprint: &str,
    local_index: u16,
    channel: Binding,
    extra: Vec<(Kind, &str, usize)>,
) -> Layout {
    let mut fields = vec![
        field(Kind::Root, "ParticipantLogicEntityData", blueprint, 1, None),
        field(
            Kind::RpcReference,
            "LinkedSchematicChannelReferenceEntityData",
            blueprint,
            20,
            Some(channel),
        ),
    ];
    for (kind, class, object) in extra {
        fields.push(field(kind, class, blueprint, object, None));
    }
    layout(blueprint, 3404, local_index, fields)
}
/// The speed run's countdown hold: `speedruncountdownstateprefab`'s
/// `ControlAiInGameModeState` with its scripted-input command (throttle,
/// brake and handbrake 1, steering 0) on `state`.
fn held(mut lifecycle: Lifecycle, state: usize) -> Lifecycle {
    use nfs_content::events::lifecycle::{
        Endpoint,
        bindings::ai::{Command, Control},
    };
    let identity = |index| nfs_content::scoring::events::Identity {
        asset: "gameplay/activities/speedruncountdownstateprefab".into(),
        index,
        instances: vec![],
    };
    let property = |port| nfs_content::scoring::participant_properties::Property {
        channel: "gameplay/aimanagerschannel".into(),
        port,
    };
    lifecycle.bindings.ai_controls.push(Control {
        identity: identity(1),
        context_hash: 1,
        one_by_one: false,
        apply_existing: true,
        states: vec![Endpoint {
            serializer: state,
            port: 0,
        }],
        commands: vec![identity(10)],
        command_manager: property(1),
        actor_manager: property(2),
        game_mode: None,
    });
    lifecycle.bindings.ai_commands.insert(
        identity(10),
        Command::ScriptedInput {
            controls: [1f32, 1., 1., 0.].map(f32::to_bits),
            use_nos: false,
        },
    );
    lifecycle
}
/// The constructed speed run's DNF time-out.
pub(crate) const TIMEOUT: Option<f32> = Some(60.);

fn lifecycle(initial: usize, final_state: usize, root: usize) -> Lifecycle {
    Lifecycle {
        imports: BTreeMap::new(),
        bindings: Default::default(),
        initial,
        final_state,
        root_state: Some(root),
        states: vec![],
        transitions: vec![],
        registered_states: vec![],
        registered_transitions: vec![],
    }
}

/// The installed speed run's shape (`speedrungamemode`): root, countdown,
/// waypoints, outro, disqualified, result reporting, final and root
/// states, the route provider and a channel; its countdown, main, outro
/// and disqualified state logics, the instance's launch and done-set logics
/// and the mode's leave logic (constructed).
pub(crate) fn speed_run_mode(key: u32, at: Place) -> ActivityMode {
    let gm_asset = "gameplay/activities/speedrungamemode";
    let state = |asset: &str, class: &str, kind| field(kind, class, asset, 3, None);
    let mut fields = vec![
        field(Kind::GameModeRoot, "GameModeEntityData", gm_asset, 6, None),
        state(
            "gameplay/activities/speedruncountdownstateprefab",
            "GameModeStateEntityData",
            Kind::RpcReferences,
        ),
        state(
            "gameplay/gamemodes/waypointgamemodestateprefab",
            "WaypointsGameModeStateEntityData",
            Kind::WaypointsState,
        ),
        state(
            "gameplay/activities/speedrunoutrostateprefab",
            "GameModeStateEntityData",
            Kind::RpcReferences,
        ),
        state(
            "gameplay/activities/disqualifiedstateprefab",
            "GameModeStateEntityData",
            Kind::RpcReferences,
        ),
        state(
            "gameplay/gamemodes/states/resultreportingstate",
            "GameModeStateEntityData",
            Kind::RpcReferences,
        ),
        state(
            "gameplay/gamemodes/gamemodefinalstateprefab",
            "SimpleGameModeStateEntityData",
            Kind::RpcReferences,
        ),
        field(
            Kind::RpcReferences,
            "GameModeStateEntityData",
            gm_asset,
            17,
            None,
        ),
        field(
            Kind::WaypointList,
            "ChannelWaypointListProviderEntityData",
            gm_asset,
            10,
            None,
        ),
        field(
            Kind::RpcReference,
            "LinkedSchematicChannelReferenceEntityData",
            gm_asset,
            23,
            Some(Binding::Scene {
                content_key: at.scene,
                serializer: at.channel,
            }),
        ),
    ];
    // A channel of the mode its logics bind to, the waypoints state's DNF
    // transition and the leaving prefab's DNF-triggered transition.
    fields.push(field(
        Kind::Rpc,
        "LinkedSchematicChannelEntityData",
        gm_asset,
        30,
        None,
    ));
    fields.push(field(
        Kind::DnfTransition,
        "DNFGameModeStateTransitionEntityData",
        "gameplay/gamemodes/waypointgamemodestateprefab",
        8,
        None,
    ));
    fields.push(field(
        Kind::Rpc,
        "DNFTriggeredGameModeStateTransitionEntityData",
        "gameplay/gamemodes/controlgamemodeleavingallowedstates",
        10,
        None,
    ));
    let channel = Binding::GameMode { serializer: 10 };
    let scene_channel = Binding::Scene {
        content_key: at.scene,
        serializer: at.channel,
    };
    let collision = (Kind::RpcBool, "RaceVehicleCollisionQueryEntityData", 39);
    let logics = vec![
        ModeLogic {
            layout: logic(
                SPEED_RUN_LAUNCH,
                5,
                scene_channel,
                vec![(Kind::BoolProperty, "SyncedBoolEntityData", 2)],
            ),
            owner: LogicOwner::Scene,
            sets: vec![],
            screenshot: vec![],
        },
        ModeLogic {
            layout: logic(
                "gameplay/activities/removeparticipantwhenexitingvolumelogic",
                6,
                scene_channel,
                vec![],
            ),
            owner: LogicOwner::Scene,
            sets: vec![],
            screenshot: vec![],
        },
        ModeLogic {
            layout: logic(SPEED_RUN_COUNTDOWN, 9, channel, vec![]),
            owner: LogicOwner::State(1),
            sets: vec![],
            screenshot: vec![],
        },
        ModeLogic {
            layout: logic(
                SPEED_RUN_MAIN,
                0,
                channel,
                vec![
                    collision,
                    (Kind::FloatProperty, "SyncedFloatEntityData", 3),
                    (Kind::BoolProperty, "SyncedBoolEntityData", 1),
                ],
            ),
            owner: LogicOwner::State(2),
            sets: vec![],
            screenshot: vec![],
        },
        ModeLogic {
            layout: logic("gameplay/gamemodes/leaveeventlogic", 10, channel, vec![]),
            owner: LogicOwner::GameMode,
            sets: vec![],
            screenshot: vec![],
        },
        ModeLogic {
            layout: logic(
                SPEED_RUN_OUTRO,
                4,
                channel,
                vec![
                    (Kind::I32Property, "SyncedIntEntityData", 2),
                    (Kind::I32Property, "SyncedIntEntityData", 4),
                    (Kind::I32Property, "SyncedIntEntityData", 5),
                    (Kind::BoolProperty, "SyncedBoolEntityData", 3),
                    (Kind::BoolProperty, "SyncedBoolEntityData", 7),
                    (Kind::BoolProperty, "SyncedBoolEntityData", 6),
                ],
            ),
            owner: LogicOwner::State(3),
            sets: vec![],
            screenshot: vec![RemoteEvent {
                entity: 1,
                index: 22,
            }],
        },
        ModeLogic {
            layout: logic(
                DISQUALIFIED,
                2,
                channel,
                vec![(Kind::I32Property, "SyncedIntEntityData", 1)],
            ),
            owner: LogicOwner::State(4),
            sets: vec![],
            screenshot: vec![],
        },
        ModeLogic {
            layout: logic("gameplay/gamemodes/restarteventlogic", 8, channel, vec![]),
            owner: LogicOwner::GameMode,
            sets: vec![],
            screenshot: vec![],
        },
        ModeLogic {
            layout: logic(
                "gameplay/activities/activityscreenshotlogic",
                3,
                scene_channel,
                vec![],
            ),
            owner: LogicOwner::Scene,
            sets: vec![],
            screenshot: vec![],
        },
    ];
    let gm = layout(gm_asset, 3399, 0, fields);
    ActivityMode {
        key,
        scene: "constructed/d2_speedruns".into(),
        scene_content_key: at.scene,
        launcher: at.launcher,
        game_mode: GameMode {
            lifecycle: held(lifecycle(1, 6, 7), 1),
            recovery: None,
            layout: gm,
            root_bindings: at.managers.map(|s| (at.manager_scene, s)),
            checkpoints: at.route.iter().map(|&s| (at.scene, s)).collect(),
            points: vec![],
            checkpoint_points: vec![],
            drift: None,
            pacing: None,
            standings_interval: None,
            laps: 1,
            event_time: None,
            target_time: None,
            target_score: None,
            score_links: Default::default(),
        },
        roles: Roles {
            countdown: Some(1),
            main: 2,
            outro: 3,
            disqualified: 4,
            reporting: 5,
            final_state: 6,
            root: 7,
            dnf: Some(11),
            dnf_triggered: Some(12),
        },
        started: vec![RemoteEvent {
            entity: 1,
            index: 2,
        }],
        dnf_timeout: TIMEOUT,
        logics,
    }
}

/// The installed drift corner's shape (`driftcornergamemode`): final,
/// main, root, reporting, outro and disqualified states and a channel; its
/// main, outro and disqualified logics, the instance's launch, done-set,
/// gate and armed-set logics and the mode's leave logic (constructed).
pub(crate) fn drift_corner_mode(key: u32, at: Place) -> ActivityMode {
    let gm_asset = "gameplay/activities/driftcornergamemode";
    let state = |asset: &str, class: &str| field(Kind::RpcReferences, class, asset, 3, None);
    let fields = vec![
        field(Kind::GameModeRoot, "GameModeEntityData", gm_asset, 6, None),
        state(
            "gameplay/gamemodes/gamemodefinalstateprefab",
            "SimpleGameModeStateEntityData",
        ),
        state(
            "gameplay/activities/driftcornermainstateprefab",
            "GameModeStateEntityData",
        ),
        field(
            Kind::RpcReferences,
            "GameModeStateEntityData",
            gm_asset,
            17,
            None,
        ),
        state(
            "gameplay/gamemodes/states/resultreportingstate",
            "GameModeStateEntityData",
        ),
        state(
            "gameplay/activities/driftcorneroutrostateprefab",
            "GameModeStateEntityData",
        ),
        state(
            "gameplay/activities/disqualifiedstateprefab",
            "GameModeStateEntityData",
        ),
        field(
            Kind::Rpc,
            "LinkedSchematicChannelEntityData",
            gm_asset,
            30,
            None,
        ),
        field(
            Kind::Rpc,
            "DNFTriggeredGameModeStateTransitionEntityData",
            "gameplay/gamemodes/controlgamemodeleavingallowedstates",
            10,
            None,
        ),
    ];
    let channel = Binding::GameMode { serializer: 7 };
    let scene_channel = Binding::Scene {
        content_key: at.scene,
        serializer: at.channel,
    };
    let scene = |blueprint: &str, local_index| ModeLogic {
        layout: logic(blueprint, local_index, scene_channel, vec![]),
        owner: LogicOwner::Scene,
        sets: vec![],
        screenshot: vec![],
    };
    let logics = vec![
        scene(DRIFT_CORNER_LAUNCH, 0),
        scene(
            "gameplay/activities/removeparticipantwhenexitingvolumelogic",
            8,
        ),
        scene("gameplay/activities/addparticipanttosetlogic", 5),
        scene(nfs_content::events::activities::DRIFT_CORNER_TIMEOUT, 4),
        ModeLogic {
            layout: {
                let mut layout = logic(
                    DRIFT_CORNER_MAIN,
                    1,
                    channel,
                    vec![
                        (Kind::RpcBool, "RaceVehicleCollisionQueryEntityData", 11),
                        (Kind::BoolProperty, "SyncedBoolEntityData", 1),
                        (Kind::I32Property, "SyncedIntEntityData", 4),
                        (Kind::I32Property, "SyncedIntEntityData", 3),
                        (Kind::BoolProperty, "SyncedBoolEntityData", 5),
                    ],
                );
                // The query and its flag are declared by the collisions
                // sub-prefab, as in the installed layout.
                for field in &mut layout.fields[2..4] {
                    field.asset = "gameplay/scoring/driftscorecollisionslogicprefab".into();
                }
                layout
            },
            owner: LogicOwner::State(2),
            sets: vec![],
            screenshot: vec![],
        },
        ModeLogic {
            layout: logic("gameplay/gamemodes/leaveeventlogic", 10, channel, vec![]),
            owner: LogicOwner::GameMode,
            sets: vec![],
            screenshot: vec![],
        },
        ModeLogic {
            layout: logic(
                DRIFT_CORNER_OUTRO,
                7,
                channel,
                vec![
                    (Kind::I32Property, "SyncedIntEntityData", 5),
                    (Kind::I32Property, "SyncedIntEntityData", 4),
                    (Kind::BoolProperty, "SyncedBoolEntityData", 2),
                    (Kind::I32Property, "SyncedIntEntityData", 7),
                    (Kind::BoolProperty, "SyncedBoolEntityData", 6),
                    (Kind::BoolProperty, "SyncedBoolEntityData", 3),
                ],
            ),
            owner: LogicOwner::State(5),
            sets: vec![],
            screenshot: vec![RemoteEvent {
                entity: 1,
                index: 21,
            }],
        },
        ModeLogic {
            layout: logic(
                DISQUALIFIED,
                3,
                channel,
                vec![(Kind::I32Property, "SyncedIntEntityData", 1)],
            ),
            owner: LogicOwner::State(6),
            sets: vec![],
            screenshot: vec![],
        },
    ];
    ActivityMode {
        key,
        scene: "constructed/d2_driftcorners".into(),
        scene_content_key: at.scene,
        launcher: at.launcher,
        game_mode: GameMode {
            lifecycle: lifecycle(2, 1, 3),
            recovery: None,
            layout: layout(gm_asset, 3399, 0, fields),
            root_bindings: at.managers.map(|s| (at.manager_scene, s)),
            checkpoints: vec![],
            points: vec![],
            checkpoint_points: vec![],
            drift: None,
            pacing: None,
            standings_interval: None,
            laps: 1,
            event_time: None,
            target_time: None,
            target_score: None,
            score_links: Default::default(),
        },
        roles: Roles {
            countdown: None,
            main: 2,
            outro: 5,
            disqualified: 6,
            reporting: 4,
            final_state: 1,
            root: 3,
            dnf: None,
            dnf_triggered: Some(8),
        },
        started: vec![RemoteEvent {
            entity: 1,
            index: 2,
        }],
        dnf_timeout: None,
        logics,
    }
}

fn initial(creation: &Creation) -> &[Initial] {
    creation.body.initial.as_deref().unwrap()
}
fn property(creation: &Creation, index: usize) -> Initial {
    initial(creation)[index].clone()
}

#[test]
fn the_game_mode_starts_its_participant_in_the_initial_state_on_its_route() {
    let modes = Modes::new(vec![speed_run_mode(11, RACE_PLACE)]).unwrap();
    let (mut players, _, participant) = crate::event_logic::tests::world();
    let world = players.objects();
    let creation = modes.game_mode(11, world, participant, 812.5).unwrap();
    assert_eq!(creation.prefix.blueprint, world.scene(GAMEPLAY).unwrap());
    assert_eq!(creation.prefix.sub_id, 3);
    assert_eq!(
        creation.prefix.asset,
        Asset {
            bundle: 7,
            type_id: 3399,
            local_index: 0
        }
    );
    let fields = initial(&creation);
    let Initial::GameModeRoot(root) = &fields[0] else {
        panic!("root")
    };
    assert_eq!(f64::from_bits(root.start), 812.5);
    assert_eq!(root.participants, vec![participant]);
    for (slot, serializer) in [1, 2, 3].into_iter().enumerate() {
        assert_eq!(
            root.bindings[slot],
            world.scene_endpoint(GAMEPLAY, serializer).unwrap()
        );
    }
    // The countdown state holds the participant; the others start empty.
    for (index, f) in fields.iter().enumerate() {
        if let Initial::RpcReferences { references, .. } = f {
            assert_eq!(references.is_empty(), index != 1, "state {index}");
        }
    }
    let route: Vec<_> = [6, 7]
        .into_iter()
        .map(|s| world.scene_endpoint(RACE, s).unwrap())
        .collect();
    assert!(fields.iter().any(
        |f| matches!(f, Initial::WaypointList { laps: 1, waypoints, .. } if *waypoints == route)
    ));
    let gm = players
        .spawn_entities(vec![creation], modes.creation_content())
        .unwrap()
        .remove(0)
        .id;
    let world = players.objects();
    // The launcher learns the game mode; state calls address the states.
    let launch = modes.launcher_call(11, world, gm).unwrap();
    assert_eq!(
        (
            launch.target,
            launch.selector,
            launch.method,
            launch.reference
        ),
        (
            world.scene(RACE).unwrap(),
            world.scene_endpoint(RACE, 3).unwrap().1,
            4,
            Some(gm)
        )
    );
    for (role, selector) in [
        (Role::Root, 0),
        (Role::Countdown, 1),
        (Role::Main, 2),
        (Role::Outro, 3),
        (Role::Final, 6),
        (Role::RootState, 7),
    ] {
        let call = modes
            .state_call(11, world, gm, role, 0, Some(participant), Arguments::None)
            .unwrap();
        assert_eq!((call.target, call.selector), (gm, selector), "{role:?}");
    }
    // Fires: the root's OnStarted row and an outro's screenshot row.
    assert_eq!(
        modes.started(11, gm),
        [Fire {
            events: nfs_world::logic::Events::one(2),
            player: None,
            target: EntityRef {
                ghost: gm,
                entity: 1
            }
        }]
    );
    assert_eq!(modes.screenshot(11, 5, 40)[0].event(), 22);
    assert!(modes.screenshot(11, 3, 40).is_empty());
    assert!(modes.game_mode(12, world, participant, 1.).is_err());
}

#[test]
fn logics_bind_their_owner_and_present_only_host_values() {
    let modes = Modes::new(vec![speed_run_mode(11, RACE_PLACE)]).unwrap();
    let (mut players, _, participant) = crate::event_logic::tests::world();
    let creation = modes
        .game_mode(11, players.objects(), participant, 1.)
        .unwrap();
    let gm = players
        .spawn_entities(vec![creation], modes.creation_content())
        .unwrap()
        .remove(0)
        .id;
    let world = players.objects();
    // The launch logic: owned by the activity scene, its flag from the host.
    let facts = Facts {
        wrong_direction: true,
        ..Facts::default()
    };
    let launch = modes
        .logic(11, 0, world, participant, None, &facts)
        .unwrap();
    assert_eq!(launch.prefix.blueprint, world.scene(RACE).unwrap());
    assert_eq!(property(&launch, 2), Initial::BoolProperty(Some(true)));
    // The main logic: bound to the game mode's channel, querying, with the
    // target and collected flag of the run.
    let facts = Facts {
        collected: true,
        target: Some(Target::SpeedRun {
            seconds: 28.,
            ms: 28_000,
        }),
        ..Facts::default()
    };
    let main = modes
        .logic(11, 3, world, participant, Some(gm), &facts)
        .unwrap();
    assert_eq!(main.prefix.blueprint, gm);
    let Initial::RpcReference {
        reference,
        target_selector,
        ..
    } = property(&main, 1)
    else {
        panic!("channel")
    };
    assert_eq!((reference, target_selector), (gm, 10));
    assert!(matches!(
        property(&main, 2),
        Initial::RpcBool { value: true, .. }
    ));
    assert_eq!(
        property(&main, 3),
        Initial::FloatProperty(Some(28f32.to_bits()))
    );
    assert_eq!(property(&main, 4), Initial::BoolProperty(Some(true)));
    assert!(
        modes
            .logic(11, 3, world, participant, None, &facts)
            .is_err()
    );
    // The outro: time, event REP, target, passed, collected and best.
    let passed = Facts {
        target: facts.target,
        record: Some(Record::SpeedRun { time_ms: 22_600 }),
        passed: Some(true),
        new_best: None,
        event_rep: 500,
        ..Facts::default()
    };
    let outro = modes
        .logic(11, 5, world, participant, Some(gm), &passed)
        .unwrap();
    assert_eq!(
        initial(&outro)[2..],
        [
            Initial::I32Property(Some(22_600)),
            Initial::I32Property(Some(500)),
            Initial::I32Property(Some(28_000)),
            Initial::BoolProperty(Some(true)),
            Initial::BoolProperty(Some(false)),
            // A best flag the facts leave unset is sent absent (the
            // listener always sets it at the outro, `activity_modes::facts`).
            Initial::BoolProperty(None),
        ]
    );
    let missed = Facts {
        passed: Some(false),
        new_best: Some(false),
        ..passed
    };
    let outro = modes
        .logic(11, 5, world, participant, Some(gm), &missed)
        .unwrap();
    assert_eq!(property(&outro, 3), Initial::I32Property(Some(0)));
    assert_eq!(property(&outro, 7), Initial::BoolProperty(Some(false)));
    // The disqualified logic's reason comes from the run's family: without
    // one it is absent.
    let disqualified = modes
        .logic(11, 6, world, participant, Some(gm), &Facts::default())
        .unwrap();
    assert_eq!(property(&disqualified, 2), Initial::I32Property(None));
    // Live updates carry only fields with a source.
    assert_eq!(
        modes.values(11, 0, &Facts::default()),
        [(2, Value::Bool(false))]
    );
    assert!(modes.values(11, 6, &Facts::default()).is_empty());
    assert_eq!(modes.collision_query(11, 3), Some(2));
    assert_eq!(modes.collision_query(11, 5), None);
}

#[test]
fn a_drift_corner_presents_its_chain_target_and_banked_result() {
    let modes = Modes::new(vec![drift_corner_mode(21, RACE_PLACE)]).unwrap();
    let (mut players, _, participant) = crate::event_logic::tests::world();
    let creation = modes
        .game_mode(21, players.objects(), participant, 1.)
        .unwrap();
    // The main state is the initial one: the participant starts in it.
    assert!(matches!(
        &initial(&creation)[2],
        Initial::RpcReferences { references, .. } if *references == vec![participant]
    ));
    let gm = players
        .spawn_entities(vec![creation], modes.creation_content())
        .unwrap()
        .remove(0)
        .id;
    let world = players.objects();
    let facts = Facts {
        collected: false,
        target: Some(Target::DriftCorner { score: 3_000 }),
        chain: 1_800,
        ..Facts::default()
    };
    let main = modes
        .logic(21, 4, world, participant, Some(gm), &facts)
        .unwrap();
    // Created querying (E1285: `RpcBool true` on all seven drift main
    // logics), the collisions prefab's flag false, then the chain, the
    // target and the collected flag.
    assert!(matches!(
        property(&main, 2),
        Initial::RpcBool { value: true, .. }
    ));
    assert_eq!(
        initial(&main)[3..],
        [
            Initial::BoolProperty(Some(false)),
            Initial::I32Property(Some(1_800)),
            Initial::I32Property(Some(3_000)),
            Initial::BoolProperty(Some(false)),
        ]
    );
    assert_eq!(modes.collision_query(21, 4), Some(2));
    let outro = Facts {
        record: Some(Record::DriftCorner { score: 3_400 }),
        passed: Some(true),
        new_best: Some(true),
        event_rep: 500,
        ..facts
    };
    let created = modes
        .logic(21, 6, world, participant, Some(gm), &outro)
        .unwrap();
    assert_eq!(
        initial(&created)[2..],
        [
            Initial::I32Property(Some(3_400)),
            Initial::I32Property(Some(500)),
            Initial::BoolProperty(Some(true)),
            Initial::I32Property(Some(3_000)),
            Initial::BoolProperty(Some(true)),
            Initial::BoolProperty(Some(false)),
        ]
    );
    assert_eq!(
        modes.scene_logic(21, nfs_content::events::activities::DRIFT_CORNER_TIMEOUT),
        Some(3)
    );
    assert_eq!(modes.owned(21, LogicOwner::State(2)), [4]);
}

/// The disqualified logic's SyncedInt is the reason the family's main state
/// set: 0 for a speed run (`ID_HUD_RUN_FAILED`), 1 for a drift corner
/// (`ID_HUD_CORNER_FAILED`; E1285 DC-d and DC-f created it with 1).
#[test]
fn disqualified_failed_kind_per_family() {
    use nfs_content::events::activities::Family;
    // The two constructed families on separate bundles (their local indices
    // overlap).
    let mut corner = drift_corner_mode(21, RACE_PLACE);
    for layout in std::iter::once(&mut corner.game_mode.layout)
        .chain(corner.logics.iter_mut().map(|l| &mut l.layout))
    {
        layout.asset.bundle = 8;
    }
    let modes = Modes::new(vec![speed_run_mode(11, RACE_PLACE), corner]).unwrap();
    let (mut players, _, participant) = crate::event_logic::tests::world();
    for (key, index, family, kind) in [
        (11, 6, Family::SpeedRun, 0),
        (21, 7, Family::DriftCorner, 1),
    ] {
        assert_eq!(
            modes.layout(key, index).unwrap().blueprint,
            nfs_content::events::activities::DISQUALIFIED
        );
        let creation = modes
            .game_mode(key, players.objects(), participant, 1.)
            .unwrap();
        let gm = players
            .spawn_entities(vec![creation], modes.creation_content())
            .unwrap()
            .remove(0)
            .id;
        let facts = Facts {
            family: Some(family),
            ..Facts::default()
        };
        let disqualified = modes
            .logic(key, index, players.objects(), participant, Some(gm), &facts)
            .unwrap();
        assert_eq!(property(&disqualified, 2), Initial::I32Property(Some(kind)));
        assert_eq!(modes.values(key, index, &facts), [(2, Value::Int(kind))]);
    }
}

#[test]
fn modes_refuse_conflicting_registries_and_unaddressable_roles() {
    let mut other = drift_corner_mode(21, RACE_PLACE);
    other.game_mode.layout.catalog = vec![(3399, 2)];
    assert!(Modes::new(vec![speed_run_mode(11, RACE_PLACE), other]).is_err());
    // A role on a property serializer cannot be called.
    let mut wrong = speed_run_mode(11, RACE_PLACE);
    wrong.game_mode.layout.fields[5].kind = Kind::I32Property;
    wrong.roles.reporting = 5;
    assert!(Modes::new(vec![wrong]).is_err());
    let mut profile = speed_run_mode(11, RACE_PLACE);
    profile.logics[0].layout.asset = profile.logics[1].layout.asset;
    assert!(Modes::new(vec![profile]).is_err());
}
