// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A [`Session`](super::session::Session)'s carriers on the wire (#409):
//! each [`Carrier`] becomes ghost creations, field changes, the fine call,
//! logic fires or deletions on the installed pursuit ghosts
//! ([`nfs_content::pursuit::ghosts`]), built by
//! [`nfs_world::game_mode::pursuit`] (bit for bit with the official
//! outlaw-drag ep2 and ref-mro ep2 records).
//!
//! Values the official creations carry (drag ep2 row 41404/41422):
//!
//! - illegalactivityplb: blueprint the Cops sub-level, sub-ID 2, its two
//!   RpcBool fields 4 and 8 true, the reference lists 5 and 6 every cop
//!   participant and 9 and 10 every other participant;
//! - the mode: blueprint the Gameplay scene, sub-ID 2, root participants
//!   `[cop, pursued]`, field 1 `[cop, pursued]`, properties 2/23/25 float 0,
//!   9 false, 10 true, 12 false, 49 int 0, 56 int 1; the creation changes
//!   14 `Chase {cops, pursued, flag}` (the value counts the CopMap's cops,
//!   §11.8 item 6), 16 the heat, 32 true, 50 `CopMap [cop, pursued]` and 53
//!   `TargetVisibility {pursued, [cop]}`;
//! - roadblockcollisionplb: blueprint the Cops sub-level, sub-ID 2; the
//!   stats and vfx plbs: blueprint the mode, sub-ID 5, channels on mode
//!   selectors;
//! - every root of a logic names the pursued.
//!
//! NOT MODELLED (sent absent): the illegalactivityplb floats 11-18 and the
//! mode's field 54 (per-frame values in the official rows); the mode root's
//! start time is the creation time on the replication clock and its age 0.
//! The busted result sequence is not created: its Gameplay sequence-manager
//! endpoint and sequence number (MRO 608.949: `(186, 2)`, sequence 7) are
//! not traced, so [`Carrier::ResultTag`] is dropped (counted in
//! [`Out::dropped`]).
use super::session::{Carrier, Ghost, ModeCreation};
use nfs_content::pursuit::ghosts::{Ghost as Layout, Ghosts, Target};
use nfs_world::{
    game_mode::{
        Arguments,
        pursuit::{self as build, Property, Root, Values},
    },
    logic::{EntityRef, Events, Fire},
    participants::HostRpc,
    replication::{
        Error, Record, Update as RecordUpdate,
        entity::{
            ChaseUpdate, FineSnapshot, Kind, Profile, TargetVisibilityUpdate, Update,
            creation::{Catalog, Content as Codec},
        },
        players::Players,
    },
};
use std::collections::BTreeMap;

pub const GAMEPLAY_SCENE: u32 = 1_286_940_107;
/// The mode's selector of the fine call (field 16).
const FINE_FIELD: usize = 16;

/// The installed pursuit ghosts with their codec.
#[derive(Clone, Debug)]
pub struct Content {
    pub ghosts: Ghosts,
    codec: Codec,
}

impl Content {
    pub fn new(ghosts: Ghosts) -> Result<Self, Error> {
        let catalog: Vec<(u16, u16)> = ghosts
            .catalog
            .iter()
            .map(|&(t, n)| {
                Ok((
                    u16::try_from(t).map_err(|_| Error::Bound)?,
                    u16::try_from(n).map_err(|_| Error::Bound)?,
                ))
            })
            .collect::<Result<_, Error>>()?;
        let layouts = [
            &ghosts.mode,
            &ghosts.illegal_activity,
            &ghosts.roadblock_collision,
            &ghosts.stats,
            &ghosts.vfx,
            &ghosts.busted,
        ];
        let bundle = ghosts.mode.asset.bundle;
        if layouts.iter().any(|l| l.asset.bundle != bundle) {
            return Err(Error::Shape);
        }
        let codec = Codec::new(
            vec![Catalog::new(bundle, &catalog)?],
            layouts
                .iter()
                .map(|l| Ok((l.asset, Profile::new(&l.kinds)?)))
                .collect::<Result<_, Error>>()?,
        )?;
        Ok(Self { ghosts, codec })
    }
    fn layout(&self, ghost: Ghost) -> &Layout {
        match ghost {
            Ghost::IllegalActivity => &self.ghosts.illegal_activity,
            Ghost::Mode => &self.ghosts.mode,
            Ghost::RoadblockCollision => &self.ghosts.roadblock_collision,
            Ghost::Stats => &self.ghosts.stats,
            Ghost::Vfx => &self.ghosts.vfx,
            Ghost::BustedSequence => &self.ghosts.busted,
        }
    }
}

