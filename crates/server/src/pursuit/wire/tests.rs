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
            kinds: kinds(
                "SequenceRoot, RpcOptionalReference, RpcPursuitResult, RpcReference, RpcReference",
            ),
            channels: BTreeMap::from([
                (3, Target::Mode { field: 20 }),
                (4, Target::Mode { field: 21 }),
            ]),
        },
        // The Gameplay scene's sequence manager (official selector 2).
        sequence_manager: (GAMEPLAY_SCENE, 3),
        // The busted state's input lock (official (1, 3404, 65), [Root]).
        lock: Layout {
            asset: Asset {
                bundle: 1,
                type_id: 3404,
                local_index: 65,
            },
            bus_count: 1,
            kinds: vec![Kind::Root],
            channels: BTreeMap::new(),
        },
        lock_catalog: vec![(3392, 29), (3399, 1), (3404, 76), (3424, 2)],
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

pub(crate) fn assert_opening_chase_state(carriers: &[(f64, Carrier)], expected: [bool; 3]) {
    let (mut players, pursued, cop) = world();
    let content = Content::new(ghosts()).unwrap();
    let mut live = Live::default();
    let mut out = Out::default();
    let context = Context {
        pursued,
        cops: &[cop],
        others: &[],
        seconds: 0.0,
    };
    for (at, carrier) in carriers {
        content
            .apply_at(&mut players, &mut live, &context, carrier, *at, &mut out)
            .unwrap();
    }
    let record = out
        .records
        .iter()
        .find(|r| r.id == live.ids[&Ghost::Mode])
        .unwrap();
    let RecordUpdate::Entity {
        fields: changes, ..
    } = &record.update
    else {
        panic!()
    };
    for (field, value) in [9, 10, 12].into_iter().zip(expected) {
        assert_eq!(
            entity(record)[field],
            Initial::BoolProperty(Some(value)),
            "initial field {field}"
        );
        assert!(
            !matches!(changes[field], Some(Update::BoolProperty(Some(_)))),
            "redundant update to field {field}"
        );
    }
}

