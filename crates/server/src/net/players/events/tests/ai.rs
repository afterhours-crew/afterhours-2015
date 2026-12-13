// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::rival_content::population::tests as rivals;
use nfs_world::replication::{Initial, Update};

pub(super) fn harness() -> Harness {
    harness_with(fixture::ai_content)
}

pub(super) fn restartable_harness() -> Harness {
    harness_with(|ai| fixture::ai_content_with(ai, super::restart::restartable))
}

fn harness_with(content: fn(crate::event_ai::Content) -> event_logic::Content) -> Harness {
    let (ai, mut world, mut registry) = rivals::event_fixture_with(HOST_SELECTOR as u8);
    let (rivals, _, _, messages) = rivals::fixture(HOST_SELECTOR as u8);
    let (participant, car) =
        crate::event_ai::tests::driver(&ai, &mut world, &mut registry, HOST_SELECTOR as u8);
    fixture::add_scenes(&mut world, 10);
    let content = Arc::new(content(ai));
    let mut population = Population::new(&messages).unwrap();
    let before = population.registrations().clone();
    population.update_registrations(&before, registry).unwrap();
    let mut listener = PlayerListener::new(100);
    listener.players = world;
    listener.population = Some(population);
    listener.rival_population = Some(rivals.with_limit(Some(0)));
    listener.events = Some(Arc::new(content.as_ref().clone().into()));
    listener.replication_origin_ms = Some(0);
    listener.world_cars.insert(car, (participant, true));
    let mut state = State::default();
    let mut out = Out::default();
    listener
        .event_join(
            &content,
            &listener.players,
            &mut state,
            participant,
            &mut out,
        )
        .unwrap();
    listener.event_state = state;
    Harness {
        listener,
        participant,
        car,
        content,
    }
}

fn start(h: &mut Harness) -> Delivered {
    h.run(1000, vec![h.start_crossing(2)]);
    let prompt =
        h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()].area[1];
    h.run(2000, vec![logic(START, prompt)])
}

#[test]
fn joining_and_leaving_the_mode_reserves_and_releases_its_roadblocks() {
    use crate::pursuit::roadblocks::{Event, Manager, REMOVED, RESERVED};
    use nfs_content::pursuit::roadblocks::{
        District, HEATS, Kind, Roadblock, Roadblocks, Settings,
    };

    let mut h = harness();
    let mut manager = Manager::new(Arc::new(Roadblocks {
        settings: Settings {
            update_period: 5.,
            min_distance: 100.,
            max_distance: 600.,
            despawn_timeout: 15.,
            probability: [[0.; HEATS]; 5],
        },
        districts: vec![District {
            name: "D1_Cops".into(),
            scene: fixture::RACE,
            roadblocks: vec![Roadblock {
                serializer: 5,
                kind: Kind::Static,
                use_facing: false,
                centre: [15., 0., 0.],
                forward: [1., 0., 0.],
                radius_squared: 1.,
            }],
        }],
    }));
    let mut frame = |h: &Harness, now| {
        h.listener
            .update_roadblock_courses(
                &mut manager,
                &[h.participant],
                &BTreeMap::from([(h.participant, [0.; 3])]),
                now,
            )
            .unwrap()
    };
    let event = |state| Event::State {
        district: 0,
        serializer: 5,
        state,
    };
    start(&mut h);
    assert!(frame(&h, 2.).is_empty());
    h.run(2100, vec![]);
    assert_eq!(frame(&h, 2.1), [event(RESERVED)]);
    assert!(frame(&h, 2.2).is_empty());
    let leave = h.race().logics[&Logic::Leave];
    h.run(2400, vec![logic(LEAVE, leave)]);
    h.run(2500, vec![]);
    // The root's release does not end the course: it is held until the
    // client's leave deletes the mode (OBSERVED official E994 run 02, the
    // abandon: root's release row 10026 at 196.685 s, the client's leave row
    // 10027, the deletion row 10031 at 196.787 s, and the course's eight
    // states, value 1, only in rows 10085 and 10091, 197.686 s on).
    let mut now = 2500;
    while !h.race().awaiting_leave {
        assert!(frame(&h, now as f64 / 1000.).is_empty());
        now += 100;
        assert!(now < 10_000, "the mode never asked for the leave");
        h.run(now, vec![]);
    }
    assert!(
        frame(&h, now as f64 / 1000.).is_empty(),
        "no release at the root's release"
    );
    let left = h.leave();
    h.run(now + 100, vec![left]);
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none(),
        "the client's leave ends the mode"
    );
    assert_eq!(frame(&h, (now + 100) as f64 / 1000.), [event(REMOVED)]);
    assert!(frame(&h, (now + 200) as f64 / 1000.).is_empty());
}

/// The game-mode calls of `delivered`'s entries.
fn entry_calls(delivered: &Delivered) -> Vec<(u16, u16, u32, Option<u16>)> {
    delivered
        .entries
        .iter()
        .flat_map(|(_, calls)| calls)
        .filter_map(|r| match r {
            HostRpc::GameMode(c) => Some((c.target, c.selector, c.method, c.reference)),
            _ => None,
        })
        .collect()
}

/// The AI goal records `sections` create.
fn goal_records<'a>(sections: impl IntoIterator<Item = &'a Section>) -> Vec<u16> {
    sections
        .into_iter()
        .flat_map(|s| &s.records)
        .filter(|r| {
            matches!(
                r.initial,
                Some(
                    Initial::GotoWaypointGoal(_)
                        | Initial::SpeedLimitGoal(_)
                        | Initial::ScriptedInputGoal(_)
                )
            )
        })
        .map(|r| r.id)
        .collect()
}

// Proposal: specs/proposals/opponent-intro-goals-follow-their-cars.md (not approved; no scenario ID yet)
pub(super) fn race(h: &mut Harness) {
    start(h);
    let driver = h.run(2100, vec![]);
    // The opponents' spawn calls leave with their goals, one frame after
    // the driver's start output.
    let follow = h.run(2200, vec![]);
    let gm = h.race().game_mode;
    let intro_state = h.content.spawner(names::INTRO_SEQUENCE).unwrap() as u16;
    for member in &h.race().ai.as_ref().unwrap().racers.members {
        let p = Some(member.ids.participant);
        assert!(
            driver
                .calls()
                .into_iter()
                .chain(entry_calls(&driver))
                .all(|(target, _, _, owner)| target != gm || owner != p),
            "no opponent spawn call with the driver's start output"
        );
        let calls: Vec<_> = entry_calls(&follow)
            .into_iter()
            .filter(|(target, _, _, owner)| *target == gm && *owner == p)
            .collect();
        assert_eq!(
            calls,
            [
                (gm, 0, 2, p),
                (gm, h.content.state(Gm::WaitForAi) as u16, 0, p),
                (gm, h.content.state(Gm::WaitForAi) as u16, 1, p),
                (gm, h.content.state(Gm::AiSpawned) as u16, 0, p),
                (gm, h.content.state(Gm::AiSpawned) as u16, 1, p),
                (gm, intro_state, 0, p),
            ],
            "AI spawn readiness uses its own authored state, not the root main state"
        );
    }
    finish_countdown(h);
}

/// A running race on a world that can also host police traffic.
pub(in crate::net::players) fn running_race(
    opponents: bool,
    already_finished: bool,
) -> (PlayerListener, u16, Vec<(u16, Input)>) {
    let mut h = harness();
    if opponents {
        race(&mut h);
    } else {
        h.content = Arc::new(fixture::content());
        h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
        start(&mut h);
        h.run(2100, vec![]);
        finish_countdown(&mut h);
    }
    assert!(h.listener.event_state.racing_in_event(h.participant));
    let cars: Vec<_> = h
        .race()
        .ai
        .iter()
        .flat_map(|grid| &grid.racers.members)
        .map(|m| (m.ids.actor, m.ids.vehicle))
        .collect();
    let mut crossings = Vec::new();
    for (actor, car) in cars {
        if already_finished {
            h.run(4_000, vec![checkpoint(&h, car, 6, 4.)]);
            h.run(4_500, vec![checkpoint(&h, car, 7, 4.5)]);
        } else {
            crossings.push((actor, checkpoint(&h, car, 6, 12.)));
        }
    }
    (h.listener, h.participant, crossings)
}

/// `running_race(false, false)` and the driver's two crossings that finish
/// it (checkpoint 6 at 30 s, the finish 7 at 60 s).
pub(in crate::net::players) fn solo_race_with_finish() -> (PlayerListener, u16, [Input; 2]) {
    let mut h = harness();
    h.content = Arc::new(fixture::content());
    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
    start(&mut h);
    h.run(2100, vec![]);
    finish_countdown(&mut h);
    assert!(h.listener.event_state.racing_in_event(h.participant));
    let finish = [h.checkpoint(6, 30.), h.checkpoint(7, 60.)];
    (h.listener, h.participant, finish)
}

fn finish_countdown(h: &mut Harness) {
    let intro = h.race().sequence.unwrap().1;
    h.run(3000, vec![logic(INTRO_READY, intro)]);
    h.run(3100, vec![h.completed(intro)]);
    h.run(3200, vec![]);
    let countdown = h.race().sequence.unwrap().1;
    h.run(3300, vec![h.completed(countdown)]);
    h.run(3400, vec![]);
}

