//! The hands that really act: T3 Code, Rex, GitHub and Linear.

use std::convert::Infallible;
use std::path::Path;
use std::sync::Arc;

use clawban_domain::agent_runtime::{
    RexCli, RuntimeError, RuntimeKind, RuntimeRegistry, SendRequest, SettleRequest, StartIn,
    StartRequest, Started,
};
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{LinearIssueId, LinearStateId, ThreadId};
use clawban_domain::mission::linear::RemoteMilestone;
use clawban_domain::time::Clock;
use clawban_integrations::clove::{self, CloveError};
use clawban_integrations::github::labels::{self, LabelError};
use clawban_integrations::github::{Client, GhError, PrId};
use clawban_integrations::hex::mcp::{HexMcpError, HexMcpSetup, McpClient};
use clawban_integrations::linear::api::IssuePatch;
use clawban_integrations::linear::model::NewProject;
use clawban_integrations::linear::sync::Plan;
use clawban_integrations::linear::sync::{Executed, execute};
use clawban_integrations::linear::{LinearApi, LinearError};
use clawban_integrations::process::ProcessRunner;
use clawban_integrations::rex::RexRuntime;
use clawban_integrations::rex::hooks::{HookError, HookInstaller};
use clawban_integrations::rex::runtime::{SettleOptions, StartCoordinator as StartInRex};
use clawban_integrations::t3::command::Command;
use clawban_integrations::t3::db::queue::Push;
use clawban_integrations::t3::requests::{AnswerError, PendingRequest, Response, respond};
use clawban_integrations::t3::server::Server;
use clawban_integrations::worktree::{Confirmed, SweepResult, Worktrees};

use super::{
    Asker, GitHubAct, GitHubDone, Hands, MilestoneWrite, Part, ProjectDraft, Settle,
    StartCoordinator, Sweep, ThreadAct, ThreadError,
};
use crate::ports::{AgentCli, CliRegistration, PortError};

const NO_PROJECT: &str = "Link the board to a T3 Code project in Board Settings first.";
const NO_LINEAR: &str = "Clawban isn't connected to Linear.";

/// Asks for the Linear connection, which comes and goes with the user's key.
pub type AskLinear = Arc<dyn Fn() -> Option<Arc<dyn LinearApi>> + Send + Sync>;

/// Changes only the issue's state.
pub(super) fn move_issue(
    linear: &dyn LinearApi,
    issue: &LinearIssueId,
    to: &LinearStateId,
) -> Result<(), LinearError> {
    let patch = IssuePatch {
        state: Some(to.clone()),
        ..IssuePatch::default()
    };
    linear.update_issue(issue, &patch).map(drop)
}

pub struct RealHandsParts {
    /// Asked each time: the user turns Rex on and off.
    pub runtimes: Arc<dyn Fn() -> RuntimeRegistry + Send + Sync>,
    pub t3: Server,
    /// `None` while Rex is turned off.
    pub rex: Arc<dyn Fn() -> Option<Arc<RexRuntime>> + Send + Sync>,
    pub github: Arc<Client>,
    /// Runs the user's own review commands.
    pub programs: Arc<dyn ProcessRunner>,
    /// Removes what the user sweeps.
    pub worktrees: Worktrees,
    pub linear: AskLinear,
    pub clock: Arc<dyn Clock>,
}

pub struct RealHands {
    parts: RealHandsParts,
}

impl RealHands {
    pub const fn new(parts: RealHandsParts) -> Self {
        Self { parts }
    }

    fn rex(&self) -> Result<Arc<RexRuntime>, RuntimeError> {
        (self.parts.rex)().ok_or(RuntimeError::Unavailable(RuntimeKind::Rex))
    }

    fn t3_failed(error: impl std::fmt::Display) -> RuntimeError {
        RuntimeError::Failed(error.to_string())
    }
}

impl Hands for RealHands {
    fn send(&self, agent: &CardAgent, request: &SendRequest) -> Result<(), RuntimeError> {
        (self.parts.runtimes)()
            .for_agent(agent)?
            .send(agent, request)
    }

