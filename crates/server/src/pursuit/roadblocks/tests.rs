// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_content::pursuit::roadblocks::{District, HEATS, Settings};

mod ai_vehicles;
mod mro_ep3;
mod own_deploy_vehicles;
mod own_deploys;
mod recorded_decisions;
mod routes;
mod shared_draws;
mod standing;

const STATIC: [f32; HEATS] = [0., 0., 0., 0., 0., 0.2, 0.4, 0.6, 0.8, 1., 1.];
const SMASHABLE: [f32; HEATS] = [0., 0., 0., 0., 0.4, 0.5, 0.6, 0.8, 1., 1., 1.];
const SPIKESTRIP: [f32; HEATS] = [0., 0., 0., 0., 0., 0., 0., 0.3, 0.6, 1., 1.];
const STAGGERED: [f32; HEATS] = [0., 0., 0., 0., 0., 0., 0., 0., 0.9, 1., 1.];
const SUPER_STATIC: [f32; HEATS] = [0., 0., 0., 0., 0., 0., 0., 0., 1., 1., 1.];

/// The installed manager's settings (copsinstanceprefab #4).
fn settings() -> Settings {
    Settings {
        update_period: 5.,
        min_distance: 100.,
        max_distance: 600.,
        despawn_timeout: 15.,
        probability: [SMASHABLE, STATIC, SUPER_STATIC, STAGGERED, SPIKESTRIP],
    }
}

fn block(serializer: usize, kind: Kind, centre: [f32; 3], forward: [f32; 3]) -> Roadblock {
    Roadblock {
        serializer,
        kind,
        use_facing: false,
        centre,
        forward,
        radius_squared: 100.,
    }
}

fn content(roadblocks: Vec<Roadblock>) -> Arc<Roadblocks> {
    Arc::new(Roadblocks {
        settings: settings(),
        districts: vec![District {
            name: "D1_Cops".into(),
            scene: 1,
            roadblocks,
        }],
    })
}

fn racer(id: u16, position: [f32; 3], forward: [f32; 3]) -> Racer {
    Racer {
        id,
        position,
        forward,
    }
}

const AHEAD: [f32; 3] = [0., 0., 1.];
const FEATURE: &str =
    include_str!("../../../../../specs/police/roadblock-pursuit-lifecycle.feature");

fn fines(events: &[Event], action: Action) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, Event::Fine { action: a, .. } if *a == action))
        .count()
}
fn states(events: &[Event]) -> Vec<(usize, u32)> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::State {
                serializer, state, ..
            } => Some((*serializer, *state)),
            Event::Fine { .. } => None,
        })
        .collect()
}

/// The generator is the minimal standard `s * 630360016 mod (2^31 - 1)`
/// (24112 * 26143), its draw the state's top 24 bits plus one over 2^24.
// Spec: PUR-RBL-ROLL-003 (partly: asserts the step and the draw formula from the code's own SEED constant; the seed's value 0x759dc150, the three draw values and that the manager starts from it are not asserted.)
#[test]
fn the_generator_is_the_traced_lehmer_step_and_draw() {
    const M: u64 = 0x7fff_ffff;
    for seed in [SEED, 1, 0x7fff_fffe, 0x4000_0000, 0x0001_0000] {
        let mut r = Random::seeded(seed);
        let mut s = u64::from(seed);
        for _ in 0..20_000 {
            s = s * 630_360_016 % M;
            let u = r.draw();
            assert_eq!(u64::from(r.state()), s, "seed {seed:#x}");
            assert_eq!(u, ((((s as u32) | 0x80) >> 7) + 1) as f32 / 16_777_216.);
            assert!(u > 0. && u <= 1.);
        }
    }
    assert_eq!(Random::seeded(0).state(), 1);
    assert_eq!(Random::seeded(0x8000_0005).state(), 5);
    assert_eq!(Random::default().state(), SEED);
}

/// The smash test crosses the plane either way within the radius; a
/// segment on one side, along the plane or outside the radius does not.
// Spec: PUR-RBL-SMASH-002 (partly: asserts the crossing test both ways; that the offence is put to the limiter is not asserted.)
// Spec: PUR-RBL-SMASH-003 (partly: asserts the crossing test is false 11 m from the centre of a 10 m reach; the manager's frame (no offence) is not run.)
// Spec: PUR-RBL-SMASH-004 (partly: asserts the crossing test is false for a path on one side and along the line; the manager's frame (no offence) is not run.)
#[test]
fn a_crossing_is_a_side_change_within_the_radius() {
    let rb = block(1, Kind::Smashable, [0., 0., 0.], AHEAD);
    assert!(crosses(&rb, [0., 0., 1.], [0., 0., -1.]));
    assert!(crosses(&rb, [3., 0., -1.], [3., 0., 1.]));
    assert!(!crosses(&rb, [11., 0., 1.], [11., 0., -1.]));
    assert!(!crosses(&rb, [0., 0., 2.], [0., 0., 1.]));
    assert!(!crosses(&rb, [0., 0., 0.], [1., 0., 0.]));
    // The meeting point, not the end: a long diagonal crossing at x = 5.
    assert!(crosses(&rb, [-45., 0., 5.], [55., 0., -5.]));
}

