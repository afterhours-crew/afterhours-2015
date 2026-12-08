// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! RECORDED INPUT of a replay ([`crate::pursuit::roadblocks::recorded`]):
//! the official host's deployment decisions for the pursued racer, taken in
//! place of the roll. No scenario ID exists yet; proposal
//! `specs/proposals/roadblocks-recorded-decisions-in-a-replay.md`.
use super::*;
use crate::pursuit::roadblocks::recorded::{
    Change, Decision, Decisions, Error, Pursuit, Replay, Standing,
};

/// Half the installed scan period: the lead the world loop gives.
const LEAD: f64 = 0.25;

fn decision(at: f64, serializer: usize) -> Decision {
    Decision {
        at,
        until: f64::INFINITY,
        district: 0,
        serializer,
    }
}

fn only(decisions: Vec<Decision>) -> Option<Pursuit> {
    Some(Pursuit {
        decisions,
        standing: Vec::new(),
    })
}

fn replay(pursuits: Vec<Option<Pursuit>>) -> Replay {
    Replay::new(Arc::new(Decisions::new(pursuits).unwrap()))
}

/// Three Smashables ahead of the racer at a heat whose chance is 1: the
/// server's own roll deploys all three in the first scan. With recorded
/// decisions for two of them, exactly those two deploy, each in the scan
/// nearest its recorded time, the third never, each deployment is fined
/// once, and the manager's generator takes no draw.
#[test]
fn recorded_decisions_deploy_exactly_those_sites_at_those_times() {
    let sites = || {
        content(vec![
            block(7, Kind::Smashable, [0., 0., 300.], AHEAD),
            block(9, Kind::Smashable, [50., 0., 300.], AHEAD),
            block(11, Kind::Smashable, [-50., 0., 300.], AHEAD),
        ])
    };
    let players = [racer(1, [0.; 3], AHEAD)];

    let mut own = Manager::new(sites());
    own.record(1, 10, [0.; 3]);
    own.frame(0., &players);
    assert_eq!(
        states(&own.frame(0.5, &players)),
        [(7, DEPLOYED), (9, DEPLOYED), (11, DEPLOYED)]
    );

    let mut m = Manager::new(sites());
    m.record(1, 10, [0.; 3]);
    let mut recorded = replay(vec![only(vec![decision(1.0, 9), decision(2.6, 7)])]);
    assert!(recorded.follow(Some(1), 0.).is_empty());
    assert!(recorded.decides());
    let (mut deployed, mut fined) = (Vec::new(), 0);
    for t in quarters(0., 6.) {
        let events = m.frame_among_with(t, &players, &[], |random, c| {
            assert_eq!(random.state(), SEED & 0x7fff_ffff, "no draw is taken");
            recorded.decide(c, LEAD).is_some()
        });
        fined += fines(&events, Action::RoadblockDeploy);
        deployed.extend(
            states(&events)
                .into_iter()
                .filter(|s| s.1 == DEPLOYED)
                .map(|s| (t, s.0)),
        );
    }
    assert_eq!(deployed, [(1.0, 9), (2.5, 7)]);
    assert_eq!(fined, 2);
    assert_eq!(m.state(0, 11), Some(0));
    assert!(recorded.follow(None, 6.).is_empty(), "every decision taken");
}

/// A decision does not deploy a site the manager does not offer: with the
/// racer's own car within MinDistanceToPlayer at the recorded time the
/// decision waits for the first scan that offers the site, and a decision
/// for a site behind the racer is never taken and is returned when the
/// pursuit ends.
#[test]
fn a_recorded_decision_waits_for_the_scan_that_offers_its_site() {
    let mut m = Manager::new(content(vec![
        block(7, Kind::Smashable, [0., 0., 80.], AHEAD),
        block(9, Kind::Smashable, [0., 0., -300.], AHEAD),
    ]));
    m.record(1, 10, [0.; 3]);
    let behind = decision(1.0, 9);
    let mut recorded = replay(vec![only(vec![decision(1.0, 7), behind])]);
    recorded.follow(Some(1), 0.);
    let mut taken = Vec::new();
    for t in quarters(0., 4.) {
        // 80 m from the site until 2 s, then 110 m.
        let z = if t < 2. { 0. } else { -30. };
        let events = m.frame_among_with(t, &[racer(1, [0., 0., z], AHEAD)], &[], |_, c| {
            recorded
                .decide(c, LEAD)
                .inspect(|&(d, at)| taken.push((d.serializer, at)))
                .is_some()
        });
        assert_eq!(states(&events).is_empty(), t != 2., "{t}");
    }
    assert_eq!(taken, [(7, 2.)]);
    assert_eq!(m.state(0, 9), Some(0));
    assert_eq!(recorded.follow(None, 4.), [behind]);
    assert!(!recorded.decides());
}

