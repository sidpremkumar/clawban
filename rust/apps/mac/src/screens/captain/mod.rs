//! The captain's panel: the chat with the captain, the minion or a card's agent, docked beside the board. The mission
//! mates' chats and the Shipping Yard show the same [`conversation`].

mod chat;
mod chats;
mod composer;
pub mod conversation;
mod debug;
mod demo;
mod empty;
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
pub mod tests;

use clawban_store::settings::ui_state::PanelTab;
use rune::{Cx, El, col};

use self::chats::Chats;
use self::conversation::Room;
use self::header::Header;
use self::subject::{Subject, Who};
use super::{Screen, ScreenStates, missions};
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

/// What the tabs and the mission over it leave to the chat.
const UNDER: &str = "captain-chat";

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

/// The captain's chat, a mission's, the minion's or a card's agent's, whichever is picked.
pub fn view(app: &AppState, cx: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    let room = Room::docked(panel_width(app), cx);
    let room = if app.main_route() == Some(Route::Yard) {
        room.standing_in(cx.layout_with(PANEL, |rect| [rect[2].round(), rect[3].round()]))
    } else {
        room
    };
    let laid_out = cx.layout_with(UNDER, |rect| [rect[2].round(), rect[3].round()]);
    tab(app, |layer| {
        let view = app.view();
        let board = view.as_ref().and_then(|view| app.board(view));
        let (Some(view), Some(board)) = (view.as_deref(), board) else {
            return col();
        };
        let panel = subject::panel(app, board.id);
        let who = subject::on_panel(view, board, &panel);
        let Some(chat) = Subject::of(view, board, who.clone()) else {
            return empty::view(app, board, &theme);
        };
        let is_agent = matches!(who, Who::Agent(_));
        if panel.crew_open && !is_agent && subject::tab(&panel, board) != PanelTab::Minion {
            return missions::message_board(app, &theme, (view, board), room.width, layer);
        }
        let has_missions = matches!(who, Who::Captain | Who::MissionMate(_));
        let over = has_missions.then(|| {
            let mission = subject::mission(view, board, &panel);
            let on = (view, board);
            missions::over_chat(app, &theme, on, mission, room.height, layer)
        });
        let left = room.standing_in(laid_out);
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .children(over.unwrap_or_default())
            .child(
                col()
                    .key(UNDER)
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .child(conversation::view(app, &theme, &chat, left)),
            )
    })
}
