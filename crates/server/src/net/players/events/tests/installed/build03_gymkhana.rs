// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Build 03's narrative Gymkhana 022 through the session's result report
//! (#409 round 37): the drift intro, the countdown with the gymkhana score
//! logic, the 43 checkpoints of its one lap, the finish at the last one,
//! first place with the driver's score, and the story result that completes
//! `Obj01_Gymkhana`; the ordinary Gymkhana 022 completes nothing.
//!
//! OBSERVED, official Amy Medium flow 21 (`r37/build03-lane/gymkhana-crossings.json`):
//! both gymkhanas create the drift intro then the countdown; owner 253 passes
//! 43 checkpoints, the finish crossing at 142.070 s (ordinary) and 120.858 s
//! (narrative); the scores 30,947 and 38,802 are already in the score logic's
//! field 5 before the finish; the narrative's first place coincides with the
//! objective's completion (telemetry 4057/4058 s), the ordinary's does not.
//! The story gymkhana's authored opponent is not driven here (it stays on
//! the route, as the official one did after the driver's finish).
//! READ: `Obj01_Gymkhana`'s installed rule (categories {4048558491},
//! `positionscoretag == 1`, no feedback).
//! CONSTRUCTED: the test catalog holds objective 30, so the installed rule is
//! re-homed on it (active objective 30; its read-invitation condition is the
//! chapter's, not exercised here), as the style01 test does. Crossings and the
//! client's sequence reports are constructed.
use super::*;
use crate::net::items::story::Action;
use nfs_content::progression::{
    conditions::{Condition, Fact},
    results::Completion,
};

const STORY: &str = "gameplay/gamemodes/gymkhana_022_nar";
const ORDINARY: &str = "gameplay/gamemodes/gymkhana_022";

// Spec: EVT-GYM-002
// Spec: STY-B03-002
#[test]
fn the_build03_gymkhana_finishes_first_at_its_last_checkpoint_and_only_the_story_one_completes() {
    let Some(mut installed) = installed() else {
        return;
    };
    let objective = crate::messages::chapters::build03::OBJ01_GYMKHANA;
    let rule = installed
        .index
        .objective_results(&BTreeSet::from([objective]))
        .unwrap()
        .remove(0);
    assert!(rule.feedback.is_empty(), "{rule:?}");
    let requirement = rule.requirement.clone().unwrap();
    let prepared = installed.prepare(&[STORY, ORDINARY]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = scoring_for(&installed, &prepared);
    let messages = crate::messages::Content::prepare(&mut installed.index).unwrap();
    let rehomed = Completion {
        objective: 30,
        enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
        ..rule.clone()
    };
    let (progression, loaded) = super::style01::story(rehomed, messages);
    for (id, human) in [(STORY, 38_802), (ORDINARY, 30_947)] {
        let content = prepared
            .contents()
            .find(|c| c.event().game_mode_id == id)
            .unwrap()
            .clone();
        assert_eq!(content.family(), event_logic::Family::Gymkhana, "{id}");
        let rewards = content.event().rewards;
        let run = drive_drift(
            &world,
            Arc::new(content),
            scoring.clone(),
            &DriftScores {
                human,
                opponents: Vec::new(),
            },
            Some(progression.clone()),
            Some(loaded.clone()),
        );
        // The story gymkhana authors one opponent (official: a second
        // participant, id 8005, still on the route after the driver's
        // finish), the ordinary none. The driver who reaches the last
        // checkpoint places first, with the banked score (the chain is 0
        // here) and the first place's payout.
        assert_eq!(run.opponents, usize::from(id == STORY), "{id}");
        assert_eq!(run.position, Some(1), "{id}");
        assert!(requirement.accepts(run.position.unwrap()), "{id}");
        assert_eq!(run.score, Some(human), "{id}");
        assert_eq!(
            (run.cash, run.rep),
            (Some(rewards.cash as u32), Some(rewards.rep)),
            "{id}"
        );
        let completions: Vec<_> = run
            .story
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    Action::Complete { .. }
                        | Action::CompleteWithFeedback { .. }
                        | Action::Message { .. }
                )
            })
            .collect();
        if id == STORY {
            assert_eq!(
                completions,
                [&Action::Complete { objective: 30 }],
                "{id}: {:?}",
                run.story
            );
        } else {
            // The ordinary gymkhana carries no story category: its first
            // place leaves the objective active (official 3884 s).
            assert!(completions.is_empty(), "{id}: {:?}", run.story);
        }
    }
}

