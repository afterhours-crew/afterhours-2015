// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use nfs_protocol::world::rpc::Serial;
use nfs_world::{
    logic::EntityRef,
    replication::{
        entity::{
            Body, Initial, Kind, Profile, Rpc, Update,
            creation::{Creation, Prefix},
        },
        players::Request,
        sublevel,
    },
    sequences::Component,
};

pub(crate) fn fixture() -> (Players, Authored, Owner, Owner) {
    let mut players = Players::default();
    add_scene(&mut players, 1);
    let mut join = |connection, persona| {
        let player = players
            .create(
                connection,
                persona,
                Request {
                    name: b"Driver".to_vec(),
                    flag: false,
                    slot: 0,
                },
            )
            .unwrap()
            .unwrap()
            .id;
        Owner {
            connection,
            persona,
            participant: players
                .join(connection, persona, player)
                .unwrap()
                .unwrap()
                .id,
        }
    };
    let a = join(3, 10);
    let b = join(5, 20);
    for owner in [a, b] {
        add_participant(&mut players, owner.participant);
    }
    (players, authored(), a, b)
}
/// The fixture's sequence manager scene (content key 7) as level `id`.
pub(crate) fn add_scene(players: &mut Players, id: u16) {
    let scene_content = sublevel::Content::new(vec![(
        7,
        sublevel::Profile::new(
            false,
            &[
                sublevel::Kind::Noop,
                sublevel::Kind::Noop,
                sublevel::Kind::Rpc,
            ],
        )
        .unwrap(),
    )])
    .unwrap();
    players
        .create_scenes(
            &[id],
            vec![
                sublevel::passive::creation(id, 7, Serial::new(9).unwrap(), &scene_content)
                    .unwrap(),
            ],
            &scene_content,
        )
        .unwrap();
}
/// The fixture's per-participant parent entity (asset (4, 8, 0)) for
// `participant` under the manager scene object `scene`, which the
/// sequences' participant channel names.
pub(crate) fn add_participant(players: &mut Players, participant: u16) {
    let scene = players.objects().scene(7).unwrap();
    let parent = Asset {
        bundle: 4,
        type_id: 8,
        local_index: 0,
    };
    let parent_content = Content::new(
        vec![Catalog::new(4, &[(8, 1), (9, 1)]).unwrap()],
        vec![(
            parent,
            Profile::new(&[Kind::Root, Kind::BoolProperty, Kind::Rpc]).unwrap(),
        )],
    )
    .unwrap();
    {
        players
            .spawn_entities(
                vec![Creation {
                    prefix: Prefix {
                        parent: None,
                        blueprint: scene,
                        sub_id: 1,
                        owner: None,
                        asset: parent,
                    },
                    body: Body {
                        initial: Some(vec![
                            Initial::Root {
                                value: 1,
                                rpc: Rpc {
                                    selector: 0,
                                    serial: Serial::new(1).unwrap(),
                                },
                                reference: participant,
                            },
                            Initial::BoolProperty(Some(false)),
                            Initial::Rpc(Rpc {
                                selector: 1,
                                serial: Serial::new(1).unwrap(),
                            }),
                        ]),
                        updates: vec![Some(Update::Noop), None, Some(Update::Noop)],
                    },
                }],
                &parent_content,
            )
            .unwrap();
    }
}
/// The fixture's authored sequence (manager scene 7, parent (4, 8, 0)).
pub(crate) fn authored() -> Authored {
    let parent = Asset {
        bundle: 4,
        type_id: 8,
        local_index: 0,
    };
    let data = Sequence {
        blueprint: "opening".into(),
        asset: Asset {
            bundle: 4,
            type_id: 9,
            local_index: 0,
        },
        catalog: vec![(8, 1), (9, 1)],
        manager: Component {
            scene_key: 7,
            index: 2,
        },
        embedded_bus: 2,
        bus_count: 1,
        fields: vec![
            Kind::SequenceRoot,
            Kind::RpcReference,
            Kind::RpcOptionalReference,
            Kind::RpcReference,
        ],
        channels: BTreeMap::from([
            (1, Channel::Participant { serializer: 2 }),
            (
                3,
                Channel::Scene {
                    content_key: 7,
                    serializer: 2,
                },
            ),
        ]),
    };
    Authored::new(
        data,
        parent,
        vec![Binding {
            entity: 1,
            event: 37,
            node: 2,
        }],
    )
    .unwrap()
}
fn fields(record: &Record) -> &[Initial] {
    let Some(replication::Initial::Entity { fields, .. }) = &record.initial else {
        panic!()
    };
    fields
}
#[test]
fn mode_bound_sequences_reject_foreign_modes_and_bind_live_mode_selectors() {
    let (mut players, opening, a, b) = fixture();
    let asset = Asset {
        bundle: 4,
        type_id: 10,
        local_index: 0,
    };
    let shape = nfs_world::game_mode::authored::Blueprint::new(
        asset,
        1,
        1,
        &[Kind::GameModeRoot, Kind::RpcReferences, Kind::RpcReference],
    )
    .unwrap();
    let catalog = Content::new(
        vec![Catalog::new(4, &[(10, 1)]).unwrap()],
        vec![(asset, shape.profile().clone())],
    )
    .unwrap();
    let mut roots = vec![];
    for owner in [a, b] {
        let creation = shape
            .creation(
                nfs_world::game_mode::authored::Instance {
                    bindings: [(1, 0); 3],
                    participant: owner.participant,
                    start_seconds: 1.,
                    age_seconds: 0.,
                    laps: 1,
                    waypoints: vec![],
                    members: std::collections::BTreeSet::from([1]),
                    values: Default::default(),
                },
                |_| Ok((1, 0)),
            )
            .unwrap();
        roots.push(players.spawn_entities(vec![creation], &catalog).unwrap()[0].id);
    }
    let sequence = events::Sequence {
        layout: events::Layout {
            blueprint: "test/mode-sequence".into(),
            asset: opening.data.asset,
            catalog: opening.data.catalog.clone(),
            bus_count: 1,
            sub_id: 2,
            occurrence: 0,
            fields: [Kind::SequenceRoot, Kind::RpcReference]
                .into_iter()
                .enumerate()
                .map(|(i, k)| events::Field {
                    kind: k,
                    class: "test".into(),
                    asset: "test".into(),
                    object: i,
                    binding: (i == 1).then_some(ChannelBinding::GameMode { serializer: 2 }),
                    mirrors: None,
                })
                .collect(),
        },
        manager: (7, 2),
        spawner: Some(1),
        goto: None,
        wander: None,
        scripted: None,
    };
    let content = Authored::from_mode(
        &sequence,
        opening.parent,
        asset,
        opening.stop_signals.clone(),
    )
    .unwrap();
    let before = players.objects().snapshot();
    let mut instances = Instances::default();
    assert!(
        instances
            .start_bound(&content, &mut players, a, Some(roots[1]))
            .is_err()
    );
    assert!(
        instances
            .start_bound(&content, &mut players, a, None)
            .is_err()
    );
    assert_eq!(players.objects().snapshot(), before);
    assert_eq!(instances.ghost(a.participant), None);
    let record = instances
        .start_bound(&content, &mut players, a, Some(roots[0]))
        .unwrap()
        .unwrap();
    assert!(
        matches!(&fields(&record)[1],Initial::RpcReference{reference,target_selector:2,..} if *reference==roots[0])
    );
}
#[test]
fn resolves_live_selectors_and_owner_instead_of_serializer_positions_or_fixed_ids() {
    let (mut players, content, a, b) = fixture();
    let mut instances = Instances::default();
    let first = instances.start(&content, &mut players, a).unwrap().unwrap();
    let second = instances.start(&content, &mut players, b).unwrap().unwrap();
    assert_ne!(first.id, second.id);
    assert!(
        matches!(&fields(&first)[0],Initial::SequenceRoot{manager:1,manager_selector:0,sequence:0,participants,..} if participants==&[a.participant])
    );
    assert!(
        matches!(&fields(&second)[0],Initial::SequenceRoot{sequence:1,participants,..} if participants==&[b.participant])
    );
    assert!(matches!(
        &fields(&first)[1],
        Initial::RpcReference {
            target_selector: 1,
            ..
        }
    ));
    assert!(matches!(
        &fields(&first)[3],
        Initial::RpcReference {
            reference: 1,
            target_selector: 0,
            ..
        }
    ));
    assert_ne!(fields(&first)[1], fields(&second)[1]);
    let before = players.objects().snapshot();
    assert!(
        instances
            .start(&content, &mut players, a)
            .unwrap()
            .is_none()
    );
    assert_eq!(players.objects().snapshot(), before);
    assert!(
        instances
            .start(
                &content,
                &mut players,
                Owner {
                    persona: b.persona,
                    ..a
                }
            )
            .is_err()
    );
}
#[test]
fn completion_requires_the_owned_signal_then_stop_and_is_repeat_safe() {
    let (mut players, content, a, b) = fixture();
    let mut instances = Instances::default();
    let ghost = instances
        .start(&content, &mut players, a)
        .unwrap()
        .unwrap()
        .id;
    let call = Completed {
        sequence: ghost,
        participant: a.participant,
    };
    assert!(instances.complete(&mut players, a, call).is_err());
    let signal = |event, player| Message::Reached {
        target: EntityRef { ghost, entity: 1 },
        event,
        player,
    };
    for message in [signal(37, 1), signal(37, 255), signal(38, 0)] {
        assert!(
            instances
                .signal(&content, &players, a, &message)
                .unwrap()
                .is_none()
        );
    }
    assert!(
        instances
            .signal(
                &content,
                &players,
                Owner {
                    persona: b.persona,
                    ..a
                },
                &signal(37, 0)
            )
            .is_err()
    );
    // An uncommitted staged transition (for a full output queue) has no effect.
    let mut staged = instances.clone();
    let expected = staged
        .signal(&content, &players, a, &signal(37, 0))
        .unwrap()
        .unwrap();
    assert!(instances.complete(&mut players, a, call).is_err());
    let stop = instances
        .signal(&content, &players, a, &signal(37, 0))
        .unwrap()
        .unwrap();
    assert_eq!(stop, expected);
    assert_eq!(Stop::decode(stop.encode().unwrap().span()).unwrap(), stop);
    assert!(
        instances
            .signal(&content, &players, a, &signal(37, 0))
            .unwrap()
            .is_none()
    );
    assert!(instances.complete(&mut players, b, call).is_err());
    assert_eq!(
        instances.complete(&mut players, a, call).unwrap(),
        Some(ghost)
    );
    assert!(players.objects().get(ghost).is_none());
    assert_eq!(instances.complete(&mut players, a, call).unwrap(), None);
    assert!(
        instances
            .signal(&content, &players, a, &signal(37, 0))
            .unwrap()
            .is_none()
    );
}
#[test]
fn bad_channel_and_ambiguous_owner_do_not_allocate() {
    let (mut players, mut content, a, _) = fixture();
    content
        .channels
        .insert(1, ChannelBinding::Participant { serializer: 1 });
    let before = players.objects().snapshot();
    let mut instances = Instances::default();
    assert!(instances.start(&content, &mut players, a).is_err());
    assert_eq!(players.objects().snapshot(), before);
    assert_eq!(instances.ghost(a.participant), None);
    content
        .channels
        .insert(1, ChannelBinding::Participant { serializer: 2 });
    let (prefix,initial)=players.objects().iter().find_map(|(_,o)| match &o.initial {
        replication::Initial::Entity{prefix,fields} if prefix.asset==content.parent && matches!(fields[0],Initial::Root{reference,..} if reference==a.participant)=>Some((prefix.clone(),fields.clone())),_=>None,
    }).unwrap();
    let parent_content = Content::new(
        vec![Catalog::new(4, &[(8, 1), (9, 1)]).unwrap()],
        vec![(
            content.parent,
            Profile::new(&[Kind::Root, Kind::BoolProperty, Kind::Rpc]).unwrap(),
        )],
    )
    .unwrap();
    players
        .spawn_entities(
            vec![Creation {
                prefix,
                body: Body {
                    initial: Some(initial),
                    updates: vec![Some(Update::Noop), None, Some(Update::Noop)],
                },
            }],
            &parent_content,
        )
        .unwrap();
    let before = players.objects().snapshot();
    assert_eq!(
        instances.start(&content, &mut players, a),
        Err(Error::DuplicateObject)
    );
    assert_eq!(players.objects().snapshot(), before);
}

