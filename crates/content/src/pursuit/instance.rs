// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! An event's pursuit instance (#409, lane-tt020b; research note "Pursuit
//! specification" §11.50): the PursuitHeatInstance range and the
//! instance's own CopSpawnPatrols of an event start area, read from the
//! event scene's SubWorldData connections.
//!
//! TRACED in the installed content (TT020_nar, `levels/genesis01/
//! district05_timetrials`; the layers' own connection lists are empty, so
//! every link of their objects is in the scene's SubWorldData):
//!
//! - a `PursuitHeatInstanceEntityData` links its field [`HEAT_LINK`]
//!   (`0x192280e2`) to a start area's (`gameplay/gamemodes/
//!   timetrialstartarea(set)`) interface input of the same id, which the
//!   start area links to its SimpleGameModeLauncher (target field 0). The
//!   instance's init registers its participant-group interface with that
//!   launcher under the same hash (0x1446321e0 -> 0x14405ce60, §11.46);
//!   the manager's range getter 0x14462dd20 returns the instance's range
//!   for a participant it holds;
//! - a `gameplay/gamemodes/instancegamemodelauncher` reference links its
//!   InstanceGameModeManager (field [`INSTANCE_LAUNCHER_LINK`]) to the same
//!   start area's launcher, and its `instancingcopdatachannel` output
//!   [`INSTANCE_PATROL_LINK`] to CopSpawnPatrols. Its instance game mode
//!   (`gameplay/gamemodes/instancegamemode`) holds a
//!   `gameplay/cops/copsinstanceprefab` whose own CopDispatchManager takes
//!   those patrols (its link 618946343 to the channel's 448629989) and
//!   reads `EnableRandomPatrolPositions` from the launcher's property
//!   [`RANDOM_POSITIONS`] (a BoolEntityData in the layer: false for
//!   TT020).
//!
//! A patrol's local index is its position among the scene's registered
//! CopSpawnPatrols (the route goal's local index, as for the `D?_Cops`
//! sub-levels; official TT020 cops 6866, 7067 and 7287 got
//! `TrafficGoal(68, 5373, 2 / 1 / 0)` with catalog count 3).
use super::{HeatRange, heat_range, slots};
use crate::{Error, assets::AssetIndex, graph::bad};
use nfs_frostbite::ebx::{Object, Value};

/// A PursuitHeatInstance's link to the start area's launcher.
pub const HEAT_LINK: u32 = 0x1922_80e2;
/// The InstanceGameModeManager's link to the start area's launcher (the
/// instance launcher's interface output 363429567).
pub const INSTANCE_LAUNCHER_LINK: u32 = 363_429_567;
/// The instance launcher's `instancingcopdatachannel` output naming its
/// CopSpawnPatrols.
pub const INSTANCE_PATROL_LINK: u32 = 448_629_989;
/// The instance launcher's `EnableRandomPatrolPositions` input
/// (`-1790598984`).
pub const RANDOM_POSITIONS: u32 = 0x9545_a0b8;
/// The instance launcher prefab.
pub const INSTANCE_LAUNCHER: &str = "gameplay/gamemodes/instancegamemodelauncher";
/// The instance launcher prefabs' name ending (`instancegamemodelauncher`; the
/// drags' `dragraceinstancegamemodelauncher` links its start area the same way).
const INSTANCE_LAUNCHER_SUFFIX: &str = "instancegamemodelauncher";
const PATROL_ENTITY: &str = "CopSpawnPatrolEntityData";
/// Bounds on one start area's instances and patrols.
const MAX_INSTANCES: usize = 8;
const MAX_PATROLS: usize = 64;

/// One of an instance's CopSpawnPatrols.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct InstancePatrol {
    /// The patrol's layer object (`(asset, object)`).
    pub asset: String,
    pub object: usize,
    /// Its serializer in the event scene: the client's patrol request
    /// (`[scene, player]` method 0, official TT020 `s6`, `s12`, `s7`) is a
    /// call on it.
    pub serializer: usize,
    pub patrol: slots::Patrol,
}

/// An event start area's pursuit instance.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EventInstance {
    /// The range every PursuitHeatInstance linked to the start area gives
    /// (they must agree); None without one.
    pub range: Option<HeatRange>,
    /// The instance's CopDispatchManager's patrols, in link order.
    pub patrols: Vec<InstancePatrol>,
    /// The instance's `EnableRandomPatrolPositions`.
    pub random_positions: bool,
    /// The scene's registered CopSpawnPatrols (the route goal's catalog
    /// count).
    pub patrol_count: u16,
}

