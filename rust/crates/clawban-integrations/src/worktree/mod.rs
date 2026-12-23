//! Making, checking and removing the worktrees that Rex agents work in, with Clove or with git.
//!
//! A worktree can hold the only copy of somebody's work, so removal is guarded three times over: it needs a
//! [`Confirmed`] made for that very path, it runs every check of [`safety`] again right before it deletes, and
//! [`state`] has no way to a deletion that doesn't go through those checks. There is no way to force one.

mod clone;
mod content;
mod discover;
mod occupants;
mod parse;
mod paths;
mod private;
mod pull;
pub mod safety;
pub mod state;
#[cfg(test)]
pub(crate) mod testing;
mod violation;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use clawban_domain::agent_runtime::WorktreeKind;
use clawban_domain::pr::PrDetails;

pub(crate) use parse::clove_paths;
pub(crate) use paths::canonical_or;

pub use discover::{Candidate, SweepIssue, SweepResult};
pub use occupants::Occupant;
pub use safety::{Policy, Report, Violation};

use crate::git::is_valid_ref;
use crate::process::{Invocation, Output, ProcessError, ProcessRunner, Tool};
use crate::rex::random_hex;
use state::{Checked, Effect, Event, State};

const CLOVE_CREATE: Duration = Duration::from_secs(60);
const GIT_CHANGE: Duration = Duration::from_secs(30);
/// Long enough for a unique suffix within git's and Clawban's limit on names.
const LONGEST_BRANCH: usize = 120;

/// Why a worktree wasn't made or removed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WorktreeError {
    #[error("Invalid git ref \"{0}\".")]
    BadRef(String),
    #[error("Repository path is not a valid git repository: {}", .0.display())]
    BadRepo(PathBuf),
    #[error("{0} isn't installed where Clawban looks for it.")]
    NotInstalled(Tool),
    /// The confirmation was for another path.
    #[error("Removing {} wasn't confirmed.", .0.display())]
    NotConfirmed(PathBuf),
    #[error("Worktree has uncommitted changes and was not deleted: {}", .0.display())]
    Dirty(PathBuf),
    #[error("Refusing to remove worktree {}: {}", .0.worktree.display(), .0.reasons())]
    Unsafe(Box<Report>),
    /// Other clones share its files; Clove can remove it and keep those.
    #[error("{0}")]
    Forked(String),
    /// The tool's own words.
    #[error("{0}")]
    Failed(String),
}

/// Somebody's go-ahead to remove the worktree at one path. It is used up by the removal.
#[derive(Debug, PartialEq, Eq)]
pub struct Confirmed {
    path: PathBuf,
}

impl Confirmed {
    /// The user asked for this worktree to be removed, or turned on a setting that does so.
    pub fn by_user(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Clawban just made this worktree, for an agent that then didn't start.
    pub fn for_failed_start(created: &Created) -> Self {
        Self {
            path: created.path.clone(),
        }
    }
}

/// A worktree to make.
#[derive(Clone, Copy, Debug)]
pub struct NewWorktree<'a> {
    pub repo: &'a Path,
    pub branch: &'a str,
    pub base: &'a str,
    /// Use Clove when it's installed.
    pub use_clove: bool,
    /// Let Clove run the repo's setup steps.
    pub approve_clove_steps: bool,
}

/// A worktree that was made. The branch has a suffix when its name was taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Created {
    pub path: PathBuf,
    pub branch: String,
    pub kind: WorktreeKind,
}

/// A worktree to check or remove.
#[derive(Clone, Copy, Debug)]
pub struct Target<'a> {
    pub repo: &'a Path,
    pub path: &'a Path,
    pub kind: WorktreeKind,
    /// `None` asks git.
    pub branch: Option<&'a str>,
    pub policy: Policy,
    /// Pull requests that needn't be looked up.
    pub known_prs: &'a [PrDetails],
}

/// How to remove it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RemoveOptions {
    /// Let Clove run the repo's teardown steps.
    pub approve_clove_steps: bool,
    /// Keep Clove clones made from this one.
    pub keep_forks: bool,
}

/// Makes, checks and removes worktrees. Every call blocks.
#[derive(Clone)]
pub struct Worktrees {
    runner: Arc<dyn ProcessRunner>,
    home: PathBuf,
}

impl Worktrees {
    pub fn new(runner: Arc<dyn ProcessRunner>, home: impl Into<PathBuf>) -> Self {
        Self {
            runner,
            home: home.into(),
        }
    }

