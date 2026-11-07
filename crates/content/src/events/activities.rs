// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Installed free-roam activities: every speed-run and drift-corner prefab
//! instance in the startup scenes, with the values the host needs to run it,
//! and the rules the activity game modes author. Execution, persistence and
//! delivery belong to the host.
//!
//! Wiring per instance (installed `speedrunprefab`, `driftcornerprefab`):
//! - the launch volume is the prefab's `VolumeParticipantSetFilter`;
//! - the key string reaches `activitypersistence` field -1774655780 from the
//!   prefab interface 525378295 (a server-realm `StringEntityData`), hashed
//!   like a collectible key (`collectibles::key`; official E306 ACTI PKEY
//!   2856372102 = `DriftCorner_006`);
//! - the "collected" notification is the prefab's one
//!   `BoolPropertyClientNotification` linked (-1768286665) to the
//!   persistence predicate (1603906473);
//! - the launcher is the prefab's `SimpleGameModeLauncher`; its
//!   `EventDetailsChannel` links the instance's `EventDetails` (id and
//!   categories);
//! - speed runs: the start transform is the trigger area's
//!   `StartAreaDirection` feeding interface -488748930, the facing angle the
//!   interface field -251017050, the route the `WaypointListChannel`'s
//!   volume waypoints;
//! - drift corners: the arming gates are the volume filters whose union
//!   feeds the prefab's add-to-set spawner (interface -1594951743); the
//!   target score is interface field -2056697156;
//! - speed runs: the notification area is the one `activitynotificationarea`
//!   instance in the WorldPart that holds the speed run's
//!   `speedruntriggerarea` (each `D?_SpeedRuns` speed run is a schematic
//!   part and a content part; the content part holds the trigger area and
//!   the notification area, whose text fields the sub-level wires from the
//!   same speed run's schematic: 10 of 10 installed speed runs, one area
//!   each, no area left over, E1288). The area is not an input of the
//!   speed run: it only notifies.
use super::*;

pub const SPEED_RUN_PREFAB: &str = "gameplay/activities/speedrunprefab";
pub const DRIFT_CORNER_PREFAB: &str = "gameplay/activities/driftcornerprefab";
const PERSISTENCE: &str = "gameplay/activities/activitypersistence";
pub const SPEED_RUN_MODE: &str = "gameplay/activities/speedrungamemode";
pub const DRIFT_CORNER_MODE: &str = "gameplay/activities/driftcornergamemode";
pub const SPEED_RUN_LAUNCH: &str = "gameplay/activities/speedrunlaunchlogic";
pub const SPEED_RUN_COUNTDOWN: &str = "gameplay/activities/speedruncountdownstateplb";
pub const SPEED_RUN_MAIN: &str = "gameplay/activities/speedrunmainstateplb";
pub const SPEED_RUN_OUTRO: &str = "gameplay/activities/speedrunoutrostateplb";
pub const DRIFT_CORNER_LAUNCH: &str = "gameplay/activities/driftcornerlaunchlogic";
pub const DRIFT_CORNER_TIMEOUT: &str =
    "gameplay/activities/removeparticipantfromsetaftertimeoutlogic";
pub const DRIFT_CORNER_MAIN: &str = "gameplay/activities/driftcornermainstateplb";
pub const DRIFT_CORNER_OUTRO: &str = "gameplay/activities/driftcorneroutrostateplb";
pub const DISQUALIFIED: &str = "gameplay/activities/disqualifiedstateplb";
const ADD_TO_SET: &str = "gameplay/activities/addparticipanttosetlogic";
/// A notification area's participant logic (a drift corner's gates and a
/// speed run's notification area).
pub const NOTIFICATION_LOGIC: &str = "gameplay/activities/activitynotificationplb";
/// The prefab a notification area instances.
const NOTIFICATION_AREA: &str = "gameplay/activities/activitynotificationarea";
/// The prefab that instances a speed run (`speedrunprefab`) in its
/// WorldPart.
const TRIGGER_AREA: &str = "gameplay/activities/speedruntriggerarea";

const VOLUME_FILTER: &str = "VolumeParticipantSetFilterEntityData";
const NOTIFICATION: &str = "BoolPropertyClientNotificationEntityData";
const PREDICATE: &str = "ParticipantSetPredicateEntityData";
const SPAWNER: &str = "ParticipantLogicSpawnerSetControlledEntityData";
/// Persistence prefab interface: the key string input and the predicate link.
const PERSISTENCE_KEY: u32 = -1_774_655_780i32 as u32;
const PERSISTENCE_PREDICATE: u32 = 1_603_906_473;
/// `BoolPropertyClientNotification` link to the predicate it reports.
const NOTIFICATION_SOURCE: u32 = -1_768_286_665i32 as u32;
/// Speed-run prefab interface: start transform and facing angle (degrees).
const START_TRANSFORM: u32 = -488_748_930i32 as u32;
const FACING_ANGLE: u32 = -251_017_050i32 as u32;
/// Speed-run prefab interface: the target time in seconds. The main state's
/// Math (`speedrunmainstateplb` object 32) turns it into the run's target:
/// the authored time while the run is uncollected, else the speed-wall best.
const TARGET_TIME: u32 = 328_097_537;
/// Activity prefab interface: the event REP the outro selects and awards
/// when the result passes (`IntHub` input 1 → eventrep property, `Score`).
const EVENT_REP: u32 = -21_022_429i32 as u32;
/// The keeper link both activity outros' `ScoreContext` award through:
/// `drivingscoringlinkchannel` port 2081069347, which the Gameplay scene's
/// scoring keepers credit to Total (installed test
/// `installed_activity_event_rep_credits_total`).
pub const EVENT_REP_KEEPER: u32 = 2_081_069_347;
/// Drift-corner prefab interface: the target score.
const TARGET_SCORE: u32 = -2_056_697_156i32 as u32;
/// Set-controlled spawner link to the set whose members get the logic.
const SPAWNER_SET: u32 = -1_334_461_173i32 as u32;
/// `ParticipantSetPredicate` operand links (first, second).
const OPERANDS: [u32; 2] = [177_556, 177_557];
/// `ParticipantLogicEntity` init event, `StopWatch` Start, `CompareFloat`
/// LESS (E914/E916 scoring constants, `world/src/scoring/nodes.rs`).
const LOGIC_INIT: u32 = -1_635_202_463i32 as u32;
const START: u32 = 230_748_069;
const LESS: u32 = 193_445_146;
pub const MAX_ACTIVITIES: usize = 64;
const MAX_KEY: usize = 64;
const MAX_GATES: usize = 4;

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum Family {
    SpeedRun,
    DriftCorner,
}
impl Family {
    pub fn of_prefab(asset: &str) -> Option<Self> {
        if asset.eq_ignore_ascii_case(SPEED_RUN_PREFAB) {
            Some(Self::SpeedRun)
        } else if asset.eq_ignore_ascii_case(DRIFT_CORNER_PREFAB) {
            Some(Self::DriftCorner)
        } else {
            None
        }
    }
}

