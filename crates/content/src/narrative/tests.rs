// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;

fn sequence(blueprint: &str, serializer: usize) -> movies::Sequence {
    movies::Sequence {
        blueprint: blueprint.into(),
        reference: Identity {
            asset: "a".into(),
            index: 1,
            instances: vec![],
        },
        state: (7, serializer),
    }
}
fn location() -> Location {
    Location {
        instance: ("layer".into(), 55),
        trigger: Layout {
            asset: nfs_world::replication::entity::creation::Asset {
                bundle: 1,
                type_id: 2,
                local_index: 3,
            },
            catalog: vec![],
            scene_content_key: 9,
            owner: crate::participant_logic::Owner::Scene,
            bus_count: 1,
            fields: vec![],
        },
        sub_id: 6,
        volume: (9, 21),
        notification: (9, 19),
        teleport: None,
        intro: sequence("intro", 55),
        outro: sequence("outro", 57),
        spline: None,
        accept: 1_793_430,
        skipped: 11_885_939,
        finished: 3_015_651,
        prompt: vec![(1, 4), (1, 6)],
        cancel: vec![(1, 5), (1, 7)],
    }
}
fn mission(objective: u64) -> Mission {
    Mission {
        chapter: "c".into(),
        objective,
        blueprint: "v".into(),
        video: nfs_world::fmv::Video {
            bundle: 17,
            index: 152,
            count: 200,
        },
        state: (7, 56),
        enabled: Identity {
            asset: "c".into(),
            index: 6,
            instances: vec![],
        },
        location: 0,
        skip_rows: vec![(2, 38)],
    }
}

#[test]
fn catalog_validation_refuses_shapes_the_runtime_cannot_own() {
    let good = Catalog {
        locations: vec![location()],
        missions: vec![mission(5), mission(6)],
        spawn_points: vec![],
    };
    good.validate().unwrap();
    assert_eq!(good.mission(6).map(|m| m.objective), Some(6));
    let mut bad = good.clone();
    bad.missions[1].objective = 5;
    assert!(bad.validate().is_err(), "duplicate objective");
    let mut bad = good.clone();
    bad.missions[0].location = 1;
    assert!(bad.validate().is_err(), "unknown location");
    let mut bad = good.clone();
    bad.missions[0].objective = 0;
    assert!(bad.validate().is_err(), "zero objective");
    let mut bad = good.clone();
    bad.missions[0].video.index = 200;
    assert!(bad.validate().is_err(), "video outside its registry");
    let mut bad = good.clone();
    bad.locations[0].outro.state = bad.locations[0].intro.state;
    assert!(bad.validate().is_err(), "intro and outro share a state");
    let mut bad = good.clone();
    bad.locations[0].skipped = bad.locations[0].accept;
    assert!(bad.validate().is_err(), "a wire ID with two roles");
    let mut bad = good.clone();
    bad.locations[0].finished = 0x200_0000;
    assert!(bad.validate().is_err(), "wire ID above 25 bits");
    let mut bad = good.clone();
    bad.locations[0].cancel.clear();
    assert!(bad.validate().is_err(), "no cancel rows");
    let mut bad = good;
    bad.locations = vec![location(); MAX_LOCATIONS + 1];
    assert!(bad.validate().is_err(), "location bound");
}

/// The official `s55 m2` argument (21 bits, stream order) of each decoded
/// cycle: StyleFMV01 and OutlawFMV01 (Manu Easy 120.481 s r5900, 387.088 s
/// r19204), StyleFMV02 and Crew02FMV (MRO 677.349 s, 1,886.162 s) and the
/// Spike speed cycle (588.026 s).
const OFFICIAL_PLAYS: [(&str, &str); 5] = [
    ("style_01_cin_noncomp", "100000001000110011000"),
    ("outlaw_01_cin_noncomp", "100000001000101110000"),
    ("style_02_cin_noncomp", "100000001000101100000"),
    ("crew_02_cin_noncomp", "100000001000110000000"),
    ("speed_01_cin_noncomp", "100000001000101011000"),
];

