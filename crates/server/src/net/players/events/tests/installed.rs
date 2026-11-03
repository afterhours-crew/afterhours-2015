// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Start-to-finish check of every prepared installed event through the
//! listener's event path, in the installed world tree. Crossings are
//! synthesised from the authored checkpoint points at a fixed speed; the
//! client's sequence reports are constructed. Gated on `AFTERHOURS_GAME_DIR`
//! (see `event_logic::installed_tests`). This drives the server alone: it is
//! not a client conformance run and proves nothing about the game.
use super::*;
use crate::event_logic::installed_tests::{Installed, installed};
use nfs_world::replication::players::Request;

/// Synthetic driving speed between authored checkpoint points (m/s).
const SPEED: f64 = 30.;

pub(super) struct World {
    players: Players,
    participant: u16,
    car: u16,
    population: crate::vehicle_content::population::Population,
    rivals: crate::rival_content::population::Population,
}

/// The installed genesis scene tree with one human participant and Actor.
pub(super) fn world(
    installed: &mut Installed,
    prepared: &event_logic::catalog::prepare::Prepared,
) -> World {
    use nfs_world::{
        content::bindings::Bindings,
        replication::sublevel::{Rpc, genesis},
    };
    let generated = &installed.generated;
    let scenes = nfs_content::scenes::Catalog::load(&generated.scene_catalog).unwrap();
    let content =
        crate::content::WorldContent::load_with_scenes(&generated.world_content, Some(&scenes))
            .unwrap();
    let messages = content.generate().unwrap();
    let bindings = Bindings::from_messages(&messages).unwrap();
    let profiles = content.scene_profiles.as_ref().unwrap();
    let roles = content.roles.as_ref().unwrap();
    let mut players = Players::default();
    let tree = genesis::tree(
        Rpc {
            selector: 0,
            serial: Serial::new(0).unwrap(),
        },
        &bindings,
        profiles,
        &roles.traffic,
    )
    .unwrap();
    players.create_scene_tree(tree, profiles).unwrap();
    players.enable_player_manager().unwrap();
    let player = players
        .create(
            HOST_SELECTOR as u8,
            fixture::PERSONA,
            Request {
                name: b"Driver".to_vec(),
                flag: false,
                slot: 0,
            },
        )
        .unwrap()
        .unwrap()
        .id;
    let participant = players
        .join(HOST_SELECTOR as u8, fixture::PERSONA, player)
        .unwrap()
        .unwrap()
        .id;
    players
        .create_actor(HOST_SELECTOR as u8, fixture::PERSONA, participant)
        .unwrap();
    let mut population = crate::vehicle_content::population::Population::new(&messages).unwrap();
    // A real chassis for the human: the schema of the first authored opponent.
    let ai = prepared
        .contents()
        .find_map(|c| c.ai())
        .expect("a prepared event with opponents");
    let before = population.registrations().clone();
    let mut registry = before.clone();
    let car = crate::event_ai::tests::human_car(
        ai,
        &mut players,
        &mut registry,
        HOST_SELECTOR as u8,
        fixture::PERSONA,
        participant,
    );
    population.update_registrations(&before, registry).unwrap();
    let rival_data = nfs_content::rivals::Content::load(&generated.rival_content).unwrap();
    let graph = Arc::new(installed.index.road_graph().unwrap());
    let rivals = crate::rival_content::population::Population::new(
        &bindings,
        Arc::new(
            crate::rival_content::Content::new(
                rival_data,
                installed.vehicles.clone(),
                &installed.items,
            )
            .unwrap()
            .with_graph(graph),
        ),
    )
    .unwrap()
    .with_limit(Some(0));
    World {
        players,
        participant,
        car,
        population,
        rivals,
    }
}

/// What one run observed, for the report and the family assertions.
#[derive(Debug, Default)]
pub(super) struct Run {
    pub opponents: usize,
    pub crossings: usize,
    pub position: Option<i32>,
    pub race_ms: Option<i32>,
    pub credits: usize,
    /// Game-mode calls on the human participant, by (selector, method), in order.
    pub calls: Vec<(u16, u32)>,
}

