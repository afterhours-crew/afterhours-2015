// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! World-clock objective delays. Reconciliation reads committed account state;
//! expiry only queues a transaction and never marks an objective completed.
use super::{Failure, Objective};
use nfs_content::progression::delays::Delay;
use nfs_world::replication::Error;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn validate(definitions: &[Delay], known: &BTreeSet<u64>) -> Result<(), Failure> {
    if definitions.len() > 64 {
        return Err(Failure::BodyLimit);
    }
    let mut ids = BTreeSet::new();
    for definition in definitions {
        if !known.contains(&definition.objective)
            || !ids.insert(definition.objective)
            || definition.duration > std::time::Duration::from_secs(4800)
        {
            return Err(Failure::ProfileConfig);
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Timer {
    /// The world time at which the delay ends and its expiry is announced.
    deadline_ms: u64,
    /// The world time at which the expiry's transaction is handed to the
    /// account worker: the deadline, or a result timer's commit lead before
    /// it (`ResultOrigin::commit_lead_ms`).
    dispatch_ms: u64,
    queued: bool,
}
/// The clock of a delay that this participant's own accepted event result
/// activates (`State::confirm_result`). Two separate facts, both measured on
/// the official wire (E1026 flow 9, 2 of 2 opening sprints):
///
/// - the delay runs from one host frame before the frame that carries the
///   result's completion calls and the cooldown's creation (269,691 ms for
///   the calls at 269,798 ms; 809,593 ms for the calls at 809,698 ms), so
///   its expiry leaves 9,894 / 9,895 ms after those calls and one frame
///   before the cooldown's deletion (279,692 vs 279,793 ms; 819,593 vs
///   819,693 ms). `origin_ms` is that earlier frame;
/// - the expiry's calls leave in the frame the delay ends in (279,692 =
///   269,691 + 10,001 ms). Here an expiry is a durable transaction on the
///   account worker and is announced only after it commits, one world pass
///   after it was handed over. `commit_lead_ms` hands it over that much
///   before the deadline; the session holds the committed announcement
///   until the deadline (`State::announcement_held`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ResultOrigin {
    pub(crate) origin_ms: u64,
    pub(crate) commit_lead_ms: u64,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct State {
    generation: Option<u64>,
    last_ms: Option<u64>,
    /// This participant's accepted event transition, qualified by its durable
    /// story callback. Other accounts and restored sessions have no such origin.
    result_origin: Option<(u64, ResultOrigin)>,
    timers: BTreeMap<u64, Timer>,
    /// Per early-completing timer (`advance_early`): the deadline it was
    /// armed with and the value cached then (None: unreadable).
    cached: BTreeMap<u64, (u64, Option<i32>)>,
}
impl State {
    pub(crate) fn generation(&self) -> Option<u64> {
        self.generation
    }
    pub(crate) fn confirm_result(&mut self, generation: u64, origin: ResultOrigin) {
        if self.generation.is_some_and(|current| current < generation)
            && self.last_ms.is_some_and(|last| origin.origin_ms <= last)
        {
            self.result_origin = Some((generation, origin));
        }
    }
    /// Whether `objective`'s expiry was handed to the worker ahead of its
    /// deadline and that deadline has not come: its committed completion is
    /// announced on the deadline's tick, not when the worker answers. False
    /// for every timer without a commit lead (restored sessions, delays
    /// armed by another commit), which announce as soon as they commit.
    pub(crate) fn announcement_held(&self, objective: u64, now_ms: u64) -> bool {
        self.timers
            .get(&objective)
            .is_some_and(|timer| timer.queued && now_ms < timer.deadline_ms)
    }
    #[cfg(test)]
    pub(crate) fn advance(
        &mut self,
        definitions: &[Delay],
        generation: u64,
        now_ms: u64,
        objective: impl FnMut(u64) -> Option<Objective>,
        capacity: usize,
    ) -> Result<Vec<u64>, Error> {
        self.advance_from(definitions, generation, None, now_ms, objective, capacity)
    }
    /// Reconcile the timers with committed `generation` and return the
    /// objectives whose expiry transaction is due at `now_ms`: at the
    /// deadline, or a confirmed result's commit lead before it (see
    /// `ResultOrigin`). `committed_ms` is the world time at which
    /// that generation was announced, when this connection announced it: a
    /// delay it activates runs from then (E1026 flow 9: the invitation
    /// 10,001 / 10,000 ms after the host tick before the completion calls),
    /// provided that time is the last tick this state advanced on (the
    /// commit happened between that tick and this one); otherwise (a
    /// restored session, a participant not yet timed, a generation from
    /// elsewhere) from `now_ms`.
    pub(crate) fn advance_from(
        &mut self,
        definitions: &[Delay],
        generation: u64,
        committed_ms: Option<u64>,
        now_ms: u64,
        mut objective: impl FnMut(u64) -> Option<Objective>,
        capacity: usize,
    ) -> Result<Vec<u64>, Error> {
        if definitions.len() > 64
            || self.last_ms.is_some_and(|last| now_ms < last)
            || self
                .generation
                .is_some_and(|previous| generation < previous)
        {
            return Err(Error::Shape);
        }
        let (armed_ms, commit_lead_ms) = match (self.result_origin, committed_ms, self.last_ms) {
            (Some((bound, result)), _, _) if bound == generation => {
                (result.origin_ms, result.commit_lead_ms)
            }
            // The commit's tick is the last one this state advanced on.
            (_, Some(committed), Some(last)) if committed == last => (committed, 0),
            _ => (now_ms, 0),
        };
        let mut next = self.clone();
        if next
            .result_origin
            .is_some_and(|(bound, _)| bound <= generation)
        {
            next.result_origin = None;
        }
        if next.generation != Some(generation) {
            for definition in definitions {
                let state = objective(definition.objective).ok_or(Error::UnknownObject)?;
                if state.active && !state.completed {
                    if let std::collections::btree_map::Entry::Vacant(entry) =
                        next.timers.entry(definition.objective)
                    {
                        let nanos = definition.duration.as_nanos();
                        let millis =
                            u64::try_from(nanos.div_ceil(1_000_000)).map_err(|_| Error::Bound)?;
                        let deadline_ms = armed_ms.checked_add(millis).ok_or(Error::Bound)?;
                        entry.insert(Timer {
                            deadline_ms,
                            dispatch_ms: deadline_ms.saturating_sub(commit_lead_ms),
                            queued: false,
                        });
                    }
                } else {
                    next.timers.remove(&definition.objective);
                }
            }
            next.generation = Some(generation);
        }
        let mut due = Vec::new();
        for (&id, timer) in &mut next.timers {
            if due.len() >= capacity {
                break;
            }
            if !timer.queued && now_ms >= timer.dispatch_ms {
                timer.queued = true;
                due.push(id);
            }
        }
        let armed = &next.timers;
        next.cached.retain(|id, _| armed.contains_key(id));
        next.last_ms = Some(now_ms);
        *self = next;
        Ok(due)
    }
    /// An objective whose timer is its `timeout` and which may complete
    /// earlier on a value read when the timer armed (installed
    /// `repmintimelull`: IntCache #8 loads the REP on the activation edge
    /// that starts both Delays). Call after [`Self::advance_from`] on the
    /// same tick. The first call after the timer arms caches `value`; a
    /// later call queues the objective, once, when `early(cached, value,
    /// elapsed since the timer armed)` holds and `room` allows. A queued
    /// early completion is due now, not held to the timeout's deadline.
    /// Without an armed timer (inactive, completed) it does nothing.
    pub(crate) fn advance_early(
        &mut self,
        objective: u64,
        timeout: std::time::Duration,
        value: Option<i32>,
        now_ms: u64,
        room: bool,
        early: impl Fn(i32, i32, std::time::Duration) -> bool,
    ) -> bool {
        let Some(timer) = self.timers.get_mut(&objective) else {
            self.cached.remove(&objective);
            return false;
        };
        let start = match self.cached.get(&objective) {
            Some(&(deadline, start)) if deadline == timer.deadline_ms => start,
            _ => {
                self.cached.insert(objective, (timer.deadline_ms, value));
                value
            }
        };
        if timer.queued || !room {
            return false;
        }
        let timeout_ms = u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX);
        let armed_ms = timer.deadline_ms.saturating_sub(timeout_ms);
        let elapsed = std::time::Duration::from_millis(now_ms.saturating_sub(armed_ms));
        let (Some(start), Some(current)) = (start, value) else {
            return false;
        };
        if !early(start, current, elapsed) {
            return false;
        }
        timer.queued = true;
        timer.deadline_ms = now_ms;
        timer.dispatch_ms = now_ms;
        self.cached.insert(objective, (now_ms, Some(start)));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    fn definitions() -> Vec<Delay> {
        vec![
            Delay {
                objective: 1,
                duration: Duration::from_millis(1500),
            },
            Delay {
                objective: 2,
                duration: Duration::from_millis(2500),
            },
        ]
    }
    fn active(_: u64) -> Option<Objective> {
        Some(Objective {
            active: true,
            completed: false,
        })
    }
    #[test]
    fn due_work_waits_for_capacity_and_completion_is_only_external() {
        let mut state = State::default();
        let definitions = definitions();
        assert!(
            state
                .advance(&definitions, 4, 100, active, 2)
                .unwrap()
                .is_empty()
        );
        assert!(
            state
                .advance(
                    &definitions,
                    4,
                    1599,
                    |_| panic!("unchanged snapshot re-read"),
                    2
                )
                .unwrap()
                .is_empty()
        );
        assert!(
            state
                .advance(&definitions, 4, 1600, active, 0)
                .unwrap()
                .is_empty()
        );
        // Both elapsed, but the output queue can accept only one.
        assert_eq!(
            state.advance(&definitions, 4, 3000, active, 1).unwrap(),
            [1]
        );
        assert_eq!(
            state.advance(&definitions, 4, 3001, active, 1).unwrap(),
            [2]
        );
        assert!(
            state
                .advance(&definitions, 4, 4000, active, 2)
                .unwrap()
                .is_empty()
        );
        assert_eq!(state.timers.len(), 2); // queued is not completed
        state
            .advance(
                &definitions,
                5,
                4001,
                |_| {
                    Some(Objective {
                        active: false,
                        completed: true,
                    })
                },
                2,
            )
            .unwrap();
        assert!(state.timers.is_empty());
    }
    #[test]
    fn unrelated_commits_do_not_restart_delays_and_cancellation_does() {
        let mut state = State::default();
        let definitions = definitions();
        state.advance(&definitions, 1, 0, active, 2).unwrap();
        state.advance(&definitions, 2, 1000, active, 2).unwrap();
        assert_eq!(
            state.advance(&definitions, 2, 1500, active, 2).unwrap(),
            [1]
        );
        state
            .advance(
                &definitions,
                3,
                1600,
                |_| {
                    Some(Objective {
                        active: false,
                        completed: false,
                    })
                },
                2,
            )
            .unwrap();
        state.advance(&definitions, 4, 2000, active, 2).unwrap();
        assert!(
            state
                .advance(&definitions, 4, 3499, active, 2)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            state.advance(&definitions, 4, 3500, active, 2).unwrap(),
            [1]
        );
        // Another connection has its own activation clock; no wall-clock time
        // or elapsed state is invented from the persisted active flag.
        let mut other = State::default();
        assert!(
            other
                .advance(&definitions, 4, 3500, active, 2)
                .unwrap()
                .is_empty()
        );
    }
    #[test]
    fn invalid_state_or_clock_is_atomic_and_definitions_name_known_main_objectives() {
        let definitions = definitions();
        let mut state = State::default();
        let before = state.clone();
        assert!(
            state
                .advance(
                    &definitions,
                    1,
                    10,
                    |id| (id == 1).then(|| active(id).unwrap()),
                    2
                )
                .is_err()
        );
        assert_eq!(state, before);
        state.advance(&definitions, 2, 100, active, 2).unwrap();
        let before = state.clone();
        assert!(state.advance(&definitions, 2, 99, active, 2).is_err());
        assert_eq!(state, before);
        assert!(state.advance(&definitions, 1, 101, active, 2).is_err());
        assert_eq!(state, before);
        assert!(validate(&definitions, &BTreeSet::from([1, 2])).is_ok());
        assert!(validate(&definitions, &BTreeSet::from([1])).is_err());
        assert!(validate(&[definitions[0], definitions[0]], &BTreeSet::from([1])).is_err());
    }

    /// style01's 900 s `FMV01 Delay` (E1026 flow 9: 935.394 s after a
    /// 35.4 s world start): a session that ends at 899 s runs the full delay
    /// again in the next one; once its completion is durable it never re-arms.
    #[test]
    fn a_restarted_session_runs_a_long_delay_in_full_and_a_completed_one_never() {
        let definitions = [Delay {
            objective: 1,
            duration: Duration::from_secs(900),
        }];
        let mut first = State::default();
        assert!(
            first
                .advance(&definitions, 1, 35_400, active, 1)
                .unwrap()
                .is_empty()
        );
        assert!(
            first
                .advance(&definitions, 1, 35_400 + 899_000, active, 1)
                .unwrap()
                .is_empty()
        );
        let mut restarted = State::default();
        assert!(
            restarted
                .advance(&definitions, 1, 50, active, 1)
                .unwrap()
                .is_empty()
        );
        assert!(
            restarted
                .advance(&definitions, 1, 50 + 899_999, active, 1)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            restarted
                .advance(&definitions, 1, 50 + 900_000, active, 1)
                .unwrap(),
            [1]
        );
        let completed = |_| {
            Some(Objective {
                active: false,
                completed: true,
            })
        };
        let mut later = State::default();
        assert!(
            later
                .advance(&definitions, 2, 0, completed, 1)
                .unwrap()
                .is_empty()
        );
        assert!(
            later
                .advance(&definitions, 2, 2_000_000, completed, 1)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_paid_outro_arms_its_committed_successor_from_the_accepted_transition() {
        let definitions = [Delay {
            objective: 1,
            duration: Duration::from_secs(10),
        }];
        let inactive = |_| {
            Some(Objective {
                active: false,
                completed: false,
            })
        };
        let mut owner = State::default();
        owner.advance(&definitions, 1, 8_150, inactive, 1).unwrap();
        owner.advance(&definitions, 1, 8_200, inactive, 1).unwrap();
        let mut other = owner.clone();
        // The outro ended on the 8,150 ms tick: the delay runs from the
        // frame before it and its transaction leads the deadline by a tick.
        let result = ResultOrigin {
            origin_ms: 8_100,
            commit_lead_ms: 50,
        };
        owner.confirm_result(2, result);
        for state in [&mut owner, &mut other] {
            assert!(
                state
                    .advance_from(&definitions, 2, Some(8_200), 8_250, active, 1)
                    .unwrap()
                    .is_empty()
            );
            assert!(
                state
                    .advance(&definitions, 2, 18_049, active, 1)
                    .unwrap()
                    .is_empty()
            );
            assert!(!state.announcement_held(1, 18_049), "not handed over yet");
        }
        // Handed to the worker one lead before the 18,100 ms deadline and
        // held until that deadline; never handed over twice.
        assert_eq!(
            owner.advance(&definitions, 2, 18_050, active, 1).unwrap(),
            [1]
        );
        assert!(owner.announcement_held(1, 18_050));
        assert!(owner.announcement_held(1, 18_099));
        assert!(!owner.announcement_held(1, 18_100));
        assert!(!owner.announcement_held(2, 18_050), "another objective");
        assert!(
            owner
                .advance(&definitions, 2, 18_100, active, 1)
                .unwrap()
                .is_empty()
        );
        // A participant without the result keeps the commit-tick origin
        // (8,200 ms), the full delay and no lead: nothing is ever held.
        for now in [18_050, 18_100, 18_150] {
            assert!(
                other
                    .advance(&definitions, 2, now, active, 1)
                    .unwrap()
                    .is_empty()
            );
            assert!(!other.announcement_held(1, now));
        }
        assert_eq!(
            other.advance(&definitions, 2, 18_200, active, 1).unwrap(),
            [1]
        );
        assert!(!other.announcement_held(1, 18_200));
        // A restored session never saw the result: the full delay from its
        // first tick, unchanged, with no lead.
        let mut restored = State::default();
        restored.confirm_result(2, result);
        assert!(
            restored
                .advance(&definitions, 2, 20_000, active, 1)
                .unwrap()
                .is_empty()
        );
        assert!(
            restored
                .advance(&definitions, 2, 29_950, active, 1)
                .unwrap()
                .is_empty()
        );
        assert!(!restored.announcement_held(1, 29_950));
        assert_eq!(
            restored
                .advance(&definitions, 2, 30_000, active, 1)
                .unwrap(),
            [1]
        );
        assert!(!restored.announcement_held(1, 30_000));
    }

    /// E1026 flow 9, both opening sprints: the completion calls and the
    /// cooldown's creation share a frame (269,798 / 809,698 ms), the expiry
    /// leaves one frame before the cooldown's deletion (279,692 vs 279,793;
    /// 819,593 vs 819,693) and 9,894 / 9,895 ms after the calls. On a 50 ms
    /// world tick with the outro's end, the calls and the cooldown's
    /// creation on tick `end`: the cooldown is deleted on `end + 10,000`,
    /// the expiry is announced on `end + 9,950` (one tick before) and its
    /// transaction is handed over on `end + 9,900`.
    #[test]
    fn a_result_delay_expires_one_frame_before_the_cooldown_it_started_with() {
        const TICK: u64 = 50;
        const COOLDOWN: u64 = 10_000;
        let definitions = [Delay {
            objective: 1,
            duration: Duration::from_secs(10),
        }];
        let inactive = |_| {
            Some(Objective {
                active: false,
                completed: false,
            })
        };
        for end in [694_250_u64, 1_234_500] {
            let mut state = State::default();
            state
                .advance(&definitions, 1, end - TICK, inactive, 1)
                .unwrap();
            state.advance(&definitions, 1, end, inactive, 1).unwrap();
            state.confirm_result(
                2,
                ResultOrigin {
                    origin_ms: end - TICK,
                    commit_lead_ms: TICK,
                },
            );
            let cooldown_deleted = end + COOLDOWN;
            let mut handed = None;
            let mut announced = None;
            for now in (end + TICK..=cooldown_deleted + TICK).step_by(TICK as usize) {
                let due = state
                    .advance_from(&definitions, 2, Some(end), now, active, 1)
                    .unwrap();
                if due == [1] {
                    assert!(handed.replace(now).is_none(), "handed over once");
                } else {
                    assert!(due.is_empty());
                }
                if handed.is_some() && announced.is_none() && !state.announcement_held(1, now) {
                    announced = Some(now);
                }
            }
            assert_eq!(handed, Some(end + 9_900));
            let announced = announced.unwrap();
            assert_eq!(announced, cooldown_deleted - TICK, "one tick before");
            let from_calls = announced - end;
            assert!((9_894..=10_000).contains(&from_calls));
            assert_eq!(from_calls, 9_950, "50 ms inside either bound");
        }
    }

    /// A delay activated by an announced commit that is not this
    /// participant's event result runs from the commit's tick when that tick
    /// is the last one this state advanced on, with no commit lead; any
    /// other commit time arms at the tick that sees the generation.
    #[test]
    fn a_commits_tick_arms_a_delay_only_when_this_state_advanced_on_it() {
        let definitions = [Delay {
            objective: 1,
            duration: Duration::from_secs(10),
        }];
        let inactive = |_| {
            Some(Objective {
                active: false,
                completed: false,
            })
        };
        let mut state = State::default();
        assert!(
            state
                .advance_from(&definitions, 1, None, 269_650, inactive, 1)
                .unwrap()
                .is_empty()
        );
        for now in [269_700, 279_600] {
            assert!(
                state
                    .advance_from(&definitions, 2, Some(269_650), now, active, 1)
                    .unwrap()
                    .is_empty()
            );
        }
        assert_eq!(
            state
                .advance_from(&definitions, 2, Some(269_650), 279_650, active, 1)
                .unwrap(),
            [1]
        );
        for (last, committed) in [(269_600, 269_650), (269_650, 269_600)] {
            let mut other = State::default();
            other
                .advance_from(&definitions, 1, None, last, inactive, 1)
                .unwrap();
            for now in [269_700, 279_650] {
                assert!(
                    other
                        .advance_from(&definitions, 2, Some(committed), now, active, 1)
                        .unwrap()
                        .is_empty()
                );
            }
            assert_eq!(
                other
                    .advance_from(&definitions, 2, Some(committed), 279_700, active, 1)
                    .unwrap(),
                [1]
            );
        }
    }

    #[test]
    fn fractional_milliseconds_never_fire_early_and_new_deadlines_check_overflow() {
        let definitions = [Delay {
            objective: 1,
            duration: Duration::from_nanos(1),
        }];
        let mut state = State::default();
        assert!(
            state
                .advance(&definitions, 1, 10, active, 1)
                .unwrap()
                .is_empty()
        );
        assert!(
            state
                .advance(&definitions, 1, 10, active, 1)
                .unwrap()
                .is_empty()
        );
        assert_eq!(state.advance(&definitions, 1, 11, active, 1).unwrap(), [1]);
        // A newer snapshot must not calculate a replacement deadline for an
        // existing timer, even at the clock's representable end.
        assert!(
            state
                .advance(&definitions, 2, u64::MAX, active, 1)
                .unwrap()
                .is_empty()
        );
        let mut fresh = State::default();
        let before = fresh.clone();
        assert_eq!(
            fresh.advance(&definitions, 1, u64::MAX, active, 1),
            Err(Error::Bound)
        );
        assert_eq!(fresh, before);
    }
}
