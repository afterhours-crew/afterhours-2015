// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The replicated side of free-roam activities (`activity_runs` runs the
//! host model): each run's game mode, its state logics and calls, the
//! activity instance's set-controlled logics, the synchronized values and
//! the networked events, built by `crate::activities::replication` on the
//! path owned events use. The host model stays authoritative: replication
//! follows its events, and a refused creation or a full queue leaves the
//! run on the host without its client presentation (logged).
//!
//! Every state change is one host frame (E1285, the eleven official
//! activity runs: creations, deletions and calls of a transition share one
//! frame; the calls name only the game mode):
//! - launch: the game mode with the participant in its initial state, the
//!   participant's in-game-mode logic, the initial state's logics, the
//!   mode's leave and restart logics and the done-set logic created; the
//!   launch logic, the gate's add-to-set logic and the participant's last
//!   cooldown logic deleted; no call. The launcher's method 4 and the
//!   root's `OnStarted` rows follow as plain calls from the next tick, so
//!   they queue behind the membership changes the launch causes (official
//!   +0.8–1.1 s, behind 126 membership leaves);
//! - each state change: method 1 on the state left, method 0 on the state
//!   entered (speed runs at the main state's start: then the DNF deadline,
//!   then the car ID), the left state's logics deleted and the entered
//!   state's created; leaving the main state for the outro or the
//!   disqualified state also deletes the leave and restart logics;
//! - speed-run checkpoints: the DNF deadline, then the progress;
//! - the end (outro or disqualified stopwatch): the left state's method 1,
//!   for a passed run result reporting's methods 0 and 1, Final method 0
//!   and the root's release (method 1); the state's and the in-game-mode
//!   logics deleted, the cooldown logic (and a first completion's
//!   screenshot logic) created. The frame goes in the stopwatch's tick
//!   (E1285: 7 of 7 passes); the durable result is requested from the same
//!   tick and never holds it;
//! - the client acknowledges every release with `s0 m0 [mode,
//!   participant]` (E1288 census: 109 of 109 root releases in six official
//!   decodes, 14–53 ms later; E1285's activity modes 11 of 11 in 16–31 ms):
//!   its game mode's `Finished` state sends the `GameModeEntity::finished`
//!   method object (client state callback 0x14404a1f0 → 0x144048bf0 with
//!   the object at +0x200), and the official server registers handlers for
//!   client methods 0 and 8 (0x14405e780, 0x1440605b0). The host deletes
//!   the mode one or two frames after that. The official departure calls
//!   (root 7, Final 1, the
//!   root state's 0, root 4) follow the deletion and name a deleted ghost,
//!   which the client drops without effect (client trace: a call whose
//!   reference resolves to null returns at 0x14411cb07); the session here
//!   refuses calls to an unbound ghost, so they are not sent. Without the
//!   acknowledgement the mode goes after `RELEASE_FALLBACK_S` with a WARN;
//! - the countdown holds the car with the countdown's scripted-input AI
//!   goal on the participant's Actor, released when the countdown ends;
//! - the in-run leave and restart choices (the client's logic events on the
//!   mode's `leaveeventlogic`/`restarteventlogic`, the event path's) and the
//!   DNF time-out end the run the way the event path's exits do: the
//!   DNF-triggered (or DNF) transition, the state left, Final, the root's
//!   abandon and release, the participant's logics deleted at once.
use super::*;
use crate::activities::{
    Event, View,
    replication::{Facts, Modes, Role},
};
use crate::collectibles::Presence;
use crate::event_logic::Value;
use nfs_content::events::activities::{DRIFT_CORNER_TIMEOUT, LogicOwner, SPEED_RUN_LAUNCH};
use nfs_world::{
    game_mode::{Arguments, Leave},
    participants::HostRpc,
    scoring::reports::{Binding as ReportBinding, Kind as ReportKind, Report},
};

/// Local policy: the game mode is removed this long after the root's
/// release when the client sends no leave request. The official client
/// acknowledges every release 14–53 ms after it (109 of 109 root releases
/// in six decodes; its `Finished` state sends `GameModeEntity::finished`,
/// see the module comment), so taking this path is a failure signal (WARN,
/// `fallback=true`).
const RELEASE_FALLBACK_S: f64 = 10.;
/// `participantincooldownlogic` lives 10 s, or until the participant's next
/// game mode is created (E1285: deleted at release +10,000 ms, or in the
/// next mode's creation frame in DC-c/e/f; the event path's `COOLDOWN_MS`).
const COOLDOWN_S: f64 = 10.;
/// Minimum interval between the drift chain's property updates (the
/// scoring flush interval).
const CHAIN_INTERVAL_S: f64 = 0.1;
/// Bound on queued client inputs.
const MAX_INPUTS: usize = 16;
const ADD_TO_SET: &str = "gameplay/activities/addparticipanttosetlogic";
const RESTART_LOGIC: &str = "gameplay/gamemodes/restarteventlogic";
const LEAVE_LOGIC: &str = "gameplay/gamemodes/leaveeventlogic";
const SCREENSHOT_LOGIC: &str = "gameplay/activities/activityscreenshotlogic";
/// `activityscreenshotlogic`'s Delay 5 (0.5 s from its init) sets its Bool
/// false into the accessor on the screenshot channel's link -2135405960,
/// the link its spawner's `TriggeredPredicate` reads: the logic ends itself
/// (E1285: 491–502 ms).
const SCREENSHOT_SECONDS: f64 = 0.5;

/// How a run left its game mode before its result.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Exit {
    Leave,
    Restart,
    TimedOut,
}
const REMOVE_ON_EXIT: &str = "gameplay/activities/removeparticipantwhenexitingvolumelogic";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Countdown,
    Main,
    Outro,
    Disqualified,
    Final,
}

/// One participant's replicated run.
#[derive(Clone, Debug)]
struct Live {
    key: u32,
    game_mode: u16,
    phase: Phase,
    /// Live logic ghosts by `ActivityMode::logics` index.
    logics: BTreeMap<usize, u16>,
    /// The main logic's collision query. A speed run keeps an unanswered
    /// binding through its outro to recognize a report still in flight.
    collision: Option<ReportBinding>,
    /// When the root released the participant.
    released: Option<f64>,
    /// The drift chain last sent, and when.
    chain: Option<(i32, f64)>,
    /// The countdown's AI goals on the participant's Actor.
    goals: Vec<u16>,
    /// An exit chosen before the result.
    exit: Option<Exit>,
    /// The DNF transition's deadline while the main state runs.
    deadline: Option<f64>,
    /// The participant's in-game-mode logic.
    in_mode: Option<u16>,
    /// The launch time, until the launcher call and the started rows went.
    announce: Option<f64>,
    /// The outro passed its target (its result is reported).
    completed: bool,
    /// A first completion: the end frame creates the screenshot logic.
    first: bool,
    /// The outro's or disqualified state's stopwatch fired: the end frame
    /// goes from this tick's replication pass.
    ending: bool,
    /// A collected repeat's main logic was created with its target pending
    /// (-1) at this time: the main state's `ServerSpeedWallOutput` arrival
    /// gives it the own best in a later frame (Math 41/32; E1285 DC-c:
    /// created -1, the own best 11,439 300 ms later).
    wall_due: Option<f64>,
}

#[derive(Clone, Debug)]
pub(super) enum Input {
    Leave {
        participant: u16,
        game_mode: u16,
    },
    /// The main logic's collision query report: the firing evaluator's
    /// weight (official: speed run 50, drift corner 1) and the object hit.
    Collision {
        participant: u16,
        value: i32,
        reference: Option<u16>,
    },
    /// The in-run menu's leave (false) or restart (true) choice.
    Choice {
        participant: u16,
        restart: bool,
    },
}

