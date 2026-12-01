// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Offline replay of vehicle samples through installed scoring logics, in the
//! host's schedule: fixed 1/30 s world ticks from the first sample, each
//! participant holding its latest sample, pass 0 (queries, stopwatches) of
//! every session, then one walk over the shared delay order of all sessions
//! (`walk_delays`, the traced native realm list). `REPLAY_DELAYS=session`
//! instead runs the earlier schedule: each session its own delay queue,
//! ticked per sample in steps of at most 1/30 s over the time since the
//! previous sample (capped at 0.5 s).
//!
//! Prints JSON lines: synchronized changes, participant property writes and
//! keeper awards with their category. The spec and sample files are local
//! inputs supplied by the caller; this tool holds no captured data.
//!
//! usage: drift_score_replay <game-directory> <spec.json>
//! spec.json: {
//!   "event": "gameplay/gamemodes/drifttrial_023_nar" | null (free roam),
//!   "logic": "gameplay/scoring/drifttrialscorelogic" | null,
//!   "timer_start_ms": 0,          // timed modes: when TimeLeft starts falling
//!   "participants": [{"id": 1, "human": true, "samples": "player.json",
//!                     "sessions": ["acquisition", "driving", "logic"]}]
//! }
//! samples: [{"t_ms", "position", "quaternion", "velocity",
//!            "angular_velocity", "airborne", "crashed",
//!            "controls": [steering, throttle, brake, handbrake] (raw chassis
//!            control values 7..=10, optional)}]
//!
//! Optional exact inputs: `tick_origin_ms` selects the world grid epoch;
//! participant `starts_ms` maps each session name to its activation time.
//! These times must be justified separately from replicated publication times.
//! Participant `owned` supplies an UpdateItems `items` path, installed catalog
//! `content` directory, `vehicle` item ID and optional `nitrous_start_ms`.
//! `nitrous_requests` contain arrival `t_ms`, `active`, and `client_seconds`.
//! Samples may supply `clock` and complete `wire_controls` using the canonical
//! PhysicsControls field names. Partial wheel reports retain measured history.
//! Owned inputs require the shared schedule without lag/lookahead overrides.
//! Missing inputs remain absent; the tool does not infer them from awards.
//!
//! Vehicle queries see the latest velocity with the pose of one world tick
//! earlier, as the server does (`Players::pose_at`); `REPLAY_POSE=latest`
//! pairs both from the same sample, `REPLAY_POSE=previous` takes the pose of
//! the sample before the latest, `REPLAY_POSE=report` takes the report's own
//! pose instead of the keyframed body's step towards it, and
//! `REPLAY_POSE=interp` moves a keyframed
//! pose from the previous sample to the next over their client-tick gap
//! (comparison runs; samples may carry `"revision"`).
use nfs_content::{
    Options,
    assets::AssetIndex,
    scoring::content::{Field, TimedChannel},
};
use nfs_world::{
    replication::vehicle::{PhysicsControls, chassis::Motion, orientation::basis_from_quaternion},
    scoring::{
        delay::Sequence,
        donut,
        interpreter::{Award, Category, Inputs, Output, Session, walk_delays},
        participant_sets::Change,
        program::Program,
        road_network::Network,
        value::Value,
    },
};
use serde_json::json;
#[path = "drift_score_replay/input.rs"]
mod input;
use input::{NitrousRequest, OwnedSpec, WireControls};
use nfs_server::scoring::input::Nitrous;
use nfs_world::scoring::stats::Stats;
#[cfg(test)]
#[path = "drift_score_replay/input_tests.rs"]
mod input_tests;
use std::{cell::RefCell, collections::BTreeMap, path::PathBuf, sync::Arc};

/// Replay settings; the binary takes them from the `REPLAY_*` variables.
#[derive(Clone, Debug, Default)]
struct Settings {
    session_delays: bool,
    stale_stop: bool,
    lag_ms: f64,
    tick50: bool,
    pose: Option<String>,
}
impl Settings {
    fn from_env() -> Result<Self, Failure> {
        Ok(Self {
            session_delays: std::env::var("REPLAY_DELAYS").is_ok_and(|v| v == "session"),
            stale_stop: std::env::var("REPLAY_STALE").is_ok_and(|v| v == "stop"),
            lag_ms: std::env::var("REPLAY_LAG_MS")
                .ok()
                .map_or(Ok(0.), |v| v.parse())?,
            tick50: std::env::var("REPLAY_SAMPLE").is_ok_and(|v| v == "tick50"),
            pose: std::env::var("REPLAY_POSE").ok(),
        })
    }
}

thread_local! {
    static SETTINGS: RefCell<Settings> = RefCell::new(Settings::default());
    /// When set, output records are collected here instead of printed.
    static CAPTURE: RefCell<Option<Vec<serde_json::Value>>> = const { RefCell::new(None) };
}

fn emit(record: serde_json::Value) {
    CAPTURE.with(|capture| match capture.borrow_mut().as_mut() {
        Some(records) => records.push(record),
        None => println!("{record}"),
    });
}

#[derive(Clone, serde::Deserialize)]
struct Sample {
    t_ms: u64,
    position: [f32; 3],
    quaternion: [f32; 4],
    velocity: [f32; 3],
    angular_velocity: [f32; 3],
    airborne: bool,
    crashed: bool,
    #[serde(default)]
    controls: Option<[u16; 4]>,
    #[serde(default)]
    revision: Option<u32>,
    /// Full decoded chassis controls. Never reconstructed from score outputs.
    #[serde(default)]
    wire_controls: Option<WireControls>,
    #[serde(default)]
    clock: Option<f64>,
}

/// A pose: orientation quaternion and position.
type Pose = ([f32; 4], [f32; 3]);

#[derive(serde::Deserialize)]
struct Spec {
    event: Option<String>,
    logic: Option<String>,
    #[serde(default)]
    timer_start_ms: u64,
    participants: Vec<ParticipantSpec>,
    /// Explicit world-grid epoch in the same time domain as samples.
    #[serde(default)]
    tick_origin_ms: f64,
    /// Client query reports, each to one session's serializer selector.
    #[serde(default)]
    reports: Vec<ReportSpec>,
}

#[derive(serde::Deserialize)]
struct ReportSpec {
    t_ms: u64,
    participant: u64,
    session: String,
    selector: u16,
    #[serde(default)]
    value: i32,
    #[serde(default)]
    values: [f32; 4],
}

#[derive(serde::Deserialize)]
struct ParticipantSpec {
    id: u64,
    human: bool,
    samples: PathBuf,
    sessions: Vec<String>,
    /// Omitted kinds start at the first sample, preserving legacy fixtures.
    /// Creation publication alone does not establish this activation time.
    #[serde(default)]
    starts_ms: BTreeMap<String, u64>,
    #[serde(default)]
    owned: Option<OwnedSpec>,
    #[serde(default)]
    nitrous_requests: Vec<NitrousRequest>,
}

const TICK_SECONDS: f32 = 1.0 / 30.0;
const MAX_TICK_SECONDS: f32 = 0.5;
const TICK_MS: f64 = 1000.0 / 30.0;

type Failure = Box<dyn std::error::Error>;

struct Running {
    participant: u64,
    name: String,
    session: Session,
    names: Arc<Vec<String>>,
    categories: Arc<BTreeMap<u32, Category>>,
    timed: Option<TimedChannel>,
    /// RPC selector of each serializer to its graph node.
    selectors: BTreeMap<u16, u16>,
    start_ms: u64,
    started: bool,
    initial_sets: Vec<Change>,
}

struct Rider {
    id: u64,
    samples: Vec<Sample>,
    next: usize,
    last_ms: Option<u64>,
    stats: Option<Stats>,
    nitrous: Option<Nitrous>,
    requests: Vec<NitrousRequest>,
    next_request: usize,
    reported: bool,
}

fn names(program: &Program) -> Arc<Vec<String>> {
    Arc::new(
        program
            .nodes
            .iter()
            .map(|n| {
                format!(
                    "{}:{}",
                    n.identity.asset.rsplit('/').next().unwrap_or(""),
                    n.identity.index
                )
            })
            .collect(),
    )
}

