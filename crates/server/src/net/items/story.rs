// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::net) enum Action {
    Distance {
        writer: super::distance::Writer,
        cumulative: i32,
    },
    Complete {
        objective: u64,
    },
    /// An event result that both completes its objective and sends its authored
    /// feedback. Announce the newly stored message with the completion calls.
    CompleteWithFeedback {
        objective: u64,
        hash: u32,
        manager: crate::messages::Manager,
    },
    /// A timer Delay objective's completion with the conditional invitations
    /// the session chose at its expiry (`advance_objective_timers`). The
    /// worker commits the completion, then each invitation whose objective
    /// the completion activated, under the same restrictor as
    /// `ConditionalMessage`; both are durable before the one announcement
    /// (E1026 flow 9: activation calls and invitation in one frame).
    CompleteAndInvite {
        objective: u64,
        invitations: Vec<Invitation>,
    },
    /// A two-result objective's race leg (`progression::dual`): the leg's
    /// saved integer becomes `progression::dual::SAVED_LEG` while the
    /// objective is still active, with the rule's "either leg saved"
    /// message (`saved_message`, flat 116 for Build 03) in the same batch
    /// when the account does not hold it yet. The objective's completion is
    /// the session's timer, 1 s after both legs are durable.
    SaveLeg {
        objective: u64,
        integer: u64,
        saved_message: Option<(u32, crate::messages::Manager)>,
    },
    Choose {
        sequence: u16,
        node: u16,
        objective: u64,
        definition: [u8; 16],
    },
    /// A unique phone message joins its manager's table; the world
    /// announces it only after this commit.
    Message {
        hash: u32,
        manager: crate::messages::Manager,
    },
    /// One authored conditional invitation. The worker checks the restrictor
    /// against its latest snapshot, so concurrent sessions cannot send two tiers.
    ConditionalMessage {
        objective: u64,
        hash: u32,
        manager: crate::messages::Manager,
    },
    /// The client reported a stored message's read state.
    MessageRead {
        hash: u32,
        manager: crate::messages::Manager,
        read: bool,
    },
    /// Durable unlock intents whose delays expired together, in their
    /// expiry order, delivered as one job so their announcements share a
    /// world frame (official: one datagram row per level, E1026 flow 9).
    UnlockMessage {
        rows: Vec<(u32, u64)>,
    },
    DynamicMessageRead {
        identity: nfs_services::messages::dynamic::Identity,
        read: bool,
    },
    /// The client accepted a tutorial: its seen value becomes durable.
    Tutorial {
        key: u32,
    },
    /// The host completed an installed collectible spot: its
    /// `CollectiblesTable` row becomes durable, once.
    Collect {
        key: u32,
    },
    /// A free-roam activity's run reported its result: the activity's
    /// `ActivitiesTable` row, its speed-wall row and the run marker commit
    /// once (`crate::activities`, `nfs_services::activities`).
    Activity {
        key: u32,
        run: u64,
        record: crate::activities::Record,
        vehicle: String,
    },
    /// A map marker reported by the owned participant at this scene lifetime.
    PoiSeen {
        endpoint: nfs_world::participants::Endpoint,
        id: u32,
    },
}
impl Action {
    /// The objective completed by this job, if any.
    pub(in crate::net) fn completed_objective(&self) -> Option<u64> {
        match *self {
            Self::Complete { objective }
            | Self::CompleteWithFeedback { objective, .. }
            | Self::CompleteAndInvite { objective, .. } => Some(objective),
            _ => None,
        }
    }
}

/// One authored conditional invitation (power or result plan) chosen by the
/// session for the objective a Delay completion may activate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::net) struct Invitation {
    pub objective: u64,
    pub hash: u32,
    pub manager: crate::messages::Manager,
}
/// At most one per authored direct sender (64) and power or result plan (16 each).
pub(in crate::net) const MAX_INVITATIONS: usize = 64 + 16 + 16;
/// Attempts of one story checkpoint, and the backoff step between them.
const STORY_ATTEMPTS: u32 = 3;
const STORY_BACKOFF: Duration = Duration::from_millis(200);

/// A store failure that a later attempt can clear: a busy or failing write
/// (its reply may have been lost after the commit) or exhausted conflicts.
fn transient(error: Error) -> bool {
    matches!(
        error,
        Error::Inventory(inventory::Error::Store(
            nfs_storage::Error::Busy
                | nfs_storage::Error::Storage
                | nfs_storage::Error::Database(_)
                | nfs_storage::Error::Conflict
        ))
    )
}

#[derive(Clone, Debug)]
pub(in crate::net) struct Request {
    pub participant: u16,
    pub player_index: u32,
    pub progression: Arc<crate::progression::Content>,
    pub action: Action,
}
mod diagnostics;
pub(in crate::net) use diagnostics::PhoneStage;
impl Request {
    /// A timer Delay objective's expiry completion (`advance_objective_timers`
    /// queues `Complete` or `CompleteAndInvite` for a timed objective of the
    /// progression, plain, opener-gated or REP-level-gated). The connection
    /// takes it while Items notifications are still queued or in flight
    /// (`Exchanges::start`): OBSERVED official spike-easy (world time), the
    /// level-10 crossing's nine Items files start at 1,581.509, 1,581.837,
    /// 1,582.138, 1,582.438, 1,582.739, 1,583.038, 1,583.349, 1,583.639 and
    /// 1,583.939 s, and `ThreadStartDelay`'s completion (s253 m2) leaves at
    /// 1,582.541 s in the frame of the fourth file's blocks, 960 ms after
    /// the level call, with five files still to start.
    pub(in crate::net) fn timer_completion(&self) -> bool {
        match self.action {
            Action::Complete { objective }
            | Action::CompleteAndInvite { objective, .. }
            // A timer completion with the member of a fork decided on its
            // `Completed` edge (`counter_fork::at_completion`).
            | Action::CompleteWithFeedback { objective, .. } => self
                .progression
                .timer_definitions()
                .iter()
                .any(|delay| delay.objective == objective),
            _ => false,
        }
    }
}
#[derive(Clone)]
pub(in crate::net) struct Committed {
    pub loaded: Arc<crate::persistent::Loaded>,
    pub items: Arc<nfs_world::items::Collection>,
    pub notifications: Vec<Vec<u8>>,
    pub reward: Option<nfs_services::story::rewards::Receipt>,
}

