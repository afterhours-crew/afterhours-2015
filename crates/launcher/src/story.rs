// This Source Code Form is subject to the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The saved story view, using the same objective rules as the game server.
use crate::{
    exit::{Failure, Result},
    paths,
    profile::{self, images::CarImages},
    session,
};
use nfs_services::{
    progression::{Catalog, Settings},
    story::{
        Policy, View,
        editing::{Milestone, Preview},
    },
};
use schemars::JsonSchema;
use serde::Serialize;
use std::{
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct StoryCheckpoint {
    /// Exact native objective ID; `after-intro` is the terminal checkpoint.
    pub id: String,
    /// Authored label when the installed catalog supplies it.
    pub label: String,
    pub active: bool,
    pub completed: bool,
    pub played: bool,
    pub edited: bool,
    /// Completion inherited from a save without a gameplay provenance receipt.
    pub existing: bool,
    pub reward_claimed: bool,
    /// True only after this runtime supports starting from this boundary.
    pub selectable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct StoryReport {
    pub version: u32,
    pub account_id: String,
    pub generation: String,
    pub current_checkpoint: String,
    pub checkpoints: Vec<StoryCheckpoint>,
    pub intro_completed: bool,
    pub session_running: bool,
    pub can_edit: bool,
    pub warnings: Vec<String>,
}

fn rules(directory: &Path) -> Result<(Catalog, Settings)> {
    let path = directory.join("progression-content.json");
    let metadata = std::fs::symlink_metadata(&path)?;
    if paths::is_link(&metadata) || !metadata.is_file() || metadata.len() > 512 * 1024 {
        return Err(Failure::refused(
            "Invalid or oversized progression content.",
        ));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(512 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 512 * 1024 {
        return Err(Failure::refused("Oversized progression content."));
    }
    let value: serde_json::Value = serde_json::from_slice(&bytes)?;
    nfs_services::progression::checkpoint_rules(&value)
        .map_err(|_| Failure::refused("Unsupported or invalid progression checkpoint rules."))
}

pub fn report(data: &Path, id: Option<&str>, content_dir: Option<&Path>) -> Result<StoryReport> {
    let saves = profile::Saves::open(data)?;
    let id = id
        .or_else(|| saves.active())
        .ok_or_else(|| Failure::no_session("No local driver selected; run setup first."))?;
    let (_, _, inspection) = saves.inspect(id)?;
    let source = profile::content::locate(saves.data(), content_dir)?
        .ok_or_else(|| Failure::no_session("No prepared story content found; run setup first."))?;
    let (catalog, settings) = rules(&source.directory)?;
    let state = Policy {
        catalog: &catalog,
        settings,
    }
    .inspect(&inspection.snapshot)
    .map_err(|_| Failure::refused("Saved story objectives are incomplete or inconsistent."))?;
    let running =
        session::lock_is_held(saves.data())? == Some(true) || saves.writer_is_leased(id)?;
    Ok(build(id, &catalog, state, running))
}

pub(crate) fn build(id: &str, catalog: &Catalog, state: View, running: bool) -> StoryReport {
    let current = state
        .milestones
        .get(state.position)
        .map_or_else(|| "after-intro".to_owned(), |m| m.id.to_string());
    let intro_completed = state.position == state.milestones.len();
    let terminal_played = intro_completed && state.milestones.iter().all(|m| m.played);
    let terminal_edited = intro_completed && state.milestones.iter().any(|m| m.edited);
    let terminal_existing = intro_completed && state.milestones.iter().any(|m| m.existing);
    let mut checkpoints = state
        .milestones
        .into_iter()
        .map(|m| StoryCheckpoint {
            id: m.id.to_string(),
            label: catalog
                .objective_label(m.id)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Objective {}", m.id)),
            active: m.active,
            completed: m.completed,
            played: m.played,
            edited: m.edited,
            existing: m.existing,
            reward_claimed: m.reward_claimed,
            selectable: false,
        })
        .collect::<Vec<_>>();
    checkpoints.push(StoryCheckpoint {
        id: "after-intro".into(),
        label: "Prologue complete".into(),
        active: intro_completed,
        completed: intro_completed,
        played: terminal_played,
        edited: terminal_edited,
        existing: terminal_existing,
        reward_claimed: false,
        selectable: false,
    });
    let mut warnings =
        vec!["Story checkpoint editing awaits playable prologue integration.".to_owned()];
    if !state.stats_consistent {
        warnings.push(
            "Legacy intro summary differs from objective rows; the saved objectives are shown."
                .to_owned(),
        );
    }
    StoryReport {
        version: 1,
        account_id: id.to_owned(),
        generation: state.generation.to_string(),
        current_checkpoint: current,
        checkpoints,
        intro_completed,
        session_running: running,
        can_edit: false,
        warnings,
    }
}

/// One first-car choice of a story preview, with what this computer knows of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "Starter")]
#[serde(deny_unknown_fields)]
pub struct StarterChoice {
    /// Item definition GUID, 32 lowercase hexadecimal digits; pass it as
    /// `--starter`.
    pub id: String,
    /// The game's long car name from the installation; `null` when it
    /// cannot be read.
    pub name: Option<String>,
    /// The car's decoded pictures, as on profile cars; `null` until
    /// `car-images` has run for the current content, or when the set has
    /// none for this car.
    pub image: Option<CarImages>,
}

/// `story --preview --json`: the server's preview of a story edit, with
/// names and pictures for its first-car choices.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "Preview")]
#[serde(deny_unknown_fields)]
pub struct PreviewReport {
    pub version: u32,
    pub account_id: String,
    pub generation: String,
    pub source_checkpoint: String,
    pub target_checkpoint: String,
    pub operation_id: String,
    /// Binds the exact save file, account, generation, target, first car and
    /// prepared rules.
    pub plan_id: String,
    pub completes: Vec<Milestone>,
    pub reopens: Vec<Milestone>,
    pub can_apply: bool,
    pub reasons: Vec<String>,
    /// First-car choices, listed only when this change completes the car
    /// choice on a save without a starter. Apply then requires one of them.
    pub starters: Vec<StarterChoice>,
    /// The choice this preview's `plan_id` binds, from `--starter`.
    pub starter: Option<String>,
    /// The directory of the decoded car images; `null` until `car-images`
    /// has run for the current content.
    pub car_images: Option<PathBuf>,
}

impl PreviewReport {
    /// Attach names and pictures from `content` to the server's preview.
    pub fn new(preview: Preview, content: &profile::content::Content) -> Self {
        let starters = preview
            .starters
            .into_iter()
            .map(|starter| {
                let definition = nfs_services::story::starters::parse(&starter.id);
                let name = definition
                    .and_then(|d| content.car_names.as_ref()?.get(&d))
                    .and_then(|entry| entry.names.long.clone())
                    .or(starter.name);
                let image = content
                    .car_images
                    .as_ref()
                    .and_then(|cached| cached.get(&starter.id));
                StarterChoice {
                    id: starter.id,
                    name,
                    image,
                }
            })
            .collect();
        Self {
            version: preview.version,
            account_id: preview.account_id,
            generation: preview.generation,
            source_checkpoint: preview.source_checkpoint,
            target_checkpoint: preview.target_checkpoint,
            operation_id: preview.operation_id,
            plan_id: preview.plan_id,
            completes: preview.completes,
            reopens: preview.reopens,
            can_apply: preview.can_apply,
            reasons: preview.reasons,
            starters,
            starter: preview.starter,
            car_images: content
                .car_images
                .as_ref()
                .map(|cached| cached.directory.clone()),
        }
    }
}

#[cfg(test)]
mod tests;