fn field_id(value: Option<&Value>) -> Result<u32, Error> {
    match value {
        Some(Value::Int32(v)) => Ok(*v as u32),
        Some(Value::UInt32(v)) => Ok(*v),
        _ => Err(bad("pursuit instance connection field")),
    }
}

/// One connection of a SubWorldData: source, source field, target, target
/// field.
type Connection = ((String, usize), u32, (String, usize), u32);
/// An instance launcher prefab reference and the start area it links.
pub type LauncherLink = ((String, usize), (String, usize));

impl AssetIndex {
    fn scene_connections(&mut self, scene: &str, list: &str) -> Result<Vec<Connection>, Error> {
        let root = self
            .assets
            .objects(scene)?
            .first()
            .cloned()
            .filter(|o| o.class == "SubWorldData")
            .ok_or_else(|| bad("pursuit instance scene sub-world"))?;
        let links = root
            .fields
            .get(list)
            .and_then(Value::as_array)
            .ok_or_else(|| bad("pursuit instance scene connections"))?
            .to_vec();
        let mut out = Vec::with_capacity(links.len());
        for link in links {
            let link = link
                .as_fields()
                .ok_or_else(|| bad("pursuit instance connection"))?;
            let mut end = |name: &str| -> Result<Option<(String, usize)>, Error> {
                let pointer = link
                    .get(name)
                    .and_then(Value::as_pointer)
                    .ok_or_else(|| bad("pursuit instance connection end"))?;
                self.assets.target(scene, pointer)
            };
            let (Some(source), Some(target)) = (end("Source")?, end("Target")?) else {
                continue;
            };
            out.push((
                source,
                field_id(link.get("SourceFieldId"))?,
                target,
                field_id(link.get("TargetFieldId"))?,
            ));
        }
        Ok(out)
    }

    fn object_at(&mut self, key: &(String, usize)) -> Result<Object, Error> {
        self.assets
            .objects(&key.0)?
            .get(key.1)
            .cloned()
            .ok_or_else(|| bad("pursuit instance object"))
    }

    /// Every instance launcher prefab reference of `scene` with the start
    /// area its InstanceGameModeManager links ([`INSTANCE_LAUNCHER_LINK`] into
    /// the start area's [`HEAT_LINK`]), in connection order.
    pub fn instance_launcher_links(&mut self, scene: &str) -> Result<Vec<LauncherLink>, Error> {
        Ok(self
            .scene_connections(scene, "LinkConnections")?
            .into_iter()
            .filter(|(_, source, _, target)| {
                (*source, *target) == (INSTANCE_LAUNCHER_LINK, HEAT_LINK)
            })
            .map(|(launcher, _, area, _)| (launcher, area))
            .collect())
    }

