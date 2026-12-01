// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A Restart's committed and published membership views (restart-rest
//! SPEC §5 changes 1-4 and 7-8, §6.1 tests 1-4, 8-12) on constructed content:
//! the startup scene of `restart::configure`, constructed presentation
//! spawners shaped like the installed lists, one constructed spot program.
use super::restart::{Sent, configure, garage_zone, step, zone_pass};
use super::*;
use nfs_content::events::discovery::{Endpoint as Site, volumes::Binding};
use nfs_content::participant_logic::{Channel, Field, Layout, Owner};
use nfs_world::participants::{Call, Stage, membership::Operation};
use nfs_world::replication::entity::{self, creation::Asset};

const STARTUP: u32 = 996;

/// Constructed spawner lists in the installed shape (SPEC §3): the input lock
/// and the loading screen on {L6 Teleporting 77, Check For Player 83, Wait for
/// rendering 78}; voice suppression adds L7 Leave World Sequence 85 and L6
/// Arrive 79; one Alive-gated logic on Alive 2.
const LISTS: [&[usize]; 4] = [&[77, 83, 78], &[77, 83, 78], &[85, 77, 83, 78, 79], &[2]];
const LOCK: usize = 0;
const LOADING: usize = 1;
const VOIP: usize = 2;
const ALIVE: usize = 3;

fn endpoint(h: &Harness, field: usize) -> Endpoint {
    let (scene, selector) = h.world().scene_endpoint(STARTUP, field).unwrap();
    let serial = event_logic::call(h.world(), scene, selector, 0, None, Arguments::None)
        .unwrap()
        .serial;
    Endpoint {
        scene,
        selector,
        serial,
    }
}

fn spot() -> Site {
    Site {
        scene_key: fixture::GAMEPLAY,
        serializer: 4,
    }
}

/// One spot volume whose program reads Alive, optionally less a held mode.
fn spot_volumes(held: Option<u32>) -> crate::prologue::volumes::WorldVolumes {
    let alive = serde_json::json!({"Fact": {"States": [{"scene_key": STARTUP, "serializer": 2}]}});
    let ops = match held {
        None => serde_json::json!([alive]),
        Some(category) => serde_json::json!([
            alive,
            {"Fact": {"GameMode": {"categories": [category], "all": false}}},
            {"Combine": ["Difference", 0, 1]}
        ]),
    };
    crate::prologue::volumes::WorldVolumes {
        spots: BTreeSet::from([spot()]),
        spot_memberships: vec![Binding {
            endpoint: spot(),
            program: serde_json::from_value(
                serde_json::json!({"ops": ops, "ranges": [], "empty_sets": []}),
            )
            .unwrap(),
        }],
        driving_order: vec![spot()],
        ..Default::default()
    }
}

/// The startup membership owner with the four constructed spawners, and the
/// participants in Alive in both views (staged by the next pass).
fn membership(
    h: &mut Harness,
    volumes: crate::prologue::volumes::WorldVolumes,
    participants: &[u16],
) -> [Asset; 4] {
    let assets = [10, 11, 12, 13].map(|type_id| Asset {
        bundle: 32,
        type_id,
        local_index: 0,
    });
    let mut content = crate::prologue::membership::Content::for_test(STARTUP, 1..117);
    for (asset, states) in assets.iter().zip(LISTS) {
        content = content.with_test_presentation(
            Layout {
                asset: *asset,
                catalog: vec![(asset.type_id.into(), 1)],
                scene_content_key: STARTUP,
                owner: Owner::Scene,
                bus_count: 1,
                fields: vec![
                    Field {
                        kind: entity::Kind::Root,
                        channel: None,
                    },
                    Field {
                        kind: entity::Kind::RpcReference,
                        channel: Some(Channel::Scene {
                            content_key: STARTUP,
                            serializer: 1,
                        }),
                    },
                ],
            },
            states,
        );
    }
    let (_, _, items) = crate::vehicle_content::tests::fixture();
    let mut story = crate::prologue::Content::for_test(
        Arc::new(items),
        Asset {
            bundle: 30,
            type_id: 8,
            local_index: 0,
        },
        nfs_world::sequences::Component {
            scene_key: fixture::GAMEPLAY,
            index: 3,
        },
    );
    story.membership = Some(content);
    story.volumes = volumes;
    h.listener.prologue = Some(Arc::new(story));
    h.listener.world_volumes =
        crate::net::players::prologue::volumes::State::normal_for_tests(participants);
    h.listener.participants.take_state_operations().unwrap();
    h.listener.participants.take_published_operations().unwrap();
    let alive = endpoint(h, 2);
    for &participant in participants {
        h.listener.participants.state_operation(Operation::Enter {
            participant,
            state: alive,
        });
    }
    // Both sessions exist before the first projection, as after a login.
    let mut players = h.listener.players.clone();
    let mut lifecycle = h.listener.participants.clone();
    let staged = h
        .listener
        .stage_scene_membership(&mut players, &mut lifecycle)
        .unwrap();
    h.listener.players = players;
    h.listener.participants = lifecycle;
    h.listener.scene_membership = staged.session;
    h.listener.published_membership = staged.published;
    assets
}

