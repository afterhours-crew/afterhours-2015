// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::event_logic::tests::{GAMEPLAY, RACE};
use nfs_content::events::{
    GameMode,
    activities::{LogicOwner, ModeLogic},
    lifecycle::{
        Endpoint as State, Lifecycle, Transition, TransitionConfiguration, TransitionKind,
    },
};
use nfs_world::replication::entity::{Initial, Kind, creation::Asset};

pub(crate) const MODE: &str = "gameplay/collectibles/donutgamemode";
pub(crate) const HUD: &str = "gameplay/collectibles/donuthudlogic";
pub(crate) const ADD: &str = "gameplay/collectibles/addparticipanttosetlogic";
pub(crate) const LOGIC: &str = "gameplay/collectibles/donutparticipantlogic";
/// The constructed spot's launcher serializer.
pub(crate) const LAUNCHER: usize = 8;

fn field(kind: Kind, class: &str, binding: Option<Binding>) -> Field {
    Field {
        kind,
        class: class.into(),
        asset: MODE.into(),
        object: 1,
        binding,
        mirrors: None,
    }
}
fn layout(
    blueprint: &str,
    type_id: u16,
    local_index: u16,
    sub_id: u32,
    fields: Vec<Field>,
) -> Layout {
    Layout {
        blueprint: blueprint.into(),
        asset: Asset {
            bundle: 9,
            type_id,
            local_index,
        },
        catalog: vec![(3399, 1), (3404, 4)],
        bus_count: 1,
        sub_id,
        occurrence: 0,
        fields,
    }
}
fn scene(serializer: usize) -> Option<Binding> {
    Some(Binding::Scene {
        content_key: RACE,
        serializer,
    })
}

/// The installed donut mode's shape (`donutgamemode`, E1285 Donut_009):
/// root, states A and B, a spot channel reference, a channel, the root
/// channel, the event details reference and the A -> B transition; the
/// spot's HUD and add-to-set logics and the mode's participant logic.
pub(crate) fn donut_mode() -> LaunchedMode {
    let reference = "LinkedSchematicChannelReferenceEntityData";
    let gm = vec![
        field(Kind::GameModeRoot, "GameModeEntityData", None),
        field(Kind::RpcReferences, "GameModeStateEntityData", None),
        field(Kind::RpcReferences, "GameModeStateEntityData", None),
        field(Kind::RpcReference, reference, scene(5)),
        field(Kind::Rpc, "LinkedSchematicChannelEntityData", None),
        field(
            Kind::RpcReference,
            reference,
            Some(Binding::Scene {
                content_key: GAMEPLAY,
                serializer: 4,
            }),
        ),
        field(
            Kind::RpcReference,
            "EventDetailsChannelReferenceEntityData",
            scene(7),
        ),
        field(Kind::Rpc, "TriggeredParticipantTransitionEntityData", None),
    ];
    let lifecycle = Lifecycle {
        imports: BTreeMap::new(),
        bindings: Default::default(),
        initial: 1,
        final_state: 2,
        root_state: None,
        states: vec![],
        transitions: vec![Transition {
            serializer: 7,
            kind: TransitionKind::Triggered,
            sources: vec![State {
                serializer: 1,
                port: 0,
            }],
            target: Some(State {
                serializer: 2,
                port: 0,
            }),
            configuration: TransitionConfiguration::Default,
        }],
        registered_states: vec![],
        registered_transitions: vec![],
    };
    let logic = |blueprint: &str, local_index, sub_id, owner, fields| ModeLogic {
        layout: layout(blueprint, 3404, local_index, sub_id, fields),
        owner,
        sets: vec![],
        screenshot: vec![],
    };
    let root = || field(Kind::Root, "ParticipantLogicEntityData", None);
    let template = crate::activities::replication::tests::speed_run_mode(
        1,
        crate::activities::replication::tests::RACE_PLACE,
    )
    .game_mode;
    LaunchedMode {
        sequences: vec![],
        categories: Some(BTreeSet::from([42])),
        scene: "constructed/d2_donuts".into(),
        scene_content_key: RACE,
        launcher: LAUNCHER,
        game_mode: GameMode {
            layout: layout(MODE, 3399, 0, 2, gm),
            root_bindings: [(GAMEPLAY, 1), (GAMEPLAY, 2), (GAMEPLAY, 3)],
            lifecycle,
            checkpoints: vec![],
            ..template
        },
        logics: vec![
            logic(
                HUD,
                1,
                15,
                LogicOwner::Scene,
                vec![
                    root(),
                    field(Kind::RpcReference, reference, scene(4)),
                    field(Kind::BoolProperty, "SyncedBoolEntityData", None),
                    field(Kind::I32Property, "SyncedIntEntityData", None),
                ],
            ),
            logic(
                ADD,
                3,
                14,
                LogicOwner::Scene,
                vec![root(), field(Kind::RpcReference, reference, scene(9))],
            ),
            logic(
                LOGIC,
                0,
                1,
                LogicOwner::GameMode,
                vec![
                    root(),
                    field(
                        Kind::RpcReference,
                        reference,
                        Some(Binding::GameMode { serializer: 4 }),
                    ),
                ],
            ),
        ],
    }
}