// Proposal: specs/proposals/opponent-intro-goals-follow-their-cars.md (not approved; no scenario ID yet)
#[test]
fn the_opponents_intro_goals_follow_the_drivers_in_one_entry_with_their_spawn_calls() {
    let mut h = harness();
    start(&mut h);
    let driver = h.run(2100, vec![]);
    let own = h.race().goals.clone();
    assert!(!own.is_empty(), "the driver's intro goals");
    // The driver's goals alone in the driver's start output.
    let first = goal_records(
        driver
            .sections
            .iter()
            .chain(driver.entries.iter().map(|e| &e.0)),
    );
    assert_eq!(first, own, "only the driver's goals with its start output");
    let members = h.race().ai.as_ref().unwrap().racers.members.len();
    assert!(members > 0);
    let opponents = h.run(2200, vec![]);
    assert!(
        goal_records(&opponents.sections).is_empty(),
        "no opponent goal outside the entry"
    );
    assert_eq!(opponents.entries.len(), 1, "one entry: goals and calls");
    let (section, calls) = &opponents.entries[0];
    let goals = goal_records([section]);
    assert_eq!(
        goals.len(),
        members * own.len(),
        "every opponent's intro goals"
    );
    assert!(goals.iter().all(|g| !own.contains(g)));
    assert_eq!(calls.len(), members * 6, "every opponent's spawn calls");
    // Nothing more for the opponents' intro later.
    let after = h.run(2300, vec![]);
    assert!(
        goal_records(
            after
                .sections
                .iter()
                .chain(after.entries.iter().map(|e| &e.0))
        )
        .is_empty()
    );
}

// Proposal: specs/proposals/opponent-intro-goals-follow-their-cars.md (not approved; no scenario ID yet)
#[test]
fn an_opponent_intro_after_the_intro_ended_assigns_no_intro_goals() {
    let mut h = harness();
    start(&mut h);
    h.run(2100, vec![]);
    let intro = h.race().sequence.unwrap().1;
    h.run(2120, vec![logic(INTRO_READY, intro)]);
    h.run(2140, vec![h.completed(intro)]);
    assert_ne!(h.race().phase, Phase::Intro);
    let late = h.run(2200, vec![]);
    let gm = h.race().game_mode;
    assert!(
        goal_records(late.entries.iter().map(|e| &e.0)).is_empty(),
        "a race past its intro keeps its opponents' goals"
    );
    let members = h.race().ai.as_ref().unwrap().racers.members.len();
    assert_eq!(
        entry_calls(&late)
            .iter()
            .filter(|(target, _, _, _)| *target == gm)
            .count(),
        members * 6,
        "the spawn calls still go"
    );
}

// Proposal: specs/proposals/opponent-intro-goals-follow-their-cars.md (not approved; no scenario ID yet)
#[test]
fn each_opponent_switches_its_scripted_input_on_its_own_clock() {
    let mut h = harness_with(fixture::scripted_ai_content);
    start(&mut h);
    h.run(2100, vec![]);
    let own = h.race().goals.clone();
    assert_eq!(own.len(), 1, "the driver's scripted input");
    let entry = h.run(2200, vec![]);
    let theirs = goal_records(entry.entries.iter().map(|e| &e.0));
    let members = h.race().ai.as_ref().unwrap().racers.members.len();
    assert_eq!(theirs.len(), members, "one scripted input per opponent");
    // The driver switches at its intro's 6.0 s.
    h.run(7900, vec![]);
    let driver = h.run(8000, vec![]);
    assert_ne!(h.race().goals, own, "the driver switched");
    assert!(own.iter().all(|g| driver.deleted().contains(g)));
    assert!(
        theirs.iter().all(|g| !driver.deleted().contains(g)),
        "the opponents keep their first input at the driver's switch"
    );
    assert_eq!(
        goal_records(&driver.sections).len(),
        1,
        "the driver's goal only"
    );
    h.run(8100, vec![]);
    // Each opponent 6.0 s after its own first goal.
    let switch = h.run(8200, vec![]);
    assert!(theirs.iter().all(|g| switch.deleted().contains(g)));
    assert_eq!(goal_records(&switch.sections).len(), members);
}

// Proposal: specs/proposals/opponent-intro-goals-follow-their-cars.md (not approved; no scenario ID yet)
#[test]
fn an_opponent_switch_after_the_intro_ended_changes_nothing() {
    let mut h = harness_with(fixture::scripted_ai_content);
    start(&mut h);
    h.run(2100, vec![]);
    h.run(2200, vec![]);
    finish_countdown(&mut h);
    h.run(7900, vec![]);
    let late = h.run(8200, vec![]);
    assert!(
        late.sections
            .iter()
            .flat_map(|s| &s.records)
            .all(|r| !matches!(r.initial, Some(Initial::ScriptedInputGoal(_)))),
        "no scripted input after the intro"
    );
}

fn restartable_scripted_ai_content(ai: crate::event_ai::Content) -> event_logic::Content {
    fixture::scripted_ai_content_with(ai, super::restart::restartable)
}

fn opponent_switch(h: &Harness) -> Option<(u64, u16, Step)> {
    h.listener
        .event_state
        .steps
        .iter()
        .find(|(_, _, step)| matches!(step, Step::OpponentIntroSwitch { .. }))
        .copied()
}

// Proposal: specs/proposals/opponent-intro-goals-follow-their-cars.md (not approved; no scenario ID yet)
// Spec: EVT-RST-001
#[test]
fn a_restart_during_the_opponents_intro_clock_switches_the_new_grid_on_its_own_clock() {
    let mut h = harness_with(restartable_scripted_ai_content);
    start(&mut h);
    h.run(2100, vec![]);
    h.run(2200, vec![]);
    // The first race's opponents switch at 8,200 ms.
    let stale = opponent_switch(&h).expect("the first grid's switch is queued");
    assert_eq!(stale.0, 8200);
    finish_countdown(&mut h);
    super::restart::configure_lifecycle(&mut h);
    let mut sent = Vec::new();
    super::restart::restart_round(&mut h, 4000, &mut sent);
    super::restart::start_again(&mut h, 5100, &mut sent);
    // The new race is in its intro when the first grid's switch falls due.
    super::restart::zone_pass(&mut h, 5300, vec![], &mut sent);
    let entry = super::restart::zone_pass(&mut h, 5400, vec![], &mut sent);
    let theirs = goal_records(entry.entries.iter().map(|e| &e.0));
    let members = h.race().ai.as_ref().unwrap().racers.members.len();
    assert_eq!(theirs.len(), members, "the new grid's first inputs");
    let own = opponent_switch(&h).expect("the new grid's switch is queued");
    assert_eq!(own.0, 11_400, "6.0 s after the new grid's own first goal");
    assert_ne!(own.2, stale.2, "the new start has its own token");
    // The new start dropped the first race's switch; one that was still
    // queued (requeued here) would not touch the new grid either.
    assert!(
        !h.listener
            .event_state
            .steps
            .iter()
            .any(|step| step.2 == stale.2)
    );
    let Step::OpponentIntroSwitch { start: first } = stale.2 else {
        unreachable!()
    };
    h.listener.event_state.steps.push_back(stale);
    h.listener.event_state.steps.push_back((
        6000,
        h.participant,
        Step::OpponentIntro { start: first },
    ));
    let again = super::restart::zone_pass(&mut h, 6000, vec![], &mut sent);
    assert!(
        again.entries.is_empty(),
        "an earlier start's opponent intro queues nothing for the new grid"
    );
    for now in [8000, 8100, 8200, 8300] {
        let early = super::restart::zone_pass(&mut h, now, vec![], &mut sent);
        assert_eq!(h.race().phase, Phase::Intro);
        assert!(
            theirs.iter().all(|g| !early.deleted().contains(g)),
            "no switch of the new grid at {now} ms"
        );
    }
    h.run(11_300, vec![]);
    let switch = h.run(11_400, vec![]);
    assert!(theirs.iter().all(|g| switch.deleted().contains(g)));
    assert_eq!(goal_records(&switch.sections).len(), members);
}

// Proposal: specs/proposals/opponent-intro-goals-follow-their-cars.md (not approved; no scenario ID yet)
#[test]
fn no_opponent_goal_and_no_call_queue_no_entry() {
    assert!(
        crate::net::players::events::ai::intro_entries(Vec::new(), Vec::new())
            .unwrap()
            .is_empty()
    );
}

