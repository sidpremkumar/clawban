//! Pull requests: the open ones of every board's repo and those agents opened, with what GitHub says about them.
//! Clawban reads them through the `gh` CLI and changes none.

mod fixtures;
pub mod github;
#[cfg(test)]
mod goldens;
mod hover;
mod menu;
pub mod parts;
mod review;
mod rows;
mod scenes;
mod state;
#[cfg(test)]
mod tests;

use clawban_domain::pr::list::{Counts, PrFilter, PrItem};
use clawban_domain::time::{Span, Timestamp};
use clawban_engine::events::Change;
use clawban_integrations::linear::dates::LocalTime;
use clawban_kit::effects::spinner;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{
    Button, Chip, EmptyState, ErrorState, Field, LoadingState, workspace_header,
};
use rune::{Cx, El, LiveRegion, TextEdit, Tx, col, el, row};

use super::Screen;
use crate::platform::zone::SystemZone;
use crate::shell::route::Route;
use crate::shell::state::AppState;
use crate::shell::views::ring;
use github::Trouble;
use state::{FIELD, LIST, Listed, Prs, STEP};

const ROOT: &str = "prs-screen";

/// The tabs, in the order of a board's pull request panel.
const FILTERS: [PrFilter; 6] = [
    PrFilter::Open,
    PrFilter::NeedsReview,
    PrFilter::Failing,
    PrFilter::Merged,
    PrFilter::Closed,
    PrFilter::All,
];

pub const SCREEN: Screen = Screen {
    init: |states| states.insert(Prs::default()),
    on_change: |app, change, _| {
        if matches!(change, Change::PullsChanged(_)) {
            app.know_pulls();
        }
    },
    scenes: scenes::ALL,
    ..Screen::new(Route::Prs, ("prs", "Pull requests"), view)
};

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    let root = col()
        .key(ROOT)
        .w_full()
        .h_full()
        .fill(theme.p.canvas.color())
        .on_mount(|app: &mut AppState, tx: &mut Tx| {
            app.open_pulls(tx);
            tx.focus_when_shown(LIST, false);
        });
    let Some(prs) = app.prs() else { return root };
    let all = app.all_pulls();
    let items: Vec<PrItem> = all.iter().map(|pr| pr.item.clone()).collect();
    let counts = Counts::of(&items);
    let to_review = app.pulls_to_review(&all);
    let sections = app.pull_sections(&all);
    let trouble = prs.read.as_ref().and_then(|read| read.trouble.as_ref());
    let is_empty = sections.iter().all(|section| section.items.is_empty());
    let is_narrowed = !prs.query.text.trim().is_empty() || prs.filter != PrFilter::Open;

    let mut body = el().w_full().grow(1.0).min_h(0.0);
    if prs.is_first_read() {
        body = body.child(loading(&theme));
    } else if let Some(why) = trouble.filter(|_| all.is_empty()) {
        body = body.child(failure(app, why).build(&theme));
    } else if all.is_empty() && sections.is_empty() {
        body = body.child(no_repos(prs.is_reading).build(&theme));
    } else if is_empty && is_narrowed {
        body = body.child(nothing_matches(&theme, &prs.query.text));
    } else {
        let note = trouble.map(|why| note(app, &theme, why));
        let list = rows::list(app, &theme, &sections, prs.limit.max(STEP));
        body = body.child(col().w_full().h_full().children(note).child(list));
    }
    let hovered = hovered(prs, &sections, &all);
    root.child(header(app, &theme, &counts, &to_review))
        .child(filters(&theme, prs, &counts))
        .child(body)
        .children(review::picker(app, &theme, &to_review))
        .children(hovered.map(|item| {
            let key = rows::row_key(&item.pr.url);
            hover::card(app, &theme, item, key)
        }))
}

/// The pull request whose card is on show, while its row is.
fn hovered<'a>(prs: &Prs, sections: &[state::Section], all: &'a [Listed]) -> Option<&'a PrItem> {
    let url = prs.hovered.as_ref().filter(|_| !prs.picking)?;
    let mut shown = sections.iter().flat_map(|section| &section.items);
    let is_shown = shown.any(|pr| pr.item.pr.url == *url);
    let listed = all.iter().find(|pr| pr.item.pr.url == *url);
    listed.filter(|_| is_shown).map(|pr| &pr.item)
}

fn header(app: &AppState, theme: &Theme, counts: &Counts, to_review: &[PrItem]) -> El {
    let p = &theme.p;
    let is_reading = app.prs().is_some_and(|prs| prs.is_reading);
    let summary = counts.summary();
    let leading = (!summary.is_empty()).then(|| theme.text(summary, TypeRole::Mono, p.text_dim));
    let busy = is_reading.then(|| {
        row()
            .role("status")
            .label("Reading pull requests")
            .busy(true)
            .child(spinner(p.text_dim.color(), theme.t.scaled(10.0), 1.5))
    });
    let refresh = Button::icon(&icons::ARROW_CLOCKWISE, "Refresh from GitHub")
        .key("prs-refresh")
        .disabled(is_reading)
        .on_press(|app: &mut AppState, tx| app.read_pulls(true, tx))
        .build(theme);
    let trailing = busy
        .into_iter()
        .chain(review::button(app, theme, to_review))
        .chain([refresh]);
    workspace_header(theme, leading, trailing)
}

