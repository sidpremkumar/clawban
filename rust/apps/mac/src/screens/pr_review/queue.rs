//! The queue on the left: buddies, then the pull requests by repo.

#[cfg(test)]
use std::cell::Cell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use clawban_domain::board::review::{ReviewBuddy, ReviewPr};
use clawban_domain::ids::BoardId;
use clawban_domain::pr::ids::PrId;
use clawban_domain::pr::{PrChecks, PrReview, PrState};
use clawban_domain::time::Timestamp;
use clawban_engine::command::ReviewEdit;
use clawban_engine::query::View;
use clawban_integrations::github::review::PrSummary;
use clawban_kit::effects::spinner;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{MEDIUM, TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{
    Button, Field, counted, mono_badge, rule, segmented, status_dot, workspace_header,
};
use clawban_store::settings::Settings;
use rune::{
    El, Key, KeyEvent, LiveRegion, PointerPress, PopupItem, PopupMenu, ScrollSpec, TextEdit, Tx,
    col, el, memo, row,
};

use super::parts::{lit, pill, state_of, verdict_pill};
use super::rules::{self, Age};
use super::sheets::Sheet;
use super::state::{Reviews, Shown};
use crate::screens::prs::advice;
use crate::screens::prs::parts::{label_chip, state_mark};
use crate::screens::settings::reviews::BOTS;
use crate::shell::command::{Command, PrSite};
use crate::shell::kept::{Kept, Made, Same};
use crate::shell::state::AppState;
use crate::shell::views::ring;

pub const WIDTH: f32 = 290.0;
pub const LIST: &str = "review-queue";
pub const SEARCH: &str = "review-search";

pub fn bot_name(login: &str) -> &str {
    let known = BOTS.iter().find(|(known, _)| *known == login);
    known.map_or(login, |(_, name)| name)
}

pub fn row_key(pr: &PrId) -> String {
    format!("review-row-{pr}")
}

/// What was made of the queue last.
#[derive(Default)]
pub struct Lists {
    last: Kept<Sources, Listing>,
    /// How many lines were built.
    #[cfg(test)]
    pub built: Cell<usize>,
}

impl Lists {
    /// How often the queue was filtered, grouped and sorted.
    #[cfg(test)]
    pub fn count(&self) -> u64 {
        self.last.count()
    }
}

/// What the queue is put together from.
#[derive(PartialEq)]
struct Sources {
    prs: Rc<Vec<PrSummary>>,
    /// The boards as they were: what the user hid, folded, ordered and saw is on the board.
    view: Same<View>,
    board: BoardId,
    query: String,
    /// The bots whose threads are counted.
    settings: Same<Settings>,
}

/// The queue as it is drawn.
#[derive(Default)]
pub(super) struct Listing {
    /// How many there are without the search.
    count: usize,
    /// The repos in their order.
    repos: Rc<[String]>,
    lines: Vec<Line>,
}

struct Line {
    /// By its place, as if it had none: a row that moves is drawn where it now is.
    key: Rc<str>,
    /// Stands for all it says but the time. Selecting a pull request changes the board, and then only what looks different
    /// is built again.
    stamp: u64,
    of: Of,
}

#[derive(Hash)]
enum Of {
    Repo(RepoLine),
    Pull(Box<PullLine>),
}

#[derive(Hash)]
struct RepoLine {
    repo: String,
    count: usize,
    new: usize,
    is_folded: bool,
}

#[derive(Hash)]
struct PullLine {
    pr: PrSummary,
    is_new: bool,
    has_chat: bool,
}

impl Listing {
    fn of(shown: &Shown, prs: &[PrSummary], query: &str, bots: &[String]) -> Self {
        let config = &shown.config;
        let queue = rules::visible(prs, config);
        let groups = rules::groups(&queue, config, query);
        let repos: Rc<[String]> = groups.iter().map(|group| group.repo.clone()).collect();
        let mut lines = Vec::new();
        let mut add = |of: Of| {
            let mut stamp = DefaultHasher::new();
            of.hash(&mut stamp);
            match &of {
                Of::Repo(_) => repos.hash(&mut stamp),
                Of::Pull(_) => bots.hash(&mut stamp),
            }
            lines.push(Line {
                key: format!("review-line-{}", lines.len()).into(),
                stamp: stamp.finish(),
                of,
            });
        };
        for group in groups {
            let is_new = |pr: &&PrSummary| rules::is_updated(config, pr);
            let is_folded = config.collapsed_repos.contains(&group.repo);
            add(Of::Repo(RepoLine {
                count: group.prs.len(),
                new: group.prs.iter().copied().filter(is_new).count(),
                is_folded,
                repo: group.repo,
            }));
            for pr in group.prs.into_iter().filter(|_| !is_folded) {
                add(Of::Pull(Box::new(PullLine {
                    pr: pr.clone(),
                    is_new: rules::is_updated(config, pr),
                    has_chat: rules::has_chat(config, &pr.id),
                })));
            }
        }
        Self {
            count: queue.len(),
            repos,
            lines,
        }
    }
}

/// What a dragged repo's header carries.
struct Repo(String);

pub fn view(app: &AppState, theme: &Theme, shown: &Shown, picked: Option<&PrId>) -> El {
    let p = &theme.p;
    let side = col()
        .w(WIDTH)
        .shrink_by(0.0)
        .h_full()
        .fill(p.sidebar.color())
        .role("region")
        .label("Pull requests to review");
    let Some(reviews) = app.reviews() else {
        return side;
    };
    let listing = app.listed_queue(reviews, shown);
    let error = reviews
        .queues
        .get(&shown.board)
        .and_then(|q| q.error.as_ref());
    let error = error.map(|why| {
        row()
            .key("review-queue-error")
            .role("status")
            .live_region(LiveRegion::Polite)
            .w_full()
            .gap(6.0)
            .padding(10.0)
            .child(glyph(theme, &icons::WARNING_FILL, TypeRole::Meta, p.amber_text).shrink_by(0.0))
            .child(
                theme
                    .text(advice(app, why), TypeRole::Meta, p.amber_text)
                    .wrap()
                    .max_lines(4)
                    .shrink()
                    .min_w(0.0),
            )
    });
    let has_buddies = !shown.config.buddies.is_empty();
    side.child(header(app, theme, shown, listing.count))
        .child(view_switch(theme))
        .child(search(theme, &reviews.search))
        .child(rule(theme))
        .children(error)
        .children(has_buddies.then(|| buddies(app, theme, shown)))
        .child(list(app, reviews, shown, (&listing, picked)))
}

fn header(app: &AppState, theme: &Theme, shown: &Shown, count: usize) -> El {
    let queue = app.reviews().and_then(|r| r.queues.get(&shown.board));
    let is_reading = queue.is_some_and(|queue| queue.is_reading);
    let busy = is_reading.then(|| {
        row()
            .role("status")
            .label("Reading your pull requests")
            .busy(true)
            .child(spinner(theme.p.text_dim.color(), theme.t.scaled(10.0), 1.5))
    });
    let leading = [
        theme
            .text("Pull requests", TypeRole::Title, theme.p.text)
            .role("heading"),
        mono_badge(theme, count.to_string(), None),
    ];
    let again = Button::icon(&icons::ARROW_CLOCKWISE, "Read the queue again")
        .key("review-refresh")
        .on_press(|app: &mut AppState, tx| app.read_queue(true, tx));
    let add = Button::icon(&icons::PLUS, "Add a PR by its link")
        .key("review-add")
        .on_press(|app: &mut AppState, tx| app.open_review_sheet(Sheet::add(), tx));
    let settings = Button::icon(&icons::SLIDERS, "What this board searches for")
        .key("review-settings")
        .on_press(AppState::open_review_settings);
    let buttons = [again, add, settings].map(|button| button.build(theme));
    workspace_header(theme, leading, busy.into_iter().chain(buttons))
}

/// The way to the board's own cards. The board has the same switch, for the way back.
fn view_switch(theme: &Theme) -> El {
    let switch = segmented(
        theme,
        "View",
        &["Review", "Cards"],
        0,
        |app: &mut AppState, index, tx| {
            if index == 1 {
                app.edit_review(ReviewEdit::ShowsKanban(true), tx);
                tx.focus_when_shown("board", false);
            }
        },
    )
    .help("Switch between reviewing pull requests and this board's cards");
    row().w_full().px(8.0).pt(7.0).child(switch)
}

fn search(theme: &Theme, edit: &TextEdit) -> El {
    let field = Field::new("Search pull requests", edit)
        .key(SEARCH)
        .placeholder("Search pull requests")
        .role(TypeRole::Meta)
        .on_edit(|app: &mut AppState| &mut app.reviews_mut().search)
        .on_escape(|app: &mut AppState, tx| {
            app.reviews_mut().search = TextEdit::default();
            tx.focus(LIST, true);
        })
        .on_submit(|_: &mut AppState, tx| tx.focus(LIST, true));
    let clear = (!edit.text.is_empty()).then(|| {
        Button::icon(&icons::XMARK_CIRCLE_FILL, "Clear the search")
            .key("review-search-clear")
            .on_press(|app: &mut AppState, tx| {
                app.reviews_mut().search = TextEdit::default();
                tx.focus(SEARCH, true);
            })
            .build(theme)
    });
    row()
        .w_full()
        .center_y()
        .gap(4.0)
        .px(8.0)
        .py(7.0)
        .child(el().grow(1.0).min_w(0.0).child(field.build(theme)))
        .children(clear)
}

fn small_heading(theme: &Theme, text: &str) -> El {
    theme
        .text(text, TypeRole::Micro, theme.p.text_faint)
        .role("heading")
}

fn buddies(app: &AppState, theme: &Theme, shown: &Shown) -> El {
    let p = &theme.p;
    let entry = |buddy: &ReviewBuddy| {
        let is_on = shown.config.active_buddy == Some(buddy.id);
        let id = buddy.id;
        let count = (!buddy.prs.is_empty())
            .then(|| theme.text(counted(buddy.prs.len(), "PR"), TypeRole::Mono, p.text_faint));
        let name = if is_on {
            theme.strong(&buddy.name, TypeRole::Body, p.text)
        } else {
            theme.text(&buddy.name, TypeRole::Body, p.text)
        };
        lit(theme, ring(theme, row()), is_on)
            .key(format!("buddy-{id}"))
            .role("button")
            .label(format!("Talk to {}", buddy.name))
            .help(format!("Talk to {}", buddy.name))
            .checked(is_on)
            .focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, tx: &mut Tx| app.talk_to_buddy(Some(id), tx))
            .center_y()
            .gap(6.0)
            .mx(6.0)
            .px(8.0)
            .py(5.0)
            .radius(radius::MD)
            .child(theme.text(&buddy.emoji, TypeRole::Body, p.text))
            .child(name.truncate().shrink().min_w(0.0))
            .child(el().grow(1.0))
            .children(count)
    };
    let retired: Vec<_> = rules::retired_buddies(&shown.config).collect();
    let is_open = app.reviews().is_some_and(|r| r.shows_retired);
    let fold = (!retired.is_empty()).then(|| {
        let title = format!("Retired ({})", retired.len());
        let mark = if is_open {
            &icons::CHEVRON_DOWN
        } else {
            &icons::CHEVRON_RIGHT
        };
        ring(theme, row())
            .key("buddies-retired")
            .role("button")
            .label(title.clone())
            .expanded(is_open)
            .focusable(true)
            .press_on_return()
            .on_press(|app: &mut AppState, _: &mut Tx| {
                let reviews = app.reviews_mut();
                reviews.shows_retired = !reviews.shows_retired;
            })
            .self_start()
            .center_y()
            .gap(4.0)
            .mx(10.0)
            .px(2.0)
            .mt(4.0)
            .radius(radius::SM)
            .child(glyph(theme, mark, TypeRole::Micro, p.text_faint))
            .child(theme.text(title, TypeRole::Meta, p.text_faint))
    });
    let back = retired.iter().filter(|_| is_open).map(|buddy| {
        let id = buddy.id;
        let name = rules::buddy_title(buddy);
        row()
            .w_full()
            .center_y()
            .gap(6.0)
            .px(12.0)
            .child(
                theme
                    .text(name.clone(), TypeRole::Meta, p.text_dim)
                    .truncate()
                    .grow(1.0)
                    .min_w(0.0),
            )
            .child(
                Button::secondary("Bring Back")
                    .key(format!("buddy-back-{id}"))
                    .help(format!("Bring {name} back"))
                    .on_press(move |app: &mut AppState, tx| app.retire_buddy(id, false, tx))
                    .build(theme),
            )
    });
    col()
        .w_full()
        .shrink_by(0.0)
        .gap(2.0)
        .child(
            small_heading(theme, "REVIEW BUDDIES")
                .px(12.0)
                .pt(8.0)
                .pb(2.0),
        )
        .children(rules::live_buddies(&shown.config).map(entry))
        .children(fold)
        .children(back)
        .child(el().w_full().pt(6.0).child(rule(theme)))
}

