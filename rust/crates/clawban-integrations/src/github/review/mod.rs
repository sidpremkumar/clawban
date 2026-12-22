//! Reviewing a pull request: what a reviewer reads, and what they send back.

pub mod linear;
mod nodes;
pub mod queue;
mod reading;
mod writing;

use std::collections::BTreeMap;
use std::time::Duration;

use clawban_domain::pr::{PrChecks, PrMergeable, PrReview, PrState};
use clawban_domain::time::{Span, Timestamp};
use serde::Deserialize;

pub use super::diff::Side;
use clawban_domain::pr::ids::PrId;
use clawban_domain::pr::labels::Label;
pub use reading::{assignable_users, detail, files};
pub use writing::{
    DraftComment, MergeMethod, Verdict, WorkflowRun, comment, line_comment, merge,
    remove_reviewers, reply, request_reviewers, rerun_failed, set_resolved, submit,
};

const TIMEOUT: Duration = Duration::from_secs(90);

/// Someone on GitHub.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub login: String,
    pub avatar_url: Option<String>,
}

/// A pull request in a review queue.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PrSummary {
    pub id: PrId,
    pub title: String,
    pub author: Option<Person>,
    pub state: PrState,
    pub is_draft: bool,
    pub review: PrReview,
    pub checks: PrChecks,
    pub additions: u64,
    pub deletions: u64,
    pub changed_files: u64,
    pub comments: u64,
    pub updated_at: Option<Timestamp>,
    pub labels: Vec<Label>,
    /// The viewer reviewed it, and nobody asked them again.
    pub is_reviewed_by_viewer: bool,
    /// Unresolved review threads by who opened them, as [`plain_login`] spells it.
    pub open_threads: BTreeMap<String, usize>,
}

impl PrSummary {
    /// The unresolved threads these accounts opened, such as the review bots the user follows.
    pub fn open_threads_by<'a>(&self, logins: impl IntoIterator<Item = &'a str>) -> usize {
        logins
            .into_iter()
            .filter_map(|login| self.open_threads.get(&plain_login(login)))
            .sum()
    }
}

/// A login in lowercase, without the `[bot]` GitHub puts after an app's.
pub fn plain_login(login: &str) -> String {
    let login = login.trim().to_lowercase();
    login.strip_suffix("[bot]").unwrap_or(&login).to_owned()
}

/// A pull request with everything a reviewer reads, except its files ([`files`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrDetail {
    pub summary: PrSummary,
    /// Markdown; [`blocks`](super::body::blocks) reads it together with `body_html`.
    pub body: String,
    pub body_html: String,
    pub base: String,
    pub head: String,
    pub head_sha: String,
    pub mergeable: PrMergeable,
    pub merge_state: MergeState,
    pub can_merge_as_admin: bool,
    /// Who was asked to review and still has to, then who did.
    pub reviewers: Vec<Reviewer>,
    /// Comments and reviews, oldest first.
    pub timeline: Vec<TimelineItem>,
    pub threads: Vec<Thread>,
    pub checks: Vec<Check>,
    /// The login asking.
    pub viewer: String,
}

impl PrDetail {
    /// How many checks ended this way.
    pub fn count(&self, outcome: CheckOutcome) -> usize {
        self.checks.iter().filter(|c| c.outcome == outcome).count()
    }
}

/// What stands between a pull request and its merge, as GitHub's merge button sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MergeState {
    /// Its branch has to be brought up to date first.
    Behind,
    /// A rule isn't met, such as a missing review.
    Blocked,
    Clean,
    /// It conflicts with its base.
    Dirty,
    Draft,
    HasHooks,
    /// Mergeable, but a check that isn't required fails.
    Unstable,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReviewState {
    Approved,
    ChangesRequested,
    Dismissed,
    /// Written, but not sent.
    Pending,
    #[default]
    #[serde(other)]
    Commented,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reviewer {
    pub who: ReviewerName,
    /// Their latest review. `None` while they are asked for one.
    pub review: Option<ReviewState>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ReviewerName {
    Person(Person),
    Team(String),
}

/// A comment on the conversation, or a review with its summary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelineItem {
    pub id: String,
    /// `None` for a comment.
    pub review: Option<ReviewState>,
    pub author: Option<Person>,
    pub body: String,
    pub body_html: String,
    pub at: Option<Timestamp>,
    pub url: Option<String>,
}

/// A conversation on a line of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thread {
    pub id: String,
    pub path: String,
    pub line: Option<u32>,
    pub start_line: Option<u32>,
    pub side: Side,
    pub is_resolved: bool,
    /// The line has changed since.
    pub is_outdated: bool,
    pub comments: Vec<ThreadComment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadComment {
    pub id: String,
    pub author: Option<Person>,
    pub body: String,
    pub at: Option<Timestamp>,
    pub url: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CheckOutcome {
    Passed,
    Failed,
    Pending,
    Skipped,
}

/// A check run, or a commit status from a service that still uses those.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    /// What a commit status says about itself.
    pub note: Option<String>,
    pub outcome: CheckOutcome,
    pub url: Option<String>,
    pub is_required: bool,
    pub took: Option<Span>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    Added,
    Removed,
    Renamed,
    #[default]
    #[serde(other)]
    Modified,
}

impl FileStatus {
    /// Git's letter for it.
    pub const fn letter(self) -> char {
        match self {
            Self::Added => 'A',
            Self::Removed => 'D',
            Self::Renamed => 'R',
            Self::Modified => 'M',
        }
    }
}

/// A file a pull request changes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
pub struct ChangedFile {
    #[serde(rename = "filename")]
    pub path: String,
    #[serde(rename = "previous_filename")]
    pub previous_path: Option<String>,
    #[serde(default)]
    pub status: FileStatus,
    #[serde(default)]
    pub additions: u64,
    #[serde(default)]
    pub deletions: u64,
    /// For [`parse`](super::diff::parse). GitHub leaves it out for binary and very large files.
    pub patch: Option<String>,
}
