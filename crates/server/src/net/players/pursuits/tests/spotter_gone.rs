// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A spotter whose participant the server deletes (proposal
//! `specs/proposals/pursuit-spotter-whose-participant-is-gone.md`,
//! PUR-ESC-023, TRACED: the official host keeps the spotter as a weak
//! token, 0x144634140 writing `+0x1c8`, and reads it null once the
//! participant object is gone, 0x14462d6f0). Only the deletion of the
//! participant clears it; a spotter whose car alone goes keeps its
//! participant and holds until the client's null report.

use super::*;
use crate::pursuit::State;
use crate::traffic_content::population::tests::fill;

/// The client's spotter report (TargetVisibility method 4); 0 is the null
/// reference.
fn named(listener: &mut PlayerListener, at: u64, participant: u16) {
    listener.pursuit.inputs.push((
        at,
        Claim::Input(ClientInput::Visibility {
            method: 4,
            participant,
        }),
    ));
}

/// A pursuit whose creation cop reported losing the racer (so no cop sees
/// and the near-cop rule does not hold), and a second cop, on none of the
/// pursuit's lists and not held by it, that the client names as the
/// spotter at 1.1 s. Only the spotter can keep the hidden time full.
fn pursuit_with_a_named_spotter() -> (PlayerListener, nfs_content::traffic::Content, u16) {
    let (mut listener, content, pursued, placed) = hosted(1);
    trigger(&mut listener, 1_000, placed[0], pursued);
    listener.advance_pursuit(1_050).unwrap();
    let mut traffic = listener.traffic_population.take().unwrap();
    let spotter = fill(
        &mut traffic,
        &mut listener.players,
        &content,
        HOST_SELECTOR as u8,
        100,
        1,
    )[0]
    .participant;
    listener.traffic_population = Some(traffic);
    unseen(&mut listener, 1_100, placed[0]);
    named(&mut listener, 1_100, spotter);
    listener.advance_pursuit(1_100).unwrap();
    let session = &listener.pursuit.session.as_ref().unwrap().0;
    assert_eq!(session.host().spotter(), Some(spotter));
    assert!(session.host().seeing().is_empty());
    assert!(!listener.pursuit_held_cops().contains(&spotter));
    (listener, content, spotter)
}

/// Advance the pursuit on its 50 ms grid over `range`; the first pass at
/// which it is in cooldown.
fn first_cooldown(
    listener: &mut PlayerListener,
    range: std::ops::RangeInclusive<u64>,
) -> Option<u64> {
    for t in range.step_by(50) {
        listener.advance_pursuit(t).unwrap();
        let session = &listener.pursuit.session.as_ref().unwrap().0;
        if session.state() == State::Cooldown {
            return Some(t);
        }
    }
    None
}

/// PUR-ESC-023 (proposal, not yet in a feature file): the traffic retires
/// the named spotter's cop with its participant, and the client sends no
/// null reference. From then the spotter no longer holds: the hidden time
/// runs down and the cooldown starts the normal hidden time (4 s) after
/// the deletion. Before, the stale id held the pursuit Active for good.
#[test]
fn a_spotter_whose_participant_is_deleted_no_longer_holds_the_hidden_time() {
    let (mut listener, content, spotter) = pursuit_with_a_named_spotter();
    // The allowed time (5 s from the creation) has run out by 8 s and the
    // living spotter still holds.
    assert_eq!(first_cooldown(&mut listener, 1_150..=8_000), None);
    let held = listener.pursuit_held_cops();
    let deleted = far_traffic_step(&mut listener, &content, held, [spotter].into(), 200_000);
    assert!(deleted.contains(&spotter), "{deleted:?}");
    assert!(listener.players.objects().get(spotter).is_none());
    // The pass at 8.05 s is the first with the participant gone: its walks
    // after 8.0 s run the hidden time down from 4.0 s.
    let cooled = first_cooldown(&mut listener, 8_050..=20_000);
    assert!(
        cooled.is_some_and(|t| (12_000..=12_050).contains(&t)),
        "{cooled:?}"
    );
    let session = &listener.pursuit.session.as_ref().unwrap().0;
    assert_eq!(session.host().spotter(), None);
}

/// Control: a living named spotter keeps the hidden time full, so the
/// pursuit stays out of cooldown long after the allowed time.
// Spec: PUR-ESC-008 (partly: read through the pursuit staying out of cooldown, not the hidden time itself)
#[test]
fn a_living_named_spotter_keeps_the_hidden_time_full() {
    let (mut listener, _, spotter) = pursuit_with_a_named_spotter();
    assert_eq!(first_cooldown(&mut listener, 1_150..=20_000), None);
    let session = &listener.pursuit.session.as_ref().unwrap().0;
    assert_eq!(session.host().spotter(), Some(spotter));
}

