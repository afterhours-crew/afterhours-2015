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
//! like the native per-session delay list (inferred). The prefab's context
//! reporter reset is not modelled (its meaning is not established).
use super::*;
use nfs_content::progression::conditions::Fact;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Timer {
    pub deadline_ms: u64,
    pub queued: bool,
}

/// Re-evaluate every reminder against one committed generation. `draw`
/// returns the delay in seconds for a reminder whose gate just opened.
pub(super) fn reconcile(
    timers: &mut BTreeMap<(Manager, u32), Timer>,
    content: &crate::messages::Content,
    held: &BTreeSet<(Manager, u32)>,
    mut fact: impl FnMut(Fact) -> Option<bool>,
    world_ms: u64,
    mut draw: impl FnMut(&nfs_content::messages::reminders::Reminder) -> Option<f32>,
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
            continue;
        }
        let open = match reminder.gate.evaluate(&mut fact) {
            Ok(open) => open,
            Err(error) => {
                tracing::warn!(
                    producer = "phone reminder",
                    reason = "gate state unavailable",
                    hash = reminder.hash,
                    %error,
                    "reminder gate not evaluated; its timer is dropped"
                );
                false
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
            entry.insert(Timer {
                deadline_ms: world_ms.checked_add(ms).ok_or(replication::Error::Bound)?,
                queued: false,
            });
        }
    }
    Ok(())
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
        if !timer.queued && world_ms >= timer.deadline_ms {
            timer.queued = true;
            out.push(key);
        }
    }
    out
}

#[cfg(test)]
mod tests;
