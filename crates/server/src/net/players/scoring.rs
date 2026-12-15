// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Live scoring for owned participants: the two installed driving
//! participants are created when a participant drives in free roam, ticked
//! from its car's accepted movement, fed its decoded query reports, and
//! retired with the root disable event when it leaves free roam. An owned
//! race event keeps data acquisition, retires the free-roam driving-style
//! participant and runs the event's on the entity the race creates (E994:
//! ghost 1355 stays, 1354 goes at the start, 1605 lives from the race start
//! to the results; #138). Keeper awards become one category credit per bank,
//! committed by the storage exchange; the committed snapshot refreshes the
//! REP presentation fields.
//!
//! Replication of scoring state is coalesced: property changes are merged per
//! entity and flushed as one section at a bounded rate when the queue has
//! room, so the driving traffic and the send window are never starved.
use super::*;
use crate::scoring::input;
pub(in crate::net) use crate::scoring::input::Nitrous;
use crate::scoring::{Content, TIME_SCALE, Which};
#[cfg(test)]
use nfs_world::nitrous_fuel::Buildup;
use nfs_world::nitrous_fuel::Fuel;
use nfs_world::{
    logic::{EntityRef, Fire},
    participants::HostRpc,
    replication::{Record, section::Setup},
    scoring::events::RemoteEmission,
    scoring::{
        interpreter::{Award, Inputs, Output, Session, Vehicle},
        reports::{Binding as ReportBinding, Report},
        stats::Stats,
    },
};
use std::sync::Arc;
mod ai;
pub(super) mod drift;

/// The participant root's disable notification, which banks every category
/// (installed topology: OnDisabled forwards into the scoring prefab's bank
/// splitter; E887).
pub const ROOT_DISABLED: u32 = 0xfc4b_bbb4;
const MAX_LIVE: usize = 16;
pub(super) const MAX_QUEUED_REPORTS: usize = input::MAX_TRANSITIONS;
const MAX_PENDING_AWARDS: usize = 32;
/// Zero retire banks waiting for earlier credits.
const MAX_ZERO_BANKS: usize = 32;
/// One engine update. Elapsed time is covered in steps of this size, like
/// the client's fixed update, so short periodic delays fire once per step.
const TICK_SECONDS: f32 = 1.0 / 30.0;
/// Longest elapsed time one advance may cover; older time is dropped.
const MAX_TICK_SECONDS: f32 = 0.5;
/// Minimum interval between replication flushes of coalesced scoring state.
const FLUSH_INTERVAL_MS: u64 = 100;
/// Coalesced records waiting for a flush (one per live entity at most, plus
/// reputation fields); more than this means the queue never drains.
const MAX_DIRTY: usize = 64;
/// Other cars supplied to the queries per tick.
const MAX_OTHERS: usize = 64;

#[derive(Clone, Debug)]
pub(super) struct Entity {
    pub which: Which,
    pub ghost: u16,
    pub session: Session,
    pub reports: Vec<(u16, ReportBinding)>,
    /// The world time the entity started at.
    pub started_ms: u64,
}

/// Driving participants running for one participant.
const MAX_ENTITIES: usize = 3;

#[derive(Clone, Debug)]
pub(super) struct Live {
    pub car: u16,
    /// Data acquisition, then the free-roam or the event driving-style
    /// participant.
    pub entities: Vec<Entity>,
    pub last_ms: u64,
}
impl Live {
    fn entity_mut(&mut self, which: Which) -> Option<&mut Entity> {
        self.entities.iter_mut().find(|e| e.which == which)
    }
}

#[derive(Clone, Debug)]
pub(super) struct QueuedReport {
    pub participant: u16,
    pub which: Which,
    pub node: u16,
    pub report: Report,
}

/// One banked credit awaiting the durable transaction.
#[derive(Clone, Debug)]
pub(in crate::net) struct AwardRequest {
    pub participant: u16,
    pub credit: nfs_services::reputation::Scores,
    /// Retry key, stable for this credit; the store answers a repeated id
    /// without a second mutation.
    pub batch_id: u64,
    pub thresholds: nfs_services::reputation::Thresholds,
    /// The participant's runtime player index, the context of the inventory
    /// notifications that announce the credit's unlocks.
    pub player_index: Option<u32>,
    /// An owned event completion paid with this credit: its cash, earned-cash
    /// statistic and race-event record join the same transaction.
    pub event: Option<nfs_services::event_rewards::Completion>,
    /// Authored objective attributed to this owned result. Rewards commit at
    /// finish; the event's later result-reporting state completes this objective.
    pub story: Option<StoryResult>,
    /// The credit's ScoreAward calls on the Total keeper, in order. Empty for
    /// a driving bank, which calls every keeper with its category amounts.
    /// An event completion pays its REP and the awards logic's 1,000 as two
    /// calls (E1288: separate calls in 26 of 26 finishes with an award, never
    /// their sum); an activity completion pays its REP as one call (E1285,
    /// 7 of 7 passes, no category rows).
    pub grants: Vec<Grant>,
    /// A pursuit's fine taken from the bank (busted or surrendered,
    /// `nfs_services::pursuit_fines`): a request with no REP, no grants, no
    /// event and no story, committed alone; its presentation is the two
    /// updateBalance calls and no keeper call.
    pub withdrawal: Option<u32>,
}

/// What a grant pays: the event's or activity's own REP, or the awards
/// logic's award.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::net) enum GrantKind {
    Rep,
    Award,
}

/// One ScoreAward call of a credit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::net) struct Grant {
    pub kind: GrantKind,
    pub category: nfs_world::scoring::interpreter::Category,
    pub amount: i32,
}
impl Grant {
    pub fn rep(amount: i32) -> Self {
        Self {
            kind: GrantKind::Rep,
            category: nfs_world::scoring::interpreter::Category::Total,
            amount,
        }
    }
    pub fn award(amount: i32) -> Self {
        Self {
            kind: GrantKind::Award,
            category: nfs_world::scoring::interpreter::Category::Total,
            amount,
        }
    }
}

impl AwardRequest {
    /// A credit with grants pays them on the Total keeper only: one REP grant,
    /// optionally one award grant (never an award alone: official finishes
    /// always carry the REP call), amounts not negative, summing to the
    /// credit's Total, every other category 0.
    pub(in crate::net) fn check_grants(&self) -> Result<(), replication::Error> {
        use nfs_world::scoring::interpreter::Category;
        if self.grants.is_empty() {
            return Ok(());
        }
        let kinds: Vec<GrantKind> = self.grants.iter().map(|g| g.kind).collect();
        let shaped = matches!(
            kinds.as_slice(),
            [GrantKind::Rep]
                | [GrantKind::Rep, GrantKind::Award]
                | [GrantKind::Award, GrantKind::Rep]
        );
        let sum: i64 = self.grants.iter().map(|g| i64::from(g.amount)).sum();
        let credit = self.credit;
        if !shaped
            || self
                .grants
                .iter()
                .any(|g| g.amount < 0 || g.category != Category::Total)
            || sum != i64::from(credit.total)
            || [
                credit.build,
                credit.crew,
                credit.outlaw,
                credit.speed,
                credit.style,
            ]
            .iter()
            .any(|v| *v != 0)
        {
            return Err(replication::Error::Shape);
        }
        Ok(())
    }
}

/// A retire bank whose categories are all 0: no transaction, only the six
/// keeper calls with amount 0, sent once every credit queued before it has
/// committed (E1288: 82 all-zero groups in five official decodes, each
/// after a driving-style deletion; 7 of 25 non-touge finishes bank 0).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct ZeroBank {
    pub participant: u16,
    /// Credits taken before this bank may leave (`State::taken`).
    pub after: u64,
}

#[derive(Clone, Debug)]
pub(in crate::net) struct StoryResult {
    pub progression: Arc<crate::progression::Content>,
    pub objective: u64,
}

/// A committed credit: the refreshed account view and item collection.
#[derive(Debug)]
pub(in crate::net) struct Credited {
    pub loaded: Arc<crate::persistent::Loaded>,
    pub items: Arc<nfs_world::items::Collection>,
    pub replayed: bool,
    /// The REP Total the batch's own commit recorded with its id in the
    /// store, answered again by a replay, also after a restart. `None` only
    /// for a batch the store holds no Total for (applied before storage
    /// schema version 6).
    pub total: Option<i32>,
    /// Encoded Items notifications for what the credit changed, in order.
    pub notifications: Vec<Vec<u8>>,
    /// Changed roots no notification describes; the client sees them at the
    /// next inventory load.
    pub unannounced: usize,
}

/// A scoring session another host model owns, run in the world's one delay
/// walk with the players' and AI sessions (the activities' drift-corner
/// main state, `activity_runs`). Its owner numbers it from `State::delays`
/// before starting it, refreshes `inputs` (its car) and drains `outputs`;
/// each world tick runs its queries and walks its delays in the shared
/// order.
#[derive(Clone)]
pub(super) struct Hosted {
    pub session: Session,
    pub inputs: Inputs,
    /// Outputs since the owner last drained them, each with the world tick
    /// (ms) whose pass or walk produced it; at most `MAX_HOSTED_OUTPUTS`
    /// (older ones are dropped).
    pub outputs: VecDeque<(f64, Output)>,
    /// The world grid tick `PlayerListener::prime_hosted` already ran at
    /// the session's start: the world pass leaves the session out of it and
    /// of every earlier tick still due (`covered_by_prime`), and keeps its
    /// last delay entry in that tick's tail rule.
    pub primed: Option<u64>,
}
impl std::fmt::Debug for Hosted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hosted")
            .field("participant", &self.inputs.participant)
            .field("outputs", &self.outputs.len())
            .finish()
    }
}
impl Hosted {
    pub fn push(&mut self, tick_ms: f64, output: Output) {
        if output == Output::default() {
            return;
        }
        if self.outputs.len() >= MAX_HOSTED_OUTPUTS {
            self.outputs.pop_front();
        }
        self.outputs.push_back((tick_ms, output));
    }

    /// Whether the world walk of `tick_ms` is the one `prime_hosted` already
    /// ran for this session or one before it, which predates its start: the
    /// world pass runs neither on it.
    pub fn covered_by_prime(&self, tick_ms: f64) -> bool {
        self.primed.is_some_and(|tick| grid_tick(tick_ms) <= tick)
    }
}
/// Bound on undrained hosted outputs (two seconds of ticks).
const MAX_HOSTED_OUTPUTS: usize = 60;

