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
    /// The story requests queued when the result was reported.
    pub story: Vec<crate::net::items::story::Action>,
    /// The chapter counters after the result was reported
    /// (`active_invitations::counter_fork`).
    pub counters: crate::net::players::active_invitations::counter_fork::State,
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
    listener.outbound.extend_rpcs(out.rpcs);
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

pub(super) fn start_crossing(h: &Harness) -> Input {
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
    crossing_for(h, h.car, checkpoint, seconds)
}

fn crossing_for(h: &Harness, car: u16, checkpoint: usize, seconds: f64) -> Input {
    let (key, serializer) = h.content.event().game_mode.checkpoints[checkpoint];
    let (scene, selector) = endpoint(h, key, serializer);
    let t = seconds.to_bits();
    rpc(
        &[scene, car],
        selector,
        2,
        &[(t >> 32, 32), (t & 0xffff_ffff, 32), (0, 7)],
    )
}

/// Six reports at the first gate of the installed Amy story sprint must stay
/// attributable to the six respective drivers in the exported server log.
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn amy_story_sprint_logs_six_distinct_first_gate_crossings() {
    let mut installed = installed().expect("requires AFTERHOURS_GAME_DIR");
    let prepared = installed.prepare(&["gameplay/gamemodes/sprint_race_007_nar"]);
    let world = world(&mut installed, &prepared);
    let content = Arc::new(prepared.contents().next().unwrap().clone());
    let (mut h, mut run, mut now, _, _) = drive_to_intro_end(&world, content);
    let countdown = h.race().sequence.unwrap().1;
    step(&mut h, vec![], &mut run, &mut now);
    let completed = h.completed(countdown);
    step(&mut h, vec![completed], &mut run, &mut now);
    assert_eq!(h.race().phase, Phase::Racing);
    let mut grid = vec![(h.participant, h.car)];
    grid.extend(
        h.race()
            .ai
            .as_ref()
            .unwrap()
            .racers
            .members
            .iter()
            .map(|r| (r.ids.participant, r.ids.vehicle)),
    );
    assert_eq!(grid.len(), 6);
    let log = crate::diagnostics::testing::capture(|| {
        for (i, &(_, car)) in grid.iter().enumerate() {
            let at = now + 7_000 + i as u64 * 750;
            h.run(at, vec![crossing_for(&h, car, 0, at as f64 / 1000.)]);
        }
    });
    let rows: Vec<_> = log
        .lines()
        .filter(|l| l.contains("owned event checkpoint passed"))
        .collect();
    assert_eq!(rows.len(), 6, "{log}");
    for (racer, car) in grid {
        let identity = format!(
            "event_id={} racer={racer} car={car} goal=",
            h.race().event_id
        );
        let matching: Vec<_> = rows.iter().filter(|l| l.contains(&identity)).collect();
        assert_eq!(matching.len(), 1, "{identity}");
        assert!(matching[0].contains(&format!(
            "participant={} passed=0 next=1 lap=1",
            h.participant
        )));
    }
}

