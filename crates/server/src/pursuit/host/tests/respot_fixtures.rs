// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The traced re-spot (module docs) on the official episodes: each official
//! cooldown is started at its official time, the client's TargetVisibility
//! reports are replayed at their official times, and every 50 ms world
//! tick gives the host the racer's speed and the cops' distances from the
//! official poses (racer and cops, `pursuit-poses-v1`, the newest sample
//! at or before the tick). Gated on the grounding pose files
//! (`AFTERHOURS_POLICE_POSES`) and the conformance fixtures
//! (`AFTERHOURS_POLICE_FIXTURES`).
use super::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

struct Sample {
    t: f64,
    position: [f32; 3],
    velocity: [f32; 3],
}

/// Every sample of `participant` in the pose file, times relative to the
/// mode's creation, in time order.
fn tracks(path: &Path) -> (u16, BTreeMap<u16, Vec<Sample>>) {
    let text = std::fs::read_to_string(path).unwrap();
    let mut created = 0.0;
    let mut racer = 0;
    let mut tracks: BTreeMap<u16, Vec<Sample>> = BTreeMap::new();
    for line in text.lines() {
        if let Some(meta) = line.strip_prefix("# {") {
            let meta: serde_json::Value = serde_json::from_str(&format!("{{{meta}")).unwrap();
            created = meta["created_s"].as_f64().unwrap();
            racer = meta["racer"]["participant"].as_u64().unwrap() as u16;
            continue;
        }
        if line.starts_with('#') || line.starts_with("t_ms") {
            continue;
        }
        let c: Vec<&str> = line.split('\t').collect();
        let f = |i: usize| c[i].parse::<f32>().unwrap();
        tracks
            .entry(c[6].parse().unwrap())
            .or_default()
            .push(Sample {
                t: c[0].parse::<f64>().unwrap() / 1000.0 - created,
                position: [f(10), f(11), f(12)],
                velocity: [f(17), f(18), f(19)],
            });
    }
    for samples in tracks.values_mut() {
        samples.sort_by(|a, b| a.t.total_cmp(&b.t));
    }
    (racer, tracks)
}

fn newest(samples: &[Sample], t: f64) -> Option<&Sample> {
    samples.iter().take_while(|s| s.t <= t).last()
}

struct Cooldown {
    start: f64,
    end: f64,
    respot: bool,
}