impl Profile {
    #[cfg(test)]
    pub(in crate::net) async fn story_for_test(
        &self,
        request: &Request,
        now: Timestamp,
    ) -> Result<Committed, String> {
        self.story(request, now)
            .await
            .map_err(|error| format!("{error:?}"))
    }
    /// One story checkpoint, retried after a transient store failure. Every
    /// action re-reads the account and applies only what it still lacks
    /// (exact retries are inert), so a retry after a commit whose reply was
    /// lost pays nothing twice. A failure that persists surfaces unchanged;
    /// each batch is atomic, so the account holds no part of it.
    pub(super) async fn story(
        &self,
        request: &Request,
        now: Timestamp,
    ) -> Result<Committed, Error> {
        let mut attempt = 1;
        loop {
            match self.story_once(request, now).await {
                Err(error) if attempt < STORY_ATTEMPTS && transient(error) => {
                    warn!(attempt, ?error, "story persistence retried");
                    tokio::time::sleep(STORY_BACKOFF * attempt).await;
                    attempt += 1;
                }
                result => return result,
            }
        }
    }
    async fn story_once(&self, request: &Request, now: Timestamp) -> Result<Committed, Error> {
        let service = self.service.clone();
        let account = self.account;
        let request = request.clone();
        patient(async move {
            let permit = service
                .workers
                .clone()
                .acquire_owned()
                .await
                .map_err(|_| Error::Worker)?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                // One connection per account for the job's repository calls
                // (nfs_storage::sqlite::with_pinned_connections).
                nfs_storage::sqlite::with_pinned_connections(move || -> Result<Committed, Error> {
                    let tables = service.persistent.as_deref().ok_or(Error::Worker)?;
                    let initial = inventory::load(
                        service.repository.as_ref(),
                        account,
                        &service.catalog,
                        1,
                        now,
                    )
                    .map_err(Error::Inventory)?;
                    let before = inventory::collection(&initial, service.catalog.bindings())
                        .map_err(Error::Inventory)?;
                    let policy = request
                        .progression
                        .catalog
                        .story_policy(request.progression.settings);
                    let mut reward = None;
                    let snapshot = match request.action {
                        Action::Distance {
                            ref writer,
                            cumulative,
                        } => writer.checkpoint(&service, account, cumulative, now)?,
                        Action::UnlockMessage { ref rows } => {
                            let content =
                                request.progression.messages.as_ref().ok_or(Error::Worker)?;
                            let delivery = content.unlocks.as_ref().ok_or(Error::Worker)?;
                            let notification_policy = content
                                .unlock_policy()
                                .map_err(|_| Error::Worker)?
                                .ok_or(Error::Worker)?;
                            if rows.is_empty() || rows.len() > delivery.notifications.len() {
                                return Err(Error::Worker);
                            }
                            let mut result = None;
                            for &(hash, signal) in rows {
                                let rule = delivery
                                    .notifications
                                    .iter()
                                    .find(|n| n.hash == hash)
                                    .ok_or(Error::Worker)?;
                                let manager = content.manager(rule.manager).ok_or(Error::Worker)?;
                                result = None;
                                for _ in 0..8 {
                                    let snapshot = service
                                        .repository
                                        .snapshot(account)
                                        .map_err(|e| Error::Inventory(e.into()))?;
                                    let pending = notification_policy
                                        .pending(snapshot.tables.get(&crate::persistent::key(
                                            nfs_services::messages::unlocks::TABLE,
                                        )))
                                        .map_err(|e| Error::Inventory(e.into()))?;
                                    let Some(row) = pending
                                        .into_iter()
                                        .find(|r| r.hash == hash && r.signal == signal)
                                    else {
                                        result = Some(snapshot);
                                        break;
                                    };
                                    let bytes = row
                                        .part
                                        .map(|item_data_id| {
                                            nfs_world::messages::CarPartAttachment { item_data_id }
                                                .encode()
                                                .to_vec()
                                        })
                                        .unwrap_or_default();
                                    let batch = nfs_services::messages::unlocks::deliver(
                                        &snapshot,
                                        row,
                                        manager.table(),
                                        delivery.dynamic_capacity,
                                        &bytes,
                                    )
                                    .map_err(|e| Error::Inventory(e.into()))?
                                    .ok_or(Error::Worker)?;
                                    match service.repository.apply(account, &batch, now) {
                                        Ok(_) | Err(nfs_storage::Error::Conflict) => continue,
                                        Err(e) => return Err(Error::Inventory(e.into())),
                                    }
                                }
                                if result.is_none() {
                                    return Err(Error::Inventory(
                                        nfs_storage::Error::Conflict.into(),
                                    ));
                                }
                            }
                            result.ok_or(Error::Inventory(nfs_storage::Error::Conflict.into()))?
                        }
                        Action::DynamicMessageRead { ref identity, read } => {
                            let delivery = request
                                .progression
                                .messages
                                .as_ref()
                                .and_then(|c| c.unlocks.as_ref())
                                .ok_or(Error::Worker)?;
                            let mut result = None;
                            for _ in 0..8 {
                                let snapshot = service
                                    .repository
                                    .snapshot(account)
                                    .map_err(|e| Error::Inventory(e.into()))?;
                                let Some(batch) = nfs_services::messages::dynamic::set_read_owned(
                                    &snapshot,
                                    delivery.dynamic_capacity,
                                    identity,
                                    read,
                                )
                                .map_err(|e| Error::Inventory(e.into()))?
                                else {
                                    result = Some(snapshot);
                                    break;
                                };
                                match service.repository.apply(account, &batch, now) {
                                    Ok(_) | Err(nfs_storage::Error::Conflict) => continue,
                                    Err(e) => return Err(Error::Inventory(e.into())),
                                }
                            }
                            result.ok_or(Error::Inventory(nfs_storage::Error::Conflict.into()))?
                        }
                        Action::Choose {
                            objective,
                            definition,
                            ..
                        } => {
                            let claimed = policy
                                .claim_selection(
                                    service.repository.as_ref(),
                                    account,
                                    objective,
                                    definition,
                                    &service.catalog,
                                    now,
                                )
                                .map_err(Error::Inventory)?;
                            reward = Some(claimed.receipt);
                            let mut result = None;
                            for _ in 0..8 {
                                let snapshot = service
                                    .repository
                                    .snapshot(account)
                                    .map_err(|e| Error::Inventory(e.into()))?;
                                match policy
                                    .select_reward(&snapshot, objective, claimed.receipt)
                                    .map_err(|e| Error::Inventory(e.into()))?
                                {
                                    nfs_services::story::Prepared::Replayed => {
                                        result = Some(snapshot);
                                        break;
                                    }
                                    nfs_services::story::Prepared::Mutation(batch) => {
                                        match service.repository.apply(account, &batch, now) {
                                            Ok(_) | Err(nfs_storage::Error::Conflict) => continue,
                                            Err(e) => return Err(Error::Inventory(e.into())),
                                        }
                                    }
                                }
                            }
                            result.ok_or(Error::Inventory(nfs_storage::Error::Conflict.into()))?
                        }
                        Action::Message { hash, manager }
                        | Action::ConditionalMessage { hash, manager, .. }
                        | Action::MessageRead { hash, manager, .. } => {
                            let mut result = None;
                            for _ in 0..8 {
                                let snapshot = service
                                    .repository
                                    .snapshot(account)
                                    .map_err(|e| Error::Inventory(e.into()))?;
                                let table = manager.table();
                                let prepared =
                                    if let Action::ConditionalMessage { objective, .. } =
                                        request.action
                                    {
                                        let content = request
                                            .progression
                                            .messages
                                            .as_ref()
                                            .ok_or(Error::Worker)?;
                                        let hashes = content
                                            .conditional_hashes(objective, manager)
                                            .filter(|hashes| hashes.contains(&hash))
                                            .ok_or(Error::Worker)?;
                                        let prepared = nfs_services::messages::append_exclusive(
                                            &snapshot, table, hash, &hashes,
                                        )
                                        .map_err(|e| Error::Inventory(e.into()))?;
                                        if prepared.is_some()
                                            && !policy
                                                .objective(&snapshot, objective)
                                                .map_err(|e| Error::Inventory(e.into()))?
                                                .active
                                        {
                                            return Err(Error::Worker);
                                        }
                                        Ok(prepared)
                                    } else if let Action::MessageRead { read, .. } = request.action
                                    {
                                        nfs_services::messages::set_read(
                                            &snapshot, table, hash, read,
                                        )
                                    } else {
                                        nfs_services::messages::append(&snapshot, table, hash)
                                    }
                                    .map_err(|e| Error::Inventory(e.into()))?;
                                let Some(batch) = prepared else {
                                    result = Some(snapshot);
                                    break;
                                };
                                match service.repository.apply(account, &batch, now) {
                                    Ok(_) | Err(nfs_storage::Error::Conflict) => continue,
                                    Err(e) => return Err(Error::Inventory(e.into())),
                                }
                            }
                            result.ok_or(Error::Inventory(nfs_storage::Error::Conflict.into()))?
                        }
                        Action::Collect { key } => {
                            // Only an installed spot's key: a request names
                            // nothing the content does not author.
                            let spot = request
                                .progression
                                .collectibles
                                .as_ref()
                                .and_then(|c| c.spot(key))
                                .ok_or(Error::Worker)?;
                            // A donor car's part and message commit with its row.
                            let reward = nfs_services::collectibles::Reward {
                                item: spot.reward.map(|r| r.item),
                                message: spot.reward.map(|r| r.message),
                            };
                            let mut result = None;
                            for _ in 0..8 {
                                let snapshot = service
                                    .repository
                                    .snapshot(account)
                                    .map_err(|e| Error::Inventory(e.into()))?;
                                let Some(batch) = nfs_services::collectibles::collect(
                                    &snapshot,
                                    &service.catalog,
                                    key,
                                    reward,
                                )
                                .map_err(Error::Inventory)?
                                else {
                                    result = Some(snapshot);
                                    break;
                                };
                                match service.repository.apply(account, &batch, now) {
                                    Ok(_) | Err(nfs_storage::Error::Conflict) => continue,
                                    Err(e) => return Err(Error::Inventory(e.into())),
                                }
                            }
                            result.ok_or(Error::Inventory(nfs_storage::Error::Conflict.into()))?
                        }
                        Action::Activity {
                            key,
                            run,
                            record,
                            ref vehicle,
                        } => {
                            // Only an installed activity's key, with its own
                            // family's record and speed-wall event.
                            let activity = request
                                .progression
                                .activities
                                .as_ref()
                                .and_then(|c| c.activity(key))
                                .ok_or(Error::Worker)?;
                            let record = match (activity.family, record) {
                                (
                                    nfs_content::events::activities::Family::SpeedRun,
                                    crate::activities::Record::SpeedRun { time_ms },
                                ) => nfs_services::activities::Record::SpeedRun {
                                    time_ms,
                                    rep: activity.event_rep,
                                    vehicle: vehicle.clone(),
                                },
                                (
                                    nfs_content::events::activities::Family::DriftCorner,
                                    crate::activities::Record::DriftCorner { score },
                                ) => nfs_services::activities::Record::DriftCorner {
                                    score,
                                    // E1288: REP 500 on every official
                                    // drift-corner row, the outro's event REP.
                                    rep: activity.event_rep,
                                    vehicle: vehicle.clone(),
                                },
                                _ => return Err(Error::Worker),
                            };
                            let completion = nfs_services::activities::Completion {
                                activity: key,
                                speedwall: nfs_content::events::record_id(&activity.event),
                                run,
                                record,
                            };
                            // Legacy drift-corner rows join the Score-and-REP
                            // table before a corner adds to its wall.
                            service.normalize_walls(account, now);
                            let mut result = None;
                            for _ in 0..8 {
                                let snapshot = service
                                    .repository
                                    .snapshot(account)
                                    .map_err(|e| Error::Inventory(e.into()))?;
                                let Some(batch) =
                                    nfs_services::activities::complete(&snapshot, &completion)
                                        .map_err(|e| Error::Inventory(e.into()))?
                                else {
                                    result = Some(snapshot);
                                    break;
                                };
                                match service.repository.apply(account, &batch, now) {
                                    Ok(_) | Err(nfs_storage::Error::Conflict) => continue,
                                    Err(e) => return Err(Error::Inventory(e.into())),
                                }
                            }
                            result.ok_or(Error::Inventory(nfs_storage::Error::Conflict.into()))?
                        }
                        Action::Tutorial { key } | Action::PoiSeen { id: key, .. } => {
                            let mut result = None;
                            for _ in 0..8 {
                                let snapshot = service
                                    .repository
                                    .snapshot(account)
                                    .map_err(|e| Error::Inventory(e.into()))?;
                                let prepared = if matches!(request.action, Action::PoiSeen { .. }) {
                                    nfs_services::map_points::mark(&snapshot, key)
                                } else {
                                    nfs_services::tutorials::mark(&snapshot, key)
                                };
                                let Some(batch) =
                                    prepared.map_err(|e| Error::Inventory(e.into()))?
                                else {
                                    result = Some(snapshot);
                                    break;
                                };
                                match service.repository.apply(account, &batch, now) {
                                    Ok(_) | Err(nfs_storage::Error::Conflict) => continue,
                                    Err(e) => return Err(Error::Inventory(e.into())),
                                }
                            }
                            result.ok_or(Error::Inventory(nfs_storage::Error::Conflict.into()))?
                        }
                        Action::Complete { objective }
                        | Action::CompleteWithFeedback { objective, .. } => {
                            commit_completion(&service, account, &policy, &request, objective, now)?
                        }
                        Action::SaveLeg {
                            objective,
                            integer,
                            saved_message,
                        } => commit_leg(
                            &service,
                            account,
                            &policy,
                            &request.progression,
                            (objective, integer),
                            saved_message,
                            now,
                        )?,
                        Action::CompleteAndInvite {
                            objective,
                            ref invitations,
                        } => {
                            // Every invitation is checked against the authored
                            // plans before the first write: a malformed request
                            // writes nothing.
                            let content =
                                request.progression.messages.as_ref().ok_or(Error::Worker)?;
                            if invitations.is_empty() || invitations.len() > MAX_INVITATIONS {
                                return Err(Error::Worker);
                            }
                            let groups = invitations
                                .iter()
                                .map(|invitation| {
                                    content
                                        .delay_invitation_hashes(
                                            &request.progression.catalog,
                                            objective,
                                            invitation.objective,
                                            invitation.manager,
                                            invitation.hash,
                                        )
                                        .or_else(|| {
                                            request.progression.guarded_delay_hashes(
                                                objective,
                                                invitation.objective,
                                                invitation.manager,
                                                invitation.hash,
                                            )
                                        })
                                        .map(|hashes| (*invitation, hashes))
                                        .ok_or(Error::Worker)
                                })
                                .collect::<Result<Vec<_>, _>>()?;
                            let completed = commit_completion(
                                &service, account, &policy, &request, objective, now,
                            )?;
                            invite_after_completion(
                                &service, account, &policy, &groups, completed, now,
                            )?
                        }
                    };
                    let loaded = Arc::new(
                        tables
                            .view(&snapshot)
                            .map_err(|e| Error::Inventory(e.into()))?,
                    );
                    let items = Arc::new(
                        inventory::collection(&snapshot, service.catalog.bindings())
                            .map_err(Error::Inventory)?,
                    );
                    // A story award must deliver its complete item tree before the
                    // sequence callback. The connection cannot acknowledge a subset.
                    let (notifications, unannounced) = award_notifications(
                        request.player_index,
                        &before,
                        &items,
                        service.catalog.bindings(),
                    )
                    .map_err(|e| Error::Inventory(e.into()))?;
                    if unannounced != 0 {
                        return Err(Error::Worker);
                    }
                    Ok(Committed {
                        loaded,
                        items,
                        notifications,
                        reward,
                    })
                })
            })
            .await
            .map_err(|_| Error::Worker)?
        })
        .await
        .map_err(|_| Error::Deadline)?
    }
}

