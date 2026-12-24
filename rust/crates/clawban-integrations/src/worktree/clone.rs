//! What goes with a clone, whose repository is inside it: stashes, and commits on any branch. What the project itself still
//! has doesn't keep it.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use super::safety::{Checks, Report, said_without_warning};
use super::violation::{NAMED, Violation};
use super::{git, in_repo};
use crate::process::ProcessRunner;

/// Stashes and commits of a clone, by id, that the project had when it was asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Shared {
    stashes: BTreeSet<String>,
    commits: BTreeSet<String>,
}

/// Asks the project again for what the checks counted on.
pub(super) fn still_shared(runner: &dyn ProcessRunner, report: &Report) -> Result<(), Violation> {
    let Shared { stashes, commits } = &report.shared;
    let Some((repo, clone)) = &report.canonical else {
        return Err(Violation::GoneFromProject);
    };
    let project = Project {
        runner,
        repo,
        clone,
    };
    let is_gone = || {
        let has_stashes = stashes.is_empty() || stashes.is_subset(&project.stashes()?);
        Ok(!has_stashes || !project.lacks(commits)?.is_empty())
    };
    match is_gone() {
        Ok(false) => Ok(()),
        Ok(true) => Err(Violation::GoneFromProject),
        Err(why) => Err(Violation::CloneUnknown(why)),
    }
}

impl Checks<'_> {
    /// Finds work next to what is checked out. `is_head_counted` says that the commits it is at are merged or were found
    /// before.
    pub(super) fn rest_of_clone(
        &self,
        report: &mut Report,
        is_clone: Result<bool, String>,
        is_head_counted: bool,
        is_unborn: bool,
    ) {
        let found = is_clone.and_then(|is_clone| match is_clone {
            true => Ok([
                self.stashes(report)?,
                self.unpushed_elsewhere(report, is_head_counted, is_unborn)?,
            ]),
            false => Ok([None, None]),
        });
        match found {
            Ok(found) => report.violations.extend(found.into_iter().flatten()),
            Err(why) => report.violations.push(Violation::CloneUnknown(why)),
        }
    }

    /// Whether its repository is inside it, not in the project's folder.
    pub(super) fn is_clone(&self) -> Result<bool, String> {
        Ok(repository(self.runner, self.path)?.starts_with(self.path))
    }

    /// Which of the clone's `commits` the project doesn't have. Notes the others in `report`.
    pub(super) fn only_in_clone(
        &self,
        report: &mut Report,
        commits: Vec<String>,
    ) -> Result<BTreeSet<String>, String> {
        let commits: BTreeSet<String> = commits.into_iter().collect();
        let lost = self.project().lacks(&commits)?;
        let shared = commits.difference(&lost).cloned();
        report.shared.commits.extend(shared);
        Ok(lost)
    }

    fn project(&self) -> Project<'_> {
        Project {
            runner: self.runner,
            repo: self.repo,
            clone: self.path,
        }
    }

    fn stashes(&self, report: &mut Report) -> Result<Option<Violation>, String> {
        let stashes = stashes_of(self.runner, self.path)?;
        if stashes.is_empty() {
            return Ok(None);
        }
        let theirs = self.project().stashes()?;
        let count = stashes.difference(&theirs).count();
        let shared = stashes.intersection(&theirs).cloned();
        report.shared.stashes.extend(shared);
        Ok((count > 0).then_some(Violation::Stashed { count }))
    }

    fn unpushed_elsewhere(
        &self,
        report: &mut Report,
        is_head_counted: bool,
        is_unborn: bool,
    ) -> Result<Option<Violation>, String> {
        // For each commit the branch it was found from.
        let mut args = vec!["log", "--no-show-signature", "--format=%H %S", "--branches"];
        args.extend(match (is_unborn, is_head_counted) {
            (true, _) => &["--not", "--remotes"][..],
            (false, true) => &["--not", "HEAD", "--remotes"],
            (false, false) => &["HEAD", "--not", "--remotes"],
        });
        args.push("--");
        let commits = self.git_without_warning("git log", &args)?;
        let commits = String::from_utf8_lossy(&commits);
        let commits: Vec<(&str, &str)> = commits
            .lines()
            .map(|line| line.split_once(' ').unwrap_or((line, "")))
            .collect();
        let ids = commits.iter().map(|(id, _)| (*id).to_owned()).collect();
        let lost = self.only_in_clone(report, ids)?;
        let name = |from: &str| from.strip_prefix("refs/heads/").unwrap_or(from).to_owned();
        let branches: BTreeSet<String> = commits
            .iter()
            .filter(|(id, _)| lost.contains(*id))
            .map(|(_, from)| name(from))
            .collect();
        Ok((!lost.is_empty()).then(|| Violation::UnpushedElsewhere {
            count: lost.len(),
            of: branches.len(),
            branches: branches.into_iter().take(NAMED).collect(),
        }))
    }
}

