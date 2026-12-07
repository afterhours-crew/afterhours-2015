// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_content::{
    participant_logic::{Channel, Field, Layout, Owner},
    tutorials::Context,
};
use nfs_protocol::world::rpc::Serial;
use nfs_world::replication::{
    entity::{self, Kind as EntityKind, creation::Asset},
    players::Request,
    sublevel::{self, Kind, Profile},
};

const SCENE_KEY: u32 = 909;
const HOST: u8 = 4;
const PERSONA: u64 = 0x1_0000_0002;
const RETURN: &str = "test/intro/return";
const CLUB: &str = "test/intro/club";
const INTRO_FINISH: &str = "test/tutorial/introfinish";
const REMINDER: &str = "test/tutorial/reminder";
const CATEGORY: u32 = 380_569_058;
const CLUB_OBJECTIVE: u64 = 11;
const RETURN_OBJECTIVE: u64 = 15;

fn layout(local_index: u16, serializer: usize) -> Layout {
    Layout {
        asset: Asset {
            bundle: 32,
            type_id: 10,
            local_index,
        },
        catalog: vec![(10, 8)],
        scene_content_key: SCENE_KEY,
        owner: Owner::Scene,
        bus_count: 1,
        fields: vec![
            Field {
                kind: EntityKind::Root,
                channel: None,
            },
            Field {
                kind: EntityKind::RpcReference,
                channel: Some(Channel::Scene {
                    content_key: SCENE_KEY,
                    serializer,
                }),
            },
        ],
    }
}

fn tutorial(name: &str, channel: usize, gate: Gate) -> Tutorial {
    Tutorial {
        blueprint: name.into(),
        channel,
        seen: channel,
        gate,
        notification: None,
        accept: Some(1000 + channel as u32),
        context: None,
        distance: None,
        reported: Default::default(),
    }
}

/// An ungated, notified race-prompt tutorial (channel 3, notification 9), an
/// intro-finish tutorial 5 s after the return objective completes (channel
/// 4) and a reminder while the club objective is active after its launch
/// (channel 5).
fn content() -> Content {
    let mut a = tutorial("test/tutorial/a", 3, Gate::None);
    a.notification = Some(9);
    a.context = Some(Context {
        categories: [CATEGORY].into(),
        on_true: vec![(1, 3)],
        on_false: vec![(1, 0)],
    });
    let b = tutorial("test/tutorial/b", 4, Gate::Identified(INTRO_FINISH.into()));
    let c = tutorial("test/tutorial/c", 5, Gate::Identified(REMINDER.into()));
    let rules = vec![
        Rule {
            gate: INTRO_FINISH.into(),
            all: vec![Term::Since {
                trigger: Trigger::PrefabProperty {
                    prefab: RETURN.into(),
                    property: OBJECTIVE_COMPLETED,
                    objective: RETURN_OBJECTIVE,
                },
                seconds: 5.0,
            }],
        },
        Rule {
            gate: REMINDER.into(),
            all: vec![
                Term::While(Trigger::Objective {
                    prefab: CLUB.into(),
                    property: OBJECTIVE_ACTIVE,
                    objective: CLUB_OBJECTIVE,
                }),
                Term::Since {
                    trigger: Trigger::LauncherStarted {
                        prefab: CLUB.into(),
                    },
                    seconds: 0.0,
                },
            ],
        },
    ];
    let tutorials = [(a, 0), (b, 1), (c, 2)]
        .into_iter()
        .map(|(t, i)| {
            let spawn = Definition::new(layout(i, t.channel)).unwrap();
            (t, spawn)
        })
        .collect();
    Content::new(SCENE_KEY, tutorials, rules).unwrap()
}

/// Constructed content whose ungated tutorial (`test/tutorial/a`) has a
/// result reporter taking `categories`, and a session with that
/// tutorial's logic live, spawned for the module's own constructed
/// participant and world (`Session::reported` reads only its entries).
pub(crate) fn reporting(categories: BTreeSet<u32>) -> (Content, Session) {
    let mut content = content();
    content.entries[0].tutorial.reported = categories;
    let (mut players, participant) = world();
    let mut session = content.session(participant, BTreeSet::new());
    session.advance(&content, &mut players, 0.0, &[]).unwrap();
    assert_eq!(session.live.len(), 1, "the ungated tutorial is live");
    (content, session)
}

