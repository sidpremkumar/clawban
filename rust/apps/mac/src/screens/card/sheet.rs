//! What the card's three sheets share.

use clawban_domain::ids::CardId;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::Button;
use rune::El;

use crate::shell::route::About;
use crate::shell::state::AppState;

/// The card the sheet on show is for.
pub fn about(app: &AppState) -> Option<CardId> {
    match app.sheet.as_ref()?.about {
        About::Card(card) => Some(card),
        _ => None,
    }
}

pub fn cancel() -> Button {
    Button::secondary("Cancel")
        .key("close-sheet")
        .on_press(|app: &mut AppState, _| app.sheet = None)
}

/// The line at the left of the bottom bar.
pub fn footnote(theme: &Theme, words: &str) -> El {
    theme
        .text(words, TypeRole::Meta, theme.p.text_faint)
        .max_lines(2)
        .shrink()
        .min_w(0.0)
}