/// The human participant's game-mode calls in a delivery.
fn own_calls(h: &Harness, delivered: &Delivered) -> Vec<(u16, u32)> {
    let gm = h.listener.event_state.entries[&h.participant]
        .race
        .as_ref()
        .map(|r| r.game_mode);
    delivered
        .rpcs
        .iter()
        .chain(delivered.entries.iter().flat_map(|(_, before)| before))
        .filter_map(|rpc| match rpc {
            HostRpc::GameMode(call)
                if Some(call.target) == gm && call.reference == Some(h.participant) =>
            {
                Some((call.selector, call.method))
            }
            _ => None,
        })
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

pub(super) fn step(h: &mut Harness, inputs: Vec<Input>, run: &mut Run, now: &mut u64) -> Delivered {
    *now += 100;
    let delivered = h.run(*now, inputs);
    run.calls.extend(own_calls(h, &delivered));
    delivered
}

/// Drive one prepared event from the start volume to the departure and
/// assert the official order of the human's state calls (E994/E1284).
pub(super) fn drive(world: &World, content: Arc<event_logic::Content>) -> Run {
    drive_with(world, content, |_, _| {})
}

/// `drive`, with `resumed` called right after the outro completes and free
/// roam resumes (the race stays on the entry until the departure).
fn drive_with(
    world: &World,
    content: Arc<event_logic::Content>,
    mut resumed: impl FnMut(&mut Harness, u64),
) -> Run {
    let id = content.event().game_mode_id.clone();
    let (mut h, mut run, mut now, mut frame, intro) = drive_to_intro_end(world, content);
    if h.content.drag_states().is_some() {
        frame = drive_drag_pre_race(&mut h, &mut run, &mut now, &frame, intro);
    }
    assert_eq!(h.race().phase, Phase::Countdown, "{id}: countdown");
    drive_from_countdown(h, run, now, frame, &mut resumed)
}

/// From the start volume to the intro's completion: the harness, the run so
/// far, the time, the completion's delivery and the intro.
fn drive_to_intro_end(
    world: &World,
    content: Arc<event_logic::Content>,
) -> (Harness, Run, u64, Delivered, u16) {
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
    let ready = h.content.intro_ready();
    step(&mut h, vec![logic(ready, intro)], &mut run, &mut now);
    let input = h.completed(intro);
    let frame = step(&mut h, vec![input], &mut run, &mut now);
    (h, run, now, frame, intro)
}

/// From the countdown frame to the departure.
fn drive_from_countdown(
    h: Harness,
    run: Run,
    now: u64,
    frame: Delivered,
    resumed: &mut impl FnMut(&mut Harness, u64),
) -> Run {
    drive_from_countdown_at(h, run, now, frame, resumed, SPEED)
}

/// `drive_from_countdown` at a synthetic driving `speed` (m/s).
fn drive_from_countdown_at(
    h: Harness,
    run: Run,
    now: u64,
    frame: Delivered,
    resumed: &mut impl FnMut(&mut Harness, u64),
    speed: f64,
) -> Run {
    let (mut h, mut run, mut now) = drive_to_report(h, run, now, frame, resumed, speed);
    let id = h.content.event().game_mode_id.clone();
    // A story result's completion is committed by the storage worker, which
    // is not configured here: such a run ends at its result report.
    if h.race().story.is_some() {
        assert!(h.race().reporting_started, "{id}: result reporting");
        return run;
    }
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

/// From the countdown frame to the credit's commit and the result report
/// it releases: the harness (its listener holds the queued story requests
/// and the session state the report changed), the run and the time.
pub(super) fn drive_to_report(
    h: Harness,
    run: Run,
    now: u64,
    frame: Delivered,
    resumed: &mut impl FnMut(&mut Harness, u64),
    speed: f64,
) -> (Harness, Run, u64) {
    let (h, run, now, _) = drive_to_report_frame(h, run, now, frame, resumed, speed);
    (h, run, now)
}

/// `drive_to_report`, with the delivery of its last pass (the credit's
/// commit, which ends a result without a story).
pub(super) fn drive_to_report_frame(
    mut h: Harness,
    mut run: Run,
    mut now: u64,
    frame: Delivered,
    resumed: &mut impl FnMut(&mut Harness, u64),
    speed: f64,
) -> (Harness, Run, u64, Delivered) {
    let id = h.content.event().game_mode_id.clone();
    // Every family plays the countdown sequence, created stopping with the
    // human alone, and starts the route in the same frame (E1288).
    assert!(h.content.countdown_over_at_start().unwrap(), "{id}: 0 s");
    let Some((Sequence::Countdown, countdown, true)) = h.race().sequence else {
        panic!("{id}: no stopping countdown: {:?}", h.race().sequence)
    };
    let root = frame
        .sections
        .iter()
        .flat_map(|s| &s.records)
        .find(|r| r.id == countdown)
        .and_then(sequence_root);
    assert!(
        // A drag's intro is gone by its countdown, so no live sequence
        // precedes it (the official manager numbered E1285's 6; not modelled).
        matches!(&root, Some((n, members, true))
            if (*n >= 1 || h.content.drag_states().is_some()) && members == &[h.participant]),
        "{id}: countdown creation {root:?}"
    );
    let route = h.race().route.as_ref().expect("route started");
    assert_eq!(route.members()[0], h.participant, "{id}: route members");
    if run.opponents == 0 {
        assert_eq!(route.members(), &[h.participant], "{id}: lone human");
        if let Ok((nfs_world::replication::Initial::GotoWaypointGoal(goal), _)) =
            h.content.race_goal()
        {
            eprintln!(
                "{id}: lone human route goal word {} flags {:?}",
                goal.word, goal.flags
            );
        }
    }
    step(&mut h, vec![], &mut run, &mut now);
    assert_eq!(h.race().phase, Phase::Racing, "{id}: racing");
    let input = h.completed(countdown);
    let done = step(&mut h, vec![input], &mut run, &mut now);
    assert!(
        done.deleted().contains(&countdown),
        "{id}: countdown deleted"
    );
    assert!(h.race().sequence.is_none(), "{id}: countdown completed");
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
        seconds += (f64::from(d) / speed).max(1.);
        position = target;
        // A DNF deadline must never pass between synthetic crossings.
        assert!(
            h.race().deadline.is_some_and(|d| seconds < d),
            "{id}: crossing {i} at {seconds} after the DNF deadline"
        );
        now = (seconds * 1000.) as u64;
        let input = crossing(&h, i % n, seconds);
        let delivered = step(&mut h, vec![input], &mut run, &mut now);
        if matches!(
            h.content.family(),
            event_logic::Family::Sprint
                | event_logic::Family::TimeTrial
                | event_logic::Family::Drag
        ) {
            let owner = Some(h.participant);
            let gm = h.race().game_mode;
            let dnf = (gm, selector(&h, Gm::Dnf), 0, owner);
            let waypoint = (gm, selector(&h, Gm::Waypoints), 2, owner);
            let pair: Vec<_> = delivered
                .calls()
                .into_iter()
                .filter(|c| *c == dnf || *c == waypoint)
                .collect();
            assert_eq!(pair, [dnf, waypoint], "{id}: human checkpoint {i}");
        }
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
    let drag = h.content.drag_states().is_some();
    let race_logics: Vec<u16> = h
        .race()
        .logics
        .values()
        .chain(&h.race().scene)
        .copied()
        .collect();
    let ended = step(&mut h, vec![input], &mut run, &mut now);
    if drag {
        // A drag's outro-end frame deletes its race and results logics and
        // participantingamemodelogic with the outro, in ascending ghost id,
        // and keeps the mode for the departure (E1285 4150.747, outlaw-drag
        // 001 1118.884).
        let deleted = ended.deleted();
        assert!(deleted.contains(&outro), "{id}: outro end");
        for ghost in &race_logics {
            assert!(
                deleted.contains(ghost),
                "{id}: logic #{ghost} not deleted at the outro end: {deleted:?}"
            );
        }
        assert!(
            ended.sections.iter().all(|s| s.deleted.is_sorted()),
            "{id}: outro-end deletions not ascending: {:?}",
            ended
                .sections
                .iter()
                .map(|s| &s.deleted)
                .collect::<Vec<_>>()
        );
        assert!(!deleted.contains(&h.race().game_mode), "{id}: mode kept");
    }
    resumed(&mut h, now);
    now += 200;
    // A configured storage worker commits the credit; mark it as it would.
    let batch = h.race().credit_batch.unwrap();
    h.listener.event_credit_committed(h.participant, batch);
    let last = step(&mut h, vec![], &mut run, &mut now);
    run.story = h
        .listener
        .story_pending
        .iter()
        .map(|r| r.action.clone())
        .collect();
    run.counters = h.listener.active_invitations.counter_forks().clone();
    (h, run, now, last)
}

// Spec: AMY-RACE-001 (partly: drives installed sprint checkpoints through the server finish path; the client's position and waypoint display require the game)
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

/// Every prepared time-trial-mode event: the countdown sequence as in every
/// family (E1288), no standings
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
    // 36 normal and narrative variants and the six prestige variants whose
    // targets come from the prestige config.
    assert_eq!(checked, 42);
}

/// Drift scores the check gives the participants' score logics: the human
/// and each opponent in grid order. Synthetic crossings cannot drift, so the
/// scores are set in the sessions' participant store, where the score logic
/// banks them (`driftscoreresult`); the finish reads them from there.
pub(super) struct DriftScores {
    pub human: i32,
    pub opponents: Vec<i32>,
}

/// What a drift run observed.
#[derive(Debug, Default)]
pub(super) struct DriftRun {
    pub opponents: usize,
    pub position: Option<i32>,
    pub score: Option<i32>,
    pub cash: Option<u32>,
    pub rep: Option<i32>,
    /// The intro's scripted-input goals: initial and after the switch.
    pub switched: bool,
    pub story: Vec<crate::net::items::story::Action>,
    pub calls: Vec<(u16, u32)>,
    /// The score logic's standings slots at its creation (contests).
    pub holders: Vec<Option<(u16, i32)>>,
    /// Standings slot calls in the timer's tick: (selector, holder).
    pub slots: Vec<(u16, u16)>,
    /// The human and the opponents in spawn order.
    pub human: u16,
    pub members: Vec<u16>,
}

/// Start the human's and every opponent's score logic on the race's score
/// entity and put the given scores in their participant store.
pub(super) fn install_scores(
    h: &mut Harness,
    scoring: &Arc<crate::scoring::Content>,
    scores: &DriftScores,
) {
    use crate::net::players::scoring::{Entity, Live};
    let which = scoring
        .event_logic_kind(h.content.record_id())
        .expect("drift score logic attached");
    let result = scoring.drift_result(which).unwrap().clone();
    let delays = nfs_world::scoring::delay::Sequence::new();
    // Each session on the key the server starts it with: the human's on its
    // persona (`scoring_inputs`), an opponent's on its participant id
    // (`scoring::drift`); the score logic banks under that key.
    let inputs = |key: u64| nfs_world::scoring::interpreter::Inputs {
        now: 0.,
        time_scale: 1.,
        ..crate::net::players::scoring::idle_inputs(key, 0)
    };
    let human = h.listener.persona;
    let ghost = h.race().logics[&Logic::Score];
    let (mut session, _) = scoring
        .start_logic(which, &inputs(human), &delays, true)
        .unwrap();
    session
        .set_participant_properties(&[(result.clone(), scores.human)], &inputs(human))
        .unwrap();
    h.listener.scoring_state.live.insert(
        h.participant,
        Live {
            car: h.car,
            entities: vec![Entity {
                which,
                ghost,
                session,
                reports: vec![],
                started_ms: 0,
            }],
            last_ms: 0,
        },
    );
    let members: Vec<u16> = h
        .race()
        .ai
        .iter()
        .flat_map(|g| g.racers.members.iter().map(|m| m.ids.participant))
        .collect();
    for (member, &score) in members.iter().zip(&scores.opponents) {
        let key = u64::from(*member);
        let (mut session, _) = scoring
            .start_logic(which, &inputs(key), &delays, false)
            .unwrap();
        session
            .set_participant_properties(&[(result.clone(), score)], &inputs(key))
            .unwrap();
        h.listener.scoring_state.drift_ai.insert(
            *member,
            crate::net::players::scoring::drift::DriftAi {
                owner: h.participant,
                which,
                session,
                last_ms: 0,
            },
        );
    }
}

/// Replace the human's installed score session with a fresh one started as
/// the server starts it (`scoring_inputs`: keyed by the persona), with
/// nothing put in its participant store: only driving banks a score in it.
pub(super) fn unseeded_human(h: &mut Harness, scoring: &crate::scoring::Content) {
    let persona = h.listener.persona;
    let delays = nfs_world::scoring::delay::Sequence::new();
    let entity = h
        .listener
        .scoring_state
        .live
        .get_mut(&h.participant)
        .unwrap()
        .entities
        .iter_mut()
        .find(|e| matches!(e.which, crate::scoring::Which::EventLogic(_)))
        .unwrap();
    let inputs = nfs_world::scoring::interpreter::Inputs {
        now: 0.,
        time_scale: 1.,
        ..crate::net::players::scoring::idle_inputs(persona, 0)
    };
    entity.session = scoring
        .start_logic(entity.which, &inputs, &delays, true)
        .unwrap()
        .0;
    // Its startup zeroes the bank under that key.
    let result = scoring.drift_result(entity.which).unwrap();
    assert_eq!(
        entity.session.participant_property(persona, result),
        Some(0)
    );
}

/// E1285 row 74752 (`scoring::hosted_tests::SLIDE`): a slide's speed (m/s)
/// and slip angle (rad).
pub(super) const BANKED_SLIDE: (f32, f32) = (10.973_022, 0.462_644_43);

/// Drive a score session through real motion until it banks: 9 m/s for 10
/// walks, the slide for `slide` walks, then straight on at the slide's speed
/// until the score logic banks the chain into its `driftscoreresult` (30 Hz
/// walks from `start` s, on the session's own key `key`). Returns the bank
/// and the chain the slide reached. Nothing is written to the store by hand:
/// the bank is what the session wrote under `key`.
pub(super) fn bank_a_slide(
    scoring: &crate::scoring::Content,
    which: crate::scoring::Which,
    session: &mut nfs_world::scoring::interpreter::Session,
    key: u64,
    car: u16,
    start: f64,
    slide: u32,
) -> (i32, i32) {
    bank_a_slide_with(
        scoring,
        which,
        session,
        key,
        car,
        start,
        slide,
        |_, _, _| {},
    )
}

/// `bank_a_slide`, calling `before_tick` with the session, the walk's inputs
/// and the walk's number before each walk (the server's per-tick imports).
#[allow(clippy::too_many_arguments)]
pub(super) fn bank_a_slide_with(
    scoring: &crate::scoring::Content,
    which: crate::scoring::Which,
    session: &mut nfs_world::scoring::interpreter::Session,
    key: u64,
    car: u16,
    start: f64,
    slide: u32,
    mut before_tick: impl FnMut(
        &mut nfs_world::scoring::interpreter::Session,
        &nfs_world::scoring::interpreter::Inputs,
        u32,
    ),
) -> (i32, i32) {
    use nfs_world::scoring::interpreter::{Inputs, Vehicle};
    let result = scoring.drift_result(which).unwrap().clone();
    let inputs = |speed: f32, angle: f32, now: f64| {
        let mut vehicle = Vehicle::from_motion(
            u32::from(car),
            &nfs_world::replication::vehicle::chassis::Motion {
                identity: 0,
                revision: 0,
                position: [0., 0., 0.],
                quaternion: [0., 0., 0., 1.],
                velocity: [speed * angle.sin(), 0., speed * angle.cos()],
                angular_velocity: [0., 0., 0.],
            },
        )
        .unwrap();
        vehicle.airborne = Some(false);
        vehicle.state_3c230e35 = Some(false);
        Inputs {
            vehicle: Some(vehicle),
            now,
            time_scale: crate::scoring::TIME_SCALE,
            ..crate::net::players::scoring::idle_inputs(key, 0)
        }
    };
    let before = session.participant_property(key, &result).unwrap_or(0);
    let chain = |session: &nfs_world::scoring::interpreter::Session| match scoring
        .synced_value(which, session, 6)
    {
        Some(nfs_world::scoring::value::Value::Integer(chain)) => chain,
        _ => 0,
    };
    let mut peak = 0;
    let mut walk = 0u32;
    let mut tick = |session: &mut nfs_world::scoring::interpreter::Session, speed, angle| {
        let inputs = inputs(speed, angle, start + f64::from(walk) / 30.);
        before_tick(session, &inputs, walk);
        session.tick(1. / 30., &inputs).unwrap();
        walk += 1;
    };
    for _ in 0..10 {
        tick(session, 9., BANKED_SLIDE.1);
    }
    for _ in 0..slide {
        tick(session, BANKED_SLIDE.0, BANKED_SLIDE.1);
        peak = peak.max(chain(session));
    }
    for _ in 0..1_800 {
        let bank = session.participant_property(key, &result).unwrap_or(0);
        if bank > before && chain(session) == 0 {
            return (bank, peak);
        }
        tick(session, BANKED_SLIDE.0, 0.);
    }
    panic!("no bank within 60 s of straight driving after the slide (chain {peak})");
}

/// Drive one prepared drift event from the start volume to its result
/// report: the drift intro's scripted inputs and their switch, the score
/// logic, the trial's route or the contest's timer, the score-ranked finish,
/// the results and the story's result requests.
pub(super) fn drive_drift(
    world: &World,
    content: Arc<event_logic::Content>,
    scoring: Arc<crate::scoring::Content>,
    scores: &DriftScores,
    progression: Option<Arc<crate::progression::Content>>,
    persistent: Option<Arc<crate::persistent::Loaded>>,
) -> DriftRun {
    drive_drift_to_report(world, content, scoring, scores, progression, persistent).1
}

/// `drive_drift`, keeping the harness: its listener holds the queued story
/// requests and the session state the result report changed.
pub(super) fn drive_drift_to_report(
    world: &World,
    content: Arc<event_logic::Content>,
    scoring: Arc<crate::scoring::Content>,
    scores: &DriftScores,
    progression: Option<Arc<crate::progression::Content>>,
    persistent: Option<Arc<crate::persistent::Loaded>>,
) -> (Harness, DriftRun, u64) {
    drive_drift_to_report_with(
        world,
        content,
        scoring,
        scores,
        progression,
        persistent,
        |_| {},
    )
}

/// `drive_drift_to_report`, calling `racing` once the race runs with the
/// given scores installed, before the route or the timer ends it (a test
/// drives the score sessions there, e.g. a constructed slide's chain).
pub(super) fn drive_drift_to_report_with(
    world: &World,
    content: Arc<event_logic::Content>,
    scoring: Arc<crate::scoring::Content>,
    scores: &DriftScores,
    progression: Option<Arc<crate::progression::Content>>,
    persistent: Option<Arc<crate::persistent::Loaded>>,
    racing: impl FnOnce(&mut Harness),
) -> (Harness, DriftRun, u64) {
    let id = content.event().game_mode_id.clone();
    let mut h = harness(world, content);
    h.listener.scoring = Some(scoring.clone());
    h.listener.progression = progression;
    h.listener.persistent = persistent;
    let mut run = Run::default();
    let mut drift = DriftRun::default();
    let mut now = 1_000;
    let input = start_crossing(&h);
    step(&mut h, vec![input], &mut run, &mut now);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    step(&mut h, vec![logic(START, area[1])], &mut run, &mut now);
    assert!(h.race().phase == Phase::Intro, "{id}: started");
    drift.opponents = h.race().ai.as_ref().map_or(0, |g| g.racers.members.len());
    drift.human = h.participant;
    drift.members = h
        .race()
        .ai
        .iter()
        .flat_map(|g| g.racers.members.iter().map(|m| m.ids.participant))
        .collect();
    step(&mut h, vec![], &mut run, &mut now);
    // The intro holds the car with its first scripted input.
    let first = h.race().goals.clone();
    assert_eq!(first.len(), 1, "{id}: one scripted input goal");
    let intro = h.race().sequence.unwrap().1;
    // Its timeline releases the handbrake at 6.0 s.
    now += 6_000;
    step(&mut h, vec![], &mut run, &mut now);
    let second = h.race().goals.clone();
    drift.switched = second.len() == 1 && second != first;
    assert!(drift.switched, "{id}: the scripted input switched");
    // The drift intro then reports its end with its own event (E1026 D1 and
    // the E1284 drift trial and contest intros: Reached 26372973 on entity 1,
    // 10.35-10.39 s after the creation, the host's Stop 0.1-0.4 s later); the
    // race intro's event is not it.
    now += 4_400;
    step(&mut h, vec![logic(INTRO_READY, intro)], &mut run, &mut now);
    assert!(
        !h.race().sequence.unwrap().2,
        "{id}: the race intro's ready event does not stop the drift intro"
    );
    step(
        &mut h,
        vec![logic(DRIFT_INTRO_READY, intro)],
        &mut run,
        &mut now,
    );
    assert!(
        h.race().sequence.unwrap().2,
        "{id}: the drift intro's ready event stops it"
    );
    let input = h.completed(intro);
    step(&mut h, vec![input], &mut run, &mut now);
    assert_eq!(h.race().phase, Phase::Countdown, "{id}: countdown");
    step(&mut h, vec![], &mut run, &mut now);
    assert!(
        h.race().logics.contains_key(&Logic::Score),
        "{id}: the score logic is created with the countdown"
    );
    let score_ghost = h.race().logics[&Logic::Score];
    if let Some(nfs_world::replication::Initial::Entity { fields, .. }) = h
        .listener
        .players
        .objects()
        .get(score_ghost)
        .map(|o| &o.initial)
    {
        drift.holders = fields
            .iter()
            .filter_map(|f| match f {
                nfs_world::replication::entity::Initial::RpcOptionalReferenceI32 {
                    value, ..
                } => Some(*value),
                _ => None,
            })
            .collect();
    }
    let countdown = h.race().sequence.unwrap().1;
    let input = h.completed(countdown);
    step(&mut h, vec![input], &mut run, &mut now);
    step(&mut h, vec![], &mut run, &mut now);
    assert_eq!(h.race().phase, Phase::Racing, "{id}: racing");
    install_scores(&mut h, &scoring, scores);
    racing(&mut h);
    let start = h.race().start.unwrap();
    let event = h.content.event().clone();
    // A gymkhana's authored EventTime does not end it: it finishes at its
    // last checkpoint (official flow 21: the finish crossing at checkpoint
    // 42, `Family::ends_on_timer`).
    match event
        .game_mode
        .event_time
        .filter(|_| h.content.family() != event_logic::Family::Gymkhana)
    {
        // The contest ends on its timer, wherever the car is.
        Some(time) => {
            now = ((start + f64::from(time)) * 1000.) as u64 + 50;
            // A successful drift can leave updates waiting on a scoring credit.
            // Its persistence callback can arrive after the finish pass, before
            // advance_scoring reconciles the retired score session.
            let bank = 1;
            assert!(h.listener.scoring_state.held.insert(bank));
            for ghost in [score_ghost, h.participant] {
                h.buffer_scoring_update(ghost);
            }
            let delivered = step(&mut h, vec![], &mut run, &mut now);
            assert!(delivered.deleted().contains(&score_ghost));
            h.listener.release_award(bank);
            let published: Vec<_> = h
                .listener
                .outbound
                .sections
                .drain(..)
                .flat_map(|section| section.records)
                .map(|record| record.id)
                .collect();
            assert_eq!(
                published,
                [h.participant],
                "{id}: release only live updates"
            );
            let slot = |rpc: &HostRpc| match rpc {
                HostRpc::GameMode(call) if call.target == score_ghost && call.method == 0 => {
                    Some((call.selector, call.reference.unwrap()))
                }
                _ => None,
            };
            drift.slots = delivered
                .rpcs
                .iter()
                .chain(delivered.entries.iter().flat_map(|(_, before)| before))
                .filter_map(slot)
                .collect();
            if !drift.slots.is_empty() {
                assert!(
                    delivered.entries.iter().any(|(section, before)| {
                        section.deleted.contains(&score_ghost) && !before.is_empty()
                    }),
                    "{id}: final standings must reach the score logic before its deletion"
                );
            }
            // Timer completion leaves the human's route unfinished. Late
            // crossings from any car must not advance it or re-arm DNF.
            let progress = h.race().progress.clone();
            let deadlines = h.race().ai.as_ref().map(|g| g.deadlines.clone());
            let cars: Vec<_> = std::iter::once(h.car)
                .chain(
                    h.race()
                        .ai
                        .iter()
                        .flat_map(|g| g.racers.members.iter().map(|m| m.ids.vehicle)),
                )
                .collect();
            let (scene, checkpoint_selector) = endpoint(
                &h,
                event.game_mode.checkpoints[0].0,
                event.game_mode.checkpoints[0].1,
            );
            for car in cars {
                let bits = (now as f64 / 1000.).to_bits();
                let late = rpc(
                    &[scene, car],
                    checkpoint_selector,
                    2,
                    &[(bits >> 32, 32), (bits & 0xffff_ffff, 32), (0, 7)],
                );
                let delivered = step(&mut h, vec![late], &mut run, &mut now);
                assert_eq!(h.race().progress, progress, "{id}: late route progress");
                assert_eq!(h.race().deadline, None, "{id}: late human DNF");
                assert_eq!(h.race().ai.as_ref().map(|g| g.deadlines.clone()), deadlines);
                let waypoint = selector(&h, Gm::Waypoints);
                assert!(delivered.calls().iter().all(|&(target, s, method, _)| {
                    target != h.race().game_mode || (s, method) != (waypoint, 2)
                }));
            }
        }
        // The trial ends on its route.
        None => {
            let points = &event.game_mode.checkpoint_points;
            let mut seconds = start;
            let mut position = points[0];
            for (i, &target) in points.iter().enumerate() {
                let d: f32 = (0..3)
                    .map(|k| (target[k] - position[k]).powi(2))
                    .sum::<f32>()
                    .sqrt();
                seconds += (f64::from(d) / SPEED).max(1.);
                position = target;
                now = (seconds * 1000.) as u64;
                let input = crossing(&h, i, seconds);
                step(&mut h, vec![input], &mut run, &mut now);
            }
        }
    }
    let finish = h.race().finish.unwrap_or_else(|| panic!("{id}: finished"));
    drift.position = Some(finish.position);
    drift.score = finish.score;
    let award = h
        .listener
        .scoring_state
        .pending_awards
        .back()
        .unwrap_or_else(|| panic!("{id}: one durable credit"))
        .clone();
    let event_reward = award.event.as_ref().unwrap();
    drift.cash = Some(event_reward.cash);
    // The event's own REP for the result (the credit adds the award bonus).
    drift.rep = Some(h.content.rewards_for_finish(finish).unwrap().rep);
    // The finish deletes the score logic with the event's other logics
    // (official drift trial 023: both scoring logics at the finish line,
    // 468.544 s); the scoring pass then retires its session without deleting
    // the entity again (the story harness's first drift trial disabled
    // scoring with UnknownObject here).
    h.listener
        .advance_scoring(now)
        .unwrap_or_else(|error| panic!("{id}: scoring after the finish: {error:?}"));
    assert!(
        h.listener
            .scoring_state
            .live
            .get(&h.participant)
            .is_none_or(|l| l
                .entities
                .iter()
                .all(|e| e.which != scoring.event_logic_kind(h.content.record_id()).unwrap())),
        "{id}: the score logic's session is retired"
    );
    step(&mut h, vec![], &mut run, &mut now);
    now += 200;
    step(&mut h, vec![], &mut run, &mut now);
    let outro = h.race().sequence.unwrap().1;
    step(&mut h, vec![logic(OUTRO_READY, outro)], &mut run, &mut now);
    let input = h.completed(outro);
    step(&mut h, vec![input], &mut run, &mut now);
    now += 200;
    let batch = h.race().credit_batch.unwrap();
    h.listener.event_credit_committed(h.participant, batch);
    step(&mut h, vec![], &mut run, &mut now);
    assert!(h.race().reporting_started, "{id}: result reporting");
    drift.story = h
        .listener
        .story_pending
        .iter()
        .map(|r| r.action.clone())
        .collect();
    drift.calls = run.calls;
    (h, drift, now)
}

/// The scoring content of a prepared batch on the installed free-roam base.
fn scoring_for(
    installed: &Installed,
    prepared: &event_logic::catalog::prepare::Prepared,
) -> Arc<crate::scoring::Content> {
    Arc::new(
        prepared
            .scoring(crate::scoring::Content::new(installed.scoring.clone()).unwrap())
            .unwrap(),
    )
}

/// Every prepared drift trial and drift contest runs start to finish: the
/// drift intro switches its scripted input, the score logic is created with
/// the countdown, the trial finishes on its route and passes at its target,
/// the contest finishes on its timer ranked by score, and the credit pays
/// the authored rewards for the result.
#[test]
fn every_prepared_drift_event_runs_start_to_finish() {
    let Some(mut installed) = installed() else {
        return;
    };
    let mut ids = installed.family(event_logic::request::DRIFT_TRIAL_MODE);
    ids.extend(installed.family(event_logic::request::DRIFT_CONTEST_MODE));
    let prepared = installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    for refused in prepared.refused() {
        eprintln!("refused {} {}", refused.id, refused.reason);
    }
    // Every variant prepares: 025_pres pays its channels (passed cash 8000
    // from `drifttrialcashreward`, REP 19500 from `reprewarddrifttrial` into
    // `eventreprewards`) while its start area (map POI only) shows the pair
    // swapped, as driftcontest_028_pres does.
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    // The prestige variants now prepared: targets from the prestige config,
    // the 030_pres contest time from its Float entity, 028_pres paying its
    // channels (its map POI shows cash and REP swapped).
    let event = |id: &str| {
        prepared
            .contents()
            .find(|c| c.event().game_mode_id == id)
            .unwrap_or_else(|| panic!("{id} prepared"))
            .event()
            .clone()
    };
    for (id, target) in [("007", 65_000.), ("026", 100_000.), ("027", 100_000.)] {
        let e = event(&format!("gameplay/gamemodes/drifttrial_{id}_pres"));
        assert_eq!(e.game_mode.target_score, Some(target), "{id}");
    }
    let pres = event("gameplay/gamemodes/driftcontest_030_pres");
    eprintln!("030_pres event time {:?}", pres.game_mode.event_time);
    assert_eq!(pres.game_mode.event_time, Some(200.));
    let pres = event("gameplay/gamemodes/driftcontest_028_pres");
    let first = pres.placement_rewards.unwrap()[0];
    assert_eq!((first.cash, first.rep), (8000, 19_500));
    assert_eq!((pres.rewards.cash, pres.rewards.rep), (19_500, 8000));
    let pres = event("gameplay/gamemodes/drifttrial_025_pres");
    let paid = pres.placement_rewards.expect("the trial pays its channels")[3];
    assert_eq!((paid.cash, paid.rep), (8000, 19_500));
    assert_eq!((pres.rewards.cash, pres.rewards.rep), (19_500, 8000));
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = scoring_for(&installed, &prepared);
    let mut checked = 0;
    for content in prepared.contents() {
        let event = content.event();
        let opponents = event.ai.spawns.len();
        // The human leads: a trial at its target, a contest above everyone.
        let human = event.game_mode.target_score.map_or(50_000, |t| t as i32);
        let scores = DriftScores {
            human,
            opponents: (0..opponents).map(|i| 1_000 * i as i32).collect(),
        };
        let run = drive_drift(
            &world,
            Arc::new(content.clone()),
            scoring.clone(),
            &scores,
            None,
            None,
        );
        // The payout: a contest's first tier, a trial's passed reward.
        let rewards = content
            .event()
            .placement_rewards
            .map_or(content.event().rewards, |tiers| tiers[0]);
        assert_eq!(run.position, Some(1), "{}", event.game_mode_id);
        assert_eq!(run.score, Some(human), "{}", event.game_mode_id);
        assert_eq!(
            run.cash,
            Some(rewards.cash as u32),
            "{}",
            event.game_mode_id
        );
        eprintln!(
            "{}: {} opponents, position {:?}, score {:?}, cash {:?}",
            event.game_mode_id, run.opponents, run.position, run.score, run.cash
        );
        checked += 1;
    }
    assert_eq!(checked, prepared.contents().count());
    assert!(checked >= 39, "{checked}");
    // A trial below its target pays its cash channel's failed amount and its
    // REP channel's failed amount, the REP reward prefab's "other" output by
    // RepLevel tier (content, E1288 O5). Every prepared trial reads both;
    // every prestige placement has RepLevel 50.
    for content in prepared.contents() {
        if content.family() == event_logic::Family::DriftTrial {
            let event = content.event();
            eprintln!(
                "{} failed cash {:?} REP {:?}",
                event.game_mode_id, event.failed_cash, event.failed_rep
            );
            assert!(event.failed_cash.is_some_and(|c| c >= 0));
            assert!(
                event
                    .failed_rep
                    .is_some_and(|r| [1_500, 2_500, 3_500].contains(&r)),
                "{}",
                event.game_mode_id
            );
            if event.game_mode_id.ends_with("_pres") {
                assert_eq!(event.failed_rep, Some(3_500), "{}", event.game_mode_id);
            }
        }
    }
    for (id, failed) in [
        ("drifttrial_024", 1_500),
        ("drifttrial_024_nar", 1_500),
        ("drifttrial_023_nar", 1_500),
        ("drifttrial_026", 2_500),
        ("drifttrial_028", 3_500),
    ] {
        assert_eq!(
            event(&format!("gameplay/gamemodes/{id}")).failed_rep,
            Some(failed),
            "{id}"
        );
    }
    let trial = prepared
        .contents()
        .find(|c| c.event().game_mode_id == "gameplay/gamemodes/drifttrial_023_nar")
        .unwrap();
    let run = drive_drift(
        &world,
        Arc::new(trial.clone()),
        scoring.clone(),
        &DriftScores {
            human: 14_999,
            opponents: vec![0; trial.event().ai.spawns.len()],
        },
        None,
        None,
    );
    assert_eq!(
        (run.position, run.cash, run.rep),
        (
            Some(1),
            Some(u32::try_from(trial.event().failed_cash.unwrap()).unwrap()),
            Some(1_500)
        )
    );
}

/// The 029_nar story contest: lost 4th of 4 (official E1026: score 107, cash
/// 500, REP 1500; the objective stays) sends the bad result message; won
/// (official: 1st, cash 4000, REP 13500) sends the good one and completes
/// Obj04 through its top-2 filter.
#[test]
fn the_029_nar_contest_story_paths_follow_the_score_rank() {
    use crate::net::items::story::Action;
    use nfs_content::progression::{
        conditions::{Condition, Fact},
        results::Completion,
    };
    use nfs_storage::{InventoryRepository, Timestamp};
    let Some(mut installed) = installed() else {
        return;
    };
    let id = "gameplay/gamemodes/driftcontest_029_nar";
    let prepared = installed.prepare(&[id]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = scoring_for(&installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    // The installed Obj04 rule, on the test catalog's objective 30.
    let obj04 = installed
        .index
        .objective_results(&std::collections::BTreeSet::from([
            2_838_912_880_632_049_317,
        ]))
        .unwrap()
        .remove(0);
    let messages = crate::messages::Content::prepare(&mut installed.index).unwrap();
    let mut progression =
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_objective_results(vec![Completion {
                objective: 30,
                categories: content.event().categories.clone(),
                details: ("constructed".into(), 0),
                enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
                requirement: obj04.requirement.clone(),
                speed: None,
                feedback: obj04.feedback.clone(),
            }])
            .unwrap();
    progression.messages = Some(Arc::new(messages));
    let progression = Arc::new(progression);
    let (repository, account, _) = crate::progression::tests::local();
    let policy = progression.catalog.story_policy(progression.settings);
    for objective in [10, 20] {
        let before = repository.snapshot(account).unwrap();
        let nfs_services::story::Prepared::Mutation(batch) = policy
            .complete(
                &before,
                before.generation,
                policy.next_operation(&before).unwrap(),
                objective,
                vec![],
            )
            .unwrap()
        else {
            panic!("new completion");
        };
        repository.apply(account, &batch, Timestamp(3)).unwrap();
    }
    let loaded = Arc::new(
        crate::progression::tests::tables()
            .view(&repository.snapshot(account).unwrap())
            .unwrap(),
    );
    let opponents = content.event().ai.spawns.len();
    assert_eq!(opponents, 3, "the 029_nar grid");
    let good = obj04.feedback[0].hash;
    let bad = obj04.feedback[1].hash;
    // Lost: the official 4th-of-4 attempt.
    let lost = drive_drift(
        &world,
        Arc::new(content.clone()),
        scoring.clone(),
        &DriftScores {
            human: 107,
            opponents: vec![17_848, 16_822, 9_000],
        },
        Some(progression.clone()),
        Some(loaded.clone()),
    );
    assert_eq!(
        (lost.position, lost.cash, lost.rep),
        (Some(4), Some(500), Some(1500))
    );
    // The standings slots start with the opponents at 0 in spawn order and
    // follow the banked scores; the human's 107 stays fourth.
    let m = &lost.members;
    let opening: Vec<_> = m.iter().map(|&p| Some((p, 0))).collect();
    assert_eq!(lost.holders, opening);
    assert_eq!(lost.slots, vec![(4, m[0]), (5, m[1]), (6, m[2])]);
    assert!(
        lost.story
            .iter()
            .any(|a| matches!(a, Action::Message { hash, .. } if *hash == bad)),
        "{:?}",
        lost.story
    );
    assert!(!lost.story.iter().any(|a| a.completed_objective().is_some()));
    // Won: the official winning attempt.
    let won = drive_drift(
        &world,
        Arc::new(content),
        scoring,
        &DriftScores {
            human: 52_970,
            opponents: vec![17_848, 16_822, 9_000],
        },
        Some(progression),
        Some(loaded),
    );
    assert_eq!(
        (won.position, won.cash, won.rep),
        (Some(1), Some(4000), Some(13_500))
    );
    // The human's 52970 takes the top slot and pushes everyone down.
    assert_eq!(won.holders, opening);
    assert_eq!(
        won.slots,
        vec![
            (4, m[0]),
            (5, m[1]),
            (6, m[2]),
            (4, won.human),
            (5, m[0]),
            (6, m[1])
        ]
    );
    assert!(won.story.iter().any(
        |a| matches!(a, Action::CompleteWithFeedback { objective: 30, hash, .. } if *hash == good)
    ));
    assert!(
        !won.story
            .iter()
            .any(|a| matches!(a, Action::Message { .. })),
        "{:?}",
        won.story
    );
}

/// Latched result messages through the owned event's result reporting
/// (#409). Two installed latches, re-homed like Obj04 above on the test
/// catalog's objective 30 and this contest's categories: crew01's retry
/// invitation (filter #71, position >= 4; official MRO 1,334.855 s after a
/// 5th place of 5, no completion) and outlaw02's good-result feedback
/// (filter #75, position == 1; official long 473.395 s, in the winning
/// result's row). The objective itself completes on a win only, as
/// outlaw02's `EVENT: Obj05 Drift trial` does through that same filter.
#[test]
fn latched_result_messages_leave_with_the_reported_result() {
    use crate::net::items::story::Action;
    use nfs_content::messages::result_latch::Latched;
    use nfs_content::progression::{
        conditions::{Condition, Fact},
        results::{Compare, Completion, Requirement},
    };
    use nfs_storage::{InventoryRepository, Timestamp};
    let Some(mut installed) = installed() else {
        return;
    };
    let id = "gameplay/gamemodes/driftcontest_029_nar";
    let prepared = installed.prepare(&[id]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = scoring_for(&installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    // The reader returns them in the order of their message assets.
    let latches: Vec<Latched> = installed
        .index
        .result_latch_messages(&std::collections::BTreeSet::from([
            "gameplay/progression/messages/crew_01_obj05_pho_invite_retry_01".to_owned(),
            "gameplay/progression/messages/outlaw_02_obj05_msg_feedback_goodresult_highrep_01"
                .to_owned(),
        ]))
        .unwrap()
        .into_iter()
        .map(|latch| Latched {
            categories: content.event().categories.clone(),
            enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
            ..latch
        })
        .collect();
    let [retry, good] = latches.as_slice() else {
        panic!("two latches")
    };
    assert_eq!(
        retry.requirement.as_ref().unwrap().any,
        [(Compare::GreaterOrEqual, 4)]
    );
    assert_eq!(
        good.requirement.as_ref().unwrap().any,
        [(Compare::Equal, 1)]
    );
    let (retry, good) = (retry.hash, good.hash);
    let messages = crate::messages::Content::prepare(&mut installed.index)
        .unwrap()
        .with_result_latches(latches)
        .unwrap();
    let mut progression =
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_objective_results(vec![Completion {
                objective: 30,
                categories: content.event().categories.clone(),
                details: ("constructed".into(), 0),
                enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
                requirement: Some(Requirement {
                    tag: crate::progression::results::POSITION_TAG.into(),
                    any: vec![(Compare::Equal, 1)],
                }),
                speed: None,
                feedback: Vec::new(),
            }])
            .unwrap();
    progression.messages = Some(Arc::new(messages));
    let progression = Arc::new(progression);
    let (repository, account, _) = crate::progression::tests::local();
    let policy = progression.catalog.story_policy(progression.settings);
    for objective in [10, 20] {
        let before = repository.snapshot(account).unwrap();
        let nfs_services::story::Prepared::Mutation(batch) = policy
            .complete(
                &before,
                before.generation,
                policy.next_operation(&before).unwrap(),
                objective,
                vec![],
            )
            .unwrap()
        else {
            panic!("new completion");
        };
        repository.apply(account, &batch, Timestamp(3)).unwrap();
    }
    let loaded = Arc::new(
        crate::progression::tests::tables()
            .view(&repository.snapshot(account).unwrap())
            .unwrap(),
    );
    // Fourth of four: the retry invitation alone, and no completion.
    let lost = drive_drift(
        &world,
        Arc::new(content.clone()),
        scoring.clone(),
        &DriftScores {
            human: 107,
            opponents: vec![17_848, 16_822, 9_000],
        },
        Some(progression.clone()),
        Some(loaded.clone()),
    );
    assert_eq!(lost.position, Some(4));
    let sent = |story: &[Action]| -> Vec<u32> {
        story
            .iter()
            .filter_map(|a| match a {
                Action::Message { hash, .. } => Some(*hash),
                _ => None,
            })
            .collect()
    };
    assert_eq!(sent(&lost.story), [retry], "{:?}", lost.story);
    assert!(!lost.story.iter().any(|a| a.completed_objective().is_some()));
    // First: the good-result feedback rides the objective's completion.
    let won = drive_drift(
        &world,
        Arc::new(content),
        scoring,
        &DriftScores {
            human: 52_970,
            opponents: vec![17_848, 16_822, 9_000],
        },
        Some(progression),
        Some(loaded),
    );
    assert_eq!(won.position, Some(1));
    assert!(
        won.story.iter().any(|a| matches!(
            a,
            Action::CompleteWithFeedback { objective: 30, hash, .. } if *hash == good
        )),
        "{:?}",
        won.story
    );
    assert!(sent(&won.story).is_empty(), "{:?}", won.story);
}

/// The free-roam participants are created with each collision query's
/// Boolean equal to the query's state after the host's next update: the
/// client stores the creation bit in the byte Begin and Terminate set
/// (TRACED 0x14433c9fe, 0x144337540, 0x14433dca0). Official mro-easy: 25 of
/// 28 driving-style creations read 4 false, 6 false, 9 true (9 is
/// `slamcopscoringlogic`'s query, begun by an AutoStart Delay of 0); 19 of
/// 19 acquisition creations read 3 true (the same slam query).
/// Proposal: specs/proposals/collision-query-creation-state.md (no approved scenario).
#[test]
fn the_free_roam_participants_carry_their_queries_state_after_the_next_update() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &prepared);
    let scoring = scoring_for(&installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    let mut h = harness(&world, Arc::new(content));
    h.listener.scoring = Some(scoring);
    h.listener
        .open_free_roam_scoring(h.participant, 1_000)
        .unwrap();
    let ghost = |which: crate::scoring::Which| {
        h.listener.scoring_state.live[&h.participant]
            .entities
            .iter()
            .find(|e| e.which == which)
            .map(|e| e.ghost)
            .unwrap()
    };
    let bools = |ghost: u16| -> Vec<bool> {
        let Some(nfs_world::replication::Initial::Entity { fields, .. }) =
            h.listener.players.objects().get(ghost).map(|o| &o.initial)
        else {
            panic!("entity {ghost}");
        };
        fields
            .iter()
            .filter_map(|f| match f {
                nfs_world::replication::entity::Initial::RpcBool { value, .. } => Some(*value),
                _ => None,
            })
            .collect()
    };
    let driving = ghost(crate::scoring::Which::Scoring);
    let acquisition = ghost(crate::scoring::Which::Acquisition);
    assert_eq!(bools(driving), [false, false, true], "selectors 4, 6, 9");
    assert_eq!(bools(acquisition), [true], "selector 3");
}

/// The slam query's Begin that the next update fires (its AutoStart Delay of
/// 0) is not sent: the creation already shows the query querying. Official
/// mro-easy: no `s9 m1` after any of 28 driving-style creations.
/// Proposal: specs/proposals/collision-query-creation-state.md (no approved scenario).
#[test]
fn the_free_roam_participants_first_update_begin_is_not_sent() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &prepared);
    let scoring = scoring_for(&installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    let mut h = harness(&world, Arc::new(content));
    h.listener.scoring = Some(scoring);
    h.listener
        .open_free_roam_scoring(h.participant, 1_000)
        .unwrap();
    let queued = h.listener.outbound.rpcs.len();
    h.listener
        .step_free_roam_zero_delays(h.participant, 1_050)
        .unwrap();
    let live = &h.listener.scoring_state.live[&h.participant];
    let ghosts: Vec<u16> = live.entities.iter().map(|e| e.ghost).collect();
    // The delay fired: each slam query is querying on the host now.
    let begun: Vec<(crate::scoring::Which, Option<bool>)> = live
        .entities
        .iter()
        .flat_map(|e| {
            e.session
                .first_update_begins()
                .into_iter()
                .map(move |node| (e.which, e.session.collision_querying(node)))
        })
        .collect();
    assert_eq!(
        begun,
        [
            (crate::scoring::Which::Acquisition, Some(true)),
            (crate::scoring::Which::Scoring, Some(true)),
        ]
    );
    let calls: Vec<_> = h
        .listener
        .outbound
        .rpcs
        .iter()
        .skip(queued)
        .filter(|rpc| matches!(rpc, HostRpc::Query(c) if ghosts.contains(&c.entity)))
        .collect();
    assert!(calls.is_empty(), "{calls:?}");
}

/// The event start retires the free-roam driving-style participant in the
/// game mode's frame (official amy-full-r2: deleted at 99,996 ms with the
/// mode's creation), while data acquisition keeps running.
#[test]
fn the_event_start_retires_the_free_roam_scoring_participant_in_the_mode_frame() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &prepared);
    let scoring = scoring_for(&installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    let mut h = harness(&world, Arc::new(content));
    h.listener.scoring = Some(scoring);
    let mut run = Run::default();
    let mut now = 1_000;
    // Free roam: acquisition and the free-roam participant on the ready car.
    h.listener
        .open_free_roam_scoring(h.participant, now)
        .unwrap();
    let free = |h: &Harness, which: crate::scoring::Which| {
        h.listener.scoring_state.live[&h.participant]
            .entities
            .iter()
            .find(|e| e.which == which)
            .map(|e| e.ghost)
    };
    let driving = free(&h, crate::scoring::Which::Scoring).expect("free-roam participant");
    let acquisition = free(&h, crate::scoring::Which::Acquisition).expect("acquisition");
    assert!(h.listener.players.objects().get(driving).is_some());
    let input = start_crossing(&h);
    step(&mut h, vec![input], &mut run, &mut now);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    let started = step(&mut h, vec![logic(START, area[1])], &mut run, &mut now);
    assert!(h.race().phase == Phase::Intro, "started");
    // In the start's own step: the participant is gone, its deletion leaves
    // with the mode, and acquisition stays.
    assert!(
        h.listener.players.objects().get(driving).is_none(),
        "the free-roam participant outlived the game mode's frame"
    );
    assert!(h.listener.players.objects().get(acquisition).is_some());
    assert_eq!(free(&h, crate::scoring::Which::Scoring), None);
    assert!(
        started.deleted().contains(&driving),
        "{:?}",
        started.deleted()
    );
    assert!(
        !started.created().is_empty(),
        "the mode is created in this step"
    );
}

/// Regression (refplay story, integration faf5fc1): after an outro the pass
/// restarts the free-roam participant while the finished race is still on
/// the entry; the event step retired it again in the same tick and the
/// queued start RPC then named a deleted object. Only an event that starts
/// in the step retires, and never an entity started in that same tick.
#[test]
fn only_a_starting_event_retires_a_free_roam_participant_started_earlier() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &prepared);
    let scoring = scoring_for(&installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    let mut h = harness(&world, Arc::new(content));
    h.listener.scoring = Some(scoring);
    let p = h.participant;
    let now = 1_000;
    h.listener.open_free_roam_scoring(p, now).unwrap();
    let ghost = |h: &Harness| {
        h.listener.scoring_state.live[&p]
            .entities
            .iter()
            .find(|e| e.which == crate::scoring::Which::Scoring)
            .map(|e| e.ghost)
    };
    let driving = ghost(&h).expect("free-roam participant");
    let started = std::collections::BTreeSet::from([p]);
    // Started in this tick: left to the next pass.
    h.listener
        .retire_event_free_roam_scoring(&started, now)
        .unwrap();
    assert_eq!(ghost(&h), Some(driving));
    // No event started in this step: nothing to retire.
    h.listener
        .retire_event_free_roam_scoring(&std::collections::BTreeSet::new(), now + 50)
        .unwrap();
    assert_eq!(ghost(&h), Some(driving));
    assert!(h.listener.players.objects().get(driving).is_some());
    // The event starts in this step: retired with it.
    h.listener
        .retire_event_free_roam_scoring(&started, now + 50)
        .unwrap();
    assert_eq!(ghost(&h), None);
    assert!(h.listener.players.objects().get(driving).is_none());
}

/// Regression (story harness on integration families-act2/act3: world host
/// stopped at the end of race 1's outro). After the outro the race stays on
/// the entry until the departure; the next scoring pass restarts the
/// free-roam participant, and the event step must not retire it again in
/// the same tick (its start RPC then named a deleted object, UnknownObject).
#[test]
fn free_roam_scoring_restarted_after_the_outro_survives_the_event_step() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &prepared);
    let scoring = scoring_for(&installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    let mut checked = false;
    drive_with(&world, Arc::new(content), |h, now| {
        assert!(
            h.listener.event_state.entries[&h.participant]
                .race
                .is_some()
        );
        h.listener.scoring = Some(scoring.clone());
        // The pass of the next tick restarts free roam, then the step runs.
        let tick = now + 50;
        h.listener
            .open_free_roam_scoring(h.participant, tick)
            .unwrap();
        let ghost = |h: &Harness| {
            h.listener.scoring_state.live[&h.participant]
                .entities
                .iter()
                .find(|e| e.which == crate::scoring::Which::Scoring)
                .map(|e| e.ghost)
        };
        let driving = ghost(h).expect("free-roam participant");
        let delivered = h.run(tick, vec![]);
        assert!(
            !delivered.deleted().contains(&driving),
            "the restarted free-roam participant was retired in its start tick"
        );
        assert_eq!(ghost(h), Some(driving));
        assert!(h.listener.players.objects().get(driving).is_some());
        h.listener.scoring = None;
        checked = true;
    });
    assert!(checked);
}

