// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Installed collectibles (E1129): the roster `gameplay/gamemetadata/collectibles`
//! and every authored spot in the level's sub-levels. A spot is the world part
//! that instantiates one of the four collectible prefabs, read together with
//! its server-side key string, the required count, the game-mode identity, the
//! awarded item and the persisted message; its position and extents come from
//! the sibling spatial part. The persistence key is the lower-cased djb2-xor of
//! the key string, as the server persistence entity derives it and as the
//! official collectible records carry it. Completion, rewards and presentation
//! belong to the caller.
use crate::{
    Error,
    assets::{AssetIndex, scene_key},
    world::StartupKind,
};
use nfs_frostbite::ebx::{Object, Pointer, Value};
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};

pub const FORMAT: &str = "nfs-collectible-content";
pub const VERSION: u64 = 1;
pub const ROSTER_ASSET: &str = "gameplay/gamemetadata/collectibles";
pub const MAX_ENTRIES: usize = 512;
pub const MAX_SPOTS: usize = 512;
const MAX_BYTES: u64 = 4 << 20;
const MAX_TEXT: usize = 256;
const MAX_LAYERS: usize = 256;
/// Prefab assets whose instance marks a spot, with the family each one serves.
const PREFABS: [(&str, Family); 4] = [
    ("gameplay/collectibles/donutprefab", Family::DriftSpot),
    ("gameplay/collectibles/vistaprefab", Family::Vista),
    ("gameplay/collectibles/donorcarprefab", Family::DonorCar),
    ("gameplay/collectibles/urbexprefab", Family::Urbex),
];

pub(crate) fn bad(message: &str) -> Error {
    Error::Content(format!("collectibles: {message}"))
}

/// The `CollectibleType` localization IDs of the installed roster.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Family {
    /// Donut spots (`ID_COLLECTIBLE_DRIFTSPOT`).
    DriftSpot,
    Vista,
    /// Donor cars, which award a part.
    DonorCar,
    Urbex,
    /// Roaming rival cars beaten in a challenge; no authored spot.
    BeatableCar,
}
impl Family {
    pub fn from_type(id: &str) -> Option<Self> {
        Some(match id {
            "ID_COLLECTIBLE_DRIFTSPOT" => Self::DriftSpot,
            "ID_COLLECTIBLES_VISTA" => Self::Vista,
            "ID_COLLECTIBLES_DONORCAR" => Self::DonorCar,
            "ID_COLLECTIBLES_URBEX" => Self::Urbex,
            "ID_COLLECTIBLES_BEATABLE_CAR" => Self::BeatableCar,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::DriftSpot => "drift_spot",
            Self::Vista => "vista",
            Self::DonorCar => "donor_car",
            Self::Urbex => "urbex",
            Self::BeatableCar => "beatable_car",
        }
    }
    fn from_name(name: &str) -> Option<Self> {
        [
            Self::DriftSpot,
            Self::Vista,
            Self::DonorCar,
            Self::Urbex,
            Self::BeatableCar,
        ]
        .into_iter()
        .find(|f| f.name() == name)
    }
}

/// The persistence key of a collectible: `CollectibleID` in `CollectiblesTable`
/// and `PKEY` of the menu record. The client's server persistence entity hashes
/// its key string with djb2-xor after lower-casing ASCII letters
/// (`ServerBoolPropertyPersistenceInterfaceEntity` init, RVA `0x46db30a`); the
/// 24 official records of E306 equal this hash of their roster IDs.
pub fn key(id: &str) -> u32 {
    nfs_frostbite::name_hash(id.to_ascii_lowercase().as_bytes())
}

/// One roster entry of `CollectibleMetaDataCollection`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub id: String,
    pub family: Family,
    pub key: u32,
    /// `CollectibleName`, a localization ID.
    pub name: String,
    /// Definition GUID of the awarded item (donor cars).
    pub awarded_item: Option<[u8; 16]>,
    /// Vehicle item definition of a beatable car.
    pub vehicle: Option<[u8; 16]>,
    pub persona: Option<String>,
}

