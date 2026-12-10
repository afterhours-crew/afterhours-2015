// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! speed01 fork #9 (`messagefork_wonorlostandrep`) through the session on
//! the INSTALLED story (`story_session`): speed01's own sprint entry, the
//! installed Obj2 result rule, the installed fork and its `Obj04 Delay`
//! (`active_invitations::result_fork`). No rule is re-homed.
//!
//! READ, installed (`missionchapters/speed01`): reporter #173's result
//! completes Obj2 and reaches the fork's filters (position == 1 won, != 1
//! lost); Obj2 COMPLETED activates `Obj04 Delay` (5 s), whose completion
//! activates `Obj4`; the fork compares the total REP with 100,000 when Obj4
//! turns active.
//! OBSERVED, official spike-easy (world ms): 3rd place, result row 979138,
//! `Obj04 Delay`'s expiry row 984132 with an add whose bits hold 395
//! (`speed_01_obj04_pho_invite_lost_highrep_01`, INFERRED, not traced).
//! A decision was made (d8, round 26): the session sends every member the
//! installed graph selects; the won members and the lost below member have
//! no official row and are INSTALLED-ONLY wherever asserted here.
//! CONSTRUCTED: the save (`story_session::Save`) and its REP; the lost
//! branch (the harness's opponents never cross, so a drive always wins:
//! the lost test drives a win, then records a third place's branch through
//! the session's own step function, `result_fork_steps`).
use super::story_session::{Save, enabling, installed_story, minimal, objective_states};
use super::*;
use crate::messages::Manager;
use crate::net::items::story::{Action, Invitation};

const OBJ2: u64 = 2_710_825_135_862_089_248;
const OBJ04_DELAY: u64 = 2_671_219_301_344_951_271;
const OBJ4: u64 = 2_591_004_273_022_961_589;
const MESSAGES: &str = "gameplay/progression/messages/";

/// The installed fork's four members by name (won below, won at or above,
/// lost below, lost at or above) and the lost at-or-above member's flat.
fn members(story: &crate::progression::Content) -> [u32; 4] {
    let messages = story.messages.as_ref().unwrap();
    let [fork] = &messages.result_forks[..] else {
        panic!("one result fork")
    };
    assert_eq!((fork.objective, fork.delay.objective), (OBJ4, OBJ04_DELAY));
    let names = fork.members.map(|h| {
        let m = messages.catalog.by_hash(h).unwrap();
        m.name.trim_start_matches(MESSAGES).to_owned()
    });
    assert_eq!(
        names,
        [
            "speed_01_obj04_pho_invite_won_lowrep_01",
            "speed_01_obj04_pho_invite_won_highrep_01",
            "speed_01_obj04_pho_invite_lost_lowrep_01",
            "speed_01_obj04_pho_invite_lost_highrep_01",
        ]
        .map(str::to_owned)
    );
    assert_eq!(messages.catalog.by_hash(fork.members[3]).unwrap().flat, 395);
    eprintln!("speed01 fork #9 members {:?} {names:?}", fork.members);
    fork.members
}

/// Drive speed01's `sprint_race_001_nar` to its reported result (a win) on
/// a save with Obj2's rule and the fork's reporter enabled, at total REP
/// `rep`: the harness, the save and the committed result.
fn sprint(
    installed: &mut Installed,
    story: &Arc<crate::progression::Content>,
    rep: i32,
) -> (Harness, Save, Arc<crate::persistent::Loaded>) {
    let mut facts = enabling(story, OBJ2);
    for fork in &story.messages.as_ref().unwrap().result_forks {
        facts.extend(minimal(&fork.lost.enabled));
    }
    let (h, save) = drive_sprint(installed, story, &facts, rep);
    let result = h
        .listener
        .story_pending
        .iter()
        .find(|r| r.action.completed_objective() == Some(OBJ2))
        .unwrap()
        .clone();
    let loaded = save.commit(&result);
    assert_eq!(
        objective_states(story, &loaded, &[OBJ2, OBJ04_DELAY, OBJ4]),
        [
            (OBJ2, false, true),
            (OBJ04_DELAY, true, false),
            (OBJ4, false, false)
        ]
    );
    (h, save, loaded)
}

