// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::net::items::story::{Committed, Request};
use crate::progression::{Branch, entities::Role};
use nfs_world::replication::entity;

impl PlayerListener {
    /// Persist the first drive only with its accepted garage-entry publication.
    /// Used by immediate fixture transitions and confirmed live transitions.
    pub(in crate::net::players) fn stage_first_drive_return<'a>(
        &self,
        players: &Players,
        participants: &Lifecycle,
        calls: impl Iterator<Item = &'a HostRpc>,
        pending: &mut VecDeque<Request>,
    ) -> Result<(), replication::Error> {
        let (Some(content), Some(progression), Some(bindings)) = (
            self.prologue.as_deref(),
            self.progression.as_ref(),
            participants.return_bindings(),
        ) else {
            return Ok(());
        };
        for call in calls {
            if let HostRpc::Participant(n) = call
                && n.endpoint == bindings.preparing[0]
                && n.call == nfs_world::participants::Call::Enter
                && participants.intro_chapter(n.participant) == Some(Chapter::FirstDrive)
            {
                if pending.len() >= MAX_PENDING {
                    return Err(replication::Error::Bound);
                }
                let player_index = players
                    .runtime_index(HOST_SELECTOR as u8, self.persona, n.participant)
                    .ok_or(replication::Error::UnknownObject)?;
                pending.push_back(Request {
                    participant: n.participant,
                    player_index: u32::from(player_index),
                    progression: progression.clone(),
                    action: crate::net::items::story::Action::Complete {
                        objective: content.start.objective,
                    },
                });
            }
        }
        Ok(())
    }

    pub(super) fn stage_story_results(
        &self,
        content: &crate::prologue::Content,
        players: &Players,
        modes: &mut Modes,
        pending: &mut VecDeque<Request>,
    ) -> Result<(), replication::Error> {
        let mut completed = vec![];
        let mut jobs = vec![];
        for (&participant, (active, _, chapter)) in modes.iter() {
            let Some(objective) =
                active.pending_completion(content.mode(*chapter)?, participant)?
            else {
                continue;
            };
            let progression = self
                .progression
                .as_ref()
                .ok_or(replication::Error::Unsupported)?;
            let loaded = self
                .persistent
                .as_deref()
                .ok_or(replication::Error::Unsupported)?;
            let restored = progression
                .catalog
                .restore(loaded, progression.settings)
                .map_err(|_| replication::Error::Shape)?;
            let state = restored
                .branch(Branch::Intro)
                .objectives()
                .get(&objective)
                .ok_or(replication::Error::Shape)?;
            let player_index = players
                .runtime_index(HOST_SELECTOR as u8, self.persona, participant)
                .ok_or(replication::Error::UnknownObject)?;
            if !state.active && !state.completed {
                return Err(replication::Error::Shape);
            }
            // An already-completed objective still needs the worker's verified
            // replay callback to release this mode's publication barrier.
            jobs.push(Request {
                participant,
                player_index: u32::from(player_index),
                progression: progression.clone(),
                action: crate::net::items::story::Action::Complete { objective },
            });
            completed.push(participant);
        }
        if jobs.len() > MAX_PENDING.saturating_sub(pending.len()) {
            return Err(replication::Error::Bound);
        }
        for participant in completed {
            modes
                .get_mut(&participant)
                .expect("validated mode")
                .0
                .mark_completion_queued();
        }
        pending.extend(jobs);
        Ok(())
    }
    pub(in crate::net) fn take_story(&mut self) -> Option<Request> {
        // Entry notifications and their referenced creations are ordering
        // barriers. Publish them before accepting the resulting durable step.
        if !self.outbound.entries.is_empty() || !self.outbound.sections.is_empty() {
            return None;
        }
        self.story_pending.pop_front()
    }
    /// The next story request when it is a timer Delay completion
    /// ([`crate::net::items::story::Request::timer_completion`]), which the
    /// connection takes while Items notifications are still queued or in
    /// flight. Only the queue's head: a timer completion never passes an
    /// earlier request.
    pub(in crate::net) fn take_timer_story(&mut self) -> Option<Request> {
        if !self.outbound.entries.is_empty() || !self.outbound.sections.is_empty() {
            return None;
        }
        if self
            .story_pending
            .front()
            .is_some_and(Request::timer_completion)
        {
            self.story_pending.pop_front()
        } else {
            None
        }
    }
    pub(in crate::net::players) fn committed_progression_calls(
        &self,
        content: &crate::progression::Content,
        after: &crate::persistent::Loaded,
        participant: u16,
    ) -> Result<Vec<HostRpc>, replication::Error> {
        if !self
            .players
            .owns_participant(HOST_SELECTOR as u8, self.persona, participant)
        {
            return Err(replication::Error::UnknownObject);
        }
        let before = self
            .persistent
            .as_deref()
            .ok_or(replication::Error::Unsupported)?;
        let (mut calls, fires) =
            progression_calls(content, before, after, &self.players, participant)?;
        calls.extend(fires);
        Ok(calls)
    }

    pub(in crate::net) fn story_committed(
        &mut self,
        request: &Request,
        committed: Committed,
    ) -> Result<(), replication::Error> {
        self.validate_distance_commit(&request.action)?;
        if !self
            .players
            .owns_participant(HOST_SELECTOR as u8, self.persona, request.participant)
        {
            return Err(replication::Error::UnknownObject);
        }
        let before = self
            .persistent
            .as_deref()
            .ok_or(replication::Error::Unsupported)?;
        if committed.loaded.generation() < before.generation() {
            return Err(replication::Error::Shape);
        }
        let event_reported = self.event_story_reported(request, &committed.loaded)?;
        let (mut calls, fires) = match &request.action {
            crate::net::items::story::Action::CompleteAndInvite { invitations, .. } => {
                invited_completion_calls(
                    request,
                    invitations,
                    before,
                    &committed.loaded,
                    &self.players,
                )?
            }
            _ => progression_calls(
                &request.progression,
                before,
                &committed.loaded,
                &self.players,
                request.participant,
            )?,
        };
        // An event result's fires wait for the race's last Ending pass
        // (`events::State::hold_completion_fires`); any other completion's
        // close its calls.
        let fires = if event_reported {
            self.event_state
                .hold_completion_fires(request.participant, fires)
        } else {
            fires
        };
        calls.extend(fires);
        let mut unlock_notifications = self.unlock_notifications.clone();
        let seen_points = self.committed_map_points(request, &committed.loaded)?;
        // A collectible completion: its notifications go first, in the
        // official frame order, before a donor message (E1285).
        let collectibles_state =
            if let crate::net::items::story::Action::Collect { .. } = request.action {
                let (collected, sent, offered) = self.committed_collectibles(&committed.loaded)?;
                // A replicated spot mode's end frame rides the commit: its
                // state calls around the collected notification and counter
                // (E1285 order).
                let mut scratch = self.players.clone();
                let credited = self.credited_spot(&mut scratch, &committed.loaded)?;
                if let Some((_, _, frame)) = &credited {
                    calls.extend(frame.before.iter().cloned());
                }
                calls.extend(collected);
                if let Some((_, _, frame)) = &credited {
                    calls.extend(frame.after.iter().cloned());
                }
                Some((sent, offered))
            } else {
                None
            };
        // Announce newly committed state. A competing connection can have
        // committed another member of the same restrictor while this request
        // waited; publish that winner, not the losing request's proposed hash.
        if let Some(messages) = &request.progression.messages {
            use crate::net::items::story::Action;
            if let Action::UnlockMessage { rows } = &request.action {
                // Every row of the job, in its expiry order, in this one call
                // list: a level's category and part messages share a frame.
                let delivery = messages.unlocks.as_ref().ok_or(replication::Error::Shape)?;
                let old = messages.dynamic_identities(before)?;
                let new_rows = messages.dynamic_identities(&committed.loaded)?;
                for &(hash, _) in rows {
                    let rule = delivery
                        .notifications
                        .iter()
                        .find(|n| n.hash == hash)
                        .ok_or(replication::Error::Shape)?;
                    if matches!(
                        rule.trigger,
                        nfs_content::messages::unlocks::Trigger::Part { .. }
                    ) {
                        unlock_notifications.seed(messages, before)?;
                        for new in &new_rows {
                            if new.row.hash == hash
                                && !old.iter().any(|r| {
                                    r.row.index == new.row.index
                                        && r.generation == new.generation
                                        && r.row.data == new.row.data
                                        && r.row.hash == new.row.hash
                                })
                            {
                                calls.push(messages.dynamic_message(
                                    self.players.objects(),
                                    &new.row,
                                    false,
                                )?);
                                unlock_notifications.added(new.clone());
                            }
                        }
                    } else {
                        let manager = messages
                            .manager(rule.manager)
                            .ok_or(replication::Error::Shape)?;
                        let held = |loaded: &crate::persistent::Loaded| {
                            nfs_services::messages::rows(loaded.tables(), manager.table())
                                .map(|rows| {
                                    rows.into_iter().map(|r| r.hash).collect::<BTreeSet<_>>()
                                })
                                .map_err(|_| replication::Error::Shape)
                        };
                        if !held(before)?.contains(&hash)
                            && held(&committed.loaded)?.contains(&hash)
                        {
                            calls.push(messages.added(self.players.objects(), manager, hash)?);
                        }
                    }
                }
            }
            let announcement = match request.action {
                Action::UnlockMessage { .. } => None,
                Action::Message { hash, manager }
                | Action::CompleteWithFeedback { hash, manager, .. }
                | Action::SaveLeg {
                    saved_message: Some((hash, manager)),
                    ..
                } => Some((manager, vec![hash])),
                // A donor car's message, committed with its part: the donor
                // senders use the underground manager (channel link 0xf54f2db0).
                Action::Collect { key } => request
                    .progression
                    .collectibles
                    .as_ref()
                    .and_then(|c| c.spot(key))
                    .and_then(|s| s.reward)
                    .map(|r| (crate::messages::Manager::Underground, vec![r.message])),
                Action::ConditionalMessage {
                    objective, manager, ..
                } => {
                    let hashes = messages
                        .conditional_hashes(objective, manager)
                        .ok_or(replication::Error::Shape)?;
                    Some((manager, hashes.to_vec()))
                }
                _ => None,
            };
            if let Some((manager, hashes)) = announcement {
                let held = |loaded: &crate::persistent::Loaded| {
                    nfs_services::messages::rows(loaded.tables(), manager.table())
                        .map(|rows| rows.into_iter().map(|r| r.hash).collect::<BTreeSet<_>>())
                        .map_err(|_| replication::Error::Shape)
                };
                let old = held(before)?;
                let new = held(&committed.loaded)?;
                if hashes.len() > 1 && hashes.iter().filter(|h| new.contains(h)).count() != 1 {
                    return Err(replication::Error::Shape);
                }
                for hash in hashes {
                    if !old.contains(&hash) && new.contains(&hash) {
                        calls.push(messages.added(self.players.objects(), manager, hash)?);
                    }
                }
            }
        }
        // A tutorial accept is durable: its logic goes at the next advance.
        if let crate::net::items::story::Action::Tutorial { key } = request.action {
            self.tutorial_committed(request.participant, key, &committed.loaded)?;
        }
        let mut modes = self.intro_modes.clone();
        if let crate::net::items::story::Action::Complete { objective } = request.action
            && let Some((active, _, chapter)) = modes.get_mut(&request.participant)
            && let Some(content) = self.prologue.as_deref()
        {
            let mode = content.mode(*chapter)?;
            if mode
                .data
                .completion
                .as_ref()
                .is_some_and(|c| c.objective == objective)
            {
                let restored = request
                    .progression
                    .catalog
                    .restore(&committed.loaded, request.progression.settings)
                    .map_err(|_| replication::Error::Shape)?;
                if !restored
                    .branch(Branch::Intro)
                    .objectives()
                    .get(&objective)
                    .is_some_and(|s| s.completed)
                {
                    return Err(replication::Error::Shape);
                }
                calls.extend(active.completion_committed(mode, request.participant, objective)?);
            }
        }
        if calls.len() > nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.outbound.rpcs.len())
        {
            return Err(replication::Error::Bound);
        }
        let mut population = self.population.clone();
        let slots = nfs_world::garage::Slots::new(committed.loaded.garage())
            .map_err(|_| replication::Error::Shape)?;
        let inventory = self.inventory.as_ref().map(|_| Inventory {
            slots,
            items: committed.items.clone(),
        });
        let mut players = self.players.clone();
        let mut participants = self.participants.clone();
        let mut selection = self.selection.clone();
        let mut states = self.selection_execution.clone();
        let mut logic_ghosts = self.logic_ghosts.clone();
        let mut output = crate::vehicle_content::population::Output::default();
        let spot_credit = match request.action {
            crate::net::items::story::Action::Collect { .. } => {
                self.credited_spot(&mut players, &committed.loaded)?
            }
            _ => None,
        };
        // A spot credit's deletions go with its end calls (E1285): the
        // donut's participant logic in the commit's record section, the
        // donor car's mode and logic in one entry with the calls that name
        // them (the launcher; an entry's calls run before its deletions).
        let mut credit_deleted = vec![];
        if let Some((_, _, frame)) = &spot_credit {
            output.records.extend(frame.records.iter().cloned());
            credit_deleted.extend(frame.deleted.iter().copied());
        }
        let message_logic = self.spawn_message_logic(&mut players, request, &committed.loaded)?;
        if let Some((_, record)) = &message_logic {
            output.records.push(record.clone());
        }
        // The main progression ghost's synced bools changed by this commit
        // go out in its own pass: TRUE after an invitation's READ, FALSE
        // with the gate objective's completion (E1288 research round 4,
        // synced bools 1.4).
        let synced =
            match super::super::synced_bools::evaluate(&request.progression, &committed.loaded) {
                Some(values) => super::super::synced_bools::update(
                    &mut players,
                    &request.progression,
                    &values.values,
                    request.participant,
                )?,
                None => None,
            };
        if let crate::net::items::story::Action::Complete { objective } = request.action
            && let Some(content) = self.prologue.as_deref()
            && content
                .driving
                .as_ref()
                .ok_or(replication::Error::Unsupported)?
                .1
                .data
                .shutdown
                .as_ref()
                .is_some_and(|b| b.objective == objective)
            && let Some((_, canceller, chapter)) = modes.get_mut(&request.participant)
        {
            let restored = request
                .progression
                .catalog
                .restore(&committed.loaded, request.progression.settings)
                .map_err(|_| replication::Error::Shape)?;
            if *chapter != Chapter::ReturnDrive
                || !self
                    .intro_composites
                    .get(&request.participant)
                    .is_some_and(|c| c.finished())
                || !restored
                    .branch(Branch::Intro)
                    .objectives()
                    .get(&objective)
                    .is_some_and(|s| s.completed)
            {
                return Err(replication::Error::Shape);
            }
            let shutdown = canceller.shutdown_committed(
                &content
                    .driving
                    .as_ref()
                    .ok_or(replication::Error::Unsupported)?
                    .1,
                &mut players,
                request.participant,
                objective,
            )?;
            if !shutdown.departures.is_empty() {
                return Err(replication::Error::Shape);
            }
            output.records.extend(shutdown.records);
            output.deleted.extend(shutdown.deleted);
            calls.extend(shutdown.calls);
            if let Some(logic) = self.logic.as_deref() {
                let ghosts = logic_ghosts.entry(request.participant).or_default();
                output.records.extend(logic.produce_intro_handoff(
                    &mut players,
                    request.participant,
                    ghosts,
                )?);
            }
        }
        if let (Some(population), Some(old), Some(next)) =
            (&mut population, &self.inventory, &inventory)
        {
            if let crate::net::items::story::Action::Choose {
                sequence,
                node,
                definition,
                ..
            } = request.action
            {
                let owner = selection
                    .owner(sequence)
                    .ok_or(replication::Error::UnknownObject)?;
                let reward = committed.reward.ok_or(replication::Error::Shape)?;
                if owner.participant != request.participant
                    || owner.connection != HOST_SELECTOR as u8
                    || owner.persona != self.persona
                    || next.slots.values()[0] != Some(reward.item.get())
                {
                    return Err(replication::Error::Shape);
                }
                let vehicles = self
                    .vehicles
                    .as_deref()
                    .ok_or(replication::Error::Unsupported)?;
                let car_owner = crate::vehicle_content::population::Owner {
                    connection: owner.connection,
                    persona: owner.persona,
                    participant: owner.participant,
                };
                if old.slots != next.slots || !population.has_spawned(owner.participant) {
                    output = if population.has_spawned(owner.participant) {
                        population.reconcile(
                            &mut players,
                            car_owner,
                            old,
                            next.clone(),
                            &vehicles.vehicles,
                            &vehicles.layout,
                        )?
                    } else {
                        population.spawn(
                            &mut players,
                            car_owner,
                            next.clone(),
                            &vehicles.vehicles,
                            &vehicles.layout,
                            [0.; 3],
                        )?
                    };
                    calls.extend(
                        participants
                            .replace_garage(old.slots, next.slots, |p| {
                                players.owns_participant(owner.connection, owner.persona, p)
                            })?
                            .into_iter()
                            .map(HostRpc::Garage),
                    );
                    calls.extend(output.bindings.iter().copied().map(HostRpc::Vehicle));
                } else {
                    population.refresh_inventory(
                        &players,
                        owner.connection,
                        owner.persona,
                        old,
                        next,
                    )?;
                }
                let effects = states
                    .get_mut(&owner.participant)
                    .ok_or(replication::Error::UnknownObject)?
                    .awarded(
                        node,
                        definition,
                        reward,
                        &mut super::selection::Context {
                            content: self
                                .prologue
                                .as_deref()
                                .ok_or(replication::Error::Unsupported)?,
                            vehicles,
                            progression: &request.progression,
                            players: &mut players,
                            population,
                            instances: &mut selection,
                            owner,
                            inventory: Some(next),
                            seconds: self
                                .event_seconds(self.world_ms)
                                .ok_or(replication::Error::Shape)?,
                        },
                    )?;
                if !effects.jobs.is_empty() || !effects.deleted.is_empty() {
                    return Err(replication::Error::Shape);
                }
                calls.extend(effects.calls);
            } else {
                population.refresh_inventory(
                    &players,
                    HOST_SELECTOR as u8,
                    self.persona,
                    old,
                    next,
                )?;
            }
        } else if matches!(
            request.action,
            crate::net::items::story::Action::Choose { .. }
        ) {
            return Err(replication::Error::Unsupported);
        }
        let scene_membership = self.stage_scene_membership(&mut players, &mut participants)?;
        output.records.extend(scene_membership.records);
        output.deleted.extend(scene_membership.deleted);
        let mut sections = split_scenes(
            output.records,
            nfs_world::application::OUTBOUND_FRAME_BITS - 96,
        )?;
        for section in &mut sections {
            section.setup = Some(Setup::RawEscape([0; 3]));
        }
        let named: BTreeSet<u16> = calls.iter().flat_map(|call| call.objects()).collect();
        let mut credit_entries = vec![];
        if credit_deleted.iter().any(|ghost| named.contains(ghost)) {
            let mut section = super::super::returning::empty_section();
            section.deleted = credit_deleted;
            credit_entries = admitted_entries(section, std::mem::take(&mut calls))?;
        } else if !credit_deleted.is_empty() {
            // The participant logic leaves in the datagram of the end calls
            // (E1285 donut ends; the root's `s0 m3` then stays absent, 29/29).
            match sections.first_mut() {
                Some(first) => {
                    let kept = first.deleted.len();
                    first.deleted.extend(&credit_deleted);
                    if !entry_admitted(first, &[]) {
                        first.deleted.truncate(kept);
                        tracing::warn!(
                            producer = "collectible credit",
                            reason = "record section full",
                            deleted = ?credit_deleted,
                            "spot credit deletion split from its record section"
                        );
                        output.deleted.extend(credit_deleted);
                    }
                }
                None => output.deleted.extend(credit_deleted),
            }
        }
        if !output.deleted.is_empty() {
            sections.push(Section {
                float_bits: None,
                flag: false,
                setup: None,
                records: vec![],
                deleted: output.deleted,
            });
        }
        if let Some(record) = synced {
            sections.push(super::super::synced_bools::section(record));
        }
        if credit_entries.len() > MAX_PENDING.saturating_sub(self.outbound.entries.len()) {
            return Err(replication::Error::Bound);
        }
        if sections.len() > MAX_PENDING.saturating_sub(self.outbound.sections.len())
            || output.messages.len() > MAX_PENDING.saturating_sub(self.pending_content.len())
            || calls.len()
                > nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.outbound.rpcs.len())
        {
            return Err(replication::Error::Bound);
        }
        let licensed = self.licensed_after_completion(request, &committed.loaded)?;
        if licensed.len() > MAX_PENDING.saturating_sub(self.story_pending.len()) {
            return Err(replication::Error::Bound);
        }
        self.players = players;
        self.logic_ghosts = logic_ghosts;
        self.intro_modes = modes;
        self.participants = participants;
        self.scene_membership = scene_membership.session;
        self.published_membership = scene_membership.published;
        self.selection = selection;
        self.selection_execution = states;
        self.outbound.extend_sections(sections);
        self.pending_content.extend(output.messages);
        self.outbound.extend_rpcs(calls);
        self.queue_entries(credit_entries);
        self.population = population;
        self.inventory = inventory;
        // An opening sprint starts its successor's authored delay when the
        // host accepts its paid outro. The worker may publish that transition later.
        let generation = committed.loaded.generation();
        self.story_commit_ms = Some((generation, self.world_ms));
        self.persistent = Some(committed.loaded);
        self.distance_committed(&request.action);
        self.unlock_notifications = unlock_notifications;
        self.seen_points = seen_points;
        if let Some((sent, offered)) = collectibles_state {
            self.collectibles_committed(sent, offered);
        }
        if let Some((key, record)) = message_logic {
            self.message_logic_created(request.participant, key, record.id);
        }
        if let Some((id, run, _)) = spot_credit {
            self.spot_credited(id, run);
        }
        self.story_pending.extend(licensed);
        if event_reported
            && let Some(outro_ended_ms) = self.release_event_story(request.participant)
            && let Some(timers) = self.objective_timers.get_mut(&request.participant)
        {
            timers.confirm_result(generation, Self::result_delay_origin(outro_ended_ms));
        }
        Ok(())
    }
}

