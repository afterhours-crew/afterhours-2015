// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Collectible spots for this connection (`crate::collectibles`). A donut
//! spot completes from the owned motion while the participant is inside its
//! volume (the crossing reports of `activities` on a published membership);
//! the completion becomes durable through the account worker
//! (`story::Action::Collect`), and only the committed table drives the
//! spot's collected notification and the family counters.
//!
//! Vista, donor-car and urbex spots (official E1285): the host offers the
//! prompt (the prefab's `SetClientNotification`, `m0`) while a participant
//! inside the spot volume is slower than the authored speed check, and
//! withdraws it (`m1`) when it speeds up, leaves, starts the cinematic or,
//! for a donor car, has collected the spot. The client's accept (method 0 on
//! the prompt's `LocalParticipantEvent`, `[scene, participant]`) launches the
//! spot's game mode: a donor car completes at once (E1285: collected 0.3-0.5 s
//! after the accept, its game mode lives 0.2 s), a vista or urbex spot when
//! the cinematic's `vistaparticipantlogic` delay has run (2 s; E1285:
//! 2.1-2.4 s). Every family's game mode is replicated (`modes`). Cinematics
//! own their sequence handshake, Actor controls and in-mode/cooldown/sound
//! presentation. Their membership and gates follow the shared authored
//! mode-category projection (`presentation`).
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
    /// Prompt offers this connection's client holds: (participant, spot key).
    offered: BTreeSet<(u16, u32)>,
    /// Accepted prompts, applied at the next advance.
    accepts: VecDeque<(u16, u32)>,
    /// Cinematic results due at a world time (ms); the participant's offers
    /// are withdrawn until then.
    cinematics: BTreeMap<(u16, u32), u64>,
    /// Live spot logics: (participant, spot key, logic) -> ghost.
    logics: BTreeMap<(u16, u32, crate::collectibles::Logic), u16>,
    /// Message logics' deletion times (world ms), by ghost.
    message_until: BTreeMap<u16, u64>,
    /// Replicated spot game modes: (participant, spot key) -> run.
    runs: BTreeMap<(u16, u32), modes::Run>,
    /// Who the last offer pass speed-checked: (participant, spot key).
    checked: BTreeSet<(u16, u32)>,
    /// The scene-owned donut result sound of each free-roam participant.
    sounds: BTreeMap<u16, u16>,
    /// Cinematic departures' cooldown logic and its expiry.
    cooldowns: BTreeMap<u16, (u16, u64)>,
    /// Scene mode gates published by the cinematic owner.
    mode_notified: BTreeMap<(u16, usize), bool>,
    /// A barrier after the lane's own last output: the committed collected
    /// notifications and counters wait for it, never for unrelated output.
    output: Option<super::outbound::Stamp>,
    /// Spot modes that ended through an acknowledgement fallback.
    fallbacks: u64,
    /// Donor car HUD values that found the section queue full, sent on a
    /// later pass: (participant, spot key) -> accepted (collected, count
    /// with the spot) or the committed values (a failed commit's revert).
    huds: BTreeMap<(u16, u32), bool>,
    /// Test velocities by participant, in place of an owned car.
    #[cfg(test)]
    pub(super) velocities: BTreeMap<u16, [f32; 3]>,
}

impl State {
    /// Active spot modes contribute their authored categories to shared
    /// mode predicates until release, independently of acknowledgement.
    pub(super) fn held_categories<'a>(
        &self,
        content: &'a crate::collectibles::Content,
        participant: u16,
    ) -> Result<Vec<&'a BTreeSet<u32>>, replication::Error> {
        self.runs
            .iter()
            .filter(|&(&(owner, _), run)| owner == participant && run.phase != modes::Phase::Ended)
            .map(|(&(_, key), _)| {
                content
                    .modes()
                    .mode(key)
                    .and_then(|mode| mode.categories.as_ref())
                    .ok_or(replication::Error::Unsupported)
            })
            .collect()
    }
    pub(super) fn failed(&mut self, key: u32) {
        self.requested.remove(&key);
    }
    /// Spot modes (and cinematic ends) that went through an
    /// acknowledgement fallback.
    #[cfg(test)]
    pub(super) fn fallbacks(&self) -> u64 {
        self.fallbacks
    }
    #[cfg(test)]
    pub(super) fn requested(&self) -> &BTreeSet<u32> {
        &self.requested
    }
    /// A held prompt offer, as an offer pass leaves it.
    #[cfg(test)]
    pub(super) fn offer_for_test(&mut self, participant: u16, key: u32) {
        self.offered.insert((participant, key));
    }
    /// Queue an accepted prompt; a full queue drops it (the client can
    /// accept again while offered).
    pub(super) fn accept(&mut self, participant: u16, key: u32) {
        if self.accepts.len() >= crate::collectibles::MAX_TRACKED {
            tracing::warn!(
                participant,
                key,
                "collectible accept queue full; accept dropped"
            );
            return;
        }
        self.accepts.push_back((participant, key));
    }
}

