// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The per-process memo of event preparation: an id list is prepared once
//! per test process, and the shared result is the preparation an
//! installation makes on its own reader.
use super::*;
use std::sync::atomic::Ordering::SeqCst;

/// One id list prepared twice in the process is prepared once: the second
/// call shares the first call's result, and that result holds the same
/// events with the same refusals as a preparation without the memo.
#[test]
fn an_id_list_prepared_twice_in_the_process_is_prepared_once() {
    let Some(mut installed) = installed() else {
        return;
    };
    // A list of this test's own: the last two sprints, in reverse roster order.
    let family = installed.family(crate::event_logic::request::SPRINT_MODE);
    let ids = [
        family[family.len() - 1].as_str(),
        family[family.len() - 2].as_str(),
    ];
    let first = installed.prepare(&ids);
    let second = installed.prepare(&ids);
    assert!(
        Arc::ptr_eq(&first, &second),
        "the second call shares the first result"
    );
    let key = ids.map(str::to_owned).to_vec();
    let runs = prepared()
        .get(&key)
        .expect("the list is in the memo")
        .runs
        .load(SeqCst);
    assert_eq!(runs, 1);
    let fresh = installed.prepare_unshared(&ids);
    assert_eq!(first.refused(), fresh.refused());
    let events = |p: &prepare::Prepared| {
        p.contents()
            .map(|c| (c.event().clone(), c.category().to_owned()))
            .collect::<Vec<_>>()
    };
    assert_eq!(events(&first).len(), 2);
    assert!(events(&first) == events(&fresh));
}
