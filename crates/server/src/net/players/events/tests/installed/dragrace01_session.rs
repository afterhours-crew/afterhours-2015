// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! dragrace01, the Travis thread (#409, gap 22), through the session on the
//! INSTALLED story (`story_session`): the installed catalog's objectives,
//! the installed level-gated `ThreadStartDelay`, the installed 120 s
//! `TravisIntroDelay` and the installed context-guarded sender #19. No rule
//! is re-homed.
//!
//! READ, installed (`missionchapters/dragrace01`): CompareInt #7 (A = REP
//! level, B = Int #10 = 10) starts the 1 s Delay #9 that completes
//! `ThreadStartDelay`; its completion activates `TravisIntroDelay`, whose
//! 120 s Delay #8 completes it and activates `TravisIntro`; sender #19
//! (`dragracing_01_pho_advice_3`) sends on And(`TravisIntro` IsActive,
//! Or(Not in a drag-race context, Not bool #5)). Nothing completes
//! `TravisIntro`.
//! OBSERVED, official spike-easy (world time): level calculation 1,581.581 s,
//! `ThreadStartDelay` completion 1,582.541 s, `TravisIntroDelay` activation
//! 1,582.438 s; at 1,702.338 s one row with `TravisIntro`'s activation, the
//! message (flat 431) and `TravisIntroDelay`'s completion.
//! CONSTRUCTED: the save (`story_session::Save`), its REP and stored level.
use super::story_session::{Save, installed_story, objective_states};
use super::*;
use crate::messages::Manager;
use crate::messages::chapters::dragrace01::{THREAD_START_DELAY, TRAVIS_INTRO, TRAVIS_INTRO_DELAY};
use crate::net::items::story::Action;
use nfs_content::progression::conditions::Fact;

/// The installed advice message: its hash, checked by name and flat 431.
fn advice(story: &crate::progression::Content) -> u32 {
    let [plan] = &story.guarded_invitations[..] else {
        panic!("one guarded sender")
    };
    assert_eq!(plan.objective, TRAVIS_INTRO);
    let message = story
        .messages
        .as_ref()
        .unwrap()
        .catalog
        .by_hash(plan.hash)
        .unwrap();
    assert!(
        message.name.ends_with("dragracing_01_pho_advice_3"),
        "{}",
        message.name
    );
    assert_eq!(message.flat, 431);
    plan.hash
}

/// The installed REP level thresholds (prepared `reputation-thresholds.json`).
fn thresholds(installed: &Installed) -> nfs_services::reputation::Thresholds {
    nfs_services::reputation::Thresholds::load(&installed.generated.reputation_thresholds).unwrap()
}

/// The REP level the installed thresholds give a total score of `rep`.
fn level_of(thresholds: &nfs_services::reputation::Thresholds, rep: i32) -> i32 {
    thresholds
        .evaluate(nfs_services::reputation::Scores {
            total: rep,
            build: 0,
            crew: 0,
            outlaw: 0,
            speed: 0,
            style: 0,
        })
        .get(nfs_services::reputation::Field::Level)
}

/// A session listener on `loaded` with the installed story and the garage
/// logic carrying the installed REP thresholds (the session projects the
/// REP level from the score through them), and its participant.
fn session_of(
    story: &Arc<crate::progression::Content>,
    thresholds: &nfs_services::reputation::Thresholds,
    loaded: Arc<crate::persistent::Loaded>,
) -> (PlayerListener, u16) {
    let (mut listener, participant, _) = crate::net::players::prologue::tests::setup();
    listener.progression = Some(story.clone());
    listener.persistent = Some(loaded);
    listener.logic = Some(Arc::new(
        crate::garage_logic::GarageLogic::from_json_with_reputation(
            &crate::garage_logic::tests::presentation_json(),
            Some(thresholds.clone()),
        )
        .unwrap(),
    ));
    (listener, participant)
}