#[test]
fn installed_narrative_missions_resolve_to_their_official_locations_and_wire() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    let catalog = index.narrative_catalog().unwrap();
    let psm = crate::assets::scene_key("levels/genesis01/participantstatemachine");
    let nl = crate::assets::scene_key(LOCATIONS);
    // Six locations, 22 main-progression video missions.
    assert_eq!(catalog.locations.len(), 6);
    assert_eq!(catalog.missions.len(), 22);
    let by_video = |name: &str| {
        let found: Vec<_> = catalog
            .missions
            .iter()
            .filter(|m| m.blueprint.contains(&format!("/{name}/")))
            .collect();
        assert_eq!(found.len(), 1, "{name}");
        found[0]
    };
    // Every location: the trigger's wire IDs (EventSync #10/#9/#11 Flags),
    // prompt rows [4,6]/[5,7] (Manu 99.389 s r4857, 40.795 s r1996) and the
    // participant state machine's IntroState/OutroState (s54/s56).
    for location in &catalog.locations {
        assert_eq!(
            (location.accept, location.skipped, location.finished),
            (1_793_430, 11_885_939, 3_015_651)
        );
        assert_eq!(location.prompt, [(1, 4), (1, 6)]);
        assert_eq!(location.cancel, [(1, 5), (1, 7)]);
        assert_eq!(location.intro.state, (psm, 55));
        assert_eq!(location.outro.state, (psm, 57));
        assert_eq!(location.volume.0, nl);
        // A location's four serializers: channel, marker notification,
        // teleport and volume set.
        assert_eq!(location.notification, (nl, location.volume.1 - 2));
        // The map destination is the serializer after the marker's (the
        // client's destination selector is the marker's selector + 1).
        let teleport = location.teleport.as_ref().expect("teleport location");
        assert_eq!(teleport.location, (nl, location.notification.1 + 1));
        // One locator each, upright (a rotation about the vertical axis).
        let [point] = teleport.points.as_slice() else {
            panic!("{}: {:?}", location.intro.blueprint, teleport.points);
        };
        assert_eq!(point.basis[1], [0., 1., 0.]);
    }
    // The spawn-points scene's two teleport locations. Its serializers are
    // noop, rpc, rpc_bool, rpc, rpc, ...: serializer 3 carries RPC selector 2,
    // the destination E1285 names at 3,844.562 s r198006.
    let spawn = crate::assets::scene_key("levels/genesis01/spawnpoints");
    assert_eq!(
        catalog
            .spawn_points
            .iter()
            .map(|t| (t.location, t.points.len(), t.points[0].position))
            .collect::<Vec<_>>(),
        [
            ((spawn, 3), 1, [855.3909, 102.064064, -544.4624]),
            ((spawn, 4), 1, [965.21, 101.98035, -548.5083]),
        ]
    );
    // Official destination requests on NarrativeLocations (selector =
    // serializer - 1): Spike 562.486 s r27553 selector 7 (SpeedFMV01), MRO
    // 655.619 s r33387 selector 11 (StyleFMV02) and 1,821.291 s r94051
    // selector 15 (Crew02FMV), Manu 365.912 s r18149 selector 19 (the Diner).
    for (video, serializer) in [
        ("speed_01_cin_noncomp", 8),
        ("style_02_cin_noncomp", 12),
        ("crew_02_cin_noncomp", 16),
        ("style_01_cin_noncomp", 20),
        ("outlaw_01_cin_noncomp", 20),
    ] {
        let place = &catalog.locations[by_video(video).location];
        assert_eq!(
            place.teleport.as_ref().map(|t| t.location),
            Some((nl, serializer)),
            "{video}"
        );
    }
    // The official host's teleport to the Speed place (Spike 565.329 s
    // r27698, state machine selector 76 method 2, 165 argument bits) begins
    // with this locator's position: x c4cb776d, y 42f7778d, then z 4516....
    let speed = catalog.locations[by_video("speed_01_cin_noncomp").location]
        .teleport
        .as_ref()
        .unwrap()
        .points[0];
    assert_eq!(
        (
            speed.position[0].to_bits(),
            speed.position[1].to_bits(),
            speed.position[2].to_bits() >> 16
        ),
        (0xc4cb_776d, 0x42f7_778d, 0x4516)
    );
    // The Diner (Style 01, Outlaw 01).
    let diner_point = catalog.locations[by_video("style_01_cin_noncomp").location]
        .teleport
        .as_ref()
        .unwrap()
        .points[0];
    assert_eq!(diner_point.position, [3197.8594, 101.60214, 2145.7832]);
    let style = by_video("style_01_cin_noncomp");
    assert_eq!(style.objective, 2_805_556_753_615_123_311);
    assert_eq!(
        style.chapter,
        "gameplay/progression/missionchapters/style01"
    );
    assert_eq!(style.state, (psm, 56));
    // Official StyleFMV01 telemetry fire: progression ent 2 [38].
    assert_eq!(style.skip_rows, [(2, 38)]);
    let diner = &catalog.locations[style.location];
    // Manu: x6 m1 volume sets s3..s24 @narrativelocations, the Diner's s20
    // (client s20 m2/m3 at 125.217 s/380.878 s) and marker s18.
    assert_eq!(diner.volume, (nl, 21));
    assert_eq!(diner.notification, (nl, 19));
    assert_eq!(
        diner.intro.blueprint,
        "gameplay/tests/narrativelocationoutlawsequence"
    );
    assert_eq!(
        diner.outro.blueprint,
        "gameplay/sequences/narrativelocationoutrosequence"
    );
    // The official Diner trigger creation (Manu r17175, ghost 2090): asset
    // (21, 3404, 0) and Root value 1 (the creation writes the bus count).
    assert_eq!(
        diner.trigger.asset,
        nfs_world::replication::entity::creation::Asset {
            bundle: 21,
            type_id: 3404,
            local_index: 0
        }
    );
    assert_eq!(diner.trigger.bus_count, 1);
    // The intro's ScriptedSplineGoal (Manu ghosts 693 at 113.982 s and 2269
    // at 380.800 s): asset (21, 5371, 4), catalog [(5371, 6)], flag false.
    assert_eq!(
        diner.spline,
        Some(crate::prologue::sequences::Spline {
            asset: nfs_world::replication::entity::creation::Asset {
                bundle: 21,
                type_id: 5371,
                local_index: 4
            },
            catalog: vec![(5371, 6)],
            flag: false,
        })
    );
    // Every location a mission plays at drives its own spline of the same
    // registry with its intro; the location without missions has none.
    let hosting: BTreeSet<usize> = catalog.missions.iter().map(|m| m.location).collect();
    let mut indices = BTreeSet::new();
    for (i, location) in catalog.locations.iter().enumerate() {
        let Some(spline) = location.spline.as_ref() else {
            assert!(!hosting.contains(&i), "{}", location.intro.blueprint);
            continue;
        };
        assert_eq!(spline.catalog, [(5371, 6)]);
        assert_eq!((spline.asset.bundle, spline.asset.type_id), (21, 5371));
        indices.insert(spline.asset.local_index);
    }
    assert_eq!(indices.len(), hosting.len());
    // Location -> intro sequence (TIMELINES and the MRO/Spike spot-check).
    for (video, intro, rows) in [
        (
            "outlaw_01_cin_noncomp",
            "gameplay/tests/narrativelocationoutlawsequence",
            [(137, 31)],
        ),
        (
            "style_02_cin_noncomp",
            "gameplay/tests/narrativelocationstylesequence",
            [(2, 29)],
        ),
        (
            "crew_02_cin_noncomp",
            "gameplay/tests/narrativelocationcrewsequence",
            [(107, 20)],
        ),
    ] {
        let mission = by_video(video);
        assert_eq!(
            catalog.locations[mission.location].intro.blueprint, intro,
            "{video}"
        );
        assert_eq!(mission.skip_rows, rows, "{video}");
    }
    assert_eq!(by_video("outlaw_01_cin_noncomp").location, style.location);
    // Official trigger creations: Diner sub-ID 6 with channel selector 17
    // (Manu, E1026), pool hall 3 / selector 5 (Spike), drift warehouse 4 /
    // selector 9 and RiskyDevil 5 / selector 13 (MRO).
    for (video, sub_id, channel) in [
        ("style_01_cin_noncomp", 6, 18),
        ("speed_01_cin_noncomp", 3, 6),
        ("style_02_cin_noncomp", 4, 10),
        ("crew_02_cin_noncomp", 5, 14),
    ] {
        let location = &catalog.locations[by_video(video).location];
        assert_eq!(location.sub_id, sub_id, "{video}");
        let channels: Vec<_> = location
            .trigger
            .fields
            .iter()
            .filter_map(|f| f.channel.clone())
            .collect();
        assert_eq!(
            channels,
            [crate::participant_logic::Channel::Scene {
                content_key: nl,
                serializer: channel
            }],
            "{video}"
        );
        assert_eq!(location.volume, (nl, channel + 3), "{video}");
    }
    // The official argument is the 2-bit kind 2, the 11-bit bundle and the
    // registry index in the registry's bit width (`fmv::Play`), most
    // significant first, padded to the payload's byte boundary: every
    // official video is the one this catalog names.
    for (video, official) in OFFICIAL_PLAYS {
        let mission = by_video(video);
        let field =
            |range: std::ops::Range<usize>| u16::from_str_radix(&official[range], 2).unwrap();
        let width = (16 - mission.video.count.leading_zeros()) as usize;
        assert_eq!(official.len(), 21);
        assert_eq!(field(0..2), 2, "{video}");
        assert_eq!(
            (field(2..13), field(13..13 + width)),
            (mission.video.bundle, mission.video.index),
            "{video}"
        );
        assert!(official[13 + width..].bytes().all(|b| b == b'0'), "{video}");
    }
}
