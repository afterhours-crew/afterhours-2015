// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! An event's pursuit instance game mode: its creation and its calls
//! (#409, lane inst; proposal
//! `specs/proposals/event-pursuit-instance-game-mode.md`).
//!
//! OBSERVED (mro-easy, time_trial_020_nar, world seconds): mode 6773 is
//! created at 2899.277, the host row after the time trial mode's, with the
//! root's value 1, the event mode's three Gameplay bindings, the racer as
//! the root's participant and in serializer 10
//! (BlockIfInExternalGameModeState); every other list is empty.
use super::{Content, selector};
use nfs_world::{
    game_mode::{Arguments, Call},
    replication::{Error, entity::creation::Creation, state::World},
};
use std::collections::{BTreeMap, BTreeSet};

/// The instance mode's three racer states (`nfs_content::events::instance_mode`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InstanceState {
    /// BlockIfInExternalGameModeState: the racer while the event's mode
    /// holds it.
    External,
    /// BlockIfInPursuitGameModeState: the racer while it is pursued.
    Pursuit,
    /// The mode's end state.
    End,
}

impl Content {
    /// The instance mode's creation for `participant`; None for an event
    /// whose start area has no instance launcher.
    pub fn instance_mode_creation(
        &self,
        world: &World,
        participant: u16,
        start_seconds: f64,
    ) -> Result<Option<Creation>, Error> {
        let Some(mode) = &self.event.instance_mode else {
            return Ok(None);
        };
        if !start_seconds.is_finite() || start_seconds < 0. {
            return Err(Error::Shape);
        }
        let layout = &mode.layout;
        let mut bindings = [(0, 0); 3];
        for (slot, &(key, serializer)) in mode.root_bindings.iter().enumerate() {
            bindings[slot] = world
                .scene_endpoint(key, serializer)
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
                members: BTreeSet::from([mode.external]),
                laps: 1,
                waypoints: Vec::new(),
                values: BTreeMap::new(),
            },
            |index| {
                let binding = layout.fields[index].binding.ok_or(Error::Unsupported)?;
                self.bound(world, binding, None)
            },
        )?;
        creation.encode(&self.creation)?;
        Ok(Some(creation))
    }

    /// The instance launcher learns its game mode: method 4 on the
    /// launcher's scene serializer with `[scene, mode]` (official 2900.077:
    /// `s3 m4` [253, 6773], ahead of the event launcher's own call).
    pub fn instance_launcher_call(&self, world: &World, mode: u16) -> Result<Call, Error> {
        let instance = self
            .event
            .instance_mode
            .as_ref()
            .ok_or(Error::Unsupported)?;
        let (scene, selector) = world
            .scene_endpoint(self.event.scene_content_key, instance.launcher)
            .ok_or(Error::UnknownObject)?;
        super::call(world, scene, selector, 4, Some(mode), Arguments::None)
    }

    /// Method 0 (add) or 1 (remove) of `participant` on one of the instance
    /// mode's racer states.
    pub fn instance_state_call(
        &self,
        world: &World,
        mode: u16,
        state: InstanceState,
        method: u32,
        participant: u16,
    ) -> Result<Call, Error> {
        let instance = self
            .event
            .instance_mode
            .as_ref()
            .ok_or(Error::Unsupported)?;
        let index = match state {
            InstanceState::External => instance.external,
            InstanceState::Pursuit => instance.pursuit,
            InstanceState::End => instance.end,
        };
        super::call(
            world,
            mode,
            selector(&instance.layout, index)?,
            method,
            Some(participant),
            Arguments::None,
        )
    }

    /// A call on the instance mode's root without a reference (method 1,
    /// leaving; method 7, end event).
    pub fn instance_root_call(&self, world: &World, mode: u16, method: u32) -> Result<Call, Error> {
        super::call(world, mode, 0, method, None, Arguments::None)
    }
}
