// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Installed-content coverage of the race navigation query and the authored
//! story rosters (E1280 opponent-difficulty lane). Gated on
//! `AFTERHOURS_GAME_DIR`; without it every test prints "skipped" and passes
//! without asserting anything about the installation.
use super::*;
use nfs_content::{Options, assets::AssetIndex, events::GameMode};
use nfs_world::{race_pacing, race_progress, road_distance::Location};
use std::path::Path;

const STEP: f32 = 10.;
/// The most installation indexes the every-sprint-route test loads with.
const LOADERS: usize = 8;

fn index() -> Option<AssetIndex> {
    let dir = nfs_content::installed_fixture::game_dir()?;
    Some(AssetIndex::open(Path::new(&dir), &Options::default()).unwrap())
}

struct Course {
    id: String,
    mode: GameMode,
    /// The first opponent grid slot; None for a course without a roster.
    grid: Option<[f32; 3]>,
    roster: Option<nfs_content::events::ai::Roster>,
}

fn sprint(index: &mut AssetIndex, id: &str) -> Course {
    let availability = index.event_availability().unwrap();
    sprint_of(index, &availability, id)
}

/// [`sprint`] with the index's availability already discovered (the
/// discovery walks the whole level; a test that loads many courses from one
/// index runs it once for that index).
fn sprint_of(
    index: &mut AssetIndex,
    availability: &nfs_content::events::discovery::Availability,
    id: &str,
) -> Course {
    let entry = availability
        .entries
        .iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id} is not an available event"));
    let context = crate::event_logic::request::sprint(entry).unwrap();
    let resolved = index.event_request(&context).unwrap();
    let event = index.event(&resolved).unwrap();
    Course {
        id: id.into(),
        grid: event.ai.spawns.first().map(|s| s.position),
        roster: Some(event.ai.clone()),
        mode: event.game_mode,
    }
}

fn prologue(index: &mut AssetIndex) -> Course {
    let mode = nfs_content::events::intro::extract(
        index,
        "gameplay/progression/intro/introracegamemode",
        Some("gameplay/progression/intro/introracespikeandamy"),
    )
    .unwrap();
    Course {
        id: "gameplay/progression/intro/introracegamemode (spike and amy)".into(),
        mode: mode.game_mode,
        grid: None,
        roster: None,
    }
}

fn chord_samples(a: [f32; 3], b: [f32; 3]) -> Vec<[f32; 3]> {
    let d: f32 = (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f32>().sqrt();
    let n = (d / STEP).ceil().max(1.) as usize;
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
        })
        .collect()
}

