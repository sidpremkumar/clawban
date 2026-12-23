//! What a thread still waits on after its run ended; T3's sidebar calls such a thread "Waiting". T3's CLI reports it as
//! completed, so without this a card would go to In Review while its agent watches a pull request's checks.
//!
//! The rules are T3's: a watched pull request holds the thread until it is merged, a subagent while it runs, and a
//! background task when the agent said it awaits it or it is neither a plain command nor a monitor. T3 counts these only
//! once the latest run has ended, so callers ignore them while the thread runs.

use clawban_domain::card::agent::UNNAMED_WORK;
use clawban_domain::ids::ThreadId;
use clawban_domain::time::Span;
use rusqlite::params;

use super::{Database, DbError, text};
use crate::t3::json::{Document, Object};

const THREAD: &str = include_str!("sql/background_thread.sql");
const PROVIDERS: &str = include_str!("sql/provider_threads.sql");
const SUBAGENTS: &str = include_str!("sql/running_subagents.sql");

/// A subagent that hasn't moved for this long has crashed.
const ABANDONED_AFTER: Span = Span::hours(12);
const LONGEST: usize = 200;

/// What the database says about a thread's background work.
#[derive(Clone, Debug, Default)]
struct Holds {
    thread: Document,
    providers: Vec<Document>,
    /// The titles of the subagents that run; empty for one without.
    subagents: Vec<String>,
}

impl Database {
    /// What the thread waits on, such as `Watching PR #25292`, or `None` when nothing holds it.
    pub fn background_work(&self, id: &ThreadId) -> Result<Option<String>, DbError> {
        let holds = self.read(|reader| {
            let thread = reader.first(THREAD, [id.as_str()], |row| {
                Some((text(row, 0).unwrap_or_default(), text(row, 1)))
            })?;
            let Some((payload, active)) = thread else {
                return Ok(None);
            };
            let providers = reader.rows(PROVIDERS, params![id.as_str(), active], |row| {
                Document::parse(&text(row, 0)?)
            })?;
            let since = reader.cutoff(ABANDONED_AFTER);
            let subagents = reader.rows(SUBAGENTS, params![id.as_str(), since], |row| {
                Some(text(row, 0).unwrap_or_default())
            })?;
            Ok(Some(Holds {
                thread: Document::parse(&payload).unwrap_or_default(),
                providers,
                subagents,
            }))
        })?;
        Ok(holds.and_then(|holds| holds.label()))
    }
}

impl Holds {
    fn label(&self) -> Option<String> {
        let tasks = || {
            let providers = self.providers.iter().map(Document::root);
            providers
                .flat_map(|provider| provider.objects("pendingBackgroundTasks"))
                .find_map(task_label)
        };
        watched_prs(self.thread.root())
            .or_else(|| subagent_label(&self.subagents))
            .or_else(tasks)
    }
}

fn watched_prs(thread: Object<'_>) -> Option<String> {
    let mut numbers: Vec<u64> = Vec::new();
    for pr in thread.objects("pullRequests") {
        let state = pr.object("snapshot").and_then(|s| s.text("state"));
        let is_over = pr.text("source") == Some("stack-dismissed") || state == Some("merged");
        if pr.value("watch").is_none() || is_over {
            continue;
        }
        numbers.extend(pr.count("number").filter(|n| !numbers.contains(n)));
    }
    match numbers[..] {
        [] => None,
        [only] => Some(format!("Watching PR #{only}")),
        _ => {
            let all: Vec<_> = numbers.iter().map(|n| format!("#{n}")).collect();
            Some(format!("Watching PRs {}", all.join(", ")))
        }
    }
}

/// `Subagent: Triage findings`, or `2 subagents: A, B`.
fn subagent_label(titles: &[String]) -> Option<String> {
    let named: Vec<_> = titles
        .iter()
        .map(|title| title.trim())
        .filter(|title| !title.is_empty())
        .collect();
    let label = match (titles.len(), named.first()) {
        (0, _) => return None,
        (1, Some(only)) => format!("Subagent: {only}"),
        (1, None) => "Subagent running".to_owned(),
        (count, Some(_)) => format!("{count} subagents: {}", named.join(", ")),
        (count, None) => format!("{count} subagents running"),
    };
    Some(shortened(&label))
}

fn task_label(task: Object<'_>) -> Option<String> {
    task.text("taskId").filter(|id| !id.is_empty())?;
    let kind = task.text("kind");
    // T3 reads a kind it doesn't know as a background task, which holds the thread.
    let holds = task.flag("awaited") == Some(true) || !matches!(kind, Some("command" | "monitor"));
    holds.then(|| match task.trimmed("description") {
        Some(description) => shortened(description),
        None if kind == Some("subagent") => "Subagent running".to_owned(),
        None => UNNAMED_WORK.to_owned(),
    })
}

fn shortened(text: &str) -> String {
    text.chars().take(LONGEST).collect()
}

#[cfg(test)]
mod tests;
