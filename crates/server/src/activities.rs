// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Free-roam activities on the host (`nfs_content::events::activities`):
//! speed runs and drift corners. Every family is host-authoritative: the
//! client reports volume and checkpoint crossings and its vehicle state, and
//! shows "collected" only from the host's notifications. Pure: the listener
//! owns delivery, persistence and timing.
//!
//! What runs here, each rule with its authored source:
//! - Launch (`speedrunprefab`/`driftcornerprefab`): the launch set is
//!   (volume \ blocked \ done), for drift corners intersected with the armed
//!   set; `blocked` is the Activities gate's set (participants in a mode of
//!   category isblockingauthoredevents, groupinvites, isinintro or
//!   pursuits); `done` is filled at launch and emptied when the participant
//!   leaves the volume (`removeparticipantwhenexitingvolumelogic`).
//! - Speed-run launch (`speedrunlaunchlogic`, checked every 0.01 s): stopped
//!   (0.001 > |v|²) and facing (the normalized forwards' dot ≥ cos(45°·π/180)
//!   of the trial area's `StartAreaDirection`) launches on the first check
//!   both hold, a check after the tick the participant joined the launch
//!   set (the logic exists first); stopped and not facing sets the
//!   wrong-direction SyncedBool.
//! - Speed run: countdown (4 s stopwatch) → main: the minimum speed (27)
//!   must be reached within 10 s, and the car may not stay below it for 6 s
//!   (both stopwatches of `speedrunmainstateplb`); a solid-world collision
//!   disqualifies; the route's last checkpoint queues the finish, which
//!   ends the main state `FINISH_HOLD_S` after the crossing's time (the
//!   main state, its speed checks and its collision query live until then);
//!   the main state's lifetime is the run's time.
//! - Speed-run notification (`activitynotificationplb` of the speed run's
//!   notification area): while the participant is inside the area (the
//!   client's crossing reports) and runs nothing, its flag is the facing
//!   test of the car's orientation forward against the area's direction.
//!   It launches nothing.
//! - Outro (5 s stopwatch, paused by a crash for the 4 s restart delay):
//!   a speed run reports its result when its time ≤ the target (Math 32:
//!   the authored time while uncollected, else the speed-wall best, else
//!   never); a drift corner when its banked score ≥ the target (Math 41,
//!   the same rule on the score). Otherwise the outro goes to the final
//!   state without a result.
//! - Disqualified (2 s stopwatch, same crash pause) → final, no result.
//! - Drift-corner arming (`activitynotificationplb` per gate): a participant
//!   inside a gate while facing within its angle of the gate direction
//!   is in that gate's set (tested continuously, not only at the entry);
//!   the corner stays armed while in a gate set and
//!   for 10 s after leaving the last one
//!   (`removeparticipantfromsetaftertimeoutlogic`). Entering the corner while
//!   armed launches after the launch delay (`driftcornerlaunchlogic`).
//! - Drift corner main (`driftcornermainstateplb`): the first banked chain
//!   ends it into the outro; leaving the corner volume banks a running chain
//!   (outro) or, with no chain, ends it without a result; stopped
//!   (0.0001 > |v|²) or a collision disqualifies. The chain and bank values
//!   come from the drift score core, which the caller runs.
//!
//! Replication (`replication`, driven by the listener's `activity_modes`)
//! follows this model's events: the game mode, its state logics and calls,
//! the instance's set-controlled logics, their synchronized values and the
//! networked events. The collision query's reports come back from the
//! replicated main-state logic (`Runs::collision`).
use nfs_content::events::{
    activities::{Activity, DriftCornerRules, Ending, Family, SpeedRunRules},
    discovery::Endpoint,
};
use nfs_world::{
    game_mode::Arguments,
    participants::{self, HostRpc},
    replication::{Error, Initial, state::World},
};
use std::collections::{BTreeMap, BTreeSet};

/// Bound on participants with activity state.
pub const MAX_PARTICIPANTS: usize = 64;
/// Longest step one tick may integrate.
pub const MAX_STEP_SECONDS: f64 = 0.25;
/// `ActivitiesTable` speed-run targets clamp the wall value like Math 30
/// (`Clamp` 0..214748368 before the division by 1000).
const WALL_CLAMP: f32 = 214_748_368.;
/// The speed run's finish hold: the server `FinishLine` transition
/// (`ServerFinishLineGameModeStateTransitionEntity`, vtable 0x1422c81f0,
/// slot 23 at 0x144663230) moves a queued finisher out of the main state
/// only once `entry_time + 0.5 ≤ now` (double 0.5 at 0x141f26bd0) and only
/// while the participant is still in the state (0x14402ab60). The entry
/// time is the client's crossing time: E1288/E1285 SR-a..d recorded 547,
/// 584, 581 and 549 ms past the last crossing's `seconds`, all within one
/// ~100 ms host frame after the 0.5 s, while SR-c's main ended 301 ms after
/// its last crossing was processed.
pub const FINISH_HOLD_S: f64 = 0.5;