/// Every authored checkpoint, every road-path sample between them and every
/// straight-chord sample resolves to a road location; the distance to the next
/// checkpoint and the measured remaining distance fall monotonically along the
/// road path; `measure` reports no location miss anywhere on the course.
fn cover(network: &Arc<Network>, course: &Course) -> usize {
    let points = &course.mode.checkpoint_points;
    let nav = Navigation::new(
        network.clone(),
        points,
        course.mode.laps,
        course.mode.pacing.clone(),
    )
    .unwrap();
    let locations: Vec<Location> = points
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            network
                .locate(p)
                .unwrap()
                .unwrap_or_else(|| panic!("{}: checkpoint {i} {p:?} off road", course.id))
        })
        .collect();
    let start = course.grid.unwrap_or(points[0]);
    let route = nav.start(start).unwrap();
    let participant = 7;
    let mut progress =
        race_progress::Race::new(points.len(), course.mode.laps, &[participant], 0.).unwrap();
    let (mut chord_misses, mut road_samples, mut chord_count) = (0usize, 0usize, 0usize);
    let mut switches = 0usize;
    let mut missed_legs = Vec::new();
    let mut last_remaining = i32::MAX;
    let mut legs = Vec::new();
    for i in 0..points.len() {
        let from = if i == 0 {
            network.locate(start).unwrap().unwrap()
        } else {
            locations[i - 1]
        };
        let target = network.prepare_target(locations[i]).unwrap();
        let samples = network
            .path_locations(from, &target, STEP)
            .unwrap()
            .unwrap_or_else(|| panic!("{}: no road route into checkpoint {i}", course.id));
        let (mut last_route, mut last_distance) = (f32::INFINITY, f32::INFINITY);
        for (k, on_route) in samples.iter().enumerate() {
            let sample = on_route.point();
            // Along the route's own lanes the distance falls monotonically.
            let route_distance = network.distance(*on_route, &target).unwrap().unwrap();
            assert!(
                route_distance <= last_route + 1.,
                "{}: route distance to checkpoint {i} rose {last_route} -> {route_distance} at sample {k}",
                course.id
            );
            last_route = route_distance;
            let location = network.locate(sample).unwrap().unwrap_or_else(|| {
                panic!(
                    "{}: road sample {k} before checkpoint {i} off road",
                    course.id
                )
            });
            let distance = network.distance(location, &target).unwrap().unwrap();
            let switched = junction_switch(network, *on_route, location);
            switches += usize::from(switched);
            assert!(
                switched || distance <= last_distance + 1.,
                "{}: distance to checkpoint {i} rose {last_distance} -> {distance} at sample {k}",
                course.id
            );
            last_distance = distance;
            if nav.config.is_some() {
                let measured = nav
                    .measure(
                        &route,
                        &progress,
                        &[Sample {
                            participant,
                            position: sample,
                            base_skill: 0.5,
                        }],
                        Some(participant),
                    )
                    .unwrap();
                assert!(
                    measured.misses.is_empty(),
                    "{}: measure missed at sample {k} before checkpoint {i}",
                    course.id
                );
                let remaining = measured.remaining[0].1;
                assert!(
                    switched || remaining <= last_remaining.saturating_add(1_000),
                    "{}: remaining rose {last_remaining} -> {remaining} mm at sample {k} before checkpoint {i}",
                    course.id
                );
                last_remaining = remaining;
            }
        }
        road_samples += samples.len();
        legs.push((
            i,
            samples.len(),
            network.distance(from, &target).unwrap().unwrap(),
        ));
        if i > 0 {
            for sample in chord_samples(points[i - 1], points[i]) {
                chord_count += 1;
                if network.locate(sample).unwrap().is_none() {
                    chord_misses += 1;
                    missed_legs.push(i);
                }
            }
        }
        progress.cross(participant, i, i as f64 + 1.).unwrap();
    }
    eprintln!(
        "{}: {} checkpoints, {} road samples ({} junction lane switches), {} chord samples ({} chord misses), legs {:?}",
        course.id,
        points.len(),
        road_samples,
        switches,
        chord_count,
        chord_misses,
        legs
    );
    let expected: &[usize] = KNOWN_CHORD_MISSES
        .iter()
        .find(|(id, _)| *id == course.id)
        .map_or(&[], |(_, legs)| legs);
    assert_eq!(
        missed_legs, expected,
        "{}: straight-chord samples off road (legs with a miss, one entry per sample)",
        course.id
    );
    switches
}

/// Straight-chord samples that no road can locate, by course and leg (one
/// entry per missed sample). sprint_race_029's last leg (checkpoint 25 to 26,
/// 819 m straight, 900 m by road) passes 127 m from the nearest road at its
/// 25th of 83 samples: no road lane (layer other than 0) is registered in the locate grid's
/// neighbouring 100 m cells there, so the query has no candidate. No car on a
/// road can be at that point. Found 2026-11-03, after the junction switches
/// stopped hiding it; any other miss fails.
const KNOWN_CHORD_MISSES: [(&str, &[usize]); 1] = [("gameplay/gamemodes/sprint_race_029", &[26])];

/// The nearest-road query placed a sample of the route on another lane that
/// leaves a junction node the route passes: the route location and the
/// located point are both within two sample steps of the shared node (the two
/// samples on either side of it). The road
/// distance from there runs back through the node, so it can exceed the
/// previous sample's (sprint_race_029 before checkpoint 8, 035 before 5, 043
/// before 48; `cover-diag-r11.log`). Anywhere else a rise is a failure.
fn junction_switch(network: &Network, on_route: Location, located: Location) -> bool {
    let (Some(route_lane), Some(located_lane)) = (
        network.lane(on_route.segment()),
        network.lane(located.segment()),
    ) else {
        return false;
    };
    if route_lane == located_lane {
        return false;
    }
    let route_nodes = network.endpoint_distances(on_route).unwrap();
    let located_nodes = network.endpoint_distances(located).unwrap();
    let near = 2. * STEP;
    route_nodes.iter().any(|&(node, to_route)| {
        to_route <= near
            && located_nodes
                .iter()
                .any(|&(other, to_located)| other == node && to_located <= near)
    })
}

#[test]
fn installed_sprint_007_and_prologue_routes_locate_every_sample_and_measure_monotonically() {
    let Some(mut index) = index() else { return };
    let network = Arc::new(index.road_distance().unwrap());
    for course in [
        sprint(&mut index, "gameplay/gamemodes/sprint_race_007"),
        sprint(&mut index, "gameplay/gamemodes/sprint_race_007_nar"),
        prologue(&mut index),
    ] {
        cover(&network, &course);
    }
}

