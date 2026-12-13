// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Synthetic event content and world: layouts follow the shapes the installed event
//! resolves to (E996), with invented keys, indices and assets; no captured values.
use super::*;
use nfs_content::events::{GameMode, Goto, Rewards};
use nfs_world::{
    application::HOST_SELECTOR,
    replication::{
        Record,
        players::{Players, Request},
        sublevel::{Content as SceneContent, Kind as SceneKind, Profile, ordinary},
    },
};

pub(crate) const RACE: u32 = 900;
pub(crate) const GAMEPLAY: u32 = 901;
pub(crate) const EVENTS: u32 = 902;
pub(crate) const PERSONA: u64 = 77;

#[test]
fn playable_sprints_keep_start_eligibility_separate_from_map_visibility() {
    use nfs_content::events::discovery::{Endpoint, Entry};
    let entry = Entry {
        id: "constructed/sprint_second".into(),
        scene: "constructed/second_scene".into(),
        game_mode: request::SPRINT_MODE.into(),
        volume: Endpoint {
            scene_key: RACE,
            serializer: 2,
        },
        notifications: vec![],
    };
    let request = request::sprint(&entry).unwrap();
    assert_eq!(request.game_mode_id, entry.id);
    assert_eq!(request.scene, entry.scene);
    assert_eq!(
        request.area_notifications,
        request::sprint_race_007().area_notifications
    );
    assert!(!request.area_notifications.is_empty());
    assert!(request.scene_notifications.is_empty());
}

#[test]
fn map_roster_shares_notifications_without_taking_active_event_ownership() {
    use nfs_content::events::discovery::{Endpoint, Entry};
    let endpoint = |serializer| Endpoint {
        scene_key: RACE,
        serializer,
    };
    let first = Entry {
        id: "first".into(),
        scene: "scene".into(),
        game_mode: "mode".into(),
        volume: endpoint(2),
        notifications: vec![endpoint(3), endpoint(5), endpoint(6)],
    };
    let second = Entry {
        id: "second".into(),
        notifications: vec![endpoint(6), endpoint(7)],
        ..first.clone()
    };
    let c = content().with_roster(&[first.clone(), second]).unwrap();
    assert_eq!(
        c.discovery_notifications(),
        &BTreeSet::from([endpoint(6), endpoint(7)])
    );
    assert!(content().with_roster(&[first.clone(), first]).is_err());
}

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
fn category_property() -> Property {
    Property {
        channel: "gameplay/scoring/eventresultsdrivingstylescorechannel".into(),
        port: 2_758_283_283,
    }
}
fn scene(serializer: usize) -> Option<Binding> {
    Some(Binding::Scene {
        content_key: RACE,
        serializer,
    })
}
fn layout(name: &str, local_index: u16, sub_id: u32, fields: Vec<Field>) -> Layout {
    Layout {
        blueprint: name.into(),
        asset: Asset {
            bundle: 4,
            type_id: 10,
            local_index,
        },
        catalog: vec![(10, 40)],
        bus_count: 1,
        sub_id,
        occurrence: 0,
        fields,
    }
}
fn logic(name: &str, local_index: u16, sub_id: u32, extra: Vec<Field>) -> Layout {
    let mut fields = vec![
        field(Kind::Root, "ParticipantLogicEntityData", name, 0, None),
        field(
            Kind::RpcReference,
            "LinkedSchematicChannelReferenceEntityData",
            name,
            1,
            scene(9),
        ),
    ];
    fields.extend(extra);
    layout(name, local_index, sub_id, fields)
}

/// The game mode: root, a channel, every lifecycle state, both sequence
/// spawners, the route provider, the GUID listener and the outro provider.
fn game_mode() -> Layout {
    let mut fields = vec![
        field(
            Kind::GameModeRoot,
            "GameModeEntityData",
            "gameplay/gamemodes/racegamemode",
            4,
            None,
        ),
        field(
            Kind::RpcReference,
            "LinkedSchematicChannelReferenceEntityData",
            "gameplay/gamemodes/racegamemode",
            5,
            scene(8),
        ),
    ];
    for (state, asset, class) in RACE_STATES {
        let kind = match state {
            State::Countdown => Kind::CountdownState,
            State::Waypoints => Kind::WaypointsState,
            State::Dnf => Kind::DnfTransition,
            State::DnfTriggered | State::LocalPosition => Kind::Rpc,
            _ => Kind::RpcReferences,
        };
        fields.push(field(kind, class, asset, 1, None));
    }
    for asset in ["intro", "outro"] {
        fields.push(field(
            Kind::RpcReferences,
            "ParticipantSequenceSpawnerGameModeStateEntityData",
            asset,
            8,
            None,
        ));
    }
    fields.push(field(
        Kind::WaypointList,
        "ChannelWaypointListProviderEntityData",
        "gameplay/gamemodes/racegamemode",
        19,
        None,
    ));
    fields.push(field(
        Kind::RpcGuid,
        "DurangoEventListenerEntityData",
        "gameplay/gamemodes/racegamemode",
        22,
        None,
    ));
    fields.push(field(
        Kind::RpcEventOutroPlayers,
        "EventOutroPlayerProviderEntityData",
        "eventresultpresentationprefab",
        1,
        None,
    ));
    fields.push(field(
        Kind::RpcReferences,
        "WaitForAllAiToSpawnStateEntityData",
        "synthetic/ai-start",
        0,
        None,
    ));
    let mut l = layout("gameplay/gamemodes/racegamemode", 0, 2, fields);
    l.bus_count = 12;
    l
}
const INTRO_SPAWNER: usize = 2 + RACE_STATES.len();
pub(crate) const GOTO: Goto = Goto {
    point: [10.5, 2.0, -30.25],
    radius: 150.,
    speed_limit: 22.35,
};
/// The in-event flags: five free serializers of the three scenes.
pub(crate) const FLAGS: [(u32, usize); 5] = [
    (EVENTS, 2),
    (GAMEPLAY, 5),
    (RACE, 12),
    (EVENTS, 1),
    (GAMEPLAY, 3),
];
const OUTRO_SPAWNER: usize = INTRO_SPAWNER + 1;

/// The race state graph over the constructed layout: the shape the installed
/// sprint and circuit modes author (intro, countdown, waypoints, finish line
/// to the finish state, outro, result reporting, final; DNF to its state).
pub(crate) fn race_lifecycle(gm: &Layout) -> nfs_content::events::lifecycle::Lifecycle {
    use nfs_content::events::lifecycle::{
        Endpoint, Lifecycle, State as Authored, StateConfiguration, StateKind, Transition,
        TransitionConfiguration, TransitionKind,
    };
    let at = |state: State| {
        2 + RACE_STATES
            .iter()
            .position(|(s, _, _)| *s == state)
            .unwrap()
    };
    let waiting = gm
        .fields
        .iter()
        .position(|f| f.class == "WaitForAllAiToSpawnStateEntityData")
        .unwrap();
    let state = |serializer, kind| Authored {
        serializer,
        kind,
        configuration: StateConfiguration::Default,
        handles_marked_for_delete: false,
        send_rpc_to_client: true,
    };
    let end = |serializer| Endpoint {
        serializer,
        port: 0,
    };
    let mut next = 100;
    let mut transition = |kind, source: usize, target: usize, serializer: Option<usize>| {
        let serializer = serializer.unwrap_or_else(|| {
            next += 1;
            next
        });
        Transition {
            serializer,
            kind,
            sources: vec![end(source)],
            target: Some(end(target)),
            configuration: TransitionConfiguration::Default,
        }
    };
    let transitions = vec![
        transition(
            TransitionKind::Completed,
            waiting,
            at(State::AiSpawned),
            None,
        ),
        transition(
            TransitionKind::Completed,
            at(State::AiSpawned),
            INTRO_SPAWNER,
            None,
        ),
        transition(
            TransitionKind::Completed,
            INTRO_SPAWNER,
            at(State::Countdown),
            None,
        ),
        transition(
            TransitionKind::Completed,
            at(State::Countdown),
            at(State::Waypoints),
            None,
        ),
        transition(
            TransitionKind::FinishLine,
            at(State::Waypoints),
            at(State::Finish),
            None,
        ),
        transition(
            TransitionKind::Completed,
            at(State::Finish),
            OUTRO_SPAWNER,
            None,
        ),
        transition(
            TransitionKind::Completed,
            OUTRO_SPAWNER,
            at(State::ResultReporting),
            None,
        ),
        transition(
            TransitionKind::Completed,
            at(State::ResultReporting),
            at(State::Final),
            None,
        ),
        transition(
            TransitionKind::Completed,
            at(State::Final),
            at(State::Main),
            None,
        ),
        transition(
            TransitionKind::Dnf,
            at(State::Waypoints),
            at(State::DnfState),
            Some(at(State::Dnf)),
        ),
        transition(
            TransitionKind::DnfTriggered,
            at(State::Waypoints),
            at(State::DnfState),
            Some(at(State::DnfTriggered)),
        ),
        transition(
            TransitionKind::Completed,
            at(State::DnfState),
            at(State::Final),
            None,
        ),
    ];
    Lifecycle {
        imports: BTreeMap::new(),
        bindings: Default::default(),
        initial: gm.fields.len() - 1,
        final_state: at(State::Final),
        root_state: Some(at(State::Main)),
        states: vec![
            state(at(State::Main), StateKind::GameMode),
            state(at(State::Final), StateKind::Simple),
            // Every installed event authors a zero-second countdown (E1288).
            Authored {
                configuration: StateConfiguration::Countdown {
                    sequence: ("gameplay/sequences/sequenceids/countdown".into(), 0),
                    seconds: 0.,
                },
                ..state(at(State::Countdown), StateKind::Countdown)
            },
            state(at(State::Waypoints), StateKind::Waypoints),
            state(at(State::ResultReporting), StateKind::GameMode),
            state(at(State::Finish), StateKind::GameMode),
            state(at(State::DnfState), StateKind::GameMode),
            state(at(State::AiSpawned), StateKind::GameMode),
            state(INTRO_SPAWNER, StateKind::Sequence),
            state(OUTRO_SPAWNER, StateKind::Sequence),
            state(waiting, StateKind::WaitForAi),
        ],
        transitions,
        registered_states: vec![],
        registered_transitions: vec![],
    }
}

