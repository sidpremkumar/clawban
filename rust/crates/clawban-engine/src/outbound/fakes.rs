//! Hands that act on nothing, for tests of what acts.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use clawban_domain::agent_runtime::{
    RuntimeError, RuntimeKind, SendRequest, StartRequest, Started,
};
use clawban_domain::card::agent::CardAgent;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::ThreadId;
use clawban_integrations::github::labels::LabelError;
use clawban_integrations::linear::sync::Executed;
use clawban_integrations::linear::sync::Plan;

use super::live::{Origin, Permit, ShippedApp};
use super::{Hands, Outbound, Settle, StartCoordinator};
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
    pub failures: Mutex<VecDeque<RuntimeError>>,
    /// Runs while a session is being started.
    pub on_start: Mutex<Option<OnStart>>,
    /// Runs while a thread is being settled, or unsettled.
    pub on_settle: Mutex<Option<OnSettle>>,
}

impl FakeHands {
    pub(crate) fn shared() -> Arc<Self> {
        Arc::default()
    }

    /// A gate that is open, with these hands behind it.
    pub(crate) fn live(self: &Arc<Self>, clock: Arc<dyn clawban_domain::time::Clock>) -> Outbound {
        let permit = Permit::ask(Arc::new(|| Origin::Own), Arc::new(FakeApp::default())).unwrap();
        Outbound::live(Arc::clone(self) as Arc<dyn Hands>, permit, clock)
    }

    pub(crate) fn fail(&self, error: RuntimeError) {
        self.failures.lock().unwrap().push_back(error);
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
        self.prompts.lock().unwrap().push(request.prompt.clone());
        if let Some(run) = &*self.on_start.lock().unwrap() {
            run();
        }
        let count = self.prompts.lock().unwrap().len();
        Ok(Started {
            thread: format!("new-{count}").as_str().into(),
            link: Some(format!("t3://thread/new-{count}")),
            runtime: RuntimeKind::T3,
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

    fn restart_session(&self, thread: &ThreadId) -> Result<usize, RuntimeError> {
        self.call(format!("restart {thread}")).map(|()| 1)
    }

    fn add_labels(&self, pull: &str, labels: &[String]) -> Result<(), LabelError> {
        let _ = self.call(format!("label {pull} {}", labels.join(",")));
        Ok(())
    }

    fn write_linear(&self, plan: &Plan) -> Result<Executed, PortError> {
        let _ = self.call(format!("linear {}", plan.ops.len()));
        Err(PortError("no Linear in tests".to_owned()))
    }
}