fn ghost(h: &Harness, asset: Asset) -> Option<u16> {
    h.world().iter().find_map(|(id, object)| {
        matches!(&object.initial, nfs_world::replication::Initial::Entity { prefix, .. }
            if prefix.asset == asset)
        .then_some(id)
    })
}

fn committed(h: &Harness, p: u16, field: u16) -> bool {
    h.listener
        .scene_membership
        .as_ref()
        .unwrap()
        .contains(field, p)
}

fn published(h: &Harness, p: u16, field: u16) -> bool {
    h.listener
        .published_membership
        .as_ref()
        .unwrap()
        .contains(field, p)
}

/// The startup states a participant is in, in one view.
fn states(h: &Harness, p: u16, published_view: bool) -> Vec<u16> {
    [2, 115, 85, 77, 83, 78, 79]
        .into_iter()
        .filter(|&f| {
            if published_view {
                published(h, p, f)
            } else {
                committed(h, p, f)
            }
        })
        .collect()
}

fn calls(sent: &Sent) -> &[HostRpc] {
    match sent {
        Sent::Rpc(rpc) => std::slice::from_ref(rpc),
        Sent::Entry(calls) => calls,
        Sent::Section(_) => &[],
    }
}

fn startup_call(h: &Harness, sent: &Sent, p: u16, field: usize, call: Call) -> bool {
    let e = endpoint(h, field);
    calls(sent).iter().any(|rpc| {
        matches!(rpc, HostRpc::Participant(n)
            if n.participant == p && n.call == call
                && (n.endpoint.scene, n.endpoint.selector) == (e.scene, e.selector))
    })
}

fn spot_call(h: &Harness, sent: &Sent, p: u16, method: u32) -> bool {
    let (scene, selector) = h
        .world()
        .scene_endpoint(spot().scene_key, spot().serializer)
        .unwrap();
    calls(sent).iter().any(|rpc| {
        matches!(rpc, HostRpc::GameMode(c)
            if (c.target, c.selector) == (scene, selector)
                && c.reference == Some(p) && c.method == method)
    })
}

fn start_volume(sent: &Sent, p: u16, subscribe: bool) -> bool {
    calls(sent).iter().any(|rpc| {
        matches!(rpc, HostRpc::WorldActivation(n) if n.participant == Some(p)
        && match n.call {
            world_activation::Call::Subscribe { .. } => subscribe,
            world_activation::Call::Unsubscribe => !subscribe,
            _ => false,
        })
    })
}

fn created(sent: &[Sent], id: u16) -> Option<usize> {
    sent.iter().position(|s| {
        matches!(s, Sent::Section(s) if s.records.iter().any(|r| r.id == id && r.initial.is_some()))
    })
}

/// A whole Restart in flush order, one pass per 100 ms with the client's
/// replies, from the choice at 5000 to free roam. Returns each pass's time
/// and what the session took in it.
fn restart(h: &mut Harness) -> Vec<(u64, Vec<Sent>)> {
    let p = h.participant;
    let target = h.race().logics[&Logic::Restart];
    let mut passes = vec![(5000, step(h, 5000, vec![logic(RESTART, target)]))];
    passes.push((5100, step(h, 5100, vec![])));
    let leave = h.leave();
    passes.push((5200, step(h, 5200, vec![leave])));
    for now in [5300, 5400, 5500, 5600] {
        passes.push((now, step(h, now, vec![])));
    }
    h.listener.due_teleport(5600).unwrap();
    h.listener.teleport_sent();
    let x = h.listener.participants.exit_bindings().unwrap();
    let ack = rpc(&[x.state_77.scene, p], x.state_77.selector, 3, &[(0, 7)]);
    passes.push((5650, step(h, 5650, vec![ack])));
    let ready = rpc(
        &[x.ready_request.scene, p],
        x.ready_request.selector,
        0,
        &[(0, 7)],
    );
    passes.push((5700, step(h, 5700, vec![ready])));
    let sequence = h
        .world()
        .iter()
        .filter(|(_, o)| initial_root(&o.initial).is_some_and(|(_, ps, _)| ps.contains(&p)))
        .map(|(id, _)| id)
        .max()
        .unwrap();
    passes.push((5800, step(h, 5800, vec![h.completed(sequence)])));
    for now in [5900, 6000, 6100] {
        passes.push((now, step(h, now, vec![])));
    }
    passes
}

fn at(passes: &[(u64, Vec<Sent>)], now: u64) -> &[Sent] {
    &passes.iter().find(|(t, _)| *t == now).unwrap().1
}

