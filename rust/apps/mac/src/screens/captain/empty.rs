//! A board without a captain: what one is, and how to start it.

use clawban_domain::board::Board;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::Button;
use clawban_kit::ui::icons;
use rune::{El, col, el, icon};

use super::subject::Who;
use crate::shell::command::Command;
use crate::shell::state::AppState;

const NAME: &str = "No captain for this board";

/// What a captain is, or what starting one does.
fn words(board: &Board, is_rex_on: bool) -> String {
    let two = |what: &str| {
        format!(
            "Start two {what}: a captain you talk to, and a minion that runs the board (plans work into cards, keeps \
             Linear in sync, starts and steers agents) and brings the captain only what needs you."
        )
    };
    match (&board.rex, &board.t3) {
        (Some(rex), _) => two(&format!("Rex panes in {}", rex.repo_title)),
        (None, Some(t3)) => two(&format!("T3 Code threads in {}", t3.project_title)),
        (None, None) if is_rex_on => {
            "A captain is a Rex pane or T3 Code thread that plans and coordinates this board through Clawban's MCP \
             tools. Link the board to a repository or T3 project first."
                .to_owned()
        }
        (None, None) => "A captain is a T3 Code thread that plans and coordinates this board through Clawban's MCP \
                         tools. Link the board to a T3 Code project first."
            .to_owned(),
    }
}

pub fn view(app: &AppState, board: &Board, theme: &Theme) -> El {
    let p = &theme.p;
    let id = board.id;
    let starts = app.chats().map(|chats| &chats.starts);
    let is_starting = starts.is_some_and(|starts| starts.is_starting(id, &Who::Captain));
    let error = starts.and_then(|starts| starts.error(id)).map(|why| {
        theme
            .text(why, TypeRole::Meta, p.red_text)
            .wrap()
            .align(rune::Align::Center)
            .role("alert")
    });
    let buttons = if super::conversation::has_workspace(board) {
        let start = if is_starting {
            Button::primary("Starting…").busy(true).disabled(true)
        } else {
            Button::primary("Start captain session").leading(&icons::SPARKLES)
        };
        let start = start
            .tint(p.amber)
            .key("start-captain")
            .on_press(move |app: &mut AppState, tx| app.start_crew(id, tx));
        let existing = if board.rex.is_some() {
            "Use existing Rex pane…"
        } else {
            "Use existing thread…"
        };
        let existing = Button::secondary(existing)
            .key("use-existing")
            .on_press(move |app: &mut AppState, tx| app.open_thread_picker(id, tx));
        vec![start.build(theme), existing.build(theme)]
    } else {
        let settings = Button::primary("Board Settings…")
            .key("captain-board-settings")
            .on_press(move |app: &mut AppState, tx| {
                app.run(Command::BoardSettings(Some(id)), tx);
            });
        vec![settings.build(theme)]
    };
    let picture = icon(&icons::SAILBOAT, theme.t.scaled(30.0))
        .color(p.amber_text.faded(0.85))
        .a11y_hidden();
    let body = words(board, app.settings().rex.enabled);
    let body = theme
        .text(body, TypeRole::Body, p.text_dim)
        .wrap()
        .align(rune::Align::Center);
    col()
        .key("no-captain")
        .w_full()
        .grow(1.0)
        .padding(24.0)
        .gap(14.0)
        .items_center()
        .child(el().grow(1.0))
        .child(picture)
        .child(theme.text(NAME, TypeRole::Title, p.text).role("heading"))
        .child(body)
        .children(buttons)
        .children(error)
        .child(el().grow(1.0))
}