impl PlayerListener {
    /// Run a just-started hosted session's whole update of the world grid
    /// tick due at `world_ms` (its queries and its own delays, one
    /// transaction), once, so its owner reads the value after that tick's
    /// update in the same pass: the activities' drift main logic is created
    /// with the core's chain after its launch-tick update (E1285 DC-c). The
    /// world pass then leaves the session out of that tick (its queries and
    /// the shared walk, where its last entry still counts for the tail rule)
    /// and out of any earlier tick still due, so no tick runs twice or out
    /// of order; it walks the shared order from the next tick. Priming only
    /// the queries would split the
    /// tick: its walk resets a value the queries report, which reads as a
    /// bank (installed drift corner: a 107-point bank at the launch).
    pub(super) fn prime_hosted(
        &mut self,
        participant: u16,
        world_ms: u64,
    ) -> Result<(), replication::Error> {
        let (tick, tick_ms) = grid_at(world_ms);
        let players = &self.players;
        let hosted = self
            .scoring_state
            .hosted
            .get_mut(&participant)
            .ok_or(replication::Error::Shape)?;
        if hosted.primed.is_some() {
            return Ok(());
        }
        let mut inputs = hosted.inputs.clone();
        inputs.now = tick_ms / 1000.0;
        let output = hosted
            .session
            .tick(TICK_SECONDS, &*posed(players, &inputs, tick_ms)?)
            .map_err(fail("hosted scoring launch tick"))?;
        hosted.push(tick_ms, output);
        hosted.primed = Some(tick);
        Ok(())
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    pub live: BTreeMap<u16, Live>,
    /// Sessions other host models own, by participant (`Hosted`).
    pub hosted: BTreeMap<u16, Hosted>,
    pub ai: BTreeMap<u16, ai::Live>,
    pub reported: BTreeSet<u16>,
    pub reports: Vec<QueuedReport>,
    pub pending_awards: VecDeque<AwardRequest>,
    /// Zero retire banks, each behind the credits queued before it.
    pub zero_banks: VecDeque<ZeroBank>,
    /// Credits taken for their commit so far (FIFO position of zero banks).
    pub taken: u64,
    pub sequence: u64,
    pub batch_base: u64,
    /// Records already applied to the committed world, merged per object,
    /// waiting for the next flush. A creation keeps its initial fields.
    pub dirty: BTreeMap<u16, Record>,
    pub dirty_deleted: Vec<u16>,
    pub last_flush_ms: u64,
    /// The world tick's scoring pass is running ahead of its event step: a
    /// periodic flush waits for `flush_deferred_scoring` after that step
    /// (`net::world_ticks`), so it queues behind the step's frame instead
    /// of taking the frame's host packet.
    pub periodic_after_events: bool,
    /// A periodic flush the scoring pass reached while it waited.
    pub periodic_deferred: bool,
    /// Log every synchronized change (`NFS_SCORING_TRACE`), not only flags.
    pub trace: bool,
    /// Owned nitrous fuel per world car (E920), ticked with the car's reports.
    pub nitrous: BTreeMap<u16, Nitrous>,
    /// Banked credits whose commit is outstanding. Their driving-style
    /// records and calls wait for it, so the REP total the client reads
    /// when it builds the REP ring arrives with the banked amount: official
    /// E1026 sends the award event, the driving-style update and the REP
    /// update in one frame. Client `ClientWYWScoreDisplayEntity` (handler
    /// RVA 0x044149d0, queue builder 0x044173f0) starts the ring at
    /// `TotalRep - RepRewarded`; an older total below the amount makes the
    /// first segment endless and the ring stays at level 0 (E1248).
    pub held: BTreeSet<u64>,
    pub held_rpcs: VecDeque<HostRpc>,
    /// Created entities' collision queries whose first Begin the creation
    /// already shows, by ghost (`start`, `collect_output`).
    pub folded_begins: BTreeMap<u16, BTreeSet<u16>>,
    pub held_since_ms: u64,
    /// `held_rpcs` holds a committed credit's calls, waiting for a held
    /// batch banked after it. Calls committed or released after that credit
    /// (a zero bank, a credit that is not held) queue behind them, so the
    /// keeper totals leave in commit order: the client overwrites its stored
    /// total with each call's (E1288 C4).
    pub held_committed: bool,
    /// The world's one delay order: every scoring session of every participant
    /// here (acquisition, driving style, event and AI) appends to it, and each
    /// world tick walks it once (native: one delay list per realm, 2026-11-02
    /// delay trace).
    pub delays: nfs_world::scoring::delay::Sequence,
    pub clock: Clock,
    /// Each participant's IsDrifting on its recent walks, from its
    /// acquisition session after the walk's query pass (walk index, value;
    /// oldest first, at most [`DRIFT_WALKS`]): the pursuit lane's plb
    /// drift chain reads it ([`walk_drifting`]).
    pub drifting: BTreeMap<u16, VecDeque<(u64, bool)>>,
    /// Drift contest opponents' score logics, by AI participant.
    pub drift_ai: BTreeMap<u16, drift::DriftAi>,
    /// The category totals of each participant's last retired event
    /// driving-style session as its root disable banked them, with the
    /// session's ghost (`retire`). A touge's results are built after its
    /// human's session retired at the holding entry (`events::touge`);
    /// cleared when the participant's next race creates its logics (the
    /// countdown frame, `events`) and when its next event session starts.
    pub retired_event: BTreeMap<
        u16,
        (
            u16,
            BTreeMap<nfs_content::scoring::participant_properties::Property, i32>,
        ),
    >,
}

/// The world's fixed 30 Hz scoring tick (native host: delta 1/30 per tick,
/// one delay walk per tick). Walk k runs at world time k/30 s on an absolute
/// grid, so the walks depend only on world time, never on how often or when
/// the world loop advances (the world loop's 50 ms ticks run one or two).
/// Walks behind the world clock run as catch-up, at most
/// `MAX_CATCHUP_TICKS`; older time is dropped. The first advance after the
/// clock starts or resets runs the walk at or before its own time.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Clock {
    /// The last walk index run.
    ticks: Option<u64>,
}
const TICKS_PER_SECOND: u64 = 30;
const MAX_CATCHUP_TICKS: u64 = 15;
impl Clock {
    /// World times (ms) of the walks due by `now_ms`, in order.
    fn due(&mut self, now_ms: u64) -> Vec<f64> {
        let target = now_ms.saturating_mul(TICKS_PER_SECOND) / 1000;
        let last = self
            .ticks
            .unwrap_or(target.saturating_sub(1))
            .max(target.saturating_sub(MAX_CATCHUP_TICKS));
        let due = (last + 1..=target)
            .map(|tick| tick as f64 * 1000.0 / TICKS_PER_SECOND as f64)
            .collect();
        self.ticks = Some(last.max(target));
        due
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
}
/// The walk index of a world tick time (ms) `Clock::due` returned.
pub(super) fn grid_tick(tick_ms: f64) -> u64 {
    (tick_ms * TICKS_PER_SECOND as f64 / 1000.0).round() as u64
}
/// The world time (ms) of walk `tick`.
pub(super) fn walk_ms(tick: u64) -> f64 {
    tick as f64 * 1000.0 / TICKS_PER_SECOND as f64
}
/// The walks due by `now_ms` after walk `last` (None: only the current
/// one), at most `MAX_CATCHUP_TICKS`, as `Clock::due` runs them.
pub(super) fn walks_after(last: Option<u64>, now_ms: u64) -> std::ops::RangeInclusive<u64> {
    let target = now_ms.saturating_mul(TICKS_PER_SECOND) / 1000;
    let first = last
        .map_or(target, |last| last + 1)
        .max(target.saturating_sub(MAX_CATCHUP_TICKS - 1));
    first..=target
}
/// Bound on [`State::drifting`] per participant (two world loops of walks
/// with catch-up to spare).
const DRIFT_WALKS: usize = 32;

/// The racer's IsDrifting on walk `tick` (police-r13 hooning trace): the
/// value its acquisition session's SimpleDriftScoringLogic held after that
/// walk's query pass (NosBuildup #10 DRIFTING; the plb's own instance is
/// the same computation on the same car, EBX). Without one (no live
/// acquisition session or no walk recorded), the same closed form on the
/// walk's inputs: `|v| >= 10 && |atan(lat/|fwd|)| > 0.15`, velocity from
/// the newest report by the walk and the pose a walk earlier ([`posed`]'s
/// rule; Curves #6 and #9 are zero exactly up to 0.15 rad and 2 m/s, the
/// closed form is the verifier's, f32 boundaries aside). None: no report
/// of the car by then (the query keeps its value).
pub(in crate::net::players) fn walk_drifting(
    state: &State,
    players: &Players,
    participant: u16,
    car: u16,
    tick: u64,
) -> Option<bool> {
    if let Some(&(_, drifting)) = state
        .drifting
        .get(&participant)
        .and_then(|walks| walks.iter().find(|(walk, _)| *walk == tick))
    {
        return Some(drifting);
    }
    let at = walk_ms(tick);
    let latest = players.physics_at(car, at)?;
    let mut vehicle = Vehicle::from_physics(u32::from(car), latest).ok()?;
    if let Some((pose, from)) = players.keyframed_pose_at(car, at) {
        vehicle.set_keyframed_pose(pose, from).ok()?;
    }
    crate::pursuit::tracker::is_drifting(vehicle.transform, vehicle.velocity)
}
/// The racer's measurement for the plb's road query on walk `tick`
/// (lane-frame, research note "Pursuit specification" §11.48): the speed
/// and the road network's sample at the car. TRACED 0x1446a0b10 (the
/// query's update, called by the query manager 0x14469fb90 once per update
/// walk with `dt = interval * f32(1/30)`, 0x14469fc1c-0x14469fc23): the
/// velocity is the physics component's (`movaps xmm11, [r13+0x3a0]`,
/// 0x1446a0d64: the newest report, [`Players::physics_at`]), the position
/// and the axes the road classification reads are the part pose buffer's
/// (`[r14+0x38]`, rows 0, 2 and 3 at 0x1446a0bc8-0x1446a0c28: the
/// keyframed pose a walk behind, [`Players::keyframed_pose_at`], the rule
/// [`walk_drifting`] reads). None: no report of the car by then.
pub(in crate::net::players) fn walk_road(
    players: &Players,
    car: u16,
    tick: u64,
    network: &nfs_world::scoring::road_network::Network,
) -> Option<(f32, Option<nfs_world::scoring::road::Sample>)> {
    let at = walk_ms(tick);
    let latest = players.physics_at(car, at)?;
    let mut vehicle = Vehicle::from_physics(u32::from(car), latest).ok()?;
    if let Some((pose, from)) = players.keyframed_pose_at(car, at) {
        vehicle.set_keyframed_pose(pose, from).ok()?;
    }
    let [side, _, forward, position] = vehicle.transform;
    let [x, y, z] = vehicle.velocity;
    let speed = (x * x + y * y + z * z).sqrt();
    let road = network
        .sample(
            position,
            vehicle.velocity,
            nfs_world::scoring::road_network::Heading { side, forward },
        )
        .ok()?;
    Some((speed, road))
}
/// The racer's measurement for the plb's donut and burnout queries on walk
/// `tick`: the velocity, angular velocity and controls of the newest report
/// by the walk and the pose a walk earlier, the rule every server vehicle
/// query reads (`Vehicle::set_pose`; donut 047381f0, burnout 04736170).
/// `burnout` holds the car's last burnout controls (a report without wheel
/// data keeps them). An empty sample without a report by then.
pub(in crate::net::players) fn walk_hooning(
    players: &Players,
    car: u16,
    tick: u64,
    burnout: &mut Option<nfs_world::scoring::burnout::Controls>,
) -> crate::pursuit::tracker::HoonSample {
    use crate::pursuit::tracker::{BurnoutSample, HoonSample};
    let at = walk_ms(tick);
    let Some(latest) = players.physics_at(car, at) else {
        return HoonSample::default();
    };
    let Ok(mut vehicle) = Vehicle::from_physics(u32::from(car), latest) else {
        return HoonSample::default();
    };
    if let Some((pose, from)) = players.keyframed_pose_at(car, at)
        && vehicle.set_keyframed_pose(pose, from).is_err()
    {
        return HoonSample::default();
    }
    if let Ok(controls) =
        nfs_world::scoring::burnout::Controls::from_wire(&latest.controls, *burnout)
    {
        *burnout = controls;
    }
    let [_, up, forward, _] = vehicle.transform;
    HoonSample {
        donut: vehicle
            .driver
            .map(|controls| nfs_world::scoring::donut::Sample {
                up,
                forward,
                velocity: vehicle.velocity,
                angular_velocity: vehicle.angular_velocity,
                controls,
            }),
        burnout: burnout.map(|controls| BurnoutSample {
            velocity: vehicle.velocity,
            angular_velocity: vehicle.angular_velocity,
            controls,
        }),
    }
}
/// The walk index due at world time `now_ms` (the last one `Clock::due`
/// returns for it) and its time in ms.
fn grid_at(now_ms: u64) -> (u64, f64) {
    let tick = now_ms.saturating_mul(TICKS_PER_SECOND) / 1000;
    (tick, tick as f64 * 1000.0 / TICKS_PER_SECOND as f64)
}

/// A commit that has not answered by then releases its held output.
const HOLD_LIMIT_MS: u64 = 2_000;

#[cfg(test)]
mod flush_tests {
    use super::super::PlayerListener;
    use nfs_world::replication::{Record, Update, player_view};

    fn record(id: u16) -> Record {
        Record {
            id,
            initial: None,
            update: Update::PlayerView(player_view::Update {
                base: None,
                view: None,
            }),
        }
    }

    #[test]
    fn periodic_flush_waits_for_the_session_queue_and_a_fired_event_does_not() {
        let mut listener = PlayerListener::new(806_588_082);
        listener.scoring_state.dirty.insert(7, record(7));
        listener.scoring_state.last_flush_ms = 0;
        // Interval passed, listener queue empty, but the session still holds
        // a section: the periodic flush waits and the change stays merged.
        listener.session_backlog = 1;
        listener.flush_scoring(1_000, false);
        assert!(listener.outbound.sections.is_empty());
        assert_eq!(listener.scoring_state.dirty.len(), 1);
        // A fired graph event flushes behind the queued sections anyway.
        listener.flush_scoring(1_000, true);
        assert_eq!(listener.outbound.sections.len(), 1);
        assert!(listener.scoring_state.dirty.is_empty());
        // Structure never waits for the session queue: a deletion (like a
        // creation) flushes at once, so no host call overtakes its object.
        listener.outbound.sections.clear();
        listener.scoring_state.dirty_deleted.push(9);
        listener.session_backlog = 3;
        listener.flush_scoring(1_000, false);
        assert_eq!(listener.outbound.sections.len(), 1);
        assert_eq!(listener.outbound.sections[0].deleted, vec![9]);
        // With the session queue empty again the periodic flush resumes.
        listener.outbound.sections.clear();
        listener.scoring_state.dirty.insert(8, record(8));
        listener.session_backlog = 0;
        listener.flush_scoring(1_050, false);
        assert!(
            listener.outbound.sections.is_empty(),
            "interval not yet passed"
        );
        listener.flush_scoring(1_100, false);
        assert_eq!(listener.outbound.sections.len(), 1);
        assert_eq!(listener.outbound.sections[0].records.len(), 1);
        assert_eq!(listener.outbound.sections[0].records[0].id, 8);
    }

    fn fire() -> nfs_world::participants::HostRpc {
        nfs_world::participants::HostRpc::Event(nfs_world::logic::Fire {
            events: nfs_world::logic::Events::one(3),
            player: None,
            target: nfs_world::logic::EntityRef {
                ghost: 337,
                entity: 1,
            },
        })
    }

    /// E1248: the REP ring stayed at level 0 because the banked amount
    /// arrived 190-290 ms before the REP total. A bank's records and calls
    /// now wait for its commit and leave with the committed REP fields.
    #[test]
    fn a_banked_credit_holds_its_output_until_the_commit_releases_it() {
        let mut listener = PlayerListener::new(806_588_082);
        listener.scoring_state.held.insert(5);
        listener.scoring_state.held_since_ms = 1_000;
        listener.scoring_state.dirty.insert(7, record(7));
        listener.scoring_state.held_rpcs.push_back(fire());
        // Neither the interval nor a fired event flushes a held bank.
        listener.flush_scoring(1_500, true);
        assert!(listener.outbound.sections.is_empty());
        assert!(listener.outbound.rpcs.is_empty());
        // Another batch's answer does not release this one.
        listener.release_award(4);
        assert!(listener.outbound.sections.is_empty());
        // The commit merges the REP record, then both leave together, the
        // records ahead of the calls.
        listener.scoring_state.dirty.insert(9, record(9));
        listener.release_award(5);
        assert_eq!(listener.outbound.sections.len(), 1);
        let ids: Vec<u16> = listener.outbound.sections[0]
            .records
            .iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(ids, [7, 9]);
        assert_eq!(listener.outbound.rpcs.len(), 1);
        assert!(listener.scoring_state.held_rpcs.is_empty());
        // A repeated answer is a no-op.
        listener.release_award(5);
        assert_eq!(listener.outbound.sections.len(), 1);
        assert_eq!(listener.outbound.rpcs.len(), 1);
    }

    #[test]
    fn structure_flushes_through_a_hold_and_an_unanswered_commit_times_out() {
        let mut listener = PlayerListener::new(806_588_082);
        listener.scoring_state.held.insert(6);
        listener.scoring_state.held_since_ms = 2_000;
        listener.scoring_state.dirty_deleted.push(11);
        listener.flush_scoring(2_100, false);
        assert_eq!(
            listener.outbound.sections.len(),
            1,
            "a deletion never waits"
        );
        listener.outbound.sections.clear();
        listener.scoring_state.dirty.insert(8, record(8));
        listener.scoring_state.held_rpcs.push_back(fire());
        listener.flush_scoring(3_999, true);
        assert!(listener.outbound.sections.is_empty());
        listener.flush_scoring(2_000 + super::HOLD_LIMIT_MS, false);
        assert_eq!(listener.outbound.sections.len(), 1);
        assert_eq!(listener.outbound.rpcs.len(), 1);
        assert!(listener.scoring_state.held.is_empty());
        // The late answer finds nothing held.
        listener.release_award(6);
        assert_eq!(listener.outbound.sections.len(), 1);
    }
}

/// An outro end's section, marked by its stamp for its Speedwall progress
/// (`events::event_outro_done`, `flush_owned`), takes no later deletion,
/// whether or not it holds a cooldown.
#[cfg(test)]
mod speedwall_join_tests {
    use super::super::PlayerListener;
    use super::packed;

    fn sections_after_join(marked: bool) -> usize {
        let mut listener = PlayerListener::new(806_588_082);
        let stamp = listener
            .outbound
            .push_marked_section(packed(Vec::new(), vec![40]));
        if marked {
            listener.speedwall_sections.insert(
                stamp,
                nfs_world::speedwall::Progress {
                    score_bits: 0,
                    time_ms_bits: 0,
                    rep_bits: 0,
                    position: 1,
                    event_id: 1,
                    vehicle: b"ID_CAR_TEST".to_vec(),
                },
            );
        }
        listener.outbound.push_section(packed(Vec::new(), vec![41]));
        listener.join_choice_section(1);
        listener.outbound.sections.len()
    }

    // Proposal: event-pursuit-instance-game-mode.md PUR-REL-004 (the Speedwall section's marking)
    #[test]
    fn a_choice_deletion_does_not_join_an_outro_ends_speedwall_section() {
        assert_eq!(sections_after_join(false), 1, "an ordinary tail takes it");
        assert_eq!(
            sections_after_join(true),
            2,
            "the Speedwall section does not"
        );
    }
}

#[cfg(test)]
mod driving_awards;

#[cfg(test)]
mod nitrous_tests {
    use super::*;
    use nfs_world::nitrous_fuel::{Boosts, Configuration, Curve};
    fn tank() -> Nitrous {
        let config = Arc::new(
            Configuration::new(
                8.0,
                Curve::new(vec![[0.0, 1.0], [2.0, 1.0]]).unwrap(),
                Curve::new(vec![[0.0, 0.0], [2.0, 0.0]]).unwrap(),
                Boosts::default(),
            )
            .unwrap(),
        );
        Nitrous {
            fuel: Fuel::full(config, 5).unwrap(),
            buildup: Buildup::default(),
            transitions: VecDeque::new(),
            last_ms: 0.0,
            clock: None,
        }
    }
    use crate::feature_steps;

    #[test]
    fn brief_taps_and_repeated_requests_preserve_transition_order() {
        let mut n = tank();
        n.request(true, 0.0, 0).unwrap();
        n.request(true, 0.0, 0).unwrap();
        n.request(false, 0.5, 500).unwrap();
        n.request(false, 0.5, 500).unwrap();
        assert_eq!(n.transitions.len(), 2);
        let start = n.transitions.pop_front().unwrap();
        let stop = n.transitions.pop_front().unwrap();
        assert!(start.engaged);
        assert!(!stop.engaged);
        assert_eq!(start.level, 1.0);
        assert!((stop.level - 7.5 / 8.0).abs() < 1e-6);
        let mut query = nfs_world::scoring::nos::Node::default();
        assert!(
            query
                .step(start)
                .unwrap()
                .contains(&nfs_world::scoring::nos::Effect::Emit(
                    nfs_world::scoring::nos::ENGAGED
                ))
        );
        assert!(
            query
                .step(stop)
                .unwrap()
                .contains(&nfs_world::scoring::nos::Effect::Emit(
                    nfs_world::scoring::nos::DISENGAGED
                ))
        );
    }