// Proposal: specs/proposals/opponent-intro-goals-follow-their-cars.md (not approved; no scenario ID yet)
#[test]
fn many_opponents_intro_goals_split_into_admitted_entries_in_order() {
    let mut h = harness();
    start(&mut h);
    h.run(2100, vec![]);
    let (section, calls) = h.run(2200, vec![]).entries.remove(0);
    let change = nfs_world::replication::players::ai::GoalChanges {
        goals: Vec::new(),
        records: section.records.clone(),
        deleted: Vec::new(),
    };
    let many = 400;
    let all_calls: Vec<HostRpc> = calls
        .iter()
        .cycle()
        .take(calls.len() * 20)
        .copied()
        .collect();
    let entries =
        crate::net::players::events::ai::intro_entries(vec![change; many], all_calls.clone())
            .unwrap();
    assert!(entries.len() > 1, "more than one frame of goals");
    for (section, calls) in &entries {
        assert!(crate::net::players::entry_admitted(section, calls));
    }
    let ids: Vec<u16> = entries
        .iter()
        .flat_map(|(s, _)| s.records.iter().map(|r| r.id))
        .collect();
    let expected: Vec<u16> = (0..many)
        .flat_map(|_| section.records.iter().map(|r| r.id))
        .collect();
    assert_eq!(ids, expected, "every goal, in order");
    let sent: Vec<HostRpc> = entries.into_iter().flat_map(|(_, c)| c).collect();
    assert_eq!(sent, all_calls, "every call, in order, after the goals");
}

pub(super) fn checkpoint(h: &Harness, car: u16, serializer: usize, time: f64) -> Input {
    let bits = time.to_bits();
    rpc(
        &[h.scene(), car],
        h.selector(serializer),
        2,
        &[(bits >> 32, 32), (bits & 0xffff_ffff, 32), (0, 7)],
    )
}

#[test]
fn a_crash_keeps_the_race_opponents_and_scoring_until_driving_resumes() {
    use nfs_world::participants::Stage;
    let mut h = harness();
    race(&mut h);
    let race_content = h.content.clone();
    super::restart::configure(&mut h);
    // Reuse the lifecycle setup, retaining the racing fixture's navigation.
    h.content = race_content;
    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
    let p = h.participant;
    let game_mode = h.race().game_mode;
    let opponents = h
        .listener
        .event_state
        .delegated(&h.listener.players, h.listener.persona);
    let scoring = h.listener.desired_scoring(true);
    assert!(
        scoring[&p]
            .iter()
            .any(|(kind, _)| *kind == crate::scoring::Which::Event)
    );
    h.listener.participants.crashed(p).unwrap();
    h.listener.free_roam_presented.clear();
    assert_eq!(h.listener.participants.stage(p), Some(Stage::Crashing));
    let during = h.run(5000, vec![]);
    assert!(!during.deleted().contains(&game_mode));
    assert_eq!(h.race().game_mode, game_mode);
    assert_eq!(h.listener.desired_scoring(true), scoring);
    assert_eq!(h.listener.ai_focus().unwrap().len(), 1);
    assert_eq!(
        h.listener
            .event_state
            .delegated(&h.listener.players, h.listener.persona),
        opponents
    );
    assert!(h.listener.event_suspended.contains(&p));
    assert!(h.listener.scoring_state.pending_awards.is_empty());
    h.listener.participants.recovered(p).unwrap();
    h.listener.free_roam_presented.insert(p);
    h.run(5100, vec![]);
    assert_eq!(h.race().game_mode, game_mode);
    assert_eq!(h.listener.desired_scoring(true), scoring);
    // The next checkpoint still applies to the same race after recovery.
    let resumed = h.run(6000, vec![h.checkpoint(6, 30.)]);
    assert!(resumed.rpcs.iter().any(|call| matches!(call,
        HostRpc::GameMode(call) if matches!(call.arguments,
            Arguments::Progress { passed: 0, .. }))));
    assert_eq!(h.race().game_mode, game_mode);
    assert!(h.listener.scoring_state.pending_awards.is_empty());
}

/// #409 round 37 (amy-won-approach, join4): the recovery completed and a full
/// event pass ran before the world activation re-presented the driver in
/// free roam; the pass read the racer as departed and tore the race down.
// Spec: EVT-QUIT-002
#[test]
fn a_pass_between_the_recovery_and_the_free_roam_presentation_keeps_the_race() {
    use nfs_world::participants::Stage;
    let mut h = harness();
    race(&mut h);
    let race_content = h.content.clone();
    super::restart::configure(&mut h);
    h.content = race_content;
    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
    let p = h.participant;
    let game_mode = h.race().game_mode;
    let scoring = h.listener.desired_scoring(true);
    assert!(
        h.listener.event_state.active.contains(&p),
        "kept in free roam while racing"
    );
    h.listener.participants.crashed(p).unwrap();
    // The activation pass retires the presentation while the car crashes.
    h.listener.free_roam_presented.clear();
    h.run(5000, vec![]);
    h.listener.participants.recovered(p).unwrap();
    assert_eq!(h.listener.participants.stage(p), Some(Stage::FreeRoam));
    // A full pass before the activation pass presents the driver again.
    let between = h.run(5050, vec![]);
    assert!(!between.deleted().contains(&game_mode));
    assert_eq!(h.race().game_mode, game_mode);
    assert!(h.listener.event_state.active.contains(&p));
    h.listener.free_roam_presented.insert(p);
    h.run(5100, vec![]);
    assert_eq!(h.race().game_mode, game_mode);
    assert_eq!(h.listener.desired_scoring(true), scoring);
    // The next checkpoint still applies to the same race.
    let resumed = h.run(6000, vec![h.checkpoint(6, 30.)]);
    assert!(resumed.rpcs.iter().any(|call| matches!(call,
        HostRpc::GameMode(call) if matches!(call.arguments,
            Arguments::Progress { passed: 0, .. }))));
    assert!(h.listener.scoring_state.pending_awards.is_empty());
}

#[test]
fn restart_populates_the_destination_while_rendering_is_still_loading() {
    let mut h = harness();
    race(&mut h);
    super::restart::configure(&mut h);
    let p = h.participant;
    assert_eq!(h.listener.ai_focus().unwrap().len(), 1);
    let target = h.race().logics[&Logic::Restart];
    h.run(5000, vec![logic(RESTART, target)]);
    h.run(5100, vec![]);
    h.run(5200, vec![h.leave()]);
    // Free roam is left once the session took the leave pass's output.
    h.run(5300, vec![]);
    // Activation has retired the old free-roam presentation.
    h.listener.free_roam_presented.clear();
    assert!(h.listener.ai_focus().unwrap().is_empty());
    h.run(5400, vec![]);
    h.run(5500, vec![]);
    h.run(5600, vec![]);
    assert!(h.listener.ai_focus().unwrap().is_empty());
    let x = h.listener.participants.exit_bindings().unwrap();
    h.run(
        5700,
        vec![rpc(
            &[x.state_77.scene, p],
            x.state_77.selector,
            3,
            &[(0, 7)],
        )],
    );
    assert_eq!(h.listener.ai_focus().unwrap().len(), 1);
    assert!(h.listener.free_roam_presented.is_empty());
    assert_eq!(
        h.listener.participants.stage(p),
        Some(nfs_world::participants::Stage::Relocating)
    );
    assert!(h.listener.event_suspended.contains(&p));
}

