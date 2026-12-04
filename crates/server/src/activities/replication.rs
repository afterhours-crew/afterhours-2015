// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A free-roam activity's game mode and its participant logics as
//! replicated creations, and the host calls and networked events on them,
//! on the path owned events use (`crate::event_logic`, E994–E997). Pure:
//! the listener owns the lifecycle, timing and delivery.
//!
//! Grounding of each piece (installed content, checked against E1285's
//! eleven official activity runs: four speed runs and seven drift corners,
//! passed, missed and disqualified, each mode's creation, state changes,
//! release, the client's leave and the deletion):
//! - Game mode: the activity sub-level registers the activity mode
//!   (`GameModeEntityData` root, `SimpleGameModeLauncher`, the race's
//!   `gamemodefinalstateprefab`, `resultreportingstate` and, for speed runs,
//!   `waypointgamemodestateprefab`). The client builds a game mode ghost
//!   from its blueprint's serializer kinds, as it does an event's, so the
//!   creation is `nfs_world::game_mode::authored::Blueprint`'s: three
//!   Gameplay bindings, the participant in the initial state, the route
//!   in the waypoint-list provider.
//! - Logics: every set-controlled spawner's blueprint, created for the
//!   members of its set: the mode's states (`ParticipantSetStateAdapter`),
//!   the activity instance's launch and done sets, and the leave and
//!   restart logics of the mode's `controlgamemodeleaving*` prefab.
//! - State calls: method 0 enters and method 1 leaves, with the
//!   participant reference, on the state serializers the event path calls
//!   (`GameModeStateEntityData`, `WaypointsGameModeStateEntityData`,
//!   `SimpleGameModeStateEntityData`, the root); Waypoints method 3 is the
//!   car ID and method 2 the progress, as for a race.
//! - Networked events: `NetworkedClient` rows sent as entity event messages
//!   (registry 86, the scoring rows' form, E914).
use nfs_content::events::{
    Binding, Field, Layout,
    activities::{ActivityMode, LogicOwner, RemoteEvent, Roles},
};
use nfs_world::{
    game_mode::{Arguments, Call},
    logic::{EntityRef, Fire},
    replication::{
        Error,
        entity::{
            Kind,
            creation::{Catalog, Content as CreationContent, Creation},
        },
        state::World,
    },
};
use std::collections::{BTreeMap, BTreeSet};

use crate::event_logic::Value;

/// A lifecycle state an activity's host calls.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    /// The game-mode root serializer.
    Root,
    Countdown,
    Main,
    Outro,
    Disqualified,
    Reporting,
    Final,
    /// The root's secondary state, entered at departure.
    RootState,
    /// The waypoints state's DNF transition (speed runs).
    Dnf,
    /// The leaving prefab's DNF-triggered transition (leave and restart).
    DnfTriggered,
}
impl Role {
    fn serializer(self, roles: &Roles) -> Option<usize> {
        Some(match self {
            Self::Root => 0,
            Self::Countdown => roles.countdown?,
            Self::Main => roles.main,
            Self::Outro => roles.outro,
            Self::Disqualified => roles.disqualified,
            Self::Reporting => roles.reporting,
            Self::Final => roles.final_state,
            Self::RootState => roles.root,
            Self::Dnf => roles.dnf?,
            Self::DnfTriggered => roles.dnf_triggered?,
        })
    }
}

/// What the host model knows of a run, for the logics' synchronized values.
/// A value without a source here is sent absent, never invented.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Facts {
    pub wrong_direction: bool,
    /// The activity was collected before this run.
    pub collected: bool,
    pub target: Option<super::Target>,
    pub record: Option<super::Record>,
    pub passed: Option<bool>,
    /// The outro's best compare: passed and the result beat the own wall
    /// row; without an own row the wall output's 0.0 (a speed run never
    /// beats it, a drift corner above zero does).
    pub new_best: Option<bool>,
    pub event_rep: i32,
    /// The drift core's running chain.
    pub chain: i32,
    /// The run's family, for the values its family authors.
    pub family: Option<nfs_content::events::activities::Family>,
    /// A notification logic: the car faces the area (inside it).
    pub facing: Option<bool>,
}