/// Blocking. Apply only the missing pieces of the result. A previously
/// completed objective may still lack its independently authored feedback.
fn commit_completion(
    service: &super::Service,
    account: AccountId,
    policy: &nfs_services::story::Policy<'_>,
    request: &Request,
    objective: u64,
    now: Timestamp,
) -> Result<nfs_storage::Snapshot, Error> {
    for _ in 0..8 {
        let snapshot = service
            .repository
            .snapshot(account)
            .map_err(|e| Error::Inventory(e.into()))?;
        let completion =
            completion_batch(service, policy, &request.progression, &snapshot, objective)?;
        let feedback = if let Action::CompleteWithFeedback { hash, manager, .. } = request.action {
            let messages = request.progression.messages.as_ref().ok_or(Error::Worker)?;
            if messages.catalog.by_hash(hash).is_none() {
                return Err(Error::Worker);
            }
            nfs_services::messages::append(&snapshot, manager.table(), hash)
                .map_err(|e| Error::Inventory(e.into()))?
        } else {
            None
        };
        let batch = match (completion, feedback) {
            (Some(mut completion), Some(feedback)) => {
                completion.ops.extend(feedback.ops);
                completion
            }
            (Some(batch), None) | (None, Some(batch)) => batch,
            (None, None) => return Ok(snapshot),
        };
        match service.repository.apply(account, &batch, now) {
            Ok(_) | Err(nfs_storage::Error::Conflict) => continue,
            Err(e) => return Err(Error::Inventory(e.into())),
        }
    }
    Err(Error::Inventory(nfs_storage::Error::Conflict.into()))
}

/// Blocking. Save a two-result objective's race leg, and the rule's "either
/// leg saved" message, in one batch keyed by the leg's own namespace
/// (`nfs_services::batch_ids::STORY_VALUES`; the message alone, when the leg
/// is already saved, under its own). Only a leg and message of an attached
/// rule; nothing is written once the objective is no longer active (the gate
/// closed while the job waited).
fn commit_leg(
    service: &super::Service,
    account: AccountId,
    policy: &nfs_services::story::Policy<'_>,
    progression: &crate::progression::Content,
    (objective, integer): (u64, u64),
    saved_message: Option<(u32, crate::messages::Manager)>,
    now: Timestamp,
) -> Result<nfs_storage::Snapshot, Error> {
    let rule = progression
        .dual_results
        .iter()
        .find(|r| r.objective == objective && r.legs.iter().any(|l| l.integer == integer))
        .ok_or(Error::Worker)?;
    if let Some((hash, manager)) = saved_message {
        let messages = progression.messages.as_ref().ok_or(Error::Worker)?;
        if rule.saved_message.0 != hash || messages.manager(rule.saved_message.1) != Some(manager) {
            return Err(Error::Worker);
        }
    }
    for _ in 0..8 {
        let snapshot = service
            .repository
            .snapshot(account)
            .map_err(|e| Error::Inventory(e.into()))?;
        if !policy
            .objective(&snapshot, objective)
            .map_err(|e| Error::Inventory(e.into()))?
            .active
        {
            return Ok(snapshot);
        }
        let leg = nfs_services::story::values::save(
            &snapshot,
            integer,
            crate::progression::dual::SAVED_LEG,
        )
        .map_err(|e| Error::Inventory(e.into()))?;
        let message = match saved_message {
            Some((hash, manager)) => {
                nfs_services::messages::append(&snapshot, manager.table(), hash)
                    .map_err(|e| Error::Inventory(e.into()))?
            }
            None => None,
        };
        let batch = match (leg, message) {
            (Some(mut leg), Some(message)) => {
                leg.ops.extend(message.ops);
                leg
            }
            (Some(batch), None) | (None, Some(batch)) => batch,
            (None, None) => return Ok(snapshot),
        };
        match service.repository.apply(account, &batch, now) {
            Ok(_) | Err(nfs_storage::Error::Conflict) => continue,
            Err(e) => return Err(Error::Inventory(e.into())),
        }
    }
    Err(Error::Inventory(nfs_storage::Error::Conflict.into()))
}

fn completion_batch(
    service: &super::Service,
    policy: &nfs_services::story::Policy<'_>,
    progression: &crate::progression::Content,
    snapshot: &nfs_storage::Snapshot,
    objective: u64,
) -> Result<Option<nfs_storage::Batch>, Error> {
    // A saved ledger written for another objective set refuses this
    // completion's ledger write; the session continues on the unchanged
    // account (E1288 story-save 5.3.3).
    if !policy.ledger_matches(snapshot) {
        warn!(
            producer = "story completion",
            reason = "ledger mismatch",
            objective,
            objectives = progression.catalog.objective_count(),
            "story completion not recorded; the saved ledger does not match the catalog"
        );
        return Ok(None);
    }
    // Keep the intro summary/ledger consistency gate even when the
    // requested objective belongs to main story.
    policy
        .inspect(snapshot)
        .map_err(|e| Error::Inventory(e.into()))?;
    let state = policy
        .objective(snapshot, objective)
        .map_err(|e| Error::Inventory(e.into()))?;
    if state.completed {
        return Ok(None);
    }
    let operation = policy
        .next_operation(snapshot)
        .map_err(|e| Error::Inventory(e.into()))?;
    let effects = story_grants(service, snapshot, objective, &state)?;
    let prepared = policy
        .complete(snapshot, snapshot.generation, operation, objective, effects)
        .map_err(|e| Error::Inventory(e.into()))?;
    let nfs_services::story::Prepared::Mutation(batch) = prepared else {
        return Err(Error::Worker);
    };
    Ok(Some(batch))
}

/// Blocking. After a Delay completion is durable, append each session-chosen
/// invitation whose objective that completion left active, under its plan's
/// restrictor (`append_exclusive`: one tier per plan, whichever session
/// commits first). The returned snapshot is the latest durable one read, so
/// the single announcement carries the completion and every invitation that
/// committed.
///
/// An invitation whose objective is not active after the completion is
/// skipped, not an error: the session chose it before the activation was
/// known. A write that fails after the completion keeps the completion
/// (durable, announced) and leaves the invitation to the session's own
/// `ConditionalMessage` path on the next generation; the warning names it.
fn invite_after_completion(
    service: &super::Service,
    account: AccountId,
    policy: &nfs_services::story::Policy<'_>,
    groups: &[(Invitation, Vec<u32>)],
    completed: nfs_storage::Snapshot,
    now: Timestamp,
) -> Result<nfs_storage::Snapshot, Error> {
    let mut latest = completed;
    for (invitation, hashes) in groups {
        let mut outcome = Err(nfs_storage::Error::Conflict);
        for _ in 0..8 {
            let snapshot = match service.repository.snapshot(account) {
                Ok(snapshot) => snapshot,
                Err(error) => {
                    outcome = Err(error);
                    break;
                }
            };
            let prepared = policy
                .objective(&snapshot, invitation.objective)
                .and_then(|state| {
                    if state.active {
                        nfs_services::messages::append_exclusive(
                            &snapshot,
                            invitation.manager.table(),
                            invitation.hash,
                            hashes,
                        )
                    } else {
                        Ok(None)
                    }
                });
            match prepared {
                Ok(None) => {
                    outcome = Ok(snapshot);
                    break;
                }
                Ok(Some(batch)) => match service.repository.apply(account, &batch, now) {
                    Ok(_) | Err(nfs_storage::Error::Conflict) => continue,
                    Err(error) => {
                        outcome = Err(error);
                        break;
                    }
                },
                Err(error) => {
                    warn!(
                        producer = "delay invitation",
                        objective = invitation.objective,
                        hash = invitation.hash,
                        ?error,
                        "invitation not prepared after the delay completion; left to its own send"
                    );
                    outcome = Ok(snapshot);
                    break;
                }
            }
        }
        match outcome {
            Ok(snapshot) => latest = snapshot,
            Err(error) => {
                warn!(
                    producer = "delay invitation",
                    objective = invitation.objective,
                    hash = invitation.hash,
                    ?error,
                    "invitation not written after the delay completion; left to its own send"
                );
                return Ok(service.repository.snapshot(account).unwrap_or(latest));
            }
        }
    }
    Ok(latest)
}