fn world() -> (Players, u16) {
    let mut players = Players::default();
    let player = players
        .create(
            HOST,
            PERSONA,
            Request {
                name: b"Tutorial".to_vec(),
                flag: false,
                slot: 0,
            },
        )
        .unwrap()
        .unwrap()
        .id;
    let participant = players.join(HOST, PERSONA, player).unwrap().unwrap().id;
    let mut startup = vec![Kind::RpcReferences; 12];
    startup[0] = Kind::Noop;
    let scenes =
        sublevel::Content::new(vec![(SCENE_KEY, Profile::new(false, &startup).unwrap())]).unwrap();
    players
        .create_scenes(
            &[77],
            vec![
                sublevel::ordinary::creation(
                    77,
                    SCENE_KEY,
                    None,
                    Serial::new(0).unwrap(),
                    &sublevel::ordinary::unpopulated(scenes.profile(SCENE_KEY).unwrap()).unwrap(),
                    &scenes,
                )
                .unwrap(),
            ],
            &scenes,
        )
        .unwrap();
    (players, participant)
}

fn blueprints(content: &Content, players: &Players, output: &Output) -> Vec<u16> {
    let _ = content;
    output
        .records
        .iter()
        .map(|record| {
            let Some(Initial::Entity { prefix, .. }) =
                players.objects().get(record.id).map(|o| &o.initial)
            else {
                panic!("tutorial creation is an entity");
            };
            prefix.asset.local_index
        })
        .collect()
}

fn notified(call: &HostRpc) -> (u16, bool) {
    let HostRpc::ModeNotification(n) = call else {
        panic!("a scene bool notification");
    };
    (n.endpoint.selector, n.enabled)
}

#[test]
fn gates_create_and_delete_tutorials_as_their_terms_change() {
    let content = content();
    let (mut players, participant) = world();
    let mut session = content.session(participant, BTreeSet::new());
    // Fresh account: only the ungated tutorial, bound to the participant.
    let out = session.advance(&content, &mut players, 0.0, &[]).unwrap();
    assert_eq!(blueprints(&content, &players, &out), [0]);
    let ghost = out.records[0].id;
    let Some(Initial::Entity { fields, .. }) = players.objects().get(ghost).map(|o| &o.initial)
    else {
        panic!()
    };
    assert!(matches!(fields[0], entity::Initial::Root { .. }));
    assert!(
        session
            .advance(&content, &mut players, 0.1, &[])
            .unwrap()
            .records
            .is_empty()
    );
    // The club reminder needs both its launch and its active objective.
    session.launched(&content, CLUB, 1.0);
    assert!(
        session
            .advance(&content, &mut players, 1.0, &[])
            .unwrap()
            .records
            .is_empty()
    );
    session.objectives(&content, |id| (id == CLUB_OBJECTIVE, false), 1.1);
    let out = session.advance(&content, &mut players, 1.1, &[]).unwrap();
    assert_eq!(blueprints(&content, &players, &out), [2]);
    let reminder = out.records[0].id;
    session.objectives(&content, |id| (false, id == CLUB_OBJECTIVE), 2.0);
    let out = session.advance(&content, &mut players, 2.0, &[]).unwrap();
    assert_eq!(out.deleted, [reminder]);
    assert!(players.objects().get(reminder).is_none());
    // A second launch does not move the first rise; the intro finish waits
    // its 5 s from the completion.
    let done = |id| (false, id == RETURN_OBJECTIVE);
    session.objectives(&content, done, 10.0);
    session.objectives(&content, done, 12.0);
    assert!(
        session
            .advance(&content, &mut players, 14.9, &[])
            .unwrap()
            .records
            .is_empty()
    );
    let out = session.advance(&content, &mut players, 15.0, &[]).unwrap();
    assert_eq!(blueprints(&content, &players, &out), [1]);
}

