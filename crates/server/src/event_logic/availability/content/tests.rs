// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::event_logic::availability::State;
use nfs_content::events::discovery::{Visibility, membership::Binding};
use serde_json::json;
use std::sync::Arc;

pub(crate) fn teleport_fixture(
    event: &crate::event_logic::Content,
    definitions: nfs_content::events::discovery::teleport::Definitions,
) -> Arc<Content> {
    definitions.validate().unwrap();
    let mut content = gated_fixture(event);
    Arc::make_mut(&mut content).source.availability.teleports = definitions;
    content
}
pub(crate) fn map_volume_fixture(
    event: &crate::event_logic::Content,
    location: Endpoint,
    destination: nfs_content::events::restart::Destination,
) -> Arc<Content> {
    let mut raw = gated_fixture(event).source.clone();
    let a = &mut raw.availability;
    let entry = &mut a.entries[0];
    a.start_locations.insert(entry.volume, location);
    a.teleports.manager = Some(site(10));
    a.teleports.locations.insert(location, vec![destination]);
    a.start_volumes
        .insert(entry.volume, a.memberships[0].program.clone());
    Arc::new(Content::new(raw, &known()).unwrap())
}
fn site(serializer: usize) -> Endpoint {
    Endpoint {
        scene_key: 700,
        serializer,
    }
}
fn program(ops: serde_json::Value) -> Program {
    serde_json::from_value(json!({"ops":ops,"ranges":[],"empty_sets":[]})).unwrap()
}
fn source() -> Source {
    let manager = Identity {
        asset: "constructed/manager".into(),
        index: 3,
        instances: vec![],
    };
    Source {
        availability: Availability {
            start_locations: BTreeMap::new(),
            teleports: Default::default(),
            start_volumes: BTreeMap::from([(
                site(9),
                program(json!([{"Fact":{"Player":manager}}])),
            )]),
            entries: ["normal", "story"]
                .into_iter()
                .map(|id| Entry {
                    id: id.into(),
                    scene: "constructed/scene".into(),
                    game_mode: "constructed/mode".into(),
                    volume: site(9),
                    notifications: vec![site(1)],
                })
                .collect(),
            memberships: vec![
                Binding {
                    notification: site(1),
                    program: program(json!([{"Fact":{"Player":manager}}])),
                },
                Binding {
                    notification: site(2),
                    program: program(json!([{"Fact":{"Boolean":"story"}}])),
                },
            ],
            visibility: [("normal", false), ("story", true)]
                .into_iter()
                .map(|(id, wanted)| {
                    (
                        id.into(),
                        Visibility {
                            conditions: BTreeMap::from([(site(1), true), (site(2), wanted)]),
                        },
                    )
                })
                .collect(),
            integers: BTreeMap::new(),
            copies: BTreeMap::new(),
            channels: BTreeMap::new(),
        },
        conditions: BTreeMap::from([(
            "story".into(),
            Condition::all(&[Progress::Active(30)]).unwrap(),
        )]),
        auxiliary: StateOwners::default(),
    }
}
fn known() -> BTreeSet<Progress> {
    BTreeSet::from([Progress::Active(30), Progress::Completed(30)])
}

#[test]
fn cached_availability_requires_the_volume_schema_and_rejects_foreign_addresses() {
    let mut legacy = serde_json::to_value(source()).unwrap();
    legacy["availability"]
        .as_object_mut()
        .unwrap()
        .remove("start_volumes");
    assert!(serde_json::from_value::<Source>(legacy).is_err());
    let mut foreign = source();
    let filter = foreign.availability.start_volumes.remove(&site(9)).unwrap();
    foreign.availability.start_volumes.insert(site(8), filter);
    assert!(Content::new(foreign, &known()).is_err());
}
fn content() -> Arc<Content> {
    Arc::new(Content::new(source(), &known()).unwrap())
}

