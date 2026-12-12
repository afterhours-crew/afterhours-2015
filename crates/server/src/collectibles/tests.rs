// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_content::collectibles::{Counter, key};
use nfs_protocol::world::rpc::Serial;
use nfs_world::replication::{
    players::Players,
    sublevel::{self, Kind as SceneKind, Profile},
};

pub(crate) const DONUTS: u32 = 2_619_457_276;
pub(crate) const VISTAS: u32 = 3_320_483_873;
pub(crate) const FAMILY_DONUTS: u32 = 1_008_781_942;
pub(crate) const FAMILY_VISTAS: u32 = 1_871_381_291;

/// Installed layouts, categories and controls are resolved from each exact
/// launcher and scene spawner, including both cinematic families.
#[test]
fn installed_collectible_presentation_is_bound_to_its_authored_owners() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let content = Content::prepare(&mut index).unwrap();
    // The official family scenes carry the total in these slots before the first pickup.
    let families = [
        ("levels/genesis01/donorcar", 1, 24),
        ("levels/genesis01/vistas", 2, 30),
        ("levels/genesis01/donuts", 2, 30),
        ("levels/genesis01/urbexspots", 2, 10),
    ];
    let profiles = sublevel::Content::new(
        families
            .iter()
            .map(|(name, _, _)| {
                (
                    nfs_content::assets::scene_key(name),
                    index.scene(name).unwrap().profile,
                )
            })
            .collect(),
    )
    .unwrap();
    let mut scenes: Vec<_> = families
        .iter()
        .enumerate()
        .map(|(id, (name, _, _))| {
            let key = nfs_content::assets::scene_key(name);
            let empty = sublevel::ordinary::unpopulated(profiles.profile(key).unwrap()).unwrap();
            sublevel::genesis::Scene {
                parent_key: None,
                creation: sublevel::ordinary::creation(
                    id as u16 + 1,
                    key,
                    None,
                    Serial::new(0).unwrap(),
                    &empty,
                    &profiles,
                )
                .unwrap(),
            }
        })
        .collect();
    content.set_scene_totals(&mut scenes).unwrap();
    for (scene, (name, slot, expected)) in scenes.iter().zip(families) {
        let bits = scene.creation.encode(&profiles).unwrap();
        let actual = sublevel::Creation::decode(bits.span(), &profiles).unwrap();
        assert_eq!(
            actual.creation.body.initial.unwrap()[slot],
            sublevel::Initial::I32Property(Some(expected)),
            "{name}"
        );
    }
    // These are the four category gates changed by vista/urbex presentation.
    // Bind their serializer indices from authored scene objects; the leading
    // Noop means their wire selectors are respectively 1, 9, 1 and 0.
    for (scene, serializers) in [
        ("levels/genesis01/events", vec![2, 10]),
        ("levels/genesis01/collectibles", vec![2]),
        ("levels/genesis01/activities", vec![1]),
    ] {
        let notifications = index.scene_mode_notifications(scene).unwrap();
        assert_eq!(
            notifications
                .iter()
                .map(|n| n.serializer)
                .collect::<Vec<_>>(),
            serializers
        );
        let bindings = index.scene_bindings(scene).unwrap();
        for notification in notifications {
            let binding = bindings
                .iter()
                .find(|b| b.serializer == notification.serializer)
                .unwrap();
            assert_eq!(binding.class, "BoolPropertyClientNotificationEntityData");
            for spot in content
                .spots()
                .iter()
                .filter(|s| matches!(s.family, Family::Vista | Family::Urbex))
            {
                assert!(
                    notification.matches(
                        content
                            .modes()
                            .mode(spot.key)
                            .unwrap()
                            .categories
                            .as_ref()
                            .unwrap()
                    )
                );
            }
        }
    }
    let volumes = crate::prologue::volumes::WorldVolumes::prepare(&mut index).unwrap();
    let activities = index.activities().unwrap();
    for activity in &activities.activities {
        assert!(volumes.activities.contains(&activity.volume));
        assert!(!volumes.spots.contains(&activity.volume));
        for gate in &activity.gates {
            assert!(volumes.spots.contains(&gate.volume));
            assert!(!volumes.activities.contains(&gate.volume));
        }
    }
    for (kind, scene) in [
        (Presence::Sound, "levels/genesis01/donuts"),
        (Presence::InMode, "levels/genesis01/events"),
        (Presence::Cooldown, "levels/genesis01/events"),
    ] {
        let (layout, _) = &content.presence[&kind];
        assert_eq!(layout.owner, nfs_content::participant_logic::Owner::Scene);
        assert_eq!(
            layout.scene_content_key,
            nfs_content::assets::scene_key(scene)
        );
        assert_eq!(
            layout.fields.iter().map(|f| f.kind).collect::<Vec<_>>(),
            [
                nfs_world::replication::entity::Kind::Root,
                nfs_world::replication::entity::Kind::RpcReference
            ]
        );
        assert!(
            matches!(layout.fields[1].channel, Some(nfs_content::participant_logic::Channel::Scene { content_key, .. }) if content_key == layout.scene_content_key)
        );
    }
    for spot in content.spots() {
        let mode = content.modes().mode(spot.key).unwrap();
        assert!(
            mode.categories
                .as_ref()
                .is_some_and(|categories| !categories.is_empty()),
            "{} categories",
            spot.id
        );
        if spot.family == Family::DonorCar {
            // Official E1285, 8/8 donor creations: the participant in
            // selector 1, the `GameModeStateEntityData` the initial state's
            // transition enters.
            assert_eq!(
                content.modes().donor_state(spot.key),
                Some(1),
                "{}",
                spot.id
            );
            assert_eq!(
                mode.game_mode.layout.fields[1].class, "GameModeStateEntityData",
                "{}",
                spot.id
            );
        }
        // Every HUD logic has the collected flag and family count fields.
        if let Some(hud) = &spot.logics.hud {
            let kinds: Vec<_> = hud.layout.fields.iter().map(|f| f.kind).collect();
            for kind in [
                nfs_world::replication::entity::Kind::BoolProperty,
                nfs_world::replication::entity::Kind::I32Property,
            ] {
                assert_eq!(
                    kinds.iter().filter(|k| **k == kind).count(),
                    1,
                    "{} HUD {kind:?}",
                    spot.id
                );
            }
        }
        if !matches!(spot.family, Family::Vista | Family::Urbex) {
            continue;
        }
        let [sequence] = mode.sequences.as_slice() else {
            panic!("{} sequence", spot.id)
        };
        assert_eq!(
            sequence.layout.blueprint,
            "gameplay/tests/testparticipantstatesequence"
        );
        assert_eq!(sequence.layout.sub_id, 2);
        let (members, spawner, _) = content.modes().cinematic_states(spot.key).unwrap();
        assert_eq!(sequence.spawner, Some(spawner));
        assert_eq!(
            sequence
                .layout
                .fields
                .iter()
                .map(|f| f.kind)
                .collect::<Vec<_>>(),
            [
                nfs_world::replication::entity::Kind::SequenceRoot,
                nfs_world::replication::entity::Kind::RpcReference,
                nfs_world::replication::entity::Kind::RpcOptionalReference
            ]
        );
        let goals = content.modes().held_goals(spot.key, &members).unwrap();
        let [Initial::ScriptedInputGoal(goal)] = goals.as_slice() else {
            panic!("{} handbrake goal", spot.id)
        };
        assert_eq!(
            (
                goal.throttle,
                goal.steering,
                goal.brake,
                goal.handbrake,
                goal.use_nos
            ),
            (
                0f32.to_bits(),
                0f32.to_bits(),
                0f32.to_bits(),
                1f32.to_bits(),
                false
            )
        );
    }
}

