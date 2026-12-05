// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The traced two-stage trigger against the official fits (police-r5
//! trigger trace, `fit/episodes-fit.tsv`).
use super::*;
use crate::pursuit::tests::rules;

pub(crate) fn road() -> Road {
    Road {
        configuration: road::Configuration {
            max_distance_to_segment: 10.0,
            speeding_min_time: 0.25,
            speeding_over_limit: 0.0,
            excessive_speeding_over_limit: 30.0,
            wrong_way_begin_distance: 75.0,
            wrong_way_end_distance: 30.0,
            wrong_way_min_speed: 20.0,
            speeding_debounce_time: 10.0,
        },
        speed_limit_override: 70.0,
    }
}
fn tracker() -> Tracker {
    Tracker::new(rules(), road())
}
/// Run updates every 50 ms from `from` to `to` with the reports due, as
/// the world loop does (reports first, then the update); every event with
/// its time.
fn run(t: &mut Tracker, from: f64, to: f64, reports: &[(f64, u16)]) -> Vec<(f64, Event)> {
    let mut out = Vec::new();
    let mut next = 0;
    let mut ms = (from * 1000.0).round() as i64;
    while ms as f64 / 1000.0 <= to + 1e-9 {
        let now = ms as f64 / 1000.0;
        while next < reports.len() && reports[next].0 <= now + 1e-9 {
            out.extend(
                t.sighting(reports[next].0, reports[next].1)
                    .into_iter()
                    .map(|e| (now, e)),
            );
            next += 1;
        }
        out.extend(t.update(now).into_iter().map(|e| (now, e)));
        ms += 50;
    }
    out
}

/// E1026 ep3 (mode 2386, r23028): cop 1214 starts the series at 442.170
/// (plb 2352), 1115 joins at 442.514; 1214's next report comes 1.345 s
/// later, so it decays (swap-with-last puts 1115 first) and is re-appended
/// behind it. The trigger at 447.294 names 1115, not the last reporter.
#[test]
fn a_decayed_cop_is_re_appended_behind_the_one_still_seeing() {
    let mut t = tracker();
    let mut reports = vec![(442.170, 1214)];
    reports.extend((0..7).map(|i| (442.514 + 0.866 * f64::from(i), 1115)));
    reports.extend((0..5).map(|i| (443.515 + 0.866 * f64::from(i), 1214)));
    reports.sort_by(|a, b| a.0.total_cmp(&b.0));
    let events = run(&mut t, 442.15, 447.25, &reports);
    assert_eq!(events, [(442.2, Event::PlbCreated)]);
    assert_eq!(t.seen().collect::<Vec<_>>(), [Some(1115), Some(1214)]);
    // A Racing report (the input itself is not modelled) triggers.
    assert_eq!(
        t.offence(447.294, Action::Racing, 0),
        [Event::Start {
            cop: 1115,
            reason: Action::Racing,
            remembered: vec![(Action::Racing, 0)],
        }]
    );
}

/// Non-pursuit plbs are deleted at the last report + ServerVisDecayTime +
/// one update (official +0.114 to +0.232 s with 0.1 s frames); the plb
/// creation follows the series start's report.
#[test]
fn the_plb_lives_from_the_series_start_until_its_cops_decay() {
    let mut t = tracker();
    let events = run(&mut t, 10.0, 13.0, &[(10.01, 7), (10.88, 7)]);
    assert_eq!(
        events,
        [(10.05, Event::PlbCreated), (11.9, Event::PlbDeleted)]
    );
    assert!(!t.plb());
}

/// Offences count only while a cop sees the racer; a non-trigger offence
/// is remembered for FineRememberTime and travels with the trigger; the
/// limiter refuses a Timer action inside its time without moving its slot.
#[test]
fn offences_need_a_seeing_cop_and_only_triggers_start() {
    let mut t = tracker();
    assert!(t.offence(1.0, Action::Speeding, 0).is_empty());
    assert_eq!(t.sighting(2.0, 9), [Event::PlbCreated]);
    // ObeyingSpeedLimit is no trigger; WrongWayDriving neither.
    assert!(t.offence(2.1, Action::ObeyingSpeedLimit, 0).is_empty());
    assert!(t.offence(2.2, Action::CopGrind, 0).is_empty());
    // CopGrind again inside its 5 s Timer: refused, not remembered.
    assert!(t.offence(2.3, Action::CopGrind, 0).is_empty());
    t.update(2.5);
    // 4 s later the first two have left the 3 s memory.
    t.sighting(2.8, 9);
    t.sighting(3.6, 9);
    t.sighting(4.4, 9);
    t.sighting(5.2, 9);
    assert!(t.update(5.25).is_empty());
    assert!(t.offence(5.25, Action::VehicleCollision, 0).is_empty());
    assert_eq!(
        t.offence(5.3, Action::ExcessiveSpeeding, 195),
        [Event::Start {
            cop: 9,
            reason: Action::ExcessiveSpeeding,
            remembered: vec![
                (Action::VehicleCollision, 0),
                (Action::ExcessiveSpeeding, 195)
            ],
        }]
    );
    assert!(t.in_pursuit());
}