/// The deploy check: facing (when used), MaxDistanceToPlayer and the cone
/// `cosf(4.18879)` (-0.5, the racer heading within 120 degrees of the
/// roadblock).
// Spec: PUR-RBL-DEP-001 (partly: asserts the check function at 600 m (passes) and 601 m (fails); that a scan rolls or does not roll is not asserted, and the 300 m row is only implied.)
// Spec: PUR-RBL-DEP-002 (partly: asserts the cone's cosine (-0.5) and the check function at 0, 90 and 180 degrees; 119 and 121 degrees and the scan's roll are not asserted.)
// Spec: PUR-RBL-DEP-003 (partly: asserts the check function refuses a racer behind a facing roadblock; the scan's roll is not asserted.)
// Spec: PUR-RBL-DEP-004 (partly: asserts the check function passes a racer in front of a facing roadblock; the scan's roll is not asserted.)
// Spec: PUR-RBL-DEP-005 (partly: asserts the check function passes from behind when the facing test is not used; the scan's roll is not asserted.)
#[test]
fn a_roadblock_deploys_ahead_within_max_distance() {
    assert!((cosf(f32::from_bits(CONE_ANGLE)) + 0.5).abs() < 1e-5);
    let mut rb = block(1, Kind::Static, [0., 0., 100.], AHEAD);
    rb.use_facing = true;
    // Behind its forward: refused when facing is used.
    assert!(!deployable(&rb, &racer(1, [0.; 3], AHEAD), 600.));
    rb.use_facing = false;
    assert!(deployable(&rb, &racer(1, [0.; 3], AHEAD), 600.));
    rb.use_facing = true;
    let front = [0., 0., 200.];
    assert!(deployable(&rb, &racer(1, front, [0., 0., -1.]), 600.));
    assert!(deployable(&rb, &racer(1, front, [1., 0., 0.]), 600.));
    assert!(!deployable(&rb, &racer(1, front, AHEAD), 600.));
    assert!(!deployable(
        &rb,
        &racer(1, [0., 0., 701.], [0., 0., -1.]),
        600.
    ));
    assert!(deployable(
        &rb,
        &racer(1, [0., 0., 700.], [0., 0., -1.]),
        600.
    ));
}

/// `1 - (1 - p)^0.1` for Smashable, Static and Spikestrip, `p` for the
/// others.
// Spec: PUR-RBL-ROLL-001 (partly: asserts five values (Smashable 0.4, Static 0.0, Spikestrip 1.0, SuperStatic 0.9, Staggered 0.9) of the chance function; the rows Smashable 0.5 and 1.0, Static 0.2, Spikestrip 0.3 and SuperStatic 1.0 are not asserted.)
#[test]
fn the_roll_probability_follows_the_kind() {
    let smash = deploy_probability(Kind::Smashable, 0.4);
    assert!(
        (smash - (1. - 0.6f64.powf(0.1)) as f32).abs() < 1e-6,
        "{smash}"
    );
    assert_eq!(deploy_probability(Kind::Static, 0.), 0.);
    assert_eq!(deploy_probability(Kind::Spikestrip, 1.), 1.);
    assert_eq!(deploy_probability(Kind::SuperStatic, 0.9), 0.9);
    assert_eq!(deploy_probability(Kind::Staggered, 0.9), 0.9);
}

/// Frames every 0.25 s from `from` while `step` gives the racer's pose.
fn run(
    manager: &mut Manager,
    times: impl Iterator<Item = f64>,
    mut pose: impl FnMut(f64) -> Vec<Racer>,
    mut roll: impl FnMut(&Candidate) -> bool,
) -> Vec<(f64, Event)> {
    let mut out = Vec::new();
    for t in times {
        let players = pose(t);
        for e in manager.frame_with(t, &players, |_, c| roll(c)) {
            out.push((t, e));
        }
    }
    out
}
fn quarters(from: f64, to: f64) -> impl Iterator<Item = f64> {
    (0..)
        .map(move |n| from + f64::from(n) * 0.25)
        .take_while(move |&t| t <= to)
}

/// A scan runs every `UpdatePeriod * 0.1` s of frame time; an entry with a
/// player within MinDistanceToPlayer is not offered; each candidate carries
/// the probability of its kind at the record's heat.
// Spec: PUR-RBL-ROLL-001 (partly: asserts only that a Smashable at heat index 4 is offered at the chance of an installed 0.4.)
// Spec: PUR-RBL-SCAN-001
// Spec: PUR-RBL-SCAN-003 (partly: the near player is the pursued racer itself at 99 m; another player and the 101.0 m row are not asserted.)
// Spec: PUR-RBL-SCAN-005
#[test]
fn the_scan_runs_every_half_second_and_skips_near_players() {
    let mut m = Manager::new(content(vec![block(
        7,
        Kind::Smashable,
        [0., 0., 300.],
        AHEAD,
    )]));
    m.record(1, 4, [0.; 3]);
    let mut seen = Vec::new();
    run(
        &mut m,
        quarters(0., 2.),
        |_| vec![racer(1, [0.; 3], AHEAD)],
        |c| {
            seen.push((c.now, c.serializer, c.heat, c.p));
            false
        },
    );
    let p = deploy_probability(Kind::Smashable, 0.4);
    assert_eq!(seen, [0.5, 1., 1.5, 2.].map(|t| (t, 7, 4, p)).to_vec());
    // Within 100 m: no candidate.
    let mut m = Manager::new(content(vec![block(
        7,
        Kind::Smashable,
        [0., 0., 99.],
        AHEAD,
    )]));
    m.record(1, 4, [0.; 3]);
    let events = run(
        &mut m,
        quarters(0., 2.),
        |_| vec![racer(1, [0.; 3], AHEAD)],
        |_| panic!("offered"),
    );
    assert!(events.is_empty());
}

/// The traced roll: no deploy where the heat's probability is zero, a
/// deploy at the first scan where it is one.
// Spec: PUR-RBL-DPL-001 (partly: asserts the manager's state-2 event at the first scan; the call to the clients is not asserted here.)
// Spec: PUR-RBL-FINE-001 (partly: asserts one RoadblockDeploy event from the manager; the fine limiter, the amount and the record's count are not asserted here.)
// Spec: PUR-RBL-ROLL-002
#[test]
fn the_traced_roll_reads_the_heat_index() {
    let rb = block(7, Kind::Smashable, [0., 0., 300.], AHEAD);
    let players = [racer(1, [0.; 3], AHEAD)];
    let mut cold = Manager::new(content(vec![rb.clone()]));
    cold.record(1, 3, [0.; 3]);
    for t in quarters(0., 60.) {
        assert!(cold.frame(t, &players).is_empty());
    }
    let mut hot = Manager::new(content(vec![rb]));
    hot.record(1, 10, [0.; 3]);
    let mut events = Vec::new();
    for t in quarters(0., 0.5) {
        events.extend(hot.frame(t, &players));
    }
    assert_eq!(states(&events), [(7, DEPLOYED)]);
    assert_eq!(fines(&events, Action::RoadblockDeploy), 1);
}