/// The official cooldowns (host steps) and the visibility reports
/// `(t, method, cop)` of a pursuit-order fixture.
fn fixture(path: &Path) -> (Vec<Cooldown>, Vec<(f64, u64, u16)>) {
    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let host = doc["host_steps"].as_array().unwrap();
    let mut cooldowns = Vec::new();
    for (i, s) in host.iter().enumerate() {
        if s["kind"] != "cooldown" {
            continue;
        }
        let end = host[i + 1..]
            .iter()
            .find(|e| e["kind"] == "respot" || e["kind"] == "outcome")
            .unwrap();
        cooldowns.push(Cooldown {
            start: s["t"].as_f64().unwrap(),
            end: end["t"].as_f64().unwrap(),
            respot: end["kind"] == "respot",
        });
    }
    let reports = doc["client_inputs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["kind"] == "visibility" && s["ids"].as_array().is_some_and(|i| !i.is_empty()))
        .map(|s| {
            (
                s["t"].as_f64().unwrap(),
                s["method"].as_u64().unwrap(),
                s["ids"][0].as_u64().unwrap() as u16,
            )
        })
        .collect();
    (cooldowns, reports)
}

/// Our re-spot after an official cooldown start, or None before `until`.
fn respot(
    tracks: &BTreeMap<u16, Vec<Sample>>,
    racer: u16,
    reports: &[(f64, u64, u16)],
    start: f64,
    until: f64,
) -> Option<f64> {
    let range = HeatRange {
        minimum: 5,
        maximum: 7,
    };
    let (pursuit, _) = Pursuit::create(rules(), start - 0.2, range, &[], None).unwrap();
    let mut host = Host::new(pursuit, timings()).unwrap();
    // An instance heat range starts active.
    if host.pursuit().state() == State::Spotted {
        host.pursuit_mut()
            .activate(start - 0.1, Activation::NoSurrender)
            .unwrap();
    }
    host.pursuit_mut().lost_sight(start).unwrap();
    // Every reporting cop is in the TargetVisibility map (the cooldown keeps
    // it; which joined when does not change the cooldown's records).
    for &(_, _, cop) in reports {
        host.list(cop).unwrap();
    }
    // The cops whose last report before the cooldown is method 2 see.
    let mut seeing: BTreeMap<u16, bool> = BTreeMap::new();
    for &(_, method, cop) in reports.iter().filter(|r| r.0 <= start) {
        seeing.insert(cop, method == 2);
    }
    let initial: Vec<(f64, Report)> = seeing
        .iter()
        .filter(|(_, seen)| **seen)
        .map(|(&cop, _)| (start, Report::CopSees(cop)))
        .collect();
    let mut pending: Vec<(f64, Report)> = initial;
    let mut next = reports.partition_point(|r| r.0 <= start);
    let mut tick = (start * 20.0).ceil() as i64;
    loop {
        let now = tick as f64 / 20.0;
        if now > until {
            return None;
        }
        while next < reports.len() && reports[next].0 <= now {
            let (t, method, cop) = reports[next];
            match method {
                2 => pending.push((t, Report::CopSees(cop))),
                3 => pending.push((t, Report::CopLost(cop))),
                _ => {}
            }
            next += 1;
        }
        if let Some(r) = newest(&tracks[&racer], now) {
            let speed = r.velocity.iter().map(|v| v * v).sum::<f32>().sqrt();
            let distances = tracks
                .iter()
                .filter(|&(&p, _)| p != racer)
                .filter_map(|(&p, s)| {
                    let c = newest(s, now)?;
                    let d = c
                        .position
                        .iter()
                        .zip(r.position)
                        .map(|(a, b)| (a - b).powi(2))
                        .sum::<f32>()
                        .sqrt();
                    Some((p, d))
                })
                .collect();
            host.set_geometry(speed, distances);
        }
        let frame = host.frame(now, &std::mem::take(&mut pending)).unwrap();
        if frame
            .outputs
            .iter()
            .any(|(_, o)| *o == Output::CooldownAborted)
        {
            return Some(now);
        }
        tick += 1;
    }
}

fn dirs() -> Option<(PathBuf, PathBuf)> {
    Some((
        std::env::var_os("AFTERHOURS_POLICE_POSES").map(PathBuf::from)?,
        std::env::var_os("AFTERHOURS_POLICE_FIXTURES").map(PathBuf::from)?,
    ))
}

/// Every official re-spot of the episodes with poses comes at most 0.5 s
/// before and 0.1 s after ours (the traced rule puts all ten 0.03-0.45 s
/// early on the host's 1/30 s frames), and no cooldown that officially
/// ends in an outcome re-spots before it. Before (police-r13 integ) the
/// seeing time accumulated to MinSpottedTime alone: busted's first re-spot
/// came 0.3 s early and drag ep4's 939.303 and 957.801 2-3 s early.
// Spec: PUR-SPOT-001 (partly: checks recorded re-spot times without asserting the near and far distances at each speed)
// Spec: PUR-SPOT-002 (partly: checks recorded re-spot times without asserting the sight decision for a stopped racer with one cop at 121 m)
// Spec: PUR-SPOT-004 (partly: checks recorded re-spot times without asserting the individual distance and time examples)
#[test]
fn the_traced_respot_follows_the_official_respots() {
    let Some((poses, fixtures)) = dirs() else {
        return;
    };
    let mut checked = 0;
    for (episode, name) in [
        ("drag-ep2", "pursuit-order-drag-ep2-escape"),
        ("drag-ep3", "pursuit-order-drag-ep3-busted"),
        ("drag-ep4", "pursuit-order-drag-ep4-escape"),
        ("mro-ep3", "pursuit-order-mro-ep3-roadblocks"),
    ] {
        let (racer, tracks) = tracks(&poses.join(format!("{episode}.tsv")));
        let (cooldowns, reports) = fixture(&fixtures.join(format!("{name}.json")));
        for c in cooldowns {
            let ours = respot(&tracks, racer, &reports, c.start, c.end + 0.1);
            eprintln!(
                "{episode} cooldown {:.3}: official {} {:.3}, ours {ours:?}",
                c.start,
                if c.respot { "respot" } else { "outcome" },
                c.end
            );
            if c.respot {
                let ours = ours.unwrap_or_else(|| panic!("{episode} {}: no re-spot", c.start));
                assert!(
                    (-0.5..=0.1).contains(&(ours - c.end)),
                    "{episode} {}: ours {ours}, official {}",
                    c.start,
                    c.end
                );
            } else {
                assert_eq!(ours, None, "{episode} {}", c.start);
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 13);
}
