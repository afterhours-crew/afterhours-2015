// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_world::items::{DefinitionClass as Class, Derived, Item, OWNED};
use serde_json::json;

fn guid(id: u8) -> String {
    format!("{id:02x}").repeat(16)
}
pub(crate) fn fixture() -> (Value, Catalog, Collection) {
    let classes = [
        Class::RaceVehicleItemData,
        Class::RimsItemData,
        Class::RimsItemData,
        Class::TiresItemData,
        Class::TiresItemData,
    ];
    let catalog = Catalog::new(
        classes
            .into_iter()
            .enumerate()
            .map(|(i, c)| ([(i + 1) as u8; 16], c)),
    )
    .unwrap();
    let mut items = BTreeMap::new();
    for (i, class) in classes.into_iter().enumerate() {
        let id = i as u64 + 1;
        let n = match class {
            Class::RaceVehicleItemData => 68,
            Class::RimsItemData => 52,
            _ => 4,
        };
        items.insert(
            id,
            Item {
                id,
                definition: [id as u8; 16],
                owner: if id == 1 { 0 } else { 1 },
                defaults: vec![],
                children: vec![],
                state: OWNED,
                buy_price: 0,
                sell_price: 0,
                derived: Derived::decode(class.layout(), &vec![0; n]).unwrap(),
            },
        );
    }
    items.get_mut(&1).unwrap().children = vec![2, 3, 4, 5];
    let custom=(1..=5).map(|i|json!({"guid":guid(i),"class_name":classes[i as usize-1].name(),"tuning":{},"chassis":
        if i==1{json!({"family":"other"})}else if i<=3{json!({"family":"customization","flag":false,"rim_values":[0.5],"rear":i==3})}else{json!({"family":"customization","flag":false})}
    })).collect::<Vec<_>>();
    let wheels=(2..=5).map(|i|if i<=3{json!({"guid":guid(i),"class_name":"RimsItemData","rear":i==3,"diameter":0.5,"width":0.25,"scale":0.5,"sizes":[0.5],"flag":false})}
        else{json!({"guid":guid(i),"class_name":"TiresItemData","rear":i==5,"alternatives":[[0.5,0.7,0.25]]})}).collect::<Vec<_>>();
    let meshes=(1..=5).map(|i|if i<=1{json!({"guid":guid(i),"class_name":classes[i as usize-1].name(),"kind":"ignore"})}
        else{json!({"guid":guid(i),"class_name":classes[i as usize-1].name(),"kind":"part","guids":[guid(21)],"rim":null})}).collect::<Vec<_>>();
    let mut profile = vec![
        json!({"kind":"root","property_owner":true}),
        json!({"kind":"chassis"}),
        json!({"kind":"part","variants":1}),
    ];
    for kind in [
        "triple_nibbles",
        "bool",
        "wheel",
        "wheel",
        "wheel",
        "wheel",
        "index",
        "tuning",
        "tagged",
        "nibbles_guid",
        "four_bit",
        "appearance",
    ] {
        profile.push(json!({"kind":kind}));
    }
    profile.extend([
        json!({"kind":"mesh","entries":[{"index_bits":2,"extra":"none"}]}),
        json!({"kind":"guid_float"}),
    ]);
    let vehicle = json!({"definitions":[guid(1)],"blueprint":"car/test","bundle":"car/test_bundle","asset":{"type_id":3410,"local_index":0},"catalog":[[3410,1]],
        "profile":profile,"parts":[{"ordinal":2,"variants":1,"networkable":true}],"buses":[{"path":[],"flags":1}],
        "resting":{"mass":0.,"front_axle":1.,"wheelbase":2.,"curve":{"min":[0.,0.],"max":[7.,100.],"points":(0..8).map(|i|[i as f32/7.,0.5]).collect::<Vec<_>>()},"front":[0.,100.,0.1],"rear":[0.,100.,0.1]},
        "team":0,"mode":0,"wheel_baseline":[0.7,0.7],"appearance":{"palettes":([[[0.;3];4];2]),"static_wrap_counts":null},
        "meshes":[{"index_bits":2,"extra":"none","variants":[{"guid":guid(21),"bundle":"wheel/test"}]}],"health":{"maximum":100.,"profile":null}});
    (
        json!({"format":"nfs-vehicle-content","version":1,"build_sha256":BUILD,"vehicles":[vehicle],
        "parts":{"customization":custom,"nos":[],"wheels":wheels,"appearance":[
            {"guid":guid(2),"class_name":"RimsItemData","rear":false},{"guid":guid(3),"class_name":"RimsItemData","rear":true}],"mesh":meshes}}),
        catalog,
        Collection {
            roots: vec![1],
            items,
        },
    )
}
fn request(items: &Collection) -> Request<'_> {
    Request {
        items,
        vehicle: 1,
        locator: [1., 2., 3.],
        basis: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        origin: [0.; 3],
        speed: None,
        connection: Some(3),
        owner: Resource {
            words: [10, 0],
            name: b"Local".to_vec(),
        },
        customization_attached: true,
        placement: Placement::Garage,
        authority_group: 10,
        authority_components: &[100],
    }
}