/// The decisions belong to the session's pursuits in order: a pursuit the
/// input gives none for, and every pursuit past its end, runs on the
/// server's own roll; another racer's candidate takes no decision.
#[test]
fn a_pursuit_without_recorded_decisions_runs_on_the_servers_own_roll() {
    let first = decision(1.0, 7);
    let mut recorded = replay(vec![only(vec![first]), None]);
    assert!(!recorded.decides());
    recorded.follow(Some(1), 10.);
    assert!(recorded.decides());
    let candidate = |racer: u16, now: f64| Candidate {
        now,
        entry: 0,
        district: 0,
        serializer: 7,
        kind: Kind::Smashable,
        racer,
        heat: 10,
        p: 1.,
    };
    // Pursuit time, not session time; the lead; the racer.
    assert_eq!(recorded.decide(&candidate(1, 10.5), LEAD), None);
    assert_eq!(recorded.decide(&candidate(2, 11.), LEAD), None);
    assert_eq!(
        recorded.decide(&candidate(1, 10.75), LEAD),
        Some((first, 0.75))
    );
    assert_eq!(
        recorded.decide(&candidate(1, 11.), LEAD),
        None,
        "taken once"
    );
    assert!(recorded.follow(Some(1), 12.).is_empty(), "the same pursuit");
    assert!(recorded.follow(None, 20.).is_empty());
    recorded.follow(Some(1), 30.);
    assert!(!recorded.decides(), "the second pursuit has none");
    assert_eq!(recorded.decide(&candidate(1, 31.), LEAD), None);
    recorded.follow(None, 40.);
    recorded.follow(Some(1), 50.);
    assert!(!recorded.decides(), "past the input's end");
}

/// A standing row (deployed with no fine on the pursued racer): state 2
/// at its recorded time with no fine and no draw, kept while this session's
/// only record is beyond MaxDistanceToPlayer, smashed like any deployed
/// Smashable, removed at its recorded removal; one still held when the
/// pursuit ends is removed then.
#[test]
fn a_standing_roadblock_is_held_and_removed_at_its_recorded_times() {
    let mut m = Manager::new(content(vec![
        block(7, Kind::Smashable, [0., 0., 300.], AHEAD),
        block(9, Kind::Smashable, [0., 0., 5000.], AHEAD),
    ]));
    let standing = |from, to, serializer| Standing {
        from,
        to,
        district: 0,
        serializer,
    };
    let mut recorded = replay(vec![Some(Pursuit {
        decisions: Vec::new(),
        standing: vec![standing(1., 3., 7), standing(2., f64::INFINITY, 9)],
    })]);
    recorded.follow(Some(1), 0.);
    m.record(1, 10, [0., 0., -400.]);
    let mut seen = Vec::new();
    for t in quarters(0., 4.) {
        // 700 m short of the first site, then through it between 2.25 and 2.5 s.
        let z = if t < 2.5 {
            -400. + (t as f32) * 300.
        } else {
            400.
        };
        let mut events = Vec::new();
        for change in recorded.changes(t) {
            events.extend(m.apply(change));
        }
        events.extend(
            m.frame_among_with(t, &[racer(1, [0., 0., z], AHEAD)], &[], |random, c| {
                assert_eq!(random.state(), SEED & 0x7fff_ffff);
                recorded.decide(c, LEAD).is_some()
            }),
        );
        assert_eq!(fines(&events, Action::RoadblockDeploy), 0);
        seen.extend(states(&events).into_iter().map(|s| (t, s.0, s.1)));
        if fines(&events, Action::RoadblockSmash) != 0 {
            seen.push((t, 0, SMASHED));
        }
    }
    assert_eq!(
        seen,
        [
            (1., 7, DEPLOYED),
            (2., 9, DEPLOYED),
            (2.5, 0, SMASHED),
            (3., 7, REMOVED)
        ]
    );
    // The pursuit ends: the roadblock still held is freed, and the
    // manager's own removal takes it (no record within MaxDistanceToPlayer,
    // no player within MinDistanceToPlayer).
    assert!(recorded.follow(None, 4.).is_empty());
    let free = Change::Free {
        district: 0,
        serializer: 9,
    };
    assert_eq!(recorded.changes(4.), [free]);
    assert!(m.apply(free).is_empty());
    assert!(recorded.changes(4.25).is_empty());
    let mut after = Vec::new();
    for t in quarters(4.25, 5.5) {
        let events = m.frame(t, &[racer(1, [0., 0., 400.], AHEAD)]);
        after.extend(states(&events).into_iter().map(|s| (t, s.0, s.1)));
    }
    assert_eq!(after, [(4.75, 9, REMOVED)]);
}

