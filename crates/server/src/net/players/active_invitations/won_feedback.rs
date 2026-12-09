// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Won-result feedback restrictors (`nfs_content::messages::won_feedback`,
//! installed speed01 restrictor #149; #409 gap 3), in two parts.
//!
//! The message: a reported result of the restrictor's event that passes
//! its position filter (a win) sends the won member the total REP selects,
//! below the installed threshold or at and above it, with that result: a
//! single message rides the objective's completion
//! (`events::reporting::queue_result_story`). The REP is the committed total
//! when the result is reported. Official spike-easy: Obj1's completion
//! calls and `speed_01_obj01_pho_feedback_won_highrep_01` (flat 278) in the
//! circuit's result row at 541.929 s, at REP level 7 (above 100,000).
//! A result that does not pass the filter sends nothing: the installed lost
//! members are chosen by `ParticipantAgainstPersona`, which is not traced.
//!
//! The delay: the installed delay objective after the result (`FMV01
//! Delay`, 10 s) runs here, and only while one of the restrictor's members
//! is stored. The game runs it after any result; the server holds it after
//! a result that sent no member (a lost circuit), because what the game
//! sends then is not built and the installed fallback would send the won
//! low-REP member to a driver who lost. CONSTRUCTED, the hold. The delay
//! runs its full duration from the first tick on which this session's
//! committed state shows it active with a member stored: the result's own
//! commit, or the session's load for a save that already holds both
//! (INFERRED, as every story timer restored at load: `objective_timers`).
//! Official spike-easy: `FMV01_Delay` completes 10.2 s after the result row
//! (552.127 s, with `SpeedFMV01`'s activation).
use super::*;
use nfs_content::messages::won_feedback::WonFeedback;
use nfs_content::progression::conditions::Fact;

/// The delays this session runs: each delay objective with the world ms it
/// was first seen armed, and whether its completion is queued.
#[derive(Clone, Debug, Default)]
pub(super) struct Timers {
    generation: Option<u64>,
    armed: BTreeMap<u64, (u64, bool)>,
}

/// The won member a reported result sends, per restrictor: none when the
/// result is not the restrictor's event's, does not pass the position
/// filter, finds the reporter disabled or a member already stored.
/// `rep` reads the total REP (an error sends nothing).
pub(super) fn chosen(
    plans: &[WonFeedback],
    categories: &BTreeSet<u32>,
    position: i32,
    mut fact: impl FnMut(Fact) -> Option<bool>,
    mut held: impl FnMut(&WonFeedback) -> bool,
    mut rep: impl FnMut() -> Result<i32, replication::Error>,
) -> Result<Vec<(u32, usize)>, replication::Error> {
    let mut out = Vec::new();
    for plan in plans {
        let won = &plan.won[0];
        if !won.categories.is_subset(categories) || !won.accepts(position) || held(plan) {
            continue;
        }
        if won
            .enabled
            .evaluate(&mut fact)
            .map_err(|_| replication::Error::Shape)?
        {
            out.push((plan.choose(rep()?), plan.manager));
        }
    }
    Ok(out)
}

impl Timers {
    /// Re-arm from a new committed generation: `state` gives a delay
    /// objective's (active, completed), `stored` whether a member of the
    /// plan is stored.
    pub(super) fn reconcile(
        &mut self,
        plans: &[WonFeedback],
        generation: u64,
        world_ms: u64,
        mut state: impl FnMut(u64) -> Option<(bool, bool)>,
        mut stored: impl FnMut(&WonFeedback) -> bool,
    ) -> Result<(), replication::Error> {
        if self.generation == Some(generation) {
            return Ok(());
        }
        for plan in plans {
            let id = plan.delay.objective;
            let (active, completed) = state(id).ok_or(replication::Error::UnknownObject)?;
            if active && !completed && stored(plan) {
                self.armed.entry(id).or_insert((world_ms, false));
            } else {
                self.armed.remove(&id);
            }
        }
        self.generation = Some(generation);
        Ok(())
    }
    /// The delay objectives due at `world_ms`, each once, at most `capacity`.
    pub(super) fn due(
        &mut self,
        plans: &[WonFeedback],
        world_ms: u64,
        capacity: usize,
    ) -> Vec<u64> {
        let mut out = Vec::new();
        for plan in plans {
            if out.len() >= capacity {
                break;
            }
            let Some((since, queued)) = self.armed.get_mut(&plan.delay.objective) else {
                continue;
            };
            let after = u64::try_from(plan.delay.duration.as_millis()).unwrap_or(u64::MAX);
            if !*queued && world_ms >= since.saturating_add(after) {
                *queued = true;
                out.push(plan.delay.objective);
            }
        }
        out
    }
}

