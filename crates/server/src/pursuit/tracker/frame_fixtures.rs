// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The plb's road query and drift chain on the official host's update
//! walks (lane-frame, research note "Pursuit specification" §11.48), for
//! the story cases' pursuit episodes, against every official Speeding,
//! ExcessiveSpeeding, ObeyingSpeedLimit, WrongWayDriving and Hooning fine
//! outside the cooldowns.
//!
//! CONSTRUCTED from the capture's rows (§11.48; derived, not recorded: the
//! rows hold the sends and relays, not the frames or L): the official host
//! frames, three per interval between two of the host's send rows
//! (`src=host`), evenly spaced, the last the later send's own, and on at
//! 1/30 s past the first and last send row; L, the racer's uplink and
//! downlink together, a percentile fit to the host's relays of the racer's
//! samples (lane-chases §11.43). A
//! racer sample is first read by the first frame at or after its capture
//! time + L (the refplay's delivery rule, `Poses::racer_frames`).
//!
//! TRACED, the server's walk (`net::players::scoring::walk_road`,
//! `walk_drifting`): each frame reads the newest sample's velocity and the
//! keyframed pose a walk behind (the sample the frame before read, stepped
//! from the one read on the frame before its first reading), with the
//! walk's delta f32(1/30) ([`Tracker::drive`] with [`WALK_SECONDS`]). The
//! mode is created at the official creation (its official reason, a client
//! input, is not replayed here). Gated on the installation, the grounding
//! poses (`AFTERHOURS_POLICE_POSES`) and the research fixtures
//! (`AFTERHOURS_POLICE_FIXTURES`).
use super::chase_fixtures::{racer_revisions, send_rows};
use super::official_fixtures::{Report, episode, poses_dir};
use super::*;
use crate::pursuit::tests::rules;
use nfs_world::replication::vehicle::orientation;
use nfs_world::scoring::road_network::{Heading, Network};

const WALK_MS: f64 = 1000.0 / 30.0;
const ACTIONS: [u64; 5] = [9, 10, 11, 12, 17];

/// The official host frames of a window (ms, capture timeline).
fn host_frames(sends: &[i64], from_ms: f64, to_ms: f64) -> Vec<f64> {
    let mut frames = Vec::new();
    for w in sends.windows(2) {
        let (a, b) = (w[0] as f64, w[1] as f64);
        if b < from_ms || a > to_ms {
            continue;
        }
        let n = ((b - a) / WALK_MS).round().max(1.0);
        for k in 1..=n as i64 {
            frames.push(a + (b - a) * k as f64 / n);
        }
    }
    while frames.first().is_some_and(|&f| f > from_ms) {
        frames.insert(0, frames[0] - WALK_MS);
    }
    while frames.last().is_some_and(|&f| f < to_ms) {
        frames.push(frames[frames.len() - 1] + WALK_MS);
    }
    frames
}

/// L (ms) from the racer's relays inside `[from, to]` ms: the 1st
/// percentile of the upper bounds against the 99th of the lower.
fn relay_lag(dir: &std::path::Path, name: &str, from_ms: f64, to_ms: f64) -> f64 {
    let (client, relays) = racer_revisions(dir, name);
    let (mut upper, mut lower) = (Vec::new(), Vec::new());
    for &(s, rev) in &relays {
        if (s as f64) < from_ms || (s as f64) > to_ms {
            continue;
        }
        let Ok(i) = client.binary_search_by_key(&rev, |&(_, r)| r) else {
            continue;
        };
        upper.push(s - client[i].0);
        if let Some(&(t, _)) = client.get(i + 1) {
            lower.push(s - t);
        }
    }
    upper.sort_unstable();
    lower.sort_unstable();
    (upper[upper.len() / 100] as f64 + lower[lower.len() * 99 / 100] as f64) / 2.0
}

/// What one walk reads: its time, the newest sample and the pose buffer's
/// `(sample, stepped from)`.
struct View {
    at: f64,
    newest: usize,
    pose: Option<(usize, Option<usize>)>,
}

/// The walks' views when report `i` is first readable at `arrival[i]`
/// (non-decreasing).
fn views(frames: &[f64], arrival: &[f64]) -> Vec<View> {
    let mut newest: Vec<Option<usize>> = Vec::with_capacity(frames.len());
    let mut first: std::collections::BTreeMap<usize, usize> = Default::default();
    let mut out = Vec::new();
    let (mut hi, mut next) = (None, 0);
    for (j, &f) in frames.iter().enumerate() {
        while next < arrival.len() && arrival[next] <= f {
            hi = Some(next);
            next += 1;
        }
        newest.push(hi);
        let Some(n) = hi else {
            continue;
        };
        first.entry(n).or_insert(j);
        let pose = j.checked_sub(1).and_then(|p| newest[p]).map(|p| {
            let from = first[&p].checked_sub(1).and_then(|q| newest[q]);
            (p, from)
        });
        out.push(View {
            at: f,
            newest: n,
            pose,
        });
    }
    out
}

