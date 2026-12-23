//! Eyes on the real T3, Rex and GitHub.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use clawban_domain::agent_runtime::{RexAgentRef, RuntimeError, RuntimeKind, RuntimeRegistry};
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::ThreadId;
use clawban_domain::inbox::review::LatestRun;
use clawban_domain::pr::ids::RepoId;
use clawban_domain::pr::{PrDetails, PullRequestRef};
use clawban_domain::time::{Clock, Span, Timestamp};
use clawban_integrations::git::Git;
use clawban_integrations::github::cache::{PrCache, Refreshed};
use clawban_integrations::github::discovery::discover;
use clawban_integrations::github::{Client, GhError};
use clawban_integrations::process::ProcessRunner;
use clawban_integrations::rex::RexRuntime;
use clawban_integrations::rex::telemetry::Telemetry;
use clawban_integrations::t3::db::Database;
use clawban_integrations::t3::db::messages::UserMessage;
use clawban_integrations::t3::db::runs::RunSignature;
use clawban_integrations::t3::db::turn_items::TurnItemReader;
use clawban_integrations::t3::db::{ChangeStamp, DbError, Reading};
use clawban_integrations::t3::server::TokenStore;
use clawban_integrations::t3::transcript::ThreadItem;

use super::agent::{FailureSeen, Sighting};
use super::eyes::{Eyes, Recent, together};
use crate::command::Visit;

/// How many of a thread's items [`Eyes::recent`] reads.
const RECENT_ITEMS: u32 = 40;
/// How long a folder's repo on GitHub is remembered.
const REMEMBER_REPO: Span = Span::minutes(15);

pub struct RealEyesParts {
    pub runtimes: Arc<dyn Fn() -> RuntimeRegistry + Send + Sync>,
    pub database: Arc<Database>,
    /// Where T3 keeps the files of its threads.
    pub attachments: PathBuf,
    pub tokens: Arc<dyn TokenStore>,
    pub telemetry: Arc<Telemetry>,
    /// `None` while Rex is turned off.
    pub rex: Arc<dyn Fn() -> Option<Arc<RexRuntime>> + Send + Sync>,
    pub github: Arc<Client>,
    pub pulls: Arc<PrCache>,
    pub runner: Arc<dyn ProcessRunner>,
    pub clock: Arc<dyn Clock>,
}

/// The repo of each folder, for a while.
#[derive(Default)]
struct Repos(HashMap<String, (Option<RepoId>, Timestamp)>);

impl Repos {
    fn of(&self, folder: &str, now: Timestamp) -> Option<&Option<RepoId>> {
        let (repo, at) = self.0.get(folder)?;
        (now.since(*at) < REMEMBER_REPO).then_some(repo)
    }

    fn keep(&mut self, folder: &str, repo: Option<RepoId>, now: Timestamp) {
        self.0.retain(|_, (_, at)| now.since(*at) < REMEMBER_REPO);
        self.0.insert(folder.to_owned(), (repo, now));
    }
}

pub struct RealEyes {
    parts: RealEyesParts,
    repos: Mutex<Repos>,
    /// T3's database as it was the last time anybody asked for news.
    stamp: Mutex<Option<ChangeStamp>>,
}

impl RealEyes {
    pub fn new(parts: RealEyesParts) -> Self {
        Self {
            parts,
            repos: Mutex::default(),
            stamp: Mutex::default(),
        }
    }

    fn has_exited(&self, agent: &CardAgent) -> bool {
        let exit = |rex: &RexAgentRef| self.parts.telemetry.exit_of(&rex.block_id);
        agent.rex.as_ref().and_then(exit).is_some()
    }

    /// What was read from T3. A read that failed counts as news, so the next round reads again.
    fn or_again<T: Default>(&self, read: Result<T, DbError>) -> T {
        read.unwrap_or_else(|_| {
            *self.stamp.lock().unwrap_or_else(PoisonError::into_inner) = None;
            T::default()
        })
    }

    fn repo(&self, folder: &str) -> Option<RepoId> {
        let now = Timestamp::from(self.parts.clock.now());
        let repos = || self.repos.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(repo) = repos().of(folder, now) {
            return repo.clone();
        }
        let origin = Git::new(&*self.parts.runner, folder).origin_url();
        let repo = origin.ok().and_then(|url| RepoId::from_remote(&url));
        repos().keep(folder, repo.clone(), now);
        repo
    }
}

impl Eyes for RealEyes {
    fn look(&self, agent: &CardAgent) -> Result<Sighting, RuntimeError> {
        let snapshot = (self.parts.runtimes)().for_agent(agent)?.status(agent)?;
        let is_t3 = agent.effective_runtime() == RuntimeKind::T3;
        // Without a reason the run still failed.
        let failure = if is_t3 && snapshot.status == AgentStatus::Failed {
            let failure = self.parts.database.latest_failure(&agent.thread_id);
            failure.ok().flatten().map(|why| FailureSeen {
                text: why.describe(),
                at: why.failed_at,
            })
        } else {
            None
        };
        Ok(Sighting {
            has_exited: self.has_exited(agent),
            failure,
            snapshot,
        })
    }