/// The persisted phone message a donor car sends when collected.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Message {
    pub hash: u32,
    pub title: String,
    pub body: String,
    pub persisted: bool,
}

/// One authored spot: a prefab instance in a sub-level with its trigger area.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub id: String,
    pub key: u32,
    pub family: Family,
    /// Sub-level bundle name as the installation spells it.
    pub scene: String,
    pub scene_key: u32,
    /// Trigger-area translation and half extents in world units.
    pub position: [f32; 3],
    pub half_extents: [f32; 3],
    /// Donuts (or other units) the participant logic requires; 1 when the
    /// part authors none.
    pub required: u32,
    /// `GameModeId.IdHash` of the spot's event details.
    pub game_mode: Option<u32>,
    pub awarded_item: Option<[u8; 16]>,
    pub message: Option<Message>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub entries: Vec<Entry>,
    pub spots: Vec<Spot>,
}

fn field<'a>(o: &'a Object, name: &str) -> Result<&'a Value, Error> {
    o.fields
        .get(name)
        .ok_or_else(|| bad(&format!("missing {}.{name}", o.class)))
}
fn text(o: &Object, name: &str) -> Result<String, Error> {
    field(o, name)?
        .as_str()
        .filter(|s| s.len() <= MAX_TEXT && !s.contains('\0'))
        .map(str::to_owned)
        .ok_or_else(|| bad(&format!("text {}.{name}", o.class)))
}
fn number(v: &Value) -> Result<f32, Error> {
    match v {
        Value::Float32(n) if n.is_finite() && n.abs() <= 1_000_000. => Ok(*n),
        _ => Err(bad("finite float")),
    }
}
fn vector(v: &Value) -> Result<[f32; 3], Error> {
    let f = v.as_fields().ok_or_else(|| bad("vector"))?;
    let mut out = [0.; 3];
    for (i, k) in ["x", "y", "z"].into_iter().enumerate() {
        out[i] = number(f.get(k).ok_or_else(|| bad("vector field"))?)?;
    }
    Ok(out)
}
fn bits32(v: &Value) -> Result<u32, Error> {
    match v {
        Value::Int32(n) => Ok(*n as u32),
        Value::UInt32(n) => Ok(*n),
        _ => Err(bad("32-bit integer")),
    }
}
fn realm(o: &Object) -> Option<&str> {
    o.fields.get("Realm").and_then(Value::as_enum_name)
}
fn pointer(o: &Object, name: &str) -> Result<Option<Pointer>, Error> {
    let p = field(o, name)?
        .as_pointer()
        .ok_or_else(|| bad(&format!("pointer {}.{name}", o.class)))?;
    Ok(if p == Pointer::Null { None } else { Some(p) })
}
fn optional_text(s: String) -> Option<String> {
    if s.is_empty() { None } else { Some(s) }
}

fn roster(index: &mut AssetIndex) -> Result<Vec<Entry>, Error> {
    let objects = index.assets.objects(ROSTER_ASSET)?.to_vec();
    let root = objects
        .first()
        .filter(|o| o.class == "CollectibleMetaDataCollection")
        .ok_or_else(|| bad("missing roster collection"))?;
    let references = field(root, "Collectibles")?
        .as_array()
        .filter(|a| a.len() <= MAX_ENTRIES)
        .ok_or_else(|| bad("roster size"))?;
    let mut entries = Vec::new();
    let mut ids = BTreeSet::new();
    for reference in references {
        let Some(Pointer::Internal(i)) = reference.as_pointer() else {
            return Err(bad("roster reference"));
        };
        let o = objects
            .get(i)
            .filter(|o| o.class == "CollectibleMetaData")
            .ok_or_else(|| bad("roster entry class"))?;
        let id = text(o, "Id")?;
        let family = Family::from_type(&text(o, "CollectibleType")?)
            .ok_or_else(|| bad(&format!("unknown collectible type of {id}")))?;
        if id.is_empty() || !ids.insert(id.to_ascii_lowercase()) {
            return Err(bad("roster id"));
        }
        let guid = |index: &mut AssetIndex, name: &str| -> Result<Option<[u8; 16]>, Error> {
            pointer(o, name)?
                .map(|p| {
                    let (_, target) = index.assets.resolve(Some(p))?;
                    if !target.class.ends_with("ItemData") {
                        return Err(bad(&format!("{name} is not an item")));
                    }
                    target.guid.ok_or_else(|| bad("unexported item"))
                })
                .transpose()
        };
        let awarded_item = guid(index, "AwardedItem")?;
        let vehicle = guid(index, "AssociatedVehicle")?;
        if (family == Family::DonorCar) != awarded_item.is_some()
            || (family == Family::BeatableCar) != vehicle.is_some()
        {
            return Err(bad(&format!("rewards of {id} do not match its family")));
        }
        entries.push(Entry {
            key: key(&id),
            name: text(o, "CollectibleName")?,
            persona: optional_text(text(o, "AssociatedPersonaName")?),
            id,
            family,
            awarded_item,
            vehicle,
        });
    }
    Ok(entries)
}

