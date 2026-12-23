//! T3 Code's own command, `t3`: starting threads, sending to them, and what the database doesn't have.

use std::sync::Arc;
use std::time::Duration;

use clawban_domain::agent_runtime::ThreadMessage;
use clawban_domain::board::workspace::{T3Project, ThreadModel};
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::card::threads;
use clawban_domain::ids::{ProjectId, ThreadId};
use clawban_domain::pr::PullRequestRef;
use clawban_domain::secrets::Redacted;
use clawban_domain::time::Timestamp;

use super::db::state::ThreadSnapshot;
use super::json::{self, Document, Object};
use super::legacy;
use super::models::{ModelSelection, OptionSelection};
use crate::process::{Invocation, ProcessError, ProcessRunner, Tool};
use crate::rex::redact::Redactor;

const TIMEOUT: Duration = Duration::from_secs(60);
/// What `t3 auth session issue` is asked for: reading and changing threads, for a year.
const TOKEN_REQUEST: [&str; 14] = [
    "auth",
    "session",
    "issue",
    "--scope",
    "orchestration:read",
    "--scope",
    "orchestration:operate",
    "--label",
    "Clawban",
    "--subject",
    "clawban",
    "--ttl",
    "365d",
    "--token-only",
];

/// Why `t3` didn't do something.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CliError {
    #[error("T3 Code's CLI isn't installed at ~/.t3/bin/t3. Open T3 Code once to install it.")]
    NotInstalled,
    /// It couldn't reach T3; the text is its own.
    #[error("{0} Is T3 Code running?")]
    NotRunning(String),
    /// It said no; the text is its own.
    #[error("{0}")]
    Failed(String),
    /// Holds the start of what it printed.
    #[error("Unexpected output from t3 {command}: {output}")]
    Unexpected {
        command: &'static str,
        output: String,
    },
    #[error("T3 started no thread: {0}")]
    NoThreadStarted(String),
    #[error("T3 didn't return a token.")]
    NoToken,
    #[error("Couldn't run t3: {0}")]
    Process(ProcessError),
}

impl From<ProcessError> for CliError {
    fn from(error: ProcessError) -> Self {
        match error {
            ProcessError::NotInstalled(_) => Self::NotInstalled,
            other => Self::Process(other),
        }
    }
}

/// A thread to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartThread {
    pub project: ProjectId,
    /// `None` lets T3 name it.
    pub title: Option<String>,
    pub prompt: String,
    /// The branch a new worktree is cut from; `None` works in the project folder.
    pub base_branch: Option<String>,
    /// The new worktree's branch.
    pub branch: Option<String>,
    pub model: ModelSelection,
}

impl StartThread {
    fn args(&self) -> Vec<String> {
        let mut args: Vec<String> = ["thread", "start", "--json"].map(str::to_owned).into();
        let mut add = |name: &str, value: &str| args.extend([name.to_owned(), value.to_owned()]);
        if let Some(title) = &self.title {
            add("--title", title);
        }
        let filled = |text: &Option<String>| text.clone().filter(|text| !text.is_empty());
        if let Some(base) = filled(&self.base_branch) {
            add("--worktree", &base);
            if let Some(branch) = filled(&self.branch) {
                add("--branch", &branch);
            }
        }
        let ModelSelection { model, options } = &self.model;
        add("--provider", &model.provider);
        add("--model", &model.model);
        for OptionSelection { id, value } in options {
            add("--option", &format!("{id}={}", value.cli_value()));
        }
        args.extend([self.project.as_str().to_owned(), "-".to_owned()]);
        args
    }
}

/// A thread T3 started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartedThread {
    /// As T3 wrote it; it may start with `mcp:`.
    pub id: ThreadId,
    pub link: Option<String>,
}

/// A thread in T3's list of a project's threads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadSummary {
    pub id: ThreadId,
    pub title: String,
    pub status: AgentStatus,
    pub link: Option<String>,
    pub project: Option<ProjectId>,
    pub pull_requests: Vec<PullRequestRef>,
    pub settled: Option<bool>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    /// The thread that started this one.
    pub parent: Option<ThreadId>,
}

impl From<ThreadSummary> for threads::ThreadSummary {
    /// A thread that T3 says nothing about isn't settled.
    fn from(thread: ThreadSummary) -> Self {
        Self {
            id: thread.id,
            title: thread.title,
            status: thread.status,
            link: thread.link,
            created_at: thread.created_at,
            updated_at: thread.updated_at,
            project_id: thread.project,
            pull_requests: thread.pull_requests,
            settled: thread.settled == Some(true),
            parent: thread.parent,
        }
    }
}

/// The threads of several projects.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThreadListing {
    /// Last active first.
    pub threads: Vec<ThreadSummary>,
    /// The projects T3 didn't list, by title, and why.
    pub errors: Vec<(String, CliError)>,
}

/// The `t3` command. Every call starts a process, so make it off the UI thread.
#[derive(Clone)]
pub struct Cli {
    runner: Arc<dyn ProcessRunner>,
}