/// A rigid transform: right, up, forward and position (world space).
pub type Transform = [[f32; 3]; 4];

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Activity {
    pub family: Family,
    /// The server-realm key string (`SpeedRun_001`).
    pub id: String,
    /// `ActivitiesTable.ActivityID` and the menu record's `PKEY`.
    pub key: u32,
    /// The launch volume: the start box of a speed run, the corner of a
    /// drift corner.
    pub volume: discovery::Endpoint,
    /// The "collected" `BoolPropertyClientNotification`.
    pub collected: discovery::Endpoint,
    pub launcher: discovery::Endpoint,
    /// The instance's `EventDetails` id asset and its categories.
    pub event: String,
    pub categories: BTreeSet<u32>,
    /// Speed runs: the `StartAreaDirection` world transform and the facing
    /// angle in degrees; the route's checkpoints and their locators.
    pub start: Option<Transform>,
    pub facing_degrees: Option<f32>,
    /// Speed runs: the authored target time in seconds.
    pub target_seconds: Option<f32>,
    pub checkpoints: Vec<discovery::Endpoint>,
    pub checkpoint_points: Vec<[f32; 3]>,
    /// The event REP the outro presents and awards when the result passes.
    pub event_rep: i32,
    /// Drift corners: the arming gates and the target score.
    pub gates: Vec<Gate>,
    pub target_score: Option<i32>,
    /// Speed runs: the notification area in the speed run's WorldPart (an
    /// `activitynotificationarea`, the shape of a gate; it arms nothing).
    pub notification: Option<Gate>,
}
impl Activity {
    /// The volumes of every notification area of the instance (whose
    /// `activitynotificationplb` the area spawns for its members): a drift
    /// corner's gates, a speed run's notification area.
    pub fn notification_volumes(&self) -> impl Iterator<Item = discovery::Endpoint> + '_ {
        self.gates
            .iter()
            .chain(self.notification.as_ref())
            .map(|g| g.volume)
    }
}

/// A drift corner's arming gate: an `activitynotificationarea` instance.
/// Its `activitynotificationplb`, spawned for each participant entering the
/// gate volume, compares the car's forward with the area's
/// `StartAreaDirection` forward (dot of the normalized vectors against
/// cos(angle·π/180), GREATER_EQUAL) while it lives and adds the participant
/// to the area's set; LESS or the logic's deinit (leaving the volume)
/// removes it. The
/// union of the corner's gate sets arms the corner.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Gate {
    pub volume: discovery::Endpoint,
    pub direction: Transform,
    pub facing_degrees: f32,
}

/// The speed-run game mode's authored rules (shared by every instance).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SpeedRunRules {
    /// `speedrunlaunchlogic`: stopped while |v|² is below this (its
    /// `FloatEntity` feeds the `CompareFloat` A side; GREATER sets stopped).
    pub stopped_speed_squared: f32,
    /// The launch logic's self-repeating `Delay`: the check interval.
    pub check_seconds: f32,
    /// `speedruncountdownstateplb`: the countdown stopwatch length.
    pub countdown_seconds: f32,
    /// `speedrunmainstateplb`: the speed both `CompareFloat`s test (B).
    pub minimum_speed: f32,
    /// The stopwatch started at main-state init and stopped by the first
    /// GREATER_EQUAL: the time allowed to reach the minimum speed.
    pub reach_seconds: f32,
    /// The stopwatch started by LESS and stopped and reset by GREATER_EQUAL:
    /// the longest time allowed below the minimum speed.
    pub below_seconds: f32,
    /// `speedrunoutrostateplb`: the stopwatch that ends the outro.
    pub outro_seconds: f32,
    pub ending: Ending,
}
/// The outro's and the disqualified state's shared timing: each ends on its
/// stopwatch; a rising `IsCrashed` (vehicle physics, 1008930357) stops the
/// stopwatch and a one-shot `Delay` restarts it (`StopWatch` Start resumes).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Ending {
    /// `disqualifiedstateplb`: its stopwatch, then the final state.
    pub disqualified_seconds: f32,
    /// The restart delay after a crash, in both states.
    pub crash_pause_seconds: f32,
}
impl Ending {
    fn validate(&self) -> Result<(), Error> {
        let positive = |v: f32| v.is_finite() && v > 0. && v <= 3600.;
        if !positive(self.disqualified_seconds) || !positive(self.crash_pause_seconds) {
            return Err(bad("activity ending rules"));
        }
        Ok(())
    }
}
impl SpeedRunRules {
    pub fn validate(&self) -> Result<(), Error> {
        let positive = |v: f32| v.is_finite() && v > 0. && v <= 3600.;
        if !(self.stopped_speed_squared.is_finite()
            && self.stopped_speed_squared > 0.
            && self.stopped_speed_squared < 1.)
            || !positive(self.check_seconds)
            || !positive(self.countdown_seconds)
            || !(self.minimum_speed.is_finite()
                && self.minimum_speed > 0.
                && self.minimum_speed < 200.)
            || !positive(self.reach_seconds)
            || !positive(self.below_seconds)
            || !positive(self.outro_seconds)
        {
            return Err(bad("speed-run rules"));
        }
        self.ending.validate()
    }
}

