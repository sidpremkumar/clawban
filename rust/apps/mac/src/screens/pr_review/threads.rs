//! What is said about lines of a diff: review threads, comments kept for the review, and the box to write one.

use clawban_domain::pr::ids::PrId;
use clawban_engine::outbound::GitHubAct;
use clawban_integrations::github::review::{DraftComment, Thread, ThreadComment};
use clawban_kit::chat::Speaker;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, rule};
use rune::{El, TextEdit, Tx, col, el, row};

use super::detail::ago;
use super::parts::{Page, avatar, login, long_field, message, pill, semibold, sends_form};
use super::rules::counted;
use super::state::Lines;
use super::{diff, words};
use crate::shell::state::AppState;
use crate::shell::views::ring;

/// The box for a comment on lines.
pub const LINE_FIELD: &str = "review-line-comment";
/// The box for a reply.
pub const REPLY_FIELD: &str = "review-reply";

pub fn thread(page: &Page<'_>, thread: &Thread, width: f32) -> El {
    let (theme, p) = (page.theme, &page.theme.p);
    let border = if thread.is_resolved {
        p.card_border
    } else {
        p.selection_border
    };
    let place = thread
        .line
        .map_or_else(String::new, |line| format!(":{line}"));
    let frame = col()
        .key(format!("thread-{}", thread.id))
        .role("group")
        .label(format!("Review thread on {}{place}", thread.path))
        .w_full()
        .clip_soft(0.0)
        .radius(radius::LG)
        .fill(p.card.color())
        .border(1.0, border.color());
    if thread.is_resolved && !page.pull.open_threads.contains(&thread.id) {
        return frame.child(resolved(page, thread));
    }
    let mut out = frame;
    for (at, comment) in thread.comments.iter().enumerate() {
        if at > 0 {
            out = out.child(rule(theme));
        }
        out = out.child(said(page, thread, (at, comment), width));
    }
    out.child(rule(theme)).child(foot(page, thread))
}

fn resolved(page: &Page<'_>, thread: &Thread) -> El {
    let (theme, p) = (page.theme, &page.theme.p);
    let author = thread.comments.first().and_then(|c| c.author.as_ref());
    let author = author.map_or("ghost", |author| author.login.as_str());
    let count = counted(thread.comments.len(), "comment");
    let words = format!("Resolved thread · {author} · {count}");
    let (pr, id) = (page.pr.clone(), thread.id.clone());
    ring(theme, row())
        .key(format!("thread-show-{id}"))
        .role("button")
        .label(format!("{words}. Show"))
        .expanded(false)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            app.pull_mut(&pr).open_threads.insert(id.clone());
            tx.focus_when_shown(format!("thread-reply-{id}"), true);
        })
        .w_full()
        .center_y()
        .gap(6.0)
        .padding(8.0)
        .radius(radius::LG)
        .child(glyph(theme, &icons::CHECK_CIRCLE_FILL, TypeRole::Meta, p.green).shrink_by(0.0))
        .child(
            theme
                .text(words, TypeRole::Meta, p.text_dim)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .child(el().grow(1.0))
        .child(semibold(theme, "Show", TypeRole::Meta, p.accent).shrink_by(0.0))
}

fn said(
    page: &Page<'_>,
    thread: &Thread,
    (at, comment): (usize, &ThreadComment),
    width: f32,
) -> El {
    let (theme, p) = (page.theme, &page.theme.p);
    let Some(reviews) = page.app.reviews() else {
        return el();
    };
    let is_outdated = at == 0 && thread.is_outdated;
    let author = comment.author.as_ref().map(|author| author.login.clone());
    let (path, line, body) = (thread.path.clone(), thread.line, comment.body.clone());
    let text = message(
        page.app,
        theme,
        (&format!("thread-comment-{}", comment.id), Speaker::Agent),
        reviews.text(&comment.body),
        width - 50.0,
    );
    row()
        .key(format!("thread-said-{}", comment.id))
        .role("article")
        .label(format!("{} commented", login(comment.author.as_ref())))
        .w_full()
        .gap(8.0)
        .padding(10.0)
        .on_press_with(super::COMMAND, move |app: &mut AppState, tx: &mut Tx| {
            let words = || words::of_comment(author.as_deref(), Some((&path, line)), &body);
            app.is_mention(words, tx);
        })
        .child(avatar(theme, comment.author.as_ref(), 22.0))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(6.0)
                        .child(semibold(
                            theme,
                            login(comment.author.as_ref()),
                            TypeRole::Body,
                            p.text,
                        ))
                        .child(theme.text(ago(comment.at, page.now), TypeRole::Mono, p.text_faint))
                        .children(is_outdated.then(|| pill(theme, "outdated", None, p.text_dim))),
                )
                .child(text),
        )
}

