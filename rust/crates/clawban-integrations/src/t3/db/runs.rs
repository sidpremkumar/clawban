//! Each thread's latest run.

use std::collections::HashMap;
use std::fmt;

use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::ThreadId;
use clawban_domain::inbox::review::LatestRun;
use clawban_domain::time::{Span, Timestamp};
use rusqlite::Row;

use super::{Database, DbError, flag, id_list, integer, text, thread, time};
use crate::t3::json;

const LATEST: &str = include_str!("sql/latest_runs.sql");
const LATEST_OF: &str = include_str!("sql/latest_runs_of.sql");
const LATEST_RUN: &str = include_str!("sql/latest_run.sql");
const LATEST_STATUS: &str = include_str!("sql/latest_run_status.sql");

/// A thread's latest run. A different one means the thread started, finished or stopped a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunSignature {
    pub ordinal: i64,
    pub status: String,
}

impl fmt::Display for RunSignature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.ordinal, self.status)
    }
}

/// Whether to ask about a thread again: it was never read, its latest run changed, or `interval` has passed.
pub fn needs_refresh(
    last_read: Option<Timestamp>,
    now: Timestamp,
    signature: Option<&RunSignature>,
    last_signature: Option<&RunSignature>,
    interval: Span,
) -> bool {
    last_read.is_none_or(|at| signature != last_signature || now.since(at) >= interval)
}

fn signature(row: &Row<'_>) -> Option<(ThreadId, RunSignature)> {
    let signature = RunSignature {
        ordinal: integer(row, 1).unwrap_or_default(),
        status: text(row, 2)?,
    };
    Some((thread(row, 0)?, signature))
}

impl Database {
    /// The latest run of every thread that has one.
    pub fn latest_runs(&self) -> Result<HashMap<ThreadId, RunSignature>, DbError> {
        let rows = self.read(|reader| reader.rows(LATEST, [], signature))?;
        Ok(rows.into_iter().collect())
    }

    /// The latest run of each of `threads` that has one.
    pub fn latest_runs_of(
        &self,
        threads: &[ThreadId],
    ) -> Result<HashMap<ThreadId, RunSignature>, DbError> {
        if threads.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = self.read(|reader| reader.rows(LATEST_OF, [id_list(threads)], signature))?;
        Ok(rows.into_iter().collect())
    }

    /// How the thread's latest run stands. A queued or waiting run counts as going on.
    pub fn latest_run(&self, id: &ThreadId) -> Result<LatestRun, DbError> {
        let run = self.read(|reader| {
            reader.first(LATEST_RUN, [id.as_str()], |row| {
                let ended = time(row, 1).or_else(|| time(row, 2));
                let status = json::status(&text(row, 0)?);
                Some(LatestRun::from_status(status, ended, flag(row, 3)))
            })
        })?;
        Ok(run.unwrap_or(LatestRun::Ended {
            at: None,
            cleanly: false,
        }))
    }

    /// The status of the thread's latest run; `None` when it never ran.
    pub fn latest_run_status(&self, id: &ThreadId) -> Result<Option<AgentStatus>, DbError> {
        self.read(|reader| {
            reader.first(LATEST_STATUS, [id.as_str()], |row| {
                Some(json::status(&text(row, 0)?))
            })
        })
    }
}
