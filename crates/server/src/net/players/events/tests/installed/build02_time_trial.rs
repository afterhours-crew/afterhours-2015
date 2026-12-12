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

use super::build02_session::{FEATURE, require_installation};
use super::story_session::{Save, installed_story};
use crate::messages::chapters::build02::{OBJ03_INVITATION, OBJ03_TIME_TRIAL};
use nfs_storage::{AccountId, Batch, MemoryRepository, Op};

const TT042: &str = "gameplay/gamemodes/time_trial_042_nar";

/// The hash of the invitation `objective`'s activation sends, checked by
/// its flat number.
fn invitation_hash(story: &crate::progression::Content, objective: u64, flat: u16) -> u32 {
    let messages = story.messages.as_ref().unwrap();
    let sent: Vec<_> = messages
        .active
        .iter()
        .filter(|p| p.objective == objective)
        .collect();
    let [plan] = sent.as_slice() else {
        panic!("one invitation for {objective}: {sent:?}")
    };
    assert_eq!(messages.catalog.by_hash(plan.hash).unwrap().flat, flat);
    plan.hash
}

/// The facts of a save whose `objective` is active and whose invitation
/// `hash` was read: the installed result rule of `objective` holds with
/// them and not without the read.
fn active_and_read(story: &crate::progression::Content, objective: u64, hash: u32) -> Vec<Fact> {
    let rule = story
        .objective_results
        .iter()
        .find(|r| r.objective == objective)
        .unwrap_or_else(|| panic!("no installed result rule for {objective}"));
    let read = rule
        .enabled
        .facts()
        .find(|f| matches!(f, Fact::MessageRead { hash: h, .. } if *h == hash))
        .unwrap_or_else(|| panic!("{objective}'s rule reads invitation {hash}"));
    let facts = vec![Fact::Active(objective), read];
    let holds = |facts: &[Fact]| rule.enabled.evaluate(|f| Some(facts.contains(&f))).unwrap();
    assert!(holds(&facts), "{facts:?}");
    assert!(!holds(&facts[..1]), "the rule needs the read invitation");
    facts
}

/// Drive `id` through the session on the INSTALLED story (its own result
/// rules, no re-homing) from a save holding `facts`, with the car reporting
/// `velocity` from the intro's end: the story actions the result queues and
/// the race time against the target time.
fn installed_session(
    installed: &mut Installed,
    id: &str,
    facts: &[Fact],
    velocity: [f32; 3],
    pace: f64,
) -> (Vec<crate::net::items::story::Action>, f64, f64) {
    let story = installed_story(installed);
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let content = prepared.contents().next().unwrap().clone();
    let target = f64::from(content.event().game_mode.target_time.unwrap()) * 1000.;
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(installed, &sprint);
    let save = Save::new(&story, facts, &[], 0);
    let (mut h, run, now, frame, _) = drive_to_intro_end(&world, Arc::new(content));
    h.listener.progression = Some(story.clone());
    h.listener.persistent = Some(save.loaded());
    report_velocity(&mut h, velocity, now);
    let run = drive_from_countdown_at(h, run, now, frame, &mut |_: &mut Harness, _: u64| {}, pace);
    (run.story, f64::from(run.race_ms.unwrap()), target)
}

/// The recorded narrative vector (67.1411 m/s on the wire).
const RECORDED: [f32; 3] = [-15.593_75, 5.25, -65.093_75];

/// On the installed story and its own rule (the objective active and
/// invitation 396 read): the narrative "Red Makes It Faster" at the
/// recorded speed completes `Obj02 Time Trial + target speed`; at an input
/// of 67.056 (67.03125 on the wire) it does not; the ordinary trial at the
/// recorded speed does not.
fn the_installed_story_completes_the_build02_time_trial_only_in_the_narrative_at_speed() {
    let mut installed = installed().expect("requires the installed story");
    let story = installed_story(&mut installed);
    let hash = invitation_hash(&story, OBJ02_TIME_TRIAL, 396);
    let facts = active_and_read(&story, OBJ02_TIME_TRIAL, hash);
    for (id, velocity, completes) in [
        (STORY, RECORDED, true),
        (STORY, [67.056, 0., 0.], false),
        (ORDINARY, RECORDED, false),
    ] {
        let (story, race_ms, target) =
            installed_session(&mut installed, id, &facts, velocity, WINNING_PACE);
        assert!(race_ms <= target, "{id}: {race_ms} ms within {target}");
        assert_eq!(
            completed(&story),
            if completes {
                vec![OBJ02_TIME_TRIAL]
            } else {
                vec![]
            },
            "{id} at {velocity:?}"
        );
    }
}