/// The first successful roll ends the record loop for the entry; a failed
/// roll goes on to the next record.
// Spec: PUR-RBL-ROLL-006 (partly: counts the rolls (one); that the roadblock is deployed is not asserted.)
// Spec: PUR-RBL-ROLL-007 (partly: asserts two calls to a substitute roll; it does not identify the second record or consume the real generator)
#[test]
fn the_first_successful_roll_ends_the_record_loop() {
    let players = || vec![racer(1, [0.; 3], AHEAD), racer(2, [5., 0., 0.], AHEAD)];
    for (result, rolls) in [(true, 1), (false, 2)] {
        let mut m = Manager::new(content(vec![block(
            7,
            Kind::Smashable,
            [0., 0., 300.],
            AHEAD,
        )]));
        m.record(1, 4, [0.; 3]);
        m.record(2, 4, [5., 0., 0.]);
        let mut n = 0;
        run(
            &mut m,
            quarters(0., 0.5),
            |_| players(),
            |_| {
                n += 1;
                result
            },
        );
        assert_eq!(n, rolls);
    }
}

#[test]
fn cooldown_skips_the_racers_roll_and_leaves_other_racers_eligible() {
    let mut m = Manager::new(content(vec![block(
        7,
        Kind::Smashable,
        [0., 0., 300.],
        AHEAD,
    )]));
    let players = [racer(1, [0.; 3], AHEAD), racer(2, [0.; 3], AHEAD)];
    m.record(1, 4, players[0].position);
    m.cooldown(1);
    m.frame(0., &players);
    let seed = m.random.state();
    assert!(m.frame(0.5, &players).is_empty());
    assert_eq!(
        m.random.state(),
        seed,
        "cooldown must leave the next draw available"
    );

    m.record(2, 4, players[1].position);
    let events = m.frame_with(1., &players, |_, c| {
        assert_eq!(c.racer, 2);
        true
    });
    assert_eq!(states(&events), [(7, DEPLOYED)]);
    assert_eq!(m.deploys(1), Some(0));
    assert_eq!(m.deploys(2), Some(1));
}

#[test]
fn respot_resumes_deployments_and_preserves_the_first_deploy_fine() {
    let mut m = Manager::new(content(vec![block(
        7,
        Kind::Smashable,
        [0., 0., 300.],
        AHEAD,
    )]));
    let near = [racer(1, [0.; 3], AHEAD)];
    let far = [racer(1, [0., 0., -400.], AHEAD)];
    m.record(1, 4, near[0].position);
    m.frame(0., &near);
    let first = m.frame_with(0.5, &near, |_, _| true);
    assert_eq!(fines(&first, Action::RoadblockDeploy), 1);
    m.cooldown(1);
    m.frame(1., &far);
    assert_eq!(states(&m.frame(1.25, &far)), [(7, REMOVED)]);
    assert!(
        m.frame_with(1.5, &near, |_, _| panic!("draw during cooldown"))
            .is_empty()
    );
    m.record(1, 5, near[0].position);
    let again = m.frame_with(2., &near, |_, c| {
        assert_eq!(c.heat, 5);
        true
    });
    assert_eq!(states(&again), [(7, DEPLOYED)]);
    assert_eq!(fines(&again, Action::RoadblockDeploy), 0);
    assert_eq!(m.deploys(1), Some(1));
}

// Spec: PUR-RBL-ROLL-008
#[test]
fn executes_pur_rbl_roll_008() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-RBL-ROLL-008",
        &[
            "Given a roadblock is ready to deploy 300 metres ahead of a pursued racer",
            "When the racer enters cooldown",
            "Then the next roadblock check leaves that roadblock put away for this racer",
            "Then the next random draw stays available for another pursued racer",
        ],
        cooldown_skips_the_racers_roll_and_leaves_other_racers_eligible,
    );
}

// Spec: PUR-RBL-ROLL-010
#[test]
fn executes_pur_rbl_roll_010() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-RBL-ROLL-010",
        &[
            "Given the racer was fined for a roadblock before entering cooldown",
            "Given that roadblock has since been cleared",
            "When the police spot the racer again and redeploy the same roadblock",
            "Then the roadblock returns without a second deployment fine",
        ],
        respot_resumes_deployments_and_preserves_the_first_deploy_fine,
    );
}