/// A synchronized value's source, by the field's declaring blueprint and
/// object (each traced in the installed logic: the node feeding the
/// `Synced*` input).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Shown {
    /// `speedrunlaunchlogic` And 8 (stopped and not facing).
    WrongDirection,
    /// A `BoolParticipantPropertyAccessor` on the mode's collected link
    /// (port 683357506).
    Collected,
    /// Main Math 32: the target in seconds.
    TargetSeconds,
    /// The main state's target property (Math 31, ms; drift: Math 41).
    TargetValue,
    /// The run's time in ms (speed runs) or banked score (drift corners).
    Result,
    /// The outro's `IntHub`: the event REP when the result passes, else 0.
    EventRep,
    /// The outro's Bool set by its passing compare.
    Passed,
    /// The outro's Bool set by its best compare (speed runs: CompareFloat
    /// 26 LESS, drift corners: CompareInt 25 GREATER).
    NewBest,
    /// The drift core's chain output (`driftscorecorelogicprefab`
    /// -1360580279 into the main state's SyncedInt 4).
    Chain,
    /// `RaceVehicleCollisionQuery`'s serializer: created querying. The
    /// query starts at the logic's init without a host call (speed run:
    /// `2.ev-1635202463 -> 39.ev-1165191640`; drift corner's collisions
    /// prefab: `7.ev-1433512622 -> 11.ev-1165191640`); E1285's eleven main
    /// logics were all created `RpcBool true` and the host never sent
    /// Begin on them.
    Querying,
    /// The drift collisions prefab's SyncedBool (object 1 = its Bool 4,
    /// default false; a report sets it and Delay 8 clears it 1 s later):
    /// false at creation (E1285 7 of 7 drift main logics).
    RecentCollision,
    /// The disqualified logic's SyncedInt: the participant int
    /// -645881920, which the main state set from its family's IntEntity
    /// (speed run IntEntity 23 = 0, `ID_HUD_RUN_FAILED`; drift corner
    /// IntEntity 32 = 1, `ID_HUD_CORNER_FAILED`; E1285 DC-d and DC-f: 1).
    FailedKind,
    /// `activitynotificationplb`'s SyncedBool (object 2): And of its Bool
    /// 10 (true until its deinit) and Bool 9, which the facing compare of
    /// the car's forward against the area's `StartAreaDirection` sets
    /// (GREATER_EQUAL) and clears (LESS) for as long as the logic lives
    /// (E1285: created true or false and flipped by later updates).
    Facing,
}
/// The drift main logic's collision sub-prefab: its fields are declared
/// there (installed layout: serializers 2 and 3 of `driftcornermainstateplb`).
const DRIFT_COLLISIONS: &str = "gameplay/scoring/driftscorecollisionslogicprefab";
/// (logic blueprint, declaring asset, object, source).
const SHOWN: [(&str, &str, usize, Shown); 23] = {
    use Shown::*;
    use nfs_content::events::activities::{
        DISQUALIFIED as DQ, DRIFT_CORNER_MAIN as DM, DRIFT_CORNER_OUTRO as DO,
        NOTIFICATION_LOGIC as NL, SPEED_RUN_LAUNCH as SL, SPEED_RUN_MAIN as SM,
        SPEED_RUN_OUTRO as SO,
    };
    [
        (SL, SL, 2, WrongDirection),
        (SM, SM, 1, Collected),
        (SM, SM, 3, TargetSeconds),
        (SM, SM, 39, Querying),
        (SO, SO, 2, Result),
        (SO, SO, 3, Passed),
        (SO, SO, 4, EventRep),
        (SO, SO, 5, TargetValue),
        (SO, SO, 6, NewBest),
        (SO, SO, 7, Collected),
        (DM, DM, 3, TargetValue),
        (DM, DM, 4, Chain),
        (DM, DM, 5, Collected),
        (DM, DRIFT_COLLISIONS, 11, Querying),
        (DM, DRIFT_COLLISIONS, 1, RecentCollision),
        (DO, DO, 2, Passed),
        (DO, DO, 3, Collected),
        (DO, DO, 4, EventRep),
        (DO, DO, 5, Result),
        (DO, DO, 6, NewBest),
        (DO, DO, 7, TargetValue),
        (DQ, DQ, 1, FailedKind),
        (NL, NL, 2, Facing),
    ]
};

fn shown(blueprint: &str, field: &Field) -> Option<Shown> {
    SHOWN
        .iter()
        .find(|(b, a, o, _)| *b == blueprint && *a == field.asset && *o == field.object)
        .map(|(_, _, _, s)| *s)
}