/// The plb's fines on the walks `(walk time s, action)`: its cop seen from
/// the plb's creation, the mode created at `mode`.
fn fines(
    network: &Network,
    reports: &[Report],
    views: &[View],
    plb: f64,
    mode: f64,
) -> Vec<(f64, Action)> {
    let mut tracker = Tracker::new(rules(), super::tests::road());
    let mut out = Vec::new();
    for v in views {
        let at = v.at / 1000.0;
        if at < plb {
            continue;
        }
        tracker.sighting(at, 1);
        if at >= mode && !tracker.in_pursuit() {
            tracker.offence(at, Action::CopSmash, 0);
        }
        let r = &reports[v.newest];
        let (position, quaternion) = match v.pose {
            Some((p, from)) => (
                reports[p].position,
                from.map_or(reports[p].quaternion, |f| {
                    orientation::keyframe_step(reports[f].quaternion, reports[p].quaternion)
                }),
            ),
            None => (r.position, r.quaternion),
        };
        let Ok([side, up, forward]) = orientation::basis_from_quaternion(quaternion) else {
            continue;
        };
        let world = World {
            speed_mps: r.velocity.iter().map(|x| x * x).sum::<f32>().sqrt(),
            road: network
                .sample(position, r.velocity, Heading { side, forward })
                .unwrap(),
            racing: false,
        };
        let mut events = tracker.drive(at, WALK_SECONDS, &world);
        events
            .extend(tracker.drift_walk(at, is_drifting([side, up, forward, position], r.velocity)));
        for e in events {
            if let Event::Fine { action, .. } = e {
                out.push((at, action));
            }
        }
    }
    out
}

struct Official {
    created: f64,
    end: f64,
    cooldowns: Vec<(f64, f64)>,
    fines: Vec<(f64, u64)>,
}

fn official(dir: &std::path::Path, fixture: &str) -> Official {
    let text = std::fs::read_to_string(dir.join(format!("pursuit-order-{fixture}.json"))).unwrap();
    let d: serde_json::Value = serde_json::from_str(&text).unwrap();
    let created = d["created"].as_f64().unwrap();
    let steps = d["host_steps"].as_array().unwrap();
    let at = |s: &serde_json::Value| created + s["t"].as_f64().unwrap();
    let fines = steps
        .iter()
        .filter(|s| s["kind"] == "fine" && ACTIONS.contains(&s["action"].as_u64().unwrap()))
        .map(|s| (at(s), s["action"].as_u64().unwrap()))
        .collect();
    let end = steps
        .iter()
        .find(|s| s["kind"] == "outcome")
        .map(at)
        .unwrap_or_else(|| steps.iter().map(at).fold(created, f64::max));
    let cooldowns = d["summary"]["cooldowns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                created + c["start"].as_f64().unwrap(),
                c["end"].as_f64().map_or(end, |e| created + e),
            )
        })
        .collect();
    Official {
        created,
        end,
        cooldowns,
        fines,
    }
}

type Rows = Vec<(u64, f64)>;

/// Official rows (action, offset from the creation) the walks miss, and
/// ours no official row takes: an official row F takes the nearest
/// prediction P with -0.1 <= F - P <= 0.5 (the host sends every 100 ms).
fn compare(pred: &[(f64, Action)], off: &Official, plb: (f64, f64)) -> (Rows, Rows) {
    let (mut missed, mut extra) = (Vec::new(), Vec::new());
    for act in ACTIONS {
        let mut ours: Vec<f64> = pred
            .iter()
            .filter(|(p, a)| {
                *a as u64 == act
                    && *p >= off.created
                    && *p < off.end
                    && !off.cooldowns.iter().any(|&(x, y)| x <= *p && *p < y)
            })
            .map(|(p, _)| *p)
            .collect();
        for &(f, a) in &off.fines {
            if a != act || f < plb.0 || f > plb.1 + 0.6 {
                continue;
            }
            let best = ours
                .iter()
                .enumerate()
                .filter(|&(_, &p)| (-0.1..=0.5).contains(&(f - p)))
                .min_by(|a, b| (f - a.1).abs().total_cmp(&(f - b.1).abs()))
                .map(|(i, _)| i);
            match best {
                Some(i) => {
                    ours.remove(i);
                }
                None => missed.push((act, f - off.created)),
            }
        }
        extra.extend(ours.iter().map(|p| (act, p - off.created)));
    }
    (missed, extra)
}

