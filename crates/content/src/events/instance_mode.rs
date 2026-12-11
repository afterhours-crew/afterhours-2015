// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The pursuit instance game mode an event start area's instance launcher
//! launches (#409, lane inst; proposal
//! `specs/proposals/event-pursuit-instance-game-mode.md`).
//!
//! READ in the installed content: a `gameplay/gamemodes/instancegamemodelauncher`
//! prefab reference of the event scene links its InstanceGameModeManager to
//! the start area ([`crate::pursuit::instance::INSTANCE_LAUNCHER_LINK`]); its
//! own `SimpleGameModeLauncherEntityData` launches
//! `gameplay/gamemodes/instancegamemode`, whose six channel references bind
//! through that launcher like an event mode's. The mode's entry state is its
//! `BlockIfInExternalGameModeStateEntityData` (root link 408034029); its two
//! ParticipantTransitions lead to `BlockIfInPursuitGameModeStateEntityData`
//! and from there to its own `GameModeStateEntityData`, the end state (root
//! link 2071658434).
//!
//! OBSERVED (mro-easy 2899.277, time_trial_020_nar): asset (bundle 68, type
//! 3399, local index 1), sub-ID 2, 15 serializers, the three Gameplay root
//! bindings of the event's own mode, and the references (233, 10), (186, 47),
//! (253, 4), (253, 5), (186, 118), (186, 117).
use super::{Binding, Field, LAUNCHER, Layout, bind, channel_class, fields, unique_in};
use crate::{
    Error,
    graph::{scenes::SceneLookup, *},
    participant_logic::Rules,
    scan::Assets,
};
use nfs_world::replication::entity::{Kind, creation::Asset};

/// The instance game mode this module resolves. The drags' and the
/// no-cops launchers launch other modes, which are not resolved here.
pub const MODE: &str = "gameplay/gamemodes/instancegamemode";
const EXTERNAL: &str = "BlockIfInExternalGameModeStateEntityData";
const PURSUIT: &str = "BlockIfInPursuitGameModeStateEntityData";
const END: &str = "GameModeStateEntityData";

/// An event's pursuit instance game mode.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct InstanceMode {
    /// The instance launcher's `SimpleGameModeLauncher` serializer in the
    /// event scene (official TT020: selector 3).
    pub launcher: usize,
    pub layout: Layout,
    /// Game time, game-mode manager and participant manager, as the event's
    /// own mode binds them.
    pub root_bindings: [(u32, usize); 3],
    /// The entry state's serializer: the racer is in it while the event's
    /// mode holds it.
    pub external: usize,
    /// The state that holds the racer while it is pursued.
    pub pursuit: usize,
    /// The mode's end state.
    pub end: usize,
}

/// Resolve the instance mode of the launcher prefab reference
/// `launcher_reference` in the event scene. None when that launcher launches
/// another mode than [`MODE`].
#[allow(clippy::too_many_arguments)]
pub(super) fn extract(
    graph: &mut Graph<Assets>,
    scenes: &mut SceneLookup<'_>,
    rules: &Rules,
    scene_nodes: &[Node],
    scene_content_key: u32,
    launcher_reference: &Key,
    root_bindings: [(u32, usize); 3],
    sub_id: u32,
    registry: Option<super::Registry<'_>>,
) -> Result<Option<InstanceMode>, Error> {
    let launcher = unique_in(scene_nodes, LAUNCHER, launcher_reference)?
        .site
        .clone();
    let (name, object) = graph.target_field(&launcher, "GameMode")?;
    let name = name.to_lowercase();
    if name != MODE {
        return Ok(None);
    }
    if object != 0 {
        return Err(bad("instance game mode blueprint"));
    }
    let (bundle, catalog, reference) =
        registry.ok_or_else(|| bad("instance game mode is not registered"))?;
    let (key, launcher_serializer) = scenes.endpoint(graph, &launcher)?;
    if key != scene_content_key {
        return Err(bad("instance launcher outside the event scene"));
    }
    let nodes = graph.read(Site::root(&name))?;
    let (bus_count, gm_fields) = fields(&nodes, rules, "GameModeEntityData")?;
    let root = gm_fields[0].0.clone();
    let channels: Vec<(Site, String)> = gm_fields
        .iter()
        .filter(|(_, class, kind)| *kind == Kind::RpcReference && channel_class(class).is_some())
        .map(|(site, class, _)| (site.clone(), class.clone()))
        .collect();
    let bound = bind(graph, &channels, &root, &launcher, rules)?;
    let mut out = Vec::with_capacity(gm_fields.len());
    for (site, class, kind) in &gm_fields {
        let binding = match channels.iter().position(|(s, _)| s == site) {
            Some(i) => {
                let (content_key, serializer) = scenes.endpoint(graph, &bound[i])?;
                Some(Binding::Scene {
                    content_key,
                    serializer,
                })
            }
            None if *kind == Kind::RpcReference => {
                return Err(bad("instance game mode reference without a channel"));
            }
            None => None,
        };
        out.push(Field {
            kind: *kind,
            class: class.clone(),
            asset: site.key.0.clone(),
            object: site.key.1,
            binding,
            mirrors: None,
        });
    }
    // The three states are the mode's own serializers (the cops prefab's
    // SimpleGameModeState is another class).
    let own = |class: &str| -> Result<usize, Error> {
        let mut found = out
            .iter()
            .enumerate()
            .filter(|(_, f)| f.class == class && f.asset == name && f.kind == Kind::RpcReferences);
        match (found.next(), found.next()) {
            (Some((index, _)), None) => Ok(index),
            _ => Err(bad(&format!("instance game mode state {class}"))),
        }
    };
    let (external, pursuit, end) = (own(EXTERNAL)?, own(PURSUIT)?, own(END)?);
    Ok(Some(InstanceMode {
        launcher: launcher_serializer,
        layout: Layout {
            blueprint: name,
            asset: Asset {
                bundle,
                type_id: u16::try_from(reference.class_id)
                    .map_err(|_| bad("instance game mode class ID"))?,
                local_index: u16::try_from(reference.local_index)
                    .map_err(|_| bad("instance game mode ordinal"))?,
            },
            catalog: catalog.to_vec(),
            bus_count,
            sub_id,
            occurrence: 0,
            fields: out,
        },
        root_bindings,
        external,
        pursuit,
        end,
    }))
}