pub(crate) fn configuration() -> donut::Configuration {
    donut::Configuration {
        min_linear_velocity: 5.,
        max_linear_velocity: 35.,
        donut_scale_threshold: 0.7,
        time_in_donut_threshold: 0.,
        allow_donuts_in_reverse: false,
    }
}

fn spot(family: Family, id: &str, scene_key: u32, volume: usize, collected: usize) -> Spot {
    Spot {
        family,
        id: id.into(),
        key: key(id),
        required: 1,
        volume: Endpoint {
            scene_key,
            serializer: volume,
        },
        collected: Endpoint {
            scene_key,
            serializer: collected,
        },
        prompt: (family != Family::Donut).then_some(Endpoint {
            scene_key,
            serializer: collected + 1,
        }),
        reward: None,
        offer: None,
        logics: Default::default(),
        launcher: None,
        mode: None,
    }
}

/// Two donut spots and a vista in their district scenes, and the two
/// families' counters in their parent scenes (constructed endpoints).
pub(crate) fn content() -> Content {
    Content::new(nfs_content::collectibles::Content {
        spots: vec![
            spot(Family::Donut, "Donut_101", DONUTS, 3, 4),
            spot(Family::Donut, "Donut_102", DONUTS, 5, 6),
            spot(Family::Vista, "Vista_101", VISTAS, 3, 4),
        ],
        counters: vec![
            Counter {
                total: None,
                family: Family::Vista,
                endpoint: Endpoint {
                    scene_key: FAMILY_VISTAS,
                    serializer: 2,
                },
            },
            Counter {
                total: None,
                family: Family::Donut,
                endpoint: Endpoint {
                    scene_key: FAMILY_DONUTS,
                    serializer: 2,
                },
            },
        ],
        donut: Some(configuration()),
        cinematic_seconds: Some(2.),
        message_seconds: None,
    })
    .unwrap()
}