/// The drift-corner game mode's authored rules (shared by every instance).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DriftCornerRules {
    /// `removeparticipantfromsetaftertimeoutlogic`: a participant stays armed
    /// this long after leaving the gates.
    pub armed_seconds: f32,
    /// `driftcornerlaunchlogic`: the launch delay after the participant is
    /// in the launch set.
    pub launch_seconds: f32,
    /// `driftcornermainstateplb`: stopped while |v|² is below this (its
    /// `CompareFloat` GREATER fires the disqualifying transition).
    pub stopped_speed_squared: f32,
    /// `driftcorneroutrostateplb`: the stopwatch that ends the outro.
    pub outro_seconds: f32,
    pub ending: Ending,
}
impl DriftCornerRules {
    pub fn validate(&self) -> Result<(), Error> {
        let positive = |v: f32| v.is_finite() && v > 0. && v <= 3600.;
        if !positive(self.armed_seconds)
            || !positive(self.launch_seconds)
            || !positive(self.outro_seconds)
            || !(self.stopped_speed_squared.is_finite()
                && self.stopped_speed_squared > 0.
                && self.stopped_speed_squared < 1.)
        {
            return Err(bad("drift-corner rules"));
        }
        self.ending.validate()
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Counter {
    pub family: Family,
    /// The family's `IntParticipantPropertyClientNotification`.
    pub endpoint: discovery::Endpoint,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Content {
    /// In scene and composition order.
    pub activities: Vec<Activity>,
    /// In startup scene order.
    pub counters: Vec<Counter>,
    pub speed_run: Option<SpeedRunRules>,
    pub drift_corner: Option<DriftCornerRules>,
}
impl Content {
    pub fn validate(&self) -> Result<(), Error> {
        if self.activities.len() > MAX_ACTIVITIES || self.counters.len() > 2 {
            return Err(bad("activity bound"));
        }
        let mut keys = BTreeSet::new();
        let mut endpoints = BTreeSet::new();
        for activity in &self.activities {
            let speed_run = activity.family == Family::SpeedRun;
            let shape = if speed_run {
                activity.start.is_some()
                    && activity
                        .facing_degrees
                        .is_some_and(|a| a.is_finite() && a > 0. && a < 180.)
                    && activity
                        .target_seconds
                        .is_some_and(|t| t.is_finite() && t > 0. && t <= 3600.)
                    && !activity.checkpoints.is_empty()
                    && activity.checkpoints.len() <= MAX_CHECKPOINTS
                    && activity.checkpoints.len() == activity.checkpoint_points.len()
                    && activity.gates.is_empty()
                    && activity.target_score.is_none()
                    && activity.notification.is_some()
            } else {
                activity.start.is_none()
                    && activity.facing_degrees.is_none()
                    && activity.target_seconds.is_none()
                    && activity.checkpoints.is_empty()
                    && !activity.gates.is_empty()
                    && activity.gates.len() <= MAX_GATES
                    && activity.target_score.is_some_and(|t| t > 0)
                    && activity.notification.is_none()
            };
            let area = |g: &Gate| {
                g.facing_degrees.is_finite()
                    && g.facing_degrees > 0.
                    && g.facing_degrees < 180.
                    && g.direction.iter().flatten().all(|v| v.is_finite())
            };
            if !shape
                || activity.id.is_empty()
                || activity.id.len() > MAX_KEY
                || activity.key != crate::collectibles::key(&activity.id)
                || !keys.insert(activity.key)
                || !endpoints.insert(activity.volume)
                || !endpoints.insert(activity.collected)
                || !endpoints.insert(activity.launcher)
                || activity.checkpoints.iter().any(|c| !endpoints.insert(*c))
                || activity
                    .gates
                    .iter()
                    .chain(activity.notification.as_ref())
                    .any(|g| !endpoints.insert(g.volume) || !area(g))
                || activity
                    .start
                    .iter()
                    .flatten()
                    .flatten()
                    .any(|v| !v.is_finite())
                || activity
                    .checkpoint_points
                    .iter()
                    .flatten()
                    .any(|v| !v.is_finite())
            {
                return Err(bad("activity instance"));
            }
        }
        let families: BTreeSet<_> = self.counters.iter().map(|c| c.family).collect();
        if families.len() != self.counters.len()
            || self.counters.iter().any(|c| !endpoints.insert(c.endpoint))
        {
            return Err(bad("activity counter"));
        }
        let has = |family| self.activities.iter().any(|a| a.family == family);
        match self.speed_run {
            Some(rules) => rules.validate()?,
            None if has(Family::SpeedRun) => return Err(bad("speed runs without rules")),
            None => {}
        }
        match self.drift_corner {
            Some(rules) => rules.validate()?,
            None if has(Family::DriftCorner) => return Err(bad("drift corners without rules")),
            None => {}
        }
        Ok(())
    }
    pub fn at_volume(&self, volume: discovery::Endpoint) -> Option<&Activity> {
        self.activities.iter().find(|a| a.volume == volume)
    }
    pub fn activity(&self, key: u32) -> Option<&Activity> {
        self.activities.iter().find(|a| a.key == key)
    }
}

/// One prefab instance: the same bus and frames.
fn same_instance(a: &Site, b: &Site) -> bool {
    a.bus == b.bus && a.parents == b.parents
}
/// The prefab reference that instances the composition `member` is part of.
fn reference_of(member: &Site) -> Result<Site, Error> {
    let frame = member
        .parents
        .last()
        .ok_or_else(|| bad("activity prefab reference"))?;
    Ok(Site {
        key: frame.reference.clone(),
        bus: frame.bus.clone(),
        parents: member.parents[..member.parents.len() - 1].to_vec(),
    })
}
fn unique_class<'a>(nodes: &[&'a Node], class: &str) -> Result<&'a Node, Error> {
    let mut found = nodes.iter().filter(|n| n.object.class == class);
    let node = found
        .next()
        .ok_or_else(|| bad(&format!("activity has no {class}")))?;
    if found.next().is_some() {
        return Err(bad(&format!("activity has several {class}")));
    }
    Ok(node)
}

