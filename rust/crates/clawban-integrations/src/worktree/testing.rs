//! A repo with worktrees, and commands that say what a test wants them to, for the tests of worktrees and runtimes.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tempfile::TempDir;

use super::Worktrees;
use crate::process::{FakeRunner, Invocation, Output, Tool};

pub(crate) const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

/// What the commands answer.
#[derive(Clone, Debug)]
pub(crate) struct Says {
    /// `git worktree list`.
    pub(crate) list: String,
    /// `git status`, with a line for each entry.
    pub(crate) status: String,
    pub(crate) head: String,
    pub(crate) branch: String,
    /// Commits the upstream lacks. `None` when there is no upstream.
    pub(crate) ahead: Option<u64>,
    /// Commits no remote has.
    pub(crate) nowhere: u64,
    /// `gh pr list`.
    pub(crate) prs: String,
    /// `clove ls`.
    pub(crate) clones: String,
    pub(crate) lsof: Option<String>,
    /// `clove rm`.
    pub(crate) rm: Output,
}

impl Says {
    pub(crate) fn answer(&self, call: &Invocation) -> Output {
        let args = call.args_text();
        let has = |word: &str| args.iter().any(|arg| arg == word);
        let count = |count: u64| Output::ok(format!("{count}\n"));
        match call.tool {
            Tool::Lsof => match &self.lsof {
                Some(open) => Output::ok(open.clone()),
                None => Output::failed(1, ""),
            },
            Tool::Gh => Output::ok(self.prs.clone()),
            Tool::Clove if has("ls") => Output::ok(self.clones.clone()),
            Tool::Clove if has("rm") => self.rm.clone(),
            Tool::Du => Output::ok("42\t/x\n"),
            Tool::Git if has("list") => Output::ok(self.list.clone()),
            Tool::Git if has("status") => Output::ok(self.status.replace('\n', "\0")),
            Tool::Git if has("HEAD") && has("rev-parse") => Output::ok(self.head.clone()),
            // Somewhere else, as for a worktree of git's.
            Tool::Git if has("--git-common-dir") || has("--git-dir") => Output::ok("/\n"),
            Tool::Git if has("symbolic-ref") => Output::ok(self.branch.clone()),
            // Only a clone's are listed one by one, and it has none.
            Tool::Git if has("rev-list") && !has("--count") => Output::ok(""),
            Tool::Git if has("@{u}..HEAD") => match self.ahead {
                Some(ahead) => count(ahead),
                None => Output::failed(128, "fatal: no upstream configured"),
            },
            Tool::Git if has("--remotes") => count(self.nowhere),
            _ => Output::ok(""),
        }
    }
}

pub(crate) struct Machine {
    _folder: TempDir,
    pub(crate) repo: PathBuf,
    pub(crate) says: Arc<Mutex<Says>>,
}

impl Machine {
    /// A machine with a repo called `app`, where a worktree with nothing special about it can go.
    pub(crate) fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let repo = folder.path().canonicalize().unwrap().join("app");
        fs::create_dir(&repo).unwrap();
        let says = Says {
            list: listed(&repo, HEAD, "main"),
            status: String::new(),
            head: format!("{HEAD}\n"),
            branch: "feat/x\n".to_owned(),
            ahead: Some(0),
            nowhere: 0,
            prs: "[]".to_owned(),
            clones: "[]".to_owned(),
            lsof: Some("p100\ncFinder\nfcwd\nn/\n".to_owned()),
            rm: Output::ok("{}"),
        };
        Self {
            _folder: folder,
            repo,
            says: Arc::new(Mutex::new(says)),
        }
    }

    /// A folder next to the repo or in it, such as `app.clove/x`.
    pub(crate) fn folder(&self, path: &str) -> PathBuf {
        let folder = self.repo.parent().unwrap().join(path);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    pub(crate) fn say(&self, change: impl FnOnce(&mut Says)) {
        change(&mut self.says.lock().unwrap());
    }

    pub(crate) fn worktrees(&self) -> (Worktrees, Arc<FakeRunner>) {
        let says = Arc::clone(&self.says);
        let answer = move |call: &Invocation| Ok(says.lock().unwrap().answer(call));
        let runner = Arc::new(FakeRunner::new(answer));
        (Worktrees::new(runner.clone(), "/Users/alice"), runner)
    }
}

/// A worktree as `git worktree list --porcelain` has it.
pub(crate) fn listed(path: &Path, head: &str, branch: &str) -> String {
    format!(
        "worktree {}\nHEAD {head}\nbranch refs/heads/{branch}\n\n",
        path.display()
    )
}

/// A program as `lsof -F pcfn` has it.
pub(crate) fn open(pid: u32, command: &str, path: &Path) -> String {
    format!("p{pid}\nc{command}\nfcwd\nn{}\n", path.display())
}