/// E1285 row 74752 (`touge::SLIDE`, `scoring::hosted_tests::SLIDE`): a
/// slide's speed (m/s) and slip angle (rad).
const SLIDE: (f32, f32) = (10.973_022, 0.462_644_43);

/// Tick the driver's live gymkhana score session through a constructed
/// slide (9 m/s, then the slide at 30 Hz, as the touge's driving-style
/// session) and return its (bank, running chain) afterwards.
fn slide_score_session(h: &mut Harness, walks: u32) -> (i32, i32) {
    use nfs_world::scoring::interpreter::{Inputs, Vehicle};
    let (participant, car) = (h.participant, h.car);
    // The driver's session runs on the key the server starts it with, the
    // persona (`scoring_inputs`), and banks under it.
    let persona = h.listener.persona;
    let scoring = h.listener.scoring.clone().unwrap();
    let family = h.content.family();
    assert_eq!(family, event_logic::Family::Gymkhana);
    let inputs = |speed: f32, now: f64| Inputs {
        participant: persona,
        vehicle: Some({
            let mut vehicle = Vehicle::from_motion(
                u32::from(car),
                &nfs_world::replication::vehicle::chassis::Motion {
                    identity: 0,
                    revision: 0,
                    position: [0., 0., 0.],
                    quaternion: [0., 0., 0., 1.],
                    velocity: [speed * SLIDE.1.sin(), 0., speed * SLIDE.1.cos()],
                    angular_velocity: [0., 0., 0.],
                },
            )
            .unwrap();
            vehicle.airborne = Some(false);
            vehicle.state_3c230e35 = Some(false);
            vehicle
        }),
        others: vec![],
        participants: vec![],
        road: None,
        stats: None,
        now,
        time_scale: crate::scoring::TIME_SCALE,
    };
    let entity = h
        .listener
        .scoring_state
        .live
        .get_mut(&participant)
        .unwrap()
        .entities
        .iter_mut()
        .find(|e| matches!(e.which, crate::scoring::Which::EventLogic(_)))
        .unwrap();
    for walk in 0..walks {
        let speed = if walk < 10 { 9. } else { SLIDE.0 };
        entity
            .session
            .tick(1. / 30., &inputs(speed, 5.0 + f64::from(walk) / 30.))
            .unwrap();
    }
    let bank =
        crate::net::players::events::drift_bank(&scoring, entity.which, &entity.session, persona)
            .unwrap();
    // The running chain read from the score logic's own replicated field 6
    // (object 7, `event_logic::GYMKHANA_SCORE_CHAIN`), not through the
    // server's bank-plus-chain total.
    let Some(nfs_world::scoring::value::Value::Integer(chain)) =
        scoring.synced_value(entity.which, &entity.session, 6)
    else {
        panic!("{family:?}: score logic field 6 unset");
    };
    (bank, chain)
}

