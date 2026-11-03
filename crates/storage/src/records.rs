// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Account-owned opaque records: livery records and post-race screenshots.
//! Names are database keys, never paths. PUT replaces one complete record
//! atomically; an identical retry preserves timestamps. HTTP framing and game
//! payload interpretation belong elsewhere.
//!
//! Both categories share one table. Livery keys are the bare record names of
//! schema version 5; a screenshot key is the name qualified with `Screenshots.`,
//! which no record name can contain (names admit only ASCII letters, digits,
//! `_` and `-`), so the categories never alias. Each category has its own
//! count and byte bounds.
use crate::{AccountId, Error, SqliteRepository};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

pub const MAX_RECORD_BYTES: usize = 512 * 1024;
/// Livery records per account.
pub const MAX_RECORDS: usize = 256;
/// Livery bytes per account.
pub const MAX_ACCOUNT_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_NAME_BYTES: usize = 128;
/// Screenshot records per account: a picture and its `p` thumbnail for each
/// of 128 events (E1283: one overwritten pair per owner and event).
pub const MAX_SCREENSHOT_RECORDS: usize = 256;
/// Screenshot bytes per account. The largest observed pair is 308,270 +
/// 94,155 bytes (E1283); 128 such pairs need 49.1 MiB, within this bound
/// at the observed average of 238 + 70 KB per pair.
pub const MAX_SCREENSHOT_BYTES: usize = 48 * 1024 * 1024;

/// The ByteVault category a record belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    /// `nfs-2016-pc/categories/Liveries`.
    Liveries,
    /// `nfs-2016-pc/categories/Screenshots`: post-race snapshots.
    Screenshots,
}
impl Category {
    const SCREENSHOTS: &'static str = "Screenshots.";
    fn prefix(self) -> &'static str {
        match self {
            Self::Liveries => "",
            Self::Screenshots => Self::SCREENSHOTS,
        }
    }
    pub fn max_records(self) -> usize {
        match self {
            Self::Liveries => MAX_RECORDS,
            Self::Screenshots => MAX_SCREENSHOT_RECORDS,
        }
    }
    pub fn max_bytes(self) -> usize {
        match self {
            Self::Liveries => MAX_ACCOUNT_BYTES,
            Self::Screenshots => MAX_SCREENSHOT_BYTES,
        }
    }
    /// The longest record name of this category; its stored key fits the
    /// schema's key length.
    pub fn max_name_bytes(self) -> usize {
        MAX_NAME_BYTES - self.prefix().len()
    }
    fn key(self, name: &str) -> Result<String, Error> {
        validate_name(name)?;
        if name.len() > self.max_name_bytes() {
            return Err(Error::Invalid);
        }
        Ok(format!("{}{name}", self.prefix()))
    }
    /// Count and total bytes of this category's stored records.
    fn usage(self, conn: &Connection) -> Result<(i64, i64), Error> {
        let sql = "SELECT count(*),coalesce(sum(length(value)),0) FROM livery_record WHERE ";
        Ok(match self {
            Self::Liveries => conn.query_row(&format!("{sql}instr(name,'.')=0"), [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?,
            Self::Screenshots => conn.query_row(
                &format!("{sql}substr(name,1,?1)=?2"),
                params![Self::SCREENSHOTS.len() as i64, Self::SCREENSHOTS],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?,
        })
    }
}

/// Microseconds since the Unix epoch, as used by record HTTP metadata.
/// Kept distinct from the inventory's millisecond timestamp type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct UnixMicros(pub u64);

#[derive(Clone, PartialEq, Eq)]
pub struct Record {
    pub bytes: Vec<u8>,
    pub content_type: String,
    pub created: UnixMicros,
    pub updated: UnixMicros,
}
impl std::fmt::Debug for Record {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveryRecord")
            .field("bytes", &self.bytes.len())
            .field("created", &self.created)
            .field("updated", &self.updated)
            .finish_non_exhaustive()
    }
}
/// A committed PUT: the stored record and whether this PUT created it (an
/// overwrite, including an identical retry, did not).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    pub record: Record,
    pub created: bool,
}

pub fn validate_name(name: &str) -> Result<(), Error> {
    if name.is_empty()
        || name.len() > MAX_NAME_BYTES
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
    {
        return Err(Error::Invalid);
    }
    Ok(())
}
fn validate_payload(content_type: &str, bytes: &[u8]) -> Result<(), Error> {
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(Error::Bounds);
    }
    if content_type.is_empty()
        || content_type.len() > 128
        || !content_type
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"/.-_+".contains(&c))
        || !content_type.contains('/')
    {
        return Err(Error::Invalid);
    }
    Ok(())
}
pub(crate) fn create_table(tx: &Transaction<'_>) -> Result<(), Error> {
    tx.execute_batch(&format!(
        "CREATE TABLE livery_record(\
         name TEXT PRIMARY KEY CHECK(length(name) BETWEEN 1 AND {MAX_NAME_BYTES}),\
         content_type TEXT NOT NULL CHECK(length(content_type) BETWEEN 1 AND 128),\
         value BLOB NOT NULL CHECK(length(value)<={MAX_RECORD_BYTES}),\
         created INTEGER NOT NULL CHECK(created>0),\
         updated INTEGER NOT NULL CHECK(updated>=created)) STRICT;"
    ))?;
    Ok(())
}
/// Record count and total value bytes, without loading any value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub records: usize,
    pub bytes: usize,
}
/// A stored total above the category bounds is a damaged store, not a count.
pub(crate) fn summary_of(conn: &Connection, category: Category) -> Result<Summary, Error> {
    let (count, total) = category.usage(conn)?;
    let records = usize::try_from(count).map_err(|_| Error::Config)?;
    let bytes = usize::try_from(total).map_err(|_| Error::Config)?;
    if records > category.max_records() || bytes > category.max_bytes() {
        return Err(Error::Config);
    }
    Ok(Summary { records, bytes })
}
/// The livery records' summary.
pub(crate) fn summary(conn: &Connection) -> Result<Summary, Error> {
    summary_of(conn, Category::Liveries)
}
fn read(tx: &Transaction<'_>, key: &str) -> Result<Option<Record>, Error> {
    let row = tx
        .query_row(
            "SELECT content_type,value,created,updated FROM livery_record WHERE name=?1",
            [key],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Vec<u8>>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            },
        )
        .optional()?;
    row.map(|(content_type, bytes, created, updated)| {
        validate_payload(&content_type, &bytes).map_err(|_| Error::Config)?;
        if created <= 0 || updated < created {
            return Err(Error::Config);
        }
        Ok(Record {
            content_type,
            bytes,
            created: UnixMicros(created as u64),
            updated: UnixMicros(updated as u64),
        })
    })
    .transpose()
}

