// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The traced lost sight and re-spot (module docs) from each official
//! episode's creation: the host runs every update itself, on the client's
//! visibility reports (pursuit-order fixture), the host's TargetVisibility
//! method 0 and 1 calls, the CopMap's joins and the roadblock states
//! (research `tools/conformance/pursuit_sight.py`, `pursuit-sight-v1`), and
//! the host's view of the official poses (`pursuit-poses-v1`: its own
//! samples, and the client's one relay latency later). Gated on the
//! grounding pose files (`AFTERHOURS_POLICE_POSES`) and the conformance
//! fixtures (`AFTERHOURS_POLICE_FIXTURES`).
//!
//! Frames: a 1/30 s grid (CONSTRUCTED: the official host's frame times are
//! not in the capture), with none inside a host stall (a gap of more than
//! 0.3 s between the host's motion rows: MRO ep3 274.41-275.41, drag ep4
//! 1088.50-1089.52) and one at the stall's end, whose frame time then
//! carries the whole gap (the escape update's `dt`).
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
struct Sample {
    t: f64,
    position: [f32; 3],
    quaternion: [f32; 4],
    velocity: [f32; 3],
}

struct Poses {
    racer: u16,
    tracks: BTreeMap<u16, Vec<Sample>>,
    stalls: Vec<(f64, f64)>,
}

/// The host's view of every participant: its own samples (not handoff),
/// and the client's one capture relay latency later (README of the poses).
fn poses(path: &Path) -> Poses {
    let text = std::fs::read_to_string(path).unwrap();
    let (mut racer, mut latency) = (0, 0.0);
    let mut tracks: BTreeMap<u16, Vec<Sample>> = BTreeMap::new();
    let mut host_rows = Vec::new();
    for line in text.lines() {
        if let Some(meta) = line.strip_prefix("# {") {
            let meta: serde_json::Value = serde_json::from_str(&format!("{{{meta}")).unwrap();
            racer = meta["racer"]["participant"].as_u64().unwrap() as u16;
            latency = meta["relay_latency_ms_capture"]["median"].as_f64().unwrap() / 1000.0;
            continue;
        }
        if line.starts_with('#') || line.starts_with("t_ms") {
            continue;
        }
        let c: Vec<&str> = line.split('\t').collect();
        let f = |i: usize| c[i].parse::<f32>().unwrap();
        let mut t = c[1].parse::<f64>().unwrap() / 1000.0;
        if c[3] == "host" {
            host_rows.push(t);
            if c[4] == "handoff" {
                continue;
            }
        } else {
            t += latency;
        }
        tracks
            .entry(c[6].parse().unwrap())
            .or_default()
            .push(Sample {
                t,
                position: [f(10), f(11), f(12)],
                quaternion: [f(13), f(14), f(15), f(16)],
                velocity: [f(17), f(18), f(19)],
            });
    }
    for samples in tracks.values_mut() {
        samples.sort_by(|a, b| a.t.total_cmp(&b.t));
    }
    host_rows.sort_by(f64::total_cmp);
    let stalls = host_rows
        .windows(2)
        .filter(|w| w[1] - w[0] > 0.3)
        .map(|w| (w[0], w[1]))
        .collect();
    Poses {
        racer,
        tracks,
        stalls,
    }
}

fn newest(samples: &[Sample], t: f64) -> Option<Sample> {
    let n = samples.partition_point(|s| s.t <= t);
    n.checked_sub(1).map(|n| samples[n])
}

struct Official {
    activated: f64,
    /// `(t, method, participant)`, the null reference as 0.
    reports: Vec<(f64, u64, u16)>,
    steps: Vec<(f64, String)>,
}