/// The creation, a heat change, a fine, the activation fire, the cooldown
/// map and the end, as the official drag ep2 rows send them.
// Spec: PUR-WIRE-NEW-002 (partly: the creation's visibility map is not asserted)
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
            far_cops: 1,
            pursued,
            cop,
            chase_flag: false,
            prompt_shown: false,
            surrender_available: true,
            chase_active: false,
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
    // Both scene notifications require live objects. A missing officer
    // cannot leave just the first (mode attachment) queued.
    let missing_officer = Carrier::Started {
        officer: 8191,
        reason: Action::Racing,
    };
    assert!(
        content
            .apply(
                &mut players,
                &mut live,
                &context,
                &missing_officer,
                &mut out
            )
            .is_err()
    );
    assert!(out.calls.is_empty());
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
    // A result tag update with no busted sequence is dropped (police-r10
    // fix0: never a session failure).
    let records = out.records.len();
    content
        .apply(
            &mut players,
            &mut live,
            &context,
            &Carrier::ResultTag {
                words: [1, 2],
                tag: 2,
            },
            &mut out,
        )
        .unwrap();
    assert_eq!((out.dropped, out.records.len()), (1, records));
    out.dropped = 0;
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
    let started = Carrier::Started {
        officer: cop,
        reason: Action::Racing,
    };
    assert_eq!(
        content.apply(&mut players, &mut live, &context, &started, &mut out),
        Err(Error::UnknownObject)
    );
    assert!(out.calls.is_empty());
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
/// lane-wire: the participant-list calls on the wire as the official
/// outlaw-drag rows 44062/44156 send them: RpcReferences selectors 1
/// (escape) and 18 (cooldown) naming a participant, 163 bits each with
/// their five alignment bits; the cooldown timer's start on selector 20 at
/// 214 bits, its two f32 words the host clock's seconds and the length
/// (official `0x46414f77` 12371.866, `0x41200000` 10.0), its stop with no
/// argument; GameModeRoot methods 2/3/1/7 on selector 0, the host's
/// TargetVisibility methods 0/1 on selector 46; and field 14's count
/// alone. A participant the world no longer has is not named: the call is
/// dropped.
// Spec: PUR-WIRE-CNT-001 (partly: only the bare number 2, handed in directly; no join, drop or release is driven)
// Spec: PUR-WIRE-TMR-002 (partly: only the first row's clock time and length; that the clock is the one the creation carried is not asserted)
#[test]
fn list_calls_go_out_on_the_official_selectors() {
    use super::super::session::{List, ROOT_ADD, ROOT_END, ROOT_RELEASE, ROOT_REMOVE};
    let content = Content::new(ghosts()).unwrap();
    let (mut players, pursued, cop) = world();
    let mut live = Live::default();
    let context = Context {
        pursued,
        cops: &[cop],
        others: &[pursued],
        seconds: f64::from(f32::from_bits(0x4641_4f77)),
    };
    let mut out = Out::default();
    let send = |players: &mut Players, live: &mut Live, carrier: Carrier, out: &mut Out| {
        content
            .apply(players, live, &context, &carrier, out)
            .unwrap_or_else(|e| panic!("{carrier:?}: {e:?}"));
    };
    send(
        &mut players,
        &mut live,
        Carrier::Create(Ghost::IllegalActivity),
        &mut out,
    );
    send(
        &mut players,
        &mut live,
        Carrier::CreateMode(ModeCreation {
            far_cops: 1,
            pursued,
            cop,
            chase_flag: false,
            prompt_shown: false,
            surrender_available: true,
            chase_active: false,
            snapshot: super::super::Snapshot {
                values: [1, 0, 4],
                entries: vec![],
            },
        }),
        &mut out,
    );
    let records = out.records.len();
    let mut out = Out::default();
    for carrier in [
        Carrier::List {
            list: List::Escape,
            add: false,
            participant: pursued,
        },
        Carrier::List {
            list: List::Cooldown,
            add: true,
            participant: pursued,
        },
        Carrier::Timer(Some(10.0f32.to_bits())),
        Carrier::Timer(None),
        Carrier::Root {
            method: ROOT_ADD,
            participant: Some(cop),
        },
        Carrier::Listed {
            add: true,
            participant: cop,
        },
        Carrier::Root {
            method: ROOT_REMOVE,
            participant: Some(cop),
        },
        Carrier::Listed {
            add: false,
            participant: cop,
        },
        Carrier::List {
            list: List::Final,
            add: true,
            participant: cop,
        },
        Carrier::List {
            list: List::Busted,
            add: true,
            participant: cop,
        },
        Carrier::List {
            list: List::Evaded,
            add: true,
            participant: cop,
        },
        Carrier::List {
            list: List::Surrendered,
            add: true,
            participant: cop,
        },
        Carrier::Root {
            method: ROOT_END,
            participant: None,
        },
        Carrier::Root {
            method: ROOT_RELEASE,
            participant: None,
        },
        // Not in this world: dropped.
        Carrier::List {
            list: List::Final,
            add: false,
            participant: 4000,
        },
    ] {
        send(&mut players, &mut live, carrier, &mut out);
    }
    assert_eq!(out.dropped, 1);
    let mode = live.ids[&Ghost::Mode];
    let shapes: Vec<(u16, u16, u32, Option<u16>, usize)> = out
        .calls
        .iter()
        .map(|c| match c {
            HostRpc::GameMode(c) => (
                c.target,
                c.selector,
                c.method,
                c.reference,
                c.encode().unwrap().len(),
            ),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        shapes,
        [
            (mode, 1, 1, Some(pursued), 163),
            (mode, 18, 0, Some(pursued), 163),
            (mode, 20, 0, None, 214),
            (mode, 20, 1, None, 150),
            (mode, 0, 2, Some(cop), 163),
            (mode, 46, 0, Some(cop), 163),
            (mode, 0, 3, Some(cop), 163),
            (mode, 46, 1, Some(cop), 163),
            (mode, 14, 0, Some(cop), 163),
            (mode, 15, 0, Some(cop), 163),
            (mode, 21, 0, Some(cop), 163),
            (mode, 29, 0, Some(cop), 163),
            (mode, 0, 1, None, 150),
            (mode, 0, 7, None, 150),
        ]
    );
    let HostRpc::GameMode(timer) = &out.calls[2] else {
        panic!()
    };
    assert_eq!(
        timer.arguments,
        nfs_world::game_mode::Arguments::TimerStart {
            start: 0x4641_4f77,
            length: 0x4120_0000
        }
    );
    // Field 14's value alone.
    let mut out = Out::default();
    send(&mut players, &mut live, Carrier::ChaseCount(2), &mut out);
    let RecordUpdate::Entity { fields, .. } = &out.records[0].update else {
        panic!()
    };
    assert_eq!(
        fields[14],
        Some(Update::Chase(ChaseUpdate {
            value: Some(2),
            participant: None,
            flag: None
        }))
    );
    assert!(records > 0);
}

// Spec: PUR-SUR-END-003 (partly: checks removal after the client call, without checking that the mode persists until that call)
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
                loudhailer_busting_threshold: 0.6,
                busting_enabled: false,
                target_spot: nfs_content::pursuit::TargetSpot::INSTALLED,
                lost_sight: nfs_content::pursuit::LostSight::INSTALLED,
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

/// police-r10 decision 6, the busted result sequence on the wire (MRO ep2
/// row 30927, 608.949): created on the Gameplay scene with its manager
/// endpoint, the manager's live sequence count (0 here: none live), the
/// pursued as its participant and optional reference, and PursuitResult
/// `{[balance, total], 1}`; tag 2 at +6.004 and tag 4 with the host's Stop
/// at +11.999 (TimeInSummary 6.0, TimeInFine 6.0). The plb and the
/// sequence stay until the client completes the sequence (+12.041; deleted
/// +12.198), so at +13 neither is deleted.
// Spec: PUR-BST-SEQ-001 (partly: asserts the created result's balance 104732, fine 500 and phase 1; not that it follows the outcome, and neither example's pair.)
// Spec: PUR-BST-SEQ-002
#[test]
fn a_bust_creates_tags_and_stops_its_result_sequence() {
    use super::super::session::{Session, Start};
    use nfs_content::pursuit::Activation;
    let content = Content::new(ghosts()).unwrap();
    let (mut players, pursued, cop) = world();
    let (mut session, created) = Session::start(Start {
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
            loudhailer_busting_threshold: 0.6,
            busting_enabled: false,
            target_spot: nfs_content::pursuit::TargetSpot::INSTALLED,
            lost_sight: nfs_content::pursuit::LostSight::INSTALLED,
        },
        now: 10.0,
        pursued,
        cop,
        chase_flag: true,
        range: nfs_content::pursuit::HeatRange::new(0, 8).unwrap(),
        remembered: &[(Action::Racing, 0)],
        active: Some(Activation::IgnoredSurrender),
        plb: false,
    })
    .unwrap();
    let mut live = Live::default();
    let mut out = Out::default();
    let apply =
        |players: &mut Players, live: &mut Live, out: &mut Out, carriers: &[(f64, Carrier)]| {
            for (at, carrier) in carriers {
                let context = Context {
                    pursued,
                    cops: &[cop],
                    others: &[],
                    seconds: *at,
                };
                content
                    .apply(players, live, &context, carrier, out)
                    .unwrap_or_else(|e| panic!("{carrier:?}: {e:?}"));
            }
        };
    apply(&mut players, &mut live, &mut out, &created);
    let busted = session
        .decide(11.0, |p, now| p.busted(now, 104_732))
        .unwrap();
    apply(&mut players, &mut live, &mut out, &busted.carriers);
    let sequence = *live
        .ids
        .get(&Ghost::BustedSequence)
        .expect("the busted sequence");
    let record = players.objects().get(sequence).unwrap();
    let RecordInitial::Entity { fields, .. } = &record.initial else {
        panic!()
    };
    let gameplay = players.objects().scene(GAMEPLAY_SCENE).unwrap();
    assert!(matches!(&fields[0],
        Initial::SequenceRoot { manager, manager_selector: 2, sequence: 0, participants, stopping: false, .. }
            if *manager == gameplay && participants == &[pursued]));
    assert!(matches!(&fields[1],
        Initial::RpcOptionalReference { reference: Some(r), .. } if *r == pursued));
    assert!(matches!(&fields[2],
        Initial::RpcPursuitResult { snapshot, .. } if snapshot.words == [104_732, 500] && snapshot.tag == 1));
    let mut tags = Vec::new();
    let mut stops = Vec::new();
    for tick in 111..=230 {
        let now = f64::from(tick) / 10.0;
        let calls = out.calls.len();
        let records = out.records.len();
        let frame = session.frame(now, &[]).unwrap();
        apply(&mut players, &mut live, &mut out, &frame.carriers);
        for record in &out.records[records..] {
            if record.id == sequence
                && let RecordUpdate::Entity { fields, .. } = &record.update
                && let Some(Some(Update::PursuitResult(update))) = fields.get(2)
            {
                tags.push((now, update.tag, update.words));
            }
        }
        for call in &out.calls[calls..] {
            if let HostRpc::SequenceStop(stop) = call {
                stops.push((now, stop.sequence));
            }
        }
    }
    assert_eq!(tags, [(17.0, Some(2), None), (23.0, Some(4), None)]);
    assert_eq!(stops, [(23.0, sequence)]);
    // No end row without the client's completion (within the bound).
    assert!(live.ids.contains_key(&Ghost::IllegalActivity));
    assert!(live.ids.contains_key(&Ghost::BustedSequence));
}