impl Cli {
    pub fn new(runner: Arc<dyn ProcessRunner>) -> Self {
        Self { runner }
    }

    fn run(
        &self,
        args: impl IntoIterator<Item = impl Into<std::ffi::OsString>>,
        stdin: Option<&str>,
    ) -> Result<String, CliError> {
        let mut invocation = Invocation::new(Tool::T3, args)
            .env("NO_COLOR", "1")
            .timeout(TIMEOUT);
        if let Some(stdin) = stdin {
            invocation = invocation.stdin(stdin);
        }
        let output = self.runner.run(&invocation)?;
        if output.is_success() {
            return Ok(output.stdout_text());
        }
        let (stderr, stdout) = (output.stderr_text(), output.stdout_text());
        let said = [stderr.trim(), stdout.trim()]
            .into_iter()
            .find(|text| !text.is_empty());
        let status = || match output.status {
            Some(status) => format!("t3 exited with {status}"),
            None => "t3 was ended by a signal".to_owned(),
        };
        let said = said.map_or_else(status, str::to_owned);
        let lower = said.to_lowercase();
        Err(
            if lower.contains("connect") || lower.contains("econnrefused") {
                CliError::NotRunning(said)
            } else {
                CliError::Failed(said)
            },
        )
    }

    /// Starts a thread.
    pub fn start(&self, thread: &StartThread) -> Result<StartedThread, CliError> {
        let output = self.run(thread.args(), Some(&thread.prompt))?;
        started_thread(&output).ok_or_else(|| CliError::NoThreadStarted(start_of(&output, 300)))
    }

    /// Sends a message, which waits its turn when the thread is busy.
    pub fn send(&self, thread: &ThreadId, message: &str) -> Result<(), CliError> {
        self.run(["thread", "send", thread.as_str(), "-"], Some(message))?;
        Ok(())
    }

    /// The thread's state and its latest `limit` messages, oldest first. A thread that is gone is `Missing`.
    pub fn conversation(
        &self,
        thread: &ThreadId,
        limit: usize,
        redactor: &Redactor,
    ) -> Result<(ThreadSnapshot, Vec<ThreadMessage>), CliError> {
        let limit = limit.to_string();
        let args = [
            "thread",
            "show",
            "--messages",
            &limit,
            "--json",
            thread.as_str(),
        ];
        let output = match self.run(args, None) {
            Err(CliError::Failed(why) | CliError::NotRunning(why)) if is_missing(&why) => {
                let missing = ThreadSnapshot::new(thread.clone(), AgentStatus::Missing);
                return Ok((missing, Vec::new()));
            }
            output => output?,
        };
        conversation(thread, &output, redactor).ok_or_else(|| CliError::Unexpected {
            command: "thread show",
            output: start_of(&output, 200),
        })
    }

    /// The project's threads, last active first.
    pub fn threads(&self, project: &ProjectId) -> Result<Vec<ThreadSummary>, CliError> {
        let output = self.list(project)?;
        thread_list(&output).ok_or_else(|| CliError::Unexpected {
            command: "thread list",
            output: start_of(&output, 200),
        })
    }

    /// The model last used in the project.
    pub fn last_used_model(&self, project: &ProjectId) -> Result<Option<ThreadModel>, CliError> {
        Ok(last_used_model(&self.list(project)?))
    }

    fn list(&self, project: &ProjectId) -> Result<String, CliError> {
        self.run(
            ["thread", "list", "--project", project.as_str(), "--json"],
            None,
        )
    }

    /// The threads of all of `projects`, which T3 lists one at a time.
    pub fn all_threads(&self, projects: &[T3Project]) -> ThreadListing {
        let mut listing = ThreadListing::default();
        // Each list starts a process that takes about a second.
        std::thread::scope(|scope| {
            let lists: Vec<_> = projects
                .iter()
                .map(|project| (project, scope.spawn(|| self.threads(&project.id))))
                .collect();
            for (project, list) in lists {
                match list.join() {
                    Ok(Ok(threads)) => {
                        listing
                            .threads
                            .extend(threads.into_iter().map(|t| ThreadSummary {
                                project: t.project.or_else(|| Some(project.id.clone())),
                                ..t
                            }))
                    }
                    Ok(Err(error)) => listing.errors.push((project.title.clone(), error)),
                    Err(panic) => std::panic::resume_unwind(panic),
                }
            }
        });
        listing
            .threads
            .sort_by_key(|thread| std::cmp::Reverse(thread.updated_at));
        listing.errors.sort_by(|a, b| a.0.cmp(&b.0));
        listing
    }

    /// A new token that may read and change threads, for [`super::server::Server`].
    pub fn issue_token(&self) -> Result<Redacted<String>, CliError> {
        let output = self.run(TOKEN_REQUEST, None).map_err(|error| match error {
            // What it printed before it was ended may be the token.
            CliError::Process(error) => CliError::Failed(format!("Couldn't run t3: {error}")),
            other => other,
        })?;
        let token = output.trim();
        if token.is_empty() || token.contains(char::is_whitespace) {
            return Err(CliError::NoToken);
        }
        Ok(Redacted::new(token.to_owned()))
    }
}

