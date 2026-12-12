// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Counter forks (`nfs_content::messages::chapters::CounterFork`): a
//! `messagefork_aboveorbelow` whose Current is a server Int of the chapter
//! graph and whose Target is a constant, decided once on its objective's
//! activation edge. Installed (#409, gap 6): crew01's Obj02 fork #9 reads
//! Int #47 (default 0, +1 per Increment) against 1; #47 is incremented by
//! filter #70 (`position == 1`) on the result of reporter #59, the reporter
//! that completes `Obj01 Drift trial`. Below 1 it sends
//! `crew_01_obj02_pho_invite_badresult_01` (flat 556), at or above it
//! `crew_01_obj02_pho_invite_goodresult_01` (flat 394).
//!
//! The position is the reported one (`event_logic::Content::result_position`):
//! a trial's 1 when its target is met and 0 when it is missed, a race's
//! one-based placing. A result that is not reported (an event ended by a
//! bust inside it, or left) increments nothing.
//!
//! OBSERVED, official mro-easy (world time): the drift trial's result row
//! 23948 (477.848 s) completes `Obj01 Drift trial` (chapter logic s140 m2)
//! and activates `Obj02 Delay` (s145 m0); 10.001 s later row 24478
//! (487.849 s) activates `Obj02 Time trial` (s141 m0), adds flat 394
//! (s106 m2) and completes `Obj02 Delay` (s145 m2) in one host frame. The
//! client telemetry of that trial reports `rslt=1&plce=1` (target met).
//! The bad-result member is installed only: no recording holds it.
//!
//! The Int is not persisted (READ, `nfs_content::messages::chapters`: an
//! `IntEntityData` of the chapter graph with no persisted property): every
//! session starts it at its default. So a fork decided in a later session
//! than the result that should have counted (the session ended inside the
//! 10 s `Obj02 Delay`, which the server restarts from its full length at
//! load, `objective_timers`) reads 0 and sends the bad-result member.
//! INFERRED from the content; neither the reset nor a session change
//! inside this delay is in any recording.
//!
//! Build 03 (#409 lane post309conn, DRAFT STY-B3D-009): fork #9 of
//! `missionchapters/build03` decides on the combined Sprint 037 / Touge 010
//! objective's `Completed` edge ([`Edge::Completed`]). Its Current is Int
//! #41 (default 0, +1), incremented by ScoreResultFilter #54 (position == 1)
//! on BOTH race-leg reporters of the two-result instance #4, and reset 1 s
//! after #4's "either leg saved" output turns true (CompareBool #26 ->
//! Delay #29 -> Reset): the first saved leg's result is wiped before the
//! second can be reported, so at the completion the counter holds the
//! completing leg's first place. Target: the chapter interface
//! -141474860 (default 1). Below: `build_01_obj03_pho_feedback02_badresult_01`
//! (#61), at or above: `build_03_obj03_pho_feedback02_01` (#67, flat 936).
//! OBSERVED official Amy Medium flow 21 (`r37/build03-lane/dual-drive.json`,
//! `check_third_capture.py`): Touge 010 P1 wall result 2,101,199 ms, 936
//! added 2,102,500 ms (+1,301 ms), the 830 ignition offer 2,102,602 ms.
//! The session commits the chosen member with the combined objective's
//! timer completion (`Action::CompleteWithFeedback`).
use super::*;
use nfs_content::messages::chapters::{Counted, CounterFork, Edge};
use std::sync::Arc;

/// The counters this session changed and the forks it decided.
#[derive(Clone, Debug, Default)]
pub(in crate::net::players) struct State {
    /// Each changed counter's value, by the objective whose reported result
    /// increments it. A counter not here holds its default.
    values: BTreeMap<u64, i32>,
    /// Forks decided on their objective's activation edge (the chosen hash
    /// and whether its send is queued), by manager and objective.
    chosen: BTreeMap<(Manager, u64), (u32, bool)>,
    /// The committed generation the choices were last reconciled against.
    generation: Option<u64>,
}

/// One increment (or reset) of a counter by a reported result, committed
/// with the event pass that reported it (`events::Out::counted`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::net::players) struct Step {
    objective: u64,
    initial: i32,
    step: i32,
    /// Back to `initial` (applied after the increments before it).
    reset: bool,
}

