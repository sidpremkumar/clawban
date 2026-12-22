//! What is drawn. Every screen is a function of the [`App`]; what a press does is a method on it.
//!
//! - `parts`: pieces several screens use; `work`: cards for a mission, a question, a review and a decision.
//! - `header`: the board's name, Settings and the three places; `rail`: the same down the side of phones that keep a
//!   column free for the clock.
//! - `captain` with `mission` over a mission's chat, `inbox`, `board`, `card`, `canvas`: the screens.
//! - `sheets`: the board switcher and Settings.

pub mod board;
pub mod canvas;
pub mod captain;
pub mod card;
mod header;
mod inbox;
mod mission;
mod parts;
mod rail;
mod sheets;
mod work;

use std::rc::Rc;

use clawban_kit::theme::Theme;
use rune::{Cx, El, Transition, col, el, row};

use crate::app::App;
use crate::state::nav::Place;
use crate::theme::theme;

/// Captain has the canvas beside it from this width.
const SPLIT: f32 = 600.0;
/// Between the two.
const GUTTER: f32 = 20.0;
/// An inset at least this wide on the right is a column for the clock, not a landscape phone's notch: the rail goes
/// there.
const RAIL: f32 = 64.0;
/// With less than this over the keyboard, as in landscape, a chat has it to itself.
const CRAMPED: f32 = 300.0;

/// What every part of a screen is drawn with.
pub struct Ui<'a> {
    app: &'a App,
    theme: Rc<Theme>,
    /// How wide the screen's own part is.
    width: f32,
    /// How tall the window is.
    height: f32,
    /// The rail is there, so the screen leaves getting around to it.
    rail: bool,
    /// The keyboard leaves too little for more than a chat and what is being typed.
    cramped: bool,
}

pub fn root(app: &App, cx: &mut Cx<App>) -> El {
    let theme = theme(cx);
    let p = &theme.p;
    let (window, height) = cx.window_size();
    let [top, right, bottom, left] = app.insets.unwrap_or_else(|| cx.safe_area());
    let rail = right >= RAIL;
    let width = window - left - right;
    let keyboard = cx.keyboard_inset();
    let cramped = keyboard > 0.0 && height - top - keyboard < theme.t.scaled(CRAMPED);
    let ui = Ui {
        app,
        theme: theme.clone(),
        width,
        height,
        rail,
        cramped,
    };
    let screen = if app.nav.canvas {
        canvas::cover(&ui)
    } else {
        place(&ui, cx)
    };
    // Every screen starts with a bar, whose colour goes on behind the clock.
    let main = col()
        .w(width)
        .h_full()
        .child(el().w_full().h(top).shrink_by(0.0).fill(p.toolbar.color()))
        .child(screen.w_full().grow(1.0).min_h(0.0));
    let side = (rail && !app.nav.canvas).then(|| rail::rail(&ui, right));
    let mut layer = Vec::new();
    sheets::switcher(&ui, cx, &mut layer);
    sheets::settings(&ui, cx, &mut layer);
    el().key("app")
        .w_full()
        .h_full()
        .fill(p.canvas.color())
        .child(
            row()
                .w_full()
                .h_full()
                .pb(bottom.max(keyboard))
                .child(el().w(left).shrink_by(0.0))
                .child(main)
                .children(side),
        )
        .children(layer)
}

/// The open card, or else the place you are at.
fn place(ui: &Ui<'_>, cx: &mut Cx<App>) -> El {
    let nav = &ui.app.nav;
    if let Some(item) = nav.card.as_deref().and_then(|id| ui.app.store.card(id)) {
        let in_from_the_right = Transition::offset(ui.width, 0.0);
        return card::card(ui, item).transition(in_from_the_right);
    }
    match nav.place {
        Place::Inbox => inbox::inbox(ui),
        Place::Board => board::board(ui, cx),
        Place::Captain if ui.width >= SPLIT => {
            let pane = (ui.width - GUTTER) / 2.0;
            let half = Ui {
                app: ui.app,
                theme: ui.theme.clone(),
                width: pane,
                ..*ui
            };
            row()
                .child(captain::captain(&half).w(pane).h_full())
                .child(el().w(GUTTER).h_full().fill(ui.theme.p.toolbar.color()))
                .child(canvas::pane(&half).w(pane).h_full())
        }
        Place::Captain => captain::captain(ui),
    }
}
