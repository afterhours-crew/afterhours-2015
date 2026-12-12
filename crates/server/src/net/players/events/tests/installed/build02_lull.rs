// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! build02's REP lull after the first race (DRAFT feature
//! `specs/story/build-02-already-powerful-car.feature`, #409) through the
//! session on the INSTALLED story (`story_session`) and the test world
//! clock: `Rep lull Delay` (10 s), `Rep lull` (`repmintimelull`: total REP
//! strictly above the REP at activation plus 25,000 once 180 s have
//! passed, or 1,200 s), `Obj02 Delay` (10 s) and the invitation
//! `build_02_obj02_pho_invite_01` (flat 396) that `Obj02 Time Trial +
//! target speed`'s activation sends.
//!
//! OBSERVED, official `Career - Amy - Medium` (telemetry seconds): the Time
//! Attack objective at 1717 s, `Rep lull Delay` at 1727 s, `Rep lull` at
//! 2664 s, `Obj02 Delay` at 2674 s; flat 396 added at flow 21 row 17269
//! (2674.249 s) and read at row 17523. CONSTRUCTED: the save
//! (`story_session::Save`), its REP and the moments the REP changes.
use super::story_session::{Save, installed_story, objective_states};
use super::*;
use crate::messages::Manager;
use crate::messages::chapters::build02::{OBJ02_DELAY, OBJ02_TIME_TRIAL, REP_LULL, REP_LULL_DELAY};
use crate::net::items::story::{Action, Invitation};
use nfs_content::progression::conditions::Fact;
use std::time::Duration;

/// The total REP the official Challenger story case ends with (r37 run2:
/// 189,371 + 19,000), the lull's starting REP here.
const START_REP: i32 = 208_371;

/// The installed invitation `Obj02 Time Trial + target speed`'s activation
/// sends: its hash, checked by name and flat 396.
fn invitation(story: &crate::progression::Content) -> u32 {
    let messages = story.messages.as_ref().unwrap();
    let sent: Vec<_> = messages
        .active
        .iter()
        .filter(|p| p.objective == OBJ02_TIME_TRIAL)
        .collect();
    let [plan] = sent.as_slice() else {
        panic!("one invitation for Obj02 Time Trial: {sent:?}")
    };
    let message = messages.catalog.by_hash(plan.hash).unwrap();
    assert!(
        message.name.ends_with("build_02_obj02_pho_invite_01"),
        "{}",
        message.name
    );
    assert_eq!(message.flat, 396);
    plan.hash
}

fn jobs(listener: &PlayerListener, objective: u64) -> Vec<Action> {
    listener
        .story_pending
        .iter()
        .filter(|r| r.action.completed_objective() == Some(objective))
        .map(|r| r.action.clone())
        .collect()
}

fn commit(listener: &mut PlayerListener, save: &Save, objective: u64) {
    let request = listener
        .story_pending
        .iter()
        .find(|r| r.action.completed_objective() == Some(objective))
        .unwrap()
        .clone();
    let committed = save.commit(&request);
    listener.story_pending.clear();
    listener.persistent = Some(committed);
}

/// The installed lists the start reads: the two 10 s timers, the lull at
/// 25,000 / 180 s / 1,200 s and the invitation on the trial objective.
// Spec: STY-B02-004
// Spec: STY-B02-006
#[test]
fn the_installed_build02_rep_lull_its_timers_and_invitation_396_are_read() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    for objective in [REP_LULL_DELAY, OBJ02_DELAY] {
        assert!(
            story
                .objective_delays
                .iter()
                .any(|d| (d.objective, d.duration) == (objective, Duration::from_secs(10))),
            "{objective}"
        );
    }
    assert_eq!(
        story
            .rep_lulls
            .iter()
            .map(|l| (l.objective, l.margin, l.minimum, l.timeout))
            .collect::<Vec<_>>(),
        [(
            REP_LULL,
            25_000,
            Duration::from_secs(180),
            Duration::from_secs(1200)
        )]
    );
    invitation(&story);
}

/// When the REP rises (milliseconds after the lull armed) and by how much.
#[derive(Clone, Copy, Debug)]
struct Case {
    rise: Option<(u64, i32)>,
    /// When the lull completes, after it armed.
    completes: u64,
}

