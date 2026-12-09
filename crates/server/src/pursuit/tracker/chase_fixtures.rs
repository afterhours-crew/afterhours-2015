// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The plb chain of a whole official episode on its official client inputs
//! (lane-chases): the official client's sightings and soft-chase requests
//! before the mode (the research pre file), the official racer and cop
//! client samples at their capture times (what the server receives from a
//! client that sends them), the dispatch manager's S2 grant and S3 facing
//! refusal on those poses, the plb's road query on the installed network
//! and the Racing poll (the racer is in race 2115), through the world
//! loop's order (refusals, reports, the plb's queries, the update), against
//! the official creation and every official road and Racing fine row.
//! Gated on the installation (`AFTERHOURS_GAME_DIR`), the grounding poses
//! (`AFTERHOURS_POLICE_POSES`) and the research fixtures
//! (`AFTERHOURS_POLICE_FIXTURES`).
use super::official_fixtures::{Report, episode, latest, poses_dir};
use super::*;
use crate::pursuit::dispatch::{Dispatch, facing};
use crate::pursuit::tests::rules;
use nfs_world::replication::vehicle::orientation;
use nfs_world::scoring::road_network::{Heading, Network};

fn fixtures_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("AFTERHOURS_POLICE_FIXTURES").map(std::path::PathBuf::from)
}

/// One official cop's client samples (`src=client`), one per revision, at
/// their capture times.
fn cop_reports(dir: &std::path::Path, name: &str, cop: u16) -> Vec<Report> {
    let text = std::fs::read_to_string(dir.join(format!("{name}.tsv"))).unwrap();
    let mut rows: Vec<(i64, i64, Report)> = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') || line.starts_with("t_ms") {
            continue;
        }
        let c: Vec<&str> = line.split('\t').collect();
        if c[3] != "client" || c[5] != "cop" || c[6].parse::<u16>().ok() != Some(cop) {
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
    let mut out = Vec::new();
    let mut last = i64::MIN;
    for (_, rev, report) in rows {
        if rev > last {
            last = rev;
            out.push(report);
        }
    }
    out
}