pub(super) enum ActivityCall {
    Queue(Input),
    /// The speed run already finished when its main-logic report arrived.
    FinishedCollision,
}

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    live: BTreeMap<u16, Live>,
    /// The activity instances' logics outside a game mode, by (participant,
    /// activity, logic index).
    scene: BTreeMap<(u16, u32, usize), u16>,
    inputs: VecDeque<Input>,
    /// Live screenshot logics and when they end, by (participant, activity).
    screenshots: BTreeMap<(u16, u32), (u16, f64)>,
    /// Each participant's live cooldown logic and when it ends.
    cooldowns: BTreeMap<u16, (u16, f64)>,
    /// The synchronized values each live activity logic was last given, by
    /// ghost and serializer: updates carry only the changed fields.
    sent: BTreeMap<u16, BTreeMap<usize, Value>>,
    /// Game modes removed without the client's leave request.
    fallbacks: u64,
}
impl State {
    pub(super) fn queue(&mut self, input: Input) {
        if self.inputs.len() >= MAX_INPUTS {
            tracing::warn!(?input, "activity mode input queue full; dropped");
            return;
        }
        self.inputs.push_back(input);
    }
    /// The live game mode of `participant`, if any.
    #[cfg(test)]
    pub(super) fn game_mode(&self, participant: u16) -> Option<u16> {
        self.live.get(&participant).map(|l| l.game_mode)
    }
    #[cfg(test)]
    pub(super) fn logic(&self, participant: u16, index: usize) -> Option<u16> {
        self.live.get(&participant)?.logics.get(&index).copied()
    }
    #[cfg(test)]
    pub(super) fn goals(&self, participant: u16) -> Vec<u16> {
        self.live
            .get(&participant)
            .map(|l| l.goals.clone())
            .unwrap_or_default()
    }
    #[cfg(test)]
    pub(super) fn screenshot(&self, participant: u16, key: u32) -> Option<u16> {
        self.screenshots.get(&(participant, key)).map(|s| s.0)
    }
    #[cfg(test)]
    pub(super) fn in_mode(&self, participant: u16) -> Option<u16> {
        self.live.get(&participant)?.in_mode
    }
    #[cfg(test)]
    pub(super) fn cooldown(&self, participant: u16) -> Option<u16> {
        self.cooldowns.get(&participant).map(|c| c.0)
    }
    #[cfg(test)]
    pub(super) fn scene_logic(&self, participant: u16, key: u32, index: usize) -> Option<u16> {
        self.scene.get(&(participant, key, index)).copied()
    }
    /// Game modes removed by the release fallback (each a missing leave).
    #[cfg(test)]
    pub(super) fn fallbacks(&self) -> u64 {
        self.fallbacks
    }
    /// A scene logic outside a game mode, as this lane's pass leaves it.
    #[cfg(test)]
    pub(super) fn insert_scene_logic_for_test(
        &mut self,
        participant: u16,
        key: u32,
        index: usize,
        ghost: u16,
    ) {
        self.scene.insert((participant, key, index), ghost);
    }
    /// `participant`'s live notification logics (`activitynotificationplb`
    /// of a drift gate or a speed run's notification area) whose area
    /// volume `member` no longer holds. This lane's next pass would delete
    /// them; a collectible cinematic deletes them in its creation frame
    /// instead (E1285 vista 1: deleted with the mode's creation; the
    /// SR-007 speed-run notification created at 2,659,333 likewise went in
    /// a vista mode's creation frame), through `forget_scene_logics`.
    pub(super) fn left_gate_notifications(
        &self,
        content: &crate::activities::Content,
        participant: u16,
        member: &dyn Fn(nfs_content::events::discovery::Endpoint) -> bool,
    ) -> Vec<((u16, u32, usize), u16)> {
        let Some(modes) = content.modes() else {
            return vec![];
        };
        self.scene
            .iter()
            .filter(|&(&(p, key, index), _)| {
                p == participant
                    && notification_of(content, modes, key, index)
                        .is_some_and(|(volume, _)| !member(volume))
            })
            .map(|(&at, &ghost)| (at, ghost))
            .collect()
    }
    /// Forget scene logics another lane deleted.
    pub(super) fn forget_scene_logics(&mut self, keys: &[(u16, u32, usize)]) {
        for at in keys {
            if let Some(ghost) = self.scene.remove(at) {
                self.sent.remove(&ghost);
            }
        }
    }
}

fn section(records: Vec<replication::Record>, deleted: Vec<u16>) -> Section {
    Section {
        float_bits: None,
        flag: false,
        deleted,
        setup: (!records.is_empty()).then_some(Setup::Packed {
            tag: None,
            width: None,
            axes: [None; 3],
        }),
        records,
    }
}

/// The calls after the countdown's method 1 and the waypoints state's
/// method 0 at the main state's start: the DNF deadline (method 0 with its
/// time), then the car ID (E1285 SR-a..d at +4,001: `s2 m1, s7 m0, s8 m0,
/// s7 m3`).
pub(super) fn main_start(deadline: Option<f64>, car: Option<u32>) -> Vec<(Role, u32, Arguments)> {
    deadline
        .map(|deadline| (Role::Dnf, 0, Arguments::time(deadline)))
        .into_iter()
        .chain(car.map(|car| (Role::Main, 3, Arguments::Word(car))))
        .collect()
}

/// Which notification area of an activity a notification logic serves.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Area {
    /// A drift corner's gate, by index.
    Gate(usize),
    /// A speed run's notification area.
    SpeedRun,
}

/// The notification area whose `activitynotificationplb` is `key`'s logic
/// `index`, if any: its volume and which area it is.
fn notification_of(
    content: &crate::activities::Content,
    modes: &Modes,
    key: u32,
    index: usize,
) -> Option<(nfs_content::events::discovery::Endpoint, Area)> {
    let activity = content.activity(key)?;
    activity
        .gates
        .iter()
        .enumerate()
        .map(|(gate, g)| (g.volume, Area::Gate(gate)))
        .chain(
            activity
                .notification
                .iter()
                .map(|n| (n.volume, Area::SpeedRun)),
        )
        .find(|(volume, _)| modes.notification_logic(key, *volume) == Some(index))
}

/// A scene-owned logic's values: the run's, and for a notification logic
/// its flag: a drift gate's whether the participant is in the gate's set
/// (inside facing it), a speed run area's the host model's facing flag
/// (false before a sample arrived).
fn scene_facts(
    runs: &crate::activities::Runs,
    content: &crate::activities::Content,
    modes: &Modes,
    participant: u16,
    key: u32,
    index: usize,
) -> Facts {
    Facts {
        facing: notification_of(content, modes, key, index).map(|(_, area)| match area {
            Area::Gate(gate) => runs.in_gate(participant, key, gate),
            Area::SpeedRun => runs.notification_facing(participant, key).unwrap_or(false),
        }),
        ..facts(runs, content, participant, key, 0, true)
    }
}

/// Whether the participant's run is in a collected activity's main state:
/// its main logic's target waits for the wall output (Math 41/32).
fn wall_pending(
    runs: &crate::activities::Runs,
    content: &crate::activities::Content,
    p: u16,
) -> bool {
    matches!(
        runs.view(content, p),
        Some(View::Main { standing, .. }) if standing.collected
    )
}

/// What a run's synchronized values present, from the host model. `wall`:
/// the main state's `ServerSpeedWallOutput` has arrived; before it a
/// collected run's main target is -1 (Math 41 drift, Math 32 speed run:
/// `authored·¬collected + wall·(collected ∧ arrived) − (collected ∧
/// ¬arrived)`).
pub(super) fn facts(
    runs: &crate::activities::Runs,
    content: &crate::activities::Content,
    participant: u16,
    key: u32,
    chain: i32,
    wall: bool,
) -> Facts {
    let mut facts = Facts {
        wrong_direction: runs.wrong_direction(participant, key),
        event_rep: content.activity(key).map_or(0, |a| a.event_rep),
        chain,
        family: content.activity(key).map(|a| a.family),
        ..Facts::default()
    };
    let Some(activity) = content.activity(key) else {
        return facts;
    };
    match runs.view(content, participant) {
        Some(View::Main { standing, .. }) if activity.key == key => {
            facts.collected = standing.collected;
            // Before the wall arrives a collected run's target is -1
            // (the wall term is not yet set).
            let shown = if standing.collected && !wall {
                crate::activities::Standing {
                    best: None,
                    ..standing
                }
            } else {
                standing
            };
            facts.target = Some(crate::activities::target(activity, shown));
        }
        Some(View::Outro {
            record,
            standing,
            passed,
            ..
        }) => {
            facts.collected = standing.collected;
            facts.target = Some(crate::activities::target(activity, standing));
            facts.record = Some(record);
            facts.passed = Some(passed);
            // The best compare against the own wall row (an empty one reads
            // 0.0): always present.
            facts.new_best = Some(crate::activities::new_best(record, standing.best, passed));
        }
        _ => {}
    }
    facts
}

