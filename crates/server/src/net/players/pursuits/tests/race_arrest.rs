// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_world::replication::{Initial, Update, entity};

const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/police/driver-control-after-an-arrest.feature"
));

fn race_arrest(opponents: bool, already_finished: bool) {
    use crate::net::players::events::tests::running_race;
    use crate::traffic_content::population::tests::{add_cop_scenes, fill};

    let (mut listener, racer, crossings) = running_race(opponents, already_finished);
    let (police, content, ..) = hosted(0);
    add_cop_scenes(&mut listener.players);
    let scene = listener.players.objects().scene(COPS_SCENE).unwrap();
    let mut traffic = police.traffic_population.unwrap();
    let cop = fill(
        &mut traffic,
        &mut listener.players,
        &content,
        HOST_SELECTOR as u8,
        listener.persona,
        1,
    )[0]
    .participant;
    listener.progression = police.progression;
    listener.pursuit.fine_clock = Some((scene, police.pursuit.fine_clock.unwrap().1));
    listener.traffic_population = Some(traffic);

    let actor = listener
        .players
        .owned_actor(HOST_SELECTOR as u8, listener.persona, racer)
        .unwrap();
    let Update::Actor(before) = &listener.players.objects().get(actor).unwrap().current else {
        panic!("driver's actor")
    };
    let [route, group] = before.references_a.as_deref().unwrap() else {
        panic!("race orders")
    };
    let (route, group) = (*route, *group);
    let Initial::GotoWaypointGoal(course) = listener
        .players
        .objects()
        .get(route)
        .unwrap()
        .initial
        .clone()
    else {
        panic!("driver's course")
    };

    let Update::AiPacingGroup(pacing) = &listener.players.objects().get(group).unwrap().current
    else {
        panic!("pacing group")
    };
    let others: Vec<_> = pacing
        .entries
        .as_ref()
        .unwrap()
        .iter()
        .filter(|e| e.participant != racer)
        .copied()
        .collect();
    assert_eq!(!others.is_empty(), opponents && !already_finished);
    let other_orders: Vec<_> = crossings
        .into_iter()
        .map(|(actor, crossing)| {
            let Update::Actor(before) = &listener.players.objects().get(actor).unwrap().current
            else {
                panic!("opponent's actor")
            };
            let [waypoints, pacing] = before.references_a.as_deref().unwrap() else {
                panic!("opponent's race orders")
            };
            assert_eq!(*pacing, group);
            (actor, *waypoints, crossing)
        })
        .collect();
    assert_eq!(other_orders.len(), others.len());
    let (mut listener, _, _, busted) = bust_at_rest(listener, racer, cop, 5_000);
    let live = &listener.pursuit.session.as_ref().unwrap().1;
    let mode = live.ids[&Ghost::Mode];
    let lock = live.ids[&Ghost::Lock];
    let entries = &listener.outbound.entries;
    assert!(
        entries.iter().any(|(s, _)| s.deleted.contains(&route)),
        "the arrest must retire the driver's race route"
    );
    let records: Vec<_> = entries.iter().flat_map(|(s, _)| &s.records).collect();
    let assignments: Vec<_> = records.iter().filter(|r| r.id == actor).collect();
    let [assigned] = assignments.as_slice() else {
        panic!("expected one change of driving orders")
    };
    let Update::Actor(after) = &assigned.update else {
        panic!("driver's actor")
    };
    assert_eq!(after.flag_a, Some(true));
    let [halt] = after.references_a.as_deref().unwrap() else {
        panic!("the handbrake must be the driver's only order")
    };
    assert!(records.iter().any(|r| r.id == *halt && matches!(&r.initial, Some(Initial::ScriptedInputGoal(g)) if
        g.handbrake == 1.0f32.to_bits() && (g.throttle, g.steering, g.brake, g.use_nos) == (0, 0, 0, false))));
    assert!(records.iter().any(|r| r.id == lock && matches!(&r.initial, Some(Initial::Entity { prefix, fields, .. })
        if prefix.blueprint == mode && matches!(fields.first(), Some(entity::Initial::Root { reference, .. }) if *reference == racer))));
    let handbrake = *halt;
    if !others.is_empty() {
        let Update::AiPacingGroup(pacing) = &listener.players.objects().get(group).unwrap().current
        else {
            panic!("the opponents lost their pacing group")
        };
        assert_eq!(pacing.entries.as_ref(), Some(&others));
        for (id, waypoints, crossing) in other_orders {
            assert!(
                matches!(&listener.players.objects().get(id).unwrap().current,
                Update::Actor(a) if a.references_a.as_deref() == Some(&[waypoints, group]))
            );
            let before = listener
                .players
                .objects()
                .get(waypoints)
                .unwrap()
                .current
                .clone();
            listener.event_state.inputs.push_back(crossing);
            listener.advance_events(busted + 50).unwrap();
            assert_ne!(
                listener.players.objects().get(waypoints).unwrap().current,
                before,
                "the opponent must still advance at its next checkpoint"
            );
        }
    } else {
        assert!(
            entries.iter().any(|(s, _)| s.deleted.contains(&group)),
            "a solo racer's empty pacing group must go"
        );
    }
    listener.advance_events(busted + 2_100).unwrap();
    for t in (busted + 50..=busted + 12_500).step_by(50) {
        listener.outbound.entries.clear();
        listener.advance_pursuit(t).unwrap();
        assert!(listener.players.objects().get(lock).is_some());
        assert!(
            matches!(&listener.players.objects().get(actor).unwrap().current,
            Update::Actor(a) if a.flag_a == Some(true) && a.references_a.as_deref() == Some(&[handbrake]))
        );
    }
    let released = busted + 12_550;
    listener
        .pursuit
        .inputs
        .push((released, Claim::Input(ClientInput::SequenceCompleted)));
    listener.outbound.entries.clear();
    listener.advance_pursuit(released).unwrap();
    assert!(listener.players.objects().get(lock).is_none());
    assert!(listener.players.objects().get(handbrake).is_none());
    let Update::Actor(driver) = &listener.players.objects().get(actor).unwrap().current else {
        panic!("driver's actor")
    };
    assert_eq!(driver.flag_a, Some(false));
    let [new_route, new_group] = driver.references_a.as_deref().unwrap() else {
        panic!("the released driver did not get their race orders back")
    };
    assert_ne!(*new_route, route);
    let Initial::GotoWaypointGoal(new_course) =
        &listener.players.objects().get(*new_route).unwrap().initial
    else {
        panic!("driver's restored course")
    };
    assert_eq!(new_course.points, course.points);
    assert_eq!(new_course.waypoint, 0);
    if others.is_empty() {
        assert_ne!(*new_group, group);
    } else {
        assert_eq!(*new_group, group);
    }
    let Update::AiPacingGroup(pacing) =
        &listener.players.objects().get(*new_group).unwrap().current
    else {
        panic!("driver's restored pacing")
    };
    assert_eq!(pacing.entries.as_ref().unwrap()[0].participant, racer);
    assert_eq!(&pacing.entries.as_ref().unwrap()[1..], others.as_slice());
}

