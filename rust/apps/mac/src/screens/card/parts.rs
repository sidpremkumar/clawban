//! Small pieces the panel's sections share.

use std::hash::{DefaultHasher, Hash, Hasher};

use clawban_domain::ids::CardId;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{MEDIUM, TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use rune::{El, Icon, Tx, col, el, row};

use super::state::Draft;
use crate::shell::state::AppState;
use crate::shell::views::ring;

/// A key of the card's own, so the focus isn't carried from one card's panel to the next.
pub fn key(name: &str, card: CardId) -> String {
    format!("card-{name}-{card}")
}

/// Something tinted that asks for attention.
pub fn callout(theme: &Theme, tint: ThemeColor) -> El {
    let _ = theme;
    col()
        .w_full()
        .gap(7.0)
        .padding(10.0)
        .radius(radius::LG)
        .fill(tint.faded(0.07))
        .border(1.0, tint.faded(0.32))
}

/// The frame of the rows of facts and of the pull requests.
pub fn well(theme: &Theme) -> El {
    let p = &theme.p;
    col()
        .w_full()
        .radius(radius::LG)
        .fill(p.ink().faded(if p.dark { 0.03 } else { 0.025 }))
        .border(1.0, p.hairline.color())
}

pub fn hairline(theme: &Theme) -> El {
    el().w_full()
        .h(0.5)
        .shrink_by(0.0)
        .fill(theme.p.hairline.faded(0.6))
        .a11y_hidden()
}

/// An icon and a line of words that wraps.
pub fn note(theme: &Theme, icon: &'static Icon, words: impl Into<String>, ink: ThemeColor) -> El {
    row()
        .w_full()
        .items_start()
        .gap(6.0)
        .child(
            glyph(theme, icon, TypeRole::Meta, ink)
                .shrink_by(0.0)
                .pt(1.0),
        )
        .child(
            theme
                .text(words, TypeRole::Meta, ink)
                .wrap()
                .selectable(true)
                .shrink()
                .min_w(0.0),
        )
}

/// A button that opens a menu under it: what is picked now, and an arrow.
pub fn picker(
    theme: &Theme,
    key: String,
    label: &str,
    value: String,
    lead: impl Into<Option<El>>,
) -> El {
    let p = &theme.p;
    let style = theme.t.font_weight(TypeRole::Meta, MEDIUM);
    ring(theme, row())
        .key(key)
        .role("button")
        .label(label)
        .description(value.clone())
        .has_popup(rune::HasPopup::Menu)
        .focusable(true)
        .press_on_return()
        .center_y()
        .gap(5.0)
        .px(7.0)
        .py(3.5)
        .shrink()
        .min_w(0.0)
        .radius(radius::MD)
        .fill(p.ink().faded(0.04))
        .border(1.0, p.hairline.color())
        .hover_fill(p.ink().faded(0.08))
        .children(lead.into())
        .child(
            theme
                .styled(value, style, p.text)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .child(glyph(
            theme,
            &icons::CHEVRON_UP_DOWN,
            TypeRole::Micro,
            p.text_faint,
        ))
}

/// The arrow and words that fold and unfold what is under them.
pub fn disclosure(theme: &Theme, key: String, label: &str, is_open: bool, ink: ThemeColor) -> El {
    let arrow = if is_open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    let style = theme.t.font_weight(TypeRole::Meta, MEDIUM);
    ring(theme, row())
        .key(key)
        .role("button")
        .label(label)
        .expanded(is_open)
        .focusable(true)
        .press_on_return()
        .w_full()
        .center_y()
        .gap(5.0)
        .radius(radius::SM)
        .child(glyph(theme, arrow, TypeRole::Micro, ink).shrink_by(0.0))
        .child(theme.styled(label, style, ink).shrink_by(0.0))
}

/// A button that is only words, in the accent's colour.
pub fn link(theme: &Theme, key: String, label: &str, ink: ThemeColor) -> El {
    let style = theme.t.font_weight(TypeRole::Meta, MEDIUM);
    ring(theme, row())
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .shrink_by(0.0)
        .radius(radius::SM)
        .child(theme.styled(label, style, ink))
}

/// Nothing to see. It is another element for each text of a field, so each key puts off
/// saving what is typed until the typing rests.
pub fn saver(app: &AppState, card: CardId, which: Draft) -> Option<El> {
    let typed = app.card_panel(card)?.draft(which)?;
    let mut hash = DefaultHasher::new();
    typed.text.hash(&mut hash);
    Some(
        el().key(format!("save-{which:?}-{card}-{:x}", hash.finish()))
            .a11y_hidden()
            .on_mount(move |app: &mut AppState, tx: &mut Tx| app.save_card_text_soon(card, tx)),
    )
}
