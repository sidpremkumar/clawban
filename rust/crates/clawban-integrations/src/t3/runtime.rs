//! T3 Code as one of the runtimes Clawban runs agents in.

use std::collections::{BTreeSet, HashMap};
use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Mutex, PoisonError};

use clawban_domain::agent_runtime::{
    AgentRuntime, AgentSnapshot, Capability, ReadRequest, RuntimeError, RuntimeKind, SendRequest,
    SettleRequest, StartIn, StartRequest, Started, ThreadMessage,
};
use clawban_domain::board::workspace::ThreadModel;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::ids::{ProjectId, ThreadId};
use clawban_domain::time::{Span, Timestamp};

use super::cli::{CliError, StartThread};
use super::db::state::ThreadSnapshot;
use super::db::{ChangeStamp, Reading};
use super::models::{self, ModelSelection, OptionSelection};
use super::requests::Waiting;
use super::server::{Server, ServerError};
use crate::rex::redact::Redactor;

/// How often the CLI is asked even though the database answers, to notice that T3 changed its layout.
const CROSS_CHECK_EVERY: Span = Span::minutes(5);
/// Enough to hold the agent's last message.
const LATEST_MESSAGES: usize = 3;

/// How the reads went so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReadCounts {
    pub database: usize,
    pub cli: usize,
    /// How often the two disagreed. The CLI's answer was used.
    pub disagreements: usize,
}

#[derive(Default)]
struct Reads {
    /// When the CLI last said how a thread is, and the status the database had then.
    threads: HashMap<ThreadId, (Timestamp, AgentStatus)>,
    counts: ReadCounts,
}

/// Runs agents in T3 Code. Every call blocks, so make it off the UI thread.
pub struct T3Runtime {
    server: Server,
    redactor: Arc<Redactor>,
    reads: Mutex<Reads>,
}

impl T3Runtime {
    /// `redactor` masks what was said in a thread and what a card says it waits for.
    pub fn new(server: Server, redactor: Arc<Redactor>) -> Self {
        Self {
            server,
            redactor,
            reads: Mutex::default(),
        }
    }

    pub fn read_counts(&self) -> ReadCounts {
        self.reads().counts
    }

    /// Whether T3 may have written anything since `last`: [`super::db::Database::changed_since`]. While it hasn't, no
    /// thread's status needs asking for, except now and then for what only the CLI or the clock can change.
    pub fn changed_since(&self, last: Option<ChangeStamp>) -> Reading<Option<ChangeStamp>> {
        self.server.database.changed_since(last)
    }

    fn reads(&self) -> std::sync::MutexGuard<'_, Reads> {
        self.reads.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The thread's state, from the database when that can say. The CLI takes a second to start, but it has the agent's
    /// last message, so it is asked whenever the status changed: what Clawban says about a change quotes that message.
    fn snapshot(&self, thread: &ThreadId) -> Result<ThreadSnapshot, CliError> {
        let now: Timestamp = self.server.clock.now().into();
        let stored = self.server.database.thread_snapshot(thread).ok().flatten();
        if let Some(stored) = &stored {
            let mut reads = self.reads();
            let known = reads.threads.get(thread);
            let is_fresh = known.is_some_and(|(at, status)| {
                now.since(*at) < CROSS_CHECK_EVERY && *status == stored.status
            });
            if is_fresh {
                reads.counts.database += 1;
                return Ok(stored.clone());
            }
        }
        let (told, _) = self
            .server
            .cli
            .conversation(thread, LATEST_MESSAGES, &self.redactor)?;
        let mut reads = self.reads();
        // The database's status, so a lasting disagreement doesn't send every read to the CLI.
        let status = stored.as_ref().map_or(told.status, |stored| stored.status);
        // The CLI is asked about an older one anyway.
        reads
            .threads
            .retain(|_, (at, _)| now.since(*at) < CROSS_CHECK_EVERY);
        reads.threads.insert(thread.clone(), (now, status));
        reads.counts.cli += 1;
        if stored.is_some_and(|stored| !stored.agrees_with(&told)) {
            reads.counts.disagreements += 1;
        }
        Ok(told)
    }

    /// The model for a new thread in `project` when the user chose none.
    fn automatic_model(&self, project: &ProjectId) -> ModelSelection {
        let default = self.server.database.project_default_model(project);
        let default = default.ok().flatten();
        let last_used = match default {
            Some(_) => None,
            None => self.server.cli.last_used_model(project).ok().flatten(),
        };
        models::choose(default, last_used)
    }