pub(crate) fn event() -> Event {
    let gm = game_mode();
    let names = [
        request::SOUND,
        request::INTRO,
        request::TELEMETRY,
        request::RESTART,
        request::LEAVE,
        request::RESULT_TRACKING,
        request::ONGOING_SCORE,
        request::ADD_SET,
        request::ADD_SET,
    ];
    let mut game_mode_logics: Vec<Layout> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let mut l = logic(name, 10 + i as u16, i as u32 + 2, vec![]);
            l.fields[1].binding = Some(Binding::GameMode { serializer: 1 });
            l
        })
        .collect();
    let restart = game_mode_logics
        .iter_mut()
        .find(|logic| logic.blueprint == request::RESTART)
        .unwrap();
    restart.fields.push(field(
        Kind::BoolProperty,
        "SyncedBoolEntityData",
        request::RESTART,
        1,
        None,
    ));
    game_mode_logics[8].occurrence = 1;
    let mut driving = logic(
        request::DRIVING_STYLE,
        20,
        2,
        vec![
            field(
                Kind::RpcBool,
                "RaceVehicleCollisionQueryEntityData",
                "d",
                2,
                None,
            ),
            field(
                Kind::RpcBool,
                "RaceVehicleCollisionQueryEntityData",
                "d",
                3,
                None,
            ),
            field(Kind::FloatProperty, "SyncedFloatEntityData", "d", 4, None),
            field(
                Kind::RpcBool,
                "RaceVehicleCollisionQueryEntityData",
                "d",
                5,
                None,
            ),
        ],
    );
    driving.fields[1].binding = Some(Binding::GameMode { serializer: 1 });
    game_mode_logics.push(driving);
    game_mode_logics.push(logic(
        request::AWARDS,
        21,
        2,
        vec![field(
            Kind::I32Property,
            "SyncedIntEntityData",
            "a",
            2,
            None,
        )],
    ));
    game_mode_logics.push(logic(
        request::OUTRO,
        22,
        7,
        vec![
            Field {
                mirrors: Some(category_property()),
                ..field(
                    Kind::I32Property,
                    "SyncedIntEntityData",
                    "gameplay/scoring/eventresultscorelogic",
                    7,
                    None,
                )
            },
            field(
                Kind::I32Property,
                "SyncedIntEntityData",
                "gameplay/scoring/eventresultscorelogic",
                4,
                None,
            ),
            field(
                Kind::FloatProperty,
                "SyncedFloatEntityData",
                "gameplay/scoring/eventresultscorelogic",
                9,
                None,
            ),
            field(
                Kind::I32Property,
                "SyncedIntEntityData",
                "gameplay/scoring/raceeventoutrologic",
                9,
                None,
            ),
            field(
                Kind::I32Property,
                "SyncedIntEntityData",
                "gameplay/scoring/raceeventoutrologic",
                6,
                None,
            ),
            field(
                Kind::I32Property,
                "SyncedIntEntityData",
                "gameplay/scoring/speedlistcashrewardsprefab",
                2,
                None,
            ),
            field(
                Kind::I32Property,
                "SyncedIntEntityData",
                "gameplay/progression/groupplaybonuslogic",
                3,
                None,
            ),
            field(
                Kind::I32Property,
                "SyncedIntEntityData",
                "unlisted",
                1,
                None,
            ),
        ],
    ));
    let start_logics = vec![
        logic(
            request::START_AREA,
            1,
            12,
            vec![field(
                Kind::BoolProperty,
                "SyncedBoolEntityData",
                "s",
                2,
                None,
            )],
        ),
        logic(request::SHOW_START, 2, 12, vec![]),
        logic(
            request::SHOW_PARTICIPANTS,
            3,
            12,
            vec![field(
                Kind::I32Property,
                "SyncedIntEntityData",
                "s",
                2,
                None,
            )],
        ),
        logic(request::EXTERNAL_FILTER, 4, 12, vec![]),
        logic(request::STARTING, 5, 12, vec![]),
        logic(request::LOGIC_TELEMETRY, 6, 13, vec![]),
    ];
    let mut linked = logic(request::EXTERNAL_FILTER, 4, 9, vec![]);
    linked.fields[1].binding = scene(10);
    let sequence = |name: &str, local_index: u16, fields: Vec<Field>, spawner: Option<usize>| {
        nfs_content::events::Sequence {
            layout: layout(name, local_index, 2, fields),
            manager: (GAMEPLAY, 4),
            spawner,
            goto: (name == request::INTRO_SEQUENCE).then_some(GOTO),
            wander: None,
            scripted: None,
        }
    };
    let root = || {
        field(
            Kind::SequenceRoot,
            "ParticipantStateSequenceEntityData",
            "q",
            0,
            None,
        )
    };
    let sequences = vec![
        sequence(
            request::INTRO_SEQUENCE,
            30,
            vec![
                root(),
                field(
                    Kind::RpcOptionalReference,
                    "ParticipantProviderEntityData",
                    "q",
                    1,
                    None,
                ),
                field(
                    Kind::RpcReference,
                    "LinkedSchematicChannelReferenceEntityData",
                    "q",
                    2,
                    Some(Binding::GameMode { serializer: 1 }),
                ),
                field(
                    Kind::RpcReferences,
                    "ParticipantStateEntityData",
                    "q",
                    3,
                    None,
                ),
            ],
            Some(INTRO_SPAWNER),
        ),
        sequence(request::COUNTDOWN_SEQUENCE, 31, vec![root()], None),
        sequence(
            request::OUTRO_SEQUENCE,
            32,
            vec![
                root(),
                field(
                    Kind::RpcOptionalReference,
                    "ParticipantProviderEntityData",
                    "q",
                    1,
                    None,
                ),
                field(
                    Kind::RpcReference,
                    "LinkedSchematicChannelReferenceEntityData",
                    "q",
                    2,
                    scene(11),
                ),
                field(
                    Kind::RpcReferences,
                    "ParticipantStateEntityData",
                    "q",
                    3,
                    None,
                ),
            ],
            Some(OUTRO_SPAWNER),
        ),
    ];
    let scene_logic = |name: &str, local_index: u16| {
        let mut l = logic(name, local_index, 1, vec![]);
        l.asset.bundle = 5;
        l.catalog = vec![(10, 2)];
        l.fields[1].binding = Some(Binding::Scene {
            content_key: EVENTS,
            serializer: 1,
        });
        SceneLogic {
            scene_content_key: EVENTS,
            layout: l,
        }
    };
    Event {
        ai: Default::default(),
        invitations: nfs_content::events::Invitations {
            scene_content_key: EVENTS,
            serializer: 3,
            count_above: 1,
        },
        restart: None,
        scene: "race".into(),
        scene_content_key: RACE,
        game_mode_id: "gameplay/gamemodes/sprint_race_007".into(),
        categories: Default::default(),
        launcher: 1,
        start_volume: 2,
        rewards: Rewards {
            cash: 2000,
            rep: 9000,
        },
        award_values: BTreeMap::new(),
        placement_rewards: Some([
            Rewards {
                cash: 2000,
                rep: 9000,
            },
            Rewards {
                cash: 1000,
                rep: 7000,
            },
            Rewards {
                cash: 750,
                rep: 5000,
            },
            Rewards {
                cash: 500,
                rep: 1500,
            },
        ]),
        failed_cash: None,
        failed_rep: None,
        game_mode: GameMode {
            lifecycle: race_lifecycle(&gm),
            recovery: Some(nfs_world::crash::route::Config {
                time_before_corner: 2.,
                sharp_corner_degrees: 60.,
                distance_before_checkpoint: 1.,
                time_before_checkpoint: 0.5,
                min_speed: 10.,
                max_speed_percent: 0.75,
                max_delta_time: 2.,
            }),
            layout: gm,
            root_bindings: [(GAMEPLAY, 1), (GAMEPLAY, 2), (GAMEPLAY, 3)],
            checkpoints: vec![(RACE, 6), (RACE, 7)],
            points: vec![[10., 0., 0.], [20., 0., 0.]],
            checkpoint_points: vec![[10., 0., 0.], [20., 0., 0.]],
            drift: Some(false),
            pacing: None,
            standings_interval: Some(0.3),
            laps: 1,
            event_time: None,
            target_time: None,
            target_score: None,
            score_links: Default::default(),
        },
        start_logics,
        game_mode_logics,
        sequences,
        scene_logics: vec![
            scene_logic(request::IN_GAME_MODE, 1),
            scene_logic(request::COOLDOWN, 0),
        ],
        linked_logics: vec![linked],
        area_notifications: vec![3, 4],
        scene_notifications: vec![5],
        game_mode_notifications: FLAGS.to_vec(),
        dnf_timeout: 80.,
        pursuit_instance: None,
        instance_mode: None,
        drag: None,
    }
}