/// [`session_of`] without its participant.
fn session(
    story: &Arc<crate::progression::Content>,
    thresholds: &nfs_services::reputation::Thresholds,
    loaded: Arc<crate::persistent::Loaded>,
) -> PlayerListener {
    session_of(story, thresholds, loaded).0
}

/// Whether `action` completes `objective`.
fn queued_action(action: &Action, objective: u64) -> bool {
    matches!(action,
        Action::Complete { objective: o } | Action::CompleteAndInvite { objective: o, .. }
            if *o == objective)
}

/// The completions of `objective` the session queued.
fn queued(listener: &PlayerListener, objective: u64) -> usize {
    listener
        .story_pending
        .iter()
        .filter(|r| queued_action(&r.action, objective))
        .count()
}

/// The installed `ThreadStartDelay` completes 1 s after the session sees it
/// active at REP level 10, once; at level 9 it never does. The level is
/// projected from the score through the installed thresholds (210,098 REP
/// is the installed level table's tenth row), never read from the stored
/// `RepLevel` cell: each save stores a stale level on the other side of the
/// gate.
#[test]
fn the_installed_thread_start_delay_completes_one_second_after_rep_level_ten() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let thresholds = thresholds(&installed);
    let ten = thresholds.score_for_level(10).unwrap();
    // READ: prepared reputation-thresholds.json, index 9.
    assert_eq!(ten, 210_098);
    assert_eq!(level_of(&thresholds, ten - 1), 9);
    assert_eq!(level_of(&thresholds, ten), 10);
    assert_eq!(
        story
            .level_gated_delays
            .iter()
            .map(|g| (g.objective, g.level, g.duration))
            .collect::<Vec<_>>(),
        // eddie01's `ThreadStartDelay` (CompareInt #54, B = Int #111 = 20)
        // is read beside it (proposal mro-account-threads-in-the-narrative-
        // windows section 2), ordered by objective.
        [
            (
                crate::messages::chapters::eddie01::THREAD_START_DELAY,
                20,
                std::time::Duration::from_secs(1)
            ),
            (THREAD_START_DELAY, 10, std::time::Duration::from_secs(1))
        ]
    );
    // (score, stale stored level, completions): the score decides.
    for (rep, stored, expected) in [(ten - 1, 10, 0), (ten, 9, 1)] {
        let level = level_of(&thresholds, rep);
        let save = Save::new(&story, &[Fact::Active(THREAD_START_DELAY)], &[], rep);
        save.set_rep_level(rep, stored);
        let loaded = save.loaded();
        assert_eq!(
            objective_states(&story, &loaded, &[THREAD_START_DELAY, TRAVIS_INTRO_DELAY]),
            [
                (THREAD_START_DELAY, true, false),
                (TRAVIS_INTRO_DELAY, false, false)
            ]
        );
        let mut listener = session(&story, &thresholds, loaded);
        let start = listener.world_ms;
        for tick in [start, start + 500, start + 950] {
            listener.advance_objective_timers(tick).unwrap();
            assert_eq!(queued(&listener, THREAD_START_DELAY), 0, "early at {tick}");
        }
        for tick in [start + 1_000, start + 1_050, start + 60_000] {
            listener.advance_objective_timers(tick).unwrap();
            assert_eq!(
                queued(&listener, THREAD_START_DELAY),
                expected,
                "level {level} at {tick}"
            );
        }
        if expected == 1 {
            // Its commit activates `TravisIntroDelay`.
            let request = listener
                .story_pending
                .iter()
                .find(|r| queued_action(&r.action, THREAD_START_DELAY))
                .unwrap();
            let committed = save.commit(request);
            assert_eq!(
                objective_states(
                    &story,
                    &committed,
                    &[THREAD_START_DELAY, TRAVIS_INTRO_DELAY]
                ),
                [
                    (THREAD_START_DELAY, false, true),
                    (TRAVIS_INTRO_DELAY, true, false)
                ]
            );
        }
    }
}