    // Executes: VEH-NOS-002
    // Spec: VEH-NOS-002
    #[test]
    fn executes_veh_nos_002() {
        use nfs_world::scoring::nos::{DISENGAGED, ENGAGED, Effect, Node};
        let feature = include_str!("../../../../../specs/vehicle/nitrous.feature");
        feature_steps::run(feature, "VEH-NOS-002", tank, |nitrous, keyword, step| {
            match (keyword, step) {
                ("Given", "the car has nitrous available in free roam") => {
                    let sample = nitrous.sample();
                    assert!(sample.capacity > 0.0 && !sample.engaged && sample.level > 0.0);
                }
                (
                    "When",
                    "the driver makes successive short presses and releases of the nitrous control",
                ) => {
                    for (engaged, ms) in [(true, 0), (false, 125), (true, 250), (false, 375)] {
                        // Repeat each state as the network can. One press still starts one burst.
                        for _ in 0..2 {
                            nitrous.request(engaged, ms as f32 / 1000.0, ms).unwrap();
                        }
                    }
                }
                ("Then", "each press starts a burst and each release ends that burst") => {
                    let mut query = Node::default();
                    let samples = nitrous.take_transitions();
                    let levels = samples.iter().map(|s| s.level).collect::<Vec<_>>();
                    assert_eq!(levels, [1.0, 7.875 / 8.0, 7.875 / 8.0, 7.75 / 8.0]);
                    let events = samples
                        .into_iter()
                        .flat_map(|s| query.step(s).unwrap())
                        .filter_map(|effect| match effect {
                            Effect::Emit(event) if event == ENGAGED || event == DISENGAGED => {
                                Some(event)
                            }
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(events, [ENGAGED, DISENGAGED, ENGAGED, DISENGAGED]);
                    assert!(!nitrous.sample().engaged);
                }
                _ => return false,
            }
            true
        });
    }

    #[test]
    fn same_batch_tap_uses_client_clock_and_samples_before_refund() {
        let mut n = tank();
        n.observe_clock(10.5, 500);
        n.request(true, 10.25, 500).unwrap();
        n.request(false, 10.375, 500).unwrap();
        assert_eq!(n.transitions.len(), 2);
        assert_eq!(n.transitions[0].level, 1.0);
        assert_eq!(n.transitions[1].level, 7.75 / 8.0);
        assert_eq!(n.fuel.fraction(), 7.875 / 8.0);
        let before = n.clone();
        n.advance_to(400.0).unwrap();
        n.advance_to(500.0).unwrap();
        assert_eq!(n, before, "scheduler must not burn the interval again");
    }

    #[test]
    fn missing_clock_counts_arrival_time_and_overflow_preserves_state() {
        let mut n = tank();
        n.request(true, 100.0, 100).unwrap();
        n.request(false, 100.1, 200).unwrap();
        assert!((n.transitions[1].level - 7.9 / 8.0).abs() < 1e-6);
        for i in 2..MAX_QUEUED_REPORTS {
            n.request(i % 2 == 0, 100.1, 200).unwrap();
        }
        let before = n.clone();
        assert!(n.request(true, 100.2, 300).is_err());
        assert_eq!(n, before);
        assert!(n.request(true, f32::NAN, 300).is_err());
        assert_eq!(n, before);
    }
}

/// Everything one advance produces, collected across sessions.
#[derive(Default)]
struct Collected {
    replies: Vec<HostRpc>,
    awards: Vec<(u16, Award)>,
    /// Participants whose driving-style session was retired with the root
    /// disable in one of the contexts E1288 C4 names (`zero_bank_retire`);
    /// an all-zero bank of theirs still sends its group.
    retired: BTreeSet<u16>,
}

/// Whether a root-disable retire of `which` sends its group when the bank is
/// all 0 (E1288 C4 scope: finish, event-start free-roam retire, abandon,
/// garage entry; official zero groups follow those deletions). The finish
/// and the event start's own step mark their retires themselves; in the
/// scoring pass these are named:
/// - the event's own driving-style session ending (abandon or DNF exit, and
///   a Restart, which retires it the same way);
/// - the free-roam session of a participant whose event started;
/// - the free-roam session at garage entry (the return's stages).
///
/// No rule names a free-roam crash, a relocation or a departure: their
/// all-zero banks send nothing, as before (free-roam driving unchanged).
fn zero_bank_retire(
    which: Which,
    stage: Option<nfs_world::participants::Stage>,
    in_event: bool,
) -> bool {
    use nfs_world::participants::Stage;
    let Some(stage) = stage else {
        // Departed: nothing to call.
        return false;
    };
    if which.is_event() {
        return true;
    }
    which == Which::Scoring
        && (in_event
            || matches!(
                stage,
                Stage::ReturningToGarage
                    | Stage::LoadingGarage
                    | Stage::EntryBlocked
                    | Stage::Customization
            ))
}

#[derive(Clone, Copy)]
struct Target {
    participant: u16,
    car: u16,
}

/// What one participant in free roam runs: both driving participants, or
/// during an owned event data acquisition plus the event driving-style
/// participant on the race's logic once that exists.
fn kinds(in_event: bool, race: Option<u16>) -> Vec<(Which, Option<u16>)> {
    let mut kinds = vec![(Which::Acquisition, None)];
    match (in_event, race) {
        (false, _) => kinds.push((Which::Scoring, None)),
        (true, Some(ghost)) => kinds.push((Which::Event, Some(ghost))),
        (true, None) => {}
    }
    kinds
}

/// The kinds with a drift family's score logic on its event entity.
fn kinds_with_logic(
    in_event: bool,
    race: Option<u16>,
    logic: Option<(Which, u16)>,
) -> Vec<(Which, Option<u16>)> {
    let mut kinds = kinds(in_event, race);
    if in_event && let Some((which, ghost)) = logic {
        kinds.push((which, Some(ghost)));
    }
    kinds
}

/// Kinds to retire (running but not wanted, or on another entity) and kinds
/// to start (wanted but not running), in participant and kind order.
#[allow(clippy::type_complexity)]
fn plan(
    desired: &BTreeMap<u16, Vec<(Which, Option<u16>)>>,
    running: &BTreeMap<u16, Vec<(Which, u16)>>,
) -> (Vec<(u16, Which)>, Vec<(u16, Which, Option<u16>)>) {
    let same = |(which, ghost): (Which, Option<u16>), (kind, entity): (Which, u16)| {
        which == kind && ghost.is_none_or(|g| g == entity)
    };
    let mut retiring = Vec::new();
    for (&participant, entities) in running {
        for &entity in entities {
            if !desired
                .get(&participant)
                .is_some_and(|kinds| kinds.iter().any(|&k| same(k, entity)))
            {
                retiring.push((participant, entity.0));
            }
        }
    }
    let mut starting = Vec::new();
    for (&participant, wanted) in desired {
        for &(which, ghost) in wanted {
            if !running
                .get(&participant)
                .is_some_and(|entities| entities.iter().any(|&e| same((which, ghost), e)))
            {
                starting.push((participant, which, ghost));
            }
        }
    }
    (retiring, starting)
}

#[cfg(test)]
mod clock_tests {
    use super::*;

    fn walks(advances: &[u64]) -> Vec<f64> {
        let mut clock = Clock::default();
        advances.iter().flat_map(|&now| clock.due(now)).collect()
    }

    #[test]
    fn walks_follow_the_absolute_thirtieth_grid_whatever_the_advances() {
        // The first advance runs the walk at or before its time.
        assert_eq!(walks(&[1_000]), [1_000.0]);
        // Ticks on the world loop's 50 ms grid run one or two walks each.
        let grid: Vec<u64> = (0..=20).map(|i| 1_000 + 50 * i).collect();
        let regular = walks(&grid);
        assert_eq!(regular.len(), 31);
        assert!(
            regular
                .windows(2)
                .all(|w| (w[1] - w[0] - 1000.0 / 30.0).abs() < 1e-9)
        );
        let mut clock = Clock::default();
        let per_tick: Vec<usize> = grid.iter().map(|&t| clock.due(t).len()).collect();
        assert!(per_tick[1..].iter().all(|&n| n == 1 || n == 2));
        // The same world time with gaps (each at most the catch-up span)
        // runs the identical walk sequence.
        assert_eq!(walks(&[1_000, 1_050, 1_400, 1_450, 1_900, 2_000]), regular);
        assert_eq!(walks(&[1_000, 1_500, 2_000]), regular);
        // A longer stall runs only the last half second of walks.
        let mut clock = Clock::default();
        clock.due(1_000);
        let due = clock.due(11_100);
        assert_eq!(due.len(), MAX_CATCHUP_TICKS as usize);
        assert!((due.last().unwrap() - 11_100.0).abs() < 1e-9);
        assert!(clock.due(11_100).is_empty());
        clock.reset();
        assert_eq!(clock.due(20_000), [20_000.0]);
        assert_eq!(clock.due(20_100).len(), 3);
    }
}

#[cfg(test)]
mod plan_tests {
    use super::*;

    #[test]
    fn an_event_keeps_acquisition_and_swaps_the_driving_style_participant() {
        let free = BTreeMap::from([(4, kinds(false, None))]);
        // Free roam starts acquisition, then the free-roam participant.
        assert_eq!(
            plan(&free, &BTreeMap::new()),
            (
                vec![],
                vec![(4, Which::Acquisition, None), (4, Which::Scoring, None)]
            )
        );
        let roaming = BTreeMap::from([(4, vec![(Which::Acquisition, 10), (Which::Scoring, 11)])]);
        assert_eq!(plan(&free, &roaming), (vec![], vec![]));
        // The event start retires only the free-roam participant (E994: 1354
        // goes, 1355 stays).
        let waiting = BTreeMap::from([(4, kinds(true, None))]);
        assert_eq!(
            plan(&waiting, &roaming),
            (vec![(4, Which::Scoring)], vec![])
        );
        // The race start runs the event participant on the race's logic.
        let acquiring = BTreeMap::from([(4, vec![(Which::Acquisition, 10)])]);
        let racing = BTreeMap::from([(4, kinds(true, Some(20)))]);
        assert_eq!(
            plan(&racing, &acquiring),
            (vec![], vec![(4, Which::Event, Some(20))])
        );
        // A new race logic (restart) replaces the session; the results retire it.
        let raced = BTreeMap::from([(4, vec![(Which::Acquisition, 10), (Which::Event, 20)])]);
        assert_eq!(plan(&racing, &raced), (vec![], vec![]));
        let again = BTreeMap::from([(4, kinds(true, Some(21)))]);
        assert_eq!(
            plan(&again, &raced),
            (vec![(4, Which::Event)], vec![(4, Which::Event, Some(21))])
        );
        assert_eq!(plan(&waiting, &raced), (vec![(4, Which::Event)], vec![]));
        // The free-roam return starts the free-roam participant again; leaving
        // retires everything.
        assert_eq!(
            plan(&free, &acquiring),
            (vec![], vec![(4, Which::Scoring, None)])
        );
        assert_eq!(
            plan(&BTreeMap::new(), &raced),
            (vec![(4, Which::Acquisition), (4, Which::Event)], vec![])
        );
        // Participants are independent.
        let both = BTreeMap::from([(4, kinds(true, Some(20))), (5, kinds(false, None))]);
        let mixed = BTreeMap::from([
            (4, vec![(Which::Acquisition, 10), (Which::Event, 20)]),
            (5, vec![(Which::Acquisition, 30), (Which::Scoring, 31)]),
        ]);
        assert_eq!(plan(&both, &mixed), (vec![], vec![]));
    }
}

#[cfg(test)]
mod zero_bank_tests {
    use super::*;
    use nfs_world::participants::Stage;

    /// E1288 C4 scope: only the named root-disable retires send an all-zero
    /// group. A free-roam crash retires the free-roam session too, but no
    /// rule names it (regression: every wreck sent six zero calls).
    #[test]
    fn only_the_named_retires_send_a_zero_group() {
        let free = Some(Stage::FreeRoam);
        // Event start: the free-roam session of a participant now in an event.
        assert!(zero_bank_retire(Which::Scoring, free, true));
        // Garage entry: the return's stages.
        for stage in [
            Stage::ReturningToGarage,
            Stage::LoadingGarage,
            Stage::EntryBlocked,
            Stage::Customization,
        ] {
            assert!(zero_bank_retire(Which::Scoring, Some(stage), false));
        }
        // Abandon, DNF exit and Restart retire the event's own session.
        for which in [Which::Event, Which::EventFor(7)] {
            assert!(zero_bank_retire(which, free, true));
            assert!(zero_bank_retire(which, free, false));
        }
        // Not named: a free-roam crash, a relocation, presentation changes.
        for stage in [
            Stage::Crashing,
            Stage::Relocating,
            Stage::FreeRoam,
            Stage::ReturnPrompted,
            Stage::Arriving,
        ] {
            assert!(!zero_bank_retire(Which::Scoring, Some(stage), false));
        }
        // Data acquisition and drift score logics bank no driving style.
        for which in [Which::Acquisition, Which::EventLogic(7), Which::Ai] {
            assert!(!zero_bank_retire(which, Some(Stage::LoadingGarage), true));
        }
        // A departed participant has nothing to call.
        assert!(!zero_bank_retire(Which::Event, None, true));
        assert!(!zero_bank_retire(Which::Scoring, None, true));
    }

    fn zero(keeper: u32, participant: u16) -> Award {
        Award {
            keeper,
            participant: u64::from(participant),
            amount: 0,
        }
    }

    /// O4 (kept by C4): a mid-session bank of all zeros queues nothing; the
    /// same bank from a named retire queues its zero group.
    #[test]
    fn a_mid_session_zero_bank_sends_nothing() {
        let content = crate::scoring::tests::content();
        let mut listener = PlayerListener::new(806_588_082);
        let periodic = Collected {
            awards: vec![(4, zero(10, 4)), (4, zero(15, 4))],
            ..Collected::default()
        };
        let players = listener.players.clone();
        let state = listener.scoring_state.clone();
        listener
            .finish_scoring(&content, players, state, periodic, 1_000)
            .unwrap();
        assert!(listener.scoring_state.zero_banks.is_empty());
        assert!(listener.scoring_state.pending_awards.is_empty());
        assert!(listener.outbound.rpcs.is_empty());
        let retire = Collected {
            awards: vec![(4, zero(10, 4))],
            retired: BTreeSet::from([4]),
            ..Collected::default()
        };
        let players = listener.players.clone();
        let state = listener.scoring_state.clone();
        listener
            .finish_scoring(&content, players, state, retire, 1_100)
            .unwrap();
        assert_eq!(
            listener.scoring_state.zero_banks,
            [ZeroBank {
                participant: 4,
                after: 0
            }]
        );
        assert!(listener.scoring_state.pending_awards.is_empty());
    }
}

/// One live session's identity: its participant, program and ghost.
#[derive(Clone, Copy)]
struct Scope {
    participant: u16,
    which: Which,
    ghost: u16,
}

fn packed(records: Vec<Record>, deleted: Vec<u16>) -> Section {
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

/// Entity event messages for one remote emission: the official host fires
/// registry 86 on the participant ghost with the authored row index as the
/// event and the row's networked bus ordinal as the entity (E914: style row
/// 27 on entity 3, speed 37 on 5, outlaw 57 on 12). Rows on buses without
/// a client entity are counted, not fabricated.
fn remote_fires(
    bus_entities: &[Option<u16>],
    ghost: u16,
    emission: &RemoteEmission,
) -> (Vec<Fire>, usize) {
    let mut fires = Vec::with_capacity(emission.connections.len());
    let mut skipped = 0;
    for remote in &emission.connections {
        match bus_entities.get(usize::from(remote.bus)).copied().flatten() {
            Some(entity) => fires.push(Fire {
                events: nfs_world::logic::Events::one(u32::from(remote.index)),
                player: None,
                target: EntityRef {
                    ghost,
                    entity: u32::from(entity),
                },
            }),
            None => skipped += 1,
        }
    }
    (fires, skipped)
}

/// A walk's view of the inputs: the latest velocity with the pose of one
/// world tick earlier (`Players::pose_at`), as the host's vehicle queries
/// read the transform from the pose buffer.
/// The road-driving query's measurements for one car: the server road
/// query (NFS16 0x1446a0b10) reads position and orientation from the car's
/// pose buffer and the velocity from its physics component.
fn road_sample(
    content: &Content,
    vehicle: &Vehicle,
) -> Result<Option<nfs_world::scoring::road::Sample>, replication::Error> {
    let Some(network) = content.road() else {
        return Ok(None);
    };
    let [side, _, forward, position] = vehicle.transform;
    network
        .sample(
            position,
            vehicle.velocity,
            nfs_world::scoring::road_network::Heading { side, forward },
        )
        .map_err(fail("road sample"))
}

pub(in crate::net::players) fn posed<'a>(
    players: &Players,
    inputs: &'a Inputs,
    tick_ms: f64,
) -> Result<std::borrow::Cow<'a, Inputs>, replication::Error> {
    use std::borrow::Cow;
    let Some(car) = inputs.vehicle.and_then(|v| u16::try_from(v.identity).ok()) else {
        return Ok(Cow::Borrowed(inputs));
    };
    // The host's rule (E914 host scan rows): velocity from the newest report
    // received by the tick, pose from the newest received a tick earlier.
    let latest = players.physics_at(car, tick_ms);
    let pose = players.keyframed_pose_at(car, tick_ms);
    if latest.is_none() && pose.is_none() && inputs.participants.is_empty() {
        return Ok(Cow::Borrowed(inputs));
    }
    let mut posed = inputs.clone();
    if let Some(vehicle) = posed.vehicle.as_mut() {
        if let Some(latest) = latest {
            vehicle.set_motion(latest).map_err(fail("vehicle motion"))?;
        }
        if let Some((pose, from)) = pose {
            vehicle
                .set_keyframed_pose(pose, from)
                .map_err(fail("vehicle pose"))?;
        }
    }
    // The proximity filter reads both cars' pose buffers on the same walk.
    // Keep membership and velocity from the input. A later receipt cannot
    // place a car on an earlier walk, even when publication was delayed.
    posed.participants.clear();
    if pose.is_none() && players.has_reported_pose(car) {
        return Ok(Cow::Owned(posed));
    }
    for mut member in inputs.participants.iter().copied() {
        let car = u16::try_from(member.vehicle.identity).map_err(|_| replication::Error::Shape)?;
        if let Some(pose) = players.pose_at(car, tick_ms) {
            member.vehicle.position = pose.decode([0.; 3])?.position;
        } else if players.has_reported_pose(car) {
            continue;
        }
        posed.participants.push(member);
    }
    Ok(Cow::Owned(posed))
}

/// Every other replicated car with decodable chassis physics, for the draft
/// query. Other participants' cars are replicated into this world, including
/// client-simulated traffic. The proximity filters (drift train, speed match)
/// never read these: they count participant-set members only (E1130).
fn other_vehicles(players: &Players, own: u16) -> Vec<nfs_world::scoring::draft::Vehicle> {
    let mut others = Vec::new();
    for (id, object) in players.objects().iter() {
        if id == own || others.len() >= MAX_OTHERS {
            continue;
        }
        let replication::Update::Vehicle { fields, .. } = &object.current else {
            continue;
        };
        let physics = fields.iter().find_map(|field| match field {
            Some(nfs_world::replication::vehicle::Update::Chassis(c)) => c.physics.as_ref(),
            _ => None,
        });
        let Some(motion) = physics.and_then(|p| p.decode([0.; 3]).ok()) else {
            continue;
        };
        others.push(nfs_world::scoring::draft::Vehicle {
            identity: u32::from(id),
            position: motion.position,
            velocity: motion.velocity,
        });
    }
    others
}

/// Log the failing stage and map it to the listener's replication error.
fn fail<E: std::fmt::Debug>(stage: &'static str) -> impl Fn(E) -> replication::Error {
    move |error| {
        tracing::warn!(stage, ?error, "scoring fault");
        replication::Error::Shape
    }
}

/// A session's inputs without a car. `persona` is the key every
/// participant provider of the session resolves to, so the session writes
/// its participant's properties under it: the human's persona
/// (`scoring_inputs`), an opponent's own participant id (`drift`).
pub(super) fn idle_inputs(persona: u64, now_ms: u64) -> Inputs {
    Inputs {
        participant: persona,
        vehicle: None,
        others: Vec::new(),
        participants: Vec::new(),
        road: None,
        stats: None,
        now: now_ms as f64 / 1000.0,
        time_scale: TIME_SCALE,
    }
}

/// Merge a record into the coalesced set: one record per object, later field
/// changes replacing earlier ones, a creation keeping its initial fields.
fn merge_record(
    dirty: &mut BTreeMap<u16, Record>,
    record: Record,
) -> Result<(), replication::Error> {
    match dirty.get_mut(&record.id) {
        None => {
            if dirty.len() >= MAX_DIRTY {
                return Err(replication::Error::Bound);
            }
            dirty.insert(record.id, record);
            Ok(())
        }
        Some(existing) => match (&mut existing.update, record.update) {
            (
                replication::Update::Entity { fields, .. },
                replication::Update::Entity {
                    fields: changed, ..
                },
            ) => {
                for (slot, change) in fields.iter_mut().zip(changed) {
                    if change.is_some() {
                        *slot = change;
                    }
                }
                Ok(())
            }
            (
                replication::Update::Vehicle { fields, .. },
                replication::Update::Vehicle {
                    fields: changed, ..
                },
            ) => {
                // A car's later field change replaces the earlier one; the
                // nitrous index keeps whichever half the later change omits.
                for (slot, change) in fields.iter_mut().zip(changed) {
                    match (slot.as_mut(), change) {
                        (_, None) => {}
                        (
                            Some(nfs_world::replication::vehicle::Update::Index { index, value }),
                            Some(nfs_world::replication::vehicle::Update::Index {
                                index: new_index,
                                value: new_value,
                            }),
                        ) => {
                            if new_index.is_some() {
                                *index = new_index;
                            }
                            if new_value.is_some() {
                                *value = new_value;
                            }
                        }
                        (_, change) => *slot = change,
                    }
                }
                Ok(())
            }
            _ => Err(replication::Error::TypeMismatch),
        },
    }
}

impl PlayerListener {
    /// `session_micros` is the host's wall clock at world start; credit batch
    /// ids are unique per session and sequence so a repeated id only ever
    /// means a retry of the same credit.
    pub(in crate::net) fn with_scoring(
        mut self,
        scoring: Option<Arc<Content>>,
        session_micros: u64,
    ) -> Self {
        self.scoring = scoring;
        self.scoring_state.batch_base = nfs_services::batch_ids::session_base(session_micros);
        self
    }

