//! The board on the engine's own services, with nothing real behind them and nothing sent.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use clawban_domain::agent_runtime::{RuntimeError, RuntimeKind};
use clawban_domain::card::Card;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{CardId, ThreadId};
use clawban_domain::inbox::review::LatestRun;
use clawban_domain::pr::{PrDetails, PullRequestRef};
use clawban_domain::time::SystemClock;
use clawban_engine::command::Visit;
use clawban_engine::engine::Engine;
use clawban_engine::monitor::agent::Sighting;
use clawban_engine::monitor::eyes::{Eyes, Recent};
use clawban_engine::notify::OnShow;
use clawban_engine::outbound::Hands;
use clawban_engine::outbound::live::ShippedApp;
use clawban_engine::ports::Outside;
use clawban_engine::ports::fakes::Quiet;
use clawban_integrations::github::cache::Refreshed;
use clawban_integrations::github::{Client, GhError};
use clawban_integrations::poller::CancelToken;
use clawban_integrations::process::{FakeRunner, ProcessError, Tool};
use clawban_integrations::rex::audit::AuditLog;
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::rex::telemetry::RexEvent;
use clawban_integrations::t3::db::messages::UserMessage;
use clawban_integrations::t3::db::runs::RunSignature;
use clawban_kit::ui::DryRunNotice;

use super::menus::Pick;
use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::shell::state::{AppState, Phase};
use crate::startup::{Place, PortsFor};
use crate::testing::{Rig, app_at};

/// For what [`Quiet`] can't say: T3 doesn't answer, GitHub is silent for a reason, and there is one client for GitHub.
#[derive(Clone)]
pub struct Nowhere {
    /// Why GitHub says nothing.
    pause: Option<GhError>,
    github: Arc<Client>,
}

impl Nowhere {
    pub fn new(pause: Option<GhError>) -> Self {
        let no_gh = FakeRunner::always(Err(ProcessError::NotInstalled(Tool::Gh)));
        let github = Arc::new(Client::new(Arc::new(no_gh), Arc::new(SystemClock)));
        Self { pause, github }
    }
}

impl Eyes for Nowhere {
    fn look(&self, _: &CardAgent) -> Result<Sighting, RuntimeError> {
        Err(RuntimeError::Unavailable(RuntimeKind::T3))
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
        true
    }

    fn is_repo(&self, _: &str) -> bool {
        true
    }

    fn refresh_pulls(&self, _: &[String], _: &HashSet<String>, _: bool) -> Refreshed {
        Refreshed::default()
    }

    fn github_pause(&self) -> Option<GhError> {
        self.pause.clone()
    }

    fn pull(&self, url: &str) -> Option<PrDetails> {
        let number = url.rsplit('/').next()?.parse().ok()?;
        Some(PrDetails::open(number, url, format!("Title of {number}")))
    }

    fn find_pulls(&self, _: &str, _: &[String]) -> HashMap<String, Vec<PullRequestRef>> {
        HashMap::new()
    }
}

impl Outside for Nowhere {
    fn eyes(&self, _: &Engine) -> Arc<dyn Eyes> {
        Arc::new(self.clone())
    }

    fn hands(&self, _: &Engine) -> Arc<dyn Hands> {
        unreachable!("nobody may act without --live")
    }