    /// Makes a worktree on a new branch. When the branch exists it tries once more with a suffix.
    pub fn create(&self, new: &NewWorktree<'_>) -> Result<Created, WorktreeError> {
        for name in [new.branch, new.base] {
            if !is_valid_ref(name) {
                return Err(WorktreeError::BadRef(name.to_owned()));
            }
        }
        let repo = new
            .repo
            .canonicalize()
            .map_err(|_| WorktreeError::BadRepo(new.repo.to_owned()))?;

        let mut use_clove = new.use_clove;
        let mut result = Err(WorktreeError::Failed("Couldn't create worktree.".into()));
        let (mut state, mut effects) = State::start();
        while let Some(effect) = effects.pop() {
            let Effect::Create { with_suffix } = effect else {
                break;
            };
            let branch = match with_suffix {
                true => with_unique_suffix(new.branch),
                false => new.branch.to_owned(),
            };
            let mut attempt = self.create_once(&repo, &branch, new, use_clove);
            if use_clove && attempt == Err(CreateFailure::NoClove) {
                use_clove = false;
                attempt = self.create_once(&repo, &branch, new, false);
            }
            let event = match attempt {
                Ok(created) => {
                    result = Ok(created);
                    Event::Created
                }
                Err(failure) => {
                    let is_taken = matches!(failure, CreateFailure::BranchTaken(_));
                    let error = failure.into_error();
                    let reason = error.to_string();
                    result = Err(error);
                    match is_taken {
                        true => Event::BranchTaken(reason),
                        false => Event::CreateFailed(reason),
                    }
                }
            };
            (state, effects) = advance(state, event)?;
        }
        result
    }

    fn create_once(
        &self,
        repo: &Path,
        branch: &str,
        new: &NewWorktree<'_>,
        use_clove: bool,
    ) -> Result<Created, CreateFailure> {
        let target = paths::for_new(repo, branch);
        let run = if use_clove {
            let mut args = in_repo(repo, &["new", branch, "--base", new.base]);
            if !new.approve_clove_steps {
                args.push("--no-setup".into());
            }
            args.push("--json".into());
            Invocation::new(Tool::Clove, args).timeout(CLOVE_CREATE)
        } else {
            if let Some(parent) = target.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let mut args = in_repo(repo, &["worktree", "add", "-b", branch, "--"]);
            args.extend([target.clone().into(), new.base.into()]);
            git(args).timeout(GIT_CHANGE)
        };
        let command = if use_clove {
            "clove new"
        } else {
            "git worktree add"
        };
        let output = match self.runner.run(&run) {
            Err(ProcessError::NotInstalled(Tool::Clove)) => return Err(CreateFailure::NoClove),
            Err(error) => return Err(CreateFailure::Other(not_run(command, error))),
            Ok(output) => output,
        };
        if !output.is_success() {
            let error = refused(command, &output);
            return Err(match parse::says_branch_exists(&output) {
                true => CreateFailure::BranchTaken(error),
                false => CreateFailure::Other(error),
            });
        }
        let (path, kind) = if use_clove {
            let path = parse::created_path(&output.stdout).ok_or_else(|| {
                CreateFailure::Other(WorktreeError::Failed(
                    "`clove new` succeeded but did not return a worktree path.".to_owned(),
                ))
            })?;
            (PathBuf::from(path), WorktreeKind::Clove)
        } else {
            (target, WorktreeKind::Git)
        };
        Ok(Created {
            path,
            branch: branch.to_owned(),
            kind,
        })
    }

    /// Runs every check on a worktree.
    pub fn check(&self, target: &Target<'_>) -> Report {
        safety::check(&*self.runner, target, &safety::Seen::default())
    }

    /// Removes a worktree, if every check passes now.
    pub fn remove(
        &self,
        target: &Target<'_>,
        options: RemoveOptions,
        confirmed: Confirmed,
    ) -> Result<(), WorktreeError> {
        if confirmed.path != target.path || !target.path.is_absolute() {
            return Err(WorktreeError::NotConfirmed(target.path.to_owned()));
        }
        if target.kind == WorktreeKind::None {
            return Ok(());
        }
        let mut result = Ok(());
        let mut report = None;
        let (mut state, mut effects) = advance(State::Ready, Event::RemovalConfirmed)?;
        while let Some(effect) = effects.pop() {
            let event = match effect {
                Effect::Check => {
                    let checked = self.check(target);
                    let verdict = checked.verdict();
                    if verdict != Checked::Safe {
                        result = Err(checked.clone().into_error());
                    }
                    report = Some(checked);
                    Event::Checked(verdict)
                }
                Effect::Delete => match self.delete(target, options, report.take()) {
                    Ok(()) => Event::Deleted,
                    Err(error) => {
                        let reason = error.to_string();
                        result = Err(error);
                        Event::DeleteFailed(reason)
                    }
                },
                Effect::Create { .. } => break,
            };
            (state, effects) = advance(state, event)?;
        }
        result
    }