/// The objective calls of a commit, and the completions' fires that follow
/// them (`progression_call_lists`).
fn progression_calls(
    content: &crate::progression::Content,
    before: &crate::persistent::Loaded,
    after: &crate::persistent::Loaded,
    players: &Players,
    participant: u16,
) -> Result<(Vec<HostRpc>, Vec<HostRpc>), replication::Error> {
    let (mut activated, completed, fires) =
        progression_call_lists(content, before, after, players, participant)?;
    activated.extend(completed);
    Ok((activated, fires))
}

/// Activations, completions and the completions' fires of a commit.
type CallLists = (Vec<HostRpc>, Vec<HostRpc>, Vec<HostRpc>);

/// The objective calls of a commit: activations (method 0), then
/// completions (method 2); then the completions' mission-chapter fires.
fn progression_call_lists(
    content: &crate::progression::Content,
    before: &crate::persistent::Loaded,
    after: &crate::persistent::Loaded,
    players: &Players,
    participant: u16,
) -> Result<CallLists, replication::Error> {
    let old = content
        .catalog
        .restore(before, content.settings)
        .map_err(|_| replication::Error::Shape)?;
    let new = content
        .catalog
        .restore(after, content.settings)
        .map_err(|_| replication::Error::Shape)?;
    let mut activated = vec![];
    let mut completed = vec![];
    let mut fires = vec![];
    for branch in [Branch::Intro, Branch::Main] {
        let blueprint = content
            .construction
            .blueprint(branch)
            .ok_or(replication::Error::Unsupported)?;
        let mut roots=players.objects().iter().filter_map(|(id,o)|match &o.initial {
            replication::Initial::Entity{prefix,fields} if prefix.asset==blueprint.asset() && matches!(fields.first(),Some(entity::Initial::Root{reference,..}) if *reference==participant)=>Some((id,fields)),_=>None
        });
        let (ghost, fields) = roots.next().ok_or(replication::Error::UnknownObject)?;
        if roots.next().is_some() {
            return Err(replication::Error::DuplicateObject);
        }
        for (index, role) in blueprint.roles().iter().enumerate() {
            let Role::Objective { id } = role else {
                continue;
            };
            let old = old
                .branch(branch)
                .objectives()
                .get(id)
                .ok_or(replication::Error::Shape)?;
            let new = new
                .branch(branch)
                .objectives()
                .get(id)
                .ok_or(replication::Error::Shape)?;
            let rpc = fields
                .get(index)
                .and_then(entity::Initial::rpc)
                .ok_or(replication::Error::TypeMismatch)?;
            let call = |method| {
                HostRpc::Query(nfs_world::participants::EntityCall {
                    entity: ghost,
                    selector: rpc.selector,
                    serial: rpc.serial,
                    method,
                })
            };
            if !old.active && new.active && !new.completed {
                activated.push(call(0));
            }
            if !old.completed && new.completed {
                completed.push(call(2));
                // The mission chapter's networked rows of this completion
                // (the objective's debug-print Hide, its result row), on
                // the objective's own root with the completion calls. Only
                // main-progression objectives have rows attached.
                if let Some(rows) = content.completion_fires.get(id) {
                    fires.extend(completion_fires(ghost, rows)?);
                }
            }
        }
    }
    Ok((activated, completed, fires))
}