    fn send_to_coordinator(
        &self,
        to: &CoordinatorThread,
        request: &SendRequest,
    ) -> Result<(), RuntimeError> {
        if to.effective_runtime() == RuntimeKind::Rex {
            return self.rex()?.send_to_coordinator(to, request);
        }
        let thread = CardAgent::new(to.thread_id.clone(), AgentStatus::Unknown, to.started_at);
        self.send(&thread, request)
    }

    fn settle(&self, agent: &CardAgent, request: &Settle) -> Result<(), RuntimeError> {
        if agent.effective_runtime() == RuntimeKind::Rex && request.settled {
            let remove_worktree = request.worktree.clone();
            return self
                .rex()?
                .settle_with(agent, &SettleOptions { remove_worktree });
        }
        let request = SettleRequest {
            settled: request.settled,
            remove_worktree: false,
        };
        (self.parts.runtimes)()
            .for_agent(agent)?
            .settle(agent, request)
    }

    fn connect_to_t3(&self) -> Result<(), RuntimeError> {
        self.parts.t3.connect().map_err(Self::t3_failed)
    }

    fn set_rex_hook(
        &self,
        installer: &HookInstaller,
        cli: RexCli,
        install: bool,
    ) -> Result<(), HookError> {
        let changed = if install {
            installer.install(cli)
        } else {
            installer.uninstall(cli)
        };
        changed.map(drop)
    }

    fn set_tools(
        &self,
        clis: &dyn CliRegistration,
        cli: AgentCli,
        add: bool,
    ) -> Result<(), PortError> {
        if add {
            clis.register(cli)
        } else {
            clis.unregister(cli)
        }
    }

    fn set_hex_mcp(
        &self,
        setup: &HexMcpSetup,
        cli: AgentCli,
        add: bool,
    ) -> Result<(), HexMcpError> {
        let client = match cli {
            AgentCli::Claude => McpClient::Claude,
            AgentCli::Codex => McpClient::Codex,
            AgentCli::Agy => McpClient::Agy,
        };
        if add {
            setup.register(client)
        } else {
            setup.unregister(client)
        }
    }

    fn set_clove(&self, root: &Path, on: bool) -> Result<(), CloveError> {
        clove::set_enabled(on, root)
    }

    fn sweep(&self, sweep: Sweep<'_>) -> Result<SweepResult, Infallible> {
        let confirmed = sweep.picked.iter().map(|c| Confirmed::by_user(&c.path));
        Ok(self.parts.worktrees.sweep(
            sweep.repo,
            sweep.picked,
            confirmed.collect(),
            sweep.approve_clove_steps,
            &[],
        ))
    }

    fn let_go(&self, agent: &CardAgent) -> Result<(), RuntimeError> {
        self.rex()?.detach(agent);
        Ok(())
    }

    fn retire(&self, coordinator: &CoordinatorThread) -> Result<(), RuntimeError> {
        if coordinator.effective_runtime() == RuntimeKind::Rex {
            self.rex()?.detach_coordinator(coordinator);
            return Ok(());
        }
        let settled = self.parts.t3.set_settled(&coordinator.thread_id, true);
        settled.map_err(Self::t3_failed)
    }

    fn start(&self, request: &StartRequest) -> Result<Started, RuntimeError> {
        let kind = match request.start_in {
            StartIn::T3 { .. } => RuntimeKind::T3,
            StartIn::Rex { .. } => RuntimeKind::Rex,
        };
        (self.parts.runtimes)().get(kind)?.start(request)
    }

    fn start_coordinator(
        &self,
        request: &StartCoordinator<'_>,
    ) -> Result<CoordinatorThread, RuntimeError> {
        let board = request.board;
        if board.rex.is_some() {
            return self.rex()?.start_coordinator(&StartInRex {
                is_minion: request.part == Part::Minion,
                board,
                prompt: request.prompt,
                cli: request.rex.map(|choice| choice.cli),
                model: request.rex.and_then(|choice| choice.model.as_deref()),
                window_label: request.window,
            });
        }
        let Some(project) = &board.t3 else {
            return Err(RuntimeError::Failed(NO_PROJECT.to_owned()));
        };
        let started = self.start(&StartRequest {
            card: None,
            board: board.id,
            board_name: board.name.clone(),
            title: Some(request.title.to_owned()),
            prompt: request.prompt.to_owned(),
            base_branch: None,
            branch: None,
            use_worktree: false,
            start_in: StartIn::T3 {
                project: project.project_id.clone(),
                model: request.model.cloned(),
                options: Vec::new(),
            },
            allow_slash_passthrough: false,
        })?;
        let mut thread = CoordinatorThread::new(started.thread, self.parts.clock.now().into());
        thread.link = started.link;
        Ok(thread)
    }

