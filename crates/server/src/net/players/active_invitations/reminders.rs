// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Gated phone reminders (`missionprefabs/reminderswitchgated`, E1288 story
//! rewards section 3.3). A reminder's delay starts when its gate (objective
//! active and one of its invitations read) becomes true in committed state,
//! with a duration drawn in the authored [min, max] range (1200-1800 s of
//! world time), and is dropped when the gate becomes false. When it elapses
//! the unique sender's message is appended once. The gate observed at session
//! start counts as a change (E1026 flow 9: the speed reminder 1,522.6 s after
//! world start). Nothing is durable: a new session draws and waits again,
//! like the native per-session delay list (inferred).
//!
//! The prefab's `ParticipantContextReporter` resets the delay when the
//! participant is held by a game mode carrying all of the objective's result
//! categories (E1288 story-save 3.3: its referer link is the objective's own
//! `DetailsReferer`; canonical `CONTEXT_MATCH`). `Delay.Reset` cancels the
//! pending entry and does not restart it, and `Delay.In` fires only on the
//! gate's rising edge, so the reminder is not re-armed until the gate closes
//! and opens again (in practice: the next session). Being held by another
//! objective's event does not cancel it (E1026 1,557.994 s: the speed
//! reminder arrived during the drift contest).
use super::*;
use nfs_content::{messages::reminders::Reminder, progression::conditions::Fact};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Timer {
    Armed {
        deadline_ms: u64,
        queued: bool,
    },
    /// Reset by the context reporter while the gate stayed open.
    Spent,
}

/// Re-evaluate every reminder against one committed generation. `draw`
/// returns the delay in seconds for a reminder whose gate just opened;
/// `context` whether the participant is held by the reminder's objective's
/// game mode (None: not known now).
#[allow(clippy::too_many_arguments)]
pub(super) fn reconcile(
    timers: &mut BTreeMap<(Manager, u32), Timer>,
    warned: &mut BTreeSet<(Manager, u32)>,
    content: &crate::messages::Content,
    held: &BTreeSet<(Manager, u32)>,
    mut fact: impl FnMut(Fact) -> Option<bool>,
    world_ms: u64,
    mut draw: impl FnMut(&Reminder) -> Option<f32>,
    mut context: impl FnMut(&Reminder) -> Option<bool>,
) -> Result<(), replication::Error> {
    if content.reminders.len() > 64 {
        return Err(replication::Error::Bound);
    }
    for reminder in &content.reminders {
        let manager = content
            .manager(reminder.manager)
            .ok_or(replication::Error::Shape)?;
        let key = (manager, reminder.hash);
        // A unique sender never sends twice.
        if held.contains(&key) {
            timers.remove(&key);
            warned.remove(&key);
            continue;
        }
        let open = match reminder.gate.evaluate(&mut fact) {
            Ok(open) => {
                warned.remove(&key);
                open
            }
            Err(error) => {
                // Unknown state is not a closed gate: keep an armed delay
                // and a spent one as they are.
                if warned.insert(key) {
                    tracing::warn!(
                        producer = "phone reminder",
                        reason = "gate state unavailable",
                        hash = reminder.hash,
                        %error,
                        "reminder gate not evaluated; its timer is kept"
                    );
                }
                continue;
            }
        };
        if !open {
            timers.remove(&key);
            continue;
        }
        if let std::collections::btree_map::Entry::Vacant(entry) = timers.entry(key) {
            let Some(seconds) = draw(reminder).filter(|s| s.is_finite() && *s >= 0.) else {
                tracing::warn!(
                    producer = "phone reminder",
                    reason = "delay draw failed",
                    hash = reminder.hash,
                    "reminder timer not started"
                );
                continue;
            };
            let ms = (f64::from(seconds) * 1000.).ceil() as u64;
            entry.insert(Timer::Armed {
                deadline_ms: world_ms.checked_add(ms).ok_or(replication::Error::Bound)?,
                queued: false,
            });
        }
        // The gate's CompareBool is connected before the context reporter
        // (installed prefab connection order), so a delay armed in this
        // evaluation is reset at once when the participant is already held.
        spend(timers, key, reminder, &mut context);
    }
    Ok(())
}

fn spend(
    timers: &mut BTreeMap<(Manager, u32), Timer>,
    key: (Manager, u32),
    reminder: &Reminder,
    context: &mut impl FnMut(&Reminder) -> Option<bool>,
) {
    if let Some(timer @ Timer::Armed { queued: false, .. }) = timers.get_mut(&key)
        && context(reminder) == Some(true)
    {
        *timer = Timer::Spent;
        tracing::info!(
            hash = reminder.hash,
            objective = reminder.objective,
            "phone reminder reset by its objective's game mode"
        );
    }
}

/// The context reset between committed generations: an armed reminder whose
/// participant is now held by its objective's game mode is spent.
pub(super) fn reset_by_context(
    timers: &mut BTreeMap<(Manager, u32), Timer>,
    content: &crate::messages::Content,
    mut context: impl FnMut(&Reminder) -> Option<bool>,
) {
    for reminder in &content.reminders {
        let Some(manager) = content.manager(reminder.manager) else {
            continue;
        };
        spend(timers, (manager, reminder.hash), reminder, &mut context);
    }
}

/// The reminders whose delay elapsed, at most `capacity`, now queued once.
pub(super) fn due(
    timers: &mut BTreeMap<(Manager, u32), Timer>,
    world_ms: u64,
    capacity: usize,
) -> Vec<(Manager, u32)> {
    let mut out = Vec::new();
    for (&key, timer) in timers.iter_mut() {
        if out.len() >= capacity {
            break;
        }
        if let Timer::Armed {
            deadline_ms,
            queued,
        } = timer
            && !*queued
            && world_ms >= *deadline_ms
        {
            *queued = true;
            out.push(key);
        }
    }
    out
}

#[cfg(test)]
mod tests;
