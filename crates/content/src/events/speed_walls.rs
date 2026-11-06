// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The installed speed walls (`gameplay/speedwallshapecontainer`): each
//! `SpeedWallAsset`'s category, game modes and authored `Stats`.
//!
//! The stat specifications decide each wall's row layout
//! (`nfs_services::speedwall::Layout::from_stats`). E1288: the twelve
//! installed assets name four stat sets, and every official `2050/20` row of
//! 23 captures carries its category's set.
use crate::{Error, assets::AssetIndex, graph::bad};
use nfs_frostbite::ebx::{Object, Value};
use nfs_services::speedwall::{
    MAX_ROWS, StatKind, StatSpec, UpdateMethod,
    records::{MAX_STAT_NAME_BYTES, MAX_STATS},
};
use std::collections::{BTreeMap, BTreeSet};

const CONTAINER: &str = "gameplay/speedwallshapecontainer";

/// One authored stat (`SpeedWallDataProperty`). `AlwaysHigh`, `AlwaysLow`,
/// `Decrement` and unnamed update methods are refused: no installed wall
/// uses them and no row rule models them.
fn stat(value: &Value) -> Result<StatSpec, Error> {
    let fields = value.as_fields().ok_or_else(|| bad("speed wall stat"))?;
    let text = |name: &str| {
        fields
            .get(name)
            .and_then(Value::as_str)
            .filter(|s| s.len() <= MAX_STAT_NAME_BYTES && !s.contains('\0'))
            .ok_or_else(|| bad("speed wall stat text"))
    };
    let flag = |name: &str| {
        fields
            .get(name)
            .and_then(Value::as_bool)
            .ok_or_else(|| bad("speed wall stat flag"))
    };
    let name = text("StatName")?;
    if name.is_empty() {
        return Err(bad("speed wall stat name"));
    }
    let kind = match fields.get("DataType").and_then(Value::as_enum_name) {
        Some("SpeedWallDataType_Integer") => StatKind::Integer,
        Some("SpeedWallDataType_Float") => StatKind::Float,
        Some("SpeedWallDataType_String") => StatKind::String,
        _ => return Err(bad("speed wall stat type")),
    };
    let update = match fields.get("UpdateMethod").and_then(Value::as_enum_name) {
        Some("SpeedWallDataUpdateMethod_Set") => UpdateMethod::Set,
        Some("SpeedWallDataUpdateMethod_High") => UpdateMethod::High,
        Some("SpeedWallDataUpdateMethod_Low") => UpdateMethod::Low,
        Some("SpeedWallDataUpdateMethod_Increment") => UpdateMethod::Increment,
        _ => return Err(bad("speed wall stat update method")),
    };
    Ok(StatSpec {
        name: name.to_owned(),
        kind,
        update,
        default: text("DefaultValue")?.to_owned(),
        ranked: flag("IsRankedStat")?,
        secondary: flag("IsSecondaryRankedStat")?,
    })
}

/// A wall's authored `Stats` list, at most [`MAX_STATS`] entries.
pub(crate) fn stats(value: Option<&Value>) -> Result<Vec<StatSpec>, Error> {
    value
        .and_then(Value::as_array)
        .filter(|a| a.len() <= MAX_STATS)
        .ok_or_else(|| bad("speed wall stats"))?
        .iter()
        .map(stat)
        .collect()
}

/// Record `category`'s stats. A category listed again must list the same
/// stats; two different lists for one category are ambiguous and refused.
pub(crate) fn add_category(
    walls: &mut BTreeMap<String, Vec<StatSpec>>,
    category: &str,
    stats: Vec<StatSpec>,
) -> Result<(), Error> {
    match walls.get(category) {
        Some(known) if *known != stats => Err(bad("speed wall category with two stat lists")),
        Some(_) => Ok(()),
        None => {
            walls.insert(category.to_owned(), stats);
            Ok(())
        }
    }
}

fn category(object: &Object) -> Result<&str, Error> {
    object
        .fields
        .get("CategoryName")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= 128)
        .ok_or_else(|| bad("speed wall category"))
}

impl AssetIndex {
    /// Every installed `SpeedWallAsset` with the lower-case game-mode asset
    /// names it lists, in container order.
    pub(super) fn speed_wall_assets(&mut self) -> Result<Vec<(Object, Vec<String>)>, Error> {
        let container = self
            .assets
            .objects(CONTAINER)?
            .first()
            .cloned()
            .ok_or_else(|| bad("speed wall container"))?;
        let walls = container
            .fields
            .get("SpeedWallData")
            .and_then(Value::as_array)
            .filter(|a| a.len() <= 256)
            .ok_or_else(|| bad("speed wall list"))?
            .to_vec();
        let mut found = Vec::new();
        for wall in &walls {
            let pointer = wall.as_pointer().ok_or_else(|| bad("speed wall pointer"))?;
            let Some(key) = self.assets.target(CONTAINER, pointer)? else {
                continue;
            };
            let object = self
                .assets
                .objects(&key.0)?
                .get(key.1)
                .cloned()
                .ok_or_else(|| bad("speed wall index"))?;
            if object.class != "SpeedWallAsset" {
                return Err(bad("speed wall class"));
            }
            let ids = object
                .fields
                .get("GameModeIds")
                .and_then(Value::as_array)
                .filter(|a| a.len() <= 1024)
                .ok_or_else(|| bad("speed wall game modes"))?;
            let mut modes = Vec::new();
            for id in ids {
                let pointer = id.as_pointer().ok_or_else(|| bad("game mode pointer"))?;
                if let Some(mode) = self.assets.target(&key.0, pointer)? {
                    modes.push(mode.0);
                }
            }
            found.push((object, modes));
        }
        Ok(found)
    }

    /// Every (lower-case game-mode asset, category) pair the installed speed
    /// walls name, in container order.
    pub(super) fn speed_wall_categories(&mut self) -> Result<Vec<(String, String)>, Error> {
        let mut found = Vec::new();
        for (object, modes) in self.speed_wall_assets()? {
            if modes.is_empty() {
                continue;
            }
            let category = category(&object)?;
            found.extend(modes.into_iter().map(|mode| (mode, category.to_owned())));
        }
        Ok(found)
    }

    /// The authored `Stats` of every installed speed-wall category (E1288:
    /// `SpeedWallDataProperty` name, data type, default, update method and
    /// ranked flags). Refused when a category lists two different stat sets
    /// or when the walls an account can fill, two rows each, exceed the
    /// account's row bound (`2 x` distinct non-narrative game modes must not
    /// exceed `nfs_services::speedwall::MAX_ROWS`; narrative variants record
    /// under their standard event, E1280).
    pub fn speed_wall_stats(&mut self) -> Result<BTreeMap<String, Vec<StatSpec>>, Error> {
        let mut walls = BTreeMap::new();
        let mut modes = BTreeSet::new();
        for (object, names) in self.speed_wall_assets()? {
            let category = category(&object)?.to_owned();
            add_category(&mut walls, &category, stats(object.fields.get("Stats"))?)?;
            modes.extend(names.into_iter().filter(|m| !m.ends_with("_nar")));
        }
        if modes.len().saturating_mul(2) > MAX_ROWS {
            return Err(bad("installed speed walls exceed the account row bound"));
        }
        Ok(walls)
    }
}

#[cfg(test)]
mod tests;
