// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The listener's narrative-location video missions (`crate::narrative`):
//! committed `Enabled` values and volume crossings drive the triggers and
//! prompts once per pass; the client's accept, video events, sequence
//! completions and FMV acknowledgement are consumed in the input frame.
//! The accept frame also retires the drive's free-roam presentation logic
//! (Manu 113.982 s: freeroamstats, driverdetails, isparticipantinfreedrive,
//! drivingstylescoring, drivingdataacquisition, eventresultrep and
//! alivestateplb deleted), as a story movie's first frame does; the world
//! activation re-presents them after the movie (125.181 s).
use super::*;
use crate::narrative::{Output, Session};
use nfs_content::events::discovery::Endpoint as Site;
use nfs_world::{participants::HostRpc, sequences::Owner};

/// Sections and calls a consumed narrative input queues.
pub(super) type Queued = (Vec<Section>, Vec<HostRpc>);
/// A consumed narrative EventSync: its sections and calls, and for an
/// accept the intro sequence whose creation its one section carries.
pub(super) type Signal = (Vec<Section>, Vec<HostRpc>, Option<u16>);

/// Whether `section`, stamped, fits one replication frame as the session
/// measures it.
fn fits_one_frame(section: &Section) -> Result<bool, replication::Error> {
    let bits = nfs_world::session::queued_replication_bits(section, &[])
        .map_err(|_| replication::Error::Bound)?;
    Ok(bits <= nfs_world::session::MAX_REPLICATION_FRAME_BITS)
}

/// The accept's whole output as one section: the spline goal, the actor's
/// goal list, the intro sequence and the retired presentation logic's
/// deletions. In 4 of 4 decoded official accepts one host row carries all
/// of them, with the Alive leave and the accept's other calls (Manu r5578
/// 113.982 s and r18892 380.800 s, MRO r34199 671.049 s and r96921
/// 1,877.962 s); the host rows between the client's accept and that row
/// carry none of it (police-r12 trace `intro`, out/acceptframe-*.txt). Ours
/// queued the records and the deletions as two sections, which the session
/// sends one per frame. Output past one frame keeps the split.
pub(super) fn accept_sections(
    records: Vec<replication::Record>,
    deleted: Vec<u16>,
) -> Result<Vec<Section>, replication::Error> {
    // Stamped as `split_timed_records` stamps its record sections; the
    // session stamps every queued section the same way.
    let section = Section {
        float_bits: Some(0),
        flag: true,
        setup: (!records.is_empty()).then_some(Setup::RawEscape([0; 3])),
        records,
        deleted,
    };
    if section.records.is_empty() && section.deleted.is_empty() {
        return Ok(Vec::new());
    }
    if fits_one_frame(&section)? {
        return Ok(vec![section]);
    }
    prologue::movies::sections(section.records, section.deleted)
}

/// Join the scene membership's output of a narrative accept's input frame
/// (`batch`: the presentation it creates, suppressvoip in the installed
/// content, and its deletions) into the accept's section, the one in
/// `sections` that creates `intro`; returns what stays separate. The
/// official accept row creates suppressvoip with the goal and the intro
/// sequence, in the decoded order goal, suppressvoip, intro (Manu r5578:
/// 693, 691, 692), so the membership's records go before the intro's
/// creation. Ours queued it as its own section a frame ahead of the goal
/// (police-r11 run-fix1 won-crew-01-stage: suppressvoip at 80,450 ms, goal
/// and intro at 80,500, deletions at 80,550). A batch that would not fit
/// one frame, or a frame without that section, keeps the separate sections.
pub(super) fn join_accept(
    sections: &mut [Section],
    intro: u16,
    batch: Vec<Section>,
) -> Result<Vec<Section>, replication::Error> {
    let Some(accept) = sections.iter_mut().find(|s| {
        s.records
            .iter()
            .any(|r| r.id == intro && r.initial.is_some())
    }) else {
        return Ok(batch);
    };
    // The movie sections' setups only; the session stamps the clock.
    if batch.is_empty()
        || batch
            .iter()
            .any(|s| !matches!(s.setup, None | Some(Setup::RawEscape([0, 0, 0]))))
    {
        return Ok(batch);
    }
    let mut joined = accept.clone();
    let at = joined
        .records
        .iter()
        .position(|r| r.id == intro && r.initial.is_some())
        .ok_or(replication::Error::Shape)?;
    let mut records = Vec::new();
    let mut deleted = Vec::new();
    for section in &batch {
        records.extend(section.records.iter().cloned());
        deleted.extend(section.deleted.iter().copied());
    }
    joined.records.splice(at..at, records);
    joined.deleted.extend(deleted);
    if !fits_one_frame(&joined)? {
        return Ok(batch);
    }
    *accept = joined;
    Ok(Vec::new())
}

