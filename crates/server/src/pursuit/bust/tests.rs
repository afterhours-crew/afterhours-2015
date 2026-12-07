// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

fn mph(v: f32) -> f32 {
    v * MPH
}

/// 100 ms frames from `from` to `to`; each event with its frame time.
fn run(
    meter: &mut Meter,
    from: f64,
    to: f64,
    world: impl Fn(f64) -> (f32, Vec<Cop>),
) -> Vec<(f64, Event)> {
    let mut out = Vec::new();
    let mut k = 0;
    loop {
        let now = from + 0.1 * f64::from(k);
        if now > to + 1e-9 {
            return out;
        }
        let (racer, cops) = world(now);
        for event in meter.frame(now, racer, &cops) {
            out.push(((now * 10.0).round() / 10.0, event));
            if event == Event::Busted {
                return out;
            }
        }
        k += 1;
    }
}

/// MRO ep2 (mode 2926): the racer stops, cop 2811 stops 2.5 m away; the
/// meter fills at 0.25/s and the bust comes 4.0 s after the start
/// (official `[16]` 604.951, code 1 608.949).
// Spec: PUR-BST-MBR-001 (partly: only the second example's values (1.6 mph, 3.0 mph, 2.5 m) are exercised; the limits themselves (5.0 mph, 5.0 mph, 15.0 m) are not.)
// Spec: PUR-BST-MBR-002 (partly: only the racer's row, at 10 mph (the start is asserted one frame later, once the racer slowed); 5.1 mph is not exercised, nor the two cop rows.)
// Spec: PUR-BST-MTR-001 (partly: only the first row (one cop, 0.25 per second), and only through the bust's time on a 0.1 s grid within 0.051 s.)
// Spec: PUR-BST-OUT-001 (partly: asserts the meter's own Busted event, not that the pursuit ends with outcome code 1.)
// Spec: PUR-BST-OUT-002 (partly: 0.1 s frames and a window of 0.051 s around 3.95 s after the start, not 4.0 s; the meter's event, not the pursuit's outcome.)
#[test]
fn a_stopped_racer_next_to_a_stopped_cop_is_busted_in_four_seconds() {
    let mut meter = Meter::default();
    let events = run(&mut meter, 604.8, 612.0, |now| {
        let racer = if now < 604.85 { mph(10.0) } else { mph(1.6) };
        (
            racer,
            vec![Cop {
                id: 2811,
                distance_squared: 2.51 * 2.51,
                speed: mph(3.0),
            }],
        )
    });
    // The join frame integrates its own 0.1 s: full 3.9-4.0 s later.
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[0], (604.9, Event::Started));
    assert_eq!(events[1].1, Event::Busted);
    assert!((events[1].0 - 608.85).abs() <= 0.051, "{events:?}");
}

/// Drag ep3 (mode 2390 of the outlaw-drag decode): busting starts at
/// 1273.2, the racer drives off past 20 mph and the meter falls at 0.5/s
/// to `[17]`; above 10 mph the rise slows and above 20 mph it stops.
// Spec: PUR-BST-MBR-003 (partly: only the racer's speed lies between the limits (15 mph); the cop's speed (2 mph) and distance (4.5 m) stay under the starting limits.)
// Spec: PUR-BST-MBR-004 (partly: only the racer's row, at 22 mph, not at the limit 20.0 mph; the cop's speed and the distance rows are not exercised.)
// Spec: PUR-BST-MTR-001 (partly: only the 15 mph row (0.125 per second), through the frame on which the meter is back at zero.)
// Spec: PUR-BST-MTR-002 (partly: brackets the drain using the eventual empty event; does not assert the value after each 0.1 s update)
// Spec: PUR-BST-MTR-006 (partly: asserts the meter's own Ended event in that frame, not the event 17 sent to the client.)
// Spec: PUR-BST-RES-002 (partly: asserts the meter's flag (resisted false) only; that no fine is put to the limiter and no event 36 is sent is not asserted.)
// Spec: PUR-HUD-MTR-003 (partly: asserts the internal meter reaches zero; the value sent to the client and later updates are unchecked)
#[test]
fn a_racer_driving_off_ends_the_busting_and_the_meter_drains() {
    let mut meter = Meter::default();
    let cop = |d: f32| Cop {
        id: 4515,
        distance_squared: d * d,
        speed: mph(2.0),
    };
    let events = run(&mut meter, 1273.2, 1276.0, |now| {
        if now < 1273.65 {
            (mph(4.4), vec![cop(3.4)])
        } else if now < 1273.95 {
            (mph(15.0), vec![cop(4.5)])
        } else {
            (mph(22.0), vec![cop(6.5)])
        }
    });
    // 0.25/s over four frames (0.1), 0.125/s over three (0.1375), then
    // 0.5/s down from 1274.0: empty at 1274.2.
    assert_eq!(
        events,
        [
            (1273.2, Event::Started),
            (1274.2, Event::Ended { resisted: false })
        ]
    );
    assert_eq!(meter.value(), 0.0);
    assert!(meter.busting().is_empty());
}

