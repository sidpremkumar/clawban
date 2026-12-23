//! The reasons a worktree stays.

use std::path::PathBuf;

use super::occupants::Occupant;

/// How many files or branches a reason names.
pub(super) const NAMED: usize = 3;

/// A reason not to remove a worktree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Violation {
    NoBranch,
    NoPr {
        branch: String,
    },
    ClosedUnmerged {
        url: Option<String>,
    },
    NotMerged {
        state: String,
    },
    ManyPrs {
        count: usize,
        branch: String,
    },
    PrUnknown(String),
    /// The only pull requests with its branch's name come from another repository, such as a fork.
    ForeignPr {
        branch: String,
        /// `owner/name`. `None` when GitHub doesn't say, as for a fork that was deleted.
        from: Option<String>,
    },
    NoMergedHead,
    /// The worktree has other commits than the merged pull request.
    OtherHead {
        worktree: String,
        merged: String,
    },
    HeadUnknown(String),
    Uncommitted {
        count: usize,
    },
    UncommittedUnknown(String),
    /// Files git ignores that the project folder doesn't have, or has with something else in them.
    IgnoredOnlyHere {
        /// The first few.
        files: Vec<String>,
        count: usize,
    },
    /// A rebase, merge or the like that isn't finished.
    UnderWay(&'static str),
    UnderWayUnknown(String),
    /// Files git was told not to look at, so that no change in them shows.
    Hidden {
        /// The first few.
        files: Vec<String>,
        count: usize,
    },
    Submodules {
        /// The first few.
        folders: Vec<String>,
        count: usize,
    },
    /// Other worktrees or repositories in it.
    Nested {
        /// The first few.
        folders: Vec<String>,
        count: usize,
    },
    ContentUnknown(String),
    /// Stashes in a clone that the project doesn't have. They are deleted with it.
    Stashed {
        count: usize,
    },
    /// Commits in a clone, on other branches than the one it is on, that neither a remote nor the project has.
    UnpushedElsewhere {
        count: usize,
        /// The first few.
        branches: Vec<String>,
        /// How many branches they are on.
        of: usize,
    },
    CloneUnknown(String),
    /// The project had the clone's stashes and commits too when it was checked, and doesn't any more.
    GoneFromProject,
    Unpushed {
        count: u64,
    },
    UnpushedUnknown(String),
    /// A program has something in it open.
    Occupied(Occupant),
    OccupantsUnknown(String),
    MainRepo,
    /// `git worktree lock`, with the reason given.
    Locked(String),
    LockUnknown(String),
    Unresolvable(PathBuf),
    /// The path is a link to somewhere else.
    Link,
    /// The path led to another folder when it was about to be removed than when it was checked.
    Moved(PathBuf),
    /// Not in a folder where this repo's worktrees are.
    OutsideManagedRoot,
    ChangedAfterMerge {
        file: String,
    },
    NoMergeTime,
}

impl Violation {
    /// The reason in a few words, as in "Kept: 2 unpushed commits".
    pub fn summary(&self) -> String {
        let counted = |count: u64, what: &str| match count {
            1 => format!("1 {what}"),
            _ => format!("{count} {what}s"),
        };
        let short = |sha: &str| sha.get(..7).unwrap_or(sha).to_owned();
        match self {
            Self::NoBranch => "Detached HEAD (no branch to verify PR)".to_owned(),
            Self::NoPr { branch } => format!("No PR found for branch {branch}"),
            Self::ClosedUnmerged { .. } => "PR closed without merge".to_owned(),
            Self::NotMerged { state } => format!("PR is {}, not merged", state.to_lowercase()),
            Self::ManyPrs { count, branch } => {
                format!("Ambiguous PR match ({count} PRs for {branch})")
            }
            Self::PrUnknown(why) => format!("PR check failed: {why}"),
            Self::ForeignPr { branch, from } => match from {
                Some(from) => format!("PR for {branch} is from another repository ({from})"),
                None => format!("PR for {branch} is from an unknown repository"),
            },
            Self::NoMergedHead => "Merged PR is missing head commit SHA".to_owned(),
            Self::OtherHead { worktree, merged } => format!(
                "HEAD ({}) does not match merged PR ({})",
                short(worktree),
                short(merged)
            ),
            Self::HeadUnknown(why) => format!("Could not read HEAD: {why}"),
            Self::Uncommitted { count } => counted(*count as u64, "uncommitted change"),
            Self::UncommittedUnknown(why) => format!("Working tree check failed: {why}"),
            Self::IgnoredOnlyHere { files, count } => {
                let what = match count {
                    1 => "Ignored file",
                    _ => "Ignored files",
                };
                format!("{what} not saved anywhere else: {}", named(files, *count))
            }
            Self::UnderWay(what) => format!("{what} is under way"),
            Self::UnderWayUnknown(why) => {
                format!("Check for a rebase or merge under way failed: {why}")
            }
            Self::Hidden { files, count } => {
                format!("Git was told not to look at {}", named(files, *count))
            }
            Self::Submodules { folders, count } => {
                let what = match count {
                    1 => "Submodule",
                    _ => "Submodules",
                };
                format!("{what} inside it: {}", named(folders, *count))
            }
            Self::Nested { folders, count } => {
                let what = match count {
                    1 => "Another repository",
                    _ => "Other repositories",
                };
                format!("{what} inside it: {}", named(folders, *count))
            }
            Self::ContentUnknown(why) => {
                format!("Check for hidden files and other repositories failed: {why}")
            }
            Self::Stashed { count: 1 } => "1 stash in this clone".to_owned(),
            Self::Stashed { count } => format!("{count} stashes in this clone"),
            Self::UnpushedElsewhere {
                count,
                branches,
                of,
            } => {
                let commits = counted(*count as u64, "unpushed commit");
                format!("{commits} on {}", named(branches, *of))
            }
            Self::CloneUnknown(why) => format!("Check for other work in the clone failed: {why}"),
            Self::GoneFromProject => {
                "The project no longer has this clone's stashes or commits".to_owned()
            }
            Self::Unpushed { count } => counted(*count, "unpushed commit"),
            Self::UnpushedUnknown(why) => format!("Unpushed commit check failed: {why}"),
            Self::Occupied(by) => format!("Occupied by {} (pid {})", by.command, by.pid),
            Self::OccupantsUnknown(why) => format!("Process check failed: {why}"),
            Self::MainRepo => "Main repository root".to_owned(),
            Self::Locked(why) if why.is_empty() => "Worktree is locked".to_owned(),
            Self::Locked(why) => format!("Worktree is locked ({why})"),
            Self::LockUnknown(why) => format!("Lock check failed: {why}"),
            Self::Unresolvable(path) => format!("Unresolvable path: {}", path.display()),
            Self::Link => "The path is a link to another folder".to_owned(),
            Self::Moved(path) => {
                format!(
                    "Another folder took its place meanwhile: {}",
                    path.display()
                )
            }
            Self::OutsideManagedRoot => "Outside allowed worktree root".to_owned(),
            Self::ChangedAfterMerge { file } => format!("File modified after merge ({file})"),
            Self::NoMergeTime => "Merged PR is missing merge timestamp".to_owned(),
        }
    }
}

/// "a, b, c and 4 more".
fn named(some: &[String], count: usize) -> String {
    let names = some.join(", ");
    match count.saturating_sub(some.len()) {
        0 => names,
        more => format!("{names} and {more} more"),
    }
}
