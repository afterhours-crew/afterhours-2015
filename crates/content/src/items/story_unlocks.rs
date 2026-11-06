// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Story reward parts authored per mission chapter (E1288 story rewards).
//!
//! Each chapter grant is one `UnlockItemTransactionEntityData` whose only
//! event input is `CompareBool.OnTrue -> PerformTransaction`; the CompareBool
//! (`TriggerOnPropertyChange`, not `TriggerOnStart`) reads one race
//! objective's `Completed` property. A completed objective therefore grants
//! once, when it completes, and never again at load. The official grant is a
//! shop offer: an ownerless PURCHASABLE record of the definition (E1026 flow 9
//! 269.891/809.698/1,677.601 s: Items change notifications with one state-4
//! record each). Any other wiring is refused; the one known non-part source,
//! the build04 icon car fired from a prefab output, is a named exclusion.
use crate::{
    Error,
    graph::{Graph, Site, Source, bad},
};
use nfs_frostbite::ebx::{Object, Pointer, Value};
use nfs_world_core::items::DefinitionClass;
use std::collections::BTreeSet;

const TRANSACTION: &str = "UnlockItemTransactionEntityData";
/// `UnlockItemTransactionEntity` input event `PerformTransaction`.
const PERFORM: u32 = 0xa939_2790;
/// `CompareBoolEntityData` output event `OnTrue`.
const ON_TRUE: u32 = (-1_433_512_622i32) as u32;
/// `CompareBoolEntityData` property `Bool`.
const BOOL: u32 = 2_088_812_747;
/// `RaceObjectiveEntityData` property `Completed`.
const COMPLETED: u32 = 1_514_830_046;
const MAX_CHAPTERS: usize = 64;
const MAX_PER_CHAPTER: usize = 32;
/// The installed icon-car grant of build04 is fired by a prefab output, not
/// by an objective completion, and grants a car, not a part offer.
const VEHICLE_EXCLUSION: &str = "gameplay/progression/missionchapters/build04";

/// One authored story grant: completing `objective` offers `definition`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoryUnlock {
    pub chapter: String,
    /// The objective's `StableUniqueId64`.
    pub objective: u64,
    pub definition: [u8; 16],
    /// Index of the granting event edge in the chapter's connection table.
    pub order: u16,
}

fn flag(object: &Object, name: &str) -> Result<bool, Error> {
    object
        .fields
        .get(name)
        .and_then(Value::as_bool)
        .ok_or_else(|| bad("story unlock flag"))
}
fn word(object: &Object, name: &str) -> Result<u32, Error> {
    object
        .fields
        .get(name)
        .and_then(Value::bits32)
        .ok_or_else(|| bad("story unlock integer"))
}
fn id(fields: &nfs_frostbite::ebx::Fields, name: &str) -> Option<u32> {
    fields
        .get(name)
        .and_then(Value::as_fields)
        .and_then(|f| f.get("Id"))
        .and_then(Value::bits32)
}

/// The part definition a story grant offers. The installed metadata names
/// the story as its unlock condition and no REP level.
fn part(object: &Object) -> Result<[u8; 16], Error> {
    let empty = |name: &str| -> Result<bool, Error> {
        object
            .fields
            .get(name)
            .and_then(Value::as_array)
            .map(<[Value]>::is_empty)
            .ok_or_else(|| bad("story unlock item list"))
    };
    if !DefinitionClass::from_name(&object.class).is_some_and(nfs_services::purchase::part_class)
        || word(object, "Quantity")? != 1
        || flag(object, "Purchasable")?
        || !flag(object, "RequiresOwner")?
        || flag(object, "UsesScope")?
        || flag(object, "Deprecated")?
        || word(object, "UnlocksAtRepLevel")? != 0
        || !object
            .fields
            .get("UnlockCriteriaDescriptionID")
            .and_then(Value::as_str)
            .is_some_and(|s| s.starts_with("ID_UNLOCKED_THROUGH_"))
        || !empty("SubItems")?
        || !empty("AdditionalItems")?
    {
        return Err(bad(&format!(
            "story unlock {} is not a story-only part offer",
            object.class
        )));
    }
    object.guid.ok_or_else(|| bad("story unlock GUID"))
}

