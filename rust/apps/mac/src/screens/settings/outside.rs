//! What the sheets ask of the world outside Clawban: the engine's lookups, with the reason in words when there is no
//! answer. The demo's sheets have more to show than its boards need, so they have answers of their own. All of it takes
//! time, so ask through `AppState::in_background`.

use std::collections::BTreeMap;
use std::sync::Arc;

use clawban_domain::board::workspace::T3Project;
use clawban_domain::card::threads::ThreadSummary;
use clawban_domain::ids::LinearTeamId;
use clawban_domain::secrets::SecretKey;
use clawban_domain::time::Clock;
use clawban_engine::engine::Engine;
use clawban_engine::ports::{Lookups, Secrets};
use clawban_engine::services::PANICKED;
use clawban_engine::sync::LinearReader;
use clawban_integrations::linear::LinearError;
use clawban_integrations::linear::dates::Day;
use clawban_integrations::linear::due_today::Due;
use clawban_integrations::linear::model::{IssueDetail, IssueHit, Project, Team, WorkflowState};
use clawban_integrations::rex::import::Pane;
use clawban_kit::ui::DryRunNotice;
use clawban_store::secrets::SecretFile;

use super::fixtures;
use crate::shell::after_panic::AfterPanic;
use crate::shell::state::AppState;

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

    /// Why, or what would have happened.
    pub fn words(&self) -> &str {
        match self {
            Self::Because(why) => why,
            Self::DryRun(notice) => &notice.would_have,
        }
    }
}

impl AfterPanic for Refused {
    fn after_panic() -> Self {
        Self::because(PANICKED)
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
        /// `None` until the boards are open.
        lookups: Option<Arc<dyn Lookups>>,
        /// The engine's, which keeps what it read.
        secrets: Arc<dyn Secrets>,
        live: bool,
        clock: Arc<dyn Clock>,
    },
}

impl Outside {
    pub fn of(app: &AppState) -> Self {
        if app.place.is_demo() {
            return Self::Demo;
        }
        let ports = app.engine().map(Engine::ports);
        Self::Mac {
            lookups: ports.map(|ports| ports.lookups.clone()),
            secrets: ports.map_or_else(
                || Arc::new(SecretFile::new(&app.place.root)) as Arc<dyn Secrets>,
                |ports| ports.secrets.clone(),
            ),
            live: app.is_live(),
            clock: Arc::clone(&app.place.clock),
        }
    }

    /// Whether the user connected Linear. An unreadable file of keys says so, rather than looking like no keys.
    pub fn has_linear(&self) -> Result<bool, Refused> {
        let Self::Mac { secrets, .. } = self else {
            return Ok(true);
        };
        let has = |key| secrets.read(key).map_err(Refused::because);
        Ok(has(SecretKey::LinearApiKey)?.is_some() || has(SecretKey::LinearOAuthTokens)?.is_some())
    }

    /// Reads Linear. What is only read is asked without `--live` too.
    fn linear<T>(
        &self,
        demo: impl FnOnce() -> Result<T, LinearError>,
        ask: impl FnOnce(&LinearReader) -> Result<T, LinearError>,
    ) -> Result<T, Refused> {
        let Self::Mac { lookups, .. } = self else {
            return demo().map_err(Refused::because);
        };
        // Says why when the keys can't be read.
        self.has_linear()?;
        let linear = lookups.as_ref().and_then(|lookups| lookups.linear());
        let linear = linear.ok_or(LinearError::NotConnected);
        linear
            .and_then(|linear| ask(&linear))
            .map_err(Refused::because)
    }

    /// The first `most` issues whose titles fit.
    pub fn search_issues(&self, term: &str, most: u32) -> Result<Vec<IssueHit>, Refused> {
        self.linear(
            || {
                Ok(fixtures::search(term)
                    .into_iter()
                    .take(most as usize)
                    .collect())
            },
            |linear| linear.search_issues(term, most),
        )
    }

    pub fn issue(&self, reference: &str) -> Result<IssueDetail, Refused> {
        self.linear(
            || fixtures::issue(reference),
            |linear| linear.issue(reference, false),
        )
    }

    pub fn due_issues(&self, day: Day, overdue: bool) -> Result<Vec<IssueDetail>, Refused> {
        self.linear(
            || Ok(fixtures::due()),
            |linear| linear.due_issues(day, overdue),
        )
    }

    /// The tickets due on a day. For a new board also the states of their teams.
    pub fn due(&self, day: Day, include_overdue: bool, is_new: bool) -> Result<Due, Refused> {
        let demo = || {
            Ok(Due {
                issues: fixtures::due(),
                states: BTreeMap::new(),
            })
        };
        self.linear(demo, |linear| linear.due(day, include_overdue, is_new))
    }

    pub fn teams(&self) -> Result<Vec<Team>, Refused> {
        self.linear(|| Ok(fixtures::teams()), LinearReader::teams)
    }

    /// The states of a team's workflow, which are the columns of its board.
    pub fn states(&self, team: &LinearTeamId) -> Result<Vec<WorkflowState>, Refused> {
        self.linear(|| Ok(fixtures::states()), |linear| linear.states(team))
    }

    /// The team's projects that aren't over.
    pub fn projects(&self, team: &LinearTeamId) -> Result<Vec<Project>, Refused> {
        let is_open = |p: &Project| !matches!(p.state.as_deref(), Some("completed" | "canceled"));
        let mut all = self.linear(|| Ok(fixtures::projects()), |linear| linear.projects(team))?;
        all.retain(is_open);
        Ok(all)
    }

    /// `None` without T3 Code on this Mac.
    pub fn threads(&self) -> Option<Threads> {
        let Self::Mac { lookups, .. } = self else {
            return Some(fixtures::threads());
        };
        let lookups = lookups.as_ref().filter(|lookups| lookups.t3_installed())?;
        let projects = match lookups.t3_projects() {
            Ok(projects) => projects,
            Err(why) => {
                return Some(Threads {
                    errors: vec![format!("T3 Code: {why}")],
                    ..Threads::default()
                });
            }
        };
        let listing = lookups.t3_threads(&projects);
        let errors = listing.errors.iter();
        Some(Threads {
            errors: errors
                .map(|(title, why)| format!("{title}: {why}"))
                .collect(),
            threads: listing.threads.into_iter().map(Into::into).collect(),
            projects,
        })
    }

    /// The panes that run in Rex. Never starts Rex.
    pub fn panes(&self) -> Result<Vec<Pane>, Refused> {
        match self {
            Self::Demo => Ok(fixtures::panes()),
            Self::Mac { lookups: None, .. } => Ok(Vec::new()),
            Self::Mac {
                lookups: Some(lookups),
                ..
            } => lookups.rex_panes().map_err(Refused::because),
        }
    }

    /// The branch new work in the repo starts from.
    pub fn default_branch(&self, repo: &str) -> Option<String> {
        match self {
            Self::Demo => Some("main".to_owned()),
            Self::Mac { lookups, .. } => lookups.as_ref()?.default_branch(repo),
        }
    }
}
