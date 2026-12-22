//! An app whose services run without `--live`, on a world where nothing happens. What the screens would have sent is in
//! the gate's own list, and asking for the hands that would send it fails the test.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use clawban_domain::agent_runtime::RuntimeError;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::ThreadId;
use clawban_domain::inbox::review::LatestRun;
use clawban_domain::pr::{PrDetails, PullRequestRef};
use clawban_domain::time::SystemClock;
use clawban_engine::command::Visit;
use clawban_engine::engine::Engine;
use clawban_engine::monitor::agent::Sighting;
use clawban_engine::monitor::eyes::{Eyes, Recent};
use clawban_engine::outbound::live::ShippedApp;
use clawban_engine::outbound::{Act, Hands};
use clawban_engine::ports::Outside;
use clawban_integrations::github::cache::Refreshed;
use clawban_integrations::github::{Client, GhError};
use clawban_integrations::poller::CancelToken;
use clawban_integrations::rex::audit::AuditLog;
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::rex::telemetry::RexEvent;
use clawban_integrations::t3::db::messages::UserMessage;
use clawban_integrations::t3::db::runs::RunSignature;

use crate::shell::state::Phase;
use crate::startup::{Place, PortsFor};
use crate::testing::{Rig, app_at};

struct Still;

impl Outside for Still {
    fn eyes(&self, _: &Engine) -> Arc<dyn Eyes> {
        Arc::new(Self)
    }

    fn hands(&self, _: &Engine) -> Arc<dyn Hands> {
        panic!("a dry run needs no hands")
    }

    fn shipped(&self) -> Arc<dyn ShippedApp> {
        panic!("a dry run doesn't ask about the installed app")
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

    fn listen_to_rex(&self, cancel: &CancelToken, _: &mut dyn FnMut(&RexEvent)) {
        while !cancel.is_cancelled() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn github(&self) -> Arc<Client> {
        unreachable!("the demo reads no GitHub")
    }
}

impl Eyes for Still {
    fn look(&self, _: &CardAgent) -> Result<Sighting, RuntimeError> {
        Err(RuntimeError::Failed("nothing to see".to_owned()))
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

    fn titles(&self, _: &[ThreadId]) -> HashMap<ThreadId, String> {
        HashMap::new()
    }

    fn recent(&self, _: &ThreadId) -> Vec<Recent> {
        Vec::new()
    }

    fn is_connected_to_t3(&self) -> bool {
        false
    }

    fn is_repo(&self, _: &str) -> bool {
        true
    }

    fn refresh_pulls(&self, _: &[String], _: &HashSet<String>, _: bool) -> Refreshed {
        Refreshed::default()
    }

    fn pull(&self, _: &str) -> Option<PrDetails> {
        None
    }

    fn github_pause(&self) -> Option<GhError> {
        None
    }

    fn find_pulls(&self, _: &str, _: &[String]) -> HashMap<String, Vec<PullRequestRef>> {
        HashMap::new()
    }
}

pub fn rig() -> Rig {
    let folder = tempfile::tempdir().unwrap();
    let mut place = Place::demo(folder.path()).unwrap();
    let PortsFor::Demo(fakes) = &mut place.ports else {
        panic!("the demo has fakes");
    };
    fakes.outside = Some(Arc::new(Still));
    let phase = Phase::of(place.open());
    Rig::with(app_at(place, phase), folder)
}

/// What the gate held back, oldest first.
pub fn withheld(rig: &Rig) -> Vec<Act> {
    let desk = rig.app().engine().unwrap().services().unwrap();
    let entries = desk.tools.out.entries();
    entries.into_iter().map(|entry| entry.act).collect()
}