/// One single-row Fire, without a player, per completion row on the main
/// progression root `ghost`, in installed order, leaving out a video
/// mission's telemetry row: the narrative fires that row, with the
/// participant's player index, at the client's VideoSkipped
/// (`crate::narrative`, the mission's `skip_rows`), which the client sends
/// with its VideoFinished. OBSERVED, official: one telemetry fire per video
/// completion, the player variant (mro-easy 1,887.963 s `[20] player
/// Some(3)` beside `[9] player None`; 5 of 5 in three captures). RAN
/// (round 33c, won-crew-01-fmv): with the row also sent here, `[20]` went
/// out twice (91.000 s from the narrative, 91.050 s with the Hide).
fn completion_fires(
    ghost: u16,
    rows: &[nfs_content::logic_events::CompletionFire],
) -> Result<Vec<HostRpc>, replication::Error> {
    rows.iter()
        .filter(|row| !row.telemetry)
        .map(|row| {
            let fire = nfs_world::logic::Fire {
                events: nfs_world::logic::Events::one(row.ordinal),
                player: None,
                target: nfs_world::logic::EntityRef {
                    ghost,
                    entity: row.bus,
                },
            };
            fire.encode().map_err(|_| replication::Error::Shape)?;
            Ok(HostRpc::Event(fire))
        })
        .collect()
}

