//! What a pane shows instead of content: nothing here yet, or an error. Never leave a pane blank.

use rune::{El, col, text};
use rune_kit::Kit;

/// A title, one line saying why, and optionally a button (`rune_kit::Button::new("Retry")...build(k)`).
pub fn empty_state(
    k: &Kit,
    title: impl Into<String>,
    reason: impl Into<String>,
    action: Option<El>,
) -> El {
    col()
        .key("empty-state")
        .w_full()
        .grow(1.0)
        .center()
        .gap(6.0)
        .child(
            text(title.into())
                .key("empty-title")
                .font(k.ty.body_medium)
                .color(k.c.text_base),
        )
        .child(
            text(reason.into())
                .key("empty-reason")
                .font(k.ty.ui)
                .color(k.c.text_muted),
        )
        .children(action.map(|button| col().pt(8.0).child(button)))
}
