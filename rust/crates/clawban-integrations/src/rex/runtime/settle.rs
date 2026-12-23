//! Stopping agents and cleaning up after them.

use std::path::Path;
use std::slice;
use std::thread;

use clawban_domain::agent_runtime::{RexAgentRef, RuntimeError, RuntimeKind, WorktreeKind};
use clawban_domain::card::agent::CardAgent;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{RexBlockId, RexSessionId};
use clawban_domain::pr::PrDetails;

use super::{RexRuntime, failed, pane_of};
use crate::rex::audit::Entry;
use crate::rex::models;
use crate::worktree::{Confirmed, Policy, RemoveOptions, Target, Violation, WorktreeError};

/// How many times to look whether a closed pane is gone.
const EXIT_LOOKS: u32 = 8;

/// Removing an agent's worktree along with its pane.
#[derive(Clone, Debug)]
pub struct RemoveWorktree {
    pub policy: Policy,
    /// Keep Clove clones made from it.
    pub keep_forks: bool,
    /// Let Clove run the repo's teardown steps.
    pub approve_clove_steps: bool,
    /// Pull requests that needn't be looked up.
    pub known_prs: Vec<PrDetails>,
}

impl Default for RemoveWorktree {
    fn default() -> Self {
        Self {
            policy: Policy::LocalOnly,
            keep_forks: false,
            approve_clove_steps: false,
            known_prs: Vec::new(),
        }
    }
}

/// How to stop an agent.
#[derive(Clone, Debug, Default)]
pub struct SettleOptions {
    /// The user asked for this, or turned it on for the board. `None` keeps the worktree.
    pub remove_worktree: Option<RemoveWorktree>,
}

impl RexRuntime {
    /// Closes an agent's pane and removes its worktree if asked to. Whatever stands in the way of the removal is found
    /// before the pane is closed, and everything is checked again after. The worktree stays until the pane is gone.
    pub fn settle_with(
        &self,
        agent: &CardAgent,
        options: &SettleOptions,
    ) -> Result<(), RuntimeError> {
        let rex = pane_of(agent.rex.as_ref())?;
        let client = &self.parts.client;
        let panes = client
            .inspect_readable(&rex.session_id)
            .ok()
            .and_then(|inspection| Some(inspection.window_of(&rex.block_id)?.blocks.len()))
            .unwrap_or_else(|| rex.pane_count.unwrap_or(1) as usize);
        if panes > 1 {
            return Err(RuntimeError::Failed(format!(
                "Rex window has {panes} panes; close the extra panes in Rex or detach this card."
            )));
        }

        let path = agent.worktree_path.as_deref().filter(|p| !p.is_empty());
        let removal = options
            .remove_worktree
            .as_ref()
            .zip(path.map(Path::new))
            .filter(|_| rex.worktree_kind != WorktreeKind::None);
        let Some((remove, path)) = removal else {
            let _ = client.close(&rex.session_id, &rex.block_id);
            self.clean_up(slice::from_ref(rex), "settle", None);
            return Ok(());
        };

        let worktrees = &self.parts.worktrees;
        let repo = worktrees
            .main_repo(path, rex.worktree_kind)
            .ok_or_else(|| failed(WorktreeError::BadRepo(path.to_owned())))?;
        let target = Target {
            repo: &repo,
            path,
            kind: rex.worktree_kind,
            branch: agent.branch.as_deref(),
            policy: remove.policy,
            known_prs: &remove.known_prs,
        };
        // The agent itself is still in there.
        let mut before = worktrees.check(&target).once_left();
        if !before.is_safe() {
            return Err(failed(before.into_error()));
        }
        let _ = client.close(&rex.session_id, &rex.block_id);
        if !self.wait_until_gone(&rex.session_id, &rex.block_id) {
            let why = "the agent may still be running in Rex".to_owned();
            before.violations.push(Violation::OccupantsUnknown(why));
            return Err(failed(before.into_error()));
        }
        let how = RemoveOptions {
            approve_clove_steps: remove.approve_clove_steps,
            keep_forks: remove.keep_forks,
            force: false,
        };
        worktrees
            .remove(&target, how, Confirmed::by_user(path))
            .map_err(failed)?;
        self.clean_up(slice::from_ref(rex), "settle", None);
        Ok(())
    }

    /// Waits a moment for a closed pane to be gone. `false` when it is still there, or Rex doesn't say.
    #[must_use]
    pub(super) fn wait_until_gone(&self, session: &RexSessionId, block: &RexBlockId) -> bool {
        for look in 0..EXIT_LOOKS {
            if look > 0 {
                thread::sleep(self.exit_poll);
            }
            let is_gone = match self.parts.client.inspect(session) {
                Ok(inspection) => inspection.window_of(block).is_none(),
                Err(error) => error.is_session_missing(),
            };
            if is_gone {
                return true;
            }
        }
        false
    }

    /// Lets go of an agent whose pane goes on without Clawban.
    pub fn detach(&self, agent: &CardAgent) {
        if let Some(rex) = &agent.rex {
            self.clean_up(slice::from_ref(rex), "detach", None);
        }
    }

    /// Lets go of a captain or minion.
    pub fn detach_coordinator(&self, coordinator: &CoordinatorThread) {
        if let Some(rex) = pane_in_rex(coordinator) {
            self.clean_up(slice::from_ref(rex), "detach", Some("coordinator"));
        }
    }

    /// Lets go of everyone on a board that is deleted.
    pub fn detach_all<'a>(
        &self,
        coordinators: impl IntoIterator<Item = &'a CoordinatorThread>,
        agents: impl IntoIterator<Item = &'a CardAgent>,
    ) {
        let coordinators = coordinators.into_iter().filter_map(pane_in_rex);
        let coordinators: Vec<RexAgentRef> = coordinators.cloned().collect();
        let agents = agents
            .into_iter()
            .filter(|agent| agent.effective_runtime() == RuntimeKind::Rex);
        let agents: Vec<RexAgentRef> = agents.filter_map(|agent| agent.rex.clone()).collect();
        let everyone: Vec<_> = coordinators.iter().chain(&agents).collect();
        let everyone: Vec<_> = everyone.iter().map(|rex| rex.agent_id.clone()).collect();
        self.parts.tokens.revoke(&everyone);
        self.forget(&coordinators, "detach", Some("coordinator"));
        self.forget(&agents, "detach", None);
    }

    fn clean_up(&self, agents: &[RexAgentRef], event: &'static str, role: Option<&'static str>) {
        let ids: Vec<_> = agents.iter().map(|rex| rex.agent_id.clone()).collect();
        self.parts.tokens.revoke(&ids);
        self.forget(agents, event, role);
    }

    /// Deletes what was kept about agents, and notes it.
    fn forget(&self, agents: &[RexAgentRef], event: &'static str, role: Option<&'static str>) {
        for rex in agents {
            models::delete_prompt(&rex.agent_id, &self.parts.prompts);
            self.parts.telemetry.forget(&rex.agent_id, &rex.block_id);
            let entry = Entry::new(event).agent(rex);
            self.parts.audit.record(match role {
                Some(role) => entry.role(role),
                None => entry,
            });
        }
    }
}

fn pane_in_rex(coordinator: &CoordinatorThread) -> Option<&RexAgentRef> {
    let is_rex = coordinator.effective_runtime() == RuntimeKind::Rex;
    coordinator.rex.as_ref().filter(|_| is_rex)
}