/// SPEC restart-rest §6.1 test 1 (R2, D1; E994 row 7001, E1023 restart 4
/// row 188179): the choice commits the path to L6 Teleporting, so its pass
/// creates the input lock, the loading screen and the voice suppression and
/// deletes the Alive-gated logic, with no STARTUP call and no stage change.
#[test]
fn restart_choice_pass_spawns_lock_loading_and_voip_from_committed_membership() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let assets = membership(&mut h, Default::default(), &[p]);
    step(&mut h, 4900, vec![]);
    let alive = ghost(&h, assets[ALIVE]).expect("Alive-gated logic");
    assert!(assets[..ALIVE].iter().all(|a| ghost(&h, *a).is_none()));
    let target = h.race().logics[&Logic::Restart];
    let chosen = step(&mut h, 5000, vec![logic(RESTART, target)]);
    for which in [LOCK, LOADING, VOIP] {
        let id = ghost(&h, assets[which]).unwrap();
        assert!(created(&chosen, id).is_some(), "{which} in the choice pass");
    }
    assert!(ghost(&h, assets[ALIVE]).is_none());
    assert!(
        chosen
            .iter()
            .any(|s| matches!(s, Sent::Section(s) if s.deleted.contains(&alive)))
    );
    assert!(
        !chosen
            .iter()
            .any(|s| calls(s).iter().any(|rpc| matches!(rpc,
            HostRpc::Participant(n) if n.participant == p
                && n.endpoint.scene == endpoint(&h, 2).scene))),
        "no STARTUP call at the choice"
    );
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    assert_eq!(states(&h, p, false), [77]);
    assert_eq!(states(&h, p, true), [2], "nothing published yet");
    assert!(h.listener.event_state.restart_chosen(p));
}

/// SPEC restart-rest §6.1 test 2 (R4: fades [1],[2] no earlier than the
/// LoadingScreen creation, E994 4/4): the loading screen's creation section
/// goes before the InWorldTeleport presentation's fade events.
#[test]
fn restart_loading_screen_goes_no_later_than_the_fade_events() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let assets = membership(&mut h, Default::default(), &[p]);
    step(&mut h, 4900, vec![]);
    let target = h.race().logics[&Logic::Restart];
    let chosen = step(&mut h, 5000, vec![logic(RESTART, target)]);
    let loading = created(&chosen, ghost(&h, assets[LOADING]).unwrap()).unwrap();
    let fades = chosen
        .iter()
        .position(|s| {
            matches!(s, Sent::Entry(calls) if calls.iter().any(|rpc|
                matches!(rpc, HostRpc::Event(fire) if fire.event() == 22)))
        })
        .expect("fade events");
    assert!(loading < fades, "{loading} {fades}");
}

/// SPEC restart-rest §6.1 tests 3 and 8 (R10, R11, R3; E994 3/3 leaves and
/// arrivals, E1023 5/5): the projections read the published view, so the
/// Alive-gated spot leaves after STARTUP c2 m1 and comes back after c2 m0,
/// the start area leaves between c85 m0 and c85 m1 and comes back between
/// c79 m1 and c2 m0; the presentation follows the committed view: lock and
/// loading go with the ready pass (c78 m1, c79 m0), voice suppression and
/// the Alive-gated logic change in the arrival's completion pass (c79 m1).
#[test]
fn restart_volume_families_follow_the_published_startup_calls() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let assets = membership(&mut h, spot_volumes(None), &[p]);
    let before = step(&mut h, 4900, vec![]);
    assert!(before.iter().any(|s| spot_call(&h, s, p, 0)), "spot joined");
    let passes = restart(&mut h);
    let flat: Vec<(u64, &Sent)> = passes
        .iter()
        .flat_map(|(t, sent)| sent.iter().map(move |s| (*t, s)))
        .collect();
    let first = |what: &dyn Fn(&Sent) -> bool| {
        flat.iter()
            .position(|(_, s)| what(s))
            .unwrap_or_else(|| panic!("missing in {flat:#?}"))
    };
    let free_leave = first(&|s| startup_call(&h, s, p, 2, Call::Leave));
    let spot_leave = first(&|s| spot_call(&h, s, p, 1));
    let leave_world = first(&|s| startup_call(&h, s, p, 85, Call::Enter));
    let area_exit = first(&|s| start_volume(s, p, false));
    let teleporting = first(&|s| startup_call(&h, s, p, 77, Call::Enter));
    let arrived = first(&|s| startup_call(&h, s, p, 79, Call::Leave));
    let area_enter = flat
        .iter()
        .enumerate()
        .position(|(i, (_, s))| i > arrived && start_volume(s, p, true))
        .expect("start area back");
    let free_enter = first(&|s| startup_call(&h, s, p, 2, Call::Enter));
    let spot_join = flat
        .iter()
        .enumerate()
        .position(|(i, (_, s))| i > free_leave && spot_call(&h, s, p, 0))
        .expect("spot back");
    assert!(
        free_leave < spot_leave
            && spot_leave < leave_world
            && leave_world < area_exit
            && area_exit < teleporting
            && teleporting < arrived
            && arrived < area_enter
            && area_enter < free_enter
            && free_enter < spot_join,
        "{free_leave} {spot_leave} {leave_world} {area_exit} {teleporting} {arrived} \
         {area_enter} {free_enter} {spot_join}"
    );
    // The choice pass changed no projection.
    assert!(!at(&passes, 5000).iter().any(|s| spot_call(&h, s, p, 1)));
    // Presentation: lock and loading leave with the ready pass, voice
    // suppression and the Alive-gated logic change with the completion.
    let ready = at(&passes, 5700);
    let deleted = |sent: &[Sent]| -> Vec<u16> {
        sent.iter()
            .flat_map(|s| match s {
                Sent::Section(s) => s.deleted.clone(),
                _ => vec![],
            })
            .collect()
    };
    assert_eq!(ghost(&h, assets[LOCK]), None);
    assert_eq!(ghost(&h, assets[LOADING]), None);
    assert_eq!(deleted(ready).len(), 2, "lock and loading: {ready:#?}");
    let completion = at(&passes, 5800);
    assert!(
        completion
            .iter()
            .any(|s| startup_call(&h, s, p, 79, Call::Leave))
    );
    let alive = ghost(&h, assets[ALIVE]).unwrap();
    assert!(created(completion, alive).is_some(), "{completion:#?}");
    assert_eq!(ghost(&h, assets[VOIP]), None);
    assert_eq!(deleted(completion).len(), 1, "voip");
    assert_eq!(states(&h, p, false), [2]);
    assert_eq!(states(&h, p, true), [2]);
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    assert!(h.listener.event_state.restarts.is_empty());
}

