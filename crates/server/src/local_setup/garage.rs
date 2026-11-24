// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! AllDrive lifecycle policy composed with installed layouts and event bindings.
//! IDs below are local role handles; the world allocates fresh live entity IDs.
use nfs_content::{
    assets::AssetIndex,
    participant_logic::{Channel, Layout, Owner, boolean::Input},
};
use nfs_world::replication::entity::Kind;
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const GAMEPLAY: &str = "levels/genesis01/gameplay";
const FADE: &str = "presentation/fadecontrolpresentationblueprint";
const GARAGE: &str = "gameplay/garageloadlogic";
const ALIVE: &str = "gameplay/alivestateplb";
const REP: &str = "gameplay/scoring/replevelcalculationlogic";
const FREE: &str = "gameplay/driverdetails/freeroamstatslogic";
const DRIVER: &str = "gameplay/driverdetails/driverdetailslogic";
const SESSION: &str = "gameplay/stats/sessionstatslogic";
const DRIVING_TIMER: &str = "gameplay/stats/cardrivingtelemetrytimerprefab";

fn driving_timer(
    composition: &nfs_content::scoring::events::Composition,
    signals: &[nfs_world::scoring::event_sync::Binding],
    nodes: &[nfs_content::scoring::nodes::Node],
) -> Result<crate::driving_timer::Binding> {
    use crate::driving_timer::{Binding, Signal};
    use nfs_world::scoring::nodes::{CLOSE, Definition, IN, LOAD, OPEN, OUT};
    let candidates = |port| {
        composition
            .connections
            .iter()
            .filter_map(|edge| {
                let target = composition.nodes.get(usize::from(edge.target.node))?;
                let source = composition.nodes.get(usize::from(edge.source.node))?;
                if target.identity.asset != DRIVING_TIMER
                    || target.class != "EventGateEntityData"
                    || source.identity.asset != DRIVING_TIMER
                    || source.identity.instances != target.identity.instances
                    || edge.source.event != OUT
                    || edge.target.event != port
                {
                    return None;
                }
                let signal = signals.iter().find(|s| s.node == edge.source.node)?;
                Some((edge.target.node, *signal))
            })
            .collect::<Vec<_>>()
    };
    let start = candidates(OPEN);
    let stop = candidates(IN);
    let ([(gate, start)], [(stop_gate, stop)]) = (start.as_slice(), stop.as_slice()) else {
        return Err("ambiguous driving timer input topology".into());
    };
    let gate_identity = &composition.nodes[usize::from(*gate)].identity;
    let cache = |source| {
        composition
            .connections
            .iter()
            .filter_map(|e| {
                let n = composition.nodes.get(usize::from(e.target.node))?;
                (e.source.node == source
                    && e.source.event == OUT
                    && e.target.event == LOAD
                    && n.class == "FloatCacheEntityData"
                    && n.identity.asset == DRIVING_TIMER
                    && n.identity.instances == gate_identity.instances)
                    .then_some(e.target.node)
            })
            .collect::<Vec<_>>()
    };
    if gate != stop_gate
        || start == stop
        || !nodes.iter().any(|n| {
            n.identity == *gate_identity
                && n.configuration.definition == (Definition::Gate { open: false })
        })
        || composition
            .connections
            .iter()
            .any(|e| e.target.node == *gate && e.target.event == CLOSE)
        || cache(start.node).len() != 1
        || cache(*gate).len() != 1
        || cache(start.node) == cache(*gate)
    {
        return Err("unsupported driving timer gate/cache behavior".into());
    }
    Ok(Binding {
        role: 3,
        start: Signal {
            entity: start.entity,
            event: start.event,
        },
        stop: Signal {
            entity: stop.entity,
            event: stop.event,
        },
    })
}

