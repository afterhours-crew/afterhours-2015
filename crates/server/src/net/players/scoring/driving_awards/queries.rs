// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::{DT, Drive};
use nfs_world::{
    nitrous_fuel::{Buildup, Fuel},
    scoring::{nos::Sample, stats::Stats},
};

fn notify(d: &mut Drive, fuel: &Fuel) {
    d.inputs.vehicle.as_mut().unwrap().nos = Some(Sample {
        engaged: fuel.engaged(),
        level: fuel.fraction(),
        capacity: fuel.capacity(),
    });
    d.acquisition.update_nitrous(&d.inputs).unwrap();
    d.awards
        .extend(d.scoring.update_nitrous(&d.inputs).unwrap().awards);
}

// Spec: REP-LIVE-002 (partly: the installed tank capacities bank 100, 160 and 240 REP for isolated full burns; HUD presentation needs the client)
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn perfect_nitrous_values_the_fuel_consumed() {
    let game = nfs_content::installed_fixture::game_dir().expect("requires AFTERHOURS_GAME_DIR");
    let mut index = nfs_content::assets::AssetIndex::open(&game, &Default::default()).unwrap();
    let tanks = index.nitrous_configurations().unwrap();
    for (capacity, full_rep) in [(5., 100), (8., 160), (12., 240)] {
        let config = tanks
            .values()
            .find(|c| c.capacity() == capacity)
            .expect("installed tank");
        for (ticks, expected) in [(1, 0), (900, full_rep)] {
            let mut drive = Drive::new();
            let mut fuel = Fuel::full(config.clone(), 5).unwrap();
            notify(&mut drive, &fuel);
            drive.straight(60, 10.);
            fuel.request(true);
            notify(&mut drive, &fuel);
            for _ in 0..ticks {
                if fuel.fraction() == 0. {
                    break;
                }
                fuel.tick(DT, Buildup::default()).unwrap();
                notify(&mut drive, &fuel);
                drive.straight(1, 10.);
            }
            assert_eq!(fuel.fraction() == 0., expected > 0);
            fuel.request(false);
            notify(&mut drive, &fuel);
            drive.straight(210, 0.);
            assert_eq!(
                drive
                    .bank()
                    .map_or(0, |s| super::driver::saved_scores(s).total),
                expected,
                "capacity {capacity}, ticks {ticks}"
            );
        }
    }
}

// Spec: REP-LIVE-003 (partly: reaching 60 mph from a standstill with tuned-car stats banks Build REP; the purple popup is client-rendered)
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn qualifying_acceleration_banks_build() {
    let mut drive = Drive::new();
    standstill(&mut drive);
    assert!(drive.bank().is_none_or(|s| s.build == 0));
    accelerate(&mut drive);
    assert!(drive.bank().is_some_and(|s| s.build > 0));
}

// Spec: REP-STY-001 (partly: the installed driving graph banks Style for sufficient airtime; the HUD multiplier remains a client check)
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn airtime_requires_a_sustained_airborne_interval() {
    for (frames, qualifies) in [(3, false), (35, true)] {
        let mut drive = Drive::new();
        drive.straight(75, 15.);
        drive.inputs.vehicle.as_mut().unwrap().airborne = Some(true);
        drive.straight(frames, 15.);
        drive.inputs.vehicle.as_mut().unwrap().airborne = Some(false);
        drive.straight(210, 0.);
        assert_eq!(
            drive.bank().is_some_and(|s| s.style > 0),
            qualifies,
            "airborne for {frames} frames"
        );
    }
}

// Spec: REP-LIVE-004 (partly: a nearby high-speed participant qualifies for a Crew bank while an ordinary traffic car at the same speed does not; the popup is client-rendered)
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn matching_an_eligible_drivers_speed_banks_crew() {
    for eligible in [false, true] {
        let mut d = Drive::new();
        city_road(&mut d);
        drive_beside(&mut d, eligible);
        assert_eq!(
            d.bank().is_some_and(|s| s.crew > 0),
            eligible,
            "eligible {eligible}, awards {:?}",
            d.bank()
        );
    }
}

