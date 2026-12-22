//! T3's state database, read-only.
//!
//! [`Database`] owns the connection; each module reads one thing and returns typed rows. The SQL is in `sql/`, one file
//! per query. T3 owns the layout and may change it, so when a query doesn't fit any more the error says what is missing
//! ([`SchemaDrift`]).

pub mod background;
pub mod changes;
pub mod failures;
pub mod messages;
pub mod projects;
pub mod queue;
pub mod requests;
pub mod runs;
pub mod sample;
pub mod schema;
pub mod state;
pub mod threads;
pub mod turn_items;
pub mod visits;

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use clawban_domain::ids::ThreadId;
use clawban_domain::time::{Clock, Span, Timestamp};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, Params, Row};

pub use changes::{ChangeStamp, Reading};
pub use schema::{Missing, SchemaDrift};

/// How long to wait for T3 to finish writing.
const BUSY_TIMEOUT: Duration = Duration::from_secs(1);
/// More than there are queries, so each is compiled once.
const CACHED_QUERIES: usize = 48;

/// Why T3's database can't be read.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DbError {
    #[error("T3 Code has no database at {}", .0.display())]
    Missing(PathBuf),
    #[error(transparent)]
    SchemaDrift(#[from] SchemaDrift),
    /// SQLite's or the system's reason.
    #[error("T3's database can't be read: {0}")]
    Unreadable(String),
}

struct Open {
    connection: Connection,
    /// Device and inode, to notice when T3 replaced the file.
    file: (u64, u64),
    /// Unlike that of any other connection.
    serial: u64,
}

/// T3's state database. It opens on first use and stays open until [`Self::close`]. Reads block and take turns, so make
/// them off the UI thread.
pub struct Database {
    path: PathBuf,
    clock: Arc<dyn Clock>,
    open: Mutex<Option<Open>>,
    opens: AtomicUsize,
}