/// The increments a result reported for `objective` (the objective the
/// result completes, `scoring::StoryResult`) at `position` makes: one per
/// counter of that objective whose filter passes the position.
pub(in crate::net::players) fn steps(
    forks: &[CounterFork],
    objective: Option<u64>,
    position: Option<i32>,
) -> Vec<Step> {
    let (Some(objective), Some(position)) = (objective, position) else {
        return Vec::new();
    };
    let mut out: Vec<Step> = Vec::new();
    for fork in forks {
        let counter = &fork.counter;
        // Two forks may read one counter: it is incremented once. A race-leg
        // counter counts only legs (`leg_steps`).
        if counter.counted != Counted::Completing
            || counter.objective != objective
            || !counter.requirement.accepts(position)
            || out.iter().any(|s| s.objective == objective)
        {
            continue;
        }
        out.push(Step {
            objective,
            initial: counter.initial,
            step: counter.step,
            reset: false,
        });
    }
    out
}

/// The counter changes a two-result objective's race leg makes when its
/// reported result at `position` saves that leg (`progression::dual`):
/// an increment per leg counter of `objective` whose filter passes, then,
/// when this is the first leg saved (`first_leg`: the rule's "either leg
/// saved" output turns true with this save) and the counter resets on that
/// edge, its reset. The authored reset follows the edge by its delay (1 s);
/// no leg result can be reported inside it, and only a completion (both
/// legs) reads the counter, so it is applied with the pass.
pub(in crate::net::players) fn leg_steps(
    forks: &[CounterFork],
    objective: u64,
    position: i32,
    first_leg: bool,
) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::new();
    for fork in forks {
        let counter = &fork.counter;
        let Counted::DualLegs {
            reset_after_first_leg,
        } = counter.counted
        else {
            continue;
        };
        if counter.objective != objective || out.iter().any(|s| s.objective == objective) {
            continue;
        }
        if counter.requirement.accepts(position) {
            out.push(Step {
                objective,
                initial: counter.initial,
                step: counter.step,
                reset: false,
            });
        }
        if first_leg && reset_after_first_leg.is_some() {
            out.push(Step {
                objective,
                initial: counter.initial,
                step: 0,
                reset: true,
            });
        }
    }
    out
}

/// The member a completion-edge fork commits with `completed`'s completion
/// (`objective_timers`): the fork on that objective's `Completed` edge,
/// chosen from the counter's value now, unless a member is already held
/// (`held(manager, hashes)`). At most one fork per objective (the
/// selection refuses a second, `messages::Content::with_chapters`).
pub(in crate::net::players) fn at_completion(
    state: &State,
    content: &crate::messages::Content,
    completed: u64,
    mut held: impl FnMut(Manager, &[u32]) -> Result<bool, replication::Error>,
) -> Result<Option<(u32, Manager)>, replication::Error> {
    let Some(fork) = content
        .chapters
        .counters
        .iter()
        .find(|f| f.edge == Edge::Completed && f.objective == completed)
    else {
        return Ok(None);
    };
    let manager = content
        .manager(fork.manager)
        .ok_or(replication::Error::Shape)?;
    if held(manager, &fork.hashes())? {
        return Ok(None);
    }
    let value = state.value(fork);
    let hash = fork.choose(value);
    tracing::info!(
        objective = fork.objective,
        value,
        threshold = fork.threshold,
        hash,
        "chapter counter message chosen on the completion edge"
    );
    Ok(Some((hash, manager)))
}

impl State {
    /// The counter `fork` reads, as this session holds it.
    pub(in crate::net::players) fn value(&self, fork: &CounterFork) -> i32 {
        self.values
            .get(&fork.counter.objective)
            .copied()
            .unwrap_or(fork.counter.initial)
    }
    /// Apply a committed pass's increments, in order.
    pub(in crate::net::players) fn count(&mut self, steps: Vec<Step>) {
        for Step {
            objective,
            initial,
            step,
            reset,
        } in steps
        {
            if self.values.len() >= 16 && !self.values.contains_key(&objective) {
                tracing::warn!(
                    objective,
                    "chapter counter bound reached; increment dropped"
                );
                continue;
            }
            let value = self.values.entry(objective).or_insert(initial);
            if reset {
                *value = initial;
                tracing::info!(
                    objective,
                    value = *value,
                    "chapter counter reset after the first race leg"
                );
                continue;
            }
            *value = value.saturating_add(step);
            tracing::info!(
                objective,
                value = *value,
                "chapter counter incremented by a reported result"
            );
        }
    }
}

