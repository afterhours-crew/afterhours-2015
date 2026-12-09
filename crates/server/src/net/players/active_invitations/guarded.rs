// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Context-guarded invitations (`nfs_content::messages::context_guarded`;
//! dragrace01 `dragracing_01_pho_advice_3`, #409 gap 22): sent while their
//! objective is active, the message is not stored and the participant is
//! not held by an event with any of the sender's categories.
//!
//! Official spike-easy (OBSERVED, world time 1,702.338 s, one host row):
//! `TravisIntro`'s activation (s251 m0), the message (s106 m2, flat 431) and
//! `TravisIntroDelay`'s completion (s252 m2), while the participant was in
//! the ordinary `time_trial_032`. A delay expiry that activates the
//! objective carries the message ([`for_expiry`]); otherwise the committed
//! generation's eligible set is sent on the first tick the participant is
//! out of every guarded event ([`advance`]).
//!
//! Not built: the sender's other branch, the unidentified participant bool
//! #5. While the participant is held by a guarded event nothing is sent.
use super::*;

/// The guarded senders whose objective is active in the committed
/// generation and whose message is not stored, by (manager, hash).
pub(super) fn eligible(
    progression: &crate::progression::Content,
    content: &crate::messages::Content,
    state: impl Fn(u64) -> Option<(bool, bool)>,
    held: &BTreeSet<(Manager, u32)>,
) -> Result<BTreeSet<(Manager, u32)>, replication::Error> {
    let mut out = BTreeSet::new();
    for plan in &progression.guarded_invitations {
        let manager = content
            .manager(plan.manager)
            .ok_or(replication::Error::Shape)?;
        let (active, _) = state(plan.objective).ok_or(replication::Error::UnknownObject)?;
        if active && !held.contains(&(manager, plan.hash)) {
            out.insert((manager, plan.hash));
        }
    }
    Ok(out)
}

/// Whether the participant is outside every event with one of `plan`'s
/// categories (None: the event content is unknown).
pub(super) fn outside(
    listener: &PlayerListener,
    participant: u16,
    plan: &nfs_content::messages::context_guarded::Guarded,
) -> Option<bool> {
    listener
        .event_state
        .matches_held_mode(
            participant,
            listener.events.as_deref(),
            &plan.categories,
            false,
        )
        .map(|held| !held)
}

/// The eligible senders not yet queued whose participant is outside their
/// guarded events, at most `capacity`; each is marked queued.
pub(super) fn advance(
    listener: &PlayerListener,
    progression: &crate::progression::Content,
    content: &crate::messages::Content,
    eligible: &BTreeSet<(Manager, u32)>,
    queued: &mut BTreeSet<(Manager, u32)>,
    participant: u16,
    capacity: usize,
) -> Result<Vec<(Manager, u32)>, replication::Error> {
    let mut out = Vec::new();
    for plan in &progression.guarded_invitations {
        let manager = content
            .manager(plan.manager)
            .ok_or(replication::Error::Shape)?;
        let key = (manager, plan.hash);
        if out.len() >= capacity || !eligible.contains(&key) || queued.contains(&key) {
            continue;
        }
        if outside(listener, participant, plan) == Some(true) {
            tracing::info!(
                participant,
                objective = plan.objective,
                hash = plan.hash,
                "context-guarded invitation queued"
            );
            queued.insert(key);
            out.push(key);
        }
    }
    Ok(out)
}

/// The guarded senders a Delay objective's completion activates, for the
/// expiry's own job: the objective is directly activated by `predecessor`,
/// the message is not stored and the participant is outside the guarded
/// events. `pending` is the expiry's check (objective not yet active or
/// completed, no hash held).
pub(super) fn for_expiry(
    listener: &PlayerListener,
    progression: &crate::progression::Content,
    content: &crate::messages::Content,
    participant: u16,
    predecessor: u64,
    mut pending: impl FnMut(u64, Manager, &[u32]) -> Result<bool, replication::Error>,
) -> Result<Vec<crate::net::items::story::Invitation>, replication::Error> {
    let mut out = Vec::new();
    for plan in &progression.guarded_invitations {
        if !progression
            .catalog
            .directly_activated_by(plan.objective, predecessor)
        {
            continue;
        }
        let manager = content
            .manager(plan.manager)
            .ok_or(replication::Error::Shape)?;
        if pending(plan.objective, manager, &[plan.hash])?
            && outside(listener, participant, plan) == Some(true)
        {
            out.push(crate::net::items::story::Invitation {
                objective: plan.objective,
                hash: plan.hash,
                manager,
            });
        }
    }
    Ok(out)
}

impl crate::progression::Content {
    /// The hashes a Delay completion's job may write for a guarded sender
    /// (`net::items::story`, `Action::CompleteAndInvite`): `hash` alone,
    /// when it is the guarded sender of `objective`, which `predecessor`'s
    /// completion directly activates, on `manager`.
    pub(crate) fn guarded_delay_hashes(
        &self,
        predecessor: u64,
        objective: u64,
        manager: Manager,
        hash: u32,
    ) -> Option<Vec<u32>> {
        let messages = self.messages.as_ref()?;
        (self.catalog.directly_activated_by(objective, predecessor)
            && self.guarded_invitations.iter().any(|g| {
                g.objective == objective
                    && g.hash == hash
                    && messages.manager(g.manager) == Some(manager)
            }))
        .then(|| vec![hash])
    }
}
