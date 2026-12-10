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
    let speed01 = crate::messages::chapters::speed01::CHAPTER;
    let &(id, objective) = speed01
        .story_events
        .iter()
        .find(|(event, _)| event.ends_with("/sprint_race_001_nar"))
        .unwrap();
    assert_eq!(objective, OBJ2);
    let mut facts = enabling(story, OBJ2);
    for fork in &story.messages.as_ref().unwrap().result_forks {
        facts.extend(minimal(&fork.lost.enabled));
    }
    let save = Save::new(story, &facts, &[], rep);
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let world = world(installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    let (mut h, run, now, frame, _) = drive_to_intro_end(&world, Arc::new(content));
    h.listener.progression = Some(story.clone());
    h.listener.persistent = Some(save.loaded());
    let (h, run, _) = drive_to_report(h, run, now, frame, &mut |_: &mut Harness, _: u64| {}, SPEED);
    assert_eq!(run.position, Some(1), "{id}");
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

/// Run the session's invitations over the committed result, on a session
/// in free roam (`prologue::tests::setup`) holding the invitation state
/// `recorded` (the state the sprint's session left): no expiry up to
/// 4,950 ms after the first tick that sees the result, then exactly one
/// `Obj04 Delay` completion carrying one member, from 5,000 ms on. Returns
/// that member (None when the session queued no expiry by 60 s) and the
/// session.
fn expiry(
    story: &Arc<crate::progression::Content>,
    recorded: &crate::net::players::active_invitations::State,
    loaded: Arc<crate::persistent::Loaded>,
) -> (Option<u32>, PlayerListener) {
    let (mut session, _, _) = crate::net::players::prologue::tests::setup();
    session.progression = Some(story.clone());
    session.active_invitations = recorded.clone();
    session.persistent = Some(loaded);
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
    let start = listener.world_ms;
    for tick in [start, start + 1_000, start + 4_950] {
        listener.advance_active_invitations(tick).unwrap();
        assert!(
            queued(listener).is_empty(),
            "due early at +{}",
            tick - start
        );
    }
    for tick in [start + 5_000, start + 5_050, start + 60_000] {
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
