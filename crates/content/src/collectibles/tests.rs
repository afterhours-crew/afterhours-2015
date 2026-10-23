// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::{assets::AssetIndex, synthetic};
use std::path::PathBuf;

struct TempDir(PathBuf);
impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "nfs-collectibles-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn installed(tag: &str) -> (TempDir, AssetIndex) {
    let dir = TempDir::new(tag);
    let game = dir.0.join("game");
    let (options, _) = synthetic::write(&game, &synthetic::assets()).unwrap();
    let index = AssetIndex::open(&game, &options).unwrap();
    (dir, index)
}

/// Official E306 collectible records: PKEY equals the lower-cased djb2-xor of
/// the roster ID for all 24 (seven donor cars, eight donut spots, three
/// beatable cars, four urbex spots, two vistas).
#[test]
fn keys_match_official_records() {
    for (id, expected) in [
        ("Donut_002", 3_037_363_980u32),
        ("Donut_023", 3_037_363_919),
        ("DonorCar_001", 3_212_196_643),
        ("DonorCar_018", 3_212_196_619),
        ("Urbex_002", 2_341_312_432),
        ("Vista_013", 3_033_958_353),
        ("Racer_Nissan_180sx_VehicleTag", 1_232_014_989),
        ("Racer_Toyota_SupraSZR_1997_VehicleTag", 1_428_123_592),
    ] {
        assert_eq!(key(id), expected, "{id}");
        assert_eq!(
            key(&id.to_uppercase()),
            expected,
            "{id} is case-insensitive"
        );
    }
}

#[test]
fn installed_roster_and_spots_extract_and_round_trip() {
    let (_dir, mut index) = installed("extract");
    let content = extract(&mut index).unwrap();
    assert_eq!(content.entries.len(), 3);
    assert_eq!(content.spots.len(), 2);
    let donut = content.entry(key(synthetic::collectibles::DONUT)).unwrap();
    assert_eq!(
        (
            donut.family,
            donut.name.as_str(),
            donut.awarded_item,
            donut.vehicle,
            &donut.persona
        ),
        (
            Family::DriftSpot,
            "ID_COLLECTIBLE_DONUTSPOT_002",
            None,
            None,
            &None
        )
    );
    let donor = content.entry(key(synthetic::collectibles::DONOR)).unwrap();
    assert_eq!(donor.family, Family::DonorCar);
    assert_eq!(donor.awarded_item, Some(synthetic::reference(1).1));
    let beatable = content
        .entry(key(synthetic::collectibles::BEATABLE))
        .unwrap();
    assert_eq!(beatable.family, Family::BeatableCar);
    assert_eq!(beatable.vehicle, Some(synthetic::reference(3).1));
    assert_eq!(beatable.persona.as_deref(), Some("ID_AIPERSONA_ROAMER_032"));

    let spot = content.spot(key(synthetic::collectibles::DONUT)).unwrap();
    assert_eq!(spot.id, synthetic::collectibles::DONUT);
    assert_eq!(spot.family, Family::DriftSpot);
    assert_eq!(spot.scene, synthetic::collectibles::SCENE);
    assert_eq!(spot.scene_key, scene_key(synthetic::collectibles::SCENE));
    assert_eq!(spot.position, synthetic::collectibles::DONUT_POSITION);
    assert_eq!(spot.half_extents, [15., 5., 15.]);
    assert_eq!((spot.required, spot.game_mode), (3, Some(10)));
    assert_eq!((spot.awarded_item, &spot.message), (None, &None));
    let spot = content.spot(key(synthetic::collectibles::DONOR)).unwrap();
    assert_eq!(spot.family, Family::DonorCar);
    assert_eq!(spot.position, synthetic::collectibles::DONOR_POSITION);
    assert_eq!(spot.half_extents, [4., 2., 6.]);
    assert_eq!((spot.required, spot.game_mode), (1, Some(11)));
    assert_eq!(spot.awarded_item, Some(synthetic::reference(1).1));
    assert_eq!(
        spot.message,
        Some(Message {
            hash: synthetic::collectibles::MESSAGE_HASH,
            title: "ID_DONOR_PART_NOTIFICATION_TITLE".into(),
            body: "ID_DONOR_PART_01_NOTIFICATION_BODY".into(),
            persisted: true,
        })
    );

    let json = content.to_json();
    assert_eq!(Content::from_json(&json).unwrap(), content);
    let bytes = build(&mut index).unwrap();
    let parsed: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(Content::from_json(&parsed).unwrap(), content);
    let path = _dir.0.join("collectible-content.json");
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(Content::load(&path).unwrap(), content);
}

