// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The repository answers any batch whose ID it has recorded from history,
//! whatever its operations. Two features prepared against one generation must
//! therefore never share a retry key: the later one must conflict and be
//! prepared again, not be told it was applied.
use super::*;

const NARRATIVE: u32 = 3_196_290_035;

fn standard() -> std::collections::BTreeMap<u32, u32> {
    std::collections::BTreeMap::from([(NARRATIVE, 1_761_118_161)])
}

#[test]
fn a_screenshot_change_after_a_map_point_at_its_generation_conflicts() {
    let fixture = Fixture::new();
    let repo = MemoryRepository::default();
    let who = account(60);
    fixture.initialize(&repo, who);
    commit(
        &repo,
        who,
        &fixture.policy(),
        &completion(101, 0),
        None,
        Timestamp(1),
    )
    .unwrap();
    let at = repo.snapshot(who).unwrap();
    let screenshot = record_screenshot(&at, 1_761_118_161, 77).unwrap().unwrap();
    let point = crate::map_points::mark(&at, 9).unwrap().unwrap();
    assert!(!repo.apply(who, &point, Timestamp(2)).unwrap().replayed);
    assert_eq!(
        repo.apply(who, &screenshot, Timestamp(3)),
        Err(nfs_storage::Error::Conflict),
        "the stale screenshot change is refused, not replayed"
    );
    // Prepared again at the new generation, it applies.
    assert!(commit_screenshot(&repo, who, 1_761_118_161, 77, Timestamp(4)).unwrap());
    let state = awards::State::load(&repo.snapshot(who).unwrap()).unwrap();
    assert_eq!(state.events[0].1.record.screenshot, 77);
}

#[test]
fn a_narrative_fold_after_a_message_at_its_generation_conflicts() {
    let fixture = Fixture::new();
    let repo = MemoryRepository::default();
    let who = account(61);
    fixture.initialize(&repo, who);
    let mut legacy = completion(101, 0);
    legacy.event_id = NARRATIVE;
    commit(&repo, who, &fixture.policy(), &legacy, None, Timestamp(1)).unwrap();
    let at = repo.snapshot(who).unwrap();
    let fold = fold_narrative(&at, &standard()).unwrap().unwrap();
    let message = crate::messages::append(&at, crate::messages::STATIC, 71)
        .unwrap()
        .unwrap();
    assert!(!repo.apply(who, &message, Timestamp(2)).unwrap().replayed);
    assert_eq!(
        repo.apply(who, &fold, Timestamp(3)),
        Err(nfs_storage::Error::Conflict),
        "the stale fold is refused, not replayed"
    );
    let folded = normalize_narrative(
        &repo,
        who,
        &standard(),
        repo.snapshot(who).unwrap(),
        Timestamp(4),
    )
    .unwrap();
    assert_eq!(
        awards::State::load(&folded).unwrap().events[0].0,
        1_761_118_161
    );
}

/// Saves written by the build that keyed the fold with `1 << 53` and the
/// screenshot with `1 << 52` (the messages' and map points' namespaces). The
/// repository replays a recorded ID only; these features recompute their
/// change from the current rows, and every other feature keys by the current
/// generation, which is past any recorded one. So an old receipt is neither
/// applied twice nor mistaken for a later write.
#[test]
fn receipts_written_under_the_old_keys_stay_harmless() {
    let fixture = Fixture::new();
    let repo = MemoryRepository::default();
    let who = account(62);
    fixture.initialize(&repo, who);
    let mut legacy = completion(101, 0);
    legacy.event_id = NARRATIVE;
    commit(&repo, who, &fixture.policy(), &legacy, None, Timestamp(1)).unwrap();
    // The old build's fold and screenshot batches, as recorded in its history.
    let at = repo.snapshot(who).unwrap();
    let mut old_fold = fold_narrative(&at, &standard()).unwrap().unwrap();
    old_fold.id = (1 << 53) | at.generation;
    assert!(!repo.apply(who, &old_fold, Timestamp(2)).unwrap().replayed);
    let at = repo.snapshot(who).unwrap();
    let mut old_shot = record_screenshot(&at, 1_761_118_161, 77).unwrap().unwrap();
    old_shot.id = (1 << 52) | at.generation;
    assert!(!repo.apply(who, &old_shot, Timestamp(3)).unwrap().replayed);
    let upgraded = repo.snapshot(who).unwrap();
    // A retry of either old batch is answered from history and changes nothing.
    assert!(repo.apply(who, &old_fold, Timestamp(4)).unwrap().replayed);
    assert!(repo.apply(who, &old_shot, Timestamp(4)).unwrap().replayed);
    assert_eq!(repo.snapshot(who).unwrap(), upgraded);
    // The new keys find nothing left to do.
    assert_eq!(fold_narrative(&upgraded, &standard()).unwrap(), None);
    assert_eq!(
        record_screenshot(&upgraded, 1_761_118_161, 77).unwrap(),
        None
    );
    assert!(commit_screenshot(&repo, who, 1_761_118_161, 77, Timestamp(5)).unwrap());
    assert_eq!(repo.snapshot(who).unwrap(), upgraded);
    // Messages and map points now write at later generations under their
    // own keys and are applied, not replayed from the old receipts.
    let message = crate::messages::append(&upgraded, crate::messages::STATIC, 71)
        .unwrap()
        .unwrap();
    assert!(message.id != old_fold.id && message.id != old_shot.id);
    assert!(!repo.apply(who, &message, Timestamp(6)).unwrap().replayed);
    let next = repo.snapshot(who).unwrap();
    let point = crate::map_points::mark(&next, 9).unwrap().unwrap();
    assert!(point.id != old_fold.id && point.id != old_shot.id);
    assert!(!repo.apply(who, &point, Timestamp(7)).unwrap().replayed);
    // The next screenshot of the event uses the new key and applies.
    assert!(commit_screenshot(&repo, who, 1_761_118_161, 78, Timestamp(8)).unwrap());
    let state = awards::State::load(&repo.snapshot(who).unwrap()).unwrap();
    assert_eq!(
        (state.events[0].0, state.events[0].1.record.screenshot),
        (1_761_118_161, 78)
    );
}