    /// Deletes what `report` was about. Only [`Self::remove`] calls this.
    fn delete(
        &self,
        target: &Target<'_>,
        options: RemoveOptions,
        report: Option<Report>,
    ) -> Result<(), WorktreeError> {
        let Some(mut report) = report else {
            return Err(WorktreeError::BadRepo(target.repo.to_owned()));
        };
        // The checks took a moment, and only what they looked at may go. The paths are last: nothing runs after them.
        let is_as_checked = clone::still_shared(&*self.runner, &report);
        if let Err(changed) = is_as_checked.and_then(|()| still_there(target, &report)) {
            report.violations.push(changed);
            return Err(report.into_error());
        }
        // With every link in them already followed.
        let Some((repo, path)) = report.canonical else {
            return Err(WorktreeError::BadRepo(target.repo.to_owned()));
        };
        let is_clove = target.kind == WorktreeKind::Clove;
        let mut args = match is_clove {
            true => in_repo(&repo, &["rm"]),
            false => in_repo(&repo, &["worktree", "remove"]),
        };
        if is_clove && !options.approve_clove_steps {
            args.push("--no-teardown".into());
        }
        if is_clove && options.keep_forks {
            args.push("--keep-forks".into());
        }
        args.extend(["--".into(), path.into()]);
        let (run, command) = match is_clove {
            true => (Invocation::new(Tool::Clove, args), "clove rm"),
            false => (git(args), "git worktree remove"),
        };
        let output = self
            .runner
            .run(&run.timeout(GIT_CHANGE))
            .map_err(|error| not_run(command, error))?;
        if output.is_success() {
            return Ok(());
        }
        if is_clove && parse::says_forked(&output) {
            let said = output.stderr_text().trim().to_owned();
            return Err(WorktreeError::Forked(match said.is_empty() {
                true => "Clove clone has dependent forks; retry with --keep-forks.".to_owned(),
                false => said,
            }));
        }
        Err(refused(command, &output))
    }

    /// The main checkout a worktree belongs to. Never the worktree itself.
    pub fn main_repo(&self, worktree: &Path, kind: WorktreeKind) -> Option<PathBuf> {
        let worktree = worktree.canonicalize().ok()?;
        let other = |path: &Path| path.canonicalize().ok().filter(|path| *path != worktree);
        if kind == WorktreeKind::Clove
            && let Some(repo) = worktree.parent().and_then(paths::repo_of_clove_folder)
            && let Some(repo) = other(&repo)
        {
            return Some(repo);
        }
        let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
        let output = self.runner.run(&git(in_repo(&worktree, &args))).ok()?;
        let said = output.stdout_text();
        let common = Path::new(said.trim_end_matches('\n'));
        if !output.is_success() || !common.is_absolute() {
            return None;
        }
        match common.file_name() {
            Some(name) if name == ".git" => other(common.parent()?),
            _ => other(common),
        }
    }
}

/// Whether the project and the worktree are still the folders that were checked.
fn still_there(target: &Target<'_>, report: &Report) -> Result<(), Violation> {
    let (repo, path) = report
        .canonical
        .as_ref()
        .map(|(repo, path)| (repo, path))
        .unzip();
    for (given, checked) in [(target.repo, repo), (target.path, path)] {
        if given.canonicalize().ok().as_ref() != checked || checked.is_none() {
            return Err(Violation::Moved(given.to_owned()));
        }
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum CreateFailure {
    NoClove,
    BranchTaken(WorktreeError),
    Other(WorktreeError),
}

impl CreateFailure {
    fn into_error(self) -> WorktreeError {
        match self {
            Self::NoClove => WorktreeError::NotInstalled(Tool::Clove),
            Self::BranchTaken(error) | Self::Other(error) => error,
        }
    }
}

fn advance(state: State, event: Event) -> Result<(State, Vec<Effect>), WorktreeError> {
    state
        .step(event)
        .map_err(|error| WorktreeError::Failed(error.to_string()))
}

/// `git`, with messages in the language Clawban reads.
fn git(args: Vec<OsString>) -> Invocation {
    Invocation::new(Tool::Git, args)
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
}

fn in_repo(repo: &Path, args: &[&str]) -> Vec<OsString> {
    let args = args.iter().map(OsString::from);
    [OsString::from("-C"), repo.into()]
        .into_iter()
        .chain(args)
        .collect()
}

fn not_run(command: &str, error: ProcessError) -> WorktreeError {
    match error {
        ProcessError::NotInstalled(tool) => WorktreeError::NotInstalled(tool),
        ProcessError::TimedOut { after, .. } => {
            WorktreeError::Failed(format!("`{command}` timed out after {}s.", after.as_secs()))
        }
        other => WorktreeError::Failed(other.to_string()),
    }
}

fn refused(command: &str, output: &Output) -> WorktreeError {
    let said = output.stderr_text().trim().to_owned();
    WorktreeError::Failed(match said.is_empty() {
        true => format!("`{command}` failed (exit {}).", output.status.unwrap_or(-1)),
        false => said,
    })
}

fn with_unique_suffix(branch: &str) -> String {
    let suffix = random_hex(2);
    let most = LONGEST_BRANCH - suffix.len() - 1;
    let start = &branch[..branch.len().min(most)];
    format!("{}-{suffix}", start.trim_matches(['/', '.']))
}

#[cfg(test)]
mod tests;