struct Layer {
    asset: String,
    name: String,
    objects: Vec<Object>,
}
fn layers(index: &mut AssetIndex, scene: &str) -> Result<Vec<Layer>, Error> {
    let references: Vec<_> = index
        .assets
        .objects(scene)?
        .iter()
        .filter(|o| o.class == "WorldPartReferenceObjectData")
        .map(|o| o.fields.get("Blueprint").and_then(Value::as_pointer))
        .collect();
    if references.len() > MAX_LAYERS {
        return Err(bad("layer count"));
    }
    let mut out = Vec::new();
    for reference in references {
        let (asset, _) = index.assets.resolve(reference)?;
        let objects = index.assets.objects(&asset)?.to_vec();
        let name = objects
            .first()
            .filter(|o| o.class == "WorldPartData")
            .map(|o| text(o, "Name"))
            .transpose()?
            .unwrap_or_default();
        out.push(Layer {
            asset,
            name,
            objects,
        });
    }
    Ok(out)
}

/// The prefab family a world part instantiates, if any.
fn family_of(index: &mut AssetIndex, layer: &Layer) -> Result<Option<Family>, Error> {
    let mut found = None;
    for o in &layer.objects {
        if o.class != "LogicPrefabReferenceObjectData" {
            continue;
        }
        let (asset, _) = index.assets.resolve(pointer(o, "Blueprint")?)?;
        let family = PREFABS
            .iter()
            .find(|(name, _)| asset.eq_ignore_ascii_case(name))
            .map(|(_, f)| *f);
        if let Some(family) = family
            && found.replace(family).is_some()
        {
            return Err(bad(&format!("two collectible prefabs in {}", layer.name)));
        }
    }
    Ok(found)
}

/// Interface field of a prefab or trigger instance that receives the spot's
/// server key string, and the prefab's `Collected` output: the sub-world's
/// property connections wire them for every family (E1129). Donor cars wire
/// the key straight into the trigger-area instance; the other families wire
/// it into the prefab instance, whose `Collected` output reaches the trigger.
const KEY_INPUT: u32 = 525_378_295;
const COLLECTED_OUTPUT: u32 = 244_477_018;
const MAX_CONNECTIONS: usize = 100_000;

/// Translation and half extents of a trigger area.
type Area = ([f32; 3], [f32; 3]);

struct Connection {
    source: Pointer,
    target: Pointer,
    source_field: u32,
    target_field: u32,
}
fn connections(root: &Object) -> Result<Vec<Connection>, Error> {
    let Some(rows) = root.fields.get("PropertyConnections") else {
        return Ok(Vec::new());
    };
    rows.as_array()
        .filter(|a| a.len() <= MAX_CONNECTIONS)
        .ok_or_else(|| bad("connection count"))?
        .iter()
        .map(|row| {
            let f = row.as_fields().ok_or_else(|| bad("connection row"))?;
            let pointer = |name: &str| {
                f.get(name)
                    .and_then(Value::as_pointer)
                    .ok_or_else(|| bad("connection pointer"))
            };
            let port = |name: &str| bits32(f.get(name).ok_or_else(|| bad("connection port"))?);
            Ok(Connection {
                source: pointer("Source")?,
                target: pointer("Target")?,
                source_field: port("SourceFieldId")?,
                target_field: port("TargetFieldId")?,
            })
        })
        .collect()
}

