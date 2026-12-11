// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The frame a time trial's result step emits (#409, round 33; the round 32
//! review's mutations M3, M4 and M5 of `finish::result_set`): the creation
//! record of the mode's third `addsetparticipantnoevent`, the deletion list
//! and the calls that leave with it.
//!
//! OBSERVED, official mro-easy (world seconds): mode 6766
//! (time_trial_020_nar) creates 7421 (blueprint 6766, sub-ID 7, reference
//! to the mode with `target_selector` 81) at 3041.280 in the row of s64 m1,
//! s24 m0, s24 m1, s5 m0 and s0 m1, and that row deletes 7392, 7393 and
//! 7394; mode 3640 (time_trial_027_nar) creates 4445 (`target_selector` 81)
//! at 801.651 in the row of the same calls with 4331, 4332 and 4333
//! deleted. The ten time trial set logics of the capture carry 79 (four
//! countdowns), 80 (two finishes) and 81 (four result or exit rows).
//! Proposal `specs/proposals/time-trial-end-rows-against-the-official-runs.md`,
//! point 1; no approved scenario states these creations.
use super::*;
use nfs_world::replication::{Initial, entity};

/// The third set logic spawner's channel on the game mode (official 81).
const RESULT_CHANNEL: u16 = 81;

struct Reported {
    game_mode: u16,
    /// The results frame's set logic, outro logic and awards logic.
    old: Vec<u16>,
    /// The result step's own output.
    frame: Delivered,
    /// Whether the step's first call waits for the step's section.
    follows: bool,
    set: u16,
    outro_end: (u16, u32),
}

/// One prepared event driven to its result report, with the output of the
/// step that starts the reporting (run inside `drive_to_report`'s callback,
/// with the credit committed as that function does before its own step).
fn reported(world: &World, content: &event_logic::Content) -> Reported {
    let (h, run, now, frame, _) = drive_to_intro_end(world, Arc::new(content.clone()));
    let mut taken = None;
    let (h, _, _) = drive_to_report(
        h,
        run,
        now,
        frame,
        &mut |h: &mut Harness, now: u64| {
            let race = h.race();
            assert!(!race.reporting_started, "reporting before the outro's end");
            let old: Vec<u16> = [Logic::AddSet(1), Logic::Outro, Logic::Awards]
                .iter()
                .map(|l| race.logics[l])
                .collect();
            let batch = race.credit_batch.unwrap();
            h.listener.event_credit_committed(h.participant, batch);
            h.listener.advance_events(now + 300).unwrap();
            let follows = h.listener.outbound.rpcs.front_follows();
            let frame = Delivered {
                sections: h.listener.outbound.sections.drain(..).collect(),
                rpcs: h.listener.outbound.rpcs.drain(..).collect(),
                entries: h.listener.outbound.entries.drain(..).collect(),
            };
            taken = Some((old, frame, follows));
        },
        SPEED,
    );
    let (old, frame, follows) = taken.expect("the outro ended");
    let race = h.race();
    assert!(race.reporting_started, "result reporting");
    Reported {
        game_mode: race.game_mode,
        old,
        frame,
        follows,
        set: race.logics[&Logic::AddSet(2)],
        outro_end: (spawner(&h, names::OUTRO_SEQUENCE), 1),
    }
}

