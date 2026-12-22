//! Hands that act on nothing, for tests of what acts.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use clawban_domain::agent_runtime::{
    RuntimeError, RuntimeKind, SendRequest, StartRequest, Started,
};
use clawban_domain::board::workspace::ThreadModel;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{LinearIssueId, LinearStateId, ThreadId};
use clawban_domain::mission::linear::RemoteMilestone;
use clawban_integrations::github::labels::LabelError;
use clawban_integrations::github::{Client, GhError};
use clawban_integrations::linear::model::NewProject;
use clawban_integrations::linear::sync::{Executed, Plan, execute};
use clawban_integrations::linear::{LinearApi, LinearError};
use clawban_integrations::process::ProcessRunner;
use clawban_integrations::t3::requests::{AnswerError, PendingRequest, Response};

use super::live::{Origin, Permit, ShippedApp};
use super::real::move_issue;
use super::{
    GitHubAct, GitHubDone, Hands, MilestoneWrite, Outbound, ProjectDraft, Settle, StartCoordinator,
    ThreadAct, ThreadError,
};
use crate::ports::PortError;
use crate::testing::T0;

/// The shipped app, doing neither or either.
#[derive(Default)]
pub(crate) struct FakeApp {
    pub has_lock: Mutex<bool>,
    pub runs: Mutex<bool>,
}

impl ShippedApp for FakeApp {
    fn holds_its_lock(&self) -> bool {
        *self.has_lock.lock().unwrap()
    }
    fn is_running(&self) -> bool {
        *self.runs.lock().unwrap()
    }
}

type OnStart = Box<dyn Fn() + Send>;
type OnSettle = Box<dyn Fn(bool) + Send>;

/// Writes down each call. Calls fail with the errors queued in `failures`, first come first served.
#[derive(Default)]
pub(crate) struct FakeHands {
    pub calls: Mutex<Vec<String>>,
    pub sent: Mutex<Vec<(ThreadId, SendRequest)>>,
    pub prompts: Mutex<Vec<String>>,
    /// The models coordinators were started with.
    pub models: Mutex<Vec<Option<ThreadModel>>>,
    /// The agents asked for, those that couldn't start too.
    pub starts: Mutex<Vec<StartRequest>>,
    /// Branches that are there already.
    pub taken_branches: Mutex<Vec<String>>,
    is_rex: Mutex<bool>,
    /// The Linear that is written to, in tests of that.
    pub linear: Mutex<Option<Arc<dyn LinearApi>>>,
    pub failures: Mutex<VecDeque<RuntimeError>>,
    /// The GitHub that is changed, and what runs commands, in tests of that.
    pub github: Option<(Client, Arc<dyn ProcessRunner>)>,
    /// For each worktree that was to go with its pane, whether Clove's own steps are approved.
    pub approvals: Mutex<Vec<bool>>,
    /// Runs while a session is being started.
    pub on_start: Mutex<Option<OnStart>>,
    /// Runs while a thread is being settled, or unsettled.
    pub on_settle: Mutex<Option<OnSettle>>,
}

impl FakeHands {
    pub(crate) fn shared() -> Arc<Self> {
        Arc::default()
    }

    /// Hands that ask `runner` for `gh` and for the user's shell.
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
    pub(crate) fn live(self: &Arc<Self>, clock: Arc<dyn clawban_domain::time::Clock>) -> Outbound {
        let permit = Permit::ask(Arc::new(|| Origin::Own), Arc::new(FakeApp::default())).unwrap();
        Outbound::live(Arc::clone(self) as Arc<dyn Hands>, permit, clock)
    }

    pub(crate) fn fail(&self, error: RuntimeError) {
        self.failures.lock().unwrap().push_back(error);
    }

    /// Agents start in Rex from now on.
    pub(crate) fn runs_in_rex(&self) {
        *self.is_rex.lock().unwrap() = true;
    }