fn list(
    app: &AppState,
    reviews: &Reviews,
    shown: &Shown,
    (listing, picked): (&Listing, Option<&PrId>),
) -> El {
    let look = app.look();
    let theme = &*look;
    let (now, settings) = (app.now(), app.settings());
    let build = |line: El| {
        #[cfg(test)]
        reviews.lists.built.set(reviews.lists.built.get() + 1);
        line
    };
    let lines = listing.lines.iter().map(|line| match &line.of {
        Of::Repo(repo) => {
            let is_target = reviews.drop_on.as_ref() == Some(&repo.repo);
            let version = (line.stamp, look.revision, is_target);
            memo(&line.key, version, || {
                build(repo_header(theme, repo, is_target, &listing.repos))
            })
        }
        Of::Pull(pull) => {
            let is_picked = picked == Some(&pull.pr.id);
            let age = pull.pr.updated_at.map(|at| Age::of(at, now));
            let version = (line.stamp, look.revision, is_picked, age);
            memo(&line.key, version, || {
                let bots = &settings.review.bots;
                build(entry(theme, pull, is_picked, (bots, now)))
            })
        }
    });
    let rows = col().w_full().pb(12.0).children(lines);
    let hidden = shown.config.hidden_repos.len();
    let hidden = (hidden > 0).then(|| {
        let words = format!("{}: show again", counted(hidden, "hidden repo"));
        row().px(10.0).pt(12.0).child(
            Button::secondary(words)
                .key("review-show-repos")
                .on_press(|app: &mut AppState, tx| {
                    app.edit_review(ReviewEdit::HiddenRepos(Vec::new()), tx);
                })
                .build(theme),
        )
    });
    col()
        .key(LIST)
        .role("listbox")
        .label("Review queue")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .focusable(true)
        .no_focus_ring()
        .active_descendant(picked.map(row_key).unwrap_or_default())
        .on_key(keys)
        .scroll(ScrollSpec::default())
        .child(rows.children(hidden))
}