    /// Stop scoring for this session after a fault. Created entities stay in
    /// the client world unchanged; no further ticks, reports or credits.
    pub(in crate::net) fn disable_scoring(&mut self) {
        self.scoring_failed = true;
        let base = self.scoring_state.batch_base;
        self.scoring = None;
        self.scoring_state = State {
            batch_base: base,
            ..State::default()
        };
    }

    fn scoring_inputs(
        &self,
        content: &Content,
        players: &Players,
        car: u16,
        now_ms: u64,
        nitrous: Option<&Nitrous>,
        state: &State,
    ) -> Result<Inputs, replication::Error> {
        let physics = players
            .vehicle_physics(HOST_SELECTOR as u8, self.persona, car)
            .map_err(fail("vehicle physics"))?;
        let motion = physics.decode([0.; 3]).map_err(fail("vehicle motion"))?;
        let vehicle = input::vehicle(u32::from(car), &motion, Some(&physics.controls), nitrous)
            .map_err(fail("vehicle inputs"))?;
        // Road measurements from the installed network (E916); absent without
        // a network or off the network, which preserves the query state.
        let road = road_sample(content, &vehicle)?;
        Ok(Inputs {
            vehicle: Some(vehicle),
            road,
            others: other_vehicles(players, car),
            participants: ai::members(content, players, state, self.persona)?,
            stats: self.vehicle_stats(content, players, car),
            ..idle_inputs(self.persona, now_ms)
        })
    }

    /// Installed fuel configuration and the persisted handling setting.
    fn nitrous_fuel(&self, content: &Content, players: &Players, car: u16) -> Option<Fuel> {
        let items = &self.inventory.as_ref()?.items;
        let vehicle = players.vehicle_item_of(HOST_SELECTOR as u8, self.persona, car)?;
        // The installed nitrous is the one the car replicates (a car may own
        // several nitrous items; E921).
        let guid = self
            .vehicles
            .as_deref()?
            .vehicles
            .nitrous_definition(items, vehicle)?;
        let setting = self
            .vehicles
            .as_deref()?
            .vehicles
            .nitrous_setting(items, vehicle)?;
        Fuel::full(content.nitrous(&guid)?, setting).ok()
    }

    /// Current and stock figures of the participant's car (E916): the dyno
    /// cache the client stores on the car item and the item definition's
    /// defaults. Absent without the item catalog, the inventory or a car item.
    pub(super) fn vehicle_stats(
        &self,
        content: &Content,
        players: &Players,
        car: u16,
    ) -> Option<Stats> {
        input::owned_stats(
            &self.inventory.as_ref()?.items,
            content.items()?,
            players.vehicle_item_of(HOST_SELECTOR as u8, self.persona, car)?,
        )
    }

    /// Decode one incoming RPC against the live query bindings. `Some` means
    /// the call belongs to scoring and is queued for the next advance.
    pub(super) fn scoring_report(
        &self,
        players: &Players,
        body: nfs_protocol::world::BitSpan<'_>,
    ) -> Result<Option<QueuedReport>, replication::Error> {
        let player_entities = self
            .scoring_state
            .live
            .iter()
            .flat_map(|(&participant, live)| {
                live.entities
                    .iter()
                    .map(move |entity| (participant, entity))
            });
        for (participant, entity) in player_entities {
            let which = entity.which;
            for (node, binding) in &entity.reports {
                let report =
                    binding.receive(players, HOST_SELECTOR as u8, self.persona, body, |id| {
                        players.objects().get(id).is_some()
                    })?;
                if let Some(report) = report {
                    tracing::info!(
                        participant,
                        ?which,
                        node,
                        ?report,
                        "scoring report received"
                    );
                    return Ok(Some(QueuedReport {
                        participant,
                        which,
                        node: *node,
                        report,
                    }));
                }
            }
        }
        Ok(None)
    }

    /// Apply one session output: property changes go to the world copy and
    /// the coalesced record set, commands become entity calls, awards queue.
    fn collect_output(
        content: &Content,
        players: &mut Players,
        state: &mut State,
        scope: Scope,
        output: Output,
        collected: &mut Collected,
    ) -> Result<(), replication::Error> {
        let Scope {
            participant,
            which,
            ghost,
        } = scope;
        if which == Which::Ai && !output.awards.is_empty() {
            return Err(replication::Error::Unsupported);
        }
        if let Some(live) = state.live.get(&participant)
            && let Some(nitrous) = state.nitrous.get_mut(&live.car)
        {
            nitrous
                .merge_buildup(output.buildup)
                .map_err(fail("nitrous buildup"))?;
        }
        // Boolean synchronized changes are the HUD flags (category and
        // sub-event popups); log them to time the popups against the drive.
        // With NFS_SCORING_TRACE set, every synchronized change is logged for
        // the frame-by-frame comparison with the official stream (E920).
        let trace = state.trace;
        for (node, value) in &output.synced {
            if trace || matches!(value, nfs_world::scoring::value::Value::Boolean(_)) {
                let flag = value;
                let identity = content
                    .program(which)?
                    .nodes
                    .get(usize::from(*node))
                    .map(|n| (n.identity.asset.as_str(), n.identity.index));
                tracing::info!(participant, ?which, node, ?identity, ?flag, "scoring flag");
            }
        }
        if let Some(update) = content.update(which, &output.synced)?
            && let Some(record) = players.change(ghost, update)?
        {
            merge_record(&mut state.dirty, record)?;
        }
        for (node, command) in output.commands {
            // A Begin the creation already shows (`start`) is not sent; any
            // other control of that query ends the fold.
            if let Some(folded) = state.folded_begins.get_mut(&ghost)
                && folded.remove(&node)
            {
                if folded.is_empty() {
                    state.folded_begins.remove(&ghost);
                }
                if command == nfs_world::scoring::collision::Command::Begin {
                    continue;
                }
            }
            collected.replies.push(HostRpc::Query(
                content.command(which, players, ghost, node, command)?,
            ));
        }
        for emission in &output.remote {
            let (fires, skipped) = remote_fires(content.bus_entities(which)?, ghost, emission);
            if skipped > 0 {
                tracing::warn!(
                    participant,
                    ?which,
                    source = ?emission.source,
                    skipped,
                    "scoring remote rows on buses without a client entity were dropped"
                );
            }
            for fire in &fires {
                tracing::info!(
                    participant,
                    ?which,
                    source = ?emission.source,
                    row = fire.event(),
                    entity = fire.target.entity,
                    ghost = fire.target.ghost,
                    "scoring remote row fired"
                );
            }
            collected
                .replies
                .extend(fires.into_iter().map(HostRpc::Event));
        }
        for award in &output.awards {
            tracing::info!(
                participant,
                ?which,
                keeper = award.keeper,
                amount = award.amount,
                "scoring award"
            );
        }
        collected
            .awards
            .extend(output.awards.into_iter().map(|award| (participant, award)));
        Ok(())
    }

    /// Retire one participant kind with the root disable event, which banks
    /// every category. Free-roam kinds delete their entity; the event deletes
    /// its own (the driving-style participant and a drift score logic) with
    /// its other logics, so only pending changes are dropped.
    #[allow(clippy::too_many_arguments)]
    fn retire(
        &self,
        content: &Content,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        which: Which,
        now_ms: u64,
        collected: &mut Collected,
    ) -> Result<(), replication::Error> {
        let live = state
            .live
            .get_mut(&participant)
            .ok_or(replication::Error::Shape)?;
        let position = live
            .entities
            .iter()
            .position(|e| e.which == which)
            .ok_or(replication::Error::Shape)?;
        let entity = live.entities.remove(position);
        if live.entities.is_empty() {
            let car = live.car;
            state.live.remove(&participant);
            state.nitrous.remove(&car);
        }
        let root = content
            .program(which)?
            .nodes
            .iter()
            .position(|n| n.class == "ParticipantLogicEntityData")
            .ok_or(replication::Error::Shape)? as u16;
        let mut session = entity.session;
        let output = session
            .event(root, ROOT_DISABLED, &idle_inputs(self.persona, now_ms))
            .map_err(fail("root disable"))?;
        collected
            .awards
            .extend(output.awards.into_iter().map(|award| (participant, award)));
        // The banked totals stay readable for results built after the
        // retire (a touge's holding timer).
        if which.is_event() {
            match content.event_properties_for(which, &session) {
                Ok(values) => {
                    state
                        .retired_event
                        .insert(participant, (entity.ghost, values));
                }
                Err(error) => {
                    tracing::warn!(
                        participant,
                        ?error,
                        "retired event scoring properties unreadable"
                    );
                }
            }
        }
        state.dirty.remove(&entity.ghost);
        if !which.event_owned() {
            players.remove_entities(&[entity.ghost])?;
            state.dirty_deleted.push(entity.ghost);
        }
        tracing::info!(
            participant,
            ?which,
            ghost = entity.ghost,
            "owned scoring participant retired"
        );
        Ok(())
    }

    /// Open a participant's scoring on its car, seeding the car's nitrous fuel.
    fn open(
        &self,
        content: &Content,
        players: &Players,
        state: &mut State,
        target: Target,
        now_ms: u64,
    ) -> Result<(), replication::Error> {
        let Target { participant, car } = target;
        if state.live.len() >= MAX_LIVE {
            return Err(replication::Error::Bound);
        }
        if let Some(fuel) = self.nitrous_fuel(content, players, car) {
            tracing::info!(
                participant,
                car,
                capacity = fuel.capacity(),
                "owned nitrous fuel seeded"
            );
            state.nitrous.insert(
                car,
                Nitrous::new(fuel, now_ms as f64).map_err(fail("nitrous start"))?,
            );
        }
        state.live.insert(
            participant,
            Live {
                car,
                entities: Vec::with_capacity(MAX_ENTITIES),
                last_ms: now_ms,
            },
        );
        Ok(())
    }

    /// Start one participant kind. Free-roam kinds create their own entity,
    /// whose creation carries the startup publications; the event kind runs
    /// on the entity the race created, and its startup publications follow
    /// as an update.
    #[allow(clippy::too_many_arguments)]
    fn start(
        &self,
        content: &Content,
        players: &mut Players,
        state: &mut State,
        participant: u16,
        which: Which,
        event_ghost: Option<u16>,
        now_ms: u64,
        collected: &mut Collected,
    ) -> Result<(), replication::Error> {
        let car = state
            .live
            .get(&participant)
            .ok_or(replication::Error::Shape)?
            .car;
        let inputs = self.scoring_inputs(
            content,
            players,
            car,
            now_ms,
            state.nitrous.get(&car),
            state,
        )?;
        let (session, output) = match which {
            Which::EventLogic(_) => content.start_logic(which, &inputs, &state.delays, true),
            _ => content.start(which, &inputs, &state.delays),
        }
        .map_err(fail("session start"))?;
        if which.is_event() {
            state.retired_event.remove(&participant);
        }
        let (ghost, output) = match (which, event_ghost) {
            (Which::Event | Which::EventFor(_) | Which::EventLogic(_), Some(ghost)) => {
                (ghost, output)
            }
            (Which::Event | Which::EventFor(_) | Which::EventLogic(_), None) => {
                return Err(replication::Error::Shape);
            }
            (_, _) => {
                let creation = content
                    .creation(which, &session, participant, players)
                    .map_err(fail("creation record"))?;
                let record = players
                    .spawn_entities(vec![creation], content.creation_content())?
                    .remove(0);
                let ghost = record.id;
                merge_record(&mut state.dirty, record)?;
                // The creation shows a query its next update Begins as
                // querying (`Content::creation`); that first Begin is not
                // sent (`collect_output`).
                let folded: BTreeSet<u16> = session
                    .first_update_begins()
                    .into_iter()
                    .filter(|node| session.collision_querying(*node) == Some(false))
                    .collect();
                if folded.is_empty() {
                    state.folded_begins.remove(&ghost);
                } else {
                    state.folded_begins.insert(ghost, folded);
                }
                (
                    ghost,
                    Output {
                        synced: Vec::new(),
                        ..output
                    },
                )
            }
        };
        let reports = content.report_bindings(which, players, ghost)?;
        Self::collect_output(
            content,
            players,
            state,
            Scope {
                participant,
                which,
                ghost,
            },
            output,
            collected,
        )?;
        let live = state
            .live
            .get_mut(&participant)
            .ok_or(replication::Error::Shape)?;
        if live.entities.len() >= MAX_ENTITIES {
            return Err(replication::Error::Bound);
        }
        live.entities.push(Entity {
            which,
            ghost,
            session,
            reports,
            started_ms: now_ms,
        });
        tracing::info!(
            participant,
            car,
            ?which,
            ghost,
            "owned scoring participant started"
        );
        Ok(())
    }

