// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The REP level achievements of the installed level calculator.
//!
//! `gameplay/scoring/replevelcalculationlogic` compares the participant's
//! REP level with authored bounds whenever a score keeper's value changes;
//! each bound reached fires its `AchievementEntityData`, and the host's
//! achievement manager then calls `awardAchievement` on the gameplay scene
//! with the entity's AchievementData (client trace 2026-12-11: host sender
//! `0x14468c450`, entity event handler `0x14468d2a0`, client delegate
//! `0x144209e10`). This module reads the bounds, their order and the wire
//! identity of each AchievementData; it sends nothing.
use crate::{Error, assets::AssetIndex, graph::bad, world::StartupKind};
use nfs_frostbite::ebx::{Object, Pointer, Value};

const GAMEPLAY: &str = "levels/genesis01/gameplay";
const MANAGER: &str = "AchievementManagerEntityData";
const ENTITY: &str = "AchievementEntityData";
const DATA: &str = "AchievementData";
const COMPARE: &str = "CompareIntEntityData";
const SPLITTER: &str = "EventSplitterEntityData";
const LEVEL: &str = "SyncedIntEntityData";
/// The AchievementEntity's server event (the host handler compares its
/// event with `0x3d8955e3`).
const AWARD: u32 = 0x3d89_55e3;
/// The compare's output that every installed award connection leaves.
const REACHED: u32 = 2_088_727_237;
/// The compare's In.
const IN: u32 = 5_862_146;
/// The compare's A property.
const A: u32 = 177_636;
/// The asset reference's flat index is 12 bits wide (`messages::FLAT_BITS`).
const MAX_FLAT: usize = 1 << crate::messages::FLAT_BITS;
const MAX_AWARDS: usize = 16;

/// One bound of the calculator: the achievement awarded while the REP level
/// is at least `level`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LevelAward {
    pub level: i32,
    /// The AchievementData's flat index in the gameplay registry's range.
    pub flat: u16,
}

/// The calculator's awards in the order its event splitter fires them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LevelAwards {
    /// Startup bundle number of the gameplay registry.
    pub bundle: u16,
    /// Gameplay scene serializer of the achievement manager.
    pub manager: usize,
    pub awards: Vec<LevelAward>,
}

fn internal(fields: &nfs_frostbite::ebx::Fields, name: &str) -> Result<usize, Error> {
    match fields.get(name).and_then(Value::as_pointer) {
        Some(Pointer::Internal(index)) => Ok(index),
        _ => Err(bad("level achievement connection end")),
    }
}

fn id32(fields: &nfs_frostbite::ebx::Fields, name: &str) -> Result<u32, Error> {
    match fields.get(name) {
        Some(Value::Int32(n)) => Ok(*n as u32),
        Some(Value::UInt32(n)) => Ok(*n),
        Some(Value::Struct(inner)) => id32(inner, "Id"),
        _ => Err(bad("level achievement connection id")),
    }
}

fn rows<'a>(root: &'a Object, name: &str) -> Result<&'a [Value], Error> {
    root.fields
        .get(name)
        .and_then(Value::as_array)
        .ok_or_else(|| bad("level calculator connections"))
}