impl AppState {
    /// What there is to draw of a board's queue. It is only made again when GitHub, the board or the search changed.
    fn listed_queue(&self, reviews: &Reviews, shown: &Shown) -> Made<Listing> {
        let queue = reviews.queues.get(&shown.board);
        let settings = self.settings();
        let sources = Sources {
            prs: queue.map(|queue| Rc::clone(&queue.prs)).unwrap_or_default(),
            view: shown.view.clone(),
            board: shown.board,
            query: reviews.search.text.to_string(),
            settings: Same::of(&settings),
        };
        reviews.lists.last.get(sources, |from| {
            Listing::of(shown, &from.prs, &from.query, &settings.review.bots)
        })
    }
}

/// The queue as it is on show, top to bottom, without folded repos.
fn on_show(app: &AppState) -> Vec<PrId> {
    let Some((shown, reviews)) = app.review_board().zip(app.reviews()) else {
        return Vec::new();
    };
    let listing = app.listed_queue(reviews, &shown);
    let pulls = listing.lines.iter().filter_map(|line| match &line.of {
        Of::Pull(pull) => Some(pull.pr.id.clone()),
        Of::Repo(_) => None,
    });
    pulls.collect()
}

fn keys(app: &mut AppState, event: &KeyEvent, tx: &mut Tx) -> bool {
    if tx.focused() != Some(LIST) || event.mods.ctrl || event.mods.alt {
        return false;
    }
    let ids = on_show(app);
    let shown = app.review_board();
    let picked = shown.and_then(|shown| app.review_pull(&shown));
    let at = ids.iter().position(|id| Some(id) == picked.as_ref());
    let last = ids.len().saturating_sub(1);
    let to = match &event.key {
        Key::Up if !event.mods.cmd => at.map_or(0, |at| at.saturating_sub(1)),
        Key::Down if !event.mods.cmd => at.map_or(0, |at| (at + 1).min(last)),
        Key::Home => 0,
        Key::End => last,
        Key::Enter => {
            tx.focus_when_shown(super::detail::TABS, true);
            return true;
        }
        Key::Command('c') => {
            if let Some(pr) = picked {
                tx.copy(pr.url());
            }
            return true;
        }
        _ => return false,
    };
    if let Some(pr) = ids.get(to) {
        if Some(to) != at {
            app.show_pull(pr, tx);
        }
        tx.scroll_into_view_in(LIST, row_key(pr));
    }
    true
}

