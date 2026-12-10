// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The installation pool loads the installation once per test process: a
//! second installation held at the same time is a fork of the first, and it
//! prepares the same events as the loaded one.
use super::*;

/// Two installations held at once: the process loaded once, and both
/// prepare `sprint_race_007` to the same events with the same refusals.
#[test]
fn a_second_installation_held_at_once_is_a_fork_not_a_second_load() {
    let Some(mut first) = installed() else {
        return;
    };
    let Some(mut second) = installed() else {
        unreachable!("the first lease found the game directory");
    };
    assert_eq!(LOADS.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(
        first.roster.iter().map(|e| &e.id).collect::<Vec<_>>(),
        second.roster.iter().map(|e| &e.id).collect::<Vec<_>>()
    );
    assert_eq!(first.generated, second.generated);
    let id = "gameplay/gamemodes/sprint_race_007";
    let (a, b) = (
        first.prepare_unshared(&[id]),
        second.prepare_unshared(&[id]),
    );
    assert_eq!(a.refused(), b.refused());
    let events = |p: &prepare::Prepared| {
        p.contents()
            .map(|c| (c.event().clone(), c.category().to_owned()))
            .collect::<Vec<_>>()
    };
    assert_eq!(events(&a).len(), 1);
    assert!(events(&a) == events(&b));
}
