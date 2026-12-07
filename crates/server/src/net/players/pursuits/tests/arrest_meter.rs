// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_world::participants::HostRpc;
use nfs_world::replication::{Update, entity, section::Section};

const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/police/arrest-meter.feature"
));

// Start an active pursuit with the officer too far away to begin an arrest.
// Move the stationary racer within reach only after the creation has gone out.
fn before_arrest() -> (PlayerListener, u16) {
    let (mut listener, _, pursued, cops) = hosted(1);
    listener
        .players
        .create_actor(HOST_SELECTOR as u8, 100, pursued)
        .unwrap();
    let (_, mut position, _) = listener.traffic_population.as_ref().unwrap().cop_motions()[0];
    position[0] += 30.0;
    listener.pursuit.focus = Some(vec![crate::traffic_content::population::Focus {
        id: pursued,
        position,
        velocity: [0.; 3],
        forward: [1., 0., 0.],
    }]);
    trigger_after_smashes(&mut listener, 1000, cops[0], pursued, 4);
    listener.advance_pursuit(1000).unwrap();
    assert_eq!(session(&listener).state(), crate::pursuit::State::Active);
    let mode = listener.pursuit.session.as_ref().unwrap().1.ids[&Ghost::Mode];
    listener.pursuit.focus.as_mut().unwrap()[0].position[0] -= 25.0;
    (listener, mode)
}

fn publish(listener: &mut PlayerListener, walk: u64) {
    listener.outbound.entries.clear();
    listener
        .advance_pursuit((walk * 1000).div_ceil(30))
        .unwrap();
}

fn section_readings(section: &Section, mode: u16) -> impl Iterator<Item = f32> + '_ {
    section.records.iter().filter_map(move |record| {
        if record.id != mode {
            return None;
        }
        let Update::Entity { fields, .. } = &record.update else {
            return None;
        };
        match fields.get(2)? {
            Some(entity::Update::FloatProperty(Some(bits))) => Some(f32::from_bits(*bits)),
            _ => None,
        }
    })
}

fn readings(listener: &PlayerListener, mode: u16) -> Vec<f32> {
    listener
        .outbound
        .entries
        .iter()
        .flat_map(|(section, _)| section_readings(section, mode))
        .collect()
}

fn reading_with_event(listener: &PlayerListener, mode: u16, entity: u32, event: u32) -> Vec<f32> {
    listener
        .outbound
        .entries
        .iter()
        .filter(|(_, calls)| {
            calls.iter().any(|c| {
                matches!(c, HostRpc::Event(f) if f.target.ghost == mode
            && f.target.entity == entity && f.events.as_slice() == [event])
            })
        })
        .flat_map(|(section, _)| section_readings(section, mode))
        .collect()
}

// Executes: PUR-HUD-MTR-001
// Spec: PUR-HUD-MTR-001
#[test]
fn executes_pur_hud_mtr_001() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-MTR-001",
        &[
            "Given one officer is arresting a stationary racer",
            "When a tenth of a second passes between updates while the meter is filling",
            "Then the racer receives one new meter reading, 2.5 percentage points above the last",
        ],
        || {
            let (mut listener, mode) = before_arrest();
            publish(&mut listener, 32);
            let [mut previous]: [f32; 1] =
                readings(&listener, mode).try_into().expect("first reading");
            for walk in (35..=146).step_by(3) {
                publish(&mut listener, walk);
                let [value]: [f32; 1] = readings(&listener, mode)
                    .try_into()
                    .expect("one reading per update");
                assert!((value - previous - 0.025).abs() < 0.000001);
                previous = value;
            }
        },
    );
}

// Executes: PUR-HUD-MTR-002
// Spec: PUR-HUD-MTR-002
#[test]
fn executes_pur_hud_mtr_002() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-MTR-002",
        &[
            "Given the arrest meter is empty when one officer reaches a stationary racer",
            "When the first update arrives after one fifteenth of a second of arrest time",
            "Then the racer receives one reading showing the meter 1.67 percent full, rounded to two decimal places",
        ],
        || {
            let (mut listener, mode) = before_arrest();
            assert!(readings(&listener, mode).is_empty());
            publish(&mut listener, 32);
            let [first]: [f32; 1] = readings(&listener, mode)
                .try_into()
                .expect("two arrest checks give one reading");
            assert_eq!((first * 10000.0).round(), 167.0);
        },
    );
}

// Executes: PUR-HUD-MTR-003
// Spec: PUR-HUD-MTR-003
#[test]
fn executes_pur_hud_mtr_003() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-MTR-003",
        &[
            "Given the last officer has backed away and the meter still shows some progress",
            "When the arrest meter drains completely",
            "Then the racer receives a zero reading with the end of the arrest attempt",
            "Then later updates leave the empty meter alone",
        ],
        || {
            let (mut listener, mode) = before_arrest();
            publish(&mut listener, 35);
            let [partial]: [f32; 1] = readings(&listener, mode)
                .try_into()
                .expect("partial progress");
            assert!(partial > 0.0 && partial < 0.05);
            listener.pursuit.focus.as_mut().unwrap()[0].position[0] += 30.0;
            publish(&mut listener, 38);
            assert_eq!(readings(&listener, mode), [0.0]);
            assert_eq!(reading_with_event(&listener, mode, 1, 17), [0.0]);
            for walk in [39, 42, 45] {
                publish(&mut listener, walk);
                assert!(readings(&listener, mode).is_empty());
            }
        },
    );
}

// Executes: PUR-HUD-MTR-004
// Spec: PUR-HUD-MTR-004
#[test]
fn executes_pur_hud_mtr_004() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-HUD-MTR-004",
        &[
            "Given one officer is holding a stationary racer and the arrest meter is nearly full",
            "When the meter fills and the racer is busted",
            "Then the bust update shows the meter at exactly 100 percent",
            "Then the racer receives no further meter readings before the pursuit closes",
        ],
        || {
            let (mut listener, mode) = before_arrest();
            for walk in (32..=149).step_by(3) {
                publish(&mut listener, walk);
            }
            let [partial]: [f32; 1] = readings(&listener, mode)
                .try_into()
                .expect("reading before the bust");
            assert_eq!((partial * 10000.0).round(), 9917.0);
            publish(&mut listener, 152);
            assert_eq!(readings(&listener, mode), [1.0]);
            assert_eq!(reading_with_event(&listener, mode, 5, 1), [1.0]);
            for walk in (155..=515).step_by(3) {
                publish(&mut listener, walk);
                assert!(readings(&listener, mode).is_empty());
            }
            listener
                .pursuit
                .inputs
                .push((17_200, Claim::Input(ClientInput::SequenceCompleted)));
            publish(&mut listener, 517);
            assert!(readings(&listener, mode).is_empty());
            listener
                .pursuit
                .inputs
                .push((17_250, Claim::Input(ClientInput::ModeRoot { method: 0 })));
            publish(&mut listener, 518);
            assert!(listener.pursuit.session.is_none());
            assert!(readings(&listener, mode).is_empty());
        },
    );
}