/// The input-frame state a narrative signal changes.
pub(super) struct Frame<'a> {
    pub session: &'a mut Session,
    pub players: &'a mut Players,
    pub participants: &'a mut nfs_world::participants::Lifecycle,
    pub logic_ghosts: &'a mut BTreeMap<u16, BTreeMap<u16, u16>>,
    pub story_pending: &'a mut VecDeque<crate::net::items::story::Request>,
}

impl PlayerListener {
    pub(super) fn narrative(&self) -> Option<crate::progression::Narrative> {
        self.progression.as_ref()?.narrative.clone()
    }

    /// The missions whose `Enabled` is true in the committed state.
    fn narrative_enabled(&self, narrative: &crate::progression::Narrative) -> BTreeSet<u64> {
        let (Some(progression), Some(loaded)) = (&self.progression, self.persistent.as_deref())
        else {
            return BTreeSet::new();
        };
        let Some(values) = super::synced_bools::evaluate(progression, loaded) else {
            return BTreeSet::new();
        };
        narrative
            .0
            .catalog
            .missions
            .iter()
            .zip(&narrative.1)
            .filter(|(_, field)| values.values.get(field) == Some(&true))
            .map(|(m, _)| m.objective)
            .collect()
    }

    /// Whether `participant` is inside the volume set `volume`: a published
    /// membership and the client's last crossing report on it (m2 entry).
    fn narrative_inside(&self, participant: u16, volume: (u32, usize)) -> bool {
        let site = Site {
            scene_key: volume.0,
            serializer: volume.1,
        };
        self.world_volumes.member(participant, site)
            && self.activity_inside.get(&(participant, site)) == Some(&true)
    }