/// The instance resolved before serializer lookup.
struct Found {
    id: String,
    collected: Site,
    launcher: Site,
    event: String,
    categories: BTreeSet<u32>,
    start: Option<Transform>,
    facing_degrees: Option<f32>,
    target_seconds: Option<f32>,
    checkpoints: Vec<Site>,
    checkpoint_points: Vec<[f32; 3]>,
    gates: Vec<(Site, Transform, f32)>,
    target_score: Option<i32>,
    event_rep: i32,
    notification: Option<(Site, Transform, f32)>,
}

fn key_string<S: Source>(graph: &mut Graph<S>, persistence: &Site) -> Result<String, Error> {
    let source = graph.input(persistence, PERSISTENCE_KEY)?;
    let object = graph.object(&source.site)?;
    if object.class != "StringEntityData"
        || object.fields.get("Realm").and_then(Value::as_enum_name) != Some("Realm_Server")
    {
        return Err(bad("activity key source"));
    }
    object
        .fields
        .get("DefaultString")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= MAX_KEY && s.is_ascii())
        .map(str::to_owned)
        .ok_or_else(|| bad("activity key string"))
}

fn resolve<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    volume: &Node,
    family: Family,
) -> Result<Found, Error> {
    let instance: Vec<&Node> = nodes
        .iter()
        .filter(|n| same_instance(&n.site, &volume.site))
        .collect();
    let mut persistence = vec![];
    for node in &instance {
        if node.object.class == "LogicPrefabReferenceObjectData"
            && graph.target_field(&node.site, "Blueprint")?.0 == PERSISTENCE
        {
            persistence.push(node.site.clone());
        }
    }
    let [persistence] = persistence.as_slice() else {
        return Err(bad("activity persistence instance"));
    };
    let id = key_string(graph, persistence)?;
    let mut collected = vec![];
    for node in instance.iter().filter(|n| n.object.class == NOTIFICATION) {
        if graph
            .link_targets(&node.site, NOTIFICATION_SOURCE)?
            .iter()
            .any(|t| t.site.key == persistence.key && t.port == PERSISTENCE_PREDICATE)
        {
            collected.push(node.site.clone());
        }
    }
    let [collected] = collected.as_slice() else {
        return Err(bad("activity collected notification"));
    };
    let launcher = unique_class(&instance, LAUNCHER)?.site.clone();
    // The instance's event details, through its details channel.
    let channel = unique_class(&instance, DETAILS_CHANNEL)?.site.clone();
    let port = one_port(graph, &channel)?;
    let mut details = vec![];
    for target in graph.links(&channel, port)? {
        if graph.object(&target.site)?.class == DETAILS {
            details.push(target.site);
        }
    }
    let [details] = details.as_slice() else {
        return Err(bad("activity event details"));
    };
    let event = graph.target_field(details, "Id")?.0;
    let categories = intro::results::categories(graph, details)?;
    let reference = reference_of(&volume.site)?;
    // The prefab forwards the field to its activity channel; the value is
    // the instance's or the prefab interface's default.
    let mut reps = BTreeSet::new();
    for node in instance
        .iter()
        .filter(|n| n.object.class == "LinkedSchematicChannelEntityData")
    {
        if graph.property_sources(&node.site, EVENT_REP)?.is_empty() {
            continue;
        }
        match values::Evaluator::new(graph).input(&node.site, EVENT_REP)? {
            Some(values::Number::Integer(v)) if (0..=1_000_000).contains(&v) => {
                reps.insert(v);
            }
            _ => return Err(bad("activity event REP")),
        }
    }
    let event_rep = match reps.iter().copied().collect::<Vec<_>>()[..] {
        [one] => one,
        _ => return Err(bad("activity event REP source")),
    };
    let mut found = Found {
        id,
        collected: collected.clone(),
        launcher: launcher.clone(),
        event,
        categories,
        start: None,
        facing_degrees: None,
        target_seconds: None,
        checkpoints: vec![],
        checkpoint_points: vec![],
        gates: vec![],
        target_score: None,
        event_rep,
        notification: None,
    };
    match family {
        Family::SpeedRun => {
            let area = speed_run_area(graph, nodes, &volume.site, TRIGGER_AREA, NOTIFICATION_AREA)?;
            found.notification = Some(gate(graph, nodes, &area_set(nodes, &area)?)?);
            let source = graph.input(&reference, START_TRANSFORM)?;
            if graph.object(&source.site)?.class != "StartAreaDirectionEntityData" {
                return Err(bad("speed-run start direction source"));
            }
            let start = spatial::location(graph, &source.site)?;
            found.start = Some([
                start.basis[0],
                start.basis[1],
                start.basis[2],
                start.position,
            ]);
            found.facing_degrees = match values::Evaluator::new(graph)
                .input(&reference, FACING_ANGLE)?
            {
                Some(values::Number::Float(v)) if v.is_finite() && v > 0. && v < 180. => Some(v),
                _ => return Err(bad("speed-run facing angle")),
            };
            found.target_seconds = match values::Evaluator::new(graph)
                .input(&reference, TARGET_TIME)?
            {
                Some(values::Number::Float(v)) if v.is_finite() && v > 0. && v <= 3600. => Some(v),
                _ => return Err(bad("speed-run target time")),
            };
            let waypoints = sibling(nodes, WAYPOINTS_CHANNEL, &launcher)?.site.clone();
            if route::laps(graph, &waypoints)? != 1 {
                return Err(bad("speed-run lap count"));
            }
            let port = one_port(graph, &waypoints)?;
            for target in graph.links(&waypoints, port)? {
                if target.port != 0 || graph.object(&target.site)?.class != CHECKPOINT {
                    return Err(bad("speed-run checkpoint endpoint"));
                }
                found
                    .checkpoint_points
                    .push(route::checkpoint(graph, &target.site)?);
                found.checkpoints.push(target.site);
            }
        }
        Family::DriftCorner => {
            found.target_score =
                match values::Evaluator::new(graph).input(&reference, TARGET_SCORE)? {
                    Some(values::Number::Integer(v)) if v > 0 => Some(v),
                    _ => return Err(bad("drift-corner target score")),
                };
            // The add-to-set spawner's set: the union of the gate volumes.
            let mut spawners = vec![];
            for node in instance.iter().filter(|n| n.object.class == SPAWNER) {
                if graph
                    .target_field(&node.site, "ParticipantLogicBlueprint")?
                    .0
                    == ADD_TO_SET
                {
                    spawners.push(node.site.clone());
                }
            }
            let [spawner] = spawners.as_slice() else {
                return Err(bad("drift-corner arming spawner"));
            };
            let sets = graph.links(spawner, SPAWNER_SET)?;
            let [set] = sets.as_slice() else {
                return Err(bad("drift-corner arming set"));
            };
            let object = graph.object(&set.site)?;
            let sets: Vec<Site> = match object.class.as_str() {
                PREDICATE
                    if object.fields.get("Operation").and_then(Value::as_enum_name)
                        == Some("UNION") =>
                {
                    let mut sets = vec![];
                    for operand in OPERANDS {
                        let targets = graph.links(&set.site, operand)?;
                        let [operand] = targets.as_slice() else {
                            return Err(bad("drift-corner gate operand"));
                        };
                        sets.push(operand.site.clone());
                    }
                    sets
                }
                _ => vec![set.site.clone()],
            };
            let mut gates = vec![];
            for set in &sets {
                gates.push(gate(graph, nodes, set)?);
            }
            found.gates = gates;
        }
    }
    Ok(found)
}