/// The published view at each step of the chain (SPEC §5 change 3).
#[test]
fn restart_published_view_follows_each_queued_startup_call() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    membership(&mut h, Default::default(), &[p]);
    step(&mut h, 4900, vec![]);
    let target = h.race().logics[&Logic::Restart];
    let views = |h: &Harness| (states(h, p, false), states(h, p, true));
    step(&mut h, 5000, vec![logic(RESTART, target)]);
    assert_eq!(views(&h), (vec![77], vec![2]));
    step(&mut h, 5100, vec![]);
    let leave = h.leave();
    step(&mut h, 5200, vec![leave]);
    assert_eq!(
        views(&h),
        (vec![77], vec![2]),
        "the leave pass publishes nothing"
    );
    step(&mut h, 5300, vec![]);
    assert_eq!(views(&h), (vec![77], vec![]), "c2 m1");
    step(&mut h, 5400, vec![]);
    assert_eq!(views(&h), (vec![77], vec![85]), "c115 m0/m1, c85 m0");
    step(&mut h, 5500, vec![]);
    assert_eq!(views(&h), (vec![77], vec![77]), "c85 m1, c77 m0");
}

/// SPEC restart-rest §6.1 test 4 (R10 exception; E994 rows 7021-7066,
/// E1023 5/5): a spot held by the mode enters once the mode is released,
/// while the published view is still Alive, and leaves after c2 m1.
#[test]
fn restart_keeps_the_event_end_enter_burst() {
    let mut h = started();
    configure(&mut h);
    let mut event = h.content.event().clone();
    event.categories = BTreeSet::from([41]);
    h.content = Arc::new(
        event_logic::Content::new(
            event,
            "test".into(),
            nfs_services::speedwall::Layout::TimeRep,
        )
        .unwrap(),
    );
    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
    let p = h.participant;
    membership(&mut h, spot_volumes(Some(41)), &[p]);
    let before = step(&mut h, 4900, vec![]);
    assert!(h.race().flags, "the mode holds the participant");
    assert!(!before.iter().any(|s| spot_call(&h, s, p, 0)), "held");
    let passes = restart(&mut h);
    let flat: Vec<&Sent> = passes.iter().flat_map(|(_, s)| s).collect();
    let join = flat.iter().position(|s| spot_call(&h, s, p, 0)).unwrap();
    let free_leave = flat
        .iter()
        .position(|s| startup_call(&h, s, p, 2, Call::Leave))
        .unwrap();
    let leave = flat.iter().position(|s| spot_call(&h, s, p, 1)).unwrap();
    assert!(
        join < free_leave && free_leave < leave,
        "{join} {free_leave} {leave}"
    );
}