    /// The pursuit instance of the start area `start_area` (the start-area
    /// prefab reference of an event, `events::request::start_area`) in
    /// `scene`: None when no heat instance and no instance launcher links
    /// it.
    pub fn pursuit_event_instance(
        &mut self,
        scene: &str,
        start_area: &(String, usize),
    ) -> Result<Option<EventInstance>, Error> {
        let links = self.scene_connections(scene, "LinkConnections")?;
        let mut ranges = Vec::new();
        let mut launchers = Vec::new();
        for (source, source_field, target, target_field) in &links {
            if target != start_area {
                continue;
            }
            match (*source_field, *target_field) {
                (HEAT_LINK, HEAT_LINK) => {
                    // Only a heat instance's link gives a range; another
                    // linked entity of the launcher is not this module's.
                    let object = self.object_at(source)?;
                    if object.class == "PursuitHeatInstanceEntityData" {
                        ranges.push(heat_range(&object)?);
                    }
                }
                (INSTANCE_LAUNCHER_LINK, HEAT_LINK) => {
                    let launcher = self.object_at(source)?;
                    let blueprint = launcher
                        .fields
                        .get("Blueprint")
                        .and_then(Value::as_pointer)
                        .ok_or_else(|| bad("pursuit instance launcher blueprint"))?;
                    let (name, object) = self
                        .assets
                        .target(&source.0, blueprint)?
                        .ok_or_else(|| bad("null pursuit instance launcher blueprint"))?;
                    if launcher.class != "LogicPrefabReferenceObjectData"
                        || object != 0
                        || !name
                            .to_ascii_lowercase()
                            .ends_with(INSTANCE_LAUNCHER_SUFFIX)
                    {
                        return Err(bad("pursuit instance launcher"));
                    }
                    launchers.push(source.clone());
                }
                _ => {}
            }
        }
        if ranges.len() > MAX_INSTANCES || launchers.len() > 1 {
            return Err(bad("pursuit instance count"));
        }
        let range = match ranges.split_first() {
            None => None,
            Some((first, rest)) if rest.iter().all(|r| r == first) => Some(*first),
            Some(_) => return Err(bad("pursuit heat instances disagree")),
        };
        let Some(launcher) = launchers.pop() else {
            return Ok(range.map(|range| EventInstance {
                range: Some(range),
                patrols: Vec::new(),
                random_positions: false,
                patrol_count: 0,
            }));
        };
        let registered = self.registered_objects(scene, PATROL_ENTITY)?;
        let patrol_count = u16::try_from(registered.len())
            .ok()
            .filter(|&n| usize::from(n) <= MAX_PATROLS * 4)
            .ok_or_else(|| bad("pursuit instance patrol count"))?;
        let bindings = self.scene_bindings(scene)?;
        let mut patrols = Vec::new();
        for (source, source_field, target, target_field) in &links {
            if *source != launcher || *source_field != INSTANCE_PATROL_LINK {
                continue;
            }
            // A link into another entity's field passes the patrols on (sprint
            // 016's and 024's LinkedSchematicChannelRelays, target field
            // 966371923 / -1138696718); the manager's own slots are the
            // patrols linked whole (target field 0).
            if *target_field != 0 {
                continue;
            }
            if self.object_at(target)?.class != PATROL_ENTITY {
                return Err(bad("pursuit instance patrol class"));
            }
            let local_index = registered
                .iter()
                .position(|r| r == target)
                .and_then(|i| u16::try_from(i).ok())
                .ok_or_else(|| bad("pursuit instance patrol not registered"))?;
            if patrols
                .iter()
                .any(|p: &InstancePatrol| p.patrol.local_index == local_index)
                || patrols.len() >= MAX_PATROLS
            {
                return Err(bad("pursuit instance patrols"));
            }
            let (required_heat, auto_spawn, samples) = self.cop_patrol(target)?;
            let mut serializers = bindings
                .iter()
                .filter(|b| b.asset == target.0 && b.object == target.1)
                .map(|b| b.serializer);
            let serializer = match (serializers.next(), serializers.next()) {
                (Some(s), None) => s,
                _ => return Err(bad("pursuit instance patrol serializer")),
            };
            patrols.push(InstancePatrol {
                asset: target.0.clone(),
                object: target.1,
                serializer,
                patrol: slots::Patrol {
                    persona: self.cop_slot_persona(scene, target)?,
                    local_index,
                    required_heat,
                    auto_spawn,
                    samples,
                },
            });
        }
        // An instance launcher with no patrols (the drags') has no dispatch
        // manager input here; only a heat instance, if any, applies.
        if patrols.is_empty() {
            return Ok(range.map(|range| EventInstance {
                range: Some(range),
                patrols,
                random_positions: false,
                patrol_count,
            }));
        }
        // EnableRandomPatrolPositions: one property connection into the
        // launcher from a BoolEntityData's value; the prefab default
        // (copsinstanceprefab #1, true) without one.
        let mut random = Vec::new();
        for (source, _, target, target_field) in
            self.scene_connections(scene, "PropertyConnections")?
        {
            if target != launcher || target_field != RANDOM_POSITIONS {
                continue;
            }
            let value = self.object_at(&source)?;
            if value.class != "BoolEntityData" {
                return Err(bad("pursuit instance random positions source"));
            }
            random.push(
                value
                    .fields
                    .get("DefaultValue")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| bad("pursuit instance random positions value"))?,
            );
        }
        let random_positions = match random.as_slice() {
            [] => true,
            [value] => *value,
            _ => return Err(bad("pursuit instance random positions")),
        };
        Ok(Some(EventInstance {
            range,
            patrols,
            random_positions,
            patrol_count,
        }))
    }
}
