// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;

pub(super) fn select(h: &mut Harness, now: u64) -> [u16; 2] {
    h.run(now, vec![h.start_crossing(3)]);
    h.run(now + 100, vec![h.start_crossing(2)]);
    let prompt =
        h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()].area[1];
    h.run(now + 200, vec![logic(START, prompt), logic(START, prompt)]);
    let followed = h.run(now + 300, vec![]);
    // The selected participant's starting and telemetry children precede the
    // Events-scene child and mode-owned creations in this publication.
    followed.created()[..2].try_into().unwrap()
}

pub(super) fn abandon(h: &mut Harness, now: u64) -> Vec<u16> {
    let leave = h.race().logics[&Logic::Leave];
    let mut deleted = h.run(now, vec![logic(LEAVE, leave)]).deleted();
    deleted.extend(h.run(now + 100, vec![]).deleted());
    deleted.extend(h.run(now + 200, vec![h.leave()]).deleted());
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none()
    );
    deleted
}

#[test]
fn selected_children_outlive_the_mode_and_are_replaced_on_reselection() {
    let mut h = Harness::new();
    let first = select(&mut h, 1000);
    let mode = h.race().game_mode;
    let deleted = abandon(&mut h, 2000);
    assert!(deleted.contains(&mode));
    for ghost in first {
        assert!(
            !deleted.contains(&ghost),
            "selection survives mode departure"
        );
        assert!(h.world().get(ghost).is_some());
    }
    // The same selection is cleared and populated again, rather than reusing
    // its children forever or retaining each old generation.
    let second = select(&mut h, 3000);
    for ghost in first {
        assert!(h.world().get(ghost).is_none());
    }
    for ghost in second {
        assert!(h.world().get(ghost).is_some());
    }
    assert_ne!(first, second);
}

#[test]
fn participant_departure_releases_selected_children_after_the_mode_has_left() {
    let mut h = Harness::new();
    let selected = select(&mut h, 1000);
    abandon(&mut h, 2000);
    let mut state = h.listener.event_state.clone();
    let mut players = h.listener.players.clone();
    let mut suspended = h.listener.event_suspended.clone();
    let mut out = Out::default();
    h.listener
        .event_part(
            h.listener.events.as_deref().unwrap(),
            &mut players,
            &mut state,
            &mut suspended,
            h.participant,
            &mut out,
        )
        .unwrap();
    for ghost in selected {
        assert!(out.deleted.contains(&ghost));
        assert!(players.objects().get(ghost).is_none());
    }
    assert!(!state.entries.contains_key(&h.participant));
    let mut again = Out::default();
    h.listener
        .event_part(
            h.listener.events.as_deref().unwrap(),
            &mut players,
            &mut state,
            &mut suspended,
            h.participant,
            &mut again,
        )
        .unwrap();
    assert!(again.deleted.is_empty());
}

#[test]
fn selected_sets_are_isolated_between_client_worlds() {
    let mut first = Harness::new();
    let mut second = Harness::new();
    let first_children = select(&mut first, 1000);
    let second_children = select(&mut second, 1000);
    abandon(&mut first, 2000);
    select(&mut first, 3000);
    assert!(
        first_children
            .iter()
            .all(|&g| first.world().get(g).is_none())
    );
    assert!(
        second_children
            .iter()
            .all(|&g| second.world().get(g).is_some())
    );
    assert_eq!(second.race().phase, Phase::Intro);
}
