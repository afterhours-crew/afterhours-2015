// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

fn endpoint(scene_key: u32, serializer: usize) -> discovery::Endpoint {
    discovery::Endpoint {
        scene_key,
        serializer,
    }
}

fn speed_run(id: &str, base: usize) -> Activity {
    Activity {
        family: Family::SpeedRun,
        id: id.into(),
        key: crate::collectibles::key(id),
        volume: endpoint(7, base),
        collected: endpoint(7, base + 1),
        launcher: endpoint(7, base + 2),
        event: format!("gameplay/activities/{}", id.to_lowercase()),
        categories: BTreeSet::from([11]),
        start: Some([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0., 0., 0.]]),
        facing_degrees: Some(45.),
        target_seconds: Some(40.),
        checkpoints: (0..3).map(|i| endpoint(7, base + 3 + i)).collect(),
        checkpoint_points: (0..3).map(|i| [0., 0., 100. * (i + 1) as f32]).collect(),
        gates: vec![],
        target_score: None,
        event_rep: 500,
    }
}

fn drift_corner(id: &str, base: usize) -> Activity {
    Activity {
        family: Family::DriftCorner,
        id: id.into(),
        key: crate::collectibles::key(id),
        volume: endpoint(8, base),
        collected: endpoint(8, base + 1),
        launcher: endpoint(8, base + 2),
        event: format!("gameplay/activities/{}", id.to_lowercase()),
        categories: BTreeSet::from([11]),
        start: None,
        facing_degrees: None,
        target_seconds: None,
        checkpoints: vec![],
        checkpoint_points: vec![],
        gates: (3..5)
            .map(|i| Gate {
                volume: endpoint(8, base + i),
                direction: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0., 0., 0.]],
                facing_degrees: 45.,
            })
            .collect(),
        target_score: Some(3000),
        event_rep: 500,
    }
}

fn rules() -> (SpeedRunRules, DriftCornerRules) {
    (
        SpeedRunRules {
            stopped_speed_squared: 0.001,
            check_seconds: 0.01,
            countdown_seconds: 4.,
            minimum_speed: 27.,
            reach_seconds: 10.,
            below_seconds: 6.,
            outro_seconds: 5.,
            ending: Ending {
                disqualified_seconds: 2.,
                crash_pause_seconds: 4.,
            },
        },
        DriftCornerRules {
            armed_seconds: 10.,
            launch_seconds: 0.01,
            stopped_speed_squared: 0.0001,
            outro_seconds: 5.,
            ending: Ending {
                disqualified_seconds: 2.,
                crash_pause_seconds: 4.,
            },
        },
    )
}

fn content() -> Content {
    let (speed_run_rules, drift_corner_rules) = rules();
    Content {
        activities: vec![
            speed_run("SpeedRun_001", 0),
            drift_corner("DriftCorner_006", 20),
        ],
        counters: vec![
            Counter {
                family: Family::SpeedRun,
                endpoint: endpoint(9, 0),
            },
            Counter {
                family: Family::DriftCorner,
                endpoint: endpoint(9, 1),
            },
        ],
        speed_run: Some(speed_run_rules),
        drift_corner: Some(drift_corner_rules),
    }
}

#[test]
fn constructed_activities_validate_and_their_keys_follow_the_collectible_rule() {
    let content = content();
    content.validate().unwrap();
    // Official E306 ACTI PKEY.
    assert_eq!(content.activities[1].key, 2_856_372_102);
    assert_eq!(
        content.at_volume(endpoint(7, 0)).map(|a| a.id.as_str()),
        Some("SpeedRun_001")
    );
    assert!(content.activity(2_856_372_102).is_some());
}

#[test]
fn malformed_activities_are_refused() {
    let mut cases = vec![];
    let mut bad_key = content();
    bad_key.activities[0].key ^= 1;
    cases.push(bad_key);
    let mut shared = content();
    shared.activities[1].volume = shared.activities[0].volume;
    cases.push(shared);
    let mut no_route = content();
    no_route.activities[0].checkpoints.clear();
    no_route.activities[0].checkpoint_points.clear();
    cases.push(no_route);
    let mut gates_on_speed_run = content();
    gates_on_speed_run.activities[0].gates = gates_on_speed_run.activities[1].gates.clone();
    cases.push(gates_on_speed_run);
    let mut no_target = content();
    no_target.activities[1].target_score = None;
    cases.push(no_target);
    let mut no_rules = content();
    no_rules.speed_run = None;
    cases.push(no_rules);
    let mut wide = content();
    wide.activities[0].facing_degrees = Some(f32::NAN);
    cases.push(wide);
    let mut twice = content();
    twice.counters[1].family = Family::SpeedRun;
    cases.push(twice);
    let mut slow = content();
    slow.speed_run.as_mut().unwrap().minimum_speed = 0.;
    cases.push(slow);
    for (index, case) in cases.into_iter().enumerate() {
        assert!(case.validate().is_err(), "case {index}");
    }
}

