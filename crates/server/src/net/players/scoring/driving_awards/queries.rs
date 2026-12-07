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
    drive.inputs.stats = Some(Stats {
        max_hp: 600,
        stock_max_hp: 300,
        top_speed_mph: 213,
        stock_top_speed_mph: 144,
        zero_to_sixty: 3.03,
        stock_zero_to_sixty: 5.69,
    });
    drive.straight(75, 0.);
    assert!(drive.bank().is_none_or(|s| s.build == 0));
    for frame in 1..=90 {
        drive.straight(1, 28.0 * frame as f32 / 90.0);
    }
    drive.straight(45, 28.);
    drive.straight(210, 0.);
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
    use nfs_world::scoring::{draft, proximity};
    for eligible in [false, true] {
        let mut d = Drive::new();
        d.inputs.road = Some(super::Sample {
            speed_limit: 35.,
            speed_limit_override: None,
            distance_to_segment: 1.,
            speed_metres_per_second: 0.,
            wrong_direction: false,
        });
        d.straight(60, 0.);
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