/// Offers held by this connection: (participant, spot key).
type Offers = BTreeSet<(u16, u32)>;
/// An offer pass: its calls, the offers they leave and who the spot logics
/// are wanted for.
pub(super) struct OfferPass {
    pub calls: Vec<nfs_world::participants::HostRpc>,
    pub offered: Offers,
    /// Inside a prompt spot and not in a cinematic: the speed-check logic.
    pub checking: Offers,
    /// Of those, slower than the speed check (the checked set): the HUD logic.
    pub slow: Offers,
}
/// A committed completion: its calls, the sent state and offers they leave.
type CommittedSpots = (
    Vec<nfs_world::participants::HostRpc>,
    crate::collectibles::Sent,
    Offers,
);

/// What a call on a spot's prompt event is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Prompt {
    /// Not a spot prompt call.
    Other,
    /// A spot prompt call that accepts nothing (logged).
    Consumed,
    /// The owner accepted the offered prompt of (participant, spot key).
    Accepted(u16, u32),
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
    /// Free-roam result feedback leaves with the participant's event
    /// presentation and returns on departure (official E1285 and E994).
    fn advance_collectible_sounds(
        &mut self,
        content: &crate::collectibles::Content,
    ) -> Result<(), replication::Error> {
        let wanted = self
            .participants
            .in_free_roam()
            .into_iter()
            .filter(|participant| {
                self.free_roam_presented.contains(participant)
                    && !self.event_suspended.contains(participant)
                    && !self.collectibles.runs.iter().any(|(&(owner, key), run)| {
                        owner == *participant
                            && run.phase == modes::Phase::Running
                            && content.spot(key).is_some_and(|s| {
                                matches!(
                                    s.family,
                                    nfs_content::collectibles::Family::Vista
                                        | nfs_content::collectibles::Family::Urbex
                                )
                            })
                    })
            })
            .collect();
        self.reconcile_collectible_sounds(content, &wanted)
    }

    /// An event start retires the free-roam donut sound of each `started`
    /// participant in the game mode's own frame, not one tick later through
    /// the sound pass, which runs before the event step and so sees the
    /// start only in the next tick and then takes a frame of its own
    /// (observed, official: `donutsoundlogic` is deleted in the frame that
    /// deletes the start-area logics in 38 of 38 event starts of the E1026,
    /// E994 run 02, MRO, E1285, manu and spike-circuit decodes, race, drift,
    /// time trial, touge and circuit; that frame creates the game mode in 29,
    /// E1026 at 99,996, 396,304, 663,296, 918,094, 1,098,694 and 1,528,303 ms
    /// and E994 run 02 at 95,893 and 275,790 ms, and is the frame before the
    /// mode's in 9, E1026 at 1,734,806 ms and E994 run 02 at 153,495 ms.
    /// Our step deletes the start-area logics in the mode's frame; ours
    /// deleted the sound two frames after it, which put the event's starting
    /// logics three frames behind the mode).
    ///
    /// The staged sounds are removed from `players`, the step's candidate
    /// world; the caller deletes them with the step's deletions and calls
    /// [`Self::commit_event_start_sounds`] when the step commits. A sound
    /// that a waiting call names, or whose creation still waits in an entry,
    /// stays with the sound pass: the step's section sorts ahead of both.
    pub(super) fn stage_event_start_sounds(
        &self,
        players: &mut Players,
        started: &BTreeSet<u16>,
    ) -> Result<Vec<(u16, u16)>, replication::Error> {
        if started.is_empty() || self.collectibles.sounds.is_empty() {
            return Ok(Vec::new());
        }
        let waiting: BTreeSet<u16> = self
            .outbound
            .rpcs
            .iter()
            .flat_map(|rpc| rpc.objects())
            .chain(self.outbound.entries.iter().flat_map(|(section, calls)| {
                section
                    .records
                    .iter()
                    .map(|record| record.id)
                    .chain(calls.iter().flat_map(|rpc| rpc.objects()))
            }))
            .collect();
        let staged: Vec<(u16, u16)> = started
            .iter()
            .filter_map(|participant| {
                let ghost = *self.collectibles.sounds.get(participant)?;
                (players.objects().get(ghost).is_some() && !waiting.contains(&ghost))
                    .then_some((*participant, ghost))
            })
            .collect();
        let ghosts: Vec<u16> = staged.iter().map(|(_, ghost)| *ghost).collect();
        players.remove_entities(&ghosts)?;
        Ok(staged)
    }

    /// The step that staged these sounds committed its world.
    pub(super) fn commit_event_start_sounds(&mut self, staged: &[(u16, u16)]) {
        for (participant, ghost) in staged {
            if self.collectibles.sounds.get(participant) == Some(ghost) {
                self.collectibles.sounds.remove(participant);
            }
        }
    }

    /// The participant's free-roam donut sound, and a setter for tests of
    /// other lanes that need one without the collectible content.
    #[cfg(test)]
    pub(super) fn collectible_sound(&self, participant: u16) -> Option<u16> {
        self.collectibles.sounds.get(&participant).copied()
    }
    #[cfg(test)]
    pub(super) fn set_collectible_sound(&mut self, participant: u16, ghost: u16) {
        self.collectibles.sounds.insert(participant, ghost);
    }

    fn reconcile_collectible_sounds(
        &mut self,
        content: &crate::collectibles::Content,
        wanted: &BTreeSet<u16>,
    ) -> Result<(), replication::Error> {
        let mut players = self.players.clone();
        let mut sounds = self.collectibles.sounds.clone();
        let mut entries = vec![];
        sounds.retain(|participant, ghost| {
            if wanted.contains(participant) && players.objects().get(*ghost).is_some() {
                true
            } else {
                if players.objects().get(*ghost).is_some() {
                    entries.push((modes::section_of(vec![], vec![*ghost]), vec![]));
                }
                false
            }
        });
        let deleted: Vec<_> = entries
            .iter()
            .flat_map(|(section, _)| section.deleted.iter().copied())
            .collect();
        players.remove_entities(&deleted)?;
        for &participant in wanted {
            if sounds.contains_key(&participant) || players.objects().get(participant).is_none() {
                continue;
            }
            if sounds.len() >= crate::collectibles::MAX_TRACKED {
                break;
            }
            if let Some(record) = content.spawn_sound(&mut players, participant)? {
                sounds.insert(participant, record.id);
                entries.push((modes::section_of(vec![record], vec![]), vec![]));
            }
        }
        if entries.len() > MAX_PENDING.saturating_sub(self.outbound.entries.len()) {
            return Ok(());
        }
        self.players = players;
        self.collectibles.sounds = sounds;
        self.queue_entries(entries);
        Ok(())
    }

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

    /// A client prompt accept on a vista, donor-car or urbex spot: method 0
    /// with 7 zero bits on the spot's `LocalParticipantEvent` serializer,
    /// `[scene, participant]` (official E1285, all 24 accepts; the garage
    /// request's form, E1026). Only an offered prompt can be accepted: the
    /// client shows it from the offer notification. Other calls on the
    /// serializer are logged and consumed without refusing the frame.
    pub(super) fn collectible_prompt(
        &self,
        players: &Players,
        body: nfs_protocol::world::BitSpan<'_>,
    ) -> Result<Prompt, replication::Error> {
        let Some(content) = self
            .progression
            .as_ref()
            .and_then(|p| p.collectibles.clone())
        else {
            return Ok(Prompt::Other);
        };
        let Some((site, references, method)) = Self::client_site(players, body) else {
            return Ok(Prompt::Other);
        };
        let Some(spot) = content.spot_at_prompt(site) else {
            return Ok(Prompt::Other);
        };
        let owner = match references.as_slice() {
            &[_, participant]
                if players.owns_participant(HOST_SELECTOR as u8, self.persona, participant) =>
            {
                Some(participant)
            }
            _ => None,
        };
        match owner {
            Some(participant)
                if method == 0
                    && !self.pursuit.holds_racer(participant)
                    && self.collectibles.offered.contains(&(participant, spot.key)) =>
            {
                tracing::info!(
                    participant,
                    spot = spot.id,
                    key = spot.key,
                    "collectible prompt accepted"
                );
                Ok(Prompt::Accepted(participant, spot.key))
            }
            _ => {
                // Refusing the frame would drop the client's other input.
                tracing::warn!(
                    spot = spot.id,
                    method,
                    references = ?references,
                    "collectible prompt call without an offer; dropped"
                );
                Ok(Prompt::Consumed)
            }
        }
    }

    /// The owned velocity of the participant's ready car, or `None` without
    /// one.
    fn owned_velocity(&self, participant: u16) -> Option<[f32; 3]> {
        #[cfg(test)]
        if let Some(velocity) = self.collectibles.velocities.get(&participant) {
            return Some(*velocity);
        }
        let (&car, _) = self
            .world_cars
            .iter()
            .find(|(_, (owner, ready))| *owner == participant && *ready)?;
        let physics = self
            .players
            .vehicle_physics(HOST_SELECTOR as u8, self.persona, car)
            .ok()?;
        nfs_world::scoring::interpreter::Vehicle::from_physics(u32::from(car), &physics)
            .ok()
            .map(|v| v.velocity)
    }

    /// Apply accepted prompts and due cinematic results. A donor car
    /// completes at its accept; a vista or urbex spot after the cinematic's
    /// result time.
    pub(super) fn advance_cinematics(
        &mut self,
        content: &crate::collectibles::Content,
        collected: &BTreeSet<u32>,
        world_ms: u64,
    ) -> Result<(), replication::Error> {
        use nfs_content::collectibles::Family;
        // Keep the accepted prompt queued until its complete launch can be
        // admitted. A refused launch must not start a result timer or credit.
        while let Some(&(participant, key)) = self.collectibles.accepts.front() {
            if self.pursuit.holds_racer(participant)
                && !self.collectibles.runs.contains_key(&(participant, key))
            {
                self.collectibles.accepts.pop_front();
                continue;
            }
            let Some(spot) = content.spot(key) else {
                self.collectibles.accepts.pop_front();
                continue;
            };
            match spot.family {
                Family::DonorCar => {
                    // A retried accept after a failed commit: the mode is
                    // still live, and its HUD went back to the committed
                    // values (`collectible_commit_failed`).
                    let retry =
                        self.collectibles
                            .runs
                            .get(&(participant, key))
                            .is_some_and(|run| {
                                run.phase == modes::Phase::Crediting && run.game_mode.is_some()
                            });
                    // A replicated donor car's mode and message logic go out
                    // before the commit (E1285).
                    if !collected.contains(&key) && !self.collectibles.requested.contains(&key) {
                        if self.story_pending.len() >= MAX_PENDING {
                            break;
                        }
                        if content.modes().mode(key).is_some()
                            && !self.collectibles.runs.contains_key(&(participant, key))
                            && !self.donor_launch(content, participant, key, collected)?
                        {
                            break;
                        }
                    }
                    if self.collect(participant, key, collected)? {
                        if let Some(run) = self.collectibles.runs.get_mut(&(participant, key)) {
                            run.phase = modes::Phase::Crediting;
                        }
                        // The HUD shows the accept again, as the mode's
                        // creation frame did (E1285 8/8 `(true, n + 1)`).
                        if retry
                            && let Err(error) =
                                self.donor_hud(content, (participant, key), true, collected, true)
                        {
                            tracing::warn!(
                                ?error,
                                producer = "collectible donor accept",
                                reason = "HUD update refused",
                                participant,
                                key,
                                "retried donor car accept left its HUD unchanged"
                            );
                        }
                    }
                }
                Family::Vista | Family::Urbex => {
                    let Some(seconds) = content.cinematic_seconds() else {
                        self.collectibles.accepts.pop_front();
                        continue;
                    };
                    if self
                        .collectibles
                        .cinematics
                        .contains_key(&(participant, key))
                        || self.collectibles.runs.contains_key(&(participant, key))
                    {
                        self.collectibles.accepts.pop_front();
                        continue;
                    }
                    if self.collectibles.cinematics.len() >= crate::collectibles::MAX_TRACKED {
                        break;
                    }
                    if content.modes().mode(key).is_some()
                        && !self.cinematic_launch(content, participant, key)?
                    {
                        break;
                    }
                    let due = world_ms.saturating_add((f64::from(seconds) * 1000.).round() as u64);
                    self.collectibles
                        .cinematics
                        .entry((participant, key))
                        .or_insert(due);
                }
                Family::Donut => {}
            }
            self.collectibles.accepts.pop_front();
        }
        let due: Vec<(u16, u32)> = self
            .collectibles
            .cinematics
            .iter()
            .filter(|&(_, &at)| at <= world_ms)
            .map(|(&k, _)| k)
            .collect();
        for (participant, key) in due {
            // A full worker queue keeps the result for a later pass.
            if !collected.contains(&key)
                && !self.collectibles.requested.contains(&key)
                && self.story_pending.len() >= MAX_PENDING
            {
                continue;
            }
            self.collectibles.cinematics.remove(&(participant, key));
            if self.collect(participant, key, collected)? {
                tracing::info!(participant, key, "collectible cinematic result; collecting");
            }
        }
        Ok(())
    }

    /// The offer changes toward who is offered now; the participant set is
    /// the owned participants inside prompt spots.
    pub(super) fn offer_calls(
        &self,
        content: &crate::collectibles::Content,
        inside: &[(u16, Site)],
        collected: &BTreeSet<u32>,
        velocity: &dyn Fn(u16) -> Option<[f32; 3]>,
    ) -> Result<OfferPass, replication::Error> {
        let mut want = BTreeSet::new();
        let mut checking = BTreeSet::new();
        let mut slow = BTreeSet::new();
        for &(participant, site) in inside {
            let Some(spot) = content.spot_at_volume(site) else {
                continue;
            };
            // No offer while a cinematic holds the participant: its result
            // is due, or its replicated mode still runs (E1285: the prompt
            // comes back only after the cinematic's rejoin).
            if self.pursuit.holds_racer(participant)
                || spot.offer.is_none()
                || self
                    .collectibles
                    .cinematics
                    .keys()
                    .any(|(p, _)| *p == participant)
                || self.collectibles.runs.iter().any(|(&(p, k), run)| {
                    p == participant
                        && run.game_mode.is_some()
                        && content.spot(k).is_some_and(|s| {
                            matches!(
                                s.family,
                                nfs_content::collectibles::Family::Vista
                                    | nfs_content::collectibles::Family::Urbex
                            )
                        })
                })
            {
                continue;
            }
            // Only the committed table withdraws a donor offer: the commit
            // sends it after the collected notification (E1285 frame order).
            let done = collected.contains(&spot.key);
            let velocity = velocity(participant);
            checking.insert((participant, spot.key));
            if crate::collectibles::Content::offered(spot, velocity, false) {
                slow.insert((participant, spot.key));
            }
            if crate::collectibles::Content::offered(spot, velocity, done) {
                want.insert((participant, spot.key));
            }
        }
        let world = self.players.objects();
        let mut offered = self.collectibles.offered.clone();
        let mut calls = vec![];
        for &(participant, key) in self.collectibles.offered.difference(&want) {
            offered.remove(&(participant, key));
            // A departed participant's client keeps nothing to withdraw.
            if world.get(participant).is_none() {
                continue;
            }
            if let Some(spot) = content.spot(key)
                && let Some(call) = content.offer_call(world, spot, false)?
            {
                calls.push(call);
            }
        }
        for &(participant, key) in want.difference(&self.collectibles.offered) {
            let Some(spot) = content.spot(key) else {
                continue;
            };
            if let Some(call) = content.offer_call(world, spot, true)? {
                calls.push(call);
                offered.insert((participant, key));
            }
        }
        // The speed check's first evaluation (E1285, 8/8 donor cars): its
        // set starts from a zero speed, so a new check adds the participant
        // and, on a car already at the check's speed, removes it in the same
        // tick: offer m0 then m1.
        for &(participant, key) in checking.difference(&self.collectibles.checked) {
            if want.contains(&(participant, key))
                || self.collectibles.offered.contains(&(participant, key))
            {
                continue;
            }
            let (Some(spot), Some(_)) = (content.spot(key), velocity(participant)) else {
                continue;
            };
            if !crate::collectibles::Content::offered(spot, Some([0.; 3]), collected.contains(&key))
            {
                continue;
            }
            for on in [true, false] {
                if let Some(call) = content.offer_call(world, spot, on)? {
                    calls.push(call);
                }
            }
        }
        Ok(OfferPass {
            calls,
            offered,
            checking,
            slow,
        })
    }

    /// A committed completion's calls in the official frame order (E1285:
    /// the collected notification, the family counter, then the withdrawn
    /// donor prompt; the donor message follows), and the state they leave.
    pub(super) fn committed_collectibles(
        &self,
        after: &crate::persistent::Loaded,
    ) -> Result<CommittedSpots, replication::Error> {
        let Some(content) = self
            .progression
            .as_ref()
            .and_then(|p| p.collectibles.clone())
        else {
            return Ok((
                vec![],
                self.collectibles.sent.clone(),
                self.collectibles.offered.clone(),
            ));
        };
        let collected = stored(after)?;
        let world = self.players.objects();
        let mut sent = self.collectibles.sent.clone();
        let mut calls = content.update(world, &collected, &mut sent)?;
        let mut offered = self.collectibles.offered.clone();
        for &(participant, key) in &self.collectibles.offered {
            let Some(spot) = content.spot(key) else {
                continue;
            };
            if spot.offer.is_some_and(|o| o.until_collected) && collected.contains(&key) {
                offered.remove(&(participant, key));
                if let Some(call) = content.offer_call(world, spot, false)? {
                    calls.push(call);
                }
            }
        }
        Ok((calls, sent, offered))
    }

    /// Adopt the state a committed completion's calls left.
    pub(super) fn collectibles_committed(
        &mut self,
        sent: crate::collectibles::Sent,
        offered: BTreeSet<(u16, u32)>,
    ) {
        self.collectibles.sent = sent;
        self.collectibles.offered = offered;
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
        crate::collectibles::sample(&vehicle)
    }

    pub(super) fn advance_collectibles(&mut self, world_ms: u64) -> Result<(), replication::Error> {
        let (Some(progression), Some(loaded)) = (self.progression.clone(), self.persistent.clone())
        else {
            return Ok(());
        };
        let Some(content) = progression.collectibles.clone() else {
            return Ok(());
        };
        self.advance_collectible_sounds(&content)?;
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
                inside
                    && !self.pursuit.holds_racer(participant)
                    && self.world_volumes.member(participant, site)
            })
            .map(|(&key, _)| key)
            .collect();
        self.collectibles
            .donuts
            .retain(|participant, site| inside.contains(&(participant, site)));
        self.advance_spot_modes(&content, &collected, &inside, world_ms)?;
        if let Some(configuration) = content.donut() {
            for &(participant, site) in &inside {
                let Some(spot) = content.spot_at_volume(site) else {
                    continue;
                };
                // A replicated donut queries while its game mode runs, on a
                // collected spot too (its revisit ends the mode, no credit).
                let moded = content.modes().mode(spot.key).is_some();
                let running = self
                    .collectibles
                    .runs
                    .get(&(participant, spot.key))
                    .is_some_and(|r| r.phase == modes::Phase::Running);
                if spot.family != nfs_content::collectibles::Family::Donut
                    || self.story_pending.len() >= MAX_PENDING
                    || (moded && !running)
                    || (!moded
                        && (collected.contains(&spot.key)
                            || self.collectibles.requested.contains(&spot.key)))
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
                    Ok(true)
                        if moded
                            && (collected.contains(&spot.key)
                                || self.collectibles.requested.contains(&spot.key)) =>
                    {
                        tracing::info!(participant, spot = spot.id, "donut revisit completed");
                        self.revisit_end(&content, &collected, participant, spot.key, world_ms)?;
                    }
                    Ok(true) => {
                        tracing::info!(
                            participant,
                            spot = spot.id,
                            key = spot.key,
                            "donut spot completed; collecting"
                        );
                        if self.collect(participant, spot.key, &collected)?
                            && let Some(run) =
                                self.collectibles.runs.get_mut(&(participant, spot.key))
                        {
                            run.phase = modes::Phase::Crediting;
                        }
                    }
                    Ok(false) => {}
                    Err(error) => {
                        tracing::warn!(?error, participant, spot = spot.id, "donut query dropped");
                    }
                }
            }
        }
        self.advance_cinematics(&content, &collected, world_ms)?;
        // Donor HUD values that found the section queue full go now.
        let deferred: Vec<((u16, u32), bool)> = self
            .collectibles
            .huds
            .iter()
            .map(|(&id, &accepted)| (id, accepted))
            .collect();
        for (id, accepted) in deferred {
            if let Err(error) = self.donor_hud(&content, id, accepted, &collected, false) {
                self.collectibles.huds.remove(&id);
                tracing::warn!(
                    ?error,
                    producer = "collectible donor hud",
                    reason = "deferred update refused",
                    participant = id.0,
                    key = id.1,
                    accepted,
                    "deferred donor car HUD update dropped"
                );
            }
        }
        self.advance_collectible_sounds(&content)?;
        // Nothing reaches the client before a participant entered.
        let entered = self.players.player_participants().any(|p| {
            self.players
                .owns_participant(HOST_SELECTOR as u8, self.persona, p)
                && self.entered(p)
        });
        if !entered {
            return Ok(());
        }
        // The committed collected notifications and counters follow the
        // lane's own last output (a barrier taken after it); unrelated
        // output queued since never holds them (E1282's whole-queue class).
        // A call naming a scene whose creation still waits is held by the
        // outbound creation rule.
        let mut sent = self.collectibles.sent.clone();
        let mut calls = if self
            .collectibles
            .output
            .is_none_or(|barrier| self.outbound.passed(barrier))
        {
            content.update(self.players.objects(), &collected, &mut sent)?
        } else {
            vec![]
        };
        // The offers and the spot logics follow the participants' published
        // memberships at once, also while a cinematic's rejoins still drain
        // (E1285 16/16: the speed check and HUD come back 0.17-0.20 s after
        // the client's re-entry, the re-offer behind the queued gates).
        let velocity = |participant| self.owned_velocity(participant);
        let pass = self.offer_calls(&content, &inside, &collected, &velocity)?;
        calls.extend(pass.calls);
        let offered = pass.offered;
        if calls.len() > nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.outbound.rpcs.len())
        {
            return Ok(());
        }
        let mut players = self.players.clone();
        let mut logics = self.collectibles.logics.clone();
        let mut until = self.collectibles.message_until.clone();
        let (records, deleted) = spot_logic_changes(
            &content,
            &mut players,
            &mut logics,
            &mut until,
            [
                (Logic::SpeedCheck, &pass.checking),
                (Logic::Hud, &pass.slow),
            ],
            (&collected, world_ms),
        )?;
        let mut sections = split_scenes(records, nfs_world::application::OUTBOUND_FRAME_BITS - 96)?;
        if !deleted.is_empty() {
            sections.push(Section {
                float_bits: None,
                flag: false,
                setup: None,
                records: vec![],
                deleted,
            });
        }
        if sections.len() > MAX_PENDING.saturating_sub(self.outbound.sections.len()) {
            return Ok(());
        }
        for call in &calls {
            call.encode()?;
        }
        let produced = !calls.is_empty() || !sections.is_empty();
        self.outbound.extend_rpcs(calls);
        self.outbound.extend_sections(sections);
        if produced {
            self.collectibles.output = Some(self.outbound.barrier());
        }
        self.players = players;
        self.collectibles.sent = sent;
        self.collectibles.offered = offered;
        self.collectibles.checked = pass.checking;
        self.collectibles.logics = logics;
        self.collectibles.message_until = until;
        Ok(())
    }

    /// A committed completion's message logic, created with its notifications
    /// for the completing participant (E1285: in the collected frame), when
    /// the commit newly collected the spot.
    pub(super) fn spawn_message_logic(
        &self,
        players: &mut Players,
        request: &Request,
        after: &crate::persistent::Loaded,
    ) -> Result<Option<(u32, nfs_world::replication::Record)>, replication::Error> {
        let crate::net::items::story::Action::Collect { key } = request.action else {
            return Ok(None);
        };
        let (Some(content), Some(before)) = (
            request.progression.collectibles.as_ref(),
            self.persistent.as_deref(),
        ) else {
            return Ok(None);
        };
        let collected = stored(after)?;
        if stored(before)?.contains(&key)
            || !collected.contains(&key)
            || self
                .collectibles
                .logics
                .contains_key(&(request.participant, key, Logic::Message))
        {
            return Ok(None);
        }
        Ok(content
            .spawn(
                players,
                key,
                Logic::Message,
                request.participant,
                &collected,
            )?
            .map(|record| (key, record)))
    }

    /// Track a created message logic until its lifetime has run.
    pub(super) fn message_logic_created(&mut self, participant: u16, key: u32, ghost: u16) {
        let seconds = self
            .progression
            .as_ref()
            .and_then(|p| p.collectibles.as_ref())
            .and_then(|c| c.message_seconds())
            .unwrap_or(0.);
        let until = self
            .world_ms
            .saturating_add((f64::from(seconds) * 1000.).round() as u64);
        self.collectibles
            .logics
            .insert((participant, key, Logic::Message), ghost);
        self.collectibles.message_until.insert(ghost, until);
    }
}