fn start_of(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

fn is_missing(why: &str) -> bool {
    let why = why.to_lowercase();
    ["not found", "no thread", "no longer available"]
        .iter()
        .any(|words| why.contains(words))
}

/// The thread in the output of `t3 thread start --json`: its JSON, or any text with a thread id in it.
fn started_thread(output: &str) -> Option<StartedThread> {
    let id = json::find_text(output, "threadId").or_else(|| json::find_text(output, "id"));
    if let Some(id) = id {
        return Some(StartedThread {
            id: ThreadId::new(id),
            link: json::find_text(output, "link"),
        });
    }
    let is_id_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':');
    let mut words = output.split(|c| !is_id_char(c));
    let id = words.find_map(|word| {
        let (prefix, id) = word.rsplit_once(':').unwrap_or(("", word));
        let has_prefix = prefix.starts_with(|c: char| c.is_ascii_alphabetic());
        is_uuid(id).then_some(if has_prefix { word } else { id })
    })?;
    Some(StartedThread {
        id: ThreadId::new(id),
        link: None,
    })
}

fn is_uuid(text: &str) -> bool {
    let groups: Vec<_> = text.split('-').collect();
    groups.iter().map(|group| group.len()).eq([8, 4, 4, 4, 12])
        && groups
            .iter()
            .all(|group| group.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn pull_requests(thread: Object<'_>) -> Vec<PullRequestRef> {
    thread
        .objects("pullRequests")
        .filter_map(|pr| json::pull_request(pr, pr.text("state")))
        .collect()
}

fn thread_status(thread: Object<'_>) -> AgentStatus {
    thread
        .text("status")
        .map_or(AgentStatus::Unknown, json::status)
}

fn listed_model(thread: Object<'_>) -> Option<ThreadModel> {
    let part = |key| thread.owned(key).filter(|text| !text.is_empty());
    Some(ThreadModel {
        provider: part("providerInstanceId")?,
        model: part("model")?,
    })
}

/// The output of `t3 thread show --json`, with what was said masked.
fn conversation(
    id: &ThreadId,
    output: &str,
    redactor: &Redactor,
) -> Option<(ThreadSnapshot, Vec<ThreadMessage>)> {
    let document = Document::parse(output)?;
    let thread = document.root().object("thread")?;
    let messages: Vec<_> = document
        .root()
        .objects("messages")
        .filter_map(|message| {
            let by_agent = message.text("role")? == "assistant";
            let text = message.text("text")?;
            Some(ThreadMessage {
                by_agent,
                text: if by_agent {
                    redactor.redact(text)
                } else {
                    redactor.redact(&legacy::message(text))
                },
                at: message.time("createdAt"),
            })
        })
        .collect();
    let picked = thread
        .object("modelSelection")
        .and_then(ModelSelection::from_object);
    let snapshot = ThreadSnapshot {
        link: thread.owned("link"),
        pending_request_count: thread
            .count("pendingRequestCount")
            .and_then(|n| n.try_into().ok())
            .unwrap_or(0),
        branch: thread.owned("branch"),
        worktree_path: thread.owned("worktreePath"),
        pull_requests: pull_requests(thread),
        last_message: messages
            .iter()
            .rfind(|message| message.by_agent)
            .map(|message| message.text.clone()),
        updated_at: thread.time("updatedAt"),
        settled: thread.flag("settled"),
        title: thread.text("title").map(|t| legacy::title(t).into_owned()),
        model: picked.or_else(|| listed_model(thread).map(Into::into)),
        ..ThreadSnapshot::new(id.clone(), thread_status(thread))
    };
    Some((snapshot, messages))
}

/// The output of `t3 thread list --json`. `None` when it isn't a list.
fn thread_list(output: &str) -> Option<Vec<ThreadSummary>> {
    let id = |text: Option<&str>| text.filter(|id| !id.is_empty()).map(ThreadId::from);
    let summary = |document: &Document| {
        let thread = document.root();
        Some(ThreadSummary {
            id: id(thread.text("threadId"))?,
            title: legacy::title(thread.filled("title").unwrap_or("Untitled")).into_owned(),
            status: thread_status(thread),
            link: thread.owned("link"),
            project: thread.text("projectId").map(ProjectId::from),
            pull_requests: pull_requests(thread),
            settled: thread.flag("settled"),
            created_at: thread.time("createdAt"),
            updated_at: thread.time("updatedAt"),
            parent: id(thread.text("parentThreadId")),
        })
    };
    let threads = json::parse_list(output)?;
    Some(threads.iter().filter_map(summary).collect())
}

/// The model of the first listed thread that has one.
fn last_used_model(output: &str) -> Option<ThreadModel> {
    let threads = json::parse_list(output)?;
    threads.iter().find_map(|t| listed_model(t.root()))
}

#[cfg(test)]
mod tests;
