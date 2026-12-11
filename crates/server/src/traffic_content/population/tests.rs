// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use nfs_content::traffic::{Persona, Segment, Spline};
use nfs_protocol::world::rpc::Serial;
use nfs_world::{
    content::{Message, Registration, Registrations, SubLevelNames},
    replication::sublevel,
};

pub(crate) fn fixture() -> (Population, Players, Content) {
    fixture_with(1)
}
pub(crate) fn fixture_with(connection: u8) -> (Population, Players, Content) {
    let (population, content) = population();
    let keys: Vec<_> = [
        "constructed/gameplay",
        &super::super::tests::definition().bundle,
    ]
    .iter()
    .map(|name| name_key(name.as_bytes()).unwrap())
    .collect();
    world_with(connection, population, content, &keys)
}

/// Place up to `cars` cars on the fixture's road at once, in a world that
/// holds the fixture's scenes (`constructed/gameplay` and the car's
/// bundle), as long as the traffic and AI limits admit them (`MAX_CARS`,
/// `ai::MAX_AI`). Returns the placed cars' ids.
pub(crate) fn fill(
    p: &mut Population,
    world: &mut Players,
    c: &Content,
    connection: u8,
    persona: u64,
    cars: usize,
) -> Vec<ai::Ids> {
    let mut placed = Vec::new();
    // Cops where the persona's car is the police bundle and the world has
    // the Cops sub-level (`cop_fixture`), as the pool would place them.
    let cop = c
        .vehicles
        .get(&c.personas[0].vehicle)
        .and_then(|d| name_key(d.bundle.as_bytes()).ok())
        == Some(p.police)
        && world.objects().scene(COPS_SCENE).is_some();
    while placed.len() < cars && p.cars.len() < MAX_CARS && world.ai_count() < ai::MAX_AI {
        let mut changes = Changes::default();
        let placement = Placement {
            spline: 0,
            persona: Some(0),
            born: 0,
            pose: vehicle::initialize::Pose {
                position: [placed.len() as f32 * 9., 0., 0.],
                basis: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                origin: [0.; 3],
            },
            cop,
            slot: None,
        };
        p.spawn(world, connection, persona, c, placement, None, &mut changes)
            .unwrap();
        placed.push(changes.spawned.unwrap());
    }
    p.owner = Some((connection, persona));
    placed
}

/// Put cop `cop`'s car at `at`, as the next advance would read it from
/// the car's physics (the pursuit world loop's distances).
pub(crate) fn place_cop(p: &mut Population, cop: u16, at: [f32; 3]) {
    let car = p
        .cars
        .values_mut()
        .find(|car| car.cop == Some(cop))
        .unwrap();
    car.anchor = at;
}

/// The key of [`racer_car`]: one the fixture's population never reaches.
const RACER_KEY: u64 = 1 << 20;
/// One plain AI car the population `p` does not own (a stand-in for a
/// roaming rival), spawned into `world` beside `p`'s cars at
/// `[0, 0, 50]`. Returns its key and ids.
pub(crate) fn racer_car(
    p: &Population,
    world: &mut Players,
    c: &Content,
    connection: u8,
    persona: u64,
) -> (u64, ai::Ids) {
    let mut other = p.clone();
    other.police = 0;
    other.next = RACER_KEY;
    let mut changes = Changes::default();
    let placement = Placement {
        spline: 0,
        persona: Some(0),
        born: 0,
        pose: vehicle::initialize::Pose {
            position: [0., 0., 50.],
            basis: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            origin: [0.; 3],
        },
        cop: false,
        slot: None,
    };
    other
        .spawn(world, connection, persona, c, placement, None, &mut changes)
        .unwrap();
    (RACER_KEY, changes.spawned.unwrap())
}

/// The fixture with its car's bundle as the police bundle and the Cops
/// sub-level and Gameplay scene the pursuit ghosts need (Cops selector 12
/// for the bind; four serializers on each for the ghosts' channels):
/// every car [`fill`] places is a cop.
pub(crate) fn cop_fixture(connection: u8) -> (Population, Players, Content) {
    let (mut p, mut world, c) = fixture_with(connection);
    p.police = name_key(super::super::tests::definition().bundle.as_bytes()).unwrap();
    add_cop_scenes(&mut world);
    (p, world, c)
}

/// Make `p`'s fixture car the police bundle's, as [`cop_fixture`] does, for
/// a population that already holds ordinary traffic: with the Cops
/// sub-level in the world ([`add_cop_scenes`]) every car [`fill`] places
/// from now on is a cop, and the cars placed before stay traffic.
pub(crate) fn make_police(p: &mut Population) {
    p.police = name_key(super::super::tests::definition().bundle.as_bytes()).unwrap();
}

/// A held cop departs as an advance makes it depart (`Population::depart`):
/// its police-list removal, its goals, actor and car go, its participant
/// stays as a departed slot until it is released.
pub(crate) fn depart_cop(
    p: &mut Population,
    world: &mut Players,
    connection: u8,
    persona: u64,
    cop: u16,
) -> Changes {
    let key = p.cop_key(cop).unwrap();
    let mut changes = Changes::default();
    p.depart(world, connection, persona, key, &mut changes)
        .unwrap();
    changes
}

/// Content key of the STARTUP sub-level, whose selector 1 holds the AI
/// participants' live state (`nfs_world::session`, `STARTUP_SCENE_KEY`).
const STARTUP_SCENE: u32 = 2_514_048_300;

/// The fixture's population on the installed game's AI state endpoints, in
/// a world that receives their sub-levels here: the live state on STARTUP
/// selector 1 and the reset volumes on Gameplay selector 46, the only two
/// calls a world session admits for a participant it has deleted
/// (`Host::leave_of_retired`; E994 run-02 rows 7203 and 7208), beside the
/// Cops sub-level of [`add_cop_scenes`]. The cars [`fill`] places are
/// traffic until [`make_police`].
pub(crate) fn official_population(world: &mut Players) -> (Population, Content) {
    let rpcs = |n: usize| {
        std::iter::once(sublevel::Kind::Noop)
            .chain(std::iter::repeat_n(sublevel::Kind::Rpc, n))
            .collect::<Vec<_>>()
    };
    let gameplay = crate::pursuit::wire::GAMEPLAY_SCENE;
    let mut startup = rpcs(1);
    startup.push(sublevel::Kind::RpcReferences);
    let profiles = [
        (
            COPS_SCENE,
            sublevel::Profile::new(false, &rpcs(13)).unwrap(),
        ),
        (gameplay, sublevel::Profile::new(false, &rpcs(47)).unwrap()),
        (
            STARTUP_SCENE,
            sublevel::Profile::new(false, &startup).unwrap(),
        ),
    ];
    let scenes = sublevel::Content::new(profiles.to_vec()).unwrap();
    let creations = profiles
        .iter()
        .enumerate()
        .map(|(i, (key, profile))| {
            sublevel::ordinary::creation(
                i as u16 + 3,
                *key,
                None,
                Serial::new(0).unwrap(),
                &sublevel::ordinary::unpopulated(profile).unwrap(),
                &scenes,
            )
            .unwrap()
        })
        .collect();
    world.create_scenes(&[3, 4, 5], creations, &scenes).unwrap();
    let (population, mut content) = population();
    content.managers.alive = ai::State {
        scene: STARTUP_SCENE,
        serializer: 2,
    };
    content.managers.reset_volumes = ai::State {
        scene: gameplay,
        serializer: 47,
    };
    (population, content)
}

/// Install the police and gameplay scenes in a world that already hosts traffic.
pub(crate) fn add_cop_scenes(world: &mut Players) {
    let profile = sublevel::Profile::new(
        false,
        &std::iter::once(sublevel::Kind::Noop)
            .chain(std::iter::repeat_n(sublevel::Kind::Rpc, 13))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let keys = [COPS_SCENE, crate::pursuit::wire::GAMEPLAY_SCENE];
    let scenes =
        sublevel::Content::new(keys.iter().map(|&k| (k, profile.clone())).collect()).unwrap();
    let creations = keys
        .iter()
        .enumerate()
        .map(|(i, &key)| {
            sublevel::ordinary::creation(
                i as u16 + 3,
                key,
                None,
                Serial::new(0).unwrap(),
                &sublevel::ordinary::unpopulated(&profile).unwrap(),
                &scenes,
            )
            .unwrap()
        })
        .collect();
    world.create_scenes(&[3, 4], creations, &scenes).unwrap();
}

/// Record another owner, as another session's advance would; that owner's
/// population refuses every other session's change (`UnknownObject`).
pub(crate) fn set_owner(p: &mut Population, connection: u8, persona: u64) {
    p.owner = Some((connection, persona));
}

/// The fixture's population and content alone.
pub(crate) fn population() -> (Population, Content) {
    let d = super::super::tests::definition();
    let names = ["constructed/gameplay", &d.bundle];
    let keys: Vec<_> = names
        .iter()
        .map(|name| name_key(name.as_bytes()).unwrap())
        .collect();
    let bindings = Bindings::from_messages(&[
        Message::Names(SubLevelNames {
            word: 0,
            entries: names
                .iter()
                .enumerate()
                .map(|(i, s)| (i as u16 + 1, s.as_bytes().to_vec()))
                .collect(),
        }),
        Message::Registrations(Registrations {
            header: 0,
            entries: (1..=2)
                .map(|i| Registration {
                    handle: i,
                    next: i,
                    region: 0,
                    word: u32::from(i + 3),
                    byte: 0,
                    flag: false,
                    enum3: 0,
                    word2: 0,
                    bit: false,
                    enum2: 0,
                    word3: 0,
                    text: vec![],
                })
                .collect(),
        }),
    ])
    .unwrap();
    let content = Content {
        managers: ai::Managers {
            alive: ai::State {
                scene: keys[0],
                serializer: 3,
            },
            reset_volumes: ai::State {
                scene: keys[0],
                serializer: 4,
            },
            scene: keys[0],
            actors: 1,
            participants: 2,
        },
        spline_class: 89,
        density: 1.,
        personas: vec![Persona {
            name: "Constructed traffic".into(),
            index: 0,
            vehicle: d.bundle.clone(),
            tags: vec![[3; 16]],
        }],
        vehicles: BTreeMap::from([(d.bundle.clone(), d)]),
        splines: vec![Spline {
            scene: keys[0],
            index: 0,
            catalog_count: 1,
            density: 1,
            tags: vec![[3; 16]],
            segments: vec![Segment {
                speed: 15.,
                points: (0..80).map(|i| [i as f32 * 15., 0., 0.]).collect(),
                curve: nfs_content::traffic::Curve::new(
                    [[0.; 3], [395., 0., 0.], [790., 0., 0.], [1185., 0., 0.]],
                    (1..80).map(|i| i as f32 / 79.).collect(),
                    (1..80).map(|i| i as f32 * 15.).collect(),
                )
                .unwrap(),
            }],
        }],
    };
    let population = Population::new(bindings, &content).unwrap();
    (population, content)
}

fn world_with(
    connection: u8,
    population: Population,
    content: Content,
    keys: &[u32],
) -> (Population, Players, Content) {
    let mut world = Players::default();
    let player = world
        .create(
            connection,
            100,
            nfs_world::replication::players::Request {
                name: b"Owner".to_vec(),
                flag: false,
                slot: 0,
            },
        )
        .unwrap()
        .unwrap();
    world.join(connection, 100, player.id).unwrap();
    let profiles = [
        sublevel::Profile::new(
            false,
            &[
                sublevel::Kind::Noop,
                sublevel::Kind::RpcPairs,
                sublevel::Kind::RpcReferences,
                sublevel::Kind::RpcReferences,
                sublevel::Kind::Rpc,
            ],
        )
        .unwrap(),
        sublevel::Profile::new(false, &[sublevel::Kind::Noop]).unwrap(),
    ];
    let scenes =
        sublevel::Content::new(keys.iter().copied().zip(profiles.iter().cloned()).collect())
            .unwrap();
    let creations = keys
        .iter()
        .zip(&profiles)
        .enumerate()
        .map(|(i, (&key, profile))| {
            sublevel::ordinary::creation(
                i as u16 + 1,
                key,
                None,
                Serial::new(0).unwrap(),
                &sublevel::ordinary::unpopulated(profile).unwrap(),
                &scenes,
            )
            .unwrap()
        })
        .collect();
    world.create_scenes(&[1, 2], creations, &scenes).unwrap();
    (population, world, content)
}

pub(crate) fn focus() -> Focus {
    Focus {
        id: 1,
        position: [600., 0., 0.],
        velocity: [0.; 3],
        forward: [1., 0., 0.],
    }
}
fn input(now: u64, focus: &[Focus]) -> Input<'_> {
    Input {
        now,
        focus,
        random: [0; 2],
    }
}
pub(crate) fn spawn(
    p: &mut Population,
    world: &mut Players,
    c: &Content,
    connection: u8,
) -> Changes {
    p.advance(world, connection, 100, c, input(0, &[focus()]))
        .unwrap();
    p.advance(world, connection, 100, c, input(1001, &[focus()]))
        .unwrap()
}