/// The stored message hashes of both managers.
fn stored(
    loaded: &crate::persistent::Loaded,
) -> Result<BTreeSet<(Manager, u32)>, replication::Error> {
    let mut out = BTreeSet::new();
    for manager in [Manager::Normal, Manager::Underground] {
        for row in nfs_services::messages::rows(loaded.tables(), manager.table())
            .map_err(|_| replication::Error::Shape)?
        {
            out.insert((manager, row.hash));
        }
    }
    Ok(out)
}

/// Whether a member of `plan` is stored.
fn holds(
    content: &crate::messages::Content,
    stored: &BTreeSet<(Manager, u32)>,
    plan: &WonFeedback,
) -> bool {
    content.manager(plan.manager).is_none_or(|manager| {
        plan.hashes()
            .iter()
            .any(|h| stored.contains(&(manager, *h)))
    })
}

/// The completions of the delays due at `world_ms`, as story requests.
#[allow(clippy::too_many_arguments)]
pub(super) fn advance(
    timers: &mut Timers,
    progression: &std::sync::Arc<crate::progression::Content>,
    loaded: &crate::persistent::Loaded,
    content: &crate::messages::Content,
    participant: u16,
    player_index: u32,
    world_ms: u64,
    capacity: usize,
) -> Result<Vec<Request>, replication::Error> {
    let plans = &content.won_feedback;
    if plans.is_empty() {
        return Ok(Vec::new());
    }
    if timers.generation != Some(loaded.generation()) {
        let restored = progression
            .catalog
            .restore(loaded, progression.settings)
            .map_err(|_| replication::Error::Shape)?;
        let objectives = restored.branch(Branch::Main).objectives();
        let stored = stored(loaded)?;
        timers.reconcile(
            plans,
            loaded.generation(),
            world_ms,
            |id| objectives.get(&id).map(|o| (o.active, o.completed)),
            |plan| holds(content, &stored, plan),
        )?;
    }
    Ok(timers
        .due(plans, world_ms, capacity)
        .into_iter()
        .inspect(|objective| {
            tracing::info!(
                participant,
                objective,
                "won feedback delay elapsed; completion queued"
            );
        })
        .map(|objective| Request {
            participant,
            player_index,
            progression: progression.clone(),
            action: Action::Complete { objective },
        })
        .collect())
}

impl PlayerListener {
    /// The won member a reported result of an event with `categories` and
    /// the reported `position` sends, as (message hash, manager
    /// serializer). A state that cannot be read sends nothing and is logged.
    pub(in crate::net::players) fn won_feedback_messages(
        &self,
        progression: &crate::progression::Content,
        categories: &BTreeSet<u32>,
        position: i32,
        loaded: &crate::persistent::Loaded,
    ) -> Vec<(u32, usize)> {
        let Some(content) = &progression.messages else {
            return Vec::new();
        };
        let plans = &content.won_feedback;
        if !plans
            .iter()
            .any(|p| p.won[0].categories.is_subset(categories))
        {
            return Vec::new();
        }
        let result = (|| {
            let facts = progression
                .condition_facts(
                    &plans
                        .iter()
                        .flat_map(|p| p.won[0].enabled.facts())
                        .collect(),
                    &nfs_content::progression::conditions::owners::StateOwners::default(),
                    loaded,
                )
                .map_err(|_| replication::Error::Shape)?;
            let stored = stored(loaded)?;
            chosen(
                plans,
                categories,
                position,
                |fact| facts.get(&fact).copied(),
                |plan| holds(content, &stored, plan),
                || chapter_property(loaded, nfs_content::messages::chapters::Property::TotalRep),
            )
        })();
        match result {
            Ok(chosen) => chosen
                .into_iter()
                .inspect(|(hash, _)| {
                    tracing::info!(hash, position, "won feedback chosen; its message is queued");
                })
                .collect(),
            Err(error) => {
                tracing::warn!(
                    producer = "won feedback",
                    reason = "committed state unavailable",
                    ?error,
                    "won feedback not sent"
                );
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
mod tests;
