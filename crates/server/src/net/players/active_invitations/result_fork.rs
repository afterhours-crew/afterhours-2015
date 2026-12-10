// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Won-or-lost-and-REP forks (`nfs_content::messages::result_fork`,
//! installed speed01 fork #9 and `Obj04 Delay`; #409 gap 3), in three
//! parts.
//!
//! The branch: a reported result of the fork's reporter (its categories,
//! its `Enabled` holding) records won (position 1) or lost (any other
//! position), as the fork's two filters open one PropertyGate and close the
//! other (READ, prefab internals `prefabs.txt:98-123`). The game holds that
//! gate state in memory; so does the session, and a new session holds no
//! branch.
//!
//! The delay: the fork's delay objective (`Obj04 Delay`, 5 s) runs here,
//! never in the generic story timers (it stays in `HELD_STORY_DELAYS`), and
//! only while this session has recorded a branch and no member of the fork
//! is stored. It runs its full duration from the world tick of the story
//! commit that showed it active (`story_commit_ms`), else from the first
//! tick on which the committed state shows it active. The game runs it
//! after any result, also with no branch in memory; the server holds it
//! then (CONSTRUCTED, the hold: what the game sends with both gates at their
//! open default is not traced). OBSERVED, official spike-easy: the result
//! row 979138, the delay's expiry row 984132 (4,994 ms later).
//!
//! The member: at the expiry the fork's choice for the recorded branch and
//! the committed total REP (`ResultFork::installed`; the game compares the
//! REP when `Obj4` turns active, which the expiry does) rides the delay's
//! completion (`Action::CompleteAndInvite`, accepted by the worker through
//! `messages::Content::delay_invitation_hashes`, the fork being one
//! conditional group). A decision was made (d8, round 26): every member the
//! installed graph selects is sent; only lost at or above 100,000 (flat 395,
//! INFERRED from the add's bits) has an official row, the three others are
//! INSTALLED-ONLY. The won at-or-above member's `delayedobjectiveisactive`
//! fallback is not built: with a branch recorded a member is always sent at
//! the expiry, and without one the delay is held.
use super::*;
use nfs_content::messages::result_fork::{Branch as Side, ResultFork};
use nfs_content::progression::conditions::Fact;

/// The branches this session recorded and the delays it runs.
#[derive(Clone, Debug, Default)]
pub(in crate::net::players) struct State {
    /// Each fork's last recorded branch, by the fork's objective.
    branches: BTreeMap<u64, Side>,
    /// Each armed delay: the world ms it runs from, whether its expiry is
    /// queued and the branch recorded when it was armed, by delay objective.
    armed: BTreeMap<u64, (u64, bool, Side)>,
    /// The committed generation the delays were last reconciled against.
    generation: Option<u64>,
}

/// One branch a reported result records, applied with the event pass that
/// reported it (`events::Out::forked`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::net::players) struct Step {
    objective: u64,
    branch: Side,
}

/// The branches a reported result of an event with `categories` at
/// `position` records: one per fork whose reporter it is (categories) and
/// whose reporter is enabled, when one of the two filters passes.
pub(in crate::net::players) fn steps(
    forks: &[ResultFork],
    categories: &BTreeSet<u32>,
    position: i32,
    mut fact: impl FnMut(Fact) -> Option<bool>,
) -> Result<Vec<Step>, replication::Error> {
    let mut out = Vec::new();
    for fork in forks {
        if !fork.lost.categories.is_subset(categories) {
            continue;
        }
        let Some(branch) = fork.branch(position) else {
            continue;
        };
        if fork
            .lost
            .enabled
            .evaluate(&mut fact)
            .map_err(|_| replication::Error::Shape)?
        {
            out.push(Step {
                objective: fork.objective,
                branch,
            });
        }
    }
    Ok(out)
}

impl State {
    /// Apply a committed pass's branches, in order (the last result wins,
    /// as the last filter to pass leaves its gate open).
    pub(in crate::net::players) fn record(&mut self, steps: Vec<Step>) {
        for Step { objective, branch } in steps {
            if self.branches.len() >= 16 && !self.branches.contains_key(&objective) {
                tracing::warn!(objective, "result fork bound reached; branch dropped");
                continue;
            }
            tracing::info!(objective, ?branch, "result fork branch recorded");
            self.branches.insert(objective, branch);
        }
    }
    /// Re-arm from a new committed generation: `state` gives a delay
    /// objective's (active, completed), `stored` whether a member of the
    /// fork is stored. A delay runs from `since_ms`.
    fn reconcile(
        &mut self,
        forks: &[ResultFork],
        generation: u64,
        since_ms: u64,
        mut state: impl FnMut(u64) -> Option<(bool, bool)>,
        mut stored: impl FnMut(&ResultFork) -> bool,
    ) -> Result<(), replication::Error> {
        if self.generation == Some(generation) {
            return Ok(());
        }
        for fork in forks {
            let id = fork.delay.objective;
            let (active, completed) = state(id).ok_or(replication::Error::UnknownObject)?;
            let branch = self.branches.get(&fork.objective).copied();
            if let (true, false, Some(branch), false) = (active, completed, branch, stored(fork)) {
                self.armed.entry(id).or_insert((since_ms, false, branch));
            } else {
                self.armed.remove(&id);
            }
        }
        self.generation = Some(generation);
        Ok(())
    }
    /// The forks whose delay is due at `world_ms`, each once, at most
    /// `capacity`, with the branch recorded when each was armed.
    fn due<'a>(
        &mut self,
        forks: &'a [ResultFork],
        world_ms: u64,
        capacity: usize,
    ) -> Vec<(&'a ResultFork, Side)> {
        let mut out = Vec::new();
        for fork in forks {
            if out.len() >= capacity {
                break;
            }
            let Some((since, queued, branch)) = self.armed.get_mut(&fork.delay.objective) else {
                continue;
            };
            let after = u64::try_from(fork.delay.duration.as_millis()).unwrap_or(u64::MAX);
            if !*queued && world_ms >= since.saturating_add(after) {
                *queued = true;
                out.push((fork, *branch));
            }
        }
        out
    }
}

