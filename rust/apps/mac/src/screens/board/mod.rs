//! The board: columns of cards side by side, what waits for the user above them, and what opens over them.

pub mod agents;
mod banners;
mod canvas;
pub mod columns;
#[cfg(test)]
mod desk_tests;
mod events;
pub mod face;
#[cfg(test)]
mod goldens;
mod header_drag;
mod hold;
pub mod link;
mod listing;
#[cfg(test)]
mod menu_tests;
pub mod menus;
mod next;
pub mod prs;
#[cfg(test)]
mod pull_tests;
#[cfg(test)]
mod ref_tests;
mod refs;
pub mod scenes;
#[cfg(test)]
mod speed_tests;
mod state;
mod sync;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tool_tests;
mod tools;
pub mod words;

use clawban_domain::board::column::Column;
use clawban_engine::events::Change;
use clawban_kit::theme::Theme;
use clawban_kit::ui::{ColorChoice, ColorPickerState, status_color_picker};
use clawban_store::settings::panel_width::Panel;
use rune::{Cx, El, Tx, col, el};

use self::columns::Colors;
use self::state::{BoardScreen, Popover};
use self::words::Now;
use super::Screen;
use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::shell::state::AppState;
use crate::shell::views::{points, sidebar_width};

pub const SCREEN: Screen = Screen {
    init: |states| {
        states.insert(BoardScreen::default());
        states.insert(agents::Agents::default());
    },
    on_change: |app, change, tx| {
        if matches!(change, Change::MissionsChanged(_)) {
            app.say_failures(tx);
        }
        app.board_changed(tx);
    },
    on_command: take,
    poll: AppState::poll_board,
    toolbar: Some(tools::view),
    has_modal: |app| {
        let open = app.board_screen().and_then(|own| own.popover);
        // The next bar's list takes no presses but its own.
        open.is_some_and(|open| open != Popover::More)
    },
    scenes: scenes::ALL,
    ..Screen::new(Route::Board, ("board", "The board"), view)
};

fn take(app: &mut AppState, command: &Command, tx: &mut Tx) -> bool {
    if *command == Command::SyncLinear {
        app.sync_linear(tx);
        return true;
    }
    if *command != Command::NewCard || app.main_route() != Some(Route::Board) {
        return false;
    }
    app.sync_board(Some(tx));
    let column = app.view().and_then(|view| {
        let board = app.board(&view)?;
        let shown = columns::shown(board, &app.board_screen()?.filter(board.id));
        let todo = shown
            .iter()
            .find(|c| c.role == clawban_domain::board::column::ColumnRole::Todo);
        Some(todo.or(shown.first())?.id.to_string())
    });
    let Some(column) = column else { return false };
    if let Some(state) = state::access(app) {
        state.begin_new_card(&column, tx);
    }
    true
}

/// How wide the screen is: the window without the sidebar and the panel.
fn width(app: &AppState, cx: &Cx<AppState>) -> f32 {
    let ui = app.ui();
    let (whole, _) = cx.window_size();
    let sidebar = sidebar_width(app);
    let panel = match app.panel_route() {
        Some(Route::Card) => ui.panels.width(Panel::Card),
        Some(_) => app.selected.map_or(0.0, |board| {
            clawban_engine::query::captain_width(&ui, board)
        }),
        None => 0.0,
    };
    (whole - sidebar - points(panel)).max(0.0)
}

fn view(app: &AppState, cx: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    // What it had open goes with it: an open popover keeps clicks from the pages.
    let screen = col()
        .key("board-screen")
        .w_full()
        .h_full()
        .on_unmount(|app: &mut AppState, _| app.close_popover());
    let (Some(data), Some(own)) = (app.view(), app.board_screen()) else {
        return screen.child(canvas::skeleton(&theme, true));
    };
    let Some(board) = app.board(&data) else {
        return screen.child(canvas::skeleton(&theme, true));
    };
    let mut layer = Vec::new();
    let shown = next::Shown {
        mission: clawban_engine::query::mission_filter(&app.ui(), &data, board.id),
        syncing: app.is_syncing(),
        more_open: own.popover == Some(Popover::More),
    };
    let next = next::bar(&data, board, app.seen_here(), Now::of(app), shown);
    let next = next.build(&theme, width(app, cx), events::next_pressed, &mut layer);
    let has_more = !layer.is_empty();
    let columns = if board.columns.is_empty() {
        // Nothing comes until Linear is connected or the next sync, as the banner says.
        let is_stuck = banners::linear(board, app.is_linear_connected()).is_some();
        canvas::skeleton(&theme, app.is_syncing() || !is_stuck)
    } else {
        canvas::view(app, &theme, cx).unwrap_or_else(|| canvas::skeleton(&theme, true))
    };
    let shown = own.popover;
    let popover = shown.and_then(|open| popover(app, &theme, open, own));
    // The column or the cards it was about are gone, so nothing is left to close.
    let is_gone = match shown {
        None => false,
        Some(Popover::More) => !has_more,
        Some(_) => popover.is_none(),
    };
    let closer = is_gone.then(|| {
        el().key("popover-gone")
            .a11y_hidden()
            .on_mount(|app: &mut AppState, _| app.close_popover())
    });
    screen
        .child(next)
        .children(banners::view(app, &theme))
        .child(columns)
        .child(on_show(app))
        .children(layer)
        .children(popover)
        .children(closer)
}

/// Nothing to see. It is another element for everything the user can look at, so triage hears when that changes.
fn on_show(app: &AppState) -> El {
    let (front, card) = (app.is_in_front, app.card.map(|id| id.to_string()));
    let board = app.selected.map(|id| id.to_string());
    let key = format!(
        "on-show-{front}-{}-{}",
        board.unwrap_or_default(),
        card.unwrap_or_default()
    );
    el().key(key)
        .a11y_hidden()
        .on_mount(|app: &mut AppState, _| app.note_on_show())
        .on_unmount(|app: &mut AppState, _| app.note_on_show())
}

fn popover(app: &AppState, theme: &Theme, open: Popover, own: &BoardScreen) -> Option<El> {
    match open {
        // The next bar shows its own.
        Popover::More => None,
        Popover::Refs {
            anchor,
            filter,
            mission,
        } => refs::view(app, (anchor, filter, mission), own.picked),
        Popover::Pulls(filter) => prs::view(app, filter, own.picked),
        Popover::Color(id) => {
            let view = app.view()?;
            let column = app.board(&view)?.columns.iter().find(|c| c.id == id)?;
            Some(color(app, theme, column, own))
        }
    }
}

fn color(app: &AppState, theme: &Theme, column: &Column, own: &BoardScreen) -> El {
    let id = column.id;
    let picked = (column.custom_color_hex, column.synced_color());
    let colors = Colors::of(column.role, picked, &app.settings().appearance, theme);
    let choice = ColorChoice {
        title: &column.name,
        subtitle: Some(&colors.subtitle),
        color: colors.shown,
        custom: colors.custom,
        fallback: colors.fallback,
        reset_label: colors.reset,
    };
    let picker = status_color_picker(
        theme,
        &own.picker,
        &choice,
        color_picker,
        move |app: &mut AppState, color, tx| app.set_color(id, color, tx),
    );
    listing::surface(
        theme,
        format!("{id}-color"),
        format!("Color of {}", column.name),
        picker,
    )
}

fn color_picker(app: &mut AppState) -> &mut ColorPickerState {
    &mut state::board_or_new(app).picker
}