#[test]
fn paired_eligibility_notifications_survive_variant_switch_and_remain_participant_owned() {
    let mut source = source();
    source.availability.memberships.push(Binding {
        notification: site(3),
        program: source.availability.memberships[0].program.clone(),
    });
    let content = Arc::new(Content::new(source, &known()).unwrap());
    assert!(content.notifications().contains(&site(3)));
    assert!(
        content
            .entries()
            .iter()
            .all(|entry| !entry.notifications.contains(&site(3)))
    );
    let mut state = State::new(content).unwrap();
    for story_selected in [true, false, true] {
        let result = state
            .update(&BTreeSet::from([1, 2]), &[], |participant, fact| {
                Some(match fact {
                    Fact::Player(_) => participant == 1,
                    Fact::Boolean(_) => story_selected,
                    _ => panic!("unexpected constructed fact"),
                })
            })
            .unwrap();
        assert_eq!(
            result[&1].eligible,
            BTreeSet::from([if story_selected { "story" } else { "normal" }.into()])
        );
        for serializer in [1, 3] {
            assert!(result[&1].notifications.contains(&site(serializer)));
            assert!(!result[&2].notifications.contains(&site(serializer)));
        }
        assert!(result[&2].eligible.is_empty());
    }
    assert!(
        state
            .update(&BTreeSet::new(), &[], |_, _| None)
            .unwrap()
            .is_empty()
    );
}

/// Constructed definition for exercising the real listener projection.
pub(crate) fn gated_fixture(event: &crate::event_logic::Content) -> Arc<Content> {
    let mut source = source();
    let e = event.event();
    let site = |serializer| Endpoint {
        scene_key: e.scene_content_key,
        serializer,
    };
    let notifications: BTreeSet<_> = e
        .area_notifications
        .iter()
        .chain(&e.scene_notifications)
        .map(|&s| site(s))
        .collect();
    let manager = Identity {
        asset: "constructed/manager".into(),
        index: 3,
        instances: vec![],
    };
    let membership = program(json!([
        {"Fact":{"Player":manager}}, {"Fact":{"Boolean":"story"}},
        {"Combine":["Intersection",0,1]}
    ]));
    source.availability.entries = vec![Entry {
        id: e.game_mode_id.clone(),
        scene: e.scene.clone(),
        game_mode: e.game_mode.layout.blueprint.clone(),
        volume: site(e.start_volume),
        notifications: notifications.iter().copied().collect(),
    }];
    source.availability.start_volumes =
        BTreeMap::from([(site(e.start_volume), membership.clone())]);
    source.availability.memberships = notifications
        .iter()
        .map(|&notification| Binding {
            notification,
            program: membership.clone(),
        })
        .collect();
    source.availability.visibility = BTreeMap::from([(
        e.game_mode_id.clone(),
        Visibility {
            conditions: notifications.into_iter().map(|s| (s, true)).collect(),
        },
    )]);
    Arc::new(Content::new(source, &known()).unwrap())
}

/// Constructed definition of an ordinary event and its narrative variant on
/// one scene, for the real listener's start-area swap (#409, round 33).
/// Each roster entry lists the event's own notifications and then one map
/// notification (the given serializer), the shape READ from the installed
/// roster (`installed::start_area_swap_order`). The ordinary event's
/// notifications are on while the story condition is false, the narrative
/// event's while it is true; each event is offered while its own
/// notifications are on. A notification both entries list is the ordinary
/// event's (its membership and visibility).
pub(crate) fn swap_fixture(
    ordinary: (&crate::event_logic::Content, usize),
    narrative: (&crate::event_logic::Content, usize),
) -> Arc<Content> {
    let mut source = source();
    let manager = Identity {
        asset: "constructed/manager".into(),
        index: 3,
        instances: vec![],
    };
    let mut entries = Vec::new();
    let mut memberships: BTreeMap<Endpoint, Program> = BTreeMap::new();
    let mut start_volumes = BTreeMap::new();
    let mut visibility = BTreeMap::new();
    for ((content, map), story) in [(ordinary, false), (narrative, true)] {
        let e = content.event();
        let site = |serializer| Endpoint {
            scene_key: e.scene_content_key,
            serializer,
        };
        let notifications: Vec<Endpoint> = e
            .area_notifications
            .iter()
            .chain(&e.scene_notifications)
            .copied()
            .chain([map])
            .map(site)
            .collect();
        let combine = if story { "Intersection" } else { "Difference" };
        let membership = program(json!([
            {"Fact":{"Player":manager}}, {"Fact":{"Boolean":"story"}},
            {"Combine":[combine,0,1]}
        ]));
        let mut own = BTreeMap::new();
        for &notification in &notifications {
            if let std::collections::btree_map::Entry::Vacant(slot) =
                memberships.entry(notification)
            {
                slot.insert(membership.clone());
                own.insert(notification, true);
            }
        }
        visibility.insert(e.game_mode_id.clone(), Visibility { conditions: own });
        start_volumes.insert(site(e.start_volume), membership.clone());
        entries.push(Entry {
            id: e.game_mode_id.clone(),
            scene: e.scene.clone(),
            game_mode: e.game_mode.layout.blueprint.clone(),
            volume: site(e.start_volume),
            notifications,
        });
    }
    source.availability.entries = entries;
    source.availability.start_volumes = start_volumes;
    source.availability.memberships = memberships
        .into_iter()
        .map(|(notification, program)| Binding {
            notification,
            program,
        })
        .collect();
    source.availability.visibility = visibility;
    Arc::new(Content::new(source, &known()).unwrap())
}