/// A pre-creation Cops call of the pre file: `(time, selector, ids)`.
fn pre_calls(dir: &std::path::Path, fixture: &str) -> (f64, Vec<(f64, u16, Vec<u16>)>) {
    let text = std::fs::read_to_string(dir.join(format!("pursuit-pre-{fixture}.json"))).unwrap();
    let pre: serde_json::Value = serde_json::from_str(&text).unwrap();
    let created = pre["created"].as_f64().unwrap();
    let calls = pre["pre_inputs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["kind"] == "cops_sublevel")
        .map(|s| {
            (
                created + s["t"].as_f64().unwrap(),
                s["selector"].as_u64().unwrap() as u16,
                s["ids"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_u64().unwrap() as u16)
                    .collect(),
            )
        })
        .collect();
    (created, calls)
}

/// The official host fine rows of a pursuit-order fixture: `(offset from
/// the creation, action number)`.
fn official_fines(dir: &std::path::Path, fixture: &str) -> Vec<(f64, u64)> {
    let text = std::fs::read_to_string(dir.join(format!("pursuit-order-{fixture}.json"))).unwrap();
    let order: serde_json::Value = serde_json::from_str(&text).unwrap();
    order["host_steps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["kind"] == "fine")
        .map(|s| (s["t"].as_f64().unwrap(), s["action"].as_u64().unwrap()))
        .collect()
}

fn road_sample(network: &Network, r: &Report) -> Option<road::Sample> {
    let [side, _, forward] = orientation::basis_from_quaternion(r.quaternion).ok()?;
    network
        .sample(r.position, r.velocity, Heading { side, forward })
        .unwrap()
}

/// E1026 ep3 (mode 2386, created 447.294). The official chain (spec
/// §11.30): cop 1115's soft chase on race 2115's opponent car 2134
/// (-14.715 s, granted, dispatch S2) puts it in the NonPursuitParticipants
/// set; plb 2314 (from 1115's report at 436.579) raises ExcessiveSpeeding
/// (the racer at 128 mph) and its first Racing poll while 1115 is behind
/// the racer, so startPursuit refuses both (S3) and the Racing limiter slot
/// is set; the racer crashes at 437.3 and stands until 441.3; plb 2352
/// (from 1214's report at 442.170) polls Racing until the slot runs out
/// and creates the mode on Racing at its tenth poll. In the pursuit the
/// fresh query of plb 2352 raises Speeding as the racer passes 70 mph,
/// ExcessiveSpeeding after the 10 s debounce, the second Racing after the
/// limiter, and WrongWayDriving at a begin, a second begin and that
/// begin's second stopwatch fire. Every one of the official rows up to the
/// cooldown (+19.599, where the host refuses road fines) is reproduced
/// within the window, with nothing extra; the creation comes at the tenth
/// poll of our plb 2352 on our 50 ms ticks (447.2).
// Spec: PUR-OFF-RACE-004 (partly: runs only with the installed game, the grounding poses and the research fixtures present (it returns at once without them); the second Racing is matched within 1.0 s only.)
// Spec: PUR-OFF-SPD-004 (partly: runs only with the installed game, the grounding poses and the research fixtures present (it returns at once without them); asserts that the official amount 95 (step 1) appears, on steps of 50 ms.)
// Spec: PUR-TRG-REF-002 (partly: returns without asserting when the installation and the private fixtures are absent; asserts only the one official episode's start)
// Spec: PUR-TRG-REF-005 (partly: returns without asserting when the installation and the private fixtures are absent; allows 0.15 s around the official creation)
// Spec: PUR-TRG-TRG-003 (partly: returns without asserting when the installation and the private fixtures are absent)
#[test]
fn e1026_ep3_creation_and_road_fines_follow_the_official_client_inputs() {
    let (Some(game), Some(poses), Some(fixtures)) = (
        nfs_content::installed_fixture::game_dir(),
        poses_dir(),
        fixtures_dir(),
    ) else {
        return;
    };
    let mut index =
        nfs_content::assets::AssetIndex::open(&game, &nfs_content::Options::default()).unwrap();
    let network = index.road_network().unwrap();
    let racer = episode(&poses, "e1026-ep3").reports;
    let cops: BTreeMap<u16, Vec<Report>> = [1115, 1214]
        .into_iter()
        .map(|c| (c, cop_reports(&poses, "e1026-ep3", c)))
        .collect();
    let (created, calls) = pre_calls(&fixtures, "e1026-ep3-escape");
    // Race 2115's opponent cars (the pre file's `race_opponent` vehicles)
    // stand for their racers in S2; the traffic car 2334 is no racer.
    let racer_of = |vehicle: u16| matches!(vehicle, 2134 | 2128).then_some(vehicle);
    let cooldown = created + 19.599;

    let mut dispatch = Dispatch::default();
    for &cop in cops.keys() {
        dispatch.add(cop);
    }
    let mut t = Tracker::new(rules(), super::tests::road());
    let mut next = 0;
    let mut last: Option<f64> = None;
    let mut start: Option<(f64, u16, Action)> = None;
    let mut fines: Vec<(f64, Action, i32)> = Vec::new();
    let mut plbs: Vec<f64> = Vec::new();
    let mut ms = 432_500_i64;
    while (ms as f64) < cooldown * 1000.0 {
        let now = ms as f64 / 1000.0;
        ms += 50;
        // S3: a soft-chasing cop not facing the racer refuses (the world
        // loop computes it before the tick's reports).
        let Some(r) = latest(&racer, now * 1000.0).map(|i| racer[i]) else {
            continue;
        };
        let refusing: BTreeSet<u16> = cops
            .iter()
            .filter(|&(&cop, _)| dispatch.soft(cop))
            .filter(|(_, track)| {
                latest(track, now * 1000.0).is_some_and(|i| {
                    let c = track[i];
                    let forward = orientation::basis_from_quaternion(c.quaternion).unwrap()[2];
                    !facing(r.position, c.position, forward)
                })
            })
            .map(|(&cop, _)| cop)
            .collect();
        t.set_refusing(refusing);
        while next < calls.len() && calls[next].0 <= now + 1e-9 {
            let (at, selector, ids) = &calls[next];
            next += 1;
            match (selector, ids.as_slice()) {
                (11, &[cop, vehicle]) => {
                    dispatch.request(cop, racer_of(vehicle));
                }
                (4, &[cop, 362]) => {
                    for e in t.sighting(*at, cop) {
                        if e == Event::PlbCreated {
                            plbs.push(now);
                        }
                    }
                }
                _ => {}
            }
        }
        let elapsed = last.map_or(0.0, |l| (now - l) as f32);
        last = Some(now);
        let speed = (r.velocity.iter().map(|v| v * v).sum::<f32>()).sqrt();
        let world = World {
            speed_mps: speed,
            road: road_sample(&network, &r),
            racing: true,
        };
        if !t.plb() {
            last = None;
        }
        let mut events = t.drive(now, elapsed, &world);
        events.extend(t.update(now));
        for e in events {
            match e {
                Event::Start { cop, reason, .. } => start = Some((now, cop, reason)),
                Event::Fine { action, passed } => fines.push((now, action, passed)),
                Event::PlbCreated => plbs.push(now),
                _ => {}
            }
        }
    }
    eprintln!("e1026 ep3 plbs {plbs:?} start {start:?}");
    let (at, cop, reason) = start.expect("no pursuit");
    // The tenth poll of plb 2352 on our ticks (447.2 against the official
    // 447.294), on Racing, naming 1115 (seen[0] after 1214's decay).
    assert_eq!((cop, reason), (1115, Action::Racing));
    assert!((at - created).abs() <= 0.15, "created at {at}");
    let ours: Vec<(f64, u64)> = fines
        .iter()
        .map(|&(t, a, _)| (((t - at) * 1000.0).round() / 1000.0, a as u64))
        .collect();
    eprintln!("e1026 ep3 ours {ours:?}");
    let official: Vec<(f64, u64)> = official_fines(&fixtures, "e1026-ep3-escape")
        .into_iter()
        .filter(|&(_, a)| matches!(a, 9 | 10 | 11 | 12 | 16))
        .collect();
    // Every official road row has one of ours of its action within
    // -0.35..+0.35 s (the official rows ride the host's 100 ms sends), and
    // ours has no other. The second Racing is matched within 1.0 s only:
    // ours comes at the first 0.5 s poll after the 10 s limiter (+10.0),
    // the official at +10.799; the eleven official in-pursuit Racing
    // repeats are 10.2-10.8 s apart, off any 0.5 s poll grid, so that
    // repeat's timing is NOT MODELLED (spec section 11.43).
    let mut unmatched: Vec<(f64, u64)> = ours.clone();
    for &(t, a) in &official {
        let window = if a == 16 { 1.0 } else { 0.35 };
        let i = unmatched
            .iter()
            .position(|&(u, b)| b == a && (u - t).abs() <= window)
            .unwrap_or_else(|| panic!("official {a} at +{t} has no partner in {ours:?}"));
        unmatched.remove(i);
    }
    assert!(unmatched.is_empty(), "extra {unmatched:?}");
    // The ExcessiveSpeeding amount is the official row's 95.
    assert!(
        fines
            .iter()
            .any(|&(_, a, p)| a == Action::ExcessiveSpeeding && p == 95),
        "{fines:?}"
    );
}

/// The host relay rows' capture times of an episode file (every `src=host`
/// row, the host's sends), sorted and unique.
pub(super) fn send_rows(dir: &std::path::Path, name: &str) -> Vec<i64> {
    let text = std::fs::read_to_string(dir.join(format!("{name}.tsv"))).unwrap();
    let mut out: Vec<i64> = text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("t_ms"))
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (c[3] == "host").then(|| c[0].parse().unwrap())
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The road query ticked at `frames` (ms on the capture timeline), each on
/// the newest client report with `t_ms + lag <= frame`: every
/// WrongWayDriving begin, and the largest wrong-way distance in
/// `[lo, hi]` (ms).
fn wrong_way_on(
    network: &Network,
    reports: &[Report],
    frames: &[f64],
    lag: f64,
    window: (f64, f64),
) -> (Vec<f64>, f32) {
    let mut node = road::Node::from_state(
        super::tests::road().configuration,
        road::Snapshot {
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
    let mut begins = Vec::new();
    let mut peak = 0.0_f32;
    let mut last: Option<f64> = None;
    for &f in frames {
        let Some(i) = latest(reports, f - lag) else {
            continue;
        };
        let sample = road_sample(network, &reports[i]).map(|s| road::Sample {
            speed_limit_override: Some(70.0),
            ..s
        });
        let elapsed = last.map_or(0.0, |l| ((f - l) / 1000.0) as f32);
        last = Some(f);
        for (id, _) in node
            .tick(
                road::Frame {
                    now: f / 1000.0,
                    elapsed,
                },
                sample,
            )
            .unwrap_or_default()
        {
            if id == road::WRONG_WAY_BEGIN {
                begins.push(f / 1000.0);
            }
        }
        if f >= window.0 && f <= window.1 {
            peak = peak.max(node.snapshot().wrong_way_distance);
        }
    }
    (begins, peak)
}

/// The racer's client samples `(t_ms, revision)` and the host's relays of
/// them `(t_ms, revision)` (`src=host`, `sim=client`) in an episode file.
/// `(t_ms, revision)` rows.
pub(super) type Revisions = Vec<(i64, i64)>;

pub(super) fn racer_revisions(dir: &std::path::Path, name: &str) -> (Revisions, Revisions) {
    let text = std::fs::read_to_string(dir.join(format!("{name}.tsv"))).unwrap();
    let (mut client, mut relays) = (Vec::new(), Vec::new());
    for l in text.lines() {
        if l.starts_with('#') || l.starts_with("t_ms") {
            continue;
        }
        let c: Vec<&str> = l.split('\t').collect();
        if c[5] != "racer" {
            continue;
        }
        let row = (c[0].parse().unwrap(), c[8].parse().unwrap());
        match (c[3], c[4]) {
            ("client", _) => client.push(row),
            ("host", "client") => relays.push(row),
            _ => {}
        }
    }
    client.sort_by_key(|&(t, rev)| (rev, t));
    client.dedup_by_key(|&mut (_, rev)| rev);
    (client, relays)
}

/// Drag ep2's extra WrongWay at +44.6 (868.28; lane-chases, the host frame
/// grid against the capture). The host sends every 100 ms (its `src=host`
/// rows) and runs three 1/30 s frames per send, the last one the send's
/// own (the frame grid is phased on the send rows: 14-17 ms modulo 1/30 s
/// over the episode, ±2 ms). A client sample is usable from its capture
/// time + L, L the uplink and downlink together, measured from the relays:
/// a relay at S of sample N bounds L <= S - t(N), and the racer's next
/// sample N' not relayed bounds L > S - t(N'); the bounds meet near 83 ms
/// (1st percentile of the upper bounds against the 99th of the lower). On
/// that official frame model the plb's road query raises WrongWay at the
/// official 890.982 (+67.301) and nothing near 868.28: the wrong span
/// there peaks just under the 75 m begin distance. The racer's samples
/// land within a few ms of the frame boundaries (capture phase near 0
/// against the frames' 14-17 ms less L), so the outcome turns on single
/// samples: with L at 82-85 ms (and 118 ms) none, at 70-80 or 88-100 ms a
/// begin. Our 50 ms world ticks raise the extra begin (868.25), which is
/// the story run's +44.6 (spec section 11.43).
// Spec: PUR-OFF-WW-004 (partly: runs only with the installed game, the grounding poses and the research fixtures present (it returns at once without them); asserts one begin within -0.1 to +0.5 s of the official row and that the earlier stretch stays under 75 m.)
#[test]
fn drag_ep2_wrong_way_follows_the_official_host_frames() {
    let (Some(game), Some(poses)) = (nfs_content::installed_fixture::game_dir(), poses_dir())
    else {
        return;
    };
    let mut index =
        nfs_content::assets::AssetIndex::open(&game, &nfs_content::Options::default()).unwrap();
    let network = index.road_network().unwrap();
    let ep = episode(&poses, "drag-ep2");
    let (created, deleted) = ep.plbs[ep.plbs.len() - 1];
    // L from the relays inside the episode's plb.
    let (client, relays) = racer_revisions(&poses, "drag-ep2");
    let (mut upper, mut lower) = (Vec::new(), Vec::new());
    for &(s, rev) in &relays {
        if (s as f64) < created * 1000.0 || (s as f64) > deleted * 1000.0 {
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
    let p1 = upper[upper.len() / 100] as f64;
    let p99 = lower[lower.len() * 99 / 100] as f64;
    let lag = (p1 + p99) / 2.0;
    eprintln!(
        "drag-ep2 relays {} L <= {p1} (p1), L > {p99} (p99): L {lag}",
        upper.len()
    );
    assert!((80.0..=87.0).contains(&lag), "{lag}");
    // The official frames: three per send interval, the send's own last.
    let sends = send_rows(&poses, "drag-ep2");
    let mut host: Vec<f64> = Vec::new();
    for w in sends.windows(2) {
        let (a, b) = (w[0] as f64, w[1] as f64);
        if b < created * 1000.0 || a > deleted * 1000.0 {
            continue;
        }
        let n = ((b - a) / (1000.0 / 30.0)).round().max(1.0);
        for k in 1..=n as i64 {
            host.push(a + (b - a) * k as f64 / n);
        }
    }
    let window = (866_000.0, 870_500.0);
    let (begins, peak) = wrong_way_on(&network, &ep.reports, &host, lag, window);
    eprintln!("official frames, L {lag}: begins {begins:?}, +44.6 span peak {peak} m");
    for l in [70.0, 80.0, 82.0, 85.0, 88.0, 100.0, 118.0] {
        let (b, p) = wrong_way_on(&network, &ep.reports, &host, l, window);
        eprintln!("  L {l}: begins {b:?} peak {p}");
    }
    assert!(
        begins
            .iter()
            .any(|t| (890.982 - t) >= -0.1 && (890.982 - t) <= 0.5),
        "{begins:?}"
    );
    assert_eq!(begins.len(), 1, "{begins:?}");
    assert!(peak < 75.0, "{peak}");
    // Our 50 ms world ticks on the samples at their capture times.
    let start = (created * 20.0).ceil() as i64 * 50;
    let ticks: Vec<f64> = (0..)
        .map(|k| (start + 50 * k) as f64)
        .take_while(|&t| t < deleted * 1000.0)
        .collect();
    let (b, p) = wrong_way_on(&network, &ep.reports, &ticks, 0.0, window);
    eprintln!("our 50 ms ticks: begins {b:?} peak {p}");
}

/// Drag ep4 (mode 6328, created 1465.094 s): officer 5147's tail on the
/// roaming rival's car 6799, on the official rows. The recording client
/// asks for the tail at +1291.534 s (Cops selector 11 method 0
/// `[5147, 6799]`; again at +1296.711 and +1310.101, and once for 6771 at
/// +1304.703, none answered: the cop is in state 1), reports racer 401
/// eleven times from +1298.002 s to +1306.006 s, and the official host
/// never adds 5147 to racer 401's mode. The host deletes car 6799 in row
/// 143776 (+1327.509 s).
///
/// With the car held and fed as the replay's RECORDED INPUT
/// (`rival_content::recorded`: the recording client's 530 samples of the
/// car, the research file `recorded-rival-cars-drag-ep4-escape.json`), the
/// rules give the official outcome: the tail is granted once (S2), the car
/// stays far inside S4's 800 m of the officer's own samples, every one of
/// the eleven reports is refused because the racer is behind the cop (S3),
/// the tail ends on the first 50 ms tick after the recorded deletion, and
/// no report of 5147 follows, so nothing joins.
///
/// Without the input (won-outlaw-01-stage before, receipt run of round 19
/// and lane rival's measurement of round 20): the server's own car of that
/// racer stood at [-2542.89, 149.02, 3094.52]; S4 released the tail at
/// 800.283 m (world 1,411.850 s) and the next report joined. The same
/// rules on the same official rows give that too, which is the extra join
/// and leave of that case (18 against 17).
///
/// Gated on the grounding poses and the research fixtures.
// No approved or draft scenario: the rival car is a replay's RECORDED INPUT, which no client can reach; the rules it runs here are `pursuit::dispatch` S2 to S4 and the tracker's join.
#[test]
fn drag_ep4_the_tail_on_car_6799_lasts_to_its_recorded_deletion_and_joins_nothing() {
    let (Some(poses), Some(fixtures)) = (poses_dir(), fixtures_dir()) else {
        return;
    };
    const CREATED_MS: f64 = 1_465_094.;
    let racer = episode(&poses, "drag-ep4").reports;
    let cop = cop_reports(&poses, "drag-ep4", 5147);
    let read = |name: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(fixtures.join(name)).unwrap()).unwrap()
    };
    let rivals = read("recorded-rival-cars-drag-ep4-escape.json");
    let car = rivals["cars"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["vehicle"] == 6799)
        .unwrap();
    let (car_created, car_deleted) = (
        car["created_ms"].as_f64().unwrap(),
        car["deleted_ms"].as_f64().unwrap(),
    );
    assert_eq!((car_created, car_deleted), (1_281_106., 1_327_509.));
    let creation: [f32; 3] = std::array::from_fn(|i| car["position"][i].as_f64().unwrap() as f32);
    let samples: Vec<(f64, [f32; 3])> = rivals["samples"]["6799"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let f = |i: usize| r[i].as_f64().unwrap();
            (f(1), [f(2) as f32, f(3) as f32, f(4) as f32])
        })
        .collect();
    assert_eq!(samples.len(), 530);
    // Officer 5147's client calls: (ms from the mode's creation, selector,
    // the second id).
    let order = read("pursuit-order-drag-ep4-escape.json");
    let calls: Vec<(f64, u64, u64)> = order["client_inputs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["kind"] == "cops_sublevel" && c["ids"][0] == 5147)
        .map(|c| {
            (
                (c["t"].as_f64().unwrap() * 1000.).round(),
                c["selector"].as_u64().unwrap(),
                c["ids"][1].as_u64().unwrap(),
            )
        })
        .collect();
    let of = |selector: u64, id: u64| -> Vec<f64> {
        calls
            .iter()
            .filter(|c| (c.1, c.2) == (selector, id))
            .map(|c| c.0)
            .collect()
    };
    assert_eq!(of(11, 6799), [1_291_534., 1_296_711., 1_310_101.]);
    assert_eq!(of(11, 6771), [1_304_703.]);
    assert_eq!(of(4, 401).len(), 11);
    assert_eq!(
        (of(4, 401)[0], of(4, 401)[10], calls.len()),
        (1_298_002., 1_306_006., 15)
    );

    struct Outcome {
        granted: Vec<f64>,
        released: Option<f64>,
        joined: Vec<f64>,
        refused: usize,
        // Least and greatest horizontal distance officer to car while the
        // tail lasted.
        range: (f32, f32),
    }
    // The world loop's order on 50 ms ticks: S4, then S3's refusing set,
    // then the tick's client calls. `car_at`: where the server has the
    // racer's car at that time from the mode's creation, `None` without.
    let run = |car_at: &dyn Fn(f64) -> Option<[f32; 3]>| -> Outcome {
        let mut dispatch = Dispatch::default();
        dispatch.add(5147);
        // Racer 401 is pursued throughout (mode 6328).
        let mut t = Tracker::new(rules(), super::tests::road());
        t.sighting(1_290.0, 9);
        assert!(matches!(
            t.offence(1_290.2, Action::Speeding, 0).as_slice(),
            [Event::Start { .. }]
        ));
        let mut out = Outcome {
            granted: Vec::new(),
            released: None,
            joined: Vec::new(),
            refused: 0,
            range: (f32::INFINITY, 0.),
        };
        let mut next = 0;
        let mut ms = 1_291_000.;
        while ms <= 1_330_000. {
            let at = latest(&cop, CREATED_MS + ms).map(|i| cop[i]);
            if dispatch.soft(5147)
                && let (Some(at), Some(car)) = (at, car_at(ms))
            {
                let d = crate::pursuit::dispatch::horizontal(car, at.position);
                out.range = (out.range.0.min(d), out.range.1.max(d));
            }
            if !dispatch
                .release(|_| at.map(|c| c.position), |_| car_at(ms))
                .is_empty()
            {
                out.released.get_or_insert(ms);
            }
            let behind = match (at, latest(&racer, CREATED_MS + ms).map(|i| racer[i])) {
                (Some(c), Some(r)) => {
                    let forward = orientation::basis_from_quaternion(c.quaternion).unwrap()[2];
                    !facing(r.position, c.position, forward)
                }
                _ => false,
            };
            t.set_refusing(if dispatch.soft(5147) && behind {
                BTreeSet::from([5147])
            } else {
                BTreeSet::new()
            });
            while next < calls.len() && calls[next].0 <= ms {
                let (at, selector, id) = calls[next];
                next += 1;
                if selector == 11 {
                    let racer = (id == 6799 && car_at(ms).is_some()).then_some(6799);
                    if dispatch.request(5147, racer).is_some() {
                        out.granted.push(at);
                    }
                } else if t.sighting(at / 1000., 5147) == [Event::Join(5147)] {
                    out.joined.push(at);
                } else {
                    out.refused += 1;
                }
            }
            ms += 50.;
        }
        out
    };

    // The recorded input: the car from its creation row to its deletion
    // row, at the newest recorded sample (the creation position before the
    // first one).
    let fed = run(&|ms| {
        (car_created..car_deleted).contains(&ms).then(|| {
            samples
                .iter()
                .rfind(|s| s.0 <= ms)
                .map_or(creation, |s| s.1)
        })
    });
    assert_eq!(fed.granted, [1_291_534.]);
    // 29.1 m to 186.2 m apart on the 50 ms ticks of the tail.
    assert!(fed.range.0 > 29. && fed.range.1 < 187., "{:?}", fed.range);
    assert_eq!((fed.refused, fed.joined), (11, vec![]));
    // The first tick at or after the deletion row's +1327.509 s.
    assert_eq!(fed.released, Some(1_327_550.));

    // The server's own car of that racer, where the measurement run had
    // it: S4 releases at 800.283 m on the tick at +1305.250 s (the run's
    // own line: distance 800.283, world 1,411.850 s = the mode's creation
    // at 106.600 s + 1,305.250 s), and the reports at +1305.208 s (taken on
    // that tick, after the release) and +1306.006 s join.
    let own = run(&|_| Some([-2542.8906, 149.02344, 3094.5156]));
    assert_eq!(own.granted, [1_291_534.]);
    assert_eq!(own.released, Some(1_305_250.));
    assert!((own.range.1 - 800.283).abs() < 0.001, "{:?}", own.range);
    assert_eq!((own.refused, own.joined), (9, vec![1_305_208., 1_306_006.]));
}
