// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Domain operations for the shared scene owner. Wire Leave notifications do
//! not identify a transition target and must never be decoded into these.
use super::{Endpoint, Error};

pub const MAX_PENDING: usize = 4096;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation {
    Enter {
        participant: u16,
        state: Endpoint,
    },
    Complete {
        participant: u16,
        state: Endpoint,
    },
    Move {
        participant: u16,
        source: Endpoint,
        target: Option<Endpoint>,
    },
    Remove {
        participant: u16,
        state: Endpoint,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overflow_remains_an_error_and_a_rejected_candidate_does_not_consume_the_original() {
        let operation = Operation::Enter {
            participant: 8,
            state: Endpoint {
                scene: 2,
                selector: 3,
                serial: nfs_protocol::world::rpc::Serial::new(1).unwrap(),
            },
        };
        let mut original = Journal::default();
        original.push(operation);
        let mut candidate = original.clone();
        assert_eq!(candidate.take().unwrap(), vec![operation]);
        assert_eq!(original.take().unwrap(), vec![operation]);
        for _ in 0..=MAX_PENDING {
            candidate.push(operation);
        }
        assert_eq!(candidate.take(), Err(Error::Bound));
        assert_eq!(candidate.take(), Err(Error::Bound));
        assert_eq!(candidate.operations.len(), MAX_PENDING);
    }

    fn endpoint(selector: u16) -> Endpoint {
        Endpoint {
            scene: 2,
            selector,
            serial: nfs_protocol::world::rpc::Serial::new(1).unwrap(),
        }
    }

    /// A shared path reaches both views; a committed path and published
    /// calls reach one each. Published Leave/Enter pairs become moves.
    #[test]
    fn committed_and_published_views_diverge_only_where_an_owner_asks() {
        use super::super::Call;
        let [free, pre, leave, teleport] = [2, 115, 85, 77].map(endpoint);
        let mut views = Views::default();
        views.path(9, &[free, pre]);
        assert_eq!(
            views.take().unwrap(),
            views.clone().take_published().unwrap()
        );
        views.take_published().unwrap();
        views.commit_path(9, &[free, pre, leave, teleport]);
        assert_eq!(views.take().unwrap().len(), 3);
        assert!(views.take_published().unwrap().is_empty());
        views.publish_calls(
            9,
            &[
                (free, Call::Leave),
                (pre, Call::Enter),
                (pre, Call::Leave),
                (leave, Call::Enter),
                (leave, Call::Notify),
                (leave, Call::Leave),
            ],
        );
        assert!(views.take().unwrap().is_empty());
        assert_eq!(
            views.take_published().unwrap(),
            vec![
                Operation::Move {
                    participant: 9,
                    source: free,
                    target: Some(pre),
                },
                Operation::Move {
                    participant: 9,
                    source: pre,
                    target: Some(leave),
                },
                Operation::Move {
                    participant: 9,
                    source: leave,
                    target: None,
                },
            ]
        );
        views.publish_calls(9, &[(free, Call::Enter)]);
        assert_eq!(
            views.take_published().unwrap(),
            vec![Operation::Enter {
                participant: 9,
                state: free,
            }]
        );
    }
}

/// Part of the candidate lifecycle transaction. An overflow poisons that
/// candidate until its owner rejects it; taking the journal cannot erase the
/// failure. This bounds even callers which fail to drain between advances.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Journal {
    operations: Vec<Operation>,
    overflow: bool,
}
impl Journal {
    pub fn push(&mut self, operation: Operation) {
        if self.operations.len() == MAX_PENDING {
            self.overflow = true;
        } else if !self.overflow {
            self.operations.push(operation);
        }
    }
    pub fn take(&mut self) -> Result<Vec<Operation>, Error> {
        if self.overflow {
            return Err(Error::Bound);
        }
        Ok(std::mem::take(&mut self.operations))
    }
    pub(super) fn path(&mut self, participant: u16, path: &[Endpoint]) {
        for pair in path.windows(2) {
            self.push(Operation::Move {
                participant,
                source: pair[0],
                target: Some(pair[1]),
            });
        }
    }
}

/// Two views of the same scene membership. The committed view is what the
/// host's state machine holds (the scene presentation spawners read it); the
/// published view is what the queued STARTUP calls have told the client (the
/// volume and map projections read it). Every operation goes to both, except
/// where an owner commits ahead of publication: the official host commits a
/// restart's relocation path in the choice frame (LockVehicleInput and
/// LoadingScreen created, E994 row 7001) and publishes the matching STARTUP
/// calls over the following seconds (rows 7066-7197); the volume
/// subscriptions follow the publication (E994 3/3 leaves and arrivals).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Views {
    committed: Journal,
    published: Journal,
}
impl Views {
    pub fn push(&mut self, operation: Operation) {
        self.committed.push(operation);
        self.published.push(operation);
    }
    pub fn take(&mut self) -> Result<Vec<Operation>, Error> {
        self.committed.take()
    }
    pub fn take_published(&mut self) -> Result<Vec<Operation>, Error> {
        self.published.take()
    }
    pub(super) fn path(&mut self, participant: u16, path: &[Endpoint]) {
        self.committed.path(participant, path);
        self.published.path(participant, path);
    }
    pub(super) fn commit_path(&mut self, participant: u16, path: &[Endpoint]) {
        self.committed.path(participant, path);
    }
    /// The published view follows the calls exactly: a Leave followed by an
    /// Enter moves the participant, a lone Leave removes it from that state,
    /// a lone Enter enters one. Other calls carry no membership.
    pub(super) fn publish_calls(&mut self, participant: u16, calls: &[(Endpoint, super::Call)]) {
        let mut index = 0;
        while let Some(&(endpoint, call)) = calls.get(index) {
            index += 1;
            match call {
                super::Call::Leave => {
                    let target = match calls.get(index) {
                        Some(&(next, super::Call::Enter)) => {
                            index += 1;
                            Some(next)
                        }
                        _ => None,
                    };
                    self.published.push(Operation::Move {
                        participant,
                        source: endpoint,
                        target,
                    });
                }
                super::Call::Enter => self.published.push(Operation::Enter {
                    participant,
                    state: endpoint,
                }),
                _ => {}
            }
        }
    }
}