fn repo_header(theme: &Theme, line: &RepoLine, is_target: bool, repos: &Rc<[String]>) -> El {
    let p = &theme.p;
    let RepoLine {
        repo,
        count,
        new,
        is_folded,
    } = line;
    let (count, new, is_folded) = (*count, *new, *is_folded);
    let mark = if is_folded {
        &icons::CHEVRON_RIGHT
    } else {
        &icons::CHEVRON_DOWN
    };
    let news = (new > 0).then(|| {
        let words = format!("{new} new");
        theme.strong(words, TypeRole::Mono, p.accent).shrink_by(0.0)
    });
    let mut spoken = format!("{repo}, {}", counted(count, "pull request"));
    if new > 0 {
        spoken.push_str(&format!(", {new} new"));
    }
    let (folds, menus, target, hides) = (repo.clone(), repo.clone(), repo.clone(), repo.clone());
    let (hovers, drops, order) = (repo.clone(), repo.clone(), Rc::clone(repos));
    let name = repo.clone();
    let title = ring(theme, row())
        .key(format!("review-repo-{repo}"))
        .role("button")
        .label(spoken)
        .help("Drag to move this repo")
        .expanded(!is_folded)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.fold_review_repo(&folds, tx))
        .on_secondary_press(move |app: &mut AppState, at, tx: &mut Tx| {
            app.open_repo_menu(&menus, at, tx);
        })
        .drag_payload(Repo(repo.clone()))
        .drag_preview(move |app: &AppState| {
            let theme = app.theme();
            row()
                .px(10.0)
                .py(5.0)
                .radius(radius::MD)
                .fill(theme.p.card.color())
                .border(1.0, theme.p.hairline_strong.color())
                .child(theme.strong(&name, TypeRole::Meta, theme.p.text))
        })
        .accepts_payload(move |_: &AppState, payload| {
            payload
                .downcast_ref::<Repo>()
                .is_some_and(|repo| repo.0 != target)
        })
        .on_payload_hover(move |app: &mut AppState, hover, _| {
            let drop_on = &mut app.reviews_mut().drop_on;
            if hover.over() {
                *drop_on = Some(hovers.clone());
            } else if drop_on.as_ref() == Some(&hovers) {
                *drop_on = None;
            }
        })
        .on_payload_drop_as(move |app: &mut AppState, dragged: &Repo, _, tx| {
            app.reviews_mut().drop_on = None;
            let list = rules::moving(&dragged.0, &drops, &order);
            app.edit_review(ReviewEdit::RepoOrder(list), tx);
        })
        .grow(1.0)
        .min_w(0.0)
        .center_y()
        .gap(5.0)
        .radius(radius::SM)
        .child(glyph(theme, mark, TypeRole::Micro, p.text_faint).shrink_by(0.0))
        .child(
            theme
                .strong(repo, TypeRole::Meta, p.text_dim)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .children(news);
    let hide = Button::icon(&icons::EYE_SLASH, format!("Hide {repo} from the queue"))
        .key(format!("review-hide-{repo}"))
        .on_press(move |app: &mut AppState, tx| app.hide_review_repo(&hides, tx))
        .build(theme);
    col()
        .w_full()
        .hover_group()
        .children(is_target.then(|| el().w_full().px(8.0).h(2.0).fill(p.accent.color())))
        .child(
            row()
                .w_full()
                .center_y()
                .gap(4.0)
                .px(10.0)
                .pt(8.0)
                .pb(3.0)
                .child(title)
                .child(hide.group_opacity(0.35, 1.0))
                .child(theme.text(count.to_string(), TypeRole::Mono, p.text_faint)),
        )
        .child(el().w_full().px(8.0).child(rule(theme)))
}

