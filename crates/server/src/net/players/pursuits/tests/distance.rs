// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::traffic_content::population::{Focus, tests::place_cop};
use nfs_world::replication::{Kind, Record, Update, entity};

const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/police/distance-to-pursuing-police.feature"
));

pub(super) fn chase() -> (PlayerListener, u16, Vec<u16>, u16) {
    let (mut listener, _, racer, cops) = hosted(3);
    listener
        .players
        .create_actor(HOST_SELECTOR as u8, 100, racer)
        .unwrap();
    listener.pursuit.focus = Some(vec![Focus {
        id: racer,
        position: [0.; 3],
        velocity: [0.; 3],
        forward: [1., 0., 0.],
    }]);
    let traffic = listener.traffic_population.as_mut().unwrap();
    for (&cop, x) in cops.iter().zip([32., 40., 1.]) {
        place_cop(traffic, cop, [x, 0., 0.]);
    }
    trigger_after_smashes(&mut listener, 1000, cops[0], racer, 4);
    listener.advance_pursuit(1000).unwrap();
    let mode = listener.pursuit.session.as_ref().unwrap().1.ids[&Ghost::Mode];
    (listener, racer, cops, mode)
}

fn mode_updates(listener: &PlayerListener, mode: u16) -> Vec<Vec<Option<entity::Update>>> {
    listener
        .outbound
        .entries
        .iter()
        .flat_map(|(section, _)| section_updates(section, mode))
        .collect()
}

fn section_updates(section: &Section, mode: u16) -> Vec<Vec<Option<entity::Update>>> {
    section
        .records
        .iter()
        .filter(|r| r.id == mode && r.initial.is_none())
        .map(|record| {
            let Update::Entity { binding, .. } = &record.update else {
                panic!("mode binding")
            };
            let encoded = record.encode().unwrap();
            let read = Record::decode_context(
                encoded.span(),
                Some(Kind::Entity),
                None,
                None,
                None,
                Some(binding),
            )
            .unwrap();
            assert_eq!(read.bits, encoded.len());
            let Update::Entity { fields, .. } = read.record.update else {
                unreachable!()
            };
            fields
        })
        .collect()
}

fn distances(listener: &PlayerListener, mode: u16) -> Vec<f32> {
    mode_updates(listener, mode)
        .iter()
        .filter_map(|fields| match fields[54] {
            Some(entity::Update::FloatProperty(Some(bits))) => Some(f32::from_bits(bits)),
            _ => None,
        })
        .collect()
}

fn counts(listener: &PlayerListener, mode: u16) -> Vec<i32> {
    mode_updates(listener, mode)
        .iter()
        .filter_map(|fields| match fields[56] {
            Some(entity::Update::I32Property(Some(count))) => Some(count),
            _ => None,
        })
        .collect()
}

// A chase membership change and its new count must arrive in one actual section.
fn count_with_chase(listener: &PlayerListener, mode: u16, count: i32) -> bool {
    listener.outbound.entries.iter().any(|(s, _)| {
        let changes = section_updates(s, mode);
        changes
            .iter()
            .any(|fields| matches!(&fields[14], Some(entity::Update::Chase(_))))
            && changes
                .iter()
                .any(|fields| fields[56] == Some(entity::Update::I32Property(Some(count))))
    })
}

// Executes: PUR-HUD-DST-001
// Spec: PUR-HUD-DST-001
#[test]
fn executes_pur_hud_dst_001() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-DST-001",
        &[
            "Given two officers are chasing the racer and an idle patrol is closer than either",
            "When the nearest pursuing officer is 13 metres from the racer",
            "Then the next update reports a closest officer distance of 13 metres",
        ],
        || {
            let (mut listener, racer, cops, mode) = chase();
            sighting(&mut listener, 1050, cops[1], racer);
            listener.advance_pursuit(1050).unwrap();
            assert_eq!(
                session(&listener).chasing(),
                &BTreeSet::from([cops[0], cops[1]])
            );
            place_cop(
                listener.traffic_population.as_mut().unwrap(),
                cops[1],
                [3., 4., 12.],
            );
            publish_walk(&mut listener, 33);
            assert_eq!(distances(&listener, mode), [13.]);
            publish_walk(&mut listener, 36);
            assert!(distances(&listener, mode).is_empty());
        },
    );
}

