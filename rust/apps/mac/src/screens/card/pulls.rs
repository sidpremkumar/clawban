//! The card's pull requests. A few are plain rows; many get a filter, a search and a list that scrolls and is built a
//! piece at a time.

#[cfg(test)]
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Weak};

use clawban_domain::ids::CardId;
use clawban_domain::pr::link::repository;
use clawban_domain::pr::list::{
    Counts, PrFilter, PrItem, deduplicated, has_multiple_repos, sort, visible,
};
use clawban_domain::pr::status::{ShownState, shown_state};
use clawban_domain::pr::{PrChecks, PrDetails, PullRequestRef};
use clawban_engine::query::View;
use clawban_kit::effects::spinner;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{MEDIUM, TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, Chip, Field, mono_badge};
use rune::{El, PointerPress, ScrollSpec, TextEdit, Tx, col, el, memo, row};

use super::Shown;
use super::parts::{key, link, note, well};
use super::state::{Pulls, WINDOW};
use crate::screens::ScreenStates;
use crate::screens::board::agents::Agents;
use crate::screens::prs::kept::{Kept, Made};
use crate::screens::prs::parts::Row;
use crate::screens::prs::{advice, menu, parts};
use crate::shell::state::AppState;
use crate::shell::views::ring;

/// More than this many get a search and filters.
const FEW: usize = 5;

/// What was made of the pull requests of the card on show last.
#[derive(Default)]
pub struct Lists {
    all: Kept<Sources, Listed>,
    found: Kept<Narrowed, Vec<Row>>,
    /// How many rows were built.
    #[cfg(test)]
    pub built: Cell<usize>,
}

/// What a card's list is put together from.
struct Sources {
    /// The boards and cards as they were. Kept alive by the engine only, for as long as they are the newest.
    view: Weak<View>,
    card: CardId,
    /// As GitHub last told of them.
    read: Option<Rc<[PrDetails]>>,
}

impl PartialEq for Sources {
    fn eq(&self, other: &Self) -> bool {
        Weak::ptr_eq(&self.view, &other.view) && self.card == other.card && self.read == other.read
    }
}

/// All of a card's pull requests, most urgent first.
struct Listed {
    items: Vec<PrItem>,
    counts: Counts,
    has_repos: bool,
}

/// What the rows on show are made from.
struct Narrowed {
    /// Of the card's list.
    revision: u64,
    filter: PrFilter,
    query: String,
    /// Not which rows there are, but how they are drawn: one is only built again for another list.
    theme: Rc<Theme>,
}

impl PartialEq for Narrowed {
    fn eq(&self, other: &Self) -> bool {
        self.revision == other.revision
            && self.filter == other.filter
            && self.query == other.query
            && Rc::ptr_eq(&self.theme, &other.theme)
    }
}

impl Lists {
    /// How often each was made: the card's list, and what the filter and the search keep of it.
    #[cfg(test)]
    pub fn counts(&self) -> [u64; 2] {
        [self.all.count(), self.found.count()]
    }
}

pub fn init(states: &mut ScreenStates) {
    states.insert(Lists::default());
}

/// The card's pull requests with what GitHub says about them.
fn listed(card: CardId, pulls: &[PullRequestRef], read: &[PrDetails]) -> Listed {
    let all = deduplicated(pulls.to_vec());
    let has_repos = has_multiple_repos(&all);
    let read: HashMap<&str, &PrDetails> = read.iter().map(|d| (d.url.as_str(), d)).collect();
    let mut items: Vec<_> = all
        .into_iter()
        .map(|pr| PrItem {
            card,
            details: read.get(pr.url.as_str()).map(|d| (*d).clone()),
            pr,
        })
        .collect();
    sort(&mut items);
    Listed {
        counts: Counts::of(&items),
        items,
        has_repos,
    }
}