/// The story parts `objective`'s completion offers, with their unlock-message
/// intent, for the completion's own transaction (E1288 story rewards). The
/// chapter grant is `CompareBool(Completed).OnTrue -> PerformTransaction`
/// (installed build01–build07); officially each grant is one ownerless
/// PURCHASABLE record and its `unlockmessage` follows 6.6–6.7 s later (E1026
/// flow 9 269.891/276.593 s, 809.698/816.293 s, 1,677.601/1,684.296 s). A
/// completion whose ledger already claimed a reward, or that predates the
/// ledger, grants nothing here; login reconciliation owns those.
fn story_grants(
    service: &super::Service,
    snapshot: &nfs_storage::Snapshot,
    objective: u64,
    state: &nfs_services::story::Milestone,
) -> Result<Vec<nfs_storage::Op>, Error> {
    let Some(unlocks) = service.offers.as_ref().and_then(|o| o.item_unlocks()) else {
        return Ok(vec![]);
    };
    if state.reward_claimed || state.existing {
        return Ok(vec![]);
    }
    let grants = unlocks
        .story_operations(snapshot, &service.catalog, objective)
        .map_err(Error::Inventory)?;
    let mut effects = grants.clone();
    if let Some(notifications) = service.unlock_notifications.as_deref()
        && !grants.is_empty()
    {
        effects.extend(
            notifications
                .operations(
                    snapshot,
                    &service.catalog,
                    &nfs_storage::Batch {
                        // A planning batch only; the completion's own
                        // operation key commits it.
                        id: 1,
                        expected_generation: snapshot.generation,
                        ops: grants,
                    },
                )
                .map_err(Error::Inventory)?,
        );
    }
    Ok(effects)
}

/// What a server start did with an account whose intro is unfinished. The
/// prologue has no playable checkpoint after its opening, and its first
/// durable completion happens as the first drive starts, so an interrupted
/// session would otherwise come back to the ordinary garage.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Resume {
    /// Not started, already finished, or nothing safe to change.
    Unchanged,
    /// Interrupted before any car was owned: the intro starts again from its
    /// first objective. Nothing had been granted, so nothing is taken back.
    Restarted,
    /// Interrupted after a car was owned (the starter choice is a claimed
    /// reward and cannot be offered twice): the intro is completed without
    /// rewards, keeping the car and opening the career.
    Finished,
    /// No car and an unfinished intro that this session cannot run.
    Stranded,
}
impl Resume {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unchanged => "unchanged",
            Self::Restarted => "restarted",
            Self::Finished => "finished",
            Self::Stranded => "stranded",
        }
    }
}

/// `start` is the prologue's first objective when this session can run it.
fn resume_plan(
    view: &nfs_services::story::View,
    owns_car: bool,
    start: Option<u64>,
) -> (Resume, Option<nfs_services::story::Checkpoint>) {
    use nfs_services::story::Checkpoint;
    let total = view.milestones.len();
    if view.position == total {
        return (Resume::Unchanged, None);
    }
    if owns_car {
        return if view.position == 0 {
            (Resume::Unchanged, None)
        } else {
            (Resume::Finished, Some(Checkpoint::AfterIntro))
        };
    }
    match (start, view.milestones.first()) {
        (Some(start), Some(first)) if start == first.id => {
            if view.position == 0 {
                (Resume::Unchanged, None)
            } else {
                (Resume::Restarted, Some(Checkpoint::Objective(start)))
            }
        }
        _ => (Resume::Stranded, None),
    }
}

/// Blocking. One retry-safe story checkpoint batch at most; the account must
/// not be in use by a session.
pub(in crate::net) fn resume_intro(
    repository: &dyn InventoryRepository,
    account: AccountId,
    policy: &nfs_services::story::Policy<'_>,
    owns_car: impl Fn(&nfs_storage::Snapshot) -> bool,
    start: Option<u64>,
    now: Timestamp,
) -> Result<Resume, nfs_storage::Error> {
    for _ in 0..8 {
        let snapshot = repository.snapshot(account)?;
        let view = policy.inspect(&snapshot)?;
        let (resume, target) = resume_plan(&view, owns_car(&snapshot), start);
        let Some(target) = target else {
            return Ok(resume);
        };
        let operation = policy.next_operation(&snapshot)?;
        match policy.jump(&snapshot, snapshot.generation, operation, target)? {
            nfs_services::story::Prepared::Replayed => return Ok(resume),
            nfs_services::story::Prepared::Mutation(batch) => {
                match repository.apply(account, &batch, now) {
                    Ok(_) => return Ok(resume),
                    Err(nfs_storage::Error::Conflict) => continue,
                    Err(e) => return Err(e),
                }
            }
        }
    }
    Err(nfs_storage::Error::Conflict)
}

impl Profile {
    /// Run once at server start, before any listener accepts a session.
    pub async fn resume_intro(
        &self,
        progression: Arc<crate::progression::Content>,
        start: Option<u64>,
        now: Timestamp,
    ) -> Result<Resume, crate::Failure> {
        let service = self.service.clone();
        let account = self.account;
        tokio::task::spawn_blocking(move || {
            // Each step names its failure: the start continues unchanged on
            // any of them, so the log is the only place the cause survives.
            let tables = service.persistent.as_ref().ok_or_else(|| {
                tracing::warn!("intro resume check needs persistent tables; none configured");
                crate::Failure::ProfileConfig
            })?;
            let snapshot = inventory::load(
                service.repository.as_ref(),
                account,
                &service.catalog,
                1,
                now,
            )
            .map_err(|error| {
                tracing::warn!(?error, "intro resume check could not load the inventory");
                crate::Failure::ProfileConfig
            })?;
            tables
                .ensure_loaded(service.repository.as_ref(), account, snapshot, now)
                .map_err(|error| {
                    tracing::warn!(?error, "intro resume check could not load the tables");
                    crate::Failure::ProfileConfig
                })?;
            let bindings = service.catalog.bindings();
            let owns_car = |snapshot: &nfs_storage::Snapshot| {
                snapshot.items.values().any(|item| {
                    bindings.class(&item.definition.0).is_ok_and(|class| {
                        class == nfs_world::items::DefinitionClass::RaceVehicleItemData
                    })
                })
            };
            resume_intro(
                service.repository.as_ref(),
                account,
                &progression.catalog.story_policy(progression.settings),
                owns_car,
                start,
                now,
            )
            .map_err(|error| {
                tracing::warn!(?error, "intro resume check could not settle the story");
                crate::Failure::ProfileConfig
            })
        })
        .await
        .map_err(|_| crate::Failure::Output)?
    }
}

