// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Round 37, lane fold: the send-queue experiment for TT020 ep5.
//!
//! OBSERVED (research fixtures `pursuit-order-mro-tt020-ep{4,5,6}.json`),
//! with the sampling point INFERRED from them: the official host samples a
//! pursuit's opening at its first serialization. ep4 (2941.078) and ep6 (3019.483) carry the activation's IgnoredSurrender
//! top-up in the creation snapshot (`[[0, 1, 450], [9, 1, 50]]`,
//! `[[0, 1, 385], [10, 1, 115]]`), activated in the next packet (+0.101,
//! +0.098 s); ep5 (2977.884) does not (`[[10, 1, 95]]`), its top-up a call
//! 0.197 s later. The official host sends every pending ghost in its next
//! packet, about every 100 ms (ref-mro row 154829: the creations leave with
//! 17 updates of other ghosts).
//!
//! Two runs with the same pursuit creation (Spotted, heat 2) and the same
//! activation one tick later (the HeatEscalation walk). Only run 2 differs:
//! one unrelated ghost section is queued ahead of the creation. The ticks
//! follow the world loop's order (`world_ticks`, then `poll`, then the
//! flush, `net::run_world`). Our session sends one queued section a send,
//! so in run 2 the creation leaves one send later, after the activation was
//! charged, and its snapshot holds the top-up: sampled at its own send, as
//! the official ep4/ep6 openings are. That the creation waits behind an
//! unrelated section is our divergence (the official packet carries both);
//! sealing the opening at our first send instead (round 37, reverted) broke
//! ep6 in both TT020 cases, so the TT020 ep5 fold is decided by when the
//! activation is charged, not by this queue alone.

use super::*;
use nfs_world::{frame, participants::HostRpc, replication::entity, session::testing::host_frames};

/// What one run delivered: the creation's three ticks and what the client
/// read.
#[derive(Debug)]
struct Run {
    /// The tick whose flush queued the creation in the session.
    queued: u64,
    /// The tick whose flush queued the activation's fine.
    charged: u64,
    /// The tick whose poll put the creation on the wire.
    sent: u64,
    /// The fine ledger of the creation's snapshot, as the client read it.
    snapshot: Vec<(i8, i8, i16)>,
    /// (tick, amount) of every IgnoredSurrender fine call the client read.
    top_ups: Vec<(u64, u32)>,
    /// The tick whose flush queued the later VehicleCollision fine.
    later_charged: Option<u64>,
    /// (tick, action, amount) of every other fine call the client read.
    other_fines: Vec<(u64, u32, u32)>,
}

fn run(ahead: bool) -> Run {
    run_with(usize::from(ahead), None)
}