/// The repository a clone was made from.
struct Project<'a> {
    runner: &'a dyn ProcessRunner,
    repo: &'a Path,
    clone: &'a Path,
}

impl Project<'_> {
    fn stashes(&self) -> Result<BTreeSet<String>, String> {
        self.is_apart()?;
        stashes_of(self.runner, self.repo)
    }

    /// Which of `commits` no branch or tag leads to. That git still has a commit isn't enough: without a name for it, git
    /// throws it away some day.
    fn lacks(&self, commits: &BTreeSet<String>) -> Result<BTreeSet<String>, String> {
        if commits.is_empty() {
            return Ok(BTreeSet::new());
        }
        self.is_apart()?;
        let lines = |ids: &[&str]| ids.iter().map(|id| format!("{id}\n")).collect::<String>();
        let all: Vec<&str> = commits.iter().map(String::as_str).collect();
        // `git rev-list` fails over a commit that isn't there.
        let format = "--batch-check=%(objectname) %(objecttype)";
        let known = self.ask("git cat-file", &["cat-file", format], lines(&all))?;
        let mut there = Vec::new();
        let mut lost = BTreeSet::new();
        let mut answers = known.lines();
        for id in all {
            let answer = answers.next().and_then(|line| line.strip_prefix(id));
            match answer {
                Some(" commit") => there.push(id),
                Some(" missing") => _ = lost.insert(id.to_owned()),
                _ => return Err("Unexpected output from git cat-file.".to_owned()),
            }
        }
        if !there.is_empty() {
            let args = ["rev-list", "--stdin", "--not", "--branches", "--tags"];
            let nameless = self.ask("git rev-list", &args, lines(&there))?;
            // With the commits before them, which are the project's own business.
            let ours = nameless.lines().filter(|id| commits.contains(*id));
            lost.extend(ours.map(str::to_owned));
        }
        Ok(lost)
    }

    /// Fails when the project's repository would go with the clone.
    fn is_apart(&self) -> Result<(), String> {
        match repository(self.runner, self.repo)?.starts_with(self.clone) {
            true => Err("The project's own repository is inside it.".to_owned()),
            false => Ok(()),
        }
    }

    fn ask(&self, command: &str, args: &[&str], input: String) -> Result<String, String> {
        let run = git(in_repo(self.repo, args)).stdin(input);
        let output = said_without_warning(self.runner, &run, command)?;
        Ok(String::from_utf8_lossy(&output).into_owned())
    }
}

/// The folder `folder`'s branches and stashes are in.
fn repository(runner: &dyn ProcessRunner, folder: &Path) -> Result<PathBuf, String> {
    let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let said = said_without_warning(runner, &git(in_repo(folder, &args)), "git rev-parse")?;
    let said = said.strip_suffix(b"\n").unwrap_or(&said);
    let common = Path::new(OsStr::from_bytes(said)).canonicalize();
    common.map_err(|_| "Its repository wasn't found.".to_owned())
}

fn stashes_of(runner: &dyn ProcessRunner, folder: &Path) -> Result<BTreeSet<String>, String> {
    let args = ["stash", "list", "--no-show-signature", "--format=%H"];
    let stashes = said_without_warning(runner, &git(in_repo(folder, &args)), "git stash list")?;
    let stashes = String::from_utf8_lossy(&stashes);
    Ok(stashes.lines().map(str::to_owned).collect())
}
