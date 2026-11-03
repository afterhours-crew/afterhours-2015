// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The race-event row's screenshot (`SCID`) follows the latest committed
//! Kickback screenshot of that event (E1283), as its own retry-safe change.
use super::*;

const EVENT: u64 = 1_761_118_161;

fn screenshot(snapshot: &Snapshot) -> Vec<(u32, u64)> {
    awards::State::load(snapshot)
        .unwrap()
        .events
        .iter()
        .map(|(id, e)| (*id, e.record.screenshot))
        .collect()
}

#[test]
fn a_commit_sets_the_screenshot_and_a_repeat_replaces_it() {
    let fixture = Fixture::new();
    let repo = MemoryRepository::default();
    let who = account(50);
    let other = account(51);
    fixture.initialize(&repo, who);
    let untouched = fixture.initialize(&repo, other);
    commit(
        &repo,
        who,
        &fixture.policy(),
        &completion(101, 0),
        None,
        Timestamp(1),
    )
    .unwrap();
    let finished = repo.snapshot(who).unwrap();
    let paid = (
        Balance::from_snapshot(&finished),
        fixture.earned(&finished),
        fixture.rep(&finished),
    );
    let batch = record_screenshot(&finished, EVENT, 249_017_865)
        .unwrap()
        .unwrap();
    assert_eq!(batch.id, SCREENSHOT_NAMESPACE | finished.generation);
    assert!(!repo.apply(who, &batch, Timestamp(2)).unwrap().replayed);
    // A lost acknowledgement retried with the same batch is answered from
    // history; the same ID again needs no change.
    assert!(repo.apply(who, &batch, Timestamp(3)).unwrap().replayed);
    let first = repo.snapshot(who).unwrap();
    assert_eq!(screenshot(&first), [(1_761_118_161, 249_017_865)]);
    assert_eq!(record_screenshot(&first, EVENT, 249_017_865).unwrap(), None);
    assert!(commit_screenshot(&repo, who, EVENT, 249_017_865, Timestamp(4)).unwrap());
    assert_eq!(repo.snapshot(who).unwrap(), first);
    // A repeat of the event replaces it with the later commit.
    assert!(commit_screenshot(&repo, who, EVENT, 249_017_895, Timestamp(5)).unwrap());
    let second = repo.snapshot(who).unwrap();
    assert_eq!(screenshot(&second), [(1_761_118_161, 249_017_895)]);
    // Rewards and attempts are not touched by the screenshot change.
    assert_eq!(
        (
            Balance::from_snapshot(&second),
            fixture.earned(&second),
            fixture.rep(&second)
        ),
        paid
    );
    assert_eq!(
        awards::State::load(&second).unwrap().events[0].1.attempts,
        1
    );
    assert_eq!(repo.snapshot(other).unwrap(), untouched);
}

#[test]
fn unknown_record_names_and_empty_accounts_change_nothing() {
    let fixture = Fixture::new();
    let repo = MemoryRepository::default();
    let who = account(52);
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
    let before = repo.snapshot(who).unwrap();
    for name in [1_761_118_193, u64::from(u32::MAX) + 1 + EVENT, 0] {
        assert_eq!(record_screenshot(&before, name, 7).unwrap(), None);
        assert!(!commit_screenshot(&repo, who, name, 7, Timestamp(2)).unwrap());
    }
    assert_eq!(record_screenshot(&before, EVENT, 0).unwrap(), None);
    assert_eq!(repo.snapshot(who).unwrap(), before);
    // An account without the awards document is never initialized here.
    let bare = account(53);
    let snapshot = inventory::load(&repo, bare, &fixture.inventory, 1, Timestamp(1)).unwrap();
    assert_eq!(record_screenshot(&snapshot, EVENT, 7).unwrap(), None);
    assert!(!commit_screenshot(&repo, bare, EVENT, 7, Timestamp(2)).unwrap());
    assert_eq!(repo.snapshot(bare).unwrap(), snapshot);
}