/// A roadblock a decision deploys stands until its recorded next state
/// row, also while this session's only record is beyond
/// MaxDistanceToPlayer of it (the manager's own removal would take it).
#[test]
fn a_decided_roadblock_stands_until_its_recorded_removal() {
    let run = |until: f64, hold: bool| {
        let mut m = Manager::new(content(vec![block(
            7,
            Kind::Smashable,
            [0., 0., 300.],
            AHEAD,
        )]));
        m.record(1, 10, [0.; 3]);
        let mut recorded = replay(vec![only(vec![Decision {
            until,
            ..decision(0.5, 7)
        }])]);
        recorded.follow(Some(1), 0.);
        let mut seen = Vec::new();
        for t in quarters(0., 8.) {
            let mut events = Vec::new();
            for change in recorded.changes(t) {
                if hold {
                    events.extend(m.apply(change));
                }
            }
            // Ahead of the site, then 50 m a quarter second away from it.
            let z = if t < 1. { 0. } else { -(t as f32) * 200. };
            let players = [racer(1, [0., 0., z], AHEAD)];
            events.extend(
                m.frame_among_with(t, &players, &[], |_, c| recorded.decide(c, LEAD).is_some()),
            );
            seen.extend(states(&events).into_iter().map(|s| (t, s.1)));
        }
        seen
    };
    // The manager's own removal, once the record is 600 m away.
    let own = run(6., false);
    assert_eq!(own[0], (0.5, DEPLOYED));
    assert!(own[1].0 < 4. && own[1].1 == REMOVED, "{own:?}");
    assert_eq!(run(6., true), [(0.5, DEPLOYED), (6., REMOVED)]);
}

#[test]
fn the_decision_list_is_bounded_and_ordered() {
    use crate::pursuit::roadblocks::recorded::{MAX_DECISIONS, MAX_PURSUITS};
    assert_eq!(
        Decisions::new(vec![None; MAX_PURSUITS + 1]),
        Err(Error::TooManyPursuits)
    );
    assert_eq!(
        Decisions::new(vec![only(vec![decision(1., 7); MAX_DECISIONS + 1])]),
        Err(Error::TooManyDecisions)
    );
    for bad in [-1., f64::NAN, f64::INFINITY] {
        assert_eq!(
            Decisions::new(vec![only(vec![decision(bad, 7)])]),
            Err(Error::Time)
        );
    }
    assert_eq!(
        Decisions::new(vec![only(vec![decision(2., 7), decision(1., 9)])]),
        Err(Error::Order)
    );
    assert!(Decisions::new(Vec::new()).unwrap().pursuit(0).is_none());
}

/// `(seconds, district, serializer)`.
type Rows = Vec<(f64, usize, usize)>;
/// The deployment offences, the smash offences, the decisions not taken.
type Replayed = (Rows, Rows, Vec<Decision>);

/// An official episode's rows.
struct Official<'a> {
    episode: own_deploys::Episode,
    /// The pose file and the racer in it.
    file: &'a str,
    participant: &'a str,
    /// Capture seconds of the mode's creation row, the cooldowns (each to
    /// its re-spot) and the outcome.
    created: f64,
    cooldowns: &'a [(f64, f64)],
    outcome: f64,
    /// [`standing`]: the state-2 rows with no fine on the racer, and each own
    /// deployment's next state row.
    standing: &'a [(f64, f64, usize, usize)],
    until: &'a [f64],
}