/// Every authored sprint course (normal, narrative and prestige variants that
/// share a route are covered once). Long and wide courses (sprint_race_039's
/// 104 checkpoints, 024's 77) must locate and measure like the captured ones.
/// A course that fails is reported by name; none may fail.
#[test]
fn installed_every_sprint_route_locates_every_sample_and_measures_monotonically() {
    let Some(mut index) = index() else { return };
    let network = Arc::new(index.road_distance().unwrap());
    let ids: Vec<_> = index
        .event_availability()
        .unwrap()
        .entries
        .into_iter()
        .filter(|e| e.game_mode == crate::event_logic::request::SPRINT_MODE)
        .map(|e| e.id)
        .collect();
    assert_eq!(ids.len(), 65);
    // Every id is loaded, as before; the loads are shared between worker
    // threads, each with an installation index of its own (the first uses
    // the one opened above), and put back in authored order.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let loaded = std::sync::Mutex::new(Vec::new());
    let load = |index: &mut AssetIndex| {
        let availability = index.event_availability().unwrap();
        loop {
            let at = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let Some(id) = ids.get(at) else { break };
            let course = sprint_of(index, &availability, id);
            loaded.lock().unwrap().push((at, course));
        }
    };
    let workers = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(LOADERS);
    std::thread::scope(|scope| {
        for _ in 1..workers {
            scope.spawn(|| load(&mut self::index().expect("the game directory is set")));
        }
        load(&mut index);
    });
    let mut loaded = loaded.into_inner().unwrap();
    loaded.sort_unstable_by_key(|(at, _)| *at);
    assert_eq!(loaded.len(), ids.len(), "every sprint id is loaded");
    let mut routes = Vec::new();
    let mut courses = Vec::new();
    for (_, course) in loaded {
        let route: Vec<_> = course
            .mode
            .checkpoint_points
            .iter()
            .map(|p| p.map(f32::to_bits))
            .collect();
        if routes.contains(&route) {
            continue;
        }
        routes.push(route);
        courses.push(course);
    }
    // The distinct routes are covered on worker threads (the network is
    // shared read-only); each worker takes the next course in authored order.
    // Every course is covered exactly once, and a failing course is reported
    // by name in authored order, as when they ran one after another.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failed = std::sync::Mutex::new(Vec::new());
    let network = &network;
    let covered = std::sync::atomic::AtomicUsize::new(0);
    let workers = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(courses.len());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let at = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some(course) = courses.get(at) else { break };
                    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        cover(network, course)
                    }))
                    .is_err()
                    {
                        failed.lock().unwrap().push(at);
                    }
                    covered.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
            });
        }
    });
    assert_eq!(
        covered.into_inner(),
        routes.len(),
        "every distinct sprint route is covered"
    );
    let mut failed = failed.into_inner().unwrap();
    failed.sort_unstable();
    let failures: Vec<_> = failed.iter().map(|&at| courses[at].id.clone()).collect();
    eprintln!(
        "{} distinct sprint routes; failing: {failures:?}",
        routes.len()
    );
    assert!(failures.is_empty(), "failing sprint routes: {failures:?}");
}

/// The three courses whose located road distance rose before 2026-11-03
/// (sprint_race_029 3.6 m before checkpoint 8, 035 7.2 m before 5, 043 2.2 m
/// before 48). Each rise is a junction lane switch: the sample lies on the
/// route lane a few metres from a node, and the nearest-road query picks a
/// lane leaving that node (029/043 node 936: route lane 1303, located lane
/// 1296; 035 node 621: route lane 846, located lane 844). Along the route the
/// distance falls monotonically on all three.
#[test]
fn installed_029_035_043_rises_are_junction_lane_switches() {
    let Some(mut index) = index() else { return };
    let network = Arc::new(index.road_distance().unwrap());
    for id in [
        "gameplay/gamemodes/sprint_race_029",
        "gameplay/gamemodes/sprint_race_035",
        "gameplay/gamemodes/sprint_race_043",
    ] {
        let course = sprint(&mut index, id);
        assert!(
            cover(&network, &course) > 0,
            "{id}: no junction lane switch"
        );
    }
}

