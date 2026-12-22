//! The description, what was said since, and the box to say more.

use clawban_domain::time::Timestamp;
use clawban_engine::outbound::GitHubAct;
use clawban_integrations::github::review::{Person, ReviewState, TimelineItem};
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, rule};
use rune::{El, Icon, ScrollSpec, TextEdit, Tx, col, el, row};

use super::detail::ago;
use super::parts::{Page, avatar, card, login, long_field, markdown, semibold, sends_form};
use super::rules::counted;
use super::state::Tab;
use super::words;
use crate::shell::state::AppState;

/// As wide as a line stays readable.
const READABLE: f32 = 860.0;

pub fn view(page: &Page<'_>) -> El {
    let (theme, p, d) = (page.theme, &page.theme.p, page.detail);
    let inner = (page.width - 32.0).min(READABLE) - 24.0;
    let s = &d.summary;
    let text = if d.body.trim().is_empty() {
        theme.text("No description provided.", TypeRole::Body, p.text_faint)
    } else {
        markdown(page, "description", &d.body, &d.body_html, inner)
    };
    let opened = Said {
        id: "description",
        who: s.author.as_ref(),
        at: s.updated_at,
        words: "opened this pull request",
        mark: None,
        url: None,
    };
    let about = page.pr.clone();
    let opened = said(page, &opened, Some(text), move || {
        words::of_description(&about)
    });
    let open = d
        .threads
        .iter()
        .filter(|thread| !thread.is_resolved)
        .count();
    let threads = (!d.threads.is_empty()).then(|| {
        let rest = if open > 0 {
            format!(", {open} unresolved")
        } else {
            ", all resolved".to_owned()
        };
        let words = format!("{}{rest}", counted(d.threads.len(), "review thread"));
        row().child(
            Button::secondary(words)
                .key("review-threads")
                .leading(&icons::BUBBLE_TEXT)
                .on_press(|app: &mut AppState, tx| app.show_review_tab(Tab::Files, tx))
                .build(theme),
        )
    });
    col()
        .key("review-conversation")
        .role("region")
        .label("Conversation")
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .max_w(READABLE)
                .self_center()
                .gap(12.0)
                .padding(16.0)
                .child(opened)
                .children(threads)
                .children(d.timeline.iter().map(|item| happened(page, item, inner)))
                .child(composer(page)),
        )
}

/// What a card's first line says.
struct Said<'a> {
    id: &'a str,
    who: Option<&'a Person>,
    at: Option<Timestamp>,
    words: &'a str,
    mark: Option<(&'static Icon, ThemeColor)>,
    url: Option<&'a str>,
}

fn said(
    page: &Page<'_>,
    what: &Said<'_>,
    text: Option<El>,
    mention: impl Fn() -> String + 'static,
) -> El {
    let (theme, p) = (page.theme, &page.theme.p);
    let ink = what.mark.map_or(p.text_dim, |(_, tint)| tint);
    let open = what.url.map(|url| {
        let url = url.to_owned();
        Button::icon(&icons::ARROW_UP_RIGHT, "Open on GitHub")
            .key(format!("said-open-{}", what.id))
            .on_press(move |app: &mut AppState, tx| app.open_link_outside(&url, tx))
            .build(theme)
    });
    let header = row()
        .key(format!("said-{}", what.id))
        .w_full()
        .center_y()
        .gap(8.0)
        .px(12.0)
        .py(7.0)
        .fill(p.column.color())
        // ⌘-click names it in the chat. The message box says the same by hand, so it isn't a stop for Tab.
        .on_press_with(super::COMMAND, move |app: &mut AppState, tx: &mut Tx| {
            app.is_mention(&mention, tx);
        })
        .child(avatar(theme, what.who, 22.0))
        .child(semibold(theme, login(what.who), TypeRole::Body, p.text).shrink_by(0.0))
        .children(
            what.mark
                .map(|(icon, tint)| glyph(theme, icon, TypeRole::Meta, tint)),
        )
        .child(theme.text(what.words, TypeRole::Meta, ink).truncate())
        .child(theme.text(ago(what.at, page.now), TypeRole::Mono, p.text_faint))
        .child(el().grow(1.0))
        .children(open);
    card(theme)
        .role("article")
        .label(format!("{} {}", login(what.who), what.words))
        .child(header)
        .children(text.map(|text| {
            col()
                .w_full()
                .child(rule(theme))
                .child(el().w_full().padding(12.0).child(text))
        }))
}

