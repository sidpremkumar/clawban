//! The yard's right side: the chat that is picked, and the board's canvas beside the board's own chat.

use clawban_domain::board::Board;
use clawban_domain::board::canvas::Canvas;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons::glyph;
use clawban_kit::ui::{Button, EmptyState, icons, rule, workspace_header};
use clawban_store::settings::ui_state::CaptainPanel;
use rune::{Cx, El, col, el, row};

use crate::screens::at;
use crate::screens::captain::subject;
use crate::shell::route::Route;
use crate::shell::sending::Sending;
use crate::shell::state::AppState;

/// How wide a chat gets, so its lines stay readable.
const READABLE: f32 = 860.0;
/// The chat beside the board's canvas.
const RAIL: f32 = 460.0;

/// The chat's width beside a canvas in `room`.
pub fn rail_width(room: f32) -> f32 {
    RAIL.clamp(330.0, (room * 0.48).clamp(330.0, 560.0))
}

/// Whether the board's canvas stands beside the chat.
pub fn has_canvas(app: &AppState) -> bool {
    let view = app.view();
    let board = view.as_ref().and_then(|view| view.board(app.selected?));
    view.as_ref().zip(board).is_some_and(|(view, board)| {
        let panel = subject::panel(app, board.id);
        let is_own = view.agent_chat_card(board.id, &panel).is_none()
            && subject::mission(view, board, &panel).is_none();
        is_own && !panel.crew_open && !panel.board_canvas_hidden
    })
}

pub fn view(
    app: &AppState,
    cx: &mut Cx<AppState>,
    theme: &Theme,
    (board, panel): (&Board, &CaptainPanel),
    room: f32,
) -> El {
    let view = app.view();
    let view = view.as_ref();
    let has_agent = view.is_some_and(|view| view.agent_chat_card(board.id, panel).is_some());
    if has_agent {
        // An agent's chat has a header of its own.
        return chat(app, cx, Route::Captain, None);
    }
    let is_board = !panel.crew_open;
    let mission = view.and_then(|view| subject::mission(view, board, panel));
    if is_board && mission.is_some() {
        // So does a mission's workbench.
        return chat(app, cx, Route::Missions, None);
    }
    let has_canvas = has_canvas(app);
    let (title, about) = if is_board {
        ("Board chat", None)
    } else {
        ("Crew", Some("the message board"))
    };
    let body = if has_canvas {
        row()
            .key("yard-both")
            .w_full()
            .h_full()
            .child(
                el().key("yard-canvas-pane")
                    .grow(1.0)
                    .min_w(0.0)
                    .h_full()
                    .child(canvas(app, cx, theme, board)),
            )
            .child(
                el().key("yard-divider")
                    .w(1.0)
                    .shrink_by(0.0)
                    .h_full()
                    .fill(theme.p.hairline_strong.color()),
            )
            .child(
                el().key("yard-rail")
                    .w(rail_width(room))
                    .shrink_by(0.0)
                    .h_full()
                    .child(chat(app, cx, Route::Captain, None)),
            )
    } else {
        chat(app, cx, Route::Captain, Some(READABLE))
    };
    col()
        .w_full()
        .h_full()
        .child(header(theme, board, (title, about), (is_board, has_canvas)))
        .child(el().w_full().grow(1.0).min_h(0.0).child(body))
}

/// The screen that shows this chat docked, with more room.
fn chat(app: &AppState, cx: &mut Cx<AppState>, route: Route, widest: Option<f32>) -> El {
    let shown = (at(route).view)(app, cx);
    let shown = el().w_full().h_full().child(shown);
    let shown = match widest {
        Some(widest) => shown.max_w(widest),
        None => shown,
    };
    col()
        .key(format!("yard-{route:?}"))
        .w_full()
        .h_full()
        .items_center()
        .child(shown)
}

fn header(
    theme: &Theme,
    board: &Board,
    (title, about): (&str, Option<&str>),
    (is_board, has_canvas): (bool, bool),
) -> El {
    let p = &theme.p;
    let id = board.id;
    let mut leading = vec![
        theme
            .text(title, TypeRole::Title, p.text)
            .role("heading")
            .truncate(),
    ];
    leading.extend(about.map(|about| theme.text(about, TypeRole::Meta, p.text_faint)));
    let mut trailing = Vec::new();
    if is_board {
        let (label, help) = if has_canvas {
            ("Hide the board canvas", "Hide the board's canvas")
        } else {
            (
                "Show the board canvas",
                "Show the board's canvas beside the chat",
            )
        };
        trailing.push(
            Button::icon(&icons::SPLIT, label)
                .key("yard-canvas")
                .help(help)
                .selected(has_canvas)
                .on_press(move |app: &mut AppState, tx| app.hide_board_canvas(id, has_canvas, tx))
                .build(theme),
        );
    }
    trailing.push(
        Button::icon(&icons::COLUMN_NARROW, "Back to the board")
            .key("yard-close")
            .help("Back to the board (Esc)")
            .on_press(move |app: &mut AppState, tx| app.close_yard(id, tx))
            .build(theme),
    );
    workspace_header(theme, leading, trailing)
}

/// The board's main canvas, under a line that says how old it is.
fn canvas(app: &AppState, cx: &mut Cx<AppState>, theme: &Theme, board: &Board) -> El {
    let facts = app.view().map(|view| view.facts(board, app.seen()));
    let facts = facts.unwrap_or_default();
    let face = col()
        .w_full()
        .h_full()
        .role("region")
        .label("Board canvas")
        .fill(theme.p.canvas.color());
    let is_asking = app.is_sending(&Sending::BoardCanvas(board.id));
    let Some(main) = board.with(&facts).main_canvas() else {
        let make = Button::primary("Make canvas")
            .leading(&icons::PLUS)
            .key("yard-canvas-ask")
            .help("Ask the captain to draw the board's canvas")
            .disabled(is_asking)
            .on_press(|app: &mut AppState, tx| app.ask_for_canvas(false, tx));
        return face.child(
            EmptyState::new(&icons::STACK, "No board canvas yet")
                .body("The captain keeps one page for the whole board here: what's running, what waits on you, where each mission stands.")
                .action(make)
                .build(theme),
        );
    };
    face.child(strip(app, theme, main, is_asking))
        .child(rule(theme))
        .child(
            el().w_full()
                .grow(1.0)
                .min_h(0.0)
                .child((at(Route::Canvases).view)(app, cx)),
        )
}

fn strip(app: &AppState, theme: &Theme, canvas: &Canvas, is_asking: bool) -> El {
    let p = &theme.p;
    let age = app.now().since(canvas.updated_at).compact();
    let refresh = Button::secondary("Ask captain to refresh")
        .leading(&icons::ARROW_CYCLE)
        .key("yard-canvas-ask")
        .help("Ask the captain to bring this canvas up to date")
        .disabled(is_asking)
        .on_press(|app: &mut AppState, tx| app.ask_for_canvas(true, tx));
    row()
        .w_full()
        .center_y()
        .gap(8.0)
        .px(12.0)
        .py(5.0)
        .fill(p.column.faded(0.65))
        .child(glyph(theme, &icons::STACK, TypeRole::Meta, p.text_dim))
        .child(
            theme
                .strong(&canvas.title, TypeRole::Body, p.text)
                .truncate(),
        )
        .child(
            theme
                .text(
                    format!("· v{} · updated {age} ago", canvas.version),
                    TypeRole::Mono,
                    p.text_faint,
                )
                .truncate()
                .shrink_by(8.0),
        )
        .child(el().grow(1.0))
        .child(refresh.build(theme))
}