/// In a pursuit, sightings go to the join path and leave the seen list
/// alone, and offences go to the pursuit. There is no cool-off after it:
/// Manu ep4 -> ep5 has a new series 0.76 s after the pursuit end.
#[test]
fn sightings_join_the_pursuit_and_a_new_series_follows_its_end() {
    let mut t = tracker();
    t.sighting(1.0, 9);
    assert!(matches!(
        t.offence(1.2, Action::Speeding, 0).as_slice(),
        [Event::Start { .. }]
    ));
    assert_eq!(t.sighting(1.5, 11), [Event::Join(11)]);
    assert_eq!(
        t.offence(1.6, Action::CopSmash, 0),
        [Event::Fine {
            action: Action::CopSmash,
            passed: 0
        }]
    );
    // The plb stays while the pursuit lives, even with nobody seeing.
    assert!(t.update(30.0).is_empty());
    assert!(t.plb());
    t.pursuit_ended(40.0);
    assert!(!t.plb());
    assert!(t.update(40.1).is_empty());
    assert_eq!(t.sighting(40.76, 11), [Event::PlbCreated]);
}

/// The plb's road query: Speeding SpeedingMinTime (0.25 s) after the racer
/// passes 70 mph, at the first update past it (official plb -> mode 0.20 to
/// 0.30 s); ExcessiveSpeeding above 100 mph with k = trunc((mph - 100) *
/// 0.1), passed as 75 + 20k (drag ep2: 195 at k 6).
#[test]
fn the_road_query_raises_speeding_triggers_from_the_racers_speed() {
    let mph = |v: f32| v / 2.236_94;
    let start = |speed: f32| {
        let mut t = tracker();
        t.sighting(100.0, 9);
        let mut now = 100.0;
        loop {
            now += 0.05;
            let events = t.drive(now, 0.05, mph(speed));
            if let Some(Event::Start {
                reason, remembered, ..
            }) = events.into_iter().next()
            {
                return (now - 100.0, reason, remembered);
            }
            assert!(now < 105.0, "no trigger at {speed} mph");
        }
    };
    let (after, reason, remembered) = start(80.0);
    assert!((after - 0.30).abs() < 1e-6, "{after}");
    assert_eq!(reason, Action::Speeding);
    assert_eq!(remembered, [(Action::Speeding, 0)]);
    let (_, reason, remembered) = start(165.5);
    assert_eq!(reason, Action::ExcessiveSpeeding);
    assert_eq!(remembered, [(Action::ExcessiveSpeeding, 195)]);
    // Below the limit nothing triggers; without a plb nothing is queried.
    let mut t = tracker();
    assert!(t.drive(1.0, 0.05, mph(120.0)).is_empty());
    t.sighting(100.0, 9);
    for i in 1..40 {
        let events = t.drive(100.0 + 0.05 * f64::from(i), 0.05, mph(60.0));
        assert!(
            events.iter().all(|e| !matches!(e, Event::Start { .. })),
            "{events:?}"
        );
    }
}

/// One limiter per racer and action spans the plb stage, the pursuit and
/// after it (onActionDetected calls 0x14462ca20 on both paths): a
/// VehicleCollision remembered 2 s before the creation passes again 5 s
/// after it was charged, not 5 s after the creation; a CopSmash fined 2 s
/// before the pursuit ends refuses another 2 s after the end, so it starts
/// no new pursuit.
#[test]
fn one_limiter_spans_the_plb_stage_the_pursuit_and_after() {
    let mut t = tracker();
    t.sighting(10.0, 9);
    assert!(t.offence(10.0, Action::VehicleCollision, 0).is_empty());
    assert!(matches!(
        t.offence(12.0, Action::Speeding, 0).as_slice(),
        [Event::Start { .. }]
    ));
    // In the pursuit: refused until 15.0 (5 s after 10.0), then passed.
    assert!(t.offence(14.9, Action::VehicleCollision, 0).is_empty());
    assert_eq!(
        t.offence(15.0, Action::VehicleCollision, 0),
        [Event::Fine {
            action: Action::VehicleCollision,
            passed: 0
        }]
    );
    assert_eq!(
        t.offence(38.0, Action::CopSmash, 0),
        [Event::Fine {
            action: Action::CopSmash,
            passed: 0
        }]
    );
    t.pursuit_ended(40.0);
    assert!(t.update(40.1).is_empty());
    assert_eq!(t.sighting(40.5, 9), [Event::PlbCreated]);
    // 4 s after the CopSmash charged in the pursuit: refused, no trigger.
    assert!(t.offence(42.0, Action::CopSmash, 0).is_empty());
    assert!(!t.in_pursuit());
    // 5 s after it: passed, and CopSmash is an IsPursuitTrigger.
    assert!(matches!(
        t.offence(43.0, Action::CopSmash, 0).as_slice(),
        [Event::Start {
            reason: Action::CopSmash,
            ..
        }]
    ));
}

