// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The plb drift chain on the official episodes' racer poses (police-r13
//! hooning trace and verifier): IsDrifting on the host's 1/30 s walks
//! ([`super::is_drifting`] on the walk's velocity and keyframed pose, the
//! rule `net::players::scoring::walk_drifting` and `posed` use), stepped
//! through [`Tracker::drift_walk`], against the official Hooning fines of
//! the pursuit-order fixtures. Gated on the grounding pose files
//! (`AFTERHOURS_POLICE_POSES`) and the research fixtures
//! (`AFTERHOURS_POLICE_FIXTURES`, `tools/conformance/fixtures`).
use super::official_fixtures::{Episode, episode, latest, poses_dir};
use super::*;
use crate::pursuit::tests::rules;
use nfs_world::replication::vehicle::orientation;

const WALK_MS: f64 = 1000.0 / 30.0;

/// IsDrifting on walk `k` (world time k/30 s, receipt = capture time): the
/// newest report's velocity, the pose of the newest report a walk earlier
/// stepped from the report applied the walk before its own
/// (`Players::keyframed_pose_at`); without one the newest report's own.
fn walk_drifting(episode: &Episode, k: i64) -> Option<bool> {
    let at = k as f64 * WALK_MS;
    let reports = &episode.reports;
    let newest = latest(reports, at)?;
    let quaternion = match latest(reports, at - WALK_MS) {
        Some(pose) => {
            let received = reports[pose].t_ms as f64;
            let applied = at - ((at - received) / WALK_MS).floor() * WALK_MS;
            match reports[..pose]
                .iter()
                .rposition(|r| r.t_ms as f64 <= applied - WALK_MS)
            {
                Some(from) => {
                    orientation::keyframe_step(reports[from].quaternion, reports[pose].quaternion)
                }
                None => reports[pose].quaternion,
            }
        }
        None => reports[newest].quaternion,
    };
    let pose = latest(reports, at - WALK_MS).unwrap_or(newest);
    let [side, up, forward] = orientation::basis_from_quaternion(quaternion).ok()?;
    is_drifting(
        [side, up, forward, reports[pose].position],
        reports[newest].velocity,
    )
}

/// The Hooning offences of each plb's drift chain (a fresh tracker per
/// plb, its cop seen at the creation), in walk times (s).
fn hooning(episode: &Episode) -> Vec<f64> {
    let mut out = Vec::new();
    for &(created, deleted) in &episode.plbs {
        let mut tracker = Tracker::new(rules(), super::tests::road());
        tracker.sighting(created, 1);
        let first = (created * 30.0).floor() as i64;
        let last = (deleted * 30.0).ceil() as i64;
        for k in first..=last {
            let at = k as f64 / 30.0;
            if at < created || at >= deleted {
                continue;
            }
            for event in tracker.drift_walk(at, walk_drifting(episode, k)) {
                if matches!(
                    event,
                    Event::Fine {
                        action: Action::Hooning,
                        ..
                    } | Event::Start {
                        reason: Action::Hooning,
                        ..
                    }
                ) {
                    out.push(at);
                }
            }
        }
    }
    out
}

struct Official {
    created: f64,
    end: f64,
    cooldowns: Vec<(f64, f64)>,
    fines: Vec<f64>,
}

fn official(dir: &std::path::Path, fixture: &str) -> Official {
    let text = std::fs::read_to_string(dir.join(format!("pursuit-order-{fixture}.json"))).unwrap();
    let d: serde_json::Value = serde_json::from_str(&text).unwrap();
    let created = d["created"].as_f64().unwrap();
    let steps = d["host_steps"].as_array().unwrap();
    let at = |s: &serde_json::Value| created + s["t"].as_f64().unwrap();
    let fines = steps
        .iter()
        .filter(|s| s["kind"] == "fine" && s["action"] == 17)
        .map(at)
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

/// (matched official fines, chargeable predictions left over, predictions
/// before the mode): an official fine F matches the nearest unused
/// chargeable prediction P with -0.1 <= F - P <= 0.5 (host-to-capture
/// delivery, the trace's window); a prediction in a cooldown is dropped by
/// the host (`pursuit::host` Effect::Inactive).
fn compare(predicted: &[f64], official: &Official) -> (usize, Vec<f64>, Vec<f64>) {
    let early: Vec<f64> = predicted
        .iter()
        .copied()
        .filter(|&p| p < official.created)
        .collect();
    let mut chargeable: Vec<f64> = predicted
        .iter()
        .copied()
        .filter(|&p| p >= official.created && p < official.end)
        .filter(|&p| !official.cooldowns.iter().any(|&(a, b)| a <= p && p < b))
        .collect();
    let mut matched = 0;
    for &f in &official.fines {
        let best = chargeable
            .iter()
            .enumerate()
            .filter(|&(_, &p)| (-0.1..=0.5).contains(&(f - p)))
            .min_by(|a, b| (f - a.1).abs().total_cmp(&(f - b.1).abs()))
            .map(|(i, _)| i);
        if let Some(i) = best {
            chargeable.remove(i);
            matched += 1;
        }
    }
    (matched, chargeable, early)
}

/// The busted case's drag ep3 (8 Hooning x 25 = 200: 1191.283 ...
/// 1256.288) and drag ep2's one (906.083) come from the drift chain alone,
/// with no other chargeable Hooning and none before the mode; the other
/// fixture episodes are printed (drag ep4's 2443.997 and MRO ep3's last two
/// hang on one walk of the grid alignment, verifier `tracker-sweep.txt`).
// Spec: PUR-OFF-DRIFT-002 (partly: runs only with the grounding poses and the research fixtures present (it returns at once without them); matches the official rows within -0.1 to +0.5 s, not the update count.)
// Spec: PUR-OFF-DRIFT-004 (partly: runs only with the grounding poses and the research fixtures present (it returns at once without them); matches the official rows within -0.1 to +0.5 s, not the update count.)
#[test]
fn official_drift_hooning_comes_from_the_walk_chain() {
    let (Some(poses), Some(fixtures)) = (
        poses_dir(),
        std::env::var_os("AFTERHOURS_POLICE_FIXTURES").map(std::path::PathBuf::from),
    ) else {
        return;
    };
    for (name, fixture, required) in [
        ("drag-ep3", "drag-ep3-busted", true),
        ("drag-ep2", "drag-ep2-escape", true),
        ("drag-ep4", "drag-ep4-escape", false),
        ("mro-ep3", "mro-ep3-roadblocks", false),
    ] {
        let episode = episode(&poses, name);
        let official = official(&fixtures, fixture);
        let predicted = hooning(&episode);
        let (matched, extra, early) = compare(&predicted, &official);
        eprintln!(
            "{name}: official {} matched {matched} extra {extra:?} before the mode {early:?} predicted {predicted:?}",
            official.fines.len()
        );
        if required {
            assert_eq!(matched, official.fines.len(), "{name}");
            assert!(extra.is_empty() && early.is_empty(), "{name}");
        }
    }
}