/// From `Rep lull Delay` active (the race's completion activated it): its
/// 10 s expiry; `Rep lull` caches the REP and completes as `case` says, not
/// one tick earlier; `Obj02 Delay` then expires 10 s later carrying
/// invitation 396 for `Obj02 Time Trial + target speed`, stored in the save.
fn run(case: Case) {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let hash = invitation(&story);
    let save = Save::new(&story, &[Fact::Active(REP_LULL_DELAY)], &[], START_REP);
    save.set_rep_level(START_REP, 0);
    let (mut listener, _, _) = crate::net::players::prologue::tests::setup();
    listener.progression = Some(story.clone());
    listener.persistent = Some(save.loaded());
    let start = listener.world_ms;
    for tick in [start, start + 9_950] {
        listener.advance_objective_timers(tick).unwrap();
        assert!(
            jobs(&listener, REP_LULL_DELAY).is_empty(),
            "early at {tick}"
        );
    }
    listener.advance_objective_timers(start + 10_000).unwrap();
    assert_eq!(
        jobs(&listener, REP_LULL_DELAY),
        [Action::Complete {
            objective: REP_LULL_DELAY
        }]
    );
    commit(&mut listener, &save, REP_LULL_DELAY);
    // The lull arms (and caches the REP) on this tick.
    let armed = start + 10_050;
    let mut ticks: Vec<u64> = (0..case.completes).step_by(5_000).collect();
    ticks.extend([case.completes.saturating_sub(50), 179_950, 180_000]);
    if let Some((at, _)) = case.rise {
        ticks.extend([at.saturating_sub(50), at]);
    }
    ticks.retain(|&t| t < case.completes);
    ticks.sort_unstable();
    ticks.dedup();
    let mut risen = false;
    for offset in ticks {
        if let Some((at, by)) = case.rise
            && !risen
            && offset >= at
        {
            save.set_rep_level(START_REP + by, 0);
            listener.persistent = Some(save.loaded());
            risen = true;
        }
        listener.advance_objective_timers(armed + offset).unwrap();
        assert!(
            jobs(&listener, REP_LULL).is_empty(),
            "{case:?}: early at {offset} ms"
        );
    }
    if let Some((at, by)) = case.rise
        && !risen
    {
        assert_eq!(at, case.completes);
        save.set_rep_level(START_REP + by, 0);
        listener.persistent = Some(save.loaded());
    }
    listener
        .advance_objective_timers(armed + case.completes)
        .unwrap();
    assert_eq!(
        jobs(&listener, REP_LULL),
        [Action::Complete {
            objective: REP_LULL
        }],
        "{case:?}"
    );
    // Queued once: a later tick before the commit queues nothing more.
    listener
        .advance_objective_timers(armed + case.completes + 50)
        .unwrap();
    assert_eq!(jobs(&listener, REP_LULL).len(), 1, "{case:?}");
    commit(&mut listener, &save, REP_LULL);
    let t = armed + case.completes + 100;
    for tick in [t, t + 9_950] {
        listener.advance_objective_timers(tick).unwrap();
        assert!(jobs(&listener, OBJ02_DELAY).is_empty(), "early at {tick}");
    }
    listener.advance_objective_timers(t + 10_000).unwrap();
    assert_eq!(
        jobs(&listener, OBJ02_DELAY),
        [Action::CompleteAndInvite {
            objective: OBJ02_DELAY,
            invitations: vec![Invitation {
                objective: OBJ02_TIME_TRIAL,
                hash,
                manager: Manager::Normal,
            }],
        }]
    );
    commit(&mut listener, &save, OBJ02_DELAY);
    let committed = listener.persistent.clone().unwrap();
    assert_eq!(
        objective_states(
            &story,
            &committed,
            &[REP_LULL_DELAY, REP_LULL, OBJ02_DELAY, OBJ02_TIME_TRIAL]
        ),
        [
            (REP_LULL_DELAY, false, true),
            (REP_LULL, false, true),
            (OBJ02_DELAY, false, true),
            (OBJ02_TIME_TRIAL, true, false)
        ]
    );
    let stored = nfs_services::messages::rows(committed.tables(), Manager::Normal.table())
        .unwrap()
        .into_iter()
        .filter(|row| row.hash == hash)
        .count();
    assert_eq!(stored, 1, "{case:?}");
    // Nothing more is queued: the lull and the delays are complete.
    listener.advance_objective_timers(t + 2_000_000).unwrap();
    assert!(listener.story_pending.is_empty(), "{case:?}");
}

