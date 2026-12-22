//! The captain's canvas: beside its chat on a wide screen, or over everything. The page is in a web view of the Swift
//! shell's, which Rune lays out and clips like any other element.

use clawban_kit::theme::ThemeColor;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, ErrorState, LoadingState};
use rune::{El, Share, col, el, row};

use super::Ui;
use crate::app::App;
use crate::state::canvas::{CanvasEvent, CanvasState};
use crate::state::mock::{CANVAS_FOLLOW_UP, CANVAS_SUBTITLE, CANVAS_TITLE};
use crate::theme::ACCENT_TEXT;

/// The page's own colour, so nothing flashes before it is there.
const PAPER: ThemeColor = ThemeColor::rgb(0.98, 0.976, 0.96);

/// The page, or why it isn't there.
fn page(ui: &Ui<'_>) -> El {
    let canvas = &ui.app.canvas;
    let inside = match &canvas.state {
        CanvasState::Idle | CanvasState::Loading(_) => {
            LoadingState::Spinner("Loading the canvas".into()).build(&ui.theme)
        }
        CanvasState::Shown(_) => el()
            .key("canvas-page")
            .role("document")
            .label(CANVAS_TITLE)
            .w_full()
            .h_full()
            .fill(PAPER.color())
            .native_view(&canvas.slot),
        CanvasState::Failed(reason) => ErrorState::new("Couldn't load the canvas")
            .reason(reason)
            .retry(
                Button::secondary("Try again")
                    .key("canvas-retry")
                    .on_press(|app: &mut App, _| app.canvas_event(CanvasEvent::Retry)),
            )
            .build(&ui.theme),
    };
    col()
        .key("canvas")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .on_mount(|app: &mut App, _| app.canvas_event(CanvasEvent::Appeared))
        .child(inside)
}

/// Beside the captain's chat.
pub fn pane(ui: &Ui<'_>) -> El {
    let p = &ui.theme.p;
    let title = row()
        .w_full()
        .shrink_by(0.0)
        .center_y()
        .gap(10.0)
        .padding(14.0)
        .child(glyph(
            &ui.theme,
            &icons::DOCUMENT,
            TypeRole::Title,
            ACCENT_TEXT,
        ))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    ui.theme
                        .strong(CANVAS_TITLE, TypeRole::Body, p.text)
                        .role("heading"),
                )
                .child(ui.small(CANVAS_SUBTITLE, p.text_dim)),
        );
    col()
        .key("canvas-pane")
        .fill(p.card.color())
        .child(title)
        .child(page(ui))
}

/// Over everything.
pub fn cover(ui: &Ui<'_>) -> El {
    let p = &ui.theme.p;
    let close = Button::icon(&icons::XMARK, "Close")
        .key("canvas-close")
        .on_press(|app: &mut App, _| app.nav.canvas = false)
        .build(&ui.theme);
    let share = Button::icon(&icons::OPEN_OUT, "Share")
        .key("canvas-share")
        .on_press(|_: &mut App, tx| {
            let share = Share::new().text(CANVAS_TITLE);
            tx.share(share, "canvas-share", |_: &mut App, _, _| {});
        })
        .build(&ui.theme);
    let title = ui
        .theme
        .strong(CANVAS_TITLE, TypeRole::Body, p.text)
        .role("heading")
        .grow(1.0)
        .min_w(0.0)
        .truncate();
    let bar = row()
        .w_full()
        .shrink_by(0.0)
        .center_y()
        .gap(8.0)
        .px(8.0)
        .py(4.0)
        .fill(p.toolbar.color())
        .child(close)
        .child(title)
        .child(share);
    let composer = ui.composer(
        "canvas-composer",
        &ui.app.drafts.canvas,
        CANVAS_FOLLOW_UP,
        |app| &mut app.drafts.canvas,
        App::send_about_canvas,
    );
    col()
        .key("canvas-cover")
        .fill(p.canvas.color())
        .child(bar)
        .child(ui.rule())
        .child(page(ui))
        .child(composer)
}
