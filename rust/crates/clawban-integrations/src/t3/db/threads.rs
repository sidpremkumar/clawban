//! Every thread, for a list, and a few facts about single ones.

use std::collections::HashMap;

use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::{ProjectId, ThreadId};
use clawban_domain::time::Timestamp;

use super::state::{Run, run_status, runs_of};
use super::{Database, DbError, id_list, text, thread};
use crate::t3::command::ProviderSessionId;
use crate::t3::json::Document;
use crate::t3::legacy;
use crate::t3::models::ModelSelection;

const THREADS: &str = include_str!("sql/threads.sql");
const TITLES: &str = include_str!("sql/titles.sql");
const MODEL: &str = include_str!("sql/model_selection.sql");
const SESSIONS: &str = include_str!("sql/live_provider_sessions.sql");

/// A thread in a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadRow {
    pub id: ThreadId,
    pub project: ProjectId,
    pub title: String,
    pub status: AgentStatus,
    pub branch: Option<String>,
    /// Filed away as done.
    pub settled: bool,
    pub updated_at: Option<Timestamp>,
}

/// The model a thread uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadModelState {
    /// What was picked for the thread.
    pub selection: ModelSelection,
    /// What the provider said it runs with.
    pub reported: Option<ModelSelection>,
}

impl Database {
    /// Every project's threads, last active first. Threads that are archived or belong to a subagent are left out, as
    /// T3's own list does.
    pub fn threads(&self) -> Result<Vec<ThreadRow>, DbError> {
        self.read(|reader| {
            let found = reader.rows(THREADS, [], |row| {
                let payload = Document::parse(&text(row, 2)?).unwrap_or_default();
                Some((thread(row, 0)?, ProjectId::new(text(row, 1)?), payload))
            })?;
            let ids: Vec<_> = found.iter().map(|(id, ..)| id.clone()).collect();
            let mut runs: HashMap<ThreadId, Vec<Run>> = HashMap::new();
            for (id, run) in runs_of(reader, &ids)? {
                runs.entry(id).or_default().push(run);
            }
            let row = |(id, project, payload): (ThreadId, ProjectId, Document)| {
                let payload = payload.root();
                let runs = runs.remove(&id).unwrap_or_default();
                ThreadRow {
                    project,
                    title: legacy::title(payload.trimmed("title").unwrap_or("Untitled"))
                        .into_owned(),
                    status: run_status(runs).unwrap_or(AgentStatus::Unknown),
                    branch: payload.owned("branch"),
                    settled: payload.text("settledOverride") == Some("settled"),
                    updated_at: payload.time("updatedAt"),
                    id,
                }
            };
            Ok(found.into_iter().map(row).collect())
        })
    }

    /// The titles of those of `threads` that exist.
    pub fn titles(&self, threads: &[ThreadId]) -> Result<HashMap<ThreadId, String>, DbError> {
        if threads.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = self.read(|reader| {
            reader.rows(TITLES, [id_list(threads)], |row| {
                Some((thread(row, 0)?, legacy::title(&text(row, 1)?).into_owned()))
            })
        })?;
        Ok(rows.into_iter().collect())
    }

    /// The thread's model. `None` when the thread is gone or T3 recorded none.
    pub fn model_selection(&self, id: &ThreadId) -> Result<Option<ThreadModelState>, DbError> {
        self.read(|reader| {
            reader.first(MODEL, [id.as_str()], |row| {
                Some(ThreadModelState {
                    selection: ModelSelection::from_json(&text(row, 0)?)?,
                    reported: text(row, 1).and_then(|json| ModelSelection::from_json(&json)),
                })
            })
        })
    }

    /// The thread's agent sessions that are up. Detaching them makes its next message start a fresh one.
    pub fn live_sessions(&self, id: &ThreadId) -> Result<Vec<ProviderSessionId>, DbError> {
        self.read(|reader| {
            reader.rows(SESSIONS, [id.as_str()], |row| {
                text(row, 0).map(ProviderSessionId::new)
            })
        })
    }
}
