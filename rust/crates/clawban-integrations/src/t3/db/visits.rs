//! When threads finished, when the user last looked at them, and which they took back out of settled.

use std::collections::{HashMap, HashSet};

use clawban_domain::card::agent::UNREAD_FINISH_WINDOW;
use clawban_domain::ids::ThreadId;
use clawban_domain::time::Timestamp;

use super::{Database, DbError, id_list, thread, time};

const RECENT: &str = include_str!("sql/recent_visits.sql");
const UNSETTLED: &str = include_str!("sql/unsettled.sql");
const UNSETTLED_OF: &str = include_str!("sql/unsettled_of.sql");

/// When a thread's latest run finished, and when the user last opened the thread in T3.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Visit {
    pub finished_at: Option<Timestamp>,
    pub visited_at: Option<Timestamp>,
}

impl Database {
    /// The threads with a run that finished within [`UNREAD_FINISH_WINDOW`].
    pub fn recent_visits(&self) -> Result<HashMap<ThreadId, Visit>, DbError> {
        let rows = self.read(|reader| {
            let since = reader.cutoff(UNREAD_FINISH_WINDOW);
            reader.rows(RECENT, [since], |row| {
                let visit = Visit {
                    finished_at: time(row, 1),
                    visited_at: time(row, 2),
                };
                Some((thread(row, 0)?, visit))
            })
        })?;
        Ok(rows.into_iter().collect())
    }

    /// Every thread the user unsettled in T3 since it was last settled.
    pub fn unsettled(&self) -> Result<HashSet<ThreadId>, DbError> {
        let rows = self.read(|reader| reader.rows(UNSETTLED, [], |row| thread(row, 0)))?;
        Ok(rows.into_iter().collect())
    }

    /// Those of `threads` the user unsettled in T3 since they were last settled.
    pub fn unsettled_of(&self, threads: &[ThreadId]) -> Result<HashSet<ThreadId>, DbError> {
        if threads.is_empty() {
            return Ok(HashSet::new());
        }
        let ids = id_list(threads);
        let rows = self.read(|reader| reader.rows(UNSETTLED_OF, [ids], |row| thread(row, 0)))?;
        Ok(rows.into_iter().collect())
    }
}
