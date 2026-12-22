//! A world where nothing happens and nothing may be done.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use clawban_domain::agent_runtime::{AgentSnapshot, RuntimeError};
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::ThreadId;
use clawban_domain::inbox::review::LatestRun;
use clawban_domain::pr::{PrDetails, PullRequestRef};
use clawban_domain::time::{SystemClock, Timestamp};
use clawban_integrations::github::cache::Refreshed;
use clawban_integrations::github::{Client, GhError};
use clawban_integrations::poller::CancelToken;
use clawban_integrations::process::{FakeRunner, ProcessError, Tool};
use clawban_integrations::rex::audit::AuditLog;
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::rex::telemetry::RexEvent;
use clawban_integrations::t3::db::messages::UserMessage;
use clawban_integrations::t3::db::runs::RunSignature;

use super::{SampleLinear, lock};
use crate::command::Visit;
use crate::engine::Engine;
use crate::monitor::agent::Sighting;
use crate::monitor::eyes::{Eyes, Recent};
use crate::outbound::Hands;
use crate::outbound::fakes::{FakeApp, FakeHands};
use crate::outbound::live::ShippedApp;
use crate::ports::Outside;
use crate::sync::LinearReader;

/// What an agent does when it is looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doing {
    Working,
    /// It waits until the user answers this.
    Asking(String),
}

/// For services in a dry run: no agent answers, and there is only what is put in here. Asking for the hands that would
/// send something panics, unless there are some that only write it down, so a test in which something would really be
/// sent fails.
#[derive(Clone)]
pub struct Quiet {
    /// What GitHub says.
    pub pulls: Vec<PrDetails>,
    /// Why GitHub says nothing.
    pub github_pause: Option<GhError>,
    /// What looking at an agent fails with.
    pub silence: RuntimeError,
    /// What every agent does. While that is nothing, looking at one fails.
    pub agents: Arc<Mutex<Option<Doing>>>,
    /// `None` isn't connected.
    pub linear: Option<Arc<SampleLinear>>,
    /// The one client everybody reads GitHub with.
    pub github: Arc<Client>,
    /// What live services act with.
    pub hands: Option<Arc<FakeHands>>,
}

impl Default for Quiet {
    /// As where `gh` isn't installed.
    fn default() -> Self {
        let nothing = FakeRunner::always(Err(ProcessError::NotInstalled(Tool::Gh)));
        Self {
            pulls: Vec::new(),
            github_pause: None,
            silence: RuntimeError::Failed("nothing to see".to_owned()),
            agents: Arc::default(),
            linear: None,
            github: Arc::new(Client::new(Arc::new(nothing), Arc::new(SystemClock))),
            hands: None,
        }
    }
}

impl Outside for Quiet {
    fn eyes(&self, _: &Engine) -> Arc<dyn Eyes> {
        Arc::new(self.clone())
    }

    fn hands(&self, _: &Engine) -> Arc<dyn Hands> {
        let hands = self.hands.clone();
        hands.unwrap_or_else(|| panic!("nothing may be sent here"))
    }

    fn shipped(&self) -> Arc<dyn ShippedApp> {
        let is_live = self.hands.is_some();
        assert!(is_live, "a dry run doesn't ask about the installed app");
        Arc::new(FakeApp::default())
    }

    fn redactor(&self) -> Arc<Redactor> {
        Arc::default()
    }

    fn audit(&self) -> Arc<AuditLog> {
        Arc::new(AuditLog::new("/nowhere/audit.log", Arc::new(SystemClock)))
    }

    fn linear(&self) -> Option<LinearReader> {
        Some(LinearReader::new(self.linear.clone()?))
    }

    fn build(&self) -> String {
        "1".to_owned()
    }

    fn listen_to_rex(&self, cancel: &CancelToken, _: &mut dyn FnMut(&RexEvent)) {
        while !cancel.is_cancelled() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn github(&self) -> Arc<Client> {
        self.github.clone()
    }
}

impl Eyes for Quiet {
    fn look(&self, agent: &CardAgent) -> Result<Sighting, RuntimeError> {
        let kind = agent.effective_runtime();
        let seen = |status| AgentSnapshot::new(agent.thread_id.clone(), kind, status);
        let snapshot = match lock(&self.agents).clone() {
            None => return Err(self.silence.clone()),
            Some(Doing::Working) => seen(AgentStatus::Running),
            Some(Doing::Asking(question)) => AgentSnapshot {
                pending_request_count: 1,
                waiting_request: Some(question.clone()),
                last_message: Some(question),
                ..seen(AgentStatus::Waiting)
            },
        };
        Ok(Sighting {
            snapshot,
            failure: None,
            has_exited: false,
        })
    }

    fn latest_runs(&self, _: &[ThreadId]) -> HashMap<ThreadId, RunSignature> {
        HashMap::new()
    }

    fn unsettled(&self, _: &[ThreadId]) -> HashSet<ThreadId> {
        HashSet::new()
    }

    fn visits(&self) -> Vec<Visit> {
        Vec::new()
    }

    fn user_messages(&self, _: &[ThreadId]) -> HashMap<ThreadId, UserMessage> {
        HashMap::new()
    }

    fn latest_run(&self, _: &CoordinatorThread) -> Option<LatestRun> {
        None
    }

    fn hook_spoke_at(&self, _: &CoordinatorThread) -> Option<Timestamp> {
        None
    }

    fn titles(&self, _: &[ThreadId]) -> HashMap<ThreadId, String> {
        HashMap::new()
    }

    fn recent(&self, _: &ThreadId) -> Vec<Recent> {
        Vec::new()
    }

    fn is_connected_to_t3(&self) -> bool {
        true
    }

    fn is_repo(&self, _: &str) -> bool {
        true
    }

    fn refresh_pulls(&self, _: &[String], _: &HashSet<String>, _: bool) -> Refreshed {
        Refreshed::default()
    }

    fn github_pause(&self) -> Option<GhError> {
        self.github_pause.clone()
    }

    fn pull(&self, url: &str) -> Option<PrDetails> {
        self.pulls.iter().find(|pull| pull.url == url).cloned()
    }

    fn find_pulls(&self, _: &str, _: &[String]) -> HashMap<String, Vec<PullRequestRef>> {
        HashMap::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::{Config, start};
    use crate::testing::Rig;

    #[test]
    fn services_run_on_it_and_have_nothing_to_act_with() {
        let url = "https://github.com/acme/trails/pull/7";
        let quiet = Quiet {
            pulls: vec![PrDetails::open(7, url, "Trails")],
            ..Quiet::default()
        };
        let rig = Rig::with_outside(Arc::new(quiet));
        let services = start(&rig.engine, Config::default()).unwrap();
        let desk = rig.engine.services().unwrap();
        assert!(!desk.tools.out.is_live() && desk.linear().is_none());
        assert_eq!(desk.tools.eyes.pull(url).unwrap().title, "Trails");
        assert!(
            desk.tools
                .eyes
                .pull("https://github.com/acme/trails/pull/8")
                .is_none()
        );
        services.stop();
    }
}