fn value(shown: Shown, field: &Field, facts: &Facts) -> Option<Value> {
    use super::{Record, Target};
    let number = |v: i32| match field.kind {
        Kind::FloatProperty => Value::Float(v as f32),
        _ => Value::Int(v),
    };
    Some(match shown {
        Shown::WrongDirection => Value::Bool(facts.wrong_direction),
        Shown::Collected => Value::Bool(facts.collected),
        Shown::Querying => Value::Bool(true),
        Shown::RecentCollision => Value::Bool(false),
        Shown::Facing => Value::Bool(facts.facing?),
        Shown::FailedKind => Value::Int(match facts.family? {
            nfs_content::events::activities::Family::SpeedRun => 0,
            nfs_content::events::activities::Family::DriftCorner => 1,
        }),
        Shown::TargetSeconds => match facts.target? {
            Target::SpeedRun { seconds, .. } => Value::Float(seconds),
            Target::DriftCorner { .. } => return None,
        },
        Shown::TargetValue => match facts.target? {
            Target::SpeedRun { ms, .. } => number(ms),
            Target::DriftCorner { score } => number(score),
        },
        Shown::Result => match facts.record? {
            Record::SpeedRun { time_ms } => number(i32::try_from(time_ms).ok()?),
            Record::DriftCorner { score } => number(score),
        },
        Shown::EventRep => number(if facts.passed? { facts.event_rep } else { 0 }),
        Shown::Passed => Value::Bool(facts.passed?),
        Shown::NewBest => Value::Bool(facts.new_best?),
        Shown::Chain => number(facts.chain),
    })
}

/// Every activity's replicated composition.
#[derive(Clone, Debug)]
pub struct Modes {
    modes: BTreeMap<u32, ActivityMode>,
    creation: CreationContent,
}
impl PartialEq for Modes {
    fn eq(&self, other: &Self) -> bool {
        self.modes == other.modes
    }
}