#[derive(Clone, Debug)]
pub struct Content {
    content: nfs_content::events::activities::Content,
    /// The drift corners' score source (`driftcornermainstateplb` on the
    /// scoring interpreter); None leaves every drift chain at zero.
    drift: Option<std::sync::Arc<nfs_content::events::activities::DriftScore>>,
    /// The cinematic collectibles' result rules; None leaves their prompts
    /// without a result.
    cinematic: Option<nfs_content::events::activities::CinematicRules>,
    /// The activities' replicated game modes and logics; None runs the host
    /// model without replicating it.
    modes: Option<std::sync::Arc<replication::Modes>>,
    /// The events scene's presence logics a run's participant holds:
    /// `participantingamemodelogic` from the launch to the release and
    /// `participantincooldownlogic` from the release (E1285, 11 of 11
    /// activity runs). Without them the run presents neither.
    presence: BTreeMap<crate::collectibles::Presence, PresenceLayout>,
}
type PresenceLayout = (
    nfs_content::participant_logic::Layout,
    nfs_world::replication::entity::creation::Content,
);
impl PartialEq for Content {
    fn eq(&self, other: &Self) -> bool {
        self.content == other.content
            && self.cinematic == other.cinematic
            && self.modes == other.modes
            && self.presence.keys().eq(other.presence.keys())
            && self
                .presence
                .values()
                .zip(other.presence.values())
                .all(|(a, b)| a.0 == b.0)
            && match (&self.drift, &other.drift) {
                (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}
// Every float is validated finite, so equality is an equivalence.
impl Eq for Content {}

impl Content {
    pub fn prepare(index: &mut nfs_content::assets::AssetIndex) -> Result<Self, crate::Failure> {
        let content = index
            .activities()
            .map_err(|_| crate::Failure::ProfileConfig)?;
        let mut prepared = Self::new(content)?;
        prepared.check_walls(index)?;
        match index.drift_corner_score() {
            Ok(score) => prepared.drift = Some(std::sync::Arc::new(score)),
            Err(error) => tracing::warn!(
                %error,
                "drift-corner score logic unavailable; drift corners bank nothing"
            ),
        }
        let mut modes = Vec::with_capacity(prepared.content.activities.len());
        for activity in &prepared.content.activities {
            match index.activity_mode(activity) {
                Ok(mode) => modes.push(mode),
                Err(error) => {
                    tracing::warn!(
                        %error,
                        activity = activity.id,
                        "activity game mode unresolved; activities are not replicated"
                    );
                    modes.clear();
                    break;
                }
            }
        }
        if !modes.is_empty() {
            match replication::Modes::new(modes) {
                Ok(modes) => prepared.modes = Some(std::sync::Arc::new(modes)),
                Err(error) => tracing::warn!(
                    ?error,
                    "activity game modes refused; activities are not replicated"
                ),
            }
        }
        match index.cinematic_rules() {
            Ok(rules) => prepared.cinematic = Some(rules),
            Err(error) => tracing::warn!(
                %error,
                "cinematic collectible rules unavailable; prompts complete nothing"
            ),
        }
        for (kind, blueprint) in [
            (
                crate::collectibles::Presence::InMode,
                crate::event_logic::request::IN_GAME_MODE,
            ),
            (
                crate::collectibles::Presence::Cooldown,
                crate::event_logic::request::COOLDOWN,
            ),
        ] {
            match index.participant_layout(
                "levels/genesis01/events",
                blueprint,
                nfs_content::participant_logic::Owner::Scene,
            ) {
                Ok(layout) => prepared = prepared.with_presence(kind, layout)?,
                Err(error) => tracing::warn!(
                    %error,
                    blueprint,
                    "activity presence logic unavailable; runs present no presence logic"
                ),
            }
        }
        Ok(prepared)
    }
    /// Install a presence logic layout (`Presence::InMode` or
    /// `Presence::Cooldown`).
    pub fn with_presence(
        mut self,
        kind: crate::collectibles::Presence,
        layout: nfs_content::participant_logic::Layout,
    ) -> Result<Self, crate::Failure> {
        let codec =
            crate::collectibles::codec(&layout).map_err(|_| crate::Failure::ProfileConfig)?;
        self.presence.insert(kind, (layout, codec));
        Ok(self)
    }
    #[cfg(test)]
    pub fn has_presence(&self, kind: crate::collectibles::Presence) -> bool {
        self.presence.contains_key(&kind)
    }
    /// Create the participant's presence logic of `kind`; None without its
    /// layout or before its scene exists.
    pub fn spawn_presence(
        &self,
        players: &mut nfs_world::replication::players::Players,
        kind: crate::collectibles::Presence,
        participant: u16,
    ) -> Result<Option<nfs_world::replication::Record>, Error> {
        let Some((layout, codec)) = self.presence.get(&kind) else {
            return Ok(None);
        };
        crate::collectibles::spawn_logic(players, layout, codec, 1, participant, |_| None)
    }
    pub fn new(content: nfs_content::events::activities::Content) -> Result<Self, crate::Failure> {
        content
            .validate()
            .map_err(|_| crate::Failure::ProfileConfig)?;
        Ok(Self {
            content,
            drift: None,
            cinematic: None,
            modes: None,
            presence: BTreeMap::new(),
        })
    }
    pub fn with_cinematic(
        mut self,
        rules: nfs_content::events::activities::CinematicRules,
    ) -> Self {
        self.cinematic = Some(rules);
        self
    }
    pub fn cinematic(&self) -> Option<nfs_content::events::activities::CinematicRules> {
        self.cinematic
    }
    pub fn with_modes(mut self, modes: replication::Modes) -> Self {
        self.modes = Some(std::sync::Arc::new(modes));
        self
    }
    pub fn modes(&self) -> Option<&replication::Modes> {
        self.modes.as_deref()
    }
    pub fn drift_score(&self) -> Option<&nfs_content::events::activities::DriftScore> {
        self.drift.as_deref()
    }
    /// Refuse an activity whose launch or gate volume is not one the host
    /// assigns: its crossings would never arrive. Launch volumes
    /// (`speedrunprefab`, `driftcornerprefab`) are activity memberships;
    /// notification areas (`activitynotificationarea`: drift-corner gates
    /// and speed-run notification areas) are spot memberships
    /// (`prologue::volumes`), so `gates` is the spot set.
    pub fn check_volumes(
        &self,
        launches: &BTreeSet<Endpoint>,
        gates: &BTreeSet<Endpoint>,
    ) -> Result<(), crate::Failure> {
        let assigned = self.content.activities.iter().all(|a| {
            launches.contains(&a.volume) && a.notification_volumes().all(|v| gates.contains(&v))
        });
        if assigned {
            Ok(())
        } else {
            Err(crate::Failure::ProfileConfig)
        }
    }
    pub fn activities(&self) -> &[Activity] {
        &self.content.activities
    }
    /// Each drift corner's speed wall with its authored event REP, the REP
    /// its wall row records (E1288: REP 500 on all 1,447 official rows).
    pub fn corner_walls(&self) -> BTreeMap<u32, i32> {
        self.content
            .activities
            .iter()
            .filter(|a| a.family == Family::DriftCorner)
            .map(|a| (nfs_content::events::record_id(&a.event), a.event_rep))
            .collect()
    }
    /// A speed run records a Time-and-REP wall row and a drift corner a
    /// Score-and-REP one; refuse activities whose installed wall category
    /// authors another stat set (E1288: speed runs 1516539217-25 carry REP
    /// and Time, the captured drift corners 1093714992-1093715005 REP and
    /// Score).
    fn check_walls(
        &self,
        index: &mut nfs_content::assets::AssetIndex,
    ) -> Result<(), crate::Failure> {
        use nfs_services::speedwall::Layout;
        let refuse = |activity: &str, reason: String| {
            tracing::error!(
                activity,
                producer = "activity content",
                reason,
                "activity speed wall refused"
            );
            crate::Failure::ProfileConfig
        };
        let stats = index
            .speed_wall_stats()
            .map_err(|error| refuse("all", error.to_string()))?;
        for activity in &self.content.activities {
            let category = index
                .speed_wall_category(&activity.event)
                .map_err(|error| refuse(&activity.id, error.to_string()))?;
            let expected = match activity.family {
                Family::SpeedRun => Layout::TimeRep,
                Family::DriftCorner => Layout::ScoreRep,
            };
            let layout = stats.get(&category).and_then(|s| Layout::from_stats(s));
            if layout != Some(expected) {
                return Err(refuse(
                    &activity.id,
                    format!("{category} authors {layout:?}, the record is {expected:?}"),
                ));
            }
        }
        Ok(())
    }
    pub fn activity(&self, key: u32) -> Option<&Activity> {
        self.content.activity(key)
    }
    pub fn knows(&self, key: u32) -> bool {
        self.activity(key).is_some()
    }
    pub fn speed_run_rules(&self) -> Option<SpeedRunRules> {
        self.content.speed_run
    }
    pub fn drift_corner_rules(&self) -> Option<DriftCornerRules> {
        self.content.drift_corner
    }
    /// The activity whose launch volume, gate or checkpoint is `endpoint`.
    pub fn at_volume(&self, endpoint: Endpoint) -> Option<&Activity> {
        self.content.at_volume(endpoint)
    }
    pub fn gate_at(&self, endpoint: Endpoint) -> Option<(&Activity, usize)> {
        self.content.activities.iter().find_map(|a| {
            a.gates
                .iter()
                .position(|g| g.volume == endpoint)
                .map(|i| (a, i))
        })
    }
    pub fn checkpoint_at(&self, endpoint: Endpoint) -> Option<(&Activity, usize)> {
        self.content.activities.iter().find_map(|a| {
            a.checkpoints
                .iter()
                .position(|&c| c == endpoint)
                .map(|i| (a, i))
        })
    }

    fn endpoint(
        world: &World,
        endpoint: Endpoint,
    ) -> Result<Option<participants::Endpoint>, Error> {
        let Some(scene) = world.scene(endpoint.scene_key) else {
            return Ok(None);
        };
        let Some(Initial::SubLevel { fields, .. }) = world.get(scene).map(|o| &o.initial) else {
            return Err(Error::TypeMismatch);
        };
        let rpc = fields
            .get(endpoint.serializer)
            .and_then(nfs_world::replication::sublevel::Initial::rpc)
            .ok_or(Error::TypeMismatch)?;
        Ok(Some(participants::Endpoint {
            scene,
            selector: rpc.selector,
            serial: rpc.serial,
        }))
    }

    /// The calls that bring the client to `completed`: each completed
    /// activity's "collected" notification once (false again if a sent one
    /// is no longer stored), then each family counter whose value changed,
    /// the first time always (official startup: SpeedRuns s1 and DriftCorners
    /// s1 a37 Word 0 on a fresh account, E1026 career start). Endpoints whose
    /// scene does not exist yet wait for a later pass.
    pub fn update(
        &self,
        world: &World,
        completed: &BTreeSet<u32>,
        sent: &mut Sent,
    ) -> Result<Vec<HostRpc>, Error> {
        let mut out = vec![];
        for activity in &self.content.activities {
            let stored = completed.contains(&activity.key);
            if stored == sent.activities.contains(&activity.key) {
                continue;
            }
            let Some(endpoint) = Self::endpoint(world, activity.collected)? else {
                continue;
            };
            out.push(HostRpc::ModeNotification(
                nfs_world::garage::presence::Notification {
                    endpoint,
                    enabled: stored,
                },
            ));
            if stored {
                sent.activities.insert(activity.key);
            } else {
                sent.activities.remove(&activity.key);
            }
        }
        for counter in &self.content.counters {
            let value = self
                .content
                .activities
                .iter()
                .filter(|a| a.family == counter.family && completed.contains(&a.key))
                .count() as u32;
            if sent.counters.get(&counter.family) == Some(&value) {
                continue;
            }
            let Some(endpoint) = Self::endpoint(world, counter.endpoint)? else {
                continue;
            };
            out.push(HostRpc::GameMode(crate::event_logic::call(
                world,
                endpoint.scene,
                endpoint.selector,
                0,
                None,
                Arguments::Word(value),
            )?));
            sent.counters.insert(counter.family, value);
        }
        Ok(out)
    }

    /// The calls that enable (method 0) or disable (method 1) a speed run's
    /// route checkpoints, as an owned race does for its route (E994).
    pub fn checkpoint_calls(
        &self,
        world: &World,
        key: u32,
        method: u32,
    ) -> Result<Vec<HostRpc>, Error> {
        let activity = self.activity(key).ok_or(Error::UnknownObject)?;
        let mut out = vec![];
        for &checkpoint in &activity.checkpoints {
            let (scene, selector) = world
                .scene_endpoint(checkpoint.scene_key, checkpoint.serializer)
                .ok_or(Error::UnknownObject)?;
            out.push(HostRpc::GameMode(crate::event_logic::call(
                world,
                scene,
                selector,
                method,
                None,
                Arguments::None,
            )?));
        }
        Ok(out)
    }
}

/// What this connection's client was told.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Sent {
    pub activities: BTreeSet<u32>,
    pub counters: BTreeMap<Family, u32>,
}

/// The participant's car as the launch, speed and stop rules read it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub forward: [f32; 3],
    pub velocity: [f32; 3],
    /// The vehicle physics `IsCrashed` flag.
    pub crashed: bool,
}
impl Sample {
    pub fn from_vehicle(vehicle: &nfs_world::scoring::interpreter::Vehicle) -> Self {
        Self {
            forward: vehicle.transform[2],
            velocity: vehicle.velocity,
            crashed: vehicle.state_3c230e35.unwrap_or(false),
        }
    }
    fn speed_squared(&self) -> f32 {
        dot(self.velocity, self.velocity)
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn normalized(v: [f32; 3]) -> Option<[f32; 3]> {
    let length = dot(v, v).sqrt();
    (length.is_finite() && length > 0.).then(|| v.map(|c| c / length))
}
/// The launch and notification logics' facing test: the dot of the
/// normalized forwards against cos(angle·π/180), GREATER_EQUAL. Their Math
/// programs call the native `cos`, which is MSVCR120 `cosf`.
pub fn facing(reference: [f32; 3], forward: [f32; 3], degrees: f32) -> bool {
    let (Some(a), Some(b)) = (normalized(reference), normalized(forward)) else {
        return false;
    };
    dot(a, b) >= nfs_world::crt_math::cosf(degrees * std::f32::consts::PI / 180.)
}

/// Why a run was disqualified.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reason {
    /// The minimum speed was not reached within the reach time.
    TooSlowToStart,
    /// The car stayed below the minimum speed for the allowed time.
    BelowMinimumSpeed,
    /// A solid-world collision (the collision query's report).
    Collision,
    /// The car stopped in a drift corner.
    Stopped,
}

/// A run's reported result: what persistence records.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Record {
    SpeedRun { time_ms: u32 },
    DriftCorner { score: i32 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    /// The speed-run launch logic's wrong-direction flag changed.
    WrongDirection {
        key: u32,
        on: bool,
    },
    /// The launcher started the game mode for the participant.
    Launched {
        key: u32,
    },
    /// A speed run's main state began: its route's checkpoints enable.
    Started {
        key: u32,
    },
    Checkpoint {
        key: u32,
        passed: usize,
        /// The crossing's time since the main state's init, in ms
        /// (truncated like the run's time).
        time_ms: u32,
    },
    /// The main state ended into the outro.
    Finished {
        key: u32,
        record: Record,
    },
    Disqualified {
        key: u32,
        reason: Reason,
    },
    /// The outro passed its target: the result is reported.
    Completed {
        key: u32,
        record: Record,
    },
    /// The outro ended below its target: no result.
    Missed {
        key: u32,
    },
    /// The final state: the game mode ended for the participant.
    Ended {
        key: u32,
    },
}

/// The account's state the targets read at the main state's start: whether
/// the activity is collected and its own speed-wall best (time in ms for a
/// speed run, the score for a drift corner).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Standing {
    pub collected: bool,
    pub best: Option<i64>,
}

/// The drift score core's values for the participant this tick.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Drift {
    /// The running, unbanked chain.
    pub chain: i32,
    /// The banked total (the main state's banked-score property).
    pub banked: i32,
}

