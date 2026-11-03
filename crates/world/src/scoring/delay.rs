// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Ordered fresh-session delays with caller-owned, fixed-size event context.
//! This models the queue, not a wire context schema or engine time-scale table.
use super::{
    Error,
    events::{Handler as EventHandler, MAX_NODES},
    finite,
};
use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
pub const IN: u32 = super::nodes::IN;
pub const OUT: u32 = super::nodes::OUT;
pub const RESET: u32 = super::nodes::RESET;
/// Observed alternate input that replaces pending work for positive delays.
pub const RETRIGGER: u32 = 0x4db6_54d2;
pub const DELAY: u32 = 0x0c71_8d70;
pub const MAX_PENDING: usize = 4096;
pub const MAX_PER_NODE: usize = 255;
pub const MAX_CONTEXT_BYTES: usize = 256;

/// Append order of delay entries. The native host keeps one delay list per
/// realm, shared by every logic and participant there, and appends at its
/// tail (NFS16 0x3754b40; update walk 0x376eb30). Managers that share one
/// sequence number their entries in that common order, so a host can walk
/// several sessions' queues as one list (`Session::step_delay`). A manager
/// alone keeps its own sequence. Ids taken by a rolled-back candidate are
/// skipped; only their order matters. The source is not part of equality.
#[derive(Clone, Debug, Default)]
pub struct Sequence(Arc<AtomicU64>);
impl PartialEq for Sequence {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Sequence {
    pub fn new() -> Self {
        Self::default()
    }
    /// Whether both managers number entries from the same source.
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    fn next(&self) -> Result<u64, Error> {
        let id = self.0.fetch_add(1, Ordering::Relaxed);
        if id == u64::MAX {
            return Err(Error::Bound);
        }
        Ok(id)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Definition {
    pub auto_start: bool,
    pub run_once: bool,
    pub remove_duplicates: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Node {
    definition: Definition,
    initialized: bool,
    fired: bool,
}
#[derive(Clone, Debug, PartialEq)]
struct Entry<C: Copy> {
    id: u64,
    node: u16,
    remaining: f32,
    context: C,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Manager<C: Copy> {
    nodes: usize,
    definitions: BTreeMap<u16, Node>,
    queue: Vec<Entry<C>>,
    sequence: Sequence,
    updating: bool,
    cursor: Option<u64>,
}
pub(crate) enum Command {
    None,
    Schedule { replace: bool },
    ImmediateOrSchedule { replace: bool },
}
impl<C: Copy> Manager<C> {
    /// Adapter for an external owner of ordinary replacement delays. Uses the
    /// same ordered float32 queue as graph execution. Do not mix this adapter
    /// with graph initialization/reentrant dispatch on the same manager.
    pub fn replace_owned(&mut self, node: u16, seconds: f32, context: C) -> Result<(), Error> {
        finite(seconds)?;
        let definition = self
            .definitions
            .get(&node)
            .ok_or(Error::UnknownNode)?
            .definition;
        if self.updating
            || seconds <= 0.0
            || definition.auto_start
            || definition.run_once
            || !definition.remove_duplicates
        {
            return Err(Error::InvalidGraph);
        }
        self.schedule(node, seconds, context, true)
    }

    pub fn cancel_owned(&mut self, node: u16) -> Result<(), Error> {
        self.pending(node)?;
        if self.updating {
            return Err(Error::InvalidGraph);
        }
        self.cancel(node);
        Ok(())
    }

    /// Advance a caller-supplied world-clock delta with unit scale. The caller
    /// retains fired contexts until downstream queue capacity is available.
    pub fn advance_owned(&mut self, delta: f32) -> Result<Vec<(u16, C)>, Error> {
        finite(delta)?;
        if delta < 0.0 {
            return Err(Error::InvalidGraph);
        }
        let mut next = self.clone();
        next.begin_update()?;
        let mut output = vec![];
        while next.current_node()?.is_some() {
            if let Some(value) = next.advance(delta, 1.0)? {
                output.push(value);
            }
        }
        next.end_update();
        *self = next;
        Ok(output)
    }

    /// Context must be a plain value or owned identity, with no external mutable
    /// state. Copy and this size bound prevent retaining an arbitrary heap payload.
    pub fn new(nodes: usize, definitions: &[(u16, Definition)]) -> Result<Self, Error> {
        if nodes == 0
            || nodes > MAX_NODES
            || definitions.len() > MAX_NODES
            || std::mem::size_of::<C>() > MAX_CONTEXT_BYTES
        {
            return Err(Error::Bound);
        }
        let mut result = Self {
            nodes,
            definitions: BTreeMap::new(),
            queue: vec![],
            sequence: Sequence::default(),
            updating: false,
            cursor: None,
        };
        for &(node, definition) in definitions {
            if node as usize >= nodes {
                return Err(Error::UnknownNode);
            }
            if result
                .definitions
                .insert(
                    node,
                    Node {
                        definition,
                        initialized: false,
                        fired: false,
                    },
                )
                .is_some()
            {
                return Err(Error::InvalidGraph);
            }
        }
        Ok(result)
    }
    pub fn pending(&self, node: u16) -> Result<usize, Error> {
        if !self.definitions.contains_key(&node) {
            return Err(Error::UnknownNode);
        }
        Ok(self.queue.iter().filter(|e| e.node == node).count())
    }
    /// Number later entries from a sequence shared with other managers. Only
    /// an idle manager with no pending entries may join one.
    pub fn share(&mut self, sequence: &Sequence) -> Result<(), Error> {
        if self.updating || !self.queue.is_empty() {
            return Err(Error::InvalidGraph);
        }
        self.sequence = sequence.clone();
        Ok(())
    }
    /// The first pending entry after `after` in append order.
    pub fn next_after(&self, after: Option<u64>) -> Option<u64> {
        self.queue
            .iter()
            .map(|e| e.id)
            .find(|&id| after.is_none_or(|after| id > after))
    }
    /// The most recently appended pending entry.
    pub fn last(&self) -> Option<u64> {
        self.queue.last().map(|e| e.id)
    }
    pub fn sequence(&self) -> &Sequence {
        &self.sequence
    }
    /// Begin an update that visits only entry `id`, for a walk merged across
    /// managers. False when the entry is no longer pending.
    pub(crate) fn begin_entry(&mut self, id: u64) -> Result<bool, Error> {
        if self.updating {
            return Err(Error::InvalidGraph);
        }
        if !self.queue.iter().any(|e| e.id == id) {
            return Ok(false);
        }
        self.updating = true;
        self.cursor = Some(id);
        Ok(true)
    }
    pub(crate) fn nodes(&self) -> usize {
        self.nodes
    }
    pub(crate) fn initialize(&mut self, node: u16) -> Result<Command, Error> {
        let n = self.definitions.get_mut(&node).ok_or(Error::UnknownNode)?;
        if n.initialized {
            return Err(Error::InvalidGraph);
        }
        n.initialized = true;
        if n.definition.auto_start {
            n.fired = true;
            Ok(Command::Schedule {
                replace: n.definition.remove_duplicates,
            })
        } else {
            Ok(Command::None)
        }
    }
    pub(crate) fn event(&mut self, node: u16, event: u32) -> Result<Command, Error> {
        let n = self.definitions.get_mut(&node).ok_or(Error::UnknownNode)?;
        if !n.initialized {
            return Err(Error::InvalidGraph);
        }
        match event {
            IN => {
                if n.definition.run_once && n.fired {
                    return Ok(Command::None);
                }
                n.fired = true;
                Ok(Command::ImmediateOrSchedule {
                    replace: n.definition.remove_duplicates,
                })
            }
            RETRIGGER => Ok(Command::ImmediateOrSchedule { replace: true }),
            RESET => {
                n.fired = false;
                self.cancel(node);
                Ok(Command::None)
            }
            _ => Err(Error::UnsupportedEvent),
        }
    }
    fn cancel(&mut self, node: u16) {
        let mut index = 0;
        while index < self.queue.len() {
            if self.queue[index].node == node {
                if self.cursor == Some(self.queue[index].id) {
                    self.cursor = self.queue.get(index + 1).map(|e| e.id);
                }
                self.queue.remove(index);
            } else {
                index += 1;
            }
        }
    }
    pub(crate) fn schedule(
        &mut self,
        node: u16,
        remaining: f32,
        context: C,
        replace: bool,
    ) -> Result<(), Error> {
        finite(remaining)?;
        if replace {
            self.cancel(node);
        }
        if self.queue.len() >= MAX_PENDING || self.pending(node)? >= MAX_PER_NODE {
            return Err(Error::Bound);
        }
        let id = self.sequence.next()?;
        self.queue.push(Entry {
            id,
            node,
            remaining,
            context,
        });
        Ok(())
    }
    pub(crate) fn begin_update(&mut self) -> Result<(), Error> {
        // Engine updates are top-level operations, not recursive graph inputs.
        if self.updating {
            return Err(Error::InvalidGraph);
        }
        self.updating = true;
        self.cursor = self.queue.first().map(|e| e.id);
        Ok(())
    }
    pub(crate) fn current_node(&self) -> Result<Option<u16>, Error> {
        self.cursor
            .map(|id| {
                self.queue
                    .iter()
                    .find(|e| e.id == id)
                    .map(|e| e.node)
                    .ok_or(Error::InvalidGraph)
            })
            .transpose()
    }
    pub(crate) fn advance(&mut self, delta: f32, scale: f32) -> Result<Option<(u16, C)>, Error> {
        finite(scale)?;
        let id = self.cursor.ok_or(Error::InvalidGraph)?;
        let index = self
            .queue
            .iter()
            .position(|e| e.id == id)
            .ok_or(Error::InvalidGraph)?;
        self.cursor = self.queue.get(index + 1).map(|e| e.id);
        let entry = &mut self.queue[index];
        entry.remaining = finite(entry.remaining - scale * delta)?;
        if entry.remaining <= 0.0 {
            let entry = self.queue.remove(index);
            Ok(Some((entry.node, entry.context)))
        } else {
            Ok(None)
        }
    }
    pub(crate) fn end_update(&mut self) {
        self.updating = false;
        self.cursor = None;
    }
}
/// Keep this manager in the same candidate as other scoring state. Context is a
/// bounded local identity/value, never a borrowed packet or fabricated wire data.
pub trait Handler: EventHandler {
    type Context: Copy;
    fn delays(&mut self) -> &mut Manager<Self::Context>;
    fn delay_input(&self, node: u16) -> Result<f32, Error>;
    /// Resolve the authored time domain and current engine-context scale.
    fn delay_scale(&self, node: u16) -> Result<f32, Error>;
    fn delay_output(
        &mut self,
        node: u16,
        context: Self::Context,
        dispatch: &mut super::events::Dispatch<'_>,
    ) -> Result<(), Error>;
}
#[cfg(test)]
mod tests;
