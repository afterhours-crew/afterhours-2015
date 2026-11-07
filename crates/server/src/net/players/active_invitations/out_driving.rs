// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Out-driving invitations (`missionprefabs/isoutdrivingmessagesender`,
//! E1288 story-save 3.5 and 5.7). The prefab's AND of the objective's
//! `IsActive` and "out driving" starts a world-time delay on its rising edge
//! and resets it on its falling edge, so any gap (a loading screen, the
//! garage, a reset) restarts the full span. "Out driving" is the
//! participant's Alive State: the official `gameplay/alivestateplb` stays
//! live through race, drift and circuit events and is deleted at loading
//! screens, customization and for about 5 s at a reset (E1026, spike-circuit,
//! E1285), which is this server's presented free-roam participant. The delay
//! list is per session (not durable): a new session, a participant change or
//! a disconnect drops it.
use super::*;
use nfs_content::messages::out_driving::OutDriving;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Timer {
    participant: u16,
    pub deadline_ms: u64,
    pub queued: bool,
}

/// Advance every sender one evaluation: `eligible` holds the senders whose
/// objective is active in committed state and whose message is not stored;
/// `driving` whether `participant` is out driving now. Returns the senders
/// whose span elapsed, at most `capacity`, each queued once.
#[allow(clippy::too_many_arguments)]
pub(super) fn advance(
    timers: &mut BTreeMap<(Manager, u32), Timer>,
    content: &crate::messages::Content,
    senders: &[OutDriving],
    eligible: &BTreeSet<(Manager, u32)>,
    participant: u16,
    driving: bool,
    world_ms: u64,
    capacity: usize,
) -> Result<Vec<(Manager, u32)>, replication::Error> {
    if senders.len() > 16 {
        return Err(replication::Error::Bound);
    }
    let mut out = Vec::new();
    for sender in senders {
        let manager = content
            .manager(sender.manager)
            .ok_or(replication::Error::Shape)?;
        let key = (manager, sender.hash);
        if !driving || !eligible.contains(&key) {
            // Falling edge: the delay is reset and the latch cleared.
            timers.remove(&key);
            continue;
        }
        let mut timer = match timers.get(&key) {
            Some(timer) if timer.participant == participant => *timer,
            _ => {
                let ms = (f64::from(sender.seconds) * 1000.).ceil() as u64;
                Timer {
                    participant,
                    deadline_ms: world_ms.checked_add(ms).ok_or(replication::Error::Bound)?,
                    queued: false,
                }
            }
        };
        if !timer.queued && world_ms >= timer.deadline_ms && out.len() < capacity {
            timer.queued = true;
            out.push(key);
        }
        timers.insert(key, timer);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: u32 = 71;
    const KEY: (Manager, u32) = (Manager::Normal, HASH);
    const OBJECTIVE: u64 = 30;

    fn content() -> crate::messages::Content {
        super::super::tests::messages()
            .with_out_driving(vec![OutDriving {
                objective: OBJECTIVE,
                seconds: 30.,
                hash: HASH,
                manager: 3,
            }])
            .unwrap()
    }
    /// One session's sender state.
    #[derive(Default)]
    struct Session(BTreeMap<(Manager, u32), Timer>);
    impl Session {
        fn tick(&mut self, active: bool, driving: bool, world_ms: u64) -> Vec<(Manager, u32)> {
            self.tick_as(19, active, driving, world_ms)
        }
        fn tick_as(
            &mut self,
            participant: u16,
            active: bool,
            driving: bool,
            world_ms: u64,
        ) -> Vec<(Manager, u32)> {
            let content = content();
            let eligible = if active {
                BTreeSet::from([KEY])
            } else {
                BTreeSet::new()
            };
            advance(
                &mut self.0,
                &content,
                &content.out_driving,
                &eligible,
                participant,
                driving,
                world_ms,
                4,
            )
            .unwrap()
        }
    }

    #[test]
    fn thirty_seconds_of_driving_with_the_objective_active_send_once() {
        let mut s = Session::default();
        assert!(s.tick(true, true, 1_000).is_empty());
        assert!(s.tick(true, true, 30_999).is_empty());
        assert_eq!(s.tick(true, true, 31_000), [KEY]);
        assert!(s.tick(true, true, 40_000).is_empty());
        // Stored: the message is no longer eligible and never sent again.
        assert!(s.tick(false, true, 50_000).is_empty());
        assert!(s.0.is_empty());
    }

    #[test]
    fn any_gap_in_driving_restarts_the_full_span() {
        let mut s = Session::default();
        s.tick(true, true, 0);
        // A loading screen, the garage or a reset at 29.9 s.
        assert!(s.tick(true, false, 29_900).is_empty());
        assert!(s.0.is_empty());
        assert!(s.tick(true, true, 35_000).is_empty());
        assert!(s.tick(true, true, 64_999).is_empty());
        assert_eq!(s.tick(true, true, 65_000), [KEY]);
    }

    #[test]
    fn an_objective_completed_before_the_span_sends_nothing() {
        let mut s = Session::default();
        s.tick(true, true, 0);
        assert!(s.tick(false, true, 20_000).is_empty());
        assert!(s.tick(false, true, 40_000).is_empty());
        assert!(s.0.is_empty());
    }

    #[test]
    fn a_new_session_or_participant_rearms_and_capacity_defers() {
        let mut s = Session::default();
        s.tick(true, true, 0);
        // Not durable: a restarted session starts its own span.
        let mut restarted = Session::default();
        assert!(restarted.tick(true, true, 20_000).is_empty());
        assert_eq!(restarted.tick(true, true, 50_000), [KEY]);
        // Another participant of the session restarts the span.
        assert!(s.tick_as(20, true, true, 20_000).is_empty());
        assert_eq!(s.tick_as(20, true, true, 50_000), [KEY]);
        // No queue room: deferred, then sent.
        let content = content();
        let mut timers = BTreeMap::new();
        let eligible = BTreeSet::from([KEY]);
        let senders = content.out_driving.clone();
        let run = |timers: &mut BTreeMap<_, _>, at, capacity| {
            advance(
                timers, &content, &senders, &eligible, 19, true, at, capacity,
            )
            .unwrap()
        };
        assert!(run(&mut timers, 0, 0).is_empty());
        assert!(run(&mut timers, 30_000, 0).is_empty());
        assert_eq!(run(&mut timers, 30_001, 1), [KEY]);
    }
}
