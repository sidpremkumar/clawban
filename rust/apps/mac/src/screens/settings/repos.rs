//! What the board settings ask about repos and what is in them: T3's projects and models, git's branches, Clove's
//! layout, GitHub's labels, the worktrees agents left, and a picture for an icon.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use clawban_domain::agent_runtime::WorktreeKind;
use clawban_domain::board::workspace::T3Project;
use clawban_domain::ids::LinearTeamId;
use clawban_domain::pr::labels::Label;
use clawban_engine::command::SettingsCommand;
use clawban_integrations::clove::{self, Layout};
use clawban_integrations::git::Git;
use clawban_integrations::github::labels::{self, LabelError, LabelSource};
use clawban_integrations::github::{Client, GhError};
use clawban_integrations::http::guarded::GuardedClient;
use clawban_integrations::http::images::{Image, MAX_ICON_BYTES, board_icon};
use clawban_integrations::linear::dates::{Day, UTC};
use clawban_integrations::linear::due_today::{self, Due};
use clawban_integrations::linear::model::WorkflowState;
use clawban_integrations::process::{SystemRunner, Tool};
use clawban_integrations::t3::models::{self, Provider};
use clawban_integrations::worktree::{Candidate, Confirmed, SweepResult, Violation, Worktrees};
use clawban_store::settings::local_repos::{LocalRepo, RepoProbe, register};
use rune::Tx;

use super::fixtures;
use super::outside::{Outside, Refused, t3_projects};
use crate::platform::zone::SystemZone;
use crate::shell::state::AppState;

/// What T3 has on this Mac.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Workspaces {
    pub is_installed: bool,
    pub projects: Vec<T3Project>,
    pub providers: Vec<Provider>,
    /// Why the projects couldn't be listed.
    pub error: Option<String>,
}

/// What is known of a repo's folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoFacts {
    pub is_repo: bool,
    pub default_branch: Option<String>,
    pub branches: Vec<String>,
    pub layout: Layout,
    pub has_clove: bool,
}

/// Why a repo's labels aren't there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoLabels {
    NotInstalled,
    SignedOut,
    Refused(Refused),
}

/// A worktree as the list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tree {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub is_clove: bool,
    pub is_tracked: bool,
    pub bytes: Option<u64>,
    pub head: Option<String>,
    /// Why it has to stay.
    pub kept: Option<String>,
    /// What a sweep takes. The demo's have none.
    pub candidate: Option<Candidate>,
}

impl From<Candidate> for Tree {
    fn from(found: Candidate) -> Self {
        let why = found.report.violations.first().map(Violation::summary);
        let kept = (!found.is_removable())
            .then(|| why.unwrap_or_else(|| "Failed safety check".to_owned()));
        Self {
            path: found.path.clone(),
            branch: found.branch.clone(),
            is_clove: found.kind == WorktreeKind::Clove,
            is_tracked: found.is_tracked,
            bytes: found.bytes,
            head: found.report.head.clone(),
            kept,
            candidate: Some(found),
        }
    }
}

/// Asks git itself.
struct Probe<'a>(&'a SystemRunner);

impl RepoProbe for Probe<'_> {
    fn root(&self, folder: &Path) -> Option<PathBuf> {
        Git::new(self.0, folder).root().ok()
    }

    fn default_branch(&self, root: &Path) -> Option<String> {
        Git::new(self.0, root).default_branch().ok()?
    }
}

/// A path as a program takes it: T3 may write the home folder as `~`.
fn expanded(home: &Path, path: &str) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(path),
    }
}

impl Outside {
    /// The user's day.
    pub fn today(&self) -> Day {
        match self {
            Self::Demo => Day::of(clawban_engine::demo::NOW, &UTC),
            Self::Mac { clock, .. } => Day::of(clock.now().into(), &SystemZone),
        }
    }

