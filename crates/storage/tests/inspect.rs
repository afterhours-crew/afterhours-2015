// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use nfs_storage::{
    AccountId, Batch, DefinitionGuid, Error, GarageSlots, InventoryRepository, ItemId, ItemRecord,
    Op, SqliteRepository, Timestamp,
    account::{Document, Kind, Repository},
    records::{Repository as _, SqliteRecords, Summary, UnixMicros},
    tables::{Row, Table, Value},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "inspect-storage-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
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
fn item(id: u64) -> ItemRecord {
    ItemRecord {
        id: ItemId::new(id).unwrap(),
        definition: DefinitionGuid([id as u8; 16]),
        owner: None,
        state: 2,
        buy_price: 0,
        sell_price: 0,
        default_items: vec![],
        sub_items: vec![],
        derived: vec![],
    }
}
fn counter(value: u64) -> Op {
    Op::SetTable(
        1,
        Table {
            rows: BTreeMap::from([(0, Row::from([(0, Value::Int(value as i32))]))]),
        },
    )
}
/// A fully initialized store: every domain, one car in the primary slot, a
/// table and one livery record. Every writer connection is closed afterwards.
fn populated(root: &Path, a: AccountId) -> SqliteRepository {
    let documents: Vec<_> = Kind::ALL
        .into_iter()
        .map(|kind| {
            (
                kind,
                Document {
                    revision: 1,
                    bytes: format!("{kind:?}").into_bytes(),
                },
            )
        })
        .collect();
    let batch = Batch {
        id: 1,
        expected_generation: 0,
        ops: vec![
            Op::Insert(item(7)),
            Op::SetGarage(GarageSlots([
                Some(ItemId::new(7).unwrap()),
                None,
                None,
                None,
                None,
            ])),
            counter(1),
        ],
    };
    Repository::open_owned_directory(root)
        .unwrap()
        .initialize_fresh(a, &documents, &batch, Timestamp(1_760_000_000_000))
        .unwrap();
    let repo = SqliteRepository::open_owned_directory(root).unwrap();
    SqliteRecords(repo.clone())
        .put(
            a,
            "wrap-1",
            "application/octet-stream",
            &[9; 300],
            UnixMicros(5),
        )
        .unwrap();
    repo
}
fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

#[test]
fn inspection_reads_every_domain_in_one_view_and_never_writes_the_database() {
    let root = Root::new();
    let a = account(1);
    let writer = populated(&root.0, a);
    let path = writer.path(a);
    let before = std::fs::read(&path).unwrap();
    let reader = SqliteRepository::open_existing_directory(&root.0).unwrap();
    let view = reader.inspect(a).unwrap();
    assert_eq!(view.schema_version, nfs_storage::sqlite::VERSION);
    assert_eq!(view.file_bytes, before.len() as u64);
    assert_eq!(view.snapshot.generation, 1);
    assert_eq!(view.snapshot.updated_at, Timestamp(1_760_000_000_000));
    assert_eq!(view.snapshot.items.len(), 1);
    assert_eq!(view.documents.len(), Kind::ALL.len());
    assert_eq!(view.documents[&Kind::Identity].revision, 1);
    assert_eq!(view.documents[&Kind::Settings].bytes, b"Settings");
    assert_eq!(
        view.livery,
        Summary {
            records: 1,
            bytes: 300
        }
    );
    assert_eq!(reader.inspect(a).unwrap(), view, "repeatable");
    // The database file is byte-for-byte unchanged and no log frame exists.
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let wal = sidecar(&path, "-wal");
    assert_eq!(std::fs::metadata(&wal).map_or(0, |m| m.len()), 0);
    assert_eq!(view.snapshot, writer.snapshot(a).unwrap());
    // The writer keeps working after a reader left its sidecar files behind.
    writer
        .apply(
            a,
            &Batch {
                id: 2,
                expected_generation: 1,
                ops: vec![counter(2)],
            },
            Timestamp(1_760_000_000_001),
        )
        .unwrap();
    assert_eq!(reader.inspect(a).unwrap().snapshot.generation, 2);
}

