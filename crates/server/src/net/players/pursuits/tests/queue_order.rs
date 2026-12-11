// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Round 37, lane fold: the send-queue experiment for TT020 ep5.
//!
//! OBSERVED (research fixture `pursuit-order-mro-tt020-ep5.json`, official
//! ep5 created at 2977.884, row 154829): the pursuit's creation snapshot
//! holds only the driving fine (`[[10, 1, 95]]`); the activation's
//! IgnoredSurrender top-up (action 0, $405) arrives 0.197 s later as its own
//! fine call. Round 36 (lane traffic) found ours folding that top-up into
//! the creation whenever an unrelated ghost section waited ahead of the
//! creation in the outbound lane: the session sends one queued section per
//! send, so the creation waited a tick and the activation, charged one walk
//! later, was already sampled into it.
//!
//! Two runs with the same pursuit creation (Spotted, heat 2) and the same
//! activation one tick later (the HeatEscalation walk). Only run 2 differs:
//! one unrelated ghost section is queued ahead of the creation. The ticks
//! follow the world loop's order (`world_ticks`, then `poll`, then the
//! flush, `net::run_world`).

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
}

fn run(ahead: bool) -> Run {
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
    let mut charges = Vec::new();
    let mut frames = Vec::new();
    for tick in (20_000..=22_000).step_by(50) {
        driver.advance_pursuit(tick).unwrap();
        frames.extend(
            host_frames(&client, &host.poll(tick).send)
                .into_iter()
                .map(|(bytes, bits)| (tick, bytes, bits)),
        );
        let created = queued.is_none() && driver.pursuit.session.is_some();
        if created && ahead {
            // The unrelated ghost section ahead of the creation (lane traffic:
            // ghost 340's one-record section at 164.250 s). It names no
            // object of the pursuit.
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

/// The send timing follows proposal `pursuit-snapshot-sampled-at-the-next-send.md`.
// Spec: PUR-ACT-NEW-005 (partly: the top-up arrives once, after a creation that holds only the earlier fines; the $95/$405 amounts are not asserted, this fixture's top-up is $0)
// Spec: PUR-FIN-OPEN-002 (partly: the opening and final totals are not asserted)
#[test]
fn an_unrelated_section_ahead_does_not_fold_the_activation_into_the_creation() {
    for ahead in [false, true] {
        let run = run(ahead);
        eprintln!("ahead {ahead}: {run:?}");
        // The same creation and activation ticks in both runs; only the
        // creation's send moves (one queued section a send).
        assert_eq!(
            (run.queued, run.charged, run.sent),
            (20_250, 20_300, if ahead { 20_350 } else { 20_300 }),
            "ahead {ahead}: queued, charged, sent"
        );
        assert!(
            run.snapshot.iter().all(|entry| entry.0 != 0),
            "ahead {ahead}: the creation is first seen without the top-up: {run:?}"
        );
        assert_eq!(
            run.top_ups.len(),
            1,
            "ahead {ahead}: the top-up arrives once, as its own call: {run:?}"
        );
        assert!(
            run.top_ups[0].0 >= run.sent,
            "ahead {ahead}: the top-up follows the creation: {run:?}"
        );
    }
}
