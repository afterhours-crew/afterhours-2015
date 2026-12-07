// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use nfs_content::participant_logic::{Channel, Field as LayoutField, Layout, Owner};
use nfs_world::replication::entity::creation::Asset;
use nfs_world::scoring::program::{Behavior, Identity, Node, Program};

fn node(index: u32, class: &str, behavior: Behavior) -> Node {
    Node {
        identity: Identity {
            asset: "test".into(),
            index,
            instances: vec![],
        },
        class: class.into(),
        created: true,
        events: true,
        properties: true,
        forward: None,
        defaults: vec![],
        behavior,
    }
}

/// Root(0) + SyncedFloat(1) + SyncedBool(2) + NearMiss rpc(3) + Collision rpc_bool(4).
fn participant(local_index: u16) -> Participant {
    let program = Program {
        nodes: vec![
            node(0, "ParticipantLogicEntityData", Behavior::Inert),
            node(
                1,
                "SyncedFloatEntityData",
                Behavior::Synced(synced::Kind::Float),
            ),
            node(
                2,
                "SyncedBoolEntityData",
                Behavior::Synced(synced::Kind::Boolean),
            ),
            node(3, "RaceVehicleNearMissQueryEntityData", Behavior::NearMiss),
            node(
                4,
                "RaceVehicleCollisionQueryEntityData",
                Behavior::Collision(nfs_world::scoring::collision::Outputs {
                    querying: false,
                    value: false,
                    suppress_equal_querying: true,
                }),
            ),
        ],
        cells: vec![],
        connections: vec![],
        startup: vec![],
        unmodeled: vec![],
    };
    let kinds = [
        Kind::Root,
        Kind::FloatProperty,
        Kind::BoolProperty,
        Kind::Rpc,
        Kind::RpcBool,
    ];
    Participant {
        blueprint: format!("test/{local_index}"),
        program: Arc::new(program),
        layout: Layout {
            asset: Asset {
                bundle: 4,
                type_id: 10,
                local_index,
            },
            catalog: vec![(10, 4)],
            scene_content_key: 101,
            owner: Owner::Scene,
            bus_count: 1,
            fields: kinds
                .iter()
                .map(|kind| LayoutField {
                    kind: *kind,
                    channel: None::<Channel>,
                })
                .collect(),
        },
        fields: kinds
            .iter()
            .enumerate()
            .map(|(i, kind)| Field {
                node: i as u16,
                serializer: i,
                kind: *kind,
            })
            .collect(),
        bus_entities: vec![Some(1)],
    }
}

pub(crate) fn content() -> Content {
    let categories = [
        (10, Category::Total),
        (11, Category::Build),
        (12, Category::Crew),
        (13, Category::Outlaw),
        (14, Category::Speed),
        (15, Category::Style),
    ]
    .into_iter()
    .collect();
    Content::new(Arc::new(ScoringContent {
        acquisition: participant(0),
        scoring: participant(1),
        ai: ai(),
        categories,
    }))
    .unwrap()
}

/// `content()` whose acquisition and free-roam participants can be created
/// on a world with scene 101: their synced values and query outputs have
/// cells, as the installed programs do.
pub(crate) fn content_with_free_roam_cells() -> Content {
    use nfs_world::scoring::properties::{Definition, Kind as Cell, Port};
    let mut installed = content().installed().clone();
    for part in [&mut installed.acquisition, &mut installed.scoring] {
        let program = Arc::make_mut(&mut part.program);
        for (node, kind, value) in [
            (1, Cell::Float, Value::Float(0.)),
            (2, Cell::Boolean, Value::Boolean(false)),
        ] {
            program.cells.push(Definition {
                kind,
                initial: Some(value),
                ports: vec![Port {
                    node,
                    field: synced::OUT,
                }],
                listeners: vec![],
            });
        }
        for field in [0xad59_4576, 0x445f_266b, 0xd70a_7f0c, 0xd887_31d6] {
            program.cells.push(Definition {
                kind: Cell::Float,
                initial: Some(Value::Float(0.)),
                ports: vec![Port { node: 3, field }],
                listeners: vec![],
            });
        }
    }
    Content::new(Arc::new(installed)).unwrap()
}