fn spot() -> Spot {
    let mut spot = crate::collectibles::tests::content().spots()[0].clone();
    spot.mode = Some(donut_mode());
    spot
}

fn initial(creation: &Creation) -> &[Initial] {
    creation.body.initial.as_deref().unwrap()
}

#[test]
fn the_donut_mode_starts_its_participant_in_state_a_and_its_logics_bind_their_owners() {
    let spot = spot();
    let key = spot.key;
    let modes = Modes::new(&[spot]).unwrap();
    let (mut players, _, participant) = crate::event_logic::tests::world();
    let world = players.objects();
    let mode = modes.game_mode(key, world, participant, 2513.3).unwrap();
    assert_eq!(mode.prefix.blueprint, world.scene(GAMEPLAY).unwrap());
    assert_eq!((mode.prefix.sub_id, mode.prefix.asset.type_id), (2, 3399));
    let fields = initial(&mode);
    let Initial::GameModeRoot(root) = &fields[0] else {
        panic!("root")
    };
    assert_eq!(root.participants, vec![participant]);
    // State A holds the participant, state B starts empty.
    let members: Vec<_> = fields
        .iter()
        .filter_map(|f| match f {
            Initial::RpcReferences { references, .. } => Some(references.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(members, [vec![participant], vec![]]);
    assert_eq!(modes.states(key), Some((1, Some(2))));
    // Spot logics: the spot scene as blueprint, the spawner's sub-ID.
    let hud = modes.logic_index(key, HUD).unwrap();
    let values = |_: usize, f: &Field| match f.kind {
        Kind::BoolProperty => Some(Value::Bool(true)),
        Kind::I32Property => Some(Value::Int(3)),
        _ => None,
    };
    let creation = modes
        .logic(key, hud, world, participant, None, &values)
        .unwrap();
    assert_eq!(creation.prefix.blueprint, world.scene(RACE).unwrap());
    assert_eq!(creation.prefix.sub_id, 15);
    assert!(
        initial(&creation)
            .iter()
            .any(|f| matches!(f, Initial::BoolProperty(Some(true))))
    );
    assert!(
        initial(&creation)
            .iter()
            .any(|f| matches!(f, Initial::I32Property(Some(3))))
    );
    let gm = players
        .spawn_entities(vec![mode], modes.creation_content().unwrap())
        .unwrap()
        .remove(0)
        .id;
    let world = players.objects();
    // The mode's participant logic: the mode as blueprint, bound to it.
    let logic = modes.logic_index(key, LOGIC).unwrap();
    let creation = modes
        .logic(key, logic, world, participant, Some(gm), &|_, _| None)
        .unwrap();
    assert_eq!((creation.prefix.blueprint, creation.prefix.sub_id), (gm, 1));
    assert!(
        modes
            .logic(key, logic, world, participant, None, &|_, _| None)
            .is_err()
    );
    // The launcher learns the mode; state calls address the mode's states.
    let launch = modes.launcher_call(key, world, gm).unwrap();
    assert_eq!(
        (
            launch.target,
            launch.selector,
            launch.method,
            launch.reference
        ),
        (
            world.scene(RACE).unwrap(),
            world.scene_endpoint(RACE, LAUNCHER).unwrap().1,
            4,
            Some(gm)
        )
    );
    let leave = modes
        .mode_call(key, world, gm, 1, 1, Some(participant))
        .unwrap();
    assert_eq!((leave.target, leave.selector, leave.method), (gm, 1, 1));
    let root = modes.mode_call(key, world, gm, 0, 7, None).unwrap();
    assert_eq!((root.selector, root.method, root.reference), (0, 7, None));
    assert!(modes.game_mode(key + 1, world, participant, 1.).is_err());
}

/// The installed donor mode's lifecycle shape (`donorcargamemode`): the
/// initial `UpdateableParticipantStateEntityData` at serializer 2 and the
/// transition into the `GameModeStateEntityData` at serializer 1.
pub(crate) fn donor_mode() -> LaunchedMode {
    let mut mode = donut_mode();
    mode.game_mode.layout.fields[2].class = "UpdateableParticipantStateEntityData".into();
    let lifecycle = &mut mode.game_mode.lifecycle;
    lifecycle.initial = 2;
    lifecycle.final_state = 1;
    lifecycle.transitions[0].sources[0].serializer = 2;
    lifecycle.transitions[0].target = Some(State {
        serializer: 1,
        port: 0,
    });
    mode
}

/// Official E1285, 8/8 donor-car mode creations: the root lists no
/// participant and sets its flag, the participant is only in selector 1;
/// the donut mode keeps `[P]`, false and its initial state.
#[test]
fn donor_mode_root_holds_no_participant_and_sets_its_flag() {
    let mut spot = spot();
    spot.mode = Some(donor_mode());
    let key = spot.key;
    let modes = Modes::new(&[spot]).unwrap();
    let (players, _, participant) = crate::event_logic::tests::world();
    let world = players.objects();
    assert_eq!(modes.donor_state(key), Some(1));
    let mode = modes
        .donor_game_mode(key, world, participant, 2542.0)
        .unwrap();
    let fields = initial(&mode);
    let Initial::GameModeRoot(root) = &fields[0] else {
        panic!("root")
    };
    assert!(root.participants.is_empty());
    assert!(root.flag);
    let members: Vec<_> = fields
        .iter()
        .filter_map(|f| match f {
            Initial::RpcReferences { rpc, references } => Some((rpc.selector, references.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(members, [(1, vec![participant]), (2, vec![])]);
    mode.encode(modes.creation_content().unwrap()).unwrap();
    // The donut mode is unchanged: [P], false, its initial state.
    let donut = Modes::new(&[self::spot()]).unwrap();
    let mode = donut.game_mode(key, world, participant, 1.).unwrap();
    let Initial::GameModeRoot(root) = &initial(&mode)[0] else {
        panic!("root")
    };
    assert_eq!(
        (root.participants.clone(), root.flag),
        (vec![participant], false)
    );
    // A mode without a transition into a state has no donor state.
    let mut spot = self::spot();
    spot.mode
        .as_mut()
        .unwrap()
        .game_mode
        .lifecycle
        .transitions
        .clear();
    let modes = Modes::new(&[spot]).unwrap();
    assert_eq!(modes.donor_state(key), None);
    assert!(modes.donor_game_mode(key, world, participant, 1.).is_err());
}