#[cfg(test)]
pub(in crate::net) mod tests {
    use super::*;
    /// One claimable starter car, definition `[9; 16]`.
    fn car_catalog() -> Arc<InventoryCatalog> {
        use nfs_world::items::{
            Definition, DefinitionClass, DefinitionFlags, Derived, Layout, OwnershipLevel,
        };
        Arc::new(
            InventoryCatalog::new(
                [(
                    [9; 16],
                    Definition {
                        class: DefinitionClass::RaceVehicleItemData,
                        buy_price: 100,
                        sell_price: 50,
                        quantity: u32::MAX,
                        ownership_level: OwnershipLevel::Claimable,
                        flags: DefinitionFlags {
                            uses_scope: true,
                            ..Default::default()
                        },
                        sub_items: vec![],
                        additional_items: vec![],
                        default_derived: Some(
                            Derived::decode(Layout::RaceVehicle, &[0; 68]).unwrap(),
                        ),
                    },
                )],
                vec![],
            )
            .unwrap(),
        )
    }
    fn progression() -> Arc<crate::progression::Content> {
        Arc::new(
            crate::progression::Content::from_json(&crate::progression::tests::combined()).unwrap(),
        )
    }
    #[tokio::test]
    async fn selection_worker_grants_selects_and_completes_before_acknowledgement() {
        let (repository, account, _) = crate::progression::tests::local();
        let repository = Arc::new(repository);
        let catalog = car_catalog();
        let service = Service::new(repository.clone(), catalog)
            .with_persistent(Arc::new(crate::progression::tests::tables()));
        let request = Request {
            participant: 19,
            player_index: 4,
            progression: Arc::new(
                crate::progression::Content::from_json(&crate::progression::tests::combined())
                    .unwrap(),
            ),
            action: Action::Choose {
                sequence: 50,
                node: 7,
                objective: 10,
                definition: [9; 16],
            },
        };
        let committed = service
            .bind(account)
            .story(&request, Timestamp(8))
            .await
            .unwrap();
        let reward = committed.reward.unwrap();
        assert_eq!(committed.loaded.garage()[0], Some(reward.item.get()));
        assert_eq!(
            committed.items.items[&reward.item.get()].definition,
            [9; 16]
        );
        assert!(!committed.notifications.is_empty());
        let saved = repository.snapshot(account).unwrap();
        assert!(
            request
                .progression
                .catalog
                .story_policy(request.progression.settings)
                .inspect(&saved)
                .unwrap()
                .milestones[0]
                .completed
        );
        let retry = service
            .bind(account)
            .story(&request, Timestamp(9))
            .await
            .unwrap();
        assert_eq!(retry.reward, Some(reward));
        assert!(retry.notifications.is_empty());
        assert_eq!(repository.snapshot(account).unwrap(), saved);
    }
    // Spec: LCH-DIA-007
    #[tokio::test]
    async fn executes_lch_dia_007() {
        let repository = Arc::new(nfs_storage::MemoryRepository::default());
        let account = nfs_storage::AccountId::from_owned_config([43; 16]).unwrap();
        let catalog = Arc::new(InventoryCatalog::new([], vec![]).unwrap());
        // The installed StaticMessage columns (layer9 #77: Asset, Read).
        let mut tables = crate::persistent::tests::content();
        let message = tables["tables"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|t| t["name"] == "StaticMessage")
            .unwrap();
        message["columns"] = serde_json::json!([
            {"name":"Asset","key":crate::persistent::key("Asset"),"value_type":"int","default":"0"},
            {"name":"Read","key":crate::persistent::key("Read"),"value_type":"int","default":"0"}
        ]);
        let tables = Arc::new(crate::persistent::Catalog::from_json(&tables).unwrap());
        repository.open(account).unwrap();
        repository
            .apply(
                account,
                &nfs_storage::Batch {
                    id: 1,
                    expected_generation: 0,
                    ops: vec![nfs_storage::Op::SetGarage(Default::default())],
                },
                Timestamp(1),
            )
            .unwrap();
        let (before, _) = tables
            .ensure_loaded(
                repository.as_ref(),
                account,
                repository.snapshot(account).unwrap(),
                Timestamp(2),
            )
            .unwrap();
        let service = Service::new(repository.clone(), catalog).with_persistent(tables);
        let profile = service.bind(account);
        let request = Request {
            participant: 19,
            player_index: 4,
            progression: progression(),
            action: Action::Message {
                hash: 1_422_063_331,
                manager: crate::messages::Manager::Normal,
            },
        };
        let rows = |loaded: &crate::persistent::Loaded| {
            nfs_services::messages::rows(loaded.tables(), nfs_services::messages::STATIC).unwrap()
        };
        let committed = profile.story(&request, Timestamp(9)).await.unwrap();
        assert!(committed.loaded.generation() > before.generation);
        assert_eq!(
            rows(&committed.loaded),
            [nfs_services::messages::Row {
                index: 0,
                hash: 1_422_063_331,
                read: false
            }]
        );
        let saved = repository.snapshot(account).unwrap();
        let repeated = profile.story(&request, Timestamp(10)).await.unwrap();
        assert_eq!(repository.snapshot(account).unwrap(), saved);
        assert_eq!(rows(&repeated.loaded).len(), 1);
        let read = Request {
            action: Action::MessageRead {
                hash: 1_422_063_331,
                manager: crate::messages::Manager::Normal,
                read: true,
            },
            ..request.clone()
        };
        let marked = profile.story(&read, Timestamp(11)).await.unwrap();
        assert!(rows(&marked.loaded)[0].read);
        let output = crate::diagnostics::testing::capture(|| {
            request.trace_phone(PhoneStage::Eligible, None, None);
            request.trace_phone(PhoneStage::Queued, Some(1), None);
            request.trace_phone(PhoneStage::Persisted, Some(1), Some(&committed.loaded));
            read.trace_phone(PhoneStage::Persisted, Some(1), Some(&marked.loaded));
        });
        let events = crate::diagnostics::testing::records(&output, "story.phone");
        assert_eq!(events.len(), 4);
        for (rec, stage) in events
            .iter()
            .zip(["eligible", "queued", "persisted", "persisted"])
        {
            assert_eq!(rec["fields"]["stage"], stage);
            assert_eq!(rec["fields"]["message_hash"], 1_422_063_331);
        }
        assert_eq!(events[2]["fields"]["stored_after"], "unread");
        assert_eq!(events[3]["fields"]["stored_after"], "read");
        assert_eq!(events[3]["fields"]["requested_read"], true);
        let saved = repository.snapshot(account).unwrap();
        profile.story(&read, Timestamp(12)).await.unwrap();
        assert_eq!(repository.snapshot(account).unwrap(), saved);
        let unread = Request {
            action: Action::MessageRead {
                hash: 1_422_063_331,
                manager: crate::messages::Manager::Normal,
                read: false,
            },
            ..request.clone()
        };
        let changed = profile.story(&unread, Timestamp(13)).await.unwrap();
        assert!(!rows(&changed.loaded)[0].read);
        let saved = repository.snapshot(account).unwrap();
        // A rebound worker reads durable state; duplicates and an unknown row
        // on the other manager cannot mark this message or invent a new one.
        let rebound = service.bind(account);
        rebound.story(&unread, Timestamp(14)).await.unwrap();
        let other = Request {
            action: Action::MessageRead {
                hash: 1_422_063_331,
                manager: crate::messages::Manager::Underground,
                read: true,
            },
            ..request
        };
        rebound.story(&other, Timestamp(15)).await.unwrap();
        assert_eq!(repository.snapshot(account).unwrap(), saved);
    }
    #[tokio::test]
    async fn completion_uses_the_account_worker_and_exact_retries_are_inert() {
        let (repository, account, before) = crate::progression::tests::local();
        let repository = Arc::new(repository);
        let catalog = Arc::new(InventoryCatalog::new([], vec![]).unwrap());
        let service = Service::new(repository.clone(), catalog)
            .with_persistent(Arc::new(crate::progression::tests::tables()));
        let profile = service.bind(account);
        let request = Request {
            participant: 19,
            player_index: 4,
            progression: Arc::new(
                crate::progression::Content::from_json(&crate::progression::tests::combined())
                    .unwrap(),
            ),
            action: Action::Complete { objective: 10 },
        };
        let committed = profile.story(&request, Timestamp(9)).await.unwrap();
        assert!(committed.notifications.is_empty());
        assert!(committed.loaded.generation() > before.generation);
        let saved = repository.snapshot(account).unwrap();
        let repeated = profile.story(&request, Timestamp(10)).await.unwrap();
        assert_eq!(saved, repository.snapshot(account).unwrap());
        assert_eq!(repeated.loaded.generation(), committed.loaded.generation());
        // A later objective is its own durable operation. Retrying the earlier
        // result after advancing must neither rewind progress nor pay twice.
        let next = Request {
            action: Action::Complete { objective: 20 },
            ..request.clone()
        };
        let later = profile.story(&next, Timestamp(11)).await.unwrap();
        assert!(later.loaded.generation() > committed.loaded.generation());
        let saved = repository.snapshot(account).unwrap();
        let rebound = service.bind(account);
        rebound.story(&request, Timestamp(12)).await.unwrap();
        rebound.story(&next, Timestamp(13)).await.unwrap();
        assert_eq!(repository.snapshot(account).unwrap(), saved);
    }

    /// Objective 30 offers the story part `[7; 16]` (ItemData id 0x700d755b).
    fn story_service(
        repository: Arc<nfs_storage::MemoryRepository>,
    ) -> (Service, Arc<InventoryCatalog>) {
        use nfs_world::items::{Definition, DefinitionClass, DefinitionFlags, Derived};
        let catalog = Arc::new(
            InventoryCatalog::new(
                [(
                    [7; 16],
                    Definition {
                        class: DefinitionClass::CylinderHeadsItemData,
                        buy_price: 1200,
                        sell_price: 780,
                        quantity: 1,
                        ownership_level: nfs_world::items::OwnershipLevel::Claimable,
                        flags: DefinitionFlags {
                            requires_owner: true,
                            ..Default::default()
                        },
                        sub_items: vec![],
                        additional_items: vec![],
                        default_derived: Some(Derived::Empty),
                    },
                )],
                vec![],
            )
            .unwrap(),
        );
        let unlocks = nfs_services::item_unlocks::Policy::new(&catalog, [])
            .unwrap()
            .with_story(&catalog, [(30, [7; 16])])
            .unwrap();
        let offers = nfs_services::purchase::Offers::new([[7; 16]])
            .unwrap()
            .with_vehicle_scopes(&catalog, [])
            .unwrap()
            .with_part_policy(&catalog, [], [([7; 16], 0)])
            .unwrap()
            .with_item_unlocks(unlocks)
            .unwrap();
        (
            Service::new(repository, catalog.clone())
                .with_persistent(Arc::new(crate::progression::tests::tables()))
                .with_purchase_offers(offers),
            catalog,
        )
    }
    fn part_messages() -> nfs_services::messages::unlocks::Policy {
        nfs_services::messages::unlocks::Policy::new(
            None,
            std::collections::BTreeMap::from([([7; 16], 0x700d_755b)]),
            std::collections::BTreeMap::from([(
                226_242_923,
                nfs_services::messages::unlocks::Trigger::Part {
                    include: false,
                    ids: Default::default(),
                },
            )]),
        )
        .unwrap()
    }