/// One episode's missed and extra rows on the official frames, with the
/// host receipts `(capture t_ms, receipt ms)` of `receipts` supplied in
/// place of capture time + L.
fn episode_rows(
    network: &Network,
    dirs: (&std::path::Path, &std::path::Path),
    name: &str,
    fixture: &str,
    receipts: &[(i64, f64)],
) -> (Rows, Rows) {
    let (poses, fixtures) = dirs;
    let ep = episode(poses, name);
    let off = official(fixtures, fixture);
    let sends = send_rows(poses, name);
    let (mut missed, mut extra) = (Vec::new(), Vec::new());
    for &(c, d) in &ep.plbs {
        if d < off.created || c > off.end {
            continue;
        }
        let lag = relay_lag(poses, name, c * 1000.0, d * 1000.0);
        let frames = host_frames(&sends, c * 1000.0, d * 1000.0);
        let arrival: Vec<f64> = ep
            .reports
            .iter()
            .map(|r| {
                receipts
                    .iter()
                    .find(|&&(t, _)| t == r.t_ms)
                    .map_or(r.t_ms as f64 + lag, |&(_, at)| at)
            })
            .collect();
        let pred = fines(
            network,
            &ep.reports,
            &views(&frames, &arrival),
            c,
            off.created,
        );
        let (m, e) = compare(&pred, &off, (c, d));
        eprintln!("{name} plb {c:.3} L {lag} receipts {receipts:?}: missed {m:?} extra {e:?}");
        missed.extend(m);
        extra.extend(e);
    }
    (missed, extra)
}

fn near(rows: &Rows, act: u64, t: f64) -> bool {
    rows.iter().any(|&(a, f)| a == act && (f - t).abs() < 0.05)
}

const EPISODES: [(&str, &str); 6] = [
    ("drag-ep2", "drag-ep2-escape"),
    ("drag-ep3", "drag-ep3-busted"),
    ("drag-ep4", "drag-ep4-escape"),
    ("mro-ep3", "mro-ep3-roadblocks"),
    ("e1026-ep3", "e1026-ep3-escape"),
    ("e1026-ep4", "e1026-ep4-surrender"),
];

/// The lane-frame target rows on the official frames (§11.48): drag ep2's
/// extra WrongWay at +44.6 is gone and its one official WrongWay (+67.301)
/// comes; MRO ep3's drift Hooning +179.702 and +181.704 come with no extra
/// at +178.35 and its ObeyingSpeedLimit +273.009 comes; drag ep4's WrongWay
/// +878.003 and ObeyingSpeedLimit +1,154.704 come. The other differences
/// are printed (§11.48 records them).
// Spec: PUR-OFF-DRIFT-002 (partly: runs only with the installed game, the grounding poses and the research fixtures present (it returns at once without them); compares with the official Hooning rows of drag ep2 and MRO ep3 within a time window.)
// Spec: PUR-OFF-SPD-006 (partly: runs only with the installed game, the grounding poses and the research fixtures present (it returns at once without them); compares with the official rows of drag ep2 within a time window, not the update count.)
// Spec: PUR-OFF-SPD-007 (partly: runs only with the installed game, the grounding poses and the research fixtures present (it returns at once without them); compares with the official rows of drag ep2 within a time window, not the update count.)
// Spec: PUR-OFF-WW-004 (partly: runs only with the installed game, the grounding poses and the research fixtures present (it returns at once without them); compares with the official rows (drag ep2's one WrongWay and no other) within a time window.)
#[test]
fn the_plb_queries_on_the_official_host_frames() {
    let (Some(game), Some(poses), Some(fixtures)) = (
        nfs_content::installed_fixture::game_dir(),
        poses_dir(),
        std::env::var_os("AFTERHOURS_POLICE_FIXTURES").map(std::path::PathBuf::from),
    ) else {
        return;
    };
    let mut index =
        nfs_content::assets::AssetIndex::open(&game, &nfs_content::Options::default()).unwrap();
    let network = index.road_network().unwrap();
    for (name, fixture) in EPISODES {
        let (missed, extra) = episode_rows(&network, (&poses, &fixtures), name, fixture, &[]);
        match name {
            "drag-ep2" => assert!(missed.is_empty() && extra.is_empty(), "{name}"),
            "mro-ep3" => {
                assert!(!near(&missed, 17, 179.702), "{name}");
                assert!(!near(&missed, 17, 181.704), "{name}");
                assert!(
                    !extra
                        .iter()
                        .any(|&(a, f)| a == 17 && (178.0..178.7).contains(&f)),
                    "{name}"
                );
                assert!(!near(&missed, 11, 273.009), "{name}");
            }
            "drag-ep4" => {
                assert!(!near(&missed, 12, 878.003), "{name}");
                assert!(!near(&missed, 11, 1154.704), "{name}");
            }
            _ => {}
        }
    }
}