/// Both Gymkhana 022 variants finish at their last checkpoint after the
/// drift intro and the countdown, with the driver's banked score plus the
/// chain still running at the finish, and place the driver first. The
/// chain is a constructed slide through the installed score logic's drift
/// core (`driftscorecorelogicprefab` cast 36 into the gymkhana score logic's
/// synced object 7); the official finishes had field 6 at 0, so the slide is
/// what shows the chain is added. CONSTRUCTED: the crossings, the banked
/// scores (the official 38,802 and 30,947) and the slide.
// Spec: EVT-GYM-002
#[test]
fn a_build03_gymkhana_finish_scores_the_bank_plus_the_running_chain() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&[STORY, ORDINARY]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = scoring_for(&installed, &prepared);
    for (id, human) in [(STORY, 38_802), (ORDINARY, 30_947)] {
        let content = prepared
            .contents()
            .find(|c| c.event().game_mode_id == id)
            .unwrap()
            .clone();
        assert_eq!(content.family(), event_logic::Family::Gymkhana, "{id}");
        assert_eq!(content.event().game_mode.checkpoints.len(), 43, "{id}");
        let mut running = None;
        let (h, run, _) = drive_drift_to_report_with(
            &world,
            Arc::new(content),
            scoring.clone(),
            &DriftScores {
                human,
                opponents: Vec::new(),
            },
            None,
            None,
            |h| {
                assert_eq!(h.race().phase, Phase::Racing, "{id}");
                running = Some(slide_score_session(h, 120));
            },
        );
        let (bank, chain) = running.unwrap();
        assert_eq!(bank, human, "{id}: the slide's chain is not banked yet");
        assert!(chain > 0, "{id}: a chain is running: {chain}");
        // The harness's last crossing finishes it (its constructed
        // crossings run past the authored 150 s EventTime, which does not
        // end the gymkhana).
        let finish = h.race().finish.unwrap();
        assert_eq!(finish.position, 1, "{id}: {finish:?}");
        // The score: the bank plus the chain still running.
        assert_eq!(run.score, Some(bank + chain), "{id}");
        assert_eq!(run.position, Some(1), "{id}");
        // Result analysis, awards and outro: the result report started
        // after the outro's completion and the credit's commit.
        assert!(h.race().reporting_started, "{id}");
        assert!(run.cash.is_some() && run.rep.is_some(), "{id}");
    }
}

/// The installed story on a save (`story_session`), a listener for its
/// timers, and the hashes of the two Build 03 invitations checked by name
/// and official flat (444, 309).
fn build03_story(installed: &mut Installed) -> (Arc<crate::progression::Content>, u32, u32) {
    use crate::messages::chapters::build03::{OBJ01_INVITATION, OBJ03_INVITATION};
    let story = super::story_session::installed_story(installed);
    let messages = story.messages.as_ref().unwrap();
    let hash = |objective: u64, name: &str, flat: u16| {
        let sent: Vec<_> = messages
            .active
            .iter()
            .filter(|p| p.objective == objective)
            .collect();
        let [plan] = sent.as_slice() else {
            panic!("one invitation for {objective}: {sent:?}")
        };
        let message = messages.catalog.by_hash(plan.hash).unwrap();
        assert!(message.name.ends_with(name), "{}", message.name);
        assert_eq!(message.flat, flat, "{name}");
        plan.hash
    };
    let gymkhana = hash(
        crate::messages::chapters::build03::OBJ01_GYMKHANA,
        OBJ01_INVITATION.rsplit('/').next().unwrap(),
        444,
    );
    let next = hash(
        crate::messages::chapters::build03::OBJ03,
        OBJ03_INVITATION.rsplit('/').next().unwrap(),
        309,
    );
    assert_eq!((gymkhana, next), (1_432_086_447, 20_158_078));
    (story, gymkhana, next)
}

/// Commit the one queued story job for `objective` (the account worker's
/// story path) and publish the committed view to the listener.
fn commit_job(listener: &mut PlayerListener, save: &super::story_session::Save, objective: u64) {
    let request = listener
        .story_pending
        .iter()
        .find(|r| r.action.completed_objective() == Some(objective))
        .unwrap_or_else(|| panic!("no job for {objective}: {:?}", listener.story_pending))
        .clone();
    let committed = save.commit(&request);
    listener.story_pending.clear();
    listener.persistent = Some(committed);
}

/// Tick a delay objective's timer: nothing before `ms` from `start`, then
/// its completion carrying `invitation` for the objective it activates.
fn expire(
    listener: &mut PlayerListener,
    start: u64,
    ms: u64,
    delay: u64,
    activated: u64,
    hash: u32,
) {
    for tick in [start, start + ms / 2, start + ms - 50] {
        listener.advance_objective_timers(tick).unwrap();
        assert!(listener.story_pending.is_empty(), "{delay} early at {tick}");
    }
    listener.advance_objective_timers(start + ms).unwrap();
    let jobs: Vec<_> = listener
        .story_pending
        .iter()
        .map(|r| r.action.clone())
        .collect();
    assert_eq!(
        jobs,
        [Action::CompleteAndInvite {
            objective: delay,
            invitations: vec![crate::net::items::story::Invitation {
                objective: activated,
                hash,
                manager: crate::messages::Manager::Normal,
            }],
        }],
        "{delay}"
    );
}

