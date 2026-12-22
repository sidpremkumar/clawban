//! Why a thread's latest run failed. T3's CLI only says that it did.

use clawban_domain::card::needs_you::GENERIC_FAILURE;
use clawban_domain::ids::ThreadId;
use clawban_domain::time::Timestamp;

use super::{Database, DbError, text, time};

const LATEST: &str = include_str!("sql/latest_failure.sql");

/// A failed run's error.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Failure {
    /// T3's heading, such as "Workspace preparation failed".
    pub title: Option<String>,
    pub message: Option<String>,
    /// Such as `workspace_preparation_failed`.
    pub code: Option<String>,
    /// Such as `provider_error`.
    pub class: Option<String>,
    pub failed_at: Option<Timestamp>,
}

impl Failure {
    /// What a card keeps of it: the heading and the message.
    pub fn describe(&self) -> String {
        match (&self.title, &self.message) {
            (Some(title), Some(message)) if !message.starts_with(title.as_str()) => {
                format!("{title}: {message}")
            }
            (_, Some(text)) | (Some(text), None) => text.clone(),
            (None, None) => GENERIC_FAILURE.to_owned(),
        }
    }
}

/// What to do about a failure, given what [`Failure::describe`] said.
pub fn suggested_fix(failure: Option<&str>, branch: Option<&str>) -> String {
    let lower = failure.unwrap_or_default().to_lowercase();
    if lower.contains("branch_already_exists") {
        let name = branch.map(|b| format!(" ({b})")).unwrap_or_default();
        return format!(
            "A git branch with this name{name} already exists, often from an earlier attempt on this card. Check \
             nothing still needs it, delete or rename it, then Retry in T3."
        );
    }
    let is_unapproved = lower.contains("worktreelayout in t3.json") && lower.contains("approved");
    if is_unapproved {
        "This repo makes its worktrees with its own command (worktreeLayout in t3.json, e.g. Clove), and T3 runs it \
         only once it's approved. Approve it in T3 Code (the project's settings, Worktree layout), then Retry in T3."
    } else if lower.contains("worktree layout command") {
        "The worktreeLayout command in the repo's t3.json failed. If it's Clove's, check clove is installed and \
         `clove init` has run in the repo, then Retry in T3."
    } else {
        "Check the error, then Retry in T3."
    }
    .to_owned()
}

impl Database {
    /// Why the thread's latest run failed; `None` when it didn't.
    pub fn latest_failure(&self, id: &ThreadId) -> Result<Option<Failure>, DbError> {
        self.read(|reader| {
            reader.first(LATEST, [id.as_str()], |row| {
                let filled = |column| text(row, column).filter(|text| !text.is_empty());
                Some(Failure {
                    failed_at: time(row, 0),
                    title: filled(1),
                    message: filled(2),
                    code: filled(3),
                    class: filled(4),
                })
            })
        })
    }
}