#[test]
fn a_stale_prepared_change_conflicts_and_the_commit_retries_on_the_newer_state() {
    let fixture = Fixture::new();
    let repo = MemoryRepository::default();
    let who = account(54);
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
    let stale = repo.snapshot(who).unwrap();
    let prepared = record_screenshot(&stale, EVENT, 11).unwrap().unwrap();
    // Another finish commits first; the prepared change no longer applies.
    commit(
        &repo,
        who,
        &fixture.policy(),
        &completion(102, 1),
        None,
        Timestamp(2),
    )
    .unwrap();
    assert_eq!(
        repo.apply(who, &prepared, Timestamp(3)),
        Err(nfs_storage::Error::Conflict)
    );
    assert!(commit_screenshot(&repo, who, EVENT, 11, Timestamp(4)).unwrap());
    let after = repo.snapshot(who).unwrap();
    assert_eq!(screenshot(&after), [(1_761_118_161, 11)]);
    assert_eq!(awards::State::load(&after).unwrap().events[0].1.attempts, 2);
}

#[test]
fn the_screenshot_survives_a_restart() {
    let fixture = Fixture::new();
    let path = std::env::temp_dir().join(format!(
        "nfs-event-screenshot-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let who = account(55);
    let expected;
    {
        let repo = SqliteRepository::open_owned_directory(&path).unwrap();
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
        assert!(commit_screenshot(&repo, who, EVENT, 249_018_089, Timestamp(2)).unwrap());
        expected = repo.snapshot(who).unwrap();
    }
    {
        let repo = SqliteRepository::open_owned_directory(&path).unwrap();
        repo.open(who).unwrap();
        let reopened = repo.snapshot(who).unwrap();
        assert_eq!(reopened, expected);
        assert_eq!(screenshot(&reopened), [(1_761_118_161, 249_018_089)]);
        // The same commit after the restart changes nothing.
        assert!(commit_screenshot(&repo, who, EVENT, 249_018_089, Timestamp(3)).unwrap());
        assert_eq!(repo.snapshot(who).unwrap(), expected);
    }
    std::fs::remove_dir_all(path).unwrap();
}

/// E1285: every collected spot's menu record (`COLE`) and every completed
/// activity's (`ACTI`) carries the ID of the snapshot the client committed
/// under its key (`2053/8` NAME = the collectible key, ST 2/3/4/6); the
/// commit sets it on the record the completion created, once, and leaves
/// race events alone.
#[test]
fn a_collected_spots_record_takes_the_snapshot_committed_under_its_key() {
    const SPOT: u32 = 3_037_363_975;
    let fixture = Fixture::new();
    let repo = MemoryRepository::default();
    let who = account(56);
    fixture.initialize(&repo, who);
    let snapshot = repo.snapshot(who).unwrap();
    // No record yet: an unknown name changes nothing.
    assert_eq!(
        record_screenshot(&snapshot, u64::from(SPOT), 249_035_078).unwrap(),
        None
    );
    let catalog = InventoryCatalog::new([], vec![]).unwrap();
    let collected = crate::collectibles::collect(&snapshot, &catalog, SPOT, Default::default())
        .unwrap()
        .unwrap();
    repo.apply(who, &collected, Timestamp(2)).unwrap();
    assert!(commit_screenshot(&repo, who, u64::from(SPOT), 249_035_078, Timestamp(3)).unwrap());
    let after = repo.snapshot(who).unwrap();
    let state = awards::State::load(&after).unwrap();
    assert_eq!(
        state.collectibles[&SPOT],
        awards::Record {
            name: SPOT.to_string(),
            screenshot: 249_035_078,
            modified: 0
        }
    );
    assert!(state.events.is_empty());
    // The same commit again needs no change.
    assert!(commit_screenshot(&repo, who, u64::from(SPOT), 249_035_078, Timestamp(4)).unwrap());
    assert_eq!(repo.snapshot(who).unwrap(), after);
}