/// The installed `TravisIntroDelay` completes 120 s after the session sees
/// it active, and its expiry carries `dragracing_01_pho_advice_3` (flat
/// 431, normal manager) for `TravisIntro`, which its completion activates:
/// one job, as the official row holds the activation, the message and the
/// completion together. The commit leaves `TravisIntro` active, not
/// completed, with the message stored, and the session sends nothing more.
#[test]
fn the_installed_travis_intro_delay_expiry_carries_the_advice_and_leaves_travis_intro_active() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let hash = advice(&story);
    let thresholds = thresholds(&installed);
    let save = Save::new(&story, &[Fact::Active(TRAVIS_INTRO_DELAY)], &[], 0);
    let mut listener = session(&story, &thresholds, save.loaded());
    let start = listener.world_ms;
    for tick in [start, start + 60_000, start + 119_950] {
        listener.advance_objective_timers(tick).unwrap();
        assert_eq!(queued(&listener, TRAVIS_INTRO_DELAY), 0, "early at {tick}");
    }
    listener.advance_objective_timers(start + 120_000).unwrap();
    let expiry: Vec<_> = listener
        .story_pending
        .iter()
        .filter(|r| queued_action(&r.action, TRAVIS_INTRO_DELAY))
        .collect();
    assert_eq!(expiry.len(), 1);
    assert_eq!(
        expiry[0].action,
        Action::CompleteAndInvite {
            objective: TRAVIS_INTRO_DELAY,
            invitations: vec![crate::net::items::story::Invitation {
                objective: TRAVIS_INTRO,
                hash,
                manager: Manager::Normal,
            }],
        }
    );
    let committed = save.commit(expiry[0]);
    assert_eq!(
        objective_states(&story, &committed, &[TRAVIS_INTRO_DELAY, TRAVIS_INTRO]),
        [
            (TRAVIS_INTRO_DELAY, false, true),
            (TRAVIS_INTRO, true, false)
        ]
    );
    let stored = nfs_services::messages::rows(committed.tables(), Manager::Normal.table())
        .unwrap()
        .into_iter()
        .filter(|r| r.hash == hash)
        .count();
    assert_eq!(stored, 1);
    let mut listener = session(&story, &thresholds, committed);
    for tick in [start, start + 1_000, start + 600_000] {
        listener.advance_objective_timers(tick).unwrap();
        listener.advance_active_invitations(tick).unwrap();
    }
    assert!(
        !listener.story_pending.iter().any(|r| match &r.action {
            Action::Message { hash: h, .. } => *h == hash,
            Action::CompleteAndInvite { invitations, .. } =>
                invitations.iter().any(|i| i.hash == hash),
            _ => false,
        }),
        "{:?}",
        listener.story_pending
    );
}

/// A save restored with `TravisIntro` active and the advice not stored (the
/// expiry's job not committed with it): the session sends the advice once,
/// on its first evaluation, outside any event; with the advice stored it
/// sends nothing.
#[test]
fn an_active_travis_intro_without_the_advice_stored_sends_it_once() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let hash = advice(&story);
    let thresholds = thresholds(&installed);
    for (stored, expected) in [(vec![], 1), (vec![hash], 0)] {
        let save = Save::new(&story, &[Fact::Active(TRAVIS_INTRO)], &stored, 0);
        let mut listener = session(&story, &thresholds, save.loaded());
        let start = listener.world_ms;
        for tick in [start, start + 50, start + 10_000] {
            listener.advance_active_invitations(tick).unwrap();
        }
        let sent: Vec<_> = listener
            .story_pending
            .iter()
            .filter(|r| {
                r.action
                    == Action::Message {
                        hash,
                        manager: Manager::Normal,
                    }
            })
            .collect();
        assert_eq!(sent.len(), expected, "stored {stored:?}");
    }
}