/// The `activitynotificationarea` reference of a speed run: the one in the
/// WorldPart (the same layer asset, bus and frames) that holds the
/// `speedruntriggerarea` instancing the speed run's prefab (`volume` is the
/// prefab's launch volume filter). Zero or several refuse the speed run.
/// `trigger_area` and `notification_area` name the two prefabs (installed:
/// `TRIGGER_AREA`, `NOTIFICATION_AREA`).
fn speed_run_area<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    volume: &Site,
    trigger_area: &str,
    notification_area: &str,
) -> Result<Site, Error> {
    let prefab = reference_of(volume)?;
    let trigger = reference_of(&prefab)?;
    if graph.target_field(&trigger, "Blueprint")?.0 != trigger_area {
        return Err(bad("speed-run trigger area"));
    }
    let mut areas = vec![];
    // Any blueprint reference but a WorldPart's (installed: Spatial prefab
    // references, and a plain `ReferenceObjectData` in D1).
    for node in nodes.iter().filter(|n| {
        n.object.class.ends_with("ReferenceObjectData")
            && n.object.class != "WorldPartReferenceObjectData"
            && n.site.bus == trigger.bus
            && n.site.parents == trigger.parents
            && n.site.key.0 == trigger.key.0
    }) {
        if graph.target_field(&node.site, "Blueprint")?.0 == notification_area {
            areas.push(node.site.clone());
        }
    }
    match <[Site; 1]>::try_from(areas) {
        Ok([area]) => Ok(area),
        Err(areas) => Err(bad(&format!(
            "speed run has {} notification areas in its WorldPart",
            areas.len()
        ))),
    }
}

/// The participant set of the notification area instanced by `area` (the
/// set its notification logic's spawner serves, as a gate's).
fn area_set(nodes: &[Node], area: &Site) -> Result<Site, Error> {
    let mut parents = area.parents.clone();
    parents.push(Frame {
        bus: area.bus.clone(),
        reference: area.key.clone(),
    });
    let instance: Vec<&Node> = nodes.iter().filter(|n| n.site.parents == parents).collect();
    Ok(unique_class(&instance, "ParticipantSetEntityData")?
        .site
        .clone())
}

/// One notification area (`activitynotificationarea`): a gate behind a
/// drift corner's arming union, or a speed run's notification area. `set`
/// is the area's participant set; the instance's volume filter, the
/// notification spawner on it, the direction and the facing angle.
fn gate<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    set: &Site,
) -> Result<(Site, Transform, f32), Error> {
    if graph.object(set)?.class != "ParticipantSetEntityData" {
        return Err(bad("drift-corner gate set class"));
    }
    let instance: Vec<&Node> = nodes
        .iter()
        .filter(|n| same_instance(&n.site, set))
        .collect();
    let volume = unique_class(&instance, VOLUME_FILTER)?.site.clone();
    let spawner = unique_class(&instance, SPAWNER)?.site.clone();
    if graph.target_field(&spawner, "ParticipantLogicBlueprint")?.0 != NOTIFICATION_LOGIC
        || !graph
            .link_targets(&spawner, SPAWNER_SET)?
            .iter()
            .any(|t| t.site == volume)
    {
        return Err(bad("drift-corner gate logic"));
    }
    let channel = unique_class(&instance, "LinkedSchematicChannelEntityData")?
        .site
        .clone();
    let source = graph.input(&channel, START_TRANSFORM)?;
    if graph.object(&source.site)?.class != "StartAreaDirectionEntityData" {
        return Err(bad("drift-corner gate direction source"));
    }
    let direction = spatial::location(graph, &source.site)?;
    let angle = match values::Evaluator::new(graph).input(&channel, FACING_ANGLE)? {
        Some(values::Number::Float(v)) if v.is_finite() && v > 0. && v < 180. => v,
        _ => return Err(bad("drift-corner gate angle")),
    };
    Ok((
        volume,
        [
            direction.basis[0],
            direction.basis[1],
            direction.basis[2],
            direction.position,
        ],
        angle,
    ))
}

/// The value of `field` on the only node of `class` in `nodes`.
fn only_float(nodes: &[Node], class: &str, field: &str) -> Result<f32, Error> {
    let mut values = nodes
        .iter()
        .filter(|n| n.object.class == class)
        .map(|n| finite(n.object.fields.get(field), field));
    let value = values
        .next()
        .ok_or_else(|| bad(&format!("rule has no {class}")))??;
    if values.next().is_some() {
        return Err(bad(&format!("rule has several {class}")));
    }
    Ok(value)
}

