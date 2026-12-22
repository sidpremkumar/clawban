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
use crate::shell::route::Route;
use crate::shell::state::AppState;

/// How wide a chat gets, so its lines stay readable.
const READABLE: f32 = 860.0;
/// The chat beside the board's canvas.
const RAIL: f32 = 460.0;

/// The chat's width beside a canvas in `room`.
pub fn rail_width(room: f32) -> f32 {
    RAIL.clamp(330.0, (room * 0.48).clamp(330.0, 560.0))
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
    let mission = panel.mission.and_then(|id| view?.mission(id));
    let mission = mission.filter(|_| !panel.crew_open).map(|(_, m)| m);
    let is_board = mission.is_none() && !panel.crew_open;
    let has_canvas = is_board && !panel.board_canvas_hidden;
    let title = match mission {
        _ if panel.crew_open => "Crew",
        Some(mission) => &mission.title,
        None => "Board chat",
    };
    let about = match mission {
        _ if panel.crew_open => Some("the message board"),
        Some(mission) if mission.mate.as_ref().is_some_and(|mate| !mate.settled) => {
            Some("mission mate")
        }
        _ => None,
    };
    let route = if mission.is_some() {
        Route::Missions
    } else {
        Route::Captain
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
                    .child(chat(app, cx, route, None)),
            )
    } else {
        chat(app, cx, route, Some(READABLE))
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
    let Some(main) = board.with(&facts).main_canvas() else {
        let make = Button::primary("Make canvas")
            .leading(&icons::PLUS)
            .key("yard-canvas-ask")
            .help("Ask the captain to draw the board's canvas")
            .on_press(|app: &mut AppState, tx| app.ask_for_canvas(false, tx));
        return face.child(
            EmptyState::new(&icons::STACK, "No board canvas yet")
                .body("The captain keeps one page for the whole board here: what's running, what waits on you, where each mission stands.")
                .action(make)
                .build(theme),
        );
    };
    face.child(strip(app, theme, main))
        .child(rule(theme))
        .child(
            el().w_full()
                .grow(1.0)
                .min_h(0.0)
                .child((at(Route::Canvases).view)(app, cx)),
        )
}

fn strip(app: &AppState, theme: &Theme, canvas: &Canvas) -> El {
    let p = &theme.p;
    let age = app.now().since(canvas.updated_at).compact();
    let refresh = Button::secondary("Ask captain to refresh")
        .leading(&icons::ARROW_CYCLE)
        .key("yard-canvas-ask")
        .help("Ask the captain to bring this canvas up to date")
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
