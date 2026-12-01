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
            .entries
            .iter()
            .flat_map(|e| &e.0.records)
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
/// pass's section, ahead of every departure call; the racers' cars and
/// actors still follow all of their calls (E1282 ordering).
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
    let frame_deleted: Vec<u16> = sections.iter().flat_map(|s| s.deleted.clone()).collect();
    let frame_created: Vec<u16> = sections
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
    assert_eq!(entries.len(), 1);
    let (behind, fades) = &entries[0];
    assert!(
        !fades.is_empty() && fades.iter().all(|rpc| matches!(rpc, HostRpc::Event(_))),
        "the fade events stay with the entry"
    );
    for member in &members {
        for ghost in [member.ids.actor, member.ids.vehicle] {
            assert!(behind.deleted.contains(&ghost), "{ghost} behind the calls");
            assert!(!frame_deleted.contains(&ghost));
        }
    }
    assert!(
        !behind
            .deleted
            .iter()
            .any(|g| logics.contains(g) || hud.contains(g)),
        "nothing of the choice frame waits"
    );
    // Flush order: the choice's sections, every departure call, the entry.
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
    let entry = sent
        .iter()
        .position(|s| matches!(s, Sent::Entry(_)))
        .expect("the entry");
    assert!(
        frame < first_call && last_call < entry,
        "{frame} {first_call} {last_call} {entry}"
    );
    assert!(
        !sent[..entry].iter().any(|s| matches!(s, Sent::Section(s)
            if members.iter().any(|m| s.deleted.contains(&m.ids.actor)
                || s.deleted.contains(&m.ids.vehicle)))),
        "no racer deletion before its calls"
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
/// within one host frame of the choice, before the teleport (E994: six
/// non-race vehicles in the choice frame, row 7001, +0.105 s; the racers'
/// cars at row 7005; teleport at row 7197, +3.882 s; appendix 48 R7 5/5
/// Restarts), and none is created before the destination (E994: first new
/// vehicle at row 7585, after the arrival). The choice pass now retires
/// the roaming racer with its car, its Leave ahead of the deletion; the
/// participant is no AI focus until its relocation; the teleport follows.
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
    for ghost in [roaming.participant, roaming.actor, roaming.vehicle] {
        assert!(
            chosen.deleted().contains(&ghost),
            "{ghost} in the choice pass"
        );
        assert!(h.world().get(ghost).is_none());
    }
    let leave = chosen
        .entries
        .iter()
        .position(|(_, calls)| {
            calls.iter().any(|rpc| {
                matches!(rpc, HostRpc::Participant(n) if n.participant == roaming.participant)
            })
        })
        .expect("the roaming racer's Leave");
    let deletion = chosen
        .entries
        .iter()
        .position(|(section, _)| section.deleted.contains(&roaming.vehicle))
        .expect("the roaming racer's deletion");
    assert!(leave < deletion, "Leave {leave} before deletion {deletion}");
    assert_eq!(h.listener.rival_population.as_ref().unwrap().count(), 0);
    assert!(h.listener.pending_teleports.is_empty());
    // Still in free roam until the client leaves the mode, but no AI focus,
    // so nothing returns before the destination.
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    assert!(h.listener.ai_focus().unwrap().is_empty());
    h.run(5100, vec![]);
    h.run(5200, vec![h.leave()]);
    let mut now = 5250;
    while h.listener.pending_teleports.is_empty() {
        assert!(now < 8000, "no teleport");
        assert!(h.listener.ai_focus().unwrap().is_empty(), "at {now}");
        h.run(now, vec![]);
        now += 50;
    }
    assert!(h.world().get(roaming.vehicle).is_none());
    assert_eq!(h.listener.rival_population.as_ref().unwrap().count(), 0);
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
