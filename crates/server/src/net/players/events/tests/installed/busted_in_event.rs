// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A bust inside Crew 01's time trial (#409, PLAN.md correction 5) through
//! the session on the INSTALLED story (`story_session`): crew01's own story
//! event `time_trial_027_nar` and the installed `Obj02 Time trial`.
//!
//! OBSERVED, official mro-easy (`ph-mro-easy-tt027-fail.txt`): the
//! timetrialgamemode 2246 created at world 498.438 s; the escape mode busted
//! the racer at 608.949 s; at 621.348 s (the escape mode's deletion) the
//! event's participantingamemodelogic, restarteventlogic and
//! leaveeventlogic deleted and participantincooldownlogic created; at
//! 621.551 s s49 m0 (DNFTriggeredGameModeStateTransition), s7 m1
//! (Waypoints), s5 m0 (final), s0 m1 (no reference); the client's s0 m0 at
//! 621.584 s; the mode deleted at 621.747 s; no result; `Obj02 Time trial`
//! stays active until the win (telemetry 804 s).
//! CONSTRUCTED: the save, the synthetic crossings, and the bust itself,
//! given as the input the pursuit lane queues at its mode's deletion
//! (`net::players::pursuits`, tested in `pursuits/tests/event_bust.rs`).
use super::story_session::{Save, enabling, installed_story, objective_states};
use super::*;

const TIME_TRIAL: u64 = 2_654_792_359_488_378_079;

/// A bust after the first checkpoint of `time_trial_027_nar` ends the event
/// through the leave path: the event logics go in the bust's frame, the
/// next frame carries the leave calls s49 m0, s7 m1, s5 m0 on the racer,
/// then s0 m1, no result is reported and nothing is queued for the story,
/// so the installed `Obj02 Time trial` stays active.
/// The leave calls rest on a server rule, `Race::busted` ("a bust drops
/// the racer's m3"): the official row (mro-easy 621.551 s) has the same
/// calls, but its one AI had finished 14 s before the bust, so it fits
/// "a bust drops the m3", "no m3 once every AI has finished" and "no m3 in
/// a time trial" alike. Here the AI is still racing (CONSTRUCTED: a
/// situation no capture shows).
/// Proposal scenario STY-OBJ-004 (draft,
/// `specs/proposals/result-filter-objectives-and-result-messages.md`).
#[test]
fn a_bust_inside_the_crew01_time_trial_leaves_it_with_no_result() {
    let Some(mut installed) = installed() else {
        return;
    };
    let crew01 = crate::messages::chapters::crew01::CHAPTER;
    let &(id, objective) = crew01
        .story_events
        .iter()
        .find(|(event, _)| event.ends_with("/time_trial_027_nar"))
        .expect("crew01 prepares time_trial_027_nar");
    assert_eq!(objective, TIME_TRIAL);
    let story = installed_story(&mut installed);
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let content = prepared.contents().next().unwrap().clone();
    let save = Save::new(&story, &enabling(&story, TIME_TRIAL), &[], 0);
    assert_eq!(
        objective_states(&story, &save.loaded(), &[TIME_TRIAL]),
        [(TIME_TRIAL, true, false)],
        "{id}: active before the run"
    );
    let (mut h, mut run, mut now, _, _) = drive_to_intro_end(&world, Arc::new(content));
    h.listener.progression = Some(story.clone());
    h.listener.persistent = Some(save.loaded());
    // The official event had one AI racer (participant 2243: the spawn-AI
    // states s72/s73 and its own Waypoints m1 at 594.947 s); here it is
    // still racing at the bust, the official one had finished.
    assert_eq!(run.opponents, 1, "{id}: one AI racer");
    // The countdown, then racing past the first checkpoint.
    step(&mut h, vec![], &mut run, &mut now);
    assert_eq!(h.race().phase, Phase::Racing, "{id}: racing");
    let Some((Sequence::Countdown, countdown, _)) = h.race().sequence else {
        panic!("{id}: countdown")
    };
    let input = h.completed(countdown);
    step(&mut h, vec![input], &mut run, &mut now);
    let start = h.race().start.unwrap();
    let crossed = crossing(&h, 0, start + 5.);
    now = ((start + 5.) * 1000.) as u64;
    step(&mut h, vec![crossed], &mut run, &mut now);
    assert!(h.listener.event_state.racing_in_event(h.participant));
    let logics: Vec<u16> = h.race().logics.values().copied().collect();
    assert!(!logics.is_empty(), "{id}: event logics");
    let gm = h.race().game_mode;

    // The bust, as the pursuit lane passes it on.
    let busted = Input::Busted {
        participant: h.participant,
    };
    let frame = step(&mut h, vec![busted], &mut run, &mut now);
    assert_eq!(h.race().exit, Some(Exit::Abandon), "{id}: left on the bust");
    let deleted = frame.deleted();
    assert!(
        logics.iter().all(|l| deleted.contains(l)),
        "{id}: the event logics go in the bust's frame: {logics:?} against {deleted:?}"
    );
    let leave = step(&mut h, vec![], &mut run, &mut now);
    let calls: Vec<(u16, u32, Option<u16>)> = leave
        .rpcs
        .iter()
        .chain(leave.entries.iter().flat_map(|(_, before)| before))
        .filter_map(|r| match r {
            HostRpc::GameMode(c) if c.target == gm => Some((c.selector, c.method, c.reference)),
            _ => None,
        })
        .collect();
    let p = Some(h.participant);
    assert_eq!(
        calls,
        [(49, 0, p), (7, 1, p), (5, 0, p), (0, 1, None)],
        "{id}: the leave calls by the server rule a bust drops the racer's m3 (CONSTRUCTED: the AI still racing; official mro-easy 621.551 s, its AI finished, has these calls)"
    );
    assert!(h.race().awaiting_leave, "{id}: departure requested");
    // The client's leave: the mode goes, with no result and no story request.
    let left = h.leave();
    let gone = step(&mut h, vec![left], &mut run, &mut now);
    assert!(gone.deleted().contains(&gm), "{id}: game mode deleted");
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none(),
        "{id}: race released"
    );
    assert!(run.story.is_empty(), "{id}: {:?}", run.story);
    assert!(
        h.listener.story_pending.is_empty(),
        "{id}: no result reaches the story: {:?}",
        h.listener
            .story_pending
            .iter()
            .map(|r| r.action.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        objective_states(&story, &save.loaded(), &[TIME_TRIAL]),
        [(TIME_TRIAL, true, false)],
        "{id}: Obj02 Time trial stays active"
    );
}

