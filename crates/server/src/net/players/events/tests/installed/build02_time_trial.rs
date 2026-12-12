// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Amy's Build 02 time trial with a target speed (#409, DRAFT
//! `STY-B02-008` and `STY-B02-009`): `Obj02 Time Trial + target speed`
//! completes on a reported result of the narrative `time_trial_041_nar`
//! once the car's speed on the wire has reached 67.05599975585938 m/s
//! inside that event (installed build02 EventAndGate #103,
//! `nfs_content::progression::results::SpeedGate`).
//!
//! READ: the rule is the installed one (asserted below) re-homed on the
//! test catalog's objective 30, as the trial position tests do
//! (CONSTRUCTED: the test catalog holds objectives 10, 20 and 30).
//! OBSERVED, official Amy Medium flow 21 (research `r37/build02-next`,
//! `speed_wire.log`): the chassis codec reads an input of 67.056 m/s back
//! as 67.03125, keeps 67.0625, and keeps the recorded narrative vector
//! [-15.59375, 5.25, -65.09375] (67.1411 m/s, row 21073, 8.516 s after
//! tracking began). The speed is set through the codec here and the server
//! reads its decoded value, so the tests are on the wire values.
use super::*;
use nfs_content::progression::{
    conditions::{Condition, Fact},
    results::Completion,
};
use nfs_storage::{InventoryRepository, Timestamp};
use nfs_world::replication::vehicle::chassis::Controls;

const OBJ02_TIME_TRIAL: u64 = crate::messages::chapters::build02::OBJ02_TIME_TRIAL;
const STORY: &str = "gameplay/gamemodes/time_trial_041_nar";
const ORDINARY: &str = "gameplay/gamemodes/time_trial_041";
/// A winning synthetic crossing pace (m/s): the installed course takes
/// 236.3 s at the shared 30 m/s, after its 193 s target; at 50 m/s it ends
/// within the target (official narrative finish 129.076 s, research
/// `r37/build02-next/trial-crossings.json`).
const WINNING_PACE: f64 = 50.;

struct Trial {
    world: World,
    story: event_logic::Content,
    ordinary: event_logic::Content,
    rule: Completion,
}