#[test]
fn context_rows_fire_on_changes_of_the_held_categories_only() {
    let content = content();
    let (mut players, participant) = world();
    let mut session = content.session(participant, BTreeSet::new());
    let ghost = session
        .advance(&content, &mut players, 0.0, &[])
        .unwrap()
        .records[0]
        .id;
    let fires = |out: &Output| -> Vec<(u16, u32, u32)> {
        out.calls
            .iter()
            .map(|c| match c {
                HostRpc::Event(f) => (f.target.ghost, f.target.entity, f.event()),
                _ => panic!("a logic fire"),
            })
            .collect()
    };
    let other: BTreeSet<u32> = [7].into();
    let race: BTreeSet<u32> = [7, CATEGORY].into();
    // The reporter starts false: no fire until it changes.
    assert!(
        fires(
            &session
                .advance(&content, &mut players, 0.1, &[&other])
                .unwrap()
        )
        .is_empty()
    );
    let out = session
        .advance(&content, &mut players, 0.2, &[&race])
        .unwrap();
    assert_eq!(fires(&out), [(ghost, 1, 3)]);
    assert!(
        fires(
            &session
                .advance(&content, &mut players, 0.3, &[&race])
                .unwrap()
        )
        .is_empty()
    );
    let out = session
        .advance(&content, &mut players, 0.4, &[&other])
        .unwrap();
    assert_eq!(fires(&out), [(ghost, 1, 0)]);
}

#[test]
fn an_accept_commits_then_deletes_notifies_and_survives_a_restart() {
    let content = content();
    let (mut players, participant) = world();
    let mut session = content.session(participant, BTreeSet::new());
    let ghost = session
        .advance(&content, &mut players, 0.0, &[])
        .unwrap()
        .records[0]
        .id;
    let target = |entity| EntityRef { ghost, entity };
    // Wrong id, entity or player is refused; another ghost is not ours.
    assert!(session.accept(&content, 1004, target(1), 0).is_err());
    assert!(session.accept(&content, 1003, target(2), 0).is_err());
    assert!(session.accept(&content, 1003, target(1), 1).is_err());
    assert_eq!(
        session
            .accept(
                &content,
                1003,
                EntityRef {
                    ghost: ghost + 50,
                    entity: 1
                },
                0
            )
            .unwrap(),
        None
    );
    let key = session
        .accept(&content, 1003, target(1), 0)
        .unwrap()
        .unwrap();
    assert_eq!(key, crate::persistent::key("test/tutorial/a"));
    // A repeat while the commit is outstanding asks for nothing more, and
    // the logic stays until the commit.
    assert_eq!(session.accept(&content, 1003, target(1), 0).unwrap(), None);
    let out = session.advance(&content, &mut players, 0.1, &[]).unwrap();
    assert!(out.deleted.is_empty() && out.calls.is_empty());
    // A failed commit leaves it live for another accept.
    session.failed(&content, key);
    assert_eq!(
        session.accept(&content, 1003, target(1), 0).unwrap(),
        Some(key)
    );
    session.committed(&content, key);
    let out = session.advance(&content, &mut players, 0.2, &[]).unwrap();
    assert_eq!(out.deleted, [ghost]);
    let selector = content.endpoint(players.objects(), 9).unwrap().selector;
    assert_eq!(
        out.calls.iter().map(notified).collect::<Vec<_>>(),
        [(selector, true)]
    );
    assert!(!session.owns(ghost));
    // A repeated commit answer notifies nothing again.
    session.committed(&content, key);
    assert!(
        session
            .advance(&content, &mut players, 0.3, &[])
            .unwrap()
            .calls
            .is_empty()
    );
    // Restart: the stored seen set spawns nothing and the flush reports it.
    let (mut restarted, participant) = world();
    let seen = session.seen().clone();
    assert_eq!(
        content
            .notifications(restarted.objects(), &seen)
            .unwrap()
            .iter()
            .map(notified)
            .collect::<Vec<_>>(),
        [(selector, true)]
    );
    let mut again = content.session(participant, seen);
    assert!(
        again
            .advance(&content, &mut restarted, 0.0, &[])
            .unwrap()
            .records
            .is_empty()
    );
    // A fresh account's flush sends the unseen value too.
    assert_eq!(
        content
            .notifications(restarted.objects(), &BTreeSet::new())
            .unwrap()
            .iter()
            .map(notified)
            .collect::<Vec<_>>(),
        [(selector, false)]
    );
}