pub fn review_words(
    theme: &Theme,
    state: ReviewState,
) -> (&'static Icon, ThemeColor, &'static str) {
    let p = &theme.p;
    match state {
        ReviewState::Approved => (&icons::CHECK_CIRCLE_FILL, p.green, "approved"),
        ReviewState::ChangesRequested => {
            (&icons::ALERT_CIRCLE_FILL, p.red_text, "requested changes")
        }
        ReviewState::Dismissed => (&icons::MINUS, p.text_dim, "review dismissed"),
        ReviewState::Pending | ReviewState::Commented => {
            (&icons::BUBBLE_TEXT, p.text_dim, "reviewed")
        }
    }
}

fn happened(page: &Page<'_>, item: &TimelineItem, width: f32) -> El {
    let review = item.review.map(|state| review_words(page.theme, state));
    let what = Said {
        id: &item.id,
        who: item.author.as_ref(),
        at: item.at,
        words: review.map_or("commented", |(_, _, words)| words),
        mark: review.map(|(icon, tint, _)| (icon, tint)),
        url: item.url.as_deref(),
    };
    let is_empty = item.review.is_some() && item.body.trim().is_empty();
    let id = format!("item-{}", item.id);
    let text = (!is_empty).then(|| markdown(page, &id, &item.body, &item.body_html, width));
    let author = item.author.as_ref().map(|author| author.login.clone());
    let body = item.body.clone();
    said(page, &what, text, move || {
        words::of_comment(author.as_deref(), None, &body)
    })
}

fn composer(page: &Page<'_>) -> El {
    let (theme, p) = (page.theme, &page.theme.p);
    let is_empty = page.pull.comment.text.trim().is_empty();
    let (edits, sends, presses) = (page.pr.clone(), page.pr.clone(), page.pr.clone());
    let anywhere = page.pr.clone();
    let field = long_field(
        theme,
        ("review-comment", "Leave a comment"),
        &page.pull.comment,
        (4, 9),
        move |app| &mut app.pull_mut(&edits).comment,
        move |app, tx| app.post_comment(&sends, tx),
    );
    let note = page.pull.note.as_ref().map(|note| {
        let ink = if note.is_error { p.red_text } else { p.green };
        theme
            .text(&note.text, TypeRole::Meta, ink)
            .role("status")
            .wrap()
            .max_lines(3)
            .shrink()
            .min_w(0.0)
    });
    // Quiet, so it doesn't compete with the review bar's one filled button.
    let post = Button::secondary("Post comment")
        .key("review-comment-post")
        .shortcut("⌘⏎")
        .busy(page.pull.is_busy)
        .disabled(is_empty || page.pull.is_busy)
        .on_press(move |app: &mut AppState, tx| app.post_comment(&presses, tx));
    let form = col()
        .w_full()
        .shrink_by(0.0)
        .gap(8.0)
        .pt(6.0)
        .child(semibold(
            theme,
            "Leave a comment",
            TypeRole::Meta,
            p.text_dim,
        ))
        .child(field)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .children(note)
                .child(el().grow(1.0))
                .child(post.build(theme)),
        );
    sends_form(form, move |app, tx| app.post_comment(&anywhere, tx))
}

impl AppState {
    pub(super) fn post_comment(&mut self, pr: &clawban_domain::pr::ids::PrId, tx: &mut Tx) {
        let text = self.pull_mut(pr).comment.text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        let id = pr.clone();
        let posted = move |app: &mut Self, _: &mut Tx| {
            app.pull_mut(&id).comment = TextEdit::default();
        };
        self.act_on_pull(
            pr,
            GitHubAct::Comment {
                pr: pr.clone(),
                body: text,
            },
            posted,
            tx,
        );
    }
}
