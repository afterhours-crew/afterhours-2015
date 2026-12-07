// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::feature_steps;
use nfs_world::replication::{section::Section, vehicle::chassis::Controls};

#[derive(Debug, Default, PartialEq)]
struct Score {
    banked_crew: i32,
    peak_matching_speed: f32,
}

fn drive_pair(
    world: &World,
    content: &Arc<event_logic::Content>,
    scoring: &Arc<crate::scoring::Content>,
    separation: f32,
    delayed: bool,
) -> Score {
    let (mut h, mut run, mut start, _, _) = drive_to_intro_end(world, content.clone());
    let countdown = h.race().sequence.unwrap().1;
    step(&mut h, vec![], &mut run, &mut start);
    let completed = h.completed(countdown);
    step(&mut h, vec![completed], &mut run, &mut start);
    assert!(h.race().phase == Phase::Racing);
    let mut lifecycle = PlayerListener::new(fixture::PERSONA);
    enter_free_roam(&mut lifecycle, h.participant);
    h.listener.participants = lifecycle.participants;
    h.listener.free_roam_presented.insert(h.participant);
    h.listener.scoring = Some(scoring.clone());
    let rival = h.race().ai.as_ref().unwrap().racers.members[0];
    let actor = rival.selection.car_key;
    let host = HOST_SELECTOR as u8;
    let persona = fixture::PERSONA;
    let road = scoring.road().unwrap();
    let (length, origin, delta) = road
        .segments()
        .iter()
        .filter(|s| (1..=45).contains(&s.speed_limit_mph))
        .map(|s| {
            let origin = s.points[0];
            let end = s.points.last().unwrap();
            let delta: [f32; 3] = std::array::from_fn(|i| end[i] - origin[i]);
            (
                delta.iter().map(|d| d * d).sum::<f32>().sqrt(),
                origin,
                delta,
            )
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    let direction = delta.map(|d| d / length);
    let kind = scoring.event_kind(content.record_id()).unwrap();
    let node = scoring
        .program(kind)
        .unwrap()
        .nodes
        .iter()
        .position(|n| {
            n.identity.asset == "gameplay/scoring/simplespeedmatchscoringlogic"
                && n.identity.index == 1
        })
        .expect("installed matching-speed points");
    let points = nfs_world::scoring::properties::Port {
        node: node.try_into().unwrap(),
        field: nfs_world::scoring::synced::OUT,
    };
    let mut score = Score::default();
    for frame in 0u64..630 {
        let now = start + (frame * 1000).div_ceil(30);
        let speed = if (60..390).contains(&frame) { 45. } else { 0. };
        let z = frame.saturating_sub(60).min(330) as f32 * 1.5;
        let players = &mut h.listener.players;
        for (car, lead) in [(h.car, 0.), (rival.ids.vehicle, separation)] {
            let previous = if car == h.car {
                players.vehicle_physics(host, persona, car)
            } else {
                players.ai_vehicle_physics(host, persona, actor)
            }
            .unwrap();
            let mut motion = previous.decode([0.; 3]).unwrap();
            motion.position = std::array::from_fn(|i| origin[i] + direction[i] * (z + lead));
            motion.velocity = direction.map(|d| d * speed);
            motion.quaternion = [0., 0., 0., 1.];
            let physics = motion.encode([0.; 3], &Controls::new(0).unwrap()).unwrap();
            if car == h.car {
                players
                    .set_vehicle_physics(host, persona, car, physics)
                    .unwrap();
            } else {
                players
                    .set_ai_vehicle_physics(host, persona, actor, physics)
                    .unwrap();
            }
            players.record_pose(car, now).unwrap();
        }
        h.listener.scoring_state.reported.insert(h.car);
        if delayed && (100..250).contains(&frame) && frame % 5 != 0 {
            h.listener.outbound.push_entry((
                Section {
                    float_bits: None,
                    flag: false,
                    deleted: vec![],
                    setup: None,
                    records: vec![],
                },
                vec![],
            ));
        }
        h.listener.advance_scoring(now).unwrap();
        h.listener.outbound.entries.clear();
        h.listener.outbound.sections.clear();
        h.listener.outbound.rpcs.clear();
        let racer = &h.listener.scoring_state.live[&h.participant];
        let event = racer.entities.iter().find(|e| e.which == kind).unwrap();
        if let Some(nfs_world::scoring::value::Value::Float(value)) =
            event.session.read(points).unwrap()
        {
            score.peak_matching_speed = score.peak_matching_speed.max(value);
        }
        while let Some(award) = h.listener.take_award() {
            score.banked_crew += award.credit.crew;
        }
    }
    score
}

// Executes: REP-CREW-001
// Spec: REP-CREW-001
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_rep_crew_001() {
    let mut installed = installed().expect("requires AFTERHOURS_GAME_DIR");
    let prepared = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &prepared);
    let road = Arc::new(installed.index.road_network().unwrap());
    let scoring = Arc::new(
        scoring_for(&installed, &prepared)
            .as_ref()
            .clone()
            .with_road(road),
    );
    let content = Arc::new(prepared.contents().next().unwrap().clone());
    feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/rep/matching-speed.feature"
        )),
        "REP-CREW-001",
        || (Score::default(), Score::default()),
        |scores, keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "a driver and an AI rival keep matching speed within scoring distance in a solo sprint",
                ) => {
                    scores.0 = drive_pair(&world, &content, &scoring, 16., false);
                    assert!(
                        scores.0.peak_matching_speed > 0. && scores.0.banked_crew > 0,
                        "driving together earns matching-speed Crew REP"
                    );
                }
                ("When", "the driver repeats the same drive with some updates delivered late") => {
                    scores.1 = drive_pair(&world, &content, &scoring, 16., true);
                }
                (
                    "Then",
                    "the driver earns the same matching-speed score and banks the same Crew REP as with timely updates",
                ) => {
                    assert_eq!(scores.0, scores.1)
                }
                (
                    "Then",
                    "on a separate drive at the same speed, an AI rival outside scoring distance earns the driver no matching-speed REP",
                ) => {
                    let separated = drive_pair(&world, &content, &scoring, 30., true);
                    assert_eq!(separated.peak_matching_speed, 0.);
                }
                _ => return false,
            }
            true
        },
    );
}