/// Only a police car fills the slots its items leave open: officially
/// non-police cars do leave slots unselected (469 of 6,172 slots of the
/// outlaw-drag rivals and racers are -1), so a player's or rival's car keeps
/// -1 where no installed part names a variant.
// Proposal: police-car-body-meshes.md PUR-CAR-MESH-001
#[test]
fn a_car_outside_the_police_keeps_its_unnamed_mesh_slots_open() {
    let (mut document, classes, items) = fixture();
    let vehicle = &mut document["vehicles"][0];
    for field in vehicle["profile"].as_array_mut().unwrap() {
        if field["kind"] == "mesh" {
            field["entries"]
                .as_array_mut()
                .unwrap()
                .push(json!({"index_bits":2,"extra":"none"}));
        }
    }
    vehicle["meshes"].as_array_mut().unwrap().push(
        json!({"index_bits":2,"extra":"none","variants":[{"guid":guid(22),"bundle":"body/test"}]}),
    );
    let content = Content::from_json(&document, &classes).unwrap();
    for placement in [
        Placement::Garage,
        Placement::IntroGarage,
        Placement::PlayerWorld,
        Placement::IntroWorld,
        Placement::Rival,
    ] {
        let mut input = request(&items);
        input.placement = placement;
        let body = content
            .construct(input, &mut authority::Registry::default(), |_| Some(12))
            .unwrap();
        let mesh = body
            .updates
            .iter()
            .flatten()
            .find_map(|u| match u {
                Update::Mesh(Some(mesh)) => Some(mesh.clone()),
                _ => None,
            })
            .expect("the car's meshes");
        assert_eq!(
            mesh.meshes.iter().map(|m| m.index).collect::<Vec<_>>(),
            [0, -1],
            "{placement:?}"
        );
    }
}

#[test]
fn opening_car_uses_world_motion_with_separate_nitrous_and_audio_state() {
    let (document, classes, items) = fixture();
    let content = Content::from_json(&document, &classes).unwrap();
    let before = items.clone();
    let construct = |placement| {
        let mut input = request(&items);
        input.placement = placement;
        content
            .construct(input, &mut authority::Registry::default(), |_| Some(12))
            .unwrap()
    };
    let normal = construct(Placement::PlayerWorld);
    let opening = construct(Placement::IntroWorld);
    assert_eq!(normal.creation, opening.creation);
    let profile = &content.definition(&[1; 16]).unwrap().profile;
    for (kind, (normal, opening)) in profile
        .kinds()
        .iter()
        .zip(normal.updates.iter().zip(&opening.updates))
    {
        match kind {
            Kind::Index => {
                assert_eq!(
                    normal,
                    &Some(Update::Index {
                        index: Some(0),
                        value: Some(255)
                    })
                );
                assert_eq!(
                    opening,
                    &Some(Update::Index {
                        index: Some(0),
                        value: Some(0)
                    })
                );
            }
            Kind::NibblesGuid => {
                assert!(matches!(normal, Some(Update::NibblesGuid(Some(v))) if v.tail==[0;6]));
                assert!(
                    matches!(opening, Some(Update::NibblesGuid(Some(v))) if v.tail==INTRO_AUDIO_TAIL)
                );
            }
            _ => assert_eq!(normal, opening),
        }
    }
    assert_eq!(items, before);
    assert_eq!(normal, construct(Placement::PlayerWorld));
}