#[test]
fn participants_keep_separate_tutorials() {
    let content = content();
    let (mut players, first) = world();
    let player = players
        .create(
            HOST,
            PERSONA,
            Request {
                name: b"Second".to_vec(),
                flag: false,
                slot: 1,
            },
        )
        .unwrap()
        .unwrap()
        .id;
    let second = players.join(HOST, PERSONA, player).unwrap().unwrap().id;
    let mut a = content.session(first, BTreeSet::new());
    let mut b = content.session(second, BTreeSet::new());
    let ghost_a = a.advance(&content, &mut players, 0.0, &[]).unwrap().records[0].id;
    let ghost_b = b.advance(&content, &mut players, 0.0, &[]).unwrap().records[0].id;
    assert_ne!(ghost_a, ghost_b);
    assert_eq!(
        b.accept(
            &content,
            1003,
            EntityRef {
                ghost: ghost_a,
                entity: 1
            },
            0
        )
        .unwrap(),
        None
    );
    let key = a
        .accept(
            &content,
            1003,
            EntityRef {
                ghost: ghost_a,
                entity: 1,
            },
            0,
        )
        .unwrap()
        .unwrap();
    a.committed(&content, key);
    b.committed(&content, key);
    assert_eq!(
        a.advance(&content, &mut players, 0.1, &[]).unwrap().deleted,
        [ghost_a]
    );
    // The other participant never accepted: its answer for that key cannot
    // count, because its own logic is not accepting.
    assert!(b.owns(ghost_b));
}

#[test]
fn unsupported_triggers_and_mismatched_channels_are_rejected() {
    let a = tutorial("test/tutorial/a", 3, Gate::None);
    let spawn = Definition::new(layout(0, 3)).unwrap();
    let wrong = Definition::new(layout(0, 4)).unwrap();
    assert!(Content::new(SCENE_KEY, vec![(a.clone(), wrong)], vec![]).is_err());
    assert!(
        Content::new(
            SCENE_KEY,
            vec![(a.clone(), spawn.clone()), (a.clone(), spawn.clone())],
            vec![]
        )
        .is_err()
    );
    for term in [
        Term::Since {
            trigger: Trigger::PrefabEvent {
                prefab: RETURN.into(),
                event: 5,
            },
            seconds: 0.0,
        },
        Term::While(Trigger::LauncherStarted {
            prefab: CLUB.into(),
        }),
        Term::Since {
            trigger: Trigger::Objective {
                prefab: CLUB.into(),
                property: OBJECTIVE_ACTIVE,
                objective: CLUB_OBJECTIVE,
            },
            seconds: 1.0,
        },
    ] {
        let rule = Rule {
            gate: REMINDER.into(),
            all: vec![term],
        };
        assert!(Content::new(SCENE_KEY, vec![(a.clone(), spawn.clone())], vec![rule]).is_err());
    }
}

/// Installed cooldown/losingcops/spontaneousraces layouts: Bool properties
/// and a second scene reference beside the tutorial channel. The logic waits
/// until the other scene exists.
#[test]
fn extra_fields_and_scenes_are_created_once_every_bound_scene_exists() {
    const OTHER: u32 = 1_909_634_446;
    let mut wide = layout(0, 3);
    wide.fields.insert(
        1,
        Field {
            kind: EntityKind::BoolProperty,
            channel: None,
        },
    );
    wide.fields.push(Field {
        kind: EntityKind::RpcReference,
        channel: Some(Channel::Scene {
            content_key: OTHER,
            serializer: 2,
        }),
    });
    let a = tutorial("test/tutorial/a", 3, Gate::None);
    let content =
        Content::new(SCENE_KEY, vec![(a, Definition::new(wide).unwrap())], vec![]).unwrap();
    let (mut players, participant) = world();
    let mut session = content.session(participant, BTreeSet::new());
    assert!(
        session
            .advance(&content, &mut players, 0.0, &[])
            .unwrap()
            .records
            .is_empty(),
        "the other scene is not loaded yet"
    );
    let mut startup = vec![Kind::RpcReferences; 4];
    startup[0] = Kind::Noop;
    let scenes =
        sublevel::Content::new(vec![(OTHER, Profile::new(false, &startup).unwrap())]).unwrap();
    players
        .create_scenes(
            &[78],
            vec![
                sublevel::ordinary::creation(
                    78,
                    OTHER,
                    None,
                    Serial::new(0).unwrap(),
                    &sublevel::ordinary::unpopulated(scenes.profile(OTHER).unwrap()).unwrap(),
                    &scenes,
                )
                .unwrap(),
            ],
            &scenes,
        )
        .unwrap();
    let out = session.advance(&content, &mut players, 0.1, &[]).unwrap();
    assert_eq!(out.records.len(), 1);
    let Some(Initial::Entity { fields, .. }) =
        players.objects().get(out.records[0].id).map(|o| &o.initial)
    else {
        panic!()
    };
    assert_eq!(fields.len(), 4);
}