/// From the Build 02 garage movie (BuildFMV03 completed, `Obj01_Delay`
/// active): nothing before 120 s, then `Obj01_Delay` completes carrying
/// Amy's gymkhana invitation (flat 444), and its commit leaves
/// `Obj01_Gymkhana` active (official: BuildFMV03 3655 s, 444 at 3775 s).
// Spec: STY-B03-001
#[test]
fn the_installed_build03_opening_timer_sends_amy_s_gymkhana_invitation_after_120_s() {
    use crate::messages::chapters::build03::{OBJ01_DELAY, OBJ01_GYMKHANA};
    const BUILD_FMV03: u64 = 2_382_584_366_262_562_478;
    let Some(mut installed) = installed() else {
        return;
    };
    let (story, invitation, _) = build03_story(&mut installed);
    let save = super::story_session::Save::new(
        &story,
        &[Fact::Completed(BUILD_FMV03), Fact::Active(OBJ01_DELAY)],
        &[],
        0,
    );
    let (mut listener, _, _) = crate::net::players::prologue::tests::setup();
    listener.progression = Some(story.clone());
    listener.persistent = Some(save.loaded());
    let start = listener.world_ms;
    expire(
        &mut listener,
        start,
        120_000,
        OBJ01_DELAY,
        OBJ01_GYMKHANA,
        invitation,
    );
    commit_job(&mut listener, &save, OBJ01_DELAY);
    assert_eq!(
        super::story_session::objective_states(
            &story,
            listener.persistent.as_ref().unwrap(),
            &[OBJ01_DELAY, OBJ01_GYMKHANA]
        ),
        [(OBJ01_DELAY, false, true), (OBJ01_GYMKHANA, true, false)]
    );
}