/// Constructed one-award graph, with an owned snapshot feeding its total,
/// synchronized presentation and Score node. No installed or captured data.
pub(crate) fn awards() -> nfs_content::events::awards::Content {
    use nfs_world::scoring::events::{Connection, Delivery, Endpoint};
    use nfs_world::scoring::{
        nodes,
        program::{Behavior, Identity, Keeper, Node, Program, Step},
        properties::{Definition, Kind as Type, Port},
        score, synced,
        value::Value,
    };
    let node = |i, behavior| Node {
        identity: Identity {
            asset: "test".into(),
            index: i,
            instances: vec![],
        },
        class: "Test".into(),
        created: true,
        events: true,
        properties: true,
        forward: None,
        defaults: vec![],
        behavior,
    };
    let port = |node, field| Port { node, field };
    let program = Program {
        nodes: vec![
            node(0, Behavior::Inert),
            node(
                1,
                Behavior::Snapshot(vec![(nodes::OUT, Value::Integer(1000))]),
            ),
            node(2, Behavior::Synced(synced::Kind::Integer)),
            node(3, Behavior::Inert),
            node(
                4,
                Behavior::ScoreContext {
                    participant_provider: 0,
                    keepers: vec![Keeper { node: 6, field: 7 }],
                },
            ),
            node(
                5,
                Behavior::Score {
                    default: 0,
                    context: 4,
                },
            ),
            node(6, Behavior::Inert),
        ],
        cells: vec![
            Definition {
                kind: Type::Integer,
                initial: None,
                ports: vec![
                    port(1, nodes::OUT),
                    port(2, synced::IN),
                    port(3, nodes::FLOAT_VALUE),
                    port(5, score::SCORE),
                ],
                listeners: vec![],
            },
            Definition {
                kind: Type::Integer,
                initial: None,
                ports: vec![port(2, synced::OUT)],
                listeners: vec![],
            },
        ],
        connections: vec![Connection {
            source: Endpoint {
                node: 0,
                event: 2_659_764_833,
            },
            target: Endpoint {
                node: 5,
                event: score::AWARD,
            },
            delivery: Delivery::Local,
        }],
        startup: vec![
            Step::Bind(1),
            Step::Bind(2),
            Step::Activate(2),
            Step::Activate(4),
        ],
        unmodeled: vec![],
    };
    nfs_content::events::awards::Content {
        program: std::sync::Arc::new(program),
        root: 0,
        total: 3,
        keeper: 7,
        reads: vec![],
        rankings: vec![],
        fields: vec![
            nfs_content::scoring::content::Field {
                node: 0,
                serializer: 0,
                kind: Kind::Root,
            },
            nfs_content::scoring::content::Field {
                node: 6,
                serializer: 1,
                kind: Kind::RpcReference,
            },
            nfs_content::scoring::content::Field {
                node: 2,
                serializer: 2,
                kind: Kind::I32Property,
            },
        ],
    }
}

/// Three scenes of RPC serializers after a no-op, and one owned participant.
pub(crate) fn add_scenes(players: &mut Players, first: u16) -> Vec<Record> {
    let kinds = |n| {
        let mut k = vec![SceneKind::Rpc; n];
        k[0] = SceneKind::Noop;
        k
    };
    let profiles = SceneContent::new(vec![
        (RACE, Profile::new(false, &kinds(13)).unwrap()),
        (GAMEPLAY, Profile::new(false, &kinds(6)).unwrap()),
        (
            EVENTS,
            Profile::new(false, &[kinds(3), vec![SceneKind::BoolProperty]].concat()).unwrap(),
        ),
    ])
    .unwrap();
    let creations = profiles
        .profiles()
        .enumerate()
        .map(|(i, (key, p))| {
            ordinary::creation(
                first + i as u16,
                key,
                None,
                Serial::new(0).unwrap(),
                &ordinary::unpopulated(p).unwrap(),
                &profiles,
            )
            .unwrap()
        })
        .collect();
    players
        .create_scenes(&[first, first + 1, first + 2], creations, &profiles)
        .unwrap()
}
pub(crate) fn world() -> (Players, Vec<Record>, u16) {
    let mut players = Players::default();
    let scenes = add_scenes(&mut players, 1);
    let player = players
        .create(
            HOST_SELECTOR as u8,
            PERSONA,
            Request {
                name: b"Driver".to_vec(),
                flag: false,
                slot: 0,
            },
        )
        .unwrap()
        .unwrap()
        .id;
    let participant = players
        .join(HOST_SELECTOR as u8, PERSONA, player)
        .unwrap()
        .unwrap()
        .id;
    (players, scenes, participant)
}

