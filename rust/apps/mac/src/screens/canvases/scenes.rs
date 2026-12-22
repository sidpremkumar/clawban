//! The states of a canvas worth a picture. The demo's canvases have no pages, so the scenes publish one. Without a window
//! nothing draws a page: its place is empty in goldens.

use std::collections::BTreeMap;

use clawban_domain::board::canvas::CanvasQuery;
use clawban_domain::ids::{BoardId, CanvasId};
use clawban_engine::command::{CanvasCommand, CanvasDraft, Command, PanelEdit, UiCommand};
use clawban_store::settings::ui_state::PanelTab;

use super::state::Sheet;
use crate::screens::{Scene, captain, missions};
use crate::shell::route::Route;
use crate::shell::state::AppState;

/// The demo's canvas that all scenes show.
pub const PLAN: &str = "d66c81e739";
const PAGE: &str = include_str!("sample.html");
const LINKED: &str = "https://studio.vitalize.build/c/trailhead-roadmap";

pub const ALL: &[Scene] = &[
    ("canvases/page", |app| {
        page(app);
    }),
    ("canvases/one", |app| {
        if let Some(board) = page(app) {
            for id in ids(app, board).into_iter().filter(|id| id.as_str() != PLAN) {
                run(app, CanvasCommand::Delete { board, canvas: id });
            }
        }
    }),
    ("canvases/none", |app| {
        if let Some(board) = tab(app) {
            for canvas in ids(app, board) {
                run(app, CanvasCommand::Delete { board, canvas });
            }
        }
    }),
    ("canvases/unreadable", |app| {
        tab(app);
    }),
    ("canvases/link", |app| {
        if let Some(board) = page(app) {
            link(app, board);
            let own = app.canvases_mut();
            own.ask_to_link(board, "https://example.com/board", "");
        }
    }),
    ("canvases/delete", |app| {
        if let Some(board) = page(app) {
            let canvas = CanvasId::new(PLAN);
            app.canvases_mut().sheet = Some(Sheet::Delete { board, canvas });
        }
    }),
    ("canvases/chat", |app| {
        chat(app);
    }),
    ("canvases/yard", |app| {
        in_yard(app);
    }),
    ("canvases/workbench", |app| {
        workbench(app);
    }),
];

pub fn run(app: &AppState, command: impl Into<Command>) {
    if let Some(engine) = app.engine() {
        let done = engine.apply(command);
        debug_assert!(done.is_ok(), "{:?}", done.err());
    }
}

fn panel(app: &AppState, board: BoardId, edit: PanelEdit) {
    run(app, UiCommand::Panel { board, edit });
}

fn ids(app: &AppState, board: BoardId) -> Vec<CanvasId> {
    let view = app.view();
    let on = view.as_ref().and_then(|view| view.board(board));
    let canvases = on.into_iter().flat_map(|on| &on.canvases);
    canvases.map(|canvas| canvas.id.clone()).collect()
}

/// The Canvas tab of the board that has any.
pub fn tab(app: &mut AppState) -> Option<BoardId> {
    let view = app.view()?;
    let boards = view.boards();
    let board = boards.iter().find(|board| !board.canvases.is_empty())?.id;
    app.selected = Some(board);
    app.sheet = None;
    app.card = None;
    panel(app, board, PanelEdit::ShippingYard(false));
    panel(app, board, PanelEdit::OpenOn(PanelTab::Canvas));
    Some(board)
}

/// Publishes the sample page as a new version of `id`.
pub fn publish(app: &AppState, board: BoardId, id: &str) {
    let errors = CanvasQuery {
        datasource: "prom".to_owned(),
        expr: Some("sum(rate(export_errors_total[5m]))".to_owned()),
        sql: None,
        legend: None,
    };
    let canvas = CanvasDraft {
        id: Some(id.to_owned()),
        html: PAGE.to_owned(),
        queries: BTreeMap::from([("errors".to_owned(), errors)]),
        summary: Some("How exporting a trail works, and what is left to build".to_owned()),
        ..CanvasDraft::default()
    };
    let canvas = Box::new(canvas);
    run(app, CanvasCommand::Publish { board, canvas });
    // A picture is taken once: it must not be of the page being read.
    if let Some(engine) = app.engine() {
        let id = CanvasId::new(id);
        for _ in 0..500 {
            if !matches!(
                engine.canvas_page(board, &id),
                clawban_engine::query::Loadable::Loading
            ) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

/// The sample page in the Canvas tab.
pub fn page(app: &mut AppState) -> Option<BoardId> {
    let board = tab(app)?;
    publish(app, board, PLAN);
    panel(app, board, PanelEdit::Canvas(Some(CanvasId::new(PLAN))));
    Some(board)
}

pub fn link(app: &AppState, board: BoardId) {
    let id = clawban_domain::board::canvas::LinkedCanvas::parse_id(LINKED);
    if let Some(canvas) = id {
        let title = Some("Trailhead roadmap".to_owned());
        run(
            app,
            CanvasCommand::Link {
                board,
                canvas,
                title,
            },
        );
    }
}

/// The captain's chat with the canvas it drew, and a page it drew in the chat itself.
pub fn chat(app: &mut AppState) -> Option<BoardId> {
    let board = tab(app)?;
    publish(app, board, PLAN);
    captain::scenes::with_pages(app, &CanvasId::new(PLAN))?;
    Some(board)
}

/// The board's chat in the Shipping Yard, with the board's canvases beside it.
pub fn in_yard(app: &mut AppState) -> Option<BoardId> {
    let board = tab(app)?;
    for id in ids(app, board) {
        publish(app, board, id.as_str());
    }
    captain::scenes::with_pages(app, &CanvasId::new(PLAN))?;
    app.show_route(Route::Board);
    app.selected = Some(board);
    panel(app, board, PanelEdit::HideBoardCanvas(false));
    panel(app, board, PanelEdit::ShippingYard(true));
    Some(board)
}

/// A mission's workbench with its canvas.
pub fn workbench(app: &mut AppState) -> Option<BoardId> {
    let (board, mission) =
        missions::scenes::in_yard(app, |app| missions::scenes::open(app, Some("Offline mode")))?;
    let canvas = app
        .view()
        .and_then(|view| view.mission(mission)?.1.canvas_id.clone())?;
    publish(app, board, canvas.as_str());
    Some(board)
}