/// One participant's inputs for a tick.
#[derive(Clone, Copy)]
pub struct Tick<'a> {
    pub now: f64,
    /// `now` as the caller's clock counts it, when that clock counts whole
    /// milliseconds (the world loop's does: its `now` is that count over
    /// 1000). A speed run's time is then the difference of two counts
    /// (`lifetime_ms`).
    pub now_ms: Option<u64>,
    pub sample: Option<Sample>,
    /// In a blocking game mode (the Activities gate's set).
    pub blocked: bool,
    /// Launch volumes the participant is inside (client crossings on its
    /// published memberships).
    pub inside: &'a dyn Fn(Endpoint) -> bool,
    pub standing: &'a dyn Fn(u32) -> Standing,
    /// The drift core's values while a drift corner runs.
    pub drift: Option<Drift>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Clock {
    remaining: f64,
    /// A crash stopped the stopwatch until this time.
    resume: Option<f64>,
}
impl Clock {
    fn new(seconds: f32) -> Self {
        Self {
            remaining: f64::from(seconds),
            resume: None,
        }
    }
    /// Advance by the tick ending at `now`; true when the stopwatch fired.
    fn step(&mut self, now: f64, elapsed: f64, crash: bool, pause: f32) -> bool {
        if crash {
            self.resume = Some(now + f64::from(pause));
            return false;
        }
        let counted = match self.resume {
            Some(resume) if now < resume => 0.,
            Some(resume) => {
                self.resume = None;
                (now - resume).min(elapsed)
            }
            None => elapsed,
        };
        self.remaining -= counted;
        self.remaining <= 0.
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// A drift corner's launch delay.
    Launching {
        at: f64,
    },
    Countdown {
        until: f64,
        /// `until` on the caller's millisecond clock (`Tick::now_ms`), when
        /// the launch tick carried one and the countdown is whole
        /// milliseconds.
        until_ms: Option<u64>,
    },
    SpeedRun {
        since: f64,
        /// The main state's init on the caller's millisecond clock.
        since_ms: Option<u64>,
        standing: Standing,
        reached: bool,
        below: Option<f64>,
        next: usize,
        /// The last checkpoint's crossing time: the finish is queued and
        /// the main state ends `FINISH_HOLD_S` after it.
        finishing: Option<f64>,
    },
    DriftCorner {
        since: f64,
        standing: Standing,
    },
    Outro {
        clock: Clock,
        record: Record,
        standing: Standing,
    },
    Disqualified {
        clock: Clock,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    key: u32,
    phase: Phase,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Participant {
    run: Option<Run>,
    /// Activities launched since the participant last left their volume.
    done: BTreeSet<u32>,
    /// Speed runs whose wrong-direction flag is on.
    wrong: BTreeSet<u32>,
    /// Drift-corner gate sets the participant is in: (corner, gate).
    gates: BTreeSet<(u32, usize)>,
    /// When the participant left a corner's last gate set.
    left: BTreeMap<u32, f64>,
    /// Speed runs whose launch set the participant is in (inside the start
    /// box, not blocked, not done), since when: the replicated launch logic
    /// exists from then, and its check runs only after it.
    launch_since: BTreeMap<u32, f64>,
    /// Speed runs whose notification area the participant is inside while
    /// running nothing, with the area's facing flag.
    notified: BTreeMap<u32, bool>,
    last: Option<f64>,
    crashed: bool,
}
impl Participant {
    fn armed(&self, key: u32, now: f64, armed_seconds: f32) -> bool {
        self.gates
            .range((key, 0)..=(key, usize::MAX))
            .next()
            .is_some()
            || self
                .left
                .get(&key)
                .is_some_and(|&left| now - left < f64::from(armed_seconds))
    }
}

/// The owned activity state of this connection's participants.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Runs {
    participants: BTreeMap<u16, Participant>,
}

impl Runs {
    fn participant(&mut self, participant: u16) -> Result<&mut Participant, Error> {
        if !self.participants.contains_key(&participant)
            && self.participants.len() >= MAX_PARTICIPANTS
        {
            return Err(Error::Bound);
        }
        Ok(self.participants.entry(participant).or_default())
    }
    /// Whether `participant` is in a drift corner's main state (its drift
    /// core runs).
    pub fn drifting(&self, participant: u16) -> bool {
        self.participants
            .get(&participant)
            .and_then(|p| p.run)
            .is_some_and(|r| matches!(r.phase, Phase::DriftCorner { .. }))
    }
    /// The participant's run as its replicated state logics present it.
    pub fn view(&self, content: &Content, participant: u16) -> Option<View> {
        let run = self.participants.get(&participant)?.run?;
        let key = run.key;
        Some(match run.phase {
            Phase::Launching { .. } => View::Launching { key },
            Phase::Countdown { .. } => View::Countdown { key },
            Phase::SpeedRun {
                since, standing, ..
            }
            | Phase::DriftCorner { since, standing } => View::Main {
                key,
                since,
                standing,
            },
            Phase::Outro {
                record, standing, ..
            } => View::Outro {
                key,
                record,
                standing,
                passed: passes(content.activity(key)?, record, standing),
            },
            Phase::Disqualified { .. } => View::Disqualified { key },
        })
    }
    /// The participant's membership of an activity instance's sets: the
    /// done set (launched since it last left the volume), a gate set of a
    /// drift corner, and the corner's armed set (a gate set, or left the
    /// last one within the armed time).
    pub fn sets(&self, content: &Content, participant: u16, key: u32, now: f64) -> Sets {
        let Some(state) = self.participants.get(&participant) else {
            return Sets::default();
        };
        let armed_seconds = content.drift_corner_rules().map_or(0., |r| r.armed_seconds);
        let is_corner = content
            .activity(key)
            .is_some_and(|a| a.family == Family::DriftCorner);
        Sets {
            done: state.done.contains(&key),
            gated: is_corner
                && state
                    .gates
                    .range((key, 0)..=(key, usize::MAX))
                    .next()
                    .is_some(),
            armed: is_corner && state.armed(key, now, armed_seconds),
        }
    }
    /// End the participant's run without a result, the way the mode's
    /// DNF and DNF-triggered transitions lead to its final state (a leave
    /// or restart choice, or the DNF time-out). The activity it ran.
    pub fn abort(&mut self, participant: u16) -> Option<u32> {
        self.participants
            .get_mut(&participant)?
            .run
            .take()
            .map(|r| r.key)
    }
    /// Whether the participant is in the set of `key`'s gate `gate` (inside
    /// it and facing it): its notification logic's flag.
    pub fn in_gate(&self, participant: u16, key: u32, gate: usize) -> bool {
        self.participants
            .get(&participant)
            .is_some_and(|p| p.gates.contains(&(key, gate)))
    }
    /// The flag of the speed run `key`'s notification logic for the
    /// participant: None while it is outside the area (or runs an
    /// activity), else whether its car faces the area's direction.
    pub fn notification_facing(&self, participant: u16, key: u32) -> Option<bool> {
        self.participants
            .get(&participant)?
            .notified
            .get(&key)
            .copied()
    }
    /// Whether the speed run's wrong-direction flag is on for `key`.
    pub fn wrong_direction(&self, participant: u16, key: u32) -> bool {
        self.participants
            .get(&participant)
            .is_some_and(|p| p.wrong.contains(&key))
    }
    /// The activity `participant` runs, if any.
    pub fn running(&self, participant: u16) -> Option<u32> {
        self.participants
            .get(&participant)
            .and_then(|p| p.run)
            .filter(|r| !matches!(r.phase, Phase::Launching { .. }))
            .map(|r| r.key)
    }
    pub fn is_empty(&self) -> bool {
        self.participants.is_empty()
    }
    /// Drop the state of participants that no longer exist.
    pub fn retain(&mut self, mut alive: impl FnMut(u16) -> bool) {
        self.participants.retain(|&p, _| alive(p));
    }

    /// A crossing report on an activity volume: a launch volume's exit
    /// empties the done set; a drift-corner gate's entry joins the gate's
    /// set when the car faces the gate direction, its exit leaves it.
    pub fn crossing(
        &mut self,
        content: &Content,
        participant: u16,
        volume: Endpoint,
        inside: bool,
        now: f64,
        sample: Option<Sample>,
    ) -> Result<Vec<Event>, Error> {
        let mut out = vec![];
        if let Some(activity) = content.at_volume(volume) {
            let key = activity.key;
            let state = self.participant(participant)?;
            if !inside {
                state.done.remove(&key);
                state.launch_since.remove(&key);
                if activity.family == Family::SpeedRun && state.wrong.remove(&key) {
                    out.push(Event::WrongDirection { key, on: false });
                }
            }
        }
        if let Some((activity, gate)) = content.gate_at(volume) {
            let key = activity.key;
            let definition = &activity.gates[gate];
            let state = self.participant(participant)?;
            if inside {
                if sample.is_some_and(|s| {
                    facing(
                        definition.direction[2],
                        s.forward,
                        definition.facing_degrees,
                    )
                }) {
                    state.gates.insert((key, gate));
                    state.left.remove(&key);
                }
            } else if state.gates.remove(&(key, gate))
                && state
                    .gates
                    .range((key, 0)..=(key, usize::MAX))
                    .next()
                    .is_none()
            {
                state.left.insert(key, now);
            }
        }
        Ok(out)
    }

    /// A crossing report on a checkpoint: the speed run's next checkpoint
    /// advances it; the last one queues the finish at its crossing time
    /// (`seconds`, on the replication clock), and the main state ends at
    /// the first tick `FINISH_HOLD_S` after it (`advance`). A repeated or
    /// late report of the last checkpoint finds the route done. Every
    /// official crossing lies before its processing (E1285 SR-a..d), so a
    /// crossing time ahead of the processing time `now` (a client clock
    /// offset or a malformed report) anchors the hold at `now`, with a WARN:
    /// the main state then ends at most `FINISH_HOLD_S` after the report.
    /// The progress call keeps the reported time.
    pub fn checkpoint(
        &mut self,
        content: &Content,
        participant: u16,
        checkpoint: Endpoint,
        seconds: f64,
        now: f64,
    ) -> Result<Vec<Event>, Error> {
        let Some((activity, index)) = content.checkpoint_at(checkpoint) else {
            return Ok(vec![]);
        };
        let Some(state) = self.participants.get_mut(&participant) else {
            return Ok(vec![]);
        };
        let Some(run) = state.run.as_mut().filter(|r| r.key == activity.key) else {
            return Ok(vec![]);
        };
        let Phase::SpeedRun {
            since,
            next,
            finishing,
            ..
        } = &mut run.phase
        else {
            return Ok(vec![]);
        };
        if *next != index || finishing.is_some() {
            return Ok(vec![]);
        }
        *next += 1;
        // The progress call's time: seconds since the main state's init,
        // times 1000.
        let time_ms = ((seconds - *since).max(0.) * 1000.).min(f64::from(u32::MAX)) as u32;
        if *next == activity.checkpoints.len() {
            if seconds > now {
                tracing::warn!(
                    producer = "speed-run finish",
                    reason = "crossing time ahead of its processing",
                    participant,
                    crossing = seconds,
                    now,
                    "finish hold anchored at the processing time"
                );
            }
            *finishing = Some(seconds.min(now));
        }
        Ok(vec![Event::Checkpoint {
            key: run.key,
            passed: *next,
            time_ms,
        }])
    }

    /// The collision query's report for the participant's running main
    /// state (no host source is wired: the query belongs to the replicated
    /// main-state logic). Any report disqualifies, whatever the firing
    /// evaluator's weight (official: 50 on a speed run, 1 on a drift
    /// corner; the main state's transition 36 takes any), including during
    /// a speed run's finish hold: the main state is still live and the
    /// FinishLine transition then skips a participant no longer in it
    /// (0x14402ab60). A report the tick that ends the hold already finds
    /// the outro (E1285 SR-a: 505 ms after the crossing, passed).
    pub fn collision(&mut self, content: &Content, participant: u16) -> Vec<Event> {
        let Some(run) = self
            .participants
            .get_mut(&participant)
            .and_then(|p| p.run.as_mut())
        else {
            return vec![];
        };
        if !matches!(
            run.phase,
            Phase::SpeedRun { .. } | Phase::DriftCorner { .. }
        ) {
            return vec![];
        }
        disqualify(content, run, Reason::Collision)
    }

    /// Advance one participant by one tick.
    pub fn tick(
        &mut self,
        content: &Content,
        participant: u16,
        tick: Tick<'_>,
    ) -> Result<Vec<Event>, Error> {
        if !tick.now.is_finite() {
            return Err(Error::Shape);
        }
        let state = self.participant(participant)?;
        let elapsed = state
            .last
            .map_or(0., |last| (tick.now - last).clamp(0., MAX_STEP_SECONDS));
        state.last = Some(tick.now);
        let crashed = tick.sample.is_some_and(|s| s.crashed);
        let crash = crashed && !state.crashed;
        state.crashed = crashed;
        // Drift-corner arming times out.
        if let Some(rules) = content.drift_corner_rules() {
            let now = tick.now;
            state
                .left
                .retain(|_, &mut left| now - left < f64::from(rules.armed_seconds));
        }
        let mut out = vec![];
        if state.run.is_none() {
            // A gate's set is fed by its notification logic, which a blocked
            // participant never has (`activity_modes`: no notification logic
            // while blocked); so a gate crossed in an owned event arms nothing
            // (official mro 2961.420: P's report of a d5_driftcorners gate
            // inside its time trial got no answer).
            if !tick.blocked {
                refresh_gates(content, state, &tick);
            }
            refresh_notifications(content, state, &tick);
        } else {
            state.launch_since.clear();
            state.notified.clear();
        }
        match state.run {
            None => launch(content, state, &tick, &mut out),
            Some(mut run) => {
                advance(content, &mut run, &tick, elapsed, crash, &mut out)?;
                // The drift corner's main state adds the participant to the
                // done set at its init (`driftcornermainstateplb` accessor 49).
                if out.contains(&Event::Launched { key: run.key }) {
                    state.done.insert(run.key);
                }
                state.run = (!out.iter().any(|e| matches!(e, Event::Ended { .. }))).then_some(run);
            }
        }
        Ok(out)
    }
}

/// The drift-corner gates' facing test runs for as long as the participant
/// is inside a gate (`activitynotificationplb`: the CompareFloat of the
/// forward against the area's direction feeds GREATER_EQUAL into the add
/// and LESS into the removal of the area's set; E1285 DC-e joined the set
/// 2.5 s after entering, without a new entry). Leaving the gate volume is
/// the crossing's.
fn refresh_gates(content: &Content, state: &mut Participant, tick: &Tick<'_>) {
    let Some(sample) = tick.sample else {
        return;
    };
    for activity in content.activities() {
        let key = activity.key;
        for (index, gate) in activity.gates.iter().enumerate() {
            if !(tick.inside)(gate.volume) {
                continue;
            }
            if facing(gate.direction[2], sample.forward, gate.facing_degrees) {
                state.gates.insert((key, index));
                state.left.remove(&key);
            } else if state.gates.remove(&(key, index))
                && state
                    .gates
                    .range((key, 0)..=(key, usize::MAX))
                    .next()
                    .is_none()
            {
                state.left.insert(key, tick.now);
            }
        }
    }
}

/// The speed runs' notification flags (`activitynotificationplb` of the
/// speed run's notification area): for as long as the participant is inside
/// the area, the facing test of its car's orientation forward against the
/// area's `StartAreaDirection` forward (E1285: 7 of 7 creations and 6 of 6
/// updates follow the orientation, not the velocity). Inside is the client's
/// crossing report on the area's volume filter, never a test of the car's
/// centre (official deletions lag the centre's exit by up to 920 ms: the
/// body's overlap). Without a sample the flag keeps its last value (false
/// when new). It launches nothing.
fn refresh_notifications(content: &Content, state: &mut Participant, tick: &Tick<'_>) {
    for activity in content.activities() {
        let Some(area) = &activity.notification else {
            continue;
        };
        if !(tick.inside)(area.volume) {
            state.notified.remove(&activity.key);
            continue;
        }
        let flag = state.notified.entry(activity.key).or_insert(false);
        if let Some(sample) = tick.sample {
            *flag = facing(area.direction[2], sample.forward, area.facing_degrees);
        }
    }
}

fn launch(content: &Content, state: &mut Participant, tick: &Tick<'_>, out: &mut Vec<Event>) {
    // The speed runs' launch sets this tick; leaving one restarts its wait.
    state.launch_since.retain(|key, _| {
        content.activity(*key).is_some_and(|a| {
            a.family == Family::SpeedRun
                && (tick.inside)(a.volume)
                && !tick.blocked
                && !state.done.contains(key)
        })
    });
    for activity in content.activities() {
        let key = activity.key;
        if !(tick.inside)(activity.volume) {
            continue;
        }
        match activity.family {
            Family::SpeedRun => {
                let (Some(rules), Some(start), Some(sample)) =
                    (content.speed_run_rules(), activity.start, tick.sample)
                else {
                    continue;
                };
                if tick.blocked || state.done.contains(&key) {
                    continue;
                }
                // The launch logic is spawned for the launch set's members
                // and checks on its own repeating delay: never in the tick
                // the participant joins the set (E1285: each speed run's
                // launch logic existed 297–1,507 ms before its launch).
                let since = *state.launch_since.entry(key).or_insert(tick.now);
                let checked = tick.now - since >= f64::from(rules.check_seconds);
                let stopped = rules.stopped_speed_squared > sample.speed_squared();
                let facing = facing(
                    start[2],
                    sample.forward,
                    activity.facing_degrees.unwrap_or(0.),
                );
                let wrong = stopped && !facing;
                if wrong != state.wrong.contains(&key) {
                    if wrong {
                        state.wrong.insert(key);
                    } else {
                        state.wrong.remove(&key);
                    }
                    out.push(Event::WrongDirection { key, on: wrong });
                }
                if stopped && facing && checked {
                    state.launch_since.remove(&key);
                    if state.wrong.remove(&key) {
                        out.push(Event::WrongDirection { key, on: false });
                    }
                    state.done.insert(key);
                    state.run = Some(Run {
                        key,
                        phase: Phase::Countdown {
                            until: tick.now + f64::from(rules.countdown_seconds),
                            until_ms: tick
                                .now_ms
                                .zip(whole_ms(rules.countdown_seconds))
                                .and_then(|(now, countdown)| now.checked_add(countdown)),
                        },
                    });
                    out.push(Event::Launched { key });
                    return;
                }
            }
            Family::DriftCorner => {
                let Some(rules) = content.drift_corner_rules() else {
                    continue;
                };
                if tick.blocked
                    || state.done.contains(&key)
                    || !state.armed(key, tick.now, rules.armed_seconds)
                {
                    continue;
                }
                state.run = Some(Run {
                    key,
                    phase: Phase::Launching {
                        at: tick.now + f64::from(rules.launch_seconds),
                    },
                });
                return;
            }
        }
    }
}

fn disqualify(content: &Content, run: &mut Run, reason: Reason) -> Vec<Event> {
    let seconds = ending(content, run.key).map_or(0., |e| e.disqualified_seconds);
    run.phase = Phase::Disqualified {
        clock: Clock::new(seconds),
    };
    vec![Event::Disqualified {
        key: run.key,
        reason,
    }]
}

fn ending(content: &Content, key: u32) -> Option<Ending> {
    match content.activity(key)?.family {
        Family::SpeedRun => content.speed_run_rules().map(|r| r.ending),
        Family::DriftCorner => content.drift_corner_rules().map(|r| r.ending),
    }
}

/// A run's target as the main state computes it at its init.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// Math 32 (seconds: the authored time while uncollected, else the wall
    /// best, else -1) and Math 31 (`intf` of the seconds times 1000, the
    /// main state's target property in ms).
    SpeedRun { seconds: f32, ms: i32 },
    /// Math 41: the authored score while uncollected, else the wall best,
    /// else -1.
    DriftCorner { score: i32 },
}
pub fn target(activity: &Activity, standing: Standing) -> Target {
    match activity.family {
        Family::SpeedRun => {
            let seconds = match (standing.collected, standing.best) {
                (false, _) => activity.target_seconds.unwrap_or(0.),
                (true, Some(best)) => (best as f32).clamp(0., WALL_CLAMP) / 1000.,
                (true, None) => -1.,
            };
            Target::SpeedRun {
                seconds,
                ms: (seconds * 1000.) as i32,
            }
        }
        Family::DriftCorner => Target::DriftCorner {
            score: match (standing.collected, standing.best) {
                (false, _) => activity.target_score.unwrap_or(i32::MAX),
                // `intf` of the wall's float value.
                (true, Some(best)) => i32::try_from(best).unwrap_or(i32::MAX),
                (true, None) => -1,
            },
        },
    }
}

/// The outro's rule: CompareInt 28 (speed runs, LESS_EQUAL: time against
/// the target in ms) and CompareInt 27 (drift corners, GREATER_EQUAL: the
/// banked score against the target).
pub fn passes(activity: &Activity, record: Record, standing: Standing) -> bool {
    match (record, target(activity, standing)) {
        (Record::SpeedRun { time_ms }, Target::SpeedRun { ms, .. }) => {
            i64::from(time_ms) <= i64::from(ms)
        }
        (Record::DriftCorner { score }, Target::DriftCorner { score: target }) => score >= target,
        _ => false,
    }
}

/// The outro's best compare (speed runs: CompareFloat 26 LESS on the time,
/// drift corners: CompareInt 25 GREATER on the banked score), run only after
/// the passing compare, against the participant's own wall row (the main
/// state's `ServerSpeedWallOutput`; E1285: 7 of 7 passes match the own row,
/// a friend's better row is not compared). Without an own row the wall
/// output writes 0.0 and still fires its arrival (handler 0x144622ee0), so
/// a speed run's time is never below it and a drift corner's score beats it
/// when above zero.
pub fn new_best(record: Record, best: Option<i64>, passed: bool) -> bool {
    passed
        && match (record, best) {
            (Record::SpeedRun { time_ms }, Some(best)) => i64::from(time_ms) < best,
            (Record::SpeedRun { .. }, None) => false,
            (Record::DriftCorner { score }, Some(best)) => i64::from(score) > best,
            (Record::DriftCorner { score }, None) => score > 0,
        }
}

/// A participant's membership of one activity instance's sets.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Sets {
    pub done: bool,
    pub gated: bool,
    pub armed: bool,
}