pub(super) fn harness(world: &World, content: Arc<event_logic::Content>) -> Harness {
    let mut listener = PlayerListener::new(fixture::PERSONA);
    listener.players = world.players.clone();
    listener.population = Some(world.population.clone());
    listener.rival_population = Some(world.rivals.clone());
    listener.events = Some(Arc::new(content.as_ref().clone().into()));
    listener.replication_origin_ms = Some(0);
    let car = world.car;
    listener.world_cars.insert(car, (world.participant, true));
    // The car waits where the intro would leave it: the intro's waypoint, or
    // the first authored grid slot, or the first checkpoint.
    let event = content.event();
    let place = content
        .sequence(content.intro_sequence())
        .ok()
        .and_then(|s| s.goto)
        .map(|g| g.point)
        .or_else(|| event.ai.spawns.first().map(|s| s.position))
        .unwrap_or(event.game_mode.checkpoint_points[0]);
    let mut physics = listener
        .players
        .vehicle_physics(HOST_SELECTOR as u8, fixture::PERSONA, car)
        .unwrap();
    physics.position =
        nfs_world::replication::vehicle::Vector::from_position(place, [0.; 3], 7).unwrap();
    listener
        .players
        .set_vehicle_physics(HOST_SELECTOR as u8, fixture::PERSONA, car, physics)
        .unwrap();
    let thresholds = nfs_services::reputation::Thresholds::new(vec![0, 5000]).unwrap();
    listener.logic = Some(Arc::new(
        crate::garage_logic::GarageLogic::from_json_with_reputation(
            &crate::garage_logic::tests::presentation_json(),
            Some(thresholds),
        )
        .unwrap(),
    ));
    let humans = listener.players.player_participants().count();
    content
        .invitation_update(&mut listener.players, humans)
        .unwrap();
    let mut state = listener.event_state.clone();
    let mut out = Out::default();
    listener
        .event_join(
            &content,
            &listener.players,
            &mut state,
            world.participant,
            &mut out,
        )
        .unwrap();
    listener.event_state = state;
    listener.pending_rpcs.extend(out.rpcs);
    Harness {
        listener,
        participant: world.participant,
        car,
        content,
    }
}

fn endpoint(h: &Harness, key: u32, serializer: usize) -> (u16, u16) {
    h.world()
        .scene_endpoint(key, serializer)
        .unwrap_or_else(|| panic!("scene {key} serializer {serializer} is not in the world"))
}

fn start_crossing(h: &Harness) -> Input {
    let event = h.content.event();
    let (scene, selector) = endpoint(h, event.scene_content_key, event.start_volume);
    let t = 12.5f64.to_bits();
    rpc(
        &[scene, h.participant],
        selector,
        2,
        &[(t >> 32, 32), (t & 0xffff_ffff, 32), (0, 32), (0, 7)],
    )
}

fn crossing(h: &Harness, checkpoint: usize, seconds: f64) -> Input {
    let (key, serializer) = h.content.event().game_mode.checkpoints[checkpoint];
    let (scene, selector) = endpoint(h, key, serializer);
    let t = seconds.to_bits();
    rpc(
        &[scene, h.car],
        selector,
        2,
        &[(t >> 32, 32), (t & 0xffff_ffff, 32), (0, 7)],
    )
}

/// The human participant's game-mode calls in a delivery.
fn own_calls(h: &Harness, delivered: &Delivered) -> Vec<(u16, u32)> {
    let gm = h.listener.event_state.entries[&h.participant]
        .race
        .as_ref()
        .map(|r| r.game_mode);
    delivered
        .calls()
        .into_iter()
        .filter(|(target, _, _, reference)| {
            Some(*target) == gm && *reference == Some(h.participant)
        })
        .map(|(_, selector, method, _)| (selector, method))
        .collect()
}

fn selector(h: &Harness, state: Gm) -> u16 {
    event_logic::selector(h.content.game_mode_layout(), h.content.state(state)).unwrap()
}
fn spawner(h: &Harness, name: &str) -> u16 {
    event_logic::selector(
        h.content.game_mode_layout(),
        h.content.spawner(name).unwrap(),
    )
    .unwrap()
}

fn step(h: &mut Harness, inputs: Vec<Input>, run: &mut Run, now: &mut u64) -> Delivered {
    *now += 100;
    let delivered = h.run(*now, inputs);
    run.calls.extend(own_calls(h, &delivered));
    delivered
}