/// The calculator's bounds with the object index of the AchievementEntity
/// each one fires, in the order the event splitter fires the compares.
/// Strict: every AchievementEntity is the target of exactly one compare's
/// output, every such compare reads the same synchronized integer as its A
/// and is fired by the same splitter, and the bounds rise in that order.
pub(crate) fn level_steps(objects: &[Object]) -> Result<Vec<(i32, usize)>, Error> {
    let mut roots = objects
        .iter()
        .filter(|o| o.fields.get("EventConnections").is_some());
    let (Some(root), None) = (roots.next(), roots.next()) else {
        return Err(bad("level calculator root"));
    };
    let class = |index: usize| objects.get(index).map(|o| o.class.as_str());
    let mut events = Vec::new();
    for row in rows(root, "EventConnections")? {
        let fields = row
            .as_fields()
            .ok_or_else(|| bad("level calculator connection"))?;
        events.push((
            internal(fields, "Source")?,
            id32(fields, "SourceEvent")?,
            internal(fields, "Target")?,
            id32(fields, "TargetEvent")?,
        ));
    }
    // compare -> entity
    let mut fired: Vec<(usize, usize)> = Vec::new();
    for &(source, source_event, target, target_event) in &events {
        if class(target) != Some(ENTITY) {
            continue;
        }
        if target_event != AWARD
            || source_event != REACHED
            || class(source) != Some(COMPARE)
            || fired.iter().any(|&(c, e)| c == source || e == target)
        {
            return Err(bad("level achievement award connection"));
        }
        fired.push((source, target));
    }
    let entities = objects.iter().filter(|o| o.class == ENTITY).count();
    if fired.is_empty() || fired.len() != entities || fired.len() > MAX_AWARDS {
        return Err(bad("level achievement entities"));
    }
    let mut level = None;
    for row in rows(root, "PropertyConnections")? {
        let fields = row
            .as_fields()
            .ok_or_else(|| bad("level calculator connection"))?;
        let target = internal(fields, "Target")?;
        if !fired.iter().any(|&(c, _)| c == target) || id32(fields, "TargetFieldId")? != A {
            continue;
        }
        let source = internal(fields, "Source")?;
        if class(source) != Some(LEVEL) || level.is_some_and(|l| l != source) {
            return Err(bad("level achievement compare input"));
        }
        level = Some(source);
    }
    if level.is_none() {
        return Err(bad("level achievement compare input"));
    }
    let mut out: Vec<(i32, usize)> = Vec::new();
    let mut splitter = None;
    for &(source, _, target, target_event) in &events {
        let Some(&(_, entity)) = fired.iter().find(|&&(c, _)| c == target) else {
            continue;
        };
        if class(source) != Some(SPLITTER) {
            continue;
        }
        if target_event != IN || splitter.is_some_and(|s| s != source) {
            return Err(bad("level achievement splitter"));
        }
        splitter = Some(source);
        let bound = match objects[target].fields.get("B") {
            Some(Value::Int32(n)) if *n > 0 => *n,
            _ => return Err(bad("level achievement bound")),
        };
        if out.last().is_some_and(|&(previous, _)| previous >= bound) {
            return Err(bad("level achievement bound order"));
        }
        out.push((bound, entity));
    }
    if out.len() != fired.len() {
        return Err(bad("level achievement splitter"));
    }
    Ok(out)
}

impl AssetIndex {
    /// The installed REP level achievements and the manager that awards
    /// them (installed: bounds 10, 25, 50 and 70).
    pub fn level_achievements(&mut self) -> Result<LevelAwards, Error> {
        let objects = self.assets.objects(crate::reputation::CALCULATOR)?.to_vec();
        let steps = level_steps(&objects)?;
        let registered = self.registered_objects(GAMEPLAY, DATA)?;
        let mut awards = Vec::with_capacity(steps.len());
        for (level, entity) in steps {
            let pointer = objects[entity]
                .fields
                .get("AchievementAsset")
                .and_then(Value::as_pointer);
            let (name, data) = self.assets.resolve(pointer)?;
            if data.class != DATA {
                return Err(bad("level achievement asset class"));
            }
            let object = self
                .assets
                .objects(&name)?
                .iter()
                .position(|o| o.guid == data.guid)
                .ok_or_else(|| bad("level achievement asset object"))?;
            let flat = registered
                .iter()
                .position(|(partition, index)| {
                    *index == object && partition.eq_ignore_ascii_case(&name)
                })
                .filter(|flat| *flat < MAX_FLAT)
                .ok_or_else(|| bad("level achievement asset is not registered"))?;
            awards.push(LevelAward {
                level,
                flat: flat as u16,
            });
        }
        let level = self.identity.scenes.level.clone();
        let bundle = self
            .startup_entries(&level)?
            .iter()
            .position(|e| e.kind == StartupKind::SubLevel && e.name.eq_ignore_ascii_case(GAMEPLAY))
            .and_then(|i| u16::try_from(i + 1).ok())
            .filter(|bundle| *bundle <= 2047)
            .ok_or_else(|| bad("gameplay bundle is not loaded"))?;
        let mut managers = self
            .scene_bindings(GAMEPLAY)?
            .into_iter()
            .filter(|b| b.class == MANAGER);
        let (Some(manager), None) = (managers.next(), managers.next()) else {
            return Err(bad("gameplay achievement manager"));
        };
        Ok(LevelAwards {
            bundle,
            manager: manager.serializer,
            awards,
        })
    }
}

#[cfg(test)]
mod tests;