/// Drive speed01's `sprint_race_001_nar` to its reported result (a win) on
/// a save holding `facts` at total REP `rep`: the harness and the save.
fn drive_sprint(
    installed: &mut Installed,
    story: &Arc<crate::progression::Content>,
    facts: &[nfs_content::progression::conditions::Fact],
    rep: i32,
) -> (Harness, Save) {
    let speed01 = crate::messages::chapters::speed01::CHAPTER;
    let &(id, objective) = speed01
        .story_events
        .iter()
        .find(|(event, _)| event.ends_with("/sprint_race_001_nar"))
        .unwrap();
    assert_eq!(objective, OBJ2);
    let save = Save::new(story, facts, &[], rep);
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let world = world(installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    let (mut h, run, now, frame, _) = drive_to_intro_end(&world, Arc::new(content));
    h.listener.progression = Some(story.clone());
    h.listener.persistent = Some(save.loaded());
    let (h, run, _) = drive_to_report(h, run, now, frame, &mut |_: &mut Harness, _: u64| {}, SPEED);
    assert_eq!(run.position, Some(1), "{id}");
    (h, save)
}

/// Run the session's invitations over the committed result, on a session
/// in free roam (`prologue::tests::setup`) holding the invitation state
/// `recorded` (the state the sprint's session left) and no story commit
/// tick (`story_commit_ms` None): the delay runs from the first tick that
/// sees the result (`expiry_since`).
fn expiry(
    story: &Arc<crate::progression::Content>,
    recorded: &crate::net::players::active_invitations::State,
    loaded: Arc<crate::persistent::Loaded>,
) -> (Option<u32>, PlayerListener) {
    expiry_since(story, recorded, loaded, None)
}

/// `expiry`, with the session's story commit of `loaded` recorded
/// `commit_before` ms before the first tick when given (`story_commit_ms`,
/// as `story_committed` records it): the delay's anchor is that commit's
/// tick, else the first tick. No expiry up to 4,950 ms after the anchor,
/// then exactly one `Obj04 Delay` completion carrying one member, queued
/// on the tick 5,000 ms after the anchor. Returns that member (None when
/// the session queued no expiry by 60 s after the first tick) and the
/// session.
fn expiry_since(
    story: &Arc<crate::progression::Content>,
    recorded: &crate::net::players::active_invitations::State,
    loaded: Arc<crate::persistent::Loaded>,
    commit_before: Option<u64>,
) -> (Option<u32>, PlayerListener) {
    let (mut session, _, _) = crate::net::players::prologue::tests::setup();
    session.progression = Some(story.clone());
    session.active_invitations = recorded.clone();
    let commit = session.world_ms;
    if commit_before.is_some() {
        session.story_commit_ms = Some((loaded.generation(), commit));
    }
    session.persistent = Some(loaded);
    let start = commit + commit_before.unwrap_or(0);
    let anchor = if commit_before.is_some() {
        commit
    } else {
        start
    };
    let listener = &mut session;
    let queued = |listener: &PlayerListener| -> Vec<Vec<Invitation>> {
        listener
            .story_pending
            .iter()
            .filter_map(|r| match &r.action {
                Action::CompleteAndInvite {
                    objective: OBJ04_DELAY,
                    invitations,
                } => Some(invitations.clone()),
                Action::Complete {
                    objective: OBJ04_DELAY,
                } => panic!("Obj04 Delay completed without its member"),
                _ => None,
            })
            .collect()
    };
    for tick in [start, anchor + 1_000, anchor + 4_950] {
        if tick < start {
            continue;
        }
        listener.advance_active_invitations(tick).unwrap();
        assert!(
            queued(listener).is_empty(),
            "due early at +{} after the anchor",
            tick - anchor
        );
    }
    listener.advance_active_invitations(anchor + 5_000).unwrap();
    let on_time = !queued(listener).is_empty();
    for tick in [anchor + 5_050, start + 60_000] {
        listener.advance_active_invitations(tick).unwrap();
    }
    let hash = match &queued(listener)[..] {
        [] => None,
        [invitations] => {
            let [invitation] = invitations[..] else {
                panic!("{invitations:?}")
            };
            assert_eq!(
                (invitation.objective, invitation.manager),
                (OBJ4, Manager::Normal)
            );
            assert!(
                on_time,
                "queued after, not on, the tick 5,000 ms after the anchor"
            );
            Some(invitation.hash)
        }
        more => panic!("more than one expiry: {more:?}"),
    };
    (hash, session)
}

/// A won sprint records the won branch; `Obj04 Delay` completes 5 s later
/// with the won member the total REP selects (below 100,000 the low-REP
/// member, at 100,000 the high-REP member; both INSTALLED-ONLY), and the
/// account worker commits it: `Obj04 Delay` completed, `Obj4` active, the
/// member stored. Removing the result's branch step (`reporting.rs`), its
/// application (`events.rs` `fork_results`), the session's fork advance
/// (`advance_active_invitations`) or the fork's conditional group
/// (`delay_invitation_hashes`) fails this test.
#[test]
fn a_won_speed01_sprint_completes_obj04_delay_with_the_won_member_its_rep_selects() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let [won_low, won_high, _, _] = members(&story);
    for (rep, member) in [(99_999, won_low), (100_000, won_high)] {
        let (h, save, loaded) = sprint(&mut installed, &story, rep);
        let (hash, session) = expiry(&story, &h.listener.active_invitations, loaded);
        assert_eq!(hash, Some(member), "REP {rep}");
        let request = session
            .story_pending
            .iter()
            .find(|r| matches!(r.action, Action::CompleteAndInvite { .. }))
            .unwrap()
            .clone();
        let after = save.commit(&request);
        assert_eq!(
            objective_states(&story, &after, &[OBJ04_DELAY, OBJ4]),
            [(OBJ04_DELAY, false, true), (OBJ4, true, false)],
            "REP {rep}"
        );
        let stored: Vec<u32> =
            nfs_services::messages::rows(after.tables(), Manager::Normal.table())
                .unwrap()
                .into_iter()
                .map(|r| r.hash)
                .filter(|h| {
                    story.messages.as_ref().unwrap().result_forks[0]
                        .members
                        .contains(h)
                })
                .collect();
        assert_eq!(stored, [member], "REP {rep}");
    }
}