/// One official episode replayed on the installed roadblocks from the
/// racer's client poses, its deployments from the recorded decisions
/// ([`own_deploys::DEPLOYS`], times from the mode's creation row), the
/// record inactive in the official cooldowns and gone at the outcome:
/// the deployment and smash offences and the decisions not taken.
fn episode(official: Official<'_>) -> Option<Replayed> {
    let Official {
        episode,
        file,
        participant,
        created,
        cooldowns,
        outcome,
        standing,
        until,
    } = official;
    let (Some(dir), Some(poses)) = (
        nfs_content::installed_fixture::game_dir(),
        std::env::var_os("NFS_POLICE_POSES"),
    ) else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR and NFS_POLICE_POSES");
        return None;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let content = Arc::new(index.roadblocks().unwrap());
    let samples = racer_poses(&std::path::Path::new(&poses).join(file), participant);
    assert!(samples.last().unwrap().0 > outcome);
    let decisions: Vec<Decision> = own_deploys::DEPLOYS
        .iter()
        .filter(|d| d.0 == episode)
        .zip(until)
        .map(|(&(_, _, seconds, district, selector), &until)| Decision {
            at: seconds - created,
            until,
            district,
            serializer: selector + 1,
        })
        .collect();
    assert_eq!(decisions.len(), until.len());
    let lead = f64::from(content.settings.update_period) * 0.05;
    let standing = standing
        .iter()
        .map(|&(from, to, district, selector)| Standing {
            from,
            to,
            district,
            serializer: selector + 1,
        })
        .collect();
    let mut recorded = replay(vec![Some(Pursuit {
        decisions,
        standing,
    })]);
    let mut manager = Manager::new(content);
    let (mut deploys, mut smashes, mut left) = (Vec::new(), Vec::new(), Vec::new());
    for &(t, position, forward) in &samples {
        let live = (created..outcome).contains(&t);
        if !live {
            manager.remove_record(1);
        } else if cooldowns.iter().any(|c| (c.0..c.1).contains(&t)) {
            manager.cooldown(1);
        } else {
            manager.record(1, 0, position);
        }
        left.extend(recorded.follow(live.then_some(1), t));
        for change in recorded.changes(t) {
            manager.apply(change);
        }
        let players = [racer(1, position, forward)];
        let events = if recorded.decides() {
            manager.frame_among_with(t, &players, &[], |_, c| recorded.decide(c, lead).is_some())
        } else {
            manager.frame_among_with(t, &players, &[], |_, _| false)
        };
        for e in events {
            if let Event::Fine { action, entry, .. } = e {
                let (district, serializer) = manager.entry(entry).unwrap();
                if action == Action::RoadblockDeploy {
                    deploys.push((t, district, serializer));
                } else {
                    smashes.push((t, district, serializer));
                }
            }
        }
    }
    eprintln!("deploys {deploys:?}");
    eprintln!("smashes {smashes:?}");
    eprintln!("left {left:?}");
    Some((deploys, smashes, left))
}

fn official(episode: own_deploys::Episode) -> Vec<(f64, usize, usize)> {
    own_deploys::DEPLOYS
        .iter()
        .filter(|d| d.0 == episode)
        .map(|d| (d.2, d.3, d.4 + 1))
        .collect()
}

/// Each deployment is the official one, within a scan of its row; each
/// smash comes just before its official fine row.
fn assert_official(result: &Replayed, official: &[(f64, usize, usize)], smash_rows: &[f64]) {
    let (deploys, smashes, left) = result;
    assert!(left.is_empty(), "not taken: {left:?}");
    assert_eq!(deploys.len(), official.len(), "{deploys:?}");
    for (&(t, district, serializer), &(at, d, s)) in deploys.iter().zip(official) {
        assert_eq!((district, serializer), (d, s), "at {t} (official {at})");
        assert!(
            (t - at).abs() <= 0.6,
            "D{} {s} at {t} (official {at})",
            d + 1
        );
    }
    assert_eq!(smashes.len(), smash_rows.len(), "{smashes:?}");
    for (&(t, ..), &at) in smashes.iter().zip(smash_rows) {
        assert!(t <= at && at - t <= 0.2, "smash at {t} (official row {at})");
    }
}

/// MRO ep3 (Outlaw 02's roadblock escape) with the official decisions as
/// RECORDED INPUT: the 11 official deployments for the racer and the two
/// official smashes (fine rows 2714.269 and 2728.770), no other.
#[test]
fn mro_ep3_deploys_and_smashes_from_the_recorded_decisions() {
    use mro_ep3::{CREATED, OUTCOME};
    let Some(result) = episode(Official {
        episode: own_deploys::Episode::MroEp3,
        file: "mro-ep3.tsv",
        participant: "377",
        created: CREATED,
        // Pursuit-order fixture: cooldown at +278.506 s until the outcome.
        cooldowns: &[(CREATED + 278.506, OUTCOME)],
        outcome: OUTCOME,
        standing: &[],
        until: &standing::MRO_EP3_UNTIL,
    }) else {
        return;
    };
    let official = official(own_deploys::Episode::MroEp3);
    assert_eq!(official.len(), 11);
    assert_official(&result, &official, &[2714.269, 2728.770]);
}