/// A deploy sends state 2 and charges RoadblockDeploy once per record and
/// entry (rec+0x40): a later re-deploy of the same entry is not charged.
/// A racer beyond MaxDistanceToPlayer loses the entry (removal queued at
/// the scan, state 1 at the next frame with no player within Min).
// Spec: PUR-RBL-DEP-001 (partly: only the 600.0 m row: the roadblock is offered again at the first scan at 600 m.)
// Spec: PUR-RBL-FINE-001 (partly: asserts the manager's RoadblockDeploy event in the deploy's frame and the record's count of 1; the fine limiter and the amount are not asserted here.)
// Spec: PUR-RBL-FINE-002
// Spec: PUR-RBL-REM-001 (partly: only the 600.0 m row, seen through the removal one frame later; 599.0 m and 601.0 m are not asserted.)
// Spec: PUR-RBL-REM-003 (partly: asserts the manager's state-1 event in the frame after the scan; the call to the clients is not asserted.)
// Spec: PUR-RBL-REM-005
// Spec: PUR-RBL-SCAN-002
#[test]
fn a_deploy_is_fined_once_per_record_and_entry() {
    let mut m = Manager::new(content(vec![block(
        7,
        Kind::Smashable,
        [0., 0., 300.],
        AHEAD,
    )]));
    m.record(1, 4, [0.; 3]);
    // At z = 0 until 1 s, then 50 m back per frame to z = -400 (700 m
    // away), then back to z = 0.
    let z = |t: f64| {
        if t <= 1. {
            0.
        } else if t <= 3. {
            -50. * ((t - 1.) / 0.25) as f32
        } else {
            (-400. + 50. * ((t - 3.) / 0.25) as f32).min(0.)
        }
    };
    let events = run(
        &mut m,
        quarters(0., 6.),
        |t| vec![racer(1, [0., 0., z(t)], AHEAD)],
        |_| true,
    );
    let at = |state: u32| -> Vec<f64> {
        events
            .iter()
            .filter(|(_, e)| matches!(e, Event::State { state: s, .. } if *s == state))
            .map(|(t, _)| *t)
            .collect()
    };
    // Deployed at 0.5; z = -300 (600 m, not within) at the 2.5 scan queues
    // the removal, state 1 at the next frame; deployed again at the first
    // scan within 600 m (z = -300 at 3.5, `<=` for the deploy).
    assert_eq!(at(DEPLOYED), [0.5, 3.5]);
    assert_eq!(at(REMOVED), [2.75]);
    let deploys: Vec<f64> = events
        .iter()
        .filter(|(_, e)| {
            matches!(
                e,
                Event::Fine {
                    action: Action::RoadblockDeploy,
                    ..
                }
            )
        })
        .map(|(t, _)| *t)
        .collect();
    assert_eq!(deploys, [0.5]);
    assert_eq!(m.deploys(1), Some(1));
    assert_eq!(m.state(0, 7), Some(DEPLOYED));
}

/// RoadblockSmash: a deployed Smashable whose plane the record's segment
/// crosses within its radius, once per record and entry (rec+0x78, filled
/// whatever the tracker then decides); a roadblock not deployed, or not
/// Smashable, charges nothing.
// Spec: PUR-RBL-SMASH-001 (partly: asserts the manager's RoadblockSmash event in the crossing's frame; the fine limiter and the amount 300 are not asserted here.)
// Spec: PUR-RBL-SMASH-005 (partly: only a Static is driven through; SuperStatic, Staggered and Spikestrip are not.)
// Spec: PUR-RBL-SMASH-006
// Spec: PUR-RBL-SMASH-007
#[test]
fn a_smash_is_fined_once_per_record_and_deployed_smashable() {
    let roadblocks = vec![
        block(7, Kind::Smashable, [0., 0., 300.], AHEAD),
        block(9, Kind::Static, [0., 0., 310.], AHEAD),
        block(11, Kind::Smashable, [0., 0., 320.], AHEAD),
    ];
    let mut m = Manager::new(content(roadblocks));
    m.record(1, 4, [0.; 3]);
    // Deploy 7 and 9 at 0.5 (11 refused), then drive through all three at
    // 50 m per frame and back.
    let z = |t: f64| {
        let n = ((t - 0.5) / 0.25).max(0.) as f32;
        if n <= 8. {
            25. + 50. * n
        } else {
            425. - 50. * (n - 8.)
        }
    };
    let events = run(
        &mut m,
        quarters(0., 4.),
        |t| vec![racer(1, [0., 0., z(t)], AHEAD)],
        |c| c.now == 0.5 && c.serializer != 11,
    );
    let smashes: Vec<(f64, usize)> = events
        .iter()
        .filter_map(|(t, e)| match e {
            Event::Fine {
                action: Action::RoadblockSmash,
                entry,
                ..
            } => Some((*t, *entry)),
            _ => None,
        })
        .collect();
    // z 275 -> 325 at 2.0 crosses 7 (and 9, 11): one fine, for 7.
    assert_eq!(smashes, [(2.0, 0)]);
    assert_eq!(m.entry(0), Some((0, 7)));
}

/// A move of more than 100 m in one frame starts the 3 s teleport timer:
/// the record keeps no entry until it runs out, so the scan queues the
/// removal of a deployed entry no player is within Min of.
// Spec: PUR-RBL-REC-004 (partly: the 3.0 s is not read: the test only sees that the roadblock is no longer kept at the next scan after a 150 m jump.)
// Spec: PUR-RBL-REM-001 (partly: asserts a roadblock stays for a record within 600 m (at 250 m) with no jump; the 599.0, 600.0 and 601.0 m rows are not asserted.)
// Spec: PUR-RBL-REM-002
#[test]
fn a_teleport_drops_the_deployed_entries_for_three_seconds() {
    let mut m = Manager::new(content(vec![block(
        7,
        Kind::Smashable,
        [0., 0., 300.],
        AHEAD,
    )]));
    m.record(1, 4, [0.; 3]);
    let z = |t: f64| if t < 0.75 { 0. } else { 150. };
    let events = run(
        &mut m,
        quarters(0., 1.5),
        |t| vec![racer(1, [0., 0., z(t)], AHEAD)],
        |c| c.now == 0.5,
    );
    assert_eq!(
        events
            .iter()
            .map(|(t, e)| (*t, states(&[*e])))
            .collect::<Vec<_>>(),
        [
            (0.5, vec![(7, DEPLOYED)]),
            (0.5, vec![]),
            (1.25, vec![(7, REMOVED)])
        ]
    );
    // Without the jump (50 m per frame) the entry stays.
    let mut m = Manager::new(content(vec![block(
        7,
        Kind::Smashable,
        [0., 0., 300.],
        AHEAD,
    )]));
    m.record(1, 4, [0.; 3]);
    let events = run(
        &mut m,
        quarters(0., 1.5),
        |t| vec![racer(1, [0., 0., if t < 0.75 { 0. } else { 50. }], AHEAD)],
        |c| c.now == 0.5,
    );
    assert_eq!(
        states(&events.iter().map(|e| e.1).collect::<Vec<_>>()),
        [(7, DEPLOYED)]
    );
}