// Spec: TRF-POP-001 (partly: ordinary traffic spawns around a stationary player; its visible driving behavior is observed live)
#[test]
fn initial_delay_owned_creation_and_garage_retirement() {
    let (mut p, mut world, c) = fixture();
    let initial = world.objects().snapshot();
    for now in [0, 1000] {
        assert!(
            p.advance(&mut world, 1, 100, &c, input(now, &[focus()]))
                .unwrap()
                .spawned
                .is_none()
        );
    }
    let change = p
        .advance(&mut world, 1, 100, &c, input(1001, &[focus()]))
        .unwrap();
    let ids = change.spawned.unwrap();
    // Manager add, actor binding, Alive entry, then reset-volume tracking.
    assert_eq!(change.calls.len(), 4);
    assert!(matches!(
        change.calls[3],
        HostRpc::WorldActivation(nfs_world::world_activation::Notification {
            participant: Some(p),
            call: nfs_world::world_activation::Call::StreamedParticipant,
            ..
        }) if p == ids.participant
    ));
    // The actor is created holding control until the car's first report.
    assert!(change.records.iter().any(|r| r.id == ids.actor
        && matches!(&r.initial, Some(nfs_world::replication::Initial::Actor(a)) if a.flag_a && a.flag_b)));
    assert_eq!(change.records.len(), 6);
    assert_eq!(p.count(), 1);
    assert_eq!(p.cars[&1].born, 1001);
    assert!(matches!(
        p.advance(&mut world, 2, 100, &c, input(1002, &[])),
        Err(Error::UnknownObject)
    ));
    assert_eq!(world.ai_ids(1, 100, 1), Some(ids));
    let retired = p.advance(&mut world, 1, 100, &c, input(1002, &[])).unwrap();
    assert_eq!((retired.records.len(), retired.deleted.len()), (2, 4));
    assert_eq!(world.objects().snapshot(), initial);
    assert_eq!(p.road_counts[&0], 0);
    assert!(
        p.advance(&mut world, 1, 100, &c, input(1002, &[]))
            .unwrap()
            .deleted
            .is_empty()
    );
    assert!(matches!(
        p.advance(&mut world, 1, 100, &c, input(1001, &[])),
        Err(Error::Bound)
    ));
}

#[test]
fn late_failure_rolls_back_timers_persona_counts_ids_and_authority() {
    let (mut p, mut world, mut c) = fixture();
    p.advance(&mut world, 1, 100, &c, input(0, &[focus()]))
        .unwrap();
    let before = world.objects().snapshot();
    let timers = p.timers.clone();
    c.managers.actors = 0;
    assert!(
        p.advance(&mut world, 1, 100, &c, input(1001, &[focus()]))
            .is_err()
    );
    assert_eq!(world.objects().snapshot(), before);
    assert_eq!((p.next, p.clock, p.persona_cursor), (1, 0, 0));
    assert_eq!(p.timers, timers);
    assert!(p.cars.is_empty() && p.road_counts.is_empty());
    assert_eq!(p.authority, vehicle::authority::Registry::default());
    c.managers.actors = 1;
    assert!(
        p.advance(&mut world, 1, 100, &c, input(1001, &[focus()]))
            .unwrap()
            .spawned
            .is_some()
    );
}

#[test]
fn retirement_uses_total_age_and_motion_regions_not_an_outside_timer() {
    let (mut p, mut world, c) = fixture();
    let ids = spawn(&mut p, &mut world, &c, 1).spawned.unwrap();
    let anchor = p.cars[&1].anchor;
    let far = Focus {
        position: [anchor[0] - 500., 0., 0.],
        ..focus()
    };
    assert!(
        p.advance(&mut world, 1, 100, &c, input(3001, &[far]))
            .unwrap()
            .deleted
            .is_empty()
    );
    // Prediction protects a car 500m ahead of the actual player.
    let moving = Focus {
        velocity: [100., 0., 0.],
        ..far
    };
    for now in [3002, 90_000, 180_000] {
        assert!(
            !p.advance(&mut world, 1, 100, &c, input(now, &[moving]))
                .unwrap()
                .deleted
                .contains(&ids.vehicle)
        );
        assert_eq!(world.ai_ids(1, 100, 1), Some(ids));
    }
    // Stopping removes that protection immediately for an old car.
    let retired = p
        .advance(&mut world, 1, 100, &c, input(180_001, &[far]))
        .unwrap();
    assert!(retired.deleted.contains(&ids.vehicle));
    assert!(world.ai_ids(1, 100, 1).is_none());
}

#[test]
fn focus_identity_is_stable_and_invalid_updates_are_atomic() {
    let (mut p, mut world, c) = fixture();
    let other = Focus {
        id: 2,
        position: [5000., 0., 0.],
        ..focus()
    };
    p.advance(&mut world, 1, 100, &c, input(0, &[focus(), other]))
        .unwrap();
    p.advance(&mut world, 1, 100, &c, input(500, &[other, focus()]))
        .unwrap();
    assert_eq!(p.timers[&1].elapsed, 0.5);
    assert_eq!(p.timers[&2].elapsed, 0.5);
    let before = p.timers.clone();
    for bad in [
        vec![focus(), focus()],
        vec![Focus {
            velocity: [f32::INFINITY, 0., 0.],
            ..focus()
        }],
        vec![Focus {
            forward: [0.; 3],
            ..focus()
        }],
    ] {
        assert!(p.advance(&mut world, 1, 100, &c, input(600, &bad)).is_err());
        assert_eq!(p.timers, before);
        assert_eq!(p.clock, 500);
    }
    p.advance(&mut world, 1, 100, &c, input(1001, &[focus(), other]))
        .unwrap();
    assert_eq!(p.count(), 1);
    assert_eq!(p.timers[&2].elapsed, 1.001);
}

#[test]
fn road_goal_uses_its_own_scene_and_catalog_not_population_order() {
    let (p, mut world, mut content) = fixture();
    let vehicle_scene =
        name_key(content.vehicles.values().next().unwrap().bundle.as_bytes()).unwrap();
    content.splines[0].scene = vehicle_scene;
    content.splines[0].index = 3;
    content.splines[0].catalog_count = 7;
    let mut p = Population::new(p.bindings, &content).unwrap();
    let change = spawn(&mut p, &mut world, &content, 1);
    let record = change
        .records
        .iter()
        .find(|r| {
            matches!(
                r.initial,
                Some(nfs_world::replication::Initial::TrafficGoal(_))
            )
        })
        .unwrap();
    let Some(nfs_world::replication::Initial::TrafficGoal(goal)) = &record.initial else {
        panic!()
    };
    assert_eq!(
        goal.asset,
        Asset {
            bundle: 2,
            type_id: content.spline_class,
            local_index: 3
        }
    );
    assert_eq!(
        goal.catalog,
        Catalog::new(2, &[(content.spline_class, 7)]).unwrap()
    );
    let catalogs = traffic::Content::new(vec![goal.catalog.clone()]).unwrap();
    let wire = record.encode().unwrap();
    assert_eq!(
        Record::decode_traffic(wire.span(), None, Some(&catalogs))
            .unwrap()
            .record,
        *record
    );
}

