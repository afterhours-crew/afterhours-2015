// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The main progression ghost's synced bools on the wire (E1288 research
//! round 4, synced bools; `crate::progression::synced_bools` evaluates them).
//!
//! - Creation: every Bool field is a present initial value (the committed
//!   value, false by default) and its update part absent (official: 164 of
//!   164 visible initials present; the update part absent in 7 of 8
//!   creations). A restored TRUE therefore reaches the client in the
//!   creation's initial values, one of the three official forms (MRO field
//!   16; E1285 used the update part, E1026/E912/spike-circuit an update
//!   139-185 ms later; what selects the form is unknown).
//! - A committed change: one entity update of the participant's main root
//!   carrying only the Bool fields that changed in that commit, several
//!   when several changed (MRO row 110352: fields 47, 49, 50), never other
//!   kinds (0 of 41 official updates) and never an unchanged value (no
//!   re-send in any decoded span). TRUE after an invitation's read in the
//!   READ commit's own pass (official 67-177 ms after the READ, median 148,
//!   21 of 21 checkable reads); FALSE in the commit that completes the
//!   gate's objective (13 samples at the completion's row time or up to
//!   200 ms before its method-2 RPC).
use super::*;
use crate::progression::{Branch, synced_bools::SyncedBools};

/// The participant's main progression root ghost, if created.
pub(super) fn main_root(
    players: &Players,
    progression: &crate::progression::Content,
    participant: u16,
) -> Option<u16> {
    let asset = progression.construction.blueprint(Branch::Main)?.asset();
    let mut roots = players
        .objects()
        .iter()
        .filter_map(|(id, o)| match &o.initial {
            replication::Initial::Entity { prefix, fields }
                if prefix.asset == asset
                    && matches!(fields.first(),
                        Some(replication::entity::Initial::Root { reference, .. })
                            if *reference == participant) =>
            {
                Some(id)
            }
            _ => None,
        });
    let root = roots.next()?;
    roots.next().is_none().then_some(root)
}

/// The modelled fields' committed values. A failed evaluation, or a field
/// whose inputs the committed state cannot answer, is logged: such a field
/// is sent false.
pub(super) fn evaluate(
    progression: &crate::progression::Content,
    loaded: &crate::persistent::Loaded,
) -> Option<SyncedBools> {
    match progression.synced_bools(loaded) {
        Ok(values) => {
            if !values.unavailable.is_empty() {
                tracing::warn!(
                    producer = "synced bools",
                    reason = "condition input unavailable",
                    fields = ?values.unavailable,
                    "main progression bools sent false"
                );
            }
            Some(values)
        }
        Err(error) => {
            tracing::warn!(
                producer = "synced bools",
                reason = "committed state unavailable",
                ?error,
                "main progression bools not evaluated"
            );
            None
        }
    }
}

/// One entity update of `participant`'s main progression root carrying only
/// the Bool fields whose value in `values` differs from the ghost's; `None`
/// when nothing changed or the root does not exist yet.
pub(super) fn update(
    players: &mut Players,
    progression: &crate::progression::Content,
    values: &BTreeMap<usize, bool>,
    participant: u16,
) -> Result<Option<replication::Record>, replication::Error> {
    let Some(ghost) = main_root(players, progression, participant) else {
        return Ok(None);
    };
    update_fields(
        players,
        ghost,
        values.iter().map(|(&index, &value)| (index, value)),
    )
}

/// Update the single synced bool on an Alive or Restart logic. Some legacy
/// or constructed layouts have no such field. Never pick an ambiguous field.
pub(super) fn update_choice(
    players: &mut Players,
    ghost: u16,
    value: bool,
) -> Result<Option<replication::Record>, replication::Error> {
    let Some(replication::Initial::Entity { fields, .. }) =
        players.objects().get(ghost).map(|object| &object.initial)
    else {
        return Ok(None);
    };
    let mut bools = fields.iter().enumerate().filter_map(|(i, field)| {
        if let replication::entity::Initial::BoolProperty(current) = field {
            Some((i, *current))
        } else {
            None
        }
    });
    let Some((index, current)) = bools.next() else {
        return Ok(None);
    };
    if bools.next().is_some() || current == Some(value) {
        return Ok(None);
    }
    update_fields(players, ghost, [(index, value)])
}

fn update_fields(
    players: &mut Players,
    ghost: u16,
    values: impl IntoIterator<Item = (usize, bool)>,
) -> Result<Option<replication::Record>, replication::Error> {
    use replication::entity::{Initial, Update};
    let object = players
        .objects()
        .get(ghost)
        .ok_or(replication::Error::UnknownObject)?;
    let (
        replication::Initial::Entity {
            fields: current, ..
        },
        replication::Update::Entity { binding, .. },
    ) = (&object.initial, &object.current)
    else {
        return Err(replication::Error::TypeMismatch);
    };
    let mut fields = vec![None; current.len()];
    let mut changed = false;
    for (index, value) in values {
        let Some(Initial::BoolProperty(now)) = current.get(index) else {
            return Err(replication::Error::TypeMismatch);
        };
        if *now != Some(value) {
            fields[index] = Some(Update::BoolProperty(Some(value)));
            changed = true;
        }
    }
    if !changed {
        return Ok(None);
    }
    let binding = binding.clone();
    players.change(ghost, replication::Update::Entity { binding, fields })
}

/// The section of one synced-bool update.
pub(super) fn section(record: replication::Record) -> Section {
    Section {
        float_bits: None,
        flag: false,
        deleted: vec![],
        setup: Some(Setup::Packed {
            tag: None,
            width: None,
            axes: [None; 3],
        }),
        records: vec![record],
    }
}

impl PlayerListener {
    /// Bring every owned participant's main progression root to the values
    /// of the committed generation, once per generation. A story commit has
    /// sent its own update already (`story_committed`), so this finds no
    /// change then; it covers a generation adopted without that pass (a
    /// story result refused because a credit's newer generation was adopted
    /// first). Credits themselves change no gate input: they complete no
    /// objective (an event's story objective completes through the story
    /// worker) and read no message. Queue pressure defers the whole step.
    pub(super) fn advance_synced_bools(&mut self) -> Result<(), replication::Error> {
        let (Some(progression), Some(loaded)) = (&self.progression, &self.persistent) else {
            return Ok(());
        };
        let generation = loaded.generation();
        if self.synced_bools_generation == Some(generation) {
            return Ok(());
        }
        if progression
            .construction
            .blueprint(Branch::Main)
            .is_none_or(|b| b.bool_conditions().is_empty())
        {
            self.synced_bools_generation = Some(generation);
            return Ok(());
        }
        let participants: Vec<u16> = self
            .players
            .player_participants()
            .filter(|&p| {
                self.players
                    .owns_participant(HOST_SELECTOR as u8, self.persona, p)
            })
            .collect();
        let Some(values) = (!participants.is_empty())
            .then(|| evaluate(progression, loaded))
            .flatten()
        else {
            self.synced_bools_generation = Some(generation);
            return Ok(());
        };
        let mut players = self.players.clone();
        let mut records = Vec::new();
        for participant in participants {
            if let Some(record) = update(&mut players, progression, &values.values, participant)? {
                records.push(record);
            }
        }
        if records.len() > MAX_PENDING.saturating_sub(self.outbound.sections.len()) {
            return Ok(());
        }
        self.players = players;
        for record in records {
            self.outbound.push_section(section(record));
        }
        self.synced_bools_generation = Some(generation);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
