//! The Link Canvas sheet in each of its states, for a board of the demo.

use clawban_engine::command::CanvasCommand;
use rune::TextEdit;

use super::State;
use crate::screens::Scene;
use crate::shell::route::{About, Route, Sheet};
use crate::shell::state::AppState;

pub const ALL: &[Scene] = &[
    ("board/link/empty", |app| fill(app, "")),
    ("board/link/ready", |app| {
        fill(app, "https://studio.vitalize.build/c/trail-status");
    }),
    ("board/link/wrong", |app| fill(app, "not a canvas")),
    ("board/link/linked", |app| {
        if let (Some(board), Some(engine)) = (app.selected, app.engine()) {
            let _ = engine.apply(CanvasCommand::Link {
                board,
                canvas: "trail-status".into(),
                title: Some("Trail status".to_owned()),
            });
        }
        fill(app, "");
    }),
];

fn fill(app: &mut AppState, link: &str) {
    app.sheet = app.selected.map(|board| Sheet {
        route: Route::LinkCanvas,
        about: About::Board(board),
    });
    app.screens.insert(State {
        link: TextEdit::new(link),
        title: TextEdit::default(),
    });
}
