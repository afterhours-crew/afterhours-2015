// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::persistent::key;
use nfs_storage::tables::Value;

fn saved(active: bool, completed: bool) -> Arc<crate::persistent::Loaded> {
    let (_, _, mut snapshot) = crate::progression::tests::local();
    snapshot
        .tables
        .get_mut(&key("ProgressionObjective"))
        .unwrap()
        .rows
        .insert(
            30,
            BTreeMap::from([
                (key("Active"), Value::Int(i32::from(active))),
                (key("Completed"), Value::Int(i32::from(completed))),
            ]),
        );
    Arc::new(crate::progression::tests::tables().view(&snapshot).unwrap())
}
fn setup() -> Harness {
    let mut h = Harness::new();
    restart::configure(&mut h);
    h.listener.event_state = State::default();
    h.listener.outbound.rpcs.clear();
    h.listener.progression = Some(Arc::new(
        crate::progression::Content::from_json(&crate::progression::tests::combined()).unwrap(),
    ));
    h.listener.persistent = Some(saved(false, false));
    let availability = event_logic::availability::gated_fixture(&h.content);
    h.listener.events = Some(Arc::new(
        Catalog::new_gated(vec![h.content.as_ref().clone()], availability).unwrap(),
    ));
    h
}

// Spec: GAR-DEST-001 (partly: only entry at the selected destination activates its start area; the installed Roadrunning site is checked in replay)
#[test]
fn map_travel_preserves_earned_filter_and_accepts_only_its_dispatched_destination() {
    use nfs_content::events::discovery::Endpoint as Site;
    for selected in [false, true] {
        let mut h = setup();
        let p = h.participant;
        let request = restart::map_request(&h);
        let Input::MapTravel {
            site, destination, ..
        } = request
        else {
            unreachable!()
        };
        let location = Site {
            serializer: site.serializer + usize::from(!selected),
            ..site
        };
        let availability =
            event_logic::availability::map_volume_fixture(&h.content, location, destination);
        h.listener.events = Some(Arc::new(
            Catalog::new_gated(vec![h.content.as_ref().clone()], availability).unwrap(),
        ));
        h.listener.persistent = Some(saved(true, false));
        let mut sent = Vec::new();
        let first = restart::zone_pass(&mut h, 1000, vec![], &mut sent);
        let event_id = h.content.record_id();
        let area = |h: &Harness| {
            h.listener
                .event_state
                .entries
                .get(&p)
                .and_then(|entry| entry.areas.get(&event_id))
                .map(|a| a.inside)
        };
        assert_eq!(area(&h), Some(false));
        assert!(
            first
                .rpcs
                .iter()
                .any(|r| matches!(r, HostRpc::WorldActivation(_)))
        );
        sent.clear();
        restart::zone_pass(&mut h, 5000, vec![request], &mut sent);
        for now in [5100, 5200, 5300, 5400] {
            restart::zone_pass(&mut h, now, vec![], &mut sent);
        }
        assert_eq!(
            area(&h),
            Some(false),
            "earned filter survived regardless of selected site"
        );
        assert!(h.listener.due_teleport(5400).is_some());
        let enter = h.start_crossing(2);
        restart::zone_pass(&mut h, 5420, vec![enter.clone()], &mut sent);
        assert_eq!(area(&h), Some(false), "queued teleport has not gone out");
        h.listener.teleport_sent();
        let foreign = rpc(
            &[h.scene(), p + 1],
            h.selector(2),
            2,
            &[(0, 32), (0, 32), (0, 32), (0, 7)],
        );
        let unoffered_token = rpc(
            &[h.scene(), p],
            h.selector(2),
            2,
            &[
                (0, 32),
                (0, 32),
                (u64::from(START_VOLUME_TOKEN + 1), 32),
                (0, 7),
            ],
        );
        assert!(
            restart::zone_pass(&mut h, 5430, vec![foreign, unoffered_token], &mut sent)
                .created()
                .is_empty()
        );
        assert_eq!(area(&h), Some(false));
        let crossed =
            restart::zone_pass(&mut h, 5440, vec![enter.clone(), enter.clone()], &mut sent);
        assert_eq!(area(&h), Some(selected));
        assert_eq!(crossed.created().is_empty(), !selected);
        let ep = h
            .world()
            .scene_endpoint(
                h.content.event().scene_content_key,
                h.content.event().start_volume,
            )
            .unwrap();
        let start_calls = |r: &HostRpc| matches!(r, HostRpc::WorldActivation(n) if n.participant == Some(p) && (n.endpoint.scene, n.endpoint.selector) == ep);
        assert!(
            !sent.iter().any(start_calls),
            "no duplicate offer or withdrawal during travel"
        );
        if selected {
            let x = h.listener.participants.exit_bindings().unwrap();
            let ack = rpc(&[x.state_77.scene, p], x.state_77.selector, 3, &[(0, 7)]);
            let ready = rpc(
                &[x.ready_request.scene, p],
                x.ready_request.selector,
                0,
                &[(0, 7)],
            );
            restart::zone_pass(&mut h, 5500, vec![ack], &mut sent);
            let arrived = restart::zone_pass(&mut h, 5600, vec![ready], &mut sent);
            let seq = arrived
                .entries
                .iter()
                .flat_map(|e| &e.0.records)
                .find(|r| {
                    matches!(
                        r.initial,
                        Some(nfs_world::replication::Initial::Entity { .. })
                    )
                })
                .unwrap()
                .id;
            let done = h.completed(seq);
            restart::zone_pass(&mut h, 5700, vec![done], &mut sent);
            for now in [5800, 5900, 6000] {
                restart::zone_pass(&mut h, now, vec![], &mut sent);
            }
            assert_eq!(
                h.listener.participants.stage(p),
                Some(nfs_world::participants::Stage::FreeRoam)
            );
            assert_eq!(area(&h), Some(true));
            assert!(
                !sent.iter().any(start_calls),
                "resume did not duplicate the earned offer"
            );
            assert!(
                restart::zone_pass(&mut h, 6100, vec![enter], &mut sent)
                    .created()
                    .is_empty()
            );
            continue;
        }
        h.listener.persistent = Some(saved(true, true));
        let dropped = restart::zone_pass(&mut h, 5470, vec![enter.clone()], &mut sent);
        assert_eq!(
            area(&h),
            None,
            "a newly false input drops a held area during travel"
        );
        assert_eq!(sent.iter().filter(|r| start_calls(r)).count(), 1);
        assert!(dropped.created().is_empty());
        let stale = restart::zone_pass(&mut h, 5480, vec![enter], &mut sent);
        assert!(stale.created().is_empty());
        assert_eq!(sent.iter().filter(|r| start_calls(r)).count(), 1);
        assert!(h.listener.event_state.event_id(p).is_none());
    }
}

