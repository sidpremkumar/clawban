//! Whether T3 wrote anything since the last look, for one small query instead of several for each thread.

use std::sync::atomic::{AtomicU64, Ordering};

use super::{Database, DbError, Reader, integer};

const DATA_VERSION: &str = include_str!("sql/data_version.sql");

/// Tells apart every connection of this process, so stamps of two of them are never equal.
static CONNECTIONS: AtomicU64 = AtomicU64::new(0);

pub(super) fn next_connection() -> u64 {
    CONNECTIONS.fetch_add(1, Ordering::Relaxed)
}

/// The state of T3's database at one moment. While two are equal, nothing was written between them.
///
/// It holds SQLite's `PRAGMA data_version`, which moves whenever any other connection, of any process, commits. SQLite
/// takes it from the same index that decides what a read sees, so a commit can't be visible without moving it. The
/// alternatives can miss one:
///
/// - The time and size of the database and its log. T3 writes the log first and publishes the commit after that, in
///   shared memory. A look between the two gets the new time but the old rows, and nothing in the files changes later.
/// - The newest `updated_at`. It misses deleted rows, tables without one, and a second write in the same millisecond.
///
/// The number means something only on the connection it was read from, so the stamp names that too. After
/// [`Database::close`], or once T3 has replaced the file, the next stamp differs although T3 may have written nothing:
/// keep the database open between polls. An idle connection holds no lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChangeStamp {
    connection: u64,
    version: i64,
}

/// What a read found that remembers the one before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reading<T> {
    /// The same as last time.
    Unchanged,
    Changed(T),
}

impl Reader<'_> {
    fn change_stamp(&self) -> Result<ChangeStamp, DbError> {
        let version = self.first(DATA_VERSION, [], |row| integer(row, 0))?;
        let version =
            version.ok_or_else(|| DbError::Unreadable("it has no data version".to_owned()))?;
        Ok(ChangeStamp {
            connection: self.serial,
            version,
        })
    }
}

impl Database {
    /// The database's stamp now. Like every read here it writes nothing and never keeps T3 from writing.
    ///
    /// Take it **before** the reads it stands for: what T3 writes during them then counts as a change.
    pub fn change_stamp(&self) -> Result<ChangeStamp, DbError> {
        self.read(|reader| reader.change_stamp())
    }

    /// Whether T3 may have written anything since `last`, for the whole database at once. In doubt it did: without a
    /// `last`, after a reopen, or with `Changed(None)` when the database can't be read.
    ///
    /// Keep the new stamp only once the reads that follow have worked, so a failed one is tried again. What depends on
    /// the clock too, such as [`Database::background_work`], still has to be read now and then.
    pub fn changed_since(&self, last: Option<ChangeStamp>) -> Reading<Option<ChangeStamp>> {
        match self.change_stamp() {
            Ok(now) if last == Some(now) => Reading::Unchanged,
            now => Reading::Changed(now.ok()),
        }
    }
}
