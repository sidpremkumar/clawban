//! The checks a worktree has to pass before it's removed. A check that can't be made counts as failed.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use clawban_domain::pr::{PrDetails, PrState};
use clawban_domain::time::Timestamp;

use super::occupants::{self, Occupant};
use super::parse::{self, GitWorktree};
use super::state::Checked;
use super::{Target, WorktreeError, git, in_repo, paths, private};
use crate::git::is_valid_ref;
use crate::process::{Invocation, Output, ProcessError, ProcessRunner, Tool};

const GH: Duration = Duration::from_secs(10);
/// How many files or branches a reason names.
const NAMED: usize = 3;

/// How much has to be true.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    /// Its pull request is merged, holds everything the worktree does, and nothing changed since. For sweeping.
    Merged,
    /// Nothing in it exists only there. For a worktree the user or a failed start gives up.
    LocalOnly,
}

/// A pull request a worktree's work is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedPr {
    pub url: Option<String>,
    /// GitHub's word for it, such as `MERGED`.
    pub state: String,
    pub head: Option<String>,
    pub merged_at: Option<Timestamp>,
}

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
    /// Stashes in a clone, which are deleted with it.
    Stashed {
        count: usize,
    },
    /// Commits in a clone, on other branches than the one it is on, that no remote has.
    UnpushedElsewhere {
        count: usize,
        /// The first few.
        branches: Vec<String>,
        /// How many branches they are on.
        of: usize,
    },
    CloneUnknown(String),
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
    /// Not in a folder where this repo's worktrees are.
    OutsideManagedRoot,
    ChangedAfterMerge {
        file: String,
    },
    NoMergeTime,
}

impl Violation {
    /// Whether not even `force` gets past it.
    pub const fn is_hard(&self) -> bool {
        matches!(
            self,
            Self::Occupied(_)
                | Self::OccupantsUnknown(_)
                | Self::MainRepo
                | Self::Locked(_)
                | Self::LockUnknown(_)
                | Self::Unresolvable(_)
                | Self::Link
                | Self::OutsideManagedRoot
        )
    }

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

/// What the checks found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// As it was asked for.
    pub worktree: PathBuf,
    /// The repo and the worktree with all links followed. `None` when one of them isn't there.
    pub canonical: Option<(PathBuf, PathBuf)>,
    pub branch: Option<String>,
    pub head: Option<String>,
    pub pr: Option<VerifiedPr>,
    pub violations: Vec<Violation>,
    policy: Policy,
}

impl Report {
    pub fn is_safe(&self) -> bool {
        self.violations.is_empty()
    }

    /// The same without the programs that have it open, for when the agent in it is about to be stopped.
    #[must_use]
    pub fn once_left(mut self) -> Self {
        let is_occupied = |violation: &Violation| matches!(violation, Violation::Occupied(_));
        self.violations.retain(|violation| !is_occupied(violation));
        self
    }

    pub fn has_hard_violation(&self) -> bool {
        self.violations.iter().any(Violation::is_hard)
    }

    /// Every reason, in a few words each.
    pub fn reasons(&self) -> String {
        let reasons: Vec<String> = self.violations.iter().map(Violation::summary).collect();
        reasons.join("; ")
    }

    pub(super) fn verdict(&self, force: bool) -> Checked {
        let is_occupied = |violation| matches!(violation, &Violation::Occupied(_));
        if self.is_safe() || (force && !self.has_hard_violation()) {
            Checked::Safe
        } else if self.violations.iter().any(is_occupied) {
            Checked::Occupied
        } else {
            Checked::Unsafe
        }
    }

    /// Why it wasn't removed.
    pub fn into_error(self) -> WorktreeError {
        let is_dirty = |violation| matches!(violation, &Violation::Uncommitted { .. });
        let is_plainly_dirty = self.policy == Policy::LocalOnly
            && !self.is_safe()
            && self.violations.iter().all(is_dirty);
        match is_plainly_dirty {
            true => WorktreeError::Dirty(self.worktree),
            false => WorktreeError::Unsafe(Box::new(self)),
        }
    }
}

/// Answers that hold for all of a repo's worktrees, to look at many at once. Never used for a removal.
#[derive(Default)]
pub(super) struct Seen {
    pub worktrees: Option<Result<Vec<GitWorktree>, String>>,
    pub occupants: Option<Result<Vec<Occupant>, String>>,
}