#[test]
fn equipment_presentation_matches_fresh_inventory_components_and_registers_new_meshes() {
    let (document, classes, mut items) = fixture();
    let content = Content::from_json(&document, &classes).unwrap();
    let mut registrations = registrations::Registry::default();
    registrations.prepare(&["car/test_bundle"]).unwrap();
    let before = registrations.clone();
    let Derived::Rims { primary_paint, .. } = &mut items.items.get_mut(&2).unwrap().derived else {
        panic!()
    };
    *primary_paint = [0.25f32.to_bits(); 3];
    let ready = content
        .equipment(&items, 1, request(&items).owner, &registrations)
        .unwrap();
    assert_eq!(registrations, before);
    assert_eq!(ready.messages.len(), 2);
    assert!(matches!(
        ready.messages[0],
        nfs_world::content::Message::Names(_)
    ));
    assert!(matches!(
        ready.messages[1],
        nfs_world::content::Message::Registrations(_)
    ));
    let fresh = content
        .construct(
            request(&items),
            &mut authority::Registry::default(),
            |name| ready.registrations.mesh_level(name).ok(),
        )
        .unwrap();
    for (delta, full) in ready.body.updates.iter().zip(&fresh.updates) {
        match delta {
            Some(Update::Chassis(c)) => {
                let Some(Initial::Chassis(f)) =
                    fresh.creation.as_ref().and_then(|c| c.fields.get(1))
                else {
                    panic!()
                };
                assert_eq!(c.custom, Some(f.custom.clone()));
                assert!(c.physics.is_none() && c.flag.is_none() && c.pair.is_none());
            }
            Some(_) => assert_eq!(delta, full),
            None => (),
        }
    }
    assert_eq!(ready.body.updates.iter().flatten().count(), 4);
    // A restarted population has only the car registration; fresh construction
    // must register the persisted part bundles rather than fail to spawn.
    let mut restarted = before;
    let mut messages = Vec::new();
    let restored = content
        .construct(
            request(&items),
            &mut authority::Registry::default(),
            |name| restarted.resolve_mesh(name, &mut messages).ok(),
        )
        .unwrap();
    assert_eq!(restored, fresh);
    assert_eq!(messages, ready.messages);
    assert_eq!(restarted, ready.registrations);
    let repeat = content
        .equipment(&items, 1, request(&items).owner, &ready.registrations)
        .unwrap();
    assert_eq!(ready.body, repeat.body);
    assert!(repeat.messages.is_empty());
    let mut invalid = document;
    invalid["vehicles"][0]["meshes"][0]["variants"][0]["bundle"] = json!("");
    assert!(Content::from_json(&invalid, &classes).is_err());
}

#[test]
fn installed_vehicle_identity_is_retained_and_older_profiles_stay_readable() {
    let (mut document, classes, _) = fixture();
    assert!(
        Content::from_json(&document, &classes)
            .unwrap()
            .definition(&[1; 16])
            .unwrap()
            .info
            .is_none()
    );
    document["vehicles"][0]["vehicle_info"] =
        json!({"bundle":0xf1234567u32,"short_name":"ID_CAR_CONSTRUCTED_SHORT_NAME"});
    let content = Content::from_json(&document, &classes).unwrap();
    let info = content.definition(&[1; 16]).unwrap().info.as_ref().unwrap();
    assert_eq!(info.bundle, 0xf1234567);
    assert_eq!(info.short_name.as_str(), "ID_CAR_CONSTRUCTED_SHORT_NAME");
    document["vehicles"][0]["vehicle_info"]["short_name"] = json!("invalid\0token");
    assert!(Content::from_json(&document, &classes).is_err());
}

#[test]
fn separate_parts_construct_identical_bodies_and_reject_mixed_or_foreign_inputs() {
    let (legacy, classes, items) = fixture();
    let expected = Content::from_json(&legacy, &classes)
        .unwrap()
        .construct(request(&items), &mut authority::Registry::default(), |_| {
            Some(7)
        })
        .unwrap();
    let parts = nfs_content::vehicle_parts::Catalog::from_rows(&legacy["parts"], &classes).unwrap();
    let mut split = legacy.clone();
    split["version"] = json!(2);
    split.as_object_mut().unwrap().remove("parts");
    assert!(Content::from_json(&split, &classes).is_err());
    let actual = Content::from_json_with_parts(&split, &classes, Some(&parts))
        .unwrap()
        .construct(request(&items), &mut authority::Registry::default(), |_| {
            Some(7)
        })
        .unwrap();
    assert_eq!(actual, expected);
    // A version-2 document cannot silently shadow embedded definitions.
    let mut mixed = split.clone();
    mixed["parts"] = legacy["parts"].clone();
    assert!(Content::from_json_with_parts(&mixed, &classes, Some(&parts)).is_err());
    let foreign = Catalog::new(
        classes
            .definitions()
            .map(|(id, class)| (if *id == [2; 16] { [12; 16] } else { *id }, class)),
    )
    .unwrap();
    assert!(Content::from_json_with_parts(&split, &foreign, Some(&parts)).is_err());
    // Legacy documents retain their old meaning even when generated parts exist.
    assert!(Content::from_json_with_parts(&legacy, &classes, Some(&parts)).is_ok());
}