/// Control: the spotter's car and actor are deleted while its participant
/// stays (the held cop's departure, as in an early vehicle retirement). The
/// participant lives, so the server keeps the spotter (the client clears it
/// itself: a candidate with no vehicle is skipped); only the client's null
/// report lets the hidden time run down.
// Spec: PUR-VIS-009 (partly: read through the cooldown after the null report, without reading the cleared spotter)
#[test]
fn a_named_spotter_whose_car_alone_goes_holds_until_the_clients_clear() {
    let (mut listener, content, spotter) = pursuit_with_a_named_spotter();
    assert_eq!(first_cooldown(&mut listener, 1_150..=8_000), None);
    let mut held = listener.pursuit_held_cops();
    held.insert(spotter);
    let deleted = far_traffic_step(&mut listener, &content, held, [spotter].into(), 200_000);
    assert!(
        !deleted.is_empty() && !deleted.contains(&spotter),
        "{deleted:?}"
    );
    assert!(!listener.pursuit_cops().contains(&spotter));
    assert!(listener.players.objects().get(spotter).is_some());
    assert_eq!(first_cooldown(&mut listener, 8_050..=14_000), None);
    let session = &listener.pursuit.session.as_ref().unwrap().0;
    assert_eq!(session.host().spotter(), Some(spotter));
    named(&mut listener, 14_000, 0);
    let cooled = first_cooldown(&mut listener, 14_050..=24_000);
    assert!(
        cooled.is_some_and(|t| (18_000..=18_050).contains(&t)),
        "{cooled:?}"
    );
}

/// The clearance line is written only by the pass that commits it: a pass
/// deferred for outbound room logs nothing and keeps the spotter, and its
/// retry logs the clearance once (the visibility reports' rule, LCH-DIA-008;
/// the deferral set-up is `also_lch_dia_008`'s).
#[test]
fn a_deferred_pass_logs_the_spotter_clearance_only_once_committed() {
    let (mut listener, content, racer, cops) = hosted(2);
    trigger_after_smashes(&mut listener, 1_000, cops[0], racer, 4);
    listener.advance_pursuit(1_000).unwrap();
    let mut traffic = listener.traffic_population.take().unwrap();
    let spotter = fill(
        &mut traffic,
        &mut listener.players,
        &content,
        HOST_SELECTOR as u8,
        100,
        1,
    )[0]
    .participant;
    listener.traffic_population = Some(traffic);
    named(&mut listener, 1_100, spotter);
    listener.advance_pursuit(1_100).unwrap();
    assert_eq!(
        listener
            .pursuit
            .session
            .as_ref()
            .unwrap()
            .0
            .host()
            .spotter(),
        Some(spotter)
    );
    let held = listener.pursuit_held_cops();
    let deleted = far_traffic_step(&mut listener, &content, held, [spotter].into(), 200_000);
    assert!(deleted.contains(&spotter), "{deleted:?}");
    // A due publication cannot fit, so this pass will be retried.
    let queued = listener.outbound.entries.front().unwrap().clone();
    while listener.outbound.entries.len() < MAX_PENDING {
        listener.outbound.push_entry(queued.clone());
    }
    // Joining the second officer needs outbound space for the new chase roster.
    sighting(&mut listener, 1_900, cops[1], racer);
    unseen(&mut listener, 1_950, cops[0]);
    let deferred =
        crate::diagnostics::testing::capture(|| listener.advance_pursuit(2_000).unwrap());
    assert_eq!(listener.pursuit.inputs.len(), 2, "the pass was deferred");
    assert_eq!(
        deferred.matches("pursuit spotter cleared").count(),
        0,
        "{deferred}"
    );
    assert_eq!(
        listener
            .pursuit
            .session
            .as_ref()
            .unwrap()
            .0
            .host()
            .spotter(),
        Some(spotter),
        "a deferred pass commits nothing"
    );
    listener.outbound.entries.clear();
    let committed =
        crate::diagnostics::testing::capture(|| listener.advance_pursuit(2_000).unwrap());
    assert!(listener.pursuit.inputs.is_empty());
    assert_eq!(
        committed.matches("pursuit spotter cleared").count(),
        1,
        "{committed}"
    );
    assert_eq!(
        listener
            .pursuit
            .session
            .as_ref()
            .unwrap()
            .0
            .host()
            .spotter(),
        None
    );
}