/// police-r10 fix0 (review): a world with no Gameplay sequence manager
/// drops the busted result sequence, its tags and its Stop (counted in
/// `Out::dropped`). An error here made `advance_pursuit` disable pursuits
/// for the whole session; before police-r10 the tags were dropped too.
/// Both halves of the missing manager (police-r10 fix1 review): no
/// Gameplay scene at all, and a Gameplay scene whose sequence-manager
/// field is not an RPC endpoint (field 0, the scene's Noop) or does not
/// exist (field 99).
#[test]
fn a_bust_without_the_sequence_manager_drops_its_result_sequence() {
    let no_scene = (Players::default(), 2, 3, (GAMEPLAY_SCENE, 3));
    let (with_scene, pursued, cop) = world();
    let mut results = Vec::new();
    for (label, (mut players, pursued, cop, sequence_manager)) in [
        ("no Gameplay scene", no_scene),
        (
            "Gameplay scene, Noop field",
            (with_scene.clone(), pursued, cop, (GAMEPLAY_SCENE, 0)),
        ),
        (
            "Gameplay scene, no such field",
            (with_scene, pursued, cop, (GAMEPLAY_SCENE, 99)),
        ),
    ] {
        let mut layout = ghosts();
        layout.sequence_manager = sequence_manager;
        let content = Content::new(layout).unwrap();
        assert_eq!(
            players.objects().scene(GAMEPLAY_SCENE).is_some(),
            label != "no Gameplay scene",
            "{label}"
        );
        let records = players.objects().len();
        let mut live = Live::default();
        let mut out = Out::default();
        let cops = [cop];
        let context = Context {
            pursued,
            cops: &cops,
            others: &[],
            seconds: 11.0,
        };
        // Every case is judged, so a failure names each case that fails.
        let errors: Vec<String> = [
            Carrier::CreateSequence {
                words: [104_732, 500],
                tag: 1,
            },
            Carrier::ResultTag {
                words: [104_732, 500],
                tag: 2,
            },
            Carrier::StopSequence,
        ]
        .iter()
        .filter_map(|carrier| {
            content
                .apply(&mut players, &mut live, &context, carrier, &mut out)
                .err()
                .map(|e| format!("{carrier:?}: {e:?}"))
        })
        .collect();
        results.push((
            label,
            errors,
            out.dropped,
            out.records.len() + out.calls.len() + live.ids.len(),
            players.objects().len().abs_diff(records),
        ));
    }
    assert_eq!(
        results,
        [
            ("no Gameplay scene", vec![], 3, 0, 0),
            ("Gameplay scene, Noop field", vec![], 3, 0, 0),
            ("Gameplay scene, no such field", vec![], 3, 0, 0),
        ]
    );
}