fn foot(page: &Page<'_>, thread: &Thread) -> El {
    let theme = page.theme;
    let reply = page.pull.reply.as_ref().filter(|(id, _)| *id == thread.id);
    if let Some((_, edit)) = reply {
        return reply_box(page, &thread.id, edit);
    }
    let (pr, id) = (page.pr.clone(), thread.id.clone());
    let reply = Button::secondary("Reply")
        .key(format!("thread-reply-{id}"))
        .on_press(move |app: &mut AppState, tx| {
            app.pull_mut(&pr).reply = Some((id.clone(), TextEdit::default()));
            tx.focus_when_shown(REPLY_FIELD, true);
        });
    let (pr, id, resolved) = (page.pr.clone(), thread.id.clone(), !thread.is_resolved);
    let words = if resolved {
        "Resolve conversation"
    } else {
        "Reopen"
    };
    let resolve = Button::secondary(words)
        .key(format!("thread-resolve-{id}"))
        .disabled(page.pull.is_busy)
        .on_press(move |app: &mut AppState, tx| {
            let thread = id.clone();
            let what = GitHubAct::SetResolved {
                pr: pr.clone(),
                thread,
                resolved,
            };
            app.act_on_pull(&pr, what, |_, _| {}, tx);
        });
    row()
        .w_full()
        .gap(6.0)
        .px(10.0)
        .py(7.0)
        .child(reply.build(theme))
        .child(resolve.build(theme))
}

fn reply_box(page: &Page<'_>, thread: &str, edit: &TextEdit) -> El {
    let theme = page.theme;
    let id = thread.to_owned();
    let (edits, of) = (page.pr.clone(), id.clone());
    let field = long_field(
        theme,
        (REPLY_FIELD, "Reply"),
        edit,
        (3, 8),
        move |app| {
            let reply = &mut app.pull_mut(&edits).reply;
            &mut reply
                .get_or_insert_with(|| (of.clone(), TextEdit::default()))
                .1
        },
        |app, tx| app.send_reply(tx),
    );
    let pr = page.pr.clone();
    let cancel = Button::secondary("Cancel")
        .key("review-reply-cancel")
        .on_press(move |app: &mut AppState, tx| {
            app.pull_mut(&pr).reply = None;
            tx.focus_when_shown(format!("thread-reply-{id}"), true);
        });
    let send = Button::primary("Reply")
        .key("review-reply-send")
        .shortcut("⌘⏎")
        .busy(page.pull.is_busy)
        .disabled(edit.text.trim().is_empty() || page.pull.is_busy)
        .on_press(|app: &mut AppState, tx| app.send_reply(tx));
    let form = col().w_full().gap(8.0).padding(10.0).child(field).child(
        row()
            .w_full()
            .gap(6.0)
            .child(el().grow(1.0))
            .child(cancel.build(theme))
            .child(send.build(theme)),
    );
    sends_form(form, |app, tx| app.send_reply(tx))
}

/// A comment that waits for the review.
pub fn draft(page: &Page<'_>, at: usize, draft: &DraftComment) -> El {
    let (theme, p) = (page.theme, &page.theme.p);
    let remove = Button::icon(&icons::TRASH, "Remove pending comment")
        .key(format!("draft-remove-{at}"))
        .on_press(move |app: &mut AppState, _| app.drop_draft(at));
    row()
        .w_full()
        .role("group")
        .label(format!("Pending comment on line {}", draft.line))
        .gap(8.0)
        .padding(8.0)
        .radius(radius::MD)
        .fill(p.amber.faded(0.08))
        .border(1.0, p.amber.faded(0.4))
        .child(glyph(theme, &icons::BUBBLE_TEXT, TypeRole::Meta, p.amber_text).shrink_by(0.0))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(theme.text(
                    "Pending — sent with your review",
                    TypeRole::Micro,
                    p.amber_text,
                ))
                .child(
                    theme
                        .text(&draft.body, TypeRole::Body, p.text)
                        .wrap()
                        .max_w_full(),
                ),
        )
        .child(remove.build(theme))
}

