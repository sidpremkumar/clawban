//! The board's place in the window's toolbar, and its menus.

use clawban_domain::card::agent::RequestKind;
use clawban_domain::ids::ColumnId;
use clawban_domain::pr::list::PrFilter;
use clawban_engine::command::CanvasCommand;
use clawban_engine::ports::Openable;
use clawban_integrations::t3::requests::{Form, PendingRequest};
use clawban_integrations::t3::transcript::RunState;
use clawban_kit::board::{BoardEvent, ColumnPress, NextPress};
use clawban_kit::ui::DryRunNotice;

use super::events;
use super::menus::{self, Menu, Pick};
use super::state::Popover;
use crate::screens::bridge::tests::settle;
use crate::screens::settings::testing::rig_at;
use crate::shell::command::Command;
use crate::shell::route::{About, ImportSource, Route};
use crate::shell::state::AppState;
use crate::testing::Rig;

const TOOLS: [&str; 5] = [
    "board-options",
    "board-prs",
    "board-new",
    "board-captain",
    "board-filter",
];

fn trailhead() -> Rig {
    let mut rig = Rig::new();
    let board = rig.board("Trailhead");
    rig.run(Command::OpenBoard(board));
    rig
}

fn first_column(app: &AppState) -> ColumnId {
    let view = app.view().unwrap();
    app.board(&view).unwrap().columns[0].id
}

fn titles(menu: &Menu) -> String {
    format!("{:?}", menu.menu)
}

fn is_in_the_toolbar(rig: &Rig, key: &str) -> bool {
    let elements = rig.rt.elements();
    let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
    found.is_some_and(|e| e.path.split('/').any(|part| part == "toolbar"))
}

#[test]
fn the_boards_tools_are_in_the_windows_toolbar_while_the_board_is_on_show() {
    let mut rig = trailhead();
    for tool in TOOLS {
        assert!(is_in_the_toolbar(&rig, tool), "{tool}");
    }
    let x = |key: &str| rig.rt.find(key).unwrap().0;
    let order = TOOLS.map(x);
    assert!(order.is_sorted(), "{order:?}");
    assert!(x("board-captain") < x("shipping-yard") && x("shipping-yard") < x("board-filter"));

    rig.run(Command::ToggleBridge);
    for tool in TOOLS {
        assert!(!is_in_the_toolbar(&rig, tool), "{tool} is the board's");
    }
    assert!(is_in_the_toolbar(&rig, "find-agent"));
}

#[test]
fn the_tools_fit_the_smallest_window() {
    let mut rig = trailhead();
    for sidebar in [true, false] {
        rig.update(move |app, _| app.sidebar_shown = sidebar);
        rig.rt.set_viewport((900.0, 560.0), 1.0);
        rig.frames();
        let elements = rig.rt.elements();
        let inside = |e: &&rune::ElementInfo| e.path.split('/').any(|part| part == "toolbar");
        for each in elements.iter().filter(inside).filter(|e| e.focusable) {
            let [x, _, width, _] = each.rect;
            assert!(x + width <= 900.0, "{:?} ends at {}", each.key, x + width);
        }
    }
}

#[test]
fn what_a_columns_plus_makes_goes_into_that_column() {
    let mut rig = trailhead();
    let column = first_column(rig.app());
    let board = rig.app().selected.unwrap();
    let picks = menus::add_menu(rig.app(), column).picks;
    let t3 = Pick::Import(ImportSource::T3, Some(column));
    let linear = Pick::Import(ImportSource::Linear, Some(column));
    let all = [
        Pick::NewSession(column),
        t3.clone(),
        Pick::NewCard(column),
        linear.clone(),
    ];
    assert_eq!(picks, all);

    rig.update(move |app, tx| app.pick(None, Pick::NewSession(column), tx));
    let sheet = rig.app().sheet.clone().unwrap();
    assert_eq!(sheet.route, Route::QuickTask);
    assert_eq!(sheet.about, About::NewSession { board, column });
    rig.click("close-sheet");
    for (pick, source) in [(t3, ImportSource::T3), (linear, ImportSource::Linear)] {
        rig.update(move |app, tx| app.pick(None, pick, tx));
        let about = rig.app().sheet.clone().unwrap().about;
        let column = Some(column);
        assert_eq!(
            about,
            About::Import {
                source,
                board: Some(board),
                column,
            }
        );
        rig.click("close-sheet");
    }
    // The import button in the header.
    let press = BoardEvent::Column {
        column: column.to_string().into(),
        press: ColumnPress::Import,
    };
    rig.update(move |app, tx| events::happened(app, &press, tx));
    let (source, column) = (ImportSource::Linear, Some(column));
    let about = rig.app().sheet.clone().unwrap().about;
    assert_eq!(
        about,
        About::Import {
            source,
            board: Some(board),
            column,
        }
    );
}

