//! The list of an import sheet: rows with one highlighted, which Return imports and the arrow keys move.

use clawban_domain::card::agent::CardAgent;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::Chip;
use rune::{El, Key, KeyEvent, ScrollSpec, col, row};

/// Up is -1 and down is 1; any other key isn't for the list.
pub fn step(event: &KeyEvent) -> Option<isize> {
    match event.key {
        Key::Up => Some(-1),
        Key::Down => Some(1),
        _ => None,
    }
}

/// The row that is `step` from the highlighted one, stopping at the ends.
pub fn moved(rows: usize, current: Option<usize>, step: isize) -> Option<usize> {
    let last = rows.checked_sub(1)?;
    Some(current.unwrap_or(0).saturating_add_signed(step).min(last))
}

pub fn list(rows: impl IntoIterator<Item = El>) -> El {
    col()
        .key("import-list")
        .role("list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(col().w_full().gap(2.0).children(rows))
}

/// The same for rows that are [`choice_of`].
pub fn choices(rows: impl IntoIterator<Item = El>) -> El {
    list(rows).role("listbox")
}

/// A line where the rows would be.
pub fn words(theme: &Theme, words: &str) -> El {
    theme
        .text(words, TypeRole::Meta, theme.p.text_dim)
        .wrap()
        .py(8.0)
        .role("status")
}

/// What a thread is doing, and whether it is settled.
pub fn status(theme: &Theme, agent: &CardAgent) -> Vec<El> {
    let state = agent.display_state(false);
    let mut chip = Chip::new(&state);
    if agent.needs_input() {
        chip = chip.tint(theme.p.amber_text);
    } else if agent.status.is_active() {
        chip = chip.tint(theme.p.blue);
    }
    let settled = agent.settled.then(|| Chip::new("Settled").build(theme));
    settled.into_iter().chain([chip.build(theme)]).collect()
}

/// The frame of a row. One that takes the keyboard itself asks for its own ring: Rune draws the ring of anything inside
/// what has the keyboard, so here every row of a list would get it.
pub fn row_of(
    theme: &Theme,
    key: String,
    highlighted: bool,
    parts: impl IntoIterator<Item = El>,
) -> El {
    let p = &theme.p;
    let clear = p.selection_fill.with_alpha(0.0);
    let (fill, border) = if highlighted {
        (p.selection_fill, p.selection_border)
    } else {
        (clear, clear)
    };
    let framed = row()
        .key(key)
        .w_full()
        .center_y()
        .gap(8.0)
        .px(8.0)
        .py(6.0)
        .radius(radius::MD)
        .fill(fill.color())
        .border(1.0, border.color())
        .children(parts);
    if highlighted {
        framed
    } else {
        framed.hover_fill(p.ink().with_alpha(0.06).color())
    }
}

/// A row the arrow keys go to while the field above keeps the keyboard, which VoiceOver hears of as the one picked.
pub fn choice_of(
    theme: &Theme,
    key: String,
    highlighted: bool,
    parts: impl IntoIterator<Item = El>,
) -> El {
    row_of(theme, key, highlighted, parts)
        .role("option")
        .a11y_selected(highlighted)
}
