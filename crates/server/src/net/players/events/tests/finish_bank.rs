// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The finished race's driving-style session banks before its completion
//! (E1288 R5: 28 of 28 official finishes bank the
//! `eventdrivingstylescoringparticipantlogic` session ahead of the REP and
//! award calls, with amount 0 in 7), through the event pass itself.
use super::*;
use crate::scoring::Which;

/// Run the event driving-style session of `content` on the race's logic.
fn racing_session(h: &mut Harness, content: crate::scoring::Content) {
    use crate::net::players::scoring::{Entity, Live};
    let ghost = *h.race().logics.get(&Logic::DrivingStyle).unwrap();
    let inputs = nfs_world::scoring::interpreter::Inputs {
        participant: u64::from(h.participant),
        vehicle: None,
        others: Vec::new(),
        participants: Vec::new(),
        road: None,
        stats: None,
        now: 5.0,
        time_scale: 1.0,
    };
    let (session, _) = content
        .start(Which::Event, &inputs, &h.listener.scoring_state.delays)
        .unwrap();
    h.listener.scoring = Some(Arc::new(content));
    h.listener.scoring_state.live.insert(
        h.participant,
        Live {
            car: h.car,
            entities: vec![Entity {
                which: Which::Event,
                ghost,
                session,
                reports: Vec::new(),
                started_ms: 4_000,
            }],
            last_ms: 4_000,
        },
    );
    assert_eq!(h.listener.event_driving_style(h.participant), Some(ghost));
}

fn retired(h: &Harness) -> bool {
    h.listener.event_driving_style(h.participant).is_none()
        && h.listener
            .scoring_state
            .live
            .get(&h.participant)
            .is_none_or(|l| l.entities.iter().all(|e| !e.which.is_event()))
}

#[test]
fn finish_banks_the_event_driving_session_before_the_completion() {
    let mut h = started();
    racing_session(&mut h, crate::scoring::tests::content_with_event_bank(104));
    h.run(6_000, vec![h.checkpoint(6, 30.)]);
    assert!(h.listener.scoring_state.pending_awards.is_empty());
    h.run(7_000, vec![h.checkpoint(7, 60.)]);
    let pending: Vec<_> = h.listener.scoring_state.pending_awards.iter().collect();
    let [bank, completion] = pending.as_slice() else {
        panic!("the driving bank, then the completion: {pending:?}")
    };
    assert!(bank.event.is_none() && bank.grants.is_empty());
    assert_eq!((bank.credit.total, bank.credit.style), (104, 104));
    assert!(
        h.listener.scoring_state.held.contains(&bank.batch_id),
        "the bank's output waits for its own commit"
    );
    assert!(completion.event.is_some());
    assert_eq!(
        completion.grants.len(),
        1,
        "the fixture finish has no award"
    );
    assert_ne!(bank.batch_id, completion.batch_id);
    // Retired once: the finished race no longer asks for the session, and
    // nothing is left for the scoring pass to retire.
    assert!(retired(&h));
    // A repeated crossing banks nothing more.
    h.run(7_300, vec![h.checkpoint(7, 61.)]);
    assert_eq!(h.listener.scoring_state.pending_awards.len(), 2);
    assert!(h.listener.scoring_state.zero_banks.is_empty());
}

#[test]
fn a_finish_with_nothing_pending_queues_a_zero_bank_ahead_of_the_completion() {
    let mut h = started();
    racing_session(&mut h, crate::scoring::tests::content_with_event_bank(0));
    h.run(6_000, vec![h.checkpoint(6, 30.)]);
    h.run(7_000, vec![h.checkpoint(7, 60.)]);
    let pending = &h.listener.scoring_state.pending_awards;
    assert_eq!(pending.len(), 1, "no transaction for the zero bank");
    assert!(pending[0].event.is_some());
    let zero: Vec<_> = h.listener.scoring_state.zero_banks.iter().collect();
    assert_eq!(
        zero,
        [&crate::net::players::scoring::ZeroBank {
            participant: h.participant,
            after: 0
        }],
        "due before the completion"
    );
    assert!(h.listener.scoring_state.held.is_empty());
    assert!(retired(&h));
}

/// restart-rest R9 banking (E994 rows 7016/7021; E1023 restarts 3 and 4
/// inside the exits): the Restart choice's scoring pass banks the aborted
/// attempt's driving-style session with the amount it earned.
#[test]
fn a_restart_banks_the_attempt_in_the_choice_scoring_pass() {
    let mut h = started();
    super::restart::configure(&mut h);
    racing_session(&mut h, crate::scoring::tests::content_with_event_bank(104));
    let target = h.race().logics[&Logic::Restart];
    h.run(5_000, vec![logic(RESTART, target)]);
    h.listener.advance_scoring(5_000).unwrap();
    let pending: Vec<_> = h.listener.scoring_state.pending_awards.iter().collect();
    let [bank] = pending.as_slice() else {
        panic!("the attempt's bank: {pending:?}")
    };
    assert!(bank.event.is_none());
    assert_eq!((bank.credit.total, bank.credit.style), (104, 104));
    assert!(retired(&h));
}

/// Without scoring the completion is queued alone, as before.
#[test]
fn a_finish_without_scoring_queues_only_the_completion() {
    let mut h = started();
    h.run(6_000, vec![h.checkpoint(6, 30.)]);
    h.run(7_000, vec![h.checkpoint(7, 60.)]);
    assert_eq!(h.listener.scoring_state.pending_awards.len(), 1);
    assert!(h.listener.scoring_state.zero_banks.is_empty());
}
