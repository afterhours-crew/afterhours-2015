// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Offline replay of vehicle samples through an installed event participant
//! logic (for example a drift score logic): the program is compiled from the
//! installation, and each sample advances the session in the server's own
//! cadence (1/30 s substeps over the time since the previous sample, capped
//! at 0.5 s). Prints every synchronized change. The sample file is a local
//! input supplied by the caller; this tool holds no captured data.
//!
//! usage: drift_score_replay <game-directory> <game-mode-id> <logic-blueprint>
//!        <samples.json> [participant]
//! samples.json: [{"t_ms", "position", "quaternion", "velocity",
//!                 "angular_velocity", "airborne", "crashed"}]
use nfs_content::{Options, assets::AssetIndex};
use nfs_world::{
    replication::vehicle::chassis::Motion,
    scoring::interpreter::{Inputs, Session, Vehicle},
};
use serde_json::json;
use std::{path::PathBuf, sync::Arc};

#[derive(serde::Deserialize)]
struct Sample {
    t_ms: u64,
    position: [f32; 3],
    quaternion: [f32; 4],
    velocity: [f32; 3],
    angular_velocity: [f32; 3],
    airborne: bool,
    crashed: bool,
}

const TICK_SECONDS: f32 = 1.0 / 30.0;
const MAX_TICK_SECONDS: f32 = 0.5;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !(4..=5).contains(&args.len()) {
        return Err("usage: drift_score_replay <game-dir> <game-mode-id> <logic> <samples.json> [participant]".into());
    }
    let participant: u64 = args.get(4).map_or(Ok(1), |p| p.parse())?;
    // REPLAY_TIME_SCALE overrides the engine context time scale (default 1).
    let time_scale: f32 = std::env::var("REPLAY_TIME_SCALE")
        .ok()
        .map_or(Ok(1.0), |v| v.parse())?;
    let mut index = AssetIndex::open(&PathBuf::from(&args[0]), &Options::default())?;
    let entry = index
        .event_availability()?
        .entries
        .into_iter()
        .find(|e| e.id == args[1])
        .ok_or("unknown event")?;
    let mut context = nfs_server::event_logic::request::sprint_race_007();
    context.scene.clone_from(&entry.scene);
    context.game_mode_id.clone_from(&entry.id);
    context.game_mode.clone_from(&entry.game_mode);
    context.scene_notifications.clear();
    let resolved = index.event_request(&context)?;
    let event = index.event(&resolved)?;
    let layout = event
        .game_mode_logics
        .iter()
        .find(|l| l.blueprint == args[2])
        .ok_or("logic not in the event")?;
    let compiled = index.event_participant(layout)?;
    let program = compiled.program.clone();
    let names: Vec<String> = program
        .nodes
        .iter()
        .map(|n| {
            format!(
                "{}:{}",
                n.identity.asset.rsplit('/').next().unwrap_or(""),
                n.identity.index
            )
        })
        .collect();
    let samples: Vec<Sample> = serde_json::from_slice(&std::fs::read(&args[3])?)?;
    let first = samples.first().ok_or("no samples")?;
    let mut session = Session::new(Arc::clone(&program))?;
    let vehicle = |s: &Sample| -> Result<Vehicle, Box<dyn std::error::Error>> {
        let mut v = Vehicle::from_motion(
            1,
            &Motion {
                identity: 0,
                revision: 0,
                position: s.position,
                quaternion: s.quaternion,
                velocity: s.velocity,
                angular_velocity: s.angular_velocity,
            },
        )?;
        v.airborne = Some(s.airborne);
        v.state_3c230e35 = Some(s.crashed);
        Ok(v)
    };
    let inputs = |s: &Sample, now: f64| -> Result<Inputs, Box<dyn std::error::Error>> {
        Ok(Inputs {
            participant,
            vehicle: Some(vehicle(s)?),
            others: vec![],
            participants: vec![],
            road: None,
            stats: None,
            now,
            time_scale,
        })
    };
    // REPLAY_WATCH=asset:index,... prints those nodes' cells after every tick.
    let watch: Vec<usize> = std::env::var("REPLAY_WATCH")
        .ok()
        .map(|w| {
            w.split(',')
                .filter_map(|n| names.iter().position(|x| x == n))
                .collect()
        })
        .unwrap_or_default();
    let watched = |session: &Session, t_ms: u64| {
        for &node in &watch {
            let mut values = Vec::new();
            for cell in &program.cells {
                for port in cell.ports.iter().filter(|p| usize::from(p.node) == node) {
                    if let Ok(Some(v)) = session.read(*port) {
                        values.push(format!("{}={v:?}", port.field));
                    }
                }
            }
            println!(
                "{}",
                json!({"t_ms": t_ms, "watch": names[node], "cells": values})
            );
        }
    };
    let print = |t_ms: u64, out: &nfs_world::scoring::interpreter::Output| {
        for (node, value) in &out.synced {
            println!(
                "{}",
                json!({"t_ms": t_ms, "node": node, "name": names[usize::from(*node)], "value": format!("{value:?}")})
            );
        }
        for write in &out.participant_properties {
            println!(
                "{}",
                json!({"t_ms": t_ms, "property_write": format!("{write:?}")})
            );
        }
    };
    let start = session.start(&inputs(first, first.t_ms as f64 / 1000.)?)?;
    print(first.t_ms, &start);
    // REPLAY_GRID=1 advances on a fixed 1/30 s frame grid (whole frames
    // only, the remainder carried); otherwise variable steps per sample as
    // the server's scoring loop does.
    let grid = std::env::var_os("REPLAY_GRID").is_some();
    let mut carried = 0f64;
    let mut last = first.t_ms;
    for sample in &samples[1..] {
        if sample.t_ms <= last {
            continue;
        }
        let covered = ((sample.t_ms - last) as f32 / 1000.).min(MAX_TICK_SECONDS);
        let mut tick = inputs(sample, sample.t_ms as f64 / 1000. - f64::from(covered))?;
        let begin = tick.now;
        if grid {
            carried += f64::from(covered);
            let mut elapsed = 0f64;
            while carried >= f64::from(TICK_SECONDS) {
                carried -= f64::from(TICK_SECONDS);
                elapsed += f64::from(TICK_SECONDS);
                tick.now = begin + elapsed;
                let out = session.tick(TICK_SECONDS, &tick)?;
                print(sample.t_ms, &out);
                watched(&session, sample.t_ms);
            }
        } else {
            let mut remaining = covered;
            while remaining > 0. {
                let step = remaining.min(TICK_SECONDS);
                remaining -= step;
                tick.now = begin + f64::from(covered - remaining);
                let out = session.tick(step, &tick)?;
                print(sample.t_ms, &out);
                watched(&session, sample.t_ms);
            }
        }
        last = sample.t_ms;
    }
    Ok(())
}