/// Exactly 25,000 more REP never completes the lull early (`A>B`, not
/// `A>=B`): only the 1,200 s timeout does.
// Spec: STY-B02-004
// Spec: STY-B02-005
// Spec: STY-B02-006
#[test]
fn exactly_25000_more_rep_waits_for_the_1200_s_timeout() {
    run(Case {
        rise: Some((30_000, 25_000)),
        completes: 1_200_000,
    });
}

/// 25,001 more REP before 180 s completes the lull at 180 s, not earlier.
// Spec: STY-B02-004
// Spec: STY-B02-006
#[test]
fn more_than_25000_rep_before_180_s_completes_the_lull_at_180_s() {
    run(Case {
        rise: Some((30_000, 25_001)),
        completes: 180_000,
    });
}

/// 25,001 more REP after 180 s completes the lull on that tick.
// Spec: STY-B02-004
// Spec: STY-B02-006
#[test]
fn more_than_25000_rep_after_180_s_completes_the_lull_at_once() {
    run(Case {
        rise: Some((400_000, 25_001)),
        completes: 400_000,
    });
}

/// No further REP: the lull completes at its 1,200 s timeout, not before.
// Spec: STY-B02-005
// Spec: STY-B02-006
#[test]
fn no_further_rep_completes_the_lull_at_1200_s() {
    run(Case {
        rise: None,
        completes: 1_200_000,
    });
}

/// A session that joins with `Rep lull` already active notes the REP then
/// and counts its 180 s from then: REP earned in the previous session does
/// not count (official Amy Medium: the activation REP 1,725,772 was
/// crossed by 25,000 at 2466.742 s, yet the lull completed at 2664 s, the
/// first crossing from the last lobby's starting REP 1,750,035). Keeping
/// the first session's REP would complete it here at 180 s; the resampled
/// REP needs 25,001 more than the REP at the join.
// Spec: STY-B02-007
// Spec: STY-B02-004
#[test]
fn a_rep_lull_active_at_a_new_session_notes_the_rep_again_and_restarts_its_minimum() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let save = Save::new(&story, &[Fact::Active(REP_LULL)], &[], START_REP);
    save.set_rep_level(START_REP, 0);
    // The first session arms the lull at START_REP and earns 20,000.
    let (mut first, _, _) = crate::net::players::prologue::tests::setup();
    first.progression = Some(story.clone());
    first.persistent = Some(save.loaded());
    let start = first.world_ms;
    first.advance_objective_timers(start).unwrap();
    save.set_rep_level(START_REP + 20_000, 0);
    first.persistent = Some(save.loaded());
    first.advance_objective_timers(start + 100_000).unwrap();
    assert!(jobs(&first, REP_LULL).is_empty());
    // The next session joins with the lull active at START_REP + 20,000.
    let (mut next, _, _) = crate::net::players::prologue::tests::setup();
    next.progression = Some(story.clone());
    next.persistent = Some(save.loaded());
    let join = next.world_ms;
    next.advance_objective_timers(join).unwrap();
    // 30,000 above the first session's REP, 10,000 above the join's.
    save.set_rep_level(START_REP + 30_000, 0);
    next.persistent = Some(save.loaded());
    for offset in [50, 179_950, 180_000, 600_000, 1_199_950] {
        next.advance_objective_timers(join + offset).unwrap();
        assert!(jobs(&next, REP_LULL).is_empty(), "early at {offset} ms");
    }
    // 25,001 above the join's REP completes it on that tick.
    save.set_rep_level(START_REP + 20_000 + 25_001, 0);
    next.persistent = Some(save.loaded());
    next.advance_objective_timers(join + 1_199_960).unwrap();
    assert_eq!(
        jobs(&next, REP_LULL),
        [Action::Complete {
            objective: REP_LULL
        }]
    );
    // The story case's static message expectation names this hash.
    println!("build02 Obj02 invitation hash {}", invitation(&story));
}

