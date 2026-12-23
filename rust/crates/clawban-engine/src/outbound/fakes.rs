//! Hands that act on nothing, for tests of what acts.

use std::collections::VecDeque;
use std::convert::Infallible;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use clawban_domain::agent_runtime::{
    RexCli, RuntimeError, RuntimeKind, SendRequest, StartRequest, Started,
};
use clawban_domain::board::workspace::{RexCliChoice, ThreadModel};
use clawban_domain::card::agent::CardAgent;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{LinearIssueId, LinearStateId, ThreadId};
use clawban_domain::mission::linear::RemoteMilestone;
use clawban_domain::time::Timestamp;
use clawban_integrations::clove::CloveError;
use clawban_integrations::github::labels::LabelError;
use clawban_integrations::github::pictures::Posted;
use clawban_integrations::github::{Client, GhError};
use clawban_integrations::hex::mcp::{HexMcpError, HexMcpSetup};
use clawban_integrations::linear::model::NewProject;
use clawban_integrations::linear::sync::{Executed, Plan, execute};
use clawban_integrations::linear::{LinearApi, LinearError};
use clawban_integrations::process::ProcessRunner;
use clawban_integrations::rex::hooks::{HookError, HookInstaller};
use clawban_integrations::t3::requests::{AnswerError, PendingRequest, Response};
use clawban_integrations::worktree::{Candidate, SweepResult};

#[cfg(test)]
use super::Outbound;
use super::live::ShippedApp;
use super::real::move_issue;
use super::{
    Asker, GitHubAct, GitHubDone, Hands, MilestoneWrite, ProjectDraft, Settle, StartCoordinator,
    Sweep, ThreadAct, ThreadError,
};
use crate::ports::fakes::Bug;
use crate::ports::{AgentCli, CliRegistration, PortError};

/// When everything that is started here starts.
const T0: Timestamp = Timestamp::from_unix(1_796_904_000);

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The shipped app, doing neither or either.
#[derive(Default)]
pub struct FakeApp {
    pub has_lock: Mutex<bool>,
    pub runs: Mutex<bool>,
}

impl ShippedApp for FakeApp {
    fn holds_its_lock(&self) -> bool {
        *lock(&self.has_lock)
    }
    fn is_running(&self) -> bool {
        *lock(&self.runs)
    }
}

type OnStart = Box<dyn Fn() + Send>;
type OnSettle = Box<dyn Fn(bool) + Send>;

/// Writes down each call. Calls fail with the errors queued in `failures`, first come first served.
#[derive(Default)]
pub struct FakeHands {
    pub calls: Mutex<Vec<String>>,
    pub sent: Mutex<Vec<(ThreadId, SendRequest)>>,
    pub prompts: Mutex<Vec<String>>,
    /// The models coordinators were started with.
    pub models: Mutex<Vec<Option<ThreadModel>>>,
    /// What they were to run in on Rex boards, when that wasn't the board's usual.
    pub rex_choices: Mutex<Vec<Option<RexCliChoice>>>,
    /// The agents asked for, those that couldn't start too.
    pub starts: Mutex<Vec<StartRequest>>,
    /// Branches that are there already.
    pub taken_branches: Mutex<Vec<String>>,
    is_rex: Mutex<bool>,
    /// The Linear that is written to, in tests of that.
    pub linear: Mutex<Option<Arc<dyn LinearApi>>>,
    pub failures: Mutex<VecDeque<RuntimeError>>,
    /// The same for what is done to a T3 thread beyond a message that waits its turn.
    pub thread_failures: Mutex<VecDeque<ThreadError>>,
    /// The answers to agents' requests.
    pub answers: Mutex<Vec<Response>>,
    /// The GitHub that is changed, and what runs commands, in tests of that.
    pub github: Option<(Client, Arc<dyn ProcessRunner>)>,
    /// What `gh` says when the next change fails, without a GitHub.
    pub github_failure: Mutex<Option<String>>,
    /// For each worktree that was to go with its pane, whether Clove's own steps are approved.
    pub approvals: Mutex<Vec<bool>>,
    /// Runs while a session is being started.
    pub on_start: Mutex<Option<OnStart>>,
    /// Runs while a thread is being settled, or unsettled.
    pub on_settle: Mutex<Option<OnSettle>>,
    /// Strikes at a call, by the words in `calls`.
    pub bug: Bug,
}

impl fmt::Debug for FakeHands {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut hands = f.debug_struct("FakeHands");
        hands.field("calls", &self.calls).finish_non_exhaustive()
    }
}

impl FakeHands {
    pub fn shared() -> Arc<Self> {
        Arc::default()
    }