#[test]
fn delegated_traffic_reports_are_isolated_retry_safe_and_retired() {
    use nfs_world::{
        frame::{Movement, MovementRecord},
        replication::vehicle::movement::Sample,
        vehicle_reports::Reports,
    };
    let (mut population, mut world, content) = fixture();
    let ids = spawn(&mut population, &mut world, &content, 1)
        .spawned
        .unwrap();
    let cars = population.delegated(&world, 1, 100);
    assert_eq!(cars, BTreeMap::from([(ids.vehicle, 1)]));
    assert!(population.delegated(&world, 2, 100).is_empty());
    assert!(world.owned_vehicles(1, 100).is_empty());
    assert!(world.vehicle_physics(1, 100, ids.vehicle).is_err());
    let mut reports = Reports::default();
    assert_eq!(
        world.ai_vehicle_physics(1, 100, 1).unwrap().controls.value3,
        0
    );
    for (index, now) in [(0, 0), (1, 50), (2, 100)] {
        let physics = vehicle::chassis::Motion {
            identity: (100. + index as f64 * 0.1).to_bits(),
            revision: 3000 + index * 3,
            position: [70. + index as f32, 1., 2.],
            quaternion: [0., 0., 0., 1.],
            velocity: [5., 0., 0.],
            angular_velocity: [0.; 3],
        }
        .encode([0.; 3], &vehicle::chassis::Controls::new(4).unwrap())
        .unwrap();
        let (header, body) = Sample {
            physics: physics.clone(),
            flag: false,
        }
        .encode()
        .unwrap();
        let movement = Movement {
            header: Some(header.span()),
            records: vec![MovementRecord {
                id: ids.vehicle,
                component: 0,
                data: body.span(),
            }],
        };
        let before = world.objects().snapshot();
        assert!(
            reports
                .receive_ai(&mut world, 2, 100, &movement, &cars, now)
                .is_err()
        );
        let wrong = BTreeMap::from([(ids.vehicle + 1, 1)]);
        assert!(
            reports
                .receive_ai(&mut world, 1, 100, &movement, &wrong, now)
                .is_err()
        );
        assert_eq!(world.objects().snapshot(), before);
        // The first report echoes the car and releases its held actor control;
        // later reports only echo the car.
        let first = reports
            .receive_ai(&mut world, 1, 100, &movement, &cars, now)
            .unwrap();
        assert_eq!(first.len(), [2, 0, 1][index as usize]);
        if let Some(record) = first.first() {
            assert_eq!(record.id, ids.vehicle);
        }
        if index == 0 {
            assert_eq!(first[1].id, ids.actor);
            assert!(matches!(
                first[1].update,
                nfs_world::replication::Update::Actor(nfs_world::replication::ActorUpdate {
                    flag_b: Some(false),
                    ..
                })
            ));
        }
        let accepted = world.ai_vehicle_physics(1, 100, 1).unwrap();
        assert_eq!(accepted, physics);
        assert_eq!(accepted.controls.value3, 4);
        assert!(
            reports
                .receive_ai(&mut world, 1, 100, &movement, &cars, now)
                .unwrap()
                .is_empty()
        );
        let mut invalid = movement.clone();
        invalid.records.push(invalid.records[0].clone());
        let before = world.objects().snapshot();
        assert!(
            reports
                .receive_ai(&mut world, 1, 100, &invalid, &cars, now)
                .is_err()
        );
        assert_eq!(world.objects().snapshot(), before);
    }
    let retained = world.ai_vehicle_physics(1, 100, 1).unwrap();
    let changes = population
        .advance(&mut world, 1, 100, &content, input(1501, &[focus()]))
        .unwrap();
    assert!(!changes.deleted.contains(&ids.vehicle));
    assert_eq!(world.ai_vehicle_physics(1, 100, 1).unwrap(), retained);
    assert_eq!(
        population.cars[&1].anchor,
        retained.decode([0.; 3]).unwrap().position
    );
    let removed = population
        .advance(&mut world, 1, 100, &content, input(1502, &[]))
        .unwrap();
    assert!(removed.deleted.contains(&ids.vehicle));
    assert!(population.delegated(&world, 1, 100).is_empty());
    let (header, body) = Sample {
        physics: retained,
        flag: false,
    }
    .encode()
    .unwrap();
    let movement = Movement {
        header: Some(header.span()),
        records: vec![MovementRecord {
            id: ids.vehicle,
            component: 0,
            data: body.span(),
        }],
    };
    assert!(
        reports
            .receive_ai(&mut world, 1, 100, &movement, &cars, 502)
            .is_err()
    );
    assert!(
        reports
            .receive_ai(&mut world, 1, 100, &movement, &BTreeMap::new(), 502)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn traffic_turned_off_spawns_nothing_and_more_traffic_still_spawns() {
    let (p, mut world, c) = fixture();
    let mut off = p.clone().with_traffic_percent(0);
    let mut more = p.with_traffic_percent(crate::ai_settings::MAX_TRAFFIC_PERCENT);
    let mut other = world.clone();
    for now in [0, 1001, 2002, 3003, 4004] {
        assert!(
            off.advance(&mut world, 1, 100, &c, input(now, &[focus()]))
                .unwrap()
                .spawned
                .is_none()
        );
    }
    assert_eq!((off.count(), world.ai_count()), (0, 0));
    more.advance(&mut other, 1, 100, &c, input(0, &[focus()]))
        .unwrap();
    assert!(
        more.advance(&mut other, 1, 100, &c, input(1001, &[focus()]))
            .unwrap()
            .spawned
            .is_some()
    );
}

#[test]
fn traffic_leaves_room_for_every_chosen_rival_car() {
    assert_eq!(MAX_CARS + crate::ai_settings::RIVAL_CAR_RESERVE, ai::MAX_AI);
    // One player's largest nearby target at 3x (30 cars) still fits.
    assert!(
        MAX_CARS >= crate::ai_settings::scale(10, crate::ai_settings::MAX_TRAFFIC_PERCENT) as usize
    );
}

// Spec: AI-LIM-001 (partly: live changes stop new traffic and restart spawning; emptying the driven road is observed live)
#[test]
fn an_amount_changed_while_running_applies_to_the_next_spawn_decision() {
    let (mut p, mut world, c) = fixture();
    let step = |p: &mut Population, world: &mut Players, now| {
        p.advance(world, 1, 100, &c, input(now, &[focus()]))
            .unwrap()
            .spawned
            .is_some()
    };
    assert!(!step(&mut p, &mut world, 0));
    // Off before the first spawn: nothing spawns however long it runs.
    p.set_traffic_percent(0);
    for now in [1001, 2002, 3003, 4004] {
        assert!(!step(&mut p, &mut world, now));
    }
    // Back on: the next due attempt spawns.
    p.set_traffic_percent(crate::ai_settings::MAX_TRAFFIC_PERCENT);
    assert!(step(&mut p, &mut world, 5005));
    assert_eq!(p.count(), 1);
    // Lowered again: the car already there is not removed by the change.
    p.set_traffic_percent(0);
    assert!(!step(&mut p, &mut world, 6000));
    assert_eq!(p.traffic_percent(), 0);
    assert_eq!(p.count(), 1);
}

/// A race Restart's world clearing (`retire_all`; official E994 row 7001:
/// the non-race vehicles deleted in the choice frame, 3.78 s before the
/// teleport). Unlike an advance with a focus, it retires a car that is
/// young and inside the retain range, with its Leave ahead of the deletion,
/// and restores the road counts; another owner changes nothing.
#[test]
fn retire_all_retires_young_retained_cars_at_once() {
    let (mut p, mut world, c) = fixture();
    let initial = world.objects().snapshot();
    let ids = spawn(&mut p, &mut world, &c, 1).spawned.unwrap();
    // The same car survives an advance with its focus: born 1 ms ago (a
    // second car may join it).
    assert!(
        p.advance(&mut world, 1, 100, &c, input(1002, &[focus()]))
            .unwrap()
            .deleted
            .is_empty()
    );
    let cars = p.count();
    assert!(cars >= 1);
    let before = world.objects().snapshot();
    assert!(matches!(
        p.retire_all(&mut world, 2, 100),
        Err(Error::UnknownObject)
    ));
    assert_eq!((world.objects().snapshot(), p.count()), (before, cars));
    let retired = p.retire_all(&mut world, 1, 100).unwrap();
    for ghost in [ids.participant, ids.actor, ids.vehicle] {
        assert!(retired.deleted.contains(&ghost), "{ghost}");
    }
    assert!(retired.leave.iter().any(|rpc| matches!(rpc,
        HostRpc::Participant(n) if n.participant == ids.participant)));
    assert_eq!(world.objects().snapshot(), initial);
    assert_eq!(retired.deleted.len(), 4 * cars);
    assert_eq!(p.count(), 0);
    assert!(p.road_counts.values().all(|&n| n == 0));
    assert_eq!(p.clock, 1002);
    assert!(world.ai_ids(1, 100, 1).is_none());
    assert!(p.retire_all(&mut world, 1, 100).unwrap().deleted.is_empty());
}

/// The pool's cop has the official cop signature (outlaw-drag row 40637,
/// cop 2257): the cop persona's name, words `[0, 1]` and mode 1, one
/// targetless LookForLawbreakersGoal instead of the road goal, and the
/// Cops sub-level's selector 12 method 0 `[Cops, cop]` among its binds;
/// method 1 at its removal, before the deletion. The traffic loop's own
/// police-bundle car is plain traffic, with its road goal and no Cops
/// bind, as the official traffic Crown Victorias (police-r8 trace 0;
/// police-r4 `cop-authority`). Without the Cops sub-level there is no cop.
// Spec: PUR-DSP-GONE-006 (partly: asserts the police-list remove call and the car's deletion; the orders, driver and participant are not asserted)
// Spec: PUR-DSP-PAT-006 (partly: the cop is a road stand-in, not a cop placed at a point)
// Spec: PUR-DSP-SLOT-015 (partly: the cop is a road stand-in (no slots set), not a cop placed at a slot)
#[test]
fn the_pool_places_the_cop_and_a_traffic_crown_victoria_stays_traffic() {
    use nfs_world::replication::{Initial, Update, target_goal::LookForLawbreakers};
    let (population, content) = population();
    let d = super::super::tests::definition();
    let mut keys: Vec<u32> = ["constructed/gameplay", &d.bundle]
        .iter()
        .map(|name| name_key(name.as_bytes()).unwrap())
        .collect();
    let (mut p, mut world, c) = world_with(1, population, content, &keys);
    p.police = keys[1];
    // Without the Cops sub-level: traffic, and no cop.
    let mut plain_p = p.clone();
    let plain = spawn(&mut plain_p, &mut world.clone(), &c, 1);
    assert!(
        plain
            .records
            .iter()
            .any(|r| matches!(r.initial, Some(Initial::TrafficGoal(_))))
    );
    assert!(plain_p.cops().is_empty());
    // With it.
    keys.push(COPS_SCENE);
    let profile = sublevel::Profile::new(
        false,
        &std::iter::once(sublevel::Kind::Noop)
            .chain(std::iter::repeat_n(sublevel::Kind::Rpc, 13))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let scenes = sublevel::Content::new(vec![(COPS_SCENE, profile.clone())]).unwrap();
    let creation = sublevel::ordinary::creation(
        3,
        COPS_SCENE,
        None,
        Serial::new(0).unwrap(),
        &sublevel::ordinary::unpopulated(&profile).unwrap(),
        &scenes,
    )
    .unwrap();
    world.create_scenes(&[3], vec![creation], &scenes).unwrap();
    let cops = world.objects().scene(COPS_SCENE).unwrap();
    let bind = |calls: &[HostRpc], method, participant| {
        calls.iter().any(|call| {
            matches!(call,
            HostRpc::GameMode(c) if c.target == cops && c.selector == COPS_BIND_SELECTOR
                && c.method == method && c.reference == Some(participant))
        })
    };
    // The first advance fills a pool slot (the traffic waits for its timer).
    let first = p
        .advance(&mut world, 1, 100, &c, input(0, &[focus()]))
        .unwrap();
    let ids = first.spawned.unwrap();
    assert_eq!(p.cops(), [ids.participant]);
    assert!(first.records.iter().any(|r| matches!(
        &r.update,
        Update::Actor(a) if a.word_pair == Some([COP_PERSONA_INDEX, 1]) && a.word_c == Some(1)
    )));
    assert!(first.records.iter().any(|r| matches!(
        r.initial,
        Some(Initial::LookForLawbreakersGoal(LookForLawbreakers {
            target: 0,
            flag: true,
            ..
        }))
    )));
    assert!(
        !first
            .records
            .iter()
            .any(|r| matches!(r.initial, Some(Initial::TrafficGoal(_))))
    );
    assert!(bind(&first.calls, 0, ids.participant));
    // The traffic's own Crown Victoria: traffic.
    let traffic = p
        .advance(&mut world, 1, 100, &c, input(1001, &[focus()]))
        .unwrap();
    let car = traffic.spawned.unwrap();
    assert_eq!(p.cops(), [ids.participant]);
    assert!(
        traffic
            .records
            .iter()
            .any(|r| matches!(r.initial, Some(Initial::TrafficGoal(_))))
    );
    assert!(!bind(&traffic.calls, 0, car.participant));
    // A despawned cop's leave call goes first, before its deletion.
    p.set_despawnable([ids.participant].into());
    let gone = p
        .advance(&mut world, 1, 100, &c, input(1002, &[focus()]))
        .unwrap();
    assert!(gone.deleted.contains(&ids.vehicle));
    assert!(bind(&gone.leave, 1, ids.participant));
    let retired = p.retire_all(&mut world, 1, 100).unwrap();
    assert!(p.cops().is_empty());
    assert!(retired.deleted.contains(&car.vehicle));
}

/// The cop pool without spawn slots (the CONSTRUCTED road stand-in): with
/// no pursuit and the traffic turned off, one cop is placed per advance up
/// to [`ROAD_STAND_IN_COPS`] and never beyond, each outside the human's
/// 400 m view; the traffic's distance retirement takes no cop, and a cop
/// outside the human's participant view is stowed (no car on the client),
/// not retired, and still counts.
#[test]
fn the_road_stand_in_cops_fill_outside_every_view_and_never_exceed_them() {
    let (mut p, mut world, c) = cop_fixture(1);
    p.set_traffic_percent(0);
    let mut counts = Vec::new();
    for now in (0..=1000).step_by(50) {
        p.advance(&mut world, 1, 100, &c, input(now, &[focus()]))
            .unwrap();
        counts.push(p.cops().len());
    }
    assert_eq!(&counts[..4], [1, 2, 3, 3]);
    assert!(
        counts.iter().all(|&n| n <= ROAD_STAND_IN_COPS),
        "{counts:?}"
    );
    assert_eq!(p.cops().len(), ROAD_STAND_IN_COPS);
    for (_, at, _) in p.cop_motions() {
        assert!(distance_squared(at, focus().position).sqrt() >= COP_VIEW_RADIUS);
    }
    // Far from every cop, long after their birth: no cop is retired; out
    // of the participant view (800 m) each is stowed and none is replaced.
    let far = Focus {
        position: [2600., 0., 0.],
        ..focus()
    };
    let stowed = p
        .advance(&mut world, 1, 100, &c, input(200_000, &[far]))
        .unwrap();
    assert!(!stowed.deleted.is_empty());
    assert!(p.cops().is_empty());
    assert_eq!(p.stowed.len(), ROAD_STAND_IN_COPS);
    p.advance(&mut world, 1, 100, &c, input(200_050, &[far]))
        .unwrap();
    assert_eq!(p.stowed.len(), ROAD_STAND_IN_COPS);
    assert!(p.cops().is_empty());
}

/// A cop leaves the pool only by the dispatch manager's despawn (S6) and
/// its slot is filled again. A cop a pursuit holds departs (drag ep4's
/// 4046, rows 77792-77796): its Cops release, goals, actor and car go, its
/// participant stays until it is no longer held, and the pool fills its
/// slot (before, police-r11 fix0, it kept its car and the pool placed a
/// fourth). A slot whose every candidate lies inside a human's view stays
/// empty.
// Spec: PUR-DSP-GONE-006 (partly: the removed cop is one a pursuit still lists: asserts the remove call, the driver's and car's deletion and the participant's deletion once nothing lists it; the orders are not asserted)
#[test]
fn a_despawned_cop_is_replaced_and_a_slot_with_no_candidate_stays_empty() {
    let (mut p, mut world, c) = cop_fixture(1);
    p.set_traffic_percent(0);
    for now in [0, 50, 100] {
        p.advance(&mut world, 1, 100, &c, input(now, &[focus()]))
            .unwrap();
    }
    let before = p.cops();
    assert_eq!(before.len(), ROAD_STAND_IN_COPS);
    let cops = world.objects().scene(COPS_SCENE).unwrap();
    let released = |calls: &[HostRpc], participant| {
        calls.iter().any(|call| {
            matches!(call,
            HostRpc::GameMode(c) if c.target == cops && c.selector == COPS_BIND_SELECTOR
                && c.method == 1 && c.reference == Some(participant))
        })
    };
    let key = p.cop_key(before[0]).unwrap();
    let ids = world.ai_ids(1, 100, key).unwrap();
    // Held: departs, its slot filled.
    p.set_despawnable([before[0]].into());
    p.hold_cops([before[0]].into());
    let held = p
        .advance(&mut world, 1, 100, &c, input(150, &[focus()]))
        .unwrap();
    assert!(released(&held.leave, before[0]));
    assert!(held.deleted.contains(&ids.vehicle));
    assert!(held.deleted.contains(&ids.actor));
    assert!(!held.deleted.contains(&ids.participant));
    assert!(world.objects().get(ids.participant).is_some());
    assert!(held.spawned.is_some());
    let filled = p.cops();
    assert_eq!(filled.len(), ROAD_STAND_IN_COPS);
    assert!(!filled.contains(&before[0]));
    assert_eq!(p.departed_cops(), [before[0]]);
    // Still held: the participant stays.
    let kept = p
        .advance(&mut world, 1, 100, &c, input(175, &[focus()]))
        .unwrap();
    assert!(!kept.deleted.contains(&ids.participant));
    // Released: the participant goes, with no second Cops release; the
    // pool is full, so nothing is placed.
    p.hold_cops(BTreeSet::new());
    p.set_despawnable(BTreeSet::new());
    let replaced = p
        .advance(&mut world, 1, 100, &c, input(200, &[focus()]))
        .unwrap();
    assert_eq!(replaced.deleted, [ids.participant]);
    assert!(!released(&replaced.leave, before[0]));
    assert!(world.objects().get(ids.participant).is_none());
    assert!(p.departed_cops().is_empty());
    assert!(replaced.spawned.is_none());
    let after = p.cops();
    assert_eq!(after.len(), ROAD_STAND_IN_COPS);
    assert!(!after.contains(&before[0]));
    // Two humans whose views cover every candidate near the first: the
    // freed slot stays empty.
    p.set_despawnable([after[0]].into());
    let near = Focus {
        id: 2,
        position: [200., 0., 0.],
        ..focus()
    };
    let views = [near, focus()];
    let empty = p
        .advance(&mut world, 1, 100, &c, input(250, &views))
        .unwrap();
    assert!(!empty.deleted.is_empty());
    assert!(empty.spawned.is_none());
    assert_eq!(p.cops().len(), ROAD_STAND_IN_COPS - 1);
}

/// Review police-r11-1: a pursuit that holds every cop while S6 marks
/// every cop despawnable never takes the cops bound to the Cops sub-level
/// (`s12 m0` less `m1`) or the live cop cars past [`ROAD_STAND_IN_COPS`] (police-r8
/// trace 0: in every capture the net binds never exceed the slot count).
/// Before (police-r11 fix0) each held despawnable cop kept its car and its
/// slot was refilled, so the bound cops grew by one per advance (1, 2, 3
/// ... 40 over 40 advances; run-fix0 drag ep4 had six with three slots).
#[test]
fn held_despawnable_cops_never_take_the_bound_cops_past_the_pool() {
    let (mut p, mut world, c) = cop_fixture(1);
    p.set_traffic_percent(0);
    let cops = world.objects().scene(COPS_SCENE).unwrap();
    let binds = |calls: &[HostRpc], method| {
        calls
            .iter()
            .filter(|call| {
                matches!(call,
                HostRpc::GameMode(c) if c.target == cops && c.selector == COPS_BIND_SELECTOR
                    && c.method == method)
            })
            .count() as i64
    };
    let mut held = BTreeSet::new();
    let mut bound = 0i64;
    let mut counts = Vec::new();
    for step in 0..40u64 {
        held.extend(p.cops());
        p.hold_cops(held.clone());
        p.set_despawnable(p.cops().into_iter().collect());
        let changes = p
            .advance(&mut world, 1, 100, &c, input(step * 50, &[focus()]))
            .unwrap();
        bound += binds(&changes.calls, 0) - binds(&changes.leave, 1);
        counts.push((bound, p.cops().len()));
    }
    assert!(
        counts
            .iter()
            .all(|&(bound, live)| bound <= ROAD_STAND_IN_COPS as i64 && live <= ROAD_STAND_IN_COPS),
        "{counts:?}"
    );
    // The pool still refills: one cop placed per advance after a departure.
    assert_eq!(counts.last().unwrap().1, 1);
}

/// Constructed spawn slots on the fixture's `constructed/gameplay` level
/// (the district stands for a `D?_Cops` sub-level): points 0 (inside the
/// focus's view), 1 (no AutoSpawn), 2 (RequiredHeat 3) and 3 (open), and
/// one patrol, local index 4 of 6, whose eight samples run from the focus
/// outward 100 m apart.
pub(crate) fn constructed_slots() -> Arc<CopSlots> {
    use nfs_content::pursuit::slots::{District, Patrol, Point, Sample};
    let basis = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let point = |x: f32, required_heat, auto_spawn| Point {
        persona: CopVehicle::Unspecified,
        position: [x, 0., 0.],
        basis,
        required_heat,
        auto_spawn,
    };
    Arc::new(CopSlots {
        districts: vec![District {
            name: "constructed/gameplay".into(),
            scene: name_key(b"constructed/gameplay").unwrap(),
            patrol_count: 6,
            points: vec![
                point(300., 0, true),
                point(1500., 0, false),
                point(1500., 3, true),
                point(1200., 0, true),
            ],
            patrols: vec![Patrol {
                persona: CopVehicle::Unspecified,
                local_index: 4,
                required_heat: 0,
                auto_spawn: true,
                samples: (0..8)
                    .map(|i| Sample {
                        position: [600. + 100. * i as f32, 0., 0.],
                        forward: [1., 0., 0.],
                    })
                    .collect(),
            }],
        }],
    })
}

fn free_slots(p: &Population) -> Vec<Slot> {
    p.pool.as_ref().unwrap().free.iter().copied().collect()
}

/// The placed cops: live on the client or stowed (module docs).
pub(crate) fn placed(p: &Population) -> usize {
    p.cops().len() + p.stowed.len()
}

// Spec: PUR-CAR-MODEL-005
// Spec: PUR-DSP-SLOT-003
#[test]
fn executes_pur_car_model_005() {
    crate::feature_steps::example(
        include_str!("../../../../../specs/police/dispatched-police-cars.feature"),
        "PUR-CAR-MODEL-005",
        &[
            "Given the open world's police districts are ready and the first driver is still in the garage",
            "When dispatch assigns officers to the available parking spots and routes",
            "Then the officers keep those posts while the driver is in the garage",
            "Then when the driver enters free roam near an occupied spot, the officer is already there",
        ],
        || {
            let (mut p, mut world, content) = cop_fixture(1);
            p.set_traffic_percent(0);
            p.set_cop_slots(constructed_slots());
            let mut first_posts = None;
            for (now, draw) in [(0, 0), (50, u32::MAX)] {
                let tick = Input {
                    random: [draw, 0],
                    ..input(now, &[])
                };
                let changes = p.advance(&mut world, 1, 100, &content, tick).unwrap();
                assert_eq!(placed(&p), 3);
                assert!(changes.records.is_empty() && changes.calls.is_empty());
                assert_eq!(world.ai_count(), 0);
                let posts: Vec<_> = p.stowed.iter().map(|s| (s.slot, s.pose.position)).collect();
                assert_eq!(first_posts.get_or_insert_with(|| posts.clone()), &posts);
            }

            let driver = Focus {
                position: [300., 0., 0.],
                ..focus()
            };
            let first = p
                .advance(&mut world, 1, 100, &content, input(100, &[driver]))
                .unwrap();
            let cop = first.spawned.unwrap().participant;
            assert!(
                p.cop_motions()
                    .iter()
                    .any(|&(id, position, _)| id == cop && position == [300., 0., 0.])
            );
            let leave = p
                .advance(&mut world, 1, 100, &content, input(150, &[]))
                .unwrap();
            assert!(!leave.deleted.is_empty());
            for now in [200, 250] {
                p.advance(&mut world, 1, 100, &content, input(now, &[]))
                    .unwrap();
                assert_eq!(placed(&p), 0);
            }
            p.advance(&mut world, 1, 100, &content, input(300, &[driver]))
                .unwrap();
            assert!(
                free_slots(&p).contains(&Slot::Point {
                    district: 0,
                    index: 0
                }),
                "on return dispatch must leave the parking spot inside the driver's view empty"
            );
        },
    );
}

#[test]
fn clearing_dispatch_before_the_first_view_waits_for_a_driver_to_return() {
    let (mut p, mut world, content) = cop_fixture(1);
    p.set_cop_slots(constructed_slots());
    p.advance(&mut world, 1, 100, &content, input(0, &[]))
        .unwrap();
    assert_eq!(placed(&p), 3);
    p.retire_all(&mut world, 1, 100).unwrap();
    for now in [50, 100] {
        p.advance(&mut world, 1, 100, &content, input(now, &[]))
            .unwrap();
        assert_eq!(placed(&p), 0);
    }
}

/// Police-r12 trace item 2 and police-r13: with spawn slots each advance
/// walks the whole free list and places a cop at every slot that passes,
/// a point (AutoSpawn, outside every view) with the LookForLawbreakersGoal
/// alone, a patrol at its first sample 400 m or more from every human from
/// its own random start, with its TrafficGoal `(level, 5373, local index)`
/// in a catalog of the district's patrols and a LookForLawbreakersGoal
/// `{0, true}`. A placed cop enters the client's world when the human's
/// participant view takes it, one per advance, nearest first. A
/// RequiredHeat slot waits for a pursuit of that heat within 500 m.
// Spec: PUR-DSP-PAT-003 (partly: the draw selects position 7 outside the view; the scan from position 2 past blocked positions to position 4 is not exercised)
// Spec: PUR-DSP-PAT-005 (partly: the route and look orders are asserted only when the drawn start makes the patrol cop the nearer of the two placed; run with one constructed district (route 4 of 6), not the four districts' counts)
// Spec: PUR-DSP-PAT-006 (partly: the look-for-lawbreakers order alone is asserted only when the point cop is the nearer of the two placed)
// Spec: PUR-DSP-SLOT-005 (partly: runs a point 300 m away (kept empty) and one 600 m away (filled); the 399.9 and 400.0 m rows are not run)
// Spec: PUR-DSP-SLOT-008
// Spec: PUR-DSP-SLOT-009 (partly: run with a slot that needs heat 3: heat 2 near, heat 3 at 501 m and at 499 m; no row with a heat above the needed one)
// Spec: PUR-DSP-SLOT-010
// Spec: PUR-DSP-SLOT-012 (partly: asserts the failing slots keep their order on the free list; the later fill is shown for a slot waiting for heat, not for one leaving a player's view)
// Spec: PUR-DSP-VIEW-001 (partly: asserts that a cop placed 900 m away has nothing on the client and that a placed cop enters when the view takes it; that the participant and driver are sent while the car is not is not asserted)
// Spec: PUR-DSP-VIEW-002 (partly: one cop 900 m away is not held; the 700, 799 and 800 m rows are not run)
#[test]
fn the_pool_places_its_cops_at_the_spawn_slots_with_the_patrol_route_goal() {
    use nfs_world::replication::{Initial, target_goal::LookForLawbreakers};
    let (mut p, mut world, c) = cop_fixture(1);
    p.set_traffic_percent(0);
    p.set_cop_slots(constructed_slots());
    let level = p.pool.as_ref().unwrap().levels[0].unwrap();
    let point = |index| Slot::Point { district: 0, index };
    let patrol = Slot::Patrol {
        district: 0,
        index: 0,
    };
    assert_eq!(
        free_slots(&p),
        [point(0), point(1), point(2), point(3), patrol]
    );
    let goals = |changes: &Changes| -> Vec<Initial> {
        changes
            .records
            .iter()
            .filter_map(|r| r.initial.clone())
            // The allocation serials are the world's own counter.
            .filter_map(|i| match i {
                Initial::TrafficGoal(mut g) => {
                    g.allocation_serial = 0;
                    Some(Initial::TrafficGoal(g))
                }
                Initial::LookForLawbreakersGoal(mut g) => {
                    g.allocation_serial = 0;
                    Some(Initial::LookForLawbreakersGoal(g))
                }
                _ => None,
            })
            .collect()
    };
    let look = Initial::LookForLawbreakersGoal(LookForLawbreakers {
        allocation_serial: 0,
        target: 0,
        flag: true,
    });
    let route = Initial::TrafficGoal(traffic::Initial {
        asset: Asset {
            bundle: level.id,
            type_id: PATROL_CLASS,
            local_index: 4,
        },
        catalog: Catalog::new(level.id, &[(PATROL_CLASS, 6)]).unwrap(),
        allocation_serial: 0,
        asset_mode: 2,
    });
    // The patrol's sample: from its drawn start, the first 400 m or more
    // from the focus (samples 600 + 100 i; the focus at 600).
    let start = draw(0, 4) as usize % 8;
    let sample = (0..8).map(|i| (start + i) % 8).find(|&i| i >= 4).unwrap();
    let patrol_x = 600. + 100. * sample as f32;
    // One advance places point 3 and the patrol (points 0-2 fail: view,
    // AutoSpawn, heat); the nearer enters the client's world.
    let first = p
        .advance(&mut world, 1, 100, &c, input(0, &[focus()]))
        .unwrap();
    assert_eq!(free_slots(&p), [point(0), point(1), point(2)]);
    assert_eq!(placed(&p), 2);
    let (near, far_x) = if patrol_x < 1200. {
        (vec![route.clone(), look.clone()], 1200.)
    } else {
        (vec![look.clone()], patrol_x)
    };
    assert_eq!(goals(&first), near);
    let second = p
        .advance(&mut world, 1, 100, &c, input(50, &[focus()]))
        .unwrap();
    assert!(second.spawned.is_some());
    let mut at: Vec<f32> = p.cop_motions().iter().map(|m| m.1[0]).collect();
    at.sort_by(f32::total_cmp);
    let mut expected = vec![1200., patrol_x];
    expected.sort_by(f32::total_cmp);
    assert_eq!(at, expected);
    assert!(at.contains(&far_x));
    assert!(p.stowed.is_empty());
    // No slot passes: nothing is placed.
    let none = p
        .advance(&mut world, 1, 100, &c, input(100, &[focus()]))
        .unwrap();
    assert!(none.spawned.is_none());
    assert_eq!(placed(&p), 2);
    // A heat-2 pursuit near point 2 does not open it; heat 3 does, and
    // only within 500 m (3D). Point 2 (900 m from the focus) is outside
    // the participant view (800 m): placed, it stays stowed.
    p.set_heats(vec![([1500., 0., 0.], 2)]);
    p.advance(&mut world, 1, 100, &c, input(150, &[focus()]))
        .unwrap();
    assert_eq!(placed(&p), 2);
    p.set_heats(vec![([1500., 0., 501.], 3)]);
    p.advance(&mut world, 1, 100, &c, input(200, &[focus()]))
        .unwrap();
    assert_eq!(placed(&p), 2);
    p.set_heats(vec![([1500., 0., 499.], 3)]);
    let open = p
        .advance(&mut world, 1, 100, &c, input(250, &[focus()]))
        .unwrap();
    assert!(open.spawned.is_none());
    assert_eq!(free_slots(&p), [point(0), point(1)]);
    assert_eq!(p.stowed.len(), 1);
    assert_eq!(p.stowed[0].slot, Some(point(2)));
}

// Executes: PUR-CAR-MODEL-002
// Spec: PUR-CAR-MODEL-002
#[test]
fn executes_pur_car_model_002() {
    crate::feature_steps::example(
        include_str!("../../../../../specs/police/dispatched-police-cars.feature"),
        "PUR-CAR-MODEL-002",
        &[
            "Given a police parking spot has no car assigned",
            "When the racer reaches the required heat and gives police enough room to park",
            "Then the spot stays empty while a nearby patrol enters the racer's view",
        ],
        || {
            let (mut population, mut world, traffic) = cop_fixture(1);
            let human = focus();
            let mut slots = constructed_slots();
            let point = &mut Arc::make_mut(&mut slots).districts[0].points[3];
            point.position = [
                human.position[0] + 450.,
                human.position[1],
                human.position[2],
            ];
            point.required_heat = 3;
            point.persona = CopVehicle::Unavailable;
            population.set_cop_slots(slots);
            population.set_traffic_percent(0);
            population.set_heats(vec![(human.position, 3)]);
            for now in [0, 50] {
                population
                    .advance(&mut world, 1, 100, &traffic, input(now, &[human]))
                    .unwrap();
            }
            assert_eq!(placed(&population), 1);
            assert!(free_slots(&population).contains(&Slot::Point {
                district: 0,
                index: 3
            }));
            assert_eq!(
                population.cars.values().next().unwrap().slot,
                Some(Slot::Patrol {
                    district: 0,
                    index: 0
                })
            );
        },
    );
}

/// D3 and D4 each have one parked slot whose district interface has no vehicle
/// provider. Both pass their heat, distance and AutoSpawn checks here.
#[test]
fn an_unconnected_parked_slot_stays_vacant_even_when_heat_and_distance_allow_it() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut assets = nfs_content::assets::AssetIndex::open(&dir, &Default::default()).unwrap();
    let installed = assets.cop_slots().unwrap();
    for district in &installed.districts[2..4] {
        let point = district.points.last().unwrap().clone();
        assert!(point.auto_spawn);
        let mut human = focus();
        human.position = point.position;
        human.position[0] += 450.;
        let mut district = district.clone();
        district.patrols.clear();
        district.points = vec![point.clone()];
        let (mut population, mut world, traffic) = cop_fixture(1);
        population.set_traffic_percent(0);
        population.set_cop_slots(Arc::new(CopSlots {
            districts: vec![district],
        }));
        population.set_heats(vec![(point.position, 10)]);
        for now in [0, 50] {
            let frame = population
                .advance(&mut world, 1, 100, &traffic, input(now, &[human]))
                .unwrap();
            assert!(frame.spawned.is_none());
        }
        assert_eq!(placed(&population), 0);
        assert_eq!(
            free_slots(&population),
            [Slot::Point {
                district: 0,
                index: 0
            }]
        );
    }
}

/// Police-r13 spawn trace: the spawn loop 0x144618160 has no count; one
/// update places a cop at every linked slot that passes (official world
/// start: drag 29, E1026 27 and MRO 25 cops created at 22.8-23.6 s). With
/// 63 linked slots, 30 of them at heat 0 (the D1-D4 census), one advance
/// places the 30 and keeps the 33 heat-gated ones on the list, and a
/// traffic spawn in the same advance does not hold any back. Before
/// (police-r12 fix1) a CONSTRUCTED pool of 3 was filled one cop per
/// advance.
// Spec: PUR-DSP-SLOT-003
// Spec: PUR-DSP-SLOT-010
#[test]
fn one_advance_places_every_open_slot() {
    use nfs_content::pursuit::slots::{District, Patrol, Point, Sample};
    let basis = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let point = |z: f32, required_heat| Point {
        persona: CopVehicle::Unspecified,
        position: [600., 0., z],
        basis,
        required_heat,
        auto_spawn: true,
    };
    let patrol = |z: f32, required_heat| Patrol {
        persona: CopVehicle::Unspecified,
        local_index: 0,
        required_heat,
        auto_spawn: true,
        samples: (0..8)
            .map(|i| Sample {
                position: [600. + 10. * i as f32, 0., z],
                forward: [1., 0., 0.],
            })
            .collect(),
    };
    // 16 points and 14 patrols at heat 0, 33 slots at heat 7-9, all 1 km
    // and more from the focus.
    let points = (0..16)
        .map(|i| point(1000. + 50. * i as f32, 0))
        .chain((0..20).map(|i| point(-1000. - 50. * i as f32, 7 + i % 3)))
        .collect();
    let patrols = (0..14)
        .map(|i| patrol(2000. + 50. * i as f32, 0))
        .chain((0..13).map(|i| patrol(-2000. - 50. * i as f32, 8 + i % 2)))
        .collect();
    let slots = Arc::new(CopSlots {
        districts: vec![District {
            name: "constructed/gameplay".into(),
            scene: name_key(b"constructed/gameplay").unwrap(),
            patrol_count: 27,
            points,
            patrols,
        }],
    });
    let (mut p, mut world, c) = cop_fixture(1);
    // No cop before the slots (no road stand-in): the police bundle unset.
    let police = std::mem::replace(&mut p.police, 0);
    p.advance(&mut world, 1, 100, &c, input(0, &[focus()]))
        .unwrap();
    assert_eq!(p.count(), 0);
    p.police = police;
    p.set_cop_slots(slots);
    assert_eq!(free_slots(&p).len(), 63);
    let changes = p
        .advance(&mut world, 1, 100, &c, input(1001, &[focus()]))
        .unwrap();
    assert!(changes.spawned.is_some(), "the traffic's spawn");
    assert_eq!(p.count(), 1);
    assert!(p.cops().is_empty());
    assert_eq!(placed(&p), 30);
    let free = free_slots(&p);
    assert_eq!(free.len(), 33);
    let pool = p.pool.as_ref().unwrap();
    for slot in free {
        let heat = match slot {
            Slot::Point { district, index } => {
                pool.slots.districts[district].points[index].required_heat
            }
            Slot::Patrol { district, index } => {
                pool.slots.districts[district].patrols[index].required_heat
            }
            Slot::Instance { .. } => panic!("an instance entry on the D?_Cops list"),
        };
        assert!(heat >= 7, "{slot:?}");
    }
}

/// Police-r13 spawn trace: a point's view test is 2D (0x144607d20 reads x
/// and z only), as the patrols' (0x14461829a-0x1446182b9): a point 300 m
/// from the human horizontally and 300 m above it (424 m in 3D) stays
/// empty, one 401 m away horizontally is placed; a patrol whose every
/// sample lies inside a view stays on the free list. Before (police-r12)
/// the point was measured in 3D and placed.
// Spec: PUR-DSP-PAT-004
// Spec: PUR-DSP-SLOT-005 (partly: runs 401 m (filled) and 300 m (kept empty); the 399.9 and 400.0 m rows are not run)
// Spec: PUR-DSP-SLOT-006
// Spec: PUR-DSP-SLOT-013 (partly: asserts the car's position is the point's position for a constructed point, not D1 point 3)
#[test]
fn the_view_test_is_horizontal_and_a_patrol_inside_every_view_stays() {
    use nfs_content::pursuit::slots::{District, Patrol, Point, Sample};
    let basis = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let point = |position| Point {
        persona: CopVehicle::Unspecified,
        position,
        basis,
        required_heat: 0,
        auto_spawn: true,
    };
    let slots = Arc::new(CopSlots {
        districts: vec![District {
            name: "constructed/gameplay".into(),
            scene: name_key(b"constructed/gameplay").unwrap(),
            patrol_count: 1,
            points: vec![point([600., 300., 300.]), point([600., 0., 401.])],
            patrols: vec![Patrol {
                persona: CopVehicle::Unspecified,
                local_index: 0,
                required_heat: 0,
                auto_spawn: true,
                samples: (0..8)
                    .map(|i| Sample {
                        position: [600. + 40. * i as f32, 50., 100.],
                        forward: [1., 0., 0.],
                    })
                    .collect(),
            }],
        }],
    });
    let (mut p, mut world, c) = cop_fixture(1);
    p.set_traffic_percent(0);
    p.set_cop_slots(slots);
    for now in [0, 50, 100] {
        p.advance(&mut world, 1, 100, &c, input(now, &[focus()]))
            .unwrap();
    }
    assert_eq!(
        free_slots(&p),
        [
            Slot::Point {
                district: 0,
                index: 0
            },
            Slot::Patrol {
                district: 0,
                index: 0
            }
        ]
    );
    let at: Vec<[f32; 3]> = p.cop_motions().iter().map(|m| m.1).collect();
    assert_eq!(at, [[600., 0., 401.]]);
}

/// Police-r13 scoping (module docs): the client never holds more AI cars
/// than the official participant view sends it, 12 participants with the
/// human's own, so 11 AI cars for one human (FITTED: at most 11 AI cars
/// in drag, E1026 and MRO), whatever the cops placed and the traffic
/// amount. 30 cops at slots 400-790 m from the human and three times the
/// traffic: the live cars stay at 11 or fewer, the cops outside the view
/// are stowed, and a cop the view takes enters. Before (police-r12) every
/// placed cop and traffic car stayed on the client, up to the client's
/// fixed AI pool (memory note ai-amounts-client-car-limit: about 45-50).
// Spec: PUR-DSP-VIEW-003 (partly: asserts at most 11 computer-driven cars on one player's client, counting only the host's own cars; that the 12 lowest scores are the ones held is not asserted)
#[test]
fn the_live_ai_cars_never_exceed_the_participant_view() {
    use nfs_content::pursuit::slots::{District, Point};
    let basis = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let points = (0..30)
        .map(|i| {
            let angle = i as f32 * std::f32::consts::TAU / 30.;
            let r = 410. + 12. * i as f32;
            Point {
                persona: CopVehicle::Unspecified,
                position: [600. + r * angle.cos(), 0., r * angle.sin()],
                basis,
                required_heat: 0,
                auto_spawn: true,
            }
        })
        .collect();
    let slots = Arc::new(CopSlots {
        districts: vec![District {
            name: "constructed/gameplay".into(),
            scene: name_key(b"constructed/gameplay").unwrap(),
            patrol_count: 0,
            points,
            patrols: vec![],
        }],
    });
    let (mut p, mut world, c) = cop_fixture(1);
    p.set_traffic_percent(300);
    p.set_cop_slots(slots);
    let mut most = 0;
    for now in (0..=120_000).step_by(50) {
        p.advance(&mut world, 1, 100, &c, input(now, &[focus()]))
            .unwrap();
        assert!(
            world.ai_count() < VIEW_PARTICIPANTS,
            "{} AI cars at {now}",
            world.ai_count()
        );
        most = most.max(world.ai_count());
    }
    assert_eq!(most, VIEW_PARTICIPANTS - 1);
    assert_eq!(placed(&p), 30);
    assert!(!p.stowed.is_empty());
    assert!(!p.cops().is_empty());
}

/// Police-r13 review: this host ghosts every car to every client, so the
/// union of several humans' views is what each client holds; it stays at
/// [`CLIENT_VIEW_CARS`] AI cars (module docs, CONSTRUCTED cap), and each
/// human keeps a share of it. Two humans 5 km apart, 30 cop slots 410-760 m
/// around each and three times the traffic. Before (police-r13 integ) the
/// union took every human's 11, 22 AI cars here, and more with each human.
#[test]
fn several_humans_share_the_clients_view_cap() {
    use nfs_content::pursuit::slots::{District, Point};
    let basis = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let far = [600., 0., 5000.];
    let points = [[600., 0., 0.], far]
        .into_iter()
        .flat_map(|centre| {
            (0..30).map(move |i| {
                let angle = i as f32 * std::f32::consts::TAU / 30.;
                let r = 410. + 12. * i as f32;
                Point {
                    persona: CopVehicle::Unspecified,
                    position: [centre[0] + r * angle.cos(), 0., centre[2] + r * angle.sin()],
                    basis,
                    required_heat: 0,
                    auto_spawn: true,
                }
            })
        })
        .collect();
    let slots = Arc::new(CopSlots {
        districts: vec![District {
            name: "constructed/gameplay".into(),
            scene: name_key(b"constructed/gameplay").unwrap(),
            patrol_count: 0,
            points,
            patrols: vec![],
        }],
    });
    let (mut p, mut world, c) = cop_fixture(1);
    p.set_traffic_percent(300);
    p.set_cop_slots(slots);
    let humans = [
        focus(),
        Focus {
            id: 2,
            position: far,
            ..focus()
        },
    ];
    let mut most = 0;
    for now in (0..=120_000).step_by(50) {
        p.advance(&mut world, 1, 100, &c, input(now, &humans))
            .unwrap();
        assert!(
            world.ai_count() <= CLIENT_VIEW_CARS,
            "{} AI cars at {now}",
            world.ai_count()
        );
        most = most.max(world.ai_count());
    }
    assert_eq!(most, CLIENT_VIEW_CARS);
    for h in &humans {
        let near = p
            .cars
            .values()
            .filter(|car| distance_squared(car.anchor, h.position).sqrt() < VIEW_MAX_DISTANCE)
            .count();
        assert!(near >= 4, "{near} cars near {:?}", h.position);
    }
}

/// Police-r13 review: a held cop takes its first place only in the view of
/// a human within [`VIEW_MAX_DISTANCE`]; a human 5 km away keeps its own
/// places (before, the held cop scored minus infinity in every human's
/// view whatever its distance). The cop still counts against the client
/// cap, as every client holds its car.
// Spec: PUR-DSP-VIEW-002 (partly: one cop 5,000 m from a player is not held by that player's view; the 700, 799 and 800 m rows are not run)
#[test]
fn a_held_cop_takes_no_place_in_a_far_humans_view() {
    let (mut p, mut world, c) = cop_fixture(1);
    fill(&mut p, &mut world, &c, 1, 100, 1);
    let cop = p.cops()[0];
    place_cop(&mut p, cop, [600., 0., 0.]);
    p.hold_cops([cop].into());
    let key = p.cop_key(cop).unwrap();
    let far = Focus {
        id: 2,
        position: [600., 0., 5000.],
        ..focus()
    };
    let humans = [focus(), far];
    assert!(!p.view_of(&humans, far.position).contains(&Member::Car(key)));
    assert_eq!(p.view_of(&humans, humans[0].position)[0], Member::Car(key));
    assert!(p.view(&humans).contains(&Member::Car(key)));
}

/// Police-r12 trace item 2, police-r13 (TRACED 0x144618c79-0x144618cbf):
/// a gone cop's slot goes to the end of the free list (the despawn pushes
/// it back), not back to its first place; with a human covering it nothing
/// refills it.
// Spec: PUR-DSP-GONE-007
// Spec: PUR-DSP-SLOT-007 (partly: a second player 100 m from the freed point keeps it empty while the first is 600 m away; shown for one update only)
#[test]
fn a_gone_cops_slot_goes_to_the_end_of_the_free_list() {
    let (mut p, mut world, c) = cop_fixture(1);
    p.set_traffic_percent(0);
    p.set_cop_slots(constructed_slots());
    for now in [0, 50, 100] {
        p.advance(&mut world, 1, 100, &c, input(now, &[focus()]))
            .unwrap();
    }
    let point = |index| Slot::Point { district: 0, index };
    assert_eq!(free_slots(&p), [point(0), point(1), point(2)]);
    let cop_at = |p: &Population, x: f32| {
        p.cop_motions()
            .iter()
            .find(|m| m.1 == [x, 0., 0.])
            .map(|m| m.0)
            .unwrap()
    };
    let watcher = Focus {
        id: 2,
        position: [1300., 0., 0.],
        ..focus()
    };
    let views = [focus(), watcher];
    p.set_despawnable([cop_at(&p, 1200.)].into());
    let gone = p
        .advance(&mut world, 1, 100, &c, input(150, &views))
        .unwrap();
    assert!(!gone.deleted.is_empty() && gone.spawned.is_none());
    assert_eq!(free_slots(&p), [point(0), point(1), point(2), point(3)]);
}

// Executes: PUR-CAR-MODEL-004
// Spec: PUR-CAR-MODEL-004
// Spec: PUR-DSP-GONE-008
#[test]
fn executes_pur_car_model_004() {
    crate::feature_steps::example(
        include_str!("../../../../../specs/police/dispatched-police-cars.feature"),
        "PUR-CAR-MODEL-004",
        &[
            "Given the racer has a parked patrol in view from a distance",
            "When the officer leaves and the parking spot remains clear",
            "Then the departing patrol car disappears from the racer's view",
            "Then a different officer appears in a new car at the same spot afterward",
        ],
        || {
            let (mut population, mut world, traffic) = cop_fixture(1);
            let mut slots = constructed_slots();
            let district = &mut Arc::make_mut(&mut slots).districts[0];
            district.patrols.clear();
            district.points = vec![district.points[3].clone()];
            let parking_position = district.points[0].position;
            population.set_cop_slots(slots);
            population.set_traffic_percent(0);
            let first = population
                .advance(&mut world, 1, 100, &traffic, input(0, &[focus()]))
                .unwrap()
                .spawned
                .unwrap();
            let [(officer, position, _)] = population.cop_motions()[..] else {
                panic!("expected one officer in the district");
            };
            assert_eq!(officer, first.participant);
            assert_eq!(position, parking_position);
            population.set_despawnable([officer].into());
            let departure = population
                .advance(&mut world, 1, 100, &traffic, input(50, &[focus()]))
                .unwrap();
            assert!(departure.deleted.contains(&officer));
            assert!(departure.deleted.contains(&first.vehicle));
            assert!(departure.spawned.is_none());
            assert_eq!(placed(&population), 0);

            let replacement = population
                .advance(&mut world, 1, 100, &traffic, input(100, &[focus()]))
                .unwrap();
            let next_car = replacement.spawned.unwrap();
            let [(new_officer, position, _)] = population.cop_motions()[..] else {
                panic!("expected one replacement officer");
            };
            assert_ne!(new_officer, officer);
            assert_eq!(new_officer, next_car.participant);
            assert_ne!(first.vehicle, next_car.vehicle);
            assert_eq!(position, parking_position);
        },
    );
}

/// Lane-tt020b (TRACED 0x14460dc60 -> 0x1446056e0, spawn loop 0x144618160;
/// research note §11.50): an event instance's own dispatch manager holds
/// its patrols on a free list of its own. A patrol with AutoSpawn false
/// (TT020's three) is never placed by itself; a patrol request forces its
/// entry, and the next advance places its cop at the patrol's first sample
/// (EnableRandomPatrolPositions off), inside the human's 400 m view, with
/// the patrol's route goal `(instance scene, 5373, local index)` in a
/// catalog of the scene's registered patrols, a LookForLawbreakersGoal `{0,
/// true}` and no Cops sub-level bind (official TT020 cop 6866: participant
/// with `TrafficGoal(68, 5373, 2)` count 3 at 2,937.585, 0.163 s after the
/// request `s6` at 2,937.422, spawned at #53's start (1653.2, 281.2,
/// -2698.8), and never bound on Cops 233). A request on an entry whose cop
/// lives forces nothing, and the entry returns when the cop goes.
// Spec: PUR-EVT-COP-001 (partly: checks one idle advance for one constructed patrol; the three installed patrols are not exercised)
// Spec: PUR-EVT-COP-002 (partly: one constructed patrol at a constructed first sample; the three official start positions and the other two patrols staying empty are not asserted)
// Spec: PUR-EVT-COP-003
// Spec: PUR-EVT-COP-004
// Spec: PUR-EVT-COP-006
// Spec: PUR-EVT-COP-007
#[test]
fn a_patrol_request_places_the_instance_patrols_cop_at_its_start_without_a_cops_bind() {
    use nfs_content::pursuit::{
        HeatRange,
        instance::{EventInstance, InstancePatrol},
        slots::{Patrol, Sample},
    };
    use nfs_world::replication::{Initial, target_goal::LookForLawbreakers};
    let (mut p, mut world, c) = cop_fixture(1);
    p.set_traffic_percent(0);
    p.set_cop_slots(Arc::new(CopSlots::default()));
    let scene = name_key(b"constructed/gameplay").unwrap();
    let instance = Arc::new(EventInstance {
        range: HeatRange::new(5, 7),
        patrols: vec![InstancePatrol {
            asset: "constructed/layer".into(),
            object: 53,
            serializer: 7,
            patrol: Patrol {
                persona: CopVehicle::Unspecified,
                local_index: 2,
                required_heat: 0,
                auto_spawn: false,
                samples: (0..8)
                    .map(|i| Sample {
                        position: [300. + 100. * i as f32, 0., 0.],
                        forward: [1., 0., 0.],
                    })
                    .collect(),
            },
        }],
        random_positions: false,
        patrol_count: 3,
    });
    p.set_instance(Some((42, scene, instance.clone())));
    let level = p.instance.as_ref().unwrap().level.unwrap();
    // AutoSpawn false: nothing is placed without a request.
    let idle = p
        .advance(&mut world, 1, 100, &c, input(0, &[focus()]))
        .unwrap();
    assert!(idle.spawned.is_none());
    assert_eq!(placed(&p), 0);
    // Another serializer or scene names no instance patrol.
    assert!(!p.force_patrol(42, scene, 8));
    assert!(!p.force_patrol(42, scene + 1, 7));
    assert!(p.force_patrol(42, scene, 7));
    let forced = p
        .advance(&mut world, 1, 100, &c, input(50, &[focus()]))
        .unwrap();
    assert!(forced.spawned.is_some());
    let at: Vec<[f32; 3]> = p.cop_motions().iter().map(|m| m.1).collect();
    assert_eq!(at, [[300., 0., 0.]]);
    let goals: Vec<Initial> = forced
        .records
        .iter()
        .filter_map(|r| r.initial.clone())
        .filter_map(|i| match i {
            Initial::TrafficGoal(mut g) => {
                g.allocation_serial = 0;
                Some(Initial::TrafficGoal(g))
            }
            Initial::LookForLawbreakersGoal(mut g) => {
                g.allocation_serial = 0;
                Some(Initial::LookForLawbreakersGoal(g))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        goals,
        [
            Initial::TrafficGoal(traffic::Initial {
                asset: Asset {
                    bundle: level.id,
                    type_id: PATROL_CLASS,
                    local_index: 2,
                },
                catalog: Catalog::new(level.id, &[(PATROL_CLASS, 3)]).unwrap(),
                allocation_serial: 0,
                asset_mode: 2,
            }),
            Initial::LookForLawbreakersGoal(LookForLawbreakers {
                allocation_serial: 0,
                target: 0,
                flag: true,
            }),
        ]
    );
    assert!(
        !forced
            .calls
            .iter()
            .any(|call| matches!(call, HostRpc::GameMode(_))),
        "an instance patrol cop is not bound on the Cops sub-level"
    );
    // Its cop lives: a second request forces nothing.
    assert!(!p.force_patrol(42, scene, 7));
    // The same instance keeps its list; the cop's despawn returns the entry.
    p.set_instance(Some((42, scene, instance)));
    let cop = p.cops()[0];
    p.set_despawnable([cop].into());
    let gone = p
        .advance(&mut world, 1, 100, &c, input(100, &[focus()]))
        .unwrap();
    assert!(
        !gone
            .leave
            .iter()
            .any(|call| matches!(call, HostRpc::GameMode(_))),
        "no Cops release for an instance patrol cop"
    );
    assert!(p.cops().is_empty());
    assert!(p.force_patrol(42, scene, 7));
}

#[test]
fn departed_event_patrols_never_fill_or_free_the_next_events_slots() {
    use nfs_content::pursuit::{
        instance::{EventInstance, InstancePatrol},
        slots::{Patrol, Sample},
    };
    let (mut population, mut world, traffic) = cop_fixture(1);
    population.set_traffic_percent(0);
    population.set_cop_slots(Arc::new(CopSlots::default()));
    let scene = name_key(b"constructed/gameplay").unwrap();
    let config = Arc::new(EventInstance {
        range: None,
        patrols: [600., 620., 2400.]
            .into_iter()
            .enumerate()
            .map(|(index, x)| InstancePatrol {
                asset: "constructed/layer".into(),
                object: index,
                serializer: 7 + index,
                patrol: Patrol {
                    persona: CopVehicle::Unspecified,
                    local_index: index as u16,
                    required_heat: 0,
                    auto_spawn: false,
                    samples: vec![Sample {
                        position: [x, 0., 0.],
                        forward: [1., 0., 0.],
                    }],
                },
            })
            .collect(),
        random_positions: false,
        patrol_count: 3,
    });
    let head = focus();
    let advance = |population: &mut Population, world: &mut Players, now, driver| {
        population
            .advance(world, 1, 100, &traffic, input(now, &[driver]))
            .unwrap()
    };
    population.set_instance(Some((42, scene, config.clone())));
    for serializer in 7..=9 {
        assert!(population.force_patrol(42, scene, serializer));
    }
    let old = advance(&mut population, &mut world, 0, head)
        .spawned
        .unwrap();
    let other = advance(&mut population, &mut world, 50, head)
        .spawned
        .unwrap();
    assert_eq!(population.stowed.len(), 1);
    // A restart can replace the game mode before the next dispatch update.
    // The event and scene data are identical; only its world object changes.
    population.set_instance(Some((43, scene, config)));
    assert!(
        population.stowed.is_empty(),
        "the old manager lost its unseen patrol"
    );
    assert_eq!(population.cops(), [old.participant, other.participant]);
    assert!(!population.force_patrol(42, scene, 7));
    assert!(population.force_patrol(43, scene, 7));
    let current = advance(&mut population, &mut world, 100, head)
        .spawned
        .unwrap();
    population.set_despawnable([old.participant].into());
    let retired = advance(&mut population, &mut world, 150, head);
    assert!(retired.deleted.contains(&old.vehicle));
    assert!(
        !population.force_patrol(43, scene, 7),
        "the new officer still owns this patrol"
    );
    // While the new officer is held in its pursuit, the remaining old officer
    // leaves view. It must not be stored for re-entry into the new event.
    population.hold_cops([current.participant].into());
    let far = Focus {
        position: [3000., 0., 0.],
        ..head
    };
    let out = advance(&mut population, &mut world, 200, far);
    assert!(out.deleted.contains(&other.vehicle));
    assert!(population.stowed.is_empty());
    assert!(
        advance(&mut population, &mut world, 250, head)
            .spawned
            .is_none()
    );
    assert_eq!(population.cops(), [current.participant]);
    assert!(population.force_patrol(43, scene, 9));
    advance(&mut population, &mut world, 300, head);
    assert_eq!(population.stowed.len(), 1);
    population.set_instance(None);
    assert!(population.stowed.is_empty());
}

/// Lane-tt020b: the instance manager runs the spawn loop over its own
/// list, so an AutoSpawn instance patrol is placed as a `D?_Cops`
/// patrol is: from its start sample (random positions off: sample 0), the
/// first sample 400 m or more from every human in 2D, and not while
/// every sample is inside the view.
/// (The instance patrols read so far have none: TT020's 3, sprint 016's 7
/// and 024's 19 are all AutoSpawn false; the rule is the loop's.)
#[test]
fn an_auto_spawn_instance_patrol_takes_its_first_sample_outside_every_view() {
    use nfs_content::pursuit::{
        instance::{EventInstance, InstancePatrol},
        slots::{Patrol, Sample},
    };
    let (mut p, mut world, c) = cop_fixture(1);
    p.set_traffic_percent(0);
    p.set_cop_slots(Arc::new(CopSlots::default()));
    let scene = name_key(b"constructed/gameplay").unwrap();
    let patrol = |x0: f32| InstancePatrol {
        asset: "constructed/layer".into(),
        object: 1,
        serializer: 3,
        patrol: Patrol {
            persona: CopVehicle::Unspecified,
            local_index: 0,
            required_heat: 0,
            auto_spawn: true,
            samples: (0..8)
                .map(|i| Sample {
                    position: [x0 + 100. * i as f32, 0., 0.],
                    forward: [1., 0., 0.],
                })
                .collect(),
        },
    };
    let instance = |mode, x0| {
        Some((
            mode,
            scene,
            Arc::new(EventInstance {
                range: None,
                patrols: vec![patrol(x0)],
                random_positions: false,
                patrol_count: 1,
            }),
        ))
    };
    // Every sample within 400 m of the focus (x 600): nothing is placed.
    p.set_instance(instance(42, 250.));
    p.advance(&mut world, 1, 100, &c, input(0, &[focus()]))
        .unwrap();
    assert_eq!(placed(&p), 0);
    // Samples 1000-1700: the first outside the view, sample 0 at x 1000.
    p.set_instance(instance(43, 1000.));
    p.advance(&mut world, 1, 100, &c, input(50, &[focus()]))
        .unwrap();
    assert_eq!(placed(&p), 1);
    let at = p
        .stowed
        .first()
        .map(|s| s.pose.position)
        .or_else(|| p.cop_motions().first().map(|m| m.1));
    assert_eq!(at, Some([1000., 0., 0.]));
    let officer = p.cops()[0];
    p.set_despawnable([officer].into());
    p.advance(&mut world, 1, 100, &c, input(100, &[focus()]))
        .unwrap();
    assert_eq!(placed(&p), 0);
    p.advance(&mut world, 1, 100, &c, input(150, &[focus()]))
        .unwrap();
    assert_eq!(placed(&p), 1);
    assert_ne!(p.cops()[0], officer);
}

// Executes: AI-LIM-001
// Spec: AI-LIM-001
#[test]
fn executes_ai_lim_001() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/traffic/amounts-and-car-limit.feature"
        )),
        "AI-LIM-001",
        || (fixture(), None),
        |((p, world, content), first), keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "the server has spawned ordinary traffic around a driver in free roam",
                ) => {
                    p.set_traffic_percent(300);
                    *first = spawn(p, world, content, 1).spawned;
                    assert!(first.is_some());
                }
                ("When", "traffic is disabled and the driver leaves those cars behind") => {
                    p.set_traffic_percent(0);
                    let far = Focus {
                        position: [-2_000., 0., 0.],
                        ..focus()
                    };
                    let changes = p
                        .advance(world, 1, 100, content, input(180_001, &[far]))
                        .unwrap();
                    assert!(changes.spawned.is_none());
                    assert!(changes.deleted.contains(&first.unwrap().vehicle));
                }
                (
                    "Then",
                    "the server removes those traffic cars from the world and spawns none",
                ) => {
                    assert_eq!((p.count(), world.ai_count()), (0, 0));
                    assert!(world.objects().get(first.unwrap().vehicle).is_none());
                }
                ("When", "traffic is enabled again during the same drive") => {
                    p.set_traffic_percent(300);
                    let spawned = p
                        .advance(world, 1, 100, content, input(182_002, &[focus()]))
                        .unwrap()
                        .spawned
                        .unwrap();
                    assert!(world.objects().get(spawned.vehicle).is_some());
                }
                ("Then", "the server spawns ordinary traffic in the driver’s world again") => {
                    assert_eq!((p.count(), world.ai_count()), (1, 1))
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: TRF-GOAL-002
// Spec: TRF-GOAL-002
#[test]
fn executes_trf_goal_002() {
    crate::feature_steps::example(
        include_str!("../../../../../specs/traffic/traffic-goals-and-paths.feature"),
        "TRF-GOAL-002",
        &[
            "Given a traffic car is assigned to its controlling connection",
            "When its motion is reported by the controlling and a foreign connection",
            "Then the server accepts the controlling connection’s motion and drops the foreign report",
            "Then repeated movement produces no duplicate update and retirement ends the delegation",
        ],
        delegated_traffic_reports_are_isolated_retry_safe_and_retired,
    );
}

// Executes: TRF-GOAL-001
// Spec: TRF-GOAL-001
#[test]
fn executes_trf_goal_001() {
    crate::feature_steps::example(
        include_str!("../../../../../specs/traffic/traffic-goals-and-paths.feature"),
        "TRF-GOAL-001",
        &[
            "Given the traffic car’s scene defines a road path with a spline asset and an index",
            "When the server creates that traffic car",
            "Then its road-following instruction identifies the spline asset and index from that scene",
        ],
        road_goal_uses_its_own_scene_and_catalog_not_population_order,
    );
}

// Executes: TRF-POP-001
// Spec: TRF-POP-001
#[test]
fn executes_trf_pop_001() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/traffic/ambient-traffic.feature"
        )),
        "TRF-POP-001",
        || (fixture(), None, None, [0.; 3]),
        |((p, world, c), traffic, goal, anchor), keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "the server assigns a road route to a traffic car while the driver is moving",
                ) => {
                    let moving = Focus {
                        velocity: [12., 0., 0.],
                        ..focus()
                    };
                    p.advance(world, 1, 100, c, input(0, &[moving])).unwrap();
                    let change = p
                        .advance(world, 1, 100, c, input(1_001, &[moving]))
                        .unwrap();
                    *goal = change
                        .records
                        .iter()
                        .find(|r| {
                            matches!(
                                r.initial,
                                Some(nfs_world::replication::Initial::TrafficGoal(_))
                            )
                        })
                        .map(|r| r.id);
                    assert!(goal.is_some());
                    let id = change.spawned.unwrap().vehicle;
                    assert!(p.delegated(world, 1, 100).contains_key(&id));
                    *traffic = Some(id);
                }
                (
                    "When",
                    "the driver stops nearby and the controlling game continues reporting that traffic car’s movement",
                ) => {
                    let id = traffic.unwrap();
                    let key = p.delegated(world, 1, 100)[&id];
                    let mut physics = world.ai_vehicle_physics(1, 100, key).unwrap();
                    let origin = physics.decode([0.; 3]).unwrap().position;
                    *anchor = [origin[0] + 15., origin[1], origin[2]];
                    let stopped = Focus {
                        position: origin,
                        ..focus()
                    };
                    let retained = p
                        .advance(world, 1, 100, c, input(4500, &[stopped]))
                        .unwrap();
                    assert!(!retained.deleted.contains(&id));
                    physics.identity_words = [(5f64.to_bits() >> 32) as u32, 0, 150];
                    physics.position = vehicle::Vector::from_position(*anchor, [0.; 3], 7).unwrap();
                    physics.velocity =
                        vehicle::SparseVector::from_vector([10., 0., 0.], 5).unwrap();
                    let (header, body) = vehicle::movement::Sample {
                        physics,
                        flag: true,
                    }
                    .encode()
                    .unwrap();
                    let movement = nfs_world::frame::Movement {
                        header: Some(header.span()),
                        records: vec![nfs_world::frame::MovementRecord {
                            id,
                            component: 0,
                            data: body.span(),
                        }],
                    };
                    let delegated = p.delegated(world, 1, 100);
                    let out = nfs_world::vehicle_reports::Reports::default()
                        .receive_ai(world, 1, 100, &movement, &delegated, 4500)
                        .unwrap();
                    assert!(out.iter().any(|r| r.id == id));
                }
                (
                    "Then",
                    "the same game still controls the same traffic car and the car keeps its original route",
                ) => {
                    assert!(world.objects().get(traffic.unwrap()).is_some());
                    assert!(world.objects().get(goal.unwrap()).is_some());
                    assert!(p.delegated(world, 1, 100).contains_key(&traffic.unwrap()));
                }
                (
                    "Then",
                    "the server accepts its new position, speed and direction while the driver stays stopped",
                ) => {
                    let key = p.delegated(world, 1, 100)[&traffic.unwrap()];
                    let motion = world
                        .ai_vehicle_physics(1, 100, key)
                        .unwrap()
                        .decode([0.; 3])
                        .unwrap();
                    assert!((motion.position[0] - anchor[0]).abs() < 0.1);
                    assert!(motion.velocity[0] > 0.);
                }
                _ => return false,
            }
            true
        },
    );
}