#[test]
fn a_synced_board_is_synced_by_hand_and_a_dry_run_sends_nothing() {
    let sync = Pick::Run(Command::SyncLinear);
    let picks = |rig: &Rig| menus::board(rig.app()).unwrap().picks;
    assert!(!picks(&trailhead()).contains(&sync));
    let mut rig = rig_at("board/loading");
    assert!(picks(&rig).contains(&sync));
    rig.run(Command::SyncLinear);
    assert!(rig.says(DryRunNotice::TITLE));
}

#[test]
fn the_captain_needs_the_user_while_its_request_waits_whatever_its_run_says() {
    let mut rig = trailhead();
    let view = rig.app().view().unwrap();
    let captain = rig.app().board(&view).unwrap().captain.clone();
    let thread = captain.unwrap().thread.thread_id;
    let needs_user = |rig: &Rig| {
        let spoken = rig.rt.accessibility_json().to_string();
        spoken.contains("Captain, needs you")
    };
    for (request, needs) in [(false, false), (true, true)] {
        let thread = thread.clone();
        rig.update(move |app, _| {
            let facts = &mut app.chats_mut().chat(&thread).facts;
            facts.run = RunState::Running;
            facts.request = request.then(|| PendingRequest {
                id: "ask".into(),
                kind: RequestKind::Question,
                title: "Undo or ask first?".to_owned(),
                form: Form::InT3,
            });
        });
        assert_eq!(needs_user(&rig), needs);
    }
}

#[test]
fn a_linked_canvas_opens_in_the_browser_from_the_bar() {
    let mut rig = trailhead();
    let board = rig.app().selected.unwrap();
    rig.update(move |app, tx| {
        let (canvas, title) = ("trail-status".into(), Some("Trail status".to_owned()));
        app.apply(
            CanvasCommand::Link {
                board,
                canvas,
                title,
            },
            tx,
        );
    });
    rig.update(|app, tx| events::next_pressed(app, NextPress::Canvas(0), tx));
    let url = "https://studio.vitalize.build/c/trail-status".to_owned();
    assert_eq!(rig.fakes().opener.opened(), [Openable::Url(url)]);
    let menu = menus::board(rig.app()).unwrap();
    for words in ["Trail status", "Link Canvas…", "Copy Link", "Unlink"] {
        assert!(titles(&menu).contains(words), "{words}");
    }
}

/// An open one keeps clicks from the canvases, so none may outlive what it is about.
#[test]
fn a_popover_is_closed_with_its_board_and_with_what_it_is_about() {
    let mut rig = Rig::new();
    let board = rig.board("Trailhead");
    rig.run(Command::OpenBoard(board));
    settle(&mut rig);
    let open = |rig: &mut Rig, popover| {
        rig.update(|app, _| app.board_screen_mut().unwrap().popover = Some(popover));
        settle(rig);
    };
    let shown = |rig: &Rig| rig.app().board_screen().unwrap().popover;
    let pulls = Popover::Pulls(PrFilter::Open);
    for away in [Command::ToggleShippingYard, Command::ToggleBridge] {
        open(&mut rig, pulls);
        assert_eq!(shown(&rig), Some(pulls));
        rig.run(away.clone());
        settle(&mut rig);
        assert_eq!(shown(&rig), None, "{away:?}");
        rig.run(away);
        settle(&mut rig);
    }
    // Its column was deleted meanwhile.
    open(&mut rig, Popover::Color(ColumnId::from_bytes([1; 16])));
    assert_eq!(shown(&rig), None);
    // No card waits here, so there is no list of the others.
    let chores = rig.board("Chores");
    rig.run(Command::OpenBoard(chores));
    open(&mut rig, Popover::More);
    assert_eq!(shown(&rig), None);
}
