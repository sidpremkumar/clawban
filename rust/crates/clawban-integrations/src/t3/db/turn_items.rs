//! A thread's messages, tool calls and requests as T3 records them, read again only where they changed.

use std::collections::HashMap;

use clawban_domain::ids::{ThreadId, TranscriptItemId};
use rusqlite::{Row, params};

use super::{ChangeStamp, Database, DbError, Reading, integer, text};

const LATEST: &str = include_str!("sql/turn_items_latest.sql");
const SINCE: &str = include_str!("sql/turn_items_since.sql");

/// How many items the first read of a thread gets.
pub const FIRST_READ: u32 = 300;

/// One turn item as T3 recorded it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnItem {
    pub id: TranscriptItemId,
    pub ordinal: i64,
    /// Such as `user_message` or `command_execution`.
    pub kind: String,
    pub status: String,
    pub updated_at: String,
    /// JSON, whose shape depends on `kind`.
    pub payload: String,
}

fn item(row: &Row<'_>) -> Option<TurnItem> {
    Some(TurnItem {
        id: TranscriptItemId::new(text(row, 0)?),
        ordinal: integer(row, 1).unwrap_or_default(),
        kind: text(row, 2).unwrap_or_default(),
        status: text(row, 3).unwrap_or_default(),
        updated_at: text(row, 4).unwrap_or_default(),
        payload: text(row, 5).unwrap_or_default(),
    })
}

/// Follows one thread's items. The first [`Self::read`] gets the newest ones, later reads what changed since.
#[derive(Clone, Debug)]
pub struct TurnItemReader {
    thread: ThreadId,
    limit: u32,
    /// The newest `updated_at` so far; these stamps sort as text.
    cursor: Option<String>,
    /// The items stamped with `cursor`, which the next read gets again.
    at_cursor: HashMap<TranscriptItemId, TurnItem>,
    /// The database at the last [`Self::read_changes`].
    stamp: Option<ChangeStamp>,
}

impl TurnItemReader {
    pub fn new(thread: ThreadId, limit: u32) -> Self {
        Self {
            thread,
            limit,
            cursor: None,
            at_cursor: HashMap::new(),
            stamp: None,
        }
    }

    /// The items that are new or changed since the last read, in thread order.
    pub fn read(&mut self, database: &Database) -> Result<Vec<TurnItem>, DbError> {
        let id = self.thread.as_str();
        let fetched = database.read(|reader| match &self.cursor {
            Some(cursor) => reader.rows(SINCE, [id, cursor], item),
            None => reader.rows(LATEST, params![id, self.limit], item),
        })?;
        let newest = fetched.iter().map(|item| &item.updated_at).max();
        let Some(newest) = newest.cloned() else {
            return Ok(fetched);
        };
        let at_newest = fetched.iter().filter(|item| item.updated_at == newest);
        let seen = at_newest
            .map(|item| (item.id.clone(), item.clone()))
            .collect();
        self.cursor = Some(newest);
        let before = std::mem::replace(&mut self.at_cursor, seen);
        let mut changed = fetched;
        changed.retain(|item| before.get(&item.id) != Some(item));
        Ok(changed)
    }

    /// Like [`Self::read`], but says so when there is nothing new, and doesn't look for the thread's items at all while
    /// T3 has written nothing. The first one is always `Changed`.
    pub fn read_changes(&mut self, database: &Database) -> Result<Reading<Vec<TurnItem>>, DbError> {
        let stamp = database.change_stamp()?;
        if self.stamp == Some(stamp) {
            return Ok(Reading::Unchanged);
        }
        let changed = self.read(database)?;
        let is_first = self.stamp.replace(stamp).is_none();
        Ok(if changed.is_empty() && !is_first {
            Reading::Unchanged
        } else {
            Reading::Changed(changed)
        })
    }
}