/// How tall the list is, in points before the text size: the same for ten pull requests as for five hundred.
#[expect(clippy::cast_precision_loss, reason = "a few hundred rows")]
pub fn list_height(rows: usize, is_wide: bool) -> f32 {
    let (row, most) = if is_wide {
        (31.0, 400.0)
    } else {
        (42.0, 228.0)
    };
    (rows.max(1) as f32 * row + 8.0).min(most)
}

/// The rows to build now, and how many wait behind "Show more".
pub fn window<T>(rows: &[T], limit: usize) -> (&[T], usize) {
    let shown = rows.len().min(limit);
    (&rows[..shown], rows.len() - shown)
}

pub fn view(shown: &Shown<'_>) -> Option<El> {
    let (app, theme) = (shown.app, shown.theme);
    let id = shown.detail.card.id;
    // The engine may have newer boards than the panel is drawn from. The list and what it is kept by are of the same ones.
    let data = app.view()?;
    let pulls = &data.card(id)?.agent.as_ref()?.pull_requests;
    if pulls.is_empty() {
        return None;
    }
    let lists = app.screens.get::<Lists>()?;
    let read = app.agents().map(|agents| Rc::clone(&agents.pulls));
    let sources = Sources {
        view: Arc::downgrade(&data),
        card: id,
        read: read.clone(),
    };
    let all = lists.all.get(sources, || {
        listed(id, pulls, read.as_deref().unwrap_or(&[]))
    });
    let (items, counts) = (&all.items, &all.counts);
    let own = Pulls::default();
    let state = app.card_panel(id).map_or(&own, |panel| &panel.pulls);
    let filter = if counts.get(state.filter) > 0 {
        state.filter
    } else {
        PrFilter::All
    };
    let query = state.query.text.trim();
    let narrowed = Narrowed {
        revision: all.revision,
        filter,
        query: query.to_owned(),
        theme: app.theme(),
    };
    let found = lists.found.get(narrowed, || {
        Row::all("card-pr-row", visible(items, filter, query))
    });
    let is_large = items.len() > FEW;
    let mut section = col()
        .w_full()
        .gap(6.0)
        .child(reads(id))
        .child(head(shown, counts, state.wide, is_large));
    if is_large {
        section = section
            .child(search(theme, id, &state.query))
            .child(filters(theme, id, counts, filter));
    }
    let is_narrowed = filter != PrFilter::All || !query.is_empty();
    section = section.child(list(shown, &found, state, all.has_repos, is_narrowed));
    if is_large && is_narrowed && !found.is_empty() {
        let says = format!("Showing {} of {}", found.len(), items.len());
        section = section.child(
            row()
                .w_full()
                .px(2.0)
                .child(theme.text(says, TypeRole::Meta, theme.p.text_faint))
                .child(el().grow(1.0))
                .child(resets(theme, id, "Reset")),
        );
    }
    let trouble = app.agents().and_then(Agents::github_trouble);
    let hint = trouble.map(|why| advice(app, &why));
    Some(section.children(hint.map(|says| {
        note(theme, &icons::ALERT_CIRCLE_FILL, says, theme.p.amber_text).role("status")
    })))
}

/// Nothing to see. Opening a card reads its agent and pull requests again.
fn reads(id: CardId) -> El {
    el().key(key("reads", id))
        .a11y_hidden()
        .on_mount(move |app: &mut AppState, tx: &mut Tx| app.refresh_agent(id, tx))
}