#[test]
fn fresh_parked_construction_uses_current_owner_and_keeps_independent_worlds() {
    let (json, catalog, items) = fixture();
    let content = Content::from_json(&json, &catalog).unwrap();
    let mut a = authority::Registry::default();
    let body = content
        .construct(request(&items), &mut a, |_| Some(7))
        .unwrap();
    let before = a.clone();
    assert_eq!(
        content.construct(request(&items), &mut a, |_| Some(7)),
        Ok(body.clone())
    );
    assert_eq!(a, before);
    let c = body.creation.as_ref().unwrap();
    assert_eq!(c.connection_id, 3);
    assert!(matches!(&c.fields[0],Initial::Root(r) if r.fine_flag));
    assert_eq!(body.updates.len(), 17);
    let mut b = authority::Registry::default();
    let mut other = request(&items);
    other.connection = Some(9);
    other.customization_attached = false;
    other.origin = [1., 0., 0.];
    other.owner.words = [20, 0];
    let separate = content.construct(other, &mut b, |_| Some(11)).unwrap();
    assert_eq!(separate.creation.as_ref().unwrap().connection_id, 9);
    assert_ne!(separate, body);
    assert_eq!(
        content.construct(request(&items), &mut a, |_| Some(7)),
        Ok(body)
    );
}

#[test]
fn late_missing_asset_or_bad_items_roll_back_authority_registration() {
    let (json, catalog, mut items) = fixture();
    let content = Content::from_json(&json, &catalog).unwrap();
    let mut authority = authority::Registry::default();
    assert_eq!(
        content.construct(request(&items), &mut authority, |_| None),
        Err(Error::UnknownObject)
    );
    assert_eq!(authority, authority::Registry::default());
    items.items.get_mut(&2).unwrap().owner = 99;
    assert!(
        content
            .construct(request(&items), &mut authority, |_| Some(7))
            .is_err()
    );
    assert_eq!(authority, authority::Registry::default());
}

#[test]
fn persona_creation_keeps_modifiers_through_initial_update_and_failure_rolls_back() {
    let (json, catalog, items) = fixture();
    let before = items.clone();
    let content = Content::from_json(&json, &catalog).unwrap();
    let overrides = customization::SpawnOverrides {
        performance: 0.4,
        grip: Some(4),
    };
    let mut authority = authority::Registry::default();
    let body = content
        .construct_with_overrides(request(&items), overrides, &mut authority, |_| Some(7))
        .unwrap();
    let Initial::Chassis(initial) = &body.creation.as_ref().unwrap().fields[1] else {
        panic!("chassis creation")
    };
    let Some(Update::Chassis(update)) = &body.updates[1] else {
        panic!("chassis update")
    };
    // The initial motion update leaves creation customization intact.
    assert_eq!(update.custom, None);
    assert_eq!(initial.custom.value, 102);
    assert_eq!(initial.custom.tuning[8], 4);
    assert_eq!(initial.custom.tuning[5..8], [0, 10, 0]);
    assert_eq!(items, before);
    let mut failed = authority::Registry::default();
    assert!(
        content
            .construct_with_overrides(request(&items), overrides, &mut failed, |_| None)
            .is_err()
    );
    assert_eq!(failed, authority::Registry::default());
    let ordinary = content
        .construct(request(&items), &mut failed, |_| Some(7))
        .unwrap();
    let Initial::Chassis(player) = &ordinary.creation.unwrap().fields[1] else {
        panic!("chassis creation")
    };
    assert_eq!(player.custom.value, 0);
}

#[test]
fn loader_rejects_dynamic_fields_wrong_catalogs_and_inconsistent_static_shapes() {
    let (original, catalog, _) = fixture();
    Content::from_json(&original, &catalog).unwrap();
    let mut cases = Vec::new();
    let mut v = original.clone();
    v["owner"] = json!(5);
    cases.push(v);
    let mut v = original.clone();
    v["version"] = json!(2);
    cases.push(v);
    let mut v = original.clone();
    v["vehicles"][0]["definitions"] = json!([guid(1), guid(1)]);
    cases.push(v);
    let mut v = original.clone();
    v["vehicles"][0]["parts"][0]["variants"] = json!(2);
    cases.push(v);
    let mut v = original.clone();
    v["vehicles"][0]["meshes"][0]["extra"] = json!("rim");
    cases.push(v);
    let mut v = original.clone();
    v["vehicles"][0]["resting"]["mass"] = json!(1e300);
    cases.push(v);
    let mut v = original.clone();
    v["vehicles"][0]["buses"][0]["path"] = json!(vec![0; 32]);
    cases.push(v);
    let mut v = original.clone();
    v["parts"]["wheels"][0]["class_name"] = json!("TiresItemData");
    cases.push(v);
    let mut v = original.clone();
    v["parts"]["nos"] = json!([{"guid":guid(1),"variant":0}]);
    cases.push(v);
    let mut v = original;
    v["vehicles"][0]["health"]["captured_health"] = json!(1);
    cases.push(v);
    for (index, v) in cases.into_iter().enumerate() {
        assert!(Content::from_json(&v, &catalog).is_err(), "case {index}");
    }
}