/// The guard's input, probed on ordinary events (lesson (l)): a
/// participant inside an ordinary drag race is held by a mode with the
/// sender's category (the server then sends nothing: the other branch is
/// not built); inside an ordinary time trial, the official branch
/// (spike-easy 1,702.338 s, inside `time_trial_032`), it is not.
/// Not proven here: the session's send while held. The harness participant
/// is not an entered participant, so no invitation is evaluated for it.
#[test]
fn an_ordinary_drag_race_holds_the_advice_category_and_a_time_trial_does_not() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    advice(&story);
    let categories = story.guarded_invitations[0].categories.clone();
    for (mode, expected) in [
        (event_logic::request::DRAG_MODE, 0),
        (event_logic::request::TIME_TRIAL_MODE, 1),
    ] {
        // The world's human chassis comes from an event with opponents: a
        // sprint is prepared beside the event under test.
        let id = installed.family(mode).first().unwrap().clone();
        let sprint = installed
            .family(event_logic::request::SPRINT_MODE)
            .first()
            .unwrap()
            .clone();
        let prepared = installed.prepare(&[id.as_str(), sprint.as_str()]);
        assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
        let world = world(&mut installed, &prepared);
        let content = prepared
            .contents()
            .find(|c| c.event().game_mode_id == id)
            .unwrap()
            .clone();
        let (h, _, _, _, _) = drive_to_intro_end(&world, Arc::new(content));
        // The ordinary event carries the sender's category exactly when it
        // is a drag race (the probe of the guard's input).
        assert_eq!(
            h.listener.event_state.matches_held_mode(
                h.participant,
                h.listener.events.as_deref(),
                &categories,
                false,
            ),
            Some(expected == 0),
            "{id}"
        );
    }
}

/// The start's attach chain (`progression::story_timers`, which `cli.rs`
/// calls and `installed_story` builds with) links dragrace01's installed
/// level-gated delay and its guarded advice sender: each equals the list
/// read again from the installation on its own, and neither is empty, so
/// dropping either link of `StoryTimers::attach` fails here.
#[test]
fn the_start_attach_links_the_level_gated_delay_and_the_guarded_advice() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let (level_gated, guarded) =
        crate::progression::story_timers::level_gated_and_guarded(&mut installed.index);
    let (level_gated, guarded) = (level_gated.unwrap(), guarded.unwrap());
    // dragrace01's and eddie01's `ThreadStartDelay`.
    assert_eq!(level_gated.len(), 2);
    assert_eq!(guarded.len(), 1);
    assert_eq!(story.level_gated_delays, level_gated);
    assert_eq!(story.guarded_invitations, guarded);
}