/// The output record of one synchronized node change.
fn synced_record(
    t_ms: f64,
    participant: u64,
    session: &str,
    (node, name): (u16, &str),
    value: &Value,
) -> serde_json::Value {
    json!({"t_ms": t_ms, "participant": participant, "session": session,
           "node": node, "name": name, "value": format!("{value:?}")})
}

/// The output record of one keeper award with its category.
fn award_record(
    t_ms: f64,
    participant: u64,
    session: &str,
    award: &Award,
    category: Option<Category>,
) -> serde_json::Value {
    json!({"t_ms": t_ms, "participant": participant, "session": session,
           "award": award.amount, "keeper": award.keeper,
           "category": category.map(|c| format!("{c:?}"))})
}

fn print(t_ms: f64, run: &Running, out: &Output) {
    for (node, value) in &out.synced {
        emit(synced_record(
            t_ms,
            run.participant,
            &run.name,
            (*node, &run.names[usize::from(*node)]),
            value,
        ));
    }
    for write in &out.participant_properties {
        emit(
            json!({"t_ms": t_ms, "participant": run.participant, "session": run.name,
                   "property_write": format!("{write:?}")}),
        );
    }
    for award in &out.awards {
        emit(award_record(
            t_ms,
            run.participant,
            &run.name,
            award,
            run.categories.get(&award.keeper).copied(),
        ));
    }
}

fn inputs(
    participant: u64,
    sample: &Sample,
    pose: Option<Pose>,
    road: &Network,
    now: f64,
) -> Result<Inputs, Failure> {
    let mut vehicle = nfs_server::scoring::input::vehicle(
        1,
        &Motion {
            identity: 0,
            revision: sample.revision.unwrap_or(0),
            position: sample.position,
            quaternion: sample.quaternion,
            velocity: sample.velocity,
            angular_velocity: sample.angular_velocity,
        },
        sample
            .wire_controls
            .as_ref()
            .map(WireControls::wire)
            .as_ref(),
        None,
    )?;
    if sample.wire_controls.is_none() {
        vehicle.airborne = Some(sample.airborne);
        vehicle.state_3c230e35 = Some(sample.crashed);
    }
    if let Some(raw) = sample.controls {
        if sample.wire_controls.is_some() {
            return Err("ambiguous chassis controls".into());
        }
        let mut wire = PhysicsControls {
            value3: 0,
            value6: 0,
            optional6: None,
            flag: false,
            values: [0; 11],
            flags: [false; 4],
            wheel_pairs: None,
        };
        wire.values[7..].copy_from_slice(&raw);
        vehicle.driver = Some(donut::Controls::from_wire(&wire)?);
    }
    if let Some((quaternion, position)) = pose {
        let basis = basis_from_quaternion(quaternion).map_err(|e| format!("pose: {e:?}"))?;
        vehicle.transform = [basis[0], basis[1], basis[2], position];
    }
    Ok(Inputs {
        participant,
        vehicle: Some(vehicle),
        others: vec![],
        participants: vec![],
        // The road query reads the pose (position and orientation rows).
        road: road.sample(
            vehicle.transform[3],
            sample.velocity,
            nfs_world::scoring::road_network::Heading {
                side: vehicle.transform[0],
                forward: vehicle.transform[2],
            },
        )?,
        stats: None,
        now,
        time_scale: 1.0,
    })
}

/// Add only owned inputs to the measured chassis snapshot.
fn rider_inputs(
    rider: &Rider,
    index: usize,
    road: &Network,
    now_ms: f64,
    posed: bool,
) -> Result<Inputs, Failure> {
    let sample = &rider.samples[index];
    let mut result = inputs(
        rider.id,
        sample,
        posed.then(|| pose(&rider.samples, index, now_ms)).flatten(),
        road,
        now_ms / 1000.,
    )?;
    result.stats = rider.stats;
    if let Some(vehicle) = result.vehicle.as_mut() {
        vehicle.nos = rider.nitrous.as_ref().map(Nitrous::sample);
    }
    Ok(result)
}

fn publish(t_ms: f64, run: &Running, out: &Output, riders: &mut [Rider]) -> Result<(), Failure> {
    if let Some(nitrous) = riders
        .iter_mut()
        .find(|r| r.id == run.participant)
        .and_then(|r| r.nitrous.as_mut())
    {
        nitrous.merge_buildup(out.buildup)?;
    }
    print(t_ms, run, out);
    Ok(())
}

/// Activation is an explicit input, delivered at its exact time before the
/// next fixed walk. This is not inferred from a replicated creation timestamp.
fn activate_due(
    running: &mut [Running],
    riders: &mut [Rider],
    road: &Network,
    through_ms: f64,
) -> Result<(), Failure> {
    let mut due: Vec<_> = running
        .iter()
        .enumerate()
        .filter(|(_, r)| !r.started && r.start_ms as f64 <= through_ms)
        .map(|(i, r)| (r.start_ms, i))
        .collect();
    due.sort();
    for (at, i) in due {
        for rider in &mut *riders {
            rider.reported |= rider.accept_until(at as f64)?;
        }
        let rider = riders
            .iter()
            .find(|r| r.id == running[i].participant)
            .ok_or("activation participant")?;
        let index = rider
            .next
            .checked_sub(1)
            .ok_or("activation before first measured sample")?;
        let inputs = rider_inputs(rider, index, road, at as f64, false)?;
        let run = &mut running[i];
        let out = run.session.start(&inputs)?;
        run.started = true;
        publish(at as f64, run, &out, riders)?;
        if !run.initial_sets.is_empty() {
            let out = run
                .session
                .import_participant_sets(&run.initial_sets, &inputs)?;
            publish(at as f64, run, &out, riders)?;
        }
    }
    Ok(())
}

/// Legacy fixtures activate at their first sample without accepting that
/// sample into the arrival cursor. In particular, lag must not read ahead.
fn activate_legacy(
    running: &mut [Running],
    riders: &mut [Rider],
    road: &Network,
) -> Result<(), Failure> {
    for run in running {
        let rider = riders
            .iter()
            .find(|r| r.id == run.participant)
            .ok_or("activation participant")?;
        let at = rider.samples[0].t_ms;
        let inputs = rider_inputs(rider, 0, road, at as f64, false)?;
        let out = run.session.start(&inputs)?;
        run.started = true;
        publish(at as f64, run, &out, riders)?;
        if !run.initial_sets.is_empty() {
            let out = run
                .session
                .import_participant_sets(&run.initial_sets, &inputs)?;
            publish(at as f64, run, &out, riders)?;
        }
    }
    Ok(())
}

/// The time of world walk `tick` on the grid that starts at `origin_ms`.
fn walk_ms(origin_ms: f64, tick: u64) -> f64 {
    origin_ms + tick as f64 * TICK_MS
}

fn previous_tick(begin: u64, origin_ms: f64) -> u64 {
    if origin_ms == 0. {
        // Preserve exact boundaries without floating division or overflow.
        (begin / 1000) * 30 + (begin % 1000) * 30 / 1000
    } else {
        ((begin as f64 - origin_ms) * 30. / 1000.).floor() as u64
    }
}

fn main() -> Result<(), Failure> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("usage: drift_score_replay <game-dir> <spec.json>".into());
    }
    let settings = Settings::from_env()?;
    SETTINGS.with(|s| *s.borrow_mut() = settings);
    let spec: Spec = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    replay(&args[0], &spec)
}