    /// E1026 flow 9: a story objective's completion sends one Items change
    /// notification whose only record is the part's ownerless PURCHASABLE
    /// offer (82/98 bytes there), and its `unlockmessage` follows from a
    /// durable intent committed with the completion.
    #[tokio::test]
    pub(in crate::net) async fn a_story_completion_offers_its_part_with_its_message_intent_once() {
        let (repository, account, _) = crate::progression::tests::local();
        let repository = Arc::new(repository);
        let (service, catalog) = story_service(repository.clone());
        let profile = service
            .bind(account)
            .with_unlock_notifications(part_messages())
            .unwrap();
        let mut request = Request {
            participant: 19,
            player_index: 6,
            progression: progression(),
            action: Action::Complete { objective: 10 },
        };
        for objective in [10, 20] {
            request.action = Action::Complete { objective };
            let committed = profile.story(&request, Timestamp(9)).await.unwrap();
            assert!(committed.notifications.is_empty());
        }
        request.action = Action::Complete { objective: 30 };
        let committed = profile.story(&request, Timestamp(10)).await.unwrap();
        let [notification] = committed.notifications.as_slice() else {
            panic!("{:?}", committed.notifications.len())
        };
        let change =
            nfs_world::items::ChangeNotification::decode(notification, catalog.bindings()).unwrap();
        assert_eq!(change.player_index, 6);
        assert!(change.removed.roots.is_empty());
        let [root] = change.added.roots.as_slice() else {
            panic!()
        };
        let record = &change.added.items[root];
        assert_eq!(
            (
                record.definition,
                record.owner,
                record.state,
                record.buy_price,
                record.sell_price
            ),
            ([7; 16], 0, nfs_world::items::PURCHASABLE, 1200, 780)
        );
        let saved = repository.snapshot(account).unwrap();
        let pending = part_messages()
            .pending(saved.tables.get(&crate::persistent::key(
                nfs_services::messages::unlocks::TABLE,
            )))
            .unwrap();
        assert_eq!(
            pending,
            [nfs_services::messages::unlocks::Pending {
                hash: 226_242_923,
                signal: saved.generation,
                part: Some(0x700d_755b),
                order: 0,
            }]
        );
        let policy = request
            .progression
            .catalog
            .story_policy(request.progression.settings);
        assert!(policy.objective(&saved, 30).unwrap().reward_claimed);
        // Exact retries and a rebound worker grant nothing more.
        let repeated = profile.story(&request, Timestamp(11)).await.unwrap();
        assert!(repeated.notifications.is_empty());
        service
            .bind(account)
            .story(&request, Timestamp(12))
            .await
            .unwrap();
        assert_eq!(repository.snapshot(account).unwrap(), saved);
    }

    /// A completion of an objective without authored story parts commits as
    /// before: no records, no intent.
    #[tokio::test]
    async fn a_completion_without_story_parts_grants_nothing() {
        let (repository, account, _) = crate::progression::tests::local();
        let repository = Arc::new(repository);
        let (service, _) = story_service(repository.clone());
        let profile = service
            .bind(account)
            .with_unlock_notifications(part_messages())
            .unwrap();
        let request = Request {
            participant: 19,
            player_index: 6,
            progression: progression(),
            action: Action::Complete { objective: 10 },
        };
        let committed = profile.story(&request, Timestamp(9)).await.unwrap();
        assert!(committed.notifications.is_empty());
        let saved = repository.snapshot(account).unwrap();
        assert!(saved.items.is_empty());
        assert!(!saved.tables.contains_key(&crate::persistent::key(
            nfs_services::messages::unlocks::TABLE
        )));
    }

    /// The installed unlock delivery (dynamic ring of 40) on a progression.
    fn with_delivery() -> Arc<crate::progression::Content> {
        use nfs_content::messages::{Catalog, Managers, Message, unlocks};
        let messages = crate::messages::Content {
            catalog: Catalog::new(
                3,
                vec![(
                    ("constructed/unlockmessage".into(), 0),
                    Message {
                        name: "constructed/unlockmessage".into(),
                        hash: 226_242_923,
                        flat: 10,
                        persisted: true,
                    },
                )],
            )
            .unwrap(),
            managers: Managers {
                scene_key: 909,
                normal: 3,
                underground: 4,
            },
            licensed: vec![],
            active: vec![],
            power: vec![],
            result: vec![],
            unlocks: Some(unlocks::Delivery {
                notifications: vec![unlocks::Notification {
                    hash: 226_242_923,
                    manager: 4,
                    delay: Duration::from_millis(6600),
                    trigger: unlocks::Trigger::Part {
                        include: false,
                        ids: Default::default(),
                    },
                }],
                controller: [1; 16],
                parts: vec![unlocks::Part {
                    definition: [7; 16],
                    id: 0x700d_755b,
                }],
                dynamic_manager: 4,
                dynamic_capacity: 40,
            }),
            unrestored: Default::default(),
            chapters: Default::default(),
            reminders: vec![],
            out_driving: vec![],
            result_latches: vec![],
            won_feedback: vec![],
            result_forks: vec![],
        };
        Arc::new(
            crate::progression::Content::from_json(&crate::progression::tests::combined())
                .unwrap()
                .with_messages(messages),
        )
    }

    /// E1288 story-save 5.3.1: item content with story parts is refused at
    /// startup unless the unlock-message delivery and its policy exist and
    /// every story part has a Part-trigger message; a story completion would
    /// otherwise offer the part without its message.
    #[test]
    fn story_parts_need_their_unlock_message_delivery_at_startup() {
        let repository = Arc::new(nfs_storage::MemoryRepository::default());
        let account = nfs_storage::AccountId::from_owned_config([44; 16]).unwrap();
        let (service, _) = story_service(repository.clone());
        assert!(matches!(
            service
                .bind(account)
                .with_story_progression(with_delivery()),
            Err(crate::Failure::ProfileConfig)
        ));
        let notified = service
            .bind(account)
            .with_unlock_notifications(part_messages())
            .unwrap();
        assert!(matches!(
            notified.clone().with_story_progression(progression()),
            Err(crate::Failure::ProfileConfig)
        ));
        assert!(notified.with_story_progression(with_delivery()).is_ok());
        // Item content without story parts needs neither.
        let plain = Service::new(
            repository,
            Arc::new(InventoryCatalog::new([], vec![]).unwrap()),
        );
        assert!(
            plain
                .bind(account)
                .with_story_progression(progression())
                .is_ok()
        );
        // A Part rule that never names the story part leaves it messageless.
        let silent = nfs_services::messages::unlocks::Policy::new(
            None,
            std::collections::BTreeMap::from([([7; 16], 0x700d_755b)]),
            std::collections::BTreeMap::from([(
                226_242_923,
                nfs_services::messages::unlocks::Trigger::Part {
                    include: true,
                    ids: [1].into(),
                },
            )]),
        )
        .unwrap();
        assert!(matches!(
            service.bind(account).with_unlock_notifications(silent),
            Err(crate::Failure::ProfileConfig)
        ));
    }

    /// E1288 story-save 5.3.3: a saved ledger written for another objective
    /// set refuses the completion's ledger write with a warning instead of
    /// ending the session; the account is unchanged.
    #[tokio::test]
    async fn a_foreign_ledger_refuses_the_completion_without_a_session_error() {
        let (repository, account, _) = crate::progression::tests::local();
        let repository = Arc::new(repository);
        let service = Service::new(
            repository.clone(),
            Arc::new(InventoryCatalog::new([], vec![]).unwrap()),
        )
        .with_persistent(Arc::new(crate::progression::tests::tables()));
        let profile = service.bind(account);
        let mut request = Request {
            participant: 19,
            player_index: 4,
            progression: progression(),
            action: Action::Complete { objective: 10 },
        };
        profile.story(&request, Timestamp(9)).await.unwrap();
        let before = repository.snapshot(account).unwrap();
        let key = crate::persistent::key("AfterhoursStory");
        let mut ledger = before.tables[&key].clone();
        let row = ledger.rows.values().nth(1).unwrap().clone();
        ledger.rows.insert(987_654_321, row);
        repository
            .apply(
                account,
                &nfs_storage::Batch {
                    id: 77,
                    expected_generation: before.generation,
                    ops: vec![nfs_storage::Op::SetTable(key, ledger)],
                },
                Timestamp(10),
            )
            .unwrap();
        let foreign = repository.snapshot(account).unwrap();
        request.action = Action::Complete { objective: 20 };
        let committed = profile.story(&request, Timestamp(11)).await.unwrap();
        assert_eq!(committed.loaded.generation(), foreign.generation);
        assert_eq!(repository.snapshot(account).unwrap(), foreign);
    }

    #[tokio::test]
    async fn main_completion_returns_its_committed_snapshot_and_retries_across_branches() {
        let (repository, account, _) = crate::progression::tests::local();
        let repository = Arc::new(repository);
        let service = Service::new(
            repository.clone(),
            Arc::new(InventoryCatalog::new([], vec![]).unwrap()),
        )
        .with_persistent(Arc::new(crate::progression::tests::tables()));
        let profile = service.bind(account);
        let mut request = Request {
            participant: 19,
            player_index: 4,
            progression: progression(),
            action: Action::Complete { objective: 30 },
        };
        // A main objective with an unmet prerequisite cannot write anything.
        let before = repository.snapshot(account).unwrap();
        assert!(profile.story(&request, Timestamp(8)).await.is_err());
        assert_eq!(repository.snapshot(account).unwrap(), before);
        for objective in [10, 20] {
            request.action = Action::Complete { objective };
            profile.story(&request, Timestamp(9)).await.unwrap();
        }
        let before = repository.snapshot(account).unwrap();
        request.action = Action::Complete { objective: 30 };
        let committed = profile.story(&request, Timestamp(10)).await.unwrap();
        let saved = repository.snapshot(account).unwrap();
        assert_eq!(committed.loaded.generation(), saved.generation);
        assert_eq!(saved.generation, before.generation + 1);
        let policy = request
            .progression
            .catalog
            .story_policy(request.progression.settings);
        let main = policy.objective(&saved, 30).unwrap();
        assert!(main.completed && main.played && !main.active);
        let restored = request
            .progression
            .catalog
            .restore(&committed.loaded, request.progression.settings)
            .unwrap();
        assert!(
            restored
                .branch(crate::progression::Branch::Main)
                .objectives()[&30]
                .completed
        );
        // Rebinding and late intro retries must not write again or rewind main.
        let rebound = service.bind(account);
        for objective in [30, 10, 20, 30] {
            request.action = Action::Complete { objective };
            let retry = rebound.story(&request, Timestamp(11)).await.unwrap();
            assert_eq!(retry.loaded.generation(), saved.generation);
            assert_eq!(repository.snapshot(account).unwrap(), saved);
        }
        request.action = Action::Complete { objective: 999 };
        assert!(rebound.story(&request, Timestamp(12)).await.is_err());
        assert_eq!(repository.snapshot(account).unwrap(), saved);
    }