/// The gated event with the shape of an ordinary event the driver cannot see
/// (#409 round 36): CONSTRUCTED simplification, its start-volume program is
/// the player alone, so it holds while the visibility (the story condition)
/// does not. READ installed program (sprint_race_042 serializer 140,
/// r36/story/probe/avail.json): the player minus the blocking states, minus
/// its own mission while active and incomplete, minus prestige, united with
/// a copy set; it holds for this driver as the constructed one does. Its
/// visibility is installed as a REP level of 999 or a mission completion.
pub(crate) fn hidden_fixture(event: &crate::event_logic::Content) -> Arc<Content> {
    let base = gated_fixture(event);
    let mut source = base.source.clone();
    let manager = base.player_manager().clone();
    for program in source.availability.start_volumes.values_mut() {
        *program = program_of(&manager);
    }
    Arc::new(Content::new(source, &known()).unwrap())
}
/// [`swap_fixture`] whose chosen variants' start-volume programs are the
/// player alone (the CONSTRUCTED simplification of [`hidden_fixture`]): their
/// start areas hold whatever the story condition, while each variant's
/// visibility still follows it (#409 round 37, the review's M3 and M5 gaps).
pub(crate) fn held_swap_fixture(
    ordinary: (&crate::event_logic::Content, usize),
    narrative: (&crate::event_logic::Content, usize),
    held: [bool; 2],
) -> Arc<Content> {
    let base = swap_fixture(ordinary, narrative);
    let mut source = base.source.clone();
    let manager = base.player_manager().clone();
    for (content, hold) in [ordinary.0, narrative.0].into_iter().zip(held) {
        let e = content.event();
        let volume = Endpoint {
            scene_key: e.scene_content_key,
            serializer: e.start_volume,
        };
        if hold {
            *source.availability.start_volumes.get_mut(&volume).unwrap() = program_of(&manager);
        }
    }
    Arc::new(Content::new(source, &known()).unwrap())
}
fn program_of(manager: &Identity) -> Program {
    program(json!([{"Fact":{"Player":manager}}]))
}

pub(crate) fn level_fixture(event: &crate::event_logic::Content) -> Arc<Content> {
    use nfs_content::events::discovery::integers::Store;
    let base = gated_fixture(event);
    let mut source = base.source.clone();
    let manager = base.player_manager();
    source.conditions.clear();
    // Installed start-volume programs carry no level range (READ, round 36): only
    // the visibility notifications below are level-gated.
    for program in source.availability.start_volumes.values_mut() {
        *program = serde_json::from_value(
            json!({"ops":[{"Fact":{"Player":manager}}],"ranges":[],"empty_sets":[]}),
        )
        .unwrap();
    }
    let id = |index| Identity {
        asset: "constructed/level".into(),
        index,
        instances: vec![],
    };
    assert_eq!(source.availability.memberships.len(), 3);
    for (index, (binding, (column, minimum, maximum))) in source
        .availability
        .memberships
        .iter_mut()
        .zip([
            ("RepLevel", 2, 2),
            ("RepLevel", 3, 99),
            ("RepScore", 1, 999),
        ])
        .enumerate()
    {
        let range = id(index + 1);
        let input = id(index + 10);
        binding.program = serde_json::from_value(json!({
            "ops":[{"Fact":{"Player":manager}},{"Fact":{"IntegerRange":range}},{"Combine":["Intersection",0,1]}],
            "ranges":[[range, {"input":input,"input_port":0,"minimum":minimum,"maximum":maximum}]],
            "empty_sets":[]
        })).unwrap();
        source.availability.integers.insert(
            input,
            Store {
                table: "RepValuesTable".into(),
                column: column.into(),
                player_manager: manager.clone(),
            },
        );
    }
    Arc::new(Content::new(source, &BTreeSet::new()).unwrap())
}

