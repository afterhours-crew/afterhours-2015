// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The intro's first-car choice, for edits that skip past it. The content
//! builder reads the authored choices; an edit that completes the choice on a
//! save without a starter grants exactly one of them in its own batch.
use super::{Branch, Catalog, Checkpoint, Policy, Prepared, Receipt as Story, rewards};
use crate::{inventory, progression::ParseError};
use nfs_storage::{Error, Op, Snapshot};
use nfs_world_core::items::{Guid, InventoryCatalog};
use serde_json::{Value as Json, json};

/// The intro garage shows three; the bound only limits prepared content.
pub const MAX_CHOICES: usize = 16;

/// Prepared content: the objective whose completion owns the first car and
/// the authored award definitions, in the intro garage's slot order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Starters {
    pub objective: u64,
    pub choices: Vec<Guid>,
}

fn guid(value: &Json) -> Result<Guid, ParseError> {
    let text = value
        .as_str()
        .filter(|s| s.len() == 32 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .ok_or(ParseError::Invalid)?;
    let mut out = [0; 16];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).map_err(|_| ParseError::Invalid)?;
    }
    if out == [0; 16] {
        return Err(ParseError::Invalid);
    }
    Ok(out)
}
pub fn text(guid: &Guid) -> String {
    guid.iter().map(|b| format!("{b:02x}")).collect()
}
/// A definition in the lowercase hexadecimal form records use.
pub fn parse(value: &str) -> Option<Guid> {
    guid(&Json::String(value.into())).ok()
}

impl Starters {
    /// `null` (or an absent field) is content prepared before first-car
    /// choices were exported. The objective must be an intro objective.
    pub fn from_json(value: &Json, catalog: &Catalog) -> Result<Option<Self>, ParseError> {
        if value.is_null() {
            return Ok(None);
        }
        let object = value
            .as_object()
            .filter(|o| o.len() == 2)
            .ok_or(ParseError::Invalid)?;
        let objective = object
            .get("objective")
            .and_then(Json::as_u64)
            .filter(|id| catalog.objective_ids(Branch::Intro).contains(id))
            .ok_or(ParseError::Invalid)?;
        let values = object
            .get("choices")
            .and_then(Json::as_array)
            .filter(|a| !a.is_empty())
            .ok_or(ParseError::Invalid)?;
        if values.len() > MAX_CHOICES {
            return Err(ParseError::Limit);
        }
        let choices = values.iter().map(guid).collect::<Result<Vec<_>, _>>()?;
        if choices
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != choices.len()
        {
            return Err(ParseError::Invalid);
        }
        Ok(Some(Self { objective, choices }))
    }
    pub fn to_json(&self) -> Json {
        json!({"objective": self.objective, "choices": self.choices.iter().map(text).collect::<Vec<_>>()})
    }
}

/// The chosen award and the catalog that builds its item tree.
#[derive(Clone, Copy)]
pub struct Choice<'a> {
    pub definition: Guid,
    pub catalog: &'a InventoryCatalog,
}

impl Policy<'_> {
    /// Whether moving to `target` completes the first-car objective on a save
    /// that has no starter: not completed, never awarded and not from an
    /// older save. Only then must the edit grant a choice.
    pub fn starter_due(
        &self,
        snapshot: &Snapshot,
        starters: &Starters,
        target: Checkpoint,
    ) -> Result<bool, Error> {
        let view = self.inspect(snapshot)?;
        let position = view.position_of(target)?;
        let index = view
            .milestones
            .iter()
            .position(|m| m.id == starters.objective)
            .ok_or(Error::Config)?;
        let milestone = &view.milestones[index];
        Ok(index < position
            && !milestone.completed
            && !milestone.reward_claimed
            && !milestone.existing)
    }

    /// [`Policy::jump`] that also grants the chosen first car into garage slot
    /// 0 when [`Policy::starter_due`]. The item tree, its receipt, the slot and
    /// the story state commit together; an exact retry is replayed without a
    /// second grant. A missing, unexpected or unlisted choice is refused.
    pub fn jump_with_starter(
        &self,
        snapshot: &Snapshot,
        expected: u64,
        operation: u64,
        target: Checkpoint,
        starters: Option<&Starters>,
        choice: Option<Choice<'_>>,
    ) -> Result<Prepared, inventory::Error> {
        if self.replay(snapshot, expected, operation, target, 0)? {
            return Ok(Prepared::Replayed);
        }
        if snapshot.generation != expected {
            return Err(Error::Conflict.into());
        }
        let due = match starters {
            Some(starters) => self.starter_due(snapshot, starters, target)?,
            None => false,
        };
        let (Some(starters), Some(choice)) = (starters.filter(|_| due), choice) else {
            if due || choice.is_some() {
                return Err(Error::Invalid.into());
            }
            return Ok(self.jump(snapshot, expected, operation, target)?);
        };
        if !starters.choices.contains(&choice.definition) {
            return Err(Error::Invalid.into());
        }
        let (receipt, mut effects) = self.grant_ops(
            snapshot,
            starters.objective,
            choice.definition,
            choice.catalog,
        )?;
        let mut slots = snapshot.garage.ok_or(Error::Config)?;
        rewards::make_primary(&mut slots, receipt.item);
        effects.push(Op::SetGarage(slots));
        let position = self.inspect(snapshot)?.position_of(target)?;
        Ok(self.prepare(
            snapshot,
            Story {
                operation,
                target,
                action: 0,
            },
            position,
            None,
            Some(starters.objective),
            effects,
        )?)
    }

    /// The first car an earlier edit or the authored selection granted.
    pub fn starter(&self, snapshot: &Snapshot, starters: &Starters) -> Result<Option<Guid>, Error> {
        Ok(self
            .reward(snapshot, starters.objective)?
            .map(|receipt| receipt.definition))
    }
}