    fn view(position: usize) -> nfs_services::story::View {
        nfs_services::story::View {
            generation: 3,
            position,
            milestones: [10, 20]
                .into_iter()
                .enumerate()
                .map(|(index, id)| nfs_services::story::Milestone {
                    id,
                    active: index == position,
                    completed: index < position,
                    played: false,
                    edited: false,
                    existing: false,
                    reward_claimed: false,
                })
                .collect(),
            stats_consistent: true,
        }
    }
    #[test]
    fn resume_plan_restarts_without_a_car_and_finishes_with_one() {
        use nfs_services::story::Checkpoint;
        let cases = [
            // (position, owns car, prologue start) -> decision
            (0, false, Some(10), Resume::Unchanged, None),
            (0, true, Some(10), Resume::Unchanged, None),
            (0, true, None, Resume::Unchanged, None),
            (0, false, None, Resume::Stranded, None),
            (
                1,
                false,
                Some(10),
                Resume::Restarted,
                Some(Checkpoint::Objective(10)),
            ),
            (1, false, None, Resume::Stranded, None),
            (1, false, Some(20), Resume::Stranded, None),
            (
                1,
                true,
                Some(10),
                Resume::Finished,
                Some(Checkpoint::AfterIntro),
            ),
            (
                1,
                true,
                None,
                Resume::Finished,
                Some(Checkpoint::AfterIntro),
            ),
            (2, false, None, Resume::Unchanged, None),
            (2, true, Some(10), Resume::Unchanged, None),
        ];
        for (position, car, start, resume, target) in cases {
            assert_eq!(
                resume_plan(&view(position), car, start),
                (resume, target),
                "position {position} car {car} start {start:?}"
            );
        }
    }
    #[test]
    fn interrupted_intro_without_a_car_restarts_once_and_keeps_other_state() {
        let (repository, account, fresh) = crate::progression::tests::local();
        let progression = progression();
        let policy = progression.catalog.story_policy(progression.settings);
        let no_car = |_: &nfs_storage::Snapshot| false;
        // A fresh intro and a missing prologue: nothing is written.
        for start in [Some(10), None] {
            let expected = if start.is_some() {
                Resume::Unchanged
            } else {
                Resume::Stranded
            };
            assert_eq!(
                resume_intro(&repository, account, &policy, no_car, start, Timestamp(2)),
                Ok(expected)
            );
            assert_eq!(repository.snapshot(account).unwrap(), fresh);
        }
        // The first drive started (first objective durable), then the session ended.
        let nfs_services::story::Prepared::Mutation(batch) = policy
            .complete(
                &fresh,
                fresh.generation,
                policy.next_operation(&fresh).unwrap(),
                10,
                vec![],
            )
            .unwrap()
        else {
            panic!()
        };
        repository.apply(account, &batch, Timestamp(3)).unwrap();
        let interrupted = repository.snapshot(account).unwrap();
        assert_eq!(policy.inspect(&interrupted).unwrap().position, 1);
        assert_eq!(
            resume_intro(
                &repository,
                account,
                &policy,
                no_car,
                Some(10),
                Timestamp(4)
            ),
            Ok(Resume::Restarted)
        );
        let restarted = repository.snapshot(account).unwrap();
        let view = policy.inspect(&restarted).unwrap();
        assert_eq!(view.position, 0);
        assert!(view.milestones[0].active && !view.milestones[0].completed);
        assert_eq!(restarted.items, interrupted.items);
        assert_eq!(restarted.garage, interrupted.garage);
        let tables = crate::progression::tests::tables();
        let restored = progression
            .catalog
            .restore(&tables.view(&restarted).unwrap(), progression.settings)
            .unwrap();
        assert!(
            restored
                .branch(crate::progression::Branch::Intro)
                .objectives()[&10]
                == crate::progression::Objective {
                    active: true,
                    completed: false
                }
        );
        // The next start finds an intro that has not begun.
        assert_eq!(
            resume_intro(
                &repository,
                account,
                &policy,
                no_car,
                Some(10),
                Timestamp(5)
            ),
            Ok(Resume::Unchanged)
        );
        assert_eq!(repository.snapshot(account).unwrap(), restarted);
        // Without the prologue the restarted account is reported, not changed.
        assert_eq!(
            resume_intro(&repository, account, &policy, no_car, None, Timestamp(6)),
            Ok(Resume::Stranded)
        );
        assert_eq!(repository.snapshot(account).unwrap(), restarted);
    }
    #[tokio::test]
    async fn interrupted_intro_after_the_starter_car_finishes_without_rewards() {
        let (repository, account, _) = crate::progression::tests::local();
        finishes_without_rewards(Arc::new(repository), account).await;
    }

    /// E1247: a restart on the real E1192 save failed in this jump with a
    /// storage error the memory repository never raises. Same flow, SQLite.
    #[tokio::test]
    async fn interrupted_intro_after_the_starter_car_finishes_on_a_sqlite_save() {
        let root = std::env::temp_dir().join(format!(
            "afterhours-resume-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let (repository, account, _) = crate::progression::tests::local_sqlite(&root);
        finishes_without_rewards(Arc::new(repository), account).await;
        // A fresh repository on the same directory sees the committed result.
        let reopened = nfs_storage::SqliteRepository::open_owned_directory(&root).unwrap();
        let progression = progression();
        let policy = progression.catalog.story_policy(progression.settings);
        let view = policy
            .inspect(&reopened.snapshot(account).unwrap())
            .unwrap();
        assert_eq!(view.position, view.milestones.len());
        drop(reopened);
        let _ = std::fs::remove_dir_all(root);
    }

    async fn finishes_without_rewards<R: InventoryRepository + 'static>(
        repository: Arc<R>,
        account: AccountId,
    ) {
        let service = Service::new(repository.clone(), car_catalog())
            .with_persistent(Arc::new(crate::progression::tests::tables()));
        let profile = service.bind(account);
        let progression = progression();
        let chosen = Request {
            participant: 19,
            player_index: 4,
            progression: progression.clone(),
            action: Action::Choose {
                sequence: 50,
                node: 7,
                objective: 10,
                definition: [9; 16],
            },
        };
        let committed = profile.story(&chosen, Timestamp(8)).await.unwrap();
        let car = committed.reward.unwrap().item;
        let before = repository.snapshot(account).unwrap();
        assert_eq!(
            profile
                .resume_intro(progression.clone(), Some(10), Timestamp(9))
                .await,
            Ok(Resume::Finished)
        );
        let finished = repository.snapshot(account).unwrap();
        let policy = progression.catalog.story_policy(progression.settings);
        let view = policy.inspect(&finished).unwrap();
        assert_eq!(view.position, view.milestones.len());
        assert_eq!(finished.items, before.items);
        assert!(finished.items.contains_key(&car));
        assert_eq!(finished.garage, before.garage);
        for start in [Some(10), None] {
            assert_eq!(
                profile
                    .resume_intro(progression.clone(), start, Timestamp(10))
                    .await,
                Ok(Resume::Unchanged)
            );
        }
        assert_eq!(repository.snapshot(account).unwrap(), finished);
    }

    /// An account store whose writes can be slow, can commit and then lose
    /// their reply, or can keep failing: the storage faults of a loaded PC
    /// (`story persistence failed error=Deadline` under CPU and disk
    /// contention, restart lane run-1, 2026-11-03).
    struct Faulty {
        inner: Arc<nfs_storage::MemoryRepository>,
        delay: Duration,
        /// Applies that commit and then report `Busy` (a lost reply).
        lost_replies: std::sync::atomic::AtomicUsize,
        /// Every apply fails with `Storage` before committing.
        broken: bool,
        applies: std::sync::atomic::AtomicUsize,
    }
    impl Faulty {
        fn new(inner: Arc<nfs_storage::MemoryRepository>) -> Self {
            Self {
                inner,
                delay: Duration::ZERO,
                lost_replies: Default::default(),
                broken: false,
                applies: Default::default(),
            }
        }
    }
    impl InventoryRepository for Faulty {
        fn open(&self, account: AccountId) -> Result<nfs_storage::Snapshot, nfs_storage::Error> {
            self.inner.open(account)
        }
        fn snapshot(
            &self,
            account: AccountId,
        ) -> Result<nfs_storage::Snapshot, nfs_storage::Error> {
            self.inner.snapshot(account)
        }
        fn receipt(
            &self,
            account: AccountId,
            batch_id: u64,
        ) -> Result<Option<nfs_storage::Applied>, nfs_storage::Error> {
            self.inner.receipt(account, batch_id)
        }
        fn apply_with_note(
            &self,
            account: AccountId,
            batch: &nfs_storage::Batch,
            note: Option<i64>,
            now: Timestamp,
        ) -> Result<nfs_storage::Applied, nfs_storage::Error> {
            use std::sync::atomic::Ordering;
            self.applies.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(self.delay);
            if self.broken {
                return Err(nfs_storage::Error::Storage);
            }
            let applied = self.inner.apply_with_note(account, batch, note, now)?;
            if self
                .lost_replies
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .is_ok()
            {
                return Err(nfs_storage::Error::Busy);
            }
            Ok(applied)
        }
    }
    fn completion(objective: u64) -> Request {
        Request {
            participant: 19,
            player_index: 4,
            progression: progression(),
            action: Action::Complete { objective },
        }
    }
    /// A write slower than the old five-second job deadline commits and is
    /// delivered: the session no longer ends over a write that lands.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_slow_account_write_commits_instead_of_ending_the_session() {
        let (memory, account, before) = crate::progression::tests::local();
        let memory = Arc::new(memory);
        let slow = Faulty {
            delay: Duration::from_millis(5_500),
            ..Faulty::new(memory.clone())
        };
        let service = Service::new(
            Arc::new(slow),
            Arc::new(InventoryCatalog::new([], vec![]).unwrap()),
        )
        .with_persistent(Arc::new(crate::progression::tests::tables()));
        let committed = service
            .bind(account)
            .story(&completion(10), Timestamp(9))
            .await
            .expect("a slow write is waited for, not abandoned");
        assert!(committed.loaded.generation() > before.generation);
        assert_eq!(
            memory.snapshot(account).unwrap().generation,
            committed.loaded.generation()
        );
    }
    /// A commit whose reply was lost (the store reports `Busy` after the
    /// write landed) is retried; the retry finds the reward already granted
    /// and pays nothing twice.
    #[tokio::test]
    async fn a_lost_commit_reply_is_retried_without_a_second_reward() {
        let (memory, account, _) = crate::progression::tests::local();
        let memory = Arc::new(memory);
        let faulty = Arc::new(Faulty::new(memory.clone()));
        faulty
            .lost_replies
            .store(1, std::sync::atomic::Ordering::SeqCst);
        let service = Service::new(faulty.clone(), car_catalog())
            .with_persistent(Arc::new(crate::progression::tests::tables()));
        let request = Request {
            action: Action::Choose {
                sequence: 50,
                node: 7,
                objective: 10,
                definition: [9; 16],
            },
            ..completion(10)
        };
        let committed = service
            .bind(account)
            .story(&request, Timestamp(8))
            .await
            .expect("a lost reply is retried");
        let reward = committed.reward.unwrap();
        let saved = memory.snapshot(account).unwrap();
        let cars = saved
            .items
            .values()
            .filter(|r| r.definition.0 == [9; 16])
            .count();
        assert_eq!(cars, 1, "one starter car after the retry");
        assert_eq!(committed.loaded.garage()[0], Some(reward.item.get()));
        assert_eq!(committed.loaded.generation(), saved.generation);
        // A later exact repeat stays inert.
        let again = service
            .bind(account)
            .story(&request, Timestamp(9))
            .await
            .unwrap();
        assert_eq!(again.reward, Some(reward));
        assert_eq!(memory.snapshot(account).unwrap(), saved);
    }
    /// A store that keeps failing surfaces as an error after the bounded
    /// retries, and the account holds nothing of the attempted write.
    #[tokio::test]
    async fn a_write_that_keeps_failing_surfaces_without_partial_state() {
        let (memory, account, before) = crate::progression::tests::local();
        let memory = Arc::new(memory);
        let broken = Arc::new(Faulty {
            broken: true,
            ..Faulty::new(memory.clone())
        });
        let service = Service::new(broken.clone(), car_catalog())
            .with_persistent(Arc::new(crate::progression::tests::tables()));
        let request = Request {
            action: Action::Choose {
                sequence: 50,
                node: 7,
                objective: 10,
                definition: [9; 16],
            },
            ..completion(10)
        };
        let error = service
            .bind(account)
            .story(&request, Timestamp(8))
            .await
            .err()
            .expect("a broken store fails");
        assert_eq!(
            error,
            Error::Inventory(nfs_storage::Error::Storage.into()),
            "the store's own error, not a deadline"
        );
        assert!(
            broken.applies.load(std::sync::atomic::Ordering::SeqCst) >= 2,
            "a transient-looking failure is retried before it surfaces"
        );
        assert_eq!(memory.snapshot(account).unwrap(), before);
    }

