// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A collectible spot's game mode and the logics it and the spot spawn, as
//! replicated creations and host calls (`LaunchedMode`, resolved through
//! the spot's own launcher as an activity's is). Pure: the listener owns
//! the lifecycle, timing and delivery.
//!
//! Grounding (official E1285, world-h2 decode, every donut cycle):
//! - the donut launch creates, in one frame and this order, the spot's
//!   `donuthudlogic` and `addparticipanttosetlogic` (blueprint = the spot
//!   scene, the spawners' buses as sub-IDs), the `donutgamemode` (blueprint
//!   = the gameplay root, the manager's bus) with the participant in its
//!   initial state, and the mode's `donutparticipantlogic` (blueprint = the
//!   mode ghost); the launcher learns the mode two frames later (method 4);
//! - the mode's root, state and launcher calls use the serializers the
//!   mode's layout gives (state A = the initial state, method 1 leaves and
//!   method 0 enters with the participant reference; root methods 1 and 7
//!   without one).
use nfs_content::{
    collectibles::Spot,
    events::{Binding, Field, Layout, activities::LaunchedMode},
};
use nfs_world::{
    game_mode::{Arguments, Call},
    replication::{
        Error,
        entity::creation::{Catalog, Content as CreationContent, Creation},
        state::World,
    },
};
use std::collections::{BTreeMap, BTreeSet};

use crate::event_logic::Value;

/// Every spot's launched composition, by spot key.
#[derive(Clone, Debug)]
pub struct Modes {
    modes: BTreeMap<u32, LaunchedMode>,
    /// None without any spot mode.
    creation: Option<CreationContent>,
}
impl PartialEq for Modes {
    fn eq(&self, other: &Self) -> bool {
        self.modes == other.modes
    }
}