/// `ahead` unrelated sections queued before the creation; `collision` the
/// tick of a plb VehicleCollision report (selector 8) during the pursuit.
fn run_with(ahead: usize, collision: Option<u64>) -> Run {
    let (mut driver, _, pursued, cops) = hosted(1);
    let (_car, _network) = super::road_sighting::driver_on_lane(&mut driver, pursued, 100.0);
    let (mut host, client, _) =
        crate::net::players::test_wire::session_with_world_and_client(&driver);
    let mut reader = nfs_world::replication::section::Bindings::default();
    for section in nfs_world::replication::section::split_timed_records(
        driver.players.objects().snapshot(),
        nfs_world::application::OUTBOUND_FRAME_BITS - 104,
    )
    .unwrap()
    {
        reader.apply(&section).unwrap();
    }
    let mut reader = reader.with_entities(crate::pursuit::wire::tests::pursuit_codec());
    // Five ObjectSmash reports put the pursuit above the pull-over heat
    // threshold; Speeding creates it Spotted in the 20,250 ms tick and the
    // next walk's HeatEscalation activates it in the 20,300 ms tick
    // (`the_plbs_road_query_runs_on_the_update_walks`).
    sighting(&mut driver, 20_000, cops[0], pursued);
    for _ in 0..5 {
        driver.pursuit.inputs.push((
            20_000,
            Claim::Plb {
                pursued,
                selector: 1,
            },
        ));
    }
    let mut queued = None;
    let mut charged = None;
    let mut later_charged = None;
    let mut charges = Vec::new();
    let mut others = Vec::new();
    let mut frames = Vec::new();
    for tick in (20_000..=22_000).step_by(50) {
        if collision == Some(tick) {
            driver.pursuit.inputs.push((
                tick,
                Claim::Plb {
                    pursued,
                    selector: 8,
                },
            ));
        }
        driver.advance_pursuit(tick).unwrap();
        frames.extend(
            host_frames(&client, &host.poll(tick).send)
                .into_iter()
                .map(|(bytes, bits)| (tick, bytes, bits)),
        );
        let created = queued.is_none() && driver.pursuit.session.is_some();
        let ahead_now = if created { ahead } else { 0 };
        for _ in 0..ahead_now {
            // The unrelated ghost sections ahead of the creation, CONSTRUCTED
            // empty (one stands in for lane traffic's one-record section of
            // ghost 340 at 164.250 s; the session queues both alike, one
            // section a send; several stand in for a held queue, such as
            // TT020 ep6's wait for a rival's level). They name no object of
            // the pursuit.
            host.queue_replication(Section {
                float_bits: None,
                flag: false,
                setup: None,
                deleted: vec![],
                records: vec![],
            })
            .unwrap();
        }
        let produced: Vec<HostRpc> = driver
            .outbound
            .entries
            .iter()
            .flat_map(|(_, calls)| calls)
            .chain(driver.outbound.rpcs.iter())
            .filter(|call| top_up(call).is_some())
            .copied()
            .collect();
        let charging = charged.is_none() && !produced.is_empty();
        let other: Vec<HostRpc> = driver
            .outbound
            .entries
            .iter()
            .flat_map(|(_, calls)| calls)
            .chain(driver.outbound.rpcs.iter())
            .filter(|call| fine(call).is_some_and(|(action, _)| action != 0))
            .copied()
            .collect();
        if later_charged.is_none() && collision.is_some_and(|at| tick >= at) && !other.is_empty() {
            later_charged = Some(tick);
        }
        for call in other {
            if !others.contains(&call) {
                others.push(call);
            }
        }
        for call in produced {
            if !charges.contains(&call) {
                charges.push(call);
            }
        }
        crate::net::players::test_wire::flush(&mut driver, &mut host).unwrap();
        if created {
            queued = Some(tick);
        }
        if charging {
            charged = Some(tick);
        }
    }
    let mode = driver.pursuit.session.as_ref().unwrap().1.ids[&Ghost::Mode];
    let mut sent = None;
    let mut snapshot = None;
    let mut top_ups = Vec::new();
    let mut other_fines = Vec::new();
    for (tick, bytes, bits) in frames {
        let span = BitSpan::new(&bytes, 0, bits).unwrap();
        let frame = frame::parse(span, frame::Direction::FromHost).unwrap();
        if let Some(messages) = &frame.messages {
            for msg in messages.groups.iter().flat_map(|group| &group.messages) {
                if let frame::Message::Opaque { index: 47, body } = msg {
                    for charge in &charges {
                        let encoded = charge.encode().unwrap();
                        if body.len() == encoded.len()
                            && (0..body.len())
                                .all(|i| body.read_u32(i, 1) == encoded.span().read_u32(i, 1))
                        {
                            top_ups.push((tick, top_up(charge).unwrap()));
                        }
                    }
                    for charge in &others {
                        let encoded = charge.encode().unwrap();
                        if body.len() == encoded.len()
                            && (0..body.len())
                                .all(|i| body.read_u32(i, 1) == encoded.span().read_u32(i, 1))
                        {
                            let (action, amount) = fine(charge).unwrap();
                            other_fines.push((tick, action, amount));
                        }
                    }
                }
            }
        }
        if let Some(ghost) = frame.ghost {
            let section = reader
                .decode(span.after(ghost.start).unwrap())
                .unwrap()
                .section;
            for record in section.records {
                if record.id == mode
                    && let Some(replication::Initial::Entity { fields, .. }) = record.initial
                {
                    let entity::Initial::RpcCopFineTracker {
                        snapshot: ledger, ..
                    } = &fields[16]
                    else {
                        panic!("fine tracker")
                    };
                    assert!(sent.is_none(), "the creation is sent once");
                    sent = Some(tick);
                    snapshot = Some(ledger.entries.clone());
                }
            }
        }
    }
    Run {
        queued: queued.expect("the pursuit was created"),
        charged: charged.expect("the activation charged the driver"),
        sent: sent.expect("the creation reached the client"),
        snapshot: snapshot.unwrap(),
        top_ups,
        later_charged,
        other_fines,
    }
}