    /// Build 03's race legs (#409, DRAFT STY-B3D-001/007): a leg's reported
    /// result saves its integer and the rule's "either leg saved" message
    /// (flat 116) in one batch of the story-values namespace; the second
    /// leg saves its own integer only; retries are inert; nothing is written
    /// while the objective is not active; a leg or message outside the rule
    /// is refused.
    // Spec: STY-B3D-001
    // Spec: STY-B3D-007
    #[tokio::test]
    async fn a_race_leg_saves_its_integer_and_the_first_leg_message_once() {
        use crate::progression::dual::tests::{FEEDBACK_116, rule};
        use nfs_services::story::values::saved;
        let (repository, account, _) = crate::progression::tests::local();
        let repository = Arc::new(repository);
        let catalog = Arc::new(InventoryCatalog::new([], vec![]).unwrap());
        // The progression tables with the installed StaticMessage columns
        // (layer9 #77: Asset, Read).
        let mut definition = crate::progression::tests::table_definition();
        definition["tables"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|t| t["name"] == "StaticMessage")
            .unwrap()["columns"] = serde_json::json!([
            {"name":"Asset","key":crate::persistent::key("Asset"),"value_type":"int","default":"0"},
            {"name":"Read","key":crate::persistent::key("Read"),"value_type":"int","default":"0"}
        ]);
        let tables = Arc::new(crate::persistent::Catalog::from_json(&definition).unwrap());
        let service = Service::new(repository.clone(), catalog).with_persistent(tables.clone());
        let profile = service.bind(account);
        let mut dual = rule();
        dual.saved_message = (FEEDBACK_116, 3);
        let [sprint, touge] = dual.legs.each_ref().map(|l| l.integer);
        let progression = Arc::new(
            (*with_delivery())
                .clone()
                .with_dual_results(vec![dual])
                .unwrap(),
        );
        let request = |action| Request {
            participant: 19,
            player_index: 6,
            progression: progression.clone(),
            action,
        };
        let leg = |integer, message: bool| Action::SaveLeg {
            objective: 30,
            integer,
            saved_message: message.then_some((FEEDBACK_116, crate::messages::Manager::Normal)),
        };
        let held_116 = |snapshot: &nfs_storage::Snapshot| {
            nfs_services::messages::rows(&snapshot.tables, nfs_services::messages::STATIC)
                .unwrap()
                .iter()
                .filter(|r| r.hash == FEEDBACK_116)
                .count()
        };
        // Objective 30 not active yet: nothing is written.
        let closed = repository.snapshot(account).unwrap();
        profile
            .story(&request(leg(sprint, true)), Timestamp(8))
            .await
            .unwrap();
        assert_eq!(repository.snapshot(account).unwrap(), closed);
        for objective in [10, 20] {
            profile
                .story(&request(Action::Complete { objective }), Timestamp(9))
                .await
                .unwrap();
        }
        // The first leg: its integer and 116 in one batch.
        let open = repository.snapshot(account).unwrap();
        let first = profile
            .story(&request(leg(sprint, true)), Timestamp(10))
            .await
            .unwrap();
        let saved_first = repository.snapshot(account).unwrap();
        assert_eq!(saved_first.generation, open.generation + 1);
        assert_eq!(first.loaded.generation(), saved_first.generation);
        assert!(first.notifications.is_empty());
        assert_eq!(saved(&saved_first, sprint).unwrap(), Some(1));
        assert_eq!(saved(&saved_first, touge).unwrap(), None);
        assert_eq!(held_116(&saved_first), 1);
        // Its batch ID is the story-values namespace's, kept by the store:
        // the same batch again is answered from history.
        let batch = nfs_services::story::values::save(&open, sprint, 1)
            .unwrap()
            .unwrap();
        assert_eq!(
            batch.id,
            nfs_services::batch_ids::STORY_VALUES | open.generation
        );
        // An exact retry is inert.
        profile
            .story(&request(leg(sprint, true)), Timestamp(11))
            .await
            .unwrap();
        assert_eq!(repository.snapshot(account).unwrap(), saved_first);
        // The second leg: its own integer, 116 not again.
        profile
            .story(&request(leg(touge, true)), Timestamp(12))
            .await
            .unwrap();
        let saved_both = repository.snapshot(account).unwrap();
        assert_eq!(saved_both.generation, saved_first.generation + 1);
        assert_eq!(saved(&saved_both, sprint).unwrap(), Some(1));
        assert_eq!(saved(&saved_both, touge).unwrap(), Some(1));
        assert_eq!(held_116(&saved_both), 1);
        // The progression restores both legs: the session's timer gate.
        let restored = progression
            .catalog
            .restore(&tables.view(&saved_both).unwrap(), progression.settings)
            .unwrap();
        let ints = restored.branch(crate::progression::Branch::Main).ints();
        assert_eq!((ints.get(&sprint), ints.get(&touge)), (Some(&1), Some(&1)));
        // A leg outside the rule, or another message, is refused.
        for action in [
            Action::SaveLeg {
                objective: 30,
                integer: 77,
                saved_message: None,
            },
            Action::SaveLeg {
                objective: 20,
                integer: sprint,
                saved_message: None,
            },
            Action::SaveLeg {
                objective: 30,
                integer: sprint,
                saved_message: Some((FEEDBACK_116 + 1, crate::messages::Manager::Normal)),
            },
            Action::SaveLeg {
                objective: 30,
                integer: sprint,
                saved_message: Some((FEEDBACK_116, crate::messages::Manager::Underground)),
            },
        ] {
            assert!(
                profile
                    .story(&request(action.clone()), Timestamp(13))
                    .await
                    .is_err(),
                "{action:?}"
            );
        }
        assert_eq!(repository.snapshot(account).unwrap(), saved_both);
    }

    // Executes: STY-B3D-007
    // Spec: STY-B3D-007 (partly: the worker's transaction; the session's queueing is the installed event test `build03_dual_race`; not a connected replay)
    #[test]
    fn executes_sty_b3d_007() {
        crate::feature_steps::example(
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../specs/story/build-03-dual-race.feature"
            )),
            "STY-B3D-007",
            &[
                "Given the driver has read Amy's invitation to Sprint 037 and Touge 010 and the combined objective is active",
                "When the driver finishes the narrative Sprint 037 or the narrative Touge 010 and the server saves that leg",
                "Then the server stores that leg's saved value 1 in its own story transaction, together with Amy's feedback 116 when the driver does not have it yet",
                "Then the game learns of the save only through that race's switch turning off",
                "Then the other leg, saved later, stores its own value and does not send 116 again",
                "Then nothing is stored when the combined objective is no longer active",
            ],
            || {
                // `#[tokio::test]` runs the worker test on its own runtime.
                a_race_leg_saves_its_integer_and_the_first_leg_message_once();
                crate::progression::synced_bools::tests::race_leg_flags_follow_the_four_official_map_changes();
            },
        );
    }
}