/// A queued removal waits while any player is within Min of the roadblock;
/// the collision handler's removal goes at its DespawnTimeout deadline
/// regardless.
// Spec: PUR-RBL-COL-001 (partly: the roadblock was put away, not deployed, before the report.)
// Spec: PUR-RBL-COL-002
// Spec: PUR-RBL-REM-004
#[test]
fn a_removal_waits_for_players_within_min_distance() {
    let rb = block(7, Kind::Smashable, [0., 0., 300.], AHEAD);
    let mut m = Manager::new(content(vec![rb]));
    m.record(1, 4, [0.; 3]);
    // Racer 1 (the record) leaves beyond 600 m by teleport; player 2 (no
    // record) stands 50 m from the roadblock from 0.75 s (after the deploy)
    // until 3 s.
    let events = run(
        &mut m,
        quarters(0., 4.),
        |t| {
            let mut v = vec![racer(1, [0., 0., if t < 1. { 0. } else { -1000. }], AHEAD)];
            if (0.75..3.).contains(&t) {
                v.push(racer(2, [0., 0., 250.], AHEAD));
            }
            v
        },
        |c| c.now == 0.5 && c.racer == 1,
    );
    let removed: Vec<f64> = events
        .iter()
        .filter(|(_, e)| matches!(e, Event::State { state: REMOVED, .. }))
        .map(|(t, _)| *t)
        .collect();
    assert_eq!(removed, [3.]);
    // The collision handler: state 3, removed after 15 s with a player
    // standing by.
    let mut m = Manager::new(content(vec![block(
        7,
        Kind::Smashable,
        [0., 0., 300.],
        AHEAD,
    )]));
    m.record(1, 4, [0., 0., 250.]);
    let near = |_: f64| vec![racer(1, [0., 0., 250.], AHEAD)];
    assert!(run(&mut m, quarters(0., 1.), near, |_| false).is_empty());
    assert_eq!(states(&m.collision(0, 1.)), [(7, SMASHED)]);
    let events = run(&mut m, quarters(1.25, 17.), near, |_| false);
    assert_eq!(
        events
            .iter()
            .map(|(t, e)| (*t, states(&[*e])))
            .collect::<Vec<_>>(),
        [(16.25, vec![(7, REMOVED)])]
    );
}

// Spec: PUR-RBL-REM-007
#[test]
fn executes_pur_rbl_rem_007() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-RBL-REM-007",
        &[
            "Given the police are waiting for nearby cars to leave before clearing a roadblock",
            "When a player hits the roadblock and stays beside it for more than 15 seconds",
            "Then the roadblock stays in place until the last nearby car moves away",
        ],
        || {
            let mut m = Manager::new(content(vec![block(
                7,
                Kind::Smashable,
                [0., 0., 300.],
                AHEAD,
            )]));
            let pursued = racer(1, [0.; 3], AHEAD);
            m.record(1, 4, pursued.position);
            m.frame(0., &[pursued]);
            assert_eq!(
                states(&m.frame_with(0.5, &[pursued], |_, _| true)),
                [(7, DEPLOYED)]
            );
            m.remove_record(1);
            let nearby = racer(2, [0., 0., 250.], AHEAD);
            m.frame(1., &[nearby]);
            assert_eq!(states(&m.collision(0, 1.25)), [(7, SMASHED)]);
            for t in quarters(1.25, 16.75) {
                assert!(
                    m.frame(t, &[nearby]).is_empty(),
                    "cleared at {t} with a car 50 m away"
                );
            }
            let clear = racer(2, [0., 0., 501.], AHEAD);
            assert_eq!(states(&m.frame(17., &[clear])), [(7, REMOVED)]);
        },
    );
}

// Spec: PUR-RBL-REC-006
#[test]
fn executes_pur_rbl_rec_006() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-RBL-REC-006",
        &[
            "Given a deployed roadblock is waiting to be removed",
            "Given nobody in the session has a car",
            "When two seconds pass",
            "Then the roadblock stays in place and nobody is fined",
            "Then the next roadblock check resumes with the time it had left",
        ],
        empty_frames_leave_the_pending_removal_and_scan_clock_alone,
    );
}

#[test]
fn empty_frames_leave_the_pending_removal_and_scan_clock_alone() {
    let mut m = Manager::new(content(vec![block(
        7,
        Kind::Smashable,
        [0., 0., 300.],
        AHEAD,
    )]));
    let car = [racer(1, [0.; 3], AHEAD)];
    m.record(1, 10, car[0].position);
    assert!(m.frame(0., &car).is_empty());
    assert!(m.frame(0.125, &car).is_empty());
    assert_eq!(states(&m.collision(0, 0.125)), [(7, SMASHED)]);

    for now in [0.25, 0.5, 1., 2., 2.125] {
        assert!(m.frame(now, &[]).is_empty());
    }
    assert_eq!(m.state(0, 7), Some(SMASHED));
    let resumed = m.frame(2.25, &car);
    assert_eq!(states(&resumed), [(7, REMOVED)]);
    assert_eq!(fines(&resumed, Action::RoadblockDeploy), 0);
    let scan = m.frame(2.5, &car);
    assert_eq!(states(&scan), [(7, DEPLOYED)]);
    assert_eq!(fines(&scan, Action::RoadblockDeploy), 1);
}

// Spec: PUR-RBL-REC-007 (partly: asserts only that the manager's record can be dropped; the pursuit's creation and outcome are not exercised.)
#[test]
fn no_player_no_update() {
    let mut m = Manager::new(content(vec![block(
        7,
        Kind::Smashable,
        [0., 0., 300.],
        AHEAD,
    )]));
    m.record(1, 10, [0.; 3]);
    for t in quarters(0., 2.) {
        assert!(m.frame(t, &[]).is_empty());
    }
    assert_eq!(m.records().collect::<Vec<_>>(), [1]);
    m.remove_record(1);
    assert_eq!(m.records().count(), 0);
    assert_eq!(m.deploys(1), None);
}

