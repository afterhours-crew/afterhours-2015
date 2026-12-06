// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The plb's road query on the official episodes' racer poses (police-r13
//! wrongway trace): the installed road network's sample at the racer's car,
//! with the plb's road configuration, against the official WrongWayDriving
//! fines. Gated on the installation (`AFTERHOURS_GAME_DIR`) and the
//! grounding pose files (`AFTERHOURS_POLICE_POSES`, `pursuit-poses-v1`
//! TSVs extracted from the official captures, research
//! `grounding/police/poses`).
use super::tests::road;
use nfs_world::scoring::road as query;
use std::path::PathBuf;

/// One racer chassis report of an official episode, at its capture time.
#[derive(Clone, Copy, Debug)]
pub(super) struct Report {
    pub t_ms: i64,
    pub position: [f32; 3],
    pub quaternion: [f32; 4],
    pub velocity: [f32; 3],
}

/// The episode's illegalactivityplb windows (s) and its racer's client
/// reports in receipt order, one per revision (a repeated or older
/// revision is dropped, as the host drops it).
pub(super) struct Episode {
    pub plbs: Vec<(f64, f64)>,
    pub reports: Vec<Report>,
}

pub(super) fn poses_dir() -> Option<PathBuf> {
    std::env::var_os("AFTERHOURS_POLICE_POSES").map(PathBuf::from)
}

pub(super) fn episode(dir: &std::path::Path, name: &str) -> Episode {
    let text = std::fs::read_to_string(dir.join(format!("{name}.tsv"))).unwrap();
    let mut plbs = Vec::new();
    let mut rows: Vec<(i64, i64, Report)> = Vec::new();
    for line in text.lines() {
        if let Some(meta) = line.strip_prefix("# {") {
            let meta: serde_json::Value = serde_json::from_str(&format!("{{{meta}")).unwrap();
            for plb in meta["plbs"].as_array().unwrap() {
                plbs.push((
                    plb["created"].as_f64().unwrap(),
                    plb["deleted"].as_f64().unwrap(),
                ));
            }
            continue;
        }
        if line.starts_with('#') || line.starts_with("t_ms") {
            continue;
        }
        let c: Vec<&str> = line.split('\t').collect();
        if c[3] != "client" || c[5] != "racer" {
            continue;
        }
        let f = |i: usize| c[i].parse::<f32>().unwrap();
        rows.push((
            c[0].parse().unwrap(),
            c[8].parse().unwrap(),
            Report {
                t_ms: c[0].parse().unwrap(),
                position: [f(10), f(11), f(12)],
                quaternion: [f(13), f(14), f(15), f(16)],
                velocity: [f(17), f(18), f(19)],
            },
        ));
    }
    rows.sort_by_key(|(t, rev, _)| (*t, *rev));
    let mut reports = Vec::new();
    let mut last = i64::MIN;
    for (_, rev, report) in rows {
        if rev <= last {
            continue;
        }
        last = rev;
        reports.push(report);
    }
    Episode { plbs, reports }
}

/// The newest report received at or before `at_ms` (`Players::physics_at`).
pub(super) fn latest(reports: &[Report], at_ms: f64) -> Option<usize> {
    reports.iter().rposition(|r| r.t_ms as f64 <= at_ms)
}

/// The plb's road query (its installed configuration and the 70 mph
/// override, a fresh query per plb) ticked every 50 ms world tick on the
/// newest report's position, velocity and orientation, as the pursuit lane
/// samples the racer (`racer_road_sample`): the WrongWayDriving begins.
fn wrong_way_begins(
    episode: &Episode,
    network: &nfs_world::scoring::road_network::Network,
) -> Vec<f64> {
    let config = road();
    let mut begins = Vec::new();
    for &(created, deleted) in &episode.plbs {
        let mut node = query::Node::from_state(
            config.configuration,
            query::Snapshot {
                last_speeding_time: 0.0,
                last_not_speeding_time: 0.0,
                speeding_duration: 0.0,
                excessive_duration: 0.0,
                not_speeding_duration: 0.0,
                wrong_way_distance: 0.0,
                speed_limit: 0.0,
                wrong_way: false,
                immediate_speeding_check: false,
            },
            false,
        )
        .unwrap();
        let mut ms = (created * 20.0).ceil() as i64 * 50;
        let mut last: Option<f64> = None;
        while (ms as f64) < deleted * 1000.0 {
            let now = ms as f64 / 1000.0;
            ms += 50;
            let Some(i) = latest(&episode.reports, now * 1000.0) else {
                continue;
            };
            let r = episode.reports[i];
            let [side, _, forward] =
                nfs_world::replication::vehicle::orientation::basis_from_quaternion(r.quaternion)
                    .unwrap();
            let sample = network
                .sample(
                    r.position,
                    r.velocity,
                    nfs_world::scoring::road_network::Heading { side, forward },
                )
                .unwrap()
                .map(|s| query::Sample {
                    speed_limit_override: Some(config.speed_limit_override),
                    ..s
                });
            let elapsed = last.map_or(0.0, |t| (now - t) as f32);
            last = Some(now);
            for (id, _) in node
                .tick(query::Frame { now, elapsed }, sample)
                .unwrap_or_default()
            {
                if id == query::WRONG_WAY_BEGIN {
                    begins.push(now);
                }
            }
        }
    }
    begins
}

/// Drag ep2 (pursuit-order-drag-ep2-escape, created 823.681): the one
/// official WrongWayDriving at 890.982 (+67.301) begins on our sample too,
/// and the begin near 920.65 (+97.0) the old sampler raised (the lane chord
/// on two-way lane 628, its wrong-way distance 74.98 m) does not: the
/// native lane query takes the Bézier point (police-r13 wrongway trace,
/// 129-fine fit 122 -> 127).
#[test]
fn drag_ep2_wrong_way_begins_once_where_the_official_one_does() {
    let (Some(game), Some(poses)) = (nfs_content::installed_fixture::game_dir(), poses_dir())
    else {
        return;
    };
    let mut index =
        nfs_content::assets::AssetIndex::open(&game, &nfs_content::Options::default()).unwrap();
    let network = index.road_network().unwrap();
    let episode = episode(&poses, "drag-ep2");
    let begins = wrong_way_begins(&episode, &network);
    eprintln!("drag-ep2 WrongWay begins: {begins:?}");
    assert!(
        begins
            .iter()
            .any(|t| (890.982 - t) >= -0.1 && (890.982 - t) <= 0.5),
        "{begins:?}"
    );
    assert!(
        !begins.iter().any(|t| (919.5..921.5).contains(t)),
        "{begins:?}"
    );
}