/// A third place records the lost branch (CONSTRUCTED: recorded through
/// `result_fork_steps` at position 3 after the harness's win, the last
/// result's branch winning as the last filter to pass leaves its gate
/// open); `Obj04 Delay` then completes 5 s later with the lost member the
/// REP selects: at 100,000 the lost at-or-above member, flat 395 (the
/// official spike-easy 984132 member, INFERRED from its bits), at 65,483
/// (the REP the round-25 third-place case reaches) the lost below member
/// (INSTALLED-ONLY).
#[test]
fn a_third_place_speed01_sprint_completes_obj04_delay_with_the_lost_member_its_rep_selects() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let [_, _, lost_low, lost_high] = members(&story);
    let categories = story.messages.as_ref().unwrap().result_forks[0]
        .lost
        .categories
        .clone();
    for (rep, member) in [(65_483, lost_low), (100_000, lost_high)] {
        let (mut h, _, loaded) = sprint(&mut installed, &story, rep);
        let before = h.listener.persistent.clone().unwrap();
        let steps = h
            .listener
            .result_fork_steps(&story, &categories, 3, &before);
        assert_eq!(steps.len(), 1, "REP {rep}");
        h.listener.active_invitations.fork_results(steps);
        let (hash, _) = expiry(&story, &h.listener.active_invitations, loaded);
        assert_eq!(hash, Some(member), "REP {rep}");
    }
}

/// Without a branch recorded in this session (a save restored with
/// `Obj04 Delay` active, as after a session change inside the 5 s) the
/// session holds the delay: no completion by 60 s (CONSTRUCTED, the hold).
#[test]
fn obj04_delay_restored_active_without_a_branch_is_held() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let (_, _, loaded) = sprint(&mut installed, &story, 100_000);
    let fresh = crate::net::players::active_invitations::State::default();
    assert_eq!(expiry(&story, &fresh, loaded).0, None);
}

