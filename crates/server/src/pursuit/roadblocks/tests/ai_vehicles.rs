// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The vehicles of participants without a player (AI drivers) in the
//! manager's set. TRACED: the scan's skip 0x14474d5f0 walks the set with
//! 0x144746480, which reads only each participant's vehicle (`+0x220`); the
//! removal's walk 0x14474a6d0 of the same set also requires the
//! participant's player (`cmp qword [rcx + 0x218], 0` at 0x14474a715).
//! Proposal: `specs/proposals/roadblocks-ai-vehicles-near-a-site.md`.
use super::*;

const SITE: [f32; 3] = [0., 0., 300.];

fn pursued() -> Vec<Racer> {
    vec![racer(1, [0.; 3], AHEAD)]
}

/// Scans at 0.5, 1.0, 1.5 and 2.0 s with an AI car `distance` m short of
/// the roadblock: the candidates the roll saw.
fn offered(distance: f32) -> Vec<f64> {
    let mut m = Manager::new(content(vec![block(7, Kind::Smashable, SITE, AHEAD)]));
    m.record(1, 4, [0.; 3]);
    let others = [[0., 0., SITE[2] - distance]];
    let mut seen = Vec::new();
    for t in quarters(0., 2.) {
        let events = m.frame_among_with(t, &pursued(), &others, |_, c| {
            seen.push(c.now);
            false
        });
        assert!(events.is_empty());
    }
    seen
}

/// An AI driver's car within MinDistanceToPlayer of a put-away roadblock
/// keeps it from being rolled, exactly as a player's car does; just outside,
/// every scan rolls.
#[test]
fn an_ai_car_within_min_distance_keeps_a_roadblock_from_being_rolled() {
    assert!(offered(99.).is_empty());
    assert_eq!(offered(101.), [0.5, 1., 1.5, 2.]);
}

/// A skipped entry takes no draw: with the traced roll, the first scan
/// after the AI car has left gets the generator's first draw.
#[test]
fn a_roadblock_skipped_for_an_ai_car_takes_no_draw() {
    let site = || content(vec![block(7, Kind::Smashable, SITE, AHEAD)]);
    let first = |m: &mut Manager, t: f64| {
        let mut state = None;
        m.frame_among_with(t, &pursued(), &[], |random, _| {
            state.get_or_insert(random.state());
            false
        });
        state
    };
    let mut fresh = Manager::new(site());
    fresh.record(1, 4, [0.; 3]);
    fresh.frame(0., &pursued());
    let expected = first(&mut fresh, 0.5);
    assert_eq!(expected, Some(SEED & 0x7fff_ffff));

    let mut m = Manager::new(site());
    m.record(1, 4, [0.; 3]);
    let parked = [[0., 0., 250.]];
    for t in quarters(0., 2.) {
        assert!(m.frame_among(t, &pursued(), &parked).is_empty());
    }
    assert_eq!(first(&mut m, 2.5), expected);
}

/// The car leaving the 100 m is what frees the roadblock: it deploys in the
/// first scan with the car outside (the roll set to succeed), and the racer
/// is fined for it.
#[test]
fn a_roadblock_deploys_in_the_first_scan_after_the_ai_car_has_left() {
    let mut m = Manager::new(content(vec![block(7, Kind::Smashable, SITE, AHEAD)]));
    m.record(1, 10, [0.; 3]);
    let mut deployed = Vec::new();
    for t in quarters(0., 3.) {
        // 50 m from the roadblock until 1.6 s, then 150 m.
        let others = [[0., 0., if t < 1.6 { 250. } else { 150. }]];
        for e in m.frame_among(t, &pursued(), &others) {
            deployed.push((t, e));
        }
    }
    assert_eq!(
        deployed,
        [
            (
                2.,
                Event::State {
                    district: 0,
                    serializer: 7,
                    state: DEPLOYED
                }
            ),
            (
                2.,
                Event::Fine {
                    racer: 1,
                    action: Action::RoadblockDeploy,
                    entry: 0
                }
            ),
        ]
    );
}

/// A queued removal waits for a player's car within MinDistanceToPlayer
/// only: an AI car standing at the roadblock does not hold it.
#[test]
fn a_queued_removal_does_not_wait_for_an_ai_car() {
    let removed_at = |ai: bool| {
        let mut m = Manager::new(content(vec![block(7, Kind::Smashable, SITE, AHEAD)]));
        m.record(1, 4, [0.; 3]);
        let mut removed = Vec::new();
        for t in quarters(0., 4.) {
            // The record's racer leaves beyond 600 m at 1 s.
            let mut players = vec![racer(1, [0., 0., if t < 1. { 0. } else { -1000. }], AHEAD)];
            let mut others = Vec::new();
            if (0.75..3.).contains(&t) {
                if ai {
                    others.push([0., 0., 250.]);
                } else {
                    players.push(racer(2, [0., 0., 250.], AHEAD));
                }
            }
            let events = m.frame_among_with(t, &players, &others, |_, c| c.now == 0.5);
            if states(&events).contains(&(7, REMOVED)) {
                removed.push(t);
            }
        }
        removed
    };
    // The scan after the racer's teleport queues it; nobody near: gone in
    // the next frame.
    assert_eq!(removed_at(true), [1.25]);
    assert_eq!(removed_at(false), [3.]);
}
