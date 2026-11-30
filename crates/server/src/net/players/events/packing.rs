// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! One event step's output in as few host frames as the official host uses.
//!
//! Official E1026 (amy-full-r4): the sprint's game-mode frame at 99,996 ms
//! creates the mode with its sound and intro logics and, in the same frame,
//! deletes the start area's objects, the free-roam driving-style scoring logic
//! and the traffic around the start (12 ghosts). Our step queued its
//! deletions as a section of their own after its creations, one more 50 ms
//! frame before the step's follow-up (story-base-r3: creations 525,550 ms,
//! deletions 525,600 ms).
use super::*;

/// `sections` (this step's creations and updates, in order) with `deleted`
/// in the last of them when it is a host section with records (packed, or the
/// raw setup of an AI registration step; the setup is encoded after the
/// deletions and does not apply to them) and the result still fits the step's
/// frame budget; otherwise the deletions follow in a section of their own,
/// after the creations, as before.
///
/// A section applies its deletions before its records. The world refuses to
/// remove an object another object still references, so no record of the
/// step names a deleted object; a record OF a deleted object (created or
/// changed in this step, then removed) keeps the deletions separate.
pub(super) fn pack_deletions(mut sections: Vec<Section>, deleted: Vec<u16>) -> Vec<Section> {
    if deleted.is_empty() {
        return sections;
    }
    let overlap = sections
        .iter()
        .flat_map(|s| &s.records)
        .any(|r| deleted.contains(&r.id));
    if !overlap
        && let Some(last) = sections.last()
        && !last.records.is_empty()
        && last.setup != Some(Setup::ContextOnly)
        && last.deleted.is_empty()
    {
        let mut merged = last.clone();
        merged.deleted = deleted.clone();
        let fits = merged
            .frame()
            .is_ok_and(|w| w.len() <= nfs_world::application::OUTBOUND_FRAME_BITS - 104);
        if fits {
            *sections.last_mut().expect("checked") = merged;
            return sections;
        }
    }
    sections.push(packed(Vec::new(), deleted));
    sections
}

/// `last` with `deleted` added to its deletions, when `last` is a host
/// section that may carry them (records under a packed or raw setup, or
/// deletions only; never a context-only or motion snapshot section), holds
/// no record of a deleted object, and the result still fits the step's frame
/// budget. For deletions another producer queued behind the step's last
/// frame that the official host sends in that frame.
pub(super) fn joined(last: &Section, deleted: &[u16]) -> Option<Section> {
    if deleted.is_empty()
        || (last.records.is_empty() && last.deleted.is_empty())
        || last.setup == Some(Setup::ContextOnly)
        || nfs_world::session::snapshots_only(last)
        || last.records.iter().any(|r| deleted.contains(&r.id))
    {
        return None;
    }
    let mut merged = last.clone();
    merged.deleted.extend(
        deleted
            .iter()
            .copied()
            .filter(|id| !last.deleted.contains(id)),
    );
    merged
        .frame()
        .is_ok_and(|w| w.len() <= nfs_world::application::OUTBOUND_FRAME_BITS - 104)
        .then_some(merged)
}
