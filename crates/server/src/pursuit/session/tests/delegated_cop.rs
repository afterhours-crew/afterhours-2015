// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::traffic_content::population::tests::{cop_fixture, fill};
use nfs_world::{
    frame::{Movement, MovementRecord},
    replication::{
        Error,
        players::{Players, Request},
        vehicle::{chassis, movement::Sample},
    },
    vehicle_reports::Reports,
};

/// Submit movement to the delegated-car receiver. Only read the resulting
/// position after checking that the car's controller supplied a fresh sample.
fn reported(
    world: &mut Players,
    reports: &mut Reports,
    controller: (u8, u64),
    grants: &BTreeMap<u16, u64>,
    car: u16,
    revision: u32,
    position: [f32; 3],
) -> Result<[f32; 3], Error> {
    let physics = chassis::Motion {
        identity: f64::from(revision).to_bits(),
        revision,
        position,
        quaternion: [0., 0., 0., 1.],
        velocity: [0.; 3],
        angular_velocity: [0.; 3],
    }
    .encode([0.; 3], &chassis::Controls::new(4)?)?;
    let (header, data) = Sample {
        physics,
        flag: false,
    }
    .encode()?;
    let input = Movement {
        header: Some(header.span()),
        records: vec![MovementRecord {
            id: car,
            component: 0,
            data: data.span(),
        }],
    };
    let (conn, persona) = controller;
    let received =
        reports.receive_ai_with_accepted(world, conn, persona, &input, grants, revision.into())?;
    assert_eq!(received.accepted, [car]);
    Ok(world
        .ai_vehicle_physics(conn, persona, grants[&car])?
        .decode([0.; 3])?
        .position)
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).powi(2))
        .sum::<f32>()
        .sqrt()
}

#[test]
fn another_controllers_live_police_car_counts_until_it_leaves_the_chase() {
    let (mut local, mut world, content) = cop_fixture(1);
    let mut peer = local.clone();
    let other = world
        .create(
            2,
            200,
            Request {
                name: b"Peer".to_vec(),
                flag: false,
                slot: 0,
            },
        )
        .unwrap()
        .unwrap();
    world.join(2, 200, other.id).unwrap();
    let primary = fill(&mut local, &mut world, &content, 1, 100, 2);
    let remote = fill(&mut peer, &mut world, &content, 2, 200, 1)[0];
    let local_grants = local.delegated(&world, 1, 100);
    let peer_grants = peer.delegated(&world, 2, 200);
    let mut local_reports = Reports::default();
    let mut peer_reports = Reports::default();
    let (home, away) = (primary[0].participant, remote.participant);
    let pursued = world
        .player_participants()
        .find(|&p| world.owns_participant(1, 100, p))
        .unwrap();
    let (mut both, _) = start(
        pursued,
        home,
        range(4, 4),
        &[],
        Some(Activation::NoSurrender),
    );
    assert_eq!(both.pursuit().heat(), 4);
    both.join_cop(0., away).unwrap();

    // Two controllers in one shared world. The owner of a nearby police car
    // cannot send movement for another controller's car using its grant.
    let remote_pose = [3110.867, 103.047, 2074.492];
    assert_eq!(
        reported(
            &mut world,
            &mut local_reports,
            (1, 100),
            &peer_grants,
            remote.vehicle,
            10,
            remote_pose
        ),
        Err(Error::UnknownObject),
    );
    let near = reported(
        &mut world,
        &mut local_reports,
        (1, 100),
        &local_grants,
        primary[0].vehicle,
        500,
        [2971.711, 103.703, 1719.273],
    )
    .unwrap();
    let far = reported(
        &mut world,
        &mut peer_reports,
        (2, 200),
        &peer_grants,
        remote.vehicle,
        10,
        remote_pose,
    )
    .unwrap();
    let racer = [2967.938, 103.609, 1677.945];
    let mut distances =
        BTreeMap::from([(home, distance(near, racer)), (away, distance(far, racer))]);
    let mut absent = both.clone();
    let alone = BTreeMap::from([(home, distances[&home])]);
    assert_eq!(absent.chase_frame(1., &alone).unwrap().left, [away]);
    assert!(both.chase_frame(1., &distances).unwrap().left.is_empty());

    let arriving = primary[1].participant;
    assert!(absent.join_cop(2., arriving).unwrap().cop_join);
    assert!(!both.join_cop(2., arriving).unwrap().cop_join);
    distances.insert(arriving, 10.);
    assert!(both.chase_frame(2., &distances).unwrap().left.is_empty());
    let beyond = reported(
        &mut world,
        &mut peer_reports,
        (2, 200),
        &peer_grants,
        remote.vehicle,
        11,
        [3109.008, 103.125, 2069.656],
    )
    .unwrap();
    distances.insert(away, distance(beyond, [2996.977, 103.523, 1651.773]));
    assert!(both.chase_frame(3., &distances).unwrap().left.is_empty());
    assert_eq!(both.chase_frame(4., &distances).unwrap().left, [away]);
    assert!(absent.chase_frame(4., &distances).unwrap().left.is_empty());
}

#[test]
fn a_foreign_racers_first_sighting_and_speed_start_its_own_tracker() {
    use crate::pursuit::tracker::{Event, Tracker, WALK_SECONDS, World, tests::road};

    // Drag ep4. Input: the recorder's first sighting of the other driver,
    // with car speed in m/s from that driver's replicated chassis. The
    // constant speed is a controlled approximation of 62–64 m/s.
    let mut guest = Tracker::new(rules(), road());
    assert_eq!(guest.sighting(424.503, 33), [Event::PlbCreated]);
    let mut start = None;
    for walk in 1..=12 {
        let now = 424.503 + f64::from(walk) / 30.;
        let events = guest.drive(now, WALK_SECONDS, &World::on_road(63.47));
        if let Some(Event::Start { cop, reason, .. }) = events.first() {
            start = Some((walk, *cop, *reason));
            break;
        }
    }
    // The guest's first three walks cannot explain its published record
    // 97 ms after the recorder's sighting. The driver's own earlier
    // reports are unavailable.
    assert_eq!(start, Some((8, 33, Action::ExcessiveSpeeding)));

    let (mut original, _) =
        super::start(401, 8146, range(4, 4), &[], Some(Activation::NoSurrender));
    original.join_cop(0., 33).unwrap();
    // Independent chassis measurements relative to the original racer. At
    // the guest start and at the later sighting, neither cop is excess.
    for (time, a, b) in [(424.600, 24.5, 106.2), (435.643, 15.1, 346.5)] {
        let distances = BTreeMap::from([(8146, a), (33, b)]);
        assert!(
            original
                .chase_frame(time, &distances)
                .unwrap()
                .left
                .is_empty()
        );
    }
    assert!(!original.join_cop(435.643, 5354).unwrap().cop_join);
}
