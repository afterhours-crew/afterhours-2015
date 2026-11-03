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
        interpreter::{Category, Inputs, Output, Session, Vehicle, walk_delays},
        participant_sets::Change,
        program::Program,
        road_network::Network,
        value::Value,
    },
};
use serde_json::json;
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

#[derive(serde::Deserialize)]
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
}

struct Rider {
    id: u64,
    samples: Vec<Sample>,
    next: usize,
    last_ms: Option<u64>,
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

fn print(t_ms: f64, run: &Running, out: &Output) {
    for (node, value) in &out.synced {
        println!(
            "{}",
            json!({"t_ms": t_ms, "participant": run.participant, "session": run.name,
                   "node": node, "name": run.names[usize::from(*node)], "value": format!("{value:?}")})
        );
    }
    for write in &out.participant_properties {
        println!(
            "{}",
            json!({"t_ms": t_ms, "participant": run.participant, "session": run.name,
                   "property_write": format!("{write:?}")})
        );
    }
    for award in &out.awards {
        println!(
            "{}",
            json!({"t_ms": t_ms, "participant": run.participant, "session": run.name,
                   "award": award.amount, "keeper": award.keeper,
                   "category": run.categories.get(&award.keeper).map(|c| format!("{c:?}"))})
        );
    }
}

fn inputs(
    participant: u64,
    sample: &Sample,
    pose: Option<Pose>,
    road: &Network,
    now: f64,
) -> Result<Inputs, Failure> {
    let mut vehicle = Vehicle::from_motion(
        1,
        &Motion {
            identity: 0,
            revision: 0,
            position: sample.position,
            quaternion: sample.quaternion,
            velocity: sample.velocity,
            angular_velocity: sample.angular_velocity,
        },
    )?;
    vehicle.airborne = Some(sample.airborne);
    vehicle.state_3c230e35 = Some(sample.crashed);
    if let Some(raw) = sample.controls {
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

fn main() -> Result<(), Failure> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("usage: drift_score_replay <game-dir> <spec.json>".into());
    }
    let shared = std::env::var("REPLAY_DELAYS").map_or(true, |v| v != "session");
    let stale_stop = std::env::var("REPLAY_STALE").is_ok_and(|v| v == "stop");
    let lag_ms: f64 = std::env::var("REPLAY_LAG_MS")
        .ok()
        .map_or(Ok(0.), |v| v.parse())?;
    let tick50 = std::env::var("REPLAY_SAMPLE").is_ok_and(|v| v == "tick50");
    let spec: Spec = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    let mut index = AssetIndex::open(&PathBuf::from(&args[0]), &Options::default())?;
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
    let sequence = Sequence::new();
    let mut running: Vec<Running> = Vec::new();
    let mut riders: Vec<Rider> = Vec::new();
    for p in &spec.participants {
        let samples: Vec<Sample> = serde_json::from_slice(&std::fs::read(&p.samples)?)?;
        if samples.is_empty() {
            return Err("no samples".into());
        }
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
            let first = inputs(
                p.id,
                &samples[0],
                None,
                &road,
                samples[0].t_ms as f64 / 1000.,
            )?;
            let start = session.start(&first)?;
            let mut run = Running {
                participant: p.id,
                name: kind.clone(),
                session,
                names: names(&program),
                categories,
                timed,
                selectors: selectors(&fields),
            };
            print(samples[0].t_ms as f64, &run, &start);
            if let (Some(links), true) = (bind, p.human) {
                let changes: Vec<Change> = links
                    .player_sets
                    .iter()
                    .map(|set| Change {
                        set: set.clone(),
                        participant: p.id,
                        member: true,
                    })
                    .collect();
                if !changes.is_empty() {
                    let out = run.session.import_participant_sets(&changes, &first)?;
                    print(samples[0].t_ms as f64, &run, &out);
                }
            }
            running.push(run);
        }
        riders.push(Rider {
            id: p.id,
            samples,
            next: 0,
            last_ms: None,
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
    if shared {
        let mut reports: Vec<&ReportSpec> = spec.reports.iter().collect();
        reports.sort_by_key(|r| r.t_ms);
        let mut next_report = 0;
        // Walk k at k/30 s on the absolute world grid.
        let mut tick = begin * 30 / 1000;
        loop {
            tick += 1;
            let now_ms = tick as f64 * TICK_MS;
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
            let mut current: BTreeMap<u64, Inputs> = BTreeMap::new();
            for rider in &mut riders {
                while rider.next < rider.samples.len()
                    && rider.samples[rider.next].t_ms as f64 <= sample_ms
                {
                    rider.last_ms = Some(rider.samples[rider.next].t_ms);
                    rider.next += 1;
                }
                if let Some(index) = rider.next.checked_sub(1) {
                    current.insert(
                        rider.id,
                        inputs(
                            rider.id,
                            &rider.samples[index],
                            pose(&rider.samples, index, sample_ms),
                            &road,
                            now_ms / 1000.,
                        )?,
                    );
                }
            }
            // Recorded client reports up to the sample time, before pass 0.
            while next_report < reports.len() && reports[next_report].t_ms as f64 <= sample_ms {
                let report = reports[next_report];
                next_report += 1;
                let Some(inputs) = current.get(&report.participant) else {
                    continue;
                };
                for run in running
                    .iter_mut()
                    .filter(|r| r.participant == report.participant && r.name == report.session)
                {
                    let out = deliver(run, report, inputs)?;
                    print(now_ms, run, &out);
                }
            }
            for run in &mut running {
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
                    print(now_ms, run, &out);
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
                    print(now_ms, run, &out);
                } else if stale_stop {
                    // REPLAY_STALE=stop: a car without a recent sample is held
                    // at rest, so its queries see no drift during the gap.
                    let mut held = inputs.clone();
                    if let Some(vehicle) = held.vehicle.as_mut() {
                        vehicle.velocity = [0.; 3];
                        vehicle.angular_velocity = [0.; 3];
                    }
                    let out = run.session.tick_queries(TICK_SECONDS, &held)?;
                    print(now_ms, run, &out);
                }
            }
            let outputs = {
                let mut sessions: Vec<(&mut Session, &Inputs)> = Vec::new();
                let mut owners = Vec::new();
                for (i, run) in running.iter_mut().enumerate() {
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
                print(now_ms, &running[i], &out);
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
    let mode = std::env::var("REPLAY_POSE").ok();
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
        let theta = dot.acos();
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