/// The counter forks' sends for this evaluation: on a new committed
/// generation each fork whose objective is active and incomplete with none
/// of its members held is decided once (the authored activation edge) from
/// the counter's value then; a decided fork's send is queued once, as
/// capacity allows. Returns the jobs to queue.
#[allow(clippy::too_many_arguments)]
pub(super) fn advance(
    state: &mut State,
    progression: &Arc<crate::progression::Content>,
    content: &crate::messages::Content,
    loaded: &crate::persistent::Loaded,
    participant: u16,
    player_index: u32,
    capacity: usize,
) -> Result<Vec<Request>, replication::Error> {
    let forks = &content.chapters.counters;
    if forks.is_empty() {
        return Ok(Vec::new());
    }
    if state.generation != Some(loaded.generation()) {
        let restored = progression
            .catalog
            .restore(loaded, progression.settings)
            .map_err(|_| replication::Error::Shape)?;
        let main = restored.branch(Branch::Main).objectives();
        let mut held = BTreeSet::new();
        for manager in [Manager::Normal, Manager::Underground] {
            for row in nfs_services::messages::rows(loaded.tables(), manager.table())
                .map_err(|_| replication::Error::Shape)?
            {
                held.insert((manager, row.hash));
            }
        }
        // A completion-edge fork is decided with its objective's completion
        // (`at_completion`), never here.
        for fork in forks.iter().filter(|f| f.edge == Edge::Activated) {
            let manager = content
                .manager(fork.manager)
                .ok_or(replication::Error::Shape)?;
            let objective = main
                .get(&fork.objective)
                .ok_or(replication::Error::UnknownObject)?;
            let held_count = fork
                .hashes()
                .iter()
                .filter(|h| held.contains(&(manager, **h)))
                .count();
            if held_count > 1 {
                return Err(replication::Error::Shape);
            }
            let key = (manager, fork.objective);
            if objective.active && !objective.completed && held_count == 0 {
                let value = state.value(fork);
                if let std::collections::btree_map::Entry::Vacant(entry) = state.chosen.entry(key) {
                    let hash = fork.choose(value);
                    tracing::info!(
                        objective = fork.objective,
                        value,
                        threshold = fork.threshold,
                        hash,
                        "chapter counter message chosen"
                    );
                    entry.insert((hash, false));
                }
            } else {
                state.chosen.remove(&key);
            }
        }
        state.generation = Some(loaded.generation());
    }
    let mut jobs = Vec::new();
    for (&(manager, objective), (hash, queued)) in &mut state.chosen {
        if *queued || jobs.len() >= capacity {
            continue;
        }
        jobs.push(Request {
            participant,
            player_index,
            progression: progression.clone(),
            action: Action::ConditionalMessage {
                objective,
                hash: *hash,
                manager,
            },
        });
        *queued = true;
    }
    Ok(jobs)
}

/// The counter-fork invitations a Delay objective's completion carries
/// (`PlayerListener::delay_invitations`): each fork whose objective the
/// completion directly activates and none of whose members is held, chosen
/// from the counter's value as the activation edge would choose it.
pub(super) fn at_expiry(
    state: &State,
    content: &crate::messages::Content,
    catalog: &crate::progression::Catalog,
    predecessor: u64,
    mut pending: impl FnMut(u64, Manager, &[u32]) -> Result<bool, replication::Error>,
) -> Result<Vec<crate::net::items::story::Invitation>, replication::Error> {
    let mut chosen = Vec::new();
    for fork in &content.chapters.counters {
        if fork.edge != Edge::Activated
            || !catalog.directly_activated_by(fork.objective, predecessor)
        {
            continue;
        }
        let manager = content
            .manager(fork.manager)
            .ok_or(replication::Error::Shape)?;
        if !pending(fork.objective, manager, &fork.hashes())? {
            continue;
        }
        chosen.push(crate::net::items::story::Invitation {
            objective: fork.objective,
            hash: fork.choose(state.value(fork)),
            manager,
        });
    }
    Ok(chosen)
}

impl super::State {
    /// The session's counters and activation-edge choices.
    pub(in crate::net::players) fn counter_forks(&self) -> &State {
        &self.counter_forks
    }
    /// Apply the counter increments a committed event pass carries
    /// (`events::Out::counted`).
    pub(in crate::net::players) fn count_results(&mut self, steps: Vec<Step>) {
        if !steps.is_empty() {
            self.counter_forks.count(steps);
        }
    }
}

#[cfg(test)]
pub(in crate::net::players) mod tests;