/// E1288 C5: the installed keeper links reach the Gameplay ScoreKeepers on
/// the selectors of the official group order (s58, s66, s67, s65, s63, s64
/// in 482 of 482 official groups), and a keeper table that disagrees with
/// the installed scene refuses the calls.
#[test]
fn installed_keepers_send_bank_groups_in_the_official_selector_order() {
    use nfs_world::scoring::interpreter::Category;
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &prepared);
    let fields = installed.scoring.categories.keys().copied().collect();
    let keepers = installed
        .index
        .score_keepers("levels/genesis01/gameplay", &fields)
        .unwrap();
    let base = crate::scoring::Content::new(installed.scoring.clone()).unwrap();
    let content = base.clone().with_keepers(keepers.clone()).unwrap();
    assert_eq!(
        content
            .keepers()
            .iter()
            .map(|k| k.category)
            .collect::<Vec<_>>(),
        [
            Category::Total,
            Category::Crew,
            Category::Outlaw,
            Category::Build,
            Category::Speed,
            Category::Style
        ]
    );
    let mut listener = PlayerListener::new(fixture::PERSONA);
    listener.players = world.players.clone();
    listener.scoring = Some(Arc::new(content));
    let (_, selectors) = listener
        .keeper_selectors(&listener.players)
        .unwrap()
        .unwrap();
    assert_eq!(
        selectors.iter().map(|&(_, s)| s).collect::<Vec<_>>(),
        [58, 66, 67, 65, 63, 64]
    );
    // The same links with two selectors exchanged: the scene disagrees.
    let mut swapped = crate::scoring::KEEPER_ORDER;
    (swapped[0].1, swapped[1].1) = (swapped[1].1, swapped[0].1);
    listener.scoring = Some(Arc::new(base.with_keeper_table(keepers, &swapped).unwrap()));
    assert!(matches!(
        listener.keeper_selectors(&listener.players),
        Err(replication::Error::TypeMismatch)
    ));
}