#[test]
fn save_unlock_publishes_once_and_completion_removes_prompts_and_stale_inputs() {
    let mut h = setup();
    let locked = h.run(1000, vec![h.start_crossing(2)]);
    assert!(locked.created().is_empty());
    assert!(locked.rpcs.is_empty());
    assert!(!h.listener.event_available(&h.content, h.participant));
    h.listener.persistent = Some(saved(true, false));
    let enabled = h.run(2000, vec![]);
    assert!(h.listener.event_available(&h.content, h.participant));
    assert_eq!(
        enabled
            .rpcs
            .iter()
            .filter(|r| matches!(r, HostRpc::WorldActivation(_)))
            .count(),
        1
    );
    assert_eq!(
        enabled.calls().len(),
        3,
        "map notification owner publishes once, not again from event_join"
    );
    assert!(h.run(2100, vec![]).rpcs.is_empty());
    h.run(2200, vec![h.start_crossing(2)]);
    let area = &h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()];
    let prompt = area.area[1];
    let old: Vec<_> = area.area.iter().chain(&area.filters).copied().collect();
    h.listener.persistent = Some(saved(true, true));
    let disabled = h.run(2300, vec![logic(START, prompt)]);
    assert!(old.iter().all(|g| disabled.deleted().contains(g)));
    assert_eq!(disabled.calls().iter().filter(|c| c.2 == 1).count(), 3);
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none()
    );
    assert!(!h.listener.event_available(&h.content, h.participant));
    assert!(
        h.run(2400, vec![h.start_crossing(2), logic(START, prompt)])
            .created()
            .is_empty()
    );
    assert_eq!(
        h.listener
            .observation(0, 0, 0, false)
            .health
            .event_availability_failures,
        0
    );
    // Rebuilt owners use saved completion, while another account stays isolated.
    let mut restarted = setup();
    restarted.listener.persistent = h.listener.persistent.clone();
    assert!(restarted.run(2500, vec![]).rpcs.is_empty());
    let mut other = setup();
    other.listener.persistent = Some(saved(true, false));
    assert!(!other.run(2500, vec![]).rpcs.is_empty());
}