/// The object a sub-world connection endpoint names, with its asset.
fn endpoint(
    index: &mut AssetIndex,
    scene: &str,
    pointer: Pointer,
) -> Result<(String, Object), Error> {
    let (asset, i) = index
        .assets
        .target(scene, pointer)?
        .ok_or_else(|| bad("null connection endpoint"))?;
    let object = index
        .assets
        .objects(&asset)?
        .get(i)
        .cloned()
        .ok_or_else(|| bad("connection endpoint"))?;
    Ok((asset, object))
}

/// Translation and half extents of a reference object whose blueprint carries
/// an `OBBData`; `None` for any other object.
fn area(index: &mut AssetIndex, o: &Object) -> Result<Option<Area>, Error> {
    if !o.class.ends_with("ReferenceObjectData") {
        return Ok(None);
    }
    let Some(reference) = pointer(o, "Blueprint")? else {
        return Ok(None);
    };
    let (asset, _) = index.assets.resolve(Some(reference))?;
    let extents = index
        .assets
        .objects(&asset)?
        .iter()
        .find(|t| t.class == "OBBData")
        .map(|t| field(t, "HalfExtents").and_then(vector))
        .transpose()?;
    let Some(extents) = extents else {
        return Ok(None);
    };
    let transform = field(o, "BlueprintTransform")?
        .as_fields()
        .ok_or_else(|| bad("transform"))?;
    let position = vector(transform.get("trans").ok_or_else(|| bad("translation"))?)?;
    if extents.iter().any(|e| *e <= 0.) {
        return Err(bad("trigger extents"));
    }
    Ok(Some((position, extents)))
}

/// The schematic part's authored values.
struct Schematic {
    required: u32,
    game_mode: Option<u32>,
    awarded_item: Option<[u8; 16]>,
    message: Option<Message>,
}
fn schematic(index: &mut AssetIndex, layer: &Layer) -> Result<Schematic, Error> {
    let mut required = None;
    let mut game_mode = None;
    let mut awarded_item = None;
    let mut message = None;
    for o in &layer.objects {
        match o.class.as_str() {
            "IntEntityData" if realm(o) == Some("Realm_ClientAndServer") => {
                let n = bits32(field(o, "DefaultValue")?)?;
                if n == 0 || n > 1000 || required.replace(n).is_some() {
                    return Err(bad(&format!("required count of {}", layer.name)));
                }
            }
            "EventDetailsEntityData" => {
                let (_, mode) = index.assets.resolve(pointer(o, "Id")?)?;
                if mode.class != "GameModeId" || game_mode.is_some() {
                    return Err(bad(&format!("game mode of {}", layer.name)));
                }
                game_mode = Some(bits32(field(&mode, "IdHash")?)?);
            }
            "AwardItemTransactionEntityData" => {
                let (_, item) = index.assets.resolve(pointer(o, "AwardedItem")?)?;
                if !item.class.ends_with("ItemData") || awarded_item.is_some() {
                    return Err(bad(&format!("awarded item of {}", layer.name)));
                }
                awarded_item = item.guid;
            }
            "DynamicMessageSenderEntityData" => {
                let (_, asset) = index.assets.resolve(pointer(o, "MessageAsset")?)?;
                if asset.class != "MessageAsset" || message.is_some() {
                    return Err(bad(&format!("message of {}", layer.name)));
                }
                message = Some(Message {
                    hash: bits32(field(&asset, "HashId")?)?,
                    title: text(&asset, "Title")?,
                    body: text(&asset, "Body")?,
                    persisted: field(&asset, "Persisted")?
                        .as_bool()
                        .ok_or_else(|| bad("message persistence"))?,
                });
            }
            _ => {}
        }
    }
    Ok(Schematic {
        required: required.unwrap_or(1),
        game_mode,
        awarded_item,
        message,
    })
}