/// The membership `player ∩ REP level in minimum..=99`, united with the
/// story condition when `story`, with its range registered on the saved
/// `RepValuesTable.RepLevel`: the REP half of an installed unlock
/// notification (READ sprint_race_007, notification 130: "REP level in
/// 2..=99, or its story mission complete").
fn rep_unlock(source: &mut Source, manager: &Identity, minimum: i32, story: bool) -> Program {
    use nfs_content::events::discovery::integers::Store;
    let id = |index| Identity {
        asset: "constructed/level".into(),
        index,
        instances: vec![],
    };
    let (range, input) = (id(1), id(10));
    source.availability.integers.insert(
        input.clone(),
        Store {
            table: "RepValuesTable".into(),
            column: "RepLevel".into(),
            player_manager: manager.clone(),
        },
    );
    let ops = if story {
        json!([
            {"Fact":{"Player":manager}}, {"Fact":{"IntegerRange":range}},
            {"Fact":{"Boolean":"story"}}, {"Combine":["Union",1,2]},
            {"Combine":["Intersection",0,3]}
        ])
    } else {
        json!([
            {"Fact":{"Player":manager}}, {"Fact":{"IntegerRange":range}},
            {"Combine":["Intersection",0,1]}
        ])
    };
    serde_json::from_value(json!({
        "ops": ops,
        "ranges": [[range, {"input":input,"input_port":0,"minimum":minimum,"maximum":99}]],
        "empty_sets": []
    }))
    .unwrap()
}

/// Constructed definition of an ordinary event with the installed unlock
/// shape, for the open-events setting (DRAFT
/// `specs/events/open-events.feature`). Its eligibility (area)
/// notifications hold for the player at a REP level in `minimum..=99` or
/// with the story condition ([`rep_unlock`]); its mission-switch (scene)
/// notifications and its start volume hold for the player alone (READ:
/// installed start-volume programs carry no level range).
pub(crate) fn rep_gated_fixture(
    event: &crate::event_logic::Content,
    minimum: i32,
) -> Arc<Content> {
    let base = gated_fixture(event);
    let mut source = base.source.clone();
    let manager = base.player_manager().clone();
    let e = event.event();
    for program in source.availability.start_volumes.values_mut() {
        *program = program_of(&manager);
    }
    let unlock = rep_unlock(&mut source, &manager, minimum, true);
    for binding in &mut source.availability.memberships {
        binding.program = if e
            .area_notifications
            .contains(&binding.notification.serializer)
        {
            unlock.clone()
        } else {
            program_of(&manager)
        };
    }
    Arc::new(Content::new(source, &known()).unwrap())
}

/// [`swap_fixture`] whose ordinary event is also locked by REP level: its
/// eligibility (area) notifications hold for the player at a REP level in
/// `minimum..=99` only, while its other notifications keep the swap (off
/// while the story condition holds). The narrative variant is unchanged.
pub(crate) fn rep_swap_fixture(
    ordinary: (&crate::event_logic::Content, usize),
    narrative: (&crate::event_logic::Content, usize),
    minimum: i32,
) -> Arc<Content> {
    let base = swap_fixture(ordinary, narrative);
    let mut source = base.source.clone();
    let manager = base.player_manager().clone();
    let e = ordinary.0.event();
    let unlock = rep_unlock(&mut source, &manager, minimum, false);
    for binding in &mut source.availability.memberships {
        if binding.notification.scene_key == e.scene_content_key
            && e.area_notifications
                .contains(&binding.notification.serializer)
        {
            binding.program = unlock.clone();
        }
    }
    Arc::new(Content::new(source, &known()).unwrap())
}

#[test]
fn eligibility_switches_variants_per_participant_and_requires_negative_inputs() {
    let mut state = State::new(content()).unwrap();
    let players = BTreeSet::from([7, 8]);
    let project = |p, f: &Fact| match f {
        Fact::Player(_) => Some(true),
        Fact::Boolean(_) => Some(p == 7),
        _ => None,
    };
    let first = state.update(&players, &[], project).unwrap();
    assert_eq!(first[&7].eligible, BTreeSet::from(["story".into()]));
    assert_eq!(first[&8].eligible, BTreeSet::from(["normal".into()]));
    assert_eq!(first[&7].notifications, BTreeSet::from([site(1), site(2)]));
    assert_eq!(first[&8].notifications, BTreeSet::from([site(1)]));
    assert_eq!(state.update(&players, &[], project).unwrap(), first);
    assert!(
        state
            .update(&players, &[], |_, f| match f {
                Fact::Player(_) => Some(false),
                _ => None,
            })
            .is_err()
    );
    let departed = state.update(&players, &[], |_, _| Some(false)).unwrap();
    assert!(
        departed
            .values()
            .all(|p| p.eligible.is_empty() && p.notifications.is_empty())
    );
    assert!(
        state
            .update(&BTreeSet::new(), &[], |_, _| None)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        State::new(content())
            .unwrap()
            .update(&players, &[], project)
            .unwrap(),
        first
    );
}

