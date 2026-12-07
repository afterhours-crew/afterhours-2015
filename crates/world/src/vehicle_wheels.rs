// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Wheel-only driving callbacks. The listener also handles police searchlights
//! through the shared vehicle component receiver.
use crate::replication::{Error, Record, players::Players};
use nfs_protocol::world::BitSpan;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub vehicle: u16,
    pub component: usize,
    pub burst: bool,
    pub record: Option<Record>,
}

pub fn receive(
    players: &mut Players,
    connection: u8,
    persona: u64,
    body: BitSpan<'_>,
    ready: impl Fn(u16) -> bool,
    delegated: &BTreeMap<u16, u64>,
) -> Result<Option<Report>, Error> {
    Ok(crate::vehicle_switches::receive_selected(
        players, connection, persona, body, ready, delegated, false,
    )?
    .map(|report| Report {
        vehicle: report.vehicle,
        component: report.component,
        burst: report.enabled,
        record: report.record,
    }))
}