    /// The calls since the last look.
    pub(crate) fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.calls.lock().unwrap())
    }

    /// Who was sent what, since the last look.
    pub(crate) fn take_sent(&self) -> Vec<(String, String)> {
        let sent = std::mem::take(&mut *self.sent.lock().unwrap());
        let sent = sent.into_iter();
        sent.map(|(to, request)| (to.to_string(), request.message))
            .collect()
    }

    fn call(&self, what: String) -> Result<(), RuntimeError> {
        self.calls.lock().unwrap().push(what);
        self.failures
            .lock()
            .unwrap()
            .pop_front()
            .map_or(Ok(()), Err)
    }
}

impl Hands for FakeHands {
    fn send(&self, agent: &CardAgent, request: &SendRequest) -> Result<(), RuntimeError> {
        self.call(format!("send {}", agent.thread_id))?;
        let mut sent = self.sent.lock().unwrap();
        sent.push((agent.thread_id.clone(), request.clone()));
        Ok(())
    }

    fn send_to_coordinator(
        &self,
        to: &CoordinatorThread,
        request: &SendRequest,
    ) -> Result<(), RuntimeError> {
        self.call(format!("send {}", to.thread_id))?;
        let mut sent = self.sent.lock().unwrap();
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
            let mut approvals = self.approvals.lock().unwrap();
            approvals.push(worktree.approve_clove_steps);
        }
        if let Some(run) = &*self.on_settle.lock().unwrap() {
            run(request.settled);
        }
        Ok(())
    }

    fn connect_to_t3(&self) -> Result<(), RuntimeError> {
        self.call("connect".to_owned())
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
        self.starts.lock().unwrap().push(request.clone());
        if let Some(branch) = &request.branch
            && self.taken_branches.lock().unwrap().contains(branch)
        {
            // T3's own words.
            return Err(RuntimeError::Failed(format!(
                "T3 Code: Branch \"{branch}\" already exists in project \"web-app\". No thread was created."
            )));
        }
        self.prompts.lock().unwrap().push(request.prompt.clone());
        if let Some(run) = &*self.on_start.lock().unwrap() {
            run();
        }
        let count = self.prompts.lock().unwrap().len();
        Ok(Started {
            thread: format!("new-{count}").as_str().into(),
            link: Some(format!("t3://thread/new-{count}")),
            runtime: if *self.is_rex.lock().unwrap() {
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
        self.models.lock().unwrap().push(request.model.cloned());
        self.prompts.lock().unwrap().push(request.prompt.to_owned());
        if let Some(run) = &*self.on_start.lock().unwrap() {
            run();
        }
        let count = self.prompts.lock().unwrap().len();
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

    fn change_thread(&self, thread: &ThreadId, act: &ThreadAct) -> Result<(), ThreadError> {
        let _ = self.call(format!("in {thread}: {act}"));
        Ok(())
    }

    fn answer(
        &self,
        thread: &ThreadId,
        request: &PendingRequest,
        _response: &Response,
    ) -> Result<(), AnswerError> {
        let _ = self.call(format!("answer {} in {thread}", request.id));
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
            None => Ok(GitHubDone::Sent),
        }
    }

    fn write_linear(&self, plan: &Plan) -> Result<Executed, PortError> {
        let _ = self.call(format!("linear {}", plan.ops.len()));
        let linear = self.linear.lock().unwrap().clone();
        let linear = linear.ok_or_else(|| PortError("no Linear in this test".to_owned()))?;
        Ok(execute(plan, &*linear))
    }

    fn save_milestone(&self, write: &MilestoneWrite) -> Result<RemoteMilestone, LinearError> {
        let _ = self.call(format!("milestone {}", write.name));
        let linear = self.linear.lock().unwrap().clone();
        write.run(&*linear.ok_or(LinearError::NotConnected)?)
    }

    fn create_project(&self, draft: &ProjectDraft) -> Result<NewProject, LinearError> {
        let _ = self.call(format!("project {}", draft.name));
        let linear = self.linear.lock().unwrap().clone();
        draft.run(&*linear.ok_or(LinearError::NotConnected)?)
    }

    fn move_issue(&self, issue: &LinearIssueId, to: &LinearStateId) -> Result<(), LinearError> {
        let _ = self.call(format!("move {issue} to {to}"));
        let linear = self.linear.lock().unwrap().clone();
        move_issue(&*linear.ok_or(LinearError::NotConnected)?, issue, to)
    }
}