impl Modes {
    /// The spots' compositions with one creation codec over all their
    /// layouts (a bundle's catalog and an asset's profile must agree).
    pub fn new(spots: &[Spot]) -> Result<Self, Error> {
        let mut catalogs: BTreeMap<u16, &Vec<(u32, u32)>> = BTreeMap::new();
        let mut profiles = BTreeMap::new();
        let mut modes = BTreeMap::new();
        for spot in spots {
            let Some(mode) = &spot.mode else {
                continue;
            };
            let layouts = std::iter::once(&mode.game_mode.layout)
                .chain(mode.logics.iter().map(|l| &l.layout))
                .chain(mode.sequences.iter().map(|s| &s.layout));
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
            if mode.game_mode.layout.fields.first().map(|f| f.kind)
                != Some(nfs_world::replication::entity::Kind::GameModeRoot)
            {
                return Err(Error::Shape);
            }
            modes.insert(spot.key, mode.clone());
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
        let creation = if catalogs.is_empty() {
            None
        } else {
            Some(CreationContent::new(
                catalogs,
                profiles.into_iter().collect(),
            )?)
        };
        Ok(Self { modes, creation })
    }
    pub fn is_empty(&self) -> bool {
        self.modes.is_empty()
    }
    pub fn mode(&self, key: u32) -> Option<&LaunchedMode> {
        self.modes.get(&key)
    }
    /// The creation codec of every spot mode; an error without any.
    pub fn creation_content(&self) -> Result<&CreationContent, Error> {
        self.creation.as_ref().ok_or(Error::Unsupported)
    }
    fn get(&self, key: u32) -> Result<&LaunchedMode, Error> {
        self.modes.get(&key).ok_or(Error::Unsupported)
    }

    fn bound(
        mode: &LaunchedMode,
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

    /// The spot's game mode, owned by the game-mode manager's scene, with
    /// the participant in its initial state.
    pub fn game_mode(
        &self,
        key: u32,
        world: &World,
        participant: u16,
        start_seconds: f64,
    ) -> Result<Creation, Error> {
        let initial = self.get(key)?.game_mode.lifecycle.initial;
        self.game_mode_holding(
            key,
            world,
            participant,
            start_seconds,
            BTreeSet::from([initial]),
        )
    }

    /// The state a donor car's mode holds the participant in at its
    /// creation: the target of the initial state's transition (content
    /// `donorcargamemode`: transition #12 from the
    /// `UpdateableParticipantStateEntityData` #17 to the
    /// `GameModeStateEntityData` #5). Official E1285, 8/8 donor creations:
    /// the participant is in selector 1 and selector 2 is empty; the
    /// installed test checks that this resolves to selector 1.
    pub fn donor_state(&self, key: u32) -> Option<usize> {
        let (_, target) = self.states(key)?;
        let target = target?;
        let fields = &self.modes.get(&key)?.game_mode.layout.fields;
        (fields.get(target)?.kind == nfs_world::replication::entity::Kind::RpcReferences)
            .then_some(target)
    }

    /// A donor car's game mode (official E1285, 8/8 creations): its root
    /// lists no participant and sets its flag (`participants: []`, flag
    /// true; the donut mode has `[P]` and false), and the participant is in
    /// the [`Self::donor_state`].
    pub fn donor_game_mode(
        &self,
        key: u32,
        world: &World,
        participant: u16,
        start_seconds: f64,
    ) -> Result<Creation, Error> {
        let state = self.donor_state(key).ok_or(Error::Unsupported)?;
        let mut creation = self.game_mode_holding(
            key,
            world,
            participant,
            start_seconds,
            BTreeSet::from([state]),
        )?;
        let Some(nfs_world::replication::entity::Initial::GameModeRoot(root)) = creation
            .body
            .initial
            .as_mut()
            .and_then(|fields| fields.first_mut())
        else {
            return Err(Error::Shape);
        };
        root.participants.clear();
        root.flag = true;
        creation.encode(self.creation_content()?)?;
        Ok(creation)
    }

    /// The states that hold the participant when a cinematic mode is
    /// created (E1285, 16/16 vista and urbex creations: the
    /// `ParticipantSequenceSpawnerGameModeState` and the
    /// `ParticipantState`), and the final state its end enters.
    pub fn cinematic_states(&self, key: u32) -> Option<(BTreeSet<usize>, usize, usize)> {
        let mode = self.modes.get(&key)?;
        let fields = &mode.game_mode.layout.fields;
        let index = |class: &str| fields.iter().position(|f| f.class == class);
        let spawner = index("ParticipantSequenceSpawnerGameModeStateEntityData")?;
        let held = index("ParticipantStateEntityData")?;
        Some((
            BTreeSet::from([spawner, held]),
            spawner,
            mode.game_mode.lifecycle.final_state,
        ))
    }

    pub fn held_goals(
        &self,
        key: u32,
        states: &BTreeSet<usize>,
    ) -> Result<Vec<nfs_world::replication::Initial>, Error> {
        crate::event_logic::scripted_goals(&self.get(key)?.game_mode.lifecycle.bindings, states)
    }

    /// The sequence of the cinematic state, owned by the live sequence
    /// manager and bound to this instance of the mode.
    pub fn sequence_creation(
        &self,
        key: u32,
        world: &World,
        participant: u16,
        game_mode: u16,
    ) -> Result<Option<Creation>, Error> {
        let mode = self.get(key)?;
        let Some((_, spawner, _)) = self.cinematic_states(key) else {
            return Ok(None);
        };
        let mut candidates = mode
            .sequences
            .iter()
            .filter(|sequence| sequence.spawner == Some(spawner));
        let Some(sequence) = candidates.next() else {
            return Ok(None);
        };
        if candidates.next().is_some() {
            return Err(Error::Shape);
        }
        let manager = world
            .scene_endpoint(sequence.manager.0, sequence.manager.1)
            .ok_or(Error::UnknownObject)?;
        let layout = &sequence.layout;
        let shape = nfs_world::sequences::authored::Blueprint::new(
            layout.asset,
            layout.sub_id,
            layout.bus_count,
            &layout.fields.iter().map(|f| f.kind).collect::<Vec<_>>(),
        )?;
        let creation = shape.creation(
            nfs_world::sequences::authored::Instance {
                manager,
                number: nfs_world::sequences::authored::live_sequences(world, manager),
                participant,
            },
            |index| {
                Self::bound(
                    mode,
                    world,
                    layout.fields[index].binding.ok_or(Error::Unsupported)?,
                    Some(game_mode),
                )
            },
        )?;
        creation.encode(self.creation_content()?)?;
        Ok(Some(creation))
    }

    /// The spot's game mode with the participant in `members`.
    pub fn game_mode_holding(
        &self,
        key: u32,
        world: &World,
        participant: u16,
        start_seconds: f64,
        members: BTreeSet<usize>,
    ) -> Result<Creation, Error> {
        let mode = self.get(key)?;
        let layout = &mode.game_mode.layout;
        let mut bindings = [(0, 0); 3];
        for (slot, &(content_key, serializer)) in mode.game_mode.root_bindings.iter().enumerate() {
            bindings[slot] = world
                .scene_endpoint(content_key, serializer)
                .ok_or(Error::UnknownObject)?;
        }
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
                members,
                laps: 1,
                waypoints: vec![],
                values: Default::default(),
            },
            |index| {
                let binding = layout.fields[index].binding.ok_or(Error::Unsupported)?;
                Self::bound(mode, world, binding, None)
            },
        )?;
        creation.encode(self.creation_content()?)?;
        Ok(creation)
    }

