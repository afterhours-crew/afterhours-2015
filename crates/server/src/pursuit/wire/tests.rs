// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_content::pursuit::Action;
use nfs_protocol::world::rpc::Serial;
use nfs_world::replication::{
    Initial as RecordInitial, entity::Initial, entity::creation::Asset, sublevel,
};

const COPS: u32 = 1_909_634_446;

fn kinds(names: &str) -> Vec<Kind> {
    names
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| match n {
            "GameModeRoot" => Kind::GameModeRoot,
            "Root" => Kind::Root,
            "SequenceRoot" => Kind::SequenceRoot,
            "Rpc" => Kind::Rpc,
            "RpcBool" => Kind::RpcBool,
            "RpcReference" => Kind::RpcReference,
            "RpcReferences" => Kind::RpcReferences,
            "RpcOptionalReference" => Kind::RpcOptionalReference,
            "FloatProperty" => Kind::FloatProperty,
            "BoolProperty" => Kind::BoolProperty,
            "I32Property" => Kind::I32Property,
            "RpcChaseUpdate" => Kind::RpcChaseUpdate,
            "RpcCopFineTracker" => Kind::RpcCopFineTracker,
            "RpcBoolUpdate" => Kind::RpcBoolUpdate,
            "RpcCopMapUpdate" => Kind::RpcCopMapUpdate,
            "RpcTargetVisibilityUpdate" => Kind::RpcTargetVisibilityUpdate,
            "RpcPursuitResult" => Kind::RpcPursuitResult,
            other => panic!("{other}"),
        })
        .collect()
}

/// The official kinds (outlaw-drag ep2) with constructed channel targets on
/// two small scenes.
pub(crate) fn ghosts() -> Ghosts {
    let asset = |type_id, local_index| Asset {
        bundle: 48,
        type_id,
        local_index,
    };
    let scene = |content_key, serializer| Target::Scene {
        content_key,
        serializer,
    };
    let mode = Layout {
        asset: asset(3399, 0),
        bus_count: 5,
        kinds: kinds(
            "GameModeRoot, RpcReferences, FloatProperty, Rpc, Rpc, Rpc, Rpc, Rpc, Rpc, \
             BoolProperty, BoolProperty, Rpc, BoolProperty, Rpc, RpcChaseUpdate, RpcReference, \
             RpcCopFineTracker, RpcReference, RpcReferences, RpcReferences, Rpc, Rpc, \
             RpcReferences, FloatProperty, Rpc, FloatProperty, Rpc, RpcReferences, RpcReference, \
             Rpc, Rpc, Rpc, RpcBoolUpdate, Rpc, Rpc, RpcReferences, Rpc, Rpc, Rpc, RpcReference, \
             Rpc, RpcReference, Rpc, RpcReference, Rpc, Rpc, Rpc, Rpc, RpcReference, I32Property, \
             RpcCopMapUpdate, Rpc, Rpc, RpcTargetVisibilityUpdate, FloatProperty, RpcReference, \
             I32Property",
        ),
        channels: [15, 17, 28, 39, 41, 43, 48, 55]
            .into_iter()
            .enumerate()
            .map(|(i, field)| {
                let target = if field == 28 {
                    scene(GAMEPLAY_SCENE, 4)
                } else {
                    scene(COPS, i % 3 + 1)
                };
                (field, target)
            })
            .collect(),
    };
    let illegal = Layout {
        asset: asset(3404, 2),
        bus_count: 2,
        kinds: kinds(
            "Root, Rpc, Rpc, Rpc, RpcBool, RpcReferences, RpcReferences, RpcReference, RpcBool, \
             RpcReferences, RpcReferences, FloatProperty, FloatProperty, FloatProperty, \
             FloatProperty, FloatProperty, FloatProperty, FloatProperty, FloatProperty",
        ),
        channels: BTreeMap::from([(7, scene(COPS, 4))]),
    };
    let plb = |local, channels: &[usize]| Layout {
        asset: asset(3404, local),
        bus_count: 1,
        kinds: std::iter::once(Kind::Root)
            .chain(channels.iter().map(|_| Kind::RpcReference))
            .collect(),
        channels: channels
            .iter()
            .enumerate()
            .map(|(i, &field)| (i + 1, Target::Mode { field }))
            .collect(),
    };
    Ghosts {
        scene_key: COPS,
        catalog: vec![(3392, 5), (3399, 1), (3404, 4), (3424, 1)],
        mode,
        manager: [
            (GAMEPLAY_SCENE, 1),
            (GAMEPLAY_SCENE, 2),
            (GAMEPLAY_SCENE, 3),
        ],
        illegal_activity: illegal,
        roadblock_collision: plb(3, &[]),
        stats: plb(0, &[42, 47, 44, 45]),
        vfx: plb(1, &[42, 46]),
        busted: Layout {
            asset: asset(3424, 0),
            bus_count: 1,
            kinds: kinds("SequenceRoot, RpcOptionalReference, Rpc, RpcReference, RpcReference"),
            channels: BTreeMap::from([
                (3, Target::Mode { field: 20 }),
                (4, Target::Mode { field: 21 }),
            ]),
        },
    }
}

