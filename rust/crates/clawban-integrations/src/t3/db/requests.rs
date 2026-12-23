//! The requests a thread is blocked on. T3's CLI doesn't count secret requests, and calls such a thread `running`.

use clawban_domain::ids::{ThreadId, TranscriptItemId};

use super::{Database, DbError, text};
use crate::rex::redact::Redactor;
use crate::t3::json::masked;
use crate::t3::requests::PendingRequest;

const WAITING: &str = include_str!("sql/waiting_requests.sql");

/// A request as T3 recorded it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::t3) struct RequestRow {
    pub(in crate::t3) id: TranscriptItemId,
    pub(in crate::t3) kind: String,
    pub(in crate::t3) status: String,
    pub(in crate::t3) payload: String,
}

impl Database {
    /// The thread's open requests, oldest first, without the secrets `redactor` knows.
    pub fn waiting_requests(
        &self,
        id: &ThreadId,
        redactor: &Redactor,
    ) -> Result<Vec<PendingRequest>, DbError> {
        let rows = self.read(|reader| {
            reader.rows(WAITING, [id.as_str()], |row| {
                Some(RequestRow {
                    id: TranscriptItemId::new(text(row, 0)?),
                    kind: text(row, 1).unwrap_or_default(),
                    status: text(row, 2).unwrap_or_default(),
                    payload: masked(&text(row, 3).unwrap_or_default(), redactor),
                })
            })
        })?;
        Ok(rows.iter().filter_map(PendingRequest::open).collect())
    }
}
