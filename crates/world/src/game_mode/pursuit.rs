// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The pursuit's ghosts (#409): creations of the escape game mode, its
//! participant logics (`illegalactivityplb`, `roadblockcollisionplb`,
//! `pursuitstatsplb`, `pursuitvfxplb`) and the busted result sequence, from
//! their installed serializer layout and the host's values, and the field
//! changes the host sends on them. Grounding: the official records of
//! outlaw-drag ep2 (escapegamemode 2381) and ref-mro ep2 (bustedtestsequence
//! 3092), reproduced bit for bit by the tests.
//!
//! Layout rules (every official pursuit creation): the fields that carry an
//! RPC take selectors 0, 1, ... in field order, the property fields
//! (`BoolProperty`, `FloatProperty`, `I32Property`) take none; every serial
//! is 1 (a fresh lifetime). Which values the host puts in the creation is
//! the caller's: the layout's channel targets, the root's participants, the
//! property values and the creation's field changes (escapegamemode 14, 16,
//! 32, 50 and 53 at drag 823.681).
use crate::replication::{
    Error,
    entity::{
        Body, ChaseUpdate, FineSnapshot, GameModeRoot, Initial, Kind, Profile,
        PursuitResultSnapshot, PursuitResultUpdate, Rpc, TargetVisibilityUpdate, Update,
        creation::{Asset, Creation, Prefix},
    },
};
use nfs_protocol::world::rpc::Serial;
use std::collections::BTreeMap;

/// The escape mode's replicated HUD properties.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Gauge {
    Arrest = 2,
    Cooldown = 23,
    ClosestCopDistance = 54,
    FarCops = 56,
}

/// The installed composition of one pursuit ghost.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Layout {
    pub asset: Asset,
    /// The prefix sub-id: the owner's bus the ghost is created in (2 for
    /// the scene-owned ghosts and the mode, 5 for the mode-owned plbs).
    pub sub_id: u32,
    /// The root's value: the blueprint's bus count.
    pub bus_count: u16,
    pub profile: Profile,
}

/// The root field of a creation.
#[derive(Clone, Debug, PartialEq)]
pub enum Root {
    /// A participant logic: the participant it is for.
    Logic { participant: u16 },
    /// The game mode: start time (f64 seconds on the replication clock),
    /// age (f32), the game-time, game-mode-manager and participant-manager
    /// endpoints, and the participants of the root.
    GameMode {
        start_seconds: f64,
        age_seconds: f32,
        bindings: [(u16, u16); 3],
        participants: Vec<u16>,
    },
    /// A result sequence: its manager endpoint, sequence number and
    /// participants.
    Sequence {
        manager: (u16, u16),
        sequence: u32,
        participants: Vec<u16>,
    },
}

/// The host's values of one creation besides the root. Fields not listed
/// take the empty form: no references, a false RPC Boolean, an absent
/// property value, no field change.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values {
    /// `RpcReference` channel targets by field: (ghost, selector).
    pub channels: BTreeMap<usize, (u16, u16)>,
    /// `RpcReferences` and `RpcOptionalReference` lists by field.
    pub references: BTreeMap<usize, Vec<u16>>,
    /// `RpcBool` values by field.
    pub bools: BTreeMap<usize, bool>,
    /// Property values by field (`BoolProperty`, `FloatProperty` bits,
    /// `I32Property`).
    pub properties: BTreeMap<usize, Property>,
    /// The `RpcCopFineTracker` snapshot.
    pub fine_snapshot: Option<FineSnapshot>,
    /// The `RpcPursuitResult` snapshot (also its creation field change).
    pub result: Option<PursuitResultSnapshot>,
    /// Field changes sent with the creation.
    pub changes: BTreeMap<usize, Update>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Property {
    Bool(bool),
    Float(u32),
    I32(i32),
}

fn rpc(selector: u16) -> Rpc {
    Rpc {
        selector,
        serial: Serial::new(1).expect("fresh lifetime"),
    }
}
fn valid(id: u16) -> bool {
    id != 0 && id <= 8191
}