/// A world with the Gameplay scene and the Cops sub-level, a pursued player
/// and a second participant standing in for the cop.
pub(crate) fn world() -> (Players, u16, u16) {
    let mut world = Players::default();
    let mut participants = Vec::new();
    for connection in [1, 2] {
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
        participants.push(world.join(connection, 100, player.id).unwrap().unwrap().id);
    }
    let profile = sublevel::Profile::new(
        false,
        &std::iter::once(sublevel::Kind::Noop)
            .chain(std::iter::repeat_n(sublevel::Kind::Rpc, 6))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let keys = [GAMEPLAY_SCENE, COPS];
    let scenes =
        sublevel::Content::new(keys.iter().map(|&k| (k, profile.clone())).collect()).unwrap();
    let creations = keys
        .iter()
        .enumerate()
        .map(|(i, &key)| {
            sublevel::ordinary::creation(
                i as u16 + 1,
                key,
                None,
                Serial::new(0).unwrap(),
                &sublevel::ordinary::unpopulated(&profile).unwrap(),
                &scenes,
            )
            .unwrap()
        })
        .collect();
    world.create_scenes(&[1, 2], creations, &scenes).unwrap();
    (world, participants[0], participants[1])
}

fn entity(record: &Record) -> &[Initial] {
    match &record.initial {
        Some(RecordInitial::Entity { fields, .. }) => fields,
        other => panic!("{other:?}"),
    }
}

/// The creation, a heat change, a fine, the activation fire, the cooldown
/// map and the end, as the official drag ep2 rows send them.
#[test]
fn carriers_create_change_call_fire_and_delete_the_pursuit_ghosts() {
    let content = Content::new(ghosts()).unwrap();
    let (mut players, pursued, cop) = world();
    let mut live = Live::default();
    let context = Context {
        pursued,
        cops: &[cop],
        others: &[pursued],
        seconds: 823.681,
    };
    let mut out = Out::default();
    let send = |players: &mut Players, live: &mut Live, out: &mut Out, carrier: Carrier| {
        content
            .apply(players, live, &context, &carrier, out)
            .unwrap();
    };
    send(
        &mut players,
        &mut live,
        &mut out,
        Carrier::Create(Ghost::IllegalActivity),
    );
    send(
        &mut players,
        &mut live,
        &mut out,
        Carrier::CreateMode(ModeCreation {
            pursued,
            cop,
            chase_flag: false,
            snapshot: super::super::Snapshot {
                values: [1, 0, 4],
                entries: vec![(Action::from_wire(10).unwrap(), 195)],
            },
        }),
    );
    for ghost in [Ghost::RoadblockCollision, Ghost::Stats, Ghost::Vfx] {
        send(&mut players, &mut live, &mut out, Carrier::Create(ghost));
    }
    assert_eq!(out.records.len(), 5);
    let mode = live.ids[&Ghost::Mode];
    // The plb: Cops sub-level, the lists and Booleans of the official one.
    let plb = entity(&out.records[0]);
    assert!(matches!(plb[0], Initial::Root { reference, .. } if reference == pursued));
    assert!(matches!(&plb[5], Initial::RpcReferences { references, .. } if references == &[cop]));
    assert!(
        matches!(&plb[9], Initial::RpcReferences { references, .. } if references == &[pursued])
    );
    assert!(matches!(plb[4], Initial::RpcBool { value: true, .. }));
    // The mode: its creation changes ride in the creation record.
    let RecordUpdate::Entity { fields, .. } = &out.records[1].update else {
        panic!()
    };
    assert_eq!(
        fields[14],
        Some(Update::Chase(ChaseUpdate {
            value: Some(1),
            participant: Some(pursued),
            flag: Some(false)
        }))
    );
    assert_eq!(fields[16], Some(Update::CopFineTracker(Some(1))));
    assert_eq!(fields[50], Some(Update::CopMap(Some(vec![cop, pursued]))));
    assert!(matches!(&entity(&out.records[1])[16],
        Initial::RpcCopFineTracker { snapshot, .. } if snapshot.entries == [(10, 1, 195)]));
    // The stats plb's channels are mode selectors 36, 41, 38, 39.
    let stats = entity(&out.records[3]);
    let targets: Vec<_> = stats[1..]
        .iter()
        .map(|f| match f {
            Initial::RpcReference {
                reference,
                target_selector,
                ..
            } => (*reference, *target_selector),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(targets, [(mode, 36), (mode, 41), (mode, 38), (mode, 39)]);
    send(&mut players, &mut live, &mut out, Carrier::Heat(2));
    send(
        &mut players,
        &mut live,
        &mut out,
        Carrier::Fine {
            action: 4,
            amount: 150,
        },
    );
    send(
        &mut players,
        &mut live,
        &mut out,
        Carrier::Logic {
            ghost: Ghost::Mode,
            entity: 2,
            events: vec![36],
        },
    );
    send(&mut players, &mut live, &mut out, Carrier::CopMap(vec![]));
    let HostRpc::GameMode(fine) = &out.calls[0] else {
        panic!()
    };
    assert_eq!((fine.target, fine.selector, fine.method), (mode, 12, 0));
    assert_eq!(fine.encode().unwrap().len(), 214);
    assert!(matches!(&out.calls[1],
        HostRpc::Event(f) if f.target == EntityRef { ghost: mode, entity: 2 } && f.events.as_slice() == [36]));
    // Result tags are dropped: the busted sequence is not modelled.
    send(
        &mut players,
        &mut live,
        &mut out,
        Carrier::ResultTag {
            words: [1, 2],
            tag: 1,
        },
    );
    assert_eq!(out.dropped, 1);
    for ghost in [
        Ghost::RoadblockCollision,
        Ghost::IllegalActivity,
        Ghost::Stats,
        Ghost::Vfx,
        Ghost::Mode,
    ] {
        send(&mut players, &mut live, &mut out, Carrier::Delete(ghost));
    }
    assert!(live.ids.is_empty());
    assert_eq!(out.deleted.len(), 5);
    assert!(players.objects().get(mode).is_none());
}

#[test]
fn a_mode_carrier_without_the_mode_refuses_and_selectors_skip_properties() {
    let content = Content::new(ghosts()).unwrap();
    let (mut players, pursued, cop) = world();
    let mut live = Live::default();
    let context = Context {
        pursued,
        cops: &[cop],
        others: &[],
        seconds: 1.,
    };
    let mut out = Out::default();
    assert_eq!(
        content.apply(
            &mut players,
            &mut live,
            &context,
            &Carrier::Heat(1),
            &mut out
        ),
        Err(Error::UnknownObject)
    );
    let mode = &content.ghosts.mode.kinds;
    assert_eq!(selector(mode, 16), Ok(12));
    assert_eq!(selector(mode, 42), Ok(36));
    assert_eq!(selector(mode, 20), Ok(16));
    assert_eq!(selector(mode, 57), Err(Error::Bound));
}

/// The installation's pursuit hosting prepares (gated on
/// `AFTERHOURS_GAME_DIR`): its rules, timings and the ghosts' codec.
#[test]
fn the_installed_pursuit_hosting_prepares() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = nfs_content::assets::AssetIndex::open(
        std::path::Path::new(&dir),
        &nfs_content::Options::default(),
    )
    .unwrap();
    let hosting = super::super::Hosting::prepare(&mut index).unwrap();
    assert_eq!(
        selector(&hosting.wire.ghosts.mode.kinds, FINE_FIELD),
        Ok(12)
    );
    assert_eq!(hosting.wire.ghosts.mode.channels.len(), 8);
}

/// A whole surrendered pursuit (E1026 ep4 inputs) through the session and
/// this wire layer: every carrier of every frame applies, from the
/// creation to the mode's deletion on the client call, and a second
/// pursuit can then be created on a fresh `Live`.
#[test]
fn a_surrendered_session_applies_from_creation_to_deletion() {
    use super::super::session::{ClientInput, SURRENDER_ENTITY, SURRENDER_EVENT, Session, Start};
    let content = Content::new(ghosts()).unwrap();
    let (mut players, pursued, cop) = world();
    let start = |now| {
        Session::start(Start {
            rules: super::super::tests::rules(),
            timings: nfs_content::pursuit::EscapeTimings {
                time_hidden_until_cooldown: 4.0,
                time_before_cooldown_allowed: 5.0,
                min_spotted_time: 0.5,
                max_spotted_time: 3.0,
                surrender_request_min_time: 5.0,
                surrender_request_max_time: 7.0,
                min_surrender_prompt_time: 4.0,
                bust_time: 4.0,
                bust_escape_time: 2.0,
                busting_enabled: false,
            },
            now,
            pursued,
            cop,
            chase_flag: false,
            range: nfs_content::pursuit::HeatRange::new(0, 4).unwrap(),
            remembered: &[],
            active: None,
            plb: false,
        })
        .unwrap()
    };
    let apply = |players: &mut Players, live: &mut Live, carriers: &[(f64, Carrier)]| {
        let mut out = Out::default();
        for (at, carrier) in carriers {
            let context = Context {
                pursued,
                cops: &[cop],
                others: &[],
                seconds: *at,
            };
            content
                .apply(players, live, &context, carrier, &mut out)
                .unwrap_or_else(|e| panic!("{carrier:?}: {e:?}"));
        }
        out
    };
    let (mut session, created) = start(10.0);
    let mut live = Live::default();
    apply(&mut players, &mut live, &created);
    let inputs = [
        (
            12.118,
            ClientInput::Logic {
                entity: SURRENDER_ENTITY,
                event: SURRENDER_EVENT,
            },
        ),
        (13.318, ClientInput::ModeRoot { method: 0 }),
    ];
    let mut next = 0;
    for tick in 101..=140 {
        let now = f64::from(tick) / 10.0;
        let mut batch = vec![];
        while next < inputs.len() && inputs[next].0 <= now {
            batch.push(inputs[next]);
            next += 1;
        }
        let frame = session.frame(now, &batch).unwrap();
        apply(&mut players, &mut live, &frame.carriers);
    }
    assert!(session.finished());
    assert!(live.ids.is_empty(), "{:?}", live.ids);
    let (_, created) = start(20.0);
    let mut again = Live::default();
    apply(&mut players, &mut again, &created);
    assert_eq!(again.ids.len(), 5);
}