// Executes: PUR-BST-OUT-004
// Spec: PUR-BST-OUT-004
#[test]
fn executes_pur_bst_out_004() {
    crate::feature_steps::example(
        FEATURE,
        "PUR-BST-OUT-004",
        &[
            "Given a driver is following the race route",
            "When police arrest the driver",
            "Then the driver's race orders end immediately and the car is held on the handbrake alone",
            "Then the driver cannot take control of the car during the arrest",
            "When the arrest results close while the race is still running",
            "Then the driver regains control and receives the same race route again",
        ],
        || {
            race_arrest(false, false);
            race_arrest(true, false);
            race_arrest(true, true);
        },
    );
}

const CLOSING: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/police/closing-a-pursuit.feature"
));

fn received_call(listener: &mut PlayerListener, at: u64, refs: &[u16], method: u32) {
    let players = listener.players.clone();
    listener.received_ms = Some(at);
    assert!(listener.pursuit_claims_rpc(&players, span(&client(refs, 0, method, 7))));
    listener.received_ms = None;
    listener.outbound.entries.clear();
    listener.advance_pursuit(at).unwrap();
}

fn root_calls(listener: &PlayerListener, mode: u16) -> Vec<(u32, Option<u16>)> {
    listener
        .outbound
        .entries
        .iter()
        .flat_map(|(_, calls)| calls)
        .filter_map(|rpc| match rpc {
            nfs_world::participants::HostRpc::GameMode(call)
                if call.target == mode && call.selector == 0 =>
            {
                Some((call.method, call.reference))
            }
            _ => None,
        })
        .collect()
}

