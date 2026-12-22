//! What the user does to a pull request from Clawban, and their own review commands.

use std::fmt;
use std::sync::Arc;

use clawban_domain::pr::action::ShellCommand;
use clawban_domain::pr::ids::PrId;
use clawban_integrations::github::pictures::{self, Picture, Placement, Posted};
use clawban_integrations::github::review::{self, DraftComment, MergeMethod, Verdict, WorkflowRun};
use clawban_integrations::github::{Client, GhError, action};
use clawban_integrations::process::ProcessRunner;

use super::{Act, Acted, Outbound};

/// Something that changes a pull request on GitHub as the signed-in user, or runs a command of theirs about one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitHubAct {
    /// Comments on the conversation.
    Comment { pr: PrId, body: String },
    /// Puts a picture on it. Refused when the PNG is over [`pictures::SIZE_LIMIT`].
    PostImage {
        pr: PrId,
        /// Its PNG is empty in [`Outbound::entries`].
        picture: Picture,
        placement: Placement,
    },
    /// Comments on a line at once, outside a review.
    LineComment {
        pr: PrId,
        /// The commit the line numbers are from.
        head_sha: String,
        comment: DraftComment,
    },
    SubmitReview {
        pr: PrId,
        /// The commit the line numbers are from.
        head_sha: String,
        verdict: Verdict,
        /// May be empty.
        summary: String,
        comments: Vec<DraftComment>,
    },
    /// Answers a review thread.
    Reply {
        pr: PrId,
        /// [`review::Thread::id`].
        thread: String,
        body: String,
    },
    /// Resolves a review thread, or opens it again.
    SetResolved {
        pr: PrId,
        /// [`review::Thread::id`].
        thread: String,
        resolved: bool,
    },
    /// Asks people to review, also those who did already.
    RequestReviewers { pr: PrId, logins: Vec<String> },
    /// Takes back that they were asked.
    RemoveReviewers { pr: PrId, logins: Vec<String> },
    /// Runs the failed jobs of a workflow again.
    RerunFailed(WorkflowRun),
    Merge {
        pr: PrId,
        method: MergeMethod,
        /// Past rules that aren't met.
        as_admin: bool,
    },
    /// Runs one of the user's review commands, for up to five minutes.
    RunAction { pr: PrId, command: ShellCommand },
}

/// What came of a [`GitHubAct`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitHubDone {
    /// GitHub took it.
    Sent,
    /// [`GitHubAct::RunAction`] ran. Whether the command worked is in the outcome.
    Ran(action::Outcome),
    /// [`GitHubAct::PostImage`] put the picture there.
    Posted(Posted),
}

impl GitHubAct {
    pub(super) fn run(
        &self,
        github: &Client,
        programs: &dyn ProcessRunner,
    ) -> Result<GitHubDone, GhError> {
        match self {
            Self::Comment { pr, body } => review::comment(github, pr, body)?,
            Self::PostImage {
                pr,
                picture,
                placement,
            } => {
                let posted = pictures::post(github, pr, picture, *placement)?;
                return Ok(GitHubDone::Posted(posted));
            }
            Self::LineComment {
                pr,
                head_sha,
                comment,
            } => review::line_comment(github, pr, head_sha, comment)?,
            Self::SubmitReview {
                pr,
                head_sha,
                verdict,
                summary,
                comments,
            } => review::submit(github, pr, head_sha, *verdict, summary, comments)?,
            Self::Reply { thread, body, .. } => review::reply(github, thread, body)?,
            Self::SetResolved {
                thread, resolved, ..
            } => review::set_resolved(github, thread, *resolved)?,
            Self::RequestReviewers { pr, logins } => review::request_reviewers(github, pr, logins)?,
            Self::RemoveReviewers { pr, logins } => review::remove_reviewers(github, pr, logins)?,
            Self::RerunFailed(run) => review::rerun_failed(github, run)?,
            Self::Merge {
                pr,
                method,
                as_admin,
            } => review::merge(github, pr, *method, *as_admin)?,
            Self::RunAction { command, .. } => {
                return Ok(GitHubDone::Ran(action::run(programs, command)));
            }
        }
        Ok(GitHubDone::Sent)
    }

    /// The act as it is remembered: without a picture's bytes, which would add up to gigabytes.
    fn remembered(&self) -> Self {
        let mut act = self.clone();
        if let Self::PostImage { picture, .. } = &mut act {
            picture.png = Arc::default();
        }
        act
    }
}

impl fmt::Display for GitHubAct {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Comment { pr, body } => write!(f, "comment on {pr}: {body}"),
            Self::PostImage {
                pr,
                picture,
                placement,
            } => {
                write!(f, "put the picture {} on {pr} ({placement})", picture.name)?;
                match &picture.caption {
                    Some(caption) => write!(f, ": {caption}"),
                    None => Ok(()),
                }
            }
            Self::LineComment { pr, comment, .. } => {
                let DraftComment { path, line, .. } = comment;
                write!(f, "comment on {pr} at {path}:{line}: {}", comment.body)
            }
            Self::SubmitReview {
                pr,
                verdict,
                summary,
                comments,
                ..
            } => {
                let what = match verdict {
                    Verdict::Comment => "review",
                    Verdict::Approve => "approve",
                    Verdict::RequestChanges => "request changes on",
                };
                write!(f, "{what} {pr} with {} line comments", comments.len())?;
                if summary.is_empty() {
                    return Ok(());
                }
                write!(f, ": {summary}")
            }
            Self::Reply { pr, thread, body } => write!(f, "reply to {thread} on {pr}: {body}"),
            Self::SetResolved {
                pr,
                thread,
                resolved,
            } => {
                let what = if *resolved { "resolve" } else { "reopen" };
                write!(f, "{what} {thread} on {pr}")
            }
            Self::RequestReviewers { pr, logins } => {
                write!(f, "ask {} to review {pr}", logins.join(", "))
            }
            Self::RemoveReviewers { pr, logins } => {
                write!(f, "stop asking {} to review {pr}", logins.join(", "))
            }
            Self::RerunFailed(run) => {
                write!(f, "rerun the failed jobs of run {} in {}", run.id, run.repo)
            }
            Self::Merge {
                pr,
                method,
                as_admin,
            } => {
                let how = if *as_admin { " as admin" } else { "" };
                write!(f, "merge {pr}{how}: {}", method.title())
            }
            Self::RunAction { pr, command } => write!(f, "run for {pr}: {}", command.text()),
        }
    }
}

impl Outbound {
    /// Does `act` on GitHub, or runs the user's command. It blocks until GitHub answered or the command ended.
    pub fn change_github(&self, act: &GitHubAct) -> Acted<GitHubDone, GhError> {
        self.act(Act::ChangeGitHub(act.remembered()), |hands| {
            hands.change_github(act)
        })
    }
}

#[cfg(test)]
mod tests;