/// A repeating, automatically started `Delay`'s interval.
fn check_delay(nodes: &[Node]) -> Result<f32, Error> {
    let mut delays = nodes.iter().filter(|n| n.object.class == "DelayEntityData");
    let delay = delays.next().ok_or_else(|| bad("rule has no delay"))?;
    if delays.next().is_some() {
        return Err(bad("rule has several delays"));
    }
    let flag = |name: &str| delay.object.fields.get(name).and_then(Value::as_bool);
    if flag("AutoStart") != Some(true) {
        return Err(bad("rule delay start"));
    }
    finite(delay.object.fields.get("Delay"), "rule delay")
}

fn stopwatch_started_by<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    source_class: &str,
    source_event: u32,
) -> Result<f32, Error> {
    let mut found = vec![];
    for node in nodes
        .iter()
        .filter(|n| n.object.class == "StopWatchEntityData")
    {
        for (source, event) in graph.event_sources(&node.site, START)? {
            if event == source_event && graph.object(&source)?.class == source_class {
                found.push(finite(
                    node.object.fields.get("TriggerOnTime"),
                    "stopwatch time",
                )?);
            }
        }
    }
    match found.as_slice() {
        [one] => Ok(*one),
        _ => Err(bad("rule stopwatch start")),
    }
}

impl AssetIndex {
    fn activity_nodes(&mut self, blueprint: &str) -> Result<Vec<Node>, Error> {
        Graph::new(&mut self.assets).read(Site::root(blueprint))
    }

    /// The speed-run game mode's rules from its launch and state logics.
    pub fn speed_run_rules(&mut self) -> Result<SpeedRunRules, Error> {
        let launch = self.activity_nodes(SPEED_RUN_LAUNCH)?;
        let countdown = self.activity_nodes(SPEED_RUN_COUNTDOWN)?;
        let main = self.activity_nodes(SPEED_RUN_MAIN)?;
        let outro = self.activity_nodes(SPEED_RUN_OUTRO)?;
        let mut graph = Graph::new(&mut self.assets);
        let speeds: BTreeSet<u32> = main
            .iter()
            .filter(|n| n.object.class == "CompareFloatEntityData")
            .map(|n| finite(n.object.fields.get("B"), "minimum speed").map(f32::to_bits))
            .collect::<Result<_, _>>()?;
        let [speed] = speeds.iter().copied().collect::<Vec<_>>()[..] else {
            return Err(bad("speed-run minimum speeds disagree"));
        };
        let rules = SpeedRunRules {
            stopped_speed_squared: only_float(&launch, "FloatEntityData", "DefaultValue")?,
            check_seconds: check_delay(&launch)?,
            countdown_seconds: only_float(&countdown, "FloatEntityData", "DefaultValue")?,
            minimum_speed: f32::from_bits(speed),
            reach_seconds: stopwatch_started_by(
                &mut graph,
                &main,
                "ParticipantLogicEntityData",
                LOGIC_INIT,
            )?,
            below_seconds: stopwatch_started_by(&mut graph, &main, "CompareFloatEntityData", LESS)?,
            outro_seconds: outro_stopwatch(&outro)?,
            ending: self.activity_ending(&outro)?,
        };
        rules.validate()?;
        Ok(rules)
    }

    fn activity_ending(&mut self, outro: &[Node]) -> Result<Ending, Error> {
        let disqualified = self.activity_nodes(DISQUALIFIED)?;
        let pause = crash_pause(outro)?;
        if crash_pause(&disqualified)? != pause {
            return Err(bad("activity crash pauses disagree"));
        }
        Ok(Ending {
            disqualified_seconds: only_float(
                &disqualified,
                "StopWatchEntityData",
                "TriggerOnTime",
            )?,
            crash_pause_seconds: pause,
        })
    }

    /// The drift-corner game mode's rules from its arming, launch and outro
    /// logics.
    pub fn drift_corner_rules(&mut self) -> Result<DriftCornerRules, Error> {
        let timeout = self.activity_nodes(DRIFT_CORNER_TIMEOUT)?;
        let launch = self.activity_nodes(DRIFT_CORNER_LAUNCH)?;
        let main = self.activity_nodes(DRIFT_CORNER_MAIN)?;
        let outro = self.activity_nodes(DRIFT_CORNER_OUTRO)?;
        let mut graph = Graph::new(&mut self.assets);
        let stopped_speed_squared = compare_constant(&mut graph, &main)?;
        let rules = DriftCornerRules {
            armed_seconds: only_float(&timeout, "StopWatchEntityData", "TriggerOnTime")?,
            launch_seconds: check_delay(&launch)?,
            stopped_speed_squared,
            outro_seconds: outro_stopwatch(&outro)?,
            ending: self.activity_ending(&outro)?,
        };
        rules.validate()?;
        Ok(rules)
    }

