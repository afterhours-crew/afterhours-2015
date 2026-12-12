// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Who the police location map lists (issue #409 minimap): the live
//! pursuit's cops, through its cooldown; the map's updates and their
//! cadence are the world's (`Players::sync_police_locations`).

use super::*;

/// The participants the police map would list now. Queued frame entries
/// hold the map back, as they do the rival map, so they are cleared first.
fn listed(listener: &mut PlayerListener) -> Vec<u16> {
    listener.outbound.entries.clear();
    listener
        .police_locations(&listener.players)
        .unwrap()
        .expect("no frame entries queued")
        .into_iter()
        .map(|(participant, _)| participant)
        .collect()
}

// Spec: PUR-HUD-MAP-002
// Spec: PUR-HUD-MAP-001 (partly: which cops are fed to the map; the recorded update is the world's test)
// Spec: PUR-HUD-MAP-003 (partly: which cops are fed to the map; the recorded update is the world's test)
#[test]
fn the_police_map_lists_the_pursuits_cops_through_the_cooldown_until_the_pursuit_ends() {
    let (mut listener, _, pursued, cops) = hosted(2);
    let (chaser, other) = (cops[0], cops[1]);
    assert!(listed(&mut listener).is_empty(), "no pursuit");
    trigger_after_smashes(&mut listener, 1_000, chaser, pursued, 4);
    listener.advance_pursuit(1_050).unwrap();
    assert_eq!(session(&listener).chasing(), &BTreeSet::from([chaser]));
    // The cop on the CopMap is listed. The other cop drives a car of the
    // same traffic and differs in one fact, the pursuit does not name it.
    assert!(listener.pursuit_cops().contains(&other));
    assert_eq!(listed(&mut listener), vec![chaser]);
    unseen(&mut listener, 2_000, chaser);
    let mut cooled = false;
    for t in (2_000..=40_000).step_by(50) {
        listener.advance_pursuit(t).unwrap();
        if session(&listener).state() == crate::pursuit::State::Cooldown {
            cooled = true;
            break;
        }
    }
    assert!(cooled, "a cooldown");
    // The cooldown takes the cop off the CopMap and keeps it listed.
    assert!(session(&listener).chasing().is_empty());
    assert_eq!(session(&listener).hidden_map(), &BTreeSet::from([chaser]));
    assert_eq!(listed(&mut listener), vec![chaser]);
    // The pursuit ends (the garage entry's abandon): nobody is listed,
    // while the cop keeps its car.
    listener.abandon_pursuit().unwrap();
    assert!(listener.pursuit_cops().contains(&chaser));
    assert!(listed(&mut listener).is_empty());
}