#[test]
fn invitation_value_is_defined_for_solo_changes_with_humans_and_is_world_local() {
    let content = content();
    let (mut first, _, _) = world();
    let (mut second, _, _) = world();
    let scene = first.objects().scene(EVENTS).unwrap();
    let state = |players: &Players| {
        let RecordInitial::SubLevel { fields, .. } = &players.objects().get(scene).unwrap().initial
        else {
            panic!("scene")
        };
        fields[3].clone()
    };
    assert_eq!(state(&first), sublevel::Initial::BoolProperty(None));
    let record = content.invitation_update(&mut first, 1).unwrap().unwrap();
    assert_eq!(record.id, scene);
    assert_eq!(state(&first), sublevel::Initial::BoolProperty(Some(false)));
    assert!(content.invitation_update(&mut first, 1).unwrap().is_none());
    assert_eq!(state(&second), sublevel::Initial::BoolProperty(None));
    content.invitation_update(&mut second, 2).unwrap().unwrap();
    assert_eq!(state(&second), sublevel::Initial::BoolProperty(Some(true)));
    assert_eq!(state(&first), sublevel::Initial::BoolProperty(Some(false)));
    content.invitation_update(&mut second, 1).unwrap().unwrap();
    assert_eq!(state(&second), sublevel::Initial::BoolProperty(Some(false)));
}
pub(crate) fn content() -> Content {
    Content::new(
        event(),
        "SpeedWall_SprintRace".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap()
}

/// The event with the outro's authored wander (the story outro's 25 m/s limit).
pub(crate) fn wander_content() -> Content {
    let mut event = event();
    event
        .sequences
        .iter_mut()
        .find(|s| s.layout.blueprint == request::OUTRO_SEQUENCE)
        .unwrap()
        .wander = Some(nfs_content::events::Wander {
        urgent: false,
        prefer_straight: true,
        speed_limit: 25.,
        timeout: 30.,
    });
    Content::new(
        event,
        "SpeedWall_SprintRace".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap()
}

pub(crate) fn ai_content(ai: crate::event_ai::Content) -> Content {
    ai_content_with(ai, |_| {})
}

/// `ai_content` with a cinematic intro instead of the waypoint one: the
/// participants hold a scripted input (handbrake 1) that the timeline
/// switches (handbrake 0) at 6.0 s, on the intro's participant-state field
/// (shape of the installed `driftintrosequence`, CONSTRUCTED).
pub(crate) fn scripted_ai_content(ai: crate::event_ai::Content) -> Content {
    scripted_ai_content_with(ai, |_| {})
}

/// `scripted_ai_content` with a further edit of the event.
pub(crate) fn scripted_ai_content_with(
    ai: crate::event_ai::Content,
    more: impl FnOnce(&mut nfs_content::events::Event),
) -> Content {
    use nfs_content::events::{Controls, Scripted, Switch};
    let controls = |handbrake| Controls {
        throttle: 0.,
        steering: 0.,
        brake: 0.,
        handbrake,
        use_nos: false,
    };
    ai_content_with(ai, |event| {
        let intro = event
            .sequences
            .iter_mut()
            .find(|s| s.layout.blueprint == request::INTRO_SEQUENCE)
            .unwrap();
        intro.goto = None;
        intro.scripted = Some(Scripted {
            first: controls(1.),
            first_state: ("q".into(), 3),
            switch: Some(Switch {
                controls: controls(0.),
                at_ms: 6_000,
                state: ("q".into(), 3),
            }),
        });
        more(event);
    })
}

pub(crate) fn ai_content_with(
    ai: crate::event_ai::Content,
    edit: impl FnOnce(&mut nfs_content::events::Event),
) -> Content {
    use nfs_world::{
        race_pacing::{AiOnlyMode, Config, Schedule},
        road_distance::*,
    };
    let mut event = event();
    edit(&mut event);
    event.ai = ai.roster().clone();
    event.game_mode.pacing = Some(
        Config::new(
            (1..=11)
                .map(|n| {
                    vec![
                        Schedule {
                            target: None,
                            skill: None
                        };
                        n
                    ]
                })
                .collect(),
            0.,
            1.,
            AiOnlyMode::Average,
        )
        .unwrap(),
    );
    event
        .sequences
        .iter_mut()
        .find(|s| s.layout.blueprint == request::OUTRO_SEQUENCE)
        .unwrap()
        .wander = Some(nfs_content::events::Wander {
        urgent: false,
        prefer_straight: true,
        speed_limit: 25.,
        timeout: 30.,
    });
    let mut grid = vec![vec![vec![]; GRID_SIZE]; GRID_SIZE];
    for cell in grid.iter_mut().take(102).skip(99) {
        for rows in cell.iter_mut().take(102).skip(99) {
            *rows = vec![0];
        }
    }
    let network = Network::new(
        2,
        vec![Lane {
            start: 0,
            end: 1,
            segments: vec![0],
            layer: 1,
        }],
        vec![Spline {
            controls: [[0.; 3], [0.; 3], [200., 0., 0.], [200., 0., 0.]],
            coefficients: [[0.; 3], [200., 0., 0.], [0.; 3], [0.; 3]],
            points: vec![[0.; 3], [200., 0., 0.]],
            end_times: vec![1.],
            end_distances: vec![200.],
        }],
        grid,
    )
    .unwrap();
    let mut content = Content::new(
        event,
        "SpeedWall_SprintRace".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap()
    .with_navigation(std::sync::Arc::new(network))
    .unwrap();
    content.ai = Some(std::sync::Arc::new(ai));
    content
}
fn initial(creation: &Creation) -> &[Initial] {
    creation.body.initial.as_deref().unwrap()
}

#[test]
fn placement_payouts_use_finish_order_and_the_original_field_size() {
    let c = content();
    for (position, participants, cash, rep) in [
        (1, 6, 2000, 9000),
        (2, 6, 1000, 7000),
        (3, 6, 750, 5000),
        (4, 6, 500, 1500),
        (6, 6, 500, 1500),
        (12, 12, 500, 1500),
        (2, 2, 500, 1500),
        (3, 3, 500, 1500),
        (1, 1, 500, 1500),
        (2, 3, 1000, 7000),
    ] {
        let finish = Finish {
            race_ms: 50_000,
            position,
            participants,
            score: None,
        };
        assert_eq!(c.rewards_for_finish(finish).unwrap(), Rewards { cash, rep });
    }
    for (position, participants) in [(0, 6), (-1, 6), (7, 6), (1, 0), (1, 129)] {
        assert!(
            c.rewards_for_finish(Finish {
                race_ms: 50_000,
                position,
                participants,
                score: None,
            })
            .is_err()
        );
    }
    let mut bad = event();
    bad.placement_rewards.as_mut().unwrap()[1].cash = -1;
    assert!(
        Content::new(
            bad,
            "category".into(),
            nfs_services::speedwall::Layout::TimeRep
        )
        .is_err()
    );
    let mut bad = event();
    bad.placement_rewards.as_mut().unwrap()[0].rep += 1;
    assert!(
        Content::new(
            bad,
            "category".into(),
            nfs_services::speedwall::Layout::TimeRep
        )
        .is_err()
    );
}

#[test]
fn content_names_every_state_and_refuses_missing_or_repeated_ones() {
    let content = content();
    assert_eq!(content.record_id(), 1_761_118_161);
    assert_eq!(content.state(State::Root), 0);
    assert_eq!(content.state(State::Main), 2);
    assert_eq!(
        content.spawner(request::INTRO_SEQUENCE).unwrap(),
        INTRO_SPAWNER
    );
    // States come from the authored graph: a missing or repeated state kind,
    // a non-simple final state or a lone standings collector is refused.
    use nfs_content::events::lifecycle::StateKind;
    let mut missing = event();
    missing
        .game_mode
        .lifecycle
        .states
        .retain(|s| s.kind != StateKind::Countdown);
    assert!(matches!(
        Content::new(
            missing,
            "x".into(),
            nfs_services::speedwall::Layout::TimeRep
        ),
        Err(Error::Unsupported)
    ));
    let mut repeated = event();
    let copy = repeated
        .game_mode
        .lifecycle
        .states
        .iter()
        .find(|s| s.kind == StateKind::Waypoints)
        .unwrap()
        .clone();
    repeated.game_mode.lifecycle.states.push(copy);
    assert!(matches!(
        Content::new(
            repeated,
            "x".into(),
            nfs_services::speedwall::Layout::TimeRep
        ),
        Err(Error::DuplicateObject)
    ));
    let mut not_final = event();
    not_final.game_mode.lifecycle.final_state = content.state(State::Main);
    assert!(
        Content::new(
            not_final,
            "x".into(),
            nfs_services::speedwall::Layout::TimeRep
        )
        .is_err()
    );
    let mut lone = event();
    lone.game_mode.standings_interval = None;
    assert!(matches!(
        Content::new(lone, "x".into(), nfs_services::speedwall::Layout::TimeRep),
        Err(Error::Bound)
    ));
    // Optional states stay optional: without the finish state the finish
    // line leads straight to the outro, as in the trials.
    let mut trial = event();
    let finish = content.state(State::Finish);
    trial
        .game_mode
        .lifecycle
        .states
        .retain(|s| s.serializer != finish);
    for t in &mut trial.game_mode.lifecycle.transitions {
        if t.target.is_some_and(|e| e.serializer == finish) {
            t.target = Some(nfs_content::events::lifecycle::Endpoint {
                serializer: OUTRO_SPAWNER,
                port: 0,
            });
        }
    }
    trial
        .game_mode
        .lifecycle
        .transitions
        .retain(|t| !t.sources.iter().any(|e| e.serializer == finish));
    let trial = Content::new(trial, "x".into(), nfs_services::speedwall::Layout::TimeRep).unwrap();
    assert!(!trial.has_state(State::Finish));
    assert!(trial.has_state(State::ResultReporting));
    assert!(
        Content::new(
            event(),
            String::new(),
            nfs_services::speedwall::Layout::TimeRep
        )
        .is_err()
    );
    let mut other_catalog = event();
    other_catalog.start_logics[0].catalog = vec![(10, 41)];
    assert!(
        Content::new(
            other_catalog,
            "x".into(),
            nfs_services::speedwall::Layout::TimeRep
        )
        .is_err()
    );
}

#[test]
fn sequence_spawner_rejects_an_rpc_bearing_state_of_the_wrong_class() {
    let good = event();
    assert!(
        Content::new(
            good.clone(),
            "x".into(),
            nfs_services::speedwall::Layout::TimeRep
        )
        .is_ok()
    );
    for name in [request::INTRO_SEQUENCE, request::OUTRO_SEQUENCE] {
        let mut wrong = good.clone();
        wrong
            .sequences
            .iter_mut()
            .find(|s| s.layout.blueprint == name)
            .unwrap()
            .spawner = Some(2);
        assert!(
            Content::new(wrong, "x".into(), nfs_services::speedwall::Layout::TimeRep).is_err(),
            "a published main-state RPC cannot serve as a sequence spawner"
        );
    }
}

#[test]
fn game_mode_binds_the_gameplay_endpoints_route_and_starting_participant() {
    let content = content();
    let (players, _, participant) = world();
    let world = players.objects();
    let creation = content.game_mode(world, participant, 4501.25).unwrap();
    assert_eq!(creation.prefix.blueprint, world.scene(GAMEPLAY).unwrap());
    assert_eq!(creation.prefix.sub_id, 2);
    let fields = initial(&creation);
    let Initial::GameModeRoot(root) = &fields[0] else {
        panic!("root")
    };
    assert_eq!(root.value, 12);
    assert_eq!(f64::from_bits(root.start), 4501.25);
    assert_eq!(root.age, 0);
    assert_eq!(root.participants, vec![participant]);
    for (slot, serializer) in [1, 2, 3].into_iter().enumerate() {
        assert_eq!(
            root.bindings[slot],
            world.scene_endpoint(GAMEPLAY, serializer).unwrap()
        );
    }
    // Consecutive selectors over the RPC fields; the intro spawner holds the
    // participant, the outro spawner and every state start empty.
    for (i, f) in fields.iter().enumerate() {
        assert_eq!(f.rpc().unwrap().selector as usize, i);
    }
    assert!(
        matches!(&fields[INTRO_SPAWNER], Initial::RpcReferences { references, .. } if references == &vec![participant])
    );
    assert!(
        matches!(&fields[OUTRO_SPAWNER], Initial::RpcReferences { references, .. } if references.is_empty())
    );
    let route: Vec<(u16, u16)> = [6, 7]
        .into_iter()
        .map(|s| world.scene_endpoint(RACE, s).unwrap())
        .collect();
    assert!(fields.iter().any(
        |f| matches!(f, Initial::WaypointList { laps: 1, waypoints, .. } if waypoints == &route)
    ));
    assert!(
        fields
            .iter()
            .any(|f| matches!(f, Initial::RpcGuid { guid: None, .. }))
    );
    // The outro provider starts with the empty form, bits `1 0` (E1288).
    assert_eq!(
        creation.body.updates.get(
            fields
                .iter()
                .position(|f| matches!(f, Initial::RpcEventOutroPlayers(_)))
                .unwrap()
        ),
        Some(&Some(Update::EventOutroPlayers(Some(None))))
    );
    assert!(content.game_mode(world, participant, f64::NAN).is_err());
}

#[test]
fn logics_follow_bindings_and_present_owned_values_only() {
    let content = content();
    let (mut players, _, participant) = world();
    let gm = content
        .game_mode(players.objects(), participant, 10.)
        .unwrap();
    let gm = players
        .spawn_entities(vec![gm], content.creation_content())
        .unwrap()
        .remove(0)
        .id;
    let world = players.objects();
    // Start-area logics are owned by the event scene; the start set counts one.
    let show = content
        .area_logic(
            content
                .logic(Owner::Scene, request::SHOW_PARTICIPANTS, 0)
                .unwrap(),
            world,
            participant,
        )
        .unwrap();
    assert_eq!(show.prefix.blueprint, world.scene(RACE).unwrap());
    assert_eq!(show.prefix.sub_id, 12);
    let fields = initial(&show);
    assert!(
        matches!(fields[0], Initial::Root { value: 1, reference, .. } if reference == participant)
    );
    assert!(
        matches!(fields[1], Initial::RpcReference { reference, target_selector, .. }
        if (reference, target_selector) == world.scene_endpoint(RACE, 9).unwrap())
    );
    assert_eq!(fields[2], Initial::I32Property(Some(1)));
    let start = content
        .area_logic(
            content.logic(Owner::Scene, request::START_AREA, 0).unwrap(),
            world,
            participant,
        )
        .unwrap();
    assert_eq!(initial(&start)[2], Initial::BoolProperty(None));
    // A game-mode channel names the game mode's own serializer.
    let sound = content
        .game_mode_logic(
            content.logic(Owner::GameMode, request::SOUND, 0).unwrap(),
            world,
            participant,
            gm,
            None,
        )
        .unwrap();
    assert_eq!(sound.prefix.blueprint, gm);
    assert!(
        matches!(initial(&sound)[1], Initial::RpcReference { reference, target_selector: 1, .. } if reference == gm)
    );
    // The driving-style logic's third Boolean RPC starts true.
    let driving = content
        .game_mode_logic(
            content
                .logic(Owner::GameMode, request::DRIVING_STYLE, 0)
                .unwrap(),
            world,
            participant,
            gm,
            None,
        )
        .unwrap();
    let bools: Vec<bool> = initial(&driving)
        .iter()
        .filter_map(|f| match f {
            Initial::RpcBool { value, .. } => Some(*value),
            _ => None,
        })
        .collect();
    assert_eq!(bools, vec![false, false, true]);
    assert_eq!(initial(&driving)[4], Initial::FloatProperty(None));
    // The results logic presents the finish and the rewards; an unlisted value
    // stays absent; without a finish every value is absent.
    let outro_layout = content.logic(Owner::GameMode, request::OUTRO, 0).unwrap();
    let finish = Finish {
        race_ms: 148_129,
        position: 1,
        participants: 6,
        score: None,
    };
    let none = BTreeMap::new();
    let outro = content
        .game_mode_logic(
            outro_layout,
            world,
            participant,
            gm,
            Some(Results {
                finish,
                properties: &none,
                awards: None,
            }),
        )
        .unwrap();
    assert_eq!(
        initial(&outro)[2..].to_vec(),
        vec![
            Initial::I32Property(Some(0)),
            Initial::I32Property(Some(9000)),
            Initial::FloatProperty(Some(0f32.to_bits())),
            Initial::I32Property(Some(148_129)),
            Initial::I32Property(Some(1)),
            Initial::I32Property(Some(2000)),
            Initial::I32Property(Some(1)),
            Initial::I32Property(None),
        ]
    );
    // A written category total is presented and joins the total REP; other
    // properties do not.
    let written = BTreeMap::from([
        (category_property(), 1284),
        (
            Property {
                channel: "gameplay/eventawardscaptureddatachannel".into(),
                port: 3_919_538_161,
            },
            77,
        ),
    ]);
    let scored = content
        .game_mode_logic(
            outro_layout,
            world,
            participant,
            gm,
            Some(Results {
                finish,
                properties: &written,
                awards: None,
            }),
        )
        .unwrap();
    assert_eq!(
        initial(&scored)[2..4].to_vec(),
        vec![
            Initial::I32Property(Some(1284)),
            Initial::I32Property(Some(10_284)),
        ]
    );
    // Placement affects both the cash and total REP, without altering the
    // independently earned driving categories or the displayed finish position.
    for (position, participants, cash, total) in [
        (2, 6, 1000, 8284),
        (3, 6, 750, 6284),
        (4, 6, 500, 2784),
        (2, 2, 500, 2784),
        (3, 3, 500, 2784),
    ] {
        let created = content
            .game_mode_logic(
                outro_layout,
                world,
                participant,
                gm,
                Some(Results {
                    finish: Finish {
                        position,
                        participants,
                        ..finish
                    },
                    properties: &written,
                    awards: None,
                }),
            )
            .unwrap();
        assert_eq!(initial(&created)[2], Initial::I32Property(Some(1284)));
        assert_eq!(initial(&created)[3], Initial::I32Property(Some(total)));
        assert_eq!(initial(&created)[6], Initial::I32Property(Some(position)));
        assert_eq!(initial(&created)[7], Initial::I32Property(Some(cash)));
    }
    let empty = content
        .game_mode_logic(outro_layout, world, participant, gm, None)
        .unwrap();
    assert!(
        initial(&empty)[2..]
            .iter()
            .all(|f| matches!(f, Initial::I32Property(None) | Initial::FloatProperty(None)))
    );
    // Every update is present and carries no value.
    assert!(outro.body.updates.iter().all(|u| matches!(
        u,
        Some(Update::Noop | Update::I32Property(None) | Update::FloatProperty(None))
    )));
    // The second add-set occurrence is a separate layout of the same blueprint.
    assert_eq!(
        content
            .logic(Owner::GameMode, request::ADD_SET, 1)
            .unwrap()
            .occurrence,
        1
    );
    assert!(content.logic(Owner::GameMode, request::ADD_SET, 2).is_err());
    // Events-scene logics are owned by their own scene and bundle.
    let cooldown = content
        .scene_logic_creation(request::COOLDOWN, world, participant)
        .unwrap();
    assert_eq!(cooldown.prefix.blueprint, world.scene(EVENTS).unwrap());
    assert_eq!(cooldown.prefix.asset.bundle, 5);
}

/// The countdown sequence of a zero-second countdown is created already
/// stopping (E1288); the bit survives the creation's encoding, and the intro
/// keeps it clear.
#[test]
fn sequence_creation_with_stop_round_trips_the_stopping_bit() {
    use nfs_world::replication::entity::creation::Creation as Entity;
    let content = content();
    let (mut players, _, participant) = world();
    let gm = content
        .game_mode(players.objects(), participant, 10.)
        .unwrap();
    let gm = players
        .spawn_entities(vec![gm], content.creation_content())
        .unwrap()
        .remove(0)
        .id;
    for (name, stopping) in [
        (request::COUNTDOWN_SEQUENCE, true),
        (request::COUNTDOWN_SEQUENCE, false),
        (request::INTRO_SEQUENCE, false),
    ] {
        let creation = content
            .sequence_creation_with_stop(name, players.objects(), participant, gm, stopping)
            .unwrap();
        assert!(
            matches!(&initial(&creation)[0], Initial::SequenceRoot { stopping: s, participants, .. }
                if *s == stopping && participants == &vec![participant])
        );
        let bits = creation.encode(content.creation_content()).unwrap();
        let decoded = Entity::decode(bits.span(), content.creation_content()).unwrap();
        assert_eq!(decoded.creation, creation, "{name} {stopping}");
        assert_eq!(decoded.bits, bits.len());
    }
    // The plain creation keeps the intro's clear bit.
    let intro = content
        .sequence_creation(request::INTRO_SEQUENCE, players.objects(), participant, gm)
        .unwrap();
    assert!(matches!(
        &initial(&intro)[0],
        Initial::SequenceRoot {
            stopping: false,
            ..
        }
    ));
}

/// One rule for "created stopping", shared with the prologue: an authored
/// countdown of zero seconds or less is over as it starts (E1288: every
/// installed event authors 0.0).
#[test]
fn a_countdown_is_over_at_start_only_when_its_authored_time_is_not_positive() {
    use nfs_content::events::lifecycle::StateConfiguration;
    let countdown = |seconds: f32| StateConfiguration::Countdown {
        sequence: ("gameplay/sequences/sequenceids/countdown".into(), 0),
        seconds,
    };
    for (seconds, over) in [
        (0., true),
        (-0., true),
        (-1., true),
        (0.5, false),
        (3., false),
    ] {
        assert_eq!(
            lifecycle::countdown_over_at_start(&countdown(seconds)),
            over,
            "{seconds}"
        );
    }
    assert!(!lifecycle::countdown_over_at_start(
        &StateConfiguration::Default
    ));
    let content = content();
    assert_eq!(content.countdown_seconds().unwrap(), 0.);
    assert!(content.countdown_over_at_start().unwrap());
    let countdown_state = content.state(State::Countdown);
    let with = |configuration: StateConfiguration| {
        let mut event = event();
        for state in &mut event.game_mode.lifecycle.states {
            if state.serializer == countdown_state {
                state.configuration = configuration.clone();
            }
        }
        Content::new(event, "x".into(), nfs_services::speedwall::Layout::TimeRep)
    };
    let running = with(countdown(0.5)).unwrap();
    assert_eq!(running.countdown_seconds().unwrap(), 0.5);
    assert!(!running.countdown_over_at_start().unwrap());
    // A countdown state without its countdown configuration, or with a
    // non-finite time, is refused at preparation.
    assert!(matches!(
        with(StateConfiguration::Default),
        Err(Error::Unsupported)
    ));
    assert!(matches!(with(countdown(f32::NAN)), Err(Error::Unsupported)));
}

/// The game mode's start fire targets its telemetry logic's networked bus 1
/// with the authored row index 2 (E1288).
#[test]
fn the_telemetry_start_fire_is_row_two_on_entity_one() {
    assert_eq!(content().telemetry_start_fire().unwrap(), (2, 1));
    let mut event = event();
    event
        .game_mode_logics
        .retain(|l| l.blueprint != request::TELEMETRY);
    // Without the authored telemetry logic there is nothing to fire on.
    if let Ok(content) = Content::new(event, "x".into(), nfs_services::speedwall::Layout::TimeRep) {
        assert!(content.telemetry_start_fire().is_err());
    }
}

#[test]
fn sequences_take_the_manager_ordinal_and_name_the_participant() {
    let content = content();
    let (mut players, _, participant) = world();
    let gm = content
        .game_mode(players.objects(), participant, 10.)
        .unwrap();
    let gm = players
        .spawn_entities(vec![gm], content.creation_content())
        .unwrap()
        .remove(0)
        .id;
    let intro = content
        .sequence_creation(request::INTRO_SEQUENCE, players.objects(), participant, gm)
        .unwrap();
    let manager = players.objects().scene_endpoint(GAMEPLAY, 4).unwrap();
    assert_eq!(intro.prefix.blueprint, manager.0);
    assert!(
        matches!(&initial(&intro)[0], Initial::SequenceRoot { sequence: 0, manager: m, manager_selector: s, participants, stopping: false, .. }
        if (*m, *s) == manager && participants == &vec![participant])
    );
    assert_eq!(
        initial(&intro)[1],
        Initial::RpcOptionalReference {
            rpc: rpc(1).unwrap(),
            reference: Some(participant)
        }
    );
    assert!(
        matches!(initial(&intro)[2], Initial::RpcReference { reference, target_selector: 1, .. } if reference == gm)
    );
    players
        .spawn_entities(vec![intro], content.creation_content())
        .unwrap();
    assert_eq!(live_sequences(players.objects(), manager), 1);
    let countdown = content
        .sequence_creation(
            request::COUNTDOWN_SEQUENCE,
            players.objects(),
            participant,
            gm,
        )
        .unwrap();
    assert!(matches!(
        &initial(&countdown)[0],
        Initial::SequenceRoot { sequence: 1, .. }
    ));
}

#[test]
fn calls_carry_live_serials_selectors_and_references() {
    let content = content();
    let (mut players, _, participant) = world();
    let gm = content
        .game_mode(players.objects(), participant, 10.)
        .unwrap();
    let gm = players
        .spawn_entities(vec![gm], content.creation_content())
        .unwrap()
        .remove(0)
        .id;
    let world = players.objects();
    let call = content
        .state_call(
            world,
            gm,
            State::Waypoints,
            3,
            Some(participant),
            Arguments::Word(762_201_586),
        )
        .unwrap();
    assert_eq!(
        (call.target, call.selector, call.method, call.reference),
        (
            gm,
            content.state(State::Waypoints) as u16,
            3,
            Some(participant)
        )
    );
    assert_eq!(call.serial, rpc(0).unwrap().serial);
    let scene = content.scene_call(world, 6, 0, None).unwrap();
    assert_eq!(
        (scene.target, scene.selector),
        world.scene_endpoint(RACE, 6).unwrap()
    );
    assert!(content.scene_call(world, 0, 0, None).is_err());
    assert!(event_logic_call_refuses(world));
    assert_eq!(
        car_id("Vehicles/player/Car_Subaru_BRZPremium_2014/Car_Subaru_BRZPremium_2014"),
        762_201_586
    );
}
fn event_logic_call_refuses(world: &World) -> bool {
    super::call(world, 8000, 0, 0, None, Arguments::None).is_err()
        && super::call(world, 1, 0, 0, Some(8000), Arguments::None).is_err()
}

#[test]
fn race_goal_uses_authored_destinations_laps_and_drift_and_rejects_invalid_routes() {
    let mut event = event();
    event.game_mode.laps = 2;
    event.game_mode.drift = Some(false);
    let c = Content::new(
        event.clone(),
        "race".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap();
    let (initial, update) = c.race_goal().unwrap();
    let RecordInitial::GotoWaypointGoal(goal) = &initial else {
        panic!()
    };
    assert_eq!(
        goal.points,
        event
            .game_mode
            .points
            .iter()
            .map(|p| p.map(f32::to_bits))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        (goal.word, goal.flags, goal.progress_updates),
        (2, [false, false], true)
    );
    assert_eq!(goal.radius, 150f32.to_bits());
    assert_eq!(
        update,
        nfs_world::replication::Update::GotoWaypointGoal(goto_waypoint::Update::Progress(Some([
            0, 0
        ])))
    );
    Record {
        id: 100,
        initial: Some(initial),
        update,
    }
    .encode()
    .unwrap();
    for (points, drift) in [
        (vec![], Some(false)),
        (vec![[0.; 3]], Some(false)),
        (vec![[f32::NAN; 3]; 2], Some(false)),
        (event.game_mode.points.clone(), None),
    ] {
        let mut invalid = event.clone();
        invalid.game_mode.points = points;
        invalid.game_mode.drift = drift;
        assert!(
            Content::new(
                invalid,
                "race".into(),
                nfs_services::speedwall::Layout::TimeRep
            )
            .unwrap()
            .race_goal()
            .is_err()
        );
    }
}

/// The authored DoDrift is the goal's second flag (E1284: drift contest and
/// drift trial goals `[false, true]`); the word stays the lap count.
#[test]
fn race_goal_carries_the_authored_drift_flag() {
    let mut drifting = event();
    drifting.game_mode.drift = Some(true);
    drifting.game_mode.laps = 7;
    let (nfs_world::replication::Initial::GotoWaypointGoal(goal), _) = Content::new(
        drifting,
        "race".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap()
    .race_goal()
    .unwrap() else {
        panic!("goal")
    };
    assert_eq!((goal.word, goal.flags), (7, [false, true]));
}

#[test]
fn outro_commands_use_authored_speed_and_preserve_their_distinct_wander_flags() {
    let mut c = content();
    assert!(c.outro_goals().is_err());
    let seq = c
        .event
        .sequences
        .iter_mut()
        .find(|s| s.layout.blueprint == request::OUTRO_SEQUENCE)
        .unwrap();
    seq.wander = Some(nfs_content::events::Wander {
        urgent: false,
        prefer_straight: true,
        speed_limit: 17.25,
        timeout: 29.,
    });
    let goals = c.outro_goals().unwrap();
    assert!(matches!(&goals[0], RecordInitial::WanderGoal(w) if w.flags == [false, true, true]));
    assert!(matches!(&goals[1], RecordInitial::SpeedLimitGoal(s) if s.limit == 17.25f32.to_bits()));
    let seq = c
        .event
        .sequences
        .iter_mut()
        .find(|s| s.layout.blueprint == request::OUTRO_SEQUENCE)
        .unwrap();
    seq.wander.as_mut().unwrap().urgent = true;
    assert!(c.outro_goals().is_err());
}

/// E1280 tweet lane: the client's post-race tweet manager looks the race up by
/// the GameModeInfoChannels EventId (channel property 311423012). The E1278
/// decode (`amy-gap-r6.json`) carries no EventId value for the official race-1
/// mode ghost 649: neither 3196290035 nor 1761118161 occurs anywhere in it, so
/// the property is evaluated on the client from the launched mode's own
/// EventDetails and the comparable identity is the event each host launches.
/// Pin ours for both variants of Sprint_Race_007.
#[test]
fn event_ids_of_both_sprint_007_variants_are_pinned_for_the_tweet_lookup() {
    assert_eq!(
        nfs_content::events::record_id("gameplay/gamemodes/sprint_race_007_nar"),
        3_196_290_035
    );
    assert_eq!(
        nfs_content::events::record_id("gameplay/gamemodes/sprint_race_007"),
        1_761_118_161
    );
    let mut narrative = event();
    narrative.game_mode_id = "gameplay/gamemodes/sprint_race_007_nar".into();
    let narrative = Content::new(
        narrative,
        "category".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap();
    assert_eq!(narrative.record_id(), 3_196_290_035);
    assert_eq!(content().record_id(), 1_761_118_161);
}

/// A time-trial-mode event paying `rep` with a 100 s target, 750 failed cash
/// and 1,500 failed REP (the RepLevel 0-10 tier).
pub(crate) fn time_trial_event(rep: i32) -> Event {
    let mut trial = event();
    trial.game_mode.layout.blueprint = "gameplay/gamemodes/timetrialgamemode".into();
    for field in &mut trial.game_mode.layout.fields {
        if field.asset == "gameplay/gamemodes/ongoingscoringprefab" {
            field.asset = "synthetic/no-standings".into();
        }
    }
    trial.game_mode.standings_interval = None;
    trial.placement_rewards = None;
    trial.game_mode.target_time = Some(100.);
    trial.failed_cash = Some(750);
    trial.failed_rep = Some(1_500);
    trial.rewards = Rewards { cash: 3000, rep };
    trial
}

/// E1288: the finish's REP and award order is resolved when the event is
/// prepared, from its result logic by an explicit list. A drag event keeps
/// the time-trial analysis but sends REP first: the one official drag finish
/// (E1285 4145.738 s) did (`score_order=drag-sample-1/1 (hypothesis)`).
#[test]
fn score_order_is_resolved_at_preparation() {
    assert_eq!(content().score_order(), ScoreOrder::RepFirst);
    let trial = Content::new(
        time_trial_event(9000),
        "SpeedWall_TimeTrial".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap();
    assert_eq!(trial.family(), Family::TimeTrial);
    assert_eq!(trial.score_order(), ScoreOrder::AwardFirst);
    let drag = Content::new(
        time_trial_event(9000),
        DRAG_WALL.into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap();
    assert_eq!(drag.family(), Family::TimeTrial);
    assert_eq!(drag.score_order(), ScoreOrder::RepFirst);
    // The resolved order is fixed with the prepared content.
    assert_eq!(drag.clone().score_order(), ScoreOrder::RepFirst);
    // An unlisted finish logic fails preparation's resolution, never a finish.
    for logic in [
        "gameplay/scoring/raceeventresultanalysislogic",
        "gameplay/scoring/somethingeventresultanalysislogic",
        "",
    ] {
        assert_eq!(
            ScoreOrder::resolve(logic, "SpeedWall_TimeTrial"),
            Err(Error::Unsupported)
        );
        assert_eq!(
            ScoreOrder::resolve(logic, DRAG_WALL),
            Err(Error::Unsupported)
        );
    }
    for family in [
        Family::Sprint,
        Family::Circuit,
        Family::TimeTrial,
        Family::DriftTrial,
        Family::DriftContest,
    ] {
        assert!(ScoreOrder::resolve(family.results_logic(), "x").is_ok());
    }
}

/// A time-trial-mode event: no standings, judged against its authored target
/// (E1284 target 93: position 1 beaten, 0 not); a missed target pays its
/// failed cash and its failed event REP, the REP reward prefab's "other"
/// output that `Position` 0 selects (E1288 O5: the one official failed
/// trial sent 1,500). A trial prepared without a failed REP refuses a missed
/// finish instead of paying 0 and still pays a beaten one.
#[test]
fn a_time_trial_is_judged_against_its_authored_target() {
    let mut trial = event();
    trial.game_mode.layout.blueprint = "gameplay/gamemodes/timetrialgamemode".into();
    for field in &mut trial.game_mode.layout.fields {
        if field.asset == "gameplay/gamemodes/ongoingscoringprefab" {
            field.asset = "synthetic/no-standings".into();
        }
    }
    trial.game_mode.standings_interval = None;
    trial.placement_rewards = None;
    assert!(matches!(
        Content::new(
            trial.clone(),
            "x".into(),
            nfs_services::speedwall::Layout::TimeRep
        ),
        Err(Error::Unsupported)
    ));
    trial.game_mode.target_time = Some(100.);
    trial.failed_cash = Some(750);
    let unpaid = Content::new(
        trial.clone(),
        "x".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap();
    trial.failed_rep = Some(2_500);
    let content =
        Content::new(trial, "x".into(), nfs_services::speedwall::Layout::TimeRep).unwrap();
    assert_eq!(content.family(), Family::TimeTrial);
    assert_eq!(content.record_completion(), RecordCompletion::Constant(0));
    assert!(!content.has_state(State::Positions));
    let finish = |race_ms| Finish {
        race_ms,
        position: 1,
        participants: 1,
        score: None,
    };
    for (ms, beaten) in [(70_926, true), (100_000, true), (100_001, false)] {
        assert_eq!(content.target_beaten(finish(ms)), Some(beaten));
        assert_eq!(
            content.speedwall_position(finish(ms)).unwrap(),
            u32::from(beaten)
        );
        let rewards = content.rewards_for_finish(finish(ms)).unwrap();
        if beaten {
            assert_eq!(rewards, content.event().rewards);
            assert_eq!(
                unpaid.rewards_for_finish(finish(ms)).unwrap(),
                content.event().rewards
            );
        } else {
            // The cash channel's and the REP channel's failed amounts.
            assert_eq!((rewards.cash, rewards.rep), (750, 2_500));
            assert_eq!(
                unpaid.rewards_for_finish(finish(ms)),
                Err(Error::Unsupported)
            );
        }
    }
    // Races keep their placing and are not judged against a target.
    let race = self::content();
    assert_eq!(race.target_beaten(finish(1)), None);
    assert_eq!(race.speedwall_position(finish(1)).unwrap(), 1);
    assert_eq!(race.record_completion(), RecordCompletion::Position);
}

/// The time-attack family (official Amy Medium flow 9, story root 6413):
/// the race sound logic with the mode (row 74661), the race intro, its own
/// result tracking (row 75383) and result analysis (row 85283), no score
/// logic, not ranked by crossing order, ended by its timer, award before REP
/// (INFERRED: every result analysis of the census) and COMP 1 (INFERRED).
/// The other families keep their end: only drift contests share the timer.
// Spec: EVT-TAK-001
// Spec: EVT-TAK-002
#[test]
pub(crate) fn the_build02_time_attack_family_follows_its_official_creations() {
    let family = Family::of(request::TIME_ATTACK_MODE).unwrap();
    assert_eq!(family, Family::TimeAttack);
    assert!(request::PLAYABLE_MODES.contains(&request::TIME_ATTACK_MODE));
    assert_eq!(family.sound(), Some(request::SOUND));
    assert_eq!(family.intro_sequence(), request::INTRO_SEQUENCE);
    assert_eq!(family.intro_ready(), RACE_INTRO_READY);
    assert_eq!((family.score_logic(), family.score_chain()), (None, None));
    assert_eq!(
        family.result_tracking(),
        Some("gameplay/scoring/timeattackresulttrackinglogic")
    );
    assert_eq!(
        family.results_logic(),
        "gameplay/scoring/timeattackresultanalysislogic"
    );
    assert!(!family.ongoing_score() && !family.ranked());
    assert!(!family.holds_at_line() && !family.scores_opponents());
    assert!(family.ends_on_timer() && Family::DriftContest.ends_on_timer());
    for other in [
        Family::Sprint,
        Family::Circuit,
        Family::TimeTrial,
        Family::DriftTrial,
        Family::Touge,
        Family::Drag,
    ] {
        assert!(!other.ends_on_timer(), "{other:?}");
    }
    assert_eq!(
        ScoreOrder::resolve(family.results_logic(), "SpeedWall_TimeAttack").unwrap(),
        ScoreOrder::AwardFirst
    );
    assert_eq!(family.record_completion(), RecordCompletion::Constant(1));
}

/// The gymkhana family (official Amy Medium flow 21, roots 6938 and 8013):
/// no sound or result-tracking logic with the mode (rows 71172 and 81132),
/// the drift intro then the countdown, the gymkhana score logic with its
/// chain at object 7 (created with the driving style, rows 71742 and 81670),
/// its own result analysis at the finish (rows 79091 and 87913), ended at its
/// last checkpoint (not on a timer, no holding), not ranked by crossing
/// order, award before REP and COMP 1 (both INFERRED).
// Spec: EVT-GYM-001
// Spec: EVT-GYM-002
#[test]
pub(crate) fn the_build03_gymkhana_family_follows_its_official_creations() {
    let family = Family::of(request::GYMKHANA_MODE).unwrap();
    assert_eq!(family, Family::Gymkhana);
    assert_eq!(
        request::GYMKHANA_MODE,
        "gameplay/gamemodes/gymkhanagamemode"
    );
    assert!(request::PLAYABLE_MODES.contains(&request::GYMKHANA_MODE));
    assert_eq!(family.sound(), None);
    assert_eq!(
        family.intro_sequence(),
        "gameplay/sequences/driftintrosequence"
    );
    assert_eq!(family.intro_ready(), DRIFT_INTRO_READY);
    assert_eq!(
        (family.score_logic(), family.score_chain()),
        (Some("gameplay/scoring/gymkhanascorelogic"), Some(7))
    );
    assert_eq!(family.result_tracking(), None);
    assert_eq!(
        family.results_logic(),
        "gameplay/scoring/gymkhanaeventresultanalysislogic"
    );
    assert!(!family.ongoing_score() && !family.ranked());
    assert!(!family.holds_at_line() && !family.scores_opponents());
    assert!(!family.ends_on_timer() && !family.set_with_intro());
    assert_eq!(
        ScoreOrder::resolve(family.results_logic(), "SpeedWall_Gymkhana").unwrap(),
        ScoreOrder::AwardFirst
    );
    assert_eq!(family.record_completion(), RecordCompletion::Constant(1));
}

/// The touge family (grounding 2026-12-03): no sound logic (official touge
/// 002 at 80.498 s), the drift intro, the touge score logic with its chain
/// at object 8, the contest's result analysis (award before REP), placement
/// by score after the holding timer and COMP 0.
#[test]
fn the_touge_family_follows_its_official_creations() {
    let touge = Family::of(request::TOUGE_MODE).unwrap();
    assert_eq!(touge, Family::Touge);
    assert!(request::PLAYABLE_MODES.contains(&request::TOUGE_MODE));
    assert_eq!(touge.sound(), None);
    assert_eq!(
        touge.intro_sequence(),
        "gameplay/sequences/driftintrosequence"
    );
    assert_eq!(touge.intro_ready(), DRIFT_INTRO_READY);
    assert_eq!(
        touge.score_logic(),
        Some("gameplay/scoring/tougescorelogic")
    );
    assert_eq!(touge.score_chain(), Some(8));
    assert_eq!(touge.result_tracking(), None);
    assert!(!touge.ongoing_score() && !touge.ranked());
    assert!(touge.holds_at_line() && touge.scores_opponents());
    assert!(!Family::DriftContest.holds_at_line() && Family::DriftContest.scores_opponents());
    assert!(!Family::DriftTrial.scores_opponents());
    assert_eq!(
        touge.results_logic(),
        "gameplay/scoring/driftcontesteventresultanalysislogic"
    );
    assert_eq!(
        ScoreOrder::resolve(touge.results_logic(), "SpeedWall_Touge").unwrap(),
        ScoreOrder::AwardFirst
    );
    assert_eq!(touge.record_completion(), RecordCompletion::Constant(0));
}

/// The drag pre-race anchors resolve from the authored graph in the shape of
/// the installed `dragracegamemode` (component numbers of drag_race_001 in
/// the comments): the intro spawner completes into a state whose AI filter
/// sends AI to their start-area choice and humans to their pre-game state;
/// the human's pre-game state completes into its start-area choice; one
/// triggered transition from two start-countdown states enters the
/// countdown; the false-start state is the updateable state completing into
/// the DNF state, entered by one triggered transition from the start-area
/// and lane-approach states. A changed shape is refused, never guessed.
#[test]
fn drag_pre_race_anchors_resolve_from_the_authored_graph() {
    use nfs_content::events::lifecycle::{
        Endpoint, State as Authored, StateConfiguration, StateKind, Transition,
        TransitionConfiguration, TransitionKind,
    };
    let end = |serializer| Endpoint {
        serializer,
        port: 0,
    };
    let state = |serializer, kind| Authored {
        serializer,
        kind,
        configuration: StateConfiguration::Default,
        handles_marked_for_delete: false,
        send_rpc_to_client: true,
    };
    let transition = |serializer, kind, sources: &[usize], target: usize| Transition {
        serializer,
        kind,
        sources: sources.iter().map(|&s| end(s)).collect(),
        target: Some(end(target)),
        configuration: TransitionConfiguration::Default,
    };
    let mut drag = event();
    let intro = drag
        .sequences
        .iter_mut()
        .find(|s| s.layout.blueprint == request::INTRO_SEQUENCE)
        .unwrap();
    intro.layout.blueprint = Family::Drag.intro_sequence().into();
    let spawner = intro.spawner.unwrap();
    let states = resolve_states(&drag).unwrap();
    let (countdown, dnf_state) = (states[&State::Countdown], states[&State::DnfState]);
    let lifecycle = &mut drag.game_mode.lifecycle;
    lifecycle
        .transitions
        .retain(|t| !(t.kind == TransitionKind::Completed && t.sources == [end(spawner)]));
    // c168, c155, c99, c100, c112, c133, c158, two lane approaches c102/c96.
    let [
        done,
        pregame,
        ai,
        select,
        start,
        ai_start,
        failed,
        lane,
        ai_lane,
    ] = [300, 301, 302, 303, 304, 305, 306, 307, 308];
    for s in [done, pregame, ai, select, start, ai_start, lane, ai_lane] {
        lifecycle.states.push(state(s, StateKind::GameMode));
    }
    lifecycle.states.push(state(failed, StateKind::Updateable));
    lifecycle.transitions.extend([
        transition(400, TransitionKind::Completed, &[spawner], done),
        Transition {
            configuration: TransitionConfiguration::AiFilter {
                manager: category_property(),
                human_target: Some(end(pregame)),
            },
            ..transition(401, TransitionKind::AiFilter, &[done], ai)
        },
        transition(402, TransitionKind::Completed, &[pregame], select),
        transition(
            403,
            TransitionKind::Triggered,
            &[start, ai_start],
            countdown,
        ),
        transition(
            404,
            TransitionKind::Triggered,
            &[lane, ai_lane, ai, select, pregame],
            failed,
        ),
        transition(405, TransitionKind::Completed, &[failed], dnf_state),
    ]);
    // The spawned logics' channels (installed drag_race_001: c99/c100
    // selectstartvolume to c96/c101 and c102/c103, waitparticipanttostartarea
    // to c95/c145, aigotozone to c94, aidoburnoutplb to c106, the in-place
    // RPM minigame in c112; waitforburnout to c75/c134 or back to the
    // approach, the ready logics in c75/c134, the check logics held by the
    // adapter #201 states).
    use nfs_content::events::drag::{
        DragRace, Held, SOURCE_STATE, Spawned, TARGET_STATE, ZONE_TARGETS, Zone,
    };
    let [
        ai_goto1,
        ai_goto2,
        goto1,
        goto2,
        burn1,
        burn2,
        ai_burn,
        arrived,
        ready1,
        ready2,
    ] = [320, 321, 322, 323, 324, 325, 326, 327, 328, 329];
    let spawned = |blueprint: &str, occurrence, state, links: &[(u32, usize)]| Spawned {
        blueprint: blueprint.into(),
        occurrence,
        state,
        links: links.to_vec(),
    };
    let [z1, z2] = ZONE_TARGETS;
    drag.drag = Some(DragRace {
        zones: [
            Zone {
                point: [0.; 3],
                filter: 310,
            },
            Zone {
                point: [10., 0., 0.],
                filter: 311,
            },
        ],
        spawned: vec![
            spawned(
                "gameplay/selectstartvolume",
                0,
                ai,
                &[(z1, ai_goto1), (z2, ai_goto2), (SOURCE_STATE, ai)],
            ),
            spawned(
                "gameplay/selectstartvolume",
                1,
                select,
                &[(z1, goto1), (z2, goto2), (SOURCE_STATE, select)],
            ),
            spawned(
                "levels/genesis01/waitparticipanttostartarea",
                0,
                goto1,
                &[(TARGET_STATE, burn1), (SOURCE_STATE, goto1)],
            ),
            spawned(
                "levels/genesis01/waitparticipanttostartarea",
                1,
                goto2,
                &[(TARGET_STATE, burn2), (SOURCE_STATE, goto2)],
            ),
            spawned(
                "gameplay/waitforburnout",
                0,
                burn1,
                &[(TARGET_STATE, ready1), (TARGET_STATE, goto1)],
            ),
            spawned(
                "gameplay/waitforburnout",
                1,
                burn2,
                &[(TARGET_STATE, goto2), (TARGET_STATE, ready2)],
            ),
            spawned("dragracehumanreadylogic", 0, ready1, &[]),
            spawned("dragracehumanreadylogic", 1, ready2, &[]),
            spawned(
                "gameplay/aigotozone",
                0,
                ai_goto1,
                &[(TARGET_STATE, ai_burn), (SOURCE_STATE, ai_goto1)],
            ),
            spawned(
                "gameplay/aigotozone",
                1,
                ai_goto2,
                &[(TARGET_STATE, ai_burn), (SOURCE_STATE, ai_goto2)],
            ),
            spawned(
                "gameplay/gamemodes/aidoburnoutplb",
                0,
                ai_burn,
                &[(TARGET_STATE, arrived), (SOURCE_STATE, ai_burn)],
            ),
            spawned("levels/genesis01/inplacerpmminigame", 0, start, &[]),
        ],
        held: [
            "gameplay/dragracechecklocalplayerplb",
            "gameplay/fpptoippconverterlogic",
        ]
        .map(|blueprint| Held {
            blueprint: blueprint.into(),
            occurrence: 0,
            states: vec![select, goto1, burn1, ready1, goto2, ready2],
        })
        .to_vec(),
    });
    let resolved = resolve_drag_states(&drag, &states).unwrap();
    assert_eq!(
        resolved,
        DragStates {
            intro_done: done,
            human_pregame: pregame,
            ai_select: ai,
            human_select: select,
            start: [start, ai_start],
            false_start: failed,
            false_start_sources: vec![lane, ai_lane, ai, select, pregame],
            lanes: DragLanes {
                points: [[0.; 3], [10., 0., 0.]],
                filters: [310, 311],
                human_select_logic: 1,
                human_goto: [goto1, goto2],
                human_wait_logic: [0, 1],
                human_burnout: [burn1, burn2],
                burnout_logic: [0, 1],
                human_ready: [ready1, ready2],
                ready_logic: [0, 1],
                check_states: vec![select, goto1, burn1, ready1, goto2, ready2],
                ai_goto: [ai_goto1, ai_goto2],
                ai_burnout: ai_burn,
                ai_arrived: arrived,
                human_start: start,
                ai_start,
                rpm_logic: 0,
            },
        }
    );
    // Every lane link is required: a logic whose bound channel does not
    // name its spawning state, or a missing logic, refuses the mode.
    for missing in 0..12 {
        let mut broken = drag.clone();
        broken.drag.as_mut().unwrap().spawned.remove(missing);
        assert!(
            resolve_drag_states(&broken, &states).is_err(),
            "logic {missing}"
        );
    }
    let mut foreign = drag.clone();
    foreign.drag.as_mut().unwrap().spawned[2].links[1] = (SOURCE_STATE, goto2);
    assert!(resolve_drag_states(&foreign, &states).is_err());
    // A burnout logic needs exactly its two targets, and the check logics
    // one shared set of holding states.
    let mut single = drag.clone();
    single.drag.as_mut().unwrap().spawned[4].links.remove(1);
    assert!(resolve_drag_states(&single, &states).is_err());
    let mut split = drag.clone();
    split.drag.as_mut().unwrap().held[1].states.pop();
    assert!(resolve_drag_states(&split, &states).is_err());
    let mut unheld = drag.clone();
    unheld.drag.as_mut().unwrap().held.clear();
    assert!(resolve_drag_states(&unheld, &states).is_err());
    let mut none = drag.clone();
    none.drag = None;
    assert_eq!(resolve_drag_states(&none, &states), Err(Error::Unsupported));
    // Each anchor is required: removing its transition refuses the mode.
    for serializer in [400, 401, 402, 403, 404, 405] {
        let mut broken = drag.clone();
        broken
            .game_mode
            .lifecycle
            .transitions
            .retain(|t| t.serializer != serializer);
        assert!(
            resolve_drag_states(&broken, &states).is_err(),
            "transition {serializer}"
        );
    }
    // A second countdown entry is ambiguous.
    let mut twice = drag.clone();
    twice.game_mode.lifecycle.transitions.push(transition(
        406,
        TransitionKind::Triggered,
        &[select, ai],
        countdown,
    ));
    assert_eq!(
        resolve_drag_states(&twice, &states),
        Err(Error::DuplicateObject)
    );
    // The AI filter must name the human's state.
    let mut unfiltered = drag;
    for t in &mut unfiltered.game_mode.lifecycle.transitions {
        if t.serializer == 401 {
            t.configuration = TransitionConfiguration::AiFilter {
                manager: category_property(),
                human_target: None,
            };
        }
    }
    assert_eq!(
        resolve_drag_states(&unfiltered, &states),
        Err(Error::Unsupported)
    );
}

// Executes: EVT-TT-001
// Spec: EVT-TT-001
#[test]
fn executes_evt_tt_001() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/events/time-trials.feature"
        )),
        "EVT-TT-001",
        || {
            (
                Content::new(
                    time_trial_event(9000),
                    "SpeedWall_TimeTrial".into(),
                    nfs_services::speedwall::Layout::TimeRep,
                )
                .unwrap(),
                Vec::new(),
            )
        },
        |(trial, outcomes), keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "a solo time trial defines a target time and separate passed and failed rewards",
                ) => {
                    assert_eq!(trial.family(), Family::TimeTrial);
                    assert!(!trial.has_state(State::Positions));
                    assert_eq!(trial.event().game_mode.target_time, Some(100.));
                }
                (
                    "When",
                    "the driver finishes just before, exactly on or just after the target",
                ) => {
                    for race_ms in [99_999, 100_000, 100_001] {
                        let finish = Finish {
                            race_ms,
                            position: 1,
                            participants: 1,
                            score: None,
                        };
                        let paid = trial.rewards_for_finish(finish).unwrap();
                        outcomes.push((
                            trial.speedwall_position(finish).unwrap(),
                            paid.cash,
                            paid.rep,
                        ));
                    }
                }
                (
                    "Then",
                    "the first two finishes earn the passed rewards and the late finish earns the failed cash and REP",
                ) => {
                    assert_eq!(
                        outcomes.as_slice(),
                        [(1, 3000, 9000), (1, 3000, 9000), (0, 750, 1500)]
                    );
                }
                _ => return false,
            }
            true
        },
    );
}