/// The box for a comment on the lines that are lit.
pub fn line_composer(page: &Page<'_>, lines: &Lines, edit: &TextEdit) -> El {
    let (theme, p, pull) = (page.theme, &page.theme.p, page.pull);
    let is_empty = edit.text.trim().is_empty();
    let (edits, of) = (page.pr.clone(), lines.clone());
    let field = long_field(
        theme,
        (LINE_FIELD, &lines.title()),
        edit,
        (4, 9),
        move |app| {
            let writing = &mut app.pull_mut(&edits).writing;
            &mut writing
                .get_or_insert_with(|| (of.clone(), TextEdit::default()))
                .1
        },
        |app, tx| app.post_line_comment(tx),
    );
    let error = pull.note.as_ref().filter(|note| note.is_error).map(|note| {
        theme
            .text(&note.text, TypeRole::Meta, p.red_text)
            .role("status")
            .wrap()
            .max_lines(2)
            .shrink()
            .min_w(0.0)
    });
    let (pr, path) = (page.pr.clone(), lines.path.clone());
    let cancel = Button::secondary("Cancel")
        .key("review-line-cancel")
        .on_press(move |app: &mut AppState, tx| {
            app.pull_mut(&pr).writing = None;
            tx.focus(diff::rows_key(&path), false);
        });
    let path = lines.path.clone();
    let keep = Button::secondary("Add to Review")
        .key("review-line-keep")
        .disabled(is_empty)
        .on_press(move |app: &mut AppState, tx| {
            app.keep_line_comment();
            tx.focus(diff::rows_key(&path), false);
        });
    let post = Button::primary("Comment Now")
        .key("review-line-post")
        .shortcut("⌘⏎")
        .busy(pull.is_busy)
        .disabled(is_empty || pull.is_busy)
        .on_press(|app: &mut AppState, tx| app.post_line_comment(tx));
    let form = col()
        .w_full()
        .gap(8.0)
        .padding(10.0)
        .radius(radius::LG)
        .fill(p.column.color())
        .border(1.0, p.card_border.color())
        .child(semibold(theme, lines.title(), TypeRole::Meta, p.text))
        .child(field)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .children(error)
                .child(el().grow(1.0))
                .child(cancel.build(theme))
                .child(keep.build(theme))
                .child(post.build(theme)),
        );
    sends_form(form, |app, tx| app.post_line_comment(tx))
}

impl AppState {
    fn send_reply(&mut self, tx: &mut Tx) {
        let Some(pr) = self.pull_on_show() else {
            return;
        };
        let Some((thread, edit)) = &self.pull_mut(&pr).reply else {
            return;
        };
        let (thread, body) = (thread.clone(), edit.text.trim().to_owned());
        if body.is_empty() {
            return;
        }
        let of: PrId = pr.clone();
        let sent = move |app: &mut Self, _: &mut Tx| app.pull_mut(&of).reply = None;
        let what = GitHubAct::Reply {
            pr: pr.clone(),
            thread,
            body,
        };
        self.act_on_pull(&pr, what, sent, tx);
    }

    pub(super) fn post_line_comment(&mut self, tx: &mut Tx) {
        let Some(pr) = self.pull_on_show() else {
            return;
        };
        let pull = self.pull_mut(&pr);
        let head = pull.detail.as_ref().map(|detail| detail.head_sha.clone());
        let Some((head_sha, comment)) = head.zip(pull.line_comment()) else {
            return;
        };
        let of = pr.clone();
        let posted = move |app: &mut Self, _: &mut Tx| app.pull_mut(&of).writing = None;
        let what = GitHubAct::LineComment {
            pr: pr.clone(),
            head_sha,
            comment,
        };
        self.act_on_pull(&pr, what, posted, tx);
    }
}