/// Read the roster and every authored spot of the installation's level: each
/// sub-world connection that feeds a server key string into a prefab or
/// trigger instance is one spot.
pub fn extract(index: &mut AssetIndex) -> Result<Content, Error> {
    let entries = roster(index)?;
    let by_id: BTreeMap<String, Entry> = entries
        .iter()
        .map(|e| (e.id.to_ascii_lowercase(), e.clone()))
        .collect();
    let level = index.identity.scenes.level.clone();
    let startup = index.startup_entries(&level)?;
    let mut spots: BTreeMap<u32, Spot> = BTreeMap::new();
    for entry in startup.iter().filter(|e| e.kind == StartupKind::SubLevel) {
        let scene = entry.name.to_lowercase();
        let root = index
            .assets
            .objects(&scene)?
            .first()
            .cloned()
            .ok_or_else(|| bad(&format!("{} is empty", entry.name)))?;
        let wires = connections(&root)?;
        let mut layers = None;
        for wire in wires.iter().filter(|w| w.target_field == KEY_INPUT) {
            let (source_asset, source) = endpoint(index, &scene, wire.source)?;
            if source.class != "StringEntityData" || realm(&source) != Some("Realm_Server") {
                continue;
            }
            let id = text(&source, "DefaultString")?;
            // Activities (`SpeedRun_007`, ...) wire their keys through the same
            // persistence prefab and are not collectibles; beatable cars are
            // keyed by vehicle tag from the car-model persistence part and
            // have no spot. Validation still requires a spot for every placed
            // roster entry.
            let Some(roster_entry) = by_id.get(&id.to_ascii_lowercase()) else {
                continue;
            };
            if roster_entry.family == Family::BeatableCar {
                continue;
            }
            let (_, target) = endpoint(index, &scene, wire.target)?;
            let (position, half_extents) = match area(index, &target)? {
                Some(found) => found,
                None => {
                    let collected = wires
                        .iter()
                        .find(|w| w.source == wire.target && w.source_field == COLLECTED_OUTPUT)
                        .ok_or_else(|| bad(&format!("{id} has no collected output")))?;
                    let (_, trigger) = endpoint(index, &scene, collected.target)?;
                    area(index, &trigger)?
                        .ok_or_else(|| bad(&format!("{id} has no trigger area")))?
                }
            };
            if layers.is_none() {
                layers = Some(self::layers(index, &scene)?);
            }
            let layer = layers
                .as_ref()
                .and_then(|l| l.iter().find(|l| l.asset == source_asset))
                .ok_or_else(|| bad(&format!("{id} is keyed outside the sub-level's parts")))?;
            if let Some(prefab) = family_of(index, layer)?
                && prefab != roster_entry.family
            {
                return Err(bad(&format!("{id} instantiates another family's prefab")));
            }
            let values = schematic(index, layer)?;
            if values.awarded_item != roster_entry.awarded_item {
                return Err(bad(&format!("{id} differs from its roster entry")));
            }
            let spot = Spot {
                key: roster_entry.key,
                id,
                family: roster_entry.family,
                scene: entry.name.clone(),
                scene_key: scene_key(&entry.name),
                position,
                half_extents,
                required: values.required,
                game_mode: values.game_mode,
                awarded_item: values.awarded_item,
                message: values.message,
            };
            if spots.len() >= MAX_SPOTS {
                return Err(bad("spot count"));
            }
            if let Some(previous) = spots.insert(spot.key, spot) {
                return Err(bad(&format!("two spots for {}", previous.id)));
            }
        }
    }
    let content = Content {
        entries,
        spots: spots.into_values().collect(),
    };
    content.validate()?;
    Ok(content)
}