/// The plb's deletion keeps the remembered fines (update 0x144636fa0
/// deletes only the plb); they leave by FineRememberTime alone. A new
/// sighting and a trigger inside the 3 s carry the earlier offence.
#[test]
fn the_plb_deletion_keeps_the_remembered_fines() {
    let mut t = tracker();
    t.sighting(10.0, 9);
    assert!(t.offence(10.1, Action::VehicleCollision, 0).is_empty());
    assert_eq!(t.update(11.05), [Event::PlbDeleted]);
    assert_eq!(t.sighting(11.5, 9), [Event::PlbCreated]);
    assert_eq!(
        t.offence(12.0, Action::Speeding, 0),
        [Event::Start {
            cop: 9,
            reason: Action::Speeding,
            remembered: vec![(Action::VehicleCollision, 0), (Action::Speeding, 0)],
        }]
    );
}

/// Expiry and a deleted cop's entry use the client's swap-with-last
/// removal (0x14463719d, 0x14463704a), so the list order changes: the
/// replay follows that order (onPursuitCreated walks the list).
#[test]
fn removals_swap_the_last_entry_into_place() {
    let mut t = tracker();
    t.sighting(10.0, 7);
    t.sighting(10.1, 8);
    t.sighting(10.2, 9);
    t.forget(&[8, 9]);
    // The deleted cop keeps its place with a null handle until the update.
    assert_eq!(t.seen().collect::<Vec<_>>(), [None, Some(8), Some(9)]);
    assert!(t.update(10.25).is_empty());
    assert_eq!(t.seen().collect::<Vec<_>>(), [Some(9), Some(8)]);
    let mut t = tracker();
    t.sighting(10.0, 9);
    t.offence(10.0, Action::VehicleCollision, 0);
    t.sighting(10.8, 9);
    t.offence(11.0, Action::ObjectSmash, 0);
    t.sighting(11.6, 9);
    t.sighting(12.4, 9);
    t.offence(12.5, Action::ObeyingSpeedLimit, 0);
    assert!(t.update(13.05).is_empty());
    assert_eq!(
        t.offence(13.1, Action::Speeding, 0),
        [Event::Start {
            cop: 9,
            reason: Action::Speeding,
            remembered: vec![
                (Action::ObeyingSpeedLimit, 0),
                (Action::ObjectSmash, 0),
                (Action::Speeding, 0)
            ],
        }]
    );
}

/// The update removes null handles and decayed entries in one
/// swap-with-last pass (0x14463701f-0x14463709e): `[A decayed, B deleted,
/// C, D]` becomes `[D, C]`, so the trigger names D. Two passes (the deleted
/// cop first, then the decay) would give `[C, D]` and name C.
#[test]
fn deleted_and_decayed_entries_leave_in_one_pass() {
    let mut t = tracker();
    t.sighting(10.0, 1);
    t.sighting(10.5, 2);
    t.sighting(10.6, 3);
    t.sighting(10.7, 4);
    t.forget(&[1, 3, 4]);
    assert!(t.update(11.05).is_empty());
    assert_eq!(t.seen().collect::<Vec<_>>(), [Some(4), Some(3)]);
    assert!(matches!(
        t.offence(11.1, Action::Speeding, 0).as_slice(),
        [Event::Start { cop: 4, .. }]
    ));
}

/// An offence while `seen[0]` is a deleted cop the update has not removed
/// yet does nothing, and skips the limiter (0x14463027a-0x14463028b): the
/// same offence passes once the update removed the null entry.
#[test]
fn a_null_first_entry_skips_the_offence_and_the_limiter() {
    let mut t = tracker();
    t.sighting(10.0, 9);
    t.forget(&[]);
    assert_eq!(t.sighting(10.1, 8), []);
    assert!(t.offence(10.2, Action::VehicleCollision, 0).is_empty());
    assert!(t.offence(10.3, Action::Speeding, 0).is_empty());
    assert!(!t.in_pursuit());
    assert!(t.update(10.4).is_empty());
    assert_eq!(t.seen().collect::<Vec<_>>(), [Some(8)]);
    // The VehicleCollision slot did not move at 10.2: it passes now.
    assert!(t.offence(10.5, Action::VehicleCollision, 0).is_empty());
    assert_eq!(
        t.offence(10.6, Action::Speeding, 0),
        [Event::Start {
            cop: 8,
            reason: Action::Speeding,
            remembered: vec![(Action::VehicleCollision, 0), (Action::Speeding, 0)],
        }]
    );
}
