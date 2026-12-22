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
mod tests;
mod tray;

use clawban_domain::board::Board;
use clawban_domain::bridge::WaitingAgent;
use clawban_engine::query::View;
use clawban_kit::theme::Theme;
use rune::{Cx, El, col};

use self::counts::Items;
use self::page::Shown;
use self::state::Inbox;
use super::{Screen, ScreenStates, captain, missions};
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const SCREEN: Screen = Screen {
    init: |states: &mut ScreenStates| states.insert(Inbox::default()),
    draws_own_bar: true,
    scenes: scenes::ALL,
    ..Screen::new(Route::Inbox, ("inbox", "The inbox"), view)
};

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    let width = captain::panel_width(app);
    captain::tab(app, |layer| {
        let view = app.view();
        let Some((view, board)) = view.as_ref().and_then(|v| Some((v, app.board(v)?))) else {
            return col();
        };
        let shows_posts = app.inbox().is_some_and(|inbox| inbox.shows_posts);
        let shown = shown(view, board);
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

fn shown<'a>(view: &View, board: &'a Board) -> Shown<'a> {
    Shown {
        board,
        waiting: WaitingAgent::among(view.cards_on(board.id)),
        items: Items::of(board),
    }
}

/// The tray over the captain's message box, `width` wide. The open list gets at most `tallest`.
pub fn dock(app: &AppState, theme: &Theme, width: f32, tallest: f32) -> Option<El> {
    let view = app.view()?;
    let board = app.board(&view)?;
    tray::view(app, theme, &shown(&view, board), width, tallest)
}