    /// Asks Rex once about each session, however many of the agents are in it.
    fn look_at(&self, agents: &[CardAgent]) -> Vec<Result<Sighting, RuntimeError>> {
        let rex = (self.parts.rex)();
        let session = |agent: &CardAgent| match (&agent.rex, agent.effective_runtime()) {
            (Some(pane), RuntimeKind::Rex) => Some(pane.session_id.clone()),
            _ => None,
        };
        let sessions: BTreeSet<_> = agents.iter().filter_map(session).collect();
        let sessions = sessions.iter().filter_map(|id| {
            let inspection = rex.as_ref()?.client().inspect(id);
            Some((id.clone(), inspection))
        });
        let sessions: BTreeMap<_, _> = sessions.collect();
        let look = |agent: &CardAgent| {
            let inspection = session(agent).and_then(|id| sessions.get(&id));
            let (Some(rex), Some(inspection)) = (&rex, inspection) else {
                return self.look(agent);
            };
            Ok(Sighting {
                snapshot: rex.status_in(agent, inspection)?,
                failure: None,
                has_exited: self.has_exited(agent),
            })
        };
        together(agents, look)
    }

    fn has_t3_news(&self) -> bool {
        let mut stamp = self.stamp.lock().unwrap_or_else(PoisonError::into_inner);
        match self.parts.database.changed_since(*stamp) {
            Reading::Unchanged => false,
            Reading::Changed(now) => {
                *stamp = now;
                true
            }
        }
    }

    fn latest_runs(&self, threads: &[ThreadId]) -> HashMap<ThreadId, RunSignature> {
        self.or_again(self.parts.database.latest_runs_of(threads))
    }

    fn unsettled(&self, threads: &[ThreadId]) -> HashSet<ThreadId> {
        self.or_again(self.parts.database.unsettled_of(threads))
    }

    fn visits(&self) -> Vec<Visit> {
        let visits = self.or_again(self.parts.database.recent_visits());
        let visits = visits.into_iter().map(|(thread, visit)| Visit {
            thread,
            finished_at: visit.finished_at,
            visited_at: visit.visited_at,
        });
        visits.collect()
    }

    fn user_messages(&self, threads: &[ThreadId]) -> HashMap<ThreadId, UserMessage> {
        self.or_again(self.parts.database.latest_user_messages(threads))
    }

    fn latest_run(&self, coordinator: &CoordinatorThread) -> Option<LatestRun> {
        match coordinator.effective_runtime() {
            RuntimeKind::T3 => self.parts.database.latest_run(&coordinator.thread_id).ok(),
            RuntimeKind::Rex => {
                (self.parts.rex)()?;
                self.parts.telemetry.latest_run(coordinator.rex.as_ref()?)
            }
        }
    }

    fn hook_spoke_at(&self, coordinator: &CoordinatorThread) -> Option<Timestamp> {
        let pane = coordinator.rex.as_ref()?;
        let telemetry = &self.parts.telemetry;
        let said = telemetry.snapshot(&pane.agent_id, &pane.block_id)?;
        Some(said.updated_at)
    }

    fn titles(&self, threads: &[ThreadId]) -> HashMap<ThreadId, String> {
        self.parts.database.titles(threads).unwrap_or_default()
    }

    fn recent(&self, thread: &ThreadId) -> Vec<Recent> {
        let mut reader = TurnItemReader::new(thread.clone(), RECENT_ITEMS);
        let rows = reader.read(&self.parts.database).unwrap_or_default();
        let recent = rows.iter().filter_map(|row| {
            let item = ThreadItem::read(row, &self.parts.attachments)?.item;
            let at = row.updated_at.parse().ok();
            Some(Recent { item, at })
        });
        recent.collect()
    }

    fn is_connected_to_t3(&self) -> bool {
        self.parts.tokens.load().is_some()
    }

    fn is_repo(&self, folder: &str) -> bool {
        let git = Git::new(&*self.parts.runner, folder);
        git.is_repo().unwrap_or(false)
    }

    fn refresh_pulls(&self, urls: &[String], working: &HashSet<String>, force: bool) -> Refreshed {
        self.parts.pulls.refresh(urls, working, force)
    }

    fn github_pause(&self) -> Option<GhError> {
        self.parts.github.paused()
    }

    fn pull(&self, url: &str) -> Option<PrDetails> {
        self.parts.pulls.details(url)
    }

    fn find_pulls(
        &self,
        folder: &str,
        branches: &[String],
    ) -> HashMap<String, Vec<PullRequestRef>> {
        let Some(repo) = self.repo(folder) else {
            return HashMap::new();
        };
        // One that couldn't be asked is asked again soon.
        discover(&self.parts.github, &repo, branches).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folders_repo_is_known_for_a_while_and_then_goes() {
        let start = Timestamp::from_unix(0);
        let mut repos = Repos::default();
        repos.keep("/old", None, start);
        assert!(repos.of("/old", start).is_some());
        let later = start + REMEMBER_REPO;
        assert!(repos.of("/old", later).is_none());
        repos.keep("/new", None, later);
        assert_eq!(repos.0.into_keys().collect::<Vec<_>>(), ["/new"]);
    }
}