/// REP level 10 reached in a confirmed event result's commit (the official
/// case: spike-easy, world time, the level call s5 m0 on
/// `replevelcalculationlogic` carrying 10 in its first 32 bits at
/// 1,581.581 s, right after the race-end rows at 1,581.509 s;
/// `ThreadStartDelay`'s completion s253 m2 on the progression object at
/// 1,582.541 s, 0.960 s later; the advice row at 1,702.338 s). The commit
/// is announced on the outro's end tick and bound to the result's origin
/// (`confirm_result`, as `story_committed` does for an accepted event
/// result). `ThreadStartDelay`'s completion is announced 1 s after that
/// commit's tick less one world tick (the result's origin), and
/// `TravisIntroDelay`'s expiry, carrying the advice, 120 s after the
/// completion's announcement.
#[test]
fn rep_level_ten_in_a_result_commit_completes_the_thread_start_in_one_second_and_the_advice_follows_120_s_later()
 {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let hash = advice(&story);
    let thresholds = thresholds(&installed);
    let ten = thresholds.score_for_level(10).unwrap();
    let tick_ms = crate::net::players::traffic::WORLD_TICK_MS;
    let save = Save::new(&story, &[Fact::Active(THREAD_START_DELAY)], &[], ten - 1);
    let (mut listener, participant) = session_of(&story, &thresholds, save.loaded());
    let start = listener.world_ms;
    // Level 9 while the event runs: nothing.
    let end = start + 2_000;
    for tick in (start..=end).step_by(tick_ms as usize) {
        listener.world_ms = tick;
        listener.advance_objective_timers(tick).unwrap();
        assert_eq!(
            queued(&listener, THREAD_START_DELAY),
            0,
            "level 9 at {tick}"
        );
    }
    // The result's commit credits level 10 and is announced on `end`.
    save.set_rep_level(ten, 10);
    let credited = save.loaded();
    let generation = credited.generation();
    listener.story_commit_ms = Some((generation, end));
    listener.persistent = Some(credited);
    listener
        .objective_timers
        .get_mut(&participant)
        .expect("the participant's timers ran before the result")
        .confirm_result(generation, PlayerListener::result_delay_origin(end));
    let mut handed = None;
    let mut announced = None;
    let mut tick = end;
    while announced.is_none() {
        tick += tick_ms;
        assert!(tick <= end + 5_000, "no completion announced");
        listener.world_ms = tick;
        listener.advance_objective_timers(tick).unwrap();
        if handed.is_none()
            && let Some(job) = listener
                .story_pending
                .iter()
                .find(|r| queued_action(&r.action, THREAD_START_DELAY))
        {
            handed = Some(job.clone());
        }
        if let Some(job) = &handed
            && !listener.story_announcement_held(job)
        {
            announced = Some(tick);
        }
    }
    let completion_ms = announced.unwrap();
    // Exactly one world tick before the commit's tick + 1 s: the timer is
    // armed at the result's origin (`confirm_result`, `timers.rs`
    // `advance_from`'s first arm), not at the commit's tick (T + 1,000).
    assert_eq!(
        completion_ms - end,
        1_000 - tick_ms,
        "completion {} ms after the level credit",
        completion_ms - end
    );
    // The worker commits the completion; the connection announces it on
    // `completion_ms` (`story_committed`: `story_commit_ms`, `persistent`).
    let job = handed.unwrap();
    listener
        .story_pending
        .retain(|r| !queued_action(&r.action, THREAD_START_DELAY));
    let committed = save.commit(&job);
    assert_eq!(
        objective_states(
            &story,
            &committed,
            &[THREAD_START_DELAY, TRAVIS_INTRO_DELAY]
        ),
        [
            (THREAD_START_DELAY, false, true),
            (TRAVIS_INTRO_DELAY, true, false)
        ]
    );
    listener.story_commit_ms = Some((committed.generation(), completion_ms));
    listener.persistent = Some(committed);
    let mut expiry = None;
    let mut tick = completion_ms;
    while expiry.is_none() {
        tick += tick_ms;
        assert!(tick <= completion_ms + 125_000, "no advice");
        listener.world_ms = tick;
        listener.advance_objective_timers(tick).unwrap();
        if let Some(job) = listener
            .story_pending
            .iter()
            .find(|r| queued_action(&r.action, TRAVIS_INTRO_DELAY))
        {
            expiry = Some((tick, job.action.clone()));
        }
    }
    let (advice_ms, action) = expiry.unwrap();
    assert!(
        (advice_ms - completion_ms).abs_diff(120_000) <= tick_ms,
        "advice {} ms after the completion",
        advice_ms - completion_ms
    );
    assert_eq!(
        action,
        Action::CompleteAndInvite {
            objective: TRAVIS_INTRO_DELAY,
            invitations: vec![crate::net::items::story::Invitation {
                objective: TRAVIS_INTRO,
                hash,
                manager: Manager::Normal,
            }],
        }
    );
}

