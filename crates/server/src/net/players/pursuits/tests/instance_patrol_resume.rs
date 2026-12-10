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

/// A cop that is not an instance's keeps the official free-roam list at
/// the code 3: the wander pair (E1026 ep3 row 24599).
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
        ],
        "at {outcome} ms"
    );
}