pub(crate) fn world(scenes: &[u32]) -> Players {
    let mut players = Players::default();
    let mut startup = vec![SceneKind::RpcReferences; 10];
    startup[0] = SceneKind::Noop;
    let profiles = scenes
        .iter()
        .map(|&k| (k, Profile::new(false, &startup).unwrap()))
        .collect();
    let content = sublevel::Content::new(profiles).unwrap();
    let ids: Vec<u16> = (0..scenes.len() as u16).map(|i| 70 + i).collect();
    let creations = scenes
        .iter()
        .zip(&ids)
        .map(|(&key, &id)| {
            sublevel::ordinary::creation(
                id,
                key,
                None,
                Serial::new(0).unwrap(),
                &sublevel::ordinary::unpopulated(content.profile(key).unwrap()).unwrap(),
                &content,
            )
            .unwrap()
        })
        .collect();
    players.create_scenes(&ids, creations, &content).unwrap();
    players
}

/// (scene, selector, value) of each call.
pub(crate) fn values(calls: &[HostRpc]) -> Vec<(u16, u16, u32)> {
    calls
        .iter()
        .map(|c| match c {
            HostRpc::ModeNotification(n) => {
                (n.endpoint.scene, n.endpoint.selector, u32::from(n.enabled))
            }
            HostRpc::GameMode(call) => match (call.method, call.reference, call.arguments) {
                (0, None, Arguments::Word(v)) => (call.target, call.selector, v),
                _ => panic!("counter call shape"),
            },
            _ => panic!("notification kind"),
        })
        .collect()
}

fn selector(world: &World, key: u32, serializer: usize) -> (u16, u16) {
    let scene = world.scene(key).unwrap();
    let Some(Initial::SubLevel { fields, .. }) = world.get(scene).map(|o| &o.initial) else {
        panic!("scene")
    };
    (scene, fields[serializer].rpc().unwrap().selector)
}