// Spec: REP-LIVE-001 (partly: overlapping Speed and Style awards increase the banked multiplier; rendering overlapping popups requires the client)
// Spec: REP-STY-001 (partly: a jump during an active Speed chain adds Style and increases the combined bank)
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn overlapping_airtime_and_speed_bank_more_than_the_separate_awards() {
    let speed = profile(true, false);
    let air = profile(false, true);
    let combined = profile(true, true);
    assert!(speed.speed > 0 && speed.style == 0 && air.speed == 0 && air.style > 0);
    assert!(combined.speed > 0 && combined.style > 0);
    assert!(
        combined.total > speed.total + air.total,
        "speed {speed:?}, airtime {air:?}, combined {combined:?}"
    );
}

fn standstill(drive: &mut Drive) {
    drive.inputs.stats = Some(Stats {
        max_hp: 600,
        stock_max_hp: 300,
        top_speed_mph: 213,
        stock_top_speed_mph: 144,
        zero_to_sixty: 3.03,
        stock_zero_to_sixty: 5.69,
    });
    drive.straight(75, 0.);
}
fn accelerate(drive: &mut Drive) {
    for frame in 1..=90 {
        drive.straight(1, 28.0 * frame as f32 / 90.0);
    }
    drive.straight(45, 28.);
    drive.straight(210, 0.);
}
fn city_road(d: &mut Drive) {
    d.inputs.road = Some(super::Sample {
        speed_limit: 35.,
        speed_limit_override: None,
        distance_to_segment: 1.,
        speed_metres_per_second: 0.,
        wrong_direction: false,
    });
    d.straight(60, 0.);
}
fn drive_beside(d: &mut Drive, eligible: bool) {
    use nfs_world::scoring::{draft, proximity};
    for _ in 0..360 {
        let at = d.inputs.vehicle.unwrap().transform[3];
        let beside = draft::Vehicle {
            identity: 2,
            position: [at[0] + 3., at[1], at[2]],
            velocity: [0., 0., 45.],
        };
        d.inputs.others = vec![beside];
        if eligible {
            d.inputs.participants = vec![proximity::Member {
                set: proximity::HIGH_SPEED_PARTICIPANTS,
                vehicle: beside,
            }];
        }
        d.straight(1, 45.);
    }
    d.inputs.others.clear();
    d.inputs.participants.clear();
    d.straight(210, 0.);
}
fn profile(speeding: bool, jump: bool) -> super::Scores {
    let mut d = Drive::new();
    d.inputs.road = Some(super::Sample {
        speed_limit: if speeding { 35. } else { 100. },
        speed_limit_override: None,
        distance_to_segment: 1.,
        speed_metres_per_second: 0.,
        wrong_direction: false,
    });
    d.straight(60, 0.);
    d.straight(220, 30.);
    d.inputs.vehicle.as_mut().unwrap().airborne = Some(jump);
    d.straight(35, 30.);
    d.inputs.vehicle.as_mut().unwrap().airborne = Some(false);
    d.straight(45, 30.);
    d.straight(210, 0.);
    d.bank().unwrap()
}

