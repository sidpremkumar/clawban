//! An app that is live, whose hands only write down what they were asked to do.

use std::convert::Infallible;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use clawban_domain::agent_runtime::{RexCli, RuntimeError, SendRequest, StartRequest, Started};
use clawban_domain::card::agent::CardAgent;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{LinearIssueId, LinearStateId, ThreadId};
use clawban_domain::mission::linear::RemoteMilestone;
use clawban_domain::time::SystemClock;
use clawban_engine::engine::Engine;
use clawban_engine::monitor::eyes::Eyes;
use clawban_engine::outbound::live::ShippedApp;
use clawban_engine::outbound::{
    Asker, GitHubAct, GitHubDone, Hands, MilestoneWrite, ProjectDraft, Settle, StartCoordinator,
    Sweep, ThreadAct, ThreadError,
};
use clawban_engine::ports::fakes::{FakeLookups, Quiet};
use clawban_engine::ports::{AgentCli, CliRegistration, Outside, PortError};
use clawban_integrations::clove::CloveError;
use clawban_integrations::github::labels::LabelError;
use clawban_integrations::github::{Client, GhError};
use clawban_integrations::hex::mcp::{HexMcpError, HexMcpSetup};
use clawban_integrations::linear::LinearError;
use clawban_integrations::linear::model::NewProject;
use clawban_integrations::linear::sync::{Executed, Plan};
use clawban_integrations::poller::CancelToken;
use clawban_integrations::rex::audit::AuditLog;
use clawban_integrations::rex::hooks::{HookError, HookInstaller};
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::rex::telemetry::RexEvent;
use clawban_integrations::t3::requests::{AnswerError, PendingRequest, Response};
use clawban_integrations::worktree::SweepResult;

use crate::shell::state::Phase;
use crate::startup::{Place, PortsFor};
use crate::testing::{Rig, app_at};

/// Why a pane with a forked worktree isn't settled.
pub const FORKED: &str = "clove rm refused: clone has child forks; re-run with --keep-forks";

#[derive(Default)]
pub struct Written {
    pub answers: Mutex<Vec<(ThreadId, Response)>>,
    /// What coordinators were told, also when they didn't hear it.
    pub told: Mutex<Vec<(ThreadId, String)>>,
    /// Whether a coordinator hears what it is told. Until then sending fails.
    pub is_heard: AtomicBool,
    pub started: Mutex<Vec<StartRequest>>,
    /// What the next start answers. Without one it fails.
    pub starts: Mutex<Option<Started>>,
    pub settled: Mutex<Vec<Settle>>,
    /// Each change of labels: the pull request, whether they were added, and which.
    pub labels: Mutex<Vec<(String, bool, Vec<String>)>>,
    pub on_github: Mutex<Vec<GitHubAct>>,
}

struct Live(Arc<Written>);

struct NotThere;

impl ShippedApp for NotThere {
    fn holds_its_lock(&self) -> bool {
        false
    }

    fn is_running(&self) -> bool {
        false
    }
}

pub fn live_rig() -> (Rig, Arc<Written>) {
    live_rig_with(FakeLookups::sample())
}

/// The same on a Mac with something else on it.
pub fn live_rig_with(lookups: FakeLookups) -> (Rig, Arc<Written>) {
    let written = Arc::<Written>::default();
    let folder = tempfile::tempdir().unwrap();
    let mut place = Place::demo(folder.path()).unwrap();
    (place.live, place.shipped) = (true, Arc::new(NotThere));
    if let PortsFor::Demo(fakes) = &mut place.ports {
        fakes.outside = Some(Arc::new(Live(Arc::clone(&written))));
        fakes.lookups = Arc::new(lookups);
    }
    let phase = Phase::of(place.open());
    (Rig::with(app_at(place, phase), folder), written)
}

impl Outside for Live {
    fn eyes(&self, engine: &Engine) -> Arc<dyn Eyes> {
        Quiet::default().eyes(engine)
    }

    fn github(&self) -> Arc<Client> {
        Quiet::default().github()
    }

    fn hands(&self, _: &Engine) -> Arc<dyn Hands> {
        Arc::new(Self(Arc::clone(&self.0)))
    }

    fn shipped(&self) -> Arc<dyn ShippedApp> {
        Arc::new(NotThere)
    }

    fn redactor(&self) -> Arc<Redactor> {
        Arc::default()
    }

    fn audit(&self) -> Arc<AuditLog> {
        Arc::new(AuditLog::new("/nowhere/audit.log", Arc::new(SystemClock)))
    }

    fn build(&self) -> String {
        "1".to_owned()
    }

    fn listen_to_rex(&self, _: &CancelToken, _: &mut dyn FnMut(&RexEvent)) {}
}

fn unasked<T>() -> Result<T, RuntimeError> {
    Err(RuntimeError::Failed("no test asks for this".to_owned()))
}

impl Hands for Live {
    fn answer(
        &self,
        thread: &ThreadId,
        _: &PendingRequest,
        response: &Response,
    ) -> Result<(), AnswerError> {
        let mut answers = self.0.answers.lock().unwrap();
        answers.push((thread.clone(), response.clone()));
        Ok(())
    }