/// Installed accelerate: the watch starts at 20 m and after 20 s either sets
/// the seen value (200 m or more; official E1026 deletes it at 146.119 s
/// without a fire) or fires the prompt row [9].
#[test]
fn a_distance_check_commits_when_driven_far_enough_and_prompts_otherwise() {
    let mut a = tutorial("test/tutorial/a", 3, Gate::None);
    a.distance = Some(nfs_content::tutorials::Distance {
        start: 20,
        millis: 20_000,
        enough: 200,
        prompt: vec![(1, 9)],
    });
    let content = Content::new(
        SCENE_KEY,
        vec![(a, Definition::new(layout(0, 3)).unwrap())],
        vec![],
    )
    .unwrap();
    for (driven, committed) in [(250.0, true), (120.0, false)] {
        let (mut players, participant) = world();
        let mut session = content.session(participant, BTreeSet::new());
        let ghost = session
            .advance(&content, &mut players, 0.0, &[])
            .unwrap()
            .records[0]
            .id;
        session.drove(10.0);
        let quiet = session.advance(&content, &mut players, 1.0, &[]).unwrap();
        assert!(quiet.calls.is_empty() && quiet.commits.is_empty());
        session.drove(15.0);
        // The watch starts at 25 m (t = 2 s) and runs 20 s.
        assert!(
            session
                .advance(&content, &mut players, 2.0, &[])
                .unwrap()
                .calls
                .is_empty()
        );
        session.drove(driven - 25.0);
        assert!(
            session
                .advance(&content, &mut players, 21.9, &[])
                .unwrap()
                .calls
                .is_empty()
        );
        let out = session.advance(&content, &mut players, 22.0, &[]).unwrap();
        if committed {
            assert_eq!(out.commits, [crate::persistent::key("test/tutorial/a")]);
            assert!(out.calls.is_empty());
            session.committed(&content, out.commits[0]);
            assert_eq!(
                session
                    .advance(&content, &mut players, 22.1, &[])
                    .unwrap()
                    .deleted,
                [ghost]
            );
        } else {
            assert!(out.commits.is_empty());
            let fires: Vec<_> = out
                .calls
                .iter()
                .map(|c| match c {
                    HostRpc::Event(f) => (f.target.ghost, f.target.entity, f.event()),
                    _ => panic!(),
                })
                .collect();
            assert_eq!(fires, [(ghost, 1, 9)]);
            // Once: the watch has run out.
            session.drove(500.0);
            let later = session.advance(&content, &mut players, 60.0, &[]).unwrap();
            assert!(later.calls.is_empty() && later.commits.is_empty());
        }
    }
}

/// A tutorial whose result reporter takes a category is committed by a
/// reported result of a mode with that category, once, and only while its
/// logic is live (installed `tutoriallogic_dragracevoice` on a drag's result;
/// official outlaw-drag 001 1118.884). The drag tutorial entry answers the
/// drag mode's tutorial Boolean from the seen values.
#[test]
fn a_reported_result_of_its_category_commits_a_result_tutorial() {
    const DRAG: u32 = 0x92ca_66b7;
    let mut content = content();
    content.entries[0].tutorial.reported = [DRAG].into();
    content.drag = Some(0);
    let key = crate::persistent::key("test/tutorial/a");
    let (mut players, participant) = world();
    let mut session = content.session(participant, BTreeSet::new());
    // No logic yet: nothing to complete.
    assert!(session.reported(&content, &[DRAG].into()).is_empty());
    session.advance(&content, &mut players, 0.0, &[]).unwrap();
    assert!(session.reported(&content, &[CATEGORY].into()).is_empty());
    assert_eq!(session.reported(&content, &[DRAG].into()), [key]);
    // Outstanding: a second result asks for nothing more.
    assert!(session.reported(&content, &[DRAG].into()).is_empty());
    assert_eq!(content.drag_done(session.seen()), Some(false));
    session.committed(&content, key);
    assert_eq!(content.drag_done(session.seen()), Some(true));
    let out = session.advance(&content, &mut players, 0.1, &[]).unwrap();
    assert_eq!(out.deleted.len(), 1);
    assert!(session.reported(&content, &[DRAG].into()).is_empty());
    // Constructed content without the drag tutorial answers nothing.
    assert_eq!(super::tests::content().drag_done(&BTreeSet::new()), None);
}