fn official(path: &Path) -> Official {
    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let reports = doc["client_inputs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["kind"] == "visibility")
        .map(|s| {
            (
                s["t"].as_f64().unwrap(),
                s["method"].as_u64().unwrap(),
                s["ids"][0].as_u64().unwrap_or(0) as u16,
            )
        })
        .collect();
    let steps = doc["host_steps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| ["cooldown", "respot", "outcome"].contains(&s["kind"].as_str().unwrap()))
        .map(|s| {
            (
                s["t"].as_f64().unwrap(),
                s["kind"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    Official {
        activated: doc["summary"]["activation_after"].as_f64().unwrap(),
        reports,
        steps,
    }
}

/// A roadblock state call: `(t, (district, selector), state, blocking,
/// centre)`.
type RoadblockState = (f64, (u64, u64), u64, bool, [f32; 3]);

struct Sight {
    listed: Vec<(f64, u64, u16)>,
    copmap: Vec<(f64, BTreeSet<u16>)>,
    roadblocks: Vec<RoadblockState>,
}

fn sight(path: &Path) -> Sight {
    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let rows = |k: &str| doc[k].as_array().unwrap().clone();
    let u = |v: &serde_json::Value| v.as_u64().unwrap();
    Sight {
        listed: rows("listed")
            .iter()
            .map(|r| (r[0].as_f64().unwrap(), u(&r[1]), u(&r[2]) as u16))
            .collect(),
        copmap: rows("copmap")
            .iter()
            .map(|r| {
                (
                    r[0].as_f64().unwrap(),
                    r[1].as_array()
                        .unwrap()
                        .iter()
                        .map(|p| u(p) as u16)
                        .collect(),
                )
            })
            .collect(),
        roadblocks: rows("roadblocks")
            .iter()
            .map(|r| {
                let c = r[5].as_array().unwrap();
                (
                    r[0].as_f64().unwrap(),
                    (u(&r[1]), u(&r[2])),
                    u(&r[3]),
                    ["Static", "SuperStatic", "Staggered"].contains(&r[4].as_str().unwrap()),
                    [0, 1, 2].map(|i| c[i].as_f64().unwrap() as f32),
                )
            })
            .collect(),
    }
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).powi(2))
        .sum::<f32>()
        .sqrt()
}

/// The up axis' y of a unit quaternion (the basis' row 1).
fn up_y(q: [f32; 4]) -> f32 {
    1.0 - 2.0 * (q[0] * q[0] + q[2] * q[2])
}

/// Run one episode from its creation; ours `(t, kind)` for every cooldown
/// and re-spot the host decides before `end`.
fn episode(poses: &Poses, official: &Official, sight: &Sight, end: f64) -> Vec<(f64, String)> {
    let range = HeatRange {
        minimum: 5,
        maximum: 7,
    };
    // An instance heat range starts active at its longest evade time, so the
    // machine's own outcome never comes before an official one.
    let (pursuit, _) = Pursuit::create(rules(), 0.0, range, &[], None).unwrap();
    let mut host = Host::new(pursuit, timings()).unwrap();
    let mut chasing: BTreeSet<u16> = sight.copmap[0].1.clone();
    chasing.remove(&poses.racer);
    for &cop in &chasing {
        host.list(cop).unwrap();
    }
    let mut prev_map = sight.copmap[0].1.clone();
    let below = nfs_world::crt_math::cosf(f32::from_bits(CRASH_ANGLE));
    let mut grid: Vec<f64> = (1..)
        .map(|k| f64::from(k) / 30.0)
        .take_while(|t| *t <= end)
        .filter(|t| !poses.stalls.iter().any(|(a, b)| a < t && t < b))
        .collect();
    grid.extend(
        poses
            .stalls
            .iter()
            .map(|s| s.1)
            .filter(|t| *t > 0.0 && *t < end),
    );
    grid.sort_by(f64::total_cmp);
    let (mut r, mut l, mut c, mut b) = (0, 0, 1, 0);
    let mut deployed: BTreeMap<(u64, u64), (bool, [f32; 3])> = BTreeMap::new();
    let mut ours = Vec::new();
    for now in grid {
        let mut reports = Vec::new();
        while r < official.reports.len() && official.reports[r].0 <= now {
            let (t, method, cop) = official.reports[r];
            let t = t.max(host.pursuit().now);
            match method {
                2 => reports.push((t, Report::CopSees(cop))),
                3 => reports.push((t, Report::CopLost(cop))),
                4 => reports.push((t, Report::Spotter((cop != 0).then_some(cop)))),
                _ => {}
            }
            r += 1;
        }
        while l < sight.listed.len() && sight.listed[l].0 <= now {
            let (t, method, cop) = sight.listed[l];
            if method == 0 {
                host.list(cop).unwrap();
            } else {
                host.report(t.max(host.pursuit().now), Report::CopRemoved(cop))
                    .unwrap();
                chasing.remove(&cop);
            }
            l += 1;
        }
        // The official CopMap's joins while ours is active (a cooldown's
        // empty map and the re-spot's are ours to decide).
        while c < sight.copmap.len() && sight.copmap[c].0 <= now {
            let map = &sight.copmap[c].1;
            if host.pursuit().state() == State::Active {
                for &cop in map.difference(&prev_map) {
                    if cop != poses.racer {
                        host.list(cop).unwrap();
                        chasing.insert(cop);
                    }
                }
            }
            prev_map = map.clone();
            c += 1;
        }
        while b < sight.roadblocks.len() && sight.roadblocks[b].0 <= now {
            let (_, key, state, blocking, centre) = sight.roadblocks[b];
            if matches!(state, 2 | 3) {
                deployed.insert(key, (blocking, centre));
            } else {
                deployed.remove(&key);
            }
            b += 1;
        }
        if host.pursuit().state() == State::Spotted && now >= official.activated {
            host.pursuit_mut()
                .activate(now, Activation::NoSurrender)
                .unwrap();
        }
        let racer = newest(&poses.tracks[&poses.racer], now);
        if let Some(racer) = racer {
            let speed = racer.velocity.iter().map(|v| v * v).sum::<f32>().sqrt();
            let mut distances = BTreeMap::new();
            let mut upside_down = BTreeSet::new();
            for (&p, samples) in &poses.tracks {
                if p == poses.racer {
                    continue;
                }
                if let Some(s) = newest(samples, now) {
                    distances.insert(p, distance(s.position, racer.position));
                    if up_y(s.quaternion) < below {
                        upside_down.insert(p);
                    }
                }
            }
            host.set_geometry(speed, distances);
            host.set_upside_down(upside_down);
            host.set_roadblock_distance(
                deployed
                    .values()
                    .filter(|(blocking, _)| *blocking)
                    .map(|(_, centre)| distance(*centre, racer.position))
                    .reduce(f32::min),
            );
        }
        host.set_chasing(&chasing);
        let frame = host.frame(now, &reports).unwrap();
        for (_, output) in frame.outputs {
            match output {
                Output::CooldownStarted { .. } => {
                    ours.push((now, "cooldown".to_owned()));
                    chasing.clear();
                }
                Output::CooldownAborted => {
                    ours.push((now, "respot".to_owned()));
                    chasing = host.seeing().clone();
                }
                _ => {}
            }
        }
    }
    ours
}

fn dirs() -> Option<(PathBuf, PathBuf)> {
    Some((
        std::env::var_os("AFTERHOURS_POLICE_POSES").map(PathBuf::from)?,
        std::env::var_os("AFTERHOURS_POLICE_FIXTURES").map(PathBuf::from)?,
    ))
}

/// Every official cooldown and re-spot of the five episodes with poses
/// and a decoded timeline, and no other, comes 0-0.35 s after ours (the
/// client's report reaches the host and the host's row the capture a
/// network trip later: ours is the host's decision): drag ep2 (2), drag
/// ep3 (8), drag ep4 (11), MRO ep3 (1, after the host's 1 s stall at
/// 274.41-275.41, which applies the method 3 of 274.853 at the stall's end
/// and takes the whole second off the hidden time in that frame) and MRO
/// ep2 (none). Before (police-r13) the cooldowns came from the reports
/// alone, MRO ep3's 4.6 s early in the story run.
// Spec: PUR-ESC-012
// Spec: PUR-ESC-017 (partly: the hidden time after the frame (2.999 s) is not asserted by any test.)
#[test]
fn the_traced_lost_sight_follows_every_official_cooldown_and_respot() {
    let Some((pose_dir, fixtures)) = dirs() else {
        return;
    };
    let mut checked = 0;
    for (name, order) in [
        ("drag-ep2", "pursuit-order-drag-ep2-escape"),
        ("drag-ep3", "pursuit-order-drag-ep3-busted"),
        ("drag-ep4", "pursuit-order-drag-ep4-escape"),
        ("mro-ep2", "pursuit-order-mro-ep2-busted"),
        ("mro-ep3", "pursuit-order-mro-ep3-roadblocks"),
    ] {
        let poses = poses(&pose_dir.join(format!("{name}.tsv")));
        let official = official(&fixtures.join(format!("{order}.json")));
        let sight = sight(&fixtures.join(format!("pursuit-sight-{name}.json")));
        let ended = official
            .steps
            .iter()
            .find(|s| s.1 == "outcome")
            .map(|s| s.0)
            .unwrap();
        let ours = episode(&poses, &official, &sight, ended);
        let wanted: Vec<&(f64, String)> =
            official.steps.iter().filter(|s| s.1 != "outcome").collect();
        eprintln!("{name}: ours {ours:?}");
        assert_eq!(
            ours.len(),
            wanted.len(),
            "{name}: ours {ours:?}, official {wanted:?}"
        );
        for ((t, kind), (official, wanted)) in ours.iter().zip(wanted.iter().map(|s| (s.0, &s.1))) {
            assert_eq!(kind, wanted, "{name} {official}");
            assert!(
                (0.0..=0.35).contains(&(official - t)),
                "{name} {kind}: ours {t}, official {official}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 23);
}
