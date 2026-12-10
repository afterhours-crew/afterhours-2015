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
// Spec: PUR-TRG-DEC-005
// Spec: PUR-TRG-SEE-001 (partly: asserts the watching object's creation and that nothing else happens; the seen list is not read at that moment)
// Spec: PUR-TRG-TRG-001 (partly: only the Racing row)
// Spec: PUR-TRG-TRG-003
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
// Spec: PUR-TRG-DEC-001 (partly: asserted through the watching object's deletion on a 50 ms grid; the seen list is not read)
// Spec: PUR-TRG-DEC-003
// Spec: PUR-TRG-SEE-001 (partly: asserts the watching object's creation and that no pursuit starts; the seen list is not read)
// Spec: PUR-TRG-SEE-002 (partly: the renewed time is asserted through the later deletion time; that the cop is still the only entry is not asserted)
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
// Spec: PUR-TRG-MEM-001 (partly: asserts only that nothing starts; that the offence is not remembered and that the fine limit is untouched is not asserted)
// Spec: PUR-TRG-MEM-003 (partly: asserts the offence and its amount travel with the later start; the remembered time is not read)
// Spec: PUR-TRG-MEM-004
// Spec: PUR-TRG-TRG-001 (partly: only the ExcessiveSpeeding row)
// Spec: PUR-TRG-TRG-002 (partly: ObeyingSpeedLimit, CopGrind and VehicleCollision rows only; 'is remembered' is asserted for VehicleCollision only)
// Spec: PUR-TRG-TRG-006 (partly: asserts the ordered list handed to the new pursuit, not the charging; that nothing stays remembered is not asserted)
#[test]
fn offences_need_a_seeing_cop_and_only_triggers_start() {
    let mut t = tracker();
    assert!(t.offence(1.0, Action::Speeding, 0).is_empty());
    assert_eq!(t.sighting(2.0, 9), [Event::PlbCreated]);
    // ObeyingSpeedLimit is no trigger; WrongWayDriving neither.
    assert!(t.offence(2.1, Action::ObeyingSpeedLimit, 0).is_empty());
    // The scene is younger than CopGrind's five-second allowance.
    assert!(t.offence(2.2, Action::CopGrind, 0).is_empty());
    assert!(t.offence(2.3, Action::CopGrind, 0).is_empty());
    t.update(2.5);
    // 4 s later the first two have left the 3 s memory.
    t.sighting(2.8, 9);
    t.sighting(3.6, 9);
    t.sighting(4.4, 9);
    t.sighting(5.2, 9);
    assert!(t.update(5.25).is_empty());
    assert_eq!(
        t.offence(5.25, Action::VehicleCollision, 0),
        [Event::SirenBlip(9)]
    );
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

// Spec: PUR-TRG-SIR-001 (partly: checks which driving offences warn the racer)
#[test]
fn the_first_watching_officer_warns_for_each_non_triggering_driving_offence() {
    for action in [
        Action::CopGrind,
        Action::VehicleCollision,
        Action::VehicleNearMiss,
        Action::WrongWayDriving,
        Action::ObjectSmash,
    ] {
        let mut t = tracker();
        t.sighting(11.0, 9);
        t.sighting(11.0, 8);
        assert_eq!(
            t.offence(11.1, action, 0),
            [Event::SirenBlip(9)],
            "{action:?}"
        );
        assert!(!t.in_pursuit());
    }
}

/// In a pursuit, sightings go to the join path and leave the seen list
/// alone, and offences go to the pursuit. There is no cool-off after it:
/// Manu ep4 -> ep5 has a new series 0.76 s after the pursuit end.
// Spec: PUR-TRG-DEC-007
// Spec: PUR-TRG-END-001 (partly: asserts the tracker's own state after the end, not the deletion sent to the client nor its frame)
// Spec: PUR-TRG-END-002 (partly: the seen list is not read)
// Spec: PUR-TRG-REF-001 (partly: the tracker returns one fine and no second start; the charge to the live pursuit is not asserted)
// Spec: PUR-TRG-SEE-008 (partly: asserts the sighting is taken as a join and creates no watching object; the seen list is not read)
// Spec: PUR-TRG-TRG-001 (partly: only the Speeding row)
#[test]
fn sightings_join_the_pursuit_and_a_new_series_follows_its_end() {
    let mut t = tracker();
    t.sighting(11.0, 9);
    assert!(matches!(
        t.offence(11.2, Action::Speeding, 0).as_slice(),
        [Event::Start { .. }]
    ));
    assert_eq!(t.sighting(11.5, 11), [Event::Join(11)]);
    assert_eq!(
        t.offence(11.6, Action::CopSmash, 0),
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
// Spec: PUR-OFF-SPD-002 (partly: runs on steps of 50 ms (Speeding after 0.30 s), not on host updates of 1/30 s: the eighth update is not asserted.)
// Spec: PUR-OFF-SPD-004 (partly: one row only (165.5 mph, handed on as 195, which is step 6), on steps of 50 ms.)
// Spec: PUR-OFF-SPD-005 (partly: asserts ExcessiveSpeeding alone at 165.5 mph on steps of 50 ms; the eighth update is not asserted.)
#[test]
fn the_road_query_raises_speeding_triggers_from_the_racers_speed() {
    let mph = |v: f32| v / 2.236_94;
    let start = |speed: f32| {
        let mut t = tracker();
        t.sighting(100.0, 9);
        let mut now = 100.0;
        loop {
            now += 0.05;
            let events = t.drive(now, 0.05, &World::on_road(mph(speed)));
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
    assert!(t.drive(1.0, 0.05, &World::on_road(mph(120.0))).is_empty());
    t.sighting(100.0, 9);
    for i in 1..40 {
        let events = t.drive(
            100.0 + 0.05 * f64::from(i),
            0.05,
            &World::on_road(mph(60.0)),
        );
        assert!(
            events.iter().all(|e| !matches!(e, Event::Start { .. })),
            "{events:?}"
        );
    }
}

/// The racer's chassis on the official host's walks from the plb's first
/// query update: `(walk, metres from the lane, mph)`. The speeds and poses
/// are RECORDED (capture `manu, robyn, outlaw Easy career races.ahcap`;
/// the distance is the installed road network's at the recorded pose).
/// Which sample the host held on which walk is CONSTRUCTED, not recorded:
/// the rows hold one movement sample for up to three walks (research
/// scratch `police-r16/replay-clocks/tt020-speed-sources.tsv`, episodes 3
/// and 4), and whether the host's entity transform advances between
/// samples is not traced. Both tests below stand on that assignment.
const MRO_EP3_WALKS: [(u32, f32, f32); 8] = [
    (436_732, 9.454_214, 73.954_73),
    (436_733, 8.316_515, 74.232_185),
    (436_734, 7.068_437_6, 74.232_185),
    (436_735, 7.068_437_6, 74.232_185),
    (436_736, 7.068_437_6, 74.403_51),
    (436_737, 5.803_044_3, 74.403_51),
    (436_738, 5.803_044_3, 74.644_516),
    (436_739, 4.533_213_6, 75.100_89),
];
const TT020_EP4_WALKS: [(u32, f32, f32); 8] = [
    (451_104, 3.080_968_6, 102.316_505),
    (451_105, 2.918_785_8, 102.565_506),
    (451_106, 2.758_654_8, 102.905_266),
    (451_107, 2.588_157_7, 102.905_266),
    (451_108, 2.588_157_7, 103.190_926),
    (451_109, 2.426_514_6, 103.478_73),
    (451_110, 2.257_965_8, 104.149_63),
    (451_111, 1.938_168_2, 104.437_74),
];

/// The walk a plb created on the first of `walks` opens its pursuit on,
/// with its reason and remembered fines, when its road query starts on
/// `memory`.
fn opening(walks: &[(u32, f32, f32)], memory: QueryMemory) -> (u32, Action, Vec<(Action, i32)>) {
    let at = |walk: u32| f64::from(walk) / 30.0;
    let mut t = tracker().with_query_memory(memory);
    t.sighting(at(walks[0].0), 9);
    for &(walk, distance, mph) in walks {
        let speed = mph / road::METRES_PER_SECOND_TO_MPH;
        let world = World {
            speed_mps: speed,
            road: Some(road::Sample {
                speed_limit: 55.0,
                speed_limit_override: None,
                distance_to_segment: distance,
                speed_metres_per_second: speed,
                wrong_direction: false,
            }),
            racing: false,
        };
        for event in t.drive(at(walk), WALK_SECONDS, &world) {
            if let Event::Start {
                reason, remembered, ..
            } = event
            {
                return (walk, reason, remembered);
            }
        }
    }
    panic!("no pursuit on these walks");
}

/// A duration field after `updates` counted host updates.
fn counted(updates: u32) -> f32 {
    (0..updates).fold(0.0, |sum, _| sum + WALK_SECONDS)
}

/// Stanley Shakedown's first chase (MRO TT020 ep4, mode 6892). The
/// official host names Speeding (start notification action 9, row 152856)
/// and its mode starts between walks 451103 and 451106; its first cooldown
/// starts on walk 451377, the creation bound's 272 walks after walk 451105
/// (`host::tests::tt020_cooldowns_follow_the_creation_bound_or_the_hidden_time`).
/// The racer is above 100 mph on every walk the plb lives, so a query that
/// starts on zeros counts both durations together and raises
/// ExcessiveSpeeding on its eighth update, walk 451111. The constructor
/// writes neither duration nor the immediate-check byte ([`QueryMemory`]),
/// so the official query started on what its allocation held: only a
/// speeding duration of six counted updates beside a smaller excessive one
/// gives Speeding on walk 451105. FITTED, not recorded: no capture holds the
/// host's heap. An immediate check gives ExcessiveSpeeding at once, which
/// the official host did not send.
// Spec: PUR-OFF-SPD-005 (partly: the rested query's eighth update on recorded speeds; the other rows start the query on handed-in memory, which no scenario describes)
#[test]
fn tt020_ep4_opens_on_speeding_only_from_six_updates_left_in_the_querys_memory() {
    let rested = opening(&TT020_EP4_WALKS, QueryMemory::default());
    assert_eq!(
        rested,
        (
            451_111,
            Action::ExcessiveSpeeding,
            vec![(Action::ExcessiveSpeeding, 75)]
        )
    );
    for left in 1..8 {
        let (walk, reason, remembered) = opening(
            &TT020_EP4_WALKS,
            QueryMemory {
                speeding_duration: counted(left),
                ..QueryMemory::default()
            },
        );
        assert_eq!(walk, 451_111 - left, "{left} updates left");
        assert_eq!(reason, Action::Speeding);
        assert_eq!(remembered, [(Action::Speeding, 0)]);
        // The official opening: Speeding, 272 walks before walk 451377.
        assert_eq!(walk == 451_377 - 272, left == 6);
    }
    // The same six updates in both durations are ExcessiveSpeeding again.
    let both = opening(
        &TT020_EP4_WALKS,
        QueryMemory {
            speeding_duration: counted(6),
            excessive_duration: counted(6),
            ..QueryMemory::default()
        },
    );
    assert_eq!((both.0, both.1), (451_105, Action::ExcessiveSpeeding));
    let immediate = opening(
        &TT020_EP4_WALKS,
        QueryMemory {
            immediate_speeding_check: true,
            ..QueryMemory::default()
        },
    );
    assert_eq!(
        (immediate.0, immediate.1),
        (451_104, Action::ExcessiveSpeeding)
    );
    // The creation snapshot follows the opening offence. The event's
    // pursuit (heat range 5..7, total topped up to 500) gets the official
    // rows [[0, 1, 450], [9, 1, 50]] from the fitted memory and this
    // server's [[0, 1, 425], [10, 1, 75]] from zeros.
    let snapshot = |remembered: &[(Action, i32)]| {
        let (_, created) = crate::pursuit::Pursuit::create(
            rules(),
            f64::from(451_105_u32) / 30.0,
            crate::pursuit::HeatRange::new(5, 7).unwrap(),
            remembered,
            Some(crate::pursuit::Activation::Instance),
        )
        .unwrap();
        match &created[0] {
            crate::pursuit::Output::Created(snapshot) => snapshot.entries.clone(),
            other => panic!("{other:?}"),
        }
    };
    let fitted = opening(
        &TT020_EP4_WALKS,
        QueryMemory {
            speeding_duration: counted(6),
            ..QueryMemory::default()
        },
    );
    assert_eq!(
        snapshot(&fitted.2),
        [(Action::IgnoredSurrender, 450), (Action::Speeding, 50)]
    );
    assert_eq!(
        snapshot(&rested.2),
        [
            (Action::IgnoredSurrender, 425),
            (Action::ExcessiveSpeeding, 75)
        ]
    );
}

/// The Outlaw 02 roadblock pursuit (MRO ep3, mode 5418): Speeding, the
/// recorded official mode start between walks 436733 and 436736. On the
/// CONSTRUCTED walks above the racer is on the road above 70 mph from walk
/// 436732, where this server creates the plb (the recorded sighting's
/// delivery), so a query that starts on zeros raises Speeding on walk
/// 436739, three walks after the recorded interval. Since the decision of
/// 10 December 2026 (option (b), cache/scratch/post-prologue/r29/
/// DECISION.md; specs/proposals/pursuit-opening-solo-official.md) the
/// story case compares this opening with the official solo opening,
/// 436738..436739 (S + 7 for the recorded sighting, S = 436731 or 436732):
/// the recorded interval needed another connected player's earlier
/// sighting, which no recording holds. What this shows and no more:
/// counted updates left in the speeding duration move the opening one walk
/// each, three to six of them into the interval, and an immediate check
/// opens on walk 436732. That is arithmetically the same as a query that
/// started three to six walks earlier on zeros, so it does NOT show that
/// the official opening depends on the query's unwritten memory (review
/// defect D1, 2026-12-08): the official logic 5416 is published at
/// 2461.769 s (about walk 436730), before the host acknowledged the
/// recorded sighting, and PursuitInfo 5417 eight updates later. What
/// created that earlier tracker is settled as far as the image goes
/// (rounds 28 and 29): only a received sighting call creates one, so
/// another connection's sighting did (INFERRED: another player's client).
/// Whether the transform the query reads (0x1446a0bc8) advances between
/// movement samples stays OPEN; it does not move the solo opening, because
/// the host holds revision 436702 (on the road) before walk 436731.
// Spec: PUR-OFF-SPD-002 (partly: the rested query's eighth update on recorded speeds; the other rows start the query on handed-in memory, which no scenario describes)
#[test]
fn mro_ep3_from_zeros_opens_three_walks_late_and_each_update_left_moves_it_one_walk() {
    let rested = opening(&MRO_EP3_WALKS, QueryMemory::default());
    assert_eq!(
        rested,
        (436_739, Action::Speeding, vec![(Action::Speeding, 0)])
    );
    for left in 0..8 {
        let (walk, reason, _) = opening(
            &MRO_EP3_WALKS,
            QueryMemory {
                speeding_duration: counted(left),
                ..QueryMemory::default()
            },
        );
        assert_eq!(walk, 436_739 - left, "{left} updates left");
        assert_eq!(reason, Action::Speeding);
        assert_eq!((436_733..=436_736).contains(&walk), (3..=6).contains(&left));
    }
    let immediate = opening(
        &MRO_EP3_WALKS,
        QueryMemory {
            immediate_speeding_check: true,
            ..QueryMemory::default()
        },
    );
    assert_eq!((immediate.0, immediate.1), (436_732, Action::Speeding));
}

/// The racer's speed in mph from a recorded chassis velocity (m/s).
fn recorded_mph(velocity: [f32; 3]) -> f32 {
    velocity.iter().map(|v| v * v).sum::<f32>().sqrt() * road::METRES_PER_SECOND_TO_MPH
}

/// The Outlaw 02 roadblock pursuit again, on what the official host held
/// before the recorded sighting reached it.
///
/// TRACED (flat client image): a racer's plb is created without a pursuit
/// in one place only, the sighting handler 0x14462c2e0 at 0x14462c423
/// (first entry of an empty seen list); the handler's one reference is the
/// delegate the tracker registers for the Cops method 0 call at
/// 0x1446320fa. The other creation, 0x144634def in 0x144634d70, is reached
/// only from the pursuit's own creation (0x144601c89), and the pursuit
/// start 0x144636b30 only from onActionDetected (0x144630351), which needs
/// a seen cop. So the host's plb 5416 came from a sighting call.
///
/// OBSERVED (capture `manu, robyn, outlaw Easy career races.ahcap`, world
/// decode rows): the recording client's sighting `[1106, 377]` is its
/// sequence 1018 (row 127183, 2461.720 s), which also carries racer
/// revision 436704; a client sequence `n` carries revision `n + 435686`
/// here (1014: 436700, 1016: 436702, 1020: 436706, 1022: 436708). Host
/// frame 24600 (rows 127186-127187, 2461.769 s, walk 436730) acknowledges
/// 1016, relays racer revision 436702 and already holds plb 5416; the frame
/// before it (row 127181, walk 436727) acknowledges 1014 and has no plb. So
/// the plb was created on walk 436728, 436729 or 436730 by a sighting call
/// that is NOT the recorded one, and no recording holds it. Who sent it is
/// INFERRED: another connection's report of the same pair. A client does
/// report a cop it does not simulate and a racer that is not its own
/// (OBSERVED, outlaw drag capture row 117287, 2296.668 s: the recorder
/// reports `[7564, 108]` while cop 7564's poses come from the host, rows
/// 117281 and 117288). The client's side was traced from the cop dispatch
/// manager's call into the client tracker (0x14426bfc0 to 0x14426bdb0) and
/// its ray cast 0x144268f90; round 29 traced what raises that call, the
/// client rule LookForLawbreakersBehaviour 0x14427d170, which tests neither
/// the local player nor the connection. That the host never makes the
/// sighting call itself is TRACED since round 28 (its send paths hand
/// messages only to connections, 0x1439d13b0 and 0x14411d5d0, and no
/// rel32 branch enters the handler from outside): cache/scratch/post-prologue/
/// r28/sighting/DECISION.md and r29/DECISION.md.
///
/// The road (RECORDED poses, the installed network's distances): revision
/// 436700 is 10.406 m from the lane, past the 10 m limit; revision 436702
/// is 9.454 m. The host held 436700 on walk 436727 and 436702 on walk
/// 436730 (its relays); whether it first read 436702 on walk 436729 or
/// 436730 is not in the capture: host frames are 1/30 s apart, so a frame
/// of walk 436729 would have reached the recorder about 2461.736 s, 83 ms
/// after sequence 1016 was sent; sequence 1017, sent 83 ms before row
/// 127187, is not acknowledged in it, and 1020 is acknowledged 82 ms after
/// it was sent (row 127191).
///
/// The official mode's first record (row 127205, walk 436739) is 0.101292 s
/// old, three walks: the pursuit opened on walk 436736, the last walk of
/// the recorded interval 436733..436736. Since the decision of 10 December
/// 2026 (option (b), cache/scratch/post-prologue/r29/DECISION.md) the story
/// case compares the official solo opening 436738..436739 instead (the
/// recorded sighting on walk 436731 or 436732, plus seven); this test keeps
/// showing how the recorded interval arises from an earlier sighting.
///
/// What this test shows with the server's own tracker, started on zeros: a
/// sighting on walk 436728 or 436729 (CONSTRUCTED: the walk of the call no
/// recording holds) with revision 436702 read on walk 436729 opens on walk
/// 436736, the official walk; the same sighting with 436702 first read on
/// walk 436730 opens on 436737, one walk late; the recorded sighting alone,
/// delivered on walk 436732, opens on 436739 (the test above). The walks
/// after 436730 do not matter to the count: every recorded revision from
/// 436702 on is on the road above 70 mph.
// Spec: PUR-OFF-SPD-002 (partly: eight updates of a rested query on recorded speeds; the sighting's walk is not the recorded one)
#[test]
fn mro_ep3_a_sighting_before_the_recorded_one_opens_on_the_official_walk() {
    // Revisions 436700 and 436702 (rows 127177 and 127180).
    let off_road = (10.406_f32, recorded_mph([18.5, -0.6875, 27.1875]));
    let on_road = (9.454_214_f32, recorded_mph([19.5625, -0.1875, 26.53125]));
    assert!(off_road.1 > 70.0 && on_road.1 > 70.0);
    let walks = |created: u32, first_on_road: u32| -> Vec<(u32, f32, f32)> {
        let mut walks: Vec<(u32, f32, f32)> = (created..436_732)
            .map(|walk| {
                let (distance, mph) = if walk < first_on_road {
                    off_road
                } else {
                    on_road
                };
                (walk, distance, mph)
            })
            .collect();
        walks.extend_from_slice(&MRO_EP3_WALKS);
        walks
    };
    let speeding = |walk| (walk, Action::Speeding, vec![(Action::Speeding, 0)]);
    for created in [436_728, 436_729] {
        assert_eq!(
            opening(&walks(created, 436_729), QueryMemory::default()),
            speeding(436_736),
            "plb created on walk {created}, revision 436702 read on walk 436729"
        );
        assert_eq!(
            opening(&walks(created, 436_730), QueryMemory::default()),
            speeding(436_737),
            "plb created on walk {created}, revision 436702 read on walk 436730"
        );
    }
    // The recorded sighting alone: created on its delivery, walk 436732.
    assert_eq!(
        opening(&MRO_EP3_WALKS, QueryMemory::default()),
        speeding(436_739)
    );
}

/// The pause after a speeding offence is measured on the clock each query
/// update reads itself (TRACED 0x1446a0ba5 `call 0x14402a810`: the host's
/// wall timer, read live under its lock through 0x143a74450), while the
/// durations add the update's fixed 1/30 s. On updates exactly 1/30 s
/// apart the 301st is the first past 10.0 s and the 308th raises
/// ObeyingSpeedLimit; a host whose 300th update reads its clock a hair past
/// 10.0 s raises it on the 307th. MRO ep3 (OBSERVED): Speeding is in the
/// host row stamped walk 443093 and the second ObeyingSpeedLimit after it
/// in the row stamped 443705, 612 walks on; rows are three walks apart, so
/// the two pauses took 614 walks at most, not 616. Two pauses that ended
/// on the 300th update put the third ObeyingSpeedLimit on walk 444012 or
/// 444013, before the host reads the sample that brings cop 1476 within
/// the 30 m of the far-cop uplift: the official 50, where this server's
/// exact grid gives walk 444015 and 55. RECORDED poses: the host row
/// stamped 444011 relays the cop's revision 443983, 33.7 m from the racer;
/// revision 443985, 31.5 m, was sent by the client only and no host row
/// relays it; the row stamped 444014 relays revision 443987, 29.4 m.
/// INFERRED: that the host still held a sample earlier than revision
/// 443987 on the fine's walk. FITTED: no capture holds the host's clock
/// readings.
// Spec: PUR-OFF-SPD-006 (partly: the 308th update on exact updates; the 307th is on handed-in clock readings, which no scenario describes)
// Spec: PUR-OFF-SPD-008 (partly: the ObeyingSpeedLimit 308 updates after a Speeding on exact updates; its fine is not read)
#[test]
fn the_speeding_pause_is_read_from_the_clock_of_each_update() {
    let at = |mph: f32| World::on_road(mph / road::METRES_PER_SECOND_TO_MPH);
    // The walks from a Speeding to the next ObeyingSpeedLimit when the
    // update `late` walks after it reads its clock `by` seconds late.
    let pause = |late: u32, by: f64| {
        let mut t = tracker();
        let mut walk = 3_000_u32;
        t.sighting(f64::from(walk) / 30.0, 9);
        let speeding = loop {
            let events = t.drive(f64::from(walk) / 30.0, WALK_SECONDS, &at(80.0));
            if matches!(
                events.as_slice(),
                [Event::Start {
                    reason: Action::Speeding,
                    ..
                }]
            ) {
                break walk;
            }
            assert!(events.is_empty(), "{events:?}");
            walk += 1;
        };
        loop {
            walk += 1;
            let lateness = if walk - speeding == late { by } else { 0.0 };
            let events = t.drive(f64::from(walk) / 30.0 + lateness, WALK_SECONDS, &at(56.0));
            if let [Event::Fine { action, .. }] = events.as_slice() {
                assert_eq!(*action, Action::ObeyingSpeedLimit);
                return walk - speeding;
            }
            assert!(events.is_empty(), "{events:?}");
        }
    };
    assert_eq!(pause(0, 0.0), 308);
    assert_eq!(pause(300, 1e-6), 307);
    // A late reading on any other update changes nothing.
    assert_eq!(pause(299, 1e-6), 308);
    assert_eq!(pause(301, 1e-6), 308);
    // Two such pauses fit the official rows' 614 walks; two exact ones do not.
    assert!(2 * pause(300, 1e-6) <= 443_705 - 443_093 + 2);
    assert!(2 * pause(0, 0.0) > 443_705 - 443_093 + 2);
}

/// A fine remembered before the pursuit and one charged during it use the
/// same limiter. Releasing the chased participant ends that ownership.
// Spec: PUR-FIN-LIM-001 (partly: only VehicleCollision (4.9 s) and CopSmash (4 s); asserted as the limiter's refusal, the total is not read)
// Spec: PUR-FIN-LIM-002 (partly: asserts that the tracker passes VehicleCollision at exactly 5.0 s; the resulting charge is not read)
// Spec: PUR-FIN-LIM-004 (partly: asserts a refused VehicleCollision at 14.9 s still passes at 15.0 s; no CopSmash charge after the 20/23/25 s sequence is checked)
// Spec: PUR-FIN-LIM-005 (partly: asserts the tracker rejects at 14.9 s and emits a fine at 15.0 s; the amounts charged to the pursuit are not read)
// Spec: PUR-FIN-LIM-006
// Spec: PUR-TRG-END-002
// Spec: PUR-TRG-MEM-007 (partly: asserts a limit-refused CopSmash starts nothing; that it is not remembered is not asserted)
// Spec: PUR-TRG-TRG-001 (partly: only the Speeding and CopSmash rows)
#[test]
fn the_limiter_survives_creation_and_resets_when_the_racer_is_released() {
    let mut t = tracker();
    t.sighting(10.0, 9);
    assert_eq!(
        t.offence(10.0, Action::VehicleCollision, 0),
        [Event::SirenBlip(9)]
    );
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
    assert!(t.offence(39.9, Action::CopSmash, 0).is_empty());
    t.pursuit_ended(40.0);
    assert_eq!(t.seen().count(), 0);
    assert_eq!(t.sighting(40.5, 11), [Event::PlbCreated]);
    assert_eq!(t.seen().collect::<Vec<_>>(), [Some(11)]);
    // The old chase's five-second lockout cannot suppress the first smash.
    let events = t.offence(42.0, Action::CopSmash, 0);
    let [
        Event::Start {
            cop: 11,
            reason: Action::CopSmash,
            remembered,
        },
    ] = events.as_slice()
    else {
        panic!("expected a new pursuit for the collision, got {events:?}");
    };
    let (pursuit, _) = crate::pursuit::Pursuit::create(
        rules(),
        42.0,
        crate::pursuit::HeatRange::new(0, 4).unwrap(),
        remembered,
        None,
    )
    .unwrap();
    assert_eq!(pursuit.total_fine(), 150);
}

// Executes: PUR-FIN-LIM-006
// Spec: PUR-FIN-LIM-006
#[test]
fn executes_pur_fin_lim_006() {
    crate::feature_steps::example(
        include_str!("../../../../../specs/police/fines-between-pursuits.feature"),
        "PUR-FIN-LIM-006",
        &[
            "Given the driver was fined for hitting a police car two seconds before police closed the chase",
            "Given another officer has since spotted the driver",
            "When the driver hits a police car two seconds after the previous chase closed",
            "Then the new collision starts a pursuit and counts toward its fine",
        ],
        the_limiter_survives_creation_and_resets_when_the_racer_is_released,
    );
}

#[test]
fn cancelling_a_start_that_no_mode_accepted_preserves_the_offence_timer() {
    let mut t = tracker();
    t.sighting(10.0, 9);
    assert!(matches!(
        t.offence(10.0, Action::CopSmash, 0).as_slice(),
        [Event::Start { .. }]
    ));
    t.cancel_start(10.0);
    t.sighting(11.0, 9);
    assert!(t.offence(11.0, Action::CopSmash, 0).is_empty());
    t.sighting(15.0, 9);
    assert!(matches!(
        t.offence(15.0, Action::CopSmash, 0).as_slice(),
        [Event::Start { .. }]
    ));
}

#[test]
fn replacing_the_police_scene_drops_the_old_manager_s_fine_slots() {
    let mut racer = tracker();
    racer.sighting(100.0, 9);
    assert!(matches!(
        racer.offence(100.0, Action::CopSmash, 0).as_slice(),
        [Event::Start { .. }]
    ));
    racer.reset_fine_clock();
    assert!(racer.offence(101.0, Action::CopSmash, 0).is_empty());

    let mut scene = FineClock::default();
    for _ in 0..151 {
        scene.advance(WALK_SECONDS);
    }
    racer.sample_fine_clock(scene);
    assert_eq!(
        racer.offence(106.0, Action::CopSmash, 0),
        [Event::Fine {
            action: Action::CopSmash,
            passed: 0
        }]
    );
}

/// The limiter subtracts two f32 clock times (TRACED: a Timer action's
/// pass stores the f32 clock in the slot at 0x14462cac5, the check is
/// 0x14462caa8-0x14462cab9 `subss` then `comiss`): the rounding of each absolute time decides, not the f64
/// difference. Racing (10 s): a slot at 65530.003 s and a poll at
/// 65540.0035 s (10.0005 s later) round to 65530.0039 and 65540.0, 9.996
/// s apart, so the poll is refused; a slot at 99990.3005 s and a poll at
/// 100000.3 s (9.9995 s later) round to 99990.2969 and 100000.2969, 10.0
/// s apart, so it passes. A comparison of the f64 difference, or of that
/// difference cast to f32 (police-r8 cae2ee76), decides both the other way.
// Spec: PUR-FIN-LIM-003 (partly: checks subtraction of sampled readings at two rounding boundaries; the separate scenario runs the long-lived clock.)
#[test]
fn the_limiter_subtracts_two_f32_clock_times() {
    let mut t = tracker();
    t.sighting(65_529.0, 9);
    assert!(matches!(
        t.offence(65_529.0, Action::Speeding, 0).as_slice(),
        [Event::Start { .. }]
    ));
    let racing = [Event::Fine {
        action: Action::Racing,
        passed: 0,
    }];
    assert_eq!(t.offence(65_530.003, Action::Racing, 0), racing);
    assert!(t.offence(65_540.003_5, Action::Racing, 0).is_empty());
    assert_eq!(t.offence(99_990.300_5, Action::Racing, 0), racing);
    assert_eq!(t.offence(100_000.3, Action::Racing, 0), racing);
}

// Spec: PUR-FIN-LIM-003
#[test]
fn a_long_running_police_clock_spaces_racing_fines() {
    // At 30 updates per second the scene reaches this range after about
    // 18 hours. Each further 1/30 s delivery advances its f32 timer by 1/32 s.
    let mut scene = FineClock::default();
    while scene.reading() < 65_536.0 {
        scene.advance(WALK_SECONDS);
    }
    let start = scene.reading();
    let mut racer = tracker();
    racer.sample_fine_clock(scene);
    racer.sighting(0.0, 9);
    assert!(matches!(
        racer.offence(0.0, Action::Speeding, 0).as_slice(),
        [Event::Start { .. }]
    ));
    let racing_fine = [Event::Fine {
        action: Action::Racing,
        passed: 0,
    }];
    assert_eq!(racer.offence(0.0, Action::Racing, 0), racing_fine);
    for walk in 1..=320 {
        scene.advance(WALK_SECONDS);
        racer.sample_fine_clock(scene);
        let fine = racer.offence(f64::from(walk) / 30.0, Action::Racing, 0);
        if walk < 320 {
            assert!(fine.is_empty(), "update {walk}");
        } else {
            assert_eq!(scene.reading() - start, 10.0);
            assert_eq!(fine, racing_fine);
        }
    }
}

// Executes: PUR-FIN-LIM-003
// Spec: PUR-FIN-LIM-003
#[test]
fn executes_pur_fin_lim_003() {
    crate::feature_steps::example(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/police/fine-limits.feature"
        )),
        "PUR-FIN-LIM-003",
        &[
            "Given a driver receives a racing fine after the world has been running for about eighteen hours",
            "When the driver keeps racing for another ten and a half seconds",
            "Then police have still issued only the first racing fine",
            "When ten seconds have elapsed on the police clock since that fine",
            "Then police can issue the next racing fine",
        ],
        a_long_running_police_clock_spaces_racing_fines,
    );
}

/// The plb's deletion keeps the remembered fines (update 0x144636fa0
/// deletes only the plb); they leave by FineRememberTime alone. A new
/// sighting and a trigger inside the 3 s carry the earlier offence.
// Spec: PUR-TRG-DEC-003
// Spec: PUR-TRG-DEC-008 (partly: the list is read only through the cop the later pursuit names)
// Spec: PUR-TRG-MEM-006
// Spec: PUR-TRG-TRG-006 (partly: asserts the ordered list handed to the new pursuit, not the charging; that nothing stays remembered is not asserted)
#[test]
fn the_plb_deletion_keeps_the_remembered_fines() {
    let mut t = tracker();
    t.sighting(10.0, 9);
    assert_eq!(
        t.offence(10.1, Action::VehicleCollision, 0),
        [Event::SirenBlip(9)]
    );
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
// Spec: PUR-TRG-DEC-004 (partly: the entry removed in the test is a deleted cop's, not a timed-out cop's)
// Spec: PUR-TRG-MEM-004
// Spec: PUR-TRG-MEM-008
// Spec: PUR-TRG-SEE-003 (partly: asserts the order of the list; nothing is asserted about the watching object)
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
// Spec: PUR-TRG-DEC-006
// Spec: PUR-TRG-TRG-003 (partly: the first cop on the list is also the last to report)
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
// Spec: PUR-TRG-MEM-002 (partly: the untouched fine limit is shown for a VehicleCollision, not for the Speeding offence of the scenario)
// Spec: PUR-TRG-SEE-003 (partly: asserts no second watching object; the list is read only after the first cop's removal)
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
    assert_eq!(
        t.offence(10.5, Action::VehicleCollision, 0),
        [Event::SirenBlip(8)]
    );
    assert_eq!(
        t.offence(10.6, Action::Speeding, 0),
        [Event::Start {
            cop: 8,
            reason: Action::Speeding,
            remembered: vec![(Action::VehicleCollision, 0), (Action::Speeding, 0)],
        }]
    );
}

/// Drive the tracker every 100 ms from `from` to `to` with `world(now)`
/// (no sightings; the update keeps the plb while its cop is refreshed by
/// `keep`): every event with its time.
fn drive_span(
    t: &mut Tracker,
    from: f64,
    to: f64,
    keep: Option<u16>,
    world: impl Fn(f64) -> World,
) -> Vec<(f64, Event)> {
    let mut out = Vec::new();
    let mut ms = (from * 1000.0).round() as i64;
    while ms as f64 / 1000.0 <= to + 1e-9 {
        let now = ms as f64 / 1000.0;
        if let Some(cop) = keep {
            out.extend(t.sighting(now, cop).into_iter().map(|e| (now, e)));
        }
        out.extend(t.drive(now, 0.1, &world(now)).into_iter().map(|e| (now, e)));
        out.extend(t.update(now).into_iter().map(|e| (now, e)));
        ms += 100;
    }
    out
}
fn fines(events: &[(f64, Event)], action: Action) -> Vec<f64> {
    events
        .iter()
        .filter(|(_, e)| matches!(e, Event::Fine { action: a, .. } if *a == action))
        .map(|(t, _)| (t * 10.0).round() / 10.0)
        .collect()
}

/// Racing (plb EBX: Or #23 over the two context reporters into CompareBool
/// #6, re-polled by Delay #11 every 0.5 s from OnEnabled): the first Racing
/// comes on the first re-poll, never at the enable (E1026 ep1: plb and mode
/// 175.690, Racing 176.190; mro ep1 536.147 after the plb at 535.647), and
/// it starts the pursuit; while racing the top-ups follow the 10 s FL_Timer
/// on the 0.5 s grid (the tie at exactly 10.0 passes, module docs). Not
/// racing, nothing is polled into an offence.
// Spec: PUR-FIN-LIM-001 (partly: only the Racing row, on a 0.5 s poll grid (fines 10 s apart, times rounded to 0.1 s); the total is not read)
// Spec: PUR-OFF-RACE-001 (partly: the racing state is handed in as a flag; when a racer counts as in a race is not exercised.)
// Spec: PUR-OFF-RACE-002
// Spec: PUR-OFF-RACE-003
// Spec: PUR-OFF-RACE-004 (partly: reads only the Racing fines the 10 s limit time passes (186.2, 196.2); that every poll between raises is not asserted.)
#[test]
fn racing_is_polled_every_half_second_from_the_plb_enable() {
    let racing = |_speed: f32| World {
        racing: true,
        ..World::default()
    };
    let mut t = tracker();
    assert_eq!(t.sighting(175.69, 222), [Event::PlbCreated]);
    // Below the 70 mph override: only Racing can trigger.
    assert!(t.drive(175.69, 0.0, &racing(20.0)).is_empty());
    assert!(t.drive(176.1, 0.41, &racing(20.0)).is_empty());
    assert_eq!(
        t.drive(176.19, 0.09, &racing(20.0)),
        [Event::Start {
            cop: 222,
            reason: Action::Racing,
            remembered: vec![(Action::Racing, 0)],
        }]
    );
    let events = drive_span(&mut t, 176.29, 200.0, Some(222), |_| racing(20.0));
    assert_eq!(fines(&events, Action::Racing), [186.2, 196.2]);
    // Not racing: no Racing at any poll.
    let mut t = tracker();
    t.sighting(10.0, 9);
    let events = drive_span(&mut t, 10.0, 30.0, Some(9), |_| World::on_road(20.0));
    assert!(
        events
            .iter()
            .all(|(_, e)| !matches!(e, Event::Start { .. })),
        "{events:?}"
    );
    // A new plb re-anchors the poll at its own enable.
    let mut t = tracker();
    t.sighting(10.0, 9);
    assert!(t.update(11.05).contains(&Event::PlbDeleted));
    assert_eq!(t.sighting(11.23, 9), [Event::PlbCreated]);
    assert!(t.drive(11.7, 0.1, &racing(20.0)).is_empty());
    assert!(matches!(
        t.drive(11.73, 0.03, &racing(20.0)).as_slice(),
        [Event::Start {
            reason: Action::Racing,
            ..
        }]
    ));
}

/// WrongWayDriving: the road query's WRONG_WAY_BEGIN (75 m against the
/// segment above 20 mph) fires it and starts StopWatch #35, which fires it
/// every 2 s until WRONG_WAY_END; the descriptor's 3 s FL_Timer passes every
/// other tick, so continuous wrong-way driving is fined every 4 s (E1026
/// ep3: 462.092, 466.094 after a re-BEGIN). Off the network the query raises
/// nothing, however fast.
// Spec: PUR-FIN-LIM-001 (partly: only the WrongWayDriving row, raised 2 s after a pass (fines 4 s apart); the total is not read)
// Spec: PUR-OFF-ROAD-003 (partly: the racer has no lane at all (not a lane 10 m away), and only pursuit starts are read.)
// Spec: PUR-OFF-WW-004 (partly: steps of 50 ms with the direction handed in: asserts the first fine after 75 m at 25 m/s, not the 94th update at 24 m/s.)
// Spec: PUR-OFF-WW-009 (partly: reads only the raisings the 3 s limit time passes (4 s apart on steps of 50 ms); the raising on every 61st update is not asserted.)
#[test]
fn wrong_way_driving_follows_the_road_direction_and_its_stopwatch() {
    let wrong = |on: bool| World {
        road: Some(road::Sample {
            speed_limit: 0.0,
            speed_limit_override: None,
            distance_to_segment: 2.0,
            speed_metres_per_second: 25.0,
            wrong_direction: on,
        }),
        speed_mps: 25.0,
        ..World::default()
    };
    let mut t = tracker();
    t.sighting(10.0, 9);
    assert!(matches!(
        t.offence(10.0, Action::CopSmash, 0).as_slice(),
        [Event::Start { .. }]
    ));
    let events = drive_span(&mut t, 10.1, 25.0, Some(9), |now| wrong(now < 20.0));
    // 2.5 m a frame: past 75 m (WRONG_WAY_BEGIN) at 13.1; the watch fires
    // at 15.1 (refused, 2 s), 17.1, 19.1 (refused), 21.1; back on the right
    // side the 30 m end distance passes at 21.2 (WRONG_WAY_END).
    assert_eq!(fines(&events, Action::WrongWayDriving), [13.1, 17.1, 21.1]);
    // 56 mph is below the override: no speeding.
    assert!(fines(&events, Action::Speeding).is_empty());
    // Off the network: nothing at 150 mph.
    let mut t = tracker();
    t.sighting(10.0, 9);
    let off = World {
        speed_mps: 67.0,
        ..World::default()
    };
    let events = drive_span(&mut t, 10.0, 15.0, Some(9), |_| off);
    assert!(
        events
            .iter()
            .all(|(_, e)| !matches!(e, Event::Start { .. })),
        "{events:?}"
    );
}

/// The installed plb chains (content test
/// `installed_plb_hooning_chains_match_the_content_dump`).
pub(crate) fn plb_hooning() -> PlbHooning {
    PlbHooning {
        donut: HoonChain {
            configuration: donut::Configuration {
                min_linear_velocity: 5.0,
                max_linear_velocity: 45.0,
                donut_scale_threshold: 0.5,
                time_in_donut_threshold: 0.0,
                allow_donuts_in_reverse: false,
            },
            threshold: 6.0,
            delay: 2.0,
            impulses: 4,
        },
        burnout: HoonChain {
            configuration: burnout::Configuration {
                max_linear_mph: 20.0,
                max_angular: 1.0,
                min_throttle: 0.7,
                min_time: 0.5,
                min_slip_front: 1.0,
                min_slip_rear: 1.0,
            },
            threshold: 2.5,
            delay: 2.0,
            impulses: 2,
        },
    }
}

/// A car turning in place on full throttle and steering: the donut
/// query's scale grows `1.2 * 1/30` (0.04) a walk up to its ceiling 1.0
/// (`nfs_world::scoring::donut`), so it first exceeds DonutScaleThreshold
/// 0.5 on walk 12 (the 13th), and TimeInDonut counts up from there.
fn donut_turn(on: bool) -> HoonSample {
    HoonSample {
        donut: Some(donut::Sample {
            up: [0.0, 1.0, 0.0],
            forward: [0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            angular_velocity: [0.0, if on { 2.0 } else { 0.0 }, 0.0],
            controls: donut::Controls {
                steering: 1.0,
                throttle: if on { 1.0 } else { 0.0 },
                brake: 0.0,
                handbrake: 0.0,
            },
        }),
        burnout: None,
    }
}
/// A car standing on full throttle with spinning rear wheels.
fn burnout_spin(on: bool) -> HoonSample {
    HoonSample {
        donut: None,
        burnout: Some(BurnoutSample {
            velocity: [0.0; 3],
            angular_velocity: [0.0; 3],
            controls: burnout::Controls {
                throttle: if on { 1.0 } else { 0.0 },
                slip: [0.0, 0.0, 2.0, 2.0],
            },
        }),
    }
}
/// Walks `from..to` (walk k at k/30 s) with `sample(k)`; every event with
/// its walk.
fn hoon_walks(
    t: &mut Tracker,
    walks: std::ops::Range<u64>,
    sample: impl Fn(u64) -> HoonSample,
) -> Vec<(u64, Event)> {
    let mut out = Vec::new();
    for k in walks {
        let at = k as f64 / 30.0;
        out.extend(t.hooning_walk(at, sample(k)).into_iter().map(|e| (k, e)));
    }
    out
}

/// The donut chain (module docs, TRACED compare 0x1437a74e0 and splitter
/// 0x143962090): TimeInDonut adds 1/30 s a walk from walk 12, so it first
/// exceeds CompareFloat #7's B of 6.0 on walk 192 (its 181st f32 addition
/// of 1/30; the 180th is not above 6.0, as the burnout's 75th is not above
/// 2.5 below); that crossing is
/// the only `A>B` while it keeps rising (property-change edge, not one per
/// change) and impulses four splitters: four Hooning, the first of them
/// the trigger (FA_Hooning IsPursuitTrigger, FL_None: no limiter), the
/// other three fines of the new pursuit. Delay #9 (2.0 s, started in the
/// crossing walk) then gives four more every 60 walks; the turn's end
/// (TimeInDonut back to 0, `A<=B`) resets it. Old code: the 50 ms world
/// loop's one fine per crossing and per 2 s (`old-donut.log`).
// Spec: PUR-OFF-HOON-001 (partly: the donut row only.)
// Spec: PUR-OFF-HOON-003
// Spec: PUR-OFF-HOON-004 (partly: the donut row only.)
#[test]
fn a_donut_fines_four_hooning_at_the_crossing_and_every_two_seconds() {
    let mut t = tracker().with_hooning(plb_hooning());
    t.sighting(0.0, 9);
    let events = hoon_walks(&mut t, 0..420, |k| donut_turn(k < 400));
    let walks: Vec<u64> = events.iter().map(|(k, _)| *k).collect();
    assert_eq!(
        walks,
        [
            192, 192, 192, 192, 252, 252, 252, 252, 312, 312, 312, 312, 372, 372, 372, 372
        ],
        "{events:?}"
    );
    assert!(matches!(
        events[0].1,
        Event::Start {
            cop: 9,
            reason: Action::Hooning,
            ..
        }
    ));
    assert!(events[1..].iter().all(|(_, e)| *e
        == Event::Fine {
            action: Action::Hooning,
            passed: 0
        }));
    // A turn shorter than the threshold fines nothing.
    let mut t = tracker().with_hooning(plb_hooning());
    t.sighting(0.0, 9);
    assert!(hoon_walks(&mut t, 0..400, |k| donut_turn(k < 150)).is_empty());
}

/// The burnout chain: the burnout time adds 1/30 s a walk while the query
/// is active (speed under 20 mph, |w| under 1.0, throttle over 0.7, both
/// rear slips over 1.0), first exceeds #8's B of 2.5 on the 76th walk
/// (walk 75), and each `A>B` or Delay #10 Out impulses two splitters; the
/// burnout's end resets the time and the delay. Without the chains
/// (`with_hooning` not called) no query runs.
// Spec: PUR-OFF-HOON-001 (partly: the burnout row only.)
// Spec: PUR-OFF-HOON-004 (partly: the burnout row only.)
// Spec: PUR-OFF-HOON-005 (partly: the burnout row only: asserts no Hooning after the burnout's end, where the next repeat would fall; a new crossing afterwards is not run.)
#[test]
fn a_burnout_fines_two_hooning_at_the_crossing_and_every_two_seconds() {
    let mut t = tracker().with_hooning(plb_hooning());
    t.sighting(0.0, 9);
    let events = hoon_walks(&mut t, 0..300, |k| burnout_spin(k < 200));
    let walks: Vec<u64> = events.iter().map(|(k, _)| *k).collect();
    assert_eq!(walks, [75, 75, 135, 135, 195, 195], "{events:?}");
    let mut t = tracker();
    t.sighting(0.0, 9);
    assert!(hoon_walks(&mut t, 0..300, |k| burnout_spin(k < 200)).is_empty());
}

/// CompareFloat's property-change rule (TRACED 0x1437a74e0): only a
/// changed value is evaluated, and only newly true predicates fire. A
/// value that falls from above B to exactly B fires `A<=B` (reset); a
/// later rise above B is a new `A>B`. An unchanged value (the query holds
/// its output) fires nothing.
// Spec: PUR-OFF-HOON-002 (partly: the time reaches exactly 6.0 s from above (nothing raised), not from below, and the burnout row is not covered.)
// Spec: PUR-OFF-HOON-003 (partly: asserts that another value above the threshold emits no new event; the 59 intervening host updates are not run)
// Spec: PUR-OFF-HOON-005 (partly: the donut row only, at the compare's level: the repeat is cleared when the time falls to 6.0 s and a new crossing raises four again; no host updates are run.)
#[test]
fn the_compare_fires_only_newly_true_predicates_on_a_change() {
    let h = plb_hooning();
    let mut c = Chain::new();
    assert_eq!(c.publish(0.0, &h.donut), 0, "the constructor's value");
    assert_eq!(c.publish(3.0, &h.donut), 0);
    assert_eq!(c.publish(6.5, &h.donut), 4);
    assert_eq!(c.delay, Some(2.0));
    assert_eq!(c.publish(7.0, &h.donut), 0, "still above: no A>B");
    assert_eq!(c.publish(7.0, &h.donut), 0, "no change");
    assert_eq!(c.delay, Some(2.0));
    assert_eq!(c.publish(6.0, &h.donut), 0);
    assert_eq!(c.delay, None, "A<=B at equality resets");
    assert_eq!(c.publish(6.1, &h.donut), 4);
}

/// The drift chain on the update walks (module docs): with IsDrifting true
/// from walk 0, Delay #12's f32 countdown from 2.0 reaches 0 on the 61st
/// walk (walk 60, edge + 2.000 s), then #13 every 60 walks; the query pass
/// runs first, so a drift that ends on the walk its delay comes due fines
/// nothing (official drag ep2 868.441..870.408, 59 walks, no fine; drag
/// ep4 2441.908..2443.941, 61 walks, fined at 2443.997).
// Spec: PUR-OFF-DRIFT-002
// Spec: PUR-OFF-DRIFT-003
// Spec: PUR-OFF-DRIFT-004
// Spec: PUR-OFF-DRIFT-005
// Spec: PUR-OFF-DRIFT-006 (partly: asserts only that an update before the offence logic's creation raises nothing; a drift already under way at the creation is not run.)
#[test]
fn a_drift_fines_on_its_sixty_first_walk_and_every_sixty_after() {
    let walks = |t: &mut Tracker, from: u64, to: u64, on: &dyn Fn(u64) -> bool| {
        let mut out = Vec::new();
        for k in from..to {
            let at = k as f64 / 30.0;
            out.extend(t.drift_walk(at, Some(on(k))).into_iter().map(|e| (k, e)));
        }
        out
    };
    let hooned = |events: &[(u64, Event)]| -> Vec<u64> {
        events
            .iter()
            .filter(|(_, e)| {
                matches!(
                    e,
                    Event::Fine {
                        action: Action::Hooning,
                        ..
                    } | Event::Start {
                        reason: Action::Hooning,
                        ..
                    }
                )
            })
            .map(|(k, _)| *k)
            .collect()
    };
    // No plb: nothing.
    let mut t = tracker();
    assert!(walks(&mut t, 0, 200, &|_| true).is_empty());
    // Exactly 60 walks of drift: the 61st walk's falling edge resets the
    // delay before the delay pass reaches it.
    let mut t = tracker();
    t.sighting(0.0, 9);
    assert!(hooned(&walks(&mut t, 0, 120, &|k| k < 60)).is_empty());
    // 61 walks: Hooning on walk 60, the edge's own walk counting as the
    // first decrement; it starts the pursuit (IsPursuitTrigger).
    let mut t = tracker();
    t.sighting(0.0, 9);
    let events = walks(&mut t, 0, 120, &|k| k < 61);
    assert!(
        matches!(
            events.as_slice(),
            [(
                60,
                Event::Start {
                    reason: Action::Hooning,
                    ..
                }
            )]
        ),
        "{events:?}"
    );
    // In the pursuit: repeats every 60 walks while the drift lasts; a
    // new drift starts a new 61-walk delay.
    let events = walks(&mut t, 120, 600, &|k| (130..400).contains(&k) || k >= 450);
    assert_eq!(hooned(&events), [190, 250, 310, 370, 510, 570]);
    // A walk before the plb's creation belongs to no plb.
    let mut t = tracker();
    t.sighting(5.0, 9);
    assert!(t.drift_walk(4.9, Some(true)).is_empty());
}

/// startPursuit's facing check (`dispatch` S3): with the seeing cop in the
/// refusing set, a trigger passes the limiter (its slot is set: a Racing
/// repeat inside its Timer is refused even once the cop no longer
/// refuses) and starts nothing; CopSmash is exempt (E1026 cop 1115:
/// refused from 436.579 s, the pursuit at 447.294 s).
// Spec: PUR-TRG-REF-002 (partly: the cop's tailing and facing are handed in as a ready-made refusal, not worked out from positions; only the 'no pursuit' rows)
// Spec: PUR-TRG-REF-003 (partly: the cop's tailing and facing are handed in as a ready-made refusal, not worked out from positions)
// Spec: PUR-TRG-REF-005 (partly: the cop's tailing and facing are handed in as a ready-made refusal, not worked out from positions; asserts a Racing 0.1 s after the refused one is refused, not the start once the 10.0 s have passed)
#[test]
fn a_refusing_cop_starts_no_pursuit_but_cop_smash() {
    let mut t = tracker();
    t.sighting(11.0, 9);
    t.set_refusing(BTreeSet::from([9]));
    assert_eq!(t.offence(11.1, Action::Speeding, 0), [Event::SirenBlip(9)]);
    assert!(!t.in_pursuit());
    assert!(matches!(
        t.offence(11.2, Action::CopSmash, 0).as_slice(),
        [Event::Start {
            reason: Action::CopSmash,
            ..
        }]
    ));
    let mut t = tracker();
    t.sighting(11.0, 9);
    t.set_refusing(BTreeSet::from([9]));
    assert_eq!(t.offence(11.1, Action::Racing, 0), [Event::SirenBlip(9)]);
    t.set_refusing(BTreeSet::new());
    // Racing's 10 s Timer slot was set by the refused trigger.
    assert!(t.offence(11.2, Action::Racing, 0).is_empty());
    assert!(matches!(
        t.offence(11.3, Action::Speeding, 0).as_slice(),
        [Event::Start { .. }]
    ));
}

/// The facing check stands before startPursuit's join branch too
/// (0x1446358c1-0x1446359c3 before 0x144635dcd; a sighting enters with
/// action 20): a refusing cop's sighting of a racer in a pursuit joins
/// nothing and leaves the seen list alone, and the same cop joins once it
/// no longer refuses.
// Spec: PUR-TRG-REF-002 (partly: the same facing check on the join branch, which no scenario states yet, proposal `tailing-cop-join.md`; the refusal is handed in ready-made)
#[test]
fn a_refusing_cop_does_not_join_the_pursuit() {
    let mut t = tracker();
    t.sighting(11.0, 9);
    assert!(matches!(
        t.offence(11.2, Action::Speeding, 0).as_slice(),
        [Event::Start { .. }]
    ));
    t.set_refusing(BTreeSet::from([11]));
    assert!(t.sighting(11.5, 11).is_empty());
    assert_eq!(t.seen().collect::<Vec<_>>(), [Some(9)]);
    // Another cop is not held back by it.
    assert_eq!(t.sighting(11.6, 12), [Event::Join(12)]);
    t.set_refusing(BTreeSet::new());
    assert_eq!(t.sighting(12.4, 11), [Event::Join(11)]);
}

/// Drag ep4 (mode 6328, racer 401), the three cops that reported the racer
/// after a soft-chase request for a roaming rival's car: each row is the
/// report's time from the creation, the cop, and the racer's position, the
/// cop's position and the cop's forward axis at the report (the newest
/// pose rows of `poses-r14f1/drag-ep4.tsv` at or before it; lane-cast
/// `facing.py`). The official host joined 1947 at +678.799 and 2859 at
/// +1241.610 and never joined 5147: the facing check gives exactly that.
// Spec: PUR-TRG-REF-002 (partly: the same facing check on the join branch, proposal `tailing-cop-join.md`; the facing is worked out from the recorded poses, the cop's tailing is given)
#[test]
fn drag_ep4_tailing_cops_join_only_when_they_face_the_racer() {
    type Row = (f64, u16, [f32; 3], [f32; 3], [f32; 3]);
    const ROWS: [Row; 13] = [
        (
            678.64,
            1947,
            [-85.10156, 94.65625, -158.85156],
            [-113.5625, 93.82031, -214.11719],
            [-0.07182747, 0.01544818, 0.9972974],
        ),
        (
            1241.507,
            2859,
            [-2292.1016, 165.61719, 2717.961],
            [-2360.0234, 165.60156, 2745.9062],
            [0.52088227, -0.02429538, 0.8532827],
        ),
        (
            1298.002,
            5147,
            [-2037.8516, 133.13281, 3192.664],
            [-1973.9062, 132.92969, 3156.5469],
            [0.6716768, -0.013085989, 0.7407287],
        ),
        (
            1298.803,
            5147,
            [-2010.5859, 132.51562, 3175.125],
            [-1955.6328, 132.84375, 3170.1953],
            [0.89634605, -3.7712108e-05, 0.4433551],
        ),
        (
            1299.603,
            5147,
            [-1977.9609, 132.875, 3172.7422],
            [-1932.1953, 132.96875, 3178.8281],
            [0.9827599, 0.00832021, 0.18469905],
        ),
        (
            1300.403,
            5147,
            [-1943.3516, 132.9375, 3177.0703],
            [-1906.2344, 133.25, 3178.8672],
            [0.97634816, 0.026907067, -0.21452353],
        ),
        (
            1301.203,
            5147,
            [-1905.8516, 133.3125, 3179.8203],
            [-1878.8281, 133.99219, 3170.5156],
            [0.922989, 0.023561567, -0.38410437],
        ),
        (
            1302.003,
            5147,
            [-1872.3359, 134.21094, 3168.5625],
            [-1852.7422, 134.52344, 3157.25],
            [0.84304389, 0.0066683027, -0.5378035],
        ),
        (
            1302.803,
            5147,
            [-1845.875, 134.75, 3143.7266],
            [-1828.6328, 134.82812, 3139.9062],
            [0.77173643, 0.008747583, -0.6358823],
        ),
        (
            1303.61,
            5147,
            [-1816.125, 135.07031, 3118.6094],
            [-1803.5781, 135.0, 3118.586],
            [0.7541048, 0.0037748844, -0.6567433],
        ),
        (
            1304.402,
            5147,
            [-1779.2109, 134.97656, 3096.836],
            [-1777.2266, 134.88281, 3095.8047],
            [0.7721139, -0.004213224, -0.63547013],
        ),
        (
            1305.208,
            5147,
            [-1762.4141, 136.35938, 3084.914],
            [-1747.1719, 135.16406, 3072.7812],
            [0.8301694, 0.0108000514, -0.55740666],
        ),
        (
            1306.006,
            5147,
            [-1759.8203, 135.89844, 3079.125],
            [-1708.7734, 135.71875, 3050.7188],
            [0.93361322, 0.023042003, -0.35754082],
        ),
    ];
    let mut t = tracker();
    t.sighting(11.0, 9);
    assert!(matches!(
        t.offence(11.2, Action::Speeding, 0).as_slice(),
        [Event::Start { .. }]
    ));
    let mut joined = Vec::new();
    for (at, cop, racer, cop_at, forward) in ROWS {
        // Each of the three is soft-chasing its rival at its reports.
        let refusing = !crate::pursuit::dispatch::facing(racer, cop_at, forward);
        t.set_refusing(if refusing {
            BTreeSet::from([cop])
        } else {
            BTreeSet::new()
        });
        for event in t.sighting(at, cop) {
            assert_eq!(event, Event::Join(cop), "{at}");
            joined.push((at, cop));
        }
    }
    assert_eq!(joined, [(678.64, 1947), (1241.507, 2859)]);
}

/// E1026 ep3 (mode 2386 created at 447.294 with the Racing snapshot
/// `(16, 1, 500)`), from its official inputs (police-r6 trace
/// `racing-hooning/out`: `reports-e1026.txt`, `facing-e1026.txt`,
/// `fines-ref-e1026.txt`). Race 2115 runs, so Racing is polled; cop 1115
/// has soft-chased since 432.579 (dispatch S2) and faces away from racer
/// 362 at every poll of plb 2314 until 440.193 (S3: refusing). Plb 2314
/// (first report 436.579) polls Racing at its first re-poll: the limiter
/// passes it, the refusal starts nothing, and the 10 s slot is set. 1115's
/// reports stop at 440.910, the plb goes, and plb 2352 (1214's report at
/// 442.170) polls every 0.5 s with every cop facing while the limiter
/// refuses Racing: the tenth poll, 5.0 s after the enable, starts the
/// pursuit, naming 1115 (official: plb row 442.294, mode row 447.294, 5.000
/// s apart). A Racing at the enable's own evaluation (the plain reading of
/// the plb graph) would start it at the ninth poll, 0.5 s early, so this is
/// a second fit for the INFERRED first-poll rule (module docs), independent
/// of the six plb-to-first-Racing gaps. The racer stays below the 70 mph
/// override here, as the official racer's host-frame speed until after the
/// creation (official Speeding fine at +0.201).
// Spec: PUR-OFF-RACE-003 (partly: pins the rule only through the tenth poll of a second offence logic (a Racing at the creation would start the pursuit 0.5 s earlier), on steps of 50 ms.)
// Spec: PUR-TRG-DEC-003
// Spec: PUR-TRG-DEC-008 (partly: the seen list is not read)
// Spec: PUR-TRG-REF-005 (partly: the cop's facing is handed in as a refusal until 440.193 s; on a 50 ms grid the start is asserted at 447.2 s)
// Spec: PUR-TRG-TRG-001 (partly: only the Racing row)
// Spec: PUR-TRG-TRG-003
#[test]
fn e1026_ep3_starts_on_racing_once_the_refused_first_plbs_limiter_slot_runs_out() {
    let reports: [(f64, u16); 19] = [
        (436.579, 1115),
        (437.446, 1115),
        (438.319, 1115),
        (439.186, 1115),
        (440.043, 1115),
        (440.910, 1115),
        (442.170, 1214),
        (442.514, 1115),
        (443.388, 1115),
        (443.515, 1214),
        (444.248, 1115),
        (444.389, 1214),
        (445.119, 1115),
        (445.255, 1214),
        (445.979, 1115),
        (446.187, 1214),
        (446.851, 1115),
        (447.052, 1214),
        (447.918, 1214),
    ];
    let world = World {
        racing: true,
        ..World::on_road(20.0)
    };
    let mut t = tracker();
    let mut events = Vec::new();
    let mut next = 0;
    let mut ms = 436_550_i64;
    while ms <= 447_400 {
        let now = ms as f64 / 1000.0;
        while next < reports.len() && reports[next].0 <= now + 1e-9 {
            let (at, cop) = reports[next];
            events.extend(t.sighting(at, cop).into_iter().map(|e| (now, e)));
            next += 1;
        }
        // 1115 faces the racer from plb 2314's poll at 440.193 on.
        t.set_refusing(if now < 440.193 {
            BTreeSet::from([1115])
        } else {
            BTreeSet::new()
        });
        events.extend(t.drive(now, 0.05, &world).into_iter().map(|e| (now, e)));
        events.extend(t.update(now).into_iter().map(|e| (now, e)));
        ms += 50;
    }
    let at = |wanted: fn(&Event) -> bool| -> Vec<f64> {
        events
            .iter()
            .filter(|(_, e)| wanted(e))
            .map(|(t, _)| (t * 1000.0).round() / 1000.0)
            .collect()
    };
    assert_eq!(at(|e| *e == Event::PlbCreated), [436.6, 442.2]);
    assert_eq!(at(|e| *e == Event::PlbDeleted), [441.95]);
    let starts: Vec<_> = events
        .iter()
        .filter_map(|(now, e)| match e {
            Event::Start { cop, reason, .. } => Some(((now * 1000.0).round(), *cop, *reason)),
            _ => None,
        })
        .collect();
    // The tenth poll of plb 2352 (442.170 + 5.0) falls in the 447.2 tick.
    assert_eq!(starts, [(447_200.0, 1115, Action::Racing)]);
}

/// StopWatch #35 counts the update walks' f32 deltas, not the clock
/// (lane-frame §11.48: the stopwatch manager adds each update's delta in
/// f32, `stopwatch::Manager::advance`, and triggers past 2.0, strict; its
/// Start takes effect at the next update). Sixty f32(1/30) deltas sum to
/// no more than 2.0 in f32, so the repeat fires on the 61st walk after the
/// begin (2.033 s), and the 3 s FL_Timer passes every other one (122
/// walks). A clock-based repeat on the walks' own times (k/30 s) fired
/// after 60.
// Spec: PUR-OFF-WW-009 (partly: reads only the fines the 3 s limit time passes (every 122 updates); the raising on the 61st update between them is not asserted, only the sum of 61 deltas.)
#[test]
fn the_wrong_way_stopwatch_counts_the_walks_deltas() {
    let period = (1..200)
        .find(|&n| (0..n).fold(0.0_f32, |a, _| a + WALK_SECONDS) > 2.0)
        .unwrap();
    assert_eq!(period, 61);
    let wrong = World {
        road: Some(road::Sample {
            speed_limit: 0.0,
            speed_limit_override: None,
            distance_to_segment: 2.0,
            speed_metres_per_second: 25.0,
            wrong_direction: true,
        }),
        speed_mps: 25.0,
        ..World::default()
    };
    let mut t = tracker();
    t.sighting(10.0, 9);
    assert!(matches!(
        t.offence(10.0, Action::CopSmash, 0).as_slice(),
        [Event::Start { .. }]
    ));
    let mut walks = Vec::new();
    let mut passes = Vec::new();
    for k in 301..900_i64 {
        let now = k as f64 / 30.0;
        t.sighting(now, 9);
        t.drive_in_passes(now, WALK_SECONDS, &wrong, |pass, e| {
            if matches!(
                e,
                Event::Fine {
                    action: Action::WrongWayDriving,
                    ..
                }
            ) {
                walks.push(k);
                passes.push(pass);
            }
        });
        t.update(now);
    }
    assert_eq!(passes[0], UpdatePass::PostSim);
    assert!(passes[1..].iter().all(|pass| *pass == UpdatePass::PreSim));
    let begin = walks[0];
    assert_eq!(
        walks,
        [begin, begin + 122, begin + 244, begin + 366, begin + 488]
    );
}

/// The Outlaw 02 speed-limit fine (MRO ep3): the official third
/// ObeyingSpeedLimit after the Speeding of +211.8 is 50 at +242.500, this
/// server's is 55 at +242.600. With the clock readings supplied (the 300th
/// update of each pause reading a hair past 10.0 s, FITTED: no capture
/// holds the host's clock readings; the official rows need it for at least
/// one of the first two pauses, see
/// `the_speeding_pause_is_read_from_the_clock_of_each_update`) the third
/// fine falls three walks earlier, on walk 444012 with the Speeding on
/// walk 443091 (INFERRED: the official Speeding is in the host row
/// stamped 443093, rows are three walks apart, and 443091 is the walk this
/// server raises it on in the replay); the official fine is in the host
/// row stamped 444014 (RECORDED). The uplift on that walk, from RECORDED
/// poses (capture `manu, robyn, outlaw Easy career races.ahcap`, pose
/// table `mro-ep3.tsv`): the host row stamped 444011 relays racer revision
/// 443984, cop 1106 revision 443984 and cop 1476 revision 443983; the row
/// stamped 444014 relays racer 443986, cop 1106 443986 and cop 1476
/// 443987; the client sent cop 1476 revision 443985 in between. Cop 1106
/// is the nearest (20 m) and is dropped; cop 1476 is 33.7 m and 31.5 m
/// away on the samples before revision 443987, beyond FarCopRadius 30 m
/// (50), and 29.4 m on revision 443987 (55). Which walk the host first
/// read revision 443987 on is INFERRED (after the row stamped 444011, by
/// the row stamped 444014; samples two walks apart): on walk 444012 it
/// held an earlier one, on this server's walk 444015 it holds 443987.
// Spec: PUR-OFF-SPD-006 (partly: the 308th update on exact updates; the 307th is on handed-in clock readings, which no scenario describes)
// Spec: PUR-OFF-SPD-008 (partly: three ObeyingSpeedLimit fines 308 updates apart on exact updates; the fine's amount is charged by the pursuit on handed-in cop distances)
#[test]
fn mro_ep3_third_obeying_speed_limit_is_50_on_the_walk_late_clock_readings_give() {
    use crate::pursuit::{Activation, HeatRange, Output, Pursuit};
    let at = |mph: f32| World::on_road(mph / road::METRES_PER_SECOND_TO_MPH);
    // The walks, counted from the Speeding, of the three ObeyingSpeedLimit
    // fines after it; `late[i]`: the 300th update of pause `i` reads its
    // clock a hair late. The walks start where 300 walks on the `n / 30`
    // grid are exactly 10.0 s in doubles at every pause of the three runs
    // below, as the replay's readings were (it raised this fine 924 walks
    // after the Speeding); where the grid's rounding puts them a hair past
    // 10.0 s a pause already ends on its 300th update.
    for start in [3_013_u32, 3_320, 3_321, 3_627, 3_629] {
        assert_eq!(
            f64::from(start + 300) / 30.0 - f64::from(start) / 30.0,
            10.0
        );
    }
    let fines = |late: [bool; 3]| {
        let mut t = tracker();
        let mut walk = 3_006_u32;
        t.sighting(f64::from(walk) / 30.0, 9);
        let speeding = loop {
            let events = t.drive(f64::from(walk) / 30.0, WALK_SECONDS, &at(80.0));
            if matches!(
                events.as_slice(),
                [Event::Start {
                    reason: Action::Speeding,
                    ..
                }]
            ) {
                break walk;
            }
            assert!(events.is_empty(), "{events:?}");
            walk += 1;
        };
        let mut offence = speeding;
        let mut out = Vec::new();
        while out.len() < 3 {
            walk += 1;
            let lateness = if late[out.len()] && walk - offence == 300 {
                1e-6
            } else {
                0.0
            };
            let events = t.drive(f64::from(walk) / 30.0 + lateness, WALK_SECONDS, &at(56.0));
            if let [Event::Fine { action, .. }] = events.as_slice() {
                assert_eq!(*action, Action::ObeyingSpeedLimit);
                out.push(walk - speeding);
                offence = walk;
            } else {
                assert!(events.is_empty(), "{events:?}");
            }
        }
        out
    };
    // In the official numbering, the Speeding on walk 443091.
    let official = |after: &[u32]| after.iter().map(|n| 443_091 + n).collect::<Vec<_>>();
    assert_eq!(official(&fines([false; 3])), [443_399, 443_707, 444_015]);
    assert_eq!(official(&fines([true; 3])), [443_398, 443_705, 444_012]);
    // The official second fine is in the row stamped 443705 (walks 443703
    // to 443705): exact readings (443707) do not fit it, late ones do.
    assert_eq!(
        official(&fines([true, true, false])),
        [443_398, 443_705, 444_013]
    );

    // Metres as recorded (multiples of 1/128), exact in doubles.
    type Pose = [f64; 3];
    let metres = |a: Pose, b: Pose| {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt() as f32
    };
    // Host row stamped 444011 (+242.401).
    let racer_443984: Pose = [61.351_562_5, 102.179_687_5, -814.851_562_5];
    let cop_1106_443984: Pose = [43.687_5, 102.132_812_5, -805.367_187_5];
    let cop_1476_443983: Pose = [94.937_5, 102.085_937_5, -811.835_937_5];
    // The client's sample between the two rows (+242.353).
    let cop_1476_443985: Pose = [92.75, 102.085_937_5, -811.960_937_5];
    // Host row stamped 444014 (+242.500).
    let racer_443986: Pose = [61.359_375, 102.203_125, -815.125];
    let cop_1106_443986: Pose = [43.484_375, 102.140_625, -805.218_75];
    let cop_1476_443987: Pose = [90.656_25, 102.085_937_5, -812.125];

    let fine = |cops: &[f32]| {
        let (mut p, _) = Pursuit::create(
            rules(),
            0.0,
            HeatRange::new(0, 4).unwrap(),
            &[(Action::Speeding, 0)],
            None,
        )
        .unwrap();
        p.activate(1.0, Activation::IgnoredSurrender).unwrap();
        p.set_cop_distances(cops);
        p.fine(2.0, Action::ObeyingSpeedLimit, 0)
            .unwrap()
            .into_iter()
            .find_map(|o| match o {
                Output::Fine {
                    action: Action::ObeyingSpeedLimit,
                    amount,
                } => Some(amount),
                _ => None,
            })
            .unwrap()
    };
    // What the host held on the official walk (444012 or 444013): a cop
    // 1476 sample before revision 443987, with either racer sample.
    for racer in [racer_443984, racer_443986] {
        for (cop_1476, about) in [(cop_1476_443983, 33.7_f32), (cop_1476_443985, 31.5)] {
            let near = metres(racer, cop_1106_443984);
            let far = metres(racer, cop_1476);
            assert!(near < far && (19.5..21.0).contains(&near), "{near}");
            assert!((far - about).abs() < 0.2 && far > 30.0, "{far}");
            assert_eq!(fine(&[near, far]), 50);
        }
    }
    // What the row stamped 444014 relays, and this server's walk 444015
    // measures: cop 1476 inside 30 m.
    let near = metres(racer_443986, cop_1106_443986);
    let far = metres(racer_443986, cop_1476_443987);
    assert!(near < far && (29.0..30.0).contains(&far), "{near} {far}");
    assert_eq!(fine(&[near, far]), 55);
}

/// A cop another racer's pursuit holds is not joined to this racer's
/// (TRACED: startPursuit 0x1446357d0 looks up the mode holding the racer
/// at 0x144635a1a and the mode holding the cop at 0x144635b9c and, with
/// both present, returns at 0x144635bb2-0x144635bb5 before the join branch
/// 0x144635dcd; OBSERVED drag ep4: racer 108's pursuit holds officer 7564
/// from row 117306 to row 118735 and the report `[7564, 401]` of row
/// 117445 adds nothing to racer 401's pursuit). The seen list is left
/// alone, another cop still joins, and the same cop joins once the other
/// pursuit no longer holds it. The held set is a replay's RECORDED INPUT
/// (`pursuit::others`); without it the set is empty.
// No approved or draft scenario yet: proposal `specs/proposals/other-racers-pursuits.md`, scenario PUR-COP-JOIN-OTH-001.
#[test]
fn a_cop_another_racers_pursuit_holds_does_not_join() {
    let mut t = tracker();
    t.sighting(11.0, 9);
    assert!(matches!(
        t.offence(11.2, Action::Speeding, 0).as_slice(),
        [Event::Start { .. }]
    ));
    t.set_held_elsewhere(BTreeSet::from([7564]));
    assert!(t.sighting(11.5, 7564).is_empty());
    assert_eq!(t.seen().collect::<Vec<_>>(), [Some(9)]);
    assert_eq!(t.sighting(11.6, 12), [Event::Join(12)]);
    t.set_held_elsewhere(BTreeSet::new());
    assert_eq!(t.sighting(12.4, 7564), [Event::Join(7564)]);
}
