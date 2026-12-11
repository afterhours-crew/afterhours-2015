// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Round 37b, lane fold: when the activation's IgnoredSurrender charge is
//! made decides whether a pursuit created above the pull-over heat
//! announces it (PUR-FIN-OPEN-001) or sends it on its own (PUR-FIN-OPEN-002).
//!
//! TRACED (client image, proposal
//! `pursuit-chase-starts-late-after-a-recent-pursuit`): the charge comes
//! from the new mode's first HeatEscalation pass (0x1446344a0 writes
//! BustingEnabled on a heat change; `activate` 0x14466a8d0 has no cop or
//! target gate). OBSERVED: in the two official creations at heat 2 or more
//! without the charge in the announcement (MRO 2977.884, TT020 ep5;
//! outlaw-medium 2245.218) the previous pursuit's mode was deleted 3.804 and
//! 4.604 s before, and the creation cop's chase goal came one host packet
//! (0.1 s) late; in the 11 others the gap is 6.703 s or more (TT020 ep6:
//! 6.703 s, charge in the announcement), or there was no earlier pursuit.
//!
//! Runs that differ only in when the lane's previous mode was deleted
//! (none, 6.703, 4.604 or 3.804 s before the creation), each with the
//! same pursuit creation (Spotted, above the pull-over heat, 20,250 ms tick)
//! and the same unrelated ghost section queued ahead of it, so the creation
//! leaves on the 20,350 ms send, as the official one leaves on the host's
//! next packet (`queue_order`). The fixture's top-up amount is 0 (its
//! trigger total is already 500); the shape and the amount's single
//! delivery are the variable, not the amount.

use super::*;
use nfs_world::{frame, participants::HostRpc, replication::entity, session::testing::host_frames};

#[derive(Debug)]
struct Run {
    /// The tick whose flush queued the creation.
    queued: u64,
    /// The tick whose flush queued the activation's fine.
    charged: u64,
    /// The tick whose poll put the creation on the wire.
    sent: u64,
    /// The creation snapshot's fine ledger, as the client read it.
    snapshot: Vec<(i8, i8, i16)>,
    /// (tick, amount) of every IgnoredSurrender fine call the client read.
    top_ups: Vec<(u64, u32)>,
}

fn run(previous_mode_deleted_before: Option<f64>) -> Run {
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
    // The creation is made on a walk of the 20,250 ms tick (as in
    // `queue_order`); the previous mode's deletion is counted from 20.25 s.
    driver.pursuit.mode_deleted_at = previous_mode_deleted_before.map(|gap| 20.25 - gap);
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
        if created {
            // The unrelated section ahead of the creation, CONSTRUCTED empty
            // (`queue_order`).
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

// Spec: PUR-FIN-OPEN-001 (partly: a charge made before the creation leaves is in its snapshot once and not sent again; the active flag and totals are not asserted)
// Spec: PUR-FIN-OPEN-002 (partly: a charge made after the creation left arrives once, as its own call; the totals are not asserted)
// Spec: PUR-ACT-NEW-005 (partly: which of its two shapes a creation takes, by the previous pursuit's deletion; amounts are the fixture's, not $95/$405)
#[test]
fn a_chase_made_right_after_another_pursuit_starts_one_packet_late() {
    let mut amounts = Vec::new();
    // OBSERVED gaps: none (TT020 ep4, no pursuit within 176 s), 6.703 s
    // (TT020 ep6), 4.604 s (outlaw-medium 2245.218), 3.804 s (TT020 ep5).
    for (gap, late) in [
        (None, false),
        (Some(6.703), false),
        (Some(4.604), true),
        (Some(3.804), true),
    ] {
        let run = run(gap);
        eprintln!("gap {gap:?}: {run:?}");
        assert_eq!((run.queued, run.sent), (20_250, 20_350), "gap {gap:?}");
        let folded: Vec<_> = run.snapshot.iter().filter(|entry| entry.0 == 0).collect();
        if late {
            // The mode starts one host packet late: the charge comes after
            // the creation left, once, as its own call (TT020 ep5 shape).
            assert_eq!(run.charged, 20_350, "gap {gap:?}: charged {run:?}");
            assert!(folded.is_empty(), "gap {gap:?}: not announced: {run:?}");
            assert_eq!(
                run.top_ups.len(),
                1,
                "gap {gap:?}: once, as a call: {run:?}"
            );
            assert!(
                run.top_ups[0].0 > run.sent,
                "gap {gap:?}: after the creation"
            );
            amounts.push(run.top_ups[0].1);
        } else {
            // The first HeatEscalation pass after the creation charges it
            // before the creation leaves: announced, never sent again (TT020
            // ep4 and ep6 shape).
            assert_eq!(run.charged, 20_300, "gap {gap:?}: charged {run:?}");
            assert_eq!(folded.len(), 1, "gap {gap:?}: announced once: {run:?}");
            assert!(
                run.top_ups.is_empty(),
                "gap {gap:?}: not sent again: {run:?}"
            );
            amounts.push(u32::try_from(folded[0].2).unwrap());
        }
    }
    // The same charge in every run, only its delivery differs.
    assert!(amounts.windows(2).all(|w| w[0] == w[1]), "{amounts:?}");
}

/// The lane remembers when it deleted a finished pursuit's ghosts: an
/// escape (CopSmash, active at 500, unseen at 27 s) ends with the mode's
/// deletion on the tick the session goes.
// Spec: PUR-FIN-OPEN-002 (partly: the input of the late start, the previous mode's deletion time, is recorded at the deletion; no charge is asserted)
#[test]
fn the_lane_records_its_last_mode_deletion() {
    let (mut listener, _, pursued, cops) = hosted(1);
    // The fixture of `an_escape_credits_its_rep_to_the_total_keeper`.
    listener.logic = Some(std::sync::Arc::new(
        crate::garage_logic::GarageLogic::from_json_with_reputation(
            &crate::garage_logic::tests::presentation_json(),
            Some(nfs_services::reputation::Thresholds::new(vec![0, 5000]).unwrap()),
        )
        .unwrap(),
    ));
    assert_eq!(listener.pursuit.mode_deleted_at, None);
    trigger(&mut listener, 1_000, cops[0], pursued);
    let mut ended = None;
    for t in (1_050..=120_000).step_by(50) {
        if t == 27_000 {
            unseen(&mut listener, t, cops[0]);
        }
        // The client's GameModeRoot method 0 on the mode, which the mode
        // waits for after its end row, offered on every tick after the
        // outcome (`instance_patrol_resume`).
        if listener
            .pursuit
            .session
            .as_ref()
            .is_some_and(|(session, ..)| session.pursuit().result().is_some())
        {
            listener
                .pursuit
                .inputs
                .push((t, Claim::Input(ClientInput::ModeRoot { method: 0 })));
        }
        listener.outbound.entries.clear();
        listener.advance_pursuit(t).unwrap();
        if listener.pursuit.session.is_none() {
            ended = Some(t);
            break;
        }
        assert_eq!(listener.pursuit.mode_deleted_at, None, "{t}");
    }
    let ended = ended.expect("the pursuit ended");
    assert_eq!(
        listener.pursuit.mode_deleted_at,
        Some(ended as f64 / 1000.0)
    );
}