/// SPEC restart-rest §6.1 test 10: a second Restart while the first is
/// chosen changes nothing.
#[test]
fn a_restart_while_chosen_is_refused_without_change() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let target = h.race().logics[&Logic::Restart];
    h.run(5000, vec![logic(RESTART, target)]);
    assert!(h.listener.event_state.restart_chosen(p));
    let world = h.world().snapshot();
    let again = h.run(5050, vec![logic(RESTART, target)]);
    assert!(again.entries.is_empty() && again.sections.is_empty());
    assert_eq!(h.world().snapshot(), world);
    assert_eq!(
        h.listener.event_state.restart_cursor[&h.content.record_id()],
        1,
        "one destination taken"
    );
    assert!(h.listener.event_state.restart_chosen(p));
    assert_eq!(h.listener.event_state.restarts.len(), 1);
}

/// SPEC restart-rest §5 change 4 and §6.1 test 11: the input lock and the
/// loading screen exist from the choice, so a client that never leaves the
/// game mode does not keep the participant under them: at the bound the host
/// leaves the mode itself, with a warning, and the relocation runs.
#[test]
fn a_chosen_restart_without_client_leave_proceeds_after_the_bound() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let gm = h.race().game_mode;
    let target = h.race().logics[&Logic::Restart];
    h.run(5000, vec![logic(RESTART, target)]);
    h.run(5100, vec![]);
    let bound = 5000 + 30_000;
    h.run(bound - 1, vec![]);
    assert!(h.listener.event_state.restart_chosen(p));
    assert!(h.world().get(gm).is_some());
    let mut left = None;
    let output = crate::diagnostics::testing::capture(|| {
        left = Some(h.run(bound, vec![]));
    });
    let left = left.unwrap();
    assert!(output.contains("WARN"), "{output}");
    assert!(output.contains("producer=\"event restart\""), "{output}");
    assert!(output.contains("reason="), "{output}");
    assert!(left.deleted().contains(&gm), "the mode goes at the bound");
    assert!(h.world().get(gm).is_none());
    assert!(!h.listener.event_state.restart_chosen(p));
    for now in [bound + 100, bound + 200, bound + 300, bound + 400] {
        h.run(now, vec![]);
    }
    assert_eq!(h.listener.participants.stage(p), Some(Stage::Relocating));
    assert!(h.listener.due_teleport(bound + 400).is_some());
    // A late leave of the deleted mode changes nothing.
    assert!(h.listener.event_state.entries[&p].race.is_none());
}

/// SPEC restart-rest §5 change 8 and §6.1 test 9 (R9; E994 rows 3966,
/// 7066-7070, 12549; E1023 5/5 placements): the restarted participant's
/// free-roam leave queues the six keepers' refresh behind its world
/// deactivation (S161 c47 m4, c19 m1), once; an abandon queues none.
#[test]
fn restart_banks_attempt_rep_and_refreshes_keepers() {
    for exit in [RESTART, LEAVE] {
        let mut h = started();
        configure(&mut h);
        garage_zone(&mut h);
        h.listener.scoring = Some(Arc::new(crate::scoring::tests::content_with_event_bank(0)));
        let p = h.participant;
        let free = h.world().scene_endpoint(STARTUP, 2).unwrap();
        let mut sent = Vec::new();
        let choice = if exit == RESTART {
            h.race().logics[&Logic::Restart]
        } else {
            h.race().logics[&Logic::Leave]
        };
        zone_pass(&mut h, 5000, vec![logic(exit, choice)], &mut sent);
        zone_pass(&mut h, 5100, vec![], &mut sent);
        assert!(h.listener.scoring_state.zero_banks.is_empty());
        let leave = h.leave();
        zone_pass(&mut h, 5200, vec![leave], &mut sent);
        assert!(h.listener.scoring_state.zero_banks.is_empty());
        let start = sent.len();
        zone_pass(&mut h, 5300, vec![], &mut sent);
        for now in [5400, 5500, 5600] {
            zone_pass(&mut h, now, vec![], &mut sent);
        }
        let banks: Vec<_> = h.listener.scoring_state.zero_banks.iter().collect();
        if exit == LEAVE {
            assert!(banks.is_empty(), "no relocation, no refresh");
            continue;
        }
        assert_eq!(
            banks,
            [&crate::net::players::scoring::ZeroBank {
                participant: p,
                after: 0
            }]
        );
        let tail = &sent[start..];
        let c2 = tail
            .iter()
            .position(|rpc| {
                matches!(rpc, HostRpc::Participant(n)
                if n.participant == p && n.call == Call::Leave
                    && (n.endpoint.scene, n.endpoint.selector) == free)
            })
            .unwrap();
        let deactivation = tail
            .iter()
            .position(|rpc| {
                matches!(rpc, HostRpc::WorldActivation(n) if n.participant == Some(p)
                    && n.endpoint.scene == h.world().scene(990).unwrap())
            })
            .expect("world deactivation");
        assert!(c2 < deactivation, "c2 m1, then the deactivation");
    }
}

