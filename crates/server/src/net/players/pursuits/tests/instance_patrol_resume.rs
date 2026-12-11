// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What a cop is told at its pursuit's outcome and at the mode's end: the
//! list it had when the pursuit took it (`PoliceGoals::Restore`), then the
//! wander pair of its last hold's end (proposal
//! `specs/proposals/police-goal-lists-at-a-pursuits-outcome.md`).
use super::*;
use crate::traffic_content::population::tests::instance_resume::{
    goals_of, instance_cop, patrol_pair,
};
use nfs_world::replication::{Initial, Update, target_goal::LookForLawbreakers, wander};

/// Run a triggered pursuit until its outcome, hiding the racer from `cop`
/// 26 s in; the tick of the outcome. The outcome must be an escape.
fn run_to_the_escape(listener: &mut PlayerListener, cop: u16, pursued: u16) -> u64 {
    trigger(listener, 1_000, cop, pursued);
    run_to_the_escape_from(listener, 1_050, cop)
}

/// [`run_to_the_escape`] for a pursuit already triggered, from tick `from`.
fn run_to_the_escape_from(listener: &mut PlayerListener, from: u64, cop: u16) -> u64 {
    for t in (from..=120_000).step_by(50) {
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

/// The Actor records of `cop` in the outbound entries, each with the
/// deletion lists of the update's entries.
fn actor_records(
    listener: &PlayerListener,
    cop: u16,
) -> Vec<(nfs_world::replication::ActorUpdate, Vec<u16>)> {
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
    let deleted: Vec<u16> = listener
        .outbound
        .entries
        .iter()
        .flat_map(|(section, _)| section.deleted.iter().copied())
        .collect();
    listener
        .outbound
        .entries
        .iter()
        .flat_map(|(section, _)| section.records.iter())
        .filter_map(|r| match &r.update {
            Update::Actor(update) if r.id == actor => Some((update.clone(), deleted.clone())),
            _ => None,
        })
        .collect()
}

/// An instance cop with a hosted pursuit lane: the listener, the cop, the
/// pursued and the cop's route.
fn instance_lane() -> (
    PlayerListener,
    u16,
    u16,
    nfs_world::replication::traffic::Initial,
) {
    let connection = HOST_SELECTOR as u8;
    let (traffic, world, cop, route) = instance_cop(connection);
    let pursued = world.player_participants().next().unwrap();
    let mut listener = PlayerListener::new(100);
    listener.players = world;
    host_pursuits(&mut listener, None);
    listener.traffic_population = Some(traffic);
    (listener, cop, pursued, route)
}

fn goals(listener: &PlayerListener, cop: u16) -> Vec<Initial> {
    goals_of(
        listener.traffic_population.as_ref().unwrap(),
        &listener.players,
        HOST_SELECTOR as u8,
        cop,
    )
}

/// OBSERVED mro-easy, time_trial_020_nar, 3 of 3 instance patrol cops:
/// the chase pair on the pursued at the mode's creation (6867 at 2940.979),
/// the search triple at the cooldown (2950.080), and in the code 3's row
/// (6867 at 2970.082, 7068 at 3008.882) or the next (7288 at 3049.781) the
/// cop's route TrafficGoal and a LookForLawbreakersGoal `{0, true}`, in
/// ONE Actor record with `flag_a` and `references_b` absent and the search
/// triple deleted in that row; no WanderGoal there.
// Proposal: specs/proposals/police-goal-lists-at-a-pursuits-outcome.md (no scenario states this yet)
#[test]
fn an_escaped_instance_patrol_cop_is_told_to_patrol_its_route_again() {
    let (mut listener, cop, pursued, route) = instance_lane();
    assert_eq!(goals(&listener, cop), patrol_pair(&route));
    trigger(&mut listener, 1_000, cop, pursued);
    listener.advance_pursuit(1_050).unwrap();
    // The chase pair, before any outcome.
    assert!(
        matches!(cop_goals(&listener, cop).as_slice(),
            [Initial::ChaseTargetGoal(c), Initial::LookForLawbreakersGoal(l)]
            if c.target == pursued && l.target == pursued && !l.flag),
        "{:?}",
        cop_goals(&listener, cop)
    );
    let mut searched = false;
    let mut triple = Vec::new();
    let mut outcome = None;
    for t in (1_100..=120_000).step_by(50) {
        if t == 27_000 {
            unseen(&mut listener, t, cop);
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
            outcome = Some(t);
            break;
        }
        match cop_goals(&listener, cop).as_slice() {
            [
                Initial::ChaseTargetGoal(_),
                Initial::LookForLawbreakersGoal(_),
            ] => {
                assert!(!searched, "chasing again at {t} ms");
            }
            // The search triple of the cooldown, until the outcome.
            [
                Initial::SearchFindTargetGoal(f),
                Initial::SearchGotoGoal(_),
                Initial::LookForLawbreakersGoal(l),
            ] => {
                assert!(f.target == pursued && l.target == pursued && !l.flag);
                searched = true;
                triple = goal_ids(&listener, cop);
            }
            other => panic!("at {t} ms: {other:?}"),
        }
    }
    let outcome = outcome.expect("the pursuit did not end");
    assert!(searched, "no search before the outcome");
    assert_eq!(triple.len(), 3);
    let records = actor_records(&listener, cop);
    let [(update, deleted)] = records.as_slice() else {
        panic!("one Actor record in the outcome's update, found {records:?}");
    };
    // The emitted record: the new pair alone.
    assert_eq!(update.references_a, Some(goal_ids(&listener, cop)));
    assert_eq!((update.flag_a, &update.references_b), (None, &None));
    assert!(
        triple.iter().all(|g| deleted.contains(g)),
        "the search triple is deleted in the outcome's update"
    );
    assert!(
        triple
            .iter()
            .all(|g| listener.players.objects().get(*g).is_none())
    );
    assert_eq!(
        goals(&listener, cop),
        patrol_pair(&route),
        "at {outcome} ms"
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

/// Advance from the outcome's tick until the pursuit's ghosts are deleted:
/// the tick at which `cop`'s goals change (the end row's update, checked
/// here: ONE Actor record naming the wander pair with `flag_a` true, the
/// goals the cop had deleted in that update, the mode still live) and the
/// tick of the mode's deletion. The deletion answers the client's
/// GameModeRoot method 0 on the mode after the end row (official: 0.02 to
/// 0.25 s after it, `pursuit::session` module docs); the call is offered
/// on every tick after the end row's.
fn run_through_the_end_row(listener: &mut PlayerListener, cop: u16, outcome: u64) -> (u64, u64) {
    let before = goal_ids(listener, cop);
    let mut wandered = None;
    for t in (outcome + 50..=outcome + 10_000).step_by(50) {
        if wandered.is_some() {
            listener
                .pursuit
                .inputs
                .push((t, Claim::Input(ClientInput::ModeRoot { method: 0 })));
        }
        listener.outbound.entries.clear();
        listener.advance_pursuit(t).unwrap();
        match &wandered {
            None if goal_ids(listener, cop) != before => {
                assert!(
                    listener.pursuit.session.is_some(),
                    "the mode is live at {t} ms"
                );
                assert_eq!(goals(listener, cop), wander_pair(), "at {t} ms");
                let records = actor_records(listener, cop);
                let [(update, deleted)] = records.as_slice() else {
                    panic!("one Actor record in the end row's update, found {records:?}");
                };
                assert_eq!(update.references_a, Some(goal_ids(listener, cop)));
                assert_eq!((update.flag_a, &update.references_b), (Some(true), &None));
                assert!(
                    before.iter().all(|g| deleted.contains(g)),
                    "the earlier goals are deleted in the end row's update"
                );
                // The end row ended the cop's hold (TRACED 0x144609e30:
                // the pair is built only at a hold count of 0), so the
                // dispatch may despawn it while the mode still lives.
                assert!(
                    listener
                        .pursuit
                        .dispatch
                        .despawnable(cop, [5_000., 0., 0.], &[[0.; 3]]),
                    "the cop's hold ended in the end row at {t} ms"
                );
                wandered = Some((t, goal_ids(listener, cop)));
            }
            None => {}
            // No second pair, at the mode's deletion either.
            Some((_, pair)) => assert_eq!(&goal_ids(listener, cop), pair, "at {t} ms"),
        }
        if listener.pursuit.session.is_none() {
            let (at, _) = wandered.expect("the mode was deleted before the cop was let go");
            return (at, t);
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

/// TRACED: the dispatch's game-mode remove 0x144609e30 lowers the cop's
/// hold count and at 0 builds a WanderGoal and a LookForLawbreakersGoal and
/// sets them (`r33/cops/TRACE.md`). OBSERVED mro-easy actor 7068: its
/// patrol pair 7256, 7257 of the code 3 (3008.882) is replaced by
/// `[WanderGoal 7274 [false, false, true], LookForLawbreakers 7275 {0,
/// true}]` at 3012.581 (+3.699 s) in one Actor record with `flag_a` true,
/// one row after the end row (3012.482) and before mode 7108's deletion
/// (3012.780). Here the pair comes in the end row's update, 3.6 s after
/// the code 3.
// Spec: PUR-DSP-HOLD-002 (partly: asserts the wander and look-for-lawbreakers orders when the pursuit's mode lets the cop go; the hold count is read only through the cop being despawnable afterwards, and the cop here did take its patrol route at the code 3 first.)
#[test]
fn an_instance_patrol_cop_takes_the_wander_pair_at_the_end_row() {
    let (mut listener, cop, pursued, route) = instance_lane();
    let outcome = run_to_the_escape(&mut listener, cop, pursued);
    assert_eq!(goals(&listener, cop), patrol_pair(&route));
    assert!(listener.pursuit.moded.contains(&cop), "held at the outcome");
    let (wandered, end) = run_through_the_end_row(&mut listener, cop, outcome);
    assert!(
        (outcome + 3_550..=outcome + 3_700).contains(&wandered),
        "let go at {wandered}, code 3 at {outcome}"
    );
    assert!(
        end > wandered,
        "mode deleted at {end}, let go at {wandered}"
    );
    // The end row took the cop out of the mode's set: its hold is over,
    // so the dispatch may despawn it 400 m from every human.
    assert!(
        listener
            .pursuit
            .dispatch
            .despawnable(cop, [5_000., 0., 0.], &[[0.; 3]])
    );
}

/// A cop with a second hold when the end row lets it go: the end row
/// lowers its hold count to 1 and changes none of its orders; the cop
/// keeps the list of the outcome through the mode's deletion and stays
/// held. TRACED 0x144609e30: `dec dword [rbx+0x24]` at 0x144609eb4 and
/// `jne 0x14460a219` at 0x144609eb7 skip the WanderGoal / LookForLawbreakers
/// build while the count is not 0 (`r33/cops/TRACE.md` section 1). No
/// capture holds a cop with two holds (SERVER RULE from the trace).
// Spec: PUR-DSP-HOLD-003
#[test]
fn a_cop_held_twice_keeps_its_orders_at_the_end_row() {
    let (mut listener, cop, pursued, route) = instance_lane();
    let outcome = run_to_the_escape(&mut listener, cop, pursued);
    assert_eq!(goals(&listener, cop), patrol_pair(&route));
    assert!(listener.pursuit.moded.contains(&cop), "held at the outcome");
    // A second hold (another game mode's add, S5).
    listener.pursuit.dispatch.mode_add(cop);
    let before = goal_ids(&listener, cop);
    for t in (outcome + 50..=outcome + 10_000).step_by(50) {
        if t >= outcome + 3_700 {
            listener
                .pursuit
                .inputs
                .push((t, Claim::Input(ClientInput::ModeRoot { method: 0 })));
        }
        listener.outbound.entries.clear();
        listener.advance_pursuit(t).unwrap();
        assert_eq!(goal_ids(&listener, cop), before, "orders changed at {t} ms");
        assert!(
            actor_records(&listener, cop).is_empty(),
            "an Actor record for the cop at {t} ms"
        );
        if listener.pursuit.session.is_none() {
            assert_eq!(goals(&listener, cop), patrol_pair(&route));
            assert!(!listener.pursuit.moded.contains(&cop));
            // One hold is left: the dispatch may not despawn the cop.
            assert!(
                !listener
                    .pursuit
                    .dispatch
                    .despawnable(cop, [5_000., 0., 0.], &[[0.; 3]]),
                "the second hold ended at {t} ms"
            );
            // Its last hold's end builds the pair (PUR-DSP-HOLD-002).
            assert!(listener.pursuit.dispatch.mode_remove(cop));
            return;
        }
    }
    panic!("the pursuit's ghosts were not deleted");
}

/// A cop the ChaseInterface drops while another game mode still holds it
/// keeps its orders: the escape mode's removal lowers its hold count to 1,
/// and the client builds the wander pair only at 0. TRACED 0x144609e30 (the
/// dispatch's game-mode remove, slot 1 of the set listener vtable
/// 0x1422b9590, no direct caller): `dec dword [rbx+0x24]` at 0x144609eb4
/// and `jne 0x14460a219` at 0x144609eb7 skip the build. No capture holds a
/// cop twice at a drop (SERVER RULE from the trace).
// Spec: PUR-DSP-HOLD-003
#[test]
fn a_dropped_cop_held_twice_keeps_its_orders() {
    use crate::traffic_content::population::tests::place_cop;
    let (mut listener, _, pursued, cops) = hosted(3);
    let (near, far) = (cops[0], cops[1]);
    listener
        .players
        .create_actor(HOST_SELECTOR as u8, 100, pursued)
        .unwrap();
    let (_, at, _) = listener
        .traffic_population
        .as_ref()
        .unwrap()
        .cop_motions()
        .into_iter()
        .find(|(cop, ..)| *cop == near)
        .unwrap();
    let racer = [at[0] + 5., at[1], at[2]];
    listener.pursuit.focus = Some(vec![crate::traffic_content::population::Focus {
        id: pursued,
        position: racer,
        velocity: [0.; 3],
        forward: [1., 0., 0.],
    }]);
    trigger_after_smashes(&mut listener, 1_000, near, pursued, 4);
    listener.advance_pursuit(1_050).unwrap();
    sighting(&mut listener, 2_000, far, pursued);
    listener.advance_pursuit(2_000).unwrap();
    assert!(session(&listener).chasing().contains(&far), "joined");
    // A second hold (another game mode's add, S5).
    listener.pursuit.dispatch.mode_add(far);
    assert_eq!(listener.pursuit_cop_entry(far).unwrap().holds, 2);
    let away = [racer[0] + 401., racer[1], racer[2]];
    let traffic = listener.traffic_population.as_mut().unwrap();
    place_cop(traffic, far, away);
    for t in (2_050..=4_066).step_by(16) {
        listener.advance_pursuit(t).unwrap();
        listener.outbound.entries.clear();
    }
    assert!(session(&listener).chasing().contains(&far), "dropped early");
    let before = goal_ids(&listener, far);
    listener.advance_pursuit(4_067).unwrap();
    assert_eq!(session(&listener).chasing(), &BTreeSet::from([near]));
    assert!(session(&listener).left().contains(&far));
    assert_eq!(listener.pursuit_cop_entry(far).unwrap().holds, 1);
    assert!(!listener.pursuit.moded.contains(&far));
    assert!(
        !listener.pursuit.chasers.contains_key(&far),
        "still one of the chasers"
    );
    assert_eq!(
        goal_ids(&listener, far),
        before,
        "orders changed at the drop"
    );
    assert!(
        actor_records(&listener, far).is_empty(),
        "an Actor record for the dropped cop"
    );
    // Later passes leave it alone too: it is no chaser any more.
    for t in [4_100, 4_150, 4_200] {
        listener.outbound.entries.clear();
        listener.advance_pursuit(t).unwrap();
        assert_eq!(goal_ids(&listener, far), before, "orders changed at {t}");
        assert!(actor_records(&listener, far).is_empty(), "at {t}");
    }
    // The last hold's end builds the pair (PUR-DSP-HOLD-002).
    assert!(listener.pursuit.dispatch.mode_remove(far));
}

/// A cop created with the LookForLawbreakersGoal alone takes that goal
/// alone again at the code 3 and the wander pair when its mode's end row
/// lets it go.
/// OBSERVED mro-easy actor 1478 (no instance cop): `[5813
/// LookForLawbreakers {0}]` before its chase, `[6218 LookForLawbreakers
/// {0}]` at 2760.577 with `flag_a` absent, `[6223 WanderGoal, 6224
/// LookForLawbreakers]` with `flag_a` true at 2764.276, mode 5418 deleted
/// 2764.476; actor 1904 `[2696 LookForLawbreakers {0}]` at 554.949.
// Proposal: specs/proposals/police-goal-lists-at-a-pursuits-outcome.md (no scenario states this yet)
#[test]
fn an_escaped_cop_outside_an_instance_takes_its_own_list_then_the_wander_pair() {
    let (mut listener, _, pursued, cops) = hosted(1);
    let before = goals(&listener, cops[0]);
    assert!(
        matches!(before.as_slice(), [Initial::LookForLawbreakersGoal(g)] if g.target == 0 && g.flag),
        "{before:?}"
    );
    let outcome = run_to_the_escape(&mut listener, cops[0], pursued);
    assert_eq!(goals(&listener, cops[0]), before, "at {outcome} ms");
    let records = actor_records(&listener, cops[0]);
    let [(update, _)] = records.as_slice() else {
        panic!("one Actor record in the outcome's update, found {records:?}");
    };
    assert_eq!((update.flag_a, &update.references_b), (None, &None));
    let (wandered, end) = run_through_the_end_row(&mut listener, cops[0], outcome);
    assert!(
        (outcome + 3_550..=outcome + 3_700).contains(&wandered),
        "let go at {wandered}, code 3 at {outcome}"
    );
    assert!(end > wandered);
}

/// A busted pursuit halts an instance cop like any other (the handbrake
/// ScriptedInputGoal; OBSERVED mro-easy actor 1695 at 608.949, no instance
/// cop): it does not take its route at the outcome, takes the wander pair
/// when the fine display closes and no second pair when the mode ends
/// (1695: one pair, 621.047, mode 2926 deleted 621.348). An instance cop's
/// bust is in no capture: the rule of the other cops is applied (SERVER
/// RULE).
// Proposal: specs/proposals/police-goal-lists-at-a-pursuits-outcome.md (no scenario states this yet)
#[test]
fn a_busting_instance_cop_is_halted_and_wanders_once() {
    let (mut listener, cop, pursued, _) = instance_lane();
    listener
        .players
        .create_actor(HOST_SELECTOR as u8, 100, pursued)
        .unwrap();
    let (mut listener, _, cop, busted) = bust_at_rest(listener, pursued, cop, 1_000);
    assert!(
        matches!(
            cop_goals(&listener, cop).as_slice(),
            [Initial::ScriptedInputGoal(_)]
        ),
        "at {busted} ms: {:?}",
        cop_goals(&listener, cop)
    );
    let mut wandering = None;
    for t in (busted + 50..=busted + 40_000).step_by(50) {
        if wandering.is_some() {
            listener
                .pursuit
                .inputs
                .push((t, Claim::Input(ClientInput::SequenceCompleted)));
            listener
                .pursuit
                .inputs
                .push((t, Claim::Input(ClientInput::ModeRoot { method: 0 })));
        }
        listener.outbound.entries.clear();
        listener.advance_pursuit(t).unwrap();
        let list = cop_goals(&listener, cop);
        match (list.as_slice(), &wandering) {
            ([Initial::ScriptedInputGoal(_)], None) => {}
            ([Initial::WanderGoal(_), Initial::LookForLawbreakersGoal(_)], None) => {
                wandering = Some(goal_ids(&listener, cop));
            }
            ([Initial::WanderGoal(_), Initial::LookForLawbreakersGoal(_)], Some(pair)) => {
                assert_eq!(&goal_ids(&listener, cop), pair, "a second pair at {t} ms");
            }
            other => panic!("at {t} ms: {other:?}"),
        }
        if listener.pursuit.session.is_none() {
            assert!(
                wandering.is_some(),
                "the mode ended before the fine display closed"
            );
            return;
        }
    }
    panic!("the pursuit's ghosts were not deleted");
}

/// A surrendered pursuit gives the cop the list it had before, as an
/// escape does. OBSERVED E1026 actor 1229 (created with the
/// LookForLawbreakersGoal alone): `[1719 LookForLawbreakers {0}]` in the
/// code 2's row 301.793, `flag_a` absent, and the wander pair `[1726,
/// 1727]` with `flag_a` true at 302.794, mode 1692 deleted 302.993. An
/// instance cop's surrender is in no capture: the same rule gives it its
/// route pair (SERVER RULE for the route; the lone goal is the official
/// row's).
// Proposal: specs/proposals/police-goal-lists-at-a-pursuits-outcome.md (no scenario states this yet)
#[test]
fn a_surrender_gives_each_cop_its_own_list_again() {
    use crate::pursuit::session::{SURRENDER_ENTITY, SURRENDER_EVENT};
    let surrender = |listener: &mut PlayerListener, cop: u16, pursued: u16| {
        trigger(listener, 1_000, cop, pursued);
        listener.advance_pursuit(1_000).unwrap();
        listener.pursuit.inputs.push((
            3_000,
            Claim::Input(ClientInput::Logic {
                entity: SURRENDER_ENTITY,
                event: SURRENDER_EVENT,
            }),
        ));
        for t in (1_050..=6_000).step_by(50) {
            listener.outbound.entries.clear();
            listener.advance_pursuit(t).unwrap();
            let ended = listener
                .pursuit
                .session
                .as_ref()
                .and_then(|(s, ..)| s.pursuit().result());
            if let Some(result) = ended {
                assert_eq!(result.outcome, crate::pursuit::Outcome::Surrendered);
                return t;
            }
        }
        panic!("no surrender");
    };
    let (mut listener, _, pursued, cops) = hosted(1);
    let before = goals(&listener, cops[0]);
    assert!(matches!(
        before.as_slice(),
        [Initial::LookForLawbreakersGoal(_)]
    ));
    let at = surrender(&mut listener, cops[0], pursued);
    assert_eq!(goals(&listener, cops[0]), before, "at {at} ms");
    let records = actor_records(&listener, cops[0]);
    let [(update, _)] = records.as_slice() else {
        panic!("one Actor record in the surrender's update, found {records:?}");
    };
    assert_eq!((update.flag_a, &update.references_b), (None, &None));
    // The surrender's end row comes 1.0 s after the code 2.
    let (wandered, end) = run_through_the_end_row(&mut listener, cops[0], at);
    assert!(
        (at + 950..=at + 1_100).contains(&wandered),
        "let go at {wandered}, surrender at {at}"
    );
    assert!(end > wandered);

    let (mut listener, cop, pursued, route) = instance_lane();
    let at = surrender(&mut listener, cop, pursued);
    assert_eq!(goals(&listener, cop), patrol_pair(&route), "at {at} ms");
}