#[test]
fn next_story_sequence_requires_owned_completion_and_preserves_other_players() {
    let (mut players, content, a, b) = fixture();
    let mut instances = Instances::default();
    let first = instances
        .start(&content, &mut players, a)
        .unwrap()
        .unwrap()
        .id;
    let other = instances
        .start(&content, &mut players, b)
        .unwrap()
        .unwrap()
        .id;
    assert_eq!(instances.retire_completed(&players, a), Err(Error::Shape));
    assert_eq!(
        instances.retire_completed(
            &players,
            Owner {
                persona: b.persona,
                ..a
            }
        ),
        Err(Error::UnknownObject)
    );
    instances.stop(&content, &players, a).unwrap().unwrap();
    assert_eq!(instances.retire_completed(&players, a), Err(Error::Shape));
    let ack = Completed {
        sequence: first,
        participant: a.participant,
    };
    instances.complete(&mut players, a, ack).unwrap().unwrap();
    instances.retire_completed(&players, a).unwrap();
    let next = instances
        .start(&content, &mut players, a)
        .unwrap()
        .unwrap()
        .id;
    assert_ne!(first, next);
    assert_eq!(
        instances.complete(&mut players, a, ack),
        Err(Error::UnknownObject)
    );
    assert_eq!(instances.ghost(b.participant), Some(other));
    assert!(players.objects().get(other).is_some());
    assert!(players.objects().get(next).is_some());
}

#[test]
fn immediate_stop_is_in_the_creation_and_requires_one_owned_native_ack() {
    let (mut players, content, a, b) = fixture();
    let mut instances = Instances::default();
    let record = instances
        .start_stopped(&content, &mut players, a)
        .unwrap()
        .unwrap();
    assert!(matches!(
        fields(&record)[0],
        Initial::SequenceRoot { stopping: true, .. }
    ));
    assert!(
        instances
            .start_stopped(&content, &mut players, a)
            .unwrap()
            .is_none()
    );
    assert!(instances.stop(&content, &players, a).unwrap().is_none());
    let call = Completed {
        sequence: record.id,
        participant: a.participant,
    };
    assert_eq!(
        instances.complete(&mut players, b, call),
        Err(Error::UnknownObject)
    );
    assert!(players.objects().get(record.id).is_some());
    assert_eq!(
        instances.complete(&mut players, a, call).unwrap(),
        Some(record.id)
    );
    assert_eq!(instances.complete(&mut players, a, call).unwrap(), None);
}