#[test]
fn load_sends_every_counter_once_and_each_collected_spot_as_its_scene_exists() {
    let content = content();
    let donut = key("Donut_102");
    let collected = BTreeSet::from([donut]);
    let mut sent = Sent::default();
    // Only the donut scenes exist yet: the vista counter waits.
    let players = world(&[DONUTS, FAMILY_DONUTS]);
    let world_now = players.objects();
    let (spot_scene, spot_selector) = selector(world_now, DONUTS, 6);
    let (counter_scene, counter_selector) = selector(world_now, FAMILY_DONUTS, 2);
    assert_eq!(
        values(&content.update(world_now, &collected, &mut sent).unwrap()),
        [
            (spot_scene, spot_selector, 1),
            (counter_scene, counter_selector, 1)
        ]
    );
    assert!(
        content
            .update(world_now, &collected, &mut sent)
            .unwrap()
            .is_empty()
    );
    // The vista family's scene arrives: its counter goes out, value 0 (the
    // official fresh-account value), nothing else repeats.
    let players = world(&[DONUTS, FAMILY_DONUTS, FAMILY_VISTAS]);
    let world_later = players.objects();
    let (vistas_scene, vistas_selector) = selector(world_later, FAMILY_VISTAS, 2);
    assert_eq!(
        values(&content.update(world_later, &collected, &mut sent).unwrap()),
        [(vistas_scene, vistas_selector, 0)]
    );
    // A second collection updates its spot and the family count.
    let both = BTreeSet::from([donut, key("Donut_101")]);
    let (first_scene, first_selector) = selector(world_later, DONUTS, 4);
    let (counter_scene, counter_selector) = selector(world_later, FAMILY_DONUTS, 2);
    assert_eq!(
        values(&content.update(world_later, &both, &mut sent).unwrap()),
        [
            (first_scene, first_selector, 1),
            (counter_scene, counter_selector, 2)
        ]
    );
    // Encodable as host RPCs.
    let mut fresh = Sent::default();
    for call in content.update(world_later, &both, &mut fresh).unwrap() {
        call.encode().unwrap();
    }
}

#[test]
fn a_stored_spot_that_disappears_is_reported_uncollected() {
    let content = content();
    let players = world(&[DONUTS, FAMILY_DONUTS, VISTAS, FAMILY_VISTAS]);
    let mut sent = Sent::default();
    let collected = BTreeSet::from([key("Donut_101")]);
    content
        .update(players.objects(), &collected, &mut sent)
        .unwrap();
    let calls = content
        .update(players.objects(), &BTreeSet::new(), &mut sent)
        .unwrap();
    assert_eq!(
        values(&calls).iter().map(|v| v.2).collect::<Vec<_>>(),
        [0, 0]
    );
    assert!(sent.spots.is_empty());
}

fn sideways(yaw_rate: f32) -> donut::Sample {
    donut::Sample {
        up: [0., 1., 0.],
        forward: [0., 0., 1.],
        // Full throttle, steering into the yaw.
        controls: donut::Controls {
            steering: 1.,
            throttle: 1.,
            brake: 0.,
            handbrake: 0.,
        },
        // 4 m/s, mostly lateral (about 9 mph), slightly forward.
        velocity: [3.9, 0., 0.8],
        angular_velocity: [0., yaw_rate, 0.],
    }
}

#[test]
fn a_donut_completes_the_spot_once_inside_and_driving_straight_does_not() {
    let content = content();
    let spot = content.spots()[0].clone();
    let mut donuts = Donuts::default();
    let mut elapsed = 0.;
    let mut done = false;
    while elapsed < 10. {
        if donuts
            .step(7, &spot, configuration(), sideways(2.), 0.1)
            .unwrap()
        {
            done = true;
            break;
        }
        elapsed += 0.1;
    }
    // The traced query first raises its scale (1.2 per second at full
    // throttle and steering) past the 0.7 threshold, on the 6th update,
    // then counts the yaw: 0.2 rad per update from there, a full turn on the
    // 37th update (3.6 s).
    assert!(done, "a full turn at 2 rad/s completes after 3.6 s");
    assert!((3.5..3.7).contains(&elapsed), "{elapsed}");
    assert!(donuts.is_empty(), "the completed query stops");
    // Straight driving (no slip, no yaw) never completes.
    let straight = donut::Sample {
        velocity: [0., 0., 8.],
        angular_velocity: [0., 0., 0.],
        ..sideways(0.)
    };
    for _ in 0..200 {
        assert!(
            !donuts
                .step(7, &spot, configuration(), straight, 0.1)
                .unwrap()
        );
    }
    // A vista never completes through a donut.
    let vista = content.spots()[2].clone();
    assert!(
        !donuts
            .step(7, &vista, configuration(), sideways(50.), 0.25)
            .unwrap()
    );
}

