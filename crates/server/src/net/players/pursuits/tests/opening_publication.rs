// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_world::{frame, participants::HostRpc, replication::entity, session::testing::host_frames};

const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/police/opening-fine-total.feature"
));

// Executes: PUR-FIN-OPEN-001
// Spec: PUR-FIN-OPEN-001
#[test]
fn executes_pur_fin_open_001() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-FIN-OPEN-001",
        &[
            "Given the driver owes $150 for hitting a police car",
            "When the driver ignores the police before the server announces the pursuit",
            "Then the announcement shows an active chase and a total fine of $500",
            "Then the $350 charge for ignoring the police appears only once",
        ],
        || check_openings(&[(false, false)]),
    );
}

// Executes: PUR-FIN-OPEN-002
// Spec: PUR-FIN-OPEN-002
#[test]
fn executes_pur_fin_open_002() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-FIN-OPEN-002",
        &[
            "Given the driver owes $150 for hitting a police car",
            "When the server announces the pursuit while the driver can still pull over",
            "Then the opening total is $150",
            "When the driver ignores the police and the chase becomes active",
            "Then the driver receives one additional charge of $350, bringing the total to $500",
        ],
        || check_openings(&[(true, false)]),
    );
}

#[test]
fn the_first_pursuit_snapshot_includes_only_charges_made_before_publication() {
    check_openings(&[(true, false), (false, false), (false, true)]);
}

fn check_openings(cases: &[(bool, bool)]) {
    for &(published, barrier) in cases {
        let (mut driver, _, pursued, cops) = hosted(1);
        let (mut host, client, mut clock) =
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
        let (_, cop, _) = driver.traffic_population.as_ref().unwrap().cop_motions()[0];
        driver.pursuit.focus = Some(vec![crate::traffic_content::population::Focus {
            id: pursued,
            position: [cop[0] + 60., cop[1], cop[2]],
            velocity: [0.; 3],
            forward: [1., 0., 0.],
        }]);
        trigger(&mut driver, 1000, cops[0], pursued);
        driver.advance_pursuit(1000).unwrap();
        let mode = driver.pursuit.session.as_ref().unwrap().1.ids[&Ghost::Mode];
        let mut received = Vec::new();
        let mut drain = |host: &mut nfs_world::session::Host, received: &mut Vec<_>| {
            for _ in 0..100 {
                clock += 50;
                received.extend(
                    host_frames(&client, &host.poll(clock).send)
                        .into_iter()
                        .map(|(bytes, bits)| (clock, bytes, bits)),
                );
                if host.replication_progress().1 == 0 && host.rpc_progress().1 == 0 {
                    return;
                }
            }
            panic!("queued frames must reach the driver");
        };
        crate::net::players::test_wire::flush(&mut driver, &mut host).unwrap();
        if published {
            drain(&mut host, &mut received);
        }
        let preceding = barrier.then(|| {
            // A valid 32-bit fine call too large for the signed 16-bit initial ledger.
            // A later fine or activation cannot move ahead of this queued call.
            let replication::Initial::Entity { fields, .. } =
                &driver.players.objects().get(mode).unwrap().initial
            else {
                panic!("pursuit mode")
            };
            let tracker = fields[16].rpc().unwrap();
            let call = crate::event_logic::call(
                driver.players.objects(),
                mode,
                tracker.selector,
                0,
                None,
                nfs_world::game_mode::Arguments::Fine {
                    action: 1,
                    amount: 40_000,
                },
            )
            .unwrap();
            host.queue_replication_after(
                Section {
                    float_bits: None,
                    flag: false,
                    setup: None,
                    deleted: vec![],
                    records: vec![],
                },
                vec![HostRpc::GameMode(call)],
            )
            .unwrap();
            call.encode().unwrap()
        });

        driver.pursuit.focus.as_mut().unwrap()[0].velocity = [20., 0., 0.];
        let mut fine = None;
        for at in (1050..=6000).step_by(50) {
            driver.advance_pursuit(at).unwrap();
            fine = fine.or_else(|| {
                driver
                    .outbound
                    .entries
                    .iter()
                    .flat_map(|(_, calls)| calls)
                    .find_map(|call| match call {
                        HostRpc::GameMode(call)
                            if matches!(
                                call.arguments,
                                nfs_world::game_mode::Arguments::Fine {
                                    action: 0,
                                    amount: 350
                                }
                            ) =>
                        {
                            Some(*call)
                        }
                        _ => None,
                    })
            });
            crate::net::players::test_wire::flush(&mut driver, &mut host).unwrap();
            if session(&driver).state() == pursuit::State::Active {
                break;
            }
        }
        assert_eq!(session(&driver).pursuit().total_fine(), 500);
        let fine = fine
            .expect("the pursuit charged the driver for ignoring the police")
            .encode()
            .unwrap();
        drain(&mut host, &mut received);
        let mut snapshots = Vec::new();
        let mut later_fines = Vec::new();
        for (sent, bytes, bits) in received {
            let span = BitSpan::new(&bytes, 0, bits).unwrap();
            let frame = frame::parse(span, frame::Direction::FromHost).unwrap();
            if let Some(messages) = frame.messages {
                for msg in messages.groups.iter().flat_map(|group| &group.messages) {
                    if let frame::Message::Opaque { index: 47, body } = msg {
                        for (amount, charge) in [(40_000, preceding.as_ref()), (350, Some(&fine))] {
                            if let Some(charge) = charge
                                && body.len() == charge.len()
                                && (0..body.len())
                                    .all(|i| body.read_u32(i, 1) == charge.span().read_u32(i, 1))
                            {
                                later_fines.push(amount);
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
                        let entity::Initial::GameModeRoot(root) = &fields[0] else {
                            panic!("mode clock")
                        };
                        assert_eq!(
                            f32::from_bits(root.age),
                            (sent as f64 / 1000. - f64::from_bits(root.start)) as f32,
                            "age at first publication"
                        );
                        let entity::Initial::RpcCopFineTracker { snapshot, .. } = &fields[16]
                        else {
                            panic!("fine tracker")
                        };
                        snapshots.push((
                            fields[10].clone(),
                            fields[12].clone(),
                            snapshot.entries.clone(),
                        ));
                    }
                }
            }
        }
        let mut expected = vec![(4, 1, 150)];
        let separate = published || barrier;
        if !separate {
            expected.insert(0, (0, 1, 350))
        }
        assert_eq!(
            snapshots,
            [(
                entity::Initial::BoolProperty(Some(separate)),
                entity::Initial::BoolProperty(Some(!separate)),
                expected
            )],
            "published before activation: {published}"
        );
        let mut expected_calls = Vec::new();
        if barrier {
            expected_calls.push(40_000);
        }
        if separate {
            expected_calls.push(350);
        }
        assert_eq!(
            later_fines, expected_calls,
            "each charge is delivered once, in order"
        );
    }
}