/// Drive one prepared event from the start volume to the departure and
/// assert the official order of the human's state calls (E994/E1284).
pub(super) fn drive(world: &World, content: Arc<event_logic::Content>) -> Run {
    let id = content.event().game_mode_id.clone();
    let mut h = harness(world, content);
    let mut run = Run::default();
    let mut now = 1_000;
    let input = start_crossing(&h);
    step(&mut h, vec![input], &mut run, &mut now);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    assert_eq!(area.len(), 3, "{id}: start-area logics");
    step(&mut h, vec![logic(START, area[1])], &mut run, &mut now);
    assert!(h.race().phase == Phase::Intro, "{id}: started");
    run.opponents = h.race().ai.as_ref().map_or(0, |g| g.racers.members.len());
    assert_eq!(
        run.opponents,
        h.content.event().ai.spawns.len(),
        "{id}: the authored grid"
    );
    step(&mut h, vec![], &mut run, &mut now);
    let intro = h.race().sequence.unwrap().1;
    step(&mut h, vec![logic(INTRO_READY, intro)], &mut run, &mut now);
    let input = h.completed(intro);
    step(&mut h, vec![input], &mut run, &mut now);
    assert_eq!(h.race().phase, Phase::Countdown, "{id}: countdown");
    step(&mut h, vec![], &mut run, &mut now);
    if h.content.family().countdown_sequence() {
        let countdown = h.race().sequence.unwrap().1;
        let input = h.completed(countdown);
        step(&mut h, vec![input], &mut run, &mut now);
        step(&mut h, vec![], &mut run, &mut now);
    } else {
        assert!(h.race().sequence.is_none(), "{id}: no countdown sequence");
    }
    assert_eq!(h.race().phase, Phase::Racing, "{id}: racing");
    let start = h.race().start.unwrap();
    let event = h.content.event().clone();
    let points = &event.game_mode.checkpoint_points;
    let n = points.len();
    let laps = usize::from(event.game_mode.laps);
    let mut seconds = start;
    let mut position = points[0];
    for i in 0..n * laps {
        let target = points[i % n];
        let d: f32 = (0..3)
            .map(|k| (target[k] - position[k]).powi(2))
            .sum::<f32>()
            .sqrt();
        seconds += (f64::from(d) / SPEED).max(1.);
        position = target;
        // A DNF deadline must never pass between synthetic crossings.
        assert!(
            h.race().deadline.is_some_and(|d| seconds < d),
            "{id}: crossing {i} at {seconds} after the DNF deadline"
        );
        now = (seconds * 1000.) as u64;
        let input = crossing(&h, i % n, seconds);
        let delivered = step(&mut h, vec![input], &mut run, &mut now);
        let progress = delivered.rpcs.iter().find_map(|r| match r {
            HostRpc::GameMode(c) => match c.arguments {
                Arguments::Progress {
                    passed, next, lap, ..
                } if c.reference == Some(h.participant) => Some((passed, next, lap)),
                _ => None,
            },
            _ => None,
        });
        let expected = (
            (i % n) as u32,
            ((i + 1) % n) as u32,
            ((i + 1) / n + 1) as u32,
        );
        assert_eq!(progress, Some(expected), "{id}: crossing {i} progress");
        run.crossings += 1;
    }
    let finish = h.race().finish.unwrap_or_else(|| panic!("{id}: finished"));
    run.position = Some(finish.position);
    run.race_ms = Some(finish.race_ms);
    assert_eq!(finish.position, 1, "{id}: opponents never crossed");
    run.credits = h.listener.scoring_state.pending_awards.len();
    assert_eq!(run.credits, 1, "{id}: one durable credit");
    step(&mut h, vec![], &mut run, &mut now);
    now += 200;
    step(&mut h, vec![], &mut run, &mut now);
    let outro = h.race().sequence.unwrap().1;
    step(&mut h, vec![logic(OUTRO_READY, outro)], &mut run, &mut now);
    let input = h.completed(outro);
    step(&mut h, vec![input], &mut run, &mut now);
    now += 200;
    // A configured storage worker commits the credit; mark it as it would.
    let batch = h.race().credit_batch.unwrap();
    h.listener.event_credit_committed(h.participant, batch);
    step(&mut h, vec![], &mut run, &mut now);
    assert!(h.race().awaiting_leave, "{id}: departure requested");
    let leave = h.leave();
    let gm = h.race().game_mode;
    let left = step(&mut h, vec![leave], &mut run, &mut now);
    assert!(left.deleted().contains(&gm), "{id}: game mode deleted");
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none(),
        "{id}: race released"
    );
    // Opponents are handed to the director at completion (authored
    // GiveIndividualToDirectorAtCompletion), never more than the grid.
    assert!(
        h.listener.players.ai_count() <= run.opponents,
        "{id}: opponents after departure"
    );
    // The official order of the human's state calls.
    let order = [
        (spawner(&h, h.content.intro_sequence()), 1),
        (selector(&h, Gm::Countdown), 0),
        (selector(&h, Gm::Countdown), 1),
        (selector(&h, Gm::Waypoints), 0),
        (selector(&h, Gm::Waypoints), 1),
        (spawner(&h, names::OUTRO_SEQUENCE), 0),
        (spawner(&h, names::OUTRO_SEQUENCE), 1),
        (selector(&h, Gm::Final), 0),
    ];
    let mut cursor = run.calls.iter();
    for wanted in order {
        assert!(
            cursor.any(|c| *c == wanted),
            "{id}: {wanted:?} missing or out of order in {:?}",
            run.calls
        );
    }
    run
}