fn trial() -> Option<Trial> {
    let mut installed = installed()?;
    let build02 = crate::messages::chapters::build02::CHAPTER;
    assert!(
        build02.story_events.contains(&(STORY, OBJ02_TIME_TRIAL)),
        "build02 prepares {STORY} for its time trial objective"
    );
    let prepared = installed.prepare(&[ORDINARY, STORY]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let find = |id: &str| {
        prepared
            .contents()
            .find(|c| c.event().game_mode_id == id)
            .unwrap_or_else(|| panic!("{id} prepared"))
            .clone()
    };
    let (story, ordinary) = (find(STORY), find(ORDINARY));
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let rule = installed
        .index
        .objective_results(&BTreeSet::from([OBJ02_TIME_TRIAL]))
        .unwrap()
        .remove(0);
    let gate = rule.speed.as_ref().expect("a speed-gated completion");
    assert_eq!(gate.threshold(), 67.056_f32);
    assert!(rule.requirement.is_none(), "any reported result, no filter");
    assert!(rule.categories.is_subset(&story.event().categories));
    assert!(gate.context.is_subset(&story.event().categories));
    Some(Trial {
        world,
        story,
        ordinary,
        rule,
    })
}

/// The test catalog with objective 30 active, completed by `rule`.
fn progression(
    rule: &Completion,
) -> (
    Arc<crate::progression::Content>,
    Arc<crate::persistent::Loaded>,
) {
    let progression =
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_objective_results(vec![Completion {
                objective: 30,
                enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
                ..rule.clone()
            }])
            .unwrap();
    let progression = Arc::new(progression);
    let (repository, account, _) = crate::progression::tests::local();
    let policy = progression.catalog.story_policy(progression.settings);
    for objective in [10, 20] {
        let before = repository.snapshot(account).unwrap();
        let nfs_services::story::Prepared::Mutation(batch) = policy
            .complete(
                &before,
                before.generation,
                policy.next_operation(&before).unwrap(),
                objective,
                vec![],
            )
            .unwrap()
        else {
            panic!("new completion");
        };
        repository.apply(account, &batch, Timestamp(3)).unwrap();
    }
    let loaded = Arc::new(
        crate::progression::tests::tables()
            .view(&repository.snapshot(account).unwrap())
            .unwrap(),
    );
    (progression, loaded)
}

/// Report the car's chassis with `velocity` through the codec at `now`.
/// Returns the decoded (wire) velocity.
fn report_velocity(h: &mut Harness, velocity: [f32; 3], now: u64) -> [f32; 3] {
    let car = h.race().car;
    let persona = h.listener.persona;
    let players = &mut h.listener.players;
    let old = players
        .vehicle_physics(HOST_SELECTOR as u8, persona, car)
        .unwrap();
    let mut motion = old.decode([0.; 3]).unwrap();
    motion.velocity = velocity;
    let mut physics = motion.encode([0.; 3], &Controls::new(3).unwrap()).unwrap();
    physics.controls = old.controls.clone();
    let wire = physics.decode([0.; 3]).unwrap().velocity;
    players
        .set_vehicle_physics(HOST_SELECTOR as u8, persona, car, physics)
        .unwrap();
    players.record_pose(car, now).unwrap();
    wire
}

/// Drive `content` through its course at the synthetic crossing `pace`
/// (m/s) with the car's chassis reporting `velocity` from the end of the
/// intro on: the run, the wire speed, the race's highest sampled speed.
fn race(
    world: &World,
    content: &event_logic::Content,
    rule: &Completion,
    velocity: [f32; 3],
    pace: f64,
) -> (Run, f32, Option<f32>) {
    let (progression, loaded) = progression(rule);
    let (mut h, run, now, frame, _) = drive_to_intro_end(world, Arc::new(content.clone()));
    h.listener.progression = Some(progression);
    h.listener.persistent = Some(loaded);
    let wire = report_velocity(&mut h, velocity, now);
    let speed = wire.iter().map(|v| v * v).sum::<f32>().sqrt();
    let top = std::cell::Cell::new(None);
    let run = drive_from_countdown_at(
        h,
        run,
        now,
        frame,
        &mut |h: &mut Harness, _: u64| top.set(h.race().top_speed),
        pace,
    );
    (run, speed, top.get())
}

fn completed(story: &[crate::net::items::story::Action]) -> Vec<u64> {
    story
        .iter()
        .filter_map(|a| a.completed_objective())
        .collect()
}

/// On the wire: 67.056 m/s reads back 67.03125 and does not complete the
/// objective; 67.0625 and the recorded narrative vector do.
// Spec: STY-B02-008
#[test]
fn the_narrative_time_trial_completes_only_at_the_target_speed_on_the_wire() {
    let Some(t) = trial() else {
        return;
    };
    let target = f64::from(t.story.event().game_mode.target_time.unwrap()) * 1000.;
    for (velocity, wire, completes) in [
        ([67.056, 0., 0.], 67.031_25, false),
        ([67.031_25, 0., 0.], 67.031_25, false),
        ([67.0625, 0., 0.], 67.0625, true),
        ([-15.593_75, 5.25, -65.093_75], 67.141_075, true),
    ] {
        let (run, speed, top) = race(&t.world, &t.story, &t.rule, velocity, WINNING_PACE);
        assert!(
            (speed - wire).abs() < 1e-5,
            "{velocity:?} read back {speed}"
        );
        assert_eq!(top, Some(speed), "the race sampled the wire speed");
        let race_ms = f64::from(run.race_ms.unwrap());
        assert!(
            race_ms <= target,
            "{race_ms} ms within the {target} ms target"
        );
        assert_eq!(
            completed(&run.story),
            if completes { vec![30] } else { Vec::new() },
            "{velocity:?} (wire {speed} m/s): {:?}",
            run.story
        );
    }
}

/// The race keeps its highest sampled wire speed: a car that reached the
/// target speed and then slowed before the finish still holds it (the
/// installed CompareFloat #84 `A>=B` fires into EventAndGate #103 when the
/// speed crosses, and only leaving the context resets the gate). Speed
/// reported before the racing phase does not count (DRAFT `STY-B02-008`
/// evidence, INFERRED window). CONSTRUCTED: the phase is set to racing by
/// hand after the intro, and the samples are taken directly.
// Spec: STY-B02-008
#[test]
fn the_race_keeps_its_highest_wire_speed_from_the_racing_phase_only() {
    let Some(t) = trial() else {
        return;
    };
    let (mut h, _, now, _, _) = drive_to_intro_end(&t.world, Arc::new(t.story.clone()));
    let fast = report_velocity(&mut h, [-15.593_75, 5.25, -65.093_75], now);
    let fast = fast.iter().map(|v| v * v).sum::<f32>().sqrt();
    h.listener.sample_event_speeds(now);
    assert_ne!(h.race().phase, Phase::Racing);
    assert_eq!(h.race().top_speed, None, "no speed before the racing phase");
    let participant = h.participant;
    h.listener
        .event_state
        .entries
        .get_mut(&participant)
        .and_then(|e| e.race.as_mut())
        .unwrap()
        .phase = Phase::Racing;
    h.listener.sample_event_speeds(now + 50);
    assert_eq!(h.race().top_speed, Some(fast));
    report_velocity(&mut h, [25., 0., 0.], now + 100);
    h.listener.sample_event_speeds(now + 100);
    assert_eq!(h.race().top_speed, Some(fast), "the highest speed is kept");
    assert!(t.rule.speed.as_ref().unwrap().reached(fast));
}

/// A slow run (the car never near the target speed, the course slower than
/// its target) leaves the objective active.
// Spec: STY-B02-008
#[test]
fn a_slow_narrative_time_trial_leaves_the_objective_active() {
    let Some(t) = trial() else {
        return;
    };
    let target = f64::from(t.story.event().game_mode.target_time.unwrap()) * 1000.;
    let (run, speed, _) = race(&t.world, &t.story, &t.rule, [25., 0., 0.], 25.);
    assert_eq!(speed, 25.);
    assert!(f64::from(run.race_ms.unwrap()) > target, "a losing time");
    assert!(completed(&run.story).is_empty(), "{:?}", run.story);
}

/// The ordinary `time_trial_041` at the recorded narrative speed leaves the
/// story objective active: the speed counts only inside the narrative
/// event's context (installed ParticipantContextReporter #127).
// Spec: STY-B02-009
#[test]
fn the_ordinary_time_trial_at_speed_leaves_the_story_objective_active() {
    let Some(t) = trial() else {
        return;
    };
    let gate = t.rule.speed.as_ref().unwrap();
    assert!(
        !gate.context.is_subset(&t.ordinary.event().categories),
        "the ordinary event lacks the narrative context"
    );
    let (run, speed, _) = race(
        &t.world,
        &t.ordinary,
        &t.rule,
        [-15.593_75, 5.25, -65.093_75],
        WINNING_PACE,
    );
    assert!(gate.reached(speed));
    assert!(run.race_ms.is_some(), "the ordinary trial finished");
    assert!(completed(&run.story).is_empty(), "{:?}", run.story);
}

/// Tanel's Leap (`time_trial_042_nar`), `Obj03 Time Trial`'s story event:
/// the installed rule (position == 1, the trial's met target) re-homed on
/// objective 30. Within the 223 s target the trial completes it; after the
/// target it does not (READ installed reporter and filter; OBSERVED
/// official finish 160.738 s, research `r37/build02-next`).
// Spec: STY-B02-011
#[test]
fn the_second_time_trial_completes_on_its_met_target_only() {
    const OBJ03_TIME_TRIAL: u64 = crate::messages::chapters::build02::OBJ03_TIME_TRIAL;
    const TT042: &str = "gameplay/gamemodes/time_trial_042_nar";
    let Some(mut installed) = installed() else {
        return;
    };
    assert!(
        crate::messages::chapters::build02::CHAPTER
            .story_events
            .contains(&(TT042, OBJ03_TIME_TRIAL))
    );
    let prepared = installed.prepare(&[TT042]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let content = prepared.contents().next().unwrap().clone();
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let rule = installed
        .index
        .objective_results(&BTreeSet::from([OBJ03_TIME_TRIAL]))
        .unwrap()
        .remove(0);
    assert!(rule.speed.is_none(), "no speed gate on the second trial");
    let requirement = rule.requirement.as_ref().expect("a position filter");
    assert!(requirement.accepts(1) && !requirement.accepts(0));
    let target = f64::from(content.event().game_mode.target_time.unwrap()) * 1000.;
    for (pace, completes) in [(WINNING_PACE, true), (15., false)] {
        let (progression, loaded) = progression(&rule);
        let (mut h, run, now, frame, _) = drive_to_intro_end(&world, Arc::new(content.clone()));
        h.listener.progression = Some(progression);
        h.listener.persistent = Some(loaded);
        let run =
            drive_from_countdown_at(h, run, now, frame, &mut |_: &mut Harness, _: u64| {}, pace);
        let race_ms = f64::from(run.race_ms.unwrap());
        assert_eq!(
            race_ms <= target,
            completes,
            "{race_ms} ms against {target}"
        );
        assert_eq!(
            completed(&run.story),
            if completes { vec![30] } else { Vec::new() },
            "{race_ms} ms: {:?}",
            run.story
        );
    }
}
