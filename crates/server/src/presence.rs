// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Per-player Rich Presence participant logic. The gameplay scene's
//! `layer35_richpresence_schematic` spawns `gameplay/richpresencegamemodeplb`
//! for every player; each of its SyncedBools is a server
//! `ParticipantContextReporter`, true while the participant is held by a game
//! mode with any of the reporter's categories. The client turns the changes
//! into its Rich Presence state (race group, drift group), which is the
//! description its post-race snapshot carries.
//!
//! Official E1026 (amy-full-r4): the logic is created in the participant's
//! own frame (participant 362 and ghost 369 both at 31,935 ms, all bools
//! unset), so the listener creates it with the join ([`State::create`]),
//! and lives for the session; the race-group bool (serializer 10) became
//! true at 100,088 ms, in the host's next ghost frame after the sprint's game
//! mode (99,996 ms; the official host sends ghost frames every ~100 ms, E1026
//! sequenced host datagrams 99,088-100,988 ms), together with the event's
//! starting logics (eventstartinglogic and telemetry, created in that same
//! frame); the drift-group bool (serializer 7) true at 1,098,694 ms in the
//! drift contest mode's own frame and false at 1,239,788 ms, 200 ms before
//! that mode's deletion. A change is sent one host frame after the held mode
//! changes (the sprint's lead; the drift sample's same-frame value is not
//! modeled), and a release the same frame later (the official race release
//! was not decoded). Only this participant's own modes are reported: no
//! other players are invented offline.
use crate::prologue::membership::presentation::Definition;
use nfs_content::participant_logic::{Layout, Owner};
use nfs_world::replication::{
    Error, Record, Update as RecordUpdate,
    entity::{Kind, Update, creation::Asset},
    players::Players,
};
use std::collections::{BTreeMap, BTreeSet};

/// One host frame between a held-mode change and the reporter's value
/// (official E1026: the next ghost frame, 92 ms after the sprint mode's
/// creation; official ghost frames are ~100 ms apart, E994 and E1026). The
/// event step's own follow-up (`events::FOLLOW_MS`) uses the same frame, so
/// the value leaves with the event's starting logics as in E1026.
pub const DELAY_MS: u64 = 100;
/// Bound on the bools of the logic (the supported build has 15).
const MAX_FIELDS: usize = 64;
/// Bound on one bool's categories.
const MAX_CATEGORIES: usize = 16;
/// Bound on the participants one session reports.
const MAX_SESSIONS: usize = 64;

/// One bool serializer and its reporter's categories.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Field {
    pub serializer: usize,
    pub categories: BTreeSet<u32>,
}

#[derive(Clone, Debug)]
pub struct Content {
    spawn: Definition,
    /// The scene the logic is created in.
    scene: u32,
    fields: Vec<Field>,
}

impl Content {
    pub fn prepare(
        index: &mut nfs_content::assets::AssetIndex,
    ) -> Result<Self, nfs_content::Error> {
        use nfs_content::rich_presence::{BLUEPRINT, SCENE};
        let layout = index.participant_layout(SCENE, BLUEPRINT, Owner::Scene)?;
        let fields = index
            .rich_presence_reporters()?
            .into_iter()
            .map(|r| Field {
                serializer: r.serializer,
                categories: r.categories,
            })
            .collect();
        Self::new(layout, fields)
            .map_err(|e| nfs_content::Error::Content(format!("rich presence: {e:?}")))
    }

    /// Every field must name a distinct bool serializer of the layout and
    /// carry at least one category; every bool of the layout is reported.
    pub fn new(layout: Layout, fields: Vec<Field>) -> Result<Self, Error> {
        if fields.is_empty() || fields.len() > MAX_FIELDS {
            return Err(Error::Bound);
        }
        let bools: BTreeSet<usize> = layout
            .fields
            .iter()
            .enumerate()
            .filter(|(_, f)| f.kind == Kind::BoolProperty)
            .map(|(i, _)| i)
            .collect();
        let named: BTreeSet<usize> = fields.iter().map(|f| f.serializer).collect();
        if named.len() != fields.len()
            || named != bools
            || fields
                .iter()
                .any(|f| f.categories.is_empty() || f.categories.len() > MAX_CATEGORIES)
        {
            return Err(Error::Shape);
        }
        let scene = layout.scene_content_key;
        Ok(Self {
            spawn: Definition::new(layout)?,
            scene,
            fields,
        })
    }
    pub fn asset(&self) -> Asset {
        self.spawn.asset()
    }
    pub fn fields(&self) -> &[Field] {
        &self.fields
    }
    /// Whether the logic's own scene and every scene its references bind
    /// exist.
    fn ready(&self, players: &Players) -> bool {
        players.objects().scene(self.scene).is_some()
            && self
                .spawn
                .channels()
                .iter()
                .all(|&(key, _)| players.objects().scene(key).is_some())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Session {
    ghost: u16,
    /// The last sent value of each field (index into `Content::fields`);
    /// the logic is created with every bool unset, which the client reads
    /// as false.
    sent: Vec<bool>,
    /// A changed value and the time it is due.
    pending: BTreeMap<usize, (bool, u64)>,
}

/// The logics of one world session's participants.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    sessions: BTreeMap<u16, Session>,
    failed: bool,
}

impl State {
    /// The participant's Rich Presence logic ghost.
    pub fn ghost(&self, participant: u16) -> Option<u16> {
        self.sessions.get(&participant).map(|s| s.ghost)
    }
    /// The last sent value of `serializer` (None: no logic or no such bool).
    pub fn value(&self, content: &Content, participant: u16, serializer: usize) -> Option<bool> {
        let index = content
            .fields
            .iter()
            .position(|f| f.serializer == serializer)?;
        self.sessions.get(&participant)?.sent.get(index).copied()
    }
    pub fn failed(&self) -> bool {
        self.failed
    }
    /// Stop reporting for this session (a rejected update). Created logics
    /// stay as they are.
    pub fn disable(&mut self) {
        self.failed = true;
    }