    /// Every speed-run and drift-corner instance in the startup scenes and
    /// each family's counter. An instance wired unlike the installed prefabs
    /// fails preparation rather than being skipped.
    pub fn activities(&mut self) -> Result<Content, Error> {
        let rules = self.identity.scenes.clone();
        let startup = self.startup_entries(&rules.level)?;
        let mut activities = vec![];
        let mut parents = BTreeSet::new();
        let mut counters = vec![];
        {
            let mut graph = Graph::new(&mut self.assets);
            let roots = scene_roots(&mut graph, &rules.level, &startup)?;
            let order: Vec<String> = std::iter::once(rules.level.to_lowercase())
                .chain(startup.iter().map(|e| e.name.to_lowercase()))
                .filter(|name| roots.contains_key(name))
                .collect();
            let mut scenes = SceneLookup {
                roots: roots.clone(),
                rules: &rules,
                endpoints: BTreeMap::new(),
                loaded: BTreeSet::new(),
            };
            for name in &order {
                let root = roots[name].clone();
                let nodes = graph.read(root.clone())?;
                for node in nodes.iter().filter(|n| n.object.class == VOLUME_FILTER) {
                    let Some(family) = Family::of_prefab(&node.site.key.0) else {
                        continue;
                    };
                    let found = resolve(&mut graph, &nodes, node, family)
                        .map_err(|e| bad(&format!("activity in {name}: {e}")))?;
                    let mut endpoint = |site: &Site| -> Result<discovery::Endpoint, Error> {
                        let (scene_key, serializer) = scenes.endpoint(&mut graph, site)?;
                        Ok(discovery::Endpoint {
                            scene_key,
                            serializer,
                        })
                    };
                    let volume = endpoint(&node.site)?;
                    let collected = endpoint(&found.collected)?;
                    let launcher = endpoint(&found.launcher)?;
                    let checkpoints = found
                        .checkpoints
                        .iter()
                        .map(&mut endpoint)
                        .collect::<Result<Vec<_>, _>>()?;
                    let gates = found
                        .gates
                        .iter()
                        .map(|(site, direction, facing_degrees)| {
                            Ok(Gate {
                                volume: endpoint(site)?,
                                direction: *direction,
                                facing_degrees: *facing_degrees,
                            })
                        })
                        .collect::<Result<Vec<_>, Error>>()?;
                    let notification = match &found.notification {
                        Some((site, direction, facing_degrees)) => Some(Gate {
                            volume: endpoint(site)?,
                            direction: *direction,
                            facing_degrees: *facing_degrees,
                        }),
                        None => None,
                    };
                    if let Some(parent) = root.parents.last() {
                        parents.insert((parent.bus.0.clone(), family));
                    }
                    if activities.len() >= MAX_ACTIVITIES {
                        return Err(bad("activity bound"));
                    }
                    activities.push(Activity {
                        family,
                        key: crate::collectibles::key(&found.id),
                        id: found.id,
                        volume,
                        collected,
                        launcher,
                        event: found.event,
                        categories: found.categories,
                        start: found.start,
                        facing_degrees: found.facing_degrees,
                        target_seconds: found.target_seconds,
                        checkpoints,
                        checkpoint_points: found.checkpoint_points,
                        gates,
                        target_score: found.target_score,
                        event_rep: found.event_rep,
                        notification,
                    });
                }
            }
            for name in &order {
                let families: Vec<Family> = parents
                    .iter()
                    .filter(|(parent, _)| parent == name)
                    .map(|(_, f)| *f)
                    .collect();
                let [family] = families.as_slice() else {
                    if families.len() > 1 {
                        return Err(bad("activity families share a parent scene"));
                    }
                    continue;
                };
                let nodes = graph.read(roots[name].clone())?;
                let Some(site) = crate::collectibles::counter(&mut graph, &nodes)? else {
                    return Err(bad("activity family counter missing"));
                };
                let (scene_key, serializer) = scenes.endpoint(&mut graph, &site)?;
                counters.push(Counter {
                    family: *family,
                    endpoint: discovery::Endpoint {
                        scene_key,
                        serializer,
                    },
                });
            }
        }
        let has = |family| activities.iter().any(|a: &Activity| a.family == family);
        let speed_run = if has(Family::SpeedRun) {
            Some(self.speed_run_rules()?)
        } else {
            None
        };
        let drift_corner = if has(Family::DriftCorner) {
            Some(self.drift_corner_rules()?)
        } else {
            None
        };
        let content = Content {
            activities,
            counters,
            speed_run,
            drift_corner,
        };
        content.validate()?;
        Ok(content)
    }
}

/// The one-shot restart `Delay` of an outro or disqualified state (not auto
/// started, run once).
fn crash_pause(nodes: &[Node]) -> Result<f32, Error> {
    let mut found = nodes.iter().filter(|n| {
        n.object.class == "DelayEntityData"
            && n.object.fields.get("AutoStart").and_then(Value::as_bool) == Some(false)
            && n.object.fields.get("RunOnce").and_then(Value::as_bool) == Some(true)
    });
    let delay = found.next().ok_or_else(|| bad("activity crash delay"))?;
    if found.next().is_some() {
        return Err(bad("several activity crash delays"));
    }
    finite(delay.object.fields.get("Delay"), "activity crash delay")
}

/// The float constant a `CompareFloat`'s A side reads through a
/// `PropertyGate` (the stopped thresholds: A > |v|² is stopped).
fn compare_constant<S: Source>(graph: &mut Graph<S>, nodes: &[Node]) -> Result<f32, Error> {
    const A: u32 = 177_636;
    const GATE_IN: u32 = 2_134_484_562;
    let mut found = vec![];
    for node in nodes
        .iter()
        .filter(|n| n.object.class == "CompareFloatEntityData")
    {
        for gate in graph.property_sources(&node.site, A)? {
            if graph.object(&gate.site)?.class != "PropertyGateEntityData" {
                continue;
            }
            for source in graph.property_sources(&gate.site, GATE_IN)? {
                let object = graph.object(&source.site)?;
                if object.class == "FloatEntityData" {
                    found.push(finite(
                        object.fields.get("DefaultValue"),
                        "stopped threshold",
                    )?);
                }
            }
        }
    }
    match found.as_slice() {
        [one] => Ok(*one),
        _ => Err(bad("activity stopped threshold")),
    }
}

/// A drift corner's score source: `driftcornermainstateplb` compiled for the
/// server realm with its participant-owned properties. Its speed-wall reader
/// is unmodeled (its best-value output stays unready), so its target Math
/// stays unready too: the host decides the target itself (the Math 41 rule). `chain` is the program node of the
/// `SyncedInt` fed by the drift core's running output (-1360580279);
/// `banked` the participant property the core's banked output (1532618978)
/// writes through the main state's accessor.
#[derive(Clone, Debug)]
pub struct DriftScore {
    pub program: std::sync::Arc<nfs_world::scoring::program::Program>,
    pub chain: u16,
    pub banked: crate::scoring::participant_properties::Property,
}
const DRIFT_CORE: &str = "gameplay/scoring/driftscorecorelogicprefab";
const CORE_CHAIN: u32 = -1_360_580_279i32 as u32;
const CORE_BANKED: u32 = 1_532_618_978;
/// `SyncedInt` input and the accessor's value input.
const SYNCED_IN: u32 = 5_862_146;
const VALUE_IN: u32 = 225_375_086;

