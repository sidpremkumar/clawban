//! Finding a repo's worktrees, and sweeping up the ones that are done with.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use clawban_domain::agent_runtime::WorktreeKind;
use clawban_domain::pr::PrDetails;

use super::safety::{self, Seen};
use super::state::State;
use super::{Confirmed, Policy, RemoveOptions, Report, Target, Violation, Worktrees};
use super::{in_repo, occupants, parse, paths};
use crate::process::{Invocation, Tool};

const DU: Duration = Duration::from_secs(3);
/// How many worktrees are looked at at the same time.
const AT_ONCE: usize = 4;

/// A worktree that was found, and whether it can go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// With all links followed.
    pub path: PathBuf,
    pub branch: Option<String>,
    pub kind: WorktreeKind,
    /// A card's agent works or worked in it.
    pub is_tracked: bool,
    pub card_title: Option<String>,
    /// `None` when measuring it took too long.
    pub bytes: Option<u64>,
    pub report: Report,
}

impl Candidate {
    /// Its branch, or its folder's name.
    pub fn name(&self) -> String {
        let folder = || self.path.file_name().unwrap_or_default().to_string_lossy();
        self.branch.clone().unwrap_or_else(|| folder().into_owned())
    }

    /// Whether it can be swept.
    pub fn is_removable(&self) -> bool {
        self.report.is_safe()
    }

    /// Whether it's picked for the sweep before the user chooses: Clawban's own, and merged.
    pub fn is_preselected(&self) -> bool {
        self.is_tracked && self.is_removable()
    }

    pub fn state(&self) -> State {
        let mut violations = self.report.violations.iter();
        match violations.any(|violation| matches!(violation, Violation::Occupied(_))) {
            true => State::InUse,
            false => State::Ready,
        }
    }
}

/// A worktree that is still there after a sweep, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SweepIssue {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub reason: String,
}

/// What a sweep did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SweepResult {
    pub removed: Vec<PathBuf>,
    /// Something changed since they were listed.
    pub skipped: Vec<SweepIssue>,
    pub failed: Vec<SweepIssue>,
    pub freed_bytes: u64,
}

struct Found {
    branch: Option<String>,
    kind: WorktreeKind,
}

impl Worktrees {
    /// Every worktree of `repo`, checked and measured: those git lists, Clove's clones, and the `tracked` paths of cards
    /// with the cards' titles. Changes nothing.
    pub fn discover(
        &self,
        repo: &Path,
        tracked: &BTreeMap<String, Option<String>>,
        known_prs: &[PrDetails],
    ) -> Vec<Candidate> {
        let Ok(repo) = repo.canonicalize() else {
            return Vec::new();
        };
        let tracked: BTreeMap<PathBuf, Option<String>> = tracked
            .iter()
            .map(|(path, title)| (paths::canonical_or(path, &self.home), title.clone()))
            .collect();
        let seen = Seen {
            worktrees: Some(safety::list_worktrees(&*self.runner, &repo)),
            occupants: Some(occupants::all(&*self.runner)),
        };
        let found: Vec<(PathBuf, Found)> = self.find(&repo, &tracked, &seen).into_iter().collect();

        let next = AtomicUsize::new(0);
        let candidates = Mutex::new(Vec::with_capacity(found.len()));
        let look = || {
            while let Some((path, found)) = found.get(next.fetch_add(1, Ordering::Relaxed)) {
                let target = Target {
                    repo: &repo,
                    path,
                    kind: found.kind,
                    branch: found.branch.as_deref(),
                    policy: Policy::Merged,
                    known_prs,
                };
                let report = safety::check(&*self.runner, &target, &seen);
                let title = tracked.get(path);
                let candidate = Candidate {
                    path: path.clone(),
                    branch: report.branch.clone(),
                    kind: found.kind,
                    is_tracked: title.is_some(),
                    card_title: title.cloned().flatten(),
                    bytes: self.measure(path),
                    report,
                };
                let mut candidates = candidates.lock().unwrap_or_else(PoisonError::into_inner);
                candidates.push(candidate);
            }
        };
        std::thread::scope(|scope| {
            for _ in 0..AT_ONCE.min(found.len()) {
                scope.spawn(look);
            }
        });
        let mut candidates = candidates
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        candidates.sort_by_cached_key(|candidate| {
            (
                !candidate.is_preselected(),
                !candidate.is_removable(),
                !candidate.is_tracked,
                candidate.name().to_lowercase(),
                candidate.path.clone(),
            )
        });
        candidates
    }

