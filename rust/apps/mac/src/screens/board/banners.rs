//! What is wrong with the board's services, over its columns.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::Board;
use clawban_engine::command::{FIRST_BOARD, UiCommand};
use clawban_engine::ports::Openable;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::Button;
use clawban_kit::ui::icons::{self, glyph};
use rune::{El, Icon, row};

use crate::ports::runtimes::REX_APP;
use crate::shell::state::AppState;

/// What Linear needs before this board can sync, if anything.
pub fn linear(board: &Board, is_connected: bool) -> Option<(String, &'static Icon)> {
    let link = board.linear.as_ref()?;
    if !is_connected {
        let text = "Connect Linear in Settings (⌘,) to sync this board.";
        return Some((text.to_owned(), &icons::KEY_FILL));
    }
    let error = link.last_sync_error.as_ref()?;
    let text = if error.contains("Linear refused") {
        error.clone()
    } else {
        format!("Linear sync failed: {error}")
    };
    Some((text, &icons::WARNING_FILL))
}

pub fn view(app: &AppState, theme: &Theme) -> Vec<El> {
    let view = app.view();
    let Some(board) = view.as_ref().and_then(|view| app.board(view)) else {
        return Vec::new();
    };
    let amber = theme.p.amber_text;
    let linear = linear(board, app.is_linear_connected());
    let linear = linear.map(|(text, icon)| banner(theme, text, icon, amber));
    let silent = app.silent_runtime().map(|(runtime, why)| {
        let text = format!("{}: {why}", runtime_name(runtime));
        let action = (runtime == RuntimeKind::Rex)
            .then(|| rex_action(&why))
            .flatten();
        let banner = banner(theme, text, &icons::ALERT_OCTAGON_FILL, theme.p.red);
        banner.children(action.map(|title| open_rex(theme, title)))
    });
    let offer = offers_rex(app, board).then(|| rex_offer(theme));
    offer.into_iter().chain(linear).chain(silent).collect()
}

/// On the board a first launch makes, while nothing runs its agents.
fn offers_rex(app: &AppState, board: &Board) -> bool {
    let is_bare = board.t3.is_none() && board.rex.is_none() && board.linear.is_none();
    app.offers_rex() && !app.ui().dismissed.rex_banner && is_bare && board.name == FIRST_BOARD
}

fn rex_offer(theme: &Theme) -> El {
    let text =
        "Rex detected on this Mac — enable Rex Runtime to launch and import active Rex sessions.";
    let enable = Button::secondary("Enable Rex…")
        .key("enable-rex")
        .on_press(|app: &mut AppState, tx| app.open_rex_offer(tx));
    let dismiss = Button::icon(&icons::XMARK, "Dismiss")
        .key("dismiss-rex-offer")
        .on_press(|app: &mut AppState, tx| {
            let mut dismissed = app.ui().dismissed.clone();
            dismissed.rex_banner = true;
            app.apply(UiCommand::Dismissed(dismissed), tx);
        });
    banner(theme, text.to_owned(), &icons::TERMINAL, theme.p.accent)
        .children([enable, dismiss].map(|button| button.build(theme)))
}

const fn runtime_name(runtime: RuntimeKind) -> &'static str {
    match runtime {
        RuntimeKind::Rex => "Rex",
        RuntimeKind::T3 => "T3 Code",
    }
}

/// What opening Rex's app would do about it, if that helps.
fn rex_action(why: &str) -> Option<&'static str> {
    let why = why.to_lowercase();
    let is_down = [
        "not running",
        "remote control",
        "not reachable",
        "connect",
        "daemon",
    ];
    if why.contains("remote control") {
        Some("Enable Remote Control")
    } else {
        is_down
            .iter()
            .any(|w| why.contains(w))
            .then_some("Start Rex")
    }
}

fn open_rex(theme: &Theme, title: &str) -> El {
    let app = || Openable::App {
        bundle_id: REX_APP.to_owned(),
        url: None,
    };
    Button::secondary(title)
        .key("open-rex")
        .on_press(move |state: &mut AppState, tx| state.open_on_mac(&app(), tx))
        .build(theme)
}

fn banner(theme: &Theme, text: String, icon: &'static Icon, tint: ThemeColor) -> El {
    row()
        .w_full()
        .shrink_by(0.0)
        .center_y()
        .gap(8.0)
        .px(16.0)
        .py(7.0)
        .fill(tint.faded(0.1))
        .role("status")
        .label(text.clone())
        .child(glyph(theme, icon, TypeRole::Body, tint))
        .child(
            theme
                .text(text, TypeRole::Body, tint)
                .wrap()
                .max_lines(2)
                .shrink()
                .min_w(0.0)
                .a11y_hidden(),
        )
}