    /// What a new thread in `project` runs on: `options` go over the model's own.
    fn selection(
        &self,
        project: &ProjectId,
        model: Option<&ThreadModel>,
        options: &[OptionSelection],
    ) -> ModelSelection {
        let mut selection = match model {
            Some(model) => model.clone().into(),
            None => self.automatic_model(project),
        };
        for OptionSelection { id, value } in options {
            selection.set_option(id, value.clone());
        }
        selection
    }
}

impl From<CliError> for RuntimeError {
    fn from(error: CliError) -> Self {
        match error {
            CliError::NotInstalled => Self::NotInstalled(RuntimeKind::T3),
            other => Self::Failed(other.to_string()),
        }
    }
}

impl From<ServerError> for RuntimeError {
    fn from(error: ServerError) -> Self {
        match error {
            ServerError::Cli(error) | ServerError::NotSent(error) => error.into(),
            other => Self::Failed(other.to_string()),
        }
    }
}

fn filled(text: Option<&String>) -> Option<String> {
    text.filter(|text| !text.is_empty()).cloned()
}

impl AgentRuntime for T3Runtime {
    fn kind(&self) -> RuntimeKind {
        RuntimeKind::T3
    }

    fn capabilities(&self) -> BTreeSet<Capability> {
        BTreeSet::from([
            Capability::Unsettle,
            Capability::Retitle,
            Capability::SteerSend,
            Capability::WaitingRequestForms,
        ])
    }

    fn is_installed(&self) -> bool {
        let launcher = self.server.paths.launcher().metadata();
        launcher.is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
    }

    fn start(&self, request: &StartRequest) -> Result<Started, RuntimeError> {
        let StartIn::T3 {
            project,
            model,
            options,
        } = &request.start_in
        else {
            return Err(RuntimeError::Failed("Missing T3 project ID.".to_owned()));
        };
        let in_worktree =
            |name: &Option<String>| filled(name.as_ref()).filter(|_| request.use_worktree);
        let started = self.server.cli.start(&StartThread {
            project: project.clone(),
            title: request.title.clone(),
            prompt: request.prompt.clone(),
            base_branch: in_worktree(&request.base_branch),
            branch: in_worktree(&request.branch),
            model: self.selection(project, model.as_ref(), options),
        })?;
        Ok(Started {
            thread: started.id,
            link: started.link,
            runtime: RuntimeKind::T3,
            rex: None,
            // T3 makes the worktree once the thread runs; the next read has them.
            branch: None,
            worktree_path: None,
        })
    }

    fn send(&self, agent: &CardAgent, request: &SendRequest) -> Result<(), RuntimeError> {
        Ok(self.server.cli.send(&agent.thread_id, &request.message)?)
    }

    fn read(
        &self,
        agent: &CardAgent,
        request: ReadRequest,
    ) -> Result<Vec<ThreadMessage>, RuntimeError> {
        let thread = &agent.thread_id;
        let (snapshot, messages) =
            self.server
                .cli
                .conversation(thread, request.limit, &self.redactor)?;
        if snapshot.status == AgentStatus::Missing {
            return Err(RuntimeError::ThreadMissing(thread.clone()));
        }
        Ok(messages)
    }

    fn status(&self, agent: &CardAgent) -> Result<AgentSnapshot, RuntimeError> {
        let id = &agent.thread_id;
        let snapshot = self.snapshot(id)?;
        let database = &self.server.database;
        let waiting = database
            .waiting_requests(id, &self.redactor)
            .unwrap_or_default();
        let waiting = Waiting::of(&waiting);
        let background_work = if snapshot.status.is_active() {
            None
        } else {
            database.background_work(id).ok().flatten()
        };
        Ok(AgentSnapshot {
            link: snapshot.link,
            pending_request_count: snapshot.pending_request_count,
            waiting_kind: waiting.as_ref().map(|waiting| waiting.kind),
            waiting_request: waiting.map(|waiting| waiting.title),
            background_work,
            branch: snapshot.branch,
            worktree_path: snapshot.worktree_path,
            pull_requests: Some(snapshot.pull_requests),
            last_message: snapshot.last_message,
            updated_at: snapshot.updated_at,
            settled: snapshot.settled,
            title: snapshot.title,
            ..AgentSnapshot::new(id.clone(), RuntimeKind::T3, snapshot.status)
        })
    }

    /// The app opens the thread's link; T3 needs nothing else.
    fn focus(&self, _: &CardAgent) -> Result<Option<String>, RuntimeError> {
        Ok(None)
    }

    fn settle(&self, agent: &CardAgent, request: SettleRequest) -> Result<(), RuntimeError> {
        Ok(self.server.set_settled(&agent.thread_id, request.settled)?)
    }
}

#[cfg(test)]
mod tests;