/// Place the human's car at `point`, at rest, with a reported pose.
fn place_car(h: &mut Harness, point: [f32; 3], at: u64) {
    let players = &mut h.listener.players;
    let mut physics = players
        .vehicle_physics(HOST_SELECTOR as u8, fixture::PERSONA, h.car)
        .unwrap();
    physics.position =
        nfs_world::replication::vehicle::Vector::from_position(point, [0.; 3], 7).unwrap();
    physics.velocity =
        nfs_world::replication::vehicle::SparseVector::from_vector([0.; 3], 5).unwrap();
    players
        .set_vehicle_physics(HOST_SELECTOR as u8, fixture::PERSONA, h.car, physics)
        .unwrap();
    players.record_pose(h.car, at).unwrap();
}

/// The opponent's game-mode calls in a delivery, by (selector, method).
fn opponent_calls(h: &Harness, delivered: &Delivered, ai: u16) -> Vec<(u16, u32)> {
    let gm = h.race().game_mode;
    delivered
        .rpcs
        .iter()
        .chain(delivered.entries.iter().flat_map(|(_, before)| before))
        .filter_map(|rpc| match rpc {
            HostRpc::GameMode(call) if call.target == gm && call.reference == Some(ai) => {
                Some((call.selector, call.method))
            }
            _ => None,
        })
        .collect()
}

