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
//! NOT MODELLED (sent absent): the illegalactivityplb floats 11-18. The mode root
//! carries the creation time and the age of its opening snapshot.
//! The busted result sequence (`gameplay/tests/bustedtestsequence`, MRO
//! 608.949) is created on the Gameplay scene, sub-ID 2, with a
//! `SequenceRoot` on the Gameplay `StateSequenceManager` (official selector
//! 2), the next live sequence number of that manager and the pursued as its
//! participant; field 1 names the pursued and field 2 carries the result
//! `[balance, total]` with tag 1. Tags 2 and 4 change field 2 alone and tag
//! 4 also stops the sequence (`HostRpc::SequenceStop`). When the world has
//! no Gameplay scene or no sequence-manager endpoint, the sequence and its
//! tags and Stop are dropped (counted in [`Out::dropped`]): the pursuit
//! goes on without its result screen rather than failing the session's
//! pursuits (police-r10 fix0).
use super::session::{ArrestLine, Carrier, Gauge, Ghost, ModeCreation, TIMER_FIELD};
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
            ChaseUpdate, FineSnapshot, Kind, Profile, PursuitResultSnapshot, PursuitResultUpdate,
            TargetVisibilityUpdate, Update,
            creation::{Catalog, Content as Codec},
        },
        players::Players,
    },
};
use std::collections::BTreeMap;