#[test]
fn active_standings_update_but_finished_racers_stay_out_of_the_collector() {
    let mut h = harness();
    race(&mut h);
    let member = h.race().ai.as_ref().unwrap().racers.members[0];
    let game_mode = h.race().game_mode;
    let positions = |delivered: &Delivered| {
        delivered
            .rpcs
            .iter()
            .filter_map(|rpc| match rpc {
                HostRpc::GameMode(call) if call.target == game_mode => match call.arguments {
                    Arguments::EventPosition { position, active } => {
                        Some((call.reference.unwrap(), position, active))
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(h.race().ai.as_ref().unwrap().positions.len(), 3);
    // Unchanged ranks do not resend the complete field every refresh.
    assert!(positions(&h.run(6000, vec![])).is_empty());

    h.run(6100, vec![checkpoint(&h, member.ids.vehicle, 6, 6.1)]);
    let finished = h.run(6200, vec![checkpoint(&h, member.ids.vehicle, 7, 6.2)]);
    let finish = positions(&finished);
    assert_eq!(finish, vec![(member.ids.participant, 1, false)]);
    let waypoints = h.content.state(Gm::Waypoints) as u16;
    let finish_state = h.content.state(Gm::Finish) as u16;
    let reporting = h.content.state(Gm::ResultReporting) as u16;
    let outro = h.content.spawner(names::OUTRO_SEQUENCE).unwrap() as u16;
    let transitions: Vec<_> = finished
        .calls()
        .into_iter()
        .filter(|(target, selector, method, p)| {
            *target == game_mode
                && *p == Some(member.ids.participant)
                && *method < 2
                && [waypoints, finish_state, reporting, outro].contains(selector)
        })
        .collect();
    assert_eq!(
        transitions,
        [
            (game_mode, waypoints, 1, Some(member.ids.participant)),
            (game_mode, finish_state, 0, Some(member.ids.participant)),
            (game_mode, finish_state, 1, Some(member.ids.participant)),
            (game_mode, outro, 0, Some(member.ids.participant)),
        ],
        "AI must cross the finish state before its outro; result reporting is a later transition"
    );
    let later = positions(&h.run(9000, vec![]));
    assert!(
        later
            .iter()
            .all(|(id, position, active)| *id != member.ids.participant
                && *active
                && *position >= 2)
    );

    let human = h.participant;
    h.run(9100, vec![h.checkpoint(6, 9.1), h.checkpoint(7, 9.2)]);
    let human_finish = positions(&h.run(9300, vec![]));
    assert_eq!(human_finish, vec![(human, 2, false)]);
    assert!(
        positions(&h.run(12_000, vec![]))
            .iter()
            .all(|(id, _, _)| *id != human && *id != member.ids.participant)
    );
    assert_eq!(h.race().finish.unwrap().position, 2);
}

#[test]
fn overtakes_refresh_both_presentations_on_authored_cadence_and_retry_under_pressure() {
    use nfs_world::replication::vehicle::chassis::Controls;
    let mut h = harness();
    race(&mut h);
    let members = h.race().ai.as_ref().unwrap().racers.members.clone();
    let human = h.participant;
    let game_mode = h.race().game_mode;
    let local = h
        .content
        .state_call(
            h.world(),
            game_mode,
            Gm::LocalPosition,
            0,
            None,
            Arguments::Word(1),
        )
        .unwrap()
        .selector;
    let place = |h: &mut Harness, member: Option<usize>, x: f32| {
        let world = &mut h.listener.players;
        let physics = match member {
            Some(i) => {
                world.ai_vehicle_physics(HOST_SELECTOR as u8, 100, members[i].selection.car_key)
            }
            None => world.vehicle_physics(HOST_SELECTOR as u8, 100, h.car),
        }
        .unwrap();
        let mut motion = physics.decode([0.; 3]).unwrap();
        motion.position = [x, 0., 0.];
        let physics = motion.encode([0.; 3], &Controls::new(4).unwrap()).unwrap();
        match member {
            Some(i) => world.set_ai_vehicle_physics(
                HOST_SELECTOR as u8,
                100,
                members[i].selection.car_key,
                physics,
            ),
            None => world.set_vehicle_physics(HOST_SELECTOR as u8, 100, h.car, physics),
        }
        .unwrap();
    };
    let positions = |d: &Delivered| {
        d.rpcs
            .iter()
            .filter_map(|rpc| match rpc {
                HostRpc::GameMode(c) if c.target == game_mode => match c.arguments {
                    Arguments::EventPosition {
                        position,
                        active: true,
                    } => Some((c.reference.unwrap(), position)),
                    _ => None,
                },
                _ => None,
            })
            .collect::<BTreeMap<_, _>>()
    };
    let hud = |d: &Delivered| {
        d.rpcs
            .iter()
            .filter_map(|rpc| match rpc {
                HostRpc::GameMode(c) if c.target == game_mode && c.selector == local => {
                    match c.arguments {
                        Arguments::Word(v) => Some(v),
                        _ => None,
                    }
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    place(&mut h, None, 4.);
    place(&mut h, Some(0), 2.);
    place(&mut h, Some(1), 6.);
    let baseline = h.run(4000, vec![]);
    assert_eq!(h.race().ai.as_ref().unwrap().positions[&human], 2);
    place(&mut h, None, 8.);
    let early = h.run(4299, vec![]);
    assert!(positions(&early).is_empty());
    assert!(hud(&early).is_empty());
    // A full queue cannot consume the refresh or mark unsent positions sent.
    let call = *baseline.rpcs.first().unwrap();
    h.listener.outbound.rpcs.clear();
    h.listener
        .outbound
        .resize_rpcs(nfs_world::session::MAX_RPC_QUEUE, call);
    h.listener.advance_events(4300).unwrap();
    assert_eq!(h.race().ai.as_ref().unwrap().positions[&human], 2);
    h.listener.outbound.rpcs.clear();
    let changed = h.run(4301, vec![]);
    assert_eq!(
        positions(&changed),
        BTreeMap::from([(human, 1), (members[1].ids.participant, 2)])
    );
    assert_eq!(hud(&changed), [1]);
    assert!(positions(&h.run(4601, vec![])).is_empty());
    // A failed road lookup for one opponent must not suppress the others.
    place(&mut h, Some(1), 5000.);
    place(&mut h, Some(0), 9.);
    let changed = h.run(4901, vec![]);
    assert_eq!(
        positions(&changed),
        BTreeMap::from([
            (human, 3),
            (members[0].ids.participant, 2),
            (members[1].ids.participant, 1),
        ])
    );
    assert_eq!(hud(&changed), [3]);
    // Returning to the road restores ordinary distance ranking.
    place(&mut h, Some(1), 1.);
    let changed = h.run(5201, vec![]);
    assert_eq!(
        positions(&changed),
        BTreeMap::from([
            (human, 2),
            (members[0].ids.participant, 1),
            (members[1].ids.participant, 3),
        ])
    );
    assert_eq!(hud(&changed), [2]);
}

#[test]
fn event_racers_join_the_location_map_after_creation_and_survive_adoption_once() {
    let mut h = harness();
    assert_eq!(
        h.listener
            .rival_map(&h.listener.players, &h.listener.intro_modes),
        Ok(Some(vec![]))
    );
    start(&mut h);
    assert_eq!(
        h.listener.players.player_participants().collect::<Vec<_>>(),
        vec![h.participant]
    );
    assert!(
        h.content
            .invitation_update(&mut h.listener.players, 1)
            .unwrap()
            .is_none()
    );
    let members = h.race().ai.as_ref().unwrap().racers.members.clone();
    let expected: BTreeMap<_, _> = members
        .iter()
        .map(|m| {
            (
                m.ids.participant,
                h.listener
                    .players
                    .ai_vehicle_physics(HOST_SELECTOR as u8, 100, m.selection.car_key)
                    .unwrap()
                    .decode([0.; 3])
                    .unwrap()
                    .position,
            )
        })
        .collect();
    let check = |h: &Harness| {
        let locations = h
            .listener
            .rival_map(&h.listener.players, &h.listener.intro_modes)
            .unwrap()
            .unwrap();
        assert_eq!(locations.len(), members.len());
        assert_eq!(locations.into_iter().collect::<BTreeMap<_, _>>(), expected);
    };
    check(&h);
    // Creation sections must reach the client before any map references.
    h.listener
        .outbound
        .push_entry((returning::empty_section(), Vec::new()));
    assert_eq!(
        h.listener
            .rival_map(&h.listener.players, &h.listener.intro_modes),
        Ok(None)
    );
    h.listener.outbound.entries.clear();
    check(&h);

    h.run(2100, vec![]);
    let intro = h.race().sequence.unwrap().1;
    h.run(3000, vec![logic(INTRO_READY, intro)]);
    h.run(3100, vec![h.completed(intro)]);
    h.run(3200, vec![]);
    let countdown = h.race().sequence.unwrap().1;
    h.run(3300, vec![h.completed(countdown)]);
    h.run(3400, vec![]);
    check(&h);
    let ai = members[0];
    h.run(4100, vec![checkpoint(&h, ai.ids.vehicle, 6, 4.1)]);
    h.run(4200, vec![checkpoint(&h, ai.ids.vehicle, 7, 4.2)]);
    check(&h);
    h.run(34_200, vec![]);
    assert_eq!(h.race().ai.as_ref().unwrap().racers.members.len(), 1);
    check(&h);
    // Abandon adopts the remaining opponent; neither marker disappears or
    // becomes a duplicate as the game mode is released.
    let leave = h.race().logics[&Logic::Leave];
    h.run(34_300, vec![logic(LEAVE, leave)]);
    check(&h);
    h.run(34_400, vec![]);
    h.run(34_500, vec![h.leave()]);
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none()
    );
    check(&h);
    assert_eq!(
        h.listener.event_state.locations(&h.listener.players, 100),
        Ok(vec![])
    );
}

#[test]
fn human_rewards_follow_finish_order_even_after_opponents_leave_the_game_mode() {
    for opponents_finished in 0..=2 {
        let mut h = harness();
        h.listener.logic = Harness::new().listener.logic;
        race(&mut h);
        let members = h.race().ai.as_ref().unwrap().racers.members.clone();
        for (i, member) in members.iter().take(opponents_finished).enumerate() {
            let time = 4. + i as f64;
            h.run(
                4000 + i as u64 * 1000,
                vec![
                    checkpoint(&h, member.ids.vehicle, 6, time),
                    checkpoint(&h, member.ids.vehicle, 7, time + 0.1),
                ],
            );
        }
        // Retire finished AIs before the human finishes. The payout comparison
        // still uses three original members, including the adopted racers.
        h.run(36_000, vec![]);
        assert!(h.listener.scoring_state.pending_awards.is_empty());
        h.run(37_000, vec![h.checkpoint(6, 37.), h.checkpoint(7, 37.1)]);
        let (cash, rep) = [(2000, 9000), (1000, 7000), (500, 1500)][opponents_finished];
        let awards = &h.listener.scoring_state.pending_awards;
        assert_eq!(awards.len(), 1);
        let award = &awards[0];
        let completion = award.event.as_ref().unwrap();
        assert_eq!(
            (completion.position, completion.cash, completion.rep.total),
            (opponents_finished as u32, cash, rep)
        );
        assert_eq!(award.credit.total, rep);
        assert_eq!(h.race().finish.unwrap().participants, 3);
        h.run(38_000, vec![h.checkpoint(7, 38.)]);
        assert_eq!(h.listener.scoring_state.pending_awards.len(), 1);
    }
}

#[test]
fn grid_and_human_have_independent_progress_and_teardown_preserves_ai_cars() {
    let mut h = harness();
    race(&mut h);
    let members = h.race().ai.as_ref().unwrap().racers.members.clone();
    assert_eq!(members.len(), 2);
    assert_eq!(h.listener.delegated_ai(&h.listener.players).len(), 2);
    let group = h.race().route.as_ref().unwrap().pacing().unwrap();
    let ai = members[0];
    // A rival finishing first must not finish the human or pay their rewards.
    let wrong = h.run(4000, vec![checkpoint(&h, ai.ids.vehicle, 7, 4.)]);
    assert!(wrong.created().is_empty());
    h.run(4100, vec![checkpoint(&h, ai.ids.vehicle, 6, 4.1)]);
    let finished = h.run(4200, vec![checkpoint(&h, ai.ids.vehicle, 7, 4.2)]);
    assert_eq!(h.race().phase, Phase::Racing);
    assert!(h.listener.scoring_state.pending_awards.is_empty());
    assert!(finished.sections.iter().flat_map(|s| &s.records).any(
        |r| matches!(r.initial, Some(Initial::WanderGoal(ref w)) if w.flags == [false, true, true])
    ));
    assert_eq!(
        h.race()
            .progress
            .as_ref()
            .unwrap()
            .participant(ai.ids.participant)
            .unwrap()
            .finished,
        Some(1)
    );
    let snapshot = h.world().snapshot();
    h.run(4300, vec![checkpoint(&h, ai.ids.vehicle, 7, 4.2)]);
    assert_eq!(h.world().snapshot(), snapshot);
    h.run(4400, vec![h.checkpoint(6, 4.4)]);
    h.run(4500, vec![h.checkpoint(7, 4.5)]);
    assert_eq!(h.race().finish.unwrap().position, 2);
    assert_eq!(h.race().phase, Phase::Outro);
    assert_eq!(
        h.race().route.as_ref().unwrap().members(),
        &[members[1].ids.participant]
    );
    h.run(4700, vec![]);
    let outro = h.race().sequence.unwrap().1;
    h.run(4800, vec![logic(OUTRO_READY, outro)]);
    h.run(4900, vec![h.completed(outro)]);
    h.run(5100, vec![]);
    h.run(5200, vec![h.leave()]);
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none()
    );
    assert!(h.world().get(group).is_none());
    // The racers outlive the game mode in their outros (official E1026, see
    // `teardown`): the finished one keeps its own (due 34,200), the other
    // starts one at the departure (due 35,200). Both stay delegated.
    assert_eq!(h.listener.delegated_ai(&h.listener.players).len(), 2);
    h.run(35_199, vec![]);
    h.run(35_200, vec![]);
    let roaming = h.listener.rival_population.as_ref().unwrap().delegated(
        &h.listener.players,
        HOST_SELECTOR as u8,
        100,
    );
    for member in members {
        assert_eq!(
            roaming.get(&member.ids.vehicle),
            Some(&member.selection.car_key)
        );
        assert_eq!(
            h.listener
                .players
                .ai_ids(HOST_SELECTOR as u8, 100, member.selection.car_key),
            Some(member.ids)
        );
        let Update::Actor(actor) = &h.world().get(member.ids.actor).unwrap().current else {
            panic!()
        };
        let refs = actor.references_a.as_ref().unwrap();
        assert_eq!(refs.len(), 1);
        assert!(matches!(&h.world().get(refs[0]).unwrap().initial,
            Initial::WanderGoal(w) if w.flags == [false, false, true]));
    }
}

#[test]
fn opponent_outro_timeout_retries_atomically_and_releases_only_that_member() {
    let mut h = harness();
    race(&mut h);
    let members = h.race().ai.as_ref().unwrap().racers.members.clone();
    let ai = members[0];
    h.run(4100, vec![checkpoint(&h, ai.ids.vehicle, 6, 4.1)]);
    h.run(4200, vec![checkpoint(&h, ai.ids.vehicle, 7, 4.2)]);
    h.run(34_199, vec![]);
    assert_eq!(h.race().ai.as_ref().unwrap().racers.members.len(), 2);
    let call = HostRpc::GameMode(h.content.scene_call(h.world(), 6, 0, None).unwrap());
    h.listener.outbound.rpcs.clear();
    h.listener
        .outbound
        .resize_rpcs(nfs_world::session::MAX_RPC_QUEUE, call);
    let snapshot = h.world().snapshot();
    h.listener.advance_events(34_200).unwrap();
    assert_eq!(h.world().snapshot(), snapshot);
    assert_eq!(h.race().ai.as_ref().unwrap().outros.len(), 1);
    assert!(
        h.listener
            .rival_population
            .as_ref()
            .unwrap()
            .delegated(&h.listener.players, HOST_SELECTOR as u8, 100,)
            .is_empty()
    );
    h.listener.outbound.rpcs.clear();
    let delivered = h.run(34_200, vec![]);
    let gm = h.race().game_mode;
    let p = Some(ai.ids.participant);
    let transitions: Vec<_> = delivered
        .calls()
        .into_iter()
        .filter(|(target, _, _, owner)| *target == gm && *owner == p)
        .collect();
    assert_eq!(
        transitions,
        [
            (
                gm,
                h.content.spawner(names::OUTRO_SEQUENCE).unwrap() as u16,
                1,
                p
            ),
            (gm, h.content.state(Gm::ResultReporting) as u16, 0, p),
            (gm, h.content.state(Gm::ResultReporting) as u16, 1, p),
            (gm, h.content.state(Gm::Final) as u16, 0, p),
            (gm, 0, 3, p),
        ],
        "report once after outro, then final entry releases only the finished AI"
    );
    assert_eq!(h.race().phase, Phase::Racing);
    assert!(h.race().ai.as_ref().unwrap().outros.is_empty());
    assert_eq!(h.race().ai.as_ref().unwrap().racers.members.len(), 1);
    assert_eq!(
        h.listener
            .rival_population
            .as_ref()
            .unwrap()
            .delegated(&h.listener.players, HOST_SELECTOR as u8, 100,)
            .get(&ai.ids.vehicle),
        Some(&ai.selection.car_key)
    );
    assert_eq!(h.listener.delegated_ai(&h.listener.players).len(), 2);
    assert!(
        !h.listener
            .event_state
            .preserved(&h.listener.players, 100)
            .contains(&ai.ids.participant)
    );
    assert!(delivered.rpcs.iter().any(|rpc| matches!(rpc,
        HostRpc::GameMode(c) if c.target == h.race().game_mode
            && c.selector == 0 && c.method == 3 && c.reference == Some(ai.ids.participant))));
    assert!(!delivered.rpcs.iter().any(|rpc| matches!(rpc,
        HostRpc::GameMode(c) if c.target == h.race().game_mode
            && c.selector == 0 && c.method == 1)));
    assert!(h.listener.scoring_state.pending_awards.is_empty());
    let repeated = h.run(34_201, vec![]);
    assert!(repeated.rpcs.is_empty());
    h.run(34_300, vec![h.checkpoint(6, 34.3)]);
    h.run(34_400, vec![h.checkpoint(7, 34.4)]);
    assert_eq!(h.race().finish.unwrap().position, 2);
}

#[test]
fn opponent_dnf_uses_its_own_refreshed_deadline_without_a_finish_or_award() {
    let mut h = harness();
    race(&mut h);
    let members = h.race().ai.as_ref().unwrap().racers.members.clone();
    let deadline = h.race().ai.as_ref().unwrap().deadlines[&members[1].ids.participant];
    let due = (deadline * 1000.).ceil() as u64;
    // Only the human and the first opponent refresh their racing deadlines.
    let checkpoints = crate::diagnostics::testing::capture(|| {
        h.run(
            10_000,
            vec![
                h.checkpoint(6, 10.),
                checkpoint(&h, members[0].ids.vehicle, 6, 10.),
            ],
        );
    });
    let rows: Vec<_> = checkpoints
        .lines()
        .filter(|l| l.contains("owned event checkpoint passed"))
        .collect();
    assert_eq!(rows.len(), 2);
    for ((racer, car), row) in [
        (h.participant, h.car),
        (members[0].ids.participant, members[0].ids.vehicle),
    ]
    .into_iter()
    .zip(rows)
    {
        assert!(
            row.contains(&format!("participant={} passed=0 ", h.participant)),
            "{row}"
        );
        assert!(
            row.contains(&format!(
                "event_id={} racer={racer} car={car} goal=",
                h.race().event_id
            )),
            "{row}"
        );
        assert!(row.contains("deadline="), "{row}");
    }
    h.run(due - 1, vec![]);
    assert_eq!(h.race().ai.as_ref().unwrap().racers.members.len(), 2);
    let mut expired = None;
    let log = crate::diagnostics::testing::capture(|| expired = Some(h.run(due, vec![])));
    let expired = expired.unwrap();
    let timeout = crate::diagnostics::testing::records(&log, "race.rival_checkpoint_timeout");
    assert_eq!(timeout.len(), 1);
    let fields = &timeout[0]["fields"];
    assert_eq!(fields["racer"], members[1].ids.participant);
    assert_eq!(fields["participant"], h.participant);
    assert_eq!(fields["car"], members[1].ids.vehicle);
    assert_eq!(fields["crossings"], 0);
    assert_eq!(fields["last_crossing_seconds"], serde_json::Value::Null);
    assert_eq!(fields["deadline"], deadline);
    assert_eq!(h.race().phase, Phase::Racing);
    let grid = h.race().ai.as_ref().unwrap();
    assert_eq!(grid.racers.members.len(), 1);
    assert_eq!(grid.racers.members[0].ids, members[0].ids);
    assert_eq!(
        h.race().route.as_ref().unwrap().members(),
        &[h.participant, members[0].ids.participant]
    );
    let withdrawn = h
        .race()
        .progress
        .as_ref()
        .unwrap()
        .participant(members[1].ids.participant)
        .unwrap();
    assert!(withdrawn.withdrawn);
    assert_eq!(withdrawn.finished, None);
    assert!(expired.rpcs.iter().any(|r| matches!(r,
        HostRpc::GameMode(c) if c.reference == Some(members[1].ids.participant)
        && c.arguments == Arguments::EventPosition { position: 0, active: false }
    )));
    let dnf = h
        .content
        .state_call(
            h.world(),
            h.race().game_mode,
            Gm::Dnf,
            1,
            Some(members[1].ids.participant),
            Arguments::None,
        )
        .unwrap();
    assert!(
        expired
            .rpcs
            .iter()
            .any(|r| matches!(r, HostRpc::GameMode(c) if *c == dnf))
    );
    let gm = h.race().game_mode;
    let p = Some(members[1].ids.participant);
    let calls = expired.calls();
    let final_enter = calls
        .iter()
        .position(|c| *c == (gm, h.content.state(Gm::Final) as u16, 0, p))
        .unwrap();
    let primary_remove = calls.iter().position(|c| *c == (gm, 0, 3, p)).unwrap();
    assert!(
        final_enter < primary_remove,
        "AI release observes final-state entry on DNF as well as a finish"
    );
    assert!(h.listener.scoring_state.pending_awards.is_empty());
    // Reports from the adopted car no longer belong to this race.
    h.run(
        due + 1,
        vec![checkpoint(&h, members[1].ids.vehicle, 6, deadline)],
    );
    h.run(due + 2, vec![h.checkpoint(7, deadline)]);
    assert_eq!(h.race().finish.unwrap().position, 1);
}

#[test]
fn a_fault_preserves_delegation_until_cleanup_can_be_published() {
    let mut h = harness();
    race(&mut h);
    let gm = h.race().game_mode;
    let members = h.race().ai.as_ref().unwrap().racers.members.clone();
    let snapshot = h.world().snapshot();
    let call = HostRpc::GameMode(h.content.scene_call(h.world(), 6, 0, None).unwrap());
    h.listener.outbound.rpcs.clear();
    h.listener
        .outbound
        .resize_rpcs(nfs_world::session::MAX_RPC_QUEUE, call);
    assert!(h.listener.disable_events());
    assert!(h.listener.event_suspended.contains(&h.participant));
    h.listener.advance_events(5000).unwrap();
    assert_eq!(h.world().snapshot(), snapshot);
    assert_eq!(h.listener.delegated_ai(&h.listener.players).len(), 2);
    assert!(h.listener.events.is_some());
    h.listener.outbound.rpcs.clear();
    let cleanup = h.run(5000, vec![]);
    assert!(cleanup.deleted().contains(&gm));
    assert!(h.listener.events.is_none());
    assert!(h.listener.event_state.entries.is_empty());
    assert!(h.listener.event_suspended.is_empty());
    assert_eq!(h.listener.delegated_ai(&h.listener.players).len(), 2);
    for member in members {
        assert_eq!(
            h.listener
                .players
                .ai_ids(HOST_SELECTOR as u8, 100, member.selection.car_key),
            Some(member.ids)
        );
    }
    assert!(
        !h.listener.disable_events(),
        "a fault in teardown must close the session"
    );
}

#[test]
fn a_full_rpc_queue_retries_grid_creation_without_consuming_keys_or_world_ids() {
    let mut h = harness();
    h.run(1000, vec![h.start_crossing(2)]);
    let prompt =
        h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()].area[1];
    let call = HostRpc::GameMode(h.content.scene_call(h.world(), 6, 0, None).unwrap());
    h.listener.outbound.rpcs.clear();
    h.listener
        .outbound
        .resize_rpcs(nfs_world::session::MAX_RPC_QUEUE, call);
    h.listener
        .event_state
        .inputs
        .push_back(logic(START, prompt));
    let snapshot = h.world().snapshot();
    let registrations = h
        .listener
        .population
        .as_ref()
        .unwrap()
        .registrations()
        .clone();
    h.listener.advance_events(2000).unwrap();
    assert_eq!(h.world().snapshot(), snapshot);
    assert_eq!(
        h.listener.population.as_ref().unwrap().registrations(),
        &registrations
    );
    assert_eq!(h.listener.event_state.inputs.len(), 1);
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none()
    );
    h.listener.outbound.rpcs.clear();
    let delivered = h.run(2000, vec![]);
    let members = &h.race().ai.as_ref().unwrap().racers.members;
    assert_eq!(members[0].selection.car_key, crate::event_ai::KEY_START);
    assert_eq!(h.listener.players.ai_count(), 2);
    assert!(
        delivered
            .sections
            .iter()
            .flat_map(|s| &s.records)
            .any(|r| r.id == members[0].ids.vehicle && r.initial.is_some())
    );
    assert!(
        delivered
            .rpcs
            .iter()
            .any(|r| matches!(r, HostRpc::Participant(_)))
    );
}

/// The checkpoint enables of `delivered` (method 0) and disables (method 1)
/// on the route's scene, in order.
fn route_calls(h: &Harness, delivered: &Delivered) -> Vec<u32> {
    let scene = h.scene();
    let route: Vec<u16> = h
        .content
        .event()
        .game_mode
        .checkpoints
        .iter()
        .map(|&(_, serializer)| h.selector(serializer))
        .collect();
    delivered
        .rpcs
        .iter()
        .chain(delivered.entries.iter().flat_map(|(_, calls)| calls))
        .filter_map(|rpc| match rpc {
            HostRpc::GameMode(c) if c.target == scene && route.contains(&c.selector) => {
                Some(c.method)
            }
            _ => None,
        })
        .collect()
}

/// Race-end lane (2026-11-03): official hosts send the route's checkpoint
/// disables in the frames that delete the race's AI participants, after the
/// last racer's outro (E1026 Amy race 1: departure 269.994 s, disables
/// 305.796-305.991 s; circuit 005: 343.194 s, 440.986-441.083 s), never with
/// the departure. Our departure sent them at once.
#[test]
fn the_route_disables_wait_for_the_racers_to_leave_the_world() {
    let mut h = harness();
    race(&mut h);
    let members = h.race().ai.as_ref().unwrap().racers.members.clone();
    let checkpoints = h.content.event().game_mode.checkpoints.len();
    assert!(checkpoints > 0);
    let leave = h.race().logics[&Logic::Leave];
    h.run(5_000, vec![logic(LEAVE, leave)]);
    h.run(5_100, vec![]);
    let left = h.run(5_200, vec![h.leave()]);
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none()
    );
    assert!(
        route_calls(&h, &left).is_empty(),
        "no disable at the departure"
    );
    // Abandon released the racers at the choice (unobserved officially): they
    // roam, still in the world, and the disables wait for them.
    for now in [6_000, 40_000] {
        assert!(
            {
                let d = h.run(now, vec![]);
                route_calls(&h, &d)
            }
            .is_empty()
        );
    }
    for (i, member) in members.iter().enumerate() {
        h.listener
            .players
            .remove_ai_slot(HOST_SELECTOR as u8, 100, member.selection.slot_key)
            .unwrap();
        let after = h.run(41_000 + i as u64 * 100, vec![]);
        if i + 1 < members.len() {
            assert!(
                route_calls(&h, &after).is_empty(),
                "racer {i} left, others remain"
            );
        } else {
            assert_eq!(
                route_calls(&h, &after),
                vec![1; checkpoints],
                "once, with the last racer"
            );
        }
    }
    for now in [42_000, 90_000] {
        assert!(
            {
                let d = h.run(now, vec![]);
                route_calls(&h, &d)
            }
            .is_empty(),
            "exactly once"
        );
    }
    assert!(h.listener.event_state.teardowns.is_empty());
}

/// A completed race: the finished racer keeps the outro of its own finish
/// and the unfinished one starts its outro at the departure (official Amy
/// race 1: 638 finished 267.993 s, actor gone 298.093 s; the others got
/// their outro goals 1.9-5.7 s after the departure and left 30.0-30.1 s
/// later; installed `wanderoutro` Delay 30.0 s). A new start on the same
/// route sends the pending disables before its enables.
#[test]
fn outros_outlive_the_mode_and_a_new_start_disables_the_route_first() {
    let mut h = harness();
    race(&mut h);
    let members = h.race().ai.as_ref().unwrap().racers.members.clone();
    let checkpoints = h.content.event().game_mode.checkpoints.len();
    let ai = members[0];
    h.run(4_100, vec![checkpoint(&h, ai.ids.vehicle, 6, 4.1)]);
    h.run(4_200, vec![checkpoint(&h, ai.ids.vehicle, 7, 4.2)]);
    h.run(4_400, vec![h.checkpoint(6, 4.4)]);
    h.run(4_500, vec![h.checkpoint(7, 4.5)]);
    h.run(4_700, vec![]);
    let outro = h.race().sequence.unwrap().1;
    h.run(4_800, vec![logic(OUTRO_READY, outro)]);
    h.run(4_900, vec![h.completed(outro)]);
    h.run(5_100, vec![]);
    let left = h.run(5_200, vec![h.leave()]);
    assert!(route_calls(&h, &left).is_empty());
    // The unfinished racer's outro goals go with the departure.
    let other = members[1];
    let Update::Actor(actor) = &h.world().get(other.ids.actor).unwrap().current else {
        panic!()
    };
    let goals = actor.references_a.clone().unwrap();
    assert!(
        goals
            .iter()
            .any(|g| matches!(&h.world().get(*g).unwrap().initial,
        Initial::WanderGoal(w) if w.flags == [false, true, true]))
    );
    let roaming = |h: &Harness| {
        h.listener.rival_population.as_ref().unwrap().delegated(
            &h.listener.players,
            HOST_SELECTOR as u8,
            100,
        )
    };
    h.run(34_199, vec![]);
    assert!(roaming(&h).is_empty(), "both still in their outros");
    h.run(34_200, vec![]);
    assert_eq!(roaming(&h).len(), 1, "the finished racer's own outro ended");
    assert!(roaming(&h).contains_key(&ai.ids.vehicle));
    h.run(35_199, vec![]);
    assert_eq!(roaming(&h).len(), 1);
    h.run(35_200, vec![]);
    assert_eq!(roaming(&h).len(), 2, "30 s after the departure");
    assert_eq!(h.listener.delegated_ai(&h.listener.players).len(), 2);
    // The racers still roam: a new start on the same route disables first.
    h.run(36_000, vec![h.start_crossing(2)]);
    let prompt =
        h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()].area[1];
    h.run(37_000, vec![logic(START, prompt)]);
    let started = h.run(37_100, vec![]);
    let calls = route_calls(&h, &started);
    assert_eq!(calls[..checkpoints], vec![1; checkpoints][..], "{calls:?}");
    assert_eq!(calls[checkpoints..], vec![0; checkpoints][..], "{calls:?}");
    // The old racers leaving later sends nothing more for that event.
    for member in &members {
        h.listener
            .players
            .remove_ai_slot(HOST_SELECTOR as u8, 100, member.selection.slot_key)
            .unwrap();
    }
    assert!(
        !{
            let d = h.run(38_000, vec![]);
            route_calls(&h, &d)
        }
        .contains(&1)
    );
}

/// Race-end lane (2026-11-03): official E1026 creates the sprint's game mode
/// and deletes the start area's objects in one frame (99,996 ms); our start
/// queued the deletions as a section of their own, one frame later.
#[test]
fn the_start_deletes_its_area_in_the_frame_that_creates_the_mode() {
    let mut h = harness();
    h.run(1000, vec![h.start_crossing(2)]);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    assert!(!area.is_empty());
    let started = h.run(2000, vec![logic(START, area[1])]);
    let game_mode = h.race().game_mode;
    let with_mode: Vec<_> = started
        .sections
        .iter()
        .filter(|s| s.records.iter().any(|r| r.id == game_mode))
        .collect();
    assert_eq!(with_mode.len(), 1);
    let last = started.sections.last().unwrap();
    assert!(
        area.iter().all(|g| last.deleted.contains(g)),
        "the area goes with the step's creations: {:?}",
        started
            .sections
            .iter()
            .map(|s| (s.records.len(), s.deleted.clone()))
            .collect::<Vec<_>>()
    );
    assert!(!last.records.is_empty(), "not a deletion-only section");
    assert!(started.sections.iter().all(|s| !s.records.is_empty()));
    for section in &started.sections {
        assert!(
            section.frame().unwrap().len() <= nfs_world::application::OUTBOUND_FRAME_BITS - 104
        );
    }
}

#[test]
fn deletions_join_the_last_section_only_when_safe_and_within_the_frame() {
    use super::super::packing::pack_deletions;
    let mut h = harness();
    let created = h.run(1000, vec![h.start_crossing(2)]);
    let record = created
        .sections
        .iter()
        .flat_map(|s| &s.records)
        .next()
        .unwrap()
        .clone();
    let ordinary = |records: Vec<replication::Record>| Section {
        float_bits: Some(0),
        flag: true,
        deleted: Vec::new(),
        setup: Some(Setup::Packed {
            tag: None,
            width: None,
            axes: [None; 3],
        }),
        records,
    };
    // Joined: deletions in the last section, which keeps its records.
    let packed = pack_deletions(vec![ordinary(vec![record.clone()])], vec![900, 901]);
    assert_eq!(packed.len(), 1);
    assert_eq!(packed[0].deleted, [900, 901]);
    assert_eq!(packed[0].records, std::slice::from_ref(&record));
    // Nothing to delete, or nothing to join: unchanged / a section of its own.
    assert_eq!(
        pack_deletions(vec![ordinary(vec![record.clone()])], vec![]).len(),
        1
    );
    let alone = pack_deletions(vec![], vec![900]);
    assert_eq!((alone.len(), alone[0].deleted.clone()), (1, vec![900]));
    // A record of a deleted object keeps them apart (it was created or
    // changed before its deletion).
    let kept = pack_deletions(vec![ordinary(vec![record.clone()])], vec![record.id]);
    assert_eq!(kept.len(), 2);
    assert!(kept[0].deleted.is_empty() && kept[1].records.is_empty());
    // An AI registration step's raw setup takes them too; a client-info
    // (context-only) section never does.
    let mut raw = ordinary(vec![record.clone()]);
    raw.setup = Some(Setup::RawEscape([0; 3]));
    assert_eq!(pack_deletions(vec![raw], vec![900]).len(), 1);
    let mut context = ordinary(vec![record.clone()]);
    context.setup = Some(Setup::ContextOnly);
    assert_eq!(pack_deletions(vec![context], vec![900]).len(), 2);
    // Not past the frame budget.
    let many: Vec<u16> = (1000..3000).collect();
    let split = pack_deletions(vec![ordinary(vec![record])], many.clone());
    assert_eq!(split.len(), 2);
    assert_eq!(split[1].deleted, many);
}

/// `packing::joined`: deletions another producer queued behind the step
/// (the event start's scoring retire) join the step's last frame under the
/// rules of `pack_deletions`, and add to the deletions it already has.
#[test]
fn later_deletions_join_the_step_frame_only_when_safe_and_within_the_frame() {
    use super::super::packing::joined;
    let mut h = harness();
    let created = h.run(1000, vec![h.start_crossing(2)]);
    let record = created
        .sections
        .iter()
        .flat_map(|s| &s.records)
        .next()
        .unwrap()
        .clone();
    let section = |setup, records: Vec<replication::Record>, deleted: Vec<u16>| Section {
        float_bits: Some(0),
        flag: true,
        deleted,
        setup,
        records,
    };
    let packed = Some(Setup::Packed {
        tag: None,
        width: None,
        axes: [None; 3],
    });
    let raw = Some(Setup::RawEscape([0; 3]));
    for setup in [packed, raw] {
        let last = section(setup, vec![record.clone()], vec![900]);
        let merged = joined(&last, &[901, 900]).expect("joined");
        assert_eq!(merged.deleted, [900, 901]);
        assert_eq!(merged.records, last.records);
        assert_eq!(merged.setup, setup);
    }
    // A deletion-only section takes more deletions.
    let only = section(None, vec![], vec![900]);
    assert_eq!(joined(&only, &[901]).unwrap().deleted, [900, 901]);
    // Nothing to add; an empty or context-only section; a record of a
    // deleted object; past the frame budget.
    let last = section(packed, vec![record.clone()], vec![]);
    assert_eq!(joined(&last, &[]), None);
    assert_eq!(joined(&section(None, vec![], vec![]), &[900]), None);
    let context = section(Some(Setup::ContextOnly), vec![record.clone()], vec![]);
    assert_eq!(joined(&context, &[900]), None);
    assert_eq!(joined(&last, &[record.id]), None);
    let many: Vec<u16> = (1000..3000).collect();
    assert_eq!(joined(&last, &many), None);
}

/// E1288 story-save 5.7.2: "out driving" is the Alive State, which the
/// official `alivestateplb` keeps through race, drift and circuit events and
/// drops at a reset; the out-driving span must not exclude an event hold.
#[test]
fn an_event_hold_keeps_the_participant_out_driving_and_a_reset_does_not() {
    let mut h = harness();
    let p = h.participant;
    race(&mut h);
    let race_content = h.content.clone();
    super::restart::configure(&mut h);
    h.content = race_content;
    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
    h.listener.free_roam_presented.clear();
    assert!(!h.listener.out_driving(p), "not presented yet");
    h.listener.free_roam_presented.insert(p);
    assert!(
        h.listener
            .event_state
            .entries
            .get(&p)
            .and_then(|e| e.race.as_ref())
            .is_some()
    );
    assert!(h.listener.out_driving(p));
    h.listener.participants.crashed(p).unwrap();
    assert!(!h.listener.out_driving(p));
    h.listener.participants.recovered(p).unwrap();
    assert!(h.listener.out_driving(p));
    h.listener.free_roam_presented.remove(&p);
    assert!(!h.listener.out_driving(p));
}

/// lane-cops (E1026 ep3, `pursuit::dispatch` S2): a running event's AI
/// opponents are racers a cop may soft-chase (TRACED S2, police-r7: E1026
/// cop 1115's grant names vehicle 2134, race 2115's opponent), and stop
/// being racers once the human leaves the mode, so S4 releases the chase
/// before the event's end removes their participants. Before, the
/// dispatch manager left every event opponent out (`ai_racers` NOT
/// MODELLED), and E1026 ep3's official pre-creation soft chase was never
/// granted (police-r12 fix1, first run-fix1 attempt).
// Spec: PUR-DSP-TAIL-002 (partly: asserts that a running event's opponents are in the racer set and leave it at the event's end; no tail request is made)
#[test]
fn a_running_events_opponents_are_soft_chase_racers_until_it_ends() {
    let mut h = harness();
    race(&mut h);
    let members = h.race().ai.as_ref().unwrap().racers.members.clone();
    assert_eq!(members.len(), 2);
    let racers = h.listener.ai_racers(&h.listener.players);
    for member in &members {
        assert_eq!(
            racers.get(&member.ids.vehicle).map(|r| r.0),
            Some(member.ids.participant),
            "{racers:?}"
        );
    }
    h.run(4400, vec![h.checkpoint(6, 4.4)]);
    h.run(4500, vec![h.checkpoint(7, 4.5)]);
    h.run(4700, vec![]);
    let outro = h.race().sequence.unwrap().1;
    h.run(4800, vec![logic(OUTRO_READY, outro)]);
    h.run(4900, vec![h.completed(outro)]);
    h.run(5100, vec![]);
    h.run(5200, vec![h.leave()]);
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none()
    );
    let racers = h.listener.ai_racers(&h.listener.players);
    for member in &members {
        assert!(!racers.contains_key(&member.ids.vehicle), "{racers:?}");
    }
}

// Executes: EVT-AI-002
// Spec: EVT-AI-002
#[test]
fn executes_evt_ai_002() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/events/opponents.feature"
        )),
        "EVT-AI-002",
        || (harness(), 0, 0),
        |(h, finished, unfinished), keyword, step| {
            match (keyword, step) {
                ("Given", "an event is running with two opponents") => {
                    race(h);
                    let m = &h.race().ai.as_ref().unwrap().racers.members;
                    *finished = m[0].ids.vehicle;
                    *unfinished = m[1].ids.vehicle;
                }
                (
                    "When",
                    "one opponent finishes first and the player later departs while the other opponent is still racing",
                ) => {
                    h.run(4100, vec![checkpoint(h, *finished, 6, 4.1)]);
                    h.run(4200, vec![checkpoint(h, *finished, 7, 4.2)]);
                    h.run(4400, vec![h.checkpoint(6, 4.4)]);
                    h.run(4500, vec![h.checkpoint(7, 4.5)]);
                    h.run(4700, vec![]);
                    let outro = h.race().sequence.unwrap().1;
                    h.run(4800, vec![logic(OUTRO_READY, outro)]);
                    h.run(4900, vec![h.completed(outro)]);
                    h.run(5100, vec![]);
                    h.run(5200, vec![h.leave()]);
                }
                (
                    "Then",
                    "the finished opponent joins the roaming population thirty seconds after its own finish and the other joins thirty seconds after departure",
                ) => {
                    for (time, first, second) in [
                        (34_199, false, false),
                        (34_200, true, false),
                        (35_199, true, false),
                        (35_200, true, true),
                    ] {
                        h.run(time, vec![]);
                        let roaming = h.listener.rival_population.as_ref().unwrap().delegated(
                            &h.listener.players,
                            HOST_SELECTOR as u8,
                            100,
                        );
                        assert_eq!(
                            (
                                roaming.contains_key(finished),
                                roaming.contains_key(unfinished)
                            ),
                            (first, second)
                        );
                    }
                }
                _ => return false,
            }
            true
        },
    );
}