/// The game-mode call on `selector` with method 0 for `participant`.
fn enable_call(
    h: &Harness,
    delivered: &Delivered,
    selector: u16,
    participant: u16,
) -> nfs_world::game_mode::Call {
    let gm = h.race().game_mode;
    delivered
        .rpcs
        .iter()
        .chain(delivered.entries.iter().flat_map(|(_, before)| before))
        .find_map(|rpc| match rpc {
            HostRpc::GameMode(call)
                if call.target == gm
                    && call.selector == selector
                    && call.method == 0
                    && call.reference == Some(participant) =>
            {
                Some(*call)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no s{selector} m0 for {participant}"))
}

/// From the pre-game frame to the lane choice, with the human's car between
/// the zones, nearer zone 2 (5 of the 6 official drags took zone 2): the lane
/// choice's delivery. Checks the pre-game frame's deletions and the lane
/// choice's official wire forms.
fn drag_lane_choice(
    h: &mut Harness,
    run: &mut Run,
    now: &mut u64,
    pregame: &Delivered,
    intro: u16,
) -> Delivered {
    let id = h.content.event().game_mode_id.clone();
    // The pre-game frame deletes the intro goals, the intro-frame logics,
    // the restart and leave logics and the intro, in ascending ghost id, as
    // every official multi-deletion host row does (E1285's and outlaw-drag
    // 001's orders of the intro and the goals differ only by their ids).
    let deleted = pregame.deleted();
    assert!(deleted.len() >= 10, "{id}: pre-game deletions {deleted:?}");
    assert!(
        deleted.contains(&intro),
        "{id}: pre-game deletions {deleted:?}"
    );
    assert!(
        deleted.is_sorted(),
        "{id}: pre-game deletions {deleted:?} not in ghost-id order"
    );
    let lanes = h.content.drag_states().unwrap().lanes.clone();
    assert_eq!(h.race().phase, Phase::PreRace, "{id}: pre-race");
    let start = *now;
    let [a, b] = lanes.points;
    let near_two = [
        a[0] * 0.25 + b[0] * 0.75,
        a[1] * 0.25 + b[1] * 0.75,
        a[2] * 0.25 + b[2] * 0.75,
    ];
    place_car(h, near_two, *now);
    let mut frame = None;
    while h.race().drag.as_ref().unwrap().zone.is_none() {
        frame = Some(step(h, vec![], run, now));
        assert!(*now < start + 1_000, "{id}: lane choice");
    }
    assert!(
        *now >= start + drag_race::SELECT_DELAY_MS,
        "{id}: lane choice after the authored delay"
    );
    let frame = frame.unwrap();
    let run_state = h.race().drag.clone().unwrap();
    assert_eq!(run_state.zone, Some(1), "{id}: the nearer zone");
    assert_eq!(run_state.human, drag_race::Human::Approach);
    let Some((ai, _, drag_race::Opponent::Approach { goal })) = run_state.opponent else {
        panic!("{id}: opponent {:?}", run_state.opponent)
    };
    // Both lane filters are enabled with the official argument (E1285
    // 4105.939 s127/s126 m0 a37 `0...00011`).
    let content = h.content.clone();
    let s = |field: usize| event_logic::selector(content.game_mode_layout(), field).unwrap();
    let official = nfs_world::game_mode::Arguments::VolumeEntryTail {
        value: 0,
        flag: false,
        tail: [false, false, true, true],
    };
    for (filter, participant) in [(lanes.filters[1], h.participant), (lanes.filters[0], ai)] {
        let call = enable_call(h, &frame, s(filter), participant);
        assert_eq!(call.arguments, official, "{id}: s{} argument", s(filter));
    }
    // The opponent's zone goal stops at zone 1's start box (E1285 #1820:
    // point, 150 m and flags [true, false]).
    let created = frame
        .sections
        .iter()
        .chain(frame.entries.iter().map(|e| &e.0))
        .flat_map(|s| &s.records)
        .find(|r| r.id == goal)
        .and_then(|r| r.initial.clone());
    let Some(nfs_world::replication::Initial::GotoWaypointGoal(initial)) = created else {
        panic!("{id}: zone goal {goal} creation {created:?}")
    };
    assert_eq!(initial.flags, [true, false], "{id}: zone goal flags");
    assert_eq!(initial.radius, 150f32.to_bits(), "{id}: zone goal radius");
    assert_eq!(
        initial.points,
        vec![lanes.points[0].map(f32::to_bits)],
        "{id}: zone goal point"
    );
    frame
}

/// The human stops in its lane (zone 2) and the client reports the lane set.
fn drag_human_in_lane(h: &mut Harness, run: &mut Run, now: &mut u64) {
    let id = h.content.event().game_mode_id.clone();
    let lanes = h.content.drag_states().unwrap().lanes.clone();
    place_car(h, lanes.points[1], *now);
    let t = 60.0f64.to_bits();
    let gm = h.race().game_mode;
    let selector = event_logic::selector(h.content.game_mode_layout(), lanes.filters[1]).unwrap();
    let report = rpc(
        &[gm, h.participant],
        selector,
        2,
        &[(t >> 32, 32), (t & 0xffff_ffff, 32), (0, 32), (0, 7)],
    );
    step(h, vec![report], run, now);
    step(h, vec![], run, now);
    assert_eq!(
        h.race().drag.as_ref().unwrap().human,
        drag_race::Human::Burnout,
        "{id}: human burnout"
    );
}

/// A drag's pre-race from the intro's completion to the countdown frame, as
/// the official client drives it (outlaw-drag 001 1057.282-1091.287 s): the
/// lane choice 0.4 s after the start-area states, the opponent's zone goal
/// reached, the human stopped inside its zone's lane, the start-countdown
/// states 20 s after the start areas and the countdown 4 s later. Returns
/// the countdown frame's delivery.
fn drive_drag_pre_race(
    h: &mut Harness,
    run: &mut Run,
    now: &mut u64,
    pregame_frame: &Delivered,
    intro: u16,
) -> Delivered {
    let id = h.content.event().game_mode_id.clone();
    let states = h.content.drag_states().unwrap().clone();
    let lanes = &states.lanes;
    let content = h.content.clone();
    let s = |field: usize| event_logic::selector(content.game_mode_layout(), field).unwrap();
    let pregame = *now;
    drag_lane_choice(h, run, now, pregame_frame, intro);
    // The opponent drives to the other zone and reports its goal reached.
    let Some((ai, _, drag_race::Opponent::Approach { goal })) =
        h.race().drag.as_ref().unwrap().opponent
    else {
        panic!("{id}: opponent approach")
    };
    let reached = step(h, vec![rpc(&[goal], 0, 0, &[(0, 7)])], run, now);
    assert!(
        matches!(
            h.race().drag.as_ref().unwrap().opponent,
            Some((_, _, drag_race::Opponent::Burnout))
        ),
        "{id}: opponent burnout"
    );
    let burnout_goal = reached
        .sections
        .iter()
        .chain(reached.entries.iter().map(|e| &e.0))
        .flat_map(|s| &s.records)
        .find(|r| {
            matches!(
                r.initial,
                Some(nfs_world::replication::Initial::ScriptedInputGoal(_))
            )
        })
        .map(|r| r.id);
    assert!(burnout_goal.is_some(), "{id}: opponent burnout goal");
    drag_human_in_lane(h, run, now);
    // The start-countdown states, then the countdown frame. The opponent's
    // burnout goal goes in the frame of its arrived state (E1285 4115.937).
    let mut frame = None;
    let mut arrived = false;
    while h.race().phase == Phase::PreRace {
        let delivered = step(h, vec![], run, now);
        let calls = opponent_calls(h, &delivered, ai);
        if calls.contains(&(s(lanes.ai_arrived), 0)) {
            assert!(!arrived, "{id}: arrived twice");
            arrived = true;
            assert!(
                calls.contains(&(s(lanes.ai_burnout), 1)),
                "{id}: arrived without leaving the burnout state: {calls:?}"
            );
            if let Some(goal) = burnout_goal {
                assert!(
                    delivered.deleted().contains(&goal),
                    "{id}: arrived before its burnout goal {goal} went"
                );
            }
        }
        if h.race().phase == Phase::Countdown {
            frame = Some(delivered);
        }
        assert!(*now < pregame + 30_000, "{id}: start");
    }
    assert!(arrived, "{id}: opponent arrived");
    assert!(
        matches!(
            h.race().drag.as_ref().unwrap().opponent,
            Some((_, _, drag_race::Opponent::Started))
        ),
        "{id}: opponent started"
    );
    let countdown_at = *now;
    assert!(
        countdown_at >= pregame + drag_race::START_DELAY_MS + drag_race::COUNTDOWN_DELAY_MS,
        "{id}: countdown {countdown_at} after pre-game {pregame}"
    );
    // The human's pre-race calls in the official order (outlaw-drag 001):
    // intro spawner s159 m1, intro done s165 m0/m1, first pre-game s153
    // m0/m1, start area s100 m0, its filter m0, s100 m1, its GoToZone2 s103
    // m0, s103 m1, burnout s143 m0, s143 m1, StartCountDown s112 m0, s112 m1,
    // countdown s3 m0, its filter m1.
    let order = [
        (spawner(h, h.content.intro_sequence()), 1),
        (s(states.intro_done), 0),
        (s(states.intro_done), 1),
        (s(states.human_pregame), 0),
        (s(states.human_pregame), 1),
        (s(states.human_select), 0),
        (s(lanes.filters[1]), 0),
        (s(states.human_select), 1),
        (s(lanes.human_goto[1]), 0),
        (s(lanes.human_goto[1]), 1),
        (s(lanes.human_burnout[1]), 0),
        (s(lanes.human_burnout[1]), 1),
        (s(lanes.human_start), 0),
        (s(lanes.human_start), 1),
        (selector(h, Gm::Countdown), 0),
        (s(lanes.filters[1]), 1),
    ];
    assert_eq!(
        order.map(|(sel, _)| sel)[6..12],
        [127, 100, 103, 103, 143, 143],
        "{id}: official selectors"
    );
    let mut cursor = run.calls.iter();
    for wanted in order {
        assert!(
            cursor.any(|c| *c == wanted),
            "{id}: {wanted:?} missing or out of order in {:?}",
            run.calls
        );
    }
    frame.expect("countdown frame")
}

/// Every prepared drag runs its pre-race and then the shared race to a win
/// and its departure (installed drag_race_001..005).
#[test]
fn every_prepared_drag_runs_its_pre_race_and_wins() {
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = installed.family(event_logic::request::DRAG_MODE);
    let prepared = installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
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
        assert_eq!(run.opponents, 1);
        checked += 1;
    }
    assert_eq!(checked, 5);
}

/// What [`late_opponent_run`] saw from the opponent's start-countdown call on.
struct LateOpponent {
    /// The opponent's pre-race calls after its start-countdown call.
    calls: Vec<(u16, u32)>,
    /// ScriptedInputGoal creations after it.
    scripted: usize,
    stage: drag_race::Opponent,
}

/// Drive drag_race_001 to its lane choice with the human in its lane; the
/// opponent's goal-reached report goes `report_goal_at` ms after the
/// pre-game frame. Steps to the countdown frame and returns the opponent's
/// pre-race calls (go-to-zone exit, burnout entry and exit, arrived entry)
/// after its start-countdown call, the ScriptedInputGoal creations after it
/// and the opponent's final stage.
fn late_opponent_run(report_goal_at: u64) -> Option<LateOpponent> {
    let mut installed = installed()?;
    let id = "gameplay/gamemodes/drag_race_001";
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let world = world(&mut installed, &prepared);
    let content = Arc::new(prepared.contents().next().unwrap().clone());
    let (mut h, mut run, mut now, frame, intro) = drive_to_intro_end(&world, content);
    let lanes = h.content.drag_states().unwrap().lanes.clone();
    let content = h.content.clone();
    let s = |field: usize| event_logic::selector(content.game_mode_layout(), field).unwrap();
    let pregame = now;
    drag_lane_choice(&mut h, &mut run, &mut now, &frame, intro);
    let Some((ai, _, drag_race::Opponent::Approach { goal })) =
        h.race().drag.as_ref().unwrap().opponent
    else {
        panic!("opponent approach")
    };
    drag_human_in_lane(&mut h, &mut run, &mut now);
    let pre_race = [
        (s(lanes.ai_goto[0]), 1),
        (s(lanes.ai_burnout), 0),
        (s(lanes.ai_burnout), 1),
        (s(lanes.ai_arrived), 0),
    ];
    let mut started = false;
    let mut after = Vec::new();
    let mut scripted = 0;
    while h.race().phase == Phase::PreRace {
        let inputs = if now + 100 == pregame + report_goal_at {
            vec![rpc(&[goal], 0, 0, &[(0, 7)])]
        } else {
            vec![]
        };
        let delivered = step(&mut h, inputs, &mut run, &mut now);
        let calls = opponent_calls(&h, &delivered, ai);
        let from = if started {
            Some(0)
        } else {
            calls
                .iter()
                .position(|&c| c == (s(lanes.ai_start), 0))
                .map(|at| at + 1)
        };
        if let Some(from) = from {
            if started {
                scripted += delivered
                    .sections
                    .iter()
                    .chain(delivered.entries.iter().map(|e| &e.0))
                    .flat_map(|s| &s.records)
                    .filter(|r| {
                        matches!(
                            r.initial,
                            Some(nfs_world::replication::Initial::ScriptedInputGoal(_))
                        )
                    })
                    .count();
            }
            started = true;
            after.extend(calls[from..].iter().filter(|c| pre_race.contains(c)));
        }
        assert!(now < pregame + 30_000, "start");
    }
    assert!(started, "opponent start-countdown state");
    let stage = h.race().drag.as_ref().unwrap().opponent.unwrap().2;
    Some(LateOpponent {
        calls: after,
        scripted,
        stage,
    })
}

/// The opponent's goal reached 16 s after the start areas: its 5 s burnout
/// would end after the start-countdown states (20 s), which end its pre-race
/// steps, so neither its burnout end nor its arrived state follows them.
#[test]
fn a_drag_opponent_burnout_pending_at_the_start_ends_with_the_start_states() {
    let Some(LateOpponent {
        calls: after,
        scripted,
        stage,
    }) = late_opponent_run(16_000)
    else {
        return;
    };
    assert_eq!(after, [], "opponent pre-race calls after its start state");
    assert_eq!(scripted, 0);
    assert_eq!(stage, drag_race::Opponent::Started);
}

/// The opponent's goal reached only after the start-countdown states (22 s):
/// the late report gives it no burnout state and no scripted burnout goal.
#[test]
fn a_late_drag_opponent_goal_report_after_the_start_states_changes_nothing() {
    let Some(LateOpponent {
        calls: after,
        scripted,
        stage,
    }) = late_opponent_run(22_000)
    else {
        return;
    };
    assert_eq!(after, [], "opponent pre-race calls after its start state");
    assert_eq!(scripted, 0, "a burnout goal after the start states");
    assert_eq!(stage, drag_race::Opponent::Started);
}

/// `selectclosestzone` takes zone 1 on a tie (CompareFloat #6: `A<=B` leads
/// to 'To Zone 1'), the nearer zone otherwise.
#[test]
fn the_closest_drag_zone_takes_zone_one_on_a_tie() {
    let points = [[0., 0., 0.], [2., 0., 0.]];
    assert_eq!(drag_race::closest_zone([1., 0., 0.], &points), 0);
    assert_eq!(drag_race::closest_zone([1., 5., -3.], &points), 0);
    assert_eq!(drag_race::closest_zone([0.9, 0., 0.], &points), 0);
    assert_eq!(drag_race::closest_zone([1.1, 0., 0.], &points), 1);
}

/// A drag's join allocates its own logics, the telemetry, the intro
/// participant, the restart and the leave logic ahead of the intro, in the
/// order both official drags allocate them (E1285 #1794-#1803, outlaw-drag 001
/// #3866-#3875); the pre-game frame deletes them in ascending ghost id, so
/// this allocation is that frame's official order (the intro after the
/// leave logic). How the captures split the creations over the join frame
/// and the next differs, and is not modelled: all go with the mode. The
/// events-scene logics are allocated around the mode (`eventstartinglogic`
/// and `eventlogictelemetrylogic` below it, `participantingamemodelogic`
/// right after it: E1285 #1790, #1791, #1793; outlaw-drag 001 #3862, #3863,
/// #3865) and created in the frame after the mode's, as both captures do.
#[test]
fn a_drag_join_creates_its_logics_in_the_official_allocation_order() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&["gameplay/gamemodes/drag_race_001"]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let world = world(&mut installed, &prepared);
    let content = Arc::new(prepared.contents().next().unwrap().clone());
    let mut h = harness(&world, content);
    let mut run = Run::default();
    let mut now = 1_000;
    let input = start_crossing(&h);
    step(&mut h, vec![input], &mut run, &mut now);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    let join = step(&mut h, vec![logic(START, area[1])], &mut run, &mut now);
    let mut created = join.created();
    created.extend(step(&mut h, vec![], &mut run, &mut now).created());
    // The section (one host frame each) that creates a ghost.
    let frame = |ghost: u16| {
        join.sections
            .iter()
            .position(|s| s.records.iter().any(|r| r.id == ghost))
    };
    let race = h.race();
    let Some((Sequence::Intro, intro, _)) = race.sequence else {
        panic!("intro sequence {:?}", race.sequence)
    };
    let [starting, logic_telemetry] =
        h.listener.event_state.entries[&h.participant].selected_children[&h.content.record_id()];
    let [in_game] = race.scene[..] else {
        panic!("scene logics {:?}", race.scene)
    };
    let mode_frame = frame(intro).expect("the intro in the join's sections");
    for ghost in [starting, logic_telemetry, in_game] {
        assert_eq!(
            frame(ghost),
            Some(mode_frame + 1),
            "scene logic #{ghost} not created in the frame after the join's (mode to intro)"
        );
    }
    let scene = [starting, logic_telemetry, race.game_mode, in_game];
    assert!(
        scene.is_sorted() && in_game < race.logics[&Logic::CheckLocal],
        "allocation {scene:?} (eventstartinglogic, eventlogictelemetrylogic, mode, \
         participantingamemodelogic) out of the official order"
    );
    let mut ids: Vec<u16> = [
        Logic::CheckLocal,
        Logic::Fpp,
        Logic::FailedStart,
        Logic::ForceManual,
        Logic::PerfectLaunch,
        Logic::Telemetry,
        Logic::Intro,
        Logic::Restart,
        Logic::Leave,
    ]
    .iter()
    .map(|l| {
        let id = race.logics[l];
        assert!(
            created.contains(&id),
            "{l:?} #{id} not created in {created:?}"
        );
        id
    })
    .collect();
    ids.push(intro);
    assert!(
        ids.is_sorted(),
        "join allocation {ids:?} (check, fpp, failed start, manual gearbox, perfect launch, \
         telemetry, intro participant, restart, leave, intro) out of the official order"
    );
}

/// A human still approaching its lane when the start stopwatch fires takes
/// transition #219 into `dragracefailedstartstate` (its updateable state, in
/// the start-countdown frame, instead of the start-countdown state) and
/// leaves from it as a timed-out DNF (no official false start; the state's
/// completion into the DNF state is not traced).
#[test]
fn a_drag_human_outside_its_lane_at_the_start_false_starts() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&["gameplay/gamemodes/drag_race_001"]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let world = world(&mut installed, &prepared);
    let content = Arc::new(prepared.contents().next().unwrap().clone());
    let (mut h, mut run, mut now, frame, intro) = drive_to_intro_end(&world, content);
    let pregame = now;
    drag_lane_choice(&mut h, &mut run, &mut now, &frame, intro);
    let states = h.content.drag_states().unwrap().clone();
    let layout = h.content.game_mode_layout().clone();
    let s = |field: usize| event_logic::selector(&layout, field).unwrap();
    while h.race().exit.is_none() {
        step(&mut h, vec![], &mut run, &mut now);
        assert!(now < pregame + 40_000, "no start");
    }
    assert!(now >= pregame + drag_race::START_DELAY_MS, "start at {now}");
    for _ in 0..3 {
        step(&mut h, vec![], &mut run, &mut now);
    }
    assert_eq!(h.race().exit, Some(Exit::TimedOut));
    let goto = (s(states.lanes.human_goto[1]), 1);
    let failed = s(states.false_start);
    let at = run
        .calls
        .iter()
        .position(|&c| c == goto)
        .unwrap_or_else(|| panic!("no {goto:?} in {:?}", run.calls));
    assert_eq!(run.calls[at + 1], (failed, 0), "{:?}", run.calls);
    assert!(
        run.calls[at + 2..].contains(&(failed, 1)),
        "{:?}",
        run.calls
    );
    assert!(!run.calls.contains(&(s(states.lanes.human_start), 0)));
}