#[test]
fn cached_definition_retains_private_invariants_and_complete_owner_coverage() {
    let raw = serde_json::to_vec(&source()).unwrap();
    let cached = Content::new(serde_json::from_slice(&raw).unwrap(), &known()).unwrap();
    assert_eq!(cached.entries().len(), 2);
    assert_eq!(cached.notifications(), BTreeSet::from([site(1), site(2)]));
    assert_eq!(cached.facts(), &BTreeSet::from([Progress::Active(30)]));
    let mut missing = source();
    missing.conditions.clear();
    assert!(Content::new(missing, &known()).is_err());
    assert!(Content::new(source(), &BTreeSet::new()).is_err());
    let mut missing = source();
    missing.availability.memberships.pop();
    assert!(Content::new(missing, &known()).is_err());
    let mut duplicate = source();
    duplicate
        .availability
        .entries
        .push(duplicate.availability.entries[0].clone());
    assert!(Content::new(duplicate, &known()).is_err());
    let mut corrupt: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    corrupt["conditions"]["story"]["ops"] = json!([{"Not":0}]);
    assert!(serde_json::from_value::<Source>(corrupt).is_err());
}

#[test]
fn cached_auxiliary_activation_keeps_bounded_parser_and_initial_settings() {
    let mut raw = source();
    raw.auxiliary.objectives.insert(
        30,
        nfs_content::progression::Expr::Not(Box::new(nfs_content::progression::Expr::ConsumerBeta)),
    );
    let bytes = serde_json::to_vec(&raw).unwrap();
    let restored: Source = serde_json::from_slice(&bytes).unwrap();
    let content = Content::new(restored, &BTreeSet::new()).unwrap();
    assert!(
        !content.auxiliary().objectives[&30].initial(nfs_content::progression::Settings {
            consumer_beta: true
        })
    );
    assert!(
        content.auxiliary().objectives[&30].initial(nfs_content::progression::Settings {
            consumer_beta: false
        })
    );
    let mut corrupt: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    corrupt["auxiliary"]["objectives"]["30"] = json!({"completed":0});
    assert!(serde_json::from_value::<Source>(corrupt).is_err());
}

#[test]
fn failed_projection_rolls_back_control_signals_and_full_roster_removes_departed_players() {
    use nfs_content::{
        events::discovery::{
            channels::{Publisher, Signal},
            membership::copies::Control,
        },
        scoring::nodes::Configuration,
    };
    use nfs_world::scoring::{nodes, participant_properties::Property};
    let id = |index| Identity {
        asset: "constructed/controls".into(),
        index,
        instances: vec![],
    };
    let property = Property {
        channel: "constructed/channel".into(),
        port: 91,
    };
    let signal = |event| Signal {
        source: id(20),
        event,
    };
    let mut raw = source();
    raw.availability.copies.insert(
        id(2),
        Control {
            input_owner: id(1),
            input: raw.availability.memberships[0].program.clone(),
            comparison: id(3),
            channel: property.clone(),
            comparison_config: Configuration {
                definition: nodes::Definition::CompareBoolean {
                    on_change: true,
                    on_start: false,
                    always_send: false,
                },
                defaults: vec![],
            },
        },
    );
    raw.availability.channels.insert(
        property,
        vec![Publisher {
            channel: id(4),
            input: id(5),
            configuration: Configuration {
                definition: nodes::Definition::Boolean { default: false },
                defaults: vec![],
            },
            writes: vec![(signal(1), nodes::SET_TRUE), (signal(2), nodes::SET_FALSE)],
        }],
    );
    raw.availability.memberships.push(Binding {
        notification: site(3),
        program: program(json!([{"Fact":{"Copy":id(2)}}])),
    });
    let content = Arc::new(Content::new(raw, &known()).unwrap());
    let mut state = State::new(content.clone()).unwrap();
    let player = BTreeSet::from([7]);
    let input = |_: u64, f: &Fact| match f {
        Fact::Player(_) => Some(true),
        Fact::Boolean(_) => Some(false),
        _ => None,
    };
    let before = state.update(&player, &[], input).unwrap();
    assert!(!before[&7].notifications.contains(&site(3)));
    assert!(
        state
            .update(&player, &[signal(1)], |_, f| match f {
                Fact::Player(_) => Some(true),
                _ => None,
            })
            .is_err()
    );
    assert_eq!(state.update(&player, &[], input).unwrap(), before);
    assert!(
        state.update(&player, &[signal(1)], input).unwrap()[&7]
            .notifications
            .contains(&site(3))
    );
    let joined = state.update(&BTreeSet::from([8]), &[], input).unwrap();
    assert!(!joined.contains_key(&7));
    assert!(joined[&8].notifications.contains(&site(3)));
    assert!(
        state
            .update(&BTreeSet::from([8]), &[signal(999)], input)
            .is_err()
    );
    assert_eq!(
        state.update(&BTreeSet::from([8]), &[], input).unwrap(),
        joined
    );
    assert!(
        !State::new(content)
            .unwrap()
            .update(&player, &[], input)
            .unwrap()[&7]
            .notifications
            .contains(&site(3))
    );
}

