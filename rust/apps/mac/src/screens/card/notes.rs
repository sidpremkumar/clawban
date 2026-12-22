//! The card's notes: a line of them until they are unfolded, then a field to write in.

use clawban_kit::tokens::{TypeRole, radius};
use rune::{El, TextEdit, Tx, col, el, text_input};

use super::Shown;
use super::parts::{disclosure, key, saver};
use super::state::Draft;
use crate::shell::state::AppState;

/// The most of folded notes that is shown.
const FOLDED: usize = 200;

pub fn view(shown: &Shown<'_>) -> El {
    let (app, theme) = (shown.app, shown.theme);
    let p = &theme.p;
    let card = shown.detail.card;
    let id = card.id;
    let is_open = app.card_panel(id).is_some_and(|panel| panel.notes_open);
    let head = disclosure(theme, key("notes", id), "Notes", is_open, p.text_dim).on_press(
        move |app: &mut AppState, tx: &mut Tx| {
            let is_open = &mut app.card_panel_mut(id).notes_open;
            *is_open = !*is_open;
            if !*is_open {
                app.end_card_draft(id, Draft::Notes, tx);
            }
        },
    );
    let section = col().w_full().gap(4.0);
    if !is_open {
        let says = if card.notes.is_empty() {
            "none".to_owned()
        } else {
            let head: String = card.notes.chars().take(FOLDED).collect();
            head.replace('\n', " ")
        };
        let says = theme
            .text(says, TypeRole::Meta, p.text_faint)
            .truncate()
            .grow(1.0)
            .min_w(0.0);
        return section.child(head.child(says));
    }
    let own = TextEdit::new(card.notes.clone());
    let typed = app.card_panel(id).and_then(|panel| panel.notes.as_ref());
    let edit = typed.unwrap_or(&own);
    let border = if edit.focused {
        p.focus_ring
    } else {
        p.hairline
    };
    let end = move |app: &mut AppState, tx: &mut Tx| app.end_card_draft(id, Draft::Notes, tx);
    let field = text_input(edit, theme.t.font(TypeRole::Body))
        .key(key("notes-text", id))
        .label("Card notes")
        .color(p.text.color())
        .placeholder("Add notes…", p.text_faint.color())
        .caret(p.accent.color(), p.accent.faded(0.35))
        .no_focus_ring()
        .w_full()
        .min_w(0.0)
        .min_h(theme.t.scaled(64.0))
        .max_h(theme.t.scaled(260.0))
        .on_edit(move |app: &mut AppState| app.card_draft(id, Draft::Notes))
        .on_focus_lost(end)
        .on_escape(move |app: &mut AppState, tx: &mut Tx| {
            end(app, tx);
            tx.focus(key("notes", id), true);
        });
    section
        .child(head)
        .child(
            el().w_full()
                .px(7.0)
                .py(5.0)
                .radius(radius::MD)
                .fill(p.canvas.color())
                .border(1.0, border.color())
                .child(field),
        )
        .children(saver(app, id, Draft::Notes))
}
