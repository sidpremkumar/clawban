//! The Bridge: everything that waits on the user, across boards, answered here where there is a form for it.
//!
//! The list is worked out from the boards when they change ([`AppState::on_the_bridge`]), never stored. What is kept here
//! is its order, which item is picked and what is typed into its form.

pub mod act;
mod card;
mod detail;
pub mod forms;
#[cfg(test)]
mod goldens;
#[cfg(test)]
pub mod outside;
mod queue;
pub mod requests;
mod scenes;
mod state;
#[cfg(test)]
pub mod tests;

use clawban_domain::bridge::{Item, Tier};
use clawban_engine::command::UiCommand;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{SEMIBOLD, TypeRole};
use clawban_kit::ui::{EmptyState, icons, segmented, workspace_header};
use clawban_store::settings::ui_state::BridgeState;
use rune::{Cx, El, Key, KeyEvent, Tx, col, el, row};

use super::Screen;
use crate::shell::route::Route;
use crate::shell::state::AppState;
use state::Bridge;

const ROOT: &str = "bridge-screen";
/// Narrower than this, the forms stand in the list itself.
const TWO_PANES: f32 = 720.0;

pub const SCREEN: Screen = Screen {
    init: |states| states.insert(Bridge::default()),
    on_change: |app, _, tx| {
        app.settle_bridge();
        app.read_open_requests(tx);
    },
    has_draft: |app| app.bridge().is_some_and(Bridge::has_draft),
    scenes: scenes::ALL,
    ..Screen::new(Route::Bridge, ("bridge", "The Bridge"), view)
};

fn view(app: &AppState, cx: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    let items = app.bridge_items();
    let width = cx.layout_with(ROOT, |rect| rect[2].round());
    let body = if items.is_empty() {
        EmptyState::new(&icons::CHECK_CIRCLE, "Nothing needs you")
            .body("Decisions, questions and finished work from every board show up here.")
            .build(&theme)
    } else if let Some(width) = width.filter(|width| !uses_two_panes(*width)) {
        queue::feed(app, &theme, &items, width)
    } else {
        two_panes(app, &theme, &items, width.unwrap_or(1000.0))
    };
    col()
        .key(ROOT)
        .w_full()
        .h_full()
        .fill(theme.p.canvas.color())
        .on_mount(|app: &mut AppState, tx: &mut Tx| {
            app.settle_bridge();
            // The arrow keys work at once. Nothing stays beside the Bridge, so what has the keyboard now goes away.
            if app.sheet.is_none() {
                app.focus_queue(tx);
            }
        })
        .on_key(|app: &mut AppState, ev: &KeyEvent, tx| {
            let is_submit = ev.key == Key::Enter && ev.mods.cmd;
            if is_submit {
                app.submit_picked(tx);
            }
            is_submit
        })
        .child(header(app, &theme, &items))
        .child(el().w_full().grow(1.0).min_h(0.0).child(body))
}

/// Whether the list and the picked item stand side by side.
fn uses_two_panes(width: f32) -> bool {
    width >= TWO_PANES
}

fn two_panes(app: &AppState, theme: &Theme, items: &[Item], width: f32) -> El {
    let p = &theme.p;
    let list = (width * 0.30).clamp(280.0, 310.0);
    let picked = app.picked(items);
    row()
        .w_full()
        .h_full()
        .child(
            el().w(list)
                .shrink_by(0.0)
                .h_full()
                .child(queue::list(app, theme, items)),
        )
        .child(
            el().w(1.0)
                .shrink_by(0.0)
                .h_full()
                .fill(p.hairline_strong.color()),
        )
        .child(
            el().grow(1.0)
                .min_w(0.0)
                .h_full()
                .fill(p.column.color())
                .child(detail::pane(app, theme, picked, width - list - 1.0)),
        )
}

fn header(app: &AppState, theme: &Theme, items: &[Item]) -> El {
    let p = &theme.p;
    let blocking = items.iter().filter(|i| i.tier == Tier::Blocking).count();
    let review = items.len() - blocking;
    let dot = || theme.text("·", TypeRole::Meta, p.text_faint).a11y_hidden();
    let mut leading = Vec::new();
    if items.is_empty() {
        leading.push(theme.text("Nothing needs you", TypeRole::Meta, p.text_faint));
    }
    if blocking > 0 {
        let style = theme.t.font_weight(TypeRole::Mono, SEMIBOLD);
        leading.push(theme.styled(format!("{blocking} blocking"), style, p.amber_text));
    }
    if review > 0 {
        if blocking > 0 {
            leading.push(dot());
        }
        leading.push(theme.text(format!("{review} review"), TypeRole::Mono, p.text_dim));
    }
    let by_board = app.ui().bridge.group_by_board;
    let order = segmented(
        theme,
        "Order",
        &["Priority", "Board"],
        usize::from(by_board),
        |app: &mut AppState, picked, tx| {
            let group_by_board = picked == 1;
            app.apply(UiCommand::Bridge(BridgeState { group_by_board }), tx);
            app.settle_bridge();
        },
    )
    .help(
        "Priority: what blocks work first, then the longest wait. Board: the same, one board at a time.",
    );
    workspace_header(theme, leading, [order])
}