    /// Triggers, markers and prompts of every entered participant, and the
    /// host stops of due intro and outro sequences. Queue pressure defers
    /// the whole pass.
    pub(super) fn advance_narrative(&mut self, world_ms: u64) -> Result<(), replication::Error> {
        let Some(narrative) = self.narrative() else {
            return Ok(());
        };
        let content = narrative.0.clone();
        let enabled = self.narrative_enabled(&narrative);
        let mut session = self.narrative.clone();
        session.retain(|p| {
            self.players
                .owns_participant(HOST_SELECTOR as u8, self.persona, p)
        });
        if enabled.is_empty() && session.is_empty() {
            self.narrative = session;
            return Ok(());
        }
        let seconds = world_ms as f64 / 1000.;
        let mut players = self.players.clone();
        let (mut records, mut calls) = session.advance(&content, &mut players, seconds)?;
        let mut deleted = Vec::new();
        let owners: Vec<u16> = players.player_participants().collect();
        for participant in owners {
            if !self.entered(participant) {
                continue;
            }
            let out = session.reconcile(&content, &mut players, participant, &enabled, |v| {
                self.narrative_inside(participant, v)
            })?;
            records.extend(out.records);
            deleted.extend(out.deleted);
            calls.extend(out.calls);
        }
        if records.is_empty() && deleted.is_empty() && calls.is_empty() {
            self.narrative = session;
            return Ok(());
        }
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
        if sections.len() > MAX_PENDING.saturating_sub(self.outbound.sections.len())
            || calls.len()
                > nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.outbound.rpcs.len())
        {
            return Ok(());
        }
        self.players = players;
        self.narrative = session;
        self.outbound.extend_sections(sections);
        self.outbound.extend_rpcs(calls);
        Ok(())
    }

    /// A client EventSync on a narrative trigger: the accept, VideoSkipped
    /// or VideoFinished. `Ok(None)` when the message is no narrative one.
    pub(super) fn narrative_signal(
        &self,
        frame: Frame<'_>,
        message: &nfs_world::logic::Message,
    ) -> Result<Option<Signal>, replication::Error> {
        let nfs_world::logic::Message::Reached { event, target, .. } = message else {
            return Ok(None);
        };
        let Some(narrative) = self.narrative() else {
            return Ok(None);
        };
        let Some(participant) = frame.players.player_participants().find(|&p| {
            (0..narrative.0.catalog.locations.len())
                .any(|l| frame.session.trigger(p, l) == Some(target.ghost))
        }) else {
            return Ok(None);
        };
        let owner = Owner {
            connection: HOST_SELECTOR as u8,
            persona: self.persona,
            participant,
        };
        let enabled = self.narrative_enabled(&narrative);
        let progression = self.progression.as_deref().and_then(|p| {
            let root = super::synced_bools::main_root(frame.players, p, participant)?;
            let index =
                frame
                    .players
                    .runtime_index(owner.connection, owner.persona, participant)?;
            Some((root, i32::from(index)))
        });
        let mut players = frame.players.clone();
        let mut participants = frame.participants.clone();
        let mut logic_ghosts = frame.logic_ghosts.clone();
        let mut session = frame.session.clone();
        let Some(out) = session.signal(
            &narrative.0,
            &mut players,
            owner,
            *target,
            *event,
            &enabled,
            progression,
            self.world_ms as f64 / 1000.,
        )?
        else {
            return Ok(None);
        };
        let Output {
            records,
            mut deleted,
            calls: movie_calls,
            complete,
            begun,
            ..
        } = out;
        let accepted = begun.is_some();
        let mut calls = Vec::new();
        if let Some(intro) = begun {
            let nfs_world::participants::Outcome::Advanced(chain) =
                participants.narrative_movie_begin(participant, intro)
            else {
                // Not driving in free roam (crashing, returning, relocating):
                // the accept starts nothing and is consumed.
                tracing::warn!(
                    producer = "narrative location",
                    reason = "participant not in free roam",
                    participant,
                    stage = ?frame.participants.stage(participant),
                    "narrative accept refused"
                );
                return Ok(Some((Vec::new(), Vec::new(), None)));
            };
            calls.extend(chain.into_iter().map(HostRpc::Participant));
            if let Some(logic) = self.logic.as_deref() {
                let held = logic_ghosts.entry(participant).or_default();
                let before: Vec<u16> = held.keys().copied().collect();
                deleted.extend(
                    logic
                        .produce_present(
                            crate::garage_logic::Which::InWorldTeleport,
                            &mut players,
                            participant,
                            held,
                            crate::garage_logic::Part::Deletions,
                        )?
                        .deleted,
                );
                let retired = before
                    .into_iter()
                    .filter(|capture| !held.contains_key(capture))
                    .collect();
                session.retire_captures(participant, retired);
            }
            tracing::info!(
                participant,
                ghost = target.ghost,
                "narrative location accepted"
            );
        }
        calls.extend(movie_calls);
        let mut pending = frame.story_pending.clone();
        if !complete.is_empty() {
            let progression = self
                .progression
                .clone()
                .ok_or(replication::Error::Unsupported)?;
            let player_index = players
                .runtime_index(owner.connection, owner.persona, participant)
                .ok_or(replication::Error::UnknownObject)?;
            for objective in complete {
                if pending.len() >= MAX_PENDING {
                    return Err(replication::Error::Bound);
                }
                tracing::info!(
                    participant,
                    objective,
                    "narrative video finished; objective completion queued"
                );
                pending.push_back(crate::net::items::story::Request {
                    participant,
                    player_index: u32::from(player_index),
                    progression: progression.clone(),
                    action: crate::net::items::story::Action::Complete { objective },
                });
            }
        }
        let accept = accepted.then(|| session.sequence(participant)).flatten();
        let sections = match accept {
            Some(_) => accept_sections(records, deleted)?,
            None => prologue::movies::sections(records, deleted)?,
        };
        *frame.players = players;
        *frame.participants = participants;
        *frame.logic_ghosts = logic_ghosts;
        *frame.session = session;
        *frame.story_pending = pending;
        Ok(Some((sections, calls, accept)))
    }

    /// A narrative movie's sequence completion (`s0 m1`) or the client's FMV
    /// acknowledgement on its FMV state (`m3`). `Ok(None)` when the call is
    /// no narrative movie's.
    pub(super) fn narrative_input(
        &self,
        frame: Frame<'_>,
        body: nfs_protocol::world::BitSpan<'_>,
    ) -> Result<Option<Queued>, replication::Error> {
        use nfs_protocol::world::rpc::{Envelope, Limits, RouteProfile};
        let Some(narrative) = self.narrative() else {
            return Ok(None);
        };
        let envelope = Envelope::decode(
            body,
            Limits {
                max_input_bits: 4096,
                max_references: 32,
                max_payload_bytes: 256,
            },
        )
        .map_err(|_| replication::Error::Shape)?;
        let route = envelope
            .route(RouteProfile::ClientSend)
            .map_err(|_| replication::Error::Shape)?;
        let Some(&ghost) = envelope.references().first() else {
            return Ok(None);
        };
        let gameplay = self.roles.as_ref().map(|r| r.gameplay);
        let mut players = frame.players.clone();
        let mut participants = frame.participants.clone();
        let mut session = frame.session.clone();
        let mut logic_ghosts = frame.logic_ghosts.clone();
        let seconds = self.world_ms as f64 / 1000.;
        if let &[_, participant] = envelope.references()
            && let Some(released) =
                session.intro_report(ghost, participant, route.selector(), route.method_index())
        {
            if envelope.words() != [0, 0]
                || !envelope.remaining().is_empty()
                || route.arguments().len() != 7
            {
                return Err(replication::Error::Shape);
            }
            tracing::debug!(
                participant,
                sequence = ghost,
                selector = route.selector(),
                released = released.len(),
                "narrative intro sequence report"
            );
            *frame.session = session;
            return Ok(Some((Vec::new(), released)));
        }
        let mut out = if route.selector() == 0
            && route.method_index() == 1
            && session.owns_sequence(ghost).is_some()
        {
            let completed = nfs_world::sequences::Completed::decode(body)?;
            let owner = Owner {
                connection: HOST_SELECTOR as u8,
                persona: self.persona,
                participant: completed.participant,
            };
            let Some(mut out) = session.completed(&mut players, owner, completed)? else {
                return Ok(None);
            };
            for operation in std::mem::take(&mut out.state_operations) {
                participants.state_operation(operation);
            }
            if out.playing {
                // The video frame retires the participant's actor with the
                // intro's spline goal (Manu 120.381 s: actor 394, goal 693),
                // as a story movie's does.
                out.deleted
                    .extend(session.release_goal(&mut players, owner)?);
                out.deleted.push(
                    players
                        .retire_actor(
                            gameplay.ok_or(replication::Error::Shape)?,
                            owner.connection,
                            owner.persona,
                            owner.participant,
                        )?
                        .ok_or(replication::Error::Shape)?,
                );
            }
            if let Some(outro) = out.released {
                let nfs_world::participants::Outcome::Advanced(chain) =
                    participants.narrative_movie_complete(owner.participant, outro)
                else {
                    return Err(replication::Error::Shape);
                };
                out.calls
                    .extend(chain.into_iter().map(HostRpc::Participant));
                // The outro's completion frame recreates the free-roam
                // presentation logic the accept retired (Manu 125.181 s:
                // alivestateplb, eventresultrep, drivingdataacquisition,
                // drivingstylescoring, isparticipantinfreedrive,
                // freeroamstats and driverdetails created with s56 m1); the
                // world activation then fires its presentation events on
                // them (125.382 s).
                if let Some(logic) = self.logic.as_deref() {
                    out.records.extend(logic.recreate(
                        &std::mem::take(&mut out.retired),
                        &mut players,
                        owner.participant,
                        logic_ghosts.entry(owner.participant).or_default(),
                    )?);
                }
                tracing::info!(
                    participant = owner.participant,
                    "narrative movie finished; participant alive"
                );
            }
            out
        } else if route.method_index() == 3 {
            let &[_, participant] = envelope.references() else {
                return Ok(None);
            };
            if session
                .fmv_state(participant)
                .is_none_or(|state| state.scene != ghost || state.selector != route.selector())
            {
                return Ok(None);
            }
            let owner = Owner {
                connection: HOST_SELECTOR as u8,
                persona: self.persona,
                participant,
            };
            session.clock(participant, seconds)?;
            let Some(mut out) =
                session.receive(&narrative.0, &mut players, owner, body, |staged| {
                    Ok(vec![
                        staged
                            .create_actor(owner.connection, owner.persona, owner.participant)?
                            .ok_or(replication::Error::Shape)?,
                    ])
                })?
            else {
                return Ok(None);
            };
            for operation in std::mem::take(&mut out.state_operations) {
                participants.state_operation(operation);
            }
            // The timed outro runs with the participant's new actor bound
            // (Manu 123.182 s: s22 m0 with actor 710).
            if !out.records.is_empty() {
                let binding = players
                    .bind_actor(
                        gameplay.ok_or(replication::Error::Shape)?,
                        owner.connection,
                        owner.persona,
                        owner.participant,
                    )?
                    .ok_or(replication::Error::Shape)?;
                out.calls.push(HostRpc::Actor(binding));
            }
            out
        } else {
            return Ok(None);
        };
        let sections = prologue::movies::sections(
            std::mem::take(&mut out.records),
            std::mem::take(&mut out.deleted),
        )?;
        *frame.players = players;
        *frame.participants = participants;
        *frame.session = session;
        *frame.logic_ghosts = logic_ghosts;
        Ok(Some((sections, out.calls)))
    }
}

#[cfg(test)]
mod tests;