/// A synchronous port: socket adapters must use a bounded blocking worker.
/// The category-less methods address livery records.
pub trait Repository: Send + Sync {
    fn get_in(
        &self,
        account: AccountId,
        category: Category,
        name: &str,
    ) -> Result<Option<Record>, Error>;
    fn put_in(
        &self,
        account: AccountId,
        category: Category,
        name: &str,
        content_type: &str,
        bytes: &[u8],
        now: UnixMicros,
    ) -> Result<Stored, Error>;
    fn delete_in(&self, account: AccountId, category: Category, name: &str) -> Result<(), Error>;

    fn get(&self, account: AccountId, name: &str) -> Result<Option<Record>, Error> {
        self.get_in(account, Category::Liveries, name)
    }
    fn put(
        &self,
        account: AccountId,
        name: &str,
        content_type: &str,
        bytes: &[u8],
        now: UnixMicros,
    ) -> Result<Record, Error> {
        self.put_in(account, Category::Liveries, name, content_type, bytes, now)
            .map(|stored| stored.record)
    }
    fn delete(&self, account: AccountId, name: &str) -> Result<(), Error> {
        self.delete_in(account, Category::Liveries, name)
    }
}

/// Uses the account's existing inventory database and ownership/version guards.
#[derive(Clone, Debug)]
pub struct SqliteRecords(pub SqliteRepository);
impl Repository for SqliteRecords {
    fn get_in(
        &self,
        account: AccountId,
        category: Category,
        name: &str,
    ) -> Result<Option<Record>, Error> {
        let key = category.key(name)?;
        let mut conn = self.0.connect(account, false)?;
        let tx = conn.transaction()?;
        SqliteRepository::check(&tx, account)?;
        read(&tx, &key)
    }
    fn put_in(
        &self,
        account: AccountId,
        category: Category,
        name: &str,
        content_type: &str,
        bytes: &[u8],
        now: UnixMicros,
    ) -> Result<Stored, Error> {
        let key = category.key(name)?;
        validate_payload(content_type, bytes)?;
        if now.0 == 0 || now.0 > i64::MAX as u64 {
            return Err(Error::Bounds);
        }
        let mut conn = self.0.connect(account, false)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        SqliteRepository::check(&tx, account)?;
        let prior = read(&tx, &key)?;
        if let Some(prior) = &prior
            && prior.content_type == content_type
            && prior.bytes == bytes
        {
            return Ok(Stored {
                record: prior.clone(),
                created: false,
            });
        }
        let (count, total) = category.usage(&tx)?;
        if count > category.max_records() as i64
            || total > category.max_bytes() as i64
            || count < 0
            || total < 0
        {
            return Err(Error::Config);
        }
        let next_count = count as usize + usize::from(prior.is_none());
        let next_bytes = (total as usize)
            .checked_sub(prior.as_ref().map_or(0, |r| r.bytes.len()))
            .and_then(|v| v.checked_add(bytes.len()))
            .ok_or(Error::Config)?;
        if next_count > category.max_records() || next_bytes > category.max_bytes() {
            return Err(Error::Bounds);
        }
        let created = prior.as_ref().map_or(now, |r| r.created);
        let updated = prior
            .as_ref()
            .map_or(now, |r| UnixMicros(now.0.max(r.updated.0)));
        tx.execute("INSERT INTO livery_record VALUES(?1,?2,?3,?4,?5) ON CONFLICT(name) DO UPDATE SET content_type=excluded.content_type,value=excluded.value,updated=excluded.updated",
            params![key, content_type, bytes, created.0 as i64, updated.0 as i64])?;
        tx.commit()?;
        Ok(Stored {
            record: Record {
                content_type: content_type.into(),
                bytes: bytes.to_vec(),
                created,
                updated,
            },
            created: prior.is_none(),
        })
    }
    fn delete_in(&self, account: AccountId, category: Category, name: &str) -> Result<(), Error> {
        let key = category.key(name)?;
        let mut conn = self.0.connect(account, false)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        SqliteRepository::check(&tx, account)?;
        tx.execute("DELETE FROM livery_record WHERE name=?1", [key])?;
        tx.commit()?;
        Ok(())
    }
}
