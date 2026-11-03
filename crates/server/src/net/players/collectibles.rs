// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Collectible spots for this connection (`crate::collectibles`). A donut
//! spot completes from the owned motion while the participant is inside its
//! volume (the crossing reports of `activities` on a published membership);
//! the completion becomes durable through the account worker
//! (`story::Action::Collect`), and only the committed table drives the
//! spot's collected notification and the family counters. Vista, donor-car
//! and urbex spots complete when the cinematic game mode their prompt
//! launches reports its result; this host does not run those game modes yet,
//! so their prompt accepts are consumed and logged, and `collect` is the
//! entry point that game mode's result will call.
use super::*;
use crate::net::items::story::{Action, Request};
use nfs_content::events::discovery::Endpoint as Site;

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct State {
    donuts: crate::collectibles::Donuts,
    /// Completions sent to the account worker and not yet committed.
    requested: BTreeSet<u32>,
    /// What this connection's client was told.
    sent: crate::collectibles::Sent,
    last_ms: Option<u64>,
}

impl State {
    pub(super) fn failed(&mut self, key: u32) {
        self.requested.remove(&key);
    }
    #[cfg(test)]
    pub(super) fn requested(&self) -> &BTreeSet<u32> {
        &self.requested
    }
}

/// The committed collected keys of the loaded account.
pub(super) fn stored(
    loaded: &crate::persistent::Loaded,
) -> Result<BTreeSet<u32>, replication::Error> {
    nfs_services::collectibles::collected(
        loaded
            .tables()
            .get(&crate::persistent::key(nfs_services::collectibles::TABLE)),
    )
    .map_err(|_| replication::Error::Shape)
}

impl PlayerListener {
    /// Queue the durable completion of one installed spot for `participant`.
    /// `Ok(false)` when there is nothing to do: unknown spot, already stored
    /// or already requested, or the worker queue is full (the caller retries
    /// on a later pass).
    pub(super) fn collect(
        &mut self,
        participant: u16,
        key: u32,
        collected: &BTreeSet<u32>,
    ) -> Result<bool, replication::Error> {
        let Some(progression) = self.progression.clone() else {
            return Ok(false);
        };
        if !progression
            .collectibles
            .as_ref()
            .is_some_and(|c| c.knows(key))
            || collected.contains(&key)
            || self.collectibles.requested.contains(&key)
            || self.story_pending.len() >= MAX_PENDING
        {
            return Ok(false);
        }
        let player_index = self
            .players
            .runtime_index(HOST_SELECTOR as u8, self.persona, participant)
            .ok_or(replication::Error::UnknownObject)?;
        self.story_pending.push_back(Request {
            participant,
            player_index: u32::from(player_index),
            progression,
            action: Action::Collect { key },
        });
        self.collectibles.requested.insert(key);
        Ok(true)
    }

    /// A client prompt accept on a vista, donor-car or urbex spot: a call on
    /// the spot's `LocalParticipantEvent` serializer. The class's wire form is
    /// the garage request's (official E1026: method 0 on `[scene,
    /// participant]`); no capture holds a spot prompt. Its server event
    /// launches the spot's cinematic game mode and sets the prompt predicate,
    /// which this host does not run, so the accept completes nothing.
    /// `Ok(false)` when the call is not a spot prompt.
    pub(super) fn collectible_prompt(
        &self,
        players: &Players,
        body: nfs_protocol::world::BitSpan<'_>,
    ) -> Result<bool, replication::Error> {
        let Some(content) = self
            .progression
            .as_ref()
            .and_then(|p| p.collectibles.clone())
        else {
            return Ok(false);
        };
        let Some((site, references, method)) = Self::client_site(players, body) else {
            return Ok(false);
        };
        let Some(spot) = content.spot_at_prompt(site) else {
            return Ok(false);
        };
        let owned = matches!(references.as_slice(), &[_, participant]
            if players.owns_participant(HOST_SELECTOR as u8, self.persona, participant));
        if method == 0 && owned {
            tracing::info!(
                spot = spot.id,
                key = spot.key,
                "collectible prompt accepted; its game mode is not launched by this host"
            );
        } else {
            // Refusing the frame would drop the client's other input.
            tracing::warn!(
                spot = spot.id,
                method,
                references = ?references,
                "unexpected collectible prompt call; dropped"
            );
        }
        Ok(true)
    }

    /// The owned motion sample of the participant's ready car, or `None`
    /// without one (no car, no physics yet, an invalid report).
    fn donut_sample(&self, participant: u16) -> Option<nfs_world::scoring::donut::Sample> {
        let (&car, _) = self
            .world_cars
            .iter()
            .find(|(_, (owner, ready))| *owner == participant && *ready)?;
        let physics = self
            .players
            .vehicle_physics(HOST_SELECTOR as u8, self.persona, car)
            .ok()?;
        let vehicle =
            nfs_world::scoring::interpreter::Vehicle::from_physics(u32::from(car), &physics)
                .ok()?;
        Some(crate::collectibles::sample(&vehicle))
    }

