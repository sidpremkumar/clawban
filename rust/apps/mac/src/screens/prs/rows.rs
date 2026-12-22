//! The list itself: a heading for each repo, and a row for each pull request.

use clawban_domain::ids::CardId;
use clawban_domain::pr::link;
use clawban_domain::pr::list::{PrFilter, PrItem};
use clawban_domain::pr::status::{ShownState, shown_state};
use clawban_engine::query::View;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{MEDIUM, REGULAR, TypeRole, radius};
use clawban_kit::ui::Button;
use clawban_kit::ui::icons::{self, glyph};
use rune::{El, Key, KeyEvent, ScrollSpec, Tx, col, memo, row};
use std::time::Duration;

use super::menu;
use super::parts::{self, Row, known_title, label_chip, state_mark};
use super::state::{LIST, Listing, NO_CARD, Prs, ROW, STEP, Section};
use crate::shell::kept::Made;
use crate::shell::state::AppState;
use crate::shell::views::ring;

/// How long the pointer rests on a row before its card shows, and is away before it goes.
const HOVER: (Duration, Duration) = (Duration::from_millis(450), Duration::from_millis(180));
/// The most labels a row shows.
const LABELS: usize = 3;

pub fn row_key(url: &str) -> String {
    format!("{ROW}-{url}")
}

/// The repos and their rows, as many as the user asked for.
pub fn list(app: &AppState, look: &Made<Theme>, prs: &Prs, listing: &Made<Listing>) -> El {
    let theme: &Theme = look;
    let p = &theme.p;
    let view = app.view();
    let (sections, limit) = (&listing.sections, prs.limit.max(STEP));
    let total: usize = sections.iter().map(|section| section.rows.len()).sum();
    let mut rows = col().w_full().gap(2.0).px(16.0).pt(4.0).pb(24.0);
    let (mut index, mut current) = (0, String::new());
    for section in sections {
        if index >= limit && !section.rows.is_empty() {
            break;
        }
        rows = rows.child(heading(theme, section));
        if section.rows.is_empty() {
            rows = rows.child(
                theme
                    .text(nothing(prs.filter), TypeRole::Meta, p.text_faint)
                    .px(8.0)
                    .py(6.0),
            );
        }
        for Row { key, item } in &section.rows {
            if index >= limit {
                break;
            }
            let is_picked = index == prs.at;
            if is_picked {
                current = key.to_string();
            }
            // A row also reads its card's title, and the listing is another one when the cards are.
            let version = (listing.revision, look.revision, index, is_picked);
            rows = rows.child(memo(key, version, || {
                #[cfg(test)]
                prs.lists.built.set(prs.lists.built.get() + 1);
                entry(theme, view.as_deref(), item, (index, is_picked))
            }));
            index += 1;
        }
        if section.is_cut && index < limit {
            let words = "GitHub has more open pull requests in this repo than Clawban reads.";
            rows = rows.child(
                theme
                    .text(words, TypeRole::Meta, p.text_faint)
                    .wrap()
                    .px(8.0)
                    .py(4.0),
            );
        }
    }
    if total > limit {
        rows = rows.child(more(theme, total, limit));
    }
    col()
        .key(LIST)
        .role("listbox")
        .label("Pull requests")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .focusable(true)
        .no_focus_ring()
        .active_descendant(current)
        .on_key(keys)
        .scroll(ScrollSpec::default())
        .child(rows)
}

/// What a repo says when the filter keeps none of its pull requests.
const fn nothing(filter: PrFilter) -> &'static str {
    match filter {
        PrFilter::Open | PrFilter::All => "No open pull requests.",
        PrFilter::NeedsReview | PrFilter::Failing | PrFilter::Merged | PrFilter::Closed => {
            "Nothing here."
        }
    }
}

fn keys(app: &mut AppState, event: &KeyEvent, tx: &mut Tx) -> bool {
    let urls = app.listed_urls();
    let last = urls.len().saturating_sub(1);
    let at = app.prs().map_or(0, |prs| prs.at).min(last);
    let is_plain = !event.mods.cmd && !event.mods.ctrl && !event.mods.alt;
    let to = match &event.key {
        Key::Up if is_plain => at.saturating_sub(1),
        Key::Down if is_plain => (at + 1).min(last),
        Key::Home if is_plain => 0,
        Key::End if is_plain => last,
        Key::Enter if is_plain && !urls.is_empty() && tx.focused() == Some(LIST) => {
            app.open_pull_request_by_settings(&urls[at], tx);
            return true;
        }
        Key::Command('c') if !urls.is_empty() => {
            tx.copy(urls[at].clone());
            return true;
        }
        _ => return false,
    };
    app.prs_mut().at = to;
    if let Some(url) = urls.get(to) {
        tx.scroll_into_view_in(LIST, row_key(url));
    }
    true
}

fn heading(theme: &Theme, section: &Section) -> El {
    let p = &theme.p;
    let count = section.rows.len();
    row()
        .w_full()
        .center_y()
        .gap(6.0)
        .px(8.0)
        .pt(12.0)
        .pb(4.0)
        .role("heading")
        .label(format!("{}, {count}", section.repo))
        .child(
            theme
                .strong(&section.repo, TypeRole::Meta, p.text_dim)
                .truncate()
                .shrink()
                .min_w(0.0)
                .a11y_hidden(),
        )
        .child(
            theme
                .text(count.to_string(), TypeRole::Mono, p.text_faint)
                .a11y_hidden(),
        )
}