/// A second busting cop speeds the meter up by 20 %; a cop farther than
/// 15 m never joins, and a moving cop never joins.
// Spec: PUR-BST-MBR-002 (partly: the cop rows at 6.0 mph and 16.0 m, not at 5.1 mph and 15.1 m; the racer's row is not exercised.)
// Spec: PUR-BST-MTR-001 (partly: only the two-cop row at 0 mph (0.30 per second), through the bust's frame on a 0.1 s grid.)
// Spec: PUR-BST-MTR-005 (partly: both cops start busting in the same frame; a second cop that starts later, with the meter above 0, is not exercised; the meter's event, not the client's.)
#[test]
fn more_cops_fill_faster_and_far_or_moving_cops_never_join() {
    let mut meter = Meter::default();
    let events = run(&mut meter, 0.0, 10.0, |_| {
        (
            0.0,
            vec![
                Cop {
                    id: 1,
                    distance_squared: 3.0 * 3.0,
                    speed: 0.0,
                },
                Cop {
                    id: 2,
                    distance_squared: 9.0 * 9.0,
                    speed: 0.0,
                },
                Cop {
                    id: 3,
                    distance_squared: 16.0 * 16.0,
                    speed: 0.0,
                },
                Cop {
                    id: 4,
                    distance_squared: 5.0 * 5.0,
                    speed: mph(6.0),
                },
            ],
        )
    });
    // 0.25 * 1.2 = 0.3/s: full after 3.4 s of frames (0.1 s each).
    assert_eq!(events, [(0.0, Event::Started), (3.4, Event::Busted)]);
    assert_eq!(meter.busting(), &BTreeSet::from([1, 2]));
}

