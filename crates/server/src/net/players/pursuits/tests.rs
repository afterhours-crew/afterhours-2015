// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::traffic_content::population::COPS_SCENE;
use nfs_protocol::world::BitSpan;
use nfs_world::{bits::BitWriter, replication::sublevel};

/// A client call body as the client sends it (selector 9 bits, method 32
/// bits, then the arguments; outlaw-drag row 39630: Cops selector 4 method
/// 0 `[252, 13, 401]` with 7 argument bits).
fn client(refs: &[u16], selector: u16, method: u32, argument_bits: usize) -> BitWriter {
    let mut payload = BitWriter::new();
    payload
        .put(selector.into(), 9)
        .put(method.into(), 32)
        .put(0, argument_bits);
    let mut body = BitWriter::new();
    body.put(0, 32).put(0, 32).put(refs.len() as u64, 8);
    for r in refs {
        body.put((*r).into(), 13);
    }
    body.put(payload.bytes().len() as u64, 9)
        .put_span(payload.span());
    body
}

fn world() -> (Players, u16, u16) {
    let mut world = Players::default();
    let player = world
        .create(
            1,
            100,
            nfs_world::replication::players::Request {
                name: b"Owner".to_vec(),
                flag: false,
                slot: 0,
            },
        )
        .unwrap()
        .unwrap();
    let participant = world.join(1, 100, player.id).unwrap().unwrap().id;
    let profile = sublevel::Profile::new(
        false,
        &std::iter::once(sublevel::Kind::Noop)
            .chain(std::iter::repeat_n(sublevel::Kind::Rpc, 5))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let scenes = sublevel::Content::new(vec![(COPS_SCENE, profile.clone())]).unwrap();
    let creation = sublevel::ordinary::creation(
        1,
        COPS_SCENE,
        None,
        nfs_protocol::world::rpc::Serial::new(0).unwrap(),
        &sublevel::ordinary::unpopulated(&profile).unwrap(),
        &scenes,
    )
    .unwrap();
    world.create_scenes(&[1], vec![creation], &scenes).unwrap();
    let cops = world.objects().scene(COPS_SCENE).unwrap();
    (world, participant, cops)
}

fn span(w: &BitWriter) -> BitSpan<'_> {
    BitSpan::new(w.bytes(), 0, w.len()).unwrap()
}

/// The sighting report names a cop of the session and one of its players'
/// participants; a report naming anything else is not the lane's. With a
/// live pursuit, calls on its ghosts are claimed by role.
#[test]
fn sightings_and_calls_on_the_pursuit_ghosts_are_claimed_by_role() {
    let (players, pursued, cops) = world();
    let cop = 4046;
    let report = client(&[cops, cop, pursued], 4, 0, 7);
    assert_eq!(
        claim(&players, &[cop], None, span(&report)),
        Some(Claim::Sighting { cop, pursued })
    );
    assert_eq!(claim(&players, &[], None, span(&report)), None);
    let other = client(&[cops, cop, 999], 4, 0, 7);
    assert_eq!(claim(&players, &[cop], None, span(&other)), None);
    let other_method = client(&[cops, cop, pursued], 4, 1, 7);
    assert_eq!(claim(&players, &[cop], None, span(&other_method)), None);
    // No pursuit: calls on unknown ghosts are not claimed.
    let visibility = client(&[2381, cop], 46, 2, 7);
    assert_eq!(claim(&players, &[cop], None, span(&visibility)), None);
    let live = wire::Live {
        ids: [(Ghost::Mode, 2381), (Ghost::IllegalActivity, 2373)].into(),
    };
    assert_eq!(
        claim(&players, &[cop], Some(&live), span(&visibility)),
        Some(Claim::Input(ClientInput::Visibility {
            method: 2,
            participant: cop
        }))
    );
    let root = client(&[2381, pursued], 0, 0, 7);
    assert_eq!(
        claim(&players, &[cop], Some(&live), span(&root)),
        Some(Claim::Input(ClientInput::ModeRoot { method: 0 }))
    );
    let smash = client(&[2373], 4, 0, 7);
    assert_eq!(
        claim(&players, &[cop], Some(&live), span(&smash)),
        Some(Claim::Input(ClientInput::IllegalActivity { selector: 4 }))
    );
    let unmodelled = client(&[2373], 9, 0, 7);
    assert_eq!(
        claim(&players, &[cop], Some(&live), span(&unmodelled)),
        Some(Claim::Dropped)
    );
}