/// The hold (proposal "Not built": the sender's other branch is not built):
/// a session participant held inside an ordinary drag race, a mode with the
/// sender's `dragrace` category, with `TravisIntro` active and the advice not
/// stored, is sent nothing while held; the first evaluation after the race
/// releases it sends the advice once. The held entry is the drag harness's
/// (`drive_to_intro_end`, as in the probe above), moved onto the session's
/// entered participant (`prologue::tests::setup`), so the session's own
/// evaluation (`advance_active_invitations`) runs against it.
#[test]
fn an_active_travis_intro_is_held_inside_a_drag_race_and_sent_after_its_release() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let hash = advice(&story);
    let thresholds = thresholds(&installed);
    let drag = installed
        .family(event_logic::request::DRAG_MODE)
        .first()
        .unwrap()
        .clone();
    let sprint = installed
        .family(event_logic::request::SPRINT_MODE)
        .first()
        .unwrap()
        .clone();
    let prepared = installed.prepare(&[drag.as_str(), sprint.as_str()]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let world = world(&mut installed, &prepared);
    let content = prepared
        .contents()
        .find(|c| c.event().game_mode_id == drag)
        .unwrap()
        .clone();
    let (mut h, _, _, _, _) = drive_to_intro_end(&world, Arc::new(content));
    let entry = h
        .listener
        .event_state
        .entries
        .remove(&h.participant)
        .expect("the drag race's entry");
    let save = Save::new(&story, &[Fact::Active(TRAVIS_INTRO)], &[], 0);
    let (mut listener, participant) = session_of(&story, &thresholds, save.loaded());
    listener.events = h.listener.events.clone();
    listener.event_state.entries.insert(participant, entry);
    let categories = story.guarded_invitations[0].categories.clone();
    assert_eq!(
        listener.event_state.matches_held_mode(
            participant,
            listener.events.as_deref(),
            &categories,
            false,
        ),
        Some(true),
        "the session participant is held by the drag race"
    );
    let sent = |listener: &PlayerListener| {
        listener
            .story_pending
            .iter()
            .filter(|r| {
                r.action
                    == Action::Message {
                        hash,
                        manager: Manager::Normal,
                    }
            })
            .count()
    };
    let start = listener.world_ms;
    for tick in [start, start + 50, start + 10_000] {
        listener.advance_active_invitations(tick).unwrap();
        assert_eq!(sent(&listener), 0, "held at {tick}");
    }
    // The race releases the participant: its entry no longer holds a race.
    listener
        .event_state
        .entries
        .get_mut(&participant)
        .unwrap()
        .race = None;
    listener.advance_active_invitations(start + 10_050).unwrap();
    assert_eq!(
        sent(&listener),
        1,
        "sent on the first evaluation after the release"
    );
    for tick in [start + 10_100, start + 60_000] {
        listener.advance_active_invitations(tick).unwrap();
    }
    assert_eq!(sent(&listener), 1, "sent once");
}

/// The announcement of `TravisIntroDelay`'s expiry job accepts its advice
/// (`story_committed` -> `invited_completion_calls`, which refused the job
/// with `Shape` while only direct and conditional senders were accepted;
/// RAN, lane travcases run1: every story case reaching the 120 s expiry at
/// REP level 10 stopped there). The guarded sender's hash is the job's one
/// message only when the completed delay directly activates its objective
/// and the manager is the sender's.
#[test]
fn the_travis_intro_delay_expiry_job_announces_the_guarded_advice() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let hash = advice(&story);
    assert_eq!(
        story.expiry_invitation_hashes(TRAVIS_INTRO_DELAY, TRAVIS_INTRO, Manager::Normal, hash),
        Some(vec![hash])
    );
    for (predecessor, manager) in [
        (THREAD_START_DELAY, Manager::Normal),
        (TRAVIS_INTRO_DELAY, Manager::Underground),
    ] {
        assert_eq!(
            story.expiry_invitation_hashes(predecessor, TRAVIS_INTRO, manager, hash),
            None,
            "{predecessor} {manager:?}"
        );
    }
}
