//! What touches files or another app's database when the user asks for something: it is done off the UI thread, and the
//! window shows what came of it.

use std::cell::Cell;
use std::path::Path;
use std::sync::{Arc, Mutex};

use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::ids::BoardId;
use clawban_engine::command::{
    BoardCommand, CanvasCommand, CanvasDraft, CardCommand, CommandError, SettingsCommand,
};
use clawban_engine::ports::Openable;
use clawban_engine::ports::fakes::FakeClock;
use clawban_engine::services::PANICKED;
use clawban_store::settings::LinearTarget;
use rune::Tx;

use super::command::Command;
use super::dialogs::Dialog;
use super::route::Route;
use super::state::{AppState, Phase};
use crate::startup::Place;
use crate::testing::{Rig, app_at, on_a_pool};

const TICKET: &str = "https://linear.app/acme/issue/TRL-7/a-title";

thread_local! {
    static LOOKUPS: Cell<usize> = const { Cell::new(0) };
}

fn lookups() -> usize {
    LOOKUPS.get()
}

/// The demo's boards with tickets kept in `target`, and Donzo's answer to every ticket.
fn with_links_in(target: LinearTarget, donzo: fn(&str) -> Option<String>) -> Rig {
    let mut rig = Rig::new();
    rig.update(|app, tx| {
        let mut links = app.settings().links.clone();
        links.linear = Some(target);
        app.apply(SettingsCommand::Links(Box::new(links)), tx)
            .unwrap();
        app.outside.donzo_task = donzo;
    });
    LOOKUPS.set(0);
    rig
}

fn found(ticket: &str) -> Option<String> {
    LOOKUPS.set(lookups() + 1);
    Some(format!("tsk:{ticket}"))
}

/// As when its database is missing or locked.
fn no_answer(_: &str) -> Option<String> {
    LOOKUPS.set(lookups() + 1);
    None
}

#[test]
fn donzo_is_asked_about_a_ticket_in_the_background() {
    for (donzo, to) in [
        (
            found as fn(&str) -> Option<String>,
            "donzo://task/tsk:TRL-7",
        ),
        (no_answer, "linear://linear.app/acme/issue/TRL-7/a-title"),
    ] {
        let mut rig = with_links_in(LinearTarget::Donzo, donzo);
        let held = rig.hold_back();
        rig.update(|app, tx| app.open_in_linear(None, TICKET, tx));
        assert_eq!((lookups(), rig.fakes().opener.opened()), (0, vec![]));

        assert_eq!(held.catch_up(), 1);
        rig.frames();
        assert_eq!(lookups(), 1);
        assert_eq!(rig.fakes().opener.opened(), [Openable::Url(to.to_owned())]);
    }
}

#[test]
fn a_ticket_that_opens_elsewhere_is_not_looked_up_in_donzo() {
    for target in [LinearTarget::LinearApp, LinearTarget::Browser] {
        let mut rig = with_links_in(target, found);
        let held = rig.hold_back();
        rig.update(|app, tx| app.open_in_linear(None, TICKET, tx));
        assert_eq!(rig.fakes().opener.opened().len(), 1, "{target:?}");
        assert_eq!((held.catch_up(), lookups()), (0, 0), "{target:?}");
    }
}

/// Gives a board a canvas and a picture for an icon. Says how many files that made.
fn dress(rig: &mut Rig, board: BoardId) {
    // The first bytes of a PNG.
    let image = b"\x89PNG\r\n\x1a\n".to_vec();
    let canvas = Box::new(CanvasDraft {
        id: Some("trip-plan".to_owned()),
        html: "<p>A plan</p>".to_owned(),
        ..CanvasDraft::default()
    });
    rig.update(|app, tx| {
        app.apply(BoardCommand::SetIconImage { board, image }, tx)
            .unwrap();
        app.apply(CanvasCommand::Publish { board, canvas }, tx)
            .unwrap();
    });
}

/// How many files there are in a folder of the data folder.
fn files_in(rig: &Rig, folder: &str) -> usize {
    let folder = rig.app().place.root.path().join(folder);
    std::fs::read_dir(folder).map_or(0, Iterator::count)
}

#[test]
fn a_deleted_boards_canvas_and_icon_are_removed_in_the_background() {
    let mut rig = Rig::new();
    let board = rig.board("Chores");
    let before = (files_in(&rig, "canvases"), files_in(&rig, "icons"));
    dress(&mut rig, board);
    let dressed = (before.0 + 1, before.1 + 1);
    let now = |rig: &Rig| (files_in(rig, "canvases"), files_in(rig, "icons"));
    assert_eq!(now(&rig), dressed);

    let held = rig.hold_back();
    rig.update(|app, _| app.dialog = Some(Dialog::DeleteBoard(board)));
    rig.click("dialog-confirm");
    assert!(rig.app().dialog.is_none());
    assert_eq!(now(&rig), dressed);

    assert_eq!(held.catch_up(), 1);
    rig.frames();
    assert_eq!(now(&rig), before);
    assert!(rig.app().view().unwrap().board(board).is_none());
    assert_eq!(rig.app().selected, Some(rig.board("Trailhead")));
}

#[test]
fn a_deleted_canvas_is_removed_in_the_background() {
    let mut rig = Rig::new();
    let board = rig.board("Chores");
    dress(&mut rig, board);
    let there = files_in(&rig, "canvases");
    let canvases = |rig: &Rig| {
        rig.app()
            .view()
            .unwrap()
            .board(board)
            .unwrap()
            .canvases
            .len()
    };
    assert_eq!(canvases(&rig), 1);

    let held = rig.hold_back();
    let canvas = clawban_domain::ids::CanvasId::new("trip-plan");
    rig.update(|app, tx| {
        app.canvases_mut().deleting = Some((board, canvas));
        app.delete_canvas(tx);
    });
    assert_eq!(files_in(&rig, "canvases"), there);

    assert_eq!(held.catch_up(), 1);
    rig.frames();
    assert_eq!(files_in(&rig, "canvases"), there - 1);
    assert_eq!(canvases(&rig), 0);
}

