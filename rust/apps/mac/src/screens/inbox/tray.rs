//! The inbox over the captain's message box: a slim bar that opens into what waits.

use clawban_domain::inbox::InboxItem;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{SEMIBOLD, TypeRole};
use clawban_kit::ui::icons::{self, glyph};
use rune::{El, ScrollSpec, Tx, col, el};

use super::counts::RESOLVED_IN_TRAY;
use super::page::{Shown, chevron, fold, settled};
use crate::shell::state::AppState;

/// How tall the bar is at the usual text size.
const BAR: f32 = 28.0;
/// The least the open list gets.
const LEAST: f32 = 80.0;

pub fn bar_height(theme: &Theme) -> f32 {
    theme.t.scaled(BAR)
}

/// `None` on a board that has nothing in its inbox and no minion to put something there. `tallest` is how tall the open
/// list may get.
pub fn view(
    app: &AppState,
    theme: &Theme,
    shown: &Shown<'_>,
    width: f32,
    tallest: f32,
) -> Option<El> {
    let p = &theme.p;
    let is_open = app.inbox().is_some_and(|inbox| inbox.is_open);
    let waiting = shown.waiting.len();
    let has_resolved = !shown.items.resolved.is_empty();
    let toggle = |app: &mut AppState, _: &mut Tx| app.inbox_mut().is_open ^= true;
    let bar = match shown.items.bar_text(waiting) {
        Some(text) => {
            let blocks = shown.items.is_blocking(waiting);
            let (ink, sign) = if blocks {
                (p.text, p.amber_text)
            } else {
                (p.text_dim, p.text_dim)
            };
            let icon = if waiting > 0 {
                &icons::HAND_RAISED
            } else {
                &icons::TRAY
            };
            let weight = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
            let words = if blocks {
                theme.styled(&text, weight, ink)
            } else {
                theme.text(&text, TypeRole::Meta, ink)
            };
            let help = if is_open {
                "Hide the inbox"
            } else {
                "Show what the minion brought"
            };
            let arrow = if is_open {
                &icons::CHEVRON_DOWN
            } else {
                &icons::CHEVRON_UP
            };
            let bar = fold(theme, "inbox-tray", format!("Inbox: {text}"), is_open)
                .help(help)
                .child(glyph(theme, icon, TypeRole::Micro, sign))
                .child(words.grow(1.0))
                .child(glyph(theme, arrow, TypeRole::Micro, sign));
            if blocks {
                bar.fill(p.amber.faded(if p.dark { 0.10 } else { 0.08 }))
            } else {
                bar
            }
        }
        None if has_resolved => {
            let words = resolved_words(is_open);
            fold(theme, "inbox-tray", words.to_owned(), is_open)
                .child(chevron(theme, is_open))
                .child(theme.text(words, TypeRole::Meta, p.text_faint))
        }
        None => return None,
    };
    let bar = bar.px(12.0).min_h(bar_height(theme)).on_press(toggle);
    let list = is_open.then(|| {
        let inner = width - 20.0;
        // A bar that only says "Hide resolved" has them right under it.
        let is_all = shown.items.bar_text(waiting).is_none();
        col()
            .key("inbox-tray-list")
            .w_full()
            .gap(6.0)
            .px(10.0)
            .py(6.0)
            .max_h(tallest.max(LEAST))
            .scroll(ScrollSpec::default())
            .children(shown.agents(app, theme))
            .children(shown.rows(app, theme, &shown.items.open, inner))
            .children(recent(app, theme, &shown.items.resolved, is_all))
    });
    let rule = el().w_full().h(1.0).fill(p.hairline.color());
    let tray = col().key("inbox-dock").w_full().shrink_by(0.0);
    Some(tray.child(rule).child(bar).children(list))
}

/// The last few settled items, under a line that folds them unless they are `all` there is.
fn recent(app: &AppState, theme: &Theme, items: &[&InboxItem], is_all: bool) -> Option<El> {
    let is_open = is_all || app.inbox().is_some_and(|inbox| inbox.shows_resolved);
    let words = resolved_words(is_open);
    let heading = (!is_all).then(|| {
        fold(theme, "inbox-tray-resolved", words.to_owned(), is_open)
            .child(chevron(theme, is_open))
            .child(theme.text(words, TypeRole::Meta, theme.p.text_faint))
            .on_press(|app: &mut AppState, _: &mut Tx| {
                app.inbox_mut().shows_resolved ^= true;
            })
    });
    let shown = if is_open { RESOLVED_IN_TRAY } else { 0 };
    let rows = items
        .iter()
        .take(shown)
        .map(|item| settled(theme, item).key(format!("settled-{}", item.id)));
    (!items.is_empty()).then(|| col().w_full().gap(4.0).children(heading).children(rows))
}

const fn resolved_words(is_open: bool) -> &'static str {
    if is_open {
        "Hide resolved"
    } else {
        "Show resolved"
    }
}