/// One official episode's poses (`pursuit-poses-v1`): the racer's samples
/// and those of every cop on the official CopMap (meta evidence `copmap`),
/// times relative to the mode's creation.
type Track = Vec<(f64, [f32; 3], f32)>;
fn official_poses(path: &std::path::Path) -> (Track, Vec<(u16, Track)>) {
    let text = std::fs::read_to_string(path).unwrap();
    let (mut created, mut racer, mut copmap) = (0.0, 0u16, BTreeSet::new());
    let mut tracks: std::collections::BTreeMap<u16, Track> = Default::default();
    for line in text.lines() {
        if let Some(meta) = line.strip_prefix("# {") {
            let meta: serde_json::Value = serde_json::from_str(&format!("{{{meta}")).unwrap();
            created = meta["created_s"].as_f64().unwrap();
            racer = meta["racer"]["participant"].as_u64().unwrap() as u16;
            for cop in meta["cops"].as_array().unwrap() {
                if cop["evidence"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|e| e == "copmap")
                {
                    copmap.insert(cop["participant"].as_u64().unwrap() as u16);
                }
            }
            continue;
        }
        if line.starts_with('#') || line.starts_with("t_ms") {
            continue;
        }
        let c: Vec<&str> = line.split('\t').collect();
        let f = |i: usize| c[i].parse::<f32>().unwrap();
        let speed = (f(17) * f(17) + f(18) * f(18) + f(19) * f(19)).sqrt();
        tracks.entry(c[6].parse().unwrap()).or_default().push((
            c[0].parse::<f64>().unwrap() / 1000.0 - created,
            [f(10), f(11), f(12)],
            speed,
        ));
    }
    for t in tracks.values_mut() {
        t.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    let racer = tracks.remove(&racer).unwrap();
    let cops = tracks
        .into_iter()
        .filter(|(p, _)| copmap.contains(p))
        .collect();
    (racer, cops)
}

/// police-r13 fix: the traced meter on the official poses (racer and the
/// official CopMap cops, the newest sample at most 1 s old, 1/30 s host
/// frames from the activation to the outcome) gives MRO ep3's one
/// ResistedArrest (official fine +210.599, row 138555) 0.134 s early and
/// none in the six other episodes with poses, which have none. Grounds
/// [`Event::Ended`]'s `resisted`, which the world loop now fines. Gated on
/// `AFTERHOURS_POLICE_POSES`.
// Spec: PUR-BST-MBR-005 (partly: gated on the official pose files; only the CopMap's cops are offered, so a cop that is not chasing is never put to the meter.)
// Spec: PUR-BST-RES-001 (partly: gated on the official pose files (passes without them); asserts the meter's flag within -0.3 to +0.1 s of the official row, not the fine, the limiter or event 36.)
// Spec: PUR-BST-RES-002 (partly: gated on the official pose files; asserts that six episodes raise no resisted flag, not that no fine or event 36 is sent.)
#[test]
fn resisted_follows_the_official_resisted_arrest() {
    let Some(poses) = std::env::var_os("AFTERHOURS_POLICE_POSES").map(std::path::PathBuf::from)
    else {
        return;
    };
    // (episode, activation, outcome, the official ResistedArrest fines)
    for (episode, from, to, official) in [
        ("mro-ep3", 7.2_f64, 302.407_f64, &[210.599_f64][..]),
        ("mro-ep2", 0.099, 41.897, &[]),
        ("drag-ep2", 8.902, 173.203, &[]),
        ("drag-ep3", 25.0, 133.115, &[]),
        ("drag-ep4", 8.296, 1369.107, &[]),
        ("e1026-ep3", 0.201, 33.499, &[]),
        ("e1026-ep4", 0.0, 3.496, &[]),
    ] {
        let (racer, cops) = official_poses(&poses.join(format!("{episode}.tsv")));
        let newest = |track: &Track, t: f64| {
            let i = track.partition_point(|s| s.0 <= t);
            (i > 0 && t - track[i - 1].0 < 1.0).then(|| track[i - 1])
        };
        let mut meter = Meter::default();
        let mut resisted = Vec::new();
        let mut tick = (from * 30.0).ceil() as i64;
        while (tick as f64) / 30.0 <= to {
            let now = tick as f64 / 30.0;
            tick += 1;
            let Some((_, at, speed)) = newest(&racer, now) else {
                continue;
            };
            let near: Vec<Cop> = cops
                .iter()
                .filter_map(|(id, track)| {
                    let (_, p, s) = newest(track, now)?;
                    let d = p.iter().zip(at).map(|(a, b)| (a - b).powi(2)).sum::<f32>();
                    Some(Cop {
                        id: *id,
                        distance_squared: d,
                        speed: s,
                    })
                })
                .collect();
            for event in meter.frame(now, speed, &near) {
                if event == (Event::Ended { resisted: true }) {
                    resisted.push(now);
                }
            }
        }
        assert_eq!(resisted.len(), official.len(), "{episode}: {resisted:?}");
        for (ours, official) in resisted.iter().zip(official) {
            assert!(
                (-0.3..=0.1).contains(&(ours - official)),
                "{episode}: ours {ours}, official {official}"
            );
        }
    }
}
