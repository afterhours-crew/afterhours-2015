// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! eddie01's thread start (proposal `mro-account-threads-in-the-narrative-
//! windows` section 2, #409 round 35) through the session on the INSTALLED
//! story (`story_session`): the installed level-gated `ThreadStartDelay`
//! (CompareInt #54, B = Int #111 = 20, Delay #58 1 s) and the installed
//! invitation `eddie_01_pho_invitefmv_01_x` (UniqueMessageSender #190 on
//! `TravisIntro` IsActive).
//!
//! OBSERVED, official mro-easy (world time): the level call taking the
//! account from 19 to 20 at 464.115 s; `ThreadStartDelay` completed (s243
//! m2), `TravisIntro` active (s240 m0) and the message (flat 835) in one
//! row at 464.647 s.
//! CONSTRUCTED: the save (`story_session::Save`), its REP and stored level.
use super::story_session::{Save, installed_story, objective_states};
use super::*;
use crate::messages::Manager;
use crate::messages::chapters::eddie01::{THREAD_START_DELAY, TRAVIS_INTRO};
use crate::net::items::story::{Action, Invitation};
use nfs_content::progression::conditions::Fact;

/// Whether `action` completes `objective`.
fn completes(action: &Action, objective: u64) -> bool {
    matches!(action,
        Action::Complete { objective: o } | Action::CompleteAndInvite { objective: o, .. }
            if *o == objective)
}

/// The installed invitation `TravisIntro`'s IsActive sends: its hash,
/// checked by name and flat 835 (official mro-easy 464.647 s).
fn invitation(story: &crate::progression::Content) -> u32 {
    let messages = story.messages.as_ref().unwrap();
    let sent: Vec<_> = messages
        .active
        .iter()
        .filter(|p| p.objective == TRAVIS_INTRO)
        .collect();
    let [plan] = sent.as_slice() else {
        panic!("one invitation for TravisIntro: {sent:?}")
    };
    let message = messages.catalog.by_hash(plan.hash).unwrap();
    assert!(
        message.name.ends_with("eddie_01_pho_invitefmv_01_x"),
        "{}",
        message.name
    );
    assert_eq!(message.flat, 835);
    plan.hash
}

/// The installed `ThreadStartDelay` completes 1 s after the session sees it
/// active at REP level 20, once, and that expiry carries
/// `eddie_01_pho_invitefmv_01_x` for `TravisIntro`, which its completion
/// activates (one job: the official row holds the completion, the
/// activation and the message together). At level 19 it never completes.
// Proposal mro-account-threads-in-the-narrative-windows (section 2: The REP
// level change after level 10 starts the Eddie thread; the installed gate
// is level 20).
#[test]
fn the_installed_eddie_thread_start_completes_one_second_after_rep_level_twenty_with_its_invitation()
 {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let hash = invitation(&story);
    let thresholds =
        nfs_services::reputation::Thresholds::load(&installed.generated.reputation_thresholds)
            .unwrap();
    let twenty = thresholds.score_for_level(20).unwrap();
    // READ: prepared reputation-thresholds.json (level 20 opens at 667,767).
    assert_eq!(twenty, 667_767);
    assert!(
        story
            .level_gated_delays
            .iter()
            .any(|g| (g.objective, g.level, g.duration)
                == (THREAD_START_DELAY, 20, std::time::Duration::from_secs(1)))
    );
    for (rep, stored, expected) in [(twenty - 1, 20, 0), (twenty, 19, 1)] {
        let save = Save::new(&story, &[Fact::Active(THREAD_START_DELAY)], &[], rep);
        save.set_rep_level(rep, stored);
        let loaded = save.loaded();
        assert_eq!(
            objective_states(&story, &loaded, &[THREAD_START_DELAY, TRAVIS_INTRO]),
            [
                (THREAD_START_DELAY, true, false),
                (TRAVIS_INTRO, false, false)
            ]
        );
        let (mut listener, _, _) = crate::net::players::prologue::tests::setup();
        listener.progression = Some(story.clone());
        listener.persistent = Some(loaded);
        listener.logic = Some(Arc::new(
            crate::garage_logic::GarageLogic::from_json_with_reputation(
                &crate::garage_logic::tests::presentation_json(),
                Some(thresholds.clone()),
            )
            .unwrap(),
        ));
        let start = listener.world_ms;
        let jobs = |listener: &PlayerListener| -> Vec<Action> {
            listener
                .story_pending
                .iter()
                .filter(|r| completes(&r.action, THREAD_START_DELAY))
                .map(|r| r.action.clone())
                .collect()
        };
        for tick in [start, start + 500, start + 950] {
            listener.advance_objective_timers(tick).unwrap();
            assert!(jobs(&listener).is_empty(), "early at {tick}");
        }
        for tick in [start + 1_000, start + 1_050, start + 60_000] {
            listener.advance_objective_timers(tick).unwrap();
            assert_eq!(jobs(&listener).len(), expected, "rep {rep} at {tick}");
        }
        if expected == 1 {
            assert_eq!(
                jobs(&listener),
                [Action::CompleteAndInvite {
                    objective: THREAD_START_DELAY,
                    invitations: vec![Invitation {
                        objective: TRAVIS_INTRO,
                        hash,
                        manager: Manager::Normal,
                    }],
                }]
            );
            let request = listener
                .story_pending
                .iter()
                .find(|r| completes(&r.action, THREAD_START_DELAY))
                .unwrap();
            let committed = save.commit(request);
            assert_eq!(
                objective_states(&story, &committed, &[THREAD_START_DELAY, TRAVIS_INTRO]),
                [
                    (THREAD_START_DELAY, false, true),
                    (TRAVIS_INTRO, true, false)
                ]
            );
        }
    }
}
