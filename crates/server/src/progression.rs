// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#[cfg(test)]
use crate::content::BUILD;
use crate::{Failure, persistent::Loaded};
pub use data::{Branch, FORMAT, ObjectiveRow, Settings, VERSION};
use nfs_content::progression as data;
use nfs_storage::tables::Value;
use serde_json::Value as Json;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
#[cfg(test)]
const MAX_ENTRIES: usize = 2048;
pub mod conditions;
pub mod dual;
pub mod entities;
pub mod pursuits;
pub mod results;
pub mod story_timers;
pub mod synced_bools;
pub mod timers;
fn parse_error(e: data::ParseError) -> Failure {
    match e {
        data::ParseError::Invalid => Failure::ProfileConfig,
        data::ParseError::Limit => Failure::BodyLimit,
        data::ParseError::Io => Failure::Output,
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Catalog {
    definition: data::Catalog,
}
const OBJECTIVES: u32 = 2251697951;
const VALUES: u32 = 52582350;
const ACTIVE: u32 = 2484178249;
const COMPLETED: u32 = 1928661128;
const INTS: u32 = 2087826853;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Objective {
    pub active: bool,
    pub completed: bool,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Output {
    Int { id: u64, value: i32 },
    StartObjective { id: u64 },
    ValuesRestored,
    ObjectivesRestored,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Restored {
    generation: u64,
    branches: BTreeMap<Branch, BranchState>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BranchState {
    objectives: BTreeMap<u64, Objective>,
    ints: BTreeMap<u64, i32>,
    pending: Vec<Output>,
}
impl BranchState {
    pub fn objectives(&self) -> &BTreeMap<u64, Objective> {
        &self.objectives
    }
    pub fn ints(&self) -> &BTreeMap<u64, i32> {
        &self.ints
    }
    pub fn pending(&self) -> &[Output] {
        &self.pending
    }
    pub fn take_outputs(&mut self) -> Vec<Output> {
        std::mem::take(&mut self.pending)
    }
}
impl Restored {
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn branch(&self, branch: Branch) -> &BranchState {
        &self.branches[&branch]
    }
    pub fn branch_mut(&mut self, branch: Branch) -> &mut BranchState {
        self.branches
            .get_mut(&branch)
            .expect("both validated branches")
    }
}
impl Catalog {
    pub fn owned_condition_facts(&self) -> BTreeSet<data::conditions::Fact> {
        use data::conditions::Fact;
        self.definition
            .branches()
            .values()
            .flat_map(|b| {
                b.objectives()
                    .iter()
                    .flat_map(|(id, _)| [Fact::Active(*id), Fact::Completed(*id)])
                    .chain(b.ints().iter().copied().map(Fact::PositiveInt))
            })
            .collect()
    }
    pub fn story_policy(&self, settings: Settings) -> nfs_services::story::Policy<'_> {
        nfs_services::story::Policy {
            catalog: &self.definition,
            settings,
        }
    }
    pub fn objective_ids(&self, branch: Branch) -> BTreeSet<u64> {
        self.definition.objective_ids(branch)
    }
    /// The main objective's Active input is exactly the predecessor's Completed property.
    pub(crate) fn directly_activated_by(&self, objective: u64, predecessor: u64) -> bool {
        self.definition.branches()[&Branch::Main]
            .objectives()
            .iter()
            .any(|(id, rule)| {
                *id == objective && matches!(rule, data::Expr::Completed(id) if *id == predecessor)
            })
    }
    /// Objectives of every branch: a version-2 story ledger holds one row
    /// for each, plus its header.
    pub fn objective_count(&self) -> usize {
        self.definition
            .branches()
            .values()
            .flat_map(|b| b.objectives().iter().map(|(id, _)| *id))
            .collect::<BTreeSet<_>>()
            .len()
    }
    /// Saved objective rows of a post-prologue account; see the content crate.
    pub fn post_intro(&self, settings: Settings) -> Vec<ObjectiveRow> {
        self.definition.post_intro(settings)
    }
    pub fn load(path: &Path) -> Result<Self, Failure> {
        Ok(Self {
            definition: data::Catalog::load(path).map_err(parse_error)?,
        })
    }
    pub fn from_json(v: &Json) -> Result<Self, Failure> {
        Ok(Self {
            definition: data::Catalog::from_json(v).map_err(parse_error)?,
        })
    }
    pub fn restore(&self, loaded: &Loaded, settings: Settings) -> Result<Restored, Failure> {
        if !loaded.tables().contains_key(&OBJECTIVES) || !loaded.tables().contains_key(&VALUES) {
            return Err(Failure::ProfileConfig);
        }
        let mut branches = BTreeMap::new();
        for (&branch, definition) in self.definition.branches() {
            let mut state = BranchState {
                objectives: BTreeMap::new(),
                ints: BTreeMap::new(),
                pending: Vec::new(),
            };
            for &id in definition.ints() {
                let cell = int_cell(loaded, VALUES, id, INTS)?;
                state.ints.insert(id, cell.unwrap_or(0));
                if let Some(value) = cell {
                    state.pending.push(Output::Int { id, value });
                }
            }
            state.pending.push(Output::ValuesRestored);
            for (id, expr) in definition.objectives() {
                let restored = restore_objective(loaded, *id, expr, settings)?;
                state.objectives.insert(*id, restored);
                state.pending.push(Output::StartObjective { id: *id });
            }
            state.pending.push(Output::ObjectivesRestored);
            branches.insert(branch, state);
        }
        Ok(Restored {
            generation: loaded.generation(),
            branches,
        })
    }
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Dispatched {
    pub values_restored: bool,
    pub objectives_restored: bool,
    pub ints_published: usize,
    pub activated: Vec<u64>,
}
impl Dispatched {
    pub fn restored(&self) -> bool {
        self.values_restored && self.objectives_restored
    }
}
pub fn dispatch(state: &mut Restored) -> Result<BTreeMap<Branch, Dispatched>, Failure> {
    let mut result = BTreeMap::new();
    for branch in [Branch::Main, Branch::Intro] {
        let branch_state = state.branch_mut(branch);
        let outputs = branch_state.take_outputs();
        let mut dispatched = Dispatched::default();
        for output in outputs {
            match output {
                Output::Int { .. } => dispatched.ints_published += 1,
                Output::ValuesRestored => dispatched.values_restored = true,
                Output::StartObjective { id } => {
                    let objective = branch_state
                        .objectives
                        .get(&id)
                        .ok_or(Failure::ProfileConfig)?;
                    if objective.active && !objective.completed {
                        dispatched.activated.push(id);
                    }
                }
                Output::ObjectivesRestored => dispatched.objectives_restored = true,
            }
        }
        result.insert(branch, dispatched);
    }
    Ok(result)
}
pub fn ready(dispatched: &BTreeMap<Branch, Dispatched>, speed_list_bypass: bool) -> bool {
    let restored = |branch| dispatched.get(&branch).is_some_and(Dispatched::restored);
    (speed_list_bypass || restored(Branch::Main)) && restored(Branch::Intro)
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Content {
    pub catalog: Catalog,
    pub construction: entities::Construction,
    pub settings: Settings,
    pub speed_list_bypass: bool,
    /// The main progression root's objective debug-print Hide events as
    /// (bus, ordinal), read from the installation at start (empty without it).
    /// Fired on that root once the participant has entered the game.
    pub debug_hides: Vec<(u32, u32)>,
    /// Per main-branch objective, the mission-chapter rows its completion
    /// fires on the main progression root, in firing order; read from the
    /// installation at start (empty without it).
    pub completion_fires: BTreeMap<u64, Vec<nfs_content::logic_events::CompletionFire>>,
    /// Installed phone messages and managers, read at start (None without
    /// the installation): restored and initiated as the participant enters.
    pub messages: Option<std::sync::Arc<crate::messages::Content>>,
    /// Installed tutorial spawners and gate rules, read at start (None
    /// without the installation).
    pub tutorials: Option<Tutorials>,
    /// Installed Rich Presence participant logic, read at start (None
    /// without the installation).
    pub presence: Option<Presence>,
    /// Installed pursuit hosting (#409), read at start (None without the
    /// installation): police pursuits are not hosted without it.
    pub pursuit: Option<PursuitHosting>,
    /// Installed mission-chapter values on scene notifications (markers,
    /// entrance prompt gate, car-selection camera).
    pub chapter_notifications: Option<std::sync::Arc<crate::chapter_notifications::Content>>,
    /// Installed collectible spots and family counters, read at start (None
    /// without the installation): completion and the collected notifications.
    pub collectibles: Option<std::sync::Arc<crate::collectibles::Content>>,
    /// Installed free-roam activities (speed runs, drift corners), read at
    /// start (None without the installation).
    pub activities: Option<std::sync::Arc<crate::activities::Content>>,
    /// Explicitly selected authored main-objective delays. Completion still
    /// goes through the account worker before any new objective is published.
    pub objective_delays: Vec<nfs_content::progression::delays::Delay>,
    /// Selected objective delays behind a gate another objective's
    /// completion opens (`messages::GATED_DELAYS`; outlaw01 `FMVGate`).
    pub gated_delays: Vec<nfs_content::progression::delays::GatedDelay>,
    /// Selected objective delays behind the participant's REP level
    /// (`messages::chapters::dragrace01::LEVEL_GATED_DELAYS`).
    pub level_gated_delays: Vec<nfs_content::progression::delays::level::LevelGatedDelay>,
    /// Selected objectives the participant's car power completes
    /// (`messages::chapters::build02::POWER_GATES`): timed as zero-length
    /// delays that run only while the car is at or above the power.
    pub power_gates: Vec<nfs_content::progression::delays::power::PowerGate>,
    /// Selected objectives a REP lull completes
    /// (`messages::chapters::build02::REP_LULLS`): timed by their timeout,
    /// completed earlier by REP earned after the minimum
    /// (`net/players/objective_timers.rs`).
    pub rep_lulls: Vec<nfs_content::progression::delays::rep_lull::RepLull>,
    /// Unique senders behind their objective's `IsActive` and a participant
    /// context guard (`messages::chapters::dragrace01::GUARDED_INVITATIONS`).
    pub guarded_invitations: Vec<nfs_content::messages::context_guarded::Guarded>,
    pub objective_results: Vec<nfs_content::progression::results::Completion>,
    /// Objectives completed by two separately saved race results
    /// (`dual`; installed Build 03 combined objective, lane dualrace).
    pub dual_results: Vec<nfs_content::progression::results::DualCompletion>,
    /// Installed pursuit objective contracts (`progression::pursuits`).
    pub pursuit_completions: Vec<nfs_content::progression::pursuits::PursuitCompletion>,
    /// The main-story garage composite video missions, one per chapter in
    /// attachment order (installed build01, the only completer of
    /// `BuildFMV02`, then build02's), each attached only together with the
    /// out-driving invitation that enables it (E1288 story-save 5.7.4/5.7.5,
    /// research round 4 build01 composite). A participant's garage load
    /// selects one by its index (`nfs_world::participants`); attaching a
    /// second chapter never replaces the first (#409 round 37,
    /// `garage-dual-registration.log`).
    pub garage_composites: Vec<GarageComposite>,
    /// Narrative-location video missions with the main progression ghost's
    /// Bool field replicating each one's `Enabled` (`crate::narrative`).
    pub narrative: Option<Narrative>,
}
/// The shared garage composite content, compared by identity (it holds a
/// float fallback timer), and the main progression ghost's Bool field that
/// replicates the mission's `Enabled` (build01 `#6 syncedand`: field 150 of
/// the installed build, E1288 research round 4, synced bools 2.2).
#[derive(Clone, Debug)]
pub struct GarageComposite(
    pub std::sync::Arc<crate::prologue::composite::Content>,
    pub usize,
);
impl PartialEq for GarageComposite {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0) && self.1 == other.1
    }
}
impl Eq for GarageComposite {}
/// The shared narrative content, compared by identity, and the Bool field
/// of each catalog mission's `Enabled` (same order as its missions).
#[derive(Clone, Debug)]
pub struct Narrative(
    pub std::sync::Arc<crate::narrative::Content>,
    pub Vec<usize>,
);
impl PartialEq for Narrative {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0) && self.1 == other.1
    }
}
impl Eq for Narrative {}
/// The shared tutorial content, compared by identity (it holds float delays).
#[derive(Clone, Debug)]
pub struct Tutorials(pub std::sync::Arc<crate::tutorials::Content>);
impl PartialEq for Tutorials {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for Tutorials {}
/// The shared pursuit hosting, compared by identity.
#[derive(Clone, Debug)]
pub struct PursuitHosting(pub std::sync::Arc<crate::pursuit::Hosting>);
impl PartialEq for PursuitHosting {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for PursuitHosting {}
/// The shared presence content, compared by identity.
#[derive(Clone, Debug)]
pub struct Presence(pub std::sync::Arc<crate::presence::Content>);
impl PartialEq for Presence {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for Presence {}
impl Content {
    pub fn with_objective_delays(
        mut self,
        delays: Vec<nfs_content::progression::delays::Delay>,
    ) -> Result<Self, Failure> {
        timers::validate(&delays, &self.catalog.objective_ids(Branch::Main))?;
        self.objective_delays = delays;
        Ok(self)
    }
    /// Attach gated delays: each names a distinct main objective that no
    /// plain delay times, and a main opener. Call after
    /// [`Self::with_objective_delays`].
    pub fn with_gated_delays(
        mut self,
        gated: Vec<nfs_content::progression::delays::GatedDelay>,
    ) -> Result<Self, Failure> {
        let known = self.catalog.objective_ids(Branch::Main);
        let mut ids: BTreeSet<u64> = self.objective_delays.iter().map(|d| d.objective).collect();
        if gated.len() > 16
            || gated.iter().any(|g| {
                !known.contains(&g.objective)
                    || !known.contains(&g.opener)
                    || g.opener == g.objective
                    || !ids.insert(g.objective)
                    || g.duration > std::time::Duration::from_secs(4800)
            })
        {
            return Err(Failure::ProfileConfig);
        }
        self.gated_delays = gated;
        Ok(self)
    }
    /// Attach level-gated delays: each names a distinct main objective that
    /// no plain or gated delay times. Call after [`Self::with_gated_delays`].
    pub fn with_level_gated_delays(
        mut self,
        gated: Vec<nfs_content::progression::delays::level::LevelGatedDelay>,
    ) -> Result<Self, Failure> {
        let known = self.catalog.objective_ids(Branch::Main);
        let mut ids: BTreeSet<u64> = self
            .objective_delays
            .iter()
            .map(|d| d.objective)
            .chain(self.gated_delays.iter().map(|g| g.objective))
            .collect();
        if gated.len() > 16
            || gated.iter().any(|g| {
                !known.contains(&g.objective)
                    || !ids.insert(g.objective)
                    || g.level < 1
                    || g.duration > std::time::Duration::from_secs(4800)
            })
        {
            return Err(Failure::ProfileConfig);
        }
        self.level_gated_delays = gated;
        Ok(self)
    }
    /// Attach power-gated objectives: each names a distinct main objective
    /// that no other timer times. Call after
    /// [`Self::with_level_gated_delays`].
    pub fn with_power_gates(
        mut self,
        gates: Vec<nfs_content::progression::delays::power::PowerGate>,
    ) -> Result<Self, Failure> {
        let known = self.catalog.objective_ids(Branch::Main);
        let mut ids: BTreeSet<u64> = self
            .timer_definitions()
            .iter()
            .map(|d| d.objective)
            .collect();
        if gates.len() > 16
            || gates
                .iter()
                .any(|g| !known.contains(&g.objective) || !ids.insert(g.objective) || g.power == 0)
        {
            return Err(Failure::ProfileConfig);
        }
        self.power_gates = gates;
        Ok(self)
    }
    /// Attach REP lulls: each names a distinct main objective that no
    /// other timer times, a minimum not above its timeout. Call after
    /// [`Self::with_power_gates`].
    pub fn with_rep_lulls(
        mut self,
        lulls: Vec<nfs_content::progression::delays::rep_lull::RepLull>,
    ) -> Result<Self, Failure> {
        let known = self.catalog.objective_ids(Branch::Main);
        let mut ids: BTreeSet<u64> = self
            .timer_definitions()
            .iter()
            .map(|d| d.objective)
            .collect();
        if lulls.len() > 16
            || lulls.iter().any(|l| {
                !known.contains(&l.objective)
                    || !ids.insert(l.objective)
                    || l.margin < 0
                    || l.minimum > l.timeout
                    || l.timeout > std::time::Duration::from_secs(4800)
            })
        {
            return Err(Failure::ProfileConfig);
        }
        self.rep_lulls = lulls;
        Ok(self)
    }
    /// Attach context-guarded invitations: each on a distinct main
    /// objective, with at least one guarding category.
    pub fn with_guarded_invitations(
        mut self,
        guarded: Vec<nfs_content::messages::context_guarded::Guarded>,
    ) -> Result<Self, Failure> {
        let known = self.catalog.objective_ids(Branch::Main);
        let mut hashes = BTreeSet::new();
        if guarded.len() > 16
            || guarded.iter().any(|g| {
                !known.contains(&g.objective) || g.categories.is_empty() || !hashes.insert(g.hash)
            })
        {
            return Err(Failure::ProfileConfig);
        }
        self.guarded_invitations = guarded;
        Ok(self)
    }
    /// The hashes one invitation of a Delay expiry's job may add, when the
    /// completed `predecessor` directly activates its objective: a direct or
    /// conditional sender's (`messages::Content::delay_invitation_hashes`),
    /// or a context-guarded sender's own hash (dragrace01's
    /// `dragracing_01_pho_advice_3`, carried by `TravisIntroDelay`'s expiry,
    /// `active_invitations::guarded::for_expiry`). None when neither holds.
    /// The same rule as the commit side (`net::items::story`,
    /// `Action::CompleteAndInvite`): `delay_invitation_hashes`, else
    /// `guarded_delay_hashes`.
    pub(crate) fn expiry_invitation_hashes(
        &self,
        predecessor: u64,
        objective: u64,
        manager: crate::messages::Manager,
        hash: u32,
    ) -> Option<Vec<u32>> {
        self.messages
            .as_deref()?
            .delay_invitation_hashes(&self.catalog, predecessor, objective, manager, hash)
            .or_else(|| self.guarded_delay_hashes(predecessor, objective, manager, hash))
    }
    /// Every timed objective, plain and gated, as delays. A gated delay's
    /// objective counts as active only once its opener is completed
    /// ([`Self::timer_objective`]).
    pub(crate) fn timer_definitions(&self) -> Vec<nfs_content::progression::delays::Delay> {
        self.objective_delays
            .iter()
            .copied()
            .chain(
                self.gated_delays
                    .iter()
                    .map(|g| nfs_content::progression::delays::Delay {
                        objective: g.objective,
                        duration: g.duration,
                    }),
            )
            .chain(self.level_gated_delays.iter().map(|g| {
                nfs_content::progression::delays::Delay {
                    objective: g.objective,
                    duration: g.duration,
                }
            }))
            // Installed build02 #86 and #88: the comparison's `A>=B`
            // completes the objective itself, with no Delay between.
            .chain(
                self.power_gates
                    .iter()
                    .map(|g| nfs_content::progression::delays::Delay {
                        objective: g.objective,
                        duration: std::time::Duration::ZERO,
                    }),
            )
            // Installed `repmintimelull`: the timeout Delay completes the
            // objective; the early completion is the session's
            // (`timers::State::advance_early`).
            .chain(
                self.rep_lulls
                    .iter()
                    .map(|l| nfs_content::progression::delays::Delay {
                        objective: l.objective,
                        duration: l.timeout,
                    }),
            )
            // Installed `persisterdualevent` (Build 03): the And of both
            // legs' saved values starts the chapter's 1 s world-time Delay,
            // whose output completes the objective
            // ([`Self::timer_objective_with`] gates it on both legs).
            .chain(
                self.dual_results
                    .iter()
                    .map(|d| nfs_content::progression::delays::Delay {
                        objective: d.objective,
                        duration: d.delay,
                    }),
            )
            .collect()
    }
    /// The timer's view of `id`: a gated delay's objective is active only
    /// while its gate is open, which the opener's completion opens and the
    /// objective's own completion closes (installed outlaw01 PropertyGate
    /// #19). INFERRED: the gate is read from the stored opener completion,
    /// so a session restored with the opener already completed runs the
    /// delay from its first tick; officially the gate opens on the opener's
    /// in-session completion edge (Manu Easy: FMVGate active at login,
    /// StyleFMV01 completed at 122.981 s; at 303.001 s the invitation
    /// `outlaw_01_pho_invitefmv_01` and the next objective's activation,
    /// selector 177 method 0 row 15000; FMVGate's completion, selector 178
    /// method 2 row 15005, at 303.095 s. 122.981 + 180 = 302.981, so the
    /// 180 s fit holds within 0.12 s); a restored open gate is untraced.
    #[cfg(test)]
    pub(crate) fn timer_objective(
        &self,
        id: u64,
        objective: impl Fn(u64) -> Option<Objective>,
    ) -> Option<Objective> {
        self.timer_objective_with(id, None, None, objective, |_| None)
    }
    /// [`Self::timer_objective`] with the participant's REP level: a
    /// level-gated delay's objective counts as active only while `level` is
    /// at least its gate (installed dragrace01 CompareInt #7, on the
    /// activation edge and on every level change); an unknown level keeps
    /// it inactive. The session passes the level projected from the
    /// committed score through the installed thresholds
    /// (`net/players/objective_timers.rs`), so the delay starts on the tick
    /// that generation is seen, or at a confirmed event result's origin;
    /// officially the level call carrying 10 came at spike-easy 1,581.581 s
    /// and the completion 0.960 s later. INFERRED (lesson j): a save
    /// restored at level 10 or more with the objective active runs the
    /// delay from its first tick (untraced in the game).
    ///
    /// `power` is the participant's car's current maximum power: a
    /// power-gated objective counts as active only while it is at least the
    /// gate's (installed build02 CompareInt #86/#88, on the activation edge
    /// and on every power change while active); no readable car keeps it
    /// inactive. Official Amy Medium: the three completions of 866 s.
    ///
    /// `int` answers a restored Int's saved value: a two-result objective
    /// (`dual`) counts as active only while both legs' saved values are
    /// positive (installed `persisterdualevent` CompareBool #12 on the And
    /// of the two persisters' `value > 0`), so its 1 s delay runs from the
    /// tick the second leg's commit is seen, in either order (official Amy
    /// Medium: Touge 010's result at 4432 s, the objective at 4433 s).
    pub(crate) fn timer_objective_with(
        &self,
        id: u64,
        level: Option<i32>,
        power: Option<u32>,
        objective: impl Fn(u64) -> Option<Objective>,
        int: impl Fn(u64) -> Option<i32>,
    ) -> Option<Objective> {
        let mut state = objective(id)?;
        if let Some(d) = self.dual_results.iter().find(|d| d.objective == id) {
            state.active &= d
                .legs
                .iter()
                .all(|leg| int(leg.integer).is_some_and(|v| v > 0));
        }
        if let Some(g) = self.power_gates.iter().find(|g| g.objective == id) {
            state.active &= power.is_some_and(|power| power >= g.power);
        }
        if let Some(g) = self.gated_delays.iter().find(|g| g.objective == id) {
            state.active &= objective(g.opener)?.completed;
        }
        if let Some(g) = self.level_gated_delays.iter().find(|g| g.objective == id) {
            state.active &= level.is_some_and(|level| level >= g.level);
        }
        Some(state)
    }
    pub fn with_chapter_notifications(
        mut self,
        notifications: crate::chapter_notifications::Content,
    ) -> Self {
        self.chapter_notifications = Some(std::sync::Arc::new(notifications));
        self
    }
    pub fn with_collectibles(mut self, collectibles: crate::collectibles::Content) -> Self {
        self.collectibles = Some(std::sync::Arc::new(collectibles));
        self
    }
    pub fn with_activities(mut self, activities: crate::activities::Content) -> Self {
        self.activities = Some(std::sync::Arc::new(activities));
        self
    }
    pub fn with_tutorials(mut self, tutorials: crate::tutorials::Content) -> Self {
        self.tutorials = Some(Tutorials(std::sync::Arc::new(tutorials)));
        self
    }
    pub fn with_pursuit(mut self, hosting: crate::pursuit::Hosting) -> Self {
        self.pursuit = Some(PursuitHosting(std::sync::Arc::new(hosting)));
        self
    }
    pub fn with_presence(mut self, presence: crate::presence::Content) -> Self {
        self.presence = Some(Presence(std::sync::Arc::new(presence)));
        self
    }
    pub fn with_messages(mut self, messages: crate::messages::Content) -> Self {
        self.messages = Some(std::sync::Arc::new(messages));
        self
    }
    /// Attach a chapter's main-story garage composite after the messages
    /// (added to those already attached; the same objective or `Enabled`
    /// field twice is refused): its
    /// objective must be a main objective with one out-driving invitation
    /// (that invitation's read enables the mission), and its `Enabled` must
    /// be a modelled Bool field of the main progression ghost whose value is
    /// exactly that read and that objective active (build01 `#6 syncedand`:
    /// `In1` the invitation's MessageRead, `In2` BuildFMV02's IsActive).
    pub fn with_garage_composite(
        mut self,
        composite: crate::prologue::composite::Content,
    ) -> Result<Self, Failure> {
        use nfs_content::progression::conditions::Fact;
        let objective = composite.data.objective;
        if !self
            .catalog
            .objective_ids(Branch::Main)
            .contains(&objective)
        {
            return Err(Failure::ProfileConfig);
        }
        let mut senders = self
            .messages
            .as_ref()
            .ok_or(Failure::ProfileConfig)?
            .out_driving
            .iter()
            .filter(|s| s.objective == objective);
        let (Some(sender), None) = (senders.next(), senders.next()) else {
            return Err(Failure::ProfileConfig);
        };
        let read = Fact::MessageRead {
            hash: sender.hash,
            manager: sender.manager,
        };
        let active = Fact::Active(objective);
        let blueprint = self
            .construction
            .blueprint(Branch::Main)
            .ok_or(Failure::ProfileConfig)?;
        let field = composite
            .data
            .enabled
            .as_ref()
            .and_then(|node| blueprint.bool_field(node))
            .ok_or(Failure::ProfileConfig)?;
        let condition = blueprint
            .bool_conditions()
            .get(&field)
            .ok_or(Failure::ProfileConfig)?;
        let and = [(false, false), (false, true), (true, false), (true, true)]
            .into_iter()
            .all(|(r, a)| {
                let value = condition.evaluate(|f| {
                    if f == read {
                        Some(r)
                    } else if f == active {
                        Some(a)
                    } else {
                        None
                    }
                });
                matches!(value, Ok(v) if v == (r && a))
            });
        if !and {
            return Err(Failure::ProfileConfig);
        }
        if self.garage_composites.len() >= MAX_GARAGE_COMPOSITES
            || self
                .garage_composites
                .iter()
                .any(|c| c.0.data.objective == objective || c.1 == field)
        {
            return Err(Failure::ProfileConfig);
        }
        self.garage_composites
            .push(GarageComposite(std::sync::Arc::new(composite), field));
        Ok(self)
    }
    /// Attach the narrative-location video missions. Each mission's
    /// `Enabled` must be a modelled Bool field of the main progression ghost
    /// whose value is exactly an invitation's read (one of several for
    /// speed01) and the mission's objective active (style01 `#6 syncedand`:
    /// `In1` the invitation's MessageRead, `In2` StyleFMV01's IsActive;
    /// outlaw01 `#1`, crew01 `#4`), on a main objective.
    pub fn with_narrative(mut self, content: crate::narrative::Content) -> Result<Self, Failure> {
        use nfs_content::progression::conditions::Fact;
        let blueprint = self
            .construction
            .blueprint(Branch::Main)
            .ok_or(Failure::ProfileConfig)?;
        let objectives = self.catalog.objective_ids(Branch::Main);
        let mut fields = Vec::with_capacity(content.catalog.missions.len());
        for mission in &content.catalog.missions {
            if !objectives.contains(&mission.objective) {
                return Err(Failure::ProfileConfig);
            }
            let field = blueprint
                .bool_field(&mission.enabled)
                .ok_or(Failure::ProfileConfig)?;
            let condition = blueprint
                .bool_conditions()
                .get(&field)
                .ok_or(Failure::ProfileConfig)?;
            let active = Fact::Active(mission.objective);
            let mut reads: Vec<Fact> = Vec::new();
            for fact in condition.facts() {
                match fact {
                    Fact::MessageRead { .. } if !reads.contains(&fact) => reads.push(fact),
                    Fact::MessageRead { .. } => {}
                    f if f == active => {}
                    _ => return Err(Failure::ProfileConfig),
                }
            }
            if reads.is_empty() || reads.len() > 8 {
                return Err(Failure::ProfileConfig);
            }
            // Exactly: the objective active and one of its invitations read
            // (speed01's missions take any of four).
            let exact = (0u32..1 << (reads.len() + 1)).all(|bits| {
                let a = bits & 1 != 0;
                let read = |f: &Fact| {
                    reads
                        .iter()
                        .position(|r| r == f)
                        .map(|i| bits & (2 << i) != 0)
                };
                let value = condition.evaluate(|f| if f == active { Some(a) } else { read(&f) });
                matches!(value, Ok(v) if v == (a && bits >> 1 != 0))
            });
            if !exact {
                return Err(Failure::ProfileConfig);
            }
            fields.push(field);
        }
        self.narrative = Some(Narrative(std::sync::Arc::new(content), fields));
        Ok(self)
    }
    /// Attach the installed debug-print Hide events (bounded).
    pub fn with_debug_hides(mut self, hides: Vec<(u32, u32)>) -> Result<Self, Failure> {
        if hides.len() > MAX_DEBUG_HIDES {
            return Err(Failure::ProfileConfig);
        }
        self.debug_hides = hides;
        Ok(self)
    }
    /// Attach the installed completion fires (bounded).
    pub fn with_completion_fires(
        mut self,
        fires: BTreeMap<u64, Vec<nfs_content::logic_events::CompletionFire>>,
    ) -> Result<Self, Failure> {
        if fires.len() > MAX_COMPLETION_OBJECTIVES
            || fires.values().any(|rows| {
                rows.is_empty() || rows.len() > nfs_content::logic_events::MAX_COMPLETION_FIRES
            })
        {
            return Err(Failure::ProfileConfig);
        }
        self.completion_fires = fires;
        Ok(self)
    }
    pub fn load(path: &Path) -> Result<Self, Failure> {
        Ok(Self::from_definition(
            data::Content::load(path).map_err(parse_error)?,
        ))
    }
    pub fn from_json(v: &Json) -> Result<Self, Failure> {
        Ok(Self::from_definition(
            data::Content::from_json(v).map_err(parse_error)?,
        ))
    }
    fn from_definition(value: data::Content) -> Self {
        Self {
            catalog: Catalog {
                definition: value.catalog,
            },
            construction: entities::Construction::from_definition(value.construction),
            settings: value.settings,
            speed_list_bypass: value.speed_list_bypass,
            debug_hides: Vec::new(),
            completion_fires: BTreeMap::new(),
            messages: None,
            tutorials: None,
            presence: None,
            pursuit: None,
            chapter_notifications: None,
            collectibles: None,
            activities: None,
            objective_delays: Vec::new(),
            gated_delays: Vec::new(),
            level_gated_delays: Vec::new(),
            power_gates: Vec::new(),
            rep_lulls: Vec::new(),
            guarded_invitations: Vec::new(),
            objective_results: Vec::new(),
            dual_results: Vec::new(),
            pursuit_completions: Vec::new(),
            garage_composites: Vec::new(),
            narrative: None,
        }
    }
}
/// Bound on attached garage composites (the installed build has two
/// chapter-end composites: build01 and build02).
const MAX_GARAGE_COMPOSITES: usize = 16;
/// Bound on debug-print Hide events (the supported build has 113).
const MAX_DEBUG_HIDES: usize = 1024;
const MAX_COMPLETION_OBJECTIVES: usize = 1024;
fn restore_objective(
    loaded: &Loaded,
    id: u64,
    initial: &data::Expr,
    settings: Settings,
) -> Result<Objective, Failure> {
    Ok(
        match (
            int_cell(loaded, OBJECTIVES, id, ACTIVE)?,
            int_cell(loaded, OBJECTIVES, id, COMPLETED)?,
        ) {
            (Some(active), Some(completed)) => Objective {
                active: active > 0,
                completed: completed > 0,
            },
            _ => Objective {
                active: initial.initial(settings),
                completed: false,
            },
        },
    )
}
fn int_cell(loaded: &Loaded, table: u32, id: u64, column: u32) -> Result<Option<i32>, Failure> {
    if !loaded.has_cell(table, id, column) {
        return Ok(None);
    }
    match loaded
        .tables()
        .get(&table)
        .and_then(|t| t.rows.get(&id))
        .and_then(|row| row.get(&column))
    {
        Some(Value::Int(v)) => Ok(Some(*v)),
        _ => Err(Failure::ProfileConfig),
    }
}

#[cfg(test)]
pub(crate) mod tests;