/// Runs `invocation` and returns what it printed, or in a few words why it didn't answer.
pub(super) fn said(
    runner: &dyn ProcessRunner,
    invocation: &Invocation,
    command: &str,
) -> Result<Vec<u8>, String> {
    answered(runner, invocation, command).map(|output| output.stdout)
}

/// The same, where a warning means that the answer isn't complete.
fn said_without_warning(
    runner: &dyn ProcessRunner,
    invocation: &Invocation,
    command: &str,
) -> Result<Vec<u8>, String> {
    let output = answered(runner, invocation, command)?;
    let warnings = output.stderr_text();
    match warnings
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
    {
        Some(warning) => Err(warning.to_owned()),
        None => Ok(output.stdout),
    }
}

fn answered(
    runner: &dyn ProcessRunner,
    invocation: &Invocation,
    command: &str,
) -> Result<Output, String> {
    let output = runner.run(invocation).map_err(|error| match error {
        ProcessError::TimedOut { .. } => format!("{command} timed out."),
        other => format!("{other}."),
    })?;
    if output.is_success() {
        return Ok(output);
    }
    let said = output.stderr_text().trim().to_owned();
    Err(match said.is_empty() {
        true => format!("{command} failed (exit {}).", output.status.unwrap_or(-1)),
        false => said,
    })
}

pub(super) fn list_worktrees(
    runner: &dyn ProcessRunner,
    repo: &Path,
) -> Result<Vec<GitWorktree>, String> {
    let run = git(in_repo(repo, &["worktree", "list", "--porcelain"]));
    let output = said(runner, &run, "git worktree list")?;
    Ok(parse::git_worktrees(&String::from_utf8_lossy(&output)))
}

/// Runs the checks.
pub(super) fn check(runner: &dyn ProcessRunner, target: &Target<'_>, seen: &Seen) -> Report {
    let mut report = Report {
        worktree: target.path.to_owned(),
        canonical: None,
        branch: target.branch.map(str::to_owned),
        head: None,
        pr: None,
        violations: Vec::new(),
        policy: target.policy,
    };
    let (repo, path) = match (target.repo.canonicalize(), target.path.canonicalize()) {
        (Ok(repo), Ok(path)) => (repo, path),
        (Err(_), _) => {
            let missing = Violation::Unresolvable(target.repo.to_owned());
            report.violations.push(missing);
            return report;
        }
        (_, Err(_)) => {
            let missing = Violation::Unresolvable(target.path.to_owned());
            report.violations.push(missing);
            return report;
        }
    };
    report.canonical = Some((repo.clone(), path.clone()));
    let checks = Checks {
        runner,
        target,
        repo: &repo,
        path: &path,
    };
    checks.place(&mut report);
    checks.lock(&mut report, seen);
    checks.occupants(&mut report, seen);
    checks.uncommitted(&mut report);
    let is_unborn = checks.head_and_branch(&mut report);
    let is_all_merged = target.policy == Policy::Merged && checks.pull_request(&mut report);
    let is_head_counted = is_all_merged || (!is_unborn && checks.unpushed(&mut report));
    checks.rest_of_clone(&mut report, is_head_counted, is_unborn);
    if target.policy == Policy::Merged {
        checks.changed_since_merge(&mut report);
    }
    report
}

struct Checks<'a> {
    runner: &'a dyn ProcessRunner,
    target: &'a Target<'a>,
    repo: &'a Path,
    path: &'a Path,
}