impl Database {
    /// The database at `path`. Doesn't touch the file yet.
    pub fn new(path: impl Into<PathBuf>, clock: Arc<dyn Clock>) -> Self {
        Self {
            path: path.into(),
            clock,
            open: Mutex::new(None),
            opens: AtomicUsize::new(0),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Closes the file. The next read opens it again. Worth calling after a sweep, so T3 can tidy its log.
    pub fn close(&self) {
        *self.open.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// How often the file has been opened.
    pub fn opens(&self) -> usize {
        self.opens.load(Ordering::Relaxed)
    }

    /// Runs `work` on the open database, opening it first if it is closed or T3 has replaced the file.
    fn read<T>(&self, work: impl FnOnce(&Reader<'_>) -> Result<T, DbError>) -> Result<T, DbError> {
        let mut slot = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let file = match fs::metadata(&self.path) {
            Ok(meta) => (meta.dev(), meta.ino()),
            Err(error) => {
                *slot = None;
                return Err(match error.kind() {
                    ErrorKind::NotFound => DbError::Missing(self.path.clone()),
                    _ => DbError::Unreadable(error.to_string()),
                });
            }
        };
        let open = match slot.take().filter(|open| open.file == file) {
            Some(open) => open,
            None => {
                self.opens.fetch_add(1, Ordering::Relaxed);
                Open {
                    connection: connect(&self.path)?,
                    file,
                    serial: changes::next_connection(),
                }
            }
        };
        let open = slot.insert(open);
        work(&Reader {
            connection: &open.connection,
            serial: open.serial,
            now: self.clock.now().into(),
        })
    }
}

fn connect(path: &Path) -> Result<Connection, DbError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let open = || {
        let connection = Connection::open_with_flags(path, flags)?;
        connection.busy_timeout(BUSY_TIMEOUT)?;
        connection.pragma_update(None, "query_only", true)?;
        connection.set_prepared_statement_cache_capacity(CACHED_QUERIES);
        Ok(connection)
    };
    open().map_err(|error| unreadable(&error))
}

/// SQLite's words for what went wrong, without the query.
fn unreadable(error: &rusqlite::Error) -> DbError {
    DbError::Unreadable(match error {
        rusqlite::Error::SqliteFailure(_, Some(reason)) => reason.clone(),
        rusqlite::Error::SqlInputError { msg, .. } => msg.clone(),
        other => other.to_string(),
    })
}

/// The open database, for as long as one read has it.
struct Reader<'a> {
    connection: &'a Connection,
    serial: u64,
    now: Timestamp,
}

impl Reader<'_> {
    /// What `row` makes of each row; it leaves one out by returning `None`.
    fn rows<T>(
        &self,
        sql: &'static str,
        params: impl Params,
        mut row: impl FnMut(&Row<'_>) -> Option<T>,
    ) -> Result<Vec<T>, DbError> {
        #[cfg(test)]
        QUERIES.with_borrow_mut(|queries| queries.push(sql));
        let mut statement = self
            .connection
            .prepare_cached(sql)
            .map_err(|error| self.explain(sql, &error))?;
        let mut rows = statement
            .query(params)
            .map_err(|error| unreadable(&error))?;
        let mut out = Vec::new();
        while let Some(found) = rows.next().map_err(|error| unreadable(&error))? {
            out.extend(row(found));
        }
        Ok(out)
    }

    /// The first row, if there is one.
    fn first<T>(
        &self,
        sql: &'static str,
        params: impl Params,
        row: impl FnMut(&Row<'_>) -> Option<T>,
    ) -> Result<Option<T>, DbError> {
        Ok(self.rows(sql, params, row)?.into_iter().next())
    }

    /// Why a query didn't compile: a table or column that is gone, else SQLite's reason.
    fn explain(&self, sql: &str, error: &rusqlite::Error) -> DbError {
        // The check runs a query too; one that doesn't compile says nothing about the layout.
        if sql != schema::COLUMNS
            && let Err(drift @ DbError::SchemaDrift(_)) = schema::check(self)
        {
            return drift;
        }
        unreadable(error)
    }

    /// The moment `ago` before now, written so it compares with T3's own stamps.
    fn cutoff(&self, ago: Span) -> String {
        stamp(self.now - ago)
    }
}

/// `at` as T3 writes it: always with milliseconds.
fn stamp(at: Timestamp) -> String {
    let text = at.to_string();
    match text.strip_suffix('Z') {
        Some(whole) if !whole.contains('.') => format!("{whole}.000Z"),
        _ => text,
    }
}

/// A column as text, whatever its type. `None` for null.
fn text(row: &Row<'_>, column: usize) -> Option<String> {
    match row.get_ref(column).ok()? {
        ValueRef::Text(text) => Some(String::from_utf8_lossy(text).into_owned()),
        ValueRef::Integer(number) => Some(number.to_string()),
        ValueRef::Real(number) => Some(number.to_string()),
        ValueRef::Null | ValueRef::Blob(_) => None,
    }
}

fn integer(row: &Row<'_>, column: usize) -> Option<i64> {
    row.get(column).ok()
}

/// A column SQLite computed as true or false.
fn flag(row: &Row<'_>, column: usize) -> bool {
    integer(row, column).is_some_and(|number| number != 0)
}

fn time(row: &Row<'_>, column: usize) -> Option<Timestamp> {
    text(row, column)?.parse().ok()
}

fn thread(row: &Row<'_>, column: usize) -> Option<ThreadId> {
    text(row, column).map(ThreadId::new)
}

/// Ids as the JSON list the queries take.
fn id_list(threads: &[ThreadId]) -> String {
    serde_json::to_string(threads).unwrap_or_else(|_| "[]".to_owned())
}

#[cfg(test)]
thread_local! {
    /// The queries this test has run.
    static QUERIES: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The queries this test has run since the last call.
#[cfg(test)]
pub(in crate::t3) fn take_queries() -> Vec<&'static str> {
    QUERIES.take()
}

#[cfg(test)]
mod tests;
