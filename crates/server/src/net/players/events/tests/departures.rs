// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The racers' departures when a Restart or an abandon ends the human's game
//! mode (restart-rest SPEC §5 changes 5-6, §6.1 tests 5-7), on the AI
//! fixture of `ai`.
use super::ai::{harness, race};
use super::*;

/// One racer's departure in queue order: game-mode calls naming it
/// (`'m'`, selector, method), its STARTUP live-state call (`'s'`) and its
/// reset-volume call (`'v'`).
fn departure(delivered: &Delivered, gm: u16, racer: u16) -> Vec<(char, u16, u32)> {
    delivered
        .rpcs
        .iter()
        .filter_map(|rpc| match rpc {
            HostRpc::GameMode(c) if c.target == gm && c.reference == Some(racer) => {
                Some(('m', c.selector, c.method))
            }
            HostRpc::Participant(n) if n.participant == racer => Some(('s', 0, n.call.method())),
            HostRpc::WorldActivation(n) if n.participant == Some(racer) => Some(('v', 0, 0)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_solo_time_trial_releases_the_mode_directly_on_a_voluntary_leave() {
    let mut h = Harness::with(time_trial_content());
    h.run(1000, vec![h.start_crossing(2)]);
    let prompt =
        h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()].area[1];
    h.run(2000, vec![logic(START, prompt)]);
    catalog::race_from_intro(&mut h, 2000);
    assert!(h.race().ai.is_none());

    let gm = h.race().game_mode;
    let target = h.race().logics[&Logic::Leave];
    let mut calls = h.run(5000, vec![logic(LEAVE, target)]).calls();
    calls.extend(h.run(5100, vec![]).calls());
    assert!(h.race().awaiting_leave);
    assert!(h.world().get(gm).is_some());
    assert_eq!(
        calls
            .into_iter()
            .filter(|&(mode, selector, _, _)| mode == gm && selector == 0)
            .collect::<Vec<_>>(),
        [(gm, 0, 1, None)]
    );
    let left = h.run(5200, vec![h.leave()]);
    assert!(left.deleted().contains(&gm));
    assert!(left.calls().iter().all(|c| c.0 != gm));
}

/// The expected departure: the nine mode calls, with the live-state and
/// reset-volume leaves between the parts at a Restart.
fn expected_departure(h: &Harness, restart: bool) -> Vec<(char, u16, u32)> {
    let mode = |state: Gm, method| {
        h.content
            .has_state(state)
            .then(|| ('m', h.content.state(state) as u16, method))
    };
    let mut calls: Vec<_> = [
        mode(Gm::Waypoints, 1),
        mode(Gm::Positions, 0),
        mode(Gm::DnfState, 0),
        mode(Gm::DnfState, 1),
        mode(Gm::Final, 0),
        Some(('m', 0, 3)),
    ]
    .into_iter()
    .flatten()
    .collect();
    if restart {
        calls.extend([('s', 0, 1), ('v', 0, 0)]);
    }
    calls.extend(
        [mode(Gm::Final, 1), mode(Gm::Main, 0), Some(('m', 0, 4))]
            .into_iter()
            .flatten(),
    );
    calls
}

/// Publish constructed positions before the choice: racer i at i + 2, the
/// human third.
fn publish_positions(h: &mut Harness) -> BTreeMap<u16, u16> {
    let p = h.participant;
    let grid = h
        .listener
        .event_state
        .entries
        .get_mut(&p)
        .unwrap()
        .race
        .as_mut()
        .unwrap()
        .ai
        .as_mut()
        .unwrap();
    let racers: Vec<u16> = grid
        .racers
        .members
        .iter()
        .map(|m| m.ids.participant)
        .collect();
    for (i, racer) in racers.iter().enumerate() {
        grid.positions.insert(*racer, i as u16 + 2);
    }
    grid.positions.insert(p, 3);
    grid.positions.clone()
}

fn position(delivered: &Delivered, h: &Harness, gm: u16, who: u16) -> Option<(u32, bool)> {
    let selector = h.content.state(Gm::Positions) as u16;
    delivered.rpcs.iter().find_map(|rpc| match rpc {
        HostRpc::GameMode(c)
            if c.target == gm && c.selector == selector && c.reference == Some(who) =>
        {
            match c.arguments {
                Arguments::EventPosition { position, active } => Some((position, active)),
                _ => None,
            }
        }
        _ => None,
    })
}

/// SPEC restart-rest §6.1 test 5 (R5, R6, R7; E994 rows 7001-7030, E1023
/// 25/25 rivals): at a Restart every racer gets its eleven departure calls
/// with its last position, inactive; its actor and car go in the choice
/// pass; its participant stays until the game mode's deletion and goes in
/// that section; nothing joins the roaming population.
#[test]
fn restart_departs_and_removes_racers() {
    let mut h = harness();
    race(&mut h);
    super::restart::configure(&mut h);
    let gm = h.race().game_mode;
    let members = h.race().ai.as_ref().unwrap().racers.members.clone();
    assert!(!members.is_empty());
    let positions = publish_positions(&mut h);
    let target = h.race().logics[&Logic::Restart];
    let human_actor = h
        .listener
        .players
        .owned_actor(HOST_SELECTOR as u8, h.listener.persona, h.participant)
        .unwrap();
    let mut bindings = replication::section::Bindings::default();
    for section in split_scenes(
        h.world().snapshot(),
        nfs_world::application::OUTBOUND_FRAME_BITS - 104,
    )
    .unwrap()
    {
        bindings.apply(&section).unwrap();
    }
    let chosen = h.run(5000, vec![logic(RESTART, target)]);
    for section in chosen
        .sections
        .iter()
        .chain(chosen.entries.iter().map(|e| &e.0))
    {
        bindings
            .apply(section)
            .expect("the restart must apply to the racing client's world");
    }
    assert!(
        chosen
            .sections
            .iter()
            .chain(chosen.entries.iter().map(|e| &e.0))
            .flat_map(|s| &s.records)
            .any(|r| r.id == human_actor && matches!(r.update, replication::Update::Actor(_))),
        "the human Actor keeps its route release"
    );
    for member in &members {
        let racer = member.ids.participant;
        assert_eq!(
            departure(&chosen, gm, racer),
            expected_departure(&h, true),
            "racer {racer}"
        );
        assert_eq!(
            position(&chosen, &h, gm, racer),
            Some((positions[&racer].into(), false))
        );
        assert!(chosen.deleted().contains(&member.ids.actor));
        assert!(chosen.deleted().contains(&member.ids.vehicle));
        assert!(h.world().get(racer).is_some(), "the participant stays");
    }
    assert!(h.race().ai.as_ref().unwrap().racers.members.is_empty());
    assert!(
        h.listener
            .event_state
            .delegated(&h.listener.players, h.listener.persona)
            .is_empty()
    );
    let owned = h
        .listener
        .players
        .ai_participants(HOST_SELECTOR as u8, h.listener.persona)
        .unwrap();
    assert!(
        members
            .iter()
            .all(|m| owned.iter().all(|o| o.participant != m.ids.participant)),
        "not adopted, not roaming"
    );
    h.run(5100, vec![]);
    let left = h.run(5200, vec![h.leave()]);
    let section = left
        .sections
        .iter()
        .find(|s| s.deleted.contains(&gm))
        .expect("the mode's deletion");
    for member in &members {
        assert!(
            section.deleted.contains(&member.ids.participant),
            "with the mode"
        );
        assert!(h.world().get(member.ids.participant).is_none());
    }
    assert_eq!(h.listener.event_state.restarts.len(), 1);
}

/// SPEC restart-rest §6.1 test 6 (R5a; E994 abandon rows 10008-10026,
/// E1023 abandon 28158): an abandon sends the nine mode calls per racer,
/// with no live-state or reset-volume leave, deletes nothing and leaves the
/// racers to the roaming population as before.
#[test]
fn abandon_departs_racers_and_keeps_them_adopted() {
    let mut h = harness();
    race(&mut h);
    super::restart::configure(&mut h);
    let gm = h.race().game_mode;
    let members = h.race().ai.as_ref().unwrap().racers.members.clone();
    let target = h.race().logics[&Logic::Leave];
    let chosen = h.run(5000, vec![logic(LEAVE, target)]);
    for member in &members {
        assert_eq!(
            departure(&chosen, gm, member.ids.participant),
            expected_departure(&h, false)
        );
        assert!(!chosen.deleted().contains(&member.ids.actor));
        assert!(!chosen.deleted().contains(&member.ids.vehicle));
    }
    assert!(h.race().ai.as_ref().unwrap().racers.members.is_empty());
    h.run(5100, vec![]);
    let left = h.run(5200, vec![h.leave()]);
    for member in &members {
        assert!(!left.deleted().contains(&member.ids.participant));
        assert!(h.world().get(member.ids.actor).is_some(), "roaming on");
    }
    assert!(h.listener.event_state.restarts.is_empty());
}

/// SPEC restart-rest §6.1 test 7 (R6; E994 12/12, E1023 30/30): the racers'
/// and the human's departure positions are their last published ones, at a
/// Restart and at an abandon (the human's was 1).
#[test]
fn departure_positions_carry_the_current_position() {
    for (event, which) in [(RESTART, Logic::Restart), (LEAVE, Logic::Leave)] {
        let mut h = harness();
        race(&mut h);
        super::restart::configure(&mut h);
        let p = h.participant;
        let gm = h.race().game_mode;
        let positions = publish_positions(&mut h);
        let target = h.race().logics[&which];
        let chosen = h.run(5000, vec![logic(event, target)]);
        for (&who, &at) in positions.iter().filter(|(who, _)| **who != p) {
            assert_eq!(position(&chosen, &h, gm, who), Some((at.into(), false)));
        }
        let exits = h.run(5100, vec![]);
        assert_eq!(position(&exits, &h, gm, p), Some((3, false)), "{event}");
    }
}

/// Regression (requalification K, restart D1; official E994 row 7001 and
/// R2 of the restart-rest specification, 4/4 relocation starts: the lock,
/// loading-screen and voice-suppression creations and the Alive-gated
/// deletions share one host frame, while the racers' 55 departure calls
/// drain over rows 7001-7016). Ours held the event logics' and the
/// presentation's deletions and the cooldown behind those calls, 200 ms
/// after the lock's creation. The choice's own changes now leave in the
/// pass's section, ahead of every departure call.
///
/// Regression (batch 3 restart order; official E994 rows 7001 and 7005,
/// E1023 R1 row 26204 and R4 row 188179, appendix 48 R7): the racers'
/// actors were deleted behind all of their departure calls, four host
/// frames after the choice (won-restart-007 replay, choice row 9229,
/// actors and cars row 9240). The official host deletes the racers'
/// actors in the choice frame and their cars one frame later, while their
/// departure calls still go out. Related case: the next frame carries only
/// the cars, and the entry behind the calls only the fade events.
#[test]
fn restart_choice_changes_do_not_wait_for_the_departure_calls() {
    use super::restart::{Sent, flush};
    let mut h = harness();
    race(&mut h);
    super::restart::configure(&mut h);
    let p = h.participant;
    let gm = h.race().game_mode;
    let members = h.race().ai.as_ref().unwrap().racers.members.clone();
    assert!(!members.is_empty());
    publish_positions(&mut h);
    let target = h.race().logics[&Logic::Restart];
    let logics: Vec<u16> = h.race().logics.values().copied().collect();
    // The presentation roles the relocation replaces (constructed fixture).
    let hud: Vec<u16> = h.listener.logic_ghosts[&p].values().copied().collect();
    assert!(!hud.is_empty());
    h.listener.outbound.rpcs.clear();
    h.listener
        .event_state
        .inputs
        .push_back(logic(RESTART, target));
    h.listener.advance_events(5000).unwrap();
    let sections: Vec<Section> = h.listener.outbound.sections.iter().cloned().collect();
    let entries: Vec<(Section, Vec<HostRpc>)> =
        h.listener.outbound.entries.iter().cloned().collect();
    let cooldown = h.listener.event_state.cooldowns.back().unwrap().1;
    let roles: Vec<u16> = h.listener.logic_ghosts[&p].values().copied().collect();
    let choice = sections
        .iter()
        .position(|s| s.deleted.contains(&target))
        .expect("the choice frame");
    let frame_deleted: Vec<u16> = sections[..=choice]
        .iter()
        .flat_map(|s| s.deleted.clone())
        .collect();
    let frame_created: Vec<u16> = sections[..=choice]
        .iter()
        .flat_map(|s| &s.records)
        .filter(|r| r.initial.is_some())
        .map(|r| r.id)
        .collect();
    for ghost in logics.iter().chain(&hud) {
        assert!(frame_deleted.contains(ghost), "{ghost} in the choice frame");
    }
    assert!(frame_created.contains(&cooldown), "cooldown");
    for role in &roles {
        assert!(frame_created.contains(role), "new role {role}");
    }
    // One frame later: the racers' cars, and nothing else.
    let next = &sections[choice + 1];
    assert_eq!(sections.len(), choice + 2);
    assert!(next.records.is_empty());
    let mut cars: Vec<u16> = members.iter().map(|m| m.ids.vehicle).collect();
    let mut next_deleted = next.deleted.clone();
    cars.sort_unstable();
    next_deleted.sort_unstable();
    assert_eq!(next_deleted, cars);
    for member in &members {
        assert!(
            frame_deleted.contains(&member.ids.actor),
            "actor {} in the choice frame",
            member.ids.actor
        );
        assert!(!frame_deleted.contains(&member.ids.vehicle));
    }
    assert_eq!(entries.len(), 1);
    let (behind, fades) = &entries[0];
    assert!(
        !fades.is_empty() && fades.iter().all(|rpc| matches!(rpc, HostRpc::Event(_))),
        "the fade events stay with the entry"
    );
    assert!(behind.deleted.is_empty() && behind.records.is_empty());
    // Flush order: the choice's sections, the cars' section, every
    // departure call, the entry.
    let sent = flush(&mut h);
    let departs = |s: &Sent| {
        matches!(s, Sent::Rpc(HostRpc::GameMode(c))
            if c.target == gm && members.iter().any(|m| c.reference == Some(m.ids.participant)))
    };
    let first_call = sent.iter().position(departs).expect("departure calls");
    let last_call = sent.iter().rposition(departs).unwrap();
    assert!(last_call - first_call + 1 >= 9 * members.len());
    let frame = sent
        .iter()
        .rposition(|s| matches!(s, Sent::Section(s) if s.deleted.contains(&target)))
        .expect("the choice section");
    let cars_frame = sent
        .iter()
        .position(|s| matches!(s, Sent::Section(s) if s.deleted.contains(&members[0].ids.vehicle)))
        .expect("the cars' section");
    let entry = sent
        .iter()
        .position(|s| matches!(s, Sent::Entry(_)))
        .expect("the entry");
    assert!(
        frame < cars_frame && cars_frame < first_call && last_call < entry,
        "{frame} {cars_frame} {first_call} {last_call} {entry}"
    );
}

/// One roaming racer with its car in the AI harness's world, spawned by the
/// rival population near its authored spawn (the population fixture's own
/// spawn), with the mesh namespace committed as the listener does.
fn roaming_racer(h: &mut Harness) -> nfs_world::replication::players::ai::Ids {
    let mut rivals = h.listener.rival_population.take().unwrap();
    rivals.set_limit(None);
    let mut population = h.listener.population.take().unwrap();
    let before = population.registrations().clone();
    let mut registry = before.clone();
    let ids = crate::rival_content::population::tests::spawn(
        &mut rivals,
        &mut h.listener.players,
        &mut registry,
        HOST_SELECTOR as u8,
    )
    .spawned
    .expect("the roaming racer's car");
    population.update_registrations(&before, registry).unwrap();
    h.listener.population = Some(population);
    h.listener.rival_population = Some(rivals);
    ids
}

/// Regression (batch 1b refplay, won-restart-007 with the client's spawn
/// report, restart-ours D4-vehicles-cleared-before-teleport: the roaming
/// racers' cars 256, 261, 283 and 357 were deleted at row 9337, 100 ms
/// after the Restart teleport at row 9331, by the free-roam focus rule
/// once the AI queue drained). Official: every non-local vehicle goes
/// within one host frame of the choice, before the teleport (appendix 48
/// R7 5/5 Restarts; E994 teleport at row 7197, +3.882 s), and none is
/// created before the destination (E994: first new vehicle at row 7585,
/// after the arrival).
///
/// Regression (batch 3 restart order): the world's AI cars went behind the
/// racers' departure calls with a STARTUP Leave and an S161 reset-volume
/// leave each, after the racers' cars and the local exits (won-restart-007
/// replay: racers' cars row 9240, local exits row 9247, world AI row 9250,
/// choice row 9229). Official E994: the non-race vehicles and their actors
/// in the choice frame (row 7001, with their participants' car release),
/// their participants one frame later (row 7005), and their STARTUP and
/// S161 Leaves only after the teleport (rows 7203 and 7208, one and two
/// frames after the teleport at row 7197, naming the deleted
/// participants). The roaming racer now goes that way: car and actor in
/// the choice frame, the participant in the next one, no call naming it
/// before the teleport; the participant is no AI focus until its
/// relocation; its Leaves are held until the teleport has been sent.
#[test]
fn restart_choice_deletes_the_roaming_racers_cars_before_the_teleport() {
    use nfs_world::participants::Stage;
    let mut h = harness();
    let roaming = roaming_racer(&mut h);
    race(&mut h);
    super::restart::configure(&mut h);
    let p = h.participant;
    assert!(h.world().get(roaming.vehicle).is_some());
    assert_eq!(h.listener.ai_focus().unwrap().len(), 1);
    let target = h.race().logics[&Logic::Restart];
    let chosen = h.run(5000, vec![logic(RESTART, target)]);
    let choice = chosen
        .sections
        .iter()
        .position(|s| s.deleted.contains(&target))
        .expect("the choice frame");
    for ghost in [roaming.actor, roaming.vehicle] {
        assert!(
            chosen.sections[choice].deleted.contains(&ghost),
            "{ghost} in the choice frame"
        );
    }
    assert!(
        chosen.sections[..=choice]
            .iter()
            .flat_map(|s| &s.records)
            .any(|r| r.id == roaming.participant
                && matches!(r.update, replication::Update::Participant(_))),
        "the participant's car release in the choice frame"
    );
    assert!(
        chosen.sections[choice + 1]
            .deleted
            .contains(&roaming.participant),
        "the participant one frame later"
    );
    for ghost in [roaming.participant, roaming.actor, roaming.vehicle] {
        assert!(h.world().get(ghost).is_none());
    }
    let names = |d: &Delivered| {
        d.rpcs
            .iter()
            .chain(d.entries.iter().flat_map(|(_, calls)| calls))
            .any(|rpc| rpc.objects().contains(&roaming.participant))
    };
    assert!(!names(&chosen), "no Leave at the choice");
    assert_eq!(h.listener.rival_population.as_ref().unwrap().count(), 0);
    assert!(h.listener.pending_teleports.is_empty());
    // Still in free roam until the client leaves the mode, but no AI focus,
    // so nothing returns before the destination.
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    assert!(h.listener.ai_focus().unwrap().is_empty());
    assert!(!names(&h.run(5100, vec![])));
    assert!(!names(&h.run(5200, vec![h.leave()])));
    let mut now = 5250;
    while h.listener.pending_teleports.is_empty() {
        assert!(now < 8000, "no teleport");
        assert!(h.listener.ai_focus().unwrap().is_empty(), "at {now}");
        assert!(!names(&h.run(now, vec![])), "no Leave before the teleport");
        now += 50;
    }
    assert!(h.world().get(roaming.vehicle).is_none());
    assert_eq!(h.listener.rival_population.as_ref().unwrap().count(), 0);
    // The Leaves wait for the teleport, then name the deleted participant.
    h.listener.release_teleported_spawns(usize::MAX);
    assert!(
        h.listener.outbound.rpcs.is_empty(),
        "the teleport is unsent"
    );
    h.listener.teleport_sent();
    h.listener.release_teleported_spawns(0);
    let released: Vec<HostRpc> = h.listener.outbound.rpcs.drain(..).collect();
    assert!(
        matches!(released.first(), Some(HostRpc::Participant(n))
            if n.participant == roaming.participant
                && n.call == nfs_world::participants::Call::Leave),
        "the STARTUP Leave first: {released:?}"
    );
    assert!(
        released
            .iter()
            .all(|rpc| rpc.objects().contains(&roaming.participant)),
        "{released:?}"
    );
    assert!(h.world().get(roaming.participant).is_none());
    h.listener.release_teleported_spawns(usize::MAX);
    assert!(h.listener.outbound.rpcs.is_empty(), "released once");
}

/// Related (Restart world AI Leaves): a relocation that ends without its
/// teleport, here a client that never acknowledges it so the teleport is
/// still unsent at the bound, sends the held Leaves with its recovery
/// (local policy, as the recovery; no official relocation missed a
/// reply), so none is left waiting for a teleport that never leaves.
#[test]
fn restart_recovery_without_the_teleport_sends_the_held_leaves() {
    let mut h = harness();
    let roaming = roaming_racer(&mut h);
    race(&mut h);
    super::restart::configure(&mut h);
    let target = h.race().logics[&Logic::Restart];
    h.run(5000, vec![logic(RESTART, target)]);
    h.run(5100, vec![]);
    h.run(5200, vec![h.leave()]);
    let mut now = 5250;
    while h.listener.pending_teleports.is_empty() {
        assert!(now < 8000, "no teleport");
        h.run(now, vec![]);
        now += 50;
    }
    let names = |d: &Delivered| -> Vec<HostRpc> {
        d.rpcs
            .iter()
            .chain(d.entries.iter().flat_map(|(_, calls)| calls))
            .copied()
            .filter(|rpc| rpc.objects().contains(&roaming.participant))
            .collect()
    };
    let bound = now - 50 + 180_000;
    assert!(names(&h.run(bound - 1, vec![])).is_empty());
    let recovered = h.run(bound, vec![]);
    assert!(h.listener.event_state.restarts.is_empty(), "recovered");
    assert!(h.listener.pending_teleports.is_empty());
    let sent = names(&recovered);
    assert!(
        matches!(sent.first(), Some(HostRpc::Participant(n))
            if n.call == nfs_world::participants::Call::Leave),
        "{sent:?}"
    );
    // Nothing is left waiting for the withdrawn teleport.
    h.listener.release_teleported_spawns(usize::MAX);
    assert!(names(&h.run(bound + 50, vec![])).is_empty());
}

/// Ambient traffic in the AI harness's world: up to `cars` cars of the
/// traffic fixture placed at once for (`connection`, `persona`).
fn world_traffic(
    h: &mut Harness,
    persona: u64,
    cars: usize,
) -> Vec<nfs_world::replication::players::ai::Ids> {
    let (mut traffic, content) = crate::traffic_content::population::tests::population();
    let ids = crate::traffic_content::population::tests::fill(
        &mut traffic,
        &mut h.listener.players,
        &content,
        HOST_SELECTOR as u8,
        persona,
        cars,
    );
    h.listener.traffic_population = Some(traffic);
    ids
}

/// Regression (batch 2 review of the Restart world clearing): a population
/// that refused `retire_all` failed the whole event pass through `?`, and
/// the world loop then tore the events down (`disable_events`), where the
/// populations' own advances only stop spawning. Failing case: a traffic
/// population recorded as another session's refuses (`UnknownObject`). Corrected
/// case: the Restart is still chosen and committed, the traffic stays as it
/// is for the focus rule, and the other population, the roaming racer, is
/// still cleared. Related case: the same choice with the traffic owned by
/// the listener clears it too
/// (`restart_choice_clears_the_largest_world_population_before_the_teleport`).
#[test]
fn restart_choice_survives_a_population_that_refuses_the_clearing() {
    let mut h = harness();
    let roaming = roaming_racer(&mut h);
    race(&mut h);
    super::restart::configure(&mut h);
    let persona = h.listener.persona;
    let traffic = world_traffic(&mut h, persona, 2);
    assert_eq!(traffic.len(), 2);
    crate::traffic_content::population::tests::set_owner(
        h.listener.traffic_population.as_mut().unwrap(),
        HOST_SELECTOR as u8,
        persona + 1,
    );
    let target = h.race().logics[&Logic::Restart];
    let chosen = h.run(5000, vec![logic(RESTART, target)]);
    assert!(chosen.deleted().contains(&target), "the choice committed");
    assert_eq!(h.race().exit, Some(Exit::Restart), "the Restart is chosen");
    assert!(h.listener.events.is_some() && !h.listener.event_state.failed);
    assert_eq!(h.listener.traffic_population.as_ref().unwrap().count(), 2);
    for car in &traffic {
        assert!(h.world().get(car.vehicle).is_some());
        assert!(!chosen.deleted().contains(&car.vehicle));
    }
    assert!(chosen.deleted().contains(&roaming.vehicle));
    assert_eq!(h.listener.rival_population.as_ref().unwrap().count(), 0);
    // The relocation goes on.
    h.run(5100, vec![]);
    h.run(5200, vec![h.leave()]);
    let mut now = 5250;
    while h.listener.pending_teleports.is_empty() {
        assert!(now < 8000, "no teleport");
        h.run(now, vec![]);
        now += 50;
    }
    assert!(h.listener.events.is_some() && !h.listener.event_state.failed);
}

/// Batch 3 budget check. The clearing shares the choice pass's queue
/// budget (`MAX_PENDING` sections, entries and calls; an over-budget pass
/// is retried, not committed). The largest population the server admits:
/// ambient traffic at its car limit (`MAX_CARS`, 113, which no traffic
/// setting reaches: 3x keeps at most 30 near a player and about 45-50 AI
/// cars crashed the client at 5x, `ai_settings`), the event's racers and a
/// roaming racer, up to the world's AI limit (`ai::MAX_AI`, 128). The
/// choice still commits in one pass with an empty queue: every frame fits
/// the session's frame, every car and actor goes in the choice frame or
/// one frame later, and every vehicle is gone before the teleport. No Leave
/// is queued before the teleport; each participant's STARTUP Leave, with
/// its reset-volume leave where it has one, is held and queued once the
/// teleport has been sent (official E994 rows 7203 and 7208, 10 of 10,
/// after the teleport at row 7197), within the notification queue's bound.
#[test]
fn restart_choice_clears_the_largest_world_population_before_the_teleport() {
    use crate::traffic_content::population::MAX_CARS;
    use nfs_world::replication::players::ai::MAX_AI;
    let mut h = harness();
    let roaming = roaming_racer(&mut h);
    race(&mut h);
    super::restart::configure(&mut h);
    let persona = h.listener.persona;
    let traffic = world_traffic(&mut h, persona, MAX_CARS);
    let members = h.race().ai.as_ref().unwrap().racers.members.clone();
    assert!(
        traffic.len() == MAX_CARS || h.listener.players.ai_count() == MAX_AI,
        "{} traffic cars, {} AI cars",
        traffic.len(),
        h.listener.players.ai_count()
    );
    assert!(traffic.len() > 100);
    let target = h.race().logics[&Logic::Restart];
    let chosen = h.run(5000, vec![logic(RESTART, target)]);
    assert!(chosen.deleted().contains(&target), "committed in one pass");
    assert_eq!(h.listener.traffic_population.as_ref().unwrap().count(), 0);
    assert_eq!(h.listener.rival_population.as_ref().unwrap().count(), 0);
    assert!(chosen.sections.len() + chosen.entries.len() <= crate::net::players::MAX_PENDING);
    for section in &chosen.sections {
        assert!(
            nfs_world::session::queued_replication_bits(section, &[])
                .is_ok_and(|bits| bits <= nfs_world::session::MAX_REPLICATION_FRAME_BITS),
            "every frame fits"
        );
    }
    let choice = chosen
        .sections
        .iter()
        .position(|s| s.deleted.contains(&target))
        .expect("the choice frame");
    let within = |ghost: u16, frames: std::ops::RangeInclusive<usize>| {
        chosen
            .sections
            .iter()
            .position(|s| s.deleted.contains(&ghost))
            .is_some_and(|at| frames.contains(&at))
    };
    let world: Vec<_> = traffic.iter().chain([&roaming]).collect();
    for car in &world {
        assert!(
            within(car.vehicle, 0..=choice),
            "{} in the choice frame",
            car.vehicle
        );
        assert!(within(car.actor, 0..=choice), "{}", car.actor);
        assert!(
            within(car.participant, choice + 1..=choice + 1),
            "{} one frame later",
            car.participant
        );
    }
    for member in &members {
        assert!(within(member.ids.vehicle, choice + 1..=choice + 1));
    }
    let participants: BTreeSet<u16> = world.iter().map(|car| car.participant).collect();
    let names = |d: &Delivered| {
        d.rpcs
            .iter()
            .chain(d.entries.iter().flat_map(|(_, calls)| calls))
            .flat_map(|rpc| rpc.objects())
            .any(|id| participants.contains(&id))
    };
    assert!(!names(&chosen), "no Leave at the choice");
    let mut deleted: BTreeSet<u16> = chosen.deleted().into_iter().collect();
    for (now, inputs) in [(5100, vec![]), (5200, vec![h.leave()])] {
        let pass = h.run(now, inputs);
        assert!(!names(&pass));
        deleted.extend(pass.deleted());
    }
    let mut now = 5250;
    while h.listener.pending_teleports.is_empty() {
        assert!(now < 8000, "no teleport");
        let pass = h.run(now, vec![]);
        assert!(!names(&pass), "no Leave before the teleport");
        deleted.extend(pass.deleted());
        now += 50;
    }
    for vehicle in world
        .iter()
        .map(|car| car.vehicle)
        .chain(members.iter().map(|m| m.ids.vehicle))
    {
        assert!(deleted.contains(&vehicle), "{vehicle} before the teleport");
        assert!(h.world().get(vehicle).is_none());
    }
    // After the teleport: one STARTUP Leave per world AI participant, each
    // ahead of its reset-volume leave, every one naming a deleted
    // participant.
    h.listener.teleport_sent();
    h.listener.release_teleported_spawns(0);
    let released: Vec<HostRpc> = h.listener.outbound.rpcs.drain(..).collect();
    assert!(released.len() <= nfs_world::session::MAX_RPC_QUEUE);
    let mut left = BTreeSet::new();
    for (index, rpc) in released.iter().enumerate() {
        match rpc {
            HostRpc::Participant(n) => {
                assert_eq!(n.call, nfs_world::participants::Call::Leave);
                assert!(left.insert(n.participant), "one Leave each");
            }
            HostRpc::WorldActivation(n) => {
                assert_eq!(
                    n.call,
                    nfs_world::world_activation::Call::StreamedParticipantLeave
                );
                let who = n.participant.unwrap();
                assert!(left.contains(&who), "{index}: after the STARTUP Leave");
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(left, participants);
    for participant in &participants {
        assert!(deleted.contains(participant));
        assert!(h.world().get(*participant).is_none());
    }
}

/// Ambient traffic and cops as the installed game hosts them
/// (`official_population`): `cars` traffic cars, then `cops` cars of the
/// police bundle, each bound to the police list as the cop pool binds it
/// (Cops selector 12 method 0). Their participants' live state is on
/// STARTUP selector 1 and their reset volumes on Gameplay selector 46, so
/// a real session takes their Leaves as it takes the installed game's.
fn official_traffic_and_cops(
    h: &mut Harness,
    persona: u64,
    cars: usize,
    cops: usize,
) -> [Vec<nfs_world::replication::players::ai::Ids>; 2] {
    official_traffic_cops_and_content(h, persona, cars, cops).0
}

/// [`official_traffic_and_cops`] with the traffic content the population
/// was placed from, for a test that also runs the traffic's own advance.
fn official_traffic_cops_and_content(
    h: &mut Harness,
    persona: u64,
    cars: usize,
    cops: usize,
) -> (
    [Vec<nfs_world::replication::players::ai::Ids>; 2],
    nfs_content::traffic::Content,
) {
    use crate::traffic_content::population::tests::{fill, make_police, official_population};
    let (mut traffic, content) = official_population(&mut h.listener.players);
    let mut place = |traffic: &mut crate::traffic_content::population::Population, n| {
        fill(
            traffic,
            &mut h.listener.players,
            &content,
            HOST_SELECTOR as u8,
            persona,
            n,
        )
    };
    let plain = place(&mut traffic, cars);
    assert!(traffic.cops().is_empty(), "traffic first");
    make_police(&mut traffic);
    let police = place(&mut traffic, cops);
    assert_eq!(traffic.cops().len(), cops, "every later car is a cop");
    h.listener.traffic_population = Some(traffic);
    ([plain, police], content)
}

/// Regression (full story regression of 8 December on server 87588941:
/// restart-007, won-restart-007, won-restart-007-withhold-leave and
/// won-restart-007-withhold-arrival, all passing on 2 December). Since the
/// traffic population hosts cops (11d4446e), a removed cop's changes carry
/// its police-list removal (Cops selector 12 method 1 `[Cops, cop]`) among
/// the Leaves. The Restart choice held every Leave of the cleared world
/// until its teleport had been sent, so that call was queued after the
/// cop's participant had been deleted, and the session refused it: the
/// world host stopped (`owned output rejected ... queue="RPC notification"
/// error=Some(Replication(UnknownObject))`, the last line of each case's
/// server.log, right after `restart's world AI leaves queued after the
/// teleport ... calls=32`, two more than the two Leaves of each of the 15
/// cleared cars). Only the STARTUP state Leave and the reset-volume leave
/// may name a deleted participant (`Host::leave_of_retired`).
///
/// The world here holds what the story run's holds at the Restart, bar the
/// roaming racers: the race's racers, ordinary traffic and cops, the
/// traffic's state endpoints being the installed game's
/// (`official_traffic_and_cops`). Every pass goes through the world loop's
/// own queueing (`queue_owned`) into a real session, from the choice until
/// the held Leaves have been sent. A roaming racer is left out because the
/// rival fixture's state endpoints are constructed ones, whose late Leaves
/// no real session admits; its clearing is checked on the listener
/// (`restart_choice_deletes_the_roaming_racers_cars_before_the_teleport`).
/// Failing before: the session refused the notification queue in the pass
/// after the teleport.
/// Corrected: nothing is refused; each cop is taken off the police list
/// ahead of its participant's deletion and before the teleport; the calls
/// after the teleport are the two Leaves alone, one STARTUP Leave for
/// every cleared participant, cops included. Related: the world's cars,
/// the cops' among them, still go in the choice pass ahead of every
/// participant.
// Spec: EVT-RST-001 (partly: a constructed race with racers, traffic and cops in the world restarts and the session accepts its output through the teleport and the Leaves after it; the new start and Amy's actual course are not driven here)
#[test]
fn restart_with_cops_in_the_world_is_accepted_by_the_session_through_the_teleport() {
    restart_with_cops_through_the_session(false);
}

/// Related: the same Restart while a call queued before the choice still
/// names one of the cleared participants, here a cop's police-list bind
/// (Cops selector 12 method 0). The clearing then stays behind every call
/// of the pass as one population change (`clear_world_ai`,
/// `behind_calls`); each cop's police-list removal still goes ahead of its
/// participant's deletion, and the session accepts all of it.
// Spec: EVT-RST-001 (partly: as above, with the world's clearing behind a call that still names a cleared participant)
#[test]
fn restart_with_cops_behind_a_queued_call_is_accepted_by_the_session_through_the_teleport() {
    restart_with_cops_through_the_session(true);
}

fn restart_with_cops_through_the_session(behind_a_call: bool) {
    use crate::net::players::test_wire;
    use crate::traffic_content::population::{COPS_BIND_SELECTOR, COPS_SCENE};
    #[derive(Debug, PartialEq)]
    enum Sent {
        Call(HostRpc),
        Deleted(u16),
    }
    let mut h = harness();
    race(&mut h);
    super::restart::configure(&mut h);
    let persona = h.listener.persona;
    let [traffic, cops] = official_traffic_and_cops(&mut h, persona, 2, 2);
    assert_eq!((traffic.len(), cops.len()), (2, 2));
    let police = h.listener.players.objects().scene(COPS_SCENE).unwrap();
    let (mut host, clock) = test_wire::session_with_world(&h.listener);
    let target = h.race().logics[&Logic::Restart];

    // One world loop pass: the event step, then the loop's own queueing
    // into the session and the session's poll. Returns what the step
    // produced, in the order the flush takes it (sections, calls, entries;
    // an entry's calls go ahead of its section).
    let pass = |h: &mut Harness,
                host: &mut nfs_world::session::Host,
                now: u64,
                inputs: Vec<Input>|
     -> Vec<Sent> {
        let before = test_wire::queued(&h.listener);
        h.listener.event_state.inputs.extend(inputs);
        h.listener
            .advance_events(now)
            .unwrap_or_else(|error| panic!("advance_events at {now}: {error:?}"));
        let mut sent = Vec::new();
        for section in h.listener.outbound.sections.iter().skip(before[0]) {
            sent.extend(section.deleted.iter().map(|&id| Sent::Deleted(id)));
        }
        sent.extend(
            h.listener
                .outbound
                .rpcs
                .iter()
                .skip(before[1])
                .map(|&rpc| Sent::Call(rpc)),
        );
        for (section, calls) in h.listener.outbound.entries.iter().skip(before[2]) {
            sent.extend(calls.iter().map(|&rpc| Sent::Call(rpc)));
            sent.extend(section.deleted.iter().map(|&id| Sent::Deleted(id)));
        }
        if let Err(end) = crate::net::queue_owned(&mut h.listener, host, now, 1) {
            panic!("the session refused the pass at {now}: {end:?}");
        }
        host.poll(now);
        sent
    };
    let start = clock.max(5000);
    if behind_a_call {
        let bind = crate::event_logic::call(
            h.listener.players.objects(),
            police,
            COPS_BIND_SELECTOR,
            0,
            Some(cops[0].participant),
            nfs_world::game_mode::Arguments::None,
        )
        .unwrap();
        h.listener.outbound.push_rpc(HostRpc::GameMode(bind));
    }
    let mut sent = pass(&mut h, &mut host, start, vec![logic(RESTART, target)]);
    assert_eq!(h.race().exit, Some(Exit::Restart), "the Restart is chosen");
    assert_eq!(h.listener.traffic_population.as_ref().unwrap().count(), 0);
    assert_eq!(h.listener.rival_population.as_ref().unwrap().count(), 0);
    // The world's cars, the cops' too, go in the choice pass, ahead of
    // every participant.
    let at = |sent: &[Sent], what: &Sent| sent.iter().position(|s| s == what);
    for car in traffic.iter().chain(&cops) {
        let vehicle = at(&sent, &Sent::Deleted(car.vehicle)).expect("the car at the choice");
        let actor = at(&sent, &Sent::Deleted(car.actor)).expect("the actor at the choice");
        let participant =
            at(&sent, &Sent::Deleted(car.participant)).expect("the participant at the choice");
        assert!(vehicle < participant && actor < participant, "{car:?}");
    }
    // The client leaves the mode once the host has asked it to.
    let mut now = start + 50;
    while !h.race().awaiting_leave {
        assert!(now < start + 5_000, "the mode never asked for the leave");
        sent.extend(pass(&mut h, &mut host, now, vec![]));
        now += 50;
    }
    let leave = h.leave();
    sent.extend(pass(&mut h, &mut host, now, vec![leave]));
    now += 50;
    // Until the teleport has been sent and the calls held for it have gone.
    let mut held: Vec<HostRpc> = Vec::new();
    loop {
        assert!(now < start + 10_000, "the held Leaves never left");
        let waiting: Vec<HostRpc> = h
            .listener
            .pending_teleport_calls
            .iter()
            .flat_map(|calls| calls.calls.iter().copied())
            .collect();
        if waiting.is_empty() && !held.is_empty() {
            break;
        }
        if !waiting.is_empty() {
            held = waiting;
        }
        sent.extend(pass(&mut h, &mut host, now, vec![]));
        now += 50;
    }
    // Before the teleport: each cop off the police list once, ahead of its
    // participant's deletion.
    for cop in &cops {
        let removals: Vec<usize> = sent
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                matches!(s, Sent::Call(HostRpc::GameMode(c))
                    if c.target == police && c.selector == COPS_BIND_SELECTOR
                        && c.method == 1 && c.reference == Some(cop.participant))
            })
            .map(|(index, _)| index)
            .collect();
        assert_eq!(removals.len(), 1, "one police-list removal: {removals:?}");
        let deleted = at(&sent, &Sent::Deleted(cop.participant)).unwrap();
        assert!(removals[0] < deleted, "{} < {deleted}", removals[0]);
        // The cop's car goes in the choice frame, ahead of the removal's
        // entry; behind a queued call the whole clearing follows the
        // removal instead.
        let car = at(&sent, &Sent::Deleted(cop.vehicle)).unwrap();
        assert_eq!(removals[0] < car, behind_a_call, "{} {car}", removals[0]);
    }
    let cleared: BTreeSet<u16> = traffic
        .iter()
        .chain(&cops)
        .map(|car| car.participant)
        .collect();
    assert!(
        !sent.iter().any(|s| matches!(s,
            Sent::Call(HostRpc::Participant(n)) if cleared.contains(&n.participant))),
        "no Leave before the teleport"
    );
    // After it: the two Leaves alone, a STARTUP Leave for each participant.
    let mut left = BTreeSet::new();
    for rpc in &held {
        match rpc {
            HostRpc::Participant(n) => {
                assert_eq!(n.call, nfs_world::participants::Call::Leave);
                assert!(left.insert(n.participant), "one Leave each");
            }
            HostRpc::WorldActivation(n) => {
                assert_eq!(
                    n.call,
                    nfs_world::world_activation::Call::StreamedParticipantLeave
                );
                assert!(left.contains(&n.participant.unwrap()));
            }
            other => panic!("held for the teleport: {other:?}"),
        }
    }
    assert_eq!(left, cleared);
    // The session took all of it and the listener holds nothing back.
    for _ in 0..40 {
        sent.extend(pass(&mut h, &mut host, now, vec![]));
        now += 50;
    }
    assert_eq!(h.listener.outbound.len(), (0, 0, 0));
    assert_eq!(host.rpc_progress().1, 0, "every call has been sent");
    assert_eq!(host.replication_progress().1, 0);
    for participant in &cleared {
        assert!(h.world().get(*participant).is_none());
    }
}

/// A Restart while the racer's pursuit is live (issue #409, the case the
/// Restart fix of 8 December left unexamined). No scenario gives the rule:
/// `specs/police/pursuit-cut-short.feature` (DRAFT) lists "a racer
/// restarting an event during a pursuit: never observed, not traced". This
/// test shows that the session takes every pass and records what the
/// server does, for the proposal
/// `specs/proposals/restart-during-a-pursuit.md`.
///
/// The world: the race's racers, two traffic cars and three cops on the
/// installed game's state endpoints (`official_traffic_and_cops`). The
/// first cop's sighting and a CopSmash after four smashes create the
/// pursuit at heat 2, the second cop joins the chase by its own sighting,
/// and then the second cop's car departs (`Population::depart`: goals,
/// actor and car gone, the participant kept because the pursuit still
/// lists it). The third cop chases nobody; the pursuit's ghosts name it
/// too.
///
/// Every pass runs the world loop's steps in its order (`world_ticks`:
/// traffic, events, pursuit) and its queueing into a real session
/// (`crate::net::queue_owned`), from the Restart choice until the teleport
/// has been sent. The traffic step is the listener's own from the pass
/// after the choice; in the choice's tick it ran before the event step,
/// with the racer still a focus, and is left out.
///
/// What the server does (recorded, not specified): while the pursuit
/// lives the world refuses to delete a cop its ghosts name, so the
/// choice's clearing of the traffic is refused whole and left to the focus
/// rule (`clear_world_ai`). The restarting racer is no focus, so a
/// traffic advance soon after (here in the third pass after the choice,
/// 150 ms) abandons the pursuit with no outcome (`abandon_pursuit`) and
/// retires every car: the pursuit's ghosts go, the
/// cops with cars leave the police list and are deleted with the traffic,
/// their Leaves in their own frames instead of after the teleport, and the
/// departed cop's participant is deleted without a second police-list
/// removal.
// Spec: EVT-RST-001 (partly: a constructed race restarts while the racer's pursuit is live and the session accepts every pass through the teleport; what becomes of the pursuit is given by no scenario and is recorded here as the server's behaviour)
#[test]
fn restart_during_a_live_pursuit_is_accepted_by_the_session_and_abandons_the_pursuit() {
    use crate::net::players::pursuits::tests::{
        LaneView, host_pursuits, lane_view, sighting, trigger_after_smashes,
    };
    use crate::net::players::test_wire;
    use crate::traffic_content::population::tests::depart_cop;
    use crate::traffic_content::population::{COPS_BIND_SELECTOR, COPS_SCENE};
    let mut h = harness();
    race(&mut h);
    super::restart::configure(&mut h);
    let persona = h.listener.persona;
    let pursued = h.participant;
    let ([traffic, cops], content) = official_traffic_cops_and_content(&mut h, persona, 2, 3);
    let police = h.listener.players.objects().scene(COPS_SCENE).unwrap();
    host_pursuits(&mut h.listener, None);
    let removal = |rpc: &HostRpc, cop: u16| {
        matches!(rpc, HostRpc::GameMode(c)
            if c.target == police && c.selector == COPS_BIND_SELECTOR
                && c.method == 1 && c.reference == Some(cop))
    };

    // The pursuit: created by the first cop, joined by the second.
    trigger_after_smashes(&mut h.listener, 1_000, cops[0].participant, pursued, 4);
    h.listener.advance_pursuit(1_050).unwrap();
    sighting(&mut h.listener, 2_000, cops[1].participant, pursued);
    h.listener.advance_pursuit(2_050).unwrap();
    let before = lane_view(&h.listener);
    let (racer, ghosts) = before.live.clone().expect("a live pursuit");
    assert_eq!(racer, pursued);
    assert!(!ghosts.is_empty());
    assert_eq!(
        before.chasers,
        [cops[0].participant, cops[1].participant],
        "both cops chase"
    );
    assert_eq!(before.racers.len(), 1, "the racer's offences are tracked");
    let held = h.listener.pursuit_held_cops();
    assert!(cops.iter().all(|cop| held.contains(&cop.participant)));
    // The second cop's car departs; the pursuit still lists the cop.
    let mut population = h.listener.traffic_population.take().unwrap();
    let departed = depart_cop(
        &mut population,
        &mut h.listener.players,
        HOST_SELECTOR as u8,
        persona,
        cops[1].participant,
    );
    assert!(departed.deleted.contains(&cops[1].vehicle));
    assert!(!departed.deleted.contains(&cops[1].participant));
    assert_eq!(
        departed
            .leave
            .iter()
            .filter(|rpc| removal(rpc, cops[1].participant))
            .count(),
        1,
        "off the police list at its departure"
    );
    assert_eq!(population.departed_cops(), [cops[1].participant]);
    h.listener.traffic_population = Some(population);
    assert!(h.world().get(cops[1].vehicle).is_none());
    assert!(h.world().get(cops[1].participant).is_some());
    assert!(
        h.listener
            .pursuit_held_cops()
            .contains(&cops[1].participant)
    );
    assert!(
        lane_view(&h.listener)
            .chasers
            .contains(&cops[1].participant)
    );

    // The session starts from this world; the setup's own output is not
    // part of the passes under test.
    h.listener.outbound = Default::default();
    let (mut host, clock) = test_wire::session_with_world(&h.listener);
    let target = h.race().logics[&Logic::Restart];
    let mut calls: Vec<HostRpc> = Vec::new();
    let mut deleted: Vec<u16> = Vec::new();
    let mut pass =
        |h: &mut Harness, host: &mut nfs_world::session::Host, now: u64, inputs: Vec<Input>| {
            let before = test_wire::queued(&h.listener);
            h.listener
                .advance_traffic(now)
                .unwrap_or_else(|error| panic!("advance_traffic at {now}: {error:?}"));
            h.listener.event_state.inputs.extend(inputs);
            h.listener
                .advance_events(now)
                .unwrap_or_else(|error| panic!("advance_events at {now}: {error:?}"));
            h.listener
                .advance_pursuit(now)
                .unwrap_or_else(|error| panic!("advance_pursuit at {now}: {error:?}"));
            for section in h.listener.outbound.sections.iter().skip(before[0]) {
                deleted.extend(section.deleted.iter().copied());
            }
            calls.extend(h.listener.outbound.rpcs.iter().skip(before[1]).copied());
            for (section, entry) in h.listener.outbound.entries.iter().skip(before[2]) {
                calls.extend(entry.iter().copied());
                deleted.extend(section.deleted.iter().copied());
            }
            if let Err(end) = crate::net::queue_owned(&mut h.listener, host, now, 1) {
                panic!("the session refused the pass at {now}: {end:?}");
            }
            host.poll(now);
        };
    let start = clock.max(5000);
    let content_before = host.content_progress().0;
    pass(&mut h, &mut host, start, vec![logic(RESTART, target)]);
    assert_eq!(h.race().exit, Some(Exit::Restart), "the Restart is chosen");
    h.listener.traffic_content = Some(Arc::new(content));
    // The client leaves the mode once the host has asked it to.
    let mut now = start + 50;
    while !h.race().awaiting_leave {
        assert!(now < start + 5_000, "the mode never asked for the leave");
        pass(&mut h, &mut host, now, vec![]);
        now += 50;
    }
    let leave = h.leave();
    pass(&mut h, &mut host, now, vec![leave]);
    now += 50;
    // Until the teleport (session content) has been sent, with whatever
    // was held for it.
    let mut held_calls: Vec<HostRpc> = Vec::new();
    loop {
        assert!(now < start + 10_000, "the teleport never left");
        held_calls.extend(
            h.listener
                .pending_teleport_calls
                .iter()
                .flat_map(|calls| calls.calls.iter().copied())
                .filter(|rpc| !held_calls.contains(rpc))
                .collect::<Vec<_>>(),
        );
        let (sent, waiting) = host.content_progress();
        if sent > content_before && waiting == 0 && h.listener.pending_teleport_calls.is_empty() {
            break;
        }
        pass(&mut h, &mut host, now, vec![]);
        now += 50;
    }
    for _ in 0..40 {
        pass(&mut h, &mut host, now, vec![]);
        now += 50;
    }
    // The session took all of it and the listener holds nothing back.
    assert_eq!(h.listener.outbound.len(), (0, 0, 0));
    assert_eq!(host.rpc_progress().1, 0, "every call has been sent");
    assert_eq!(host.replication_progress().1, 0);
    // The pursuit is gone with no outcome: no live mode, no chaser, no cop
    // held, no tracked racer (its remembered fines with it), nothing
    // queued, and the lane still takes pursuits.
    assert_eq!(lane_view(&h.listener), LaneView::default());
    assert!(h.listener.pursuit_held_cops().is_empty());
    for ghost in &ghosts {
        assert!(h.world().get(*ghost).is_none(), "pursuit ghost {ghost}");
        assert!(deleted.contains(ghost), "pursuit ghost {ghost} deleted");
    }
    // Every car of the world is gone, the departed cop's participant too.
    let population = h.listener.traffic_population.as_ref().unwrap();
    assert_eq!(population.count(), 0);
    assert!(population.departed_cops().is_empty());
    for car in traffic.iter().chain(&cops) {
        for id in [car.participant, car.actor, car.vehicle] {
            assert!(h.world().get(id).is_none(), "{car:?}");
        }
        assert!(deleted.contains(&car.participant), "{car:?}");
    }
    // Each cop with a car leaves the police list once; the departed cop
    // left it at its departure and is not named again.
    let all: Vec<HostRpc> = calls.iter().chain(&held_calls).copied().collect();
    for (cop, expected) in [(&cops[0], 1), (&cops[1], 0), (&cops[2], 1)] {
        assert_eq!(
            all.iter()
                .filter(|rpc| removal(rpc, cop.participant))
                .count(),
            expected,
            "{cop:?}"
        );
    }
    // Every car that still had its live state gets its STARTUP Leave, in
    // its own frame or after the teleport.
    for car in traffic.iter().chain([&cops[0], &cops[2]]) {
        assert_eq!(
            all.iter()
                .filter(|rpc| matches!(rpc, HostRpc::Participant(n)
                    if n.participant == car.participant
                        && n.call == nfs_world::participants::Call::Leave))
                .count(),
            1,
            "{car:?}"
        );
    }
}

/// Related: an abandon does not clear the world (official E994 abandon at
/// row 9993, 196.100 s: none of the 11 non-local vehicles alive at the
/// request is deleted within 1 s, the first two at +1.187 s, the rest 9 to
/// 50 s later; new vehicles are created from +1.986 s). The roaming
/// racer keeps its car and the participant stays an AI focus.
#[test]
fn abandon_keeps_the_roaming_racers_cars() {
    let mut h = harness();
    let roaming = roaming_racer(&mut h);
    race(&mut h);
    super::restart::configure(&mut h);
    let target = h.race().logics[&Logic::Leave];
    let chosen = h.run(5000, vec![logic(LEAVE, target)]);
    assert!(!chosen.deleted().contains(&roaming.vehicle));
    assert_eq!(h.listener.ai_focus().unwrap().len(), 1);
    h.run(5100, vec![]);
    let left = h.run(5200, vec![h.leave()]);
    assert!(!left.deleted().contains(&roaming.vehicle));
    assert!(h.world().get(roaming.vehicle).is_some());
    assert!(
        h.listener
            .rival_population
            .as_ref()
            .unwrap()
            .delegated(&h.listener.players, HOST_SELECTOR as u8, h.listener.persona)
            .contains_key(&roaming.vehicle)
    );
    assert_eq!(h.listener.ai_focus().unwrap().len(), 1);
}

// Executes: EVT-QUIT-001
// Spec: EVT-QUIT-001
#[test]
fn executes_evt_quit_001() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/events/leaving-timeout-crash.feature"
        )),
        "EVT-QUIT-001",
        || (Harness::with(time_trial_content()), 0),
        |(h, mode), keyword, step| {
            match (keyword, step) {
                ("Given", "the driver is racing a solo time trial") => {
                    h.run(1000, vec![h.start_crossing(2)]);
                    let prompt = h.listener.event_state.entries[&h.participant].areas
                        [&h.content.record_id()]
                        .area[1];
                    h.run(2000, vec![logic(START, prompt)]);
                    catalog::race_from_intro(h, 2000);
                    *mode = h.race().game_mode;
                    assert!(h.race().ai.is_none());
                }
                ("When", "the driver requests to leave before the finish") => {
                    let leave = h.race().logics[&Logic::Leave];
                    let mut calls = h.run(5000, vec![logic(LEAVE, leave)]).calls();
                    calls.extend(h.run(5100, vec![]).calls());
                    assert!(calls.contains(&(*mode, 0, 1, None)));
                }
                (
                    "Then",
                    "the server removes the event on the driver’s leave acknowledgement and does not award a finish",
                ) => {
                    assert!(h.race().awaiting_leave);
                    assert!(h.run(5200, vec![h.leave()]).deleted().contains(mode));
                    assert!(h.world().get(*mode).is_none());
                    assert!(h.listener.scoring_state.pending_awards.is_empty());
                }
                _ => return false,
            }
            true
        },
    );
}
