// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! build02's already-powerful-car path (DRAFT feature
//! `specs/story/build-02-already-powerful-car.feature`, #409) through the
//! session on the INSTALLED story (`story_session`): `Obj01 Delay` (120 s),
//! the two power comparisons (CompareInt #86 and #88, B = 350 on the car's
//! maximum power), `Obj01b Delay` (10 s) and the latched invitation
//! `build_02_obj01b_pho_invite_caralreadypowerful_01`.
//!
//! OBSERVED, official `Career - Amy - Medium` (telemetry seconds since the
//! first epoch, flow 9): `BuildFMV02` completed at 746 s; three completions
//! at 866 s; flat 906 delivered at 876.246 s (row 41291, selector 106
//! method 2) and read at 900.491 s (row 42502, method 3).
//! CONSTRUCTED: the save (`story_session::Save`) and the car's power (the
//! session's `test_car_power`, in place of an owned car's dyno figures).
use super::story_session::{Save, installed_story, objective_states};
use super::*;
use crate::messages::Manager;
use crate::messages::chapters::build02::{
    OBJ01_DELAY, OBJ01_MSG_1, OBJ01A_UPGRADE, OBJ01B_DELAY, OBJ01B_RACE,
};
use crate::net::items::story::{Action, Invitation};
use nfs_content::progression::conditions::Fact;
use std::time::Duration;

/// The installed invitation `Obj01b Circuit Race`'s activation sends: its
/// hash, checked by name and flat 906 (official flow 9 row 41291).
fn invitation(story: &crate::progression::Content) -> u32 {
    let messages = story.messages.as_ref().unwrap();
    let sent: Vec<_> = messages
        .active
        .iter()
        .filter(|p| p.objective == OBJ01B_RACE)
        .collect();
    let [plan] = sent.as_slice() else {
        panic!("one invitation for Obj01b Circuit Race: {sent:?}")
    };
    let message = messages.catalog.by_hash(plan.hash).unwrap();
    assert!(
        message
            .name
            .ends_with("build_02_obj01b_pho_invite_caralreadypowerful_01"),
        "{}",
        message.name
    );
    assert_eq!(message.flat, 906);
    plan.hash
}

/// The story jobs queued for `objective`.
fn jobs(listener: &PlayerListener, objective: u64) -> Vec<Action> {
    listener
        .story_pending
        .iter()
        .filter(|r| r.action.completed_objective() == Some(objective))
        .map(|r| r.action.clone())
        .collect()
}

/// Commit the one queued job for `objective` and publish its view.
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

/// The installed lists the start reads: both power comparisons at 350,
/// the two timers at 120 s and 10 s, and the latched invitation on `Obj01b
/// Circuit Race` (official: 746 + 120 = 866 s, 866 + 10 = 876 s).
// Spec: STY-B02-001
#[test]
fn the_installed_build02_power_gates_timers_and_latched_invitation_are_read() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    assert_eq!(
        story
            .power_gates
            .iter()
            .map(|g| (g.objective, g.power))
            .collect::<Vec<_>>(),
        [(OBJ01_MSG_1, 350), (OBJ01A_UPGRADE, 350)]
    );
    for (objective, seconds) in [(OBJ01_DELAY, 120), (OBJ01B_DELAY, 10)] {
        assert!(
            story
                .objective_delays
                .iter()
                .any(|d| (d.objective, d.duration) == (objective, Duration::from_secs(seconds))),
            "{objective} {seconds} s"
        );
    }
    invitation(&story);
}

/// From `Obj01 Delay` active: its expiry at 120 s; with the car at or above
/// 350 the two comparisons complete `Obj01 Msg 1` and `Obj01a Upgrade car
/// HP` on the next ticks; `Obj01b Delay` then expires 10 s later carrying
/// the already-powerful invitation for `Obj01b Circuit Race`, which its
/// completion activates. Below 350, or with no readable car, nothing
/// completes `Obj01 Msg 1` (the low-power path is held).
// Spec: STY-B02-001
// Spec: STY-B02-002
// Spec: STY-B02-003
#[test]
fn the_installed_build02_thread_sends_the_already_powerful_invitation_ten_seconds_after_the_power_completions()
 {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let hash = invitation(&story);
    for (power, powerful) in [(Some(349), false), (None, false), (Some(350), true)] {
        let save = Save::new(&story, &[Fact::Active(OBJ01_DELAY)], &[], 0);
        let (mut listener, _, _) = crate::net::players::prologue::tests::setup();
        listener.progression = Some(story.clone());
        listener.persistent = Some(save.loaded());
        listener.test_car_power = power;
        let start = listener.world_ms;
        for tick in [start, start + 60_000, start + 119_950] {
            listener.advance_objective_timers(tick).unwrap();
            assert!(jobs(&listener, OBJ01_DELAY).is_empty(), "early at {tick}");
        }
        listener.advance_objective_timers(start + 120_000).unwrap();
        assert_eq!(
            jobs(&listener, OBJ01_DELAY),
            [Action::Complete {
                objective: OBJ01_DELAY
            }]
        );
        commit(&mut listener, &save, OBJ01_DELAY);
        let t = start + 120_050;
        if !powerful {
            for tick in [t, t + 50, t + 600_000] {
                listener.advance_objective_timers(tick).unwrap();
                assert!(listener.story_pending.is_empty(), "{power:?} at {tick}");
            }
            assert_eq!(
                objective_states(
                    &story,
                    listener.persistent.as_ref().unwrap(),
                    &[OBJ01_MSG_1, OBJ01A_UPGRADE]
                ),
                [(OBJ01_MSG_1, true, false), (OBJ01A_UPGRADE, false, false)]
            );
            continue;
        }
        listener.advance_objective_timers(t).unwrap();
        assert_eq!(
            jobs(&listener, OBJ01_MSG_1),
            [Action::Complete {
                objective: OBJ01_MSG_1
            }]
        );
        commit(&mut listener, &save, OBJ01_MSG_1);
        listener.advance_objective_timers(t + 50).unwrap();
        assert_eq!(
            jobs(&listener, OBJ01A_UPGRADE),
            [Action::Complete {
                objective: OBJ01A_UPGRADE
            }]
        );
        commit(&mut listener, &save, OBJ01A_UPGRADE);
        let t = t + 100;
        for tick in [t, t + 5_000, t + 9_950] {
            listener.advance_objective_timers(tick).unwrap();
            assert!(jobs(&listener, OBJ01B_DELAY).is_empty(), "early at {tick}");
        }
        listener.advance_objective_timers(t + 10_000).unwrap();
        assert_eq!(
            jobs(&listener, OBJ01B_DELAY),
            [Action::CompleteAndInvite {
                objective: OBJ01B_DELAY,
                invitations: vec![Invitation {
                    objective: OBJ01B_RACE,
                    hash,
                    manager: Manager::Normal,
                }],
            }]
        );
        commit(&mut listener, &save, OBJ01B_DELAY);
        assert_eq!(
            objective_states(
                &story,
                listener.persistent.as_ref().unwrap(),
                &[
                    OBJ01_DELAY,
                    OBJ01_MSG_1,
                    OBJ01A_UPGRADE,
                    OBJ01B_DELAY,
                    OBJ01B_RACE
                ]
            ),
            [
                (OBJ01_DELAY, false, true),
                (OBJ01_MSG_1, false, true),
                (OBJ01A_UPGRADE, false, true),
                (OBJ01B_DELAY, false, true),
                (OBJ01B_RACE, true, false)
            ]
        );
    }
}