fn fine(call: &HostRpc) -> Option<(u32, u32)> {
    match call {
        HostRpc::GameMode(call) => match call.arguments {
            nfs_world::game_mode::Arguments::Fine { action, amount } => Some((action, amount)),
            _ => None,
        },
        _ => None,
    }
}

fn top_up(call: &HostRpc) -> Option<u32> {
    match call {
        HostRpc::GameMode(call) => match call.arguments {
            nfs_world::game_mode::Arguments::Fine { action: 0, amount } => Some(amount),
            _ => None,
        },
        _ => None,
    }
}

// Spec: PUR-FIN-OPEN-001 (partly: a charge made before the creation's first send is in the snapshot and not sent again; amounts and the active flag are not asserted)
// Spec: PUR-FIN-OPEN-002 (partly: a charge made after the creation's send arrives once, as its own call; the totals are not asserted)
#[test]
fn the_opening_is_sampled_at_the_creations_own_send() {
    for ahead in [false, true] {
        let run = run(ahead);
        eprintln!("ahead {ahead}: {run:?}");
        // The same creation and activation ticks in both runs; only the
        // creation's send moves (one queued section a send). The run-2 send
        // tick characterizes our queue, a known divergence from the official
        // packet (module doc), not an official-backed value.
        assert_eq!(
            (run.queued, run.charged, run.sent),
            (20_250, 20_300, if ahead { 20_350 } else { 20_300 }),
            "ahead {ahead}: queued, charged, sent"
        );
        let folded = run.snapshot.iter().filter(|entry| entry.0 == 0).count();
        if ahead {
            // Charged before the creation's send: in the snapshot, once.
            assert_eq!(folded, 1, "ahead: the top-up in the snapshot: {run:?}");
            assert!(run.top_ups.is_empty(), "ahead: not sent again: {run:?}");
        } else {
            assert_eq!(folded, 0, "first seen without the top-up: {run:?}");
            assert_eq!(run.top_ups.len(), 1, "the top-up once, as a call: {run:?}");
            assert!(run.top_ups[0].0 >= run.sent, "after the creation: {run:?}");
        }
    }
}

// Proposal: pursuit-opening-sampled-by-the-next-official-packet (TT020 ep6: the Racing fine of
// +0.398 s is not in the official creation snapshot).
// Spec: PUR-FIN-OPEN-001 (partly: the activation charge made before the creation leaves is in its snapshot once)
// Spec: PUR-FIN-OPEN-002 (partly: a charge made after the opening was sampled arrives once, as its own call)
#[test]
fn a_charge_after_one_official_packet_is_not_folded_into_a_held_creation() {
    // Four unrelated sections hold the creation (queued 20,250) until the
    // 20,500 send. The activation is charged at 20,300, inside the official
    // packet; the collision is charged at 20,400, after it, while the
    // creation still waits.
    let run = run_with(4, Some(20_400));
    eprintln!("held: {run:?}");
    assert_eq!(
        (run.queued, run.charged, run.later_charged, run.sent),
        (20_250, 20_300, Some(20_400), 20_500),
        "queued, charged, later charged, sent"
    );
    assert_eq!(
        run.snapshot.iter().filter(|entry| entry.0 == 0).count(),
        1,
        "the activation charge is in the snapshot: {run:?}"
    );
    assert!(run.top_ups.is_empty(), "not sent again: {run:?}");
    assert!(
        !run.snapshot.iter().any(|entry| entry.0 == 7),
        "the later VehicleCollision is not in the snapshot: {run:?}"
    );
    let collisions: Vec<_> = run.other_fines.iter().filter(|f| f.1 == 7).collect();
    assert_eq!(
        collisions.len(),
        1,
        "the collision once, as a call: {run:?}"
    );
    assert!(collisions[0].0 >= run.sent, "after the creation: {run:?}");
}