use super::build02_session::{FEATURE, require_installation};
use super::story_session::enabling;
use crate::messages::chapters::build02::{
    OBJ01B_RACE, OBJ03_DELAY, OBJ03_INVITATION, OBJ03_TIME_TRIAL,
};
use crate::net::items::story::Request;

/// One story request for `objective`, committed as a session's result
/// report or timer would queue it.
fn completion(story: &Arc<crate::progression::Content>, objective: u64) -> Request {
    Request {
        participant: 1,
        player_index: 0,
        progression: story.clone(),
        action: Action::Complete { objective },
    }
}

/// The first Build 02 race (`Obj01b Circuit Race`): the installed result
/// rule passes the first and second places only, and its completion's
/// commit activates `Rep lull Delay` (the Given of STY-B02-004).
fn the_first_race_in_the_top_two_activates_the_rep_lull_delay() {
    let mut installed = installed().expect("requires the installed story");
    let story = installed_story(&mut installed);
    let rule = story
        .objective_results
        .iter()
        .find(|r| r.objective == OBJ01B_RACE)
        .expect("an installed result rule for the first Build 02 race");
    let filter = rule.requirement.as_ref().expect("a position filter");
    assert!(filter.accepts(1) && filter.accepts(2), "{filter:?}");
    assert!(!filter.accepts(3) && !filter.accepts(0), "{filter:?}");
    let save = Save::new(&story, &enabling(&story, OBJ01B_RACE), &[], START_REP);
    let loaded = save.commit(&completion(&story, OBJ01B_RACE));
    assert_eq!(
        objective_states(&story, &loaded, &[OBJ01B_RACE, REP_LULL_DELAY, REP_LULL]),
        [
            (OBJ01B_RACE, false, true),
            (REP_LULL_DELAY, true, false),
            (REP_LULL, false, false)
        ]
    );
}

/// A session joining with `Rep lull` active after an earlier session ran it
/// for 100 s counts both of its timers from the join: 25,001 more REP than
/// the join's REP, earned at once, completes it 180 s after the join and
/// not one tick earlier (the earlier session's 100 s do not count); with no
/// more REP it completes 1,200 s after the join, not before.
fn a_rep_lull_active_at_a_new_session_counts_its_timers_from_the_join() {
    let mut installed = installed().expect("requires the installed story");
    let story = installed_story(&mut installed);
    for rise in [Some(25_001), None] {
        let save = Save::new(&story, &[Fact::Active(REP_LULL)], &[], START_REP);
        save.set_rep_level(START_REP, 0);
        let (mut first, _, _) = crate::net::players::prologue::tests::setup();
        first.progression = Some(story.clone());
        first.persistent = Some(save.loaded());
        let start = first.world_ms;
        first.advance_objective_timers(start).unwrap();
        first.advance_objective_timers(start + 100_000).unwrap();
        assert!(jobs(&first, REP_LULL).is_empty());
        let (mut next, _, _) = crate::net::players::prologue::tests::setup();
        next.progression = Some(story.clone());
        next.persistent = Some(save.loaded());
        let join = next.world_ms;
        next.advance_objective_timers(join).unwrap();
        if let Some(by) = rise {
            save.set_rep_level(START_REP + by, 0);
            next.persistent = Some(save.loaded());
        }
        let due = if rise.is_some() { 180_000 } else { 1_200_000 };
        for offset in [50, 80_000, 80_050, 179_950, due - 50] {
            next.advance_objective_timers(join + offset).unwrap();
            assert!(
                jobs(&next, REP_LULL).is_empty(),
                "{rise:?}: early at {offset} ms"
            );
        }
        next.advance_objective_timers(join + due).unwrap();
        assert_eq!(
            jobs(&next, REP_LULL),
            [Action::Complete {
                objective: REP_LULL
            }],
            "{rise:?}"
        );
    }
}

