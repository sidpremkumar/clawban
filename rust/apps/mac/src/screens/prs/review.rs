//! The Review button: which pull requests it offers, what it says, and the picker behind it when there are several.

use clawban_domain::pr::link::repository;
use clawban_domain::pr::list::{PrItem, sort};
use clawban_domain::pr::status::{ShownState, shown_state};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, Field, mono_badge, rule};
use clawban_store::settings::PrTarget;
use rune::{Align, El, Key, KeyEvent, ScrollSpec, Side, Tx, col, el, memo, row};

use super::menu;
use super::parts::{Row, checks_dot, known_title, review_chip, state_mark};
use super::state::{Listing, Prs};
use crate::shell::kept::Made;
use crate::shell::open::default_pr_target;
use crate::shell::state::AppState;
use crate::shell::views::ring;

pub const BUTTON: &str = "prs-review";
const FIELD: &str = "prs-pick-filter";
/// A picker with more has a search field.
const COMPACT: usize = 5;
/// More aren't opened at once.
const OPEN_ALL: usize = 10;

/// Those to offer: open or a draft, most urgent first. Merged and closed ones are left out, and so are those nobody has
/// reported on.
pub fn reviewable(items: &[PrItem]) -> Vec<PrItem> {
    let is_open = |item: &&PrItem| {
        let state = shown_state((&item.pr, item.details.as_ref()));
        matches!(state, ShownState::Open | ShownState::Draft)
    };
    let mut kept: Vec<PrItem> = items.iter().filter(is_open).cloned().collect();
    sort(&mut kept);
    kept
}

/// "Review" for one, "Review 3" for several.
pub fn label(count: usize) -> String {
    if count > 1 {
        format!("Review {count}")
    } else {
        "Review".to_owned()
    }
}

/// Where a press goes, by Settings → "Open pull requests in".
pub fn help(items: &[PrItem], target: PrTarget) -> String {
    let [only] = items else {
        return format!("Choose which of {} open PRs to review", items.len());
    };
    let place = match target {
        PrTarget::Browser => "in the browser",
        PrTarget::LinearApp => "in Linear",
        PrTarget::DonzoCode => "in Donzo Code",
        PrTarget::Custom => "with your custom link (Settings)",
    };
    format!("Review PR #{} {place}", only.pr.number)
}

pub fn button(app: &AppState, theme: &Theme, items: &[PrItem]) -> Option<El> {
    if items.is_empty() {
        return None;
    }
    let target = app.settings().links.pull_requests;
    let target = target
        .unwrap_or_else(|| default_pr_target((app.outside.has_handler)("linear://linear.app")));
    let help = help(items, target);
    let only = match items {
        [only] => Some(only.pr.url.clone()),
        _ => None,
    };
    let button = Button::secondary(label(items.len()))
        .key(BUTTON)
        .help(help)
        .on_press(move |app: &mut AppState, tx| match &only {
            Some(url) => app.open_pull_request_by_settings(url, tx),
            None => {
                let prs = app.prs_mut();
                prs.picking = !prs.picking;
            }
        });
    Some(button.build(theme))
}