const fn checks_mark(checks: PrChecks) -> Option<(&'static str, &'static str)> {
    match checks {
        PrChecks::Passing => Some(("✓", "CI: passing")),
        PrChecks::Pending => Some(("…", "CI: pending")),
        PrChecks::Failing => Some(("✗", "CI: failing")),
        PrChecks::None => None,
    }
}

/// The small facts at the end of a row's second line.
fn facts(theme: &Theme, line: &PullLine, (bots, now): (&[String], Timestamp)) -> Vec<El> {
    let pr = &line.pr;
    let p = &theme.p;
    let mono = |text: String, ink| theme.text(text, TypeRole::Mono, ink).shrink_by(0.0);
    let mut out = Vec::new();
    if let Some((mark, help)) = checks_mark(pr.checks).filter(|_| pr.state == PrState::Open) {
        let ink = match pr.checks {
            PrChecks::Passing => p.green,
            PrChecks::Pending => p.amber_text,
            PrChecks::Failing | PrChecks::None => p.red_text,
        };
        out.push(mono(mark.to_owned(), ink).help(help));
    }
    let threads = pr.open_threads_by(bots.iter().map(String::as_str));
    if threads > 0 {
        let mut names: Vec<&str> = bots.iter().map(|bot| bot_name(bot)).collect();
        names.sort_unstable();
        let help = format!(
            "{} from {}",
            counted(threads, "unresolved thread"),
            names.join(", ")
        );
        out.push(mono(format!("✗{threads}"), p.amber_text).help(help));
    }
    if pr.comments > 0 {
        let count = row()
            .shrink_by(0.0)
            .center_y()
            .gap(2.0)
            .help(counted(
                usize::try_from(pr.comments).unwrap_or(usize::MAX),
                "comment",
            ))
            .child(glyph(
                theme,
                &icons::BUBBLE_TEXT,
                TypeRole::Micro,
                p.text_faint,
            ))
            .child(mono(pr.comments.to_string(), p.text_faint));
        out.push(count);
    }
    if let Some(at) = pr.updated_at {
        if !out.is_empty() {
            out.push(mono("·".to_owned(), p.text_faint));
        }
        let help = format!("Last updated {}", rules::short_ago(at, now));
        out.push(mono(rules::compact_ago(at, now), p.text_faint).help(help));
    }
    if line.has_chat {
        let bubble = glyph(theme, &icons::BUBBLE_FILL, TypeRole::Micro, p.accent);
        out.push(bubble.help("You have a chat about this PR"));
    }
    out
}

