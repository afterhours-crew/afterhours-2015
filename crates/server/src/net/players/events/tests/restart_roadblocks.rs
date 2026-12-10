// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A Restart of a race whose course holds roadblock reservations, through
//! the world loop's passes and a real session (the AI fixture of `ai`).
//!
//! The race's end releases its course's roadblocks (`release_route`, state
//! 1 on the district's Cops scene). Until round 31 that was in the pass of
//! the root's release, the pass that also queues the exit's volume
//! memberships (126 calls in won-restart-007, fifteen a frame); since round
//! 32 the course is held until the relocation has left free roam, and the
//! release follows the relocation's STARTUP Leave (the official host's
//! follows the whole free-roam Leave, row 7066: ours is one call early
//! against Gameplay selector 45 method 4, which the world activation pass
//! sends; open). OBSERVED, official E994 run 02: the client's leave is
//! row 7022 (137.698 s), the mode's deletion row 7025 (137.782 s, 84 ms
//! later) in the middle of the memberships (rows 7021-7066), and the
//! course's releases follow them (rows 7066 and 7070, 138.581 s and
//! 138.682 s). Chain trial of 10 December (server 56722cea,
//! won-restart-007): the releases were an entry of the pursuit pass, which
//! the session takes only once every earlier call has left, and the mode's
//! deletion waited behind that entry for 550 ms (host frame 9305).
use super::ai::{harness, race};
use super::*;
use crate::pursuit::roadblocks::{REMOVED, RESERVED};
use nfs_world::game_mode::Arguments;
use nfs_world::participants::{Call, Notification};

mod with_output;

/// The memberships a race exit queues, as many unrelated calls.
const BACKLOG: usize = 130;
/// The roadblock's serializer on its district scene (the race scene here).
const ROADBLOCK: usize = 5;

/// One static roadblock on the fixture's course (as
/// `ai::joining_and_leaving_the_mode_reserves_and_releases_its_roadblocks`).
fn roadblocks() -> Arc<nfs_content::pursuit::roadblocks::Roadblocks> {
    use nfs_content::pursuit::roadblocks::{
        District, HEATS, Kind, Roadblock, Roadblocks, Settings,
    };
    Arc::new(Roadblocks {
        settings: Settings {
            update_period: 5.,
            min_distance: 100.,
            max_distance: 600.,
            despawn_timeout: 15.,
            probability: [[0.; HEATS]; 5],
        },
        districts: vec![District {
            name: "D1_Cops".into(),
            scene: fixture::RACE,
            roadblocks: vec![Roadblock {
                serializer: ROADBLOCK,
                kind: Kind::Static,
                use_facing: false,
                centre: [15., 0., 0.],
                forward: [1., 0., 0.],
                radius_squared: 1.,
            }],
        }],
    })
}

/// The racing fixture's road: one straight lane from the origin along +x.
fn road() -> Arc<nfs_world::road_distance::Network> {
    use nfs_world::road_distance::{GRID_SIZE, Lane, Network, Spline};
    let mut grid = vec![vec![vec![]; GRID_SIZE]; GRID_SIZE];
    for cell in grid.iter_mut().take(102).skip(99) {
        for rows in cell.iter_mut().take(102).skip(99) {
            *rows = vec![0];
        }
    }
    Arc::new(
        Network::new(
            2,
            vec![Lane {
                start: 0,
                end: 1,
                segments: vec![0],
                layer: 1,
            }],
            vec![Spline {
                controls: [[0.; 3], [0.; 3], [200., 0., 0.], [200., 0., 0.]],
                coefficients: [[0.; 3], [200., 0., 0.], [0.; 3], [0.; 3]],
                points: vec![[0.; 3], [200., 0., 0.]],
                end_times: vec![1.],
                end_distances: vec![200.],
            }],
            grid,
        )
        .unwrap(),
    )
}

/// The roadblock's state call with `state`, if `rpc` is one.
fn state_of(h: &Harness, rpc: &HostRpc) -> Option<u32> {
    match rpc {
        HostRpc::GameMode(c) if c.target == h.scene() && c.selector == h.selector(ROADBLOCK) => {
            match c.arguments {
                Arguments::Word(state) => Some(state),
                _ => None,
            }
        }
        _ => None,
    }
}

/// What one world-loop pass left in the listener's queues before the flush.
#[derive(Debug, Default)]
struct Produced {
    /// Roadblock states queued as notifications.
    notified: Vec<u32>,
    /// Roadblock states queued in an entry of the pursuit pass.
    in_entries: Vec<u32>,
    /// Every notification the pass queued, in production order.
    queued: Vec<HostRpc>,
}