impl Modes {
    pub fn new(modes: Vec<ActivityMode>) -> Result<Self, Error> {
        if modes.len() > nfs_content::events::activities::MAX_ACTIVITIES {
            return Err(Error::Bound);
        }
        let mut catalogs: BTreeMap<u16, &Vec<(u32, u32)>> = BTreeMap::new();
        let mut profiles = BTreeMap::new();
        for mode in &modes {
            let layouts = std::iter::once(&mode.game_mode.layout)
                .chain(mode.logics.iter().map(|l| &l.layout));
            for layout in layouts {
                if let Some(old) = catalogs.insert(layout.asset.bundle, &layout.catalog)
                    && old != &layout.catalog
                {
                    return Err(Error::Shape);
                }
                let profile = layout.profile().map_err(|_| Error::Shape)?;
                if let Some(old) = profiles.insert(layout.asset, profile.clone())
                    && old != profile
                {
                    return Err(Error::Shape);
                }
            }
            let fields = &mode.game_mode.layout.fields;
            let roles = &mode.roles;
            if fields.first().map(|f| f.kind) != Some(Kind::GameModeRoot)
                || [
                    roles.countdown,
                    Some(roles.main),
                    Some(roles.outro),
                    Some(roles.disqualified),
                    Some(roles.reporting),
                    Some(roles.final_state),
                    Some(roles.root),
                    roles.dnf,
                    roles.dnf_triggered,
                ]
                .into_iter()
                .flatten()
                .any(|i| crate::event_logic::selector(&mode.game_mode.layout, i).is_err())
            {
                return Err(Error::Shape);
            }
        }
        let catalogs = catalogs
            .into_iter()
            .map(|(bundle, entries)| {
                let entries = entries
                    .iter()
                    .map(|&(kind, count)| Ok((u16::try_from(kind)?, u16::try_from(count)?)))
                    .collect::<Result<Vec<_>, std::num::TryFromIntError>>()
                    .map_err(|_| Error::Bound)?;
                Catalog::new(bundle, &entries)
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let creation = CreationContent::new(catalogs, profiles.into_iter().collect())?;
        Ok(Self {
            modes: modes.into_iter().map(|m| (m.key, m)).collect(),
            creation,
        })
    }
    pub fn mode(&self, key: u32) -> Option<&ActivityMode> {
        self.modes.get(&key)
    }
    pub fn len(&self) -> usize {
        self.modes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.modes.is_empty()
    }
    pub fn creation_content(&self) -> &CreationContent {
        &self.creation
    }
    fn get(&self, key: u32) -> Result<&ActivityMode, Error> {
        self.modes.get(&key).ok_or(Error::Unsupported)
    }

    fn bound(
        mode: &ActivityMode,
        world: &World,
        binding: Binding,
        game_mode: Option<u16>,
    ) -> Result<(u16, u16), Error> {
        match binding {
            Binding::Scene {
                content_key,
                serializer,
            } => world
                .scene_endpoint(content_key, serializer)
                .ok_or(Error::UnknownObject),
            Binding::GameMode { serializer } => Ok((
                game_mode.ok_or(Error::Shape)?,
                crate::event_logic::selector(&mode.game_mode.layout, serializer)?,
            )),
            Binding::Participant { .. } => Err(Error::Unsupported),
        }
    }

    /// The activity's game mode, owned by the game-mode manager's scene,
    /// with the participant in its initial state.
    pub fn game_mode(
        &self,
        key: u32,
        world: &World,
        participant: u16,
        start_seconds: f64,
    ) -> Result<Creation, Error> {
        let mode = self.get(key)?;
        let layout = &mode.game_mode.layout;
        let mut bindings = [(0, 0); 3];
        for (slot, &(content_key, serializer)) in mode.game_mode.root_bindings.iter().enumerate() {
            bindings[slot] = world
                .scene_endpoint(content_key, serializer)
                .ok_or(Error::UnknownObject)?;
        }
        let waypoints = mode
            .game_mode
            .checkpoints
            .iter()
            .map(|&(k, s)| world.scene_endpoint(k, s).ok_or(Error::UnknownObject))
            .collect::<Result<Vec<_>, Error>>()?;
        let shape = nfs_world::game_mode::authored::Blueprint::new(
            layout.asset,
            layout.sub_id,
            layout.bus_count,
            &layout.fields.iter().map(|f| f.kind).collect::<Vec<_>>(),
        )?;
        let creation = shape.creation(
            nfs_world::game_mode::authored::Instance {
                bindings,
                participant,
                start_seconds,
                age_seconds: 0.,
                members: BTreeSet::from([mode.game_mode.lifecycle.initial]),
                laps: mode.game_mode.laps.max(1),
                waypoints,
                values: Default::default(),
            },
            |index| {
                let binding = layout.fields[index].binding.ok_or(Error::Unsupported)?;
                Self::bound(mode, world, binding, None)
            },
        )?;
        creation.encode(&self.creation)?;
        Ok(creation)
    }

    /// A participant logic of the activity (`ActivityMode::logics[index]`),
    /// owned by the activity scene or by the game mode.
    pub fn logic(
        &self,
        key: u32,
        index: usize,
        world: &World,
        participant: u16,
        game_mode: Option<u16>,
        facts: &Facts,
    ) -> Result<Creation, Error> {
        let mode = self.get(key)?;
        let logic = mode.logics.get(index).ok_or(Error::Bound)?;
        let owner = match logic.owner {
            LogicOwner::Scene => world
                .scene(mode.scene_content_key)
                .ok_or(Error::UnknownObject)?,
            _ => game_mode.ok_or(Error::Shape)?,
        };
        let blueprint = logic.layout.blueprint.as_str();
        let creation = crate::event_logic::logic_creation(
            &logic.layout,
            owner,
            participant,
            |binding| Self::bound(mode, world, binding, game_mode),
            &|_, field| value(shown(blueprint, field)?, field, facts),
        )?;
        creation.encode(&self.creation)?;
        Ok(creation)
    }

    /// The synchronized fields of a live logic whose host values changed:
    /// (serializer, value) for each field with a source.
    pub(crate) fn values(&self, key: u32, index: usize, facts: &Facts) -> Vec<(usize, Value)> {
        let Some(logic) = self.modes.get(&key).and_then(|m| m.logics.get(index)) else {
            return vec![];
        };
        let blueprint = logic.layout.blueprint.as_str();
        logic
            .layout
            .fields
            .iter()
            .enumerate()
            .filter(|(_, f)| {
                matches!(
                    f.kind,
                    Kind::BoolProperty | Kind::I32Property | Kind::FloatProperty
                )
            })
            .filter_map(|(i, f)| Some((i, value(shown(blueprint, f)?, f, facts)?)))
            .collect()
    }

    /// The launcher learns its game mode (method 4 with the reference, as
    /// an owned event's launcher does at its start).
    pub fn launcher_call(&self, key: u32, world: &World, game_mode: u16) -> Result<Call, Error> {
        let mode = self.get(key)?;
        let (scene, selector) = world
            .scene_endpoint(mode.scene_content_key, mode.launcher)
            .ok_or(Error::UnknownObject)?;
        crate::event_logic::call(world, scene, selector, 4, Some(game_mode), Arguments::None)
    }

    /// A call on a lifecycle state of the live game mode.
    #[allow(clippy::too_many_arguments)]
    pub fn state_call(
        &self,
        key: u32,
        world: &World,
        game_mode: u16,
        role: Role,
        method: u32,
        reference: Option<u16>,
        arguments: Arguments,
    ) -> Result<Call, Error> {
        let mode = self.get(key)?;
        let index = role.serializer(&mode.roles).ok_or(Error::Unsupported)?;
        let selector = crate::event_logic::selector(&mode.game_mode.layout, index)?;
        crate::event_logic::call(world, game_mode, selector, method, reference, arguments)
    }

    /// The game mode's `OnStarted` rows (into the client's `SpeedWallOutput`
    /// `Update`).
    pub fn started(&self, key: u32, game_mode: u16) -> Vec<Fire> {
        self.modes
            .get(&key)
            .map(|m| fires(&m.started, game_mode))
            .unwrap_or_default()
    }

    /// A logic's `TakeScreenshot` rows.
    pub fn screenshot(&self, key: u32, index: usize, ghost: u16) -> Vec<Fire> {
        self.modes
            .get(&key)
            .and_then(|m| m.logics.get(index))
            .map(|l| fires(&l.screenshot, ghost))
            .unwrap_or_default()
    }

    /// The logic indices of `owner`, in spawner order.
    pub fn owned(&self, key: u32, owner: LogicOwner) -> Vec<usize> {
        self.modes
            .get(&key)
            .map(|m| {
                m.logics
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.owner == owner)
                    .map(|(i, _)| i)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The scene-owned logic of `blueprint`, if the instance spawns one.
    pub fn scene_logic(&self, key: u32, blueprint: &str) -> Option<usize> {
        self.modes
            .get(&key)?
            .logics
            .iter()
            .position(|l| l.owner == LogicOwner::Scene && l.layout.blueprint == blueprint)
    }

    /// The notification logic of the area (a drift gate, a speed run's
    /// notification area) whose volume is `gate`, if the instance spawns
    /// one for it.
    pub fn notification_logic(
        &self,
        key: u32,
        gate: nfs_content::events::discovery::Endpoint,
    ) -> Option<usize> {
        self.modes.get(&key)?.logics.iter().position(|l| {
            l.owner == LogicOwner::Scene
                && l.layout.blueprint == nfs_content::events::activities::NOTIFICATION_LOGIC
                && l.sets
                    .iter()
                    .any(|(_, at)| *at == Some((gate.scene_key, gate.serializer)))
        })
    }

    /// The serializer of a logic's collision query, if it has one.
    pub fn collision_query(&self, key: u32, index: usize) -> Option<usize> {
        self.modes
            .get(&key)?
            .logics
            .get(index)?
            .layout
            .fields
            .iter()
            .position(|f| {
                f.kind == Kind::RpcBool && f.class == "RaceVehicleCollisionQueryEntityData"
            })
    }

    /// The goals a state's AI control assigns to its participants' cars:
    /// each `ScriptedInputCommand` of a `ControlAiIn*State` controlling the
    /// state (the speed-run countdown: throttle, brake and handbrake 1,
    /// steering 0), as the `ScriptedInputGoal` the event path assigns
    /// through the participant's Actor (`Players::start_controlled_goals`).
    /// The goal's controls are in the native order throttle, steering,
    /// brake, handbrake (registry 19 writer `03fbbed0`).
    pub fn held(
        &self,
        key: u32,
        state: usize,
    ) -> Result<Vec<nfs_world::replication::Initial>, Error> {
        let mode = self.get(key)?;
        crate::event_logic::scripted_goals(
            &mode.game_mode.lifecycle.bindings,
            &BTreeSet::from([state]),
        )
    }

    pub fn dnf_timeout(&self, key: u32) -> Option<f32> {
        self.modes.get(&key)?.dnf_timeout
    }

    /// The index of the mode logic of `blueprint`, if the mode has one.
    pub fn logic_named(&self, key: u32, blueprint: &str) -> Option<usize> {
        self.modes
            .get(&key)?
            .logics
            .iter()
            .position(|l| l.layout.blueprint == blueprint)
    }

    pub fn roles(&self, key: u32) -> Option<Roles> {
        self.modes.get(&key).map(|m| m.roles)
    }

    pub fn layout(&self, key: u32, index: usize) -> Option<&Layout> {
        Some(&self.modes.get(&key)?.logics.get(index)?.layout)
    }
}

fn fires(rows: &[RemoteEvent], ghost: u16) -> Vec<Fire> {
    rows.iter()
        .map(|row| Fire {
            events: nfs_world::logic::Events::one(u32::from(row.index)),
            player: None,
            target: EntityRef {
                ghost,
                entity: u32::from(row.entity),
            },
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests;