/// Replay one spec with the thread's settings, emitting the output records.
fn replay(game_dir: &str, spec: &Spec) -> Result<(), Failure> {
    let settings = SETTINGS.with(|s| s.borrow().clone());
    let shared = !settings.session_delays;
    let stale_stop = settings.stale_stop;
    let lag_ms = settings.lag_ms;
    let tick50 = settings.tick50;
    let mut index = AssetIndex::open(&PathBuf::from(game_dir), &Options::default())?;
    let road = index.road_network()?;
    let free = index.scoring_content("levels/genesis01/gameplay")?;
    let free_categories = Arc::new(free.categories.clone());
    let event = match &spec.event {
        Some(id) => {
            let entry = index
                .event_availability()?
                .entries
                .into_iter()
                .find(|e| &e.id == id)
                .ok_or("unknown event")?;
            let mut context = nfs_server::event_logic::request::sprint_race_007();
            context.scene.clone_from(&entry.scene);
            context.game_mode_id.clone_from(&entry.id);
            context.game_mode.clone_from(&entry.game_mode);
            context.scene_notifications.clear();
            let resolved = index.event_request(&context)?;
            Some(index.event(&resolved)?)
        }
        None => None,
    };
    let extended = spec
        .participants
        .iter()
        .any(|p| p.owned.is_some() || !p.starts_ms.is_empty() || !p.nitrous_requests.is_empty());
    if !spec.tick_origin_ms.is_finite()
        || (extended && (settings.session_delays || settings.tick50 || settings.lag_ms != 0.))
    {
        return Err(
            "owned/activation inputs require the shared arrival schedule without lag or lookahead"
                .into(),
        );
    }
    let sequence = Sequence::new();
    let mut running: Vec<Running> = Vec::new();
    let mut riders: Vec<Rider> = Vec::new();
    for p in &spec.participants {
        let samples: Vec<Sample> = serde_json::from_slice(&std::fs::read(&p.samples)?)?;
        if samples.is_empty() || samples.windows(2).any(|w| w[0].t_ms > w[1].t_ms) {
            return Err("empty or unsorted samples".into());
        }
        if p.starts_ms.keys().any(|kind| !p.sessions.contains(kind))
            || p.nitrous_requests.windows(2).any(|w| w[0].t_ms > w[1].t_ms)
        {
            return Err("unknown activation kind or unsorted requests".into());
        }
        let (stats, nitrous) = input::owned(p.owned.as_ref(), &mut index)?;
        for kind in &p.sessions {
            let (program, categories, timed, bind, fields): (
                Arc<Program>,
                _,
                _,
                Option<_>,
                Vec<Field>,
            ) = match (kind.as_str(), &event) {
                ("acquisition", _) => (
                    free.acquisition.program.clone(),
                    free_categories.clone(),
                    None,
                    None,
                    free.acquisition.fields.clone(),
                ),
                ("driving", None) => (
                    free.scoring.program.clone(),
                    free_categories.clone(),
                    None,
                    None,
                    free.scoring.fields.clone(),
                ),
                ("driving", Some(event)) => {
                    let layout = event
                        .game_mode_logics
                        .iter()
                        .find(|l| l.blueprint == nfs_server::event_logic::request::DRIVING_STYLE)
                        .ok_or("driving-style layout")?;
                    let scoring = index.event_scoring(layout)?;
                    (
                        scoring.program.clone(),
                        Arc::new(scoring.categories.clone()),
                        None,
                        None,
                        scoring.fields.clone(),
                    )
                }
                ("logic", Some(event)) => {
                    let name = spec.logic.as_deref().ok_or("no logic")?;
                    let layout = event
                        .game_mode_logics
                        .iter()
                        .find(|l| l.blueprint == name)
                        .ok_or("logic not in the event")?;
                    let (compiled, timed) = match event.game_mode.event_time {
                        Some(time) => index.event_participant_timed(layout, time)?,
                        None => (index.event_participant(layout)?, None),
                    };
                    (
                        compiled.program.clone(),
                        Arc::new(BTreeMap::new()),
                        timed,
                        Some(&event.game_mode.score_links),
                        compiled.fields.clone(),
                    )
                }
                (other, _) => return Err(format!("unknown session {other}").into()),
            };
            let mut session = Session::new(program.clone())?;
            if shared {
                session.share_delay_sequence(&sequence)?;
            }
            if let Some(links) = bind {
                for curve in &links.curves {
                    if program.nodes.iter().any(|n| {
                        matches!(&n.behavior, nfs_world::scoring::program::Behavior::LinkedCurve { source } if *source == curve.property)
                    }) {
                        session.bind_curve(curve.property.clone(), curve.curve.clone(), curve.apply)?;
                    }
                }
            }
            let initial_sets = if let (Some(links), true) = (bind, p.human) {
                links
                    .player_sets
                    .iter()
                    .map(|set| Change {
                        set: set.clone(),
                        participant: p.id,
                        member: true,
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let run = Running {
                participant: p.id,
                name: kind.clone(),
                session,
                names: names(&program),
                categories,
                timed,
                selectors: selectors(&fields),
                start_ms: p.starts_ms.get(kind).copied().unwrap_or(samples[0].t_ms),
                started: false,
                initial_sets,
            };
            running.push(run);
        }
        riders.push(Rider {
            id: p.id,
            samples,
            next: 0,
            last_ms: None,
            stats,
            nitrous,
            requests: p.nitrous_requests.clone(),
            next_request: 0,
            reported: false,
        });
    }
    let event_time = event.as_ref().and_then(|e| e.game_mode.event_time);
    let begin = riders
        .iter()
        .map(|r| r.samples[0].t_ms)
        .min()
        .ok_or("no participants")?;
    let end = riders
        .iter()
        .filter_map(|r| r.samples.last().map(|s| s.t_ms))
        .max()
        .ok_or("no participants")?;
    if spec.tick_origin_ms > begin as f64 {
        return Err("grid epoch after first sample".into());
    }
    if extended {
        activate_due(&mut running, &mut riders, &road, begin as f64)?;
    } else {
        activate_legacy(&mut running, &mut riders, &road)?;
    }
    if shared {
        let mut reports: Vec<&ReportSpec> = spec.reports.iter().collect();
        reports.sort_by_key(|r| r.t_ms);
        let mut next_report = 0;
        // Walk k at k/30 s on the absolute world grid.
        let mut tick = previous_tick(begin, spec.tick_origin_ms);
        loop {
            tick += 1;
            let now_ms = walk_ms(spec.tick_origin_ms, tick);
            if now_ms > end as f64 {
                break;
            }
            // Each participant holds its latest sample as of the sample time:
            // the walk's own time less REPLAY_LAG_MS, or with
            // REPLAY_SAMPLE=tick50 the end of the 50 ms world tick that runs
            // the walk (the listener's choice under the world-tick driver).
            let sample_ms = if tick50 {
                (now_ms / 50.).ceil() * 50.
            } else {
                now_ms
            } - lag_ms;
            if extended {
                activate_due(&mut running, &mut riders, &road, now_ms)?;
            }
            let mut current: BTreeMap<u64, Inputs> = BTreeMap::new();
            for rider in &mut riders {
                rider.reported |= rider.accept_until(sample_ms)?;
                if let Some(index) = rider.next.checked_sub(1) {
                    let mut value = rider_inputs(rider, index, &road, now_ms, false)?;
                    // Preserve legacy pose lookup's independently configured sample time.
                    if let Some((quaternion, position)) = pose(&rider.samples, index, sample_ms) {
                        let basis = basis_from_quaternion(quaternion)
                            .map_err(|e| format!("pose: {e:?}"))?;
                        value.vehicle.as_mut().ok_or("vehicle input")?.transform =
                            [basis[0], basis[1], basis[2], position];
                        let v = value.vehicle.as_ref().unwrap();
                        value.road = road.sample(
                            position,
                            v.velocity,
                            nfs_world::scoring::road_network::Heading {
                                side: basis[0],
                                forward: basis[2],
                            },
                        )?;
                    }
                    current.insert(rider.id, value);
                }
            }
            // Recorded client reports up to the sample time, before pass 0.
            while next_report < reports.len() && reports[next_report].t_ms as f64 <= sample_ms {
                let report = reports[next_report];
                next_report += 1;
                let Some(inputs) = current.get(&report.participant) else {
                    continue;
                };
                for run in running.iter_mut().filter(|r| {
                    r.started && r.participant == report.participant && r.name == report.session
                }) {
                    let out = deliver(run, report, inputs)?;
                    publish(now_ms, run, &out, &mut riders)?;
                }
            }
            // Deliver every accepted start/release snapshot before any world
            // query walk; these notifications do not advance unrelated delays.
            for rider_index in 0..riders.len() {
                let rider = &mut riders[rider_index];
                let transitions = if std::mem::take(&mut rider.reported) {
                    rider
                        .nitrous
                        .as_mut()
                        .map(Nitrous::take_transitions)
                        .unwrap_or_default()
                } else {
                    Default::default()
                };
                let id = rider.id;
                for sample in transitions {
                    let inputs = current
                        .get_mut(&id)
                        .ok_or("nitrous without chassis input")?;
                    inputs
                        .vehicle
                        .as_mut()
                        .ok_or("nitrous without vehicle")?
                        .nos = Some(sample);
                    for run in running
                        .iter_mut()
                        .filter(|r| r.started && r.participant == id)
                    {
                        let out = run.session.update_nitrous(inputs)?;
                        publish(now_ms, run, &out, &mut riders)?;
                    }
                }
                let rider = &mut riders[rider_index];
                if rider
                    .last_ms
                    .is_some_and(|last| now_ms <= last as f64 + 500.)
                    && let Some(nitrous) = &mut rider.nitrous
                {
                    nitrous.advance_to(now_ms)?;
                    if let Some(vehicle) = current.get_mut(&id).and_then(|v| v.vehicle.as_mut()) {
                        vehicle.nos = Some(nitrous.sample());
                    }
                }
            }
            for run in running.iter_mut().filter(|r| r.started) {
                let Some(inputs) = current.get(&run.participant) else {
                    continue;
                };
                if let (Some(timed), Some(total)) = (run.timed, event_time) {
                    let elapsed = ((now_ms - spec.timer_start_ms as f64) / 1000.).max(0.) as f32;
                    let left = (total - elapsed).max(0.);
                    let out = run.session.update_snapshot(
                        timed.node,
                        &[(timed.left, Value::Float(left))],
                        inputs,
                    )?;
                    publish(now_ms, run, &out, &mut riders)?;
                }
                let fresh = riders
                    .iter()
                    .find(|r| r.id == run.participant)
                    .and_then(|r| r.last_ms)
                    .is_some_and(|last| {
                        sample_ms <= last as f64 + f64::from(MAX_TICK_SECONDS) * 1000.
                    });
                if fresh {
                    let out = run.session.tick_queries(TICK_SECONDS, inputs)?;
                    publish(now_ms, run, &out, &mut riders)?;
                } else if stale_stop {
                    // REPLAY_STALE=stop: a car without a recent sample is held
                    // at rest, so its queries see no drift during the gap.
                    let mut held = inputs.clone();
                    if let Some(vehicle) = held.vehicle.as_mut() {
                        vehicle.velocity = [0.; 3];
                        vehicle.angular_velocity = [0.; 3];
                    }
                    let out = run.session.tick_queries(TICK_SECONDS, &held)?;
                    publish(now_ms, run, &out, &mut riders)?;
                }
            }
            let outputs = {
                let mut sessions: Vec<(&mut Session, &Inputs)> = Vec::new();
                let mut owners = Vec::new();
                for (i, run) in running.iter_mut().enumerate().filter(|(_, r)| r.started) {
                    if let Some(inputs) = current.get(&run.participant) {
                        owners.push(i);
                        sessions.push((&mut run.session, inputs));
                    }
                }
                walk_delays(&mut sessions, TICK_SECONDS)?
                    .into_iter()
                    .map(|(i, out)| (owners[i], out))
                    .collect::<Vec<_>>()
            };
            for (i, out) in outputs {
                publish(now_ms, &running[i], &out, &mut riders)?;
            }
        }
    } else {
        // Earlier schedule: every sample ticks its participant's sessions.
        let mut events: Vec<(u64, usize, usize)> = Vec::new();
        for (r, rider) in riders.iter().enumerate() {
            for (s, sample) in rider.samples.iter().enumerate().skip(1) {
                events.push((sample.t_ms, r, s));
            }
        }
        events.sort();
        let mut reports: Vec<&ReportSpec> = spec.reports.iter().collect();
        reports.sort_by_key(|r| r.t_ms);
        let mut next_report = 0;
        for (t_ms, r, s) in events {
            let previous = riders[r].samples[s - 1].t_ms;
            if t_ms <= previous {
                continue;
            }
            let covered = ((t_ms - previous) as f32 / 1000.).min(MAX_TICK_SECONDS);
            let id = riders[r].id;
            let mut tick = inputs(
                id,
                &riders[r].samples[s],
                pose(&riders[r].samples, s, riders[r].samples[s].t_ms as f64),
                &road,
                0.,
            )?;
            // Reports queued since the previous advance are delivered first,
            // as the listener did.
            while next_report < reports.len() && reports[next_report].t_ms <= t_ms {
                let report = reports[next_report];
                next_report += 1;
                tick.now = report.t_ms as f64 / 1000.;
                for run in running
                    .iter_mut()
                    .filter(|x| x.participant == report.participant && x.name == report.session)
                {
                    let out = deliver(run, report, &tick)?;
                    print(report.t_ms as f64, run, &out);
                }
            }
            let begin = t_ms as f64 / 1000. - f64::from(covered);
            for run in running.iter_mut().filter(|run| run.participant == id) {
                let mut remaining = covered;
                while remaining > 0. {
                    let step = remaining.min(TICK_SECONDS);
                    remaining -= step;
                    tick.now = begin + f64::from(covered - remaining);
                    if let (Some(timed), Some(total)) = (run.timed, event_time) {
                        let elapsed = ((tick.now * 1000. - spec.timer_start_ms as f64) / 1000.)
                            .max(0.) as f32;
                        let out = run.session.update_snapshot(
                            timed.node,
                            &[(timed.left, Value::Float((total - elapsed).max(0.)))],
                            &tick,
                        )?;
                        print(tick.now * 1000., run, &out);
                    }
                    let out = run.session.tick(step, &tick)?;
                    print(tick.now * 1000., run, &out);
                }
            }
        }
    }
    Ok(())
}

/// The client's RPC selector of each serializer: its ordinal among the
/// RPC-bearing serializers.
fn selectors(fields: &[Field]) -> BTreeMap<u16, u16> {
    use nfs_world::replication::entity::Kind;
    let mut sorted: Vec<_> = fields.iter().collect();
    sorted.sort_by_key(|f| f.serializer);
    let mut out = BTreeMap::new();
    let mut selector = 0u16;
    for field in sorted {
        if !matches!(
            field.kind,
            Kind::BoolProperty | Kind::FloatProperty | Kind::I32Property | Kind::StringProperty
        ) {
            out.insert(selector, field.node);
            selector += 1;
        }
    }
    out
}

/// Deliver one recorded client report to its session's query node.
fn deliver(run: &mut Running, report: &ReportSpec, inputs: &Inputs) -> Result<Output, Failure> {
    use nfs_world::scoring::reports::Report;
    let node = *run
        .selectors
        .get(&report.selector)
        .ok_or("report selector")?;
    let class = run.session.program().node(node)?.class.clone();
    let report = match class.as_str() {
        "RaceVehicleCollisionQueryEntityData" => Report::Collision {
            value: report.value,
            reference: None,
        },
        "RaceVehicleAccumulatingCollisionsQueryEntityData" => Report::CollisionWeight(report.value),
        "RaceVehicleNearMissQueryEntityData" => Report::NearMiss(report.values),
        other => return Err(format!("report to {other}").into()),
    };
    Ok(run.session.report(node, &report, inputs)?)
}

/// The pose the vehicle queries read at `at_ms` (sample `index` being the
/// latest): the newest sample at or before one world tick earlier, as
/// `Players::pose_at`; see the module notes for `REPLAY_POSE`.
fn pose(samples: &[Sample], index: usize, at_ms: f64) -> Option<Pose> {
    let of = |s: &Sample| (s.quaternion, s.position);
    let mode = SETTINGS.with(|s| s.borrow().pose.clone());
    match mode.as_deref() {
        Some("latest") => return None,
        Some("previous") => return index.checked_sub(1).map(|i| of(&samples[i])),
        _ => {}
    }
    let cutoff = at_ms - TICK_MS;
    let older = samples[..=index].partition_point(|s| s.t_ms as f64 <= cutoff);
    let n = older.checked_sub(1)?;
    if mode.as_deref() == Some("report") {
        return Some(of(&samples[n]));
    }
    if mode.as_deref() != Some("interp") {
        // The host's keyframed body steps from the pose it applied on the
        // tick before this report's own (`Players::keyframed_pose_at`).
        let applied = at_ms - ((at_ms - samples[n].t_ms as f64) / TICK_MS).floor() * TICK_MS;
        let from = samples[..n]
            .iter()
            .rposition(|s| s.t_ms as f64 <= applied - TICK_MS);
        let (quaternion, position) = of(&samples[n]);
        return Some(match from {
            Some(f) => (
                nfs_world::replication::vehicle::orientation::keyframe_step(
                    samples[f].quaternion,
                    quaternion,
                ),
                position,
            ),
            None => (quaternion, position),
        });
    }
    // Experiment: a keyframed body moving from the previous report's pose
    // to this one over the reports' client-tick gap, one host tick per step.
    let Some(p) = n.checked_sub(1) else {
        return Some(of(&samples[n]));
    };
    let (Some(a), Some(b)) = (samples[p].revision, samples[n].revision) else {
        return Some(of(&samples[n]));
    };
    let steps = f64::from(b.saturating_sub(a).clamp(1, 8));
    let ticks = ((at_ms - samples[n].t_ms as f64) / TICK_MS).floor().max(1.);
    let f = (ticks / steps).min(1.) as f32;
    let (qa, pa) = of(&samples[p]);
    let (qb, pb) = of(&samples[n]);
    let mut dot: f32 = qa.iter().zip(&qb).map(|(x, y)| x * y).sum();
    let sign = if dot < 0. { -1. } else { 1. };
    dot = dot.abs().min(1.);
    let (wa, wb) = if dot > 0.9995 {
        (1. - f, f)
    } else {
        // Diagnostic interpolation only (REPLAY_POSE=interp): the sines below
        // still come from the platform library.
        let theta = nfs_world::crt_math::acosf(dot);
        (
            (((1. - f) * theta).sin()) / theta.sin(),
            (f * theta).sin() / theta.sin(),
        )
    };
    let mut q = [0f32; 4];
    for i in 0..4 {
        q[i] = wa * qa[i] + wb * sign * qb[i];
    }
    let norm = q.iter().map(|v| v * v).sum::<f32>().sqrt();
    let q = q.map(|v| v / norm);
    let position = [0, 1, 2].map(|i| pa[i] + (pb[i] - pa[i]) * f);
    Some((q, position))
}

/// E914 oracle (round 11). Runs only with `AFTERHOURS_GAME_DIR` (installed
/// content) and `AFTERHOURS_E914_ORACLE`: a local expectations file built by
/// the research lane from the official capture (never part of this
/// repository). It holds the arrival-timed replay spec, the host coverage
/// gaps, every included drift chain's observed host ticks with the official
/// value and the [min, max] reachable by admissible arrivals, and the
/// official category totals over included episodes.
#[cfg(test)]
mod oracle {
    use super::*;
    use serde_json::Value as Json;

    fn load() -> Option<(String, Json)> {
        let game = std::env::var("AFTERHOURS_GAME_DIR").ok()?;
        let path = std::env::var("AFTERHOURS_E914_ORACLE").ok()?;
        Some((
            game,
            serde_json::from_slice(&std::fs::read(path).ok()?).ok()?,
        ))
    }

    /// Replay the oracle's inline spec and return the output records.
    pub(super) fn run(game: &str, oracle: &Json, settings: Settings) -> Vec<Json> {
        SETTINGS.with(|s| *s.borrow_mut() = settings);
        CAPTURE.with(|c| *c.borrow_mut() = Some(Vec::new()));
        let spec: Spec = serde_json::from_value(oracle["spec"].clone()).unwrap();
        replay(game, &spec).unwrap();
        CAPTURE.with(|c| c.borrow_mut().take().unwrap())
    }

    /// The numeric value of a synchronized-change record.
    pub(super) fn number(record: &Json) -> Option<f64> {
        let value = record["value"].as_str()?;
        let inner = value.split_once('(')?.1.strip_suffix(')')?;
        inner.parse().ok()
    }

    /// Episodes of a category's presented score: (start, end, peak).
    fn episodes(points: &[(f64, f64)]) -> Vec<(f64, f64, f64)> {
        let (mut out, mut peak, mut start) = (Vec::new(), 0.0f64, None);
        for &(t, v) in points {
            if v > 0.0 && start.is_none() {
                start = Some(t);
            }
            peak = peak.max(v);
            if v == 0.0 && peak > 0.0 {
                out.push((start.unwrap_or(t), t, peak));
                peak = 0.0;
                start = None;
            }
        }
        out
    }

    /// Every check the oracle asserts; the first failure is returned.
    fn check(records: &[Json], oracle: &Json) -> Result<(), String> {
        let tick = |t_ms: f64| (t_ms / TICK_MS).round() as i64;
        let driving = records
            .iter()
            .filter(|r| r["session"] == "driving" && r.get("name").is_some());
        let mut chain: Vec<(i64, f64)> = Vec::new();
        let mut fields: BTreeMap<&str, Vec<(f64, f64)>> = BTreeMap::new();
        for r in driving {
            let (Some(name), Some(v), Some(t)) =
                (r["name"].as_str(), number(r), r["t_ms"].as_f64())
            else {
                continue;
            };
            if name == "simpledriftscoringlogic:7" && r["node"] == 50 {
                chain.push((tick(t), v));
            }
            for key in [
                "drivingstylescoringlogic:14",
                "drivingstylescoringlogic:20",
                "drivingstylescoringlogic:4",
            ] {
                if name == key {
                    fields.entry(key).or_default().push((t, v));
                }
            }
        }
        // B chains: at every observed host tick our value and the official
        // one both lie inside the admissible bounds.
        for c in oracle["chains"].as_array().ok_or("chains")? {
            for row in c["ticks"].as_array().ok_or("ticks")? {
                let h = row[0].as_i64().ok_or("tick")?;
                let [official, lo, hi] = [1, 2, 3].map(|i| row[i].as_f64().unwrap_or(f64::NAN));
                let tol = (1e-5 * official.abs()).max(1e-3);
                let ours = chain
                    .iter()
                    .rev()
                    .find(|(k, _)| *k <= h)
                    .map_or(0.0, |(_, v)| *v);
                if !(lo - tol <= official && official <= hi + tol) {
                    return Err(format!(
                        "chain {} tick {h}: official {official} outside [{lo}, {hi}]",
                        c["chain"]
                    ));
                }
                if !(lo - tol <= ours && ours <= hi + tol) {
                    return Err(format!(
                        "chain {} tick {h}: ours {ours} outside [{lo}, {hi}]",
                        c["chain"]
                    ));
                }
            }
        }
        // Totals over episodes outside the host coverage gaps.
        let gaps: Vec<(f64, f64)> = oracle["gaps"]
            .as_array()
            .ok_or("gaps")?
            .iter()
            .map(|g| (g[0].as_f64().unwrap_or(0.0), g[1].as_f64().unwrap_or(0.0)))
            .collect();
        let total = |key: &str| {
            episodes(fields.get(key).map_or(&[][..], Vec::as_slice))
                .into_iter()
                .filter(|(a, b, _)| !gaps.iter().any(|(g0, g1)| *a <= *g1 && *b >= *g0))
                .map(|(_, _, p)| p)
                .sum::<f64>()
        };
        let totals = &oracle["totals"];
        for (key, field) in [
            ("speed", "drivingstylescoringlogic:20"),
            ("outlaw", "drivingstylescoringlogic:4"),
        ] {
            let official = totals[key].as_f64().ok_or("total")?;
            let ours = total(field);
            if (ours - official).abs() > 1e-3 * official.abs().max(1.0) {
                return Err(format!("{key} total {ours} against official {official}"));
            }
        }
        let style = total("drivingstylescoringlogic:14");
        let (lo, hi) = (
            totals["style_min"].as_f64().ok_or("style_min")?,
            totals["style_max"].as_f64().ok_or("style_max")?,
        );
        if !(lo <= style && style <= hi) {
            return Err(format!("style total {style} outside [{lo}, {hi}]"));
        }
        Ok(())
    }

    #[test]
    fn e914_replays_inside_the_admissible_arrival_bounds() {
        let Some((game, oracle)) = load() else {
            return;
        };
        // Gate receipts require this line: a silent return is not a pass.
        println!("oracle executed: E914 admissible arrival bounds");
        let records = run(&game, &oracle, Settings::default());
        check(&records, &oracle).unwrap();
    }

    /// Negative control: without the keyframed body step (the report's own
    /// pose), observed chain ticks leave the admissible bounds.
    #[test]
    fn e914_oracle_rejects_the_pose_without_the_keyframe_step() {
        let Some((game, oracle)) = load() else {
            return;
        };
        println!("oracle executed: E914 negative control without the keyframe step");
        let settings = Settings {
            pose: Some("report".into()),
            ..Settings::default()
        };
        let records = run(&game, &oracle, settings);
        let error = check(&records, &oracle).expect_err("the oracle must reject it");
        assert!(error.contains("ours"), "{error}");
    }
}

/// E1285 oracle (free-roam REP with a donut, official capture E1285). Runs
/// only with `AFTERHOURS_GAME_DIR` (installed content) and
/// `AFTERHOURS_E1285_ORACLE`: a local file of format `e1285-rep-oracle-v1`
/// built by the research lane (never part of this repository). It holds the
/// arrival-timed replay spec (one admissible arrival of every report: each
/// published host row acknowledged the report it used), the measurement
/// tolerance, every drift chain's observed host ticks as
/// `[grid tick, official, lo, hi]`, and the official integers of the five REP
/// banks per category. Chain values are judged within
/// `max(abs, rel * |official|)`; bank integers, their count and order with
/// zero tolerance. The official tolerance leaves every banked chain's integer
/// unchanged; that margin check belongs to the research lane. An oracle may
/// also record, per negative control, the chains it must fail
/// (`negative_controls`) and every chain's worst `|ours - official| /
/// tolerance` under it (`negative_control_margins`): the controls then
/// require exactly that set, and every run prints its own per-chain margins
/// beside the recorded ones.
#[cfg(test)]
mod oracle_e1285 {
    use super::oracle::{number, run};
    use super::*;
    use serde_json::Value as Json;

    const FORMAT: &str = "e1285-rep-oracle-v1";
    /// The drift chain: the curve output of the drift scorer (node 50).
    const CHAIN: (&str, u64) = ("simpledriftscoringlogic:7", 50);
    /// One bank awards each of these categories once, in the oracle's names
    /// (`banks_<lower-case category>`).
    const CATEGORIES: [Category; 6] = [
        Category::Total,
        Category::Crew,
        Category::Outlaw,
        Category::Build,
        Category::Speed,
        Category::Style,
    ];

    /// One award of a bank: category name, keeper and amount.
    type BankAward = (String, u64, i64);

    /// Both variables unset: the test returns. Set but unreadable, or of
    /// another format: the test fails rather than passing silently.
    fn load() -> Option<(String, Json)> {
        let game = std::env::var("AFTERHOURS_GAME_DIR").ok()?;
        let path = std::env::var("AFTERHOURS_E1285_ORACLE").ok()?;
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("E1285 oracle {path}: {e}"));
        let oracle: Json =
            serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("E1285 oracle {path}: {e}"));
        assert_eq!(oracle["format"], FORMAT, "E1285 oracle {path}");
        Some((game, oracle))
    }

    /// The chain verdict of one run: the chains with an observed tick
    /// outside `max(abs, rel * |official|)` (sorted), the first such tick's
    /// message, and every chain's worst `|ours - official| / tolerance`.
    #[derive(Debug, Default, PartialEq)]
    struct Chains {
        failing: Vec<u64>,
        first: Option<String>,
        worst: BTreeMap<u64, f64>,
    }

    /// Judge every observed chain tick (rep-chain0 SPEC 5.2.1). An oracle row
    /// whose official value lies outside its own `[lo, hi]` is an error.
    fn chains(records: &[Json], oracle: &Json) -> Result<Chains, String> {
        let origin = oracle["spec"]["tick_origin_ms"].as_f64().unwrap_or(0.0);
        let tick = |t_ms: f64| ((t_ms - origin) / TICK_MS).round() as i64;
        let tolerance = &oracle["tolerance"];
        let abs = tolerance["abs"].as_f64().ok_or("tolerance abs")?;
        let rel = tolerance["rel"].as_f64().ok_or("tolerance rel")?;
        let chain: Vec<(i64, f64)> = records
            .iter()
            .filter(|r| r["session"] == "driving" && r["name"] == CHAIN.0 && r["node"] == CHAIN.1)
            .filter_map(|r| Some((tick(r["t_ms"].as_f64()?), number(r)?)))
            .collect();
        let mut out = Chains::default();
        for c in oracle["chains"].as_array().ok_or("chains")? {
            let id = c["chain"].as_u64().ok_or("chain id")?;
            let worst = out.worst.entry(id).or_insert(0.0);
            for row in c["ticks"].as_array().ok_or("ticks")? {
                let h = row[0].as_i64().ok_or("tick")?;
                let [official, lo, hi] = [1, 2, 3].map(|i| row[i].as_f64().unwrap_or(f64::NAN));
                let tol = (rel * official.abs()).max(abs);
                if !(lo - tol <= official && official <= hi + tol) {
                    return Err(format!(
                        "oracle chain {id} tick {h}: official {official} outside [{lo}, {hi}]"
                    ));
                }
                // Our latest value at or before the observed host tick.
                let ours = chain
                    .iter()
                    .rev()
                    .find(|(k, _)| *k <= h)
                    .map_or(0.0, |(_, v)| *v);
                *worst = worst.max((ours - official).abs() / tol);
                if (ours - official).abs() > tol {
                    out.first.get_or_insert_with(|| {
                        format!(
                            "chain {id} tick {h}: ours {ours} against official {official} \
                             (tolerance {tol})"
                        )
                    });
                    if !out.failing.contains(&id) {
                        out.failing.push(id);
                    }
                }
            }
        }
        out.failing.sort_unstable();
        Ok(out)
    }

    /// Every chain with an observed tick outside the tolerance, sorted.
    fn chain_failures(records: &[Json], oracle: &Json) -> Result<Vec<u64>, String> {
        Ok(chains(records, oracle)?.failing)
    }

    /// Every check the oracle asserts, in order: chain values, then banks.
    /// The first failure is returned, naming the chain and tick or the bank
    /// and category.
    fn check(records: &[Json], oracle: &Json) -> Result<(), String> {
        if let Some(first) = chains(records, oracle)?.first {
            return Err(first);
        }
        bank_failures(records, oracle)
    }

    /// The verdict of a negative control on its records. When the oracle
    /// records the control's failing chains (`negative_controls[key]`), ours
    /// must be exactly that set; without the field the check must fail with
    /// an error `legacy` accepts (the assertion before the oracle carried
    /// the sets).
    fn control(
        records: &[Json],
        oracle: &Json,
        key: &str,
        legacy: fn(&str) -> bool,
    ) -> Result<Vec<u64>, String> {
        let failing = chain_failures(records, oracle)?;
        if let Some(expected) = oracle.get("negative_controls").and_then(|c| c.get(key)) {
            let mut expected: Vec<u64> = expected
                .as_array()
                .ok_or_else(|| format!("oracle negative_controls {key}"))?
                .iter()
                .map(|v| {
                    v.as_u64()
                        .ok_or_else(|| format!("oracle negative_controls {key}"))
                })
                .collect::<Result<_, _>>()?;
            expected.sort_unstable();
            expected.dedup();
            return if failing == expected {
                Ok(failing)
            } else {
                Err(format!(
                    "{key}: failing chains {failing:?} against the oracle's {expected:?}"
                ))
            };
        }
        match check(records, oracle) {
            Ok(()) => Err(format!("{key}: the oracle accepted it")),
            Err(error) if legacy(&error) => Ok(failing),
            Err(error) => Err(format!("{key}: {error}")),
        }
    }

    /// Print, after an `oracle executed:` line, the run's failing chains and
    /// every chain's worst `|ours - official| / tolerance`, with the margin
    /// the oracle recorded for this run (`negative_control_margins[run]`)
    /// when it carries one, so a passing chain drifting toward 1 shows. One
    /// self-describing line each (tests run in parallel).
    fn report(records: &[Json], oracle: &Json, run: &str) -> Result<(), String> {
        let chains = chains(records, oracle)?;
        println!("oracle chains: run={run} failing={:?}", chains.failing);
        let recorded = &oracle["negative_control_margins"][run];
        for (chain, worst) in &chains.worst {
            match recorded[chain.to_string()].as_f64() {
                Some(margin) => println!(
                    "oracle chain margin: run={run} chain={chain} worst={worst:.6} \
                     recorded={margin:.6}"
                ),
                None => println!("oracle chain margin: run={run} chain={chain} worst={worst:.6}"),
            }
        }
        Ok(())
    }

    /// The bank checks, in order; the first failure is returned.
    fn bank_failures(records: &[Json], oracle: &Json) -> Result<(), String> {
        // Award groups in output order, each at one time.
        let mut banks: Vec<(f64, Vec<BankAward>)> = Vec::new();
        for r in records.iter().filter(|r| r["session"] == "driving") {
            let Some(t) = r["t_ms"].as_f64() else {
                continue;
            };
            if let Some(amount) = r["award"].as_i64() {
                let award = (
                    r["category"].as_str().unwrap_or("none").to_owned(),
                    r["keeper"].as_u64().ok_or("award keeper")?,
                    amount,
                );
                match banks.last_mut() {
                    Some((at, group)) if *at == t => group.push(award),
                    Some((at, _)) if *at > t => {
                        return Err(format!("award at {t} ms after a bank at {at} ms"));
                    }
                    _ => banks.push((t, vec![award])),
                }
            }
        }
        let mut expected = Vec::new();
        for category in CATEGORIES {
            let key = format!("banks_{}", format!("{category:?}").to_lowercase());
            let values: Vec<i64> = oracle[&key]
                .as_array()
                .ok_or_else(|| format!("oracle {key}"))?
                .iter()
                .map(|v| v.as_i64().ok_or_else(|| format!("oracle {key} value")))
                .collect::<Result<_, _>>()?;
            expected.push((format!("{category:?}"), values));
        }
        let count = expected[0].1.len();
        if expected.iter().any(|(_, values)| values.len() != count) {
            return Err("oracle bank arrays differ in length".into());
        }
        if banks.len() != count {
            return Err(format!("{} banks against official {count}", banks.len()));
        }
        for (i, (at, group)) in banks.iter().enumerate() {
            let mut keepers: Vec<u64> = group.iter().map(|(_, k, _)| *k).collect();
            keepers.sort_unstable();
            keepers.dedup();
            if keepers.len() != group.len() || group.len() != CATEGORIES.len() {
                return Err(format!(
                    "bank {i} at {at} ms: {} awards to {} keepers, not one per category",
                    group.len(),
                    keepers.len()
                ));
            }
            for (category, values) in &expected {
                let official = values[i];
                let ours: Vec<i64> = group
                    .iter()
                    .filter(|(c, _, _)| c == category)
                    .map(|(_, _, amount)| *amount)
                    .collect();
                if ours != [official] {
                    return Err(format!(
                        "bank {i} {category} at {at} ms: ours {ours:?} against official {official}"
                    ));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn e1285_replays_the_official_chains_and_banks() {
        let Some((game, oracle)) = load() else {
            return;
        };
        println!("oracle executed: E1285 chains and banks");
        let records = run(&game, &oracle, Settings::default());
        report(&records, &oracle, "default").unwrap();
        check(&records, &oracle).unwrap();
        // Negative control: one Style point more in bank 0 must be refused.
        let mut wrong = oracle.clone();
        wrong["banks_style"][0] = json!(oracle["banks_style"][0].as_i64().unwrap() + 1);
        let error = check(&records, &wrong).expect_err("the bank check must reject it");
        assert!(error.starts_with("bank 0 Style"), "{error}");
    }

    /// Negative control: without the keyframed body step (the report's own
    /// pose), observed chain ticks leave the tolerance: exactly the chains
    /// the oracle records for `REPLAY_POSE=report` (rep-chain0 oracle-r3:
    /// 2, 4, 6, 7, 8, 9), or, for an oracle without the sets, a chain error.
    #[test]
    fn e1285_oracle_rejects_the_pose_without_the_keyframe_step() {
        let Some((game, oracle)) = load() else {
            return;
        };
        println!("oracle executed: E1285 negative control without the keyframe step");
        let settings = Settings {
            pose: Some("report".into()),
            ..Settings::default()
        };
        let records = run(&game, &oracle, settings);
        report(&records, &oracle, "REPLAY_POSE=report").unwrap();
        control(&records, &oracle, "REPLAY_POSE=report", |e| {
            e.starts_with("chain ")
        })
        .unwrap();
    }

    /// Negative control: the pose of the newest report (no one-tick lag)
    /// fails exactly the chains the oracle records for
    /// `REPLAY_POSE=latest` (oracle-r3: all 11), or, for an oracle without
    /// the sets, the check fails.
    #[test]
    fn e1285_oracle_rejects_the_pose_without_the_lag() {
        let Some((game, oracle)) = load() else {
            return;
        };
        println!("oracle executed: E1285 negative control without the pose lag");
        let settings = Settings {
            pose: Some("latest".into()),
            ..Settings::default()
        };
        let records = run(&game, &oracle, settings);
        report(&records, &oracle, "REPLAY_POSE=latest").unwrap();
        control(&records, &oracle, "REPLAY_POSE=latest", |_| true).unwrap();
    }

    // Portable checks of the oracle rules on constructed records.

    /// One chain observed at host ticks 10, 12 and 15, and two banks.
    fn constructed() -> Json {
        json!({"format": FORMAT, "spec": {"tick_origin_ms": 0.0},
               "tolerance": {"abs": 1e-3, "rel": 1e-5},
               "chains": [{"chain": 0, "ticks": [[10, 0.0, 0.0, 1.0], [12, 2.5, 1.0, 4.0],
                                                 [15, 300.0, 200.0, 400.0]]}],
               "banks_total": [120, 7], "banks_crew": [0, 0], "banks_outlaw": [0, 0],
               "banks_build": [20, 0], "banks_speed": [0, 0], "banks_style": [100, 7]})
    }

    fn chain_at(tick: u64, session: &str, value: f32) -> Json {
        let node = u16::try_from(CHAIN.1).unwrap();
        synced_record(
            walk_ms(0.0, tick),
            1,
            session,
            (node, CHAIN.0),
            &Value::Float(value),
        )
    }

    /// Amounts in `CATEGORIES` order: Total, Crew, Outlaw, Build, Speed, Style.
    fn bank(t_ms: f64, amounts: [i32; 6]) -> Vec<Json> {
        (0u32..)
            .zip(CATEGORIES.into_iter().zip(amounts))
            .map(|(i, (category, amount))| {
                let award = Award {
                    keeper: 100 + i,
                    participant: 1,
                    amount,
                };
                award_record(t_ms, 1, "driving", &award, Some(category))
            })
            .collect()
    }

    fn records() -> Vec<Json> {
        let mut records = vec![
            chain_at(9, "driving", 0.0),
            chain_at(12, "driving", 2.5004),
            // Another session's node of the same name is not the chain.
            chain_at(12, "acquisition", 50.0),
            // After tick 12; superseded before tick 15.
            chain_at(13, "driving", 9.0),
            // Within the relative term only: |300.002 - 300| > 1e-3.
            chain_at(14, "driving", 300.002),
        ];
        records.extend(bank(1000.0, [120, 0, 0, 20, 0, 100]));
        records.extend(bank(2000.0, [7, 0, 0, 0, 0, 7]));
        records
    }

    #[test]
    fn e1285_check_accepts_tolerated_chain_values_and_exact_banks() {
        assert_eq!(check(&records(), &constructed()), Ok(()));
    }

    #[test]
    fn e1285_check_names_the_chain_tick_outside_the_tolerance() {
        let mut off = records();
        off[1] = chain_at(12, "driving", 2.502);
        let error = check(&off, &constructed()).unwrap_err();
        assert!(error.starts_with("chain 0 tick 12: ours"), "{error}");
        // A value after the observed tick does not count for it.
        let mut late = records();
        late.remove(1);
        let error = check(&late, &constructed()).unwrap_err();
        assert!(error.starts_with("chain 0 tick 12: ours 0 "), "{error}");
        // Without the relative term the 300 value is outside.
        let mut absolute = constructed();
        absolute["tolerance"]["rel"] = json!(0.0);
        let error = check(&records(), &absolute).unwrap_err();
        assert!(error.starts_with("chain 0 tick 15: ours"), "{error}");
        // An oracle whose official value lies outside its own bounds.
        let mut inconsistent = constructed();
        inconsistent["chains"][0]["ticks"][1][3] = json!(2.0);
        let error = check(&records(), &inconsistent).unwrap_err();
        assert!(error.starts_with("oracle chain 0 tick 12"), "{error}");
    }

    #[test]
    fn e1285_check_rejects_bank_integers_off_by_one() {
        for (key, bank, name) in [
            ("banks_style", 1, "Style"),
            ("banks_build", 0, "Build"),
            ("banks_crew", 1, "Crew"),
        ] {
            let mut oracle = constructed();
            let value = oracle[key][bank].as_i64().unwrap();
            oracle[key][bank] = json!(value + 1);
            let error = check(&records(), &oracle).unwrap_err();
            assert!(
                error.starts_with(&format!("bank {bank} {name} ")),
                "{error}"
            );
        }
    }

    #[test]
    fn e1285_check_rejects_missing_extra_incomplete_or_unordered_banks() {
        let mut missing = records();
        missing.truncate(missing.len() - 6);
        let error = check(&missing, &constructed()).unwrap_err();
        assert_eq!(error, "1 banks against official 2");
        let mut extra = records();
        extra.extend(bank(3000.0, [0; 6]));
        let error = check(&extra, &constructed()).unwrap_err();
        assert_eq!(error, "3 banks against official 2");
        // A second award to one keeper in a group.
        let mut repeated = records();
        repeated.push(repeated[repeated.len() - 1].clone());
        let error = check(&repeated, &constructed()).unwrap_err();
        assert!(error.contains("7 awards to 6 keepers"), "{error}");
        // A category missing from a group.
        let mut incomplete = records();
        incomplete.pop();
        let error = check(&incomplete, &constructed()).unwrap_err();
        assert!(error.contains("5 awards to 5 keepers"), "{error}");
        // A bank's award after a later one.
        let mut unordered = records();
        let late = unordered.remove(unordered.len() - 7);
        unordered.push(late);
        let error = check(&unordered, &constructed()).unwrap_err();
        assert!(error.starts_with("award at 1000 ms after"), "{error}");
        // Oracle arrays must describe the same banks.
        let mut short = constructed();
        short["banks_speed"] = json!([0]);
        let error = check(&records(), &short).unwrap_err();
        assert_eq!(error, "oracle bank arrays differ in length");
    }

    /// Four chains, each observed at one host tick: chain n at tick 10(n+1)
    /// with official value n + 1.
    fn four_chains() -> Json {
        let chains: Vec<Json> = (0..4u64)
            .map(|n| {
                let official = (n + 1) as f64;
                json!({"chain": n, "ticks": [[10 * (n + 1), official, official - 0.5,
                                              official + 0.5]]})
            })
            .collect();
        json!({"format": FORMAT, "spec": {"tick_origin_ms": 0.0},
               "tolerance": {"abs": 1e-3, "rel": 1e-5}, "chains": chains})
    }

    /// Our values at ticks 10, 20, 30 and 40: chains 1 and 3 off by 0.01,
    /// chain 2 off by 0.0009 (inside 1e-3).
    fn four_records() -> Vec<Json> {
        vec![
            chain_at(10, "driving", 1.0),
            chain_at(20, "driving", 2.01),
            chain_at(30, "driving", 3.0009),
            chain_at(40, "driving", 4.01),
        ]
    }

    /// rep-chain0 SPEC 6.1 C1.
    #[test]
    fn chain_failures_lists_every_failing_chain() {
        let oracle = four_chains();
        assert_eq!(chain_failures(&four_records(), &oracle), Ok(vec![1, 3]));
        let verdict = chains(&four_records(), &oracle).unwrap();
        // The check still names the first failing tick only.
        assert!(
            verdict
                .first
                .as_deref()
                .is_some_and(|e| e.starts_with("chain 1 tick 20: ours")),
            "{verdict:?}"
        );
        assert_eq!(
            check(&four_records(), &oracle),
            Err(verdict.first.clone().unwrap())
        );
        // Worst |ours - official| / tolerance per chain: about 0, 10, 0.9, 10.
        let worst: Vec<f64> = verdict.worst.values().copied().collect();
        assert_eq!(
            verdict.worst.keys().copied().collect::<Vec<_>>(),
            [0, 1, 2, 3]
        );
        assert!(
            worst[0] < 1e-3 && worst[2] > 0.8 && worst[2] < 1.0,
            "{worst:?}"
        );
        assert!(worst[1] > 9.0 && worst[3] > 9.0, "{worst:?}");
        // Repeated failing ticks of one chain list it once.
        let mut oracle_twice = oracle.clone();
        oracle_twice["chains"][1]["ticks"] = json!([[20, 2.0, 1.5, 2.5], [25, 2.0, 1.5, 2.5]]);
        assert_eq!(
            chain_failures(&four_records(), &oracle_twice),
            Ok(vec![1, 3])
        );
        // Every value within the tolerance: nothing fails.
        let mut exact = four_records();
        exact[1] = chain_at(20, "driving", 2.0);
        exact[3] = chain_at(40, "driving", 4.0);
        assert_eq!(chain_failures(&exact, &oracle), Ok(vec![]));
        // A row whose official value lies outside its own bounds.
        let mut inconsistent = oracle;
        inconsistent["chains"][2]["ticks"][0][3] = json!(2.9);
        let error = chain_failures(&four_records(), &inconsistent).unwrap_err();
        assert!(error.starts_with("oracle chain 2 tick 30"), "{error}");
    }

    /// rep-chain0 SPEC 6.1 C2: a control is judged by the oracle's failing
    /// set when it carries one, by the earlier assertion otherwise.
    #[test]
    fn controls_compare_with_the_oracle_sets() {
        let key = "REPLAY_POSE=report";
        let chain_error = |e: &str| e.starts_with("chain ");
        let mut oracle = four_chains();
        oracle["negative_controls"] =
            json!({"REPLAY_POSE=report": [3, 1], "REPLAY_POSE=latest": [0, 1, 2, 3]});
        assert_eq!(
            control(&four_records(), &oracle, key, chain_error),
            Ok(vec![1, 3])
        );
        // A missing failing chain, and an extra one.
        let mut missing = four_records();
        missing[3] = chain_at(40, "driving", 4.0);
        let error = control(&missing, &oracle, key, chain_error).unwrap_err();
        assert_eq!(
            error,
            "REPLAY_POSE=report: failing chains [1] against the oracle's [1, 3]"
        );
        let mut extra = four_records();
        extra[0] = chain_at(10, "driving", 1.5);
        let error = control(&extra, &oracle, key, chain_error).unwrap_err();
        assert!(error.contains("[0, 1, 3] against"), "{error}");
        // Each control reads its own set.
        assert!(control(&four_records(), &oracle, "REPLAY_POSE=latest", |_| true).is_err());
        // Without the sets: the check must fail, with a chain error for this
        // control; passing records are refused.
        let error = control(&records(), &constructed(), key, chain_error).unwrap_err();
        assert_eq!(error, "REPLAY_POSE=report: the oracle accepted it");
        let mut off = records();
        off[1] = chain_at(12, "driving", 2.502);
        assert_eq!(control(&off, &constructed(), key, chain_error), Ok(vec![0]));
        // A bank error is not the chain error this control expects.
        let mut bank = constructed();
        bank["banks_style"][0] = json!(101);
        let error = control(&records(), &bank, key, chain_error).unwrap_err();
        assert!(
            error.starts_with("REPLAY_POSE=report: bank 0 Style"),
            "{error}"
        );
        assert_eq!(control(&records(), &bank, key, |_| true), Ok(vec![]));
    }
}