    /// The index of `blueprint` among the spot's launched logics.
    pub fn logic_index(&self, key: u32, blueprint: &str) -> Option<usize> {
        self.modes
            .get(&key)?
            .logics
            .iter()
            .position(|l| l.layout.blueprint == blueprint)
    }

    /// A launched logic of the spot, owned by the spot scene or by the game
    /// mode, with the synchronized values `value` gives.
    pub(crate) fn logic(
        &self,
        key: u32,
        index: usize,
        world: &World,
        participant: u16,
        game_mode: Option<u16>,
        value: &dyn Fn(usize, &Field) -> Option<Value>,
    ) -> Result<Creation, Error> {
        use nfs_content::events::activities::LogicOwner;
        let mode = self.get(key)?;
        let logic = mode.logics.get(index).ok_or(Error::Bound)?;
        let owner = match logic.owner {
            LogicOwner::Scene => world
                .scene(mode.scene_content_key)
                .ok_or(Error::UnknownObject)?,
            _ => game_mode.ok_or(Error::Shape)?,
        };
        let creation = crate::event_logic::logic_creation(
            &logic.layout,
            owner,
            participant,
            |binding| Self::bound(mode, world, binding, game_mode),
            value,
        )?;
        creation.encode(self.creation_content()?)?;
        Ok(creation)
    }
    pub fn layout(&self, key: u32, index: usize) -> Option<&Layout> {
        self.modes.get(&key)?.logics.get(index).map(|l| &l.layout)
    }

    /// The launcher learns its game mode (method 4 with the reference).
    pub fn launcher_call(&self, key: u32, world: &World, game_mode: u16) -> Result<Call, Error> {
        let mode = self.get(key)?;
        let (scene, selector) = world
            .scene_endpoint(mode.scene_content_key, mode.launcher)
            .ok_or(Error::UnknownObject)?;
        crate::event_logic::call(world, scene, selector, 4, Some(game_mode), Arguments::None)
    }

    /// A call on serializer `index` of the live game mode.
    pub fn mode_call(
        &self,
        key: u32,
        world: &World,
        game_mode: u16,
        index: usize,
        method: u32,
        reference: Option<u16>,
    ) -> Result<Call, Error> {
        let mode = self.get(key)?;
        let selector = crate::event_logic::selector(&mode.game_mode.layout, index)?;
        crate::event_logic::call(
            world,
            game_mode,
            selector,
            method,
            reference,
            Arguments::None,
        )
    }

    /// The mode's initial state (its participants at creation) and the state
    /// its first transition leads to.
    pub fn states(&self, key: u32) -> Option<(usize, Option<usize>)> {
        let lifecycle = &self.modes.get(&key)?.game_mode.lifecycle;
        let next = lifecycle
            .transitions
            .iter()
            .find(|t| t.sources.iter().any(|s| s.serializer == lifecycle.initial))
            .and_then(|t| t.target)
            .map(|t| t.serializer);
        Some((lifecycle.initial, next))
    }
}

#[cfg(test)]
pub(crate) mod tests;