    /// Hands that ask `runner` for `gh` and for the user's shell.
    #[cfg(test)]
    pub(crate) fn on_github(
        runner: Arc<dyn ProcessRunner>,
        clock: Arc<dyn clawban_domain::time::Clock>,
    ) -> Arc<Self> {
        Arc::new(Self {
            github: Some((Client::new(runner.clone(), clock), runner)),
            ..Self::default()
        })
    }

    /// A gate that is open, with these hands behind it.
    #[cfg(test)]
    pub(crate) fn live(self: &Arc<Self>, clock: Arc<dyn clawban_domain::time::Clock>) -> Outbound {
        use super::live::{Origin, Permit};
        let permit = Permit::ask(Arc::new(|| Origin::Own), Arc::new(FakeApp::default())).unwrap();
        Outbound::live(Arc::clone(self) as Arc<dyn Hands>, permit, clock)
    }

    pub fn fail(&self, error: RuntimeError) {
        lock(&self.failures).push_back(error);
    }

    /// Agents start in Rex from now on.
    pub fn runs_in_rex(&self) {
        *lock(&self.is_rex) = true;
    }

    /// The calls since the last look.
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut lock(&self.calls))
    }

    /// Who was sent what, since the last look.
    pub fn take_sent(&self) -> Vec<(String, String)> {
        let sent = std::mem::take(&mut *lock(&self.sent));
        let sent = sent.into_iter();
        sent.map(|(to, request)| (to.to_string(), request.message))
            .collect()
    }

    fn call(&self, what: String) -> Result<(), RuntimeError> {
        self.bug.strike(&what);
        lock(&self.calls).push(what);
        lock(&self.failures).pop_front().map_or(Ok(()), Err)
    }
}

impl Hands for FakeHands {
    fn send(&self, agent: &CardAgent, request: &SendRequest) -> Result<(), RuntimeError> {
        self.call(format!("send {}", agent.thread_id))?;
        let mut sent = lock(&self.sent);
        sent.push((agent.thread_id.clone(), request.clone()));
        Ok(())
    }

    fn send_to_coordinator(
        &self,
        to: &CoordinatorThread,
        request: &SendRequest,
    ) -> Result<(), RuntimeError> {
        self.call(format!("send {}", to.thread_id))?;
        let mut sent = lock(&self.sent);
        sent.push((to.thread_id.clone(), request.clone()));
        Ok(())
    }

    fn settle(&self, agent: &CardAgent, request: &Settle) -> Result<(), RuntimeError> {
        let what = if request.settled {
            "settle"
        } else {
            "unsettle"
        };
        self.call(format!("{what} {}", agent.thread_id))?;
        if let Some(worktree) = &request.worktree {
            let mut approvals = lock(&self.approvals);
            approvals.push(worktree.approve_clove_steps);
        }
        if let Some(run) = &*lock(&self.on_settle) {
            run(request.settled);
        }
        Ok(())
    }

    fn connect_to_t3(&self) -> Result<(), RuntimeError> {
        self.call("connect".to_owned())
    }

    fn set_rex_hook(&self, _: &HookInstaller, cli: RexCli, install: bool) -> Result<(), HookError> {
        let call = format!("hook {cli:?} {install}");
        lock(&self.calls).push(call);
        Ok(())
    }

    fn set_tools(
        &self,
        _: &dyn CliRegistration,
        cli: AgentCli,
        add: bool,
    ) -> Result<(), PortError> {
        lock(&self.calls).push(format!("tools {cli:?} {add}"));
        Ok(())
    }

    fn set_hex_mcp(&self, _: &HexMcpSetup, cli: AgentCli, add: bool) -> Result<(), HexMcpError> {
        lock(&self.calls).push(format!("hex-mcp {cli:?} {add}"));
        Ok(())
    }

    fn set_clove(&self, root: &Path, on: bool) -> Result<(), CloveError> {
        lock(&self.calls).push(format!("clove {} {on}", root.display()));
        Ok(())
    }

    fn sweep(&self, sweep: Sweep<'_>) -> Result<SweepResult, Infallible> {
        let names: Vec<_> = sweep.picked.iter().map(Candidate::name).collect();
        lock(&self.calls).push(format!("sweep {}", names.join(" ")));
        Ok(SweepResult::default())
    }

    fn let_go(&self, agent: &CardAgent) -> Result<(), RuntimeError> {
        self.call(format!("let go {}", agent.thread_id))
    }

    fn retire(&self, coordinator: &CoordinatorThread) -> Result<(), RuntimeError> {
        self.call(format!("retire {}", coordinator.thread_id))
    }