fn ai() -> nfs_content::scoring::ai_deployment::Deployment {
    nfs_content::scoring::ai_deployment::Deployment {
        participant: participant(2),
        eligibility: serde_json::from_value(serde_json::json!({
            "ops": [{"Fact": {"States": [{"scene_key": 101, "serializer": 3}]}}],
            "ranges": [], "empty_sets": []
        }))
        .unwrap(),
        membership: vec![],
        pacing: vec![],
        boolean_sets: vec![],
    }
}

#[test]
fn ai_uses_its_own_program_binding_and_updates() {
    let content = content();
    assert!(!Which::Ai.is_event());
    assert!(!Which::Ai.event_owned() && !Which::Scoring.event_owned());
    assert!(Which::EventLogic(7).event_owned() && !Which::EventLogic(7).is_event());
    assert!(!Which::FREE_ROAM.contains(&Which::Ai));
    assert!(Arc::ptr_eq(
        content.program(Which::Ai).unwrap(),
        &content.installed.ai.participant.program
    ));
    assert!(!Arc::ptr_eq(
        content.program(Which::Ai).unwrap(),
        content.program(Which::Scoring).unwrap()
    ));
    assert_eq!(content.binding(Which::Ai).unwrap().asset().local_index, 2);
    let RecordUpdate::Entity { binding, fields } = content
        .update(Which::Ai, &[(1, Value::Float(7.))])
        .unwrap()
        .unwrap()
    else {
        panic!("AI entity update")
    };
    assert_eq!(binding.asset().local_index, 2);
    assert_eq!(
        fields[1],
        Some(EntityUpdate::FloatProperty(Some(7f32.to_bits())))
    );
    let mut broken = content.installed().clone();
    broken.ai.participant.layout.asset.bundle += 1;
    assert!(Content::new(Arc::new(broken)).is_err());
}

#[test]
fn authored_event_updates_keep_their_own_binding_and_unknown_ids_fail() {
    let mut content = content();
    for (id, local_index) in [(11, 0), (22, 1)] {
        let participant = participant(local_index);
        let scoring = EventScoring {
            blueprint: format!("constructed/event_{id}"),
            program: participant.program,
            fields: participant.fields,
            bus_entities: participant.bus_entities,
            categories: content.installed.categories.clone(),
            properties: vec![],
        };
        let creation = content.creation.clone();
        content = content
            .with_authored_event(id, scoring, &creation, participant.layout.asset)
            .unwrap();
    }
    for (id, index) in [(11, 0), (22, 1)] {
        let which = content.event_kind(id).unwrap();
        assert_eq!(which, Which::EventFor(id));
        let RecordUpdate::Entity { binding, .. } = content
            .update(which, &[(1, Value::Float(123.))])
            .unwrap()
            .unwrap()
        else {
            panic!("entity update")
        };
        assert_eq!(binding.asset().local_index, index);
    }
    assert!(content.event_kind(33).is_none());
    assert!(content.program(Which::EventFor(33)).is_err());
    assert!(content.binding(Which::Event).is_err());
    let original = content.events[&11].scoring.clone();
    let creation = content.creation.clone();
    let asset = content.binding(Which::EventFor(11)).unwrap().asset();
    assert!(
        content
            .clone()
            .with_authored_event(11, original, &creation, asset)
            .is_err()
    );
    assert_eq!(content.event_kind(11), Some(Which::EventFor(11)));
}

// Spec: REP-SPD-001 (partly: a Speed award contributes its points to the category credit; the road-speed trigger is observed live)
#[test]
fn credit_sums_per_category_and_rejects_unknown_or_negative_keepers() {
    let content = content();
    let award = |keeper, amount| Award {
        keeper,
        participant: 1,
        amount,
    };
    let credit = content
        .credit(&[award(10, 300), award(14, 200), award(14, 100), award(15, 0)])
        .unwrap()
        .unwrap();
    assert_eq!(
        (credit.total, credit.speed, credit.style, credit.build),
        (300, 300, 0, 0)
    );
    assert_eq!(content.credit(&[award(10, 0), award(15, 0)]).unwrap(), None);
    assert_eq!(content.credit(&[]).unwrap(), None);
    assert!(content.credit(&[award(99, 5)]).is_err());
    assert!(content.credit(&[award(10, 5), award(10, -6)]).is_err());
    assert!(
        content
            .credit(&[award(10, i32::MAX), award(10, i32::MAX)])
            .is_err()
    );
}