fn boolean_state(name: &str, input: &Input) -> Option<bool> {
    match (name, input) {
        (GARAGE, Input::ParticipantSetContains(p)) if p.serializer == 1 && p.field == 733758294 => {
            Some(true)
        }
        // A new local AllDrive participant is outside racing, respawn and busted
        // contexts. This is the initial policy; later garage membership is owned
        // by the lifecycle's boolean updates, never a captured value.
        (ALIVE, Input::ChannelProperty(p)) if p.serializer == 2 && p.field == 3650958166 => {
            Some(false)
        }
        (ALIVE, Input::ParticipantSetContains(p)) if p.serializer == 2 && p.field == 188316878 => {
            Some(false)
        }
        (ALIVE, Input::ParticipantProperty(p))
            if p.serializer == 2 && [3602916778, 1545470794].contains(&p.field) =>
        {
            Some(false)
        }
        (
            ALIVE,
            Input::Context {
                channel,
                categories,
                ..
            },
        ) if channel.serializer == 1
            && channel.field == 3054616982
            && categories == &["gameplay/gamemodes/competitivemode/speedlistrace"] =>
        {
            Some(false)
        }
        _ => None,
    }
}
fn kind(k: Kind) -> Result<&'static str> {
    Ok(match k {
        Kind::Root => "root",
        Kind::RpcReference => "rpc_reference",
        Kind::Rpc => "rpc",
        Kind::BoolProperty => "bool_property",
        Kind::I32Property => "i32_property",
        Kind::FloatProperty => "float_property",
        Kind::RpcVariant => "rpc_variant",
        _ => return Err("unsupported local participant serializer".into()),
    })
}
fn reputation(program: &Json) -> Result<&'static str> {
    let ops = program.as_array().ok_or("integer program")?;
    let last = ops.last().ok_or("empty integer program")?;
    if let Some(output) = last["output"].as_str() {
        return match output {
            "level" => Ok("level"),
            "next_threshold" => Ok("next_threshold"),
            "current_threshold" => Ok("current_threshold"),
            _ => Err("unsupported reputation output".into()),
        };
    }
    match last["participant_property"]["port"].as_u64() {
        Some(193464962) => Ok("total"),
        Some(907756217) => Ok("build"),
        Some(3428983116) => Ok("crew"),
        Some(3289217787) => Ok("outlaw"),
        Some(1850256520) => Ok("speed"),
        Some(3705884152) => Ok("style"),
        _ => Err("unsupported reputation property".into()),
    }
}
fn roles(index: &mut AssetIndex, name: &str, layout: &Layout) -> Result<Vec<Json>> {
    let booleans = index
        .participant_boolean_values(name)?
        .into_iter()
        .map(|field| {
            let value = field
                .initial
                .as_ref()
                .map(|p| p.evaluate(|i| boolean_state(name, i)))
                .transpose()?;
            Ok((field.serializer, value))
        })
        .collect::<std::result::Result<BTreeMap<_, _>, nfs_content::Error>>()?;
    let ints = if name == REP {
        index
            .participant_integer_values(name)?
            .into_iter()
            .map(|f| {
                Ok((
                    f.serializer,
                    reputation(&f.initial.ok_or("missing reputation expression")?.to_json())?,
                ))
            })
            .collect::<Result<BTreeMap<_, _>>>()?
    } else {
        BTreeMap::new()
    };
    layout.fields.iter().enumerate().map(|(i,field)|Ok(match field.kind {
        Kind::Root=>json!({"kind":"root","bus_count":layout.bus_count}),
        Kind::RpcReference=>match field.channel {
            Some(Channel::Scene{content_key,serializer})=>json!({"kind":"channel","scene_content_key":content_key,"scene_serializer":serializer}),
            _=>return Err("unexpected participant-owned channel".into()),
        },
        Kind::Rpc=>json!({"kind":"rpc"}),
        Kind::BoolProperty=>json!({"kind":"bool","value":booleans.get(&i).ok_or("missing Boolean expression")?}),
        Kind::I32Property if name==REP=>json!({"kind":"reputation","field":ints.get(&i).ok_or("missing reputation output")?}),
        // Event-gated session statistics have no owned sample at creation.
        // Absence is encoded as absence; a zero or captured score is not invented.
        Kind::I32Property=>json!({"kind":"int","value":null}),
        Kind::FloatProperty=>json!({"kind":"float","bits":null}),
        Kind::RpcVariant if name==REP=>json!({"kind":"reputation_level_stat"}),
        Kind::RpcVariant=>json!({"kind":"variant","tag":null,"value":null}),
        _=>return Err("unsupported local participant role".into()),
    })).collect()
}
fn batch() -> Json {
    json!({"scene_updates":[],"entities":[],"events":[],"entity_updates":[],"delete_capture_ids":[]})
}
fn push(doc: &mut Json, phase: &str, key: &str, value: Json) {
    doc[phase][key]
        .as_array_mut()
        .expect("authored batch")
        .push(value);
}
fn event(id: u16, event: &nfs_content::logic_events::Event) -> Json {
    json!({"target":{"capture_id":id},"entity":event.bus,"event":event.ordinal})
}

