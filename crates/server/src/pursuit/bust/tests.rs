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
#[test]
fn a_stopped_racer_next_to_a_stopped_cop_is_busted_in_four_seconds() {
    let mut meter = Meter::default();
    let events = run(&mut meter, 604.8, 612.0, |now| {
        let racer = if now < 604.85 { mph(10.0) } else { mph(1.6) };
        (
            racer,
            vec![Cop {
                id: 2811,
                distance: 2.51,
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
#[test]
fn a_racer_driving_off_ends_the_busting_and_the_meter_drains() {
    let mut meter = Meter::default();
    let cop = |d| Cop {
        id: 4515,
        distance: d,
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
#[test]
fn more_cops_fill_faster_and_far_or_moving_cops_never_join() {
    let mut meter = Meter::default();
    let events = run(&mut meter, 0.0, 10.0, |_| {
        (
            0.0,
            vec![
                Cop {
                    id: 1,
                    distance: 3.0,
                    speed: 0.0,
                },
                Cop {
                    id: 2,
                    distance: 9.0,
                    speed: 0.0,
                },
                Cop {
                    id: 3,
                    distance: 16.0,
                    speed: 0.0,
                },
                Cop {
                    id: 4,
                    distance: 5.0,
                    speed: mph(6.0),
                },
            ],
        )
    });
    // 0.25 * 1.2 = 0.3/s: full after 3.4 s of frames (0.1 s each).
    assert_eq!(events, [(0.0, Event::Started), (3.4, Event::Busted)]);
    assert_eq!(meter.busting(), &BTreeSet::from([1, 2]));
}
