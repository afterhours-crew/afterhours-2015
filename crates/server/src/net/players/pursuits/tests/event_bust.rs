// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A bust inside an event: the pursuit lane passes the bust on to the
//! event at its mode's deletion (OBSERVED, official mro-easy
//! `ph-mro-easy-tt027-fail.txt`: the escape mode busted the racer inside
//! time_trial_027_nar at 608.949 s; the event's logics go in the row that
//! deletes the escape mode, 621.348 s, after the client's leave call at
//! 621.195 s). The event's own side, on the installed story, is
//! `events/tests/installed/busted_in_event.rs`.

use super::*;
use crate::net::players::events::Input;

fn busts(listener: &PlayerListener) -> Vec<u16> {
    listener
        .event_state
        .inputs
        .iter()
        .filter_map(|i| match i {
            Input::Busted { participant } => Some(*participant),
            _ => None,
        })
        .collect()
}

/// From the bust to the client's leave call of the busted mode: the
/// result's stop, the client's completion (+12.55 s) and its leave call
/// 50 ms later (the shape of `arrest_meter`'s full bust). Asserts that the
/// bust is passed on only with the mode's deletion.
fn to_mode_deletion(listener: &mut PlayerListener, busted: u64) {
    for t in (busted + 50..=busted + 12_500).step_by(50) {
        listener.outbound.entries.clear();
        listener.advance_pursuit(t).unwrap();
    }
    let released = busted + 12_550;
    listener
        .pursuit
        .inputs
        .push((released, Claim::Input(ClientInput::SequenceCompleted)));
    listener.advance_pursuit(released).unwrap();
    assert!(busts(listener).is_empty(), "not before the mode's deletion");
    listener.pursuit.inputs.push((
        released + 50,
        Claim::Input(ClientInput::ModeRoot { method: 0 }),
    ));
    listener.advance_pursuit(released + 50).unwrap();
    assert!(listener.pursuit.session.is_none(), "busted mode deleted");
}

/// A racer busted while racing in an event: the mode's deletion queues the
/// bust for the event, and the event pass then ends the race (the event
/// side's leave and its calls: `busted_in_event`).
#[test]
fn a_busted_racers_mode_deletion_ends_the_event_it_races_in() {
    use crate::net::players::events::tests::running_race;
    use crate::traffic_content::population::tests::{add_cop_scenes, fill};

    let (mut listener, racer, _) = running_race(false, false);
    let (police, content, ..) = hosted(0);
    add_cop_scenes(&mut listener.players);
    let scene = listener.players.objects().scene(COPS_SCENE).unwrap();
    let mut traffic = police.traffic_population.unwrap();
    let cop = fill(
        &mut traffic,
        &mut listener.players,
        &content,
        HOST_SELECTOR as u8,
        listener.persona,
        1,
    )[0]
    .participant;
    listener.progression = police.progression;
    listener.pursuit.fine_clock = Some((scene, police.pursuit.fine_clock.unwrap().1));
    listener.traffic_population = Some(traffic);
    let (mut listener, _, _, busted) = bust_at_rest(listener, racer, cop, 5_000);
    assert!(listener.event_state.racing_in_event(racer));
    to_mode_deletion(&mut listener, busted);
    assert_eq!(busts(&listener), [racer], "the bust passed on to the event");
    listener.advance_events(busted + 12_700).unwrap();
    assert!(busts(&listener).is_empty(), "the event pass took the bust");
    assert!(
        !listener.event_state.racing_in_event(racer),
        "the busted racer's event has ended"
    );
}

