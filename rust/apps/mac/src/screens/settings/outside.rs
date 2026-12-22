//! What the sheets ask of the world outside Clawban. In the demo a few made-up answers; without `--live` nothing goes to
//! Linear, and what would have is said instead. All of it takes time, so ask through `AppState::in_background`.

use std::path::Path;
use std::sync::Arc;

use clawban_domain::board::workspace::T3Project;
use clawban_domain::card::threads::ThreadSummary;
use clawban_domain::ids::LinearTeamId;
use clawban_domain::secrets::SecretKey;
use clawban_domain::time::Clock;
use clawban_integrations::git::Git;
use clawban_integrations::http::UreqClient;
use clawban_integrations::linear::dates::Day;
use clawban_integrations::linear::model::{IssueDetail, IssueHit, Project, Team};
use clawban_integrations::linear::{self, LinearApi, LinearError};
use clawban_integrations::process::SystemRunner;
use clawban_integrations::rex::RexClient;
use clawban_integrations::rex::import::{Pane, panes};
use clawban_integrations::t3::cli::{self, Cli};
use clawban_integrations::t3::db::Database;
use clawban_integrations::t3::paths::T3Paths;
use clawban_kit::ui::DryRunNotice;
use clawban_store::paths::DataRoot;
use clawban_store::secrets::SecretFile;

use super::fixtures;
use crate::shell::state::{AppState, Phase};

/// Why there is no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The app isn't live, so nothing was asked. Holds what would have been.
    DryRun(DryRunNotice),
    /// In words for the user.
    Because(String),
}

impl Refused {
    pub fn dry_run(would_have: impl Into<String>) -> Self {
        Self::DryRun(DryRunNotice::new(would_have))
    }

    pub fn because(why: impl ToString) -> Self {
        Self::Because(why.to_string())
    }
}

/// The threads T3 lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Threads {
    pub projects: Vec<T3Project>,
    pub threads: Vec<ThreadSummary>,
    /// "project: why" for each project that couldn't be listed.
    pub errors: Vec<String>,
}

#[derive(Clone)]
pub enum Outside {
    Demo,
    Mac {
        root: DataRoot,
        live: bool,
        clock: Arc<dyn Clock>,
    },
}

/// Whether the app acts on the world, going by the services as they run.
pub fn is_live(app: &AppState) -> bool {
    match &app.phase {
        Phase::Ready(session) => session.services.as_ref().is_some_and(|s| s.is_live()),
        _ => false,
    }
}

impl Outside {
    pub fn of(app: &AppState) -> Self {
        if app.place.is_demo() {
            return Self::Demo;
        }
        Self::Mac {
            root: app.place.root.clone(),
            live: is_live(app),
            clock: Arc::clone(&app.place.clock),
        }
    }

    /// Whether the user connected Linear. An unreadable file of keys says so, rather than looking like no keys.
    pub fn has_linear(&self) -> Result<bool, Refused> {
        let Self::Mac { root, .. } = self else {
            return Ok(true);
        };
        let secrets = SecretFile::new(root);
        let has = |key| secrets.read(key).map_err(Refused::because);
        Ok(has(SecretKey::LinearApiKey)?.is_some() || has(SecretKey::LinearOAuthTokens)?.is_some())
    }

    /// Asks Linear, or says what would have been asked.
    pub(super) fn linear<T>(
        &self,
        would_have: String,
        demo: impl FnOnce() -> Result<T, LinearError>,
        ask: impl FnOnce(&dyn LinearApi) -> Result<T, LinearError>,
    ) -> Result<T, Refused> {
        let Self::Mac { root, live, clock } = self else {
            return demo().map_err(Refused::because);
        };
        if !self.has_linear()? {
            return Err(Refused::because(LinearError::NotConnected));
        }
        if !live {
            return Err(Refused::dry_run(would_have));
        }
        let keys = SecretFile::new(root);
        let save = SecretFile::new(root);
        let api = linear::connect(
            &keys,
            Arc::new(UreqClient::new()),
            Arc::clone(clock),
            Box::new(move |tokens| {
                // The sign-in works until its next refresh without this, so there is nobody to tell.
                let _ = save.set(SecretKey::LinearOAuthTokens, &tokens);
            }),
        );
        api.and_then(|api| ask(api.as_ref()))
            .map_err(Refused::because)
    }