fn tint(theme: &Theme, filter: PrFilter) -> ThemeColor {
    let p = &theme.p;
    match filter {
        PrFilter::All => p.blue,
        PrFilter::Open => p.green,
        PrFilter::NeedsReview => p.amber,
        PrFilter::Failing => p.red,
        PrFilter::Merged => p.purple,
        PrFilter::Closed => p.text_dim,
    }
}

fn filters(theme: &Theme, prs: &Prs, counts: &Counts) -> El {
    let tabs = FILTERS.map(|filter| {
        let words = format!("{} {}", filter.title(), counts.get(filter));
        let is_on = prs.filter == filter;
        let mut chip = Chip::new(words.clone());
        if is_on {
            chip = chip.tint(tint(theme, filter));
        }
        ring(theme, row())
            .key(format!("prs-tab-{}", filter.title()))
            .role("tab")
            .label(words)
            .checked(is_on)
            .radius(radius::SM)
            .focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, _: &mut Tx| app.filter_pulls(filter))
            .child(chip.build(theme).a11y_hidden())
    });
    let field = Field::new("Filter pull requests", &prs.query)
        .key(FIELD)
        .placeholder("Filter #number, title, repo…")
        .on_edit(|app: &mut AppState| {
            let prs = app.prs_mut();
            // What is typed changes which rows there are.
            prs.at = 0;
            prs.limit = STEP;
            &mut prs.query
        })
        .on_escape(|app: &mut AppState, tx| {
            app.prs_mut().query = TextEdit::default();
            tx.focus(LIST, false);
        })
        .on_submit(|_: &mut AppState, tx| tx.focus(LIST, false));
    row()
        .w_full()
        .center_y()
        .gap(12.0)
        .px(16.0)
        .py(8.0)
        .child(el().w(theme.t.scaled(260.0)).child(field.build(theme)))
        .child(
            row()
                .role("tablist")
                .label("Filter")
                .gap(5.0)
                .shrink()
                .min_w(0.0)
                .children(tabs),
        )
}

fn loading(theme: &Theme) -> El {
    let skeleton = LoadingState::Skeleton {
        label: "Reading pull requests".to_owned(),
        rows: 8,
        row_height: 40.0,
        width: 720.0,
    };
    el().px(24.0).pt(16.0).child(skeleton.build(theme))
}

/// "3:04 PM", as the user's clock has it.
fn clock(at: Timestamp, offset: Span) -> String {
    let minutes = (at + offset)
        .unix_millis()
        .div_euclid(60_000)
        .rem_euclid(1440);
    let (hour, minute) = (minutes / 60, minutes % 60);
    let half = if hour < 12 { "AM" } else { "PM" };
    let hour = match hour % 12 {
        0 => 12,
        hour => hour,
    };
    format!("{hour}:{minute:02} {half}")
}

/// What to do about it, in one line.
pub fn advice(app: &AppState, why: &Trouble) -> String {
    match why {
        Trouble::NoGh => {
            "Install the GitHub CLI (gh) to see titles, checks and reviews.".to_owned()
        }
        Trouble::SignedOut => "Run `gh auth login` to see titles, checks and reviews.".to_owned(),
        Trouble::RateLimited { until } => {
            // The demo is the same everywhere, so its clock is UTC's.
            let offset = if app.place.is_demo() {
                Span::seconds(0)
            } else {
                SystemZone.utc_offset(*until)
            };
            let until = clock(*until, offset);
            format!("GitHub rate limit low · PR updates paused until {until}")
        }
        Trouble::Offline => "GitHub can't be reached. Check your internet connection.".to_owned(),
        Trouble::Other(said) => said.clone(),
    }
}

fn retry() -> Button {
    Button::secondary("Try again")
        .key("prs-retry")
        .on_press(|app: &mut AppState, tx| app.read_pulls(true, tx))
}

fn failure(app: &AppState, why: &Trouble) -> ErrorState {
    ErrorState::new("Couldn't read the pull requests")
        .reason(advice(app, why))
        .retry(retry())
}

/// The same above what is still known.
fn note(app: &AppState, theme: &Theme, why: &Trouble) -> El {
    let ink = theme.p.amber_text;
    let is_reading = app.prs().is_some_and(|prs| prs.is_reading);
    row()
        .key("prs-note")
        .role("status")
        .live_region(LiveRegion::Polite)
        .shrink_by(0.0)
        .center_y()
        .gap(8.0)
        .mx(24.0)
        .px(10.0)
        .py(6.0)
        .radius(radius::MD)
        .fill(ink.faded(0.10))
        .border(1.0, ink.faded(0.25))
        .child(glyph(theme, &icons::WARNING, TypeRole::Meta, ink).shrink_by(0.0))
        .child(
            theme
                .text(advice(app, why), TypeRole::Meta, theme.p.text)
                .wrap()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(retry().disabled(is_reading).build(theme))
}

fn no_repos(is_reading: bool) -> EmptyState {
    if is_reading {
        return EmptyState::new(&icons::PULL_REQUEST, "Reading pull requests…");
    }
    EmptyState::new(&icons::PULL_REQUEST, "No pull requests yet.").body(
        "The open pull requests of your boards' repos show up here, and every one an agent opens.",
    )
}

fn nothing_matches(theme: &Theme, query: &str) -> El {
    let words = if query.trim().is_empty() {
        "Nothing here."
    } else {
        "No matching pull requests"
    };
    let clear = Button::secondary("Clear filter")
        .key("prs-clear")
        .on_press(AppState::clear_pull_filter);
    EmptyState::new(&icons::PULL_REQUEST, words)
        .action(clear)
        .build(theme)
}