    /// Refuses to remove a worktree until its forks may stay.
    fn settle(&self, _: &CardAgent, request: &Settle) -> Result<(), RuntimeError> {
        self.0.settled.lock().unwrap().push(request.clone());
        match &request.worktree {
            Some(remove) if !remove.keep_forks => Err(RuntimeError::Failed(FORKED.to_owned())),
            _ => Ok(()),
        }
    }

    fn send(&self, _: &CardAgent, _: &SendRequest) -> Result<(), RuntimeError> {
        unasked()
    }

    fn send_to_coordinator(
        &self,
        to: &CoordinatorThread,
        request: &SendRequest,
    ) -> Result<(), RuntimeError> {
        let told = (to.thread_id.clone(), request.message.clone());
        self.0.told.lock().unwrap().push(told);
        if self.0.is_heard.load(Ordering::SeqCst) {
            return Ok(());
        }
        unasked()
    }

    fn connect_to_t3(&self) -> Result<(), RuntimeError> {
        Ok(())
    }

    fn set_rex_hook(&self, _: &HookInstaller, _: RexCli, _: bool) -> Result<(), HookError> {
        unreachable!("the card doesn't install hooks")
    }

    fn set_tools(&self, _: &dyn CliRegistration, _: AgentCli, _: bool) -> Result<(), PortError> {
        unreachable!("the card doesn't add tools")
    }

    fn set_hex_mcp(&self, _: &HexMcpSetup, _: AgentCli, _: bool) -> Result<(), HexMcpError> {
        unreachable!("the card doesn't register Hex MCP")
    }

    fn set_clove(&self, _: &Path, _: bool) -> Result<(), CloveError> {
        unreachable!("the card doesn't change repos")
    }

    fn sweep(&self, _: Sweep<'_>) -> Result<SweepResult, Infallible> {
        unreachable!("the card doesn't sweep")
    }

    fn let_go(&self, _: &CardAgent) -> Result<(), RuntimeError> {
        unasked()
    }

    fn retire(&self, _: &CoordinatorThread) -> Result<(), RuntimeError> {
        unasked()
    }

    fn start(&self, request: &StartRequest) -> Result<Started, RuntimeError> {
        self.0.started.lock().unwrap().push(request.clone());
        self.0
            .starts
            .lock()
            .unwrap()
            .take()
            .map_or_else(unasked, Ok)
    }

    fn start_coordinator(
        &self,
        _: &StartCoordinator<'_>,
    ) -> Result<CoordinatorThread, RuntimeError> {
        unasked()
    }

    fn rename(&self, _: &ThreadId, _: &str) -> Result<(), RuntimeError> {
        unasked()
    }

    fn regenerate_title(&self, _: &ThreadId) -> Result<(), RuntimeError> {
        unasked()
    }

    fn restart_session(&self, _: &ThreadId) -> Result<usize, RuntimeError> {
        unasked()
    }

    fn change_thread(&self, _: &ThreadId, _: &ThreadAct, _: Asker) -> Result<(), ThreadError> {
        Ok(())
    }

    fn add_labels(&self, pull: &str, names: &[String]) -> Result<(), LabelError> {
        let mut labels = self.0.labels.lock().unwrap();
        labels.push((pull.to_owned(), true, names.to_vec()));
        Ok(())
    }

    fn remove_labels(&self, pull: &str, names: &[String]) -> Result<(), LabelError> {
        let mut labels = self.0.labels.lock().unwrap();
        labels.push((pull.to_owned(), false, names.to_vec()));
        Ok(())
    }

    fn change_github(&self, act: &GitHubAct) -> Result<GitHubDone, GhError> {
        self.0.on_github.lock().unwrap().push(act.clone());
        Ok(GitHubDone::Sent)
    }

    fn create_project(&self, _: &ProjectDraft) -> Result<NewProject, LinearError> {
        Err(LinearError::NotConnected)
    }

    fn write_linear(&self, _: &Plan) -> Result<Executed, PortError> {
        unreachable!("no board here syncs")
    }

    fn save_milestone(&self, _: &MilestoneWrite) -> Result<RemoteMilestone, LinearError> {
        unreachable!("no board here syncs")
    }

    fn move_issue(&self, _: &LinearIssueId, _: &LinearStateId) -> Result<(), LinearError> {
        unreachable!("no board here syncs")
    }
}

/// Has the screens ask what the services are given, as on the user's Mac, rather than what the demo's sheets show.
pub fn on_this_mac(rig: &mut Rig) {
    rig.update(|app, _| app.place.ports = PortsFor::ThisMac);
}

/// The same with keys that can't be read.
pub fn with_broken_keys(rig: &mut Rig) {
    let why = format!("secrets.json {BROKEN_KEYS}");
    rig.fakes().secrets.fail(&why);
    on_this_mac(rig);
}

/// What is said of those keys, wherever it is said.
pub const BROKEN_KEYS: &str = "isn't valid at line 1, column 2.";