fn return_confirmation(
    composition: &nfs_content::scoring::events::Composition,
    signals: &[nfs_world::scoring::event_sync::Binding],
    request: &nfs_content::logic_events::Event,
) -> Result<nfs_world::scoring::event_sync::Binding> {
    let candidates: Vec<_> = signals
        .iter()
        .filter(|signal| {
            composition
                .nodes
                .get(usize::from(signal.node))
                .is_some_and(|node| {
                    node.class == "EventSyncEntityData"
                        && node.identity.instances.iter().any(|(asset, index)| {
                            asset == &request.target.asset && *index == request.target.index
                        })
                })
        })
        .copied()
        .collect();
    let [signal] = candidates.as_slice() else {
        return Err("ambiguous garage return confirmation".into());
    };
    Ok(*signal)
}

type PhaseFades = (&'static str, Vec<(&'static str, bool)>);

fn phase_fades() -> Vec<PhaseFades> {
    vec![
        ("spawn", vec![("BlackScreen", true)]),
        (
            "vehicles",
            vec![("BlackScreen", false), ("BlackScreen", true)],
        ),
        (
            "entry",
            vec![
                ("BlackScreen", false),
                ("ViewWorld", true),
                ("ViewWorld", false),
                ("ViewWorld", true),
            ],
        ),
        ("arrive", vec![("BlackScreen", false)]),
        (
            "world_ready",
            vec![
                ("ViewWorld", false),
                ("BlackScreen", true),
                ("BlackScreen", false),
            ],
        ),
        ("world_spawn", vec![("BlackScreen", true)]),
        (
            "in_world_teleport",
            vec![("ViewWorld", false), ("BlackScreen", true)],
        ),
        ("in_world_arrival", vec![("BlackScreen", false)]),
        ("returning", vec![("ViewWorld", false)]),
        (
            "returned",
            vec![
                ("BlackScreen", true),
                ("BlackScreen", false),
                ("BlackScreen", true),
            ],
        ),
        ("crashed", vec![("ViewWorld", false)]),
    ]
}