fn chips(theme: &Theme, pr: &PrSummary) -> Option<El> {
    let p = &theme.p;
    let verdict = verdict_pill(theme, pr.review);
    let is_reviewed = verdict.is_none() && pr.is_reviewed_by_viewer;
    let has_any = pr.is_draft || verdict.is_some() || is_reviewed || !pr.labels.is_empty();
    let rest = pr.labels.len().saturating_sub(2);
    let mark = Some(&icons::CHECKMARK);
    has_any.then(|| {
        row()
            .w_full()
            .center_y()
            .gap(4.0)
            .clip_soft(0.0)
            .children(pr.is_draft.then(|| pill(theme, "Draft", None, p.text_dim)))
            .children(verdict)
            .children(is_reviewed.then(|| pill(theme, "Reviewed", mark, p.text_dim)))
            .children(
                pr.labels
                    .iter()
                    .take(2)
                    .map(|label| label_chip(theme, label)),
            )
            .children(
                (rest > 0).then(|| theme.text(format!("+{rest}"), TypeRole::Mono, p.text_faint)),
            )
    })
}

/// The words a screen reader says for a row.
fn spoken(line: &PullLine) -> String {
    let pr = &line.pr;
    let mut parts = vec![format!("Pull request #{}", pr.id.number), pr.title.clone()];
    parts.extend(
        pr.author
            .as_ref()
            .map(|author| format!("by {}", author.login)),
    );
    if line.is_new {
        parts.push("updated since you last looked".to_owned());
    }
    parts.extend(pr.is_draft.then(|| "draft".to_owned()));
    let review = match pr.review {
        PrReview::Approved => Some("approved"),
        PrReview::ChangesRequested => Some("changes requested"),
        PrReview::ReviewRequired | PrReview::None => None,
    };
    parts.extend(review.map(str::to_owned));
    parts.extend(checks_mark(pr.checks).map(|(_, words)| words.to_owned()));
    parts.join(", ")
}