/// Report the human's car at rest burning out (E1285 4111.053-4116.969 s:
/// control values 8 and 9 at 7, full throttle and brake, and the rear wheel
/// pairs' slip at 127, 5.0) or released (both 0, no slip), received at `at`.
fn report_burnout(h: &mut Harness, burning: bool, at: u64) {
    let players = &mut h.listener.players;
    let mut physics = players
        .vehicle_physics(HOST_SELECTOR as u8, fixture::PERSONA, h.car)
        .unwrap();
    let pedal = if burning { 7 } else { 0 };
    physics.controls.values[8] = pedal;
    physics.controls.values[9] = pedal;
    let slip = if burning { 127 } else { 0 };
    physics.controls.wheel_pairs = Some([[0, 0], [0, 0], [slip, 0], [slip, 0]]);
    players
        .set_vehicle_physics(HOST_SELECTOR as u8, fixture::PERSONA, h.car, physics)
        .unwrap();
    players.record_pose(h.car, at).unwrap();
}

/// drag_race_001 to the human's burnout state in zone 2 with the burnout
/// reported from then on; released after `release_ms` when given. Steps
/// until the ready state and returns the harness, the run, the time, the
/// burnout's start and the ready frame's delivery.
fn drag_burnout_to_ready(release_ms: Option<u64>) -> Option<(Harness, Run, u64, u64, Delivered)> {
    let mut installed = installed()?;
    let prepared = installed.prepare(&["gameplay/gamemodes/drag_race_001"]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let world = world(&mut installed, &prepared);
    let content = Arc::new(prepared.contents().next().unwrap().clone());
    let (mut h, mut run, mut now, frame, intro) = drive_to_intro_end(&world, content);
    drag_lane_choice(&mut h, &mut run, &mut now, &frame, intro);
    drag_human_in_lane(&mut h, &mut run, &mut now);
    let wait = h.race().logics[&Logic::WaitBurnout];
    let begin = now;
    report_burnout(&mut h, true, now);
    loop {
        if release_ms.is_some_and(|ms| now >= begin + ms) {
            report_burnout(&mut h, false, now);
        }
        let delivered = step(&mut h, vec![], &mut run, &mut now);
        let human = h.race().drag.as_ref().unwrap().human;
        if human == drag_race::Human::Ready {
            assert!(
                delivered.deleted().contains(&wait),
                "waitforburnout #{wait} not deleted with the ready state"
            );
            return Some((h, run, now, begin, delivered));
        }
        assert_eq!(human, drag_race::Human::Burnout);
        assert!(!delivered.deleted().contains(&wait), "waitforburnout gone");
        assert!(now < begin + 9_000, "no ready state");
    }
}

/// A burnout released before its target ends `waitforburnout` at the
/// release (its query's count, CompareInt #33 into transition #73; E1285:
/// released 4116.969 s after 5.9 s, ready row 4117.137): the human's burnout
/// and ready calls (s143 m1, s134 m0), the burnout logic deleted, the ready
/// logic and the three check logics created in the official order (#1836
/// ready, #1837-#1839). At the start the ready state goes (s134 m1, s112 m0)
/// with only its own logic (E1285 4125.437, outlaw-drag 001 1087.283).
#[test]
fn a_drag_burnout_released_completes_into_the_ready_state() {
    let Some((mut h, mut run, mut now, begin, frame)) = drag_burnout_to_ready(Some(2_000)) else {
        return;
    };
    assert!(
        (begin + 2_000..=begin + 2_200).contains(&now),
        "ready at {now}, burnout from {begin}"
    );
    let lanes = h.content.drag_states().unwrap().lanes.clone();
    let layout = h.content.game_mode_layout().clone();
    let s = |field: usize| event_logic::selector(&layout, field).unwrap();
    assert_eq!(
        [s(lanes.human_burnout[1]), s(lanes.human_ready[1])],
        [143, 134],
        "official selectors"
    );
    let at = run
        .calls
        .iter()
        .position(|&c| c == (143, 1))
        .unwrap_or_else(|| panic!("no s143 m1 in {:?}", run.calls));
    assert_eq!(run.calls[at + 1], (134, 0), "{:?}", run.calls);
    let race = h.race();
    let ids = [
        Logic::HumanReady,
        Logic::CheckLocal,
        Logic::Fpp,
        Logic::FailedStart,
    ]
    .map(|l| race.logics[&l]);
    let created = frame.created();
    for id in ids {
        assert!(created.contains(&id), "#{id} not created in {created:?}");
    }
    assert!(
        ids.is_sorted(),
        "ready creations {ids:?} out of the official order"
    );
    let ready = ids[0];
    while h.race().phase == Phase::PreRace {
        let delivered = step(&mut h, vec![], &mut run, &mut now);
        if run.calls.contains(&(134, 1)) {
            assert!(delivered.deleted().contains(&ready), "ready logic kept");
            for id in &ids[1..] {
                assert!(
                    !delivered.deleted().contains(id),
                    "check logic #{id} deleted"
                );
            }
            break;
        }
        assert!(now < begin + 30_000, "no start");
    }
    let at = run
        .calls
        .iter()
        .position(|&c| c == (134, 1))
        .expect("the ready state left at the start");
    assert_eq!(run.calls[at + 1], (s(lanes.human_start), 0));
}

/// A burnout held past its target ends `waitforburnout` 0.5 s after the
/// target (Math #52 into Delay #34; outlaw-medium-long: target Float
/// 6.348, the query's time from about 1532.0 s, ready row 1538.906 while
/// the client still burned): BurnoutTime_Base 5.0 plus up to
/// RandomAddition 2.0, then the delay.
#[test]
fn a_drag_burnout_held_past_its_target_completes_after_the_delay() {
    let Some((h, _, now, begin, _)) = drag_burnout_to_ready(None) else {
        return;
    };
    let elapsed = now - begin;
    assert!(
        (5_500..=7_700).contains(&elapsed),
        "ready {elapsed} ms after the burnout began"
    );
    assert!(h.race().logics.contains_key(&Logic::HumanReady));
}

/// The check logics a drag's human holds (check, view, false-start
/// messages), when it holds them.
fn check_logics(h: &Harness) -> Option<[u16; 3]> {
    let logics = &h.race().logics;
    Some([
        *logics.get(&Logic::CheckLocal)?,
        *logics.get(&Logic::Fpp)?,
        *logics.get(&Logic::FailedStart)?,
    ])
}

/// The human stops in zone `zone`'s lane and the client reports its lane
/// set (`m2` on the zone's filter).
fn drag_human_in_zone_lane(h: &mut Harness, run: &mut Run, now: &mut u64, zone: usize) {
    let lanes = h.content.drag_states().unwrap().lanes.clone();
    place_car(h, lanes.points[zone], *now);
    lane_report(h, run, now, zone, true);
    step(h, vec![], run, now);
    assert_eq!(
        h.race().drag.as_ref().unwrap().human,
        drag_race::Human::Burnout,
        "human burnout in zone {zone}"
    );
}

/// The client's report on zone `zone`'s lane filter: `m2` inside, `m3`
/// outside (official s126/s127 `m2 a103`).
fn lane_report(h: &mut Harness, run: &mut Run, now: &mut u64, zone: usize, inside: bool) {
    let lanes = h.content.drag_states().unwrap().lanes.clone();
    let t = 60.0f64.to_bits();
    let gm = h.race().game_mode;
    let selector =
        event_logic::selector(h.content.game_mode_layout(), lanes.filters[zone]).unwrap();
    let report = rpc(
        &[gm, h.participant],
        selector,
        if inside { 2 } else { 3 },
        &[(t >> 32, 32), (t & 0xffff_ffff, 32), (0, 32), (0, 7)],
    );
    step(h, vec![report], run, now);
}

/// A zone-2 human still in its burnout state when the start stopwatch fires
/// (never burned, so `waitforburnout` never completed) gets the check
/// logics back with the start-countdown state: their adapter
/// (`dragracegamemode` #201) lists `StartCountDownState` #63, and the
/// zone-2 burnout state had deleted them. No capture shows this path; the
/// frame's order (the minigame, then the check logics) is inferred.
#[test]
fn a_zone_two_drag_human_starting_from_its_burnout_gets_its_check_logics() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&["gameplay/gamemodes/drag_race_001"]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let world = world(&mut installed, &prepared);
    let content = Arc::new(prepared.contents().next().unwrap().clone());
    let (mut h, mut run, mut now, frame, intro) = drive_to_intro_end(&world, content);
    drag_lane_choice(&mut h, &mut run, &mut now, &frame, intro);
    drag_human_in_lane(&mut h, &mut run, &mut now);
    assert_eq!(check_logics(&h), None, "zone 2's burnout deletes them");
    let lanes = h.content.drag_states().unwrap().lanes.clone();
    let layout = h.content.game_mode_layout().clone();
    let s = |field: usize| event_logic::selector(&layout, field).unwrap();
    let begin = now;
    let start = loop {
        let delivered = step(&mut h, vec![], &mut run, &mut now);
        if run.calls.contains(&(s(lanes.human_start), 0)) {
            break delivered;
        }
        assert_eq!(
            h.race().drag.as_ref().unwrap().human,
            drag_race::Human::Burnout
        );
        assert!(now < begin + 40_000, "no start");
    };
    let at = run
        .calls
        .iter()
        .position(|&c| c == (s(lanes.human_start), 0))
        .unwrap();
    assert_eq!(run.calls[at - 1], (s(lanes.human_burnout[1]), 1));
    let checks = check_logics(&h).expect("check logics with the start-countdown state");
    let rpm = h.race().logics[&Logic::InPlaceRpm];
    let created = start.created();
    for id in checks.iter().chain([&rpm]) {
        assert!(created.contains(id), "#{id} not created in {created:?}");
    }
    assert!(
        [rpm, checks[0], checks[1], checks[2]].is_sorted(),
        "start creations {rpm} {checks:?}"
    );
}