#[test]
fn absent_stores_are_refused_without_creating_anything() {
    let root = Root::new();
    let missing = root.0.join("missing");
    assert_eq!(
        SqliteRepository::open_existing_directory(&missing).err(),
        Some(Error::Absent)
    );
    assert!(!missing.exists());
    let reader = SqliteRepository::open_existing_directory(&root.0).unwrap();
    assert_eq!(reader.inspect(account(1)), Err(Error::Absent));
    assert_eq!(std::fs::read_dir(&root.0).unwrap().count(), 0);
    std::fs::write(&missing, b"not a directory").unwrap();
    assert_eq!(
        SqliteRepository::open_existing_directory(&missing).err(),
        Some(Error::Config)
    );
}

#[test]
fn other_accounts_schema_versions_damage_and_oversized_files_are_refused() {
    let root = Root::new();
    let a = account(1);
    let repo = populated(&root.0, a);
    let reader = SqliteRepository::open_existing_directory(&root.0).unwrap();
    // A copy under another account's name is not that account's store.
    std::fs::copy(repo.path(a), repo.path(account(2))).unwrap();
    assert_eq!(reader.inspect(account(2)), Err(Error::Identity));
    // A newer schema is never read as the current one.
    let newer = account(3);
    std::fs::copy(repo.path(a), repo.path(newer)).unwrap();
    let conn = rusqlite::Connection::open(repo.path(newer)).unwrap();
    conn.execute("UPDATE meta SET account=?1", [newer.bytes().as_slice()])
        .unwrap();
    assert_eq!(reader.inspect(newer).unwrap().snapshot.generation, 1);
    conn.execute_batch("PRAGMA user_version=7;").unwrap();
    drop(conn);
    assert_eq!(reader.inspect(newer), Err(Error::Version));
    // Garbage and oversized files fail closed.
    std::fs::write(repo.path(account(4)), vec![0x5a; 8192]).unwrap();
    assert_eq!(
        reader.inspect(account(4)),
        Err(Error::Database(
            nfs_storage::model::DatabaseFault::InvalidFile
        ))
    );
    let large = std::fs::File::create(repo.path(account(5))).unwrap();
    large.set_len(128 * 1024 * 1024 + 1).unwrap();
    drop(large);
    assert_eq!(reader.inspect(account(5)), Err(Error::Config));
    assert_eq!(reader.inspect(a).unwrap().snapshot.generation, 1);
}

#[test]
fn a_concurrent_writer_never_tears_or_blocks_the_view() {
    let root = Root::new();
    let a = account(1);
    let repo = populated(&root.0, a);
    let reader = SqliteRepository::open_existing_directory(&root.0).unwrap();
    // An open, uncommitted write transaction is invisible and does not block.
    let raw = rusqlite::Connection::open(repo.path(a)).unwrap();
    raw.execute_batch("BEGIN IMMEDIATE; UPDATE meta SET generation=generation+100;")
        .unwrap();
    let started = Instant::now();
    assert_eq!(reader.inspect(a).unwrap().snapshot.generation, 1);
    assert!(started.elapsed() < Duration::from_secs(1));
    raw.execute_batch("COMMIT;").unwrap();
    assert_eq!(reader.inspect(a).unwrap().snapshot.generation, 101);
    raw.execute_batch("UPDATE meta SET generation=1;").unwrap();
    drop(raw);
    // Every view taken during a stream of commits is one committed state:
    // the counter table always equals the generation that wrote it.
    let writer = std::thread::spawn({
        let repo = repo.clone();
        move || {
            for generation in 1..120u64 {
                repo.apply(
                    a,
                    &Batch {
                        id: generation + 1,
                        expected_generation: generation,
                        ops: vec![counter(generation + 1)],
                    },
                    Timestamp(generation),
                )
                .unwrap();
            }
        }
    });
    let mut views = 0;
    while !writer.is_finished() || views == 0 {
        let view = reader.inspect(a).unwrap();
        let stored = &view.snapshot.tables[&1].rows[&0][&0];
        assert_eq!(*stored, Value::Int(view.snapshot.generation as i32));
        views += 1;
    }
    writer.join().unwrap();
    assert_eq!(reader.inspect(a).unwrap().snapshot.generation, 120);
}

