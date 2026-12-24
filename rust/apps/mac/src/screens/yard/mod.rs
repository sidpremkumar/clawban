//! The Shipping Yard: the captain takes the window. What waits on the user, the board's chat, every open mission and
//! the agents at work on the left; on the right the chat picked there, with the board's canvas beside the board's chat.
//!
//! What is on show is the board's captain panel, as it is remembered. The chats and the canvases are the screens that
//! show them docked, standing here with more room.

mod act;
mod chat;
#[cfg(test)]
mod goldens;
mod list;
mod listing;
#[cfg(test)]
mod listing_tests;
mod scenes;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use clawban_domain::board::Board;
use clawban_domain::yard::{self, Section};
use clawban_store::settings::ui_state::CaptainPanel;
use rune::{Cx, El, Key, KeyEvent, el, row};

use super::Screen;
pub use list::toolbar_button;

use crate::shell::route::Route;
use crate::shell::state::AppState;

const ROOT: &str = "yard-screen";
const LIST_WIDTH: f32 = 240.0;

/// The sections whose fold the user changed.
#[derive(Default)]
pub struct Yard {
    toggled: HashSet<Section>,
    lists: listing::Lists,
}

pub const SCREEN: Screen = Screen {
    init: |states| states.insert(Yard::default()),
    on_command: act::take,
    // It shows a chat in every state, and the board's canvas beside one of them.
    has_modal: |app| {
        let has_canvas = chat::has_canvas(app) && (super::at(Route::Canvases).has_modal)(app);
        has_canvas || (super::at(Route::Captain).has_modal)(app)
    },
    scenes: scenes::ALL,
    ..Screen::new(Route::Yard, ("yard", yard::TITLE), view)
};

fn view(app: &AppState, cx: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    let view = app.view();
    let board = app
        .selected
        .and_then(|id| view.as_ref().and_then(|view| view.board(id)));
    let root = row()
        .key(ROOT)
        .w_full()
        .h_full()
        .fill(theme.p.canvas.color());
    let Some(board) = board else {
        return root;
    };
    let panel = panel(app, board);
    let id = board.id;
    let width = cx.layout_with(ROOT, |rect| rect[2].round());
    let room = width.unwrap_or(1000.0) - LIST_WIDTH - 1.0;
    root.on_key(move |app: &mut AppState, ev: &KeyEvent, tx| {
        // A field, a menu or a popover inside takes Escape first.
        let is_escape = ev.key == Key::Escape;
        if is_escape {
            app.close_yard(id, tx);
        }
        is_escape
    })
    .child(
        el().w(LIST_WIDTH)
            .shrink_by(0.0)
            .h_full()
            .child(list::view(app, &theme, board, &panel)),
    )
    .child(
        el().w(1.0)
            .shrink_by(0.0)
            .h_full()
            .fill(theme.p.hairline_strong.color()),
    )
    .child(
        el().grow(1.0)
            .min_w(0.0)
            .h_full()
            .fill(theme.p.column.color())
            .child(chat::view(app, cx, &theme, (board, &panel), room)),
    )
}

/// How the board's captain panel was left.
fn panel(app: &AppState, board: &Board) -> CaptainPanel {
    let ui = app.ui();
    let panel = ui.boards.captain_panels.get(&board.id);
    panel.cloned().unwrap_or_default()
}
