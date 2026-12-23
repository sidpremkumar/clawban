//! The inbox: what a board's minion has for the user, and the agents that wait on an answer. A tab of the captain's panel,
//! and a tray over the captain's chat. An item and an agent's request are answered with the Bridge's own forms.

mod counts;
#[cfg(test)]
mod goldens;
mod page;
mod scenes;
mod state;
mod switcher;
#[cfg(test)]
pub mod tests;
mod tray;

use clawban_domain::board::Board;
use clawban_kit::theme::Theme;
use rune::{Cx, El, col};

use self::page::Shown;
use self::state::{Inbox, Listed};
use super::{Screen, ScreenStates, captain, missions};
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const SCREEN: Screen = Screen {
    init: |states: &mut ScreenStates| states.insert(Inbox::default()),
    draws_own_bar: true,
    has_modal: captain::has_picker,
    scenes: scenes::ALL,
    ..Screen::new(Route::Inbox, ("inbox", "The inbox"), view)
};

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    let width = captain::panel_width(app);
    captain::tab(app, |layer| {
        let view = app.view();
        let on_show = view.as_ref().and_then(|v| Some((v, app.board(v)?)));
        let Some(((view, board), inbox)) = on_show.zip(app.inbox()) else {
            return col();
        };
        let shows_posts = inbox.shows_posts;
        let listed = inbox.listed(view, board);
        let shown = shown(&listed, board);
        let page = if shows_posts {
            missions::crew::view(app, &theme, (view, board), width, layer)
        } else {
            page::view(app, &theme, &shown, width)
        };
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(switcher::view(&theme, &shown, shows_posts))
            .child(page)
    })
}

fn shown<'a>(listed: &'a Listed, board: &'a Board) -> Shown<'a> {
    Shown {
        board,
        waiting: &listed.waiting,
        items: listed.items.on(board),
    }
}

/// The tray over the captain's message box, `width` wide. The open list gets at most `tallest`.
pub fn dock(app: &AppState, theme: &Theme, width: f32, tallest: f32) -> Option<El> {
    let view = app.view()?;
    let board = app.board(&view)?;
    let listed = app.inbox()?.listed(&view, board);
    tray::view(app, theme, &shown(&listed, board), width, tallest)
}
