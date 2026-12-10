// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What a cop is told at its pursuit's code 3 (the evaded outcome): a cop
//! of an event instance's own patrols its patrol pair, every other cop
//! the wander pair (`evaded`; proposal
//! `specs/proposals/instance-patrol-cops-after-an-escape.md`).
use super::*;
use crate::traffic_content::population::tests::instance_resume::{
    goals_of, instance_cop, patrol_pair,
};
use nfs_world::replication::{Initial, target_goal::LookForLawbreakers, wander};

/// Run a triggered pursuit until its outcome, hiding the racer from `cop`
/// 26 s in; the tick of the outcome. The outcome must be an escape.
fn run_to_the_escape(listener: &mut PlayerListener, cop: u16, pursued: u16) -> u64 {
    trigger(listener, 1_000, cop, pursued);
    for t in (1_050..=120_000).step_by(50) {
        if t == 27_000 {
            unseen(listener, t, cop);
        }
        listener.outbound.entries.clear();
        listener.advance_pursuit(t).unwrap();
        let ended = listener
            .pursuit
            .session
            .as_ref()
            .and_then(|(s, ..)| s.pursuit().result());
        if let Some(result) = ended {
            assert_eq!(result.outcome, crate::pursuit::Outcome::Evaded);
            return t;
        }
    }
    panic!("the pursuit did not end");
}

/// OBSERVED mro-easy, time_trial_020_nar, 3 of 3 instance patrol cops:
/// the code 3's row (6867 at 2970.082, 7068 at 3008.882) or the next
/// (7288 at 3049.781) gives the cop its route's TrafficGoal and a
/// LookForLawbreakersGoal `{0, true}`; no WanderGoal there.
// Proposal: specs/proposals/instance-patrol-cops-after-an-escape.md (no scenario states this yet)
#[test]
fn an_escaped_instance_patrol_cop_is_told_to_patrol_its_route_again() {
    let connection = HOST_SELECTOR as u8;
    let (traffic, world, cop, route) = instance_cop(connection);
    let pursued = world.player_participants().next().unwrap();
    let mut listener = PlayerListener::new(100);
    listener.players = world;
    host_pursuits(&mut listener, None);
    listener.traffic_population = Some(traffic);
    let goals = |listener: &PlayerListener| {
        goals_of(
            listener.traffic_population.as_ref().unwrap(),
            &listener.players,
            connection,
            cop,
        )
    };
    assert_eq!(goals(&listener), patrol_pair(&route));
    let outcome = run_to_the_escape(&mut listener, cop, pursued);
    // In the outcome's own update: the patrol pair, new goals (the search
    // triple's ids are deleted in the same entries).
    assert_eq!(goals(&listener), patrol_pair(&route), "at {outcome} ms");
    let created: Vec<Initial> = listener
        .outbound
        .entries
        .iter()
        .flat_map(|(section, _)| section.records.iter())
        .filter_map(|r| r.initial.clone())
        .collect();
    assert!(
        created
            .iter()
            .any(|i| matches!(i, Initial::TrafficGoal(g) if g.asset == route.asset)),
        "{created:?}"
    );
    assert!(
        !created.iter().any(|i| matches!(i, Initial::WanderGoal(_))),
        "{created:?}"
    );
}

/// The goal ghosts `cop`'s actor names.
fn goal_ids(listener: &PlayerListener, cop: u16) -> Vec<u16> {
    use nfs_world::replication::Update;
    let key = listener
        .traffic_population
        .as_ref()
        .unwrap()
        .cop_key(cop)
        .unwrap();
    let actor = listener
        .players
        .ai_ids(HOST_SELECTOR as u8, 100, key)
        .unwrap()
        .actor;
    let Update::Actor(actor) = &listener.players.objects().get(actor).unwrap().current else {
        panic!("not an actor");
    };
    actor.references_a.clone().unwrap_or_default()
}