/// One ghost's creation: `blueprint` is the owner the prefix names (the
/// Cops scene, the Gameplay scene or the mode).
pub fn creation(
    layout: &Layout,
    blueprint: u16,
    root: &Root,
    values: &Values,
) -> Result<Creation, Error> {
    let kinds = layout.profile.kinds();
    if !valid(blueprint)
        || values
            .channels
            .values()
            .any(|&(id, selector)| !valid(id) || selector > 511)
        || values.references.values().flatten().any(|&id| !valid(id))
        || values
            .changes
            .keys()
            .chain(values.channels.keys())
            .chain(values.references.keys())
            .chain(values.bools.keys())
            .chain(values.properties.keys())
            .any(|&i| i == 0 || i >= kinds.len())
    {
        return Err(Error::Bound);
    }
    let mut initial = Vec::with_capacity(kinds.len());
    let mut updates = Vec::with_capacity(kinds.len());
    let mut selector = 0u16;
    for (index, kind) in kinds.iter().enumerate() {
        let property = matches!(
            kind,
            Kind::BoolProperty | Kind::FloatProperty | Kind::I32Property
        );
        let rpc = rpc(selector);
        if !property {
            selector = selector.checked_add(1).ok_or(Error::Bound)?;
        }
        let references = || values.references.get(&index).cloned().unwrap_or_default();
        let field = match (kind, index, root) {
            (Kind::Root, 0, Root::Logic { participant }) if valid(*participant) => Initial::Root {
                value: layout.bus_count,
                rpc,
                reference: *participant,
            },
            (
                Kind::GameModeRoot,
                0,
                Root::GameMode {
                    start_seconds,
                    age_seconds,
                    bindings,
                    participants,
                },
            ) => {
                if !start_seconds.is_finite()
                    || *start_seconds < 0.
                    || !age_seconds.is_finite()
                    || *age_seconds < 0.
                    || bindings.iter().any(|&(id, s)| !valid(id) || s > 511)
                    || participants.iter().any(|&id| !valid(id))
                {
                    return Err(Error::Bound);
                }
                Initial::GameModeRoot(Box::new(GameModeRoot {
                    value: layout.bus_count,
                    rpc,
                    start: start_seconds.to_bits(),
                    age: age_seconds.to_bits(),
                    bindings: *bindings,
                    participants: participants.clone(),
                    others: vec![],
                    flag: false,
                }))
            }
            (
                Kind::SequenceRoot,
                0,
                Root::Sequence {
                    manager,
                    sequence,
                    participants,
                },
            ) => {
                if !valid(manager.0) || manager.1 > 511 || participants.iter().any(|&id| !valid(id))
                {
                    return Err(Error::Bound);
                }
                Initial::SequenceRoot {
                    value: layout.bus_count,
                    rpc,
                    manager: manager.0,
                    manager_selector: manager.1,
                    sequence: *sequence,
                    participants: participants.clone(),
                    stopping: false,
                }
            }
            (_, 0, _) => return Err(Error::Shape),
            (Kind::Rpc, ..) => Initial::Rpc(rpc),
            (Kind::RpcReference, ..) => {
                let &(reference, target_selector) =
                    values.channels.get(&index).ok_or(Error::Unsupported)?;
                Initial::RpcReference {
                    rpc,
                    reference,
                    target_selector,
                }
            }
            (Kind::RpcReferences, ..) => Initial::RpcReferences {
                rpc,
                references: references(),
            },
            (Kind::RpcOptionalReference, ..) => {
                let list = references();
                if list.len() > 1 {
                    return Err(Error::Bound);
                }
                Initial::RpcOptionalReference {
                    rpc,
                    reference: list.first().copied(),
                }
            }
            (Kind::RpcBool, ..) => Initial::RpcBool {
                rpc,
                value: values.bools.get(&index).copied().unwrap_or(false),
            },
            (Kind::RpcBoolUpdate, ..) => Initial::RpcBoolUpdate(rpc),
            (Kind::RpcChaseUpdate, ..) => Initial::RpcChaseUpdate(rpc),
            (Kind::RpcCopMapUpdate, ..) => Initial::RpcCopMapUpdate(rpc),
            (Kind::RpcTargetVisibilityUpdate, ..) => Initial::RpcTargetVisibilityUpdate(rpc),
            (Kind::RpcCopFineTracker, ..) => Initial::RpcCopFineTracker {
                rpc,
                snapshot: values.fine_snapshot.clone().ok_or(Error::Unsupported)?,
            },
            (Kind::RpcPursuitResult, ..) => Initial::RpcPursuitResult {
                rpc,
                snapshot: values.result.clone().ok_or(Error::Unsupported)?,
            },
            (Kind::BoolProperty, ..) => {
                Initial::BoolProperty(match values.properties.get(&index) {
                    None => None,
                    Some(Property::Bool(v)) => Some(*v),
                    Some(_) => return Err(Error::TypeMismatch),
                })
            }
            (Kind::FloatProperty, ..) => {
                Initial::FloatProperty(match values.properties.get(&index) {
                    None => None,
                    Some(Property::Float(v)) => Some(*v),
                    Some(_) => return Err(Error::TypeMismatch),
                })
            }
            (Kind::I32Property, ..) => Initial::I32Property(match values.properties.get(&index) {
                None => None,
                Some(Property::I32(v)) => Some(*v),
                Some(_) => return Err(Error::TypeMismatch),
            }),
            _ => return Err(Error::Unsupported),
        };
        initial.push(field);
        let change = match (values.changes.get(&index), kind) {
            (Some(change), _) => change.clone(),
            // The result sequence's creation carries its snapshot as a
            // change too (ref-mro row 30927: words and tag 1 twice).
            (None, Kind::RpcPursuitResult) => {
                let snapshot = values.result.as_ref().ok_or(Error::Unsupported)?;
                Update::PursuitResult(PursuitResultUpdate {
                    words: Some(snapshot.words),
                    tag: Some(snapshot.tag),
                })
            }
            (None, Kind::BoolProperty | Kind::RpcBoolUpdate) => Update::BoolProperty(None),
            (None, Kind::FloatProperty) => Update::FloatProperty(None),
            (None, Kind::I32Property) => Update::I32Property(None),
            (None, Kind::RpcChaseUpdate) => Update::Chase(ChaseUpdate::default()),
            (None, Kind::RpcCopFineTracker) => Update::CopFineTracker(None),
            (None, Kind::RpcCopMapUpdate) => Update::CopMap(None),
            (None, Kind::RpcTargetVisibilityUpdate) => {
                Update::TargetVisibility(TargetVisibilityUpdate::default())
            }
            (None, _) => Update::Noop,
        };
        updates.push(Some(change));
    }
    let body = Body {
        initial: Some(initial),
        updates,
    };
    body.encode(&layout.profile)?;
    Ok(Creation {
        prefix: Prefix {
            parent: None,
            blueprint,
            sub_id: layout.sub_id,
            owner: None,
            asset: layout.asset,
        },
        body,
    })
}

/// A field change on a live pursuit ghost: `changes` by field, every other
/// field unchanged (absent).
pub fn change(profile: &Profile, changes: &BTreeMap<usize, Update>) -> Result<Body, Error> {
    let kinds = profile.kinds();
    if changes.keys().any(|&i| i >= kinds.len()) {
        return Err(Error::Bound);
    }
    let body = Body {
        initial: None,
        updates: (0..kinds.len()).map(|i| changes.get(&i).cloned()).collect(),
    };
    body.encode(profile)?;
    Ok(body)
}

/// The escapegamemode's carriers by kind: the field of the profile's only
/// field of that kind.
pub fn field_of(profile: &Profile, kind: Kind) -> Result<usize, Error> {
    let mut found = profile
        .kinds()
        .iter()
        .enumerate()
        .filter(|(_, k)| **k == kind)
        .map(|(i, _)| i);
    let first = found.next().ok_or(Error::Unsupported)?;
    if found.next().is_some() {
        return Err(Error::Shape);
    }
    Ok(first)
}

#[cfg(test)]
mod official;
#[cfg(test)]
mod tests;