#[test]
fn a_stalled_loop_cannot_turn_one_sample_into_a_donut_and_queries_are_bounded() {
    let content = content();
    let spot = content.spots()[0].clone();
    let mut donuts = Donuts::default();
    // One 30 s gap integrates at most a quarter second.
    assert!(
        !donuts
            .step(7, &spot, configuration(), sideways(2.), 30.)
            .unwrap()
    );
    assert_eq!(donuts.len(), 1);
    donuts.retain(|_, _| false);
    assert!(donuts.is_empty());
    for participant in 0..MAX_TRACKED as u16 {
        donuts
            .step(participant, &spot, configuration(), sideways(0.), 0.1)
            .unwrap();
    }
    assert_eq!(
        donuts.step(999, &spot, configuration(), sideways(0.), 0.1),
        Err(Error::Bound)
    );
    // Participants are separate: one's progress does not complete another's.
    let mut separate = Donuts::default();
    for _ in 0..20 {
        separate
            .step(1, &spot, configuration(), sideways(2.), 0.1)
            .unwrap();
    }
    let mut other_done = false;
    for _ in 0..12 {
        other_done |= separate
            .step(2, &spot, configuration(), sideways(2.), 0.1)
            .unwrap();
    }
    assert!(!other_done);
}

#[test]
fn spots_outside_the_assigned_volumes_are_refused() {
    let content = content();
    let all: BTreeSet<_> = content.spots().iter().map(|s| s.volume).collect();
    content.check_volumes(&all).unwrap();
    let mut missing = all.clone();
    missing.pop_first();
    assert!(content.check_volumes(&missing).is_err());
}

// Executes: COL-DON-001
// Spec: COL-DON-001
#[test]
fn executes_col_don_001() {
    crate::feature_steps::example(
        include_str!("../../../../specs/collectibles/donut-spots.feature"),
        "COL-DON-001",
        &[
            "Given the server is scoring a driver inside a donut spot",
            "When the car completes a sustained sliding turn",
            "Then the server signals completion and stops scoring that attempt",
            "Then straight driving at the same spot earns no completion",
        ],
        a_donut_completes_the_spot_once_inside_and_driving_straight_does_not,
    );
}

// Executes: COL-TOT-001
// Spec: COL-TOT-001
#[test]
fn executes_col_tot_001() {
    crate::feature_steps::example(
        include_str!("../../../../specs/collectibles/family-totals.feature"),
        "COL-TOT-001",
        &[
            "Given two donut spots and one vista in the installed roster",
            "When the server creates the two family scenes for a fresh career",
            "Then the donut scene carries a total of two and the vista scene carries a total of one",
            "Then collecting one donut changes only the driver's collected count",
        ],
        || {
            let mut spots = content();
            let scenes = [FAMILY_DONUTS, FAMILY_VISTAS];
            let profile = Profile::new(
                false,
                &[
                    SceneKind::Noop,
                    SceneKind::I32Property,
                    SceneKind::I32Property,
                ],
            )
            .unwrap();
            let codec =
                sublevel::Content::new(scenes.map(|s| (s, profile.clone())).to_vec()).unwrap();
            for counter in &mut spots.content.counters {
                counter.total = Some(Endpoint {
                    scene_key: counter.endpoint.scene_key,
                    serializer: 2,
                });
            }
            let mut trees = scenes.map(|key| sublevel::genesis::Scene {
                parent_key: None,
                creation: sublevel::ordinary::creation(
                    1,
                    key,
                    None,
                    Serial::new(0).unwrap(),
                    &sublevel::ordinary::unpopulated(&profile).unwrap(),
                    &codec,
                )
                .unwrap(),
            });
            spots.set_scene_totals(&mut trees).unwrap();
            let first = spots
                .spots()
                .iter()
                .find(|s| s.family == Family::Donut)
                .unwrap()
                .key;
            assert_eq!(spots.hud_values(first, &BTreeSet::new()), Some((false, 0)));
            assert_eq!(
                spots.hud_values(first, &BTreeSet::from([first])),
                Some((true, 1))
            );
            for (scene, total) in trees.iter().zip([2, 1]) {
                let wire = scene.creation.encode(&codec).unwrap();
                let actual = sublevel::Creation::decode(wire.span(), &codec).unwrap();
                assert_eq!(
                    actual.creation.body.initial.unwrap(),
                    [
                        sublevel::Initial::Empty,
                        sublevel::Initial::I32Property(None),
                        sublevel::Initial::I32Property(Some(total)),
                    ]
                );
            }
        },
    );
}
