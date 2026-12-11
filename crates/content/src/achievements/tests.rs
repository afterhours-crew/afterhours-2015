// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Proposal: specs/proposals/rep-level-achievement-calls.md. Constructed
//! calculators only; the installed one is read by the ignored test.
use super::*;
use nfs_frostbite::ebx::Fields;

fn object(class: &str, fields: Vec<(&str, Value)>) -> Object {
    Object {
        class: class.into(),
        guid: None,
        fields: Fields(fields.into_iter().map(|(n, v)| (n.into(), v)).collect()),
    }
}
fn at(index: usize) -> Value {
    Value::Pointer(Pointer::Internal(index))
}
fn event(source: usize, source_event: u32, target: usize, target_event: u32) -> Value {
    let id = |n: u32| Value::Struct(Fields(vec![("Id".into(), Value::Int32(n as i32))]));
    Value::Struct(Fields(vec![
        ("Source".into(), at(source)),
        ("Target".into(), at(target)),
        ("SourceEvent".into(), id(source_event)),
        ("TargetEvent".into(), id(target_event)),
    ]))
}
fn property(source: usize, target: usize, field: u32) -> Value {
    Value::Struct(Fields(vec![
        ("Source".into(), at(source)),
        ("Target".into(), at(target)),
        ("SourceFieldId".into(), Value::Int32(1)),
        ("TargetFieldId".into(), Value::Int32(field as i32)),
    ]))
}

/// Objects: 0 root, 1 level, 2 splitter, 3 and 4 compares (bounds 10 and
/// 25), 5 and 6 entities, 7 a changed-property node that fires the compares
/// directly in another order (as the installed sixth one does).
fn calculator(events: Vec<Value>, properties: Vec<Value>) -> Vec<Object> {
    vec![
        object(
            "ParticipantLogicBlueprint",
            vec![
                ("PropertyConnections", Value::Array(properties)),
                ("EventConnections", Value::Array(events)),
            ],
        ),
        object(LEVEL, vec![]),
        object(SPLITTER, vec![]),
        object(COMPARE, vec![("B", Value::Int32(10))]),
        object(COMPARE, vec![("B", Value::Int32(25))]),
        object(ENTITY, vec![]),
        object(ENTITY, vec![]),
        object("PropertyChangedEntityData", vec![]),
    ]
}
fn events() -> Vec<Value> {
    vec![
        event(4, REACHED, 6, AWARD),
        event(3, REACHED, 5, AWARD),
        event(7, 613_089_920, 4, IN),
        event(7, 613_089_920, 3, IN),
        event(2, 0xf7ce_097f, 3, IN),
        event(2, 0xf7ce_097f, 4, IN),
    ]
}
fn properties() -> Vec<Value> {
    vec![property(1, 3, A), property(1, 4, A), property(7, 3, 99)]
}

#[test]
fn bounds_follow_the_splitter_order_with_each_compare_s_own_entity() {
    assert_eq!(
        level_steps(&calculator(events(), properties())).unwrap(),
        [(10, 5), (25, 6)]
    );
}

#[test]
fn a_calculator_that_is_not_the_read_shape_is_refused() {
    // An entity fired by another event, or by something that is no compare.
    let mut other_event = events();
    other_event[0] = event(4, REACHED, 6, AWARD + 1);
    let mut other_source = events();
    other_source[1] = event(7, REACHED, 5, AWARD);
    // A compare the splitter does not fire.
    let mut unfired = events();
    unfired.pop();
    // Bounds that fall in the splitter's order.
    let mut falling = events();
    falling.swap(4, 5);
    // A compare whose A is not the shared level.
    let lone = vec![property(1, 3, A), property(7, 4, A)];
    let absent = vec![property(7, 3, 99)];
    for (events, properties) in [
        (other_event, properties()),
        (other_source, properties()),
        (unfired, properties()),
        (falling, properties()),
        (events(), lone),
        (events(), absent),
    ] {
        assert!(level_steps(&calculator(events, properties)).is_err());
    }
    // An entity nothing fires.
    let mut extra = calculator(events(), properties());
    extra.push(object(ENTITY, vec![]));
    assert!(level_steps(&extra).is_err());
}

/// The installed calculator: bounds 10, 25, 50 and 70; the level 10 bound
/// awards `gameplay/achievements/reachreplev10`, flat index 6 of 47 (the
/// official call carries bundle 1, flat 6: mro-easy 385.642 s, spike-easy
/// 1,581.581 s).
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR for the complete supported installation"]
fn installed_level_achievements() {
    let game = std::env::var_os("AFTERHOURS_GAME_DIR").expect("AFTERHOURS_GAME_DIR");
    let mut index =
        AssetIndex::open(std::path::Path::new(&game), &crate::Options::default()).unwrap();
    let read = index.level_achievements().unwrap();
    assert_eq!(read.bundle, index.message_catalog().unwrap().bundle);
    assert_eq!(
        read.awards.iter().map(|a| a.level).collect::<Vec<_>>(),
        [10, 25, 50, 70]
    );
    assert_eq!(read.awards[0].flat, 6);
    let registered = index.registered_objects(GAMEPLAY, DATA).unwrap();
    assert_eq!(registered.len(), 47);
    for (award, name) in read.awards.iter().zip([
        "gameplay/achievements/reachreplev10",
        "gameplay/achievements/reachreplev25",
        "gameplay/achievements/reachreplev50",
        "gameplay/achievements/reachreplev70",
    ]) {
        assert_eq!(registered[usize::from(award.flat)].0.to_lowercase(), name);
    }
    let bindings = index.scene_bindings(GAMEPLAY).unwrap();
    assert_eq!(
        bindings
            .iter()
            .filter(|b| b.serializer == read.manager)
            .map(|b| b.class.as_str())
            .collect::<Vec<_>>(),
        [MANAGER]
    );
}
