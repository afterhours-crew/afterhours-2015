// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Owned world sessions, typed replication and player/garage state.
//!
//! [`session::Host`] is sans-IO: callers supply datagrams, time, randomness and
//! explicit content schemas. Socket ownership belongs to the server edge.
//! Scene roles are deployment inputs; this crate contains no asset catalogs.

#[cfg(test)]
#[path = "../../../tools/specs/steps.rs"]
mod feature_steps;

pub mod actors;
pub mod arrival;
pub mod bank;
pub mod cow_map;
pub mod crash;
pub mod crt_math;
pub mod driving_distance;
pub mod fmv;
pub mod frame;
pub mod game_mode;
pub mod garage;
pub mod launchers;
pub mod level_poll;
pub mod logic;
pub mod map_points;
pub mod messages;
pub mod nitrous_fuel;
pub mod participant_states;
pub mod participants;
pub mod race_pacing;
pub mod race_progress;
pub mod replication;
pub mod road_distance;
pub mod road_graph;
pub mod road_wander;
pub mod scoring;
pub mod sequences;
pub mod session;
pub mod spawn_points;
pub mod speedwall;
pub mod teleport;

pub use nfs_world_core::{
    application, bits, content, crypto, files, handshake, items, link, rpc, transport,
};

#[cfg(test)]
mod test_data {
    pub const GAMEPLAY_KEY: u32 = 101;
    pub const TRAFFIC_KEYS: [u32; 10] = [11, 12, 13, 14, 15, 16, 17, 18, 19, 20];
}

pub mod trigger_volumes;
pub mod vehicle_chassis;
pub mod vehicle_nitrous;
pub mod vehicle_reports;
pub mod vehicle_switches;
pub mod vehicle_wheels;
pub mod volume_filter;
pub mod world_activation;