/// The racer's client poses of an episode (`pursuit-poses-v1`): seconds,
/// position and forward (rotation row 2).
fn racer_poses(path: &std::path::Path, participant: &str) -> Vec<(f64, [f32; 3], [f32; 3])> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut lines = text.lines().filter(|l| !l.starts_with('#'));
    let header: Vec<&str> = lines.next().unwrap().split('\t').collect();
    let col = |name: &str| header.iter().position(|h| *h == name).unwrap();
    let (t, src, sim, role, part) = (
        col("t_ms"),
        col("src"),
        col("sim"),
        col("role"),
        col("participant"),
    );
    let p = col("px");
    let q = col("qx");
    lines
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .filter(|f| {
            f[src] == "client" && f[sim] == "client" && f[role] == "racer" && f[part] == participant
        })
        .map(|f| {
            let v = |n: usize| f[n].parse::<f32>().unwrap();
            let (x, y, z, w) = (v(q), v(q + 1), v(q + 2), v(q + 3));
            let forward = [
                2. * (x * z + w * y),
                2. * (y * z - w * x),
                1. - 2. * (x * x + y * y),
            ];
            let seconds = f[t].parse::<f64>().unwrap() / 1000.;
            (seconds, [v(p), v(p + 1), v(p + 2)], forward)
        })
        .collect()
}

/// MRO ep3 from the replayed client poses of racer 377 (grounding
/// `police/poses/mro-ep3.tsv`, `NFS_POLICE_POSES` its folder) and the
/// installed roadblocks (`AFTERHOURS_GAME_DIR`), one frame per client pose,
/// the record at the heat of the running total (the official host's fines
/// other than 13 and 14, plus ours). The roll is the official schedule
/// keyed by serializer (the generator's state is the session's history,
/// not this episode's): each official deploy must be offered as a
/// candidate within its tick, at a non-zero probability. Expected, from the
/// official host: the 11 RoadblockDeploy fines, the RoadblockSmash fines of
/// D2 87 (crossing 2714.19, fine row 2714.269) and D2 85 (2728.66, row
/// 2728.770) and none for D2 87's crossing at 2608.96 before its deploy,
/// heat 4 -> 5 -> 6 at 2593.268, 2655.267 and 2728.770, and the official
/// removals.
// Spec: PUR-RBL-FINE-001 (partly: gated: returns without asserting unless the installed game (AFTERHOURS_GAME_DIR) and the pose files (NFS_POLICE_POSES) are present; asserts eleven deploy events within 0.6 s of the official rows on the official schedule; the limiter is not run.)
// Spec: PUR-RBL-REC-002 (partly: gated: returns without asserting unless the installed game (AFTERHOURS_GAME_DIR) and the pose files (NFS_POLICE_POSES) are present; the heat index is fed by the test from its own fine total; asserts the heat steps 4, 5 and 6 within 0.25 s.)
// Spec: PUR-RBL-REM-001 (partly: gated: returns without asserting unless the installed game (AFTERHOURS_GAME_DIR) and the pose files (NFS_POLICE_POSES) are present; asserts the official removals within 0.6 s, not the 600 m comparison.)
// Spec: PUR-RBL-REM-006 (partly: gated: returns without asserting unless the installed game (AFTERHOURS_GAME_DIR) and the pose files (NFS_POLICE_POSES) are present; asserts the last two removals within 0.6 s of the official row, with the record dropped by the test at the outcome time.)
// Spec: PUR-RBL-SMASH-001 (partly: gated: returns without asserting unless the installed game (AFTERHOURS_GAME_DIR) and the pose files (NFS_POLICE_POSES) are present; asserts MRO ep3's two smashes within 0.2 s before their official fine rows; the limiter and the amount are the test's own arithmetic.)
// Spec: PUR-RBL-SMASH-006 (partly: gated: returns without asserting unless the installed game (AFTERHOURS_GAME_DIR) and the pose files (NFS_POLICE_POSES) are present; asserts exactly two smashes, so none at the crossing before the deploy; the roll is the official schedule.)
#[test]
fn mro_ep3_roadblocks_from_the_replayed_poses() {
    use mro_ep3::*;
    let (Some(dir), Some(poses)) = (
        nfs_content::installed_fixture::game_dir(),
        std::env::var_os("NFS_POLICE_POSES"),
    ) else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR and NFS_POLICE_POSES");
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let content = Arc::new(index.roadblocks().unwrap());
    let rules = crate::pursuit::tests::rules();
    let samples = racer_poses(&std::path::Path::new(&poses).join("mro-ep3.tsv"), "377");
    assert!(samples.len() > 5000, "{}", samples.len());
    // The poses run past the mode's deletion.
    assert!(samples.last().unwrap().0 > DELETED);
    let official: Vec<(f64, usize)> = ROADBLOCK_RPCS
        .iter()
        .filter(|r| r.3 == DEPLOYED)
        .map(|r| (r.0, r.2))
        .collect();
    assert_eq!(official.len(), 11);
    let mut used = vec![false; official.len()];
    let mut deploy_amounts = FINES.iter().filter(|f| f.1 == 13).map(|f| i64::from(f.2));
    let smash_amount = i64::from(rules.fine(Action::RoadblockSmash).amount);
    let mut others = FINES.iter().filter(|f| f.1 != 13 && f.1 != 14).peekable();
    let mut total = SNAPSHOT_TOTAL;
    let mut heats = vec![(CREATED, 0usize)];
    let mut manager = Manager::new(content);
    let (mut deploys, mut smashes, mut states) = (Vec::new(), Vec::new(), Vec::new());
    for &(t, position, forward) in &samples {
        while let Some(f) = others.next_if(|f| f.0 <= t) {
            total += i64::from(f.2);
        }
        let heat = rules.heat(total);
        if (CREATED..OUTCOME).contains(&t) {
            manager.record(377, heat, position);
        } else {
            manager.remove_record(377);
        }
        let events = manager.frame_with(t, &[racer(377, position, forward)], |_, c| {
            if c.p <= 0. || c.district != 1 {
                return false;
            }
            let hit = official.iter().enumerate().position(|(n, &(at, ser))| {
                !used[n] && ser == c.serializer && (at - c.now).abs() <= 0.6
            });
            hit.inspect(|&n| used[n] = true).is_some()
        });
        for e in events {
            match e {
                Event::State {
                    district,
                    serializer,
                    state,
                } => states.push((t, district, serializer, state)),
                Event::Fine { action, entry, .. } => {
                    let (_, serializer) = manager.entry(entry).unwrap();
                    if action == Action::RoadblockDeploy {
                        total += deploy_amounts.next().unwrap();
                        deploys.push((t, serializer));
                    } else {
                        total += smash_amount;
                        smashes.push((t, serializer));
                    }
                }
            }
        }
        let heat = rules.heat(total);
        if heat != heats.last().unwrap().1 && t >= CREATED {
            heats.push((t, heat));
        }
    }
    eprintln!("deploys {deploys:?}");
    eprintln!("smashes {smashes:?}");
    eprintln!("heats {heats:?}");
    eprintln!("states {states:?}");
    // Every official deploy offered within its tick, in order.
    assert_eq!(used, vec![true; 11], "{deploys:?}");
    assert_eq!(deploys.len(), 11);
    for (&(t, ser), &(at, official_ser)) in deploys.iter().zip(&official) {
        assert_eq!(ser, official_ser);
        assert!((t - at).abs() <= 0.6, "deploy {ser} at {t} (official {at})");
    }
    // The two smashes, each just before its official fine row.
    assert_eq!(smashes.len(), 2, "{smashes:?}");
    for (&(t, ser), (at, official_ser)) in smashes.iter().zip([(2714.269, 87), (2728.770, 85)]) {
        assert_eq!(ser, official_ser);
        assert!(
            t <= at && at - t <= 0.2,
            "smash {ser} at {t} (official row {at})"
        );
    }
    // Heat 4 -> 5 -> 6 with the official steps.
    let steps: Vec<usize> = heats.iter().map(|h| h.1).collect();
    assert_eq!(steps, HEAT.map(|h| h.1), "{heats:?}");
    for &(at, heat) in &HEAT[3..] {
        let t = heats.iter().find(|h| h.1 == heat).unwrap().0;
        assert!((t - at).abs() <= 0.25, "heat {heat} at {t} (official {at})");
    }
    // The removals of the 11 deployed entries, each within a scan of the
    // official one.
    let removals: Vec<(f64, usize)> = states
        .iter()
        .filter(|s| s.3 == REMOVED)
        .map(|s| (s.0, s.2))
        .collect();
    let expected: Vec<(f64, usize)> = ROADBLOCK_RPCS
        .iter()
        .filter(|r| r.3 == REMOVED && r.0 > 2590.)
        .map(|r| (r.0, r.2))
        .collect();
    assert_eq!(removals.len(), expected.len(), "{removals:?}");
    for (at, ser) in expected {
        let t = removals.iter().find(|r| r.1 == ser).map(|r| r.0);
        assert!(
            t.is_some_and(|t| (t - at).abs() <= 0.6),
            "removal {ser}: {t:?} (official {at})"
        );
    }
}

