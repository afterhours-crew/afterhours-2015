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
    deadline_ms: u64,
    queued: bool,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct State {
    generation: Option<u64>,
    last_ms: Option<u64>,
    /// This participant's accepted event transition, qualified by its durable
    /// story callback. Other accounts and restored sessions have no such origin.
    result_origin: Option<(u64, u64)>,
    timers: BTreeMap<u64, Timer>,
}
impl State {
    pub(crate) fn generation(&self) -> Option<u64> {
        self.generation
    }
    pub(crate) fn confirm_result(&mut self, generation: u64, origin: u64) {
        if self.generation.is_some_and(|current| current < generation)
            && self.last_ms.is_some_and(|last| origin <= last)
        {
            self.result_origin = Some((generation, origin));
        }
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
    /// objectives due at `now_ms`. `committed_ms` is the world time at which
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
        let armed_ms = match (self.result_origin, committed_ms, self.last_ms) {
            (Some((bound, origin)), _, _) if bound == generation => origin,
            // The commit's tick is the last one this state advanced on.
            (_, Some(committed), Some(last)) if committed == last => committed,
            _ => now_ms,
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
            if !timer.queued && now_ms >= timer.deadline_ms {
                timer.queued = true;
                due.push(id);
            }
        }
        next.last_ms = Some(now_ms);
        *self = next;
        Ok(due)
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
        owner.confirm_result(2, 8_150);
        for state in [&mut owner, &mut other] {
            assert!(
                state
                    .advance_from(&definitions, 2, Some(8_200), 8_250, active, 1)
                    .unwrap()
                    .is_empty()
            );
            assert!(
                state
                    .advance(&definitions, 2, 18_149, active, 1)
                    .unwrap()
                    .is_empty()
            );
        }
        assert!(
            other
                .advance(&definitions, 2, 18_150, active, 1)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            owner.advance(&definitions, 2, 18_150, active, 1).unwrap(),
            [1]
        );
        assert!(
            owner
                .advance(&definitions, 2, 18_200, active, 1)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            other.advance(&definitions, 2, 18_200, active, 1).unwrap(),
            [1]
        );
        let mut restored = State::default();
        restored.confirm_result(2, 8_150);
        assert!(
            restored
                .advance(&definitions, 2, 20_000, active, 1)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            restored
                .advance(&definitions, 2, 30_000, active, 1)
                .unwrap(),
            [1]
        );
    }

    /// A delay activated by an announced commit runs from the commit's tick
    /// when that tick is the last one this state advanced on (E1026 flow 9:
    /// 10,001 / 10,000 ms from the host tick before the completion calls);
    /// any other commit time arms at the tick that sees the generation.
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
