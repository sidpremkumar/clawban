//! "Click to add to the chat", over a card the pointer is on while ⌘ is held.

use rune::{El, icon, row};

use crate::theme::Theme;
use crate::tokens::{SEMIBOLD, TypeRole};
use crate::ui::icons;

/// Covers the element it is put in, with that element's corners. The app shows it on the one card under the pointer
/// while ⌘ is held and a chat is open. The press goes through to the card.
pub fn mention_hint(theme: &Theme, corner: f32) -> El {
    let p = &theme.p;
    let style = theme.t.font_weight(TypeRole::Body, SEMIBOLD);
    let glyph = icon(&icons::AT, theme.t.icon_size(TypeRole::Body)).color(p.accent.color());
    row()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .gap(5.0)
        .radius(corner)
        .fill(p.card.faded(0.88))
        .border(1.5, p.accent.faded(0.7))
        .role("status")
        .label("Click to add to the chat")
        .child(glyph.a11y_hidden())
        .child(theme.styled("Click to add to the chat", style, p.accent))
}
