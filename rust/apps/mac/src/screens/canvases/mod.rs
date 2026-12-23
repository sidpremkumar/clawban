//! Canvases: the pages a board's captain and mission mates draw. The Canvas tab shows them, the Shipping Yard and a
//! mission's workbench show the one they are about, and a chat has each under the message that drew it ([`cards`]).
//!
//! A page is untrusted HTML. The kit's web view locks it down; [`page`] hosts it and answers what it asks.

pub mod cards;
mod page;
mod query;
pub mod render;
pub mod scenes;
mod sheet;
pub mod state;
mod tabs;
mod web;

#[cfg(test)]
mod goldens;
#[cfg(test)]
mod tests;

use clawban_domain::board::Board;
use clawban_domain::board::canvas::Canvas;
use clawban_engine::query::View;
use clawban_kit::theme::Theme;
use clawban_kit::ui::{Button, EmptyState, icons, rule};
use rune::{Cx, El, Tx, col, el};

use self::state::{Canvases, Place};
use super::{Screen, captain};
use crate::screens::board::link;
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const SCREEN: Screen = Screen {
    init: |states| states.insert(Canvases::default()),
    on_change: AppState::canvases_changed,
    has_modal: |app| {
        // The Shipping Yard shows the canvas without the captain's panel around it.
        let is_tab = app.main_route() != Some(Route::Yard);
        sheet::is_open(app) || (is_tab && captain::has_picker(app))
    },
    draws_own_bar: true,
    scenes: scenes::ALL,
    ..Screen::new(Route::Canvases, ("canvases", "Canvases"), view)
};

/// The Canvas tab of the captain's panel. The Shipping Yard and the workbench have a bar of their own.
fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    if app.main_route() != Some(Route::Yard) {
        return captain::tab(app, |layer| {
            let sheet = sheet::view(app, &theme);
            layer.extend(sheet);
            surface(app, &theme, false)
        });
    }
    el().w_full()
        .h_full()
        .child(surface(app, &theme, true))
        .children(sheet::view(app, &theme))
}

/// Which canvas shows, and whether the others can be picked.
struct OnShow<'v> {
    canvas: &'v Canvas,
    has_tabs: bool,
}

fn on_show<'v>(
    app: &AppState,
    view: &'v View,
    board: &'v Board,
    in_yard: bool,
) -> Option<OnShow<'v>> {
    let list = view.canvases(board.id)?;
    let find = |id: Option<&_>| list.canvases.iter().copied().find(|c| Some(&c.id) == id);
    let panel = captain::subject::panel(app, board.id);
    if !in_yard {
        let canvas = find(panel.canvas.as_ref()).or(list.canvases.first().copied())?;
        return Some(OnShow {
            canvas,
            has_tabs: true,
        });
    }
    let mission = captain::subject::mission(view, board, &panel);
    if let Some(canvas) = mission.and_then(|mission| find(mission.canvas_id.as_ref())) {
        return Some(OnShow {
            canvas,
            has_tabs: false,
        });
    }
    let main = list.main.or(list.canvases.first().copied())?;
    let picked = app.canvases().and_then(|own| own.picked_over(&main.id));
    Some(OnShow {
        canvas: find(picked).unwrap_or(main),
        has_tabs: list.canvases.len() > 1,
    })
}

fn surface(app: &AppState, theme: &Theme, in_yard: bool) -> El {
    let face = col()
        .key("canvases")
        .role("region")
        .label("Canvases")
        .w_full()
        .h_full()
        .grow(1.0)
        .min_h(0.0);
    let view = app.view();
    let Some((view, board)) = view
        .as_ref()
        .and_then(|view| Some((view, app.board(view)?)))
    else {
        return face;
    };
    let Some(shown) = on_show(app, view, board, in_yard) else {
        return face.child(empty(theme, board));
    };
    let canvas = shown.canvas;
    let tabs = shown
        .has_tabs
        .then(|| tabs::view(theme, (view, board), canvas, in_yard));
    let refresh = (!canvas.queries.is_empty()).then(|| page::refresh(app, theme, canvas));
    let page = el()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(theme.p.column.color())
        .child(page::canvas(app, theme, &Place::Tab, board.id, canvas))
        .children(refresh);
    let tabs = tabs.map(|tabs| col().w_full().child(tabs).child(rule(theme)));
    face.children(tabs).child(page)
}

fn empty(theme: &Theme, board: &Board) -> El {
    let id = board.id;
    let link = Button::secondary("Link Canvas…")
        .leading(&icons::LINK)
        .key("link-canvas")
        .on_press(move |app: &mut AppState, _: &mut Tx| link::open(app, id, "", ""));
    EmptyState::new(&icons::STACK, "No canvas yet")
        .body(
            "The captain keeps a page here: status, where things are, what's left, diagrams. Ask it to draw one.",
        )
        .action(link)
        .build(theme)
}