// Executes: REP-LIVE-003
// Spec: REP-LIVE-003
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_rep_live_003() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/rep/live-rep-banking.feature"
        )),
        "REP-LIVE-003",
        Drive::new,
        |d, keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "the driver is at a standstill in free roam in a car with a 0–60 acceleration target",
                ) => {
                    standstill(d);
                    assert!(d.bank().is_none_or(|s| s.build == 0));
                }
                ("When", "the driver accelerates through 60 mph within the car's 0–60 target") => {
                    accelerate(d);
                }
                ("Then", "the driving award increases the driver's saved Build REP") => {
                    assert!(
                        d.bank()
                            .is_some_and(|s| super::driver::saved_scores(s).build > 0)
                    );
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: REP-LIVE-004
// Spec: REP-LIVE-004
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_rep_live_004() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/rep/live-rep-banking.feature"
        )),
        "REP-LIVE-004",
        Drive::new,
        |d, keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "the player encounters another car eligible for matching-speed scoring in solo free roam",
                ) => {
                    city_road(d);
                    assert!(d.bank().is_none_or(|s| s.crew == 0));
                }
                ("When", "the player drives alongside another car at matching speed") => {
                    drive_beside(d, true);
                }
                ("Then", "the matching-speed award credits the driver's saved Crew REP") => {
                    assert!(
                        d.bank()
                            .is_some_and(|s| super::driver::saved_scores(s).crew > 0)
                    );
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: REP-LIVE-001
// Spec: REP-LIVE-001
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_rep_live_001() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/rep/live-rep-banking.feature"
        )),
        "REP-LIVE-001",
        Drive::new,
        |d, keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "the driver has started a qualifying Speed chain and has yet to bank it",
                ) => {
                    start_speed_chain(d);
                }
                (
                    "When",
                    "the driver earns airtime during that chain and then banks the awards",
                ) => {
                    jump_and_bank(d);
                }
                (
                    "Then",
                    "the combined Speed and Style bank is greater than the sum of those awards earned separately",
                ) => {
                    assert_stacked_bank(d);
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: REP-STY-001
// Spec: REP-STY-001
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_rep_sty_001() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/rep/style-rep.feature"
        )),
        "REP-STY-001",
        Drive::new,
        |d, keyword, step| {
            match (keyword, step) {
                ("Given", "the driver approaches a jump during an active Speed chain") => {
                    start_speed_chain(d);
                }
                (
                    "When",
                    "the car stays airborne long enough to earn airtime and the driver banks the chain",
                ) => {
                    jump_and_bank(d);
                }
                (
                    "Then",
                    "the bank credits both Style and Speed and exceeds the same two awards earned separately",
                ) => {
                    assert_stacked_bank(d);
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: REP-LIVE-002
// Spec: REP-LIVE-002
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_rep_live_002() {
    let game = nfs_content::installed_fixture::game_dir().expect("requires AFTERHOURS_GAME_DIR");
    let mut index = nfs_content::assets::AssetIndex::open(&game, &Default::default()).unwrap();
    let tanks = index.nitrous_configurations().unwrap();
    for (capacity, full_rep) in [(5., 100), (8., 160), (12., 240)] {
        let tank = tanks.values().find(|c| c.capacity() == capacity).unwrap();
        crate::feature_steps::run(
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../specs/rep/live-rep-banking.feature"
            )),
            "REP-LIVE-002",
            || (Drive::new(), Fuel::full(tank.clone(), 5).unwrap()),
            |(d, fuel), keyword, step| {
                match (keyword, step) {
                    (
                        "Given",
                        "the driver has a full nitrous tank and no other REP award in the chain",
                    ) => {
                        notify(d, fuel);
                        d.straight(60, 10.);
                        assert!(d.bank().is_none() && fuel.fraction() == 1.);
                    }
                    ("When", "the driver uses the full tank in one uninterrupted burn") => {
                        fuel.request(true);
                        notify(d, fuel);
                        for _ in 0..900 {
                            fuel.tick(DT, Buildup::default()).unwrap();
                            notify(d, fuel);
                            d.straight(1, 10.);
                            if fuel.fraction() == 0. {
                                break;
                            }
                        }
                        assert_eq!(fuel.fraction(), 0.);
                        fuel.request(false);
                        notify(d, fuel);
                        d.straight(210, 0.);
                    }
                    (
                        "Then",
                        "the server awards the Perfect Nitrous REP for that tank's full capacity",
                    ) => {
                        assert_eq!(d.bank().unwrap().total, full_rep);
                    }
                    (
                        "Then",
                        "banking the isolated award raises the player's saved REP total by the same amount",
                    ) => {
                        assert_eq!(
                            super::driver::saved_scores(d.bank().unwrap()).total,
                            full_rep
                        );
                    }
                    _ => return false,
                }
                true
            },
        );
    }
}

fn start_speed_chain(d: &mut Drive) {
    city_road(d);
    d.straight(220, 30.);
    assert!(d.bank().is_none(), "speed chain must still be open");
}

fn jump_and_bank(d: &mut Drive) {
    d.inputs.vehicle.as_mut().unwrap().airborne = Some(true);
    d.straight(35, 30.);
    d.inputs.vehicle.as_mut().unwrap().airborne = Some(false);
    d.straight(45, 30.);
    d.straight(210, 0.);
}

fn assert_stacked_bank(d: &mut Drive) {
    let bank = d.bank().unwrap();
    let speed = profile(true, false);
    let air = profile(false, true);
    assert!(speed.speed > 0 && speed.style == 0 && air.style > 0 && air.speed == 0);
    assert!(bank.style > 0 && bank.speed > 0 && bank.total > speed.total + air.total);
}