/// Zone 1's burnout state holds the check logics (official robyn 003: kept
/// through its burnout entry 2543.528, the ready row 2550.528 creating only
/// the ready logic with s95 m1 and s114 m0); the start deletes the ready
/// logic only.
#[test]
fn a_zone_one_drag_human_keeps_its_check_logics_through_its_burnout() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&["gameplay/gamemodes/drag_race_001"]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let world = world(&mut installed, &prepared);
    let content = Arc::new(prepared.contents().next().unwrap().clone());
    let (mut h, mut run, mut now, _, _) = drive_to_intro_end(&world, content);
    let lanes = h.content.drag_states().unwrap().lanes.clone();
    let layout = h.content.game_mode_layout().clone();
    let s = |field: usize| event_logic::selector(&layout, field).unwrap();
    assert_eq!(
        [s(lanes.human_burnout[0]), s(lanes.human_ready[0])],
        [95, 114],
        "official selectors"
    );
    let [a, b] = lanes.points;
    place_car(&mut h, [0, 1, 2].map(|k| a[k] * 0.75 + b[k] * 0.25), now);
    let begin = now;
    while h.race().drag.as_ref().unwrap().zone.is_none() {
        step(&mut h, vec![], &mut run, &mut now);
        assert!(now < begin + 1_000, "lane choice");
    }
    assert_eq!(h.race().drag.as_ref().unwrap().zone, Some(0));
    let checks = check_logics(&h).expect("check logics before the burnout");
    let wait = h.race().logics[&Logic::WaitArea];
    place_car(&mut h, lanes.points[0], now);
    lane_report(&mut h, &mut run, &mut now, 0, true);
    let entry = step(&mut h, vec![], &mut run, &mut now);
    for id in checks {
        assert!(!entry.deleted().contains(&id), "#{id} deleted at the entry");
    }
    assert_eq!(
        h.race().drag.as_ref().unwrap().human,
        drag_race::Human::Burnout
    );
    assert!(
        !h.race().logics.contains_key(&Logic::WaitArea),
        "#{wait} kept"
    );
    assert_eq!(
        check_logics(&h),
        Some(checks),
        "zone 1's burnout keeps them"
    );
    let burn = now;
    report_burnout(&mut h, true, now);
    let ready = loop {
        if now >= burn + 2_000 {
            report_burnout(&mut h, false, now);
        }
        let delivered = step(&mut h, vec![], &mut run, &mut now);
        for id in checks {
            assert!(!delivered.deleted().contains(&id), "#{id} deleted");
        }
        if h.race().drag.as_ref().unwrap().human == drag_race::Human::Ready {
            break delivered;
        }
        assert!(now < burn + 9_000, "no ready state");
    };
    let at = run
        .calls
        .iter()
        .position(|&c| c == (95, 1))
        .unwrap_or_else(|| panic!("no s95 m1 in {:?}", run.calls));
    assert_eq!(run.calls[at + 1], (114, 0), "{:?}", run.calls);
    let ready_logic = h.race().logics[&Logic::HumanReady];
    let created = ready.created();
    assert!(created.contains(&ready_logic), "{created:?}");
    for id in checks {
        assert!(!created.contains(&id), "#{id} created again");
    }
    assert_eq!(check_logics(&h), Some(checks));
    loop {
        let delivered = step(&mut h, vec![], &mut run, &mut now);
        if run.calls.contains(&(114, 1)) {
            assert!(delivered.deleted().contains(&ready_logic));
            for id in checks {
                assert!(!delivered.created().contains(&id));
                assert!(!delivered.deleted().contains(&id));
            }
            break;
        }
        assert!(now < burn + 40_000, "no start");
    }
    assert_eq!(check_logics(&h), Some(checks));
}

