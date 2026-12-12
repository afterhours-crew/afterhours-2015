// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The drift families' result score is the bank the driver's own driving
//! put in the score session, read under the key the session writes it with
//! (#409 round 37, Gymkhana zero result score).
//!
//! OBSERVED, earned connected Gymkhana 022 (r37/followups
//! `earned-gymkhana-score-run6.json`, `gymkhana-owner-keys.json`): the owned
//! score logic's bank ended at 41,505 (field 5, chain 0) while the result
//! reported score 0; the human session's `driftscoreresult` was written
//! under the persona, never under the event participant (ghost) the result
//! read it with. READ: the human session starts on `scoring_inputs`, whose
//! participant is the persona, and every participant provider of the
//! session resolves to it; an opponent's session starts on its own
//! participant id (`scoring::drift`).
//! CONSTRUCTED: the crossings, the slides (E1285 row 74752's speed and slip
//! angle) and the straight driving after them. No score is put in the
//! driver's store by hand: each session starts empty and banks its slide.
use super::*;

/// One prepared drift event's harness pieces.
fn prepared_event(
    installed: &mut Installed,
    id: &str,
) -> (World, Arc<crate::scoring::Content>, event_logic::Content) {
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(installed, &sprint);
    let scoring = scoring_for(installed, &prepared);
    let content = prepared
        .contents()
        .find(|c| c.event().game_mode_id == id)
        .unwrap()
        .clone();
    (world, scoring, content)
}

/// The driver's live score session in the running race.
fn human_session(h: &mut Harness) -> &mut crate::net::players::scoring::Entity {
    h.listener
        .scoring_state
        .live
        .get_mut(&h.participant)
        .unwrap()
        .entities
        .iter_mut()
        .find(|e| matches!(e.which, crate::scoring::Which::EventLogic(_)))
        .unwrap()
}

/// Bank a slide of `walks` in the driver's own session (persona key) and
/// return the bank; the event participant's key holds nothing.
fn human_banks_a_slide(h: &mut Harness, scoring: &crate::scoring::Content, walks: u32) -> i32 {
    unseeded_human(h, scoring);
    let (persona, participant, car) = (h.listener.persona, h.participant, h.car);
    let start = h.race().start.unwrap();
    let entity = human_session(h);
    let which = entity.which;
    let (bank, peak) = bank_a_slide(
        scoring,
        which,
        &mut entity.session,
        persona,
        car,
        start,
        walks,
    );
    assert!(
        peak > 0 && bank > 0,
        "the slide's chain {peak} banked {bank}"
    );
    let result = scoring.drift_result(which).unwrap();
    assert_eq!(
        entity
            .session
            .participant_property(u64::from(participant), result),
        None,
        "the driver's session writes nothing under the event participant"
    );
    bank
}

/// Gymkhana 022 (ordinary and story): the result score is the bank the
/// driver's slide put in the gymkhana score logic, not 0.
// Spec: EVT-GYM-002
#[test]
fn a_gymkhana_result_scores_the_bank_the_drivers_own_slide_banked() {
    let Some(mut installed) = installed() else {
        return;
    };
    for id in [
        "gameplay/gamemodes/gymkhana_022",
        "gameplay/gamemodes/gymkhana_022_nar",
    ] {
        let (world, scoring, content) = prepared_event(&mut installed, id);
        assert_eq!(content.family(), event_logic::Family::Gymkhana, "{id}");
        let mut banked = None;
        let (h, run, _) = drive_drift_to_report_with(
            &world,
            Arc::new(content),
            scoring.clone(),
            &DriftScores {
                human: 0,
                opponents: Vec::new(),
            },
            None,
            None,
            |h| {
                let bank = human_banks_a_slide(h, &scoring, 90);
                let content = h.content.clone();
                assert_eq!(
                    h.listener.event_drift_score(&content, h.participant),
                    Some(bank),
                    "{id}: the live score reads the driver's bank"
                );
                banked = Some(bank);
            },
        );
        let bank = banked.unwrap();
        let finish = h.race().finish.unwrap();
        assert_eq!((finish.position, finish.score), (1, Some(bank)), "{id}");
        assert_eq!(run.score, Some(bank), "{id}");
        assert!(h.race().reporting_started, "{id}");
    }
}

/// Drift Trial 023 (narrative): the finish reports the bank the driver's
/// slide put in the trial's score logic.
// Spec: EVT-DRF-001
#[test]
fn a_drift_trial_result_scores_the_bank_the_drivers_own_slide_banked() {
    let Some(mut installed) = installed() else {
        return;
    };
    let id = "gameplay/gamemodes/drifttrial_023_nar";
    let (world, scoring, content) = prepared_event(&mut installed, id);
    assert_eq!(content.family(), event_logic::Family::DriftTrial);
    let mut banked = None;
    let (h, run, _) = drive_drift_to_report_with(
        &world,
        Arc::new(content),
        scoring.clone(),
        &DriftScores {
            human: 0,
            opponents: Vec::new(),
        },
        None,
        None,
        |h| banked = Some(human_banks_a_slide(h, &scoring, 90)),
    );
    let bank = banked.unwrap();
    assert_eq!(h.race().finish.unwrap().score, Some(bank));
    assert_eq!(run.score, Some(bank));
}

/// Drift Contest 029 (narrative), three opponents: the driver banks a short
/// slide and the first opponent a longer one in its own session (its own
/// participant key, as the server hosts it). The standings and the timer's
/// ranking read each racer under its own key: the opponent first, the
/// driver second with its bank, the other two (nothing banked) behind.
// Spec: EVT-DRF-002
#[test]
fn a_drift_contest_ranks_the_drivers_and_an_opponents_own_banks() {
    let Some(mut installed) = installed() else {
        return;
    };
    let id = "gameplay/gamemodes/driftcontest_029_nar";
    let (world, scoring, content) = prepared_event(&mut installed, id);
    assert_eq!(content.family(), event_logic::Family::DriftContest);
    let mut banked = None;
    let (h, run, _) = drive_drift_to_report_with(
        &world,
        Arc::new(content),
        scoring.clone(),
        &DriftScores {
            human: 0,
            opponents: vec![0, 0, 0],
        },
        None,
        None,
        |h| {
            let human = human_banks_a_slide(h, &scoring, 40);
            let first = h.race().ai.as_ref().unwrap().racers.members[0]
                .ids
                .participant;
            let (persona, car) = (h.listener.persona, h.car);
            let start = h.race().start.unwrap();
            let ai = h.listener.scoring_state.drift_ai.get_mut(&first).unwrap();
            let (opponent, _) = bank_a_slide(
                &scoring,
                ai.which,
                &mut ai.session,
                u64::from(first),
                car,
                start,
                120,
            );
            let result = scoring.drift_result(ai.which).unwrap();
            assert_eq!(ai.session.participant_property(persona, result), None);
            assert!(opponent > human, "{opponent} > {human}");
            let content = h.content.clone();
            let scores = h
                .listener
                .event_drift_opponent_scores(&content, h.participant);
            assert_eq!(scores.get(&first), Some(&opponent), "{scores:?}");
            banked = Some((human, first));
        },
    );
    let (human, first) = banked.unwrap();
    assert_eq!(run.score, Some(human));
    assert_eq!(run.position, Some(2));
    // The timer's tick notifies both banks to the standings: the opponent
    // takes the top slot, the driver the second (drift.rs human bank).
    assert!(run.slots.contains(&(4, first)), "{:?}", run.slots);
    assert!(run.slots.contains(&(5, run.human)), "{:?}", run.slots);
    assert_eq!(h.race().finish.unwrap().score, Some(human));
}