/// Drag ep3's WrongWay +79.800 (the busted case, §11.48 INPUT-LIMITED):
/// the wrong-way state survives a 30 m right-way span only if the racer's
/// revision 382121 (capture 1,240.669 s) was first read on the host frame
/// 1,240.785, not 1,240.752: its capture time + L (83 ms) is that frame's
/// time to the millisecond, and the host's relays bound its receipt only
/// to (1,240.686, 1,240.785] (send 1,240.686 relayed 382119, send
/// 1,240.785 relayed 382121), so no capture holds which. With that receipt
/// supplied at 1,240.785 the walks raise the official +79.800 and nothing
/// else changes; with capture time + L they end the state and miss it.
#[test]
fn drag_ep3s_wrong_way_at_79_8_turns_on_one_receipt_the_relays_bound() {
    let (Some(game), Some(poses), Some(fixtures)) = (
        nfs_content::installed_fixture::game_dir(),
        poses_dir(),
        std::env::var_os("AFTERHOURS_POLICE_FIXTURES").map(std::path::PathBuf::from),
    ) else {
        return;
    };
    let mut index =
        nfs_content::assets::AssetIndex::open(&game, &nfs_content::Options::default()).unwrap();
    let network = index.road_network().unwrap();
    let dirs = (poses.as_path(), fixtures.as_path());
    let (missed, _) = episode_rows(&network, dirs, "drag-ep3", "drag-ep3-busted", &[]);
    assert!(near(&missed, 12, 79.8), "{missed:?}");
    let (missed, extra) = episode_rows(
        &network,
        dirs,
        "drag-ep3",
        "drag-ep3-busted",
        &[(1_240_669, 1_240_785.0)],
    );
    assert!(missed.is_empty(), "{missed:?}");
    // The creation's own Speeding one frame after the official creation
    // row (the plb's first walk is the frame of its send row here, not the
    // sighting's): the only other row, with or without the receipt.
    assert_eq!(extra.len(), 1, "{extra:?}");
}

/// Outlaw 01 stage: between these relays both possible arrival walks for
/// revision 392287 preserve the recorded client motion and the host's
/// published revisions. The later one keeps the wrong-way episode alive
/// long enough for the fine at +115.394.
#[test]
fn drag_stage_wrong_way_repeat_depends_on_when_the_racer_report_arrives() {
    let (Some(game), Some(poses), Some(fixtures)) = (
        nfs_content::installed_fixture::game_dir(),
        poses_dir(),
        std::env::var_os("AFTERHOURS_POLICE_FIXTURES").map(std::path::PathBuf::from),
    ) else {
        return;
    };
    let mut index =
        nfs_content::assets::AssetIndex::open(&game, &nfs_content::Options::default()).unwrap();
    let network = index.road_network().unwrap();
    let name = "drag-ep4";
    let (client, relays) = racer_revisions(&poses, name);
    let send = 1_579_530;
    assert!(client.contains(&(send, 392287)));
    let (earlier, later) = (1_579_587, 1_579_688);
    assert!(
        relays
            .windows(2)
            .any(|p| p == [(earlier, 392284), (later, 392289)])
    );
    let frames = host_frames(&[earlier, later], later as f64, later as f64);
    assert_eq!(frames.len(), 3);
    let dirs = (poses.as_path(), fixtures.as_path());
    let fixture = "drag-ep4-escape";
    let (mut missed, extra) = episode_rows(&network, dirs, name, fixture, &[(send, frames[0])]);
    assert!(near(&missed, 12, 115.394), "{missed:?}");
    missed.retain(|&(action, t)| !(action == 12 && (t - 115.394).abs() < 0.001));
    let alternative = episode_rows(&network, dirs, name, fixture, &[(send, frames[1])]);
    assert_eq!(alternative, (missed, extra));
}
