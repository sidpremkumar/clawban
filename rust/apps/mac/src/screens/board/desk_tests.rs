//! The board on the engine's own services, with nothing real behind them and nothing sent.

use std::sync::Arc;

use clawban_domain::agent_runtime::{RuntimeError, RuntimeKind};
use clawban_domain::board::workspace::RexWorkspace;
use clawban_domain::card::Card;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::ids::CardId;
use clawban_domain::pr::PrDetails;
use clawban_engine::command::{BoardCommand, BoardField};
use clawban_engine::monitor::Reach;
use clawban_engine::notify::OnShow;
use clawban_engine::ports::fakes::Quiet;
use clawban_engine::ports::{Openable, Outside};
use clawban_integrations::github::GhError;
use clawban_kit::ui::DryRunNotice;

use super::menus::Pick;
use crate::ports::runtimes::REX_APP;
use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::shell::state::{AppState, Phase};
use crate::startup::{Place, PortsFor};
use crate::testing::{Rig, app_at};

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
    let mut rig = trailhead_on(Quiet {
        silence: RuntimeError::Unavailable(RuntimeKind::T3),
        ..Quiet::default()
    });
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
        let mut rig = trailhead_on(Quiet {
            github_pause: Some(why),
            ..Quiet::default()
        });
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
    let outside = Quiet::default();
    let monitors = outside.github();
    let rig = trailhead_on(outside);
    assert!(Arc::ptr_eq(&rig.app().github_client(), &monitors));
}

#[test]
fn a_pasted_pull_request_names_its_card_once_github_answers() {
    let url = "https://github.com/demo/trailhead/pull/42";
    let title_after = |pulls| {
        let mut rig = trailhead_on(Quiet {
            pulls,
            ..Quiet::default()
        });
        let view = rig.app().view().unwrap();
        let column = rig.app().board(&view).unwrap().columns[0].id;
        rig.update(move |app, tx| app.add_card(column, url, tx));
        let card = card_that(rig.app(), |card| card.notes == url);
        let view = rig.app().view().unwrap();
        view.card(card).unwrap().title.clone()
    };
    let known = vec![PrDetails::open(42, url, "Offline maps")];
    assert_eq!(title_after(known), "#42 demo/trailhead Offline maps");
    assert_eq!(title_after(Vec::new()), "#42 demo/trailhead");
}

#[test]
fn a_pull_request_pasted_in_the_menu_bar_names_its_card_too() {
    let url = "https://github.com/demo/trailhead/pull/42";
    let mut rig = trailhead_on(Quiet {
        pulls: vec![PrDetails::open(42, url, "Offline maps")],
        ..Quiet::default()
    });
    rig.update(move |app, tx| {
        app.quick_add.type_title(url);
        app.quick_add(tx);
    });
    let view = rig.app().view().unwrap();
    let mut added = view.cards_on(rig.board("Chores"));
    let added = added.find(|card| card.notes == url).unwrap();
    assert_eq!(added.title, "#42 demo/trailhead Offline maps");
}

#[test]
fn a_rex_that_is_not_running_can_be_started_from_the_banner() {
    for (why, button) in [
        ("Rex isn't running: the daemon is gone", Some("Start Rex")),
        (
            "Turn on Remote Control in Rex",
            Some("Enable Remote Control"),
        ),
        ("Unknown pane", None),
    ] {
        let mut rig = trailhead();
        let board = rig.app().selected.unwrap();
        rig.update(move |app, tx| {
            let rex = RexWorkspace::new("/demo/trailhead");
            app.apply(BoardCommand::Edit(board, BoardField::Rex(Some(rex))), tx);
            app.agents_mut().unwrap().health.rex = Reach::Silent(why.into());
        });
        assert!(rig.says(&format!("Rex: {why}")));
        assert_eq!(rig.rt.find("open-rex").is_some(), button.is_some(), "{why}");
        if let Some(button) = button {
            assert!(rig.says(button));
            rig.click("open-rex");
            let opened = rig.fakes().opener.opened();
            assert!(
                matches!(&opened[..], [Openable::App { bundle_id, .. }] if bundle_id == REX_APP)
            );
        }
    }
}
