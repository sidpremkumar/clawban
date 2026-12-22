//! One thread's state, worked out the way T3's own CLI does it, so a poll doesn't have to start that CLI.

use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::ThreadId;
use clawban_domain::pr::PullRequestRef;
use clawban_domain::time::Timestamp;

use super::{Database, DbError, Reader, flag, id_list, integer, text, thread, time};
use crate::t3::json::{self, Document};
use crate::t3::legacy;
use crate::t3::models::ModelSelection;

const PAYLOAD: &str = include_str!("sql/thread_payload.sql");
const RUNS: &str = include_str!("sql/thread_runs.sql");
const PENDING: &str = include_str!("sql/pending_requests.sql");

/// A thread as T3 sees it now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadSnapshot {
    pub thread: ThreadId,
    /// Only the CLI knows it.
    pub link: Option<String>,
    pub status: AgentStatus,
    /// Without secret requests; see [`Database::waiting_requests`].
    pub pending_request_count: u32,
    pub branch: Option<String>,
    pub worktree_path: Option<String>,
    pub pull_requests: Vec<PullRequestRef>,
    /// Only the CLI reads it.
    pub last_message: Option<String>,
    pub updated_at: Option<Timestamp>,
    /// Filed away as done. `None` when T3 didn't say.
    pub settled: Option<bool>,
    pub title: Option<String>,
    pub model: Option<ModelSelection>,
}

impl ThreadSnapshot {
    /// A snapshot that says nothing but the status.
    pub const fn new(thread: ThreadId, status: AgentStatus) -> Self {
        Self {
            thread,
            link: None,
            status,
            pending_request_count: 0,
            branch: None,
            worktree_path: None,
            pull_requests: Vec::new(),
            last_message: None,
            updated_at: None,
            settled: None,
            title: None,
            model: None,
        }
    }

    /// Whether two reads of one thread agree on everything Clawban acts on.
    pub fn agrees_with(&self, other: &Self) -> bool {
        let facts = |s: &Self| {
            let prs = s.pull_requests.iter().map(|pr| (pr.number, pr.state));
            (
                s.status,
                s.pending_request_count,
                s.settled.unwrap_or(false),
                prs.collect::<Vec<_>>(),
            )
        };
        facts(self) == facts(other)
            && self.branch == other.branch
            && self.worktree_path == other.worktree_path
            && self.title == other.title
    }
}

/// What decides a thread's status about one of its runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Run {
    pub(super) ordinal: i64,
    pub(super) status: AgentStatus,
    /// Queued, and the user holds the queue.
    pub(super) held: bool,
    pub(super) started: bool,
    pub(super) completed_at: Option<Timestamp>,
    /// T3 compacted an idle thread; nobody asked for it.
    pub(super) silent: bool,
}

/// The status T3 shows for a thread with these runs: the newest run that is going, else the latest one. That skips held
/// queued runs, and runs cancelled before they started while an earlier one was still going. `None` for a status this
/// version doesn't know.
pub(super) fn run_status(mut runs: Vec<Run>) -> Option<AgentStatus> {
    let is_live = |run: &&Run| {
        matches!(
            run.status,
            AgentStatus::Preparing
                | AgentStatus::Starting
                | AgentStatus::Running
                | AgentStatus::Waiting
        )
    };
    runs.retain(|run| !run.silent);
    if let Some(live) = runs.iter().filter(is_live).max_by_key(|run| run.ordinal) {
        return Some(live.status);
    }
    let mut latest = None;
    let mut earlier_unfinished = false;
    let mut earlier_finish: Option<Timestamp> = None;
    runs.sort_by_key(|run| run.ordinal);
    for same_ordinal in runs.chunk_by(|a, b| a.ordinal == b.ordinal) {
        for run in same_ordinal {
            let was_outlived = run.status == AgentStatus::Cancelled
                && !run.started
                && run.completed_at.is_some_and(|cancelled| {
                    earlier_unfinished || earlier_finish.is_some_and(|at| at >= cancelled)
                });
            let is_held = run.status == AgentStatus::Queued && run.held;
            if !was_outlived && !is_held {
                latest = Some(run.status);
            }
        }
        for run in same_ordinal {
            if run.status == AgentStatus::Queued {
                continue;
            }
            earlier_unfinished |= run.completed_at.is_none();
            earlier_finish = earlier_finish.max(run.completed_at);
        }
    }
    let status = latest.unwrap_or(AgentStatus::Idle);
    (status != AgentStatus::Unknown).then_some(status)
}

/// The runs of `threads`, in no order.
pub(super) fn runs_of(
    reader: &Reader<'_>,
    threads: &[ThreadId],
) -> Result<Vec<(ThreadId, Run)>, DbError> {
    reader.rows(RUNS, [id_list(threads)], |row| {
        let held = text(row, 3);
        let run = Run {
            ordinal: integer(row, 1)?,
            status: match json::status(&text(row, 2)?) {
                // Clawban's own words, which no run of T3's has.
                AgentStatus::Idle | AgentStatus::Missing => AgentStatus::Unknown,
                status => status,
            },
            held: matches!(held.as_deref(), Some("1" | "true")),
            started: flag(row, 4),
            completed_at: time(row, 5),
            silent: flag(row, 6),
        };
        Some((thread(row, 0)?, run))
    })
}

impl Database {
    /// The thread as the database has it. `None` when it isn't there, or has a shape or status this version doesn't
    /// know; then ask the CLI.
    pub fn thread_snapshot(&self, id: &ThreadId) -> Result<Option<ThreadSnapshot>, DbError> {
        self.read(|reader| {
            let payload = reader.first(PAYLOAD, [id.as_str()], |row| {
                Document::parse(&text(row, 0)?)
            })?;
            let Some(payload) = payload else {
                return Ok(None);
            };
            let runs = runs_of(reader, std::slice::from_ref(id))?;
            let Some(status) = run_status(runs.into_iter().map(|(_, run)| run).collect()) else {
                return Ok(None);
            };
            let pending = reader.first(PENDING, [id.as_str()], |row| integer(row, 0))?;
            let payload = payload.root();
            let pull_requests = payload
                .objects("pullRequests")
                .filter(|pr| pr.text("source") != Some("stack-dismissed"))
                .filter_map(|pr| {
                    let state = pr.object("snapshot").and_then(|s| s.text("state"));
                    json::pull_request(pr, state)
                });
            Ok(Some(ThreadSnapshot {
                pending_request_count: pending.and_then(|n| n.try_into().ok()).unwrap_or(0),
                branch: payload.owned("branch"),
                worktree_path: payload.owned("worktreePath"),
                pull_requests: pull_requests.collect(),
                updated_at: payload.time("updatedAt"),
                settled: Some(payload.text("settledOverride") == Some("settled")),
                title: payload.text("title").map(|t| legacy::title(t).into_owned()),
                model: payload
                    .object("modelSelection")
                    .and_then(ModelSelection::from_object),
                ..ThreadSnapshot::new(id.clone(), status)
            }))
        })
    }
}