#[test]
fn projection_failure_blocks_stale_start_under_backpressure_and_remains_in_health_after_recovery() {
    let mut h = setup();
    h.listener.persistent = Some(saved(true, false));
    h.run(1000, vec![]);
    h.run(1100, vec![h.start_crossing(2)]);
    let prompt =
        h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()].area[1];
    h.listener.persistent = None;
    h.listener
        .outbound
        .push_entry((returning::empty_section(), vec![]));
    h.listener.advance_event_discovery().unwrap();
    assert!(!h.listener.event_available(&h.content, h.participant));
    // A direct stale start is denied even before queued removal can publish.
    let mut state = h.listener.event_state.clone();
    let mut players = h.listener.players.clone();
    let mut out = Out::default();
    h.listener
        .event_input(
            &h.content,
            &mut players,
            &mut state,
            &mut BTreeSet::new(),
            logic(START, prompt),
            1200,
            1.2,
            &mut out,
            &mut vec![],
        )
        .unwrap();
    assert!(state.entries[&h.participant].race.is_none());
    assert!(out.records.is_empty());
    h.listener.outbound.entries.clear();
    h.run(1300, vec![]);
    assert!(
        h.listener.event_state.entries[&h.participant]
            .areas
            .is_empty()
    );
    let before = h.listener.observation(0, 0, 0, false).health;
    assert!(before.event_availability_failures > 0);
    assert_eq!(before.refused_frames, 0);
    h.listener.persistent = Some(saved(true, false));
    h.run(1400, vec![]);
    assert!(h.listener.event_available(&h.content, h.participant));
    assert_eq!(
        h.listener
            .observation(0, 0, 0, false)
            .health
            .event_availability_failures,
        before.event_availability_failures
    );
}

#[test]
fn completion_keeps_running_race_cleanup_but_denies_restart_of_locked_variant() {
    let mut h = setup();
    h.listener.persistent = Some(saved(true, false));
    h.run(1000, vec![]);
    h.run(1100, vec![h.start_crossing(2)]);
    let prompt =
        h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()].area[1];
    h.run(1200, vec![logic(START, prompt)]);
    catalog::race_from_intro(&mut h, 1200);
    let game_mode = h.race().game_mode;
    let restart = h.race().logics[&Logic::Restart];
    h.listener.persistent = Some(saved(true, true));
    h.run(3000, vec![]);
    assert_eq!(h.race().game_mode, game_mode);
    assert!(
        h.listener.event_state.entries[&h.participant]
            .areas
            .is_empty()
    );
    h.run(3100, vec![logic(RESTART, restart)]);
    assert_eq!(h.race().exit, Some(Exit::Abandon));
    h.run(3200, vec![]);
    h.run(3300, vec![h.leave()]);
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none()
    );
    assert!(h.world().get(game_mode).is_none());
    assert!(h.listener.scoring_state.pending_awards.is_empty());
}