fn head(shown: &Shown<'_>, counts: &Counts, is_wide: bool, is_large: bool) -> El {
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let p = &theme.p;
    let many = counts.all > 1;
    let title = if many {
        "Pull requests"
    } else {
        "Pull request"
    };
    let summary = many.then(|| counts.summary()).filter(|s| !s.is_empty());
    let is_reading = shown.app.agents().is_some_and(|a| a.reading == Some(id));
    let (label, icon) = if is_wide {
        ("Compact pull request list", &icons::CHEVRON_UP)
    } else {
        ("Expand pull request list", &icons::CHEVRON_DOWN)
    };
    let widens = is_large.then(|| {
        Button::icon(icon, label)
            .key(key("prs-wide", id))
            .help(label)
            .on_press(move |app: &mut AppState, _: &mut Tx| {
                let pulls = &mut app.card_panel_mut(id).pulls;
                pulls.wide = !pulls.wide;
            })
            .build(theme)
            .expanded(is_wide)
    });
    row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(glyph(
            theme,
            &icons::PULL_REQUEST,
            TypeRole::Micro,
            p.text_dim,
        ))
        .child(
            theme
                .strong(title, TypeRole::Meta, p.text_dim)
                .role("heading")
                .shrink_by(0.0),
        )
        .children(many.then(|| mono_badge(theme, counts.all.to_string(), None).shrink_by(0.0)))
        .children(summary.map(|says| {
            theme
                .text(says, TypeRole::Mono, p.text_faint)
                .truncate()
                .shrink()
                .min_w(0.0)
        }))
        .child(el().grow(1.0).min_w(4.0))
        .children(is_reading.then(|| {
            spinner(p.text_dim.color(), theme.t.scaled(9.0), 1.5)
                .role("status")
                .label("Reading pull requests")
        }))
        .children(widens)
}

/// What the user typed or picked changed, so the list starts from its top again.
fn narrowed(app: &mut AppState, id: CardId, change: impl FnOnce(&mut Pulls)) {
    let pulls = &mut app.card_panel_mut(id).pulls;
    change(pulls);
    pulls.limit = WINDOW;
}

fn search(theme: &Theme, id: CardId, query: &TextEdit) -> El {
    let p = &theme.p;
    let field = Field::new("Filter pull requests", query)
        .key(key("prs-query", id))
        .placeholder("Filter #number, title, repo…")
        .role(TypeRole::Meta)
        .on_edit(move |app: &mut AppState| &mut app.card_panel_mut(id).pulls.query)
        .build(theme);
    let clear = (!query.text.is_empty()).then(|| {
        Button::icon(&icons::XMARK_CIRCLE_FILL, "Clear search")
            .key(key("prs-clear", id))
            .help("Clear search")
            .on_press(move |app: &mut AppState, _: &mut Tx| {
                narrowed(app, id, |pulls| pulls.query = TextEdit::default());
            })
            .build(theme)
    });
    row()
        .w_full()
        .center_y()
        .gap(5.0)
        .child(glyph(theme, &icons::SEARCH, TypeRole::Micro, p.text_faint))
        .child(field.grow(1.0).min_w(0.0))
        .children(clear)
}

fn filters(theme: &Theme, id: CardId, counts: &Counts, picked: PrFilter) -> El {
    let chips = counts.card_filters().into_iter().map(|filter| {
        let says = format!("{} {}", filter.title(), counts.get(filter));
        let is_on = filter == picked;
        let chip = Chip::new(says.clone());
        let chip = if is_on {
            chip.tint(parts::tint(theme, filter))
        } else {
            chip
        };
        ring(theme, row())
            .key(key(&format!("prs-{filter:?}").to_lowercase(), id))
            .role("radio")
            .label(says)
            .checked(is_on)
            .focusable(true)
            .press_on_return()
            .radius(radius::SM)
            .on_press(move |app: &mut AppState, _: &mut Tx| {
                narrowed(app, id, |pulls| pulls.filter = filter);
            })
            .child(chip.build(theme).a11y_hidden())
    });
    row()
        .w_full()
        .role("radiogroup")
        .label("Which pull requests")
        .flex_wrap()
        .gap(4.0)
        .children(chips)
}

fn resets(theme: &Theme, id: CardId, label: &str) -> El {
    link(theme, key("prs-reset", id), label, theme.p.accent).on_press(
        move |app: &mut AppState, _: &mut Tx| {
            narrowed(app, id, |pulls| {
                (pulls.filter, pulls.query) = (PrFilter::All, TextEdit::default());
            });
        },
    )
}

