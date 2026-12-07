// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nfs_services::user_settings::{
    Change, Error, MAX_ENTRIES, Session, Settings, Store, body_limits, frame_limits,
};
use nfs_storage::AccountId;
use std::{
    path::PathBuf,
    sync::{
        Arc, Barrier,
        atomic::{AtomicU64, Ordering},
    },
};
struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        Self::with_stamp(stamp)
    }
    fn with_stamp(stamp: u128) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "settings-service-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn account(n: u8) -> AccountId {
    AccountId::from_owned_config([n; 16]).unwrap()
}
fn store(root: &Root, n: u8) -> Store {
    Store::open(Settings::default(), Some((root.0.clone(), account(n)))).unwrap()
}
fn change(key: &[u8], n: u32) -> Change {
    Change::Preferences(vec![(key.to_vec(), n)], vec![])
}

#[test]
fn coincident_fixture_clocks_preserve_separate_settings_and_cleanup() {
    let first = Root::with_stamp(0);
    let second = Root::with_stamp(0);
    let one = store(&first, 1);
    let two = store(&second, 1);
    one.apply(&change(b"fixture", 1)).unwrap();
    two.apply(&change(b"fixture", 2)).unwrap();
    assert_eq!(
        one.current().unwrap().integers,
        vec![(b"fixture".to_vec(), 1)]
    );
    drop(one);
    drop(first);
    assert_eq!(
        two.current().unwrap().integers,
        vec![(b"fixture".to_vec(), 2)]
    );
}

fn save(value: &[u8]) -> Vec<u8> {
    let body = nfs_protocol::util::UserSettingsSaveRequest {
        key: Some(b"option"),
        data: Some(value),
        user_id: Some(0),
        ..Default::default()
    }
    .encode(body_limits())
    .unwrap();
    nfs_fire2::encode(
        nfs_fire2::Frame {
            fields: nfs_fire2::Fields {
                routing_a: 9,
                routing_b: 11,
                ..Default::default()
            },
            metadata: &[],
            body: &body,
        },
        frame_limits(),
    )
    .unwrap()
}

#[test]
fn separate_connections_merge_keys_and_restart_without_lost_updates() {
    let root = Root::new();
    let first = store(&root, 1);
    let second = store(&root, 1);
    let stale_first = first.current().unwrap();
    let stale_second = second.current().unwrap();
    assert_eq!(stale_first, stale_second);
    let barrier = Arc::new(Barrier::new(2));
    let gate = barrier.clone();
    let worker = std::thread::spawn(move || {
        gate.wait();
        first.apply(&change(b"one", 1)).unwrap();
    });
    barrier.wait();
    second.apply(&change(b"two", 2)).unwrap();
    worker.join().unwrap();
    let restarted = store(&root, 1);
    let mut values = restarted.current().unwrap().integers;
    values.sort();
    assert_eq!(values, vec![(b"one".to_vec(), 1), (b"two".to_vec(), 2)]);
    restarted.apply(&change(b"one", 3)).unwrap();
    assert_eq!(
        second
            .current()
            .unwrap()
            .integers
            .iter()
            .find(|(k, _)| k == b"one")
            .unwrap()
            .1,
        3
    );
    assert!(store(&root, 2).current().unwrap().integers.is_empty());
}

#[test]
fn failed_or_partial_delta_does_not_modify_state() {
    let root = Root::new();
    let store = store(&root, 1);
    store.apply(&change(b"original", 9)).unwrap();
    let before = store.current().unwrap();
    let invalid = Change::Preferences(vec![(b"original".to_vec(), 2), (vec![], 3)], vec![]);
    assert_eq!(store.apply(&invalid), Err(Error::Config));
    assert_eq!(store.current().unwrap(), before);
    let mut full = Settings {
        integers: (0..MAX_ENTRIES)
            .map(|n| (format!("k{n}").into_bytes(), 0))
            .collect(),
        ..Default::default()
    };
    let snapshot = full.clone();
    assert_eq!(
        Change::Preferences(vec![(b"k0".to_vec(), 1), (b"overflow".to_vec(), 1)], vec![])
            .apply(&mut full),
        Err(Error::Bounds)
    );
    assert_eq!(full, snapshot);
    let path = nfs_storage::settings::Repository::open_owned_directory(&root.0)
        .unwrap()
        .path(account(1));
    let moved = path.with_extension("backup");
    std::fs::rename(&path, &moved).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert_eq!(store.apply(&change(b"original", 1)), Err(Error::Storage));
    std::fs::remove_dir(&path).unwrap();
    std::fs::rename(moved, path).unwrap();
    assert_eq!(store.current().unwrap(), before);
}