use crate::collectibles::Logic;

/// Bring the live spot logics to what is wanted: speed-check and HUD logics
/// for the given (participant, spot) sets (a HUD created with its collected
/// flag and family count from the committed `collected`), message logics
/// until their lifetime ran; a departed participant's logics go. Returns
/// the creations and the deleted ghosts.
fn spot_logic_changes(
    content: &crate::collectibles::Content,
    players: &mut Players,
    logics: &mut BTreeMap<(u16, u32, Logic), u16>,
    until: &mut BTreeMap<u16, u64>,
    wanted: [(Logic, &BTreeSet<(u16, u32)>); 2],
    (collected, world_ms): (&BTreeSet<u32>, u64),
) -> Result<(Vec<nfs_world::replication::Record>, Vec<u16>), replication::Error> {
    let mut deleted = vec![];
    let live: Vec<_> = logics.iter().map(|(&k, &g)| (k, g)).collect();
    for ((participant, key, logic), ghost) in live {
        let keep = players.objects().get(participant).is_some()
            && match logic {
                Logic::Message => until.get(&ghost).is_some_and(|&at| at > world_ms),
                _ => wanted
                    .iter()
                    .any(|(l, set)| *l == logic && set.contains(&(participant, key))),
            };
        if !keep {
            logics.remove(&(participant, key, logic));
            until.remove(&ghost);
            if players.objects().get(ghost).is_some() {
                players.remove_entities(&[ghost])?;
                deleted.push(ghost);
            }
        }
    }
    let mut records = vec![];
    for (logic, set) in wanted {
        for &(participant, key) in set {
            if logics.contains_key(&(participant, key, logic))
                || logics.len() >= 3 * crate::collectibles::MAX_TRACKED
            {
                continue;
            }
            if let Some(record) = content.spawn(players, key, logic, participant, collected)? {
                logics.insert((participant, key, logic), record.id);
                records.push(record);
            }
        }
    }
    Ok((records, deleted))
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

mod modes;
mod presentation;

#[cfg(test)]
mod tests;