    /// The participant properties the participant's event driving-style
    /// session has written so far (empty without one).
    pub(super) fn event_scoring_properties(
        &self,
        participant: u16,
    ) -> BTreeMap<nfs_content::scoring::participant_properties::Property, i32> {
        let (Some(content), Some(live)) = (
            self.scoring.as_deref(),
            self.scoring_state.live.get(&participant),
        ) else {
            return BTreeMap::new();
        };
        live.entities
            .iter()
            .find(|e| e.which.is_event())
            .map(
                |e| match content.event_properties_for(e.which, &e.session) {
                    Ok(values) => values,
                    Err(error) => {
                        tracing::warn!(participant, ?error, "event scoring properties unreadable");
                        BTreeMap::new()
                    }
                },
            )
            .unwrap_or_default()
    }

    /// The category totals of the participant's event driving-style session
    /// `ghost` as its root-disable retire banks them (the chain still open
    /// at the retire goes into its categories): the retired session's
    /// (`State::retired_event`) or, while it is still live, those of a copy
    /// retired at `now_ms`. None without either.
    pub(super) fn event_banked_properties(
        &self,
        participant: u16,
        ghost: u16,
        now_ms: u64,
    ) -> Option<BTreeMap<nfs_content::scoring::participant_properties::Property, i32>> {
        if let Some((retired, values)) = self.scoring_state.retired_event.get(&participant)
            && *retired == ghost
        {
            return Some(values.clone());
        }
        let content = self.scoring.as_deref()?;
        let entity = self
            .scoring_state
            .live
            .get(&participant)?
            .entities
            .iter()
            .find(|e| e.ghost == ghost && e.which.is_event())?;
        let root = content
            .program(entity.which)
            .ok()?
            .nodes
            .iter()
            .position(|n| n.class == "ParticipantLogicEntityData")?;
        let mut session = entity.session.clone();
        if let Err(error) = session.event(
            u16::try_from(root).ok()?,
            ROOT_DISABLED,
            &idle_inputs(self.persona, now_ms),
        ) {
            tracing::warn!(participant, ?error, "event scoring bank unreadable");
            return None;
        }
        content.event_properties_for(entity.which, &session).ok()
    }

    /// Queue one section with everything coalesced so far, when the queue
    /// has room and the flush interval has passed. A periodic flush also
    /// waits while the world session still holds queued sections, so at most
    /// one scoring section is in flight and later changes keep merging per
    /// entity (E923: flushing whenever the listener's own queue was empty
    /// kept the session queue full and delayed every later section).
    /// `force` flushes ahead of the interval and behind queued sections, so a
    /// fired graph event never overtakes the property values it refers to
    /// (sections drain before RPC notifications; E914 shows the official
    /// popup reads the amount the row refers to at once).
    fn flush_scoring(&mut self, now_ms: u64, force: bool) {
        if !self.scoring_state.held.is_empty() {
            if now_ms.saturating_sub(self.scoring_state.held_since_ms) < HOLD_LIMIT_MS {
                let state = &self.scoring_state;
                if state.dirty_deleted.is_empty()
                    && state.dirty.values().all(|record| record.initial.is_none())
                {
                    return;
                }
            } else {
                tracing::warn!(
                    batches = ?self.scoring_state.held,
                    "credit commit outstanding; held scoring output released"
                );
                self.scoring_state.held.clear();
                self.release_held(now_ms);
                return;
            }
        }
        let section_limit = self.section_admit_limit();
        let state = &mut self.scoring_state;
        if state.dirty.is_empty() && state.dirty_deleted.is_empty() {
            return;
        }
        if self.outbound.sections.len() >= section_limit {
            return;
        }
        // Creations and deletions never wait: host calls on these objects
        // move to the session as soon as the listener queue is empty, and a
        // call ahead of its object's creation is refused (E925: deferring
        // the scoring creation behind the session backlog made the session
        // refuse the scoring calls and close the world connection).
        let structural = !state.dirty_deleted.is_empty()
            || state.dirty.values().any(|record| record.initial.is_some());
        let force = force || structural;
        if !force && state.periodic_after_events {
            state.periodic_deferred = true;
            return;
        }
        if !force
            && (!self.outbound.sections.is_empty()
                || self.session_backlog > 0
                || now_ms.saturating_sub(state.last_flush_ms) < FLUSH_INTERVAL_MS)
        {
            return;
        }
        let records = std::mem::take(&mut state.dirty).into_values().collect();
        let deleted = std::mem::take(&mut state.dirty_deleted);
        state.last_flush_ms = now_ms;
        self.outbound.push_section(packed(records, deleted));
    }

    /// A world tick's scoring pass runs before its event step
    /// (`net::world_ticks`). Until `flush_deferred_scoring`, its periodic
    /// flush waits; forced and structural flushes do not. Otherwise a
    /// coalesced periodic update (free-roam acquisition values) queued
    /// first takes the tick's host frame and the event frame computed in
    /// the same tick leaves one tick later: in join2 won-touge-014-twice
    /// the second race's countdown creation and race clock went out at
    /// 272.800 / 272.850 s for a countdown frame at 272.700 s (normally
    /// +50 / +100 ms; OBSERVED, round 37 touge lane). The E923 rule (a
    /// periodic flush yields to queued sections) is the one this keeps;
    /// that the official host sends a race's countdown frame ahead of a
    /// periodic scoring update of the same tick is INFERRED, not traced.
    pub(in crate::net) fn defer_periodic_scoring_flush(&mut self) {
        self.scoring_state.periodic_after_events = true;
    }

    /// The tick's periodic scoring flush, after its event step: it yields
    /// to the step's queued frame like to any other queued section.
    pub(in crate::net) fn flush_deferred_scoring(&mut self, now_ms: u64) {
        self.scoring_state.periodic_after_events = false;
        if std::mem::take(&mut self.scoring_state.periodic_deferred) {
            self.flush_scoring(now_ms, false);
        }
    }

    /// Flush the held records with the committed REP fields, then the held
    /// calls, as one output.
    fn release_held(&mut self, now_ms: u64) {
        let state = &mut self.scoring_state;
        if !state.dirty.is_empty() || !state.dirty_deleted.is_empty() {
            let records = std::mem::take(&mut state.dirty).into_values().collect();
            let deleted = std::mem::take(&mut state.dirty_deleted);
            state.last_flush_ms = now_ms;
            self.outbound.push_section(packed(records, deleted));
        }
        let held = std::mem::take(&mut self.scoring_state.held_rpcs);
        self.scoring_state.held_committed = false;
        self.event_discovery.release_levels();
        tracing::info!(
            calls = held.len(),
            "held scoring output released with the commit"
        );
        self.outbound.extend_rpcs(held);
    }

    /// A banked credit committed, failed or was dropped: once no commit is
    /// outstanding, its held output leaves.
    pub(in crate::net) fn release_award(&mut self, batch_id: u64) {
        if self.scoring_state.held.remove(&batch_id) && self.scoring_state.held.is_empty() {
            let now_ms = self
                .scoring_state
                .last_flush_ms
                .max(self.scoring_state.held_since_ms);
            self.release_held(now_ms);
        }
    }

    pub(super) fn desired_scoring(
        &self,
        has_event: bool,
    ) -> BTreeMap<u16, Vec<(Which, Option<u16>)>> {
        let mut desired = BTreeMap::new();
        let crashing: BTreeSet<_> = self
            .crashing_event_participants()
            .filter(|p| self.event_suspended.contains(p))
            .collect();
        for participant in self
            .participants
            .in_free_roam()
            .into_iter()
            .chain(crashing.iter().copied())
        {
            if !self.free_roam_presented.contains(&participant) && !crashing.contains(&participant)
            {
                continue;
            }
            // A Restart retires the participant's data acquisition with the
            // choice (E994 row 7001, +0.105 s, with the event logics); the
            // arrival back in free roam starts it again (+11.191 s).
            if self.event_state.restarting(participant) {
                continue;
            }
            let race = has_event
                .then(|| self.event_driving_style(participant))
                .flatten();
            let logic = has_event
                .then(|| self.event_score_logic(participant))
                .flatten()
                .and_then(|(id, ghost)| {
                    self.scoring
                        .as_deref()
                        .and_then(|c| c.event_logic_kind(id))
                        .map(|which| (which, ghost))
                });
            desired.insert(
                participant,
                kinds_with_logic(self.event_suspended.contains(&participant), race, logic),
            );
        }
        // Prologue drives (official E1026 122.317, 572.121, 756.224 and
        // 891.324 s): data acquisition lives with each drive's presentation,
        // the free-roam driving-style participant only in the return drive
        // (891.423 s, retired with the drive at 1119.136 s).
        let drive = self
            .logic
            .as_deref()
            .map(crate::garage_logic::GarageLogic::arrived_captures)
            .unwrap_or_default();
        if !drive.is_empty() {
            for (participant, chapter) in self.participants.intro_chapters() {
                let live = self
                    .logic_ghosts
                    .get(&participant)
                    .is_some_and(|ghosts| drive.iter().all(|c| ghosts.contains_key(c)));
                if live && !desired.contains_key(&participant) {
                    let returning = chapter == nfs_world::participants::intro::Chapter::ReturnDrive;
                    desired.insert(participant, kinds(!returning, None));
                }
            }
        }
        desired
    }

    /// Create, tick, report into and retire scoring sessions. Runs between
    /// frames with the committed world; property changes are applied to the
    /// world immediately and replicated by the bounded flush.
    pub(in crate::net) fn advance_scoring(
        &mut self,
        now_ms: u64,
    ) -> Result<(), replication::Error> {
        let Some(content) = self.scoring.clone() else {
            return Ok(());
        };
        // Tie opt-in scalar diagnostics to the actual scheduler clock. Packet
        // timestamps alone do not show when publication backpressure deferred
        // a reported sample or which sample an eventual scoring tick consumed.
        let _trace_scope = self
            .scoring_state
            .trace
            .then(|| tracing::info_span!("scoring_advance", world_ms = now_ms).entered());
        if !self.outbound.entries.is_empty()
            || self.outbound.sections.len() >= self.section_admit_limit()
        {
            return Ok(());
        }
        let desired_ai = self.desired_ai_scoring(&content)?;
        let mut desired = self.desired_scoring(content.has_event());
        for (&participant, kinds) in &mut desired {
            for (which, _) in kinds {
                if which.is_event() {
                    let id = self
                        .event_state
                        .event_id(participant)
                        .ok_or(replication::Error::UnknownObject)?;
                    *which = content
                        .event_kind(id)
                        .ok_or(replication::Error::Unsupported)?;
                }
            }
        }
        let running: BTreeMap<u16, Vec<(Which, u16)>> = self
            .scoring_state
            .live
            .iter()
            .map(|(&p, live)| {
                (
                    p,
                    live.entities.iter().map(|e| (e.which, e.ghost)).collect(),
                )
            })
            .collect();
        let (retiring, mut starting) = plan(&desired, &running);
        // A participant without scoring opens on its ready car; without one it
        // waits.
        let mut opening: Vec<Target> = Vec::new();
        for participant in desired.keys() {
            if running.contains_key(participant) {
                continue;
            }
            match self
                .world_cars
                .iter()
                .find(|(_, (owner, ready))| owner == participant && *ready)
            {
                Some((&car, _)) => opening.push(Target {
                    participant: *participant,
                    car,
                }),
                None => starting.retain(|(p, _, _)| p != participant),
            }
        }
        let idle = retiring.is_empty()
            && starting.is_empty()
            && desired_ai.is_empty()
            && self.scoring_state.ai.is_empty()
            && self.scoring_state.hosted.is_empty()
            && self.scoring_state.live.is_empty()
            && self.scoring_state.reports.is_empty()
            && self.scoring_state.reported.is_empty();
        if idle {
            self.scoring_state.clock.reset();
            self.flush_scoring(now_ms, false);
            return Ok(());
        }
        let mut state = self.scoring_state.clone();
        let mut players = self.players.clone();
        let mut collected = Collected::default();
        let mut ai_inputs =
            self.advance_ai_scoring(&content, &players, &mut state, &desired_ai, now_ms)?;
        for (participant, which) in retiring {
            self.retire(
                &content,
                &mut players,
                &mut state,
                participant,
                which,
                now_ms,
                &mut collected,
            )?;
            if zero_bank_retire(
                which,
                self.participants.stage(participant),
                self.event_suspended.contains(&participant),
            ) {
                collected.retired.insert(participant);
            }
        }
        for target in opening {
            self.open(&content, &players, &mut state, target, now_ms)?;
        }
        for (participant, which, ghost) in starting {
            self.start(
                &content,
                &mut players,
                &mut state,
                participant,
                which,
                ghost,
                now_ms,
                &mut collected,
            )?;
        }
        // Deliver queued reports, then tick every live session whose car
        // reported movement since the last advance, in fixed engine steps.
        let reports = std::mem::take(&mut state.reports);
        for queued in reports {
            let Some(live) = state.live.get(&queued.participant) else {
                continue;
            };
            let inputs = self.scoring_inputs(
                &content,
                &players,
                live.car,
                now_ms,
                state.nitrous.get(&live.car),
                &state,
            )?;
            let (output, ghost) = {
                let live = state
                    .live
                    .get_mut(&queued.participant)
                    .ok_or(replication::Error::Shape)?;
                // A report for a participant kind retired since is dropped.
                let Some(entity) = live.entity_mut(queued.which) else {
                    continue;
                };
                let output = entity
                    .session
                    .report(queued.node, &queued.report, &inputs)
                    .map_err(fail("query report"))?;
                (output, entity.ghost)
            };
            Self::collect_output(
                &content,
                &mut players,
                &mut state,
                Scope {
                    participant: queued.participant,
                    which: queued.which,
                    ghost,
                },
                output,
                &mut collected,
            )?;
        }
        // Take every live participant's input snapshot and deliver the nitrous
        // transitions of the cars that reported since the last advance.
        let reported = std::mem::take(&mut state.reported);
        let participants: Vec<u16> = state.live.keys().copied().collect();
        let mut snapshots: BTreeMap<u16, Inputs> = BTreeMap::new();
        for participant in participants {
            let (car, last_ms) = {
                let live = &state.live[&participant];
                (live.car, live.last_ms)
            };
            let mut inputs = self.scoring_inputs(
                &content,
                &players,
                car,
                now_ms,
                state.nitrous.get(&car),
                &state,
            )?;
            if reported.contains(&car) {
                // Preserve transitions even when start and release arrive
                // between scheduler passes. Component notifications deliver
                // their snapshots without advancing unrelated queries, timers
                // or fuel.
                let transitions = state
                    .nitrous
                    .get_mut(&car)
                    .map(Nitrous::take_transitions)
                    .unwrap_or_default();
                let kinds: Vec<Which> = state.live[&participant]
                    .entities
                    .iter()
                    .map(|e| e.which)
                    .collect();
                for sample in transitions {
                    if let Some(vehicle) = inputs.vehicle.as_mut() {
                        vehicle.nos = Some(sample);
                    }
                    for &which in &kinds {
                        let (output, ghost) = {
                            let entity = state
                                .live
                                .get_mut(&participant)
                                .and_then(|live| live.entity_mut(which))
                                .ok_or(replication::Error::Shape)?;
                            (
                                entity
                                    .session
                                    .update_nitrous(&inputs)
                                    .map_err(fail("nitrous transition"))?,
                                entity.ghost,
                            )
                        };
                        Self::collect_output(
                            &content,
                            &mut players,
                            &mut state,
                            Scope {
                                participant,
                                which,
                                ghost,
                            },
                            output,
                            &mut collected,
                        )?;
                    }
                }
                if state.trace {
                    tracing::info!(
                        participant,
                        car,
                        previous_report_ms = last_ms,
                        ?inputs,
                        "scoring input snapshot"
                    );
                }
                if now_ms / 1000 != last_ms / 1000
                    && let Some(vehicle) = &inputs.vehicle
                {
                    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
                    let [right, up, forward, position] = vehicle.transform;
                    let v = vehicle.velocity;
                    tracing::info!(
                        participant,
                        car,
                        speed = dot(v, v).sqrt(),
                        forward = dot(v, forward),
                        lateral = dot(v, right),
                        vertical = dot(v, up),
                        ?position,
                        ?forward,
                        airborne = vehicle.airborne,
                        stats = ?inputs.stats,
                        others = inputs.others.len(),
                        road = ?inputs.road,
                        controls = ?players
                            .vehicle_physics(HOST_SELECTOR as u8, self.persona, car)
                            .ok()
                            .map(|p| p.controls),
                        "scoring vehicle sample"
                    );
                }
                if let Some(live) = state.live.get_mut(&participant) {
                    live.last_ms = now_ms;
                }
            }
            snapshots.insert(participant, inputs);
        }
        let mut drift_inputs =
            self.advance_drift_ai(&content, &players, &mut state, &reported, now_ms)?;
        let mut hosted_inputs: BTreeMap<u16, Inputs> = state
            .hosted
            .iter()
            .map(|(&participant, hosted)| (participant, hosted.inputs.clone()))
            .collect();
        // Fixed world ticks: pass 0 (queries, stopwatches) of every session
        // whose car has a recent sample, then one walk over the world's
        // shared delay order.
        if state.live.is_empty() && state.ai.is_empty() && state.hosted.is_empty() {
            state.clock.reset();
        }
        for tick_ms in state.clock.due(now_ms) {
            self.scoring_tick(
                &content,
                &mut players,
                &mut state,
                &mut snapshots,
                &mut ai_inputs,
                &mut drift_inputs,
                &mut hosted_inputs,
                tick_ms,
                &mut collected,
            )?;
        }
        self.finish_scoring(&content, players, state, collected, now_ms)
    }