/// A start area that no map trip retained is parted only by the transition
/// out of free roam, not by its participant being absent from a pass.
#[test]
fn an_unretained_area_outside_free_roam_survives_idle_passes_and_still_starts() {
    let mut h = Harness::new();
    h.listener.outbound.rpcs.clear();
    let (p, id) = (h.participant, h.content.record_id());
    assert!(!h.listener.participants.in_free_roam().contains(&p));
    assert!(h.listener.event_state.map_travel_car(p).is_none());
    for now in [1000, 1100] {
        let idle = h.run(now, vec![]);
        assert!(
            !idle
                .rpcs
                .iter()
                .any(|r| matches!(r, HostRpc::WorldActivation(_))),
            "no withdrawal without a departure"
        );
        assert!(idle.created().is_empty() && idle.deleted().is_empty());
        assert!(!h.listener.event_state.active.contains(&p));
        assert!(!h.listener.event_state.entries[&p].areas[&id].inside);
    }
    let entered = h.run(1200, vec![h.start_crossing(2)]);
    assert_eq!(
        entered.created().len(),
        5,
        "three start-area logics and two filters"
    );
    assert!(h.listener.event_state.entries[&p].areas[&id].inside);
}

/// The area a map trip retained is released once when the journey is gone
/// while its participant is still out of free roam.
#[test]
fn a_map_trip_retained_area_is_released_when_its_journey_ends_outside_free_roam() {
    let mut h = setup();
    let (p, id) = (h.participant, h.content.record_id());
    let request = restart::map_request(&h);
    let Input::MapTravel {
        site, destination, ..
    } = request
    else {
        unreachable!()
    };
    let availability = event_logic::availability::map_volume_fixture(&h.content, site, destination);
    h.listener.events = Some(Arc::new(
        Catalog::new_gated(vec![h.content.as_ref().clone()], availability).unwrap(),
    ));
    h.listener.persistent = Some(saved(true, false));
    let mut sent = Vec::new();
    restart::zone_pass(&mut h, 1000, vec![], &mut sent);
    sent.clear();
    restart::zone_pass(&mut h, 5000, vec![request], &mut sent);
    for now in [5100, 5200, 5300, 5400] {
        restart::zone_pass(&mut h, now, vec![], &mut sent);
    }
    let ep = h
        .world()
        .scene_endpoint(
            h.content.event().scene_content_key,
            h.content.event().start_volume,
        )
        .unwrap();
    let start_calls = |sent: &[HostRpc]| {
        sent.iter()
            .filter(|r| matches!(r, HostRpc::WorldActivation(n) if n.participant == Some(p) && (n.endpoint.scene, n.endpoint.selector) == ep))
            .count()
    };
    assert!(!h.listener.event_state.active.contains(&p));
    assert!(h.listener.event_state.entries[&p].areas.contains_key(&id));
    assert_eq!(start_calls(&sent), 0, "held through the trip");
    h.listener.event_state.restarts.remove(&p);
    restart::zone_pass(&mut h, 5500, vec![], &mut sent);
    assert!(!h.listener.event_state.active.contains(&p));
    assert!(!h.listener.event_state.entries.contains_key(&p));
    assert_eq!(start_calls(&sent), 1, "one withdrawal");
    restart::zone_pass(&mut h, 5600, vec![], &mut sent);
    assert_eq!(start_calls(&sent), 1);
}