pub(super) fn build(index: &mut AssetIndex, thresholds: &Json) -> Result<Json> {
    let definitions = [
        (1, GAMEPLAY, FADE),
        (2, GAMEPLAY, REP),
        (3, GAMEPLAY, SESSION),
        (4, GAMEPLAY, "gameplay/tutorial/tutoriallogic_dragracevoice"),
        (5, GAMEPLAY, "gameplay/tutorial/tutoriallogic_dragrace"),
        (6, GAMEPLAY, "gameplay/tutorial/tutoriallogic_prestigemode"),
        (7, GAMEPLAY, "gameplay/tutorial/tutoriallogic_kickbacks"),
        (8, GAMEPLAY, "gameplay/tutorial/tutoriallogic_cops"),
        (
            9,
            GAMEPLAY,
            "gameplay/achievements/achievementlogic_update2",
        ),
        (
            10,
            "levels/genesis01/progression",
            "gameplay/progression/unlocksparticipantlogic",
        ),
        (
            11,
            "levels/genesis01/challenges",
            "gameplay/challenges/logic/rootchallengelogic",
        ),
        (12, "levels/genesis01/garage", GARAGE),
        (13, GAMEPLAY, "gameplay/lockvehicleinputparticipantlogic"),
        (
            14,
            GAMEPLAY,
            "presentation/loadingscreenstatepresentationblueprint",
        ),
        (15, GAMEPLAY, "presentation/suppressvoipblueprint"),
        (16, GAMEPLAY, "gameplay/stats/garagestatslogic"),
        (
            17,
            GAMEPLAY,
            "presentation/customizationstatepresentationblueprint",
        ),
        (18, GAMEPLAY, "gameplay/lockvehicleinputparticipantlogic"),
        (
            19,
            GAMEPLAY,
            "presentation/loadingscreenstatepresentationblueprint",
        ),
        (20, GAMEPLAY, "presentation/suppressvoipblueprint"),
        (21, GAMEPLAY, FREE),
        (22, "levels/genesis01/participantstatemachine", ALIVE),
        (23, GAMEPLAY, "gameplay/scoring/eventresultrep"),
        (24, GAMEPLAY, DRIVER),
        (25, GAMEPLAY, "gameplay/lockvehicleinputparticipantlogic"),
        (
            26,
            GAMEPLAY,
            "presentation/resetloadingscreenstatepresentationblueprint",
        ),
        // Lives with DriverDetailsLogic (official E1026 122.317, 572.121,
        // 756.224, 891.324 s; E912 75.249 s): its server property gates the
        // driving-style scoring spawner; the client holds nothing for it.
        (
            27,
            GAMEPLAY,
            "gameplay/isparticipantinfreedriveparticipantlogic",
        ),
    ];
    let mut doc = json!({"format":"nfs-garage-logic","version":1,"build_sha256":nfs_services::SUPPORTED_BUILD_SHA256,
        "reputation_thresholds":thresholds});
    for phase in [
        "spawn",
        "vehicles",
        "entry",
        "exit",
        "arrive",
        "arrived",
        "world_ready",
        "world_spawn",
        "world_settled",
        "free_roam",
        "in_world_teleport",
        "in_world_arrival",
        "return_requested",
        "returning",
        "returned",
        "crashed",
        "recovered",
        "resetting",
        "reset_arrived",
    ] {
        doc[phase] = batch();
    }
    let mut catalogs = BTreeMap::new();
    let mut profiles = BTreeMap::new();
    let mut entities = BTreeMap::new();
    let mut garage_field = None;
    for (id, scene, name) in definitions {
        let layout = index.participant_layout(scene, name, Owner::Scene)?;
        let asset = json!({"bundle":layout.asset.bundle,"type_id":layout.asset.type_id,"local_index":layout.asset.local_index});
        let values = roles(index, name, &layout)?;
        if name == GARAGE {
            garage_field = values.iter().position(|r| r["kind"] == "bool");
        }
        let entity = json!({"capture_id":id,"asset":asset,"blueprint":{"scene_content_key":layout.scene_content_key},"roles":values});
        catalogs.insert(
            layout.asset.bundle,
            json!({"bundle":layout.asset.bundle,"entries":layout.catalog}),
        );
        profiles.insert((layout.asset.bundle,layout.asset.type_id,layout.asset.local_index),json!({"asset":asset,"serializers":layout.fields.iter().map(|f|kind(f.kind)).collect::<Result<Vec<_>>>()?}));
        entities.insert(id, entity);
    }
    // A prologue participant's spawn adds the career-start logic outside the
    // garage presentation (official E1026 34.631-34.919 s: unlocks 518,
    // achievements 515, reputation 481, free-roam statistics 527). Reputation
    // shares the session statistics' installed spawner predicate (PSM range
    // 25..52). The tutorials and challenges of this batch are not intro spawns.
    doc["intro_spawn"] = batch();
    for id in [2, 9, 10, 21] {
        push(&mut doc, "intro_spawn", "entities", entities[&id].clone());
    }
    // Challenges start with the handoff to normal play (official E1026
    // 1247.825 s: the challenge root with the event canceller's shutdown).
    doc["intro_handoff"] = batch();
    push(&mut doc, "intro_handoff", "entities", entities[&11].clone());
    for (phase, ids) in [
        ("spawn", (1..=16).collect::<Vec<_>>()),
        ("entry", vec![17]),
        ("exit", vec![18, 19, 20, 21]),
        ("in_world_teleport", vec![18, 19, 20, 21]),
        ("arrived", vec![22, 23, 24, 27]),
        ("crashed", vec![25]),
        ("recovered", vec![21, 22, 23, 24, 27]),
        ("resetting", vec![26]),
        ("returning", vec![20]),
        ("returned", vec![13, 14, 15, 16]),
    ] {
        for id in ids {
            push(&mut doc, phase, "entities", entities[&id].clone());
        }
    }
    for (phase, ids) in [
        ("entry", vec![13, 14, 15]),
        ("exit", vec![16, 17]),
        ("arrive", vec![18, 19]),
        ("arrived", vec![20]),
        ("in_world_teleport", vec![21, 22, 23, 24, 27]),
        ("in_world_arrival", vec![18, 19]),
        ("returning", vec![23, 22, 21, 24, 27]),
        ("crashed", vec![23, 22, 21, 24, 27]),
        ("recovered", vec![25]),
        ("reset_arrived", vec![26]),
        ("returned", vec![20]),
    ] {
        doc[phase]["delete_capture_ids"] = json!(ids);
    }
    for (phase, value) in [("exit", false), ("returning", true)] {
        push(
            &mut doc,
            phase,
            "entity_updates",
            json!({"capture_id":12,"field":garage_field.ok_or("garage membership field")?,"bool":value}),
        );
    }
    let fade = index.network_events(FADE)?;
    let select_fade = |key: &str, active: bool| -> Result<Json> {
        let matches = fade
            .iter()
            .filter(|e| {
                e.target.presentation_key.as_deref() == Some(key)
                    && e.target.port == if active { 3735685596 } else { 1928776733 }
            })
            .collect::<Vec<_>>();
        if matches.len() != 1 {
            return Err("ambiguous fade context event".into());
        }
        Ok(event(1, matches[0]))
    };
    for (phase, events) in phase_fades() {
        for (key, active) in events {
            push(&mut doc, phase, "events", select_fade(key, active)?);
        }
    }
    for (phase, id, name) in [
        ("spawn", 3, SESSION),
        ("intro_spawn", 21, FREE),
        ("world_settled", 21, FREE),
        ("recovered", 21, FREE),
        ("free_roam", 24, DRIVER),
    ] {
        let mut events = index
            .network_events(name)?
            .into_iter()
            .filter(|e| e.target.class == "PropertyDebugEntityData" && e.target.port == 2089152613)
            .collect::<Vec<_>>();
        if events.is_empty() {
            return Err("missing statistics client events".into());
        }
        events.sort_by_key(|e| (e.bus, std::cmp::Reverse(e.ordinal)));
        for e in events {
            push(&mut doc, phase, "events", event(id, &e));
        }
    }
    push(
        &mut doc,
        "free_roam",
        "events",
        select_fade("ViewWorld", true)?,
    );
    let vehicle_ready = index
        .network_events(GAMEPLAY)?
        .into_iter()
        .filter(|e| {
            e.source.asset == "levels/genesis01/gameplay/layer0_gameplay_schematic"
                && e.source.class == "PropertyChangedEntityData"
                && e.source.port == 613089920
                && e.target.class == "CompareBoolEntityData"
                && e.target.port == 5862146
        })
        .collect::<Vec<_>>();
    if vehicle_ready.len() != 1 {
        return Err("ambiguous vehicle readiness event".into());
    }
    push(
        &mut doc,
        "vehicles",
        "events",
        json!({"target":{"scene_content_key":nfs_content::assets::scene_key(GAMEPLAY)},"entity":vehicle_ready[0].bus,"event":vehicle_ready[0].ordinal}),
    );
    let alive = index
        .network_events(ALIVE)?
        .into_iter()
        .filter(|e| {
            e.target.blueprint.as_deref() == Some("gameplay/clienttriggeredbooltransition")
                && e.target.port == 2606354109
        })
        .collect::<Vec<_>>();
    if alive.len() != 1 {
        return Err("ambiguous garage return event".into());
    }
    push(&mut doc, "return_requested", "events", event(22, &alive[0]));
    let composition = index.scoring_events(ALIVE)?;
    let signals = index.scoring_event_sync(ALIVE, &composition)?;
    let confirmation = return_confirmation(&composition, &signals, &alive[0])?;
    doc["return_confirmation"] = json!({"capture_id":22,
        "entity":confirmation.entity,"event":confirmation.event});
    // The Alive graph publishes the same EventSync signal from two different
    // embedded buses. Its map choice reports on bus 2, the garage return on 3.
    let map_signals: Vec<_> = signals
        .iter()
        .filter(|s| s.entity == 2 && s.event == confirmation.event)
        .collect();
    let [map] = map_signals.as_slice() else {
        return Err("ambiguous Alive map travel confirmation".into());
    };
    doc["map_travel_confirmation"] =
        json!({"capture_id":22, "entity":map.entity,"event":map.event});
    let composition = index.scoring_events(SESSION)?;
    let signals = index.scoring_event_sync(SESSION, &composition)?;
    let nodes = index.scoring_nodes(SESSION)?;
    let timer = driving_timer(&composition, &signals, &nodes)?;
    doc["driving_timer"] = json!({"role":timer.role,
        "start":{"entity":timer.start.entity,"event":timer.start.event},
        "stop":{"entity":timer.stop.entity,"event":timer.stop.event}});
    let distance = index.driving_distance_binding(DRIVER)?;
    // This authored channel's IntParticipantProperty / persistence interface
    // reaches GameplayStatsTable.DistanceDriven. Other stat branches are not
    // substitutions for that store and must not inherit this policy.
    if distance.distance_property != 1093294172
        || entities[&24]["roles"][distance.channel_serializer]["kind"] != "channel"
    {
        return Err("unsupported driving distance persistent channel".into());
    }
    doc["driving_distance"] = json!({"role":24,
        "kilometres":distance.kilometres_serializer,"miles":distance.miles_serializer,
        "period_seconds":distance.period_seconds,"metres_per_mile":distance.metres_per_mile});
    doc["content"] = json!({"catalogs":catalogs.into_values().collect::<Vec<_>>(),"profiles":profiles.into_values().collect::<Vec<_>>()});
    crate::garage_logic::GarageLogic::from_json(&doc)
        .map_err(|_| "generated garage lifecycle failed validation")?;
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn presentation_policy() -> Json {
        let mut doc = json!({
            "format":"nfs-garage-logic", "version":1, "build_sha256":crate::content::BUILD,
            "content":{"catalogs":[{"bundle":4,"entries":[[10,1]]}],
                "profiles":[{"asset":{"bundle":4,"type_id":10,"local_index":0},"serializers":["root"]}]},
            "spawn":{"scene_updates":[],"entities":[{"capture_id":1,
                "asset":{"bundle":4,"type_id":10,"local_index":0},
                "blueprint":{"scene_content_key":101},"roles":[{"kind":"root","bus_count":1}]}],"events":[]},
            "entry":batch(),
            "free_roam":{"scene_updates":[],"entities":[],
                "events":[{"target":{"capture_id":1},"entity":1,"event":10}]},
            "crashed":batch(), "recovered":batch(), "returned":batch()
        });
        for (phase, events) in phase_fades() {
            if !matches!(phase, "crashed" | "returned" | "entry") {
                continue;
            }
            for (key, active) in events {
                // Synthetic installed binding ordinals deliberately differ from
                // the lifecycle's role handles and from real game ordinals.
                let ordinal = match (key, active) {
                    ("ViewWorld", true) => 10,
                    ("ViewWorld", false) => 11,
                    ("BlackScreen", true) => 12,
                    ("BlackScreen", false) => 13,
                    _ => panic!("unexpected presentation context"),
                };
                push(
                    &mut doc,
                    phase,
                    "events",
                    json!({"target":{"capture_id":1},"entity":1,"event":ordinal}),
                );
            }
        }
        doc
    }

    #[test]
    fn crash_policy_hides_the_owning_world_before_recovery_reveals_it() {
        use crate::garage_logic::{GarageLogic, Which};
        use nfs_world::logic::{EntityRef, Message};
        let logic = GarageLogic::from_json(&presentation_policy()).unwrap();
        let (mut players, participant) = crate::garage_logic::tests::world();
        let mut ghosts = BTreeMap::new();
        logic
            .produce(Which::Spawn, &mut players, participant, &mut ghosts)
            .unwrap();
        let target = EntityRef {
            ghost: ghosts[&1],
            entity: 1,
        };
        for which in [
            Which::Crashed,
            Which::FreeRoam,
            Which::Crashed,
            Which::FreeRoam,
        ] {
            let output = logic
                .produce(which, &mut players, participant, &mut ghosts)
                .unwrap();
            assert_eq!(output.events.len(), 1);
            let fire = output.events[0];
            let expected = if matches!(which, Which::Crashed) {
                11
            } else {
                10
            };
            assert_eq!(
                Message::decode(fire.index(), fire.encode().unwrap().span()).unwrap(),
                Message::Fire {
                    events: vec![expected],
                    player: None,
                    target
                }
            );
            assert!(output.records.is_empty() && output.deleted.is_empty());
        }
    }

    #[test]
    fn ordinary_garage_loading_stays_black_until_customization_and_intro_is_not_doubled() {
        use crate::garage_logic::{GarageLogic, Part, Which};
        use nfs_world::logic::{EntityRef, Message};
        let logic = GarageLogic::from_json(&presentation_policy()).unwrap();
        let (mut players, participant) = crate::garage_logic::tests::world();
        let mut ghosts = BTreeMap::new();
        logic
            .produce(Which::Spawn, &mut players, participant, &mut ghosts)
            .unwrap();
        let target = EntityRef {
            ghost: ghosts[&1],
            entity: 1,
        };
        for _ in 0..3 {
            // Intro transitions own their presentation and consume only the
            // return batch's deletions. The ordinary path consumes all parts.
            let intro = logic
                .produce_present(
                    Which::Returned,
                    &mut players,
                    participant,
                    &mut ghosts,
                    Part::Deletions,
                )
                .unwrap();
            assert!(intro.events.is_empty());
            for (phase, expected, final_black) in [
                (Which::Returned, vec![12, 13, 12], true),
                (Which::Entry, vec![13, 10, 11, 10], false),
            ] {
                let output = logic
                    .produce(phase, &mut players, participant, &mut ghosts)
                    .unwrap();
                let mut observed = Vec::new();
                let mut black = None;
                let mut visible = None;
                for fire in output.events {
                    let Message::Fire {
                        events,
                        player,
                        target: actual,
                    } = Message::decode(fire.index(), fire.encode().unwrap().span()).unwrap()
                    else {
                        panic!("expected presentation event");
                    };
                    assert_eq!(actual, target);
                    assert_eq!(player, None);
                    for event in &events {
                        match event {
                            10 => visible = Some(true),
                            11 => visible = Some(false),
                            12 => black = Some(true),
                            13 => black = Some(false),
                            _ => panic!("unexpected presentation event"),
                        }
                    }
                    observed.extend(events);
                }
                assert_eq!(observed, expected);
                assert_eq!(black, Some(final_black));
                if matches!(phase, Which::Entry) {
                    assert_eq!(visible, Some(true));
                }
            }
        }
    }

    #[test]
    fn driving_timer_binds_authored_routes_and_rejects_changed_gate_behavior() {
        use nfs_content::scoring::{
            events::{Composition, Identity, Node},
            nodes::Configuration,
        };
        use nfs_world::scoring::{
            event_sync::Binding,
            events::{Connection, Delivery, Endpoint},
            nodes::{CLOSE, Definition, IN, LOAD, OPEN, OUT},
        };
        let nodes = [
            "EventSyncEntityData",
            "FloatCacheEntityData",
            "EventGateEntityData",
            "EventSyncEntityData",
            "FloatCacheEntityData",
        ]
        .into_iter()
        .enumerate()
        .map(|(index, class)| Node {
            identity: Identity {
                asset: DRIVING_TIMER.into(),
                index,
                instances: vec![(SESSION.into(), 42)],
            },
            class: class.into(),
            listeners: None,
            forward: None,
        })
        .collect::<Vec<_>>();
        let configurations = vec![nfs_content::scoring::nodes::Node {
            identity: nodes[2].identity.clone(),
            configuration: Configuration {
                definition: Definition::Gate { open: false },
                defaults: vec![],
            },
        }];
        let edge = |from, to, event| Connection {
            source: Endpoint {
                node: from,
                event: OUT,
            },
            target: Endpoint { node: to, event },
            delivery: Delivery::Local,
        };
        let mut graph = Composition {
            nodes,
            buses: vec![],
            bus_entities: vec![],
            connections: vec![
                edge(0, 2, OPEN),
                edge(0, 1, LOAD),
                edge(3, 2, IN),
                edge(2, 4, LOAD),
            ],
            properties: vec![],
            links: vec![],
        };
        let signals = vec![
            Binding {
                node: 0,
                entity: 5,
                event: 71,
            },
            Binding {
                node: 3,
                entity: 5,
                event: 72,
            },
        ];
        let binding = driving_timer(&graph, &signals, &configurations).unwrap();
        assert_eq!(
            binding.start,
            crate::driving_timer::Signal {
                entity: 5,
                event: 71
            }
        );
        assert_eq!(
            binding.stop,
            crate::driving_timer::Signal {
                entity: 5,
                event: 72
            }
        );
        graph.connections.push(edge(3, 2, CLOSE));
        assert!(driving_timer(&graph, &signals, &configurations).is_err());
        graph.connections.pop();
        let mut open = configurations.clone();
        open[0].configuration.definition = Definition::Gate { open: true };
        assert!(driving_timer(&graph, &signals, &open).is_err());
        graph.nodes[3].identity.instances[0].1 += 1;
        assert!(driving_timer(&graph, &signals, &configurations).is_err());
        graph.nodes[3].identity.instances[0].1 -= 1;
        graph.connections.remove(1);
        assert!(driving_timer(&graph, &signals, &configurations).is_err());
    }
    #[test]
    fn return_confirmation_selects_the_requested_prefab_instance() {
        use nfs_content::{
            logic_events::{Delivery, Endpoint, Event},
            scoring::events::{Composition, Identity, Node},
        };
        use nfs_world::scoring::event_sync::Binding;
        let endpoint = Endpoint {
            asset: "owner".into(),
            index: 7,
            class: "PrefabReferenceObjectData".into(),
            port: 1,
            blueprint: Some("transition".into()),
            presentation_key: None,
        };
        let request = Event {
            bus: 1,
            ordinal: 2,
            delivery: Delivery::Client,
            source: endpoint.clone(),
            target: endpoint,
        };
        let node = |instance| Node {
            identity: Identity {
                asset: "transition".into(),
                index: 2,
                instances: vec![("owner".into(), instance)],
            },
            class: "EventSyncEntityData".into(),
            listeners: None,
            forward: None,
        };
        let mut composition = Composition {
            nodes: vec![node(8), node(7)],
            buses: vec![],
            bus_entities: vec![],
            connections: vec![],
            properties: vec![],
            links: vec![],
        };
        let bindings = [
            Binding {
                entity: 2,
                event: 30,
                node: 0,
            },
            Binding {
                entity: 3,
                event: 31,
                node: 1,
            },
        ];
        assert_eq!(
            return_confirmation(&composition, &bindings, &request).unwrap(),
            bindings[1]
        );
        assert!(return_confirmation(&composition, &bindings[..1], &request).is_err());
        composition.nodes[0] = node(7);
        assert!(return_confirmation(&composition, &bindings, &request).is_err());
    }
    #[test]
    fn unknown_state_and_reputation_inputs_are_not_replaced_with_defaults() {
        let input = Input::ParticipantSetContains(nfs_content::participant_logic::boolean::Port {
            serializer: 1,
            field: 733758294,
        });
        assert_eq!(boolean_state(GARAGE, &input), Some(true));
        assert_eq!(boolean_state(ALIVE, &input), None);
        assert!(reputation(&json!([{"participant_property":{"channel":1,"port":99}}])).is_err());
        assert_eq!(
            reputation(&json!([{"participant_property":{"channel":1,"port":193464962}}])).unwrap(),
            "total"
        );
    }
}