/// The host's view of the racer's car (`src=host`, `sim=client`: the
/// host's relays of the client's samples) of an episode
/// (`pursuit-poses-v1`): decode row, position and forward (rotation row 2).
fn host_view(path: &std::path::Path, participant: &str) -> Vec<(u32, [f32; 3], [f32; 3])> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut lines = text.lines().filter(|l| !l.starts_with('#'));
    let header: Vec<&str> = lines.next().unwrap().split('\t').collect();
    let col = |name: &str| header.iter().position(|h| *h == name).unwrap();
    let (row, src, sim, role, part) = (
        col("row"),
        col("src"),
        col("sim"),
        col("role"),
        col("participant"),
    );
    let p = col("px");
    let q = col("qx");
    let mut out: Vec<(u32, [f32; 3], [f32; 3])> = lines
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .filter(|f| {
            f[src] == "host" && f[sim] == "client" && f[role] == "racer" && f[part] == participant
        })
        .map(|f| {
            let v = |n: usize| f[n].parse::<f32>().unwrap();
            let (x, y, z, w) = (v(q), v(q + 1), v(q + 2), v(q + 3));
            let forward = [
                2. * (x * z + w * y),
                2. * (y * z - w * x),
                1. - 2. * (x * x + y * y),
            ];
            (f[row].parse().unwrap(), [v(p), v(p + 1), v(p + 2)], forward)
        })
        .collect();
    out.sort_by_key(|r| r.0);
    out
}