/// Static rule (activities lane, 2026-11-02, `realm_names.py` over the
/// supported executable's runtime class names): a class with a participant
/// serializer has both a `Client…Entity` and a `Server…Entity` runtime
/// class. All 52 serializing participant-logic classes do; none of the 248
/// single-realm, common or unnamed classes serialize. The activity classes
/// are client only (`SpeedWallOutput`, `SpeedWallRowOutput`,
/// `LocalPlayerInfo`, `HudExclusiveInput`), server only without a client
/// counterpart (`ServerSpeedWallOutput`) or common (`VecNorm`,
/// `SelectEvent`); the scene and sequence tables of the same build already
/// list `LocalPlayerInfo`, `HudExclusiveInput` and `SelectEvent` without one.
#[test]
fn activity_classes_have_no_participant_serializer() {
    let profile = crate::builds::profile_for(nfs_services::SUPPORTED_BUILD_SHA256)
        .unwrap()
        .unwrap();
    for class in [
        "SpeedWallOutputEntityData",
        "SpeedWallRowOutputEntityData",
        "ServerSpeedWallOutputEntityData",
        "LocalPlayerInfoEntityData",
        "HudExclusiveInputEntityData",
        "VecNormEntityData",
        "SelectEventEntityData",
    ] {
        assert_eq!(
            profile.participant_logic.classes.get(class),
            Some(&None),
            "{class}"
        );
    }
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`): the census of the
/// activities spec (10 speed runs, 10 drift corners, one counter each) and
/// the authored rules.
#[test]
fn installed_activities_match_the_census() {
    let Some(dir) = std::env::var_os("AFTERHOURS_GAME_DIR") else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR is not set");
        return;
    };
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    let content = index.activities().unwrap();
    for a in &content.activities {
        eprintln!(
            "{:?} {} key={} event={} record={} volume={:?} gates={:?} checkpoints={} \
             target={:?}/{:?} facing={:?} start={:?} categories={:?}",
            a.family,
            a.id,
            a.key,
            a.event,
            record_id(&a.event),
            a.volume,
            a.gates
                .iter()
                .map(|g| (g.volume, g.direction[2], g.facing_degrees))
                .collect::<Vec<_>>(),
            a.checkpoints.len(),
            a.target_score,
            a.target_seconds,
            a.facing_degrees,
            a.start.map(|s| s[3]),
            a.categories
        );
    }
    eprintln!("counters {:?}", content.counters);
    eprintln!("rules {:?} {:?}", content.speed_run, content.drift_corner);
    let count = |family| {
        content
            .activities
            .iter()
            .filter(|a| a.family == family)
            .count()
    };
    assert_eq!(
        [count(Family::SpeedRun), count(Family::DriftCorner)],
        [10, 10]
    );
    assert_eq!(content.counters.len(), 2);
    let run = content.speed_run.unwrap();
    assert_eq!(
        (
            run.stopped_speed_squared,
            run.countdown_seconds,
            run.minimum_speed,
            run.reach_seconds,
            run.below_seconds
        ),
        (0.001, 4., 27., 10., 6.)
    );
    assert_eq!(
        (
            run.outro_seconds,
            run.ending.disqualified_seconds,
            run.ending.crash_pause_seconds
        ),
        (5., 2., 4.)
    );
    let corner = content.drift_corner.unwrap();
    assert_eq!(
        (
            corner.armed_seconds,
            corner.stopped_speed_squared,
            corner.outro_seconds
        ),
        (10., 0.0001, 5.)
    );
    let corner_4 = content
        .activities
        .iter()
        .find(|a| a.id == "DriftCorner_004")
        .unwrap();
    assert_eq!(corner_4.target_score, Some(2500));
    assert!(content.activities.iter().all(|a| a.event_rep > 0));
    assert!(
        content
            .activities
            .iter()
            .filter(|a| a.family == Family::SpeedRun)
            .all(|a| a.facing_degrees == Some(45.))
    );
    assert_eq!(index.cinematic_rules().unwrap().result_seconds, 2.);
}

/// Installed content: the drift corner's main state compiles with its
/// speed-wall reader and target Math host-owned, and names its chain
/// output and banked property.
#[test]
fn installed_drift_corner_score_compiles() {
    let Some(dir) = std::env::var_os("AFTERHOURS_GAME_DIR") else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR is not set");
        return;
    };
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    let score = index.drift_corner_score().unwrap();
    eprintln!(
        "drift corner score: {} nodes, chain node {}, banked {:?}",
        score.program.nodes.len(),
        score.chain,
        score.banked
    );
    assert_eq!(
        score.program.nodes[usize::from(score.chain)].class,
        "SyncedIntEntityData"
    );
}

/// Installed content: each activity outro's one `Score` awards through its
/// `ScoreContext` link 1073677875 to its state channel's port 2081069347; the
/// game mode forwards that port from the outro state prefab to its
/// `drivingscoringlinkchannel` reference, and the Gameplay scene's scoring
/// keepers credit link 2081069347 to Total.
#[test]
fn installed_activity_event_rep_credits_total() {
    /// `ScoreContext` link to its keeper channel reference.
    const SCORE_CONTEXT_KEEPER: u32 = 1_073_677_875;
    let Some(dir) = std::env::var_os("AFTERHOURS_GAME_DIR") else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR is not set");
        return;
    };
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    let scoring = index.scoring_content("levels/genesis01/gameplay").unwrap();
    assert_eq!(
        scoring.categories.get(&EVENT_REP_KEEPER),
        Some(&nfs_world::scoring::interpreter::Category::Total)
    );
    let mut graph = Graph::new(&mut index.assets);
    for name in [SPEED_RUN_OUTRO, DRIFT_CORNER_OUTRO] {
        let nodes = graph.read(Site::root(name)).unwrap();
        let scores: Vec<_> = nodes
            .iter()
            .filter(|n| n.object.class == "ScoreEntityData")
            .collect();
        assert_eq!(scores.len(), 1, "{name}");
        let contexts: Vec<_> = nodes
            .iter()
            .filter(|n| n.object.class == "ScoreContextEntityData")
            .collect();
        let [context] = contexts.as_slice() else {
            panic!("{name}: one score context");
        };
        let keepers = graph
            .link_targets(&context.site, SCORE_CONTEXT_KEEPER)
            .unwrap();
        let [keeper] = keepers.as_slice() else {
            panic!("{name}: one keeper link");
        };
        assert_eq!(keeper.port, EVENT_REP_KEEPER, "{name}");
        assert_eq!(
            graph.object(&keeper.site).unwrap().class,
            "LinkedSchematicChannelReferenceEntityData"
        );
        let channel = graph.target_field(&keeper.site, "ChannelAsset").unwrap().0;
        assert!(channel.ends_with("outrostatechannel"), "{name}: {channel}");
    }
    for mode in [SPEED_RUN_MODE, DRIFT_CORNER_MODE] {
        let nodes = graph.read(Site::root(mode)).unwrap();
        let mut forwarded = vec![];
        for node in nodes.iter().filter(|n| {
            n.site.parents.is_empty() && n.object.class == "LogicPrefabReferenceObjectData"
        }) {
            for target in graph.link_targets(&node.site, EVENT_REP_KEEPER).unwrap() {
                forwarded.push(graph.target_field(&target.site, "ChannelAsset").unwrap().0);
            }
        }
        assert_eq!(forwarded, ["gameplay/drivingscoringlinkchannel"], "{mode}");
    }
}

/// Installed content: every activity resolves to its game mode, lifecycle
/// and spawned logics, registered by its own sub-level.
#[test]
fn installed_activity_modes_resolve() {
    let Some(dir) = std::env::var_os("AFTERHOURS_GAME_DIR") else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR is not set");
        return;
    };
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    let content = index.activities().unwrap();
    for activity in &content.activities {
        let mode = index
            .activity_mode(activity)
            .unwrap_or_else(|e| panic!("{}: {e}", activity.id));
        let layout = &mode.game_mode.layout;
        let kinds: Vec<_> = layout
            .fields
            .iter()
            .map(|f| format!("{}:{:?}", f.class.trim_end_matches("EntityData"), f.kind))
            .collect();
        eprintln!(
            "MODE {} {} asset {:?} sub {} buses {} checkpoints {} fields {kinds:?}",
            activity.id,
            layout.blueprint,
            layout.asset,
            layout.sub_id,
            layout.bus_count,
            mode.game_mode.checkpoints.len()
        );
        eprintln!("  roles {:?} started {:?}", mode.roles, mode.started);
        let lc = &mode.game_mode.lifecycle;
        eprintln!(
            "  initial {} final {} root {:?} states {:?}",
            lc.initial,
            lc.final_state,
            lc.root_state,
            lc.states
                .iter()
                .map(|s| (s.serializer, s.kind, s.send_rpc_to_client))
                .collect::<Vec<_>>()
        );
        for t in &lc.transitions {
            eprintln!(
                "  transition {} {:?} {:?} -> {:?}",
                t.serializer, t.kind, t.sources, t.target
            );
        }
        for logic in &mode.logics {
            eprintln!(
                "  LOGIC {:?} {} asset {:?} sub {} sets {:?} screenshot {:?} fields {:?}",
                logic.owner,
                logic.layout.blueprint,
                logic.layout.asset,
                logic.layout.sub_id,
                logic.sets,
                logic.screenshot,
                logic
                    .layout
                    .fields
                    .iter()
                    .map(|f| format!(
                        "{}#{}:{:?}{}",
                        f.class.trim_end_matches("EntityData"),
                        f.object,
                        f.kind,
                        f.binding.map(|b| format!("->{b:?}")).unwrap_or_default()
                    ))
                    .collect::<Vec<_>>()
            );
        }
        assert_eq!(mode.key, activity.key);
        assert_eq!(
            mode.game_mode.checkpoints.len(),
            activity.checkpoints.len(),
            "{}",
            activity.id
        );
    }
}