    pub fn workspaces(&self) -> Workspaces {
        let Self::Mac { clock, .. } = self else {
            return fixtures::workspaces();
        };
        let runner = Arc::new(SystemRunner::new());
        let (paths, projects) = t3_projects(&runner, clock);
        if !paths.launcher().exists() {
            return Workspaces::default();
        }
        let (projects, error) = match projects {
            Ok(projects) => (projects, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        Workspaces {
            is_installed: true,
            projects,
            providers: models::load(&paths),
            error,
        }
    }

    pub fn repo_facts(&self, folder: &str) -> RepoFacts {
        if matches!(self, Self::Demo) {
            return fixtures::repo_facts();
        }
        let runner = SystemRunner::new();
        let root = expanded(runner.home(), folder);
        let git = Git::new(&runner, &root);
        RepoFacts {
            is_repo: git.is_repo().unwrap_or(false),
            default_branch: git.default_branch().ok().flatten(),
            branches: git.branches().unwrap_or_default(),
            layout: clove::layout_of_repo(&root),
            has_clove: runner.locate(Tool::Clove).is_some(),
        }
    }

    /// The repo a folder the user picked is in.
    pub fn local_repo(&self, folder: &Path) -> Result<LocalRepo, Refused> {
        let runner = SystemRunner::new();
        // Without Clove's list the repo is as good; it only isn't marked.
        let with_clove = clove::initialized_repos(&runner, runner.home()).unwrap_or_default();
        let with_clove: Vec<_> = with_clove.into_iter().collect();
        register(&mut Vec::new(), folder, &with_clove, &Probe(&runner)).map_err(Refused::because)
    }

    /// Has T3 make the repo's worktrees with Clove, or stops that, by its t3.json.
    pub fn set_clove(&self, on: bool, folder: &str) -> Result<(), Refused> {
        let live = matches!(self, Self::Mac { live: true, .. });
        if !live {
            let doing = if on {
                "add Clove to"
            } else {
                "take Clove out of"
            };
            return Err(Refused::dry_run(format!("{doing} t3.json in {folder}")));
        }
        let runner = SystemRunner::new();
        clove::set_enabled(on, &expanded(runner.home(), folder))
            .map_err(|why| Refused::Because(format!("Couldn't update t3.json: {why}")))
    }

    pub fn labels(&self, folder: &Path) -> Result<Vec<Label>, NoLabels> {
        let Self::Mac { live, clock, .. } = self else {
            return Ok(fixtures::labels());
        };
        let runner = Arc::new(SystemRunner::new());
        if runner.locate(Tool::Gh).is_none() {
            return Err(NoLabels::NotInstalled);
        }
        if !live {
            let would_have = "list the repo's labels on GitHub";
            return Err(NoLabels::Refused(Refused::dry_run(would_have)));
        }
        let folder = expanded(runner.home(), &folder.to_string_lossy());
        let client = Client::new(runner, Arc::clone(clock));
        labels::list(&client, &LabelSource::Folder(folder)).map_err(|why| match why {
            LabelError::Gh(GhError::NotInstalled) => NoLabels::NotInstalled,
            LabelError::Gh(GhError::NotLoggedIn) => NoLabels::SignedOut,
            other => NoLabels::Refused(Refused::because(other)),
        })
    }

    /// Downloads a picture for a board, from a public address only.
    pub fn icon(&self, url: &str) -> Result<Vec<u8>, Refused> {
        if !matches!(self, Self::Mac { live: true, .. }) {
            return Err(Refused::dry_run(format!("download {url}")));
        }
        let image = board_icon(&GuardedClient::new(), url).map_err(Refused::because)?;
        Ok(image.bytes)
    }

    /// Reads a picture the user picked.
    pub fn icon_file(file: &Path) -> Result<Vec<u8>, Refused> {
        let size = std::fs::metadata(file).map_err(Refused::because)?.len();
        if size > MAX_ICON_BYTES {
            return Err(Refused::because(
                clawban_domain::board::icon::IconError::TooLarge,
            ));
        }
        let bytes = std::fs::read(file).map_err(Refused::because)?;
        let image = Image::check(bytes, MAX_ICON_BYTES).map_err(Refused::because)?;
        Ok(image.bytes)
    }

    /// The repo's worktrees, each checked. That asks GitHub about their pull requests.
    pub fn trees(
        &self,
        repo: &str,
        tracked: &BTreeMap<String, Option<String>>,
    ) -> Result<Vec<Tree>, Refused> {
        let Self::Mac { live, .. } = self else {
            return Ok(fixtures::trees());
        };
        if !live {
            let would_have = "check the repo's worktrees against their pull requests on GitHub";
            return Err(Refused::dry_run(would_have));
        }
        let runner = Arc::new(SystemRunner::new());
        let home = runner.home().to_owned();
        let repo = expanded(&home, repo);
        let found = Worktrees::new(runner, home).discover(&repo, tracked, &[]);
        Ok(found.into_iter().map(Tree::from).collect())
    }

    /// Removes the worktrees the user picked. Each is checked once more just before.
    pub fn sweep(
        &self,
        repo: &str,
        picked: &[Tree],
        approve_clove_steps: bool,
    ) -> Result<SweepResult, Refused> {
        match self {
            Self::Demo | Self::Mac { live: false, .. } => {
                let names: Vec<_> = picked.iter().map(Tree::name).collect();
                let names = names.join(", ");
                Err(Refused::dry_run(format!("remove the worktrees {names}")))
            }
            Self::Mac { .. } => {
                let runner = Arc::new(SystemRunner::new());
                let home = runner.home().to_owned();
                let repo = expanded(&home, repo);
                let candidates: Vec<_> =
                    picked.iter().filter_map(|t| t.candidate.clone()).collect();
                let confirmed = candidates.iter().map(|c| Confirmed::by_user(&c.path));
                let confirmed = confirmed.collect();
                Ok(Worktrees::new(runner, home).sweep(
                    &repo,
                    &candidates,
                    confirmed,
                    approve_clove_steps,
                    &[],
                ))
            }
        }
    }

    /// The states of a team's workflow, which are the columns of its board.
    pub fn states(&self, team: &LinearTeamId) -> Result<Vec<WorkflowState>, Refused> {
        let team = team.clone();
        let mut all = self.linear(
            "read the team's workflow in Linear".to_owned(),
            || Ok(BTreeMap::from([(team.clone(), fixtures::states())])),
            |api| api.team_states(std::slice::from_ref(&team)),
        )?;
        Ok(all.remove(&team).unwrap_or_default())
    }

    /// The tickets due on a day, with what a new board for them needs.
    pub fn due(&self, day: Day, include_overdue: bool, is_new: bool) -> Result<Due, Refused> {
        self.linear(
            format!("ask Linear for the tickets due {}", day.short()),
            || {
                Ok(Due {
                    issues: fixtures::due(),
                    states: BTreeMap::new(),
                })
            },
            |api| due_today::fetch(api, day, include_overdue, is_new),
        )
    }
}

impl Tree {
    /// Its branch, or its folder's name.
    pub fn name(&self) -> String {
        let folder = || self.path.file_name().unwrap_or_default().to_string_lossy();
        self.branch.clone().unwrap_or_else(|| folder().into_owned())
    }
}

impl AppState {
    /// Has a repo among those to choose from, on every board.
    pub fn remember_repo(&mut self, repo: LocalRepo, tx: &mut Tx) {
        let mut rex = self.settings().rex.clone();
        rex.local_repos.retain(|known| known.path != repo.path);
        rex.local_repos.push(repo);
        rex.local_repos
            .sort_by_key(|repo| repo.title.to_lowercase());
        self.apply(SettingsCommand::Rex(Box::new(rex)), tx);
    }
}