fn list(
    shown: &Shown<'_>,
    found: &Made<Vec<Row>>,
    state: &Pulls,
    has_repos: bool,
    is_narrowed: bool,
) -> El {
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let p = &theme.p;
    let frame = well(theme);
    if found.is_empty() {
        let none = theme.text("No matching pull requests", TypeRole::Meta, p.text_faint);
        let clear = is_narrowed.then(|| resets(theme, id, "Clear filter"));
        return frame
            .center()
            .gap(5.0)
            .py(16.0)
            .child(none.role("status"))
            .children(clear);
    }
    let (rows, hidden) = window(found, state.limit);
    let lines = rows.iter().enumerate().flat_map(|(at, Row { key, item })| {
        let between = (at > 0).then(|| line(theme));
        // Whether there are several repos goes with the list, which is another one when the theme is.
        let entry = memo(key, (found.revision, state.wide), || {
            #[cfg(test)]
            if let Some(lists) = shown.app.screens.get::<Lists>() {
                lists.built.set(lists.built.get() + 1);
            }
            entry(theme, item, state.wide, has_repos)
        });
        [between, Some(entry)]
    });
    let rows = col()
        .w_full()
        .shrink_by(0.0)
        .padding(3.0)
        .children(lines.flatten())
        .children((hidden > 0).then(|| more(theme, id, hidden)));
    let scrolls_over = if state.wide { 10 } else { 4 };
    if found.len() <= scrolls_over {
        return frame.child(rows);
    }
    let height = theme.t.scaled(list_height(found.len(), state.wide));
    frame.child(
        col()
            .key(key("prs-list", id))
            .w_full()
            .h(height)
            .scroll(ScrollSpec::default())
            .child(rows),
    )
}

fn line(theme: &Theme) -> El {
    el().w_full()
        .px(8.0)
        .a11y_hidden()
        .shrink_by(0.0)
        .child(el().w_full().h(0.5).fill(theme.p.hairline.faded(0.45)))
}

fn more(theme: &Theme, id: CardId, hidden: usize) -> El {
    let next = hidden.min(WINDOW);
    let is_last = next == hidden;
    let says = if is_last {
        format!("Show {next} more")
    } else {
        format!("Show {next} more ({hidden} hidden)")
    };
    let grows = move |by: usize| {
        move |app: &mut AppState, _: &mut Tx| {
            app.card_panel_mut(id).pulls.limit += by;
        }
    };
    let all = (!is_last).then(|| {
        link(theme, key("prs-all", id), "Show all", theme.p.accent).on_press(grows(hidden))
    });
    row()
        .w_full()
        .px(8.0)
        .py(5.0)
        .gap(8.0)
        .child(link(theme, key("prs-more", id), &says, theme.p.text_dim).on_press(grows(next)))
        .child(el().grow(1.0))
        .children(all)
}

/// "trails" of `acme/trails`.
fn short(repo: &str) -> &str {
    repo.rsplit('/').next().unwrap_or(repo)
}

/// What is known about it besides its title.
fn extras(theme: &Theme, item: &PrItem, state: ShownState, is_wide: bool) -> Vec<El> {
    let p = &theme.p;
    let Some(d) = &item.details else {
        return Vec::new();
    };
    let has_checks = state.is_live() && d.checks != PrChecks::None;
    let checks = has_checks.then(|| parts::checks_dot(theme, d.checks));
    let chips = (state == ShownState::Open).then(|| {
        let queue = parts::queue_chip(theme, d);
        let review = parts::review_chip(theme, d.review);
        [queue, review, parts::auto_merge_chip(theme, d)]
    });
    let chips = chips.into_iter().flatten().flatten();
    let chips = chips.map(|chip| chip.shrink_by(0.0));
    let mut extras = Vec::new();
    if is_wide {
        extras.extend(chips);
        extras.extend(checks);
    } else {
        extras.extend(checks);
        extras.extend(chips);
        if state == ShownState::Draft {
            extras.push(theme.text("Draft", TypeRole::Micro, p.text_faint));
        }
    }
    let size = d.additions.zip(d.deletions);
    extras.extend(size.map(|(added, removed)| parts::size(theme, added, removed)));
    extras
}

