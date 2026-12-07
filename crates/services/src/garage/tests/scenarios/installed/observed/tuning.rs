// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use DefinitionClass::*;

// Executes: GAR-TUN-001
// Spec: GAR-TUN-001
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_tun_001() {
    feature_steps::run(TUNING, "GAR-TUN-001", funded, |w, keyword, step| {
        match (keyword, step) {
            (
                "Given",
                "the car has the required parts for front and rear tire pressure and steering response",
            ) => {
                for class in [PersistantTuningItemData, SteeringTuningItemData] {
                    assert!(w.installed_part(w.active(), class, None).is_some());
                }
            }
            (
                "When",
                "the player saves different front and rear pressures and changes steering response",
            ) => {
                w.tune(w.active(), &[(26, 9), (27, 3), (8, 7)]);
            }
            (
                "Then",
                "the reloaded car retains both tire pressures and the saved steering response",
            ) => {
                w.reopen();
                let c = w.items();
                let v = w.active();
                assert!(matches!(
                    c.items[&w
                        .installed_part(v, PersistantTuningItemData, None)
                        .unwrap()
                        .get()]
                        .derived,
                    Derived::PersistantTuning {
                        air_pressure_front_setting: 9,
                        air_pressure_rear_setting: 3,
                        ..
                    }
                ));
                assert!(matches!(
                    c.items[&w
                        .installed_part(v, SteeringTuningItemData, None)
                        .unwrap()
                        .get()]
                        .derived,
                    Derived::SteeringTuning {
                        steer_rate_setting: 7,
                        ..
                    }
                ));
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-TUN-003
// Spec: GAR-TUN-003
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_tun_003() {
    let stance = |w: &Installed| {
        let car = w.active();
        let part = w
            .installed_part(car, ControlArmTuningItemData, None)
            .unwrap();
        let Derived::ControlArmTuning {
            ride_height_height_setting,
            camber_front_setting,
            camber_rear_setting,
            ..
        } = w.items().items[&part.get()].derived
        else {
            panic!()
        };
        (
            ride_height_height_setting,
            camber_front_setting,
            camber_rear_setting,
        )
    };
    feature_steps::run(TUNING, "GAR-TUN-003", funded, |w, keyword, step| {
        match (keyword, step) {
            (
                "Given",
                "the car has an installed control arm with independently stored front and rear camber",
            ) => {
                assert!(
                    w.installed_part(w.active(), ControlArmTuningItemData, None)
                        .is_some()
                );
            }
            (
                "When",
                "the player saves a lowered car with negative front and neutral rear camber",
            ) => {
                w.tune(w.active(), &[(10, 0), (15, 10), (16, 5)]);
            }
            (
                "Then",
                "the saved control arm records the lowered height, negative front camber and neutral rear camber",
            ) => {
                assert_eq!(stance(w), (0, 10, 5));
            }
            (
                "When",
                "the player reverses which axle has negative camber and the server reloads the account",
            ) => {
                w.tune(w.active(), &[(15, 5), (16, 10)]);
                w.reopen();
            }
            (
                "Then",
                "the stored height is unchanged and the front and rear camber settings are reversed",
            ) => {
                assert_eq!(stance(w), (0, 5, 10));
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-TUN-004
// Spec: GAR-TUN-004
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_tun_004() {
    let transmission = |w: &Installed| {
        let Derived::RaceVehicle {
            vehicle_item_flags, ..
        } = w.items().items[&w.active().get()].derived
        else {
            panic!()
        };
        vehicle_item_flags & 4
    };
    feature_steps::run(TUNING, "GAR-TUN-004", funded, |w, keyword, step| {
        match (keyword, step) {
            ("Given", "the car has saved automatic transmission") => {
                w.tune(w.active(), &[(30, 0)]);
                assert_eq!(transmission(w), 0);
            }
            ("When", "the server reloads the selected car") => {
                w.reopen();
            }
            ("Then", "the car retains automatic transmission") => {
                assert_eq!(transmission(w), 0);
            }
            (
                "When",
                "the player saves manual transmission and the server reloads the car again",
            ) => {
                w.tune(w.active(), &[(30, 10)]);
                w.reopen();
            }
            ("Then", "the same car now has manual transmission") => {
                assert_eq!(transmission(w), 4);
            }
            _ => return false,
        }
        true
    });
}

// Executes: GAR-TUN-005
// Spec: GAR-TUN-005
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_gar_tun_005() {
    let mut part = None;
    let dyno = items::DynoStats::new([147, 268, 310, 130], [5.53, 9.5, 12.5]).unwrap();
    feature_steps::run(TUNING, "GAR-TUN-005", funded, |w, keyword, step| {
        match (keyword, step) {
            (
                "Given",
                "the player owns a performance upgrade and supplies new dyno figures for that car",
            ) => {
                part = Some(w.buy_offer(w.active(), AirFilterItemData, None));
            }
            (
                "When",
                "the server commits the performance and dyno changes and reloads the account",
            ) => {
                let car = w.active();
                w.edit(car, |e, c| {
                    e.with_part(
                        c,
                        part.unwrap().get(),
                        w.catalog(),
                        w.content.purchase_offers().unwrap(),
                    )
                    .unwrap()
                    .with_dyno(dyno)
                    .unwrap()
                });
                w.reopen();
            }
            (
                "Then",
                "the car retains the fitted upgrade and the supplied horsepower, acceleration and top speed",
            ) => {
                w.assert_equipped(w.active(), part.unwrap());
                assert!(
                    matches!(w.items().items[&w.active().get()].derived, Derived::RaceVehicle { max_hp: 268, top_speed_mph: 147, zero_to_sixty, .. } if zero_to_sixty == dyno.times()[0].to_bits())
                );
            }
            _ => return false,
        }
        true
    });
}
