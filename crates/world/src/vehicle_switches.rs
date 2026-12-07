// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The controlling client switches one equipped component on its car. Wheel
//! and searchlight selectors are assigned by each vehicle's creation.
use crate::replication::{Error, Initial, Record, players::Players, vehicle};
use nfs_protocol::world::{
    BitSpan,
    rpc::{Envelope, Limits, RouteProfile},
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub vehicle: u16,
    pub component: usize,
    pub enabled: bool,
    pub record: Option<Record>,
}

/// Exact current delegation is separate from owned inventory. The caller commits
/// candidate world state only after all frame processing and queue checks pass.
pub fn receive(
    players: &mut Players,
    connection: u8,
    persona: u64,
    body: BitSpan<'_>,
    ready: impl Fn(u16) -> bool,
    delegated: &BTreeMap<u16, u64>,
) -> Result<Option<Report>, Error> {
    receive_selected(players, connection, persona, body, ready, delegated, true)
}

pub(crate) fn receive_selected(
    players: &mut Players,
    connection: u8,
    persona: u64,
    body: BitSpan<'_>,
    ready: impl Fn(u16) -> bool,
    delegated: &BTreeMap<u16, u64>,
    include_searchlights: bool,
) -> Result<Option<Report>, Error> {
    let envelope = Envelope::decode(
        body,
        Limits {
            max_input_bits: 4096,
            max_references: 32,
            max_payload_bytes: 256,
        },
    )
    .map_err(|_| Error::Shape)?;
    let route = envelope
        .route(RouteProfile::ClientSend)
        .map_err(|_| Error::Shape)?;
    let Some(&id) = envelope.references().first() else {
        return Ok(None);
    };
    let Some(Initial::Vehicle { creation, .. }) = players.objects().get(id).map(|o| &o.initial)
    else {
        return Ok(None);
    };
    let enabled = match route.method_index() {
        0 => true,
        1 => false,
        _ => return Ok(None),
    };
    let Some((component, update)) = creation.fields.iter().enumerate().find_map(|(i, field)| {
        let selector = route.selector();
        match field {
            vehicle::Initial::Wheel { rpc, .. } if rpc.selector == selector => {
                Some((i, vehicle::Update::Wheel(Some(enabled))))
            }
            vehicle::Initial::SearchLight { rpc, .. }
                if include_searchlights && rpc.selector == selector =>
            {
                Some((i, vehicle::Update::SearchLight(Some(enabled))))
            }
            _ => None,
        }
    }) else {
        return Ok(None);
    };
    // These methods have no arguments; seven bits align the RPC payload.
    if envelope.references() != [id]
        || envelope.words() != [0, 0]
        || !envelope.remaining().is_empty()
        || route.arguments().len() != 7
    {
        return Err(Error::Shape);
    }
    if let Some(&key) = delegated.get(&id) {
        if players
            .ai_ids(connection, persona, key)
            .map(|ids| ids.vehicle)
            != Some(id)
        {
            return Err(Error::UnknownObject);
        }
    } else if !ready(id) || !players.owned_vehicles(connection, persona).contains(&id) {
        return Err(Error::UnknownObject);
    }
    let record = players.change_vehicle_switch(id, component, update)?;
    Ok(Some(Report {
        vehicle: id,
        component,
        enabled,
        record,
    }))
}