    /// The event start retires the free-roam driving-style participant in
    /// the game mode's own frame (official amy-full-r2: the participant's
    /// `drivingstylescoringparticipantlogic` is deleted at 99,996 ms with the
    /// mode's creation), not with the next world tick's scoring pass. Only
    /// that retirement runs here, for the participants whose event started
    /// in this step (`started`); starts and ticks stay with the pass. An
    /// entity the pass started in this same tick is left to the next pass,
    /// so its start never meets its deletion in one flush. The retire queues
    /// its deletion as a section of its own; the event step then moves it
    /// into the step's last section (`events::join_start_section`), because
    /// one queued section is one host frame.
    pub(super) fn retire_event_free_roam_scoring(
        &mut self,
        started: &BTreeSet<u16>,
        now_ms: u64,
    ) -> Result<(), replication::Error> {
        self.retire_in_step(|p| started.contains(&p), Which::Scoring, true, now_ms)
    }

    /// A Restart retires the participant's data acquisition in the choice
    /// pass, so its deletion goes in the choice's section instead of
    /// waiting for the scoring pass, which runs only after the choice's
    /// entry left the listener (official E994 row 7001: deleted in the
    /// choice frame with the event logics; one sample). Acquisition banks
    /// no driving style, so no group follows. The event's own session stays
    /// with the scoring pass, as does an acquisition started in this tick.
    ///
    /// An acquisition that a waiting call names also stays with the scoring
    /// pass: a section sorts ahead of the calls of its flush epoch
    /// (`outbound`), this tick's scoring calls included, and the session
    /// refuses a call naming a deleted object, which closes the world. The
    /// scoring pass runs in a later epoch, whose section waits for them.
    pub(super) fn retire_restart_acquisition(
        &mut self,
        restarted: &[u16],
        now_ms: u64,
    ) -> Result<(), replication::Error> {
        if restarted.is_empty() {
            return Ok(());
        }
        let named: BTreeSet<u16> = self
            .outbound
            .rpcs
            .iter()
            .flat_map(|rpc| rpc.objects())
            .collect();
        let chosen: Vec<u16> = restarted
            .iter()
            .copied()
            .filter(|p| {
                !self.scoring_state.live.get(p).is_some_and(|live| {
                    live.entities
                        .iter()
                        .any(|e| e.which == Which::Acquisition && named.contains(&e.ghost))
                })
            })
            .collect();
        let slots = self.outbound.sections.len();
        self.retire_in_step(|p| chosen.contains(&p), Which::Acquisition, false, now_ms)?;
        self.join_choice_section(slots);
        Ok(())
    }

    /// Move the deletions that the retire just queued as a section of their
    /// own into the section before it, the choice pass's last one: every
    /// queued section is one host frame, and the official host deletes the
    /// acquisition object in the choice frame itself (E994 row 7001, one
    /// sample). `slots` is the section count before the retire. The section
    /// stays on its own when it carries records, when an entry stands
    /// between the two (`joinable_tail`), or when the merged section would
    /// not be an ordinary host section within one frame.
    fn join_choice_section(&mut self, slots: usize) {
        if slots == 0 || self.outbound.sections.len() != slots + 1 {
            return;
        }
        if !self
            .outbound
            .sections
            .back()
            .is_some_and(|own| own.records.is_empty() && !own.deleted.is_empty())
        {
            return;
        }
        let Some(own) = self.outbound.sections.pop_back() else {
            return;
        };
        let ordinary = Setup::Packed {
            tag: None,
            width: None,
            axes: [None; 3],
        };
        let merged = self
            .outbound
            .joinable_tail(&own.deleted)
            .filter(|tail| {
                let shape = match tail.setup {
                    Some(setup) => setup == ordinary && !tail.records.is_empty(),
                    None => tail.records.is_empty() && !tail.deleted.is_empty(),
                };
                // An outro end's section is sized with its Speedwall result
                // (`flush_owned`); it takes nothing more.
                shape
                    && !nfs_world::session::snapshots_only(tail)
                    && !self
                        .outbound
                        .sections
                        .back_stamp()
                        .is_some_and(|stamp| self.speedwall_sections.contains_key(&stamp))
                    && !tail.records.iter().any(|r| own.deleted.contains(&r.id))
            })
            .map(|tail| {
                let mut merged = tail.clone();
                merged.deleted.extend(own.deleted.iter().copied());
                merged
            })
            .filter(|merged| {
                nfs_world::session::queued_replication_bits(merged, &[])
                    .is_ok_and(|bits| bits <= nfs_world::session::MAX_REPLICATION_FRAME_BITS)
            });
        match (merged, self.outbound.sections.back_mut()) {
            (Some(merged), Some(tail)) => *tail = merged,
            _ => self.outbound.push_section(own),
        }
    }

    /// Retire `which` of the chosen participants in the event step, ahead
    /// of the scoring pass. `bank` marks the retire as one whose all-zero
    /// bank still sends its group (`zero_bank_retire`).
    fn retire_in_step(
        &mut self,
        chosen: impl Fn(u16) -> bool,
        which: Which,
        bank: bool,
        now_ms: u64,
    ) -> Result<(), replication::Error> {
        let Some(content) = self.scoring.clone() else {
            return Ok(());
        };
        let retiring: Vec<u16> = self
            .scoring_state
            .live
            .iter()
            .filter(|(participant, live)| {
                chosen(**participant)
                    && live
                        .entities
                        .iter()
                        .any(|e| e.which == which && e.started_ms < now_ms)
            })
            .map(|(&participant, _)| participant)
            .collect();
        if retiring.is_empty() {
            return Ok(());
        }
        let mut state = self.scoring_state.clone();
        let mut players = self.players.clone();
        let mut collected = Collected::default();
        for participant in retiring {
            self.retire(
                &content,
                &mut players,
                &mut state,
                participant,
                which,
                now_ms,
                &mut collected,
            )?;
            if bank {
                collected.retired.insert(participant);
            }
        }
        self.finish_scoring(&content, players, state, collected, now_ms)
    }

    /// A finished event's driving-style session is retired and banked before
    /// the completion's credit is queued, so its six-keeper group leaves ahead
    /// of the REP and award calls (E1288: 28 of 28 official finishes bank the
    /// `eventdrivingstylescoringparticipantlogic` session first, 0-101 ms
    /// before the pair outside touge, and send the group with amount 0 in 7).
    /// The bank is its own retry-safe credit with a held batch id, or a zero
    /// bank; the later scoring pass finds nothing left to retire.
    pub(super) fn bank_event_scoring(
        &mut self,
        participant: u16,
        now_ms: u64,
    ) -> Result<(), replication::Error> {
        let Some(content) = self.scoring.clone() else {
            return Ok(());
        };
        let Some(which) = self
            .scoring_state
            .live
            .get(&participant)
            .and_then(|live| live.entities.iter().find(|e| e.which.is_event()))
            .map(|e| e.which)
        else {
            return Ok(());
        };
        let mut state = self.scoring_state.clone();
        let mut players = self.players.clone();
        let mut collected = Collected::default();
        self.retire(
            &content,
            &mut players,
            &mut state,
            participant,
            which,
            now_ms,
            &mut collected,
        )?;
        collected.retired.insert(participant);
        self.finish_scoring(&content, players, state, collected, now_ms)
    }

    /// Tests: open the participant's free-roam scoring (acquisition and the
    /// free-roam participant) on its ready car, as a free-roam pass would.
    #[cfg(test)]
    pub(in crate::net::players) fn open_free_roam_scoring(
        &mut self,
        participant: u16,
        now_ms: u64,
    ) -> Result<(), replication::Error> {
        let content = self.scoring.clone().ok_or(replication::Error::Shape)?;
        let car = self
            .world_cars
            .iter()
            .find(|(_, (owner, ready))| *owner == participant && *ready)
            .map(|(&car, _)| car)
            .ok_or(replication::Error::Shape)?;
        let mut state = self.scoring_state.clone();
        let mut players = self.players.clone();
        let mut collected = Collected::default();
        self.open(
            &content,
            &players,
            &mut state,
            Target { participant, car },
            now_ms,
        )?;
        for which in [Which::Acquisition, Which::Scoring] {
            self.start(
                &content,
                &mut players,
                &mut state,
                participant,
                which,
                None,
                now_ms,
                &mut collected,
            )?;
        }
        self.finish_scoring(&content, players, state, collected, now_ms)
    }

    /// Tests: step every pending delay entry of the participant's live
    /// sessions once with no elapsed time (the zero delays an AutoStart
    /// scheduled fire), as the next walk does, and flush their outputs.
    #[cfg(test)]
    pub(in crate::net::players) fn step_free_roam_zero_delays(
        &mut self,
        participant: u16,
        now_ms: u64,
    ) -> Result<(), replication::Error> {
        let content = self.scoring.clone().ok_or(replication::Error::Shape)?;
        let mut state = self.scoring_state.clone();
        let mut players = self.players.clone();
        let mut collected = Collected::default();
        let live = state
            .live
            .get(&participant)
            .ok_or(replication::Error::Shape)?;
        let car = live.car;
        let kinds: Vec<(Which, u16)> = live.entities.iter().map(|e| (e.which, e.ghost)).collect();
        let inputs = self.scoring_inputs(
            &content,
            &players,
            car,
            now_ms,
            state.nitrous.get(&car),
            &state,
        )?;
        for (which, ghost) in kinds {
            let mut after = None;
            loop {
                let entity = state
                    .live
                    .get_mut(&participant)
                    .and_then(|live| live.entity_mut(which))
                    .ok_or(replication::Error::Shape)?;
                let Some(entry) = entity.session.next_delay(after) else {
                    break;
                };
                after = Some(entry);
                let output = entity
                    .session
                    .step_delay(entry, 0.0, &inputs)
                    .map_err(fail("delay step"))?;
                Self::collect_output(
                    &content,
                    &mut players,
                    &mut state,
                    Scope {
                        participant,
                        which,
                        ghost,
                    },
                    output,
                    &mut collected,
                )?;
            }
        }
        self.finish_scoring(&content, players, state, collected, now_ms)
    }

    /// Bank a pass's awards into durable credits, then commit its state
    /// and world and flush the changes.
    fn finish_scoring(
        &mut self,
        content: &Content,
        players: Players,
        mut state: State,
        collected: Collected,
        now_ms: u64,
    ) -> Result<(), replication::Error> {
        // Bank awards into durable credits, one per participant.
        let thresholds = self
            .logic
            .as_deref()
            .and_then(|l| l.reputation_thresholds())
            .cloned();
        let mut grouped: BTreeMap<u16, Vec<Award>> = BTreeMap::new();
        for participant in &collected.retired {
            grouped.entry(*participant).or_default();
        }
        for (participant, award) in collected.awards {
            grouped.entry(participant).or_default().push(award);
        }
        for (participant, awards) in grouped {
            let Some(credit) = content.credit(&awards)? else {
                // A retire bank of all zeros still sends its group (E1288:
                // finishes, event starts, abandons; garage entry follows the
                // same root disable). Mid-session banks of zero do not (O4).
                // Prologue drives keep their output (no rule names them).
                let prologue = self
                    .participants
                    .intro_chapters()
                    .any(|(p, _)| p == participant);
                if collected.retired.contains(&participant) && !prologue {
                    if state.zero_banks.len() >= MAX_ZERO_BANKS {
                        return Err(replication::Error::Bound);
                    }
                    let after = state
                        .taken
                        .checked_add(state.pending_awards.len() as u64)
                        .ok_or(replication::Error::Bound)?;
                    tracing::info!(
                        participant,
                        after,
                        "owned scoring zero bank queued behind earlier credits"
                    );
                    state.zero_banks.push_back(ZeroBank { participant, after });
                }
                continue;
            };
            let Some(thresholds) = thresholds.clone() else {
                tracing::warn!(
                    participant,
                    "scoring credit without reputation thresholds; dropped"
                );
                continue;
            };
            if state.pending_awards.len() >= MAX_PENDING_AWARDS {
                return Err(replication::Error::Bound);
            }
            state.sequence = state
                .sequence
                .checked_add(1)
                .ok_or(replication::Error::Bound)?;
            // Sequences stay below the completions' bit (batch_ids).
            let batch_id =
                nfs_services::batch_ids::session_credit(state.batch_base, state.sequence)
                    .ok_or(replication::Error::Bound)?;
            if state.held.is_empty() {
                state.held_since_ms = now_ms;
            }
            state.held.insert(batch_id);
            tracing::info!(
                participant,
                total = credit.total,
                speed = credit.speed,
                style = credit.style,
                build = credit.build,
                crew = credit.crew,
                outlaw = credit.outlaw,
                batch_id,
                "owned scoring credit banked"
            );
            state.pending_awards.push_back(AwardRequest {
                participant,
                credit,
                batch_id,
                thresholds,
                player_index: players
                    .runtime_index(HOST_SELECTOR as u8, self.persona, participant)
                    .map(u32::from),
                event: None,
                story: None,
                grants: Vec::new(),
                withdrawal: None,
            });
        }
        if collected.replies.len()
            > nfs_world::session::MAX_RPC_QUEUE
                .saturating_sub(self.outbound.rpcs.len() + state.held_rpcs.len())
        {
            return Err(replication::Error::Bound);
        }
        let fired = collected
            .replies
            .iter()
            .any(|reply| matches!(reply, HostRpc::Event(_)));
        self.players = players;
        if !state.held.is_empty() {
            // Wait for the commit (released by `release_award`).
            state.held_rpcs.extend(collected.replies);
            self.scoring_state = state;
            self.flush_scoring(now_ms, false);
            return Ok(());
        }
        self.scoring_state = state;
        self.flush_scoring(now_ms, fired);
        self.outbound.extend_rpcs(collected.replies);
        Ok(())
    }