fn more(theme: &Theme, total: usize, limit: usize) -> El {
    let hidden = total - limit;
    let next = hidden.min(STEP);
    let show = Button::secondary(format!("Show {next} more"))
        .key("prs-more")
        .leading(&icons::CHEVRON_DOWN)
        .on_press(|app: &mut AppState, _| app.prs_mut().limit += STEP);
    let all = (hidden > next).then(|| {
        Button::secondary(format!("Show all {total}"))
            .key("prs-all")
            .on_press(move |app: &mut AppState, _| app.prs_mut().limit = total)
            .build(theme)
    });
    row()
        .w_full()
        .center()
        .gap(8.0)
        .pt(10.0)
        .child(show.build(theme))
        .children(all)
}

/// The words a screen reader says for a row.
fn spoken(item: &PrItem, state: ShownState) -> String {
    let details = item.details.as_ref();
    let mut said = vec![format!("Pull request #{}", item.pr.number)];
    said.extend(known_title(details).map(str::to_owned));
    said.push(parts::drawn(state).label().to_owned());
    if let Some(d) = details.filter(|_| state.is_live()) {
        said.push(parts::checks_words(d.checks).to_owned());
    }
    said.join(", ")
}

fn entry(
    theme: &Theme,
    view: Option<&View>,
    item: &PrItem,
    (index, is_picked): (usize, bool),
) -> El {
    let p = &theme.p;
    let details = item.details.as_ref();
    let state = shown_state((&item.pr, details));
    let title = known_title(details)
        .map(str::to_owned)
        .or_else(|| link::repository(&item.pr))
        .unwrap_or_else(|| item.pr.url.clone());
    let (ink, weight) = if state.is_live() {
        (p.text, MEDIUM)
    } else {
        (p.text_dim, REGULAR)
    };
    let number = item.pr.number;
    let mut facts: Vec<El> = Vec::new();
    let card = view
        .and_then(|view| view.card(item.card))
        .filter(|_| item.card != NO_CARD);
    if let Some(card) = card {
        facts.push(card_link(theme, card.id, &item.pr.url, &card.title));
    }
    let labels = details.map_or(&[][..], |details| &details.labels);
    facts.extend(labels.iter().take(LABELS).map(|l| label_chip(theme, l)));
    if labels.len() > LABELS {
        let rest = &labels[LABELS..];
        let names: Vec<&str> = rest.iter().map(|label| label.name.as_str()).collect();
        let rest = theme.text(format!("+{}", rest.len()), TypeRole::Micro, p.text_faint);
        facts.push(rest.shrink_by(0.0).help(names.join(", ")));
    }
    if let Some(details) = details {
        facts.extend(parts::facts(theme, details, state));
    }
    let url = &item.pr.url;
    let copied = url.clone();
    let copy = Button::icon(&icons::LINK, "Copy PR link")
        .key(format!("pr-copy-{url}"))
        .on_press(move |_: &mut AppState, tx| tx.copy(copied.clone()));
    let (opened, menu_url, rested) = (url.clone(), url.clone(), url.clone());
    let face = ring(theme, row())
        .role("option")
        .label(spoken(item, state))
        .checked(is_picked)
        .w_full()
        .shrink_by(0.0)
        .center_y()
        .gap(7.0)
        .px(8.0)
        .py(4.0)
        .radius(radius::MD)
        .hover_delays(HOVER.0, HOVER.1)
        .on_hover_change(move |app: &mut AppState, is_on: bool, tx: &mut Tx| {
            app.point_at_pull(&rested, is_on, tx);
        })
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            app.prs_mut().at = index;
            app.open_pull_request_by_settings(&opened, tx);
        })
        .on_secondary_press(move |app: &mut AppState, at, tx: &mut Tx| {
            app.prs_mut().at = index;
            menu::open(app, number, &menu_url, at, tx);
        })
        .child(state_mark(theme, state))
        .child(
            theme
                .strong(format!("#{number}"), TypeRole::Mono, p.text_dim)
                .shrink_by(0.0),
        )
        .child(
            theme
                .styled(title, theme.t.font_weight(TypeRole::Body, weight), ink)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .children(facts)
        .child(copy.build(theme))
        .child(glyph(
            theme,
            &icons::ARROW_UP_RIGHT,
            TypeRole::Micro,
            p.text_faint,
        ));
    if is_picked {
        face.fill(p.selection_fill.color())
            .border(1.0, p.selection_border.color())
    } else {
        face.border(1.0, rune::Color::TRANSPARENT)
            .hover_fill(p.ink().faded(0.05))
    }
}

/// The card whose agent opened it.
fn card_link(theme: &Theme, id: CardId, url: &str, title: &str) -> El {
    let p = &theme.p;
    ring(theme, row())
        .key(format!("pr-card-{url}"))
        .role("button")
        .label(format!("Show the card {title}"))
        .help(format!("Show the card: {title}"))
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.show_pull_card(id, tx))
        .shrink()
        .min_w(40.0)
        .max_w(theme.t.scaled(220.0))
        .center_y()
        .gap(4.0)
        .px(4.0)
        .py(2.0)
        .radius(radius::SM)
        .hover_fill(p.ink().faded(0.06))
        .child(glyph(theme, &icons::BOARD, TypeRole::Micro, p.text_faint).shrink_by(0.0))
        .child(
            theme
                .text(title, TypeRole::Meta, p.text_faint)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
}