/// Every one of the racer's own official deploys (drag ep4 38, MRO ep3
/// 11: `own_deploys`) passes the traced deploy check 0x144752540 and the
/// MinDistanceToPlayer skip (0x14474d5f0) on the installed roadblocks
/// (`AFTERHOURS_GAME_DIR`), at the host's latest view of the racer's car in
/// or before the capture row that carries the deploy RPC (`NFS_POLICE_POSES`,
/// the grounding's `police/poses` or `police/poses-r14f1` folder). The check
/// reads the car's transform (row 3 the position, row 2 the forward) and the
/// roadblock's centre and, under UseFacingAngle, its entity transform's row 2
/// (0x14470ec30: passes when `forward . (centre - racer) < 0`); the wire
/// selector names the roadblock whose entity serializer is one more
/// (`scene_endpoint`). With the police-r13 trace's map (the roadblock of the
/// prefab whose last serializer is the selector) 25 of the 49 fail
/// (`lane-rblock/old-own-map.log`; that trace counted 28 passing on the
/// client's own samples at the row time).
// Spec: PUR-RBL-DEP-001 (partly: gated: returns without asserting unless the installed game (AFTERHOURS_GAME_DIR) and the pose files (NFS_POLICE_POSES) are present; asserts the 49 official deploys pass the check function and the 100 m skip; no scan is run.)
// Spec: PUR-RBL-DEP-002 (partly: gated: returns without asserting unless the installed game (AFTERHOURS_GAME_DIR) and the pose files (NFS_POLICE_POSES) are present; asserts the 49 official deploys pass the check function; no scan is run.)
// Spec: PUR-RBL-DEP-004 (partly: gated: returns without asserting unless the installed game (AFTERHOURS_GAME_DIR) and the pose files (NFS_POLICE_POSES) are present; asserts the official facing deploys pass the check function; no scan is run.)
// Spec: PUR-RBL-DPL-002 (partly: gated: returns without asserting unless the installed game (AFTERHOURS_GAME_DIR) and the pose files (NFS_POLICE_POSES) are present; shows the selector map (serializer less 1) fits the official deploys; what the server sends is not asserted.)
#[test]
fn every_own_official_deploy_passes_the_traced_deploy_check() {
    use own_deploys::*;
    let (Some(dir), Some(poses)) = (
        nfs_content::installed_fixture::game_dir(),
        std::env::var_os("NFS_POLICE_POSES"),
    ) else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR and NFS_POLICE_POSES");
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let content = index.roadblocks().unwrap();
    let settings = &content.settings;
    let poses = std::path::Path::new(&poses);
    let drag = host_view(&poses.join("drag-ep4.tsv"), "401");
    let mro = host_view(&poses.join("mro-ep3.tsv"), "377");
    let mut failed = Vec::new();
    for &(episode, row, seconds, district, selector) in &DEPLOYS {
        let view = match episode {
            Episode::DragEp4 => &drag,
            Episode::MroEp3 => &mro,
        };
        let n = view.partition_point(|r| r.0 <= row);
        let (_, position, forward) = view[n.checked_sub(1).unwrap()];
        let roadblock = content.districts[district]
            .roadblocks
            .iter()
            .find(|rb| rb.serializer == selector + 1)
            .unwrap_or_else(|| panic!("D{} selector {selector}", district + 1));
        let to = sub(roadblock.centre, position);
        let near = length_squared(to) < settings.min_distance * settings.min_distance;
        let racer = racer(1, position, forward);
        if near || !deployable(roadblock, &racer, settings.max_distance) {
            failed.push((
                episode,
                seconds,
                district + 1,
                selector,
                length_squared(to).sqrt(),
            ));
        }
    }
    assert!(failed.is_empty(), "{} of 49 fail: {failed:?}", failed.len());
}

/// The scan's candidates for one racer pose on the installed roadblocks: a
/// first frame, then the scan half a second later, with `others` as the
/// set's AI vehicles.
fn offered_at(
    content: &Arc<Roadblocks>,
    position: [f32; 3],
    forward: [f32; 3],
    others: &[[f32; 3]],
) -> Vec<(usize, usize)> {
    let mut manager = Manager::new(content.clone());
    manager.record(1, 4, position);
    let players = [racer(1, position, forward)];
    let mut seen = Vec::new();
    for t in [0., 0.5] {
        manager.frame_among_with(t, &players, others, |_, c| {
            seen.push((c.district, c.serializer));
            false
        });
    }
    seen
}

/// The MinDistanceToPlayer skip counts the vehicles of AI drivers (TRACED,
/// module docs), FITTED on the official hosts' own decisions:
/// - at each of the racer's 49 own official deploys (`own_deploys`), with
///   the nearest vehicle the capture shows at the deploy's row as the set's
///   AI vehicle (`own_deploy_vehicles::NEAREST`, 100.2 m at the least), the
///   scan still offers the deployed roadblock;
/// - at the four drag ep4 sites where the solo server deployed and charged a
///   RoadblockSmash the official host did not (D4 selector 57, D1 selectors
///   65, 53, 59), the scan offers the site for the racer's pose alone and
///   skips it with the vehicle the capture shows 20 to 67 m from it
///   (`own_deploy_vehicles::BLOCKED`).
///
/// Gated on `AFTERHOURS_GAME_DIR` and `NFS_POLICE_POSES` as the test above.
#[test]
fn official_deploys_have_no_recorded_vehicle_within_min_distance() {
    use own_deploy_vehicles::{BLOCKED, NEAREST};
    use own_deploys::*;
    let (Some(dir), Some(poses)) = (
        nfs_content::installed_fixture::game_dir(),
        std::env::var_os("NFS_POLICE_POSES"),
    ) else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR and NFS_POLICE_POSES");
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let content = Arc::new(index.roadblocks().unwrap());
    let min = content.settings.min_distance;
    let poses = std::path::Path::new(&poses);
    let drag = host_view(&poses.join("drag-ep4.tsv"), "401");
    let mro = host_view(&poses.join("mro-ep3.tsv"), "377");
    let mut failed = Vec::new();
    let mut least = f32::INFINITY;
    for (&(episode, row, seconds, district, selector), &(vehicle, at)) in
        DEPLOYS.iter().zip(&NEAREST)
    {
        let view = match episode {
            Episode::DragEp4 => &drag,
            Episode::MroEp3 => &mro,
        };
        let n = view.partition_point(|r| r.0 <= row);
        let (_, position, forward) = view[n.checked_sub(1).unwrap()];
        let site = (district, selector + 1);
        let centre = content.districts[district]
            .roadblocks
            .iter()
            .find(|rb| rb.serializer == selector + 1)
            .unwrap()
            .centre;
        least = least.min(length_squared(sub(at, centre)).sqrt());
        if !offered_at(&content, position, forward, &[at]).contains(&site) {
            failed.push((episode, seconds, district + 1, selector, vehicle));
        }
    }
    assert!(failed.is_empty(), "{} of 49 fail: {failed:?}", failed.len());
    assert!((min..min + 1.).contains(&least), "{least}");
    for &(district, selector, seconds, position, forward, vehicle, at) in &BLOCKED {
        let site = (district, selector + 1);
        assert!(
            offered_at(&content, position, forward, &[]).contains(&site),
            "D{} selector {selector} at {seconds}: not offered",
            district + 1
        );
        assert!(
            !offered_at(&content, position, forward, &[at]).contains(&site),
            "D{} selector {selector} at {seconds}: offered beside vehicle {vehicle}",
            district + 1
        );
    }
}