    fn shipped(&self) -> Arc<dyn ShippedApp> {
        unreachable!("only asked for --live")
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

    fn github(&self) -> Arc<Client> {
        self.github.clone()
    }
}

fn trailhead() -> Rig {
    trailhead_on(Quiet::default())
}

fn trailhead_on(outside: impl Outside + 'static) -> Rig {
    let folder = tempfile::tempdir().unwrap();
    let mut place = Place::demo(folder.path()).unwrap();
    if let PortsFor::Demo(fakes) = &mut place.ports {
        fakes.outside = Some(Arc::new(outside));
    }
    let phase = Phase::of(place.open());
    let mut rig = Rig::with(app_at(place, phase), folder);
    let board = rig.board("Trailhead");
    rig.run(Command::OpenBoard(board));
    rig
}

fn card_that(app: &AppState, fits: impl Fn(&Card) -> bool) -> CardId {
    let (view, board) = (app.view().unwrap(), app.selected.unwrap());
    view.cards_on(board).find(|c| fits(c)).unwrap().id
}

#[test]
fn an_agent_starts_through_the_monitor_which_refuses_a_second_one() {
    let mut rig = trailhead();
    let idle = card_that(rig.app(), |c| c.agent.is_none());
    rig.update(move |app, tx| app.pick(Some(idle), Pick::Start, tx));
    assert!(rig.says(DryRunNotice::TITLE));
    assert!(rig.app().agents().unwrap().starting.is_empty());

    let mut rig = trailhead();
    let works = |c: &Card| c.agent.as_ref().is_some_and(CardAgent::is_live);
    let busy = card_that(rig.app(), works);
    rig.update(move |app, tx| app.pick(Some(busy), Pick::Start, tx));
    assert!(rig.says("This card's agent is already running; open it in T3."));
}

#[test]
fn a_thread_is_settled_through_the_monitor() {
    let mut rig = trailhead();
    let done = card_that(rig.app(), |c| {
        c.agent.as_ref().is_some_and(|a| !a.status.is_active())
    });
    rig.update(move |app, tx| app.pick(Some(done), Pick::Settle(true), tx));
    assert!(rig.says(DryRunNotice::TITLE));
    let agent = rig.app().agent_of(done).unwrap();
    assert!(!agent.settled, "nothing was sent, so nothing changed");
}

#[test]
fn pull_requests_have_the_titles_the_monitor_read() {
    let url = "https://github.com/demo/trailhead/pull/42";
    let mut rig = trailhead_on(Quiet {
        pulls: vec![PrDetails::open(42, url, "Title of 42")],
        ..Quiet::default()
    });
    rig.update(AppState::board_changed);
    rig.click("board-prs");
    assert!(rig.says("Title of 42"));
}

#[test]
fn triage_hears_what_the_user_looks_at() {
    let mut rig = trailhead();
    let board = rig.app().selected;
    let card = card_that(rig.app(), |c| c.agent.is_none());
    let told = |rig: &Rig| rig.app().agents().unwrap().on_show;
    assert_eq!(told(&rig), OnShow::default(), "not in front yet");
    rig.update(|app, _| app.is_in_front = true);
    assert_eq!(told(&rig), OnShow { board, card: None });
    rig.run(Command::OpenCard(card));
    let card = Some(card);
    assert_eq!(told(&rig), OnShow { board, card });
    rig.run(Command::ToggleShippingYard);
    assert_eq!(rig.app().main_route(), Some(Route::Yard));
    let yard = OnShow { board, card: None };
    assert_eq!(rig.app().on_show(), yard, "its captain is at work there");
    rig.run(Command::ToggleShippingYard);
    rig.run(Command::ToggleBridge);
    assert_eq!(told(&rig), OnShow::default(), "the Bridge lies over it");
}

#[test]
fn a_runtime_that_does_not_answer_is_named_over_the_board() {
    let mut rig = trailhead_on(Nowhere::new(None));
    let board = rig.app().selected.unwrap();
    rig.update(move |app, tx| app.refresh_agents(board, tx));
    rig.run(Command::OpenBoard(board));
    let why = RuntimeError::Unavailable(RuntimeKind::T3);
    assert!(rig.says(&format!("T3 Code: {why}")));
}

#[test]
fn the_pull_requests_say_why_github_is_silent() {
    let until = "2026-03-01T13:00:00Z".parse().unwrap();
    let cases = [
        (
            GhError::NotInstalled,
            "Install the GitHub CLI (gh) to see titles, checks and reviews.",
            true,
        ),
        (
            GhError::NotLoggedIn,
            "Run `gh auth login` to see titles, checks and reviews.",
            true,
        ),
        (
            GhError::RateLimited { until },
            "GitHub rate limit low · PR updates paused until 1:00 PM",
            false,
        ),
    ];
    for (why, words, is_unusable) in cases {
        let mut rig = trailhead_on(Nowhere::new(Some(why)));
        rig.update(AppState::board_changed);
        rig.click("board-prs");
        assert!(rig.says(words), "{words}");
        let elements = rig.rt.elements();
        let refresh = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("prs-refresh"));
        assert_eq!(refresh.unwrap().disabled, is_unusable, "{words}");
    }
}

#[test]
fn the_pull_request_screens_read_github_with_the_monitors_client() {
    let outside = Nowhere::new(None);
    let monitors = outside.github.clone();
    let rig = trailhead_on(outside);
    assert!(Arc::ptr_eq(&rig.app().github_client(), &monitors));
}