// Executes: VEH-AUD-001
// Spec: VEH-AUD-001
#[test]
fn executes_veh_aud_001() {
    crate::feature_steps::example(
        include_str!("../../../../specs/vehicle/car-audio-state.feature"),
        "VEH-AUD-001",
        &[
            "Given the same car and its inventory can be constructed for ordinary driving or the opening sequence",
            "When the server constructs those two driving cars",
            "Then the opening car uses the intro audio settings and the ordinary driving car keeps its normal audio settings",
            "Then rebuilding the ordinary car preserves its normal audio settings, the rest of its driving state and its saved inventory",
        ],
        || {
            assert_eq!(INTRO_AUDIO_TAIL, [0, 0, 0, 0, 0, 1]);
            opening_car_uses_world_motion_with_separate_nitrous_and_audio_state();
        },
    );
}

// Executes: VEH-LOOK-001
// Spec: VEH-LOOK-001
#[test]
fn executes_veh_look_001() {
    crate::feature_steps::run(
        include_str!("../../../../specs/vehicle/car-looks.feature"),
        "VEH-LOOK-001",
        || {
            let (doc, classes, items) = fixture();
            (Content::from_json(&doc, &classes).unwrap(), items, None)
        },
        |(content, items, appearance), keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "the driver's car has a body finish, tinted windows, plate text and two different rim finishes",
                ) => {
                    let Derived::RaceVehicle {
                        default_paint,
                        material,
                        window_tint,
                        default_license_plate_text,
                        ..
                    } = &mut items.items.get_mut(&1).unwrap().derived
                    else {
                        panic!("car")
                    };
                    *default_paint = [0.25f32, 0.5, 1.0].map(f32::to_bits);
                    *material = [1.0f32, 0.0, 0.5].map(f32::to_bits);
                    *window_tint = 0.25f32.to_bits();
                    *default_license_plate_text = *b"NIGHTRUN";
                    for (id, color) in [(2, [1.0f32, 0.0, 0.0]), (3, [0.0, 1.0, 0.0])] {
                        let Derived::Rims { primary_paint, .. } =
                            &mut items.items.get_mut(&id).unwrap().derived
                        else {
                            panic!("rim")
                        };
                        *primary_paint = color.map(f32::to_bits);
                    }
                }
                ("When", "the server constructs the road car from the saved inventory") => {
                    let mut source = request(items);
                    source.placement = Placement::PlayerWorld;
                    let body = content
                        .construct(source, &mut authority::Registry::default(), |_| Some(12))
                        .unwrap();
                    let profile = &content.definition(&[1; 16]).unwrap().profile;
                    let encoded = body.encode(profile).unwrap();
                    let decoded = Body::decode(encoded.span(), profile, true).unwrap();
                    *appearance = decoded
                        .body
                        .updates
                        .into_iter()
                        .flatten()
                        .find_map(|field| match field {
                            Update::Appearance(value) => Some(value),
                            _ => None,
                        });
                }
                (
                    "Then",
                    "its encoded appearance carries the saved body color, material, tint and plate text",
                ) => {
                    let paint = appearance.as_ref().unwrap().paint.as_ref().unwrap();
                    assert_eq!(paint.colors, [[64, 128, 255], [255, 0, 128]]);
                    assert_eq!(
                        (paint.value, paint.name.as_slice()),
                        (64, b"NIGHTRUN".as_slice())
                    );
                }
                ("Then", "the front and rear wheel palettes carry their respective colors") => {
                    let state = appearance.as_ref().unwrap();
                    assert_eq!(state.palette1.unwrap()[0], [255, 0, 0]);
                    assert_eq!(state.palette2.unwrap()[0], [0, 255, 0]);
                }
                _ => return false,
            }
            true
        },
    );
}