/// Advance from the outcome's tick until the pursuit's ghosts are deleted;
/// that tick. The deletion answers the client's GameModeRoot method 0 on
/// the mode after the end row (official: 0.02 to 0.25 s after it,
/// `pursuit::session` module docs); the call is offered on every tick from
/// 3.6 s after the code 3, and one before the end row does nothing.
/// `each` sees the listener before every tick's advance.
fn run_to_the_modes_end(
    listener: &mut PlayerListener,
    outcome: u64,
    mut each: impl FnMut(&PlayerListener, u64),
) -> u64 {
    for t in (outcome + 50..=outcome + 10_000).step_by(50) {
        each(listener, t);
        if t >= outcome + 3_600 {
            listener
                .pursuit
                .inputs
                .push((t, Claim::Input(ClientInput::ModeRoot { method: 0 })));
        }
        listener.outbound.entries.clear();
        listener.advance_pursuit(t).unwrap();
        if listener.pursuit.session.is_none() {
            return t;
        }
    }
    panic!("the pursuit's ghosts were not deleted");
}

fn wander_pair() -> [Initial; 2] {
    [
        Initial::WanderGoal(wander::Initial {
            allocation_serial: 0,
            flags: [false, false, true],
        }),
        Initial::LookForLawbreakersGoal(LookForLawbreakers {
            allocation_serial: 0,
            target: 0,
            flag: true,
        }),
    ]
}

/// Dispatch rule S5 as the draft scenario PUR-DSP-HOLD-002 records its
/// trace (game-mode remove 0x144609e30: at hold 0 the wander and
/// look-for-lawbreakers orders are built) and OBSERVED mro-easy
/// actor 7068: its patrol pair 7256, 7257 of the code 3 (3008.882) is
/// replaced by `[WanderGoal 7274 [false, false, true], LookForLawbreakers
/// 7275 {0, true}]` at 3012.581, one row before mode 7108's deletion
/// (3012.780). Here the pair comes in the update that deletes the mode.
// Spec: PUR-DSP-HOLD-002 (partly: asserts the wander and look-for-lawbreakers orders when the pursuit's mode ends; the hold count is not read, and the cop here did take its patrol route at the code 3 first.)
#[test]
fn an_instance_patrol_cop_takes_the_wander_pair_when_its_mode_ends() {
    let connection = HOST_SELECTOR as u8;
    let (traffic, world, cop, route) = instance_cop(connection);
    let pursued = world.player_participants().next().unwrap();
    let mut listener = PlayerListener::new(100);
    listener.players = world;
    host_pursuits(&mut listener, None);
    listener.traffic_population = Some(traffic);
    let goals = |listener: &PlayerListener| {
        goals_of(
            listener.traffic_population.as_ref().unwrap(),
            &listener.players,
            connection,
            cop,
        )
    };
    let outcome = run_to_the_escape(&mut listener, cop, pursued);
    let patrol = goal_ids(&listener, cop);
    // The patrol pair of the code 3 stands until the mode goes.
    let end = run_to_the_modes_end(&mut listener, outcome, |listener, t| {
        assert_eq!(goal_ids(listener, cop), patrol, "before {t} ms");
    });
    assert!(
        end >= outcome + 3_500,
        "mode deleted at {end}, code 3 at {outcome}"
    );
    assert_eq!(goals(&listener), wander_pair(), "at {end} ms");
    assert!(
        listener
            .outbound
            .entries
            .iter()
            .any(|(section, _)| patrol.iter().all(|g| section.deleted.contains(g))),
        "the patrol pair is deleted in the mode's last update"
    );
    assert_eq!(patrol_pair(&route).len(), patrol.len());
}

/// A cop that is not an instance's keeps the official free-roam list at
/// the code 3: the wander pair (E1026 ep3 row 24599), and takes no second
/// pair when its mode ends.
// No scenario states the list of the code 3 (`goal_steps`, E1026 ep3 row 24599); proposal as above.
#[test]
fn an_escaped_cop_outside_an_instance_still_takes_the_wander_pair() {
    let (mut listener, _, pursued, cops) = hosted(1);
    let outcome = run_to_the_escape(&mut listener, cops[0], pursued);
    assert_eq!(
        goals_of(
            listener.traffic_population.as_ref().unwrap(),
            &listener.players,
            HOST_SELECTOR as u8,
            cops[0],
        ),
        wander_pair(),
        "at {outcome} ms"
    );
    // The mode's end gives it no second pair: the goals of the code 3 stay.
    let wander = goal_ids(&listener, cops[0]);
    let end = run_to_the_modes_end(&mut listener, outcome, |_, _| ());
    assert_eq!(goal_ids(&listener, cops[0]), wander, "at {end} ms");
}