/// "Review which PR?", under the button.
pub fn picker(prs: &Prs, look: &Made<Theme>, listing: &Made<Listing>) -> Option<El> {
    if !prs.picking {
        return None;
    }
    let theme: &Theme = look;
    let p = &theme.p;
    let items = &listing.to_review;
    let found = prs.picks(listing);
    let heading = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(
            theme
                .text("Review which PR?", TypeRole::Title, p.text)
                .role("heading"),
        )
        .child(mono_badge(theme, items.len().to_string(), None));
    let field = (items.len() > COMPACT).then(|| {
        Field::new("Filter pull requests", &prs.pick_query)
            .key(FIELD)
            .placeholder("Filter #number, title, repo…")
            .autofocus()
            .on_edit(|app: &mut AppState| &mut app.prs_mut().pick_query)
            .build(theme)
    });
    let rows = if found.is_empty() {
        row().w_full().center().py(14.0).child(theme.text(
            "No matching pull requests",
            TypeRole::Meta,
            p.text_faint,
        ))
    } else {
        col()
            .key("prs-pick-list")
            .w_full()
            .max_h(theme.t.scaled(340.0))
            .scroll(ScrollSpec::default())
            .child(
                col()
                    .w_full()
                    .gap(2.0)
                    .children(found.iter().map(|Row { key, item }| {
                        memo(key, (found.revision, look.revision), || {
                            #[cfg(test)]
                            prs.lists.built.set(prs.lists.built.get() + 1);
                            choice(theme, item)
                        })
                    })),
            )
    };
    let all = match found.len() {
        0 | 1 => None,
        count if count <= OPEN_ALL => Some(
            Button::primary(format!("Open all {count}"))
                .key("prs-open-all")
                .on_press(move |app: &mut AppState, tx| {
                    let urls: Vec<String> =
                        found.iter().map(|row| row.item.pr.url.clone()).collect();
                    app.review_pulls(&urls, tx);
                })
                .build(theme),
        ),
        count => Some(theme.text(format!("{count} open PRs"), TypeRole::Mono, p.text_faint)),
    };
    let panel = col()
        .key("prs-picker")
        .role("dialog")
        .label("Review which PR?")
        .w(theme.t.scaled(420.0))
        .gap(6.0)
        .padding(10.0)
        .radius(radius::LG)
        .clip_soft(0.0)
        .fill(p.column.color())
        .border(1.0, p.hairline_strong.color())
        .shadow(8.0, 24.0, p.shadow(0.35))
        .on_key(|app: &mut AppState, ev: &KeyEvent, tx| {
            let is_escape = ev.key == Key::Escape;
            if is_escape {
                app.close_pull_picker();
                tx.focus(BUTTON, true);
            }
            is_escape
        })
        .child(heading)
        .children(field)
        .child(rows)
        .child(rule(theme))
        .child(row().w_full().child(el().grow(1.0)).children(all));
    Some(
        panel
            .anchored(BUTTON, Side::Bottom, Align::End, 6.0)
            .raise()
            .modal(true, AppState::close_pull_picker),
    )
}

fn choice(theme: &Theme, item: &PrItem) -> El {
    let p = &theme.p;
    let details = item.details.as_ref();
    let state = shown_state((&item.pr, details));
    let number = item.pr.number;
    let repo = repository(&item.pr).unwrap_or_default();
    let title = known_title(details);
    let (url, menu_url) = (item.pr.url.clone(), item.pr.url.clone());
    let spoken = match title {
        Some(title) => format!("Review #{number}, {title}, {repo}"),
        None => format!("Review #{number}, {repo}"),
    };
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(1.0)
        .child(
            row()
                .w_full()
                .gap(5.0)
                .child(
                    theme
                        .strong(format!("#{number}"), TypeRole::Mono, p.text_dim)
                        .shrink_by(0.0),
                )
                .children(title.map(|title| {
                    theme
                        .text(title, TypeRole::Body, p.text)
                        .truncate()
                        .shrink()
                        .min_w(0.0)
                })),
        )
        .child(theme.text(repo, TypeRole::Mono, p.text_faint).truncate());
    let review = details
        .filter(|_| state == ShownState::Open)
        .and_then(|d| review_chip(theme, d.review));
    ring(theme, row())
        .role("button")
        .label(spoken)
        .help(item.pr.url.clone())
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            app.review_pulls(std::slice::from_ref(&url), tx);
        })
        .on_secondary_press(move |app: &mut AppState, at, tx: &mut Tx| {
            menu::open(app, number, &menu_url, at, tx);
        })
        .w_full()
        .shrink_by(0.0)
        .center_y()
        .gap(7.0)
        .px(8.0)
        .py(5.0)
        .radius(radius::MD)
        .hover_fill(p.ink().faded(0.06))
        .child(state_mark(theme, state))
        .child(words)
        .children(review)
        .children(details.map(|d| checks_dot(theme, d.checks)))
        .child(glyph(
            theme,
            &icons::ARROW_UP_RIGHT,
            TypeRole::Micro,
            p.text_faint,
        ))
}