/// The sections a world-loop tick queues when the client's intro completion
/// arrives with a coalesced scoring update waiting (an update of object 7,
/// no creation), the periodic flush due (`due`) or not; the race's
/// countdown sequence; and the sections of the next tick (3.15 s), which has
/// no event frame.
fn countdown_tick_sections(due: bool) -> (Vec<Section>, u16, Vec<Section>) {
    use nfs_world::replication::{Record, Update, player_view};
    let mut h = harness();
    h.content = Arc::new(fixture::content());
    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
    start(&mut h);
    h.run(2100, vec![]);
    let intro = h.race().sequence.unwrap().1;
    h.run(3000, vec![logic(INTRO_READY, intro)]);
    h.listener.scoring = Some(Arc::new(crate::scoring::tests::content()));
    h.listener.scoring_state.dirty.insert(
        7,
        Record {
            id: 7,
            initial: None,
            update: Update::PlayerView(player_view::Update {
                base: None,
                view: None,
            }),
        },
    );
    h.listener.scoring_state.last_flush_ms = if due { 0 } else { 3_050 };
    h.listener.event_state.inputs.push_back(h.completed(intro));
    let (mut host, _) = crate::net::players::test_wire::session_with_world(&h.listener);
    let mut timing = crate::net::loop_timing::Timing::new(
        std::time::Duration::from_millis(50),
        std::time::Instant::now(),
    );
    assert!(
        crate::net::world_ticks(&mut h.listener, &mut host, &mut timing, 3_100, 1).is_ok(),
        "the world loop's tick runs"
    );
    let countdown = h.race().sequence.unwrap().1;
    assert_ne!(
        countdown, intro,
        "the intro completion started the countdown"
    );
    let first = queued_frames(&mut h.listener);
    h.listener.outbound.rpcs.drain(..).for_each(drop);
    assert!(
        crate::net::world_ticks(&mut h.listener, &mut host, &mut timing, 3_150, 1).is_ok(),
        "the next tick runs"
    );
    (first, countdown, queued_frames(&mut h.listener))
}