// Executes: EVT-MAP-001
// Spec: EVT-MAP-001
#[test]
fn executes_evt_map_001() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/events/availability-and-start-areas.feature"
        )),
        "EVT-MAP-001",
        || (setup(), 0, Vec::new()),
        |(h, prompt, objects), keyword, step| {
            match (keyword, step) {
                ("Given", "the driver has not unlocked a story event") => {
                    let locked = h.run(1000, vec![h.start_crossing(2)]);
                    assert!(locked.created().is_empty() && locked.rpcs.is_empty());
                    assert!(!h.listener.event_available(&h.content, h.participant));
                }
                (
                    "When",
                    "the relevant objective becomes active and the driver enters its start area",
                ) => {
                    h.listener.persistent = Some(saved(true, false));
                    let enabled = h.run(2000, vec![]);
                    assert_eq!(
                        enabled
                            .rpcs
                            .iter()
                            .filter(|r| matches!(r, HostRpc::WorldActivation(_)))
                            .count(),
                        1
                    );
                    assert_eq!(enabled.calls().len(), 3);
                    assert!(h.run(2100, vec![]).rpcs.is_empty());
                    h.run(2200, vec![h.start_crossing(2)]);
                }
                ("Then", "the server creates the start prompt for that driver") => {
                    let area = &h.listener.event_state.entries[&h.participant].areas
                        [&h.content.record_id()];
                    assert!(area.inside);
                    *prompt = area.area[1];
                    objects.extend(area.area.iter().chain(&area.filters).copied());
                    assert!(h.world().get(*prompt).is_some());
                }
                (
                    "When",
                    "the objective is completed and the driver tries the old start prompt",
                ) => {
                    h.listener.persistent = Some(saved(true, true));
                    let disabled = h.run(2300, vec![logic(START, *prompt)]);
                    assert!(objects.iter().all(|id| disabled.deleted().contains(id)));
                }
                (
                    "Then",
                    "the server withdraws the start area and the old prompt can no longer start a race",
                ) => {
                    assert!(!h.listener.event_available(&h.content, h.participant));
                    assert!(
                        h.listener.event_state.entries[&h.participant]
                            .race
                            .is_none()
                    );
                    assert!(
                        h.run(2400, vec![h.start_crossing(2), logic(START, *prompt)])
                            .created()
                            .is_empty()
                    );
                }
                _ => return false,
            }
            true
        },
    );
}

mod open_events;
mod swap_notifications;

/// An ordinary event the driver cannot see on the map still has its start
/// area: the start volume follows the installed start-volume program, so a
/// race-time crossing of it can be answered; in free roam it offers no start.
/// OBSERVED (official mro-easy, P 377): start volumes of sprint_race_042,
/// circuitrace_019 and drag_race_005 subscribed at 2866.777-2867.180 s while
/// their visibility notifications were never enabled.
/// Spec: none (proposal `start-areas-follow-start-volume-programs.md`; EVT-MAP-001 unchanged: a start still needs the event offered).
#[test]
fn a_hidden_event_holds_its_start_area_but_offers_no_start_in_free_roam() {
    let mut h = setup();
    let availability = event_logic::availability::hidden_fixture(&h.content);
    h.listener.events = Some(Arc::new(
        Catalog::new_gated(vec![h.content.as_ref().clone()], availability).unwrap(),
    ));
    let (p, id) = (h.participant, h.content.record_id());
    let joined = h.run(1000, vec![]);
    assert!(!h.listener.event_available(&h.content, p));
    assert!(h.listener.event_area_open(&h.content, p));
    assert_eq!(
        joined
            .rpcs
            .iter()
            .filter(|r| matches!(
                r,
                HostRpc::WorldActivation(world_activation::Notification {
                    call: world_activation::Call::Subscribe { .. },
                    ..
                })
            ))
            .count(),
        1,
        "the start volume is subscribed although the event is not visible"
    );
    assert!(h.listener.event_state.entries[&p].areas.contains_key(&id));
    let crossed = h.run(1100, vec![h.start_crossing(2)]);
    assert!(crossed.created().is_empty(), "no start prompt, no filters");
    let area = &h.listener.event_state.entries[&p].areas[&id];
    assert!(area.inside && area.area.is_empty() && area.filters.is_empty());
    // Made visible, the held area offers the start on the next crossing.
    h.listener.persistent = Some(saved(true, false));
    h.run(1200, vec![]);
    assert!(h.listener.event_available(&h.content, p));
    h.run(1300, vec![h.start_crossing(3)]);
    let entered = h.run(1400, vec![h.start_crossing(2)]);
    assert_eq!(
        entered.created().len(),
        5,
        "three start-area logics and two filters"
    );
}