#[test]
fn updates_map_dirty_values_to_serializer_fields_with_their_kinds() {
    let content = content();
    let update = content
        .update(
            Which::Scoring,
            &[(2, Value::Boolean(true)), (1, Value::Float(2.5))],
        )
        .unwrap()
        .unwrap();
    let RecordUpdate::Entity { binding, fields } = update else {
        panic!("entity update");
    };
    assert_eq!(binding.asset().local_index, 1);
    assert_eq!(
        fields,
        vec![
            None,
            Some(EntityUpdate::FloatProperty(Some(2.5f32.to_bits()))),
            Some(EntityUpdate::BoolProperty(Some(true))),
            None,
            None
        ]
    );
    assert!(content.update(Which::Scoring, &[]).unwrap().is_none());
    assert!(
        content
            .update(Which::Scoring, &[(1, Value::Boolean(true))])
            .is_err()
    );
    assert!(
        content
            .update(Which::Scoring, &[(3, Value::Float(1.0))])
            .is_err()
    );
    assert!(
        content
            .update(Which::Scoring, &[(9, Value::Float(1.0))])
            .is_err()
    );
}

#[test]
fn content_requires_one_shared_catalog() {
    let mut other = participant(1);
    other.layout.asset.bundle = 5;
    assert!(
        Content::new(Arc::new(ScoringContent {
            acquisition: participant(0),
            scoring: other,
            ai: ai(),
            categories: BTreeMap::new(),
        }))
        .is_err()
    );
}

#[test]
fn synchronized_string_replication_preserves_empty_and_utf8_bytes() {
    use nfs_world::scoring::value::Text;
    let mut part = participant(1);
    part.fields[1].kind = Kind::StringProperty;
    part.layout.fields[1].kind = Kind::StringProperty;
    let content = Content::new(Arc::new(ScoringContent {
        acquisition: participant(0),
        scoring: part,
        ai: ai(),
        categories: BTreeMap::new(),
    }))
    .unwrap();
    for text in ["", "event/ö", "In The Driver's Seat"] {
        let value = Value::Text(Text::new(text).unwrap());
        let update = content
            .update(Which::Scoring, &[(1, value)])
            .unwrap()
            .unwrap();
        let RecordUpdate::Entity { fields, .. } = update else {
            panic!("entity update")
        };
        assert_eq!(
            fields[1],
            Some(EntityUpdate::StringProperty(Some(text.as_bytes().to_vec())))
        );
        assert!(
            fields
                .iter()
                .enumerate()
                .all(|(i, field)| i == 1 || field.is_none())
        );
    }
    assert!(
        content
            .update(Which::Scoring, &[(1, Value::Integer(0))])
            .is_err()
    );
}

/// The constructed content with an event driving-style participant whose
/// root disable awards `amount` to the Total and Style keepers (fields 10
/// and 15), as the installed bank splitter credits a pending style chain.
pub(crate) fn content_with_event_bank(amount: i32) -> Content {
    use nfs_world::scoring::{
        events::{Connection, Delivery, Endpoint},
        program::{Keeper, Step},
        score,
    };
    let program = Program {
        nodes: vec![
            node(0, "ParticipantLogicEntityData", Behavior::Inert),
            node(
                1,
                "ScoreEntityData",
                Behavior::Score {
                    default: amount,
                    context: 2,
                },
            ),
            node(
                2,
                "ScoreContextEntityData",
                Behavior::ScoreContext {
                    participant_provider: 0,
                    keepers: vec![Keeper { node: 0, field: 10 }, Keeper { node: 0, field: 15 }],
                },
            ),
        ],
        cells: vec![],
        connections: vec![Connection {
            source: Endpoint {
                node: 0,
                // The participant root's disable notification (`ROOT_DISABLED`).
                event: 0xfc4b_bbb4,
            },
            target: Endpoint {
                node: 1,
                event: score::AWARD,
            },
            delivery: Delivery::Local,
        }],
        startup: vec![
            Step::Bind(1),
            Step::Bind(2),
            Step::Activate(1),
            Step::Activate(2),
        ],
        unmodeled: vec![],
    };
    let content = content();
    let base = participant(1);
    let scoring = EventScoring {
        blueprint: "constructed/eventdrivingstyle".into(),
        program: Arc::new(program),
        fields: vec![],
        bus_entities: vec![],
        categories: content.installed.categories.clone(),
        properties: vec![],
    };
    let creation = content.creation.clone();
    content
        .with_event(scoring, &creation, base.layout.asset)
        .unwrap()
}