/// The installed invitation `Obj03 Time Trial`'s activation sends: its hash,
/// checked by name and flat 907 (official flow 21 row 28505).
fn obj03_invitation(story: &crate::progression::Content) -> u32 {
    let messages = story.messages.as_ref().unwrap();
    let sent: Vec<_> = messages
        .active
        .iter()
        .filter(|p| p.objective == OBJ03_TIME_TRIAL)
        .collect();
    let [plan] = sent.as_slice() else {
        panic!("one invitation for Obj03 Time Trial: {sent:?}")
    };
    let message = messages.catalog.by_hash(plan.hash).unwrap();
    assert_eq!(message.name, OBJ03_INVITATION);
    assert_eq!(message.flat, 907);
    plan.hash
}

/// From the completed Build 02 time trial (`Obj02 Time Trial + target
/// speed`): its commit activates `Obj03 Delay` (10 s); the delay expires
/// 10 s later, not earlier, queued once, carrying invitation 907 for `Obj03
/// Time Trial`, which its commit activates and stores once in the normal
/// phone manager; the driver's read of it is saved on that one row (DRAFT
/// STY-B02-010; installed build02 #144/#133, official flow 21 rows 28505 and
/// 29599).
// Spec: STY-B02-010
#[test]
fn ten_seconds_after_the_build02_time_trial_the_obj03_invitation_907_is_sent_and_saved() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let hash = obj03_invitation(&story);
    assert!(
        story
            .objective_delays
            .iter()
            .any(|d| (d.objective, d.duration) == (OBJ03_DELAY, Duration::from_secs(10)))
    );
    let save = Save::new(&story, &enabling(&story, OBJ02_TIME_TRIAL), &[], START_REP);
    let loaded = save.commit(&completion(&story, OBJ02_TIME_TRIAL));
    assert_eq!(
        objective_states(
            &story,
            &loaded,
            &[OBJ02_TIME_TRIAL, OBJ03_DELAY, OBJ03_TIME_TRIAL]
        ),
        [
            (OBJ02_TIME_TRIAL, false, true),
            (OBJ03_DELAY, true, false),
            (OBJ03_TIME_TRIAL, false, false)
        ]
    );
    let (mut listener, _, _) = crate::net::players::prologue::tests::setup();
    listener.progression = Some(story.clone());
    listener.persistent = Some(loaded);
    let t = listener.world_ms;
    for tick in [t, t + 5_000, t + 9_950] {
        listener.advance_objective_timers(tick).unwrap();
        assert!(listener.story_pending.is_empty(), "early at {tick}");
    }
    listener.advance_objective_timers(t + 10_000).unwrap();
    let expected = [Action::CompleteAndInvite {
        objective: OBJ03_DELAY,
        invitations: vec![Invitation {
            objective: OBJ03_TIME_TRIAL,
            hash,
            manager: Manager::Normal,
        }],
    }];
    assert_eq!(jobs(&listener, OBJ03_DELAY), expected);
    // Queued once: a later tick before the commit queues nothing more.
    listener.advance_objective_timers(t + 10_050).unwrap();
    assert_eq!(jobs(&listener, OBJ03_DELAY), expected);
    assert_eq!(listener.story_pending.len(), 1);
    commit(&mut listener, &save, OBJ03_DELAY);
    let committed = listener.persistent.clone().unwrap();
    assert_eq!(
        objective_states(&story, &committed, &[OBJ03_DELAY, OBJ03_TIME_TRIAL]),
        [(OBJ03_DELAY, false, true), (OBJ03_TIME_TRIAL, true, false)]
    );
    let stored = nfs_services::messages::rows(committed.tables(), Manager::Normal.table())
        .unwrap()
        .into_iter()
        .filter(|row| row.hash == hash)
        .count();
    assert_eq!(stored, 1);
    // Nothing more is queued for the delay.
    listener.advance_objective_timers(t + 600_000).unwrap();
    assert!(jobs(&listener, OBJ03_DELAY).is_empty());
    // The driver reads it: its one saved row is read, durably.
    let read = save.commit(&Request {
        action: Action::MessageRead {
            hash,
            manager: Manager::Normal,
            read: true,
        },
        ..completion(&story, OBJ03_TIME_TRIAL)
    });
    let rows: Vec<bool> = nfs_services::messages::rows(read.tables(), Manager::Normal.table())
        .unwrap()
        .into_iter()
        .filter(|row| row.hash == hash)
        .map(|row| row.read)
        .collect();
    assert_eq!(rows, [true]);
}