    fn rename(&self, thread: &ThreadId, title: &str) -> Result<(), RuntimeError> {
        let renamed = self.parts.t3.set_title(thread, title);
        renamed.map_err(Self::t3_failed)
    }

    fn regenerate_title(&self, thread: &ThreadId) -> Result<(), RuntimeError> {
        let asked = Command::regenerate_title(thread.clone());
        self.parts.t3.dispatch(&asked).map_err(Self::t3_failed)
    }

    fn restart_session(&self, thread: &ThreadId) -> Result<usize, RuntimeError> {
        let restarted = self.parts.t3.restart_session(thread);
        restarted.map_err(Self::t3_failed)
    }

    fn change_thread(
        &self,
        thread: &ThreadId,
        act: &ThreadAct,
        by: Asker,
    ) -> Result<(), ThreadError> {
        let t3 = &self.parts.t3;
        if by == Asker::User && t3.tokens.load().is_none() {
            t3.connect()?;
        }
        match act {
            ThreadAct::Stop => t3.stop(thread)?,
            ThreadAct::SendNow { message, how } => match how {
                Push::Steer => t3.send_now(thread, message)?,
                Push::Interrupt => t3.send_interrupting(thread, message)?,
            },
            ThreadAct::Push { run, how } => t3.push(*how, thread, run)?,
            ThreadAct::CancelQueued(run) => t3.dispatch(&Command::CancelQueued {
                thread: thread.clone(),
                run: run.clone(),
            })?,
            ThreadAct::SetModel { selection, from } => {
                t3.set_model(thread, selection.clone(), from.as_deref())?;
            }
        }
        Ok(())
    }

    fn answer(
        &self,
        thread: &ThreadId,
        request: &PendingRequest,
        response: &Response,
    ) -> Result<(), AnswerError> {
        respond(&self.parts.t3, thread, request, response)
    }

    fn add_labels(&self, pull: &str, labels: &[String]) -> Result<(), LabelError> {
        let pull = PrId::parse(pull).ok_or(LabelError::Gh(GhError::NotFound))?;
        labels::add(&self.parts.github, &pull, labels)
    }

    fn remove_labels(&self, pull: &str, labels: &[String]) -> Result<(), LabelError> {
        let pull = PrId::parse(pull).ok_or(LabelError::Gh(GhError::NotFound))?;
        labels::remove(&self.parts.github, &pull, labels)
    }

    fn change_github(&self, act: &GitHubAct) -> Result<GitHubDone, GhError> {
        act.run(&self.parts.github, &*self.parts.programs)
    }

    fn write_linear(&self, plan: &Plan) -> Result<Executed, PortError> {
        let linear = (self.parts.linear)().ok_or_else(|| PortError(NO_LINEAR.to_owned()))?;
        Ok(execute(plan, &*linear))
    }

    fn save_milestone(&self, write: &MilestoneWrite) -> Result<RemoteMilestone, LinearError> {
        write.run(&*(self.parts.linear)().ok_or(LinearError::NotConnected)?)
    }

    fn create_project(&self, draft: &ProjectDraft) -> Result<NewProject, LinearError> {
        draft.run(&*(self.parts.linear)().ok_or(LinearError::NotConnected)?)
    }

    fn move_issue(&self, issue: &LinearIssueId, to: &LinearStateId) -> Result<(), LinearError> {
        let linear = (self.parts.linear)().ok_or(LinearError::NotConnected)?;
        move_issue(&*linear, issue, to)
    }
}

#[cfg(test)]
mod tests;