/// RECORDED INPUT of a replay (`pursuit::host_motion`): a sample of a
/// police car the recording's host simulated itself is the car's pose from
/// the moment it is given, in place of the client's report, through every
/// advance and refresh, until the input stops naming the cop; then the car
/// reads its client's report again. Each sample is counted once, a sample
/// for a cop with no car here is counted as not taken, and an input the
/// bounds refuse changes nothing. Without the input (every start of the
/// server itself) the count stays zero and the car is where its client
/// reported it.
// No approved or draft scenario yet: proposal `specs/proposals/host-motion-of-police-cars-in-a-replay.md`.
#[test]
fn a_recorded_host_sample_stands_for_a_cops_car_until_the_input_stops_naming_it() {
    use crate::pursuit::host_motion::{Sample, Tally};
    let (mut p, mut world, c) = cop_fixture(1);
    fill(&mut p, &mut world, &c, 1, 100, 1);
    let cop = p.cops()[0];
    let at = |p: &Population| {
        let (_, at, velocity) = p
            .cop_motions()
            .into_iter()
            .find(|m| m.0 == cop)
            .expect("the cop keeps its car");
        (at, velocity)
    };
    p.advance(&mut world, 1, 100, &c, input(0, &[focus()]))
        .unwrap();
    let reported = at(&p);
    assert_eq!(p.recorded_motion_tally(), Tally::default());
    let sample = |row, x: f32| Sample {
        cop,
        row,
        position: [x, 0., 30.],
        quaternion: [0., 0., 0., 1.],
        velocity: [1., 0., 0.],
    };
    assert_ne!(reported.0, sample(7, 120.).position);

    p.set_recorded_motions(&[sample(7, 120.)]);
    assert_eq!(at(&p), ([120., 0., 30.], [1., 0., 0.]));
    // Given again it is the same sample: not counted twice.
    p.set_recorded_motions(&[sample(7, 120.)]);
    // The advance and the refresh read the client's report; the sample
    // stands.
    p.advance(&mut world, 1, 100, &c, input(50, &[focus()]))
        .unwrap();
    assert_eq!(at(&p), ([120., 0., 30.], [1., 0., 0.]));
    p.refresh_motions(&world, 1, 100);
    assert_eq!(at(&p), ([120., 0., 30.], [1., 0., 0.]));
    assert_eq!(
        p.recorded_motion_tally(),
        Tally {
            taken: 1,
            standing: 1,
            ..Tally::default()
        }
    );

    // The next sample of the car, beside one for a cop with no car here
    // (not taken, counted once however often it is given).
    let stranger = Sample {
        cop: cop + 1_000,
        ..sample(9, 5.)
    };
    p.set_recorded_motions(&[sample(8, 130.), stranger]);
    p.set_recorded_motions(&[sample(8, 130.), stranger]);
    assert_eq!(at(&p).0, [130., 0., 30.]);
    // An input the bounds refuse (one cop twice) changes nothing.
    p.set_recorded_motions(&[sample(10, 1.), sample(11, 2.)]);
    assert_eq!(at(&p).0, [130., 0., 30.]);
    assert_eq!(
        p.recorded_motion_tally(),
        Tally {
            taken: 2,
            not_taken: 1,
            standing: 1,
            refused: 1,
            ..Tally::default()
        }
    );

    // The input no longer names the car: its client's report is read
    // again.
    p.set_recorded_motions(&[]);
    assert_eq!(at(&p).0, [130., 0., 30.], "until the next read");
    p.advance(&mut world, 1, 100, &c, input(100, &[focus()]))
        .unwrap();
    assert_eq!(at(&p), reported);
    assert_eq!(
        p.recorded_motion_tally(),
        Tally {
            taken: 2,
            not_taken: 1,
            ended: 1,
            refused: 1,
            ..Tally::default()
        }
    );
}

pub(crate) mod instance_resume;