/// The tick of the busted mode's deletion, run through the world loop
/// itself (`net::world_ticks`, every pass in its production order): the
/// event's logics go in the same tick's output as the escape mode's ghosts,
/// as in the official row 31583 (mro-easy 621.348 s), which deletes the
/// escape mode and the event's in-game, restart and leave logics together.
/// The world loop runs the event pass before the pursuit pass; without its
/// second event pass for a pending bust the event takes the bust only in
/// the next tick, after this tick's output has gone. The race is
/// constructed (`running_race`); which logics go is the installed test's
/// (`busted_in_event`). The second pass takes only the bust: the tick runs
/// one full event step, and so does the next tick, which has no bust.
#[test]
fn the_world_loop_ends_a_busted_racers_event_in_the_tick_of_the_mode_deletion() {
    use crate::net::players::events::tests::running_race;
    use crate::traffic_content::population::tests::{add_cop_scenes, fill};

    let (mut listener, racer, _) = running_race(false, false);
    let (police, content, ..) = hosted(0);
    add_cop_scenes(&mut listener.players);
    let scene = listener.players.objects().scene(COPS_SCENE).unwrap();
    let mut traffic = police.traffic_population.unwrap();
    let cop = fill(
        &mut traffic,
        &mut listener.players,
        &content,
        HOST_SELECTOR as u8,
        listener.persona,
        1,
    )[0]
    .participant;
    listener.progression = police.progression;
    listener.pursuit.fine_clock = Some((scene, police.pursuit.fine_clock.unwrap().1));
    listener.traffic_population = Some(traffic);
    let (mut listener, _, _, busted) = bust_at_rest(listener, racer, cop, 5_000);
    // Up to the client's completion of the busted sequence, by hand.
    for t in (busted + 50..=busted + 12_500).step_by(50) {
        listener.advance_pursuit(t).unwrap();
    }
    let released = busted + 12_550;
    listener
        .pursuit
        .inputs
        .push((released, Claim::Input(ClientInput::SequenceCompleted)));
    listener.advance_pursuit(released).unwrap();
    let (_, pursuit_ghosts) = lane_view(&listener).live.expect("the busted mode lives");
    let (game_mode, _) = listener
        .event_state
        .game_mode_event(racer)
        .expect("the racer's game mode");
    let alive = |listener: &PlayerListener| -> BTreeSet<u16> {
        (0..=u16::MAX)
            .filter(|&g| listener.players.objects().get(g).is_some())
            .collect()
    };
    let before = alive(&listener);
    listener.outbound.sections.clear();
    listener.outbound.entries.clear();

    // The client's leave call of the busted mode, and the world loop's tick.
    let deletion = released + 50;
    listener
        .pursuit
        .inputs
        .push((deletion, Claim::Input(ClientInput::ModeRoot { method: 0 })));
    listener.world_tick = Some(released);
    // A sending session that has received the world: the world loop takes
    // the event clock's origin from it.
    let (mut host, _) = crate::net::players::test_wire::session_with_world(&listener);
    assert!(
        host.application()
            .and_then(|a| a.origin_ms())
            .is_some_and(|origin| origin < busted),
        "the session's clock origin precedes the race"
    );
    let mut timing = crate::net::loop_timing::Timing::new(
        std::time::Duration::from_millis(50),
        std::time::Instant::now(),
    );
    let passes = listener.full_event_passes;
    assert!(
        crate::net::world_ticks(&mut listener, &mut host, &mut timing, deletion, 1).is_ok(),
        "the world loop's tick runs"
    );
    assert_eq!(listener.world_tick, Some(deletion), "exactly one tick ran");
    // The tick's second event pass takes the bust alone, not the whole
    // event step again (`advance_event_busts`).
    assert_eq!(
        listener.full_event_passes,
        passes + 1,
        "one full event step in the tick of the bust"
    );
    assert!(listener.pursuit.session.is_none(), "busted mode deleted");
    assert!(busts(&listener).is_empty(), "the bust taken in its tick");
    assert!(
        !listener.event_state.racing_in_event(racer),
        "the busted racer's event ended in the tick of the mode's deletion"
    );
    let gone: BTreeSet<u16> = before.difference(&alive(&listener)).copied().collect();
    let event_gone: Vec<u16> = gone
        .iter()
        .copied()
        .filter(|g| !pursuit_ghosts.contains(g))
        .collect();
    assert!(
        pursuit_ghosts.iter().all(|g| gone.contains(g)),
        "the escape mode's ghosts go in the tick: {pursuit_ghosts:?} of {gone:?}"
    );
    assert!(
        !event_gone.is_empty(),
        "the event's logics go in the same tick"
    );
    assert!(
        alive(&listener).contains(&game_mode),
        "the event's game mode stays for the leave that follows"
    );
    // Both in the tick's own output, still in the listener (the world loop
    // queues a tick's output with the input's pass after it).
    let queued: BTreeSet<u16> = listener
        .outbound
        .sections
        .iter()
        .chain(listener.outbound.entries.iter().map(|(s, _)| s))
        .flat_map(|s| s.deleted.iter().copied())
        .collect();
    assert!(
        gone.iter().all(|g| queued.contains(g)),
        "every deletion of the tick is in its output: {gone:?} of {queued:?}"
    );
    // The next tick, with no bust pending: one full event step, no second.
    let passes = listener.full_event_passes;
    assert!(
        crate::net::world_ticks(&mut listener, &mut host, &mut timing, deletion + 50, 1).is_ok(),
        "the next tick runs"
    );
    assert_eq!(
        listener.world_tick,
        Some(deletion + 50),
        "exactly one tick ran"
    );
    assert_eq!(
        listener.full_event_passes,
        passes + 1,
        "one full event step in a tick without a bust"
    );
}