fn entry(theme: &Theme, item: &PrItem, is_wide: bool, has_repos: bool) -> El {
    let p = &theme.p;
    let details = item.details.as_ref();
    let state = shown_state((&item.pr, details));
    let repo = repository(&item.pr);
    let own_title = parts::known_title(details);
    let title = own_title
        .map(str::to_owned)
        .or_else(|| repo.clone())
        .unwrap_or_else(|| item.pr.url.clone());
    let (number, url) = (item.pr.number, item.pr.url.clone());
    let label = format!(
        "#{number}, {title}, {}",
        parts::drawn(state).label().to_lowercase()
    );
    let (weight, ink) = if state.is_live() {
        (MEDIUM, p.text)
    } else {
        (clawban_kit::tokens::REGULAR, p.text_dim)
    };
    let name = theme
        .styled(&title, theme.t.font_weight(TypeRole::Body, weight), ink)
        .truncate()
        .min_w(0.0);
    let repo = repo.filter(|_| has_repos && own_title.is_some());
    let repo = repo.map(|repo| {
        theme
            .text(short(&repo), TypeRole::Mono, p.text_faint)
            .truncate()
            .shrink()
            .min_w(0.0)
    });
    let extras = extras(theme, item, state, is_wide);
    let first = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(parts::state_mark(theme, state).shrink_by(0.0))
        .child(
            theme
                .strong(format!("#{number}"), TypeRole::Mono, p.text_dim)
                .shrink_by(0.0),
        );
    let content = if is_wide {
        first.child(name.grow(1.0)).children(repo).children(extras)
    } else {
        let has_more = !extras.is_empty() || repo.is_some();
        let second = has_more.then(|| {
            row()
                .w_full()
                .center_y()
                .gap(5.0)
                .pl(20.0)
                .children(extras)
                .children(repo)
        });
        col()
            .w_full()
            .gap(3.0)
            .child(first.child(name.shrink()))
            .children(second)
    };
    let (opens, about, copied) = (url.clone(), url.clone(), url.clone());
    let button = ring(theme, col())
        .key(format!("card-pr-{url}"))
        .role("link")
        .label(label)
        .help(tooltip(item, state, &title))
        .focusable(true)
        .press_on_return()
        .grow(1.0)
        .min_w(0.0)
        .radius(radius::SM)
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            app.open_pull_request_by_settings(&opens, tx);
        })
        .on_secondary_press(move |app: &mut AppState, at: PointerPress, tx: &mut Tx| {
            menu::open(app, number, &about, at, tx);
        })
        .child(content);
    let copy = Button::icon(&icons::LINK, "Copy PR link")
        .key(format!("card-pr-copy-{url}"))
        .help("Copy PR link")
        .on_press(move |_: &mut AppState, tx: &mut Tx| tx.copy(copied.clone()));
    row()
        .w_full()
        .shrink_by(0.0)
        .center_y()
        .gap(6.0)
        .px(8.0)
        .py(if is_wide { 4.5 } else { 5.5 })
        .radius(radius::MD)
        .hover_fill(p.ink().faded(0.05))
        .child(button)
        .child(copy.build(theme))
}

fn tooltip(item: &PrItem, state: ShownState, title: &str) -> String {
    let mut name = parts::drawn(state).label().to_owned();
    let branch = item.details.as_ref().and_then(|d| d.head_ref_name.clone());
    if let Some(branch) = branch.filter(|branch| !branch.is_empty()) {
        name = format!("{name} · {branch}");
    }
    format!("#{} {title}\n{name}\n{}", item.pr.number, item.pr.url)
}
