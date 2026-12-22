//! What is wrong with the board's services, over its columns.

use clawban_domain::board::Board;
use clawban_integrations::http::status::{Level, Service};
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons::{self, glyph};
use rune::{El, Icon, row};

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
    let services = app.integrations.iter();
    let known = services.into_iter().find(|s| s.service == Service::Linear);
    let is_connected = known.is_none_or(|s| s.level != Level::NeedsSetup);
    let amber = theme.p.amber_text;
    let linear = linear(board, is_connected);
    let linear = linear.map(|(text, icon)| banner(theme, text, icon, amber));
    let silent = app.silent_runtime();
    let silent = silent.map(|why| banner(theme, why, &icons::ALERT_OCTAGON_FILL, theme.p.red));
    linear.into_iter().chain(silent).collect()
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