fn complete_arrest_results() -> (PlayerListener, u16, u16, u64) {
    let (mut listener, racer, cop, busted) = busted_in_the_world_loop();
    let live = &listener.pursuit.session.as_ref().unwrap().1;
    let mode = live.ids[&Ghost::Mode];
    let sequence = live.ids[&Ghost::BustedSequence];
    let mut officer_left = false;
    for t in (busted + 50..=busted + 12_500).step_by(50) {
        listener.outbound.entries.clear();
        listener.advance_pursuit(t).unwrap();
        let calls = root_calls(&listener, mode);
        officer_left |= calls.contains(&(3, Some(cop)));
        assert!(
            !calls.contains(&(7, None)),
            "the driver still belongs to the pursuit"
        );
    }
    assert!(officer_left);
    let end = busted + 12_550;
    received_call(&mut listener, end, &[sequence, racer], 1);
    (listener, mode, racer, end)
}

// Executes: PUR-BST-END-003
// Spec: PUR-BST-END-003
#[test]
fn executes_pur_bst_end_003() {
    crate::feature_steps::example(
        CLOSING,
        "PUR-BST-END-003",
        &[
            "Given the arresting officer has left and the driver is still viewing the results",
            "When the driver finishes the arrest results",
            "Then the pursuit has no chase or visibility target",
            "Then the driver receives the pursuit-ended announcement before leaving the pursuit",
        ],
        || {
            let (listener, mode, _, _) = complete_arrest_results();
            let calls = root_calls(&listener, mode);
            let endings: Vec<_> = calls
                .iter()
                .filter(|(method, _)| matches!(method, 1 | 7))
                .copied()
                .collect();
            assert_eq!(
                endings,
                [(1, None), (7, None)],
                "the final driver left before sending any leave request"
            );
            let fields: Vec<_> = listener
                .outbound
                .entries
                .iter()
                .flat_map(|(s, _)| &s.records)
                .filter(|r| r.id == mode)
                .flat_map(|r| match &r.update {
                    Update::Entity { fields, .. } => fields.as_slice(),
                    _ => &[],
                })
                .flatten()
                .collect();
            assert!(
                fields
                    .iter()
                    .any(|field| matches!(field, entity::Update::Chase(c)
            if c.value == Some(0) && c.participant == Some(0) && c.flag == Some(false)))
            );
            assert!(
                fields
                    .iter()
                    .any(|field| matches!(field, entity::Update::TargetVisibility(v)
            if v.participant == Some(0) && v.references.is_none()))
            );
            assert!(listener.players.objects().get(mode).is_some());
        },
    );
}

// Executes: PUR-WIRE-END-005
// Spec: PUR-WIRE-END-005
#[test]
fn executes_pur_wire_end_005() {
    crate::feature_steps::example(
        CLOSING,
        "PUR-WIRE-END-005",
        &[
            "Given the driver has received the pursuit-ended announcement",
            "When the driver leaves that pursuit",
            "Then the pursuit is removed without another pursuit-ended announcement",
        ],
        || {
            let (mut listener, mode, racer, end) = complete_arrest_results();
            assert_eq!(
                root_calls(&listener, mode)
                    .iter()
                    .filter(|call| **call == (7, None))
                    .count(),
                1
            );
            assert!(listener.players.objects().get(mode).is_some());
            received_call(&mut listener, end + 50, &[mode, racer], 0);
            assert!(listener.players.objects().get(mode).is_none());
            assert!(!root_calls(&listener, mode).contains(&(7, None)));
        },
    );
}
