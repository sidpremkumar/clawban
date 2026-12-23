//! "Link Canvas…": a Studio canvas as the board's status page. It shows in the bar over the columns, and the board's
//! agents can read and update it.

mod scenes;
#[cfg(test)]
mod tests;

use clawban_domain::board::Board;
use clawban_domain::board::canvas::LinkedCanvas;
use clawban_domain::ids::{BoardId, CanvasId};
use clawban_engine::command::CanvasCommand;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::{Button, Field, SheetChrome, icons, mono_badge};
use rune::{Cx, El, TextEdit, Tx, col, el, row};

use crate::screens::Screen;
use crate::screens::settings::form;
use crate::shell::route::{About, Route, Sheet};
use crate::shell::state::AppState;

pub const SCREEN: Screen = Screen {
    scenes: scenes::ALL,
    size: (500.0, 340.0),
    has_draft: |app| {
        app.screens.get::<State>().is_some_and(|state| {
            let typed = [&state.link, &state.title];
            typed.iter().any(|field| !field.text.trim().is_empty())
        })
    },
    ..Screen::new(Route::LinkCanvas, ("board/link", "Link Canvas"), view)
};

const LINK: &str = "canvas-link";

/// What is typed while the sheet is up.
#[derive(Default)]
struct State {
    link: TextEdit,
    title: TextEdit,
}

impl State {
    fn canvas(&self) -> Option<CanvasId> {
        LinkedCanvas::parse_id(&self.link.text)
    }
}

fn state(app: &mut AppState) -> &mut State {
    form::kept(app)
}

/// The board the sheet was opened for.
fn about(app: &AppState) -> Option<BoardId> {
    match app.sheet.as_ref()?.about {
        About::Board(board) => Some(board),
        _ => None,
    }
}

/// Opens the sheet for `board` with these in its fields: a canvas that is linked gets another title this way.
pub fn open(app: &mut AppState, board: BoardId, link: &str, title: &str) {
    *state(app) = State {
        link: TextEdit::new(link),
        title: TextEdit::new(title),
    };
    app.sheet = Some(Sheet {
        route: Route::LinkCanvas,
        about: About::Board(board),
    });
}

fn link(app: &mut AppState, tx: &mut Tx) {
    let state = state(app);
    let title = Some(state.title.text.to_string());
    let (Some(canvas), Some(board)) = (state.canvas(), about(app)) else {
        return;
    };
    let command = CanvasCommand::Link {
        board,
        canvas,
        title,
    };
    if app.apply(command, tx).is_some() {
        app.sheet = None;
    }
}

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    let nothing = State::default();
    let state = app.screens.get::<State>().unwrap_or(&nothing);
    let view = app.view();
    let board = about(app).and_then(|id| view.as_ref()?.board(id));
    let is_wrong = !state.link.text.trim().is_empty() && state.canvas().is_none();
    let address = Field::new("Canvas link", &state.link)
        .placeholder("https://studio.vitalize.build/c/…")
        .key(LINK)
        .role(TypeRole::Mono)
        .invalid(is_wrong)
        .autofocus()
        .on_edit(|app: &mut AppState| &mut self::state(app).link)
        .on_submit(link)
        .build(&theme);
    let title = Field::new("Title", &state.title)
        .placeholder("Title (optional)")
        .key("canvas-title")
        .on_edit(|app: &mut AppState| &mut self::state(app).title)
        .on_submit(link)
        .build(&theme);
    let wrong = is_wrong.then(|| {
        let words = "That isn't a Studio canvas link or id.";
        form::said(&theme, words, theme.p.red_text).role("status")
    });
    let linked = board.filter(|board| !board.linked_canvases.is_empty());
    let linked = linked.map(|board| linked_already(&theme, board));
    let primary = Button::primary("Link")
        .key("link-canvas")
        .disabled(state.canvas().is_none())
        .on_press(link);
    let close = Button::secondary("Close")
        .key("close-sheet")
        .on_press(|app: &mut AppState, _| app.sheet = None);
    let rows = [address, title].into_iter().chain(wrong).chain(linked);
    let chrome = SheetChrome::new("Link Canvas", primary)
        .icon(&icons::STACK)
        .subtitle(
            "Paste a Vitalize canvas to use as this board's status page. It shows in the bar above the columns, and \
             the board's agents can read and update it.",
        )
        .cancel(close);
    col()
        .key("link-canvas-sheet")
        .w_full()
        .h_full()
        .child(chrome.build(&theme, form::page("canvas-page", rows)))
        .on_unmount(|app: &mut AppState, _: &mut Tx| *self::state(app) = State::default())
}

fn linked_already(theme: &Theme, board: &Board) -> El {
    let of = board.id;
    let rows = board.linked_canvases.iter().map(|canvas| {
        let id = canvas.id.clone();
        let unlink = Button::icon(&icons::MINUS, format!("Unlink {}", canvas.title))
            .key(format!("unlink-{id}"))
            .help("Unlink")
            .on_press(move |app: &mut AppState, tx| {
                let canvas = id.clone();
                app.apply(CanvasCommand::Unlink { board: of, canvas }, tx);
            });
        let title = theme.text(&canvas.title, TypeRole::Body, theme.p.text);
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(title.truncate())
            .child(mono_badge(theme, canvas.id.to_string(), None))
            .child(el().grow(1.0))
            .child(unlink.build(theme))
    });
    form::card(theme, "Linked", None, rows)
}