/// What the replicated state logics present of a participant's run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    /// A drift corner's launch delay: no game mode yet.
    Launching {
        key: u32,
    },
    Countdown {
        key: u32,
    },
    /// The main state, since its init on the replication clock.
    Main {
        key: u32,
        since: f64,
        standing: Standing,
    },
    Outro {
        key: u32,
        record: Record,
        standing: Standing,
        passed: bool,
    },
    Disqualified {
        key: u32,
    },
}

/// A duration in whole milliseconds, when it is one.
fn whole_ms(seconds: f32) -> Option<u64> {
    let ms = f64::from(seconds) * 1000.;
    (ms >= 0. && ms.fract() == 0. && ms <= f64::from(u32::MAX)).then_some(ms as u64)
}

/// A speed run's time: the main state's lifetime at the tick that ends it,
/// in ms. On a millisecond clock it is the difference of the two counts.
/// The seconds of such a clock are quotients (count / 1000) that a double
/// holds only rounded, so the difference of two of them times 1000 falls
/// either side of the whole number with the clock's reading: the same
/// 20,550 ms course read 20,549 at one reading and 20,550 at another 50 ms
/// later, and an equal repeat missed the own best by that 1 ms (story case
/// won-speed-run-repeat, 8 December 2026). Without a count (a clock in
/// seconds only) the time is `intf` of the seconds times 1000.
fn lifetime_ms(since: f64, since_ms: Option<u64>, tick: &Tick<'_>) -> u32 {
    match (since_ms, tick.now_ms) {
        (Some(since), Some(now)) => u32::try_from(now.saturating_sub(since)).unwrap_or(u32::MAX),
        _ => ((tick.now - since).max(0.) * 1000.).min(f64::from(u32::MAX)) as u32,
    }
}