    fn start(&self, request: &StartRequest) -> Result<Started, RuntimeError> {
        self.call(format!(
            "start {}",
            request.branch.as_deref().unwrap_or("-")
        ))?;
        lock(&self.starts).push(request.clone());
        if let Some(branch) = &request.branch
            && lock(&self.taken_branches).contains(branch)
        {
            // T3's own words.
            return Err(RuntimeError::Failed(format!(
                "T3 Code: Branch \"{branch}\" already exists in project \"web-app\". No thread was created."
            )));
        }
        lock(&self.prompts).push(request.prompt.clone());
        if let Some(run) = &*lock(&self.on_start) {
            run();
        }
        let count = lock(&self.prompts).len();
        Ok(Started {
            thread: format!("new-{count}").as_str().into(),
            link: Some(format!("t3://thread/new-{count}")),
            runtime: if *lock(&self.is_rex) {
                RuntimeKind::Rex
            } else {
                RuntimeKind::T3
            },
            rex: None,
            branch: request.branch.clone(),
            worktree_path: None,
        })
    }

    fn start_coordinator(
        &self,
        request: &StartCoordinator<'_>,
    ) -> Result<CoordinatorThread, RuntimeError> {
        self.call(format!("start {}", request.title))?;
        lock(&self.models).push(request.model.cloned());
        lock(&self.rex_choices).push(request.rex.cloned());
        lock(&self.prompts).push(request.prompt.to_owned());
        if let Some(run) = &*lock(&self.on_start) {
            run();
        }
        let count = lock(&self.prompts).len();
        let mut thread = CoordinatorThread::new(format!("new-{count}").as_str(), T0);
        if request.board.rex.is_some() {
            thread.runtime = Some(RuntimeKind::Rex);
        }
        Ok(thread)
    }

    fn rename(&self, thread: &ThreadId, title: &str) -> Result<(), RuntimeError> {
        self.call(format!("rename {thread}: {title}"))
    }

    fn regenerate_title(&self, thread: &ThreadId) -> Result<(), RuntimeError> {
        self.call(format!("title {thread}"))
    }

    fn restart_session(&self, thread: &ThreadId) -> Result<usize, RuntimeError> {
        self.call(format!("restart {thread}")).map(|()| 1)
    }

    fn change_thread(
        &self,
        thread: &ThreadId,
        act: &ThreadAct,
        _: Asker,
    ) -> Result<(), ThreadError> {
        let _ = self.call(format!("in {thread}: {act}"));
        lock(&self.thread_failures).pop_front().map_or(Ok(()), Err)
    }

    fn answer(
        &self,
        thread: &ThreadId,
        request: &PendingRequest,
        response: &Response,
    ) -> Result<(), AnswerError> {
        let _ = self.call(format!("answer {} in {thread}", request.id));
        lock(&self.answers).push(response.clone());
        Ok(())
    }

    fn add_labels(&self, pull: &str, labels: &[String]) -> Result<(), LabelError> {
        let _ = self.call(format!("label {pull} {}", labels.join(",")));
        Ok(())
    }

    fn remove_labels(&self, pull: &str, labels: &[String]) -> Result<(), LabelError> {
        let _ = self.call(format!("unlabel {pull} {}", labels.join(",")));
        Ok(())
    }

    fn change_github(&self, act: &GitHubAct) -> Result<GitHubDone, GhError> {
        let _ = self.call(act.to_string());
        match &self.github {
            Some((github, programs)) => act.run(github, &**programs),
            None => match (lock(&self.github_failure).take(), act) {
                (Some(why), _) => Err(GhError::Failed(why)),
                (None, GitHubAct::PostImage { picture, .. }) => Ok(GitHubDone::Posted(Posted {
                    url: "https://github.com/demo/picture".to_owned(),
                    markdown: format!("![{}](https://github.com/demo/picture)", picture.alt),
                })),
                (None, _) => Ok(GitHubDone::Sent),
            },
        }
    }

    fn write_linear(&self, plan: &Plan) -> Result<Executed, PortError> {
        let _ = self.call(format!("linear {}", plan.ops.len()));
        let linear = lock(&self.linear).clone();
        let linear = linear.ok_or_else(|| PortError("no Linear in this test".to_owned()))?;
        Ok(execute(plan, &*linear))
    }

    fn save_milestone(&self, write: &MilestoneWrite) -> Result<RemoteMilestone, LinearError> {
        let _ = self.call(format!("milestone {}", write.name));
        let linear = lock(&self.linear).clone();
        write.run(&*linear.ok_or(LinearError::NotConnected)?)
    }

    fn create_project(&self, draft: &ProjectDraft) -> Result<NewProject, LinearError> {
        let _ = self.call(format!("project {}", draft.name));
        let linear = lock(&self.linear).clone();
        draft.run(&*linear.ok_or(LinearError::NotConnected)?)
    }

    fn move_issue(&self, issue: &LinearIssueId, to: &LinearStateId) -> Result<(), LinearError> {
        let _ = self.call(format!("move {issue} to {to}"));
        let linear = lock(&self.linear).clone();
        move_issue(&*linear.ok_or(LinearError::NotConnected)?, issue, to)
    }
}