/// A Gameplay scene under the installed key whose serializers 1..=6 are
/// RPCs; returns their selectors.
pub(crate) fn add_keeper_scene(players: &mut Players, level: u16) -> [u16; 6] {
    use nfs_world::replication::sublevel::{
        self, Content as SceneContent, Kind as SceneKind, Profile, ordinary,
    };
    let key = nfs_content::assets::scene_key("levels/genesis01/gameplay");
    let mut kinds = vec![SceneKind::Rpc; 7];
    kinds[0] = SceneKind::Noop;
    let profiles = SceneContent::new(vec![(key, Profile::new(false, &kinds).unwrap())]).unwrap();
    let profile = profiles.profile(key).unwrap();
    let creation = ordinary::creation(
        level,
        key,
        None,
        Serial::new(0).unwrap(),
        &ordinary::unpopulated(profile).unwrap(),
        &profiles,
    )
    .unwrap();
    players
        .create_scenes(&[level], vec![creation], &profiles)
        .unwrap();
    let scene = players.objects().scene(key).unwrap();
    let Some(Initial::SubLevel { fields, .. }) = players.objects().get(scene).map(|o| &o.initial)
    else {
        panic!("gameplay scene")
    };
    std::array::from_fn(|i| fields[i + 1].clone())
        .map(|f: sublevel::Initial| f.rpc().unwrap().selector)
}

/// The keeper fields 10..15 (Total, Build, Crew, Outlaw, Speed, Style) on
/// serializers 1..=6, sent in the official category order (Total, Crew,
/// Outlaw, Build, Speed, Style), which is not serializer order.
pub(crate) fn with_keeper_scene(content: Content, selectors: [u16; 6]) -> Content {
    let keepers: BTreeMap<u32, usize> = (10..16).map(|f| (f, (f - 9) as usize)).collect();
    let table: Vec<(u32, u16)> = [10, 12, 13, 11, 14, 15]
        .into_iter()
        .map(|f| (f, selectors[(f - 10) as usize]))
        .collect();
    content.with_keeper_table(keepers, &table).unwrap()
}

#[test]
fn keepers_follow_the_table_order_and_the_table_must_name_every_keeper() {
    let selectors = [21, 22, 23, 24, 25, 26];
    let content = with_keeper_scene(content(), selectors);
    let order: Vec<_> = content
        .keepers()
        .iter()
        .map(|k| (k.category, k.serializer, k.selector))
        .collect();
    assert_eq!(
        order,
        [
            (Category::Total, 1, 21),
            (Category::Crew, 3, 23),
            (Category::Outlaw, 4, 24),
            (Category::Build, 2, 22),
            (Category::Speed, 5, 25),
            (Category::Style, 6, 26),
        ]
    );
    let keepers: BTreeMap<u32, usize> = (10..16).map(|f| (f, (f - 9) as usize)).collect();
    // The official table names the installed keeper links, not these: the
    // attachment fails rather than falling back to serializer order.
    assert!(content.clone().with_keepers(keepers.clone()).is_err());
    let short: Vec<(u32, u16)> = (10..15).map(|f| (f, f as u16)).collect();
    assert!(
        content
            .clone()
            .with_keeper_table(keepers.clone(), &short)
            .is_err()
    );
    let twice: Vec<(u32, u16)> = [10, 10, 12, 13, 14, 15].map(|f| (f, f as u16)).to_vec();
    assert!(
        content
            .clone()
            .with_keeper_table(keepers.clone(), &twice)
            .is_err()
    );
    let same_selector: Vec<(u32, u16)> = (10..16).map(|f| (f, 1)).collect();
    assert!(
        content
            .clone()
            .with_keeper_table(keepers, &same_selector)
            .is_err()
    );
    // The official table: Total, Crew, Outlaw, Build, Speed, Style on s58,
    // s66, s67, s65, s63, s64 (E1288, 482 of 482 official groups).
    assert_eq!(KEEPER_ORDER.map(|(_, s)| s), [58, 66, 67, 65, 63, 64]);
}