    pub(super) fn advance_collectibles(&mut self, world_ms: u64) -> Result<(), replication::Error> {
        let (Some(progression), Some(loaded)) = (self.progression.clone(), self.persistent.clone())
        else {
            return Ok(());
        };
        let Some(content) = progression.collectibles.clone() else {
            return Ok(());
        };
        let collected = stored(&loaded)?;
        self.collectibles
            .requested
            .retain(|key| !collected.contains(key));
        let elapsed = self
            .collectibles
            .last_ms
            .map_or(0., |last| world_ms.saturating_sub(last) as f32 / 1000.);
        self.collectibles.last_ms = Some(world_ms);
        // Donut queries run for participants inside a published membership.
        let inside: Vec<(u16, Site)> = self
            .activity_inside
            .iter()
            .filter(|&(&(participant, site), &inside)| {
                inside && self.world_volumes.member(participant, site)
            })
            .map(|(&key, _)| key)
            .collect();
        self.collectibles
            .donuts
            .retain(|participant, site| inside.contains(&(participant, site)));
        if let Some(configuration) = content.donut() {
            for (participant, site) in inside {
                let Some(spot) = content.spot_at_volume(site) else {
                    continue;
                };
                if spot.family != nfs_content::collectibles::Family::Donut
                    || collected.contains(&spot.key)
                    || self.collectibles.requested.contains(&spot.key)
                    || self.story_pending.len() >= MAX_PENDING
                {
                    continue;
                }
                let Some(sample) = self.donut_sample(participant) else {
                    continue;
                };
                match self.collectibles.donuts.step(
                    participant,
                    spot,
                    configuration,
                    sample,
                    elapsed,
                ) {
                    Ok(true) => {
                        tracing::info!(
                            participant,
                            spot = spot.id,
                            key = spot.key,
                            "donut spot completed; collecting"
                        );
                        self.collect(participant, spot.key, &collected)?;
                    }
                    Ok(false) => {}
                    Err(error) => {
                        tracing::warn!(?error, participant, spot = spot.id, "donut query dropped");
                    }
                }
            }
        }
        // The client learns the committed state once a participant entered
        // and every ordered creation went out.
        let entered = self.players.player_participants().any(|p| {
            self.players
                .owns_participant(HOST_SELECTOR as u8, self.persona, p)
                && self.entered(p)
        });
        if !entered
            || !self.pending_entries.is_empty()
            || !self.pending.is_empty()
            || self.session_backlog >= MAX_PENDING
        {
            return Ok(());
        }
        let mut sent = self.collectibles.sent.clone();
        let calls = content.update(self.players.objects(), &collected, &mut sent)?;
        if calls.len() > nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.pending_rpcs.len()) {
            return Ok(());
        }
        for call in &calls {
            call.encode()?;
        }
        self.pending_rpcs.extend(calls);
        self.collectibles.sent = sent;
        Ok(())
    }
}

impl PlayerListener {
    /// The account after a committed parts-inbox claim: the claimed records
    /// (state 8) are owned now; nothing else may differ.
    pub(in crate::net) fn claimed_inventory(
        &mut self,
        garage: [Option<u64>; 5],
        persistent: Option<std::sync::Arc<crate::persistent::Loaded>>,
        items: std::sync::Arc<nfs_world::items::Collection>,
    ) -> Result<(), replication::Error> {
        use nfs_world::items::{CLAIMABLE, OWNED};
        let old = self.inventory.as_ref().ok_or(replication::Error::Shape)?;
        let before = self.persistent.as_ref().ok_or(replication::Error::Shape)?;
        let after = persistent.as_ref().ok_or(replication::Error::Shape)?;
        let slots = nfs_world::garage::Slots::new(garage)?;
        let claimed_only = old.items.items.len() == items.items.len()
            && items
                .items
                .iter()
                .all(|(id, item)| match old.items.items.get(id) {
                    Some(previous) if previous == item => true,
                    Some(previous) => previous.state == CLAIMABLE && item.state == OWNED,
                    None => false,
                });
        if slots != old.slots
            || after.garage() != garage
            || after.generation() < before.generation()
            || after.tables() != before.tables()
            || after.stores() != before.stores()
            || !claimed_only
        {
            return Err(replication::Error::Shape);
        }
        let inventory = Inventory { slots, items };
        if let Some(population) = &mut self.population {
            population.refresh_inventory(
                &self.players,
                HOST_SELECTOR as u8,
                self.persona,
                old,
                &inventory,
            )?;
        }
        self.inventory = Some(inventory);
        self.persistent = persistent;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