/// A held burnout whose lane gate falls (the client reports the car out of
/// its lane set) after 0.5 s completes into the ready state at once
/// (`waitforburnout` CompareBool #29 OnFalse into CompareBool #31 on And
/// #23, OnTrue into #73). No official capture shows this path.
#[test]
fn a_drag_burnout_leaving_its_lane_after_half_a_second_completes() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&["gameplay/gamemodes/drag_race_001"]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let world = world(&mut installed, &prepared);
    let content = Arc::new(prepared.contents().next().unwrap().clone());
    let (mut h, mut run, mut now, frame, intro) = drive_to_intro_end(&world, content);
    drag_lane_choice(&mut h, &mut run, &mut now, &frame, intro);
    drag_human_in_zone_lane(&mut h, &mut run, &mut now, 1);
    let begin = now;
    report_burnout(&mut h, true, now);
    while now < begin + 1_500 {
        step(&mut h, vec![], &mut run, &mut now);
        assert_eq!(
            h.race().drag.as_ref().unwrap().human,
            drag_race::Human::Burnout
        );
    }
    report_burnout(&mut h, true, now);
    lane_report(&mut h, &mut run, &mut now, 1, false);
    let left = now;
    while h.race().drag.as_ref().unwrap().human == drag_race::Human::Burnout {
        report_burnout(&mut h, true, now);
        step(&mut h, vec![], &mut run, &mut now);
        assert!(now < left + 500, "no ready state after the lane gate fell");
    }
    assert_eq!(
        h.race().drag.as_ref().unwrap().human,
        drag_race::Human::Ready
    );
    let at = run
        .calls
        .iter()
        .position(|&c| c == (143, 1))
        .unwrap_or_else(|| panic!("no s143 m1 in {:?}", run.calls));
    assert_eq!(run.calls[at + 1], (134, 0), "{:?}", run.calls);
    assert!(check_logics(&h).is_some());
}

// Executes: EVT-SPR-001
// Spec: EVT-SPR-001
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_evt_spr_001() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/events/sprint-and-circuit.feature"
        )),
        "EVT-SPR-001",
        || {
            (
                installed().expect("requires the installed event catalog"),
                Vec::new(),
            )
        },
        |(installed, checks), keyword, step| {
            match (keyword, step) {
                ("Given", "the driver can enter the installed sprint and circuit routes") => {
                    assert!(
                        !installed
                            .family(event_logic::request::SPRINT_MODE)
                            .is_empty()
                    );
                    assert!(
                        !installed
                            .family(event_logic::request::CIRCUIT_MODE)
                            .is_empty()
                    );
                }
                (
                    "When",
                    "the driver crosses the checkpoints of each route in order through its final lap",
                ) => {
                    for family in [
                        event_logic::request::SPRINT_MODE,
                        event_logic::request::CIRCUIT_MODE,
                    ] {
                        let ids = installed.family(family);
                        let prepared =
                            installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
                        assert!(prepared.refused().is_empty());
                        assert_eq!(prepared.contents().count(), ids.len());
                        let world = world(installed, &prepared);
                        for content in prepared.contents() {
                            let course = &content.event().game_mode;
                            let expected = course.checkpoints.len() * usize::from(course.laps);
                            assert!(expected > 0);
                            let result = drive(&world, Arc::new(content.clone()));
                            checks.push((expected, result));
                        }
                    }
                }
                (
                    "Then",
                    "the server reports each checkpoint and lap in sequence and credits one finish per completed route",
                ) => {
                    for (expected, run) in checks.iter() {
                        assert_eq!(run.crossings, *expected);
                        assert_eq!(run.position, Some(1));
                        assert_eq!(run.credits, 1);
                        assert!(run.race_ms.unwrap() > 0);
                    }
                    assert!(!checks.is_empty());
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: EVT-DRF-001
// Spec: EVT-DRF-001
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_evt_drf_001() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/events/drift-trials-and-contests.feature"
        )),
        "EVT-DRF-001",
        || {
            (
                installed().expect("requires the installed drift catalog"),
                Vec::new(),
            )
        },
        |(installed, results), keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "a drift trial defines a score target and passed and failed reward tiers",
                ) => {
                    assert!(
                        installed
                            .family(event_logic::request::DRIFT_TRIAL_MODE)
                            .iter()
                            .any(|id| id == "gameplay/gamemodes/drifttrial_023_nar")
                    );
                }
                (
                    "When",
                    "the driver finishes with a score just below the target or exactly on it",
                ) => {
                    let prepared = installed.prepare(&["gameplay/gamemodes/drifttrial_023_nar"]);
                    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
                    let world = world(installed, &sprint);
                    let scoring = scoring_for(installed, &prepared);
                    let trial = prepared.contents().next().unwrap();
                    let e = trial.event();
                    let target = e.game_mode.target_score.unwrap() as i32;
                    for (score, passed) in [(target - 1, false), (target, true)] {
                        let run = drive_drift(
                            &world,
                            Arc::new(trial.clone()),
                            scoring.clone(),
                            &DriftScores {
                                human: score,
                                opponents: vec![0; e.ai.spawns.len()],
                            },
                            None,
                            None,
                        );
                        let expected = if passed {
                            (e.rewards.cash, e.rewards.rep)
                        } else {
                            (e.failed_cash.unwrap(), e.failed_rep.unwrap())
                        };
                        results.push((score, expected, run));
                    }
                }
                (
                    "Then",
                    "the server reports the banked score and pays the failed tier below target and the passed tier at target",
                ) => {
                    assert_ne!(results[0].1, results[1].1);
                    for (score, (cash, rep), run) in results {
                        assert_eq!(run.score, Some(*score));
                        assert_eq!(run.cash, Some(*cash as u32));
                        assert_eq!(run.rep, Some(*rep));
                    }
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: EVT-DRF-002
// Spec: EVT-DRF-002
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_evt_drf_002() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/events/drift-trials-and-contests.feature"
        )),
        "EVT-DRF-002",
        || {
            (
                installed().expect("requires the installed drift contest"),
                Vec::new(),
            )
        },
        |(installed, results), keyword, step| {
            match (keyword, step) {
                ("Given", "a timed drift contest has the driver and three opponents") => {
                    let prepared = installed.prepare(&["gameplay/gamemodes/driftcontest_029_nar"]);
                    let event = prepared.contents().next().unwrap().event();
                    assert_eq!(event.ai.spawns.len(), 3);
                    assert!(event.game_mode.event_time.unwrap() > 0.);
                }
                (
                    "When",
                    "the contest timer expires with the driver scoring above everyone or below everyone",
                ) => {
                    let prepared = installed.prepare(&["gameplay/gamemodes/driftcontest_029_nar"]);
                    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
                    let world = world(installed, &sprint);
                    let scoring = scoring_for(installed, &prepared);
                    let contest = prepared.contents().next().unwrap();
                    for human in [52_970, 107] {
                        let scores = DriftScores {
                            human,
                            opponents: vec![17_848, 16_822, 9_000],
                        };
                        results.push(drive_drift(
                            &world,
                            Arc::new(contest.clone()),
                            scoring.clone(),
                            &scores,
                            None,
                            None,
                        ));
                    }
                }
                (
                    "Then",
                    "the server reports first or fourth place respectively and grants the corresponding cash and event REP",
                ) => {
                    assert_eq!(
                        (results[0].position, results[0].cash, results[0].rep),
                        (Some(1), Some(4000), Some(13500))
                    );
                    assert_eq!(
                        (results[1].position, results[1].cash, results[1].rep),
                        (Some(4), Some(500), Some(1500))
                    );
                }
                _ => return false,
            }
            true
        },
    );
}

mod build02_lull;
mod build02_session;
mod build02_time_attack;
mod build02_time_trial;
mod build03_dual_race;
mod build03_gymkhana;
mod busted_in_event;
mod completion_fires;
mod crew01;
mod crew01_session;
mod dragrace01_announce;
mod dragrace01_session;
mod drift_owner_keys;
mod drift_trial_opponent_order;
mod drift_trial_order;
mod drift_trial_start_order;
mod eddie01_session;
mod level_unlock_order;
mod ordinary_story_category;
mod outlaw02_tail;
mod pursuit_instance_mode;
mod speed01;
mod speed01_fork_session;
mod speed01_session;
mod speed_matching;
mod start_area_swap_order;
mod story_session;
mod style01;
mod thread_past_items;
mod time_trial_result_frame;
mod time_trial_result_set;
mod trial_position;
