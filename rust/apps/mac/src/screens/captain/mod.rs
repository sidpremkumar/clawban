//! The captain's panel: the chat with the captain, the minion or a card's agent, docked beside the board. The mission
//! mates' chats and the Shipping Yard show the same [`conversation`].

mod attachments;
mod chat;
mod chats;
mod composer;
pub mod conversation;
mod debug;
mod demo;
mod empty;
mod gate;
mod header;
mod link_copy;
mod links;
mod mentions;
mod menus;
mod model;
mod note;
mod on_show;
mod picker;
mod pictures;
mod recovery;
mod scenes;
mod source;
mod starts;
pub mod subject;
mod thread;
mod transcript;
mod window;

#[cfg(test)]
pub mod goldens;
#[cfg(test)]
mod tests;

use rune::{Cx, El, col};

use self::chats::Chats;
use self::conversation::Room;
use self::header::Header;
use super::{Screen, ScreenStates};
use crate::shell::route::Route;
use crate::shell::state::AppState;
use crate::shell::views::points;

pub const SCREEN: Screen = Screen {
    init: |states: &mut ScreenStates| states.insert(Chats::default()),
    on_change: AppState::chats_changed,
    draws_own_bar: true,
    poll: |app: &mut AppState, now, tx| {
        let Some(chats) = app.screens.get_mut::<Chats>() else {
            return false;
        };
        let is_changed = chats.state.poll(now);
        chats.state.arm(tx);
        is_changed
    },
    scenes: scenes::ALL,
    ..Screen::new(Route::Captain, ("captain", "The captain's chat"), view)
};

/// The whole panel, wherever it stands.
const PANEL: &str = "captain-panel";

/// How wide the panel is inside its edge.
pub fn panel_width(app: &AppState) -> f32 {
    let width = app.selected.map_or(0.0, |board| {
        clawban_engine::query::captain_width(&app.ui(), board)
    });
    points(width) - 1.0
}

/// A tab of the panel: the bar all of them share, the tab under it, and what lies over both.
pub fn tab(app: &AppState, body: impl FnOnce(&mut Vec<El>) -> El) -> El {
    let theme = app.theme();
    let Some(view) = app.view() else {
        return col();
    };
    let Some(board) = app.board(&view) else {
        return col();
    };
    let mut layer = Vec::new();
    let header = Header {
        app,
        view: &view,
        board,
        theme: &theme,
    };
    let header = header.build(&mut layer);
    let body = body(&mut layer);
    let picker = app.chats().and_then(|chats| chats.picker.as_ref());
    let picker = picker.filter(|picker| picker.board == board.id);
    col()
        .key(PANEL)
        .w_full()
        .h_full()
        .child(on_show::teller(app))
        .child(header)
        .child(body)
        .children(layer)
        .children(picker.map(|picker| picker.view(app, &theme)))
}

fn view(app: &AppState, cx: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    let room = Room::docked(panel_width(app), cx);
    let room = if app.main_route() == Some(Route::Yard) {
        room.standing_in(cx.layout_with(PANEL, |rect| [rect[2].round(), rect[3].round()]))
    } else {
        room
    };
    tab(app, |_| {
        if let Some(subject) = subject::on_show(app) {
            return conversation::view(app, &theme, &subject, room);
        }
        let view = app.view();
        let board = view.as_ref().and_then(|view| app.board(view));
        board.map_or_else(col, |board| empty::view(app, board, &theme))
    })
}