/// Drag ep4 (Outlaw 01's final chase) with the official decisions and the
/// official state-2 rows with no fine on the racer ([`standing`]) as
/// RECORDED INPUT: the 38 official deployments for the racer and the four
/// official smashes (pursuit-order fixture fine rows +729.799, +860.701,
/// +924.403 and +1280.907 s), no other.
#[test]
fn drag_ep4_deploys_and_smashes_from_the_recorded_decisions() {
    /// The mode's creation row 74601 (pursuit-order fixture `created`).
    const CREATED: f64 = 1465.094;
    /// The fixture's cooldown and re-spot steps, the last cooldown until
    /// the outcome (+1365.109 s).
    const COOLDOWNS: [(f64, f64); 6] = [
        (390.796, 392.796),
        (587.100, 591.701),
        (823.202, 824.102),
        (932.304, 939.303),
        (951.506, 957.801),
        (1350.108, 1365.109),
    ];
    let cooldowns = COOLDOWNS.map(|(from, to)| (CREATED + from, CREATED + to));
    let Some(result) = episode(Official {
        episode: own_deploys::Episode::DragEp4,
        file: "drag-ep4.tsv",
        participant: "401",
        created: CREATED,
        cooldowns: &cooldowns,
        outcome: CREATED + 1365.109,
        standing: &standing::DRAG_EP4,
        until: &standing::DRAG_EP4_UNTIL,
    }) else {
        return;
    };
    let official = official(own_deploys::Episode::DragEp4);
    assert_eq!(official.len(), 38);
    let smash_rows = [729.799, 860.701, 924.403, 1280.907].map(|t| CREATED + t);
    assert_official(&result, &official, &smash_rows);
}

/// The world loop's own account ([`recorded::Ledger`]): one tally per
/// pursuit the roadblock frame saw begin, in the order the input is matched
/// by, counted from what was taken, held and released, not from the input.
/// A pursuit that comes before the one the input was written for takes the
/// input's first place, and the tallies show it.
#[test]
fn the_ledger_counts_what_each_pursuit_took() {
    use crate::pursuit::roadblocks::recorded::Tally;
    let input = Pursuit {
        decisions: vec![
            Decision {
                at: 1.0,
                until: 3.0,
                district: 0,
                serializer: 7,
            },
            decision(2.0, 8),
        ],
        standing: vec![
            Standing {
                from: 0.5,
                to: 1.5,
                district: 1,
                serializer: 2,
            },
            Standing {
                from: 9.0,
                to: f64::INFINITY,
                district: 1,
                serializer: 3,
            },
        ],
    };
    let decisions = std::sync::Arc::new(Decisions::new(vec![None, Some(input)]).unwrap());
    let ledger = decisions.ledger();
    let mut recorded = Replay::new(decisions);
    assert!(ledger.tallies().is_empty(), "no pursuit seen yet");
    // The first pursuit has no rows: its tally says so.
    recorded.follow(Some(4), 10.);
    recorded.changes(10.);
    recorded.follow(None, 20.);
    // The second takes the input: one decision taken, held and released,
    // one never offered; one standing row held and released, one not due.
    recorded.follow(Some(5), 30.);
    let candidate = Candidate {
        now: 31.,
        entry: 0,
        district: 0,
        serializer: 7,
        kind: Kind::Smashable,
        racer: 5,
        heat: 10,
        p: 1.,
    };
    assert_eq!(recorded.changes(30.75).len(), 1, "the standing row is held");
    assert!(recorded.decide(&candidate, LEAD).is_some());
    assert_eq!(ledger.tallies()[1].decisions_taken, 1);
    assert!(!ledger.tallies()[1].ended);
    recorded.changes(31.2);
    recorded.changes(33.5);
    let left = recorded.follow(None, 35.);
    assert_eq!(left.len(), 1, "the decision never offered");
    assert_eq!(
        ledger.tallies(),
        [
            Tally {
                pursuit: 0,
                racer: 4,
                recorded: false,
                ended: true,
                ..Tally::default()
            },
            Tally {
                pursuit: 1,
                racer: 5,
                recorded: true,
                ended: true,
                decisions: 2,
                decisions_taken: 1,
                decisions_left: 1,
                decisions_held: 1,
                decisions_released: 1,
                standing: 2,
                standing_held: 1,
                standing_released: 1,
            },
        ]
    );
}