fn entry(theme: &Theme, line: &PullLine, is_picked: bool, at: (&[String], Timestamp)) -> El {
    let p = &theme.p;
    let PullLine { pr, is_new, .. } = line;
    let is_new = *is_new;
    let dot = is_new.then(|| {
        el().pt(5.0)
            .child(status_dot(p.accent, 6.0))
            .help("Updated since you last looked")
    });
    let title = if is_new || is_picked {
        theme.strong(&pr.title, TypeRole::Body, p.text)
    } else {
        let style = theme.t.font_weight(TypeRole::Body, MEDIUM);
        theme.styled(&pr.title, style, p.text)
    };
    let author = pr.author.as_ref().map(|author| {
        theme
            .text(&author.login, TypeRole::Meta, p.text_faint)
            .truncate()
            .shrink()
            .min_w(0.0)
    });
    let (pressed, menu) = (pr.id.clone(), pr.id.clone());
    let opacity = if pr.is_reviewed_by_viewer && !is_picked {
        0.62
    } else {
        1.0
    };
    let body = lit(theme, col(), is_picked)
        .w_full()
        .gap(4.0)
        .px(9.0)
        .py(7.0)
        .radius(radius::MD)
        .child(
            row()
                .w_full()
                .gap(5.0)
                .children(dot)
                .child(title.wrap().max_lines(2).shrink().min_w(0.0)),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .gap(5.0)
                .child(state_mark(theme, state_of(pr)))
                .child(
                    theme
                        .strong(format!("#{}", pr.id.number), TypeRole::Mono, p.text_dim)
                        .shrink_by(0.0),
                )
                .children(author)
                .child(el().grow(1.0).min_w(4.0))
                .children(facts(theme, line, at)),
        )
        .children(chips(theme, pr));
    el().w_full().px(6.0).py(1.0).child(
        ring(theme, el())
            .key(row_key(&pr.id))
            .role("option")
            .label(spoken(line))
            .checked(is_picked)
            .w_full()
            .radius(radius::MD)
            .opacity(opacity)
            .on_press(move |app: &mut AppState, tx: &mut Tx| {
                if !app.is_mention(|| pressed.url(), tx) {
                    app.show_pull(&pressed, tx);
                    tx.focus(LIST, false);
                }
            })
            .on_secondary_press(move |app: &mut AppState, at, tx: &mut Tx| {
                app.open_row_menu(&menu, at, tx);
            })
            .child(body),
    )
}

impl AppState {
    fn fold_review_repo(&mut self, repo: &str, tx: &mut Tx) {
        let Some(shown) = self.review_board() else {
            return;
        };
        let mut folded = shown.config.collapsed_repos;
        if folded.iter().any(|r| r == repo) {
            folded.retain(|r| r != repo);
        } else {
            folded.push(repo.to_owned());
            folded.sort();
        }
        self.edit_review(ReviewEdit::CollapsedRepos(folded), tx);
    }