/// The fixture race, running, with the RoadblockManager hosted and the
/// racer's car at the course's start.
fn racing_with_roadblocks() -> Harness {
    let mut h = harness();
    race(&mut h);
    super::restart::configure(&mut h);
    // The restart setup rebuilds the event's content: give it the racing
    // fixture's road again (`event_logic::tests::ai_content`), which the
    // course's reservation is measured on.
    h.content = Arc::new(h.content.as_ref().clone().with_navigation(road()).unwrap());
    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
    let (traffic, _) =
        crate::traffic_content::population::tests::official_population(&mut h.listener.players);
    h.listener.traffic_population = Some(traffic);
    crate::net::players::pursuits::tests::host_pursuits(&mut h.listener, Some(roadblocks()));
    crate::net::players::pursuits::tests::course_focus::focus_at(
        &mut h.listener,
        h.participant,
        [0.; 3],
    );
    h
}

/// One world loop pass: the event step (with `inputs`; none skips it, the
/// fixture's race takes no idle pass before its exit), `between`, the
/// pursuit step, the loop's own queueing into the session and the
/// session's poll.
fn pass(
    h: &mut Harness,
    host: &mut nfs_world::session::Host,
    now: u64,
    inputs: Option<Vec<Input>>,
    between: impl FnOnce(&mut Harness),
) -> Produced {
    let before = crate::net::players::test_wire::queued(&h.listener);
    if let Some(inputs) = inputs {
        h.listener.event_state.inputs.extend(inputs);
        h.listener
            .advance_events(now)
            .unwrap_or_else(|error| panic!("advance_events at {now}: {error:?}"));
    }
    between(h);
    h.listener
        .advance_pursuit(now)
        .unwrap_or_else(|error| panic!("advance_pursuit at {now}: {error:?}"));
    let produced = Produced {
        notified: h
            .listener
            .outbound
            .rpcs
            .iter()
            .skip(before[1])
            .filter_map(|rpc| state_of(h, rpc))
            .collect(),
        in_entries: h
            .listener
            .outbound
            .entries
            .iter()
            .skip(before[2])
            .flat_map(|(_, calls)| calls)
            .filter_map(|rpc| state_of(h, rpc))
            .collect(),
        queued: h
            .listener
            .outbound
            .rpcs
            .iter()
            .skip(before[1])
            .copied()
            .collect(),
    };
    if let Err(end) = crate::net::queue_owned(&mut h.listener, host, now, 1) {
        panic!("the session refused the pass at {now}: {end:?}");
    }
    host.poll(now);
    produced
}

/// Whether a section deleting `object` still waits in the listener.
fn deletion_waits(h: &Harness, object: u16) -> bool {
    h.listener
        .outbound
        .sections
        .iter()
        .chain(
            h.listener
                .outbound
                .entries
                .iter()
                .map(|(section, _)| section),
        )
        .any(|section| section.deleted.contains(&object))
}