/// SPEC restart-rest §5 change 9 and §6.1 test 12: two participants of one
/// session; one restarts. The other's views, spot membership and Alive-gated
/// logic stay as they were.
#[test]
fn two_players_restart_isolation() {
    use nfs_world::replication::players::Request;
    let mut h = started();
    configure(&mut h);
    let a = h.participant;
    let player = h
        .listener
        .players
        .create(
            HOST_SELECTOR as u8,
            fixture::PERSONA,
            Request {
                name: b"Second".to_vec(),
                flag: false,
                slot: 1,
            },
        )
        .unwrap()
        .unwrap()
        .id;
    let b = h
        .listener
        .players
        .join(HOST_SELECTOR as u8, fixture::PERSONA, player)
        .unwrap()
        .unwrap()
        .id;
    let assets = membership(&mut h, spot_volumes(None), &[a, b]);
    step(&mut h, 4900, vec![]);
    let alive_b = h
        .world()
        .iter()
        .filter(|(_, o)| matches!(&o.initial, nfs_world::replication::Initial::Entity { prefix, fields, .. }
            if prefix.asset == assets[ALIVE]
                && matches!(fields.first(), Some(entity::Initial::Root { reference, .. }) if *reference == b)))
        .map(|(id, _)| id)
        .next()
        .expect("B's Alive-gated logic");
    assert!(h.listener.world_volumes.member(b, spot()));
    let passes = restart(&mut h);
    for (now, sent) in &passes {
        assert!(
            !sent.iter().any(|s| calls(s).iter().any(|rpc| matches!(rpc,
                HostRpc::Participant(n) if n.participant == b))),
            "no STARTUP call for B at {now}"
        );
        assert!(
            !sent.iter().any(|s| spot_call(&h, s, b, 1)),
            "B keeps its spot at {now}"
        );
    }
    assert_eq!(states(&h, b, false), [2]);
    assert_eq!(states(&h, b, true), [2]);
    assert!(h.world().get(alive_b).is_some());
    assert!(h.listener.world_volumes.member(b, spot()));
    assert_eq!(states(&h, a, true), [2]);
}

/// Requalification K, restart D1 (official E994 row 7001: one host frame
/// creates loading screen 875, input lock 874, freeroamstats 873, voice
/// suppression 872 and cooldown 871 and deletes the event logics and the
/// Alive-gated objects; R2 of the specification, 4/4 relocation starts).
/// The choice's presentation changes, event-logic deletions and cooldown
/// share the section that creates lock, loading and voip; only the fade
/// events stay in the entry behind the pass's calls. The route release
/// joins the choice frame too (official E1023 R4 row 188179: the pacing
/// group 3847 and the goto-waypoint goals 3848, 3994 and 3995 deleted in
/// the choice frame).
#[test]
fn restart_choice_frame_holds_the_presentation_with_lock_loading_and_voip() {
    let mut h = started();
    configure(&mut h);
    let p = h.participant;
    let assets = membership(&mut h, Default::default(), &[p]);
    h.run(4900, vec![]);
    let target = h.race().logics[&Logic::Restart];
    let logics: Vec<u16> = h.race().logics.values().copied().collect();
    let group = h.race().route.as_ref().unwrap().pacing().unwrap();
    let hud = h.listener.logic_ghosts[&p].clone();
    assert_eq!(hud.keys().copied().collect::<Vec<_>>(), [21, 22, 23, 24]);
    let chosen = h.run(5000, vec![logic(RESTART, target)]);
    let loading = ghost(&h, assets[LOADING]).unwrap();
    let frame = chosen
        .sections
        .iter()
        .find(|s| s.records.iter().any(|r| r.id == loading))
        .expect("the loading screen's section");
    let created = |id: u16| {
        frame
            .records
            .iter()
            .any(|r| r.id == id && r.initial.is_some())
    };
    assert!(created(ghost(&h, assets[LOCK]).unwrap()), "lock");
    assert!(created(ghost(&h, assets[VOIP]).unwrap()), "voip");
    let roles = &h.listener.logic_ghosts[&p];
    assert_eq!(roles.keys().copied().collect::<Vec<_>>(), [18, 19, 20, 21]);
    for (capture, role) in roles {
        assert!(created(*role), "role {capture}");
    }
    let cooldown = h.listener.event_state.cooldowns.back().unwrap().1;
    assert!(created(cooldown), "cooldown");
    for old in hud.values().chain(&logics) {
        assert!(frame.deleted.contains(old), "{old} deleted in the frame");
    }
    assert!(frame.deleted.contains(&group), "the route release");
    // The entry keeps the fades.
    assert_eq!(chosen.entries.len(), 1);
    let (behind, fades) = &chosen.entries[0];
    assert!(behind.deleted.is_empty() && behind.records.is_empty());
    assert!(
        !behind
            .deleted
            .iter()
            .any(|g| logics.contains(g) || hud.values().any(|h| h == g))
    );
    assert!(
        fades
            .iter()
            .any(|rpc| matches!(rpc, HostRpc::Event(fire) if fire.event() == 22))
    );
    // A call another producer left waiting names one of the event logics
    // (queued earlier in the tick, it sorts behind this pass's section):
    // that logic's deletion stays in the entry, behind every call.
    let mut waiting = started();
    configure(&mut waiting);
    let driver = waiting.participant;
    membership(&mut waiting, Default::default(), &[driver]);
    waiting.run(4900, vec![]);
    let target = waiting.race().logics[&Logic::Restart];
    let leave = waiting.race().logics[&Logic::Leave];
    waiting
        .listener
        .outbound
        .push_rpc(HostRpc::Event(nfs_world::logic::Fire::single(
            22,
            None,
            EntityRef {
                ghost: leave,
                entity: 1,
            },
        )));
    let chosen = waiting.run(5000, vec![logic(RESTART, target)]);
    let in_sections = |id: u16| chosen.sections.iter().any(|s| s.deleted.contains(&id));
    assert!(!in_sections(leave) && in_sections(target));
    assert!(chosen.entries[0].0.deleted.contains(&leave));
    // An abandon is unchanged: no entry, everything in the pass's section.
    let mut other = started();
    configure(&mut other);
    let leave = other.race().logics[&Logic::Leave];
    let left = other.run(5000, vec![logic(LEAVE, leave)]);
    assert!(left.entries.is_empty());
    assert!(left.deleted().contains(&leave));
}