/// On the installed story and its own rule (the objective active and
/// invitation 907 read): Tanel's Leap within its target queues one story
/// action, the completion of `Obj03 Time Trial` (whose commit carries the
/// story offer and its part message); after its target it queues none, so
/// neither an offer nor a part message can follow (official late TT042,
/// research `r37/build03-lane/check_story_parts.py --late-tt042`).
fn the_installed_story_completes_obj03_on_tanels_leap_within_its_target() {
    let mut installed = installed().expect("requires the installed story");
    let story = installed_story(&mut installed);
    let hash = invitation_hash(&story, OBJ03_TIME_TRIAL, 907);
    assert_eq!(
        story
            .messages
            .as_ref()
            .unwrap()
            .catalog
            .by_hash(hash)
            .unwrap()
            .name,
        OBJ03_INVITATION
    );
    let facts = active_and_read(&story, OBJ03_TIME_TRIAL, hash);
    for (pace, completes) in [(WINNING_PACE, true), (15., false)] {
        let (story, race_ms, target) =
            installed_session(&mut installed, TT042, &facts, [25., 0., 0.], pace);
        assert_eq!(
            race_ms <= target,
            completes,
            "{race_ms} ms against {target}"
        );
        assert_eq!(
            completed(&story),
            if completes {
                vec![OBJ03_TIME_TRIAL]
            } else {
                vec![]
            },
            "{race_ms} ms"
        );
        assert_eq!(story.len(), usize::from(completes), "{story:?}");
    }
}

/// The intake manifold `Obj03 Time Trial` grants (READ installed item
/// document; OBSERVED official flow 21 row 49656).
const MANIFOLD: &str = "918f58f9a6b08c585faf8041195743ed";

/// `Obj03 Time Trial`'s completion, planned with the installed policies as
/// the story path plans a completion's grants (`net::items::story`
/// `story_grants`: the story offers, then the unlock-message intents of
/// those offers, in the completion's batch): one ownerless PURCHASABLE
/// intake manifold at 1,520 (sell 988) is saved, with one saved part-message
/// intent naming the part (attachment `0024e30277`, official flow 21 row
/// 49975); a driver already holding an owned copy gets the offer and no
/// part message (the count gate of the story rewards specs). A second
/// planning grants nothing more.
// Spec: STY-B02-012
#[test]
fn the_obj03_completion_offers_the_installed_intake_manifold_for_1520_with_its_part_message() {
    use nfs_services::messages::unlocks;
    let Some(mut installed) = installed() else {
        return;
    };
    let guid: [u8; 16] =
        std::array::from_fn(|i| u8::from_str_radix(&MANIFOLD[2 * i..2 * i + 2], 16).unwrap());
    let notifications = crate::messages::installed(&mut installed.index)
        .unwrap()
        .unlock_policy()
        .unwrap()
        .unwrap();
    let catalog = installed.items.inventory().unwrap();
    let grants = installed
        .items
        .purchase_offers()
        .unwrap()
        .item_unlocks()
        .unwrap();
    assert_eq!(
        grants.story_grants(OBJ03_TIME_TRIAL).collect::<Vec<_>>(),
        [&guid]
    );
    let (part, hashes) = notifications.part_messages(&guid).expect("a part message");
    assert_eq!(part, 0x24e3_0277);
    assert!(!hashes.is_empty());
    for holds in [false, true] {
        let repository = MemoryRepository::default();
        let account = AccountId::from_owned_config([72; 16]).unwrap();
        nfs_services::inventory::load(&repository, account, catalog, 1, Timestamp(1)).unwrap();
        if holds {
            // An earlier offer of the part, bought: an owned copy.
            let snapshot = repository.snapshot(account).unwrap();
            let mut ops = grants
                .story_operations(&snapshot, catalog, OBJ03_TIME_TRIAL)
                .unwrap();
            for op in &mut ops {
                if let Op::Insert(record) = op {
                    record.state = nfs_world::items::OWNED;
                }
            }
            repository
                .apply(
                    account,
                    &Batch {
                        id: 900,
                        expected_generation: snapshot.generation,
                        ops,
                    },
                    Timestamp(2),
                )
                .unwrap();
        }
        let before = repository.snapshot(account).unwrap();
        let mut batch = Batch {
            id: 901,
            expected_generation: before.generation,
            ops: grants
                .story_operations(&before, catalog, OBJ03_TIME_TRIAL)
                .unwrap(),
        };
        assert!(!batch.ops.is_empty(), "holds {holds}: an offer is planned");
        batch
            .ops
            .extend(notifications.operations(&before, catalog, &batch).unwrap());
        repository.apply(account, &batch, Timestamp(3)).unwrap();
        let after = repository.snapshot(account).unwrap();
        let offered: Vec<_> = after
            .items
            .values()
            .filter(|r| r.definition.0 == guid && r.state == nfs_world::items::PURCHASABLE)
            .map(|r| (r.owner, r.buy_price, r.sell_price))
            .collect();
        assert_eq!(offered, [(None, 1_520, 988)], "holds {holds}");
        let intents: Vec<_> = unlocks::pending(
            after
                .tables
                .get(&nfs_services::persistent::key(unlocks::TABLE)),
        )
        .unwrap()
        .into_iter()
        .filter(|p| p.part == Some(part))
        .collect();
        if holds {
            assert!(intents.is_empty(), "{intents:?}");
        } else {
            assert_eq!(
                intents.iter().map(|p| p.hash).collect::<BTreeSet<_>>(),
                hashes.iter().copied().collect::<BTreeSet<_>>()
            );
            assert!(intents.iter().all(|p| p.signal == after.generation));
        }
        // Once: the next planning finds the offer and grants nothing more.
        assert!(
            grants
                .story_operations(&after, catalog, OBJ03_TIME_TRIAL)
                .unwrap()
                .is_empty()
        );
    }
}