// No approved or draft scenario states the deletion's place: proposal `specs/proposals/restart-mode-deletion-follows-the-leave.md`, scenario EVT-RST-004.
#[test]
fn a_restarted_modes_deletion_is_not_held_behind_its_courses_roadblock_release() {
    let mut h = racing_with_roadblocks();
    let (mut host, clock) = crate::net::players::test_wire::session_with_world(&h.listener);
    let game_mode = h.race().game_mode;
    let target = h.race().logics[&Logic::Restart];
    let start = clock.max(5000);

    // The running race holds its course: the reservation is a notification.
    let reserved = pass(&mut h, &mut host, start, None, |_| {});
    assert_eq!(
        (reserved.notified.as_slice(), reserved.in_entries.as_slice()),
        (&[RESERVED][..], &[][..]),
        "the course's reservation"
    );

    // The Restart is chosen; the pass of the root's release ends the
    // course. The exit's memberships are queued by the event step of that
    // pass, ahead of the pursuit step.
    let mut now = start + 50;
    let mut released = pass(
        &mut h,
        &mut host,
        now,
        Some(vec![logic(RESTART, target)]),
        |_| {},
    );
    assert_eq!(h.race().exit, Some(Exit::Restart), "the Restart is chosen");
    while !h.race().awaiting_leave {
        assert!(
            released.notified.is_empty() && released.in_entries.is_empty(),
            "no release before the root's: {released:?}"
        );
        now += 50;
        assert!(now < start + 5_000, "the mode never asked for the leave");
        released = pass(&mut h, &mut host, now, Some(vec![]), |h| {
            if h.race().awaiting_leave {
                let scene = h.scene();
                let membership = crate::event_logic::call(
                    h.listener.players.objects(),
                    scene,
                    h.selector(2),
                    0,
                    Some(h.participant),
                    Arguments::Word(0),
                )
                .unwrap();
                h.listener
                    .outbound
                    .extend_rpcs(std::iter::repeat_n(HostRpc::GameMode(membership), BACKLOG));
            }
        });
    }
    // The root's release does not end the course (official E994 run 02: no
    // roadblock state between the root's release, row 7021, and the mode's
    // deletion, row 7025).
    assert!(
        released.notified.is_empty() && released.in_entries.is_empty(),
        "no release in the root's pass: {released:?}"
    );
    assert!(
        host.rpc_progress().1 > BACKLOG - 2 * nfs_world::session::MAX_EAGER_NOTIFICATIONS,
        "the memberships still wait in the session: {:?}",
        host.rpc_progress()
    );

    // The client leaves the mode. Its deletion goes to the session in that
    // pass, while the memberships and the release behind them still wait.
    let leave = h.leave();
    now += 50;
    pass(&mut h, &mut host, now, Some(vec![leave]), |_| {});
    assert!(
        h.listener.players.objects().get(game_mode).is_none(),
        "the leave deletes the mode"
    );
    assert!(
        !deletion_waits(&h, game_mode),
        "the mode's deletion left with the leave's pass: sections {}, entries {}",
        h.listener.outbound.sections.len(),
        h.listener.outbound.entries.len()
    );
    assert!(
        host.rpc_progress().1 > BACKLOG - 3 * nfs_world::session::MAX_EAGER_NOTIFICATIONS,
        "it did not wait for the memberships: {:?}",
        host.rpc_progress()
    );

    // The relocation keeps the old mode's course until it has left free
    // roam: the release is a notification, never an entry, of the pass that
    // sends the relocation's STARTUP Leave, and follows that call directly
    // (official E994 run 02 row 7066: STARTUP selector 1 method 1 and
    // Gameplay selector 45 method 4 with the participant, then the Cops
    // scene's states, value 1; the Gameplay call is the world activation
    // pass's and is not part of this harness).
    let released = loop {
        assert!(
            h.listener.event_state.restarts[&h.participant]
                .course
                .is_some(),
            "the course is held until free roam is left"
        );
        now += 50;
        assert!(now < start + 10_000, "the relocation never left free roam");
        let produced = pass(&mut h, &mut host, now, Some(vec![]), |_| {});
        if !produced.queued.is_empty() || !produced.in_entries.is_empty() {
            break produced;
        }
    };
    assert_eq!(
        (released.notified.as_slice(), released.in_entries.as_slice()),
        (&[REMOVED][..], &[][..]),
        "the course's release is a notification of the pass that leaves free roam, never an entry: {:?}",
        released.queued
    );
    let at = released
        .queued
        .iter()
        .position(|rpc| state_of(&h, rpc).is_some())
        .unwrap();
    assert!(
        at > 0
            && matches!(
                released.queued[at - 1],
                HostRpc::Participant(Notification {
                    call: Call::Leave,
                    participant,
                    ..
                }) if participant == h.participant
            ),
        "the release follows the free-roam Leave: {:?}",
        released.queued
    );
    assert!(
        h.listener.event_state.restarts[&h.participant]
            .course
            .is_none(),
        "the course ended with the Leave"
    );
}

/// The roadblock states among the calls waiting in the listener.
fn waiting_states(h: &Harness) -> Vec<u32> {
    h.listener
        .outbound
        .rpcs
        .iter()
        .filter_map(|rpc| state_of(h, rpc))
        .collect()
}

/// The pursuit pass is taken whole or not at all: with no room for the
/// course's calls in the listener's call queue (`MAX_RPC_QUEUE`, the
/// server's own bound) the reservation is not committed, and the next pass
/// with room queues it, once.
// No approved or draft scenario: the bound is the server's own (READ `nfs_world::session::MAX_RPC_QUEUE`), named in proposal `specs/proposals/restart-mode-deletion-follows-the-leave.md`.
#[test]
fn a_full_call_queue_defers_the_courses_reservation_whole() {
    let mut h = racing_with_roadblocks();
    let scene = h.scene();
    let filler = HostRpc::GameMode(
        crate::event_logic::call(
            h.listener.players.objects(),
            scene,
            h.selector(2),
            0,
            Some(h.participant),
            Arguments::Word(0),
        )
        .unwrap(),
    );
    h.listener
        .outbound
        .resize_rpcs(nfs_world::session::MAX_RPC_QUEUE, filler);
    h.listener.advance_pursuit(5_000).unwrap();
    assert_eq!(
        h.listener.outbound.rpcs.len(),
        nfs_world::session::MAX_RPC_QUEUE,
        "nothing is queued past the bound"
    );
    assert!(waiting_states(&h).is_empty(), "no reservation yet");

    h.listener.outbound.rpcs.clear();
    h.listener.advance_pursuit(5_050).unwrap();
    assert_eq!(waiting_states(&h), [RESERVED], "the next pass queues it");
    h.listener.advance_pursuit(5_100).unwrap();
    assert_eq!(waiting_states(&h), [RESERVED], "once");
}