fn update(id: u16) -> replication::Record {
    use nfs_world::replication::{Update, player_view};
    replication::Record {
        id,
        initial: None,
        update: Update::PlayerView(player_view::Update {
            base: None,
            view: None,
        }),
    }
}

/// The split's placement rules on constructed changes (E1282 ordering,
/// `outbound`; official E994 rows 7001 and 7005): every record stays in the
/// choice frame in production order, an object the choice deletes stays
/// behind the calls when one of the choice's calls or fade events names it,
/// a racer's car goes one frame after the choice frame, and an Actor deleted
/// in the choice frame takes no update in it.
#[test]
fn restart_choice_split_places_cars_next_and_named_objects_behind_the_calls() {
    use crate::net::players::events::restart::{Changes, Choice};
    let fire = nfs_world::logic::Fire::single(
        22,
        None,
        EntityRef {
            ghost: 12,
            entity: 1,
        },
    );
    let call = HostRpc::SequenceStop(Stop {
        sequence: 40,
        serial: Serial::new(1).unwrap(),
    });
    let actor = replication::Record {
        id: 25,
        initial: None,
        update: replication::Update::Actor(replication::ActorUpdate::default()),
    };
    let choice = Choice::split(
        crate::garage_logic::Output {
            records: vec![update(10), update(30)],
            deleted: vec![11, 12],
            events: vec![fire],
        },
        // The exit's changes.
        Changes {
            records: vec![update(30)],
            deleted: vec![31],
        },
        // The racers' changes.
        Changes {
            records: vec![update(20), actor, update(30)],
            deleted: vec![21, 25, 40],
        },
        &BTreeSet::from([21]),
        &[call],
    );
    let ids = |records: &[replication::Record]| records.iter().map(|r| r.id).collect::<Vec<_>>();
    // 30: presentation, racers, exit, in that order; 25 is deleted.
    assert_eq!(ids(&choice.frame.records), [10, 30, 20, 30, 30]);
    assert_eq!(choice.frame.deleted, [11, 25, 31]);
    assert_eq!(choice.next, [21]);
    let (behind, events) = &choice.behind;
    // 12 and 40 are named.
    assert!(behind.records.is_empty());
    assert_eq!(behind.deleted, [12, 40]);
    assert_eq!(events.len(), 1);
}

