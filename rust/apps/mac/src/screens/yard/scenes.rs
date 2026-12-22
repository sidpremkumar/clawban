//! States of the yard worth a picture. The demo's boards have no captain, so each seats one first.

use clawban_domain::board::Board;
use clawban_domain::coordinator::Captain;
use clawban_domain::ids::BoardId;
use clawban_domain::mission::mates::MateStart;
use clawban_engine::command::{
    CanvasCommand, Command, CoordinatorCommand, MissionCommand, PanelEdit, UiCommand,
};

use crate::screens::Scene;
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const ALL: &[Scene] = &[
    ("yard/board", |app| {
        open(app, "Trailhead");
    }),
    ("yard/no-canvas", |app| {
        if let Some(board) = open(app, "Trailhead") {
            let canvases = found(app, board, |board| board.canvases.clone());
            for canvas in canvases.unwrap_or_default() {
                let canvas = canvas.id;
                apply(app, CanvasCommand::Delete { board, canvas });
            }
        }
    }),
    ("yard/mission", |app| {
        let Some(board) = open(app, "Trailhead") else {
            return;
        };
        let first = app
            .view()
            .and_then(|view| Some(view.missions_on(board).first()?.id));
        let mate = MateStart::NotTried;
        apply(
            app,
            MissionCommand::Switch {
                board,
                mission: first,
                mate,
            },
        );
    }),
    ("yard/crew", |app| {
        if let Some(board) = open(app, "Trailhead") {
            let edit = PanelEdit::ShowCrew(true);
            apply(app, UiCommand::Panel { board, edit });
        }
    }),
    ("yard/empty", |app| {
        open(app, "Chores");
    }),
];

fn found<T>(app: &AppState, board: BoardId, get: fn(&Board) -> T) -> Option<T> {
    Some(get(app.view()?.board(board)?))
}

fn apply(app: &AppState, command: impl Into<Command>) {
    if let Some(engine) = app.engine() {
        let _ = engine.apply(command);
    }
}

/// Seats a captain on the board called `name` and opens its yard.
pub fn open(app: &mut AppState, name: &str) -> Option<BoardId> {
    let view = app.view()?;
    let board = view.boards().into_iter().find(|b| b.name == name)?.id;
    let captain = Box::new(Captain::new("demo-captain", app.now()));
    apply(app, CoordinatorCommand::SetCaptain(board, Some(captain)));
    app.show_route(Route::Board);
    app.selected = Some(board);
    let edit = PanelEdit::ShippingYard(true);
    apply(app, UiCommand::Panel { board, edit });
    Some(board)
}