fn hex(guid: &Option<[u8; 16]>) -> Json {
    guid.map_or(Json::Null, |g| json!(nfs_frostbite::hex(&g)))
}
fn guid(v: &Json) -> Result<Option<[u8; 16]>, Error> {
    if v.is_null() {
        return Ok(None);
    }
    let s = v
        .as_str()
        .filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| bad("GUID"))?;
    let mut g = [0; 16];
    for (i, b) in g.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).map_err(|_| bad("GUID"))?;
    }
    if g == [0; 16] {
        return Err(bad("null GUID"));
    }
    Ok(Some(g))
}
fn keys(v: &Json, names: &[&str]) -> Result<(), Error> {
    if v.as_object()
        .is_none_or(|o| o.len() != names.len() || names.iter().any(|n| !o.contains_key(*n)))
    {
        return Err(bad("JSON fields"));
    }
    Ok(())
}
fn string(v: &Json) -> Result<String, Error> {
    v.as_str()
        .filter(|s| s.len() <= MAX_TEXT && !s.contains('\0'))
        .map(str::to_owned)
        .ok_or_else(|| bad("string"))
}
fn optional_string(v: &Json) -> Result<Option<String>, Error> {
    if v.is_null() {
        Ok(None)
    } else {
        string(v).map(Some)
    }
}
fn unsigned(v: &Json) -> Result<u32, Error> {
    u32::try_from(v.as_u64().ok_or_else(|| bad("integer"))?).map_err(|_| bad("integer range"))
}
fn float(v: &Json) -> Result<f32, Error> {
    v.as_f64()
        .map(|v| v as f32)
        .filter(|v| v.is_finite() && v.abs() <= 1_000_000.)
        .ok_or_else(|| bad("finite float"))
}
fn vector_json(v: &Json) -> Result<[f32; 3], Error> {
    let a = v
        .as_array()
        .filter(|a| a.len() == 3)
        .ok_or_else(|| bad("vector"))?;
    Ok([float(&a[0])?, float(&a[1])?, float(&a[2])?])
}
fn family(v: &Json) -> Result<Family, Error> {
    v.as_str()
        .and_then(Family::from_name)
        .ok_or_else(|| bad("family"))
}