// The eligibility check is the same one Session::advance uses before creating each logic.
fn eligible(c: &Content, s: &Session, seconds: f64) -> BTreeSet<String> {
    c.entries
        .iter()
        .filter(|e| c.holds(s, e, seconds) && !s.seen().contains(&e.key))
        .map(|e| e.tutorial.blueprint.clone())
        .collect()
}

// Executes: TUT-PRM-002
// Spec: TUT-PRM-002
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_tut_prm_002() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/prologue/tutorial-prompts.feature"
        )),
        "TUT-PRM-002",
        || {
            let c = installed_tutorials();
            let session = c.session(7, BTreeSet::new());
            (c, session)
        },
        |(c, session), keyword, step| {
            match (keyword, step) {
                ("Given", "the driver has not seen the timed prologue tutorials") => {
                    assert!(session.seen().is_empty());
                }
                ("When", "the return drive starts") => {
                    let names: BTreeSet<_> = c
                        .triggers
                        .iter()
                        .filter_map(|t| match t {
                            Trigger::LauncherStarted { prefab }
                            | Trigger::PrefabEvent { prefab, .. }
                                if prefab.contains("return") =>
                            {
                                Some(prefab.as_str())
                            }
                            _ => None,
                        })
                        .collect();
                    assert_eq!(names.len(), 1, "return launch triggers: {:?}", c.triggers);
                    session.launched(c, names.first().unwrap(), 10.);
                }
                (
                    "Then",
                    "the phone-messages tutorial becomes eligible after 40 seconds and the access-phone tutorial after 90 seconds",
                ) => {
                    let newly_eligible = |at| {
                        let before = eligible(c, session, at - 0.01);
                        eligible(c, session, at)
                            .difference(&before)
                            .cloned()
                            .collect::<Vec<_>>()
                    };
                    let first = newly_eligible(50.);
                    let next = newly_eligible(100.);
                    assert_eq!(first, ["gameplay/tutorial/tutoriallogic_phonemessages"]);
                    assert_eq!(next, ["gameplay/tutorial/tutoriallogic_accessphone"]);
                }
                ("When", "the driver completes the prologue return objective") => {
                    let objectives: BTreeSet<_> = c
                        .triggers
                        .iter()
                        .filter_map(|t| match t {
                            Trigger::PrefabProperty {
                                prefab,
                                objective,
                                property,
                            }
                            | Trigger::Objective {
                                prefab,
                                objective,
                                property,
                            } if prefab.contains("return") && *property == OBJECTIVE_COMPLETED => {
                                Some(*objective)
                            }
                            _ => None,
                        })
                        .collect();
                    assert_eq!(
                        objectives.len(),
                        1,
                        "return completion triggers: {:?}",
                        c.triggers
                    );
                    session.objectives(c, |id| (false, objectives.contains(&id)), 150.);
                }
                (
                    "Then",
                    "the nine completion-gated tutorials become eligible five seconds after completion",
                ) => {
                    let before = eligible(c, session, 154.99);
                    let after = eligible(c, session, 155.);
                    let newly_eligible = after.difference(&before).collect::<Vec<_>>();
                    assert_eq!(newly_eligible.len(), 9, "{newly_eligible:?}");
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: TUT-PRM-001
// Spec: TUT-PRM-001
#[test]
fn executes_tut_prm_001() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/prologue/tutorial-prompts.feature"
        )),
        "TUT-PRM-001",
        || {
            let c = content();
            let (players, p) = world();
            let session = c.session(p, BTreeSet::new());
            let path = std::env::temp_dir().join(format!(
                "afterhours-spec-tutorial-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            let (_, account, _) = crate::progression::tests::local_sqlite(&path);
            (c, players, session, path, account, 0, 0)
        },
        |(c, players, session, path, account, ghost, key), keyword, step| {
            match (keyword, step) {
                ("Given", "a driver has an active unseen tutorial") => {
                    let out = session.advance(c, players, 0., &[]).unwrap();
                    assert_eq!(blueprints(c, players, &out), [0]);
                    *ghost = out.records[0].id;
                }
                ("When", "the driver accepts that tutorial") => {
                    *key = session
                        .accept(
                            c,
                            1003,
                            EntityRef {
                                ghost: *ghost,
                                entity: 1,
                            },
                            0,
                        )
                        .unwrap()
                        .unwrap();
                    assert_eq!(*key, crate::persistent::key("test/tutorial/a"));
                }
                ("Then", "the tutorial remains active until the account records it as seen") => {
                    let out = session.advance(c, players, 0.1, &[]).unwrap();
                    assert!(out.deleted.is_empty() && session.owns(*ghost));
                    assert_eq!(
                        session
                            .accept(
                                c,
                                1003,
                                EntityRef {
                                    ghost: *ghost,
                                    entity: 1
                                },
                                0
                            )
                            .unwrap(),
                        None
                    );
                }
                (
                    "When",
                    "the seen state is committed and a new session opens with that account",
                ) => {
                    use nfs_storage::InventoryRepository;
                    let repo = nfs_storage::SqliteRepository::open_owned_directory(&*path).unwrap();
                    let before = repo.snapshot(*account).unwrap();
                    let batch = nfs_services::tutorials::mark(&before, *key)
                        .unwrap()
                        .unwrap();
                    repo.apply(*account, &batch, nfs_storage::Timestamp(2))
                        .unwrap();
                    drop(repo);
                    session.committed(c, *key);
                    let out = session.advance(c, players, 0.2, &[]).unwrap();
                    assert_eq!(out.deleted, [*ghost]);
                    assert_eq!(
                        out.calls.iter().map(notified).collect::<Vec<_>>(),
                        [(c.endpoint(players.objects(), 9).unwrap().selector, true)]
                    );
                    let repo = nfs_storage::SqliteRepository::open_owned_directory(&*path).unwrap();
                    let saved = repo.snapshot(*account).unwrap();
                    let seen = nfs_services::tutorials::seen(
                        saved
                            .tables
                            .get(&crate::persistent::key(nfs_services::tutorials::TABLE)),
                    )
                    .unwrap();
                    let (fresh, p) = world();
                    *players = fresh;
                    *session = c.session(p, seen);
                }
                (
                    "Then",
                    "the server withdraws the accepted prompt and restores its seen state without offering it again",
                ) => {
                    assert!(
                        session
                            .advance(c, players, 0., &[])
                            .unwrap()
                            .records
                            .is_empty()
                    );
                    assert_eq!(
                        c.notifications(players.objects(), session.seen())
                            .unwrap()
                            .iter()
                            .map(notified)
                            .collect::<Vec<_>>(),
                        [(c.endpoint(players.objects(), 9).unwrap().selector, true)]
                    );
                    std::fs::remove_dir_all(&*path).unwrap();
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: TUT-PRM-003
// Spec: TUT-PRM-003
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_tut_prm_003() {
    let dir = nfs_content::installed_fixture::game_dir().expect("requires AFTERHOURS_GAME_DIR");
    let mut assets = nfs_content::assets::AssetIndex::open(&dir, &Default::default()).unwrap();
    let mut checks = assets
        .tutorials()
        .unwrap()
        .into_iter()
        .filter(|t| t.distance.is_some());
    let accelerate = checks
        .find(|t| t.blueprint.ends_with("accelerate"))
        .expect("installed accelerate tutorial");
    let mut a = tutorial(&accelerate.blueprint, 3, Gate::None);
    a.distance = accelerate.distance;
    let c = Content::new(
        SCENE_KEY,
        vec![(a, Definition::new(layout(0, 3)).unwrap())],
        vec![],
    )
    .unwrap();
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/prologue/tutorial-prompts.feature"
        )),
        "TUT-PRM-003",
        || {
            let (players, p) = world();
            (players, c.session(p, BTreeSet::new()), 0, Output::default())
        },
        |(players, s, ghost, out), kw, text| {
            match (kw, text) {
                (
                    "Given",
                    "the unseen acceleration tutorial is active and the driver reaches 20 metres",
                ) => {
                    *ghost = s.advance(&c, players, 0., &[]).unwrap().records[0].id;
                    s.drove(19.);
                    s.advance(&c, players, 1., &[]).unwrap();
                    s.drove(1.);
                    s.advance(&c, players, 3., &[]).unwrap();
                }
                ("When", line) if line.starts_with("its 20-second timer expires with ") => {
                    let Some(distance) = line
                        .strip_prefix("its 20-second timer expires with ")
                        .and_then(|v| v.strip_suffix(" total metres driven"))
                        .and_then(|v| v.parse::<f64>().ok())
                    else {
                        return false;
                    };
                    s.drove(distance - 20.);
                    let early = s.advance(&c, players, 22.99, &[]).unwrap();
                    assert!(early.calls.is_empty() && early.commits.is_empty());
                    *out = s.advance(&c, players, 23., &[]).unwrap();
                }
                ("Then", "the server sends the acceleration prompt once") => {
                    assert!(out.commits.is_empty());
                    assert!(
                        matches!(out.calls.as_slice(),[HostRpc::Event(f)] if f.target.ghost==*ghost && f.target.entity==1 && f.event()==9)
                    );
                    assert!(s.advance(&c, players, 60., &[]).unwrap().calls.is_empty());
                }
                ("Then", "the server requests a seen-state commit without sending a prompt") => {
                    assert_eq!(out.commits, [crate::persistent::key(&accelerate.blueprint)]);
                    assert!(out.calls.is_empty());
                    s.committed(&c, out.commits[0]);
                    assert_eq!(s.advance(&c, players, 23.1, &[]).unwrap().deleted, [*ghost]);
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: TUT-PRM-004
// Spec: TUT-PRM-004
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_tut_prm_004() {
    let c = installed_tutorials();
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/prologue/tutorial-prompts.feature"
        )),
        "TUT-PRM-004",
        || (c.session(7, BTreeSet::new()), 0, 0, String::new()),
        |(s, idx, id, prefab), kw, text| {
            match (kw, text) {
                ("Given", line) if line.starts_with("the driver has not seen the ") => {
                    let Some(destination) = line
                        .strip_prefix("the driver has not seen the ")
                        .and_then(|v| v.strip_suffix(" reminder and that objective is inactive"))
                    else {
                        return false;
                    };
                    let suffix = match destination {
                        "Club" => "remindertoclub",
                        "garage" => "remindertogarage",
                        _ => return false,
                    };
                    *idx = c
                        .entries
                        .iter()
                        .position(|e| e.tutorial.blueprint.ends_with(suffix))
                        .unwrap();
                    let Gate::Identified(gate) = &c.entries[*idx].tutorial.gate else {
                        panic!("missing objective gate")
                    };
                    for &(trig, _) in &c.rules[gate] {
                        match &c.triggers[trig] {
                            Trigger::Objective {
                                objective,
                                property,
                                ..
                            }
                            | Trigger::PrefabProperty {
                                objective,
                                property,
                                ..
                            } if *property == OBJECTIVE_ACTIVE => *id = *objective,
                            Trigger::LauncherStarted { prefab: name }
                            | Trigger::PrefabEvent { prefab: name, .. } => prefab.clone_from(name),
                            _ => {}
                        }
                    }
                    assert_ne!(
                        *id, 0,
                        "{suffix} gate: {:?}, triggers {:?}",
                        c.rules[gate], c.triggers
                    );
                    assert!(
                        !prefab.is_empty(),
                        "{suffix} launch gate: {:?}, triggers {:?}",
                        c.rules[gate],
                        c.triggers
                    );
                    assert!(!c.holds(s, &c.entries[*idx], 0.));
                }
                ("When", "the server observes the destination objective launch") => {
                    s.launched(c, prefab, 1.)
                }
                ("Then", "the reminder still waits for the objective to be active") => {
                    assert!(!c.holds(s, &c.entries[*idx], 1.))
                }
                ("When", "the objective becomes active") => {
                    s.objectives(c, |o| (o == *id, false), 2.)
                }
                ("Then", "the reminder is eligible for this driver") => {
                    assert!(c.holds(s, &c.entries[*idx], 2.))
                }
                ("When", "that objective completes") => s.objectives(c, |o| (false, o == *id), 3.),
                ("Then", "its reminder stops being eligible") => {
                    assert!(!c.holds(s, &c.entries[*idx], 3.))
                }
                _ => return false,
            }
            true
        },
    );
}
fn installed_tutorials() -> &'static Content {
    static DATA: std::sync::OnceLock<Content> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        let game =
            nfs_content::installed_fixture::game_dir().expect("requires AFTERHOURS_GAME_DIR");
        let mut assets = nfs_content::assets::AssetIndex::open(&game, &Default::default()).unwrap();
        Content::prepare(&mut assets).unwrap()
    })
}
