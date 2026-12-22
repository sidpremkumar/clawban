//! Git, run as a child process in one folder.
//!
//! Reads only. Every call blocks until git ends, so make it off the UI thread.

mod tree;

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::time::Duration;

pub use tree::RepoTree;

use crate::process::{Invocation, Output, ProcessError, ProcessRunner, Tool};

/// Listing every file of a large repo takes longer than the rest.
const LIST_FILES: Duration = Duration::from_secs(10);

/// Why git gave no answer.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum GitError {
    #[error("Git isn't installed where Clawban looks for it.")]
    NotInstalled,
    #[error("That folder isn't a git repository.")]
    NotARepository,
    #[error("Git took too long to answer.")]
    TimedOut,
    /// The first line git printed, or why it couldn't run.
    #[error("{0}")]
    Failed(String),
}

impl From<ProcessError> for GitError {
    fn from(error: ProcessError) -> Self {
        match error {
            ProcessError::NotInstalled(_) => Self::NotInstalled,
            ProcessError::TimedOut { .. } => Self::TimedOut,
            other => Self::Failed(other.to_string()),
        }
    }
}

/// Git in one folder.
pub struct Git<'a> {
    runner: &'a dyn ProcessRunner,
    folder: PathBuf,
}

impl<'a> Git<'a> {
    /// Any folder inside a repo will do; nothing is checked until a call.
    pub fn new(runner: &'a dyn ProcessRunner, folder: impl Into<PathBuf>) -> Self {
        Self {
            runner,
            folder: folder.into(),
        }
    }

    /// The top folder of the worktree this folder is in.
    pub fn root(&self) -> Result<PathBuf, GitError> {
        let mut path = self.read(&["rev-parse", "--show-toplevel"])?;
        while path.last().is_some_and(|b| *b == b'\n') {
            path.pop();
        }
        Ok(PathBuf::from(OsString::from_vec(path)))
    }

    /// Whether this folder is in a worktree. A folder that isn't is `false`; git failing otherwise is an error.
    pub fn is_repo(&self) -> Result<bool, GitError> {
        match self.line(&["rev-parse", "--is-inside-work-tree"]) {
            Ok(said) => Ok(said == "true"),
            Err(GitError::NotARepository) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// The branch that is checked out. `None` when the head is detached.
    pub fn current_branch(&self) -> Result<Option<String>, GitError> {
        let name = self.line(&["rev-parse", "--abbrev-ref", "HEAD"])?;
        Ok((name != "HEAD" && !name.is_empty()).then_some(name))
    }

    /// The branch new work starts from: what `origin` calls its default, else the one checked out.
    pub fn default_branch(&self) -> Result<Option<String>, GitError> {
        match self.line(&["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]) {
            Ok(name) if !name.is_empty() => Ok(Some(
                name.strip_prefix("origin/").unwrap_or(&name).to_owned(),
            )),
            // There's no such ref without a remote, or before `git remote set-head`.
            Ok(_) | Err(GitError::Failed(_)) => self.current_branch(),
            Err(error) => Err(error),
        }
    }

    /// Local branches, the one with the newest commit first.
    pub fn branches(&self) -> Result<Vec<String>, GitError> {
        let listed = self.read(&[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname:short)",
            "refs/heads",
        ])?;
        Ok(String::from_utf8_lossy(&listed)
            .lines()
            .map(str::to_owned)
            .collect())
    }

    /// Every file tracked at the head commit, relative to the root of the repo.
    pub fn tracked_files(&self) -> Result<Vec<String>, GitError> {
        // Without --full-tree, a subfolder would list only its own files.
        let args = ["ls-tree", "-r", "-z", "--name-only", "--full-tree", "HEAD"];
        let listed = self.run(self.invocation(&args).timeout(LIST_FILES))?;
        Ok(listed
            .split(|b| *b == 0)
            .filter(|name| !name.is_empty())
            .map(|name| String::from_utf8_lossy(name).into_owned())
            .collect())
    }

    /// The address of the remote called `origin`.
    pub fn origin_url(&self) -> Result<String, GitError> {
        self.line(&["remote", "get-url", "origin"])
    }

    fn line(&self, args: &[&str]) -> Result<String, GitError> {
        let bytes = self.read(args)?;
        Ok(String::from_utf8_lossy(&bytes).trim().to_owned())
    }

    fn read(&self, args: &[&str]) -> Result<Vec<u8>, GitError> {
        self.run(self.invocation(args))
    }

    fn invocation(&self, args: &[&str]) -> Invocation {
        let args = args.iter().map(OsString::from);
        let args = [OsString::from("-C"), self.folder.clone().into()]
            .into_iter()
            .chain(args);
        Invocation::new(Tool::Git, args)
            // Its messages are matched below, and nobody is there to answer a password prompt.
            .env("LC_ALL", "C")
            .env("GIT_TERMINAL_PROMPT", "0")
    }

    fn run(&self, invocation: Invocation) -> Result<Vec<u8>, GitError> {
        let output = self.runner.run(&invocation)?;
        if output.is_success() {
            return Ok(output.stdout);
        }
        Err(refusal(&output))
    }
}

fn refusal(output: &Output) -> GitError {
    let said = output.stderr_text();
    if said.contains("not a git repository") {
        return GitError::NotARepository;
    }
    GitError::Failed(match said.trim().lines().next() {
        Some(line) => line.to_owned(),
        None => "git failed without saying why.".to_owned(),
    })
}

/// Whether `name` is a branch name Clawban passes on. Stricter than git: plain ASCII, so a name can't be read as an
/// option, a path or a range.
pub fn is_valid_ref(name: &str) -> bool {
    let allowed = |b: u8| b.is_ascii_alphanumeric() || b"._/-".contains(&b);
    name.len() <= 120
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name.bytes().all(allowed)
        && !name.contains("..")
        && !name.ends_with('.')
        && name
            .split('/')
            .all(|part| !part.is_empty() && !part.starts_with('.') && !part.ends_with(".lock"))
}

#[cfg(test)]
mod tests;