/// Requalification K, restart D3 (official E994 row 7001: the
/// drivingdataacquisition object is deleted in the choice frame; one
/// official sample). The choice pass retires the participant's data
/// acquisition itself and its deletion joins the choice's own section (one
/// queued section is one host frame), not a section of the scoring pass,
/// which waits for the choice's entry. The event's own session stays with
/// the scoring pass; an abandon keeps acquisition (E994 196.100 s). An
/// acquisition that a waiting call names stays with the scoring pass too:
/// its deletion would leave ahead of that call, which the session refuses.
#[test]
fn restart_choice_pass_retires_data_acquisition() {
    use crate::scoring::Which;
    use nfs_world::replication::sublevel::{Content, Kind, Profile, ordinary};
    // The AI fixture's driver has a replicated car, which scoring samples.
    let scored = || {
        let mut h = super::ai::harness();
        super::ai::race(&mut h);
        configure(&mut h);
        let p = h.participant;
        // The constructed scoring participants live on scene 101.
        let scenes =
            Content::new(vec![(101, Profile::new(false, &[Kind::Noop]).unwrap())]).unwrap();
        let (key, profile) = scenes.profiles().next().unwrap();
        let creation = ordinary::creation(
            60,
            key,
            None,
            Serial::new(0).unwrap(),
            &ordinary::unpopulated(profile).unwrap(),
            &scenes,
        )
        .unwrap();
        h.listener
            .players
            .create_scenes(&[60], vec![creation], &scenes)
            .unwrap();
        h.listener.scoring = Some(Arc::new(
            crate::scoring::tests::content_with_free_roam_cells(),
        ));
        h.listener.open_free_roam_scoring(p, 4_000).unwrap();
        h.listener.outbound.sections.clear();
        h.listener.outbound.rpcs.clear();
        h
    };
    let running = |h: &Harness, which: Which| {
        h.listener
            .scoring_state
            .live
            .get(&h.participant)
            .and_then(|live| live.entities.iter().find(|e| e.which == which))
            .map(|e| e.ghost)
    };
    let mut h = scored();
    let acquisition = running(&h, Which::Acquisition).expect("acquisition");
    let driving = running(&h, Which::Scoring).expect("driving style");
    let target = h.race().logics[&Logic::Restart];
    h.listener
        .event_state
        .inputs
        .push_back(logic(RESTART, target));
    h.listener.advance_events(5000).unwrap();
    assert_eq!(running(&h, Which::Acquisition), None);
    assert!(h.world().get(acquisition).is_none());
    assert_eq!(
        running(&h, Which::Scoring),
        Some(driving),
        "the other sessions stay with the scoring pass"
    );
    assert!(h.listener.scoring_state.zero_banks.is_empty());
    assert!(h.listener.scoring_state.pending_awards.is_empty());
    assert_eq!(h.listener.outbound.entries.len(), 1);
    // The deletion is in the choice's own section, the frame that deletes
    // the request's logic: before any call and before the entry.
    let sent = super::restart::flush(&mut h);
    let position = |what: &dyn Fn(&Sent) -> bool| sent.iter().position(what);
    let deleted = position(&|s| matches!(s, Sent::Section(s) if s.deleted.contains(&acquisition)))
        .expect("acquisition deleted in the choice pass");
    let choice = position(&|s| matches!(s, Sent::Section(s) if s.deleted.contains(&target)))
        .expect("the choice section");
    let entry = position(&|s| matches!(s, Sent::Entry(_))).expect("the entry");
    let call = position(&|s| matches!(s, Sent::Rpc(_))).unwrap_or(entry);
    assert!(
        choice == deleted && deleted < call && deleted < entry,
        "{choice} {deleted} {call} {entry}"
    );
    assert_eq!(
        sent.iter()
            .filter(|s| matches!(s, Sent::Section(s) if s.deleted.contains(&acquisition)))
            .count(),
        1
    );
    // A call still waiting that names the acquisition object (queued by
    // this tick's scoring pass, say) keeps it for the scoring pass.
    let mut named = scored();
    let kept = running(&named, Which::Acquisition).unwrap();
    named
        .listener
        .outbound
        .push_rpc(HostRpc::Event(nfs_world::logic::Fire::single(
            22,
            None,
            EntityRef {
                ghost: kept,
                entity: 1,
            },
        )));
    let target = named.race().logics[&Logic::Restart];
    named
        .listener
        .event_state
        .inputs
        .push_back(logic(RESTART, target));
    named.listener.advance_events(5000).unwrap();
    assert_eq!(running(&named, Which::Acquisition), Some(kept));
    assert!(named.world().get(kept).is_some());
    assert!(
        !named
            .listener
            .outbound
            .sections
            .iter()
            .any(|s| s.deleted.contains(&kept))
    );
    // An acquisition started in the choice's own tick is left to the
    // scoring pass, so its creation never meets its deletion in one flush.
    let mut same_tick = scored();
    let p = same_tick.participant;
    let live = same_tick.listener.scoring_state.live.get_mut(&p).unwrap();
    for entity in &mut live.entities {
        entity.started_ms = 5000;
    }
    let kept = running(&same_tick, Which::Acquisition).unwrap();
    let target = same_tick.race().logics[&Logic::Restart];
    same_tick.run(5000, vec![logic(RESTART, target)]);
    assert_eq!(running(&same_tick, Which::Acquisition), Some(kept));
    // An abandon keeps it.
    let mut abandoned = scored();
    let kept = running(&abandoned, Which::Acquisition).unwrap();
    let leave = abandoned.race().logics[&Logic::Leave];
    abandoned.run(5000, vec![logic(LEAVE, leave)]);
    assert_eq!(running(&abandoned, Which::Acquisition), Some(kept));
    assert!(abandoned.world().get(kept).is_some());
}
