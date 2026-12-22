//! What a reviewer sends back. Each call changes something on GitHub as the signed-in user.

use serde::Serialize;
use serde::de::IgnoredAny;
use url::Url;

use super::{Side, TIMEOUT};
use crate::github::client::{Client, GhError, Var, gh};
use clawban_domain::pr::ids::{PrId, RepoId};

const REPLY: &str = include_str!("../queries/reply_to_thread.graphql");
const RESOLVE: &str = include_str!("../queries/resolve_thread.graphql");
const UNRESOLVE: &str = include_str!("../queries/unresolve_thread.graphql");

/// A comment on a line, or on the lines from `start_line` to `line`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DraftComment {
    pub path: String,
    pub line: u32,
    pub start_line: Option<u32>,
    pub side: Side,
    pub body: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Verdict {
    Comment,
    Approve,
    RequestChanges,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MergeMethod {
    Squash,
    Merge,
    Rebase,
}

impl MergeMethod {
    /// GitHub's words for its button.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Squash => "Squash and merge",
            Self::Merge => "Create a merge commit",
            Self::Rebase => "Rebase and merge",
        }
    }

    const fn flag(self) -> &'static str {
        match self {
            Self::Squash => "--squash",
            Self::Merge => "--merge",
            Self::Rebase => "--rebase",
        }
    }
}

#[derive(Serialize)]
struct CommentBody<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    commit_id: Option<&'a str>,
    path: &'a str,
    line: u32,
    side: Side,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_side: Option<Side>,
    body: &'a str,
}

impl<'a> CommentBody<'a> {
    fn new(comment: &'a DraftComment, commit_id: Option<&'a str>) -> Self {
        // GitHub refuses a range of one line.
        let start_line = comment.start_line.filter(|start| *start != comment.line);
        Self {
            commit_id,
            path: &comment.path,
            line: comment.line,
            side: comment.side,
            start_line,
            start_side: start_line.map(|_| comment.side),
            body: &comment.body,
        }
    }
}

/// Comments on the conversation.
pub fn comment(client: &Client, pr: &PrId, body: &str) -> Result<(), GhError> {
    #[derive(Serialize)]
    struct Body<'a> {
        body: &'a str,
    }
    let path = format!("repos/{}/issues/{}/comments", pr.repo, pr.number);
    send(client, "POST", &path, &Body { body })
}

/// Comments on a line at once, outside a review. `head_sha` is the commit the line numbers are from.
pub fn line_comment(
    client: &Client,
    pr: &PrId,
    head_sha: &str,
    comment: &DraftComment,
) -> Result<(), GhError> {
    let path = format!("repos/{}/pulls/{}/comments", pr.repo, pr.number);
    let body = CommentBody::new(comment, Some(head_sha));
    send(client, "POST", &path, &body)
}

/// Sends one review: the verdict, a summary (may be empty) and the line comments.
pub fn submit(
    client: &Client,
    pr: &PrId,
    head_sha: &str,
    verdict: Verdict,
    summary: &str,
    comments: &[DraftComment],
) -> Result<(), GhError> {
    #[derive(Serialize)]
    struct Body<'a> {
        event: Verdict,
        #[serde(skip_serializing_if = "str::is_empty")]
        commit_id: &'a str,
        #[serde(skip_serializing_if = "str::is_empty")]
        body: &'a str,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        comments: Vec<CommentBody<'a>>,
    }
    let body = Body {
        event: verdict,
        commit_id: head_sha,
        body: summary,
        comments: comments.iter().map(|c| CommentBody::new(c, None)).collect(),
    };
    let path = format!("repos/{}/pulls/{}/reviews", pr.repo, pr.number);
    send(client, "POST", &path, &body)
}

/// Asks people to review, also those who did already.
pub fn request_reviewers(client: &Client, pr: &PrId, logins: &[String]) -> Result<(), GhError> {
    change_reviewers(client, "POST", pr, logins)
}

/// Takes back that they were asked.
pub fn remove_reviewers(client: &Client, pr: &PrId, logins: &[String]) -> Result<(), GhError> {
    change_reviewers(client, "DELETE", pr, logins)
}

fn change_reviewers(
    client: &Client,
    method: &str,
    pr: &PrId,
    logins: &[String],
) -> Result<(), GhError> {
    #[derive(Serialize)]
    struct Body<'a> {
        reviewers: &'a [String],
    }
    if logins.is_empty() {
        return Ok(());
    }
    let path = format!("repos/{}/pulls/{}/requested_reviewers", pr.repo, pr.number);
    send(client, method, &path, &Body { reviewers: logins })
}

/// Answers a review thread.
pub fn reply(client: &Client, thread_id: &str, body: &str) -> Result<(), GhError> {
    mutate(
        client,
        REPLY,
        &[Var::Text("id", thread_id), Var::Text("body", body)],
    )
}

/// Resolves a review thread, or opens it again.
pub fn set_resolved(client: &Client, thread_id: &str, resolved: bool) -> Result<(), GhError> {
    let query = if resolved { RESOLVE } else { UNRESOLVE };
    mutate(client, query, &[Var::Text("id", thread_id)])
}

/// Merges it. `as_admin` merges past rules that aren't met.
pub fn merge(
    client: &Client,
    pr: &PrId,
    method: MergeMethod,
    as_admin: bool,
) -> Result<(), GhError> {
    let url = pr.url();
    let mut args = vec!["pr", "merge", &url, method.flag()];
    args.extend(as_admin.then_some("--admin"));
    client.success(gh(args).timeout(TIMEOUT)).map(drop)
}

/// A run of a GitHub Actions workflow.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorkflowRun {
    pub repo: RepoId,
    pub id: u64,
}

impl WorkflowRun {
    /// The run a check's link belongs to: `https://github.com/o/r/actions/runs/123/job/456`. `None` for a check from
    /// elsewhere, which can't be run again from here.
    pub fn of_check(url: &str) -> Option<Self> {
        let url = Url::parse(url).ok()?;
        if url.host_str() != Some("github.com") {
            return None;
        }
        let mut parts = url.path_segments()?;
        let repo = RepoId::new(parts.next()?, parts.next()?)?;
        if (parts.next()?, parts.next()?) != ("actions", "runs") {
            return None;
        }
        Some(Self {
            repo,
            id: parts.next()?.parse().ok()?,
        })
    }
}

/// Runs its failed jobs again.
pub fn rerun_failed(client: &Client, run: &WorkflowRun) -> Result<(), GhError> {
    let (id, repo) = (run.id.to_string(), run.repo.to_string());
    let args = ["run", "rerun", &id, "--failed", "--repo", &repo];
    client.success(gh(args).timeout(TIMEOUT)).map(drop)
}

/// A mutation GitHub refused can still come with data, all of it null.
fn mutate(client: &Client, query: &str, vars: &[Var<'_>]) -> Result<(), GhError> {
    let answer = client.graphql::<IgnoredAny>(query, vars, TIMEOUT)?;
    answer.whole().map(drop)
}

fn send(client: &Client, method: &str, path: &str, body: &impl Serialize) -> Result<(), GhError> {
    let body = serde_json::to_vec(body).map_err(|e| GhError::Failed(e.to_string()))?;
    // The text goes through stdin, so it isn't in the process list.
    let invocation = gh(["api", "-X", method, path, "--input", "-"]).stdin(body);
    client.success(invocation.timeout(TIMEOUT)).map(drop)
}