/// The live pursuit ghosts by role.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Live {
    pub ids: BTreeMap<Ghost, u16>,
}

/// The wire output of some carriers, in order.
#[derive(Clone, Debug, Default)]
pub struct Out {
    pub records: Vec<Record>,
    pub calls: Vec<HostRpc>,
    pub deleted: Vec<u16>,
    /// Carriers not sent (see the module docs).
    pub dropped: usize,
}

/// Who the pursuit concerns at this carrier.
#[derive(Clone, Copy, Debug)]
pub struct Context<'a> {
    pub pursued: u16,
    /// Every cop participant.
    pub cops: &'a [u16],
    /// Every other participant.
    pub others: &'a [u16],
    /// The replication clock, seconds.
    pub seconds: f64,
}

/// The official selector of a mode field: RPC fields count from 0,
/// property fields take none.
pub fn selector(kinds: &[Kind], field: usize) -> Result<u16, Error> {
    if field >= kinds.len() {
        return Err(Error::Bound);
    }
    u16::try_from(
        kinds[..field]
            .iter()
            .filter(|k| {
                !matches!(
                    k,
                    Kind::BoolProperty | Kind::FloatProperty | Kind::I32Property
                )
            })
            .count(),
    )
    .map_err(|_| Error::Bound)
}

impl Content {
    fn channels(
        &self,
        players: &Players,
        live: &Live,
        layout: &Layout,
    ) -> Result<BTreeMap<usize, (u16, u16)>, Error> {
        layout
            .channels
            .iter()
            .map(|(&field, target)| {
                let endpoint = match *target {
                    Target::Scene {
                        content_key,
                        serializer,
                    } => players
                        .objects()
                        .scene_endpoint(content_key, serializer)
                        .ok_or(Error::UnknownObject)?,
                    Target::Mode { field: mode_field } => (
                        *live.ids.get(&Ghost::Mode).ok_or(Error::UnknownObject)?,
                        selector(&self.ghosts.mode.kinds, mode_field)?,
                    ),
                };
                Ok((field, endpoint))
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn create(
        &self,
        players: &mut Players,
        live: &mut Live,
        ghost: Ghost,
        blueprint: u16,
        sub_id: u32,
        root: Root,
        mut values: Values,
        out: &mut Out,
    ) -> Result<(), Error> {
        if live.ids.contains_key(&ghost) {
            return Err(Error::DuplicateObject);
        }
        let layout = self.layout(ghost);
        values.channels = self.channels(players, live, layout)?;
        let creation = build::creation(
            &build::Layout {
                asset: layout.asset,
                sub_id,
                bus_count: layout.bus_count,
                profile: Profile::new(&layout.kinds)?,
            },
            blueprint,
            &root,
            &values,
        )?;
        let record = players
            .spawn_entities(vec![creation], &self.codec)?
            .pop()
            .ok_or(Error::Shape)?;
        live.ids.insert(ghost, record.id);
        out.records.push(record);
        Ok(())
    }

    fn change(
        &self,
        players: &mut Players,
        live: &Live,
        ghost: Ghost,
        changes: BTreeMap<usize, Update>,
        out: &mut Out,
    ) -> Result<(), Error> {
        let id = *live.ids.get(&ghost).ok_or(Error::UnknownObject)?;
        let RecordUpdate::Entity { binding, .. } = &players
            .objects()
            .get(id)
            .ok_or(Error::UnknownObject)?
            .current
        else {
            return Err(Error::TypeMismatch);
        };
        let binding = binding.clone();
        let body = build::change(binding.profile()?, &changes)?;
        if let Some(record) = players.change(
            id,
            RecordUpdate::Entity {
                binding,
                fields: body.updates,
            },
        )? {
            out.records.push(record);
        }
        Ok(())
    }

    fn mode_creation(
        &self,
        players: &mut Players,
        live: &mut Live,
        context: &Context<'_>,
        mode: &ModeCreation,
        out: &mut Out,
    ) -> Result<(), Error> {
        let world = players.objects();
        let gameplay = world.scene(GAMEPLAY_SCENE).ok_or(Error::UnknownObject)?;
        let mut bindings = [(0, 0); 3];
        for (slot, &(content_key, serializer)) in self.ghosts.manager.iter().enumerate() {
            bindings[slot] = world
                .scene_endpoint(content_key, serializer)
                .ok_or(Error::UnknownObject)?;
        }
        let pair = vec![mode.cop, mode.pursued];
        let mut values = Values::default();
        values.references.insert(1, pair.clone());
        for (field, value) in [
            (2, Property::Float(0)),
            (9, Property::Bool(false)),
            (10, Property::Bool(true)),
            (12, Property::Bool(false)),
            (23, Property::Float(0)),
            (25, Property::Float(0)),
            (49, Property::I32(0)),
            (56, Property::I32(1)),
        ] {
            values.properties.insert(field, value);
        }
        values.fine_snapshot = Some(FineSnapshot {
            values: mode.snapshot.values,
            entries: mode
                .snapshot
                .entries
                .iter()
                .map(|&(action, amount)| {
                    Ok((
                        i8::try_from(action as u8).map_err(|_| Error::Bound)?,
                        1,
                        i16::try_from(amount).map_err(|_| Error::Bound)?,
                    ))
                })
                .collect::<Result<_, Error>>()?,
        });
        values.changes.insert(
            14,
            Update::Chase(ChaseUpdate {
                value: Some(1),
                participant: Some(mode.pursued),
                flag: Some(mode.chase_flag),
            }),
        );
        values.changes.insert(
            FINE_FIELD,
            Update::CopFineTracker(Some(mode.snapshot.values[0])),
        );
        values.changes.insert(32, Update::BoolProperty(Some(true)));
        values.changes.insert(50, Update::CopMap(Some(pair)));
        values.changes.insert(
            53,
            Update::TargetVisibility(TargetVisibilityUpdate {
                participant: Some(mode.pursued),
                references: Some(vec![mode.cop]),
            }),
        );
        self.create(
            players,
            live,
            Ghost::Mode,
            gameplay,
            2,
            Root::GameMode {
                start_seconds: context.seconds,
                age_seconds: 0.,
                bindings,
                participants: vec![mode.cop, mode.pursued],
            },
            values,
            out,
        )
    }

    /// Send one carrier.
    pub fn apply(
        &self,
        players: &mut Players,
        live: &mut Live,
        context: &Context<'_>,
        carrier: &Carrier,
        out: &mut Out,
    ) -> Result<(), Error> {
        let cops_scene = || {
            players
                .objects()
                .scene(self.ghosts.scene_key)
                .ok_or(Error::UnknownObject)
        };
        let logic_root = Root::Logic {
            participant: context.pursued,
        };
        match carrier {
            Carrier::Create(Ghost::IllegalActivity) => {
                let mut values = Values::default();
                values.bools.extend([(4, true), (8, true)]);
                for field in [5, 6] {
                    values.references.insert(field, context.cops.to_vec());
                }
                for field in [9, 10] {
                    values.references.insert(field, context.others.to_vec());
                }
                let scene = cops_scene()?;
                self.create(
                    players,
                    live,
                    Ghost::IllegalActivity,
                    scene,
                    2,
                    logic_root,
                    values,
                    out,
                )
            }
            Carrier::Create(Ghost::RoadblockCollision) => {
                let scene = cops_scene()?;
                self.create(
                    players,
                    live,
                    Ghost::RoadblockCollision,
                    scene,
                    2,
                    logic_root,
                    Values::default(),
                    out,
                )
            }
            Carrier::Create(ghost @ (Ghost::Stats | Ghost::Vfx)) => {
                let mode = *live.ids.get(&Ghost::Mode).ok_or(Error::UnknownObject)?;
                self.create(
                    players,
                    live,
                    *ghost,
                    mode,
                    5,
                    logic_root,
                    Values::default(),
                    out,
                )
            }
            Carrier::Create(Ghost::BustedSequence) | Carrier::ResultTag { .. } => {
                out.dropped += 1;
                Ok(())
            }
            Carrier::Create(Ghost::Mode) => Err(Error::Shape),
            Carrier::CreateMode(mode) => self.mode_creation(players, live, context, mode, out),
            Carrier::Bool { field, value } => self.change(
                players,
                live,
                Ghost::Mode,
                BTreeMap::from([(usize::from(*field), Update::BoolProperty(Some(*value)))]),
                out,
            ),
            Carrier::Chase {
                value,
                participant,
                flag,
            } => self.change(
                players,
                live,
                Ghost::Mode,
                BTreeMap::from([(
                    14,
                    Update::Chase(ChaseUpdate {
                        value: Some(*value),
                        participant: Some(*participant),
                        flag: Some(*flag),
                    }),
                )]),
                out,
            ),
            Carrier::Heat(heat) => self.change(
                players,
                live,
                Ghost::Mode,
                BTreeMap::from([(
                    FINE_FIELD,
                    Update::CopFineTracker(Some(i8::try_from(*heat).map_err(|_| Error::Bound)?)),
                )]),
                out,
            ),
            Carrier::CopMap(map) => self.change(
                players,
                live,
                Ghost::Mode,
                BTreeMap::from([(50, Update::CopMap(Some(map.clone())))]),
                out,
            ),
            Carrier::TargetVisibility {
                participant,
                references,
            } => self.change(
                players,
                live,
                Ghost::Mode,
                BTreeMap::from([(
                    53,
                    Update::TargetVisibility(TargetVisibilityUpdate {
                        participant: Some(*participant),
                        references: references.clone(),
                    }),
                )]),
                out,
            ),
            Carrier::Fine { action, amount } => {
                let mode = *live.ids.get(&Ghost::Mode).ok_or(Error::UnknownObject)?;
                let call = crate::event_logic::call(
                    players.objects(),
                    mode,
                    selector(&self.ghosts.mode.kinds, FINE_FIELD)?,
                    0,
                    None,
                    Arguments::Fine {
                        action: u32::from(*action),
                        amount: *amount,
                    },
                )
                .map_err(|_| Error::Shape)?;
                out.calls.push(HostRpc::GameMode(call));
                Ok(())
            }
            Carrier::Logic {
                ghost,
                entity,
                events,
            } => {
                let Some(&id) = live.ids.get(ghost) else {
                    // The busted sequence is not created (module docs).
                    out.dropped += 1;
                    return Ok(());
                };
                out.calls.push(HostRpc::Event(Fire {
                    target: EntityRef {
                        ghost: id,
                        entity: u32::from(*entity),
                    },
                    events: Events::new(events).map_err(|_| Error::Bound)?,
                    player: None,
                }));
                Ok(())
            }
            // The mode, pursuitvfx and pursuitstats go in one row (drag
            // 996.687), mode first; the plbs are bound to the mode, so the
            // state drops them together with it, and the deletions keep the
            // official order.
            Carrier::Delete(Ghost::Mode) => {
                let Some(mode) = live.ids.remove(&Ghost::Mode) else {
                    out.dropped += 1;
                    return Ok(());
                };
                let bound: Vec<u16> = [Ghost::Vfx, Ghost::Stats]
                    .iter()
                    .filter_map(|g| live.ids.remove(g))
                    .collect();
                let state: Vec<u16> = bound.iter().copied().chain([mode]).collect();
                players.remove_entities(&state)?;
                out.deleted.push(mode);
                out.deleted.extend(bound);
                Ok(())
            }
            Carrier::Delete(ghost) => {
                let Some(id) = live.ids.remove(ghost) else {
                    // Already deleted with the mode, or never created.
                    if !matches!(ghost, Ghost::Vfx | Ghost::Stats) {
                        out.dropped += 1;
                    }
                    return Ok(());
                };
                players.remove_entities(&[id])?;
                out.deleted.push(id);
                Ok(())
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