fn advance(
    content: &Content,
    run: &mut Run,
    tick: &Tick<'_>,
    elapsed: f64,
    crash: bool,
    out: &mut Vec<Event>,
) -> Result<(), Error> {
    let activity = content.activity(run.key).ok_or(Error::UnknownObject)?;
    let key = run.key;
    let mut reason = None;
    match run.phase {
        Phase::Launching { at } => {
            if tick.now >= at {
                run.phase = Phase::DriftCorner {
                    since: tick.now,
                    standing: (tick.standing)(key),
                };
                out.push(Event::Launched { key });
            }
        }
        Phase::Countdown { until, until_ms } => {
            if tick.now >= until {
                run.phase = Phase::SpeedRun {
                    since: until,
                    since_ms: until_ms,
                    standing: (tick.standing)(key),
                    reached: false,
                    below: None,
                    next: 0,
                    finishing: None,
                };
                out.push(Event::Started { key });
            }
        }
        Phase::SpeedRun {
            since,
            since_ms,
            standing,
            reached,
            below,
            next,
            finishing,
        } => {
            let rules = content.speed_run_rules().ok_or(Error::Shape)?;
            // The queued finish leaves the main state once the hold has
            // passed since the crossing; its lifetime is the run's time.
            if finishing.is_some_and(|at| tick.now >= at + FINISH_HOLD_S) {
                let time_ms = lifetime_ms(since, since_ms, tick);
                let record = Record::SpeedRun { time_ms };
                run.phase = Phase::Outro {
                    clock: Clock::new(rules.outro_seconds),
                    record,
                    standing,
                };
                out.push(Event::Finished { key, record });
                return Ok(());
            }
            let Some(sample) = tick.sample else {
                return Ok(());
            };
            let fast = sample.speed_squared().sqrt() >= rules.minimum_speed;
            let (mut reached, mut below) = (reached, below);
            if !reached {
                if fast {
                    reached = true;
                } else if tick.now - since >= f64::from(rules.reach_seconds) {
                    reason = Some(Reason::TooSlowToStart);
                }
            } else if fast {
                below = None;
            } else {
                let start = *below.get_or_insert(tick.now);
                if tick.now - start >= f64::from(rules.below_seconds) {
                    reason = Some(Reason::BelowMinimumSpeed);
                }
            }
            run.phase = Phase::SpeedRun {
                since,
                since_ms,
                standing,
                reached,
                below,
                next,
                finishing,
            };
        }
        Phase::DriftCorner { standing, .. } => {
            let rules = content.drift_corner_rules().ok_or(Error::Shape)?;
            let drift = tick.drift.unwrap_or_default();
            if tick
                .sample
                .is_some_and(|s| rules.stopped_speed_squared > s.speed_squared())
            {
                reason = Some(Reason::Stopped);
            } else if drift.banked > 0 || (!(tick.inside)(activity.volume) && drift.chain > 0) {
                // The first banked chain ends the main state; leaving while
                // drifting banks the running chain first.
                let score = if drift.banked > 0 {
                    drift.banked
                } else {
                    drift.banked.saturating_add(drift.chain)
                };
                let record = Record::DriftCorner { score };
                run.phase = Phase::Outro {
                    clock: Clock::new(rules.outro_seconds),
                    record,
                    standing,
                };
                out.push(Event::Finished { key, record });
            } else if !(tick.inside)(activity.volume) {
                out.push(Event::Ended { key });
            }
        }
        Phase::Outro {
            mut clock,
            record,
            standing,
        } => {
            let pause = ending(content, key)
                .ok_or(Error::Shape)?
                .crash_pause_seconds;
            if clock.step(tick.now, elapsed, crash, pause) {
                if passes(activity, record, standing) {
                    out.push(Event::Completed { key, record });
                } else {
                    out.push(Event::Missed { key });
                }
                out.push(Event::Ended { key });
            }
            run.phase = Phase::Outro {
                clock,
                record,
                standing,
            };
        }
        Phase::Disqualified { mut clock } => {
            let pause = ending(content, key)
                .ok_or(Error::Shape)?
                .crash_pause_seconds;
            if clock.step(tick.now, elapsed, crash, pause) {
                out.push(Event::Ended { key });
            }
            run.phase = Phase::Disqualified { clock };
        }
    }
    if let Some(reason) = reason {
        out.extend(disqualify(content, run, reason));
    }
    Ok(())
}

