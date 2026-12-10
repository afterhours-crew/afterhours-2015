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

/// A held Alive is released, and the event subscriptions' active set
/// stored, by the full step only (`full && active.contains(p)`, `if full {
/// state.active = active }`): a free-roam participant whose Alive the
/// world held since the last full step keeps it through a bust pass and is
/// not yet stored active; the next full step releases it and stores it.
#[test]
fn the_bust_pass_releases_no_held_alive_and_stores_no_active_set() {
    let mut h = Harness::new();
    let p = h.participant;
    super::enter_free_roam(&mut h.listener, p);
    h.listener.advance_events(100).unwrap();
    // Active through its presentation; without it, only a held Alive keeps
    // it active (CONSTRUCTED: the presentation withdrawn to isolate the
    // held Alive).
    assert!(h.listener.event_state.active.contains(&p));
    h.listener.free_roam_presented.remove(&p);
    h.listener.advance_events(120).unwrap();
    assert!(
        !h.listener.event_state.active.contains(&p),
        "not active before its Alive is held"
    );
    let alive = HostRpc::Participant(nfs_world::participants::Notification {
        endpoint: Endpoint {
            scene: 70,
            selector: 1,
            serial: nfs_protocol::world::rpc::Serial::new(1).unwrap(),
        },
        participant: p,
        call: nfs_world::participants::Call::Enter,
    });
    h.listener.held_alive.insert(p, (alive, 100));
    h.listener
        .event_state
        .inputs
        .push_back(Input::Busted { participant: p });
    h.listener.advance_event_busts(150).unwrap();
    assert!(
        !h.listener.event_bust_pending(),
        "the bust pass took the bust"
    );
    assert!(
        h.listener.held_alive.contains_key(&p),
        "the bust pass released no held Alive"
    );
    assert!(
        !h.listener.event_state.active.contains(&p),
        "the bust pass stored no active set"
    );
    h.listener.advance_events(200).unwrap();
    assert!(
        !h.listener.held_alive.contains_key(&p),
        "the full step releases the held Alive"
    );
    assert!(
        h.listener.event_state.active.contains(&p),
        "the full step stores the active set"
    );
}

/// A failed event state is torn down by the next full step: the bust pass
/// returns before taking anything (`!full && failed`).
#[test]
fn the_bust_pass_takes_nothing_from_a_failed_event_state() {
    let (mut listener, racer, _) = super::running_race(false, false);
    listener.event_state.failed = true;
    listener
        .event_state
        .inputs
        .push_back(Input::Busted { participant: racer });
    listener.advance_event_busts(3_300).unwrap();
    assert!(
        listener.event_bust_pending(),
        "the bust stays queued in a failed event state"
    );
}