#[test]
fn a_change_that_is_refused_in_the_background_is_said() {
    let mut rig = Rig::new();
    let board = rig.board("Chores");
    let held = rig.hold_back();
    rig.update(|app, tx| {
        app.apply_in_background(BoardCommand::Delete(board), tx);
        app.apply_in_background(BoardCommand::Delete(board), tx);
    });
    assert_eq!(rig.app().toasts.ids().len(), 0);
    assert_eq!(held.catch_up(), 2);
    rig.frames();
    assert_eq!(rig.app().toasts.ids().len(), 1);
}

#[test]
fn an_agent_whose_opening_panics_can_be_opened_again() {
    let mut rig = Rig::new();
    let held = rig.hold_back();
    let view = rig.app().view().unwrap();
    let card = view.all_cards().iter().next().unwrap().id;
    let agent = CardAgent {
        link: Some("https://app.t3.codes/threads/e/t".to_owned()),
        ..CardAgent::new("t3-1", AgentStatus::Running, clawban_engine::demo::NOW)
    };
    rig.update(|app, tx| {
        let set = CardCommand::SetAgent(card, Some(Box::new(agent)));
        app.apply(set, tx).unwrap();
    });
    let opener = Arc::clone(&rig.fakes().opener);
    opener.bug.plant("open");
    for opened in [0, 1] {
        rig.update(|app, tx| app.run(Command::OpenAgentApp(card), tx));
        on_a_pool(|| assert_eq!(held.catch_up(), 1));
        rig.frames();
        assert!(rig.app().opening.is_empty());
        assert_eq!(opener.opened().len(), opened);
    }
}

#[test]
fn a_change_that_panics_is_said_to_have_failed() {
    let mut rig = Rig::new();
    let held = rig.hold_back();
    let said = Arc::new(Mutex::new(None));
    let says = Arc::clone(&said);
    rig.update(|app, tx| {
        let work = || -> Result<(), CommandError> { panic!("a bug") };
        let done = move |_: &mut AppState, made: Result<(), CommandError>, _: &mut Tx| {
            *says.lock().unwrap() = Some(made);
        };
        app.in_background(work, done, tx);
    });
    on_a_pool(|| assert_eq!(held.catch_up(), 1));
    rig.frames();
    let made = said.lock().unwrap().take();
    assert!(matches!(made, Some(Err(CommandError::Broke))));
}

#[test]
#[should_panic(expected = "apply_in_background")]
fn a_running_app_refuses_to_touch_files_on_the_ui_thread() {
    let mut rig = Rig::new();
    let board = rig.board("Chores");
    let _held = rig.hold_back();
    rig.update(|app, tx| drop(app.apply(BoardCommand::Delete(board), tx)));
}

fn entries(folder: &Path) -> Vec<std::ffi::OsString> {
    let entries = std::fs::read_dir(folder).unwrap();
    entries.map(|entry| entry.unwrap().file_name()).collect()
}

#[test]
fn a_start_without_an_import_opens_the_store_in_the_background() {
    for (command, route) in [
        (Command::NewBoard, Some(Route::BoardSettings)),
        (Command::ImportLinearIssue, Some(Route::Import)),
        (Command::NewSection, None),
    ] {
        let home = tempfile::tempdir().unwrap();
        let place = Place::real(None, &home.path().canonicalize().unwrap(), false).unwrap();
        let root = place.root.path().to_owned();
        let phase = Phase::of(place.open());
        let mut rig = Rig::with(app_at(place, phase), tempfile::tempdir().unwrap());
        let held = rig.hold_back();
        let before = entries(&root);
        // A second press while it opens changes nothing.
        rig.run(command.clone());
        rig.run(command);
        assert!(rig.rt.find("first-launch").is_some());
        assert!(rig.app().engine().is_none() && rig.app().sheet.is_none());
        assert_eq!(entries(&root), before);

        assert_eq!(held.catch_up(), 1);
        // The app goes on without threads of its own, as in the other tests.
        rig.rt.state.handle = None;
        rig.frames();
        assert!(rig.app().view().unwrap().boards().is_empty());
        assert_eq!(rig.app().sheet.as_ref().map(|s| s.route), route);
        let asks_name = matches!(rig.app().dialog, Some(Dialog::Section(None)));
        assert_eq!(asks_name, route.is_none());
    }
}

#[test]
fn a_start_that_panics_says_so_and_can_be_tried_again() {
    let home = tempfile::tempdir().unwrap();
    let mut place = Place::real(None, &home.path().canonicalize().unwrap(), false).unwrap();
    let clock = Arc::new(FakeClock::at(clawban_engine::demo::NOW));
    place.clock = clock.clone();
    let phase = Phase::of(place.open());
    let mut rig = Rig::with(app_at(place, phase), tempfile::tempdir().unwrap());
    let held = rig.hold_back();
    rig.run(Command::NewBoard);
    clock.bug.plant("now");
    on_a_pool(|| assert_eq!(held.catch_up(), 1));
    rig.frames();
    assert!(rig.says(PANICKED));

    rig.click("try-again");
    assert_eq!(held.catch_up(), 1);
    rig.rt.state.handle = None;
    rig.frames();
    assert!(rig.rt.find("first-launch").is_some());
}