impl Checks<'_> {
    fn place(&self, report: &mut Report) {
        // `components` drops a slash at the end, which would look behind the link.
        let as_given: PathBuf = self.target.path.components().collect();
        if as_given.is_symlink() {
            report.violations.push(Violation::Link);
        }
        if self.repo.starts_with(self.path) {
            report.violations.push(Violation::MainRepo);
        }
        if !paths::is_managed(self.path, self.repo) {
            report.violations.push(Violation::OutsideManagedRoot);
        }
    }

    fn lock(&self, report: &mut Report, seen: &Seen) {
        let worktrees = match &seen.worktrees {
            Some(worktrees) => worktrees.clone(),
            None => list_worktrees(self.runner, self.repo),
        };
        match worktrees {
            Ok(worktrees) => {
                let is_this = |worktree: &GitWorktree| {
                    let path = worktree.path.canonicalize();
                    path.as_deref().unwrap_or(&worktree.path) == self.path
                };
                let Some(this) = worktrees.into_iter().find(is_this) else {
                    return;
                };
                report.head = this.head;
                if report.branch.is_none() {
                    report.branch = this.branch;
                }
                report.violations.extend(this.locked.map(Violation::Locked));
            }
            Err(why) => report.violations.push(Violation::LockUnknown(why)),
        }
    }

    fn occupants(&self, report: &mut Report, seen: &Seen) {
        let found;
        let occupants = match &seen.occupants {
            Some(occupants) => occupants,
            None => {
                found = occupants::all(self.runner);
                &found
            }
        };
        match occupants {
            Ok(occupants) => {
                let occupant = occupants::in_worktree(occupants, self.path);
                report
                    .violations
                    .extend(occupant.cloned().map(Violation::Occupied));
            }
            Err(why) => report
                .violations
                .push(Violation::OccupantsUnknown(why.clone())),
        }
    }

    fn uncommitted(&self, report: &mut Report) {
        let args = [
            "status",
            "--porcelain",
            "-z",
            "--ignored=matching",
            "--untracked-files=all",
        ];
        // It only warns about a folder it can't read, and ends well.
        let status = match self.git_without_warning("git status", &args) {
            Ok(status) => parse::status(&status),
            Err(why) => return report.violations.push(Violation::UncommittedUnknown(why)),
        };
        if status.changed > 0 {
            report.violations.push(Violation::Uncommitted {
                count: status.changed,
            });
        }
        let private = private::only_here(self.path, self.repo, &status.ignored);
        if !private.is_empty() {
            let files = private.iter().take(NAMED);
            report.violations.push(Violation::IgnoredOnlyHere {
                files: files.map(|file| file.display().to_string()).collect(),
                count: private.len(),
            });
        }
    }

    /// Finds work next to what is checked out, when the worktree is a clone: its repository goes with it.
    /// `is_head_counted` says that the commits it is at are merged or were found by [`Self::unpushed`].
    fn rest_of_clone(&self, report: &mut Report, is_head_counted: bool, is_unborn: bool) {
        let found = self.is_clone().and_then(|is_clone| match is_clone {
            true => Ok([
                self.stashes()?,
                self.unpushed_elsewhere(is_head_counted, is_unborn)?,
            ]),
            false => Ok([None, None]),
        });
        match found {
            Ok(found) => report.violations.extend(found.into_iter().flatten()),
            Err(why) => report.violations.push(Violation::CloneUnknown(why)),
        }
    }

    /// Whether its repository is inside it, not in the project's folder.
    fn is_clone(&self) -> Result<bool, String> {
        let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
        let said = self.git_without_warning("git rev-parse", &args)?;
        let said = said.strip_suffix(b"\n").unwrap_or(&said);
        let common = Path::new(OsStr::from_bytes(said)).canonicalize();
        let common = common.map_err(|_| "Its repository wasn't found.".to_owned())?;
        Ok(common.starts_with(self.path))
    }

    fn stashes(&self) -> Result<Option<Violation>, String> {
        let args = ["stash", "list", "--no-show-signature", "--format=%H"];
        let stashes = self.git_without_warning("git stash list", &args)?;
        let count = String::from_utf8_lossy(&stashes).lines().count();
        Ok((count > 0).then_some(Violation::Stashed { count }))
    }

    fn unpushed_elsewhere(
        &self,
        is_head_counted: bool,
        is_unborn: bool,
    ) -> Result<Option<Violation>, String> {
        // For each commit the branch it was found from.
        let mut args = vec!["log", "--no-show-signature", "--format=%S", "--branches"];
        args.extend(match (is_unborn, is_head_counted) {
            (true, _) => &["--not", "--remotes"][..],
            (false, true) => &["--not", "HEAD", "--remotes"],
            (false, false) => &["HEAD", "--not", "--remotes"],
        });
        args.push("--");
        let commits = self.git_without_warning("git log", &args)?;
        let commits = String::from_utf8_lossy(&commits);
        let name = |from: &str| from.strip_prefix("refs/heads/").unwrap_or(from).to_owned();
        let branches: BTreeSet<String> = commits.lines().map(name).collect();
        let count = commits.lines().count();
        Ok((count > 0).then(|| Violation::UnpushedElsewhere {
            count,
            of: branches.len(),
            branches: branches.into_iter().take(NAMED).collect(),
        }))
    }

    /// Finds the commit and branch when the list of worktrees didn't have them, as for a clone. Says whether there is no
    /// commit at all yet.
    fn head_and_branch(&self, report: &mut Report) -> bool {
        let is_missing = |text: &Option<String>| text.as_deref().is_none_or(str::is_empty);
        let mut is_unborn = false;
        if is_missing(&report.head) {
            let args = ["rev-parse", "--verify", "--quiet", "HEAD"];
            let run = git(in_repo(self.path, &args));
            match self.runner.run(&run) {
                Ok(output) if output.is_success() => {
                    let head = output.stdout_text().trim().to_owned();
                    report.head = Some(head).filter(|head| !head.is_empty());
                }
                // Quiet, so this is all it says about a branch without commits.
                Ok(output) if output.status == Some(1) => is_unborn = true,
                Ok(_) | Err(_) if self.target.policy == Policy::Merged => {
                    let why = "git rev-parse HEAD gave no answer.".to_owned();
                    report.violations.push(Violation::HeadUnknown(why));
                }
                // The check for unpushed commits fails for the same reason.
                Ok(_) | Err(_) => {}
            }
        }
        if is_missing(&report.branch) {
            let branch = self.git("git symbolic-ref", &["symbolic-ref", "--short", "HEAD"]);
            let branch = branch.ok().map(|branch| branch.trim().to_owned());
            report.branch = branch.filter(|branch| !branch.is_empty());
        }
        is_unborn
    }

    /// Finds the pull request. Says whether it is merged with exactly the commit the worktree is at: then nothing in it
    /// is unpushed, even when it was squashed and its branch deleted.
    fn pull_request(&self, report: &mut Report) -> bool {
        let Some(branch) = &report.branch else {
            report.violations.push(Violation::NoBranch);
            return false;
        };
        let pr = match self.find_pr(branch) {
            Ok(pr) => pr,
            Err(violation) => {
                report.violations.push(violation);
                return false;
            }
        };
        let violation = match pr.state.as_str() {
            "CLOSED" => Some(Violation::ClosedUnmerged {
                url: pr.url.clone(),
            }),
            "MERGED" => match (&pr.head, &report.head) {
                (None, _) => Some(Violation::NoMergedHead),
                (_, None) => Some(Violation::HeadUnknown(
                    "Worktree has no HEAD commit.".into(),
                )),
                (Some(merged), Some(head)) if merged.eq_ignore_ascii_case(head) => None,
                (Some(merged), Some(head)) => Some(Violation::OtherHead {
                    worktree: head.clone(),
                    merged: merged.clone(),
                }),
            },
            state => Some(Violation::NotMerged {
                state: state.to_owned(),
            }),
        };
        report.pr = Some(pr);
        let is_merged = violation.is_none();
        report.violations.extend(violation);
        is_merged
    }

    fn find_pr(&self, branch: &str) -> Result<VerifiedPr, Violation> {
        let many = |count| Violation::ManyPrs {
            count,
            branch: branch.to_owned(),
        };
        let known = self.target.known_prs.iter();
        let known: Vec<&PrDetails> = known
            .filter(|pr| pr.head_ref_name.as_deref() == Some(branch))
            .collect();
        if known.len() > 1 {
            return Err(many(known.len()));
        }
        if let Some(pr) = known.first()
            // Older records of a merged one lack what has to be compared.
            && (pr.state != PrState::Merged || (pr.head_sha.is_some() && pr.merged_at.is_some()))
        {
            return Ok(VerifiedPr {
                url: Some(pr.url.clone()),
                state: pr.state.as_str().to_uppercase(),
                head: pr.head_sha.clone(),
                merged_at: pr.merged_at,
            });
        }
        if !is_valid_ref(branch) {
            let why = format!("Unsafe branch name \"{branch}\".");
            return Err(Violation::PrUnknown(why));
        }
        let args = ["pr", "list", "--head", branch, "--state", "all"];
        let fields = ["--json", "state,headRefOid,mergedAt,url"];
        let run = Invocation::new(Tool::Gh, args.into_iter().chain(fields))
            .in_folder(self.repo)
            .timeout(GH);
        let json = said(self.runner, &run, "gh pr list").map_err(Violation::PrUnknown)?;
        let mut prs = parse::gh_prs(&json)
            .ok_or_else(|| Violation::PrUnknown("Malformed JSON from gh pr list.".to_owned()))?;
        if prs.len() > 1 {
            return Err(many(prs.len()));
        }
        let pr = prs.pop().ok_or_else(|| Violation::NoPr {
            branch: branch.to_owned(),
        })?;
        let trimmed = |text: Option<String>| {
            let text = text?.trim().to_owned();
            (!text.is_empty()).then_some(text)
        };
        Ok(VerifiedPr {
            merged_at: pr.merged_at(),
            state: pr.state.trim().to_uppercase(),
            head: trimmed(pr.head_ref_oid),
            url: trimmed(pr.url),
        })
    }

    /// Counts the commits of what is checked out that aren't pushed. Says whether it found any.
    fn unpushed(&self, report: &mut Report) -> bool {
        // Without an upstream, whatever no remote has counts.
        let count = self
            .count(&["rev-list", "--count", "@{u}..HEAD"])
            .or_else(|_| self.count(&["rev-list", "--count", "HEAD", "--not", "--remotes"]));
        let violation = match count {
            Ok(0) => return false,
            Ok(count) => Violation::Unpushed { count },
            Err(why) => Violation::UnpushedUnknown(why),
        };
        let is_found = matches!(violation, Violation::Unpushed { .. });
        report.violations.push(violation);
        is_found
    }

    fn count(&self, args: &[&str]) -> Result<u64, String> {
        let count = self.git("git rev-list", args)?;
        let count = count.trim().parse();
        count.map_err(|_| "Unexpected output from git rev-list.".to_owned())
    }

    fn changed_since_merge(&self, report: &mut Report) {
        let Some(pr) = report.pr.as_ref().filter(|pr| pr.state == "MERGED") else {
            return;
        };
        let violation = match pr.merged_at {
            Some(merged_at) => first_changed_after(merged_at, self.path)
                .map(|file| Violation::ChangedAfterMerge { file }),
            None => Some(Violation::NoMergeTime),
        };
        report.violations.extend(violation);
    }

    fn git(&self, command: &str, args: &[&str]) -> Result<String, String> {
        let output = said(self.runner, &git(in_repo(self.path, args)), command)?;
        Ok(String::from_utf8_lossy(&output).into_owned())
    }

    fn git_without_warning(&self, command: &str, args: &[&str]) -> Result<Vec<u8>, String> {
        said_without_warning(self.runner, &git(in_repo(self.path, args)), command)
    }
}

/// The first file in the top two levels of `worktree` that changed after `time`. This finds work git ignores.
fn first_changed_after(time: Timestamp, worktree: &Path) -> Option<String> {
    let names = |folder: &Path| {
        let mut names: Vec<_> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.file_name()))
            .filter(|name| name != ".DS_Store" && name != ".git")
            .collect();
        names.sort();
        names
    };
    let is_changed = |path: &Path| {
        let details = std::fs::symlink_metadata(path).ok();
        details.is_some_and(|details| {
            use std::os::unix::fs::MetadataExt;
            let changed = details.mtime() * 1000 + details.mtime_nsec() / 1_000_000;
            details.is_file() && changed > time.unix_millis()
        })
    };
    let relative = |path: &Path| {
        let path = path.strip_prefix(worktree).unwrap_or(path);
        path.to_string_lossy().into_owned()
    };
    for name in names(worktree) {
        let path = worktree.join(name);
        if is_changed(&path) {
            return Some(relative(&path));
        }
        if path.is_dir() && !path.is_symlink() {
            let below = names(&path).into_iter().map(|name| path.join(name));
            if let Some(changed) = below.into_iter().find(|path| is_changed(path)) {
                return Some(relative(&changed));
            }
        }
    }
    None
}
