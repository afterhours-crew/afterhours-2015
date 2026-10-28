// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Shared CLI records. The server owns edits; launchers only consume records.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "story-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Milestone {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "story-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Preview {
    pub version: u32,
    pub account_id: String,
    pub generation: String,
    pub source_checkpoint: String,
    pub target_checkpoint: String,
    pub operation_id: String,
    /// Binds the exact save file, account, generation, target and prepared rules.
    pub plan_id: String,
    pub completes: Vec<Milestone>,
    pub reopens: Vec<Milestone>,
    pub can_apply: bool,
    pub reasons: Vec<String>,
    /// First-car choices, listed only when this change completes the car
    /// choice on a save without a starter. Apply then requires one of them.
    #[serde(default)]
    pub starters: Vec<Starter>,
    /// The choice this preview's `plan_id` binds, from `--starter`.
    #[serde(default)]
    pub starter: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "story-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Starter {
    /// Item definition GUID, 32 lowercase hexadecimal digits.
    pub id: String,
    /// The game's car name when the installation provides one.
    pub name: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "story-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Backup {
    /// One immutable directory under artifacts/story-backups, never a path.
    pub id: String,
    pub generation: String,
    pub database_sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "story-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Applied {
    pub version: u32,
    pub account_id: String,
    pub previous_generation: String,
    pub generation: String,
    pub target_checkpoint: String,
    pub replayed: bool,
    pub backup: Backup,
    /// The first car granted into garage slot 0 by this edit, once.
    #[serde(default)]
    pub starter: Option<String>,
}
