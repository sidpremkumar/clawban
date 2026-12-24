//! The checks a worktree has to pass before it's removed. A check that can't be made counts as failed.

use std::path::{Path, PathBuf};

use clawban_domain::time::Timestamp;

use super::clone::Shared;
use super::occupants::{self, Occupant};
use super::parse::{self, GitWorktree};
use super::state::Checked;
use super::violation::NAMED;
use super::{Target, WorktreeError, git, in_repo, paths, private};
use crate::process::{Invocation, Output, ProcessError, ProcessRunner};

pub use super::violation::Violation;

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
    /// What of a clone may go only because the project has it too.
    pub(super) shared: Shared,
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

    /// Every reason, in a few words each.
    pub fn reasons(&self) -> String {
        let reasons: Vec<String> = self.violations.iter().map(Violation::summary).collect();
        reasons.join("; ")
    }

    pub(super) fn verdict(&self) -> Checked {
        let is_occupied = |violation| matches!(violation, &Violation::Occupied(_));
        if self.is_safe() {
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
pub(super) fn said_without_warning(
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
        shared: Shared::default(),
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
    checks.under_way(&mut report);
    checks.content(&mut report);
    let is_clone = checks.is_clone();
    let is_unborn = checks.head_and_branch(&mut report);
    let is_all_merged = target.policy == Policy::Merged && checks.pull_request(&mut report);
    let is_head_counted =
        is_all_merged || (!is_unborn && checks.unpushed(&mut report, is_clone == Ok(true)));
    checks.rest_of_clone(&mut report, is_clone, is_head_counted, is_unborn);
    if target.policy == Policy::Merged {
        checks.changed_since_merge(&mut report);
    }
    report
}

pub(super) struct Checks<'a> {
    pub(super) runner: &'a dyn ProcessRunner,
    pub(super) target: &'a Target<'a>,
    /// With all links followed, as is `path`.
    pub(super) repo: &'a Path,
    pub(super) path: &'a Path,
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

    /// Counts the commits of what is checked out that would go with it. Says whether it found any.
    fn unpushed(&self, report: &mut Report, is_clone: bool) -> bool {
        // Without an upstream, whatever no remote has counts.
        let (ahead, nowhere) = (["@{u}..HEAD"], ["HEAD", "--not", "--remotes"]);
        let count = if is_clone {
            let commits = self.commits(&ahead).or_else(|_| self.commits(&nowhere));
            commits.and_then(|commits| Ok(self.only_in_clone(report, commits)?.len() as u64))
        } else {
            self.count(&ahead).or_else(|_| self.count(&nowhere))
        };
        let violation = match count {
            Ok(0) => return false,
            Ok(count) => Violation::Unpushed { count },
            Err(why) => Violation::UnpushedUnknown(why),
        };
        let is_found = matches!(violation, Violation::Unpushed { .. });
        report.violations.push(violation);
        is_found
    }

    fn commits(&self, which: &[&str]) -> Result<Vec<String>, String> {
        let commits = self.git("git rev-list", &[&["rev-list"], which].concat())?;
        Ok(commits.lines().map(str::to_owned).collect())
    }

    fn count(&self, which: &[&str]) -> Result<u64, String> {
        let count = self.git("git rev-list", &[&["rev-list", "--count"], which].concat())?;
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

    pub(super) fn git_without_warning(
        &self,
        command: &str,
        args: &[&str],
    ) -> Result<Vec<u8>, String> {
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
