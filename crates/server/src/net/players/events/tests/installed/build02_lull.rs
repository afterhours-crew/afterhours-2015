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