    /// One fixed world tick: pass 0 of every session whose car has a recent
    /// sample (AI sessions always), then one walk over the world's shared
    /// delay order across all of them.
    #[allow(clippy::too_many_arguments)]
    fn scoring_tick(
        &self,
        content: &Content,
        players: &mut Players,
        state: &mut State,
        snapshots: &mut BTreeMap<u16, Inputs>,
        ai_inputs: &mut BTreeMap<u16, Inputs>,
        drift_inputs: &mut BTreeMap<u16, Inputs>,
        hosted_inputs: &mut BTreeMap<u16, Inputs>,
        tick_ms: f64,
        collected: &mut Collected,
    ) -> Result<(), replication::Error> {
        for (&participant, inputs) in snapshots.iter_mut() {
            inputs.now = tick_ms / 1000.0;
            // A timed mode's score logic reads the event timer every tick.
            let timed: Vec<(Which, u16, (u16, u32, u32))> = state
                .live
                .get(&participant)
                .ok_or(replication::Error::Shape)?
                .entities
                .iter()
                .filter_map(|e| content.timed(e.which).map(|t| (e.which, e.ghost, t)))
                .collect();
            for (which, ghost, (node, _, left)) in timed {
                let Some(remaining) = self.event_time_left(participant, inputs.now) else {
                    continue;
                };
                let output = state
                    .live
                    .get_mut(&participant)
                    .and_then(|live| live.entity_mut(which))
                    .ok_or(replication::Error::Shape)?
                    .session
                    .update_snapshot(
                        node,
                        &[(left, nfs_world::scoring::value::Value::Float(remaining))],
                        inputs,
                    )
                    .map_err(fail("event timer"))?;
                Self::collect_output(
                    content,
                    players,
                    state,
                    Scope {
                        participant,
                        which,
                        ghost,
                    },
                    output,
                    collected,
                )?;
            }
            // A touge's score logic ranks every racer's bank and road
            // position (`tougescorelogic` SortAndRank #45 and #46): the
            // opponents' banks from their host sessions and the road order
            // from the race are imported before the tick.
            if let Some(remaining) = self.event_touge_remaining(participant) {
                let mut banks = BTreeMap::new();
                for (&racer, ai) in &state.drift_ai {
                    if ai.owner == participant
                        && let Some(bank) = super::events::drift_bank(
                            content,
                            ai.which,
                            &ai.session,
                            u64::from(racer),
                        )
                    {
                        banks.insert(racer, bank);
                    }
                }
                let entities: Vec<(Which, u16)> = state
                    .live
                    .get(&participant)
                    .ok_or(replication::Error::Shape)?
                    .entities
                    .iter()
                    .filter(|e| content.drift_result(e.which).is_some())
                    .map(|e| (e.which, e.ghost))
                    .collect();
                for (which, ghost) in entities {
                    let bank = content
                        .drift_result(which)
                        .ok_or(replication::Error::Shape)?
                        .clone();
                    let road = super::events::touge::road_property(
                        content.program(which)?.as_ref(),
                        &bank,
                    );
                    let entity = state
                        .live
                        .get_mut(&participant)
                        .and_then(|live| live.entity_mut(which))
                        .ok_or(replication::Error::Shape)?;
                    let imports = super::events::touge::touge_imports(
                        &entity.session,
                        participant,
                        self.persona,
                        &bank,
                        road.as_ref(),
                        &banks,
                        remaining,
                    );
                    let mut outputs = Vec::with_capacity(imports.len());
                    for (key, values) in imports {
                        outputs.push(
                            entity
                                .session
                                .import_participant_values(key, &values, inputs)
                                .map_err(fail("touge standings import"))?,
                        );
                    }
                    for output in outputs {
                        Self::collect_output(
                            content,
                            players,
                            state,
                            Scope {
                                participant,
                                which,
                                ghost,
                            },
                            output,
                            collected,
                        )?;
                    }
                }
            }
            let (car, last_ms) = {
                let live = state
                    .live
                    .get(&participant)
                    .ok_or(replication::Error::Shape)?;
                (live.car, live.last_ms)
            };
            // A car that stopped reporting holds its queries after the longest
            // covered gap; its timers keep running.
            if tick_ms > last_ms as f64 + f64::from(MAX_TICK_SECONDS) * 1000.0 {
                continue;
            }
            if let Some(nitrous) = state.nitrous.get_mut(&car) {
                nitrous.advance_to(tick_ms).map_err(fail("nitrous fuel"))?;
                if let Some(vehicle) = inputs.vehicle.as_mut() {
                    vehicle.nos = Some(nitrous.sample());
                }
            }
            let kinds: Vec<Which> = state.live[&participant]
                .entities
                .iter()
                .map(|e| e.which)
                .collect();
            let mut walk = posed(players, inputs, tick_ms)?;
            // The road query reads the walk's pose, like the other queries.
            if let Some(vehicle) = walk.vehicle {
                let road = road_sample(content, &vehicle)?;
                if road != walk.road {
                    walk.to_mut().road = road;
                }
            }
            for which in kinds {
                let (output, ghost) = {
                    let entity = state
                        .live
                        .get_mut(&participant)
                        .and_then(|live| live.entity_mut(which))
                        .ok_or(replication::Error::Shape)?;
                    let output = entity
                        .session
                        .tick_queries(TICK_SECONDS, &walk)
                        .map_err(fail("session tick"))?;
                    (output, entity.ghost)
                };
                Self::collect_output(
                    content,
                    players,
                    state,
                    Scope {
                        participant,
                        which,
                        ghost,
                    },
                    output,
                    collected,
                )?;
            }
            let drifting = state
                .live
                .get(&participant)
                .and_then(|live| live.entities.iter().find(|e| e.which == Which::Acquisition))
                .and_then(|e| e.session.buildup_drifting());
            if let Some(drifting) = drifting {
                let walks = state.drifting.entry(participant).or_default();
                walks.push_back((grid_tick(tick_ms), drifting));
                while walks.len() > DRIFT_WALKS {
                    walks.pop_front();
                }
            }
        }
        for (participant, inputs) in ai_inputs.iter_mut() {
            inputs.now = tick_ms / 1000.0;
            let live = state
                .ai
                .get_mut(participant)
                .ok_or(replication::Error::Shape)?;
            let output = live
                .session
                .tick_queries(TICK_SECONDS, &*posed(players, inputs, tick_ms)?)
                .map_err(fail("AI scoring tick"))?;
            ai::local_output(content, *participant, output, state.trace)?;
        }
        // Drift contest opponents: their timer, then their queries. Their
        // outputs stay local (no entity); only their participant store counts.
        for (participant, inputs) in drift_inputs.iter_mut() {
            inputs.now = tick_ms / 1000.0;
            let Some(ai) = state.drift_ai.get_mut(participant) else {
                continue;
            };
            // A touge opponent's score logic reads the road order too.
            if let Some(remaining) = self.event_touge_remaining(ai.owner)
                && let Some(bank) = content.drift_result(ai.which)
            {
                let road =
                    super::events::touge::road_property(content.program(ai.which)?.as_ref(), bank);
                for (key, values) in super::events::touge::touge_imports(
                    &ai.session,
                    *participant,
                    u64::from(*participant),
                    bank,
                    road.as_ref(),
                    &BTreeMap::new(),
                    remaining,
                ) {
                    ai.session
                        .import_participant_values(key, &values, inputs)
                        .map_err(fail("touge opponent road import"))?;
                }
            }
            if let Some((node, _, left)) = content.timed(ai.which)
                && let Some(remaining) = self.event_time_left(ai.owner, inputs.now)
            {
                ai.session
                    .update_snapshot(
                        node,
                        &[(left, nfs_world::scoring::value::Value::Float(remaining))],
                        inputs,
                    )
                    .map_err(fail("drift opponent timer"))?;
            }
            ai.session
                .tick_queries(TICK_SECONDS, &*posed(players, inputs, tick_ms)?)
                .map_err(fail("drift opponent tick"))?;
        }
        for (participant, inputs) in hosted_inputs.iter_mut() {
            inputs.now = tick_ms / 1000.0;
            let hosted = state
                .hosted
                .get_mut(participant)
                .ok_or(replication::Error::Shape)?;
            // Its start already ran this whole tick, and a session started at
            // that tick never runs an earlier one (a running clock's due list
            // can hold the ticks before it, or a catch-up after a deferred
            // pass): its time only moves forward.
            if hosted.covered_by_prime(tick_ms) {
                continue;
            }
            let output = hosted
                .session
                .tick_queries(TICK_SECONDS, &*posed(players, inputs, tick_ms)?)
                .map_err(fail("hosted scoring tick"))?;
            hosted.push(tick_ms, output);
        }
        // Sessions of the walk: players' entities, then AI participants,
        // then contest opponents, then hosted sessions (indices from
        // `scopes.len()` on).
        let mut scopes: Vec<Option<Result<Scope, u16>>> = Vec::new();
        let mut hosted_scopes: Vec<u16> = Vec::new();
        // The last delay entry of the sessions primed at this tick: they are
        // not walked again, but they stay in the tail rule so the others keep
        // the merged walk's cadence.
        let mut settled_tail: Option<u64> = None;
        let outputs = {
            let mut sessions: Vec<(&mut Session, &Inputs)> = Vec::new();
            for (&participant, live) in state.live.iter_mut() {
                let Some(inputs) = snapshots.get(&participant) else {
                    continue;
                };
                for entity in live.entities.iter_mut() {
                    scopes.push(Some(Ok(Scope {
                        participant,
                        which: entity.which,
                        ghost: entity.ghost,
                    })));
                    sessions.push((&mut entity.session, inputs));
                }
            }
            for (&participant, live) in state.ai.iter_mut() {
                let Some(inputs) = ai_inputs.get(&participant) else {
                    continue;
                };
                scopes.push(Some(Err(participant)));
                sessions.push((&mut live.session, inputs));
            }
            for (&participant, ai) in state.drift_ai.iter_mut() {
                let Some(inputs) = drift_inputs.get(&participant) else {
                    continue;
                };
                scopes.push(None);
                sessions.push((&mut ai.session, inputs));
            }
            for (&participant, hosted) in state.hosted.iter_mut() {
                let Some(inputs) = hosted_inputs.get(&participant) else {
                    continue;
                };
                if hosted.primed == Some(grid_tick(tick_ms)) {
                    settled_tail = settled_tail.max(hosted.session.last_delay());
                    continue;
                }
                if hosted.covered_by_prime(tick_ms) {
                    continue;
                }
                hosted_scopes.push(participant);
                sessions.push((&mut hosted.session, inputs));
            }
            nfs_world::scoring::interpreter::walk_delays_after_settled(
                &mut sessions,
                TICK_SECONDS,
                settled_tail,
            )
            .map_err(fail("delay walk"))?
        };
        for (index, output) in outputs {
            if let Some(hosted) = index.checked_sub(scopes.len()) {
                let participant = *hosted_scopes.get(hosted).ok_or(replication::Error::Shape)?;
                state
                    .hosted
                    .get_mut(&participant)
                    .ok_or(replication::Error::Shape)?
                    .push(tick_ms, output);
                continue;
            }
            match scopes
                .get(index)
                .copied()
                .ok_or(replication::Error::Shape)?
            {
                None => {}
                Some(Ok(scope)) => {
                    Self::collect_output(content, players, state, scope, output, collected)?
                }
                Some(Err(participant)) => {
                    ai::local_output(content, participant, output, state.trace)?
                }
            }
        }
        Ok(())
    }

    /// The next credit to commit. Zero banks queued before it leave first,
    /// once every credit ahead of them has finished: this runs only when no
    /// credit commit is outstanding.
    pub(in crate::net) fn take_award(&mut self) -> Option<AwardRequest> {
        if !self.release_zero_banks() {
            return None;
        }
        let request = self.scoring_state.pending_awards.pop_front()?;
        self.scoring_state.taken = self.scoring_state.taken.saturating_add(1);
        Some(request)
    }

    /// Send every zero bank whose earlier credits have all been taken and
    /// finished, with the account's current totals. False when the call
    /// queue has no room; the bank waits and so do the credits behind it.
    fn release_zero_banks(&mut self) -> bool {
        while let Some(&bank) = self.scoring_state.zero_banks.front() {
            if bank.after > self.scoring_state.taken {
                break;
            }
            let calls = match self.zero_bank_calls(bank.participant) {
                Ok(calls) => calls,
                Err(error) => {
                    tracing::warn!(
                        participant = bank.participant,
                        ?error,
                        producer = "owned scoring zero bank",
                        reason = "keeper calls not buildable",
                        "zero bank dropped"
                    );
                    self.scoring_state.zero_banks.pop_front();
                    continue;
                }
            };
            if calls.len()
                > nfs_world::session::MAX_RPC_QUEUE
                    .saturating_sub(self.outbound.rpcs.len() + self.scoring_state.held_rpcs.len())
            {
                return false;
            }
            self.scoring_state.zero_banks.pop_front();
            tracing::info!(
                participant = bank.participant,
                calls = calls.len(),
                "owned scoring zero bank sent"
            );
            // Every credit taken before this bank has committed. A committed
            // credit whose calls still wait for a later held batch goes first:
            // the group queues behind it and leaves with the held output.
            self.push_committed_calls(calls);
        }
        true
    }

    /// Queue committed calls that are not a held batch's own: behind any
    /// earlier committed credit's held calls, else at once.
    fn push_committed_calls(&mut self, calls: Vec<HostRpc>) {
        if self.scoring_state.held_committed {
            self.scoring_state.held_rpcs.extend(calls);
        } else {
            self.outbound.extend_rpcs(calls);
        }
    }

    /// The six keepers' refresh when a restarted participant leaves free
    /// roam: amount 0 with the committed totals, after STARTUP c2 m1 and the
    /// world deactivation's S161 c47 m4 and c19 m1 (E994 3/3 local leaves,
    /// rows 3966, 7066-7070 and 12549; E1023 5/5 placements). It queues as
    /// a zero bank, so a credit taken before it (the aborted attempt's
    /// banked REP) goes first and is never replaced by a 0 (E1023 restarts
    /// 2 and 4 carried 747 here; its source is not identified).
    pub(super) fn queue_zero_refresh(&mut self, participant: u16) {
        if self.scoring.is_none() {
            return;
        }
        let state = &mut self.scoring_state;
        if state.zero_banks.len() >= MAX_ZERO_BANKS {
            tracing::warn!(
                participant,
                producer = "owned scoring keeper refresh",
                reason = "zero bank queue full",
                "keeper refresh dropped"
            );
            return;
        }
        let after = state
            .taken
            .saturating_add(state.pending_awards.len() as u64);
        state.zero_banks.push_back(ZeroBank { participant, after });
        tracing::info!(participant, after, "owned scoring keeper refresh queued");
    }

    /// A zero bank's six keeper calls: amount 0, the committed totals.
    fn zero_bank_calls(&self, participant: u16) -> Result<Vec<HostRpc>, replication::Error> {
        let persistent = self
            .persistent
            .as_deref()
            .ok_or(replication::Error::Shape)?;
        let totals = nfs_services::reputation::Scores::load(persistent)
            .map_err(|_| replication::Error::Shape)?;
        let zero = nfs_services::reputation::Scores {
            total: 0,
            build: 0,
            crew: 0,
            outlaw: 0,
            speed: 0,
            style: 0,
        };
        self.keeper_calls(&self.players, participant, totals, zero, None)
    }

    /// The Gameplay scene and the selector of each keeper the table lists,
    /// checked against the scene's serializers.
    #[allow(clippy::type_complexity)]
    pub(super) fn keeper_selectors(
        &self,
        players: &Players,
    ) -> Result<
        Option<(u16, Vec<(nfs_world::scoring::interpreter::Category, u16)>)>,
        replication::Error,
    > {
        let Some(content) = self.scoring.as_deref() else {
            return Ok(None);
        };
        let keepers = content.keepers();
        if keepers.is_empty() {
            return Ok(None);
        }
        let world = players.objects();
        let scene = world
            .scene(nfs_content::assets::scene_key("levels/genesis01/gameplay"))
            .ok_or(replication::Error::UnknownObject)?;
        let Some(replication::Initial::SubLevel { fields, .. }) =
            world.get(scene).map(|o| &o.initial)
        else {
            return Err(replication::Error::TypeMismatch);
        };
        let mut out = Vec::with_capacity(keepers.len());
        for keeper in keepers {
            let selector = fields
                .get(keeper.serializer)
                .and_then(replication::sublevel::Initial::rpc)
                .ok_or(replication::Error::TypeMismatch)?
                .selector;
            if selector != keeper.selector {
                tracing::error!(
                    category = ?keeper.category,
                    serializer = keeper.serializer,
                    selector,
                    expected = keeper.selector,
                    producer = "score keeper calls",
                    reason = "keeper table disagrees with the installed scene",
                    "score keeper calls refused"
                );
                return Err(replication::Error::TypeMismatch);
            }
            out.push((keeper.category, selector));
        }
        Ok(Some((scene, out)))
    }