/// The world calls of a committed Delay completion that carried invitations:
/// the activation calls, each invitation that commit newly holds, then the
/// completion calls (E1026 flow 9, frames 279,692 / 819,593 ms: `sel 84 m0
/// comp 137`, `sel 106 m2`, `sel 88 m2 comp 141`). An invitation another
/// connection committed first is announced as that winner, as for
/// `ConditionalMessage`; one no commit holds is not announced.
fn invited_completion_calls(
    request: &Request,
    invitations: &[crate::net::items::story::Invitation],
    before: &crate::persistent::Loaded,
    after: &crate::persistent::Loaded,
    players: &Players,
) -> Result<(Vec<HostRpc>, Vec<HostRpc>), replication::Error> {
    let messages = request
        .progression
        .messages
        .as_ref()
        .ok_or(replication::Error::Shape)?;
    if invitations.is_empty() || invitations.len() > crate::net::items::story::MAX_INVITATIONS {
        return Err(replication::Error::Bound);
    }
    let (mut calls, completed, fires) = progression_call_lists(
        &request.progression,
        before,
        after,
        players,
        request.participant,
    )?;
    let held = |loaded: &crate::persistent::Loaded, manager: crate::messages::Manager| {
        nfs_services::messages::rows(loaded.tables(), manager.table())
            .map(|rows| rows.into_iter().map(|r| r.hash).collect::<BTreeSet<_>>())
            .map_err(|_| replication::Error::Shape)
    };
    let predecessor = request
        .action
        .completed_objective()
        .ok_or(replication::Error::Shape)?;
    let mut announced = BTreeSet::new();
    for invitation in invitations {
        let hashes = request
            .progression
            .expiry_invitation_hashes(
                predecessor,
                invitation.objective,
                invitation.manager,
                invitation.hash,
            )
            .ok_or(replication::Error::Shape)?;
        let (old, new) = (
            held(before, invitation.manager)?,
            held(after, invitation.manager)?,
        );
        let added: Vec<u32> = hashes
            .into_iter()
            .filter(|h| !old.contains(h) && new.contains(h))
            .collect();
        if added.len() > 1 {
            return Err(replication::Error::Shape);
        }
        for hash in added {
            if announced.insert((invitation.manager, hash)) {
                calls.push(messages.added(players.objects(), invitation.manager, hash)?);
            }
        }
    }
    calls.extend(completed);
    Ok((calls, fires))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfs_storage::{InventoryRepository, Timestamp};
    use std::sync::Arc;
    #[test]
    fn race_result_job_respects_activation_ownership_backpressure_and_repeats() {
        let (players, owner, mode, active) = crate::prologue::driving::tests::result_fixture();
        let (template, _, _) = super::super::tests::setup();
        let mut content = (**template.prologue.as_ref().unwrap()).clone();
        content.driving = Some((mode.clone(), mode.clone()));
        let mut listener = PlayerListener::new(owner.persona);
        let (_, _, snapshot) = crate::progression::tests::local();
        listener.persistent = Some(Arc::new(
            crate::progression::tests::tables().view(&snapshot).unwrap(),
        ));
        let progression = Arc::new(
            crate::progression::Content::from_json(&crate::progression::tests::combined()).unwrap(),
        );
        listener.progression = Some(progression.clone());
        let mut modes = Modes::from([(
            owner.participant,
            (active.clone(), active, Chapter::FirstDrive),
        )]);
        let filler = Request {
            participant: owner.participant,
            player_index: 0,
            progression,
            action: crate::net::items::story::Action::Complete { objective: 10 },
        };
        let mut pending = VecDeque::from(vec![filler; MAX_PENDING]);
        assert_eq!(
            listener.stage_story_results(&content, &players, &mut modes, &mut pending),
            Err(replication::Error::Bound)
        );
        assert_eq!(
            modes[&owner.participant]
                .0
                .pending_completion(&mode, owner.participant)
                .unwrap(),
            Some(10)
        );
        pending.clear();
        listener.persona += 1;
        assert_eq!(
            listener.stage_story_results(&content, &players, &mut modes, &mut pending),
            Err(replication::Error::UnknownObject)
        );
        listener.persona -= 1;
        assert!(pending.is_empty());
        let mut inactive = content.clone();
        inactive
            .driving
            .as_mut()
            .unwrap()
            .0
            .data
            .completion
            .as_mut()
            .unwrap()
            .objective = 20;
        assert_eq!(
            listener.stage_story_results(&inactive, &players, &mut modes, &mut pending),
            Err(replication::Error::Shape)
        );
        listener
            .stage_story_results(&content, &players, &mut modes, &mut pending)
            .unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].participant, owner.participant);
        assert_eq!(
            pending[0].player_index,
            u32::from(
                players
                    .runtime_index(owner.connection, owner.persona, owner.participant)
                    .unwrap()
            )
        );
        assert!(matches!(
            pending[0].action,
            crate::net::items::story::Action::Complete { objective: 10 }
        ));
        listener
            .stage_story_results(&content, &players, &mut modes, &mut pending)
            .unwrap();
        assert_eq!(pending.len(), 1);
    }
    #[test]
    fn committed_objectives_publish_in_order_once_and_roll_back_under_pressure() {
        let (template, _, items) = super::super::tests::setup();
        let (players, owner, mode, active) = crate::prologue::driving::tests::result_fixture();
        let participant = owner.participant;
        let mut content = (**template.prologue.as_ref().unwrap()).clone();
        content.driving = Some((mode.clone(), mode));
        let mut listener =
            PlayerListener::new(owner.persona).with_prologue(Some(Arc::new(content)));
        listener.players = players;
        listener
            .intro_modes
            .insert(participant, (active.clone(), active, Chapter::FirstDrive));
        let (repo, account, snapshot) = crate::progression::tests::local();
        let tables = crate::progression::tests::tables();
        let progression = Arc::new(
            crate::progression::Content::from_json(&crate::progression::tests::combined()).unwrap(),
        );
        let loaded = Arc::new(tables.view(&snapshot).unwrap());
        let restored = progression
            .catalog
            .restore(&loaded, progression.settings)
            .unwrap();
        let blueprint_scene = listener.players.objects().scene(7).unwrap();
        for branch in [Branch::Intro, Branch::Main] {
            let creation = progression
                .construction
                .build(
                    branch,
                    restored.branch(branch),
                    participant,
                    blueprint_scene,
                    |_, _| {
                        Some(crate::progression::entities::SceneEndpoint {
                            ghost: blueprint_scene,
                            selector: 1,
                        })
                    },
                )
                .unwrap();
            listener
                .players
                .spawn_entities(vec![creation], progression.construction.content())
                .unwrap();
        }
        listener.persistent = Some(loaded.clone());
        let policy = progression.catalog.story_policy(progression.settings);
        let nfs_services::story::Prepared::Mutation(batch) = policy
            .complete(
                &snapshot,
                snapshot.generation,
                policy.next_operation(&snapshot).unwrap(),
                10,
                vec![],
            )
            .unwrap()
        else {
            panic!()
        };
        repo.apply(account, &batch, Timestamp(5)).unwrap();
        let after = Arc::new(tables.view(&repo.snapshot(account).unwrap()).unwrap());
        let request = Request {
            participant,
            player_index: 0,
            progression,
            action: crate::net::items::story::Action::Complete { objective: 10 },
        };
        let committed = Committed {
            loaded: after.clone(),
            items,
            notifications: vec![],
            reward: None,
        };
        let call = nfs_world::participants::EntityCall {
            entity: blueprint_scene,
            selector: 1,
            serial: nfs_protocol::world::rpc::Serial::new(1).unwrap(),
            method: 0,
        };
        listener
            .outbound
            .resize_rpcs(nfs_world::session::MAX_RPC_QUEUE, HostRpc::Query(call));
        assert_eq!(
            listener.story_committed(&request, committed.clone()),
            Err(replication::Error::Bound)
        );
        assert_eq!(
            listener.persistent.as_ref().unwrap().generation(),
            loaded.generation()
        );
        listener.outbound.rpcs.clear();
        listener
            .story_committed(&request, committed.clone())
            .unwrap();
        assert_eq!(
            listener
                .outbound
                .rpcs
                .iter()
                .map(|r| match r {
                    HostRpc::Query(c) => (c.selector, c.method),
                    HostRpc::GameMode(c) => (c.selector, c.method),
                    _ => panic!(),
                })
                .collect::<Vec<_>>(),
            [(1, 0), (2, 2), (0, 1), (0, 7)]
        );
        listener.outbound.rpcs.clear();
        listener.story_committed(&request, committed).unwrap();
        assert!(listener.outbound.rpcs.is_empty());
        assert_eq!(
            listener.persistent.as_ref().unwrap().generation(),
            after.generation()
        );
    }
}