    pub fn search_issues(&self, term: &str) -> Result<Vec<IssueHit>, Refused> {
        self.linear(
            format!("search Linear for \"{term}\""),
            || Ok(fixtures::search(term)),
            |api| api.search_issues(term, 10),
        )
    }

    pub fn issue(&self, reference: &str) -> Result<IssueDetail, Refused> {
        self.linear(
            format!("fetch {reference} from Linear"),
            || fixtures::issue(reference),
            |api| api.issue(reference, false),
        )
    }

    pub fn due_issues(&self, day: Day, overdue: bool) -> Result<Vec<IssueDetail>, Refused> {
        self.linear(
            format!("ask Linear for the tickets due {}", day.short()),
            || Ok(fixtures::due()),
            |api| api.due_issues(day, overdue),
        )
    }

    pub fn teams(&self) -> Result<Vec<Team>, Refused> {
        self.linear(
            "list your teams in Linear".to_owned(),
            || Ok(fixtures::teams()),
            |api| api.teams(),
        )
    }

    /// The team's projects that aren't over.
    pub fn projects(&self, team: &LinearTeamId) -> Result<Vec<Project>, Refused> {
        let is_open = |p: &Project| !matches!(p.state.as_deref(), Some("completed" | "canceled"));
        let mut all = self.linear(
            "list the team's projects in Linear".to_owned(),
            || Ok(fixtures::projects()),
            |api| api.projects(team),
        )?;
        all.retain(is_open);
        Ok(all)
    }

    /// `None` without T3's CLI on this Mac.
    pub fn threads(&self) -> Option<Threads> {
        let Self::Mac { clock, .. } = self else {
            return Some(fixtures::threads());
        };
        let runner = Arc::new(SystemRunner::new());
        let (paths, projects) = t3_projects(&runner, clock);
        if !paths.launcher().exists() {
            return None;
        }
        let projects = match projects {
            Ok(projects) => projects,
            Err(why) => {
                return Some(Threads {
                    errors: vec![format!("T3 Code: {why}")],
                    ..Threads::default()
                });
            }
        };
        let listing = Cli::new(runner).all_threads(&projects);
        let errors = listing.errors.iter();
        Some(Threads {
            errors: errors
                .map(|(title, why)| format!("{title}: {why}"))
                .collect(),
            threads: listing.threads.into_iter().map(listed).collect(),
            projects,
        })
    }

    /// The panes that run in Rex. Never starts Rex.
    pub fn panes(&self) -> Result<Vec<Pane>, Refused> {
        if matches!(self, Self::Demo) {
            return Ok(fixtures::panes());
        }
        let runner = Arc::new(SystemRunner::new());
        let home = runner.home().to_owned();
        panes(&RexClient::new(runner, home, || {})).map_err(Refused::because)
    }

    /// The branch new work in the repo starts from.
    pub fn default_branch(&self, repo: &str) -> Option<String> {
        if matches!(self, Self::Demo) {
            return Some("main".to_owned());
        }
        let runner = SystemRunner::new();
        Git::new(&runner, Path::new(repo)).default_branch().ok()?
    }
}

/// As the engine takes it.
fn listed(thread: cli::ThreadSummary) -> ThreadSummary {
    ThreadSummary {
        id: thread.id,
        title: thread.title,
        status: thread.status,
        link: thread.link,
        created_at: thread.created_at,
        updated_at: thread.updated_at,
        project_id: thread.project,
        pull_requests: thread.pull_requests,
        settled: thread.settled == Some(true),
        parent: thread.parent,
    }
}

pub(super) fn t3_projects(
    runner: &Arc<SystemRunner>,
    clock: &Arc<dyn Clock>,
) -> (T3Paths, Result<Vec<T3Project>, String>) {
    let paths = T3Paths::of_user(runner.home());
    let database = Database::new(paths.database(), Arc::clone(clock));
    let projects = database.projects().map_err(|why| why.to_string());
    (paths, projects)
}