impl PlayerListener {
    /// A client call on a replicated activity: the leave request on its game
    /// mode, or a collision report on its main logic's query. `Ok(None)`
    /// for any other call.
    pub(super) fn activity_mode_input(
        &self,
        players: &Players,
        body: nfs_protocol::world::BitSpan<'_>,
    ) -> Result<Option<ActivityCall>, replication::Error> {
        let live = &self.activity_runs.replication().live;
        if live.is_empty() {
            return Ok(None);
        }
        for (&participant, run) in live {
            if let Some(binding) = &run.collision {
                if run.phase == Phase::Outro {
                    if binding.is_retired_collision(
                        players,
                        HOST_SELECTOR as u8,
                        self.persona,
                        body,
                    )? {
                        return Ok(Some(ActivityCall::FinishedCollision));
                    }
                    continue;
                }
                match binding.receive(players, HOST_SELECTOR as u8, self.persona, body, |_| true)? {
                    Some(Report::Collision { value, reference }) => {
                        return Ok(Some(ActivityCall::Queue(Input::Collision {
                            participant,
                            value,
                            reference,
                        })));
                    }
                    Some(_) => return Ok(None),
                    None => {}
                }
            }
        }
        let Ok(Some(leave)) = Leave::decode(body) else {
            return Ok(None);
        };
        // Keyed on this connection's own participant: another player's
        // participant or mode is never this run's.
        Ok(live
            .iter()
            .find(|(p, run)| **p == leave.participant && run.game_mode == leave.game_mode)
            .map(|(&participant, run)| {
                ActivityCall::Queue(Input::Leave {
                    participant,
                    game_mode: run.game_mode,
                })
            }))
    }

    /// A client logic event on a replicated run's leave or restart logic
    /// (entity 1, the event path's `LEAVE`/`RESTART`): the in-run choice.
    pub(super) fn activity_mode_choice(
        &self,
        message: &nfs_world::logic::Message,
    ) -> Option<Input> {
        let nfs_world::logic::Message::Reached { event, target, .. } = message else {
            return None;
        };
        let restart = match *event {
            super::events::RESTART => true,
            super::events::LEAVE => false,
            _ => return None,
        };
        if target.entity != 1 {
            return None;
        }
        let modes = self.progression.as_ref()?.activities.as_ref()?.modes()?;
        self.activity_runs
            .replication()
            .live
            .iter()
            .find_map(|(&participant, run)| {
                let wanted = modes
                    .logic_named(run.key, if restart { RESTART_LOGIC } else { LEAVE_LOGIC })?;
                (run.logics.get(&wanted) == Some(&target.ghost)).then_some(Input::Choice {
                    participant,
                    restart,
                })
            })
    }

    /// Queue `entries` when they fit; false (logged) when they do not.
    fn queue_activity_entries(&mut self, entries: Vec<(Section, Vec<HostRpc>)>) -> bool {
        // An entry's calls go on the wire ahead of its section, so a call
        // naming an object its own entry creates (an outro's screenshot
        // fire, say) moves to an entry of its own right after the creation.
        let mut ordered = Vec::with_capacity(entries.len());
        for (section, calls) in entries {
            let created: BTreeSet<u16> = section
                .records
                .iter()
                .filter(|r| r.initial.is_some())
                .map(|r| r.id)
                .collect();
            if calls
                .iter()
                .any(|c| c.objects().iter().any(|id| created.contains(id)))
            {
                ordered.push((section, vec![]));
                ordered.push((self::section(vec![], vec![]), calls));
            } else {
                ordered.push((section, calls));
            }
        }
        let entries = ordered;
        if entries.len() > MAX_PENDING.saturating_sub(self.outbound.entries.len()) {
            tracing::warn!(
                producer = "activity replication",
                entries = entries.len(),
                "activity replication dropped; entry queue full"
            );
            return false;
        }
        self.queue_entries(entries);
        true
    }

    /// One transition's frame: its creations, deletions and calls as one
    /// entry (E1285). An entry the session frame cannot carry is split,
    /// the deletions and calls first, the creations packed after them.
    fn activity_frame(
        &mut self,
        records: Vec<replication::Record>,
        deleted: Vec<u16>,
        calls: Vec<HostRpc>,
    ) -> bool {
        let whole = section(records.clone(), deleted.clone());
        if entry_admitted(&whole, &calls) {
            return self.queue_activity_entries(vec![(whole, calls)]);
        }
        tracing::debug!(
            records = records.len(),
            deleted = deleted.len(),
            calls = calls.len(),
            "activity frame split; larger than one session frame"
        );
        let mut entries = vec![];
        let (mut held, mut gone, mut before) = (vec![], deleted, calls);
        for record in records {
            held.push(record);
            if !entry_admitted(&section(held.clone(), gone.clone()), &before) && held.len() > 1 {
                let record = held.pop().expect("pushed above");
                entries.push((
                    section(std::mem::take(&mut held), std::mem::take(&mut gone)),
                    std::mem::take(&mut before),
                ));
                held.push(record);
            }
        }
        entries.push((section(held, gone), before));
        self.queue_activity_entries(entries)
    }

    /// Delete ghosts in a section of their own: it waits only for earlier
    /// calls naming them (or the lane before it), not for unrelated calls.
    fn queue_activity_deletion(&mut self, gone: Vec<u16>) {
        if gone.is_empty() {
            return;
        }
        if self.outbound.sections.len() < MAX_PENDING {
            self.outbound.push_section(section(vec![], gone));
        } else {
            self.queue_activity_entries(vec![(section(vec![], gone), vec![])]);
        }
    }

    /// Create `indices` of `key` for `participant`; the values each was
    /// given are recorded for the later updates.
    #[allow(clippy::too_many_arguments)]
    fn spawn_activity_logics(
        &mut self,
        modes: &Modes,
        key: u32,
        indices: &[usize],
        participant: u16,
        game_mode: Option<u16>,
        facts: &Facts,
        sent: &mut BTreeMap<u16, BTreeMap<usize, Value>>,
    ) -> Result<Vec<(usize, replication::Record)>, replication::Error> {
        let mut out = Vec::with_capacity(indices.len());
        for &index in indices {
            let creation = modes.logic(
                key,
                index,
                self.players.objects(),
                participant,
                game_mode,
                facts,
            )?;
            let record = self
                .players
                .spawn_entities(vec![creation], modes.creation_content())?
                .remove(0);
            sent.insert(
                record.id,
                modes.values(key, index, facts).into_iter().collect(),
            );
            out.push((index, record));
        }
        Ok(out)
    }

    /// A new main logic's collision query: its report binding. The logic is
    /// created querying and the query starts at its init (no Begin call:
    /// E1285 sent none on any of eleven main logics).
    fn activity_collision(
        &self,
        modes: &Modes,
        key: u32,
        index: usize,
        ghost: u16,
    ) -> Result<Option<ReportBinding>, replication::Error> {
        let Some(serializer) = modes.collision_query(key, index) else {
            return Ok(None);
        };
        ReportBinding::new(&self.players, ghost, serializer, ReportKind::Collision).map(Some)
    }

    /// The participant's presence logic of `kind`, if the content has it.
    fn activity_presence(
        &mut self,
        content: &crate::activities::Content,
        kind: Presence,
        participant: u16,
    ) -> Result<Option<replication::Record>, replication::Error> {
        content.spawn_presence(&mut self.players, kind, participant)
    }