/// Drive one Gymkhana 022 variant on `save` to its reported result with the
/// driver alone at the last checkpoint (first place); return the queued
/// story jobs and the listener holding them.
fn gymkhana_on_save(
    installed: &mut Installed,
    story: &Arc<crate::progression::Content>,
    save: &super::story_session::Save,
    id: &str,
) -> (Harness, DriftRun) {
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(installed, &sprint);
    let scoring = scoring_for(installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    let (h, run, _) = drive_drift_to_report(
        &world,
        Arc::new(content),
        scoring,
        &DriftScores {
            human: 38_802,
            opponents: Vec::new(),
        },
        Some(story.clone()),
        Some(save.loaded()),
    );
    (h, run)
}

/// On the installed story, with `Obj01_Gymkhana` active and Amy's
/// invitation read (its rule's enabling facts): the story gymkhana's first
/// place queues the objective's completion and its commit completes it
/// (activating `Obj03_Delay`); the ordinary gymkhana's first place queues
/// nothing; and the session's result attribution leaves the objective open
/// for a second place in the story gymkhana and for the ordinary one
/// (official: ordinary first place 3884 s left it active, the narrative
/// first place 4058 s completed it).
// Spec: STY-B03-002
#[test]
fn the_installed_build03_gymkhana_objective_completes_only_on_the_story_first_place() {
    use crate::messages::chapters::build03::{OBJ01_GYMKHANA, OBJ03_DELAY};
    let Some(mut installed) = installed() else {
        return;
    };
    let (story, invitation, _) = build03_story(&mut installed);
    let facts = super::story_session::enabling(&story, OBJ01_GYMKHANA);
    assert!(facts.contains(&Fact::Active(OBJ01_GYMKHANA)), "{facts:?}");
    assert!(
        facts
            .iter()
            .any(|f| matches!(f, Fact::MessageRead { hash, .. } if *hash == invitation)),
        "{facts:?}"
    );
    // The result attribution the finish calls (`played_result_objective`),
    // on the installed rule and the save: only the story variant's first
    // place.
    let save = super::story_session::Save::new(&story, &facts, &[], 0);
    let loaded = save.loaded();
    let prepared = installed.prepare(&[STORY, ORDINARY]);
    for (id, position, expected) in [
        (STORY, 1, Some(OBJ01_GYMKHANA)),
        (STORY, 2, None),
        (ORDINARY, 1, None),
    ] {
        let content = prepared
            .contents()
            .find(|c| c.event().game_mode_id == id)
            .unwrap();
        assert_eq!(
            story
                .played_result_objective(
                    content.played(),
                    &content.event().categories,
                    position,
                    &loaded
                )
                .unwrap(),
            expected,
            "{id} position {position}"
        );
    }
    // The ordinary gymkhana driven to its first place leaves it open.
    let (h, run) = gymkhana_on_save(&mut installed, &story, &save, ORDINARY);
    assert_eq!(run.position, Some(1));
    assert!(
        super::story_session::completions(&run.story).is_empty(),
        "{:?}",
        run.story
    );
    drop(h);
    // The story gymkhana's first place completes it.
    let (mut h, run) = gymkhana_on_save(&mut installed, &story, &save, STORY);
    assert_eq!(run.position, Some(1));
    assert_eq!(
        super::story_session::completions(&run.story),
        [OBJ01_GYMKHANA],
        "{:?}",
        run.story
    );
    commit_job(&mut h.listener, &save, OBJ01_GYMKHANA);
    assert_eq!(
        super::story_session::objective_states(
            &story,
            h.listener.persistent.as_ref().unwrap(),
            &[OBJ01_GYMKHANA, OBJ03_DELAY]
        ),
        [(OBJ01_GYMKHANA, false, true), (OBJ03_DELAY, true, false)]
    );
}

/// After the story gymkhana's first place has completed `Obj01_Gymkhana`
/// (its commit activates `Obj03_Delay`): nothing before 10 s, then
/// `Obj03_Delay` completes carrying Amy's invitation to Sprint 037 and
/// Touge 010 (flat 309), and its commit leaves the combined objective
/// active (official: 4057 s, 309 at 4067 s).
// Spec: STY-B03-003
#[test]
fn the_installed_build03_follow_up_timer_sends_the_next_invitation_10_s_after_the_gymkhana() {
    use crate::messages::chapters::build03::{OBJ01_GYMKHANA, OBJ03, OBJ03_DELAY};
    let Some(mut installed) = installed() else {
        return;
    };
    let (story, _, next) = build03_story(&mut installed);
    let facts = super::story_session::enabling(&story, OBJ01_GYMKHANA);
    let save = super::story_session::Save::new(&story, &facts, &[], 0);
    let (mut h, _) = gymkhana_on_save(&mut installed, &story, &save, STORY);
    commit_job(&mut h.listener, &save, OBJ01_GYMKHANA);
    let (mut listener, _, _) = crate::net::players::prologue::tests::setup();
    listener.progression = Some(story.clone());
    listener.persistent = h.listener.persistent.clone();
    let start = listener.world_ms;
    expire(&mut listener, start, 10_000, OBJ03_DELAY, OBJ03, next);
    commit_job(&mut listener, &save, OBJ03_DELAY);
    assert_eq!(
        super::story_session::objective_states(
            &story,
            listener.persistent.as_ref().unwrap(),
            &[OBJ01_GYMKHANA, OBJ03_DELAY, OBJ03]
        ),
        [
            (OBJ01_GYMKHANA, false, true),
            (OBJ03_DELAY, false, true),
            (OBJ03, true, false)
        ]
    );
}

/// The DRAFT feature files these bindings execute.
const GYMKHANA_FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/events/gymkhana.feature"
));
const BUILD03_FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/story/build-03-gymkhana.feature"
));

/// The installed tests return early without a game directory; a scenario
/// binding must fail instead.
fn require_installation() {
    assert!(
        nfs_content::installed_fixture::game_dir().is_some(),
        "requires AFTERHOURS_GAME_DIR"
    );
}