// Executes: STY-B02-008
// Spec: STY-B02-008
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_b02_008() {
    let given = [
        "Given the Build 02 time trial objective is active and Amy's invitation was read",
        "Given the driver races the narrative \"Red Makes It Faster\" time trial",
    ];
    let case = |speed: &str, outcome: &str| {
        [
            given[0].to_owned(),
            given[1].to_owned(),
            format!(
                "When the car's reported speed, as the server decodes it, reaches {speed} m/s during the race"
            ),
            "When the driver finishes the trial".to_owned(),
            format!("Then the server {outcome} the time trial objective"),
        ]
    };
    let expected: Vec<String> = [
        case(
            "67.03125 (an input of 67.056 on the wire)",
            "does not complete",
        ),
        case("67.0625", "completes"),
        case("67.1411 (the recorded narrative vector)", "completes"),
        case("25, finishing after the target time", "does not complete"),
    ]
    .concat();
    crate::feature_steps::example(
        FEATURE,
        "STY-B02-008",
        &expected.iter().map(String::as_str).collect::<Vec<_>>(),
        || {
            require_installation();
            // Every example on the installed rule: 67.03125 on the wire does
            // not complete, 67.0625 and the recorded vector do (within the
            // target), and 25 m/s after the target does not.
            the_narrative_time_trial_completes_only_at_the_target_speed_on_the_wire();
            a_slow_narrative_time_trial_leaves_the_objective_active();
            // "During the race": the speed counts from the racing phase and
            // its highest sample is kept to the finish.
            the_race_keeps_its_highest_wire_speed_from_the_racing_phase_only();
            // The Given: the installed story's own rule needs the objective
            // active and invitation 396 read, and completes on it.
            the_installed_story_completes_the_build02_time_trial_only_in_the_narrative_at_speed();
        },
    );
}

// Executes: STY-B02-009
// Spec: STY-B02-009
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_b02_009() {
    crate::feature_steps::example(
        FEATURE,
        "STY-B02-009",
        &[
            "Given the Build 02 time trial objective is active and Amy's invitation was read",
            "When the driver finishes the ordinary \"Red Makes It Faster\" time trial after reaching 67.1411 m/s in it",
            "Then the server does not complete the time trial objective",
        ],
        || {
            require_installation();
            the_ordinary_time_trial_at_speed_leaves_the_story_objective_active();
            the_installed_story_completes_the_build02_time_trial_only_in_the_narrative_at_speed();
        },
    );
}

// Executes: STY-B02-011
// Spec: STY-B02-011
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_b02_011() {
    crate::feature_steps::example(
        FEATURE,
        "STY-B02-011",
        &[
            "Given the Obj03 time trial objective is active and Amy's invitation 907 was read",
            "When the driver finishes the narrative \"Tanel's Leap\" time trial within its target time",
            "Then the server completes the Obj03 time trial objective",
            "Given the Obj03 time trial objective is active and Amy's invitation 907 was read",
            "When the driver finishes the narrative \"Tanel's Leap\" time trial after its target time",
            "Then the server does not complete the Obj03 time trial objective",
        ],
        || {
            require_installation();
            the_second_time_trial_completes_on_its_met_target_only();
            the_installed_story_completes_obj03_on_tanels_leap_within_its_target();
        },
    );
}

// Executes: STY-B02-012
// Spec: STY-B02-012
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_b02_012() {
    crate::feature_steps::example(
        FEATURE,
        "STY-B02-012",
        &[
            "Given the Obj03 time trial objective is active and Amy's invitation 907 was read",
            "When the driver wins the narrative \"Tanel's Leap\" time trial within its target time",
            "Then the server offers the intake manifold in the shop for 1,520, owned by nobody, and saves the offer",
            "Then unless the driver already holds that part, its part message arrives in the phone once, after the offer, and is saved",
        ],
        || {
            require_installation();
            // The win completes `Obj03 Time Trial` on the installed story;
            // a late finish queues nothing (no offer, no part message).
            the_installed_story_completes_obj03_on_tanels_leap_within_its_target();
            // Its completion offers the installed manifold at 1,520 with
            // its saved part-message intent, none for a driver holding it.
            the_obj03_completion_offers_the_installed_intake_manifold_for_1520_with_its_part_message();
            // The story path commits the offer with the intent once
            // (retries grant nothing), and the part message is delivered
            // after the offer's announcement, at its delay.
            crate::net::items::story::tests::a_story_completion_offers_its_part_with_its_message_intent_once();
            crate::net::players::unlock_notifications::tests::a_completion_announces_its_state_before_its_offer_and_the_part_message_follows();
        },
    );
}