/// The client's completion of the stopped busted sequence brings the end
/// row: Chase 0, the plb and the sequence deleted (MRO row 31569,
/// +12.198, after the completion at +12.041); a completion before the Stop
/// changes nothing, and with no completion the end row goes after
/// `COMPLETION_WAIT` (CONSTRUCTED bound).
// Spec: PUR-BST-END-001 (partly: asserts the deletion of the offence tracker and the result on the completion; the handbrake order, the lock and the list moves are not asserted.)
#[test]
fn the_busted_end_row_follows_the_clients_completion() {
    use super::super::session::{COMPLETION_WAIT, ClientInput, Session, Start, Taken};
    use nfs_content::pursuit::Activation;
    let start = || {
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
                loudhailer_busting_threshold: 0.6,
                busting_enabled: false,
                target_spot: nfs_content::pursuit::TargetSpot::INSTALLED,
                lost_sight: nfs_content::pursuit::LostSight::INSTALLED,
            },
            now: 10.0,
            pursued: 2,
            cop: 3,
            chase_flag: true,
            range: nfs_content::pursuit::HeatRange::new(0, 8).unwrap(),
            remembered: &[(Action::Racing, 0)],
            active: Some(Activation::IgnoredSurrender),
            plb: false,
        })
        .unwrap()
        .0
    };
    let end_row = |carriers: &[(f64, Carrier)]| {
        carriers
            .iter()
            .any(|(_, c)| *c == Carrier::Delete(Ghost::IllegalActivity))
    };
    let mut session = start();
    session.decide(11.0, |p, now| p.busted(now, 1000)).unwrap();
    let early = session
        .frame(12.0, &[(12.0, ClientInput::SequenceCompleted)])
        .unwrap();
    assert_eq!(early.inputs, [Ok(Taken::Ignored)]);
    assert!(!end_row(&early.carriers));
    let stop = session.frame(23.0, &[]).unwrap();
    assert!(
        stop.carriers
            .iter()
            .any(|(_, c)| *c == Carrier::StopSequence)
    );
    assert!(!end_row(&stop.carriers));
    let done = session
        .frame(23.1, &[(23.042, ClientInput::SequenceCompleted)])
        .unwrap();
    assert_eq!(done.inputs, [Ok(Taken::Completed)]);
    assert!(end_row(&done.carriers));
    assert!(
        done.carriers
            .iter()
            .any(|(_, c)| *c == Carrier::Delete(Ghost::BustedSequence))
    );
    // A completion in the frame where the Stop falls due, with no frame
    // between the Stop's time and the completion (a server tick off the
    // 50 ms grid): the clock runs to the completion first, so the Stop
    // goes and the completion ends it (police-r10 fix0 review; before,
    // it was ignored and the end row waited for `COMPLETION_WAIT`).
    // DEFENSIVE, not an observed case: under the INFERRED trigger the
    // client completes only after it has received the Stop, so its
    // completion cannot reach the server before the frame that sends the
    // Stop, and no capture shows one that does.
    let mut session = start();
    session.decide(11.0, |p, now| p.busted(now, 1000)).unwrap();
    assert!(
        !session
            .frame(22.98, &[])
            .unwrap()
            .carriers
            .iter()
            .any(|(_, c)| *c == Carrier::StopSequence)
    );
    let late = session
        .frame(23.07, &[(23.02, ClientInput::SequenceCompleted)])
        .unwrap();
    assert_eq!(late.inputs, [Ok(Taken::Completed)]);
    let stop = late
        .carriers
        .iter()
        .position(|(_, c)| *c == Carrier::StopSequence)
        .expect("the Stop");
    assert!(end_row(&late.carriers[stop..]));
    // No completion: the bound.
    let mut session = start();
    session.decide(11.0, |p, now| p.busted(now, 1000)).unwrap();
    session.frame(23.0, &[]).unwrap();
    assert!(!end_row(
        &session
            .frame(23.0 + COMPLETION_WAIT - 0.1, &[])
            .unwrap()
            .carriers
    ));
    assert!(end_row(
        &session.frame(23.0 + COMPLETION_WAIT, &[]).unwrap().carriers
    ));
}

pub(crate) fn pursuit_codec() -> nfs_world::replication::entity::creation::Content {
    Content::new(ghosts()).unwrap().codec
}