// Executes: STY-B02-004
// Spec: STY-B02-004
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_b02_004() {
    crate::feature_steps::example(
        FEATURE,
        "STY-B02-004",
        &[
            "Given the driver has finished in the top two of the first Build 02 race",
            "Given 10 seconds of world time have passed since then, so the REP lull is active and the server has noted the driver's REP at that moment",
            "When the driver's total REP is more than 25,000 above the noted REP",
            "When at least 180 seconds of world time have passed since the REP lull became active",
            "Then the server completes the REP lull",
            "Then exactly 25,000 more REP does not complete it",
        ],
        || {
            require_installation();
            the_first_race_in_the_top_two_activates_the_rep_lull_delay();
            the_installed_build02_rep_lull_its_timers_and_invitation_396_are_read();
            // `Rep lull Delay` expires at 10 s; 25,001 more REP completes
            // the lull at 180 s when earned before, or on its tick after.
            more_than_25000_rep_before_180_s_completes_the_lull_at_180_s();
            more_than_25000_rep_after_180_s_completes_the_lull_at_once();
            // Exactly 25,000 more waits for the 1,200 s timeout.
            exactly_25000_more_rep_waits_for_the_1200_s_timeout();
        },
    );
}

// Executes: STY-B02-005
// Spec: STY-B02-005
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_b02_005() {
    crate::feature_steps::example(
        FEATURE,
        "STY-B02-005",
        &[
            "Given the REP lull is active",
            "Given the driver has not earned more than 25,000 REP since it became active",
            "When 1,200 seconds of world time have passed since it became active",
            "Then the server completes the REP lull",
        ],
        || {
            require_installation();
            no_further_rep_completes_the_lull_at_1200_s();
            exactly_25000_more_rep_waits_for_the_1200_s_timeout();
        },
    );
}

// Executes: STY-B02-006
// Spec: STY-B02-006
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_b02_006() {
    crate::feature_steps::example(
        FEATURE,
        "STY-B02-006",
        &[
            "Given the server has completed the REP lull",
            "When 10 more seconds of world time have passed",
            "Then the server activates the Build 02 time trial objective",
            "Then Amy's invitation build_02_obj02_pho_invite_01 arrives in the phone, once, with the activation, and is saved",
        ],
        || {
            require_installation();
            // Invitation 396 is `Obj02 Time Trial + target speed`'s.
            the_installed_build02_rep_lull_its_timers_and_invitation_396_are_read();
            // After each way the lull completes: `Obj02 Delay` expires 10 s
            // later, not earlier, with one CompleteAndInvite carrying 396;
            // its commit leaves the trial objective active and 396 stored
            // once.
            no_further_rep_completes_the_lull_at_1200_s();
            more_than_25000_rep_after_180_s_completes_the_lull_at_once();
        },
    );
}

// Executes: STY-B02-007
// Spec: STY-B02-007
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_b02_007() {
    crate::feature_steps::example(
        FEATURE,
        "STY-B02-007",
        &[
            "Given the REP lull was active in the driver's previous session",
            "When the driver joins a new session with the REP lull still active",
            "Then the server notes the driver's REP at that moment and counts the 180 and 1,200 seconds from then",
            "Then REP earned before the new session does not count toward the 25,000",
        ],
        || {
            require_installation();
            a_rep_lull_active_at_a_new_session_notes_the_rep_again_and_restarts_its_minimum();
            a_rep_lull_active_at_a_new_session_counts_its_timers_from_the_join();
        },
    );
}

// Executes: STY-B02-010
// Spec: STY-B02-010
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_b02_010() {
    crate::feature_steps::example(
        FEATURE,
        "STY-B02-010",
        &[
            "Given the server has completed the Build 02 time trial objective",
            "When 10 more seconds of world time have passed",
            "Then the server activates the Obj03 time trial objective",
            "Then Amy's invitation build_02_obj03_pho_invite_01 arrives in the phone, once, with the activation, and is saved",
        ],
        || {
            require_installation();
            ten_seconds_after_the_build02_time_trial_the_obj03_invitation_907_is_sent_and_saved();
        },
    );
}