/// A bust input for a participant with no event changes nothing.
#[test]
fn a_bust_outside_an_event_changes_no_event() {
    let Some(mut installed) = installed() else {
        return;
    };
    let crew01 = crate::messages::chapters::crew01::CHAPTER;
    let &(id, _) = crew01
        .story_events
        .iter()
        .find(|(event, _)| event.ends_with("/time_trial_027_nar"))
        .expect("crew01 prepares time_trial_027_nar");
    let prepared = installed.prepare(&[id]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let content = prepared.contents().next().unwrap().clone();
    let mut h = harness(&world, Arc::new(content));
    let mut run = Run::default();
    let mut now = 1_000;
    let busted = Input::Busted {
        participant: h.participant,
    };
    let frame = step(&mut h, vec![busted], &mut run, &mut now);
    assert!(frame.deleted().is_empty(), "{id}: {:?}", frame.deleted());
    assert!(
        h.listener
            .event_state
            .entries
            .get(&h.participant)
            .is_none_or(|e| e.race.is_none()),
        "{id}: no race"
    );
}

/// The same bust through the world tick's second event pass
/// (`advance_event_busts`, the call `net::world_ticks` makes after the
/// pursuit pass) on the installed `time_trial_027_nar`: in the tick's first,
/// full pass nothing is pending; the bust is then queued as the pursuit pass
/// would queue it and the second pass takes it. The bust input is
/// CONSTRUCTED: the test pushes `Input::Busted` onto the event state's
/// inputs itself, no pursuit pass runs (the pursuit pass's queueing is
/// tested in `net::players::pursuits::tests::event_bust`). The event's
/// logics go in that tick's output
/// and the next step carries the leave calls (the server rule a bust drops
/// the racer's m3, as above). Every GameMode call of the bust tick is
/// printed (`--nocapture`) for the proposal's comparison with official row
/// 31583 (mro-easy 621.348 s).
#[test]
fn a_bust_taken_by_the_second_event_pass_on_the_installed_time_trial() {
    let Some(mut installed) = installed() else {
        return;
    };
    let crew01 = crate::messages::chapters::crew01::CHAPTER;
    let &(id, objective) = crew01
        .story_events
        .iter()
        .find(|(event, _)| event.ends_with("/time_trial_027_nar"))
        .expect("crew01 prepares time_trial_027_nar");
    assert_eq!(objective, TIME_TRIAL);
    let story = installed_story(&mut installed);
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let content = prepared.contents().next().unwrap().clone();
    let save = Save::new(&story, &enabling(&story, TIME_TRIAL), &[], 0);
    let (mut h, mut run, mut now, _, _) = drive_to_intro_end(&world, Arc::new(content));
    h.listener.progression = Some(story.clone());
    h.listener.persistent = Some(save.loaded());
    step(&mut h, vec![], &mut run, &mut now);
    let Some((Sequence::Countdown, countdown, _)) = h.race().sequence else {
        panic!("{id}: countdown")
    };
    let input = h.completed(countdown);
    step(&mut h, vec![input], &mut run, &mut now);
    let start = h.race().start.unwrap();
    let crossed = crossing(&h, 0, start + 5.);
    now = ((start + 5.) * 1000.) as u64;
    step(&mut h, vec![crossed], &mut run, &mut now);
    assert!(h.listener.event_state.racing_in_event(h.participant));
    let logics: Vec<u16> = h.race().logics.values().copied().collect();
    let gm = h.race().game_mode;
    // The tick: its full pass with nothing pending, then the bust the
    // pursuit pass queues, taken by the second pass in the same tick.
    let first = step(&mut h, vec![], &mut run, &mut now);
    assert!(
        !first.deleted().iter().any(|d| logics.contains(d)),
        "{id}: nothing of the event goes before the bust"
    );
    assert_eq!(
        h.race().exit,
        None,
        "{id}: still racing after the first pass"
    );
    h.listener.event_state.inputs.push_back(Input::Busted {
        participant: h.participant,
    });
    assert!(h.listener.event_bust_pending());
    h.listener.advance_event_busts(now).unwrap();
    let bust = Delivered {
        sections: h.listener.outbound.sections.drain(..).collect(),
        rpcs: h.listener.outbound.rpcs.drain(..).collect(),
        entries: h.listener.outbound.entries.drain(..).collect(),
    };
    assert!(!h.listener.event_bust_pending(), "{id}: the bust taken");
    assert_eq!(h.race().exit, Some(Exit::Abandon), "{id}: left on the bust");
    let deleted = bust.deleted();
    assert!(
        logics.iter().all(|l| deleted.contains(l)),
        "{id}: the event logics go in the bust tick: {logics:?} against {deleted:?}"
    );
    let game_mode_calls = |d: &Delivered| -> Vec<(u16, u32, Option<u16>)> {
        d.rpcs
            .iter()
            .chain(d.entries.iter().flat_map(|(_, before)| before))
            .filter_map(|r| match r {
                HostRpc::GameMode(c) if c.target == gm => Some((c.selector, c.method, c.reference)),
                _ => None,
            })
            .collect()
    };
    eprintln!(
        "{id}: bust tick: game-mode calls {:?}; deleted {deleted:?}; created {:?}; other rpcs {}",
        game_mode_calls(&bust),
        bust.created(),
        bust.rpcs.len() + bust.entries.iter().map(|e| e.1.len()).sum::<usize>()
    );
    let leave = step(&mut h, vec![], &mut run, &mut now);
    let p = Some(h.participant);
    assert_eq!(
        game_mode_calls(&leave)
            .into_iter()
            .filter(|c| c.2 == p || c.2.is_none())
            .collect::<Vec<_>>(),
        [(49, 0, p), (7, 1, p), (5, 0, p), (0, 1, None)],
        "{id}: the leave calls by the server rule a bust drops the racer's m3"
    );
    let left = h.leave();
    step(&mut h, vec![left], &mut run, &mut now);
    assert!(
        h.listener.story_pending.is_empty(),
        "{id}: no result reaches the story"
    );
    assert_eq!(
        objective_states(&story, &save.loaded(), &[TIME_TRIAL]),
        [(TIME_TRIAL, true, false)],
        "{id}: Obj02 Time trial stays active"
    );
}