    /// The achievement manager's `awardAchievement` calls for one changed
    /// score keeper: one per installed REP level bound that `level` has
    /// reached, in the calculator's order, each with the participant's
    /// Player and the flag clear. The installed level calculator fires its
    /// bounds' achievement entities whenever a keeper's value changes
    /// (`nfs_content::achievements`); the official host sends the call
    /// directly before the keeper's own call (mro-easy and manu-easy: 122
    /// of 122 keeper calls with an amount in three drift trials; none
    /// before the 133 with amount 0) and sends none below the first bound
    /// (spike-easy 1,581.509 s at level 9, then 1,581.581 s at level 10).
    fn achievement_calls(
        &self,
        players: &Players,
        participant: u16,
        level: i32,
    ) -> Result<Vec<HostRpc>, replication::Error> {
        let Some(awards) = self.scoring.as_deref().and_then(Content::level_awards) else {
            return Ok(vec![]);
        };
        if !awards.awards.iter().any(|a| level >= a.level) {
            return Ok(vec![]);
        }
        let world = players.objects();
        let scene = world
            .scene(nfs_content::assets::scene_key("levels/genesis01/gameplay"))
            .ok_or(replication::Error::UnknownObject)?;
        let Some(replication::Initial::SubLevel { fields, .. }) =
            world.get(scene).map(|o| &o.initial)
        else {
            return Err(replication::Error::TypeMismatch);
        };
        let selector = fields
            .get(awards.manager)
            .and_then(replication::sublevel::Initial::rpc)
            .ok_or(replication::Error::TypeMismatch)?
            .selector;
        // The call resolves a Player, not its joined Participant.
        let Some(replication::Initial::Participant(owner)) =
            world.get(participant).map(|object| &object.initial)
        else {
            return Err(replication::Error::TypeMismatch);
        };
        awards
            .awards
            .iter()
            .filter(|a| level >= a.level)
            .map(|a| {
                Ok(HostRpc::GameMode(crate::event_logic::call(
                    world,
                    scene,
                    selector,
                    0,
                    Some(owner.player),
                    nfs_world::game_mode::Arguments::Achievement {
                        bundle: awards.bundle,
                        flat: a.flat,
                        flag: false,
                    },
                )?))
            })
            .collect()
    }

    /// A bank's ScoreKeeper calls on the gameplay scene, one per keeper in
    /// the official group order (E1288: s58, s66, s67, s65, s63, s64 in 482
    /// of 482 official groups). With `thresholds`, each keeper call with an
    /// amount follows the level achievement calls of the level the bank's
    /// Total gives (`achievement_calls`).
    fn keeper_calls(
        &self,
        players: &Players,
        participant: u16,
        totals: nfs_services::reputation::Scores,
        award: nfs_services::reputation::Scores,
        thresholds: Option<&nfs_services::reputation::Thresholds>,
    ) -> Result<Vec<HostRpc>, replication::Error> {
        let Some((scene, keepers)) = self.keeper_selectors(players)? else {
            return Ok(vec![]);
        };
        let world = players.objects();
        let value = |scores: &nfs_services::reputation::Scores,
                     category|
         -> Result<u32, replication::Error> {
            use nfs_world::scoring::interpreter::Category;
            let v = match category {
                Category::Total => scores.total,
                Category::Speed => scores.speed,
                Category::Style => scores.style,
                Category::Build => scores.build,
                Category::Crew => scores.crew,
                Category::Outlaw => scores.outlaw,
            };
            u32::try_from(v).map_err(|_| replication::Error::Shape)
        };
        let level = thresholds.map(|t| {
            t.evaluate(totals)
                .get(nfs_services::reputation::Field::Level)
        });
        let mut out = Vec::with_capacity(keepers.len());
        for (category, selector) in keepers {
            let amount = value(&award, category)?;
            if let Some(level) = level
                && amount != 0
            {
                out.extend(self.achievement_calls(players, participant, level)?);
            }
            out.push(HostRpc::GameMode(crate::event_logic::call(
                world,
                scene,
                selector,
                0,
                Some(participant),
                nfs_world::game_mode::Arguments::ScoreAward {
                    total: value(&totals, category)?,
                    amount,
                },
            )?));
        }
        Ok(out)
    }

    /// A granted credit's calls on the Total keeper only, one per grant in
    /// order. Each call's total is the keeper's running total after it:
    /// `after` (the Total this batch's commit recorded) less every later
    /// grant (E1288 E1026 260.293 s: 13,500 to 26,919, then 1,000 to 27,919).
    fn grant_calls(
        &self,
        players: &Players,
        participant: u16,
        after: i32,
        grants: &[Grant],
        thresholds: &nfs_services::reputation::Thresholds,
    ) -> Result<Vec<HostRpc>, replication::Error> {
        let Some((scene, keepers)) = self.keeper_selectors(players)? else {
            return Ok(vec![]);
        };
        let world = players.objects();
        let mut out = Vec::with_capacity(grants.len());
        for (index, grant) in grants.iter().enumerate() {
            let (_, selector) = keepers
                .iter()
                .find(|(category, _)| *category == grant.category)
                .ok_or(replication::Error::Shape)?;
            let later: i64 = grants[index + 1..]
                .iter()
                .map(|g| i64::from(g.amount))
                .sum();
            let total =
                u32::try_from(i64::from(after) - later).map_err(|_| replication::Error::Shape)?;
            let amount = u32::try_from(grant.amount).map_err(|_| replication::Error::Shape)?;
            if amount != 0 {
                // The level this grant's own running Total gives (spike-easy
                // 1,581.581 s: both grants of the finish that reached level 10).
                let level = thresholds
                    .evaluate(nfs_services::reputation::Scores {
                        total: i32::try_from(total).map_err(|_| replication::Error::Shape)?,
                        build: 0,
                        crew: 0,
                        outlaw: 0,
                        speed: 0,
                        style: 0,
                    })
                    .get(nfs_services::reputation::Field::Level);
                out.extend(self.achievement_calls(players, participant, level)?);
            }
            out.push(HostRpc::GameMode(crate::event_logic::call(
                world,
                scene,
                *selector,
                0,
                Some(participant),
                nfs_world::game_mode::Arguments::ScoreAward { total, amount },
            )?));
        }
        Ok(out)
    }

    /// Accept a committed credit: adopt the account view, keep the item
    /// collection for later purchases and refresh the presented REP fields.
    /// Field changes join the coalesced scoring flush.
    pub(in crate::net) fn present_award(
        &mut self,
        request: &AwardRequest,
        credited: &Credited,
    ) -> Result<bool, replication::Error> {
        request.check_grants()?;
        if let Some(before) = &self.persistent
            && credited.loaded.generation() < before.generation()
        {
            return Err(replication::Error::Shape);
        }
        let scores = nfs_services::reputation::Scores::load(&credited.loaded)
            .map_err(|_| replication::Error::Shape)?;
        // The Total this batch's own commit recorded, durably with its id: a
        // replay's snapshot can include later credits, so first apply and
        // replay both take the stored value (finish-awards C1).
        let granted_total = if request.grants.is_empty() {
            None
        } else {
            // The credit commit paths record a Total whenever the catalog has
            // one, and `scores` above needs it, so only a replay of a batch
            // applied before the store kept Totals arrives without one.
            if credited.total.is_none() {
                if credited.replayed {
                    tracing::warn!(
                        participant = request.participant,
                        batch_id = request.batch_id,
                        producer = "owned reputation credit",
                        reason =
                            "the store holds no Total for this batch (applied before schema 6)",
                        "replayed credit's ScoreAward calls omitted"
                    );
                } else {
                    tracing::error!(
                        participant = request.participant,
                        batch_id = request.batch_id,
                        producer = "owned reputation credit",
                        reason = "the commit recorded no Total with its batch",
                        "credit's ScoreAward calls omitted"
                    );
                }
            }
            credited.total
        };
        let values = request.thresholds.evaluate(scores);
        let mut players = self.players.clone();
        let mut dirty = self.scoring_state.dirty.clone();
        let mut changed = 0usize;
        let mut committed_calls = Vec::new();
        let mut old_level = None;
        if let Some(logic) = self.logic.as_deref() {
            let stat_fields = logic.reputation_stat_fields();
            for (participant, ghosts) in &self.logic_ghosts {
                if !self
                    .players
                    .owns_participant(HOST_SELECTOR as u8, self.persona, *participant)
                {
                    continue;
                }
                for (capture, index, field) in logic.reputation_fields() {
                    let value = values.get(field);
                    let Some(&ghost) = ghosts.get(&capture) else {
                        continue;
                    };
                    let replication::Update::Entity { binding, .. } = &players
                        .objects()
                        .get(ghost)
                        .ok_or(replication::Error::UnknownObject)?
                        .current
                    else {
                        continue;
                    };
                    let binding = binding.clone();
                    let kinds = binding.profile()?.kinds().to_vec();
                    if kinds.get(index) != Some(&nfs_world::replication::entity::Kind::I32Property)
                    {
                        return Err(replication::Error::TypeMismatch);
                    }
                    if field == nfs_services::reputation::Field::Level {
                        let replication::Initial::Entity { fields, .. } = &players
                            .objects()
                            .get(ghost)
                            .ok_or(replication::Error::UnknownObject)?
                            .initial
                        else {
                            return Err(replication::Error::TypeMismatch);
                        };
                        // Compare the currently presented property, not the
                        // newest Loaded snapshot: another committed storage job
                        // can already have refreshed that snapshot. Publication
                        // and this property update are adopted together below.
                        if fields.get(index)
                            != Some(&nfs_world::replication::entity::Initial::I32Property(Some(
                                value,
                            )))
                        {
                            for &(_, publisher) in
                                stat_fields.iter().filter(|(id, _)| *id == capture)
                            {
                                let Some(nfs_world::replication::entity::Initial::RpcVariant {
                                    rpc,
                                    ..
                                }) = fields.get(publisher)
                                else {
                                    return Err(replication::Error::TypeMismatch);
                                };
                                // This method resolves a Player, not its joined
                                // Participant (event state calls use the latter).
                                let Some(replication::Initial::Participant(owner)) = players
                                    .objects()
                                    .get(*participant)
                                    .map(|object| &object.initial)
                                else {
                                    return Err(replication::Error::TypeMismatch);
                                };
                                committed_calls.push(HostRpc::GameMode(crate::event_logic::call(
                                    players.objects(),
                                    ghost,
                                    rpc.selector,
                                    0,
                                    Some(owner.player),
                                    nfs_world::game_mode::Arguments::Word(value as u32),
                                )?));
                                if *participant == request.participant
                                    && let Some(
                                        nfs_world::replication::entity::Initial::I32Property(
                                            previous,
                                        ),
                                    ) = fields.get(index)
                                {
                                    old_level = *previous;
                                }
                            }
                        }
                    }
                    let mut fields = vec![None; kinds.len()];
                    fields[index] = Some(nfs_world::replication::entity::Update::I32Property(
                        Some(value),
                    ));
                    if let Some(record) =
                        players.change(ghost, replication::Update::Entity { binding, fields })?
                    {
                        merge_record(&mut dirty, record)?;
                        changed += 1;
                    }
                }
            }
        }
        let level_notifications = old_level.map_or_else(Vec::new, |previous| {
            self.prepare_level_discovery(previous, &credited.loaded, &mut committed_calls)
        });
        // Prepare all output and check queue capacity before adopting any of the
        // refreshed state. A full queue must leave publication retryable.
        if request.event.is_some()
            && let Some(bank) = self.bank_notification(credited.loaded.balance().0)?
        {
            committed_calls.push(bank);
        }
        // A pursuit's fine: BankEntity updateBalance twice with the new
        // balance (TRACED, 5 of 5 official code-1/2 outcomes: MRO 30927 /
        // 30933, drag 65648 / 65652, E1026 ep4 30173 and +0.100). DIVERGENCE:
        // officially in the outcome row and 0.1-0.2 s after it; here both go
        // with the commit's flush, after the worker's write.
        if request.withdrawal.is_some()
            && let Some(bank) = self.bank_notification(credited.loaded.balance().0)?
        {
            committed_calls.extend([bank, bank]);
        }
        if let Some(story) = &request.story {
            committed_calls.extend(self.committed_progression_calls(
                &story.progression,
                &credited.loaded,
                request.participant,
            )?);
        }
        if request.withdrawal.is_some() {
            // No REP changes: no keeper call (no ScoreAward follows an
            // official bust or surrender).
        } else if request.grants.is_empty() {
            committed_calls.extend(self.keeper_calls(
                &players,
                request.participant,
                scores,
                request.credit,
                Some(&request.thresholds),
            )?);
        } else if let Some(after) = granted_total {
            committed_calls.extend(self.grant_calls(
                &players,
                request.participant,
                after,
                &request.grants,
                &request.thresholds,
            )?);
        }
        let room =
            nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.scoring_state.held_rpcs.len());
        if committed_calls.len() > room {
            // No amount of draining the outbound FIFO can fit this held group.
            return Err(replication::Error::Bound);
        }
        if committed_calls.len() > room.saturating_sub(self.outbound.rpcs.len()) {
            return Ok(false);
        }
        let held = self.scoring_state.held.contains(&request.batch_id);
        let invitations = self.prepare_result_invitation(request)?;
        // Adopt the refreshed collection (unlock grants join a credit) and keep
        // the garage population's spawn snapshot in step with it: the garage
        // return compares the live inventory with that snapshot and refuses a
        // changed one (E917: every frame carrying the return RPC was refused
        // after a credit had replaced the collection behind the snapshot).
        if let Some(inventory) = &mut self.inventory
            && inventory.items.items.len() <= credited.items.items.len()
            && inventory.items != credited.items
        {
            let refreshed = Inventory {
                slots: inventory.slots,
                items: credited.items.clone(),
            };
            let synced = match &mut self.population {
                Some(population) => population
                    .refresh_inventory(
                        &players,
                        HOST_SELECTOR as u8,
                        self.persona,
                        inventory,
                        &refreshed,
                    )
                    .is_ok(),
                None => true,
            };
            if synced {
                *inventory = refreshed;
            } else {
                // Keep the spawn-time collection: the next garage load reads
                // the committed inventory anyway, and the return stays valid.
                tracing::warn!(
                    participant = request.participant,
                    "credited collection not adopted; garage population out of step"
                );
            }
        }
        self.persistent = Some(credited.loaded.clone());
        self.active_invitations = invitations;
        tracing::info!(
            participant = request.participant,
            batch_id = request.batch_id,
            event = ?request.event.as_ref().map(|e| e.event_id),
            replayed = credited.replayed,
            total = scores.total,
            level = values.get(nfs_services::reputation::Field::Level),
            fields = changed,
            "owned reputation credit committed"
        );
        self.scoring_state.dirty = dirty;
        self.players = players;
        self.event_discovery.commit_level(
            &level_notifications,
            held || self.scoring_state.held_committed,
        );
        if held {
            self.scoring_state.held_rpcs.extend(committed_calls);
            self.scoring_state.held_committed = true;
        } else {
            self.push_committed_calls(committed_calls);
        }
        if request.event.is_some() {
            self.event_credit_committed(request.participant, request.batch_id);
        }
        self.release_award(request.batch_id);
        // Zero banks queued behind this credit follow it.
        self.release_zero_banks();
        Ok(true)
    }

    #[cfg(test)]
    pub(in crate::net) fn awarded(
        &mut self,
        request: &AwardRequest,
        credited: Credited,
    ) -> Result<(), replication::Error> {
        self.present_award(request, &credited)?
            .then_some(())
            .ok_or(replication::Error::Bound)
    }
}

#[cfg(test)]
mod hosted_tests;

#[cfg(test)]
mod remote_tests {
    use super::remote_fires;
    use nfs_world::scoring::events::{Endpoint, Remote, RemoteEmission};

    #[test]
    fn remote_rows_fire_on_the_networked_bus_ordinal_and_others_are_counted() {
        let emission = RemoteEmission {
            source: Endpoint {
                node: 81,
                event: 0x4a75_7ba6,
            },
            connections: vec![
                Remote { bus: 2, index: 27 },
                Remote { bus: 3, index: 5 },
                Remote { bus: 9, index: 37 },
            ],
            context: None,
        };
        let entities = [
            Some(1),
            Some(2),
            Some(3),
            None,
            Some(4),
            None,
            None,
            None,
            None,
            Some(5),
        ];
        let (fires, skipped) = remote_fires(&entities, 598, &emission);
        assert_eq!(skipped, 1);
        assert_eq!(fires.len(), 2);
        assert_eq!(
            (
                fires[0].event(),
                fires[0].target.ghost,
                fires[0].target.entity
            ),
            (27, 598, 3)
        );
        assert_eq!((fires[1].event(), fires[1].target.entity), (37, 5));
        assert!(fires.iter().all(|f| f.player.is_none()));
        // A bus beyond the table is also counted, never fired.
        let beyond = RemoteEmission {
            connections: vec![Remote { bus: 40, index: 1 }],
            ..emission
        };
        assert_eq!(remote_fires(&entities, 598, &beyond), (Vec::new(), 1));
    }
}
