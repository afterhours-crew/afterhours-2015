// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The course's release in a pursuit pass that has other output (#409,
//! round 32): the second `queue_course_calls` site of `advance_pursuit`.
//!
//! A pass with records, calls or deletions of its own queues them as
//! entries. It is the site a story case takes: in the chain trial of
//! 10 December the release pass of won-time-trial-020-nar carried a live
//! pursuit's output (`server.log`: `notifications=5 records=2`). Here the
//! release pass is the one in which a Restart's relocation leaves free
//! roam (`State::roadblock_course`), and a police car placed after the
//! choice triggers a pursuit in it. The
//! course's calls are queued as notifications there too, before the pass's
//! entries are produced.
//!
//! What the order means on the wire: inside one flush a notification never
//! waits for an entry of the same flush (`outbound::Stamp` orders calls
//! before entries of one epoch), so the two orders of the two queueing
//! calls give the same frames today. The production order is still pinned
//! here, by the stamps' sequence, so that a change of the stamp rule cannot
//! silently put a course's release behind the pass's own entries.
use super::*;
use crate::net::players::pursuits::tests::trigger_after_smashes;
use crate::traffic_content::population::tests::{fill, make_police};

/// [`racing_with_roadblocks`], keeping the traffic content so that a
/// police car can be placed later.
fn racing_with_traffic_content() -> (Harness, nfs_content::traffic::Content) {
    let mut h = harness();
    race(&mut h);
    super::super::restart::configure(&mut h);
    h.content = Arc::new(h.content.as_ref().clone().with_navigation(road()).unwrap());
    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
    let (traffic, content) =
        crate::traffic_content::population::tests::official_population(&mut h.listener.players);
    h.listener.traffic_population = Some(traffic);
    crate::net::players::pursuits::tests::host_pursuits(&mut h.listener, Some(roadblocks()));
    crate::net::players::pursuits::tests::course_focus::focus_at(
        &mut h.listener,
        h.participant,
        [0.; 3],
    );
    (h, content)
}

/// Place one police car in the world now. A Restart's choice removes the
/// world's AI cars, so the car of this test arrives after it.
fn place_cop(h: &mut Harness, content: &nfs_content::traffic::Content) -> u16 {
    let mut traffic = h.listener.traffic_population.take().unwrap();
    make_police(&mut traffic);
    let cop = fill(
        &mut traffic,
        &mut h.listener.players,
        content,
        HOST_SELECTOR as u8,
        h.listener.persona,
        1,
    )[0]
    .participant;
    assert!(traffic.cops().contains(&cop), "the placed car is police");
    h.listener.traffic_population = Some(traffic);
    cop
}

// No approved or draft scenario states where a course's release is queued: proposal `specs/proposals/restart-mode-deletion-follows-the-leave.md`, scenario EVT-RST-004.
#[test]
fn a_release_in_a_pass_with_other_output_is_a_notification_produced_before_that_passes_entries() {
    let (mut h, traffic_content) = racing_with_traffic_content();
    let (mut host, clock) = crate::net::players::test_wire::session_with_world(&h.listener);
    let target = h.race().logics[&Logic::Restart];
    let start = clock.max(5000);
    let reserved = pass(&mut h, &mut host, start, None, |_| {});
    assert_eq!(
        (reserved.notified.as_slice(), reserved.in_entries.as_slice()),
        (&[RESERVED][..], &[][..]),
        "the course's reservation"
    );

    // The Restart is chosen. The event step of the last passes runs here by
    // hand, so that the pass that leaves free roam is known before its
    // pursuit step runs.
    let mut now = start + 50;
    pass(
        &mut h,
        &mut host,
        now,
        Some(vec![logic(RESTART, target)]),
        |_| {},
    );
    assert_eq!(h.race().exit, Some(Exit::Restart), "the Restart is chosen");
    while !h.race().awaiting_leave {
        now += 50;
        assert!(now < start + 5_000, "the mode never asked for the leave");
        let quiet = pass(&mut h, &mut host, now, Some(vec![]), |_| {});
        assert!(
            quiet.notified.is_empty() && quiet.in_entries.is_empty(),
            "no release before the mode has ended: {quiet:?}"
        );
    }
    // The client leaves the mode; the relocation holds the course until it
    // has left free roam.
    let leave = h.leave();
    now += 50;
    let quiet = pass(&mut h, &mut host, now, Some(vec![leave]), |_| {});
    assert!(
        quiet.notified.is_empty() && quiet.in_entries.is_empty(),
        "no release in the pass of the leave: {quiet:?}"
    );
    loop {
        now += 50;
        assert!(now < start + 10_000, "the relocation never left free roam");
        h.listener.advance_events(now).unwrap();
        if h.listener.event_state.restarts[&h.participant]
            .course
            .is_none()
        {
            break;
        }
        let quiet = pass(&mut h, &mut host, now, None, |_| {});
        assert!(
            quiet.notified.is_empty() && quiet.in_entries.is_empty(),
            "no release before free roam is left: {quiet:?}"
        );
    }

    // The pass that leaves free roam, with a pursuit trigger on the racer in
    // it (a sighting and a CopSmash on its plb): the pursuit pass creates the
    // racer's pursuit ghosts and has output of its own.
    let cop = place_cop(&mut h, &traffic_content);
    trigger_after_smashes(&mut h.listener, now, cop, h.participant, 0);
    let before = crate::net::players::test_wire::queued(&h.listener);
    h.listener.advance_pursuit(now).unwrap();
    let entries = h.listener.outbound.entries.stamps().split_off(before[2]);
    assert!(
        !entries.is_empty(),
        "the pass has output of its own: it queues entries"
    );
    let releases: Vec<_> = h
        .listener
        .outbound
        .rpcs
        .iter()
        .zip(h.listener.outbound.rpcs.stamps())
        .skip(before[1])
        .filter(|(rpc, _)| state_of(&h, rpc) == Some(REMOVED))
        .map(|(_, stamp)| stamp)
        .collect();
    assert_eq!(
        releases.len(),
        1,
        "the course's release is a notification of the pass with other output"
    );
    let in_entries: Vec<u32> = h
        .listener
        .outbound
        .entries
        .iter()
        .skip(before[2])
        .flat_map(|(_, calls)| calls)
        .filter_map(|rpc| state_of(&h, rpc))
        .collect();
    assert!(in_entries.is_empty(), "never in an entry: {in_entries:?}");
    assert!(
        entries
            .iter()
            .all(|entry| releases[0].produced() < entry.produced()),
        "the release is produced before the pass's entries: {:?} against {entries:?}",
        releases[0]
    );
}
