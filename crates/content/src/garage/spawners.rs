// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Disabled, scene-owned garage spawners. These are direct GameObjectData
//! publications, distinct from the scene's serializer list and Blueprint assets.
use crate::{
    Error,
    assets::AssetIndex,
    graph::{Graph, Key, Node, Site},
};
use nfs_frostbite::ebx::{Object, Pointer, Value};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;

fn bad(message: &str) -> Error {
    Error::Content(format!("garage spawners: {message}"))
}

// Native GameObjectData class traversal puts RaceSpawner before these other
// established garage classes. Blueprint registrations use a different family.
// Unknown classes must not silently change the direct index width.
fn count(classes: &BTreeMap<String, usize>) -> Result<u16, Error> {
    let mut total = 0usize;
    for (class, count) in classes {
        match class.as_str() {
            "RaceSpawnerEntityData"
            | "ParticipantStateSequenceEntityData"
            | "ParticipantLogicEntityData"
            | "SyncedBoolEntityData"
            | "ScriptedAISplineEntityData" => {
                total = total
                    .checked_add(*count)
                    .ok_or_else(|| bad("count overflow"))?;
            }
            "ParticipantLogicBlueprint" | "ParticipantStateSequenceBlueprint" => {}
            _ => return Err(bad("unclassified registered class")),
        }
    }
    u16::try_from(total).map_err(|_| bad("family count bound"))
}

fn disabled_dummy(object: &Object) -> bool {
    object.class == "RaceSpawnerEntityData"
        && object.fields.get("SpawnName").and_then(Value::as_str) == Some("Dummy")
        && object.fields.get("PowerEnabled").and_then(Value::as_bool) == Some(false)
        && object.fields.get("VehicleItem").and_then(Value::as_pointer) == Some(Pointer::Null)
}

pub(crate) fn build(index: &mut AssetIndex, scene: &str) -> Result<Json, Error> {
    let classes = index.registered_class_counts(scene)?;
    let total = count(&classes)?;
    let registered = index.registered_objects(scene, "RaceSpawnerEntityData")?;
    let nodes = Graph::new(&mut index.assets).read(Site::root(scene))?;
    validate(&registered, &nodes)?;
    if registered.is_empty() {
        return Ok(Json::Null);
    }
    if registered.len() > 64 || total == 0 {
        return Err(bad("spawner count bound"));
    }
    // RaceSpawner is first in this established direct family; registry order
    // determines its indices. Scene/bundle identities are resolved separately.
    Ok(
        json!({"scene":crate::assets::scene_key(scene),"count":total,
        "indices":(0..registered.len()).collect::<Vec<_>>()}),
    )
}

fn validate(registered: &[Key], nodes: &[Node]) -> Result<(), Error> {
    for key in registered {
        let matches: Vec<_> = nodes.iter().filter(|node| &node.site.key == key).collect();
        // A direct asset index cannot disambiguate repeated prefab instances.
        if matches.len() != 1 || !disabled_dummy(&matches[0].object) {
            return Err(bad("registered spawner is not one owned disabled Dummy"));
        }
    }
    if nodes.iter().any(|node| {
        node.object.class == "RaceSpawnerEntityData" && !registered.contains(&node.site.key)
    }) {
        return Err(bad("unregistered garage spawner"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfs_frostbite::ebx::Fields;

    #[test]
    fn registered_garage_spawners_require_exact_owned_disabled_composition() {
        let node = Node {
            site: Site::root("layer/garage"),
            object: Object {
                class: "RaceSpawnerEntityData".into(),
                guid: None,
                fields: Fields(vec![
                    ("SpawnName".into(), Value::String("Dummy".into())),
                    ("PowerEnabled".into(), Value::Bool(false)),
                    ("VehicleItem".into(), Value::Pointer(Pointer::Null)),
                ]),
            },
        };
        let registered = vec![node.site.key.clone()];
        validate(&registered, std::slice::from_ref(&node)).unwrap();
        assert!(validate(&registered, &[]).is_err());
        assert!(validate(&registered, &[node.clone(), node.clone()]).is_err());
        assert!(validate(&[], std::slice::from_ref(&node)).is_err());
        for (field, value) in [
            ("SpawnName", Value::String("Active".into())),
            ("PowerEnabled", Value::Bool(true)),
            ("VehicleItem", Value::Pointer(Pointer::Internal(8))),
        ] {
            let mut wrong = node.clone();
            wrong
                .object
                .fields
                .0
                .iter_mut()
                .find(|(name, _)| name == field)
                .unwrap()
                .1 = value;
            assert!(validate(&registered, &[wrong]).is_err());
        }
        let mut foreign = registered;
        foreign[0].0 = "other/garage".into();
        assert!(validate(&foreign, &[node]).is_err());
    }

    #[test]
    fn direct_family_counts_exclude_blueprints_and_refuse_unknowns_and_overflow() {
        let mut classes = BTreeMap::from([
            ("RaceSpawnerEntityData".into(), 3),
            ("ParticipantStateSequenceEntityData".into(), 6),
            ("ParticipantLogicBlueprint".into(), 50),
        ]);
        assert_eq!(count(&classes).unwrap(), 9);
        classes.insert("UnknownEntityData".into(), 1);
        assert!(count(&classes).is_err());
        classes.remove("UnknownEntityData");
        classes.insert("RaceSpawnerEntityData".into(), u16::MAX as usize);
        assert!(count(&classes).is_err());
    }

    #[test]
    fn installed_garage_spawners_are_owned_disabled_direct_objects() {
        let Some(game) = std::env::var_os("AFTERHOURS_GAME_DIR") else {
            return;
        };
        let mut index =
            AssetIndex::open(std::path::Path::new(&game), &crate::Options::default()).unwrap();
        let scene = format!(
            "{}/garage",
            index.identity.scenes.level.rsplit_once('/').unwrap().0
        );
        let value = build(&mut index, &scene).unwrap();
        assert_eq!(value["count"], 17);
        assert_eq!(value["indices"], json!([0, 1]));
        assert_eq!(value["scene"], crate::assets::scene_key(&scene));
    }
}