/// The listener's queued sections and entries (an entry's section with its
/// calls) in production order: one item is one host frame.
fn queued_frames(listener: &mut PlayerListener) -> Vec<Section> {
    let outbound = &mut listener.outbound;
    let mut frames: Vec<_> = outbound
        .sections
        .stamps()
        .into_iter()
        .zip(outbound.sections.drain(..))
        .chain(
            outbound
                .entries
                .stamps()
                .into_iter()
                .zip(outbound.entries.drain(..).map(|(section, _)| section)),
        )
        .collect();
    frames.sort_by_key(|(stamp, _)| *stamp);
    frames.into_iter().map(|(_, section)| section).collect()
}

/// A race's countdown frame leaves in the first host frame after its tick
/// whether or not a periodic scoring flush is due in that tick: the flush
/// queues behind it (one queued section is one host frame). In the round 37
/// join2 regression the second Touge 014 race's countdown frame (272.700 s)
/// met a due free-roam acquisition update (ghost 250), which took the
/// 272.750 s frame; the countdown creation left at 272.800 s and the race
/// clock at 272.850 s, 50 ms later than in the first race, and the case
/// banked 4,046 Style REP for its expected 4,044 (OBSERVED, join2 decode).
/// The times here are CONSTRUCTED; the rule that a periodic flush yields to
/// a queued section is the E923 one (`flush_scoring`).
// Proposal: specs/proposals/race-start-frame-ahead-of-a-periodic-scoring-flush.md (no scenario states this yet; story case won-touge-014-twice)
#[test]
fn a_periodic_scoring_flush_due_in_the_countdown_frames_tick_queues_behind_that_frame() {
    for due in [false, true] {
        let (sections, countdown, next) = countdown_tick_sections(due);
        let frame = sections
            .iter()
            .position(|s| {
                s.records
                    .iter()
                    .any(|r| r.id == countdown && r.initial.is_some())
            })
            .unwrap_or_else(|| panic!("the countdown's creation is queued (due {due})"));
        assert_eq!(
            frame, 0,
            "the countdown frame is the tick's first section (scoring flush due: {due})"
        );
        let scoring = sections
            .iter()
            .position(|s| s.records.iter().any(|r| r.id == 7 && r.initial.is_none()));
        // A periodic flush is not forced: it waits while a section is queued
        // (E923), so it neither goes ahead of the countdown frame nor joins
        // it in this tick.
        assert_eq!(
            scoring, None,
            "the scoring update waits behind the countdown frame's tick (due {due})"
        );
        // It is not lost: with the queue empty and the interval passed it
        // leaves in the next tick that queues no event frame.
        assert!(
            next.iter()
                .any(|s| s.records.iter().any(|r| r.id == 7 && r.initial.is_none())),
            "the scoring update is flushed in the next tick (due {due})"
        );
    }
}