#[test]
fn every_prepared_sprint_runs_start_to_finish_in_the_official_order() {
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = installed.family(event_logic::request::SPRINT_MODE);
    let prepared = installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    let world = world(&mut installed, &prepared);
    let mut checked = 0;
    for content in prepared.contents() {
        let run = drive(&world, Arc::new(content.clone()));
        eprintln!(
            "{}: {} opponents, {} crossings, {} ms, calls {}",
            content.event().game_mode_id,
            run.opponents,
            run.crossings,
            run.race_ms.unwrap_or(0),
            run.calls.len()
        );
        checked += 1;
    }
    assert_eq!(checked, 65);
}

#[test]
fn every_prepared_circuit_runs_its_laps_start_to_finish_in_the_official_order() {
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = installed.family(event_logic::request::CIRCUIT_MODE);
    let prepared = installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    let world = world(&mut installed, &prepared);
    let mut checked = 0;
    for content in prepared.contents() {
        let run = drive(&world, Arc::new(content.clone()));
        let event = content.event();
        assert_eq!(
            run.crossings,
            event.game_mode.checkpoints.len() * usize::from(event.game_mode.laps),
            "{}: every lap's crossings",
            event.game_mode_id
        );
        eprintln!(
            "{}: {} opponents, {} laps, {} crossings, {} ms",
            event.game_mode_id,
            run.opponents,
            event.game_mode.laps,
            run.crossings,
            run.race_ms.unwrap_or(0)
        );
        checked += 1;
    }
    assert_eq!(checked, 24);
}

/// Every prepared time-trial-mode event: no countdown sequence, no standings
/// or finish state, no departure calls after the leave; judged against its
/// target (the synthetic drive beats or misses it, both are credited once).
#[test]
fn every_prepared_time_trial_runs_start_to_finish_in_the_official_order() {
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = installed.family(event_logic::request::TIME_TRIAL_MODE);
    let prepared = installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let mut checked = 0;
    for content in prepared.contents() {
        let run = drive(&world, Arc::new(content.clone()));
        let event = content.event();
        let target = event.game_mode.target_time.unwrap();
        eprintln!(
            "{}: {} opponents, {} crossings, {} ms against {} s",
            event.game_mode_id,
            run.opponents,
            run.crossings,
            run.race_ms.unwrap_or(0),
            target
        );
        // E1284 time_trial_027: result reporting s24, no finish state, no
        // standings, no root secondary state.
        assert!(
            content.has_state(Gm::ResultReporting)
                && !content.has_state(Gm::Finish)
                && !content.has_state(Gm::Positions)
                && !content.has_state(Gm::Main),
            "{}",
            event.game_mode_id
        );
        checked += 1;
    }
    assert_eq!(checked, 36);
}