impl AssetIndex {
    pub fn drift_corner_score(&mut self) -> Result<DriftScore, Error> {
        use crate::scoring::events::Identity;
        let name = DRIFT_CORNER_MAIN;
        let nodes = self.activity_nodes(name)?;
        let top: Vec<&Node> = nodes.iter().filter(|n| n.site.parents.is_empty()).collect();
        let (chain, banked) = {
            let mut graph = Graph::new(&mut self.assets);
            let mut cores = vec![];
            for node in &top {
                if node.object.class == "LogicPrefabReferenceObjectData"
                    && graph.target_field(&node.site, "Blueprint")?.0 == DRIFT_CORE
                {
                    cores.push(node.site.key.clone());
                }
            }
            let [core] = cores.as_slice() else {
                return Err(bad("drift-corner score core"));
            };
            let mut fed = |class: &str, port: u32, output: u32| -> Result<Site, Error> {
                let mut found = vec![];
                for node in top.iter().filter(|n| n.object.class == class) {
                    if graph
                        .property_sources(&node.site, port)?
                        .iter()
                        .any(|s| s.site.key == *core && s.port == output)
                    {
                        found.push(node.site.clone());
                    }
                }
                match found.as_slice() {
                    [one] => Ok(one.clone()),
                    _ => Err(bad(&format!("drift-corner score {class}"))),
                }
            };
            (
                fed("SyncedIntEntityData", SYNCED_IN, CORE_CHAIN)?,
                fed(
                    "IntParticipantPropertyAccessorEntityData",
                    VALUE_IN,
                    CORE_BANKED,
                )?,
            )
        };
        let sources = self.scoring_sources(name)?;
        let owned = self.owned_participant_properties(name)?;
        let banked_identity = Identity::from(&banked);
        let banked = owned
            .iter()
            .find(|(identity, _)| *identity == banked_identity)
            .map(|(_, property)| property.clone())
            .ok_or_else(|| bad("drift-corner banked property"))?;
        let properties: BTreeMap<_, _> = owned.into_iter().collect();
        let program = crate::scoring::program::compile_with_properties(&sources, &properties)?;
        let chain = program
            .nodes
            .iter()
            .position(|n| {
                n.identity.asset == chain.key.0
                    && n.identity.index as usize == chain.key.1
                    && n.identity.instances.is_empty()
            })
            .and_then(|i| u16::try_from(i).ok())
            .ok_or_else(|| bad("drift-corner chain node"))?;
        Ok(DriftScore {
            program: std::sync::Arc::new(program),
            chain,
            banked,
        })
    }
}

/// The cinematic collectibles' result rules (`vistagamemode`,
/// `urbexgamemode`, `donorcargamemode`):
/// - vistas and urbex spots: the prompt launches the mode, whose first
///   `GameModeState` completes on entry (the lifecycle executor completes
///   participant, game-mode and simple states at once) into the outro
///   sequence state; that state spawns `vistaparticipantlogic`, which reports
///   its result (drift tag 1) `result_seconds` after its init (its `Delay`),
///   or at once if it is removed earlier;
/// - donor cars: the mode's `UpdateableParticipantState` completes at its
///   manager's first update (the base class completes unconditionally); the
///   participant leaving it reports the result (drift tag 1, written by
///   `donorcarparticipantlogic` at its init on entry).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CinematicRules {
    pub result_seconds: f32,
}
const VISTA_MODE: &str = "gameplay/collectibles/vistagamemode";
const URBEX_MODE: &str = "gameplay/collectibles/urbexgamemode";
const DONOR_MODE: &str = "gameplay/collectibles/donorcargamemode";
const VISTA_LOGIC: &str = "gameplay/collectibles/vistaparticipantlogic";
const DONOR_LOGIC: &str = "gameplay/collectibles/donorcarparticipantlogic";

impl AssetIndex {
    pub fn cinematic_rules(&mut self) -> Result<CinematicRules, Error> {
        // Both cinematic modes spawn the vista logic; the donor mode spawns
        // its own logic beside one updateable state.
        for (mode, logic) in [
            (VISTA_MODE, VISTA_LOGIC),
            (URBEX_MODE, VISTA_LOGIC),
            (DONOR_MODE, DONOR_LOGIC),
        ] {
            let nodes = self.activity_nodes(mode)?;
            let mut graph = Graph::new(&mut self.assets);
            let mut spawned = vec![];
            for node in nodes
                .iter()
                .filter(|n| n.object.class == "ParticipantLogicSpawnerEntityData")
            {
                spawned.push(
                    graph
                        .target_field(&node.site, "ParticipantLogicBlueprint")?
                        .0,
                );
            }
            if spawned != [logic.to_owned()] {
                return Err(bad(&format!("{mode} participant logic")));
            }
            if mode == DONOR_MODE
                && nodes
                    .iter()
                    .filter(|n| n.object.class == "UpdateableParticipantStateEntityData")
                    .count()
                    != 1
            {
                return Err(bad("donor-car updateable state"));
            }
        }
        let vista = self.activity_nodes(VISTA_LOGIC)?;
        let rules = CinematicRules {
            result_seconds: only_float(&vista, "DelayEntityData", "Delay")?,
        };
        if !(rules.result_seconds.is_finite()
            && rules.result_seconds >= 0.
            && rules.result_seconds <= 600.)
        {
            return Err(bad("cinematic result delay"));
        }
        Ok(rules)
    }
}

/// The outro's ending stopwatch: the one whose time is not a sub-step (the
/// outros author one stopwatch).
fn outro_stopwatch(nodes: &[Node]) -> Result<f32, Error> {
    only_float(nodes, "StopWatchEntityData", "TriggerOnTime")
}

mod mode;
pub use mode::{
    ActivityMode, GAME_MODE_STARTED, LaunchedMode, LogicOwner, ModeLogic, RemoteEvent, Roles,
    TAKE_SCREENSHOT,
};

#[cfg(test)]
mod tests;