#[test]
fn validation_rejects_inconsistent_content() {
    let (_dir, mut index) = installed("validate");
    let content = extract(&mut index).unwrap();
    let json = content.to_json();
    let edit = |f: &dyn Fn(&mut serde_json::Value)| {
        let mut v = json.clone();
        f(&mut v);
        Content::from_json(&v)
    };
    assert!(edit(&|_| {}).is_ok());
    // A key that is not the hash of its ID.
    assert!(edit(&|v| v["entries"][0]["key"] = serde_json::json!(1)).is_err());
    // A spot that names no roster entry.
    assert!(edit(&|v| v["spots"][0]["id"] = serde_json::json!("Donut_999")).is_err());
    // A spot of another family than its entry.
    assert!(edit(&|v| v["spots"][0]["family"] = serde_json::json!("vista")).is_err());
    // A spot whose reward differs from the roster.
    assert!(
        edit(&|v| v["spots"][0]["awarded_item"] = v["entries"][1]["awarded_item"].clone()).is_err()
    );
    // Duplicate IDs differing only in case.
    assert!(
        edit(&|v| {
            let mut dup = v["entries"][0].clone();
            dup["id"] = serde_json::json!(dup["id"].as_str().unwrap().to_uppercase());
            v["entries"].as_array_mut().unwrap().push(dup);
        })
        .is_err()
    );
    // Degenerate geometry and counts.
    assert!(edit(&|v| v["spots"][0]["half_extents"] = serde_json::json!([0., 5., 15.])).is_err());
    assert!(edit(&|v| v["spots"][0]["required"] = serde_json::json!(0)).is_err());
    assert!(edit(&|v| v["spots"][0]["scene_key"] = serde_json::json!(7)).is_err());
    // A donor car without its part, a beatable car with a spot.
    assert!(edit(&|v| v["entries"][1]["awarded_item"] = serde_json::Value::Null).is_err());
    assert!(
        edit(&|v| {
            let mut spot = v["spots"][0].clone();
            spot["id"] = v["entries"][2]["id"].clone();
            spot["key"] = v["entries"][2]["key"].clone();
            spot["family"] = serde_json::json!("beatable_car");
            v["spots"].as_array_mut().unwrap().push(spot);
        })
        .is_err()
    );
    // A placed family entry without its spot.
    assert!(
        edit(&|v| {
            v["spots"].as_array_mut().unwrap().remove(0);
        })
        .is_err()
    );
    // Identity and size bounds.
    assert!(edit(&|v| v["version"] = serde_json::json!(2)).is_err());
    assert!(edit(&|v| v["build_sha256"] = serde_json::json!("0")).is_err());
    assert!(
        edit(&|v| {
            let entry = v["entries"][2].clone();
            for i in 0..MAX_ENTRIES {
                let mut e = entry.clone();
                e["id"] = serde_json::json!(format!("Extra_{i}"));
                e["key"] = serde_json::json!(key(&format!("Extra_{i}")));
                v["entries"].as_array_mut().unwrap().push(e);
            }
        })
        .is_err()
    );
}

/// A key string the roster does not know is skipped (activities share the
/// persistence wiring), so an empty roster extracts nothing; a placed roster
/// entry whose part or trigger area is missing is an error.
#[test]
fn unknown_keys_are_skipped_and_missing_parts_or_triggers_are_errors() {
    for broken in ["roster", "schematic", "trigger"] {
        let dir = TempDir::new(broken);
        let game = dir.0.join("game");
        let mut assets = synthetic::assets();
        match broken {
            "roster" => {
                assets.retain(|a| a.name != ROSTER_ASSET);
                assets.push(synthetic::collectibles::roster(vec![]));
            }
            "schematic" => assets.retain(|a| a.name != "levels/runtime/collectibles_001_schematic"),
            _ => assets.retain(|a| a.name != synthetic::collectibles::DONUT_SPATIAL_PART),
        }
        let (options, _) = synthetic::write(&game, &assets).unwrap();
        let mut index = AssetIndex::open(&game, &options).unwrap();
        let result = extract(&mut index);
        if broken == "roster" {
            let content = result.unwrap();
            assert!(content.entries.is_empty() && content.spots.is_empty());
        } else {
            assert!(result.is_err(), "{broken}");
        }
    }
}
