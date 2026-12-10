// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The single gates of the world tick's second event pass
//! (`advance_event_busts`, `Pass::Busts` in `event_pass`): each test sets up
//! a state in which one part of the full event step would change something,
//! runs the bust pass and checks that part did not run, then runs the full
//! step and checks it did. Each fails when only its own gate is reverted.
//! The ordering these gates give (a bust taken in the second pass, every
//! other part of the step once per tick) is a server rule, not an official
//! row (`specs/proposals/bust-inside-an-event.md`, "What the server does").
//! CONSTRUCTED: the synthetic event of `event_logic::tests`.
use super::restart::configure;
use super::*;
use nfs_world::participants::Stage;

/// The scene flag the event's invitation output drives, flipped against
/// the value the last full step wrote. Returns the eligible-human count that
/// writes the flipped value again (so a second write with it changes
/// nothing while the flag stays flipped).
fn flip_invitation(h: &mut Harness) -> usize {
    let above = h.content.event().invitations.count_above;
    for eligible in [0, above + 1] {
        if h.content
            .invitation_update(&mut h.listener.players, eligible)
            .unwrap()
            .is_some()
        {
            return eligible;
        }
    }
    panic!("the event's invitation flag is not in the world")
}

fn invitation_flipped(h: &Harness, eligible: usize) -> bool {
    let mut players = h.listener.players.clone();
    h.content
        .invitation_update(&mut players, eligible)
        .unwrap()
        .is_none()
}

/// The invitations of the catalog's events are written by the full step
/// only (`catalog.iter().filter(|_| full)`): the bust pass leaves a stale
/// invitation flag as it is, the next full step rewrites it.
#[test]
fn the_bust_pass_writes_no_invitation() {
    let mut h = started();
    let p = h.participant;
    h.run(1_100, vec![]);
    let eligible = flip_invitation(&mut h);
    assert!(invitation_flipped(&h, eligible));
    h.listener
        .event_state
        .inputs
        .push_back(Input::Busted { participant: p });
    h.listener.advance_event_busts(1_150).unwrap();
    assert!(
        !h.listener.event_bust_pending(),
        "the bust pass took the bust"
    );
    assert!(
        invitation_flipped(&h, eligible),
        "the bust pass left the invitation flag alone"
    );
    h.run(1_200, vec![]);
    assert!(
        !invitation_flipped(&h, eligible),
        "the full step rewrites the invitation flag"
    );
}

/// The restarts (with scene membership and the world volumes, the same
/// block) advance in the full step only: a restart whose game mode is gone
/// begins its relocation in the next full step, not in a bust pass of the
/// same tick (the sequence of
/// `restart_waits_for_acknowledgements_resumes_and_can_start_again_without_a_reward`).
#[test]
fn the_bust_pass_advances_no_restart() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let target = h.race().logics[&Logic::Restart];
    h.run(5_000, vec![logic(RESTART, target)]);
    h.run(5_100, vec![]);
    let leave = h.leave();
    h.run(5_200, vec![leave]);
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    // A pending bust (for the restarting participant, who has no race: the
    // bust itself changes nothing).
    h.listener
        .event_state
        .inputs
        .push_back(Input::Busted { participant: p });
    let restarts = format!("{:?}", h.listener.event_state.restarts);
    h.listener.advance_event_busts(5_300).unwrap();
    assert!(
        !h.listener.event_bust_pending(),
        "the bust pass took the bust"
    );
    assert_eq!(
        h.listener.participants.stage(p),
        Some(Stage::FreeRoam),
        "the bust pass began no relocation"
    );
    assert_eq!(
        format!("{:?}", h.listener.event_state.restarts),
        restarts,
        "the bust pass left the restart as it was"
    );
    h.run(5_300, vec![]);
    assert_eq!(
        h.listener.participants.stage(p),
        Some(Stage::Relocating),
        "the full step begins the relocation"
    );
}