impl Content {
    /// Internal consistency: unique IDs and keys, keys equal to the hash of
    /// the ID, spots that name roster entries of the same family and reward.
    pub fn validate(&self) -> Result<(), Error> {
        if self.entries.len() > MAX_ENTRIES || self.spots.len() > MAX_SPOTS {
            return Err(bad("size"));
        }
        let mut ids = BTreeMap::new();
        let mut keys = BTreeSet::new();
        for e in &self.entries {
            if e.id.is_empty()
                || e.id.len() > MAX_TEXT
                || e.key != key(&e.id)
                || !keys.insert(e.key)
                || ids.insert(e.id.to_ascii_lowercase(), e).is_some()
                || (e.family == Family::DonorCar) != e.awarded_item.is_some()
                || (e.family == Family::BeatableCar) != e.vehicle.is_some()
            {
                return Err(bad(&format!("roster entry {}", e.id)));
            }
        }
        let mut spot_keys = BTreeSet::new();
        for s in &self.spots {
            let entry = ids.get(&s.id.to_ascii_lowercase());
            if entry.is_none_or(|e| {
                e.family != s.family || e.key != s.key || e.awarded_item != s.awarded_item
            }) || !spot_keys.insert(s.key)
                || s.family == Family::BeatableCar
                || s.required == 0
                || s.scene.is_empty()
                || s.scene_key != scene_key(&s.scene)
                || s.half_extents.iter().any(|e| *e <= 0.)
                || s.position
                    .iter()
                    .chain(&s.half_extents)
                    .any(|n| !n.is_finite())
            {
                return Err(bad(&format!("spot {}", s.id)));
            }
        }
        // Every placed family has one spot per roster entry; only beatable
        // cars are collected without an authored spot.
        if let Some(e) = self
            .entries
            .iter()
            .find(|e| e.family != Family::BeatableCar && !spot_keys.contains(&e.key))
        {
            return Err(bad(&format!("{} has no spot", e.id)));
        }
        Ok(())
    }
    pub fn entry(&self, key: u32) -> Option<&Entry> {
        self.entries.iter().find(|e| e.key == key)
    }
    pub fn spot(&self, key: u32) -> Option<&Spot> {
        self.spots.iter().find(|s| s.key == key)
    }
    pub fn to_json(&self) -> Json {
        json!({
            "format": FORMAT,
            "version": VERSION,
            "build_sha256": nfs_services::SUPPORTED_BUILD_SHA256,
            "entries": self.entries.iter().map(|e| json!({
                "id": e.id, "family": e.family.name(), "key": e.key, "name": e.name,
                "awarded_item": hex(&e.awarded_item), "vehicle": hex(&e.vehicle), "persona": e.persona,
            })).collect::<Vec<_>>(),
            "spots": self.spots.iter().map(|s| json!({
                "id": s.id, "key": s.key, "family": s.family.name(), "scene": s.scene,
                "scene_key": s.scene_key, "position": s.position, "half_extents": s.half_extents,
                "required": s.required, "game_mode": s.game_mode, "awarded_item": hex(&s.awarded_item),
                "message": s.message.as_ref().map(|m| json!({
                    "hash": m.hash, "title": m.title, "body": m.body, "persisted": m.persisted,
                })),
            })).collect::<Vec<_>>(),
        })
    }
    pub fn from_json(v: &Json) -> Result<Self, Error> {
        keys(
            v,
            &["format", "version", "build_sha256", "entries", "spots"],
        )?;
        if v["format"] != FORMAT
            || v["version"] != VERSION
            || v["build_sha256"] != nfs_services::SUPPORTED_BUILD_SHA256
        {
            return Err(bad("content identity"));
        }
        let entries = v["entries"]
            .as_array()
            .filter(|a| a.len() <= MAX_ENTRIES)
            .ok_or_else(|| bad("entries"))?
            .iter()
            .map(|e| {
                keys(
                    e,
                    &[
                        "id",
                        "family",
                        "key",
                        "name",
                        "awarded_item",
                        "vehicle",
                        "persona",
                    ],
                )?;
                Ok(Entry {
                    id: string(&e["id"])?,
                    family: family(&e["family"])?,
                    key: unsigned(&e["key"])?,
                    name: string(&e["name"])?,
                    awarded_item: guid(&e["awarded_item"])?,
                    vehicle: guid(&e["vehicle"])?,
                    persona: optional_string(&e["persona"])?,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let spots = v["spots"]
            .as_array()
            .filter(|a| a.len() <= MAX_SPOTS)
            .ok_or_else(|| bad("spots"))?
            .iter()
            .map(|s| {
                keys(
                    s,
                    &[
                        "id",
                        "key",
                        "family",
                        "scene",
                        "scene_key",
                        "position",
                        "half_extents",
                        "required",
                        "game_mode",
                        "awarded_item",
                        "message",
                    ],
                )?;
                let message = if s["message"].is_null() {
                    None
                } else {
                    let m = &s["message"];
                    keys(m, &["hash", "title", "body", "persisted"])?;
                    Some(Message {
                        hash: unsigned(&m["hash"])?,
                        title: string(&m["title"])?,
                        body: string(&m["body"])?,
                        persisted: m["persisted"].as_bool().ok_or_else(|| bad("persisted"))?,
                    })
                };
                Ok(Spot {
                    id: string(&s["id"])?,
                    key: unsigned(&s["key"])?,
                    family: family(&s["family"])?,
                    scene: string(&s["scene"])?,
                    scene_key: unsigned(&s["scene_key"])?,
                    position: vector_json(&s["position"])?,
                    half_extents: vector_json(&s["half_extents"])?,
                    required: unsigned(&s["required"])?,
                    game_mode: if s["game_mode"].is_null() {
                        None
                    } else {
                        Some(unsigned(&s["game_mode"])?)
                    },
                    awarded_item: guid(&s["awarded_item"])?,
                    message,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let content = Self { entries, spots };
        content.validate()?;
        Ok(content)
    }
    pub fn load(path: &std::path::Path) -> Result<Self, Error> {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(path)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(bad("content byte bound"));
        }
        Self::from_json(&serde_json::from_slice(&bytes).map_err(|_| bad("JSON"))?)
    }
}

/// The deployment file: the extracted content as JSON.
pub(crate) fn build(index: &mut AssetIndex) -> Result<Vec<u8>, Error> {
    let content = extract(index)?;
    let bytes = serde_json::to_vec(&content.to_json()).map_err(|_| bad("encode"))?;
    Content::from_json(&serde_json::from_slice(&bytes).map_err(|_| bad("JSON"))?)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests;