#[test]
fn an_exclusive_lock_is_waited_for_only_within_the_busy_bound() {
    let root = Root::new();
    let a = account(1);
    let repo = populated(&root.0, a);
    let reader = SqliteRepository::open_existing_directory(&root.0).unwrap();
    let raw = rusqlite::Connection::open(repo.path(a)).unwrap();
    raw.execute_batch(
        "PRAGMA locking_mode=EXCLUSIVE; BEGIN EXCLUSIVE; UPDATE meta SET generation=generation;",
    )
    .unwrap();
    let started = Instant::now();
    assert_eq!(reader.inspect(a), Err(Error::Busy));
    let waited = started.elapsed();
    assert!(waited >= Duration::from_millis(500), "{waited:?}");
    assert!(waited < Duration::from_secs(10), "{waited:?}");
    raw.execute_batch("COMMIT; PRAGMA locking_mode=NORMAL;")
        .unwrap();
    drop(raw);
    assert_eq!(reader.inspect(a).unwrap().snapshot.generation, 1);
}

#[cfg(unix)]
#[test]
fn a_linked_database_file_is_refused() {
    let root = Root::new();
    let a = account(1);
    let repo = populated(&root.0, a);
    std::os::unix::fs::symlink(repo.path(a), repo.path(account(2))).unwrap();
    let reader = SqliteRepository::open_existing_directory(&root.0).unwrap();
    assert_eq!(reader.inspect(account(2)), Err(Error::Config));
}

/// Rewrite a populated store into an older schema, as the older server left
/// it, then leave it in rollback-journal mode so its main file holds every
/// committed page and its bytes can be compared.
fn downgrade(path: &Path, sql: &str) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch(sql).unwrap();
    let mode: String = conn
        .query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "delete");
}
const V5: &str = "ALTER TABLE batch DROP COLUMN note; PRAGMA user_version=5;";
const V4: &str =
    "ALTER TABLE batch DROP COLUMN note; DROP TABLE livery_record; PRAGMA user_version=4;";
fn user_version(path: &Path) -> i64 {
    rusqlite::Connection::open(path)
        .unwrap()
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap()
}