/// lane-perf (2026-12-07): the map owner reuses a projection while the
/// runtime is settled. `settled` holds exactly after an update that applied no
/// signal and changed no input owner, and then the same roster and answers
/// give the same result again without changing the copied memberships.
#[test]
fn a_settled_update_is_a_fixed_point_and_signals_or_input_changes_unsettle_it() {
    use nfs_content::{
        events::discovery::{
            channels::{Publisher, Signal},
            membership::copies::Control,
        },
        scoring::nodes::Configuration,
    };
    use nfs_world::scoring::{nodes, participant_properties::Property};
    let id = |index| Identity {
        asset: "constructed/controls".into(),
        index,
        instances: vec![],
    };
    let property = Property {
        channel: "constructed/channel".into(),
        port: 91,
    };
    let signal = |event| Signal {
        source: id(20),
        event,
    };
    let mut raw = source();
    raw.availability.copies.insert(
        id(2),
        Control {
            input_owner: id(1),
            input: raw.availability.memberships[0].program.clone(),
            comparison: id(3),
            channel: property.clone(),
            comparison_config: Configuration {
                definition: nodes::Definition::CompareBoolean {
                    on_change: true,
                    on_start: false,
                    always_send: false,
                },
                defaults: vec![],
            },
        },
    );
    raw.availability.channels.insert(
        property,
        vec![Publisher {
            channel: id(4),
            input: id(5),
            configuration: Configuration {
                definition: nodes::Definition::Boolean { default: false },
                defaults: vec![],
            },
            writes: vec![(signal(1), nodes::SET_TRUE), (signal(2), nodes::SET_FALSE)],
        }],
    );
    raw.availability.memberships.push(Binding {
        notification: site(3),
        program: program(json!([{"Fact":{"Copy":id(2)}}])),
    });
    let content = Arc::new(Content::new(raw, &known()).unwrap());
    let mut state = State::new(content.clone()).unwrap();
    assert!(!state.settled());
    let player = BTreeSet::from([7]);
    let answer = |member: bool| {
        move |_: u64, f: &Fact| match f {
            Fact::Player(_) => Some(true),
            Fact::Boolean(_) => Some(member),
            _ => None,
        }
    };
    // The first update supplies the input owner (7 joins it): not settled.
    let first = state.update(&player, &[], answer(true)).unwrap();
    assert!(!state.settled());
    // The same answers again change no input: settled, same result.
    assert_eq!(state.update(&player, &[], answer(true)).unwrap(), first);
    assert!(state.settled());
    for _ in 0..3 {
        assert_eq!(state.update(&player, &[], answer(true)).unwrap(), first);
        assert!(state.settled());
    }
    // A signal unsettles it even when nothing else changes.
    let signalled = state.update(&player, &[signal(1)], answer(true)).unwrap();
    assert!(!state.settled());
    assert!(signalled[&7].notifications.contains(&site(3)));
    assert_eq!(state.update(&player, &[], answer(true)).unwrap(), signalled);
    assert!(state.settled());
    // A roster change changes the input owner: not settled.
    let both = BTreeSet::from([7, 8]);
    let left = state.update(&both, &[], answer(false)).unwrap();
    assert!(!state.settled());
    assert_eq!(state.update(&both, &[], answer(false)).unwrap(), left);
    assert!(state.settled());
    // A refused update keeps the settled state and its result.
    assert!(
        state
            .update(&player, &[signal(999)], answer(false))
            .is_err()
    );
    assert!(state.settled());
    assert_eq!(state.update(&both, &[], answer(false)).unwrap(), left);
}
