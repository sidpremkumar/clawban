//! What the monitor sees with: everything it reads from T3, Rex and GitHub. Reading changes nothing there, so it is
//! done in a dry run too.

use std::collections::{HashMap, HashSet};

use clawban_domain::agent_runtime::RuntimeError;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::chat::transcript::Item;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::ThreadId;
use clawban_domain::inbox::review::LatestRun;
use clawban_domain::pr::{PrDetails, PullRequestRef};
use clawban_domain::time::Timestamp;
use clawban_integrations::github::GhError;
use clawban_integrations::github::cache::Refreshed;
use clawban_integrations::t3::db::messages::UserMessage;
use clawban_integrations::t3::db::runs::RunSignature;

use super::agent::Sighting;
use crate::command::Visit;

/// A look ended in a panic, which is a bug, but no reason to stop looking at the others.
const LOOK_BROKE: &str = "Clawban couldn't read what the agent's app said.";

/// Looks at each on a thread of its own, since most of a look is waiting. The answers come in the order of `agents`.
pub(super) fn together(
    agents: &[CardAgent],
    look: impl Fn(&CardAgent) -> Result<Sighting, RuntimeError> + Sync,
) -> Vec<Result<Sighting, RuntimeError>> {
    let look = &look;
    std::thread::scope(|scope| {
        let looks = agents.iter().map(|agent| scope.spawn(move || look(agent)));
        let looks: Vec<_> = looks.collect();
        let broke = |_| Err(RuntimeError::Failed(LOOK_BROKE.to_owned()));
        let looks = looks.into_iter();
        looks
            .map(|look| look.join().unwrap_or_else(broke))
            .collect()
    })
}

/// One of the last things in a thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recent {
    pub item: Item,
    /// When it last changed.
    pub at: Option<Timestamp>,
}

/// Every call blocks.
pub trait Eyes: Send + Sync {
    /// How an agent is doing.
    fn look(&self, agent: &CardAgent) -> Result<Sighting, RuntimeError>;

    /// How several agents are doing, in their order.
    fn look_at(&self, agents: &[CardAgent]) -> Vec<Result<Sighting, RuntimeError>> {
        together(agents, |agent| self.look(agent))
    }

    /// Whether T3 may have written anything since the last call. In doubt it did. One cheap question for all threads.
    fn has_t3_news(&self) -> bool {
        true
    }

    /// The latest run of each thread that has one: a cheap way to tell that something changed.
    fn latest_runs(&self, threads: &[ThreadId]) -> HashMap<ThreadId, RunSignature>;

    /// Those of `threads` that T3 shows as taken back out of settled.
    fn unsettled(&self, threads: &[ThreadId]) -> HashSet<ThreadId>;

    /// When threads last finished and were last looked at, for the ones where that is recent.
    fn visits(&self) -> Vec<Visit>;

    /// The last message the user typed into each of `threads` in T3 that has one.
    fn user_messages(&self, threads: &[ThreadId]) -> HashMap<ThreadId, UserMessage>;

    /// How a coordinator's latest run stands. `None` when that can't be told.
    fn latest_run(&self, coordinator: &CoordinatorThread) -> Option<LatestRun>;

    /// When Rex's hook last said something about a coordinator. `None` when it never did.
    fn hook_spoke_at(&self, coordinator: &CoordinatorThread) -> Option<Timestamp>;

    /// The titles of those of `threads` T3 knows.
    fn titles(&self, threads: &[ThreadId]) -> HashMap<ThreadId, String>;

    /// The newest items of a thread in T3, oldest first. None when it can't be read.
    fn recent(&self, thread: &ThreadId) -> Vec<Recent>;

    /// Clawban has what it takes to change threads in T3.
    fn is_connected_to_t3(&self) -> bool;

    /// Whether a folder is in a git repo. One that can't be asked about isn't.
    fn is_repo(&self, folder: &str) -> bool;

    /// Reads the pull requests whose time has come, or with `force` all of them.
    fn refresh_pulls(&self, urls: &[String], working: &HashSet<String>, force: bool) -> Refreshed;

    /// Why nothing can be read from GitHub now: `gh` is missing or signed out, or the rate limit is used up.
    fn github_pause(&self) -> Option<GhError>;

    /// What GitHub last said about a pull request. Asks nobody.
    fn pull(&self, url: &str) -> Option<PrDetails>;

    /// The pull requests opened from branches of the repo in a folder, by branch.
    fn find_pulls(&self, folder: &str, branches: &[String])
    -> HashMap<String, Vec<PullRequestRef>>;
}
