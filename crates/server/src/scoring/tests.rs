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