/// Bound on concurrent drift-core sessions.
pub const MAX_DRIFT_SESSIONS: usize = 16;
/// The native fixed tick: tick k at k/30 s on an absolute grid of world
/// time, so ticks do not depend on how often the world loop advances; at
/// most `DRIFT_CATCHUP_TICKS` behind are caught up (the families lane's
/// scoring clock, e7b5502). Here each tick runs the session's queries and
/// its own delay walk: the fallback when the world has no scoring content.
/// With it, the listener registers the session in the world's merged walk
/// with the participant's other scoring sessions (`net::players::scoring`
/// `Hosted`), where a 0.1 s loop fires every second tick when another entry
/// follows it, as on the native host.
const DRIFT_TICKS_PER_SECOND: f64 = 30.;
const DRIFT_CATCHUP_TICKS: u64 = 15;

/// The drift core sessions of participants in a drift corner's main state:
/// each runs the compiled `driftcornermainstateplb` on the participant's
/// own car and reports its running chain (the core's chain output) and its
/// banked total (the banked-score participant property).
#[derive(Default)]
pub struct DriftScorer {
    /// Session, values and the last grid tick run.
    sessions: BTreeMap<u16, (nfs_world::scoring::interpreter::Session, Drift, u64)>,
}
impl std::fmt::Debug for DriftScorer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DriftScorer")
            .field("sessions", &self.sessions.len())
            .finish()
    }
}
impl Clone for DriftScorer {
    fn clone(&self) -> Self {
        Self {
            sessions: self.sessions.clone(),
        }
    }
}
impl DriftScorer {
    /// The core's chain output; a bank is the chain dropping to zero. The
    /// core's bank splitter (`driftscorecorelogicprefab` objects 26, 12, 27,
    /// 28) passes the chain through its gate into the bank accumulator and
    /// resets the chain accumulator in one event, so the dropped chain is
    /// the banked amount. The interpreter's banked property is not read: it
    /// shows a first value before any bank (the accumulator semantics are
    /// open in the families lane). A collision cancel also drops the chain;
    /// its reports come from the replicated main-state logic, which this
    /// host does not run.
    fn apply(
        score: &nfs_content::events::activities::DriftScore,
        drift: &mut Drift,
        output: &nfs_world::scoring::interpreter::Output,
    ) {
        if let Some(chain) = Self::chain(score, [output]) {
            Self::observe(drift, chain);
        }
    }
    /// The chain's last value in one tick's outputs, if it changed. A tick
    /// run as separate passes (the shared walk) reports a value its pass 0
    /// set and its walk reset again; only the tick's final value counts,
    /// as in a tick run as one transaction.
    pub fn chain<'a>(
        score: &nfs_content::events::activities::DriftScore,
        outputs: impl IntoIterator<Item = &'a nfs_world::scoring::interpreter::Output>,
    ) -> Option<i32> {
        use nfs_world::scoring::value::Value;
        outputs
            .into_iter()
            .flat_map(|o| &o.synced)
            .filter(|(node, _)| *node == score.chain)
            .filter_map(|(_, value)| match value {
                Value::Integer(chain) => Some(*chain),
                _ => None,
            })
            .last()
    }
    /// A new chain value: its drop to zero banks the previous chain.
    pub fn observe(drift: &mut Drift, chain: i32) {
        if chain == 0 && drift.chain > 0 {
            drift.banked = drift.banked.saturating_add(drift.chain);
        }
        drift.chain = chain;
    }
    /// Advance the participant's session to `now` on its car. The first
    /// call starts it and runs the grid tick at `now` as well: the main
    /// logic is created with the core's value after its launch-tick update
    /// (E1285: 6 of 7 drift mains created with chain 0, DC-c with 13 while
    /// the car already slid at 18.4°).
    pub fn step(
        &mut self,
        score: &nfs_content::events::activities::DriftScore,
        participant: u16,
        vehicle: Option<nfs_world::scoring::interpreter::Vehicle>,
        now: f64,
    ) -> Result<Drift, Error> {
        use nfs_world::scoring::interpreter::{Inputs, Session};
        let inputs = |now: f64| Inputs {
            participant: u64::from(participant),
            vehicle,
            others: vec![],
            participants: vec![],
            road: None,
            stats: None,
            now,
            time_scale: 1.,
        };
        if !self.sessions.contains_key(&participant) {
            if self.sessions.len() >= MAX_DRIFT_SESSIONS {
                return Err(Error::Bound);
            }
            let mut session =
                Session::new(std::sync::Arc::clone(&score.program)).map_err(|_| Error::Shape)?;
            let mut drift = Drift::default();
            let output = session.start(&inputs(now)).map_err(|_| Error::Shape)?;
            Self::apply(score, &mut drift, &output);
            // The tick loop below runs the launch tick `grid(now)`.
            self.sessions.insert(
                participant,
                (session, drift, Self::grid(now).saturating_sub(1)),
            );
        }
        let (session, drift, last) = self
            .sessions
            .get_mut(&participant)
            .ok_or(Error::UnknownObject)?;
        let target = Self::grid(now);
        let first = (*last + 1).max(target.saturating_sub(DRIFT_CATCHUP_TICKS - 1));
        for tick in first..=target {
            let at = tick as f64 / DRIFT_TICKS_PER_SECOND;
            let output = session
                .tick((1. / DRIFT_TICKS_PER_SECOND) as f32, &inputs(at))
                .map_err(|_| Error::Shape)?;
            Self::apply(score, drift, &output);
        }
        *last = (*last).max(target);
        Ok(*drift)
    }
    /// The grid tick at or before `now` (seconds of world time).
    fn grid(now: f64) -> u64 {
        if now.is_finite() && now > 0. {
            (now * DRIFT_TICKS_PER_SECOND).floor() as u64
        } else {
            0
        }
    }
    /// End the participant's session (its main state ended).
    pub fn stop(&mut self, participant: u16) {
        self.sessions.remove(&participant);
    }
    pub fn retain(&mut self, mut keep: impl FnMut(u16) -> bool) {
        self.sessions.retain(|&p, _| keep(p));
    }
    pub fn len(&self) -> usize {
        self.sessions.len()
    }
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }
}

pub mod replication;

#[cfg(test)]
pub(crate) mod tests;