// Executes: EVT-GYM-001
// Spec: EVT-GYM-001
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_evt_gym_001() {
    crate::feature_steps::example(
        GYMKHANA_FEATURE,
        "EVT-GYM-001",
        &[
            "Given the installation holds the story gymkhana of Amy's Build 03 and its ordinary version",
            "When the server prepares the events it offers",
            "Then both gymkhanas are offered with a start prompt as gymkhanas",
            "Then the story version and the ordinary version keep separate event records",
            "Then both file their speed-wall rows under the ordinary gymkhana's event",
        ],
        || {
            require_installation();
            // Both variants are in the installed gymkhana family, selected
            // and prepared without refusal as the gymkhana family, each
            // under its own record (0xe5fa8f82 story, 0xca928f60 ordinary),
            // both walls on 0xca928f60; the story one is Obj01_Gymkhana's.
            crate::event_logic::installed_tests::the_build03_gymkhana_022_variants_prepare_as_the_gymkhana_family_with_their_own_records();
            crate::event_logic::tests::the_build03_gymkhana_family_follows_its_official_creations();
            // Each variant's start prompt: the harness enters its start
            // volume and starts it from the prompt's area logic under its
            // own record, and it runs as a gymkhana to its result.
            the_build03_gymkhana_finishes_first_at_its_last_checkpoint_and_only_the_story_one_completes();
        },
    );
}

// Executes: EVT-GYM-002
// Spec: EVT-GYM-002
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_evt_gym_002() {
    crate::feature_steps::example(
        GYMKHANA_FEATURE,
        "EVT-GYM-002",
        &[
            "Given the driver has started a gymkhana after the drift intro and the countdown",
            "When the driver passes the last of its checkpoints",
            "Then the server ends the gymkhana for the driver and presents its result analysis, awards and outro",
            "Then the driver's score is the banked score plus any chain still running",
            "Then the driver is placed first",
        ],
        || {
            require_installation();
            // The family: the drift intro, then the countdown with the
            // gymkhana score logic, its own result analysis, ended at the
            // last checkpoint and not on its EventTime.
            crate::event_logic::tests::the_build03_gymkhana_family_follows_its_official_creations();
            // Both variants through the drift intro's switch and the
            // countdown, the 43 crossings, the finish, the results, the
            // outro and the credit: bank plus running chain, first place.
            a_build03_gymkhana_finish_scores_the_bank_plus_the_running_chain();
            the_build03_gymkhana_finishes_first_at_its_last_checkpoint_and_only_the_story_one_completes();
        },
    );
}

// Executes: STY-B03-001
// Spec: STY-B03-001
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_b03_001() {
    crate::feature_steps::example(
        BUILD03_FEATURE,
        "STY-B03-001",
        &[
            "Given the driver has watched the Build 02 garage video",
            "When 120 seconds have passed",
            "Then the driver receives Amy's gymkhana invitation",
        ],
        || {
            require_installation();
            // The installed chain BuildFMV03 -> Obj01_Delay (120 s) ->
            // Obj01_Gymkhana, whose activation sends flat 444, and the
            // session runs the delay.
            crate::messages::build03_opening_tests::installed_build03_runs_its_opening_and_follow_up_timers();
            the_installed_build03_opening_timer_sends_amy_s_gymkhana_invitation_after_120_s();
        },
    );
}

// Executes: STY-B03-002
// Spec: STY-B03-002
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_b03_002() {
    crate::feature_steps::example(
        BUILD03_FEATURE,
        "STY-B03-002",
        &[
            "Given the driver has read Amy's gymkhana invitation",
            "When the driver finishes the story gymkhana in first place",
            "Then Amy's gymkhana objective is completed",
            "Then a first place in the ordinary gymkhana or a lower place in the story one leaves it open",
        ],
        || {
            require_installation();
            // The installed rule: the story category only, position 1, while
            // active with the invitation read.
            crate::messages::build03_opening_tests::installed_build03_gymkhana_completes_only_on_the_narrative_first_place();
            the_installed_build03_gymkhana_objective_completes_only_on_the_story_first_place();
        },
    );
}

// Executes: STY-B03-003
// Spec: STY-B03-003
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_b03_003() {
    crate::feature_steps::example(
        BUILD03_FEATURE,
        "STY-B03-003",
        &[
            "Given the driver has completed Amy's gymkhana objective",
            "When 10 seconds have passed",
            "Then the driver receives Amy's invitation to the next two races",
        ],
        || {
            require_installation();
            crate::messages::build03_opening_tests::installed_build03_runs_its_opening_and_follow_up_timers();
            the_installed_build03_follow_up_timer_sends_the_next_invitation_10_s_after_the_gymkhana(
            );
        },
    );
}
