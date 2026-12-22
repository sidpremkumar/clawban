//! The strip along the top of the window. It is also the title bar: dragging it moves the window.

use clawban_domain::board::completion::sidebar_icon;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::Button;
use clawban_kit::ui::icons;
use clawban_kit::ui::{BoardIcon, board_icon};
use rune::{El, PopupItem, PopupMenu, Tx, el, row};

use super::command::Command;
use super::route::Route;
use super::state::AppState;
use crate::screens::{self, yard};

pub const HEIGHT: f32 = 44.0;
/// Where macOS puts the window's own buttons, and the room they take.
pub const TRAFFIC_LIGHTS: (f32, f32) = (14.0, 15.0);
const TRAFFIC_LIGHTS_WIDTH: f32 = 76.0;

const NEW: &str = "new";

/// Back, Forward and New: over the sidebar, or beside the window's buttons when it is hidden.
pub fn navigation(app: &AppState, theme: &Theme) -> El {
    let back = Button::icon(&icons::CHEVRON_LEFT, "Back")
        .key("back")
        .help("Back (⌘[ or the mouse's back button)")
        .disabled(!app.history.can_go_back())
        .on_press(|app: &mut AppState, tx| app.run(Command::Back, tx));
    let forward = Button::icon(&icons::CHEVRON_RIGHT, "Forward")
        .key("forward")
        .help("Forward (⌘] or the mouse's forward button)")
        .disabled(!app.history.can_go_forward())
        .on_press(|app: &mut AppState, tx| app.run(Command::Forward, tx));
    let new = Button::icon(&icons::PLUS, "New")
        .key(NEW)
        .help("New board (⇧⌘N) or sidebar section")
        .on_press(|_: &mut AppState, tx| new_menu(tx));
    row()
        .center_y()
        .gap(4.0)
        .child(back.build(theme))
        .child(forward.build(theme))
        .child(new.build(theme))
}

fn new_menu(tx: &mut Tx) {
    let menu = PopupMenu::new()
        .item(PopupItem::new("board", "New Board…"))
        .item(PopupItem::new("section", "New Section…"));
    tx.popup_menu(menu, NEW, |app: &mut AppState, picked, tx| {
        let command = match picked {
            Some("board") => Command::NewBoard,
            Some("section") => Command::NewSection,
            _ => return,
        };
        app.run(command, tx);
    });
}

/// The top of the sidebar, beside the window's buttons.
pub fn over_sidebar(app: &AppState, theme: &Theme) -> El {
    row()
        .w_full()
        .h(HEIGHT)
        .shrink_by(0.0)
        .center_y()
        .px(8.0)
        .window_drag()
        .child(el().w(TRAFFIC_LIGHTS_WIDTH - 8.0))
        .child(el().grow(1.0))
        .child(navigation(app, theme))
}

/// The top of the screen on show: what it is, and how to get to the sidebar and the settings.
pub fn view(app: &AppState, theme: &Theme, width: f32) -> El {
    let p = &theme.p;
    let leading = (!app.sidebar_shown).then(|| {
        row()
            .center_y()
            .child(el().w(TRAFFIC_LIGHTS_WIDTH - 12.0))
            .child(navigation(app, theme))
    });
    let (hint, label) = if app.sidebar_shown {
        ("Hide the sidebar (⌘B)", "Hide Sidebar")
    } else {
        ("Show the sidebar (⌘B)", "Show Sidebar")
    };
    let sidebar = Button::icon(&icons::SPLIT, label)
        .key("toggle-sidebar")
        .help(hint)
        .on_press(|app: &mut AppState, tx| app.run(Command::ToggleSidebar, tx));
    let find = Button::icon(&icons::SEARCH, "Find Agent")
        .key("find-agent")
        .help("Find an agent (⌘K)")
        .on_press(|app: &mut AppState, tx| app.run(Command::FindAgent(None), tx));
    row()
        .key("toolbar")
        .role("toolbar")
        .label("Toolbar")
        .w_full()
        .h(HEIGHT)
        .shrink_by(0.0)
        .center_y()
        .gap(8.0)
        .px(12.0)
        .fill(p.toolbar.color())
        .window_drag()
        .children(leading)
        .child(sidebar.build(theme))
        .children(title(app, theme))
        .child(el().grow(1.0))
        .children(items(app, theme, width))
        .child(find.build(theme))
}

/// The screen's own, or the way to the Shipping Yard.
fn items(app: &AppState, theme: &Theme, width: f32) -> Vec<El> {
    let screen = app.main_route().map(screens::at);
    match screen.and_then(|screen| screen.toolbar) {
        Some(own) => own(app, theme, width),
        None => yard::toolbar_button(app, theme).into_iter().collect(),
    }
}

fn title(app: &AppState, theme: &Theme) -> Option<El> {
    let color = theme.p.text;
    let route = app.main_route()?;
    if matches!(route, Route::Bridge | Route::Prs | Route::Diagnostics) {
        let title = theme.text(screens::at(route).title, TypeRole::Title, color);
        return Some(title.role("heading"));
    }
    let view = app.view()?;
    let board = app.board(&view)?;
    let icon = sidebar_icon(board);
    let icon = plain_icon(icon.as_ref(), &board.symbol);
    let icon = board_icon(theme, icon, theme.t.scaled(16.0), theme.p.text_dim);
    let name = theme.text(&board.name, TypeRole::Title, color);
    Some(
        row()
            .min_w(0.0)
            .shrink()
            .center_y()
            .gap(7.0)
            .child(icon)
            .child(name.role("heading").truncate()),
    )
}

/// The emoji a board shows before its name, if that is what it has.
pub(super) fn emoji(board: &clawban_domain::board::Board) -> Option<&str> {
    match &board.icon {
        Some(clawban_domain::board::BoardIcon::Emoji(emoji)) => Some(emoji),
        _ => None,
    }
}

/// What a board shows before its name. Pictures are the board's own to load; here they are its symbol.
pub(super) fn plain_icon<'a>(
    icon: Option<&'a clawban_domain::board::BoardIcon>,
    symbol: &'a str,
) -> BoardIcon<'a> {
    match icon {
        Some(clawban_domain::board::BoardIcon::Emoji(emoji)) => BoardIcon::Emoji(emoji),
        _ => BoardIcon::Symbol(symbol),
    }
}