/// A version-5 store (the schema before the batch note) is read as it is:
/// the same domains as the current schema, its own version reported, and not
/// one byte of the file written. A writer migrates it once through account
/// open's chain; a second migration finds the current schema. Version 4
/// lacks the record domain an inspection reports and stays refused
/// read-only, unchanged.
#[test]
fn a_version_5_store_is_inspected_unchanged_and_a_writer_migrates_it_once() {
    let root = Root::new();
    let a = account(1);
    let repo = populated(&root.0, a);
    let current = repo.inspect(a).unwrap();
    assert_eq!(current.schema_version, nfs_storage::sqlite::VERSION);
    downgrade(&repo.path(a), V5);
    let bytes = std::fs::read(repo.path(a)).unwrap();
    let reader = SqliteRepository::open_existing_directory(&root.0).unwrap();
    let old = reader.inspect(a).unwrap();
    assert_eq!(old.schema_version, 5);
    assert_eq!(old.snapshot, current.snapshot);
    assert_eq!(old.documents, current.documents);
    assert_eq!(
        (old.livery, old.screenshots),
        (current.livery, current.screenshots)
    );
    assert_eq!(std::fs::read(repo.path(a)).unwrap(), bytes);
    assert!(!sidecar(&repo.path(a), "-journal").exists());
    // Paths that write the current schema still refuse it until migrated.
    assert_eq!(repo.snapshot(a), Err(Error::Version));
    assert_eq!(std::fs::read(repo.path(a)).unwrap(), bytes);
    let lease = repo.writer_lease(a).unwrap();
    assert_eq!(repo.migrate(&lease), Ok(5));
    assert_eq!(user_version(&repo.path(a)), nfs_storage::sqlite::VERSION);
    let migrated = reader.inspect(a).unwrap();
    assert_eq!(migrated.schema_version, nfs_storage::sqlite::VERSION);
    assert_eq!(migrated.snapshot, current.snapshot);
    assert_eq!(migrated.documents, current.documents);
    assert_eq!(repo.snapshot(a).unwrap(), current.snapshot);
    assert_eq!(
        repo.migrate(&lease),
        Ok(nfs_storage::sqlite::VERSION),
        "a second migration finds the current schema"
    );
    assert_eq!(reader.inspect(a).unwrap(), migrated);
    drop(lease);

    let b = account(2);
    populated(&root.0, b);
    downgrade(&repo.path(b), V4);
    let bytes = std::fs::read(repo.path(b)).unwrap();
    assert_eq!(reader.inspect(b), Err(Error::Version));
    assert_eq!(std::fs::read(repo.path(b)).unwrap(), bytes);
    assert_eq!(user_version(&repo.path(b)), 4);
}

/// The journal mode in a save's header (bytes 18 and 19: 1 rollback
/// journal, 2 WAL).
fn header_mode(path: &Path) -> [u8; 2] {
    let bytes = std::fs::read(path).unwrap();
    [bytes[18], bytes[19]]
}
fn siblings(path: &Path) -> Vec<&'static str> {
    ["-wal", "-shm", "-journal"]
        .into_iter()
        .filter(|s| sidecar(path, s).exists())
        .collect()
}

/// Regression (E1288 requalification bundle step): an offline migration
/// keeps a rollback-journal save in rollback-journal mode, one
/// self-contained file. A fresh read-only connection reads the migrated
/// schema and contents without creating `-wal`/`-shm` siblings, which a
/// read-only opener of a WAL file needs and which another process can hold.
/// Account open still switches the store to WAL afterwards.
#[test]
fn a_migration_keeps_a_rollback_journal_save_self_contained_until_account_open() {
    let root = Root::new();
    let a = account(1);
    let repo = populated(&root.0, a);
    let current = repo.inspect(a).unwrap();
    let path = repo.path(a);
    downgrade(&path, V5);
    assert_eq!(header_mode(&path), [1, 1]);
    let lease = repo.writer_lease(a).unwrap();
    assert_eq!(repo.migrate(&lease), Ok(5));
    drop(lease);
    assert_eq!(
        header_mode(&path),
        [1, 1],
        "migration keeps the journal mode"
    );
    assert_eq!(siblings(&path), Vec::<&str>::new());
    {
        let conn = rusqlite::Connection::open_with_flags(
            &path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let mode: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "delete");
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, nfs_storage::sqlite::VERSION);
        let items: i64 = conn
            .query_row("SELECT count(*) FROM item", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            usize::try_from(items).unwrap(),
            current.snapshot.items.len()
        );
        assert_eq!(
            siblings(&path),
            Vec::<&str>::new(),
            "a reader needs no sibling"
        );
    }
    let reader = SqliteRepository::open_existing_directory(&root.0).unwrap();
    assert_eq!(reader.inspect(a).unwrap().snapshot, current.snapshot);
    assert_eq!(repo.open(a).unwrap(), current.snapshot);
    assert_eq!(header_mode(&path), [2, 2], "account open switches to WAL");
}