pub(crate) fn story_unlocks<S: Source>(
    source: &mut S,
    chapters: &[&str],
    stable: u32,
) -> Result<Vec<StoryUnlock>, Error> {
    if chapters.len() > MAX_CHAPTERS {
        return Err(bad("story unlock chapter bound"));
    }
    let mut graph = Graph::new(source);
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for &chapter in chapters {
        let nodes = graph.read(Site::root(chapter))?;
        let mut rows = Vec::new();
        for node in nodes.iter().filter(|n| n.object.class == TRANSACTION) {
            let bus = graph.source.object(&node.site.bus)?;
            let table = bus
                .fields
                .get("EventConnections")
                .and_then(Value::as_array)
                .ok_or_else(|| bad("story unlock event table"))?;
            if table.len() > crate::scenes::MAX_GRAPH_OBJECTS {
                return Err(bad("story unlock event bound"));
            }
            let mut incoming = Vec::new();
            for (index, row) in table.iter().enumerate() {
                let fields = row
                    .as_fields()
                    .ok_or_else(|| bad("story unlock event row"))?;
                let target = fields
                    .get("Target")
                    .and_then(Value::as_pointer)
                    .ok_or_else(|| bad("story unlock event target"))?;
                if graph.source.target(&node.site.bus.0, target)?.as_ref() == Some(&node.site.key) {
                    incoming.push((index, fields.clone()));
                }
            }
            let item = node
                .object
                .fields
                .get("UnlockedItem")
                .and_then(Value::as_pointer)
                .filter(|p| matches!(p, Pointer::Import { .. }))
                .ok_or_else(|| bad("story unlock item reference"))?;
            let item = graph
                .pointer(&node.site.key.0, item)?
                .ok_or_else(|| bad("story unlock item target"))?;
            let item = graph.source.object(&item)?;
            if item.class == "RaceVehicleItemData" && chapter == VEHICLE_EXCLUSION {
                continue;
            }
            let [(index, edge)] = incoming.as_slice() else {
                return Err(bad("story unlock needs exactly one event input"));
            };
            if id(edge, "TargetEvent") != Some(PERFORM) || id(edge, "SourceEvent") != Some(ON_TRUE)
            {
                return Err(bad("story unlock event ports"));
            }
            let compare = graph
                .source
                .target(
                    &node.site.bus.0,
                    edge.get("Source")
                        .and_then(Value::as_pointer)
                        .ok_or_else(|| bad("story unlock event source"))?,
                )?
                .ok_or_else(|| bad("story unlock null source"))?;
            let compare = Site {
                key: compare,
                ..node.site.clone()
            };
            let object = graph.object(&compare)?;
            if object.class != "CompareBoolEntityData"
                || !flag(&object, "TriggerOnPropertyChange")?
                || flag(&object, "TriggerOnStart")?
            {
                return Err(bad("story unlock comparison policy"));
            }
            let sources = graph.property_sources(&compare, BOOL)?;
            let [objective] = sources.as_slice() else {
                return Err(bad("story unlock comparison needs one input"));
            };
            if objective.port != COMPLETED
                || graph.object(&objective.site)?.class != "RaceObjectiveEntityData"
            {
                return Err(bad("story unlock is not an objective completion"));
            }
            let objective =
                crate::chapter_notifications::stable(&mut graph, stable, &objective.site)?;
            let definition = part(&item)?;
            if !seen.insert((objective, definition)) {
                return Err(bad("duplicate story unlock"));
            }
            if rows.len() >= MAX_PER_CHAPTER {
                return Err(bad("story unlock chapter row bound"));
            }
            rows.push(StoryUnlock {
                chapter: chapter.to_owned(),
                objective,
                definition,
                order: u16::try_from(*index).map_err(|_| bad("story unlock order"))?,
            });
        }
        // Authored order: the event table's order, not the composition walk.
        rows.sort_by_key(|row| row.order);
        out.extend(rows);
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