/// E1278 capture, first career race (mode 649 at 99996 ms): participant 636
/// (26-byte name, Actor words [2, 8]) plus four 27-byte generic racers with
/// words [9, 3], [14, 3], [12, 3], [6, 3]; second race (mode 3349 at 663296
/// ms): one opponent, Actor words [2, 8]. The authored rosters match that
/// capture without any condition on the priority spawn.
#[test]
fn installed_story_rosters_match_the_e1278_capture_amy_plus_four_then_amy_alone() {
    let Some(mut index) = index() else { return };
    let first = sprint(&mut index, "gameplay/gamemodes/sprint_race_007_nar");
    let roster = first.roster.unwrap();
    assert_eq!(roster.spawns.len(), 5);
    let amy = &roster.spawns[0];
    assert_eq!(amy.personas.len(), 1);
    let persona = &roster.personas[amy.personas[0]];
    assert_eq!(persona.name, "ID_NARRATIVE_AIPERSONA_AMY");
    assert_eq!(persona.name.len(), 26);
    assert_eq!((persona.provider_index, persona.personality_index), (2, 8));
    assert!(amy.ignore_availability);
    assert_eq!(roster.pacing_skills[amy.personas[0]], Some(0.5));
    for spawn in &roster.spawns[1..] {
        assert_eq!(spawn.personas.len(), 18);
        for &p in &spawn.personas {
            let persona = &roster.personas[p];
            assert_eq!(persona.name.len(), 27, "{}", persona.name);
            assert!(persona.name.starts_with("ID_AIPERSONA_EVENT_CAR_"));
            assert_eq!(persona.personality_index, 3);
            assert_eq!(roster.pacing_skills[p], Some(0.5));
        }
    }
    let second = sprint(&mut index, "gameplay/gamemodes/sprint_race_034_nar");
    let roster = second.roster.unwrap();
    assert_eq!(roster.spawns.len(), 1);
    let persona = &roster.personas[roster.spawns[0].personas[0]];
    assert_eq!(persona.name, "ID_NARRATIVE_AIPERSONA_AMY");
    assert_eq!((persona.provider_index, persona.personality_index), (2, 8));
}

/// Documented divergence, not a gate: our rank-1 creation value against the
/// official 0.5016 (race 1, bits 1056991450) and 0.5019 (ordinary replay,
/// 1056995952); ranks 2–5 must still equal the official creation values.
/// Prints the target difference in metres the authored schedule needs for
/// each official rank-1 value.
#[test]
fn installed_sprint_007_rank_one_creation_value_divergence_is_reported() {
    let Some(mut index) = index() else { return };
    let course = sprint(&mut index, "gameplay/gamemodes/sprint_race_007_nar");
    let config = course.mode.pacing.clone().unwrap();
    let roster = course.roster.unwrap();
    let network = Arc::new(index.road_distance().unwrap());
    let nav = Navigation::new(
        network.clone(),
        &course.mode.checkpoint_points,
        course.mode.laps,
        Some(config.clone()),
    )
    .unwrap();
    let route = nav.start(roster.spawns[0].position).unwrap();
    let total = route.total_distance();
    let distances: Vec<f32> = roster
        .spawns
        .iter()
        .map(|s| {
            let d = nav.distance(s.position, 0).unwrap().unwrap();
            route.progress(0, 1, d).unwrap()
        })
        .collect();
    // The human at the leader's slot, then the five grid slots in order.
    let members: Vec<race_pacing::Member> = (0..6)
        .map(|i| race_pacing::Member {
            participant: 100 + i as u16,
            lap: 1,
            passed: 0,
            crossing_seconds: 0.,
            remaining_lap: total,
            distance: if i == 0 {
                distances[0]
            } else {
                distances[i - 1]
            },
            base_skill: 0.5,
        })
        .collect();
    let slots = config
        .evaluate_members_detailed(&members, Some(100), total)
        .unwrap();
    eprintln!(
        "grid slot progress {distances:?}; values at the slots {:?}",
        slots
            .iter()
            .map(|e| (e.value, e.value.to_bits(), e.difference))
            .collect::<Vec<_>>()
    );
    // The official creation values arise with every car level with the human.
    let level: Vec<race_pacing::Member> = members
        .iter()
        .map(|m| race_pacing::Member { distance: 0., ..*m })
        .collect();
    let values = config
        .evaluate_members_detailed(&level, Some(100), total)
        .unwrap();
    eprintln!(
        "values with every car level {:?}",
        values
            .iter()
            .map(|e| (e.value, e.value.to_bits(), e.difference))
            .collect::<Vec<_>>()
    );
    for official in [1056991450u32, 1056995952] {
        let wanted = f32::from_bits(official);
        let (mut lo, mut hi) = (-250f32, 250f32);
        for _ in 0..60 {
            let mid = (lo + hi) / 2.;
            let value = config
                .evaluate(
                    5,
                    1,
                    race_pacing::Progress {
                        distance: mid,
                        total_distance: total,
                        reference_distance: 0.,
                        base_skill: 0.5,
                    },
                )
                .unwrap();
            if value > wanted {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        eprintln!(
            "official rank-1 {wanted} (bits {official}) needs distance-minus-reference {:.2} m at creation; ours is {:.2} m giving {} (bits {})",
            (lo + hi) / 2.,
            0.,
            values[1].value,
            values[1].value.to_bits()
        );
    }
    assert_eq!(values[2].value.to_bits(), 1057030511);
    assert_eq!(values[3].value.to_bits(), 1057061679);
    assert_eq!(values[4].value.to_bits(), 1057070094);
    assert_eq!(values[5].value.to_bits(), 1057019889);
}