/// Migration is a writer's operation on an existing store only: it needs
/// that repository's lease, never creates a store and keeps refusing
/// versions the chain cannot bring to the current one, file unchanged.
#[test]
fn migration_refuses_unmigratable_absent_and_empty_stores_without_change() {
    let root = Root::new();
    let a = account(1);
    let repo = populated(&root.0, a);
    let other = Root::new();
    let foreign = SqliteRepository::open_owned_directory(&other.0).unwrap();
    let lease = repo.writer_lease(a).unwrap();
    assert_eq!(foreign.migrate(&lease), Err(Error::Config));
    drop(lease);
    downgrade(&repo.path(a), "PRAGMA user_version=7;");
    let bytes = std::fs::read(repo.path(a)).unwrap();
    let lease = repo.writer_lease(a).unwrap();
    assert_eq!(repo.migrate(&lease), Err(Error::Version));
    assert_eq!(std::fs::read(repo.path(a)).unwrap(), bytes);
    let reader = SqliteRepository::open_existing_directory(&root.0).unwrap();
    assert_eq!(reader.inspect(a), Err(Error::Version));
    drop(lease);
    let absent = account(3);
    let lease = repo.writer_lease(absent).unwrap();
    assert_eq!(repo.migrate(&lease), Err(Error::Absent));
    assert!(!repo.path(absent).exists());
    std::fs::write(repo.path(absent), b"").unwrap();
    assert_eq!(repo.migrate(&lease), Err(Error::Version));
    assert_eq!(std::fs::read(repo.path(absent)).unwrap(), b"");
}

#[path = "../../../tools/specs/steps.rs"]
mod steps;