    fn find(
        &self,
        repo: &Path,
        tracked: &BTreeMap<PathBuf, Option<String>>,
        seen: &Seen,
    ) -> BTreeMap<PathBuf, Found> {
        let mut all: BTreeMap<PathBuf, Found> = BTreeMap::new();
        let clove_folder = paths::clove_folder(repo);
        let clove_folder = clove_folder.canonicalize().unwrap_or(clove_folder);
        let kind_of = |path: &Path| match paths::is_inside(path, &clove_folder) {
            true => WorktreeKind::Clove,
            false => WorktreeKind::Git,
        };

        for worktree in seen.worktrees.iter().flatten().flatten() {
            if let Ok(path) = worktree.path.canonicalize() {
                let found = Found {
                    branch: worktree.branch.clone(),
                    kind: kind_of(&path),
                };
                all.insert(path, found);
            }
        }

        let list = Invocation::new(Tool::Clove, in_repo(repo, &["ls", "--json"]));
        let list = self.runner.run(&list);
        for clone in list
            .ok()
            .filter(|output| output.is_success())
            .map(|output| parse::clones(&output.stdout))
            .unwrap_or_default()
        {
            if let Ok(path) = paths::expanded(&clone.path, &self.home).canonicalize() {
                let found = all.entry(path).or_insert(Found {
                    branch: None,
                    kind: WorktreeKind::Clove,
                });
                found.kind = WorktreeKind::Clove;
                if found.branch.is_none() {
                    found.branch = clone.branch;
                }
            }
        }

        // Clones stay on disk when Clove itself is gone.
        for entry in std::fs::read_dir(&clove_folder)
            .into_iter()
            .flatten()
            .flatten()
        {
            let is_hidden = entry.file_name().to_string_lossy().starts_with('.');
            if !is_hidden
                && entry.path().join(".git").exists()
                && let Ok(path) = entry.path().canonicalize()
            {
                all.entry(path).or_insert(Found {
                    branch: None,
                    kind: WorktreeKind::Clove,
                });
            }
        }

        for path in tracked.keys() {
            if path.exists() && paths::is_managed(path, repo) {
                all.entry(path.clone()).or_insert_with(|| Found {
                    branch: None,
                    kind: kind_of(path),
                });
            }
        }
        all.remove(repo);
        all
    }

    /// How much room a folder takes. `None` when that can't be told quickly.
    fn measure(&self, path: &Path) -> Option<u64> {
        let run = Invocation::new(Tool::Du, ["-sk".into(), path.as_os_str().to_owned()]);
        let output = self.runner.run(&run.timeout(DU)).ok()?;
        output
            .is_success()
            .then(|| parse::du_bytes(&output.stdout_text()))?
    }

    /// Removes the worktrees the user picked, each only if it passes every check again now. `confirmed` has one entry for
    /// each; a candidate without one stays.
    pub fn sweep(
        &self,
        repo: &Path,
        candidates: &[Candidate],
        confirmed: Vec<Confirmed>,
        approve_clove_steps: bool,
        known_prs: &[PrDetails],
    ) -> SweepResult {
        let mut result = SweepResult::default();
        for confirmed in confirmed {
            let picked = candidates.iter().find(|c| c.path == confirmed.path);
            let Some(candidate) = picked else {
                continue;
            };
            let target = Target {
                repo,
                path: &candidate.path,
                kind: candidate.kind,
                branch: candidate.branch.as_deref(),
                policy: Policy::Merged,
                known_prs,
            };
            let options = RemoveOptions {
                approve_clove_steps,
                ..RemoveOptions::default()
            };
            let issue = |reason: String| SweepIssue {
                path: candidate.path.clone(),
                branch: candidate.branch.clone(),
                reason,
            };
            match self.remove(&target, options, confirmed) {
                Ok(()) => {
                    result.removed.push(candidate.path.clone());
                    result.freed_bytes += candidate.bytes.unwrap_or(0);
                }
                Err(super::WorktreeError::Unsafe(report)) => {
                    let reason = report.violations.first().map(Violation::summary);
                    result.skipped.push(issue(reason.unwrap_or_default()));
                }
                Err(error) => result.failed.push(issue(error.to_string())),
            }
        }
        result
    }
}