#[test]
fn durable_save_survives_lost_reply_and_identical_retry_does_not_rewrite() {
    let root = Root::new();
    let store = store(&root, 1);
    let mut session = Session::new(123, store.current().unwrap()).unwrap();
    session.reply(&save(b"new")).unwrap().unwrap();
    let durable = store.apply(&session.pending().unwrap()).unwrap();
    session.refresh(durable.clone()).unwrap();
    // Network output fails after commit. The success may be lost, the save is not.
    session.abort();
    drop(session);
    let repo = nfs_storage::settings::Repository::open_owned_directory(&root.0).unwrap();
    let before = repo.read(account(1)).unwrap().unwrap();
    let mut retry = Session::new(123, store.current().unwrap()).unwrap();
    retry.reply(&save(b"new")).unwrap().unwrap();
    assert_eq!(store.apply(&retry.pending().unwrap()).unwrap(), durable);
    assert_eq!(repo.read(account(1)).unwrap().unwrap(), before);
}

#[test]
fn malformed_frames_and_pending_request_cannot_publish_changes() {
    let wire = save(b"valid");
    for end in 0..wire.len() {
        let mut session = Session::new(123, Settings::default()).unwrap();
        assert!(session.reply(&wire[..end]).is_err());
        assert_eq!(session.pending(), None);
    }
    let mut session = Session::new(123, Settings::default()).unwrap();
    assert!(
        session
            .reply(&[wire.clone(), wire.clone()].concat())
            .is_err()
    );
    session.reply(&wire).unwrap().unwrap();
    assert_eq!(session.reply(&wire), Err(Error::Phase));
    assert_eq!(session.pending(), None);
    assert!(Session::new(0, Settings::default()).is_err());
    let mut value = Settings::default().to_json();
    value["strings"] = serde_json::json!([[{"hex":"éé"}, "x"]]);
    assert_eq!(Settings::from_json(&value), Err(Error::Config));
}

fn read_option() -> Vec<u8> {
    let body = nfs_protocol::util::UserSettingsLoadRequest {
        key: Some(b"option"),
        user_id: Some(0),
        ..Default::default()
    }
    .encode(body_limits())
    .unwrap();
    nfs_fire2::encode(
        nfs_fire2::Frame {
            fields: nfs_fire2::Fields {
                routing_a: 9,
                routing_b: 10,
                correlation: 6,
                ..Default::default()
            },
            metadata: &[],
            body: &body,
        },
        frame_limits(),
    )
    .unwrap()
}

#[path = "../../../tools/specs/steps.rs"]
mod steps;

// Executes: MNU-SET-001
// Spec: MNU-SET-001
#[test]
fn executes_mnu_set_001() {
    let mut loaded = Vec::new();
    let mut missing = Vec::new();
    steps::run(
        include_str!("../../../specs/menu/player-settings.feature"),
        "MNU-SET-001",
        Root::new,
        |world, keyword, step| {
            match (keyword, step) {
                ("Given", "two local drivers have independent settings stores") => {
                    assert!(store(world, 1).current().unwrap().strings.is_empty());
                    assert!(store(world, 2).current().unwrap().strings.is_empty());
                }
                (
                    "When",
                    "the first driver saves a setting and both drivers open fresh sessions",
                ) => {
                    let first = store(world, 1);
                    let mut session = Session::new(101, first.current().unwrap()).unwrap();
                    session.reply(&save(b"custom")).unwrap().unwrap();
                    let next = first.apply(&session.pending().unwrap()).unwrap();
                    session.refresh(next).unwrap();
                    for (n, reply) in [(1, &mut loaded), (2, &mut missing)] {
                        let fresh = store(world, n);
                        let mut reopened =
                            Session::new(100 + i64::from(n), fresh.current().unwrap()).unwrap();
                        *reply = reopened.reply(&read_option()).unwrap().unwrap();
                    }
                }
                ("Then", "reading the key returns the saved value to the first driver") => {
                    let d = nfs_fire2::decode(&loaded, frame_limits()).unwrap().unwrap();
                    let v = nfs_protocol::util::UserSettingsResponse::decode(
                        d.frame.body,
                        body_limits(),
                    )
                    .unwrap();
                    assert_eq!(
                        (v.key, v.data),
                        (Some(b"option".as_slice()), Some(b"custom".as_slice()))
                    );
                }
                (
                    "Then",
                    "the other driver receives the record-not-found error for the same key",
                ) => {
                    let d = nfs_fire2::decode(
                        &missing,
                        nfs_fire2::Limits::new(128, nfs_services::ERROR_METADATA_BYTES, 0).unwrap(),
                    )
                    .unwrap()
                    .unwrap();
                    assert_eq!(d.frame.fields.category, 3);
                    assert_eq!(
                        nfs_protocol::metadata::Fire2Metadata::decode(
                            d.frame.metadata,
                            body_limits()
                        )
                        .unwrap()
                        .error_code,
                        Some(nfs_protocol::metadata::UTIL_USS_RECORD_NOT_FOUND)
                    );
                }
                _ => return false,
            }
            true
        },
    );
}