// Executes: SAV-MIG-001
// Spec: SAV-MIG-001
#[test]
fn executes_sav_mig_001() {
    let owner = account(1);
    let mut before = None;
    let mut bytes = Vec::new();
    let mut inspected = None;
    let mut upgraded = None;
    steps::run(
        include_str!("../../../specs/saves/save-upgrades-and-limits.feature"),
        "SAV-MIG-001",
        Root::new,
        |world, keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "a stopped version-5 account contains a car, a garage slot, saved tables, account documents and a wrap record",
                ) => {
                    let repo = populated(&world.0, owner);
                    before = Some(repo.inspect(owner).unwrap());
                    downgrade(&repo.path(owner), V5);
                    bytes = std::fs::read(repo.path(owner)).unwrap();
                }
                ("When", "the server inspects the account read-only") => {
                    let reader = SqliteRepository::open_existing_directory(&world.0).unwrap();
                    inspected = Some(reader.inspect(owner).unwrap());
                }
                (
                    "Then",
                    "it reports version 5 and returns the saved contents without changing the database file",
                ) => {
                    let old = inspected.as_ref().unwrap();
                    let expected = before.as_ref().unwrap();
                    assert_eq!(old.schema_version, 5);
                    assert_eq!(old.snapshot, expected.snapshot);
                    assert_eq!(old.documents, expected.documents);
                    assert_eq!(old.livery, expected.livery);
                    let reader = SqliteRepository::open_existing_directory(&world.0).unwrap();
                    assert_eq!(
                        SqliteRecords(reader.clone()).get(owner, "wrap-1"),
                        Err(Error::Version)
                    );
                    assert_eq!(std::fs::read(reader.path(owner)).unwrap(), bytes);
                }
                ("When", "a writer upgrades the account and opens it again") => {
                    let repo = SqliteRepository::open_existing_directory(&world.0).unwrap();
                    let lease = repo.writer_lease(owner).unwrap();
                    assert_eq!(repo.migrate(&lease).unwrap(), 5);
                    drop(lease);
                    let reopened = SqliteRepository::open_existing_directory(&world.0).unwrap();
                    upgraded = Some(reopened.inspect(owner).unwrap());
                }
                (
                    "Then",
                    "the current schema retains the same inventory, slots, tables, account documents and wrap record",
                ) => {
                    let expected = before.as_ref().unwrap();
                    let result = upgraded.as_ref().unwrap();
                    assert_eq!(result.schema_version, nfs_storage::sqlite::VERSION);
                    assert_eq!(result.snapshot, expected.snapshot);
                    assert_eq!(result.documents, expected.documents);
                    assert_eq!(result.livery, expected.livery);
                    let reader = SqliteRepository::open_existing_directory(&world.0).unwrap();
                    assert_eq!(
                        SqliteRecords(reader)
                            .get(owner, "wrap-1")
                            .unwrap()
                            .unwrap()
                            .bytes,
                        vec![9; 300]
                    );
                }
                ("Then", "a second upgrade leaves the current account unchanged") => {
                    let repo = SqliteRepository::open_existing_directory(&world.0).unwrap();
                    let lease = repo.writer_lease(owner).unwrap();
                    assert_eq!(repo.migrate(&lease).unwrap(), nfs_storage::sqlite::VERSION);
                    drop(lease);
                    let result = repo.inspect(owner).unwrap();
                    let expected = upgraded.as_ref().unwrap();
                    assert_eq!(result.snapshot, expected.snapshot);
                    assert_eq!(result.documents, expected.documents);
                    assert_eq!(result.livery, expected.livery);
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: SAV-MIG-003
// Spec: SAV-MIG-003
#[test]
fn executes_sav_mig_003() {
    let owner = account(1);
    let batch = Batch {
        id: 14,
        expected_generation: 0,
        ops: vec![Op::Insert(item(7))],
    };
    let mut upgraded = None;
    steps::run(
        include_str!("../../../specs/saves/save-upgrades-and-limits.feature"),
        "SAV-MIG-003",
        Root::new,
        |world, keyword, step| {
            match (keyword, step) {
                ("Given", step)
                    if step.starts_with("a local account has a committed item in a version ")
                        && step.ends_with(" save") =>
                {
                    let version: u8 = step
                        .strip_prefix("a local account has a committed item in a version ")
                        .unwrap()
                        .strip_suffix(" save")
                        .unwrap()
                        .parse()
                        .unwrap();
                    let repo = SqliteRepository::open_owned_directory(&world.0).unwrap();
                    repo.open(owner).unwrap();
                    repo.apply(owner, &batch, Timestamp(1)).unwrap();
                    let mut old = String::from(
                        "ALTER TABLE batch DROP COLUMN note; DROP TABLE livery_record;",
                    );
                    if version < 4 {
                        old.push_str("DROP TABLE identity_state; DROP TABLE entitlement_state; DROP TABLE kickback_state; DROP TABLE speedwall_state; DROP TABLE user_settings;");
                    }
                    if version < 3 {
                        old.push_str("DROP TABLE persistent;");
                    }
                    if version < 2 {
                        old.push_str("ALTER TABLE meta DROP COLUMN garage;");
                    }
                    old.push_str(&format!("PRAGMA user_version={version};"));
                    downgrade(&repo.path(owner), &old);
                    assert_eq!(user_version(&repo.path(owner)), i64::from(version));
                }
                ("When", "a new writer opens the account") => {
                    let repo = SqliteRepository::open_existing_directory(&world.0).unwrap();
                    upgraded = Some(repo.open(owner).unwrap());
                    assert_eq!(
                        user_version(&repo.path(owner)),
                        nfs_storage::sqlite::VERSION
                    );
                }
                ("Then", "its original item and generation survive the upgrade") => {
                    let saved = upgraded.as_ref().unwrap();
                    assert_eq!(saved.items.len(), 1);
                    assert_eq!(saved.items[&item(7).id], item(7));
                    assert_eq!(saved.generation, 1);
                }
                (
                    "Then",
                    "retrying the original write returns its saved receipt and leaves the inventory unchanged",
                ) => {
                    let repo = SqliteRepository::open_existing_directory(&world.0).unwrap();
                    let receipt = repo.apply(owner, &batch, Timestamp(2)).unwrap();
                    assert!(receipt.replayed);
                    assert_eq!(receipt.generation, 1);
                    assert_eq!(repo.snapshot(owner).unwrap(), *upgraded.as_ref().unwrap());
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: SAV-MIG-004
// Spec: SAV-MIG-004
#[test]
fn executes_sav_mig_004() {
    let owner = account(1);
    let mut full = None;
    let mut error = None;
    steps::run(
        include_str!("../../../specs/saves/save-upgrades-and-limits.feature"),
        "SAV-MIG-004",
        Root::new,
        |world, keyword, step| {
            match (keyword, step) {
                ("Given", "an account contains 8192 inventory items") => {
                    let count: usize = step
                        .strip_prefix("an account contains ")
                        .unwrap()
                        .strip_suffix(" inventory items")
                        .unwrap()
                        .parse()
                        .unwrap();
                    assert_eq!(count, 8192);
                    let repo = SqliteRepository::open_owned_directory(&world.0).unwrap();
                    repo.open(owner).unwrap();
                    let ids: Vec<_> = (1..=count as u64).collect();
                    for (i, chunk) in ids.chunks(nfs_storage::MAX_OPS).enumerate() {
                        repo.apply(
                            owner,
                            &Batch {
                                id: i as u64 + 1,
                                expected_generation: i as u64,
                                ops: chunk.iter().map(|&id| Op::Insert(item(id))).collect(),
                            },
                            Timestamp(1),
                        )
                        .unwrap();
                    }
                    let saved = repo.snapshot(owner).unwrap();
                    assert_eq!(saved.items.len(), count);
                    full = Some(saved);
                }
                ("When", "the server tries to add one more item") => {
                    let repo = SqliteRepository::open_existing_directory(&world.0).unwrap();
                    let prior = full.as_ref().unwrap();
                    error = repo
                        .apply(
                            owner,
                            &Batch {
                                id: 999_999,
                                expected_generation: prior.generation,
                                ops: vec![Op::Insert(item(999_999))],
                            },
                            Timestamp(2),
                        )
                        .err();
                }
                (
                    "Then",
                    "the change is refused and all original items and the saved generation remain",
                ) => {
                    assert_eq!(error, Some(Error::Bounds));
                    let repo = SqliteRepository::open_existing_directory(&world.0).unwrap();
                    assert_eq!(repo.snapshot(owner).unwrap(), *full.as_ref().unwrap());
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: SAV-MIG-002
// Spec: SAV-MIG-002
#[test]
fn executes_sav_mig_002() {
    let owner = account(1);
    let mut bytes = Vec::new();
    let mut read_error = None;
    let mut write_error = None;
    steps::run(
        include_str!("../../../specs/saves/save-upgrades-and-limits.feature"),
        "SAV-MIG-002",
        Root::new,
        |world, keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "a stopped local career uses a newer schema than this server supports",
                ) => {
                    let repo = populated(&world.0, owner);
                    downgrade(
                        &repo.path(owner),
                        &format!("PRAGMA user_version={};", nfs_storage::sqlite::VERSION + 1),
                    );
                    bytes = std::fs::read(repo.path(owner)).unwrap();
                }
                ("When", "the server attempts to inspect and upgrade the career") => {
                    let repo = SqliteRepository::open_existing_directory(&world.0).unwrap();
                    read_error = repo.inspect(owner).err();
                    let lease = repo.writer_lease(owner).unwrap();
                    write_error = repo.migrate(&lease).err();
                }
                (
                    "Then",
                    "both operations report an unsupported version and the database bytes stay unchanged",
                ) => {
                    assert_eq!(read_error, Some(Error::Version));
                    assert_eq!(write_error, Some(Error::Version));
                    let repo = SqliteRepository::open_existing_directory(&world.0).unwrap();
                    assert_eq!(std::fs::read(repo.path(owner)).unwrap(), bytes);
                }
                _ => return false,
            }
            true
        },
    );
}