pub const GAMEPLAY_SCENE: u32 = 1_286_940_107;
/// The mode's TargetVisibility field (53, selector 46).
const VISIBILITY_FIELD: usize = 53;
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
        // The input lock is registered in the Gameplay sub-level, a bundle
        // of its own (official 1, the pursuit ghosts' 48).
        let lock_bundle = ghosts.lock.asset.bundle;
        if lock_bundle == bundle {
            return Err(Error::Shape);
        }
        let lock_catalog: Vec<(u16, u16)> = ghosts
            .lock_catalog
            .iter()
            .map(|&(t, n)| {
                Ok((
                    u16::try_from(t).map_err(|_| Error::Bound)?,
                    u16::try_from(n).map_err(|_| Error::Bound)?,
                ))
            })
            .collect::<Result<_, Error>>()?;
        let codec = Codec::new(
            vec![
                Catalog::new(bundle, &catalog)?,
                Catalog::new(lock_bundle, &lock_catalog)?,
            ],
            layouts
                .iter()
                .chain([&&ghosts.lock])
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
            Ghost::Lock => &self.ghosts.lock,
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

    /// A host call on the mode's `field` naming `participant`, without
    /// arguments (its five alignment bits zero). A participant the world no
    /// longer has is not named (the official host names the null reference
    /// then, MRO row 28206 `21 m1 [2517, 0]`, which this world's calls
    /// cannot carry): the call is dropped ([`Out::dropped`]).
    fn mode_call(
        &self,
        players: &Players,
        live: &Live,
        field: usize,
        method: u32,
        participant: Option<u16>,
        out: &mut Out,
    ) -> Result<(), Error> {
        let mode = *live.ids.get(&Ghost::Mode).ok_or(Error::UnknownObject)?;
        if participant.is_some_and(|p| players.objects().get(p).is_none()) {
            out.dropped += 1;
            return Ok(());
        }
        let call = crate::event_logic::call(
            players.objects(),
            mode,
            selector(&self.ghosts.mode.kinds, field)?,
            method,
            participant,
            Arguments::None,
        )
        .map_err(|_| Error::Shape)?;
        out.calls.push(HostRpc::GameMode(call));
        Ok(())
    }

    fn mode_creation(
        &self,
        players: &mut Players,
        live: &mut Live,
        context: &Context<'_>,
        mode: &ModeCreation,
        sampled_at: f64,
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
            (9, Property::Bool(mode.prompt_shown)),
            (10, Property::Bool(mode.surrender_available)),
            (12, Property::Bool(mode.chase_active)),
            (23, Property::Float(0)),
            (25, Property::Float(0)),
            (49, Property::I32(0)),
            (56, Property::I32(mode.far_cops as i32)),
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
                age_seconds: (sampled_at - context.seconds) as f32,
                bindings,
                participants: vec![mode.cop, mode.pursued],
            },
            values,
            out,
        )
    }

    /// Send one carrier sampled when it occurred.
    pub fn apply(
        &self,
        players: &mut Players,
        live: &mut Live,
        context: &Context<'_>,
        carrier: &Carrier,
        out: &mut Out,
    ) -> Result<(), Error> {
        self.apply_at(players, live, context, carrier, context.seconds, out)
    }

    /// Sample the opening snapshot on the outgoing pass. Timer and event
    /// timestamps still refer to the update on which the event occurred.
    pub(crate) fn apply_at(
        &self,
        players: &mut Players,
        live: &mut Live,
        context: &Context<'_>,
        carrier: &Carrier,
        sampled_at: f64,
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
            // The busted sequence (police-r10 decision 6; MRO row 30927,
            // drag ep3 row 65648): blueprint the Gameplay scene, sub-ID 2,
            // `SequenceRoot {manager, number, [pursued]}`, the pursued in
            // its RpcOptionalReference, the PursuitResult snapshot and the
            // same words and tag as its creation change, and the two
            // channels into the mode (installed). The number is the
            // manager's live sequence count on this host. NOT TRACED as a
            // whole. TRACED in the disassembly: the creating host computes
            // the element count of its manager's vector before the push
            // (`(end - begin) >> 3` into r9 at 0x14473b044/0x14473b16c/
            // 0x1447661b4) and passes it to the creation, and the manager
            // removes a sequence only when it reaps it at its end state
            // (0x1445db890). INFERRED, not checked against any capture:
            // that this count is the SequenceRoot number on the wire, and
            // that the official 7 (MRO) and 10 (drag ep3) counted other
            // players' unreaped sequences on a shared host (17 and 11
            // PlayerManager players). No official bust on a host of one
            // player exists, so the official numbers are not copied.
            Carrier::CreateSequence { words, tag } => {
                let world = players.objects();
                let (key, serializer) = self.ghosts.sequence_manager;
                let (Some(gameplay), Some(manager)) = (
                    world.scene(GAMEPLAY_SCENE),
                    world.scene_endpoint(key, serializer),
                ) else {
                    // Module docs: dropped, not a session failure.
                    tracing::warn!("busted result sequence dropped: no Gameplay sequence manager");
                    out.dropped += 1;
                    return Ok(());
                };
                let sequence = nfs_world::sequences::authored::live_sequences(world, manager);
                let mut values = Values::default();
                values.references.insert(1, vec![context.pursued]);
                values.result = Some(PursuitResultSnapshot {
                    words: *words,
                    tag: *tag,
                });
                self.create(
                    players,
                    live,
                    Ghost::BustedSequence,
                    gameplay,
                    2,
                    Root::Sequence {
                        manager,
                        sequence,
                        participants: vec![context.pursued],
                    },
                    values,
                    out,
                )
            }
            Carrier::Create(Ghost::BustedSequence) => Err(Error::Shape),
            // The busted state's input lock (MRO row 30927 ghost 3091, drag
            // ep3 row 65648 ghost 5257): blueprint the mode, sub-ID 3, one
            // `Root` naming the busted racer (official `Root {value 1,
            // selector 0, reference 377}`).
            Carrier::Create(Ghost::Lock) => {
                let mode = *live.ids.get(&Ghost::Mode).ok_or(Error::UnknownObject)?;
                self.create(
                    players,
                    live,
                    Ghost::Lock,
                    mode,
                    3,
                    logic_root,
                    Values::default(),
                    out,
                )
            }
            // The tag 2 and 4 rows carry the tag alone (MRO rows 31246,
            // 31558: `words: None`).
            Carrier::ResultTag { tag, .. } => {
                if !live.ids.contains_key(&Ghost::BustedSequence) {
                    // Its sequence was dropped (module docs).
                    out.dropped += 1;
                    return Ok(());
                }
                let profile = Profile::new(&self.ghosts.busted.kinds)?;
                let field = build::field_of(&profile, Kind::RpcPursuitResult)?;
                self.change(
                    players,
                    live,
                    Ghost::BustedSequence,
                    BTreeMap::from([(
                        field,
                        Update::PursuitResult(PursuitResultUpdate {
                            words: None,
                            tag: Some(*tag),
                        }),
                    )]),
                    out,
                )
            }
            // The host's Stop on the sequence (MRO row 31558: `s0 m0` with 5
            // zero argument bits).
            Carrier::StopSequence => {
                let Some(&sequence) = live.ids.get(&Ghost::BustedSequence) else {
                    // Its sequence was dropped (module docs).
                    out.dropped += 1;
                    return Ok(());
                };
                out.calls
                    .push(HostRpc::SequenceStop(nfs_world::sequences::Stop {
                        sequence,
                        serial: nfs_protocol::world::rpc::Serial::new(1).ok_or(Error::Shape)?,
                    }));
                Ok(())
            }
            Carrier::Create(Ghost::Mode) => Err(Error::Shape),
            Carrier::CreateMode(mode) => {
                self.mode_creation(players, live, context, mode, sampled_at, out)
            }
            Carrier::Started { officer, reason } => {
                let mode = *live.ids.get(&Ghost::Mode).ok_or(Error::UnknownObject)?;
                let scene = cops_scene()?;
                let world = players.objects();
                let attach =
                    crate::event_logic::call(world, scene, 0, 4, Some(mode), Arguments::None)
                        .map_err(|_| Error::Shape)?;
                let started = crate::event_logic::call(
                    world,
                    scene,
                    0,
                    9,
                    Some(context.pursued),
                    Arguments::PursuitStarted {
                        officer: *officer,
                        offence: *reason as u32,
                    },
                )
                .map_err(|_| Error::Shape)?;
                out.calls.extend([attach, started].map(HostRpc::GameMode));
                Ok(())
            }
            Carrier::Gauge(gauge, bits) => self.change(
                players,
                live,
                Ghost::Mode,
                BTreeMap::from([(
                    *gauge as usize,
                    match gauge {
                        Gauge::FarCops => Update::I32Property(Some(*bits as i32)),
                        _ => Update::FloatProperty(Some(*bits)),
                    },
                )]),
                out,
            ),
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
            Carrier::List {
                list,
                add,
                participant,
            } => {
                let field = list.field();
                if self.ghosts.mode.kinds.get(field) != Some(&Kind::RpcReferences) {
                    return Err(Error::Shape);
                }
                self.mode_call(
                    players,
                    live,
                    field,
                    u32::from(!add),
                    Some(*participant),
                    out,
                )
            }
            Carrier::Root {
                method,
                participant,
            } => self.mode_call(players, live, 0, u32::from(*method), *participant, out),
            Carrier::ArrestAnnouncement { line, officer } => {
                let field = match line {
                    ArrestLine::Warning => 7,
                    ArrestLine::Busted => 3,
                };
                if self.ghosts.mode.kinds.get(field) != Some(&Kind::Rpc) {
                    return Err(Error::Shape);
                }
                self.mode_call(players, live, field, 0, Some(*officer), out)
            }
            Carrier::Listed { add, participant } => self.mode_call(
                players,
                live,
                VISIBILITY_FIELD,
                u32::from(!add),
                Some(*participant),
                out,
            ),
            Carrier::Timer(length) => {
                if self.ghosts.mode.kinds.get(TIMER_FIELD) != Some(&Kind::Rpc) {
                    return Err(Error::Shape);
                }
                let mode = *live.ids.get(&Ghost::Mode).ok_or(Error::UnknownObject)?;
                let (method, arguments) = match length {
                    Some(length) => (
                        0,
                        Arguments::TimerStart {
                            start: (context.seconds as f32).to_bits(),
                            length: *length,
                        },
                    ),
                    None => (1, Arguments::None),
                };
                let call = crate::event_logic::call(
                    players.objects(),
                    mode,
                    selector(&self.ghosts.mode.kinds, TIMER_FIELD)?,
                    method,
                    None,
                    arguments,
                )
                .map_err(|_| Error::Shape)?;
                out.calls.push(HostRpc::GameMode(call));
                Ok(())
            }
            Carrier::ChaseCount(value) => self.change(
                players,
                live,
                Ghost::Mode,
                BTreeMap::from([(
                    14,
                    Update::Chase(ChaseUpdate {
                        value: Some(*value),
                        participant: None,
                        flag: None,
                    }),
                )]),
                out,
            ),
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