    pub(super) fn hide_review_repo(&mut self, repo: &str, tx: &mut Tx) {
        if let Some(shown) = self.review_board() {
            let mut hidden = shown.config.hidden_repos;
            hidden.push(repo.to_owned());
            self.edit_review(ReviewEdit::HiddenRepos(hidden), tx);
        }
    }

    /// Leaves a pull request out of the queue, whatever finds it.
    pub(super) fn hide_pull(&mut self, pr: &PrId, tx: &mut Tx) {
        let Some(shown) = self.review_board() else {
            return;
        };
        let pr = ReviewPr::from(pr.clone());
        let mut config = shown.config;
        config.hidden.push(pr.clone());
        self.edit_review(ReviewEdit::Hidden(config.hidden), tx);
        if config.pinned.contains(&pr) {
            config.pinned.retain(|pinned| *pinned != pr);
            self.edit_review(ReviewEdit::Pinned(config.pinned), tx);
        }
        if config.selected == Some(pr) {
            self.edit_review(ReviewEdit::Selected(None), tx);
        }
    }

    fn open_row_menu(&mut self, pr: &PrId, at: PointerPress, tx: &mut Tx) {
        let menu = PopupMenu::new()
            .item(PopupItem::new("open", "Open on GitHub"))
            .item(PopupItem::new("copy", "Copy Link"))
            .separator()
            .item(PopupItem::new("hide", "Hide from Queue"));
        let pr = pr.clone();
        tx.popup_menu(menu, at, move |app: &mut Self, picked, tx| match picked {
            Some("open") => app.open_on_github(&pr.url(), tx),
            Some("copy") => tx.copy(pr.url()),
            Some("hide") => app.hide_pull(&pr, tx),
            _ => {}
        });
    }

    pub(super) fn open_on_github(&mut self, url: &str, tx: &mut Tx) {
        let url = url.to_owned();
        self.run(
            Command::OpenPullRequest {
                url,
                on: PrSite::GitHub,
            },
            tx,
        );
    }

    fn open_repo_menu(&mut self, repo: &str, at: PointerPress, tx: &mut Tx) {
        let order = self.review_board().map(|shown| shown.config.repo_order);
        let order = order.unwrap_or_default();
        let place = order.iter().position(|r| r == repo);
        let mut menu = PopupMenu::new().item(PopupItem::new("top", "Move to Top"));
        if let Some(place) = place {
            if place > 0 {
                menu = menu.item(PopupItem::new("up", "Move Up"));
            }
            if place + 1 < order.len() {
                menu = menu.item(PopupItem::new("down", "Move Down"));
            }
            menu = menu.item(PopupItem::new("reset", "Reset Repo Order to A to Z"));
        }
        let menu = menu
            .separator()
            .item(PopupItem::new("hide", format!("Hide {repo}")));
        let repo = repo.to_owned();
        tx.popup_menu(menu, at, move |app: &mut Self, picked, tx| {
            if let Some(picked) = picked {
                app.move_repo(&repo, picked, tx);
            }
        });
    }

    /// Does what the menu of a repo says.
    pub(super) fn move_repo(&mut self, repo: &str, how: &str, tx: &mut Tx) {
        let order = self.review_board().map(|shown| shown.config.repo_order);
        let mut order = order.unwrap_or_default();
        let place = order.iter().position(|r| r == repo);
        match (how, place) {
            ("top", _) => {
                order.retain(|r| r != repo);
                order.insert(0, repo.to_owned());
            }
            ("up", Some(at)) if at > 0 => order.swap(at, at - 1),
            ("down", Some(at)) if at + 1 < order.len() => order.swap(at, at + 1),
            ("reset", _) => order.clear(),
            ("hide", _) => return self.hide_review_repo(repo, tx),
            _ => return,
        }
        self.edit_review(ReviewEdit::RepoOrder(order), tx);
    }
}