/// Whether a member of `fork` is stored on its manager.
fn holds(
    content: &crate::messages::Content,
    loaded: &crate::persistent::Loaded,
    fork: &ResultFork,
) -> Result<bool, replication::Error> {
    let Some(manager) = content.manager(fork.manager) else {
        return Err(replication::Error::Shape);
    };
    let rows = nfs_services::messages::rows(loaded.tables(), manager.table())
        .map_err(|_| replication::Error::Shape)?;
    Ok(rows.iter().any(|row| fork.members.contains(&row.hash)))
}

/// The completions of the fork delays due at `world_ms`, each with the
/// member the recorded branch and the committed total REP select.
#[allow(clippy::too_many_arguments)]
pub(super) fn advance(
    state: &mut State,
    progression: &std::sync::Arc<crate::progression::Content>,
    loaded: &crate::persistent::Loaded,
    content: &crate::messages::Content,
    participant: u16,
    player_index: u32,
    since_ms: u64,
    world_ms: u64,
    capacity: usize,
) -> Result<Vec<Request>, replication::Error> {
    let forks = &content.result_forks;
    if forks.is_empty() {
        return Ok(Vec::new());
    }
    if state.generation != Some(loaded.generation()) {
        let restored = progression
            .catalog
            .restore(loaded, progression.settings)
            .map_err(|_| replication::Error::Shape)?;
        let objectives = restored.branch(Branch::Main).objectives();
        let mut stored = BTreeMap::new();
        for fork in forks {
            stored.insert(fork.objective, holds(content, loaded, fork)?);
        }
        state.reconcile(
            forks,
            loaded.generation(),
            since_ms,
            |id| objectives.get(&id).map(|o| (o.active, o.completed)),
            |fork| stored.get(&fork.objective).copied().unwrap_or(true),
        )?;
    }
    let mut jobs = Vec::new();
    for (fork, branch) in state.due(forks, world_ms, capacity) {
        let rep = chapter_property(loaded, nfs_content::messages::chapters::Property::TotalRep)?;
        let hash = fork.installed(branch, rep);
        let manager = content
            .manager(fork.manager)
            .ok_or(replication::Error::Shape)?;
        tracing::info!(
            participant,
            objective = fork.delay.objective,
            ?branch,
            rep,
            hash,
            "result fork delay elapsed; completion and member queued"
        );
        jobs.push(Request {
            participant,
            player_index,
            progression: progression.clone(),
            action: Action::CompleteAndInvite {
                objective: fork.delay.objective,
                invitations: vec![crate::net::items::story::Invitation {
                    objective: fork.objective,
                    hash,
                    manager,
                }],
            },
        });
    }
    Ok(jobs)
}

impl PlayerListener {
    /// The fork branches a reported result of an event with `categories`
    /// at the reported `position` records. A state that cannot be read
    /// records nothing and is logged.
    pub(in crate::net::players) fn result_fork_steps(
        &self,
        progression: &crate::progression::Content,
        categories: &BTreeSet<u32>,
        position: i32,
        loaded: &crate::persistent::Loaded,
    ) -> Vec<Step> {
        let Some(content) = &progression.messages else {
            return Vec::new();
        };
        let forks = &content.result_forks;
        if !forks
            .iter()
            .any(|f| f.lost.categories.is_subset(categories))
        {
            return Vec::new();
        }
        let result = (|| {
            let facts = progression
                .condition_facts(
                    &forks.iter().flat_map(|f| f.lost.enabled.facts()).collect(),
                    &nfs_content::progression::conditions::owners::StateOwners::default(),
                    loaded,
                )
                .map_err(|_| replication::Error::Shape)?;
            steps(forks, categories, position, |fact| {
                facts.get(&fact).copied()
            })
        })();
        result.unwrap_or_else(|error| {
            tracing::warn!(
                producer = "result fork",
                reason = "committed state unavailable",
                ?error,
                "result fork branch not recorded"
            );
            Vec::new()
        })
    }
}

impl super::State {
    /// Apply the fork branches a committed event pass carries
    /// (`events::Out::forked`).
    pub(in crate::net::players) fn fork_results(&mut self, steps: Vec<Step>) {
        if !steps.is_empty() {
            self.result_forks.record(steps);
        }
    }
    /// The branch this session recorded for the fork of `objective`.
    #[cfg(test)]
    pub(in crate::net::players) fn fork_branch(&self, objective: u64) -> Option<Side> {
        self.result_forks.branches.get(&objective).copied()
    }
}