#[test]
fn a_time_trials_result_step_emits_the_third_set_logic_its_deletions_and_its_calls_in_one_frame() {
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = [
        "gameplay/gamemodes/time_trial_020_nar",
        "gameplay/gamemodes/time_trial_027_nar",
    ];
    let prepared = installed.prepare(&ids);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let mut checked = 0;
    for content in prepared.contents() {
        let id = content.event().game_mode_id.clone();
        let r = reported(&world, content);
        // The creation record is in the step's section: the mode's logic of
        // sub-ID 7 whose reference to the mode names the third channel.
        let records: Vec<&replication::Record> =
            r.frame.sections.iter().flat_map(|s| &s.records).collect();
        let created: Vec<_> = records.iter().filter(|rec| rec.id == r.set).collect();
        let [record] = created[..] else {
            panic!(
                "{id}: set logic #{} in the frame's records {records:?}",
                r.set
            )
        };
        let Some(Initial::Entity { prefix, fields }) = &record.initial else {
            panic!("{id}: {record:?}")
        };
        assert_eq!(
            (prefix.blueprint, prefix.sub_id),
            (r.game_mode, 7),
            "{id}: the mode's sub-ID 7"
        );
        let channels: Vec<(u16, u16)> = fields
            .iter()
            .filter_map(|f| match f {
                entity::Initial::RpcReference {
                    reference,
                    target_selector,
                    ..
                } => Some((*reference, *target_selector)),
                _ => None,
            })
            .collect();
        assert_eq!(channels, [(r.game_mode, RESULT_CHANNEL)], "{id}");
        // The same section's deletion list holds the results frame's three.
        let section = r
            .frame
            .sections
            .iter()
            .find(|s| s.records.iter().any(|rec| rec.id == r.set))
            .unwrap();
        for ghost in &r.old {
            assert!(
                section.deleted.contains(ghost),
                "{id}: #{ghost} not in the frame's deletions {:?}",
                section.deleted
            );
        }
        // The step's calls start with the outro's end and wait for that
        // section: they leave in its frame or later, never ahead of it.
        let HostRpc::GameMode(first) = &r.frame.rpcs[0] else {
            panic!("{id}: {:?}", r.frame.rpcs)
        };
        assert_eq!(
            (first.target, first.selector, first.method),
            (r.game_mode, r.outro_end.0, r.outro_end.1),
            "{id}: the outro's end leads the step's calls"
        );
        assert!(r.follows, "{id}: the calls follow the step's section");
        checked += 1;
    }
    assert_eq!(checked, ids.len());
}

/// Spec: none (proposal `progression-fires-at-an-objective-completion.md`,
/// point 3). A time trial result's completion fires, held at the story
/// commit, leave after the Ending pass's last call, so the result row's
/// calls (closed by the mode's `s0 m1`) go ahead of them.
///
/// OBSERVED, official mro-easy: the result row 3,041.280 s closes with
/// `s0 m1`; the fires `[6]`, `[39]` on bus 141 go one row later
/// (3,041.381 s). RAN (round 33): queued ahead of the Ending pass the fires
/// pushed `s0 m1` out of our result row (won-time-trial-020-nar 227.850).
#[test]
fn a_held_result_fire_leaves_after_the_ending_passs_last_call() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&["gameplay/gamemodes/time_trial_020_nar"]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let content = prepared.contents().next().unwrap();
    let (h, run, now, frame, _) = drive_to_intro_end(&world, Arc::new(content.clone()));
    let fire = HostRpc::Event(nfs_world::logic::Fire {
        events: nfs_world::logic::Events::one(39),
        player: None,
        target: nfs_world::logic::EntityRef {
            ghost: 1,
            entity: 141,
        },
    });
    let mut taken = None;
    let (mut h, _, _) = drive_to_report(
        h,
        run,
        now,
        frame,
        &mut |h: &mut Harness, now: u64| {
            assert!(!h.race().awaiting_leave);
            let sent_now = h
                .listener
                .event_state
                .hold_completion_fires(h.participant, vec![fire.clone()]);
            assert!(sent_now.is_empty(), "held until the Ending pass");
            let batch = h.race().credit_batch.unwrap();
            h.listener.event_credit_committed(h.participant, batch);
            h.listener.advance_events(now + 300).unwrap();
            let rpcs: Vec<HostRpc> = h.listener.outbound.rpcs.drain(..).collect();
            taken = Some(rpcs);
        },
        SPEED,
    );
    let rpcs = taken.expect("the outro ended");
    assert!(h.race().awaiting_leave, "the Ending pass released the root");
    // Sent once, as the step's last call, after the root's release.
    assert_eq!(rpcs.iter().filter(|c| **c == fire).count(), 1, "{rpcs:?}");
    assert_eq!(rpcs.last(), Some(&fire), "{rpcs:?}");
    assert!(rpcs.len() > 1, "{rpcs:?}");
    // Once the root is released, nothing is held any more.
    let participant = h.participant;
    assert_eq!(
        h.listener
            .event_state
            .hold_completion_fires(participant, vec![fire.clone()]),
        vec![fire]
    );
}