/// The delay runs its full 5 s from the world tick of the story commit
/// that showed `Obj04 Delay` active (`story_commit_ms`), not from the first
/// tick on which the session sees it (`result_fork.rs` module doc; READ,
/// installed: the delay's 5 s; OBSERVED, official spike-easy: result row
/// 979138, expiry row 984132, 4,994 ms later). Here the commit is
/// recorded 2,000 ms before the session's first tick: the completion is
/// queued on the commit's tick + 5,000 ms, 2,000 ms before the first
/// tick + 5,000 ms. Arming the delay at the first tick (`world_ms` in
/// place of the commit's tick in `advance_active_invitations`) fails it.
#[test]
fn obj04_delay_runs_from_the_story_commit_tick_not_the_first_tick() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let [_, won_high, _, _] = members(&story);
    let (h, _, loaded) = sprint(&mut installed, &story, 100_000);
    let (hash, _) = expiry_since(&story, &h.listener.active_invitations, loaded, Some(2_000));
    assert_eq!(hash, Some(won_high));
}

/// A sprint result reported while fork #9's reporter is not enabled
/// records no branch (`result_fork::steps`: the reporter's `Enabled` must
/// hold), so the session holds `Obj04 Delay`: no completion is queued by
/// 60 s. Installed, the reporter's `Enabled` is reporter #173's, the one
/// Obj2's rule reads (RAN, round 26b: Obj2's rule facts enable it).
/// CONSTRUCTED: the result is a real won report (`sprint`, Obj04 Delay
/// active in its commit), recorded again through the session's own step
/// function (`result_fork_steps`, as the third-place test does) on a save
/// without `minimal(&fork.lost.enabled)` (no fact held) into a session with
/// no branch; the control records the won branch on a save holding it. A
/// drive cannot reach this: the reporter's category 737385835 is carried
/// by `sprint_race_001_nar`, not by the ordinary `sprint_race_001` (RAN
/// probe, round 26b), and a drive of the story version on a save where its
/// rule is not enabled ends in `advance_events ... Shape` at the finish
/// (RAN, round 26b; which line raised it was not isolated; READ
/// `progression/results.rs` `active_result_rule`, which refuses a story
/// version whose rule is not enabled, a candidate, not a traced cause; the
/// kept receipts hold only the panic line, not the throwaway drive or its
/// facts, `[]` and `[Active(Obj2)]` per the lane's report). Removing the
/// `Enabled` check in `steps` fails it.
#[test]
fn a_sprint_result_with_the_fork_reporter_not_enabled_records_no_branch() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    members(&story);
    let [fork] = &story.messages.as_ref().unwrap().result_forks[..] else {
        panic!("one result fork")
    };
    let disabled = Save::new(&story, &[], &[], 100_000).loaded();
    let enabled = Save::new(&story, &minimal(&fork.lost.enabled), &[], 100_000).loaded();
    let (h, _, active) = sprint(&mut installed, &story, 100_000);
    let categories = fork.lost.categories.clone();
    // The control: the same report on the enabled save records the won branch.
    assert_eq!(
        h.listener
            .result_fork_steps(&story, &categories, 1, &enabled)
            .len(),
        1
    );
    let steps = h
        .listener
        .result_fork_steps(&story, &categories, 1, &disabled);
    assert!(steps.is_empty(), "{steps:?}");
    let mut recorded = crate::net::players::active_invitations::State::default();
    recorded.fork_results(steps);
    assert_eq!(recorded.fork_branch(OBJ4), None);
    assert_eq!(expiry(&story, &recorded, active).0, None);
}

/// With a branch recorded and `Obj04 Delay` active, a save that already
/// stores one of the fork's members holds the delay: no completion by
/// 60 s (server rule, `result_fork.rs` module doc: the delay runs only
/// while no member of the fork is stored, so a member is never sent twice;
/// CONSTRUCTED: the save, `Obj04 Delay` active with the won at-or-above
/// member stored unread). The control, the same save without the member,
/// completes the delay with the won at-or-above member. Removing the
/// stored check (`reconcile`'s `stored(fork)`) fails it.
#[test]
fn obj04_delay_with_a_fork_member_stored_is_held() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let [_, won_high, _, _] = members(&story);
    let (h, _, _) = sprint(&mut installed, &story, 100_000);
    let active = [nfs_content::progression::conditions::Fact::Active(
        OBJ04_DELAY,
    )];
    let without = Save::new(&story, &active, &[], 100_000).loaded();
    assert_eq!(
        expiry(&story, &h.listener.active_invitations, without).0,
        Some(won_high)
    );
    let with = Save::new(&story, &active, &[won_high], 100_000).loaded();
    assert_eq!(expiry(&story, &h.listener.active_invitations, with).0, None);
}
