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

/// A bust in free roam passes nothing to the events.
#[test]
fn a_free_roam_bust_passes_nothing_to_the_events() {
    let (mut listener, pursued, _, busted) = busted_in_the_world_loop();
    assert!(!listener.event_state.racing_in_event(pursued));
    to_mode_deletion(&mut listener, busted);
    assert!(busts(&listener).is_empty());
}