    /// Create `participant`'s logic if it has none and its scenes exist: the
    /// join calls this so the logic leaves in the participant's own section
    /// (official E1026: one frame). None when it already exists, its scenes
    /// do not exist yet ([`State::advance`] creates it later) or reporting
    /// is disabled.
    pub fn create(
        &mut self,
        content: &Content,
        players: &mut Players,
        participant: u16,
    ) -> Result<Option<Record>, Error> {
        if self.failed
            || self
                .sessions
                .get(&participant)
                .is_some_and(|s| players.objects().get(s.ghost).is_some())
            || !content.ready(players)
        {
            return Ok(None);
        }
        if !self.sessions.contains_key(&participant) && self.sessions.len() >= MAX_SESSIONS {
            return Err(Error::Bound);
        }
        let record = content.spawn.spawn(players, participant)?;
        self.sessions.insert(
            participant,
            Session {
                ghost: record.id,
                sent: vec![false; content.fields.len()],
                pending: BTreeMap::new(),
            },
        );
        Ok(Some(record))
    }

    /// Create the logic for each of `participants` that has none (once its
    /// scene exists), forget participants that left, and send each bool's
    /// held-mode value [`DELAY_MS`] after it changes. `held` answers whether
    /// the participant is held by a mode with any of the categories; None
    /// (unknown content) keeps the current value.
    pub fn advance(
        &mut self,
        content: &Content,
        players: &mut Players,
        participants: &[u16],
        now_ms: u64,
        mut held: impl FnMut(u16, &BTreeSet<u32>) -> Option<bool>,
    ) -> Result<Vec<Record>, Error> {
        if self.failed {
            return Ok(Vec::new());
        }
        self.sessions
            .retain(|p, s| participants.contains(p) && players.objects().get(s.ghost).is_some());
        let mut records = Vec::new();
        for &participant in participants {
            if !self.sessions.contains_key(&participant) {
                match self.create(content, players, participant)? {
                    Some(record) => records.push(record),
                    None => continue,
                }
            }
            let session = self
                .sessions
                .get_mut(&participant)
                .ok_or(Error::UnknownObject)?;
            let mut due = Vec::new();
            for (index, field) in content.fields.iter().enumerate() {
                let Some(wanted) = held(participant, &field.categories) else {
                    continue;
                };
                if wanted == session.sent[index] {
                    session.pending.remove(&index);
                    continue;
                }
                let at = match session.pending.get(&index) {
                    Some(&(value, at)) if value == wanted => at,
                    _ => {
                        let at = now_ms.saturating_add(DELAY_MS);
                        session.pending.insert(index, (wanted, at));
                        at
                    }
                };
                if now_ms >= at {
                    due.push((index, wanted));
                }
            }
            if due.is_empty() {
                continue;
            }
            records.extend(update(players, session.ghost, content, &due)?);
            for (index, value) in due {
                session.pending.remove(&index);
                session.sent[index] = value;
            }
        }
        Ok(records)
    }
}

/// One update of the logic's due bools.
fn update(
    players: &mut Players,
    ghost: u16,
    content: &Content,
    due: &[(usize, bool)],
) -> Result<Option<Record>, Error> {
    let RecordUpdate::Entity { binding, .. } = &players
        .objects()
        .get(ghost)
        .ok_or(Error::UnknownObject)?
        .current
    else {
        return Err(Error::TypeMismatch);
    };
    let binding = binding.clone();
    let kinds = binding.profile()?.kinds().to_vec();
    let mut fields = vec![None; kinds.len()];
    for &(index, value) in due {
        let serializer = content.fields[index].serializer;
        if kinds.get(serializer) != Some(&Kind::BoolProperty) {
            return Err(Error::TypeMismatch);
        }
        fields[serializer] = Some(Update::BoolProperty(Some(value)));
    }
    players.change(ghost, RecordUpdate::Entity { binding, fields })
}

#[cfg(test)]
mod installed_tests;
#[cfg(test)]
mod tests;