    /// Replicate one host-model event of a participant's run. `chain`: the
    /// drift core's running chain this tick (a drift main logic created at
    /// the launch carries it).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn replicate_activity(
        &mut self,
        runs: &crate::activities::Runs,
        replicated: &mut State,
        content: &crate::activities::Content,
        participant: u16,
        event: Event,
        chain: i32,
        now: f64,
    ) -> Result<(), replication::Error> {
        let Some(modes) = content.modes() else {
            return Ok(());
        };
        match event {
            Event::WrongDirection { key, .. } => {
                let Some(index) = modes.scene_logic(key, SPEED_RUN_LAUNCH) else {
                    return Ok(());
                };
                if let Some(&ghost) = replicated.scene.get(&(participant, key, index)) {
                    let facts = facts(runs, content, participant, key, 0, true);
                    self.update_activity_logic(
                        modes,
                        key,
                        index,
                        ghost,
                        &facts,
                        &mut replicated.sent,
                    )?;
                }
            }
            Event::Launched { key } => {
                self.activity_launch(
                    modes,
                    runs,
                    replicated,
                    content,
                    participant,
                    key,
                    chain,
                    now,
                )?;
            }
            Event::Started { key } => {
                let car = self
                    .world_cars
                    .iter()
                    .find(|(_, (p, ready))| *p == participant && *ready)
                    .map(|(&car, _)| car)
                    .and_then(|car| self.event_car_id(car));
                let Some(live) = replicated.live.get_mut(&participant) else {
                    return Ok(());
                };
                if live.key != key || live.phase != Phase::Countdown {
                    return Ok(());
                }
                let deadline = modes.dnf_timeout(key).map(|t| now + f64::from(t));
                if car.is_none() {
                    tracing::warn!(
                        participant,
                        key,
                        "speed-run car without a blueprint; car ID not sent"
                    );
                }
                let extra = main_start(deadline, car);
                self.activity_state_change(
                    modes,
                    runs,
                    content,
                    replicated,
                    participant,
                    Role::Countdown,
                    (Role::Main, Phase::Main),
                    extra,
                    now,
                )?;
                if let Some(live) = replicated.live.get_mut(&participant) {
                    live.deadline = deadline;
                }
            }
            Event::Checkpoint {
                key,
                passed,
                time_ms,
            } => {
                let Some(live) = replicated.live.get(&participant) else {
                    return Ok(());
                };
                let checkpoints = content.activity(key).map_or(0, |a| a.checkpoints.len());
                if live.key != key || checkpoints == 0 || passed == 0 {
                    return Ok(());
                }
                let mut calls = vec![];
                // The renewed DNF deadline first, then the progress (E1285:
                // every crossing's `s8 m0` precedes its `s7 m2`).
                let deadline = live
                    .deadline
                    .and(modes.dnf_timeout(key))
                    .map(|t| now + f64::from(t));
                if let Some(deadline) = deadline {
                    calls.push(HostRpc::GameMode(modes.state_call(
                        key,
                        self.players.objects(),
                        live.game_mode,
                        Role::Dnf,
                        0,
                        Some(participant),
                        Arguments::time(deadline),
                    )?));
                }
                // The race form (`race_progress`): the checkpoint crossed,
                // the next one (wrapping), the seconds since the main
                // state's start and the lap the next one belongs to.
                let next = passed % checkpoints;
                calls.push(HostRpc::GameMode(modes.state_call(
                    key,
                    self.players.objects(),
                    live.game_mode,
                    Role::Main,
                    2,
                    Some(participant),
                    Arguments::Progress {
                        passed: (passed - 1) as u32,
                        next: next as u32,
                        seconds: (time_ms as f32 / 1000.).to_bits(),
                        lap: 1 + u32::from(next == 0),
                    },
                )?));
                if let Some(live) = replicated.live.get_mut(&participant) {
                    live.deadline = deadline;
                }
                self.queue_activity_entries(vec![(section(vec![], vec![]), calls)]);
            }
            Event::Finished { key, .. } => {
                let Some(live) = replicated.live.get(&participant) else {
                    return Ok(());
                };
                if live.key != key || live.phase != Phase::Main {
                    return Ok(());
                }
                self.activity_state_change(
                    modes,
                    runs,
                    content,
                    replicated,
                    participant,
                    Role::Main,
                    (Role::Outro, Phase::Outro),
                    vec![],
                    now,
                )?;
                // A first completion's outro takes the screenshot (Math 47:
                // passed and not collected before, CompareBool 21 OnTrue),
                // and its end creates the screenshot logic.
                let facts = facts(runs, content, participant, key, 0, true);
                let first = facts.passed == Some(true) && !facts.collected;
                let live = replicated
                    .live
                    .get_mut(&participant)
                    .ok_or(replication::Error::Shape)?;
                live.first = first;
                if first {
                    let mut fires = vec![];
                    for (&index, &ghost) in &live.logics {
                        fires.extend(modes.screenshot(key, index, ghost));
                    }
                    if !fires.is_empty() {
                        self.queue_activity_entries(vec![(
                            section(vec![], vec![]),
                            fires.into_iter().map(HostRpc::Event).collect(),
                        )]);
                    }
                }
            }
            Event::Disqualified { key, .. } => {
                let Some(live) = replicated.live.get(&participant) else {
                    return Ok(());
                };
                if live.key != key {
                    return Ok(());
                }
                let from = match live.phase {
                    Phase::Countdown => Role::Countdown,
                    Phase::Main => Role::Main,
                    _ => return Ok(()),
                };
                self.activity_state_change(
                    modes,
                    runs,
                    content,
                    replicated,
                    participant,
                    from,
                    (Role::Disqualified, Phase::Disqualified),
                    vec![],
                    now,
                )?;
            }
            Event::Completed { key, .. } => {
                if let Some(live) = replicated.live.get_mut(&participant)
                    && live.key == key
                    && live.phase == Phase::Outro
                {
                    live.completed = true;
                }
            }
            Event::Missed { .. } => {}
            Event::Ended { key } => {
                let Some(live) = replicated.live.get_mut(&participant) else {
                    return Ok(());
                };
                if live.key != key || live.phase == Phase::Final {
                    return Ok(());
                }
                // The end frame goes from the replication pass of this tick
                // (E1285: at the outro stopwatch in 7 of 7 passes); the
                // durable request queued from the same tick never holds it.
                live.ending = true;
            }
        }
        Ok(())
    }

    /// The launch frame (E1285, all eleven runs: one host frame).
    #[allow(clippy::too_many_arguments)]
    fn activity_launch(
        &mut self,
        modes: &Modes,
        runs: &crate::activities::Runs,
        replicated: &mut State,
        content: &crate::activities::Content,
        participant: u16,
        key: u32,
        chain: i32,
        now: f64,
    ) -> Result<(), replication::Error> {
        let Some(roles) = modes.roles(key) else {
            return Ok(());
        };
        if replicated.live.contains_key(&participant) {
            return Err(replication::Error::Shape);
        }
        let world = self.players.objects();
        let creation = modes.game_mode(key, world, participant, now)?;
        let record = self
            .players
            .spawn_entities(vec![creation], modes.creation_content())?
            .remove(0);
        let game_mode = record.id;
        let mut records = vec![record];
        let mut deleted = vec![];
        // The participant's previous cooldown yields to the new mode.
        if let Some((cooldown, _)) = replicated.cooldowns.remove(&participant)
            && self.players.objects().get(cooldown).is_some()
        {
            deleted.push(cooldown);
        }
        let in_mode = self.activity_presence(content, Presence::InMode, participant)?;
        let in_mode_id = in_mode.as_ref().map(|r| r.id);
        records.extend(in_mode);
        let initial = roles.countdown.unwrap_or(roles.main);
        let mut indices = modes.owned(key, LogicOwner::State(initial));
        indices.extend(modes.owned(key, LogicOwner::GameMode));
        // A drift corner's main state is the initial one: its logic carries
        // the core's chain after the launch tick, and a collected repeat's
        // target waits for the wall output.
        let main = roles.countdown.is_none();
        let wall_due = (main && wall_pending(runs, content, participant)).then_some(now);
        let facts = facts(runs, content, participant, key, chain, wall_due.is_none());
        let created = self.spawn_activity_logics(
            modes,
            key,
            &indices,
            participant,
            Some(game_mode),
            &facts,
            &mut replicated.sent,
        )?;
        let mut live = Live {
            key,
            game_mode,
            phase: if roles.countdown.is_some() {
                Phase::Countdown
            } else {
                Phase::Main
            },
            logics: BTreeMap::new(),
            collision: None,
            released: None,
            chain: main.then_some((chain, now)),
            goals: vec![],
            exit: None,
            deadline: None,
            in_mode: in_mode_id,
            announce: Some(now),
            completed: false,
            first: false,
            ending: false,
            wall_due,
        };
        for (index, record) in created {
            if let Some(binding) = self.activity_collision(modes, key, index, record.id)? {
                live.collision = Some(binding);
            }
            live.logics.insert(index, record.id);
            records.push(record);
        }
        // The done set's logic comes with the launch; the launch set's and
        // the gate set's logics and every notification logic go (E1285:
        // `speedrunlaunchlogic`, `activitynotificationplb` and
        // `addparticipanttosetlogic` deleted in the launch frame; no speed
        // run's notification was alive at a launch, 0 of 4).
        if let Some(index) = modes.scene_logic(key, REMOVE_ON_EXIT)
            && !replicated.scene.contains_key(&(participant, key, index))
        {
            for (index, record) in self.spawn_activity_logics(
                modes,
                key,
                &[index],
                participant,
                None,
                &facts,
                &mut replicated.sent,
            )? {
                replicated
                    .scene
                    .insert((participant, key, index), record.id);
                records.push(record);
            }
        }
        let leaving: Vec<(u16, u32, usize)> = replicated
            .scene
            .keys()
            .copied()
            .filter(|&(p, k, index)| {
                p == participant
                    && ((k == key
                        && [SPEED_RUN_LAUNCH, ADD_TO_SET]
                            .iter()
                            .any(|b| modes.scene_logic(key, b) == Some(index)))
                        || notification_of(content, modes, k, index).is_some())
            })
            .collect();
        for at in leaving {
            if let Some(ghost) = replicated.scene.remove(&at)
                && self.players.objects().get(ghost).is_some()
            {
                deleted.push(ghost);
            }
        }
        // The countdown holds the car (its AI control's goal).
        if let Some(countdown) = roles.countdown {
            let goals = modes.held(key, countdown)?;
            if !goals.is_empty() {
                let held = self.players.start_controlled_goals(
                    HOST_SELECTOR as u8,
                    self.persona,
                    participant,
                    goals,
                )?;
                live.goals = held[..held.len().saturating_sub(1)]
                    .iter()
                    .map(|r| r.id)
                    .collect();
                records.extend(held);
            }
        }
        if !deleted.is_empty() {
            self.players.remove_entities(&deleted)?;
        }
        tracing::info!(
            participant,
            key,
            game_mode,
            logics = ?live.logics,
            in_mode = ?live.in_mode,
            deleted = ?deleted,
            "activity game mode created"
        );
        replicated.live.insert(participant, live);
        self.activity_frame(records, deleted, vec![]);
        Ok(())
    }

    /// Leave one state and enter another, as one frame: the calls, the left
    /// state's logics deleted and the entered state's created.
    #[allow(clippy::too_many_arguments)]
    fn activity_state_change(
        &mut self,
        modes: &Modes,
        runs: &crate::activities::Runs,
        content: &crate::activities::Content,
        replicated: &mut State,
        participant: u16,
        from: Role,
        (to, phase): (Role, Phase),
        extra: Vec<(Role, u32, Arguments)>,
        now: f64,
    ) -> Result<(), replication::Error> {
        let live = replicated
            .live
            .get_mut(&participant)
            .ok_or(replication::Error::Shape)?;
        let (key, game_mode) = (live.key, live.game_mode);
        let roles = modes.roles(key).ok_or(replication::Error::Unsupported)?;
        let world = self.players.objects();
        let p = Some(participant);
        let mut calls = vec![
            HostRpc::GameMode(modes.state_call(
                key,
                world,
                game_mode,
                from,
                1,
                p,
                Arguments::None,
            )?),
            HostRpc::GameMode(modes.state_call(
                key,
                world,
                game_mode,
                to,
                0,
                p,
                Arguments::None,
            )?),
        ];
        for (role, method, arguments) in extra {
            calls.push(HostRpc::GameMode(
                modes.state_call(key, world, game_mode, role, method, p, arguments)?,
            ));
        }
        let state_of = |role: Role| match role {
            Role::Countdown => roles.countdown,
            Role::Main => Some(roles.main),
            Role::Outro => Some(roles.outro),
            Role::Disqualified => Some(roles.disqualified),
            Role::Reporting => Some(roles.reporting),
            Role::Final => Some(roles.final_state),
            Role::Root | Role::RootState | Role::Dnf | Role::DnfTriggered => None,
        };
        let mut leaving: Vec<usize> = state_of(from)
            .map(|s| modes.owned(key, LogicOwner::State(s)))
            .unwrap_or_default();
        // The main state's end also ends the in-run choices (E1285: the
        // leave and restart logics deleted in the outro's and the
        // disqualified state's creation frame).
        if from == Role::Main && matches!(to, Role::Outro | Role::Disqualified) {
            leaving.extend(modes.owned(key, LogicOwner::GameMode));
        }
        let mut gone: Vec<u16> = leaving
            .iter()
            .filter_map(|i| live.logics.remove(i))
            .collect();
        if leaving
            .iter()
            .any(|&i| modes.collision_query(key, i).is_some())
            && !(to == Role::Outro
                && content
                    .activity(key)
                    .is_some_and(|a| a.family == nfs_content::events::activities::Family::SpeedRun))
        {
            live.collision = None;
        }
        live.phase = phase;
        if to != Role::Main {
            live.deadline = None;
        }
        // The main logic created here waits for the wall output when the
        // run is a collected repeat; leaving the main state ends the wait.
        live.wall_due =
            (to == Role::Main && wall_pending(runs, content, participant)).then_some(now);
        let wall = live.wall_due.is_none();
        let goals = if from == Role::Countdown {
            std::mem::take(&mut live.goals)
        } else {
            vec![]
        };
        let entering: Vec<usize> = state_of(to)
            .map(|s| modes.owned(key, LogicOwner::State(s)))
            .unwrap_or_default();
        let mut records = vec![];
        gone.retain(|g| self.players.objects().get(*g).is_some());
        if !gone.is_empty() {
            self.players.remove_entities(&gone)?;
        }
        // The release deletes the goals itself.
        if let Some((cleared, goals)) = self.release_activity_goals(participant, goals) {
            records.push(cleared);
            gone.extend(goals);
        }
        let facts = facts(runs, content, participant, key, 0, wall);
        let created = self.spawn_activity_logics(
            modes,
            key,
            &entering,
            participant,
            Some(game_mode),
            &facts,
            &mut replicated.sent,
        )?;
        let live = replicated
            .live
            .get_mut(&participant)
            .ok_or(replication::Error::Shape)?;
        for (index, record) in created {
            if let Some(binding) = self.activity_collision(modes, key, index, record.id)? {
                live.collision = Some(binding);
            }
            live.logics.insert(index, record.id);
            records.push(record);
        }
        tracing::info!(participant, key, ?from, ?to, "activity state changed");
        self.activity_frame(records, gone, calls);
        Ok(())
    }

    /// The run's end frame (E1285, one host frame each): the state left
    /// (method 1), result reporting's methods 0 and 1 for a passed outro,
    /// Final method 0 and the root's release; the state's remaining logics
    /// and the in-game-mode logic deleted; the cooldown logic, and a first
    /// completion's screenshot logic, created. The screenshot logic follows
    /// the host model (passed and not collected before, Math 47), not the
    /// commit: the official end frame came at the outro's stopwatch in 7 of
    /// 7 passes, with its screenshot logic (E1285).
    fn activity_end(
        &mut self,
        modes: &Modes,
        runs: &crate::activities::Runs,
        content: &crate::activities::Content,
        replicated: &mut State,
        participant: u16,
        now: f64,
    ) -> Result<(), replication::Error> {
        let live = replicated
            .live
            .get_mut(&participant)
            .ok_or(replication::Error::Shape)?;
        let (key, gm) = (live.key, live.game_mode);
        let world = self.players.objects();
        let p = Some(participant);
        let call = |role, method, reference| {
            modes
                .state_call(key, world, gm, role, method, reference, Arguments::None)
                .map(HostRpc::GameMode)
        };
        let mut calls = vec![];
        match live.phase {
            Phase::Countdown => calls.push(call(Role::Countdown, 1, p)?),
            Phase::Main => calls.push(call(Role::Main, 1, p)?),
            Phase::Outro => calls.push(call(Role::Outro, 1, p)?),
            Phase::Disqualified => calls.push(call(Role::Disqualified, 1, p)?),
            Phase::Final => return Ok(()),
        }
        if live.phase == Phase::Outro && live.completed {
            calls.push(call(Role::Reporting, 0, p)?);
            calls.push(call(Role::Reporting, 1, p)?);
        }
        calls.push(call(Role::Final, 0, p)?);
        calls.push(call(Role::Root, 1, None)?);
        let screenshot = live.phase == Phase::Outro && live.completed && live.first;
        let mut gone: Vec<u16> = std::mem::take(&mut live.logics).into_values().collect();
        gone.extend(live.in_mode.take());
        let goals = std::mem::take(&mut live.goals);
        live.collision = None;
        live.deadline = None;
        live.ending = false;
        live.wall_due = None;
        live.phase = Phase::Final;
        live.released = Some(now);
        let mut records = vec![];
        gone.retain(|g| self.players.objects().get(*g).is_some());
        if !gone.is_empty() {
            self.players.remove_entities(&gone)?;
        }
        // The release deletes the goals itself.
        if let Some((cleared, goals)) = self.release_activity_goals(participant, goals) {
            records.push(cleared);
            gone.extend(goals);
        }
        if screenshot {
            records.extend(self.activity_screenshot(
                modes,
                runs,
                content,
                replicated,
                participant,
                key,
                now,
            )?);
        }
        if let Some(record) = self.activity_presence(content, Presence::Cooldown, participant)? {
            replicated
                .cooldowns
                .insert(participant, (record.id, now + COOLDOWN_S));
            records.push(record);
        }
        tracing::info!(participant, key, game_mode = gm, deleted = ?gone, "activity released");
        self.activity_frame(records, gone, calls);
        Ok(())
    }

    /// A first completion's screenshot logic (its predicate spawner follows
    /// the persistence's `OnSet`, set in the result-reporting state of the
    /// end frame), for its 0.5 s.
    #[allow(clippy::too_many_arguments)]
    fn activity_screenshot(
        &mut self,
        modes: &Modes,
        runs: &crate::activities::Runs,
        content: &crate::activities::Content,
        replicated: &mut State,
        participant: u16,
        key: u32,
        now: f64,
    ) -> Result<Option<replication::Record>, replication::Error> {
        let Some(index) = modes.scene_logic(key, SCREENSHOT_LOGIC) else {
            return Ok(None);
        };
        if replicated.screenshots.contains_key(&(participant, key)) {
            return Ok(None);
        }
        let facts = facts(runs, content, participant, key, 0, true);
        let created = self.spawn_activity_logics(
            modes,
            key,
            &[index],
            participant,
            None,
            &facts,
            &mut replicated.sent,
        )?;
        Ok(created.into_iter().next().map(|(_, record)| {
            replicated
                .screenshots
                .insert((participant, key), (record.id, now + SCREENSHOT_SECONDS));
            record
        }))
    }

    /// Property updates for a live logic's synchronized values: only the
    /// fields whose value changed since the logic was last given one, all in
    /// one update (E1285: a drift chain update carries only the chain; DC-c's
    /// target update carries the target and the chain change made with it).
    fn update_activity_logic(
        &mut self,
        modes: &Modes,
        key: u32,
        index: usize,
        ghost: u16,
        facts: &Facts,
        sent: &mut BTreeMap<u16, BTreeMap<usize, Value>>,
    ) -> Result<(), replication::Error> {
        use replication::entity::Update as EntityUpdate;
        let given = sent.entry(ghost).or_default();
        let values: Vec<(usize, Value)> = modes
            .values(key, index, facts)
            .into_iter()
            .filter(|(serializer, value)| given.get(serializer) != Some(value))
            .collect();
        if values.is_empty() {
            return Ok(());
        }
        let Some(replication::Update::Entity { binding, .. }) =
            self.players.objects().get(ghost).map(|o| &o.current)
        else {
            return Err(replication::Error::TypeMismatch);
        };
        let binding = binding.clone();
        let count = modes.layout(key, index).map_or(0, |l| l.fields.len());
        let mut fields = vec![None; count];
        for (serializer, value) in &values {
            *fields
                .get_mut(*serializer)
                .ok_or(replication::Error::Bound)? = Some(match *value {
                Value::Bool(v) => EntityUpdate::BoolProperty(Some(v)),
                Value::Int(v) => EntityUpdate::I32Property(Some(v)),
                Value::Float(v) => EntityUpdate::FloatProperty(Some(v.to_bits())),
            });
        }
        let changed = self
            .players
            .change(ghost, replication::Update::Entity { binding, fields })?;
        given.extend(values);
        if let Some(record) = changed {
            // A value change rides the replication queue like the scoring
            // flush's, so it never holds the scoring and event advances
            // that wait for the entry queue; behind a pending entry (its
            // creation, perhaps) it keeps the entry order instead.
            if self.outbound.entries.is_empty() && self.outbound.sections.len() < MAX_PENDING {
                self.outbound.push_section(section(vec![record], vec![]));
            } else {
                self.queue_activity_entries(vec![(section(vec![record], vec![]), vec![])]);
            }
        }
        Ok(())
    }

    /// Per tick: client inputs, the launch announcements, the runs' ends,
    /// the release fallback, the presence and screenshot logics' ends, the
    /// drift chain's value and the activity instances' set-controlled
    /// logics.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn advance_activity_replication(
        &mut self,
        runs: &mut crate::activities::Runs,
        replicated: &mut State,
        content: &crate::activities::Content,
        inside: &dyn Fn(u16, nfs_content::events::discovery::Endpoint) -> bool,
        blocked: &dyn Fn(u16) -> bool,
        drift: &BTreeMap<u16, crate::activities::Drift>,
        now: f64,
    ) -> Result<Vec<(u16, Event)>, replication::Error> {
        let Some(modes) = content.modes() else {
            return Ok(vec![]);
        };
        let mut events = vec![];
        // Client inputs: collisions disqualify the running main state; a
        // leave ends a released game mode.
        while let Some(input) = replicated.inputs.pop_front() {
            match input {
                Input::Collision {
                    participant,
                    value,
                    reference,
                } => {
                    // One report per main logic: the binding goes with it.
                    let Some(live) = replicated
                        .live
                        .get_mut(&participant)
                        .filter(|l| l.collision.is_some())
                    else {
                        tracing::debug!(participant, value, "activity collision report ignored");
                        continue;
                    };
                    live.collision = None;
                    let reported = runs.collision(content, participant);
                    tracing::info!(
                        participant,
                        value,
                        ?reference,
                        disqualified = !reported.is_empty(),
                        "activity collision reported"
                    );
                    events.extend(reported.into_iter().map(|e| (participant, e)));
                }
                Input::Choice {
                    participant,
                    restart,
                } => {
                    let exit = if restart { Exit::Restart } else { Exit::Leave };
                    self.activity_exit(modes, runs, content, replicated, participant, exit, now)?;
                }
                Input::Leave {
                    participant,
                    game_mode,
                } => {
                    match replicated.live.get(&participant) {
                        Some(live) if live.game_mode == game_mode && live.released.is_some() => {
                            self.activity_left(replicated, participant, false)?;
                        }
                        // Before the release (the official client never
                        // sends one), or a repeat after the deletion.
                        _ => tracing::debug!(
                            participant,
                            game_mode,
                            "activity leave request ignored; no released mode"
                        ),
                    }
                }
            }
        }
        // The DNF transition's time-out.
        let expired: Vec<u16> = replicated
            .live
            .iter()
            .filter(|(_, l)| l.phase == Phase::Main && l.deadline.is_some_and(|d| now >= d))
            .map(|(&p, _)| p)
            .collect();
        for participant in expired {
            self.activity_exit(
                modes,
                runs,
                content,
                replicated,
                participant,
                Exit::TimedOut,
                now,
            )?;
        }
        // The launcher learns its game mode and the root's `OnStarted`
        // rows fire, from the tick after the launch frame.
        let announced: Vec<u16> = replicated
            .live
            .iter()
            .filter(|(_, l)| l.announce.is_some_and(|at| now > at))
            .map(|(&p, _)| p)
            .collect();
        for participant in announced {
            let live = &replicated.live[&participant];
            let (key, gm) = (live.key, live.game_mode);
            let mut calls = vec![HostRpc::GameMode(modes.launcher_call(
                key,
                self.players.objects(),
                gm,
            )?)];
            calls.extend(modes.started(key, gm).into_iter().map(HostRpc::Event));
            if calls.len()
                > nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.outbound.rpcs.len())
            {
                continue;
            }
            self.outbound.extend_rpcs(calls);
            if let Some(live) = replicated.live.get_mut(&participant) {
                live.announce = None;
            }
        }
        // The runs' ends, in their stopwatch's tick.
        let ending: Vec<u16> = replicated
            .live
            .iter()
            .filter(|(_, l)| l.ending)
            .map(|(&p, _)| p)
            .collect();
        for participant in ending {
            self.activity_end(modes, runs, content, replicated, participant, now)?;
        }
        let fallback: Vec<u16> = replicated
            .live
            .iter()
            .filter(|(_, l)| l.released.is_some_and(|at| now - at >= RELEASE_FALLBACK_S))
            .map(|(&p, _)| p)
            .collect();
        for participant in fallback {
            replicated.fallbacks = replicated.fallbacks.saturating_add(1);
            tracing::warn!(
                producer = "activity release",
                participant,
                fallback = true,
                reason = "no leave request",
                "activity game mode without a leave request; removed"
            );
            self.activity_left(replicated, participant, true)?;
        }
        // Presence and screenshot logics that ended.
        let mut ended = vec![];
        replicated.cooldowns.retain(|_, (ghost, until)| {
            let keep = now < *until;
            if !keep {
                ended.push(*ghost);
            }
            keep
        });
        replicated.screenshots.retain(|_, (ghost, until)| {
            let keep = now < *until;
            if !keep {
                ended.push(*ghost);
            }
            keep
        });
        ended.retain(|g| self.players.objects().get(*g).is_some());
        if !ended.is_empty() {
            self.players.remove_entities(&ended)?;
            self.queue_activity_deletion(ended);
        }
        // The drift chain value due in this pass, if any: a changed value
        // once the flush interval has passed since the last one sent.
        let chain_due = |p: u16, l: &Live| {
            let value = drift.get(&p)?.chain;
            l.chain
                .is_none_or(|(sent, at)| sent != value && now - at >= CHAIN_INTERVAL_S)
                .then_some(value)
        };
        // A collected repeat's main target, once the wall output arrived:
        // the frame after the main logic's creation (official DC-c: +300 ms,
        // the server's wall query; offline the store is local). A chain
        // change due in the same pass joins it in one update, as in DC-c
        // (its +300 ms update carries chain 555 with the target 11,439;
        // E1288 grounding check, appendix 54); otherwise only the target
        // changes.
        let arrived: Vec<(u16, u32, usize, u16, i32, bool)> = replicated
            .live
            .iter()
            .filter(|(_, l)| l.phase == Phase::Main && l.wall_due.is_some_and(|at| now > at))
            .filter_map(|(&p, l)| {
                let main = modes.roles(l.key)?.main;
                let index = *modes.owned(l.key, LogicOwner::State(main)).first()?;
                let ghost = *l.logics.get(&index)?;
                let (chain, due) = match chain_due(p, l) {
                    Some(value) => (value, true),
                    None => (l.chain.map_or(0, |c| c.0), false),
                };
                Some((p, l.key, index, ghost, chain, due))
            })
            .collect();
        for (participant, key, index, ghost, chain, due) in arrived {
            if let Some(live) = replicated.live.get_mut(&participant) {
                live.wall_due = None;
            }
            let facts = facts(runs, content, participant, key, chain, true);
            self.update_activity_logic(modes, key, index, ghost, &facts, &mut replicated.sent)?;
            if due && let Some(live) = replicated.live.get_mut(&participant) {
                live.chain = Some((chain, now));
            }
        }
        // The drift main logic's chain.
        let chains: Vec<(u16, u32, usize, u16, i32)> = replicated
            .live
            .iter()
            .filter(|(_, l)| l.phase == Phase::Main)
            .filter_map(|(&p, l)| {
                let value = chain_due(p, l)?;
                let main = modes.roles(l.key)?.main;
                let index = *modes.owned(l.key, LogicOwner::State(main)).first()?;
                let ghost = *l.logics.get(&index)?;
                Some((p, l.key, index, ghost, value))
            })
            .collect();
        for (participant, key, index, ghost, value) in chains {
            let wall = replicated
                .live
                .get(&participant)
                .is_none_or(|l| l.wall_due.is_none());
            let facts = facts(runs, content, participant, key, value, wall);
            self.update_activity_logic(modes, key, index, ghost, &facts, &mut replicated.sent)?;
            if let Some(live) = replicated.live.get_mut(&participant) {
                live.chain = Some((value, now));
            }
        }
        // The instances' set-controlled logics.
        let participants: BTreeSet<u16> = self
            .players
            .player_participants()
            .filter(|&p| {
                self.players
                    .owns_participant(HOST_SELECTOR as u8, self.persona, p)
            })
            .collect();
        // A participant gone with its world: its objects go with it.
        let departed: Vec<u16> = replicated
            .live
            .keys()
            .chain(replicated.cooldowns.keys())
            .chain(replicated.screenshots.keys().map(|(p, _)| p))
            .copied()
            .filter(|p| !participants.contains(p))
            .collect::<BTreeSet<u16>>()
            .into_iter()
            .collect();
        for participant in departed {
            let mut gone = vec![];
            if let Some(live) = replicated.live.remove(&participant) {
                gone.extend(live.logics.values().copied());
                gone.extend(live.goals.iter().copied());
                gone.extend(live.in_mode);
                gone.push(live.game_mode);
            }
            gone.extend(replicated.cooldowns.remove(&participant).map(|c| c.0));
            replicated.screenshots.retain(|(p, _), (ghost, _)| {
                let keep = *p != participant;
                if !keep {
                    gone.push(*ghost);
                }
                keep
            });
            gone.retain(|g| self.players.objects().get(*g).is_some());
            if !gone.is_empty() {
                tracing::info!(participant, deleted = ?gone, "activity objects of a departed participant deleted");
                self.players.remove_entities(&gone)?;
                self.queue_activity_deletion(gone);
            }
        }
        // The notification flags follow the facing test while the
        // participant stays inside the area (leaving deletes the logic
        // below); a change goes as an update of the flag alone.
        let flags: Vec<(u16, u32, usize, u16)> = replicated
            .scene
            .iter()
            .filter(|&(&(p, key, index), _)| {
                notification_of(content, modes, key, index)
                    .is_some_and(|(volume, _)| inside(p, volume))
            })
            .map(|(&(p, key, index), &ghost)| (p, key, index, ghost))
            .collect();
        for (participant, key, index, ghost) in flags {
            let facts = scene_facts(runs, content, modes, participant, key, index);
            self.update_activity_logic(modes, key, index, ghost, &facts, &mut replicated.sent)?;
        }
        let mut wanted: BTreeSet<(u16, u32, usize)> = BTreeSet::new();
        for &participant in &participants {
            let in_mode = replicated.live.contains_key(&participant);
            for activity in content.activities() {
                let key = activity.key;
                let sets = runs.sets(content, participant, key, now);
                // `driftcornerlaunchlogic` is server-only (no synchronized,
                // RPC or client-realm entity; E1285: 0 of 7 drift launches
                // replicated it): the host model runs its delay.
                let launch = activity.family == nfs_content::events::activities::Family::SpeedRun
                    && inside(participant, activity.volume)
                    && !blocked(participant)
                    && !sets.done;
                for (blueprint, member) in [
                    (SPEED_RUN_LAUNCH, launch),
                    (REMOVE_ON_EXIT, sets.done),
                    // Deleted with the launch (the notification's deinit
                    // leaves the area set); back when the participant's
                    // mode is gone and it still faces the gate.
                    (ADD_TO_SET, sets.gated && !in_mode),
                    (DRIFT_CORNER_TIMEOUT, sets.armed),
                ] {
                    if member && let Some(index) = modes.scene_logic(key, blueprint) {
                        wanted.insert((participant, key, index));
                    }
                }
                // Each notification area's logic (drift gates, the speed
                // run's area) while the participant is inside it and not in
                // a mode (E1285: created on the area's entry report, deleted
                // on its exit report and in the launch frame; 7 speed-run
                // notifications, none alive at a launch).
                for volume in activity.notification_volumes() {
                    if inside(participant, volume)
                        && !blocked(participant)
                        && !in_mode
                        && let Some(index) = modes.notification_logic(key, volume)
                    {
                        wanted.insert((participant, key, index));
                    }
                }
            }
        }
        let gone: Vec<(u16, u32, usize)> = replicated
            .scene
            .keys()
            .filter(|k| !wanted.contains(k))
            .copied()
            .collect();
        let mut deleted = vec![];
        for k in gone {
            if let Some(ghost) = replicated.scene.remove(&k)
                && self.players.objects().get(ghost).is_some()
            {
                deleted.push(ghost);
            }
        }
        if !deleted.is_empty() {
            self.players.remove_entities(&deleted)?;
            self.queue_activity_entries(vec![(section(vec![], deleted), vec![])]);
        }
        for (participant, key, index) in wanted {
            if replicated.scene.contains_key(&(participant, key, index)) {
                continue;
            }
            let facts = scene_facts(runs, content, modes, participant, key, index);
            let created = self.spawn_activity_logics(
                modes,
                key,
                &[index],
                participant,
                None,
                &facts,
                &mut replicated.sent,
            )?;
            for (index, record) in created {
                replicated
                    .scene
                    .insert((participant, key, index), record.id);
                self.queue_activity_entries(vec![(section(vec![record], vec![]), vec![])]);
            }
        }
        // The values given to logics that no longer exist.
        let world = self.players.objects();
        replicated
            .sent
            .retain(|ghost, _| world.get(*ghost).is_some());
        Ok(events)
    }

    /// The client acknowledged the release (or the fallback ran): the game
    /// mode and its remaining logics deleted in a section of their own, in
    /// the next frame the lane allows (E1285: +102…+201 ms after the
    /// release). No departure call: see the module comment.
    fn activity_left(
        &mut self,
        replicated: &mut State,
        participant: u16,
        fallback: bool,
    ) -> Result<(), replication::Error> {
        let Some(live) = replicated.live.remove(&participant) else {
            return Ok(());
        };
        let mut gone: Vec<u16> = live.logics.values().copied().collect();
        gone.extend(live.in_mode);
        gone.push(live.game_mode);
        gone.retain(|g| self.players.objects().get(*g).is_some());
        self.players.remove_entities(&gone)?;
        tracing::info!(
            participant,
            key = live.key,
            game_mode = live.game_mode,
            deleted = ?gone,
            exit = ?live.exit,
            fallback,
            "activity game mode left"
        );
        self.queue_activity_deletion(gone);
        Ok(())
    }

    /// Release the countdown's goals: the Actor's cleared record and the
    /// goals to delete, for the frame that releases them (the event path's
    /// release).
    fn release_activity_goals(
        &mut self,
        participant: u16,
        goals: Vec<u16>,
    ) -> Option<(replication::Record, Vec<u16>)> {
        if goals.is_empty() {
            return None;
        }
        match self.players.release_controlled_goals(
            HOST_SELECTOR as u8,
            self.persona,
            participant,
            &goals,
        ) {
            Ok(cleared) => Some((cleared, goals)),
            Err(error) => {
                tracing::warn!(
                    producer = "activity replication",
                    participant,
                    ?error,
                    ?goals,
                    "activity goals not released"
                );
                None
            }
        }
    }

    /// A run leaves before its result (the in-run choices and the DNF
    /// time-out), the way the event path's exits do: the DNF-triggered
    /// transition (method 0) for a choice or the DNF transition (method 1)
    /// for the time-out, method 1 on the countdown or main state left,
    /// Final method 0, the root's abandon (method 3) unless restarting and
    /// its release (method 1); in the same frame the participant's logics
    /// and goals go and the in-game-mode logic gives way to the cooldown
    /// logic, as in every official in-run exit (5 of 5 owned-event exits:
    /// E994, MRO, E1285; no official activity exit exists). The game mode
    /// stays until the client leaves it. A repeated choice, or one after
    /// the release, changes nothing. A choice during a speed run's finish
    /// hold still finds the main state: the run ends without a result,
    /// REP or durable request (the leave and restart logics live until the
    /// main state's end, E1285 SR-c).
    #[allow(clippy::too_many_arguments)]
    fn activity_exit(
        &mut self,
        modes: &Modes,
        runs: &mut crate::activities::Runs,
        content: &crate::activities::Content,
        replicated: &mut State,
        participant: u16,
        exit: Exit,
        now: f64,
    ) -> Result<(), replication::Error> {
        let Some(live) = replicated.live.get_mut(&participant) else {
            return Ok(());
        };
        if live.exit.is_some() || live.released.is_some() || live.ending {
            return Ok(());
        }
        let (key, gm) = (live.key, live.game_mode);
        let world = self.players.objects();
        let p = Some(participant);
        let call = |role, method, reference| {
            modes
                .state_call(key, world, gm, role, method, reference, Arguments::None)
                .map(HostRpc::GameMode)
        };
        let mut calls = vec![];
        if exit == Exit::TimedOut {
            calls.push(call(Role::Dnf, 1, p)?);
        } else if modes.roles(key).is_some_and(|r| r.dnf_triggered.is_some()) {
            calls.push(call(Role::DnfTriggered, 0, p)?);
        }
        match live.phase {
            Phase::Countdown => calls.push(call(Role::Countdown, 1, p)?),
            Phase::Main => calls.push(call(Role::Main, 1, p)?),
            _ => {}
        }
        calls.push(call(Role::Final, 0, p)?);
        if exit != Exit::Restart {
            calls.push(call(Role::Root, 3, p)?);
        }
        calls.push(call(Role::Root, 1, None)?);
        let mut gone: Vec<u16> = std::mem::take(&mut live.logics).into_values().collect();
        gone.extend(live.in_mode.take());
        let goals = std::mem::take(&mut live.goals);
        live.collision = None;
        live.deadline = None;
        live.wall_due = None;
        live.exit = Some(exit);
        live.released = Some(now);
        live.phase = Phase::Final;
        runs.abort(participant);
        let mut records = vec![];
        gone.retain(|g| self.players.objects().get(*g).is_some());
        if !gone.is_empty() {
            self.players.remove_entities(&gone)?;
        }
        // The release deletes the goals itself.
        if let Some((cleared, goals)) = self.release_activity_goals(participant, goals) {
            records.push(cleared);
            gone.extend(goals);
        }
        if let Some(record) = self.activity_presence(content, Presence::Cooldown, participant)? {
            replicated
                .cooldowns
                .insert(participant, (record.id, now + COOLDOWN_S));
            records.push(record);
        }
        tracing::info!(participant, key, ?exit, "activity exit chosen");
        self.activity_frame(records, gone, calls);
        Ok(())
    }
}