// Executes: PUR-HUD-DST-002
// Spec: PUR-HUD-DST-002
#[test]
fn executes_pur_hud_dst_002() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-DST-002",
        &[
            "Given the racer is in cooldown with an officer still in pursuit",
            "When that officer moves farther away",
            "Then the next update reports the new distance to the officer",
        ],
        || {
            let (mut listener, _, cops, mode) = chase();
            unseen(&mut listener, 1100, cops[0]);
            let start = (33..600)
                .find(|&walk| {
                    publish_walk(&mut listener, walk);
                    session(&listener).state() == pursuit::State::Cooldown
                })
                .expect("entered cooldown");
            for (i, d) in [36., 41., 50.].into_iter().enumerate() {
                place_cop(
                    listener.traffic_population.as_mut().unwrap(),
                    cops[0],
                    [0., d, 0.],
                );
                publish_walk(&mut listener, start + 3 * (i as u64 + 1));
                assert_eq!(distances(&listener, mode), [d]);
            }
        },
    );
}

// Executes: PUR-HUD-DST-003
// Spec: PUR-HUD-DST-003
#[test]
fn executes_pur_hud_dst_003() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-DST-003",
        &[
            "Given the racer has escaped and the pursuit result is still on screen",
            "When the officer from that pursuit moves away",
            "Then the next update reports the new distance to that officer",
        ],
        || {
            let (mut listener, _, cops, mode) = chase();
            unseen(&mut listener, 1100, cops[0]);
            let result_walk = (33..2000)
                .find(|&walk| {
                    publish_walk(&mut listener, walk);
                    session(&listener).state() == pursuit::State::Ended
                })
                .expect("escaped");
            place_cop(
                listener.traffic_population.as_mut().unwrap(),
                cops[0],
                [125., 0., 0.],
            );
            publish_walk(&mut listener, result_walk + 3);
            assert_eq!(distances(&listener, mode), [125.]);
        },
    );
}

// Executes: PUR-HUD-FAR-001
// Spec: PUR-HUD-FAR-001
#[test]
fn executes_pur_hud_far_001() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-FAR-001",
        &[
            "Given two officers are pursuing the racer and one is already outside the 40 metre siren radius",
            "When the other officer moves from exactly 40 metres away to just beyond 40 metres",
            "Then the number of distant officers rises from one to two",
        ],
        || {
            let (mut listener, racer, cops, mode) = chase();
            place_cop(
                listener.traffic_population.as_mut().unwrap(),
                cops[0],
                [0., 0., 41.],
            );
            sighting(&mut listener, 1050, cops[1], racer);
            publish_walk(&mut listener, 33);
            assert_eq!(counts(&listener, mode), [1]);
            // Keep the 40 m horizontal gap; the height takes the 3D distance over the radius.
            place_cop(
                listener.traffic_population.as_mut().unwrap(),
                cops[1],
                [40., 1., 0.],
            );
            publish_walk(&mut listener, 36);
            assert_eq!(counts(&listener, mode), [2]);
            publish_walk(&mut listener, 39);
            assert!(counts(&listener, mode).is_empty());
        },
    );
}

// Executes: PUR-HUD-FAR-002
// Spec: PUR-HUD-FAR-002
#[test]
fn executes_pur_hud_far_002() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-FAR-002",
        &[
            "Given one distant officer is chasing the racer and a second distant officer is on patrol",
            "When the second officer joins the pursuit",
            "Then the join update shows two distant officers",
        ],
        || {
            let (mut listener, racer, cops, mode) = chase();
            for (i, &cop) in cops[..2].iter().enumerate() {
                place_cop(
                    listener.traffic_population.as_mut().unwrap(),
                    cop,
                    [59. + i as f32, 0., 0.],
                );
            }
            publish_walk(&mut listener, 33);
            assert_eq!(counts(&listener, mode), [1]);
            sighting(&mut listener, 1200, cops[1], racer);
            publish_walk(&mut listener, 36);
            assert_eq!(counts(&listener, mode), [2]);
            assert!(count_with_chase(&listener, mode, 2));
        },
    );
}

// Executes: PUR-HUD-FAR-003
// Spec: PUR-HUD-FAR-003
#[test]
fn executes_pur_hud_far_003() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-FAR-003",
        &[
            "Given the racer is escaping from one distant officer",
            "When the chase closes",
            "Then the chase-over update shows zero distant officers",
        ],
        || {
            let (mut listener, _, cops, mode) = chase();
            place_cop(
                listener.traffic_population.as_mut().unwrap(),
                cops[0],
                [75., 0., 0.],
            );
            publish_walk(&mut listener, 33);
            assert_eq!(counts(&listener, mode), [1]);
            unseen(&mut listener, 1200, cops[0]);
            for walk in 36..2000 {
                publish_walk(&mut listener, walk);
                if counts(&listener, mode) == [0] {
                    assert!(count_with_chase(&listener, mode, 0));
                    return;
                }
            }
            panic!("no chase-over zero count");
        },
    );
}