/// A bust in free roam passes nothing to the events.
#[test]
fn a_free_roam_bust_passes_nothing_to_the_events() {
    let (mut listener, pursued, _, busted) = busted_in_the_world_loop();
    assert!(!listener.event_state.racing_in_event(pursued));
    to_mode_deletion(&mut listener, busted);
    assert!(busts(&listener).is_empty());
}

fn unclaimed() -> Input {
    // A client call no event claims: the full event step takes it from the
    // queue and drops it.
    Input::Rpc(vec![0], 1)
}

fn queued_calls(listener: &PlayerListener) -> usize {
    listener
        .event_state
        .inputs
        .iter()
        .filter(|i| matches!(i, Input::Rpc(..)))
        .count()
}

fn output_len(listener: &PlayerListener) -> (usize, usize, usize) {
    (
        listener.outbound.sections.len(),
        listener.outbound.entries.len(),
        listener.outbound.rpcs.len(),
    )
}

/// The world loop's second event pass in a tick (`advance_event_busts`,
/// after the pursuit pass) runs nothing of the event step without a pending
/// bust: no input taken, no output, the race untouched. The same state
/// under the full event step (`advance_events`, the tick's first pass) takes
/// the queued call, so a second pass that ran the whole step would too.
#[test]
fn the_second_event_pass_runs_nothing_without_a_pending_bust() {
    use crate::net::players::events::tests::running_race;

    let (mut listener, racer, _) = running_race(false, false);
    listener.event_state.inputs.push_back(unclaimed());
    let output = output_len(&listener);
    listener.advance_event_busts(3_300).unwrap();
    assert_eq!(queued_calls(&listener), 1, "the client call stays queued");
    assert_eq!(output_len(&listener), output, "no output");
    assert!(listener.event_state.racing_in_event(racer));
    listener.advance_events(3_300).unwrap();
    assert_eq!(
        queued_calls(&listener),
        0,
        "the full event step takes the queued call"
    );
}

/// With a pending bust the second event pass takes the bust, and only it:
/// another queued input waits for the next tick's full pass.
#[test]
fn the_second_event_pass_takes_only_the_bust() {
    use crate::net::players::events::tests::running_race;

    let (mut listener, racer, _) = running_race(false, false);
    listener.event_state.inputs.push_back(unclaimed());
    listener
        .event_state
        .inputs
        .push_back(Input::Busted { participant: racer });
    listener.advance_event_busts(3_300).unwrap();
    assert!(busts(&listener).is_empty(), "the bust taken");
    assert!(
        !listener.event_state.racing_in_event(racer),
        "the busted racer's event has ended"
    );
    assert_eq!(queued_calls(&listener), 1, "the client call stays queued");
}
